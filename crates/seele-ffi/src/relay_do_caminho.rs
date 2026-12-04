//! **Por qual relay a conversa anda, para a tela da ligação** (plano de
//! alcance, onda 4, parte C): «pelo seu relay», «pelo relay de quem hospeda»,
//! «pela ponte de Maria». Nada quando é direto: `None` no retrato.
//!
//! O núcleo decide ([`seele_core::enlace::RelayNoCaminho`]); aqui é só a forma
//! que atravessa a ponte, com um `tipo` estável que a casca casa com as frases
//! dela (`FRASES_DO_RELAY_DO_CAMINHO`, em `frases.js`), e o nome do amigo
//! quando é a ponte de um. Nenhum endereço, credencial ou número da rede: o
//! nome do amigo é o que quem liga guardou na agenda, e o do anfitrião a casca
//! tira do `server` do retrato.

/// Por qual relay o caminho anda. Ver o módulo.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "tipo")]
pub enum RelayDoCaminho {
    /// O relay da Cloudflare desta máquina.
    SeuRelay,
    /// O relay da Cloudflare de quem hospeda: quem liga não alocou nada.
    DeQuemHospeda,
    /// O repasse do PC de um amigo de quem liga.
    Ponte {
        /// O nome do amigo, como quem liga o guarda.
        nome: String,
    },
    /// O retransmissor do SEELE (Premium, desenho de 03/12/2026, pedaço D).
    DoSeele,
}

impl RelayDoCaminho {
    /// O relay como o núcleo o sabe.
    #[must_use]
    pub fn de(no_caminho: seele_core::enlace::RelayNoCaminho) -> Self {
        match no_caminho {
            seele_core::enlace::RelayNoCaminho::SuaCloudflare => Self::SeuRelay,
            seele_core::enlace::RelayNoCaminho::DeQuemHospeda => Self::DeQuemHospeda,
            seele_core::enlace::RelayNoCaminho::PonteDeAmigo { nome } => Self::Ponte { nome },
            seele_core::enlace::RelayNoCaminho::DoSeele => Self::DoSeele,
        }
    }

    /// O nome do amigo, quando o caminho anda pela ponte de um (o registro de
    /// chamada o grava: `AmostraDaVoz::ponte`).
    #[must_use]
    pub fn ponte(&self) -> Option<&str> {
        match self {
            Self::Ponte { nome } => Some(nome),
            Self::SeuRelay | Self::DeQuemHospeda | Self::DoSeele => None,
        }
    }
}

/// Os `tipo`s que podem chegar à casca, para o guarda de cobertura das frases
/// (`apps/seele-app/tests/frontend.rs`): a casca não vê o núcleo (ADR 0002), e
/// sem esta lista teria de repetir os nomes à mão.
#[must_use]
pub fn tipos() -> Vec<&'static str> {
    // O `match` exaustivo prende a lista ao enum: variante nova não compila
    // sem entrar aqui.
    let todos = [
        RelayDoCaminho::SeuRelay,
        RelayDoCaminho::DeQuemHospeda,
        RelayDoCaminho::Ponte {
            nome: String::new(),
        },
        RelayDoCaminho::DoSeele,
    ];
    todos
        .iter()
        .map(|relay| match relay {
            RelayDoCaminho::SeuRelay => "SeuRelay",
            RelayDoCaminho::DeQuemHospeda => "DeQuemHospeda",
            RelayDoCaminho::Ponte { .. } => "Ponte",
            RelayDoCaminho::DoSeele => "DoSeele",
        })
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;
    use seele_core::enlace::RelayNoCaminho;

    #[test]
    fn cada_relay_do_nucleo_vira_o_seu_tipo_na_tela() {
        assert_eq!(
            RelayDoCaminho::de(RelayNoCaminho::SuaCloudflare),
            RelayDoCaminho::SeuRelay
        );
        assert_eq!(
            RelayDoCaminho::de(RelayNoCaminho::DeQuemHospeda),
            RelayDoCaminho::DeQuemHospeda
        );
        assert_eq!(
            RelayDoCaminho::de(RelayNoCaminho::DoSeele),
            RelayDoCaminho::DoSeele
        );
        assert_eq!(
            RelayDoCaminho::de(RelayNoCaminho::PonteDeAmigo {
                nome: "Maria".to_owned()
            }),
            RelayDoCaminho::Ponte {
                nome: "Maria".to_owned()
            }
        );
    }

    #[test]
    fn atravessa_com_um_tipo_estavel_e_o_nome_so_na_ponte() {
        let json = |relay: &RelayDoCaminho| serde_json::to_value(relay).expect("json");
        assert_eq!(
            json(&RelayDoCaminho::SeuRelay),
            serde_json::json!({"tipo": "SeuRelay"})
        );
        assert_eq!(
            json(&RelayDoCaminho::DeQuemHospeda),
            serde_json::json!({"tipo": "DeQuemHospeda"})
        );
        assert_eq!(
            json(&RelayDoCaminho::Ponte {
                nome: "Maria".to_owned()
            }),
            serde_json::json!({"tipo": "Ponte", "nome": "Maria"})
        );
    }

    #[test]
    fn so_a_ponte_tem_nome_para_o_registro() {
        assert_eq!(
            RelayDoCaminho::Ponte {
                nome: "Maria".to_owned()
            }
            .ponte(),
            Some("Maria")
        );
        assert_eq!(RelayDoCaminho::SeuRelay.ponte(), None);
        assert_eq!(RelayDoCaminho::DeQuemHospeda.ponte(), None);
    }

    #[test]
    fn a_lista_dos_tipos_e_a_que_atravessa() {
        assert_eq!(tipos(), ["SeuRelay", "DeQuemHospeda", "Ponte", "DoSeele"]);
    }
}
