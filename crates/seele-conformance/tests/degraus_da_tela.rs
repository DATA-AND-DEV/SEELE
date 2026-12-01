//! **Os degraus da tela do navegador são os do desktop** (Tarefa 3.10 da F4).
//!
//! Até a unificação, o `seele_web::tela` tinha cópias das três resoluções, das
//! quatro cadências, do teto de banda padrão e do `medidas_para` do
//! `seele_video::codec`, e este arquivo as comparava valor a valor. Agora a
//! tabela e as contas moram num lugar só, `seele_proto::degraus`, e o que
//! sobra para conferir é a ligação do `seele_video` a ela: os enums dele
//! (`Resolucao`, `Cadencia`, reexportados pelo `seele-core`) dizem os números da
//! tabela, na mesma ordem, e a escolha «para baixo» do desktop
//! (`Resolucao::ate`, `Cadencia::ate`, que a FFI usa) cai no mesmo degrau da do
//! navegador (`degrau_ate`, `cadencia_ate`, que o `seele_web::tela` usa).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use seele_core::degraus;
use seele_core::{Cadencia, Resolucao};

#[test]
fn os_enums_do_desktop_dizem_a_tabela_unica() {
    let do_desktop: Vec<(u32, u32)> = Resolucao::TODAS
        .iter()
        .map(|degrau| {
            (
                u32::try_from(degrau.largura()).unwrap(),
                u32::try_from(degrau.altura()).unwrap(),
            )
        })
        .collect();
    assert_eq!(degraus::DEGRAUS.to_vec(), do_desktop);
    let cadencias: Vec<u32> = Cadencia::TODAS.iter().map(|c| c.hz()).collect();
    assert_eq!(degraus::CADENCIAS.to_vec(), cadencias);
    assert_eq!(seele_core::TETO_DA_PROVA_BPS, degraus::TETO_DA_PROVA_BPS);
    assert_eq!(
        seele_web::tela::PISO_DE_BANDA_BPS,
        degraus::TETO_DA_PROVA_BPS
    );
    assert_eq!(
        seele_ffi::CODEC_DA_CAMERA,
        seele_web::tela::CODEC_DO_NAVEGADOR
    );
}

#[test]
fn a_escolha_do_desktop_cai_no_degrau_do_navegador() {
    for pedido in [
        0, 1, 7, 8, 14, 15, 29, 30, 59, 60, 61, 539, 540, 719, 720, 1079, 1080, 4000,
    ] {
        let resolucao = Resolucao::ate(pedido);
        assert_eq!(
            (
                u32::try_from(resolucao.largura()).unwrap(),
                u32::try_from(resolucao.altura()).unwrap(),
            ),
            degraus::degrau_ate(pedido),
            "a altura máxima {pedido}"
        );
        assert_eq!(
            Cadencia::ate(pedido).hz(),
            degraus::cadencia_ate(pedido),
            "os quadros máximos {pedido}"
        );
    }
}

#[test]
fn as_medidas_do_desktop_sao_as_da_tabela_unica() {
    for degrau in Resolucao::TODAS {
        for (largura, altura) in [
            (0, 0),
            (1920, 1080),
            (3024, 1964),
            (1080, 1920),
            (5120, 1440),
            (1, 1),
        ] {
            let do_desktop = seele_core::medidas_para(degrau, largura, altura);
            let da_tabela = degraus::medidas_para(
                (
                    u32::try_from(degrau.largura()).unwrap(),
                    u32::try_from(degrau.altura()).unwrap(),
                ),
                u32::try_from(largura).unwrap(),
                u32::try_from(altura).unwrap(),
            );
            assert_eq!(
                (
                    usize::try_from(da_tabela.0).unwrap(),
                    usize::try_from(da_tabela.1).unwrap()
                ),
                do_desktop,
                "o degrau {degrau:?} numa fonte {largura}×{altura}"
            );
        }
    }
}
