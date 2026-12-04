//! **O selo do perfil, do lado do servidor** (protocolo 18, SEELE 2.0.2): o
//! «Premium» e o «Premium · Beta tester» que o serviço de contas assina e o
//! app publica (`seele_proto::selo_do_perfil`).
//!
//! # O servidor guarda, e quase não olha
//!
//! O servidor não conhece a chave do serviço de contas, e não precisa: quem
//! decide se um selo vale é o app de quem vê, que confere a assinatura e a
//! validade (`seele_sessao::perfil::selos_na_tela`). O que só o servidor sabe
//! é **de quem é cada sessão** — a chave pública provada no aperto de mão —, e
//! é isso que ele confere: o selo diz o resumo da identidade de quem ele é
//! ([`seele_proto::selo_do_perfil::SeloDoPerfil::e_de`]), e um selo que não
//! é de quem o publica é recusado calado. Copiar o selo de outra pessoa,
//! então, não passa daqui.
//!
//! # Na memória, e nunca no disco
//!
//! O selo vale sete dias e o app o publica de novo a cada conexão. Guardá-lo
//! no banco seria guardar, sem precisar, um rastro de quem paga o quê; e um
//! servidor que reinicia só deixa sem selo, até voltarem, quem estava fora
//! (o FORA DO AR mostra o nome sem o selo). Ver [`crate::server::Server::selos`].

use std::collections::BTreeMap;

use seele_proto::control::ServerMessage;
use seele_proto::ids::PersonId;
use seele_proto::selo_do_perfil::SeloDoPerfil;

use crate::server::{Event, Server};

/// **Publica (ou tira) o selo de `pessoa`**, com a chave pública dela lida do
/// banco (`identidade`). Devolve o evento a difundir quando o guardado
/// mudou; `None` quando nada muda (o mesmo selo de novo, ou um recusado).
pub(crate) fn publicar<E: std::fmt::Display>(
    server: &Server,
    pessoa: PersonId,
    selo: Option<String>,
    identidade: Result<Option<Vec<u8>>, E>,
) -> Option<Event> {
    let chave = match identidade {
        Ok(chave) => chave.and_then(|chave| <[u8; 32]>::try_from(chave.as_slice()).ok()),
        Err(erro) => {
            tracing::warn!(person = %pessoa, %erro, "a chave da pessoa não veio do banco; o selo fica como estava");
            return None;
        }
    };
    let mut selos = server.selos.lock().unwrap_or_else(|e| e.into_inner());
    guardar(&mut selos, pessoa, selo, chave.as_ref())
        .map(|selo| Event::SeloDoMembro { pessoa, selo })
}

/// A regra, sem o servidor em volta: guarda `selo` como o de `pessoa` se ele
/// é da identidade `chave` (ou o tira, com `None`). Devolve o que ficou
/// quando mudou.
pub(crate) fn guardar(
    selos: &mut BTreeMap<PersonId, String>,
    pessoa: PersonId,
    selo: Option<String>,
    chave: Option<&[u8; 32]>,
) -> Option<Option<String>> {
    match selo {
        None => selos.remove(&pessoa).map(|_| None),
        Some(selo) => {
            let de_quem_publica = chave.is_some_and(|chave| {
                SeloDoPerfil::ler_sem_conferir(&selo).is_ok_and(|lido| lido.e_de(chave))
            });
            if !de_quem_publica {
                tracing::debug!(person = %pessoa, "um selo que não é de quem o publica: recusado");
                return None;
            }
            if selos.get(&pessoa) == Some(&selo) {
                return None;
            }
            selos.insert(pessoa, selo.clone());
            Some(Some(selo))
        }
    }
}

/// Os selos guardados, um `SeloDoMembro` por pessoa, para quem acaba de entrar.
pub(crate) fn os_guardados(server: &Server) -> Vec<ServerMessage> {
    server
        .selos
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .map(|(pessoa, selo)| ServerMessage::SeloDoMembro {
            pessoa: *pessoa,
            selo: Some(selo.clone()),
        })
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;
    use ed25519_dalek::SigningKey;
    use seele_proto::selo_do_perfil::TipoDoSelo;

    fn chave(semente: u8) -> [u8; 32] {
        SigningKey::from_bytes(&[semente; 32])
            .verifying_key()
            .to_bytes()
    }

    /// Um selo de `de`, assinado por uma chave qualquer: o servidor não
    /// confere a assinatura, e o teste prova que ele nem precisa dela.
    fn selo(de: u8) -> String {
        SeloDoPerfil::novo(&chave(de), TipoDoSelo::Premium, 1_796_342_400)
            .emitir(&SigningKey::from_bytes(&[99; 32]))
    }

    #[test]
    fn guarda_o_de_quem_publica_e_difunde_so_quando_muda() {
        let mut selos = BTreeMap::new();
        let ana = PersonId(1);
        assert_eq!(
            guardar(&mut selos, ana, Some(selo(1)), Some(&chave(1))),
            Some(Some(selo(1)))
        );
        // O mesmo de novo: nada a difundir.
        assert_eq!(
            guardar(&mut selos, ana, Some(selo(1)), Some(&chave(1))),
            None
        );
        // Tirar difunde o `None`; tirar o que não há, não.
        assert_eq!(guardar(&mut selos, ana, None, Some(&chave(1))), Some(None));
        assert_eq!(guardar(&mut selos, ana, None, Some(&chave(1))), None);
        assert!(selos.is_empty());
    }

    #[test]
    fn recusa_o_selo_de_outra_pessoa_e_o_que_nao_e_selo() {
        let mut selos = BTreeMap::new();
        let ana = PersonId(1);
        // O selo da Bia (semente 2) publicado pela Ana: recusado.
        assert_eq!(
            guardar(&mut selos, ana, Some(selo(2)), Some(&chave(1))),
            None
        );
        assert_eq!(
            guardar(&mut selos, ana, Some("nao-e-selo".into()), Some(&chave(1))),
            None
        );
        // Sem chave conhecida, nada entra.
        assert_eq!(guardar(&mut selos, ana, Some(selo(1)), None), None);
        assert!(selos.is_empty());
        // E um recusado não apaga o que já valia.
        guardar(&mut selos, ana, Some(selo(1)), Some(&chave(1)));
        assert_eq!(
            guardar(&mut selos, ana, Some(selo(2)), Some(&chave(1))),
            None
        );
        assert_eq!(selos.get(&ana), Some(&selo(1)));
    }
}
