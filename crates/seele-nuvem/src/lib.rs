//! **A nuvem de voz e tela de quem hospeda** (desenho «a voz e a tela pela
//! nuvem», plano N4): o SFU do Cloudflare Realtime **na conta de quem hospeda**.
//!
//! Só quem hospeda fala com a Cloudflare: guarda o App ID e o segredo do SFU,
//! cria as sessões e publica e assina as faixas em nome de cada membro, e conta
//! o uso do mês. Os membros nunca recebem o segredo.
//!
//! Folha, sem nenhum crate da casa: o app (pelo `seele-core`, que guarda o teto
//! único do relay e da nuvem no arquivo dele) e o `seeled` (`--nuvem
//! <arquivo>`, que não vê o `seele-core`, ADR 0002) usam as mesmas peças:
//!
//! - [`api`]: o cliente da API HTTPS do SFU ([`api::ClienteDoSfu`]);
//! - [`credencial`]: o App ID e o segredo, como ficam no arquivo, e a leitura
//!   do arquivo ([`credencial::ler`]);
//! - [`uso`]: a regra pura do uso — o mês, o maior entre o estimado e o
//!   relatado, os 90% do teto.

#![cfg_attr(
    test,
    allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)
)]

pub mod api;
pub mod credencial;
#[cfg(any(test, feature = "api-de-mentira"))]
pub mod teste;
pub mod uso;
