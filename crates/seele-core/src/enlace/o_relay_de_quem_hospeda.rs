//! **O relay de quem hospeda, do lado de quem liga, de ponta a ponta** (plano
//! de alcance, onda 3, parte H): quem liga **sem relay nenhum**, o anfitrião
//! atrás de um NAT que não o deixa entrar, e o relay do anfitrião, que chega
//! numa linha `RELAY` do `AQUI` da segunda chamada da mesma tentativa.
//!
//! O ponto de mentira faz também a parte do anfitrião que importa aqui (a do
//! produto está em `seele-server`, `alcance/encontro/relay_de_quem_hospeda.rs`,
//! com os testes dela): a primeira chamada nunca aloca; um `CHAMA` com `U`
//! novo e o mesmo endereço visto de uma chamada já atendida é a segunda
//! chamada, e o anfitrião aloca no relay dele e põe o endereço no `ATENDE`.
//! O ponto antigo descarta a linha; o novo a repassa no `AQUI`.

use std::sync::atomic::{AtomicU32, Ordering};

use seele_enlace::teste::turn::{NatDeTeste, TurnDeTeste};

use super::a_volta_da_bateria_pelo_relay::{anfitriao_que_responde, ate_reconectar};
use super::tests::destino_na_chave;
use super::*;

/// Como o ponto de mentira trata quem liga.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Rede {
    /// O NAT do anfitrião não deixa entrar ninguém: o furo do `CHAMADO` vai a
    /// um endereço morto, e o `AQUI` dá a face fechada do NAT.
    Fechada,
    /// O anfitrião está à vista: o `CHAMADO` leva o endereço de quem liga, e o
    /// `AQUI` dá o endereço do anfitrião.
    Aberta,
}

/// O que o ponto de mentira contou.
#[derive(Default)]
struct Contas {
    chamas: AtomicU32,
    alocacoes: AtomicU32,
}

/// Um ponto de mentira, com a regra do anfitrião dentro. `relays` é a fila
/// dos relays de quem hospeda (cada tentativa que aloca leva o próximo);
/// `repassa` diz se o ponto é o novo (repassa a linha `RELAY` no `AQUI`).
fn ponto_com_o_relay_do_anfitriao(
    anfitriao: crate::transporte::Ponta,
    rede: Rede,
    relays: Vec<seele_enlace::Relay>,
    repassa: bool,
) -> (seele_proto::uri::Bilhete, Arc<Contas>, Option<NatDeTeste>) {
    let socket = std::net::UdpSocket::bind("127.0.0.1:0").expect("ponto");
    socket.set_nonblocking(true).expect("não bloqueante");
    let onde = socket.local_addr().expect("endereço");
    let contas = Arc::new(Contas::default());
    let contando = Arc::clone(&contas);
    let (tx_nat, rx_nat) = std::sync::mpsc::channel();
    let anfitriao_local = anfitriao.local_addr();
    tokio::spawn(async move {
        let nat = match rede {
            Rede::Fechada => Some(NatDeTeste::montar(anfitriao_local).await),
            Rede::Aberta => None,
        };
        let _ = tx_nat.send(nat.clone());
        let morto = std::net::UdpSocket::bind("127.0.0.1:0").expect("morto");
        let face_morta = match &nat {
            Some(nat) => Some(nat.abrir_para(morto.local_addr().expect("morto")).await),
            None => None,
        };
        let publico = nat.as_ref().map_or(anfitriao_local, NatDeTeste::fora);
        let socket = tokio::net::UdpSocket::from_std(socket).expect("tokio");
        let mut fila = std::collections::VecDeque::from(relays);
        // As chamadas atendidas: o `U`, o endereço visto e o relay que levou.
        let mut atendidas: Vec<(String, SocketAddr, Option<seele_enlace::Alocacao>)> = Vec::new();
        let mut balde = [0_u8; seele_proto::encontro::TAMANHO3 + 1];
        while let Ok((lidos, de)) = socket.recv_from(&mut balde).await {
            let Some(seele_proto::encontro::Pedido3::Chama(chama)) =
                seele_proto::encontro::analisar3(balde.get(..lidos).unwrap_or_default())
            else {
                continue;
            };
            contando.chamas.fetch_add(1, Ordering::SeqCst);
            let u = chama.credencial.texto().to_owned();
            let candidatos: Vec<SocketAddr> = match face_morta {
                Some(face) => vec![face],
                None => vec![de],
            };
            let ja = atendidas.iter().find(|(visto, _, _)| *visto == u).cloned();
            let alocacao = match ja {
                // Uma repetição do mesmo `CHAMA`: a mesma resposta.
                Some((_, _, alocacao)) => alocacao,
                None => {
                    let segunda = atendidas.iter().any(|(_, visto, _)| *visto == de);
                    let alocacao = match (segunda, fila.pop_front()) {
                        (true, Some(relay)) => {
                            let alocada = anfitriao.alocar(relay, vec![de.ip()]).await.ok();
                            if alocada.is_some() {
                                contando.alocacoes.fetch_add(1, Ordering::SeqCst);
                            }
                            alocada
                        }
                        (false, Some(relay)) => {
                            fila.push_front(relay);
                            None
                        }
                        (_, None) => None,
                    };
                    atendidas.push((u.clone(), de, alocacao.clone()));
                    alocacao
                }
            };
            anfitriao.chamado_com_relays(&u, &candidatos, alocacao.iter().cloned().collect());
            let mut resposta =
                seele_proto::encontro::resposta3(&seele_proto::encontro::Resposta3::Aqui {
                    marca: chama.servidor,
                    endereco: publico,
                    dicas: Vec::new(),
                });
            if let (Some(alocacao), true) = (&alocacao, repassa) {
                resposta =
                    seele_proto::encontro::linhas::com_relays(&resposta, &[alocacao.relayed()])
                        .expect("a linha RELAY cabe no AQUI");
            }
            let _ = socket.send_to(&resposta, de).await;
        }
    });
    let nat = rx_nat.recv_timeout(Duration::from_secs(5)).expect("o NAT");
    let bilhete =
        seele_proto::uri::Bilhete::novo(onde.to_string(), "198.51.100.4:41000").expect("bilhete");
    (bilhete, contas, nat)
}

/// Quem liga **sem fonte de relays**: nem Cloudflare, nem ponte de amigo.
async fn entrar_sem_relay(
    destino: Destino,
    bilhete: seele_proto::uri::Bilhete,
) -> Result<Enlace, ConnectError> {
    let (olhos, _andamentos) = mpsc::unbounded_channel();
    tokio::time::timeout(
        Duration::from_secs(40),
        Enlace::conectar_entre_com_o_quarto(
            vec![destino],
            Some(bilhete),
            SigningKey::from_bytes(&[9; 32]),
            Arc::new(crate::tofu::MemoryPinStore::new()),
            olhos,
            None,
            None,
        ),
    )
    .await
    .expect("a chegada não terminou")
}

/// O destino que o convite dá: um endereço morto (o anfitrião não está à
/// vista por ele), e a impressão do anfitrião.
fn destino_morto(impressao: &str, chave: &str) -> (Destino, std::net::UdpSocket) {
    let morto = std::net::UdpSocket::bind("127.0.0.1:0").expect("morto");
    let mut destino = destino_na_chave(
        morto.local_addr().expect("endereço"),
        chave,
        Some(impressao),
    );
    destino.o_pino_prova_o_servidor = false;
    (destino, morto)
}

/// Sem IPv6 global para dizer: a segunda chamada pelo IPv6 não sai, e a que
/// sobra é a do relay de quem hospeda.
fn sem_ipv6(bilhete: &seele_proto::uri::Bilhete) -> impl Drop {
    let ponto: SocketAddr = bilhete.ponto.parse().expect("ponto");
    crate::encontro::costura_de_teste::anunciar_a_este_ponto(ponto, Vec::new())
}

#[tokio::test(flavor = "multi_thread")]
async fn quem_liga_sem_relay_entra_pelo_relay_do_anfitriao_com_o_direto_bloqueado() {
    let turn = TurnDeTeste::subir("ana", "segredo").await;
    let (host, impressao, sessoes) = anfitriao_que_responde().await;
    let (bilhete, contas, nat) = ponto_com_o_relay_do_anfitriao(
        host.clone(),
        Rede::Fechada,
        vec![turn.relay(OrigemDoRelay::SuaCloudflare)],
        true,
    );
    let _sem_ipv6 = sem_ipv6(&bilhete);
    let (destino, _morto) = destino_morto(&impressao, "chave-do-relay-do-anfitriao");

    let enlace = entrar_sem_relay(destino, bilhete)
        .await
        .expect("quem liga sem relay não entrou pelo relay do anfitrião");

    assert_eq!(sessoes.load(Ordering::SeqCst), 1);
    assert_eq!(
        contas.chamas.load(Ordering::SeqCst),
        2,
        "a chamada de sempre e a segunda, que fez o anfitrião alocar"
    );
    assert_eq!(contas.alocacoes.load(Ordering::SeqCst), 1);
    assert!(
        nat.expect("NAT").largados() > 0,
        "o direto foi tentado e largado"
    );
    let par = enlace.par_escolhido().expect("par");
    assert_eq!(
        par.relay, None,
        "quem liga não alocou nada: o relay é do anfitrião"
    );
    assert!(
        enlace.uso_dos_relays().is_empty(),
        "nada soma no teto de quem liga"
    );
    assert_eq!(
        enlace.relay_no_caminho(),
        Some(RelayNoCaminho::DeQuemHospeda),
        "a tela diz «pelo relay de quem hospeda»"
    );
    assert!(turn.contas.repassados.load(Ordering::Relaxed) > 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn com_o_direto_aberto_ninguem_aloca() {
    let turn = TurnDeTeste::subir("ana", "segredo").await;
    let (host, impressao, sessoes) = anfitriao_que_responde().await;
    let (bilhete, contas, _) = ponto_com_o_relay_do_anfitriao(
        host.clone(),
        Rede::Aberta,
        vec![turn.relay(OrigemDoRelay::SuaCloudflare)],
        true,
    );
    let _sem_ipv6 = sem_ipv6(&bilhete);
    let (destino, _morto) = destino_morto(&impressao, "chave-do-direto-aberto");

    let enlace = entrar_sem_relay(destino, bilhete)
        .await
        .expect("o direto não entrou");

    assert_eq!(sessoes.load(Ordering::SeqCst), 1);
    assert_eq!(contas.chamas.load(Ordering::SeqCst), 1, "uma chamada só");
    assert_eq!(contas.alocacoes.load(Ordering::SeqCst), 0);
    assert_eq!(turn.contas.allocates.load(Ordering::Relaxed), 0);
    assert_eq!(enlace.par_escolhido().expect("par").relay, None);
    assert_eq!(
        enlace.relay_no_caminho(),
        None,
        "direto: a tela não diz nada"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn com_o_ponto_antigo_e_o_nat_que_nao_abriu_de_antes() {
    let turn = TurnDeTeste::subir("ana", "segredo").await;
    let (host, impressao, sessoes) = anfitriao_que_responde().await;
    // O ponto antigo descarta a linha `RELAY` do `ATENDE`.
    let (bilhete, contas, _) = ponto_com_o_relay_do_anfitriao(
        host.clone(),
        Rede::Fechada,
        vec![turn.relay(OrigemDoRelay::SuaCloudflare)],
        false,
    );
    let _sem_ipv6 = sem_ipv6(&bilhete);
    let (destino, _morto) = destino_morto(&impressao, "chave-do-ponto-antigo");

    let resultado = entrar_sem_relay(destino, bilhete).await;

    assert_eq!(resultado.err(), Some(ConnectError::NatNaoAbriu));
    assert_eq!(sessoes.load(Ordering::SeqCst), 0);
    assert_eq!(
        contas.chamas.load(Ordering::SeqCst),
        2,
        "uma ida e volta a mais ao ponto, e a mesma falha"
    );
}

/// **A volta da bateria pelo relay de quem hospeda** (o pedido do coordenador
/// à parte R): a ligação entrou pelo relay do anfitrião, a alocação dele cai,
/// e a volta — sem relay próprio — chama de novo pelo ponto, e o anfitrião
/// aloca outra.
#[tokio::test(flavor = "multi_thread")]
async fn a_ligacao_que_entrou_pelo_relay_do_anfitriao_cai_e_volta_por_ele() {
    let primeiro = TurnDeTeste::subir("ana", "segredo").await;
    let segundo = TurnDeTeste::subir("ana", "outra-senha").await;
    let (host, impressao, sessoes) = anfitriao_que_responde().await;
    let (bilhete, contas, _) = ponto_com_o_relay_do_anfitriao(
        host.clone(),
        Rede::Fechada,
        vec![
            primeiro.relay(OrigemDoRelay::SuaCloudflare),
            segundo.relay(OrigemDoRelay::SuaCloudflare),
        ],
        true,
    );
    let _sem_ipv6 = sem_ipv6(&bilhete);
    let (destino, _morto) = destino_morto(&impressao, "chave-da-volta-pelo-anfitriao");

    let mut enlace = entrar_sem_relay(destino, bilhete)
        .await
        .expect("a entrada pelo relay do anfitrião não abriu");
    assert_eq!(contas.alocacoes.load(Ordering::SeqCst), 1);
    let chamas_na_entrada = contas.chamas.load(Ordering::SeqCst);
    let par_da_entrada = enlace.par_escolhido().expect("par").endereco;

    // **A rede cai no meio**: o relay do anfitrião some.
    drop(primeiro);
    let sessao = ate_reconectar(&mut enlace).await;

    assert_eq!(sessao.id, seele_proto::ids::SessionId(2), "uma sessão nova");
    assert_eq!(sessoes.load(Ordering::SeqCst), 2);
    assert_eq!(
        contas.alocacoes.load(Ordering::SeqCst),
        2,
        "o anfitrião alocou de novo na segunda chamada da volta"
    );
    assert!(
        contas.chamas.load(Ordering::SeqCst) >= chamas_na_entrada + 2,
        "a volta chamou pelo ponto: a de sempre e a segunda"
    );
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(enlace.estado(), Link::Online);
    assert!(segundo.contas.repassados.load(Ordering::Relaxed) > 0);
    assert!(enlace.uso_dos_relays().is_empty());
    // O relay da volta é outro endereço (o segundo TURN): a tela continua
    // sabendo que o caminho anda pelo relay de quem hospeda. O par é relido a
    // cada `Pong`.
    let mut releu = false;
    for _ in 0..40 {
        releu = enlace
            .par_escolhido()
            .is_some_and(|par| par.endereco != par_da_entrada);
        if releu {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    assert!(releu, "o par da volta (no segundo relay) não foi relido");
    let no_caminho = enlace.relay_no_caminho();
    assert_eq!(
        no_caminho,
        Some(RelayNoCaminho::DeQuemHospeda),
        "depois da volta pelo relay de outro endereço, a tela ainda diz por onde anda"
    );
}
