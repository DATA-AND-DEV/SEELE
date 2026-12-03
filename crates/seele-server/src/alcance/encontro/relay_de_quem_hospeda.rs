//! **O relay de quem hospeda** (plano de alcance, onda 3, parte H; desenho de
//! alcance, §2): quem hospeda — a sala pessoal e o HOSPEDAR AQUI — cola a
//! chave da Cloudflare uma vez, e quem entra sem caminho direto passa pelo
//! relay **dele**, na cota dele, sem configurar nada.
//!
//! # Só quando o direto não abriu
//!
//! Na primeira chamada ninguém aloca: o anfitrião atende o `CHAMADO` como
//! sempre. Quem liga, quando o direto não abre no prazo, **chama de novo** pelo
//! ponto (com o IPv6 dele, com o relay dele, ou sem nada), e é no segundo
//! `CHAMADO` **da mesma tentativa** que o anfitrião aloca no relay dele, põe o
//! endereço no relay como candidato `relay` local do par
//! (`Ponta::chamado_com_relays`) e responde o `ATENDE` com a linha `RELAY`
//! (`seele_proto::encontro::linhas::com_relays`). O ponto novo a repassa a
//! quem liga no `AQUI`; o ponto antigo não, e nada muda (quem liga não vê a
//! linha, e desiste como desistia).
//!
//! # Como o anfitrião reconhece «a segunda chamada da mesma tentativa»
//!
//! Cada `CHAMA` sai com um `U` novo, e o ponto põe no `CHAMADO` o endereço de
//! quem liga como ele o viu. Quem liga chama sempre da **mesma ponta** (o
//! socket da sessão), então o endereço visto pelo ponto se repete. Daí a
//! regra: **um `CHAMADO` com um `U` que o anfitrião ainda não viu, e com algum
//! candidato em comum com um `CHAMADO` atendido nos últimos
//! [`JANELA_DA_TENTATIVA`]**, é a segunda chamada daquela tentativa. As
//! repetições do mesmo `CHAMA` (o ponto repassa cada uma, com o mesmo `U`) não
//! contam. Nenhum campo novo no fio: o `CHAMA`, o `CHAMADO` e o ponto de hoje
//! não mudam.
//!
//! # Os tetos
//!
//! Um desconhecido com o código pode chamar duas vezes. Por isso:
//!
//! - **uma alocação, dividida**: o TURN dá uma alocação por 5-tupla (RFC 8656
//!   §5), e o anfitrião atende por um socket só. Todas as tentativas servidas
//!   usam a mesma alocação, cada uma com a permissão para os IPs dela
//!   (`Ponta::alocar` devolve a que está viva naquele servidor), e a terceira
//!   chamada da mesma tentativa não pede nada de novo;
//! - **[`TENTATIVAS_PELO_RELAY`]** servidas ao mesmo tempo (dentro da janela,
//!   ou com a alocação saindo);
//! - **[`TENTATIVAS_PELO_RELAY_POR_MINUTO`]** novas por minuto;
//! - **o teto do mês da Cloudflare** de quem hospeda: no teto, a fonte não dá
//!   credencial ([`RelayDoAnfitriao`]), e a chamada segue sem relay;
//! - e os de sempre: só `CHAMADO`s que passaram pelo teto de chamados por
//!   minuto do encontro, e só da tentativa que o anfitrião atendeu antes.
//!
//! Uma alocação que nenhum par usa cai quando a tentativa sai da janela. A que
//! um par usa vive com ele. O que passou por ela soma no teto de quem hospeda
//! ([`RelayDoAnfitriao::novo`], o `somar`) a cada reavivamento e no fim.

use std::collections::VecDeque;
use std::future::Future;
use std::net::{IpAddr, SocketAddr};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use seele_enlace::{Alocacao, Relay, UsoDoRelay};
use seele_proto::encontro;
use tokio::time::Instant;

use crate::transporte::Ponta;

/// Quanto tempo depois do primeiro `CHAMADO` uma chamada nova da mesma
/// origem ainda é «a mesma tentativa»: a discagem do direto (4 s), a segunda
/// chamada pelo IPv6 com a dela, e a do relay de quem liga, com a alocação.
pub const JANELA_DA_TENTATIVA: Duration = Duration::from_secs(30);

/// Quanto o anfitrião espera a credencial e a alocação antes de atender sem
/// relay: o ponto espera o `ATENDE` por 3 s e responde `CALADO` depois.
pub const PRAZO_DA_ALOCACAO_DO_ANFITRIAO: Duration = Duration::from_secs(2);

/// Tentativas servidas pelo relay de quem hospeda ao mesmo tempo: as da
/// janela que receberam o relay, e as que esperam a alocação. É o teto «por
/// ligação e no total» do plano: uma alocação por tentativa (a mesma,
/// dividida), e no máximo estas.
pub const TENTATIVAS_PELO_RELAY: usize = 6;

/// Tentativas novas servidas pelo relay de quem hospeda por minuto: cada uma
/// pede uma credencial à fonte (na Cloudflare, uma chamada à API dela).
pub const TENTATIVAS_PELO_RELAY_POR_MINUTO: usize = 6;

/// Tentativas lembradas ao mesmo tempo (o teto de chamados por minuto já as
/// limita; este é o teto da memória).
const TENTATIVAS_LEMBRADAS: usize = 64;

/// Candidatos lembrados por tentativa.
const CANDIDATOS_POR_TENTATIVA: usize = 8;

/// O que a fonte devolve.
type PedidoDeRelays = Pin<Box<dyn Future<Output = Vec<Relay>> + Send>>;

/// **O relay de quem hospeda**: de onde vem a credencial (pedida na hora,
/// curta, nunca guardada) e para onde vai o uso (o teto do mês de quem
/// hospeda). No app, a Cloudflare de quem hospeda (`RelayDoApp`).
#[derive(Clone)]
pub struct RelayDoAnfitriao {
    pedir: Arc<dyn Fn() -> PedidoDeRelays + Send + Sync>,
    somar: Arc<dyn Fn(u64) + Send + Sync>,
}

impl std::fmt::Debug for RelayDoAnfitriao {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RelayDoAnfitriao").finish_non_exhaustive()
    }
}

impl RelayDoAnfitriao {
    /// `pedir` dá os relays a tentar, na ordem (vazio: nenhum agora — sem
    /// chave, sem aceite, no teto); `somar` recebe os bytes que passaram pelas
    /// alocações do anfitrião, os dois sentidos somados.
    pub fn novo<F, P>(pedir: F, somar: impl Fn(u64) + Send + Sync + 'static) -> Self
    where
        F: Fn() -> P + Send + Sync + 'static,
        P: Future<Output = Vec<Relay>> + Send + 'static,
    {
        Self {
            pedir: Arc::new(move || Box::pin(pedir())),
            somar: Arc::new(somar),
        }
    }

    fn pedir(&self) -> PedidoDeRelays {
        (self.pedir)()
    }
}

/// O que o anfitrião faz com um `CHAMADO`.
pub(super) enum Decisao {
    /// O de sempre, sem relay.
    DeSempre,
    /// Com esta alocação, já pronta.
    ComAlocacao(Alocacao),
    /// A alocação desta tentativa está saindo: o `CHAMADO` espera por ela, e
    /// quem aloca o atende.
    Esperar,
    /// A segunda chamada: alocar agora, por esta fonte.
    Alocar(RelayDoAnfitriao),
}

enum Fase {
    /// Só a primeira chamada (e as repetições dela).
    SoAPrimeira,
    /// A alocação está saindo; os `CHAMADO`s que chegaram enquanto isso, com
    /// o ponto que os mandou.
    Alocando(Vec<(encontro::Chamado, SocketAddr)>),
    /// A alocação desta tentativa.
    Alocada(Alocacao),
    /// Sem relay nesta tentativa (o teto, ou a alocação não deu).
    SemRelay,
}

struct Tentativa {
    candidatos: Vec<SocketAddr>,
    credenciais: Vec<String>,
    desde: Instant,
    fase: Fase,
}

/// O uso de uma alocação, quanto dele já foi somado, e para quem.
struct Uso {
    uso: UsoDoRelay,
    somado: u64,
    relay: RelayDoAnfitriao,
}

#[derive(Default)]
struct Estado {
    tentativas: Vec<Tentativa>,
    no_minuto: VecDeque<Instant>,
    usos: Vec<Uso>,
}

impl Estado {
    /// Soma ao teto de cada um o que passou desde a última vez, e esquece as
    /// alocações que já caíram. Uma alocação dividida por várias tentativas
    /// entra uma vez só ([`Self::anotar_o_uso`]).
    fn somar_o_uso(&mut self) {
        for uso in &mut self.usos {
            let total = uso.uso.bytes_totais();
            let novo = total.saturating_sub(uso.somado);
            if novo > 0 {
                (uso.relay.somar)(novo);
                uso.somado = total;
            }
        }
        self.usos.retain(|uso| uso.uso.viva());
    }

    /// Guarda o uso de uma alocação, se ela ainda não está guardada.
    fn anotar_o_uso(&mut self, uso: UsoDoRelay, relay: &RelayDoAnfitriao) {
        if self.usos.iter().any(|ja| ja.uso.mesma_alocacao(&uso)) {
            return;
        }
        self.usos.push(Uso {
            uso,
            somado: 0,
            relay: relay.clone(),
        });
    }

    /// As tentativas servidas agora: com a alocação saindo, ou com ela.
    fn servidas(&self) -> usize {
        self.tentativas
            .iter()
            .filter(|t| matches!(t.fase, Fase::Alocando(_) | Fase::Alocada(_)))
            .count()
    }

    fn cabe_mais_uma(&mut self, agora: Instant) -> bool {
        while self
            .no_minuto
            .front()
            .is_some_and(|quando| agora.duration_since(*quando) >= Duration::from_secs(60))
        {
            self.no_minuto.pop_front();
        }
        self.servidas() < TENTATIVAS_PELO_RELAY
            && self.no_minuto.len() < TENTATIVAS_PELO_RELAY_POR_MINUTO
    }
}

impl Drop for Estado {
    /// O que passou depois do último reavivamento também conta: o encontro
    /// que fecha soma antes de sair.
    fn drop(&mut self) {
        self.somar_o_uso();
    }
}

/// O relay de quem hospeda dentro de um encontro: a fonte (trocável enquanto
/// o encontro vive, [`super::Encontro::usar_o_relay`]) e as tentativas.
#[derive(Clone, Default)]
pub(super) struct RelayNoEncontro {
    pub(super) relay: Arc<Mutex<Option<RelayDoAnfitriao>>>,
    estado: Arc<Mutex<Estado>>,
}

impl RelayNoEncontro {
    pub(super) fn com(relay: Option<RelayDoAnfitriao>) -> Self {
        Self {
            relay: Arc::new(Mutex::new(relay)),
            estado: Arc::default(),
        }
    }

    fn fonte(&self) -> Option<RelayDoAnfitriao> {
        self.relay
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    fn estado(&self) -> std::sync::MutexGuard<'_, Estado> {
        self.estado
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// **O que fazer com este `CHAMADO`** (já conferido e dentro do teto de
    /// chamados): ver a regra no topo do módulo.
    pub(super) fn decidir(&self, chamado: &encontro::Chamado, origem: SocketAddr) -> Decisao {
        let Some(fonte) = self.fonte() else {
            return Decisao::DeSempre;
        };
        let agora = Instant::now();
        let mut estado = self.estado();
        estado
            .tentativas
            .retain(|t| agora.duration_since(t.desde) < JANELA_DA_TENTATIVA);
        let u = chamado.credencial.texto().to_owned();
        let achada = estado.tentativas.iter().position(|t| {
            t.candidatos
                .iter()
                .any(|candidato| chamado.candidatos.contains(candidato))
        });
        let Some(posicao) = achada else {
            if estado.tentativas.len() >= TENTATIVAS_LEMBRADAS {
                estado.tentativas.remove(0);
            }
            estado.tentativas.push(Tentativa {
                candidatos: chamado
                    .candidatos
                    .iter()
                    .copied()
                    .take(CANDIDATOS_POR_TENTATIVA)
                    .collect(),
                credenciais: vec![u],
                desde: agora,
                fase: Fase::SoAPrimeira,
            });
            return Decisao::DeSempre;
        };
        let cabe = estado.cabe_mais_uma(agora);
        let Some(tentativa) = estado.tentativas.get_mut(posicao) else {
            return Decisao::DeSempre;
        };
        let repetida = tentativa.credenciais.contains(&u);
        if !repetida && tentativa.credenciais.len() < CANDIDATOS_POR_TENTATIVA {
            tentativa.credenciais.push(u);
        }
        for candidato in &chamado.candidatos {
            if tentativa.candidatos.len() < CANDIDATOS_POR_TENTATIVA
                && !tentativa.candidatos.contains(candidato)
            {
                tentativa.candidatos.push(*candidato);
            }
        }
        let decisao = match &mut tentativa.fase {
            Fase::SoAPrimeira if repetida => Decisao::DeSempre,
            Fase::SoAPrimeira if cabe => {
                tentativa.fase = Fase::Alocando(Vec::new());
                Decisao::Alocar(fonte)
            }
            Fase::SoAPrimeira => {
                tentativa.fase = Fase::SemRelay;
                tracing::warn!(
                    simultaneas = TENTATIVAS_PELO_RELAY,
                    por_minuto = TENTATIVAS_PELO_RELAY_POR_MINUTO,
                    "relay de quem hospeda: o teto de alocações; esta tentativa segue sem relay"
                );
                Decisao::DeSempre
            }
            Fase::Alocando(espera) => {
                espera.push((chamado.clone(), origem));
                Decisao::Esperar
            }
            Fase::Alocada(alocacao) if alocacao.viva() => Decisao::ComAlocacao(alocacao.clone()),
            Fase::Alocada(_) | Fase::SemRelay => Decisao::DeSempre,
        };
        if matches!(decisao, Decisao::Alocar(_)) {
            estado.no_minuto.push_back(agora);
            tracing::info!("relay de quem hospeda: a segunda chamada da mesma tentativa; alocando");
        }
        decisao
    }

    /// A alocação da tentativa de `u` saiu (ou não): guarda, e devolve os
    /// `CHAMADO`s que esperavam por ela.
    fn concluir(
        &self,
        u: &str,
        alocacao: Option<&Alocacao>,
        fonte: &RelayDoAnfitriao,
    ) -> Vec<(encontro::Chamado, SocketAddr)> {
        let mut estado = self.estado();
        if let Some(alocacao) = alocacao {
            estado.anotar_o_uso(alocacao.uso(), fonte);
        }
        let Some(tentativa) = estado
            .tentativas
            .iter_mut()
            .find(|t| t.credenciais.iter().any(|vista| vista == u))
        else {
            return Vec::new();
        };
        let fase = match alocacao {
            Some(alocacao) => Fase::Alocada(alocacao.clone()),
            None => Fase::SemRelay,
        };
        match std::mem::replace(&mut tentativa.fase, fase) {
            Fase::Alocando(espera) => espera,
            _ => Vec::new(),
        }
    }

    /// Soma no teto de quem hospeda o que passou pelas alocações dele.
    pub(super) fn somar_o_uso(&self) {
        self.estado().somar_o_uso();
    }
}

/// Os IPs para a primeira permissão, da família do servidor TURN.
fn pares_da_familia(candidatos: &[SocketAddr], servidor: SocketAddr) -> Vec<IpAddr> {
    let mut ips: Vec<IpAddr> = Vec::new();
    for ip in candidatos.iter().map(|c| c.ip().to_canonical()) {
        if ip.is_ipv4() == servidor.ip().to_canonical().is_ipv4() && !ips.contains(&ip) {
            ips.push(ip);
        }
    }
    ips
}

/// Pede a credencial e aloca, do socket do servidor, em até
/// [`PRAZO_DA_ALOCACAO_DO_ANFITRIAO`]. `None` quando nenhuma deu.
async fn alocar(
    fonte: &RelayDoAnfitriao,
    ponta: &Ponta,
    candidatos: &[SocketAddr],
) -> Option<Alocacao> {
    let tentando = async {
        for relay in fonte.pedir().await {
            let origem = relay.origem.clone();
            let pares = pares_da_familia(candidatos, relay.endereco);
            match ponta.alocar(relay, pares).await {
                Ok(alocacao) => return Some(alocacao),
                Err(falha) => {
                    tracing::info!(?origem, %falha, "relay de quem hospeda: não alocou; o próximo");
                }
            }
        }
        None
    };
    match tokio::time::timeout(PRAZO_DA_ALOCACAO_DO_ANFITRIAO, tentando).await {
        Ok(alocada) => alocada,
        Err(_) => {
            tracing::info!(
                "relay de quem hospeda: a alocação passou do prazo; atendendo sem relay"
            );
            None
        }
    }
}

/// O que é preciso para atender um `CHAMADO` depois da alocação.
pub(super) struct AtenderDepois {
    pub(super) ponta: Ponta,
    pub(super) origem: SocketAddr,
    pub(super) chamado: encontro::Chamado,
    pub(super) atende: encontro::Atende,
    pub(super) relay: RelayNoEncontro,
    pub(super) fonte: RelayDoAnfitriao,
}

/// **A segunda chamada**: aloca, e atende o `CHAMADO` (e os que esperaram
/// por ele) com o candidato `relay` no par e a linha `RELAY` no `ATENDE`.
/// Sem alocação, atende como sempre.
pub(super) async fn alocar_e_atender(depois: AtenderDepois) {
    let AtenderDepois {
        ponta,
        origem,
        chamado,
        atende,
        relay,
        fonte,
    } = depois;
    let alocacao = alocar(&fonte, &ponta, &chamado.candidatos).await;
    let esperaram = relay.concluir(chamado.credencial.texto(), alocacao.as_ref(), &fonte);
    if let Some(alocacao) = &alocacao {
        tracing::info!(
            origem = ?alocacao.origem(),
            "relay de quem hospeda: alocado; o ATENDE leva o endereço no relay"
        );
    }
    for (chamado, de) in std::iter::once((chamado, origem)).chain(esperaram) {
        let atende = encontro::Atende {
            id: chamado.id,
            ..atende.clone()
        };
        responder(&ponta, de, &chamado, &atende, alocacao.as_ref());
    }
}

/// Fura, monta o par (com o candidato `relay` local, havendo alocação) e
/// manda o `ATENDE` (com a linha `RELAY`, havendo alocação). Devolve quantos
/// candidatos furou.
pub(super) fn responder(
    ponta: &Ponta,
    origem: SocketAddr,
    chamado: &encontro::Chamado,
    atende: &encontro::Atende,
    alocacao: Option<&Alocacao>,
) -> usize {
    let validos: Vec<SocketAddr> = chamado
        .candidatos
        .iter()
        .copied()
        .filter(|candidato| encontro::serve_de_candidato(*candidato))
        .collect();
    let furados = if validos.is_empty() {
        0
    } else {
        // O furo e o par do CHAMADO, já com estes candidatos: o ICE completo da
        // ponta checa cada um (o NAT de casa que muda a porta conforme o destino só
        // abre o caminho certo assim).
        ponta.chamado_com_relays(
            chamado.credencial.texto(),
            &validos,
            alocacao.into_iter().cloned().collect(),
        )
    };
    let datagrama = encontro::atende(atende);
    // Sem caber a linha (não cabe, ou o endereço no relay não serve de
    // candidato), o `ATENDE` de sempre: a ligação segue sem o relay.
    let datagrama = alocacao
        .and_then(|alocacao| encontro::linhas::com_relays(&datagrama, &[alocacao.relayed()]))
        .unwrap_or(datagrama);
    if let Err(erro) = ponta.enviar_bruto(origem, &datagrama) {
        tracing::debug!(%erro, "encontro: o ATENDE não saiu");
    }
    furados
}

#[cfg(test)]
#[allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "num teste, o pânico é o relatório"
)]
mod testes {
    use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

    use seele_enlace::teste::turn::TurnDeTeste;
    use seele_enlace::OrigemDoRelay;
    use seele_proto::encontro::{Marcas, Pedido3, Resposta3};

    use super::super::{abrir, Convocacao, PeloServidor};
    use super::*;
    use crate::alcance::{Escuta, Pilha};
    use crate::transporte::{CertificadoDtls, ConfigDoAnfitriao, Discagem, Pino};

    const IMPRESSAO: &str = "3cbcfb0212da738f89c156de86eb280adee30fd6b907523b898fedcb2b1de5b9";
    const COOKIE: [u8; encontro::BYTES_DO_COOKIE] = [7; encontro::BYTES_DO_COOKIE];

    type Atendes = Arc<Mutex<Vec<Vec<u8>>>>;

    /// Um ponto de teste: registra (o `DESAFIO` e o `MOROU`) e guarda os
    /// `ATENDE` **inteiros**, com as linhas a mais.
    async fn ponto() -> (Arc<tokio::net::UdpSocket>, SocketAddr, Atendes) {
        let socket = Arc::new(tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap());
        let onde = socket.local_addr().unwrap();
        let atendes: Atendes = Arc::default();
        let guardando = Arc::clone(&atendes);
        let servico = Arc::clone(&socket);
        tokio::spawn(async move {
            let mut balde = [0_u8; encontro::TAMANHO3 + 1];
            while let Ok((lidos, de)) = servico.recv_from(&mut balde).await {
                let bruto = balde[..lidos].to_vec();
                let resposta = match encontro::analisar3(&bruto) {
                    Some(Pedido3::Mora3 { marca, cookie }) => match cookie {
                        Some(c) if c == COOKIE => Resposta3::Morou {
                            marca,
                            endereco: de,
                            cookie: COOKIE,
                        },
                        _ => Resposta3::Desafio {
                            marca,
                            cookie: COOKIE,
                        },
                    },
                    Some(Pedido3::Atende(_)) => {
                        guardando.lock().unwrap().push(bruto);
                        continue;
                    }
                    _ => continue,
                };
                let _ = servico.send_to(&encontro::resposta3(&resposta), de).await;
            }
        });
        (socket, onde, atendes)
    }

    /// Uma fonte que conta os pedidos e soma o uso.
    fn fonte(turn: &TurnDeTeste) -> (RelayDoAnfitriao, Arc<AtomicU32>, Arc<AtomicU64>) {
        let relay = turn.relay(OrigemDoRelay::SuaCloudflare);
        let pedidos = Arc::new(AtomicU32::new(0));
        let somado = Arc::new(AtomicU64::new(0));
        let contando = Arc::clone(&pedidos);
        let somando = Arc::clone(&somado);
        let fonte = RelayDoAnfitriao::novo(
            move || {
                contando.fetch_add(1, Ordering::SeqCst);
                std::future::ready(vec![relay.clone()])
            },
            move |bytes| {
                somando.fetch_add(bytes, Ordering::SeqCst);
            },
        );
        (fonte, pedidos, somado)
    }

    struct Anfitriao {
        encontro: super::super::Encontro,
        pelo: PeloServidor,
        certificado: CertificadoDtls,
        ponto: Arc<tokio::net::UdpSocket>,
        atendes: Atendes,
        marcas: Marcas,
    }

    /// Um anfitrião de verdade (a ponta com o certificado, o encontro com o
    /// relay) registrado no ponto de teste.
    async fn anfitriao(relay: Option<RelayDoAnfitriao>) -> Anfitriao {
        let certificado = CertificadoDtls::efemero().unwrap();
        let ponta = Ponta::abrir(
            SocketAddr::from(([127, 0, 0, 1], 0)),
            Some(ConfigDoAnfitriao::novo(certificado.clone())),
        )
        .await
        .unwrap();
        let enc = Arc::new(tokio::sync::Mutex::new(ponta.mensagens_enc().unwrap()));
        let pelo = PeloServidor { ponta, enc };
        let (ponto, onde, atendes) = ponto().await;
        let escuta = Escuta::nova(pelo.ponta.local_addr().port(), Pilha::SoIpv4);
        let convocacao =
            Convocacao::para_servidor(pelo.clone(), IMPRESSAO, escuta, onde.to_string())
                .unwrap()
                .com_relay(relay);
        let encontro = abrir(&convocacao).await.expect("o degrau 4 abriu");
        Anfitriao {
            encontro,
            pelo,
            certificado,
            ponto,
            atendes,
            marcas: Marcas::do_servidor(IMPRESSAO).unwrap(),
        }
    }

    impl Anfitriao {
        /// O ponto repassa um `CHAMADO` com este `U` e estes candidatos.
        async fn chamar(&self, id: u8, u: &str, candidatos: Vec<SocketAddr>) {
            let chamado = encontro::Chamado {
                escuta: self.marcas.escuta().clone(),
                id: [id; encontro::BYTES_DO_ID],
                credencial: encontro::Credencial::nova(u).unwrap(),
                candidatos,
            };
            self.ponto
                .send_to(
                    &encontro::resposta3(&Resposta3::Chamado(chamado)),
                    self.encontro.publico(),
                )
                .await
                .unwrap();
        }

        /// Espera o `ATENDE` do `id` e devolve os relays que ele diz.
        async fn atende_de(&self, id: u8) -> Vec<SocketAddr> {
            let ate = tokio::time::Instant::now() + Duration::from_secs(4);
            loop {
                let achado =
                    self.atendes.lock().unwrap().iter().find_map(
                        |bruto| match encontro::analisar3(bruto) {
                            Some(Pedido3::Atende(a)) if a.id == [id; encontro::BYTES_DO_ID] => {
                                Some(encontro::linhas::relays(bruto))
                            }
                            _ => None,
                        },
                    );
                if let Some(relays) = achado {
                    return relays;
                }
                assert!(
                    tokio::time::Instant::now() < ate,
                    "o ATENDE {id} não chegou ao ponto"
                );
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        }
    }

    fn u(letra: char) -> String {
        letra.to_string().repeat(32)
    }

    /// Um candidato que ninguém escuta: quem liga como o ponto o viu, sem
    /// que o anfitrião consiga falar com ele direto.
    fn morto() -> (std::net::UdpSocket, SocketAddr) {
        let socket = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let onde = socket.local_addr().unwrap();
        (socket, onde)
    }

    #[tokio::test]
    async fn a_primeira_chamada_nao_aloca_e_a_segunda_da_mesma_tentativa_aloca() {
        let turn = TurnDeTeste::subir("ana", "segredo").await;
        let (fonte, pedidos, _) = fonte(&turn);
        let anfitriao = anfitriao(Some(fonte)).await;
        let (_vivo, quem_liga) = morto();

        anfitriao.chamar(1, &u('A'), vec![quem_liga]).await;
        assert!(
            anfitriao.atende_de(1).await.is_empty(),
            "a primeira vai sem relay"
        );
        // As repetições do mesmo `CHAMA` (o mesmo `U`) não são a segunda.
        anfitriao.chamar(2, &u('A'), vec![quem_liga]).await;
        assert!(anfitriao.atende_de(2).await.is_empty());
        assert_eq!(
            pedidos.load(Ordering::SeqCst),
            0,
            "ninguém pediu credencial"
        );
        assert_eq!(turn.contas.allocates.load(Ordering::Relaxed), 0);

        // A segunda chamada: um `U` novo, da mesma origem.
        anfitriao.chamar(3, &u('B'), vec![quem_liga]).await;
        let relays = anfitriao.atende_de(3).await;
        assert_eq!(relays.len(), 1, "o segundo ATENDE leva o endereço no relay");
        assert_eq!(pedidos.load(Ordering::SeqCst), 1);
        assert!(turn.contas.vivas.load(Ordering::Relaxed) >= 1);

        // A terceira (o relay de quem liga, por exemplo) usa a mesma alocação.
        anfitriao.chamar(4, &u('C'), vec![quem_liga]).await;
        assert_eq!(anfitriao.atende_de(4).await, relays);
        assert_eq!(
            pedidos.load(Ordering::SeqCst),
            1,
            "uma alocação por tentativa"
        );

        // Outra pessoa, na primeira chamada dela: sem relay.
        let (_outro_vivo, outro) = morto();
        anfitriao.chamar(5, &u('D'), vec![outro]).await;
        assert!(anfitriao.atende_de(5).await.is_empty());
    }

    #[tokio::test]
    async fn sem_relay_de_quem_hospeda_a_segunda_chamada_e_a_de_sempre() {
        let anfitriao = anfitriao(None).await;
        let (_vivo, quem_liga) = morto();
        anfitriao.chamar(1, &u('A'), vec![quem_liga]).await;
        anfitriao.chamar(2, &u('B'), vec![quem_liga]).await;
        assert!(anfitriao.atende_de(1).await.is_empty());
        assert!(anfitriao.atende_de(2).await.is_empty());
    }

    #[tokio::test]
    async fn a_chave_colada_depois_de_hospedar_vale_na_proxima_chamada() {
        let turn = TurnDeTeste::subir("ana", "segredo").await;
        let (fonte, pedidos, _) = fonte(&turn);
        let anfitriao = anfitriao(None).await;
        anfitriao.encontro.usar_o_relay(Some(fonte));
        let (_vivo, quem_liga) = morto();
        anfitriao.chamar(1, &u('A'), vec![quem_liga]).await;
        anfitriao.chamar(2, &u('B'), vec![quem_liga]).await;
        assert!(anfitriao.atende_de(1).await.is_empty());
        assert_eq!(anfitriao.atende_de(2).await.len(), 1);
        assert_eq!(pedidos.load(Ordering::SeqCst), 1);
    }

    /// **A enxurrada**: muita gente chamando duas vezes (o teto de chamados
    /// por minuto do encontro deixa 15 tentativas inteiras passarem) não faz o
    /// anfitrião alocar além do teto por minuto.
    #[tokio::test]
    async fn o_teto_de_alocacoes_segura_uma_enxurrada_de_chamados() {
        let turn = TurnDeTeste::subir("ana", "segredo").await;
        let (fonte, pedidos, _) = fonte(&turn);
        let anfitriao = anfitriao(Some(fonte)).await;
        let mortos: Vec<_> = (0..15).map(|_| morto()).collect();
        let mut id = 0_u8;
        for (n, (_, quem)) in mortos.iter().enumerate() {
            let letra = char::from(b'a' + u8::try_from(n).unwrap());
            id += 1;
            anfitriao
                .chamar(id, &format!("{letra}1").repeat(16), vec![*quem])
                .await;
            id += 1;
            anfitriao
                .chamar(id, &format!("{letra}2").repeat(16), vec![*quem])
                .await;
        }
        tokio::time::sleep(PRAZO_DA_ALOCACAO_DO_ANFITRIAO + Duration::from_millis(500)).await;
        let com_relay = anfitriao
            .atendes
            .lock()
            .unwrap()
            .iter()
            .filter(|bruto| !encontro::linhas::relays(bruto).is_empty())
            .count();
        let pedidos = usize::try_from(pedidos.load(Ordering::SeqCst)).unwrap();
        assert!(
            pedidos <= TENTATIVAS_PELO_RELAY_POR_MINUTO.min(TENTATIVAS_PELO_RELAY),
            "{pedidos} tentativas servidas numa enxurrada"
        );
        assert!(pedidos > 0, "as primeiras tentativas ainda ganham relay");
        assert_eq!(com_relay, pedidos, "só quem ganhou alocação ouve RELAY");
        assert_eq!(
            turn.contas.vivas.load(Ordering::Relaxed),
            1,
            "uma alocação só, dividida pelas tentativas servidas"
        );
    }

    /// **De ponta a ponta, do lado do anfitrião**: quem liga não tem relay e
    /// o anfitrião não o alcança direto (o candidato do `CHAMADO` é um
    /// endereço que ninguém escuta). Na segunda chamada, o `ATENDE` leva o
    /// endereço no relay do anfitrião, quem liga disca por ele, a sessão abre
    /// pelo relay e o uso soma no teto de quem hospeda.
    #[tokio::test]
    async fn quem_liga_sem_relay_entra_pelo_relay_do_anfitriao() {
        let turn = TurnDeTeste::subir("ana", "segredo").await;
        let (fonte, _, somado) = fonte(&turn);
        let anfitriao = anfitriao(Some(fonte)).await;
        let (_vivo, visto) = morto();
        anfitriao.chamar(1, &u('A'), vec![visto]).await;
        assert!(anfitriao.atende_de(1).await.is_empty());
        let u2 = seele_enlace::sortear_credencial();
        anfitriao.chamar(2, &u2, vec![visto]).await;
        let relays = anfitriao.atende_de(2).await;
        assert_eq!(relays.len(), 1);

        let cli = Ponta::abrir(SocketAddr::from(([127, 0, 0, 1], 0)), None)
            .await
            .unwrap();
        let (_morto2, fechado) = morto();
        let mut discagem = Discagem::nova(
            vec![fechado, relays[0]],
            Pino::Impressao(anfitriao.certificado.impressao()),
        );
        discagem.credencial = Some(u2);
        let (discou, chegou) = tokio::join!(cli.discar(discagem), async {
            tokio::time::timeout(Duration::from_secs(15), anfitriao.pelo.ponta.aceitar())
                .await
                .expect("o anfitrião não recebeu ninguém")
                .expect("a ponta fechou")
        });
        let a = discou.expect("a discagem pelo relay do anfitrião falhou");
        assert_eq!(a.remote_address(), relays[0]);
        assert_eq!(chegou.relay(), Some(OrigemDoRelay::SuaCloudflare));
        let (mut envio, _r) = a.controle().unwrap();
        let (_e, mut recebe) = chegou.controle().unwrap();
        envio.write_all(b"oi").await.unwrap();
        let mut buf = [0_u8; 2];
        tokio::time::timeout(Duration::from_secs(5), recebe.read_exact(&mut buf))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(&buf, b"oi");
        assert!(turn.contas.repassados.load(Ordering::Relaxed) > 0);

        // O uso soma no teto de quem hospeda (no reavivamento, e no fim).
        drop(anfitriao.encontro);
        drop((a, chegou));
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(somado.load(Ordering::SeqCst) > 0, "o uso não somou no teto");
    }
}
