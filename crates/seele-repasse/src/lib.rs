//! O repasse: o servidor TURN mínimo que o app de um amigo embute para servir
//! de ponte (desenho `2026-12-01-alcance-relay-e-ponte-design.md`, §3; ADR
//! 0072).
//!
//! # O que ele é
//!
//! Um servidor TURN sobre UDP (RFC 8656), só o pedaço que uma ligação usa:
//! Allocate com credencial de longo prazo, Refresh, CreatePermission,
//! ChannelBind e ChannelData, e Send/Data indication. Quem embute sobe com
//! [`Repasse::subir`], emite uma credencial por ligação com [`Alca::emitir`] e
//! desce com [`Alca::encerrar`]. A conversa que passa por ele continua cifrada
//! de ponta a ponta (DTLS): o repasse só vê pacotes e os dois endereços.
//!
//! # O que ele nunca é: um relay aberto
//!
//! O desenho põe isto entre os anti-objetivos, porque o IP do amigo é que
//! apareceria numa denúncia de abuso. Então:
//!
//! - **Uma credencial vale para um par de endereços.** Só um dos dois aloca, e
//!   o único destino permitido é o outro. Uma permissão, um canal ou um Send
//!   para fora do par é recusado (403) ou descartado; dados que chegam ao
//!   endereço repassado de fora do par são descartados.
//! - **Uma alocação por credencial**, e um teto de alocações simultâneas.
//! - **Um para um:** cada datagrama que entra produz no máximo um que sai, com
//!   a mesma carga.
//! - **Sem amplificação para quem não se provou.** A quem não é lado de
//!   nenhuma credencial viva o repasse não responde nada (nem Binding: não é um
//!   servidor STUN aberto). O desafio 401/438, maior do que o pedido, vai só
//!   aos lados de um par, e racionado por IP.
//! - **Tetos de banda e do mês**, somando o que entra e o que sai no
//!   repasse. No modo de serviço ([`servico`]), também **um teto por conta**
//!   ([`Config::teto_por_conta`]): cada credencial emitida com
//!   [`Alca::emitir_para_conta`] conta os bytes da conta que a pediu. O contador do mês começa do que quem embute passou em
//!   [`Config::usado_no_mes`] e volta em [`Alca::uso`] e no [`Alca::encerrar`],
//!   para ser guardado; virar o mês é de quem embute.
//!
//! # Portas
//!
//! Cada alocação tem um endereço repassado próprio (RFC 8656). Atrás de um
//! roteador, quem embute abre a faixa de [`Config::portas`] com a mesma porta
//! de fora e de dentro (o endereço repassado anuncia a porta local); com a
//! escuta na porta zero, a porta de escuta sai da faixa também. Com IPv6
//! global ou IP público, não precisa de faixa.

use std::collections::HashMap;
use std::io;
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::ops::RangeInclusive;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

mod credencial;
#[cfg(feature = "servico")]
pub mod servico;
mod servidor;
mod stun;
mod teto;

pub use credencial::Conta;

use servidor::{Compartilhado, Limites};

/// Como o repasse sobe.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Config {
    /// Onde a porta de escuta do TURN sobe, por exemplo `0.0.0.0:3478`.
    pub escuta: SocketAddr,
    /// O IP que vai no XOR-RELAYED-ADDRESS, o que o outro lado alcança.
    /// Obrigatório quando `escuta` não diz um IP (`0.0.0.0`, `::`).
    pub ip_anunciado: Option<IpAddr>,
    /// As portas dos endereços repassados, para quem abre o roteador. `None`:
    /// o sistema escolhe. Com a `escuta` na porta zero, a porta de escuta
    /// também sai daqui (a primeira livre), e a faixa é tudo o que o roteador
    /// precisa abrir.
    pub portas: Option<RangeInclusive<u16>>,
    /// O REALM da credencial de longo prazo.
    pub realm: String,
    /// Quantas alocações ao mesmo tempo.
    pub teto_alocacoes: usize,
    /// Bytes por segundo, somando entrada e saída de todas as alocações; cabe
    /// um segundo de rajada.
    pub teto_banda: u64,
    /// Bytes no mês (entrada e saída); no teto, nada passa e nada aloca.
    pub teto_mes: u64,
    /// O que já passou neste mês, guardado por quem embute.
    pub usado_no_mes: u64,
    /// Bytes no mês por conta (entrada e saída), no modo de serviço; `None`
    /// sem teto por conta (a ponte de um amigo). Na conta que chega ao teto,
    /// nada passa e nada aloca.
    pub teto_por_conta: Option<u64>,
    /// O que cada conta já usou neste mês, guardado por quem embute.
    pub usado_por_conta: HashMap<Conta, u64>,
}

impl Config {
    /// Os padrões: 4 alocações, 2,5 MB/s (20 Mbit/s, entrada e saída somadas:
    /// folga para voz e tela de uma ligação) e 50 GB no mês. Quem embute põe o
    /// teto que a pessoa escolheu.
    pub fn nova(escuta: SocketAddr) -> Config {
        Config {
            escuta,
            ip_anunciado: None,
            portas: None,
            realm: "seele".into(),
            teto_alocacoes: 4,
            teto_banda: 2_500_000,
            teto_mes: 50_000_000_000,
            usado_no_mes: 0,
            teto_por_conta: None,
            usado_por_conta: HashMap::new(),
        }
    }
}

/// O uso do repasse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Uso {
    /// Bytes no mês, contando o que já vinha em [`Config::usado_no_mes`].
    pub usado_no_mes: u64,
    /// Alocações vivas agora.
    pub alocacoes: usize,
}

/// O repasse, antes de subir.
#[derive(Debug)]
pub struct Repasse;

impl Repasse {
    /// Sobe o repasse: abre a porta de escuta e começa a atender.
    ///
    /// # Errors
    ///
    /// A porta não abre, falta o IP a anunciar, ou o sistema não dá o segredo
    /// das credenciais.
    pub fn subir(config: Config) -> io::Result<Alca> {
        let ip_anunciado = match (config.ip_anunciado, config.escuta.ip()) {
            (Some(ip), _) => ip,
            (None, ip) if !ip.is_unspecified() => ip,
            (None, _) => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "o repasse escuta em todos os IPs e não sabe qual anunciar",
                ))
            }
        };
        let mut segredo = [0u8; 32];
        getrandom::fill(&mut segredo).map_err(io::Error::other)?;
        let escuta = abrir_escuta(config.escuta, config.portas.as_ref())?;
        escuta.set_read_timeout(Some(servidor::ACORDAR))?;
        let endereco = escuta.local_addr()?;
        let limites = Limites {
            ip_de_escuta: config.escuta.ip(),
            ip_anunciado,
            portas: config.portas,
            teto_alocacoes: config.teto_alocacoes,
            teto_mes: config.teto_mes,
            teto_por_conta: config.teto_por_conta,
        };
        let credenciais = credencial::Credenciais::novas(segredo, config.realm, Instant::now());
        let compartilhado = Arc::new(Compartilhado::novo(
            escuta,
            credenciais,
            limites,
            config.teto_banda,
            config.usado_no_mes,
            config.usado_por_conta,
        ));
        let linha = {
            let c = Arc::clone(&compartilhado);
            std::thread::Builder::new()
                .name("seele-repasse".into())
                .spawn(move || servidor::escutar(c))?
        };
        Ok(Alca {
            compartilhado,
            escuta: Some(linha),
            endereco,
            ip_anunciado,
        })
    }
}

/// Abre a porta de escuta. Com a porta zero e uma faixa, a primeira porta
/// livre da faixa: as outras ficam para os endereços repassados.
fn abrir_escuta(escuta: SocketAddr, portas: Option<&RangeInclusive<u16>>) -> io::Result<UdpSocket> {
    match portas {
        Some(faixa) if escuta.port() == 0 => faixa
            .clone()
            .find_map(|porta| UdpSocket::bind(SocketAddr::new(escuta.ip(), porta)).ok())
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::AddrInUse,
                    "nenhuma porta livre na faixa do repasse",
                )
            }),
        _ => UdpSocket::bind(escuta),
    }
}

/// O repasse no ar. Soltar a `Alca` encerra o repasse.
pub struct Alca {
    compartilhado: Arc<Compartilhado>,
    escuta: Option<JoinHandle<()>>,
    endereco: SocketAddr,
    ip_anunciado: IpAddr,
}

impl std::fmt::Debug for Alca {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Alca")
            .field("endereco", &self.endereco)
            .finish_non_exhaustive()
    }
}

impl Alca {
    /// Onde a porta de escuta subiu.
    pub fn endereco(&self) -> SocketAddr {
        self.endereco
    }

    /// O endereço que o cliente usa: o IP anunciado com a porta de escuta.
    pub fn endereco_anunciado(&self) -> SocketAddr {
        SocketAddr::new(self.ip_anunciado, self.endereco.port())
    }

    /// Emite uma credencial curta para **um par de endereços**: `(usuario,
    /// senha)`. Um dos dois aloca, e o repasse só repassa para o outro.
    ///
    /// Um endereço casa pelo IP e pela porta; **porta zero** quer dizer
    /// qualquer porta daquele IP (o lado atrás de NAT simétrico chega ao
    /// repasse por uma porta que ninguém sabe de antemão). A credencial vence
    /// em `validade`: depois disso não aloca nem renova, e a alocação morre no
    /// fim da vida dela.
    pub fn emitir(&self, par: [SocketAddr; 2], validade: Duration) -> (String, String) {
        self.compartilhado.estado().emitir(par, validade, None)
    }

    /// Como [`Alca::emitir`], e os bytes que passarem pela alocação desta
    /// credencial contam também para `conta` ([`Config::teto_por_conta`]).
    pub fn emitir_para_conta(
        &self,
        par: [SocketAddr; 2],
        validade: Duration,
        conta: Conta,
    ) -> (String, String) {
        self.compartilhado
            .estado()
            .emitir(par, validade, Some(conta))
    }

    /// Se `conta` já chegou ao teto dela neste mês.
    pub fn conta_no_teto(&self, conta: &Conta) -> bool {
        self.compartilhado.estado().conta_no_teto(conta)
    }

    /// O que cada conta usou neste mês, para quem embute guardar.
    pub fn uso_por_conta(&self) -> HashMap<Conta, u64> {
        self.compartilhado.estado().por_conta().clone()
    }

    /// Zera o uso das contas (a virada do mês, que é de quem embute).
    pub fn zerar_contas(&self) {
        self.compartilhado.estado().zerar_contas();
    }

    /// O uso agora.
    pub fn uso(&self) -> Uso {
        let e = self.compartilhado.estado();
        Uso {
            usado_no_mes: e.usado_no_mes(),
            alocacoes: e.alocacoes(),
        }
    }

    fn parar(&mut self) -> Uso {
        self.compartilhado.parar.store(true, Ordering::Relaxed);
        if let Some(l) = self.escuta.take() {
            let _ = l.join();
        }
        let linhas = self.compartilhado.estado().desmontar();
        for l in linhas {
            let _ = l.join();
        }
        self.uso()
    }

    /// Desce o repasse: para de atender, fecha todas as portas e devolve o uso
    /// final, para quem embute guardar o contador do mês.
    pub fn encerrar(mut self) -> Uso {
        let uso = self.parar();
        drop(self);
        uso
    }
}

impl Drop for Alca {
    fn drop(&mut self) {
        self.parar();
    }
}
