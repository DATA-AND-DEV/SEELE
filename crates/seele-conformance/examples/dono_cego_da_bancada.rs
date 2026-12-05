//! **O dono de um servidor cego da VPS, pelo app, para a bancada do convite**
//! (`tools/bancada-convite-cego-da-vps.py`, relato do dono de 05/12).
//!
//!     cargo run -p seele-conformance --example dono_cego_da_bancada -- impressao <semente-hex64>
//!     cargo run -p seele-conformance --example dono_cego_da_bancada -- \
//!         <casa> <endereço> <convite do dono (seele://…) ou -> <semente-hex64> <mensagem>
//!
//! O primeiro modo só diz a impressão da chave desta semente: é o
//! `--proprietario` que a frota passa ao `seeled` (a chave da conta é a da
//! identidade, `seele_core::conta`).
//!
//! O segundo entra num `seeled` no ar **pela ponte do app** (`seele_ffi::
//! Connection`, a mesma que o Tauri segura) com a `identity.key` desta
//! semente, na pasta `<casa>` (o `home` do app: a chave do grupo fica nela de
//! uma rodada para a outra, como no aparelho do dono), pelo convite do dono na
//! primeira vez e sem convite nas voltas (`-`: o `--proprietario` o dispensa),
//! espera a primeira chave do grupo nascer, escreve a `<mensagem>`,
//! cria um convite com a chave (`criar_convite_cego`, como o CRIAR LINK da
//! seção CONVITES E SEGURANÇA) e sai. Uma linha JSON na saída:
//!
//! `{"proprietario": bool, "personaliza": bool, "codigo": "…", "endereco":
//! "…", "link": "seele://…", "token": "…", "segredo": "…", "lista":
//! {"pessoas", "duas_origens", "alarmes", "para_conferir"} | null}`
//!
//! Sai com erro se o servidor recusa ou se um prazo (30 s) passa.

#![allow(clippy::print_stdout, reason = "a saída é o contrato com a bancada")]

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{bail, Context as _, Result};
use seele_ffi::{ConnectConfig, Connection, Event, EventListener};

const PRAZO: Duration = Duration::from_secs(30);
const LINHA: u32 = 1;

fn semente(texto: &str) -> Result<[u8; 32]> {
    if texto.len() != 64 {
        bail!("a semente tem 64 hex");
    }
    let mut saida = [0u8; 32];
    for (i, byte) in saida.iter_mut().enumerate() {
        *byte = u8::from_str_radix(texto.get(i * 2..i * 2 + 2).context("hex")?, 16)?;
    }
    Ok(saida)
}

fn impressao(semente: &[u8; 32]) -> String {
    let chave = ed25519_dalek::SigningKey::from_bytes(semente);
    seele_proto::transport::key_fingerprint(&chave.verifying_key().to_bytes())
}

#[derive(Default)]
struct Ouvido(Mutex<Option<(String, Option<String>)>>);

impl EventListener for Ouvido {
    fn on_event(&self, event: Event) {
        if let Event::ConviteCegoCriado { token, segredo } = event {
            *self
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some((token, segredo));
        }
    }
}

fn ate_que<T>(o_que: &str, mut pronto: impl FnMut() -> Option<T>) -> Result<T> {
    let prazo = Instant::now() + PRAZO;
    loop {
        if let Some(valor) = pronto() {
            return Ok(valor);
        }
        if Instant::now() > prazo {
            bail!("o prazo passou esperando {o_que}");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn main() -> Result<()> {
    let argumentos: Vec<String> = std::env::args().skip(1).collect();
    if let [modo, semente_hex] = argumentos.as_slice() {
        if modo == "impressao" {
            println!("{}", impressao(&semente(semente_hex)?));
            return Ok(());
        }
    }
    let [casa, endereco, convite, semente_hex, mensagem] = argumentos.as_slice() else {
        bail!("uso: dono_cego_da_bancada <casa> <endereço> <convite do dono ou -> <semente-hex64> <mensagem>");
    };
    let semente = semente(semente_hex)?;
    let token = if convite == "-" {
        None
    } else {
        Some(
            seele_proto::uri::analisar(convite)
                .context("o convite do dono não se lê")?
                .token
                .context("o convite do dono sem token")?,
        )
    };
    let casa = std::path::PathBuf::from(casa);
    std::fs::create_dir_all(&casa)?;
    std::fs::write(casa.join("identity.key"), semente)?;
    let (dono, _confianca) = Connection::connect(ConnectConfig {
        server: endereco.clone(),
        alternate_servers: Vec::new(),
        nickname: "dono".into(),
        home: casa.to_string_lossy().into_owned(),
        join_secret: token,
        expected_fingerprint: None,
        codigo_esperado: None,
        bilhete: None,
        audio: false,
        capture_device: None,
        playback_device: None,
        relays: None,
    })
    .map_err(|erro| anyhow::anyhow!("o dono não entrou: {erro:?}"))?;
    let ouvido = Arc::new(Ouvido::default());
    dono.subscribe(Arc::clone(&ouvido) as Arc<dyn EventListener>);
    dono.open_channel(LINHA)
        .map_err(|erro| anyhow::anyhow!("abrir a linha: {erro:?}"))?;
    ate_que("a primeira chave do grupo", || {
        dono.snapshot()
            .cego
            .is_some_and(|cego| cego.tem_a_chave)
            .then_some(())
    })?;
    dono.pedir_cargos()
        .map_err(|erro| anyhow::anyhow!("pedir os cargos: {erro:?}"))?;
    let proprietario = ate_que("as permissões do dono", || {
        dono.cargos_na_tela().suas.map(|suas| suas.proprietario)
    })?;
    dono.send_message(LINHA, mensagem.clone())
        .map_err(|erro| anyhow::anyhow!("mandar: {erro:?}"))?;
    ate_que("a mensagem confirmada", || {
        dono.messages()
            .iter()
            .any(|m| &m.body == mensagem && m.id != 0)
            .then_some(())
    })?;
    dono.criar_convite_cego("namorada".into(), true)
        .map_err(|erro| anyhow::anyhow!("criar o convite: {erro:?}"))?;
    let (token, segredo) = ate_que("o ConviteCegoCriado", || {
        ouvido
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    })?;
    let link = dono.link_do_convite_cego(endereco, &token, segredo.as_deref());
    // **A lista de quem tem a chave como o dono a vê**: nas voltas, com quem
    // já entrou pelos convites de antes.
    let lista = dono
        .snapshot()
        .cego
        .and_then(|cego| cego.lista)
        .map(|lista| {
            serde_json::json!({
                "pessoas": lista.pessoas.len(),
                "duas_origens": lista.duas_origens,
                "alarmes": lista.alarmes,
                "para_conferir": lista.para_conferir,
            })
        });
    let saida = serde_json::json!({
        "proprietario": proprietario,
        "personaliza": dono.snapshot().may_customise_server,
        "codigo": dono.codigo_do_servidor(),
        "endereco": endereco,
        "link": link,
        "token": token,
        "segredo": segredo,
        "lista": lista,
    });
    println!("{saida}");
    dono.disconnect();
    Ok(())
}
