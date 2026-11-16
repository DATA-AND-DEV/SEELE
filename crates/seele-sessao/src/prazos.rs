//! **Os prazos da sessão que o desktop e o navegador contam igual**, num lugar
//! só.
//!
//! O navegador os contava com cópias escritas à mão em `sessao-web.js`; agora
//! a página os lê do `.wasm` (`sessao_prazos`, em `seele_web::fronteira`), o
//! `seele-core` os usa daqui (`seele_core::prazos`), e a FFI pelo núcleo.
//!
//! O tempo não entra aqui: são só as medidas. Quem conta é cada plataforma
//! (o `tokio` no desktop, o `setTimeout` na página).

use std::time::Duration;

/// De quanto em quanto tempo a medida do enlace é refeita (o `TICK` da FFI, e
/// a volta da medida da página).
pub const VOLTA_DA_MEDIDA: Duration = Duration::from_millis(250);

/// O prazo do aperto de mão: o `seele_proto::transport::HANDSHAKE_TIMEOUT`,
/// que já é do protocolo (`specs/02-protocolo.md`, «Handshake timeout: 10 s»).
pub const PRAZO_DO_APERTO: Duration = seele_proto::transport::HANDSHAKE_TIMEOUT;

/// Quanto se espera para ter certeza de que a recusa dos MODs chegou.
///
/// Curto porque é tempo gasto por quem já decidiu não entrar, e existe porque
/// uma recusa não confirmada é indistinguível de uma conexão que caiu.
pub const ESPERA_DA_RECUSA: Duration = Duration::from_secs(1);

/// **A folga do prazo do toque** (tarefa 16 da F7): o que quem liga espera além
/// do `prazo_s` que a sala mandou no `Tocando`.
///
/// A sala manda «ninguém atendeu» no instante em que o prazo vence, e a razão
/// ainda tem de atravessar a rede. Sem folga, quem liga desistiria no mesmo
/// instante em que ela está a caminho, e a tela diria «tempo esgotado» onde a
/// sala disse por quê.
pub const FOLGA_DO_TOQUE: Duration = Duration::from_secs(5);

#[cfg(test)]
mod testes {
    use super::*;

    /// Os números de antes da unificação: os do desktop, que a página copiava
    /// à mão (250, 10 000, 1 000 e 5 000 ms). Mudar um deles é uma decisão, e
    /// não um efeito de mover a constante.
    #[test]
    fn os_prazos_sao_os_de_antes() {
        assert_eq!(VOLTA_DA_MEDIDA, Duration::from_millis(250));
        assert_eq!(PRAZO_DO_APERTO, Duration::from_secs(10));
        assert_eq!(ESPERA_DA_RECUSA, Duration::from_secs(1));
        assert_eq!(FOLGA_DO_TOQUE, Duration::from_secs(5));
    }
}
