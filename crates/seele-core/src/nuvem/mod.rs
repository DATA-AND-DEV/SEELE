//! **A nuvem de voz e tela de quem hospeda** (desenho «a voz e a tela pela
//! nuvem», plano N4): o SFU do Cloudflare Realtime **na conta de quem hospeda**.
//!
//! Só quem hospeda fala com a Cloudflare: guarda o App ID e o segredo do SFU,
//! cria as sessões e publica e assina as faixas em nome de cada membro, e conta
//! o uso do mês. Os membros nunca recebem o segredo.
//!
//! As peças que o `seeled` também usa moram no crate folha `seele-nuvem` (o
//! servidor não vê o núcleo, ADR 0002); aqui fica o lado do app:
//!
//! - [`api`]: o cliente da API HTTPS do SFU ([`api::ClienteDoSfu`]), do
//!   `seele-nuvem`;
//! - [`credencial`]: o App ID e o segredo, guardados no mesmo arquivo e com o
//!   mesmo cuidado da chave do relay ([`crate::relay_cloudflare`]), o aceite e
//!   a criação do app pelo token;
//! - [`uso`]: o uso do mês e o teto, **um só para o relay e o SFU**, com a
//!   regra do `seele-nuvem`.

pub use seele_nuvem::api;
pub mod credencial;
pub mod membro;
pub mod uso;
