//! **A voz e a tela pela nuvem de quem hospeda, de ponta a ponta** (parte N6
//! do plano «a voz e a tela pela nuvem», ADR 0075): o servidor de verdade com
//! a nuvem apontada para o SFU de teste do `seele-enlace` (que imita a
//! Cloudflare como a prova a mediu), e as pessoas pelo enlace de verdade, com
//! o ator da nuvem do `seele-core` (`seele_core::nuvem::membro`).
//!
//! **Nenhuma chamada à Cloudflare real.** O arquivo da nuvem é gravado pelo
//! mesmo caminho do app (`RelayCloudflare::configurar_sfu` e
//! `aceitar_nuvem`), com a credencial sorteada do SFU de teste.
//!
//! O que se cobra:
//! - falar e ouvir pela nuvem, cifrado (o SFU não vê a voz em claro);
//! - a voz calada: quem está calado não chega a quem ouve, e a faixa dele
//!   continua assinável (o primeiro quadro depois do silêncio chega);
//! - a nuvem cai e a voz volta por quem hospeda com lacuna de no máximo 1 s
//!   (o membro nota o silêncio das vozes assinadas em 800 ms);
//! - transmitir e assistir pela nuvem, com todo PLI filtrado: quem chega no
//!   meio pede o quadro-chave pelo controle, e a imagem começa.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "num teste, o pânico é o relatório"
)]

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::Result;
use ed25519_dalek::SigningKey;
use seele_core::enlace::{Aviso, Destino, Enlace};
use seele_core::nuvem::api::Url;
use seele_core::{LimitesDeTela, MediaChannel, MemoryPinStore, PedidoDeTela, PinStore};
use seele_enlace::teste::sfu::{Configuracao, SfuDeTeste};
use seele_proto::control::ServerMessage;
use seele_proto::ids::{PersonId, ScreenId};
use seele_proto::nuvem::INTERVALO_DA_VOZ_CALADA_MS;
use seele_proto::MediaHeader;
use seele_server::nuvem::ConfigDaNuvem;
use seele_server::persistence::Location;
use seele_server::{Daemon, ServerConfig};

mod vaga;

const PRAZO: Duration = Duration::from_secs(20);

/// A semente de quem hospeda e transmite (o dono declarado).
const DONO: u8 = 71;

/// O marcador que vai em claro dentro de cada quadro de voz: se o SFU o vir,
/// a voz passou sem cifra.
const EM_CLARO: &[u8] = b"SEELE-VOZ-EM-CLARO";

/// O servidor com a nuvem apontada para `sfu`. A saúde da API é testada a
/// cada 200 ms (no produto, a cada 30 s): a queda da nuvem é notada a tempo
/// de medir a lacuna da volta.
async fn servidor(sfu: &SfuDeTeste, pasta: &std::path::Path) -> Result<(SocketAddr, Arc<Daemon>)> {
    let arquivo = pasta.join("relay.json");
    let relay = seele_core::relay_cloudflare::RelayCloudflare::abrir(arquivo.clone())?;
    relay
        .configurar_sfu(sfu.app_id(), sfu.segredo())
        .map_err(|recusa| anyhow::anyhow!("a credencial do SFU de teste: {}", recusa.codigo()))?;
    relay.aceitar_nuvem(true)?;
    let mut nuvem = ConfigDaNuvem::nova(arquivo, Url::parse(&sfu.url())?);
    nuvem.intervalo_da_conta = Duration::from_secs(1);
    nuvem.intervalo_do_teste = Duration::from_millis(200);
    let dono = SigningKey::from_bytes(&[DONO; 32]);
    let daemon = Arc::new(
        Daemon::bind(ServerConfig {
            name: "Casa".into(),
            listen: SocketAddr::from(([127, 0, 0, 1], 0)),
            database: Location::Memory,
            caminho_bps: Some(20_000_000),
            proprietario: Some(seele_core::key_fingerprint(dono.verifying_key().as_bytes())),
            nuvem: Some(nuvem),
            ..ServerConfig::default()
        })
        .await?,
    );
    let endereco = daemon.local_addr()?;
    let servindo = Arc::clone(&daemon);
    tokio::spawn(async move {
        let _ = servindo.run().await;
    });
    Ok((endereco, daemon))
}

/// Uma pessoa pelo enlace de verdade, já sentada na primeira sala de voz.
async fn pessoa(endereco: SocketAddr, semente: u8) -> Enlace {
    let enlace = tokio::time::timeout(
        PRAZO,
        Enlace::conectar(
            Destino {
                servidor: endereco,
                nome_tls: "localhost".into(),
                chave_do_pin: endereco.to_string(),
                apelido: format!("p{semente}"),
                segredo: None,
                esperada: None,
                o_pino_prova_o_servidor: true,
                aceito: None,
            },
            SigningKey::from_bytes(&[semente; 32]),
            Arc::new(MemoryPinStore::new()) as Arc<dyn PinStore>,
        ),
    )
    .await
    .expect("o aperto de mão não terminou")
    .expect("a pessoa não entrou");
    let sala = enlace.sessao().voice_rooms[0].id;
    enlace.entrar_na_voice_room(sala, None).await.unwrap();
    enlace
}

/// Lê os avisos de `enlace` até `condicao` dizer que basta, ou o prazo.
async fn ate(
    enlace: &mut Enlace,
    prazo: Duration,
    mut condicao: impl FnMut(&Aviso) -> bool,
) -> bool {
    let limite = tokio::time::Instant::now() + prazo;
    loop {
        let resta = limite.saturating_duration_since(tokio::time::Instant::now());
        if resta.is_zero() {
            return false;
        }
        match tokio::time::timeout(resta, enlace.proximo()).await {
            Ok(aviso) => {
                if condicao(&aviso) {
                    return true;
                }
            }
            Err(_) => return false,
        }
    }
}

async fn ate_a_nuvem(enlace: &mut Enlace, ligada: bool) {
    assert!(
        ate(
            enlace,
            PRAZO,
            |a| matches!(a, Aviso::PelaNuvem(l) if *l == ligada)
        )
        .await,
        "o enlace não disse PelaNuvem({ligada})"
    );
}

/// Esvazia os avisos sem esperar: quem não lê a fila do enlace a enche.
async fn escoar(enlace: &mut Enlace, por: Duration) {
    let _ = ate(enlace, por, |_| false).await;
}

/// Esvazia os avisos e devolve, em ordem, cada «quem fala pela nuvem» dito.
async fn falas(enlace: &mut Enlace, por: Duration) -> Vec<Vec<PersonId>> {
    let mut ditas = Vec::new();
    let _ = ate(enlace, por, |aviso| {
        if let Aviso::FalandoPelaNuvem(quem) = aviso {
            ditas.push(quem.iter().copied().collect());
        }
        false
    })
    .await;
    ditas
}

/// Um quadro de voz de hoje: o cabeçalho e um Opus com o marcador em claro.
fn quadro_de_voz(ssrc: u32, n: u16) -> Vec<u8> {
    let mut opus = vec![0xFC];
    opus.extend_from_slice(EM_CLARO);
    opus.extend_from_slice(&n.to_be_bytes());
    let cabecalho = MediaHeader {
        ssrc,
        seq: n,
        timestamp: u32::from(n) * 960,
    };
    let mut saida = vec![0_u8; seele_proto::media::HEADER_LEN + opus.len()];
    let tamanho = cabecalho.encode_datagram(&opus, &mut saida).unwrap();
    saida.truncate(tamanho);
    saida
}

/// O que chegou a quem ouve: quando, de que fonte, e o número do quadro.
type Ouvido = Arc<Mutex<Vec<(Instant, u32, u16)>>>;

fn ouvir(canal: MediaChannel) -> (Ouvido, tokio::task::JoinHandle<()>) {
    let ouvido: Ouvido = Arc::default();
    let anota = Arc::clone(&ouvido);
    let tarefa = tokio::spawn(async move {
        while let Ok(bytes) = canal.next().await {
            if let Ok((cabecalho, opus)) = MediaHeader::decode(&bytes) {
                let n = opus
                    .len()
                    .checked_sub(2)
                    .and_then(|i| opus.get(i..))
                    .map_or(0, |b| u16::from_be_bytes([b[0], b[1]]));
                anota
                    .lock()
                    .unwrap()
                    .push((Instant::now(), cabecalho.ssrc, n));
            }
        }
    });
    (ouvido, tarefa)
}

/// Fala `quantos` quadros, um a cada 20 ms, a partir de `de`.
fn falar(canal: MediaChannel, ssrc: u32, de: u16, quantos: u16) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut tique = tokio::time::interval(Duration::from_millis(20));
        for n in de..de.saturating_add(quantos) {
            tique.tick().await;
            let _ = canal.send(quadro_de_voz(ssrc, n));
        }
    })
}

fn de(ouvido: &Ouvido, ssrc: u32) -> Vec<(Instant, u16)> {
    ouvido
        .lock()
        .unwrap()
        .iter()
        .filter(|(_, s, _)| *s == ssrc)
        .map(|(t, _, n)| (*t, *n))
        .collect()
}

fn contem(palheiro: &[u8], agulha: &[u8]) -> bool {
    palheiro.windows(agulha.len()).any(|j| j == agulha)
}

/// **Falar e ouvir pela nuvem, e a voz calada.** A fala chega cifrada pelo
/// SFU; o silêncio não chega a quem ouve (a voz calada é ignorada), mas a
/// faixa continua viva: o primeiro quadro depois do silêncio chega.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn fala_e_ouve_pela_nuvem_e_o_calado_continua_assinavel() -> Result<()> {
    let _vaga = vaga::minha();
    let sfu = SfuDeTeste::subir().await;
    let pasta = tempfile::tempdir()?;
    let (endereco, _daemon) = servidor(&sfu, pasta.path()).await?;

    let mut a = pessoa(endereco, DONO).await;
    let mut b = pessoa(endereco, 72).await;
    ate_a_nuvem(&mut a, true).await;
    ate_a_nuvem(&mut b, true).await;
    let ssrc_de_a = a.sessao().ssrc.get();
    let (ouvido, _ouvindo) = ouvir(b.media());

    // **Calado desde o começo.** Sem a voz calada, a faixa de A não teria
    // pacote nenhum, e a nuvem não deixaria B assiná-la.
    let pessoa_a = a.sessao().person;
    escoar(&mut a, Duration::from_secs(3)).await;
    let no_silencio = falas(&mut b, Duration::from_millis(10)).await;
    assert!(
        de(&ouvido, ssrc_de_a).is_empty(),
        "a voz calada chegou a quem ouve como fala"
    );
    assert!(
        no_silencio.iter().all(|quem| !quem.contains(&pessoa_a)),
        "a voz calada acendeu «quem fala»: {no_silencio:?}"
    );
    let entregue_no_silencio = sfu.bytes_entregues();
    assert!(
        entregue_no_silencio > 0,
        "nada passou pelo SFU no silêncio: a voz calada não saiu, ou ninguém a assinou"
    );

    // **O primeiro quadro depois do silêncio chega**: a assinatura já estava
    // feita. Se ela esperasse a fala, a sonda do servidor levaria um segundo
    // e os primeiros quadros se perderiam.
    let antes = Instant::now();
    falar(a.media(), ssrc_de_a, 1, 100).await?;
    escoar(&mut a, Duration::from_millis(500)).await;
    // **Quem fala, medido do lado de quem ouve**: a marca de A acendeu com a
    // fala e apagou depois dela (o servidor não vê a voz pela nuvem).
    let na_fala = falas(&mut b, Duration::from_millis(10)).await;
    assert_eq!(
        na_fala,
        vec![vec![pessoa_a], vec![]],
        "«quem fala» pela nuvem não acendeu e apagou com a fala de A"
    );
    let chegou = de(&ouvido, ssrc_de_a);
    let primeiro = chegou.iter().find(|(_, n)| *n == 1);
    assert!(
        primeiro.is_some(),
        "o primeiro quadro depois do silêncio não chegou (chegaram {}): a faixa do calado \
         não estava assinada",
        chegou.len()
    );
    assert!(
        primeiro.unwrap().0.duration_since(antes) < Duration::from_millis(500),
        "o primeiro quadro demorou demais"
    );
    assert!(chegou.len() >= 90, "chegaram só {} de 100", chegou.len());

    // **Cifrado**: o SFU nunca viu o marcador em claro.
    let vistas = sfu.cargas_vistas();
    assert!(!vistas.is_empty());
    assert!(
        vistas.iter().all(|carga| !contem(carga, EM_CLARO)),
        "o SFU viu a voz em claro"
    );

    // E o silêncio de novo não chega como fala.
    let quantos = de(&ouvido, ssrc_de_a).len();
    escoar(&mut a, Duration::from_secs(1)).await;
    assert_eq!(
        de(&ouvido, ssrc_de_a).len(),
        quantos,
        "o silêncio chegou como fala"
    );
    a.sair().await;
    b.sair().await;
    Ok(())
}

/// **A nuvem cai e a voz volta por quem hospeda.** Duas medidas: a volta
/// (de quando o membro sabe ao primeiro quadro pelo caminho de hoje), e a
/// lacuna inteira, de no máximo 1 s, com a detecção dentro: o membro nota o
/// silêncio das vozes assinadas em 800 ms.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_nuvem_cai_e_a_voz_volta_por_quem_hospeda() -> Result<()> {
    let _vaga = vaga::minha();
    let sfu = SfuDeTeste::subir().await;
    let pasta = tempfile::tempdir()?;
    let (endereco, _daemon) = servidor(&sfu, pasta.path()).await?;

    let mut a = pessoa(endereco, DONO).await;
    let mut b = pessoa(endereco, 72).await;
    ate_a_nuvem(&mut a, true).await;
    ate_a_nuvem(&mut b, true).await;
    let ssrc_de_a = a.sessao().ssrc.get();
    let (ouvido, _ouvindo) = ouvir(b.media());
    // Fala por 8 s: 3 pela nuvem, a queda, e 5 depois.
    let fala = falar(a.media(), ssrc_de_a, 1, 400);
    escoar(&mut a, Duration::from_secs(1)).await;
    let entregue = sfu.bytes_entregues();
    escoar(&mut a, Duration::from_secs(2)).await;
    assert!(
        sfu.bytes_entregues() > entregue,
        "a voz não estava indo pela nuvem"
    );
    assert!(
        de(&ouvido, ssrc_de_a).len() > 50,
        "B não ouvia A pela nuvem"
    );

    // Os dois lados leem os avisos ao mesmo tempo, para o instante em que cada
    // um soube da queda ser o de verdade.
    let saiu_em = |mut enlace: Enlace| {
        tokio::spawn(async move {
            ate_a_nuvem(&mut enlace, false).await;
            (enlace, Instant::now())
        })
    };
    let queda = Instant::now();
    sfu.derrubar();
    let (sai_a, sai_b) = (saiu_em(a), saiu_em(b));
    let (mut a, soube_a) = sai_a.await.unwrap();
    let (mut b, soube_b) = sai_b.await.unwrap();
    let soube = soube_a.max(soube_b);
    escoar(&mut a, Duration::from_secs(2)).await;
    escoar(&mut b, Duration::from_millis(10)).await;

    let chegou = de(&ouvido, ssrc_de_a);
    let lacuna = chegou
        .windows(2)
        .filter(|par| par[1].0 >= queda)
        .map(|par| par[1].0.duration_since(par[0].0))
        .max()
        .unwrap_or_default();
    // A volta, que é deste lado: de quando os dois souberam ao primeiro
    // quadro que chegou depois.
    let volta = chegou
        .iter()
        .find(|(t, _)| *t >= soube)
        .map(|(t, _)| t.duration_since(soube));
    let depois = chegou.iter().filter(|(t, _)| *t >= soube).count();
    println!(
        "a nuvem caiu; os dois souberam em {:?} (pelo silêncio das vozes assinadas, 800 ms, \
         ou pelo servidor); a voz voltou {:?} depois; a maior lacuna da voz foi {lacuna:?}; \
         {depois} quadros depois da volta",
        soube.duration_since(queda),
        volta
    );
    assert!(
        depois > 50,
        "a voz não voltou por quem hospeda ({depois} quadros)"
    );
    let volta = volta.expect("nada chegou depois da volta");
    assert!(
        volta <= Duration::from_millis(300),
        "a voz levou {volta:?} para voltar por quem hospeda depois de a nuvem sair"
    );
    // **A lacuna inteira** (a meta do plano: 1 s), com a detecção dentro: o
    // silêncio de 800 ms das vozes assinadas (a voz calada as mantém vivas),
    // conferido a cada 100 ms.
    assert!(
        lacuna <= Duration::from_secs(1),
        "a voz ficou {lacuna:?} sem chegar na volta da nuvem"
    );
    fala.abort();
    a.sair().await;
    b.sair().await;
    Ok(())
}

/// Um quadro H.264 de mentira, em Annex-B: um IDR (5) ou um comum (1).
///
/// O número vai em grupos de 7 bits com o bit alto ligado, e não em big
/// endian: `256` em big endian é `00 00 01 00`, um código de início no meio do
/// NAL, que nenhum codificador escreve (a prevenção de emulação existe para
/// isso). O empacotador partia o quadro em dois a partir do quadro 256, e a
/// cifra o recusava como adulterado.
fn quadro_h264(chave: bool, n: u32) -> Vec<u8> {
    let mut quadro = vec![0, 0, 0, 1, if chave { 0x65 } else { 0x41 }];
    quadro.extend([28, 21, 14, 7, 0].map(|d| 0x80 | ((n >> d) & 0x7F) as u8));
    quadro.resize(if chave { 6_000 } else { 1_200 }, 0x5A);
    quadro
}

/// O que [`transmitir_e_assistir`] mediu.
struct TelaMedida {
    /// Quando a primeira chave chegou a B, contado do pedido para assistir.
    primeira_chave: Option<Duration>,
    /// Os quadros que B recebeu, chaves e comuns, a partir da primeira chave.
    quadros: Vec<Instant>,
    /// Quantas vezes A ouviu um pedido de chave depois de B assistir.
    chaves_pedidas: usize,
    /// Os PLI que chegaram ao SFU e os que ele repassou, durante a medida.
    pli: (u64, u64),
    /// Os pacotes que a perda do SFU jogou fora, durante a medida.
    perdidos: u64,
    /// O SFU viu a imagem em claro.
    em_claro: bool,
    /// Quando B parou de olhar.
    acabou: Instant,
}

impl TelaMedida {
    /// A maior distância entre dois quadros seguidos que B recebeu.
    fn maior_lacuna(&self) -> Duration {
        self.quadros
            .windows(2)
            .map(|par| par[1].duration_since(par[0]))
            .max()
            .unwrap_or_default()
    }
}

/// A transmite (quadros de mentira a 30 por segundo, chave só quando pedida)
/// e B, que chega no meio, assiste por `por`, com todo PLI filtrado no SFU e
/// `perda` no repasse.
async fn transmitir_e_assistir(perda: f64, por: Duration) -> Result<TelaMedida> {
    transmitir_e_assistir_depois(perda, Duration::from_secs(2), por).await
}

/// Como [`transmitir_e_assistir`], com B pedindo para assistir `espera`
/// depois de ouvir a transmissão começar.
async fn transmitir_e_assistir_depois(
    perda: f64,
    espera: Duration,
    por: Duration,
) -> Result<TelaMedida> {
    let sfu = SfuDeTeste::subir_com(Configuracao {
        fracao_de_pli: 0.0,
        perda_no_repasse: perda,
        ..Configuracao::default()
    })
    .await;
    let pasta = tempfile::tempdir()?;
    let (endereco, _daemon) = servidor(&sfu, pasta.path()).await?;

    let mut a = pessoa(endereco, DONO).await;
    let mut b = pessoa(endereco, 72).await;
    ate_a_nuvem(&mut a, true).await;
    ate_a_nuvem(&mut b, true).await;

    // A câmera de fora: os quadros já codificados entram por aqui, e o
    // pedido de chave sai como `Aviso::Camera`.
    let (entrada, quadros) = seele_core::de_fora::canal_de_fora(1280, 720);
    a.compartilhar_tela(PedidoDeTela::DeFora(quadros), LimitesDeTela::default())
        .await
        .unwrap();
    let pediu_chave = Arc::new(AtomicBool::new(true));
    let mandando = {
        let entrada = entrada.clone();
        let pediu_chave = Arc::clone(&pediu_chave);
        tokio::spawn(async move {
            let mut tique = tokio::time::interval(Duration::from_millis(33));
            for n in 0_u32.. {
                tique.tick().await;
                let chave = pediu_chave.swap(false, Ordering::Relaxed);
                let _ = entrada.quadro(chave, quadro_h264(chave, n));
            }
        })
    };

    // A transmite; B fica sabendo, e espera um pouco para chegar no meio.
    let mut tela: Option<ScreenId> = None;
    assert!(
        ate(&mut b, PRAZO, |aviso| match aviso {
            Aviso::Mensagem(m) => match m.as_ref() {
                ServerMessage::ScreenShareStarted { screen, .. } => {
                    tela = Some(*screen);
                    true
                }
                _ => false,
            },
            _ => false,
        })
        .await,
        "B não ouviu a transmissão começar"
    );
    let tela = tela.unwrap();
    let pedidos_de_a = |aviso: &Aviso, pediu: &AtomicBool, contados: &AtomicUsize| {
        if let Aviso::Camera {
            sinal: seele_core::de_fora::SinalParaFora::Chave,
            ..
        } = aviso
        {
            pediu.store(true, Ordering::Relaxed);
            contados.fetch_add(1, Ordering::Relaxed);
        }
    };
    let nenhum = AtomicUsize::new(0);
    if !espera.is_zero() {
        let _ = ate(&mut a, espera, |aviso| {
            pedidos_de_a(aviso, &pediu_chave, &nenhum);
            false
        })
        .await;
    }

    // B assiste: pela nuvem, assistir é sempre pedido.
    let pedidos_antes = sfu.pedidos_de_quadro();
    let perdidos_antes = sfu.pacotes_perdidos();
    b.assistir(tela, true).await.unwrap();
    let pediu = Instant::now();
    let chaves_pedidas = Arc::new(AtomicUsize::new(0));
    // Lê os dois lados: os pedidos de chave de A, e os quadros de B.
    let ler_a = {
        let pediu_chave = Arc::clone(&pediu_chave);
        let chaves_pedidas = Arc::clone(&chaves_pedidas);
        tokio::spawn(async move {
            let _ = ate(&mut a, por, |aviso| {
                pedidos_de_a(aviso, &pediu_chave, &chaves_pedidas);
                false
            })
            .await;
            a
        })
    };
    let mut primeira_chave: Option<Duration> = None;
    let mut recebidos: Vec<Instant> = Vec::new();
    let _ = ate(&mut b, por, |aviso| {
        if let Aviso::TelaQuadro { tela: t, chave, .. } = aviso {
            if *t == tela {
                if *chave && primeira_chave.is_none() {
                    primeira_chave = Some(pediu.elapsed());
                }
                if primeira_chave.is_some() {
                    recebidos.push(Instant::now());
                }
            }
        }
        false
    })
    .await;
    let acabou = Instant::now();
    let mut a = ler_a.await.unwrap();
    mandando.abort();

    let pedidos = sfu.pedidos_de_quadro();
    // A imagem passou cifrada: o quadro de mentira tem 0x5A repetido, e
    // nenhuma carga que o SFU viu o tem em claro.
    let em_claro = sfu
        .cargas_vistas()
        .iter()
        .any(|carga| contem(carga, &[0x5A; 64]));
    escoar(&mut a, Duration::from_millis(10)).await;
    a.sair().await;
    b.sair().await;
    Ok(TelaMedida {
        primeira_chave,
        quadros: recebidos,
        chaves_pedidas: chaves_pedidas.load(Ordering::Relaxed),
        pli: (
            pedidos.recebidos - pedidos_antes.recebidos,
            pedidos.repassados - pedidos_antes.repassados,
        ),
        perdidos: sfu.pacotes_perdidos() - perdidos_antes,
        em_claro,
        acabou,
    })
}

/// **Transmitir e assistir pela nuvem, com todo PLI filtrado.** Quem começa a
/// assistir no meio da transmissão chega entre dois quadros-chave: a cadeia
/// dele começa quebrada, e o pedido de quadro-chave tem de chegar a quem
/// transmite pelo controle, porque pelo SFU não passa nenhum.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn transmite_e_assiste_pela_nuvem_com_o_pedido_de_chave_pelo_controle() -> Result<()> {
    let _vaga = vaga::minha();
    let medida = transmitir_e_assistir(0.0, Duration::from_secs(3)).await?;
    println!(
        "a primeira chave chegou a B em {:?}; {} quadros; PLI no SFU: {} recebidos, {} repassados",
        medida.primeira_chave,
        medida.quadros.len(),
        medida.pli.0,
        medida.pli.1
    );
    assert!(
        medida.quadros.len() >= 30,
        "B não viu a transmissão pela nuvem (primeira chave: {:?}, {} quadros)",
        medida.primeira_chave,
        medida.quadros.len()
    );
    assert_eq!(
        medida.pli.1, 0,
        "o SFU repassou um PLI com o filtro em zero"
    );
    assert!(!medida.em_claro, "o SFU viu a imagem em claro");
    Ok(())
}

/// **Quem pede para assistir logo que a transmissão começa vê a primeira
/// chave sem esperar a vez dela** (N13, o tempo de abrir). Quem transmite dá
/// no máximo uma chave a cada `ENTRE_CHAVES_PELA_MIDIA` (2 s); a chave que a
/// publicação pedia não servia a ninguém — pela sonda, ninguém assina uma
/// faixa antes de ela mandar pacotes — e fazia o pedido do primeiro que
/// assiste esperar o resto dos 2 s. Na Cloudflare real eram ~0,4 s dos 2,4 s
/// de abrir (`docs/medidas/2026-12-02-voz-e-tela-pela-nuvem.md`, N13).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn quem_assiste_logo_ve_a_primeira_chave_sem_esperar_a_vez() -> Result<()> {
    let _vaga = vaga::minha();
    let medida = transmitir_e_assistir_depois(0.0, Duration::ZERO, Duration::from_secs(4)).await?;
    println!(
        "assistindo logo: a primeira chave chegou a B em {:?} depois do pedido; {} chaves pedidas a A",
        medida.primeira_chave, medida.chaves_pedidas
    );
    let primeira = medida
        .primeira_chave
        .expect("a primeira chave não chegou a B");
    // Com a chave da publicação, ela vinha ~2,05 s depois do pedido (a vez
    // inteira); sem ela, ~1,0–1,2 s, quase tudo a assinatura no SFU de teste
    // (a chave chega ~40 ms depois de B a pedir).
    assert!(
        primeira < Duration::from_millis(1600),
        "a primeira chave levou {primeira:?} depois do pedido para assistir"
    );
    Ok(())
}

/// **Com 3% de perda e todo PLI filtrado, a tela se recupera** (plano, N6).
/// A perda é a da rede entre o SFU e cada um (depois de o SFU escrever o
/// pacote): o NACK e a retransmissão (RTX) recuperam quase tudo, e o que
/// quebra a cadeia (a chegada no meio, uma retransmissão perdida) pede chave
/// a quem transmite pelo controle, porque pelo SFU não passa PLI nenhum. Por
/// 10 s a ~30 quadros por segundo: B recebe imagem até o fim, e nenhum buraco
/// dela passa de 1 s.
///
/// Medido em 02/12/2026: ~30 datagramas perdidos, um pedido de chave (o da
/// chegada), ~300 quadros, a maior lacuna ~0,1 s. Uma perda que o RTX não
/// recupere é outra conversa (não medida aqui): quem transmite manda no
/// máximo uma chave a cada `ENTRE_CHAVES_PELA_MIDIA` (2 s), então cada quebra
/// pode deixar a imagem parada até ~2 s.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn com_tres_por_cento_de_perda_a_tela_se_recupera_pelo_controle() -> Result<()> {
    const POR: Duration = Duration::from_secs(10);
    let _vaga = vaga::minha();
    let medida = transmitir_e_assistir(0.03, POR).await?;
    let lacuna = medida.maior_lacuna();
    let fim = medida.quadros.last().copied();
    println!(
        "com 3% de perda por {POR:?}: {} pacotes perdidos; {} pedidos de chave a A; {} quadros \
         em B; a maior lacuna da imagem foi {lacuna:?}; PLI no SFU: {} recebidos, {} repassados",
        medida.perdidos,
        medida.chaves_pedidas,
        medida.quadros.len(),
        medida.pli.0,
        medida.pli.1
    );
    assert!(medida.perdidos > 0, "a perda não aconteceu");
    assert_eq!(
        medida.pli.1, 0,
        "o SFU repassou um PLI com o filtro em zero"
    );
    assert!(
        medida.chaves_pedidas >= 1,
        "B chegou no meio e ninguém pediu chave pelo controle"
    );
    // ~300 quadros mandados; o resto é folga para a perda e as chaves.
    assert!(
        medida.quadros.len() >= 250,
        "B recebeu só {} quadros em {POR:?}",
        medida.quadros.len()
    );
    assert!(
        lacuna <= Duration::from_secs(1),
        "a imagem ficou {lacuna:?} parada com 3% de perda"
    );
    assert!(
        fim.is_some_and(|t| medida.acabou.duration_since(t) <= Duration::from_secs(1)),
        "a imagem parou antes do fim"
    );
    assert!(!medida.em_claro, "o SFU viu a imagem em claro");
    Ok(())
}

/// Espera o SFU ter `quantas` sessões publicando, e devolve-as na ordem.
async fn sessoes_publicando(sfu: &SfuDeTeste, quantas: usize) -> Vec<String> {
    let limite = Instant::now() + PRAZO;
    loop {
        let sessoes = sfu.sessoes_que_publicam();
        if sessoes.len() >= quantas {
            return sessoes;
        }
        assert!(
            Instant::now() < limite,
            "só {} sessões publicando",
            sessoes.len()
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Lê os avisos por `por` e diz se algum foi `PelaNuvem(false)`.
async fn saiu_da_nuvem(enlace: &mut Enlace, por: Duration) -> bool {
    let mut saiu = false;
    let _ = ate(enlace, por, |aviso| {
        saiu |= matches!(aviso, Aviso::PelaNuvem(false));
        false
    })
    .await;
    saiu
}

/// A maior lacuna entre chegadas depois de `desde`.
fn maior_lacuna(chegou: &[(Instant, u16)], desde: Instant) -> Duration {
    chegou
        .windows(2)
        .filter(|par| par[1].0 >= desde)
        .map(|par| par[1].0.duration_since(par[0].0))
        .max()
        .unwrap_or_default()
}

/// **Um membro só perde a nuvem** (decisão do coordenador, 02/12/2026): o
/// caminho de B até a Cloudflare cai, com a API e os outros de pé. B nota pelo
/// silêncio, manda `NuvemCaiu` e volta ao caminho de hoje; o servidor o passa
/// para a ponte de quem hospeda. B continua ouvindo e sendo ouvido, e A e C
/// seguem pela nuvem.
///
/// Três pessoas, e não duas: com duas, a outra também ficaria sem nenhuma voz
/// assinada trazendo pacote, e cairia junto (com razão).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn um_membro_perde_a_nuvem_e_segue_pela_ponte_enquanto_os_outros_ficam() -> Result<()> {
    let _vaga = vaga::minha();
    let sfu = SfuDeTeste::subir().await;
    let pasta = tempfile::tempdir()?;
    let (endereco, _daemon) = servidor(&sfu, pasta.path()).await?;

    // Um de cada vez, para a ordem das sessões no SFU ser a das pessoas.
    let mut a = pessoa(endereco, DONO).await;
    ate_a_nuvem(&mut a, true).await;
    sessoes_publicando(&sfu, 1).await;
    let mut b = pessoa(endereco, 72).await;
    ate_a_nuvem(&mut b, true).await;
    sessoes_publicando(&sfu, 2).await;
    let mut c = pessoa(endereco, 73).await;
    ate_a_nuvem(&mut c, true).await;
    let sessoes = sessoes_publicando(&sfu, 3).await;
    let sessao_de_b = sessoes[1].clone();

    let (ssrc_a, ssrc_b) = (a.sessao().ssrc.get(), b.sessao().ssrc.get());
    let (ouve_a, _o1) = ouvir(a.media());
    let (ouve_b, _o2) = ouvir(b.media());
    let (ouve_c, _o3) = ouvir(c.media());
    // A e B falam o tempo todo (8 s); C fica calado (a voz calada dele é o
    // que mantém A sem cair junto).
    let fala_a = falar(a.media(), ssrc_a, 1, 400);
    let fala_b = falar(b.media(), ssrc_b, 1, 400);
    let (_, _, _) = tokio::join!(
        escoar(&mut a, Duration::from_millis(1500)),
        escoar(&mut b, Duration::from_millis(1500)),
        escoar(&mut c, Duration::from_millis(1500)),
    );
    assert!(de(&ouve_b, ssrc_a).len() > 10, "B não ouvia A pela nuvem");
    assert!(de(&ouve_c, ssrc_b).len() > 10, "C não ouvia B pela nuvem");

    let queda = Instant::now();
    sfu.derrubar_sessao(&sessao_de_b);
    // B sai da nuvem; A e C, não.
    let sai_b = tokio::spawn(async move {
        ate_a_nuvem(&mut b, false).await;
        (b, Instant::now())
    });
    let (a_saiu, c_saiu) = tokio::join!(
        saiu_da_nuvem(&mut a, Duration::from_secs(4)),
        saiu_da_nuvem(&mut c, Duration::from_secs(4)),
    );
    let (mut b, soube_b) = sai_b.await.unwrap();
    escoar(&mut b, Duration::from_millis(10)).await;
    fala_a.abort();
    fala_b.abort();

    let lacuna_b_ouve_a = maior_lacuna(&de(&ouve_b, ssrc_a), queda);
    let lacuna_a_ouve_b = maior_lacuna(&de(&ouve_a, ssrc_b), queda);
    let lacuna_c_ouve_b = maior_lacuna(&de(&ouve_c, ssrc_b), queda);
    let firme = soube_b + Duration::from_secs(1);
    let depois =
        |ouvido: &Ouvido, ssrc| de(ouvido, ssrc).iter().filter(|(t, _)| *t >= firme).count();
    println!(
        "B soube em {:?}; lacunas: B ouvindo A {lacuna_b_ouve_a:?}, A ouvindo B {lacuna_a_ouve_b:?}, \
         C ouvindo B {lacuna_c_ouve_b:?}; depois: B ouviu {} de A, A ouviu {} de B, C ouviu {} de B",
        soube_b.duration_since(queda),
        depois(&ouve_b, ssrc_a),
        depois(&ouve_a, ssrc_b),
        depois(&ouve_c, ssrc_b),
    );
    assert!(!a_saiu && !c_saiu, "A ou C saiu da nuvem junto com B");
    assert!(
        soube_b.duration_since(queda) <= Duration::from_secs(2),
        "B levou {:?} para notar a queda",
        soube_b.duration_since(queda)
    );
    assert!(
        depois(&ouve_b, ssrc_a) > 50,
        "B deixou de ouvir A depois de cair para a ponte"
    );
    assert!(
        depois(&ouve_a, ssrc_b) > 50,
        "A deixou de ouvir B depois de B cair para a ponte"
    );
    assert!(
        depois(&ouve_c, ssrc_b) > 50,
        "C deixou de ouvir B depois de B cair para a ponte"
    );
    for (quem, lacuna) in [
        ("B ouvindo A", lacuna_b_ouve_a),
        ("A ouvindo B", lacuna_a_ouve_b),
        ("C ouvindo B", lacuna_c_ouve_b),
    ] {
        assert!(
            lacuna <= Duration::from_secs(1),
            "{quem}: a voz ficou {lacuna:?} sem chegar"
        );
    }
    a.sair().await;
    b.sair().await;
    c.sair().await;
    Ok(())
}

/// **3% de perda não é queda** (decisão do coordenador, 02/12/2026): com a
/// voz calada a cada [`INTERVALO_DA_VOZ_CALADA_MS`] (200 ms) e o limiar de
/// 800 ms, uma queda falsa pede quatro pacotes perdidos seguidos (~1 em um
/// milhão a 3%). Duas pessoas caladas, cada uma assinando só a voz da outra
/// (o caso mais magro: uma faixa só), por 60 s com 3% de perda aleatória no
/// repasse: ninguém sai da nuvem.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn tres_por_cento_de_perda_por_um_minuto_nao_e_queda() -> Result<()> {
    const PERDA: f64 = 0.03;
    const DURACAO: Duration = Duration::from_secs(60);
    let _vaga = vaga::minha();
    let sfu = SfuDeTeste::subir_com(Configuracao {
        perda_no_repasse: PERDA,
        ..Configuracao::default()
    })
    .await;
    let pasta = tempfile::tempdir()?;
    let (endereco, _daemon) = servidor(&sfu, pasta.path()).await?;
    let mut a = pessoa(endereco, DONO).await;
    ate_a_nuvem(&mut a, true).await;
    let mut b = pessoa(endereco, 72).await;
    ate_a_nuvem(&mut b, true).await;

    let perdidos_antes = sfu.pacotes_perdidos();
    let (a_saiu, b_saiu) = tokio::join!(
        saiu_da_nuvem(&mut a, DURACAO),
        saiu_da_nuvem(&mut b, DURACAO)
    );
    let perdidos = sfu.pacotes_perdidos() - perdidos_antes;
    // Duas faixas de voz calada, uma a cada 200 ms: ~600 pacotes, ~18 perdidos.
    let esperados =
        2.0 * DURACAO.as_secs_f64() * 1000.0 / f64::from(INTERVALO_DA_VOZ_CALADA_MS) * PERDA;
    println!("em {DURACAO:?}, o SFU perdeu {perdidos} pacotes (~{esperados:.0} esperados); A saiu: {a_saiu}; B saiu: {b_saiu}");
    assert!(
        perdidos >= 3,
        "a perda não aconteceu: {perdidos} pacotes perdidos"
    );
    assert!(
        !a_saiu && !b_saiu,
        "3% de perda derrubou a nuvem (A saiu: {a_saiu}, B saiu: {b_saiu})"
    );
    a.sair().await;
    b.sair().await;
    Ok(())
}

/// **A reconexão abre sessão nova com o SFU e fecha a velha** (plano, N6). A
/// cai sem despedida (o `drop` que uma queda de rede silenciosa produz) e
/// volta com a mesma chave: a conexão nova abre outra sessão no SFU e publica
/// a voz de novo, a sessão velha deixa de publicar (o servidor fechou as
/// faixas dela), e B ouve A pela sessão nova.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_reconexao_abre_sessao_nova_e_fecha_a_velha() -> Result<()> {
    let _vaga = vaga::minha();
    let sfu = SfuDeTeste::subir().await;
    let pasta = tempfile::tempdir()?;
    let (endereco, _daemon) = servidor(&sfu, pasta.path()).await?;

    let mut a = pessoa(endereco, DONO).await;
    ate_a_nuvem(&mut a, true).await;
    sessoes_publicando(&sfu, 1).await;
    let mut b = pessoa(endereco, 72).await;
    ate_a_nuvem(&mut b, true).await;
    let sessoes = sessoes_publicando(&sfu, 2).await;
    let (velha_de_a, sessao_de_b) = (sessoes[0].clone(), sessoes[1].clone());

    // A cai sem despedida, e volta.
    drop(a);
    let mut a = pessoa(endereco, DONO).await;
    ate_a_nuvem(&mut a, true).await;

    // A sessão velha sai das que publicam, e entra uma nova.
    let limite = Instant::now() + PRAZO;
    let agora = loop {
        let agora = sfu.sessoes_que_publicam();
        if !agora.contains(&velha_de_a) && agora.len() == 2 {
            break agora;
        }
        let _ = tokio::join!(
            escoar(&mut a, Duration::from_millis(100)),
            escoar(&mut b, Duration::from_millis(100)),
        );
        assert!(
            Instant::now() < limite,
            "a sessão velha de A não fechou, ou a nova não abriu: {agora:?} (velha: {velha_de_a})"
        );
    };
    let nova_de_a = agora
        .iter()
        .find(|s| **s != sessao_de_b)
        .cloned()
        .expect("a sessão nova de A");
    assert_ne!(nova_de_a, velha_de_a, "A voltou na sessão velha");

    // E B ouve A pela sessão nova.
    let ssrc_de_a = a.sessao().ssrc.get();
    let (ouvido, _ouvindo) = ouvir(b.media());
    let fala = falar(a.media(), ssrc_de_a, 1, 100);
    let _ = tokio::join!(
        escoar(&mut a, Duration::from_secs(2)),
        escoar(&mut b, Duration::from_secs(2)),
    );
    fala.abort();
    let ouviu = de(&ouvido, ssrc_de_a).len();
    println!("A voltou: sessão velha {velha_de_a} fechada, nova {nova_de_a}; B ouviu {ouviu} quadros de A");
    assert!(
        ouviu > 50,
        "B não ouviu A depois da reconexão ({ouviu} quadros)"
    );
    a.sair().await;
    b.sair().await;
    Ok(())
}

/// Os quadros de um vetor gravado pelo exemplo `vetor-do-videotoolbox` do
/// `seele-video` (o formato está lá): (chave?, bytes).
fn vetor(gravado: &[u8]) -> Vec<(bool, Vec<u8>)> {
    let mut quadros = Vec::new();
    let mut resto = gravado;
    while let [chave, a, b, c, d, depois @ ..] = resto {
        let n = u32::from_be_bytes([*a, *b, *c, *d]) as usize;
        quadros.push((*chave == 1, depois[..n].to_vec()));
        resto = &depois[n..];
    }
    quadros
}

/// A transmite os quadros reais de `gravado` (a chave quando pedida, os
/// comuns no resto) pelo SFU de teste, e devolve o que B recebeu.
async fn quadros_reais_pela_nuvem(
    gravado: &[u8],
) -> Result<(Vec<(bool, Vec<u8>)>, Vec<(bool, Vec<u8>)>)> {
    let enviados = vetor(gravado);
    let sfu = SfuDeTeste::subir().await;
    let pasta = tempfile::tempdir()?;
    let (endereco, _daemon) = servidor(&sfu, pasta.path()).await?;
    let mut a = pessoa(endereco, DONO).await;
    let mut b = pessoa(endereco, 72).await;
    ate_a_nuvem(&mut a, true).await;
    ate_a_nuvem(&mut b, true).await;

    let (entrada, quadros) = seele_core::de_fora::canal_de_fora(960, 540);
    a.compartilhar_tela(PedidoDeTela::DeFora(quadros), LimitesDeTela::default())
        .await
        .unwrap();
    let pediu_chave = Arc::new(AtomicBool::new(true));
    let mandando = {
        let pediu_chave = Arc::clone(&pediu_chave);
        let enviados = enviados.clone();
        tokio::spawn(async move {
            let comuns: Vec<_> = enviados.iter().filter(|q| !q.0).cloned().collect();
            let chave = enviados.iter().find(|q| q.0).cloned().unwrap();
            let mut tique = tokio::time::interval(Duration::from_millis(33));
            for n in 0_usize.. {
                tique.tick().await;
                let (e_chave, bytes) = if pediu_chave.swap(false, Ordering::Relaxed) {
                    chave.clone()
                } else {
                    comuns[n % comuns.len()].clone()
                };
                let _ = entrada.quadro(e_chave, bytes);
            }
        })
    };
    let mut tela: Option<ScreenId> = None;
    assert!(
        ate(&mut b, PRAZO, |aviso| match aviso {
            Aviso::Mensagem(m) => match m.as_ref() {
                ServerMessage::ScreenShareStarted { screen, .. } => {
                    tela = Some(*screen);
                    true
                }
                _ => false,
            },
            _ => false,
        })
        .await,
        "B não ouviu a transmissão começar"
    );
    let tela = tela.unwrap();
    b.assistir(tela, true).await.unwrap();
    let ler_a = {
        let pediu_chave = Arc::clone(&pediu_chave);
        tokio::spawn(async move {
            let _ = ate(&mut a, Duration::from_secs(4), |aviso| {
                if let Aviso::Camera {
                    sinal: seele_core::de_fora::SinalParaFora::Chave,
                    ..
                } = aviso
                {
                    pediu_chave.store(true, Ordering::Relaxed);
                }
                false
            })
            .await;
            a
        })
    };
    let mut recebidos = Vec::new();
    let _ = ate(&mut b, Duration::from_secs(4), |aviso| {
        if let Aviso::TelaQuadro {
            tela: t,
            chave,
            bytes,
            ..
        } = aviso
        {
            if *t == tela {
                recebidos.push((*chave, bytes.clone()));
            }
        }
        false
    })
    .await;
    let mut a = ler_a.await.unwrap();
    mandando.abort();
    escoar(&mut a, Duration::from_millis(10)).await;
    a.sair().await;
    b.sair().await;
    Ok((enviados, recebidos))
}

/// **Os quadros reais do VideoToolbox e do OpenH264 chegam iguais, app →
/// app, pela nuvem** (N12, ADR 0075): o empacotador e o desempacotador do
/// `str0m` não mexem no SPS, no PPS nem no SEI da chave do VideoToolbox
/// (`SPS, PPS, SEI, IDR`, SPS sem VUI), e a cifra decifra cada um. O caminho
/// que reescreve o SPS (o navegador) está no teste da cifra
/// (`a_chave_do_videotoolbox_decifra_com_o_sps_que_o_navegador_reescreve`) e
/// na bancada `app-para-a-pagina-pela-nuvem.cjs`.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn os_quadros_reais_do_videotoolbox_e_do_openh264_chegam_iguais_pela_nuvem() -> Result<()> {
    let _vaga = vaga::minha();
    for (nome, gravado) in [
        (
            "VideoToolbox",
            &include_bytes!("../../seele-proto/tests/vetores/h264-videotoolbox.bin")[..],
        ),
        (
            "OpenH264",
            &include_bytes!("../../seele-proto/tests/vetores/h264-openh264.bin")[..],
        ),
    ] {
        let (enviados, recebidos) = quadros_reais_pela_nuvem(gravado).await?;
        let chaves = recebidos.iter().filter(|q| q.0).count();
        println!(
            "{nome}: {} quadros recebidos, {chaves} chaves",
            recebidos.len()
        );
        assert!(chaves >= 1, "{nome}: nenhuma chave chegou");
        assert!(
            recebidos.len() >= 30,
            "{nome}: só {} quadros",
            recebidos.len()
        );
        for (i, recebido) in recebidos.iter().enumerate() {
            assert!(
                enviados.contains(recebido),
                "{nome}: o quadro {i} (chave: {}) não chegou como saiu",
                recebido.0
            );
        }
    }
    Ok(())
}

/// **O teto da tela pela nuvem segue a banda da nuvem** (N13). Com a nuvem
/// ligada, o vídeo não passa pela mídia de quem hospeda: a estimativa dela,
/// sem nada a medir, caía da semente até ~0,85 Mbit/s, e o teto do codificador
/// caía junto (a medida na Cloudflare real: 2,6× menos bits que pelo caminho
/// de hoje, também sem perda). O teto tem de vir da conexão que leva o
/// vídeo.
///
/// A transmite por 12 s, com um codificador de mentira que obedece ao teto
/// (`SinalParaFora::Banda`, a 85% como a casca), e B assiste. Pelo SFU de
/// teste, na mesma máquina, a banda sobra: o teto não pode cair abaixo de
/// 1,5 Mbit/s (pelo caminho de hoje, nas mesmas condições, ele fica perto de
/// 2,2 Mbit/s).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn o_teto_da_tela_pela_nuvem_segue_a_banda_da_nuvem() -> Result<()> {
    use seele_core::de_fora::SinalParaFora;
    let _vaga = vaga::minha();
    let sfu = SfuDeTeste::subir().await;
    let pasta = tempfile::tempdir()?;
    let (endereco, _daemon) = servidor(&sfu, pasta.path()).await?;
    let mut a = pessoa(endereco, DONO).await;
    let mut b = pessoa(endereco, 72).await;
    ate_a_nuvem(&mut a, true).await;
    ate_a_nuvem(&mut b, true).await;

    let (entrada, quadros) = seele_core::de_fora::canal_de_fora(1280, 720);
    a.compartilhar_tela(PedidoDeTela::DeFora(quadros), LimitesDeTela::default())
        .await
        .unwrap();
    let pediu_chave = Arc::new(AtomicBool::new(true));
    let teto = Arc::new(std::sync::atomic::AtomicU32::new(0));
    let mandando = {
        let (pediu_chave, teto) = (Arc::clone(&pediu_chave), Arc::clone(&teto));
        tokio::spawn(async move {
            let mut tique = tokio::time::interval(Duration::from_millis(33));
            for n in 0_u32.. {
                tique.tick().await;
                let chave = pediu_chave.swap(false, Ordering::Relaxed);
                let bps = match teto.load(Ordering::Relaxed) {
                    0 => 1_000_000,
                    bps => bps,
                };
                let tamanho = (u64::from(bps) * 85 / 100 / 8 / 30).max(600) as usize;
                let mut quadro = quadro_h264(chave, n);
                quadro.resize(if chave { tamanho * 4 } else { tamanho }, 0x5A);
                let _ = entrada.quadro(chave, quadro);
            }
        })
    };
    let tetos: Arc<Mutex<Vec<(Instant, u32)>>> = Arc::default();
    let ler_a = {
        let (pediu_chave, teto, tetos) = (
            Arc::clone(&pediu_chave),
            Arc::clone(&teto),
            Arc::clone(&tetos),
        );
        tokio::spawn(async move {
            let _ = ate(&mut a, Duration::from_secs(14), |aviso| {
                if let Aviso::Camera { sinal, .. } = aviso {
                    match sinal {
                        SinalParaFora::Chave => pediu_chave.store(true, Ordering::Relaxed),
                        SinalParaFora::Banda { bps } => {
                            teto.store(*bps, Ordering::Relaxed);
                            tetos.lock().unwrap().push((Instant::now(), *bps));
                        }
                        SinalParaFora::Parou(_) => {}
                    }
                }
                false
            })
            .await;
            a
        })
    };
    let mut tela = None;
    let _ = ate(&mut b, PRAZO, |aviso| match aviso {
        Aviso::Mensagem(m) => match m.as_ref() {
            ServerMessage::ScreenShareStarted { screen, .. } => {
                tela = Some(*screen);
                true
            }
            _ => false,
        },
        _ => false,
    })
    .await;
    b.assistir(tela.expect("B não ouviu a transmissão"), true)
        .await
        .unwrap();
    escoar(&mut b, Duration::from_secs(12)).await;
    let mut a = ler_a.await.unwrap();
    mandando.abort();
    let tetos = tetos.lock().unwrap().clone();
    println!(
        "os tetos da tela pela nuvem (kbps): {:?}",
        tetos.iter().map(|(_, b)| b / 1000).collect::<Vec<_>>()
    );
    let ultimo = tetos.last().map(|(_, b)| *b).expect("nenhum teto chegou");
    let menor_depois_de_3s = tetos
        .iter()
        .filter(|(q, _)| q.duration_since(tetos[0].0) >= Duration::from_secs(3))
        .map(|(_, b)| *b)
        .min()
        .unwrap_or(ultimo);
    assert!(
        menor_depois_de_3s >= 1_500_000,
        "o teto da tela pela nuvem caiu a {menor_depois_de_3s} bps (o último: {ultimo})"
    );
    escoar(&mut a, Duration::from_millis(10)).await;
    a.sair().await;
    b.sair().await;
    Ok(())
}
