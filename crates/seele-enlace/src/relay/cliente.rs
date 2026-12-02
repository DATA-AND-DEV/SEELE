//! **O cliente TURN de uma alocação**, sem I/O: o subconjunto do RFC 8656
//! sobre UDP que uma ligação precisa.
//!
//! - **Allocate** com a credencial de longo prazo: o primeiro pedido vai sem
//!   ela, o servidor responde 401 com REALM e NONCE, e o segundo vai com
//!   USERNAME, REALM, NONCE e MESSAGE-INTEGRITY. Um 438 (nonce velho) troca o
//!   nonce e repete, até [`RECUSAS_DE_NONCE`] vezes.
//! - **Refresh** antes de vencer ([`renovar_depois_de`]), e com vida zero para
//!   liberar.
//! - **CreatePermission** só para os IPs que a ligação usa: os do par que quem
//!   chama conhece ([`ClienteTurn::permitir`]) e os destinos que o ICE pede.
//! - **ChannelBind/ChannelData** para cada destino, com Send/Data indication
//!   como recuo enquanto o canal não está vinculado.
//!
//! **Toda resposta a um pedido autenticado tem de trazer o MESSAGE-INTEGRITY
//! certo**, e uma que não traz é largada (a transação continua esperando a
//! verdadeira). As indicações Data e o ChannelData só entregam o que vem de um
//! IP com permissão: o servidor já filtra, e este lado confere de novo.

use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, SocketAddr};
use std::time::{Duration, Instant};

use super::stun::{self, atributo, metodo, Classe, Escrita, Mensagem};
use super::FalhaDoRelay;

/// O primeiro intervalo de retransmissão de um pedido.
pub(crate) const RTO_INICIAL: Duration = Duration::from_millis(250);
/// O maior intervalo de retransmissão.
pub(crate) const RTO_MAXIMO: Duration = Duration::from_secs(1);
/// Quantas vezes um pedido sai antes de se desistir dele.
pub(crate) const TENTATIVAS: u32 = 6;
/// A vida que o Allocate e o Refresh pedem, em segundos (o padrão do RFC).
pub(crate) const VIDA_PEDIDA: u32 = 600;
/// Uma permissão dura 300 s no servidor; ela é renovada antes.
pub(crate) const RENOVAR_PERMISSAO: Duration = Duration::from_secs(240);
/// Um canal dura 600 s no servidor; ele é renovado antes.
pub(crate) const RENOVAR_CANAL: Duration = Duration::from_secs(540);
/// Quantos destinos (canais e permissões) uma alocação atende. Uma ligação
/// tem poucos: os endereços do anfitrião e o refletido dele.
pub(crate) const MAX_DESTINOS: usize = 16;
/// Quantos 438 seguidos se aceitam antes de desistir.
pub(crate) const RECUSAS_DE_NONCE: u8 = 3;

/// Quando renovar uma alocação que o servidor deu por `vida` segundos: um
/// minuto antes de vencer, ou na metade para vidas curtas.
pub(crate) fn renovar_depois_de(vida: u32) -> Duration {
    let vida = Duration::from_secs(u64::from(vida));
    vida.saturating_sub(Duration::from_secs(60))
        .max(vida / 2)
        .max(Duration::from_secs(1))
}

/// Onde a alocação está.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Estado {
    /// O Allocate saiu e não voltou ainda.
    Alocando,
    /// Alocada: o endereço no relay, e o desta ponta como o servidor o viu.
    Pronto {
        relayed: SocketAddr,
        mapeado: Option<SocketAddr>,
    },
    /// Não deu, ou caiu.
    Falhou(FalhaDoRelay),
    /// Liberada por este lado.
    Liberado,
}

/// O que um pedido pede, para montá-lo de novo com outro nonce.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Corpo {
    Alocar,
    Renovar { vida: u32 },
    Permitir(Vec<IpAddr>),
    Vincular { numero: u16, par: SocketAddr },
}

struct Pedido {
    corpo: Corpo,
    bytes: Vec<u8>,
    enviado: Instant,
    rto: Duration,
    tentativas: u32,
    autenticado: bool,
}

/// O que chegou do servidor.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Chegada {
    /// Nada para cima: uma resposta, ou algo largado.
    Nada,
    /// Um datagrama de um par, pelo relay.
    Dados { de: SocketAddr, dados: Vec<u8> },
}

#[derive(Debug, Clone, Copy)]
struct Permissao {
    /// Até quando ela vale sem renovar; `None` enquanto não foi confirmada.
    renovar_em: Option<Instant>,
    pedida: bool,
}

#[derive(Debug, Clone, Copy)]
struct Canal {
    numero: u16,
    renovar_em: Option<Instant>,
    pedido: bool,
}

/// Uma alocação num servidor TURN, como máquina de estados.
pub(crate) struct ClienteTurn {
    usuario: String,
    senha: String,
    realm: Option<String>,
    nonce: Option<String>,
    chave: Option<[u8; 16]>,
    estado: Estado,
    pedidos: HashMap<[u8; 12], Pedido>,
    permissoes: HashMap<IpAddr, Permissao>,
    canais: HashMap<SocketAddr, Canal>,
    por_numero: HashMap<u16, SocketAddr>,
    proximo_numero: u16,
    saida: VecDeque<Vec<u8>>,
    recusas_de_nonce: u8,
    renovar_em: Option<Instant>,
}

impl ClienteTurn {
    /// Uma alocação nova: o primeiro Allocate já está na saída.
    pub(crate) fn novo(usuario: String, senha: String, agora: Instant) -> Self {
        let mut cliente = Self {
            usuario,
            senha,
            realm: None,
            nonce: None,
            chave: None,
            estado: Estado::Alocando,
            pedidos: HashMap::new(),
            permissoes: HashMap::new(),
            canais: HashMap::new(),
            por_numero: HashMap::new(),
            proximo_numero: *stun::CANAIS.start(),
            saida: VecDeque::new(),
            recusas_de_nonce: 0,
            renovar_em: None,
        };
        cliente.pedir(Corpo::Alocar, agora);
        cliente
    }

    pub(crate) fn estado(&self) -> &Estado {
        &self.estado
    }

    /// O endereço no relay, se a alocação está pronta.
    pub(crate) fn relayed(&self) -> Option<SocketAddr> {
        match self.estado {
            Estado::Pronto { relayed, .. } => Some(relayed),
            _ => None,
        }
    }

    /// O próximo datagrama para o servidor.
    pub(crate) fn proxima_saida(&mut self) -> Option<Vec<u8>> {
        self.saida.pop_front()
    }

    /// Se alguma permissão pedida ainda não voltou.
    pub(crate) fn esperando_permissao(&self) -> bool {
        self.permissoes
            .values()
            .any(|p| p.pedida && p.renovar_em.is_none())
    }

    fn montar(&self, corpo: &Corpo, transacao: [u8; 12]) -> (Vec<u8>, bool) {
        let escrita = match corpo {
            Corpo::Alocar => Escrita::nova(metodo::ALLOCATE, Classe::Pedido, transacao)
                .atributo(atributo::REQUESTED_TRANSPORT, &[17, 0, 0, 0])
                .u32(atributo::LIFETIME, VIDA_PEDIDA),
            Corpo::Renovar { vida } => Escrita::nova(metodo::REFRESH, Classe::Pedido, transacao)
                .u32(atributo::LIFETIME, *vida),
            Corpo::Permitir(ips) => ips.iter().fold(
                Escrita::nova(metodo::CREATE_PERMISSION, Classe::Pedido, transacao),
                |escrita, ip| {
                    escrita.endereco_xor(atributo::XOR_PEER_ADDRESS, SocketAddr::new(*ip, 0))
                },
            ),
            Corpo::Vincular { numero, par } => {
                let [alto, baixo] = numero.to_be_bytes();
                Escrita::nova(metodo::CHANNEL_BIND, Classe::Pedido, transacao)
                    .atributo(atributo::CHANNEL_NUMBER, &[alto, baixo, 0, 0])
                    .endereco_xor(atributo::XOR_PEER_ADDRESS, *par)
            }
        };
        match (&self.chave, &self.realm, &self.nonce) {
            (Some(chave), Some(realm), Some(nonce)) => (
                escrita
                    .atributo(atributo::USERNAME, self.usuario.as_bytes())
                    .atributo(atributo::REALM, realm.as_bytes())
                    .atributo(atributo::NONCE, nonce.as_bytes())
                    .integridade(chave)
                    .bytes(),
                true,
            ),
            _ => (escrita.bytes(), false),
        }
    }

    fn pedir(&mut self, corpo: Corpo, agora: Instant) {
        let transacao: [u8; 12] = rand::random();
        let (bytes, autenticado) = self.montar(&corpo, transacao);
        self.saida.push_back(bytes.clone());
        self.pedidos.insert(
            transacao,
            Pedido {
                corpo,
                bytes,
                enviado: agora,
                rto: RTO_INICIAL,
                tentativas: 1,
                autenticado,
            },
        );
    }

    /// Pede permissão para estes IPs (os que ainda não têm nem esperam uma).
    pub(crate) fn permitir(&mut self, ips: &[IpAddr], agora: Instant) {
        let mut novos = Vec::new();
        for ip in ips {
            let ip = ip.to_canonical();
            if self.permissoes.contains_key(&ip)
                || novos.contains(&ip)
                || self.permissoes.len() + novos.len() >= MAX_DESTINOS
            {
                continue;
            }
            novos.push(ip);
        }
        if novos.is_empty() {
            return;
        }
        for ip in &novos {
            self.permissoes.insert(
                *ip,
                Permissao {
                    renovar_em: None,
                    pedida: true,
                },
            );
        }
        if matches!(self.estado, Estado::Pronto { .. }) {
            self.pedir(Corpo::Permitir(novos), agora);
        }
    }

    /// Embrulha um datagrama para `destino`: ChannelData se o canal está
    /// vinculado, senão uma Send indication (e o canal é pedido). `None`
    /// quando a alocação não está pronta.
    pub(crate) fn embrulhar(
        &mut self,
        agora: Instant,
        destino: SocketAddr,
        dados: &[u8],
    ) -> Option<Vec<u8>> {
        if !matches!(self.estado, Estado::Pronto { .. }) {
            return None;
        }
        if !self.permissoes.contains_key(&destino.ip().to_canonical()) {
            self.permitir(&[destino.ip()], agora);
        }
        match self.canais.get(&destino) {
            Some(canal) if canal.renovar_em.is_some() => {
                return Some(stun::channel_data(canal.numero, dados));
            }
            Some(_) => {}
            None if self.canais.len() < MAX_DESTINOS
                && stun::CANAIS.contains(&self.proximo_numero) =>
            {
                let numero = self.proximo_numero;
                self.proximo_numero += 1;
                self.canais.insert(
                    destino,
                    Canal {
                        numero,
                        renovar_em: None,
                        pedido: true,
                    },
                );
                self.por_numero.insert(numero, destino);
                self.pedir(
                    Corpo::Vincular {
                        numero,
                        par: destino,
                    },
                    agora,
                );
            }
            None => {}
        }
        Some(
            Escrita::nova(metodo::SEND, Classe::Indicacao, rand::random())
                .endereco_xor(atributo::XOR_PEER_ADDRESS, destino)
                .atributo(atributo::DATA, dados)
                .bytes(),
        )
    }

    /// Um datagrama que veio do servidor.
    pub(crate) fn chegou(&mut self, agora: Instant, bytes: &[u8]) -> Chegada {
        if bytes.first().copied().is_some_and(stun::e_channel_data) {
            let Some((numero, dados)) = stun::ler_channel_data(bytes) else {
                return Chegada::Nada;
            };
            return match self.por_numero.get(&numero) {
                Some(de) if self.tem_permissao(de.ip()) => Chegada::Dados {
                    de: *de,
                    dados: dados.to_vec(),
                },
                _ => Chegada::Nada,
            };
        }
        let Some(mensagem) = Mensagem::ler(bytes) else {
            return Chegada::Nada;
        };
        match mensagem.classe {
            Classe::Indicacao if mensagem.metodo == metodo::DATA => {
                let (Some(de), Some(dados)) = (
                    mensagem.endereco_xor(atributo::XOR_PEER_ADDRESS),
                    mensagem.atributo(atributo::DATA),
                ) else {
                    return Chegada::Nada;
                };
                if !self.tem_permissao(de.ip()) {
                    return Chegada::Nada;
                }
                Chegada::Dados {
                    de,
                    dados: dados.to_vec(),
                }
            }
            Classe::Sucesso | Classe::Erro => {
                self.resposta(agora, &mensagem);
                Chegada::Nada
            }
            _ => Chegada::Nada,
        }
    }

    fn tem_permissao(&self, ip: IpAddr) -> bool {
        self.permissoes.contains_key(&ip.to_canonical())
    }

    fn resposta(&mut self, agora: Instant, mensagem: &Mensagem<'_>) {
        let Some(pedido) = self.pedidos.get(&mensagem.transacao) else {
            return;
        };
        // A resposta a um pedido autenticado tem de provar que é do servidor.
        // Um 401 ou 438 não traz integridade (o servidor não confia no nonce
        // de quem pediu), e é tratado pelo que diz, sem mudar nada de quem já
        // estava alocado.
        let autenticada = match &self.chave {
            Some(chave) => mensagem.confere(chave),
            None => false,
        };
        let codigo = mensagem.erro().map(|(codigo, _)| codigo);
        let reautenticacao = matches!(codigo, Some(401 | 438));
        if pedido.autenticado && !autenticada && !reautenticacao {
            return;
        }
        let Some(pedido) = self.pedidos.remove(&mensagem.transacao) else {
            return;
        };
        match mensagem.classe {
            Classe::Sucesso => self.sucesso(agora, pedido.corpo, mensagem),
            _ => self.erro(agora, pedido, codigo.unwrap_or(0), mensagem),
        }
    }

    fn sucesso(&mut self, agora: Instant, corpo: Corpo, mensagem: &Mensagem<'_>) {
        self.recusas_de_nonce = 0;
        match corpo {
            Corpo::Alocar => {
                let Some(relayed) = mensagem.endereco_xor(atributo::XOR_RELAYED_ADDRESS) else {
                    self.estado = Estado::Falhou(FalhaDoRelay::Protocolo(
                        "o Allocate voltou sem XOR-RELAYED-ADDRESS".into(),
                    ));
                    return;
                };
                let vida = mensagem.u32(atributo::LIFETIME).unwrap_or(VIDA_PEDIDA);
                self.estado = Estado::Pronto {
                    relayed,
                    mapeado: mensagem.endereco_xor(atributo::XOR_MAPPED_ADDRESS),
                };
                self.renovar_em = Some(agora + renovar_depois_de(vida));
                // As permissões pedidas antes de a alocação existir saem agora.
                let esperando: Vec<IpAddr> = self
                    .permissoes
                    .iter()
                    .filter(|(_, p)| p.renovar_em.is_none())
                    .map(|(ip, _)| *ip)
                    .collect();
                if !esperando.is_empty() {
                    self.pedir(Corpo::Permitir(esperando), agora);
                }
            }
            Corpo::Renovar { vida: 0 } => {}
            Corpo::Renovar { .. } => {
                let vida = mensagem.u32(atributo::LIFETIME).unwrap_or(VIDA_PEDIDA);
                self.renovar_em = Some(agora + renovar_depois_de(vida));
            }
            Corpo::Permitir(ips) => {
                for ip in ips {
                    if let Some(p) = self.permissoes.get_mut(&ip) {
                        p.renovar_em = Some(agora + RENOVAR_PERMISSAO);
                        p.pedida = false;
                    }
                }
            }
            Corpo::Vincular { par, .. } => {
                if let Some(canal) = self.canais.get_mut(&par) {
                    canal.renovar_em = Some(agora + RENOVAR_CANAL);
                    canal.pedido = false;
                }
                // O ChannelBind instala (e renova) a permissão do IP também.
                if let Some(p) = self.permissoes.get_mut(&par.ip().to_canonical()) {
                    p.renovar_em = Some(agora + RENOVAR_PERMISSAO);
                    p.pedida = false;
                }
            }
        }
    }

    fn erro(&mut self, agora: Instant, pedido: Pedido, codigo: u16, mensagem: &Mensagem<'_>) {
        let realm = mensagem.texto(atributo::REALM).map(str::to_owned);
        let nonce = mensagem.texto(atributo::NONCE).map(str::to_owned);
        match (codigo, pedido.autenticado) {
            // O desafio do primeiro pedido: agora com a credencial.
            (401, false) => {
                if let (Some(realm), Some(nonce)) = (realm, nonce) {
                    self.chave = Some(stun::chave_longa(&self.usuario, &realm, &self.senha));
                    self.realm = Some(realm);
                    self.nonce = Some(nonce);
                    self.pedir(pedido.corpo, agora);
                    return;
                }
            }
            // Nonce velho (438, ou um 401 com nonce novo): troca e repete.
            (438, _) | (401, true)
                if nonce.is_some()
                    && nonce != self.nonce
                    && self.recusas_de_nonce < RECUSAS_DE_NONCE =>
            {
                self.recusas_de_nonce += 1;
                if let Some(realm) = realm {
                    if Some(&realm) != self.realm.as_ref() {
                        self.chave = Some(stun::chave_longa(&self.usuario, &realm, &self.senha));
                        self.realm = Some(realm);
                    }
                }
                self.nonce = nonce;
                self.pedir(pedido.corpo, agora);
                return;
            }
            _ => {}
        }
        let falha = if codigo == 401 {
            FalhaDoRelay::CredencialRecusada
        } else {
            FalhaDoRelay::Recusado {
                codigo,
                motivo: mensagem.erro().map(|(_, texto)| texto).unwrap_or_default(),
            }
        };
        self.desistir(pedido.corpo, falha);
    }

    /// Um pedido que não deu: o que ele significa para a alocação.
    fn desistir(&mut self, corpo: Corpo, falha: FalhaDoRelay) {
        match corpo {
            Corpo::Alocar | Corpo::Renovar { vida: 1.. } => {
                tracing::info!(%falha, "a alocação no relay não deu ou caiu");
                self.estado = Estado::Falhou(falha);
            }
            Corpo::Renovar { vida: 0 } => {}
            Corpo::Permitir(ips) => {
                tracing::debug!(%falha, ips = ips.len(), "uma permissão no relay foi recusada");
                for ip in ips {
                    self.permissoes.remove(&ip);
                }
            }
            Corpo::Vincular { numero, par } => {
                tracing::debug!(%falha, "um canal no relay foi recusado: segue por Send");
                self.canais.remove(&par);
                self.por_numero.remove(&numero);
            }
        }
    }

    /// O relógio: retransmissões, renovações.
    pub(crate) fn tique(&mut self, agora: Instant) {
        let vencidos: Vec<[u8; 12]> = self
            .pedidos
            .iter()
            .filter(|(_, p)| agora >= p.enviado + p.rto)
            .map(|(t, _)| *t)
            .collect();
        for transacao in vencidos {
            let Some(pedido) = self.pedidos.get_mut(&transacao) else {
                continue;
            };
            if pedido.tentativas >= TENTATIVAS {
                if let Some(pedido) = self.pedidos.remove(&transacao) {
                    self.desistir(pedido.corpo, FalhaDoRelay::SemResposta);
                }
                continue;
            }
            pedido.tentativas += 1;
            pedido.enviado = agora;
            pedido.rto = (pedido.rto * 2).min(RTO_MAXIMO);
            self.saida.push_back(pedido.bytes.clone());
        }
        if !matches!(self.estado, Estado::Pronto { .. }) {
            return;
        }
        let renovando = |corpo: &dyn Fn(&Corpo) -> bool, pedidos: &HashMap<[u8; 12], Pedido>| {
            pedidos.values().any(|p| corpo(&p.corpo))
        };
        if self.renovar_em.is_some_and(|em| agora >= em)
            && !renovando(&|c| matches!(c, Corpo::Renovar { .. }), &self.pedidos)
        {
            self.pedir(Corpo::Renovar { vida: VIDA_PEDIDA }, agora);
        }
        let permissoes: Vec<IpAddr> = self
            .permissoes
            .iter_mut()
            .filter(|(_, p)| !p.pedida && p.renovar_em.is_some_and(|em| agora >= em))
            .map(|(ip, p)| {
                p.pedida = true;
                *ip
            })
            .collect();
        if !permissoes.is_empty() {
            self.pedir(Corpo::Permitir(permissoes), agora);
        }
        let canais: Vec<(u16, SocketAddr)> = self
            .canais
            .iter_mut()
            .filter(|(_, c)| !c.pedido && c.renovar_em.is_some_and(|em| agora >= em))
            .map(|(par, c)| {
                c.pedido = true;
                (c.numero, *par)
            })
            .collect();
        for (numero, par) in canais {
            self.pedir(Corpo::Vincular { numero, par }, agora);
        }
    }

    /// Quando o relógio tem de passar de novo.
    pub(crate) fn proximo_acordar(&self) -> Option<Instant> {
        let pedidos = self.pedidos.values().map(|p| p.enviado + p.rto);
        let pronto = matches!(self.estado, Estado::Pronto { .. });
        let renovacoes = pronto
            .then(|| {
                self.renovar_em
                    .into_iter()
                    .chain(self.permissoes.values().filter_map(|p| p.renovar_em))
                    .chain(self.canais.values().filter_map(|c| c.renovar_em))
            })
            .into_iter()
            .flatten();
        pedidos.chain(renovacoes).min()
    }

    /// Libera a alocação: um Refresh com vida zero, que não se repete (se ele
    /// se perder, a alocação vence sozinha no servidor).
    pub(crate) fn liberar(&mut self) {
        if matches!(self.estado, Estado::Pronto { .. }) {
            let (bytes, _) = self.montar(&Corpo::Renovar { vida: 0 }, rand::random());
            self.saida.push_back(bytes);
        }
        self.pedidos.clear();
        self.estado = Estado::Liberado;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REALM: &str = "seele.test";
    const NONCE: &str = "nonce-1";

    fn servidor_responde(pedido: &[u8], classe: Classe) -> (Mensagem<'_>, Escrita) {
        let m = Mensagem::ler(pedido).unwrap();
        let resposta = Escrita::nova(m.metodo, classe, m.transacao);
        (m, resposta)
    }

    fn chave() -> [u8; 16] {
        stun::chave_longa("ana", REALM, "segredo")
    }

    /// Leva o cliente até a alocação pronta em 198.51.100.7:50000.
    fn alocado(agora: Instant) -> ClienteTurn {
        let mut c = ClienteTurn::novo("ana".into(), "segredo".into(), agora);
        let primeiro = c.proxima_saida().unwrap();
        let (m, r) = servidor_responde(&primeiro, Classe::Erro);
        assert_eq!(m.metodo, metodo::ALLOCATE);
        assert!(m.atributo(atributo::USERNAME).is_none());
        let r = r
            .erro(401, "Unauthorized")
            .atributo(atributo::REALM, REALM.as_bytes())
            .atributo(atributo::NONCE, NONCE.as_bytes())
            .bytes();
        assert_eq!(c.chegou(agora, &r), Chegada::Nada);
        let segundo = c.proxima_saida().unwrap();
        let (m, r) = servidor_responde(&segundo, Classe::Sucesso);
        assert_eq!(m.texto(atributo::USERNAME), Some("ana"));
        assert_eq!(m.texto(atributo::REALM), Some(REALM));
        assert_eq!(m.texto(atributo::NONCE), Some(NONCE));
        assert!(
            m.confere(&chave()),
            "o Allocate autenticado confere com MD5(u:r:s)"
        );
        assert_eq!(
            m.atributo(atributo::REQUESTED_TRANSPORT),
            Some(&[17, 0, 0, 0][..])
        );
        let r = r
            .endereco_xor(
                atributo::XOR_RELAYED_ADDRESS,
                "198.51.100.7:50000".parse().unwrap(),
            )
            .endereco_xor(
                atributo::XOR_MAPPED_ADDRESS,
                "203.0.113.5:40000".parse().unwrap(),
            )
            .u32(atributo::LIFETIME, 600)
            .integridade(&chave())
            .bytes();
        c.chegou(agora, &r);
        assert_eq!(
            c.estado(),
            &Estado::Pronto {
                relayed: "198.51.100.7:50000".parse().unwrap(),
                mapeado: Some("203.0.113.5:40000".parse().unwrap()),
            }
        );
        c
    }

    fn confirmar(c: &mut ClienteTurn, agora: Instant, pedido: &[u8]) {
        let (_, r) = servidor_responde(pedido, Classe::Sucesso);
        c.chegou(agora, &r.integridade(&chave()).bytes());
    }

    #[test]
    fn aloca_com_a_credencial_de_longo_prazo() {
        let c = alocado(Instant::now());
        assert_eq!(c.relayed(), Some("198.51.100.7:50000".parse().unwrap()));
    }

    #[test]
    fn credencial_recusada_duas_vezes_falha() {
        let agora = Instant::now();
        let mut c = ClienteTurn::novo("ana".into(), "errada".into(), agora);
        for _ in 0..2 {
            let pedido = c.proxima_saida().unwrap();
            let (_, r) = servidor_responde(&pedido, Classe::Erro);
            c.chegou(
                agora,
                &r.erro(401, "Unauthorized")
                    .atributo(atributo::REALM, REALM.as_bytes())
                    .atributo(atributo::NONCE, NONCE.as_bytes())
                    .bytes(),
            );
        }
        assert_eq!(
            c.estado(),
            &Estado::Falhou(FalhaDoRelay::CredencialRecusada)
        );
        assert!(c.proxima_saida().is_none());
    }

    #[test]
    fn nonce_velho_troca_e_repete() {
        let agora = Instant::now();
        let mut c = alocado(agora);
        c.tique(agora + Duration::from_secs(600));
        let refresh = c.proxima_saida().unwrap();
        let (m, r) = servidor_responde(&refresh, Classe::Erro);
        assert_eq!(m.metodo, metodo::REFRESH);
        c.chegou(
            agora,
            &r.erro(438, "Stale Nonce")
                .atributo(atributo::REALM, REALM.as_bytes())
                .atributo(atributo::NONCE, b"nonce-2")
                .bytes(),
        );
        let de_novo = c.proxima_saida().unwrap();
        let m = Mensagem::ler(&de_novo).unwrap();
        assert_eq!(m.metodo, metodo::REFRESH);
        assert_eq!(m.texto(atributo::NONCE), Some("nonce-2"));
        assert!(matches!(c.estado(), Estado::Pronto { .. }));
    }

    #[test]
    fn resposta_sem_a_integridade_certa_e_largada() {
        let agora = Instant::now();
        let mut c = ClienteTurn::novo("ana".into(), "segredo".into(), agora);
        let primeiro = c.proxima_saida().unwrap();
        let (_, r) = servidor_responde(&primeiro, Classe::Erro);
        c.chegou(
            agora,
            &r.erro(401, "Unauthorized")
                .atributo(atributo::REALM, REALM.as_bytes())
                .atributo(atributo::NONCE, NONCE.as_bytes())
                .bytes(),
        );
        let segundo = c.proxima_saida().unwrap();
        let (_, r) = servidor_responde(&segundo, Classe::Sucesso);
        let forjada = r
            .endereco_xor(
                atributo::XOR_RELAYED_ADDRESS,
                "6.6.6.6:6666".parse().unwrap(),
            )
            .integridade(b"outra chave")
            .bytes();
        c.chegou(agora, &forjada);
        assert_eq!(c.estado(), &Estado::Alocando);
        // A transação continua esperando: a verdadeira ainda entra.
        let (_, r) = servidor_responde(&segundo, Classe::Sucesso);
        let verdadeira = r
            .endereco_xor(
                atributo::XOR_RELAYED_ADDRESS,
                "198.51.100.7:50000".parse().unwrap(),
            )
            .integridade(&chave())
            .bytes();
        c.chegou(agora, &verdadeira);
        assert!(matches!(c.estado(), Estado::Pronto { .. }));
    }

    #[test]
    fn sem_resposta_retransmite_e_desiste() {
        let agora = Instant::now();
        let mut c = ClienteTurn::novo("ana".into(), "segredo".into(), agora);
        let primeiro = c.proxima_saida().unwrap();
        let mut t = agora;
        let mut saidas = 1;
        for _ in 0..20 {
            t = c.proximo_acordar().unwrap_or(t);
            c.tique(t);
            while let Some(de_novo) = c.proxima_saida() {
                assert_eq!(de_novo, primeiro, "a retransmissão é a mesma transação");
                saidas += 1;
            }
            if matches!(c.estado(), Estado::Falhou(_)) {
                break;
            }
        }
        assert_eq!(saidas, TENTATIVAS);
        assert_eq!(c.estado(), &Estado::Falhou(FalhaDoRelay::SemResposta));
        assert!(t - agora < Duration::from_secs(6));
    }

    #[test]
    fn o_primeiro_envio_pede_permissao_e_canal_e_vai_por_send() {
        let agora = Instant::now();
        let mut c = alocado(agora);
        let par: SocketAddr = "192.0.2.10:9000".parse().unwrap();
        let embrulhado = c.embrulhar(agora, par, b"ola").unwrap();
        let m = Mensagem::ler(&embrulhado).unwrap();
        assert_eq!((m.metodo, m.classe), (metodo::SEND, Classe::Indicacao));
        assert_eq!(m.endereco_xor(atributo::XOR_PEER_ADDRESS), Some(par));
        assert_eq!(m.atributo(atributo::DATA), Some(&b"ola"[..]));
        let permissao = c.proxima_saida().unwrap();
        let mp = Mensagem::ler(&permissao).unwrap();
        assert_eq!(mp.metodo, metodo::CREATE_PERMISSION);
        assert_eq!(
            mp.endereco_xor(atributo::XOR_PEER_ADDRESS).map(|a| a.ip()),
            Some(par.ip())
        );
        assert!(mp.confere(&chave()));
        let vinculo = c.proxima_saida().unwrap();
        let mv = Mensagem::ler(&vinculo).unwrap();
        assert_eq!(mv.metodo, metodo::CHANNEL_BIND);
        assert_eq!(
            mv.atributo(atributo::CHANNEL_NUMBER),
            Some(&[0x40, 0, 0, 0][..])
        );
        confirmar(&mut c, agora, &permissao);
        confirmar(&mut c, agora, &vinculo);
        // Vinculado: agora vai por ChannelData.
        let embrulhado = c.embrulhar(agora, par, b"ola").unwrap();
        assert_eq!(
            stun::ler_channel_data(&embrulhado),
            Some((0x4000, &b"ola"[..]))
        );
        assert!(c.proxima_saida().is_none());
    }

    #[test]
    fn so_entrega_o_que_vem_de_quem_tem_permissao() {
        let agora = Instant::now();
        let mut c = alocado(agora);
        let par: SocketAddr = "192.0.2.10:9000".parse().unwrap();
        c.permitir(&[par.ip()], agora);
        let permissao = c.proxima_saida().unwrap();
        confirmar(&mut c, agora, &permissao);
        assert!(!c.esperando_permissao());
        let data = |de: SocketAddr| {
            Escrita::nova(metodo::DATA, Classe::Indicacao, [3; 12])
                .endereco_xor(atributo::XOR_PEER_ADDRESS, de)
                .atributo(atributo::DATA, b"oi")
                .bytes()
        };
        assert_eq!(
            c.chegou(agora, &data(par)),
            Chegada::Dados {
                de: par,
                dados: b"oi".to_vec()
            }
        );
        assert_eq!(
            c.chegou(agora, &data("192.0.2.99:9000".parse().unwrap())),
            Chegada::Nada
        );
        // ChannelData de um canal que ninguém pediu: nada.
        assert_eq!(
            c.chegou(agora, &stun::channel_data(0x4123, b"x")),
            Chegada::Nada
        );
    }

    #[test]
    fn channel_data_de_um_canal_vinculado_entrega() {
        let agora = Instant::now();
        let mut c = alocado(agora);
        let par: SocketAddr = "192.0.2.10:9000".parse().unwrap();
        c.embrulhar(agora, par, b"x").unwrap();
        while let Some(pedido) = c.proxima_saida() {
            confirmar(&mut c, agora, &pedido);
        }
        assert_eq!(
            c.chegou(agora, &stun::channel_data(0x4000, b"de volta")),
            Chegada::Dados {
                de: par,
                dados: b"de volta".to_vec()
            }
        );
    }

    #[test]
    fn renova_a_alocacao_as_permissoes_e_os_canais_antes_de_vencer() {
        let agora = Instant::now();
        let mut c = alocado(agora);
        let par: SocketAddr = "192.0.2.10:9000".parse().unwrap();
        c.embrulhar(agora, par, b"x").unwrap();
        while let Some(pedido) = c.proxima_saida() {
            confirmar(&mut c, agora, &pedido);
        }
        c.tique(agora + RENOVAR_PERMISSAO);
        let p = c.proxima_saida().unwrap();
        assert_eq!(Mensagem::ler(&p).unwrap().metodo, metodo::CREATE_PERMISSION);
        confirmar(&mut c, agora + RENOVAR_PERMISSAO, &p);
        c.tique(agora + RENOVAR_CANAL);
        let mut metodos = Vec::new();
        while let Some(pedido) = c.proxima_saida() {
            metodos.push(Mensagem::ler(&pedido).unwrap().metodo);
            confirmar(&mut c, agora + RENOVAR_CANAL, &pedido);
        }
        assert!(metodos.contains(&metodo::CHANNEL_BIND));
        assert!(
            metodos.contains(&metodo::REFRESH),
            "540 s passa do minuto antes dos 600"
        );
        assert!(matches!(c.estado(), Estado::Pronto { .. }));
    }

    #[test]
    fn liberar_manda_refresh_com_vida_zero() {
        let agora = Instant::now();
        let mut c = alocado(agora);
        c.liberar();
        let r = c.proxima_saida().unwrap();
        let m = Mensagem::ler(&r).unwrap();
        assert_eq!(m.metodo, metodo::REFRESH);
        assert_eq!(m.u32(atributo::LIFETIME), Some(0));
        assert!(m.confere(&chave()));
        assert_eq!(c.estado(), &Estado::Liberado);
        assert!(c
            .embrulhar(agora, "192.0.2.1:1".parse().unwrap(), b"x")
            .is_none());
    }

    #[test]
    fn allocate_recusado_diz_o_codigo() {
        let agora = Instant::now();
        let mut c = ClienteTurn::novo("ana".into(), "segredo".into(), agora);
        let primeiro = c.proxima_saida().unwrap();
        let (_, r) = servidor_responde(&primeiro, Classe::Erro);
        c.chegou(agora, &r.erro(486, "Allocation Quota Reached").bytes());
        assert_eq!(
            c.estado(),
            &Estado::Falhou(FalhaDoRelay::Recusado {
                codigo: 486,
                motivo: "Allocation Quota Reached".into()
            })
        );
    }

    #[test]
    fn a_renovacao_fica_antes_do_vencimento() {
        assert_eq!(renovar_depois_de(600), Duration::from_secs(540));
        assert_eq!(renovar_depois_de(60), Duration::from_secs(30));
        assert_eq!(renovar_depois_de(0), Duration::from_secs(1));
    }
}
