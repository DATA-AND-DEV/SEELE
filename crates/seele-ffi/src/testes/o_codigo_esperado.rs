//! O ATENDER (tarefa 27 da F7) entra na própria sala conferindo o próprio
//! código, e não uma impressão: a conferência é a do `ConfereCodigo` do
//! núcleo, e é este campo do `ConnectConfig` que a escolhe.

use super::{
    alvo_do_codigo_do_servidor, build_destino, codigo_do_alvo, codigo_do_servidor_do_alvo,
    impressao_a_guardar, impressao_do_codigo_a_guardar, modelo_do_codigo_do_servidor, quarto_de,
    ConnectConfig, Trust,
};
use seele_core::enlace::Esperada;
use seele_core::{Codigo, CodigoDoServidor};

fn codigo() -> Codigo {
    Codigo::da_chave(&[7; 32])
}

fn config(impressao: Option<String>, codigo: Option<Codigo>) -> ConnectConfig {
    ConnectConfig {
        server: "127.0.0.1:8385".into(),
        alternate_servers: Vec::new(),
        nickname: "pessoa".into(),
        home: String::new(),
        join_secret: None,
        expected_fingerprint: impressao,
        codigo_esperado: codigo,
        bilhete: None,
        audio: false,
        capture_device: None,
        playback_device: None,
        relays: None,
    }
}

fn esperada(config: &ConnectConfig) -> Option<Esperada> {
    build_destino(
        config,
        "127.0.0.1:8385".parse().unwrap(),
        "localhost",
        "127.0.0.1:8385",
        "127.0.0.1:8385",
    )
    .esperada
}

#[test]
fn o_codigo_esperado_vira_a_esperada_de_cada_destino() {
    assert_eq!(
        esperada(&config(None, Some(codigo()))),
        Some(Esperada::Codigo(codigo())),
        "o ATENDER entraria na própria sala sem conferir quem atende"
    );
}

#[test]
fn com_o_codigo_e_a_impressao_vale_o_codigo() {
    assert_eq!(
        esperada(&config(Some("ab".repeat(32)), Some(codigo()))),
        Some(Esperada::Codigo(codigo()))
    );
}

#[test]
fn sem_o_codigo_a_impressao_segue_como_era() {
    assert_eq!(
        esperada(&config(Some("ab".repeat(32)), None)),
        Some(Esperada::Certificado("ab".repeat(32)))
    );
    assert_eq!(esperada(&config(None, None)), None);
}

/// O quarto é perguntado pela impressão que a conexão confere. Com o
/// código valendo, não há impressão conferida, e um quarto perguntado por
/// ela apontaria um servidor que o TLS não aceita.
#[test]
fn o_quarto_so_e_perguntado_pela_impressao_que_a_conexao_confere() {
    assert!(quarto_de(&config(Some("ab".repeat(32)), None), "127.0.0.1:8385").is_some());
    assert!(
        quarto_de(
            &config(Some("ab".repeat(32)), Some(codigo())),
            "127.0.0.1:8385"
        )
        .is_none(),
        "com o código valendo, o quarto seria perguntado por uma impressão que ninguém confere"
    );
    assert!(quarto_de(&config(None, None), "127.0.0.1:8385").is_none());
}

/// O `Debug` é escrito à mão: um campo novo que ele esquecesse sumiria do
/// `seele.log` de quem investiga uma recusa.
#[test]
fn o_debug_mostra_o_codigo_esperado() {
    let impresso = format!("{:?}", config(None, Some(codigo())));
    assert!(
        impresso.contains(&format!("codigo_esperado: Some({:?})", codigo())),
        "o `Debug` de `ConnectConfig` não mostra o código esperado:\n{impresso}"
    );
}

/// O exemplo dos vetores do `seele-proto`: a impressão e o código dela.
const FP: &str = "3cbcfb0212da738f89c156de86eb280adee30fd6b907523b898fedcb2b1de5b9";

fn do_servidor() -> CodigoDoServidor {
    CodigoDoServidor::da_impressao_hex(FP).expect("o vetor é uma impressão")
}

/// **O alvo `#CÓDIGO`** (ADR 0069): ele se basta sozinho, volta ao mesmo
/// código, e não se confunde com o `@CÓDIGO` de uma pessoa nem com um
/// endereço.
#[test]
fn o_alvo_do_codigo_do_servidor_vai_e_volta() {
    let alvo = alvo_do_codigo_do_servidor(&do_servidor());
    assert_eq!(alvo, "#7JYFP-0GJV9-SRZ2E-1AVFY");
    assert_eq!(codigo_do_servidor_do_alvo(&alvo), Some(do_servidor()));
    assert_eq!(
        codigo_do_servidor_do_alvo(" #7jyfp0gjv9srz2e1avfy "),
        Some(do_servidor())
    );
    assert_eq!(
        codigo_do_alvo(&alvo),
        None,
        "o alvo de um servidor virou ligação"
    );
    for outro in [
        "7JYFP-0GJV9-SRZ2E-1AVFY",
        "#7JYFP-0GJV9-SRZ2E-1AVFZ",
        "@CSM7-NBFR-CAYQ-EV4Y",
        "127.0.0.1:8383",
    ] {
        assert_eq!(codigo_do_servidor_do_alvo(outro), None, "{outro}");
    }
}

/// **A primeira entrada confere o código; a volta, a impressão inteira.** A
/// impressão que a lista guardou vem em `expected_fingerprint`, e só vale se
/// o código a confere.
#[test]
fn o_modelo_do_codigo_do_servidor_confere_o_codigo_e_depois_a_impressao_inteira() {
    let primeira = modelo_do_codigo_do_servidor(&config(None, None), do_servidor());
    assert_eq!(
        primeira.esperada,
        Some(Esperada::CodigoDoServidor(do_servidor()))
    );
    assert_eq!(primeira.chave_do_pin, "#7JYFP-0GJV9-SRZ2E-1AVFY");
    assert!(!primeira.o_pino_prova_o_servidor);

    let volta =
        modelo_do_codigo_do_servidor(&config(Some(FP.to_ascii_uppercase()), None), do_servidor());
    assert_eq!(volta.esperada, Some(Esperada::Certificado(FP.to_owned())));
    assert_eq!(volta.chave_do_pin, primeira.chave_do_pin);

    // Uma impressão de outro servidor não passa por cima do código.
    let outra = modelo_do_codigo_do_servidor(&config(Some("ab".repeat(32)), None), do_servidor());
    assert_eq!(
        outra.esperada,
        Some(Esperada::CodigoDoServidor(do_servidor()))
    );
}

/// **O sim aos MODs dado pela casca é achado pela conexão** (revisão do B1):
/// a casca grava pelo alvo `#CÓDIGO` (`mods::aceitar`, pela `chave_do_servidor`),
/// e a conexão lê pela chave do modelo. Antes, o `separar` punha `:8383` no
/// fim de um e não do outro, e o sim nunca era achado.
#[test]
fn o_aceite_de_mods_do_alvo_do_codigo_e_achado_pela_conexao() {
    let pasta =
        std::env::temp_dir().join(format!("seele-ffi-aceite-do-codigo-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&pasta);
    std::fs::create_dir_all(&pasta).expect("a pasta de teste");
    let home = pasta.display().to_string();
    let alvo = alvo_do_codigo_do_servidor(&do_servidor());
    assert_eq!(
        super::chave_do_servidor(&alvo).as_deref(),
        Some(alvo.as_str())
    );
    assert_eq!(
        super::chave_do_servidor(" #7jyfp0gjv9srz2e1avfy ").as_deref(),
        Some(alvo.as_str()),
        "o código escrito de outro jeito virou outra chave"
    );
    // Um conjunto é um hash de conteúdo: outro texto não fica no arquivo.
    let conjunto = "a1".repeat(32);
    crate::mods::aceitar(&home, &alvo, &conjunto).expect("o aceite grava");
    let mut cfg = config(None, None);
    cfg.home = home.clone();
    let modelo = modelo_do_codigo_do_servidor(&cfg, do_servidor());
    assert_eq!(modelo.aceito.as_deref(), Some(conjunto.as_str()));
    assert_eq!(
        crate::mods::aceite_de(&home, &alvo).as_deref(),
        Some(conjunto.as_str())
    );
    let _ = std::fs::remove_dir_all(&pasta);
}

/// **Uma impressão guardada que o código recusa não é regravada** (revisão do
/// B1): num `Known` pelo pino, a lista guardaria de novo a ruim, e nunca se
/// curaria. Vai a que o DTLS mostrou, que o código confere.
#[test]
fn a_impressao_que_o_codigo_recusa_nao_volta_para_a_lista() {
    let alvo = alvo_do_codigo_do_servidor(&do_servidor());
    let ruim = "ab".repeat(32);
    let aceita = impressao_a_guardar(&Trust::Known, None, Some(&ruim));
    assert_eq!(
        aceita.as_deref(),
        Some(ruim.as_str()),
        "a regra geral não muda"
    );
    assert_eq!(
        impressao_do_codigo_a_guardar(&alvo, aceita.clone(), Some(FP)).as_deref(),
        Some(FP),
        "a lista ficaria com a impressão que o código recusa"
    );
    assert_eq!(
        impressao_do_codigo_a_guardar(&alvo, aceita.clone(), None),
        None
    );
    assert_eq!(
        impressao_do_codigo_a_guardar(&alvo, aceita, Some(&"cd".repeat(32))),
        None,
        "a vista que o código recusa também não vai"
    );
    assert_eq!(
        impressao_do_codigo_a_guardar(&alvo, Some(FP.to_owned()), Some(&ruim)).as_deref(),
        Some(FP)
    );
    // Fora de um alvo `#CÓDIGO`, a de sempre.
    assert_eq!(
        impressao_do_codigo_a_guardar("casa:8383", Some(ruim.clone()), Some(FP)).as_deref(),
        Some(ruim.as_str())
    );
}

/// **O ponto da entrada pelo código** (revisão do B1): o padrão sempre, e
/// nenhum quando `$SEELE_ENCONTRO` o desliga. Um ponto trocado pela variável
/// não troca este, porque quem hospeda só tem link curto no ponto padrão.
#[test]
fn o_ponto_do_codigo_e_o_padrao_e_a_variavel_so_o_desliga() {
    use seele_core::encontro::{ponto_do_codigo_do_servidor_com, PONTO_PADRAO};
    for desligado in ["nao", "NAO", "", "  "] {
        assert_eq!(
            ponto_do_codigo_do_servidor_com(Some(desligado)),
            None,
            "{desligado:?}"
        );
    }
    assert_eq!(
        ponto_do_codigo_do_servidor_com(None).as_deref(),
        Some(PONTO_PADRAO)
    );
    assert_eq!(
        ponto_do_codigo_do_servidor_com(Some("10.0.0.1:8384")).as_deref(),
        Some(PONTO_PADRAO),
        "um ponto escolhido pela variável trocou o ponto do código"
    );
}
