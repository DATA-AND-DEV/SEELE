//! **A voz e a tela pela nuvem de quem hospeda** (ADR 0075, plano N5): o
//! servidor conduz a sessão de cada membro no SFU da Cloudflare de quem
//! hospeda, entrega a chave do grupo e conta o uso.
//!
//! - [`chave`]: o chaveiro do grupo (a época, a troca, os remetentes);
//! - [`conducao`]: a regra inteira, pura: eventos entram, efeitos saem.

pub mod chave;
pub mod conducao;
