//! **Os efeitos Premium que o dono escolhe mostrar** (pedido do dono de
//! 05/12: «os efeitos especiais dos servidores Premium […] precisam ser
//! editáveis: a pessoa pode querer desativar»).
//!
//! Quem tem o selo escolhe, por efeito, o que os outros veem dele:
//!
//! - `selo`: o selo no perfil. Quem cumpre é o app da própria pessoa, que não
//!   publica o selo nos servidores (`publicar_selo`); o serviço só guarda a
//!   escolha, para ela valer em todos os aparelhos e no painel.
//! - `brilho`: a faixa de luz no cartão dos servidores dela (tipos Premium).
//! - `carimbo`: o carimbo «bancada beta» nos servidores dela (tipos da turma).
//!
//! O brilho e o carimbo moram no **selo do servidor**, que o serviço assina e
//! que cada app confere ([`crate::plataforma`], `selo_do_codigo`). Então a
//! escolha é cumprida aqui: o selo sai **rebaixado** ([`visivel`]) —
//! «Premium · Beta tester» sem brilho vira «Beta tester» (só o carimbo), sem
//! carimbo vira «Premium» (só o brilho), sem os dois não há selo. Os apps
//! 2.0.3 a 2.0.5, que desenham o brilho e o carimbo pelo tipo, obedecem sem
//! saber de nada. Nada muda no protocolo nem no selo assinado.
//!
//! **Padrão: tudo ligado.** Uma conta sem linha na tabela mostra tudo; a
//! linha só nasce no primeiro `PUT`.
//!
//! **A marca dos efeitos** (`meta.marca_dos_efeitos`): um contador global que
//! anda a cada `PUT`, de qualquer conta. A espera longa da conta (`GET
//! /v1/eventos`, do tempo real) acorda os apps abertos quando ele anda, e cada
//! um relê os selos dos servidores à vista. Ela só diz «alguém mudou um
//! efeito», nada de quem; a rota pública [`marca`] dá o mesmo número a quem
//! não espera.

use rusqlite::{params, Connection, OptionalExtension as _};
use serde::Deserialize;
use serde_json::{json, Value};

use seele_proto::selo_do_perfil::TipoDoSelo;

use crate::http::{Pedido, Resposta};
use crate::rotas::{interno, invalido, ler, limitar_ip, ok, sessao, Saida};
use crate::servico::Servico;

/// A chave da marca global em `meta`.
pub(crate) const CHAVE_DA_MARCA: &str = "marca_dos_efeitos";

/// O que o dono mostra. Tudo ligado por padrão.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Efeitos {
    /// O selo no perfil.
    pub selo: bool,
    /// O brilho no cartão dos servidores dele.
    pub brilho: bool,
    /// O carimbo «bancada beta» nos servidores dele.
    pub carimbo: bool,
}

impl Default for Efeitos {
    fn default() -> Self {
        Self {
            selo: true,
            brilho: true,
            carimbo: true,
        }
    }
}

/// O roteador dos efeitos. `None`: a rota não é dele.
pub(crate) fn atender(servico: &Servico, pedido: &Pedido) -> Option<Saida> {
    Some(match (pedido.metodo.as_str(), pedido.caminho.as_str()) {
        ("GET", "/v1/efeitos") => ver(servico, pedido),
        ("PUT", "/v1/efeitos") => escolher(servico, pedido),
        ("GET", "/v1/efeitos/marca") => marca(servico, pedido),
        _ => return None,
    })
}

/// Os efeitos que a conta mostra, e se ela já escolheu alguma vez.
pub(crate) fn da_conta(banco: &Connection, conta: &str) -> rusqlite::Result<(Efeitos, bool)> {
    let linha = banco
        .query_row(
            "SELECT selo, brilho, carimbo FROM efeitos_da_conta WHERE conta = ?1",
            params![conta],
            |linha| {
                Ok(Efeitos {
                    selo: linha.get(0)?,
                    brilho: linha.get(1)?,
                    carimbo: linha.get(2)?,
                })
            },
        )
        .optional()?;
    Ok(match linha {
        Some(efeitos) => (efeitos, true),
        None => (Efeitos::default(), false),
    })
}

/// **O selo do servidor que os outros veem**, dado o que a conta tem e o que
/// ela escolheu mostrar. O brilho é dos tipos Premium; o carimbo, dos da
/// turma. Um efeito desligado sai do tipo; sem nenhum, não há selo.
pub(crate) fn visivel(tipo: TipoDoSelo, efeitos: Efeitos) -> Option<TipoDoSelo> {
    match (tipo, efeitos.brilho, efeitos.carimbo) {
        (TipoDoSelo::PremiumBeta, true, true) => Some(TipoDoSelo::PremiumBeta),
        (TipoDoSelo::PremiumBeta | TipoDoSelo::Premium, true, _) => Some(TipoDoSelo::Premium),
        (TipoDoSelo::PremiumBeta | TipoDoSelo::Beta, _, true) => Some(TipoDoSelo::Beta),
        _ => None,
    }
}

/// A marca global agora (0 antes do primeiro `PUT`).
pub(crate) fn marca_atual(banco: &Connection) -> rusqlite::Result<i64> {
    Ok(banco
        .query_row(
            "SELECT valor FROM meta WHERE chave = ?1",
            params![CHAVE_DA_MARCA],
            |linha| linha.get::<_, i64>(0),
        )
        .optional()?
        .unwrap_or(0))
}

/// O resumo dos efeitos da conta, para a marca da conta da espera longa (o
/// `marca_da_conta` do tempo real o junta ao dele): muda quando a escolha
/// muda.
pub(crate) fn resumo_da_conta(banco: &Connection, conta: &str) -> rusqlite::Result<String> {
    let (e, escolheu) = da_conta(banco, conta)?;
    Ok(format!(
        "efeitos:{}{}{}{}",
        u8::from(escolheu),
        u8::from(e.selo),
        u8::from(e.brilho),
        u8::from(e.carimbo)
    ))
}

fn em_json(efeitos: Efeitos, escolheu: bool, marca: i64) -> Value {
    json!({
        "selo": efeitos.selo,
        "brilho": efeitos.brilho,
        "carimbo": efeitos.carimbo,
        "escolhido": escolheu,
        "marca": marca,
    })
}

/// `GET /v1/efeitos` → `{selo, brilho, carimbo, escolhido, marca}`.
fn ver(servico: &Servico, pedido: &Pedido) -> Saida {
    let s = sessao(servico, pedido)?;
    let banco = servico.banco();
    let (efeitos, escolheu) = da_conta(&banco, &s.chave_publica).map_err(interno)?;
    let marca = marca_atual(&banco).map_err(interno)?;
    ok(em_json(efeitos, escolheu, marca))
}

/// O pedido do `PUT`: só o que muda. Campo de outro tipo é `400`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PedidoDeEfeitos {
    selo: Option<bool>,
    brilho: Option<bool>,
    carimbo: Option<bool>,
}

/// `PUT /v1/efeitos {selo?, brilho?, carimbo?}` → o mesmo do `GET`, já
/// mudado. Qualquer conta pode escolher (quem ainda não tem o selo também:
/// vale quando ele chegar). Um pedido vazio é `400`.
fn escolher(servico: &Servico, pedido: &Pedido) -> Saida {
    let s = sessao(servico, pedido)?;
    let p: PedidoDeEfeitos = ler(pedido)?;
    if p.selo.is_none() && p.brilho.is_none() && p.carimbo.is_none() {
        return Err(invalido());
    }
    let agora = servico.relogio.agora();
    let mut banco = servico.banco();
    let transacao = banco.transaction().map_err(interno)?;
    let (antes, _) = da_conta(&transacao, &s.chave_publica).map_err(interno)?;
    let novo = Efeitos {
        selo: p.selo.unwrap_or(antes.selo),
        brilho: p.brilho.unwrap_or(antes.brilho),
        carimbo: p.carimbo.unwrap_or(antes.carimbo),
    };
    transacao
        .execute(
            "INSERT INTO efeitos_da_conta (conta, selo, brilho, carimbo, mudado_em)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(conta) DO UPDATE SET selo = ?2, brilho = ?3, carimbo = ?4,
                 mudado_em = ?5",
            params![s.chave_publica, novo.selo, novo.brilho, novo.carimbo, agora],
        )
        .map_err(interno)?;
    transacao
        .execute(
            "INSERT INTO meta (chave, valor) VALUES (?1, 1)
             ON CONFLICT(chave) DO UPDATE SET valor = valor + 1",
            params![CHAVE_DA_MARCA],
        )
        .map_err(interno)?;
    let marca = marca_atual(&transacao).map_err(interno)?;
    transacao.commit().map_err(interno)?;
    drop(banco);
    // A marca global andou: as esperas longas (`GET /v1/eventos`) acordam na
    // hora e leem a marca nova — as dos outros (o selo dos cartões) e as
    // deste dono (a marca da conta, com o resumo daqui). Depois do commit.
    servico.sinos.tocar_todos();
    ok(em_json(novo, true, marca))
}

/// `GET /v1/efeitos/marca` → `{marca}`, **público** e sem cache: o número
/// global, para o app que não tem a espera longa saber se precisa reler os
/// selos. Limite por IP próprio, o do `resolver`.
fn marca(servico: &Servico, pedido: &Pedido) -> Saida {
    limitar_ip(
        servico,
        pedido,
        "marca-dos-efeitos",
        servico.config.limites.resolver_por_ip,
    )?;
    let marca = marca_atual(&servico.banco()).map_err(interno)?;
    Ok(Resposta::json(200, &json!({ "marca": marca })).com_cache("no-store"))
}

/// Para o `GET /v1/exportar`.
pub(crate) fn exportar(banco: &Connection, conta: &str) -> rusqlite::Result<Value> {
    let (efeitos, escolheu) = da_conta(banco, conta)?;
    Ok(json!({
        "selo": efeitos.selo,
        "brilho": efeitos.brilho,
        "carimbo": efeitos.carimbo,
        "escolhido": escolheu,
    }))
}

#[cfg(test)]
mod testes {
    use super::*;

    fn com(brilho: bool, carimbo: bool) -> Efeitos {
        Efeitos {
            selo: true,
            brilho,
            carimbo,
        }
    }

    #[test]
    fn o_selo_visivel_tira_so_o_efeito_desligado() {
        use TipoDoSelo::{Beta, Premium, PremiumBeta};
        let casos = [
            (PremiumBeta, true, true, Some(PremiumBeta)),
            (PremiumBeta, true, false, Some(Premium)),
            (PremiumBeta, false, true, Some(Beta)),
            (PremiumBeta, false, false, None),
            (Premium, true, true, Some(Premium)),
            (Premium, true, false, Some(Premium)),
            (Premium, false, true, None),
            (Premium, false, false, None),
            (Beta, true, true, Some(Beta)),
            (Beta, false, true, Some(Beta)),
            (Beta, true, false, None),
            (Beta, false, false, None),
        ];
        for (tipo, brilho, carimbo, esperado) in casos {
            assert_eq!(
                visivel(tipo, com(brilho, carimbo)),
                esperado,
                "{tipo:?} brilho={brilho} carimbo={carimbo}"
            );
        }
    }
}
