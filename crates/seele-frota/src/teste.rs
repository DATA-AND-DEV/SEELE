//! **As peças de mentira dos testes**: a API da Vultr e a rota interna das
//! contas, em `127.0.0.1`, com estado em memória.
//!
//! Só nos testes deste crate e de quem liga a feature `de-mentira`. Nunca no
//! produto. **Nada aqui fala com a Vultr de verdade.**
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    missing_docs
)]

use std::collections::HashMap;
use std::convert::Infallible;
use std::sync::{Arc, Mutex};

use base64::Engine as _;
use http_body_util::{BodyExt as _, Full};
use hyper::body::{Bytes, Incoming};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Request, Response};
use hyper_util::rt::TokioIo;
use serde_json::{json, Value};

use crate::vultr::Url;

/// Uma instância como a API de mentira a guarda.
#[derive(Debug, Clone)]
pub struct InstanciaDeMentira {
    pub id: String,
    pub regiao: String,
    pub plano: String,
    pub os_id: u64,
    pub rotulo: String,
    pub etiquetas: Vec<String>,
    /// O cloud-init já decodificado do base64.
    pub cloud_init: String,
    pub ip: String,
    pub no_ar: bool,
}

impl InstanciaDeMentira {
    fn json(&self) -> Value {
        json!({
            "id": self.id,
            "main_ip": self.ip,
            "v6_main_ip": "",
            "status": if self.no_ar { "active" } else { "pending" },
            "power_status": if self.no_ar { "running" } else { "stopped" },
            "region": self.regiao,
            "plan": self.plano,
            "label": self.rotulo,
            "tags": self.etiquetas,
            // A Vultr de verdade devolve a senha de root ao criar: a de
            // mentira também, para o teste provar que ela não é lida.
            "default_password": "senha-de-root-de-mentira",
        })
    }
}

#[derive(Default)]
struct EstadoDaVultr {
    instancias: Vec<InstanciaDeMentira>,
    contador: u32,
    por_pagina: Option<usize>,
    recusa: Option<(u16, String)>,
    pedidos: u32,
}

/// A API da Vultr de mentira. Confere o `Authorization: Bearer <token>`.
#[derive(Clone)]
pub struct VultrDeMentira {
    url: String,
    estado: Arc<Mutex<EstadoDaVultr>>,
}

impl VultrDeMentira {
    /// Sobe a API, que só aceita `token`.
    pub async fn subir(token: &str) -> Self {
        let estado = Arc::new(Mutex::new(EstadoDaVultr::default()));
        let token = format!("Bearer {token}");
        let compartilhado = Arc::clone(&estado);
        let url = servir(move |metodo, caminho, autorizacao, corpo| {
            let mut e = compartilhado.lock().unwrap();
            e.pedidos += 1;
            if autorizacao.as_deref() != Some(token.as_str()) {
                return (401, json!({"error": "Invalid API token.", "status": 401}));
            }
            vultr(&mut e, &metodo, &caminho, &corpo)
        })
        .await;
        Self {
            url: format!("{url}/v2"),
            estado,
        }
    }

    /// A raiz, com o `/v2`.
    pub fn url(&self) -> Url {
        Url::parse(&self.url).unwrap()
    }

    /// As instâncias guardadas.
    pub fn instancias(&self) -> Vec<InstanciaDeMentira> {
        self.estado.lock().unwrap().instancias.clone()
    }

    /// Quantos pedidos chegaram.
    pub fn pedidos(&self) -> u32 {
        self.estado.lock().unwrap().pedidos
    }

    /// A máquina nasce: ganha IP (`127.0.0.1`, para o agente de teste) e liga.
    pub fn nascer(&self, id: &str) {
        let mut e = self.estado.lock().unwrap();
        let i = e.instancias.iter_mut().find(|i| i.id == id).unwrap();
        i.ip = "127.0.0.1".into();
        i.no_ar = true;
    }

    /// A listagem passa a vir em páginas de `n`.
    pub fn paginar_de(&self, n: usize) {
        self.estado.lock().unwrap().por_pagina = Some(n);
    }

    /// Criar passa a ser recusado com este status e esta frase.
    pub fn recusar_criacao(&self, status: u16, frase: &str) {
        self.estado.lock().unwrap().recusa = Some((status, frase.into()));
    }
}

fn vultr(e: &mut EstadoDaVultr, metodo: &str, caminho: &str, corpo: &[u8]) -> (u16, Value) {
    let (rota, consulta) = caminho.split_once('?').unwrap_or((caminho, ""));
    let parametros: HashMap<&str, &str> = consulta
        .split('&')
        .filter_map(|p| p.split_once('='))
        .collect();
    match (metodo, rota) {
        ("POST", "/v2/instances") => {
            if let Some((status, frase)) = e.recusa.clone() {
                return (status, json!({"error": frase, "status": status}));
            }
            let v: Value = serde_json::from_slice(corpo).unwrap();
            e.contador += 1;
            let cloud_init = base64::engine::general_purpose::STANDARD
                .decode(v["user_data"].as_str().unwrap_or_default())
                .unwrap();
            let i = InstanciaDeMentira {
                id: format!("00000000-0000-4000-8000-{:012}", e.contador),
                regiao: v["region"].as_str().unwrap().into(),
                plano: v["plan"].as_str().unwrap().into(),
                os_id: v["os_id"].as_u64().unwrap(),
                rotulo: v["label"].as_str().unwrap().into(),
                etiquetas: serde_json::from_value(v["tags"].clone()).unwrap_or_default(),
                cloud_init: String::from_utf8(cloud_init).unwrap(),
                ip: "0.0.0.0".into(),
                no_ar: false,
            };
            let resposta = json!({"instance": i.json()});
            e.instancias.push(i);
            (202, resposta)
        }
        ("GET", "/v2/instances") => {
            let etiqueta = parametros.get("tag").copied();
            let todas: Vec<&InstanciaDeMentira> = e
                .instancias
                .iter()
                .filter(|i| etiqueta.is_none_or(|t| i.etiquetas.iter().any(|x| x == t)))
                .collect();
            let inicio: usize = parametros
                .get("cursor")
                .and_then(|c| c.strip_prefix("p"))
                .and_then(|c| c.parse().ok())
                .unwrap_or(0);
            let tamanho = e.por_pagina.unwrap_or(100);
            let pagina: Vec<Value> = todas
                .iter()
                .skip(inicio)
                .take(tamanho)
                .map(|i| i.json())
                .collect();
            let proximo = if inicio + tamanho < todas.len() {
                format!("p{}", inicio + tamanho)
            } else {
                String::new()
            };
            (
                200,
                json!({"instances": pagina, "meta": {"total": todas.len(), "links": {"next": proximo, "prev": ""}}}),
            )
        }
        (_, r) if r.starts_with("/v2/instances/") => {
            let id = &r["/v2/instances/".len()..];
            let posicao = e.instancias.iter().position(|i| i.id == id);
            match (metodo, posicao) {
                ("GET", Some(p)) => (200, json!({"instance": e.instancias[p].json()})),
                ("DELETE", Some(p)) => {
                    e.instancias.remove(p);
                    (204, Value::Null)
                }
                _ => (404, json!({"error": "Invalid instance-id.", "status": 404})),
            }
        }
        _ => (404, json!({"error": "no route", "status": 404})),
    }
}

/// Sobe um servidor HTTP em `127.0.0.1` que entrega cada pedido a `tratar`
/// (método, caminho com a consulta, `Authorization`, corpo) e devolve a raiz.
pub(crate) async fn servir<F>(tratar: F) -> String
where
    F: Fn(String, String, Option<String>, Vec<u8>) -> (u16, Value) + Send + Sync + 'static,
{
    servir_com_cabecalhos(move |metodo, caminho, cabecalhos, corpo| {
        let autorizacao = cabecalhos.get("authorization").cloned();
        tratar(metodo, caminho, autorizacao, corpo)
    })
    .await
}

/// Como [`servir`], com todos os cabeçalhos (em minúsculas).
pub(crate) async fn servir_com_cabecalhos<F>(tratar: F) -> String
where
    F: Fn(String, String, HashMap<String, String>, Vec<u8>) -> (u16, Value) + Send + Sync + 'static,
{
    let ouvinte = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endereco = ouvinte.local_addr().unwrap();
    let tratar = Arc::new(tratar);
    tokio::spawn(async move {
        while let Ok((conexao, _)) = ouvinte.accept().await {
            let tratar = Arc::clone(&tratar);
            tokio::spawn(async move {
                let servico = service_fn(move |pedido: Request<Incoming>| {
                    let tratar = Arc::clone(&tratar);
                    async move {
                        let metodo = pedido.method().to_string();
                        let caminho = pedido
                            .uri()
                            .path_and_query()
                            .map(|p| p.as_str().to_owned())
                            .unwrap_or_default();
                        let cabecalhos = pedido
                            .headers()
                            .iter()
                            .filter_map(|(n, v)| {
                                Some((n.as_str().to_ascii_lowercase(), v.to_str().ok()?.to_owned()))
                            })
                            .collect();
                        let corpo = pedido
                            .into_body()
                            .collect()
                            .await
                            .unwrap()
                            .to_bytes()
                            .to_vec();
                        let (status, valor) = tratar(metodo, caminho, cabecalhos, corpo);
                        let corpo = if valor.is_null() {
                            Vec::new()
                        } else {
                            serde_json::to_vec(&valor).unwrap()
                        };
                        Ok::<_, Infallible>(
                            Response::builder()
                                .status(status)
                                .header("content-type", "application/json")
                                .body(Full::new(Bytes::from(corpo)))
                                .unwrap(),
                        )
                    }
                });
                let _ = http1::Builder::new()
                    .serve_connection(TokioIo::new(conexao), servico)
                    .await;
            });
        }
    });
    format!("http://{endereco}")
}

/// Um servidor como as contas de mentira o guardam.
#[derive(Debug, Clone)]
pub struct NaContaDeMentira {
    pub gravacao: Value,
    pub bancado: bool,
    pub sem_bancar_desde: Option<u64>,
    pub aparencia_pendente: Option<Value>,
    pub mods_pendente: Option<Value>,
    pub titular_beta: bool,
}

#[derive(Default)]
struct EstadoDasContas {
    servidores: std::collections::BTreeMap<String, NaContaDeMentira>,
    /// A aparência real de cada servidor, como a frota a gravou.
    aparencias_atuais: std::collections::BTreeMap<String, Value>,
    /// As imagens recebidas, pelo hash.
    imagens: std::collections::BTreeMap<String, Vec<u8>>,
    /// Quantas gravações da aparência real foram aceitas.
    gravacoes_da_aparencia: u32,
    /// O conjunto de MODs real de cada servidor, como a frota o gravou, e
    /// quantas gravações.
    mods_atuais: std::collections::BTreeMap<String, Value>,
    gravacoes_dos_mods: u32,
    /// Sem a rota dos MODs (umas contas 2.0.5): 404.
    sem_a_rota_dos_mods: bool,
    /// Quantas imagens chegaram (repetidas inclusive).
    envios_de_imagem: u32,
    gravacoes: u32,
    recusadas: u32,
    fora_do_ar: bool,
}

/// A rota interna das contas, de mentira: confere a assinatura da frota (a
/// mesma conta da `contas::mensagem_assinada`, refeita aqui à mão) e guarda
/// os servidores em memória.
#[derive(Clone)]
pub struct ContasDeMentira {
    url: String,
    estado: Arc<Mutex<EstadoDasContas>>,
}

fn confere(
    chave: &ed25519_dalek::VerifyingKey,
    metodo: &str,
    caminho: &str,
    cabecalhos: &HashMap<String, String>,
    corpo: &[u8],
) -> bool {
    use sha2::Digest as _;
    let (Some(carimbo), Some(assinatura)) = (
        cabecalhos.get("seele-frota-carimbo"),
        cabecalhos.get("seele-frota-assinatura"),
    ) else {
        return false;
    };
    let Ok(n) = carimbo.parse::<u64>() else {
        return false;
    };
    let agora = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    if n.abs_diff(agora) > 300 {
        return false;
    }
    let mut m = b"seele/frota/interno/v1\n".to_vec();
    m.extend_from_slice(metodo.as_bytes());
    m.push(b'\n');
    m.extend_from_slice(caminho.as_bytes());
    m.push(b'\n');
    m.extend_from_slice(carimbo.as_bytes());
    m.push(b'\n');
    m.extend_from_slice(&sha2::Sha256::digest(corpo));
    let Ok(bytes) = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(assinatura) else {
        return false;
    };
    let Ok(assinatura) = ed25519_dalek::Signature::from_slice(&bytes) else {
        return false;
    };
    chave.verify_strict(&m, &assinatura).is_ok()
}

impl ContasDeMentira {
    /// Sobe as contas, que só aceitam a frota desta chave pública.
    pub async fn subir(chave_da_frota: [u8; 32]) -> Self {
        let chave = ed25519_dalek::VerifyingKey::from_bytes(&chave_da_frota).unwrap();
        let estado = Arc::new(Mutex::new(EstadoDasContas::default()));
        let compartilhado = Arc::clone(&estado);
        let url = servir_com_cabecalhos(move |metodo, caminho, cabecalhos, corpo| {
            let mut e = compartilhado.lock().unwrap();
            if e.fora_do_ar {
                return (503, json!({"erro": "fora_do_ar"}));
            }
            if !confere(&chave, &metodo, &caminho, &cabecalhos, &corpo) {
                e.recusadas += 1;
                return (401, json!({"erro": "frota_nao_autorizada"}));
            }
            match (metodo.as_str(), caminho.as_str()) {
                ("GET", "/interno/v1/servidores-na-vps") => {
                    let lista: Vec<Value> = e
                        .servidores
                        .iter()
                        .map(|(id, s)| {
                            let mut v = json!({
                                "id": id,
                                "conta_titular": s.gravacao["conta_titular"],
                                "estado": s.gravacao["estado"],
                                "bancado": s.bancado,
                                "sem_bancar_desde": s.sem_bancar_desde,
                                "titular_beta": s.titular_beta,
                            });
                            if let Some(a) = &s.aparencia_pendente {
                                v["aparencia_pendente"] = a.clone();
                            }
                            if let Some(m) = &s.mods_pendente {
                                v["mods_pendente"] = m.clone();
                            }
                            v
                        })
                        .collect();
                    (200, json!({"servidores": lista}))
                }
                ("PUT", c)
                    if c.starts_with("/interno/v1/servidores-na-vps/")
                        && c.ends_with("/aparencia-atual") =>
                {
                    let id = c["/interno/v1/servidores-na-vps/".len()..]
                        .trim_end_matches("/aparencia-atual")
                        .to_owned();
                    let Ok(resumo) = serde_json::from_slice::<Value>(&corpo) else {
                        return (400, json!({"erro": "pedido_invalido"}));
                    };
                    // As imagens de até 4 MiB que ainda não chegaram.
                    let faltam: Vec<String> = ["icone", "icone_animado", "banner"]
                        .iter()
                        .filter_map(|campo| resumo.get(*campo).filter(|v| !v.is_null()))
                        .filter(|i| i["bytes"].as_u64().unwrap_or(0) <= 4 * 1024 * 1024)
                        .filter_map(|i| i["sha256"].as_str().map(str::to_owned))
                        .filter(|h| !e.imagens.contains_key(h))
                        .collect();
                    if !faltam.is_empty() {
                        return (409, json!({"erro": "imagens_ausentes", "faltam": faltam}));
                    }
                    e.gravacoes_da_aparencia += 1;
                    e.aparencias_atuais.insert(id, resumo);
                    (204, Value::Null)
                }
                ("PUT", c)
                    if c.starts_with("/interno/v1/servidores-na-vps/")
                        && c.ends_with("/mods-atuais") =>
                {
                    if e.sem_a_rota_dos_mods {
                        return (404, json!({"erro": "rota"}));
                    }
                    let id = c["/interno/v1/servidores-na-vps/".len()..]
                        .trim_end_matches("/mods-atuais")
                        .to_owned();
                    let Ok(resumo) = serde_json::from_slice::<Value>(&corpo) else {
                        return (400, json!({"erro": "pedido_invalido"}));
                    };
                    e.gravacoes_dos_mods += 1;
                    e.mods_atuais.insert(id, resumo);
                    (204, Value::Null)
                }
                ("PUT", c) if c.starts_with("/interno/v1/imagens-de-servidor/") => {
                    use sha2::Digest as _;
                    let sha256 = c["/interno/v1/imagens-de-servidor/".len()..].to_owned();
                    let visto: String = sha2::Sha256::digest(&corpo)
                        .iter()
                        .map(|b| format!("{b:02x}"))
                        .collect();
                    if visto != sha256 {
                        return (400, json!({"erro": "pedido_invalido"}));
                    }
                    e.envios_de_imagem += 1;
                    e.imagens.insert(sha256, corpo.clone());
                    (204, Value::Null)
                }
                ("PUT", c) if c.starts_with("/interno/v1/servidores-na-vps/") => {
                    let id = c["/interno/v1/servidores-na-vps/".len()..].to_owned();
                    let Ok(gravacao) = serde_json::from_slice::<Value>(&corpo) else {
                        return (400, json!({"erro": "pedido_invalido"}));
                    };
                    e.gravacoes += 1;
                    let entrada = e.servidores.entry(id).or_insert(NaContaDeMentira {
                        gravacao: Value::Null,
                        bancado: true,
                        sem_bancar_desde: None,
                        aparencia_pendente: None,
                        mods_pendente: None,
                        titular_beta: false,
                    });
                    entrada.gravacao = gravacao;
                    (204, Value::Null)
                }
                _ => (404, json!({"erro": "rota"})),
            }
        })
        .await;
        Self { url, estado }
    }

    /// A raiz.
    pub fn url(&self) -> Url {
        Url::parse(&self.url).unwrap()
    }

    /// O que as contas sabem de um servidor.
    pub fn servidor(&self, id: &str) -> Option<NaContaDeMentira> {
        self.estado.lock().unwrap().servidores.get(id).cloned()
    }

    /// Ninguém mais banca este servidor, desde `desde`.
    pub fn deixar_de_bancar(&self, id: &str, desde: u64) {
        let mut e = self.estado.lock().unwrap();
        let s = e.servidores.get_mut(id).unwrap();
        s.bancado = false;
        s.sem_bancar_desde = Some(desde);
    }

    /// Volta a bancar.
    pub fn voltar_a_bancar(&self, id: &str) {
        let mut e = self.estado.lock().unwrap();
        let s = e.servidores.get_mut(id).unwrap();
        s.bancado = true;
        s.sem_bancar_desde = None;
    }

    /// O dono assinou uma aparência no painel.
    pub fn pendurar_aparencia(&self, id: &str, aparencia: Value) {
        self.estado
            .lock()
            .unwrap()
            .servidores
            .get_mut(id)
            .unwrap()
            .aparencia_pendente = Some(aparencia);
    }

    /// O dono assinou uma ordem de MODs no painel.
    pub fn pendurar_mods(&self, id: &str, ordem: Value) {
        self.estado
            .lock()
            .unwrap()
            .servidores
            .get_mut(id)
            .unwrap()
            .mods_pendente = Some(ordem);
    }

    /// O conjunto de MODs real que a frota gravou para `id`, e quantas
    /// gravações dos MODs houve ao todo.
    pub fn mods_atuais(&self, id: &str) -> (Option<Value>, u32) {
        let e = self.estado.lock().unwrap();
        (e.mods_atuais.get(id).cloned(), e.gravacoes_dos_mods)
    }

    /// As contas ficam sem a rota dos MODs (as de antes da 2.0.6), ou voltam.
    pub fn sem_a_rota_dos_mods(&self, sem: bool) {
        self.estado.lock().unwrap().sem_a_rota_dos_mods = sem;
    }

    /// O titular do servidor passa a ser (ou deixa de ser) beta tester.
    pub fn marcar_beta(&self, id: &str, beta: bool) {
        self.estado
            .lock()
            .unwrap()
            .servidores
            .get_mut(id)
            .unwrap()
            .titular_beta = beta;
    }

    /// A aparência real que a frota gravou para `id`.
    pub fn aparencia_atual(&self, id: &str) -> Option<Value> {
        self.estado
            .lock()
            .unwrap()
            .aparencias_atuais
            .get(id)
            .cloned()
    }

    /// Os bytes de uma imagem recebida.
    pub fn imagem(&self, sha256: &str) -> Option<Vec<u8>> {
        self.estado.lock().unwrap().imagens.get(sha256).cloned()
    }

    /// Quantas gravações da aparência real e quantos envios de imagem.
    pub fn contagem_da_aparencia(&self) -> (u32, u32) {
        let e = self.estado.lock().unwrap();
        (e.gravacoes_da_aparencia, e.envios_de_imagem)
    }

    /// As contas caem (503) ou voltam.
    pub fn fora_do_ar(&self, fora: bool) {
        self.estado.lock().unwrap().fora_do_ar = fora;
    }

    /// Quantas gravações aceitas, e quantos pedidos recusados pela assinatura.
    pub fn contagem(&self) -> (u32, u32) {
        let e = self.estado.lock().unwrap();
        (e.gravacoes, e.recusadas)
    }
}
