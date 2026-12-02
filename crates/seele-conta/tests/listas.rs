//! As listas sincronizadas: a chave sai da identidade, cada item vai cifrado
//! com um id que o servidor não lê, e a junção é por item (o último que mudou
//! vence; apagar é uma marca).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use seele_conta::api::{ItemDaLista, RespostaGravarListas, RespostaListas, VersaoDoItem};
use seele_conta::listas::{
    self, Amigo, ChaveDasListas, Conteudo, Lista, Perfil, Preferencia, Registro, Servidor,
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

fn amigo(codigo: &str, nome: &str) -> Conteudo {
    Conteudo::Amigo(Amigo {
        codigo: codigo.to_owned(),
        nome: nome.to_owned(),
        e_ponte: false,
    })
}

fn servidor(chave: &str, nome: &str) -> Conteudo {
    Conteudo::Servidor(Servidor {
        chave: chave.to_owned(),
        nome: nome.to_owned(),
        endereco: Some("seele.exemplo:7777".to_owned()),
        convite: None,
        icone: None,
        hospedado_em: None,
    })
}

/// Leva o que `a` tem para enviar até um «servidor» de memória e devolve o que
/// `b` leria com `GET /v1/listas?desde=…`, atribuindo versões como o C1.
struct ServidorDeMemoria {
    versao: u64,
    itens: Vec<ItemDaLista>,
}

impl ServidorDeMemoria {
    fn novo() -> Self {
        Self {
            versao: 0,
            itens: Vec::new(),
        }
    }

    fn gravar(&mut self, lista: &mut Lista, chave: &ChaveDasListas, acaso: &mut Contador) {
        let envio = lista.para_enviar(chave, acaso).unwrap();
        let mut resposta = RespostaGravarListas {
            versao: 0,
            itens: Vec::new(),
        };
        for item in &envio.pedido.itens {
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
        lista.enviado(&envio, &resposta);
    }

    fn ler(&self, desde: u64) -> RespostaListas {
        RespostaListas {
            itens: self
                .itens
                .iter()
                .filter(|i| i.versao > desde)
                .cloned()
                .collect(),
            versao: self.versao,
        }
    }
}

#[test]
fn a_chave_das_listas_sai_da_identidade_com_rotulo_proprio() {
    let a = ChaveDasListas::da_identidade(&[1u8; 32]);
    let b = ChaveDasListas::da_identidade(&[1u8; 32]);
    let c = ChaveDasListas::da_identidade(&[2u8; 32]);
    assert_eq!(a.bytes(), b.bytes());
    assert_ne!(a.bytes(), c.bytes());
    // Nunca a própria identidade.
    assert_ne!(a.bytes(), &[1u8; 32]);
    // HKDF-SHA-256(ikm = identidade, sal vazio, info = "seele-listas-v1"),
    // conferido fora com o `hkdf` do Python (RFC 5869).
    let hex: String = a.bytes().iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(hex, VETOR_CHAVE_DAS_LISTAS);
}

const VETOR_CHAVE_DAS_LISTAS: &str =
    "7a00e953f350a31229f3b426701b9f03ded9aaa8510a00d1832adf63affc4e85";

#[test]
fn o_id_do_item_e_estavel_entre_aparelhos_e_opaco() {
    let chave = ChaveDasListas::da_identidade(&[5u8; 32]);
    let id1 = chave.id_do_item(&amigo("ABCD-EFGH", "Ana"));
    let id2 = chave.id_do_item(&amigo("ABCD-EFGH", "Ana renomeada"));
    assert_eq!(id1, id2, "o mesmo amigo é o mesmo item, mude o nome ou não");
    assert!(!id1.contains("ABCD"));
    let outro = chave.id_do_item(&amigo("ZZZZ-YYYY", "Bia"));
    assert_ne!(id1, outro);
    // Tipos diferentes com a mesma chave natural não colidem.
    let como_servidor = chave.id_do_item(&servidor("ABCD-EFGH", "x"));
    assert_ne!(id1, como_servidor);
    // Outra pessoa, outro id para o mesmo amigo.
    let de_outra = ChaveDasListas::da_identidade(&[6u8; 32]).id_do_item(&amigo("ABCD-EFGH", "Ana"));
    assert_ne!(id1, de_outra);
}

#[test]
fn o_item_cifrado_nao_mostra_nada_e_abre_so_no_mesmo_id() {
    let chave = ChaveDasListas::da_identidade(&[7u8; 32]);
    let mut acaso = Contador(1);
    let registro = Registro {
        mudado_em: 1_000,
        aparelho: "PC da sala".to_owned(),
        conteudo: Some(amigo("ABCD-EFGH", "Ana")),
    };
    let id = chave.id_do_item(registro.conteudo.as_ref().unwrap());
    let cifrado = listas::cifrar(&chave, &id, &registro, &mut acaso).unwrap();
    let texto = String::from_utf8_lossy(&cifrado);
    assert!(!texto.contains("Ana") && !texto.contains("ABCD"));
    assert_eq!(listas::decifrar(&chave, &id, &cifrado).unwrap(), registro);
    // O servidor trocando o conteúdo de um id por outro não passa.
    assert!(listas::decifrar(&chave, "outro-id", &cifrado).is_err());
    // Outra pessoa não abre.
    let outra = ChaveDasListas::da_identidade(&[8u8; 32]);
    assert!(listas::decifrar(&outra, &id, &cifrado).is_err());
}

#[test]
fn o_ultimo_que_mudou_vence_e_o_empate_se_resolve_igual_nos_dois_lados() {
    let velho = Registro {
        mudado_em: 10,
        aparelho: "a".to_owned(),
        conteudo: Some(amigo("X", "velho")),
    };
    let novo = Registro {
        mudado_em: 20,
        aparelho: "a".to_owned(),
        conteudo: Some(amigo("X", "novo")),
    };
    assert!(listas::vence(&novo, &velho));
    assert!(!listas::vence(&velho, &novo));
    let empate_b = Registro {
        mudado_em: 10,
        aparelho: "b".to_owned(),
        conteudo: Some(amigo("X", "b")),
    };
    assert!(listas::vence(&empate_b, &velho) != listas::vence(&velho, &empate_b));
    // Mesmo instante e mesmo aparelho: apagar vence (a marca não se perde).
    let apagado = Registro {
        mudado_em: 10,
        aparelho: "a".to_owned(),
        conteudo: None,
    };
    assert!(listas::vence(&apagado, &velho));
    assert!(!listas::vence(&velho, &apagado));
}

#[test]
fn dois_aparelhos_convergem_pelo_servidor() {
    let identidade = [9u8; 32];
    let chave = ChaveDasListas::da_identidade(&identidade);
    let mut acaso = Contador(42);
    let mut servidor_contas = ServidorDeMemoria::novo();
    let mut pc = Lista::default();
    let mut notebook = Lista::default();

    let id_ana = pc.mudar(&chave, amigo("ANA", "Ana"), 100, "PC");
    pc.mudar(&chave, servidor("S1", "Servidor do grupo"), 101, "PC");
    pc.mudar(
        &chave,
        Conteudo::Perfil(Perfil {
            nome: Some("Alex".to_owned()),
            avatar: None,
            banner: None,
        }),
        102,
        "PC",
    );
    servidor_contas.gravar(&mut pc, &chave, &mut acaso);
    assert!(pc
        .para_enviar(&chave, &mut acaso)
        .unwrap()
        .pedido
        .itens
        .is_empty());

    let juntou = notebook.juntar(&chave, &servidor_contas.ler(notebook.versao()));
    assert_eq!(juntou.mudaram.len(), 3);
    assert!(juntou.ilegiveis.is_empty());
    assert_eq!(notebook.versao(), 3);
    assert_eq!(notebook.conteudo(&id_ana), Some(&amigo("ANA", "Ana")));

    // O notebook renomeia a Ana depois; o PC apaga a Ana antes (relógio dele
    // atrás). Quem mudou por último vence, nos dois lados.
    notebook.mudar(&chave, amigo("ANA", "Ana Paula"), 200, "notebook");
    assert!(pc.apagar(&id_ana, 150, "PC"));
    servidor_contas.gravar(&mut pc, &chave, &mut acaso);
    servidor_contas.gravar(&mut notebook, &chave, &mut acaso);

    pc.juntar(&chave, &servidor_contas.ler(pc.versao()));
    notebook.juntar(&chave, &servidor_contas.ler(notebook.versao()));
    assert_eq!(pc.conteudo(&id_ana), Some(&amigo("ANA", "Ana Paula")));
    assert_eq!(notebook.conteudo(&id_ana), Some(&amigo("ANA", "Ana Paula")));

    // Agora o PC apaga por último: a marca chega ao notebook.
    assert!(pc.apagar(&id_ana, 300, "PC"));
    servidor_contas.gravar(&mut pc, &chave, &mut acaso);
    notebook.juntar(&chave, &servidor_contas.ler(notebook.versao()));
    assert_eq!(notebook.conteudo(&id_ana), None);
    assert!(notebook.itens().all(|(id, _)| id != id_ana));
    assert_eq!(notebook.itens().count(), 2);
}

#[test]
fn um_item_remoto_mais_velho_nao_apaga_a_mudanca_local_e_ela_volta_a_subir() {
    let chave = ChaveDasListas::da_identidade(&[3u8; 32]);
    let mut acaso = Contador(5);
    let mut servidor_contas = ServidorDeMemoria::novo();
    let mut a = Lista::default();
    let mut b = Lista::default();
    let id = a.mudar(&chave, amigo("Q", "de a"), 50, "a");
    servidor_contas.gravar(&mut a, &chave, &mut acaso);
    b.mudar(&chave, amigo("Q", "de b, depois"), 60, "b");
    let juntou = b.juntar(&chave, &servidor_contas.ler(0));
    assert!(juntou.mudaram.is_empty());
    assert_eq!(b.conteudo(&id), Some(&amigo("Q", "de b, depois")));
    let envio = b.para_enviar(&chave, &mut acaso).unwrap();
    assert_eq!(envio.pedido.itens.len(), 1);
}

#[test]
fn mudar_de_novo_no_mesmo_aparelho_nunca_volta_no_tempo() {
    let chave = ChaveDasListas::da_identidade(&[4u8; 32]);
    let mut lista = Lista::default();
    let id = lista.mudar(&chave, amigo("R", "1"), 1_000, "a");
    // O relógio do aparelho voltou: a segunda mudança ainda tem de vencer a
    // primeira, ou ela se perderia na próxima junção.
    lista.mudar(&chave, amigo("R", "2"), 500, "a");
    let registro = lista.registro(&id).unwrap();
    assert!(registro.mudado_em > 1_000);
}

#[test]
fn o_envio_respondido_nao_apaga_uma_mudanca_feita_no_meio() {
    let chave = ChaveDasListas::da_identidade(&[10u8; 32]);
    let mut acaso = Contador(11);
    let mut lista = Lista::default();
    let id = lista.mudar(&chave, amigo("M", "1"), 10, "a");
    let envio = lista.para_enviar(&chave, &mut acaso).unwrap();
    // Uma mudança entre o envio e a resposta.
    lista.mudar(&chave, amigo("M", "2"), 20, "a");
    lista.enviado(
        &envio,
        &RespostaGravarListas {
            versao: 1,
            itens: vec![VersaoDoItem {
                id: id.clone(),
                versao: 1,
            }],
        },
    );
    let de_novo = lista.para_enviar(&chave, &mut acaso).unwrap();
    assert_eq!(de_novo.pedido.itens.len(), 1);
}

#[test]
fn item_que_nao_abre_e_contado_e_nao_derruba_a_juncao() {
    let chave = ChaveDasListas::da_identidade(&[12u8; 32]);
    let mut lista = Lista::default();
    let resposta = RespostaListas {
        itens: vec![ItemDaLista {
            id: "lixo".to_owned(),
            versao: 1,
            apagado: false,
            cifrado: vec![1, 2, 3].try_into().unwrap(),
        }],
        versao: 1,
    };
    let juntou = lista.juntar(&chave, &resposta);
    assert_eq!(juntou.ilegiveis, vec!["lixo".to_owned()]);
    assert_eq!(lista.versao(), 1);
}

#[test]
fn tipos_que_esta_versao_nao_conhece_sao_guardados_sem_quebrar() {
    let chave = ChaveDasListas::da_identidade(&[13u8; 32]);
    let mut acaso = Contador(13);
    // Um aparelho mais novo grava um tipo que este não conhece.
    let futuro =
        br#"{"v":1,"mudado_em":5,"aparelho":"novo","conteudo":{"tipo":"bloqueado","codigo":"ZZ"}}"#;
    let cifrado = listas::cifrar_bruto(&chave, "id-futuro", futuro, &mut acaso).unwrap();
    let mut lista = Lista::default();
    let juntou = lista.juntar(
        &chave,
        &RespostaListas {
            itens: vec![ItemDaLista {
                id: "id-futuro".to_owned(),
                versao: 1,
                apagado: false,
                cifrado: cifrado.try_into().unwrap(),
            }],
            versao: 1,
        },
    );
    assert!(juntou.ilegiveis.is_empty());
    assert_eq!(lista.conteudo("id-futuro"), Some(&Conteudo::Desconhecido));
    // Não é reenviado: quem não entende não regrava.
    assert!(lista
        .para_enviar(&chave, &mut acaso)
        .unwrap()
        .pedido
        .itens
        .is_empty());
}

#[test]
fn preferencia_e_amigo_ponte_vao_e_voltam() {
    let chave = ChaveDasListas::da_identidade(&[14u8; 32]);
    let mut acaso = Contador(14);
    let mut servidor_contas = ServidorDeMemoria::novo();
    let mut a = Lista::default();
    let ponte = Conteudo::Amigo(Amigo {
        codigo: "P".to_owned(),
        nome: "Pedro".to_owned(),
        e_ponte: true,
    });
    let pref = Conteudo::Preferencia(Preferencia {
        nome: "tema".to_owned(),
        valor: serde_json::json!("escuro"),
    });
    let id_ponte = a.mudar(&chave, ponte.clone(), 1, "a");
    let id_pref = a.mudar(&chave, pref.clone(), 2, "a");
    servidor_contas.gravar(&mut a, &chave, &mut acaso);
    let mut b = Lista::default();
    b.juntar(&chave, &servidor_contas.ler(0));
    assert_eq!(b.conteudo(&id_ponte), Some(&ponte));
    assert_eq!(b.conteudo(&id_pref), Some(&pref));
}

#[test]
fn a_lista_se_guarda_e_volta_em_json() {
    let chave = ChaveDasListas::da_identidade(&[15u8; 32]);
    let mut lista = Lista::default();
    lista.mudar(&chave, amigo("J", "João"), 1, "a");
    let json = serde_json::to_string(&lista).unwrap();
    let volta: Lista = serde_json::from_str(&json).unwrap();
    assert_eq!(volta, lista);
}
