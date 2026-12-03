//! **A voz e a tela pela nuvem de quem hospeda, de ponta a ponta** (ADR 0075,
//! plano N5): o servidor de verdade, o SFU de teste fiel à Cloudflare, e
//! membros 15 de teste com a conexão da nuvem do produto
//! (`seele_enlace::nuvem`) e a cifra do grupo.
//!
//! Cada membro de teste faz o que o app e a página fazem: diz `NuvemPossivel`,
//! abre a segunda conexão quando a nuvem liga, publica a voz e a tela, responde
//! cada `NuvemAssinar`, e decifra o que chega com a chave da época.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "num teste, o pânico é o relatório"
)]

use std::collections::{HashMap, VecDeque};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Result;
use ed25519_dalek::{Signer, SigningKey};
use seele_enlace::nuvem::{ConexaoDaNuvem, EventoDaNuvem, RemetenteDaNuvem};
use seele_enlace::teste::sfu::{Configuracao, SfuDeTeste};
use seele_enlace::Trilha;
use seele_nuvem::credencial::{ArquivoDaNuvem, CredencialDoSfu, VERSAO_DO_ACEITE_DA_NUVEM};
use seele_proto::cifra_de_midia::{ChaveDaEpoca, Cifrador, Decifrador};
use seele_proto::control::{ClientMessage, ServerMessage};
use seele_proto::ids::{PersonId, ScreenId, Ssrc, VoiceRoomId};
use seele_proto::nuvem::{FaixaAssinada, FaixaPublicada, MotivoDaNuvem, TipoDeFaixa};
use seele_proto::screen::{ScreenCodec, ScreenHeader, ScreenSource, SCREEN_HEADER_LEN};
use seele_proto::version::Faixa;
use seele_server::nuvem::ConfigDaNuvem;
use seele_server::persistence::Location;
use seele_server::{frame, Daemon, ServerConfig};
use tokio::sync::mpsc;

mod comum;

const PRAZO: Duration = Duration::from_secs(20);
const VERSAO: u8 = 15;

// --------------------------------------------------------------------------
// o servidor
// --------------------------------------------------------------------------

struct Casa {
    endereco: SocketAddr,
    _daemon: Arc<Daemon>,
    arquivo: std::path::PathBuf,
    _pasta: tempfile::TempDir,
}

/// O arquivo da nuvem com a credencial do SFU de teste e o aceite.
fn arquivo_do(sfu: &SfuDeTeste) -> ArquivoDaNuvem {
    ArquivoDaNuvem {
        sfu: Some(CredencialDoSfu::nova(sfu.app_id(), sfu.segredo()).unwrap()),
        aceite_nuvem: Some(VERSAO_DO_ACEITE_DA_NUVEM),
        ..ArquivoDaNuvem::default()
    }
}

/// O servidor com a nuvem apontada para o SFU de teste, com os intervalos
/// curtos. A pessoa da semente 1 é a dona (pode expulsar).
async fn casa(sfu: &SfuDeTeste, arquivo: ArquivoDaNuvem) -> Result<Casa> {
    let pasta = tempfile::tempdir()?;
    let caminho = pasta.path().join("nuvem.json");
    arquivo.gravar(&caminho)?;
    let mut nuvem = ConfigDaNuvem::nova(caminho.clone(), seele_nuvem::api::Url::parse(&sfu.url())?);
    nuvem.intervalo_da_conta = Duration::from_millis(300);
    nuvem.intervalo_do_teste = Duration::from_millis(500);
    let dona = SigningKey::from_bytes(&[1; 32]).verifying_key().to_bytes();
    let config = ServerConfig {
        name: "Casa".into(),
        listen: SocketAddr::from(([127, 0, 0, 1], 0)),
        database: Location::Memory,
        proprietario: Some(seele_proto::transport::key_fingerprint(&dona)),
        nuvem: Some(nuvem),
        ..ServerConfig::default()
    };
    let daemon = Arc::new(Daemon::bind(config).await?);
    let endereco = daemon.local_addr()?;
    let atendendo = Arc::clone(&daemon);
    tokio::spawn(async move {
        let _ = atendendo.run().await;
    });
    Ok(Casa {
        endereco,
        _daemon: daemon,
        arquivo: caminho,
        _pasta: pasta,
    })
}

// --------------------------------------------------------------------------
// o membro de teste
// --------------------------------------------------------------------------

/// O que o membro de teste viu.
#[derive(Default)]
struct Estado {
    chaves: Vec<ChaveDaEpoca>,
    ligada: bool,
    aberta: bool,
    ligou: bool,
    desligada: Option<MotivoDaNuvem>,
    /// Os remetentes que o servidor deu às faixas publicadas, por `mid`.
    publicadas: HashMap<String, u32>,
    assinadas: HashMap<String, FaixaAssinada>,
    fechadas: Vec<String>,
    /// O que chegou pela nuvem e decifrou: de quem, o quê, e os bytes.
    recebidos: Vec<(PersonId, TipoDeFaixa, Vec<u8>)>,
    indecifraveis: u64,
    aberturas: Vec<[u8; SCREEN_HEADER_LEN]>,
    telas: HashMap<PersonId, ScreenId>,
    pedidos_de_chave: u64,
    /// Os PLI que chegaram pela nuvem, de quem assina a nossa tela.
    pli_pela_nuvem: u64,
    /// Um `NuvemAssinar` que chegou com a vez na mão ou com uma oferta nossa
    /// esperando: a colisão, que a vez (N11) tirou do protocolo.
    colisoes: u64,
    /// Um `NuvemAssinar` que a conexão da nuvem recusou.
    recusadas: u64,
    /// Quantos `NuvemPublicada` chegaram.
    publicacoes: u64,
    /// Quanto o membro demora entre receber a vez e mandar a oferta (a
    /// página junta os candidatos; o app, nada).
    demora_da_oferta: Duration,
    /// A ordem do que chegou da negociação: `vez`, `assinar`, `publicada`.
    ordem: Vec<&'static str>,
    /// A abertura que sai no `NuvemLigada`, antes do `NuvemAbrir`: quem
    /// transmite logo que a nuvem liga (achado B).
    abertura_ao_ligar: Option<[u8; SCREEN_HEADER_LEN]>,
    /// Quando chegou o último quadro decifrado pela nuvem.
    ultimo_da_nuvem: Option<std::time::Instant>,
}

impl Estado {
    fn epoca(&self) -> Option<u32> {
        self.chaves.iter().map(|c| c.epoca).max()
    }

    fn chave(&self) -> Option<ChaveDaEpoca> {
        self.chaves.iter().max_by_key(|c| c.epoca).cloned()
    }

    fn de(&self, pessoa: PersonId, tipo: TipoDeFaixa) -> usize {
        self.recebidos
            .iter()
            .filter(|(p, t, _)| *p == pessoa && *t == tipo)
            .count()
    }
}

enum Pedido {
    Mensagem(ClientMessage),
    Publicar(Vec<(Trilha, TipoDeFaixa)>),
}

struct Membro {
    pessoa: PersonId,
    ssrc: Ssrc,
    sala: VoiceRoomId,
    conexao: seele_enlace::Conexao,
    _ponta: seele_enlace::Ponta,
    pedidos: mpsc::UnboundedSender<Pedido>,
    estado: Arc<Mutex<Estado>>,
    remetente: RemetenteDaNuvem,
}

impl Membro {
    /// Entra falando 15, diz `NuvemPossivel` (se `pode`) e espera a sessão.
    async fn entrar(casa: &Casa, semente: u8, pode: bool) -> Result<Self> {
        Self::entrar_falando(casa, semente, pode, VERSAO).await
    }

    /// Entra falando `versao` (14: um membro antigo, que nunca ouve falar da
    /// nuvem).
    async fn entrar_falando(casa: &Casa, semente: u8, pode: bool, versao: u8) -> Result<Self> {
        let comum::Ligado {
            ponta,
            conexao,
            mut envio,
            mut recebe,
        } = comum::ligar(casa.endereco).await?;
        let chave = SigningKey::from_bytes(&[semente; 32]);
        frame::write_em(
            &mut envio,
            versao,
            &ClientMessage::Hello {
                faixa: Faixa {
                    minima: seele_proto::version::VERSAO_MINIMA,
                    maxima: versao,
                },
                client: "par-da-nuvem".into(),
                nickname: format!("pessoa{semente:03}"),
                public_key: chave.verifying_key().to_bytes().to_vec(),
                join_secret: None,
                material_e2ee: None,
                apis_de_mod: seele_proto::mods::APIS_ACEITAS.to_vec(),
            },
        )
        .await?;
        let ServerMessage::Challenge { nonce } = frame::read::<ServerMessage>(&mut recebe).await?
        else {
            anyhow::bail!("sem Challenge");
        };
        frame::write_em(
            &mut envio,
            versao,
            &ClientMessage::Response {
                proof: chave
                    .sign(&comum::prova_amarrada(&conexao, &nonce))
                    .to_bytes()
                    .to_vec(),
            },
        )
        .await?;
        let (pessoa, ssrc, sala) = loop {
            let mensagem =
                tokio::time::timeout(PRAZO, frame::read::<ServerMessage>(&mut recebe)).await??;
            if let ServerMessage::Session {
                person,
                ssrc,
                voice_rooms,
                ..
            } = mensagem
            {
                break (person, ssrc, voice_rooms.first().expect("uma sala").id);
            }
        };

        let nuvem = ConexaoDaNuvem::abrir().await?;
        let remetente = nuvem.remetente();
        let estado = Arc::new(Mutex::new(Estado::default()));
        let (pedidos, entrada) = mpsc::unbounded_channel();
        // O `ctl` é lido numa tarefa só dele: `frame::read` não é seguro de
        // cancelar num `select!`.
        let (lidas, mensagens) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            while let Ok(mensagem) = frame::read::<ServerMessage>(&mut recebe).await {
                if lidas.send(mensagem).is_err() {
                    break;
                }
            }
        });
        tokio::spawn(conduzir(
            versao,
            nuvem,
            envio,
            mensagens,
            entrada,
            Arc::clone(&estado),
        ));
        let membro = Self {
            pessoa,
            ssrc,
            sala,
            conexao,
            _ponta: ponta,
            pedidos,
            estado,
            remetente,
        };
        if pode {
            membro.mandar(ClientMessage::NuvemPossivel);
        }
        Ok(membro)
    }

    fn mandar(&self, mensagem: ClientMessage) {
        let _ = self.pedidos.send(Pedido::Mensagem(mensagem));
    }

    fn estado(&self) -> std::sync::MutexGuard<'_, Estado> {
        self.estado.lock().unwrap()
    }

    /// Espera até `condicao` valer, com prazo.
    async fn ate(&self, o_que: &str, condicao: impl Fn(&Estado) -> bool) {
        let fim = tokio::time::Instant::now() + PRAZO;
        while !condicao(&self.estado()) {
            if tokio::time::Instant::now() >= fim {
                let e = self.estado();
                eprintln!(
                    "{}: assinadas {:?}, publicadas {:?}, fechadas {:?}, recebidos {}, indecifráveis {}, colisões {}, desligada {:?}",
                    self.pessoa,
                    e.assinadas.values().collect::<Vec<_>>(),
                    e.publicadas,
                    e.fechadas,
                    e.recebidos.len(),
                    e.indecifraveis,
                    e.colisoes,
                    e.desligada
                );
            }
            assert!(
                tokio::time::Instant::now() < fim,
                "{o_que}: não aconteceu em {PRAZO:?} para {}",
                self.pessoa
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// Espera a nuvem ligar: a sessão aberta e a conexão com o SFU de pé.
    async fn na_nuvem(&self) {
        self.ate("a nuvem ligar", |e| {
            e.aberta && e.ligou && e.chave().is_some()
        })
        .await;
    }

    /// Publica e espera o remetente de cada faixa; devolve os `mid`s.
    async fn publicar(&self, faixas: &[(Trilha, TipoDeFaixa)]) -> Vec<String> {
        let antes: Vec<String> = self.estado().publicadas.keys().cloned().collect();
        let _ = self.pedidos.send(Pedido::Publicar(faixas.to_vec()));
        self.ate("a publicação", |e| {
            e.publicadas.len() >= antes.len() + faixas.len()
        })
        .await;
        self.estado()
            .publicadas
            .keys()
            .filter(|mid| !antes.contains(mid))
            .cloned()
            .collect()
    }

    fn entrar_na_sala(&self) {
        self.mandar(ClientMessage::EnterVoiceRoom {
            voice_room: self.sala,
            password: None,
        });
    }

    /// Manda pela nuvem, sem parar, quadros cifrados com a chave mais nova:
    /// a voz a cada 20 ms, o vídeo a cada 33 ms.
    fn transmitir(&self, mid: &str, tipo: TipoDeFaixa) -> tokio::task::JoinHandle<()> {
        let remetente = self.remetente.clone();
        let estado = Arc::clone(&self.estado);
        let mid = mid.to_owned();
        let pessoa = self.pessoa;
        tokio::spawn(async move {
            let mut cifrador: Option<Cifrador> = None;
            let mut epoca = None;
            let video = matches!(tipo, TipoDeFaixa::Tela | TipoDeFaixa::Camera);
            for numero in 0_u64.. {
                let (chave, quem) = {
                    let e = estado.lock().unwrap();
                    (e.chave(), e.publicadas.get(&mid).copied())
                };
                if let (Some(chave), Some(quem)) = (chave, quem) {
                    if epoca != Some(chave.epoca) {
                        epoca = Some(chave.epoca);
                        cifrador = Some(Cifrador::novo(&chave, quem));
                    }
                    let claro = if video {
                        quadro_de_video(pessoa, numero)
                    } else {
                        quadro_de_voz(pessoa, numero)
                    };
                    let cifrado = cifrador
                        .as_mut()
                        .unwrap()
                        .cifrar(tipo.carga(), &claro)
                        .unwrap();
                    let tempo = if video { numero * 3000 } else { numero * 960 };
                    if remetente.mandar(&mid, tempo, cifrado.into()).is_err() && remetente.acabou()
                    {
                        return;
                    }
                }
                tokio::time::sleep(Duration::from_millis(if video { 33 } else { 20 })).await;
            }
        })
    }
}

impl Membro {
    /// Transmite a tela como um **Chromium**: os quadros de verdade do vetor
    /// ([`quadros_do_chromium`]), cifrados como a página cifra, quadros P sem
    /// parar e a chave só quando um PLI chega pela nuvem. O
    /// `RTCRtpScriptTransformer` do Chromium não tem `generateKeyFrame`, e o
    /// `KeyFrameRequested` pelo controle não vira chave nenhuma (N9).
    fn transmitir_como_o_chromium(&self, mid: &str) -> tokio::task::JoinHandle<()> {
        let remetente = self.remetente.clone();
        let estado = Arc::clone(&self.estado);
        let mid = mid.to_owned();
        let quadros = quadros_do_chromium();
        tokio::spawn(async move {
            let mut cifrador: Option<Cifrador> = None;
            let mut epoca = None;
            let mut plis = 0;
            let mut proximo_p = 1;
            for numero in 0_u64.. {
                let (chave, quem, agora) = {
                    let e = estado.lock().unwrap();
                    (e.chave(), e.publicadas.get(&mid).copied(), e.pli_pela_nuvem)
                };
                if let (Some(chave), Some(quem)) = (chave, quem) {
                    if epoca != Some(chave.epoca) {
                        epoca = Some(chave.epoca);
                        cifrador = Some(Cifrador::novo(&chave, quem));
                    }
                    let claro = if agora > plis {
                        plis = agora;
                        &quadros[0]
                    } else {
                        let p = &quadros[proximo_p];
                        proximo_p = 1 + proximo_p % (quadros.len() - 1);
                        p
                    };
                    let cifrado = cifrador
                        .as_mut()
                        .unwrap()
                        .cifrar(TipoDeFaixa::Tela.carga(), claro)
                        .unwrap();
                    if remetente
                        .mandar(&mid, numero * 3000, cifrado.into())
                        .is_err()
                        && remetente.acabou()
                    {
                        return;
                    }
                }
                tokio::time::sleep(Duration::from_millis(33)).await;
            }
        })
    }
}

/// Os quadros H.264 de verdade de um Chromium 151 transmitindo a tela: um
/// quadro-chave e 16 quadros P (ver `seele-enlace/tests/nuvem.rs`, que os
/// descreve; cada quadro com o tamanho na frente, u32 BE).
fn quadros_do_chromium() -> Vec<Vec<u8>> {
    let mut resto: &[u8] =
        include_bytes!("../../seele-enlace/tests/fixtures/tela-do-chromium-151.quadros");
    let mut quadros = Vec::new();
    while let Some((tamanho, depois)) = resto.split_first_chunk::<4>() {
        let (quadro, depois) = depois.split_at(u32::from_be_bytes(*tamanho) as usize);
        quadros.push(quadro.to_vec());
        resto = depois;
    }
    quadros
}

/// A tarefa de um membro: o `ctl`, os pedidos do teste e a conexão da nuvem.
async fn conduzir(
    versao: u8,
    mut nuvem: ConexaoDaNuvem,
    mut envio: seele_enlace::Envio,
    mut mensagens: mpsc::UnboundedReceiver<ServerMessage>,
    mut pedidos: mpsc::UnboundedReceiver<Pedido>,
    estado: Arc<Mutex<Estado>>,
) {
    let remetente = nuvem.remetente();
    let mut decifrador = Decifrador::default();
    // As faixas da oferta de publicação que ainda espera o `NuvemPublicada`.
    let mut sem_resposta: Vec<(Trilha, TipoDeFaixa)> = Vec::new();
    // As publicações que esperam a vez, e se o pedido dela já saiu.
    let mut querem: VecDeque<Vec<(Trilha, TipoDeFaixa)>> = VecDeque::new();
    let mut pedindo = false;
    // A oferta que sai quando a demora depois da vez passar (sem parar a
    // tarefa: os pedidos do teste seguem saindo nesse meio tempo).
    let mut oferecer: Option<(tokio::time::Instant, Vec<(Trilha, TipoDeFaixa)>)> = None;
    let mut nuvem_viva = true;
    loop {
        tokio::select! {
            mensagem = mensagens.recv() => {
                let Some(mensagem) = mensagem else { return };
                match mensagem {
                    ServerMessage::ChaveDoGrupo { epoca, chave } => {
                        let chave = ChaveDaEpoca::do_fio(epoca, chave);
                        decifrador.trocar_chave(&chave);
                        estado.lock().unwrap().chaves.push(chave);
                    }
                    ServerMessage::NuvemLigada => {
                        let abertura = {
                            let mut e = estado.lock().unwrap();
                            e.ligada = true;
                            e.abertura_ao_ligar.take()
                        };
                        if let Some(abertura) = abertura {
                            let _ = frame::write_em(&mut envio, versao, &ClientMessage::TelaPorMidia { abertura }).await;
                        }
                        let oferta = remetente.abrir().await.unwrap();
                        let _ = frame::write_em(&mut envio, versao, &ClientMessage::NuvemAbrir { oferta }).await;
                    }
                    ServerMessage::NuvemAberta { resposta } => {
                        remetente.aceitar_resposta(&resposta).await.unwrap();
                        estado.lock().unwrap().aberta = true;
                    }
                    ServerMessage::NuvemPublicada { resposta, remetentes } => {
                        remetente.aceitar_resposta(&resposta).await.unwrap();
                        sem_resposta.clear();
                        {
                            let mut e = estado.lock().unwrap();
                            e.publicacoes += 1;
                            e.ordem.push("publicada");
                            for r in remetentes {
                                e.publicadas.insert(r.mid, r.remetente);
                            }
                        }
                        if !querem.is_empty() {
                            pedindo = true;
                            let _ = frame::write_em(&mut envio, versao, &ClientMessage::NuvemQueroPublicar).await;
                        }
                    }
                    // A vez (N11): só agora a oferta é criada.
                    ServerMessage::NuvemSuaVez => {
                        pedindo = false;
                        let demora = {
                            let mut e = estado.lock().unwrap();
                            e.ordem.push("vez");
                            e.demora_da_oferta
                        };
                        if let Some(faixas) = querem.pop_front() {
                            oferecer = Some((tokio::time::Instant::now() + demora, faixas));
                        }
                    }
                    // Sem par educado: uma oferta nossa esperando (ou a vez
                    // na mão) é colisão, e a conexão da nuvem recusa
                    // responder por cima de uma oferta.
                    ServerMessage::NuvemAssinar { oferta, faixas } => {
                        {
                            let mut e = estado.lock().unwrap();
                            e.ordem.push("assinar");
                            if !sem_resposta.is_empty() || oferecer.is_some() {
                                e.colisoes += 1;
                            }
                        }
                        match remetente.responder(&oferta).await {
                            Ok(resposta) => {
                                {
                                    let mut e = estado.lock().unwrap();
                                    for faixa in faixas {
                                        e.assinadas.insert(faixa.mid.clone(), faixa);
                                    }
                                }
                                let _ = frame::write_em(&mut envio, versao, &ClientMessage::NuvemResposta { resposta }).await;
                            }
                            Err(_) => estado.lock().unwrap().recusadas += 1,
                        }
                    }
                    ServerMessage::NuvemFechou { mids } => {
                        let mut e = estado.lock().unwrap();
                        for mid in &mids {
                            e.assinadas.remove(mid);
                        }
                        e.fechadas.extend(mids);
                    }
                    ServerMessage::NuvemDesligada { motivo } => {
                        pedindo = false;
                        let mut e = estado.lock().unwrap();
                        e.desligada = Some(motivo);
                        e.aberta = false;
                    }
                    ServerMessage::TelaPorMidia { faixa: 0, abertura } => {
                        estado.lock().unwrap().aberturas.push(abertura);
                    }
                    ServerMessage::ScreenShareStarted { person, screen, .. } => {
                        estado.lock().unwrap().telas.insert(person, screen);
                    }
                    ServerMessage::KeyFrameRequested { .. } => {
                        estado.lock().unwrap().pedidos_de_chave += 1;
                    }
                    _ => {}
                }
            }
            () = async {
                match &oferecer {
                    Some((quando, _)) => tokio::time::sleep_until(*quando).await,
                    None => std::future::pending().await,
                }
            } => {
                if let Some((_, faixas)) = oferecer.take() {
                    publicar(&remetente, &mut envio, versao, &faixas).await;
                    sem_resposta = faixas;
                }
            }
            pedido = pedidos.recv() => {
                let Some(pedido) = pedido else { return };
                match pedido {
                    Pedido::Mensagem(mensagem) => {
                        let _ = frame::write_em(&mut envio, versao, &mensagem).await;
                    }
                    // Pede a vez; uma por vez, como o app e a página.
                    Pedido::Publicar(faixas) => {
                        querem.push_back(faixas);
                        if !pedindo && sem_resposta.is_empty() {
                            pedindo = true;
                            let _ = frame::write_em(&mut envio, versao, &ClientMessage::NuvemQueroPublicar).await;
                        }
                    }
                }
            }
            evento = nuvem.receber(), if nuvem_viva => {
                // A conexão com a nuvem acabou: o membro segue no `ctl`.
                let Some(evento) = evento else {
                    nuvem_viva = false;
                    continue;
                };
                match evento {
                    EventoDaNuvem::Ligou => estado.lock().unwrap().ligou = true,
                    EventoDaNuvem::Quadro { mid, bytes, .. } => {
                        let mut e = estado.lock().unwrap();
                        let Some(faixa) = e.assinadas.get(&mid).cloned() else { continue };
                        match decifrador.decifrar(faixa.tipo.carga(), faixa.remetente, &bytes) {
                            Ok(claro) => {
                                e.ultimo_da_nuvem = Some(std::time::Instant::now());
                                e.recebidos.push((faixa.pessoa, faixa.tipo, claro));
                            }
                            Err(_) => e.indecifraveis += 1,
                        }
                    }
                    EventoDaNuvem::PediramChave { .. } => estado.lock().unwrap().pli_pela_nuvem += 1,
                    EventoDaNuvem::Caiu => {}
                }
            }
        }
    }
}

/// Oferece as trilhas e manda o `NuvemPublicar`.
async fn publicar(
    remetente: &RemetenteDaNuvem,
    envio: &mut seele_enlace::Envio,
    versao: u8,
    faixas: &[(Trilha, TipoDeFaixa)],
) {
    let trilhas: Vec<Trilha> = faixas.iter().map(|(t, _)| *t).collect();
    let oferta = remetente.oferecer(&trilhas).await.unwrap();
    let faixas: Vec<FaixaPublicada> = oferta
        .mids
        .iter()
        .zip(faixas)
        .map(|(mid, (_, tipo))| FaixaPublicada {
            mid: mid.clone(),
            tipo: *tipo,
        })
        .collect();
    let _ = frame::write_em(
        envio,
        versao,
        &ClientMessage::NuvemPublicar {
            oferta: oferta.sdp,
            faixas,
        },
    )
    .await;
}

/// Um quadro de voz com a marca de quem fala (ASCII, nunca um zero).
fn quadro_de_voz(pessoa: PersonId, numero: u64) -> Vec<u8> {
    let mut q = vec![0xFC];
    q.extend(format!("voz-{pessoa}-{numero:08}").bytes());
    q.resize(60, b'v');
    q
}

/// Um quadro H.264 de mentira em Annex B (SPS, PPS e uma fatia IDR) com a
/// marca de quem transmite.
fn quadro_de_video(pessoa: PersonId, numero: u64) -> Vec<u8> {
    let mut q = vec![0, 0, 0, 1, 0x67, 0x42, 0xC0, 0x1F, 0x8C, 0x8D, 0x40, 0x50];
    q.extend([0, 0, 0, 1, 0x68, 0xCE, 0x3C, 0x80]);
    q.extend([0, 0, 0, 1, 0x65, 0x88, 0x84]);
    q.extend(format!("video-{pessoa}-{numero:08}").bytes());
    q.extend(std::iter::repeat_n(b'x', 2000));
    q
}

fn abertura(screen: ScreenId) -> [u8; SCREEN_HEADER_LEN] {
    let mut bytes = [0_u8; SCREEN_HEADER_LEN];
    ScreenHeader {
        version: seele_proto::screen::SCREEN_HEADER_VERSION,
        screen,
        source: ScreenSource::Monitor,
        codec: ScreenCodec::H264Baseline,
        width: 1280,
        height: 720,
    }
    .encode(&mut bytes)
    .unwrap();
    bytes
}

fn contem(palheiro: &[u8], agulha: &[u8]) -> bool {
    palheiro
        .windows(agulha.len())
        .any(|janela| janela == agulha)
}

/// Três membros que entram, abrem a nuvem, publicam a voz e começam a falar
/// antes de sentar (a Cloudflare só assina faixa com pacotes), e sentam na
/// sala. Devolve os membros e as tarefas da voz.
async fn tres_na_sala(casa: &Casa) -> (Vec<Membro>, Vec<tokio::task::JoinHandle<()>>) {
    let mut membros = Vec::new();
    for semente in 1..=3 {
        membros.push(Membro::entrar(casa, semente, true).await.unwrap());
    }
    let mut vozes = Vec::new();
    for membro in &membros {
        membro.na_nuvem().await;
        let mid = membro.publicar(&[(Trilha::Som, TipoDeFaixa::Voz)]).await;
        vozes.push(membro.transmitir(&mid[0], TipoDeFaixa::Voz));
    }
    for membro in &membros {
        membro.entrar_na_sala();
    }
    for membro in &membros {
        let outros: Vec<PersonId> = membros
            .iter()
            .map(|m| m.pessoa)
            .filter(|p| *p != membro.pessoa)
            .collect();
        membro
            .ate("ouvir os outros dois pela nuvem", |e| {
                outros.iter().all(|p| e.de(*p, TipoDeFaixa::Voz) >= 5)
            })
            .await;
    }
    (membros, vozes)
}

// --------------------------------------------------------------------------
// os testes
// --------------------------------------------------------------------------

/// Três membros 15 conversam pela nuvem e um transmite a tela; quem assiste
/// recebe a abertura e os quadros, e o SFU nunca viu nada em claro.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn tres_membros_conversam_e_um_transmite_a_tela_pela_nuvem() -> Result<()> {
    let sfu = SfuDeTeste::subir().await;
    let casa = casa(&sfu, arquivo_do(&sfu)).await?;
    let (membros, _vozes) = tres_na_sala(&casa).await;
    let (a, b, c) = (&membros[0], &membros[1], &membros[2]);

    a.mandar(ClientMessage::StartScreenShare);
    b.ate("ver a tela de A anunciada", |e| {
        e.telas.contains_key(&a.pessoa)
    })
    .await;
    let screen = b.estado().telas[&a.pessoa];
    let tela = a.publicar(&[(Trilha::Video, TipoDeFaixa::Tela)]).await;
    a.mandar(ClientMessage::TelaPorMidia {
        abertura: abertura(screen),
    });
    let _video = a.transmitir(&tela[0], TipoDeFaixa::Tela);
    for quem in [b, c] {
        quem.mandar(ClientMessage::WatchScreen { screen });
    }
    for quem in [b, c] {
        quem.ate("ver a tela de A pela nuvem", |e| {
            e.de(a.pessoa, TipoDeFaixa::Tela) >= 10
        })
        .await;
        let estado = quem.estado();
        assert_eq!(
            estado.aberturas,
            vec![abertura(screen)],
            "a abertura da tela"
        );
        assert_eq!(estado.colisoes, 0);
        assert_eq!(estado.indecifraveis, 0, "todo quadro do grupo decifra");
        assert!(contem(
            &estado
                .recebidos
                .iter()
                .rev()
                .find(|r| r.1 == TipoDeFaixa::Tela)
                .unwrap()
                .2,
            b"video-"
        ));
    }

    // O SFU nunca viu uma carga em claro: nem a marca da voz nem a do vídeo.
    let vistas = sfu.cargas_vistas();
    assert!(vistas.len() > 100, "o SFU repassou: {}", vistas.len());
    for carga in &vistas {
        assert!(!contem(carga, b"voz-"), "o SFU leu a voz");
        assert!(!contem(carga, b"video-"), "o SFU leu a tela");
    }
    // E com uma chave errada nada decifra: é a do grupo que abre.
    let errada = ChaveDaEpoca::de_bytes(b.estado().epoca().unwrap(), [7; 32]);
    let mut decifrador = Decifrador::com_chaves(&[errada]);
    let remetente = b.estado().assinadas.values().next().unwrap().remetente;
    for carga in vistas.iter().take(50) {
        assert!(decifrador
            .decifrar(seele_proto::cifra_de_midia::Carga::Voz, remetente, carga)
            .is_err());
    }
    Ok(())
}

/// Expulsar troca a época: quem fica recebe a chave nova e segue ouvindo; o
/// expulso fica com a velha, e não decifra o que sai depois.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn expulsar_troca_a_epoca_e_o_expulso_nao_decifra_a_seguinte() -> Result<()> {
    let sfu = SfuDeTeste::subir().await;
    let casa = casa(&sfu, arquivo_do(&sfu)).await?;
    let (membros, _vozes) = tres_na_sala(&casa).await;
    let (a, b, c) = (&membros[0], &membros[1], &membros[2]);
    let epoca_antes = c.estado().epoca().unwrap();

    a.mandar(ClientMessage::KickPerson { person: c.pessoa });
    b.ate("a época nova", |e| e.epoca() > Some(epoca_antes))
        .await;
    assert_eq!(
        c.estado().epoca(),
        Some(epoca_antes),
        "o expulso não recebe a nova"
    );

    // B segue ouvindo A, já com a chave nova.
    let antes = b.estado().de(a.pessoa, TipoDeFaixa::Voz);
    b.ate("ouvir A depois da troca", |e| {
        e.de(a.pessoa, TipoDeFaixa::Voz) > antes + 25
    })
    .await;

    // O que A cifra com a chave nova não abre com as chaves do expulso.
    let nova = b.estado().chave().unwrap();
    let remetente = a.estado().publicadas.values().copied().next().unwrap();
    let quadro = Cifrador::novo(&nova, remetente)
        .cifrar(seele_proto::cifra_de_midia::Carga::Voz, b"depois da troca")
        .unwrap();
    let mut do_expulso = Decifrador::com_chaves(&c.estado().chaves);
    assert!(do_expulso
        .decifrar(seele_proto::cifra_de_midia::Carga::Voz, remetente, &quadro)
        .is_err());
    Ok(())
}

/// A Cloudflare some: todo mundo recebe `NuvemDesligada { Falha }` (sem
/// chamada nenhuma em curso, pelo teste da API), e a sala segue pelo caminho
/// de hoje: a voz por quem hospeda atravessa.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_cloudflare_some_e_a_sala_segue_pelo_caminho_de_hoje() -> Result<()> {
    let sfu = SfuDeTeste::subir().await;
    let casa = casa(&sfu, arquivo_do(&sfu)).await?;
    let (membros, vozes) = tres_na_sala(&casa).await;
    sfu.derrubar();
    for membro in &membros {
        membro
            .ate("a nuvem desligar pela falha", |e| {
                e.desligada == Some(MotivoDaNuvem::Falha)
            })
            .await;
    }
    for voz in vozes {
        voz.abort();
    }
    // A voz pelo caminho de hoje: A manda datagramas a quem hospeda, B ouve.
    let (a, b) = (&membros[0], &membros[1]);
    let ouvir = async {
        loop {
            let bytes = b.conexao.read_datagram().await.unwrap();
            if let Ok((cabecalho, _)) = seele_proto::media::MediaHeader::decode(&bytes) {
                if cabecalho.ssrc == a.ssrc.get() {
                    return;
                }
            }
        }
    };
    let falar = async {
        for seq in 0_u16.. {
            let cabecalho = seele_proto::media::MediaHeader {
                ssrc: a.ssrc.get(),
                seq,
                timestamp: u32::from(seq) * 960,
            };
            let mut fora = vec![0_u8; seele_proto::MAX_DATAGRAM_LEN];
            let tamanho = cabecalho.encode_datagram(&[0xFC; 40], &mut fora).unwrap();
            fora.truncate(tamanho);
            let _ = a.conexao.send_datagram(fora);
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::select! {
        () = ouvir => {}
        () = falar => unreachable!(),
        () = tokio::time::sleep(PRAZO) => panic!("a voz pelo caminho de hoje não atravessou"),
    }
    Ok(())
}

/// O uso chega a 90% do teto: `NuvemDesligada { Cota }` para todos, e o uso
/// do mês fica no arquivo.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn o_teto_a_90_por_cento_desliga_a_nuvem_pela_cota() -> Result<()> {
    let sfu = SfuDeTeste::subir().await;
    let mut arquivo = arquivo_do(&sfu);
    arquivo.teto_gb = Some(1);
    // A um passo dos 90%: o relay já gastou quase tudo.
    let agora = seele_nuvem::uso::agora_em_segundos();
    arquivo.uso = Some(seele_nuvem::uso::UsoDoMes {
        mes: seele_nuvem::uso::mes_de(agora),
        bytes: 900_000_000 - 50_000,
    });
    let casa = casa(&sfu, arquivo).await?;
    let (membros, _vozes) = tres_na_sala(&casa).await;
    // Cada um relata o que recebeu: passa dos 90%.
    for membro in &membros {
        membro.mandar(ClientMessage::NuvemRecebido { bytes: 100_000 });
    }
    for membro in &membros {
        membro
            .ate("a nuvem desligar pela cota", |e| {
                e.desligada == Some(MotivoDaNuvem::Cota)
            })
            .await;
    }
    let lido = seele_nuvem::credencial::ler(&casa.arquivo)?;
    assert!(lido.uso_sfu.unwrap().bytes >= 100_000);
    Ok(())
}

/// O ponto do coordenador: quem pede para assistir uma tela ainda sem
/// pacotes não perde a voz (a Cloudflare prenderia a sessão dele inteira), e
/// a tela chega quando começa a mandar.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn quem_pede_para_assistir_cedo_demais_nao_perde_a_voz() -> Result<()> {
    let sfu = SfuDeTeste::subir().await;
    let casa = casa(&sfu, arquivo_do(&sfu)).await?;
    let (membros, _vozes) = tres_na_sala(&casa).await;
    let (a, b) = (&membros[0], &membros[1]);
    a.mandar(ClientMessage::StartScreenShare);
    b.ate("ver a tela de A anunciada", |e| {
        e.telas.contains_key(&a.pessoa)
    })
    .await;
    let screen = b.estado().telas[&a.pessoa];
    let tela = a.publicar(&[(Trilha::Video, TipoDeFaixa::Tela)]).await;
    // Pede para assistir antes de A mandar o primeiro quadro.
    b.mandar(ClientMessage::WatchScreen { screen });
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let antes = b.estado().de(a.pessoa, TipoDeFaixa::Voz);
    b.ate("seguir ouvindo A", |e| {
        e.de(a.pessoa, TipoDeFaixa::Voz) > antes + 25
    })
    .await;
    assert_eq!(b.estado().desligada, None);
    assert_eq!(b.estado().de(a.pessoa, TipoDeFaixa::Tela), 0);
    let _video = a.transmitir(&tela[0], TipoDeFaixa::Tela);
    b.ate("ver a tela de A", |e| {
        e.de(a.pessoa, TipoDeFaixa::Tela) >= 10
    })
    .await;
    assert_eq!(b.estado().colisoes, 0);
    Ok(())
}

/// Com o PLI filtrado pela Cloudflare (nenhum passa), o pedido de quadro-chave
/// de quem assiste pela nuvem chega a quem transmite pelo controle, o caminho
/// de hoje (ADR 0067 §4).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn o_pedido_de_quadro_chave_vai_pelo_controle_com_o_pli_filtrado() -> Result<()> {
    let sfu = SfuDeTeste::subir_com(Configuracao {
        fracao_de_pli: 0.0,
        ..Configuracao::default()
    })
    .await;
    let casa = casa(&sfu, arquivo_do(&sfu)).await?;
    let (membros, _vozes) = tres_na_sala(&casa).await;
    let (a, b) = (&membros[0], &membros[1]);
    a.mandar(ClientMessage::StartScreenShare);
    b.ate("ver a tela de A anunciada", |e| {
        e.telas.contains_key(&a.pessoa)
    })
    .await;
    let screen = b.estado().telas[&a.pessoa];
    let tela = a.publicar(&[(Trilha::Video, TipoDeFaixa::Tela)]).await;
    let _video = a.transmitir(&tela[0], TipoDeFaixa::Tela);
    b.mandar(ClientMessage::WatchScreen { screen });
    b.ate("ver a tela de A", |e| {
        e.de(a.pessoa, TipoDeFaixa::Tela) >= 5
    })
    .await;
    let antes = a.estado().pedidos_de_chave;
    b.mandar(ClientMessage::RequestKeyFrame { screen });
    a.ate("o pedido de quadro-chave chegar", |e| {
        e.pedidos_de_chave > antes
    })
    .await;
    assert_eq!(sfu.pedidos_de_quadro().repassados, 0, "nenhum PLI passou");
    Ok(())
}

/// Quem não disse `NuvemPossivel` nunca recebe nada da nuvem, nem a chave.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn quem_nao_pode_nunca_recebe_a_chave() -> Result<()> {
    let sfu = SfuDeTeste::subir().await;
    let casa = casa(&sfu, arquivo_do(&sfu)).await?;
    let pode = Membro::entrar(&casa, 1, true).await?;
    let nao = Membro::entrar(&casa, 2, false).await?;
    pode.na_nuvem().await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let estado = nao.estado();
    assert!(estado.chaves.is_empty());
    assert!(!estado.ligada);
    Ok(())
}

/// Um quadro de voz pelo caminho de hoje, com o `ssrc` de quem fala.
fn datagrama_de_voz(ssrc: Ssrc, seq: u16, carga: &[u8]) -> Vec<u8> {
    let cabecalho = seele_proto::media::MediaHeader {
        ssrc: ssrc.get(),
        seq,
        timestamp: u32::from(seq) * 960,
    };
    let mut fora = vec![0_u8; seele_proto::MAX_DATAGRAM_LEN];
    let tamanho = cabecalho.encode_datagram(carga, &mut fora).unwrap();
    fora.truncate(tamanho);
    fora
}

/// Espera, nos datagramas de `quem`, uma voz de `ssrc` com `marca` na carga.
async fn ouvir_pelo_caminho_de_hoje(quem: &Membro, ssrc: Ssrc, marca: &[u8]) {
    let ouvir = async {
        loop {
            let bytes = quem.conexao.read_datagram().await.unwrap();
            if let Ok((cabecalho, carga)) = seele_proto::media::MediaHeader::decode(&bytes) {
                if cabecalho.ssrc == ssrc.get() && contem(carga, marca) {
                    return;
                }
            }
        }
    };
    tokio::time::timeout(PRAZO, ouvir)
        .await
        .expect("a voz não chegou pelo caminho de hoje");
}

/// **Um membro 14 ouve e vê junto** (plano N5): quem hospeda assina na nuvem
/// a voz e a tela de quem está nela, decifra, e entrega ao membro antigo pelo
/// caminho de hoje; a voz dele chega aos da nuvem pelo caminho de hoje.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn um_membro_14_ouve_e_ve_quem_esta_na_nuvem() -> Result<()> {
    use seele_proto::screen::{LeitorDeTela, LidoDaTela, TipoDeQuadro};

    let sfu = SfuDeTeste::subir().await;
    let casa = casa(&sfu, arquivo_do(&sfu)).await?;
    let a = Membro::entrar(&casa, 1, true).await?;
    let b = Membro::entrar(&casa, 2, true).await?;
    let antigo = Membro::entrar_falando(&casa, 3, false, 14).await?;
    a.na_nuvem().await;
    b.na_nuvem().await;
    let voz = a.publicar(&[(Trilha::Som, TipoDeFaixa::Voz)]).await;
    let _voz = a.transmitir(&voz[0], TipoDeFaixa::Voz);
    for membro in [&a, &b, &antigo] {
        membro.entrar_na_sala();
    }

    // O antigo ouve A, que só fala pela nuvem.
    ouvir_pelo_caminho_de_hoje(&antigo, a.ssrc, format!("voz-{}", a.pessoa).as_bytes()).await;
    assert!(
        antigo.estado().chaves.is_empty(),
        "o antigo nunca vê a chave"
    );

    // A ouve o antigo pelo caminho de hoje.
    let falar = {
        let conexao = antigo.conexao.clone();
        let ssrc = antigo.ssrc;
        tokio::spawn(async move {
            for seq in 0_u16.. {
                let _ = conexao.send_datagram(datagrama_de_voz(ssrc, seq, b"voz-do-antigo"));
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
    };
    ouvir_pelo_caminho_de_hoje(&a, antigo.ssrc, b"voz-do-antigo").await;
    falar.abort();

    // O antigo vê a tela de A, que só transmite pela nuvem.
    a.mandar(ClientMessage::StartScreenShare);
    antigo
        .ate("ver a tela de A anunciada", |e| {
            e.telas.contains_key(&a.pessoa)
        })
        .await;
    let screen = antigo.estado().telas[&a.pessoa];
    let tela = a.publicar(&[(Trilha::Video, TipoDeFaixa::Tela)]).await;
    a.mandar(ClientMessage::TelaPorMidia {
        abertura: abertura(screen),
    });
    let _video = a.transmitir(&tela[0], TipoDeFaixa::Tela);
    antigo.mandar(ClientMessage::WatchScreen { screen });

    let mut fluxo = tokio::time::timeout(PRAZO, antigo.conexao.accept_uni()).await??;
    let mut marca = [0_u8; 1];
    tokio::time::timeout(PRAZO, fluxo.read_exact(&mut marca)).await??;
    assert_eq!(marca[0], seele_proto::stream::StreamType::Screen.byte());
    let mut leitor = LeitorDeTela::novo();
    let mut cabecalho = None;
    let mut quadros = Vec::new();
    let mut buffer = vec![0_u8; 8 * 1024];
    while quadros.len() < 3 {
        let lidos = tokio::time::timeout(PRAZO, fluxo.read(&mut buffer))
            .await??
            .expect("o canal acabou antes dos quadros");
        leitor.empurrar(&buffer[..lidos]).unwrap();
        while let Some(lido) = leitor.proximo() {
            match lido {
                LidoDaTela::Abertura(c) => cabecalho = Some(c),
                LidoDaTela::Quadro { tipo, bytes } => quadros.push((tipo, bytes)),
            }
        }
    }
    assert_eq!(cabecalho.expect("a abertura").screen, screen);
    assert_eq!(quadros[0].0, TipoDeQuadro::Chave);
    assert!(contem(
        &quadros[0].1,
        format!("video-{}", a.pessoa).as_bytes()
    ));
    Ok(())
}

/// **Quem perde a nuvem passa para a ponte, e a voz volta em menos de 1 s**
/// (decisão do coordenador): C perde a conexão com a nuvem, espera os 800 ms
/// de silêncio que o membro usa para notar, manda `NuvemCaiu`, e passa a
/// ouvir A pelo caminho de hoje, pela ponte de quem hospeda. A nuvem dos
/// outros não cai.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn quem_perde_a_nuvem_volta_a_ouvir_pela_ponte_em_menos_de_um_segundo() -> Result<()> {
    let sfu = SfuDeTeste::subir().await;
    let casa = casa(&sfu, arquivo_do(&sfu)).await?;
    let (membros, _vozes) = tres_na_sala(&casa).await;
    let (a, b, c) = (&membros[0], &membros[1], &membros[2]);

    c.remetente.fechar();
    // O último quadro que chegou pela nuvem, depois que ela parou de vez.
    let fim = tokio::time::Instant::now() + PRAZO;
    let ultimo = loop {
        let ultimo = c.estado().ultimo_da_nuvem.unwrap();
        if ultimo.elapsed() >= Duration::from_millis(100) {
            break ultimo;
        }
        assert!(tokio::time::Instant::now() < fim, "a nuvem de C não parou");
        tokio::time::sleep(Duration::from_millis(10)).await;
    };
    let notar = Duration::from_millis(800).saturating_sub(ultimo.elapsed());
    tokio::time::sleep(notar).await;
    c.mandar(ClientMessage::NuvemCaiu);
    ouvir_pelo_caminho_de_hoje(c, a.ssrc, format!("voz-{}", a.pessoa).as_bytes()).await;
    let lacuna = ultimo.elapsed();
    println!("a lacuna da voz de quem caiu: {lacuna:?}");
    assert!(
        lacuna <= Duration::from_secs(1),
        "a lacuna da voz: {lacuna:?}"
    );

    // Os outros seguem pela nuvem.
    assert_eq!(b.estado().desligada, None);
    let antes = b.estado().de(a.pessoa, TipoDeFaixa::Voz);
    b.ate("B seguir ouvindo A pela nuvem", |e| {
        e.de(a.pessoa, TipoDeFaixa::Voz) > antes + 25
    })
    .await;
    Ok(())
}

/// **A tela de um Chromium chega a quem assiste pela ponte** (N9; o caso 4
/// da bancada `nuvem-na-pagina.cjs`). Quem transmite é um Chromium, que só
/// gera quadro-chave por PLI; o membro 14 assiste pelo caminho de hoje, e a
/// entrada da ponte pede a chave. O pedido tem de virar PLI pela nuvem (com o
/// filtro da Cloudflare, 24%), e a chave real do navegador, cifrada como a
/// página cifra, desempacotada pelo `str0m` de quem hospeda, chega inteira ao
/// membro antigo e ao membro 15 que assiste pela nuvem.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn um_membro_14_ve_a_tela_de_um_chromium_que_so_gera_chave_por_pli() -> Result<()> {
    use seele_proto::screen::{LeitorDeTela, LidoDaTela, TipoDeQuadro};

    let sfu = SfuDeTeste::subir().await;
    let casa = casa(&sfu, arquivo_do(&sfu)).await?;
    let a = Membro::entrar(&casa, 1, true).await?;
    let b = Membro::entrar(&casa, 2, true).await?;
    let antigo = Membro::entrar_falando(&casa, 3, false, 14).await?;
    a.na_nuvem().await;
    b.na_nuvem().await;
    let voz = a.publicar(&[(Trilha::Som, TipoDeFaixa::Voz)]).await;
    let _voz = a.transmitir(&voz[0], TipoDeFaixa::Voz);
    for membro in [&a, &b, &antigo] {
        membro.entrar_na_sala();
    }
    ouvir_pelo_caminho_de_hoje(&antigo, a.ssrc, format!("voz-{}", a.pessoa).as_bytes()).await;

    a.mandar(ClientMessage::StartScreenShare);
    antigo
        .ate("ver a tela de A anunciada", |e| {
            e.telas.contains_key(&a.pessoa)
        })
        .await;
    let screen = antigo.estado().telas[&a.pessoa];
    let tela = a.publicar(&[(Trilha::Video, TipoDeFaixa::Tela)]).await;
    a.mandar(ClientMessage::TelaPorMidia {
        abertura: abertura(screen),
    });
    let _video = a.transmitir_como_o_chromium(&tela[0]);
    let quadros = quadros_do_chromium();

    // B assiste pela nuvem e já recebe os quadros P, que decifram inteiros.
    b.mandar(ClientMessage::WatchScreen { screen });
    b.ate("ver os quadros P de A pela nuvem", |e| {
        e.de(a.pessoa, TipoDeFaixa::Tela) >= 5
    })
    .await;
    let chaves_antes = b
        .estado()
        .recebidos
        .iter()
        .filter(|r| r.1 == TipoDeFaixa::Tela && r.2 == quadros[0])
        .count();

    // O antigo assiste pela ponte: o primeiro quadro tem de ser a chave do
    // Chromium, tal como ele a codificou.
    let pediu = tokio::time::Instant::now();
    antigo.mandar(ClientMessage::WatchScreen { screen });
    let mut fluxo = tokio::time::timeout(PRAZO, antigo.conexao.accept_uni()).await??;
    let mut marca = [0_u8; 1];
    tokio::time::timeout(PRAZO, fluxo.read_exact(&mut marca)).await??;
    assert_eq!(marca[0], seele_proto::stream::StreamType::Screen.byte());
    let mut leitor = LeitorDeTela::novo();
    let mut cabecalho = None;
    let mut recebidos = Vec::new();
    let mut buffer = vec![0_u8; 16 * 1024];
    while recebidos.len() < 4 {
        let lidos = tokio::time::timeout(PRAZO, fluxo.read(&mut buffer))
            .await
            .expect("a tela do Chromium não chegou ao membro 14 pela ponte")?
            .expect("o canal acabou antes dos quadros");
        leitor.empurrar(&buffer[..lidos]).unwrap();
        while let Some(lido) = leitor.proximo() {
            match lido {
                LidoDaTela::Abertura(c) => cabecalho = Some(c),
                LidoDaTela::Quadro { tipo, bytes } => recebidos.push((tipo, bytes)),
            }
        }
    }
    println!(
        "a chave do Chromium chegou pela ponte em {:?}",
        pediu.elapsed()
    );
    assert_eq!(cabecalho.expect("a abertura").screen, screen);
    assert_eq!(recebidos[0].0, TipoDeQuadro::Chave);
    assert!(
        recebidos[0].1 == quadros[0],
        "a chave do Chromium mudou no caminho"
    );
    for (tipo, bytes) in &recebidos[1..] {
        assert!(
            *tipo == TipoDeQuadro::Chave || quadros[1..].iter().any(|q| q == bytes),
            "um quadro P do Chromium mudou no caminho"
        );
    }

    // A chave que a ponte pediu chegou também a B, inteira.
    b.ate("a chave do Chromium chegar a B pela nuvem", |e| {
        e.recebidos
            .iter()
            .filter(|r| r.1 == TipoDeFaixa::Tela && r.2 == quadros[0])
            .count()
            > chaves_antes
    })
    .await;
    assert_eq!(
        b.estado().indecifraveis,
        0,
        "todo quadro do Chromium decifra"
    );
    assert!(
        sfu.pedidos_de_quadro().repassados >= 1,
        "a chave veio de um PLI"
    );
    Ok(())
}

/// O que chega a uma pessoa pelo canal `u` de hoje, de qualquer fluxo de
/// tela: quantas aberturas e quantos quadros, desde o começo.
#[derive(Default)]
struct Palco {
    aberturas: usize,
    quadros: usize,
    /// Os quadros com a marca do fluxo de hoje (`fluxo-`), e não da nuvem.
    do_fluxo: usize,
}

/// Aceita todo fluxo de tela que chega a `quem` e conta o que vem nele.
fn olhar_o_palco(quem: &Membro) -> Arc<Mutex<Palco>> {
    use seele_proto::screen::{LeitorDeTela, LidoDaTela};
    let palco = Arc::new(Mutex::new(Palco::default()));
    let conexao = quem.conexao.clone();
    let contas = Arc::clone(&palco);
    tokio::spawn(async move {
        while let Ok(mut fluxo) = conexao.accept_uni().await {
            let contas = Arc::clone(&contas);
            tokio::spawn(async move {
                let mut marca = [0_u8; 1];
                if fluxo.read_exact(&mut marca).await.is_err()
                    || marca[0] != seele_proto::stream::StreamType::Screen.byte()
                {
                    return;
                }
                let mut leitor = LeitorDeTela::novo();
                let mut buffer = vec![0_u8; 16 * 1024];
                while let Ok(Some(lidos)) = fluxo.read(&mut buffer).await {
                    if leitor.empurrar(&buffer[..lidos]).is_err() {
                        return;
                    }
                    while let Some(lido) = leitor.proximo() {
                        let mut c = contas.lock().unwrap();
                        match lido {
                            LidoDaTela::Abertura(_) => c.aberturas += 1,
                            LidoDaTela::Quadro { bytes, .. } => {
                                c.quadros += 1;
                                if contem(&bytes, b"fluxo-") {
                                    c.do_fluxo += 1;
                                }
                            }
                        }
                    }
                }
            });
        }
    });
    palco
}

/// Espera o palco de `quem` passar de `antes` em quadros do fluxo de hoje,
/// com prazo.
async fn ver_mais_quadros(nome: &str, palco: &Arc<Mutex<Palco>>, antes: usize, quantos: usize) {
    let fim = tokio::time::Instant::now() + PRAZO;
    loop {
        let agora = palco.lock().unwrap().do_fluxo;
        if agora >= antes + quantos {
            return;
        }
        assert!(
            tokio::time::Instant::now() < fim,
            "{nome} parou de ver a tela: {agora} quadros, esperava {}",
            antes + quantos
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// **Quem transmite cai sozinho da nuvem, e quem assiste continua vendo**
/// (N9, achado da N7 no `derrubar-nuvem` da bancada). A manda `NuvemCaiu` e
/// volta a transmitir pelo fluxo de hoje com a mesma tela; a geração da nuvem
/// (a que a ponte alimenta) não pode recusar a do fluxo como «já tomada».
/// Trocar de caminho não tira ninguém dos espectadores: o membro 14 (pela
/// ponte) e B (que assistia pela nuvem) seguem vendo, e o `WatchScreen` que B
/// manda de novo quando a nuvem desliga vale.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn quem_transmite_cai_sozinho_da_nuvem_e_quem_assiste_continua_vendo() -> Result<()> {
    let sfu = SfuDeTeste::subir().await;
    let casa = casa(&sfu, arquivo_do(&sfu)).await?;
    let a = Membro::entrar(&casa, 1, true).await?;
    let b = Membro::entrar(&casa, 2, true).await?;
    let antigo = Membro::entrar_falando(&casa, 3, false, 14).await?;
    a.na_nuvem().await;
    b.na_nuvem().await;
    let palco_de_b = olhar_o_palco(&b);
    let palco_do_antigo = olhar_o_palco(&antigo);
    for membro in [&a, &b, &antigo] {
        membro.entrar_na_sala();
    }
    tokio::time::sleep(Duration::from_millis(300)).await;

    // A transmite pela nuvem; B assiste pela nuvem, o antigo pela ponte.
    a.mandar(ClientMessage::StartScreenShare);
    b.ate("ver a tela de A anunciada", |e| {
        e.telas.contains_key(&a.pessoa)
    })
    .await;
    let screen = b.estado().telas[&a.pessoa];
    let tela = a.publicar(&[(Trilha::Video, TipoDeFaixa::Tela)]).await;
    a.mandar(ClientMessage::TelaPorMidia {
        abertura: abertura(screen),
    });
    let pela_nuvem = a.transmitir(&tela[0], TipoDeFaixa::Tela);
    b.mandar(ClientMessage::WatchScreen { screen });
    antigo.mandar(ClientMessage::WatchScreen { screen });
    b.ate("ver a tela de A pela nuvem", |e| {
        e.de(a.pessoa, TipoDeFaixa::Tela) >= 5
    })
    .await;
    let fim = tokio::time::Instant::now() + PRAZO;
    while palco_do_antigo.lock().unwrap().quadros < 5 {
        assert!(
            tokio::time::Instant::now() < fim,
            "o antigo não viu a tela pela ponte"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    // A cai sozinha da nuvem e volta pelo fluxo de hoje, a mesma tela.
    a.mandar(ClientMessage::NuvemCaiu);
    pela_nuvem.abort();
    let mut fluxo = a.conexao.open_uni().await?;
    fluxo
        .write_all(&[seele_proto::stream::StreamType::Screen.byte()])
        .await?;
    fluxo.write_all(&abertura(screen)).await?;
    let pessoa_a = a.pessoa;
    let pelo_fluxo = tokio::spawn(async move {
        for numero in 0_u64.. {
            let mut corpo = quadro_de_video(pessoa_a, numero);
            corpo.extend(format!("fluxo-{numero:08}").bytes());
            let mut quadro = vec![1_u8];
            quadro.extend_from_slice(&u32::try_from(corpo.len()).unwrap().to_be_bytes());
            quadro.extend_from_slice(&corpo);
            if fluxo.write_all(&quadro).await.is_err() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(33)).await;
        }
    });

    // Os dois seguem vendo, agora pelo fluxo: B continua na nuvem, mas a
    // tela de A já não está lá.
    let do_antigo = palco_do_antigo.lock().unwrap().do_fluxo;
    ver_mais_quadros(
        "o antigo, depois da queda de A",
        &palco_do_antigo,
        do_antigo,
        10,
    )
    .await;
    let de_b = palco_de_b.lock().unwrap().do_fluxo;
    ver_mais_quadros("B, depois da queda de A", &palco_de_b, de_b, 10).await;
    assert!(b.estado().desligada.is_none(), "a nuvem de B não caiu");

    // A nuvem desliga para todos; B pede de novo para assistir, e vale.
    sfu.derrubar();
    b.ate("a nuvem desligar para B", |e| e.desligada.is_some())
        .await;
    b.mandar(ClientMessage::WatchScreen { screen });
    let de_b = palco_de_b.lock().unwrap().do_fluxo;
    ver_mais_quadros("B, depois de a nuvem desligar", &palco_de_b, de_b, 10).await;
    let do_antigo = palco_do_antigo.lock().unwrap().do_fluxo;
    ver_mais_quadros(
        "o antigo, depois de a nuvem desligar",
        &palco_do_antigo,
        do_antigo,
        10,
    )
    .await;
    pelo_fluxo.abort();
    Ok(())
}

/// **Transmitir no mesmo instante em que a nuvem liga** (achado B da
/// medida na Cloudflare real): A já transmite quando diz `NuvemPossivel`, e
/// manda o `TelaPorMidia` logo que recebe o `NuvemLigada`, antes do
/// `NuvemAbrir`. A abertura fica guardada até a sessão dele abrir, e B, que
/// assiste, a recebe com a assinatura.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn transmitir_quando_a_nuvem_liga_leva_a_abertura_a_quem_assiste() -> Result<()> {
    let sfu = SfuDeTeste::subir().await;
    let casa = casa(&sfu, arquivo_do(&sfu)).await?;
    let b = Membro::entrar(&casa, 2, true).await?;
    b.na_nuvem().await;
    let a = Membro::entrar(&casa, 1, false).await?;
    b.entrar_na_sala();
    a.entrar_na_sala();
    a.mandar(ClientMessage::StartScreenShare);
    b.ate("ver a tela de A anunciada", |e| {
        e.telas.contains_key(&a.pessoa)
    })
    .await;
    let screen = b.estado().telas[&a.pessoa];
    a.estado().abertura_ao_ligar = Some(abertura(screen));
    a.mandar(ClientMessage::NuvemPossivel);
    a.na_nuvem().await;
    let tela = a.publicar(&[(Trilha::Video, TipoDeFaixa::Tela)]).await;
    let _video = a.transmitir(&tela[0], TipoDeFaixa::Tela);
    b.mandar(ClientMessage::WatchScreen { screen });
    b.ate("ver a tela de A pela nuvem", |e| {
        e.de(a.pessoa, TipoDeFaixa::Tela) >= 10
    })
    .await;
    assert_eq!(
        b.estado().aberturas,
        vec![abertura(screen)],
        "a abertura guardada"
    );
    Ok(())
}

/// Ana e Caio já se ouvem pela nuvem: as vozes deles já passaram pela sonda,
/// e a assinatura de quem chega sai sem sondar.
async fn ana_e_caio_falando(
    casa: &Casa,
) -> Result<(Membro, Membro, Vec<tokio::task::JoinHandle<()>>)> {
    let ana = Membro::entrar(casa, 1, true).await?;
    let caio = Membro::entrar(casa, 2, true).await?;
    let mut vozes = Vec::new();
    for membro in [&ana, &caio] {
        membro.na_nuvem().await;
        let mid = membro.publicar(&[(Trilha::Som, TipoDeFaixa::Voz)]).await;
        vozes.push(membro.transmitir(&mid[0], TipoDeFaixa::Voz));
        membro.entrar_na_sala();
    }
    ana.ate("ouvir caio", |e| e.de(caio.pessoa, TipoDeFaixa::Voz) >= 5)
        .await;
    Ok((ana, caio, vozes))
}

/// Beto publica a voz e todos se ouvem, sem colisão, sem recusa e com uma
/// publicação só.
async fn beto_publica_e_todos_se_ouvem(
    ana: &Membro,
    caio: &Membro,
    beto: &Membro,
    vozes: &mut Vec<tokio::task::JoinHandle<()>>,
) {
    beto.ate("a publicação", |e| !e.publicadas.is_empty()).await;
    let mid = beto.estado().publicadas.keys().next().cloned().unwrap();
    vozes.push(beto.transmitir(&mid, TipoDeFaixa::Voz));
    ana.ate("ouvir beto", |e| e.de(beto.pessoa, TipoDeFaixa::Voz) >= 5)
        .await;
    beto.ate("ouvir ana e caio", |e| {
        e.de(ana.pessoa, TipoDeFaixa::Voz) >= 5 && e.de(caio.pessoa, TipoDeFaixa::Voz) >= 5
    })
    .await;
    let e = beto.estado();
    assert_eq!(e.colisoes, 0, "ordem: {:?}", e.ordem);
    assert_eq!(e.publicacoes, 1, "uma publicação só");
    assert_eq!(e.publicadas.len(), 1, "{:?}", e.publicadas);
    assert_eq!(e.recusadas, 0);
    assert!(e.desligada.is_none(), "{:?}", e.desligada);
}

/// **A primeira ordem que colidia** (N10 → N11; ADR 0075, «a vez»): Beto
/// entra na sala e pede a vez logo em seguida, com a assinatura dele (a voz
/// de Ana e a de Caio) ainda voando na Cloudflare (a `demora_da_assinatura`).
/// A vez espera: sai o `NuvemAssinar`, Beto responde, e só depois do
/// `renegotiate` vem a vez e a oferta. Nada cruza.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pedir_a_vez_com_a_assinatura_em_voo_espera_e_nada_cruza() -> Result<()> {
    let sfu = SfuDeTeste::subir_com(Configuracao {
        demora_da_assinatura: Duration::from_millis(1500),
        ..Configuracao::default()
    })
    .await;
    let casa = casa(&sfu, arquivo_do(&sfu)).await?;
    let (ana, caio, mut vozes) = ana_e_caio_falando(&casa).await?;
    let beto = Membro::entrar(&casa, 3, true).await?;
    beto.na_nuvem().await;
    beto.entrar_na_sala();
    // A sonda e a assinatura saem com a entrada na sala; o pedido, logo atrás.
    tokio::time::sleep(Duration::from_millis(200)).await;
    let _ = beto
        .pedidos
        .send(Pedido::Publicar(vec![(Trilha::Som, TipoDeFaixa::Voz)]));
    beto_publica_e_todos_se_ouvem(&ana, &caio, &beto, &mut vozes).await;
    let ordem = beto.estado().ordem.clone();
    assert_eq!(
        ordem.first(),
        Some(&"assinar"),
        "a assinatura em voo sai antes da vez: {ordem:?}"
    );
    Ok(())
}

/// **A segunda ordem que colidia**: Beto pede a vez antes de entrar na sala,
/// a recebe na hora, e demora para oferecer (a página junta os candidatos).
/// Nesse meio tempo ele entra na sala, e a assinatura da voz de Ana e de Caio
/// **espera a publicação**: nenhum `NuvemAssinar` chega com a vez na mão.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn com_a_vez_na_mao_a_assinatura_espera_a_publicacao() -> Result<()> {
    let sfu = SfuDeTeste::subir().await;
    let casa = casa(&sfu, arquivo_do(&sfu)).await?;
    let (ana, caio, mut vozes) = ana_e_caio_falando(&casa).await?;
    let beto = Membro::entrar(&casa, 3, true).await?;
    beto.na_nuvem().await;
    beto.estado().demora_da_oferta = Duration::from_millis(1500);
    let _ = beto
        .pedidos
        .send(Pedido::Publicar(vec![(Trilha::Som, TipoDeFaixa::Voz)]));
    beto.ate("a vez", |e| e.ordem.contains(&"vez")).await;
    beto.entrar_na_sala();
    beto_publica_e_todos_se_ouvem(&ana, &caio, &beto, &mut vozes).await;
    let ordem = beto.estado().ordem.clone();
    assert_eq!(
        ordem.get(..3),
        Some(&["vez", "publicada", "assinar"][..]),
        "a assinatura esperou a publicação: {ordem:?}"
    );
    Ok(())
}
