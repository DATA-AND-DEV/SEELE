//! **Por qual relay o caminho desta sessão anda, para a tela** (plano de
//! alcance, onda 4, parte C): «pelo seu relay», «pelo relay de quem hospeda»,
//! «pela ponte de Maria» — e nada quando é direto.
//!
//! O par do ICE já diz quando o candidato **local** é um relay (a Cloudflare
//! de quem liga ou o repasse de um amigo, [`Enlace::relay_do_caminho`]). O
//! relay de quem hospeda é o candidato **remoto**: quem liga não alocou nada, e
//! só sabe que o caminho anda por ele porque o endereço do par é um dos que o
//! anfitrião mandou na linha `RELAY` do `AQUI` (onda 3, parte H). Esses
//! endereços ficam guardados na sessão ([`super::de_volta_pelo_relay`]), e a
//! volta da bateria acrescenta os que ela recebe ([`anotar_os_do_anfitriao`]):
//! o anfitrião pode alocar outro endereço na volta.

use std::net::SocketAddr;

use super::{de_volta_pelo_relay::RelayDividido, mesmo_endereco, Enlace, OrigemDoRelay};

/// Por qual relay o caminho anda, como a tela o diz. Ver o módulo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RelayNoCaminho {
    /// O relay da Cloudflare **desta** máquina («pelo seu relay»).
    SuaCloudflare,
    /// O repasse do PC de um amigo de quem liga («pela ponte de Maria»).
    PonteDeAmigo {
        /// O nome do amigo, como quem liga o guarda.
        nome: String,
    },
    /// O relay da Cloudflare de quem hospeda («pelo relay de quem hospeda»):
    /// quem liga não alocou nada.
    DeQuemHospeda,
    /// O retransmissor do SEELE (Premium, desenho de 03/12/2026, pedaço D):
    /// «pelo retransmissor do SEELE».
    DoSeele,
}

impl Enlace {
    /// **Por qual relay o caminho de agora anda**, para a tela. `None` é
    /// direto (ou não se sabe), e aí a tela não diz nada.
    ///
    /// O relay desta máquina vence o do anfitrião quando o ICE escolheu os
    /// dois: é por ele que esta máquina manda, e é ele que soma no teto dela.
    #[must_use]
    pub fn relay_no_caminho(&self) -> Option<RelayNoCaminho> {
        let visto = self.par.lock().ok()?.clone()?;
        match visto.relay {
            Some(OrigemDoRelay::SuaCloudflare) => Some(RelayNoCaminho::SuaCloudflare),
            Some(OrigemDoRelay::Repasse { nome }) => Some(RelayNoCaminho::PonteDeAmigo { nome }),
            Some(OrigemDoRelay::DoSeele) => Some(RelayNoCaminho::DoSeele),
            None => self
                .relay_da_sessao
                .lock()
                .ok()?
                .do_anfitriao
                .iter()
                .any(|relay| mesmo_endereco(*relay, visto.endereco))
                .then_some(RelayNoCaminho::DeQuemHospeda),
        }
    }
}

/// Acrescenta à sessão os endereços no relay de quem hospeda que um `AQUI` da
/// volta trouxe, sem repetir. Só acrescenta: um endereço antigo do anfitrião
/// nunca vira o de outra pessoa.
pub(super) fn anotar_os_do_anfitriao(relay_da_sessao: &RelayDividido, relays: &[SocketAddr]) {
    if relays.is_empty() {
        return;
    }
    if let Ok(mut guardado) = relay_da_sessao.lock() {
        for relay in relays {
            if !guardado
                .do_anfitriao
                .iter()
                .any(|ja| mesmo_endereco(*ja, *relay))
            {
                guardado.do_anfitriao.push(*relay);
            }
        }
    }
}
