//! **O modo de serviço**: o repasse do SEELE para as chamadas pessoais do
//! Premium (desenho «hospedagem, nomes e Premium», pedaço D).
//!
//! O mesmo repasse da ponte de um amigo, com três diferenças:
//!
//! - **só emite a credencial TURN de uma ligação a quem apresenta uma
//!   `CredencialPremium` válida com `chamadas_pela_vps`**, conferida com a
//!   chave pública do serviço de contas ([`ConfigDoServico::chave_do_servico`]);
//! - a credencial continua valendo **para um par de endereços só**: o IP de
//!   quem pediu (qualquer porta: o NAT dele escolhe) e o `destino` que ele
//!   disse (qualquer porta). Não vira relay aberto: o repasse continua
//!   recusando qualquer outro destino;
//! - **cada conta tem um teto de banda no mês** ([`crate::Config::teto_por_conta`]):
//!   os bytes de todas as ligações dela somam no mesmo contador.
//!
//! # O contrato com o app (combinado em 03/12)
//!
//! `POST /v1/turn`, `Authorization: SEELE-Premium <credencial>`, corpo
//! `{"destino": "<ip>"}` → `200 {"endereco": "host:porta", "usuario",
//! "senha", "vale_ate"}` (`vale_ate` em segundos UNIX). O `endereco` vem na
//! família (IPv4 ou IPv6) de quem pediu, e o `destino` tem de ser da mesma
//! família. Recusas `{"erro"}`: 401 `credencial_invalida`; 403 `sem_direito`
//! (sem `chamadas_pela_vps`) ou `cota_de_banda`; 400 `destino_invalido`;
//! 429 `devagar`.
//!
//! O app põe este degrau na escada das chamadas pessoais entre o TURN da
//! Cloudflare da própria pessoa e a ponte de um amigo, só com a credencial na
//! mão e a chave geral ligada (a credencial só sai das contas com ela
//! ligada).
//!
//! # Quem pediu
//!
//! O IP de quem pediu é o da conexão HTTP. Atrás do proxy TLS da VPS
//! ([`ConfigDoServico::atras_de_proxy`]), e só quando a conexão vem da
//! própria máquina, é o último do `X-Forwarded-For` (o que o proxy pôs).

use std::collections::HashMap;
use std::convert::Infallible;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use http_body_util::{BodyExt as _, Full, Limited};
use hyper::body::{Bytes, Incoming};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Request, Response};
use hyper_util::rt::{TokioIo, TokioTimer};
use seele_proto::credencial_premium::CredencialPremium;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::net::TcpListener;

use crate::{Alca, Conta};

/// O esquema do cabeçalho `Authorization`.
pub const ESQUEMA: &str = "SEELE-Premium";

/// O maior corpo aceito.
const TETO_DO_CORPO: usize = 1024;

/// Como o serviço atende.
#[derive(Debug, Clone)]
pub struct ConfigDoServico {
    /// A chave pública do serviço de contas, que assina as credenciais.
    pub chave_do_servico: [u8; 32],
    /// Por quanto tempo vale a credencial TURN de uma ligação (a alocação
    /// morre no fim dela; uma ligação mais longa pede outra).
    pub validade: Duration,
    /// Atrás do proxy TLS da VPS: o IP de quem pediu vem do
    /// `X-Forwarded-For`, quando a conexão é da própria máquina.
    pub atras_de_proxy: bool,
    /// Pedidos por minuto por conta.
    pub pedidos_por_minuto: u32,
    /// Aceita destino em endereço local (laço, rede privada). **Só nos
    /// testes**: no serviço, um destino que não é da internet não faz sentido
    /// por um repasse público, e abriria a rede interna da VPS.
    pub aceitar_destino_local: bool,
}

impl ConfigDoServico {
    /// Os padrões: 3 horas de validade, atrás do proxy, 10 pedidos por
    /// minuto por conta.
    #[must_use]
    pub fn nova(chave_do_servico: [u8; 32]) -> Self {
        Self {
            chave_do_servico,
            validade: Duration::from_secs(3 * 60 * 60),
            atras_de_proxy: true,
            pedidos_por_minuto: 10,
            aceitar_destino_local: false,
        }
    }
}

/// A credencial TURN de uma ligação, como vai ao app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CredencialDeLigacao {
    /// `host:porta` do repasse.
    pub endereco: String,
    /// O usuário TURN.
    pub usuario: String,
    /// A senha TURN.
    pub senha: String,
    /// Até quando vale, em segundos UNIX.
    pub vale_ate: u64,
}

/// Uma recusa: o status e o código do `{"erro"}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Recusa {
    /// O status HTTP.
    pub status: u16,
    /// O código.
    pub codigo: &'static str,
}

const CREDENCIAL_INVALIDA: Recusa = Recusa {
    status: 401,
    codigo: "credencial_invalida",
};
const SEM_DIREITO: Recusa = Recusa {
    status: 403,
    codigo: "sem_direito",
};
const COTA_DE_BANDA: Recusa = Recusa {
    status: 403,
    codigo: "cota_de_banda",
};
const DESTINO_INVALIDO: Recusa = Recusa {
    status: 400,
    codigo: "destino_invalido",
};
const DEVAGAR: Recusa = Recusa {
    status: 429,
    codigo: "devagar",
};

/// O serviço: os repasses (um por família de endereço) e a conferência.
pub struct Servico {
    config: ConfigDoServico,
    alcas: Vec<Alca>,
    pedidos: Mutex<HashMap<Conta, (u64, u32)>>,
}

impl std::fmt::Debug for Servico {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Servico")
            .field("alcas", &self.alcas)
            .finish_non_exhaustive()
    }
}

/// Um endereço da internet: nem laço, nem privado, nem de enlace, nem
/// multicast, nem o CGNAT, nem documentação.
#[must_use]
pub fn e_da_internet(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(v4) => {
            let [a, b, ..] = v4.octets();
            !(v4.is_unspecified()
                || v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_multicast()
                || v4.is_broadcast()
                || v4.is_documentation()
                || a == 0
                || (a == 100 && (64..128).contains(&b))
                || a >= 240)
        }
        IpAddr::V6(v6) => {
            let [primeiro, segundo, ..] = v6.segments();
            !(v6.is_unspecified()
                || v6.is_loopback()
                || v6.is_multicast()
                || (primeiro & 0xfe00) == 0xfc00
                || (primeiro & 0xffc0) == 0xfe80
                || (primeiro == 0x2001 && segundo == 0x0db8))
        }
    }
}

impl Servico {
    /// O serviço sobre os repasses já no ar (no máximo um de cada família).
    #[must_use]
    pub fn novo(config: ConfigDoServico, alcas: Vec<Alca>) -> Self {
        Self {
            config,
            alcas,
            pedidos: Mutex::new(HashMap::new()),
        }
    }

    /// Os repasses, para quem embute guardar o uso.
    #[must_use]
    pub fn alcas(&self) -> &[Alca] {
        &self.alcas
    }

    /// Emite a credencial de uma ligação. Ver o módulo.
    ///
    /// # Errors
    ///
    /// A [`Recusa`].
    pub fn pedir(
        &self,
        credencial: &str,
        de: IpAddr,
        destino: &str,
        agora: u64,
    ) -> Result<CredencialDeLigacao, Recusa> {
        let c =
            CredencialPremium::conferir(credencial.trim(), &self.config.chave_do_servico, agora)
                .map_err(|_| CREDENCIAL_INVALIDA)?;
        if !c.direitos.chamadas_pela_vps {
            return Err(SEM_DIREITO);
        }
        let de = de.to_canonical();
        let destino: IpAddr = destino
            .trim()
            .parse::<IpAddr>()
            .map_err(|_| DESTINO_INVALIDO)?
            .to_canonical();
        if destino.is_ipv4() != de.is_ipv4()
            || !(self.config.aceitar_destino_local || e_da_internet(destino))
        {
            return Err(DESTINO_INVALIDO);
        }
        let alca = self
            .alcas
            .iter()
            .find(|a| a.endereco_anunciado().is_ipv4() == de.is_ipv4())
            .ok_or(DESTINO_INVALIDO)?;
        {
            let minuto = agora / 60;
            let mut pedidos = self.pedidos.lock().unwrap_or_else(|e| e.into_inner());
            pedidos.retain(|_, (m, _)| *m == minuto);
            let vez = pedidos.entry(c.conta).or_insert((minuto, 0));
            if vez.1 >= self.config.pedidos_por_minuto {
                return Err(DEVAGAR);
            }
            vez.1 += 1;
        }
        if alca.conta_no_teto(&c.conta) {
            return Err(COTA_DE_BANDA);
        }
        let (usuario, senha) = alca.emitir_para_conta(
            [SocketAddr::new(de, 0), SocketAddr::new(destino, 0)],
            self.config.validade,
            c.conta,
        );
        Ok(CredencialDeLigacao {
            endereco: alca.endereco_anunciado().to_string(),
            usuario,
            senha,
            vale_ate: agora.saturating_add(self.config.validade.as_secs()),
        })
    }

    /// O IP de quem pediu, pela conexão e pelo `X-Forwarded-For`.
    fn quem_pediu(&self, conexao: SocketAddr, encaminhado: Option<&str>) -> IpAddr {
        let ip = conexao.ip().to_canonical();
        if self.config.atras_de_proxy && ip.is_loopback() {
            if let Some(ultimo) = encaminhado
                .and_then(|e| e.rsplit(',').next())
                .and_then(|u| u.trim().parse::<IpAddr>().ok())
            {
                return ultimo.to_canonical();
            }
        }
        ip
    }
}

#[derive(Deserialize)]
struct Corpo {
    destino: String,
}

fn agora() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

fn responder(status: u16, corpo: &serde_json::Value) -> Response<Full<Bytes>> {
    Response::builder()
        .status(status)
        .header("content-type", "application/json")
        .header("cache-control", "no-store")
        .body(Full::new(Bytes::from(
            serde_json::to_vec(corpo).unwrap_or_default(),
        )))
        .unwrap_or_else(|_| Response::new(Full::new(Bytes::new())))
}

fn recusa(r: Recusa) -> Response<Full<Bytes>> {
    responder(r.status, &json!({ "erro": r.codigo }))
}

async fn tratar(
    servico: Arc<Servico>,
    pedido: Request<Incoming>,
    de: SocketAddr,
) -> Response<Full<Bytes>> {
    if pedido.uri().path() != "/v1/turn" {
        return responder(404, &json!({"erro": "rota_desconhecida"}));
    }
    if pedido.method() != hyper::Method::POST {
        return responder(405, &json!({"erro": "metodo"}));
    }
    let cabecalho = |nome: &str| {
        pedido
            .headers()
            .get(nome)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned)
    };
    let autorizacao = cabecalho("authorization");
    let encaminhado = cabecalho("x-forwarded-for");
    let Some(credencial) = autorizacao
        .as_deref()
        .and_then(|a| a.trim().split_once(' '))
        .filter(|(esquema, _)| esquema.eq_ignore_ascii_case(ESQUEMA))
        .map(|(_, c)| c.trim().to_owned())
    else {
        return recusa(CREDENCIAL_INVALIDA);
    };
    let Ok(corpo) = Limited::new(pedido.into_body(), TETO_DO_CORPO)
        .collect()
        .await
    else {
        return responder(413, &json!({"erro": "corpo_grande_demais"}));
    };
    let Ok(corpo) = serde_json::from_slice::<Corpo>(&corpo.to_bytes()) else {
        return recusa(DESTINO_INVALIDO);
    };
    let quem = servico.quem_pediu(de, encaminhado.as_deref());
    match servico.pedir(&credencial, quem, &corpo.destino, agora()) {
        Ok(c) => responder(200, &json!(c)),
        Err(r) => recusa(r),
    }
}

/// Serve o HTTP no `ouvinte` até o processo acabar.
pub async fn servir(servico: Arc<Servico>, ouvinte: TcpListener) {
    loop {
        let Ok((tcp, de)) = ouvinte.accept().await else {
            tokio::time::sleep(Duration::from_millis(100)).await;
            continue;
        };
        let servico = Arc::clone(&servico);
        tokio::spawn(async move {
            let atender = service_fn(move |pedido| {
                let servico = Arc::clone(&servico);
                async move { Ok::<_, Infallible>(tratar(servico, pedido, de).await) }
            });
            let _ = http1::Builder::new()
                .timer(TokioTimer::new())
                .header_read_timeout(Duration::from_secs(10))
                .serve_connection(TokioIo::new(tcp), atender)
                .await;
        });
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod testes {
    use super::*;

    #[test]
    fn so_destino_da_internet() {
        for local in [
            "127.0.0.1",
            "10.1.2.3",
            "192.168.0.1",
            "172.16.0.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "224.0.0.1",
            "255.255.255.255",
            "203.0.113.7",
            "::1",
            "fe80::1",
            "fd00::1",
            "2001:db8::1",
            "::ffff:127.0.0.1",
        ] {
            assert!(!e_da_internet(local.parse().unwrap()), "{local}");
        }
        for publico in [
            "8.8.8.8",
            "177.10.20.30",
            "2800:3f0:4001::1",
            "::ffff:8.8.8.8",
        ] {
            assert!(e_da_internet(publico.parse().unwrap()), "{publico}");
        }
    }

    #[test]
    fn quem_pediu_pelo_proxy_so_da_propria_maquina() {
        let mut config = ConfigDoServico::nova([0; 32]);
        let s = Servico::novo(config.clone(), Vec::new());
        let local: SocketAddr = "127.0.0.1:5000".parse().unwrap();
        let de_fora: SocketAddr = "8.8.8.8:5000".parse().unwrap();
        let xff = Some("1.2.3.4, 177.10.20.30");
        assert_eq!(
            s.quem_pediu(local, xff),
            "177.10.20.30".parse::<IpAddr>().unwrap()
        );
        // De fora, o cabeçalho não vale: qualquer um o escreveria.
        assert_eq!(s.quem_pediu(de_fora, xff), de_fora.ip());
        assert_eq!(s.quem_pediu(local, Some("lixo")), local.ip());
        config.atras_de_proxy = false;
        let s = Servico::novo(config, Vec::new());
        assert_eq!(s.quem_pediu(local, xff), local.ip());
    }
}
