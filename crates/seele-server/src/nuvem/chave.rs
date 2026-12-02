//! **O chaveiro do grupo** (ADR 0075): a chave da época atual, a troca, e os
//! remetentes das faixas publicadas.
//!
//! # Os remetentes nunca recomeçam
//!
//! O nonce da cifra é o remetente seguido do contador
//! (`seele_proto::cifra_de_midia`). Uma faixa já publicada **continua com o
//! seu remetente depois da troca de chave**: quem publica passa a cifrar com
//! a chave nova e o mesmo remetente, e o contador recomeça sob ela. Se a
//! numeração recomeçasse na época nova, a próxima faixa publicada ganharia o
//! remetente de uma que já cifra com a chave nova, e o nonce se repetiria.
//! Por isso o chaveiro **nunca** chama `AtribuidorDeRemetentes::nova_epoca`:
//! um remetente não se repete enquanto o servidor estiver de pé, sob chave
//! nenhuma. São 2³² faixas por vida do processo.

use std::time::{Duration, Instant};

use seele_proto::cifra_de_midia::{AtribuidorDeRemetentes, ChaveDaEpoca};
use seele_proto::control::ServerMessage;

/// De quanto em quanto tempo a época troca sozinha (o desenho: «e a cada
/// hora»).
pub const TROCA_PERIODICA: Duration = Duration::from_secs(60 * 60);

/// O chaveiro de um servidor.
pub struct Chaveiro {
    atual: ChaveDaEpoca,
    desde: Instant,
    remetentes: AtribuidorDeRemetentes,
}

impl std::fmt::Debug for Chaveiro {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Chaveiro")
            .field("epoca", &self.atual.epoca)
            .finish_non_exhaustive()
    }
}

/// O sistema não deu bytes aleatórios para a chave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SemAcaso;

impl Chaveiro {
    /// Um chaveiro com a época 0 sorteada agora.
    ///
    /// # Errors
    ///
    /// [`SemAcaso`] se o sistema não entregar bytes aleatórios.
    pub fn novo(agora: Instant) -> Result<Self, SemAcaso> {
        Ok(Self {
            atual: ChaveDaEpoca::nova(0).map_err(|_| SemAcaso)?,
            desde: agora,
            remetentes: AtribuidorDeRemetentes::novo(0),
        })
    }

    /// A época atual.
    #[must_use]
    pub fn epoca(&self) -> u32 {
        self.atual.epoca
    }

    /// A chave atual (quem hospeda a usa para decifrar o que repassa aos
    /// membros antigos).
    #[must_use]
    pub fn atual(&self) -> &ChaveDaEpoca {
        &self.atual
    }

    /// A mensagem que entrega a chave atual a um membro.
    #[must_use]
    pub fn para_o_fio(&self) -> ServerMessage {
        let (epoca, chave) = self.atual.para_o_fio();
        ServerMessage::ChaveDoGrupo { epoca, chave }
    }

    /// Troca de época: chave nova sorteada, época seguinte. Os remetentes
    /// **não** recomeçam (ver o doc do módulo).
    ///
    /// # Errors
    ///
    /// [`SemAcaso`]; o chaveiro fica como estava.
    pub fn trocar(&mut self, agora: Instant) -> Result<(), SemAcaso> {
        let epoca = self.atual.epoca.wrapping_add(1);
        self.atual = ChaveDaEpoca::nova(epoca).map_err(|_| SemAcaso)?;
        self.desde = agora;
        Ok(())
    }

    /// Se a época atual já tem [`TROCA_PERIODICA`].
    #[must_use]
    pub fn venceu(&self, agora: Instant) -> bool {
        agora.saturating_duration_since(self.desde) >= TROCA_PERIODICA
    }

    /// Um remetente que nunca saiu neste servidor. `None` quando os 2³²
    /// acabaram.
    pub fn remetente(&mut self) -> Option<u32> {
        self.remetentes.atribuir()
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use seele_proto::cifra_de_midia::{Carga, Cifrador, Decifrador};

    #[test]
    fn a_troca_sobe_a_epoca_e_sorteia_outra_chave() {
        let agora = Instant::now();
        let mut chaveiro = Chaveiro::novo(agora).unwrap();
        let antes = chaveiro.atual().clone();
        chaveiro.trocar(agora).unwrap();
        assert_eq!(chaveiro.epoca(), antes.epoca + 1);
        assert_ne!(chaveiro.atual().chave, antes.chave);
    }

    #[test]
    fn a_epoca_vence_depois_de_uma_hora() {
        let agora = Instant::now();
        let mut chaveiro = Chaveiro::novo(agora).unwrap();
        assert!(!chaveiro.venceu(agora + TROCA_PERIODICA - Duration::from_secs(1)));
        assert!(chaveiro.venceu(agora + TROCA_PERIODICA));
        chaveiro.trocar(agora + TROCA_PERIODICA).unwrap();
        assert!(!chaveiro.venceu(agora + TROCA_PERIODICA + Duration::from_secs(1)));
    }

    #[test]
    fn os_remetentes_nao_recomecam_na_troca() {
        let agora = Instant::now();
        let mut chaveiro = Chaveiro::novo(agora).unwrap();
        let primeiro = chaveiro.remetente().unwrap();
        chaveiro.trocar(agora).unwrap();
        let segundo = chaveiro.remetente().unwrap();
        assert_ne!(primeiro, segundo);
    }

    #[test]
    fn a_mensagem_leva_a_chave_atual() {
        let chaveiro = Chaveiro::novo(Instant::now()).unwrap();
        let ServerMessage::ChaveDoGrupo { epoca, chave } = chaveiro.para_o_fio() else {
            panic!("não é a chave do grupo");
        };
        assert_eq!(epoca, chaveiro.epoca());
        assert_eq!(chave.0, chaveiro.atual().chave);
    }

    /// O cenário do doc do módulo: quem já publicava troca de chave mantendo o
    /// remetente, e quem publica depois da troca ganha outro. Os dois cifram
    /// sob a chave nova sem repetir nonce, e quem recebe decifra os dois.
    #[test]
    fn quem_ja_publicava_e_quem_publica_depois_da_troca_nao_colidem() {
        let agora = Instant::now();
        let mut chaveiro = Chaveiro::novo(agora).unwrap();
        let velho = chaveiro.remetente().unwrap();
        chaveiro.trocar(agora).unwrap();
        let novo = chaveiro.remetente().unwrap();
        let chave = chaveiro.atual().clone();
        let mut a = Cifrador::novo(&chave, velho);
        let mut b = Cifrador::novo(&chave, novo);
        let qa = a.cifrar(Carga::Voz, b"de quem ja publicava").unwrap();
        let qb = b.cifrar(Carga::Voz, b"de quem publicou agora").unwrap();
        let mut decifrador = Decifrador::com_chaves(&[chave]);
        assert_eq!(
            decifrador.decifrar(Carga::Voz, velho, &qa).unwrap(),
            b"de quem ja publicava"
        );
        assert_eq!(
            decifrador.decifrar(Carga::Voz, novo, &qb).unwrap(),
            b"de quem publicou agora"
        );
    }
}
