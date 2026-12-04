//! **A frota do SEELE** (desenho «hospedagem, nomes e Premium», pedaço C).

#![cfg_attr(
    test,
    allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)
)]

pub mod segredo;
#[cfg(any(test, feature = "de-mentira"))]
pub mod teste;
pub mod vultr;
