//! **A nuvem de quem hospeda contra o SFU de teste** (plano N4): o
//! `ClienteDoSfu` que o app e o `seeled` usam fala a API do SFU de teste do
//! `seele-enlace` (que imita o Cloudflare Realtime), e dois membros `str0m` de
//! verdade publicam e ouvem por ele. Nenhuma chamada à Cloudflare real.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    missing_docs,
    unreachable_pub
)]

use std::net::SocketAddr;
use std::time::{Duration, Instant};

use seele_core::nuvem::api::{nome_de_faixa, ClienteDoSfu, ErroDoSfu, Url};
use seele_enlace::teste::config_de_rtc_cru;
use seele_enlace::teste::sfu::{candidatos_para_o_str0m, SfuDeTeste};
use str0m::change::{SdpAnswer, SdpOffer, SdpPendingOffer};
use str0m::format::Codec;
use str0m::media::{Direction, Frequency, MediaKind, MediaTime, Mid};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, Input, Output, Rtc};
use tokio::net::UdpSocket;

fn cliente(sfu: &SfuDeTeste) -> ClienteDoSfu {
    ClienteDoSfu::novo(
        Url::parse(&sfu.url()).unwrap(),
        sfu.app_id().to_owned(),
        sfu.segredo().to_owned(),
    )
}

/// Um membro: um `Rtc` do str0m num socket próprio, como o app terá.
struct Membro {
    rtc: Rtc,
    socket: UdpSocket,
    local: SocketAddr,
    conectado: bool,
    pendente: Option<SdpPendingOffer>,
    publicando: Option<Mid>,
    recebidos: usize,
    inicio: Instant,
    proximo_envio: Instant,
}

impl Membro {
    async fn novo() -> Self {
        let socket = UdpSocket::bind(SocketAddr::from(([127, 0, 0, 1], 0)))
            .await
            .unwrap();
        let local = socket.local_addr().unwrap();
        let agora = Instant::now();
        let mut rtc = config_de_rtc_cru()
            .clear_codecs()
            .enable_opus(true, false)
            .build(agora);
        rtc.add_local_candidate(Candidate::host(local, "udp").unwrap());
        Self {
            rtc,
            socket,
            local,
            conectado: false,
            pendente: None,
            publicando: None,
            recebidos: 0,
            inicio: agora,
            proximo_envio: agora,
        }
    }

    /// Uma oferta com uma faixa de voz para enviar.
    fn oferecer_a_voz(&mut self) -> (String, Mid) {
        let mut mudanca = self.rtc.sdp_api();
        let mid = mudanca.add_media(MediaKind::Audio, Direction::SendOnly, None, None, None);
        let (oferta, pendente) = mudanca.apply().unwrap();
        self.pendente = Some(pendente);
        (oferta.to_sdp_string(), mid)
    }

    fn aceitar_resposta(&mut self, resposta: &str) {
        // O SFU escreve os candidatos como a Cloudflare, que o str0m 0.24.1
        // não lê: reescritos na ordem dele.
        let resposta = SdpAnswer::from_sdp_string(&candidatos_para_o_str0m(resposta)).unwrap();
        self.rtc
            .sdp_api()
            .accept_answer(self.pendente.take().unwrap(), resposta)
            .unwrap();
    }

    fn responder(&mut self, oferta: &str) -> String {
        let oferta = SdpOffer::from_sdp_string(&candidatos_para_o_str0m(oferta)).unwrap();
        self.rtc
            .sdp_api()
            .accept_offer(oferta)
            .unwrap()
            .to_sdp_string()
    }

    /// Uma volta: o que chegou, o tempo, um quadro de voz a cada 20 ms, e o que
    /// o `Rtc` quer mandar.
    fn girar(&mut self) {
        let mut buffer = vec![0_u8; 2000];
        while let Ok((tamanho, de)) = self.socket.try_recv_from(&mut buffer) {
            if let Ok(recebido) = Receive::new(Protocol::Udp, de, self.local, &buffer[..tamanho]) {
                let _ = self
                    .rtc
                    .handle_input(Input::Receive(Instant::now(), recebido));
            }
        }
        let agora = Instant::now();
        let _ = self.rtc.handle_input(Input::Timeout(agora));
        if let (true, Some(mid)) = (self.conectado, self.publicando) {
            if agora >= self.proximo_envio {
                self.proximo_envio = agora + Duration::from_millis(20);
                if let Some(escritor) = self.rtc.writer(mid) {
                    let pt = escritor
                        .payload_params()
                        .find(|p| p.spec().codec == Codec::Opus)
                        .map(|p| p.pt());
                    if let Some(pt) = pt {
                        let decorrido = (agora - self.inicio).as_micros() as u64;
                        let tempo =
                            MediaTime::new(decorrido * 48 / 1000, Frequency::FORTY_EIGHT_KHZ);
                        let _ = escritor.write(pt, agora, tempo, vec![0xFC; 80]);
                    }
                }
            }
        }
        loop {
            match self.rtc.poll_output() {
                Ok(Output::Transmit(envio)) => {
                    let _ = self.socket.try_send_to(&envio.contents, envio.destination);
                }
                Ok(Output::Event(Event::Connected)) => self.conectado = true,
                Ok(Output::Event(Event::MediaData(_))) => self.recebidos += 1,
                Ok(Output::Event(_)) => {}
                Ok(Output::Timeout(_)) | Err(_) => break,
            }
        }
    }
}

async fn girar_ate(
    membros: &mut [&mut Membro],
    prazo: Duration,
    pronto: impl Fn(&[&mut Membro]) -> bool,
) -> bool {
    let fim = Instant::now() + prazo;
    while Instant::now() < fim {
        for membro in membros.iter_mut() {
            membro.girar();
        }
        if pronto(membros) {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
    false
}

#[tokio::test]
async fn o_cliente_prova_a_credencial_no_sfu_de_teste() {
    let sfu = SfuDeTeste::subir().await;
    cliente(&sfu).testar().await.unwrap();
    let errado = ClienteDoSfu::novo(
        Url::parse(&sfu.url()).unwrap(),
        sfu.app_id().to_owned(),
        "segredo-errado".to_owned(),
    );
    assert_eq!(errado.testar().await, Err(ErroDoSfu::SegredoRecusado));
}

#[tokio::test]
async fn a_voz_publicada_por_um_chega_a_quem_assina() {
    let sfu = SfuDeTeste::subir().await;
    let cliente = cliente(&sfu);
    let mut a = Membro::novo().await;
    let mut b = Membro::novo().await;

    // A abre a sessão com a oferta da voz, e a faixa ganha um nome aleatório
    // sem oferta nova (já foi negociada na abertura).
    let (oferta, mid_em_a) = a.oferecer_a_voz();
    let (sessao_a, resposta) = cliente.abrir_sessao(&oferta).await.unwrap();
    a.aceitar_resposta(&resposta);
    let nome = nome_de_faixa();
    let resposta = cliente
        .publicar(&sessao_a, "", &[(mid_em_a.to_string(), nome.clone())])
        .await
        .unwrap();
    assert_eq!(resposta, "");
    a.publicando = Some(mid_em_a);

    // A ordem da Cloudflare: só se assina o que já está ligado e mandando.
    assert!(
        girar_ate(&mut [&mut a], Duration::from_secs(10), |_| sfu
            .faixa_tem_pacotes(sessao_a.como_texto(), &nome))
        .await,
        "a voz de A não chegou ao SFU"
    );

    // B só ouve: abre a sessão sem oferta e assina; a Cloudflare oferece, B
    // responde pela renegociação.
    let (sessao_b, resposta) = cliente.abrir_sessao("").await.unwrap();
    assert_eq!(resposta, "");
    let assinatura = cliente
        .assinar(&sessao_b, &[(sessao_a.clone(), nome)])
        .await
        .unwrap();
    assert_eq!(assinatura.mids.len(), 1);
    let oferta = assinatura.oferta.expect("a assinatura pede renegociação");
    let resposta = b.responder(&oferta);
    cliente.renegociar(&sessao_b, &resposta).await.unwrap();

    let chegou = girar_ate(&mut [&mut a, &mut b], Duration::from_secs(10), |m| {
        m[1].recebidos >= 10
    })
    .await;
    assert!(
        chegou,
        "a voz de A não chegou a B pelo SFU (recebidos: {})",
        b.recebidos
    );
    assert!(sfu.bytes_entregues() > 0);

    // Fechar a faixa de quem publica (a moderação) é aceito.
    cliente
        .fechar(&sessao_a, &[mid_em_a.to_string()])
        .await
        .unwrap();
}

#[tokio::test]
async fn o_sfu_que_cai_vira_erro_nomeado() {
    let sfu = SfuDeTeste::subir().await;
    let cliente = cliente(&sfu);
    cliente.testar().await.unwrap();
    sfu.derrubar();
    assert_eq!(cliente.testar().await, Err(ErroDoSfu::ForaDoAr(503)));
}

/// A abre a sessão com a oferta da voz e dá nome à faixa, sem girar: ainda
/// não ligou.
async fn publicar_sem_ligar(
    cliente: &ClienteDoSfu,
    a: &mut Membro,
) -> (seele_core::nuvem::api::IdDeSessao, Mid, String) {
    let (oferta, mid) = a.oferecer_a_voz();
    let (sessao, resposta) = cliente.abrir_sessao(&oferta).await.unwrap();
    a.aceitar_resposta(&resposta);
    let nome = nome_de_faixa();
    cliente
        .publicar(&sessao, "", &[(mid.to_string(), nome.clone())])
        .await
        .unwrap();
    a.publicando = Some(mid);
    (sessao, mid, nome)
}

/// A ordem da Cloudflare (N8): assinar antes de quem publica ligar é recusado
/// e prende a sessão; `assinar_quando_houver` espera, em sessão nova, e a voz
/// chega.
#[tokio::test]
async fn assinar_antes_de_quem_publica_ligar_espera_em_sessao_nova() {
    let sfu = SfuDeTeste::subir().await;
    let cliente = cliente(&sfu);
    let mut a = Membro::novo().await;
    let mut b = Membro::novo().await;
    let (sessao_a, _, nome) = publicar_sem_ligar(&cliente, &mut a).await;

    let (presa, _) = cliente.abrir_sessao("").await.unwrap();
    let de = vec![(sessao_a.clone(), nome.clone())];
    assert_eq!(
        cliente.assinar(&presa, &de).await,
        Err(ErroDoSfu::FaixaAindaNaoExiste)
    );
    assert_eq!(
        cliente.assinar(&presa, &de).await,
        Err(ErroDoSfu::SessaoPresa)
    );

    // Enquanto A liga e começa a mandar, o cliente tenta de novo.
    let tarefa = tokio::spawn({
        let cliente = cliente.clone();
        let de = de.clone();
        async move {
            cliente
                .assinar_quando_houver(&de, Duration::from_secs(10))
                .await
        }
    });
    assert!(
        girar_ate(&mut [&mut a], Duration::from_secs(12), |_| tarefa
            .is_finished())
        .await,
        "assinar_quando_houver não voltou"
    );
    let (sessao_b, assinatura) = tarefa.await.unwrap().unwrap();
    assert_ne!(sessao_b, presa);
    let resposta = b.responder(&assinatura.oferta.expect("a assinatura pede renegociação"));
    cliente.renegociar(&sessao_b, &resposta).await.unwrap();
    assert!(
        girar_ate(&mut [&mut a, &mut b], Duration::from_secs(10), |m| {
            m[1].recebidos >= 10
        })
        .await,
        "a voz de A não chegou a B (recebidos: {})",
        b.recebidos
    );
}

/// O `tracks/close` antes de a sessão ligar é 425 na Cloudflare: o cliente
/// repete até ligar; sem ligar nunca, desiste no prazo com o erro nomeado.
#[tokio::test]
async fn fechar_antes_de_ligar_espera_a_ligacao() {
    let sfu = SfuDeTeste::subir().await;
    let cliente = cliente(&sfu);

    let mut parado = Membro::novo().await;
    let (sessao, mid, _) = publicar_sem_ligar(&cliente, &mut parado).await;
    assert_eq!(
        cliente
            .clone()
            .com_prazo(Duration::from_millis(600))
            .fechar(&sessao, &[mid.to_string()])
            .await,
        Err(ErroDoSfu::SessaoNaoLigada)
    );

    let mut a = Membro::novo().await;
    let (sessao, mid, _) = publicar_sem_ligar(&cliente, &mut a).await;
    let tarefa = tokio::spawn({
        let cliente = cliente.clone();
        async move { cliente.fechar(&sessao, &[mid.to_string()]).await }
    });
    assert!(
        girar_ate(&mut [&mut a], Duration::from_secs(8), |_| tarefa
            .is_finished())
        .await,
        "fechar não voltou"
    );
    tarefa.await.unwrap().unwrap();
}
