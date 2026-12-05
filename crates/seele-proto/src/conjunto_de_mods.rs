//! **O dono muda os MODs do servidor à distância** (protocolo 19, SEELE
//! 2.0.5).
//!
//! Até a 2.0.4 o conjunto de MODs de um servidor só mudava pelo banco: a
//! janela que hospeda grava direto (`aplicar_conjunto_de_mods` do app). Um
//! servidor que roda longe da janela do dono, como os da frota do SEELE ou o
//! de uma VPS própria, não tinha caminho nenhum: o dono entra nele como
//! cliente, e o protocolo não tinha mensagem para «este é o conjunto». A tela
//! dizia «Só o dono do servidor pode alterar os mods» **ao dono**.
//!
//! # O que viaja, e o que não viaja
//!
//! O cliente manda **qual MOD, qual versão e quais bytes** (o hash do
//! conteúdo), nunca os bytes. O servidor busca o pacote no catálogo assinado
//! (`mods.seele.sh`), pela mesma conferência que o app faz: a assinatura do
//! catálogo contra a chave embutida, a lista de revogações, o hash do
//! conjunto dos arquivos baixados, e só então o disco. Um MOD que o servidor
//! já tem sob aquele hash não é baixado de novo, e por isso a versão pode ir
//! vazia para os que já estão ligados: tirar um MOD não depende do catálogo
//! estar no ar.
//!
//! Mandar os bytes pelo fio seria um segundo caminho de confiança: o servidor
//! teria de acreditar no que o cliente diz que o catálogo publicou. Pelo
//! catálogo, ele confere sozinho.
//!
//! # Quem pode
//!
//! **Só o dono declarado** do servidor (`--proprietario` do `seeled`, ADR
//! 0064), pela impressão já provada no aperto de mão: a mesma regra que deixa
//! o dono entrar sem o segredo da própria casa. Um cargo com «gerenciar mods»
//! não basta: mudar o conjunto derruba todo mundo e decide o que roda na
//! máquina do servidor.
//!
//! # A resposta, e a queda que vem depois
//!
//! Sucesso é [`crate::control::ServerMessage::ConjuntoDeModsDefinido`], com a
//! identidade do conjunto que passou a valer. Logo depois a sessão do próprio
//! dono cai com `ModsMudaram`, como a de todo mundo: quem está dentro aceitou
//! o conjunto de antes (ADR 0045). O app grava o sim do dono para a
//! identidade que acabou de chegar e volta sozinho.
//!
//! Recusa é [`crate::control::ServerMessage::ConjuntoDeModsRecusado`], com um
//! [`RecusaDoConjunto`] e, quando a recusa é de um MOD, qual. **Nada muda
//! numa recusa**: tudo é baixado e conferido antes da primeira escrita, e a
//! escrita é uma transação.
//!
//! # Compatibilidade
//!
//! Um app 19 diante de um servidor 18 negocia o 18 e não manda a mensagem: a
//! tela diz que o servidor precisa ser atualizado
//! ([`crate::vocabulario::desde_do_cliente`]). Um servidor 19 nunca manda as
//! duas respostas a um par 18 ([`crate::vocabulario::desde`]), e um par 18
//! nem tem como pedir.

use serde::{Deserialize, Serialize};

use crate::control::{ControlError, MAX_MODS_NO_ANUNCIO, MAX_MOD_ID_LEN, MAX_MOD_VERSION_LEN};

/// Um MOD do conjunto pedido: qual, de que versão do catálogo, e quais bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModDoConjunto {
    /// `autor/nome`, como o catálogo e o manifesto o escrevem.
    pub id: String,
    /// A versão no catálogo. **Vazia** quer dizer «o servidor já tem estes
    /// bytes»: é o caso de um MOD que já estava ligado, e o servidor recusa
    /// com [`RecusaDoConjunto::NaoEstaNoCatalogo`] se não os tiver.
    pub versao: String,
    /// O hash do conteúdo, em hexadecimal minúsculo: o mesmo número que o
    /// catálogo publica, que o anúncio leva e que a tela de aceite mostra. O
    /// servidor recusa se o catálogo disser outro.
    pub hash: String,
}

/// Por que o servidor não mudou o conjunto.
///
/// Uma variante por conselho diferente: a frase mora na casca (ADR 0012), e
/// ela precisa saber **qual** recusa foi para dizer o que fazer.
///
/// **Sem variante nova sem número novo**: este enumerado viaja dentro de uma
/// mensagem, e um par que não conhece a variante não lê o quadro inteiro.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RecusaDoConjunto {
    /// Quem pediu não é o dono declarado deste servidor.
    NaoEODono,
    /// Este servidor roda sem a pasta de MODs (`seeled` sem `--mods`): não há
    /// onde guardar nem como rodar MOD nenhum.
    SemMods,
    /// Outra mudança de conjunto está em andamento neste servidor.
    EmAndamento,
    /// O conjunto mudou desde que a tela o leu. A identidade de agora vai em
    /// `atual`, para a tela recarregar.
    ConjuntoMudou,
    /// O catálogo não respondeu: fora do ar, sem rede de saída, ou lento
    /// demais. Tentar de novo mais tarde.
    CatalogoForaDoAr,
    /// A assinatura do catálogo (ou da lista de revogações) não confere, ou o
    /// conteúdo não é um catálogo que este servidor lê. **Não** tentar de
    /// novo: ou o catálogo foi adulterado, ou este servidor está velho.
    CatalogoRecusado,
    /// O catálogo não lista este MOD nesta versão (ou a versão veio vazia e o
    /// servidor não tem os bytes).
    NaoEstaNoCatalogo,
    /// Esta versão foi revogada pelo indexador.
    Revogada,
    /// O hash pedido não é o que o catálogo publica para esta versão, ou os
    /// bytes baixados não são os que o catálogo declara.
    ConteudoDivergente,
    /// O pacote chegou e não serve a este servidor: o manifesto recusado,
    /// outra API, ou um MOD que o produto incorporou.
    NaoServe,
    /// O MOD não roda neste servidor: num servidor cego, uma metade de
    /// servidor que lê o que as pessoas escrevem nunca roda (ADR 0076).
    NaoRodaNesteServidor,
    /// O disco deste servidor recusou guardar o pacote.
    NaoInstalou,
    /// O banco deste servidor não respondeu.
    BancoNaoRespondeu,
}

/// O identificador de um MOD num pedido ou numa recusa: até
/// [`MAX_MOD_ID_LEN`], sem caractere de controle.
fn check_id(id: &str, vazio_vale: bool) -> Result<(), ControlError> {
    if id.len() > MAX_MOD_ID_LEN
        || (!vazio_vale && id.is_empty())
        || id.chars().any(char::is_control)
    {
        return Err(ControlError::FieldOutOfRange { field: "mod_id" });
    }
    Ok(())
}

/// Uma identidade de conjunto, ou vazia (sem base, sem conjunto atual).
fn check_identidade(campo: &'static str, texto: &str) -> Result<(), ControlError> {
    if texto.is_empty() || crate::mods::e_hash_de_conteudo(texto) {
        Ok(())
    } else {
        Err(ControlError::FieldOutOfRange { field: campo })
    }
}

/// A forma de um pedido de conjunto, antes de alocar mais nada: até
/// [`MAX_MODS_NO_ANUNCIO`] MODs (o que não cabe no anúncio não pode ser
/// exigido), cada um com identificador, versão no teto e hash de conteúdo, e
/// sem o mesmo MOD duas vezes.
///
/// # Errors
///
/// [`ControlError::FieldOutOfRange`] com o campo que não serve.
pub fn conferir_pedido(ligados: &[ModDoConjunto], base: &str) -> Result<(), ControlError> {
    if ligados.len() > MAX_MODS_NO_ANUNCIO {
        return Err(ControlError::FieldOutOfRange { field: "ligados" });
    }
    for (posicao, ligado) in ligados.iter().enumerate() {
        check_id(&ligado.id, false)?;
        if ligado.versao.len() > MAX_MOD_VERSION_LEN || ligado.versao.chars().any(char::is_control)
        {
            return Err(ControlError::FieldOutOfRange {
                field: "mod_version",
            });
        }
        if !crate::mods::e_hash_de_conteudo(&ligado.hash) {
            return Err(ControlError::FieldOutOfRange { field: "mod_hash" });
        }
        if ligados
            .iter()
            .take(posicao)
            .any(|antes| antes.id == ligado.id)
        {
            return Err(ControlError::FieldOutOfRange {
                field: "mod_repetido",
            });
        }
    }
    check_identidade("base", base)
}

/// A forma de uma recusa: o identificador do MOD (vazio quando a recusa não
/// é de um) e a identidade atual (vazia quando não vem ao caso).
///
/// # Errors
///
/// [`ControlError::FieldOutOfRange`] com o campo que não serve.
pub fn conferir_recusa(mod_id: &str, atual: &str) -> Result<(), ControlError> {
    check_id(mod_id, true)?;
    check_identidade("atual", atual)
}

/// A forma de um sucesso: a identidade do conjunto que passou a valer. Sempre
/// um hash: o conjunto vazio também tem identidade.
///
/// # Errors
///
/// [`ControlError::FieldOutOfRange`] quando não é um hash de conjunto.
pub fn conferir_identidade(identidade: &str) -> Result<(), ControlError> {
    if crate::mods::e_hash_de_conteudo(identidade) {
        Ok(())
    } else {
        Err(ControlError::FieldOutOfRange {
            field: "identidade",
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "num teste, o pânico é o relatório")]
mod testes {
    use super::*;

    fn um(id: &str, hash: u8) -> ModDoConjunto {
        ModDoConjunto {
            id: id.to_owned(),
            versao: "1.1.0".to_owned(),
            hash: format!("{hash:02x}").repeat(32),
        }
    }

    #[test]
    fn um_pedido_bem_formado_passa_com_base_ou_sem() {
        let ligados = vec![um("seele/estilo", 0x79), um("seele/multiplayer", 0x21)];
        assert!(conferir_pedido(&ligados, "").is_ok());
        assert!(conferir_pedido(&ligados, &"ab".repeat(32)).is_ok());
        assert!(
            conferir_pedido(&[], "").is_ok(),
            "o conjunto vazio é um pedido"
        );
    }

    #[test]
    fn versao_vazia_vale_e_quer_dizer_ja_esta_no_servidor() {
        let mut ligado = um("seele/estilo", 0x79);
        ligado.versao.clear();
        assert!(conferir_pedido(&[ligado], "").is_ok());
    }

    #[test]
    fn o_que_nao_cabe_no_anuncio_nao_se_pede() {
        let demais: Vec<_> = (0..=MAX_MODS_NO_ANUNCIO)
            .map(|n| um(&format!("autor/m{n}"), 0x10))
            .collect();
        assert_eq!(
            conferir_pedido(&demais, ""),
            Err(ControlError::FieldOutOfRange { field: "ligados" })
        );
        assert!(conferir_pedido(&demais[..MAX_MODS_NO_ANUNCIO], "").is_ok());
    }

    #[test]
    fn cada_campo_fora_da_forma_e_recusado_com_o_nome() {
        let base_ruim = "nao-e-hash";
        assert_eq!(
            conferir_pedido(&[um("seele/estilo", 1)], base_ruim),
            Err(ControlError::FieldOutOfRange { field: "base" })
        );
        let mut sem_id = um("", 1);
        sem_id.id.clear();
        assert_eq!(
            conferir_pedido(&[sem_id], ""),
            Err(ControlError::FieldOutOfRange { field: "mod_id" })
        );
        let comprido = um(&"a".repeat(MAX_MOD_ID_LEN + 1), 1);
        assert_eq!(
            conferir_pedido(&[comprido], ""),
            Err(ControlError::FieldOutOfRange { field: "mod_id" })
        );
        let mut versao = um("seele/estilo", 1);
        versao.versao = "9".repeat(MAX_MOD_VERSION_LEN + 1);
        assert_eq!(
            conferir_pedido(&[versao], ""),
            Err(ControlError::FieldOutOfRange {
                field: "mod_version"
            })
        );
        let mut hash = um("seele/estilo", 1);
        hash.hash = "AB".repeat(32);
        assert_eq!(
            conferir_pedido(&[hash], ""),
            Err(ControlError::FieldOutOfRange { field: "mod_hash" })
        );
        assert_eq!(
            conferir_pedido(&[um("seele/estilo", 1), um("seele/estilo", 2)], ""),
            Err(ControlError::FieldOutOfRange {
                field: "mod_repetido"
            })
        );
    }

    #[test]
    fn a_recusa_e_o_sucesso_conferem_a_forma() {
        assert!(conferir_recusa("", "").is_ok());
        assert!(conferir_recusa("seele/estilo", &"cd".repeat(32)).is_ok());
        assert!(conferir_recusa("seele/estilo", "x").is_err());
        assert!(conferir_recusa(&"a".repeat(MAX_MOD_ID_LEN + 1), "").is_err());
        assert!(conferir_recusa("a\u{7}b", "").is_err());
        assert!(conferir_identidade(&"cd".repeat(32)).is_ok());
        assert!(
            conferir_identidade("").is_err(),
            "o sucesso sempre diz o conjunto que vale"
        );
    }
}
