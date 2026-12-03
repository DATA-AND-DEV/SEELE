//! **A ponte dos membros antigos** (ADR 0075, plano N5): quem hospeda é um
//! membro da nuvem a mais, a sessão [`PONTE`], que assina o que os membros
//! antigos (o 14, a página sem transformação) precisam, decifra com a chave
//! do grupo e entrega pelo caminho de hoje.
//!
//! - **A voz** de quem fala pela nuvem vai à sala de voz como datagrama de
//!   hoje ([`VoiceRoomCommand::VozDaPonte`]), com o `ssrc` de quem fala, só
//!   aos antigos daquela sala: quem está na nuvem já a ouve de lá.
//! - **A tela** vai à entrada que a sessão de quem transmite abriu com o
//!   `TelaPorMidia` dele (`crate::midia::EntradaPorMidia::da_nuvem`), e dali
//!   à sala como qualquer transmissão: quem assiste pelo caminho de hoje
//!   recebe pelo canal `u` ou pela mídia RTP, e o quadro-chave que falta é
//!   pedido a quem transmite pelo controle **e por PLI pela nuvem**: todo
//!   `KeyFrameRequested` a quem transmite uma tela que a ponte assina vem do
//!   ator para cá (a fila de [`subir`]) e vira
//!   [`seele_enlace::nuvem::RemetenteDaNuvem::pedir_chave`], que insiste no
//!   PLI até a chave chegar. Um Chromium só gera chave por PLI (o
//!   `RTCRtpScriptTransformer` dele não tem `generateKeyFrame`): sem isso, a
//!   tela de uma página nunca chegava a quem assiste pela ponte (N9).
//!
//! A voz dos antigos chega a quem está na nuvem pelo caminho de hoje, que o
//! app 15 continua ouvindo; a ponte não publica nada.
//!
//! A ponte é um cliente do ator como qualquer sessão: recebe as mensagens da
//! nuvem por uma fila de avisos e responde com eventos. A condução a trata
//! como membro (sem pessoa); quem a sobe e derruba é o ator, pela
//! [`super::conducao::Conducao::precisa_da_ponte`].

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex};

use seele_enlace::nuvem::{ConexaoDaNuvem, EventoDaNuvem};
use seele_proto::cifra_de_midia::{ChaveDaEpoca, Decifrador};
use seele_proto::control::ServerMessage;
use seele_proto::ids::{PersonId, VoiceRoomId};
use seele_proto::nuvem::{e_voz_calada, FaixaAssinada, TipoDeFaixa};
use tokio::sync::{mpsc, watch};

use super::conducao::{Evento, PONTE};
use crate::midia::QuadroQueSobe;
use crate::transporte::Trilha;
use crate::voice_room::{VoiceRoomCommand, VoiceRooms};

/// Quantas mensagens do ator esperam a ponte.
const FILA_DA_PONTE: usize = 256;

/// Quantos pedidos de chave esperam a ponte. Um a mais que isso é largado: a
/// insistência do PLI já está correndo, e quem pediu pede de novo.
const FILA_DE_PEDIDOS_DE_CHAVE: usize = 32;

/// Para cada pessoa numa sala de voz, a sala e os membros antigos que a
/// ouvem ([`super::conducao::Conducao::ouvintes_da_ponte`]).
pub(super) type Ouvintes = BTreeMap<PersonId, (VoiceRoomId, Vec<PersonId>)>;

/// A entrada da transmissão de cada pessoa que transmite pela nuvem, aberta
/// pela sessão dela a cada `TelaPorMidia` ([`super::Nuvem::tela_da_ponte`]).
pub(super) type TelasDaPonte = Arc<Mutex<HashMap<PersonId, mpsc::Sender<QuadroQueSobe>>>>;

/// O que a ponte precisa do servidor.
pub(super) struct Partes {
    /// Por onde a ponte fala com o ator (as mesmas respostas das chamadas).
    pub eventos: mpsc::UnboundedSender<Evento>,
    /// As salas de voz.
    pub salas: Arc<VoiceRooms>,
    /// Quem ouve quem.
    pub ouvintes: watch::Receiver<Ouvintes>,
    /// As entradas das transmissões.
    pub telas: TelasDaPonte,
}

/// Sobe a ponte: devolve a fila por onde o ator lhe escreve, e a dos pedidos
/// de chave (quem transmite e teve um quadro-chave pedido, o
/// `KeyFrameRequested` do barramento: a ponte pede por PLI nas faixas de
/// vídeo dele que assina). A ponte acaba quando a fila fecha (o ator a
/// largou), ou quando a conexão dela com a nuvem cai (e então diz
/// [`Evento::Ponte`] `{ sim: false }`).
pub(super) fn subir(partes: Partes) -> (mpsc::Sender<ServerMessage>, mpsc::Sender<PersonId>) {
    let (saida, entrada) = mpsc::channel(FILA_DA_PONTE);
    let (chaves, pedidos_de_chave) = mpsc::channel(FILA_DE_PEDIDOS_DE_CHAVE);
    tokio::spawn(rodar(entrada, pedidos_de_chave, partes));
    (saida, chaves)
}

/// O estado da ponte entre uma mensagem e outra.
struct Ponte {
    partes: Partes,
    decifrador: Decifrador,
    assinadas: HashMap<String, FaixaAssinada>,
    /// As faixas de vídeo em que um quadro se perdeu (não decifrou): o
    /// próximo vai como não contíguo, e a entrada espera a chave.
    perdidas: HashSet<String>,
    canais: HashMap<VoiceRoomId, mpsc::Sender<VoiceRoomCommand>>,
}

async fn rodar(
    mut entrada: mpsc::Receiver<ServerMessage>,
    mut pedidos_de_chave: mpsc::Receiver<PersonId>,
    partes: Partes,
) {
    let mut ponte = Ponte {
        partes,
        decifrador: Decifrador::default(),
        assinadas: HashMap::new(),
        perdidas: HashSet::new(),
        canais: HashMap::new(),
    };
    let mut conexao: Option<ConexaoDaNuvem> = None;
    loop {
        tokio::select! {
            mensagem = entrada.recv() => {
                let Some(mensagem) = mensagem else { break };
                ponte.mensagem(mensagem, &mut conexao).await;
            }
            Some(dono) = pedidos_de_chave.recv() => ponte.pedir_chave(dono, conexao.as_ref()),
            evento = async {
                match conexao.as_mut() {
                    Some(conexao) => conexao.receber().await,
                    None => std::future::pending().await,
                }
            } => match evento {
                Some(EventoDaNuvem::Quadro { mid, tempo, sequencia, contiguo, bytes, .. }) => {
                    ponte.quadro(&mid, tempo, sequencia, contiguo, &bytes).await;
                }
                Some(EventoDaNuvem::Ligou | EventoDaNuvem::PediramChave { .. }) => {}
                Some(EventoDaNuvem::Caiu) | None => {
                    tracing::warn!("nuvem: a conexão da ponte caiu; ela sobe de novo se ainda for preciso");
                    let _ = ponte.partes.eventos.send(Evento::Ponte { sim: false });
                    break;
                }
            },
        }
    }
    if let Some(conexao) = conexao {
        conexao.remetente().fechar();
    }
}

impl Ponte {
    async fn mensagem(&mut self, mensagem: ServerMessage, conexao: &mut Option<ConexaoDaNuvem>) {
        match mensagem {
            ServerMessage::ChaveDoGrupo { epoca, chave } => {
                self.decifrador
                    .trocar_chave(&ChaveDaEpoca::do_fio(epoca, chave));
            }
            ServerMessage::NuvemLigada => {
                if let Some(velha) = conexao.take() {
                    velha.remetente().fechar();
                }
                self.assinadas.clear();
                let nova = match ConexaoDaNuvem::abrir().await {
                    Ok(nova) => nova,
                    Err(erro) => {
                        tracing::warn!(%erro, "nuvem: a ponte não abriu a conexão dela");
                        return;
                    }
                };
                match nova.remetente().abrir().await {
                    Ok(oferta) => {
                        let _ = self.partes.eventos.send(Evento::Abrir {
                            sessao: PONTE,
                            oferta,
                        });
                        *conexao = Some(nova);
                    }
                    Err(erro) => {
                        tracing::warn!(%erro, "nuvem: a ponte não fez a oferta de abertura")
                    }
                }
            }
            ServerMessage::NuvemAberta { resposta } => {
                if let Some(conexao) = conexao.as_ref() {
                    if let Err(erro) = conexao.remetente().aceitar_resposta(&resposta).await {
                        tracing::warn!(%erro, "nuvem: a ponte recusou a resposta da abertura");
                    }
                }
            }
            ServerMessage::NuvemAssinar { oferta, faixas } => {
                let Some(conexao) = conexao.as_ref() else {
                    return;
                };
                match conexao.remetente().responder(&oferta).await {
                    Ok(resposta) => {
                        for faixa in faixas {
                            self.assinadas.insert(faixa.mid.clone(), faixa);
                        }
                        let _ = self.partes.eventos.send(Evento::Resposta {
                            sessao: PONTE,
                            resposta,
                        });
                    }
                    Err(erro) => tracing::warn!(%erro, "nuvem: a ponte não respondeu a assinatura"),
                }
            }
            ServerMessage::NuvemFechou { mids } => {
                for mid in &mids {
                    self.assinadas.remove(mid);
                    self.perdidas.remove(mid);
                }
            }
            ServerMessage::NuvemDesligada { .. } => {
                if let Some(conexao) = conexao.take() {
                    conexao.remetente().fechar();
                }
                self.assinadas.clear();
                self.perdidas.clear();
            }
            _ => {}
        }
    }

    /// O PLI pela nuvem em cada faixa de vídeo de `dono` que a ponte assina.
    fn pedir_chave(&self, dono: PersonId, conexao: Option<&ConexaoDaNuvem>) {
        let Some(conexao) = conexao else {
            return;
        };
        let remetente = conexao.remetente();
        for (mid, faixa) in &self.assinadas {
            if faixa.pessoa == dono && matches!(faixa.tipo, TipoDeFaixa::Tela | TipoDeFaixa::Camera)
            {
                remetente.pedir_chave(mid);
            }
        }
    }

    async fn quadro(
        &mut self,
        mid: &str,
        tempo: u64,
        sequencia: u64,
        contiguo: bool,
        cifrado: &[u8],
    ) {
        let Some(faixa) = self.assinadas.get(mid) else {
            return;
        };
        let (pessoa, tipo) = (faixa.pessoa, faixa.tipo);
        let claro = match self
            .decifrador
            .decifrar(tipo.carga(), faixa.remetente, cifrado)
        {
            Ok(claro) => claro,
            Err(erro) => {
                tracing::debug!(%erro, %pessoa, "nuvem: um quadro que a ponte não decifrou");
                self.perdidas.insert(mid.to_owned());
                return;
            }
        };
        match tipo {
            TipoDeFaixa::Voz => {
                if e_voz_calada(&claro) {
                    return;
                }
                let Some((sala, para)) = self.partes.ouvintes.borrow().get(&pessoa).cloned() else {
                    return;
                };
                let canal = match self.canais.get(&sala) {
                    Some(canal) => canal.clone(),
                    None => {
                        let canal = self.partes.salas.of(sala).await;
                        self.canais.insert(sala, canal.clone());
                        canal
                    }
                };
                // O relógio da voz é de 48 kHz e a sequência, estendida; o fio
                // de hoje leva os 32 e os 16 bits de baixo, que voltam a zero
                // como os de qualquer cliente.
                #[allow(clippy::cast_possible_truncation)]
                let comando = VoiceRoomCommand::VozDaPonte {
                    from: pessoa,
                    para,
                    seq: sequencia as u16,
                    timestamp: tempo as u32,
                    carga: claro,
                };
                if let Err(mpsc::error::TrySendError::Closed(_)) = canal.try_send(comando) {
                    self.canais.remove(&sala);
                }
            }
            TipoDeFaixa::Tela | TipoDeFaixa::Camera | TipoDeFaixa::SomDaTela => {
                let trilha = if tipo == TipoDeFaixa::SomDaTela {
                    Trilha::Som
                } else {
                    Trilha::Video
                };
                let contiguo = contiguo && !self.perdidas.remove(mid);
                let Ok(mut telas) = self.partes.telas.lock() else {
                    return;
                };
                let Some(entrada) = telas.get(&pessoa) else {
                    return;
                };
                if let Err(mpsc::error::TrySendError::Closed(_)) =
                    entrada.try_send(QuadroQueSobe::novo(trilha, contiguo, claro.into()))
                {
                    telas.remove(&pessoa);
                }
            }
        }
    }
}
