//! **A espera longa da conta** (`GET /v1/eventos`, 2.0.7): o aparelho com a
//! sessão aberta fica pendurado aqui e é acordado quando a conta muda, para
//! que o perfil trocado no painel (ou noutro aparelho) e a aparência de um
//! servidor na VPS apareçam sem F5 e sem sair.
//!
//! `GET /v1/eventos?listas=<versão>&aparencia=<marca>&conta=<marca>&efeitos=<n>`
//! responde `{"listas": <versão>, "aparencia": "<marca>", "conta": "<marca>",
//! "efeitos": <n>}`:
//!
//! - **na hora**, se alguma das quatro marcas de agora difere da que veio (ou
//!   se o pedido não trouxe marca: é assim que o aparelho aprende as de
//!   agora);
//! - **quando a conta muda** enquanto o pedido espera (o sino dela toca);
//! - ou depois de [`ESPERA`], com as mesmas marcas, e o aparelho pede de novo.
//!
//! As marcas: `listas` é a versão das listas da conta (`contas.versao`, a
//! mesma do `GET /v1/listas`); `aparencia` é um resumo do que o painel e a
//! tela inicial mostram dos servidores dela na VPS (o id, o estado, o código
//! e a aparência real de cada um); `conta` resume o que não é das listas e
//! muda o que o app desenha (o plano e a marca beta, `marca_da_conta`);
//! `efeitos` é a marca **global** dos efeitos Premium dos donos (`meta`,
//! `marca_dos_efeitos`, que anda a cada mudança de qualquer dono e acorda
//! todo mundo, [`Sinos::tocar_todos`]). O
//! serviço não lê as listas (decisão A): o
//! aparelho que acorda sincroniza pelo caminho de sempre.
//!
//! # Por que espera longa, e não SSE nem relógio curto
//!
//! - O relógio curto (um `GET` a cada 3 s, a meta do dono) custa 1 200
//!   pedidos por hora por aparelho aberto, cada um com TLS no proxy, a sessão
//!   no SQLite e a vaga de uma rota, para quase sempre ouvir «nada mudou». A
//!   espera longa custa um pedido a cada [`ESPERA`] (144 por hora) e acorda
//!   em milissegundos.
//! - O SSE precisaria de um corpo em fluxo, que este HTTP (resposta inteira,
//!   [`crate::http::Resposta`]) não tem, e de um reenvio de cabeçalho no meio
//!   que o proxy da VPS pode segurar em buffer. A espera longa é um pedido
//!   comum, que atravessa qualquer proxy e o `fetch` do navegador.
//! - Quem espera **não segura vaga** ([`crate::Servico::vagas`], o teto dos
//!   Argon2id): a sessão e as marcas são lidas com a vaga, e a espera é só um
//!   `Notify` do tokio, sem thread. Mil aparelhos parados são mil sockets e
//!   mil futuros pequenos.
//! - O sino é **por conta**: uma gravação acorda só quem espera aquela conta,
//!   e não todo mundo para reler o banco.
//!
//! # Limites
//!
//! - Por IP, a chave própria `eventos`, com [`VEZES_DO_LIMITE_DE_SESSAO`]
//!   vezes o teto das rotas com sessão: atrás de um NAT de operadora muitos
//!   aparelhos dividem o IP, e cada um faz 36 pedidos por janela de 15 min.
//! - Por conta, no máximo [`ESPERAS_POR_CONTA`] pedidos pendurados ao mesmo
//!   tempo (cinco aparelhos com folga); o seguinte recebe 429.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rusqlite::{params, Connection};
use serde_json::json;
use sha2::{Digest as _, Sha256};
use tokio::sync::Notify;

use crate::http::{Pedido, Resposta};
use crate::rotas::{interno, sessao_com_limite, Saida};
use crate::servico::Servico;

/// Por quanto tempo um pedido fica pendurado sem mudança. Abaixo dos 60 s
/// do proxy da VPS e dos 100 s da Cloudflare.
pub(crate) const ESPERA: Duration = Duration::from_secs(25);

/// Quantos pedidos de uma mesma conta podem esperar ao mesmo tempo.
pub(crate) const ESPERAS_POR_CONTA: usize = 16;

/// O teto por IP da espera longa, em vezes o `sessao_por_ip`.
pub(crate) const VEZES_DO_LIMITE_DE_SESSAO: u32 = 6;

/// Os sinos, um por conta com alguém esperando.
#[derive(Debug, Default)]
pub(crate) struct Sinos {
    mapa: Mutex<HashMap<String, Arc<Notify>>>,
}

impl Sinos {
    /// A conta mudou: acorda quem a espera. Sem ninguém esperando, nada.
    pub(crate) fn tocar(&self, chave_publica: &str) {
        let mapa = self
            .mapa
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(sino) = mapa.get(chave_publica) {
            sino.notify_waiters();
        }
    }

    /// Uma marca global andou (`marca_dos_efeitos`): acorda todo mundo que
    /// espera. Cada um relê as marcas da sua conta; as mudanças globais são
    /// raras (um dono troca os efeitos).
    /// Quem chama é o `PUT /v1/efeitos`, depois do commit.
    pub(crate) fn tocar_todos(&self) {
        let mapa = self
            .mapa
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for sino in mapa.values() {
            sino.notify_waiters();
        }
    }

    /// O sino da conta, criado se preciso; `None` se ela já tem
    /// [`ESPERAS_POR_CONTA`] pedidos pendurados.
    fn pegar(&self, chave_publica: &str) -> Option<Arc<Notify>> {
        let mut mapa = self
            .mapa
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let sino = mapa.entry(chave_publica.to_owned()).or_default();
        // Um no mapa, mais um por pedido pendurado.
        if Arc::strong_count(sino) > ESPERAS_POR_CONTA {
            return None;
        }
        Some(sino.clone())
    }

    /// O pedido acabou: o sino sai do mapa quando ninguém mais o segura.
    fn largar(&self, chave_publica: &str, sino: Arc<Notify>) {
        let mut mapa = self
            .mapa
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        drop(sino);
        if mapa
            .get(chave_publica)
            .is_some_and(|sino| Arc::strong_count(sino) == 1)
        {
            mapa.remove(chave_publica);
        }
    }

    /// Quantas contas têm alguém esperando (para os testes).
    #[cfg(test)]
    fn contas(&self) -> usize {
        self.mapa
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .len()
    }
}

/// As três marcas de uma conta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Marcas {
    pub(crate) listas: u64,
    pub(crate) aparencia: String,
    pub(crate) conta: String,
    /// A marca **global** dos efeitos Premium dos donos (`meta`,
    /// `marca_dos_efeitos`): anda quando qualquer dono muda os efeitos, e é o
    /// que faz a tela inicial de quem vê reler os selos dos servidores.
    pub(crate) efeitos: u64,
}

impl Marcas {
    fn em_json(&self) -> Resposta {
        Resposta::json(
            200,
            &json!({
                "listas": self.listas,
                "aparencia": self.aparencia,
                "conta": self.conta,
                "efeitos": self.efeitos,
            }),
        )
    }
}

/// O resumo das linhas de uma consulta com a chave da conta em `?1`: o
/// SHA-256 truncado em 16 bytes, em hex. Cada campo vai com o tamanho antes,
/// para que duas linhas nunca deem o mesmo texto por acaso de fronteira.
fn resumo(banco: &Connection, sql: &str, chave_publica: &str) -> Result<String, Resposta> {
    let mut consulta = banco.prepare(sql).map_err(interno)?;
    let colunas = consulta.column_count();
    let mut resumo = Sha256::new();
    let mut linhas = consulta.query(params![chave_publica]).map_err(interno)?;
    while let Some(linha) = linhas.next().map_err(interno)? {
        for coluna in 0..colunas {
            let campo: Option<String> =
                linha
                    .get_ref(coluna)
                    .map_err(interno)
                    .map(|valor| match valor {
                        rusqlite::types::ValueRef::Null => None,
                        rusqlite::types::ValueRef::Integer(n) => Some(n.to_string()),
                        rusqlite::types::ValueRef::Real(r) => Some(r.to_string()),
                        rusqlite::types::ValueRef::Text(t) | rusqlite::types::ValueRef::Blob(t) => {
                            Some(String::from_utf8_lossy(t).into_owned())
                        }
                    })?;
            match campo {
                None => resumo.update(u64::MAX.to_be_bytes()),
                Some(campo) => {
                    resumo.update((campo.len() as u64).to_be_bytes());
                    resumo.update(campo.as_bytes());
                }
            }
        }
    }
    Ok(resumo
        .finalize()
        .iter()
        .take(16)
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// A marca da aparência: o que o painel e a tela inicial mostram dos
/// servidores da conta na VPS (a lista, o estado, o código e a aparência
/// real de cada um). A ordem pendente fica de fora: ela não muda o que o
/// servidor mostra até a frota a aplicar.
fn marca_da_aparencia(banco: &Connection, chave_publica: &str) -> Result<String, Resposta> {
    resumo(
        banco,
        // `visto_em` é a hora do relato da frota, não da aparência: fora
        // dele, um relato igual não acorda ninguém.
        "SELECT id, estado, codigo_do_servidor, json_remove(aparencia_atual, '$.visto_em')
         FROM servidores_na_vps WHERE conta_titular = ?1 ORDER BY id",
        chave_publica,
    )
}

/// A marca **da conta**: o que não é das listas nem dos servidores e muda o
/// que o app desenha — o plano (o selo Premium), a marca beta e os efeitos que
/// o dono escolheu mostrar (`efeitos::resumo_da_conta`: os aparelhos dele
/// relêem as chaves de CONFIGURAÇÕES › CONTA). Uma rota que
/// grava outra configuração da conta que o app deva ver na hora acrescenta a
/// consulta dela aqui e toca o sino ([`Sinos::tocar`]) depois do commit.
fn marca_da_conta(banco: &Connection, chave_publica: &str) -> Result<String, Resposta> {
    let plano = resumo(
        banco,
        "SELECT plano, estado, ate, carencia_ate FROM assinaturas
         WHERE conta = ?1 ORDER BY id",
        chave_publica,
    )?;
    let beta = resumo(
        banco,
        "SELECT desde FROM beta_testers WHERE conta = ?1",
        chave_publica,
    )?;
    let efeitos = crate::efeitos::resumo_da_conta(banco, chave_publica).map_err(interno)?;
    // Os 32 caracteres de sempre, agora de um resumo das três partes (o app
    // só compara).
    let mut tudo = Sha256::new();
    for parte in [plano.as_str(), beta.as_str(), efeitos.as_str()] {
        tudo.update((parte.len() as u64).to_be_bytes());
        tudo.update(parte.as_bytes());
    }
    Ok(tudo
        .finalize()
        .iter()
        .take(16)
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// As marcas de agora. Uma conta que sumiu (apagada enquanto esperava) é 401.
pub(crate) fn marcas(banco: &Connection, chave_publica: &str) -> Result<Marcas, Resposta> {
    let listas: Option<u64> = rusqlite::OptionalExtension::optional(banco.query_row(
        "SELECT versao FROM contas WHERE chave_publica = ?1",
        params![chave_publica],
        |linha| linha.get(0),
    ))
    .map_err(interno)?;
    let listas = listas.ok_or_else(|| Resposta::erro(401, "nao_autorizado"))?;
    let efeitos: Option<i64> = rusqlite::OptionalExtension::optional(banco.query_row(
        "SELECT valor FROM meta WHERE chave = 'marca_dos_efeitos'",
        [],
        |linha| linha.get(0),
    ))
    .map_err(interno)?;
    Ok(Marcas {
        listas,
        aparencia: marca_da_aparencia(banco, chave_publica)?,
        conta: marca_da_conta(banco, chave_publica)?,
        efeitos: efeitos.map_or(0, |n| u64::try_from(n).unwrap_or(0)),
    })
}

/// As marcas que o aparelho já tem, da consulta. Sem as quatro, nenhuma.
fn marcas_do_pedido(pedido: &Pedido) -> Result<Option<Marcas>, Resposta> {
    let Some(consulta) = pedido.consulta.as_deref() else {
        return Ok(None);
    };
    let mut listas = None;
    let mut aparencia = None;
    let mut conta = None;
    let mut efeitos = None;
    for par in consulta.split('&') {
        match par.split_once('=') {
            Some(("listas", valor)) => {
                listas = Some(valor.parse::<u64>().map_err(|_| crate::rotas::invalido())?);
            }
            Some(("efeitos", valor)) => {
                efeitos = Some(valor.parse::<u64>().map_err(|_| crate::rotas::invalido())?);
            }
            Some((nome @ ("aparencia" | "conta"), valor)) => {
                if valor.len() > 64 || !valor.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err(crate::rotas::invalido());
                }
                if nome == "aparencia" {
                    aparencia = Some(valor.to_owned());
                } else {
                    conta = Some(valor.to_owned());
                }
            }
            _ => {}
        }
    }
    Ok(match (listas, aparencia, conta, efeitos) {
        (Some(listas), Some(aparencia), Some(conta), Some(efeitos)) => Some(Marcas {
            listas,
            aparencia,
            conta,
            efeitos,
        }),
        _ => None,
    })
}

/// Uma leitura com a vaga de uma rota, fora do executor.
async fn com_vaga<T: Send + 'static>(
    servico: &Arc<Servico>,
    leitura: impl FnOnce(&Servico) -> Result<T, Resposta> + Send + 'static,
) -> Result<T, Resposta> {
    let Ok(_vaga) = servico.vagas.acquire().await else {
        return Err(Resposta::erro(503, "interno"));
    };
    let servico = servico.clone();
    tokio::task::spawn_blocking(move || leitura(&servico))
        .await
        .unwrap_or_else(|erro| {
            eprintln!("eventos: {erro}");
            Err(Resposta::erro(500, "interno"))
        })
}

/// `GET /v1/eventos`.
pub(crate) async fn esperar(servico: Arc<Servico>, pedido: Pedido) -> Resposta {
    esperar_por(servico, pedido, ESPERA)
        .await
        .unwrap_or_else(|erro| erro)
}

async fn esperar_por(servico: Arc<Servico>, pedido: Pedido, espera: Duration) -> Saida {
    let tem = marcas_do_pedido(&pedido)?;
    let pedido = Arc::new(pedido);
    let pedido_da_sessao = pedido.clone();
    let chave = com_vaga(&servico, move |servico| {
        let teto = servico
            .config
            .limites
            .sessao_por_ip
            .saturating_mul(VEZES_DO_LIMITE_DE_SESSAO);
        sessao_com_limite(servico, &pedido_da_sessao, "eventos", teto).map(|s| s.chave_publica)
    })
    .await?;
    let Some(sino) = servico.sinos.pegar(&chave) else {
        return Err(Resposta::erro(429, "devagar"));
    };
    let resultado = esperar_no_sino(&servico, &chave, &sino, tem, espera).await;
    servico.sinos.largar(&chave, sino);
    resultado.map(|marcas| marcas.em_json())
}

async fn esperar_no_sino(
    servico: &Arc<Servico>,
    chave: &str,
    sino: &Notify,
    tem: Option<Marcas>,
    espera: Duration,
) -> Result<Marcas, Resposta> {
    let prazo = tokio::time::Instant::now() + espera;
    loop {
        // O futuro nasce **antes** da leitura: uma gravação entre a leitura e
        // a espera ainda o acorda (`notify_waiters` vale para os futuros já
        // criados).
        let tocou = sino.notified();
        tokio::pin!(tocou);
        tocou.as_mut().enable();
        let chave_da_leitura = chave.to_owned();
        let agora = com_vaga(servico, move |servico| {
            marcas(&servico.banco(), &chave_da_leitura)
        })
        .await?;
        if tem.as_ref() != Some(&agora) {
            return Ok(agora);
        }
        if tokio::time::timeout_at(prazo, tocou).await.is_err() {
            return Ok(agora);
        }
        // Tocou: relê. Um toque que não mudou as marcas (outra gravação da
        // mesma conta) volta a esperar o resto do prazo.
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod testes {
    use super::*;

    #[test]
    fn o_sino_sai_do_mapa_quando_o_ultimo_pedido_larga() {
        let sinos = Sinos::default();
        let a = sinos.pegar("a").unwrap();
        let b = sinos.pegar("a").unwrap();
        assert_eq!(sinos.contas(), 1);
        sinos.largar("a", a);
        assert_eq!(sinos.contas(), 1, "ainda há um pedido segurando");
        sinos.largar("a", b);
        assert_eq!(sinos.contas(), 0);
    }

    #[test]
    fn uma_conta_tem_teto_de_pedidos_pendurados() {
        let sinos = Sinos::default();
        let pendurados: Vec<_> = (0..ESPERAS_POR_CONTA)
            .map(|_| sinos.pegar("a").unwrap())
            .collect();
        assert!(sinos.pegar("a").is_none(), "o seguinte passa do teto");
        assert!(sinos.pegar("b").is_some(), "outra conta não divide o teto");
        drop(pendurados);
    }

    #[tokio::test]
    async fn tocar_acorda_quem_ja_criou_o_futuro_mesmo_antes_de_esperar() {
        let sinos = Sinos::default();
        let sino = sinos.pegar("a").unwrap();
        let tocou = sino.notified();
        tokio::pin!(tocou);
        tocou.as_mut().enable();
        sinos.tocar("a");
        sinos.tocar("outra");
        tokio::time::timeout(Duration::from_millis(100), tocou)
            .await
            .unwrap();
    }
}
