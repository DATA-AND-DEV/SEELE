//! A plataforma (desenho de hospedagem, nomes e Premium, pedaço B): a chave
//! geral, o plano, a concessão do administrador, a credencial, os nomes, a
//! carência e a família, pelo HTTP de verdade.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod comum;

use comum::*;
use serde_json::json;

use seele_contas::{administracao, ChaveDoServico, Planos, Plataforma};
use seele_proto::codigo::Codigo;
use seele_proto::codigo_do_servidor::CodigoDoServidor;
use seele_proto::credencial_premium::{CredencialPremium, Direitos};
use seele_proto::nome_do_servidor::{conferir_apontamento, NomeDoServidor};
use seele_proto::selo_do_perfil::{SeloDoPerfil, TipoDoSelo, VALIDADE as VALIDADE_DO_SELO};

const SEMENTE_DO_SERVICO: [u8; 32] = [21; 32];
const CODIGO_A: &str = "040G2-08104-0G208-1040A";
const CODIGO_B: &str = "ZZZZZ-ZZZZZ-ZZZZZ-ZZZZK";
const DIA: u64 = 24 * 3600;

fn planos() -> Planos {
    Planos::do_texto(include_str!("../planos.exemplo.toml")).unwrap()
}

fn plataforma() -> Plataforma {
    Plataforma {
        planos: planos(),
        chave_do_servico: Some(ChaveDoServico::da_semente(SEMENTE_DO_SERVICO)),
        chave_da_frota: None,
        admin_no_painel: false,
    }
}

fn publica_do_servico() -> [u8; 32] {
    ChaveDoServico::da_semente(SEMENTE_DO_SERVICO).publica()
}

/// Sobe, cria e confirma a conta da Ana e devolve a sessão dela.
async fn com_ana(ligado: bool) -> (Ambiente, Pessoa, String) {
    let ambiente = subir_com_plataforma(ligado, plataforma()).await;
    let ana = Pessoa::nova(7, "ana@exemplo.com");
    conta_confirmada(&ambiente, &ana).await;
    let sessao = entrar(&ambiente, &ana, "PC").await;
    (ambiente, ana, sessao)
}

fn banco(ambiente: &Ambiente) -> std::path::PathBuf {
    ambiente.servico.config().banco.clone()
}

fn conceder_plano(ambiente: &Ambiente, email: &str, plano: &str, dias: Option<u32>) {
    administracao::conceder_plano(
        &banco(ambiente),
        &planos(),
        email,
        plano,
        dias,
        ambiente.relogio.agora(),
    )
    .unwrap();
}

async fn get(ambiente: &Ambiente, caminho: &str, sessao: Option<&str>) -> Resposta {
    ambiente
        .pedir(Pedido {
            metodo: "GET",
            caminho,
            corpo: None,
            sessao,
            ip: "198.51.100.1",
        })
        .await
}

#[tokio::test]
async fn desligado_le_a_estrutura_e_recusa_o_que_contrata() {
    let (ambiente, _ana, sessao) = com_ana(false).await;

    let plano = get(&ambiente, "/v1/plano", Some(&sessao)).await;
    assert_eq!(plano.status, 200, "{plano:?}");
    assert_eq!(plano.corpo["premium_ligado"], json!(false));
    assert_eq!(plano.corpo["atual"]["plano"], json!("gratis"));
    assert_eq!(plano.corpo["atual"]["estado"], json!(null));
    assert_eq!(
        plano.corpo["direitos"],
        json!({ "servidores_na_vps": 0, "nomes": 0, "chamadas_pela_vps": false })
    );
    assert_eq!(plano.corpo["planos"][0]["id"], json!("premium"));
    // O preço aparece; contratar continua recusado com a chave desligada.
    assert_eq!(plano.corpo["planos"][0]["preco_centavos"], json!(3000));
    assert_eq!(plano.corpo["planos"][0]["moeda"], json!("BRL"));
    assert_eq!(
        plano.corpo["planos"][1]["anexos_por_servidor_bytes"],
        json!(10_u64 << 30)
    );
    assert_eq!(plano.corpo["planos"][1]["pessoas_na_familia"], json!(6));
    assert_eq!(plano.corpo["carencia_dias"], json!(30));
    assert_eq!(plano.corpo["nome_avulso_preco_centavos"], json!(null));

    for (metodo, caminho, corpo) in [
        ("POST", "/v1/assinatura", json!({ "plano": "premium" })),
        (
            "POST",
            "/v1/nomes",
            json!({ "nome": "serginho", "codigo": CODIGO_A }),
        ),
        (
            "POST",
            "/v1/familia/convites",
            json!({ "para": "bia@exemplo.com" }),
        ),
        ("POST", "/v1/familia/aceitar", json!({})),
    ] {
        let resposta = ambiente
            .com_sessao(metodo, caminho, Some(corpo), &sessao)
            .await;
        assert_eq!(resposta.status, 403, "{caminho}: {resposta:?}");
        assert_eq!(resposta.erro(), "premium_em_breve", "{caminho}");
    }
    // Sem sessão, primeiro o 401.
    let sem = ambiente
        .post("/v1/assinatura", json!({ "plano": "premium" }))
        .await;
    assert_eq!(sem.status, 401);
    // O webhook sem provedor não existe.
    let aviso = ambiente.post("/v1/aviso-de-cobranca", json!({})).await;
    assert_eq!(aviso.status, 404);
}

#[tokio::test]
async fn ligado_sem_meio_de_pagamento_responde_cobranca_indisponivel() {
    let (ambiente, _ana, sessao) = com_ana(true).await;
    let plano = get(&ambiente, "/v1/plano", Some(&sessao)).await;
    assert_eq!(plano.corpo["premium_ligado"], json!(true));

    let assinar = ambiente
        .com_sessao(
            "POST",
            "/v1/assinatura",
            Some(json!({ "plano": "premium" })),
            &sessao,
        )
        .await;
    assert_eq!(assinar.status, 503, "{assinar:?}");
    assert_eq!(assinar.erro(), "cobranca_indisponivel");
    let desconhecido = ambiente
        .com_sessao(
            "POST",
            "/v1/assinatura",
            Some(json!({ "plano": "ouro" })),
            &sessao,
        )
        .await;
    assert_eq!(desconhecido.erro(), "plano_desconhecido");
    // Sem cota incluída, o nome vira compra avulsa, que não há.
    let nome = ambiente
        .com_sessao(
            "POST",
            "/v1/nomes",
            Some(json!({ "nome": "serginho", "codigo": CODIGO_A })),
            &sessao,
        )
        .await;
    assert_eq!(nome.status, 503, "{nome:?}");
    assert_eq!(nome.erro(), "cobranca_indisponivel");
}

#[tokio::test]
async fn a_concessao_da_a_credencial_e_os_nomes_que_resolvem_assinados() {
    let (ambiente, ana, sessao) = com_ana(true).await;
    // Sem direito, sem credencial.
    let sem = ambiente
        .com_sessao("POST", "/v1/credencial", None, &sessao)
        .await;
    assert_eq!(sem.status, 403);
    assert_eq!(sem.erro(), "sem_direito");

    conceder_plano(&ambiente, "ana@exemplo.com", "premium", Some(30));
    let plano = get(&ambiente, "/v1/plano", Some(&sessao)).await;
    assert_eq!(plano.corpo["atual"]["plano"], json!("premium"));
    assert_eq!(plano.corpo["atual"]["estado"], json!("ativa"));
    assert_eq!(plano.corpo["atual"]["ate"], json!(AGORA + 30 * DIA));
    assert_eq!(
        plano.corpo["direitos"],
        json!({ "servidores_na_vps": 2, "nomes": 2, "chamadas_pela_vps": true })
    );

    // A credencial confere pelo seele-proto, com a pública do serviço.
    let resposta = ambiente
        .com_sessao("POST", "/v1/credencial", None, &sessao)
        .await;
    assert_eq!(resposta.status, 200, "{resposta:?}");
    let transporte = resposta.corpo["credencial"].as_str().unwrap();
    let credencial =
        CredencialPremium::conferir(transporte, &publica_do_servico(), AGORA + 60).unwrap();
    assert_eq!(credencial.conta, ana.chave.verifying_key().to_bytes());
    assert_eq!(
        credencial.direitos,
        Direitos {
            servidores_na_vps: 2,
            chamadas_pela_vps: true,
            nomes: 2
        }
    );

    // Dois nomes incluídos; o terceiro já seria compra avulsa.
    for nome in ["serginho", "os-amigos"] {
        let r = ambiente
            .com_sessao(
                "POST",
                "/v1/nomes",
                Some(json!({ "nome": nome, "codigo": CODIGO_A })),
                &sessao,
            )
            .await;
        assert_eq!(r.status, 201, "{r:?}");
        assert_eq!(r.corpo["origem"], json!("incluido"));
    }
    let terceiro = ambiente
        .com_sessao(
            "POST",
            "/v1/nomes",
            Some(json!({ "nome": "terceiro", "codigo": CODIGO_A })),
            &sessao,
        )
        .await;
    assert_eq!(terceiro.erro(), "cobranca_indisponivel");
    // Um nome tomado.
    let tomado = ambiente
        .com_sessao(
            "POST",
            "/v1/nomes",
            Some(json!({ "nome": "Serginho", "codigo": CODIGO_A })),
            &sessao,
        )
        .await;
    assert_eq!(tomado.status, 409);
    assert_eq!(tomado.erro(), "em_uso");

    let lista = get(&ambiente, "/v1/nomes", Some(&sessao)).await;
    assert_eq!(
        lista.corpo["nomes"][1],
        json!({ "nome": "serginho", "codigo": CODIGO_A, "origem": "incluido",
                "estado": "ativo", "guardado_ate": null })
    );

    // O resolver é público, assinado e com cache curto.
    let resolvido = get(&ambiente, "/v1/resolver/serginho", None).await;
    assert_eq!(resolvido.status, 200, "{resolvido:?}");
    assert!(resolvido
        .cabecalhos
        .contains("cache-control: public, max-age=60"));
    assert_eq!(resolvido.corpo["codigo"], json!(CODIGO_A));
    conferir_apontamento(
        &publica_do_servico(),
        &NomeDoServidor::ler("serginho").unwrap(),
        &CodigoDoServidor::ler(CODIGO_A).unwrap(),
        resolvido.corpo["assinatura"].as_str().unwrap(),
    )
    .unwrap();

    // O caminho de volta: do código ao nome, com a mesma assinatura, e o
    // código em qualquer escrita que a leitura aceite. Dois nomes no mesmo
    // código, criados no mesmo segundo: no empate, a ordem alfabética, e a
    // resposta é sempre «os-amigos».
    let de_volta = get(
        &ambiente,
        &format!(
            "/v1/nome-do-codigo/{}",
            CODIGO_A.replace('-', "").to_lowercase()
        ),
        None,
    )
    .await;
    assert_eq!(de_volta.status, 200, "{de_volta:?}");
    assert!(de_volta
        .cabecalhos
        .contains("cache-control: public, max-age=60"));
    assert_eq!(de_volta.corpo["nome"], json!("os-amigos"));
    assert_eq!(de_volta.corpo["codigo"], json!(CODIGO_A));
    conferir_apontamento(
        &publica_do_servico(),
        &NomeDoServidor::ler("os-amigos").unwrap(),
        &CodigoDoServidor::ler(CODIGO_A).unwrap(),
        de_volta.corpo["assinatura"].as_str().unwrap(),
    )
    .unwrap();
    let sem_nome = get(&ambiente, &format!("/v1/nome-do-codigo/{CODIGO_B}"), None).await;
    assert_eq!(sem_nome.status, 404);
    assert_eq!(sem_nome.erro(), "nome_nao_encontrado");
    let torto = get(&ambiente, "/v1/nome-do-codigo/nao-e-codigo", None).await;
    assert_eq!(torto.status, 404);

    // Apontar para outro servidor.
    let apontado = ambiente
        .com_sessao(
            "PUT",
            "/v1/nomes/serginho",
            Some(json!({ "codigo": CODIGO_B })),
            &sessao,
        )
        .await;
    assert_eq!(apontado.status, 200, "{apontado:?}");
    let resolvido = get(&ambiente, "/v1/resolver/serginho", None).await;
    assert_eq!(resolvido.corpo["codigo"], json!(CODIGO_B));
    conferir_apontamento(
        &publica_do_servico(),
        &NomeDoServidor::ler("serginho").unwrap(),
        &CodigoDoServidor::ler(CODIGO_B).unwrap(),
        resolvido.corpo["assinatura"].as_str().unwrap(),
    )
    .unwrap();

    // Largar: o nome fica livre na hora.
    let largado = ambiente
        .com_sessao("DELETE", "/v1/nomes/serginho", None, &sessao)
        .await;
    assert_eq!(largado.status, 200);
    let largado_de_volta = get(&ambiente, &format!("/v1/nome-do-codigo/{CODIGO_B}"), None).await;
    assert_eq!(largado_de_volta.status, 404);
    let sumiu = get(&ambiente, "/v1/resolver/serginho", None).await;
    assert_eq!(sumiu.status, 404);
    assert_eq!(sumiu.erro(), "nome_nao_encontrado");
    assert!(sumiu
        .cabecalhos
        .contains("cache-control: public, max-age=60"));
    let livre = get(&ambiente, "/v1/nomes/disponivel/serginho", None).await;
    assert_eq!(
        livre.corpo,
        json!({ "nome": "serginho", "disponivel": true })
    );
}

#[tokio::test]
async fn desligado_a_concessao_de_um_nome_resolve_e_o_dono_aponta() {
    let (ambiente, _ana, sessao) = com_ana(false).await;
    administracao::conceder_nome(
        &banco(&ambiente),
        "ana@exemplo.com",
        "serginho",
        CODIGO_A,
        None,
        AGORA,
    )
    .unwrap();
    let resolvido = get(&ambiente, "/v1/resolver/serginho", None).await;
    assert_eq!(resolvido.status, 200, "{resolvido:?}");
    assert_eq!(resolvido.corpo["nome"], json!("serginho"));
    // Apontar não contrata nada: vale com a chave desligada.
    let apontado = ambiente
        .com_sessao(
            "PUT",
            "/v1/nomes/serginho",
            Some(json!({ "codigo": CODIGO_B })),
            &sessao,
        )
        .await;
    assert_eq!(apontado.status, 200, "{apontado:?}");
    // Outra conta não aponta o nome da Ana.
    let bia = Pessoa::nova(9, "bia@exemplo.com");
    conta_confirmada(&ambiente, &bia).await;
    let sessao_bia = entrar(&ambiente, &bia, "PC").await;
    let alheio = ambiente
        .com_sessao(
            "PUT",
            "/v1/nomes/serginho",
            Some(json!({ "codigo": CODIGO_A })),
            &sessao_bia,
        )
        .await;
    assert_eq!(alheio.status, 404);
    // A concessão de um nome de outra conta é recusada.
    assert!(administracao::conceder_nome(
        &banco(&ambiente),
        "bia@exemplo.com",
        "serginho",
        CODIGO_A,
        None,
        AGORA,
    )
    .is_err());
    // A listagem do administrador mostra o nome.
    let lista = administracao::listar(&banco(&ambiente), None).unwrap();
    assert!(
        lista.contains("serginho → ZZZZZ-ZZZZZ-ZZZZZ-ZZZZK  ana@exemplo.com"),
        "{lista}"
    );
    administracao::revogar_nome(&banco(&ambiente), "serginho").unwrap();
    assert_eq!(
        get(&ambiente, "/v1/resolver/serginho", None).await.status,
        404
    );
}

#[tokio::test]
async fn disponivel_diz_o_motivo() {
    let (ambiente, _ana, _sessao) = com_ana(false).await;
    for (nome, motivo) in [
        ("ab", "formato"),
        ("-abc", "formato"),
        ("040G2-08104-0G208-1040A", "formato"),
        ("seele", "reservado"),
        ("localhost", "reservado"),
    ] {
        let r = get(&ambiente, &format!("/v1/nomes/disponivel/{nome}"), None).await;
        assert_eq!(r.status, 200, "{nome}");
        assert_eq!(r.corpo["disponivel"], json!(false), "{nome}");
        assert_eq!(r.corpo["motivo"], json!(motivo), "{nome}");
    }
    administracao::conceder_nome(
        &banco(&ambiente),
        "ana@exemplo.com",
        "serginho",
        CODIGO_A,
        None,
        AGORA,
    )
    .unwrap();
    let r = get(&ambiente, "/v1/nomes/disponivel/serginho", None).await;
    assert_eq!(
        r.corpo,
        json!({ "nome": "serginho", "disponivel": false, "motivo": "em_uso" })
    );
}

#[tokio::test]
async fn as_rotas_publicas_tem_limite_de_taxa() {
    let mut limites = seele_contas::Limites::padrao();
    limites.resolver_por_ip = 2;
    limites.disponivel_por_ip = 2;
    let correio = seele_contas::CorreioMemoria::default();
    let ambiente = subir_tudo(
        limites,
        std::sync::Arc::new(correio.clone()),
        correio,
        false,
        plataforma(),
    )
    .await;
    for _ in 0..2 {
        assert_eq!(
            get(&ambiente, "/v1/resolver/serginho", None).await.status,
            404
        );
        assert_eq!(
            get(&ambiente, "/v1/nomes/disponivel/serginho", None)
                .await
                .status,
            200
        );
    }
    let resolver = get(&ambiente, "/v1/resolver/serginho", None).await;
    assert_eq!(resolver.status, 429);
    assert_eq!(resolver.erro(), "limite");
    assert_eq!(
        get(&ambiente, "/v1/nomes/disponivel/serginho", None)
            .await
            .status,
        429
    );
}

#[tokio::test]
async fn sem_a_chave_do_servico_credencial_e_resolver_respondem_503() {
    let ambiente = subir_com_plataforma(
        true,
        Plataforma {
            planos: planos(),
            ..Plataforma::default()
        },
    )
    .await;
    let ana = Pessoa::nova(7, "ana@exemplo.com");
    conta_confirmada(&ambiente, &ana).await;
    let sessao = entrar(&ambiente, &ana, "PC").await;
    conceder_plano(&ambiente, "ana@exemplo.com", "premium", None);
    let credencial = ambiente
        .com_sessao("POST", "/v1/credencial", None, &sessao)
        .await;
    assert_eq!(credencial.status, 503);
    assert_eq!(credencial.erro(), "sem_chave_do_servico");
    assert_eq!(
        get(&ambiente, "/v1/resolver/serginho", None).await.status,
        503
    );
}

#[tokio::test]
async fn quando_a_assinatura_acaba_vem_a_carencia_e_o_nome_fica_guardado() {
    let (ambiente, _ana, sessao) = com_ana(true).await;
    conceder_plano(&ambiente, "ana@exemplo.com", "premium", Some(1));
    let r = ambiente
        .com_sessao(
            "POST",
            "/v1/nomes",
            Some(json!({ "nome": "serginho", "codigo": CODIGO_A })),
            &sessao,
        )
        .await;
    assert_eq!(r.status, 201, "{r:?}");

    // Venceu: carência de 30 dias, o nome guardado, sem credencial.
    ambiente.relogio.avancar(DIA);
    ambiente.servico.limpar();
    let plano = get(&ambiente, "/v1/plano", Some(&sessao)).await;
    assert_eq!(plano.corpo["atual"]["estado"], json!("em_carencia"));
    assert_eq!(
        plano.corpo["atual"]["carencia_ate"],
        json!(AGORA + DIA + 30 * DIA)
    );
    assert_eq!(plano.corpo["direitos"]["nomes"], json!(0));
    let nomes = get(&ambiente, "/v1/nomes", Some(&sessao)).await;
    assert_eq!(nomes.corpo["nomes"][0]["estado"], json!("guardado"));
    assert_eq!(
        nomes.corpo["nomes"][0]["guardado_ate"],
        json!(AGORA + DIA + 30 * DIA)
    );
    assert_eq!(
        get(&ambiente, "/v1/resolver/serginho", None).await.status,
        404
    );
    let guardado = get(&ambiente, "/v1/nomes/disponivel/serginho", None).await;
    assert_eq!(guardado.corpo["motivo"], json!("em_uso"));
    let credencial = ambiente
        .com_sessao("POST", "/v1/credencial", None, &sessao)
        .await;
    assert_eq!(credencial.erro(), "sem_direito");

    // Voltar a assinar na carência devolve o nome.
    conceder_plano(&ambiente, "ana@exemplo.com", "premium", Some(1));
    ambiente.servico.limpar();
    assert_eq!(
        get(&ambiente, "/v1/resolver/serginho", None).await.status,
        200
    );

    // Vencer de novo e passar da guarda: o nome é liberado, a assinatura encerrada.
    ambiente.relogio.avancar(DIA);
    ambiente.servico.limpar();
    ambiente.relogio.avancar(30 * DIA);
    ambiente.servico.limpar();
    let plano = get(&ambiente, "/v1/plano", Some(&sessao)).await;
    assert_eq!(plano.corpo["atual"]["plano"], json!("gratis"));
    let nomes = get(&ambiente, "/v1/nomes", Some(&sessao)).await;
    assert_eq!(nomes.corpo["nomes"], json!([]));
    let livre = get(&ambiente, "/v1/nomes/disponivel/serginho", None).await;
    assert_eq!(livre.corpo["disponivel"], json!(true));
}

#[tokio::test]
async fn a_familia_divide_as_chamadas_e_o_titular_tira_quem_quiser() {
    let (ambiente, ana, sessao) = com_ana(true).await;
    let bia = Pessoa::nova(9, "bia@exemplo.com");
    conta_confirmada(&ambiente, &bia).await;
    let sessao_bia = entrar(&ambiente, &bia, "PC").await;

    // Sem plano família, não convida.
    let sem = ambiente
        .com_sessao(
            "POST",
            "/v1/familia/convites",
            Some(json!({ "para": "bia@exemplo.com" })),
            &sessao,
        )
        .await;
    assert_eq!(sem.status, 403);
    assert_eq!(sem.erro(), "sem_plano_familia");

    conceder_plano(&ambiente, "ana@exemplo.com", "familia", Some(30));
    let codigo_bia = Codigo::da_chave(&bia.chave.verifying_key().to_bytes()).to_string();
    let convite = ambiente
        .com_sessao(
            "POST",
            "/v1/familia/convites",
            Some(json!({ "para": format!("@{codigo_bia}") })),
            &sessao,
        )
        .await;
    assert_eq!(convite.status, 201, "{convite:?}");
    let repetido = ambiente
        .com_sessao(
            "POST",
            "/v1/familia/convites",
            Some(json!({ "para": codigo_bia.to_lowercase() })),
            &sessao,
        )
        .await;
    assert_eq!(repetido.erro(), "ja_convidado");

    let familia = get(&ambiente, "/v1/familia", Some(&sessao)).await;
    assert_eq!(familia.corpo["titular"], json!(ana.chave_publica()));
    assert_eq!(familia.corpo["teto"], json!(6));
    assert_eq!(familia.corpo["membros"][0]["estado"], json!("convidado"));
    assert_eq!(
        familia.corpo["membros"][0]["convidado"],
        json!(format!("@{codigo_bia}"))
    );

    let aceite = ambiente
        .com_sessao("POST", "/v1/familia/aceitar", Some(json!({})), &sessao_bia)
        .await;
    assert_eq!(aceite.status, 200, "{aceite:?}");

    // A Bia ganha as chamadas; a cota de servidores e de nomes fica com a Ana.
    let plano = get(&ambiente, "/v1/plano", Some(&sessao_bia)).await;
    assert_eq!(plano.corpo["atual"]["plano"], json!("familia"));
    assert_eq!(plano.corpo["atual"]["pela_familia"], json!(true));
    assert_eq!(
        plano.corpo["direitos"],
        json!({ "servidores_na_vps": 0, "nomes": 0, "chamadas_pela_vps": true })
    );
    let credencial = ambiente
        .com_sessao("POST", "/v1/credencial", None, &sessao_bia)
        .await;
    let credencial = CredencialPremium::conferir(
        credencial.corpo["credencial"].as_str().unwrap(),
        &publica_do_servico(),
        AGORA,
    )
    .unwrap();
    assert!(credencial.direitos.chamadas_pela_vps);
    assert_eq!(credencial.direitos.servidores_na_vps, 0);

    // O membro vê a família, sem o e-mail ou o código de ninguém.
    let vista = get(&ambiente, "/v1/familia", Some(&sessao_bia)).await;
    assert_eq!(
        vista.corpo["membros"][0]["conta"],
        json!(bia.chave_publica())
    );
    assert_eq!(vista.corpo["membros"][0]["convidado"], json!(null));

    // A Ana tira a Bia; ela volta ao grátis.
    let tirada = ambiente
        .com_sessao(
            "DELETE",
            &format!("/v1/familia/membros/{}", bia.chave_publica()),
            None,
            &sessao,
        )
        .await;
    assert_eq!(tirada.status, 200, "{tirada:?}");
    let plano = get(&ambiente, "/v1/plano", Some(&sessao_bia)).await;
    assert_eq!(plano.corpo["atual"]["plano"], json!("gratis"));
}

#[tokio::test]
async fn o_cors_deixa_o_painel_usar_put() {
    let ambiente = subir_com_plataforma(false, plataforma()).await;
    let resposta = ambiente
        .pedir_com(
            "OPTIONS",
            "/v1/nomes/serginho",
            b"",
            None,
            "198.51.100.1",
            &[("Origin", ORIGEM), ("Access-Control-Request-Method", "PUT")],
        )
        .await;
    assert_eq!(resposta.status, 204);
    assert!(resposta
        .cabecalhos
        .contains("access-control-allow-methods: get, post, put, delete, options"));
    assert!(resposta
        .cabecalhos
        .contains(&format!("access-control-allow-origin: {ORIGEM}")));
}

#[tokio::test]
async fn exportar_traz_a_assinatura_e_os_nomes() {
    let (ambiente, _ana, sessao) = com_ana(false).await;
    conceder_plano(&ambiente, "ana@exemplo.com", "premium", None);
    administracao::conceder_nome(
        &banco(&ambiente),
        "ana@exemplo.com",
        "serginho",
        CODIGO_A,
        None,
        AGORA,
    )
    .unwrap();
    let exportado = get(&ambiente, "/v1/exportar", Some(&sessao)).await;
    assert_eq!(
        exportado.corpo["plataforma"]["assinaturas"][0]["plano"],
        json!("premium")
    );
    assert_eq!(
        exportado.corpo["plataforma"]["nomes"][0]["nome"],
        json!("serginho")
    );
}

/// O selo do perfil: sem assinatura, nada; o titular ganha «Premium», que
/// confere pelo seele-proto com a chave dele; com a marca beta, «Premium ·
/// Beta tester»; o membro da família, nada.
#[tokio::test]
async fn o_selo_e_so_do_titular_e_a_marca_beta_o_troca() {
    let (ambiente, ana, sessao) = com_ana(true).await;
    let sem = ambiente.com_sessao("POST", "/v1/selo", None, &sessao).await;
    assert_eq!(sem.status, 403, "{sem:?}");
    assert_eq!(sem.erro(), "sem_selo");

    conceder_plano(&ambiente, "ana@exemplo.com", "familia", Some(30));
    let r = ambiente.com_sessao("POST", "/v1/selo", None, &sessao).await;
    assert_eq!(r.status, 200, "{r:?}");
    assert_eq!(r.corpo["tipo"], json!("premium"));
    assert_eq!(r.corpo["valido_ate"], json!(AGORA + VALIDADE_DO_SELO));
    let chave_da_ana = ana.chave.verifying_key().to_bytes();
    let selo = SeloDoPerfil::conferir_de(
        r.corpo["selo"].as_str().unwrap(),
        &publica_do_servico(),
        &chave_da_ana,
        AGORA + 60,
    )
    .unwrap();
    assert_eq!(selo.tipo, TipoDoSelo::Premium);

    // A marca beta, dada pelo administrador, troca o tipo.
    administracao::conceder_beta(&banco(&ambiente), "ana@exemplo.com", AGORA).unwrap();
    let r = ambiente.com_sessao("POST", "/v1/selo", None, &sessao).await;
    assert_eq!(r.corpo["tipo"], json!("premium_beta"));
    let selo = SeloDoPerfil::conferir_de(
        r.corpo["selo"].as_str().unwrap(),
        &publica_do_servico(),
        &chave_da_ana,
        AGORA,
    )
    .unwrap();
    assert_eq!(selo.tipo, TipoDoSelo::PremiumBeta);

    // A Bia entra na família: tem as chamadas, não o selo.
    let bia = Pessoa::nova(9, "bia@exemplo.com");
    conta_confirmada(&ambiente, &bia).await;
    let sessao_bia = entrar(&ambiente, &bia, "PC").await;
    let codigo_bia = Codigo::da_chave(&bia.chave.verifying_key().to_bytes()).to_string();
    let convite = ambiente
        .com_sessao(
            "POST",
            "/v1/familia/convites",
            Some(json!({ "para": format!("@{codigo_bia}") })),
            &sessao,
        )
        .await;
    assert_eq!(convite.status, 201, "{convite:?}");
    let aceite = ambiente
        .com_sessao("POST", "/v1/familia/aceitar", Some(json!({})), &sessao_bia)
        .await;
    assert_eq!(aceite.status, 200, "{aceite:?}");
    let da_bia = ambiente
        .com_sessao("POST", "/v1/selo", None, &sessao_bia)
        .await;
    assert_eq!(da_bia.status, 403, "{da_bia:?}");
    assert_eq!(da_bia.erro(), "sem_selo");

    // Sem sessão, nada.
    let anonimo = ambiente
        .com_sessao("POST", "/v1/selo", None, "sessao-que-nao-existe")
        .await;
    assert_eq!(anonimo.status, 401, "{anonimo:?}");
}

/// **O selo «Beta tester»** (2.0.3): da turma sem Premium, e isso inclui a
/// carência; quem volta a ser titular vira «Premium · Beta tester».
#[tokio::test]
async fn a_turma_sem_premium_ganha_o_selo_beta() {
    let (ambiente, ana, sessao) = com_ana(true).await;
    administracao::conceder_beta(&banco(&ambiente), "ana@exemplo.com", AGORA).unwrap();
    let r = ambiente.com_sessao("POST", "/v1/selo", None, &sessao).await;
    assert_eq!(r.status, 200, "{r:?}");
    assert_eq!(r.corpo["tipo"], json!("beta"));
    let selo = SeloDoPerfil::conferir_de(
        r.corpo["selo"].as_str().unwrap(),
        &publica_do_servico(),
        &ana.chave.verifying_key().to_bytes(),
        AGORA,
    )
    .unwrap();
    assert_eq!(selo.tipo, TipoDoSelo::Beta);

    conceder_plano(&ambiente, "ana@exemplo.com", "premium", Some(1));
    let r = ambiente.com_sessao("POST", "/v1/selo", None, &sessao).await;
    assert_eq!(r.corpo["tipo"], json!("premium_beta"));
    ambiente.relogio.avancar(2 * DIA);
    ambiente.servico.limpar();
    let r = ambiente.com_sessao("POST", "/v1/selo", None, &sessao).await;
    assert_eq!(r.corpo["tipo"], json!("beta"), "{r:?}");
}

/// Venceu a assinatura (carência), venceu o selo.
#[tokio::test]
async fn na_carencia_nao_ha_selo() {
    let (ambiente, _ana, sessao) = com_ana(true).await;
    conceder_plano(&ambiente, "ana@exemplo.com", "premium", Some(1));
    let r = ambiente.com_sessao("POST", "/v1/selo", None, &sessao).await;
    assert_eq!(r.status, 200, "{r:?}");
    ambiente.relogio.avancar(2 * DIA);
    ambiente.servico.limpar();
    let r = ambiente.com_sessao("POST", "/v1/selo", None, &sessao).await;
    assert_eq!(r.status, 403, "{r:?}");
    assert_eq!(r.erro(), "sem_selo");
}

/// **O selo do servidor** (escolha do dono de 04/12): o servidor ligado a
/// uma conta com selo — por um nome `seele://` ativo dela, ou por ser da
/// frota dela — leva um selo assinado sobre o **código**, no `nome-do-codigo`
/// (campo novo e opcional) e na rota própria, para servidores sem nome.
#[tokio::test]
async fn o_servidor_de_um_titular_premium_leva_o_selo_do_servidor() {
    use seele_proto::selo_do_servidor::{SeloDoServidor, SeloInvalido, VALIDADE};

    let (ambiente, _ana, sessao) = com_ana(true).await;
    let codigo_a = CodigoDoServidor::ler(CODIGO_A).unwrap();
    let codigo_b = CodigoDoServidor::ler(CODIGO_B).unwrap();
    let selo_de = |corpo: &serde_json::Value, codigo: &CodigoDoServidor| {
        SeloDoServidor::conferir_de(
            corpo["selo"].as_str().unwrap(),
            &publica_do_servico(),
            codigo,
            AGORA + 60,
        )
    };

    // Um nome de quem não é Premium: o nome vem, o selo não.
    administracao::conceder_nome(
        &banco(&ambiente),
        "ana@exemplo.com",
        "serginho",
        CODIGO_A,
        None,
        AGORA,
    )
    .unwrap();
    let sem_plano = get(&ambiente, &format!("/v1/nome-do-codigo/{CODIGO_A}"), None).await;
    assert_eq!(sem_plano.status, 200, "{sem_plano:?}");
    assert!(sem_plano.corpo.get("selo").is_none(), "{sem_plano:?}");
    let sem = get(&ambiente, &format!("/v1/selo-do-servidor/{CODIGO_A}"), None).await;
    assert_eq!(sem.status, 404, "{sem:?}");
    assert_eq!(sem.erro(), "sem_selo");
    let torto = get(&ambiente, "/v1/selo-do-servidor/nao-e-codigo", None).await;
    assert_eq!(torto.status, 404);
    assert_eq!(torto.erro(), "sem_selo");

    // Premium: o mesmo nome passa a levar o selo, conferido pelo código.
    conceder_plano(&ambiente, "ana@exemplo.com", "premium", Some(30));
    let com = get(&ambiente, &format!("/v1/nome-do-codigo/{CODIGO_A}"), None).await;
    assert_eq!(com.status, 200, "{com:?}");
    assert_eq!(com.corpo["nome"], json!("serginho"));
    let selo = selo_de(&com.corpo, &codigo_a).unwrap();
    assert_eq!(selo.tipo, TipoDoSelo::Premium);
    assert_eq!(selo.valido_ate, AGORA + VALIDADE);
    // O selo de um servidor não serve para outro.
    assert_eq!(
        selo_de(&com.corpo, &codigo_b),
        Err(SeloInvalido::OutraIdentidade)
    );
    // A rota própria dá o mesmo, com o código em qualquer escrita.
    let proprio = get(
        &ambiente,
        &format!(
            "/v1/selo-do-servidor/{}",
            CODIGO_A.replace('-', "").to_lowercase()
        ),
        None,
    )
    .await;
    assert_eq!(proprio.status, 200, "{proprio:?}");
    assert!(proprio
        .cabecalhos
        .contains("cache-control: public, max-age=60"));
    assert_eq!(proprio.corpo["codigo"], json!(CODIGO_A));
    assert_eq!(proprio.corpo["valido_ate"], json!(AGORA + VALIDADE));
    assert_eq!(
        selo_de(&proprio.corpo, &codigo_a).unwrap().tipo,
        TipoDoSelo::Premium
    );

    // A marca beta troca o tipo.
    administracao::conceder_beta(&banco(&ambiente), "ana@exemplo.com", AGORA).unwrap();
    let beta = get(&ambiente, &format!("/v1/selo-do-servidor/{CODIGO_A}"), None).await;
    assert_eq!(
        selo_de(&beta.corpo, &codigo_a).unwrap().tipo,
        TipoDoSelo::PremiumBeta
    );

    // Sem nome, pela frota: o servidor B é da Ana na VPS do SEELE.
    let conexao = rusqlite::Connection::open(banco(&ambiente)).unwrap();
    let ana: String = conexao
        .query_row(
            "SELECT chave_publica FROM contas WHERE email_norm = 'ana@exemplo.com'",
            [],
            |linha| linha.get(0),
        )
        .unwrap();
    conexao
        .execute(
            "INSERT INTO servidores_na_vps (id, conta_titular, codigo_do_servidor,
                 host_da_frota, estado, bancado_por, criado_em, atualizado_em)
             VALUES ('B', ?1, ?2, 'frota-1', 'no_ar', 'contribuicoes', ?3, ?3)",
            rusqlite::params![ana, CODIGO_B, AGORA],
        )
        .unwrap();
    let sem_nome = get(&ambiente, &format!("/v1/nome-do-codigo/{CODIGO_B}"), None).await;
    assert_eq!(sem_nome.status, 404);
    let da_frota = get(&ambiente, &format!("/v1/selo-do-servidor/{CODIGO_B}"), None).await;
    assert_eq!(da_frota.status, 200, "{da_frota:?}");
    assert!(selo_de(&da_frota.corpo, &codigo_b).is_ok());
    // Apagado na frota, sem selo.
    conexao
        .execute(
            "UPDATE servidores_na_vps SET estado = 'apagado' WHERE id = 'B'",
            [],
        )
        .unwrap();
    let apagado = get(&ambiente, &format!("/v1/selo-do-servidor/{CODIGO_B}"), None).await;
    assert_eq!(apagado.status, 404, "{apagado:?}");

    // Venceu a assinatura (carência): sem Premium, a Ana ainda é da turma
    // beta, e o servidor dela leva o selo «Beta tester» (2.0.3), o do
    // carimbo da bancada.
    ambiente.relogio.avancar(31 * DIA);
    ambiente.servico.limpar();
    let so_beta = get(&ambiente, &format!("/v1/selo-do-servidor/{CODIGO_A}"), None).await;
    assert_eq!(so_beta.status, 200, "{so_beta:?}");
    let selo = SeloDoServidor::conferir_de(
        so_beta.corpo["selo"].as_str().unwrap(),
        &publica_do_servico(),
        &codigo_a,
        AGORA + 31 * DIA,
    )
    .unwrap();
    assert_eq!(selo.tipo, TipoDoSelo::Beta);
    // Fora da turma também: nenhum servidor dela leva selo.
    administracao::revogar_beta(&banco(&ambiente), "ana@exemplo.com").unwrap();
    let vencido = get(&ambiente, &format!("/v1/selo-do-servidor/{CODIGO_A}"), None).await;
    assert_eq!(vencido.status, 404, "{vencido:?}");
    let _ = sessao;
}

/// **Com o Premium desligado, a concessão reserva os nomes do plano** (2.0.6):
/// a cota incluída não depende da chave; além dela, a compra continua
/// recusada com `premium_em_breve`, e sem assinatura também.
#[tokio::test]
async fn desligado_a_concessao_reserva_os_nomes_do_plano_e_so_eles() {
    let (ambiente, _ana, sessao) = com_ana(false).await;
    let reservar = |nome: &'static str, codigo: &'static str| {
        let ambiente = &ambiente;
        let sessao = sessao.clone();
        async move {
            ambiente
                .com_sessao(
                    "POST",
                    "/v1/nomes",
                    Some(json!({ "nome": nome, "codigo": codigo })),
                    &sessao,
                )
                .await
        }
    };

    // Sem assinatura: 403, como antes.
    let r = reservar("serginho", CODIGO_A).await;
    assert_eq!((r.status, r.erro()), (403, "premium_em_breve"), "{r:?}");

    // Com a concessão do Premium (2 nomes incluídos), reserva os dois.
    conceder_plano(&ambiente, "ana@exemplo.com", "premium", Some(30));
    for (nome, codigo) in [("serginho", CODIGO_A), ("casadaana", CODIGO_B)] {
        let r = reservar(nome, codigo).await;
        assert_eq!(r.status, 201, "{nome}: {r:?}");
        assert_eq!(r.corpo["origem"], "incluido");
        assert_eq!(r.corpo["estado"], "ativo");
    }
    let lista = get(&ambiente, "/v1/nomes", Some(&sessao)).await;
    assert_eq!(
        lista.corpo["nomes"].as_array().unwrap().len(),
        2,
        "{lista:?}"
    );

    // Acima da cota, com a chave desligada: a compra não começa.
    let r = reservar("terceiro", CODIGO_A).await;
    assert_eq!((r.status, r.erro()), (403, "premium_em_breve"), "{r:?}");
    let lista = get(&ambiente, "/v1/nomes", Some(&sessao)).await;
    assert_eq!(lista.corpo["nomes"].as_array().unwrap().len(), 2);
}

/// **Os efeitos que o dono mostra** (2.0.6, pedido do dono de 05/12): tudo
/// ligado por padrão; desligar o brilho ou o carimbo rebaixa o selo do
/// servidor que os outros recebem, sem os dois não há selo, e o selo do
/// perfil não muda (quem o esconde é o app da pessoa). Cada `PUT` anda a
/// marca global, que a rota pública dá sem cache.
#[tokio::test]
async fn os_efeitos_do_dono_rebaixam_o_selo_do_servidor_e_andam_a_marca() {
    use seele_proto::selo_do_servidor::SeloDoServidor;

    let (ambiente, _ana, sessao) = com_ana(true).await;
    let codigo_a = CodigoDoServidor::ler(CODIGO_A).unwrap();
    conceder_plano(&ambiente, "ana@exemplo.com", "premium", Some(30));
    administracao::conceder_beta(&banco(&ambiente), "ana@exemplo.com", AGORA).unwrap();
    administracao::conceder_nome(
        &banco(&ambiente),
        "ana@exemplo.com",
        "serginho",
        CODIGO_A,
        None,
        AGORA,
    )
    .unwrap();
    let tipo_do_servidor = || async {
        let r = get(&ambiente, &format!("/v1/selo-do-servidor/{CODIGO_A}"), None).await;
        let pelo_nome = get(&ambiente, &format!("/v1/nome-do-codigo/{CODIGO_A}"), None).await;
        assert_eq!(pelo_nome.status, 200, "{pelo_nome:?}");
        if r.status == 404 {
            assert_eq!(r.erro(), "sem_selo");
            assert!(pelo_nome.corpo.get("selo").is_none(), "{pelo_nome:?}");
            return None;
        }
        assert_eq!(r.status, 200, "{r:?}");
        let selo = SeloDoServidor::conferir_de(
            r.corpo["selo"].as_str().unwrap(),
            &publica_do_servico(),
            &codigo_a,
            AGORA + 60,
        )
        .unwrap();
        let pelo_nome = SeloDoServidor::conferir_de(
            pelo_nome.corpo["selo"].as_str().unwrap(),
            &publica_do_servico(),
            &codigo_a,
            AGORA + 60,
        )
        .unwrap();
        assert_eq!(pelo_nome.tipo, selo.tipo);
        Some(selo.tipo)
    };
    let escolher = |corpo: serde_json::Value| {
        let ambiente = &ambiente;
        let sessao = sessao.clone();
        async move {
            ambiente
                .com_sessao("PUT", "/v1/efeitos", Some(corpo), &sessao)
                .await
        }
    };

    // O padrão: tudo ligado, nunca escolhido, marca zero.
    let lido = get(&ambiente, "/v1/efeitos", Some(&sessao)).await;
    assert_eq!(lido.status, 200, "{lido:?}");
    assert_eq!(
        lido.corpo,
        json!({ "selo": true, "brilho": true, "carimbo": true, "escolhido": false, "marca": 0 })
    );
    assert_eq!(tipo_do_servidor().await, Some(TipoDoSelo::PremiumBeta));
    let publica = get(&ambiente, "/v1/efeitos/marca", None).await;
    assert_eq!(publica.corpo, json!({ "marca": 0 }));
    assert!(
        publica.cabecalhos.contains("cache-control: no-store"),
        "{publica:?}"
    );

    // Sem o brilho: fica o carimbo (o selo «Beta tester»).
    let r = escolher(json!({ "brilho": false })).await;
    assert_eq!(r.status, 200, "{r:?}");
    assert_eq!(
        r.corpo,
        json!({ "selo": true, "brilho": false, "carimbo": true, "escolhido": true, "marca": 1 })
    );
    assert_eq!(tipo_do_servidor().await, Some(TipoDoSelo::Beta));
    // Sem os dois: nenhum selo, nem pelo nome.
    escolher(json!({ "carimbo": false })).await;
    assert_eq!(tipo_do_servidor().await, None);
    // Só o brilho de volta: «Premium», sem o carimbo.
    escolher(json!({ "brilho": true })).await;
    assert_eq!(tipo_do_servidor().await, Some(TipoDoSelo::Premium));
    // Esconder o selo do perfil não mexe no servidor nem no POST /v1/selo.
    let r = escolher(json!({ "selo": false })).await;
    assert_eq!(r.corpo["marca"], json!(4));
    assert_eq!(tipo_do_servidor().await, Some(TipoDoSelo::Premium));
    let perfil = ambiente
        .com_sessao("POST", "/v1/selo", Some(json!({})), &sessao)
        .await;
    assert_eq!(perfil.status, 200, "{perfil:?}");
    assert_eq!(perfil.corpo["tipo"], json!("premium_beta"));
    let lido = get(&ambiente, "/v1/efeitos", Some(&sessao)).await;
    assert_eq!(
        lido.corpo,
        json!({ "selo": false, "brilho": true, "carimbo": false, "escolhido": true, "marca": 4 })
    );
    assert_eq!(
        get(&ambiente, "/v1/efeitos/marca", None).await.corpo,
        json!({ "marca": 4 })
    );
    let exportado = get(&ambiente, "/v1/exportar", Some(&sessao)).await;
    assert_eq!(
        exportado.corpo["plataforma"]["efeitos"],
        json!({ "selo": false, "brilho": true, "carimbo": false, "escolhido": true })
    );

    // Os pedidos tortos não mudam nada.
    for torto in [
        json!({}),
        json!({ "brilho": "nao" }),
        json!({ "brilho": false, "outro": 1 }),
    ] {
        let r = escolher(torto.clone()).await;
        assert_eq!(
            (r.status, r.erro()),
            (400, "pedido_invalido"),
            "{torto}: {r:?}"
        );
    }
    let sem_sessao = ambiente
        .pedir(Pedido {
            metodo: "PUT",
            caminho: "/v1/efeitos",
            corpo: Some(json!({ "brilho": false })),
            sessao: None,
            ip: "198.51.100.1",
        })
        .await;
    assert_eq!(sem_sessao.status, 401, "{sem_sessao:?}");
    assert_eq!(get(&ambiente, "/v1/efeitos", None).await.status, 401);
    assert_eq!(tipo_do_servidor().await, Some(TipoDoSelo::Premium));
    assert_eq!(
        get(&ambiente, "/v1/efeitos/marca", None).await.corpo,
        json!({ "marca": 4 })
    );

    // Um PUT só com um efeito não mexe nos outros.
    let r = escolher(json!({ "carimbo": true })).await;
    assert_eq!(
        r.corpo,
        json!({ "selo": false, "brilho": true, "carimbo": true, "escolhido": true, "marca": 5 })
    );
    let r = escolher(json!({ "selo": true, "brilho": false })).await;
    assert_eq!(
        r.corpo,
        json!({ "selo": true, "brilho": false, "carimbo": true, "escolhido": true, "marca": 6 })
    );
    assert_eq!(tipo_do_servidor().await, Some(TipoDoSelo::Beta));
}

/// **Com duas contas ligadas ao mesmo servidor**, a escolha de uma não apaga o
/// selo que a outra dá: vale o melhor dos selos já rebaixados.
#[tokio::test]
async fn a_escolha_de_um_dono_nao_apaga_o_selo_que_outro_da() {
    let (ambiente, _ana, sessao) = com_ana(true).await;
    let bia = Pessoa::nova(8, "bia@exemplo.com");
    conta_confirmada(&ambiente, &bia).await;
    conceder_plano(&ambiente, "ana@exemplo.com", "premium", Some(30));
    conceder_plano(&ambiente, "bia@exemplo.com", "premium", Some(30));
    administracao::conceder_nome(
        &banco(&ambiente),
        "ana@exemplo.com",
        "serginho",
        CODIGO_A,
        None,
        AGORA,
    )
    .unwrap();
    administracao::conceder_nome(
        &banco(&ambiente),
        "bia@exemplo.com",
        "dabia",
        CODIGO_A,
        None,
        AGORA,
    )
    .unwrap();
    let r = ambiente
        .com_sessao(
            "PUT",
            "/v1/efeitos",
            Some(json!({ "brilho": false })),
            &sessao,
        )
        .await;
    assert_eq!(r.status, 200, "{r:?}");
    let ainda = get(&ambiente, &format!("/v1/selo-do-servidor/{CODIGO_A}"), None).await;
    assert_eq!(
        ainda.status, 200,
        "a Bia continua dando o brilho: {ainda:?}"
    );
}
