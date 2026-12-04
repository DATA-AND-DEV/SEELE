//! A turma beta (2.0.3) pelo HTTP de verdade: o aceite do convite, a turma da
//! pessoa, o selo «Beta tester» e a Administração do painel, com a sessão
//! elevada. O contrato está no `CONTRATO-API.md` da frente beta-nucleo e no
//! topo de `src/beta.rs`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod comum;

use comum::*;
use serde_json::{json, Value};

use seele_contas::{administracao, beta, ChaveDoServico, Planos, Plataforma};
use seele_proto::selo_do_perfil::{SeloDoPerfil, TipoDoSelo};

const SEMENTE_DO_SERVICO: [u8; 32] = [21; 32];

fn plataforma(admin_no_painel: bool) -> Plataforma {
    Plataforma {
        planos: Planos::do_texto(include_str!("../planos.exemplo.toml")).unwrap(),
        chave_do_servico: Some(ChaveDoServico::da_semente(SEMENTE_DO_SERVICO)),
        chave_da_frota: None,
        admin_no_painel,
    }
}

fn banco(ambiente: &Ambiente) -> std::path::PathBuf {
    ambiente.servico.config().banco.clone()
}

/// Sobe com a Ana (que vai administrar) e a Bia (convidada), com sessão.
async fn com_as_duas(admin_no_painel: bool) -> (Ambiente, Pessoa, String, Pessoa, String) {
    let ambiente = subir_com_plataforma(false, plataforma(admin_no_painel)).await;
    let ana = Pessoa::nova(7, "ana@exemplo.com");
    conta_confirmada(&ambiente, &ana).await;
    let sessao_ana = entrar(&ambiente, &ana, "PC").await;
    let bia = Pessoa::nova(9, "bia@exemplo.com");
    conta_confirmada(&ambiente, &bia).await;
    let sessao_bia = entrar(&ambiente, &bia, "PC").await;
    (ambiente, ana, sessao_ana, bia, sessao_bia)
}

/// Um convite criado pela linha de comando: o código sai da frase.
fn convite_pela_linha(ambiente: &Ambiente, usos: u32) -> String {
    let dito = administracao::criar_convite(
        &banco(ambiente),
        Some(usos),
        None,
        None,
        ambiente.relogio.agora(),
    )
    .unwrap();
    let codigo = dito
        .split_whitespace()
        .find(|palavra| palavra.starts_with("BETA-"))
        .unwrap()
        .to_owned();
    assert!(dito.contains(&format!("https://get.seele.sh/beta/#{codigo}")));
    codigo
}

async fn aceitar(ambiente: &Ambiente, sessao: &str, codigo: &str) -> Resposta {
    ambiente
        .com_sessao(
            "POST",
            "/v1/beta/aceitar",
            Some(json!({ "codigo": codigo })),
            sessao,
        )
        .await
}

#[tokio::test]
async fn a_bia_aceita_o_convite_e_ganha_o_selo_beta_sem_isencao() {
    let (ambiente, _ana, _sa, bia, sessao) = com_as_duas(false).await;
    let fora = ambiente.com_sessao("GET", "/v1/beta", None, &sessao).await;
    assert_eq!(fora.corpo["turma"], json!(false), "{fora:?}");

    let codigo = convite_pela_linha(&ambiente, 1);
    // O link inteiro, em minúsculas, também serve.
    let colado = format!("https://get.seele.sh/beta/#{}", codigo.to_lowercase());
    let r = aceitar(&ambiente, &sessao, &colado).await;
    assert_eq!(r.status, 200, "{r:?}");
    assert_eq!(r.corpo["numero"], json!(1));
    assert_eq!(r.corpo["desde"], json!(AGORA));

    let dentro = ambiente.com_sessao("GET", "/v1/beta", None, &sessao).await;
    assert_eq!(
        dentro.corpo,
        json!({"turma": true, "numero": 1, "desde": AGORA, "origem": "convite",
               "agradecimentos": null})
    );
    // De novo: já é da turma, e o convite (já gasto) nem é olhado.
    let de_novo = aceitar(&ambiente, &sessao, &codigo).await;
    assert_eq!((de_novo.status, de_novo.erro()), (409, "ja_e_beta"));

    // O selo é «Beta tester», e o plano diz turma sem isenção.
    let selo = ambiente.com_sessao("POST", "/v1/selo", None, &sessao).await;
    assert_eq!(selo.corpo["tipo"], json!("beta"), "{selo:?}");
    let lido = SeloDoPerfil::conferir_de(
        selo.corpo["selo"].as_str().unwrap(),
        &ChaveDoServico::da_semente(SEMENTE_DO_SERVICO).publica(),
        &bia.chave.verifying_key().to_bytes(),
        AGORA,
    )
    .unwrap();
    assert_eq!(lido.tipo, TipoDoSelo::Beta);
    let plano = ambiente.com_sessao("GET", "/v1/plano", None, &sessao).await;
    assert_eq!(plano.corpo["beta_tester"], json!(true));
    assert_eq!(plano.corpo["isento_uso_justo"], json!(false));
    assert_eq!(plano.corpo["administrador"], json!(false));

    // Os agradecimentos: desligados por padrão, ligados com um apelido.
    let r = ambiente
        .com_sessao(
            "PUT",
            "/v1/beta/agradecimentos",
            Some(json!({ "apelido": "  Bia  " })),
            &sessao,
        )
        .await;
    assert_eq!(r.corpo, json!({ "agradecimentos": "Bia" }), "{r:?}");
    let torto = ambiente
        .com_sessao(
            "PUT",
            "/v1/beta/agradecimentos",
            Some(json!({ "apelido": "a\u{202E}b" })),
            &sessao,
        )
        .await;
    assert_eq!(torto.status, 400, "{torto:?}");
    let exportado = ambiente
        .com_sessao("GET", "/v1/exportar", None, &sessao)
        .await;
    assert_eq!(
        exportado.corpo["plataforma"]["beta"]["agradecimentos"],
        json!("Bia"),
        "{exportado:?}"
    );

    // Sair: fora da turma, sem selo, e o número não volta.
    let r = ambiente
        .com_sessao("DELETE", "/v1/beta", None, &sessao)
        .await;
    assert_eq!(r.status, 200, "{r:?}");
    let selo = ambiente.com_sessao("POST", "/v1/selo", None, &sessao).await;
    assert_eq!(selo.status, 403, "{selo:?}");
    let r = ambiente
        .com_sessao(
            "PUT",
            "/v1/beta/agradecimentos",
            Some(json!({ "apelido": null })),
            &sessao,
        )
        .await;
    assert_eq!((r.status, r.erro()), (404, "nao_e_beta"));
    let outro = convite_pela_linha(&ambiente, 1);
    let r = aceitar(&ambiente, &sessao, &outro).await;
    assert_eq!(r.corpo["numero"], json!(2), "{r:?}");
}

#[tokio::test]
async fn todo_codigo_ruim_da_a_mesma_resposta_e_cinco_por_hora_bastam() {
    let (ambiente, _ana, _sa, _bia, sessao) = com_as_duas(false).await;
    let usado = convite_pela_linha(&ambiente, 1);
    let ana_sessao = _sa;
    assert_eq!(aceitar(&ambiente, &ana_sessao, &usado).await.status, 200);
    let cancelado = convite_pela_linha(&ambiente, 1);
    administracao::cancelar_convite(&banco(&ambiente), 2, AGORA).unwrap();
    let inexistente = "BETA-00000-00000-00000-00000";
    for codigo in [usado.as_str(), cancelado.as_str(), inexistente, "nada", ""] {
        let r = aceitar(&ambiente, &sessao, codigo).await;
        assert_eq!((r.status, r.erro()), (400, "convite_invalido"), "{codigo}");
    }
    // O sexto erro na hora, mesmo com um código bom, é 429.
    let bom = convite_pela_linha(&ambiente, 1);
    let r = aceitar(&ambiente, &sessao, &bom).await;
    assert_eq!((r.status, r.erro()), (429, "limite"));
    // Depois da hora, o bom entra.
    ambiente.relogio.avancar(beta::JANELA_DO_ACEITE);
    let r = aceitar(&ambiente, &sessao, &bom).await;
    assert_eq!(r.status, 200, "{r:?}");
}

#[tokio::test]
async fn a_turma_cheia_nao_gasta_o_convite() {
    let (ambiente, _ana, sessao_ana, _bia, sessao_bia) = com_as_duas(false).await;
    administracao::teto_da_turma(&banco(&ambiente), Some(1), AGORA).unwrap();
    let codigo = convite_pela_linha(&ambiente, 2);
    assert_eq!(aceitar(&ambiente, &sessao_ana, &codigo).await.status, 200);
    let cheia = aceitar(&ambiente, &sessao_bia, &codigo).await;
    assert_eq!((cheia.status, cheia.erro()), (409, "turma_cheia"));
    administracao::teto_da_turma(&banco(&ambiente), Some(2), AGORA).unwrap();
    assert_eq!(aceitar(&ambiente, &sessao_bia, &codigo).await.status, 200);
    let lista = administracao::listar_convites(&banco(&ambiente), AGORA).unwrap();
    assert!(lista.contains("usado  2/2 uso(s)  2 entraram"), "{lista}");
    assert!(lista.contains("turma: 2 de 2"), "{lista}");
}

/// O pedido de elevação: a chave de autenticação e a assinatura de
/// `elevar-sessao` sobre `[chave_publica]`.
async fn elevar(ambiente: &Ambiente, pessoa: &Pessoa, sessao: &str, auth: [u8; 32]) -> Resposta {
    let desafio = ambiente.desafio().await;
    let assinatura = pessoa.assinar("elevar-sessao", &desafio, &[&pessoa.chave_publica()]);
    ambiente
        .com_sessao(
            "POST",
            "/v1/admin/elevar",
            Some(json!({ "auth": b64(&auth), "desafio": desafio, "assinatura": assinatura })),
            sessao,
        )
        .await
}

#[tokio::test]
async fn a_administracao_pede_admin_painel_ligado_e_sessao_elevada() {
    // Painel desligado: a seção não existe, nem para quem administra.
    let (desligado, _ana, sessao, _bia, _sb) = com_as_duas(false).await;
    administracao::conceder_admin(&banco(&desligado), "ana@exemplo.com", AGORA).unwrap();
    let r = desligado
        .com_sessao("GET", "/v1/admin/beta", None, &sessao)
        .await;
    assert_eq!((r.status, r.erro()), (404, "nao_encontrado"));
    let plano = desligado
        .com_sessao("GET", "/v1/plano", None, &sessao)
        .await;
    assert_eq!(plano.corpo["administrador"], json!(false));

    let (ambiente, ana, sessao_ana, bia, sessao_bia) = com_as_duas(true).await;
    // Quem não administra: 403.
    let r = ambiente
        .com_sessao("GET", "/v1/admin/beta", None, &sessao_ana)
        .await;
    assert_eq!((r.status, r.erro()), (403, "nao_admin"));
    administracao::conceder_admin(&banco(&ambiente), "ana@exemplo.com", AGORA).unwrap();
    let plano = ambiente
        .com_sessao("GET", "/v1/plano", None, &sessao_ana)
        .await;
    assert_eq!(plano.corpo["administrador"], json!(true));
    let r = ambiente
        .com_sessao("GET", "/v1/admin/beta", None, &sessao_bia)
        .await;
    assert_eq!((r.status, r.erro()), (403, "nao_admin"));
    // A Bia não eleva nada, nem com a senha dela.
    let r = elevar(&ambiente, &bia, &sessao_bia, bia.auth).await;
    assert_eq!((r.status, r.erro()), (403, "nao_admin"));

    // Ler não pede elevação; mudar pede.
    let r = ambiente
        .com_sessao("GET", "/v1/admin/beta", None, &sessao_ana)
        .await;
    assert_eq!(r.status, 200, "{r:?}");
    assert_eq!(r.corpo["teto"], json!(30));
    assert_eq!(r.corpo["elevada_ate"], Value::Null);
    let criar = || {
        ambiente.com_sessao(
            "POST",
            "/v1/admin/beta/convites",
            Some(json!({ "usos": 1, "dias": 7, "nota": "amigo" })),
            &sessao_ana,
        )
    };
    let r = criar().await;
    assert_eq!((r.status, r.erro()), (403, "sessao_nao_elevada"));

    // Senha errada: 401, e conta nas falhas.
    let r = elevar(&ambiente, &ana, &sessao_ana, [0; 32]).await;
    assert_eq!((r.status, r.erro()), (401, "credenciais"));
    // Assinatura de outra ação: 403.
    let desafio = ambiente.desafio().await;
    let errada = ana.assinar("apagar-conta", &desafio, &[&ana.chave_publica()]);
    let r = ambiente
        .com_sessao(
            "POST",
            "/v1/admin/elevar",
            Some(json!({ "auth": b64(&ana.auth), "desafio": desafio, "assinatura": errada })),
            &sessao_ana,
        )
        .await;
    assert_eq!((r.status, r.erro()), (403, "assinatura_invalida"));
    // Certo: eleva por dez minutos.
    let r = elevar(&ambiente, &ana, &sessao_ana, ana.auth).await;
    assert_eq!(r.status, 200, "{r:?}");
    assert_eq!(
        r.corpo["elevada_ate"],
        json!(AGORA + beta::PRAZO_DA_ELEVACAO)
    );

    // Cria: o código só aqui.
    let r = criar().await;
    assert_eq!(r.status, 200, "{r:?}");
    let codigo = r.corpo["codigo"].as_str().unwrap().to_owned();
    assert_eq!(
        r.corpo["link"],
        json!(format!("https://get.seele.sh/beta/#{codigo}"))
    );
    let numero_do_convite = r.corpo["numero"].as_i64().unwrap();
    assert_eq!(aceitar(&ambiente, &sessao_bia, &codigo).await.status, 200);

    // O teto, e os limites.
    let r = ambiente
        .com_sessao(
            "PUT",
            "/v1/admin/beta/teto",
            Some(json!({ "teto": 12 })),
            &sessao_ana,
        )
        .await;
    assert_eq!(r.corpo, json!({ "teto": 12 }), "{r:?}");
    let r = ambiente
        .com_sessao(
            "PUT",
            "/v1/admin/beta/teto",
            Some(json!({ "teto": 0 })),
            &sessao_ana,
        )
        .await;
    assert_eq!(r.status, 400, "{r:?}");
    let r = ambiente
        .com_sessao(
            "POST",
            "/v1/admin/beta/convites",
            Some(json!({ "usos": 26 })),
            &sessao_ana,
        )
        .await;
    assert_eq!(r.status, 400, "{r:?}");

    // O resumo: o convite usado, a Bia na turma sem e-mail, o registro.
    let r = ambiente
        .com_sessao("GET", "/v1/admin/beta", None, &sessao_ana)
        .await;
    assert_eq!(r.corpo["teto"], json!(12));
    assert_eq!(r.corpo["na_turma"], json!(1));
    let convite = &r.corpo["convites"][0];
    assert_eq!(convite["estado"], json!("usado"));
    assert_eq!(convite["nota"], json!("amigo"));
    assert_eq!(convite["entraram"], json!(1));
    let da_turma = &r.corpo["turma"][0];
    assert_eq!(da_turma["origem"], json!("convite"));
    assert_eq!(da_turma["convite"], json!(numero_do_convite));
    assert_eq!(da_turma["isento_uso_justo"], json!(false));
    assert!(!r.corpo.to_string().contains("bia@"), "{r:?}");
    assert!(!r.corpo.to_string().contains("ana@"), "{r:?}");
    let acoes: Vec<&str> = r.corpo["registro"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["acao"].as_str().unwrap())
        .collect();
    assert_eq!(acoes, ["teto", "convite_criado", "elevou"]);
    assert_eq!(r.corpo["registro"][0]["quem"], json!("a•••@e•••.com"));

    // Tirar a Bia da turma; o dono, isento, só pela linha de comando.
    let numero_da_bia = da_turma["numero"].as_i64().unwrap();
    let r = ambiente
        .com_sessao(
            "DELETE",
            &format!("/v1/admin/beta/turma/{numero_da_bia}"),
            None,
            &sessao_ana,
        )
        .await;
    assert_eq!(r.status, 200, "{r:?}");
    let selo = ambiente
        .com_sessao("POST", "/v1/selo", None, &sessao_bia)
        .await;
    assert_eq!(selo.status, 403, "{selo:?}");
    administracao::conceder_beta(&banco(&ambiente), "ana@exemplo.com", AGORA).unwrap();
    let numero_da_ana = ambiente
        .com_sessao("GET", "/v1/beta", None, &sessao_ana)
        .await
        .corpo["numero"]
        .as_i64()
        .unwrap();
    let r = ambiente
        .com_sessao(
            "DELETE",
            &format!("/v1/admin/beta/turma/{numero_da_ana}"),
            None,
            &sessao_ana,
        )
        .await;
    assert_eq!((r.status, r.erro()), (409, "isento_so_pela_linha"));
    let r = ambiente
        .com_sessao("DELETE", "/v1/beta", None, &sessao_ana)
        .await;
    assert_eq!((r.status, r.erro()), (409, "isento_so_pela_linha"));

    // Cancelar um que não existe: 404.
    let r = ambiente
        .com_sessao("DELETE", "/v1/admin/beta/convites/999", None, &sessao_ana)
        .await;
    assert_eq!((r.status, r.erro()), (404, "nao_encontrado"));

    // Dez minutos depois, a elevação venceu.
    ambiente.relogio.avancar(beta::PRAZO_DA_ELEVACAO);
    let r = criar().await;
    assert_eq!((r.status, r.erro()), (403, "sessao_nao_elevada"));
    // Revogar o admin derruba a seção.
    administracao::revogar_admin(&banco(&ambiente), "ana@exemplo.com").unwrap();
    let r = ambiente
        .com_sessao("GET", "/v1/admin/beta", None, &sessao_ana)
        .await;
    assert_eq!((r.status, r.erro()), (403, "nao_admin"));
}

#[tokio::test]
async fn revogar_pelo_convite_tira_todos_que_entraram_por_ele() {
    let (ambiente, _ana, sessao_ana, _bia, sessao_bia) = com_as_duas(false).await;
    let codigo = convite_pela_linha(&ambiente, 5);
    assert_eq!(aceitar(&ambiente, &sessao_ana, &codigo).await.status, 200);
    assert_eq!(aceitar(&ambiente, &sessao_bia, &codigo).await.status, 200);
    let dito = administracao::revogar_beta_do_convite(&banco(&ambiente), 1, AGORA).unwrap();
    assert!(dito.contains("2 pessoa(s)"), "{dito}");
    for sessao in [&sessao_ana, &sessao_bia] {
        let r = ambiente.com_sessao("GET", "/v1/beta", None, sessao).await;
        assert_eq!(r.corpo["turma"], json!(false));
    }
}
