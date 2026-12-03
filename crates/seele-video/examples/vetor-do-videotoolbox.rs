//! Grava **o vetor do VideoToolbox** (e, para comparar, o do OpenH264): quadros
//! reais do codificador do sistema do macOS e do de software, os mesmos que o
//! app arma, em Annex B, para os testes da cifra da nuvem (N12 do plano «a voz
//! e a tela pela nuvem»).
//!
//! # Por que existe
//!
//! A chave do VideoToolbox sai `SPS, PPS, SEI, IDR` com `profile_idc = 100`,
//! diferente da do OpenH264. Na medida na Cloudflare real, toda chave dele
//! falhou ao decifrar na página. Os testes que provam a correção precisam dos
//! bytes de verdade, e o VideoToolbox só existe no macOS: o vetor fica gravado.
//!
//! ```sh
//! cargo run -p seele-video --example vetor-do-videotoolbox -- <sistema|openh264> <arquivo>
//! ```
//!
//! O OpenH264 vem de `~/.config/seele/libopenh264.dylib`, onde o app o põe.
//!
//! O formato: para cada quadro, um byte (1 chave, 0 não), o tamanho em u32
//! big-endian e os bytes.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    clippy::print_stdout,
    reason = "ferramenta fora do produto; o pânico é o relatório"
)]

#[cfg(target_os = "macos")]
fn main() {
    use seele_video::codec::{
        bytes_de_croma, bytes_de_luma, Cadencia, CodificaVideo, ConfigDoCodificador, QuadroI420,
        Resolucao,
    };

    let qual = std::env::args().nth(1).expect("sistema ou openh264");
    let destino = std::env::args().nth(2).expect("o arquivo de saída");
    let (largura, altura) = (960_usize, 540_usize);
    let config = ConfigDoCodificador {
        medidas: Some((largura, altura)),
        resolucao: Resolucao::P540,
        cadencia: Cadencia::Q30,
        teto_bps: 600_000,
    };
    let mut codificador: Box<dyn CodificaVideo> = match qual.as_str() {
        "sistema" => Box::new(
            seele_video::codec::macos::Codificador::novo(&config).expect("armar o VideoToolbox"),
        ),
        "openh264" => {
            let caminho = std::path::PathBuf::from(std::env::var("HOME").expect("HOME"))
                .join(".config/seele/libopenh264.dylib");
            let biblioteca =
                seele_video::BibliotecaDeVideo::carregar(&caminho).expect("carregar o OpenH264");
            Box::new(
                seele_video::codec::Codificador::novo(&biblioteca, config)
                    .expect("armar o OpenH264"),
            )
        }
        outro => panic!("codificador desconhecido: {outro}"),
    };
    // Um padrão que anda: faixas que correm e um quadrado que desce.
    let padrao = |passo: usize| {
        let mut luma = vec![0_u8; bytes_de_luma(largura, altura)];
        for linha in 0..altura {
            for coluna in 0..largura {
                let faixa = ((coluna + passo * 4) / 80) % 8;
                luma[linha * largura + coluna] = 40 + (faixa * 25) as u8;
            }
        }
        let topo = (passo * 6) % (altura - 120);
        for linha in topo..topo + 120 {
            for coluna in 100..220 {
                luma[linha * largura + coluna] = 235;
            }
        }
        QuadroI420::novo(
            largura,
            altura,
            luma,
            vec![110; bytes_de_croma(largura, altura)],
            vec![150; bytes_de_croma(largura, altura)],
        )
        .expect("planos consistentes")
    };
    let mut saida = Vec::new();
    let (mut chaves, mut comuns) = (0, 0);
    for passo in 0..120 {
        let quadro = padrao(passo);
        let Some(codificado) = codificador
            .codificar(&quadro, passo == 0)
            .expect("codificar")
        else {
            continue;
        };
        if codificado.chave && chaves == 0 || !codificado.chave && chaves > 0 && comuns < 2 {
            saida.push(u8::from(codificado.chave));
            saida.extend_from_slice(&(codificado.bytes.len() as u32).to_be_bytes());
            saida.extend_from_slice(&codificado.bytes);
            if codificado.chave {
                chaves += 1;
            } else {
                comuns += 1;
            }
        }
        if chaves == 1 && comuns == 2 {
            break;
        }
    }
    assert!(
        chaves == 1 && comuns == 2,
        "o codificador não deu uma chave e dois comuns"
    );
    std::fs::write(&destino, &saida).expect("gravar o vetor");
    println!(
        "{} bytes em {destino} ({})",
        saida.len(),
        codificador.nome()
    );
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("o VideoToolbox só existe no macOS");
}
