//! **A volta da bateria pelo relay** (parte R da onda 3 do plano de alcance).
//!
//! Uma ligação que abriu pelo relay (a Cloudflare de quem liga, ou a ponte de
//! um amigo) e cai no meio voltava pela escada de sempre — o endereço que
//! atendeu, o `CHAMA`, o IPv6 —, que é justamente a que não abria: a ligação
//! não voltava sozinha. Agora a volta faz o que a entrada fez:
//!
//! 1. tenta o caminho direto primeiro, como sempre ([`super::voltar`]);
//! 2. se ele não abre no prazo e a sessão tem uma fonte de relays
//!    ([`FonteDeRelays`], guardada na entrada por
//!    [`Enlace::guardar_a_volta_pelo_relay`]), pede credencial **nova** à fonte
//!    (a da Cloudflare é curta e pedida na hora; a da ponte de um amigo é
//!    pedida de novo ao amigo), aloca da ponta nova desta volta, chama de novo
//!    pelo ponto com o endereço no relay e disca por ele.
//!
//! Uma sessão que entrou direto e cai volta como antes, e só chega ao relay se
//! nem o direto nem o ponto a trouxerem de volta. Sem fonte, nada muda.
//!
//! O uso do relay da volta é anotado no [`Enlace`] junto do da entrada
//! ([`Enlace::uso_dos_relays`]): cada alocação tem o seu contador, e quem paga
//! o relay soma todos no teto do mês.

use super::pelo_relay::ips_do_anfitriao;
use super::*;

/// O que a sessão guarda para voltar pelo relay: dividido entre o [`Enlace`]
/// (que o escreve quando a entrada vence) e o [`Motor`] (que o lê a cada volta
/// da bateria).
#[derive(Debug, Default)]
pub(super) struct RelayDaSessao {
    /// A fonte dos relays desta ligação, a mesma da entrada. `None` é uma
    /// ligação sem relay nenhum: a volta é a de sempre.
    pub(super) fonte: Option<FonteDeRelays>,
    /// Por que relay o caminho de agora anda; `None` é direto. É por ela que a
    /// volta sabe que a sessão entrou pelo ponto, e que chamar de novo pelo
    /// ponto é o caminho de volta, qualquer que seja o escopo do endereço.
    pub(super) origem: Option<OrigemDoRelay>,
    /// Os endereços no relay de quem hospeda que a entrada discou (onda 3,
    /// parte H). Quando o endereço que venceu é um deles, a sessão entrou pelo
    /// relay do anfitrião, e a volta também chama pelo ponto.
    pub(super) do_anfitriao: Vec<SocketAddr>,
}

/// A alça dividida.
pub(super) type RelayDividido = Arc<std::sync::Mutex<RelayDaSessao>>;

impl Enlace {
    /// **Guarda para a volta da bateria** a fonte de relays desta ligação e a
    /// origem do relay por onde a entrada andou (se andou por um).
    ///
    /// Chamado uma vez, quando a corrida da entrada vence: os candidatos que
    /// perderam nunca chegam a guardar nada.
    pub(super) fn guardar_a_volta_pelo_relay(&self, fonte: Option<FonteDeRelays>) {
        let origem = self.relay_do_caminho();
        if let Ok(mut guardado) = self.relay_da_sessao.lock() {
            guardado.fonte = fonte;
            guardado.origem = origem;
        }
    }
}

/// O último degrau da volta: a fonte, a alocação, a chamada com o endereço no
/// relay e a discagem por ele.
///
/// `None` quando não há relay a tentar (a fonte não deu nenhum, nenhum alocou,
/// ou o ponto não atendeu a chamada com ele): a volta segue para a falha de
/// antes ([`ConnectError::NatNaoAbriu`]), e a bateria tenta de novo.
pub(super) async fn voltar_pelo_relay(
    ponta: &crate::transporte::PontaDaSessao,
    chamada: &crate::encontro::Chamada,
    atendida: &crate::encontro::Atendida,
    fonte: &FonteDeRelays,
    relay_da_sessao: &RelayDividido,
) -> Option<Result<(crate::transporte::Conexao, UsoDoRelay), ConnectError>> {
    let ips = ips_do_anfitriao(atendida);
    let relays = fonte
        .pedir(DestinoDoRelay {
            ips_do_anfitriao: ips.clone(),
        })
        .await;
    if relays.is_empty() {
        tracing::info!("a volta: o caminho direto não voltou, e não há relay para tentar agora");
        return None;
    }
    let mut alocada = None;
    for relay in relays {
        let origem = relay.origem.clone();
        match ponta.ponta().alocar(relay, ips.clone()).await {
            Ok(alocacao) => {
                alocada = Some(alocacao);
                break;
            }
            Err(falha) => {
                tracing::info!(?origem, %falha, "a volta: o relay não alocou; tentando o próximo");
            }
        }
    }
    let Some(alocacao) = alocada else {
        tracing::info!("a volta: nenhum relay alocou");
        return None;
    };
    tracing::info!(
        origem = ?alocacao.origem(),
        "a volta: o caminho direto não voltou; chamando de novo, agora com o endereço no relay"
    );
    let pelo_relay = match chamada
        .chamar_pelo_relay(
            ponta.ponta(),
            crate::encontro::PRAZO_DA_CHAMADA,
            alocacao.relayed(),
        )
        .await
    {
        Ok(atendida) => atendida,
        Err(falha) => {
            tracing::info!(?falha, "a volta: o ponto não atendeu a chamada com o relay");
            return None;
        }
    };
    let uso = alocacao.uso();
    // Com o relay de quem hospeda, se o `AQUI` o trouxe (onda 3, parte H).
    super::relay_no_caminho::anotar_os_do_anfitriao(relay_da_sessao, &pelo_relay.relays);
    let alvos = pelo_relay.alvos();
    let discada = crate::client::discar(
        ponta.ponta(),
        alvos,
        Some(PeloChama {
            credencial: pelo_relay.credencial,
            espera_checagem_ipv6: false,
            relays: vec![alocacao],
        }),
        PRAZO_POR_CANDIDATO,
    )
    .await;
    Some(
        discada
            .map(|conexao| (conexao, uso))
            .map_err(|erro| match erro {
                ConnectError::SemResposta => ConnectError::NatNaoAbriu,
                outro => outro,
            }),
    )
}

/// **A segunda chamada da volta, pelo relay de quem hospeda** (onda 3, parte
/// H): de novo pelo ponto, sem candidato nenhum; o anfitrião, na segunda
/// chamada da mesma tentativa, aloca no relay dele e o `AQUI` o traz. `None`
/// quando o ponto não atendeu ou o `AQUI` veio sem `RELAY` (o ponto antigo,
/// ou o anfitrião sem relay): a volta segue para a falha de antes.
pub(super) async fn voltar_pelo_relay_de_quem_hospeda(
    ponta: &crate::transporte::PontaDaSessao,
    chamada: &crate::encontro::Chamada,
    relay_da_sessao: &RelayDividido,
) -> Option<Result<crate::transporte::Conexao, ConnectError>> {
    let atendida = chamada
        .chamar_de_novo(ponta.ponta(), crate::encontro::PRAZO_DA_CHAMADA)
        .await
        .ok()?;
    if atendida.relays.is_empty() {
        tracing::info!("a volta: o AQUI da segunda chamada veio sem o relay de quem hospeda");
        return None;
    }
    tracing::info!("a volta: discando pelo relay de quem hospeda");
    super::relay_no_caminho::anotar_os_do_anfitriao(relay_da_sessao, &atendida.relays);
    Some(
        crate::client::discar(
            ponta.ponta(),
            atendida.alvos(),
            Some(PeloChama {
                credencial: atendida.credencial,
                espera_checagem_ipv6: false,
                relays: Vec::new(),
            }),
            PRAZO_POR_CANDIDATO,
        )
        .await
        .map_err(|erro| match erro {
            ConnectError::SemResposta => ConnectError::NatNaoAbriu,
            outro => outro,
        }),
    )
}

impl Motor {
    /// Depois de uma volta que deu: anota o uso do relay por onde ela entrou
    /// (para somar no teto), e a origem do relay do caminho de agora — `None`
    /// quando a volta foi direta.
    pub(super) fn anotar_o_relay_da_volta(&self, uso: Option<UsoDoRelay>) {
        if let Ok(mut guardado) = self.relay_da_sessao.lock() {
            guardado.origem = uso.as_ref().map(|uso| uso.origem().clone());
        }
        if let Some(uso) = uso {
            if let Ok(mut usados) = self.relays_usados.lock() {
                usados.push(uso);
            }
        }
    }
}
