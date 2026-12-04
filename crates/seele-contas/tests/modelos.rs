//! Os modelos dos e-mails dentro do crate (`src/correio/modelos/`) e os
//! exemplos dos testes (`tests/emails/`) são cópias do protótipo aprovado
//! (`prototipos-email/`). Enquanto o protótipo estiver no repositório, as
//! cópias têm de ser iguais a ele, byte a byte: mudou lá (`gerar.mjs`), copia
//! aqui.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::path::Path;

const EMAILS: [&str; 6] = [
    "1-confirmar",
    "2-ja-tem-conta",
    "3-entrada-nova",
    "4-senha-trocada",
    "5-conta-apagada",
    "6-servidor-dormindo",
];

#[test]
fn as_copias_batem_com_o_prototipo() {
    let crate_ = Path::new(env!("CARGO_MANIFEST_DIR"));
    let prototipo = crate_.join("../../prototipos-email");
    if !prototipo.is_dir() {
        eprintln!("sem prototipos-email/: nada a comparar");
        return;
    }
    let mut pares = vec![(
        prototipo.join("imagens/chama@2x.png"),
        crate_.join("src/correio/modelos/chama@2x.png"),
    )];
    for email in EMAILS {
        for (pasta_modelo, pasta_exemplo, extensao) in [
            ("modelos/html", "html", "html"),
            ("modelos/texto", "texto", "txt"),
        ] {
            let arquivo = format!("{email}.{extensao}");
            pares.push((
                prototipo.join(pasta_modelo).join(&arquivo),
                crate_.join("src/correio/modelos").join(&arquivo),
            ));
            pares.push((
                prototipo.join(pasta_exemplo).join(&arquivo),
                crate_.join("tests/emails").join(&arquivo),
            ));
        }
    }
    for (original, copia) in pares {
        assert_eq!(
            std::fs::read(&original).unwrap(),
            std::fs::read(&copia).unwrap(),
            "{} difere de {}",
            copia.display(),
            original.display()
        );
    }
}
