//! **Uma conta criada na página do site entra no app** (desenho da conta,
//! decisão F com o acréscimo de 03/12/2026).
//!
//! A página `get.seele.sh/conta/` cria a conta com o `seele_web_conta.wasm`:
//! uma identidade nova, as 24 palavras dela, o cofre e a assinatura. Este teste
//! é a perna «pelo app» da bancada `apps/seele-app/bancada/conta-pelo-site.cjs`:
//! com o serviço de contas que ela subiu, a conta que o navegador criou e
//! confirmou e as 24 palavras que a página mostrou, ele entra pelo
//! `Conta::entrar` de verdade (o Argon2id com os parâmetros de produção, como
//! o app) num aparelho que já é outra pessoa, confirma a troca (decisão C) e
//! confere que a `identity.key` virou a chave das palavras e da conta.
//!
//! Ignorado por padrão: só roda chamado pela bancada, com
//! `SEELE_BANCADA_CONTAS` (o endereço do serviço), `SEELE_BANCADA_EMAIL`,
//! `SEELE_BANCADA_SENHA`, `SEELE_BANCADA_PALAVRAS` e `SEELE_BANCADA_CODIGO` (o
//! código da conta, como o navegador o mostrou depois de entrar).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use seele_conta::senha::PARAMETROS;
use seele_core::conta::{ConfigDaConta, Conta, Entrou};

fn variavel(nome: &str) -> String {
    std::env::var(nome).unwrap_or_else(|_| panic!("{nome} não veio da bancada"))
}

#[tokio::test]
#[ignore = "perna «pelo app» da bancada conta-pelo-site.cjs"]
async fn a_conta_criada_no_site_entra_no_app_com_a_mesma_identidade() {
    let url = variavel("SEELE_BANCADA_CONTAS");
    let email = variavel("SEELE_BANCADA_EMAIL");
    let senha = variavel("SEELE_BANCADA_SENHA");
    let palavras = variavel("SEELE_BANCADA_PALAVRAS");
    let codigo = variavel("SEELE_BANCADA_CODIGO");

    // Um aparelho que já é outra pessoa: o app de quem usa o SEELE sem conta.
    let casa = tempfile::tempdir().unwrap();
    std::fs::write(casa.path().join("identity.key"), [0x77u8; 32]).unwrap();
    let conta = Conta::abrir(ConfigDaConta {
        home: casa.path().to_path_buf(),
        pasta_da_identidade: casa.path().to_path_buf(),
        url,
        aparelho: "PC da bancada".to_owned(),
        parametros: PARAMETROS,
    })
    .unwrap();

    let troca = match conta.entrar(&email, &senha).await.unwrap() {
        Entrou::OutraPessoa(troca) => troca,
        Entrou::MesmaPessoa { .. } => panic!("o aparelho já era a pessoa da conta"),
    };
    assert_eq!(
        troca.resumo().codigo_novo,
        codigo,
        "o app abriu outra pessoa"
    );
    conta.confirmar_troca(troca).unwrap();
    assert!(conta.estado().entrou);
    assert_eq!(conta.codigo().unwrap(), codigo);

    // As 24 palavras que a página mostrou são esta identidade.
    let da_frase = seele_conta::frase::ler(&palavras).unwrap();
    let no_disco = std::fs::read(casa.path().join("identity.key")).unwrap();
    assert_eq!(
        no_disco, da_frase,
        "as palavras da página não são a identidade da conta"
    );
    assert!(conta.recuperar_pela_frase(&palavras).unwrap().is_none());
    println!("conta-criada-no-site (app): entrou como {codigo}");
}
