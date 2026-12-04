//! O fuzz do convite `seele://`.
//!
//! O texto chega colado de uma conversa, de quem quer que tenha mandado o
//! link, e o que sai dele termina num `connect` e num `send_to`
//! (`seele_proto::uri`, «Tudo é validado antes de virar `Convite`»). É entrada
//! que ninguém confere antes de chegar aqui.
//!
//! Rode com: cargo +nightly fuzz run uri fuzz/corpus/uri fuzz/sementes/uri
//!
//! A pasta de corpus vem primeiro de propósito: o libFuzzer grava o que acha
//! na primeira pasta que recebe, e `fuzz/sementes/` é versionada e conferida
//! byte a byte por `crates/seele-proto/tests/sementes_do_fuzz.rs`.

#![no_main]

use libfuzzer_sys::fuzz_target;
use seele_proto::uri::{
    analisar, analisar_no_navegador, codigo_do_link, convite_por_nome_do_texto,
    link_curto_do_texto, ErroDoLinkCurto, LIMITE_DE_ALVOS,
};

/// A origem dos testes, de mentira, e não a do produto
/// (`ORIGEM_DO_NAVEGADOR`). Precisa ser a mesma de `fuzz/sementes/uri/navegador`.
const ORIGEM: &str = "origem.invalid";

fuzz_target!(|dados: &[u8]| {
    // O convite é texto. Bytes que não são UTF-8 não chegam a `analisar`: quem
    // cola um link entrega uma `&str`.
    let Ok(texto) = std::str::from_utf8(dados) else {
        return;
    };

    // O link da sala: só não pode entrar em pânico.
    let _ = codigo_do_link(texto);

    // O link curto (ADR 0069): o que o SEELE escreve dele é lido de volta
    // igual.
    if let Some(Ok(lido)) = link_curto_do_texto(texto, ORIGEM) {
        let escrito = lido
            .no_navegador(ORIGEM, "/")
            .expect("o link curto aceito tem um token que a leitura aceita");
        let relido = link_curto_do_texto(&escrito, ORIGEM)
            .expect("o link curto que o SEELE escreve é um link curto")
            .expect("e ele se abre");
        assert_eq!(relido, lido);
        // E o convite curto (emenda de 30/11/2026): o mesmo link curto, no
        // esquema do app, também volta igual.
        let do_app = lido
            .link_do_app()
            .expect("o link curto aceito tem um token que a leitura aceita");
        let relido = link_curto_do_texto(&do_app, ORIGEM)
            .expect("o convite curto que o SEELE escreve é um link curto")
            .expect("e ele se abre");
        assert_eq!(relido, lido);
    }

    // **Nenhum convite com endereço vira código** (revisão do pacote C): um
    // `seele://` que o `analisar` lê com impressão, outros endereços, bilhete
    // ou porta, ou não é link curto, ou é o código misturado com o endereço,
    // que a leitura recusa.
    if texto.trim().starts_with("seele://") {
        if let Ok(convite) = analisar(texto) {
            let com_endereco = convite.impressao_digital.is_some()
                || !convite.alternativos.is_empty()
                || convite.bilhete.is_some()
                || convite.alvo.contains(':');
            if com_endereco {
                assert!(
                    matches!(
                        link_curto_do_texto(texto, ORIGEM),
                        None | Some(Err(ErroDoLinkCurto::MisturaComEndereco))
                    ),
                    "um convite com endereço virou código: {texto}"
                );
            }
        }
    }

    // **O convite por nome** (emenda de 03/12/2026): o que o SEELE escreve
    // dele volta igual, e um texto nunca é nome e código ao mesmo tempo.
    if let Some(Ok(lido)) = convite_por_nome_do_texto(texto) {
        assert!(
            link_curto_do_texto(texto, ORIGEM).is_none(),
            "um texto virou nome e código: {texto}"
        );
        let escrito = lido
            .link_do_app()
            .expect("o nome aceito tem um token que a leitura aceita");
        let relido = convite_por_nome_do_texto(&escrito)
            .expect("o convite por nome que o SEELE escreve é um nome")
            .expect("e ele se abre");
        assert_eq!(relido, lido);
    }

    // **Nenhum convite com endereço vira nome**: com impressão, outros
    // endereços, bilhete ou porta, o `seele://` nunca é lido como nome.
    if texto.trim().starts_with("seele://") {
        if let Ok(convite) = analisar(texto) {
            let com_endereco = convite.impressao_digital.is_some()
                || !convite.alternativos.is_empty()
                || convite.bilhete.is_some()
                || convite.alvo.contains(':')
                || convite.alvo.contains('.');
            if com_endereco {
                assert!(
                    convite_por_nome_do_texto(texto).is_none(),
                    "um convite com endereço virou nome: {texto}"
                );
            }
        }
    }

    // A forma do navegador (ADR 0057; desde a 0.17, sem `wh=` nem `ate=`,
    // ADR 0063): o que o SEELE escreve dela é lido de volta igual.
    if let Ok(lido) = analisar_no_navegador(texto, ORIGEM) {
        assert!(lido.convite.alternativos.len() < LIMITE_DE_ALVOS);
        let escrito = lido
            .convite
            .no_navegador(ORIGEM, "/e")
            .expect("o link do navegador aceito tem fp");
        let relido = analisar_no_navegador(&escrito, ORIGEM)
            .expect("o link do navegador que o SEELE escreve tem de ser lido de volta");
        assert_eq!(relido, lido);
    }

    let Ok(convite) = analisar(texto) else {
        // Recusar é sempre aceitável. O que não é aceitável é entrar em pânico,
        // e chegar aqui prova que não houve.
        return;
    };

    // O teto de endereços vale para o que entra, e não só para o que se monta.
    assert!(convite.alternativos.len() < LIMITE_DE_ALVOS);

    // O link que o SEELE escreve a partir de um convite aceito é lido de volta
    // como o mesmo convite. Uma diferença aqui é o mesmo link levando duas
    // pessoas a dois lugares diferentes, conforme quem o reescreveu no meio.
    let escrito = convite.to_string();
    let relido =
        analisar(&escrito).expect("o convite que o SEELE escreve tem de ser lido de volta");
    assert_eq!(relido, convite);
});
