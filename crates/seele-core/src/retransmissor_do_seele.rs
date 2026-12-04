//! **O retransmissor do SEELE, do lado de quem liga** (desenho de hospedagem,
//! nomes e Premium, pedaço D): o degrau Premium da escada das chamadas
//! pessoais, entre o TURN da Cloudflare da própria pessoa e a ponte de um
//! amigo.
//!
//! O servidor é o `seele-repasse` em modo serviço, na frota do SEELE: ele só
//! emite a credencial TURN de uma ligação a quem apresenta a credencial
//! Premium com `chamadas_pela_vps`, e só para o par de endereços da ligação.
//! Não é relay aberto.
//!
//! # O contrato
//!
//! `POST {repasse}/v1/turn`, com `Authorization: SEELE-Premium <credencial>` e
//! o corpo `{destino: "<ip>"}` → `200 {endereco: "host:porta", usuario, senha,
//! vale_ate}`. O par da ligação é (o IP de quem fez o `POST`, qualquer porta)
//! e (o destino, qualquer porta): **o pedido sai pela mesma família (IPv4 ou
//! IPv6) do destino**, e o `endereco` volta nela. O par usuário e senha é
//! de um TURN comum, e o realm (o domínio do produto) vem no desafio do próprio TURN
//! (`seele_enlace::relay::cliente`), sem nada a configurar aqui. As recusas
//! são `{erro}`: `401 credencial_invalida`, `403 sem_direito | cota_de_banda`,
//! `400 destino_invalido`, `429 devagar` ([`Recusa`], cada uma com a sua
//! frase no registro); qualquer uma é «nenhum relay agora», e a escada segue
//! para a ponte de um amigo.
//!
//! A produção será o `turn.` do domínio do produto, que entra em
//! [`URL_DO_RETRANSMISSOR_PADRAO`] quando estiver no ar.
//!
//! **Só entra com a credencial e a chave geral ligada**: quem monta a escada
//! só cria esta fonte nesse caso, e a credencial é perguntada de novo a cada
//! ligação ([`fonte`]). Sem endereço configurado ([`VARIAVEL_DO_RETRANSMISSOR`]),
//! o degrau não existe.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::time::Duration;

use serde::Deserialize;

use crate::enlace::{DestinoDoRelay, FonteDeRelays};

/// A variável com o endereço do retransmissor do SEELE.
pub const VARIAVEL_DO_RETRANSMISSOR: &str = "SEELE_REPASSE_PREMIUM";

/// O endereço do retransmissor oficial: o `seele-repasse-servico` atrás do
/// Caddy de `turn.seele.sh` (no ar desde 04/12/2026, no primeiro host da
/// frota). A [`VARIAVEL_DO_RETRANSMISSOR`] passa à frente dele.
pub const URL_DO_RETRANSMISSOR_PADRAO: Option<&str> = Some("https://turn.seele.sh");

/// O prazo do pedido da credencial: a ligação já esperou o direto não abrir.
const PRAZO_DO_PEDIDO: Duration = Duration::from_secs(4);

/// O endereço do retransmissor que este aparelho usa, se há um que serve.
#[must_use]
pub fn url_do_retransmissor() -> Option<String> {
    std::env::var(VARIAVEL_DO_RETRANSMISSOR)
        .ok()
        .filter(|url| !url.trim().is_empty())
        .or_else(|| URL_DO_RETRANSMISSOR_PADRAO.map(str::to_owned))
        .and_then(|url| crate::conta::url_que_serve(&url))
}

/// Por que o retransmissor não deu o relay. Nenhuma para a ligação: a escada
/// segue para a ponte de um amigo, e o registro diz qual foi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recusa {
    /// `401 credencial_invalida`: a credencial venceu ou não confere.
    CredencialInvalida,
    /// `403 sem_direito`: a credencial não dá as chamadas pela VPS.
    SemDireito,
    /// `403 cota_de_banda`: a banda do mês acabou.
    CotaDeBanda,
    /// `400 destino_invalido`: o IP do outro lado não é um destino aceito.
    DestinoInvalido,
    /// `429 devagar`: pedidos demais em pouco tempo.
    Devagar,
    /// Outra recusa, sem rede, ou uma resposta que não se lê.
    Outra,
}

impl Recusa {
    /// A recusa de uma resposta que não foi 2xx, pelo `{erro}` do corpo e,
    /// sem ele, pelo status.
    #[must_use]
    pub fn de(status: u16, corpo: &[u8]) -> Self {
        let erro = serde_json::from_slice::<serde_json::Value>(corpo)
            .ok()
            .and_then(|v| v.get("erro").and_then(|e| e.as_str()).map(str::to_owned));
        match (erro.as_deref(), status) {
            (Some("credencial_invalida"), _) | (None, 401) => Self::CredencialInvalida,
            (Some("sem_direito"), _) => Self::SemDireito,
            (Some("cota_de_banda"), _) => Self::CotaDeBanda,
            (Some("destino_invalido"), _) | (None, 400) => Self::DestinoInvalido,
            (Some("devagar"), _) | (None, 429) => Self::Devagar,
            _ => Self::Outra,
        }
    }

    /// O nome da recusa, como o retransmissor o manda.
    #[must_use]
    pub fn codigo(self) -> &'static str {
        match self {
            Self::CredencialInvalida => "credencial_invalida",
            Self::SemDireito => "sem_direito",
            Self::CotaDeBanda => "cota_de_banda",
            Self::DestinoInvalido => "destino_invalido",
            Self::Devagar => "devagar",
            Self::Outra => "outra",
        }
    }

    /// A frase do registro: o que houve e o que a ligação faz.
    #[must_use]
    pub fn frase(self) -> &'static str {
        match self {
            Self::CredencialInvalida => {
                "o retransmissor do SEELE não aceitou a credencial Premium (vencida ou de outra chave); a ligação segue pela ponte de um amigo"
            }
            Self::SemDireito => {
                "o plano desta conta não inclui as chamadas pela VPS do SEELE; a ligação segue pela ponte de um amigo"
            }
            Self::CotaDeBanda => {
                "a banda do mês das chamadas pela VPS do SEELE acabou; a ligação segue pela ponte de um amigo"
            }
            Self::DestinoInvalido => {
                "o retransmissor do SEELE recusou o endereço do outro lado; a ligação segue pela ponte de um amigo"
            }
            Self::Devagar => {
                "pedidos demais ao retransmissor do SEELE em pouco tempo; a ligação segue pela ponte de um amigo"
            }
            Self::Outra => {
                "o retransmissor do SEELE não respondeu como devia; a ligação segue pela ponte de um amigo"
            }
        }
    }
}

#[derive(Deserialize)]
struct Resposta {
    endereco: String,
    usuario: String,
    senha: String,
}

/// **A fonte do degrau**: a cada ligação que precisar de relay, pede a
/// credencial Premium a `credencial` (que só dá uma com a chave ligada e
/// `chamadas_pela_vps`) e, com ela, a credencial TURN do par ao retransmissor
/// em `url`, para cada família do destino (IPv4 primeiro).
pub fn fonte<F, P>(url: String, credencial: F) -> FonteDeRelays
where
    F: Fn() -> P + Send + Sync + 'static,
    P: std::future::Future<Output = Option<String>> + Send + 'static,
{
    let credencial = std::sync::Arc::new(credencial);
    FonteDeRelays::com_destino(move |destino| {
        let url = url.clone();
        let credencial = std::sync::Arc::clone(&credencial);
        async move {
            let Some(transporte) = credencial().await else {
                return Vec::new();
            };
            relays_para(&url, &transporte, &destino).await
        }
    })
}

/// Os relays do retransmissor para este destino: um por família, IPv4
/// primeiro, os que o retransmissor deu.
async fn relays_para(
    url: &str,
    credencial: &str,
    destino: &DestinoDoRelay,
) -> Vec<seele_enlace::Relay> {
    let mut relays = Vec::new();
    for v4 in [true, false] {
        let Some(ip) = destino
            .ips_do_anfitriao
            .iter()
            .copied()
            .find(|ip| ip.is_ipv4() == v4)
        else {
            continue;
        };
        match pedir(url, credencial, ip).await {
            Ok(relay) => relays.push(relay),
            Err(recusa) => tracing::info!(recusa = recusa.codigo(), v4, "{}", recusa.frase()),
        }
    }
    relays
}

/// Um pedido, pela família de `destino`.
async fn pedir(
    url: &str,
    credencial: &str,
    destino: IpAddr,
) -> Result<seele_enlace::Relay, Recusa> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    // O par é o IP de quem pede: o pedido sai pela família do destino.
    let local = if destino.is_ipv4() {
        IpAddr::V4(Ipv4Addr::UNSPECIFIED)
    } else {
        IpAddr::V6(Ipv6Addr::UNSPECIFIED)
    };
    let http = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(PRAZO_DO_PEDIDO)
        .local_address(local)
        .build()
        .map_err(|_| Recusa::Outra)?;
    let resposta = http
        .post(format!("{url}/v1/turn"))
        .header(
            reqwest::header::AUTHORIZATION,
            format!("{} {credencial}", crate::frota::ESQUEMA_DA_AUTORIZACAO),
        )
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .body(serde_json::json!({ "destino": destino.to_string() }).to_string())
        .send()
        .await
        .map_err(|_| Recusa::Outra)?;
    let status = resposta.status();
    let bytes = resposta.bytes().await.map_err(|_| Recusa::Outra)?;
    if bytes.len() > 16 * 1024 {
        return Err(Recusa::Outra);
    }
    if !status.is_success() {
        return Err(Recusa::de(status.as_u16(), &bytes));
    }
    let lida: Resposta = serde_json::from_slice(&bytes).map_err(|_| Recusa::Outra)?;
    let endereco = resolver_na_familia(&lida.endereco, destino.is_ipv4())
        .await
        .ok_or(Recusa::Outra)?;
    Ok(seele_enlace::Relay {
        endereco,
        usuario: lida.usuario,
        senha: lida.senha,
        origem: seele_enlace::OrigemDoRelay::DoSeele,
    })
}

/// `host:porta` resolvido, só na família pedida.
async fn resolver_na_familia(endereco: &str, v4: bool) -> Option<SocketAddr> {
    if let Ok(direto) = endereco.parse::<SocketAddr>() {
        return (direto.is_ipv4() == v4).then_some(direto);
    }
    tokio::net::lookup_host(endereco)
        .await
        .ok()?
        .find(|candidato| candidato.is_ipv4() == v4)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::conta::servidor_falso::ServidorFalso;

    fn destino(ips: &[&str]) -> DestinoDoRelay {
        DestinoDoRelay {
            ips_do_anfitriao: ips.iter().map(|ip| ip.parse().unwrap()).collect(),
        }
    }

    #[tokio::test]
    async fn com_a_credencial_o_retransmissor_da_o_relay_do_par() {
        let repasse = ServidorFalso::subir().await;
        repasse.responder(
            "/v1/turn",
            200,
            r#"{"endereco":"127.0.0.1:3478","usuario":"u1","senha":"s1","vale_ate":1800000600}"#,
        );
        let fonte = fonte(repasse.url.clone(), || async {
            Some("AAAA.BBBB".to_owned())
        });
        let relays = fonte.pedir(destino(&["203.0.113.7"])).await;
        assert_eq!(relays.len(), 1);
        assert_eq!(relays[0].endereco, "127.0.0.1:3478".parse().unwrap());
        assert_eq!(relays[0].usuario, "u1");
        assert_eq!(relays[0].origem, seele_enlace::OrigemDoRelay::DoSeele);
        let pedidos = repasse.pedidos();
        assert_eq!(pedidos.len(), 1);
        assert_eq!(pedidos[0].caminho, "/v1/turn");
        assert_eq!(
            pedidos[0].autorizacao.as_deref(),
            Some("SEELE-Premium AAAA.BBBB")
        );
        let corpo: serde_json::Value = serde_json::from_str(&pedidos[0].corpo).unwrap();
        assert_eq!(corpo, serde_json::json!({ "destino": "203.0.113.7" }));
    }

    #[tokio::test]
    async fn sem_credencial_nem_se_pergunta_e_a_recusa_e_nenhum_relay() {
        let repasse = ServidorFalso::subir().await;
        let sem = fonte(repasse.url.clone(), || async { None });
        assert!(sem.pedir(destino(&["203.0.113.7"])).await.is_empty());
        assert!(
            repasse.pedidos().is_empty(),
            "sem credencial, nada vai à rede"
        );

        let com = fonte(repasse.url.clone(), || async {
            Some("AAAA.BBBB".to_owned())
        });
        for (status, corpo) in [
            (403, r#"{"erro":"sem_direito"}"#),
            (403, r#"{"erro":"cota_de_banda"}"#),
            (401, r#"{"erro":"credencial_invalida"}"#),
            (400, r#"{"erro":"destino_invalido"}"#),
            (429, r#"{"erro":"devagar"}"#),
            (200, "não é json"),
            // O endereço noutra família que a do pedido não serve.
            (
                200,
                r#"{"endereco":"[::1]:3478","usuario":"u","senha":"s","vale_ate":1}"#,
            ),
        ] {
            repasse.responder("/v1/turn", status, corpo);
            assert!(
                com.pedir(destino(&["203.0.113.7"])).await.is_empty(),
                "{corpo}"
            );
        }
        // Sem IP do anfitrião, nada a pedir.
        assert!(com.pedir(destino(&[])).await.is_empty());
    }

    /// Cada recusa do contrato tem o seu nome e a sua frase, e todas dizem
    /// que a ligação segue pela ponte de um amigo.
    #[test]
    fn cada_recusa_tem_nome_e_frase() {
        let casos = [
            (
                401,
                r#"{"erro":"credencial_invalida"}"#,
                Recusa::CredencialInvalida,
            ),
            (403, r#"{"erro":"sem_direito"}"#, Recusa::SemDireito),
            (403, r#"{"erro":"cota_de_banda"}"#, Recusa::CotaDeBanda),
            (
                400,
                r#"{"erro":"destino_invalido"}"#,
                Recusa::DestinoInvalido,
            ),
            (429, r#"{"erro":"devagar"}"#, Recusa::Devagar),
            (429, "", Recusa::Devagar),
            (401, "", Recusa::CredencialInvalida),
            (500, "pane", Recusa::Outra),
        ];
        for (status, corpo, esperada) in casos {
            assert_eq!(
                Recusa::de(status, corpo.as_bytes()),
                esperada,
                "{status} {corpo}"
            );
        }
        let frases: std::collections::HashSet<_> =
            casos.iter().map(|(_, _, r)| r.frase()).collect();
        assert_eq!(frases.len(), 6, "duas recusas com a mesma frase");
        assert!(frases
            .iter()
            .all(|f| f.ends_with("segue pela ponte de um amigo")));
    }
}
