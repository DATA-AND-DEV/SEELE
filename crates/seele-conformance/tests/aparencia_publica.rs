//! **A aparência pública, antes da primeira entrada** (ADR 0080), contra
//! `seeled` de verdade e um ponto de encontro de verdade.
//!
//! - o servidor **cego** da VPS, anunciado no ponto, mostra o nome, o ícone, o
//!   ícone animado e o banner a quem só tem o código, sem conta e sem ser o
//!   titular (a namorada do dono);
//! - o servidor **de casa**, alcançado pelo endereço guardado, chega à lista
//!   (o cache por hash) e o banner trocado chega na sondagem seguinte;
//! - o dono que **esconde** a aparência não mostra nada;
//! - quem atende com **outro certificado** não recebe pedido nenhum;
//! - um `seeled` **2.0.5** de verdade (`SEELE_SEELED_ANTIGO`, ignorado por
//!   padrão) diz que não conhece o pedido, e a lista não muda;
//! - o produtor da bancada `aparencia-publica.cjs` (`bancada_aparencia_publica`,
//!   ignorado por padrão) grava a lista de quem nunca entrou em três servidores
//!   antes e depois da sondagem, para a tela inicial de verdade desenhar.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "num teste, o pânico é o relatório"
)]

use std::net::{Ipv6Addr, SocketAddr};
use std::sync::Arc;
use std::time::Instant;

use seele_core::aparencia_publica::{
    sondar, trazer_aparencias_publicas, Agenda, Alvo, Guardados, Sondado,
};
use seele_core::conhecidos::{Conhecidos, ImagemGrande};
use seele_proto::codigo_do_servidor::CodigoDoServidor;
use seele_proto::encontro::Vizinhanca;
use seele_server::alcance::encontro::{abrir, Convocacao, Encontro, PeloServidor};
use seele_server::alcance::Escuta;
use seele_server::persistence::Location;
use seele_server::{Daemon, ServerConfig};

mod vaga;

const LOCAL: SocketAddr = SocketAddr::new(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), 0);

fn subir_o_ponto() -> SocketAddr {
    let ponto = seele_encontro::Ponto::abrir(LOCAL, Vizinhanca::TambemAqui).expect("o ponto");
    let endereco = ponto.endereco().expect("o endereço do ponto");
    std::thread::spawn(move || {
        let _ = ponto.servir();
    });
    endereco
}

/// Um `seeled` de verdade com banco e perfis numa pasta, cego ou não.
async fn subir(pasta: &std::path::Path, cego: bool, listen: SocketAddr) -> Arc<Daemon> {
    subir_com_nome(pasta, "esquiz0boys", cego, listen).await
}

/// O mesmo, com o nome da configuração dito por quem chama.
async fn subir_com_nome(
    pasta: &std::path::Path,
    nome: &str,
    cego: bool,
    listen: SocketAddr,
) -> Arc<Daemon> {
    let config = ServerConfig {
        name: nome.into(),
        listen,
        database: Location::File(pasta.join("seele.db")),
        cego,
        ..ServerConfig::default()
    };
    let daemon = Arc::new(Daemon::bind(config).await.expect("o seeled"));
    let rodando = Arc::clone(&daemon);
    tokio::spawn(async move { rodando.run().await });
    daemon
}

/// Registra no ponto como o `seeled --anunciar` (ADR 0079), com a impressão
/// dita (a do servidor, ou a de outro, para o impostor).
async fn anunciar(daemon: &Daemon, ponto: SocketAddr, impressao: &str) -> Encontro {
    let pelo = PeloServidor {
        ponta: daemon.ponta(),
        enc: daemon.mensagens_enc().expect("a caixa do ENC/3"),
    };
    let escuta = Escuta::nova(daemon.local_addr().unwrap().port(), daemon.pilha());
    let convocacao = Convocacao::para_servidor(pelo, impressao, escuta, ponto.to_string())
        .expect("a convocação");
    abrir(&convocacao).await.expect("o registro no ponto")
}

/// Um PNG que passa na conferência do ícone; `marca` muda o hash.
fn png(marca: u8) -> Vec<u8> {
    let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    bytes.extend_from_slice(&13_u32.to_be_bytes());
    bytes.extend_from_slice(b"IHDR");
    bytes.extend_from_slice(&64_u32.to_be_bytes());
    bytes.extend_from_slice(&64_u32.to_be_bytes());
    bytes.extend_from_slice(&[8, 6, 0, 0, 0, marca]);
    bytes
}

/// Um GIF (o tipo é pelos bytes), de `tamanho` bytes; `marca` muda o hash.
fn gif(tamanho: usize, marca: u8) -> Vec<u8> {
    let mut v = b"GIF89a".to_vec();
    v.resize(tamanho, marca);
    v
}

/// O dono põe o ícone, o ícone animado e o banner pelo painel.
async fn enfeitar(daemon: &Daemon, marca: u8) {
    let server = daemon.server();
    seele_server::perfis::imagens::icone_do_painel(server, png(marca), Some(&gif(4_000, marca)))
        .await
        .expect("o ícone do painel");
    seele_server::perfis::imagens::banner_do_painel(server, &gif(300_000, marca))
        .await
        .expect("o banner do painel");
}

fn codigo_de(daemon: &Daemon) -> CodigoDoServidor {
    CodigoDoServidor::da_impressao_hex(daemon.fingerprint()).unwrap()
}

fn sha(bytes: &[u8]) -> [u8; 32] {
    let mut soma = seele_proto::attachment::ContentDigest::new();
    soma.feed(bytes);
    soma.finish()
}

/// **O servidor cego da VPS, para quem só tem o código.** Sem conta, sem ser o
/// titular e sem entrar: o nome, o ícone, o ícone animado e o banner vêm pelo
/// `CHAMA` do ponto. Na segunda vez, com os hashes guardados, nenhum byte de
/// imagem viaja.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn o_servidor_cego_mostra_a_aparencia_a_quem_so_tem_o_codigo() {
    let _vaga = vaga::minha();
    let ponto = subir_o_ponto();
    let pasta = tempfile::tempdir().unwrap();
    let daemon = subir(
        pasta.path(),
        true,
        SocketAddr::from((Ipv6Addr::UNSPECIFIED, 0)),
    )
    .await;
    let _encontro = anunciar(&daemon, ponto, daemon.fingerprint()).await;
    enfeitar(&daemon, 1).await;

    let alvo = Alvo {
        enderecos: Vec::new(),
        impressao: None,
        codigo: Some(codigo_de(&daemon)),
        ponto: Some(ponto.to_string()),
    };
    let Sondado::Publica(trazida) = sondar(&alvo, Guardados::default()).await.unwrap() else {
        panic!("o servidor cego não mostrou a aparência");
    };
    assert_eq!(trazida.nome, "esquiz0boys");
    assert_eq!(trazida.icone, Some((sha(&png(1)), Some(png(1)))));
    let banner = trazida.banner.clone().expect("o banner");
    assert_eq!(banner.bytes, Some(gif(300_000, 1)), "os bytes do banner");
    let animado = trazida.icone_animado.clone().expect("o ícone animado");
    assert_eq!(
        animado.bytes,
        Some(gif(4_000, 1)),
        "os bytes do ícone animado"
    );

    // A segunda vez, com tudo guardado: só as referências.
    let guardados = Guardados {
        icone: Some(sha(&png(1))),
        banner: Some(sha(&gif(300_000, 1))),
        icone_animado: Some(sha(&gif(4_000, 1))),
    };
    let Sondado::Publica(de_novo) = sondar(&alvo, guardados).await.unwrap() else {
        panic!("a segunda sondagem não veio");
    };
    assert_eq!(
        de_novo.icone,
        Some((sha(&png(1)), None)),
        "o PNG guardado viajou"
    );
    assert_eq!(
        de_novo.banner.unwrap().bytes,
        None,
        "o banner guardado viajou"
    );
    assert_eq!(de_novo.icone_animado.unwrap().bytes, None);

    // Nenhuma pessoa nasceu no servidor: a sondagem não é entrada.
    let pessoas = rusqlite::Connection::open(pasta.path().join("seele.db"))
        .unwrap()
        .query_row("SELECT COUNT(*) FROM people", [], |l| l.get::<_, i64>(0))
        .unwrap();
    assert_eq!(pessoas, 0, "a sondagem criou conta no servidor");
    daemon.shutdown();
}

/// **O servidor de casa, pelo endereço guardado, e o cache na lista.** A
/// primeira rodada grava o nome, o ícone, o banner e o ícone animado nos
/// `conhecidos`; a mesma agenda não pergunta de novo antes do intervalo; o
/// banner trocado pelo dono chega na rodada seguinte, e o tirado sai.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn o_servidor_de_casa_chega_a_lista_e_o_banner_trocado_tambem() {
    let _vaga = vaga::minha();
    let pasta = tempfile::tempdir().unwrap();
    let daemon = subir(pasta.path(), false, LOCAL).await;
    enfeitar(&daemon, 2).await;
    let endereco = SocketAddr::from(([127, 0, 0, 1], daemon.local_addr().unwrap().port()));

    let caminho = pasta.path().join("conhecidos.tsv");
    {
        let mut lista = Conhecidos::abrir(caminho.clone()).unwrap();
        lista
            .registrar(&endereco.to_string(), "visita", None)
            .unwrap();
        lista
            .anotar_caminhos(&endereco.to_string(), &[], None, Some(daemon.fingerprint()))
            .unwrap();
    }
    let alvo = endereco.to_string();
    let agenda = Agenda::default();
    let mudaram = trazer_aparencias_publicas(&caminho, None, &agenda)
        .await
        .unwrap();
    assert_eq!(mudaram, vec![alvo.clone()]);
    let lista = Conhecidos::abrir(caminho.clone()).unwrap();
    let entrada = lista.buscar(&alvo).unwrap();
    assert_eq!(entrada.nome.as_deref(), Some("esquiz0boys"));
    assert_eq!(entrada.icone.as_deref(), Some(png(2).as_slice()));
    assert_eq!(
        lista.imagem(&alvo, ImagemGrande::Banner),
        Some(gif(300_000, 2))
    );
    assert_eq!(
        lista.imagem(&alvo, ImagemGrande::IconeAnimado),
        Some(gif(4_000, 2))
    );

    // A mesma agenda, logo em seguida: ninguém é perguntado.
    assert!(!agenda.na_vez(&alvo, Instant::now()));
    assert!(trazer_aparencias_publicas(&caminho, None, &agenda)
        .await
        .unwrap()
        .is_empty());

    // O dono troca o banner; a rodada seguinte (outra agenda: o intervalo
    // passou) o traz.
    seele_server::perfis::imagens::banner_do_painel(daemon.server(), &gif(200_000, 9))
        .await
        .unwrap();
    let mudaram = trazer_aparencias_publicas(&caminho, None, &Agenda::default())
        .await
        .unwrap();
    assert_eq!(mudaram, vec![alvo.clone()]);
    let lista = Conhecidos::abrir(caminho.clone()).unwrap();
    assert_eq!(
        lista.imagem(&alvo, ImagemGrande::Banner),
        Some(gif(200_000, 9))
    );
    assert_eq!(
        lista.imagem(&alvo, ImagemGrande::IconeAnimado),
        Some(gif(4_000, 2)),
        "o ícone animado que não mudou continuou"
    );

    // Sem mudança, nada muda.
    assert!(
        trazer_aparencias_publicas(&caminho, None, &Agenda::default())
            .await
            .unwrap()
            .is_empty()
    );

    // O dono tira o banner: sai do cartão.
    seele_server::perfis::imagens::tirar_banner(daemon.server())
        .await
        .unwrap();
    let mudaram = trazer_aparencias_publicas(&caminho, None, &Agenda::default())
        .await
        .unwrap();
    assert_eq!(mudaram, vec![alvo.clone()]);
    let lista = Conhecidos::abrir(caminho).unwrap();
    assert_eq!(lista.imagem(&alvo, ImagemGrande::Banner), None);
    daemon.shutdown();
}

/// **Um servidor que manda outra imagem que a citada** (o disco dele trocou os
/// bytes, ou ele mente): o mesmo tamanho, outro hash. O app não guarda; a
/// imagem que confere chega assim mesmo.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_imagem_que_nao_bate_com_o_hash_nao_entra_na_lista() {
    let _vaga = vaga::minha();
    let pasta = tempfile::tempdir().unwrap();
    let daemon = subir(pasta.path(), false, LOCAL).await;
    enfeitar(&daemon, 4).await;
    // O arquivo do banner, trocado no disco do servidor pelo mesmo tamanho.
    let nome: String = sha(&gif(300_000, 4))
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let mut pendentes = vec![pasta.path().to_path_buf()];
    let mut achado = None;
    while let Some(dir) = pendentes.pop() {
        for item in std::fs::read_dir(&dir).unwrap().flatten() {
            let caminho = item.path();
            if caminho.is_dir() {
                pendentes.push(caminho);
            } else if caminho
                .file_name()
                .is_some_and(|n| n.to_string_lossy() == nome)
            {
                achado = Some(caminho);
            }
        }
    }
    let arquivo = achado.expect("o arquivo do banner no disco do servidor");
    std::fs::write(&arquivo, gif(300_000, 5)).unwrap();

    let endereco = SocketAddr::from(([127, 0, 0, 1], daemon.local_addr().unwrap().port()));
    let alvo = Alvo {
        enderecos: vec![endereco],
        impressao: Some(daemon.fingerprint().to_owned()),
        codigo: None,
        ponto: None,
    };
    let Sondado::Publica(trazida) = sondar(&alvo, Guardados::default()).await.unwrap() else {
        panic!("a aparência não veio");
    };
    assert_eq!(
        trazida.banner.expect("a referência do banner").bytes,
        None,
        "os bytes que não batem com o hash foram aceitos"
    );
    assert_eq!(
        trazida.icone_animado.expect("o ícone animado").bytes,
        Some(gif(4_000, 4)),
        "a imagem que confere devia chegar"
    );
    daemon.shutdown();
}

/// **O dono escondeu**: a resposta não traz nada, e a lista fica como estava.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn o_dono_que_esconde_nao_mostra_nada() {
    let _vaga = vaga::minha();
    let pasta = tempfile::tempdir().unwrap();
    let daemon = subir(pasta.path(), false, LOCAL).await;
    enfeitar(&daemon, 3).await;
    {
        let db = daemon.server().persistence.lock().await;
        seele_server::persistence::aparencia::definir_aparencia_publica(&db, false).unwrap();
    }
    let endereco = SocketAddr::from(([127, 0, 0, 1], daemon.local_addr().unwrap().port()));
    let alvo = Alvo {
        enderecos: vec![endereco],
        impressao: Some(daemon.fingerprint().to_owned()),
        codigo: None,
        ponto: None,
    };
    assert_eq!(
        sondar(&alvo, Guardados::default()).await.unwrap(),
        Sondado::Escondida
    );
    daemon.shutdown();
}

/// **Outro certificado não recebe pedido.** Quem atende no endereço com uma
/// impressão diferente da guardada é deixado antes do `ctl`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn quem_atende_com_outro_certificado_nao_recebe_pedido() {
    let _vaga = vaga::minha();
    let pasta = tempfile::tempdir().unwrap();
    let daemon = subir(pasta.path(), false, LOCAL).await;
    enfeitar(&daemon, 4).await;
    let endereco = SocketAddr::from(([127, 0, 0, 1], daemon.local_addr().unwrap().port()));
    let outra = "3cbcfb0212da738f89c156de86eb280adee30fd6b907523b898fedcb2b1de5b9";
    let alvo = Alvo {
        enderecos: vec![endereco],
        impressao: Some(outra.to_owned()),
        codigo: None,
        ponto: None,
    };
    assert_eq!(
        sondar(&alvo, Guardados::default()).await,
        Err(seele_core::aparencia_publica::FalhaDaSondagem::OutroServidor)
    );
    let pelo_codigo = Alvo {
        impressao: None,
        codigo: Some(CodigoDoServidor::da_impressao_hex(outra).unwrap()),
        ..alvo
    };
    assert_eq!(
        sondar(&pelo_codigo, Guardados::default()).await,
        Err(seele_core::aparencia_publica::FalhaDaSondagem::OutroServidor)
    );
    daemon.shutdown();
}

/// **Um `seeled` 2.0.5 de verdade** (o binário em `SEELE_SEELED_ANTIGO`):
/// recusa o pedido que não conhece, a sondagem diz [`Sondado::Antigo`], e a
/// lista não muda. Ignorado por padrão: precisa do binário antigo.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "precisa de SEELE_SEELED_ANTIGO apontando para um seeled 2.0.4–2.0.6"]
async fn um_servidor_antigo_diz_que_nao_conhece_e_nada_muda() {
    let _vaga = vaga::minha();
    let binario = std::env::var("SEELE_SEELED_ANTIGO").expect("SEELE_SEELED_ANTIGO");
    let pasta = tempfile::tempdir().unwrap();
    let porta = {
        let s = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        s.local_addr().unwrap().port()
    };
    let mut filho = std::process::Command::new(&binario)
        .arg(format!("127.0.0.1:{porta}"))
        .current_dir(pasta.path())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("o seeled antigo");
    let impressao = {
        use std::io::BufRead;
        let saida = std::io::BufReader::new(filho.stdout.take().unwrap());
        saida
            .lines()
            .map_while(Result::ok)
            .find_map(|linha| {
                linha
                    .strip_prefix("certificate fingerprint: ")
                    .map(str::to_owned)
            })
            .expect("a impressão do seeled antigo")
    };
    let endereco = SocketAddr::from(([127, 0, 0, 1], porta));
    let caminho = pasta.path().join("conhecidos.tsv");
    {
        let mut lista = Conhecidos::abrir(caminho.clone()).unwrap();
        lista
            .registrar(&endereco.to_string(), "visita", None)
            .unwrap();
        lista
            .anotar_caminhos(&endereco.to_string(), &[], None, Some(&impressao))
            .unwrap();
    }
    let alvo = Alvo {
        enderecos: vec![endereco],
        impressao: Some(impressao),
        codigo: None,
        ponto: None,
    };
    let sondado = sondar(&alvo, Guardados::default()).await;
    let agenda = Agenda::default();
    let mudaram = trazer_aparencias_publicas(&caminho, None, &agenda).await;
    let _ = filho.kill();
    let _ = filho.wait();
    assert_eq!(sondado, Ok(Sondado::Antigo));
    assert!(mudaram.unwrap().is_empty());
    // E não pergunta de novo tão cedo.
    assert!(!agenda.na_vez(&endereco.to_string(), Instant::now()));
}

/// **O produtor da bancada `apps/seele-app/bancada/aparencia-publica.cjs`.**
///
/// Sobe o ponto e três `seeled` de verdade, com as imagens que a bancada
/// escreveu em `SEELE_BANCADA_SAIDA` (GIFs animados de verdade e PNGs):
///
/// - `esquiz0boys`, na VPS do dono, onde a namorada é **membro sem ser a
///   titular**: anunciado no ponto, e o endereço guardado não responde (o de
///   uma VPS atrás do que for), então a sondagem vai pelo `CHAMA`;
/// - `Casa do Alex`, **de casa**, pelo endereço guardado;
/// - `Cofre`, **cego** na VPS, de quem só tem o código.
///
/// Grava a lista (o que o comando `conhecidos` devolve) e as imagens guardadas
/// em três fases: `antes` (nunca entrou: o defeito), `depois` (uma rodada de
/// `trazer_aparencias_publicas`) e `trocado` (o dono da casa trocou o banner;
/// a rodada seguinte o traz). E confere, de passagem, que o dono que esconde
/// não muda a lista.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "produtor da bancada: SEELE_BANCADA_SAIDA=<pasta com as imagens>"]
async fn bancada_aparencia_publica() {
    let _vaga = vaga::minha();
    let saida = std::path::PathBuf::from(
        std::env::var("SEELE_BANCADA_SAIDA").expect("SEELE_BANCADA_SAIDA"),
    );
    let ler = |nome: &str| std::fs::read(saida.join(nome)).expect(nome);
    let ponto = subir_o_ponto();
    let todos = SocketAddr::from((Ipv6Addr::UNSPECIFIED, 0));

    let pasta_vps = tempfile::tempdir().unwrap();
    let vps = subir_com_nome(pasta_vps.path(), "esquiz0boys", false, todos).await;
    let _encontro_vps = anunciar(&vps, ponto, vps.fingerprint()).await;
    let pasta_casa = tempfile::tempdir().unwrap();
    let casa = subir_com_nome(pasta_casa.path(), "Casa do Alex", false, LOCAL).await;
    let pasta_cego = tempfile::tempdir().unwrap();
    let cego = subir_com_nome(pasta_cego.path(), "Cofre", true, todos).await;
    let _encontro_cego = anunciar(&cego, ponto, cego.fingerprint()).await;

    for (daemon, n) in [(&vps, 1), (&casa, 2), (&cego, 3)] {
        let server = daemon.server();
        seele_server::perfis::imagens::icone_do_painel(
            server,
            ler(&format!("icone-{n}.png")),
            Some(&ler(&format!("animado-{n}.gif"))),
        )
        .await
        .expect("o ícone do painel");
        seele_server::perfis::imagens::banner_do_painel(server, &ler(&format!("banner-{n}.gif")))
            .await
            .expect("o banner do painel");
    }

    // A lista da namorada: os três, sem nome nem imagem, como um convite ou
    // um código deixam. O endereço da VPS não atende (porta de descarte);
    // o da casa, sim; o do cego é só o código.
    let alvo_vps = "127.0.0.1:9".to_owned();
    let alvo_casa =
        SocketAddr::from(([127, 0, 0, 1], casa.local_addr().unwrap().port())).to_string();
    let alvo_cego = "127.0.0.1:7".to_owned();
    let pasta_nb = tempfile::tempdir().unwrap();
    let caminho = pasta_nb.path().join("conhecidos");
    {
        let mut lista = Conhecidos::abrir(caminho.clone()).unwrap();
        for (alvo, daemon) in [(&alvo_vps, &vps), (&alvo_casa, &casa), (&alvo_cego, &cego)] {
            lista.registrar(alvo, "Bia", None).unwrap();
            lista
                .anotar_caminhos(alvo, &[], None, Some(daemon.fingerprint()))
                .unwrap();
        }
    }
    let alvos = [alvo_vps.clone(), alvo_casa.clone(), alvo_cego.clone()];
    let fase = |nome: &str, mudaram: Vec<String>| {
        let lista = Conhecidos::abrir(caminho.clone()).unwrap();
        let mut imagens = serde_json::Map::new();
        for (i, alvo) in alvos.iter().enumerate() {
            let mut deste = serde_json::Map::new();
            for (qual, bytes) in [
                ("banner", lista.banner(alvo)),
                ("animado", lista.icone_animado(alvo)),
            ] {
                if let Some(bytes) = bytes {
                    let arquivo = format!("{nome}-{i}-{qual}.gif");
                    std::fs::write(saida.join(&arquivo), bytes).unwrap();
                    deste.insert(qual.into(), arquivo.into());
                }
            }
            imagens.insert(alvo.clone(), deste.into());
        }
        serde_json::json!({
            "mudaram": mudaram,
            "conhecidos": lista.listar(),
            "imagens": imagens,
        })
    };

    let antes = fase("antes", Vec::new());
    let ponto_texto = ponto.to_string();
    let mudaram = trazer_aparencias_publicas(&caminho, Some(&ponto_texto), &Agenda::default())
        .await
        .unwrap();
    let mut esperados = alvos.to_vec();
    esperados.sort();
    let mut vieram = mudaram.clone();
    vieram.sort();
    assert_eq!(vieram, esperados, "os três cartões deviam mudar");
    let depois = fase("depois", mudaram);

    // O dono do cego esconde: a lista fica como estava (nada some do cartão).
    seele_server::persistence::aparencia::definir_aparencia_publica(
        &*cego.server().persistence.lock().await,
        false,
    )
    .unwrap();
    // O dono da casa troca o banner pelo painel.
    seele_server::perfis::imagens::banner_do_painel(casa.server(), &ler("banner-4.gif"))
        .await
        .unwrap();
    let mudaram = trazer_aparencias_publicas(&caminho, Some(&ponto_texto), &Agenda::default())
        .await
        .unwrap();
    assert_eq!(mudaram, vec![alvo_casa.clone()], "só a casa mudou");
    let trocado = fase("trocado", mudaram);

    std::fs::write(
        saida.join("fases.json"),
        serde_json::to_vec_pretty(&serde_json::json!({
            "alvos": { "vps": alvo_vps, "casa": alvo_casa, "cego": alvo_cego },
            "antes": antes, "depois": depois, "trocado": trocado,
        }))
        .unwrap(),
    )
    .unwrap();
    for daemon in [vps, casa, cego] {
        daemon.shutdown();
    }
}
