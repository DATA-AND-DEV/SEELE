//! SEELE wire protocol.
//!
//! This crate owns every byte that crosses the network: control frames, text
//! frames and the media datagram header. It is the only place where the wire
//! format is defined, and it depends on no other crate in the workspace
//! (see `specs/01-arquitetura.md`).
//!
//! Two rules shape everything here:
//!
//! - **Every error reason is an enum.** No free-form string ever reaches an
//!   interface; the shell decides how to present each variant
//!   (`specs/02-protocolo.md`). Error types carry the numbers and identifiers a
//!   shell needs to build its own localised message, so that nothing below the
//!   shell has to format text — see ADR 0012. `thiserror` `Display` output
//!   exists for `tracing` and for developers, not for the interface.
//! - **Every network input is size-limited before allocating**
//!   (`specs/08-seguranca.md`). This crate is the untrusted-input surface of the
//!   whole system and is fuzzed accordingly — see `fuzz/`.

#![cfg_attr(
    test,
    allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)
)]

pub mod aparencia_publica;
pub mod assinatura;
pub mod attachment;
pub mod cargos;
pub mod cego;
pub mod chamada;
pub mod cifra_de_midia;
pub mod codigo;
pub mod codigo_do_servidor;
pub mod conjunto_de_mods;
pub mod control;
pub mod credencial_premium;
pub mod degraus;
pub mod encontro;
pub mod ids;
pub mod imagem;
pub mod maquina;
pub mod media;
pub mod midia_de_mod;
pub mod mods;
pub mod nome_do_servidor;
pub mod nuvem;
pub mod pack;
pub mod perfil;
pub mod prefixo;
pub mod quadro;
pub mod quem_tem_a_chave;
pub mod repasse_de_amigo;
pub mod screen;
pub mod selo_do_perfil;
pub mod selo_do_servidor;
pub mod signal;
pub mod stream;
pub mod transport;
pub mod tunel;
pub mod uri;
pub mod version;
pub mod vocabulario;
pub mod volume;

pub use control::{ClientMessage, ControlError, ServerMessage};
pub use ids::{ChannelId, PersonId, ScreenId, SessionId, Ssrc, VoiceRoomId};
pub use media::{
    MediaError, MediaHeader, HEADER_LEN, MAX_DATAGRAM_LEN, MAX_PAYLOAD_LEN, MEDIA_HEADER_VERSION,
};
pub use signal::{Signal, SignalBand, SyncInputs};
pub use stream::{StreamType, StreamTypeError, RESERVED_TYPE, STREAM_TYPE_LEN};
pub use version::{
    oldest_supported_version, Faixa, Incompatible, FAIXA, PROTOCOL_VERSION, VERSAO_MINIMA,
};
