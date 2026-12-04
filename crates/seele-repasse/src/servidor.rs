//! O laço do repasse: a porta de escuta, as alocações e o que passa por elas.
//!
//! Uma linha de execução escuta a porta do TURN (pedidos dos clientes e o
//! ChannelData deles); cada alocação tem a sua, que escuta o endereço
//! repassado (o que o outro lado do par manda). As duas olham o mesmo
//! [`Estado`], atrás de um `Mutex`: o repasse serve poucas alocações (o teto
//! padrão é 4), e um laço bloqueante por soquete é o mais simples que funciona.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::ops::RangeInclusive;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::credencial::{casa, Conta, Credenciais};
use crate::stun::{self, atributo, metodo, Classe, Escritor, Mensagem};
use crate::teto::Balde;

/// De quanto em quanto tempo cada laço acorda para ver se é hora de parar.
pub(crate) const ACORDAR: Duration = Duration::from_millis(100);
/// De quanto em quanto tempo o que venceu é varrido.
const VARRER: Duration = Duration::from_secs(1);

/// A vida de uma alocação (RFC 8656 §7.2): 10 minutos, renovável até 1 hora.
const VIDA_PADRAO: u32 = 600;
const VIDA_MAXIMA: u32 = 3600;
const VIDA_DA_PERMISSAO: Duration = Duration::from_secs(300);
const VIDA_DO_CANAL: Duration = Duration::from_secs(600);

/// Desafios (401/438) por segundo a um mesmo IP. O desafio é maior do que o
/// pedido que o provoca; quem forjasse o endereço de um dos lados do par
/// conseguiria, no máximo, isto por segundo contra ele.
const DESAFIOS_POR_SEGUNDO: u64 = 5;
const TETO_DE_IPS_DESAFIADOS: usize = 1024;

const TAMANHO_MAXIMO: usize = 2048;

/// Os limites que vêm da [`crate::Config`].
pub(crate) struct Limites {
    pub(crate) ip_de_escuta: IpAddr,
    pub(crate) ip_anunciado: IpAddr,
    pub(crate) portas: Option<RangeInclusive<u16>>,
    pub(crate) teto_alocacoes: usize,
    pub(crate) teto_mes: u64,
    /// Bytes no mês por conta, no modo de serviço.
    pub(crate) teto_por_conta: Option<u64>,
}

struct Alocacao {
    usuario: String,
    /// Quem paga a banda (o modo de serviço).
    conta: Option<Conta>,
    /// O padrão do outro lado do par: o único destino permitido.
    outro: SocketAddr,
    soquete: Arc<UdpSocket>,
    vence: Instant,
    /// Por IP, como manda o RFC; o padrão `outro` também tem de casar.
    permissoes: HashMap<IpAddr, Instant>,
    canais: HashMap<u16, (SocketAddr, Instant)>,
    /// O Allocate que a criou e a resposta, para uma retransmissão.
    transacao: [u8; 12],
    resposta: Vec<u8>,
    parar: Arc<AtomicBool>,
}

impl Alocacao {
    fn permite(&self, par: SocketAddr, agora: Instant) -> bool {
        casa(self.outro, par)
            && self
                .permissoes
                .get(&par.ip().to_canonical())
                .is_some_and(|v| *v > agora)
    }

    fn canal_do_par(&self, par: SocketAddr, agora: Instant) -> Option<u16> {
        self.canais
            .iter()
            .find(|(_, (p, v))| mesmo_endereco(*p, par) && *v > agora)
            .map(|(n, _)| *n)
    }
}

fn mesmo_endereco(a: SocketAddr, b: SocketAddr) -> bool {
    a.ip().to_canonical() == b.ip().to_canonical() && a.port() == b.port()
}

/// Um endereço na forma que o soquete aceita: IPv4 vira IPv4 mapeado num
/// soquete IPv6 (pilha dupla).
fn para_o_soquete(soquete: &UdpSocket, destino: SocketAddr) -> SocketAddr {
    match (soquete.local_addr().map(|e| e.ip()), destino.ip()) {
        (Ok(IpAddr::V6(_)), IpAddr::V4(v4)) => {
            SocketAddr::new(IpAddr::V6(v4.to_ipv6_mapped()), destino.port())
        }
        _ => destino,
    }
}

/// O estado do repasse, atrás do `Mutex`.
pub(crate) struct Estado {
    credenciais: Credenciais,
    limites: Limites,
    alocacoes: HashMap<SocketAddr, Alocacao>,
    usado_no_mes: u64,
    /// Bytes no mês por conta (o modo de serviço).
    por_conta: HashMap<Conta, u64>,
    banda: Balde,
    desafios: HashMap<IpAddr, Balde>,
    /// As linhas das alocações, para o `encerrar` esperar por todas.
    linhas: Vec<JoinHandle<()>>,
    indicacoes: u64,
}

/// O que as linhas dividem.
pub(crate) struct Compartilhado {
    estado: Mutex<Estado>,
    pub(crate) parar: AtomicBool,
    escuta: UdpSocket,
}

impl Compartilhado {
    pub(crate) fn novo(
        escuta: UdpSocket,
        credenciais: Credenciais,
        limites: Limites,
        teto_banda: u64,
        usado_no_mes: u64,
        por_conta: HashMap<Conta, u64>,
    ) -> Compartilhado {
        Compartilhado {
            estado: Mutex::new(Estado {
                credenciais,
                limites,
                alocacoes: HashMap::new(),
                usado_no_mes,
                por_conta,
                banda: Balde::novo(teto_banda, Instant::now()),
                desafios: HashMap::new(),
                linhas: Vec::new(),
                indicacoes: 0,
            }),
            parar: AtomicBool::new(false),
            escuta,
        }
    }

    /// O estado, mesmo que uma linha tenha entrado em pânico com ele na mão:
    /// os campos continuam coerentes entre si a cada passo.
    pub(crate) fn estado(&self) -> MutexGuard<'_, Estado> {
        self.estado.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Estado {
    pub(crate) fn emitir(
        &mut self,
        par: [SocketAddr; 2],
        validade: Duration,
        conta: Option<Conta>,
    ) -> (String, String) {
        self.credenciais
            .emitir(par, validade, conta, Instant::now())
    }

    pub(crate) fn por_conta(&self) -> &HashMap<Conta, u64> {
        &self.por_conta
    }

    pub(crate) fn zerar_contas(&mut self) {
        self.por_conta.clear();
    }

    /// A conta já passou do teto dela?
    pub(crate) fn conta_no_teto(&self, conta: &Conta) -> bool {
        self.limites
            .teto_por_conta
            .is_some_and(|teto| self.por_conta.get(conta).copied().unwrap_or(0) >= teto)
    }

    pub(crate) fn usado_no_mes(&self) -> u64 {
        self.usado_no_mes
    }

    pub(crate) fn alocacoes(&self) -> usize {
        self.alocacoes.len()
    }

    /// Para todas as alocações e devolve as linhas para quem vai esperar.
    pub(crate) fn desmontar(&mut self) -> Vec<JoinHandle<()>> {
        for a in self.alocacoes.values() {
            a.parar.store(true, Ordering::Relaxed);
        }
        self.alocacoes.clear();
        std::mem::take(&mut self.linhas)
    }

    /// Cabe passar `entrada + saida` bytes? Se cabe, já conta no mês, na
    /// banda e na conta de quem paga (o modo de serviço).
    fn pode_passar(
        &mut self,
        entrada: usize,
        saida: usize,
        conta: Option<Conta>,
        agora: Instant,
    ) -> bool {
        let total = (entrada as u64).saturating_add(saida as u64);
        if self.usado_no_mes.saturating_add(total) > self.limites.teto_mes {
            return false;
        }
        let da_conta = conta.map(|c| self.por_conta.get(&c).copied().unwrap_or(0));
        if let (Some(usado), Some(teto)) = (da_conta, self.limites.teto_por_conta) {
            if usado.saturating_add(total) > teto {
                return false;
            }
        }
        if !self.banda.tirar(total, agora) {
            return false;
        }
        self.usado_no_mes += total;
        if let Some(c) = conta {
            let usado = self.por_conta.entry(c).or_insert(0);
            *usado = usado.saturating_add(total);
        }
        true
    }

    fn varrer(&mut self, agora: Instant) {
        self.credenciais.varrer(agora);
        self.alocacoes.retain(|_, a| {
            let viva = a.vence > agora;
            if !viva {
                a.parar.store(true, Ordering::Relaxed);
            }
            viva
        });
        for a in self.alocacoes.values_mut() {
            a.permissoes.retain(|_, v| *v > agora);
            a.canais.retain(|_, (_, v)| *v > agora);
        }
        self.linhas.retain(|l| !l.is_finished());
    }

    fn pode_desafiar(&mut self, de: SocketAddr, agora: Instant) -> bool {
        if !self.credenciais.alguma_casa(de, agora) {
            return false;
        }
        if self.desafios.len() >= TETO_DE_IPS_DESAFIADOS {
            self.desafios.clear();
        }
        self.desafios
            .entry(de.ip().to_canonical())
            .or_insert_with(|| Balde::novo(DESAFIOS_POR_SEGUNDO, agora))
            .tirar(1, agora)
    }

    /// O 401 ou o 438, com o REALM e uma NONCE nova — só a quem está num par e
    /// dentro da cota de desafios. Aos outros, silêncio.
    fn desafiar(
        &mut self,
        m: &Mensagem<'_>,
        de: SocketAddr,
        codigo: u16,
        agora: Instant,
    ) -> Option<Vec<u8>> {
        if !self.pode_desafiar(de, agora) {
            return None;
        }
        let nonce = self.credenciais.nonce(de, agora);
        let mut e = Escritor::novo(m.metodo, Classe::Erro, m.transacao);
        e.erro(codigo)
            .atributo(atributo::REALM, self.credenciais.realm().as_bytes())
            .atributo(atributo::NONCE, nonce.as_bytes());
        Some(e.digital())
    }

    /// Confere a credencial de longo prazo. `Err` leva a resposta (ou o
    /// silêncio) para quem não passou.
    fn autenticar(
        &mut self,
        m: &Mensagem<'_>,
        de: SocketAddr,
        agora: Instant,
    ) -> Result<Autenticado, Option<Vec<u8>>> {
        let (Some(usuario), Some(realm), Some(nonce), true) = (
            m.atributo(atributo::USERNAME),
            m.atributo(atributo::REALM),
            m.atributo(atributo::NONCE),
            m.tem_integridade(),
        ) else {
            return Err(self.desafiar(m, de, 401, agora));
        };
        if realm != self.credenciais.realm().as_bytes() {
            return Err(self.desafiar(m, de, 401, agora));
        }
        if !self.credenciais.nonce_vale(nonce, de, agora) {
            return Err(self.desafiar(m, de, 438, agora));
        }
        let Ok(usuario) = std::str::from_utf8(usuario) else {
            return Err(self.desafiar(m, de, 401, agora));
        };
        let Some(emitida) = self.credenciais.valida(usuario, agora) else {
            return Err(self.desafiar(m, de, 401, agora));
        };
        // Quem não é nenhum dos dois lados não ouve nada, nem com a senha.
        let Some(outro) = emitida.outro_lado(de) else {
            return Err(None);
        };
        let chave = emitida.chave;
        if !m.confere_integridade(&chave) {
            return Err(self.desafiar(m, de, 401, agora));
        }
        Ok(Autenticado {
            usuario: usuario.to_owned(),
            chave,
            outro,
            conta: emitida.conta,
        })
    }
}

struct Autenticado {
    usuario: String,
    chave: [u8; 16],
    outro: SocketAddr,
    conta: Option<Conta>,
}

fn sucesso(m: &Mensagem<'_>) -> Escritor {
    Escritor::novo(m.metodo, Classe::Sucesso, m.transacao)
}

fn falha(m: &Mensagem<'_>, codigo: u16, chave: &[u8; 16]) -> Vec<u8> {
    let mut e = Escritor::novo(m.metodo, Classe::Erro, m.transacao);
    e.erro(codigo).integridade(chave);
    e.digital()
}

fn conhecido(t: u16) -> bool {
    use atributo::*;
    matches!(
        t,
        USERNAME
            | MESSAGE_INTEGRITY
            | MESSAGE_INTEGRITY_SHA256
            | REALM
            | NONCE
            | LIFETIME
            | XOR_PEER_ADDRESS
            | DATA
            | CHANNEL_NUMBER
            | REQUESTED_TRANSPORT
            | REQUESTED_ADDRESS_FAMILY
            | DONT_FRAGMENT
    )
}

fn vida_pedida(m: &Mensagem<'_>) -> Option<u32> {
    let v = m.atributo(atributo::LIFETIME)?;
    let b: [u8; 4] = v.try_into().ok()?;
    Some(u32::from_be_bytes(b))
}

fn vida(pedida: Option<u32>) -> u32 {
    pedida
        .unwrap_or(VIDA_PADRAO)
        .clamp(VIDA_PADRAO, VIDA_MAXIMA)
}

fn abrir_soquete(ip: IpAddr, portas: &Option<RangeInclusive<u16>>) -> Option<UdpSocket> {
    let soquete = match portas {
        Some(faixa) => faixa
            .clone()
            .find_map(|p| UdpSocket::bind(SocketAddr::new(ip, p)).ok())?,
        None => UdpSocket::bind(SocketAddr::new(ip, 0)).ok()?,
    };
    soquete.set_read_timeout(Some(ACORDAR)).ok()?;
    Some(soquete)
}

/// O laço da porta de escuta, até `parar`.
pub(crate) fn escutar(c: Arc<Compartilhado>) {
    let mut buf = [0u8; TAMANHO_MAXIMO];
    let mut varrido = Instant::now();
    while !c.parar.load(Ordering::Relaxed) {
        // Erro de recepção (o tempo de espera, ou o ICMP que o Windows devolve
        // como erro no UDP) não para o laço.
        if let Ok((n, de)) = c.escuta.recv_from(&mut buf) {
            if let Some(d) = buf.get(..n) {
                tratar(&c, d, de);
            }
        }
        if varrido.elapsed() >= VARRER {
            c.estado().varrer(Instant::now());
            varrido = Instant::now();
        }
    }
}

fn tratar(c: &Arc<Compartilhado>, d: &[u8], de: SocketAddr) {
    let Some(&primeiro) = d.first() else { return };
    if (0x40..=0x4F).contains(&primeiro) {
        canal_do_cliente(c, d, de);
        return;
    }
    let Some(m) = stun::ler(d) else { return };
    let resposta = match (m.classe, m.metodo) {
        (
            Classe::Pedido,
            metodo::ALLOCATE | metodo::REFRESH | metodo::CREATE_PERMISSION | metodo::CHANNEL_BIND,
        ) => pedido(c, &m, de),
        (Classe::Indicacao, metodo::SEND) => {
            enviar(c, &m, d.len(), de);
            None
        }
        // Binding e o resto: o repasse não é um servidor STUN aberto.
        _ => None,
    };
    if let Some(r) = resposta {
        let _ = c.escuta.send_to(&r, de);
    }
}

fn pedido(c: &Arc<Compartilhado>, m: &Mensagem<'_>, de: SocketAddr) -> Option<Vec<u8>> {
    let agora = Instant::now();
    let mut e = c.estado();
    let auth = match e.autenticar(m, de, agora) {
        Ok(a) => a,
        Err(resposta) => return resposta,
    };
    let desconhecidos: Vec<u16> = m
        .tipos()
        .filter(|t| *t < 0x8000 && !conhecido(*t))
        .collect();
    if !desconhecidos.is_empty() {
        let lista: Vec<u8> = desconhecidos.iter().flat_map(|t| t.to_be_bytes()).collect();
        let mut r = Escritor::novo(m.metodo, Classe::Erro, m.transacao);
        r.erro(420)
            .atributo(atributo::UNKNOWN_ATTRIBUTES, &lista)
            .integridade(&auth.chave);
        return Some(r.digital());
    }
    Some(match m.metodo {
        metodo::ALLOCATE => alocar(c, &mut e, m, de, &auth, agora),
        metodo::REFRESH => renovar(&mut e, m, de, &auth, agora),
        metodo::CREATE_PERMISSION => permitir(&mut e, m, de, &auth, agora),
        _ => ligar_canal(&mut e, m, de, &auth, agora),
    })
}

fn alocar(
    c: &Arc<Compartilhado>,
    e: &mut Estado,
    m: &Mensagem<'_>,
    de: SocketAddr,
    auth: &Autenticado,
    agora: Instant,
) -> Vec<u8> {
    if let Some(a) = e.alocacoes.get(&de) {
        if a.transacao == m.transacao && a.usuario == auth.usuario {
            return a.resposta.clone();
        }
        return falha(m, 437, &auth.chave);
    }
    match m.atributo(atributo::REQUESTED_TRANSPORT) {
        None => return falha(m, 400, &auth.chave),
        Some(v) if v.first() != Some(&17) => return falha(m, 442, &auth.chave),
        Some(_) => {}
    }
    if let Some(v) = m.atributo(atributo::REQUESTED_ADDRESS_FAMILY) {
        let quer_v4 = v.first() == Some(&0x01);
        if quer_v4 != e.limites.ip_anunciado.is_ipv4() {
            return falha(m, 440, &auth.chave);
        }
    }
    if e.alocacoes.values().any(|a| a.usuario == auth.usuario) {
        return falha(m, 486, &auth.chave);
    }
    if e.alocacoes.len() >= e.limites.teto_alocacoes
        || e.usado_no_mes >= e.limites.teto_mes
        || auth.conta.is_some_and(|c| e.conta_no_teto(&c))
    {
        return falha(m, 508, &auth.chave);
    }
    let Some(soquete) = abrir_soquete(e.limites.ip_de_escuta, &e.limites.portas) else {
        return falha(m, 508, &auth.chave);
    };
    let Ok(local) = soquete.local_addr() else {
        return falha(m, 508, &auth.chave);
    };
    let soquete = Arc::new(soquete);
    let segundos = vida(vida_pedida(m));
    let repassado = SocketAddr::new(e.limites.ip_anunciado, local.port());
    let mut r = sucesso(m);
    r.endereco(atributo::XOR_RELAYED_ADDRESS, repassado)
        .atributo(atributo::LIFETIME, &segundos.to_be_bytes())
        .endereco(atributo::XOR_MAPPED_ADDRESS, de)
        .integridade(&auth.chave);
    let resposta = r.digital();
    let parar = Arc::new(AtomicBool::new(false));
    let linha = {
        let c = Arc::clone(c);
        let soquete = Arc::clone(&soquete);
        let parar = Arc::clone(&parar);
        std::thread::Builder::new()
            .name("seele-repasse-par".into())
            .spawn(move || ouvir_o_par(&c, &soquete, de, &parar))
    };
    let Ok(linha) = linha else {
        return falha(m, 508, &auth.chave);
    };
    e.linhas.push(linha);
    e.alocacoes.insert(
        de,
        Alocacao {
            usuario: auth.usuario.clone(),
            conta: auth.conta,
            outro: auth.outro,
            soquete,
            vence: agora + Duration::from_secs(u64::from(segundos)),
            permissoes: HashMap::new(),
            canais: HashMap::new(),
            transacao: m.transacao,
            resposta: resposta.clone(),
            parar,
        },
    );
    resposta
}

/// A alocação de `de`, se é de quem se autenticou. `Err` leva a falha.
fn alocacao_de<'e>(
    e: &'e mut Estado,
    m: &Mensagem<'_>,
    de: SocketAddr,
    auth: &Autenticado,
) -> Result<&'e mut Alocacao, Vec<u8>> {
    match e.alocacoes.get_mut(&de) {
        None => Err(falha(m, 437, &auth.chave)),
        Some(a) if a.usuario != auth.usuario => Err(falha(m, 441, &auth.chave)),
        Some(a) => Ok(a),
    }
}

fn renovar(
    e: &mut Estado,
    m: &Mensagem<'_>,
    de: SocketAddr,
    auth: &Autenticado,
    agora: Instant,
) -> Vec<u8> {
    let a = match alocacao_de(e, m, de, auth) {
        Ok(a) => a,
        Err(f) => return f,
    };
    let segundos = match vida_pedida(m) {
        Some(0) => {
            a.parar.store(true, Ordering::Relaxed);
            e.alocacoes.remove(&de);
            0
        }
        pedida => {
            let s = vida(pedida);
            a.vence = agora + Duration::from_secs(u64::from(s));
            s
        }
    };
    let mut r = sucesso(m);
    r.atributo(atributo::LIFETIME, &segundos.to_be_bytes())
        .integridade(&auth.chave);
    r.digital()
}

fn permitir(
    e: &mut Estado,
    m: &Mensagem<'_>,
    de: SocketAddr,
    auth: &Autenticado,
    agora: Instant,
) -> Vec<u8> {
    let a = match alocacao_de(e, m, de, auth) {
        Ok(a) => a,
        Err(f) => return f,
    };
    let pares: Option<Vec<SocketAddr>> = m
        .todos(atributo::XOR_PEER_ADDRESS)
        .map(|v| stun::ler_endereco_xor(v, &m.transacao))
        .collect();
    let Some(pares) = pares.filter(|p| !p.is_empty()) else {
        return falha(m, 400, &auth.chave);
    };
    // Um destino fora do par recusa o pedido inteiro, sem instalar nenhum.
    if pares.iter().any(|p| !casa(a.outro, *p)) {
        return falha(m, 403, &auth.chave);
    }
    for p in pares {
        a.permissoes
            .insert(p.ip().to_canonical(), agora + VIDA_DA_PERMISSAO);
    }
    let mut r = sucesso(m);
    r.integridade(&auth.chave);
    r.digital()
}

fn ligar_canal(
    e: &mut Estado,
    m: &Mensagem<'_>,
    de: SocketAddr,
    auth: &Autenticado,
    agora: Instant,
) -> Vec<u8> {
    let a = match alocacao_de(e, m, de, auth) {
        Ok(a) => a,
        Err(f) => return f,
    };
    let numero = m
        .atributo(atributo::CHANNEL_NUMBER)
        .and_then(|v| Some(u16::from_be_bytes([*v.first()?, *v.get(1)?])))
        .filter(|n| stun::numero_de_canal_valido(*n));
    let par = m
        .atributo(atributo::XOR_PEER_ADDRESS)
        .and_then(|v| stun::ler_endereco_xor(v, &m.transacao));
    let (Some(numero), Some(par)) = (numero, par) else {
        return falha(m, 400, &auth.chave);
    };
    if !casa(a.outro, par) {
        return falha(m, 403, &auth.chave);
    }
    let canal_de_outro = a
        .canais
        .get(&numero)
        .is_some_and(|(p, _)| !mesmo_endereco(*p, par));
    let par_em_outro = a
        .canais
        .iter()
        .any(|(n, (p, _))| *n != numero && mesmo_endereco(*p, par));
    if canal_de_outro || par_em_outro {
        return falha(m, 400, &auth.chave);
    }
    a.canais.insert(numero, (par, agora + VIDA_DO_CANAL));
    a.permissoes
        .insert(par.ip().to_canonical(), agora + VIDA_DA_PERMISSAO);
    let mut r = sucesso(m);
    r.integridade(&auth.chave);
    r.digital()
}

/// Send indication: o cliente manda dados ao par, pelo endereço repassado.
fn enviar(c: &Compartilhado, m: &Mensagem<'_>, tamanho: usize, de: SocketAddr) {
    let agora = Instant::now();
    let mut e = c.estado();
    let (Some(par), Some(dados)) = (
        m.atributo(atributo::XOR_PEER_ADDRESS)
            .and_then(|v| stun::ler_endereco_xor(v, &m.transacao)),
        m.atributo(atributo::DATA),
    ) else {
        return;
    };
    let Some(a) = e.alocacoes.get(&de) else {
        return;
    };
    if !a.permite(par, agora) {
        return;
    }
    let soquete = Arc::clone(&a.soquete);
    let conta = a.conta;
    if e.pode_passar(tamanho, dados.len(), conta, agora) {
        let _ = soquete.send_to(dados, para_o_soquete(&soquete, par));
    }
}

/// ChannelData do cliente: os dados vão ao par ligado ao canal.
fn canal_do_cliente(c: &Compartilhado, d: &[u8], de: SocketAddr) {
    let Some((numero, dados)) = stun::ler_canal(d) else {
        return;
    };
    let agora = Instant::now();
    let mut e = c.estado();
    let Some(a) = e.alocacoes.get(&de) else {
        return;
    };
    let Some((par, vence)) = a.canais.get(&numero).copied() else {
        return;
    };
    if vence <= agora || !a.permite(par, agora) {
        return;
    }
    let soquete = Arc::clone(&a.soquete);
    let conta = a.conta;
    if e.pode_passar(d.len(), dados.len(), conta, agora) {
        let _ = soquete.send_to(dados, para_o_soquete(&soquete, par));
    }
}

/// O laço de uma alocação: o que chega no endereço repassado vai ao cliente,
/// se vier do par e com permissão. Um datagrama que entra é, no máximo, um que
/// sai.
fn ouvir_o_par(
    c: &Compartilhado,
    soquete: &Arc<UdpSocket>,
    cliente: SocketAddr,
    parar: &AtomicBool,
) {
    let mut buf = [0u8; TAMANHO_MAXIMO];
    while !parar.load(Ordering::Relaxed) && !c.parar.load(Ordering::Relaxed) {
        let Ok((n, de)) = soquete.recv_from(&mut buf) else {
            continue;
        };
        let Some(dados) = buf.get(..n) else { continue };
        let agora = Instant::now();
        let mut e = c.estado();
        let Some(a) = e
            .alocacoes
            .get(&cliente)
            .filter(|a| Arc::ptr_eq(&a.soquete, soquete))
        else {
            return;
        };
        if !a.permite(de, agora) {
            continue;
        }
        let conta = a.conta;
        let mensagem = match a.canal_do_par(de, agora) {
            Some(numero) => stun::escrever_canal(numero, dados),
            None => {
                e.indicacoes += 1;
                let mut transacao = [0u8; 12];
                if let Some(cauda) = transacao.get_mut(4..) {
                    cauda.copy_from_slice(&e.indicacoes.to_be_bytes());
                }
                let mut w = Escritor::novo(metodo::DATA, Classe::Indicacao, transacao);
                w.endereco(atributo::XOR_PEER_ADDRESS, de)
                    .atributo(atributo::DATA, dados);
                w.digital()
            }
        };
        if e.pode_passar(n, mensagem.len(), conta, agora) {
            let _ = c.escuta.send_to(&mensagem, cliente);
        }
    }
}
