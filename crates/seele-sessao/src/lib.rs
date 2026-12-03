//! A sessão como o servidor a conta: o `Room`, que dobra as mensagens do
//! servidor, a porta do assento (`assento`) e o que chega na entrada
//! (`SessionInfo`).
//!
//! # Por que um crate à parte
//!
//! Para o navegador montar o mesmo retrato que o desktop (ADR 0057, Tarefa 2.2
//! da F4). O `Room` sempre foi puro (nenhum relógio, rede, disco, áudio ou
//! vídeo), mas morava no `seele-core`, que puxa o quinn, o tokio, o Opus e o
//! OpenH264 e não compila para o `wasm32-unknown-unknown`. Aqui ele depende só
//! do protocolo, e o `cargo xtask web` o compila para o navegador a cada vez.
//!
//! O `seele-core` reexporta os três (`seele_core::state`, `seele_core::assento`
//! e `seele_core::client::SessionInfo`): quem os usava não mudou. E o
//! `retrato` (a fase 2): os tipos de vista e a projeção do `Snapshot`, que o
//! desktop e o navegador montam com as mesmas funções. O que no
//! `Room` dependia do vídeo, o `teto_de_video`, ficou no `seele-core`, ao lado
//! do teto (`seele_core::tela::TetoDaSala`).
//!
//! A regra de quais despedidas acabam a sessão (`despedida`) mora aqui pelo
//! mesmo motivo, e o `seele-core` a reexporta também: o `Room` e o motor do
//! enlace a chamam, e uma regra só não tem como discordar de si mesma
//! (pendência 61, lote P61 da F5).
//!
//! E a conferência de quem atendeu uma ligação pelo código (`confere_codigo`,
//! ADR 0068), que o desktop e o navegador faziam cada um com uma cópia da
//! conta: os dois chamam a mesma função, com o Ed25519 deles. E o que um
//! texto colado é (`entrada`), que a página relia em JavaScript, e os prazos
//! que a página copiava à mão (`prazos`). E a recusa de uma entrada como a
//! casca a lê (`recusa`), que a FFI traduzia por uma regra e a página montava
//! à mão num JSON igual. E o aperto de mão de quem entra (`aperto`): o que
//! cada quadro do servidor quer dizer em cada ponto, que o desktop e a página
//! decidiam cada um com a sua cópia da ordem. E os comandos da sessão
//! (`comandos`): o que cada pedido da casca confere, engole ou recusa antes de
//! sair, e qual mensagem sai, que a FFI e a página escreviam cada uma de novo.

#![cfg_attr(
    test,
    allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)
)]

use seele_proto::ids::{PersonId, SessionId, Ssrc};

pub mod aperto;
pub mod assento;
pub mod base64;
pub mod battery;
pub mod cargos;
pub mod catalogo;
/// O chaveiro do servidor cego (ADR 0076). Atrás da feature `cego`: o
/// `seele_web.wasm` (que tem teto) não o leva; a página o usa pelo
/// `seele_web_cifra.wasm`.
#[cfg(feature = "cego")]
pub mod cego;
pub mod comandos;
pub mod confere_codigo;
pub mod despedida;
pub mod dobra;
pub mod entrada;
pub mod escolhidos;
pub mod mencao;
#[cfg(feature = "reducao")]
pub mod midia_de_mod;
pub mod mods;
pub mod nome_do_anexo;
pub mod perfil;
pub mod prazos;
pub mod preview;
pub mod recusa;
#[cfg(feature = "reducao")]
pub mod reducao;
pub mod retrato;
pub mod sala_cega;
pub mod search;
pub mod som;
pub mod state;
pub mod transferencia;
pub mod volta;

/// Everything the server told us on the way in.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionInfo {
    /// Session identifier.
    pub id: SessionId,
    /// Which person this connection is.
    pub person: PersonId,
    /// The media source the server assigned. Gap G1.
    pub ssrc: Ssrc,
    /// What the server is called.
    pub server: String,
    /// Voice channels visible to us.
    pub voice_rooms: Vec<seele_proto::control::VoiceRoomInfo>,
    /// Text channels visible to us.
    ///
    /// Carried through rather than dropped: an interface that knows the voice_rooms
    /// but not the Channels can only ever open whichever Channel it was started with.
    pub channels: Vec<seele_proto::control::ChannelInfo>,
    /// What this person may do, as PERMISSIONS resolved it.
    ///
    /// So a shell can decide whether to offer a control at all. **Convenience,
    /// never enforcement** — `specs/08-seguranca.md` puts the security in the
    /// server refusing, and it refuses again whatever this list says.
    pub permissions: Vec<seele_proto::control::Permission>,
}
