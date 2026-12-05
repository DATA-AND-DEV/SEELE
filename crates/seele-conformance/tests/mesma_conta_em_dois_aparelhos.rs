//! **Um lugar na chamada**: a mesma conta em vários aparelhos no mesmo
//! servidor, e a chamada num aparelho só — como no Discord.
//!
//! # O que a 2.0.5 fazia (medido em `medida_da_mesma_conta.rs`)
//!
//! - As duas conexões da mesma chave ficavam, e eram a mesma pessoa. Até aí,
//!   certo.
//! - Entrar na voz pelo aparelho B, com o A nela, tirava o A **calado**: o A
//!   continuava se desenhando na sala, sem ouvir nem ser ouvido
//!   (`not_a_member`), sem aviso nenhum.
//! - Fechar o B tirava a pessoa da lista de todo mundo (`PersonGone`) com o A
//!   ainda conectado.
//! - As duas conexões publicavam o `PersonState` da mesma pessoa, e a fala e
//!   o mudo dela piscavam para quem estava na sala.
//!
//! # O que este arquivo exige
//!
//! Vários aparelhos ao mesmo tempo, uma pessoa só para os outros, até o
//! último sair. Na voz, um aparelho só: entrar pelo B tira o A da sala (o A
//! continua no servidor e fica sabendo), os outros veem a pessoa no mesmo
//! lugar, sem sair nem aparecer duas vezes, e o aparelho fora da chamada
//! fica sabendo onde ela está para perguntar antes de entrar.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "num teste, o pânico é o relatório"
)]

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use ed25519_dalek::SigningKey;
use seele_core::enlace::{Aviso, Destino, Enlace};
use seele_core::{Link, MemoryPinStore, PinStore, Room};
use seele_proto::control::ServerMessage;
use seele_proto::ids::{ChannelId, ClientMessageId, PersonId, Ssrc, VoiceRoomId};
use seele_proto::MediaHeader;
use seele_server::persistence::Location;
use seele_server::{Daemon, ServerConfig};

mod vaga;

const SALA: VoiceRoomId = VoiceRoomId(1);

async fn servidor() -> Result<(SocketAddr, Arc<Daemon>)> {
    let daemon = Arc::new(
        Daemon::bind(ServerConfig {
            name: "Casa".into(),
            listen: SocketAddr::from(([127, 0, 0, 1], 0)),
            database: Location::Memory,
            ..ServerConfig::default()
        })
        .await?,
    );
    let endereco = daemon.local_addr()?;
    let servindo = Arc::clone(&daemon);
    tokio::spawn(async move {
        let _ = servindo.run().await;
    });
    Ok((endereco, daemon))
}

async fn conectar(endereco: SocketAddr, semente: u8, apelido: &str) -> Result<Enlace> {
    Ok(Enlace::conectar(
        Destino {
            servidor: endereco,
            nome_tls: "localhost".into(),
            chave_do_pin: endereco.to_string(),
            apelido: apelido.to_owned(),
            segredo: None,
            esperada: None,
            o_pino_prova_o_servidor: true,
            aceito: None,
        },
        SigningKey::from_bytes(&[semente; 32]),
        Arc::new(MemoryPinStore::new()) as Arc<dyn PinStore>,
    )
    .await?)
}

/// Um aparelho: o enlace e a sala que a casca dele desenharia.
struct Aparelho {
    enlace: Enlace,
    sala: Room,
}

impl Aparelho {
    async fn novo(endereco: SocketAddr, semente: u8, apelido: &str) -> Result<Self> {
        let enlace = conectar(endereco, semente, apelido).await?;
        let mut sala = Room::new();
        sala.adopt(enlace.sessao(), apelido);
        Ok(Self { enlace, sala })
    }

    fn pessoa(&self) -> PersonId {
        self.enlace.sessao().person
    }

    /// Aplica o que chegar por `por`, e devolve as mensagens.
    async fn absorver(&mut self, por: Duration) -> Vec<ServerMessage> {
        let mut vistas = Vec::new();
        let fim = tokio::time::Instant::now() + por;
        while tokio::time::Instant::now() < fim {
            if let Ok(Aviso::Mensagem(mensagem)) =
                tokio::time::timeout(Duration::from_millis(50), self.enlace.proximo()).await
            {
                self.sala.apply(&mensagem);
                vistas.push((*mensagem).clone());
            }
        }
        vistas
    }

    async fn entrar(&mut self, sala: VoiceRoomId) -> Result<()> {
        self.enlace.entrar_na_voice_room(sala, None).await?;
        self.sala.enter_voice_room(sala);
        Ok(())
    }
}

fn datagrama(ssrc: Ssrc, seq: u16) -> Vec<u8> {
    let header = MediaHeader {
        ssrc: ssrc.get(),
        seq,
        timestamp: u32::from(seq) * 960,
    };
    let mut bytes = vec![0_u8; seele_proto::MAX_DATAGRAM_LEN];
    let tamanho = header
        .encode_datagram(b"um lugar na chamada", &mut bytes)
        .expect("um datagrama bem-formado");
    bytes.truncate(tamanho);
    bytes
}

/// A voz de `de` chega a `para`? Três datagramas, e basta um.
async fn ouve(de: &Aparelho, para: &Aparelho, primeiro_seq: u16) -> bool {
    let canal = para.enlace.media();
    let vozes: Vec<Vec<u8>> = (0..3)
        .map(|i| datagrama(de.enlace.sessao().ssrc, primeiro_seq + i))
        .collect();
    for voz in &vozes {
        let _ = de.enlace.media().send(voz.clone());
    }
    let fim = tokio::time::Instant::now() + Duration::from_millis(1500);
    loop {
        let falta = fim.saturating_duration_since(tokio::time::Instant::now());
        if falta.is_zero() {
            return false;
        }
        match tokio::time::timeout(falta, canal.next()).await {
            Ok(Ok(bytes)) if vozes.contains(&bytes) => return true,
            Ok(Ok(_)) => {}
            _ => return false,
        }
    }
}

async fn esperar_sentados(daemon: &Daemon, quantos: usize) {
    let fim = tokio::time::Instant::now() + Duration::from_secs(5);
    while tokio::time::Instant::now() < fim {
        if daemon.server().occupancy.lock().await.quantos(SALA) == quantos {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("a sala não chegou a {quantos} sentados em 5 s: o cenário não se montou");
}

fn chamadas_noutro_aparelho(vistas: &[ServerMessage]) -> Vec<(Option<VoiceRoomId>, String, bool)> {
    vistas
        .iter()
        .filter_map(|mensagem| match mensagem {
            ServerMessage::ChamadaNoutroAparelho {
                voice_room,
                aparelho,
                tirou_esta,
            } => Some((*voice_room, aparelho.clone(), *tirou_esta)),
            _ => None,
        })
        .collect()
}

/// A, B (a mesma chave) e Q, com A e Q na sala e B fora dela.
struct Cena {
    daemon: Arc<Daemon>,
    a: Aparelho,
    b: Aparelho,
    q: Aparelho,
    vistas_de_b_ao_chegar: Vec<ServerMessage>,
}

async fn a_e_q_na_sala_e_b_chega(sementes: (u8, u8)) -> Result<Cena> {
    let (endereco, daemon) = servidor().await?;
    let mut a = Aparelho::novo(endereco, sementes.0, "eu").await?;
    let mut q = Aparelho::novo(endereco, sementes.1, "q").await?;
    a.entrar(SALA).await?;
    q.entrar(SALA).await?;
    esperar_sentados(&daemon, 2).await;
    a.absorver(Duration::from_millis(300)).await;
    q.absorver(Duration::from_millis(300)).await;
    assert!(
        ouve(&a, &q, 10).await && ouve(&q, &a, 20).await,
        "A e Q, sentadas na sala, não se ouviam antes de B chegar: o teste não \
         chegou a medir a troca de aparelho"
    );

    let mut b = Aparelho::novo(endereco, sementes.0, "eu").await?;
    let vistas_de_b_ao_chegar = b.absorver(Duration::from_millis(500)).await;
    a.absorver(Duration::from_millis(200)).await;
    q.absorver(Duration::from_millis(200)).await;
    assert_eq!(b.pessoa(), a.pessoa(), "a mesma chave virou duas pessoas");
    Ok(Cena {
        daemon,
        a,
        b,
        q,
        vistas_de_b_ao_chegar,
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn a_mesma_conta_em_dois_aparelhos_e_uma_pessoa_ate_o_ultimo_sair() -> Result<()> {
    let _vaga = vaga::minha();
    let (endereco, daemon) = servidor().await?;
    let mut a = Aparelho::novo(endereco, 61, "eu").await?;
    let mut q = Aparelho::novo(endereco, 62, "q").await?;
    a.absorver(Duration::from_millis(300)).await;
    q.absorver(Duration::from_millis(300)).await;

    let mut b = Aparelho::novo(endereco, 61, "eu").await?;
    b.absorver(Duration::from_millis(300)).await;
    let vistas_q = q.absorver(Duration::from_millis(400)).await;
    a.absorver(Duration::from_millis(200)).await;
    let eu = a.pessoa();
    assert_eq!(b.pessoa(), eu, "a mesma chave virou duas pessoas");
    assert_eq!(
        a.enlace.estado(),
        Link::Online,
        "o segundo aparelho derrubou o primeiro"
    );
    assert!(
        !vistas_q
            .iter()
            .any(|m| matches!(m, ServerMessage::PersonPresent { profile, .. } if profile.id == eu)),
        "o segundo aparelho foi anunciado como chegada nova: a lista de Q piscaria"
    );
    assert_eq!(
        q.sala.presentes.iter().filter(|p| **p == eu).count(),
        1,
        "a mesma conta aparece duas vezes na lista de Q"
    );

    // O texto chega aos dois aparelhos.
    q.enlace
        .dizer(ChannelId(1), "oi".into(), None, ClientMessageId(1))
        .await?;
    let chegou = |vistas: &[ServerMessage]| {
        vistas
            .iter()
            .any(|m| matches!(m, ServerMessage::MessageReceived { .. }))
    };
    assert!(
        chegou(&a.absorver(Duration::from_millis(500)).await),
        "o texto não chegou a A"
    );
    assert!(
        chegou(&b.absorver(Duration::from_millis(300)).await),
        "o texto não chegou a B"
    );

    // B fecha. A continua, e a pessoa continua na lista de todo mundo.
    b.enlace.sair().await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    let vistas_q = q.absorver(Duration::from_millis(500)).await;
    assert!(
        !vistas_q
            .iter()
            .any(|m| matches!(m, ServerMessage::PersonGone { person } if *person == eu)),
        "fechar um aparelho tirou a pessoa da lista de Q, com o outro ainda conectado"
    );
    assert!(q.sala.presentes.contains(&eu));
    assert!(daemon.server().presentes.lock().await.esta_presente(eu));

    // A fecha: agora sim, a pessoa sai.
    a.enlace.sair().await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    let vistas_q = q.absorver(Duration::from_millis(500)).await;
    assert!(
        vistas_q
            .iter()
            .any(|m| matches!(m, ServerMessage::PersonGone { person } if *person == eu)),
        "o último aparelho saiu e a pessoa ficou na lista de Q"
    );
    assert!(!q.sala.presentes.contains(&eu));
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn quem_chega_por_outro_aparelho_sabe_que_a_conta_esta_na_chamada() -> Result<()> {
    let _vaga = vaga::minha();
    let cena = a_e_q_na_sala_e_b_chega((63, 64)).await?;
    let ditas = chamadas_noutro_aparelho(&cena.vistas_de_b_ao_chegar);
    assert_eq!(
        ditas.first().map(|(sala, _, tirou)| (*sala, *tirou)),
        Some((Some(SALA), false)),
        "B chegou com a conta na chamada pelo A e não ficou sabendo: entrar por B \
         tiraria A sem perguntar ({ditas:?})"
    );
    let chamada = cena
        .b
        .sala
        .chamada_noutro_aparelho
        .clone()
        .expect("o retrato de B diz onde está a chamada da conta");
    assert_eq!(chamada.voice_room, SALA);
    assert!(
        chamada.aparelho.starts_with("app"),
        "o nome do aparelho de A: {:?}",
        chamada.aparelho
    );
    // E B não se desenha sentado: a chamada não é dele.
    assert_eq!(cena.b.sala.current_voice_room, None);
    // A, que está na chamada, não recebeu pergunta nenhuma.
    assert_eq!(cena.a.sala.chamada_noutro_aparelho, None);
    let _ = cena.daemon;
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn entrar_por_outro_aparelho_tira_o_primeiro_da_chamada_e_ele_fica_sabendo() -> Result<()> {
    let _vaga = vaga::minha();
    let Cena {
        daemon,
        mut a,
        mut b,
        mut q,
        ..
    } = a_e_q_na_sala_e_b_chega((65, 66)).await?;
    let eu = a.pessoa();

    b.entrar(SALA).await?;
    tokio::time::sleep(Duration::from_millis(400)).await;
    let vistas_a = a.absorver(Duration::from_millis(600)).await;
    let vistas_q = q.absorver(Duration::from_millis(400)).await;
    b.absorver(Duration::from_millis(300)).await;

    // A foi tirado, ficou sabendo, e continua no servidor.
    let ditas = chamadas_noutro_aparelho(&vistas_a);
    assert!(
        ditas
            .iter()
            .any(|(sala, _, tirou)| *sala == Some(SALA) && *tirou),
        "A foi tirado da chamada sem aviso nenhum ({ditas:?})"
    );
    assert_eq!(
        a.sala.current_voice_room, None,
        "A continua se desenhando na sala de onde o servidor o tirou"
    );
    assert_eq!(
        a.sala.chamada_tirada,
        Some(SALA),
        "A não tem o «Voltar para cá»"
    );
    assert_eq!(
        a.enlace.estado(),
        Link::Online,
        "tirar da chamada derrubou o aparelho"
    );

    // A voz é de B agora, e só de B.
    assert!(ouve(&q, &b, 100).await, "B entrou na chamada e não ouve Q");
    assert!(
        ouve(&b, &q, 200).await,
        "B entrou na chamada e Q não o ouve"
    );
    assert!(
        !ouve(&q, &a, 300).await,
        "A continua ouvindo a chamada que passou para B"
    );
    assert!(
        !ouve(&a, &q, 400).await,
        "a voz de A ainda chega a Q: eco e dupla contagem"
    );

    // Para Q, a mesma pessoa no mesmo lugar: sem sair, sem duplicar.
    assert_eq!(daemon.server().occupancy.lock().await.quantos(SALA), 2);
    assert!(
        !vistas_q.iter().any(|m| matches!(
            m,
            ServerMessage::PersonLeft { person, .. } | ServerMessage::PersonGone { person }
                if *person == eu
        )),
        "Q viu a pessoa sair da sala na troca de aparelho: um salto na tela"
    );
    assert_eq!(
        q.sala
            .seats
            .get(&SALA)
            .map(|gente| gente.iter().filter(|p| **p == eu).count()),
        Some(1),
        "a conta aparece sentada duas vezes para Q"
    );
    assert!(
        chamadas_noutro_aparelho(&vistas_q).is_empty(),
        "Q recebeu o aviso que é só da conta"
    );

    // B, agora na chamada, não pergunta mais nada.
    assert_eq!(b.sala.chamada_noutro_aparelho, None);
    assert_eq!(b.sala.current_voice_room, Some(SALA));
    // E A sabe onde a chamada está, para o «Voltar para cá» perguntar de novo.
    assert_eq!(
        a.sala
            .chamada_noutro_aparelho
            .as_ref()
            .map(|c| c.voice_room),
        Some(SALA)
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn sair_da_chamada_avisa_os_outros_aparelhos_e_voltar_para_ca_funciona() -> Result<()> {
    let _vaga = vaga::minha();
    let Cena {
        daemon,
        mut a,
        mut b,
        mut q,
        ..
    } = a_e_q_na_sala_e_b_chega((67, 68)).await?;

    b.entrar(SALA).await?;
    tokio::time::sleep(Duration::from_millis(300)).await;
    a.absorver(Duration::from_millis(400)).await;
    b.absorver(Duration::from_millis(200)).await;
    q.absorver(Duration::from_millis(200)).await;

    // «Voltar para cá»: A entra de novo, e agora quem sai é B.
    a.entrar(SALA).await?;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let vistas_b = b.absorver(Duration::from_millis(500)).await;
    a.absorver(Duration::from_millis(200)).await;
    q.absorver(Duration::from_millis(200)).await;
    assert!(
        chamadas_noutro_aparelho(&vistas_b)
            .iter()
            .any(|(sala, _, tirou)| *sala == Some(SALA) && *tirou),
        "voltar para A não tirou B da chamada"
    );
    assert_eq!(b.sala.current_voice_room, None);
    assert_eq!(
        a.sala.chamada_tirada, None,
        "o «Voltar para cá» ficou na tela de A"
    );
    assert!(ouve(&q, &a, 500).await && ouve(&a, &q, 600).await);
    assert!(!ouve(&q, &b, 700).await);

    // A sai da chamada: B fica sabendo que a conta não está em chamada nenhuma.
    a.enlace.sair_da_voice_room().await?;
    a.sala.leave_voice_room();
    tokio::time::sleep(Duration::from_millis(300)).await;
    let vistas_b = b.absorver(Duration::from_millis(500)).await;
    assert!(
        chamadas_noutro_aparelho(&vistas_b)
            .iter()
            .any(|(sala, _, tirou)| sala.is_none() && !*tirou),
        "a conta saiu da chamada e B continua achando que ela está noutro aparelho"
    );
    assert_eq!(b.sala.chamada_noutro_aparelho, None);
    assert_eq!(daemon.server().occupancy.lock().await.quantos(SALA), 1);
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_fala_e_o_mudo_da_pessoa_saem_so_do_aparelho_da_chamada() -> Result<()> {
    let _vaga = vaga::minha();
    let Cena { b, mut q, a, .. } = a_e_q_na_sala_e_b_chega((69, 70)).await?;
    let eu = a.pessoa();

    // B, fora da chamada, liga o mudo. Quem está na chamada é A, que não
    // está mudo: Q nunca pode ver a pessoa muda.
    b.enlace.muted(true).await?;
    let vistas_q = q.absorver(Duration::from_millis(2500)).await;
    let mudos: Vec<bool> = vistas_q
        .iter()
        .filter_map(|m| match m {
            ServerMessage::PersonState(estado) if estado.person == eu => Some(estado.muted),
            _ => None,
        })
        .collect();
    assert!(
        !mudos.is_empty(),
        "Q não recebeu estado nenhum da pessoa: o teste não mediu nada"
    );
    assert!(
        !mudos.contains(&true),
        "o aparelho fora da chamada publicou o estado da pessoa, e o mudo dela \
         pisca para Q: {mudos:?}"
    );
    Ok(())
}

/// **O aparelho tirado não desfaz a chamada do outro.** Depois de tirado, A
/// pede para sair da sala (o SAIR DA SALA de uma tela velha) e depois fecha
/// o app. Nem um nem outro pode levar junto o assento ou a voz de B, que é
/// a mesma pessoa no mesmo lugar: a sala que A lembrava já não é dele.
#[tokio::test(flavor = "multi_thread")]
async fn o_aparelho_tirado_saindo_e_fechando_nao_tira_o_outro_da_chamada() -> Result<()> {
    let _vaga = vaga::minha();
    let Cena {
        daemon,
        mut a,
        mut b,
        mut q,
        ..
    } = a_e_q_na_sala_e_b_chega((71, 72)).await?;
    let eu = a.pessoa();
    b.entrar(SALA).await?;
    tokio::time::sleep(Duration::from_millis(400)).await;
    a.absorver(Duration::from_millis(400)).await;
    b.absorver(Duration::from_millis(200)).await;
    q.absorver(Duration::from_millis(200)).await;

    // A, tirado, pede para sair da sala.
    a.enlace.sair_da_voice_room().await?;
    tokio::time::sleep(Duration::from_millis(400)).await;
    let vistas_q = q.absorver(Duration::from_millis(400)).await;
    let vistas_b = b.absorver(Duration::from_millis(300)).await;
    assert_eq!(
        daemon.server().occupancy.lock().await.quantos(SALA),
        2,
        "o SAIR DA SALA do aparelho tirado levantou a conta da cadeira do outro"
    );
    assert!(
        !vistas_q.iter().any(|m| matches!(
            m,
            ServerMessage::PersonLeft { person, .. } if *person == eu
        )),
        "Q viu a conta sair da sala, com ela na chamada pelo outro aparelho"
    );
    assert!(
        !chamadas_noutro_aparelho(&vistas_b)
            .iter()
            .any(|(sala, _, _)| sala.is_none()),
        "B ouviu que a conta saiu da chamada em que ele está"
    );
    assert!(ouve(&q, &b, 700).await, "B parou de ouvir Q");
    assert!(ouve(&b, &q, 800).await, "Q parou de ouvir B");

    // E A fecha o app.
    a.enlace.sair().await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let vistas_q = q.absorver(Duration::from_millis(400)).await;
    assert_eq!(daemon.server().occupancy.lock().await.quantos(SALA), 2);
    assert!(
        !vistas_q.iter().any(|m| matches!(
            m,
            ServerMessage::PersonLeft { person, .. } | ServerMessage::PersonGone { person }
                if *person == eu
        )),
        "fechar o aparelho tirado tirou a conta da sala, ou do servidor"
    );
    assert!(ouve(&q, &b, 900).await, "fechar A cortou a voz de B");
    assert!(
        ouve(&b, &q, 1000).await,
        "fechar A cortou a voz de B para Q"
    );
    Ok(())
}

/// Escuta este aparelho por `por`: a tela anunciada na sala, e se a imagem
/// de alguma tela começou a chegar (o servidor liga sozinho a primeira tela
/// da sala para quem está nela, e assistir pede a mesma coisa).
async fn ouvir_a_tela(
    aparelho: &mut Aparelho,
    por: Duration,
) -> (Option<seele_proto::ids::ScreenId>, bool) {
    let (mut anunciada, mut abriu) = (None, false);
    let fim = tokio::time::Instant::now() + por;
    while tokio::time::Instant::now() < fim {
        match tokio::time::timeout(Duration::from_millis(50), aparelho.enlace.proximo()).await {
            Ok(Aviso::TelaAbriu { .. }) => abriu = true,
            Ok(Aviso::Mensagem(mensagem)) => {
                if let ServerMessage::ScreenShareStarted { screen, .. } = &*mensagem {
                    anunciada = Some(*screen);
                }
                aparelho.sala.apply(&mensagem);
            }
            _ => {}
        }
    }
    (anunciada, abriu)
}

/// **O aparelho tirado não assiste à tela da sala de onde saiu.** A tela de
/// uma sala é de quem está sentado nela (`WatchScreen` confere a sala da
/// conexão): a conexão tirada esquece a sala no instante da retirada, e nem
/// o servidor a liga sozinho nem um pedido de assistir que ela mande depois
/// abre imagem nenhuma. B, que está na chamada, é o controle: ele recebe.
#[tokio::test(flavor = "multi_thread")]
async fn o_aparelho_tirado_nao_assiste_a_tela_da_sala_de_onde_saiu() -> Result<()> {
    let _vaga = vaga::minha();
    let Cena {
        mut a, mut b, q, ..
    } = a_e_q_na_sala_e_b_chega((73, 74)).await?;
    b.entrar(SALA).await?;
    tokio::time::sleep(Duration::from_millis(400)).await;
    a.absorver(Duration::from_millis(300)).await;
    b.absorver(Duration::from_millis(300)).await;
    assert_eq!(
        a.sala.chamada_tirada,
        Some(SALA),
        "a cena não tirou A da chamada"
    );

    // Q compartilha a tela, com quadros-chave de mentira sempre: a imagem só
    // abre para quem assiste quando chega o primeiro.
    let (entrada, quadros) = seele_core::de_fora::canal_de_fora(640, 360);
    let alimentar = tokio::spawn(async move {
        loop {
            let _ = entrada.quadro(true, vec![0x65; 2_000]);
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    });
    q.enlace
        .compartilhar_tela(
            seele_core::PedidoDeTela::DeFora(quadros),
            seele_core::LimitesDeTela::default(),
        )
        .await?;
    let (anunciada, b_recebe) = ouvir_a_tela(&mut b, Duration::from_secs(3)).await;
    let tela = anunciada.expect("a sala não ouviu a tela de Q começar");
    let b_recebe = b_recebe || {
        b.enlace.assistir(tela, true).await?;
        ouvir_a_tela(&mut b, Duration::from_secs(2)).await.1
    };
    assert!(
        b_recebe,
        "B, na chamada, não recebeu a tela: o controle do teste não vale"
    );

    let (_, sozinha) = ouvir_a_tela(&mut a, Duration::from_millis(500)).await;
    a.enlace.assistir(tela, true).await?;
    let (_, pedida) = ouvir_a_tela(&mut a, Duration::from_millis(1500)).await;
    assert!(
        !sozinha && !pedida,
        "o aparelho tirado da chamada assiste à tela da sala de onde saiu \
         (ligada sozinha: {sozinha}; pedida: {pedida})"
    );
    alimentar.abort();
    Ok(())
}
