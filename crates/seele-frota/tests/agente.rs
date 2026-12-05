//! O agente de ponta a ponta: o HTTPS mútuo de verdade em `127.0.0.1`, o
//! registro com a ficha, as ordens e as recusas. O executor é o de mentira:
//! nenhum `systemctl` roda aqui.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    missing_docs
)]

use std::net::SocketAddr;
use std::sync::Arc;

use seele_frota::agente::executor::{ExecutorDeMentira, IMPRESSAO_DE_MENTIRA};
use seele_frota::agente::{Agente, ConfigDoAgente, Ficha};
use seele_frota::cliente_do_agente::{ClienteDoAgente, ErroDoAgente};
use seele_frota::ordens::{
    EstadoNoHost, IdDoServidor, Ordem, PhcDaSenha, PortaDoServidor, RespostaDoAgente,
};
use seele_frota::tls::Identidade;

const FICHA: [u8; 32] = [42; 32];

struct Montagem {
    endereco: SocketAddr,
    controlador: Identidade,
    executor: Arc<ExecutorDeMentira>,
    agente: Arc<Agente<ExecutorDeMentira>>,
    _pasta: tempfile::TempDir,
}

async fn montar(portas: std::ops::RangeInclusive<u16>) -> Montagem {
    let pasta = tempfile::tempdir().unwrap();
    let controlador = Identidade::gerar("controlador").unwrap();
    let executor = Arc::new(ExecutorDeMentira::novo(pasta.path().join("servidores")));
    let config = ConfigDoAgente {
        escuta: "127.0.0.1:0".parse().unwrap(),
        controlador: controlador.alfinete(),
        ficha: Ficha(FICHA),
        portas,
        pasta: pasta.path().join("agente"),
    };
    let agente = Agente::novo(config, Arc::clone(&executor)).unwrap();
    let ouvinte = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endereco = ouvinte.local_addr().unwrap();
    tokio::spawn(Arc::clone(&agente).servir(ouvinte));
    Montagem {
        endereco,
        controlador,
        executor,
        agente,
        _pasta: pasta,
    }
}

fn dono() -> String {
    "ab".repeat(32)
}

#[tokio::test]
async fn registra_cria_dorme_acorda_e_apaga() {
    let m = montar(8400..=8999).await;
    let alfinete = ClienteDoAgente::registrar(&m.controlador, m.endereco, &FICHA)
        .await
        .unwrap();
    assert_eq!(alfinete, m.agente.alfinete());
    let cliente = ClienteDoAgente::fixado(&m.controlador, m.endereco, alfinete).unwrap();

    let id = IdDoServidor::sortear().unwrap();
    let resposta = cliente
        .ordem(&Ordem::Criar {
            id: id.clone(),
            dono: dono(),
            ip_publico: "203.0.113.7".parse().unwrap(),
            anexos_teto: 5 << 30,
            rotulo: "Casa da Ana".into(),
            linha: None,
            porta: PortaDoServidor::Portao,
        })
        .await
        .unwrap();
    let RespostaDoAgente::Criado {
        porta,
        convite_de_dono,
        codigo,
        porta_aplicada,
    } = resposta
    else {
        panic!("esperava Criado, veio {resposta:?}");
    };
    assert_eq!(porta, 8400);
    assert_eq!(porta_aplicada.as_deref(), Some("portao"));
    assert!(convite_de_dono.starts_with("seele://203.0.113.7:8400/?fp="));
    assert_eq!(
        codigo,
        seele_proto::codigo_do_servidor::CodigoDoServidor::da_impressao_hex(IMPRESSAO_DE_MENTIRA)
            .map(|c| c.to_string())
    );
    // O `--proprietario` é a impressão da chave de quem pediu.
    let impressao = seele_proto::transport::key_fingerprint(&[0xab; 32]);
    assert_eq!(
        m.executor.chamadas(),
        vec![format!(
            "criar {id} 8400 {impressao} anexos={} linha=- porta=portao",
            5_u64 << 30
        )]
    );

    // O segundo servidor pega a próxima porta; repetir o id é recusado.
    let outro = IdDoServidor::sortear().unwrap();
    let criar = |id: IdDoServidor| Ordem::Criar {
        id,
        dono: dono(),
        ip_publico: "203.0.113.7".parse().unwrap(),
        anexos_teto: 5 << 30,
        rotulo: "x".into(),
        linha: None,
        porta: PortaDoServidor::Portao,
    };
    let RespostaDoAgente::Criado { porta, .. } =
        cliente.ordem(&criar(outro.clone())).await.unwrap()
    else {
        panic!()
    };
    assert_eq!(porta, 8401);
    assert_eq!(
        cliente.ordem(&criar(id.clone())).await.unwrap_err(),
        ErroDoAgente::Recusou {
            status: 409,
            erro: "servidor_ja_existe".into()
        }
    );
    let carga = cliente.carga().await.unwrap();
    assert_eq!(carga.servidores, 2);
    // O disco vem na carga, como o executor mediu.
    assert_eq!(carga.disco, seele_frota::agente::executor::DISCO_FOLGADO);

    cliente
        .ordem(&Ordem::Dormir { id: id.clone() })
        .await
        .unwrap();
    assert_eq!(
        cliente.carga().await.unwrap().servidores,
        1,
        "quem dorme não conta"
    );
    let lista = cliente.servidores().await.unwrap();
    assert_eq!(
        lista.iter().find(|s| s.id == id).unwrap().estado,
        EstadoNoHost::Dormindo
    );
    cliente
        .ordem(&Ordem::Acordar { id: id.clone() })
        .await
        .unwrap();
    cliente
        .ordem(&Ordem::AplicarAparencia {
            id: id.clone(),
            ordem_do_dono: "ordem-assinada-pelo-dono".into(),
        })
        .await
        .unwrap();
    cliente
        .ordem(&Ordem::Apagar { id: id.clone() })
        .await
        .unwrap();
    // Apagar de novo é o mesmo fim; ordem para quem não existe é 404.
    cliente
        .ordem(&Ordem::Apagar { id: id.clone() })
        .await
        .unwrap();
    assert_eq!(
        cliente
            .ordem(&Ordem::Dormir { id: id.clone() })
            .await
            .unwrap_err(),
        ErroDoAgente::Recusou {
            status: 404,
            erro: "servidor_nao_existe".into()
        }
    );
    assert_eq!(cliente.servidores().await.unwrap().len(), 1);
    let chamadas = m.executor.chamadas();
    assert!(chamadas.contains(&format!("dormir {id}")));
    assert!(chamadas.contains(&format!("acordar {id}")));
    assert!(chamadas.contains(&format!("ordem-do-dono {id} aparencia")));
    assert!(chamadas.contains(&format!("apagar {id}")));
}

/// Um PHC do Argon2id padrão (o que o app calcula com o hash do `seeled`).
const PHC: &str = "$argon2id$v=19$m=19456,t=2,p=1$c2FsdGRlbWVudGlyYTEy$\
    QkFTRTY0REVNRU5USVJBUVVFVEVNMzJCWVRFU0FRVUlPSw";

#[tokio::test]
async fn a_linha_e_a_senha_chegam_ao_executor() {
    let m = montar(8400..=8999).await;
    let alfinete = ClienteDoAgente::registrar(&m.controlador, m.endereco, &FICHA)
        .await
        .unwrap();
    let cliente = ClienteDoAgente::fixado(&m.controlador, m.endereco, alfinete).unwrap();
    let criar = |linha: Option<&str>| Ordem::Criar {
        id: IdDoServidor::sortear().unwrap(),
        dono: dono(),
        ip_publico: "203.0.113.7".parse().unwrap(),
        anexos_teto: 5 << 30,
        rotulo: "x".into(),
        linha: linha.map(str::to_owned),
        porta: PortaDoServidor::Senha {
            senha_phc: PhcDaSenha::novo(PHC).unwrap(),
        },
    };
    let ordem = criar(Some("2"));
    let RespostaDoAgente::Criado { porta_aplicada, .. } = cliente.ordem(&ordem).await.unwrap()
    else {
        panic!("esperava Criado");
    };
    assert_eq!(porta_aplicada.as_deref(), Some("senha"));
    let impressao = seele_proto::transport::key_fingerprint(&[0xab; 32]);
    assert_eq!(
        m.executor.chamadas(),
        vec![format!(
            "criar {} 8400 {impressao} anexos={} linha=2 porta=senha",
            ordem.id(),
            5_u64 << 30
        )]
    );
    // Uma linha que não é linha não chega ao executor.
    assert_eq!(
        cliente.ordem(&criar(Some("../2"))).await.unwrap_err(),
        ErroDoAgente::Recusou {
            status: 400,
            erro: "linha_invalida".into()
        }
    );
    assert_eq!(m.executor.chamadas().len(), 1);
}

#[tokio::test]
async fn o_estado_sobrevive_ao_reinicio_do_agente() {
    let m = montar(8400..=8999).await;
    let alfinete = ClienteDoAgente::registrar(&m.controlador, m.endereco, &FICHA)
        .await
        .unwrap();
    let cliente = ClienteDoAgente::fixado(&m.controlador, m.endereco, alfinete).unwrap();
    let id = IdDoServidor::sortear().unwrap();
    cliente
        .ordem(&Ordem::Criar {
            id: id.clone(),
            dono: dono(),
            ip_publico: "203.0.113.7".parse().unwrap(),
            anexos_teto: 5 << 30,
            rotulo: "x".into(),
            linha: None,
            porta: PortaDoServidor::Portao,
        })
        .await
        .unwrap();
    // Outro agente na mesma pasta: mesma identidade, mesmos servidores.
    let config = ConfigDoAgente {
        escuta: "127.0.0.1:0".parse().unwrap(),
        controlador: m.controlador.alfinete(),
        ficha: Ficha(FICHA),
        portas: 8400..=8999,
        pasta: m._pasta.path().join("agente"),
    };
    let de_novo = Agente::novo(config, Arc::clone(&m.executor)).unwrap();
    assert_eq!(de_novo.alfinete(), alfinete);
    assert_eq!(de_novo.servidores().len(), 1);
}

#[tokio::test]
async fn sem_porta_livre_e_dono_torto() {
    let m = montar(8400..=8400).await;
    let alfinete = ClienteDoAgente::registrar(&m.controlador, m.endereco, &FICHA)
        .await
        .unwrap();
    let cliente = ClienteDoAgente::fixado(&m.controlador, m.endereco, alfinete).unwrap();
    let criar = |dono: String| Ordem::Criar {
        id: IdDoServidor::sortear().unwrap(),
        dono,
        ip_publico: "203.0.113.7".parse().unwrap(),
        anexos_teto: 5 << 30,
        rotulo: "x".into(),
        linha: None,
        porta: PortaDoServidor::Portao,
    };
    assert_eq!(
        cliente.ordem(&criar("xyz".into())).await.unwrap_err(),
        ErroDoAgente::Recusou {
            status: 400,
            erro: "dono_invalido".into()
        }
    );
    // Sem teto de anexos não se cria: o servidor ficaria no padrão de 1 GiB
    // sem ninguém saber.
    let mut sem_teto = criar(dono());
    if let Ordem::Criar { anexos_teto, .. } = &mut sem_teto {
        *anexos_teto = 0;
    }
    assert_eq!(
        cliente.ordem(&sem_teto).await.unwrap_err(),
        ErroDoAgente::Recusou {
            status: 400,
            erro: "anexos_teto_invalido".into()
        }
    );
    cliente.ordem(&criar(dono())).await.unwrap();
    assert_eq!(
        cliente.ordem(&criar(dono())).await.unwrap_err(),
        ErroDoAgente::Recusou {
            status: 507,
            erro: "sem_porta_livre".into()
        }
    );
    // O executor falhando: 500, e nada fica registrado.
    m.executor
        .falhar
        .store(true, std::sync::atomic::Ordering::Relaxed);
    let antes = cliente.servidores().await.unwrap().len();
    assert!(cliente.ordem(&criar(dono())).await.is_err());
    assert_eq!(cliente.servidores().await.unwrap().len(), antes);
}

#[tokio::test]
async fn so_o_controlador_entra_e_so_o_agente_responde() {
    let m = montar(8400..=8999).await;
    // Outro controlador (outro certificado): o aperto de mão não fecha.
    let intruso = Identidade::gerar("intruso").unwrap();
    assert_eq!(
        ClienteDoAgente::registrar(&intruso, m.endereco, &FICHA)
            .await
            .unwrap_err(),
        ErroDoAgente::SemConexao
    );
    // A ficha errada: a prova não bate.
    assert_eq!(
        ClienteDoAgente::registrar(&m.controlador, m.endereco, &[1; 32])
            .await
            .unwrap_err(),
        ErroDoAgente::ProvaErrada
    );
    // Fixado num alfinete que não é o deste agente: não conecta.
    let outro = Identidade::gerar("outro-agente").unwrap().alfinete();
    let cliente = ClienteDoAgente::fixado(&m.controlador, m.endereco, outro).unwrap();
    assert_eq!(cliente.carga().await.unwrap_err(), ErroDoAgente::SemConexao);
}

fn imagem_torta() -> seele_frota::ordens::BytesDaImagem {
    seele_frota::ordens::BytesDaImagem {
        sha256: "../seele.db".into(),
        tipo: "image/png".into(),
        base64: String::new(),
    }
}

fn resumo(
    nome: &str,
    icone: &[u8],
    banner: Option<&[u8]>,
) -> seele_frota::ordens::ResumoDaAparencia {
    use seele_frota::ordens::{ImagemDaAparencia, ResumoDaAparencia};
    use sha2::Digest as _;
    let descrever = |tipo: &str, bytes: &[u8]| ImagemDaAparencia {
        sha256: seele_frota::tls::hex(&sha2::Sha256::digest(bytes)),
        tipo: tipo.into(),
        bytes: bytes.len() as u64,
    };
    ResumoDaAparencia {
        nome: nome.into(),
        icone: Some(descrever("image/png", icone)),
        icone_animado: None,
        banner: banner.map(|b| descrever("image/gif", b)),
        ultima_ordem: None,
    }
}

#[tokio::test]
async fn a_aparencia_vai_na_lista_e_as_imagens_so_pelo_hash_atual() {
    let m = montar(8400..=8999).await;
    let alfinete = ClienteDoAgente::registrar(&m.controlador, m.endereco, &FICHA)
        .await
        .unwrap();
    let cliente = ClienteDoAgente::fixado(&m.controlador, m.endereco, alfinete).unwrap();
    let id = IdDoServidor::sortear().unwrap();
    cliente
        .ordem(&Ordem::Criar {
            id: id.clone(),
            dono: dono(),
            ip_publico: "203.0.113.7".parse().unwrap(),
            anexos_teto: 5 << 30,
            rotulo: "Casa".into(),
            linha: None,
            porta: PortaDoServidor::Portao,
        })
        .await
        .unwrap();
    // Antes de o seeled dizer qualquer coisa: sem aparência.
    assert_eq!(cliente.servidores().await.unwrap()[0].aparencia, None);
    let icone = b"\x89PNG icone".to_vec();
    let banner = b"GIF89a banner".to_vec();
    let r = resumo("Casa da Ana", &icone, Some(&banner));
    m.executor.definir_aparencia(
        &id,
        r.clone(),
        &[("image/png", &icone), ("image/gif", &banner)],
    );
    assert_eq!(
        cliente.servidores().await.unwrap()[0].aparencia,
        Some(r.clone())
    );
    // Os bytes, pelo hash, conferidos.
    let sha_do_banner = r.banner.as_ref().unwrap().sha256.clone();
    let (tipo, bytes) = cliente.imagem(&id, &sha_do_banner).await.unwrap();
    assert_eq!((tipo.as_str(), bytes), ("image/gif", banner.clone()));
    // Hash que não é de imagem atual, hash torto, servidor que não existe.
    let recusa = cliente.imagem(&id, &"ab".repeat(32)).await.unwrap_err();
    assert!(
        matches!(&recusa, ErroDoAgente::Recusou { status: 404, erro } if erro == "imagem_nao_encontrada"),
        "{recusa:?}"
    );
    assert_eq!(
        cliente.imagem(&id, "../../etc/passwd").await.unwrap_err(),
        ErroDoAgente::RespostaTorta,
        "o cliente nem pede um hash torto"
    );
    // E o agente não pergunta ao executor por um hash torto, nem se o
    // executor teria algo com esse nome.
    m.executor
        .aparencias
        .lock()
        .unwrap()
        .get_mut(&id)
        .unwrap()
        .1
        .insert("../seele.db".into(), imagem_torta());
    assert_eq!(m.agente.imagem(&id, "../seele.db").unwrap_err().status, 404);
    let outro = IdDoServidor::sortear().unwrap();
    let recusa = cliente.imagem(&outro, &sha_do_banner).await.unwrap_err();
    assert!(
        matches!(&recusa, ErroDoAgente::Recusou { status: 404, erro } if erro == "servidor_nao_existe"),
        "{recusa:?}"
    );
}

#[tokio::test]
async fn a_aparencia_so_e_relida_quando_o_banco_muda() {
    use std::sync::atomic::Ordering;
    let m = montar(8400..=8999).await;
    let alfinete = ClienteDoAgente::registrar(&m.controlador, m.endereco, &FICHA)
        .await
        .unwrap();
    let cliente = ClienteDoAgente::fixado(&m.controlador, m.endereco, alfinete).unwrap();
    let id = IdDoServidor::sortear().unwrap();
    cliente
        .ordem(&Ordem::Criar {
            id: id.clone(),
            dono: dono(),
            ip_publico: "203.0.113.7".parse().unwrap(),
            anexos_teto: 5 << 30,
            rotulo: "Casa".into(),
            linha: None,
            porta: PortaDoServidor::Portao,
        })
        .await
        .unwrap();
    let r = resumo("Casa", b"\x89PNG", None);
    m.executor
        .definir_aparencia(&id, r.clone(), &[("image/png", b"\x89PNG")]);
    let t0 = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1000);
    *m.executor.carimbo.lock().unwrap() = Some(t0);
    let leituras = || m.executor.leituras_da_aparencia.load(Ordering::Relaxed);
    cliente.servidores().await.unwrap();
    cliente.servidores().await.unwrap();
    cliente.servidores().await.unwrap();
    assert_eq!(leituras(), 1, "o banco não mudou: uma leitura só");
    // O banco mudou: relê, e a lista traz o novo.
    let novo = resumo("Casa Nova", b"\x89PNG", None);
    m.executor
        .definir_aparencia(&id, novo.clone(), &[("image/png", b"\x89PNG")]);
    *m.executor.carimbo.lock().unwrap() = Some(t0 + std::time::Duration::from_secs(1));
    assert_eq!(cliente.servidores().await.unwrap()[0].aparencia, Some(novo));
    assert_eq!(leituras(), 2);
}
