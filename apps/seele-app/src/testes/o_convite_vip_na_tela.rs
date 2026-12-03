use super::{convite_na_tela, estado_do_convite, termos_do_convite, TermosNaTela};
use seele_server::admissao::{self, TermosDoConvite};
use seele_server::persistence::{Location, Persistence};

#[test]
fn sem_termos_o_convite_e_o_do_padrao_do_desenho() {
    // Um uso, sete dias, entra direto: o padrão que o dono escolheu.
    let termos = termos_do_convite("para a Iria".into(), None);
    assert_eq!(
        termos,
        TermosDoConvite {
            observacao: "para a Iria".into(),
            ..TermosDoConvite::default()
        }
    );
    assert!(termos.entra_direto);
    assert_eq!(termos.usos_maximos, 1);
    assert_eq!(termos.validade_s, Some(7 * 24 * 60 * 60));
}

#[test]
fn os_termos_da_tela_chegam_como_foram_escolhidos() {
    let termos: TermosNaTela =
        serde_json::from_str(r#"{"usos": 5, "prazo_dias": 30, "entra_direto": false}"#)
            .expect("a tela manda em snake_case");
    let termos = termos_do_convite(String::new(), Some(termos));
    assert_eq!(termos.usos_maximos, 5);
    assert_eq!(termos.validade_s, Some(30 * 24 * 60 * 60));
    assert!(!termos.entra_direto);

    let sem_prazo: TermosNaTela =
        serde_json::from_str(r#"{"usos": 0, "prazo_dias": null, "entra_direto": true}"#)
            .expect("sem prazo é null");
    let sem_prazo = termos_do_convite(String::new(), Some(sem_prazo));
    assert_eq!(sem_prazo.validade_s, None);
    assert_eq!(
        sem_prazo.usos_maximos, 1,
        "zero usos virou um convite que não abre"
    );
}

#[test]
fn a_lista_diz_o_estado_e_quem_entrou() {
    let mut banco = Persistence::open(&Location::Memory).expect("banco");
    let token = admissao::criar_convite_com(
        &mut banco,
        &termos_do_convite(
            "para a turma".into(),
            Some(TermosNaTela {
                usos: 1,
                prazo_dias: None,
                entra_direto: true,
            }),
        ),
    )
    .expect("criar");
    let politica = admissao::Politica::carregar(&banco).expect("política");
    politica
        .admitir(&mut banco, Some(&token), "abcd1234")
        .expect("admitir")
        .expect("entrou");

    let convite = admissao::listar_convites(&banco)
        .expect("listar")
        .pop()
        .expect("um convite");
    assert_eq!(estado_do_convite(&convite, 0), "esgotado");
    let na_tela = convite_na_tela(convite, 0, |token| format!("seele://x?convite={token}"));
    assert_eq!(na_tela.link, format!("seele://x?convite={token}"));
    assert!(na_tela.entra_direto);
    assert_eq!(na_tela.expira_em, None);
    assert_eq!(na_tela.quem_entrou.len(), 1);
    assert_eq!(
        na_tela.quem_entrou.first().map(|q| q.impressao.as_str()),
        Some("abcd1234")
    );

    admissao::revogar_convite(&mut banco, &token).expect("revogar");
    let revogado = admissao::listar_convites(&banco)
        .expect("listar")
        .pop()
        .expect("um convite");
    assert_eq!(
        estado_do_convite(&revogado, 0),
        "revogado",
        "revogado tem de vencer esgotado"
    );
}

#[test]
fn um_convite_com_prazo_vencido_aparece_vencido() {
    let mut banco = Persistence::open(&Location::Memory).expect("banco");
    admissao::criar_convite_com(&mut banco, &TermosDoConvite::default()).expect("criar");
    let convite = admissao::listar_convites(&banco)
        .expect("listar")
        .pop()
        .expect("um convite");
    let expira = convite.expira_em.expect("tem prazo");
    assert_eq!(estado_do_convite(&convite, expira), "valendo");
    assert_eq!(estado_do_convite(&convite, expira + 1), "vencido");
}
