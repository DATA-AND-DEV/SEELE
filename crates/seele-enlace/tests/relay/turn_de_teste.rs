//! Um servidor TURN de teste, mínimo e em loopback: Allocate com a credencial
//! de longo prazo (401 com REALM e NONCE, e depois o MESSAGE-INTEGRITY),
//! Refresh, CreatePermission, ChannelBind, Send/Data e ChannelData. Uma
//! alocação por 5-tupla de cliente, cada uma com o socket de relay dela.
//!
//! Fala pelo mesmo codec do cliente (`seele_enlace::relay::stun`), que os
//! vetores do RFC 5769 conferem por fora.

use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use seele_enlace::relay::stun::{self, atributo, metodo, Classe, Escrita, Mensagem};
use tokio::net::UdpSocket;
use tokio::task::JoinHandle;

pub const REALM: &str = "seele.test";
pub const NONCE: &str = "nonce-de-teste";

/// O que o servidor viu, para o teste conferir.
#[derive(Default)]
pub struct Contas {
    /// Allocate que chegaram (autenticados ou não).
    pub allocates: AtomicUsize,
    /// Alocações vivas.
    pub vivas: AtomicUsize,
    /// Refresh com vida zero.
    pub liberacoes: AtomicUsize,
    /// Bytes de dados repassados, nos dois sentidos.
    pub repassados: AtomicU64,
    /// ChannelData que o cliente mandou.
    pub channel_data_do_cliente: AtomicUsize,
    /// Send indications que o cliente mandou.
    pub sends_do_cliente: AtomicUsize,
}

struct Alocacao {
    relay: Arc<UdpSocket>,
    permissoes: HashSet<IpAddr>,
    canais: HashMap<u16, SocketAddr>,
    tarefa: JoinHandle<()>,
}

type Alocacoes = Arc<Mutex<HashMap<SocketAddr, Alocacao>>>;

pub struct TurnDeTeste {
    pub endereco: SocketAddr,
    pub contas: Arc<Contas>,
    usuario: String,
    senha: String,
    alocacoes: Alocacoes,
    tarefa: JoinHandle<()>,
}

impl Drop for TurnDeTeste {
    fn drop(&mut self) {
        self.tarefa.abort();
        if let Ok(alocacoes) = self.alocacoes.lock() {
            for a in alocacoes.values() {
                a.tarefa.abort();
            }
        }
    }
}

impl TurnDeTeste {
    pub async fn subir(usuario: &str, senha: &str) -> Self {
        let socket = Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap());
        let endereco = socket.local_addr().unwrap();
        let contas = Arc::new(Contas::default());
        let alocacoes: Alocacoes = Arc::default();
        let chave = stun::chave_longa(usuario, REALM, senha);
        let tarefa = tokio::spawn(servir(
            socket,
            usuario.to_owned(),
            chave,
            Arc::clone(&contas),
            Arc::clone(&alocacoes),
        ));
        Self {
            endereco,
            contas,
            usuario: usuario.to_owned(),
            senha: senha.to_owned(),
            alocacoes,
            tarefa,
        }
    }

    /// Um `Relay` para este servidor, com a credencial certa.
    pub fn relay(&self, origem: seele_enlace::OrigemDoRelay) -> seele_enlace::Relay {
        seele_enlace::Relay {
            endereco: self.endereco,
            usuario: self.usuario.clone(),
            senha: self.senha.clone(),
            origem,
        }
    }
}

fn responder(socket: &UdpSocket, para: SocketAddr, bytes: &[u8]) {
    let _ = socket.try_send_to(bytes, para);
}

async fn servir(
    socket: Arc<UdpSocket>,
    usuario: String,
    chave: [u8; 16],
    contas: Arc<Contas>,
    alocacoes: Alocacoes,
) {
    let mut buf = vec![0_u8; 4096];
    loop {
        let Ok((n, de)) = socket.recv_from(&mut buf).await else {
            return;
        };
        let bytes = &buf[..n];
        if bytes.first().copied().is_some_and(stun::e_channel_data) {
            let Some((numero, dados)) = stun::ler_channel_data(bytes) else {
                continue;
            };
            contas
                .channel_data_do_cliente
                .fetch_add(1, Ordering::Relaxed);
            let alvo = {
                let alocacoes = alocacoes.lock().unwrap();
                alocacoes.get(&de).and_then(|a| {
                    let par = a.canais.get(&numero)?;
                    a.permissoes
                        .contains(&par.ip())
                        .then(|| (Arc::clone(&a.relay), *par))
                })
            };
            if let Some((relay, par)) = alvo {
                contas
                    .repassados
                    .fetch_add(dados.len() as u64, Ordering::Relaxed);
                let _ = relay.try_send_to(dados, par);
            }
            continue;
        }
        let Some(m) = Mensagem::ler(bytes) else {
            continue;
        };
        if m.classe == Classe::Indicacao && m.metodo == metodo::SEND {
            contas.sends_do_cliente.fetch_add(1, Ordering::Relaxed);
            let (Some(par), Some(dados)) = (
                m.endereco_xor(atributo::XOR_PEER_ADDRESS),
                m.atributo(atributo::DATA),
            ) else {
                continue;
            };
            let relay = {
                let alocacoes = alocacoes.lock().unwrap();
                alocacoes
                    .get(&de)
                    .filter(|a| a.permissoes.contains(&par.ip()))
                    .map(|a| Arc::clone(&a.relay))
            };
            if let Some(relay) = relay {
                contas
                    .repassados
                    .fetch_add(dados.len() as u64, Ordering::Relaxed);
                let _ = relay.try_send_to(dados, par);
            }
            continue;
        }
        if m.classe != Classe::Pedido {
            continue;
        }
        if m.metodo == metodo::ALLOCATE {
            contas.allocates.fetch_add(1, Ordering::Relaxed);
        }
        let autentico = m.texto(atributo::USERNAME) == Some(usuario.as_str())
            && m.texto(atributo::REALM) == Some(REALM)
            && m.texto(atributo::NONCE) == Some(NONCE)
            && m.confere(&chave);
        if !autentico {
            let r = Escrita::nova(m.metodo, Classe::Erro, m.transacao)
                .erro(401, "Unauthorized")
                .atributo(atributo::REALM, REALM.as_bytes())
                .atributo(atributo::NONCE, NONCE.as_bytes())
                .bytes();
            responder(&socket, de, &r);
            continue;
        }
        let sucesso = Escrita::nova(m.metodo, Classe::Sucesso, m.transacao);
        let resposta = match m.metodo {
            metodo::ALLOCATE => {
                let relayed = {
                    let existente = alocacoes
                        .lock()
                        .unwrap()
                        .get(&de)
                        .map(|a| a.relay.local_addr().unwrap());
                    match existente {
                        Some(relayed) => relayed,
                        None => {
                            let relay = Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap());
                            let relayed = relay.local_addr().unwrap();
                            let tarefa = tokio::spawn(repassar_do_relay(
                                Arc::clone(&relay),
                                Arc::clone(&socket),
                                de,
                                Arc::clone(&contas),
                                Arc::clone(&alocacoes),
                            ));
                            alocacoes.lock().unwrap().insert(
                                de,
                                Alocacao {
                                    relay,
                                    permissoes: HashSet::new(),
                                    canais: HashMap::new(),
                                    tarefa,
                                },
                            );
                            contas.vivas.fetch_add(1, Ordering::Relaxed);
                            relayed
                        }
                    }
                };
                sucesso
                    .endereco_xor(atributo::XOR_RELAYED_ADDRESS, relayed)
                    .endereco_xor(atributo::XOR_MAPPED_ADDRESS, de)
                    .u32(atributo::LIFETIME, 600)
            }
            metodo::REFRESH => {
                let vida = m.u32(atributo::LIFETIME).unwrap_or(600);
                if vida == 0 {
                    if let Some(a) = alocacoes.lock().unwrap().remove(&de) {
                        a.tarefa.abort();
                        contas.vivas.fetch_sub(1, Ordering::Relaxed);
                    }
                    contas.liberacoes.fetch_add(1, Ordering::Relaxed);
                }
                sucesso.u32(atributo::LIFETIME, vida)
            }
            metodo::CREATE_PERMISSION => {
                let ips: Vec<IpAddr> = m
                    .enderecos_xor(atributo::XOR_PEER_ADDRESS)
                    .map(|a| a.ip())
                    .collect();
                if let Some(a) = alocacoes.lock().unwrap().get_mut(&de) {
                    a.permissoes.extend(ips);
                }
                sucesso
            }
            metodo::CHANNEL_BIND => {
                let numero = m
                    .atributo(atributo::CHANNEL_NUMBER)
                    .map(|v| u16::from_be_bytes([v[0], v[1]]));
                let par = m.endereco_xor(atributo::XOR_PEER_ADDRESS);
                if let (Some(numero), Some(par), Some(a)) =
                    (numero, par, alocacoes.lock().unwrap().get_mut(&de))
                {
                    a.canais.insert(numero, par);
                    a.permissoes.insert(par.ip());
                }
                sucesso
            }
            _ => continue,
        };
        responder(&socket, de, &resposta.integridade(&chave).bytes());
    }
}

/// O que chega ao socket de relay de uma alocação volta ao cliente: por
/// ChannelData se o par tem canal, senão numa Data indication. Só de IP com
/// permissão.
async fn repassar_do_relay(
    relay: Arc<UdpSocket>,
    controle: Arc<UdpSocket>,
    cliente: SocketAddr,
    contas: Arc<Contas>,
    alocacoes: Alocacoes,
) {
    let mut buf = vec![0_u8; 4096];
    loop {
        let Ok((n, par)) = relay.recv_from(&mut buf).await else {
            return;
        };
        let dados = &buf[..n];
        let canal = {
            let alocacoes = alocacoes.lock().unwrap();
            let Some(a) = alocacoes.get(&cliente) else {
                return;
            };
            if !a.permissoes.contains(&par.ip()) {
                continue;
            }
            a.canais
                .iter()
                .find(|(_, p)| **p == par)
                .map(|(numero, _)| *numero)
        };
        contas.repassados.fetch_add(n as u64, Ordering::Relaxed);
        let embrulhado = match canal {
            Some(numero) => stun::channel_data(numero, dados),
            None => Escrita::nova(metodo::DATA, Classe::Indicacao, rand_transacao())
                .endereco_xor(atributo::XOR_PEER_ADDRESS, par)
                .atributo(atributo::DATA, dados)
                .bytes(),
        };
        let _ = controle.try_send_to(&embrulhado, cliente);
    }
}

fn rand_transacao() -> [u8; 12] {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut t = [0_u8; 12];
    t.copy_from_slice(&nanos.to_be_bytes()[4..]);
    t
}
