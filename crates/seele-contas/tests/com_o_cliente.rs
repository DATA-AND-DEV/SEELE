//! O serviço de contas (C1) contra a cripto do cliente (C2), pelo HTTP de
//! verdade: os dois foram escritos em paralelo a partir do mesmo contrato, e é
//! aqui que se prova que batem byte a byte — a assinatura de cada ação, os
//! tamanhos, o cofre que volta abrindo, e as listas convergindo entre dois
//! aparelhos.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod comum;

use comum::{subir, Ambiente};
use serde_json::{json, Value};

use seele_conta::api::{
    self, Desafio, PedidoApagarConta, PedidoCriarConta, PedidoEntrar, PedidoTrocarSenha,
    RespostaEntrar, RespostaGravarListas, RespostaListas, RespostaSal,
};
use seele_conta::listas::{Amigo, ChaveDasListas, Conteudo, Lista};
use seele_conta::senha::{self, Parametros};
use seele_conta::{cofre, frase, Aleatorio};

/// Acaso de teste: determinístico, que não precisa ser bom.
struct Acaso(u8);
impl Aleatorio for Acaso {
    fn preencher(&mut self, destino: &mut [u8]) {
        for b in destino {
            self.0 = self.0.wrapping_mul(31).wrapping_add(7);
            *b = self.0;
        }
    }
}

const LEVE: Parametros = Parametros {
    memoria_kib: 8,
    passadas: 1,
    paralelismo: 1,
};

async fn desafio(ambiente: &Ambiente) -> Desafio {
    serde_json::from_value(json!(ambiente.desafio().await)).unwrap()
}

async fn entrar(
    ambiente: &Ambiente,
    email: &str,
    senha_: &str,
    aparelho: &str,
) -> (RespostaEntrar, senha::ChavesDaSenha) {
    let sal: RespostaSal = serde_json::from_value(
        ambiente
            .post(api::rotas::SAL, json!({ "email": email }))
            .await
            .corpo,
    )
    .unwrap();
    let chaves = senha::derivar_com(senha_, sal.sal.bytes(), LEVE).unwrap();
    let pedido = PedidoEntrar {
        email: email.to_owned(),
        auth: chaves.auth.into(),
        aparelho: aparelho.to_owned(),
    };
    let resposta = ambiente
        .post(api::rotas::ENTRAR, serde_json::to_value(&pedido).unwrap())
        .await;
    assert_eq!(resposta.status, 200, "{resposta:?}");
    (serde_json::from_value(resposta.corpo).unwrap(), chaves)
}

#[tokio::test]
async fn a_conta_do_cliente_nasce_entra_recupera_pela_frase_e_sincroniza() {
    let ambiente = subir().await;
    let mut acaso = Acaso(1);
    let identidade = [42u8; 32];
    let email = "Alguem@Exemplo.com";

    // Criar: a chave que já existe no aparelho vira a conta.
    let sal = senha::novo_sal(&mut acaso);
    let chaves = senha::derivar_com("senha boa", &sal, LEVE).unwrap();
    let selado = cofre::selar(&chaves.cofre, &identidade, &mut acaso);
    let pedido = PedidoCriarConta::assinar(
        &identidade,
        email.to_owned(),
        sal.into(),
        chaves.auth.into(),
        selado.try_into().unwrap(),
        desafio(&ambiente).await,
    );
    let criou = ambiente
        .post(api::rotas::CONTAS, serde_json::to_value(&pedido).unwrap())
        .await;
    assert_eq!(criou.status, 201, "{criou:?}");
    let token = ambiente.token_de_confirmacao(email).await;
    assert_eq!(
        ambiente
            .post(api::rotas::CONFIRMAR, json!({ "token": token }))
            .await
            .status,
        200
    );

    // Entrar num aparelho novo: o cofre volta e abre na mesma identidade.
    let (sessao_b, chaves_b) = entrar(&ambiente, email, "senha boa", "notebook").await;
    assert_eq!(
        sessao_b.chave_publica,
        seele_conta::chave_publica(&identidade)
    );
    let aberta = cofre::abrir(&chaves_b.cofre, sessao_b.cofre.bytes()).unwrap();
    assert_eq!(aberta, identidade);

    // Esqueci a senha: as 24 palavras dão a chave, e a chave assina a troca.
    let palavras = frase::Frase::da_chave(&identidade).palavras().join(" ");
    let recuperada = frase::ler(&palavras).unwrap();
    let novo_sal = senha::novo_sal(&mut acaso);
    let novas = senha::derivar_com("senha nova", &novo_sal, LEVE).unwrap();
    let troca = PedidoTrocarSenha::assinar(
        &recuperada,
        novo_sal.into(),
        novas.auth.into(),
        cofre::selar(&novas.cofre, &recuperada, &mut acaso)
            .try_into()
            .unwrap(),
        desafio(&ambiente).await,
    );
    let trocou = ambiente
        .post(api::rotas::SENHA, serde_json::to_value(&troca).unwrap())
        .await;
    assert_eq!(trocou.status, 200, "{trocou:?}");
    // Trocar a senha derruba as sessões abertas: o notebook entra de novo.
    let velha = ambiente
        .com_sessao("GET", &api::rotas::listas_desde(0), None, &sessao_b.sessao)
        .await;
    assert_eq!(
        velha.status, 401,
        "a sessão de antes da troca não vale mais"
    );
    let (sessao_b, _) = entrar(&ambiente, email, "senha nova", "notebook").await;
    let (sessao_a, _) = entrar(&ambiente, email, "senha nova", "pc").await;

    // As listas: o amigo que o notebook guardou aparece no PC, cifrado no meio.
    let chave_das_listas = ChaveDasListas::da_identidade(&identidade);
    let mut no_notebook = Lista::default();
    no_notebook.mudar(
        &chave_das_listas,
        Conteudo::Amigo(Amigo {
            codigo: "ABCD-EFGH-JK".to_owned(),
            nome: "Maria".to_owned(),
            e_ponte: true,
        }),
        1_000,
        "notebook",
    );
    let envio = no_notebook
        .para_enviar(&chave_das_listas, &mut acaso)
        .unwrap();
    let gravou = ambiente
        .com_sessao(
            "POST",
            api::rotas::LISTAS,
            Some(serde_json::to_value(&envio.pedido).unwrap()),
            &sessao_b.sessao,
        )
        .await;
    assert_eq!(gravou.status, 200, "{gravou:?}");
    let gravou: RespostaGravarListas = serde_json::from_value(gravou.corpo).unwrap();
    no_notebook.enviado(&envio, &gravou);
    assert!(
        !serde_json::to_string(&envio.pedido)
            .unwrap()
            .contains("Maria"),
        "o nome do amigo não pode viajar em claro"
    );

    let mut no_pc = Lista::default();
    let lidas = ambiente
        .com_sessao("GET", &api::rotas::listas_desde(0), None, &sessao_a.sessao)
        .await;
    assert_eq!(lidas.status, 200, "{lidas:?}");
    let lidas: RespostaListas = serde_json::from_value(lidas.corpo).unwrap();
    no_pc.juntar(&chave_das_listas, &lidas);
    let amigos: Vec<_> = no_pc
        .itens()
        .filter_map(|(_, c)| match c {
            Conteudo::Amigo(a) => Some(a.nome.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(amigos, ["Maria"]);

    // Apagar a conta, assinado pela chave: depois, entrar falha.
    let apagar = PedidoApagarConta::assinar(&identidade, desafio(&ambiente).await);
    let apagou = ambiente
        .pedir(comum::Pedido {
            metodo: "DELETE",
            caminho: api::rotas::CONTA,
            corpo: Some(serde_json::to_value(&apagar).unwrap()),
            sessao: None,
            ip: "198.51.100.1",
        })
        .await;
    assert_eq!(apagou.status, 200, "{apagou:?}");
    let sal_depois: Value = ambiente
        .post(api::rotas::SAL, json!({ "email": email }))
        .await
        .corpo;
    let sal_depois: RespostaSal = serde_json::from_value(sal_depois).unwrap();
    let chaves = senha::derivar_com("senha nova", sal_depois.sal.bytes(), LEVE).unwrap();
    let pedido = PedidoEntrar {
        email: email.to_owned(),
        auth: chaves.auth.into(),
        aparelho: "pc".to_owned(),
    };
    let depois = ambiente
        .post(api::rotas::ENTRAR, serde_json::to_value(&pedido).unwrap())
        .await;
    assert_ne!(depois.status, 200, "{depois:?}");
}
