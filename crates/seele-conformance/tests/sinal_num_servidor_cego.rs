//! **Num servidor cego, a pausa de quem fala não é perda de quem ouve.**
//!
//! # O relato que trouxe isto
//!
//! 05/12/2026, servidor cego do dono na VPS, app 2.0.4 no Mac, a namorada
//! pelo navegador: «A internet de [ela] está instável. A voz pode picar.»
//! aceso a chamada inteira, as barras dela em duas de três, e a voz dela sem
//! picar nem a internet dela ruim.
//!
//! # O defeito
//!
//! O app numera e manda **todo** quadro que o Opus devolve, e com o DTX
//! ligado o Opus devolve, nas pausas de quem fala com o portão aberto, o
//! quadro de silêncio de 1 ou 2 bytes. Num servidor comum ele chega e é
//! decodificado como silêncio. Num servidor cego ele vai cifrado (o servidor
//! não sabe o tamanho) e **quem recebe**, depois de decifrar, larga a carga
//! de até 2 bytes — «a voz calada» (`seele_core::midia_cega`,
//! `ui/voz-web.js`). O `seq` dele foi gasto, e o buffer de jitter de quem
//! ouve vê uma lacuna de sequência: perda, pela regra M1.9 («a sequência só
//! conta o que sai»). O relato de recepção leva essa perda ao servidor, que
//! não tem o que descontar (a subida de quem fala chegou inteira), e o sinal
//! de **quem ouve** cai.
//!
//! O navegador, ao falar num servidor cego, larga o quadro calado **antes**
//! de numerar: por isso a voz dela não abria lacuna no dono, e o sinal dele
//! ficava em 100.
//!
//! # O que este arquivo põe de pé
//!
//! O produto dos dois lados: um `seeled --cego` em processo, o dono pela FFI
//! com o aparelho de mentira em **modo de pulso** (um tom e uma pausa,
//! [`mentira::VARIAVEL_DO_PULSO`]) e o portão aberto, que é o que faz o Opus
//! soltar o quadro calado; o membro pela FFI, mudo, sentado na mesma sala,
//! com a chave do grupo. Lê-se o sinal do membro como o servidor o anuncia ao
//! dono. E a mesma cena num servidor comum, de controle.
//!
//! Nas duas primeiras cenas nenhum cano perde nada: o caminho é limpo, e um
//! sinal abaixo do piso é falso por construção. A terceira é o mutante: o
//! mesmo servidor cego com perda de verdade na descida de quem ouve, e o
//! sinal dele tem de cair abaixo do limiar que acende a frase.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::print_stdout,
    reason = "num teste, o pânico é o relatório"
)]

use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use seele_audio::device::mentira;
use seele_enlace::teste::{Cano, ConfigDoCano, Sentido};
use seele_ffi::foco::FocoDeVoz;
use seele_ffi::{ConnectConfig, Connection, VoiceMode};
use seele_proto::signal::NOMINAL_FLOOR;
use seele_server::persistence::Location;
use seele_server::{Daemon, ServerConfig};

mod vaga;

const PRAZO: Duration = Duration::from_secs(20);

/// Quanto se observa depois de a voz chegar: o relato precisa de dois
/// segundos de fala na janela, e a média móvel do servidor de uns cinco
/// anúncios para assentar.
const OBSERVACAO: Duration = Duration::from_secs(24);

/// Um tom de 400 ms a cada ~2 s: pausas longas o bastante para o DTX do Opus
/// entrar (ele espera ~200 ms de silêncio) e voltar a cada pulso.
const PULSO: &str = "400/2000";

const DONO: u8 = 1;
const MEMBRO: u8 = 2;

fn impressao(semente: u8) -> String {
    let chave = ed25519_dalek::SigningKey::from_bytes(&[semente; 32]);
    seele_proto::transport::key_fingerprint(&chave.verifying_key().to_bytes())
}

/// O ambiente do processo, uma vez: sem o degrau 4 do alcance (o teste é
/// local) e com o microfone de mentira em pulso.
fn ambiente() {
    static UMA_VEZ: std::sync::Once = std::sync::Once::new();
    UMA_VEZ.call_once(|| {
        std::env::set_var(seele_server::alcance::encontro::VARIAVEL, "nao");
        std::env::set_var(mentira::VARIAVEL_DO_PULSO, PULSO);
    });
}

async fn servidor(casa: &Path, cego: bool) -> (SocketAddr, Arc<Daemon>) {
    ambiente();
    let config = ServerConfig {
        name: "Casa".into(),
        listen: SocketAddr::from(([127, 0, 0, 1], 0)),
        modo_local: true,
        database: Location::File(casa.join("seele.db")),
        proprietario: Some(impressao(DONO)),
        cego,
        caminho_bps: Some(10_000_000),
        ..ServerConfig::default()
    };
    let daemon = Arc::new(Daemon::bind(config).await.expect("subir"));
    let endereco = SocketAddr::from(([127, 0, 0, 1], daemon.local_addr().unwrap().port()));
    let atendendo = Arc::clone(&daemon);
    tokio::spawn(async move {
        let _ = atendendo.run().await;
    });
    (endereco, daemon)
}

/// Uma pessoa pela FFI, com a identidade desta semente, o aparelho de
/// mentira `aparelho` e um foco de voz só dela.
async fn pela_ffi(
    endereco: SocketAddr,
    casa: &Path,
    nome: &str,
    semente: u8,
    aparelho: &str,
) -> Arc<Connection> {
    let pasta = casa.join(nome);
    std::fs::create_dir_all(&pasta).unwrap();
    std::fs::write(pasta.join("identity.key"), [semente; 32]).unwrap();
    let config = ConnectConfig {
        server: endereco.to_string(),
        alternate_servers: Vec::new(),
        nickname: nome.into(),
        home: pasta.to_string_lossy().into_owned(),
        join_secret: None,
        expected_fingerprint: None,
        codigo_esperado: None,
        bilhete: None,
        audio: true,
        capture_device: Some(mentira::id(aparelho)),
        playback_device: Some(mentira::id(aparelho)),
        relays: None,
    };
    let (conexao, _) = tokio::task::spawn_blocking(move || {
        Connection::connect_com_foco(config, None, None, Some(FocoDeVoz::novo()), None)
    })
    .await
    .expect("a thread que conecta caiu")
    .unwrap_or_else(|falha| panic!("{nome} não entrou: {falha:?}"));
    conexao
}

async fn ate(prazo: Duration, mut pronto: impl FnMut() -> bool) -> bool {
    let comeco = Instant::now();
    while comeco.elapsed() < prazo {
        if pronto() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    pronto()
}

/// O sinal de `pessoa` como `de_quem_olha` o vê na lista da sala.
fn sinal_de(de_quem_olha: &Connection, pessoa: u64) -> Option<u8> {
    de_quem_olha
        .snapshot()
        .voice_rooms
        .iter()
        .flat_map(|sala| sala.people.iter())
        .find(|alguem| alguem.id == pessoa)
        .map(|alguem| alguem.signal)
}

/// O que uma cena mediu: o sinal de quem ouve como o dono o vê, e o do dono
/// como quem ouve o vê, uma amostra por segundo.
struct Cena {
    de_quem_ouve: Vec<u8>,
    de_quem_fala: Vec<u8>,
}

/// A cena: `perda_na_descida` é a fração que um [`Cano`] tira do que o
/// servidor manda ao membro (zero é um caminho limpo).
async fn cena(cego: bool, perda_na_descida: f64, semente: u64) -> Cena {
    let casa = tempfile::tempdir().unwrap();
    let (endereco, daemon) = servidor(casa.path(), cego).await;
    let cano = Cano::abrir(
        endereco,
        ConfigDoCano {
            ida: Sentido::limpo(),
            volta: Sentido {
                perda: perda_na_descida,
                ..Sentido::limpo()
            },
            semente,
        },
    )
    .await
    .expect("o cano");

    let aparelho_do_dono = format!("cego-fala-{semente}");
    let dono = pela_ffi(endereco, casa.path(), "dono", DONO, &aparelho_do_dono).await;
    if cego {
        assert!(
            ate(PRAZO, || dono
                .snapshot()
                .cego
                .is_some_and(|c| c.tem_a_chave))
            .await,
            "a primeira chave do grupo não nasceu no app do dono"
        );
    }

    let aparelho_do_membro = format!("cego-ouve-{semente}");
    let membro = pela_ffi(
        cano.endereco(),
        casa.path(),
        "membro",
        MEMBRO,
        &aparelho_do_membro,
    )
    .await;
    if cego {
        assert!(
            ate(PRAZO, || membro
                .snapshot()
                .cego
                .is_some_and(|c| c.tem_a_chave))
            .await,
            "o membro não recebeu a chave do grupo: {:?}",
            membro.snapshot().cego
        );
    }
    membro.set_muted(true).expect("mudo");
    let sala = membro.snapshot().voice_rooms[0].id;
    membro
        .enter_voice_room(sala, None)
        .expect("o membro sentou");
    let eu_que_ouco = membro.snapshot().me.expect("o membro sabe quem é");

    dono.set_voice_mode(VoiceMode::Open);
    dono.enter_voice_room(sala, None).expect("o dono sentou");
    let eu_que_falo = dono.snapshot().me.expect("o dono sabe quem é");

    let tocados = || mentira::contagem(&aparelho_do_membro).blocos_com_som;
    assert!(
        ate(PRAZO, || tocados() >= 50).await,
        "a voz do dono não chegou à saída do membro"
    );
    assert!(
        ate(PRAZO, || sinal_de(&dono, eu_que_ouco).is_some()
            && sinal_de(&membro, eu_que_falo).is_some())
        .await,
        "as duas pessoas não se veem na sala"
    );

    let fim = Instant::now() + OBSERVACAO;
    let mut de_quem_ouve = Vec::new();
    let mut de_quem_fala = Vec::new();
    while Instant::now() < fim {
        tokio::time::sleep(Duration::from_secs(1)).await;
        de_quem_ouve.push(sinal_de(&dono, eu_que_ouco).expect("o membro saiu da sala"));
        de_quem_fala.push(sinal_de(&membro, eu_que_falo).expect("o dono saiu da sala"));
    }
    println!(
        "servidor {}, {:.0}% de perda na descida de quem ouve: sinal de quem só ouve {:?}; de quem \
         fala {:?}; telemetria de quem ouve {:?}",
        if cego { "cego" } else { "comum" },
        perda_na_descida * 100.0,
        de_quem_ouve,
        de_quem_fala,
        membro.snapshot().telemetry,
    );

    dono.disconnect();
    membro.disconnect();
    daemon.shutdown();
    Cena {
        de_quem_ouve,
        de_quem_fala,
    }
}

/// O último terço das amostras: o regime, depois de a média móvel assentar.
fn regime(sinais: &[u8]) -> &[u8] {
    sinais.get(sinais.len() * 2 / 3..).unwrap_or(sinais)
}

/// **O defeito do relato, pelo caminho de verdade.** Num servidor cego, com o
/// dono falando com pausas e o portão aberto, o sinal de quem só ouve fica na
/// faixa nominal: nenhum pacote se perdeu.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn num_servidor_cego_a_pausa_de_quem_fala_nao_derruba_o_sinal_de_quem_ouve() {
    let _vaga = vaga::minha();
    let cena = cena(true, 0.0, 41).await;
    for (quem, sinais) in [
        ("quem ouve", &cena.de_quem_ouve),
        ("quem fala", &cena.de_quem_fala),
    ] {
        let pior = regime(sinais).iter().copied().min().unwrap();
        assert!(
            pior >= NOMINAL_FLOOR,
            "num caminho limpo, o sinal de {quem} caiu para {pior} no regime: {sinais:?}"
        );
    }
}

/// O controle: a mesma cena num servidor comum, onde o quadro calado chega e
/// é decodificado. Se esta reprovar, o defeito não é do servidor cego.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn num_servidor_comum_a_mesma_cena_fica_na_faixa_nominal() {
    let _vaga = vaga::minha();
    let cena = cena(false, 0.0, 42).await;
    let pior = regime(&cena.de_quem_ouve).iter().copied().min().unwrap();
    assert!(
        pior >= NOMINAL_FLOOR,
        "num servidor comum, o sinal de quem ouve caiu para {pior}: {:?}",
        cena.de_quem_ouve
    );
}

/// **O aviso verdadeiro continua aceso.** O mesmo servidor cego, as mesmas
/// pausas, e dez por cento de perda de verdade no que o servidor manda ao
/// membro: o sinal dele cai abaixo do limiar que acende a frase
/// (`seele_ffi::qualidade::ACENDE_ABAIXO_DE`), e o de quem fala não.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn num_servidor_cego_a_perda_de_verdade_continua_derrubando_o_sinal() {
    let _vaga = vaga::minha();
    let cena = cena(true, 0.10, 43).await;
    let melhor = regime(&cena.de_quem_ouve).iter().copied().max().unwrap();
    assert!(
        melhor < seele_ffi::qualidade::ACENDE_ABAIXO_DE,
        "com 10% de perda na descida, o sinal de quem ouve ficou em {melhor}: {:?}",
        cena.de_quem_ouve
    );
    let pior = regime(&cena.de_quem_fala).iter().copied().min().unwrap();
    assert!(
        pior >= NOMINAL_FLOOR,
        "a perda era só da descida de quem ouve, e o sinal de quem fala caiu para {pior}: {:?}",
        cena.de_quem_fala
    );
}
