//! A conta SEELE do lado do cliente
//! (`docs/superpowers/specs/2026-12-01-conta-seele-design.md`).
//!
//! Tudo o que a conta faz no aparelho e que o servidor de contas nunca vê:
//!
//! - [`frase`]: a chave da identidade (32 bytes) escrita como 24 palavras do
//!   BIP39 em português, e de volta, com correção de palavra e conferência.
//! - [`senha`]: Argon2id(senha, sal) → a chave de autenticação (o servidor só
//!   guarda o hash dela) e a chave do cofre (nunca sai do aparelho).
//! - [`cofre`]: a chave da identidade selada com a chave do cofre.
//! - [`listas`]: servidores, amigos, perfil, preferências e o Cloudflare da
//!   pessoa (desde a 2.0.6), cifrados por item
//!   com uma chave que sai da identidade (decisão N), com id opaco e junção
//!   por item.
//! - [`imagens`]: a foto e a capa do perfil completo, seladas com uma subchave
//!   das listas para o cofre de imagens do serviço (desde a 2.0.2).
//! - [`api`]: os tipos do contrato HTTP do serviço de contas e a assinatura
//!   das ações que a chave autoriza. O cliente HTTP em si mora em quem usa
//!   (o app e a página), não aqui.
//!
//! **Sem E/S, sem relógio e sem acaso próprio.** O crate compila para
//! `wasm32-unknown-unknown`, e a página o usa com o mesmo resultado do app: o
//! acaso chega por [`Aleatorio`] e o tempo como argumento.

#![cfg_attr(
    test,
    allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)
)]

pub mod api;
mod cifra;
pub mod cofre;
pub mod frase;
pub mod imagens;
pub mod listas;
pub mod senha;

/// A fonte de acaso, dada por quem usa o crate: no app, o `getrandom`; na
/// página, o `crypto.getRandomValues`. Tem de ser criptográfica: dela saem o
/// sal da senha, os nonces do cofre e dos itens e o sorteio das posições.
pub trait Aleatorio {
    /// Enche `destino` de bytes imprevisíveis.
    fn preencher(&mut self, destino: &mut [u8]);
}

/// A chave pública Ed25519 da identidade: é ela que **é** a conta no serviço.
pub fn chave_publica(identidade: &[u8; 32]) -> api::ChavePublica {
    let chave = ed25519_dalek::SigningKey::from_bytes(identidade);
    api::ChavePublica::from(chave.verifying_key().to_bytes())
}
