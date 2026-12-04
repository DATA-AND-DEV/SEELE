//! O perfil inteiro na conta (desde a 2.0.2): o item `perfil_completo` e as
//! imagens dele, seladas com uma subchave das listas para o cofre de imagens.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use seele_conta::imagens::{
    self, ChaveDasImagens, ErroDaImagem, TETO_DA_IMAGEM, TETO_DA_IMAGEM_CIFRADA,
};
use seele_conta::listas::{
    self, ChaveDasListas, Conteudo, Imagem, Lista, Perfil, PerfilCompleto, Registro,
};
use seele_conta::Aleatorio;

struct Contador(u64);

impl Aleatorio for Contador {
    fn preencher(&mut self, destino: &mut [u8]) {
        for byte in destino {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            *byte = (self.0 >> 56) as u8;
        }
    }
}

const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 1, 2, 3, 4];

fn perfil(foto: Option<Imagem>) -> PerfilCompleto {
    PerfilCompleto {
        revisao: 3,
        nome_exibido: "Ana".to_owned(),
        pronomes: "ela/dela".to_owned(),
        status: "no ar".to_owned(),
        bio: "um\ndois".to_owned(),
        cor: "#b48cff".to_owned(),
        efeito: "Brilho".to_owned(),
        foto,
        capa: None,
    }
}

#[test]
fn a_imagem_vai_e_volta_com_o_tipo_e_o_sha256() {
    let chave = ChaveDasImagens::da_identidade(&[7; 32]);
    let selada = imagens::selar(&chave, "image/png", PNG, &mut Contador(1)).unwrap();
    assert_eq!(selada.sha256, imagens::sha256_hex(PNG));
    assert_eq!(selada.sha256.len(), 64);
    assert!(
        !selada.cifrado.windows(4).any(|w| w == b"\x89PNG"),
        "o cofre vê os bytes da imagem"
    );
    assert!(selada.cifrado.len() <= PNG.len() + imagens::ENVELOPE);
    let aberta = imagens::abrir(&chave, &selada.cifrado).unwrap();
    assert_eq!(aberta.bytes, PNG);
    assert_eq!(aberta.tipo, "image/png");
    assert_eq!(aberta.sha256, selada.sha256);
    // Nonce do acaso: selar de novo dá outro cifrado.
    let outra = imagens::selar(&chave, "image/png", PNG, &mut Contador(2)).unwrap();
    assert_ne!(outra.cifrado, selada.cifrado);
}

#[test]
fn outra_conta_nao_abre_e_bytes_mexidos_nao_abrem() {
    let ana = ChaveDasImagens::da_identidade(&[7; 32]);
    let bia = ChaveDasImagens::da_identidade(&[8; 32]);
    let selada = imagens::selar(&ana, "image/png", PNG, &mut Contador(1)).unwrap();
    assert_eq!(
        imagens::abrir(&bia, &selada.cifrado),
        Err(ErroDaImagem::NaoAbre)
    );
    let mut mexido = selada.cifrado.clone();
    *mexido.last_mut().unwrap() ^= 1;
    assert_eq!(imagens::abrir(&ana, &mexido), Err(ErroDaImagem::NaoAbre));
    assert!(imagens::abrir(&ana, &[]).is_err());
}

/// **A subchave tem contexto próprio**: um item das listas, selado com a chave
/// das listas, não abre como imagem.
#[test]
fn um_item_das_listas_nao_abre_como_imagem() {
    let listas = ChaveDasListas::da_identidade(&[7; 32]);
    let id = listas.id_do_item(&Conteudo::PerfilCompleto(perfil(None)));
    let item = listas::cifrar(
        &listas,
        &id,
        &Registro {
            mudado_em: 1,
            aparelho: "PC".to_owned(),
            conteudo: Some(Conteudo::PerfilCompleto(perfil(None))),
        },
        &mut Contador(1),
    )
    .unwrap();
    let chave = ChaveDasImagens::das_listas(&listas);
    assert_eq!(imagens::abrir(&chave, &item), Err(ErroDaImagem::NaoAbre));
}

#[test]
fn o_teto_e_de_10_mib_em_claro_e_o_envelope_cabe() {
    let chave = ChaveDasImagens::da_identidade(&[7; 32]);
    let mut maior = PNG.to_vec();
    maior.resize(TETO_DA_IMAGEM, 0);
    let tipo = "t".repeat(imagens::TETO_DO_TIPO);
    let selada = imagens::selar(&chave, &tipo, &maior, &mut Contador(1)).unwrap();
    assert_eq!(selada.cifrado.len(), TETO_DA_IMAGEM_CIFRADA);
    assert_eq!(
        imagens::abrir(&chave, &selada.cifrado).unwrap().bytes.len(),
        TETO_DA_IMAGEM
    );

    maior.push(0);
    assert_eq!(
        imagens::selar(&chave, "image/png", &maior, &mut Contador(1)),
        Err(ErroDaImagem::Grande {
            tamanho: TETO_DA_IMAGEM + 1
        })
    );
    assert_eq!(
        imagens::abrir(&chave, &vec![1; TETO_DA_IMAGEM_CIFRADA + 1]),
        Err(ErroDaImagem::Grande {
            tamanho: TETO_DA_IMAGEM_CIFRADA + 1
        })
    );
    assert_eq!(
        imagens::selar(&chave, "image/png", &[], &mut Contador(1)),
        Err(ErroDaImagem::Vazia)
    );
    for ruim in ["", "image/png\n", &"t".repeat(imagens::TETO_DO_TIPO + 1)] {
        assert_eq!(
            imagens::selar(&chave, ruim, PNG, &mut Contador(1)),
            Err(ErroDaImagem::Tipo),
            "{ruim:?}"
        );
    }
}

#[test]
fn o_id_do_cofre_e_do_acaso_e_tem_forma_conferida() {
    let a = imagens::novo_id(&mut Contador(1));
    let b = imagens::novo_id(&mut Contador(2));
    assert_ne!(a, b);
    assert_eq!(a.len(), 43);
    assert!(imagens::id_valido(&a));
    assert!(!imagens::id_valido(""));
    assert!(!imagens::id_valido(&a[..42]));
    assert!(!imagens::id_valido(&format!("{a}A")));
    assert!(!imagens::id_valido(&a.replace(|_| true, "+")));
}

/// **O perfil inteiro é um item só por conta**, com id próprio (não o do
/// `perfil` antigo), e vai e volta pela cifra das listas.
#[test]
fn o_perfil_completo_e_um_item_proprio_que_vai_e_volta() {
    let chave = ChaveDasListas::da_identidade(&[7; 32]);
    let foto = Imagem {
        id: imagens::novo_id(&mut Contador(1)),
        tipo: "image/png".to_owned(),
        bytes: PNG.len() as u32,
        sha256: imagens::sha256_hex(PNG),
    };
    let completo = Conteudo::PerfilCompleto(perfil(Some(foto.clone())));
    let id = chave.id_do_item(&completo);
    assert_eq!(
        id,
        chave.id_do_item(&Conteudo::PerfilCompleto(perfil(None))),
        "um item só por conta"
    );
    assert_ne!(
        id,
        chave.id_do_item(&Conteudo::Perfil(Perfil {
            nome: None,
            avatar: None,
            banner: None,
        }))
    );
    let mut lista = Lista::default();
    lista.mudar(&chave, completo.clone(), 10, "PC");
    let envio = lista.para_enviar(&chave, &mut Contador(3)).unwrap();
    let item = &envio.pedido.itens[0];
    let aberto = listas::decifrar(&chave, &item.id, item.cifrado.bytes()).unwrap();
    assert_eq!(aberto.conteudo, Some(completo));
    let texto = serde_json::to_value(perfil(Some(foto))).unwrap();
    assert_eq!(
        texto,
        serde_json::json!({
            "revisao": 3, "nome_exibido": "Ana", "pronomes": "ela/dela",
            "status": "no ar", "bio": "um\ndois", "cor": "#b48cff", "efeito": "Brilho",
            "foto": {
                "id": imagens::novo_id(&mut Contador(1)), "tipo": "image/png",
                "bytes": PNG.len(), "sha256": imagens::sha256_hex(PNG)
            },
            "capa": null
        })
    );
}

/// **O app 2.0.1 não conhece `perfil_completo`** e o guarda como desconhecido:
/// não o regrava nem o apaga. O texto de um 2.0.1 é simulado com a forma que
/// ele leria (`#[serde(other)]`).
#[test]
fn quem_nao_conhece_o_perfil_completo_nao_o_regrava() {
    let texto = serde_json::json!({
        "tipo": "perfil_completo", "revisao": 1, "nome_exibido": "Ana",
        "foto": null, "capa": null
    });
    #[derive(serde::Deserialize, PartialEq, Debug)]
    #[serde(tag = "tipo", rename_all = "snake_case")]
    enum ComoNa201 {
        Perfil {},
        #[serde(other)]
        Desconhecido,
    }
    assert_eq!(
        serde_json::from_value::<ComoNa201>(texto.clone()).unwrap(),
        ComoNa201::Desconhecido
    );
    // E esta versão o lê.
    let lido: Conteudo = serde_json::from_value(texto).unwrap();
    assert!(matches!(lido, Conteudo::PerfilCompleto(p) if p.nome_exibido == "Ana"));
}

#[test]
fn o_mesmo_conteudo_ignora_a_revisao_e_o_id_no_cofre() {
    let foto = |id: &str| Imagem {
        id: id.to_owned(),
        tipo: "image/png".to_owned(),
        bytes: 12,
        sha256: "ab".repeat(32),
    };
    let a = perfil(Some(foto("um")));
    let mut b = perfil(Some(foto("outro")));
    b.revisao = 9;
    assert!(a.mesmo_conteudo(&b));
    b.bio = "outra".to_owned();
    assert!(!a.mesmo_conteudo(&b));
    assert!(!a.mesmo_conteudo(&perfil(None)));
    assert_eq!(a.imagens().count(), 1);
}
