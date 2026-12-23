//! O registro local de cada chamada: a rotação das 20, o formato de cada
//! linha, o que nunca entra, e o comando do COPIAR DIAGNÓSTICO.
#![allow(
    clippy::indexing_slicing,
    reason = "um `Value` lido por chave e uma lista lida por posição; num teste, o pânico é o relatório"
)]

use super::*;
use seele_ffi::amostra_da_voz::{AmostraDaVoz, FonteDaVoz, ParDaVoz};
use std::collections::BTreeSet;

fn fonte(ssrc: u32, lugares: u64, faltaram: u64) -> FonteDaVoz {
    FonteDaVoz {
        ssrc,
        lugares,
        faltaram,
        ocultados: faltaram,
        jitter_ms: 4.0,
        profundidade_ms: 60.0,
        alvo_ms: 40.0,
        lacunas: 0,
        travadas: 0,
        maior_travada_ms: 0.0,
        recuperados_por_fec: None,
    }
}

fn amostra(fontes: Vec<FonteDaVoz>) -> AmostraDaVoz {
    AmostraDaVoz {
        rtt_ms: Some(42.0),
        bitrate_bps: 48_000,
        perda_na_subida: Some(0.01),
        reconectando: false,
        caminho: Some("FuroDeNat"),
        par: Some(ParDaVoz {
            endereco: "203.0.113.7:8383".parse().expect("um endereço"),
            fora_dos_discados: false,
            relay: None,
        }),
        ponte: None,
        pela_nuvem: false,
        entrada: Some("Microfone USB".into()),
        saida: Some("Fones".into()),
        fontes,
    }
}

fn json(linha: &Linha) -> serde_json::Value {
    serde_json::from_str(&linha.texto()).expect("toda linha é um JSON")
}

// ------------------------------------------------------------------ rotação

#[test]
fn ficam_so_as_ultimas_vinte() {
    let pasta = tempfile::tempdir().expect("pasta");
    // 25 chamadas antigas, e um arquivo que não é registro.
    for inicio in 1..=25_u64 {
        std::fs::write(
            pasta.path().join(format!("chamada-{inicio:015}-1.jsonl")),
            format!("{inicio}\n"),
        )
        .expect("escrever");
    }
    std::fs::write(pasta.path().join("outra-coisa.txt"), "fica").expect("escrever");

    let nova = Arquivo::abrir(pasta.path(), 100, 7).expect("abrir");
    let registros = registros_em(pasta.path());
    assert_eq!(registros.len(), GUARDADAS, "com a nova, ficam {GUARDADAS}");
    assert_eq!(registros.last().map(PathBuf::as_path), Some(nova.caminho()));
    // As que ficaram são as mais novas: a 7 em diante, mais a nova.
    let primeira = registros[0]
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("");
    assert_eq!(primeira, format!("chamada-{:015}-1.jsonl", 7));
    assert!(
        pasta.path().join("outra-coisa.txt").exists(),
        "a rotação só apaga registros"
    );
}

#[test]
fn a_ordem_do_nome_e_a_ordem_do_tempo() {
    let pasta = tempfile::tempdir().expect("pasta");
    // 9 dígitos contra 13: sem os zeros à esquerda, a ordem de texto erraria.
    let mut velho = Arquivo::abrir(pasta.path(), 999_999_999, 1).expect("abrir");
    velho
        .escrever(&[Chamada::fim(0, "velho")])
        .expect("escrever");
    let mut novo = Arquivo::abrir(pasta.path(), 1_796_170_228_489, 2).expect("abrir");
    novo.escrever(&[Chamada::fim(0, "novo")]).expect("escrever");
    let texto = ultimo_registro_em(pasta.path()).expect("um registro");
    assert!(texto.contains("\"novo\""), "{texto}");
}

// ------------------------------------------------------------------ formato

#[test]
fn o_cabecalho_diz_versoes_papel_aparelhos_e_caminho() {
    let (_, cabecalho) = Chamada::comecar(&amostra(vec![]), Papel::QuemLiga, 1234);
    let valor = json(&cabecalho);
    assert_eq!(valor["tipo"], "cabecalho");
    assert_eq!(valor["formato"], 1);
    assert_eq!(valor["app"], env!("CARGO_PKG_VERSION"));
    assert_eq!(valor["protocolo"], seele_ffi::PROTOCOL_VERSION);
    assert_eq!(valor["so"], std::env::consts::OS);
    assert_eq!(valor["inicio_unix_ms"], 1234);
    assert_eq!(valor["papel"], "quem_liga");
    assert_eq!(valor["entrada"], "Microfone USB");
    assert_eq!(valor["saida"], "Fones");
    assert_eq!(valor["caminho"]["como"], "furo_pelo_ponto");
    assert_eq!(valor["caminho"]["familia"], "ipv4");
    assert_eq!(valor["caminho"]["candidato"], "srflx");
    assert_eq!(valor["caminho"]["endereco"], "203.0.113.7:8383");
}

#[test]
fn o_tipo_do_candidato_sai_do_endereco_e_dos_discados() {
    let com = |endereco: &str, fora: bool, caminho: &'static str| {
        let mut a = amostra(vec![]);
        a.caminho = Some(caminho);
        a.par = Some(ParDaVoz {
            endereco: endereco.parse().expect("endereço"),
            fora_dos_discados: fora,
            relay: None,
        });
        CaminhoGravado::da(&a)
    };
    let local = com("192.168.0.20:8383", false, "RedeLocal");
    assert_eq!(
        (local.como, local.familia, local.candidato),
        (Some("rede_local"), Some("ipv4"), Some("host"))
    );
    let v6 = com("[2001:db8::1]:8383", false, "Ipv6Direto");
    assert_eq!(
        (v6.como, v6.familia, v6.candidato),
        (Some("ipv6"), Some("ipv6"), Some("host"))
    );
    // O IPv4 escrito como IPv6 de pilha dupla é IPv4.
    let mapeado = com("[::ffff:203.0.113.9]:8383", false, "EnderecoPublico");
    assert_eq!(
        (mapeado.como, mapeado.familia, mapeado.candidato),
        (Some("endereco_publico"), Some("ipv4"), Some("srflx"))
    );
    let refletido = com("198.51.100.4:61000", true, "FuroDeNat");
    assert_eq!(refletido.candidato, Some("prflx"));
    // Sem par, só o que a chegada disse.
    let mut sem_par = amostra(vec![]);
    sem_par.par = None;
    let sem = CaminhoGravado::da(&sem_par);
    assert_eq!(
        (sem.familia, sem.candidato, sem.endereco),
        (None, None, None)
    );
}

#[test]
fn pelo_relay_o_candidato_e_relay_e_o_como_diz_de_quem() {
    let pelo = |relay: &'static str, ponte: Option<&str>| {
        let mut a = amostra(vec![]);
        a.par = Some(ParDaVoz {
            endereco: "198.51.100.30:50000".parse().expect("endereço"),
            fora_dos_discados: false,
            relay: Some(relay),
        });
        a.ponte = ponte.map(str::to_owned);
        CaminhoGravado::da(&a)
    };
    let cloudflare = pelo("relay_cloudflare", None);
    assert_eq!(
        (cloudflare.como, cloudflare.candidato, cloudflare.ponte),
        (Some("relay_cloudflare"), Some("relay"), None)
    );
    let ponte = pelo("ponte", Some("Maria"));
    assert_eq!(
        (ponte.como, ponte.candidato, ponte.ponte.as_deref()),
        (Some("ponte"), Some("relay"), Some("Maria"))
    );
    let gravado = serde_json::to_value(&ponte).expect("json");
    assert_eq!(gravado["ponte"], "Maria");
    // Sem ponte, o campo nem aparece: o arquivo de antes continua igual.
    let direto = CaminhoGravado::da(&amostra(vec![]));
    assert!(serde_json::to_value(&direto)
        .expect("json")
        .get("ponte")
        .is_none());
}

#[test]
fn o_papel_sai_do_endereco_da_sessao() {
    assert_eq!(Papel::de("@ABCDE-FGHIJ", false), Papel::QuemLiga);
    assert_eq!(Papel::de("127.0.0.1:8385", true), Papel::Anfitriao);
    assert_eq!(Papel::de("seele.example:8383", false), Papel::Servidor);
}

#[test]
fn a_amostra_conta_o_ultimo_segundo_e_nao_o_acumulado() {
    let (mut chamada, _) = Chamada::comecar(&amostra(vec![]), Papel::Servidor, 0);
    // Primeiro segundo: 50 lugares, 10 faltaram (20%).
    let linhas = chamada.segundo(0, &amostra(vec![fonte(9, 50, 10)]));
    let primeira = json(linhas.last().expect("a amostra"));
    assert_eq!(primeira["tipo"], "amostra");
    assert_eq!(primeira["fontes"][0]["perda"], 0.2);
    // Segundo segundo: mais 50 lugares, 0 faltaram. O acumulado diria 10%.
    let linhas = chamada.segundo(1000, &amostra(vec![fonte(9, 100, 10)]));
    let segunda = json(linhas.last().expect("a amostra"));
    assert_eq!(segunda["t_ms"], 1000);
    assert_eq!(segunda["fontes"][0]["perda"], 0.0);
    assert_eq!(segunda["fontes"][0]["ocultados"], 0);
    assert_eq!(segunda["pior_perda"], 0.0);
    assert_eq!(segunda["rtt_ms"], 42.0);
    assert_eq!(segunda["perda_na_subida"], 0.01_f32);
    assert_eq!(segunda["bitrate_bps"], 48_000);
    assert_eq!(segunda["fontes"][0]["alvo_ms"], 40.0);
    assert_eq!(segunda["fontes"][0]["profundidade_ms"], 60.0);
    assert!(segunda["fontes"][0]["recuperados_por_fec"].is_null());
    // Um segundo sem lugar nenhum (ela calou) não é perda zero: é sem perda.
    let linhas = chamada.segundo(2000, &amostra(vec![fonte(9, 100, 10)]));
    let calada = json(linhas.last().expect("a amostra"));
    assert!(calada["fontes"][0]["perda"].is_null());
}

#[test]
fn um_buffer_novo_conta_do_zero_e_nao_da_negativo() {
    let (mut chamada, _) = Chamada::comecar(&amostra(vec![]), Papel::Servidor, 0);
    let _ = chamada.segundo(0, &amostra(vec![fonte(9, 500, 50)]));
    let linhas = chamada.segundo(1000, &amostra(vec![fonte(9, 50, 5)]));
    let valor = json(linhas.last().expect("a amostra"));
    assert_eq!(valor["fontes"][0]["perda"], 0.1);
    assert_eq!(valor["fontes"][0]["ocultados"], 5);
}

#[test]
fn os_eventos_saem_do_que_mudou() {
    let (mut chamada, _) = Chamada::comecar(&amostra(vec![]), Papel::QuemLiga, 0);
    let _ = chamada.segundo(0, &amostra(vec![fonte(9, 50, 0)]));

    // Uma travada no segundo, uma queda, outro par e outro microfone.
    let mut com_travada = fonte(9, 100, 8);
    com_travada.travadas = 1;
    com_travada.maior_travada_ms = 180.0;
    com_travada.lacunas = 1;
    let mut agora = amostra(vec![com_travada]);
    agora.reconectando = true;
    agora.par = Some(ParDaVoz {
        endereco: "198.51.100.4:61000".parse().expect("endereço"),
        fora_dos_discados: true,
        relay: None,
    });
    agora.entrada = Some("Microfone do notebook".into());
    let linhas: Vec<serde_json::Value> = chamada.segundo(1000, &agora).iter().map(json).collect();
    let eventos: Vec<&str> = linhas
        .iter()
        .filter(|l| l["tipo"] == "evento")
        .filter_map(|l| l["evento"].as_str())
        .collect();
    assert_eq!(
        eventos,
        ["queda", "troca_de_caminho", "troca_de_aparelho", "travada"]
    );
    let troca = linhas
        .iter()
        .find(|l| l["evento"] == "troca_de_caminho")
        .expect("a troca");
    assert_eq!(troca["de"]["endereco"], "203.0.113.7:8383");
    assert_eq!(troca["para"]["candidato"], "prflx");
    let travada = linhas
        .iter()
        .find(|l| l["evento"] == "travada")
        .expect("a travada");
    assert_eq!(
        (travada["ssrc"].as_u64(), travada["quantas"].as_u64()),
        (Some(9), Some(1))
    );
    assert_eq!(travada["maior_ms"], 180.0);
    assert_eq!(travada["t_ms"], 1000);
    let amostra_do_segundo = linhas.last().expect("a amostra");
    assert_eq!(amostra_do_segundo["fontes"][0]["lacunas"], 1);

    // A volta da queda; nada mais mudou, nenhum outro evento.
    agora.reconectando = false;
    let linhas: Vec<serde_json::Value> = chamada.segundo(2000, &agora).iter().map(json).collect();
    let eventos: Vec<&str> = linhas.iter().filter_map(|l| l["evento"].as_str()).collect();
    assert_eq!(eventos, ["reconexao"]);

    let fim = json(&Chamada::fim(3000, "saiu_da_sala_de_voz"));
    assert_eq!(fim["tipo"], "evento");
    assert_eq!(fim["evento"], "fim");
    assert_eq!(fim["motivo"], "saiu_da_sala_de_voz");
}

#[test]
fn o_motivo_do_fim_e_o_nome_do_end_reason() {
    assert_eq!(motivo_do_fim(seele_ffi::EndReason::LinkLost), "LinkLost");
}

// ----------------------------------------------- o que nunca entra no arquivo

/// Todas as chaves de um JSON, em qualquer profundidade.
fn chaves(valor: &serde_json::Value, todas: &mut BTreeSet<String>) {
    match valor {
        serde_json::Value::Object(mapa) => {
            for (chave, filho) in mapa {
                todas.insert(chave.clone());
                chaves(filho, todas);
            }
        }
        serde_json::Value::Array(itens) => itens.iter().for_each(|item| chaves(item, todas)),
        _ => {}
    }
}

/// **A lista fechada do que entra.** Um campo novo em qualquer linha reprova
/// aqui, e quem o acrescenta tem de decidir, por escrito nesta lista, que ele
/// não carrega áudio, mensagem, anexo nem nome de pessoa.
#[test]
fn o_registro_nao_leva_conteudo() {
    let permitidas: BTreeSet<&str> = [
        // linha
        "tipo",
        "t_ms",
        "evento",
        // cabeçalho
        "formato",
        "app",
        "protocolo",
        "so",
        "arquitetura",
        "inicio_unix_ms",
        "papel",
        "entrada",
        "saida",
        "caminho",
        // caminho
        "como",
        "familia",
        "candidato",
        "endereco",
        // amostra
        "rtt_ms",
        "perda_na_subida",
        "bitrate_bps",
        "pior_perda",
        "fontes",
        // fonte
        "ssrc",
        "perda",
        "ocultados",
        "jitter_ms",
        "profundidade_ms",
        "alvo_ms",
        "lacunas",
        "travadas",
        "recuperados_por_fec",
        // eventos
        "quantas",
        "maior_ms",
        "de",
        "para",
        "motivo",
    ]
    .into_iter()
    .collect();

    let (mut chamada, cabecalho) = Chamada::comecar(&amostra(vec![]), Papel::QuemLiga, 0);
    let mut com_tudo = fonte(9, 50, 5);
    com_tudo.travadas = 1;
    com_tudo.recuperados_por_fec = Some(3);
    let mut agora = amostra(vec![com_tudo]);
    agora.reconectando = true;
    agora.entrada = Some("outro".into());
    agora.par = Some(ParDaVoz {
        endereco: "198.51.100.4:1".parse().expect("endereço"),
        fora_dos_discados: false,
        relay: None,
    });
    let mut linhas = vec![cabecalho];
    linhas.extend(chamada.segundo(1000, &agora));
    linhas.push(Chamada::fim(2000, "sessao_fechada"));

    let mut todas = BTreeSet::new();
    for linha in &linhas {
        chaves(&json(linha), &mut todas);
    }
    let estranhas: Vec<&String> = todas
        .iter()
        .filter(|chave| !permitidas.contains(chave.as_str()))
        .collect();
    assert!(
        estranhas.is_empty(),
        "campos fora da lista do registro: {estranhas:?}"
    );
    // E as cinco formas de evento, com o cabeçalho e a amostra, passaram por aqui.
    for esperado in [
        "queda",
        "troca_de_caminho",
        "troca_de_aparelho",
        "travada",
        "fim",
    ] {
        assert!(
            linhas.iter().any(|l| json(l)["evento"] == esperado),
            "o evento {esperado} não foi exercitado"
        );
    }
}

// ------------------------------------------------------- COPIAR DIAGNÓSTICO

#[test]
fn sem_chamada_nenhuma_nao_ha_o_que_copiar() {
    let pasta = tempfile::tempdir().expect("pasta");
    assert_eq!(ultimo_registro_em(pasta.path()), None);
    assert_eq!(ultimo_registro_em(&pasta.path().join("nao-existe")), None);
}

/// O comando de verdade, pelo app falso, na casa temporária do módulo vizinho:
/// devolve o arquivo inteiro da chamada mais nova, e só ele.
#[test]
fn o_comando_copia_a_ultima_chamada() {
    let _vez = crate::a_entrada_velha_que_chega_tarde::vez();
    let app = crate::a_entrada_velha_que_chega_tarde::app();
    let pasta = PathBuf::from(crate::config_dir(app)).join(PASTA);
    let _ = std::fs::remove_dir_all(&pasta);

    assert_eq!(crate::diagnostico_da_ultima_chamada(app.clone()), None);

    let (mut chamada, cabecalho) = Chamada::comecar(&amostra(vec![]), Papel::QuemLiga, 10);
    let mut velha = Arquivo::abrir(&pasta, 10, 1).expect("abrir");
    velha.escrever(&[cabecalho]).expect("escrever");
    let (_, cabecalho) = Chamada::comecar(&amostra(vec![]), Papel::Anfitriao, 20);
    let mut nova = Arquivo::abrir(&pasta, 20, 2).expect("abrir");
    let mut linhas = vec![cabecalho];
    linhas.extend(chamada.segundo(0, &amostra(vec![fonte(9, 50, 0)])));
    linhas.push(Chamada::fim(1000, "saiu_da_sala_de_voz"));
    nova.escrever(&linhas).expect("escrever");

    let texto = crate::diagnostico_da_ultima_chamada(app.clone()).expect("o texto da última");
    let lidas: Vec<serde_json::Value> = texto
        .lines()
        .map(|linha| serde_json::from_str(linha).expect("JSON Lines"))
        .collect();
    assert_eq!(lidas.len(), 3);
    assert_eq!(lidas[0]["papel"], "anfitriao", "a mais nova, não a velha");
    assert_eq!(lidas[2]["motivo"], "saiu_da_sala_de_voz");
    let _ = std::fs::remove_dir_all(&pasta);
}

// ------------------------------------------------------------- o vigia, vivo

/// **O vigia numa sessão de voz de verdade**: um servidor em processo, o
/// `connect` da casca com áudio (o aparelho de mentira, nunca o microfone),
/// sentar numa sala, duas voltas do vigia e o `disconnect`. O arquivo tem o
/// cabeçalho com o papel e o caminho, as amostras com o ida-e-volta, e o fim.
#[test]
fn o_vigia_grava_uma_sessao_de_voz_de_verdade() {
    use seele_audio::device::mentira;
    use tauri::Manager as _;
    const APARELHO: &str = "app-registro-de-chamada";
    let _vez = crate::a_entrada_velha_que_chega_tarde::vez();
    crate::a_entrada_velha_que_chega_tarde::runtime().block_on(async {
        let app = crate::a_entrada_velha_que_chega_tarde::app();
        let session = app.state::<crate::Session>();
        let casa = PathBuf::from(crate::config_dir(app));
        {
            let mut preferencias =
                seele_ffi::preferences::Preferences::open(casa.join("preferences"))
                    .expect("as preferências");
            preferencias
                .set_capture(Some(&mentira::id(APARELHO)))
                .expect("o microfone de mentira");
            preferencias
                .set_playback(Some(&mentira::id(APARELHO)))
                .expect("a saída de mentira");
        }
        let pasta = casa.join(PASTA);
        let _ = std::fs::remove_dir_all(&pasta);

        let (_, alvo, _servidor) = {
            let config = seele_server::ServerConfig {
                name: "Casa".into(),
                listen: std::net::SocketAddr::from(([127, 0, 0, 1], 0)),
                database: seele_server::persistence::Location::Memory,
                ..seele_server::ServerConfig::default()
            };
            let daemon = std::sync::Arc::new(
                seele_server::Daemon::bind(config)
                    .await
                    .expect("o servidor não subiu"),
            );
            let alvo = daemon.local_addr().expect("o endereço");
            let servindo = std::sync::Arc::clone(&daemon);
            tokio::spawn(async move {
                let _ = servindo.run().await;
            });
            ((), alvo, daemon)
        };
        let entrada = tokio::time::timeout(
            Duration::from_secs(20),
            crate::connect(
                app.clone(),
                app.state::<crate::Session>(),
                alvo.to_string(),
                "dona".to_owned(),
                true,
                None,
                None,
                None,
            ),
        )
        .await
        .expect("o `connect` não voltou")
        .unwrap_or_else(|falha| panic!("o `connect` não entrou: {falha:?}"));
        let carimbo = crate::sessoes::CarimboDaJanela::da(&entrada);

        // Fora da sala de voz: nada a gravar.
        let mut vivas = HashMap::new();
        volta(app, &mut vivas);
        assert!(vivas.is_empty(), "sem voz aberta não há chamada");

        let sala = entrada.snapshot.voice_rooms[0].id;
        crate::entrar_na_sala_em(app, &session, carimbo, sala, None)
            .await
            .expect("sentar");
        let prazo = Instant::now() + Duration::from_secs(20);
        while mentira::contagem(APARELHO).abertos != 1 {
            assert!(Instant::now() < prazo, "o aparelho de mentira não abriu");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        volta(app, &mut vivas);
        assert_eq!(vivas.len(), 1, "a voz abriu e a chamada não começou");
        tokio::time::sleep(Duration::from_millis(1100)).await;
        volta(app, &mut vivas);

        crate::disconnect(app.clone(), app.state::<crate::Session>(), carimbo)
            .await
            .expect("o `disconnect` nunca falha");
        volta(app, &mut vivas);
        assert!(vivas.is_empty(), "a sessão saiu e a gravação ficou aberta");

        let texto = ultimo_registro_em(&pasta).expect("o registro da chamada");
        let linhas: Vec<serde_json::Value> = texto
            .lines()
            .map(|linha| serde_json::from_str(linha).expect("JSON Lines"))
            .collect();
        assert_eq!(linhas[0]["tipo"], "cabecalho", "{texto}");
        assert_eq!(linhas[0]["papel"], "servidor");
        assert_eq!(linhas[0]["caminho"]["familia"], "ipv4", "{texto}");
        assert_eq!(linhas[0]["caminho"]["candidato"], "host", "{texto}");
        assert_eq!(
            linhas[0]["caminho"]["endereco"],
            alvo.to_string(),
            "{texto}"
        );
        let amostras = linhas.iter().filter(|l| l["tipo"] == "amostra").count();
        assert!(
            amostras >= 2,
            "duas voltas com voz, {amostras} amostras: {texto}"
        );
        let ultima = linhas.last().expect("uma linha");
        assert_eq!(ultima["evento"], "fim", "{texto}");
        assert_eq!(ultima["motivo"], "sessao_fechada", "{texto}");
        let _ = std::fs::remove_dir_all(&pasta);
    });
}

/// O par que só fica conhecido depois do cabeçalho passa a valer calado: não
/// é uma troca de caminho (achado do teste do vigia, antes de a FFI gravar o
/// par já na chegada).
#[test]
fn o_par_que_chega_tarde_nao_e_troca() {
    let mut sem_par = amostra(vec![]);
    sem_par.par = None;
    let (mut chamada, _) = Chamada::comecar(&sem_par, Papel::Servidor, 0);
    let linhas = chamada.segundo(1000, &amostra(vec![]));
    assert!(
        linhas.iter().all(|l| json(l)["tipo"] == "amostra"),
        "um evento saiu do par que chegou tarde"
    );
    // E daí em diante uma troca de verdade é dita.
    let mut outro = amostra(vec![]);
    outro.par = Some(ParDaVoz {
        endereco: "198.51.100.4:1".parse().expect("endereço"),
        fora_dos_discados: false,
        relay: None,
    });
    let linhas = chamada.segundo(2000, &outro);
    assert!(linhas
        .iter()
        .any(|l| json(l)["evento"] == "troca_de_caminho"));
}

/// **A voz pela nuvem** (ADR 0075): o `como` é `nuvem`, sem par nem endereço
/// (que são do caminho até quem hospeda, e não da voz), e entrar e sair dela
/// são trocas de caminho.
#[test]
fn pela_nuvem_o_como_e_nuvem_e_entrar_e_sair_sao_trocas() {
    let mut na_nuvem = amostra(vec![]);
    na_nuvem.pela_nuvem = true;
    let gravado = CaminhoGravado::da(&na_nuvem);
    assert_eq!(
        (
            gravado.como,
            gravado.familia,
            gravado.candidato,
            gravado.endereco
        ),
        (Some("nuvem"), None, None, None)
    );

    let trocas = |linhas: Vec<Linha>| -> Vec<(serde_json::Value, serde_json::Value)> {
        linhas
            .iter()
            .map(json)
            .filter(|l| l["evento"] == "troca_de_caminho")
            .map(|l| (l["de"]["como"].clone(), l["para"]["como"].clone()))
            .collect()
    };
    let (mut chamada, _) = Chamada::comecar(&amostra(vec![]), Papel::QuemLiga, 0);
    assert_eq!(
        trocas(chamada.segundo(1000, &na_nuvem)),
        [("furo_pelo_ponto".into(), "nuvem".into())]
    );
    assert!(
        trocas(chamada.segundo(2000, &na_nuvem)).is_empty(),
        "a nuvem não é troca a cada segundo"
    );
    assert_eq!(
        trocas(chamada.segundo(3000, &amostra(vec![]))),
        [("nuvem".into(), "furo_pelo_ponto".into())]
    );
}
