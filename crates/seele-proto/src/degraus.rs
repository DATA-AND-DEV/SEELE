//! **Os degraus da tela e da câmera**: as três resoluções, as quatro cadências,
//! o teto de banda padrão, a régua de bits por quadro e as contas puras sobre
//! eles (a cadência que um teto paga), num lugar só.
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

/// **O teto da tela no uso justo**, em (altura, quadros): 720p a 30. É o
/// degrau a que desce a transmissão de um servidor na VPS do SEELE que passou
/// da franquia de tráfego do mês (`control::ServerMessage::TetoDaTela`), e é
/// o mesmo número da câmera: o orçamento de referência de 720p
/// ([`orcamento_de_referencia`] do degrau 1, 2,79 Mbps) contra os 6,24 Mbps
/// de 1080p, menos da metade dos bytes por cópia.
pub const TETO_DO_USO_JUSTO: (u32, u32) = (720, 30);

/// **Quantos bits um quadro de cada degrau precisa para não sair borrado**, na
/// ordem de [`DEGRAUS`]: 540p, 720p, 1080p.
///
/// **0,10 bit por pixel**, que é onde a borda de uma fonte para de virar
/// bloco, vezes os pixels do degrau, arredondado **para cima** (207 000 num
/// quadro de 1080p seriam 0,0998 bpp, e um piso que o próprio piso não alcança
/// não guarda nada):
///
/// ```text
/// 1080p  2 073 600 px × 0,10 = 207 360 → 208 000
///  720p    921 600 px × 0,10 =  92 160 →  93 000
///  540p    518 400 px × 0,10 =  51 840 →  52 000
/// ```
///
/// De onde o 0,10 vem, e por que não é o que o OpenH264 gastou na prova, está
/// em `seele_core::tela::bits_por_quadro`, que lê esta tabela. Mora aqui
/// porque a página (`seele_web::tela`) precisa da mesma régua para escolher a
/// cadência que o teto paga, e antes ela não a tinha: mandava 60 quadros de
/// 720p num teto de 1,2 Mbps, uns 0,022 bit por pixel.
pub const BITS_POR_QUADRO: [u32; 3] = [52_000, 93_000, 208_000];

/// A cadência contra a qual um orçamento de referência é medido: **30, o
/// padrão do §5**. Uma frase sobre bits por pixel só vira banda depois de
/// alguém dizer a quantos quadros, e é este número que diz. O
/// `seele_core::tela::CADENCIA_DE_REFERENCIA` é este.
pub const CADENCIA_DE_REFERENCIA: u32 = 30;

/// Os bits por quadro de um degrau, pelo índice de [`DEGRAUS`] (o de
/// [`indice_do_degrau`]). Um índice além do último é o último, como na
/// escolha «para baixo» do desktop (`seele_video::codec::Resolucao::ate`).
#[must_use]
pub const fn bits_por_quadro(indice_do_degrau: usize) -> u32 {
    let [p540, p720, p1080] = BITS_POR_QUADRO;
    match indice_do_degrau {
        0 => p540,
        1 => p720,
        _ => p1080,
    }
}

/// **Os bits por quadro de um quadro destas medidas**: 0,10 bit por pixel,
/// arredondado para cima ao milhar, a mesma regra de [`BITS_POR_QUADRO`] — nas
/// medidas de um degrau dá exatamente o número dele.
///
/// Existe para quem codifica menos pixels que o degrau: uma janela de 800×600
/// com 720p escolhidos sai em 800×600 (nunca se amplia), e cobrar dela os bits
/// de 720p daria 0,19 bit por pixel e um teto padrão maior do que a imagem
/// precisa. A página cobra pelo que de fato sai (`seele_web::tela::codificacao`).
#[must_use]
pub fn bits_por_quadro_das_medidas(largura: u32, altura: u32) -> u32 {
    let pixels = u64::from(largura) * u64::from(altura);
    u32::try_from(pixels.div_ceil(10).div_ceil(1_000) * 1_000).unwrap_or(u32::MAX)
}

/// **O preço de um quadro quando o que se protege é o movimento**: três
/// quartos do de nitidez.
///
/// Não é preferência: abaixo de um certo orçamento por quadro o codificador do
/// sistema para de respeitar o teto (medido no VideoToolbox: de 0,010 a 0,048
/// bit por pixel ele entregou 118% a 157% do teto; de 0,077 para cima, 91% a
/// 92%), e um teto furado congestiona o fluxo e atrasa a voz. Três quartos de
/// 0,10 é o ponto medido limpo. O porquê inteiro está em
/// `seele_core::tela::cadencia_para`, que chama esta.
#[must_use]
pub const fn bits_por_quadro_em_movimento(bits_por_quadro: u32) -> u32 {
    bits_por_quadro / 4 * 3
}

/// **O orçamento de referência de um degrau**, em bits por segundo: os bits
/// por quadro dele a [`CADENCIA_DE_REFERENCIA`] quadros. 540p 1,56 Mbps, 720p
/// 2,79 Mbps, 1080p 6,24 Mbps.
///
/// É exatamente o limiar a partir do qual o desktop diz que o teto compra o
/// degrau (`seele_core::tela::TETO_ESTIMADO_PARA_720P_BPS` e o de 1080p), e por
/// isso é um produto e não um número escrito: dois arredondamentos feitos em
/// separado já tinham quebrado a invariante «nos limiares, a cadência cheia
/// cabe» uma vez.
#[must_use]
pub const fn orcamento_de_referencia(indice_do_degrau: usize) -> u32 {
    bits_por_quadro(indice_do_degrau) * CADENCIA_DE_REFERENCIA
}

/// **A maior cadência de [`CADENCIAS`] que um teto paga**, a este preço por
/// quadro, e nunca acima da escolha — a metade «o quadro cede» do §2: a
/// resolução segura, e o que o teto não paga sai em quadros, e não em nitidez.
///
/// A escolha é teto, como tudo no §5, e cai no degrau de baixo pela regra de
/// [`cadencia_ate`]: quem escolheu 8 quadros continua em 8 numa fibra. Abaixo
/// do menor degrau não há cadência a escolher, e o menor é o menor: quem manda
/// parar é outro (o piso de banda), e não esta conta. Um preço zero não limita
/// nada.
///
/// É a conta do `seele_core::tela::cadencia_para` (que passa o preço de
/// nitidez ou o de [`bits_por_quadro_em_movimento`]) e a da página
/// (`seele_web::tela::codificacao`).
#[must_use]
pub fn cadencia_que_cabe(teto_bps: u32, bits_por_quadro: u32, escolha_hz: u32) -> u32 {
    let cabe = teto_bps.checked_div(bits_por_quadro).unwrap_or(u32::MAX);
    let maior = CADENCIAS
        .iter()
        .rev()
        .find(|hz| **hz <= cabe)
        .copied()
        .unwrap_or(CADENCIAS[0]);
    maior.min(cadencia_ate(escolha_hz))
}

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

    /// **A régua do quadro e o orçamento, à mão.** Os mesmos números que o
    /// desktop usava desde a calibração de 0,10 bit por pixel; mudar um deles
    /// muda o app e a página juntos, e quem segura é este teste.
    #[test]
    fn a_regua_do_quadro_e_o_orcamento_sao_os_de_antes() {
        assert_eq!(BITS_POR_QUADRO, [52_000, 93_000, 208_000]);
        assert_eq!(CADENCIA_DE_REFERENCIA, 30);
        assert_eq!(bits_por_quadro(0), 52_000);
        assert_eq!(bits_por_quadro(1), 93_000);
        assert_eq!(bits_por_quadro(2), 208_000);
        assert_eq!(bits_por_quadro(9), 208_000, "além do último é o último");
        assert_eq!(bits_por_quadro_em_movimento(93_000), 69_750);
        assert_eq!(bits_por_quadro_em_movimento(208_000), 156_000);
        assert_eq!(orcamento_de_referencia(0), 1_560_000);
        assert_eq!(orcamento_de_referencia(1), 2_790_000);
        assert_eq!(orcamento_de_referencia(2), 6_240_000);
        // Pelas medidas: nas do degrau, o número do degrau; abaixo, menos.
        for (indice, (largura, altura)) in DEGRAUS.iter().enumerate() {
            assert_eq!(
                bits_por_quadro_das_medidas(*largura, *altura),
                bits_por_quadro(indice)
            );
        }
        assert_eq!(bits_por_quadro_das_medidas(800, 600), 48_000);
        assert_eq!(bits_por_quadro_das_medidas(1190, 772), 92_000);
        assert_eq!(bits_por_quadro_das_medidas(0, 0), 0);
    }

    /// **Cada régua passa o piso de 0,10 bit por pixel no próprio degrau**: o
    /// arredondamento é para cima.
    #[test]
    fn cada_regua_alcanca_o_piso_de_nitidez() {
        for (indice, (largura, altura)) in DEGRAUS.iter().enumerate() {
            let pixels = u64::from(*largura) * u64::from(*altura);
            assert!(
                u64::from(bits_por_quadro(indice)) * 10 >= pixels,
                "o degrau {largura}×{altura} ficou abaixo de 0,10 bit por pixel"
            );
        }
    }

    #[test]
    fn a_cadencia_que_cabe_e_a_maior_que_o_teto_paga_e_nunca_passa_da_escolha() {
        // O defeito da página: 720p a 60 quadros em 1,2 Mbps. O teto paga 12
        // quadros de 93 000 bits, e o degrau de baixo é 8.
        assert_eq!(cadencia_que_cabe(1_200_000, 93_000, 60), 8);
        // No orçamento de referência, a cadência de referência cabe inteira.
        for indice in 0..DEGRAUS.len() {
            assert_eq!(
                cadencia_que_cabe(orcamento_de_referencia(indice), bits_por_quadro(indice), 60),
                30
            );
            assert_eq!(
                cadencia_que_cabe(
                    orcamento_de_referencia(indice) - 1,
                    bits_por_quadro(indice),
                    60
                ),
                15,
                "um bit abaixo do limiar ainda pagou 30 quadros"
            );
        }
        assert_eq!(cadencia_que_cabe(8_000_000, 93_000, 60), 60);
        assert_eq!(
            cadencia_que_cabe(8_000_000, 93_000, 15),
            15,
            "passou da escolha"
        );
        assert_eq!(
            cadencia_que_cabe(8_000_000, 93_000, 25),
            15,
            "a escolha não caiu para baixo"
        );
        assert_eq!(
            cadencia_que_cabe(100_000, 208_000, 60),
            8,
            "abaixo do menor é o menor"
        );
        assert_eq!(cadencia_que_cabe(1, 0, 30), 30, "um preço zero limitou");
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
