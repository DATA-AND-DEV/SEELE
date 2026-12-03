//! **O lado do membro da nuvem** (parte N6 do plano «a voz e a tela pela
//! nuvem»; o contrato com o servidor está no ADR 0075): a segunda conexão,
//! com o SFU da Cloudflare de quem hospeda, para a voz, a tela e a câmera.
//!
//! Uma [`NuvemDoCliente`] por conexão com um servidor 15. Ela é um ator (uma
//! tarefa) que:
//!
//! - diz `NuvemPossivel` ao entrar e, com o `NuvemLigada`, abre a conexão com a
//!   nuvem ([`seele_enlace::nuvem::ConexaoDaNuvem`]) e conduz o fio 15 do lado
//!   do membro: `NuvemAbrir`, `NuvemPublicar` (a voz logo na abertura, a tela
//!   ou a câmera e o som dela quando a transmissão começa, cada uma depois de
//!   pedir a vez com `NuvemQueroPublicar` e recebê-la em `NuvemSuaVez`) e as
//!   respostas aos `NuvemAssinar`;
//! - guarda a chave do grupo (`ChaveDoGrupo`) e cifra e decifra cada quadro
//!   ([`seele_proto::cifra_de_midia`]);
//! - entrega o que chega: a voz, como datagramas iguais aos de hoje, ao
//!   [`crate::client::MediaChannel`] (a cadeia da voz não muda: o FEC, o buffer
//!   de chegada, o diagnóstico e «quem está falando» seguem lendo de lá); a
//!   tela, ao mesmo leitor da faixa que desce de quem hospeda
//!   ([`crate::client::LeitorDaFaixa`]);
//! - manda a voz calada a cada [`INTERVALO_DA_VOZ_CALADA_MS`] com o portão
//!   fechado, para a faixa de quem não fala continuar assinável;
//! - relata o que recebeu a cada [`RELATO_DO_RECEBIDO`] (`NuvemRecebido`).
//!
//! Só o motor do enlace escreve no controle: o que o ator quer dizer ao
//! servidor, ou pedir ao motor, vai pela [`FilaDaNuvem`] ([`ParaOMotor`]).
//!
//! # A volta ao caminho de hoje
//!
//! `NuvemDesligada`, ou a conexão com a nuvem caindo, fecha a conexão e
//! esquece as faixas: a voz volta a sair por quem hospeda no quadro seguinte
//! (o [`crate::client::MediaChannel`] olha a cada envio), e o motor recebe
//! [`ParaOMotor::Desligou`] para refazer o que pede ao servidor.
//!
//! # O pedido de quadro-chave
//!
//! Pelo controle (`RequestKeyFrame`), e não pelo PLI, que a Cloudflare filtra
//! (a prova, rodada 2). O PLI sai também: quando passa, chega antes.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use seele_enlace::nuvem::{ConexaoDaNuvem, EventoDaNuvem, RemetenteDaNuvem};
use seele_enlace::Trilha;
use seele_proto::cifra_de_midia::{ChaveDaEpoca, Cifrador, Decifrador};
use seele_proto::control::{ClientMessage, ServerMessage};
use seele_proto::ids::{PersonId, ScreenId, Ssrc};
use seele_proto::media::MediaHeader;
use seele_proto::nuvem::{
    e_voz_calada, FaixaAssinada, FaixaPublicada, MotivoDaNuvem, TipoDeFaixa,
    INTERVALO_DA_VOZ_CALADA_MS, QUADRO_DA_VOZ_CALADA, SILENCIO_QUE_E_QUEDA_COM_UMA_VOZ_MS,
    SILENCIO_QUE_E_QUEDA_MS,
};
use seele_proto::screen::{ScreenHeader, ScreenSource};
use tokio::sync::mpsc;

use crate::client::{DestinoDaFaixa, LeitorDaFaixa};

/// De quanto em quanto o membro diz quanto recebeu da nuvem.
pub const RELATO_DO_RECEBIDO: Duration = Duration::from_secs(30);

/// Por quanto tempo depois do último quadro de voz (que não seja a voz
/// calada) a pessoa ainda conta como falando: o mesmo rabo do servidor
/// (`SPEAKING_TAIL`, 250 ms), para a marca acender e apagar igual pelos dois
/// caminhos.
pub const RABO_DA_FALA: Duration = Duration::from_millis(250);

/// **Quanto silêncio da nuvem é queda**, com `vozes` faixas de voz assinadas
/// (decisão do coordenador, 02/12/2026): com a voz calada a cada 200 ms,
/// toda faixa de voz assinada manda alguma coisa. Com duas ou mais, todas
/// caladas por [`SILENCIO_QUE_E_QUEDA_MS`] é a nuvem que sumiu; com uma só,
/// [`SILENCIO_QUE_E_QUEDA_COM_UMA_VOZ_MS`], porque uma pessoa pode calar por
/// conta própria (o WebKit para a própria voz por ~1 s ao assinar uma tela).
/// Sem voz assinada, o silêncio não diz nada.
#[must_use]
pub fn limiar_do_silencio(vozes: usize) -> Option<Duration> {
    let ms = match vozes {
        0 => return None,
        1 => SILENCIO_QUE_E_QUEDA_COM_UMA_VOZ_MS,
        _ => SILENCIO_QUE_E_QUEDA_MS,
    };
    Some(Duration::from_millis(u64::from(ms)))
}

/// Quantos datagramas de voz da nuvem esperam a cadeia da voz. Cheia, o mais
/// novo é largado, como a fila de voz do enlace (`seele_enlace::FILA_DE_VOZ`).
pub const FILA_DA_VOZ_DA_NUVEM: usize = 256;

/// O que o ator da nuvem pede ao motor do enlace.
#[derive(Debug, Clone, PartialEq)]
pub enum ParaOMotor {
    /// Escreva esta mensagem no controle.
    Escrever(ClientMessage),
    /// A transmissão desta pessoa precisa de um quadro-chave: a faixa dela
    /// acabou de ser publicada, ou alguém pediu pelo PLI.
    PedirChaveDaTela,
    /// A transmissão que esta pessoa assiste pela nuvem quebrou: peça um
    /// quadro-chave a quem transmite (`RequestKeyFrame`).
    PedirChaveDe(ScreenId),
    /// A nuvem saiu: a voz e a tela voltaram ao caminho de hoje.
    Desligou(MotivoDaNuvem),
    /// Quem está falando pela nuvem, medido aqui, do lado de quem ouve: o
    /// servidor decide o `speaking` pelos datagramas que passam por ele, e a
    /// voz pela nuvem não passa. Sai a cada mudança.
    Falando(std::collections::BTreeSet<PersonId>),
}

/// A fila do que o ator diz ao motor. Um punho, como a fila da mídia.
pub type FilaDaNuvem = Arc<tokio::sync::Mutex<mpsc::UnboundedReceiver<ParaOMotor>>>;

/// Uma faixa publicada: por onde ela sai, e com que cifra.
struct Saida {
    remetente: RemetenteDaNuvem,
    mid: String,
    tipo: TipoDeFaixa,
    /// O número que o servidor deu à faixa (`NuvemPublicada`).
    numero: u32,
    /// `None` enquanto nenhuma chave chegou: o quadro é largado.
    cifrador: Option<Cifrador>,
    /// Quando saiu o último quadro, e o tempo RTP dele (a voz calada segue
    /// dele).
    ultimo: Option<(Instant, u64)>,
}

impl Saida {
    /// Cifra e manda. `false` se não saiu.
    fn mandar(&mut self, tempo: u64, quadro: &[u8]) -> bool {
        let Some(cifrador) = self.cifrador.as_mut() else {
            return false;
        };
        let Ok(cifrado) = cifrador.cifrar(self.tipo.carga(), quadro) else {
            return false;
        };
        self.ultimo = Some((Instant::now(), tempo));
        self.remetente
            .mandar(&self.mid, tempo, cifrado.into())
            .is_ok()
    }
}

/// O que o ator, a voz e a tela dividem.
#[derive(Default)]
struct Comum {
    /// A nuvem está ligada para esta conexão: a voz e a tela saem por ela, e
    /// não por quem hospeda (mesmo antes de a faixa estar publicada, quando o
    /// quadro é largado).
    ligada: AtomicBool,
    voz: Mutex<Option<Saida>>,
    /// A tela ou a câmera que esta pessoa publica.
    video: Mutex<Option<Saida>>,
    som_da_tela: Mutex<Option<Saida>>,
    /// Os quadros da voz que a nuvem largou por não ter faixa ou cifra.
    largados: AtomicU64,
    /// A conexão aberta com a nuvem, e o número dela (cresce a cada conexão
    /// nova): de onde a transmissão lê a banda ([`TelaNaNuvem::banda`]).
    conexao: Mutex<Option<(u64, RemetenteDaNuvem)>>,
    conexoes: AtomicU64,
}

fn travar<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// O lado da voz da nuvem, para o [`crate::client::MediaChannel`].
#[derive(Clone)]
pub struct VozDaNuvem {
    comum: Arc<Comum>,
    entrada: Arc<tokio::sync::Mutex<mpsc::Receiver<Vec<u8>>>>,
}

impl std::fmt::Debug for VozDaNuvem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VozDaNuvem")
            .field("ligada", &self.ligada())
            .finish_non_exhaustive()
    }
}

impl VozDaNuvem {
    /// A voz sai pela nuvem agora.
    #[must_use]
    pub fn ligada(&self) -> bool {
        self.comum.ligada.load(Ordering::Relaxed)
    }

    /// Manda um datagrama de voz (o de hoje: cabeçalho e Opus) pela nuvem:
    /// só o Opus vai, cifrado, com o tempo do cabeçalho. Com a nuvem ligada e
    /// a faixa ainda não publicada (ou silenciada), o quadro é largado.
    pub fn mandar(&self, datagrama: &[u8]) {
        let Ok((cabecalho, opus)) = MediaHeader::decode(datagrama) else {
            return;
        };
        let saiu = travar(&self.comum.voz)
            .as_mut()
            .is_some_and(|saida| saida.mandar(u64::from(cabecalho.timestamp), opus));
        if !saiu {
            self.comum.largados.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// O próximo datagrama de voz que chegou da nuvem, já decifrado e com o
    /// cabeçalho de hoje (a fonte de quem fala). `None` quando o ator acabou.
    pub async fn proximo(&self) -> Option<Vec<u8>> {
        self.entrada.lock().await.recv().await
    }

    /// Os quadros de voz largados até agora (sem faixa ou sem chave).
    #[must_use]
    pub fn largados(&self) -> u64 {
        self.comum.largados.load(Ordering::Relaxed)
    }
}

/// O lado da tela da nuvem, para a transmissão desta pessoa
/// ([`crate::tela::Transmissao`]).
#[derive(Clone)]
pub struct TelaNaNuvem {
    comum: Arc<Comum>,
}

impl std::fmt::Debug for TelaNaNuvem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TelaNaNuvem")
            .field("ligada", &self.ligada())
            .finish()
    }
}

impl TelaNaNuvem {
    /// A tela sai pela nuvem agora (e não por quem hospeda).
    #[must_use]
    pub fn ligada(&self) -> bool {
        self.comum.ligada.load(Ordering::Relaxed)
    }

    /// **A banda da nuvem**: o remetente da conexão aberta, para a transmissão
    /// ler a estimativa dela (e semeá-la), e o número da conexão (uma
    /// reconexão abre outra, que recomeça a estimativa). `None` com a nuvem
    /// desligada para esta conexão: aí o vídeo sai por quem hospeda, e é a
    /// estimativa daquela mídia que vale (N13: o teto lia a de quem hospeda
    /// também com o vídeo saindo pela nuvem).
    #[must_use]
    pub fn banda(&self) -> Option<(u64, RemetenteDaNuvem)> {
        if !self.ligada() {
            return None;
        }
        travar(&self.comum.conexao).clone()
    }

    /// Cifra e manda um quadro (o vídeo) ou um pacote (o som da tela). `false`
    /// se não saiu: a faixa ainda não está publicada, ou não há chave.
    #[must_use]
    pub fn mandar(&self, trilha: Trilha, tempo: u64, bytes: &[u8]) -> bool {
        let saida = match trilha {
            Trilha::Video => &self.comum.video,
            Trilha::Som => &self.comum.som_da_tela,
        };
        travar(saida)
            .as_mut()
            .is_some_and(|saida| saida.mandar(tempo, bytes))
    }
}

/// O que entra no ator.
enum Entrada {
    DoServidor(ServerMessage),
    Transmitir(Option<ScreenSource>),
}

/// A nuvem de uma conexão com um servidor 15. Largada, o ator acaba e a
/// conexão com a nuvem fecha.
pub struct NuvemDoCliente {
    comum: Arc<Comum>,
    entradas: mpsc::UnboundedSender<Entrada>,
    fila: FilaDaNuvem,
    voz: VozDaNuvem,
    ator: tokio::task::JoinHandle<()>,
}

impl std::fmt::Debug for NuvemDoCliente {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NuvemDoCliente")
            .field("ligada", &self.ligada())
            .finish_non_exhaustive()
    }
}

impl Drop for NuvemDoCliente {
    fn drop(&mut self) {
        self.ator.abort();
    }
}

impl NuvemDoCliente {
    /// Começa a nuvem de uma conexão: o ator nasce e pede ao motor que diga
    /// `NuvemPossivel`. `descendo` é por onde a transmissão assistida desce
    /// (o mesmo destino da faixa da mídia de quem hospeda).
    #[must_use]
    pub fn comecar(descendo: DestinoDaFaixa) -> Self {
        let comum = Arc::new(Comum::default());
        let (entradas, entradas_rx) = mpsc::unbounded_channel();
        let (para_o_motor, fila) = mpsc::unbounded_channel();
        let (voz_tx, voz_rx) = mpsc::channel(FILA_DA_VOZ_DA_NUVEM);
        let _ = para_o_motor.send(ParaOMotor::Escrever(ClientMessage::NuvemPossivel));
        let ator = Ator {
            comum: Arc::clone(&comum),
            para_o_motor,
            voz: voz_tx,
            descendo,
            conexao: None,
            chaves: Vec::new(),
            decifrador: Decifrador::default(),
            negociando: None,
            a_publicar: VecDeque::new(),
            assinar_depois: None,
            assinadas: HashMap::new(),
            ssrc_de: HashMap::new(),
            dono_da_tela: HashMap::new(),
            tela_que_desce: None,
            leitor: LeitorDaFaixa::default(),
            pulados: HashMap::new(),
            transmitindo: None,
            recebidos_relatados: 0,
            falando: HashMap::new(),
            ligou: false,
            ultimo_sinal_da_voz: None,
        };
        let tarefa = tokio::spawn(ator.rodar(entradas_rx));
        Self {
            voz: VozDaNuvem {
                comum: Arc::clone(&comum),
                entrada: Arc::new(tokio::sync::Mutex::new(voz_rx)),
            },
            comum,
            entradas,
            fila: Arc::new(tokio::sync::Mutex::new(fila)),
            ator: tarefa,
        }
    }

    /// Uma mensagem do servidor: o ator lê as da nuvem e as que dizem quem é
    /// quem (as fontes de voz, os donos das telas, a abertura da tela que
    /// desce). As outras ele ignora.
    pub fn ouvir(&self, mensagem: &ServerMessage) {
        if interessa(mensagem) {
            let _ = self.entradas.send(Entrada::DoServidor(mensagem.clone()));
        }
    }

    /// Esta pessoa começou (com a origem) ou parou (`None`) de transmitir:
    /// com a nuvem ligada, a tela ou a câmera e o som dela são publicados.
    pub fn transmitir(&self, origem: Option<ScreenSource>) {
        let _ = self.entradas.send(Entrada::Transmitir(origem));
    }

    /// A voz e a tela desta conexão saem pela nuvem agora.
    #[must_use]
    pub fn ligada(&self) -> bool {
        self.comum.ligada.load(Ordering::Relaxed)
    }

    /// O punho da voz, para o [`crate::client::MediaChannel`].
    #[must_use]
    pub fn voz(&self) -> VozDaNuvem {
        self.voz.clone()
    }

    /// O punho da tela, para a transmissão desta pessoa.
    #[must_use]
    pub fn tela(&self) -> TelaNaNuvem {
        TelaNaNuvem {
            comum: Arc::clone(&self.comum),
        }
    }

    /// A fila do que o ator pede ao motor.
    #[must_use]
    pub fn fila(&self) -> FilaDaNuvem {
        Arc::clone(&self.fila)
    }
}

/// As mensagens do servidor que o ator lê.
const fn interessa(mensagem: &ServerMessage) -> bool {
    matches!(
        mensagem,
        ServerMessage::NuvemLigada
            | ServerMessage::NuvemDesligada { .. }
            | ServerMessage::NuvemAberta { .. }
            | ServerMessage::NuvemPublicada { .. }
            | ServerMessage::NuvemAssinar { .. }
            | ServerMessage::NuvemSuaVez
            | ServerMessage::NuvemFechou { .. }
            | ServerMessage::ChaveDoGrupo { .. }
            | ServerMessage::Session { .. }
            | ServerMessage::PersonJoined { .. }
            | ServerMessage::PersonPresent { .. }
            | ServerMessage::ScreenShareStarted { .. }
            | ServerMessage::TelaPorMidia { .. }
    )
}

/// A negociação em curso com a nuvem: uma por vez.
#[derive(Debug)]
enum Negociando {
    Abrindo,
    /// Pediu a vez (`NuvemQueroPublicar`) e espera o `NuvemSuaVez`: ainda sem
    /// oferta, então um `NuvemAssinar` nesse meio tempo é respondido na hora.
    PedindoAVez,
    Publicando(Vec<(String, TipoDeFaixa)>),
}

/// O número de sequência da voz que vai à cadeia: o RTP, menos as vozes
/// caladas que vieram antes (elas não vão à cadeia, e um salto lá é perda).
#[must_use]
pub fn sequencia_da_voz(rtp: u64, caladas_antes: u64) -> u16 {
    #[allow(
        clippy::cast_possible_truncation,
        reason = "a sequência do cabeçalho da voz é de 16 bits e dá a volta"
    )]
    let seq = rtp.wrapping_sub(caladas_antes) as u16;
    seq
}

/// O datagrama de hoje (cabeçalho e Opus) para uma voz que chegou da nuvem.
#[must_use]
pub fn datagrama_da_voz(ssrc: Ssrc, seq: u16, tempo: u64, opus: &[u8]) -> Option<Vec<u8>> {
    #[allow(
        clippy::cast_possible_truncation,
        reason = "o carimbo da voz é de 32 bits e dá a volta, como no RTP"
    )]
    let timestamp = tempo as u32;
    let cabecalho = MediaHeader {
        ssrc: ssrc.get(),
        seq,
        timestamp,
    };
    let mut saida = vec![0_u8; seele_proto::media::HEADER_LEN + opus.len()];
    let tamanho = cabecalho.encode_datagram(opus, &mut saida).ok()?;
    saida.truncate(tamanho);
    Some(saida)
}

/// Se esta faixa já sai pela nuvem.
fn publicada_em(comum: &Comum, tipo: TipoDeFaixa) -> bool {
    let saida = match tipo {
        TipoDeFaixa::Voz => &comum.voz,
        TipoDeFaixa::Tela | TipoDeFaixa::Camera => &comum.video,
        TipoDeFaixa::SomDaTela => &comum.som_da_tela,
    };
    travar(saida).as_ref().is_some_and(|s| s.tipo == tipo)
}

/// A faixa de vídeo que uma origem de transmissão publica.
const fn faixa_da_origem(origem: ScreenSource) -> TipoDeFaixa {
    match origem {
        ScreenSource::Camera => TipoDeFaixa::Camera,
        _ => TipoDeFaixa::Tela,
    }
}

const fn trilha_da_faixa(tipo: TipoDeFaixa) -> Trilha {
    match tipo {
        TipoDeFaixa::Voz | TipoDeFaixa::SomDaTela => Trilha::Som,
        TipoDeFaixa::Tela | TipoDeFaixa::Camera => Trilha::Video,
    }
}

struct Ator {
    comum: Arc<Comum>,
    para_o_motor: mpsc::UnboundedSender<ParaOMotor>,
    voz: mpsc::Sender<Vec<u8>>,
    descendo: DestinoDaFaixa,
    conexao: Option<ConexaoDaNuvem>,
    /// As duas chaves mais novas.
    chaves: Vec<ChaveDaEpoca>,
    decifrador: Decifrador,
    negociando: Option<Negociando>,
    a_publicar: VecDeque<Vec<TipoDeFaixa>>,
    /// Um `NuvemAssinar` que chegou com uma oferta nossa esperando resposta.
    assinar_depois: Option<(String, Vec<FaixaAssinada>)>,
    assinadas: HashMap<String, FaixaAssinada>,
    ssrc_de: HashMap<PersonId, Ssrc>,
    dono_da_tela: HashMap<ScreenId, PersonId>,
    tela_que_desce: Option<ScreenId>,
    leitor: LeitorDaFaixa,
    /// As vozes caladas que chegaram de cada `mid`.
    pulados: HashMap<String, u64>,
    transmitindo: Option<ScreenSource>,
    recebidos_relatados: u64,
    /// Quem falou pela nuvem, e quando foi o último quadro.
    falando: HashMap<PersonId, Instant>,
    /// A conexão com a nuvem ligou (o ICE e o DTLS).
    ligou: bool,
    /// O último pacote que chegou numa faixa de voz assinada (a voz calada
    /// conta), ou a última assinatura respondida: o relógio do silêncio que é
    /// queda ([`limiar_do_silencio`]).
    ultimo_sinal_da_voz: Option<Instant>,
}

impl Ator {
    async fn rodar(mut self, mut entradas: mpsc::UnboundedReceiver<Entrada>) {
        let mut tique = tokio::time::interval(Duration::from_millis(100));
        tique.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut relato = tokio::time::interval(RELATO_DO_RECEBIDO);
        relato.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        relato.tick().await;
        loop {
            tokio::select! {
                entrada = entradas.recv() => match entrada {
                    Some(Entrada::DoServidor(mensagem)) => self.ouviu(mensagem).await,
                    Some(Entrada::Transmitir(origem)) => self.transmitir(origem).await,
                    None => break,
                },
                evento = proximo_da_nuvem(self.conexao.as_mut()) => match evento {
                    Some(evento) => self.da_nuvem(evento),
                    None => self.desligar(MotivoDaNuvem::Falha),
                },
                _ = tique.tick() => {
                    self.voz_calada();
                    self.calar_quem_parou();
                    self.conferir_o_silencio();
                }
                _ = relato.tick() => self.relatar(),
            }
        }
        self.esquecer();
    }

    fn dizer(&self, pedido: ParaOMotor) {
        let _ = self.para_o_motor.send(pedido);
    }

    fn remetente(&self) -> Option<RemetenteDaNuvem> {
        self.conexao.as_ref().map(ConexaoDaNuvem::remetente)
    }

    async fn ouviu(&mut self, mensagem: ServerMessage) {
        match mensagem {
            ServerMessage::Session { person, ssrc, .. } => {
                self.ssrc_de.insert(person, ssrc);
            }
            ServerMessage::PersonJoined { profile, ssrc, .. }
            | ServerMessage::PersonPresent { profile, ssrc } => {
                self.ssrc_de.insert(profile.id, ssrc);
            }
            ServerMessage::ScreenShareStarted { person, screen, .. } => {
                self.dono_da_tela.insert(screen, person);
            }
            ServerMessage::TelaPorMidia { abertura, .. } => {
                if let Ok((cabecalho, _)) = ScreenHeader::decode(&abertura) {
                    self.tela_que_desce = Some(cabecalho.screen);
                }
            }
            ServerMessage::ChaveDoGrupo { epoca, chave } => {
                self.chave_nova(ChaveDaEpoca::do_fio(epoca, chave));
            }
            ServerMessage::NuvemLigada => self.abrir().await,
            ServerMessage::NuvemAberta { resposta } => self.aberta(&resposta).await,
            ServerMessage::NuvemPublicada {
                resposta,
                remetentes,
            } => self.publicada(&resposta, &remetentes).await,
            ServerMessage::NuvemSuaVez => self.sua_vez().await,
            ServerMessage::NuvemAssinar { oferta, faixas } => match self.negociando.take() {
                // A abertura ainda sem resposta: a nuvem não assina antes
                // dela, mas se assinar, espera.
                Some(Negociando::Abrindo) => {
                    self.negociando = Some(Negociando::Abrindo);
                    self.assinar_depois = Some((oferta, faixas));
                }
                // Com a vez pedida e ainda não dada, não há oferta nossa: a
                // assinatura é respondida, e a vez vem depois dela.
                Some(Negociando::PedindoAVez) => {
                    self.negociando = Some(Negociando::PedindoAVez);
                    self.assinar(&oferta, faixas).await;
                }
                // **Só defesa** (ADR 0075, «a vez»): o servidor não assina
                // para quem tem a vez, então isto só acontece se a vez
                // venceu antes da oferta chegar, e ele recusou o nosso
                // `NuvemPublicar`. No `str0m`, desfazer a oferta pendente é
                // seguro (o defeito do rollback é do navegador): responde a
                // dele e pede a vez de novo.
                Some(Negociando::Publicando(faixas_pendentes)) => {
                    tracing::warn!(
                        "um NuvemAssinar com a nossa oferta sem resposta (a vez venceu?)"
                    );
                    let tipos: Vec<TipoDeFaixa> =
                        faixas_pendentes.into_iter().map(|(_, tipo)| tipo).collect();
                    self.a_publicar.push_front(tipos);
                    self.responder(&oferta, faixas, true).await;
                    self.seguir().await;
                }
                None => {
                    self.assinar(&oferta, faixas).await;
                    self.seguir().await;
                }
            },
            ServerMessage::NuvemFechou { mids } => self.fechou(&mids),
            ServerMessage::NuvemDesligada { motivo } => self.desligar(motivo),
            _ => {}
        }
    }

    fn chave_nova(&mut self, chave: ChaveDaEpoca) {
        if self.chaves.iter().any(|c| c.epoca >= chave.epoca) {
            return;
        }
        self.decifrador.trocar_chave(&chave);
        // **Quem publica troca de chave mantendo o remetente** (ADR 0075): o
        // servidor nunca repete um remetente, então o nonce não se repete.
        for saida in [&self.comum.voz, &self.comum.video, &self.comum.som_da_tela] {
            if let Some(saida) = travar(saida).as_mut() {
                saida.cifrador = Some(Cifrador::novo(&chave, saida.numero));
            }
        }
        self.chaves.push(chave);
        self.chaves.sort_by_key(|c| c.epoca);
        if self.chaves.len() > 2 {
            self.chaves.remove(0);
        }
    }

    async fn abrir(&mut self) {
        // Um `NuvemLigada` com a conexão já aberta não abre outra.
        if self.conexao.is_some() {
            return;
        }
        let conexao = match ConexaoDaNuvem::abrir().await {
            Ok(conexao) => conexao,
            Err(erro) => {
                tracing::warn!(%erro, "a conexão com a nuvem não abriu; a voz segue por quem hospeda");
                return;
            }
        };
        match conexao.remetente().abrir().await {
            Ok(oferta) => {
                let numero = self.comum.conexoes.fetch_add(1, Ordering::Relaxed) + 1;
                *travar(&self.comum.conexao) = Some((numero, conexao.remetente()));
                self.conexao = Some(conexao);
                self.negociando = Some(Negociando::Abrindo);
                self.comum.ligada.store(true, Ordering::Relaxed);
                self.dizer(ParaOMotor::Escrever(ClientMessage::NuvemAbrir { oferta }));
            }
            Err(erro) => tracing::warn!(%erro, "a oferta de abertura da nuvem não saiu"),
        }
    }

    async fn aberta(&mut self, resposta: &str) {
        if !matches!(self.negociando, Some(Negociando::Abrindo)) {
            return;
        }
        self.negociando = None;
        let Some(remetente) = self.remetente() else {
            return;
        };
        if let Err(erro) = remetente.aceitar_resposta(resposta).await {
            tracing::warn!(%erro, "a resposta da abertura da nuvem foi recusada");
            self.desligar(MotivoDaNuvem::Falha);
            return;
        }
        tracing::info!("a conexão com a nuvem abriu: a voz e a tela saem por ela");
        // A voz, sempre; a tela, se esta pessoa já transmitia.
        self.a_publicar.push_back(vec![TipoDeFaixa::Voz]);
        if let Some(origem) = self.transmitindo {
            self.a_publicar
                .push_back(vec![faixa_da_origem(origem), TipoDeFaixa::SomDaTela]);
        }
        self.seguir().await;
    }

    /// A próxima negociação, se nenhuma está em curso: com algo a publicar,
    /// pede a vez (a oferta só sai com o `NuvemSuaVez`, em [`Self::sua_vez`]).
    async fn seguir(&mut self) {
        if self.negociando.is_some() {
            return;
        }
        if let Some((oferta, faixas)) = self.assinar_depois.take() {
            self.assinar(&oferta, faixas).await;
        }
        if self.remetente().is_none() {
            return;
        }
        self.a_publicar
            .retain(|tipos| tipos.iter().any(|t| !publicada_em(&self.comum, *t)));
        if !self.a_publicar.is_empty() {
            self.dizer(ParaOMotor::Escrever(ClientMessage::NuvemQueroPublicar));
            self.negociando = Some(Negociando::PedindoAVez);
        }
    }

    /// `NuvemSuaVez`: só agora a oferta da publicação é criada. Nada mais a
    /// publicar (a tela parou nesse meio tempo) deixa a vez vencer no
    /// servidor.
    async fn sua_vez(&mut self) {
        if !matches!(self.negociando, Some(Negociando::PedindoAVez)) {
            tracing::debug!("um NuvemSuaVez sem pedido");
            return;
        }
        self.negociando = None;
        let Some(remetente) = self.remetente() else {
            return;
        };
        while let Some(tipos) = self.a_publicar.pop_front() {
            // O que já está publicado não se publica de novo.
            let tipos: Vec<TipoDeFaixa> = tipos
                .into_iter()
                .filter(|t| !self.publicada_ja(*t))
                .collect();
            if tipos.is_empty() {
                continue;
            }
            let trilhas: Vec<Trilha> = tipos.iter().map(|t| trilha_da_faixa(*t)).collect();
            match remetente.oferecer(&trilhas).await {
                Ok(oferta) => {
                    let faixas: Vec<(String, TipoDeFaixa)> =
                        oferta.mids.into_iter().zip(tipos).collect();
                    self.dizer(ParaOMotor::Escrever(ClientMessage::NuvemPublicar {
                        oferta: oferta.sdp,
                        faixas: faixas
                            .iter()
                            .map(|(mid, tipo)| FaixaPublicada {
                                mid: mid.clone(),
                                tipo: *tipo,
                            })
                            .collect(),
                    }));
                    self.negociando = Some(Negociando::Publicando(faixas));
                    return;
                }
                Err(erro) => tracing::warn!(%erro, "a oferta da publicação na nuvem não saiu"),
            }
        }
        tracing::info!("a vez da nuvem chegou sem nada a publicar; ela vence no servidor");
    }

    fn publicada_ja(&self, tipo: TipoDeFaixa) -> bool {
        publicada_em(&self.comum, tipo)
    }

    async fn publicada(
        &mut self,
        resposta: &str,
        remetentes: &[seele_proto::nuvem::RemetenteDaFaixa],
    ) {
        let Some(Negociando::Publicando(faixas)) = self.negociando.take() else {
            return;
        };
        let Some(remetente) = self.remetente() else {
            return;
        };
        if let Err(erro) = remetente.aceitar_resposta(resposta).await {
            tracing::warn!(%erro, "a resposta da publicação na nuvem foi recusada");
            self.desligar(MotivoDaNuvem::Falha);
            return;
        }
        let chave = self.chaves.last().cloned();
        for (mid, tipo) in faixas {
            let Some(numero) = remetentes
                .iter()
                .find(|r| r.mid == mid)
                .map(|r| r.remetente)
            else {
                tracing::warn!(%mid, "a nuvem publicou uma faixa sem remetente; ela fica calada");
                continue;
            };
            let saida = Saida {
                remetente: remetente.clone(),
                mid,
                tipo,
                numero,
                cifrador: chave.as_ref().map(|c| Cifrador::novo(c, numero)),
                ultimo: None,
            };
            let lugar = match tipo {
                TipoDeFaixa::Voz => &self.comum.voz,
                TipoDeFaixa::Tela | TipoDeFaixa::Camera => &self.comum.video,
                TipoDeFaixa::SomDaTela => &self.comum.som_da_tela,
            };
            *travar(lugar) = Some(saida);
        }
        // Nenhuma chave pedida aqui (N13): ninguém assina a faixa nova antes
        // de a sonda do servidor achar pacotes nela, e quem assina pede a sua
        // ao chegar (`LeitorDaFaixa`). Uma chave pedida agora só gastava a
        // vez de `ENTRE_CHAVES_PELA_MIDIA`, e o primeiro que assiste esperava
        // o resto dela.
        self.seguir().await;
    }

    async fn assinar(&mut self, oferta: &str, faixas: Vec<FaixaAssinada>) {
        self.responder(oferta, faixas, false).await;
    }

    async fn responder(&mut self, oferta: &str, faixas: Vec<FaixaAssinada>, desfazer: bool) {
        let Some(remetente) = self.remetente() else {
            return;
        };
        let respondida = if desfazer {
            remetente
                .responder_desfazendo(oferta)
                .await
                .map(|(resposta, _)| resposta)
        } else {
            remetente.responder(oferta).await
        };
        match respondida {
            Ok(resposta) => {
                for faixa in faixas {
                    self.assinadas.insert(faixa.mid.clone(), faixa);
                    // A faixa nova tem o prazo inteiro para o primeiro pacote.
                    self.ultimo_sinal_da_voz = Some(Instant::now());
                }
                self.dizer(ParaOMotor::Escrever(ClientMessage::NuvemResposta {
                    resposta,
                }));
            }
            Err(erro) => {
                tracing::warn!(%erro, "a oferta da assinatura na nuvem foi recusada");
            }
        }
    }

    fn fechou(&mut self, mids: &[String]) {
        for mid in mids {
            self.assinadas.remove(mid);
            self.pulados.remove(mid);
            // Ou é uma faixa que esta pessoa publicava (silenciada por cargo):
            // ela para de sair.
            for saida in [&self.comum.voz, &self.comum.video, &self.comum.som_da_tela] {
                let mut saida = travar(saida);
                if saida.as_ref().is_some_and(|s| &s.mid == mid) {
                    *saida = None;
                }
            }
        }
    }

    async fn transmitir(&mut self, origem: Option<ScreenSource>) {
        self.transmitindo = origem;
        let Some(origem) = origem else {
            return;
        };
        if self.conexao.is_none() || matches!(self.negociando, Some(Negociando::Abrindo)) {
            // Sai na abertura.
            return;
        }
        let tipo = faixa_da_origem(origem);
        if !self.publicada_ja(tipo) {
            // Uma câmera depois de uma tela (ou o contrário) troca a faixa de
            // vídeo: a velha deixa de sair.
            *travar(&self.comum.video) = None;
            self.a_publicar
                .push_back(vec![tipo, TipoDeFaixa::SomDaTela]);
            self.seguir().await;
        } else {
            self.dizer(ParaOMotor::PedirChaveDaTela);
        }
    }

    fn da_nuvem(&mut self, evento: EventoDaNuvem) {
        match evento {
            EventoDaNuvem::Ligou => {
                tracing::debug!("a conexão com a nuvem ligou");
                self.ligou = true;
                self.ultimo_sinal_da_voz = Some(Instant::now());
            }
            EventoDaNuvem::Caiu => self.caiu("o ICE da conexão com a nuvem caiu"),
            EventoDaNuvem::PediramChave { mid } => {
                if travar(&self.comum.video)
                    .as_ref()
                    .is_some_and(|s| s.mid == mid)
                {
                    self.dizer(ParaOMotor::PedirChaveDaTela);
                }
            }
            EventoDaNuvem::Quadro {
                mid,
                trilha,
                tempo,
                sequencia,
                contiguo,
                bytes,
            } => self.quadro(&mid, trilha, tempo, sequencia, contiguo, &bytes),
        }
    }

    fn quadro(
        &mut self,
        mid: &str,
        trilha: Trilha,
        tempo: u64,
        sequencia: u64,
        contiguo: bool,
        bytes: &[u8],
    ) {
        let Some(faixa) = self.assinadas.get(mid) else {
            return;
        };
        if faixa.tipo == TipoDeFaixa::Voz {
            self.ultimo_sinal_da_voz = Some(Instant::now());
        }
        let (pessoa, tipo) = (faixa.pessoa, faixa.tipo);
        let Ok(claro) = self
            .decifrador
            .decifrar(tipo.carga(), faixa.remetente, bytes)
        else {
            return;
        };
        match tipo {
            TipoDeFaixa::Voz => {
                let pulados = self.pulados.entry(mid.to_owned()).or_insert(0);
                // A voz calada mantém a faixa viva e não é de ninguém: não
                // abre fonte, não acende «quem está falando» nem mexe no nível.
                if e_voz_calada(&claro) {
                    *pulados += 1;
                    return;
                }
                let seq = sequencia_da_voz(sequencia, *pulados);
                if self.falando.insert(pessoa, Instant::now()).is_none() {
                    self.dizer_quem_fala();
                }
                let Some(ssrc) = self.ssrc_de.get(&pessoa).copied() else {
                    return;
                };
                if let Some(datagrama) = datagrama_da_voz(ssrc, seq, tempo, &claro) {
                    let _ = self.voz.try_send(datagrama);
                }
            }
            TipoDeFaixa::Tela | TipoDeFaixa::Camera | TipoDeFaixa::SomDaTela => {
                // Só a transmissão que esta pessoa assiste pela faixa.
                let Some(tela) = self.tela_que_desce else {
                    return;
                };
                if self.dono_da_tela.get(&tela) != Some(&pessoa) {
                    return;
                }
                let para_o_motor = self.para_o_motor.clone();
                let conexao = self.remetente();
                let mid = mid.to_owned();
                self.leitor
                    .chegou(&self.descendo, trilha, contiguo, &claro, move || {
                        let _ = para_o_motor.send(ParaOMotor::PedirChaveDe(tela));
                        if let Some(conexao) = conexao {
                            conexao.pedir_chave(&mid);
                        }
                    });
            }
        }
    }

    /// A voz calada: com a faixa da voz publicada e nada saindo há
    /// [`INTERVALO_DA_VOZ_CALADA_MS`], um quadro Opus mínimo.
    fn voz_calada(&self) {
        let intervalo = Duration::from_millis(u64::from(INTERVALO_DA_VOZ_CALADA_MS));
        let mut voz = travar(&self.comum.voz);
        let Some(saida) = voz.as_mut() else {
            return;
        };
        let agora = Instant::now();
        let tempo = match saida.ultimo {
            Some((quando, _)) if agora.saturating_duration_since(quando) < intervalo => return,
            Some((quando, tempo)) => {
                let passou = agora.saturating_duration_since(quando).as_millis();
                tempo.wrapping_add(u64::try_from(passou).unwrap_or(0).saturating_mul(48))
            }
            None => 0,
        };
        let _ = saida.mandar(tempo, &QUADRO_DA_VOZ_CALADA);
    }

    /// **A nuvem sumiu, pelo silêncio**: ligada, com ao menos uma voz
    /// assinada, e nenhum pacote dela há [`limiar_do_silencio`].
    fn conferir_o_silencio(&mut self) {
        if !self.ligou || self.conexao.is_none() {
            return;
        }
        let vozes = self
            .assinadas
            .values()
            .filter(|f| f.tipo == TipoDeFaixa::Voz)
            .count();
        let Some(limiar) = limiar_do_silencio(vozes) else {
            return;
        };
        let calada_ha = self.ultimo_sinal_da_voz.map(|t| t.elapsed());
        if calada_ha.is_some_and(|t| t >= limiar) {
            self.caiu("nenhuma voz assinada trouxe pacote: a nuvem sumiu");
        }
    }

    /// **A queda notada por este membro** (o silêncio ou o ICE): ele volta ao
    /// caminho de hoje sozinho, sem esperar o servidor, e o diz a ele
    /// (`NuvemCaiu`, decisão do coordenador de 02/12/2026), que passa este
    /// membro para a ponte de quem hospeda.
    fn caiu(&mut self, porque: &str) {
        if self.conexao.is_none() {
            return;
        }
        tracing::warn!(
            porque,
            "a conexão com a nuvem caiu; a voz e a tela voltam por quem hospeda"
        );
        self.dizer_ao_servidor_que_caiu();
        self.desligar(MotivoDaNuvem::Falha);
    }

    /// O `NuvemCaiu` ao servidor: ele passa este membro para a ponte de quem
    /// hospeda (assina por ele e entrega pelo caminho de hoje), sem derrubar a
    /// nuvem dos outros. Os `WatchScreen` de novo saem pela volta
    /// (`ParaOMotor::Desligou`), depois desta mensagem.
    fn dizer_ao_servidor_que_caiu(&self) {
        self.dizer(ParaOMotor::Escrever(ClientMessage::NuvemCaiu));
    }

    fn dizer_quem_fala(&self) {
        self.dizer(ParaOMotor::Falando(self.falando.keys().copied().collect()));
    }

    /// Apaga a marca de quem não manda voz há [`RABO_DA_FALA`].
    fn calar_quem_parou(&mut self) {
        let antes = self.falando.len();
        self.falando
            .retain(|_, quando| quando.elapsed() < RABO_DA_FALA);
        if self.falando.len() != antes {
            self.dizer_quem_fala();
        }
    }

    fn relatar(&mut self) {
        let Some(remetente) = self.remetente() else {
            return;
        };
        let total = remetente.bytes_recebidos();
        let bytes = total.saturating_sub(self.recebidos_relatados);
        self.recebidos_relatados = total;
        if bytes > 0 {
            self.dizer(ParaOMotor::Escrever(ClientMessage::NuvemRecebido { bytes }));
        }
    }

    /// Fecha a conexão com a nuvem e esquece as faixas, sem avisar.
    fn esquecer(&mut self) {
        self.comum.ligada.store(false, Ordering::Relaxed);
        for saida in [&self.comum.voz, &self.comum.video, &self.comum.som_da_tela] {
            *travar(saida) = None;
        }
        *travar(&self.comum.conexao) = None;
        self.conexao = None;
        self.negociando = None;
        self.a_publicar.clear();
        self.assinar_depois = None;
        self.assinadas.clear();
        self.pulados.clear();
        self.recebidos_relatados = 0;
        self.leitor = LeitorDaFaixa::default();
        self.ligou = false;
        self.ultimo_sinal_da_voz = None;
        if !self.falando.is_empty() {
            self.falando.clear();
            self.dizer_quem_fala();
        }
    }

    fn desligar(&mut self, motivo: MotivoDaNuvem) {
        let estava = self.comum.ligada.load(Ordering::Relaxed) || self.conexao.is_some();
        self.esquecer();
        if estava {
            tracing::info!(
                ?motivo,
                "a nuvem saiu: a voz e a tela voltam por quem hospeda"
            );
            self.dizer(ParaOMotor::Desligou(motivo));
        }
    }
}

/// O próximo evento da conexão com a nuvem; sem conexão, nunca.
async fn proximo_da_nuvem(conexao: Option<&mut ConexaoDaNuvem>) -> Option<EventoDaNuvem> {
    match conexao {
        Some(conexao) => conexao.receber().await,
        None => std::future::pending().await,
    }
}

#[cfg(test)]
mod testes {
    /// O limiar segue quantas vozes o membro assina: nenhuma, nenhum; uma,
    /// 1500 ms; duas ou mais, 800 ms.
    #[test]
    fn o_limiar_do_silencio_depende_de_quantas_vozes_se_assinam() {
        use super::limiar_do_silencio;
        use std::time::Duration;
        assert_eq!(limiar_do_silencio(0), None);
        assert_eq!(limiar_do_silencio(1), Some(Duration::from_millis(1500)));
        assert_eq!(limiar_do_silencio(2), Some(Duration::from_millis(800)));
        assert_eq!(limiar_do_silencio(9), Some(Duration::from_millis(800)));
    }

    use super::*;

    #[test]
    fn a_voz_calada_nao_abre_buraco_na_sequencia() {
        // RTP 10, 11 (calada), 12: a cadeia vê 10 e 11.
        assert_eq!(sequencia_da_voz(10, 0), 10);
        assert_eq!(sequencia_da_voz(12, 1), 11);
        // E dá a volta como o seq de 16 bits.
        assert_eq!(sequencia_da_voz(65_536 + 3, 0), 3);
    }

    #[test]
    fn o_datagrama_da_voz_e_o_de_hoje() {
        let d = datagrama_da_voz(Ssrc(77), 5, 48_000 * 3, &[0xFC, 1, 2, 3]).unwrap();
        let (cabecalho, opus) = MediaHeader::decode(&d).unwrap();
        assert_eq!(cabecalho.ssrc, 77);
        assert_eq!(cabecalho.seq, 5);
        assert_eq!(cabecalho.timestamp, 144_000);
        assert_eq!(opus, &[0xFC, 1, 2, 3]);
    }

    #[test]
    fn a_camera_e_a_tela_sao_faixas_diferentes() {
        assert_eq!(faixa_da_origem(ScreenSource::Camera), TipoDeFaixa::Camera);
        assert_eq!(trilha_da_faixa(TipoDeFaixa::SomDaTela), Trilha::Som);
        assert_eq!(trilha_da_faixa(TipoDeFaixa::Camera), Trilha::Video);
    }
}
