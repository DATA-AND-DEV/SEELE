//! O controlador de ponta a ponta: a Vultr e as contas de mentira, um agente
//! de verdade (com o executor de mentira) em `127.0.0.1`, e um relógio que o
//! teste anda. Nada fala com a Vultr de verdade.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    missing_docs
)]

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use ed25519_dalek::SigningKey;
use seele_frota::agente::executor::ExecutorDeMentira;
use seele_frota::agente::{Agente, ConfigDoAgente, Ficha};
use seele_frota::contas::{ChaveDaFrota, ClienteDasContas, EstadoNaConta};
use seele_frota::controlador::banco::Banco;
use seele_frota::controlador::planos::PlanosDaFrota;
use seele_frota::controlador::{api, ConfigDoControlador, Controlador, Recusa};
use seele_frota::segredo::Segredo;
use seele_frota::teste::{ContasDeMentira, VultrDeMentira};
use seele_frota::tls::{self, Alfinete, Identidade};
use seele_frota::vultr::ClienteDaVultr;
use seele_proto::credencial_premium::{CredencialPremium, Direitos};

const TOKEN: &str = "token-de-mentira-da-vultr";
const DIA: u64 = 24 * 60 * 60;
const T0: u64 = 1_796_342_559;

struct Mundo {
    controlador: Arc<Controlador>,
    vultr: VultrDeMentira,
    contas: ContasDeMentira,
    servico: SigningKey,
    relogio: Arc<AtomicU64>,
    alfinete_do_controlador: Alfinete,
    identidade_do_controlador: Identidade,
    pasta: tempfile::TempDir,
}

impl Mundo {
    fn agora(&self) -> u64 {
        self.relogio.load(Ordering::Relaxed)
    }

    fn andar(&self, segundos: u64) {
        self.relogio.fetch_add(segundos, Ordering::Relaxed);
    }

    fn credencial(&self, conta: [u8; 32], servidores: u8) -> String {
        CredencialPremium::nova(
            conta,
            Direitos {
                servidores_na_vps: servidores,
                chamadas_pela_vps: true,
                nomes: 2,
            },
            self.agora(),
        )
        .emitir(&self.servico)
    }

    /// Sobe um agente para a instância da Vultr `indice`, com a ficha do
    /// cloud-init dela, no ouvinte já aberto.
    async fn subir_agente(
        &self,
        indice: usize,
        ouvinte: tokio::net::TcpListener,
    ) -> Arc<ExecutorDeMentira> {
        let instancia = &self.vultr.instancias()[indice];
        let ficha = linha(&instancia.cloud_init, "SEELE_FROTA_FICHA=");
        let controlador = linha(&instancia.cloud_init, "SEELE_FROTA_CONTROLADOR=");
        assert_eq!(
            Alfinete::do_hex(&controlador),
            Some(self.alfinete_do_controlador)
        );
        let pasta = self.pasta.path().join(format!("host-{indice}"));
        let executor = Arc::new(ExecutorDeMentira::novo(pasta.join("servidores")));
        let agente = Agente::novo(
            ConfigDoAgente {
                escuta: ouvinte.local_addr().unwrap(),
                controlador: self.alfinete_do_controlador,
                ficha: Ficha(tls::de_hex::<32>(&ficha).unwrap()),
                portas: 8400..=8999,
                pasta: pasta.join("agente"),
            },
            Arc::clone(&executor),
        )
        .unwrap();
        // O relógio do mundo também no agente: o mês do tráfego anda com ele.
        let r = Arc::clone(&self.relogio);
        agente.usar_relogio(Arc::new(move || r.load(Ordering::Relaxed)));
        tokio::spawn(agente.servir(ouvinte));
        self.vultr.nascer(&instancia.id);
        executor
    }
}

fn linha(texto: &str, prefixo: &str) -> String {
    texto
        .lines()
        .find_map(|l| l.trim().strip_prefix(prefixo))
        .unwrap()
        .to_owned()
}

async fn mundo(ajustar: impl FnOnce(&mut ConfigDoControlador)) -> Mundo {
    let pasta = tempfile::tempdir().unwrap();
    let servico = SigningKey::from_bytes(&[9; 32]);
    let mut config = ConfigDoControlador::nova(servico.verifying_key().to_bytes());
    config.frota_ligada = true;
    config.url_do_pacote = "https://exemplo.invalid/seele-frota.tar.gz".into();
    config.sha256_do_pacote = "00".repeat(32);
    ajustar(&mut config);
    let vultr = VultrDeMentira::subir(TOKEN).await;
    let chave = ChaveDaFrota::da_semente([3; 32]);
    let contas = ContasDeMentira::subir(chave.publica()).await;
    let identidade = Identidade::gerar("controlador").unwrap();
    let relogio = Arc::new(AtomicU64::new(T0));
    let r = Arc::clone(&relogio);
    let controlador = Controlador::novo(
        config,
        Banco::em_memoria().unwrap(),
        identidade.clone(),
        Some(ClienteDaVultr::novo(
            vultr.url(),
            Segredo::novo(TOKEN).unwrap(),
        )),
        Some(ClienteDasContas::novo(&contas.url(), chave).unwrap()),
    )
    .com_relogio(Arc::new(move || r.load(Ordering::Relaxed)));
    Mundo {
        alfinete_do_controlador: identidade.alfinete(),
        identidade_do_controlador: identidade,
        controlador: Arc::new(controlador),
        vultr,
        contas,
        servico,
        relogio,
        pasta,
    }
}

/// A ordem de aparência como o painel a assina (ver `seele_frota::aparencia`).
fn ordem_de_aparencia(chave: &SigningKey, id: &str, nome: &str) -> serde_json::Value {
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use base64::Engine as _;
    use ed25519_dalek::Signer as _;
    use sha2::{Digest as _, Sha256};
    let resumo = |s: &str| tls::hex(&Sha256::digest(s.as_bytes()));
    let corpo = format!("{id}\n{nome}\n\n\n\n");
    let mensagem = format!(
        "SEELE-CONTA-v1\naparencia-do-servidor\nd\n{}",
        resumo(&corpo)
    );
    serde_json::json!({
        "nome": nome, "descricao": "", "imagem": null, "banner": null,
        "chave_publica": URL_SAFE_NO_PAD.encode(chave.verifying_key().as_bytes()),
        "desafio": "d",
        "assinatura": URL_SAFE_NO_PAD.encode(chave.sign(mensagem.as_bytes()).to_bytes()),
    })
}

async fn ouvinte() -> tokio::net::TcpListener {
    tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap()
}

#[tokio::test]
async fn desligada_responde_ao_estado_e_recusa_criar() {
    let m = mundo(|c| c.frota_ligada = false).await;
    let estado = m.controlador.estado().unwrap();
    assert_eq!(estado["frota_ligada"], false);
    let credencial = m.credencial([1; 32], 2);
    assert_eq!(
        m.controlador.pedir(&credencial, "x").await.unwrap_err(),
        Recusa {
            status: 403,
            codigo: "frota_desligada"
        }
    );
    // Nem o passo pede host, nem a Vultr ouviu nada.
    m.controlador.passo().await;
    assert_eq!(m.vultr.pedidos(), 0);

    // E pelo HTTP, com o cabeçalho do contrato.
    let o = ouvinte().await;
    let url = format!("http://{}", o.local_addr().unwrap());
    tokio::spawn(api::servir(Arc::clone(&m.controlador), o));
    let http = reqwest::Client::new();
    let r = http.get(format!("{url}/v1/estado")).send().await.unwrap();
    assert_eq!(r.status(), 200);
    let r = http
        .post(format!("{url}/v1/servidores"))
        .header("Authorization", format!("SEELE-Premium {credencial}"))
        .json(&serde_json::json!({"nome": "Casa"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 403);
    assert_eq!(
        r.json::<serde_json::Value>().await.unwrap()["erro"],
        "frota_desligada"
    );
}

#[tokio::test]
async fn sem_host_pede_um_registra_coloca_e_entrega_o_convite_uma_vez() {
    let m = mundo(|_| {}).await;
    let o = ouvinte().await;
    m.controlador
        .usar_porta_do_agente(o.local_addr().unwrap().port());

    let conta = [7; 32];
    let credencial = m.credencial(conta, 1);
    let pedido = m
        .controlador
        .pedir(&credencial, "Casa da Ana")
        .await
        .unwrap();
    assert_eq!(pedido.estado, EstadoNaConta::Criando);
    assert_eq!(pedido.convite_de_dono, None);
    // Um host novo foi pedido, com a etiqueta da frota, e o cloud-init não
    // leva o token.
    let instancias = m.vultr.instancias();
    assert_eq!(instancias.len(), 1);
    assert_eq!(instancias[0].regiao, "sao");
    assert_eq!(instancias[0].plano, "vhp-1c-2gb");
    assert_eq!(instancias[0].etiquetas, vec!["seele-frota".to_owned()]);
    assert!(!instancias[0].cloud_init.contains(TOKEN));
    // As contas já sabem que ele está sendo criado.
    let na_conta = m.contas.servidor(pedido.id.como_texto()).unwrap();
    assert_eq!(na_conta.gravacao["estado"], "criando");
    assert_eq!(na_conta.gravacao["conta_titular"], tls::hex(&conta));

    // Um passo antes de a máquina nascer não faz nada de mais.
    m.controlador.passo().await;
    assert_eq!(m.vultr.instancias().len(), 1, "um host pedido de cada vez");

    let executor = m.subir_agente(0, o).await;
    let relatorio = m.controlador.passo().await;
    assert!(
        relatorio.acoes.iter().any(|a| a.contains("registrado")),
        "{relatorio:?}"
    );
    assert!(
        relatorio.acoes.iter().any(|a| a.contains("no ar")),
        "{relatorio:?}"
    );
    let impressao = seele_proto::transport::key_fingerprint(&conta);
    // Sem `--planos`, o teto padrão do Premium: 5 GiB.
    assert!(
        executor.chamadas()[0].ends_with(&format!(
            "{impressao} anexos={} linha=2 porta=portao",
            5_u64 << 30
        )),
        "{:?}",
        executor.chamadas()
    );

    // O convite vem uma vez.
    let vista = m
        .controlador
        .consultar(&credencial, pedido.id.como_texto())
        .unwrap();
    assert_eq!(vista.estado, EstadoNaConta::NoAr);
    assert!(vista
        .convite_de_dono
        .unwrap()
        .starts_with("seele://127.0.0.1:8400/?fp="));
    assert!(vista.codigo.is_some());
    let de_novo = m
        .controlador
        .consultar(&credencial, pedido.id.como_texto())
        .unwrap();
    assert_eq!(de_novo.convite_de_dono, None);
    // As contas ficaram em dia: no ar, com o código e o host.
    m.controlador.passo().await;
    let na_conta = m.contas.servidor(pedido.id.como_texto()).unwrap();
    assert_eq!(na_conta.gravacao["estado"], "no_ar");
    assert_eq!(
        na_conta.gravacao["host_da_frota"],
        m.vultr.instancias()[0].id
    );
    assert_eq!(
        na_conta.gravacao["codigo_do_servidor"],
        vista.codigo.unwrap()
    );
    assert_eq!(m.contas.contagem().1, 0, "nenhuma assinatura recusada");

    // Outra conta não vê o servidor; a mesma conta não passa da cota.
    let alheia = m.credencial([8; 32], 1);
    assert_eq!(
        m.controlador
            .consultar(&alheia, pedido.id.como_texto())
            .unwrap_err()
            .codigo,
        "servidor_nao_existe"
    );
    m.andar(60);
    let credencial = m.credencial(conta, 1);
    assert_eq!(
        m.controlador
            .pedir(&credencial, "outro")
            .await
            .unwrap_err()
            .codigo,
        "sem_cota"
    );
    assert_eq!(m.controlador.listar(&credencial).unwrap().len(), 1);
}

/// Um PHC do Argon2id padrão (o que o app calcula com o hash do `seeled`).
const PHC: &str = "$argon2id$v=19$m=19456,t=2,p=1$c2FsdGRlbWVudGlyYTEy$\
    QkFTRTY0REVNRU5USVJBUVVFVEVNMzJCWVRFU0FRVUlPSw";

/// O pedido do app novo pelo HTTP: as linhas que a frota hospeda, as recusas
/// de linha e de porta, e a senha (como hash) que chega ao host e some do
/// banco do controlador quando o servidor nasce.
#[tokio::test]
async fn a_linha_e_a_senha_vao_do_pedido_ao_host_e_o_hash_some() {
    let m = mundo(|c| c.linha_do_pacote = "2".into()).await;
    let o = ouvinte().await;
    m.controlador
        .usar_porta_do_agente(o.local_addr().unwrap().port());
    let api_o = ouvinte().await;
    let url = format!("http://{}", api_o.local_addr().unwrap());
    tokio::spawn(api::servir(Arc::clone(&m.controlador), api_o));
    let http = reqwest::Client::new();

    // As linhas, sem credencial.
    let r = http.get(format!("{url}/v1/linhas")).send().await.unwrap();
    assert_eq!(r.status(), 200);
    assert_eq!(
        r.json::<serde_json::Value>().await.unwrap(),
        serde_json::json!({ "linhas": ["2"] })
    );

    let conta = [5; 32];
    let credencial = m.credencial(conta, 1);
    let pedir = |corpo: serde_json::Value| {
        http.post(format!("{url}/v1/servidores"))
            .header("Authorization", format!("SEELE-Premium {credencial}"))
            .json(&corpo)
            .send()
    };
    for (corpo, codigo) in [
        (
            serde_json::json!({"nome": "Casa", "linha": "3"}),
            "linha_indisponivel",
        ),
        (
            serde_json::json!({"nome": "Casa", "linha": "../2"}),
            "linha_indisponivel",
        ),
        (
            serde_json::json!({"nome": "Casa", "porta": {"modo": "convite"}}),
            "porta_invalida",
        ),
        (
            serde_json::json!({"nome": "Casa", "porta": {"modo": "senha", "senha_phc": "a senha"}}),
            "porta_invalida",
        ),
        (
            serde_json::json!({"nome": "Casa", "porta": {"modo": "senha"}}),
            "porta_invalida",
        ),
    ] {
        let r = pedir(corpo.clone()).await.unwrap();
        assert_eq!(r.status(), 422, "{corpo}");
        assert_eq!(
            r.json::<serde_json::Value>().await.unwrap()["erro"],
            codigo,
            "{corpo}"
        );
    }
    // Nenhuma recusa gastou a vez nem anotou servidor.
    assert!(m.controlador.listar(&credencial).unwrap().is_empty());

    let r = pedir(serde_json::json!({
        "nome": "Casa da Bia",
        "linha": "2",
        "porta": {"modo": "senha", "senha_phc": PHC},
    }))
    .await
    .unwrap();
    assert_eq!(r.status(), 202, "sem host ainda: criando");
    let id = seele_frota::ordens::IdDoServidor::novo(
        r.json::<serde_json::Value>().await.unwrap()["id"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    let guardado = m.controlador.servidor_no_banco(&id).unwrap();
    assert_eq!(guardado.linha.as_deref(), Some("2"));
    assert_eq!(guardado.porta_modo, "senha");
    assert_eq!(
        guardado.senha_phc.as_ref().map(|p| p.como_texto()),
        Some(PHC),
        "o hash espera o servidor nascer"
    );

    let executor = m.subir_agente(0, o).await;
    let relatorio = m.controlador.passo().await;
    let impressao = seele_proto::transport::key_fingerprint(&conta);
    assert_eq!(
        executor.chamadas()[0],
        format!(
            "criar {id} 8400 {impressao} anexos={} linha=2 porta=senha",
            5_u64 << 30
        )
    );
    // Um agente novo aplicou o modo: nada de aviso de agente antigo.
    assert!(
        !relatorio.acoes.iter().any(|a| a.contains("não aplicou")),
        "{relatorio:?}"
    );
    // Nasceu: o hash saiu do banco do controlador, e o modo fica anotado.
    let guardado = m.controlador.servidor_no_banco(&id).unwrap();
    assert_eq!(guardado.estado, EstadoNaConta::NoAr);
    assert_eq!(guardado.porta_modo, "senha");
    assert_eq!(guardado.senha_phc, None);
    // E não foi às contas nem a registro nenhum do passo.
    assert!(!format!("{relatorio:?}").contains("argon2"));
    let na_conta = m.contas.servidor(id.como_texto()).unwrap();
    assert!(!na_conta.gravacao.to_string().contains("argon2"));
    let vista = m
        .controlador
        .consultar(&credencial, id.como_texto())
        .unwrap();
    assert!(vista.convite_de_dono.unwrap().starts_with("seele://"));
}

#[tokio::test]
async fn com_folga_o_convite_vem_na_hora_e_sem_folga_pede_outro_host() {
    let m = mundo(|c| c.tetos.servidores_por_host = 1).await;
    let o = ouvinte().await;
    m.controlador
        .usar_porta_do_agente(o.local_addr().unwrap().port());
    // Um primeiro pedido traz o host.
    let a = m.credencial([1; 32], 2);
    let primeiro = m.controlador.pedir(&a, "a").await.unwrap();
    m.subir_agente(0, o).await;
    m.controlador.passo().await;

    // Pelo HTTP: o segundo pedido de outra conta não cabe (teto 1) e vira 202.
    let o2 = ouvinte().await;
    m.controlador
        .usar_porta_do_agente(o2.local_addr().unwrap().port());
    let api_ouvinte = ouvinte().await;
    let url = format!("http://{}", api_ouvinte.local_addr().unwrap());
    tokio::spawn(api::servir(Arc::clone(&m.controlador), api_ouvinte));
    let http = reqwest::Client::new();
    let b = m.credencial([2; 32], 1);
    let r = http
        .post(format!("{url}/v1/servidores"))
        .header("Authorization", format!("SEELE-Premium {b}"))
        .json(&serde_json::json!({"nome": "b"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 202);
    let corpo: serde_json::Value = r.json().await.unwrap();
    assert!(corpo["convite_de_dono"].is_null());
    assert_eq!(m.vultr.instancias().len(), 2, "pediu outro host");

    // O segundo host nasce; o servidor nasce nele e o convite vem pelo GET.
    m.subir_agente(1, o2).await;
    m.controlador.passo().await;
    let r = http
        .get(format!(
            "{url}/v1/servidores/{}",
            corpo["id"].as_str().unwrap()
        ))
        .header("Authorization", format!("SEELE-Premium {b}"))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let vista: serde_json::Value = r.json().await.unwrap();
    assert_eq!(vista["estado"], "no_ar");
    assert!(vista["convite_de_dono"]
        .as_str()
        .unwrap()
        .starts_with("seele://"));

    // Com o teto 1 e o primeiro host ocupado, cada pedido novo cai no host
    // de menor carga com folga — nenhum. Liberando um lugar (apagando pela
    // carência, mais abaixo em outro teste), volta a caber. Aqui basta a
    // credencial inválida e o sem direito:
    let sem = m.credencial([3; 32], 0);
    assert_eq!(
        m.controlador.pedir(&sem, "x").await.unwrap_err().codigo,
        "sem_direito"
    );
    assert_eq!(
        m.controlador
            .pedir("lixo.lixo", "x")
            .await
            .unwrap_err()
            .codigo,
        "credencial_invalida"
    );
    let outra_chave = SigningKey::from_bytes(&[1; 32]);
    let forjada = CredencialPremium::nova(
        [4; 32],
        Direitos {
            servidores_na_vps: 9,
            chamadas_pela_vps: true,
            nomes: 9,
        },
        m.agora(),
    )
    .emitir(&outra_chave);
    assert_eq!(
        m.controlador.pedir(&forjada, "x").await.unwrap_err().codigo,
        "credencial_invalida"
    );
    // O mesmo dono pedindo de novo logo em seguida: devagar.
    assert_eq!(
        m.controlador.pedir(&a, "a2").await.unwrap_err().codigo,
        "devagar"
    );
    let _ = primeiro;
}

#[tokio::test]
async fn o_teto_vem_do_plano_e_o_disco_decide_o_host() {
    const GIB: u64 = 1 << 30;
    let m = mundo(|c| {
        c.planos = PlanosDaFrota::do_texto(include_str!("../../seele-contas/planos.exemplo.toml"))
            .unwrap();
    })
    .await;
    let o = ouvinte().await;
    m.controlador
        .usar_porta_do_agente(o.local_addr().unwrap().port());
    let familia = |conta: [u8; 32]| {
        CredencialPremium::nova(
            conta,
            Direitos {
                servidores_na_vps: 1,
                chamadas_pela_vps: true,
                nomes: 3,
            },
            m.agora(),
        )
        .emitir(&m.servico)
    };

    // A Família: 10 GiB de anexos, gravados pelo agente antes da subida.
    let primeiro = m.controlador.pedir(&familia([1; 32]), "a").await.unwrap();
    let executor = m.subir_agente(0, o).await;
    m.controlador.passo().await;
    assert!(
        executor.chamadas()[0].ends_with(&format!("anexos={} linha=2 porta=portao", 10 * GIB)),
        "{:?}",
        executor.chamadas()
    );
    assert_eq!(
        m.controlador
            .consultar(&familia([1; 32]), primeiro.id.como_texto())
            .unwrap()
            .estado,
        EstadoNaConta::NoAr
    );

    // O host encolhe: 20 GiB livres para o `seele`. O comprometido é
    // 10 + 1,5 = 11,5 GiB e nada foi ocupado ainda; um Premium (6,5) mais a
    // folga (8) não cabem (11,5 + 6,5 + 8 = 26 > 20). Pede host novo, mesmo
    // com o teto de 20 servidores longe.
    executor.definir_disco(seele_frota::ordens::Disco {
        total: 22 * GIB,
        livre: 20 * GIB,
        dos_servidores: 0,
    });
    m.controlador.passo().await;
    let o2 = ouvinte().await;
    m.controlador
        .usar_porta_do_agente(o2.local_addr().unwrap().port());
    let premium = m.credencial([2; 32], 2);
    let segundo = m.controlador.pedir(&premium, "b").await.unwrap();
    assert_eq!(segundo.estado, EstadoNaConta::Criando);
    assert_eq!(m.vultr.instancias().len(), 2, "o disco pediu outro host");
    let executor2 = m.subir_agente(1, o2).await;
    m.controlador.passo().await;
    assert!(executor2.chamadas()[0].ends_with(&format!("anexos={} linha=2 porta=portao", 5 * GIB)));
    assert_eq!(executor.chamadas().len(), 1, "nada novo no host cheio");

    // Um servidor que não cabe nem num host vazio não pede host: o segundo
    // host encolhe a 10 GiB, o primeiro continua cheio, e um terceiro host do
    // mesmo plano seria igual ao vazio que já não serviu.
    m.controlador
        .consultar(&premium, segundo.id.como_texto())
        .unwrap();
    let id = segundo.id.como_texto().to_owned();
    m.contas.deixar_de_bancar(&id, m.agora());
    m.andar(15 * DIA);
    m.controlador.passo().await;
    m.andar(15 * DIA);
    m.controlador.passo().await;
    assert_eq!(
        m.contas.servidor(&id).unwrap().gravacao["estado"],
        "apagado"
    );
    executor2.definir_disco(seele_frota::ordens::Disco {
        total: 12 * GIB,
        livre: 10 * GIB,
        dos_servidores: 0,
    });
    m.controlador.passo().await;
    let antes = m.vultr.instancias().len();
    m.andar(60);
    let pedido = m
        .controlador
        .pedir(&m.credencial([3; 32], 1), "c")
        .await
        .unwrap();
    assert_eq!(pedido.estado, EstadoNaConta::Criando, "espera na fila");
    let r = m.controlador.passo().await;
    assert!(
        r.acoes
            .iter()
            .any(|a| a.contains("não cabe nem no host vazio")),
        "{r:?}"
    );
    assert_eq!(m.vultr.instancias().len(), antes, "nenhum host novo");
}

#[tokio::test]
async fn a_carencia_dorme_apaga_e_o_host_vazio_volta_para_a_vultr() {
    let m = mundo(|c| {
        c.carencia_dias = 7;
        c.dias_para_devolver = 3;
    })
    .await;
    let o = ouvinte().await;
    m.controlador
        .usar_porta_do_agente(o.local_addr().unwrap().port());
    let conta = [5; 32];
    let pedido = m
        .controlador
        .pedir(&m.credencial(conta, 1), "x")
        .await
        .unwrap();
    let executor = m.subir_agente(0, o).await;
    m.controlador.passo().await;
    let id = pedido.id.como_texto().to_owned();

    // Ninguém mais banca: antes da carência, nada; depois, dorme.
    m.contas.deixar_de_bancar(&id, m.agora());
    m.andar(6 * DIA);
    m.controlador.passo().await;
    assert!(!executor.chamadas().iter().any(|c| c.starts_with("dormir")));
    m.andar(DIA);
    let r = m.controlador.passo().await;
    assert!(
        executor.chamadas().contains(&format!("dormir {id}")),
        "{r:?}"
    );
    assert_eq!(
        m.contas.servidor(&id).unwrap().gravacao["estado"],
        "dormindo"
    );

    // Voltou a bancar: acorda.
    m.contas.voltar_a_bancar(&id);
    m.controlador.passo().await;
    assert!(executor.chamadas().contains(&format!("acordar {id}")));
    assert_eq!(m.contas.servidor(&id).unwrap().gravacao["estado"], "no_ar");

    // Parou de novo: dorme na carência e é apagado depois de outra.
    m.contas.deixar_de_bancar(&id, m.agora());
    m.andar(7 * DIA);
    m.controlador.passo().await;
    m.andar(7 * DIA);
    m.controlador.passo().await;
    assert!(executor.chamadas().contains(&format!("apagar {id}")));
    assert_eq!(
        m.contas.servidor(&id).unwrap().gravacao["estado"],
        "apagado"
    );

    // O host ficou vazio: volta para a Vultr depois de 3 dias.
    m.controlador.passo().await;
    assert_eq!(m.vultr.instancias().len(), 1);
    m.andar(3 * DIA);
    let r = m.controlador.passo().await;
    assert!(m.vultr.instancias().is_empty(), "{r:?}");
    // E a cota da conta liberou.
    m.andar(60);
    assert!(
        m.controlador.listar(&m.credencial(conta, 1)).unwrap()[0].estado == EstadoNaConta::Apagado
    );
}

#[tokio::test]
async fn a_aparencia_pendente_vai_ao_host_uma_vez() {
    let m = mundo(|_| {}).await;
    let o = ouvinte().await;
    m.controlador
        .usar_porta_do_agente(o.local_addr().unwrap().port());
    let dono = SigningKey::from_bytes(&[0x50; 32]);
    let pedido = m
        .controlador
        .pedir(&m.credencial(dono.verifying_key().to_bytes(), 1), "x")
        .await
        .unwrap();
    let executor = m.subir_agente(0, o).await;
    m.controlador.passo().await;
    let id = pedido.id.como_texto();
    let entregas = || {
        executor
            .chamadas()
            .iter()
            .filter(|c| c.starts_with("ordem-do-dono"))
            .count()
    };
    // Assinada por quem não é o dono: não vai ao host.
    let intruso = SigningKey::from_bytes(&[0x51; 32]);
    m.contas
        .pendurar_aparencia(id, ordem_de_aparencia(&intruso, id, "Tomado"));
    let r = m.controlador.passo().await;
    assert!(
        r.acoes.iter().any(|a| a.contains("aparência recusada")),
        "{r:?}"
    );
    assert_eq!(entregas(), 0);
    // Assinada pelo dono (a identidade que pediu o servidor): vai, uma vez.
    m.contas
        .pendurar_aparencia(id, ordem_de_aparencia(&dono, id, "Casa da Ana"));
    m.controlador.passo().await;
    m.controlador.passo().await;
    assert_eq!(entregas(), 1);
}

#[tokio::test]
async fn o_host_que_nao_registra_volta_e_um_intruso_nao_registra() {
    let m = mundo(|c| c.prazo_do_registro = 600).await;
    let o = ouvinte().await;
    m.controlador
        .usar_porta_do_agente(o.local_addr().unwrap().port());
    m.controlador
        .pedir(&m.credencial([1; 32], 1), "x")
        .await
        .unwrap();
    // Um agente com a ficha errada no lugar: a prova não bate.
    let instancia = m.vultr.instancias()[0].clone();
    let pasta = m.pasta.path().join("intruso");
    let intruso = Agente::novo(
        ConfigDoAgente {
            escuta: o.local_addr().unwrap(),
            controlador: m.alfinete_do_controlador,
            ficha: Ficha([0xee; 32]),
            portas: 8400..=8999,
            pasta,
        },
        Arc::new(ExecutorDeMentira::novo(m.pasta.path().join("x"))),
    )
    .unwrap();
    tokio::spawn(intruso.servir(o));
    m.vultr.nascer(&instancia.id);
    let r = m.controlador.passo().await;
    assert!(r.acoes.iter().any(|a| a.contains("não bateu")), "{r:?}");
    // Passado o prazo, o host volta para a Vultr, e o servidor que ainda
    // espera pede um host no lugar dele.
    m.andar(601);
    let r = m.controlador.passo().await;
    let agora: Vec<String> = m.vultr.instancias().into_iter().map(|i| i.id).collect();
    assert!(!agora.contains(&instancia.id), "{r:?}");
    assert_eq!(agora.len(), 1, "{r:?}");
    let _ = &m.identidade_do_controlador;
}

#[tokio::test]
async fn o_host_adotado_registra_sem_a_vultr_recebe_servidor_e_nunca_volta() {
    use seele_frota::controlador::adocao::Adocao;
    let m = mundo(|c| {
        c.carencia_dias = 7;
        c.dias_para_devolver = 3;
    })
    .await;
    let o = ouvinte().await;
    let endereco = o.local_addr().unwrap();
    let adotado = m
        .controlador
        .adotar(&Adocao {
            ip: endereco.ip(),
            porta_do_agente: endereco.port(),
            portas: 8400..=8999,
            ip_do_controlador: None,
            pacote: "/root/seele-frota-linux-x86_64.tar.gz".into(),
            sha256_do_pacote: "00".repeat(32),
        })
        .unwrap();
    assert_eq!(m.controlador.estado().unwrap()["hosts_pedidos"], 1);

    // Antes de o dono rodar o script, e muito depois do prazo de registro de
    // um host da Vultr: o adotado espera, e ninguém pergunta à Vultr.
    m.andar(2 * 60 * 60);
    m.controlador.passo().await;
    assert_eq!(m.controlador.estado().unwrap()["hosts_pedidos"], 1);
    assert_eq!(m.vultr.pedidos(), 0);

    // O agente sobe com a ficha do script, como o provisionamento faria.
    let ficha = linha(&adotado.script, "SEELE_FROTA_FICHA=");
    assert_eq!(
        Alfinete::do_hex(&linha(&adotado.script, "SEELE_FROTA_CONTROLADOR=")),
        Some(m.alfinete_do_controlador)
    );
    let pasta = m.pasta.path().join("host-do-dono");
    let executor = Arc::new(ExecutorDeMentira::novo(pasta.join("servidores")));
    let agente = Agente::novo(
        ConfigDoAgente {
            escuta: endereco,
            controlador: m.alfinete_do_controlador,
            ficha: Ficha(tls::de_hex::<32>(&ficha).unwrap()),
            portas: 8400..=8999,
            pasta: pasta.join("agente"),
        },
        Arc::clone(&executor),
    )
    .unwrap();
    tokio::spawn(agente.servir(o));
    let r = m.controlador.passo().await;
    assert!(r.acoes.iter().any(|a| a.contains("registrado")), "{r:?}");
    assert_eq!(m.controlador.estado().unwrap()["hosts"], 1);

    // Um servidor nasce nele, sem host novo pedido.
    let conta = [6; 32];
    let pedido = m
        .controlador
        .pedir(&m.credencial(conta, 1), "Casa do dono")
        .await
        .unwrap();
    assert_eq!(pedido.estado, EstadoNaConta::NoAr);
    assert!(pedido.convite_de_dono.is_some());
    assert_eq!(
        m.contas.servidor(pedido.id.como_texto()).unwrap().gravacao["host_da_frota"],
        adotado.id
    );

    // A carência apaga o servidor, o host fica vazio... e não volta.
    let id = pedido.id.como_texto().to_owned();
    m.contas.deixar_de_bancar(&id, m.agora());
    m.andar(7 * DIA);
    m.controlador.passo().await;
    m.andar(7 * DIA);
    m.controlador.passo().await;
    assert!(executor.chamadas().contains(&format!("apagar {id}")));
    m.andar(30 * DIA);
    let r = m.controlador.passo().await;
    assert_eq!(m.controlador.estado().unwrap()["hosts"], 1, "{r:?}");
    assert!(!r.acoes.iter().any(|a| a.contains("devolvido")), "{r:?}");
    assert_eq!(m.vultr.pedidos(), 0, "nenhuma conversa com a Vultr");
}

#[tokio::test]
async fn o_uso_justo_poe_o_teto_tira_para_o_beta_e_solta_na_virada_do_mes() {
    const FRANQUIA: u64 = 300_000_000_000;
    /// 2027-01-01 00:00 UTC.
    const JANEIRO: u64 = 1_798_761_600;
    let m = mundo(|c| {
        c.planos = PlanosDaFrota::do_texto(include_str!("../../seele-contas/planos.exemplo.toml"))
            .unwrap();
    })
    .await;
    let o = ouvinte().await;
    m.controlador
        .usar_porta_do_agente(o.local_addr().unwrap().port());
    // O Premium do exemplo: 300 GB por servidor por mês.
    let pedido = m
        .controlador
        .pedir(&m.credencial([7; 32], 2), "jogos")
        .await
        .unwrap();
    let executor = m.subir_agente(0, o).await;
    m.controlador.passo().await;
    let id = pedido.id.clone();
    let tetos = |e: &ExecutorDeMentira| {
        e.chamadas()
            .into_iter()
            .filter(|c| c.starts_with("tela-teto"))
            .collect::<Vec<_>>()
    };

    // Abaixo da franquia: nada.
    executor.definir_trafego(&id, FRANQUIA - 1);
    m.controlador.passo().await;
    assert!(tetos(&executor).is_empty());

    // Passou: o teto vai uma vez, e não a cada passo.
    executor.definir_trafego(&id, FRANQUIA + 1);
    let r = m.controlador.passo().await;
    assert_eq!(
        tetos(&executor),
        [format!("tela-teto {id} 720p30")],
        "{r:?}"
    );
    m.controlador.passo().await;
    assert_eq!(tetos(&executor).len(), 1);

    // O titular virou beta tester: o teto sai, e não volta enquanto ele for.
    m.contas.marcar_beta(id.como_texto(), true);
    m.controlador.passo().await;
    m.controlador.passo().await;
    assert_eq!(
        tetos(&executor),
        [
            format!("tela-teto {id} 720p30"),
            format!("tela-teto {id} livre")
        ]
    );
    m.contas.marcar_beta(id.como_texto(), false);
    m.controlador.passo().await;
    assert_eq!(tetos(&executor).len(), 3);

    // Contas fora do ar: ninguém sabe quem é beta, e nada muda.
    m.contas.fora_do_ar(true);
    executor.definir_trafego(&id, FRANQUIA + 2);
    m.controlador.passo().await;
    assert_eq!(tetos(&executor).len(), 3);
    m.contas.fora_do_ar(false);

    // O mês virou: o tráfego zera no agente e a tela volta ao livre.
    m.andar(JANEIRO - m.agora());
    let r = m.controlador.passo().await;
    assert_eq!(
        tetos(&executor).last().unwrap(),
        &format!("tela-teto {id} livre"),
        "{r:?}"
    );
    assert_eq!(tetos(&executor).len(), 4);
}

#[tokio::test]
async fn a_aparencia_real_vai_as_contas_com_as_imagens_que_faltam() {
    use seele_frota::ordens::{ImagemDaAparencia, ResumoDaAparencia};
    use sha2::Digest as _;
    let m = mundo(|_| {}).await;
    let o = ouvinte().await;
    m.controlador
        .usar_porta_do_agente(o.local_addr().unwrap().port());
    let dono = SigningKey::from_bytes(&[0x60; 32]);
    let pedido = m
        .controlador
        .pedir(&m.credencial(dono.verifying_key().to_bytes(), 1), "x")
        .await
        .unwrap();
    let executor = m.subir_agente(0, o).await;
    m.controlador.passo().await;
    let id = pedido.id.clone();
    // Sem resumo do seeled ainda: nada vai às contas.
    m.controlador.passo().await;
    assert_eq!(m.contas.aparencia_atual(id.como_texto()), None);

    let descrever = |tipo: &str, bytes: &[u8]| ImagemDaAparencia {
        sha256: tls::hex(&sha2::Sha256::digest(bytes)),
        tipo: tipo.into(),
        bytes: bytes.len() as u64,
    };
    let icone = b"\x89PNG icone".to_vec();
    let banner = b"GIF89a banner".to_vec();
    let mut resumo = ResumoDaAparencia {
        nome: "Casa da Ana".into(),
        icone: Some(descrever("image/png", &icone)),
        icone_animado: None,
        banner: Some(descrever("image/gif", &banner)),
        ultima_ordem: None,
    };
    let imagens = [
        ("image/png", icone.as_slice()),
        ("image/gif", banner.as_slice()),
    ];
    executor.definir_aparencia(&id, resumo.clone(), &imagens);
    let r = m.controlador.passo().await;
    assert!(
        r.acoes
            .iter()
            .any(|a| a.contains("aparência atual gravada")),
        "{r:?}"
    );
    let gravada = m.contas.aparencia_atual(id.como_texto()).unwrap();
    assert_eq!(gravada["nome"], "Casa da Ana");
    assert_eq!(
        m.contas.imagem(&resumo.banner.as_ref().unwrap().sha256),
        Some(banner.clone())
    );
    assert_eq!(
        m.contas.imagem(&resumo.icone.as_ref().unwrap().sha256),
        Some(icone.clone())
    );
    assert_eq!(m.contas.contagem_da_aparencia(), (1, 2));
    // O mesmo resumo: nada de novo.
    m.controlador.passo().await;
    m.controlador.passo().await;
    assert_eq!(m.contas.contagem_da_aparencia(), (1, 2));
    // Só o nome mudou: grava de novo, sem reenviar imagem nenhuma.
    resumo.nome = "Casa Nova".into();
    executor.definir_aparencia(&id, resumo.clone(), &imagens);
    m.controlador.passo().await;
    assert_eq!(m.contas.contagem_da_aparencia(), (2, 2));
    assert_eq!(
        m.contas.aparencia_atual(id.como_texto()).unwrap()["nome"],
        "Casa Nova"
    );
    // Uma imagem grande demais para o painel: o resumo vai, ela não.
    resumo.banner = Some(ImagemDaAparencia {
        sha256: "cd".repeat(32),
        tipo: "image/gif".into(),
        bytes: 5 * 1024 * 1024,
    });
    executor.definir_aparencia(&id, resumo.clone(), &imagens);
    m.controlador.passo().await;
    assert_eq!(m.contas.contagem_da_aparencia(), (3, 2));
    // As contas fora do ar: fica para o próximo passo, e vai quando voltam.
    resumo.nome = "Casa de Novo".into();
    executor.definir_aparencia(&id, resumo.clone(), &imagens);
    m.contas.fora_do_ar(true);
    m.controlador.passo().await;
    m.contas.fora_do_ar(false);
    m.controlador.passo().await;
    assert_eq!(
        m.contas.aparencia_atual(id.como_texto()).unwrap()["nome"],
        "Casa de Novo"
    );
}

/// A ordem de MODs como o painel a assina (`pedirMods`), à mão.
fn ordem_de_mods(chave: &SigningKey, id: &str, versao: &str) -> serde_json::Value {
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use base64::Engine as _;
    use ed25519_dalek::Signer as _;
    use sha2::{Digest as _, Sha256};
    let hash = "ab".repeat(32);
    let resumo = |s: &str| tls::hex(&Sha256::digest(s.as_bytes()));
    let corpo = format!("{id}\n\n1\nseele/estilo\n{versao}\n{hash}\n");
    let mensagem = format!("SEELE-CONTA-v1\nmods-do-servidor\nd\n{}", resumo(&corpo));
    serde_json::json!({
        "ligados": [{"id": "seele/estilo", "versao": versao, "hash": hash}],
        "base": "",
        "chave_publica": URL_SAFE_NO_PAD.encode(chave.verifying_key().as_bytes()),
        "desafio": "d",
        "assinatura": URL_SAFE_NO_PAD.encode(chave.sign(mensagem.as_bytes()).to_bytes()),
    })
}

/// **A ordem de MODs do painel vai ao host uma vez** (2.0.6), como
/// `InstalarMod`, só se é do titular; e o arquivo na caixa é o `-mod.ordem`
/// que o `seeled` lê.
#[tokio::test]
async fn a_ordem_de_mods_pendente_vai_ao_host_uma_vez_e_so_a_do_dono() {
    let m = mundo(|_| {}).await;
    let o = ouvinte().await;
    m.controlador
        .usar_porta_do_agente(o.local_addr().unwrap().port());
    let dono = SigningKey::from_bytes(&[0x70; 32]);
    let pedido = m
        .controlador
        .pedir(&m.credencial(dono.verifying_key().to_bytes(), 1), "x")
        .await
        .unwrap();
    let executor = m.subir_agente(0, o).await;
    m.controlador.passo().await;
    let id = pedido.id.como_texto();
    let entregas = || {
        executor
            .chamadas()
            .iter()
            .filter(|c| c.as_str() == format!("ordem-do-dono {id} mod"))
            .count()
    };
    // De outra chave: recusada aqui, e não tentada a cada passo.
    let intruso = SigningKey::from_bytes(&[0x71; 32]);
    m.contas
        .pendurar_mods(id, ordem_de_mods(&intruso, id, "5.0.1"));
    let r = m.controlador.passo().await;
    assert!(
        r.acoes.iter().any(|a| a.contains("ordem de MODs recusada")),
        "{r:?}"
    );
    let r = m.controlador.passo().await;
    assert!(
        !r.acoes.iter().any(|a| a.contains("ordem de MODs")),
        "{r:?}"
    );
    assert_eq!(entregas(), 0);
    // Do dono: vai uma vez, e a caixa tem o arquivo `-mod.ordem`.
    let ordem = ordem_de_mods(&dono, id, "5.0.1");
    m.contas.pendurar_mods(id, ordem.clone());
    let r = m.controlador.passo().await;
    assert!(
        r.acoes
            .iter()
            .any(|a| a.contains("ordem de MODs entregue ao host")),
        "{r:?}"
    );
    m.controlador.passo().await;
    assert_eq!(entregas(), 1);
    let caixa = m
        .pasta
        .path()
        .join("host-0")
        .join("servidores")
        .join(id)
        .join("ordens-do-dono");
    let arquivos: Vec<String> = std::fs::read_dir(&caixa)
        .map(|d| {
            d.filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    assert!(
        arquivos.iter().any(|n| n.ends_with("-mod.ordem")),
        "{caixa:?}: {arquivos:?}"
    );
    // Outra ordem (outra versão): vai de novo.
    m.contas
        .pendurar_mods(id, ordem_de_mods(&dono, id, "5.0.2"));
    m.controlador.passo().await;
    assert_eq!(entregas(), 2);
}

/// **O conjunto real de MODs vai às contas quando muda** (2.0.6); com umas
/// contas de antes (sem a rota), tenta de novo a cada passo.
#[tokio::test]
async fn os_mods_atuais_vao_as_contas_quando_mudam() {
    use seele_frota::ordens::{ResumoDosMods, UltimaOrdemDeMods};
    let m = mundo(|_| {}).await;
    let o = ouvinte().await;
    m.controlador
        .usar_porta_do_agente(o.local_addr().unwrap().port());
    let dono = SigningKey::from_bytes(&[0x72; 32]);
    let pedido = m
        .controlador
        .pedir(&m.credencial(dono.verifying_key().to_bytes(), 1), "x")
        .await
        .unwrap();
    let executor = m.subir_agente(0, o).await;
    m.controlador.passo().await;
    let id = pedido.id.clone();
    m.controlador.passo().await;
    assert_eq!(m.contas.mods_atuais(id.como_texto()), (None, 0));

    let mut resumo = ResumoDosMods {
        identidade: "11".repeat(32),
        ligados: vec![seele_proto::conjunto_de_mods::ModDoConjunto {
            id: "seele/estilo".into(),
            versao: "5.0.1".into(),
            hash: "ab".repeat(32),
        }],
        ultima_ordem: Some(UltimaOrdemDeMods {
            assinatura_sha256: "cd".repeat(32),
            resultado: "aplicada".into(),
            motivo: None,
            mod_id: None,
            quando: 1_796_000_000,
        }),
    };
    // Umas contas de antes: 404, e de novo no passo seguinte.
    m.contas.sem_a_rota_dos_mods(true);
    executor
        .mods
        .lock()
        .unwrap()
        .insert(id.clone(), resumo.clone());
    let r = m.controlador.passo().await;
    assert!(
        r.acoes
            .iter()
            .any(|a| a.contains("os MODs atuais não foram às contas")),
        "{r:?}"
    );
    m.contas.sem_a_rota_dos_mods(false);
    let r = m.controlador.passo().await;
    assert!(
        r.acoes
            .iter()
            .any(|a| a.contains("MODs atuais gravados nas contas")),
        "{r:?}"
    );
    let (gravado, vezes) = m.contas.mods_atuais(id.como_texto());
    assert_eq!(vezes, 1);
    let gravado = gravado.unwrap();
    assert_eq!(gravado["identidade"], "11".repeat(32));
    assert_eq!(gravado["ligados"][0]["id"], "seele/estilo");
    assert_eq!(gravado["ultima_ordem"]["resultado"], "aplicada");
    // O mesmo: nada de novo.
    m.controlador.passo().await;
    assert_eq!(m.contas.mods_atuais(id.como_texto()).1, 1);
    // Removido: vai de novo.
    resumo.ligados.clear();
    resumo.identidade = "22".repeat(32);
    executor
        .mods
        .lock()
        .unwrap()
        .insert(id.clone(), resumo.clone());
    m.controlador.passo().await;
    let (gravado, vezes) = m.contas.mods_atuais(id.como_texto());
    assert_eq!(vezes, 2);
    assert_eq!(gravado.unwrap()["ligados"], serde_json::json!([]));
    // Um resumo torto do seeled não sobe (o agente o recusa ao ler).
    assert!(
        seele_frota::agente::executor::mods_da_saida(r#"{"identidade":"x","ligados":[]}"#).is_err()
    );
}
