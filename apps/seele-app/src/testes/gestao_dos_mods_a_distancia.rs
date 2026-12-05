use super::*;

/// As cinco respostas, e a ordem delas: hospedar ganha de tudo (a tela grava
/// no banco daqui), e só o dono numa sessão 19 pede pelo fio.
#[test]
fn quem_pode_mexer_no_conjunto() {
    assert_eq!(gestao_de(true, None), GestaoDosMods::Hospedando);
    assert_eq!(
        gestao_de(true, Some((false, false))),
        GestaoDosMods::Hospedando
    );
    assert_eq!(gestao_de(false, None), GestaoDosMods::Fora);
    assert_eq!(
        gestao_de(false, Some((false, true))),
        GestaoDosMods::SoODono
    );
    assert_eq!(
        gestao_de(false, Some((false, false))),
        GestaoDosMods::SoODono
    );
    assert_eq!(
        gestao_de(false, Some((true, false))),
        GestaoDosMods::ServidorPrecisaAtualizar
    );
    assert_eq!(gestao_de(false, Some((true, true))), GestaoDosMods::Remoto);
    // E a forma que a janela lê.
    assert_eq!(
        serde_json::to_value(GestaoDosMods::ServidorPrecisaAtualizar).unwrap(),
        serde_json::json!("servidor-precisa-atualizar")
    );
}

fn escolhido(id: &str, hash: &str) -> ModEscolhido {
    serde_json::from_value(serde_json::json!({ "id": id, "hash": hash })).expect("um ModEscolhido")
}

/// Um pacote nesta máquina, guardado pelo hash do conteúdo, como o catálogo o
/// deixa. O hash é o que a FFI lê da pasta (`ler_pasta`): a casca não calcula.
fn guardar(config: &std::path::Path, id: &str, versao: &str) -> String {
    let api = seele_ffi::mods::MOD_API_VERSION;
    let obra = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(obra.path().join("servidor")).unwrap();
    std::fs::write(
        obra.path().join("mod.json"),
        format!(
            r#"{{"schema":1,"id":"{id}","version":"{versao}","api":{api},
            "repo":"https://example.invalid/{id}","reach":["estado no servidor"],
            "server":"servidor/main.js"}}"#
        ),
    )
    .unwrap();
    std::fs::write(obra.path().join("servidor/main.js"), b"globalThis.x = 1;").unwrap();
    let hash = seele_ffi::mods::ler_pasta(obra.path().to_str().unwrap())
        .unwrap()
        .hash;
    let pasta = config.join(seele_ffi::mods::PACOTES).join(&hash);
    std::fs::create_dir_all(pasta.join("servidor")).unwrap();
    for nome in ["mod.json", "servidor/main.js"] {
        std::fs::copy(obra.path().join(nome), pasta.join(nome)).unwrap();
    }
    hash
}

/// A versão de cada MOD sai do pacote desta máquina; o que não está aqui (ou
/// está com outro id) vai sem versão, «o servidor já tem estes bytes».
#[test]
fn o_pedido_leva_a_versao_do_pacote_daqui() {
    let config = tempfile::tempdir().unwrap();
    let jogo = guardar(config.path(), "seele/multiplayer", "1.1.0");
    let ausente = "ab".repeat(32);
    let pedido = pedido_remoto(
        config.path().to_str().unwrap(),
        &[
            escolhido("seele/multiplayer", &jogo),
            escolhido("seele/estilo", &ausente),
            escolhido("outro/id", &jogo),
        ],
    );
    let lido: Vec<(&str, &str, &str)> = pedido
        .iter()
        .map(|m| (m.id.as_str(), m.versao.as_str(), m.hash.as_str()))
        .collect();
    assert_eq!(
        lido,
        vec![
            ("seele/multiplayer", "1.1.0", jogo.as_str()),
            ("seele/estilo", "", ausente.as_str()),
            ("outro/id", "", jogo.as_str()),
        ]
    );
}

/// **O sim do dono vai ao disco antes de o evento sair** (a ponte, `Bridge`):
/// o servidor manda o `Definido` e derruba todo mundo logo depois com
/// `ModsMudaram`; a tela de fim só volta sozinha se o sim do conjunto novo já
/// estiver gravado. Tirar a gravação, ou movê-la para depois do `emit`,
/// reprova aqui.
#[test]
fn a_ponte_grava_o_sim_do_conjunto_definido_antes_de_avisar_a_janela() {
    let fonte = fonte_sem_comentarios();
    let ponte = corpo_de(&fonte, "EventListener for Bridge<R> {");
    let definido = ponte.find(concat!("DesfechoDoConjunto::", "Definido"));
    let aceite = ponte.find(concat!(
        "mods::aceitar(",
        "&config_dir(&self.app), &self.alvo"
    ));
    let emite = ponte.find(concat!("self.app.emit(", "EVENT_CHANNEL"));
    assert!(
        definido.is_some() && aceite.is_some(),
        "a ponte não grava o sim do conjunto definido"
    );
    assert!(
        aceite < emite,
        "o sim é gravado depois de o evento chegar à janela"
    );
}
