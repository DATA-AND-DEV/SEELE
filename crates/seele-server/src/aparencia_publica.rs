//! **A aparência pública, atendida antes de qualquer sessão** (ADR 0080).
//!
//! Quem quer só desenhar o cartão de um servidor em que ainda não entrou manda
//! `ClientMessage::PedirAparencia` no lugar do `Hello`. Este módulo responde
//! com o nome e as referências das imagens, e atende, na mesma conexão, só os
//! pedidos `LerDoBanner` e `LerDoIcone` do fluxo de imagem
//! (`aparencia_publica::FLUXOS_DE_IMAGEM` no máximo, por
//! `aparencia_publica::PRAZO_DOS_FLUXOS`). Depois fecha.
//!
//! Nada aqui cria pessoa, conta, pedido na portaria ou uso de convite. O balde
//! de antes de autenticar já foi gasto em `session::serve`, como numa entrada.
//!
//! # O que sai
//!
//! Só o que o cartão desenha: o nome, o ícone PNG (sem os bytes, se quem pede
//! já tem aquele hash), o ícone animado e o banner, por referência. Num
//! servidor cego (ADR 0076), nada do conteúdo passa por aqui. Com a aparência
//! escondida pelo dono, a resposta é `aparencia: None`, e nenhum fluxo é
//! atendido.

use std::sync::Arc;

use anyhow::Result;
use seele_proto::aparencia_publica::{
    AparenciaPublica, IconePublico, FLUXOS_DE_IMAGEM, PRAZO_DOS_FLUXOS,
};
use seele_proto::control::{ServerMessage, Validate};
use seele_proto::volume::{PedidoDeImagem, RespostaDeImagem};

use crate::server::Server;

/// O que se mostra de si, lido do banco, ou `None` se o dono escondeu.
///
/// Uma imagem que não passa na conferência do protocolo é tirada da resposta,
/// em vez de derrubar o pedido, como no anúncio depois do `Session`: uma
/// decoração nunca custa a conversa.
///
/// # Errors
///
/// Falha se o banco não responder.
pub fn ler_do_banco(
    db: &crate::persistence::Persistence,
    nome_padrao: &str,
    ja_tem: &[[u8; 32]],
) -> Result<Option<AparenciaPublica>> {
    use crate::persistence::aparencia;
    if !aparencia::aparencia_publica(db)? {
        return Ok(None);
    }
    let nome = aparencia::nome(db, nome_padrao)?;
    let icone = aparencia::icone(db)?
        .filter(|png| seele_proto::control::check_server_icon(Some(png)).is_ok())
        .map(|png| {
            let hash = aparencia::hash_do_png(&png);
            IconePublico {
                hash,
                png: (!ja_tem.contains(&hash)).then_some(png),
            }
        });
    let mut publica = AparenciaPublica {
        nome,
        icone,
        icone_animado: aparencia::icone_animado(db)?,
        banner: aparencia::banner(db)?,
    };
    // Cada parte conferida sozinha: a que não passa sai, e o resto fica.
    let tiradores: [fn(&mut AparenciaPublica); 3] = [
        |a: &mut AparenciaPublica| a.banner = None,
        |a: &mut AparenciaPublica| a.icone_animado = None,
        |a: &mut AparenciaPublica| a.icone = None,
    ];
    for tirar in tiradores {
        if seele_proto::aparencia_publica::conferir(&publica).is_ok() {
            break;
        }
        tirar(&mut publica);
    }
    if seele_proto::aparencia_publica::conferir(&publica).is_err() {
        // Só o nome pode ter sobrado, e um nome que não passa é o de uma linha
        // escrita à mão: vale o da configuração.
        publica.nome = nome_padrao.to_owned();
    }
    Ok(Some(publica))
}

/// Responde o pedido e atende os fluxos de imagem, e volta quando a conversa
/// acabou: quem pediu fechou, os fluxos acabaram, ou o prazo passou.
///
/// `versao` é o número negociado com a faixa do pedido: é nele que a resposta
/// sai.
///
/// # Errors
///
/// A escrita da resposta que não saiu.
pub async fn atender(
    server: &Arc<Server>,
    connection: &crate::transporte::Conexao,
    send: &mut crate::transporte::Envio,
    nome_padrao: &str,
    versao: u8,
    ja_tem: &[[u8; 32]],
) -> Result<()> {
    let aparencia = {
        let guard = server.persistence.lock().await;
        ler_do_banco(&guard, nome_padrao, ja_tem).unwrap_or_else(|erro| {
            // Um banco que não responde não mostra nada, como o dono que
            // escondeu: melhor o cartão sem banner que um erro a quem bate.
            tracing::warn!(%erro, "a aparência pública não se leu do banco");
            None
        })
    };
    let resposta = ServerMessage::AparenciaPublica {
        aparencia: aparencia.clone(),
    };
    debug_assert!(resposta.validate().is_ok());
    crate::frame::write_em(send, versao, &resposta).await?;
    tracing::debug!(
        peer = %connection.remote_address(),
        publica = aparencia.is_some(),
        "aparência pública atendida antes da sessão"
    );

    // Só as imagens que a resposta citou podem ser pedidas.
    let citadas: Vec<[u8; 32]> = aparencia
        .iter()
        .flat_map(|a| [a.banner, a.icone_animado])
        .flatten()
        .map(|imagem| imagem.hash)
        .collect();
    if citadas.is_empty() {
        return Ok(());
    }
    let prazo = tokio::time::Instant::now() + PRAZO_DOS_FLUXOS;
    for _ in 0..FLUXOS_DE_IMAGEM {
        let Ok(Ok((mut envio, mut entrada))) =
            tokio::time::timeout_at(prazo, connection.accept_bi()).await
        else {
            break;
        };
        let _ = envio.set_priority(-10);
        let atendido = tokio::time::timeout_at(
            prazo,
            atender_imagem(server, versao, &citadas, &mut envio, &mut entrada),
        )
        .await;
        match atendido {
            Ok(Ok(())) => {}
            Ok(Err(erro)) => tracing::debug!(%erro, "fluxo da aparência pública interrompido"),
            Err(_) => {
                tracing::debug!("prazo da aparência pública esgotado");
                break;
            }
        }
    }
    Ok(())
}

/// Um fluxo de imagem da conversa de aparência: só `LerDoBanner` e
/// `LerDoIcone`, e só de um hash que a resposta citou. Todo o resto recebe
/// `pedido-desconhecido`, sem ler mais nada.
async fn atender_imagem(
    server: &Arc<Server>,
    versao: u8,
    citadas: &[[u8; 32]],
    envio: &mut crate::transporte::Envio,
    entrada: &mut crate::transporte::Recebe,
) -> Result<()> {
    let pedido: PedidoDeImagem = crate::frame::read(entrada).await?;
    let arquivo = match pedido {
        PedidoDeImagem::LerDoBanner { hash } if citadas.contains(&hash) => {
            crate::perfis::imagens::atender_leitura_do_banner(server, hash).await
        }
        PedidoDeImagem::LerDoIcone { hash } if citadas.contains(&hash) => {
            crate::perfis::imagens::atender_leitura_do_icone(server, hash).await
        }
        _ => Err(anyhow::anyhow!("pedido-desconhecido")),
    };
    match arquivo {
        Ok(mut arquivo) => {
            let bytes = arquivo.metadata().await?.len();
            crate::frame::write_em(envio, versao, &RespostaDeImagem { erro: None, bytes }).await?;
            tokio::io::copy(&mut arquivo, envio).await?;
        }
        Err(erro) => {
            crate::frame::write_em(
                envio,
                versao,
                &RespostaDeImagem {
                    erro: Some(erro.to_string().chars().take(512).collect()),
                    bytes: 0,
                },
            )
            .await?;
        }
    }
    envio.finish()?;
    Ok(())
}
