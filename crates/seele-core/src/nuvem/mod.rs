//! **A nuvem de voz e tela de quem hospeda** (desenho «a voz e a tela pela
//! nuvem», plano N4): o SFU do Cloudflare Realtime **na conta de quem hospeda**.
//!
//! Só quem hospeda fala com a Cloudflare: guarda o App ID e o segredo do SFU,
//! cria as sessões e publica e assina as faixas em nome de cada membro, e conta
//! o uso do mês. Os membros nunca recebem o segredo.
//!
//! - [`api`]: o cliente da API HTTPS do SFU ([`api::ClienteDoSfu`]);
//! - [`credencial`]: o App ID e o segredo, guardados no mesmo arquivo e com o
//!   mesmo cuidado da chave do relay ([`crate::relay_cloudflare`]), e o aceite;
//! - [`uso`]: o uso do mês e o teto, **um só para o relay e o SFU**.

pub mod api;
pub mod credencial;
#[cfg(test)]
pub(crate) mod teste;
pub mod uso;
