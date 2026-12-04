//! **O cliente TURN do enlace** (desenho de alcance, §1): uma ligação que não
//! abriu direto passa por um relay com credencial — o da Cloudflare na conta de
//! quem liga, ou o repasse embutido no app de um amigo. Para o resto do código
//! os dois são o mesmo: um [`Relay`].
//!
//! # Como entra numa ligação
//!
//! 1. Quem liga aloca: [`crate::Ponta::alocar`], **do socket da ponta da
//!    sessão** (o candidato `relay` precisa sair da mesma porta que disca), com
//!    a permissão já pedida para os IPs do outro lado que se conhecem.
//! 2. Diz o endereço no relay ([`Alocacao::relayed`]) num `CHAMA` (o
//!    `LIMITE_DE_CANDIDATOS` do ENC/3 já reserva o lugar dele), e o anfitrião o
//!    checa como checa qualquer candidato.
//! 3. Disca com a alocação ([`crate::Ponta::discar_com_relays`]): o endereço no relay
//!    entra no `str0m` como candidato local `relay`, e o ICE escolhe. O que o
//!    `str0m` manda por ele sai embrulhado para o servidor (ChannelData, ou
//!    Send indication enquanto o canal não está vinculado), e o que volta do
//!    servidor entra desembrulhado, **pelos mesmos portões** de qualquer
//!    datagrama.
//!
//! A conversa continua cifrada de ponta a ponta (DTLS com a impressão fixada):
//! o relay vê os IPs, o horário e o volume, e nada do conteúdo.
//!
//! # O que este módulo não decide
//!
//! **Quando** usar o relay é de quem liga (o `seele-core`: só depois de o
//! direto não abrir), e **de onde** vem a credencial também (a Cloudflare de
//! cada um, o repasse de um amigo). Aqui só se aloca, se repassa e se conta.

use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc;

use crate::conexao::Comando;

pub(crate) mod cliente;
#[doc(hidden)]
pub mod stun;

/// Quanto se espera uma alocação (o Allocate, o desafio da credencial e a
/// primeira permissão) antes de desistir dela.
pub const PRAZO_DA_ALOCACAO: Duration = Duration::from_secs(5);

/// De onde veio um relay: é o que o registro de chamada e a tela dizem.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum OrigemDoRelay {
    /// O relay TURN da Cloudflare, na conta de quem liga.
    SuaCloudflare,
    /// O repasse (o servidor TURN embutido) do app de um amigo.
    Repasse {
        /// O nome do amigo, como quem liga o conhece.
        nome: String,
    },
    /// **O retransmissor do SEELE** (Premium, desenho de 03/12/2026, pedaço
    /// D): o `seele-repasse` em modo serviço, na frota do SEELE, com a
    /// credencial do par emitida a quem apresentou a credencial Premium.
    DoSeele,
}

/// Um relay TURN com credencial, pronto para alocar.
#[derive(Clone, PartialEq, Eq)]
pub struct Relay {
    /// O endereço do servidor TURN (UDP).
    pub endereco: SocketAddr,
    /// O usuário da credencial (curta, emitida para esta ligação).
    pub usuario: String,
    /// A senha da credencial.
    pub senha: String,
    /// De onde ele veio.
    pub origem: OrigemDoRelay,
}

impl std::fmt::Debug for Relay {
    /// Sem a credencial: ela não vai ao log.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Relay")
            .field("endereco", &self.endereco)
            .field("origem", &self.origem)
            .finish_non_exhaustive()
    }
}

/// Por que uma alocação não deu.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FalhaDoRelay {
    /// O servidor não respondeu no prazo.
    #[error("o relay não respondeu")]
    SemResposta,
    /// O servidor recusou a credencial.
    #[error("o relay recusou a credencial")]
    CredencialRecusada,
    /// O servidor recusou o pedido com este código.
    #[error("o relay recusou o pedido ({codigo} {motivo})")]
    Recusado {
        /// O código do ERROR-CODE.
        codigo: u16,
        /// O texto que veio com ele.
        motivo: String,
    },
    /// O servidor falou algo que este cliente não entende.
    #[error("o relay respondeu fora do protocolo: {0}")]
    Protocolo(String),
    /// O servidor é de uma família de endereço que esta ponta não fala.
    #[error("o relay é de uma família de endereço que esta ponta não fala")]
    FamiliaDiferente,
    /// A ponta foi fechada.
    #[error("a ponta foi fechada")]
    PontaFechada,
}

/// O que a alocação divide entre a tarefa da ponta e quem a segura.
#[derive(Debug)]
pub(crate) struct EstadoDaAlocacao {
    pub(crate) id: u64,
    pub(crate) servidor: SocketAddr,
    pub(crate) relayed: SocketAddr,
    pub(crate) mapeado: Option<SocketAddr>,
    pub(crate) origem: OrigemDoRelay,
    /// Bytes mandados ao servidor por esta alocação (embrulho incluído).
    pub(crate) enviados: AtomicU64,
    /// Bytes recebidos do servidor por esta alocação (embrulho incluído).
    pub(crate) recebidos: AtomicU64,
    /// Vira `false` quando a alocação cai (Refresh recusado, ponta fechada).
    pub(crate) viva: std::sync::atomic::AtomicBool,
}

pub(crate) struct Alca {
    estado: Arc<EstadoDaAlocacao>,
    cmd: mpsc::UnboundedSender<Comando>,
}

impl Drop for Alca {
    fn drop(&mut self) {
        let _ = self.cmd.send(Comando::Desalocar(self.estado.id));
    }
}

/// **Uma alocação viva num relay**, nesta ponta. Clonável; quando a última
/// cópia cai (a de quem alocou e as das conexões que a usam), a ponta a libera
/// no servidor.
#[derive(Clone)]
pub struct Alocacao {
    alca: Arc<Alca>,
}

impl std::fmt::Debug for Alocacao {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Alocacao")
            .field("relayed", &self.alca.estado.relayed)
            .field("origem", &self.alca.estado.origem)
            .finish_non_exhaustive()
    }
}

/// Duas cópias da mesma alocação são iguais.
impl PartialEq for Alocacao {
    fn eq(&self, outra: &Self) -> bool {
        self.id() == outra.id()
    }
}

impl Eq for Alocacao {}

impl Alocacao {
    pub(crate) fn nova(estado: Arc<EstadoDaAlocacao>, cmd: mpsc::UnboundedSender<Comando>) -> Self {
        Self {
            alca: Arc::new(Alca { estado, cmd }),
        }
    }

    pub(crate) fn id(&self) -> u64 {
        self.alca.estado.id
    }

    /// Uma referência que não segura a alocação viva: a ponta guarda esta, e
    /// devolve uma cópia a quem pedir de novo o mesmo servidor
    /// ([`crate::Ponta::alocar`]).
    pub(crate) fn fraca(&self) -> std::sync::Weak<Alca> {
        Arc::downgrade(&self.alca)
    }

    /// A alocação de uma referência fraca, se alguém ainda a segura.
    pub(crate) fn da_fraca(fraca: &std::sync::Weak<Alca>) -> Option<Self> {
        fraca.upgrade().map(|alca| Self { alca })
    }

    /// O endereço no relay: o candidato `relay` que vai no `CHAMA`.
    #[must_use]
    pub fn relayed(&self) -> SocketAddr {
        self.alca.estado.relayed
    }

    /// O endereço do servidor TURN.
    #[must_use]
    pub fn servidor(&self) -> SocketAddr {
        self.alca.estado.servidor
    }

    /// O endereço desta ponta como o servidor TURN o viu, se ele disse.
    #[must_use]
    pub fn mapeado(&self) -> Option<SocketAddr> {
        self.alca.estado.mapeado
    }

    /// De onde veio o relay.
    #[must_use]
    pub fn origem(&self) -> &OrigemDoRelay {
        &self.alca.estado.origem
    }

    /// Bytes mandados ao servidor por esta alocação, embrulho incluído: é o
    /// que conta no teto de quem paga o relay.
    #[must_use]
    pub fn bytes_enviados(&self) -> u64 {
        self.alca.estado.enviados.load(Ordering::Relaxed)
    }

    /// Bytes recebidos do servidor por esta alocação, embrulho incluído.
    #[must_use]
    pub fn bytes_recebidos(&self) -> u64 {
        self.alca.estado.recebidos.load(Ordering::Relaxed)
    }

    /// Se a alocação continua no servidor.
    #[must_use]
    pub fn viva(&self) -> bool {
        self.alca.estado.viva.load(Ordering::Relaxed)
    }

    /// Os contadores desta alocação, **sem segurá-la viva**: quem guarda o
    /// uso de uma ligação (para o teto) não impede a ponta de liberar o relay
    /// quando a ligação acaba.
    #[must_use]
    pub fn uso(&self) -> UsoDoRelay {
        UsoDoRelay {
            estado: Arc::clone(&self.alca.estado),
        }
    }
}

/// O uso de uma alocação: a origem e os bytes, lidos a qualquer hora, mesmo
/// depois de ela ser liberada. Ver [`Alocacao::uso`].
#[derive(Clone)]
pub struct UsoDoRelay {
    estado: Arc<EstadoDaAlocacao>,
}

impl std::fmt::Debug for UsoDoRelay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UsoDoRelay")
            .field("origem", &self.estado.origem)
            .field("enviados", &self.bytes_enviados())
            .field("recebidos", &self.bytes_recebidos())
            .finish()
    }
}

impl UsoDoRelay {
    /// De onde veio o relay.
    #[must_use]
    pub fn origem(&self) -> &OrigemDoRelay {
        &self.estado.origem
    }

    /// Bytes mandados ao servidor, embrulho incluído.
    #[must_use]
    pub fn bytes_enviados(&self) -> u64 {
        self.estado.enviados.load(Ordering::Relaxed)
    }

    /// Bytes recebidos do servidor, embrulho incluído.
    #[must_use]
    pub fn bytes_recebidos(&self) -> u64 {
        self.estado.recebidos.load(Ordering::Relaxed)
    }

    /// Os dois sentidos somados: o que conta no teto mensal.
    #[must_use]
    pub fn bytes_totais(&self) -> u64 {
        self.bytes_enviados().saturating_add(self.bytes_recebidos())
    }

    /// Se a alocação continua no servidor.
    #[must_use]
    pub fn viva(&self) -> bool {
        self.estado.viva.load(Ordering::Relaxed)
    }

    /// Se os dois são o uso da mesma alocação: quem soma o uso de várias
    /// ligações que dividem uma alocação (o relay de quem hospeda) soma uma
    /// vez só.
    #[must_use]
    pub fn mesma_alocacao(&self, outro: &Self) -> bool {
        Arc::ptr_eq(&self.estado, &outro.estado)
    }
}
