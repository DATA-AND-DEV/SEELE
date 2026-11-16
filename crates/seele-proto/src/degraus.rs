//! **Os degraus da tela e da câmera**: as três resoluções, as quatro cadências,
//! o teto de banda padrão e as contas puras sobre eles, num lugar só.
//!
//! Nada daqui cruza o fio. Mora neste crate porque é o único que os dois
//! lados que codificam podem ver (`xtask/src/check_deps.rs`): o
//! `seele-video`, que carrega o módulo do Cisco e não vai para o `wasm`, e o
//! `seele-web`, que é o `wasm`. Antes, o `seele_web::tela` tinha cópias dos
//! números e do `medidas_para` do `seele_video::codec`, e a conformidade
//! (`degraus_da_tela.rs`) as prendia ao original; agora os dois leem daqui, e
//! os enums do `seele_video` (`Resolucao`, `Cadencia`) dizem os números desta
//! tabela.
//!
//! **Por que três e quatro, e por que estes**, está nos documentos de
//! `seele_video::codec::Resolucao` e `Cadencia` (o §5 do desenho da tela).

/// As três resoluções do §5, da menor para a maior, em (largura, altura): a
/// `seele_video::codec::Resolucao::TODAS`.
pub const DEGRAUS: [(u32, u32); 3] = [(960, 540), (1280, 720), (1920, 1080)];

/// As quatro cadências, da menor para a maior, em quadros por segundo: a
/// `seele_video::codec::Cadencia::TODAS`.
pub const CADENCIAS: [u32; 4] = [8, 15, 30, 60];

/// O único teto de banda que alguém mediu, em bits por segundo: o padrão
/// quando quem compartilha não escolheu um. Ver
/// `seele_video::codec::TETO_DA_PROVA_BPS`, que é este.
pub const TETO_DA_PROVA_BPS: u32 = 1_200_000;

/// **O H.264 que a casca codifica** (o `VideoEncoder` do navegador e o da
/// janela do app), na forma que o `VideoEncoder` pede: Baseline (`42`,
/// `profile_idc` 66), com as restrições que o fazem decodificar em qualquer
/// leitor de Baseline (`E0`), no nível 4.0 (`28`). É o
/// `ScreenCodec::H264Baseline` que a abertura anuncia, medido no Chromium e no
/// Safari, e o OpenH264 do desktop o decodifica.
///
/// Quem decide o perfil é quem escreve a abertura, e a casca não escreve
/// perfil nenhum à mão: o `seele_web::tela::CODEC_DO_NAVEGADOR` e o
/// `seele_ffi::CODEC_DA_CAMERA` são este.
pub const CODEC_H264_DA_CASCA: &str = "avc1.42E028";

/// **O teto da câmera**, em (altura, quadros): 720p a 30. Uma câmera é um
/// rosto, e não um texto a ler; acima disso o custo é de banda, e quem paga é
/// a voz da sala.
pub const TETO_DA_CAMERA: (u32, u32) = (720, 30);

/// O degrau de [`DEGRAUS`] que uma altura máxima escolhida dá, pelo índice.
///
/// **Para baixo, sempre**: a escolha é teto, então um número entre dois
/// degraus vira o degrau de baixo, e um número abaixo do menor vira o menor —
/// que é o piso da lista e não uma quarta opção. Arredondar para cima seria
/// entregar mais do que a pessoa pediu, que é o §5 ao contrário.
#[must_use]
pub fn indice_do_degrau(altura_maxima: u32) -> usize {
    DEGRAUS
        .iter()
        .rposition(|(_, altura)| *altura <= altura_maxima)
        .unwrap_or(0)
}

/// A cadência de [`CADENCIAS`] que um máximo de quadros escolhido dá, pelo
/// índice, com a mesma regra de [`indice_do_degrau`].
#[must_use]
pub fn indice_da_cadencia(quadros_maximos: u32) -> usize {
    CADENCIAS
        .iter()
        .rposition(|hz| *hz <= quadros_maximos)
        .unwrap_or(0)
}

/// O degrau de [`indice_do_degrau`], em (largura, altura).
#[must_use]
pub fn degrau_ate(altura_maxima: u32) -> (u32, u32) {
    DEGRAUS
        .get(indice_do_degrau(altura_maxima))
        .copied()
        .unwrap_or(DEGRAUS[0])
}

/// A cadência de [`indice_da_cadencia`], em quadros por segundo.
#[must_use]
pub fn cadencia_ate(quadros_maximos: u32) -> u32 {
    CADENCIAS
        .get(indice_da_cadencia(quadros_maximos))
        .copied()
        .unwrap_or(CADENCIAS[0])
}

/// As medidas que um degrau ganha na proporção da fonte, com **até** o
/// orçamento de pixels do degrau, sem tarjas, os dois lados pares (o 4:2:0
/// exige: um plano de croma tem metade de cada lado). O limite de
/// [`crate::screen::MAX_SCREEN_SIDE`] por lado também vale: uma fonte muito
/// larga ou alta usa menos área para continuar cabendo no protocolo.
///
/// Uma fonte sem lado não tem proporção: fica o degrau. O porquê (a tarja da
/// tela do MacBook, que custava 13% de resolução) está em
/// `seele_video::codec::medidas_para`, que chama esta.
#[must_use]
pub fn medidas_para(degrau: (u32, u32), fonte_largura: u32, fonte_altura: u32) -> (u32, u32) {
    if fonte_largura == 0 || fonte_altura == 0 {
        return degrau;
    }
    let area = f64::from(degrau.0) * f64::from(degrau.1);
    let proporcao = f64::from(fonte_largura) / f64::from(fonte_altura);
    // `área = l × a` e `l = proporção × a`, então `a = raiz(área / proporção)`.
    let altura = (area / proporcao).sqrt();
    let largura = altura * proporcao;
    let escala = (f64::from(crate::screen::MAX_SCREEN_SIDE) / largura.max(altura)).min(1.0);
    let (largura, altura) = (largura * escala, altura * escala);
    // Para baixo e para par: arredondar para cima poria o quadro acima do
    // orçamento de pixels que o degrau nomeia.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "medidas de tela, positivas e muito abaixo do teto do u32"
    )]
    let par = |valor: f64| ((valor as u32) / 2 * 2).max(2);
    (par(largura), par(altura))
}

/// **O teto de banda de uma câmera**, a partir do que a casca pediu.
///
/// Com `teto`, a banda nunca passa dele, e sem pedido é ele; sem `teto`, fica
/// o pedido, como veio.
///
/// **Diferença conhecida, à espera de decisão do dono**: o app passa o teto
/// (`seele_ffi::teto_de_banda_da_camera`, pela medida de 10/11/2026 em
/// `docs/medidas/2026-11-10-tela-do-produto-sob-perda.md`), e a página passa
/// `None` (`seele_web::tela::limites_da_camera`). Foi assim que a unificação
/// os encontrou, e ela não os igualou.
#[must_use]
pub fn banda_da_camera(pedida: Option<u32>, teto: Option<u32>) -> Option<u32> {
    match teto {
        Some(teto) => Some(pedida.map_or(teto, |pedida| pedida.min(teto))),
        None => pedida,
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Os números, escritos de novo e à mão. Com a tabela num lugar só, os dois
    /// clientes mudam juntos e nenhuma comparação entre eles reprova: quem
    /// segura o valor é este teste.
    #[test]
    fn os_numeros_sao_os_de_antes() {
        assert_eq!(DEGRAUS, [(960, 540), (1280, 720), (1920, 1080)]);
        assert_eq!(CADENCIAS, [8, 15, 30, 60]);
        assert_eq!(TETO_DA_PROVA_BPS, 1_200_000);
        assert_eq!(CODEC_H264_DA_CASCA, "avc1.42E028");
        assert_eq!(TETO_DA_CAMERA, (720, 30));
        assert_eq!(medidas_para((960, 540), 2560, 1600), (910, 568));
        assert_eq!(medidas_para((1280, 720), 800, 600), (1108, 830));
    }

    #[test]
    fn as_listas_crescem_e_tem_o_tamanho_do_paragrafo_cinco() {
        assert!(DEGRAUS.windows(2).all(|par| par[0].1 < par[1].1));
        assert!(
            DEGRAUS.iter().all(|(l, a)| l * 9 == a * 16),
            "um degrau saiu do 16:9"
        );
        assert!(CADENCIAS.windows(2).all(|par| par[0] < par[1]));
        assert!(CADENCIAS.contains(&TETO_DA_CAMERA.1));
        assert!(DEGRAUS.iter().any(|(_, a)| *a == TETO_DA_CAMERA.0));
    }

    #[test]
    fn a_escolha_cai_no_degrau_de_baixo_e_nunca_abaixo_do_piso() {
        assert_eq!(degrau_ate(1000), (1280, 720));
        assert_eq!(degrau_ate(1080), (1920, 1080));
        assert_eq!(degrau_ate(u32::MAX), (1920, 1080));
        assert_eq!(
            degrau_ate(100),
            (960, 540),
            "abaixo do piso virou outra coisa"
        );
        assert_eq!(cadencia_ate(25), 15);
        assert_eq!(cadencia_ate(60), 60);
        assert_eq!(cadencia_ate(1), 8);
        assert_eq!(indice_do_degrau(0), 0);
        assert_eq!(indice_da_cadencia(u32::MAX), CADENCIAS.len() - 1);
    }

    #[test]
    fn as_medidas_seguem_a_proporcao_da_fonte_no_orcamento_do_degrau() {
        // A tela do MacBook: o orçamento de 720p, sem tarja.
        assert_eq!(medidas_para((1280, 720), 3024, 1964), (1190, 772));
        assert_eq!(medidas_para((1280, 720), 1920, 1080), (1280, 720));
        assert_eq!(medidas_para((1920, 1080), 3840, 2160), (1920, 1080));
        assert_eq!(medidas_para((1280, 720), 1080, 1920), (720, 1280));
        assert_eq!(medidas_para((1280, 720), 0, 0), (1280, 720));
        for degrau in DEGRAUS {
            for (largura, altura) in [
                (1920, 1080),
                (3024, 1964),
                (2560, 1600),
                (5120, 1440),
                (1, 1),
            ] {
                let (l, a) = medidas_para(degrau, largura, altura);
                assert!(l % 2 == 0 && a % 2 == 0, "{l}×{a} tem lado ímpar");
                assert!(u64::from(l) * u64::from(a) <= u64::from(degrau.0) * u64::from(degrau.1));
                assert!(l <= u32::from(crate::screen::MAX_SCREEN_SIDE));
                assert!(a <= u32::from(crate::screen::MAX_SCREEN_SIDE));
            }
        }
    }

    #[test]
    fn com_teto_a_banda_da_camera_nunca_passa_dele_e_sem_teto_fica_o_pedido() {
        assert_eq!(banda_da_camera(None, Some(2_000_000)), Some(2_000_000));
        assert_eq!(
            banda_da_camera(Some(900_000), Some(2_000_000)),
            Some(900_000)
        );
        assert_eq!(
            banda_da_camera(Some(9_000_000), Some(2_000_000)),
            Some(2_000_000)
        );
        assert_eq!(banda_da_camera(None, None), None);
        assert_eq!(banda_da_camera(Some(9_000_000), None), Some(9_000_000));
    }
}
