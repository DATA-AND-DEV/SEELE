//! **O HTTP do controlador**, atrás do proxy TLS da VPS (como o das contas).
//!
//! O contrato com o app (combinado com a frente do app em 03/12):
//!
//! - `POST /v1/servidores`, `Authorization: SEELE-Premium <credencial>`,
//!   corpo `{nome, linha?, porta?}` → `201 {id, convite_de_dono, estado:
//!   "no_ar", codigo}`. `linha` é o id da linha de servidor (ausente: a do
//!   pacote); `porta` é `{"modo": "portao"}` (o padrão, quando ausente) ou
//!   `{"modo": "senha", "senha_phc": "$argon2id$…"}`: a senha em texto claro
//!   nunca sai do app.
//!   Sem host com folga: `202 {id, convite_de_dono: null, estado:
//!   "criando"}`, e o app pergunta `GET /v1/servidores/{id}` até vir o
//!   convite.
//! - `GET /v1/servidores/{id}` (mesmo cabeçalho) → `200 {id, nome, estado,
//!   codigo, convite_de_dono}`; o convite vem **uma vez**.
//! - `GET /v1/servidores` (mesmo cabeçalho) → `200 {servidores: [...]}`, sem
//!   convites.
//! - `GET /v1/estado` → `200 {frota_ligada, hosts, hosts_pedidos,
//!   servidores}`, sem sessão.
//! - `GET /v1/linhas` → `200 {linhas: ["2"]}`, sem sessão: as linhas de
//!   servidor que a frota hospeda agora, para a tela do app apagar as outras.
//!
//! As recusas são `{"erro": "<código>"}`: 403 `frota_desligada`,
//! `sem_direito`, `sem_cota`; 401 `credencial_invalida`; 422
//! `linha_indisponivel`, `porta_invalida` (modo desconhecido, ou hash que não
//! é um Argon2id que sirva); 429 `devagar`; 404 `servidor_nao_existe`.

use std::sync::Arc;
use std::time::Duration;

use serde::Deserialize;
use serde_json::json;
use tokio::net::TcpListener;

use super::{Controlador, Recusa, VistaDoServidor};
use crate::http::{Pedido, Resposta};
use crate::ordens::{PhcDaSenha, PortaDoServidor};

/// O esquema do cabeçalho `Authorization`.
pub const ESQUEMA: &str = "SEELE-Premium";

/// O maior corpo aceito.
const TETO_DO_CORPO: usize = 4 * 1024;

#[derive(Deserialize, Default)]
struct PedidoDeServidor {
    #[serde(default)]
    nome: String,
    #[serde(default)]
    linha: Option<String>,
    #[serde(default)]
    porta: Option<PortaCrua>,
}

/// A porta como veio, antes de conferir: um modo desconhecido ou um hash
/// torto é `422 porta_invalida`, e não o 400 de um JSON que não lê.
#[derive(Deserialize)]
struct PortaCrua {
    #[serde(default)]
    modo: String,
    #[serde(default)]
    senha_phc: Option<String>,
}

/// O modo de entrar de um pedido; `None` é `porta_invalida`.
fn porta_do_pedido(crua: Option<&PortaCrua>) -> Option<PortaDoServidor> {
    let Some(crua) = crua else {
        return Some(PortaDoServidor::Portao);
    };
    match (crua.modo.as_str(), crua.senha_phc.as_deref()) {
        ("portao", None) => Some(PortaDoServidor::Portao),
        ("senha", Some(phc)) => {
            PhcDaSenha::novo(phc).map(|senha_phc| PortaDoServidor::Senha { senha_phc })
        }
        _ => None,
    }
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
        ("GET", "/v1/linhas") => Resposta::json(200, json!({ "linhas": controlador.linhas() })),
        ("POST", "/v1/servidores") => {
            if !controlador.config.frota_ligada {
                return recusa(super::DESLIGADA);
            }
            let Some(credencial) = credencial else {
                return recusa(super::CREDENCIAL_INVALIDA);
            };
            let corpo: PedidoDeServidor = if pedido.corpo.is_empty() {
                PedidoDeServidor::default()
            } else {
                match crate::http::corpo_json(&pedido) {
                    Ok(c) => c,
                    Err(r) => return r,
                }
            };
            let Some(porta) = porta_do_pedido(corpo.porta.as_ref()) else {
                return recusa(super::PORTA_INVALIDA);
            };
            match controlador
                .pedir_com(credencial, &corpo.nome, corpo.linha.as_deref(), &porta)
                .await
            {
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
    fn a_porta_do_pedido() {
        let crua = |modo: &str, phc: Option<&str>| PortaCrua {
            modo: modo.into(),
            senha_phc: phc.map(str::to_owned),
        };
        let phc = crate::ordens::testes::PHC;
        assert_eq!(porta_do_pedido(None), Some(PortaDoServidor::Portao));
        assert_eq!(
            porta_do_pedido(Some(&crua("portao", None))),
            Some(PortaDoServidor::Portao)
        );
        assert_eq!(
            porta_do_pedido(Some(&crua("senha", Some(phc)))),
            Some(PortaDoServidor::Senha {
                senha_phc: PhcDaSenha::novo(phc).unwrap()
            })
        );
        for torta in [
            crua("convite", None),
            crua("", None),
            crua("senha", None),
            crua("senha", Some("a senha em claro")),
            crua("portao", Some(phc)),
        ] {
            assert_eq!(porta_do_pedido(Some(&torta)), None, "{}", torta.modo);
        }
    }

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
