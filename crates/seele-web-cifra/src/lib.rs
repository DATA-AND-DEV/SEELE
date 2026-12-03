//! **A cifra do grupo no worker da página** (N7 do plano «a voz e a tela pela
//! nuvem»; ADR 0075): o terceiro `.wasm` da página, o `seele_web_cifra.wasm`.
//!
//! O worker da `RTCRtpScriptTransform` (`ui/nuvem-cifra-worker.js`) cifra cada
//! quadro que sai para a nuvem e decifra cada um que chega, e para isso só
//! precisa disto: a [`cifra::CifraDaPagina`] atrás de uma fronteira de bytes
//! ([`fronteira`]), e o [`vigia::Vigia`] da queda da nuvem, que olha os
//! mesmos quadros. O `seele_web.wasm` da página não leva o AES-GCM: ele só
//! guarda a chave do grupo que chega pelo controle e a repassa ao worker.
//!
//! # Onde mora o `unsafe`
//!
//! Como no `seele-web` (emenda de 08/10/2026 ao ADR 0057): `unsafe_code =
//! "deny"` na folha, e o `allow` só em [`fronteira`]. O resto é o núcleo
//! seguro, provado pelos testes nativos, e a fronteira é provada dentro do
//! `.wasm` pelo `cargo xtask web` (`xtask/web/nuvem.mjs`).

#[cfg(feature = "cego")]
pub mod cego;
pub mod cifra;
pub mod fronteira;
pub mod vigia;
