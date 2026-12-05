//! **A credencial do SFU** de quem hospeda: o App ID e o segredo de um app do
//! Cloudflare Realtime SFU, como ficam no arquivo, e a leitura dele.
//!
//! # O arquivo
//!
//! Um JSON pequeno. No app, é o `relay-cloudflare` da pasta de configuração,
//! que o `seele_core::relay_cloudflare` grava (a chave do relay mora ao lado);
//! no `seeled`, é o arquivo de `--nuvem <arquivo>`, **no mesmo formato** — dá
//! para copiar o do app. Os campos que contam aqui:
//!
//! ```json
//! { "sfu": { "app_id": "…", "segredo": "…" }, "aceite_nuvem": 1,
//!   "teto_gb": 500, "uso": { "mes": "2026-12", "bytes": 0 },
//!   "uso_sfu": { "mes": "2026-12", "bytes": 0 } }
//! ```
//!
//! `uso` é o que passou pelos relays TURN (o teto é um só para os dois). Campos
//! desconhecidos são preservados ([`ArquivoDaNuvem::resto`]): o `seeled` que
//! regrava o uso não apaga a chave do relay de um arquivo copiado do app.
//!
//! # O cuidado
//!
//! O mesmo da chave do relay: o arquivo é só do dono (`0o600`; um arquivo que
//! o grupo ou os outros leem é recusado em [`ler`], como o `ssh` faz com a
//! chave privada), o segredo nunca vai ao registro (o `Debug` o esconde) nem à
//! tela, e só sai daqui no cabeçalho `Authorization` da API do SFU.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::api::{ClienteDoSfu, Url};
use crate::uso::{self, SemNuvem, UsoDoMes};

/// A versão do texto do aceite da nuvem (no app, `frases.js`,
/// `FRASES_DA_NUVEM_NA_REDE.aceite`). Muda quando o texto muda de sentido, e o
/// aceite antigo deixa de valer. É outro aceite que o do relay: o que a
/// Cloudflare vê muda (a voz e a tela de todos do servidor passam por ela).
pub const VERSAO_DO_ACEITE_DA_NUVEM: u32 = 1;

/// O maior App ID aceito. O da Cloudflare tem 32 caracteres.
const TETO_DO_APP: usize = 128;

/// O maior segredo aceito. O da Cloudflare tem 64 caracteres.
const TETO_DO_SEGREDO: usize = 1024;

/// O maior arquivo que se lê (o de verdade tem poucas centenas de bytes).
const TETO_DO_ARQUIVO: u64 = 64 * 1024;

/// O App ID e o segredo de um app do SFU.
///
/// **O `Debug` não mostra nada**: um `tracing::info!(?arquivo)` escrito
/// amanhã grava «oculta» no log.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CredencialDoSfu {
    app_id: String,
    segredo: String,
}

impl std::fmt::Debug for CredencialDoSfu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CredencialDoSfu(oculta)")
    }
}

/// Por que um App ID e um segredo não servem. Nunca leva o texto recusado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CredencialRecusada {
    /// O App ID veio vazio.
    AppVazio,
    /// O App ID tem algo além de letras, algarismos, `-` e `_`, ou é longo.
    AppInvalido,
    /// O segredo veio vazio.
    SegredoVazio,
    /// O segredo tem espaço, acento ou controle no meio, ou é longo.
    SegredoInvalido,
}

impl CredencialRecusada {
    /// O nome estável da recusa, para a tela escolher a frase.
    #[must_use]
    pub fn codigo(self) -> &'static str {
        match self {
            Self::AppVazio => "app_vazio",
            Self::AppInvalido => "app_invalido",
            Self::SegredoVazio => "segredo_vazio",
            Self::SegredoInvalido => "segredo_invalido",
        }
    }
}

/// Se o texto serve de segredo (ou de token): ASCII visível, sem espaço, e
/// não longo demais.
#[must_use]
pub fn texto_de_segredo(texto: &str) -> bool {
    texto.len() <= TETO_DO_SEGREDO && texto.bytes().all(|b| b.is_ascii_graphic())
}

impl CredencialDoSfu {
    /// Confere e guarda. Espaço nas pontas sai (é o que a cópia traz junto); no
    /// meio, recusa.
    ///
    /// # Errors
    ///
    /// A recusa diz o campo e o porquê.
    pub fn nova(app_id: &str, segredo: &str) -> Result<Self, CredencialRecusada> {
        let app_id = app_id.trim();
        let segredo = segredo.trim();
        if app_id.is_empty() {
            return Err(CredencialRecusada::AppVazio);
        }
        if app_id.len() > TETO_DO_APP
            || !app_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            return Err(CredencialRecusada::AppInvalido);
        }
        if segredo.is_empty() {
            return Err(CredencialRecusada::SegredoVazio);
        }
        if !texto_de_segredo(segredo) {
            return Err(CredencialRecusada::SegredoInvalido);
        }
        Ok(Self {
            app_id: app_id.to_owned(),
            segredo: segredo.to_owned(),
        })
    }

    /// O App ID inteiro. Só para levar a credencial à conta SEELE da pessoa,
    /// cifrada de ponta a ponta (`seele_core::relay_cloudflare`); a tela e o
    /// registro usam [`Self::final_do_app`].
    #[must_use]
    pub fn app_id(&self) -> &str {
        &self.app_id
    }

    /// O segredo. Só para levar a credencial à conta SEELE da pessoa, cifrada
    /// de ponta a ponta; nunca para a tela nem para o registro.
    #[must_use]
    pub fn segredo(&self) -> &str {
        &self.segredo
    }

    /// Os quatro últimos caracteres do App ID, para a pessoa reconhecer qual
    /// app é. Nunca o App ID inteiro.
    #[must_use]
    pub fn final_do_app(&self) -> String {
        let comeco = self.app_id.len().saturating_sub(4);
        self.app_id.get(comeco..).unwrap_or_default().to_owned()
    }

    /// O cliente da API do SFU com esta credencial, na `base` dada
    /// ([`crate::api::API_DO_SFU`] no produto).
    #[must_use]
    pub fn cliente(&self, base: Url) -> ClienteDoSfu {
        ClienteDoSfu::novo(base, self.app_id.clone(), self.segredo.clone())
    }
}

/// O arquivo da nuvem, como ele é: a credencial, o aceite, o teto único e o uso
/// do mês (o do relay e o da nuvem).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ArquivoDaNuvem {
    /// O App ID e o segredo do SFU.
    pub sfu: Option<CredencialDoSfu>,
    /// A versão do texto aceito da nuvem; `None` é «não aceito».
    pub aceite_nuvem: Option<u32>,
    /// O teto do mês em GB, um só para o relay e a nuvem ([`uso::teto_gb`]).
    pub teto_gb: Option<u32>,
    /// O que passou pelos relays TURN no mês.
    pub uso: Option<UsoDoMes>,
    /// O que a nuvem entregou no mês.
    pub uso_sfu: Option<UsoDoMes>,
    /// Os campos que não são da nuvem (a chave do relay, no arquivo do app),
    /// preservados como vieram.
    #[serde(flatten)]
    pub resto: serde_json::Map<String, serde_json::Value>,
}

impl ArquivoDaNuvem {
    /// O teto do mês, em bytes.
    #[must_use]
    pub fn teto_em_bytes(&self) -> u64 {
        uso::teto_em_bytes(self.teto_gb)
    }

    /// O que conta no teto no mês: o relay **e** a nuvem.
    #[must_use]
    pub fn usados_em(&self, mes: &str) -> u64 {
        UsoDoMes::em(self.uso.as_ref(), mes)
            .saturating_add(UsoDoMes::em(self.uso_sfu.as_ref(), mes))
    }

    /// Soma o uso do SFU de um intervalo (o maior entre o estimado e o
    /// relatado) no mês de `agora`, em segundos desde 1970.
    pub fn somar_sfu_em(&mut self, estimado: u64, relatado: u64, agora: i64) {
        self.uso_sfu = Some(UsoDoMes::somar_sfu(
            self.uso_sfu.as_ref(),
            estimado,
            relatado,
            agora,
        ));
    }

    /// Por que a nuvem não vale em `agora`, ou `None` quando vale.
    #[must_use]
    pub fn motivo_sem_nuvem_em(&self, agora: i64) -> Option<SemNuvem> {
        uso::motivo_sem_nuvem(
            self.sfu.is_some(),
            self.aceite_nuvem,
            self.usados_em(&uso::mes_de(agora)),
            self.teto_em_bytes(),
        )
    }

    /// O cliente da API do SFU, se a nuvem vale em `agora`.
    ///
    /// # Errors
    ///
    /// O [`SemNuvem`] de não valer.
    pub fn cliente_do_sfu(&self, base: Url, agora: i64) -> Result<ClienteDoSfu, SemNuvem> {
        if let Some(motivo) = self.motivo_sem_nuvem_em(agora) {
            return Err(motivo);
        }
        self.sfu
            .as_ref()
            .map(|c| c.cliente(base))
            .ok_or(SemNuvem::SemCredencial)
    }

    /// Grava o arquivo inteiro: num vizinho temporário só do dono (`0o600`), e
    /// então no lugar, de uma vez.
    ///
    /// # Errors
    ///
    /// O disco não gravou; o arquivo de antes fica como estava.
    pub fn gravar(&self, caminho: &Path) -> std::io::Result<()> {
        let bytes = serde_json::to_vec(self).map_err(std::io::Error::other)?;
        let mut nome = caminho.file_name().unwrap_or_default().to_owned();
        nome.push(".novo");
        let temporario = caminho.with_file_name(nome);
        {
            use std::io::Write as _;
            let mut opcoes = std::fs::OpenOptions::new();
            opcoes.write(true).create(true).truncate(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt as _;
                opcoes.mode(0o600);
            }
            let mut arquivo = opcoes.open(&temporario)?;
            arquivo.write_all(&bytes)?;
            arquivo.sync_all()?;
        }
        std::fs::rename(&temporario, caminho)
    }
}

/// Por que o arquivo da nuvem não foi lido. Nunca leva o conteúdo.
#[derive(Debug)]
pub enum ErroDoArquivo {
    /// O arquivo não abriu (não existe, sem permissão, …).
    Ilegivel(std::io::Error),
    /// O grupo ou os outros podem lê-lo: o segredo não é só do dono.
    AbertoDemais,
    /// Não é o JSON da nuvem, ou é grande demais.
    Corrompido,
}

impl std::fmt::Display for ErroDoArquivo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Ilegivel(erro) => write!(f, "o arquivo da nuvem não abriu: {erro}"),
            Self::AbertoDemais => f.write_str(
                "o arquivo da nuvem pode ser lido por outros usuários: deixe-o só do dono (chmod 600)",
            ),
            Self::Corrompido => f.write_str("o arquivo da nuvem não é o JSON esperado"),
        }
    }
}

impl std::error::Error for ErroDoArquivo {}

/// Lê o arquivo da nuvem (o do `seeled --nuvem`, ou uma cópia do do app).
///
/// # Errors
///
/// [`ErroDoArquivo`]: não abriu, aberto demais, ou corrompido.
pub fn ler(caminho: &Path) -> Result<ArquivoDaNuvem, ErroDoArquivo> {
    let metadados = std::fs::metadata(caminho).map_err(ErroDoArquivo::Ilegivel)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        if metadados.permissions().mode() & 0o077 != 0 {
            return Err(ErroDoArquivo::AbertoDemais);
        }
    }
    if metadados.len() > TETO_DO_ARQUIVO {
        return Err(ErroDoArquivo::Corrompido);
    }
    let bytes = std::fs::read(caminho).map_err(ErroDoArquivo::Ilegivel)?;
    serde_json::from_slice(&bytes).map_err(|_| ErroDoArquivo::Corrompido)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::teste::ApiDeMentira;
    use std::path::PathBuf;

    const APP: &str = "2a95132c15732412d22c1476fa83f27a";
    const SEGREDO: &str = "66bcf64aa8907b9f9d90ac17746a77ce394c393b92b3916633dc02846e608ad4";
    const COMECO_DE_DEZEMBRO: i64 = 1_796_083_200;
    const GB: u64 = uso::BYTES_POR_GB;

    fn pasta() -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "seele-nuvem-arquivo-{:016x}",
            rand::random::<u64>()
        ));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    /// **Um arquivo novo não liga a nuvem** (plano 2.0, frente E: opcional e
    /// desligada por padrão). Vazio de tudo, ou com a chave mas sem o aceite,
    /// nada de cliente: só a chave da pessoa e o aceite dela ligam.
    #[test]
    fn um_arquivo_novo_nao_liga_a_nuvem() {
        let novo = ArquivoDaNuvem::default();
        assert_eq!(
            novo.motivo_sem_nuvem_em(COMECO_DE_DEZEMBRO),
            Some(SemNuvem::SemCredencial)
        );
        let caminho = pasta().join("relay-cloudflare.json");
        escrever(&caminho, "{}");
        let lido = ler(&caminho).unwrap();
        assert_eq!(
            lido.motivo_sem_nuvem_em(COMECO_DE_DEZEMBRO),
            Some(SemNuvem::SemCredencial)
        );
        let base = Url::parse("https://exemplo.invalid/v1/").unwrap();
        assert!(lido.cliente_do_sfu(base, COMECO_DE_DEZEMBRO).is_err());
    }

    /// Escreve um arquivo só do dono.
    fn escrever(caminho: &Path, texto: &str) {
        std::fs::write(caminho, texto).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(caminho, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
    }

    /// O arquivo como o app o grava, com a chave do relay ao lado.
    fn do_app() -> String {
        serde_json::json!({
            "chave": { "id": "0123456789abcdef", "token": "token-do-relay" },
            "aceite": 1,
            "teto_gb": 2,
            "uso": { "mes": "2026-12", "bytes": GB / 2 },
            "sfu": { "app_id": APP, "segredo": SEGREDO },
            "aceite_nuvem": 1,
            "uso_sfu": { "mes": "2026-12", "bytes": GB },
        })
        .to_string()
    }

    #[test]
    fn a_credencial_e_conferida_e_aparada() {
        let casos = [
            (" ", SEGREDO, CredencialRecusada::AppVazio),
            ("a/b", SEGREDO, CredencialRecusada::AppInvalido),
            (&"a".repeat(129), SEGREDO, CredencialRecusada::AppInvalido),
            (APP, "", CredencialRecusada::SegredoVazio),
            (APP, "a b", CredencialRecusada::SegredoInvalido),
            (APP, "é", CredencialRecusada::SegredoInvalido),
        ];
        for (app, segredo, recusa) in casos {
            assert_eq!(CredencialDoSfu::nova(app, segredo), Err(recusa), "{app}");
        }
        let credencial =
            CredencialDoSfu::nova(&format!(" {APP}\n"), &format!("\t{SEGREDO} ")).unwrap();
        assert_eq!(credencial.final_do_app(), "f27a");
        let codigos: Vec<_> = [
            CredencialRecusada::AppVazio,
            CredencialRecusada::AppInvalido,
            CredencialRecusada::SegredoVazio,
            CredencialRecusada::SegredoInvalido,
        ]
        .map(CredencialRecusada::codigo)
        .into();
        assert_eq!(
            codigos,
            [
                "app_vazio",
                "app_invalido",
                "segredo_vazio",
                "segredo_invalido"
            ]
        );
    }

    #[test]
    fn o_segredo_nao_aparece_no_debug() {
        let mut arquivo = ArquivoDaNuvem {
            sfu: Some(CredencialDoSfu::nova(APP, SEGREDO).unwrap()),
            ..ArquivoDaNuvem::default()
        };
        arquivo.somar_sfu_em(1, 2, COMECO_DE_DEZEMBRO);
        let depurado = format!("{arquivo:?}");
        assert!(
            !depurado.contains(SEGREDO) && !depurado.contains(APP),
            "{depurado}"
        );
    }

    #[test]
    fn le_o_arquivo_do_app_com_o_teto_unico() {
        let dir = pasta();
        let caminho = dir.join("relay-cloudflare");
        escrever(&caminho, &do_app());
        let arquivo = ler(&caminho).unwrap();
        assert_eq!(
            arquivo
                .sfu
                .as_ref()
                .map(CredencialDoSfu::final_do_app)
                .as_deref(),
            Some("f27a")
        );
        assert_eq!(arquivo.usados_em("2026-12"), GB + GB / 2);
        // Teto de 2 GB, 1,5 GB usados entre o relay e a nuvem: abaixo de 90%.
        assert_eq!(arquivo.motivo_sem_nuvem_em(COMECO_DE_DEZEMBRO), None);
        let mut arquivo = arquivo;
        arquivo.somar_sfu_em(GB * 3 / 10, 0, COMECO_DE_DEZEMBRO);
        assert_eq!(
            arquivo.motivo_sem_nuvem_em(COMECO_DE_DEZEMBRO),
            Some(SemNuvem::NaCota {
                usados: GB * 18 / 10,
                teto: 2 * GB
            })
        );
    }

    #[test]
    fn regravar_preserva_a_chave_do_relay_e_e_so_do_dono() {
        let dir = pasta();
        let caminho = dir.join("nuvem.json");
        escrever(&caminho, &do_app());
        let mut arquivo = ler(&caminho).unwrap();
        arquivo.somar_sfu_em(10, 0, COMECO_DE_DEZEMBRO);
        arquivo.gravar(&caminho).unwrap();
        let lido: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&caminho).unwrap()).unwrap();
        assert_eq!(lido["chave"]["token"], "token-do-relay");
        assert_eq!(lido["aceite"], 1);
        assert_eq!(lido["uso_sfu"]["bytes"], GB + 10);
        assert_eq!(ler(&caminho).unwrap().uso_sfu.unwrap().bytes, GB + 10);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let modo = std::fs::metadata(&caminho).unwrap().permissions().mode();
            assert_eq!(modo & 0o077, 0, "{modo:o}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn um_arquivo_que_os_outros_leem_e_recusado() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = pasta();
        let caminho = dir.join("nuvem.json");
        escrever(&caminho, &do_app());
        std::fs::set_permissions(&caminho, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(matches!(ler(&caminho), Err(ErroDoArquivo::AbertoDemais)));
    }

    #[test]
    fn um_arquivo_quebrado_ou_ausente_e_dito_sem_o_conteudo() {
        let dir = pasta();
        let caminho = dir.join("nuvem.json");
        assert!(matches!(ler(&caminho), Err(ErroDoArquivo::Ilegivel(_))));
        escrever(
            &caminho,
            &format!("{{\"sfu\": {{\"segredo\": \"{SEGREDO}\""),
        );
        let erro = ler(&caminho).unwrap_err();
        assert!(matches!(erro, ErroDoArquivo::Corrompido));
        assert!(!format!("{erro} {erro:?}").contains(SEGREDO));
    }

    #[tokio::test]
    async fn o_servidor_sai_do_arquivo_com_um_cliente_do_sfu() {
        let sfu = ApiDeMentira::sempre(201, r#"{"sessionId":"abc"}"#).await;
        let dir = pasta();
        let caminho = dir.join("nuvem.json");
        escrever(&caminho, &do_app());
        let arquivo = ler(&caminho).unwrap();
        let cliente = arquivo
            .cliente_do_sfu(
                Url::parse(&format!("{}/v1", sfu.url)).unwrap(),
                COMECO_DE_DEZEMBRO,
            )
            .unwrap();
        cliente.testar().await.unwrap();
        let pedido = &sfu.pedidos()[0];
        assert_eq!(
            pedido.linha,
            format!("POST /v1/apps/{APP}/sessions/new HTTP/1.1")
        );
        assert_eq!(
            pedido.autorizacao.as_deref(),
            Some(format!("Bearer {SEGREDO}").as_str())
        );
        // Sem aceite, nada de cliente.
        let sem_aceite = ArquivoDaNuvem {
            aceite_nuvem: None,
            ..arquivo
        };
        assert_eq!(
            sem_aceite
                .cliente_do_sfu(
                    Url::parse(&format!("{}/v1", sfu.url)).unwrap(),
                    COMECO_DE_DEZEMBRO
                )
                .err(),
            Some(SemNuvem::SemAceite)
        );
    }
}
