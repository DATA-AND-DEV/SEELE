//! Uma falha depois de armar o MFT. A reserva e o decodificador são reais.
use super::*;
use crate::codec::{Decodificador, NOME_DO_OPENH264};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

#[derive(Debug)]
struct Falha {
    largou: Arc<AtomicBool>,
    ultima: Option<QuadroI420>,
    teto: u32,
    hz: u32,
    esperar: bool,
    // Na reserva de teste, o primeiro passo pula a imagem, o seguinte
    // promete chave mas devolve uma fatia delta. Só o terceiro começa o vídeo.
    passo_da_reserva: Option<u8>,
}

impl Drop for Falha {
    fn drop(&mut self) {
        self.largou.store(true, Ordering::SeqCst);
    }
}

impl Sistema for Falha {
    fn tomar_ultima(&mut self) -> Option<QuadroI420> {
        self.ultima.take()
    }
}

impl CodificaVideo for Falha {
    fn nome(&self) -> &str {
        "MFT de teste"
    }
    fn medidas(&self) -> (usize, usize) {
        (320, 180)
    }
    fn resolucao(&self) -> Resolucao {
        Resolucao::P540
    }
    fn cadencia(&self) -> Cadencia {
        Cadencia::Q30
    }
    fn quadros_por_segundo(&self) -> u32 {
        self.hz
    }
    fn teto_bps(&self) -> u32 {
        self.teto
    }
    fn ajustar_teto(&mut self, valor: u32) -> Result<(), ErroDeVideo> {
        self.teto = valor;
        Ok(())
    }
    fn ajustar_quadros(&mut self, valor: u32) -> Result<u32, ErroDeVideo> {
        self.hz = valor;
        Ok(valor)
    }
    fn codificar(
        &mut self,
        quadro: &QuadroI420,
        pedido: bool,
    ) -> Result<Option<QuadroCodificado>, ErroDeVideo> {
        if let Some(passo) = &mut self.passo_da_reserva {
            *passo += 1;
            assert_eq!(pedido, *passo <= 3, "pedido de chave no passo {passo}");
            assert_eq!(quadro.luma()[0], if *passo <= 3 { 17 } else { 29 });
            if *passo == 1 {
                return Ok(None);
            }
            return Ok(Some(QuadroCodificado {
                chave: *passo <= 3,
                bytes: vec![0, 0, 0, 1, if *passo == 3 { 0x65 } else { 0x41 }, 1],
            }));
        }
        self.codificar_ou_colher(Some(quadro.clone()), pedido)
    }
    fn codificar_ou_colher(
        &mut self,
        nova: Option<QuadroI420>,
        _: bool,
    ) -> Result<Option<QuadroCodificado>, ErroDeVideo> {
        if let Some(q) = nova {
            if (q.largura(), q.altura()) != self.medidas() {
                return Err(ErroDeVideo::QuadroDeTamanhoErrado {
                    esperado: self.medidas(),
                    recebido: (q.largura(), q.altura()),
                });
            }
            self.ultima = Some(q);
            if self.esperar {
                return Ok(None);
            }
        }
        Err(ErroDeVideo::CodecRecusou {
            operacao: "colher imagem",
            detalhe: "falha simulada".into(),
        })
    }
}

#[test]
fn a_reserva_insiste_com_a_mesma_imagem_ate_a_primeira_idr_de_verdade() {
    let mut ativo = ComReserva::Software {
        motor: Box::new(Falha {
            largou: Arc::default(),
            ultima: None,
            teto: 2_000_000,
            hz: 30,
            esperar: false,
            passo_da_reserva: Some(0),
        }),
        precisa_chave: true,
        pendente: None,
    };
    let imagem = |id| QuadroI420::novo(2, 2, vec![id; 4], vec![128], vec![128]).unwrap();
    assert!(ativo.codificar(&imagem(17), false).unwrap().is_none());
    assert!(ativo.codificar_ou_colher(None, false).unwrap().is_none());
    let primeira = ativo.codificar_ou_colher(None, false).unwrap().unwrap();
    assert!(primeira.chave && nal_e_chave(&primeira.bytes));
    assert!(ativo.codificar_ou_colher(None, false).unwrap().is_none());
    assert!(!ativo.codificar(&imagem(29), false).unwrap().unwrap().chave);
}

#[test]
fn falha_na_entrega_ou_na_janela_parada_troca_por_chave_decodificavel() {
    let mut pastas = Vec::new();
    if let Some(apontado) = std::env::var_os("SEELE_OPENH264") {
        let caminho = std::path::PathBuf::from(apontado);
        if caminho.is_file() {
            pastas.push(caminho.parent().unwrap().to_owned());
        } else {
            pastas.push(caminho);
        }
    }
    pastas.push(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target"));
    let biblioteca = match BibliotecaDeVideo::procurar_e_carregar(&pastas) {
        Ok(biblioteca) => biblioteca,
        Err(erro) => {
            assert!(
                std::env::var_os("SEELE_EXIGE_CODEC").is_none()
                    || crate::modulo::publicado_para_este_sistema().is_none(),
                "aponte o módulo com SEELE_OPENH264: {erro}"
            );
            eprintln!("PULADO: {erro}. Aponte o módulo com SEELE_OPENH264");
            return;
        }
    };
    for esperar in [false, true] {
        let largou = Arc::new(AtomicBool::new(false));
        let falha = Falha {
            largou: largou.clone(),
            ultima: None,
            teto: 2_000_000,
            hz: 30,
            esperar,
            passo_da_reserva: None,
        };
        let mut ativo = ComReserva::novo(falha, &biblioteca);
        ativo.ajustar_teto(900_000).unwrap();
        ativo.ajustar_quadros(12).unwrap();
        assert!(matches!(
            ativo.codificar(&QuadroI420::preto(16, 16), false),
            Err(ErroDeVideo::QuadroDeTamanhoErrado { .. })
        ));
        assert_eq!(ativo.nome(), "MFT de teste");
        let imagem = QuadroI420::preto(320, 180);
        let saida = ativo
            .codificar_ou_colher(Some(imagem.clone()), false)
            .unwrap();
        let primeira = if esperar {
            assert!(saida.is_none());
            assert!(!largou.load(Ordering::SeqCst));
            // A imagem guardada para a reserva não pertence ao diagnóstico.
            assert!(!format!("{ativo:?}").contains("QuadroI420"));
            ativo.codificar_ou_colher(None, false).unwrap().unwrap()
        } else {
            saida.unwrap()
        };
        assert!(largou.load(Ordering::SeqCst));
        assert_eq!(ativo.nome(), NOME_DO_OPENH264);
        assert!(primeira.chave && nal_e_chave(&primeira.bytes));
        assert_eq!(ativo.medidas(), (320, 180));
        assert_eq!(ativo.cadencia(), Cadencia::Q30);
        assert_eq!(ativo.quadros_por_segundo(), 12);
        assert_eq!(ativo.teto_bps(), 900_000);
        let mut leitor = Decodificador::novo(&biblioteca).unwrap();
        // No módulo publicado a primeira chamada só arma o leitor
        // (ver tests/ida_e_volta). Prove uma sequência a partir da chave.
        let _ = leitor.decodificar(&primeira.bytes).unwrap();
        assert!(ativo.codificar_ou_colher(None, false).unwrap().is_none());
        let proxima = ativo.codificar(&imagem, false).unwrap().unwrap();
        let aberta = leitor.decodificar(&proxima.bytes).unwrap().unwrap();
        assert_eq!((aberta.largura(), aberta.altura()), ativo.medidas());
    }
}
