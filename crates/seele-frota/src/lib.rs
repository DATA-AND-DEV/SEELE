//! **A frota do SEELE** (desenho «hospedagem, nomes e Premium», pedaço C):
//! os servidores cegos do Premium, em VPS da Vultr que o SEELE aluga.
//!
//! Dois processos, um crate:
//!
//! - o **controlador** (`seele-frota`, [`controlador`]), que roda na VPS do
//!   SEELE ao lado do serviço de contas: recebe o pedido de quem tem a
//!   `CredencialPremium`, escolhe o host de menor carga, pede host novo à
//!   Vultr quando não há folga ([`vultr`], com o [`cloud_init`]), devolve o
//!   host vazio há dias, aplica a carência e grava cada servidor no serviço
//!   de contas ([`contas`]);
//! - o **agente** (`seele-frota-agente`, [`agente`]), um em cada host: roda
//!   vários `seeled --cego`, cada um com porta e pasta próprias, e informa a
//!   carga.
//!
//! Os dois falam por HTTPS com TLS mútuo Ed25519 e alfinetes ([`tls`]), pelo
//! fio de [`ordens`]. O controlador nasce **desligado** (`--frota-ligada`
//! liga): sobe, responde ao estado e recusa criar.
//!
//! O que nunca acontece aqui: o token da Vultr em registro, saída ou erro
//! ([`segredo`]); a frota ler o conteúdo de um servidor (eles são cegos, e o
//! convite de dono passa pela frota uma vez só, a caminho de quem pediu).

#![cfg_attr(
    test,
    allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)
)]

pub mod agente;
pub mod aparencia;
pub mod arquivo;
pub mod cliente_do_agente;
pub mod cloud_init;
pub mod contas;
pub mod controlador;
pub mod http;
pub mod mods_do_dono;
pub mod ordens;
pub mod segredo;
#[cfg(any(test, feature = "de-mentira"))]
pub mod teste;
pub mod tls;
pub mod vultr;
