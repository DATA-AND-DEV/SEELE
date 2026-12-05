//! O relay da Cloudflare **de cada um** (desenho de alcance, §2).
//!
//! Quando a ligação direta não abre, ela pode passar pelo relay TURN da
//! Cloudflare **na conta da própria pessoa** (1.000 GB/mês grátis dela). Este
//! módulo é o lado de cá disso, sem a rede da ligação:
//!
//! - **a chave** (o ID da chave TURN e o token dela), colada em CONFIGURAÇÕES ›
//!   REDE e guardada nesta máquina, num arquivo só do dono (`0o600`, a
//!   proteção do `identity.key` e dos outros dados locais, por
//!   [`crate::arquivo_local`]). Ela só sai daqui para a API da Cloudflare e,
//!   com a conta SEELE aberta, cifrada de ponta a ponta para a lista da conta
//!   (abaixo, «Na conta»);
//! - **o aceite**, que diz a verdade sobre o que a Cloudflare vê e quem paga.
//!   O texto mora em `frases.js`; aqui mora a versão dele
//!   ([`VERSAO_DO_ACEITE`]), e um aceite dado a outro texto não vale;
//! - **o teto do mês**, em GB, que é do SEELE e não da Cloudflare (lá não há
//!   teto rígido de gasto). O app conta o que passou pelos relays que **ele**
//!   alocou ([`RelayCloudflare::somar_uso`]) e, no teto, para de emitir. A
//!   conta é **por app**: a mesma chave em outro PC não soma aqui. O teto é
//!   **um só para o relay e a nuvem de voz e tela** ([`crate::nuvem`]): a cota
//!   grátis da conta é uma só, e o uso do SFU entra na mesma conta do mês;
//! - **as credenciais curtas**, pedidas à API na hora da ligação
//!   ([`RelayCloudflare::relays_para_ligacao`]) e **nunca guardadas**.
//!
//! # O mês
//!
//! O mês é o do relógio em UTC (`AAAA-MM`). O uso gravado leva o mês junto, e
//! um uso de outro mês vale zero: a virada não depende de o app estar aberto.
//!
//! # O formato em disco
//!
//! Um JSON pequeno (`relay-cloudflare`, na pasta de configuração do app). A
//! credencial do SFU ([`crate::nuvem::credencial`]) mora no mesmo arquivo, com
//! o mesmo cuidado.
//! Campos desconhecidos são ignorados e campos ausentes são o padrão, então uma
//! versão mais nova e uma mais velha leem o arquivo uma da outra.
//!
//! # Na conta (desde a 2.0.6)
//!
//! Com a conta SEELE aberta, a chave, o app do SFU, os aceites e o teto vão
//! junto com a conta, num item cifrado de ponta a ponta das listas
//! ([`RelayCloudflare::para_a_conta`], [`RelayCloudflare::aplicar_da_conta`];
//! a rodada mora em [`crate::conta::sincronia`]): entrar na conta noutra
//! máquina traz a configuração sem pedi-la de novo, e trocar ou apagar numa
//! máquina chega às outras. O serviço de contas guarda só o cifrado. Fora
//! dele, a regra continua: ela só sai daqui para a API da Cloudflare.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use anyhow::{Context, Result};
use seele_conta::listas::{ChaveDoCloudflare, Cloudflare};
use serde::{Deserialize, Serialize};

/// O teto de quem nunca escolheu: metade da cota grátis, longe da cobrança. A
/// regra mora no `seele-nuvem` (o teto é um só para o relay e a nuvem).
pub const TETO_PADRAO_GB: u32 = seele_nuvem::uso::TETO_PADRAO_GB;

/// O maior teto que a tela aceita. Acima da cota grátis é escolha de quem paga,
/// mas um número sem fim seria «sem teto» com outro nome.
pub const TETO_MAXIMO_GB: u32 = seele_nuvem::uso::TETO_MAXIMO_GB;

/// A versão do texto do aceite (`frases.js`, `FRASES_DO_RELAY.aceite`). Muda
/// quando o texto muda de sentido, e o aceite antigo deixa de valer.
pub const VERSAO_DO_ACEITE: u32 = 1;

/// Quanto vale uma credencial pedida à Cloudflare, em segundos.
///
/// A documentação pede «mais que a sessão mais longa»: o `Refresh` do TURN
/// com a credencial vencida é recusado, e a ligação cairia no meio. Doze horas
/// cobrem uma noite de conversa; a credencial não é guardada em lugar nenhum,
/// então o que importa da validade é só o tempo em que ela existe em memória.
pub const VALIDADE_DA_CREDENCIAL_S: u64 = 12 * 60 * 60;

/// Onde a API da Cloudflare Realtime atende. O TURN fica em `/v1/turn/…`, e o
/// SFU em `/v1/apps/…` ([`crate::nuvem::api::API_DO_SFU`] é esta raiz com o
/// `/v1`).
const API_DA_CLOUDFLARE: &str = "https://rtc.live.cloudflare.com";

/// Onde a API das contas da Cloudflare atende (a criação do app do SFU).
const API_DAS_CONTAS: &str = "https://api.cloudflare.com/client/v4";

/// O prazo de conexão à API. A ligação já esperou o direto não abrir; mais
/// espera aqui é a pessoa olhando para «chamando…».
const PRAZO_DE_CONEXAO: Duration = Duration::from_secs(5);

/// O prazo inteiro do pedido.
const PRAZO_DO_PEDIDO: Duration = Duration::from_secs(10);

/// O maior corpo de resposta que se lê (a resposta real tem menos de 1 KiB).
const TETO_DA_RESPOSTA: usize = 64 * 1024;

/// O maior ID de chave aceito. O da Cloudflare tem 32 caracteres.
const TETO_DO_ID: usize = 128;

/// O maior token aceito. O da Cloudflare tem 64 caracteres.
const TETO_DO_TOKEN: usize = 1024;

/// Uma credencial TURN para uma ligação: os endereços e o par usuário/senha.
///
/// **Não tem `Display`, e o `Debug` não mostra usuário nem senha**: um
/// `tracing::info!(?credencial)` escrito amanhã grava «oculta» no log.
#[derive(Clone, PartialEq, Eq)]
pub struct CredencialTurn {
    /// Os endereços `turn:`/`turns:` como a Cloudflare os dá (UDP, TCP e TLS;
    /// quem converte para o cliente TURN do enlace escolhe os que ele fala).
    pub urls: Vec<String>,
    /// O usuário da credencial de longo prazo do TURN.
    pub usuario: String,
    /// A senha da credencial de longo prazo do TURN.
    pub senha: String,
}

impl std::fmt::Debug for CredencialTurn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CredencialTurn")
            .field("urls", &self.urls)
            .field("usuario", &"(oculto)")
            .field("senha", &"(oculta)")
            .finish()
    }
}

/// Por que não há relay da Cloudflare para esta ligação.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Motivo {
    /// Ninguém colou uma chave.
    SemChave,
    /// Há chave, mas o aceite (desta versão do texto) não foi dado.
    SemAceite,
    /// O uso do mês chegou ao teto que a pessoa escolheu, em bytes.
    NoTeto {
        /// O que passou pelos relays deste app neste mês.
        usados: u64,
        /// O teto, em bytes.
        teto: u64,
    },
    /// A Cloudflare recusou a chave (401/403): apagada, trocada ou colada errada.
    ChaveRecusada,
    /// A API não respondeu, ou respondeu com erro. O texto é para o registro,
    /// sem URL nem segredo.
    SemResposta(String),
    /// A API respondeu sem nenhum TURN com credencial.
    RespostaEstranha,
}

impl Motivo {
    /// O nome estável do motivo, para a tela escolher a frase em `frases.js`.
    #[must_use]
    pub fn codigo(&self) -> &'static str {
        match self {
            Self::SemChave => "sem_chave",
            Self::SemAceite => "sem_aceite",
            Self::NoTeto { .. } => "no_teto",
            Self::ChaveRecusada => "chave_recusada",
            Self::SemResposta(_) => "sem_resposta",
            Self::RespostaEstranha => "resposta_estranha",
        }
    }
}

/// Por que a chave colada não foi guardada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfiguracaoRecusada {
    /// O ID veio vazio.
    IdVazio,
    /// O ID tem algo além de letras, algarismos, `-` e `_`, ou é longo demais.
    IdInvalido,
    /// O token veio vazio.
    TokenVazio,
    /// O token tem espaço, acento ou controle no meio, ou é longo demais.
    TokenInvalido,
    /// A chave estava boa, e o disco não a guardou.
    Disco(String),
}

impl ConfiguracaoRecusada {
    /// O nome estável da recusa, para a tela escolher a frase em `frases.js`.
    #[must_use]
    pub fn codigo(&self) -> &'static str {
        match self {
            Self::IdVazio => "id_vazio",
            Self::IdInvalido => "id_invalido",
            Self::TokenVazio => "token_vazio",
            Self::TokenInvalido => "token_invalido",
            Self::Disco(_) => "disco",
        }
    }
}

/// O que a tela mostra. **Nunca** o token, nem o ID inteiro.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EstadoDoRelay {
    /// Se há uma chave guardada.
    pub configurado: bool,
    /// Os quatro últimos caracteres do ID, para a pessoa reconhecer qual chave é.
    pub final_da_chave: Option<String>,
    /// Se o aceite desta versão do texto foi dado.
    pub aceito: bool,
    /// O teto do mês, em GB.
    pub teto_gb: u32,
    /// O que conta no teto neste mês, em bytes: o que passou pelos relays
    /// deste app **e** o que a nuvem de voz e tela entregou ([`crate::nuvem`]).
    pub usados_no_mes: u64,
    /// O mês da conta, `AAAA-MM`, em UTC.
    pub mes: String,
}

/// A chave TURN colada pela pessoa.
#[derive(Clone, Serialize, Deserialize)]
struct ChaveTurn {
    id: String,
    token: String,
}

impl ChaveTurn {
    /// Confere e monta. Espaço nas pontas sai (é o que a cópia traz junto);
    /// no meio, recusa.
    fn nova(id: &str, token: &str) -> Result<Self, ConfiguracaoRecusada> {
        let id = id.trim();
        let token = token.trim();
        if id.is_empty() {
            return Err(ConfiguracaoRecusada::IdVazio);
        }
        if id.len() > TETO_DO_ID
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            return Err(ConfiguracaoRecusada::IdInvalido);
        }
        if token.is_empty() {
            return Err(ConfiguracaoRecusada::TokenVazio);
        }
        if token.len() > TETO_DO_TOKEN || !token.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(ConfiguracaoRecusada::TokenInvalido);
        }
        Ok(Self {
            id: id.to_owned(),
            token: token.to_owned(),
        })
    }
}

impl std::fmt::Debug for ChaveTurn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ChaveTurn(oculta)")
    }
}

pub(crate) use seele_nuvem::uso::UsoDoMes;

/// O arquivo, como ele é.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct EmDisco {
    chave: Option<ChaveTurn>,
    /// A versão do texto aceito; `None` é «não aceito».
    aceite: Option<u32>,
    teto_gb: Option<u32>,
    /// O que passou pelos relays TURN neste mês.
    uso: Option<UsoDoMes>,
    /// O App ID e o segredo do SFU ([`crate::nuvem::credencial`]).
    pub(crate) sfu: Option<seele_nuvem::credencial::CredencialDoSfu>,
    /// A versão do texto aceito da nuvem; `None` é «não aceito».
    pub(crate) aceite_nuvem: Option<u32>,
    /// O que a nuvem de voz e tela entregou neste mês ([`crate::nuvem::uso`]).
    pub(crate) uso_sfu: Option<UsoDoMes>,
}

impl EmDisco {
    pub(crate) fn teto_gb(&self) -> u32 {
        seele_nuvem::uso::teto_gb(self.teto_gb)
    }

    /// O teto, em bytes.
    pub(crate) fn teto_em_bytes(&self) -> u64 {
        seele_nuvem::uso::teto_em_bytes(self.teto_gb)
    }

    /// O que passou pelos relays TURN no mês.
    pub(crate) fn usados_pelo_relay_em(&self, mes: &str) -> u64 {
        UsoDoMes::em(self.uso.as_ref(), mes)
    }

    /// O uso do mês que conta no teto: o relay **e** a nuvem.
    pub(crate) fn usados_em(&self, mes: &str) -> u64 {
        self.usados_pelo_relay_em(mes)
            .saturating_add(UsoDoMes::em(self.uso_sfu.as_ref(), mes))
    }
}

/// O relay da Cloudflare desta instalação: a chave, o aceite, o teto e o uso.
///
/// Um por app (o uso é contado por app). Seguro entre tarefas: tudo passa por
/// uma trava, e o disco é regravado inteiro a cada mudança.
#[derive(Debug)]
pub struct RelayCloudflare {
    caminho: PathBuf,
    /// A raiz da API Realtime, sem o `/v1` (o TURN e o SFU).
    pub(crate) api: String,
    /// A raiz da API das contas (a criação do app do SFU).
    pub(crate) contas: String,
    pub(crate) cliente: reqwest::Client,
    estado: Mutex<EmDisco>,
}

impl RelayCloudflare {
    /// Lê o arquivo (ou começa do padrão, sem criá-lo) e fala com a API real.
    ///
    /// # Errors
    ///
    /// Arquivo ilegível ou corrompido sem cópia de recuperação (os bytes são
    /// preservados, nunca trocados pelo padrão), ou o cliente HTTP não se
    /// constrói.
    pub fn abrir(caminho: PathBuf) -> Result<Self> {
        Self::com_apis(caminho, API_DA_CLOUDFLARE, API_DAS_CONTAS, true)
    }

    #[cfg(test)]
    fn com_api(caminho: PathBuf, api: &str, so_https: bool) -> Result<Self> {
        Self::com_apis(caminho, api, API_DAS_CONTAS, so_https)
    }

    /// Como [`Self::abrir`], com as raízes das APIs dadas (as de mentira dos
    /// testes, em HTTP).
    pub(crate) fn com_apis(
        caminho: PathBuf,
        api: &str,
        contas: &str,
        so_https: bool,
    ) -> Result<Self> {
        let estado = crate::arquivo_local::ler(&caminho, valido)
            .with_context(|| format!("não consegui ler {}", caminho.display()))?
            .map(|bytes| serde_json::from_slice::<EmDisco>(&bytes))
            .transpose()?
            .unwrap_or_default();
        // O provedor de criptografia, pelo idioma do workspace (ver
        // `programa::baixar`): idempotente, e sem ele o `rustls-no-provider`
        // entra em pânico ao construir o cliente.
        let _ = rustls::crypto::ring::default_provider().install_default();
        let cliente = reqwest::Client::builder()
            .https_only(so_https)
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(PRAZO_DE_CONEXAO)
            .timeout(PRAZO_DO_PEDIDO)
            .build()
            .context("o cliente HTTP do relay não se construiu")?;
        Ok(Self {
            caminho,
            api: api.trim_end_matches('/').to_owned(),
            contas: contas.trim_end_matches('/').to_owned(),
            cliente,
            estado: Mutex::new(estado),
        })
    }

    pub(crate) fn travado(&self) -> MutexGuard<'_, EmDisco> {
        // Uma tarefa que caiu com a trava não deixa o estado pela metade: toda
        // mudança é feita numa cópia e só entra depois de gravada.
        self.estado
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Aplica `mudar` a uma cópia, grava e só então troca o estado.
    pub(crate) fn mudar(&self, mudar: impl FnOnce(&mut EmDisco)) -> Result<()> {
        let mut estado = self.travado();
        let mut novo = estado.clone();
        mudar(&mut novo);
        let bytes = serde_json::to_vec(&novo)?;
        crate::arquivo_local::gravar(&self.caminho, &bytes, valido)
            .with_context(|| format!("não consegui gravar {}", self.caminho.display()))?;
        *estado = novo;
        Ok(())
    }

    /// Guarda a chave colada (o ID da chave TURN e o token dela).
    ///
    /// Espaço nas pontas sai (é o que a cópia traz junto); no meio, recusa.
    ///
    /// # Errors
    ///
    /// A recusa diz o campo e o porquê, nunca o texto recusado.
    pub fn configurar(&self, id: &str, token: &str) -> Result<(), ConfiguracaoRecusada> {
        let chave = ChaveTurn::nova(id, token)?;
        self.mudar(|e| e.chave = Some(chave))
            .map_err(|erro| ConfiguracaoRecusada::Disco(format!("{erro:#}")))
    }

    /// **A configuração para a conta** (desde a 2.0.6): a chave TURN, o app do
    /// SFU, os aceites e o teto, para ir à lista da conta SEELE, cifrada de
    /// ponta a ponta (`seele_conta::listas::Cloudflare`). `None` sem chave e
    /// sem app: só aceite e teto não são configuração que valha levar. O uso
    /// do mês nunca vai (é contado por app).
    #[must_use]
    pub fn para_a_conta(&self) -> Option<Cloudflare> {
        let estado = self.travado();
        if estado.chave.is_none() && estado.sfu.is_none() {
            return None;
        }
        Some(Cloudflare {
            turn: estado.chave.as_ref().map(|c| ChaveDoCloudflare {
                id: c.id.clone(),
                segredo: c.token.clone(),
            }),
            sfu: estado.sfu.as_ref().map(|c| ChaveDoCloudflare {
                id: c.app_id().to_owned(),
                segredo: c.segredo().to_owned(),
            }),
            aceite_relay: estado.aceite,
            aceite_nuvem: estado.aceite_nuvem,
            teto_gb: estado.teto_gb,
        })
    }

    /// **Aplica a configuração que veio da conta**: com `Some`, ela passa a
    /// ser a desta máquina (a chave, o app, os aceites e o teto; o uso do mês
    /// fica); com `None` (ela foi apagada noutra máquina), a chave e o app
    /// saem daqui, e o aceite e o teto ficam, como em
    /// [`Self::esquecer_chave`]. Uma chave que não passa na conferência de
    /// [`Self::configurar`] não entra (fica dito no registro, sem ela).
    ///
    /// # Errors
    ///
    /// O disco não gravou; a configuração fica como estava.
    pub fn aplicar_da_conta(&self, da_conta: Option<&Cloudflare>) -> Result<()> {
        let Some(da_conta) = da_conta else {
            return self.esquecer_chaves();
        };
        let chave = da_conta.turn.as_ref().and_then(|c| {
            ChaveTurn::nova(&c.id, &c.segredo)
                .inspect_err(|recusa| {
                    tracing::warn!(
                        recusa = recusa.codigo(),
                        "a chave TURN da conta não passou na conferência"
                    );
                })
                .ok()
        });
        let sfu = da_conta.sfu.as_ref().and_then(|c| {
            seele_nuvem::credencial::CredencialDoSfu::nova(&c.id, &c.segredo)
                .inspect_err(|recusa| {
                    tracing::warn!(
                        recusa = recusa.codigo(),
                        "o app do SFU da conta não passou na conferência"
                    );
                })
                .ok()
        });
        let teto_gb = da_conta.teto_gb.map(|gb| gb.clamp(1, TETO_MAXIMO_GB));
        self.mudar(|e| {
            e.chave = chave;
            e.sfu = sfu;
            e.aceite = da_conta.aceite_relay;
            e.aceite_nuvem = da_conta.aceite_nuvem;
            e.teto_gb = teto_gb;
        })
    }

    /// Apaga desta máquina a chave TURN **e** o app do SFU, de uma vez (o
    /// «apagar daqui» de quem sai da conta). O aceite, o teto e o uso ficam.
    ///
    /// # Errors
    ///
    /// O disco não gravou; as chaves continuam guardadas.
    pub fn esquecer_chaves(&self) -> Result<()> {
        self.mudar(|e| {
            e.chave = None;
            e.sfu = None;
        })
    }

    /// Apaga a chave desta máquina. O aceite, o teto e o uso ficam.
    ///
    /// # Errors
    ///
    /// O disco não gravou; a chave continua guardada.
    pub fn esquecer_chave(&self) -> Result<()> {
        self.mudar(|e| e.chave = None)
    }

    /// Dá (ou retira) o aceite do texto desta versão.
    ///
    /// # Errors
    ///
    /// O disco não gravou; o aceite fica como estava.
    pub fn aceitar(&self, aceito: bool) -> Result<()> {
        self.mudar(|e| e.aceite = aceito.then_some(VERSAO_DO_ACEITE))
    }

    /// Define o teto do mês, em GB, dentro de `1..=TETO_MAXIMO_GB`, e diz o
    /// valor que ficou.
    ///
    /// # Errors
    ///
    /// O disco não gravou; o teto fica como estava.
    pub fn definir_teto_gb(&self, gb: u32) -> Result<u32> {
        let gb = gb.clamp(1, TETO_MAXIMO_GB);
        self.mudar(|e| e.teto_gb = Some(gb))?;
        Ok(gb)
    }

    /// O que a tela mostra, agora.
    #[must_use]
    pub fn estado(&self) -> EstadoDoRelay {
        self.estado_em(agora_em_segundos())
    }

    pub(crate) fn estado_em(&self, agora: i64) -> EstadoDoRelay {
        let estado = self.travado();
        let mes = mes_de(agora);
        EstadoDoRelay {
            configurado: estado.chave.is_some(),
            final_da_chave: estado.chave.as_ref().map(|c| {
                let comeco = c.id.len().saturating_sub(4);
                c.id.get(comeco..).unwrap_or_default().to_owned()
            }),
            aceito: estado.aceite == Some(VERSAO_DO_ACEITE),
            teto_gb: estado.teto_gb(),
            usados_no_mes: estado.usados_em(&mes),
            mes,
        }
    }

    /// Soma ao mês o que passou pelos relays da Cloudflare que este app alocou
    /// (enviado mais recebido, em bytes).
    ///
    /// Grava no disco a cada chamada: chame-a no fim da ligação, ou de tempos
    /// em tempos numa ligação longa, e não a cada pacote. Uma falha de disco
    /// fica no registro e não derruba a ligação.
    pub fn somar_uso(&self, bytes: u64) {
        self.somar_uso_em(bytes, agora_em_segundos());
    }

    pub(crate) fn somar_uso_em(&self, bytes: u64, agora: i64) {
        if bytes == 0 {
            return;
        }
        let resultado = self.mudar(|e| {
            e.uso = Some(UsoDoMes::somar(e.uso.as_ref(), bytes, agora));
        });
        if let Err(erro) = resultado {
            tracing::warn!(erro = %format!("{erro:#}"), bytes, "não consegui somar o uso do relay");
        }
    }

    /// As credenciais TURN para uma ligação, pedidas agora à Cloudflare.
    ///
    /// Recusa sem perguntar nada à rede quando não há chave, quando o aceite
    /// não foi dado e quando o mês chegou ao teto. As credenciais não são
    /// guardadas em lugar nenhum.
    ///
    /// # Errors
    ///
    /// O [`Motivo`] de não haver relay, para a ligação dizer numa frase e
    /// seguir para o próximo degrau.
    pub async fn relays_para_ligacao(&self) -> Result<Vec<CredencialTurn>, Motivo> {
        self.relays_para_ligacao_em(agora_em_segundos()).await
    }

    pub(crate) async fn relays_para_ligacao_em(
        &self,
        agora: i64,
    ) -> Result<Vec<CredencialTurn>, Motivo> {
        let chave = {
            let estado = self.travado();
            let chave = estado.chave.clone().ok_or(Motivo::SemChave)?;
            if estado.aceite != Some(VERSAO_DO_ACEITE) {
                return Err(Motivo::SemAceite);
            }
            let usados = estado.usados_em(&mes_de(agora));
            let teto = estado.teto_em_bytes();
            if usados >= teto {
                return Err(Motivo::NoTeto { usados, teto });
            }
            chave
        };
        self.pedir(&chave).await
    }

    async fn pedir(&self, chave: &ChaveTurn) -> Result<Vec<CredencialTurn>, Motivo> {
        // O ID só tem letras, algarismos, `-` e `_` (`configurar`): cabe no
        // caminho sem escapar nada.
        let url = format!(
            "{}/v1/turn/keys/{}/credentials/generate-ice-servers",
            self.api, chave.id
        );
        let corpo = serde_json::json!({ "ttl": VALIDADE_DA_CREDENCIAL_S }).to_string();
        let mut resposta = self
            .cliente
            .post(url)
            .header(
                reqwest::header::AUTHORIZATION,
                format!("Bearer {}", chave.token),
            )
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(corpo)
            .send()
            .await
            .map_err(sem_resposta)?;
        let status = resposta.status();
        if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
            return Err(Motivo::ChaveRecusada);
        }
        if !status.is_success() {
            return Err(Motivo::SemResposta(format!("HTTP {}", status.as_u16())));
        }
        let mut lido = Vec::new();
        while let Some(pedaco) = resposta.chunk().await.map_err(sem_resposta)? {
            if lido.len().saturating_add(pedaco.len()) > TETO_DA_RESPOSTA {
                return Err(Motivo::RespostaEstranha);
            }
            lido.extend_from_slice(&pedaco);
        }
        credenciais_da_resposta(&lido)
    }
}

/// O erro do `reqwest` sem a URL (que leva o ID da chave) e com as causas.
fn sem_resposta(erro: reqwest::Error) -> Motivo {
    Motivo::SemResposta(texto_do_erro(erro))
}

/// O texto de um erro do `reqwest`, sem a URL e com as causas.
pub(crate) fn texto_do_erro(erro: reqwest::Error) -> String {
    let erro = erro.without_url();
    let mut texto = erro.to_string();
    let mut causa = std::error::Error::source(&erro);
    while let Some(c) = causa {
        texto.push_str(": ");
        texto.push_str(&c.to_string());
        causa = c.source();
    }
    texto
}

/// A resposta de `generate-ice-servers`: `iceServers` é uma lista (a API
/// antiga, `credentials/generate`, dava um objeto só; os dois servem).
#[derive(Deserialize)]
struct Resposta {
    #[serde(rename = "iceServers")]
    ice_servers: UmOuVarios<ServidorIce>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum UmOuVarios<T> {
    Varios(Vec<T>),
    Um(T),
}

impl<T> UmOuVarios<T> {
    fn em_lista(self) -> Vec<T> {
        match self {
            Self::Varios(v) => v,
            Self::Um(um) => vec![um],
        }
    }
}

#[derive(Deserialize)]
struct ServidorIce {
    urls: UmOuVarios<String>,
    username: Option<String>,
    credential: Option<String>,
}

fn credenciais_da_resposta(bytes: &[u8]) -> Result<Vec<CredencialTurn>, Motivo> {
    let resposta: Resposta = serde_json::from_slice(bytes).map_err(|_| Motivo::RespostaEstranha)?;
    let credenciais: Vec<CredencialTurn> = resposta
        .ice_servers
        .em_lista()
        .into_iter()
        .filter_map(|servidor| {
            let usuario = servidor.username.filter(|u| !u.is_empty())?;
            let senha = servidor.credential.filter(|s| !s.is_empty())?;
            let urls: Vec<String> = servidor
                .urls
                .em_lista()
                .into_iter()
                .filter(|u| u.starts_with("turn:") || u.starts_with("turns:"))
                .collect();
            (!urls.is_empty()).then_some(CredencialTurn {
                urls,
                usuario,
                senha,
            })
        })
        .collect();
    if credenciais.is_empty() {
        return Err(Motivo::RespostaEstranha);
    }
    Ok(credenciais)
}

fn valido(bytes: &[u8]) -> bool {
    serde_json::from_slice::<EmDisco>(bytes).is_ok()
}

pub(crate) fn agora_em_segundos() -> i64 {
    seele_nuvem::uso::agora_em_segundos()
}

/// O mês (`AAAA-MM`, UTC) de um instante em segundos desde 1970 (a conta mora
/// no `seele-nuvem`, junto da regra do teto).
pub(crate) fn mes_de(segundos: i64) -> String {
    seele_nuvem::uso::mes_de(segundos)
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::sync::{Arc, Mutex};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// 2026-11-30T23:59:59Z e o segundo seguinte.
    const FIM_DE_NOVEMBRO: i64 = 1_796_083_199;
    const COMECO_DE_DEZEMBRO: i64 = 1_796_083_200;
    const GB: u64 = 1_000_000_000;

    const ID: &str = "0123456789abcdef0123456789abcdef";
    const TOKEN: &str = "segredo-do-token-0123456789abcdef0123456789abcdef0123456789abcd";

    /// A resposta de `generate-ice-servers` como a documentação a mostra.
    const RESPOSTA_DA_CLOUDFLARE: &str = r#"{"iceServers":[
        {"urls":["stun:stun.cloudflare.com:3478","stun:stun.cloudflare.com:443"]},
        {"urls":["turn:turn.cloudflare.com:3478?transport=udp",
                 "turn:turn.cloudflare.com:443?transport=udp",
                 "turn:turn.cloudflare.com:3478?transport=tcp",
                 "turns:turn.cloudflare.com:5349?transport=tcp"],
         "username":"usuario-curto-abc","credential":"senha-curta-xyz"}]}"#;

    #[derive(Debug, Clone, Default)]
    struct Pedido {
        linha: String,
        autorizacao: Option<String>,
        corpo: String,
    }

    /// Um servidor HTTP de mentira, em `127.0.0.1`, que responde sempre o
    /// mesmo e anota cada pedido.
    async fn api_de_mentira(status: u16, corpo: &'static str) -> (String, Arc<Mutex<Vec<Pedido>>>) {
        let ouvinte = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endereco = ouvinte.local_addr().unwrap();
        let pedidos = Arc::new(Mutex::new(Vec::new()));
        let anotados = Arc::clone(&pedidos);
        tokio::spawn(async move {
            while let Ok((mut conexao, _)) = ouvinte.accept().await {
                let mut lido = Vec::new();
                let mut pedaco = [0_u8; 4096];
                let (cabeca, mut resto) = loop {
                    let n = conexao.read(&mut pedaco).await.unwrap();
                    if n == 0 {
                        break (String::new(), Vec::new());
                    }
                    lido.extend_from_slice(&pedaco[..n]);
                    if let Some(fim) = lido.windows(4).position(|j| j == b"\r\n\r\n") {
                        break (
                            String::from_utf8_lossy(&lido[..fim]).into_owned(),
                            lido[fim + 4..].to_vec(),
                        );
                    }
                };
                let tamanho = cabeca
                    .lines()
                    .find_map(|l| {
                        let (nome, valor) = l.split_once(':')?;
                        nome.eq_ignore_ascii_case("content-length")
                            .then(|| valor.trim().parse::<usize>().ok())?
                    })
                    .unwrap_or(0);
                while resto.len() < tamanho {
                    let n = conexao.read(&mut pedaco).await.unwrap();
                    if n == 0 {
                        break;
                    }
                    resto.extend_from_slice(&pedaco[..n]);
                }
                let autorizacao = cabeca.lines().find_map(|l| {
                    let (nome, valor) = l.split_once(':')?;
                    nome.eq_ignore_ascii_case("authorization")
                        .then(|| valor.trim().to_owned())
                });
                anotados.lock().unwrap().push(Pedido {
                    linha: cabeca.lines().next().unwrap_or_default().to_owned(),
                    autorizacao,
                    corpo: String::from_utf8_lossy(&resto).into_owned(),
                });
                let resposta = format!(
                    "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{corpo}",
                    corpo.len()
                );
                let _ = conexao.write_all(resposta.as_bytes()).await;
                let _ = conexao.shutdown().await;
            }
        });
        (format!("http://{endereco}"), pedidos)
    }

    fn pasta() -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "seele-relay-cloudflare-{:016x}",
            rand::random::<u64>()
        ));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    fn relay_em(dir: &std::path::Path, api: &str) -> RelayCloudflare {
        RelayCloudflare::com_api(dir.join("relay-cloudflare"), api, false).unwrap()
    }

    /// Chave posta e aceite dado: o relay pronto para pedir.
    fn pronto(dir: &std::path::Path, api: &str) -> RelayCloudflare {
        let relay = relay_em(dir, api);
        relay.configurar(ID, TOKEN).unwrap();
        relay.aceitar(true).unwrap();
        relay
    }

    #[tokio::test]
    async fn sem_chave_nao_pede_nada() {
        let (api, pedidos) = api_de_mentira(201, RESPOSTA_DA_CLOUDFLARE).await;
        let dir = pasta();
        let relay = relay_em(&dir, &api);
        relay.aceitar(true).unwrap();
        assert_eq!(relay.relays_para_ligacao().await, Err(Motivo::SemChave));
        assert!(pedidos.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn sem_aceite_nao_pede_nada() {
        let (api, pedidos) = api_de_mentira(201, RESPOSTA_DA_CLOUDFLARE).await;
        let dir = pasta();
        let relay = relay_em(&dir, &api);
        relay.configurar(ID, TOKEN).unwrap();
        assert_eq!(relay.relays_para_ligacao().await, Err(Motivo::SemAceite));
        assert!(pedidos.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn pede_credenciais_curtas_a_api_com_a_chave_do_usuario() {
        let (api, pedidos) = api_de_mentira(201, RESPOSTA_DA_CLOUDFLARE).await;
        let dir = pasta();
        let relay = pronto(&dir, &api);
        let credenciais = relay.relays_para_ligacao().await.unwrap();
        assert_eq!(
            credenciais,
            vec![CredencialTurn {
                urls: vec![
                    "turn:turn.cloudflare.com:3478?transport=udp".into(),
                    "turn:turn.cloudflare.com:443?transport=udp".into(),
                    "turn:turn.cloudflare.com:3478?transport=tcp".into(),
                    "turns:turn.cloudflare.com:5349?transport=tcp".into(),
                ],
                usuario: "usuario-curto-abc".into(),
                senha: "senha-curta-xyz".into(),
            }]
        );
        let pedidos = pedidos.lock().unwrap();
        assert_eq!(pedidos.len(), 1);
        assert_eq!(
            pedidos[0].linha,
            format!("POST /v1/turn/keys/{ID}/credentials/generate-ice-servers HTTP/1.1")
        );
        assert_eq!(
            pedidos[0].autorizacao.as_deref(),
            Some(format!("Bearer {TOKEN}").as_str())
        );
        let corpo: serde_json::Value = serde_json::from_str(&pedidos[0].corpo).unwrap();
        assert_eq!(corpo["ttl"], VALIDADE_DA_CREDENCIAL_S);
    }

    #[tokio::test]
    async fn a_credencial_nunca_vai_ao_disco() {
        let (api, _) = api_de_mentira(201, RESPOSTA_DA_CLOUDFLARE).await;
        let dir = pasta();
        let relay = pronto(&dir, &api);
        relay.relays_para_ligacao().await.unwrap();
        relay.somar_uso(10);
        for entrada in std::fs::read_dir(&dir).unwrap() {
            let bytes = std::fs::read(entrada.unwrap().path()).unwrap();
            let texto = String::from_utf8_lossy(&bytes);
            assert!(!texto.contains("usuario-curto-abc"), "{texto}");
            assert!(!texto.contains("senha-curta-xyz"), "{texto}");
        }
    }

    #[tokio::test]
    async fn chave_recusada_pela_cloudflare_e_dita() {
        for status in [401, 403] {
            let (api, _) = api_de_mentira(status, r#"{"error":"unauthorized"}"#).await;
            let dir = pasta();
            let relay = pronto(&dir, &api);
            assert_eq!(
                relay.relays_para_ligacao().await,
                Err(Motivo::ChaveRecusada),
                "{status}"
            );
        }
    }

    #[tokio::test]
    async fn outra_falha_da_api_e_sem_resposta() {
        let (api, _) = api_de_mentira(500, "{}").await;
        let dir = pasta();
        let relay = pronto(&dir, &api);
        assert!(matches!(
            relay.relays_para_ligacao().await,
            Err(Motivo::SemResposta(_))
        ));
    }

    #[tokio::test]
    async fn resposta_sem_turn_com_credencial_e_estranha() {
        let (api, _) = api_de_mentira(
            201,
            r#"{"iceServers":[{"urls":["stun:stun.cloudflare.com:3478"]}]}"#,
        )
        .await;
        let dir = pasta();
        let relay = pronto(&dir, &api);
        assert_eq!(
            relay.relays_para_ligacao().await,
            Err(Motivo::RespostaEstranha)
        );
    }

    #[tokio::test]
    async fn a_resposta_antiga_com_um_objeto_so_tambem_serve() {
        let (api, _) = api_de_mentira(
            201,
            r#"{"iceServers":{"urls":["stun:stun.cloudflare.com:3478","turn:turn.cloudflare.com:3478?transport=udp"],"username":"u","credential":"s"}}"#,
        )
        .await;
        let dir = pasta();
        let relay = pronto(&dir, &api);
        assert_eq!(
            relay.relays_para_ligacao().await,
            Ok(vec![CredencialTurn {
                urls: vec!["turn:turn.cloudflare.com:3478?transport=udp".into()],
                usuario: "u".into(),
                senha: "s".into(),
            }])
        );
    }

    #[tokio::test]
    async fn no_teto_nao_emite_e_nem_pergunta() {
        let (api, pedidos) = api_de_mentira(201, RESPOSTA_DA_CLOUDFLARE).await;
        let dir = pasta();
        let relay = pronto(&dir, &api);
        relay.definir_teto_gb(1).unwrap();
        relay.somar_uso_em(GB - 1, COMECO_DE_DEZEMBRO);
        assert!(relay
            .relays_para_ligacao_em(COMECO_DE_DEZEMBRO)
            .await
            .is_ok());
        relay.somar_uso_em(1, COMECO_DE_DEZEMBRO);
        assert_eq!(
            relay.relays_para_ligacao_em(COMECO_DE_DEZEMBRO).await,
            Err(Motivo::NoTeto {
                usados: GB,
                teto: GB
            })
        );
        assert_eq!(pedidos.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn o_uso_zera_na_virada_do_mes() {
        let (api, _) = api_de_mentira(201, RESPOSTA_DA_CLOUDFLARE).await;
        let dir = pasta();
        let relay = pronto(&dir, &api);
        relay.definir_teto_gb(1).unwrap();
        relay.somar_uso_em(GB, FIM_DE_NOVEMBRO);
        assert_eq!(relay.estado_em(FIM_DE_NOVEMBRO).usados_no_mes, GB);
        assert_eq!(relay.estado_em(FIM_DE_NOVEMBRO).mes, "2026-11");
        assert!(relay.relays_para_ligacao_em(FIM_DE_NOVEMBRO).await.is_err());
        let dezembro = relay.estado_em(COMECO_DE_DEZEMBRO);
        assert_eq!(
            (dezembro.usados_no_mes, dezembro.mes.as_str()),
            (0, "2026-12")
        );
        assert!(relay
            .relays_para_ligacao_em(COMECO_DE_DEZEMBRO)
            .await
            .is_ok());
        // O uso tardio de novembro, somado já em dezembro, conta em dezembro.
        relay.somar_uso_em(5, COMECO_DE_DEZEMBRO);
        assert_eq!(relay.estado_em(COMECO_DE_DEZEMBRO).usados_no_mes, 5);
    }

    /// A configuração para a conta: nada sem chave e sem app; com eles, tudo
    /// menos o uso do mês.
    #[test]
    fn para_a_conta_leva_a_configuracao_e_nao_o_uso() {
        let dir = pasta();
        let relay = relay_em(&dir, "http://127.0.0.1:9");
        relay.aceitar(true).unwrap();
        relay.definir_teto_gb(42).unwrap();
        assert_eq!(relay.para_a_conta(), None, "só aceite e teto não vão");
        relay.configurar(ID, TOKEN).unwrap();
        relay.somar_uso_em(5 * GB, COMECO_DE_DEZEMBRO);
        let conta = relay.para_a_conta().unwrap();
        assert_eq!(conta.turn.as_ref().unwrap().id, ID);
        assert_eq!(conta.turn.as_ref().unwrap().segredo, TOKEN);
        assert_eq!(conta.sfu, None);
        assert_eq!(conta.aceite_relay, Some(VERSAO_DO_ACEITE));
        assert_eq!(conta.aceite_nuvem, None);
        assert_eq!(conta.teto_gb, Some(42));
        relay.esquecer_chave().unwrap();
        relay.configurar_sfu(ID, TOKEN).unwrap();
        let conta = relay.para_a_conta().unwrap();
        assert_eq!(conta.turn, None);
        assert_eq!(conta.sfu.as_ref().unwrap().id, ID);
        assert_eq!(conta.sfu.as_ref().unwrap().segredo, TOKEN);
    }

    /// O que vem da conta passa pela mesma conferência da tela: uma chave
    /// que não passa não entra, e o teto fica dentro dos limites. O uso do mês
    /// fica; apagado na conta, saem a chave e o app, e ficam o aceite e o teto.
    #[test]
    fn aplicar_da_conta_confere_e_apagar_tira_so_as_chaves() {
        let dir = pasta();
        let relay = relay_em(&dir, "http://127.0.0.1:9");
        relay.somar_uso_em(1234, COMECO_DE_DEZEMBRO);
        let chave = |id: &str, segredo: &str| {
            Some(ChaveDoCloudflare {
                id: id.to_owned(),
                segredo: segredo.to_owned(),
            })
        };
        relay
            .aplicar_da_conta(Some(&Cloudflare {
                turn: chave("id com espaço", TOKEN),
                sfu: chave(ID, "segredo com espaço"),
                aceite_relay: Some(VERSAO_DO_ACEITE),
                aceite_nuvem: Some(7),
                teto_gb: Some(u32::MAX),
            }))
            .unwrap();
        let estado = relay.estado_em(COMECO_DE_DEZEMBRO);
        assert!(!estado.configurado, "a chave torta não entrou");
        assert!(estado.aceito);
        assert_eq!(estado.teto_gb, TETO_MAXIMO_GB);
        assert_eq!(estado.usados_no_mes, 1234, "o uso do mês fica");
        assert!(!relay.estado_da_nuvem().configurado);
        assert!(!relay.estado_da_nuvem().aceito, "outra versão do texto");

        relay
            .aplicar_da_conta(Some(&Cloudflare {
                turn: chave(ID, TOKEN),
                sfu: chave(ID, TOKEN),
                aceite_relay: None,
                aceite_nuvem: None,
                teto_gb: Some(0),
            }))
            .unwrap();
        let estado = relay.estado_em(COMECO_DE_DEZEMBRO);
        assert!(estado.configurado);
        assert!(!estado.aceito, "o aceite retirado noutra máquina sai daqui");
        assert_eq!(estado.teto_gb, 1);
        assert_eq!(
            relay.para_a_conta().unwrap().teto_gb,
            Some(1),
            "o teto fora dos limites ficou guardado como veio"
        );
        assert!(relay.estado_da_nuvem().configurado);

        relay.aceitar(true).unwrap();
        relay.aplicar_da_conta(None).unwrap();
        let estado = relay.estado_em(COMECO_DE_DEZEMBRO);
        assert!(!estado.configurado);
        assert!(estado.aceito);
        assert_eq!(estado.teto_gb, 1);
        assert!(!relay.estado_da_nuvem().configurado);
        assert_eq!(relay.para_a_conta(), None);
    }

    #[test]
    fn esquecer_chaves_tira_a_chave_e_o_app_de_uma_vez() {
        let dir = pasta();
        let relay = relay_em(&dir, "http://127.0.0.1:9");
        relay.configurar(ID, TOKEN).unwrap();
        relay.configurar_sfu(ID, TOKEN).unwrap();
        relay.aceitar(true).unwrap();
        relay.esquecer_chaves().unwrap();
        assert_eq!(relay.para_a_conta(), None);
        assert!(relay.estado().aceito);
        let reaberto = relay_em(&dir, "http://127.0.0.1:9");
        assert_eq!(reaberto.para_a_conta(), None);
    }

    #[test]
    fn o_mes_e_o_do_relogio_em_utc() {
        assert_eq!(mes_de(0), "1970-01");
        assert_eq!(mes_de(1_709_208_000), "2024-02");
        assert_eq!(mes_de(FIM_DE_NOVEMBRO), "2026-11");
        assert_eq!(mes_de(COMECO_DE_DEZEMBRO), "2026-12");
        assert_eq!(mes_de(1_798_761_600), "2027-01");
        assert_eq!(mes_de(1_798_761_599), "2026-12");
    }

    #[test]
    fn tudo_volta_depois_de_reabrir() {
        let dir = pasta();
        {
            let relay = relay_em(&dir, "http://127.0.0.1:9");
            relay.configurar(ID, TOKEN).unwrap();
            relay.aceitar(true).unwrap();
            relay.definir_teto_gb(42).unwrap();
            relay.somar_uso_em(1234, COMECO_DE_DEZEMBRO);
        }
        let relay = relay_em(&dir, "http://127.0.0.1:9");
        let estado = relay.estado_em(COMECO_DE_DEZEMBRO);
        assert_eq!(
            estado,
            EstadoDoRelay {
                configurado: true,
                final_da_chave: Some("cdef".into()),
                aceito: true,
                teto_gb: 42,
                usados_no_mes: 1234,
                mes: "2026-12".into(),
            }
        );
    }

    #[test]
    fn quem_nunca_configurou_tem_o_teto_padrao_e_nada_mais() {
        let dir = pasta();
        let relay = relay_em(&dir, "http://127.0.0.1:9");
        let estado = relay.estado_em(COMECO_DE_DEZEMBRO);
        assert!(!estado.configurado && !estado.aceito);
        assert_eq!(estado.teto_gb, TETO_PADRAO_GB);
        assert_eq!(estado.final_da_chave, None);
        assert_eq!(estado.usados_no_mes, 0);
        // Abrir sem mexer não cria arquivo.
        assert!(std::fs::read_dir(&dir).unwrap().next().is_none());
    }

    #[test]
    fn o_teto_fica_dentro_dos_limites() {
        let dir = pasta();
        let relay = relay_em(&dir, "http://127.0.0.1:9");
        assert_eq!(relay.definir_teto_gb(0).unwrap(), 1);
        assert_eq!(relay.definir_teto_gb(1_000_000).unwrap(), TETO_MAXIMO_GB);
        assert_eq!(relay.definir_teto_gb(800).unwrap(), 800);
    }

    #[test]
    fn a_chave_colada_e_conferida() {
        let dir = pasta();
        let relay = relay_em(&dir, "http://127.0.0.1:9");
        assert_eq!(
            relay.configurar("  ", TOKEN),
            Err(ConfiguracaoRecusada::IdVazio)
        );
        assert_eq!(
            relay.configurar(ID, " "),
            Err(ConfiguracaoRecusada::TokenVazio)
        );
        for id in ["../x", "a/b", "a b", "a?b", "é"] {
            assert_eq!(
                relay.configurar(id, TOKEN),
                Err(ConfiguracaoRecusada::IdInvalido),
                "{id}"
            );
        }
        for token in ["a b", "a\nb", "é", &"x".repeat(1025)] {
            assert_eq!(
                relay.configurar(ID, token),
                Err(ConfiguracaoRecusada::TokenInvalido),
                "{token}"
            );
        }
        assert!(!relay.estado().configurado);
        // Espaço nas pontas é o que a cópia traz junto: sai.
        relay
            .configurar(&format!(" {ID}\n"), &format!("\t{TOKEN} "))
            .unwrap();
        assert_eq!(relay.estado().final_da_chave.as_deref(), Some("cdef"));
    }

    #[test]
    fn o_token_nao_aparece_no_estado_nem_no_debug() {
        let dir = pasta();
        let relay = relay_em(&dir, "http://127.0.0.1:9");
        relay.configurar(ID, TOKEN).unwrap();
        let estado = serde_json::to_string(&relay.estado()).unwrap();
        assert!(!estado.contains(TOKEN) && !estado.contains(ID), "{estado}");
        let credencial = CredencialTurn {
            urls: vec!["turn:x".into()],
            usuario: "u".into(),
            senha: "senha-secreta".into(),
        };
        assert!(!format!("{credencial:?}").contains("senha-secreta"));
        assert!(!format!("{:?}", Motivo::ChaveRecusada).contains(TOKEN));
    }

    #[test]
    fn esquecer_a_chave_tira_do_disco() {
        let dir = pasta();
        let relay = relay_em(&dir, "http://127.0.0.1:9");
        relay.configurar(ID, TOKEN).unwrap();
        relay.esquecer_chave().unwrap();
        assert!(!relay.estado().configurado);
        for entrada in std::fs::read_dir(&dir).unwrap() {
            let bytes = std::fs::read(entrada.unwrap().path()).unwrap();
            assert!(!String::from_utf8_lossy(&bytes).contains(TOKEN));
        }
    }

    #[test]
    fn um_aceite_de_texto_antigo_nao_vale() {
        let dir = pasta();
        let caminho = dir.join("relay-cloudflare");
        std::fs::write(&caminho, br#"{"aceite":0,"teto_gb":500}"#).unwrap();
        let relay = relay_em(&dir, "http://127.0.0.1:9");
        assert!(!relay.estado().aceito);
    }

    #[cfg(unix)]
    #[test]
    fn o_arquivo_com_a_chave_e_so_do_dono() {
        use std::os::unix::fs::PermissionsExt;
        let dir = pasta();
        let relay = relay_em(&dir, "http://127.0.0.1:9");
        relay.configurar(ID, TOKEN).unwrap();
        let modo = std::fs::metadata(dir.join("relay-cloudflare"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(modo & 0o077, 0, "{modo:o}");
    }
}
