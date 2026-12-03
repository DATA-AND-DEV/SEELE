//! **A voz e a tela pela nuvem de quem hospeda** (ADR 0075, plano N5): o
//! servidor conduz a sessão de cada membro no SFU da Cloudflare de quem
//! hospeda, entrega a chave do grupo e conta o uso.
//!
//! - [`chave`]: o chaveiro do grupo (a época, a troca, os remetentes);
//! - [`conducao`]: a regra inteira, pura: eventos entram, efeitos saem;
//! - `ponte`: quem hospeda como membro da nuvem, que assina para os membros
//!   antigos e entrega pelo caminho de hoje;
//! - [`Nuvem`]: o ator, uma tarefa por servidor (como a sala de voz, sem
//!   `Mutex`), que executa os efeitos com o `ClienteDoSfu`, lê o arquivo da
//!   nuvem e conta o uso nele.
//!
//! # O arquivo da nuvem
//!
//! O mesmo do app e do `seeled --nuvem` (`seele_nuvem::credencial`): a
//! credencial, o aceite, o teto único do relay e da nuvem, e o uso do mês. O
//! ator o relê a cada [`INTERVALO_DA_CONTA`]: soma o uso do intervalo (o maior
//! entre o estimado e o relatado), regrava, e diz à condução se a nuvem vale.
//! Reler a cada vez, em vez de guardar, é o que deixa quem hospeda mudar o
//! teto ou esquecer a credencial com o servidor de pé, e o que reduz a
//! corrida com o app, que grava o uso do relay no mesmo arquivo.

pub mod chave;
pub mod conducao;
mod ponte;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use seele_nuvem::api::{ClienteDoSfu, ErroDoSfu, Url, API_DO_SFU};
use seele_nuvem::credencial;
use seele_nuvem::uso::SemNuvem;
use seele_proto::control::{ClientMessage, ServerMessage};
use seele_proto::ids::{PersonId, ScreenId, SessionId, VoiceRoomId};
use seele_proto::nuvem::MotivoDaNuvem;
use seele_proto::screen::SCREEN_HEADER_LEN;
use tokio::sync::{broadcast, mpsc, oneshot};

use crate::server::Event;
use chave::Chaveiro;
use conducao::{Chamada, Conducao, Efeito, Evento, Resposta};

/// De quanto em quanto tempo o uso é somado no arquivo e a regra relida (o
/// desenho: os membros relatam a cada 30 s).
pub const INTERVALO_DA_CONTA: Duration = Duration::from_secs(30);

/// O tique da condução: o teste da API, a troca de época, e a sonda das
/// faixas sem pacotes (esta a cada segundo,
/// [`conducao::INTERVALO_DA_RESSONDA`]). 200 ms, para a voz de quem cai para a
/// ponte voltar em menos de 1 s (decisão do coordenador de 02/12/2026).
const INTERVALO_DO_TIQUE: Duration = Duration::from_millis(200);

/// Onde a nuvem de um servidor mora: o arquivo da credencial e a base da API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigDaNuvem {
    /// O arquivo da nuvem (o formato de `seele_nuvem::credencial`).
    pub arquivo: PathBuf,
    /// A base da API com o `/v1`: a da Cloudflare no produto, a do
    /// `SfuDeTeste` nos testes.
    pub base: Url,
    /// De quanto em quanto tempo o uso é somado e o arquivo relido
    /// ([`INTERVALO_DA_CONTA`] no produto; curto nos testes).
    pub intervalo_da_conta: Duration,
    /// De quanto em quanto tempo a API é testada com a nuvem ligada
    /// ([`conducao::INTERVALO_DO_TESTE`] no produto; curto nos testes).
    pub intervalo_do_teste: Duration,
}

impl ConfigDaNuvem {
    /// A nuvem com este arquivo e esta base, com os intervalos do produto.
    #[must_use]
    pub fn nova(arquivo: PathBuf, base: Url) -> Self {
        Self {
            arquivo,
            base,
            intervalo_da_conta: INTERVALO_DA_CONTA,
            intervalo_do_teste: conducao::INTERVALO_DO_TESTE,
        }
    }

    /// A nuvem da Cloudflare, com a credencial deste arquivo.
    ///
    /// # Panics
    ///
    /// Nunca: a base da Cloudflare é uma constante que se lê.
    #[must_use]
    #[allow(clippy::expect_used, reason = "a constante é uma URL válida")]
    pub fn da_cloudflare(arquivo: PathBuf) -> Self {
        Self::nova(
            arquivo,
            Url::parse(API_DO_SFU).expect("a base da Cloudflare"),
        )
    }
}

/// O que as sessões pedem ao ator.
enum Comando {
    Evento(Evento),
    Registrar {
        sessao: SessionId,
        saida: mpsc::Sender<ServerMessage>,
    },
    AssistePelaNuvem {
        sessao: SessionId,
        dono: PersonId,
        resposta: oneshot::Sender<bool>,
    },
    NaNuvem {
        sessao: SessionId,
        resposta: oneshot::Sender<bool>,
    },
    Salas(Arc<crate::voice_room::VoiceRooms>),
}

/// O ator da nuvem de um servidor. Barato de clonar; tudo o que ele faz é
/// mandar ao ator, sem esperar (menos [`Self::assiste_pela_nuvem`]).
#[derive(Clone)]
pub struct Nuvem {
    comandos: mpsc::UnboundedSender<Comando>,
    telas: ponte::TelasDaPonte,
}

impl std::fmt::Debug for Nuvem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Nuvem").finish_non_exhaustive()
    }
}

impl Nuvem {
    /// Sobe o ator. `eventos` é o barramento do servidor: é por ele que o ator
    /// sabe que uma transmissão de tela começou ou acabou.
    #[must_use]
    pub fn iniciar(config: ConfigDaNuvem, eventos: broadcast::Receiver<Event>) -> Self {
        let (comandos, entrada) = mpsc::unbounded_channel();
        let telas = ponte::TelasDaPonte::default();
        tokio::spawn(rodar(config, eventos, entrada, Arc::clone(&telas)));
        Self { comandos, telas }
    }

    /// As salas de voz do servidor, por onde a ponte entrega a voz aos
    /// membros antigos. Sem elas, a ponte não sobe.
    pub fn salas(&self, salas: Arc<crate::voice_room::VoiceRooms>) {
        let _ = self.comandos.send(Comando::Salas(salas));
    }

    /// A entrada da transmissão de `pessoa`, que transmite pela nuvem: o que
    /// a ponte decifra da tela dela, para quem assiste pelo caminho de hoje.
    /// Uma geração nova troca a entrada, e a anterior vê o fim.
    #[must_use]
    pub fn tela_da_ponte(&self, pessoa: PersonId) -> mpsc::Receiver<crate::midia::QuadroQueSobe> {
        let (entrada, quadros) = mpsc::channel(crate::midia::FILA_DE_ENTRADA);
        if let Ok(mut telas) = self.telas.lock() {
            telas.insert(pessoa, entrada);
        }
        quadros
    }

    fn evento(&self, evento: Evento) {
        let _ = self.comandos.send(Comando::Evento(evento));
    }

    /// Uma conexão entrou: `saida` é por onde o ator escreve a ela (o
    /// barramento de avisos da sessão).
    pub fn entrou(
        &self,
        sessao: SessionId,
        pessoa: PersonId,
        versao: u8,
        fala: bool,
        saida: mpsc::Sender<ServerMessage>,
    ) {
        let _ = self.comandos.send(Comando::Registrar { sessao, saida });
        self.evento(Evento::Entrou {
            sessao,
            pessoa,
            versao,
            fala,
        });
    }

    /// A conexão acabou.
    pub fn saiu(&self, sessao: SessionId) {
        self.evento(Evento::Saiu { sessao });
    }

    /// Uma mensagem da nuvem de um membro. As outras são ignoradas.
    pub fn mensagem(&self, sessao: SessionId, mensagem: ClientMessage) {
        let evento = match mensagem {
            ClientMessage::NuvemPossivel => Evento::Possivel { sessao },
            ClientMessage::NuvemAbrir { oferta } => Evento::Abrir { sessao, oferta },
            ClientMessage::NuvemPublicar { oferta, faixas } => Evento::Publicar {
                sessao,
                oferta,
                faixas,
            },
            ClientMessage::NuvemResposta { resposta } => Evento::Resposta { sessao, resposta },
            ClientMessage::NuvemRecebido { bytes } => Evento::Recebido { sessao, bytes },
            ClientMessage::NuvemCaiu => Evento::Caiu { sessao },
            ClientMessage::NuvemQueroPublicar => Evento::QueroPublicar { sessao },
            _ => return,
        };
        self.evento(evento);
    }

    /// A conexão mudou de sala de voz.
    pub fn sala(&self, sessao: SessionId, sala: Option<VoiceRoomId>) {
        self.evento(Evento::Sala { sessao, sala });
    }

    /// A permissão de falar desta pessoa mudou.
    pub fn fala(&self, pessoa: PersonId, fala: bool) {
        self.evento(Evento::Fala { pessoa, fala });
    }

    /// `WatchScreen` (`sim`) ou `UnwatchScreen`, conferido pela sessão.
    pub fn assistir(&self, sessao: SessionId, screen: ScreenId, dono: PersonId, sim: bool) {
        self.evento(Evento::Assistir {
            sessao,
            screen,
            dono,
            sim,
        });
    }

    /// `ClientMessage::TelaPorMidia` de quem transmite pela nuvem.
    pub fn abertura(&self, sessao: SessionId, abertura: [u8; SCREEN_HEADER_LEN]) {
        self.evento(Evento::Abertura { sessao, abertura });
    }

    /// Se esta conexão está na nuvem (o `TelaPorMidia` dela vai à nuvem). Com
    /// o ator fora, `false`.
    pub async fn na_nuvem(&self, sessao: SessionId) -> bool {
        let (resposta, recebe) = oneshot::channel();
        if self
            .comandos
            .send(Comando::NaNuvem { sessao, resposta })
            .is_err()
        {
            return false;
        }
        recebe.await.unwrap_or(false)
    }

    /// Se esta conexão assiste uma transmissão de `dono` pela nuvem (e então
    /// o cano de quem hospeda não abre). Com o ator fora, `false`: o caminho
    /// de hoje.
    pub async fn assiste_pela_nuvem(&self, sessao: SessionId, dono: PersonId) -> bool {
        let (resposta, recebe) = oneshot::channel();
        if self
            .comandos
            .send(Comando::AssistePelaNuvem {
                sessao,
                dono,
                resposta,
            })
            .is_err()
        {
            return false;
        }
        recebe.await.unwrap_or(false)
    }
}

/// O laço do ator.
async fn rodar(
    config: ConfigDaNuvem,
    mut eventos: broadcast::Receiver<Event>,
    mut entrada: mpsc::UnboundedReceiver<Comando>,
    telas: ponte::TelasDaPonte,
) {
    let Ok(chaveiro) = Chaveiro::novo(Instant::now()) else {
        tracing::error!(
            "nuvem: o sistema não deu acaso para a chave do grupo; a nuvem fica desligada"
        );
        return;
    };
    let mut ator = Ator {
        conducao: Conducao::nova(chaveiro).com_teste_a_cada(config.intervalo_do_teste),
        saidas: HashMap::new(),
        cliente: None,
        respostas: mpsc::unbounded_channel(),
        salas: None,
        ponte: None,
        chaves_da_ponte: None,
        ouvintes: tokio::sync::watch::Sender::new(ponte::Ouvintes::new()),
        telas,
    };
    let mut tique = tokio::time::interval(INTERVALO_DO_TIQUE);
    tique.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut conta = tokio::time::interval(config.intervalo_da_conta);
    conta.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut ultima_conta = Instant::now();
    let mut barramento_aberto = true;
    loop {
        tokio::select! {
            comando = entrada.recv() => {
                let Some(comando) = comando else { break };
                ator.comando(comando);
            }
            Some(evento) = ator.respostas.1.recv() => ator.tratar(evento),
            _ = tique.tick() => ator.tratar(Evento::Tique),
            _ = conta.tick() => {
                let agora = Instant::now();
                let (estimado, relatado) =
                    ator.conducao.tomar_uso(agora.saturating_duration_since(ultima_conta));
                ultima_conta = agora;
                let arquivo = config.arquivo.clone();
                let base = config.base.clone();
                let contado = tokio::task::spawn_blocking(move || {
                    contar(&arquivo, &base, estimado, relatado, seele_nuvem::uso::agora_em_segundos())
                })
                .await
                .unwrap_or((Some(MotivoDaNuvem::Desligada), None));
                let (motivo, cliente) = contado;
                ator.cliente = cliente.map(Arc::new);
                ator.tratar(Evento::Valer { motivo });
            }
            evento = eventos.recv(), if barramento_aberto => match evento {
                Ok(Event::ScreenShareStarted { person, screen, .. }) => {
                    ator.tratar(Evento::TelaComecou { screen, dono: person });
                }
                Ok(Event::ScreenShareStopped { screen, .. }) => {
                    ator.tratar(Evento::TelaAcabou { screen });
                }
                // O pedido de chave vai a quem transmite pelo controle, e
                // também à ponte, que pede por PLI pela nuvem (N9).
                Ok(Event::KeyFrameRequested { sharer, .. }) => {
                    if let Some(pedidos) = ator.chaves_da_ponte.as_ref() {
                        let _ = pedidos.try_send(sharer);
                    }
                }
                Ok(_) => {}
                Err(broadcast::error::RecvError::Lagged(quantos)) => {
                    tracing::warn!(quantos, "nuvem: o barramento passou à frente do ator");
                }
                Err(broadcast::error::RecvError::Closed) => barramento_aberto = false,
            },
        }
    }
}

struct Ator {
    conducao: Conducao,
    saidas: HashMap<SessionId, mpsc::Sender<ServerMessage>>,
    cliente: Option<Arc<ClienteDoSfu>>,
    respostas: (
        mpsc::UnboundedSender<Evento>,
        mpsc::UnboundedReceiver<Evento>,
    ),
    salas: Option<Arc<crate::voice_room::VoiceRooms>>,
    /// A fila da ponte, quando ela está de pé.
    ponte: Option<mpsc::Sender<ServerMessage>>,
    /// Os pedidos de chave à ponte, quando ela está de pé.
    chaves_da_ponte: Option<mpsc::Sender<PersonId>>,
    ouvintes: tokio::sync::watch::Sender<ponte::Ouvintes>,
    telas: ponte::TelasDaPonte,
}

impl Ator {
    fn comando(&mut self, comando: Comando) {
        match comando {
            Comando::Evento(evento) => {
                if let Evento::Saiu { sessao } = &evento {
                    self.saidas.remove(sessao);
                }
                self.tratar(evento);
            }
            Comando::Registrar { sessao, saida } => {
                self.saidas.insert(sessao, saida);
            }
            Comando::AssistePelaNuvem {
                sessao,
                dono,
                resposta,
            } => {
                let _ = resposta.send(self.conducao.assiste_pela_nuvem(sessao, dono));
            }
            Comando::NaNuvem { sessao, resposta } => {
                let _ = resposta.send(self.conducao.na_nuvem(sessao));
            }
            Comando::Salas(salas) => {
                self.salas = Some(salas);
                self.ajustar_a_ponte();
            }
        }
    }

    fn tratar(&mut self, evento: Evento) {
        // A ponte que caiu avisa e acaba: o ator a esquece, e ela sobe de
        // novo abaixo se ainda for preciso.
        if matches!(evento, Evento::Ponte { sim: false }) {
            self.saidas.remove(&conducao::PONTE);
            self.ponte = None;
            self.chaves_da_ponte = None;
        }
        let efeitos = self.conducao.tratar(evento, Instant::now());
        self.executar(efeitos);
        self.ajustar_a_ponte();
    }

    /// Sobe a ponte quando um membro antigo precisa dela e a derruba quando
    /// ninguém precisa; diz a ela quem ouve quem. Com a nuvem desligada, as
    /// entradas das transmissões fecham (quem transmitia volta ao caminho de
    /// hoje e abre outra).
    fn ajustar_a_ponte(&mut self) {
        if !self.conducao.ligada() {
            if let Ok(mut telas) = self.telas.lock() {
                telas.clear();
            }
        }
        let precisa = self.conducao.precisa_da_ponte();
        if precisa && self.ponte.is_none() {
            let Some(salas) = self.salas.as_ref() else {
                return;
            };
            let (saida, chaves) = ponte::subir(ponte::Partes {
                eventos: self.respostas.0.clone(),
                salas: Arc::clone(salas),
                ouvintes: self.ouvintes.subscribe(),
                telas: Arc::clone(&self.telas),
            });
            self.chaves_da_ponte = Some(chaves);
            self.saidas.insert(conducao::PONTE, saida.clone());
            self.ponte = Some(saida);
            let efeitos = self
                .conducao
                .tratar(Evento::Ponte { sim: true }, Instant::now());
            self.executar(efeitos);
        } else if !precisa && self.ponte.is_some() {
            let efeitos = self
                .conducao
                .tratar(Evento::Ponte { sim: false }, Instant::now());
            self.executar(efeitos);
            self.saidas.remove(&conducao::PONTE);
            self.ponte = None;
            self.chaves_da_ponte = None;
        }
        let ouvintes = self.conducao.ouvintes_da_ponte();
        self.ouvintes.send_if_modified(|atuais| {
            if *atuais == ouvintes {
                false
            } else {
                *atuais = ouvintes;
                true
            }
        });
    }

    fn executar(&mut self, efeitos: Vec<Efeito>) {
        for efeito in efeitos {
            match efeito {
                Efeito::Mandar { sessao, mensagem } => {
                    let Some(saida) = self.saidas.get(&sessao) else {
                        continue;
                    };
                    if saida.try_send(mensagem).is_err() {
                        tracing::warn!(
                            %sessao,
                            "nuvem: a fila de avisos desta sessão está cheia; a mensagem se perdeu"
                        );
                    }
                }
                Efeito::Chamar { pedido, chamada } => {
                    let respostas = self.respostas.0.clone();
                    let cliente = self.cliente.clone();
                    tokio::spawn(async move {
                        let resultado = match cliente {
                            Some(cliente) => chamar(&cliente, chamada).await,
                            None => Err(ErroDoSfu::SemConexao(
                                "a nuvem não tem credencial".to_owned(),
                            )),
                        };
                        let _ = respostas.send(Evento::Respondeu { pedido, resultado });
                    });
                }
            }
        }
    }
}

/// Uma chamada à API.
async fn chamar(cliente: &ClienteDoSfu, chamada: Chamada) -> Result<Resposta, ErroDoSfu> {
    match chamada {
        Chamada::Abrir { oferta } => cliente
            .abrir_sessao(&oferta)
            .await
            .map(|(sfu, sdp)| Resposta::Aberta { sfu, sdp }),
        Chamada::Publicar {
            sfu,
            oferta,
            faixas,
        } => cliente
            .publicar(&sfu, &oferta, &faixas)
            .await
            .map(|sdp| Resposta::Publicada { sdp }),
        Chamada::Assinar { sfu, de } => cliente.assinar(&sfu, &de).await.map(Resposta::Assinada),
        Chamada::Renegociar { sfu, resposta } => cliente
            .renegociar(&sfu, &resposta)
            .await
            .map(|()| Resposta::Feito),
        Chamada::Fechar { sfu, mids } => {
            cliente.fechar(&sfu, &mids).await.map(|()| Resposta::Feito)
        }
        Chamada::Sondar { de } => {
            let (sonda, _) = cliente.abrir_sessao("").await?;
            sondada(cliente.assinar(&sonda, &[de]).await.map(|_| ()))
        }
        Chamada::Testar => cliente.testar().await.map(|()| Resposta::Feito),
    }
}

/// O que a assinatura na sessão da sonda diz da faixa: passou, está pronta; a
/// Cloudflare recusou a faixa (`not_found_track_error`, `empty_track_error`),
/// ainda não; o resto é a API falhando.
fn sondada(assinatura: Result<(), ErroDoSfu>) -> Result<Resposta, ErroDoSfu> {
    match assinatura {
        Ok(()) => Ok(Resposta::Sondada { pronta: true }),
        Err(ErroDoSfu::FaixaAindaNaoExiste | ErroDoSfu::FaixaSemPacotes) => {
            Ok(Resposta::Sondada { pronta: false })
        }
        Err(erro) => Err(erro),
    }
}

/// Soma o uso de um intervalo no arquivo da nuvem e diz se ela vale: o motivo
/// de não valer (`None` é «vale») e o cliente da API, quando há credencial.
///
/// Relê o arquivo antes de gravar, e só grava quando há o que somar: o app
/// grava o uso do relay no mesmo arquivo, e a janela entre ler e gravar fica
/// tão curta quanto dá.
fn contar(
    arquivo: &Path,
    base: &Url,
    estimado: u64,
    relatado: u64,
    agora: i64,
) -> (Option<MotivoDaNuvem>, Option<ClienteDoSfu>) {
    let mut lido = match credencial::ler(arquivo) {
        Ok(lido) => lido,
        Err(erro) => {
            tracing::warn!(%erro, "nuvem: o arquivo da nuvem não foi lido; a nuvem desliga");
            return (Some(MotivoDaNuvem::Desligada), None);
        }
    };
    if estimado > 0 || relatado > 0 {
        lido.somar_sfu_em(estimado, relatado, agora);
        if let Err(erro) = lido.gravar(arquivo) {
            tracing::warn!(%erro, "nuvem: o uso do mês não foi gravado");
        }
    }
    let motivo = lido.motivo_sem_nuvem_em(agora).map(|motivo| match motivo {
        SemNuvem::NaCota { .. } => MotivoDaNuvem::Cota,
        SemNuvem::SemCredencial | SemNuvem::SemAceite => MotivoDaNuvem::Desligada,
    });
    let cliente = lido.sfu.as_ref().map(|c| c.cliente(base.clone()));
    (motivo, cliente)
}

#[cfg(test)]
mod testes {
    use super::*;
    use seele_nuvem::credencial::{ArquivoDaNuvem, CredencialDoSfu, VERSAO_DO_ACEITE_DA_NUVEM};
    use seele_nuvem::uso::{mes_de, UsoDoMes, BYTES_POR_GB};

    const APP: &str = "2a95132c15732412d22c1476fa83f27a";
    const SEGREDO: &str = "66bcf64aa8907b9f9d90ac17746a77ce394c393b92b3916633dc02846e608ad4";
    /// 15/12/2026, meio-dia, UTC.
    const AGORA: i64 = 1_797_336_000;

    fn base() -> Url {
        Url::parse("http://127.0.0.1:9/v1").unwrap()
    }

    fn gravar(pasta: &Path, arquivo: &ArquivoDaNuvem) -> PathBuf {
        let caminho = pasta.join("nuvem.json");
        arquivo.gravar(&caminho).unwrap();
        caminho
    }

    fn com_credencial() -> ArquivoDaNuvem {
        ArquivoDaNuvem {
            sfu: Some(CredencialDoSfu::nova(APP, SEGREDO).unwrap()),
            aceite_nuvem: Some(VERSAO_DO_ACEITE_DA_NUVEM),
            teto_gb: Some(10),
            ..ArquivoDaNuvem::default()
        }
    }

    #[test]
    fn com_credencial_aceite_e_folga_a_nuvem_vale_e_o_maior_uso_e_somado() {
        let pasta = tempfile::tempdir().unwrap();
        let caminho = gravar(pasta.path(), &com_credencial());
        let (motivo, cliente) = contar(&caminho, &base(), 1_000, 3_000, AGORA);
        assert_eq!(motivo, None);
        assert!(cliente.is_some());
        let lido = credencial::ler(&caminho).unwrap();
        assert_eq!(lido.uso_sfu.unwrap().bytes, 3_000);
    }

    #[test]
    fn a_90_por_cento_do_teto_a_nuvem_desliga_pela_cota() {
        let pasta = tempfile::tempdir().unwrap();
        let mut arquivo = com_credencial();
        // O relay já gastou 8 GB; a nuvem soma 1 GB e chega a 9 de 10.
        arquivo.uso = Some(UsoDoMes {
            mes: mes_de(AGORA),
            bytes: 8 * BYTES_POR_GB,
        });
        let caminho = gravar(pasta.path(), &arquivo);
        assert_eq!(contar(&caminho, &base(), 0, 0, AGORA).0, None);
        let (motivo, _) = contar(&caminho, &base(), BYTES_POR_GB, 0, AGORA);
        assert_eq!(motivo, Some(MotivoDaNuvem::Cota));
    }

    #[test]
    fn sem_aceite_sem_credencial_ou_sem_arquivo_a_nuvem_fica_desligada() {
        let pasta = tempfile::tempdir().unwrap();
        let mut sem_aceite = com_credencial();
        sem_aceite.aceite_nuvem = None;
        let caminho = gravar(pasta.path(), &sem_aceite);
        assert_eq!(
            contar(&caminho, &base(), 0, 0, AGORA).0,
            Some(MotivoDaNuvem::Desligada)
        );
        let caminho = gravar(pasta.path(), &ArquivoDaNuvem::default());
        let (motivo, cliente) = contar(&caminho, &base(), 0, 0, AGORA);
        assert_eq!(motivo, Some(MotivoDaNuvem::Desligada));
        assert!(cliente.is_none());
        let (motivo, _) = contar(&pasta.path().join("nao-existe"), &base(), 0, 0, AGORA);
        assert_eq!(motivo, Some(MotivoDaNuvem::Desligada));
    }

    #[test]
    fn o_uso_preserva_o_resto_do_arquivo_do_app() {
        let pasta = tempfile::tempdir().unwrap();
        let mut arquivo = com_credencial();
        arquivo
            .resto
            .insert("chave_do_relay".into(), serde_json::json!("guardada"));
        let caminho = gravar(pasta.path(), &arquivo);
        let _ = contar(&caminho, &base(), 10, 0, AGORA);
        let lido = credencial::ler(&caminho).unwrap();
        assert_eq!(lido.resto["chave_do_relay"], "guardada");
    }

    #[test]
    fn a_sonda_separa_a_faixa_sem_pacotes_da_api_fora() {
        assert_eq!(sondada(Ok(())), Ok(Resposta::Sondada { pronta: true }));
        assert_eq!(
            sondada(Err(ErroDoSfu::FaixaSemPacotes)),
            Ok(Resposta::Sondada { pronta: false })
        );
        assert_eq!(
            sondada(Err(ErroDoSfu::FaixaAindaNaoExiste)),
            Ok(Resposta::Sondada { pronta: false })
        );
        assert_eq!(
            sondada(Err(ErroDoSfu::ForaDoAr(503))),
            Err(ErroDoSfu::ForaDoAr(503))
        );
    }
}
