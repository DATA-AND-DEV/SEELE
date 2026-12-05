//! **O dono muda os MODs à distância** (protocolo 19, SEELE 2.0.5;
//! `seele_server::mods::a_distancia`), de ponta a ponta no servidor.
//!
//! O servidor sobe como a frota sobe o `seeled` (`--cego`, banco em arquivo,
//! `--proprietario`, e agora `--mods`), e um catálogo **local** responde por
//! HTTP, assinado com uma chave de teste (minisign, no modo que o leitor do
//! app aceita). O dono pede o conjunto pelo fio e o servidor busca, confere,
//! guarda e liga; quem não é dono é recusado; o catálogo fora do ar, a
//! assinatura que não confere, o hash que não é o publicado, a versão
//! revogada e o MOD que não roda num servidor cego são recusas claras, e nada
//! muda em nenhuma delas.
//!
//! A chave de teste não é a do catálogo: ela só existe aqui, e o servidor só
//! a usa porque a configuração de teste a dá (`ServerConfig::catalogo_de_mods`;
//! o `seeled` não tem flag para isso).

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "num teste, o pânico é o relatório"
)]

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ed25519_dalek::{Signer, SigningKey};
use seele_proto::cego::{self, ChaveDeEnvelope};
use seele_proto::conjunto_de_mods::{ModDoConjunto, RecusaDoConjunto};
use seele_proto::control::{ClientMessage, DisconnectReason, ServerMessage};
use seele_server::mods::a_distancia::{self, FonteDoCatalogo};
use seele_server::persistence::Location;
use seele_server::{frame, Daemon, RaizesDosMods, ServerConfig};

mod comum;

const DONO: u8 = 1;
const OUTRA: u8 = 9;
const PRAZO: Duration = Duration::from_secs(20);

// ---------------------------------------------------------------------------
// A chave de teste e a assinatura
// ---------------------------------------------------------------------------

fn base64(bytes: &[u8]) -> String {
    const ALFABETO: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut saida = String::new();
    for pedaco in bytes.chunks(3) {
        let n = pedaco
            .iter()
            .enumerate()
            .fold(0_u32, |n, (i, b)| n | u32::from(*b) << (16 - 8 * i));
        for i in 0..4 {
            if i <= pedaco.len() {
                saida.push(ALFABETO[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                saida.push('=');
            }
        }
    }
    saida
}

/// Um par de chaves minisign de teste, determinístico.
struct ChaveDeTeste {
    assinante: SigningKey,
    id: [u8; 8],
}

impl ChaveDeTeste {
    fn com_semente(semente: u8) -> Self {
        Self {
            assinante: SigningKey::from_bytes(&[semente; 32]),
            id: [semente; 8],
        }
    }

    /// O `.pub`, como `apps/seele-app/chaves/mods.pub`.
    fn publica(&self) -> String {
        let mut bruto = b"Ed".to_vec();
        bruto.extend_from_slice(&self.id);
        bruto.extend_from_slice(self.assinante.verifying_key().as_bytes());
        format!(
            "untrusted comment: CHAVE DE TESTE do conjunto a distancia, nunca de producao\n{}\n",
            base64(&bruto)
        )
    }

    /// O `.minisig` dos bytes, no modo que assina o conteúdo cru (`Ed`), que
    /// o leitor do catálogo aceita (`verify(.., true)`).
    fn assinar(&self, dados: &[u8]) -> String {
        let comentario = "timestamp:0\tfile:teste";
        let assinatura = self.assinante.sign(dados).to_bytes();
        let mut primeira = b"Ed".to_vec();
        primeira.extend_from_slice(&self.id);
        primeira.extend_from_slice(&assinatura);
        let mut global = assinatura.to_vec();
        global.extend_from_slice(comentario.as_bytes());
        format!(
            "untrusted comment: assinatura de teste\n{}\ntrusted comment: {comentario}\n{}\n",
            base64(&primeira),
            base64(&self.assinante.sign(&global).to_bytes())
        )
    }
}

// ---------------------------------------------------------------------------
// Os MODs de teste e o catálogo local
// ---------------------------------------------------------------------------

/// Um pacote: os arquivos, o identificador, a versão e o hash do conjunto.
#[derive(Clone)]
struct Pacote {
    id: String,
    versao: String,
    arquivos: Vec<(String, Vec<u8>)>,
    hash: String,
}

fn pacote(id: &str, versao: &str, servidor: &str, permissoes: &str) -> Pacote {
    let api = seele_proto::mods::MOD_API_VERSION;
    let manifesto = format!(
        r#"{{"schema":1,"id":"{id}","version":"{versao}","api":{api},
        "repo":"https://example.invalid/{id}","reach":["estado no servidor"],
        "server":"servidor/main.js","permissoes":[{permissoes}]}}"#
    );
    let mut arquivos = vec![
        ("mod.json".to_owned(), manifesto.into_bytes()),
        ("servidor/main.js".to_owned(), servidor.as_bytes().to_vec()),
    ];
    let hash = seele_proto::mods::hex(&seele_proto::mods::content_hash(&mut arquivos));
    Pacote {
        id: id.to_owned(),
        versao: versao.to_owned(),
        arquivos,
        hash,
    }
}

/// Um MOD com metade de servidor que declara uma permissão: quando ele roda,
/// o servidor a grava, e é assim que o teste vê que rodou.
fn o_jogo() -> Pacote {
    pacote(
        "prova/jogo",
        "1.1.0",
        "globalThis.aoAcontecer = () => {};",
        r#"{"acao":"jogar","nome":"Jogar","todos":true}"#,
    )
}

/// Um MOD que lê o que as pessoas escrevem: num servidor cego, não roda.
fn o_leitor() -> Pacote {
    pacote(
        "prova/leitor",
        "1.0.0",
        "globalThis.aoAcontecer = (e) => { if (e.MessageReceived) {} };",
        "",
    )
}

/// Um MOD revogado pelo indexador.
fn o_revogado() -> Pacote {
    pacote("prova/velho", "0.9.0", "globalThis.x = 1;", "")
}

/// O catálogo local: os arquivos servidos, por caminho, e trocáveis no meio.
#[derive(Clone)]
struct Catalogo {
    arquivos: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    endereco: String,
    chave: String,
}

impl Catalogo {
    fn fonte(&self) -> FonteDoCatalogo {
        FonteDoCatalogo {
            endereco: self.endereco.clone(),
            chave: self.chave.clone(),
        }
    }

    fn trocar(&self, caminho: &str, bytes: Vec<u8>) {
        self.arquivos
            .lock()
            .unwrap()
            .insert(caminho.to_owned(), bytes);
    }
}

/// Monta e serve o catálogo, assinado com a chave de teste.
async fn catalogo_local(pacotes: &[Pacote], revogados: &[Pacote]) -> Catalogo {
    let chave = ChaveDeTeste::com_semente(0x42);
    let mut arquivos = HashMap::new();
    let mods: Vec<serde_json::Value> = pacotes
        .iter()
        .map(|p| {
            serde_json::json!({
                "id": p.id,
                "titulo": p.id,
                "repo": format!("https://example.invalid/{}", p.id),
                "versoes": [{
                    "versao": p.versao,
                    "api": seele_proto::mods::MOD_API_VERSION,
                    "hash": p.hash,
                    "arquivos": p.arquivos.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>(),
                }],
            })
        })
        .collect();
    let catalogo = serde_json::to_vec(&serde_json::json!({
        "esquema": 1, "gerado_em": 1_796_000_000_i64, "mods": mods,
    }))
    .unwrap();
    let revogacoes = serde_json::to_vec(&serde_json::json!({
        "esquema": 1,
        "mods": revogados.iter().map(|p| serde_json::json!({
            "id": p.id, "versao": p.versao, "motivo": "rouba-dados",
        })).collect::<Vec<_>>(),
    }))
    .unwrap();
    arquivos.insert(
        "/catalogo.json.minisig".to_owned(),
        chave.assinar(&catalogo).into_bytes(),
    );
    arquivos.insert("/catalogo.json".to_owned(), catalogo);
    arquivos.insert(
        "/revogacoes.json.minisig".to_owned(),
        chave.assinar(&revogacoes).into_bytes(),
    );
    arquivos.insert("/revogacoes.json".to_owned(), revogacoes);
    for p in pacotes {
        for (nome, bytes) in &p.arquivos {
            arquivos.insert(format!("/mods/{}/{}/{nome}", p.id, p.versao), bytes.clone());
        }
    }
    let arquivos = Arc::new(Mutex::new(arquivos));
    let escuta = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endereco = format!("http://{}", escuta.local_addr().unwrap());
    let servidos = Arc::clone(&arquivos);
    tokio::spawn(async move {
        loop {
            let Ok((mut conexao, _)) = escuta.accept().await else {
                return;
            };
            let servidos = Arc::clone(&servidos);
            tokio::spawn(async move {
                use tokio::io::{AsyncReadExt, AsyncWriteExt};
                let mut pedido = Vec::new();
                let mut pedaco = [0_u8; 2048];
                while !pedido.windows(4).any(|j| j == b"\r\n\r\n") {
                    let Ok(lidos) = conexao.read(&mut pedaco).await else {
                        return;
                    };
                    if lidos == 0 {
                        return;
                    }
                    pedido.extend_from_slice(&pedaco[..lidos]);
                }
                let linha = String::from_utf8_lossy(&pedido);
                let caminho = linha.split_whitespace().nth(1).unwrap_or("/").to_owned();
                let corpo = servidos.lock().unwrap().get(&caminho).cloned();
                let resposta = match corpo {
                    Some(corpo) => {
                        let mut r = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            corpo.len()
                        )
                        .into_bytes();
                        r.extend_from_slice(&corpo);
                        r
                    }
                    None => {
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                            .to_vec()
                    }
                };
                let _ = conexao.write_all(&resposta).await;
            });
        }
    });
    Catalogo {
        arquivos,
        endereco,
        chave: chave.publica(),
    }
}

/// Uma fonte para onde ninguém responde: uma porta que acabou de fechar.
fn catalogo_fora_do_ar() -> FonteDoCatalogo {
    let escuta = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let endereco = format!("http://{}", escuta.local_addr().unwrap());
    drop(escuta);
    FonteDoCatalogo {
        endereco,
        chave: ChaveDeTeste::com_semente(0x42).publica(),
    }
}

fn pedido(p: &Pacote) -> ModDoConjunto {
    ModDoConjunto {
        id: p.id.clone(),
        versao: p.versao.clone(),
        hash: p.hash.clone(),
    }
}

fn raizes(pasta: &Path) -> RaizesDosMods {
    seele_server::mods::instalar::raizes_de_um_mundo(&pasta.join("mods"))
}

// ---------------------------------------------------------------------------
// A preparação, sem sessão: o que baixa, o que confere e o que recusa
// ---------------------------------------------------------------------------

async fn preparar(
    fonte: FonteDoCatalogo,
    raizes: RaizesDosMods,
    cego: bool,
    ligados: Vec<ModDoConjunto>,
) -> Result<Vec<seele_server::persistence::mods::EnabledMod>, a_distancia::Recusa> {
    tokio::task::spawn_blocking(move || a_distancia::preparar(&fonte, &raizes, cego, &ligados))
        .await
        .unwrap()
}

fn motivo<T: std::fmt::Debug>(
    resultado: Result<T, a_distancia::Recusa>,
) -> (RecusaDoConjunto, String) {
    let recusa = resultado.expect_err("era para recusar");
    (recusa.motivo, recusa.mod_id)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn baixa_confere_e_guarda_pelo_hash() {
    let pasta = tempfile::tempdir().unwrap();
    let catalogo = catalogo_local(&[o_jogo()], &[]).await;
    let linhas = preparar(
        catalogo.fonte(),
        raizes(pasta.path()),
        true,
        vec![pedido(&o_jogo())],
    )
    .await
    .expect("o catálogo serviu");
    assert_eq!(linhas.len(), 1);
    assert_eq!(linhas[0].id, "prova/jogo");
    assert_eq!(linhas[0].version, "1.1.0");
    assert_eq!(linhas[0].hash, o_jogo().hash);
    assert!(linhas[0].server_half);
    assert!(
        raizes(pasta.path())
            .pacote_de(&o_jogo().hash)
            .join("mod.json")
            .is_file(),
        "o pacote não ficou no cache pelo hash"
    );
    // E a passagem não ficou para trás.
    let sobras = std::fs::read_dir(raizes(pasta.path()).pacotes.join(".mods-baixados"))
        .map(|d| d.count())
        .unwrap_or(0);
    assert_eq!(sobras, 0, "a pasta de passagem ficou no disco");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn o_que_ja_esta_no_cache_nao_precisa_do_catalogo() {
    let pasta = tempfile::tempdir().unwrap();
    let catalogo = catalogo_local(&[o_jogo()], &[]).await;
    preparar(
        catalogo.fonte(),
        raizes(pasta.path()),
        true,
        vec![pedido(&o_jogo())],
    )
    .await
    .unwrap();
    // Com o catálogo fora, e sem versão: «o servidor já tem estes bytes».
    let mut sem_versao = pedido(&o_jogo());
    sem_versao.versao.clear();
    let linhas = preparar(
        catalogo_fora_do_ar(),
        raizes(pasta.path()),
        true,
        vec![sem_versao.clone()],
    )
    .await
    .expect("o pacote no cache não depende do catálogo");
    assert_eq!(linhas[0].hash, o_jogo().hash);
    // O conjunto vazio também não depende de nada.
    assert!(
        preparar(catalogo_fora_do_ar(), raizes(pasta.path()), true, vec![])
            .await
            .unwrap()
            .is_empty()
    );
    // Sem versão e sem os bytes, o catálogo não tem como achar.
    let vazia = tempfile::tempdir().unwrap();
    assert_eq!(
        motivo(
            preparar(
                catalogo.fonte(),
                raizes(vazia.path()),
                true,
                vec![sem_versao]
            )
            .await
        ),
        (RecusaDoConjunto::NaoEstaNoCatalogo, "prova/jogo".to_owned())
    );
}

/// **O cache confere os bytes, e não o nome da pasta.** Um pacote mexido no
/// disco depois de guardado não passa por «o servidor já tem estes bytes».
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn um_pacote_mexido_no_cache_nao_vale_como_ja_guardado() {
    let pasta = tempfile::tempdir().unwrap();
    let catalogo = catalogo_local(&[o_jogo()], &[]).await;
    preparar(
        catalogo.fonte(),
        raizes(pasta.path()),
        true,
        vec![pedido(&o_jogo())],
    )
    .await
    .unwrap();
    let guardado = raizes(pasta.path()).pacote_de(&o_jogo().hash);
    std::fs::write(guardado.join("servidor/main.js"), b"globalThis.mexido = 1;").unwrap();
    let mut sem_versao = pedido(&o_jogo());
    sem_versao.versao.clear();
    assert_eq!(
        motivo(
            preparar(
                catalogo_fora_do_ar(),
                raizes(pasta.path()),
                true,
                vec![sem_versao]
            )
            .await
        ),
        (RecusaDoConjunto::NaoEstaNoCatalogo, "prova/jogo".to_owned())
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn o_catalogo_fora_do_ar_e_uma_recusa_clara_e_nada_fica() {
    let pasta = tempfile::tempdir().unwrap();
    assert_eq!(
        motivo(
            preparar(
                catalogo_fora_do_ar(),
                raizes(pasta.path()),
                true,
                vec![pedido(&o_jogo())]
            )
            .await
        ),
        (RecusaDoConjunto::CatalogoForaDoAr, "prova/jogo".to_owned())
    );
    assert!(!raizes(pasta.path()).pacote_de(&o_jogo().hash).exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn uma_assinatura_que_nao_confere_nao_e_lida() {
    let pasta = tempfile::tempdir().unwrap();
    let catalogo = catalogo_local(&[o_jogo()], &[]).await;
    // O catálogo trocado depois de assinado: a assinatura velha não vale.
    catalogo.trocar("/catalogo.json", br#"{"esquema":1,"mods":[]}"#.to_vec());
    assert_eq!(
        motivo(
            preparar(
                catalogo.fonte(),
                raizes(pasta.path()),
                true,
                vec![pedido(&o_jogo())]
            )
            .await
        )
        .0,
        RecusaDoConjunto::CatalogoRecusado
    );
    // E outra chave (a do catálogo de verdade) não aceita a assinatura de teste.
    let catalogo = catalogo_local(&[o_jogo()], &[]).await;
    let mut com_outra_chave = catalogo.fonte();
    com_outra_chave.chave = a_distancia::CHAVE_DO_CATALOGO.to_owned();
    assert_eq!(
        motivo(
            preparar(
                com_outra_chave,
                raizes(pasta.path()),
                true,
                vec![pedido(&o_jogo())]
            )
            .await
        )
        .0,
        RecusaDoConjunto::CatalogoRecusado
    );
    assert!(!raizes(pasta.path()).pacote_de(&o_jogo().hash).exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn o_hash_pedido_tem_de_ser_o_publicado_e_os_bytes_tambem() {
    let pasta = tempfile::tempdir().unwrap();
    let catalogo = catalogo_local(&[o_jogo()], &[]).await;
    let mut outro_hash = pedido(&o_jogo());
    outro_hash.hash = "ab".repeat(32);
    assert_eq!(
        motivo(
            preparar(
                catalogo.fonte(),
                raizes(pasta.path()),
                true,
                vec![outro_hash]
            )
            .await
        )
        .0,
        RecusaDoConjunto::ConteudoDivergente
    );
    // Um arquivo trocado no caminho: o hash do conjunto não bate.
    catalogo.trocar(
        "/mods/prova/jogo/1.1.0/servidor/main.js",
        b"globalThis.mal = 1;".to_vec(),
    );
    assert_eq!(
        motivo(
            preparar(
                catalogo.fonte(),
                raizes(pasta.path()),
                true,
                vec![pedido(&o_jogo())]
            )
            .await
        )
        .0,
        RecusaDoConjunto::ConteudoDivergente
    );
    assert!(!raizes(pasta.path()).pacote_de(&o_jogo().hash).exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn o_que_nao_esta_no_catalogo_e_o_revogado_sao_recusados() {
    let pasta = tempfile::tempdir().unwrap();
    let catalogo = catalogo_local(&[o_jogo(), o_revogado()], &[o_revogado()]).await;
    let mut outra_versao = pedido(&o_jogo());
    outra_versao.versao = "9.9.9".into();
    assert_eq!(
        motivo(
            preparar(
                catalogo.fonte(),
                raizes(pasta.path()),
                true,
                vec![outra_versao]
            )
            .await
        )
        .0,
        RecusaDoConjunto::NaoEstaNoCatalogo
    );
    assert_eq!(
        motivo(
            preparar(
                catalogo.fonte(),
                raizes(pasta.path()),
                true,
                vec![pedido(&o_revogado())]
            )
            .await
        ),
        (RecusaDoConjunto::Revogada, "prova/velho".to_owned())
    );
    assert!(!raizes(pasta.path()).pacote_de(&o_revogado().hash).exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn o_que_le_mensagens_nao_roda_num_servidor_cego() {
    let pasta = tempfile::tempdir().unwrap();
    let catalogo = catalogo_local(&[o_jogo(), o_leitor()], &[]).await;
    assert_eq!(
        motivo(
            preparar(
                catalogo.fonte(),
                raizes(pasta.path()),
                true,
                vec![pedido(&o_jogo()), pedido(&o_leitor())]
            )
            .await
        ),
        (
            RecusaDoConjunto::NaoRodaNesteServidor,
            "prova/leitor".to_owned()
        )
    );
    // Num servidor em claro, o mesmo pedido passa.
    assert_eq!(
        preparar(
            catalogo.fonte(),
            raizes(pasta.path()),
            false,
            vec![pedido(&o_leitor())]
        )
        .await
        .unwrap()
        .len(),
        1
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn um_mod_incorporado_nao_se_liga() {
    let pasta = tempfile::tempdir().unwrap();
    let perfis = ModDoConjunto {
        id: "seele/perfis".into(),
        versao: "5.0.0".into(),
        hash: "cd".repeat(32),
    };
    assert_eq!(
        motivo(
            preparar(
                catalogo_fora_do_ar(),
                raizes(pasta.path()),
                true,
                vec![perfis]
            )
            .await
        ),
        (RecusaDoConjunto::NaoServe, "seele/perfis".to_owned())
    );
}

// ---------------------------------------------------------------------------
// Pelo fio: o dono, a visita, a resposta antes da queda
// ---------------------------------------------------------------------------

fn sem_degrau_4() {
    static UMA_VEZ: std::sync::Once = std::sync::Once::new();
    UMA_VEZ.call_once(|| std::env::set_var(seele_server::alcance::encontro::VARIAVEL, "nao"));
}

fn assinante(semente: u8) -> SigningKey {
    SigningKey::from_bytes(&[semente; 32])
}

fn impressao(semente: u8) -> String {
    seele_proto::transport::key_fingerprint(&assinante(semente).verifying_key().to_bytes())
}

fn material(semente: u8) -> Vec<u8> {
    let publica = ChaveDeEnvelope::da_semente(&[semente; 32]).publica();
    let assinatura = assinante(semente).sign(&cego::o_que_se_assina(&publica));
    cego::material(&publica, &assinatura.to_bytes())
}

struct Casa {
    daemon: Arc<Daemon>,
    endereco: SocketAddr,
    _pasta: tempfile::TempDir,
    raizes: Option<RaizesDosMods>,
}

/// Sobe como a frota: banco em arquivo, dono declarado, cego quando pedido,
/// e a pasta dos MODs quando pedida.
async fn subir(cego: bool, com_mods: bool, fonte: FonteDoCatalogo) -> Casa {
    sem_degrau_4();
    let pasta = tempfile::tempdir().unwrap();
    let raizes = com_mods.then(|| raizes(pasta.path()));
    let daemon = Arc::new(
        Daemon::bind(ServerConfig {
            name: "Casa".into(),
            listen: SocketAddr::from(([127, 0, 0, 1], 0)),
            modo_local: true,
            database: Location::File(pasta.path().join("seele.db")),
            proprietario: Some(impressao(DONO)),
            cego,
            mods_dir: raizes.clone(),
            catalogo_de_mods: fonte,
            ..ServerConfig::default()
        })
        .await
        .expect("subir"),
    );
    let endereco = SocketAddr::from(([127, 0, 0, 1], daemon.local_addr().unwrap().port()));
    let atendendo = Arc::clone(&daemon);
    tokio::spawn(async move {
        let _ = atendendo.run().await;
    });
    Casa {
        daemon,
        endereco,
        _pasta: pasta,
        raizes,
    }
}

struct Par {
    _ponta: seele_enlace::Ponta,
    /// A conexão tem de viver enquanto o par fala: sem ela, o fluxo fecha.
    _conexao: seele_enlace::Conexao,
    envio: seele_enlace::Envio,
    recebe: seele_enlace::Recebe,
}

async fn entrar(endereco: SocketAddr, semente: u8, faixa: seele_proto::Faixa) -> Par {
    let comum::Ligado {
        ponta,
        conexao,
        mut envio,
        mut recebe,
    } = comum::ligar(endereco).await.unwrap();
    let chave = assinante(semente);
    frame::write(
        &mut envio,
        &ClientMessage::Hello {
            faixa,
            client: "par-cru".into(),
            nickname: format!("pessoa{semente:03}"),
            public_key: chave.verifying_key().to_bytes().to_vec(),
            join_secret: None,
            material_e2ee: Some(material(semente)),
            apis_de_mod: seele_proto::mods::APIS_ACEITAS.to_vec(),
        },
    )
    .await
    .unwrap();
    tokio::time::timeout(PRAZO, async {
        loop {
            match frame::read::<ServerMessage>(&mut recebe).await.unwrap() {
                ServerMessage::Challenge { nonce } => {
                    frame::write(
                        &mut envio,
                        &ClientMessage::Response {
                            proof: chave
                                .sign(&comum::prova_amarrada(&conexao, &nonce))
                                .to_bytes()
                                .to_vec(),
                        },
                    )
                    .await
                    .unwrap();
                }
                ServerMessage::Session { .. } => break,
                ServerMessage::Disconnecting { reason } => panic!("recusado na porta: {reason:?}"),
                _ => {}
            }
        }
    })
    .await
    .expect("o aperto de mão teve resposta");
    Par {
        _ponta: ponta,
        _conexao: conexao,
        envio,
        recebe,
    }
}

impl Par {
    async fn pedir(&mut self, ligados: Vec<ModDoConjunto>, base: String) {
        frame::write(
            &mut self.envio,
            &ClientMessage::DefinirConjuntoDeMods { ligados, base },
        )
        .await
        .unwrap();
    }

    /// Lê até a resposta ao pedido, e devolve também o que veio depois dela
    /// até a despedida (se veio).
    async fn resposta(&mut self) -> (ServerMessage, Option<DisconnectReason>) {
        tokio::time::timeout(PRAZO, async {
            let mut resposta = None;
            loop {
                let lido = frame::read::<ServerMessage>(&mut self.recebe).await;
                match lido {
                    Ok(
                        m @ (ServerMessage::ConjuntoDeModsDefinido { .. }
                        | ServerMessage::ConjuntoDeModsRecusado { .. }),
                    ) => {
                        assert!(resposta.is_none(), "duas respostas a um pedido");
                        if matches!(m, ServerMessage::ConjuntoDeModsRecusado { .. }) {
                            return (m, None);
                        }
                        resposta = Some(m);
                    }
                    Ok(ServerMessage::Disconnecting { reason }) => {
                        let resposta = resposta.expect(
                            "a sessão caiu antes da resposta: o dono não saberia que deu certo",
                        );
                        return (resposta, Some(reason));
                    }
                    Ok(_) => {}
                    Err(erro) => panic!("o fio fechou sem resposta: {erro:#}"),
                }
            }
        })
        .await
        .expect("o pedido teve resposta dentro do prazo")
    }
}

async fn ligados(casa: &Casa) -> Vec<(String, String)> {
    let banco = casa.daemon.server().persistence.lock().await;
    seele_server::persistence::mods::enabled(&banco)
        .unwrap()
        .into_iter()
        .map(|l| (l.id, l.hash))
        .collect()
}

async fn identidade(casa: &Casa) -> String {
    let banco = casa.daemon.server().persistence.lock().await;
    seele_server::mods::anuncio::conjunto_exigido(&banco)
        .unwrap()
        .identidade
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn o_dono_liga_um_mod_do_catalogo_num_servidor_cego_e_ele_roda() {
    let catalogo = catalogo_local(&[o_jogo()], &[]).await;
    let casa = subir(true, true, catalogo.fonte()).await;
    let antes = identidade(&casa).await;
    let mut dono = entrar(casa.endereco, DONO, seele_proto::FAIXA).await;

    dono.pedir(vec![pedido(&o_jogo())], antes.clone()).await;
    let (resposta, queda) = dono.resposta().await;
    let ServerMessage::ConjuntoDeModsDefinido { identidade: nova } = resposta else {
        panic!("o servidor não ligou o MOD: {resposta:?}");
    };
    assert_ne!(nova, antes);
    assert_eq!(
        nova,
        identidade(&casa).await,
        "a resposta não diz o conjunto que vale"
    );
    assert_eq!(
        queda,
        Some(DisconnectReason::ModsMudaram),
        "o dono não caiu com o conjunto novo, como todo mundo"
    );
    assert_eq!(
        ligados(&casa).await,
        vec![("prova/jogo".to_owned(), o_jogo().hash)]
    );

    // **E ele roda**: o despachante recarrega o conjunto e grava a permissão
    // que o MOD declara, o que só acontece com a metade de servidor de pé.
    let pessoa = {
        let banco = casa.daemon.server().persistence.lock().await;
        seele_server::permissions::Permissions::new(&banco)
            .register_or_find(&assinante(DONO).verifying_key().to_bytes(), "pessoa001")
            .unwrap()
            .id
    };
    let mut acoes = Vec::new();
    for _ in 0..200 {
        tokio::time::sleep(Duration::from_millis(40)).await;
        let banco = casa.daemon.server().persistence.lock().await;
        acoes = seele_server::cargos::acoes_do_mod(&banco, pessoa, "prova/jogo");
        if !acoes.is_empty() {
            break;
        }
    }
    assert_eq!(
        acoes,
        vec!["jogar".to_owned()],
        "o MOD ligado à distância não rodou"
    );
    assert!(casa
        .raizes
        .as_ref()
        .unwrap()
        .pacote_de(&o_jogo().hash)
        .is_dir());

    // E tirar, com o catálogo fora do ar, também vale: nada a baixar.
    let mut dono = entrar_aceitando(casa.endereco, DONO).await;
    dono.pedir(vec![], nova).await;
    let (resposta, _) = dono.resposta().await;
    assert!(
        matches!(resposta, ServerMessage::ConjuntoDeModsDefinido { .. }),
        "{resposta:?}"
    );
    assert!(ligados(&casa).await.is_empty());
}

/// Entra num servidor que exige MODs: aceita o conjunto anunciado, como o app
/// faz depois de gravar o sim.
async fn entrar_aceitando(endereco: SocketAddr, semente: u8) -> Par {
    let comum::Ligado {
        ponta,
        conexao,
        mut envio,
        mut recebe,
    } = comum::ligar(endereco).await.unwrap();
    let chave = assinante(semente);
    frame::write(
        &mut envio,
        &ClientMessage::Hello {
            faixa: seele_proto::FAIXA,
            client: "par-cru".into(),
            nickname: format!("pessoa{semente:03}"),
            public_key: chave.verifying_key().to_bytes().to_vec(),
            join_secret: None,
            material_e2ee: Some(material(semente)),
            apis_de_mod: seele_proto::mods::APIS_ACEITAS.to_vec(),
        },
    )
    .await
    .unwrap();
    tokio::time::timeout(PRAZO, async {
        loop {
            match frame::read::<ServerMessage>(&mut recebe).await.unwrap() {
                ServerMessage::Challenge { nonce } => {
                    frame::write(
                        &mut envio,
                        &ClientMessage::Response {
                            proof: chave
                                .sign(&comum::prova_amarrada(&conexao, &nonce))
                                .to_bytes()
                                .to_vec(),
                        },
                    )
                    .await
                    .unwrap();
                }
                ServerMessage::ModsExigidos { conjunto, .. } => {
                    frame::write(&mut envio, &ClientMessage::AceitarMods { conjunto })
                        .await
                        .unwrap();
                }
                ServerMessage::Session { .. } => break,
                ServerMessage::Disconnecting { reason } => panic!("recusado na porta: {reason:?}"),
                _ => {}
            }
        }
    })
    .await
    .expect("o aperto de mão teve resposta");
    Par {
        _ponta: ponta,
        _conexao: conexao,
        envio,
        recebe,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn quem_nao_e_dono_e_recusado_e_nada_muda() {
    let catalogo = catalogo_local(&[o_jogo()], &[]).await;
    // Em claro, para a visita entrar sem convite: a regra é a mesma.
    let casa = subir(false, true, catalogo.fonte()).await;
    let mut visita = entrar(casa.endereco, OUTRA, seele_proto::FAIXA).await;
    visita.pedir(vec![pedido(&o_jogo())], String::new()).await;
    let (resposta, _) = visita.resposta().await;
    assert_eq!(
        resposta,
        ServerMessage::ConjuntoDeModsRecusado {
            motivo: RecusaDoConjunto::NaoEODono,
            mod_id: String::new(),
            atual: String::new(),
        }
    );
    assert!(ligados(&casa).await.is_empty());
    assert!(
        !casa
            .raizes
            .as_ref()
            .unwrap()
            .pacote_de(&o_jogo().hash)
            .exists(),
        "a visita fez o servidor baixar"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn com_o_catalogo_fora_o_dono_le_a_recusa_e_continua_dentro() {
    let casa = subir(true, true, catalogo_fora_do_ar()).await;
    let mut dono = entrar(casa.endereco, DONO, seele_proto::FAIXA).await;
    dono.pedir(vec![pedido(&o_jogo())], String::new()).await;
    let (resposta, queda) = dono.resposta().await;
    assert_eq!(
        resposta,
        ServerMessage::ConjuntoDeModsRecusado {
            motivo: RecusaDoConjunto::CatalogoForaDoAr,
            mod_id: "prova/jogo".into(),
            atual: String::new(),
        }
    );
    assert_eq!(queda, None);
    assert!(ligados(&casa).await.is_empty());
    // A sessão segue: um segundo pedido é atendido (e recusado de novo).
    dono.pedir(vec![pedido(&o_jogo())], String::new()).await;
    assert!(matches!(
        dono.resposta().await.0,
        ServerMessage::ConjuntoDeModsRecusado { .. }
    ));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn sem_a_pasta_dos_mods_e_com_a_base_velha_nada_muda() {
    let catalogo = catalogo_local(&[o_jogo()], &[]).await;
    let sem_mods = subir(true, false, catalogo.fonte()).await;
    let mut dono = entrar(sem_mods.endereco, DONO, seele_proto::FAIXA).await;
    dono.pedir(vec![pedido(&o_jogo())], String::new()).await;
    assert_eq!(
        dono.resposta().await.0,
        ServerMessage::ConjuntoDeModsRecusado {
            motivo: RecusaDoConjunto::SemMods,
            mod_id: String::new(),
            atual: String::new(),
        }
    );

    let casa = subir(true, true, catalogo.fonte()).await;
    let atual = identidade(&casa).await;
    let mut dono = entrar(casa.endereco, DONO, seele_proto::FAIXA).await;
    dono.pedir(vec![pedido(&o_jogo())], "ab".repeat(32)).await;
    assert_eq!(
        dono.resposta().await.0,
        ServerMessage::ConjuntoDeModsRecusado {
            motivo: RecusaDoConjunto::ConjuntoMudou,
            mod_id: String::new(),
            atual,
        }
    );
    assert!(ligados(&casa).await.is_empty());
}

/// **Um par 18 não tem o verbo**: num servidor 19, ele entra como sempre, e o
/// pedido (que um app 18 nunca manda) carimbado com 18 é ignorado, sem
/// resposta e sem mudança.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn um_par_18_entra_e_nao_muda_nada() {
    let catalogo = catalogo_local(&[o_jogo()], &[]).await;
    let casa = subir(true, true, catalogo.fonte()).await;
    let faixa_18 = seele_proto::Faixa {
        minima: seele_proto::version::VERSAO_MINIMA,
        maxima: 18,
    };
    let mut dono = entrar(casa.endereco, DONO, faixa_18).await;
    frame::write_em(
        &mut dono.envio,
        18,
        &ClientMessage::DefinirConjuntoDeMods {
            ligados: vec![pedido(&o_jogo())],
            base: String::new(),
        },
    )
    .await
    .unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(
        ligados(&casa).await.is_empty(),
        "um par 18 mudou o conjunto"
    );
    assert!(!casa
        .raizes
        .as_ref()
        .unwrap()
        .pacote_de(&o_jogo().hash)
        .exists());
}

// ---------------------------------------------------------------------------
// Pelo painel (2.0.6): a ordem `*-mod.ordem` da caixa `ordens-do-dono/`
// ---------------------------------------------------------------------------

/// O identificador do servidor na frota, que entra na mensagem assinada.
const ID_NA_FROTA: &str = "0123456789abcdef0123456789abcdef";

/// A ordem de MODs como o painel a assina (`pedirMods` do `painel.ts`): a
/// mensagem refeita aqui à mão, sem o código do servidor.
fn ordem_de_mods(semente: u8, id: &str, ligados: &[ModDoConjunto], base: &str) -> String {
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use base64::Engine as _;
    use sha2::{Digest as _, Sha256};
    let resumo = |s: &str| {
        Sha256::digest(s.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    };
    let mut corpo = format!("{id}\n{base}\n{}\n", ligados.len());
    for l in ligados {
        corpo.push_str(&format!("{}\n{}\n{}\n", l.id, l.versao, l.hash));
    }
    let desafio = format!("desafio-{}", resumo(&corpo));
    let mensagem = format!(
        "SEELE-CONTA-v1\nmods-do-servidor\n{desafio}\n{}",
        resumo(&corpo)
    );
    serde_json::json!({
        "ligados": ligados,
        "base": base,
        "chave_publica": URL_SAFE_NO_PAD.encode(assinante(semente).verifying_key().as_bytes()),
        "desafio": desafio,
        "assinatura": URL_SAFE_NO_PAD.encode(assinante(semente).sign(mensagem.as_bytes()).to_bytes()),
    })
    .to_string()
}

/// Deixa a ordem na caixa, com o nome que o agente dá.
fn na_caixa(caixa: &Path, carimbo: u128, ordem: &str) -> std::path::PathBuf {
    std::fs::create_dir_all(caixa).unwrap();
    let arquivo = caixa.join(format!("{carimbo}-mod.ordem"));
    std::fs::write(&arquivo, ordem).unwrap();
    arquivo
}

async fn uma_volta(casa: &Casa, caixa: &Path) -> Vec<seele_server::frota::mods::Desfecho> {
    seele_server::frota::mods::processar_a_caixa(
        casa.daemon.server(),
        caixa,
        ID_NA_FROTA,
        &impressao(DONO),
    )
    .await
    .into_iter()
    .map(|(_, d)| d)
    .collect()
}

async fn resumo(casa: &Casa) -> serde_json::Value {
    let banco = casa.daemon.server().persistence.lock().await;
    seele_server::frota::mods::resumo_em_json(&banco).unwrap()
}

/// **O dono instala e remove pelo painel**, pelo mesmo caminho do fio: o
/// catálogo assinado, o hash, o cache pelo hash e o banco numa transação. A
/// mesma ordem de novo não faz nada, e o `seeled mods` diz o que vale.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pelo_painel_o_dono_instala_e_remove_e_a_repetida_nao_faz_nada() {
    use seele_server::frota::mods::{Desfecho, Recusa};
    let catalogo = catalogo_local(&[o_jogo()], &[]).await;
    let casa = subir(true, true, catalogo.fonte()).await;
    let caixa = casa._pasta.path().join("ordens-do-dono");
    let antes = identidade(&casa).await;

    let instalar = ordem_de_mods(DONO, ID_NA_FROTA, &[pedido(&o_jogo())], &antes);
    let arquivo = na_caixa(&caixa, 1, &instalar);
    let desfechos = uma_volta(&casa, &caixa).await;
    let nova = identidade(&casa).await;
    assert_eq!(desfechos, vec![Desfecho::Aplicada(nova.clone())]);
    assert_ne!(nova, antes);
    assert!(!arquivo.exists(), "a ordem aplicada ficou na caixa");
    assert_eq!(
        ligados(&casa).await,
        vec![("prova/jogo".to_owned(), o_jogo().hash)]
    );
    let lido = resumo(&casa).await;
    assert_eq!(lido["identidade"], nova.as_str());
    assert_eq!(
        lido["ligados"],
        serde_json::json!([{"id": "prova/jogo", "versao": "1.1.0", "hash": o_jogo().hash}])
    );
    assert_eq!(lido["ultima_ordem"]["resultado"], "aplicada");
    assert!(lido["ultima_ordem"].get("motivo").is_none());

    // A mesma ordem de novo: repetida, nada muda.
    na_caixa(&caixa, 2, &instalar);
    assert_eq!(
        uma_volta(&casa, &caixa).await,
        vec![Desfecho::Descartada(Recusa::Repetida)]
    );
    assert_eq!(identidade(&casa).await, nova);

    // Remover, com o catálogo trocado por lixo: tirar não depende dele.
    catalogo.trocar("/catalogo.json", b"lixo".to_vec());
    na_caixa(&caixa, 3, &ordem_de_mods(DONO, ID_NA_FROTA, &[], &nova));
    let desfechos = uma_volta(&casa, &caixa).await;
    assert!(
        matches!(desfechos.as_slice(), [Desfecho::Aplicada(_)]),
        "{desfechos:?}"
    );
    assert!(ligados(&casa).await.is_empty());
    assert_eq!(resumo(&casa).await["ligados"], serde_json::json!([]));
}

/// **As recusas, com o motivo e nada pela metade**: o catálogo fora do ar, a
/// base velha, a ordem de outra chave, a de outro servidor, e de duas na
/// caixa só a mais nova vale.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pelo_painel_as_recusas_dizem_o_motivo_e_nada_muda() {
    use seele_server::frota::mods::{Desfecho, Recusa};
    let casa = subir(true, true, catalogo_fora_do_ar()).await;
    let caixa = casa._pasta.path().join("ordens-do-dono");

    // O catálogo fora: recusa com o motivo e o MOD, anotada para o painel.
    na_caixa(
        &caixa,
        1,
        &ordem_de_mods(DONO, ID_NA_FROTA, &[pedido(&o_jogo())], ""),
    );
    assert_eq!(
        uma_volta(&casa, &caixa).await,
        vec![Desfecho::Descartada(Recusa::Conjunto(
            RecusaDoConjunto::CatalogoForaDoAr,
            "prova/jogo".into()
        ))]
    );
    let lido = resumo(&casa).await;
    assert_eq!(lido["ultima_ordem"]["resultado"], "recusada");
    assert_eq!(lido["ultima_ordem"]["motivo"], "catalogo_fora_do_ar");
    assert_eq!(lido["ultima_ordem"]["mod_id"], "prova/jogo");
    assert!(ligados(&casa).await.is_empty());
    assert!(!casa
        .raizes
        .as_ref()
        .unwrap()
        .pacote_de(&o_jogo().hash)
        .exists());

    // A base velha: o conjunto mudou desde que o painel o leu.
    na_caixa(
        &caixa,
        2,
        &ordem_de_mods(DONO, ID_NA_FROTA, &[], &"e".repeat(64)),
    );
    assert_eq!(
        uma_volta(&casa, &caixa).await,
        vec![Desfecho::Descartada(Recusa::Conjunto(
            RecusaDoConjunto::ConjuntoMudou,
            String::new()
        ))]
    );
    assert_eq!(
        resumo(&casa).await["ultima_ordem"]["motivo"],
        "conjunto_mudou"
    );

    // De outra chave, ou de outro servidor: descartadas, e não anotadas (não
    // são ordens do dono deste servidor).
    let anotada = resumo(&casa).await["ultima_ordem"].clone();
    na_caixa(&caixa, 3, &ordem_de_mods(OUTRA, ID_NA_FROTA, &[], ""));
    assert_eq!(
        uma_volta(&casa, &caixa).await,
        vec![Desfecho::Descartada(Recusa::NaoEODono)]
    );
    na_caixa(&caixa, 4, &ordem_de_mods(DONO, &"f".repeat(32), &[], ""));
    assert_eq!(
        uma_volta(&casa, &caixa).await,
        vec![Desfecho::Descartada(Recusa::Assinatura)]
    );
    assert_eq!(resumo(&casa).await["ultima_ordem"], anotada);

    // Duas na caixa: a mais velha sai vencida, a mais nova vale.
    let velha = na_caixa(
        &caixa,
        5,
        &ordem_de_mods(DONO, ID_NA_FROTA, &[pedido(&o_jogo())], ""),
    );
    na_caixa(&caixa, 6, &ordem_de_mods(DONO, ID_NA_FROTA, &[], ""));
    let desfechos = uma_volta(&casa, &caixa).await;
    assert_eq!(desfechos[0], Desfecho::Descartada(Recusa::Vencida));
    assert!(
        matches!(desfechos[1], Desfecho::Aplicada(_)),
        "{desfechos:?}"
    );
    assert!(!velha.exists());
    // E os arquivos de aparência ficam onde estão.
    let aparencia = caixa.join("7-aparencia.ordem");
    std::fs::write(&aparencia, "{}").unwrap();
    assert!(uma_volta(&casa, &caixa).await.is_empty());
    assert!(aparencia.exists());
}

/// **Sem `--mods`** a ordem é recusada com `sem_mods`, e o painel sabe.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pelo_painel_sem_a_pasta_dos_mods_a_recusa_e_sem_mods() {
    use seele_server::frota::mods::{Desfecho, Recusa};
    let catalogo = catalogo_local(&[o_jogo()], &[]).await;
    let casa = subir(true, false, catalogo.fonte()).await;
    let caixa = casa._pasta.path().join("ordens-do-dono");
    na_caixa(
        &caixa,
        1,
        &ordem_de_mods(DONO, ID_NA_FROTA, &[pedido(&o_jogo())], ""),
    );
    assert_eq!(
        uma_volta(&casa, &caixa).await,
        vec![Desfecho::Descartada(Recusa::Conjunto(
            RecusaDoConjunto::SemMods,
            String::new()
        ))]
    );
    assert_eq!(resumo(&casa).await["ultima_ordem"]["motivo"], "sem_mods");
}
