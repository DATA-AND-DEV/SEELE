//! **O dono muda os MODs do servidor à distância** (protocolo 19, 2.0.5) —
//! servidor de verdade contra a `Connection` de verdade do app.
//!
//! O que a costura prova, ponta a ponta: o app pergunta «sou o dono? o
//! servidor fala o 19?» (`cargos_na_tela().suas`,
//! `servidor_muda_mods_a_distancia`), manda pelo `seele-ffi` → `seele-core` →
//! fio, o `seeled` (com `--mods` e `--proprietario`) confere e responde, e a
//! resposta volta como `Event::ConjuntoDeMods` pela redução da sessão. O
//! caminho do catálogo assinado em si (baixar, conferir, guardar, ligar) tem a
//! prova dele em `seele-server/tests/conjunto_a_distancia.rs`; aqui o
//! catálogo fica fora do ar de propósito, que é uma das recusas.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "num teste, o pânico é o relatório"
)]

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::Result;
use seele_ffi::{
    ConnectConfig, Connection, DesfechoDoConjunto, Event, EventListener, ModDoConjunto,
    RecusaDoConjunto,
};
use seele_server::mods::a_distancia::{FonteDoCatalogo, CHAVE_DO_CATALOGO};
use seele_server::persistence::Location;
use seele_server::{Daemon, ServerConfig};

mod vaga;

const PRAZO: Duration = Duration::from_secs(15);

fn casa(marca: &str) -> String {
    let mut caminho = std::env::temp_dir();
    caminho.push(format!("seele-conjunto-{marca}-{}", std::process::id()));
    caminho.to_string_lossy().into_owned()
}

/// Sobe como a frota: banco em arquivo, o dono declarado pela impressão da
/// máquina `dono`, os MODs numa pasta, e um catálogo que não responde.
async fn servidor(pasta: &std::path::Path, dono: &str) -> Result<(SocketAddr, Arc<Daemon>)> {
    let fora = std::net::TcpListener::bind("127.0.0.1:0")?;
    let endereco_fora = format!("http://{}", fora.local_addr()?);
    drop(fora);
    let config = ServerConfig {
        name: "Casa".into(),
        listen: SocketAddr::from(([127, 0, 0, 1], 0)),
        database: Location::File(pasta.join("seele.db")),
        proprietario: Some(seele_ffi::impressao_desta_maquina(&casa(dono))?),
        mods_dir: Some(seele_server::mods::instalar::raizes_de_um_mundo(
            &pasta.join("mods"),
        )),
        catalogo_de_mods: FonteDoCatalogo {
            endereco: endereco_fora,
            chave: CHAVE_DO_CATALOGO.to_owned(),
        },
        ..ServerConfig::default()
    };
    let daemon = Arc::new(Daemon::bind(config).await?);
    let endereco = daemon.local_addr()?;
    let atendendo = Arc::clone(&daemon);
    tokio::spawn(async move {
        let _ = atendendo.run().await;
    });
    Ok((endereco, daemon))
}

/// Guarda os desfechos do conjunto que chegam a esta conexão.
#[derive(Default)]
struct Desfechos(Mutex<Vec<DesfechoDoConjunto>>);

impl EventListener for Desfechos {
    fn on_event(&self, event: Event) {
        if let Event::ConjuntoDeMods(desfecho) = event {
            self.0.lock().unwrap().push(desfecho);
        }
    }
}

impl Desfechos {
    fn esperar(&self) -> DesfechoDoConjunto {
        let fim = Instant::now() + PRAZO;
        while Instant::now() < fim {
            if let Some(desfecho) = self.0.lock().unwrap().pop() {
                return desfecho;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("o servidor não respondeu ao pedido do conjunto");
    }
}

async fn entrar(endereco: SocketAddr, marca: &str) -> (Arc<Connection>, Arc<Desfechos>) {
    let home = casa(marca);
    let apelido = marca.to_owned();
    let conexao = tokio::task::spawn_blocking(move || {
        Connection::connect(ConnectConfig {
            server: endereco.to_string(),
            alternate_servers: Vec::new(),
            nickname: apelido,
            home,
            join_secret: None,
            expected_fingerprint: None,
            codigo_esperado: None,
            bilhete: None,
            audio: false,
            capture_device: None,
            playback_device: None,
            relays: None,
        })
        .map(|(conexao, _)| conexao)
    })
    .await
    .unwrap()
    .expect("entrar");
    let desfechos = Arc::new(Desfechos::default());
    conexao.subscribe(Arc::clone(&desfechos) as Arc<dyn EventListener>);
    (conexao, desfechos)
}

/// Espera o `SuasPermissoes` da entrada: «sou o dono?» como a tela pergunta.
fn sou_o_dono(conexao: &Connection) -> bool {
    let fim = Instant::now() + PRAZO;
    while Instant::now() < fim {
        if let Some(suas) = conexao.cargos_na_tela().suas {
            return suas.proprietario;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("o servidor não disse as permissões de quem entrou");
}

fn um_mod() -> ModDoConjunto {
    ModDoConjunto {
        id: "seele/multiplayer".into(),
        versao: "1.1.0".into(),
        hash: "21".repeat(32),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn o_dono_pede_pelo_app_e_le_o_desfecho_e_a_visita_e_recusada() {
    let _vaga = vaga::minha();
    for marca in ["dono", "visita"] {
        let _ = std::fs::remove_dir_all(casa(marca));
    }
    let pasta = tempfile::tempdir().unwrap();
    let (endereco, daemon) = servidor(pasta.path(), "dono").await.unwrap();

    // **O dono**: a tela pergunta, e o servidor diz que ele é o dono e fala o 19.
    let (dono, desfechos) = entrar(endereco, "dono").await;
    assert!(sou_o_dono(&dono), "o dono declarado não se viu dono");
    assert!(
        dono.servidor_muda_mods_a_distancia(),
        "um servidor 2.0.5 não disse que fala o 19"
    );

    // Catálogo fora do ar: a recusa com o motivo e o MOD, e nada muda.
    dono.definir_conjunto_de_mods(vec![um_mod()], String::new())
        .unwrap();
    match desfechos.esperar() {
        DesfechoDoConjunto::Recusado { motivo, mod_id, .. } => {
            assert_eq!(motivo, RecusaDoConjunto::CatalogoForaDoAr);
            assert_eq!(mod_id, "seele/multiplayer");
        }
        outro => panic!("o catálogo fora do ar não foi uma recusa: {outro:?}"),
    }
    let atual = {
        let banco = daemon.server().persistence.lock().await;
        assert!(seele_server::persistence::mods::enabled(&banco)
            .unwrap()
            .is_empty());
        seele_server::mods::anuncio::conjunto_exigido(&banco)
            .unwrap()
            .identidade
    };

    // A base velha: o servidor diz qual é a atual.
    dono.definir_conjunto_de_mods(Vec::new(), "ab".repeat(32))
        .unwrap();
    assert_eq!(
        desfechos.esperar(),
        DesfechoDoConjunto::Recusado {
            motivo: RecusaDoConjunto::ConjuntoMudou,
            mod_id: String::new(),
            atual: atual.clone(),
        }
    );

    // O conjunto vazio sobre a base certa: definido, sem catálogo nenhum.
    dono.definir_conjunto_de_mods(Vec::new(), atual.clone())
        .unwrap();
    assert_eq!(
        desfechos.esperar(),
        DesfechoDoConjunto::Definido { identidade: atual }
    );

    // **A visita**: a tela não oferece, e o servidor recusa se ela pedir.
    let (visita, desfechos_da_visita) = entrar(endereco, "visita").await;
    assert!(!sou_o_dono(&visita), "a visita se viu dona");
    visita
        .definir_conjunto_de_mods(vec![um_mod()], String::new())
        .unwrap();
    assert_eq!(
        desfechos_da_visita.esperar(),
        DesfechoDoConjunto::Recusado {
            motivo: RecusaDoConjunto::NaoEODono,
            mod_id: String::new(),
            atual: String::new(),
        }
    );
    // E a recusa foi só a ela.
    std::thread::sleep(Duration::from_millis(300));
    assert!(
        desfechos.0.lock().unwrap().is_empty(),
        "o dono ouviu a recusa da visita"
    );

    dono.disconnect();
    visita.disconnect();
}
