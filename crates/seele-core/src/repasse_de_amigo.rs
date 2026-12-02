//! **A ponte de um amigo** (desenho de alcance, §3), dos dois lados.
//!
//! No código, «repasse de amigo»: «ponte» já é a ponte FFI/Tauri.
//!
//! # O lado da ponte: [`AtendenteDoRepasse`]
//!
//! O app de quem deixou o PC servir de ponte atende, no socket da sala pessoal
//! dele, os pedidos do fio [`seele_proto::repasse_de_amigo`]. Para cada um:
//!
//! 1. abre o envelope com a semente da identidade; o que não abre, cala;
//! 2. confere o instante (dois minutos para cada lado) e a assinatura Ed25519
//!    de quem pede; o que não confere, cala;
//! 3. **só atende amigo**: a chave de quem pede tem de dar o código de alguém
//!    na lista de AMIGOS (`amigos`, dado por quem embute); quem não é, não
//!    ouve nada, nem «agora não»;
//! 4. confere a política ([`PoliticaDoRepasse::pode_servir`]): a opção
//!    ligada, fora de rede medida, alcançável de fora, abaixo do teto. Sem IP
//!    de fora, e com quem embute sabendo pedir ao roteador
//!    ([`AtendenteDoRepasse::com_mapeador`]), a faixa fixa
//!    [`PORTAS_DO_REPASSE`] é aberta no roteador por UPnP e o IP público que
//!    ele deu vira o caminho;
//! 5. responde «sirvo» à pergunta sem destino, ou, ao pedido com destino, sobe
//!    o TURN embutido (o `seele-repasse`, só quando alguém pede) e emite a
//!    credencial para **o par**: o IP de quem pediu, como a ponte o vê, e o IP
//!    do destino, os dois com porta zero (qualquer porta daquele IP: o lado
//!    atrás de NAT simétrico chega por uma porta que ninguém conhece antes).
//!
//! Nada de clique na ponte: a opção ligada é o consentimento dela.
//!
//! # O lado de quem liga: [`procurar`] e [`credencial_para`]
//!
//! Quando o direto (e a Cloudflare, se houver) não abriu, quem liga pergunta
//! **em paralelo** a cada amigo **lembrado como ponte** (a agenda,
//! [`crate::agenda::Agenda::amigos_que_repassam`]) se ele pode servir agora:
//! acha a sala dele pelo código no ponto ([`crate::encontro::localizar_a_sala`],
//! que traz e confere a chave), e manda a pergunta **direto** à sala. Entre os
//! que dizem «sirvo», vale o de menor atraso. Depois do aceite de quem recebe,
//! e só então, pede à escolhida a credencial para aquele destino.
//!
//! A credencial nunca passa pelo ponto de encontro, e a ponte não vê o IP de
//! quem recebe antes do aceite.

use std::future::Future;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::ops::RangeInclusive;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ed25519_dalek::{Signature, Signer as _, SigningKey, VerifyingKey};
use seele_proto::codigo::Codigo;
use seele_proto::repasse_de_amigo as fio;

pub use fio::{AgoraNao, CredencialDoRepasse, Pergunta, Resposta};

/// Quanto vale a credencial que a ponte emite. O repasse não renova depois
/// dela (ADR 0072), então ela cobre a ligação inteira.
pub const VALIDADE_DA_CREDENCIAL: Duration = Duration::from_secs(12 * 60 * 60);

/// Quanto quem liga espera uma ponte responder, pedido repetido incluído.
pub const PRAZO_DA_PERGUNTA: Duration = Duration::from_millis(1500);

/// De quanto em quanto o pedido se repete enquanto a ponte não responde.
const INTERVALO_DA_PERGUNTA: Duration = Duration::from_millis(400);

/// Quantas pontes, no máximo, são perguntadas numa ligação.
pub const LIMITE_DE_PONTES: usize = 8;

/// **A faixa fixa do repasse** (onda 4, parte B): a porta de escuta e uma
/// por alocação (o teto do `seele-repasse` é de quatro). Fixa e pequena para
/// caber num pedido ao roteador, e para quem abre o roteador à mão saber o que
/// abrir. Longe da 8383 (servidor) e da 8385 (sala pessoal).
pub const PORTAS_DO_REPASSE: RangeInclusive<u16> = 8390..=8394;

/// Quanto o roteador tem para abrir a faixa; passou disso, conta como
/// recusa.
const PRAZO_DO_ROTEADOR: Duration = Duration::from_secs(8);

/// Depois de o roteador recusar a faixa, quanto tempo a ponte diz «agora
/// não, sem caminho» sem perguntar de novo.
const ESPERA_DEPOIS_DA_RECUSA: Duration = Duration::from_secs(5 * 60);

/// Sem alocação nem pedido há este tempo, a faixa volta ao roteador e o
/// repasse desce ([`AtendenteDoRepasse::arrumar`]).
pub const OCIOSO: Duration = Duration::from_secs(2 * 60);

/// **As portas do repasse abertas no roteador** (UPnP), como quem embute as
/// entrega: o IP público que o roteador deu, e como devolver. Soltar devolve.
pub struct PortasNoRoteador {
    ip: IpAddr,
    devolver: Option<Box<dyn FnOnce() + Send>>,
}

impl std::fmt::Debug for PortasNoRoteador {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PortasNoRoteador")
            .field("ip", &self.ip)
            .finish_non_exhaustive()
    }
}

impl PortasNoRoteador {
    /// A faixa aberta com o IP público `ip` (as portas de fora são as de
    /// dentro). `devolver` roda uma vez, quando a faixa é solta; não pode
    /// esperar (quem embute despacha a devolução numa tarefa).
    pub fn novas(ip: IpAddr, devolver: impl FnOnce() + Send + 'static) -> Self {
        Self {
            ip,
            devolver: Some(Box::new(devolver)),
        }
    }

    /// O IP público que o roteador deu: o que o repasse anuncia.
    #[must_use]
    pub fn ip(&self) -> IpAddr {
        self.ip
    }
}

impl Drop for PortasNoRoteador {
    fn drop(&mut self) {
        if let Some(devolver) = self.devolver.take() {
            devolver();
        }
    }
}

/// O pedido da faixa ao roteador: as portas abertas, ou o motivo da recusa.
pub type PedidoDePortas = Pin<Box<dyn Future<Output = Result<PortasNoRoteador, String>> + Send>>;

type Mapeador = Arc<dyn Fn(RangeInclusive<u16>) -> PedidoDePortas + Send + Sync>;

/// Onde está o pedido da faixa ao roteador.
#[derive(Debug, Default)]
enum Roteador {
    /// Nada pedido (ou já devolvido).
    #[default]
    Nada,
    /// Pedido, esperando o roteador.
    Pedindo,
    /// Aberta.
    Aberta(PortasNoRoteador),
    /// Recusada, nesta hora.
    Recusou(Instant),
}

/// O que decide se esta ponte pode servir agora. Quem embute a monta a cada
/// pedido, com o que sabe da hora.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoliticaDoRepasse {
    /// A opção «Deixar meus amigos usarem este PC como ponte».
    pub ligada: bool,
    /// O teto do mês, em bytes (entrada e saída de cada pacote repassado).
    pub teto_bytes: u64,
    /// O que já passou neste mês, guardado por quem embute.
    pub usado_no_mes: u64,
    /// Se a rede deste PC é móvel ou medida. `None`: não se sabe, e na dúvida
    /// não serve.
    pub rede_medida: Option<bool>,
    /// O IP por onde este PC é alcançável de fora (porta no roteador, IPv6
    /// global, IP público). `None`: sem caminho.
    pub ip_publico: Option<IpAddr>,
}

impl PoliticaDoRepasse {
    /// Se a ponte pode servir agora, e por qual IP. A ordem dos motivos é a
    /// da frase: primeiro o que a pessoa escolheu, depois a rede, o caminho e
    /// o teto.
    ///
    /// # Errors
    ///
    /// O [`AgoraNao`] que impede.
    pub fn pode_servir(&self) -> Result<IpAddr, AgoraNao> {
        if !self.ligada {
            return Err(AgoraNao::Desligada);
        }
        if self.rede_medida != Some(false) {
            return Err(AgoraNao::RedeMedida);
        }
        let ip = self.ip_publico.ok_or(AgoraNao::SemCaminho)?;
        if self.usado_no_mes >= self.teto_bytes {
            return Err(AgoraNao::NoTeto);
        }
        Ok(ip)
    }
}

type EAmigo = Arc<dyn Fn(&Codigo) -> bool + Send + Sync>;
type Politica = Arc<dyn Fn() -> PoliticaDoRepasse + Send + Sync>;
type Relogio = Arc<dyn Fn() -> u64 + Send + Sync>;

/// O repasse que está de pé, e o IP com que subiu.
struct DePe {
    alca: seele_repasse::Alca,
    ip: IpAddr,
}

/// **O lado da ponte**: atende os pedidos de quem liga (ver o módulo).
pub struct AtendenteDoRepasse {
    semente: [u8; 32],
    amigos: EAmigo,
    politica: Politica,
    relogio: Relogio,
    portas: Option<std::ops::RangeInclusive<u16>>,
    repasse: Mutex<Option<DePe>>,
    mapeador: Option<Mapeador>,
    roteador: Arc<Mutex<Roteador>>,
    ativo_em: Mutex<Instant>,
}

impl std::fmt::Debug for AtendenteDoRepasse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AtendenteDoRepasse").finish_non_exhaustive()
    }
}

impl AtendenteDoRepasse {
    /// Um atendente com a semente da identidade desta máquina, a pergunta
    /// «este código é meu amigo?» e a política da hora.
    pub fn novo(
        semente: [u8; 32],
        amigos: impl Fn(&Codigo) -> bool + Send + Sync + 'static,
        politica: impl Fn() -> PoliticaDoRepasse + Send + Sync + 'static,
    ) -> Self {
        Self {
            semente,
            amigos: Arc::new(amigos),
            politica: Arc::new(politica),
            relogio: Arc::new(agora_ms),
            portas: None,
            repasse: Mutex::new(None),
            mapeador: None,
            roteador: Arc::default(),
            ativo_em: Mutex::new(Instant::now()),
        }
    }

    /// Troca o relógio (ms Unix). Para os testes.
    #[must_use]
    pub fn com_relogio(mut self, relogio: impl Fn() -> u64 + Send + Sync + 'static) -> Self {
        self.relogio = Arc::new(relogio);
        self
    }

    /// A faixa de portas do repasse, para quem abriu o roteador por UPnP.
    #[must_use]
    pub fn com_portas(mut self, portas: std::ops::RangeInclusive<u16>) -> Self {
        self.portas = Some(portas);
        self
    }

    /// **A porta no roteador como caminho** (onda 4, parte B): sem IP de fora
    /// na política, e com a faixa de [`Self::com_portas`], a ponte pede a
    /// faixa ao roteador com `mapear` no primeiro pedido de um amigo, e serve
    /// pelo IP público que ele deu. Enquanto o roteador responde, a ponte
    /// cala (a repetição do pedido acha a resposta); recusada, diz «agora não,
    /// sem caminho», como sem a porta. A faixa volta ao roteador quando o
    /// repasse desce, ociosa ou não.
    #[must_use]
    pub fn com_mapeador(
        mut self,
        mapear: impl Fn(RangeInclusive<u16>) -> PedidoDePortas + Send + Sync + 'static,
    ) -> Self {
        self.mapeador = Some(Arc::new(mapear));
        self
    }

    /// Atende um datagrama que chegou de `origem`. `None`: não é para cá, não
    /// confere, ou quem pede não é amigo — e então nada sai.
    pub fn atender(&self, origem: SocketAddr, datagrama: &[u8]) -> Option<Vec<u8>> {
        let aberto = fio::abrir_pedido(&self.semente, datagrama).ok()?;
        let agora = (self.relogio)();
        if agora.abs_diff(aberto.instante_ms) > fio::TOLERANCIA_DO_INSTANTE_MS {
            tracing::debug!("repasse de amigo: pedido fora do relógio, calado");
            return None;
        }
        let chave = VerifyingKey::from_bytes(&aberto.quem_pede).ok()?;
        chave
            .verify_strict(
                &aberto.mensagem_assinada,
                &Signature::from_bytes(&aberto.assinatura),
            )
            .ok()?;
        let codigo = Codigo::da_chave(&aberto.quem_pede);
        if !(self.amigos)(&codigo) {
            tracing::info!("repasse de amigo: pedido de quem não é amigo, calado");
            return None;
        }
        let Some(politica) = self.politica_da_hora() else {
            tracing::debug!("repasse de amigo: pedindo a faixa ao roteador, calado por ora");
            return None;
        };
        let resposta = self.responder(origem, aberto.pergunta, politica);
        tracing::info!(?resposta, "repasse de amigo: respondido a um amigo");
        fio::selar_resposta(&aberto.volta, rand::random(), &resposta)
            .ok()
            .map(|selada| selada.to_vec())
    }

    /// A política da hora com a porta no roteador: sem caminho direto e com
    /// o roteador a quem pedir, o IP que ele deu. `None`: o roteador ainda
    /// não respondeu.
    fn politica_da_hora(&self) -> Option<PoliticaDoRepasse> {
        *self.ativo_em.lock().unwrap_or_else(PoisonError::into_inner) = Instant::now();
        let politica = (self.politica)();
        if politica.pode_servir() != Err(AgoraNao::SemCaminho) {
            return Some(politica);
        }
        let (Some(mapear), Some(portas)) = (&self.mapeador, &self.portas) else {
            return Some(politica);
        };
        let mut roteador = self.roteador.lock().unwrap_or_else(PoisonError::into_inner);
        match &*roteador {
            Roteador::Aberta(portas) => {
                return Some(PoliticaDoRepasse {
                    ip_publico: Some(portas.ip()),
                    ..politica
                })
            }
            Roteador::Pedindo => return None,
            Roteador::Recusou(quando) if quando.elapsed() < ESPERA_DEPOIS_DA_RECUSA => {
                return Some(politica)
            }
            Roteador::Nada | Roteador::Recusou(_) => {}
        }
        let Ok(tokio) = tokio::runtime::Handle::try_current() else {
            return Some(politica);
        };
        *roteador = Roteador::Pedindo;
        let pedido = mapear(portas.clone());
        let estado = Arc::clone(&self.roteador);
        tokio.spawn(async move {
            let novo = match tokio::time::timeout(PRAZO_DO_ROTEADOR, pedido).await {
                Ok(Ok(portas)) => {
                    tracing::info!(ip = %portas.ip(), "repasse de amigo: a faixa abriu no roteador");
                    Roteador::Aberta(portas)
                }
                Ok(Err(motivo)) => {
                    tracing::info!(%motivo, "repasse de amigo: o roteador não abriu a faixa");
                    Roteador::Recusou(Instant::now())
                }
                Err(_) => {
                    tracing::info!("repasse de amigo: o roteador não respondeu a tempo");
                    Roteador::Recusou(Instant::now())
                }
            };
            let mut roteador = estado.lock().unwrap_or_else(PoisonError::into_inner);
            if matches!(*roteador, Roteador::Pedindo) {
                *roteador = novo;
            }
            // Senão, o repasse desceu enquanto o roteador respondia: a faixa
            // que chegou é solta (e devolvida) aqui.
        });
        None
    }

    /// Se a ponte pode servir agora, para a tela: como um pedido seria
    /// respondido, sem pedir nada ao roteador. Com o roteador a quem pedir e
    /// sem recusa recente, a faixa conta como caminho (é pedida quando um
    /// amigo pedir).
    ///
    /// # Errors
    ///
    /// O [`AgoraNao`] da hora.
    pub fn pode_servir_agora(&self) -> Result<(), AgoraNao> {
        let politica = (self.politica)();
        match politica.pode_servir() {
            Err(AgoraNao::SemCaminho) if self.mapeador.is_some() && self.portas.is_some() => {
                let ip = match &*self.roteador.lock().unwrap_or_else(PoisonError::into_inner) {
                    Roteador::Aberta(portas) => portas.ip(),
                    Roteador::Recusou(quando) if quando.elapsed() < ESPERA_DEPOIS_DA_RECUSA => {
                        return Err(AgoraNao::SemCaminho)
                    }
                    _ => IpAddr::V4(Ipv4Addr::UNSPECIFIED),
                };
                PoliticaDoRepasse {
                    ip_publico: Some(ip),
                    ..politica
                }
                .pode_servir()
                .map(|_| ())
            }
            outro => outro.map(|_| ()),
        }
    }

    fn responder(
        &self,
        origem: SocketAddr,
        pergunta: Pergunta,
        politica: PoliticaDoRepasse,
    ) -> Resposta {
        let ip = match politica.pode_servir() {
            Ok(ip) => ip,
            Err(motivo) => {
                self.parar_se_nao_serve();
                return Resposta::AgoraNao(motivo);
            }
        };
        let Pergunta::CredencialPara(destino) = pergunta else {
            return Resposta::Sirvo;
        };
        let destino = destino.to_canonical();
        let de_quem = origem.ip().to_canonical();
        if destino.is_ipv4() != ip.is_ipv4() || de_quem.is_ipv4() != ip.is_ipv4() {
            // O repasse não cruza famílias (ADR 0072).
            return Resposta::AgoraNao(AgoraNao::SemCaminho);
        }
        let mut repasse = self.repasse.lock().unwrap_or_else(PoisonError::into_inner);
        if repasse.as_ref().is_some_and(|de_pe| de_pe.ip != ip) {
            // O IP de fora mudou: o repasse sobe de novo com o novo.
            *repasse = None;
        }
        if repasse.is_none() {
            match self.subir(ip, &politica) {
                Ok(alca) => *repasse = Some(DePe { alca, ip }),
                Err(erro) => {
                    tracing::warn!(%erro, "repasse de amigo: o TURN embutido não subiu");
                    return Resposta::AgoraNao(AgoraNao::Ocupada);
                }
            }
        }
        let Some(de_pe) = repasse.as_ref() else {
            return Resposta::AgoraNao(AgoraNao::Ocupada);
        };
        let (usuario, senha) = de_pe.alca.emitir(
            [SocketAddr::new(de_quem, 0), SocketAddr::new(destino, 0)],
            VALIDADE_DA_CREDENCIAL,
        );
        Resposta::Credencial(CredencialDoRepasse {
            endereco: SocketAddr::new(ip, de_pe.alca.endereco().port()),
            usuario,
            senha,
            validade_s: u32::try_from(VALIDADE_DA_CREDENCIAL.as_secs()).unwrap_or(u32::MAX),
        })
    }

    fn subir(
        &self,
        ip: IpAddr,
        politica: &PoliticaDoRepasse,
    ) -> std::io::Result<seele_repasse::Alca> {
        let todos = if ip.is_ipv4() {
            IpAddr::V4(Ipv4Addr::UNSPECIFIED)
        } else {
            IpAddr::V6(Ipv6Addr::UNSPECIFIED)
        };
        let mut config = seele_repasse::Config::nova(SocketAddr::new(todos, 0));
        config.ip_anunciado = Some(ip);
        config.portas.clone_from(&self.portas);
        config.teto_mes = politica.teto_bytes;
        config.usado_no_mes = politica.usado_no_mes;
        seele_repasse::Repasse::subir(config)
    }

    /// Desce o repasse quando a política diz que não serve mais e nenhuma
    /// ligação passa por ele: a opção desligada não deixa porta aberta.
    fn parar_se_nao_serve(&self) {
        let mut repasse = self.repasse.lock().unwrap_or_else(PoisonError::into_inner);
        if repasse
            .as_ref()
            .is_some_and(|de_pe| de_pe.alca.uso().alocacoes == 0)
        {
            *repasse = None;
        }
        if repasse.is_none() {
            self.devolver_a_faixa();
        }
    }

    /// Solta a faixa do roteador (que a devolve), ou desiste do pedido em
    /// andamento. Uma recusa recente fica lembrada.
    fn devolver_a_faixa(&self) {
        let mut roteador = self.roteador.lock().unwrap_or_else(PoisonError::into_inner);
        if matches!(*roteador, Roteador::Aberta(_) | Roteador::Pedindo) {
            *roteador = Roteador::Nada;
        }
    }

    /// **A arrumação de fundo** (quem embute chama de tempos em tempos): sem
    /// alocação viva e sem pedido de amigo há [`OCIOSO`], o repasse desce e a
    /// faixa volta ao roteador. Uma credencial já emitida e não usada morre
    /// junto; quem liga pede outra (a volta da ligação já pede).
    pub fn arrumar(&self) {
        self.arrumar_com(OCIOSO);
    }

    fn arrumar_com(&self, ocioso: Duration) {
        let parado = self
            .ativo_em
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .elapsed();
        if parado < ocioso {
            return;
        }
        let mut repasse = self.repasse.lock().unwrap_or_else(PoisonError::into_inner);
        if repasse
            .as_ref()
            .is_some_and(|de_pe| de_pe.alca.uso().alocacoes > 0)
        {
            return;
        }
        *repasse = None;
        self.devolver_a_faixa();
    }

    /// O que passou pelo repasse no mês (contado a partir do
    /// [`PoliticaDoRepasse::usado_no_mes`] da subida), se ele está de pé.
    /// Guardar e virar o mês é de quem embute.
    pub fn usado_no_mes(&self) -> Option<u64> {
        self.repasse
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .map(|de_pe| de_pe.alca.uso().usado_no_mes)
    }

    /// Desce o repasse, se estava de pé, e devolve o que passou no mês.
    pub fn encerrar(&self) -> Option<u64> {
        let usado = self
            .repasse
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
            .map(|de_pe| de_pe.alca.encerrar().usado_no_mes);
        self.devolver_a_faixa();
        usado
    }
}

/// Um amigo lembrado como ponte, como quem liga o conhece.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AmigoQueRepassa {
    /// O código dele.
    pub codigo: Codigo,
    /// Como quem liga o chama (o nome da agenda, ou o apelido visto).
    pub nome: String,
}

/// Uma ponte que disse «sirvo».
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Oferta {
    /// Quem é.
    pub amigo: AmigoQueRepassa,
    /// Onde a sala dele atende.
    pub sala: SocketAddr,
    /// A chave dele, conferida contra o código.
    pub chave: [u8; 32],
    /// Quanto a resposta levou (o pedido que a teve, não o primeiro enviado).
    pub atraso: Duration,
}

/// Por que uma pergunta a uma ponte não deu resposta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum FalhaDaPergunta {
    /// Nada voltou no prazo (não é amigo dela, está fora, ou o caminho não
    /// abre).
    #[error("a ponte não respondeu")]
    Calada,
    /// A chave da ponte não serve para selar.
    #[error("a chave da ponte não serve")]
    Chave,
    /// O socket não abriu.
    #[error("o socket não abriu")]
    Rede,
}

/// Pergunta uma vez (com repetições) a uma ponte, de um socket novo, e espera
/// a resposta que abre com a volta deste pedido. Devolve a resposta e quanto
/// ela levou.
///
/// # Errors
///
/// [`FalhaDaPergunta`].
pub async fn perguntar(
    sala: SocketAddr,
    chave_da_ponte: &[u8; 32],
    minha: &SigningKey,
    pergunta: Pergunta,
    prazo: Duration,
) -> Result<(Resposta, Duration), FalhaDaPergunta> {
    let todos = if sala.is_ipv4() {
        IpAddr::V4(Ipv4Addr::UNSPECIFIED)
    } else {
        IpAddr::V6(Ipv6Addr::UNSPECIFIED)
    };
    let socket = tokio::net::UdpSocket::bind(SocketAddr::new(todos, 0))
        .await
        .map_err(|_| FalhaDaPergunta::Rede)?;
    let publica = minha.verifying_key().to_bytes();
    let (pedido, volta) = fio::selar_pedido(
        chave_da_ponte,
        rand::random(),
        &publica,
        pergunta,
        agora_ms(),
        |mensagem| minha.sign(mensagem).to_bytes(),
    )
    .map_err(|_| FalhaDaPergunta::Chave)?;

    let comecou = tokio::time::Instant::now();
    let ate = comecou + prazo;
    let mut enviado_em = comecou;
    let mut proximo = comecou;
    let mut buffer = [0_u8; fio::TAMANHO_DO_PEDIDO];
    loop {
        if tokio::time::Instant::now() >= proximo {
            enviado_em = tokio::time::Instant::now();
            let _ = socket.send_to(&pedido, sala).await;
            proximo = enviado_em + INTERVALO_DA_PERGUNTA;
        }
        let espera = proximo.min(ate);
        if let Ok(Ok((tamanho, de))) =
            tokio::time::timeout_at(espera, socket.recv_from(&mut buffer)).await
        {
            let da_ponte = de.ip().to_canonical() == sala.ip().to_canonical();
            if da_ponte {
                if let Ok(resposta) =
                    fio::abrir_resposta(&volta, buffer.get(..tamanho).unwrap_or_default())
                {
                    return Ok((resposta, enviado_em.elapsed()));
                }
            }
        }
        if tokio::time::Instant::now() >= ate {
            return Err(FalhaDaPergunta::Calada);
        }
    }
}

/// **A descoberta, «perguntar na hora»**: acha a sala de cada amigo lembrado
/// como ponte pelo código no ponto, pergunta a todas em paralelo se podem
/// servir agora, e devolve as que disseram «sirvo», da de menor atraso para a
/// de maior. Até [`LIMITE_DE_PONTES`] amigos, na ordem dada.
pub async fn procurar(
    ponto: &str,
    amigos: Vec<AmigoQueRepassa>,
    minha: &SigningKey,
    prazo: Duration,
) -> Vec<Oferta> {
    let mut perguntas = tokio::task::JoinSet::new();
    for amigo in amigos.into_iter().take(LIMITE_DE_PONTES) {
        let minha = minha.clone();
        let ponto = ponto.to_owned();
        perguntas.spawn(async move { perguntar_a_um(&ponto, amigo, &minha, prazo).await });
    }
    let mut ofertas = Vec::new();
    while let Some(resultado) = perguntas.join_next().await {
        if let Ok(Some(oferta)) = resultado {
            ofertas.push(oferta);
        }
    }
    ofertas.sort_by_key(|oferta| oferta.atraso);
    ofertas
}

async fn perguntar_a_um(
    ponto: &str,
    amigo: AmigoQueRepassa,
    minha: &SigningKey,
    prazo: Duration,
) -> Option<Oferta> {
    let Some((sala, chave)) =
        crate::encontro::localizar_a_sala(ponto, &amigo.codigo, crate::encontro::PRAZO_DO_QUARTO)
            .await
    else {
        tracing::info!("repasse de amigo: a sala de um amigo não foi achada com a chave");
        return None;
    };
    match perguntar(sala, &chave, minha, Pergunta::PodeServir, prazo).await {
        Ok((Resposta::Sirvo, atraso)) => Some(Oferta {
            amigo,
            sala,
            chave,
            atraso,
        }),
        Ok((outra, _)) => {
            tracing::info!(?outra, "repasse de amigo: um amigo não pode servir agora");
            None
        }
        Err(falha) => {
            tracing::info!(%falha, "repasse de amigo: um amigo não respondeu");
            None
        }
    }
}

/// Por que a credencial não veio.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FalhaDaCredencial {
    /// A ponte disse «agora não».
    #[error("a ponte não pode servir agora")]
    AgoraNao(AgoraNao),
    /// A ponte não respondeu, ou respondeu outra coisa.
    #[error("a ponte não deu a credencial")]
    Pergunta(#[from] FalhaDaPergunta),
}

/// Pede à ponte escolhida a credencial para o destino, **depois do aceite**,
/// e a devolve como um relay do enlace (`OrigemDoRelay::Repasse` com o nome
/// do amigo).
///
/// # Errors
///
/// [`FalhaDaCredencial`].
pub async fn credencial_para(
    oferta: &Oferta,
    destino: IpAddr,
    minha: &SigningKey,
    prazo: Duration,
) -> Result<seele_enlace::Relay, FalhaDaCredencial> {
    let (resposta, _) = perguntar(
        oferta.sala,
        &oferta.chave,
        minha,
        Pergunta::CredencialPara(destino),
        prazo,
    )
    .await?;
    match resposta {
        Resposta::Credencial(credencial) => Ok(seele_enlace::Relay {
            endereco: credencial.endereco,
            usuario: credencial.usuario,
            senha: credencial.senha,
            origem: seele_enlace::OrigemDoRelay::Repasse {
                nome: oferta.amigo.nome.clone(),
            },
        }),
        Resposta::AgoraNao(motivo) => Err(FalhaDaCredencial::AgoraNao(motivo)),
        Resposta::Sirvo => Err(FalhaDaCredencial::Pergunta(FalhaDaPergunta::Calada)),
    }
}

/// **A troca «sou ponte» entre amigos** (desenho de alcance, decisão 8), do
/// lado de quem quer saber: depois de uma conversa com um amigo, pergunta à
/// sala dele, pelo mesmo canal selado da ponte, se ele pode servir — sem
/// destino. A resposta diz se a opção dele está ligada: «sirvo» e «agora não»
/// por rede, caminho, teto ou ocupação são «é ponte»; «agora não, desligada» é
/// «não é». `None`: não deu para saber (a sala não está no ar, o ponto é de
/// antes, ou este PC não está na lista de AMIGOS dele — e então não se lembra
/// nada).
pub async fn perguntar_se_repassa(ponto: &str, amigo: &Codigo, minha: &SigningKey) -> Option<bool> {
    let (sala, chave) =
        crate::encontro::localizar_a_sala(ponto, amigo, crate::encontro::PRAZO_DO_QUARTO).await?;
    let (resposta, _) = perguntar(sala, &chave, minha, Pergunta::PodeServir, PRAZO_DA_PERGUNTA)
        .await
        .ok()?;
    Some(repassa_pela_resposta(&resposta))
}

/// Se uma resposta a «pode servir?» quer dizer que a opção está ligada.
#[must_use]
pub fn repassa_pela_resposta(resposta: &Resposta) -> bool {
    !matches!(resposta, Resposta::AgoraNao(AgoraNao::Desligada))
}

/// Quanto quem liga espera o aceite de quem recebe: o prazo do ponto para a
/// pessoa decidir (25 s, `seele-encontro`) e as duas pernas.
pub const PRAZO_DO_ACEITE: Duration = Duration::from_secs(27);

/// Por que o aceite não veio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum FalhaDoAceite {
    /// Quem recebe recusou.
    #[error("quem recebe recusou a ponte")]
    Recusado,
    /// O ponto disse que a sala não está lá.
    #[error("a sala não está no ponto")]
    Ninguem,
    /// Ninguém decidiu no prazo (ou o ponto é de antes e calou).
    #[error("ninguém decidiu no prazo")]
    Calado,
    /// O ponto recusou (taxa, cheio).
    #[error("o ponto recusou a consulta")]
    PontoRecusou,
    /// A consulta nem saiu (ponto que não resolve, chave que não serve).
    #[error("a consulta não saiu")]
    NaoSaiu,
}

/// **O aceite de quem recebe, pelo ponto, cifrado** (desenho de alcance,
/// decisão 7): sela o pedido para a chave do código de quem recebe (já
/// conferida, [`crate::encontro::localizar_a_sala`]), manda o `CONSULTA` e
/// espera o `DECIDIU`. O ponto só vê que houve uma pergunta.
///
/// # Errors
///
/// [`FalhaDoAceite`].
pub async fn consultar_o_aceite(
    ponto: &str,
    codigo: &Codigo,
    chave: &[u8; 32],
    pedido: &seele_proto::encontro::aceite::PedidoDeAceite,
    prazo: Duration,
) -> Result<(), FalhaDoAceite> {
    use seele_proto::encontro::{self, aceite, Resposta3};
    let alvo = *crate::encontro::resolver_ponto(ponto)
        .await
        .first()
        .ok_or(FalhaDoAceite::NaoSaiu)?;
    let todos = if alvo.is_ipv4() {
        IpAddr::V4(Ipv4Addr::UNSPECIFIED)
    } else {
        IpAddr::V6(Ipv6Addr::UNSPECIFIED)
    };
    let socket = tokio::net::UdpSocket::bind(SocketAddr::new(todos, 0))
        .await
        .map_err(|_| FalhaDoAceite::NaoSaiu)?;
    let (envelope, volta) =
        aceite::selar_pedido(chave, rand::random(), pedido).map_err(|_| FalhaDoAceite::NaoSaiu)?;
    let escuta = crate::encontro::Marcas::da_sala(codigo).escuta().clone();
    let consulta = aceite::consulta(&aceite::Consulta {
        escuta: escuta.clone(),
        envelope,
    });
    // Uma vez só: cada `CONSULTA` vira uma pergunta a uma pessoa.
    socket
        .send_to(&consulta, alvo)
        .await
        .map_err(|_| FalhaDoAceite::NaoSaiu)?;
    let ate = tokio::time::Instant::now() + prazo;
    let mut balde = [0_u8; encontro::TAMANHO3 + 1];
    loop {
        let Ok(Ok((lidos, de))) = tokio::time::timeout_at(ate, socket.recv_from(&mut balde)).await
        else {
            return Err(FalhaDoAceite::Calado);
        };
        if de.ip().to_canonical() != alvo.ip().to_canonical() {
            continue;
        }
        let datagrama = balde.get(..lidos).unwrap_or_default();
        if let Some(decidiu) = aceite::ler_decidiu(datagrama) {
            if decidiu.escuta != escuta {
                continue;
            }
            return match aceite::abrir_decisao(&volta, &decidiu.decisao) {
                Ok(aceite::Decisao::Aceito) => Ok(()),
                Ok(aceite::Decisao::Recusado) => Err(FalhaDoAceite::Recusado),
                // Uma decisão que não abre não é desta consulta: espera.
                Err(_) => continue,
            };
        }
        match encontro::ler_resposta3(datagrama) {
            Some(Resposta3::Ninguem { marca }) if marca == escuta => {
                return Err(FalhaDoAceite::Ninguem)
            }
            Some(Resposta3::Calado { marca }) if marca == escuta => {
                return Err(FalhaDoAceite::Calado)
            }
            Some(Resposta3::Recusa { marca, .. }) if marca == escuta => {
                return Err(FalhaDoAceite::PontoRecusou)
            }
            _ => {}
        }
    }
}

/// Como a procura pela ponte terminou, para o registro da chamada e a frase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DesfechoDaPonte {
    /// Nenhum amigo lembrado como ponte.
    SemAmigosLembrados,
    /// Nenhum amigo lembrado pode servir agora.
    NenhumaServeAgora,
    /// O ponto de encontro é de antes (sem a chave da sala): a ponte não entra
    /// na ligação pessoal até o ponto novo.
    PontoAntigo,
    /// Quem recebe recusou a ponte deste amigo.
    Recusado {
        /// O nome da ponte.
        ponte: String,
    },
    /// O aceite não veio (ninguém decidiu no prazo, ou o ponto calou).
    SemAceite {
        /// O nome da ponte.
        ponte: String,
    },
    /// A ponte aceitou e depois não deu a credencial.
    SemCredencial {
        /// O nome da ponte.
        ponte: String,
    },
    /// A ligação vai pela ponte deste amigo.
    Pela {
        /// O nome da ponte.
        ponte: String,
    },
}

type AoDesfecho = Arc<dyn Fn(DesfechoDaPonte) + Send + Sync>;

/// As pontes que quem recebe já aceitou nesta ligação (os códigos dos amigos).
type AceitasNaLigacao = Arc<Mutex<Vec<Codigo>>>;

/// **A ponte de um amigo como fonte de relays** de uma ligação (o último
/// degrau, depois da Cloudflare: [`crate::enlace::FonteDeRelays::em_sequencia`]).
#[derive(Clone)]
pub struct PonteDaLigacao {
    /// O ponto de encontro desta ligação.
    pub ponto: String,
    /// Os amigos lembrados como ponte ([`crate::agenda::Agenda::amigos_que_repassam`]).
    pub amigos: Vec<AmigoQueRepassa>,
    /// A chave de quem liga.
    pub minha: SigningKey,
    /// Como quem liga se apresenta a quem recebe, no aceite.
    pub meu_nome: String,
    /// O código de quem recebe, **numa ligação pessoal**: o aceite é pedido a
    /// ele. `None` ao entrar num servidor, que não pede aceite (decisão 6).
    pub aceite_de: Option<Codigo>,
    /// Quem quer saber como terminou.
    pub ao_desfecho: Option<AoDesfecho>,
}

impl std::fmt::Debug for PonteDaLigacao {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PonteDaLigacao")
            .field("ponto", &self.ponto)
            .field("amigos", &self.amigos.len())
            .field("aceite", &self.aceite_de.is_some())
            .finish_non_exhaustive()
    }
}

impl PonteDaLigacao {
    /// A fonte de relays desta ponte.
    ///
    /// **Uma fonte por ligação**, e ela lembra a quais pontes quem recebe já
    /// disse «aceito» nesta ligação: a volta da bateria pede a credencial de
    /// novo ao amigo (o repasse dele pode ter caído junto), mas não pergunta
    /// de novo a quem recebe pela mesma ponte. Uma ponte nova, de outro amigo,
    /// é outra pessoa vendo o IP de quem recebe, e é perguntada.
    #[must_use]
    pub fn fonte(self) -> crate::enlace::FonteDeRelays {
        let ponte = Arc::new(self);
        let aceitas: AceitasNaLigacao = Arc::default();
        crate::enlace::FonteDeRelays::com_destino(move |destino| {
            let ponte = Arc::clone(&ponte);
            let aceitas = Arc::clone(&aceitas);
            async move {
                let (relays, desfecho) = ponte.procurar_e_pedir(&destino, &aceitas).await;
                tracing::info!(?desfecho, "repasse de amigo: a procura terminou");
                if let Some(ao_desfecho) = &ponte.ao_desfecho {
                    ao_desfecho(desfecho);
                }
                relays
            }
        })
    }

    async fn procurar_e_pedir(
        &self,
        destino: &crate::enlace::DestinoDoRelay,
        aceitas: &AceitasNaLigacao,
    ) -> (Vec<seele_enlace::Relay>, DesfechoDaPonte) {
        if self.amigos.is_empty() {
            return (Vec::new(), DesfechoDaPonte::SemAmigosLembrados);
        }
        // Numa ligação pessoal, a chave de quem recebe vem antes de qualquer
        // pergunta: sem ponto novo não há aceite, e a ponte não entra.
        let chave_de_quem_recebe = match &self.aceite_de {
            None => None,
            Some(codigo) => match crate::encontro::localizar_a_sala(
                &self.ponto,
                codigo,
                crate::encontro::PRAZO_DO_QUARTO,
            )
            .await
            {
                Some((_, chave)) => Some((codigo, chave)),
                None => return (Vec::new(), DesfechoDaPonte::PontoAntigo),
            },
        };
        let ofertas = procurar(
            &self.ponto,
            self.amigos.clone(),
            &self.minha,
            PRAZO_DA_PERGUNTA,
        )
        .await;
        let Some(oferta) = ofertas
            .into_iter()
            .find(|oferta| destino_da_familia(destino, oferta.sala.is_ipv4()).is_some())
        else {
            return (Vec::new(), DesfechoDaPonte::NenhumaServeAgora);
        };
        let nome_da_ponte = oferta.amigo.nome.clone();
        let ja_aceita = aceitas
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(&oferta.amigo.codigo);
        if ja_aceita {
            tracing::info!(
                "repasse de amigo: quem recebe já aceitou esta ponte nesta ligação; sem perguntar \
                 de novo"
            );
        }
        if let Some((codigo, chave)) = chave_de_quem_recebe.filter(|_| !ja_aceita) {
            let pedido = seele_proto::encontro::aceite::PedidoDeAceite {
                quem_liga: nome_que_serve(&self.meu_nome),
                quem_repassa: nome_que_serve(&nome_da_ponte),
            };
            match consultar_o_aceite(&self.ponto, codigo, &chave, &pedido, PRAZO_DO_ACEITE).await {
                Ok(()) => aceitas
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(oferta.amigo.codigo),
                Err(FalhaDoAceite::Recusado) => {
                    return (
                        Vec::new(),
                        DesfechoDaPonte::Recusado {
                            ponte: nome_da_ponte,
                        },
                    )
                }
                Err(falha) => {
                    tracing::info!(%falha, "repasse de amigo: o aceite não veio");
                    return (
                        Vec::new(),
                        DesfechoDaPonte::SemAceite {
                            ponte: nome_da_ponte,
                        },
                    );
                }
            }
        }
        let Some(ip) = destino_da_familia(destino, oferta.sala.is_ipv4()) else {
            return (Vec::new(), DesfechoDaPonte::NenhumaServeAgora);
        };
        match credencial_para(&oferta, ip, &self.minha, PRAZO_DA_PERGUNTA).await {
            Ok(relay) => (
                vec![relay],
                DesfechoDaPonte::Pela {
                    ponte: nome_da_ponte,
                },
            ),
            Err(falha) => {
                tracing::info!(%falha, "repasse de amigo: a credencial não veio");
                (
                    Vec::new(),
                    DesfechoDaPonte::SemCredencial {
                        ponte: nome_da_ponte,
                    },
                )
            }
        }
    }
}

/// O IP de quem recebe para a credencial: o primeiro da família da ponte (o
/// repasse não cruza famílias), na ordem do `AQUI` (o público primeiro).
fn destino_da_familia(destino: &crate::enlace::DestinoDoRelay, v4: bool) -> Option<IpAddr> {
    destino
        .ips_do_anfitriao
        .iter()
        .copied()
        .find(|ip| ip.is_ipv4() == v4)
}

/// Um nome que cabe no aceite (até 64 bytes, sem controle, não vazio).
fn nome_que_serve(nome: &str) -> String {
    let limpo: String = nome.chars().filter(|c| !c.is_control()).collect();
    let mut cortado = String::new();
    for c in limpo.trim().chars() {
        if cortado.len() + c.len_utf8() > seele_proto::encontro::aceite::LIMITE_DO_NOME {
            break;
        }
        cortado.push(c);
    }
    if cortado.is_empty() {
        "?".to_owned()
    } else {
        cortado
    }
}

fn agora_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

pub mod opcao;

#[cfg(test)]
mod testes;
