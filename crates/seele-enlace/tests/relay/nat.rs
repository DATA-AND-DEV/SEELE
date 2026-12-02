//! Um NAT de mentira na frente do anfitrião, que só deixa entrar quem está na
//! lista: uma porta de fora só (`fora`) e, para cada destino de fora, a face de
//! dentro por onde o anfitrião fala com ele (`dentro`). O que chega à porta de
//! fora de um endereço fora da lista é largado: é o «caminho direto
//! bloqueado» dos testes do relay.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;

use tokio::net::UdpSocket;
use tokio::task::JoinHandle;

pub struct Nat {
    pub fora: SocketAddr,
    pub dentro: HashMap<SocketAddr, SocketAddr>,
    /// Datagramas largados na porta de fora (de quem não está na lista).
    pub largados: Arc<std::sync::atomic::AtomicUsize>,
    tarefas: Vec<JoinHandle<()>>,
}

impl Drop for Nat {
    fn drop(&mut self) {
        for tarefa in &self.tarefas {
            tarefa.abort();
        }
    }
}

impl Nat {
    pub async fn montar(anfitriao: SocketAddr, destinos: &[SocketAddr]) -> Self {
        let externa = Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap());
        let fora = externa.local_addr().unwrap();
        let largados = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut dentro = HashMap::new();
        let mut faces = HashMap::new();
        let mut tarefas = Vec::new();
        for destino in destinos {
            let face = Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap());
            dentro.insert(*destino, face.local_addr().unwrap());
            faces.insert(*destino, Arc::clone(&face));
            let externa = Arc::clone(&externa);
            let destino = *destino;
            tarefas.push(tokio::spawn(async move {
                let mut buf = vec![0_u8; 4096];
                while let Ok((n, de)) = face.recv_from(&mut buf).await {
                    if de == anfitriao {
                        let _ = externa.send_to(&buf[..n], destino).await;
                    }
                }
            }));
        }
        {
            let largados = Arc::clone(&largados);
            tarefas.push(tokio::spawn(async move {
                let mut buf = vec![0_u8; 4096];
                while let Ok((n, de)) = externa.recv_from(&mut buf).await {
                    match faces.get(&de) {
                        Some(face) => {
                            let _ = face.send_to(&buf[..n], anfitriao).await;
                        }
                        None => {
                            largados.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        }
                    }
                }
            }));
        }
        Self {
            fora,
            dentro,
            largados,
            tarefas,
        }
    }
}
