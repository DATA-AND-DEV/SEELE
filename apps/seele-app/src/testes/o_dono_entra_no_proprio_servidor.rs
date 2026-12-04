//! **O dono entra no servidor que ele mesmo hospeda, mesmo que a porta tenha
//! sido de outro servidor antes** (relatado do uso real em 03/12/2026).
//!
//! No Windows do dono: um servidor em `127.0.0.1:8383` em 01/12; depois outro,
//! o «antedeguemon», com chave nova, na mesma porta. O app recusava o próprio
//! servidor com `PinChanged` («Este servidor não tem a mesma identificação de
//! antes»), porque o pino é guardado pelo endereço, enquanto o celular entrava.
//! Ver [`impressao_do_meu_servidor_em`].

use seele_core::tofu::PinStore as _;
use seele_server::hospedagem::Hospedagem;
use seele_server::persistence::Location;

use super::{
    corpo_de, fonte_sem_comentarios, impressao_do_meu_servidor_em, Hospedado, Hospedagens,
};

/// Um servidor guardado de verdade, com banco próprio (e por isso chave
/// própria), que admite o dono desta casa.
async fn subir(porta: u16, banco: std::path::PathBuf, nome: &str, dono: &str) -> Hospedagem {
    let dono = dono.to_owned();
    Hospedagem::iniciar(
        porta,
        Location::File(banco),
        nome,
        None,
        move |persistence| crate::preparar_a_casa_de_quem_hospeda(persistence, &dono, None),
    )
    .await
    .unwrap_or_else(|erro| panic!("{nome} não subiu: {erro:?}"))
}

/// O dono entra pela FFI, como o `connect` da janela, com a impressão esperada
/// que o `connect` decidiu.
async fn entrar(
    home: &str,
    alvo: &str,
    esperada: Option<String>,
) -> Result<std::sync::Arc<seele_ffi::Connection>, seele_ffi::ConnectionError> {
    let config = seele_ffi::ConnectConfig {
        server: alvo.to_owned(),
        alternate_servers: Vec::new(),
        nickname: "dona".to_owned(),
        home: home.to_owned(),
        audio: false,
        join_secret: None,
        expected_fingerprint: esperada,
        codigo_esperado: None,
        bilhete: None,
        capture_device: None,
        playback_device: None,
        relays: None,
    };
    tokio::task::spawn_blocking(move || seele_ffi::Connection::connect(config))
        .await
        .expect("a thread do connect")
        .map(|(conexao, _)| conexao)
}

fn fixado(home: &str, chave: &str) -> Option<String> {
    seele_core::FilePinStore::open(std::path::Path::new(home).join("pins"))
        .expect("a loja de pinos")
        .pinned(chave)
}

#[tokio::test(flavor = "multi_thread")]
async fn o_servidor_novo_na_porta_de_um_antigo_nao_tranca_o_dono_fora() {
    let pasta = tempfile::tempdir().expect("pasta");
    let home = pasta.path().to_str().expect("utf-8").to_owned();
    let dono = seele_ffi::impressao_desta_maquina(&home).expect("a chave desta máquina");

    // 01/12: o primeiro servidor, e o dono entra nele: o pino de
    // `127.0.0.1:porta` passa a ser a chave dele.
    let antigo = subir(0, pasta.path().join("antigo.db"), "antigo", &dono).await;
    let porta = antigo.endereco().port();
    let alvo = format!("127.0.0.1:{porta}");
    let do_antigo = antigo.impressao_digital().to_owned();
    entrar(&home, &alvo, None)
        .await
        .expect("o dono não entrou no primeiro servidor")
        .disconnect();
    assert_eq!(fixado(&home, &alvo).as_deref(), Some(do_antigo.as_str()));
    antigo.encerrar().await;

    // Depois: o «antedeguemon», com chave nova, na mesma porta.
    let novo = subir(
        porta,
        pasta.path().join("antedeguemon.db"),
        "antedeguemon",
        &dono,
    )
    .await;
    let do_novo = novo.impressao_digital().to_owned();
    assert_ne!(
        do_novo, do_antigo,
        "os dois servidores saíram com a mesma chave"
    );

    // **Sem a hospedagem nesta janela, a troca continua sendo o alarme**: um
    // processo qualquer naquela porta, que esta janela não subiu, é
    // recusado, e o pino de antes fica.
    let mut hospedagens = Hospedagens::default();
    let esperada = impressao_do_meu_servidor_em(&hospedagens, &home, &alvo);
    assert_eq!(esperada, None);
    match entrar(&home, &alvo, esperada).await {
        Err(seele_ffi::ConnectionError::PinChanged { .. }) => {}
        Ok(conexao) => {
            conexao.disconnect();
            panic!("um servidor que esta janela não hospeda trocou de chave e foi aceito");
        }
        Err(outro) => panic!("a recusa não foi a da chave trocada: {outro:?}"),
    }
    assert_eq!(fixado(&home, &alvo).as_deref(), Some(do_antigo.as_str()));

    // **Hospedado por esta janela, o dono entra**, e o pino passa a ser o do
    // servidor novo.
    hospedagens.guardado = Some(Hospedado::novo(novo, Some("antedeguemon".to_owned())));
    let esperada = impressao_do_meu_servidor_em(&hospedagens, &home, &alvo);
    assert_eq!(esperada.as_deref(), Some(do_novo.as_str()));
    let conexao = entrar(&home, &alvo, esperada).await.unwrap_or_else(|erro| {
        panic!("o dono continua trancado fora do próprio servidor: {erro:?}")
    });
    assert_eq!(
        conexao.impressao_do_servidor().as_deref(),
        Some(do_novo.as_str())
    );
    conexao.disconnect();
    assert_eq!(
        fixado(&home, &alvo).as_deref(),
        Some(do_novo.as_str()),
        "o pino de {alvo} não passou a ser o do servidor que esta janela hospeda"
    );

    if let Some(guardado) = hospedagens.guardado.take() {
        guardado.hospedagem.encerrar().await;
    }
}

/// **Um servidor de outra pessoa com a chave trocada continua recusado.** Só
/// um endereço desta máquina, na porta do guardado desta janela, recebe a
/// impressão dele; o pino de qualquer outro alvo não se mexe.
#[tokio::test(flavor = "multi_thread")]
async fn a_chave_trocada_de_um_servidor_de_fora_continua_alarme() {
    let pasta = tempfile::tempdir().expect("pasta");
    let home = pasta.path().to_str().expect("utf-8").to_owned();
    let dono = seele_ffi::impressao_desta_maquina(&home).expect("a chave desta máquina");
    let guardado = subir(0, pasta.path().join("casa.db"), "casa", &dono).await;
    let porta = guardado.endereco().port();
    let hospedagens = Hospedagens {
        guardado: Some(Hospedado::novo(guardado, None)),
        pessoal: None,
    };

    const VELHA: &str = "6b956b956b956b956b956b956b956b956b956b956b956b956b956b956b956b95";
    let outra_porta = if porta == u16::MAX {
        porta - 1
    } else {
        porta + 1
    };
    for alvo in [
        format!("192.168.0.7:{porta}"),
        format!("203.0.113.7:{porta}"),
        format!("casa.exemplo:{porta}"),
        format!("127.0.0.1:{outra_porta}"),
    ] {
        let chave = seele_ffi::chave_do_servidor(&alvo).expect("a chave do alvo");
        seele_core::FilePinStore::open(pasta.path().join("pins"))
            .expect("a loja de pinos")
            .pin(&chave, VELHA.to_owned());
        assert_eq!(
            impressao_do_meu_servidor_em(&hospedagens, &home, &alvo),
            None,
            "{alvo} recebeu a impressão do servidor desta janela"
        );
        assert_eq!(
            fixado(&home, &chave).as_deref(),
            Some(VELHA),
            "o pino de {alvo} mudou: a chave trocada dele deixaria de ser alarme"
        );
    }

    if let Some(guardado) = hospedagens.guardado {
        guardado.hospedagem.encerrar().await;
    }
}

/// **A ligação no `connect`.** Os testes acima chamam
/// [`impressao_do_meu_servidor_em`] direto; este prende que o `connect` da
/// janela a consulta com as hospedagens da sessão, a casa e o alvo, que ela
/// vence a impressão de antes, e que é essa a esperada que vai à FFI. Sem a
/// chamada, o dono volta a ficar trancado fora, e nenhum teste acima diria.
///
/// Olha o corpo sem espaço e sem as linhas de comentário, com as agulhas
/// montadas por `concat!`.
#[test]
fn o_connect_confere_o_meu_servidor_pela_hospedagem_desta_janela() {
    let fonte = fonte_sem_comentarios();
    let corpo: String = corpo_de(&fonte, concat!("async fn ", "connect<R"))
        .chars()
        .filter(|letra| !letra.is_whitespace())
        .collect();
    let consulta = concat!(
        "impressao_do_meu_servidor_em(&hospedagens,&home,&server))",
        ".or(conferida);"
    );
    let ida = concat!("expected_fingerprint:", "conferida,");
    let (antes, depois) = corpo.split_once(consulta).unwrap_or_else(|| {
        panic!(
            "o `connect` deixou de consultar `impressao_do_meu_servidor_em` com as hospedagens \
             da sessão, ou ela deixou de vencer a impressão de antes: o dono volta a ser \
             recusado no próprio servidor quando a porta foi de outro"
        )
    });
    assert!(
        antes.contains(concat!("session", ".hospedagens")) && depois.contains(ida),
        "o `connect` não leva à FFI a impressão do servidor que esta janela hospeda"
    );
}
