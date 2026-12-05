//! **O app de uma conta, para a bancada do um lugar na chamada** (protocolo
//! 20). A pessoa pelo `seele_core::enlace::Enlace`, o motor do app do desktop,
//! com o `Room` de `seele-sessao` que o app desenha: o mesmo caminho do
//! produto, sem a janela.
//!
//! ```text
//! cargo run -p seele-conformance --example aparelho_da_mesma_conta -- \
//!     <ip:porta> <impressão do servidor> <semente em hex, 64 caracteres> <apelido>
//! ```
//!
//! Lê ordens da entrada padrão, uma por linha: `entrar <sala>`, `sair` e
//! `fim`. Escreve uma linha JSON por mudança do que importa à bancada:
//! `{"pronto": …}` ao entrar, e `{"sala", "chamada_noutro_aparelho",
//! "chamada_tirada"}` sempre que um deles muda, com o que o `Room` diz.
//! A bancada é `apps/seele-app/bancada/um-lugar-na-chamada.cjs`.

#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "a saída padrão é a conversa com a bancada"
)]

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{bail, Context as _, Result};
use ed25519_dalek::SigningKey;
use seele_core::enlace::{Aviso, Destino, Enlace, Esperada};
use seele_core::{MemoryPinStore, PinStore, Room};
use seele_proto::ids::VoiceRoomId;
use tokio::sync::mpsc;

fn semente(hex: &str) -> Result<[u8; 32]> {
    if hex.len() != 64 {
        bail!("a semente tem 64 caracteres hex");
    }
    let mut bytes = [0_u8; 32];
    for (i, byte) in bytes.iter_mut().enumerate() {
        let par = hex.get(i * 2..i * 2 + 2).context("a semente em hex")?;
        *byte = u8::from_str_radix(par, 16).context("a semente em hex")?;
    }
    Ok(bytes)
}

fn retrato(room: &Room) -> String {
    serde_json::json!({
        "sala": room.current_voice_room.map(|sala| sala.0),
        "confirmada": room.sala_confirmada().map(|sala| sala.0),
        "chamada_noutro_aparelho": room.chamada_noutro_aparelho,
        "chamada_tirada": room.chamada_tirada.map(|sala| sala.0),
    })
    .to_string()
}

#[tokio::main]
async fn main() -> Result<()> {
    let argumentos: Vec<String> = std::env::args().skip(1).collect();
    let [endereco, impressao, hex, apelido] = argumentos.as_slice() else {
        bail!("uso: aparelho_da_mesma_conta <ip:porta> <impressão> <semente hex> <apelido>");
    };
    let endereco: SocketAddr = endereco.parse()?;
    let mut enlace = Enlace::conectar(
        Destino {
            servidor: endereco,
            nome_tls: "localhost".into(),
            chave_do_pin: endereco.to_string(),
            apelido: apelido.clone(),
            segredo: None,
            esperada: Some(Esperada::Certificado(impressao.clone())),
            o_pino_prova_o_servidor: false,
            aceito: None,
        },
        SigningKey::from_bytes(&semente(hex)?),
        Arc::new(MemoryPinStore::new()) as Arc<dyn PinStore>,
    )
    .await
    .map_err(|erro| anyhow::anyhow!("a entrada do app: {erro:?}"))?;
    let mut room = Room::new();
    room.adopt(enlace.sessao(), apelido);
    println!(
        "{}",
        serde_json::json!({
            "pronto": true,
            "pessoa": enlace.sessao().person.0,
            "sessao": enlace.sessao().id.0,
        })
    );

    // As ordens chegam por uma thread que lê a entrada padrão.
    let (ordens, mut chegam) = mpsc::unbounded_channel::<String>();
    std::thread::spawn(move || {
        let mut linha = String::new();
        while std::io::stdin()
            .read_line(&mut linha)
            .is_ok_and(|lidos| lidos > 0)
        {
            if ordens.send(linha.trim().to_owned()).is_err() {
                return;
            }
            linha.clear();
        }
        let _ = ordens.send("fim".into());
    });

    let mut dito = retrato(&room);
    println!("{dito}");
    loop {
        tokio::select! {
            ordem = chegam.recv() => {
                let ordem = ordem.unwrap_or_else(|| "fim".into());
                let mut partes = ordem.split_whitespace();
                match (partes.next(), partes.next()) {
                    (Some("entrar"), Some(sala)) => {
                        let sala = VoiceRoomId(sala.parse()?);
                        enlace.entrar_na_voice_room(sala, None).await
                            .map_err(|_| anyhow::anyhow!("o enlace fechou"))?;
                        room.enter_voice_room(sala);
                    }
                    (Some("sair"), _) => {
                        enlace.sair_da_voice_room().await
                            .map_err(|_| anyhow::anyhow!("o enlace fechou"))?;
                        room.leave_voice_room();
                    }
                    (Some("fim"), _) => {
                        enlace.sair().await;
                        return Ok(());
                    }
                    _ => eprintln!("aparelho: ordem desconhecida: {ordem}"),
                }
            }
            aviso = tokio::time::timeout(Duration::from_millis(200), enlace.proximo()) => {
                match aviso {
                    Ok(Aviso::Mensagem(mensagem)) => {
                        room.apply(&mensagem);
                    }
                    Ok(Aviso::Estado { estado, .. }) => {
                        println!("{}", serde_json::json!({ "enlace": format!("{estado:?}") }));
                    }
                    Ok(_) | Err(_) => {}
                }
            }
        }
        let agora = retrato(&room);
        if agora != dito {
            println!("{agora}");
            dito = agora;
        }
    }
}
