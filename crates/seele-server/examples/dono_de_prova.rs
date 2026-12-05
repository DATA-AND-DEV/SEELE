//! **O dono, pelo fio de verdade, para a prova da aparência na frota**
//! (2.0.5): o que o app manda quando o dono troca o nome e o ícone, sem o app.
//!
//!     cargo run -p seele-server --example dono_de_prova -- \
//!         <endereço> <convite> <semente-hex64> <nome> <ícone.png> [<nome esperado>]
//!
//! Entra num `seeled` no ar com o convite do dono (a chave sai da semente),
//! manda `RenameServer` e `SetServerIcon` (o PNG do arquivo, como o app
//! depois da redução) e espera o servidor difundir os dois. Com o `<nome
//! esperado>`, **continua conectado** até ouvir o servidor anunciar esse nome
//! (o da ordem do painel, aplicada pela caixa `ordens-do-dono/`): é a prova de
//! que quem está conectado vê na hora.
//!
//! Uma linha JSON por passo na saída: `{"entrou": true}`, `{"aplicado":
//! true}`, `{"viu": "<nome>", "icone": bool, "banner": bool}`. Sai com erro se
//! o servidor recusa ou se o prazo (60 s por espera) passa.
//!
//! **Não é o app**: sem a sessão, sem o cofre e sem a redução de imagem (o
//! PNG vai como está, então tem de caber no teto do ícone).

#![allow(clippy::print_stdout, reason = "a saída é o contrato com a prova")]

use std::net::SocketAddr;
use std::time::Duration;

use anyhow::{bail, Context as _, Result};
use ed25519_dalek::{Signer as _, SigningKey};
use seele_enlace::{Discagem, Pino, Ponta};
use seele_proto::control::{ClientMessage, ServerMessage};
use seele_server::frame;

const PRAZO: Duration = Duration::from_secs(60);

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

#[tokio::main]
async fn main() -> Result<()> {
    let argumentos: Vec<String> = std::env::args().skip(1).collect();
    let [endereco, convite, semente_hex, nome, icone, resto @ ..] = argumentos.as_slice() else {
        bail!("uso: dono_de_prova <endereço> <convite> <semente-hex64> <nome> <ícone.png> [<nome esperado>]");
    };
    let endereco: SocketAddr = endereco.parse()?;
    let semente = semente(semente_hex)?;
    let chave = SigningKey::from_bytes(&semente);
    let png = std::fs::read(icone)?;
    let esperado = resto.first().cloned();

    let local = if endereco.is_ipv6() {
        SocketAddr::from((std::net::Ipv6Addr::LOCALHOST, 0))
    } else {
        SocketAddr::from(([127, 0, 0, 1], 0))
    };
    let ponta = Ponta::abrir(local, None).await?;
    let conexao = ponta
        .discar(Discagem::nova(vec![endereco], Pino::Qualquer))
        .await
        .context("a discagem ao seeled falhou")?;
    let (mut envio, mut recebe) = conexao.controle().context("sem o ctl")?;
    let publica = seele_proto::cego::ChaveDeEnvelope::da_semente(&semente).publica();
    let material = seele_proto::cego::material(
        &publica,
        &chave
            .sign(&seele_proto::cego::o_que_se_assina(&publica))
            .to_bytes(),
    );
    frame::write(
        &mut envio,
        &ClientMessage::Hello {
            faixa: seele_proto::version::Faixa {
                minima: seele_proto::version::VERSAO_MINIMA,
                maxima: seele_proto::version::PROTOCOL_VERSION,
            },
            client: "dono-de-prova".into(),
            nickname: "dona".into(),
            public_key: chave.verifying_key().to_bytes().to_vec(),
            join_secret: Some(convite.clone()),
            material_e2ee: Some(material),
            apis_de_mod: seele_proto::mods::APIS_ACEITAS.to_vec(),
        },
    )
    .await?;
    loop {
        match tokio::time::timeout(PRAZO, frame::read::<ServerMessage>(&mut recebe)).await?? {
            ServerMessage::Challenge { nonce } => {
                let nonce: [u8; 32] = nonce
                    .as_slice()
                    .try_into()
                    .context("o desafio tem 32 bytes")?;
                let prova = seele_proto::assinatura::prova_de_cliente_2(
                    &conexao.impressao_dtls_do_par(),
                    &conexao.impressao_dtls_local(),
                    &nonce,
                );
                frame::write(
                    &mut envio,
                    &ClientMessage::Response {
                        proof: chave.sign(&prova).to_bytes().to_vec(),
                    },
                )
                .await?;
            }
            ServerMessage::Session { .. } => break,
            ServerMessage::Disconnecting { reason } => bail!("recusado: {reason:?}"),
            _ => {}
        }
    }
    println!("{}", serde_json::json!({ "entrou": true }));

    // O que o app manda.
    frame::write(
        &mut envio,
        &ClientMessage::RenameServer { name: nome.clone() },
    )
    .await?;
    frame::write(
        &mut envio,
        &ClientMessage::SetServerIcon { icon: Some(png) },
    )
    .await?;
    let (mut nome_ok, mut icone_ok) = (false, false);
    while !(nome_ok && icone_ok) {
        match tokio::time::timeout(PRAZO, frame::read::<ServerMessage>(&mut recebe)).await?? {
            ServerMessage::ServerRenamed { name } if &name == nome => nome_ok = true,
            ServerMessage::ServerIconChanged { icon: Some(_) } => icone_ok = true,
            ServerMessage::Alert { .. } | ServerMessage::Disconnecting { .. } => {
                bail!("o servidor recusou a troca")
            }
            _ => {}
        }
    }
    println!("{}", serde_json::json!({ "aplicado": true }));

    // A ordem do painel, ouvida por quem está conectado.
    if let Some(esperado) = esperado {
        let (mut icone, mut banner) = (false, false);
        loop {
            match tokio::time::timeout(PRAZO, frame::read::<ServerMessage>(&mut recebe)).await?? {
                ServerMessage::ServerIconChanged { .. }
                | ServerMessage::ServerIconImageChanged { .. } => icone = true,
                ServerMessage::ServerBannerChanged { .. } => banner = true,
                ServerMessage::ServerRenamed { name } if name == esperado => {
                    // O nome vem primeiro; as imagens, logo depois.
                    let fim = tokio::time::Instant::now() + Duration::from_secs(3);
                    while let Ok(Ok(m)) =
                        tokio::time::timeout_at(fim, frame::read::<ServerMessage>(&mut recebe))
                            .await
                    {
                        match m {
                            ServerMessage::ServerIconChanged { .. }
                            | ServerMessage::ServerIconImageChanged { .. } => icone = true,
                            ServerMessage::ServerBannerChanged { .. } => banner = true,
                            _ => {}
                        }
                        if icone && banner {
                            break;
                        }
                    }
                    println!(
                        "{}",
                        serde_json::json!({ "viu": name, "icone": icone, "banner": banner })
                    );
                    break;
                }
                _ => {}
            }
        }
    }
    drop(conexao);
    drop(ponta);
    Ok(())
}
