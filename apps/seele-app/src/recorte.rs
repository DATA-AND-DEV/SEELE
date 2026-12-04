//! **A imagem escolhida que espera o recorte** (1.0.1, pedido do dono: «às
//! vezes a imagem é muito maior, um wallpaper, e eu quero uma parte
//! específica»).
//!
//! Escolher a foto ou a capa do perfil virou dois passos. No primeiro
//! (`escolher_imagem_para_recortar`) o seletor abre, o arquivo é lido e
//! conferido como num envio, e a janela recebe uma **prévia** dele, dentro de
//! um teto; os bytes inteiros ficam aqui. No segundo, a janela devolve a alça
//! e o pedaço que a pessoa escolheu, e o comando de sempre
//! (`enviar_imagem_do_perfil`, `guardar_imagem_do_perfil_padrao`) recorta os
//! bytes inteiros e segue pelo caminho de redução e de envio que já existia.
//!
//! # Por que os bytes ficam deste lado
//!
//! Porque o recorte é tirado da **imagem inteira**, e não da prévia: quem
//! escolhe um canto de um papel de parede em 8K recebe os pixels de verdade
//! daquele canto. E porque levar a imagem inteira à janela é o defeito que a
//! redução existe para impedir (10/11/2026: uma capa em 4K, como um `data:` de
//! megabytes, deixou o aplicativo inteiro lento).
//!
//! # Uma por vez
//!
//! O diálogo de recorte é modal: só há uma imagem esperando. Escolher outra
//! solta a anterior, e a alça de uma imagem solta não vale mais — o comando
//! que a recebe devolve `Mudou`, e nada sobe.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use seele_ffi::perfis::{conferir_imagem, tipo_de_midia, ErroDoPerfil};
use seele_ffi::reducao::{self, Recorte};

/// A imagem que espera o recorte: até 10 MiB, uma por vez.
#[derive(Default)]
pub(crate) struct ImagensARecortar {
    /// A alça da próxima imagem. Nunca repete nesta execução: a alça de uma
    /// imagem que já saiu não abre a seguinte.
    proxima: AtomicU64,
    guardada: Mutex<Option<(u64, Vec<u8>)>>,
}

impl ImagensARecortar {
    /// Guarda `bytes` no lugar do que esperava, e devolve a alça deles.
    pub(crate) fn guardar(&self, bytes: Vec<u8>) -> u64 {
        let alca = self.proxima.fetch_add(1, Ordering::Relaxed) + 1;
        if let Ok(mut guardada) = self.guardada.lock() {
            *guardada = Some((alca, bytes));
        }
        alca
    }

    /// Os bytes da alça, que deixam de esperar. `None` para a alça de uma
    /// imagem que já saiu ou foi trocada por outra.
    pub(crate) fn tirar(&self, alca: u64) -> Option<Vec<u8>> {
        let mut guardada = self.guardada.lock().ok()?;
        match guardada.take() {
            Some((dela, bytes)) if dela == alca => Some(bytes),
            outra => {
                *guardada = outra;
                None
            }
        }
    }
}

/// O que a janela recebe para desenhar o passo de recorte.
#[derive(Debug, serde::Serialize)]
pub(crate) struct ParaRecortar {
    /// `false` é ter fechado o seletor sem escolher: o desfecho mais comum.
    pub(crate) escolheu: bool,
    /// O nome com que a janela devolve esta imagem ao comando que a recorta.
    pub(crate) alca: u64,
    /// A prévia em `data:`, dentro de `reducao::TETO_DA_PREVIA_DO_RECORTE`.
    pub(crate) previa: String,
    /// A largura da imagem inteira, como ela é vista: a medida do recorte.
    pub(crate) largura: u32,
    /// A altura da imagem inteira, como ela é vista.
    pub(crate) altura: u32,
    /// Se é uma animação: o recorte vale para todos os quadros.
    pub(crate) animada: bool,
}

impl ParaRecortar {
    /// O seletor fechado sem escolha.
    pub(crate) fn nada() -> Self {
        Self {
            escolheu: false,
            alca: 0,
            previa: String::new(),
            largura: 0,
            altura: 0,
            animada: false,
        }
    }
}

/// **Confere a imagem escolhida e prepara a prévia dela**, guardando os bytes
/// inteiros para o recorte. A conferência é a do envio (até 10 MiB, o tipo
/// pelos bytes, o HEIC nomeado), feita **antes** de o diálogo abrir: quem
/// escolhe um HEIC ouve que é HEIC, e não recorta uma imagem que não vai subir.
///
/// Decodifica a imagem: chame fora da linha principal.
///
/// # Errors
///
/// Os de [`conferir_imagem`], e [`ErroDoPerfil::TipoRecusado`] para o que não
/// decodifica ou tem pixels demais.
pub(crate) fn preparar(
    a_recortar: &ImagensARecortar,
    bytes: Vec<u8>,
) -> Result<ParaRecortar, ErroDoPerfil> {
    conferir_imagem(&bytes)?;
    let previa = reducao::previa_do_recorte(&bytes).map_err(|_| ErroDoPerfil::TipoRecusado)?;
    let tipo = conferir_imagem(&previa.bytes).map_err(|_| ErroDoPerfil::TipoRecusado)?;
    Ok(ParaRecortar {
        escolheu: true,
        alca: a_recortar.guardar(bytes),
        previa: format!(
            "data:{};base64,{}",
            tipo_de_midia(tipo),
            seele_ffi::base64_de(&previa.bytes)
        ),
        largura: previa.largura,
        altura: previa.altura,
        animada: previa.animada,
    })
}

/// **A imagem escolhida, recortada e do tamanho em que aparece**
/// (`reducao::imagem_do_perfil_recortada`: o pedaço, e depois o teto de
/// sempre — a capa em até 1280 × 720, a foto em até 512). É o que sobe ao
/// servidor e o que fica guardado no perfil padrão.
///
/// Decodifica a imagem: chame fora da linha principal.
///
/// # Errors
///
/// [`ErroDoPerfil::Mudou`] para um recorte sem pixel nenhum dentro da imagem (a
/// janela mediu outra), e [`ErroDoPerfil::TipoRecusado`] para o que não
/// decodifica ou tem pixels demais.
pub(crate) fn recortada(
    bytes: &[u8],
    capa: bool,
    recorte: Recorte,
) -> Result<Vec<u8>, ErroDoPerfil> {
    reducao::imagem_do_perfil_recortada(bytes, capa, recorte).map_err(|motivo| {
        if motivo == reducao::RECORTE_VAZIO {
            ErroDoPerfil::Mudou
        } else {
            ErroDoPerfil::TipoRecusado
        }
    })
}

/// **A imagem do servidor, recortada e virada num ícone que cabe** (2.0.2,
/// pedido do dono: «o recorte da imagem do servidor»).
///
/// O mesmo passo da foto do perfil — a moldura quadrada da camada de recorte,
/// e quem corta é o Rust, sobre os bytes de origem que esperam aqui —, e depois
/// a escada de sempre do ícone (`icone::encolher`), até o teto do protocolo:
/// `MAX_SERVER_ICON_LEN` (8 KiB) e 256 px de lado. O pedaço passa antes pelo
/// teto da foto do perfil (512 px), que é a mesma conta que o navegador faz
/// pelo `.wasm` (`perfil_recortar` e `perfil_icone`, em `ponte-web.js`):
/// as duas cascas chegam ao mesmo ícone pelo mesmo código.
///
/// Uma imagem animada vira o primeiro quadro, parado: o ícone do servidor é um
/// PNG.
///
/// Decodifica a imagem: chame fora da linha principal.
///
/// # Errors
///
/// Os de [`recortada`]: [`ErroDoPerfil::Mudou`] para um recorte sem pixel
/// nenhum dentro da imagem, e [`ErroDoPerfil::TipoRecusado`] para o que não
/// decodifica ou não vira ícone em degrau nenhum.
pub(crate) fn icone_do_servidor(bytes: &[u8], recorte: Recorte) -> Result<Vec<u8>, ErroDoPerfil> {
    let pedaco = recortada(bytes, false, recorte)?;
    crate::icone::encolher(&pedaco).ok_or(ErroDoPerfil::TipoRecusado)
}

/// **A versão animada do ícone do servidor** (pedido do dono de 04/12, «GIF
/// se mexe em todo lugar»): o mesmo pedaço quadrado de [`icone_do_servidor`],
/// cortado de cada quadro e reduzido a 256 px, em GIF
/// (`reducao::icone_animado_recortado`). Sobe ao lado do ícone PNG, que
/// continua sendo o ícone (um app 17 só vê ele). `None` para a imagem parada:
/// o PNG basta.
///
/// Decodifica a imagem: chame fora da linha principal.
///
/// # Errors
///
/// Os de [`recortada`], e [`ErroDoPerfil::ImagemGrandeDemais`] para a animação
/// que não coube no teto da imagem do protocolo.
pub(crate) fn icone_animado_do_servidor(
    bytes: &[u8],
    recorte: Recorte,
) -> Result<Option<Vec<u8>>, ErroDoPerfil> {
    reducao::icone_animado_recortado(bytes, recorte).map_err(|motivo| {
        if motivo == reducao::RECORTE_VAZIO {
            ErroDoPerfil::Mudou
        } else if motivo == reducao::GRANDE_DEMAIS {
            ErroDoPerfil::ImagemGrandeDemais {
                limite_bytes: seele_ffi::perfis::TETO_DA_IMAGEM as u64,
            }
        } else {
            ErroDoPerfil::TipoRecusado
        }
    })
}

/// **O banner do servidor, recortado em 3:1 e do tamanho em que é guardado**
/// (`reducao::banner_do_servidor_recortado`: até 1500 × 500, dentro do teto da
/// imagem do protocolo). O mesmo corte para as Configurações
/// (`enviar_banner_do_servidor`) e para o servidor que ainda vai nascer
/// (`recortar_banner_para_o_novo`).
///
/// Decodifica a imagem: chame fora da linha principal.
///
/// # Errors
///
/// [`ErroDoPerfil::Mudou`] para um recorte sem pixel nenhum dentro da imagem,
/// [`ErroDoPerfil::ImagemGrandeDemais`] para o que nem o menor degrau fez
/// caber, e [`ErroDoPerfil::TipoRecusado`] para o que não decodifica.
pub(crate) fn banner_do_servidor(bytes: &[u8], recorte: Recorte) -> Result<Vec<u8>, ErroDoPerfil> {
    reducao::banner_do_servidor_recortado(bytes, recorte).map_err(|motivo| {
        if motivo == reducao::RECORTE_VAZIO {
            ErroDoPerfil::Mudou
        } else if motivo == reducao::GRANDE_DEMAIS {
            ErroDoPerfil::ImagemGrandeDemais {
                limite_bytes: seele_ffi::perfis::TETO_DA_IMAGEM as u64,
            }
        } else {
            ErroDoPerfil::TipoRecusado
        }
    })
}

/// **O banner escolhido ao criar um servidor, esperando o servidor nascer**
/// (teste do dono, 04/12/2026: o setup de criar escolhe o ícone e o banner, com
/// o recorte das Configurações, e o servidor já nasce com os dois).
///
/// O ícone cabe num `Vec` que a janela guarda (até 8 KiB); o banner não é
/// coisa de atravessar a ponte duas vezes à toa (até o teto da imagem), e fica
/// aqui, já recortado, até a entrada como dono o enviar
/// (`enviar_banner_do_novo`). Um só: escolher outro troca, e tirar esquece.
#[derive(Default)]
pub(crate) struct BannerDoNovo(Mutex<Option<Vec<u8>>>);

impl BannerDoNovo {
    /// Guarda o banner pronto no lugar do que esperava.
    pub(crate) fn guardar(&self, pronto: Vec<u8>) {
        if let Ok(mut guardado) = self.0.lock() {
            *guardado = Some(pronto);
        }
    }

    /// O banner que esperava, que deixa de esperar.
    pub(crate) fn tirar(&self) -> Option<Vec<u8>> {
        self.0.lock().ok()?.take()
    }
}

/// **A versão animada do ícone escolhido ao criar, esperando o servidor
/// nascer** (pedido do dono de 04/12, «GIF se mexe em todo lugar»): o servidor
/// recém-criado mandava só o PNG. O GIF (até o teto da imagem) fica aqui, ao
/// lado do SHA-256 do PNG que ele anima, como o [`BannerDoNovo`]; a entrada
/// como dono o envia depois do `aplicar_icone_do_server`
/// (`enviar_icone_animado_do_novo`), pelo mesmo caminho das Configurações.
///
/// Um só, e de um PNG só: escolher outra imagem troca (uma parada esquece o
/// que esperava), e quem tira entrega o PNG que aplicou — de outro PNG não sai
/// nada, porque o servidor só anuncia a animação do PNG que guarda.
#[derive(Default)]
pub(crate) struct IconeAnimadoDoNovo(Mutex<Option<([u8; 32], Vec<u8>)>>);

impl IconeAnimadoDoNovo {
    /// Guarda a versão animada de `png` no lugar da que esperava; `None` (a
    /// imagem parada) só esquece a de antes.
    pub(crate) fn guardar(&self, png: &[u8], animado: Option<Vec<u8>>) {
        if let Ok(mut guardado) = self.0.lock() {
            *guardado = animado.map(|gif| (seele_ffi::perfis::hash_da_imagem(png), gif));
        }
    }

    /// A versão animada que esperava, que deixa de esperar, se for a do `png`
    /// aplicado.
    pub(crate) fn tirar(&self, png: &[u8]) -> Option<([u8; 32], Vec<u8>)> {
        let (hash, gif) = self.0.lock().ok()?.take()?;
        (hash == seele_ffi::perfis::hash_da_imagem(png)).then_some((hash, gif))
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    /// **O ícone do servidor é o pedaço escolhido**, quadrado, dentro do lado
    /// e do teto do protocolo, e da cor do pedaço — não a imagem inteira
    /// encolhida, que era o que a 2.0.1 mandava.
    #[test]
    fn o_icone_do_servidor_e_o_pedaco_quadrado_dentro_do_teto() {
        let original = png(1200, 600);
        // A metade direita, azul: um quadrado de 600 que começa no meio.
        let direita = Recorte {
            x: 600,
            y: 0,
            largura: 600,
            altura: 600,
        };
        let icone = icone_do_servidor(&original, direita).expect("vira ícone");
        assert!(icone.len() <= 8 * 1024, "saiu com {} bytes", icone.len());
        let imagem = image::load_from_memory(&icone).expect("é PNG").to_rgba8();
        assert_eq!(
            imagem.dimensions(),
            (256, 256),
            "o lado do protocolo, quadrado"
        );
        assert!(
            imagem
                .pixels()
                .all(|pixel| pixel.0[2] > 150 && pixel.0[0] < 80),
            "o ícone tinha de ser só o azul da direita"
        );
    }

    /// O pior caso do PNG (ruído) ainda cabe no teto, recortado de uma imagem
    /// maior que a prévia: o recorte é da imagem inteira, e a escada desce.
    #[test]
    fn o_icone_do_servidor_cabe_ate_no_ruido() {
        let mut semente = 0x2545_F491_4F6C_DD1D_u64;
        let ruido = image::RgbaImage::from_fn(2400, 1600, |_, _| {
            semente ^= semente << 13;
            semente ^= semente >> 7;
            semente ^= semente << 17;
            let b = semente.to_le_bytes();
            image::Rgba([b[0], b[1], b[2], 255])
        });
        let mut bytes = Vec::new();
        image::DynamicImage::ImageRgba8(ruido)
            .write_to(
                &mut std::io::Cursor::new(&mut bytes),
                image::ImageFormat::Png,
            )
            .expect("gravar o ruído");
        let canto = Recorte {
            x: 1500,
            y: 700,
            largura: 900,
            altura: 900,
        };
        let icone = icone_do_servidor(&bytes, canto).expect("vira ícone");
        assert!(icone.len() <= 8 * 1024, "saiu com {} bytes", icone.len());
        let imagem = image::load_from_memory(&icone).expect("é PNG");
        assert!(imagem.width() <= 256 && imagem.width() == imagem.height());
    }

    /// O recorte fora da imagem é `Mudou`, e o que não é imagem é recusado:
    /// nada sobe ao servidor.
    #[test]
    fn o_icone_do_servidor_recusa_o_vazio_e_o_que_nao_e_imagem() {
        let fora = Recorte {
            x: 900,
            y: 0,
            largura: 50,
            altura: 50,
        };
        assert!(matches!(
            icone_do_servidor(&png(400, 400), fora),
            Err(ErroDoPerfil::Mudou)
        ));
        let qualquer = Recorte {
            x: 0,
            y: 0,
            largura: 10,
            altura: 10,
        };
        assert!(matches!(
            icone_do_servidor(b"isto nao e imagem", qualquer),
            Err(ErroDoPerfil::TipoRecusado)
        ));
    }

    /// **O GIF animado vira o PNG de sempre e a versão animada dele** (pedido
    /// do dono de 04/12, «GIF se mexe em todo lugar»): o mesmo pedaço nos dois,
    /// o PNG no teto do protocolo, e o GIF com os quadros. A imagem parada não
    /// tem versão animada.
    #[test]
    fn o_gif_do_servidor_vira_png_e_a_versao_animada() {
        use image::codecs::gif::{GifEncoder, Repeat};
        use image::{AnimationDecoder as _, Delay, Frame};

        let mut animada = Vec::new();
        {
            let mut gravador = GifEncoder::new(&mut animada);
            gravador.set_repeat(Repeat::Infinite).expect("repetir");
            for i in 0..3_u8 {
                let quadro =
                    image::RgbaImage::from_pixel(600, 400, image::Rgba([80 * i, 40, 200, 255]));
                gravador
                    .encode_frame(Frame::from_parts(
                        quadro,
                        0,
                        0,
                        Delay::from_numer_denom_ms(100, 1),
                    ))
                    .expect("gravar o quadro");
            }
        }
        let pedaco = Recorte {
            x: 100,
            y: 0,
            largura: 400,
            altura: 400,
        };
        let icone = icone_do_servidor(&animada, pedaco).expect("vira ícone");
        assert!(icone.len() <= 8 * 1024);
        assert_eq!(
            image::guess_format(&icone).expect("é imagem"),
            image::ImageFormat::Png
        );
        let gif = icone_animado_do_servidor(&animada, pedaco)
            .expect("recorta")
            .expect("anima");
        let quadros = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(&gif))
            .expect("é GIF")
            .into_frames()
            .collect_frames()
            .expect("quadros");
        assert_eq!(quadros.len(), 3);
        assert!(quadros
            .iter()
            .all(|quadro| quadro.buffer().dimensions() == (256, 256)));

        assert!(matches!(
            icone_animado_do_servidor(&png(400, 400), pedaco),
            Ok(None)
        ));
        let fora = Recorte {
            x: 900,
            y: 0,
            largura: 50,
            altura: 50,
        };
        assert!(matches!(
            icone_animado_do_servidor(&animada, fora),
            Err(ErroDoPerfil::Mudou)
        ));
    }

    /// **O GIF escolhido ao criar nasce animado** (pedido do dono de 04/12):
    /// a versão animada espera ao lado do PNG e sai uma vez só, com o SHA-256
    /// do PNG que ela anima; uma imagem parada esquece a de antes, e de outro
    /// PNG não sai nada (o servidor só anunciaria a animação do PNG guardado).
    #[test]
    fn o_icone_animado_do_novo_espera_o_seu_png_uma_vez() {
        let png_a = b"png do primeiro quadro".to_vec();
        let png_b = b"outro png".to_vec();
        let gif = b"GIF89a animado".to_vec();
        let do_novo = IconeAnimadoDoNovo::default();
        assert_eq!(
            do_novo.tirar(&png_a),
            None,
            "nada esperando antes de escolher"
        );

        do_novo.guardar(&png_a, Some(gif.clone()));
        assert_eq!(
            do_novo.tirar(&png_a),
            Some((seele_ffi::perfis::hash_da_imagem(&png_a), gif.clone())),
            "a animação do PNG aplicado, com o hash dele"
        );
        assert_eq!(
            do_novo.tirar(&png_a),
            None,
            "enviada uma vez, não espera mais"
        );

        do_novo.guardar(&png_a, Some(gif.clone()));
        do_novo.guardar(&png_b, None);
        assert_eq!(
            do_novo.tirar(&png_b),
            None,
            "a imagem parada esquece o GIF de antes"
        );

        do_novo.guardar(&png_a, Some(gif));
        assert_eq!(do_novo.tirar(&png_b), None, "de outro PNG não sai animação");
        assert_eq!(
            do_novo.tirar(&png_a),
            None,
            "e a que esperava não fica para depois"
        );
    }

    /// **O banner escolhido ao criar é o pedaço 3:1, e espera uma vez só**
    /// (teste do dono, 04/12/2026): recortado antes de o servidor existir,
    /// guardado, e entregue a quem o envia na entrada como dono; um segundo
    /// pedido não acha nada, e não sobe de novo.
    #[test]
    fn o_banner_do_novo_e_o_pedaco_3_por_1_e_espera_uma_vez() {
        let original = png(1800, 900);
        let faixa = Recorte {
            x: 0,
            y: 150,
            largura: 1800,
            altura: 600,
        };
        let pronto = banner_do_servidor(&original, faixa).expect("vira banner");
        assert!(pronto.len() <= seele_ffi::perfis::TETO_DA_IMAGEM);
        let imagem = image::load_from_memory(&pronto).expect("é imagem");
        assert_eq!(imagem.width(), imagem.height() * 3, "a proporção 3:1");
        assert!(
            imagem.width() <= 1500,
            "o teto do banner: {}",
            imagem.width()
        );

        let do_novo = BannerDoNovo::default();
        assert_eq!(do_novo.tirar(), None, "nada esperando antes de escolher");
        do_novo.guardar(pronto.clone());
        do_novo.guardar(pronto.clone());
        assert_eq!(do_novo.tirar(), Some(pronto), "o último escolhido");
        assert_eq!(do_novo.tirar(), None, "enviado uma vez, não espera mais");
        assert!(matches!(
            banner_do_servidor(b"isto nao e imagem", faixa),
            Err(ErroDoPerfil::TipoRecusado)
        ));
    }

    fn png(largura: u32, altura: u32) -> Vec<u8> {
        let imagem = image::RgbaImage::from_fn(largura, altura, |x, _| {
            image::Rgba(if x < largura / 2 {
                [200, 30, 30, 255]
            } else {
                [30, 30, 200, 255]
            })
        });
        let mut saida = Vec::new();
        image::DynamicImage::ImageRgba8(imagem)
            .write_to(
                &mut std::io::Cursor::new(&mut saida),
                image::ImageFormat::Png,
            )
            .expect("gravar o PNG de teste");
        saida
    }

    fn da_previa(previa: &str) -> image::RgbaImage {
        let base64 = previa
            .strip_prefix("data:image/png;base64,")
            .expect("a prévia de um PNG é um `data:` de PNG");
        let bytes = seele_ffi::de_base64(base64).expect("base64");
        image::load_from_memory(&bytes)
            .expect("decodifica")
            .to_rgba8()
    }

    /// **A janela recebe a prévia dentro do teto, e não a imagem**: um papel
    /// de parede em 4K chega com 2048 px de lado, com as medidas da inteira ao
    /// lado, e os bytes inteiros esperam aqui pela alça.
    #[test]
    fn a_previa_vai_a_janela_e_os_bytes_ficam() {
        let a_recortar = ImagensARecortar::default();
        let original = png(3840, 2160);
        let pronta = preparar(&a_recortar, original.clone()).expect("prepara");
        assert!(pronta.escolheu);
        assert_eq!((pronta.largura, pronta.altura), (3840, 2160));
        assert!(!pronta.animada);
        assert_eq!(da_previa(&pronta.previa).dimensions(), (2048, 1152));
        assert_eq!(a_recortar.tirar(pronta.alca), Some(original));
        // Tirada, a alça não vale mais.
        assert_eq!(a_recortar.tirar(pronta.alca), None);
    }

    /// **Uma por vez**: escolher outra solta a anterior, e a alça velha não
    /// abre a nova.
    #[test]
    fn escolher_outra_solta_a_anterior() {
        let a_recortar = ImagensARecortar::default();
        let primeira = preparar(&a_recortar, png(64, 64)).expect("prepara");
        let segunda = preparar(&a_recortar, png(32, 32)).expect("prepara");
        assert_ne!(primeira.alca, segunda.alca);
        assert_eq!(a_recortar.tirar(primeira.alca), None);
        // A alça errada não gasta a que espera.
        assert_eq!(a_recortar.tirar(segunda.alca), Some(png(32, 32)));
    }

    /// **A recusa vem antes do diálogo**: o HEIC pelo nome, o que não é
    /// imagem, e a que tem pixels demais. Nada fica esperando.
    #[test]
    fn o_que_nao_sobe_nao_chega_ao_recorte() {
        let a_recortar = ImagensARecortar::default();
        let heic = b"\0\0\0\x18ftypheic\0\0\0\0mif1heic".to_vec();
        assert!(matches!(
            preparar(&a_recortar, heic),
            Err(ErroDoPerfil::Heic)
        ));
        assert!(matches!(
            preparar(&a_recortar, b"nada disto".to_vec()),
            Err(ErroDoPerfil::TipoRecusado)
        ));
        assert!(matches!(
            preparar(&a_recortar, Vec::new()),
            Err(ErroDoPerfil::ImagemVazia)
        ));
        let mut bomba = Vec::new();
        image::DynamicImage::ImageRgba8(image::RgbaImage::new(9000, 5000))
            .write_to(
                &mut std::io::Cursor::new(&mut bomba),
                image::ImageFormat::Png,
            )
            .expect("gravar");
        assert!(matches!(
            preparar(&a_recortar, bomba),
            Err(ErroDoPerfil::TipoRecusado)
        ));
        assert_eq!(a_recortar.tirar(1), None);
    }

    /// O recorte pedido sai, e o vazio é `Mudou`: a janela mediu outra imagem.
    #[test]
    fn o_pedaco_pedido_sai_e_o_vazio_e_dito() {
        let original = png(400, 200);
        let direita = Recorte {
            x: 220,
            y: 10,
            largura: 160,
            altura: 160,
        };
        let saida = recortada(&original, false, direita).expect("recorta");
        let imagem = image::load_from_memory(&saida).expect("abre").to_rgba8();
        assert_eq!(imagem.dimensions(), (160, 160));
        assert!(imagem.pixels().all(|pixel| pixel.0 == [30, 30, 200, 255]));
        let fora = Recorte {
            x: 400,
            y: 0,
            largura: 10,
            altura: 10,
        };
        assert!(matches!(
            recortada(&original, false, fora),
            Err(ErroDoPerfil::Mudou)
        ));
    }
}
