//! **O roteiro do dono contra um `seeled` de verdade** (2.0.5, protocolo 19).
//!
//! Ignorado por padrão: precisa de um `seeled` no ar, como a frota o sobe
//! (`--cego --proprietario <impressão> [::]:<porta> --anunciar --mods <pasta>`,
//! `SEELE_DB` em arquivo), e do catálogo em `https://mods.seele.sh`. Roda
//! assim:
//!
//! ```text
//! SEELE_E2E_ENDERECO=127.0.0.1:9412 \
//! SEELE_E2E_CASA=/caminho/da/casa/do/dono \
//! SEELE_E2E_MODS='seele/estilo@5.0.1@<hash>,seele/multiplayer@1.1.0@<hash>' \
//!   cargo test -p seele-conformance --test e2e_mods_na_frota -- --ignored --nocapture
//! ```
//!
//! `SEELE_E2E_CASA` é a casa cuja identidade o `--proprietario` declara
//! (`seele_ffi::impressao_desta_maquina`). O roteiro:
//!
//! 1. uma visita entra, não se vê dona e é recusada (`NaoEODono`);
//! 2. o dono entra, se vê dono num servidor 19 e pede o conjunto: o servidor
//!    busca no catálogo, responde `Definido` e derruba com `ModsMudaram`;
//! 3. com o sim gravado (como a ponte do app grava), o dono volta, e as ações
//!    que cada MOD declara aparecem nas permissões dele: a metade de servidor
//!    de cada MOD rodou no `seeled`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::print_stdout,
    reason = "num roteiro, o pânico é o relatório e a saída é o registro"
)]

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use seele_ffi::{
    ConnectConfig, Connection, DesfechoDoConjunto, EndReason, Event, EventListener, ModDoConjunto,
    RecusaDoConjunto,
};

#[derive(Default)]
struct Ouvido {
    desfechos: Mutex<Vec<DesfechoDoConjunto>>,
    fim: Mutex<Option<EndReason>>,
}

impl EventListener for Ouvido {
    fn on_event(&self, event: Event) {
        match event {
            Event::ConjuntoDeMods(desfecho) => self.desfechos.lock().unwrap().push(desfecho),
            Event::Ended { reason } => *self.fim.lock().unwrap() = Some(reason),
            _ => {}
        }
    }
}

fn ate<T>(prazo: Duration, mut pronto: impl FnMut() -> Option<T>) -> Option<T> {
    let fim = Instant::now() + prazo;
    while Instant::now() < fim {
        if let Some(valor) = pronto() {
            return Some(valor);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    pronto()
}

fn entrar(endereco: &str, casa: &str, apelido: &str) -> (Arc<Connection>, Arc<Ouvido>) {
    let (conexao, _) = Connection::connect(ConnectConfig {
        server: endereco.to_owned(),
        alternate_servers: Vec::new(),
        nickname: apelido.to_owned(),
        home: casa.to_owned(),
        join_secret: None,
        expected_fingerprint: None,
        codigo_esperado: None,
        bilhete: None,
        audio: false,
        capture_device: None,
        playback_device: None,
        relays: None,
    })
    .expect("entrar");
    let ouvido = Arc::new(Ouvido::default());
    conexao.subscribe(Arc::clone(&ouvido) as Arc<dyn EventListener>);
    (conexao, ouvido)
}

fn suas(conexao: &Connection) -> seele_ffi::cargos::SuasPermissoes {
    ate(Duration::from_secs(15), || conexao.cargos_na_tela().suas)
        .expect("o servidor não disse as permissões de quem entrou")
}

#[test]
#[ignore = "precisa de um seeled no ar e do catálogo; ver o cabeçalho"]
fn o_dono_liga_os_mods_do_catalogo_num_seeled_de_verdade() {
    let endereco = std::env::var("SEELE_E2E_ENDERECO").expect("SEELE_E2E_ENDERECO");
    let casa = std::env::var("SEELE_E2E_CASA").expect("SEELE_E2E_CASA");
    let mods: Vec<ModDoConjunto> = std::env::var("SEELE_E2E_MODS")
        .expect("SEELE_E2E_MODS")
        .split(',')
        .map(|item| {
            let partes: Vec<&str> = item.split('@').collect();
            ModDoConjunto {
                id: partes[0].to_owned(),
                versao: partes[1].to_owned(),
                hash: partes[2].to_owned(),
            }
        })
        .collect();

    // 1. A visita.
    let casa_da_visita = tempfile::tempdir().unwrap();
    let (visita, ouvido) = entrar(&endereco, casa_da_visita.path().to_str().unwrap(), "visita");
    assert!(!suas(&visita).proprietario, "a visita se viu dona");
    visita
        .definir_conjunto_de_mods(mods.clone(), String::new())
        .unwrap();
    let recusa = ate(Duration::from_secs(15), || {
        ouvido.desfechos.lock().unwrap().pop()
    })
    .expect("a visita não teve resposta");
    println!("visita: {recusa:?}");
    assert!(matches!(
        recusa,
        DesfechoDoConjunto::Recusado {
            motivo: RecusaDoConjunto::NaoEODono,
            ..
        }
    ));
    visita.disconnect();

    // 2. O dono.
    let (dono, ouvido) = entrar(&endereco, &casa, "dono");
    assert!(suas(&dono).proprietario, "o dono declarado não se viu dono");
    assert!(
        dono.servidor_muda_mods_a_distancia(),
        "o seeled não fala o 19"
    );
    let inicio = Instant::now();
    dono.definir_conjunto_de_mods(mods.clone(), String::new())
        .unwrap();
    let desfecho = ate(Duration::from_secs(180), || {
        ouvido.desfechos.lock().unwrap().pop()
    })
    .expect("o seeled não respondeu ao pedido do dono");
    println!("dono: {desfecho:?} em {:?}", inicio.elapsed());
    let DesfechoDoConjunto::Definido { identidade } = desfecho else {
        panic!("o seeled recusou o conjunto: {desfecho:?}");
    };
    let fim = ate(Duration::from_secs(15), || *ouvido.fim.lock().unwrap());
    println!("dono: a sessão acabou com {fim:?}");
    assert_eq!(
        fim,
        Some(EndReason::ModsMudaram),
        "o dono não caiu com o conjunto novo"
    );

    // 3. A volta, com o sim (o que a ponte do app grava antes do evento).
    seele_ffi::mods::aceitar(&casa, &endereco, &identidade).unwrap();
    let (dono, _) = entrar(&endereco, &casa, "dono");
    let declaradas = ate(Duration::from_secs(30), || {
        let de_mods = suas(&dono).de_mods;
        mods.iter()
            .all(|m| de_mods.iter().any(|chave| chave.mod_id == m.id))
            .then_some(de_mods)
    })
    .expect("as ações dos MODs não apareceram: a metade de servidor não rodou");
    for chave in &declaradas {
        println!("rodando no seeled: {} → {}", chave.mod_id, chave.acao);
    }
    dono.disconnect();
}

/// A impressão da casa do dono, para o `--proprietario` do `seeled`:
/// `SEELE_E2E_CASA=… cargo test … impressao_da_casa -- --ignored --nocapture`.
#[test]
#[ignore = "ajuda do roteiro; ver o cabeçalho"]
fn impressao_da_casa() {
    let casa = std::env::var("SEELE_E2E_CASA").expect("SEELE_E2E_CASA");
    println!(
        "IMPRESSAO={}",
        seele_ffi::impressao_desta_maquina(&casa).unwrap()
    );
}

/// **O catálogo fora do ar, com o binário de verdade**: suba o `seeled` com
/// `HTTPS_PROXY=http://127.0.0.1:1` (o cliente HTTP dele obedece) e uma pasta
/// de MODs vazia. O dono lê `CatalogoForaDoAr` com o MOD, continua dentro, e
/// nada muda.
#[test]
#[ignore = "precisa de um seeled no ar sem saída para o catálogo; ver o cabeçalho"]
fn com_o_catalogo_fora_o_dono_le_a_recusa_e_nada_muda() {
    let endereco = std::env::var("SEELE_E2E_ENDERECO").expect("SEELE_E2E_ENDERECO");
    let casa = std::env::var("SEELE_E2E_CASA").expect("SEELE_E2E_CASA");
    let mods: Vec<ModDoConjunto> = std::env::var("SEELE_E2E_MODS")
        .expect("SEELE_E2E_MODS")
        .split(',')
        .map(|item| {
            let partes: Vec<&str> = item.split('@').collect();
            ModDoConjunto {
                id: partes[0].to_owned(),
                versao: partes[1].to_owned(),
                hash: partes[2].to_owned(),
            }
        })
        .collect();
    let (dono, ouvido) = entrar(&endereco, &casa, "dono");
    assert!(suas(&dono).proprietario);
    dono.definir_conjunto_de_mods(mods, String::new()).unwrap();
    let desfecho = ate(Duration::from_secs(120), || {
        ouvido.desfechos.lock().unwrap().pop()
    })
    .expect("o seeled não respondeu");
    println!("dono, com o catálogo fora: {desfecho:?}");
    assert!(matches!(
        desfecho,
        DesfechoDoConjunto::Recusado {
            motivo: RecusaDoConjunto::CatalogoForaDoAr,
            ..
        }
    ));
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(
        *ouvido.fim.lock().unwrap(),
        None,
        "a recusa derrubou o dono"
    );
    dono.disconnect();
}

/// **Um `seeled` anterior à 2.0.5 com o app novo**: suba o `seeled` 2.0.4
/// com a unidade nova (`--mods <pasta>` depois do endereço, que ele ignora).
/// O app vê que o servidor não fala o 19 (a tela diz «precisa atualizar») e o
/// pedido não sai: `ServidorAntigo`, sem nada escrito no fio.
#[test]
#[ignore = "precisa de um seeled 2.0.4 no ar; ver o cabeçalho"]
fn um_seeled_antigo_diz_que_precisa_atualizar() {
    let endereco = std::env::var("SEELE_E2E_ENDERECO").expect("SEELE_E2E_ENDERECO");
    let casa = std::env::var("SEELE_E2E_CASA").expect("SEELE_E2E_CASA");
    let (dono, _) = entrar(&endereco, &casa, "dono");
    assert!(suas(&dono).proprietario, "o dono declarado não se viu dono");
    println!("protocolo negociado: {}", dono.protocolo_negociado());
    assert!(
        !dono.servidor_muda_mods_a_distancia(),
        "um seeled 2.0.4 disse que fala o 19"
    );
    let recusa = dono.definir_conjunto_de_mods(Vec::new(), String::new());
    println!("pedido ao seeled antigo: {recusa:?}");
    assert!(matches!(
        recusa,
        Err(seele_ffi::ConnectionError::ServidorAntigo { exige: 19, .. })
    ));
    dono.disconnect();
}
