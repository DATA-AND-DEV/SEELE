//! O pino de um alvo desta máquina acompanha o servidor que ela hospeda, e o
//! de qualquer outro alvo não se mexe por aqui.
//!
//! Relatado do uso real em 03/12/2026: um servidor novo, com outra chave, na
//! mesma porta de loopback de um antigo, trancava o dono fora dele com «a chave
//! deste servidor mudou». Ver [`super::fixar_o_servidor_desta_maquina`].

use std::path::PathBuf;

use seele_core::tofu::PinStore as _;

use super::{fixar_o_servidor_desta_maquina, FilePinStore, PinoDestaMaquinaRecusado};

/// A chave do servidor de 01/12, e a do «antedeguemon», que subiu depois na
/// mesma porta.
const VELHA: &str = "6b956b956b956b956b956b956b956b956b956b956b956b956b956b956b956b95";
const NOVA: &str = "646b646b646b646b646b646b646b646b646b646b646b646b646b646b646b646b";

fn pasta(nome: &str) -> PathBuf {
    let caminho = std::env::temp_dir().join(format!(
        "seele-ffi-pino-desta-maquina-{nome}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&caminho).unwrap();
    caminho
}

fn fixado(home: &std::path::Path, chave: &str) -> Option<String> {
    FilePinStore::open(home.join("pins")).unwrap().pinned(chave)
}

#[test]
fn o_pino_velho_de_loopback_passa_a_ser_o_do_servidor_hospedado() {
    let home = pasta("loopback");
    FilePinStore::open(home.join("pins"))
        .unwrap()
        .pin("127.0.0.1:8383", VELHA.to_owned());

    fixar_o_servidor_desta_maquina(home.to_str().unwrap(), "127.0.0.1:8383", NOVA)
        .expect("o pino de 127.0.0.1:8383 não foi acertado");

    assert_eq!(
        fixado(&home, "127.0.0.1:8383").as_deref(),
        Some(NOVA),
        "o pino do endereço desta máquina continua o do servidor de antes: o dono segue \
         trancado fora do próprio servidor"
    );
}

#[test]
fn todo_nome_desta_maquina_cai_na_chave_que_a_conexao_le() {
    // `localhost` sem porta e `[::1]` são desta máquina; a chave é a canônica
    // de `chave_do_servidor`, com a porta padrão preenchida.
    let home = pasta("nomes");
    let casa = home.to_str().unwrap();
    for (alvo, chave) in [
        (
            "localhost",
            format!("localhost:{}", seele_core::DEFAULT_PORT),
        ),
        ("[::1]:8385", "[::1]:8385".to_owned()),
        ("127.0.0.2:8386", "127.0.0.2:8386".to_owned()),
    ] {
        fixar_o_servidor_desta_maquina(casa, alvo, NOVA)
            .unwrap_or_else(|erro| panic!("{alvo} foi recusado: {erro:?}"));
        assert_eq!(fixado(&home, &chave).as_deref(), Some(NOVA), "{alvo}");
    }
}

#[test]
fn o_pino_de_um_servidor_de_fora_nao_se_mexe_por_aqui() {
    // ADR 0003: num servidor de outra pessoa, a chave trocada é o alarme, e
    // nenhum caminho acerta o pino por cima dela.
    let home = pasta("de-fora");
    let casa = home.to_str().unwrap();
    for alvo in [
        "192.168.0.7:8383",
        "203.0.113.7:8383",
        "casa.exemplo:8383",
        "127.0.0.1.casa.exemplo:8383",
    ] {
        let chave = super::chave_do_servidor(alvo).unwrap();
        FilePinStore::open(home.join("pins"))
            .unwrap()
            .pin(&chave, VELHA.to_owned());
        assert_eq!(
            fixar_o_servidor_desta_maquina(casa, alvo, NOVA),
            Err(PinoDestaMaquinaRecusado::NaoEDestaMaquina),
            "{alvo} não é desta máquina, e o pino dele foi aceito para acerto"
        );
        assert_eq!(
            fixado(&home, &chave).as_deref(),
            Some(VELHA),
            "o pino de {alvo} mudou: a troca de chave de um servidor de fora deixaria de ser \
             alarme"
        );
    }
}
