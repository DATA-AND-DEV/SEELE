//! **O HTTP do controlador**, atrás do proxy TLS da VPS (como o das contas).
//!
//! O contrato com o app (combinado com a frente do app em 03/12):
//!
//! - `POST /v1/servidores`, `Authorization: SEELE-Premium <credencial>`,
//!   corpo `{nome}` → `201 {id, convite_de_dono, estado: "no_ar", codigo}`.
//!   Sem host com folga: `202 {id, convite_de_dono: null, estado:
//!   "criando"}`, e o app pergunta `GET /v1/servidores/{id}` até vir o
//!   convite.
//! - `GET /v1/servidores/{id}` (mesmo cabeçalho) → `200 {id, nome, estado,
//!   codigo, convite_de_dono}`; o convite vem **uma vez**.
//! - `GET /v1/servidores` (mesmo cabeçalho) → `200 {servidores: [...]}`, sem
//!   convites.
//! - `GET /v1/estado` → `200 {frota_ligada, hosts, hosts_pedidos,
//!   servidores}`, sem sessão.
//!
//! As recusas são `{"erro": "<código>"}`: 403 `frota_desligada`,
//! `sem_direito`, `sem_cota`; 401 `credencial_invalida`; 429 `devagar`; 404
//! `servidor_nao_existe`.

use std::sync::Arc;
use std::time::Duration;

use serde::Deserialize;
use serde_json::json;
use tokio::net::TcpListener;

use super::{Controlador, Recusa, VistaDoServidor};
use crate::http::{Pedido, Resposta};

/// O esquema do cabeçalho `Authorization`.
pub const ESQUEMA: &str = "SEELE-Premium";

/// O maior corpo aceito.
const TETO_DO_CORPO: usize = 4 * 1024;

#[derive(Deserialize)]
struct PedidoDeServidor {
    #[serde(default)]
    nome: String,
}

/// A credencial do cabeçalho `Authorization: SEELE-Premium <credencial>` (o
/// esquema sem diferença de maiúsculas).
#[must_use]
pub fn credencial_do_cabecalho(cabecalho: Option<&str>) -> Option<&str> {
    let (esquema, resto) = cabecalho?.trim().split_once(' ')?;
    esquema
        .eq_ignore_ascii_case(ESQUEMA)
        .then(|| resto.trim())
        .filter(|c| !c.is_empty())
}

fn recusa(r: Recusa) -> Resposta {
    Resposta::erro(r.status, r.codigo)
}

fn vista(status: u16, v: &VistaDoServidor) -> Resposta {
    Resposta::json(status, json!(v))
}

/// Trata um pedido.
pub async fn tratar(controlador: Arc<Controlador>, pedido: Pedido) -> Resposta {
    let credencial = credencial_do_cabecalho(pedido.autorizacao.as_deref());
    let caminho = pedido.caminho.trim_end_matches('/');
    match (pedido.metodo.as_str(), caminho) {
        ("GET", "/v1/estado") => match controlador.estado() {
            Ok(v) => Resposta::json(200, v),
            Err(r) => recusa(r),
        },
        ("POST", "/v1/servidores") => {
            if !controlador.config.frota_ligada {
                return recusa(super::DESLIGADA);
            }
            let Some(credencial) = credencial else {
                return recusa(super::CREDENCIAL_INVALIDA);
            };
            let corpo: PedidoDeServidor = if pedido.corpo.is_empty() {
                PedidoDeServidor {
                    nome: String::new(),
                }
            } else {
                match crate::http::corpo_json(&pedido) {
                    Ok(c) => c,
                    Err(r) => return r,
                }
            };
            match controlador.pedir(credencial, &corpo.nome).await {
                Ok(v) if v.convite_de_dono.is_some() => vista(201, &v),
                Ok(v) => vista(202, &v),
                Err(r) => recusa(r),
            }
        }
        ("GET", "/v1/servidores") => {
            let Some(credencial) = credencial else {
                return recusa(super::CREDENCIAL_INVALIDA);
            };
            match controlador.listar(credencial) {
                Ok(lista) => Resposta::json(200, json!({ "servidores": lista })),
                Err(r) => recusa(r),
            }
        }
        ("GET", c) if c.starts_with("/v1/servidores/") => {
            let Some(credencial) = credencial else {
                return recusa(super::CREDENCIAL_INVALIDA);
            };
            match controlador.consultar(credencial, &c["/v1/servidores/".len()..]) {
                Ok(v) => vista(200, &v),
                Err(r) => recusa(r),
            }
        }
        _ => Resposta::erro(404, "rota_desconhecida"),
    }
}

/// Serve o HTTP no `ouvinte` até o processo acabar.
pub async fn servir(controlador: Arc<Controlador>, ouvinte: TcpListener) {
    let atender = Arc::new(move |pedido: Pedido| tratar(Arc::clone(&controlador), pedido));
    loop {
        let (tcp, de) = match ouvinte.accept().await {
            Ok(c) => c,
            Err(_) => {
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            }
        };
        let atender = Arc::clone(&atender);
        tokio::spawn(crate::http::servir_conexao(tcp, de, TETO_DO_CORPO, atender));
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_cabecalho() {
        assert_eq!(
            credencial_do_cabecalho(Some("SEELE-Premium abc.def")),
            Some("abc.def")
        );
        assert_eq!(
            credencial_do_cabecalho(Some("seele-premium  abc ")),
            Some("abc")
        );
        assert_eq!(credencial_do_cabecalho(Some("Bearer abc")), None);
        assert_eq!(credencial_do_cabecalho(Some("SEELE-Premium ")), None);
        assert_eq!(credencial_do_cabecalho(None), None);
    }
}
