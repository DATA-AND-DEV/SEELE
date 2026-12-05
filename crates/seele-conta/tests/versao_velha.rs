//! **O aparelho de versão velha e o item do Cloudflare** (desde a 2.0.6).
//!
//! Aqui não se simula a versão velha: `versao_velha/listas.rs` e
//! `versao_velha/cifra.rs` são as cópias **literais** dos arquivos da 2.0.5
//! (`git show ba28da74:crates/seele-conta/src/{listas,cifra}.rs`), compiladas
//! dentro deste teste sobre os mesmos tipos do contrato (`seele_conta::api`).
//! Não se editam: são a prova de que um aparelho que não conhece
//! `Conteudo::Cloudflare` o guarda como desconhecido, sem o segredo, não o
//! regrava, não o apaga, e segue sincronizando o resto.
//!
//! As credenciais daqui são falsas.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

/// O `crate::api` que a cópia da 2.0.5 importa: o contrato de hoje, que é o
/// mesmo (o item do Cloudflare não mudou nada nele).
mod api {
    pub(crate) use seele_conta::api::*;
}

/// O selo da 2.0.5, literal.
#[allow(unreachable_pub)]
#[path = "versao_velha/cifra.rs"]
mod cifra;

/// As listas da 2.0.5, literais.
#[allow(dead_code, unreachable_pub)]
#[path = "versao_velha/listas.rs"]
mod listas_2_0_5;

use seele_conta::api::{ItemDaLista, RespostaGravarListas, RespostaListas, VersaoDoItem};
use seele_conta::listas::{self, Amigo, ChaveDasListas, ChaveDoCloudflare, Cloudflare, Conteudo};
use seele_conta::Aleatorio;

/// O identificador e o segredo falsos: nenhum deles existe na Cloudflare.
const ID_FALSO: &str = "id-turn-falso-0123456789abcdef";
const TOKEN_FALSO: &str = "token-falso-que-nunca-pode-aparecer-em-claro-9f8e7d";
const APP_FALSO: &str = "app-sfu-falso-fedcba9876543210";
const SEGREDO_FALSO: &str = "segredo-falso-do-sfu-que-nunca-sai-em-claro-1a2b3c";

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

fn cloudflare(token: &str) -> Conteudo {
    Conteudo::Cloudflare(Cloudflare {
        turn: Some(ChaveDoCloudflare {
            id: ID_FALSO.to_owned(),
            segredo: token.to_owned(),
        }),
        sfu: Some(ChaveDoCloudflare {
            id: APP_FALSO.to_owned(),
            segredo: SEGREDO_FALSO.to_owned(),
        }),
        aceite_relay: Some(1),
        aceite_nuvem: Some(1),
        teto_gb: Some(300),
    })
}

/// O serviço de contas, em memória: guarda os itens como vieram e dá versões
/// como o de verdade.
#[derive(Default)]
struct Servico {
    versao: u64,
    itens: Vec<ItemDaLista>,
}

impl Servico {
    fn gravar(&mut self, pedido: &seele_conta::api::PedidoGravarListas) -> RespostaGravarListas {
        let mut resposta = RespostaGravarListas {
            versao: 0,
            itens: Vec::new(),
        };
        for item in &pedido.itens {
            self.versao += 1;
            self.itens.retain(|i| i.id != item.id);
            self.itens.push(ItemDaLista {
                id: item.id.clone(),
                versao: self.versao,
                apagado: item.apagado,
                cifrado: item.cifrado.clone(),
            });
            resposta.itens.push(VersaoDoItem {
                id: item.id.clone(),
                versao: self.versao,
            });
        }
        resposta.versao = self.versao;
        resposta
    }

    fn desde(&self, versao: u64) -> RespostaListas {
        RespostaListas {
            itens: self
                .itens
                .iter()
                .filter(|i| i.versao > versao)
                .cloned()
                .collect(),
            versao: self.versao,
        }
    }

    fn cifrado_de(&self, id: &str) -> Vec<u8> {
        self.itens
            .iter()
            .find(|i| i.id == id)
            .map(|i| i.cifrado.bytes().to_vec())
            .unwrap()
    }
}

/// O texto que a versão velha guardaria no disco tem algum dos segredos?
fn tem_segredo(texto: &str) -> bool {
    [
        ID_FALSO,
        TOKEN_FALSO,
        APP_FALSO,
        SEGREDO_FALSO,
        "token-novo",
    ]
    .iter()
    .any(|s| texto.contains(s))
}

#[test]
fn a_versao_velha_guarda_o_cloudflare_como_desconhecido_sem_o_segredo_e_nao_estraga() {
    let identidade = [21u8; 32];
    let mut acaso = Contador(21);
    let mut servico = Servico::default();

    // O aparelho novo grava o Cloudflare (e uma amiga).
    let chave_nova = ChaveDasListas::da_identidade(&identidade);
    let mut nova = listas::Lista::default();
    let id_cf = nova.mudar(&chave_nova, cloudflare(TOKEN_FALSO), 10, "novo");
    assert_eq!(id_cf, chave_nova.id_da_cloudflare());
    let amiga = Conteudo::Amigo(Amigo {
        codigo: "ANA".to_owned(),
        nome: "Ana".to_owned(),
        e_ponte: false,
    });
    nova.mudar(&chave_nova, amiga.clone(), 11, "novo");
    let envio = nova.para_enviar(&chave_nova, &mut acaso).unwrap();
    let gravou = servico.gravar(&envio.pedido);
    nova.enviado(&envio, &gravou);
    let cifrado_antes = servico.cifrado_de(&id_cf);

    // O aparelho velho (a 2.0.5, literal) junta: o item abre, é
    // desconhecido, e o que ele guardaria no disco não tem segredo nenhum.
    let chave_velha = listas_2_0_5::ChaveDasListas::da_identidade(&identidade);
    let mut velha = listas_2_0_5::Lista::default();
    let juntou = velha.juntar(&chave_velha, &servico.desde(0));
    assert!(juntou.ilegiveis.is_empty(), "{juntou:?}");
    assert_eq!(juntou.mudaram.len(), 2);
    assert_eq!(
        velha.conteudo(&id_cf),
        Some(&listas_2_0_5::Conteudo::Desconhecido)
    );
    let no_disco = serde_json::to_string(&velha).unwrap();
    assert!(!tem_segredo(&no_disco), "a versão velha guardou o segredo");
    assert!(!tem_segredo(&format!("{velha:?}")));

    // Ela não regrava o desconhecido: nada a enviar.
    assert!(velha
        .para_enviar(&chave_velha, &mut acaso)
        .unwrap()
        .pedido
        .itens
        .is_empty());

    // Ela muda o que conhece (a amiga) e sobe: o item do Cloudflare fica no
    // serviço com os mesmos bytes.
    let id_amiga = velha.mudar(
        &chave_velha,
        listas_2_0_5::Conteudo::Amigo(listas_2_0_5::Amigo {
            codigo: "ANA".to_owned(),
            nome: "Ana Lima".to_owned(),
            e_ponte: false,
        }),
        20,
        "velho",
    );
    let envio_velho = velha.para_enviar(&chave_velha, &mut acaso).unwrap();
    assert_eq!(envio_velho.pedido.itens.len(), 1);
    assert_eq!(envio_velho.pedido.itens[0].id, id_amiga);
    let gravou = servico.gravar(&envio_velho.pedido);
    velha.enviado(&envio_velho, &gravou);
    assert_eq!(servico.cifrado_de(&id_cf), cifrado_antes);

    // O aparelho novo recebe a amiga da velha e continua com o Cloudflare
    // inteiro.
    let versao = nova.versao();
    let juntou = nova.juntar(&chave_nova, &servico.desde(versao));
    assert_eq!(juntou.mudaram, vec![id_amiga.clone()]);
    assert_eq!(nova.conteudo(&id_cf), Some(&cloudflare(TOKEN_FALSO)));

    // O novo troca o token: a velha recebe a troca, ainda desconhecida e sem
    // segredo; e o apagado também chega lá como marca, sem estragar nada.
    nova.mudar(&chave_nova, cloudflare("token-novo"), 30, "novo");
    let envio = nova.para_enviar(&chave_nova, &mut acaso).unwrap();
    let gravou = servico.gravar(&envio.pedido);
    nova.enviado(&envio, &gravou);
    let versao = velha.versao();
    velha.juntar(&chave_velha, &servico.desde(versao));
    assert_eq!(
        velha.conteudo(&id_cf),
        Some(&listas_2_0_5::Conteudo::Desconhecido)
    );
    assert!(!tem_segredo(&serde_json::to_string(&velha).unwrap()));

    assert!(nova.apagar(&id_cf, 40, "novo"));
    let envio = nova.para_enviar(&chave_nova, &mut acaso).unwrap();
    let gravou = servico.gravar(&envio.pedido);
    nova.enviado(&envio, &gravou);
    let versao = velha.versao();
    let juntou = velha.juntar(&chave_velha, &servico.desde(versao));
    assert!(juntou.ilegiveis.is_empty());
    assert_eq!(velha.conteudo(&id_cf), None);
    assert!(velha.registro(&id_cf).unwrap().conteudo.is_none());
    // E a amiga segue igual dos dois lados.
    assert!(matches!(
        velha.conteudo(&id_amiga),
        Some(listas_2_0_5::Conteudo::Amigo(a)) if a.nome == "Ana Lima"
    ));
    assert!(matches!(
        nova.conteudo(&id_amiga),
        Some(Conteudo::Amigo(a)) if a.nome == "Ana Lima"
    ));
}

/// O que vai ao serviço é só o cifrado e o id opaco: nem o segredo, nem o
/// identificador, em nenhuma forma que se reconheça.
#[test]
fn o_pedido_ao_servico_nao_leva_a_chave_em_claro() {
    let chave = ChaveDasListas::da_identidade(&[22u8; 32]);
    let mut lista = listas::Lista::default();
    lista.mudar(&chave, cloudflare(TOKEN_FALSO), 1, "aqui");
    let envio = lista.para_enviar(&chave, &mut Contador(22)).unwrap();
    let corpo = serde_json::to_string(&envio.pedido).unwrap();
    assert!(!tem_segredo(&corpo), "{corpo}");
    let corpo = corpo.to_ascii_lowercase();
    for segredo in [ID_FALSO, TOKEN_FALSO, APP_FALSO, SEGREDO_FALSO] {
        use base64::Engine as _;
        for forma in [
            base64::engine::general_purpose::STANDARD.encode(segredo),
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(segredo),
            segredo.bytes().map(|b| format!("{b:02x}")).collect(),
        ] {
            assert!(!corpo.contains(&forma.to_ascii_lowercase()), "{forma}");
        }
    }
    // E o Debug do item não mostra o segredo nem o identificador inteiro.
    let debug = format!("{:?}", cloudflare(TOKEN_FALSO));
    assert!(!tem_segredo(&debug), "{debug}");
    assert!(debug.contains("…cdef"), "{debug}");
}
