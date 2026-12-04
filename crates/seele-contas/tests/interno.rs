//! A rota interna da frota: a autenticação por chave Ed25519, o PUT
//! idempotente, o GET com `bancado` e `sem_bancar_desde`, e o e-mail quando um
//! servidor dorme.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod comum;

use comum::*;
use ed25519_dalek::{Signer as _, SigningKey};
use serde_json::{json, Value};
use sha2::{Digest as _, Sha256};

use seele_contas::{administracao, Planos, Plataforma};

const ID: &str = "0123456789abcdef0123456789abcdef";
const CODIGO: &str = "040G2-08104-0G208-1040A";
const DIA: u64 = 24 * 3600;

fn frota() -> SigningKey {
    SigningKey::from_bytes(&[33; 32])
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn planos() -> Planos {
    Planos::do_texto(include_str!("../planos.exemplo.toml")).unwrap()
}

async fn com_frota() -> Ambiente {
    subir_com_plataforma(
        false,
        Plataforma {
            planos: planos(),
            chave_do_servico: None,
            chave_da_frota: Some(frota().verifying_key().to_bytes()),
            admin_no_painel: false,
        },
    )
    .await
}

/// A assinatura da frota, como o contrato diz.
fn assinar(chave: &SigningKey, metodo: &str, caminho: &str, carimbo: &str, corpo: &[u8]) -> String {
    let mut mensagem = b"seele/frota/interno/v1\n".to_vec();
    for parte in [metodo.as_bytes(), caminho.as_bytes(), carimbo.as_bytes()] {
        mensagem.extend_from_slice(parte);
        mensagem.push(b'\n');
    }
    mensagem.extend_from_slice(&Sha256::digest(corpo));
    b64(&chave.sign(&mensagem).to_bytes())
}

async fn pedir_como_frota(
    ambiente: &Ambiente,
    metodo: &str,
    caminho: &str,
    corpo: Option<Value>,
) -> Resposta {
    let corpo = corpo
        .map(|valor| serde_json::to_vec(&valor).unwrap())
        .unwrap_or_default();
    let carimbo = ambiente.relogio.agora().to_string();
    let assinatura = assinar(&frota(), metodo, caminho, &carimbo, &corpo);
    ambiente
        .pedir_com(
            metodo,
            caminho,
            &corpo,
            None,
            "127.0.0.1",
            &[
                ("Seele-Frota-Carimbo", &carimbo),
                ("Seele-Frota-Assinatura", &assinatura),
            ],
        )
        .await
}

fn corpo_do_servidor(titular: &Pessoa, estado: &str) -> Value {
    json!({
        "conta_titular": hex(titular.chave.verifying_key().as_bytes()),
        "codigo_do_servidor": CODIGO,
        "host_da_frota": "sao-1",
        "estado": estado,
        "bancado_por": { "assinatura_de": hex(titular.chave.verifying_key().as_bytes()) },
    })
}

#[tokio::test]
async fn sem_a_chave_da_frota_o_interno_nao_existe() {
    let ambiente = subir().await;
    let resposta = pedir_como_frota(&ambiente, "GET", "/interno/v1/servidores-na-vps", None).await;
    assert_eq!(resposta.status, 404);
}

#[tokio::test]
async fn recusa_assinatura_de_outra_chave_carimbo_velho_e_corpo_trocado() {
    let ambiente = com_frota().await;
    let caminho = "/interno/v1/servidores-na-vps";
    let carimbo = AGORA.to_string();
    // Outra chave.
    let outra = assinar(
        &SigningKey::from_bytes(&[34; 32]),
        "GET",
        caminho,
        &carimbo,
        b"",
    );
    // Carimbo de 301 s atrás, assinado certo.
    let velho = (AGORA - 301).to_string();
    let do_velho = assinar(&frota(), "GET", caminho, &velho, b"");
    // Assinado para o GET, mandado como PUT.
    let do_get = assinar(&frota(), "GET", caminho, &carimbo, b"");
    for (metodo, c, a) in [
        ("GET", carimbo.as_str(), outra.as_str()),
        ("GET", velho.as_str(), do_velho.as_str()),
        ("PUT", carimbo.as_str(), do_get.as_str()),
    ] {
        let r = ambiente
            .pedir_com(
                metodo,
                caminho,
                b"",
                None,
                "127.0.0.1",
                &[("Seele-Frota-Carimbo", c), ("Seele-Frota-Assinatura", a)],
            )
            .await;
        assert_eq!(r.status, 401, "{metodo} {c}: {r:?}");
        assert_eq!(r.erro(), "frota_nao_autorizada");
    }
    // Sem cabeçalho nenhum.
    let r = ambiente
        .pedir_cru("GET", caminho, b"", None, "127.0.0.1")
        .await;
    assert_eq!(r.status, 401);
    // Com `=` no fim, por tolerância, passa.
    let com_igual = format!("{}==", assinar(&frota(), "GET", caminho, &carimbo, b""));
    let r = ambiente
        .pedir_com(
            "GET",
            caminho,
            b"",
            None,
            "127.0.0.1",
            &[
                ("Seele-Frota-Carimbo", &carimbo),
                ("Seele-Frota-Assinatura", &com_igual),
            ],
        )
        .await;
    assert_eq!(r.status, 200, "{r:?}");
}

#[tokio::test]
async fn o_put_grava_o_get_diz_se_esta_bancado_e_dormir_avisa_uma_vez() {
    let ambiente = com_frota().await;
    let ana = Pessoa::nova(7, "ana@exemplo.com");
    conta_confirmada(&ambiente, &ana).await;
    let caminho = format!("/interno/v1/servidores-na-vps/{ID}");

    let r = pedir_como_frota(
        &ambiente,
        "PUT",
        &caminho,
        Some(corpo_do_servidor(&ana, "criando")),
    )
    .await;
    assert_eq!(r.status, 204, "{r:?}");
    // De novo, igual: idempotente.
    let r = pedir_como_frota(
        &ambiente,
        "PUT",
        &caminho,
        Some(corpo_do_servidor(&ana, "no_ar")),
    )
    .await;
    assert_eq!(r.status, 204, "{r:?}");

    // Sem assinatura: não bancado desde a criação.
    let lista = pedir_como_frota(&ambiente, "GET", "/interno/v1/servidores-na-vps", None).await;
    assert_eq!(lista.status, 200, "{lista:?}");
    assert_eq!(
        lista.corpo["servidores"],
        json!([{
            "id": ID,
            "conta_titular": hex(ana.chave.verifying_key().as_bytes()),
            "estado": "no_ar",
            "bancado": false,
            "titular_beta": false,
            "sem_bancar_desde": AGORA,
        }])
    );

    // Com Premium concedido: bancado. Quando vence, sem bancar desde o fim.
    administracao::conceder_plano(
        &ambiente.servico.config().banco,
        &planos(),
        "ana@exemplo.com",
        "premium",
        Some(1),
        AGORA,
    )
    .unwrap();
    let lista = pedir_como_frota(&ambiente, "GET", "/interno/v1/servidores-na-vps", None).await;
    assert_eq!(lista.corpo["servidores"][0]["bancado"], json!(true));
    assert_eq!(
        lista.corpo["servidores"][0]["sem_bancar_desde"],
        json!(null)
    );
    ambiente.relogio.avancar(DIA + 10);
    ambiente.servico.limpar();
    let lista = pedir_como_frota(&ambiente, "GET", "/interno/v1/servidores-na-vps", None).await;
    assert_eq!(lista.corpo["servidores"][0]["bancado"], json!(false));
    assert_eq!(
        lista.corpo["servidores"][0]["sem_bancar_desde"],
        json!(AGORA + DIA)
    );

    // O titular vê o servidor pela sessão, e grava a aparência pendente.
    let sessao = entrar(&ambiente, &ana, "PC").await;
    let meus = ambiente
        .com_sessao("GET", "/v1/servidores-na-vps", None, &sessao)
        .await;
    assert_eq!(
        meus.corpo["servidores"],
        json!([{ "id": ID, "codigo_do_servidor": CODIGO, "estado": "no_ar" }])
    );
    let ordem = json!({ "nome": "Os amigos", "assinatura": "…" });
    let r = ambiente
        .com_sessao(
            "POST",
            &format!("/v1/servidores-na-vps/{ID}/aparencia"),
            Some(ordem.clone()),
            &sessao,
        )
        .await;
    assert_eq!(r.status, 200, "{r:?}");
    let lista = pedir_como_frota(&ambiente, "GET", "/interno/v1/servidores-na-vps", None).await;
    assert_eq!(lista.corpo["servidores"][0]["aparencia_pendente"], ordem);
    let meus = ambiente
        .com_sessao("GET", "/v1/servidores-na-vps", None, &sessao)
        .await;
    assert_eq!(meus.corpo["servidores"][0]["aparencia_pendente"], ordem);

    // Dormir avisa o titular, com a data em que vira apagado; uma vez só.
    let antes = ambiente.emails().await.len();
    for _ in 0..2 {
        let r = pedir_como_frota(
            &ambiente,
            "PUT",
            &caminho,
            Some(corpo_do_servidor(&ana, "dormindo")),
        )
        .await;
        assert_eq!(r.status, 204, "{r:?}");
    }
    let emails = ambiente.emails().await;
    let novos: Vec<_> = emails[antes..].iter().collect();
    assert_eq!(novos.len(), 1, "{novos:?}");
    assert_eq!(novos[0].para, "ana@exemplo.com");
    assert_eq!(novos[0].assunto, "Seu servidor no SEELE está dormindo");
    assert!(novos[0].corpo.contains(CODIGO), "{}", novos[0].corpo);
    assert!(
        novos[0].corpo.contains("Apagado em: "),
        "{}",
        novos[0].corpo
    );
}

#[tokio::test]
async fn o_put_recusa_o_que_nao_e_do_contrato() {
    let ambiente = com_frota().await;
    let ana = Pessoa::nova(7, "ana@exemplo.com");
    let bom = corpo_do_servidor(&ana, "no_ar");
    let mut casos = Vec::new();
    for (campo, valor) in [
        ("estado", json!("ligado")),
        ("conta_titular", json!("abc")),
        ("codigo_do_servidor", json!("040G2-08104-0G208-1040B")),
        ("host_da_frota", json!("um host com espaço")),
        ("bancado_por", json!({ "contribuicoes": false })),
    ] {
        let mut corpo = bom.clone();
        corpo[campo] = valor;
        casos.push((format!("/interno/v1/servidores-na-vps/{ID}"), corpo));
    }
    casos.push((
        "/interno/v1/servidores-na-vps/0123456789ABCDEF0123456789ABCDEF".to_owned(),
        bom.clone(),
    ));
    for (caminho, corpo) in casos {
        let r = pedir_como_frota(&ambiente, "PUT", &caminho, Some(corpo.clone())).await;
        assert_eq!(r.status, 400, "{caminho} {corpo}: {r:?}");
    }
    // Código nulo e bancado por contribuições valem.
    let mut corpo = bom;
    corpo["codigo_do_servidor"] = json!(null);
    corpo["bancado_por"] = json!({ "contribuicoes": true });
    let r = pedir_como_frota(
        &ambiente,
        "PUT",
        &format!("/interno/v1/servidores-na-vps/{ID}"),
        Some(corpo),
    )
    .await;
    assert_eq!(r.status, 204, "{r:?}");
}

async fn beta(ambiente: &Ambiente) -> Value {
    let lista = pedir_como_frota(ambiente, "GET", "/interno/v1/servidores-na-vps", None).await;
    lista.corpo["servidores"][0]["titular_beta"].clone()
}

#[tokio::test]
async fn a_marca_beta_do_titular_vai_para_a_frota_e_so_o_administrador_a_da() {
    let ambiente = com_frota().await;
    let ana = Pessoa::nova(7, "ana@exemplo.com");
    conta_confirmada(&ambiente, &ana).await;
    let caminho = format!("/interno/v1/servidores-na-vps/{ID}");
    let r = pedir_como_frota(
        &ambiente,
        "PUT",
        &caminho,
        Some(corpo_do_servidor(&ana, "no_ar")),
    )
    .await;
    assert_eq!(r.status, 204, "{r:?}");
    let banco = ambiente.servico.config().banco.clone();
    assert_eq!(beta(&ambiente).await, json!(false));

    // O administrador dá a marca; dar de novo não muda nada.
    let dito = administracao::conceder_beta(&banco, "ana@exemplo.com", AGORA).unwrap();
    assert!(dito.contains("beta tester"), "{dito}");
    let dito = administracao::conceder_beta(&banco, "ana@exemplo.com", AGORA + 5).unwrap();
    assert!(dito.contains("já era"), "{dito}");
    assert_eq!(beta(&ambiente).await, json!(true));
    let lista = administracao::listar(&banco, None).unwrap();
    assert!(
        lista.contains("beta testers:\n  nº 1  ana@exemplo.com  desde "),
        "{lista}"
    );
    assert!(lista.contains("isento do uso justo"), "{lista}");

    // O titular vê a marca no plano; nenhuma rota pública a muda.
    let sessao = entrar(&ambiente, &ana, "PC").await;
    let plano = ambiente.com_sessao("GET", "/v1/plano", None, &sessao).await;
    assert_eq!(plano.corpo["beta_tester"], json!(true));
    assert_eq!(plano.corpo["isento_uso_justo"], json!(true));

    // Desde a 2.0.3, `titular_beta` é a isenção, e não a turma: só a turma
    // (`--sem-isencao`, ou um convite) mantém o uso justo.
    administracao::conceder_beta_com(&banco, "ana@exemplo.com", false, AGORA + 6).unwrap();
    assert_eq!(beta(&ambiente).await, json!(false));
    let plano = ambiente.com_sessao("GET", "/v1/plano", None, &sessao).await;
    assert_eq!(plano.corpo["beta_tester"], json!(true));
    assert_eq!(plano.corpo["isento_uso_justo"], json!(false));
    administracao::conceder_beta(&banco, "ana@exemplo.com", AGORA + 7).unwrap();
    assert_eq!(beta(&ambiente).await, json!(true));

    // Revogar tira; revogar de novo é erro, e um e-mail sem conta também.
    administracao::revogar_beta(&banco, "ana@exemplo.com").unwrap();
    assert!(administracao::revogar_beta(&banco, "ana@exemplo.com").is_err());
    assert!(administracao::conceder_beta(&banco, "ninguem@exemplo.com", AGORA).is_err());
    assert_eq!(beta(&ambiente).await, json!(false));
    let plano = ambiente.com_sessao("GET", "/v1/plano", None, &sessao).await;
    assert_eq!(plano.corpo["beta_tester"], json!(false));
}
