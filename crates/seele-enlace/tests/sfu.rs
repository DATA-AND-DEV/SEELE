//! **O SFU de teste** (N2 da voz e a tela pela nuvem): dois `Rtc` do str0m,
//! cada um com o seu socket UDP, publicam e assinam voz e vídeo por ele, pela
//! mesma API HTTPS mínima que o produto usa com o Cloudflare Realtime. O que é
//! de mentira é só a Cloudflare; ICE, DTLS, SRTP e RTP são de verdade.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::too_many_lines,
    missing_docs,
    unreachable_pub
)]

use std::collections::HashMap;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

use seele_enlace::teste::config_de_rtc_cru;
use seele_enlace::teste::sfu::{
    candidatos_para_o_str0m, Configuracao, SfuDeTeste, FRACAO_DE_PLI_DA_CLOUDFLARE,
};
use serde_json::{json, Value};
use str0m::change::{SdpAnswer, SdpOffer, SdpPendingOffer};
use str0m::format::Codec;
use str0m::media::{Direction, Frequency, KeyframeRequestKind, MediaKind, MediaTime, Mid};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, Input, Output, Rtc};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpStream, UdpSocket};

fn rastro() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_test_writer()
        .try_init();
}

// --------------------------------------------------------------------------
// o HTTP: um cliente cru, de uma conexão por pedido
// --------------------------------------------------------------------------

/// Um pedido HTTP/1.1 ao SFU de teste. `caminho` é relativo a [`SfuDeTeste::url`]
/// (que já termina em `/v1`, como a base da Cloudflare). Devolve o código e o
/// corpo lido como JSON (`Value::Null` se vazio).
async fn http(
    sfu: &SfuDeTeste,
    metodo: &str,
    caminho: &str,
    segredo: Option<&str>,
    corpo: Option<&Value>,
) -> (u16, Value) {
    let url = format!("{}{caminho}", sfu.url());
    let sem_esquema = url
        .strip_prefix("http://")
        .expect("o SFU de teste fala http");
    let (hospedeiro, alvo) = sem_esquema.split_at(sem_esquema.find('/').unwrap());
    let corpo = corpo
        .map(|c| serde_json::to_vec(c).unwrap())
        .unwrap_or_default();
    let mut pedido = format!(
        "{metodo} {alvo} HTTP/1.1\r\nHost: {hospedeiro}\r\nConnection: close\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\n",
        corpo.len()
    );
    if let Some(segredo) = segredo {
        pedido.push_str(&format!("Authorization: Bearer {segredo}\r\n"));
    }
    pedido.push_str("\r\n");
    let mut conexao = TcpStream::connect(hospedeiro).await.unwrap();
    conexao.write_all(pedido.as_bytes()).await.unwrap();
    conexao.write_all(&corpo).await.unwrap();
    let mut resposta = Vec::new();
    tokio::time::timeout(Duration::from_secs(5), conexao.read_to_end(&mut resposta))
        .await
        .expect("o SFU de teste não respondeu em 5 s")
        .unwrap();
    let texto = String::from_utf8(resposta).unwrap();
    let (cabeca, corpo) = texto
        .split_once("\r\n\r\n")
        .expect("resposta HTTP sem corpo");
    let codigo: u16 = cabeca.split(' ').nth(1).unwrap().parse().unwrap();
    let cabeca_minuscula = cabeca.to_ascii_lowercase();
    // Uma resposta com corpo é JSON e tem tamanho dito (nada de `chunked`).
    if !corpo.is_empty() {
        assert!(
            cabeca_minuscula.contains("content-type: application/json"),
            "{cabeca}"
        );
        assert!(cabeca_minuscula.contains("content-length:"), "{cabeca}");
    }
    let json = if corpo.trim().is_empty() {
        Value::Null
    } else {
        serde_json::from_str(corpo).unwrap_or_else(|e| panic!("corpo não é JSON ({e}): {corpo}"))
    };
    (codigo, json)
}

/// O caminho de um recurso do app do SFU.
fn do_app(sfu: &SfuDeTeste, resto: &str) -> String {
    format!("/apps/{}/{resto}", sfu.app_id())
}

async fn pedir(sfu: &SfuDeTeste, metodo: &str, resto: &str, corpo: Option<&Value>) -> (u16, Value) {
    http(sfu, metodo, &do_app(sfu, resto), Some(sfu.segredo()), corpo).await
}

// --------------------------------------------------------------------------
// um membro: um `Rtc` do str0m num socket próprio, como o app terá
// --------------------------------------------------------------------------

struct Membro {
    rtc: Rtc,
    /// Reescrever os candidatos do SFU na ordem do str0m antes de entregá-los
    /// a ele (o que o produto faz, achado 1 da prova). Sem isso, o str0m 0.24.1
    /// não lê nenhum.
    normalizar: bool,
    socket: UdpSocket,
    local: SocketAddr,
    conectado: bool,
    pendente: Option<SdpPendingOffer>,
    publicando: Vec<(Mid, MediaKind)>,
    recebido: HashMap<Mid, Vec<Vec<u8>>>,
    pedidos_de_quadro: Vec<Mid>,
    numero: u64,
    proximo_envio: Instant,
    inicio: Instant,
}

/// A marca de um quadro: só ASCII sem zero, para nunca formar um código de
/// começo do Annex B dentro do H.264 de mentira.
fn marca(numero: u64) -> Vec<u8> {
    format!("quadro-{numero:08}").into_bytes()
}

impl Membro {
    async fn novo() -> Self {
        Self::novo_em(SocketAddr::from(([127, 0, 0, 1], 0))).await
    }

    async fn novo_em(endereco: SocketAddr) -> Self {
        let socket = UdpSocket::bind(endereco).await.unwrap();
        let local = socket.local_addr().unwrap();
        let agora = Instant::now();
        let mut rtc = config_de_rtc_cru()
            .clear_codecs()
            .enable_h264(true)
            .enable_opus(true, false)
            .build(agora);
        rtc.add_local_candidate(Candidate::host(local, "udp").unwrap());
        Self {
            rtc,
            normalizar: true,
            socket,
            local,
            conectado: false,
            pendente: None,
            publicando: Vec::new(),
            recebido: HashMap::new(),
            pedidos_de_quadro: Vec::new(),
            numero: 0,
            proximo_envio: agora,
            inicio: agora,
        }
    }

    /// Uma oferta com uma faixa de envio por tipo pedido.
    fn oferecer(&mut self, tipos: &[MediaKind]) -> (Value, Vec<Mid>) {
        let mut mudanca = self.rtc.sdp_api();
        let mids = tipos
            .iter()
            .map(|tipo| mudanca.add_media(*tipo, Direction::SendOnly, None, None, None))
            .collect();
        let (oferta, pendente) = mudanca.apply().expect("uma oferta com mudança");
        self.pendente = Some(pendente);
        (
            json!({"type": "offer", "sdp": oferta.to_sdp_string()}),
            mids,
        )
    }

    /// O SDP que veio do SFU, como o str0m o lê.
    fn sdp_do_sfu(&self, descricao: &Value) -> String {
        let sdp = descricao["sdp"].as_str().unwrap();
        if self.normalizar {
            candidatos_para_o_str0m(sdp)
        } else {
            sdp.to_owned()
        }
    }

    fn aceitar_resposta(&mut self, descricao: &Value) {
        assert_eq!(descricao["type"], "answer", "{descricao}");
        let resposta = SdpAnswer::from_sdp_string(&self.sdp_do_sfu(descricao)).unwrap();
        self.rtc
            .sdp_api()
            .accept_answer(self.pendente.take().expect("uma oferta pendente"), resposta)
            .unwrap();
    }

    fn responder(&mut self, descricao: &Value) -> Value {
        assert_eq!(descricao["type"], "offer", "{descricao}");
        let oferta = SdpOffer::from_sdp_string(&self.sdp_do_sfu(descricao)).unwrap();
        let resposta = self.rtc.sdp_api().accept_offer(oferta).unwrap();
        json!({"type": "answer", "sdp": resposta.to_sdp_string()})
    }

    fn publicar(&mut self, mid: Mid, tipo: MediaKind) {
        self.publicando.push((mid, tipo));
    }

    fn recebidos(&self, mid: Mid) -> usize {
        self.recebido.get(&mid).map_or(0, Vec::len)
    }

    /// Uma volta: o que chegou no socket, o tempo, o que o `Rtc` quer mandar
    /// e, a cada 20 ms, um quadro em cada faixa publicada.
    fn girar_uma_vez(&mut self) {
        let mut buffer = vec![0_u8; 2000];
        for _ in 0..256 {
            let Ok((tamanho, de)) = self.socket.try_recv_from(&mut buffer) else {
                break;
            };
            let Ok(recebido) = Receive::new(Protocol::Udp, de, self.local, &buffer[..tamanho])
            else {
                continue;
            };
            let _ = self
                .rtc
                .handle_input(Input::Receive(Instant::now(), recebido));
        }
        let agora = Instant::now();
        let _ = self.rtc.handle_input(Input::Timeout(agora));

        if self.conectado && agora >= self.proximo_envio {
            self.proximo_envio = agora + Duration::from_millis(20);
            self.numero += 1;
            let decorrido = agora - self.inicio;
            for (mid, tipo) in self.publicando.clone() {
                let Some(escritor) = self.rtc.writer(mid) else {
                    continue;
                };
                let codec = if tipo == MediaKind::Audio {
                    Codec::Opus
                } else {
                    Codec::H264
                };
                let Some(pt) = escritor
                    .payload_params()
                    .find(|p| p.spec().codec == codec)
                    .map(|p| p.pt())
                else {
                    continue;
                };
                let (tempo, dados) = if tipo == MediaKind::Audio {
                    let mut dados = vec![0xFC];
                    dados.extend(marca(self.numero));
                    dados.resize(80, 0xAB);
                    (
                        MediaTime::new(
                            decorrido.as_micros() as u64 * 48 / 1000,
                            Frequency::FORTY_EIGHT_KHZ,
                        ),
                        dados,
                    )
                } else {
                    // 3000 bytes: vários pacotes RTP (FU-A) por quadro.
                    let mut dados = vec![0, 0, 0, 1, 0x65];
                    dados.extend(marca(self.numero));
                    dados.resize(3000, 0xAB);
                    (
                        MediaTime::from_90khz(decorrido.as_micros() as u64 * 9 / 100),
                        dados,
                    )
                };
                let _ = escritor.write(pt, agora, tempo, dados);
            }
        }

        loop {
            match self.rtc.poll_output() {
                Ok(Output::Transmit(envio)) => {
                    let _ = self.socket.try_send_to(&envio.contents, envio.destination);
                }
                Ok(Output::Event(Event::Connected)) => self.conectado = true,
                Ok(Output::Event(Event::MediaData(dados))) => {
                    self.recebido
                        .entry(dados.mid)
                        .or_default()
                        .push(dados.data.to_vec());
                }
                Ok(Output::Event(Event::KeyframeRequest(pedido))) => {
                    self.pedidos_de_quadro.push(pedido.mid);
                }
                Ok(Output::Event(_)) => {}
                Ok(Output::Timeout(_)) | Err(_) => break,
            }
        }
    }
}

/// Gira os membros até `pronto` dizer que sim, ou o prazo vencer.
async fn girar_ate(
    membros: &mut [&mut Membro],
    prazo: Duration,
    mut pronto: impl FnMut(&[&mut Membro]) -> bool,
) -> bool {
    let fim = Instant::now() + prazo;
    while Instant::now() < fim {
        for membro in membros.iter_mut() {
            membro.girar_uma_vez();
        }
        if pronto(membros) {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
    false
}

/// Gira os membros por um tempo fixo.
async fn girar_por(membros: &mut [&mut Membro], tempo: Duration) {
    let _ = girar_ate(membros, tempo, |_| false).await;
}

fn contem(quadro: &[u8], agulha: &[u8]) -> bool {
    quadro.windows(agulha.len()).any(|janela| janela == agulha)
}

// --------------------------------------------------------------------------
// a montagem: A publica, B assina
// --------------------------------------------------------------------------

struct Conversa {
    a: Membro,
    b: Membro,
    sessao_a: String,
    sessao_b: String,
    /// O mid da voz em A (de onde sai) e em B (onde chega).
    voz_em_a: Mid,
    voz_em_b: Mid,
}

/// A abre uma sessão **com** a oferta (a voz) e dá nome à faixa; B abre uma
/// sessão **sem** oferta e assina a voz de A, o que pede a renegociação.
async fn montar_a_voz(sfu: &SfuDeTeste) -> Conversa {
    let mut a = Membro::novo().await;
    let mut b = Membro::novo().await;

    let (oferta, mids) = a.oferecer(&[MediaKind::Audio]);
    let voz_em_a = mids[0];
    let (codigo, corpo) = pedir(
        sfu,
        "POST",
        "sessions/new",
        Some(&json!({"sessionDescription": oferta})),
    )
    .await;
    assert_eq!(codigo, 201, "{corpo}");
    let sessao_a = corpo["sessionId"].as_str().unwrap().to_owned();
    a.aceitar_resposta(&corpo["sessionDescription"]);

    // A faixa já negociada ganha nome sem uma oferta nova.
    let (codigo, corpo) = pedir(
        sfu,
        "POST",
        &format!("sessions/{sessao_a}/tracks/new"),
        Some(&json!({"tracks": [
            {"location": "local", "mid": voz_em_a.to_string(), "trackName": "voz-de-a"}
        ]})),
    )
    .await;
    assert_eq!(codigo, 200, "{corpo}");
    assert_eq!(corpo["tracks"][0]["trackName"], "voz-de-a");
    assert_eq!(corpo["tracks"][0]["mid"], voz_em_a.to_string());
    assert!(corpo["tracks"][0].get("errorCode").is_none(), "{corpo}");
    a.publicar(voz_em_a, MediaKind::Audio);

    let (codigo, corpo) = pedir(sfu, "POST", "sessions/new", None).await;
    assert_eq!(codigo, 201, "{corpo}");
    let sessao_b = corpo["sessionId"].as_str().unwrap().to_owned();
    assert!(corpo.get("sessionDescription").is_none(), "{corpo}");
    assert_ne!(sessao_a, sessao_b);

    // A ordem da Cloudflare: só se assina o que já está ligado e mandando.
    esperar_pacotes(sfu, &mut [&mut a, &mut b], &sessao_a, "voz-de-a").await;
    let voz_em_b = assinar(sfu, &mut b, &sessao_b, &sessao_a, "voz-de-a").await;

    Conversa {
        a,
        b,
        sessao_a,
        sessao_b,
        voz_em_a,
        voz_em_b,
    }
}

/// Gira os membros até o SFU ter recebido pacotes da faixa `nome` da sessão
/// `sessao`: antes disso, a Cloudflare recusa a assinatura (e a sessão de
/// quem tentou fica presa).
async fn esperar_pacotes(sfu: &SfuDeTeste, membros: &mut [&mut Membro], sessao: &str, nome: &str) {
    assert!(
        girar_ate(membros, Duration::from_secs(15), |_| sfu
            .faixa_tem_pacotes(sessao, nome))
        .await,
        "a faixa «{nome}» não mandou pacotes ao SFU"
    );
}

/// B assina a faixa `nome` da sessão `de`: o SFU oferece, B responde pelo
/// `renegotiate`. Devolve o mid da faixa em B.
async fn assinar(sfu: &SfuDeTeste, b: &mut Membro, sessao_b: &str, de: &str, nome: &str) -> Mid {
    let (codigo, corpo) = pedir(
        sfu,
        "POST",
        &format!("sessions/{sessao_b}/tracks/new"),
        Some(&json!({"tracks": [
            {"location": "remote", "sessionId": de, "trackName": nome}
        ]})),
    )
    .await;
    assert_eq!(codigo, 200, "{corpo}");
    assert_eq!(corpo["requiresImmediateRenegotiation"], true, "{corpo}");
    assert_eq!(corpo["tracks"][0]["trackName"], nome);
    assert_eq!(corpo["tracks"][0]["sessionId"], de);
    let mid = Mid::from(corpo["tracks"][0]["mid"].as_str().unwrap());
    let resposta = b.responder(&corpo["sessionDescription"]);
    let (codigo, corpo) = pedir(
        sfu,
        "PUT",
        &format!("sessions/{sessao_b}/renegotiate"),
        Some(&json!({"sessionDescription": resposta})),
    )
    .await;
    assert_eq!(codigo, 200, "{corpo}");
    assert!(corpo.get("errorCode").is_none(), "{corpo}");
    mid
}

/// A acrescenta o vídeo (uma oferta nova na mesma sessão: a renegociação de
/// quem publica) e B o assina (a segunda renegociação, puxada pelo SFU).
/// Devolve o mid do vídeo em A e em B.
async fn acrescentar_o_video(sfu: &SfuDeTeste, c: &mut Conversa) -> (Mid, Mid) {
    let (oferta, mids) = c.a.oferecer(&[MediaKind::Video]);
    let video_em_a = mids[0];
    let (codigo, corpo) = pedir(
        sfu,
        "POST",
        &format!("sessions/{}/tracks/new", c.sessao_a),
        Some(&json!({
            "sessionDescription": oferta,
            "tracks": [{"location": "local", "mid": video_em_a.to_string(), "trackName": "tela-de-a"}]
        })),
    )
    .await;
    assert_eq!(codigo, 200, "{corpo}");
    assert_eq!(corpo["requiresImmediateRenegotiation"], false, "{corpo}");
    c.a.aceitar_resposta(&corpo["sessionDescription"]);
    c.a.publicar(video_em_a, MediaKind::Video);
    esperar_pacotes(sfu, &mut [&mut c.a, &mut c.b], &c.sessao_a, "tela-de-a").await;
    let video_em_b = assinar(sfu, &mut c.b, &c.sessao_b, &c.sessao_a, "tela-de-a").await;
    (video_em_a, video_em_b)
}

// --------------------------------------------------------------------------
// os testes
// --------------------------------------------------------------------------

#[tokio::test]
async fn publica_e_assina_voz_e_video_com_renegociacao() {
    rastro();
    let sfu = SfuDeTeste::subir().await;
    let mut c = montar_a_voz(&sfu).await;

    // A voz passa de A para B.
    let (a, b) = (&mut c.a, &mut c.b);
    let voz_em_b = c.voz_em_b;
    assert!(
        girar_ate(&mut [a, b], Duration::from_secs(15), |m| m[1]
            .recebidos(voz_em_b)
            >= 5)
        .await,
        "a voz de A não chegou a B pelo SFU"
    );

    let (video_em_a, video_em_b) = acrescentar_o_video(&sfu, &mut c).await;
    assert_ne!(video_em_b, c.voz_em_b);

    let (a, b) = (&mut c.a, &mut c.b);
    assert!(
        girar_ate(&mut [a, b], Duration::from_secs(15), |m| {
            m[1].recebidos(video_em_b) >= 3 && m[1].recebidos(voz_em_b) >= 10
        })
        .await,
        "o vídeo de A não chegou a B pelo SFU (voz {}, vídeo {})",
        c.b.recebidos(voz_em_b),
        c.b.recebidos(video_em_b)
    );

    // O que chegou é o que saiu: a voz inteira, o vídeo inteiro (3000 bytes
    // em vários pacotes), cada um no seu mid.
    let voz = &c.b.recebido[&voz_em_b];
    assert!(
        voz.iter().all(|q| q.len() == 80 && q[0] == 0xFC),
        "voz estranha"
    );
    assert!(voz.iter().all(|q| contem(q, b"quadro-")));
    let video = &c.b.recebido[&video_em_b];
    assert!(
        video
            .iter()
            .any(|q| q.len() == 3000 && q.ends_with(&[0xAB; 16]) && contem(q, b"quadro-")),
        "nenhum quadro de vídeo inteiro chegou"
    );

    // O pedido de quadro-chave de B chega a quem transmite (A), no mid dele,
    // mas não todo: como a Cloudflare, o SFU repassa só uma fração. B repete o
    // pedido, como quem assiste repete.
    let fim = Instant::now() + Duration::from_secs(10);
    while !c.a.pedidos_de_quadro.contains(&video_em_a) && Instant::now() < fim {
        c.b.rtc
            .writer(video_em_b)
            .unwrap()
            .request_keyframe(None, KeyframeRequestKind::Pli)
            .unwrap();
        let (a, b) = (&mut c.a, &mut c.b);
        girar_por(&mut [a, b], Duration::from_millis(60)).await;
    }
    assert!(
        c.a.pedidos_de_quadro.contains(&video_em_a),
        "nenhum pedido de quadro-chave de B chegou a A"
    );
    let pli = sfu.pedidos_de_quadro();
    assert!(
        pli.repassados >= 1 && pli.recebidos > pli.repassados,
        "{pli:?}"
    );

    // O retrato das duas sessões, como a Cloudflare o dá.
    let (codigo, corpo) = pedir(&sfu, "GET", &format!("sessions/{}", c.sessao_a), None).await;
    assert_eq!(codigo, 200, "{corpo}");
    let faixas = corpo["tracks"].as_array().unwrap();
    assert_eq!(faixas.len(), 2, "{corpo}");
    for faixa in faixas {
        assert_eq!(faixa["location"], "local");
        assert_eq!(faixa["status"], "active");
    }
    assert!(faixas
        .iter()
        .any(|f| f["trackName"] == "voz-de-a" && f["mid"] == c.voz_em_a.to_string()));
    assert!(faixas
        .iter()
        .any(|f| f["trackName"] == "tela-de-a" && f["mid"] == video_em_a.to_string()));
    let (codigo, corpo) = pedir(&sfu, "GET", &format!("sessions/{}", c.sessao_b), None).await;
    assert_eq!(codigo, 200, "{corpo}");
    let faixas = corpo["tracks"].as_array().unwrap();
    assert_eq!(faixas.len(), 2, "{corpo}");
    for faixa in faixas {
        assert_eq!(faixa["location"], "remote");
        assert_eq!(faixa["sessionId"], c.sessao_a.as_str());
    }

    // O que o SFU viu: as cargas RTP (aqui em claro, porque A não cifrou) e o
    // que ele entregou.
    let cargas = sfu.cargas_vistas();
    assert!(
        cargas.iter().any(|c| contem(c, b"quadro-")),
        "o SFU não guardou as cargas"
    );
    assert!(cargas.iter().all(|c| !c.is_empty()));
    // Um quadro de voz cabe num pacote: a carga que o SFU viu é, byte a byte,
    // o quadro que chegou a B. O SFU repassa sem tocar no que leva.
    let ultimo_de_voz = c.b.recebido[&voz_em_b].last().unwrap();
    assert!(
        cargas.contains(ultimo_de_voz),
        "a voz que chegou não é a que passou"
    );
    assert!(
        sfu.bytes_entregues() > 3000 * 3,
        "{}",
        sfu.bytes_entregues()
    );
}

#[tokio::test]
async fn segredo_errado_e_401_e_o_que_nao_existe_e_404() {
    rastro();
    let sfu = SfuDeTeste::subir().await;
    assert!(sfu.url().starts_with("http://127.0.0.1:"), "{}", sfu.url());
    assert!(sfu.url().ends_with("/v1"), "{}", sfu.url());
    assert!(!sfu.app_id().is_empty());
    assert!(sfu.segredo().len() >= 32);

    let caminho = do_app(&sfu, "sessions/new");
    let (codigo, corpo) = http(&sfu, "POST", &caminho, Some("segredo-errado"), None).await;
    assert_eq!(codigo, 401, "{corpo}");
    assert!(corpo["errorCode"].is_string(), "{corpo}");
    let (codigo, _) = http(&sfu, "POST", &caminho, None, None).await;
    assert_eq!(codigo, 401);

    // O segredo certo, num app que não é o dele.
    let (codigo, _) = http(
        &sfu,
        "POST",
        "/apps/outro-app/sessions/new",
        Some(sfu.segredo()),
        None,
    )
    .await;
    assert_eq!(codigo, 404);

    // Uma sessão que não existe.
    let (codigo, corpo) = pedir(&sfu, "GET", "sessions/nao-existe", None).await;
    assert_eq!(codigo, 404, "{corpo}");
    assert!(corpo["errorCode"].is_string(), "{corpo}");

    // Uma faixa remota que ninguém publicou: o erro vem na faixa.
    let (codigo, corpo) = pedir(&sfu, "POST", "sessions/new", None).await;
    assert_eq!(codigo, 201);
    let sessao = corpo["sessionId"].as_str().unwrap().to_owned();
    let (codigo, corpo) = pedir(
        &sfu,
        "POST",
        &format!("sessions/{sessao}/tracks/new"),
        Some(&json!({"tracks": [
            {"location": "remote", "sessionId": "ninguem", "trackName": "nada"}
        ]})),
    )
    .await;
    assert_eq!(codigo, 200, "{corpo}");
    assert_eq!(
        corpo["tracks"][0]["errorCode"], "not_found_track_error",
        "{corpo}"
    );

    // Um corpo que não é JSON (numa sessão nova: a da assinatura recusada
    // ficou presa).
    let (_, corpo) = pedir(&sfu, "POST", "sessions/new", None).await;
    let sessao = corpo["sessionId"].as_str().unwrap().to_owned();
    let (codigo, _) = http(
        &sfu,
        "POST",
        &do_app(&sfu, &format!("sessions/{sessao}/tracks/new")),
        Some(sfu.segredo()),
        Some(&json!("isto não é um pedido de faixas")),
    )
    .await;
    assert_eq!(codigo, 400);

    // Nada disso chegou a repassar.
    assert_eq!(sfu.bytes_entregues(), 0);
    assert!(sfu.cargas_vistas().is_empty());
}

#[tokio::test]
async fn derrubar_corta_a_api_e_o_repasse() {
    rastro();
    let sfu = SfuDeTeste::subir().await;
    let mut c = montar_a_voz(&sfu).await;
    let voz_em_b = c.voz_em_b;
    let (a, b) = (&mut c.a, &mut c.b);
    assert!(
        girar_ate(&mut [a, b], Duration::from_secs(15), |m| m[1]
            .recebidos(voz_em_b)
            >= 5)
        .await,
        "a voz não chegou antes de derrubar"
    );

    sfu.derrubar();

    let (codigo, _) = pedir(&sfu, "POST", "sessions/new", None).await;
    assert_eq!(codigo, 503);
    let (codigo, _) = pedir(&sfu, "GET", &format!("sessions/{}", c.sessao_a), None).await;
    assert_eq!(codigo, 503);

    // O que já estava no caminho em loopback chega em menos de 100 ms; depois,
    // nada.
    let (a, b) = (&mut c.a, &mut c.b);
    girar_por(&mut [a, b], Duration::from_millis(100)).await;
    let antes = c.b.recebidos(voz_em_b);
    let entregues = sfu.bytes_entregues();
    let (a, b) = (&mut c.a, &mut c.b);
    girar_por(&mut [a, b], Duration::from_secs(1)).await;
    assert_eq!(
        c.b.recebidos(voz_em_b),
        antes,
        "o SFU derrubado continuou repassando"
    );
    assert_eq!(sfu.bytes_entregues(), entregues);
}

#[tokio::test]
async fn fechar_a_faixa_assinada_e_a_publicada() {
    rastro();
    let sfu = SfuDeTeste::subir().await;
    let mut c = montar_a_voz(&sfu).await;
    let voz_em_b = c.voz_em_b;
    let (a, b) = (&mut c.a, &mut c.b);
    assert!(
        girar_ate(&mut [a, b], Duration::from_secs(15), |m| m[1]
            .recebidos(voz_em_b)
            >= 5)
        .await,
        "a voz não chegou"
    );

    // Uma terceira pessoa, C, também assina a voz de A.
    let mut d = Membro::novo().await;
    let (codigo, corpo) = pedir(&sfu, "POST", "sessions/new", None).await;
    assert_eq!(codigo, 201);
    let sessao_d = corpo["sessionId"].as_str().unwrap().to_owned();
    let voz_em_d = assinar(&sfu, &mut d, &sessao_d, &c.sessao_a, "voz-de-a").await;
    let (a, b) = (&mut c.a, &mut c.b);
    assert!(
        girar_ate(&mut [a, b, &mut d], Duration::from_secs(15), |m| {
            m[2].recebidos(voz_em_d) >= 5
        })
        .await,
        "a voz não chegou à terceira pessoa"
    );

    // B também assina a tela de A, para continuar com uma mídia viva depois
    // de fechar a voz. (Uma oferta com **todas** as mídias paradas sai do
    // str0m sem `a=group`, e o str0m do outro lado a recusa: é limite dele,
    // não da API.)
    let (_, video_em_b) = acrescentar_o_video(&sfu, &mut c).await;

    // B deixa de assinar a voz: o SFU oferece a faixa parada, B responde.
    let (codigo, corpo) = pedir(
        &sfu,
        "PUT",
        &format!("sessions/{}/tracks/close", c.sessao_b),
        Some(&json!({"tracks": [{"mid": voz_em_b.to_string()}], "force": false})),
    )
    .await;
    assert_eq!(codigo, 200, "{corpo}");
    assert_eq!(corpo["requiresImmediateRenegotiation"], true, "{corpo}");
    assert_eq!(corpo["tracks"][0]["mid"], voz_em_b.to_string());
    let resposta = c.b.responder(&corpo["sessionDescription"]);
    let (codigo, corpo) = pedir(
        &sfu,
        "PUT",
        &format!("sessions/{}/renegotiate", c.sessao_b),
        Some(&json!({"sessionDescription": resposta})),
    )
    .await;
    assert_eq!(codigo, 200, "{corpo}");

    let (a, b) = (&mut c.a, &mut c.b);
    girar_por(&mut [a, b, &mut d], Duration::from_millis(100)).await;
    let em_b = c.b.recebidos(voz_em_b);
    let video_em_b_antes = c.b.recebidos(video_em_b);
    let em_d = d.recebidos(voz_em_d);
    let (a, b) = (&mut c.a, &mut c.b);
    girar_por(&mut [a, b, &mut d], Duration::from_millis(500)).await;
    assert_eq!(
        c.b.recebidos(voz_em_b),
        em_b,
        "B fechou e continuou recebendo"
    );
    assert!(
        c.b.recebidos(video_em_b) > video_em_b_antes + 5,
        "fechar a voz em B cortou a tela em B"
    );
    assert!(
        d.recebidos(voz_em_d) > em_d + 5,
        "fechar em B cortou a terceira pessoa"
    );
    let (_, corpo) = pedir(&sfu, "GET", &format!("sessions/{}", c.sessao_b), None).await;
    let faixas = corpo["tracks"].as_array().unwrap();
    assert_eq!(faixas.len(), 1, "{corpo}");
    assert_eq!(faixas[0]["trackName"], "tela-de-a", "{corpo}");

    // Quem hospeda fecha a faixa **publicada** de A à força (a moderação: ele
    // não tem como pedir uma oferta a A). Ninguém mais recebe a voz de A.
    let (codigo, corpo) = pedir(
        &sfu,
        "PUT",
        &format!("sessions/{}/tracks/close", c.sessao_a),
        Some(&json!({"tracks": [{"mid": c.voz_em_a.to_string()}], "force": true})),
    )
    .await;
    assert_eq!(codigo, 200, "{corpo}");
    assert!(corpo.get("sessionDescription").is_none(), "{corpo}");
    assert_eq!(corpo["requiresImmediateRenegotiation"], false, "{corpo}");

    let (a, b) = (&mut c.a, &mut c.b);
    girar_por(&mut [a, b, &mut d], Duration::from_millis(100)).await;
    let em_d = d.recebidos(voz_em_d);
    let (a, b) = (&mut c.a, &mut c.b);
    girar_por(&mut [a, b, &mut d], Duration::from_millis(500)).await;
    assert_eq!(
        d.recebidos(voz_em_d),
        em_d,
        "a faixa fechada à força continuou passando"
    );
    let (_, corpo) = pedir(&sfu, "GET", &format!("sessions/{}", c.sessao_a), None).await;
    let faixas = corpo["tracks"].as_array().unwrap();
    assert_eq!(faixas.len(), 1, "{corpo}");
    assert_eq!(faixas[0]["trackName"], "tela-de-a", "{corpo}");
    // Quem assinava a faixa fechada a vê inativa.
    let (_, corpo) = pedir(&sfu, "GET", &format!("sessions/{sessao_d}"), None).await;
    assert_eq!(corpo["tracks"][0]["status"], "inactive", "{corpo}");

    // Fechar de novo o que já está fechado é erro na faixa, não no pedido.
    let (codigo, corpo) = pedir(
        &sfu,
        "PUT",
        &format!("sessions/{}/tracks/close", c.sessao_a),
        Some(&json!({"tracks": [{"mid": c.voz_em_a.to_string()}], "force": true})),
    )
    .await;
    assert_eq!(codigo, 200, "{corpo}");
    assert!(corpo["tracks"][0]["errorCode"].is_string(), "{corpo}");
}

// --------------------------------------------------------------------------
// a Cloudflare como ela é: os achados da prova (N1, 02/12/2026), um por teste
// --------------------------------------------------------------------------

/// As linhas `a=candidate` de um SDP.
fn candidatos(sdp: &str) -> Vec<&str> {
    sdp.lines()
        .filter(|l| l.starts_with("a=candidate"))
        .collect()
}

/// A abre uma sessão com a oferta da voz e dá nome à faixa, sem girar (ainda
/// não ligou). Devolve a sessão e o mid.
async fn publicar_a_voz(sfu: &SfuDeTeste, a: &mut Membro, nome: &str) -> (String, Mid, Value) {
    let (oferta, mids) = a.oferecer(&[MediaKind::Audio]);
    let (codigo, corpo) = pedir(
        sfu,
        "POST",
        "sessions/new",
        Some(&json!({"sessionDescription": oferta})),
    )
    .await;
    assert_eq!(codigo, 201, "{corpo}");
    let sessao = corpo["sessionId"].as_str().unwrap().to_owned();
    let resposta = corpo["sessionDescription"].clone();
    a.aceitar_resposta(&resposta);
    let (codigo, corpo) = pedir(
        sfu,
        "POST",
        &format!("sessions/{sessao}/tracks/new"),
        Some(&json!({"tracks": [
            {"location": "local", "mid": mids[0].to_string(), "trackName": nome}
        ]})),
    )
    .await;
    assert_eq!(codigo, 200, "{corpo}");
    (sessao, mids[0], resposta)
}

/// Uma sessão nova, sem oferta, que tenta assinar `nome` de `de`.
async fn tentar_assinar(sfu: &SfuDeTeste, de: &str, nome: &str) -> (String, u16, Value) {
    let (_, corpo) = pedir(sfu, "POST", "sessions/new", None).await;
    let sessao = corpo["sessionId"].as_str().unwrap().to_owned();
    let (codigo, corpo) = pedir(
        sfu,
        "POST",
        &format!("sessions/{sessao}/tracks/new"),
        Some(&json!({"tracks": [
            {"location": "remote", "sessionId": de, "trackName": nome}
        ]})),
    )
    .await;
    (sessao, codigo, corpo)
}

/// Achado 1 e 7: o SFU responde como a Cloudflare, ICE-lite e com os
/// candidatos em `typ host ufrag <u> generation 0`, que o str0m 0.24.1 não lê.
/// Sem reescrever, quem publica nunca liga; reescrevendo, liga.
#[tokio::test]
async fn os_candidatos_vem_no_formato_da_cloudflare_e_o_str0m_cru_nao_liga() {
    rastro();
    let sfu = SfuDeTeste::subir().await;

    let mut cru = Membro::novo().await;
    cru.normalizar = false;
    let (_, _, resposta) = publicar_a_voz(&sfu, &mut cru, "cru").await;
    let sdp = resposta["sdp"].as_str().unwrap();
    assert!(sdp.contains("a=ice-lite"), "{sdp}");
    let ufrag = sdp
        .lines()
        .find_map(|l| l.strip_prefix("a=ice-ufrag:"))
        .expect("o ufrag do SFU");
    let linhas = candidatos(sdp);
    assert!(!linhas.is_empty(), "{sdp}");
    for linha in &linhas {
        assert!(
            linha.ends_with(&format!(" typ host ufrag {ufrag} generation 0")),
            "{linha}"
        );
    }
    // A reescrita põe na ordem do str0m e não perde nada.
    let normalizado = candidatos_para_o_str0m(sdp);
    for linha in candidatos(&normalizado) {
        assert!(
            linha.ends_with(&format!(" typ host generation 0 ufrag {ufrag}")),
            "{linha}"
        );
    }
    assert!(
        !girar_ate(&mut [&mut cru], Duration::from_secs(3), |m| m[0].conectado).await,
        "o str0m ligou sem ler os candidatos: o SFU não é ICE-lite?"
    );

    let mut normal = Membro::novo().await;
    publicar_a_voz(&sfu, &mut normal, "normal").await;
    assert!(
        girar_ate(&mut [&mut normal], Duration::from_secs(10), |m| m[0]
            .conectado)
        .await,
        "com os candidatos reescritos, quem publica não ligou"
    );
}

/// Achado 2: os candidatos da Cloudflare são só IPv4. Quem só tem IPv6 não
/// forma par com nenhum, e não liga.
#[tokio::test]
async fn so_ipv4_quem_so_tem_ipv6_nao_liga() {
    rastro();
    let sfu = SfuDeTeste::subir().await;
    let Ok(socket) = std::net::UdpSocket::bind("[::1]:0") else {
        eprintln!("sem IPv6 de loopback nesta máquina: o teste não se aplica");
        return;
    };
    drop(socket);
    let mut v6 = Membro::novo_em("[::1]:0".parse().unwrap()).await;
    let (_, _, resposta) = publicar_a_voz(&sfu, &mut v6, "v6").await;
    for linha in candidatos(resposta["sdp"].as_str().unwrap()) {
        let endereco: std::net::IpAddr = linha.split(' ').nth(4).unwrap().parse().unwrap();
        assert!(endereco.is_ipv4(), "{linha}");
    }
    assert!(
        !girar_ate(&mut [&mut v6], Duration::from_secs(3), |m| m[0].conectado).await,
        "um membro só IPv6 ligou ao SFU"
    );
}

/// Achados 3 e 4: com quem publica ainda ligando, a assinatura é recusada com
/// `not_found_track_error`; ligado e sem mandar, com `empty_track_error`. Os
/// dois com 200 e o erro dentro da faixa. A sessão que tentou fica presa (406
/// em tudo depois); a seguinte, numa sessão nova, passa.
#[tokio::test]
async fn so_se_assina_o_que_ja_manda_e_a_sessao_recusada_fica_presa() {
    rastro();
    let sfu = SfuDeTeste::subir().await;
    let mut a = Membro::novo().await;
    let mut b = Membro::novo().await;
    let (sessao_a, voz_em_a, _) = publicar_a_voz(&sfu, &mut a, "voz-de-a").await;

    // Quem publica ainda não ligou.
    let (presa, codigo, corpo) = tentar_assinar(&sfu, &sessao_a, "voz-de-a").await;
    assert_eq!(codigo, 200, "{corpo}");
    assert_eq!(
        corpo["tracks"][0]["errorCode"], "not_found_track_error",
        "{corpo}"
    );
    assert!(
        corpo["tracks"][0]["errorDescription"].is_string(),
        "{corpo}"
    );
    assert!(corpo["tracks"][0].get("mid").is_none(), "{corpo}");
    assert!(corpo.get("sessionDescription").is_none(), "{corpo}");
    assert!(!sfu.faixa_tem_pacotes(&sessao_a, "voz-de-a"));

    // A sessão recusada não serve mais: nem para assinar, nem para renegociar.
    let (codigo, corpo) = pedir(
        &sfu,
        "POST",
        &format!("sessions/{presa}/tracks/new"),
        Some(&json!({"tracks": [
            {"location": "remote", "sessionId": sessao_a, "trackName": "voz-de-a"}
        ]})),
    )
    .await;
    assert_eq!(codigo, 406, "{corpo}");
    assert_eq!(corpo["errorCode"], "invalid_session_description", "{corpo}");
    let (codigo, corpo) = pedir(
        &sfu,
        "PUT",
        &format!("sessions/{presa}/renegotiate"),
        Some(&json!({"sessionDescription": {"type": "answer", "sdp": "v=0\r\n"}})),
    )
    .await;
    assert_eq!(codigo, 406, "{corpo}");

    // Ligado, ainda sem mandar.
    assert!(
        girar_ate(&mut [&mut a], Duration::from_secs(10), |m| m[0].conectado).await,
        "A não ligou"
    );
    let (_, codigo, corpo) = tentar_assinar(&sfu, &sessao_a, "voz-de-a").await;
    assert_eq!(codigo, 200, "{corpo}");
    assert_eq!(
        corpo["tracks"][0]["errorCode"], "empty_track_error",
        "{corpo}"
    );

    // Mandando: passa, numa sessão nova, e a voz chega.
    a.publicar(voz_em_a, MediaKind::Audio);
    esperar_pacotes(&sfu, &mut [&mut a], &sessao_a, "voz-de-a").await;
    let (_, corpo) = pedir(&sfu, "POST", "sessions/new", None).await;
    let sessao_b = corpo["sessionId"].as_str().unwrap().to_owned();
    let voz_em_b = assinar(&sfu, &mut b, &sessao_b, &sessao_a, "voz-de-a").await;
    assert!(
        girar_ate(&mut [&mut a, &mut b], Duration::from_secs(10), |m| m[1]
            .recebidos(voz_em_b)
            >= 5)
        .await,
        "a voz não chegou depois da assinatura certa"
    );
}

/// Achado 5: o `tracks/new` de assinatura pode demorar (na Cloudflare, mais
/// de 5 s com quem publica ligando). A demora é configurável, só na
/// assinatura.
#[tokio::test]
async fn a_demora_da_assinatura_e_configuravel_e_so_dela() {
    rastro();
    let demora = Duration::from_millis(700);
    let sfu = SfuDeTeste::subir_com(Configuracao {
        demora_da_assinatura: demora,
        ..Configuracao::default()
    })
    .await;
    let comeco = Instant::now();
    let (codigo, corpo) = pedir(&sfu, "POST", "sessions/new", None).await;
    assert_eq!(codigo, 201, "{corpo}");
    assert!(comeco.elapsed() < demora, "abrir a sessão também demorou");
    let comeco = Instant::now();
    let (_, codigo, corpo) = tentar_assinar(&sfu, "ninguem", "nada").await;
    assert_eq!(codigo, 200, "{corpo}");
    assert!(comeco.elapsed() >= demora, "{:?}", comeco.elapsed());
    assert_eq!(Configuracao::default().demora_da_assinatura, Duration::ZERO);
}

/// Achado 6: o `tracks/close` responde 425 enquanto a conexão da sessão ainda
/// não ligou; depois, 200.
#[tokio::test]
async fn fechar_antes_de_ligar_e_425() {
    rastro();
    let sfu = SfuDeTeste::subir().await;
    let mut a = Membro::novo().await;
    let (sessao_a, voz_em_a, _) = publicar_a_voz(&sfu, &mut a, "voz-de-a").await;
    let fechar = json!({"tracks": [{"mid": voz_em_a.to_string()}], "force": true});
    let caminho = format!("sessions/{sessao_a}/tracks/close");
    let (codigo, corpo) = pedir(&sfu, "PUT", &caminho, Some(&fechar)).await;
    assert_eq!(codigo, 425, "{corpo}");
    assert_eq!(corpo["errorCode"], "session_error", "{corpo}");
    // O 425 não fechou nada.
    let (_, corpo) = pedir(&sfu, "GET", &format!("sessions/{sessao_a}"), None).await;
    assert_eq!(corpo["tracks"].as_array().unwrap().len(), 1, "{corpo}");

    assert!(
        girar_ate(&mut [&mut a], Duration::from_secs(10), |m| m[0].conectado).await,
        "A não ligou"
    );
    let (codigo, corpo) = pedir(&sfu, "PUT", &caminho, Some(&fechar)).await;
    assert_eq!(codigo, 200, "{corpo}");
}

/// O filtro de PLI: a Cloudflare repassa só uma parte dos pedidos de
/// quadro-chave de quem assina (24% medidos na rodada 1). O SFU repassa a
/// fração configurada, contada de forma exata (sem sorteio).
#[tokio::test]
async fn o_pli_passa_so_na_fracao_configurada() {
    rastro();
    assert!((FRACAO_DE_PLI_DA_CLOUDFLARE - 0.24).abs() < 1e-9);
    assert!((Configuracao::default().fracao_de_pli - FRACAO_DE_PLI_DA_CLOUDFLARE).abs() < 1e-9);
    for fracao in [0.25, 1.0, 0.0] {
        let sfu = SfuDeTeste::subir_com(Configuracao {
            fracao_de_pli: fracao,
            ..Configuracao::default()
        })
        .await;
        let mut c = montar_a_voz(&sfu).await;
        let (video_em_a, video_em_b) = acrescentar_o_video(&sfu, &mut c).await;
        let (a, b) = (&mut c.a, &mut c.b);
        assert!(
            girar_ate(&mut [a, b], Duration::from_secs(10), |m| m[1]
                .recebidos(video_em_b)
                >= 3)
            .await,
            "o vídeo não chegou"
        );
        // Um pedido por vez, esperando o SFU contá-lo antes do próximo.
        for _ in 0..12 {
            let antes = sfu.pedidos_de_quadro().recebidos;
            c.b.rtc
                .writer(video_em_b)
                .unwrap()
                .request_keyframe(None, KeyframeRequestKind::Pli)
                .unwrap();
            let (a, b) = (&mut c.a, &mut c.b);
            assert!(
                girar_ate(&mut [a, b], Duration::from_secs(5), |_| sfu
                    .pedidos_de_quadro()
                    .recebidos
                    > antes)
                .await,
                "o PLI de B não chegou ao SFU"
            );
        }
        let (a, b) = (&mut c.a, &mut c.b);
        girar_por(&mut [a, b], Duration::from_millis(300)).await;
        let pli = sfu.pedidos_de_quadro();
        let esperado = (pli.recebidos as f64 * fracao + 1e-9).floor() as u64;
        assert_eq!(pli.repassados, esperado, "fração {fracao}: {pli:?}");
        let em_a =
            c.a.pedidos_de_quadro
                .iter()
                .filter(|m| **m == video_em_a)
                .count() as u64;
        assert!(
            em_a <= pli.repassados,
            "fração {fracao}: {em_a} em A, {pli:?}"
        );
        if fracao == 0.0 {
            assert_eq!(em_a, 0);
        } else {
            assert!(em_a >= 1, "fração {fracao}: nenhum chegou a A");
        }
    }
}
