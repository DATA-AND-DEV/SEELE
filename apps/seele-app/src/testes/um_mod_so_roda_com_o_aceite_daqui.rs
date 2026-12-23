//! **Um MOD só roda num servidor depois do sim dado ali** (22/12/2026).
//!
//! Quem pede o aceite no aperto de mão é o servidor. Um que não pedia via o app
//! carregar, sem pergunta nenhuma, qualquer MOD da lista dele que já estivesse
//! neste computador.
use super::{conferir_a_lista, foi_aceito};
use seele_ffi::mods::{aceitar, identidade_da_lista, ModDaLista};

const AQUI: &str = "203.0.113.7:8383";
const ALI: &str = "203.0.113.8:8383";

fn um(id: &str, hash: &str) -> ModDaLista {
    ModDaLista {
        id: id.into(),
        version: "1.0.0".into(),
        hash: hash.into(),
    }
}

#[test]
fn so_a_lista_aceita_neste_servidor_roda() {
    let casa = tempfile::tempdir().expect("pasta");
    let casa = casa.path().to_str().expect("caminho");
    let lista = || vec![um("a/um", "h1"), um("b/dois", "h2")];

    // O servidor que não pediu aceite.
    let (disse, aceitos) = conferir_a_lista(casa, Some(AQUI), 1, lista());
    assert!(!disse.aceito && !foi_aceito(aceitos.as_ref(), 1, "a/um", "h1"));

    // Com o sim, roda; a ordem em que o servidor lista não conta.
    aceitar(casa, AQUI, &disse.conjunto).expect("o sim");
    let trocada: Vec<_> = lista().into_iter().rev().collect();
    let (disse, aceitos) = conferir_a_lista(casa, Some(AQUI), 1, trocada);
    assert!(disse.aceito && foi_aceito(aceitos.as_ref(), 1, "a/um", "h1"));
    // Só o que está na lista, com aquele conteúdo, e só nesta sessão.
    assert!(!foi_aceito(aceitos.as_ref(), 1, "a/um", "outro"));
    assert!(!foi_aceito(aceitos.as_ref(), 1, "c/tres", "h1"));
    assert!(!foi_aceito(aceitos.as_ref(), 2, "a/um", "h1"));
    // Reconectou: conferida de novo, vale sem perguntar.
    let (disse, aceitos) = conferir_a_lista(casa, Some(AQUI), 2, lista());
    assert!(disse.aceito && foi_aceito(aceitos.as_ref(), 2, "b/dois", "h2"));

    // A lista trocada depois da entrada, e o conteúdo trocado sob o mesmo nome.
    for outra in [
        vec![um("a/um", "h1")],
        vec![um("a/um", "h1"), um("b/dois", "h9")],
        vec![um("a/um", "h1"), um("b/dois", "h2"), um("c/tres", "h3")],
    ] {
        let (disse, aceitos) = conferir_a_lista(casa, Some(AQUI), 2, outra);
        assert!(!disse.aceito && !foi_aceito(aceitos.as_ref(), 2, "a/um", "h1"));
    }
    // Outro servidor com os mesmos MODs, e uma sessão sem endereço.
    for alvo in [Some(ALI), None] {
        let (disse, aceitos) = conferir_a_lista(casa, alvo, 3, lista());
        assert!(!disse.aceito && !foi_aceito(aceitos.as_ref(), 3, "a/um", "h1"));
    }
    // Sem MOD nenhum não há o que perguntar.
    assert!(conferir_a_lista(casa, Some(ALI), 3, Vec::new()).0.aceito);
}

/// A identidade é a do aperto de mão, a que os aceites da 2.0.7 e da 2.0.8 têm
/// gravada, e a que a página calcula (`identidadeDaListaWeb`, `ponte-web.js`).
#[test]
fn a_identidade_e_a_dos_aceites_ja_guardados() {
    assert_eq!(
        identidade_da_lista(&[um("b/dois", "h2"), um("a/um", "h1")]),
        "d2320c7ab3dbe7e7e1155157219b0160167f47209a4ab08b6b13d1357a30618e"
    );
    assert_eq!(
        identidade_da_lista(&[]),
        "af5570f5a1810b7af78caf4bc70a660f0df51e42baf91d4de5b2328de0e83dfc"
    );
}
