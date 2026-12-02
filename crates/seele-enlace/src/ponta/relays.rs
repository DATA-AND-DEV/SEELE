//! As alocações TURN da ponta: o [`ClienteTurn`] de cada uma, o que chega do
//! servidor e o que sai por ele. Ver [`crate::relay`].
//!
//! # A triagem
//!
//! Um datagrama **do endereço de um servidor TURN com alocação viva** vai ao
//! cliente dela, se for STUN (0 a 3) ou ChannelData (64 a 79), e nunca à fila
//! do ENC/3 nem a um `Rtc`. O que o cliente desembrulha entra em
//! [`Motor::chegou_em`] com a origem do par e o destino no relay, e daí segue
//! **os mesmos portões** de qualquer datagrama. De qualquer outro endereço, a
//! triagem é a de sempre: o ChannelData só existe vindo de um relay, e o
//! ENC/3, a mídia, o STUN e o DTLS não mudam.

use std::net::IpAddr;
use std::sync::atomic::AtomicU64;

use super::*;
use crate::relay::cliente::{Chegada, ClienteTurn, Estado};
use crate::relay::{stun, EstadoDaAlocacao};

static PROXIMO_RELAY: AtomicU64 = AtomicU64::new(1);

/// Quem espera uma alocação ficar pronta.
pub(super) struct Espera {
    resposta: oneshot::Sender<Result<crate::Alocacao, crate::FalhaDoRelay>>,
    prazo: Instant,
}

/// Uma alocação, como a tarefa da ponta a vê.
pub(super) struct AlocacaoNoMotor {
    cliente: ClienteTurn,
    /// O servidor, como o str0m o vê ([`do_socket`]).
    servidor: SocketAddr,
    origem: crate::OrigemDoRelay,
    /// O que é dividido com as cópias da [`crate::Alocacao`], depois de pronta.
    estado: Option<Arc<EstadoDaAlocacao>>,
    espera: Option<Espera>,
    /// Os bytes que passaram antes de a alocação ficar pronta (o Allocate e o
    /// desafio): contam também.
    enviados_antes: u64,
    recebidos_antes: u64,
    /// A alocação entregue a quem pediu, sem segurá-la: um pedido novo ao
    /// mesmo servidor recebe uma cópia dela ([`Motor::alocar`]).
    entregue: Option<std::sync::Weak<crate::relay::Alca>>,
    /// Quem pediu o mesmo servidor enquanto esta saía: recebe a mesma.
    tambem: Vec<oneshot::Sender<Result<crate::Alocacao, crate::FalhaDoRelay>>>,
}

impl AlocacaoNoMotor {
    fn contar_envio(&mut self, bytes: usize) {
        match &self.estado {
            Some(estado) => {
                estado.enviados.fetch_add(bytes as u64, Ordering::Relaxed);
            }
            None => self.enviados_antes += bytes as u64,
        }
    }

    fn contar_recepcao(&mut self, bytes: usize) {
        match &self.estado {
            Some(estado) => {
                estado.recebidos.fetch_add(bytes as u64, Ordering::Relaxed);
            }
            None => self.recebidos_antes += bytes as u64,
        }
    }

    /// O endereço no relay, se pronta.
    pub(super) fn relayed(&self) -> Option<SocketAddr> {
        self.cliente.relayed()
    }
}

impl Motor {
    pub(super) fn alocar(
        &mut self,
        agora: Instant,
        relay: crate::Relay,
        pares: Vec<IpAddr>,
        resposta: oneshot::Sender<Result<crate::Alocacao, crate::FalhaDoRelay>>,
    ) {
        let servidor = do_socket(relay.endereco);
        if servidor.is_ipv6() && !self.local.is_ipv6() {
            let _ = resposta.send(Err(crate::FalhaDoRelay::FamiliaDiferente));
            return;
        }
        // **Uma alocação por servidor**: o TURN dá uma alocação por 5-tupla
        // (RFC 8656 §5), e esta ponta é um socket só. Quem pede de novo o
        // mesmo servidor (o anfitrião que atende várias pessoas pelo relay
        // dele) recebe a que já está viva, com a permissão para os IPs novos.
        let pares: Vec<IpAddr> = pares.into_iter().map(|ip| ip.to_canonical()).collect();
        if let Some(id) = self.relay_do_servidor(servidor) {
            if let Some(alocacao) = self.relays.get_mut(&id) {
                let viva = alocacao
                    .entregue
                    .as_ref()
                    .and_then(crate::Alocacao::da_fraca)
                    .filter(crate::Alocacao::viva);
                if let Some(copia) = viva {
                    alocacao.cliente.permitir(&pares, agora);
                    self.esvaziar_relay(id);
                    tracing::debug!(
                        alocacao = id,
                        "a alocação viva neste servidor serve de novo"
                    );
                    let _ = resposta.send(Ok(copia));
                    return;
                }
                // Ainda saindo: quem pede espera a mesma.
                if alocacao.espera.is_some() {
                    alocacao.cliente.permitir(&pares, agora);
                    alocacao.tambem.push(resposta);
                    self.esvaziar_relay(id);
                    return;
                }
            }
        }
        let id = PROXIMO_RELAY.fetch_add(1, Ordering::Relaxed);
        let mut cliente = ClienteTurn::novo(relay.usuario, relay.senha, agora);
        // As permissões saem logo depois do Allocate dar certo: é o que deixa a
        // checagem do anfitrião entrar pelo relay assim que o `CHAMA` chegar.
        cliente.permitir(&pares, agora);
        self.relays.insert(
            id,
            AlocacaoNoMotor {
                cliente,
                servidor,
                origem: relay.origem,
                estado: None,
                espera: Some(Espera {
                    resposta,
                    prazo: agora + crate::relay::PRAZO_DA_ALOCACAO,
                }),
                enviados_antes: 0,
                recebidos_antes: 0,
                entregue: None,
                tambem: Vec::new(),
            },
        );
        self.esvaziar_relay(id);
    }

    /// A última cópia da alocação caiu: libera no servidor e esquece.
    pub(super) fn desalocar(&mut self, id: u64) {
        let Some(mut alocacao) = self.relays.remove(&id) else {
            return;
        };
        alocacao.cliente.liberar();
        if let Some(estado) = &alocacao.estado {
            estado.viva.store(false, Ordering::Relaxed);
        }
        while let Some(bytes) = alocacao.cliente.proxima_saida() {
            let _ = mandar(
                &self.socket,
                &bytes,
                para_o_socket(alocacao.servidor, self.local),
            );
        }
        tracing::debug!(alocacao = id, "alocação no relay liberada");
    }

    /// Libera todas (a ponta desligando).
    pub(super) fn liberar_relays(&mut self) {
        let ids: Vec<u64> = self.relays.keys().copied().collect();
        for id in ids {
            self.desalocar(id);
        }
    }

    /// A alocação cujo servidor é esta origem.
    pub(super) fn relay_do_servidor(&self, origem: SocketAddr) -> Option<u64> {
        self.relays
            .iter()
            .find(|(_, a)| a.servidor == origem)
            .map(|(id, _)| *id)
    }

    /// A alocação cujo endereço no relay é este (a origem de um `Transmit`).
    pub(super) fn relay_do_endereco(&self, relayed: SocketAddr) -> Option<u64> {
        self.relays
            .iter()
            .find(|(_, a)| a.relayed() == Some(relayed))
            .map(|(id, _)| *id)
    }

    /// A origem do relay desta alocação, para a conexão que anda por ela.
    pub(super) fn origem_do_relay(&self, id: u64) -> Option<crate::OrigemDoRelay> {
        self.relays.get(&id).map(|a| a.origem.clone())
    }

    /// Se este datagrama do servidor de uma alocação é dela (STUN ou
    /// ChannelData).
    pub(super) fn e_do_relay(bytes: &[u8]) -> bool {
        bytes
            .first()
            .is_some_and(|&primeiro| primeiro <= 3 || stun::e_channel_data(primeiro))
    }

    pub(super) fn chegou_do_relay(&mut self, agora: Instant, id: u64, bytes: &[u8]) {
        let Some(alocacao) = self.relays.get_mut(&id) else {
            return;
        };
        alocacao.contar_recepcao(bytes.len());
        let chegada = alocacao.cliente.chegou(agora, bytes);
        let relayed = alocacao.relayed();
        self.esvaziar_relay(id);
        self.rever_relay(agora, id);
        if let (Chegada::Dados { de, dados }, Some(relayed)) = (chegada, relayed) {
            self.chegou_em(agora, do_socket(de), relayed, &dados, true);
        }
    }

    /// Manda `bytes` a `destino` pela alocação `id`.
    pub(super) fn mandar_pelo_relay(
        &mut self,
        agora: Instant,
        id: u64,
        destino: SocketAddr,
        bytes: &[u8],
    ) -> io::Result<()> {
        let Some(alocacao) = self.relays.get_mut(&id) else {
            return Err(io::Error::new(
                io::ErrorKind::NotConnected,
                "a alocação no relay acabou",
            ));
        };
        let Some(embrulhado) = alocacao.cliente.embrulhar(agora, destino, bytes) else {
            return Err(io::Error::new(
                io::ErrorKind::NotConnected,
                "a alocação no relay não está pronta",
            ));
        };
        alocacao.contar_envio(embrulhado.len());
        let servidor = para_o_socket(alocacao.servidor, self.local);
        let resultado = mandar(&self.socket, &embrulhado, servidor).map(|_| ());
        // O embrulho pode ter pedido uma permissão ou um canal.
        self.esvaziar_relay(id);
        resultado
    }

    /// Manda ao servidor o que o cliente da alocação tem na saída.
    fn esvaziar_relay(&mut self, id: u64) {
        let Some(alocacao) = self.relays.get_mut(&id) else {
            return;
        };
        let servidor = para_o_socket(alocacao.servidor, self.local);
        while let Some(bytes) = alocacao.cliente.proxima_saida() {
            alocacao.contar_envio(bytes.len());
            if mandar(&self.socket, &bytes, servidor).is_err() {
                self.contadores
                    .datagramas_perdidos_na_saida
                    .fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    /// Responde a quem espera a alocação, se já dá, e marca a que caiu.
    fn rever_relay(&mut self, agora: Instant, id: u64) {
        let cmd = self.cmd.upgrade();
        let Some(alocacao) = self.relays.get_mut(&id) else {
            return;
        };
        match alocacao.cliente.estado().clone() {
            Estado::Pronto { relayed, mapeado } => {
                if alocacao.estado.is_none() {
                    alocacao.estado = Some(Arc::new(EstadoDaAlocacao {
                        id,
                        servidor: alocacao.servidor,
                        relayed,
                        mapeado,
                        origem: alocacao.origem.clone(),
                        enviados: AtomicU64::new(alocacao.enviados_antes),
                        recebidos: AtomicU64::new(alocacao.recebidos_antes),
                        viva: std::sync::atomic::AtomicBool::new(true),
                    }));
                }
                let pronta = !alocacao.cliente.esperando_permissao();
                let vencida = alocacao.espera.as_ref().is_some_and(|e| agora >= e.prazo);
                if pronta || vencida {
                    if let (Some(espera), Some(estado), Some(cmd)) =
                        (alocacao.espera.take(), alocacao.estado.clone(), cmd)
                    {
                        tracing::info!(
                            alocacao = id,
                            origem = ?alocacao.origem,
                            "alocação no relay pronta"
                        );
                        // Quem pediu já desistiu: a cópia que volta cai aqui e
                        // libera a alocação no servidor.
                        let entregar = crate::Alocacao::nova(estado, cmd);
                        alocacao.entregue = Some(entregar.fraca());
                        for tambem in alocacao.tambem.drain(..) {
                            let _ = tambem.send(Ok(entregar.clone()));
                        }
                        let _ = espera.resposta.send(Ok(entregar));
                    }
                }
            }
            Estado::Falhou(falha) => {
                if let Some(estado) = &alocacao.estado {
                    estado.viva.store(false, Ordering::Relaxed);
                }
                for tambem in alocacao.tambem.drain(..) {
                    let _ = tambem.send(Err(falha.clone()));
                }
                if let Some(espera) = alocacao.espera.take() {
                    let _ = espera.resposta.send(Err(falha));
                    // Ninguém tem cópia: esquece.
                    self.relays.remove(&id);
                }
            }
            Estado::Alocando => {
                if alocacao.espera.as_ref().is_some_and(|e| agora >= e.prazo) {
                    for tambem in alocacao.tambem.drain(..) {
                        let _ = tambem.send(Err(crate::FalhaDoRelay::SemResposta));
                    }
                    if let Some(espera) = alocacao.espera.take() {
                        let _ = espera.resposta.send(Err(crate::FalhaDoRelay::SemResposta));
                    }
                    self.relays.remove(&id);
                }
            }
            Estado::Liberado => {}
        }
    }

    pub(super) fn tique_dos_relays(&mut self, agora: Instant) {
        let ids: Vec<u64> = self.relays.keys().copied().collect();
        for id in ids {
            if let Some(alocacao) = self.relays.get_mut(&id) {
                alocacao.cliente.tique(agora);
            }
            self.esvaziar_relay(id);
            self.rever_relay(agora, id);
        }
    }

    pub(super) fn acordar_dos_relays(&self) -> Option<Instant> {
        self.relays
            .values()
            .flat_map(|a| {
                a.cliente
                    .proximo_acordar()
                    .into_iter()
                    .chain(a.espera.as_ref().map(|e| e.prazo))
            })
            .min()
    }

    /// As alocações de uma discagem, prontas nesta ponta: o candidato local
    /// `relay` de cada uma, e a permissão para os alvos.
    pub(super) fn candidatos_dos_relays(
        &mut self,
        agora: Instant,
        relays: &[crate::Alocacao],
        alvos: &[SocketAddr],
    ) -> Vec<SocketAddr> {
        let ips: Vec<IpAddr> = alvos.iter().map(|a| a.ip()).collect();
        let mut enderecos = Vec::new();
        for alocacao in relays {
            let id = alocacao.id();
            let Some(no_motor) = self.relays.get_mut(&id) else {
                continue;
            };
            let Some(relayed) = no_motor.relayed() else {
                continue;
            };
            no_motor.cliente.permitir(&ips, agora);
            self.esvaziar_relay(id);
            enderecos.push(relayed);
        }
        enderecos
    }
    /// **O relay de quem hospeda** (plano de alcance, onda 3, parte H): as
    /// alocações deste anfitrião entram no par do `CHAMADO` como candidato
    /// `relay` local, com a permissão para os IPs dos candidatos de quem liga.
    ///
    /// Só num anfitrião ainda no aperto, e só as que o par ainda não tem: o
    /// `CHAMADO` repetido não junta o candidato duas vezes. O par segura as
    /// alocações enquanto vive, como o de quem liga segura as da discagem.
    pub(super) fn juntar_relays_locais(
        &mut self,
        id: usize,
        agora: Instant,
        relays: Vec<crate::Alocacao>,
        candidatos: &[SocketAddr],
    ) {
        let novas: Vec<crate::Alocacao> = {
            let Some(par) = self.pares.get(&id) else {
                return;
            };
            if par.papel != Papel::Anfitriao || par.pronto {
                return;
            }
            relays
                .into_iter()
                .filter(|alocacao| !par.relays.contains(alocacao))
                .collect()
        };
        if novas.is_empty() {
            return;
        }
        // A permissão de cada alocação só para os candidatos da família dela:
        // o servidor TURN recusa um pedido com um IP da outra família inteiro.
        let mut locais: Vec<(SocketAddr, SocketAddr)> = Vec::new();
        for alocacao in &novas {
            let familia = alocacao.relayed().is_ipv4();
            let da_familia: Vec<SocketAddr> = candidatos
                .iter()
                .copied()
                .filter(|candidato| candidato.ip().to_canonical().is_ipv4() == familia)
                .collect();
            for relayed in
                self.candidatos_dos_relays(agora, std::slice::from_ref(alocacao), &da_familia)
            {
                locais.push((relayed, self.virtual_local(relayed.is_ipv4())));
            }
        }
        let Some(par) = self.pares.get_mut(&id) else {
            return;
        };
        for (relayed, base) in locais {
            match Candidate::relayed(relayed, base, "udp") {
                Ok(candidato) => {
                    par.rtc.add_local_candidate(candidato);
                    tracing::info!(
                        conexao = id,
                        "o relay de quem hospeda entrou no par do CHAMADO como candidato local"
                    );
                }
                Err(erro) => tracing::debug!(%erro, "candidato relay recusado pelo str0m"),
            }
        }
        par.relays.extend(novas);
    }
}
