//! **A volta pelo relay** (desenho de alcance, decisão 9): o último degrau de
//! quem liga, quando o anfitrião atendeu o `CHAMA` e nem o caminho que o ponto
//! viu nem o IPv6 abriram.
//!
//! Quem liga tem um relay (a Cloudflare na conta dele; depois, o repasse de um
//! amigo): aloca nele, **da ponta da sessão**, chama de novo pelo ponto com o
//! endereço no relay como candidato (o `CHAMA` já reserva o lugar dele, e o
//! ponto de hoje o repassa: nada de deploy), e disca com a alocação. O
//! anfitrião checa o endereço no relay como checa qualquer candidato, e o ICE
//! escolhe.
//!
//! **Só depois de o direto não abrir.** A fonte dos relays
//! ([`FonteDeRelays`]) só é chamada aqui: a ligação que abre direto não pede
//! credencial a ninguém, não aloca, e não conta a ninguém o IP de quem nunca
//! precisou do relay. O prazo do «direto não abriu» é o da discagem da primeira
//! chamada (`PRAZO_DA_DISCAGEM_NA_CORRIDA`, 4 s), dentro dos 4 a 6 s do
//! desenho.

use std::future::Future;
use std::pin::Pin;

use super::*;

/// O que a fonte devolve.
type PedidoDeRelays = Pin<Box<dyn Future<Output = Vec<seele_enlace::Relay>> + Send>>;

/// **Quem dá os relays de uma ligação**, chamado só quando o caminho direto
/// não abriu. Devolve os relays a tentar, na ordem (o primeiro que alocar é o
/// usado); vazio é «nenhum agora» (sem configuração, no teto), e a ligação
/// diz que o NAT não abriu, como antes.
///
/// É assíncrona porque a credencial é curta e pedida na hora (a da Cloudflare
/// vem da API dela), e nunca guardada.
#[derive(Clone)]
pub struct FonteDeRelays {
    pedir: Arc<dyn Fn(DestinoDoRelay) -> PedidoDeRelays + Send + Sync>,
}

/// **O que a fonte sabe do destino** quando é chamada: a ponte de um amigo
/// precisa do IP de quem recebe para pedir a credencial do par (desenho de
/// alcance, §3). A Cloudflare não precisa de nada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DestinoDoRelay {
    /// Os IPs do anfitrião que o `AQUI` deu: o público primeiro, e as dicas.
    pub ips_do_anfitriao: Vec<IpAddr>,
}

impl std::fmt::Debug for FonteDeRelays {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FonteDeRelays").finish_non_exhaustive()
    }
}

impl FonteDeRelays {
    /// Uma fonte que chama `pedir` a cada ligação que precisar de relay.
    pub fn nova<F, P>(pedir: F) -> Self
    where
        F: Fn() -> P + Send + Sync + 'static,
        P: Future<Output = Vec<seele_enlace::Relay>> + Send + 'static,
    {
        Self {
            pedir: Arc::new(move |_| Box::pin(pedir())),
        }
    }

    /// Uma fonte que recebe o que se sabe do destino ([`DestinoDoRelay`]).
    pub fn com_destino<F, P>(pedir: F) -> Self
    where
        F: Fn(DestinoDoRelay) -> P + Send + Sync + 'static,
        P: Future<Output = Vec<seele_enlace::Relay>> + Send + 'static,
    {
        Self {
            pedir: Arc::new(move |destino| Box::pin(pedir(destino))),
        }
    }

    /// **A escada do topo** (desenho de alcance, decisão 1): pergunta a cada
    /// fonte, na ordem, e fica com os relays da primeira que der algum — a
    /// Cloudflare de quem liga, e só sem ela (sem configuração, no teto) a
    /// ponte de um amigo.
    #[must_use]
    pub fn em_sequencia(fontes: Vec<FonteDeRelays>) -> Self {
        let fontes = Arc::new(fontes);
        Self::com_destino(move |destino| {
            let fontes = Arc::clone(&fontes);
            async move {
                for fonte in fontes.iter() {
                    let relays = fonte.pedir(destino.clone()).await;
                    if !relays.is_empty() {
                        return relays;
                    }
                }
                Vec::new()
            }
        })
    }

    /// Uma fonte que dá sempre estes relays.
    #[must_use]
    pub fn fixa(relays: Vec<seele_enlace::Relay>) -> Self {
        Self::nova(move || std::future::ready(relays.clone()))
    }

    /// Pede os relays desta ligação.
    pub async fn pedir(&self, destino: DestinoDoRelay) -> Vec<seele_enlace::Relay> {
        (self.pedir)(destino).await
    }
}

/// Os IPs do anfitrião que quem liga conhece depois do primeiro `AQUI`: a
/// permissão do relay sai para eles antes do `CHAMA`, para a checagem do
/// anfitrião entrar pelo relay assim que ele a mandar.
pub(super) fn ips_do_anfitriao(atendida: &crate::encontro::Atendida) -> Vec<IpAddr> {
    // O público (o do `ATENDE`) primeiro: é para ele que a ponte de um amigo
    // pede a credencial do par.
    let mut ips: Vec<IpAddr> = Vec::new();
    for ip in std::iter::once(atendida.endereco)
        .chain(atendida.dicas.iter().copied())
        .map(|endereco| endereco.ip().to_canonical())
    {
        if !ips.contains(&ip) {
            ips.push(ip);
        }
    }
    ips
}

/// O que a volta pelo relay precisa do lote.
pub(super) struct VoltaPeloRelay<'a> {
    pub(super) ponta: &'a crate::transporte::PontaDaSessao,
    pub(super) chamada: &'a crate::encontro::Chamada,
    pub(super) modelo: &'a Candidato,
    pub(super) ips_do_anfitriao: Vec<IpAddr>,
    pub(super) fonte: &'a FonteDeRelays,
}

impl Enlace {
    /// A volta pelo relay. `None` quando não há relay a tentar (a fonte não
    /// deu nenhum, nenhum alocou, ou o ponto não atendeu a chamada com ele): a
    /// ligação segue para a falha de antes.
    pub(super) async fn tentar_pelo_relay(
        volta: VoltaPeloRelay<'_>,
        numerar: &(dyn Fn(Vec<Candidato>) -> Vec<(Candidato, u8)> + Send + Sync),
        bilhete: Option<seele_proto::uri::Bilhete>,
        chave: SigningKey,
        pins: Arc<dyn PinStore>,
        tocou: mpsc::UnboundedSender<(u8, u16)>,
        prazo_da_discagem: Duration,
    ) -> Option<Result<(Self, String), ConnectError>> {
        let relays = volta
            .fonte
            .pedir(DestinoDoRelay {
                ips_do_anfitriao: volta.ips_do_anfitriao.clone(),
            })
            .await;
        if relays.is_empty() {
            tracing::info!("o caminho direto não abriu, e não há relay para tentar agora");
            return None;
        }
        let mut alocada = None;
        for relay in relays {
            let origem = relay.origem.clone();
            match volta
                .ponta
                .ponta()
                .alocar(relay, volta.ips_do_anfitriao.clone())
                .await
            {
                Ok(alocacao) => {
                    alocada = Some(alocacao);
                    break;
                }
                Err(falha) => {
                    tracing::info!(?origem, %falha, "o relay não alocou: tentando o próximo");
                }
            }
        }
        let Some(alocacao) = alocada else {
            tracing::info!("nenhum relay alocou: o NAT não abriu");
            return None;
        };
        tracing::info!(
            origem = ?alocacao.origem(),
            "degrau 5: o caminho direto não abriu; chamando de novo, agora com o endereço no relay"
        );
        let atendida = match volta
            .chamada
            .chamar_pelo_relay(
                volta.ponta.ponta(),
                crate::encontro::PRAZO_DA_CHAMADA,
                alocacao.relayed(),
            )
            .await
        {
            Ok(atendida) => atendida,
            Err(falha) => {
                tracing::info!(?falha, "o ponto não atendeu a chamada com o relay");
                return None;
            }
        };
        let uso = alocacao.uso();
        let resultado = Self::discar_o_lote(
            volta.ponta,
            numerar(destinos_da_chamada(volta.modelo, &atendida)),
            Some(PeloChama {
                credencial: atendida.credencial.clone(),
                espera_checagem_ipv6: false,
                relays: vec![alocacao],
            }),
            bilhete,
            chave,
            pins,
            tocou,
            prazo_da_discagem,
        )
        .await;
        if let Ok((enlace, _)) = &resultado {
            enlace.anotar_os_relays(vec![uso]);
        }
        anotar_o_relay_de_quem_hospeda(&resultado, &atendida);
        Some(resultado.map_err(|erro| match erro {
            ConnectError::SemResposta => ConnectError::NatNaoAbriu,
            outro => outro,
        }))
    }
}

/// Anota na sessão que venceu os endereços no relay de quem hospeda que ela
/// discou (onda 3, parte H): a volta da bateria sabe, por eles, que a sessão
/// entrou pelo relay do anfitrião e que chamar pelo ponto é o caminho de volta.
pub(super) fn anotar_o_relay_de_quem_hospeda(
    resultado: &Result<(Enlace, String), ConnectError>,
    atendida: &crate::encontro::Atendida,
) {
    if let (Ok((enlace, _)), false) = (resultado, atendida.relays.is_empty()) {
        if let Ok(mut guardado) = enlace.relay_da_sessao.lock() {
            guardado.do_anfitriao.clone_from(&atendida.relays);
        }
    }
}

/// O que a rodada do relay de quem hospeda precisa do lote.
pub(super) struct PeloRelayDeQuemHospeda<'a> {
    pub(super) ponta: &'a crate::transporte::PontaDaSessao,
    pub(super) chamada: &'a crate::encontro::Chamada,
    pub(super) modelo: &'a Candidato,
}

impl Enlace {
    /// **O relay de quem hospeda** (plano de alcance, onda 3, parte H): o
    /// direto não abriu e nenhuma segunda chamada foi atendida ainda; quem liga
    /// chama de novo pelo ponto — **também sem relay próprio** —, e o
    /// anfitrião que tem relay aloca no dele e responde com o endereço numa
    /// linha `RELAY`, que o ponto novo repassa no `AQUI`.
    ///
    /// `None` quando o ponto não atende ou o `AQUI` vem sem `RELAY` (o ponto
    /// antigo, ou o anfitrião sem relay): nada a discar, e a ligação segue para
    /// a falha de antes, com uma ida e volta ao ponto a mais.
    pub(super) async fn tentar_pelo_relay_de_quem_hospeda(
        pelo: PeloRelayDeQuemHospeda<'_>,
        numerar: &(dyn Fn(Vec<Candidato>) -> Vec<(Candidato, u8)> + Send + Sync),
        bilhete: Option<seele_proto::uri::Bilhete>,
        chave: SigningKey,
        pins: Arc<dyn PinStore>,
        tocou: mpsc::UnboundedSender<(u8, u16)>,
        prazo_da_discagem: Duration,
    ) -> Option<Result<(Self, String), ConnectError>> {
        let atendida = match pelo
            .chamada
            .chamar_de_novo(pelo.ponta.ponta(), crate::encontro::PRAZO_DA_CHAMADA)
            .await
        {
            Ok(atendida) => atendida,
            Err(falha) => {
                tracing::info!(
                    ?falha,
                    "o ponto não atendeu a chamada do relay de quem hospeda"
                );
                return None;
            }
        };
        if atendida.relays.is_empty() {
            tracing::info!(
                "o AQUI da segunda chamada veio sem o relay de quem hospeda (ponto antigo, \
                 ou anfitrião sem relay)"
            );
            return None;
        }
        tracing::info!("degrau 5: discando pelo relay de quem hospeda");
        let resultado = Self::discar_o_lote(
            pelo.ponta,
            numerar(destinos_da_chamada(pelo.modelo, &atendida)),
            Some(PeloChama {
                credencial: atendida.credencial.clone(),
                espera_checagem_ipv6: false,
                relays: Vec::new(),
            }),
            bilhete,
            chave,
            pins,
            tocou,
            prazo_da_discagem,
        )
        .await;
        anotar_o_relay_de_quem_hospeda(&resultado, &atendida);
        Some(resultado.map_err(|erro| match erro {
            ConnectError::SemResposta => ConnectError::NatNaoAbriu,
            outro => outro,
        }))
    }
}
