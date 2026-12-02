//! A consulta do aceite da ponte, no ponto (alcance, decisão 7): o `CONSULTA`
//! de quem liga vira um `CONSULTADO` à escuta da sala, e o `DECIDE` dela vira
//! o `DECIDIU` de quem liga ([`seele_proto::encontro::aceite`]).
//!
//! # O que o ponto vê
//!
//! Que alguém perguntou algo a uma sala, e que ela respondeu. O envelope e a
//! decisão vão selados, do mesmo tamanho sempre: o ponto não sabe o nome da
//! ponte, nem de quem liga, nem se a resposta foi sim. Ele **copia** o
//! envelope e a decisão de um datagrama para outro, que é a exceção à regra
//! «nunca copiar bytes de um pedido para uma resposta»: os bytes são
//! conferidos na forma (base64url canônica, do tamanho certo), e só vão a uma
//! escuta registrada ou a quem perguntou.
//!
//! # As defesas
//!
//! As do `CHAMA` (`enc3`): o `CONSULTA` gasta o balde de chamadas do prefixo,
//! só vale para uma sala viva no quarto assinado do ENC/3, e o `CONSULTADO`
//! sai com o tamanho do pedido, com um `id` de 128 bits que só a escuta
//! recebe. O `DECIDE` só vale com aquele `id` e do IP da escuta. E mais duas,
//! porque a consulta acende uma pergunta na tela de alguém:
//!
//! - **o prazo é de gente** ([`PRAZO_DA_CONSULTA`]), e não de máquina;
//! - **uma sala tem no máximo [`CONSULTAS_POR_SALA`] perguntas pendentes**: um
//!   prefixo dentro do limite não enche a tela de uma pessoa.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use seele_proto::encontro::aceite::{consultado, decidiu, Consulta, Consultado, Decide, Decidiu};
use seele_proto::encontro::{resposta3, Marca, Motivo, Resposta3, BYTES_DO_ID};

/// Quanto tempo o ponto espera o `DECIDE` de uma sala.
///
/// Uma pessoa lê a pergunta e clica. Vinte e cinco segundos ficam abaixo dos
/// 30 s em que os NAT mais apressados esquecem o caminho de volta de quem
/// liga, que não manda nada enquanto espera.
pub const PRAZO_DA_CONSULTA: Duration = Duration::from_secs(25);

/// Quantas consultas podem esperar `DECIDE` ao mesmo tempo, no ponto inteiro.
pub const CONSULTAS_PENDENTES: usize = 256;

/// Quantas consultas podem esperar ao mesmo tempo pela mesma sala.
pub const CONSULTAS_POR_SALA: usize = 4;

#[derive(Debug)]
struct Pendente {
    escuta: Marca,
    escuta_ip: IpAddr,
    desde: Instant,
    socket: Arc<UdpSocket>,
    para: SocketAddr,
}

/// As consultas que esperam `DECIDE`.
#[derive(Debug, Default)]
pub struct Consultas {
    pendentes: Mutex<HashMap<[u8; BYTES_DO_ID], Pendente>>,
}

impl Consultas {
    fn trancar(&self) -> MutexGuard<'_, HashMap<[u8; BYTES_DO_ID], Pendente>> {
        self.pendentes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Quantas esperam agora. Para o teste.
    #[must_use]
    pub fn quantas(&self) -> usize {
        self.trancar().len()
    }

    /// Diz `CALADO` a quem esperou mais que [`PRAZO_DA_CONSULTA`].
    pub fn varrer(&self, agora: Instant) {
        let vencidas: Vec<Pendente> = {
            let mut pendentes = self.trancar();
            let ids: Vec<_> = pendentes
                .iter()
                .filter(|(_, pendente)| {
                    agora.saturating_duration_since(pendente.desde) >= PRAZO_DA_CONSULTA
                })
                .map(|(id, _)| *id)
                .collect();
            ids.iter().filter_map(|id| pendentes.remove(id)).collect()
        };
        for pendente in vencidas {
            let calado = resposta3(&Resposta3::Calado {
                marca: pendente.escuta,
            });
            let _ = pendente.socket.send_to(&calado, pendente.para);
        }
    }

    /// Guarda uma consulta, ou devolve-a com o quarto no teto (o do ponto, ou
    /// o da sala).
    fn guardar(&self, id: [u8; BYTES_DO_ID], pendente: Pendente) -> Result<(), Box<Pendente>> {
        let mut pendentes = self.trancar();
        let da_sala = pendentes
            .values()
            .filter(|outra| outra.escuta == pendente.escuta)
            .count();
        if pendentes.len() >= CONSULTAS_PENDENTES || da_sala >= CONSULTAS_POR_SALA {
            return Err(Box::new(pendente));
        }
        pendentes.insert(id, pendente);
        Ok(())
    }

    /// O `DECIDE`: o `id` pendente, da mesma escuta, do IP dela. Devolve para
    /// onde mandar e o `DECIDIU`; `None` cala (um `id` que não existe, de
    /// outra escuta, ou de outro IP: um terceiro tentando forjar).
    #[must_use]
    pub fn decidida(
        &self,
        decide: &Decide,
        de: SocketAddr,
    ) -> Option<(Arc<UdpSocket>, SocketAddr, Vec<u8>)> {
        let mut pendentes = self.trancar();
        let pendente = pendentes.get(&decide.id)?;
        if pendente.escuta_ip.to_canonical() != de.ip().to_canonical()
            || pendente.escuta != decide.escuta
        {
            return None;
        }
        let pendente = pendentes.remove(&decide.id)?;
        drop(pendentes);
        let datagrama = decidiu(&Decidiu {
            escuta: pendente.escuta,
            decisao: decide.decisao,
        });
        Some((pendente.socket, pendente.para, datagrama))
    }
}

/// O que fazer com um `CONSULTA` já contado na taxa: achar a sala, guardar a
/// consulta e mandar o `CONSULTADO` à escuta.
///
/// # Errors
///
/// A resposta que sai na hora a quem liga: `NINGUEM` (a sala não está no
/// quarto), ou `RECUSA cheio` (o teto, ou sem sorteio para o `id`).
pub fn consultar(
    quarto: &crate::Quarto,
    consulta: &Consulta,
    socket: Arc<UdpSocket>,
    para: SocketAddr,
    agora_unix: u64,
) -> Result<(), Resposta3> {
    let agora = Instant::now();
    let escuta = consulta.escuta.clone();
    let Some((onde, _)) = quarto.assinados3.onde_mora(&escuta, agora) else {
        return Err(Resposta3::Ninguem { marca: escuta });
    };
    let cheio = || Resposta3::Recusa {
        marca: consulta.escuta.clone(),
        motivo: Motivo::Cheio,
        agora: agora_unix,
    };
    let mut id = [0_u8; BYTES_DO_ID];
    if getrandom::fill(&mut id).is_err() {
        return Err(cheio());
    }
    let pendente = Pendente {
        escuta: escuta.clone(),
        escuta_ip: onde.ip(),
        desde: agora,
        socket,
        para,
    };
    if quarto.consultas.guardar(id, pendente).is_err() {
        return Err(cheio());
    }
    quarto.enviar(
        onde,
        &consultado(&Consultado {
            escuta,
            id,
            envelope: consulta.envelope,
        }),
    );
    Ok(())
}

#[cfg(test)]
mod testes {
    #![allow(
        clippy::expect_used,
        clippy::unwrap_used,
        reason = "num teste, o pânico é o relatório"
    )]

    use super::*;
    use seele_proto::encontro::aceite::{ler_decidiu, BYTES_DA_DECISAO};
    use seele_proto::encontro::{ler_resposta3, TAMANHO3};

    fn socket() -> Arc<UdpSocket> {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        Arc::new(socket)
    }

    fn escuta(n: u8) -> Marca {
        Marca::nova(&format!("pCSM7NBFRCAYQEV{n}e")).unwrap()
    }

    fn pendente(escuta: Marca, ip: &str, desde: Instant, quem: &UdpSocket) -> Pendente {
        Pendente {
            escuta,
            escuta_ip: ip.parse().unwrap(),
            desde,
            socket: socket(),
            para: quem.local_addr().unwrap(),
        }
    }

    fn ouvir(socket: &UdpSocket) -> Vec<u8> {
        let mut balde = [0_u8; TAMANHO3 + 1];
        let (n, _) = socket.recv_from(&mut balde).unwrap();
        balde.get(..n).unwrap().to_vec()
    }

    #[test]
    fn o_decide_so_vale_do_ip_da_escuta_e_com_a_marca_dela() {
        let consultas = Consultas::default();
        let quem_liga = socket();
        consultas
            .guardar(
                [1; BYTES_DO_ID],
                pendente(escuta(4), "203.0.113.7", Instant::now(), &quem_liga),
            )
            .unwrap();
        let decide = |escuta: Marca, id| Decide {
            escuta,
            id,
            decisao: [9; BYTES_DA_DECISAO],
        };
        let de_fora: SocketAddr = "198.51.100.1:5000".parse().unwrap();
        let da_escuta: SocketAddr = "203.0.113.7:6000".parse().unwrap();
        assert!(consultas
            .decidida(&decide(escuta(4), [1; BYTES_DO_ID]), de_fora)
            .is_none());
        assert!(consultas
            .decidida(&decide(escuta(5), [1; BYTES_DO_ID]), da_escuta)
            .is_none());
        assert!(consultas
            .decidida(&decide(escuta(4), [2; BYTES_DO_ID]), da_escuta)
            .is_none());
        assert_eq!(consultas.quantas(), 1, "nada disso gasta a consulta");
        let (_, para, datagrama) = consultas
            .decidida(&decide(escuta(4), [1; BYTES_DO_ID]), da_escuta)
            .unwrap();
        assert_eq!(para, quem_liga.local_addr().unwrap());
        assert_eq!(
            ler_decidiu(&datagrama).map(|d| d.decisao),
            Some([9; BYTES_DA_DECISAO])
        );
        assert_eq!(consultas.quantas(), 0, "e só se decide uma vez");
    }

    #[test]
    fn a_consulta_vencida_ouve_calado() {
        let consultas = Consultas::default();
        let quem_liga = socket();
        let agora = Instant::now();
        consultas
            .guardar(
                [1; BYTES_DO_ID],
                pendente(escuta(4), "203.0.113.7", agora, &quem_liga),
            )
            .unwrap();
        consultas.varrer(agora + PRAZO_DA_CONSULTA - Duration::from_secs(1));
        assert_eq!(consultas.quantas(), 1, "dentro do prazo, espera");
        consultas.varrer(agora + PRAZO_DA_CONSULTA);
        assert_eq!(consultas.quantas(), 0);
        assert_eq!(
            ler_resposta3(&ouvir(&quem_liga)),
            Some(Resposta3::Calado { marca: escuta(4) })
        );
    }

    #[test]
    fn uma_sala_nao_acumula_mais_perguntas_que_o_teto_dela() {
        let consultas = Consultas::default();
        let quem_liga = socket();
        let agora = Instant::now();
        for n in 0..CONSULTAS_POR_SALA {
            let id = [u8::try_from(n).unwrap(); BYTES_DO_ID];
            consultas
                .guardar(id, pendente(escuta(4), "203.0.113.7", agora, &quem_liga))
                .unwrap();
        }
        assert!(consultas
            .guardar(
                [0xFF; BYTES_DO_ID],
                pendente(escuta(4), "203.0.113.7", agora, &quem_liga)
            )
            .is_err());
        // Outra sala continua podendo ser perguntada.
        assert!(consultas
            .guardar(
                [0xFE; BYTES_DO_ID],
                pendente(escuta(5), "203.0.113.8", agora, &quem_liga)
            )
            .is_ok());
    }

    #[test]
    fn os_numeros() {
        assert_eq!(PRAZO_DA_CONSULTA, Duration::from_secs(25));
        assert_eq!(CONSULTAS_POR_SALA, 4);
        assert_eq!(CONSULTAS_PENDENTES, 256);
    }
}
