//! **A conexão com a nuvem** (`seele_enlace::nuvem`, N6 da voz e a tela pela
//! nuvem) contra o SFU de teste: duas [`ConexaoDaNuvem`], uma publica voz e
//! vídeo e a outra assina, pela mesma API HTTPS que quem hospeda fala com a
//! Cloudflare. O HTTP aqui faz o papel de quem hospeda.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    missing_docs,
    unreachable_pub
)]

use std::sync::Arc;
use std::time::Duration;

use seele_enlace::nuvem::{ConexaoDaNuvem, ErroDaNuvem, EventoDaNuvem};
use seele_enlace::teste::sfu::{Configuracao, SfuDeTeste};
use seele_enlace::Trilha;
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpStream;

/// Um pedido HTTP/1.1 ao SFU de teste, com o segredo dele. `resto` vem depois
/// de `/apps/{app}/`.
async fn pedir(sfu: &SfuDeTeste, metodo: &str, resto: &str, corpo: Option<&Value>) -> (u16, Value) {
    let url = format!("{}/apps/{}/{resto}", sfu.url(), sfu.app_id());
    let sem_esquema = url.strip_prefix("http://").unwrap();
    let (hospedeiro, alvo) = sem_esquema.split_at(sem_esquema.find('/').unwrap());
    let corpo = corpo
        .map(|c| serde_json::to_vec(c).unwrap())
        .unwrap_or_default();
    let pedido = format!(
        "{metodo} {alvo} HTTP/1.1\r\nHost: {hospedeiro}\r\nConnection: close\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\n\
         Authorization: Bearer {}\r\n\r\n",
        corpo.len(),
        sfu.segredo()
    );
    let mut conexao = TcpStream::connect(hospedeiro).await.unwrap();
    conexao.write_all(pedido.as_bytes()).await.unwrap();
    conexao.write_all(&corpo).await.unwrap();
    let mut resposta = Vec::new();
    tokio::time::timeout(Duration::from_secs(20), conexao.read_to_end(&mut resposta))
        .await
        .expect("o SFU de teste não respondeu")
        .unwrap();
    let texto = String::from_utf8(resposta).unwrap();
    let (cabeca, corpo) = texto.split_once("\r\n\r\n").unwrap();
    let codigo: u16 = cabeca.split(' ').nth(1).unwrap().parse().unwrap();
    let json = if corpo.trim().is_empty() {
        Value::Null
    } else {
        serde_json::from_str(corpo).unwrap()
    };
    (codigo, json)
}

/// Um quadro H.264 de mentira em Annex B: um SPS, um PPS e uma fatia IDR com
/// a marca (só ASCII sem zero, para nunca formar um começo de NAL).
fn quadro_de_video(numero: u32) -> Arc<[u8]> {
    let mut q = vec![0, 0, 0, 1, 0x67, 0x42, 0xC0, 0x1F, 0x8C, 0x8D, 0x40, 0x50];
    q.extend([0, 0, 0, 1, 0x68, 0xCE, 0x3C, 0x80]);
    q.extend([0, 0, 0, 1, 0x65, 0x88, 0x84]);
    q.extend(format!("video-{numero:08}").bytes());
    q.extend(std::iter::repeat_n(b'x', 3000));
    q.into()
}

fn quadro_de_voz(numero: u32) -> Arc<[u8]> {
    let mut q = vec![0xFC];
    q.extend(format!("voz-{numero:08}").bytes());
    q.into()
}

/// A abertura do produto (o `NuvemAbrir`): a sessão nasce com a oferta de
/// abertura da conexão, e a resposta volta a ela.
async fn abrir_com_oferta(sfu: &SfuDeTeste, conexao: &ConexaoDaNuvem) -> String {
    let oferta = conexao.remetente().abrir().await.unwrap();
    let (codigo, corpo) = pedir(
        sfu,
        "POST",
        "sessions/new",
        Some(&json!({"sessionDescription": {"type": "offer", "sdp": oferta}})),
    )
    .await;
    assert_eq!(codigo, 201, "{corpo}");
    conexao
        .remetente()
        .aceitar_resposta(corpo["sessionDescription"]["sdp"].as_str().unwrap())
        .await
        .unwrap();
    corpo["sessionId"].as_str().unwrap().to_owned()
}

/// Quem publica: uma conexão que oferece voz e vídeo; a sessão dela na nuvem
/// recebe a oferta com as faixas nomeadas, e a resposta volta à conexão.
struct Publicado {
    conexao: ConexaoDaNuvem,
    sessao: String,
    mid_da_voz: String,
    mid_do_video: String,
}

async fn publicar(sfu: &SfuDeTeste) -> Publicado {
    let conexao = ConexaoDaNuvem::abrir().await.unwrap();
    let r = conexao.remetente();
    let sessao = abrir_com_oferta(sfu, &conexao).await;
    let oferta = r.oferecer(&[Trilha::Som, Trilha::Video]).await.unwrap();
    assert_eq!(oferta.mids.len(), 2);
    // Uma negociação por vez.
    assert_eq!(
        r.oferecer(&[Trilha::Som]).await,
        Err(ErroDaNuvem::OfertaPendente)
    );
    let (codigo, corpo) = pedir(
        sfu,
        "POST",
        &format!("sessions/{sessao}/tracks/new"),
        Some(&json!({
            "sessionDescription": {"type": "offer", "sdp": oferta.sdp},
            "tracks": [
                {"location": "local", "mid": oferta.mids[0], "trackName": "voz"},
                {"location": "local", "mid": oferta.mids[1], "trackName": "tela"},
            ],
        })),
    )
    .await;
    assert_eq!(codigo, 200, "{corpo}");
    r.aceitar_resposta(corpo["sessionDescription"]["sdp"].as_str().unwrap())
        .await
        .unwrap();
    assert_eq!(r.aceitar_resposta("v=0").await, Err(ErroDaNuvem::SemOferta));
    Publicado {
        conexao,
        sessao,
        mid_da_voz: oferta.mids[0].clone(),
        mid_do_video: oferta.mids[1].clone(),
    }
}

/// Quem assina: uma sessão sem oferta que assina as faixas de `de`; a nuvem
/// oferece e a conexão responde. Devolve a conexão e os mids (voz, vídeo).
async fn assinar(sfu: &SfuDeTeste, de: &str) -> (ConexaoDaNuvem, String, String) {
    let conexao = ConexaoDaNuvem::abrir().await.unwrap();
    let sessao = abrir_com_oferta(sfu, &conexao).await;
    let (codigo, corpo) = pedir(
        sfu,
        "POST",
        &format!("sessions/{sessao}/tracks/new"),
        Some(&json!({"tracks": [
            {"location": "remote", "sessionId": de, "trackName": "voz"},
            {"location": "remote", "sessionId": de, "trackName": "tela"},
        ]})),
    )
    .await;
    assert_eq!(codigo, 200, "{corpo}");
    assert_eq!(corpo["requiresImmediateRenegotiation"], true, "{corpo}");
    let mid_da_voz = corpo["tracks"][0]["mid"].as_str().unwrap().to_owned();
    let mid_do_video = corpo["tracks"][1]["mid"].as_str().unwrap().to_owned();
    let resposta = conexao
        .remetente()
        .responder(corpo["sessionDescription"]["sdp"].as_str().unwrap())
        .await
        .unwrap();
    let (codigo, corpo) = pedir(
        sfu,
        "PUT",
        &format!("sessions/{sessao}/renegotiate"),
        Some(&json!({"sessionDescription": {"type": "answer", "sdp": resposta}})),
    )
    .await;
    assert_eq!(codigo, 200, "{corpo}");
    (conexao, mid_da_voz, mid_do_video)
}

/// Espera o `Ligou`, mandando quadros enquanto isso (a nuvem só deixa assinar
/// uma faixa que já tem pacotes).
async fn ligar_e_mandar(p: &mut Publicado, quadros: u32) {
    let r = p.conexao.remetente();
    let mut ligou = false;
    for n in 0..quadros {
        while let Ok(Some(evento)) =
            tokio::time::timeout(Duration::from_millis(1), p.conexao.receber()).await
        {
            ligou |= evento == EventoDaNuvem::Ligou;
        }
        if ligou {
            let _ = r.mandar(&p.mid_da_voz, u64::from(n) * 960, quadro_de_voz(n));
            let _ = r.mandar(&p.mid_do_video, u64::from(n) * 3000, quadro_de_video(n));
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(ligou, "quem publica não ligou com a nuvem");
}

/// A Cloudflare só deixa assinar uma faixa que já mandou pacotes.
async fn esperar_pacotes(sfu: &SfuDeTeste, p: &Publicado) {
    let ate = tokio::time::Instant::now() + Duration::from_secs(5);
    while !(sfu.faixa_tem_pacotes(&p.sessao, "voz") && sfu.faixa_tem_pacotes(&p.sessao, "tela")) {
        assert!(
            tokio::time::Instant::now() < ate,
            "as faixas não mandaram pacotes"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn publica_e_assina_voz_e_video_pela_conexao_da_nuvem() {
    // Todo PLI passa aqui: o filtro da Cloudflare tem o teste dele no app.
    let sfu = SfuDeTeste::subir_com(Configuracao {
        fracao_de_pli: 1.0,
        ..Configuracao::default()
    })
    .await;
    let mut a = publicar(&sfu).await;
    ligar_e_mandar(&mut a, 25).await;
    esperar_pacotes(&sfu, &a).await;
    let (mut b, voz_em_b, video_em_b) = assinar(&sfu, &a.sessao).await;
    let ra = a.conexao.remetente();
    let rb = b.remetente();

    // A segue mandando; B tem de receber os dois, inteiros, e pedir chave
    // pelo PLI chega a A.
    let mandar = tokio::spawn({
        let ra = ra.clone();
        let (voz, video) = (a.mid_da_voz.clone(), a.mid_do_video.clone());
        async move {
            for n in 100..400_u32 {
                let _ = ra.mandar(&voz, u64::from(n) * 960, quadro_de_voz(n));
                let _ = ra.mandar(&video, u64::from(n) * 3000, quadro_de_video(n));
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        }
    });
    let mut voz = 0;
    let mut video = 0;
    let mut ligou = false;
    let mut pediu = false;
    let mut ultima_da_voz: Option<u64> = None;
    let ate = tokio::time::Instant::now() + Duration::from_secs(5);
    while (voz < 10 || video < 10 || !ligou) && tokio::time::Instant::now() < ate {
        let Ok(Some(evento)) = tokio::time::timeout(Duration::from_millis(200), b.receber()).await
        else {
            continue;
        };
        match evento {
            EventoDaNuvem::Ligou => ligou = true,
            EventoDaNuvem::Quadro {
                mid,
                trilha,
                bytes,
                sequencia,
                ..
            } => {
                if mid == voz_em_b {
                    // Um pacote por quadro de voz: a sequência só anda.
                    assert!(ultima_da_voz.is_none_or(|u| sequencia > u), "{sequencia}");
                    ultima_da_voz = Some(sequencia);
                    assert_eq!(trilha, Trilha::Som);
                    assert!(bytes.windows(4).any(|j| j == b"voz-"));
                    voz += 1;
                } else if mid == video_em_b {
                    assert_eq!(trilha, Trilha::Video);
                    assert!(bytes.windows(6).any(|j| j == b"video-"));
                    assert!(bytes.len() > 3000);
                    video += 1;
                    if !pediu {
                        rb.pedir_chave(&video_em_b);
                        pediu = true;
                    }
                }
            }
            outro => panic!("{outro:?}"),
        }
    }
    assert!(
        ligou && voz >= 10 && video >= 10,
        "voz {voz}, vídeo {video}"
    );
    assert!(rb.ligada());
    assert!(rb.bytes_recebidos() > 30_000, "{}", rb.bytes_recebidos());
    assert!(ra.bytes_enviados() > 30_000, "{}", ra.bytes_enviados());

    // O PLI de B chega a A como pedido de chave do vídeo publicado.
    let ate = tokio::time::Instant::now() + Duration::from_secs(3);
    let mut chegou = false;
    while !chegou && tokio::time::Instant::now() < ate {
        if let Ok(Some(EventoDaNuvem::PediramChave { mid })) =
            tokio::time::timeout(Duration::from_millis(200), a.conexao.receber()).await
        {
            assert_eq!(mid, a.mid_do_video);
            chegou = true;
        }
    }
    assert!(chegou, "o PLI de quem assiste não chegou a quem publica");
    mandar.abort();
}

/// Largar a conexão desliga na hora: nada mais sai dela, e quem assiste para
/// de receber (a sessão velha nunca fica publicando — ponto de revisão 5).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn largar_a_conexao_para_de_publicar() {
    let sfu = SfuDeTeste::subir().await;
    let mut a = publicar(&sfu).await;
    ligar_e_mandar(&mut a, 25).await;
    esperar_pacotes(&sfu, &a).await;
    let (mut b, _, _) = assinar(&sfu, &a.sessao).await;
    let ra = a.conexao.remetente();
    let (voz, video) = (a.mid_da_voz.clone(), a.mid_do_video.clone());
    let mandar = tokio::spawn({
        let ra = ra.clone();
        async move {
            for n in 100..1000_u32 {
                let _ = ra.mandar(&voz, u64::from(n) * 960, quadro_de_voz(n));
                let _ = ra.mandar(&video, u64::from(n) * 3000, quadro_de_video(n));
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        }
    });
    // B recebe.
    let ate = tokio::time::Instant::now() + Duration::from_secs(5);
    let mut quadros = 0;
    while quadros < 5 && tokio::time::Instant::now() < ate {
        if let Ok(Some(EventoDaNuvem::Quadro { .. })) =
            tokio::time::timeout(Duration::from_millis(200), b.receber()).await
        {
            quadros += 1;
        }
    }
    assert!(quadros >= 5);

    drop(a);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(ra.acabou());
    assert_eq!(
        ra.mandar("0", 0, quadro_de_voz(0)),
        Err(seele_enlace::Recusa::Fechada)
    );
    let enviados = ra.bytes_enviados();
    // Esvazia o que já estava a caminho e confere que nada mais chega.
    while let Ok(Some(_)) = tokio::time::timeout(Duration::from_millis(300), b.receber()).await {}
    let depois = tokio::time::timeout(Duration::from_millis(800), async {
        loop {
            if let Some(EventoDaNuvem::Quadro { .. }) = b.receber().await {
                return true;
            }
        }
    })
    .await;
    assert!(depois.is_err(), "quem assiste continuou recebendo");
    assert_eq!(
        ra.bytes_enviados(),
        enviados,
        "a conexão largada mandou mais"
    );
    mandar.abort();
}

/// Uma oferta que não se lê, e uma acima do teto do fio 15, são recusadas sem
/// derrubar a conexão.
#[tokio::test]
async fn o_sdp_ruim_e_recusado_sem_derrubar() {
    let conexao = ConexaoDaNuvem::abrir().await.unwrap();
    let r = conexao.remetente();
    assert!(matches!(
        r.responder("isto não é sdp").await,
        Err(ErroDaNuvem::Sdp(_))
    ));
    let grande = "a".repeat(seele_enlace::nuvem::MAX_SDP + 1);
    assert_eq!(r.responder(&grande).await, Err(ErroDaNuvem::SdpGrande));
    assert_eq!(r.oferecer(&[]).await, Err(ErroDaNuvem::NadaAOferecer));
    assert!(r.oferecer(&[Trilha::Som]).await.is_ok());
    assert!(!r.acabou());
}

/// **A colisão** (ADR 0075, o «par educado»): com uma oferta de publicação
/// desta conexão esperando resposta, chega a oferta da nuvem (uma assinatura).
/// A conexão desfaz a dela, responde a da nuvem, e oferece de novo o que
/// estava na desfeita — e as duas coisas funcionam.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn na_colisao_a_conexao_desfaz_a_oferta_dela_e_oferece_de_novo() {
    let sfu = SfuDeTeste::subir().await;
    let mut a = publicar(&sfu).await;
    ligar_e_mandar(&mut a, 25).await;
    esperar_pacotes(&sfu, &a).await;

    // B abre e deixa uma oferta de voz pendente (o `NuvemPublicar` que cruzou).
    let mut b = ConexaoDaNuvem::abrir().await.unwrap();
    let rb = b.remetente();
    let sessao_b = abrir_com_oferta(&sfu, &b).await;
    let pendente = rb.oferecer(&[Trilha::Som]).await.unwrap();
    // A nuvem oferece a assinatura da voz de A.
    let (codigo, corpo) = pedir(
        &sfu,
        "POST",
        &format!("sessions/{sessao_b}/tracks/new"),
        Some(
            &json!({"tracks": [{"location": "remote", "sessionId": a.sessao, "trackName": "voz"}]}),
        ),
    )
    .await;
    assert_eq!(codigo, 200, "{corpo}");
    let voz_de_a_em_b = corpo["tracks"][0]["mid"].as_str().unwrap().to_owned();
    let oferta_da_nuvem = corpo["sessionDescription"]["sdp"].as_str().unwrap();
    // Sem desfazer, recusa.
    assert_eq!(
        rb.responder(oferta_da_nuvem).await,
        Err(ErroDaNuvem::OfertaPendente)
    );
    let (resposta, desfeitas) = rb.responder_desfazendo(oferta_da_nuvem).await.unwrap();
    assert_eq!(desfeitas, vec![Trilha::Som]);
    let (codigo, corpo) = pedir(
        &sfu,
        "PUT",
        &format!("sessions/{sessao_b}/renegotiate"),
        Some(&json!({"sessionDescription": {"type": "answer", "sdp": resposta}})),
    )
    .await;
    assert_eq!(codigo, 200, "{corpo}");
    // A resposta da oferta desfeita não vale mais.
    assert_eq!(
        rb.aceitar_resposta("v=0").await,
        Err(ErroDaNuvem::SemOferta)
    );

    // A voz de novo, numa oferta nova.
    let nova = rb.oferecer(&desfeitas).await.unwrap();
    assert_ne!(
        nova.mids, pendente.mids,
        "o mid da oferta desfeita não volta"
    );
    let (codigo, corpo) = pedir(
        &sfu,
        "POST",
        &format!("sessions/{sessao_b}/tracks/new"),
        Some(&json!({
            "sessionDescription": {"type": "offer", "sdp": nova.sdp},
            "tracks": [{"location": "local", "mid": nova.mids[0], "trackName": "voz-de-b"}],
        })),
    )
    .await;
    assert_eq!(codigo, 200, "{corpo}");
    rb.aceitar_resposta(corpo["sessionDescription"]["sdp"].as_str().unwrap())
        .await
        .unwrap();

    // B ouve A, e a voz de B chega à nuvem.
    let ra = a.conexao.remetente();
    let voz_de_a = a.mid_da_voz.clone();
    let falar = tokio::spawn(async move {
        for n in 100..400_u32 {
            let _ = ra.mandar(&voz_de_a, u64::from(n) * 960, quadro_de_voz(n));
            let _ = rb.mandar(&nova.mids[0], u64::from(n) * 960, quadro_de_voz(n));
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    });
    let mut ouviu = 0;
    let ate = tokio::time::Instant::now() + Duration::from_secs(5);
    while ouviu < 10 && tokio::time::Instant::now() < ate {
        if let Ok(Some(EventoDaNuvem::Quadro { mid, .. })) =
            tokio::time::timeout(Duration::from_millis(200), b.receber()).await
        {
            if mid == voz_de_a_em_b {
                ouviu += 1;
            }
        }
    }
    assert!(ouviu >= 10, "B não ouviu A depois da colisão ({ouviu})");
    let ate = tokio::time::Instant::now() + Duration::from_secs(5);
    while !sfu.faixa_tem_pacotes(&sessao_b, "voz-de-b") {
        assert!(
            tokio::time::Instant::now() < ate,
            "a voz de B não chegou à nuvem"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    falar.abort();
}

/// **O vídeo sai em Constrained Baseline** (42e01f): o WebKit não monta quadro
/// H.264 de uma faixa negociada em Baseline (42001f), e quem assiste pelo
/// Safari não veria a tela do app (achado da N7, 02/12/2026). A oferta da tela
/// leva só o 42e01f, com packetization-mode=1.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_oferta_de_tela_leva_so_constrained_baseline() {
    let conexao = ConexaoDaNuvem::abrir().await.unwrap();
    let oferta = conexao
        .remetente()
        .oferecer(&[Trilha::Video])
        .await
        .unwrap();
    let h264: Vec<&str> = oferta
        .sdp
        .lines()
        .filter(|l| l.starts_with("a=fmtp:") && l.contains("profile-level-id"))
        .collect();
    assert!(
        !h264.is_empty(),
        "a oferta de tela não tem H.264: {}",
        oferta.sdp
    );
    assert!(
        h264.iter()
            .all(|l| l.contains("profile-level-id=42e01f") && l.contains("packetization-mode=1")),
        "a oferta de tela leva outro perfil H.264 além do Constrained Baseline: {h264:?}"
    );
}

/// Os quadros H.264 de verdade de um Chromium 151 transmitindo a tela (a
/// captura falsa do Playwright, 1280×720, codificada pelo navegador e
/// gravada pelo worker da página antes da cifra; a bancada
/// `nuvem-na-pagina.cjs`, N9 do plano «a voz e a tela pela nuvem»): um
/// quadro-chave (SPS, PPS e uma fatia IDR) e 16 quadros P. O arquivo é cada
/// quadro com o tamanho na frente (u32 BE).
pub fn quadros_do_chromium() -> Vec<Arc<[u8]>> {
    let mut resto: &[u8] = include_bytes!("fixtures/tela-do-chromium-151.quadros");
    let mut quadros = Vec::new();
    while let Some((tamanho, depois)) = resto.split_first_chunk::<4>() {
        let tamanho = u32::from_be_bytes(*tamanho) as usize;
        let (quadro, depois) = depois.split_at(tamanho);
        quadros.push(Arc::from(quadro));
        resto = depois;
    }
    assert!(seele_proto::screen::e_quadro_chave_h264(&quadros[0]));
    assert!(quadros[1..]
        .iter()
        .all(|q| !seele_proto::screen::e_quadro_chave_h264(q)));
    quadros
}

/// **Com o PLI filtrado pela Cloudflare, a chave chega em menos de 1,5 s na
/// mediana** (N9, decisão do coordenador de 02/12/2026). Quem publica é um
/// Chromium: o `RTCRtpScriptTransformer` dele não tem `generateKeyFrame`, e
/// a única chave que ele gera é a do PLI que chega pela nuvem. O SFU de teste
/// repassa 24% dos PLI, como a Cloudflare medida. Um pedido de chave de quem
/// assina ([`seele_enlace::nuvem::RemetenteDaNuvem::pedir_chave`]) insiste
/// no PLI até a chave chegar; um PLI só passaria uma vez a cada quatro.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn com_o_pli_filtrado_a_chave_de_um_chromium_chega_em_menos_de_1_5_s_na_mediana() {
    assert_eq!(
        Configuracao::default().fracao_de_pli,
        seele_enlace::teste::sfu::FRACAO_DE_PLI_DA_CLOUDFLARE
    );
    let sfu = SfuDeTeste::subir().await;
    let mut a = publicar(&sfu).await;
    ligar_e_mandar(&mut a, 25).await;
    esperar_pacotes(&sfu, &a).await;
    let (mut b, _, video_em_b) = assinar(&sfu, &a.sessao).await;

    // A, o Chromium: quadros P sem parar, e a chave só depois de um PLI.
    let quadros = quadros_do_chromium();
    let Publicado {
        conexao: mut conexao_de_a,
        mid_do_video,
        ..
    } = a;
    let chromium = tokio::spawn(async move {
        let ra = conexao_de_a.remetente();
        let mut pediram = false;
        for n in 0_u64.. {
            while let Ok(Some(evento)) =
                tokio::time::timeout(Duration::from_millis(1), conexao_de_a.receber()).await
            {
                if let EventoDaNuvem::PediramChave { mid } = evento {
                    pediram |= mid == mid_do_video;
                }
            }
            let quadro = if pediram {
                pediram = false;
                Arc::clone(&quadros[0])
            } else {
                Arc::clone(&quadros[1 + (n as usize % (quadros.len() - 1))])
            };
            let _ = ra.mandar(&mid_do_video, 100_000 + n * 3000, quadro);
            tokio::time::sleep(Duration::from_millis(33)).await;
        }
    });

    let rb = b.remetente();
    let mut tempos = Vec::new();
    for _ in 0..9 {
        // Uma chave atrasada da rodada anterior não conta para esta.
        let calma = tokio::time::Instant::now() + Duration::from_millis(500);
        while tokio::time::Instant::now() < calma {
            let _ = tokio::time::timeout(Duration::from_millis(50), b.receber()).await;
        }
        let inicio = tokio::time::Instant::now();
        rb.pedir_chave(&video_em_b);
        let prazo = inicio + Duration::from_secs(4);
        let mut chegou = None;
        while chegou.is_none() && tokio::time::Instant::now() < prazo {
            if let Ok(Some(EventoDaNuvem::Quadro { mid, bytes, .. })) =
                tokio::time::timeout(Duration::from_millis(50), b.receber()).await
            {
                if mid == video_em_b && seele_proto::screen::e_quadro_chave_h264(&bytes) {
                    chegou = Some(inicio.elapsed());
                }
            }
        }
        tempos.push(chegou.unwrap_or(Duration::MAX));
    }
    chromium.abort();
    let mut ordenados = tempos.clone();
    ordenados.sort();
    let mediana = ordenados[ordenados.len() / 2];
    println!(
        "a chave de um Chromium com 24% dos PLI: {tempos:?}; mediana {mediana:?}; PLI {:?}",
        sfu.pedidos_de_quadro()
    );
    assert!(
        mediana < Duration::from_millis(1500),
        "a mediana da chave com o PLI filtrado: {mediana:?} ({tempos:?})"
    );
}
