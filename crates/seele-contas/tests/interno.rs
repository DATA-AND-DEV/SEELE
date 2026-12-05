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

// ---------------------------------------------------------------- a aparência real (2.0.5)

/// Um PUT de bytes crus como a frota.
async fn imagem_como_frota(ambiente: &Ambiente, sha256: &str, bytes: &[u8]) -> Resposta {
    let caminho = format!("/interno/v1/imagens-de-servidor/{sha256}");
    let carimbo = ambiente.relogio.agora().to_string();
    let assinatura = assinar(&frota(), "PUT", &caminho, &carimbo, bytes);
    ambiente
        .pedir_com(
            "PUT",
            &caminho,
            bytes,
            None,
            "127.0.0.1",
            &[
                ("Seele-Frota-Carimbo", &carimbo),
                ("Seele-Frota-Assinatura", &assinatura),
            ],
        )
        .await
}

fn sha(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

fn descrever(tipo: &str, bytes: &[u8]) -> Value {
    json!({ "sha256": sha(bytes), "tipo": tipo, "bytes": bytes.len() })
}

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n o icone";
const GIF: &[u8] = b"GIF89a o banner animado";

async fn servidor_da(ambiente: &Ambiente, pessoa: &Pessoa, id: &str) {
    let r = pedir_como_frota(
        ambiente,
        "PUT",
        &format!("/interno/v1/servidores-na-vps/{id}"),
        Some(corpo_do_servidor(pessoa, "no_ar")),
    )
    .await;
    assert_eq!(r.status, 204, "{r:?}");
}

#[tokio::test]
async fn a_aparencia_real_pede_as_imagens_que_faltam_e_so_o_titular_as_le() {
    let ambiente = com_frota().await;
    let ana = Pessoa::nova(7, "ana@exemplo.com");
    let bia = Pessoa::nova(8, "bia@exemplo.com");
    conta_confirmada(&ambiente, &ana).await;
    conta_confirmada(&ambiente, &bia).await;
    servidor_da(&ambiente, &ana, ID).await;
    const OUTRO: &str = "fedcba9876543210fedcba9876543210";
    servidor_da(&ambiente, &bia, OUTRO).await;
    let atual = format!("/interno/v1/servidores-na-vps/{ID}/aparencia-atual");
    let resumo = json!({
        "nome": "Casa da Ana",
        "icone": descrever("image/png", PNG),
        "icone_animado": null,
        "banner": descrever("image/gif", GIF),
        "ultima_ordem": null,
    });

    // As imagens ainda não chegaram: 409 com as duas.
    let r = pedir_como_frota(&ambiente, "PUT", &atual, Some(resumo.clone())).await;
    assert_eq!(r.status, 409, "{r:?}");
    assert_eq!(r.corpo["erro"], "imagens_ausentes");
    assert_eq!(r.corpo["faltam"], json!([sha(PNG), sha(GIF)]));
    // A frota manda: o hash tem de bater, e os bytes têm de ser imagem.
    assert_eq!(
        imagem_como_frota(&ambiente, &sha(PNG), GIF).await.status,
        400
    );
    let html = b"<html>oi</html>";
    let r = imagem_como_frota(&ambiente, &sha(html), html).await;
    assert_eq!((r.status, r.erro()), (400, "imagem_invalida"));
    for bytes in [PNG, GIF, PNG] {
        assert_eq!(
            imagem_como_frota(&ambiente, &sha(bytes), bytes)
                .await
                .status,
            204
        );
    }
    let r = pedir_como_frota(&ambiente, "PUT", &atual, Some(resumo.clone())).await;
    assert_eq!(r.status, 204, "{r:?}");

    // O titular lê a aparência real e as imagens; com cache imutável e privado.
    let sessao_da_ana = entrar(&ambiente, &ana, "PC").await;
    let meus = ambiente
        .com_sessao("GET", "/v1/servidores-na-vps", None, &sessao_da_ana)
        .await;
    let a = &meus.corpo["servidores"][0]["aparencia_atual"];
    assert_eq!(a["nome"], "Casa da Ana");
    assert_eq!(a["banner"], descrever("image/gif", GIF));
    assert_eq!(a["icone_animado"], Value::Null);
    assert_eq!(a["visto_em"], json!(AGORA));
    let rota = |id: &str, h: &str| format!("/v1/servidores-na-vps/{id}/imagem/{h}");
    let (status, cabeca, corpo) = ambiente
        .pedir_binario("GET", &rota(ID, &sha(GIF)), &[], &sessao_da_ana)
        .await;
    assert_eq!((status, corpo.as_slice()), (200, GIF));
    assert!(cabeca.contains("content-type: image/gif"), "{cabeca}");
    assert!(
        cabeca.contains("cache-control: private, max-age=31536000, immutable"),
        "{cabeca}"
    );
    assert!(
        cabeca.contains("x-content-type-options: nosniff"),
        "{cabeca}"
    );

    // Outra pessoa não lê: nem pelo servidor da Ana, nem pelo dela citando o
    // hash da Ana; sem sessão, 401.
    let sessao_da_bia = entrar(&ambiente, &bia, "PC").await;
    for caminho in [rota(ID, &sha(GIF)), rota(OUTRO, &sha(GIF))] {
        let (status, _, corpo) = ambiente
            .pedir_binario("GET", &caminho, &[], &sessao_da_bia)
            .await;
        assert_eq!(status, 404, "{caminho}");
        assert!(!corpo.windows(GIF.len()).any(|w| w == GIF));
    }
    let sem = ambiente
        .pedir_cru("GET", &rota(ID, &sha(GIF)), &[], None, "198.51.100.1")
        .await;
    assert_eq!(sem.status, 401);
    // Hash que a aparência não cita, hash torto: 404.
    for h in [sha(b"outra"), "../../etc/passwd".to_owned()] {
        let (status, _, _) = ambiente
            .pedir_binario("GET", &rota(ID, &h), &[], &sessao_da_ana)
            .await;
        assert_eq!(status, 404, "{h}");
    }

    // Uma imagem grande demais vai sem bytes, e não se lê — nem quando os
    // bytes estão aqui (o banner de antes, com o mesmo hash).
    let mut grande = resumo.clone();
    grande["banner"] = json!({ "sha256": sha(GIF), "tipo": "image/gif", "bytes": 5 << 20 });
    let r = pedir_como_frota(&ambiente, "PUT", &atual, Some(grande.clone())).await;
    assert_eq!(r.status, 204, "{r:?}");
    let meus = ambiente
        .com_sessao("GET", "/v1/servidores-na-vps", None, &sessao_da_ana)
        .await;
    assert_eq!(
        meus.corpo["servidores"][0]["aparencia_atual"]["banner"]["grande_demais"],
        json!(true)
    );
    let (status, _, _) = ambiente
        .pedir_binario("GET", &rota(ID, &sha(GIF)), &[], &sessao_da_ana)
        .await;
    assert_eq!(status, 404, "guardada, mas não citada com bytes");
    // O GIF ficou órfão: não sai antes de uma hora…
    ambiente.relogio.avancar(3599);
    ambiente.servico.limpar();
    let r = pedir_como_frota(&ambiente, "PUT", &atual, Some(resumo.clone())).await;
    assert_eq!(r.status, 204, "ainda estava aqui: {r:?}");
    let r = pedir_como_frota(&ambiente, "PUT", &atual, Some(grande)).await;
    assert_eq!(r.status, 204);
    let (status, _, _) = ambiente
        .pedir_binario("GET", &rota(ID, &sha(PNG)), &[], &sessao_da_ana)
        .await;
    assert_eq!(status, 200, "o ícone continua citado");
    // …e sai depois.
    ambiente.relogio.avancar(2);
    ambiente.servico.limpar();
    let r = pedir_como_frota(&ambiente, "PUT", &atual, Some(resumo.clone())).await;
    assert_eq!(r.status, 409, "o GIF saiu como órfão: {r:?}");
    assert_eq!(r.corpo["faltam"], json!([sha(GIF)]));

    // O servidor apagado perde a aparência real, e as imagens não se leem.
    assert_eq!(
        imagem_como_frota(&ambiente, &sha(GIF), GIF).await.status,
        204
    );
    assert_eq!(
        pedir_como_frota(&ambiente, "PUT", &atual, Some(resumo.clone()))
            .await
            .status,
        204
    );
    let r = pedir_como_frota(
        &ambiente,
        "PUT",
        &format!("/interno/v1/servidores-na-vps/{ID}"),
        Some(corpo_do_servidor(&ana, "apagado")),
    )
    .await;
    assert_eq!(r.status, 204);
    let (status, _, _) = ambiente
        .pedir_binario("GET", &rota(ID, &sha(GIF)), &[], &sessao_da_ana)
        .await;
    assert_eq!(status, 404);
    assert_eq!(
        pedir_como_frota(&ambiente, "PUT", &atual, Some(resumo))
            .await
            .status,
        404,
        "servidor apagado não ganha aparência"
    );
    // Se o mesmo id voltasse, voltaria sem a aparência de antes.
    servidor_da(&ambiente, &ana, ID).await;
    let meus = ambiente
        .com_sessao("GET", "/v1/servidores-na-vps", None, &sessao_da_ana)
        .await;
    assert_eq!(
        meus.corpo["servidores"][0].get("aparencia_atual"),
        None,
        "{meus:?}"
    );
}

#[tokio::test]
async fn a_aparencia_real_recusa_o_torto_e_tira_a_pendente_tratada() {
    let ambiente = com_frota().await;
    let ana = Pessoa::nova(7, "ana@exemplo.com");
    conta_confirmada(&ambiente, &ana).await;
    servidor_da(&ambiente, &ana, ID).await;
    let atual = format!("/interno/v1/servidores-na-vps/{ID}/aparencia-atual");
    let base = json!({ "nome": "Casa", "icone": null, "icone_animado": null, "banner": null, "ultima_ordem": null });

    // Servidor que não existe, id torto, corpo fora do contrato.
    let r = pedir_como_frota(
        &ambiente,
        "PUT",
        "/interno/v1/servidores-na-vps/fedcba9876543210fedcba9876543210/aparencia-atual",
        Some(base.clone()),
    )
    .await;
    assert_eq!(r.status, 404);
    let r = pedir_como_frota(
        &ambiente,
        "PUT",
        "/interno/v1/servidores-na-vps/XYZ/aparencia-atual",
        Some(base.clone()),
    )
    .await;
    assert_eq!(r.status, 404);
    let mut tortos = Vec::new();
    for (campo, valor) in [
        ("nome", json!("")),
        ("nome", json!("x".repeat(129))),
        (
            "icone",
            json!({ "sha256": "ab", "tipo": "image/png", "bytes": 1 }),
        ),
        (
            "icone",
            json!({ "sha256": "ab".repeat(32), "tipo": "text/html", "bytes": 1 }),
        ),
        (
            "icone",
            json!({ "sha256": "ab".repeat(32), "tipo": "image/png", "bytes": 0 }),
        ),
        (
            "ultima_ordem",
            json!({ "assinatura_sha256": "ab".repeat(32), "resultado": "talvez", "quando": 1 }),
        ),
        (
            "ultima_ordem",
            json!({ "assinatura_sha256": "ab".repeat(32), "resultado": "recusada", "motivo": "<b>", "quando": 1 }),
        ),
        ("sobra", json!(1)),
    ] {
        let mut corpo = base.clone();
        corpo[campo] = valor;
        tortos.push(corpo);
    }
    for corpo in tortos {
        let r = pedir_como_frota(&ambiente, "PUT", &atual, Some(corpo.clone())).await;
        assert_eq!(r.status, 400, "{corpo}");
    }
    // Sem a frota: 401.
    let r = ambiente
        .pedir_cru(
            "PUT",
            &atual,
            &serde_json::to_vec(&base).unwrap(),
            None,
            "127.0.0.1",
        )
        .await;
    assert_eq!(r.status, 401);

    // A ordem pendente sai quando o servidor diz que a tratou (pelo SHA-256
    // do texto da assinatura), e só ela.
    let sessao = entrar(&ambiente, &ana, "PC").await;
    let ordem = json!({ "nome": "Casa Nova", "assinatura": "QUJDRA" });
    let r = ambiente
        .com_sessao(
            "POST",
            &format!("/v1/servidores-na-vps/{ID}/aparencia"),
            Some(ordem.clone()),
            &sessao,
        )
        .await;
    assert_eq!(r.status, 200);
    let mut outra = base.clone();
    outra["ultima_ordem"] =
        json!({ "assinatura_sha256": sha(b"outra"), "resultado": "aplicada", "quando": AGORA });
    assert_eq!(
        pedir_como_frota(&ambiente, "PUT", &atual, Some(outra))
            .await
            .status,
        204
    );
    let lista = pedir_como_frota(&ambiente, "GET", "/interno/v1/servidores-na-vps", None).await;
    assert_eq!(lista.corpo["servidores"][0]["aparencia_pendente"], ordem);
    let mut tratada = base.clone();
    tratada["nome"] = json!("Casa Nova");
    tratada["ultima_ordem"] = json!({
        "assinatura_sha256": sha(b"QUJDRA"), "resultado": "recusada", "motivo": "imagem_invalida", "quando": AGORA,
    });
    assert_eq!(
        pedir_como_frota(&ambiente, "PUT", &atual, Some(tratada))
            .await
            .status,
        204
    );
    let lista = pedir_como_frota(&ambiente, "GET", "/interno/v1/servidores-na-vps", None).await;
    assert_eq!(lista.corpo["servidores"][0].get("aparencia_pendente"), None);
    let meus = ambiente
        .com_sessao("GET", "/v1/servidores-na-vps", None, &sessao)
        .await;
    let ultima = &meus.corpo["servidores"][0]["aparencia_atual"]["ultima_ordem"];
    assert_eq!(ultima["resultado"], "recusada");
    assert_eq!(ultima["motivo"], "imagem_invalida");
}

#[tokio::test]
async fn o_painel_manda_ate_4_mib_por_imagem_e_a_frota_guarda_ate_4_mib() {
    use base64::Engine as _;
    let ambiente = com_frota().await;
    let ana = Pessoa::nova(7, "ana@exemplo.com");
    conta_confirmada(&ambiente, &ana).await;
    servidor_da(&ambiente, &ana, ID).await;
    let sessao = entrar(&ambiente, &ana, "PC").await;
    let data_url = |n: usize| {
        let mut bytes = b"GIF89a".to_vec();
        bytes.resize(n, 7);
        format!(
            "data:image/gif;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(bytes)
        )
    };
    let teto = 4 * 1024 * 1024;
    let caminho = format!("/v1/servidores-na-vps/{ID}/aparencia");
    // Duas imagens de 4 MiB (o GIF do dono tem de 1 a 3 MB): passa.
    let ordem = json!({ "nome": "Casa", "imagem": data_url(teto), "banner": data_url(teto), "assinatura": "x" });
    let r = ambiente
        .com_sessao("POST", &caminho, Some(ordem), &sessao)
        .await;
    assert_eq!(r.status, 200, "{}", r.erro());
    // Uma de 4 MiB + 1 byte, mesmo com o corpo dentro do teto: 413.
    for campo in ["imagem", "banner"] {
        let mut ordem = json!({ "nome": "Casa", "assinatura": "x" });
        ordem[campo] = json!(data_url(teto + 1));
        let r = ambiente
            .com_sessao("POST", &caminho, Some(ordem), &sessao)
            .await;
        assert_eq!(
            (r.status, r.erro()),
            (413, "imagem_grande_demais"),
            "{campo}"
        );
    }
    // Um corpo acima do teto do pedido: 413 antes de ler.
    let ordem = json!({ "nome": "Casa", "imagem": data_url(teto), "banner": data_url(teto), "sobra": "x".repeat(100 * 1024) });
    let r = ambiente
        .com_sessao("POST", &caminho, Some(ordem), &sessao)
        .await;
    assert_eq!((r.status, r.erro()), (413, "grande_demais"));

    // A frota: uma imagem de 4 MiB entra; uma de 4 MiB + 1 não.
    let mut gif = b"GIF89a".to_vec();
    gif.resize(teto, 1);
    assert_eq!(
        imagem_como_frota(&ambiente, &sha(&gif), &gif).await.status,
        204
    );
    gif.push(1);
    let r = imagem_como_frota(&ambiente, &sha(&gif), &gif).await;
    assert_eq!(r.status, 413);
}

// ---------------------------------------------------------------- os MODs pelo painel (2.0.6)

/// A ordem de MODs como o painel a monta (`pedirMods`): o conjunto, a base, a
/// chave da sessão e a assinatura de «mods-do-servidor» sobre `[id, base,
/// quantos, id₁, versão₁, hash₁, …]`, com um desafio do serviço.
fn ordem_de_mods(
    pessoa: &Pessoa,
    id: &str,
    desafio: &str,
    ligados: &[(&str, &str, &str)],
    base: &str,
) -> Value {
    let quantos = ligados.len().to_string();
    let mut campos = vec![id, base, quantos.as_str()];
    for (mod_id, versao, hash) in ligados {
        campos.extend([*mod_id, *versao, *hash]);
    }
    json!({
        "ligados": ligados.iter().map(|(id, versao, hash)| json!({"id": id, "versao": versao, "hash": hash})).collect::<Vec<_>>(),
        "base": base,
        "chave_publica": pessoa.chave_publica(),
        "desafio": desafio,
        "assinatura": pessoa.assinar("mods-do-servidor", desafio, &campos),
    })
}

#[tokio::test]
async fn o_titular_pede_os_mods_assinados_e_so_ele() {
    let ambiente = com_frota().await;
    let ana = Pessoa::nova(7, "ana@exemplo.com");
    let bia = Pessoa::nova(8, "bia@exemplo.com");
    conta_confirmada(&ambiente, &ana).await;
    conta_confirmada(&ambiente, &bia).await;
    servidor_da(&ambiente, &ana, ID).await;
    let rota = format!("/v1/servidores-na-vps/{ID}/mods");
    let estilo = "ab".repeat(32);
    let sessao_da_ana = entrar(&ambiente, &ana, "PC").await;
    let sessao_da_bia = entrar(&ambiente, &bia, "PC").await;

    // Sem sessão: 401.
    let d = ambiente.desafio().await;
    let ordem = ordem_de_mods(&ana, ID, &d, &[("seele/estilo", "5.0.1", &estilo)], "");
    let r = ambiente
        .pedir_cru(
            "POST",
            &rota,
            &serde_json::to_vec(&ordem).unwrap(),
            None,
            "127.0.0.1",
        )
        .await;
    assert_eq!(r.status, 401);

    // Outra conta, mesmo assinando com a chave dela: o servidor não é dela.
    let d = ambiente.desafio().await;
    let dela = ordem_de_mods(&bia, ID, &d, &[("seele/estilo", "5.0.1", &estilo)], "");
    let r = ambiente
        .com_sessao("POST", &rota, Some(dela.clone()), &sessao_da_bia)
        .await;
    assert_eq!((r.status, r.erro()), (404, "nao_encontrado"));
    // A Ana mandando a ordem que a Bia assinou: a chave não é a da sessão.
    let r = ambiente
        .com_sessao("POST", &rota, Some(dela), &sessao_da_ana)
        .await;
    assert_eq!((r.status, r.erro()), (403, "nao_e_o_dono"));

    // Mexida depois de assinada (outra versão): a assinatura não confere.
    let d = ambiente.desafio().await;
    let mut mexida = ordem_de_mods(&ana, ID, &d, &[("seele/estilo", "5.0.1", &estilo)], "");
    mexida["ligados"][0]["versao"] = json!("9.9.9");
    let r = ambiente
        .com_sessao("POST", &rota, Some(mexida), &sessao_da_ana)
        .await;
    assert_eq!((r.status, r.erro()), (403, "assinatura_invalida"));

    // Fora da forma: 400, sem gastar nada.
    let d = ambiente.desafio().await;
    let treze: Vec<(String, &str, &str)> = (0..13)
        .map(|n| (format!("a/{n}"), "1.0.0", estilo.as_str()))
        .collect();
    let treze: Vec<(&str, &str, &str)> =
        treze.iter().map(|(a, b, c)| (a.as_str(), *b, *c)).collect();
    let mut tortas = vec![
        ordem_de_mods(&ana, ID, &d, &treze, ""),
        ordem_de_mods(&ana, ID, &d, &[("seele/estilo", "5.0.1", "nao-e-hash")], ""),
        ordem_de_mods(
            &ana,
            ID,
            &d,
            &[("a/b", "1", &estilo), ("a/b", "2", &estilo)],
            "",
        ),
        ordem_de_mods(&ana, ID, &d, &[], "base-torta"),
    ];
    let mut sobra = ordem_de_mods(&ana, ID, &d, &[], "");
    sobra["sobra"] = json!(1);
    tortas.push(sobra);
    for torta in tortas {
        let r = ambiente
            .com_sessao("POST", &rota, Some(torta.clone()), &sessao_da_ana)
            .await;
        assert_eq!(r.status, 400, "{torta}");
    }

    // A do dono: 200, guardada, e o mesmo desafio não passa de novo.
    let d = ambiente.desafio().await;
    let boa = ordem_de_mods(&ana, ID, &d, &[("seele/estilo", "5.0.1", &estilo)], "");
    let r = ambiente
        .com_sessao("POST", &rota, Some(boa.clone()), &sessao_da_ana)
        .await;
    assert_eq!(r.status, 200, "{r:?}");
    let r = ambiente
        .com_sessao("POST", &rota, Some(boa.clone()), &sessao_da_ana)
        .await;
    assert_eq!((r.status, r.erro()), (403, "desafio_invalido"));
    let meus = ambiente
        .com_sessao("GET", "/v1/servidores-na-vps", None, &sessao_da_ana)
        .await;
    assert_eq!(meus.corpo["servidores"][0]["mods_pendente"], boa);
    assert_eq!(meus.corpo["servidores"][0].get("mods_atuais"), None);
    let lista = pedir_como_frota(&ambiente, "GET", "/interno/v1/servidores-na-vps", None).await;
    assert_eq!(lista.corpo["servidores"][0]["mods_pendente"], boa);

    // Tirar tudo também é uma ordem (o conjunto vazio), com a base.
    let d = ambiente.desafio().await;
    let vazia = ordem_de_mods(&ana, ID, &d, &[], &"cd".repeat(32));
    let r = ambiente
        .com_sessao("POST", &rota, Some(vazia.clone()), &sessao_da_ana)
        .await;
    assert_eq!(r.status, 200, "{r:?}");
    let lista = pedir_como_frota(&ambiente, "GET", "/interno/v1/servidores-na-vps", None).await;
    assert_eq!(lista.corpo["servidores"][0]["mods_pendente"], vazia);
}

#[tokio::test]
async fn os_mods_atuais_da_frota_recusam_o_torto_e_tiram_a_pendente_tratada() {
    let ambiente = com_frota().await;
    let ana = Pessoa::nova(7, "ana@exemplo.com");
    conta_confirmada(&ambiente, &ana).await;
    servidor_da(&ambiente, &ana, ID).await;
    let atuais = format!("/interno/v1/servidores-na-vps/{ID}/mods-atuais");
    let estilo = "ab".repeat(32);
    let base = json!({
        "identidade": "11".repeat(32),
        "ligados": [{"id": "seele/estilo", "versao": "5.0.1", "hash": estilo}],
        "ultima_ordem": null,
    });

    // Servidor que não existe, id torto, corpo fora do contrato, sem a frota.
    let r = pedir_como_frota(
        &ambiente,
        "PUT",
        "/interno/v1/servidores-na-vps/fedcba9876543210fedcba9876543210/mods-atuais",
        Some(base.clone()),
    )
    .await;
    assert_eq!(r.status, 404);
    let r = pedir_como_frota(
        &ambiente,
        "PUT",
        "/interno/v1/servidores-na-vps/XYZ/mods-atuais",
        Some(base.clone()),
    )
    .await;
    assert_eq!(r.status, 404);
    for (campo, valor) in [
        ("identidade", json!("x")),
        (
            "ligados",
            json!([{"id": "a/b", "versao": "1", "hash": "zz"}]),
        ),
        (
            "ligados",
            json!([{"id": "a/b", "versao": "1", "hash": estilo, "sobra": 1}]),
        ),
        (
            "ultima_ordem",
            json!({ "assinatura_sha256": "ab".repeat(32), "resultado": "talvez", "quando": 1 }),
        ),
        (
            "ultima_ordem",
            json!({ "assinatura_sha256": "ab".repeat(32), "resultado": "recusada", "motivo": "<b>", "quando": 1 }),
        ),
        (
            "ultima_ordem",
            json!({ "assinatura_sha256": "ab".repeat(32), "resultado": "recusada", "mod_id": "a\nb", "quando": 1 }),
        ),
        ("sobra", json!(1)),
    ] {
        let mut corpo = base.clone();
        corpo[campo] = valor;
        let r = pedir_como_frota(&ambiente, "PUT", &atuais, Some(corpo.clone())).await;
        assert_eq!(r.status, 400, "{corpo}");
    }
    let r = ambiente
        .pedir_cru(
            "PUT",
            &atuais,
            &serde_json::to_vec(&base).unwrap(),
            None,
            "127.0.0.1",
        )
        .await;
    assert_eq!(r.status, 401);

    // A pendente sai quando o servidor diz que a tratou, e só ela.
    let sessao = entrar(&ambiente, &ana, "PC").await;
    let d = ambiente.desafio().await;
    let ordem = ordem_de_mods(&ana, ID, &d, &[("seele/revogado", "1.0.0", &estilo)], "");
    let r = ambiente
        .com_sessao(
            "POST",
            &format!("/v1/servidores-na-vps/{ID}/mods"),
            Some(ordem.clone()),
            &sessao,
        )
        .await;
    assert_eq!(r.status, 200, "{r:?}");
    let mut outra = base.clone();
    outra["ultima_ordem"] =
        json!({ "assinatura_sha256": sha(b"outra"), "resultado": "aplicada", "quando": AGORA });
    assert_eq!(
        pedir_como_frota(&ambiente, "PUT", &atuais, Some(outra))
            .await
            .status,
        204
    );
    let lista = pedir_como_frota(&ambiente, "GET", "/interno/v1/servidores-na-vps", None).await;
    assert_eq!(lista.corpo["servidores"][0]["mods_pendente"], ordem);
    let mut tratada = base.clone();
    tratada["ultima_ordem"] = json!({
        "assinatura_sha256": sha(ordem["assinatura"].as_str().unwrap().as_bytes()),
        "resultado": "recusada", "motivo": "revogada", "mod_id": "seele/revogado", "quando": AGORA,
    });
    assert_eq!(
        pedir_como_frota(&ambiente, "PUT", &atuais, Some(tratada))
            .await
            .status,
        204
    );
    let lista = pedir_como_frota(&ambiente, "GET", "/interno/v1/servidores-na-vps", None).await;
    assert_eq!(lista.corpo["servidores"][0].get("mods_pendente"), None);
    let meus = ambiente
        .com_sessao("GET", "/v1/servidores-na-vps", None, &sessao)
        .await;
    let m = &meus.corpo["servidores"][0]["mods_atuais"];
    assert_eq!(m["identidade"], "11".repeat(32));
    assert_eq!(m["ligados"][0]["id"], "seele/estilo");
    assert_eq!(m["ultima_ordem"]["motivo"], "revogada");
    assert_eq!(m["ultima_ordem"]["mod_id"], "seele/revogado");
    assert_eq!(m["visto_em"], json!(AGORA));
    assert_eq!(meus.corpo["servidores"][0].get("mods_pendente"), None);

    // Apagado: os MODs reais e a pendente saem com ele.
    let r = pedir_como_frota(
        &ambiente,
        "PUT",
        &format!("/interno/v1/servidores-na-vps/{ID}"),
        Some(corpo_do_servidor(&ana, "apagado")),
    )
    .await;
    assert_eq!(r.status, 204);
    let lista = pedir_como_frota(&ambiente, "GET", "/interno/v1/servidores-na-vps", None).await;
    assert_eq!(lista.corpo["servidores"][0].get("mods_pendente"), None);
    assert_eq!(
        pedir_como_frota(&ambiente, "PUT", &atuais, Some(base))
            .await
            .status,
        404
    );
}

/// A espera longa do titular (`GET /v1/eventos`, 2.0.7) acorda quando a frota
/// relata a aparência real de um servidor dele, e um relato igual (só a hora
/// do relato muda) não mexe na marca.
#[tokio::test]
async fn o_relato_da_aparencia_acorda_a_espera_do_titular() {
    use std::time::{Duration, Instant};
    let ambiente = com_frota().await;
    let ana = Pessoa::nova(7, "ana@exemplo.com");
    conta_confirmada(&ambiente, &ana).await;
    let sessao = entrar(&ambiente, &ana, "PC").await;
    servidor_da(&ambiente, &ana, ID).await;
    for (sha, bytes) in [(sha(PNG), PNG), (sha(GIF), GIF)] {
        let caminho = format!("/interno/v1/imagens-de-servidor/{sha}");
        let carimbo = ambiente.relogio.agora().to_string();
        let assinatura = assinar(&frota(), "PUT", &caminho, &carimbo, bytes);
        let r = ambiente
            .pedir_com(
                "PUT",
                &caminho,
                bytes,
                None,
                "127.0.0.1",
                &[
                    ("Seele-Frota-Carimbo", &carimbo),
                    ("Seele-Frota-Assinatura", &assinatura),
                ],
            )
            .await;
        assert_eq!(r.status, 204, "{r:?}");
    }
    let marcas = ambiente
        .com_sessao("GET", "/v1/eventos", None, &sessao)
        .await
        .corpo;
    let caminho = format!(
        "/v1/eventos?listas={}&aparencia={}&conta={}&efeitos={}",
        marcas["listas"],
        marcas["aparencia"].as_str().unwrap(),
        marcas["conta"].as_str().unwrap(),
        marcas["efeitos"],
    );
    let atual = format!("/interno/v1/servidores-na-vps/{ID}/aparencia-atual");
    let resumo = json!({
        "nome": "Casa da Ana",
        "icone": descrever("image/png", PNG),
        "icone_animado": null,
        "banner": descrever("image/gif", GIF),
        "ultima_ordem": null,
    });
    let espera = async {
        let inicio = Instant::now();
        let r = ambiente.com_sessao("GET", &caminho, None, &sessao).await;
        (r, inicio.elapsed())
    };
    let relato = async {
        tokio::time::sleep(Duration::from_millis(400)).await;
        let r = pedir_como_frota(&ambiente, "PUT", &atual, Some(resumo.clone())).await;
        assert_eq!(r.status, 204, "{r:?}");
    };
    let ((r, levou), ()) = tokio::join!(espera, relato);
    assert_eq!(r.status, 200, "{r:?}");
    assert_ne!(r.corpo["aparencia"], marcas["aparencia"]);
    assert_eq!(r.corpo["listas"], marcas["listas"]);
    assert!(levou < Duration::from_secs(3), "{levou:?}");

    // O mesmo relato, uma hora depois: a marca fica.
    let depois = r.corpo;
    ambiente.relogio.avancar(3600);
    let r = pedir_como_frota(&ambiente, "PUT", &atual, Some(resumo)).await;
    assert_eq!(r.status, 204, "{r:?}");
    let agora = ambiente
        .com_sessao("GET", "/v1/eventos", None, &sessao)
        .await
        .corpo;
    assert_eq!(agora["aparencia"], depois["aparencia"]);
}
