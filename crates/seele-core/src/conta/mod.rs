//! A conta SEELE no aparelho (desenho da conta,
//! `docs/superpowers/specs/2026-12-01-conta-seele-design.md`; plano, parte C3).
//!
//! **Sem conta, tudo como hoje.** Nada aqui roda sem a pessoa pedir em
//! CONFIGURAÇÕES › CONTA, e uma queda do serviço de contas não toca em ligar,
//! hospedar nem entrar num servidor.
//!
//! - **A conta é a chave da identidade.** Criar usa a `identity.key` que o
//!   aparelho já tem (decisão D: o código não muda); entrar noutro aparelho
//!   traz **a mesma** chave, aberta do cofre com a senha (decisões 2 e 3).
//! - **A senha nunca sai daqui**: o Argon2id dela dá a chave de autenticação
//!   (o serviço guarda só o hash) e a do cofre (`seele_conta::senha`).
//! - **Trocar de pessoa é por inteiro e com aviso** (decisões C e G): entrar
//!   num aparelho que já é outra pessoa devolve [`Entrou::OutraPessoa`], e só
//!   [`Conta::confirmar_troca`] troca a chave — a antiga vai para o arquivo de
//!   identidades ([`identidades`]), nunca para o lixo.
//! - **Sair não troca de pessoa** (decisão H): apaga a sessão e a lista
//!   sincronizada deste aparelho; a `identity.key` fica.
//!
//! O estado da conta mora em `<home>/conta` (JSON, `0600`, gravado por troca
//! atômica, como a identidade): o endereço do serviço, o e-mail, a sessão e a
//! lista sincronizada (decisão L: só a linha 1, que é a dona do `home`).

pub mod aparencia_da_vps;
pub mod beta;
mod cliente;
pub mod efeitos;
pub mod identidades;
pub mod nomes;
pub mod premium;
#[cfg(test)]
pub(crate) mod servidor_falso;
pub mod sincronia;
pub mod vps;

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use serde::{Deserialize, Serialize};
use zeroize::Zeroize as _;

use seele_conta::api::{
    self, PedidoApagarConta, PedidoCriarConta, PedidoEntrar, PedidoTrocarSenha,
};
use seele_conta::listas::Lista;
use seele_conta::senha::{self, Parametros};
use seele_conta::{cofre, frase, Aleatorio};

pub use seele_conta::api::{Aparelho, MarcasDaConta};
pub use seele_conta::frase::{sugerir as sugerir_palavra, Frase, PALAVRAS_NA_FRASE};
pub use seele_conta::senha::PARAMETROS;
pub use seele_conta::{listas, Aleatorio as FonteDeAcaso};

use cliente::Cliente;

/// Um endereço de serviço que serve (`https://`, ou `http://` só neste
/// aparelho), sem a barra do fim: a régua do serviço de contas, usada também
/// pelos clientes da frota e do retransmissor do SEELE.
#[must_use]
pub(crate) fn url_que_serve(url: &str) -> Option<String> {
    cliente::url_valida(url)
}

/// O endereço do serviço de contas do projeto (`docs/implantar-contas.md`).
/// Quem sobe o próprio troca em CONFIGURAÇÕES › CONTA.
pub const URL_PADRAO: &str = "https://contas.seele.sh";

/// O nome do arquivo do estado da conta, no `home`.
pub const ARQUIVO: &str = "conta";

/// Quantas palavras a confirmação da frase pede, em posições sorteadas.
pub const PALAVRAS_PARA_CONFIRMAR: usize = 4;

/// O que muda de um aparelho para outro.
#[derive(Debug, Clone)]
pub struct ConfigDaConta {
    /// A pasta de dados desta linha (`SEELE_HOME`): o estado da conta mora
    /// nela.
    pub home: PathBuf,
    /// A pasta da identidade (ADR 0061): a `identity.key`, o id do aparelho e
    /// o arquivo de identidades.
    pub pasta_da_identidade: PathBuf,
    /// O endereço do serviço quando a pessoa não escolheu outro.
    pub url: String,
    /// O nome deste aparelho na lista de aparelhos da conta.
    pub aparelho: String,
    /// O custo do Argon2id: [`PARAMETROS`] fora dos testes. Tem de ser o mesmo
    /// em todo aparelho e na página, senão a senha não abre o cofre.
    pub parametros: Parametros,
}

/// Por que uma ação da conta não deu. [`ErroDaConta::codigo`] é o que a tela
/// lê para escolher a frase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroDaConta {
    /// O serviço de contas não respondeu (sem internet, ou ele fora do ar).
    SemRede,
    /// E-mail ou senha errados (o serviço não diz qual).
    Credenciais,
    /// Falta confirmar o e-mail.
    EmailNaoConfirmado,
    /// Esta identidade já tem conta: é entrar, e não criar.
    ContaExiste,
    /// O link ou o código de confirmação não vale (vencido, usado, errado).
    TokenInvalido,
    /// Tentativas demais: esperar um pouco.
    Limite,
    /// A sessão deste aparelho acabou (saiu por outro aparelho, trocou a
    /// senha, 90 dias sem uso): entrar de novo.
    SessaoVencida,
    /// A ação precisa de uma conta aberta neste aparelho.
    NaoEntrou,
    /// A sessão é de outra conta que a da identidade deste aparelho.
    OutraConta,
    /// Senha vazia.
    SenhaVazia,
    /// A frase não é de 24 palavras da lista, ou a checagem não fecha.
    Frase,
    /// O cofre não abriu, ou abriu com outra chave que a da conta.
    CofreNaoAbre,
    /// A conta passou do espaço que o serviço dá.
    Cota,
    /// O endereço do serviço não serve (tem de ser `https://`).
    Url,
    /// O disco recusou ler ou gravar o estado ou a identidade.
    Disco,
    /// Outro código do serviço, como veio.
    Servico(String),
}

impl ErroDaConta {
    /// O código estável, para a tela.
    #[must_use]
    pub fn codigo(&self) -> &str {
        match self {
            Self::SemRede => "sem_rede",
            Self::Credenciais => "credenciais",
            Self::EmailNaoConfirmado => "email_nao_confirmado",
            Self::ContaExiste => "conta_existe",
            Self::TokenInvalido => "token_invalido",
            Self::Limite => "limite",
            Self::SessaoVencida => "sessao_vencida",
            Self::NaoEntrou => "nao_entrou",
            Self::OutraConta => "outra_conta",
            Self::SenhaVazia => "senha_vazia",
            Self::Frase => "frase",
            Self::CofreNaoAbre => "cofre_nao_abre",
            Self::Cota => "cota",
            Self::Url => "url",
            Self::Disco => "disco",
            Self::Servico(codigo) => codigo,
        }
    }

    /// O erro de uma resposta do serviço.
    fn do_servico(status: u16, codigo: &str, com_sessao: bool) -> Self {
        match (status, codigo) {
            (_, "credenciais") => Self::Credenciais,
            (_, api::erros::EMAIL_NAO_CONFIRMADO) => Self::EmailNaoConfirmado,
            (_, "conta_existe") => Self::ContaExiste,
            (_, "token_invalido") => Self::TokenInvalido,
            (_, "limite") => Self::Limite,
            (_, "cota") => Self::Cota,
            (401, "nao_autorizado") if com_sessao => Self::SessaoVencida,
            (403, "nao_autorizado") => Self::OutraConta,
            (_, outro) => Self::Servico(outro.to_owned()),
        }
    }
}

impl std::fmt::Display for ErroDaConta {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.codigo())
    }
}

impl std::error::Error for ErroDaConta {}

/// O que entrar deu.
#[derive(Debug)]
pub enum Entrou {
    /// A conta é a pessoa deste aparelho: entrou.
    MesmaPessoa {
        /// Quantos **outros** aparelhos têm sessão aberta nesta conta. Mais de
        /// zero, a tela avisa que só um deve ficar recebendo ligações
        /// (decisão M, até o ponto novo ir ao ar).
        outros_aparelhos: usize,
    },
    /// Este aparelho já é outra pessoa (decisão C). Nada mudou ainda: a tela
    /// mostra [`TrocaPendente::resumo`] e confirma ou desiste.
    OutraPessoa(TrocaPendente),
}

/// Uma troca de pessoa esperando a confirmação (decisões C e G): a chave da
/// conta, já aberta do cofre, e a sessão.
///
/// **Não atravessa a webview**: sem `Serialize`, sem `Clone`, e o `Debug` não
/// mostra a chave. A casca a guarda em memória e devolve a
/// [`Conta::confirmar_troca`] ou a [`Conta::desistir_da_troca`].
pub struct TrocaPendente {
    identidade: [u8; 32],
    sessao: Option<String>,
    email: Option<String>,
    resumo: ResumoDaTroca,
}

impl TrocaPendente {
    /// O que a tela mostra antes de confirmar.
    #[must_use]
    pub fn resumo(&self) -> &ResumoDaTroca {
        &self.resumo
    }
}

impl Drop for TrocaPendente {
    fn drop(&mut self) {
        self.identidade.zeroize();
    }
}

impl std::fmt::Debug for TrocaPendente {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TrocaPendente")
            .field("resumo", &self.resumo)
            .finish_non_exhaustive()
    }
}

/// O que a tela de troca diz: quem este aparelho é agora e quem vai ser.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ResumoDaTroca {
    /// O código deste aparelho hoje.
    pub codigo_atual: String,
    /// O código da pessoa da conta (ou da frase).
    pub codigo_novo: String,
    /// Quantos outros aparelhos a conta tem com sessão aberta (zero sem
    /// conta, na recuperação pela frase).
    pub outros_aparelhos: usize,
}

/// O que a tela de CONFIGURAÇÕES › CONTA mostra. Nunca a sessão.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EstadoDaConta {
    /// O endereço do serviço em uso.
    pub url: String,
    /// Se é o do projeto.
    pub url_padrao: bool,
    /// O e-mail da conta deste aparelho (o que entrou, ou o que criou e falta
    /// confirmar).
    pub email: Option<String>,
    /// Se há uma sessão aberta neste aparelho.
    pub entrou: bool,
    /// O nome deste aparelho na conta.
    pub aparelho: String,
    /// O código deste aparelho.
    pub codigo: Option<String>,
    /// Quando a última sincronização deu certo, em ms Unix.
    pub sincronizado_em: Option<u64>,
}

/// O estado da conta no disco.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct EmDisco {
    /// O endereço que a pessoa escolheu; `None` é o padrão.
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    sessao: Option<String>,
    /// A lista sincronizada desta sessão.
    #[serde(default)]
    lista: Lista,
    #[serde(default)]
    sincronizado_em: Option<u64>,
}

fn valido(bytes: &[u8]) -> bool {
    serde_json::from_slice::<EmDisco>(bytes).is_ok()
}

/// A fonte de acaso do aparelho: o gerador do sistema (`rand`).
#[derive(Debug, Default, Clone, Copy)]
pub struct AcasoDoSistema;

impl Aleatorio for AcasoDoSistema {
    fn preencher(&mut self, destino: &mut [u8]) {
        for pedaco in destino.chunks_mut(32) {
            let sorteio = rand::random::<[u8; 32]>();
            let n = pedaco.len();
            pedaco.copy_from_slice(sorteio.get(..n).unwrap_or(&[]));
        }
    }
}

/// Agora, em ms Unix.
fn agora_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// A conta deste aparelho.
pub struct Conta {
    config: ConfigDaConta,
    caminho: PathBuf,
    disco: Mutex<EmDisco>,
    /// O Premium desta conta, **só na memória** ([`premium`]).
    premium: premium::NaMemoria,
}

impl std::fmt::Debug for Conta {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Conta")
            .field("home", &self.config.home)
            .finish_non_exhaustive()
    }
}

impl Conta {
    /// A conta deste aparelho, lida do disco (sem conta, um estado vazio).
    ///
    /// # Errors
    ///
    /// [`ErroDaConta::Disco`] com o arquivo ilegível e sem cópia válida.
    pub fn abrir(config: ConfigDaConta) -> Result<Self, ErroDaConta> {
        let caminho = config.home.join(ARQUIVO);
        let disco = crate::arquivo_local::ler(&caminho, valido)
            .map_err(|erro| {
                tracing::warn!(%erro, "o estado da conta não abriu");
                ErroDaConta::Disco
            })?
            .and_then(|bytes| serde_json::from_slice::<EmDisco>(&bytes).ok())
            .unwrap_or_default();
        Ok(Self {
            config,
            caminho,
            disco: Mutex::new(disco),
            premium: premium::NaMemoria::default(),
        })
    }

    fn travado(&self) -> MutexGuard<'_, EmDisco> {
        self.disco
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Aplica `mudar` a uma cópia, grava, e só então troca o estado.
    fn mudar(&self, mudar: impl FnOnce(&mut EmDisco)) -> Result<(), ErroDaConta> {
        let mut disco = self.travado();
        let mut novo = disco.clone();
        mudar(&mut novo);
        let bytes = serde_json::to_vec(&novo).map_err(|_| ErroDaConta::Disco)?;
        crate::arquivo_local::gravar(&self.caminho, &bytes, valido).map_err(|erro| {
            tracing::warn!(%erro, "o estado da conta não gravou");
            ErroDaConta::Disco
        })?;
        *disco = novo;
        Ok(())
    }

    fn url(&self) -> String {
        self.travado()
            .url
            .clone()
            .unwrap_or_else(|| self.config.url.clone())
    }

    fn cliente(&self) -> Result<Cliente, ErroDaConta> {
        Cliente::novo(&self.url())
    }

    fn sessao(&self) -> Result<String, ErroDaConta> {
        self.travado().sessao.clone().ok_or(ErroDaConta::NaoEntrou)
    }

    /// O arquivo da chave deste aparelho.
    fn arquivo_da_identidade(&self) -> PathBuf {
        self.config.pasta_da_identidade.join("identity.key")
    }

    /// A chave da identidade deste aparelho, criada se ainda não há (decisão
    /// D: sem identidade, criar a conta cria uma).
    fn identidade(&self) -> Result<[u8; 32], ErroDaConta> {
        crate::identity::load_or_create(&self.arquivo_da_identidade())
            .map(|chave| chave.to_bytes())
            .map_err(|erro| {
                tracing::warn!(erro = %format!("{erro:#}"), "a identidade não abriu");
                ErroDaConta::Disco
            })
    }

    /// O código deste aparelho (ADR 0060).
    ///
    /// # Errors
    ///
    /// [`ErroDaConta::Disco`] com a identidade ilegível.
    pub fn codigo(&self) -> Result<String, ErroDaConta> {
        Ok(codigo_da(&self.identidade()?))
    }

    /// O que a tela mostra.
    #[must_use]
    pub fn estado(&self) -> EstadoDaConta {
        let codigo = self.codigo().ok();
        let disco = self.travado();
        EstadoDaConta {
            url: disco.url.clone().unwrap_or_else(|| self.config.url.clone()),
            url_padrao: disco.url.is_none(),
            email: disco.email.clone(),
            entrou: disco.sessao.is_some(),
            aparelho: self.config.aparelho.clone(),
            codigo,
            sincronizado_em: disco.sincronizado_em,
        }
    }

    /// Troca o endereço do serviço (vazio volta ao padrão). Só sem sessão: a
    /// sessão é de um serviço.
    ///
    /// # Errors
    ///
    /// [`ErroDaConta::Url`] para um endereço que não serve; o de sempre com
    /// sessão aberta não muda.
    pub fn definir_url(&self, url: &str) -> Result<EstadoDaConta, ErroDaConta> {
        let nova = if url.trim().is_empty() {
            None
        } else {
            Some(cliente::url_valida(url).ok_or(ErroDaConta::Url)?)
        };
        if self.travado().sessao.is_some() && nova.as_deref() != Some(self.url().as_str()) {
            return Err(ErroDaConta::Url);
        }
        self.mudar(|disco| disco.url = nova)?;
        Ok(self.estado())
    }

    /// Deriva as chaves da senha fora do executor (o Argon2id de produção leva
    /// um segundo e 64 MiB).
    async fn derivar(
        &self,
        senha_: &str,
        sal: [u8; 16],
    ) -> Result<senha::ChavesDaSenha, ErroDaConta> {
        if senha_.is_empty() {
            return Err(ErroDaConta::SenhaVazia);
        }
        let senha_ = zeroize::Zeroizing::new(senha_.to_owned());
        let parametros = self.config.parametros;
        tokio::task::spawn_blocking(move || senha::derivar_com(&senha_, &sal, parametros))
            .await
            .map_err(|_| ErroDaConta::Disco)?
            .map_err(|erro| match erro {
                senha::ErroDaSenha::Vazia => ErroDaConta::SenhaVazia,
                senha::ErroDaSenha::Parametros => ErroDaConta::Disco,
            })
    }

    /// Cria a conta com a identidade deste aparelho (decisão D) e manda o
    /// e-mail de confirmação. Não entra: entrar exige o e-mail confirmado.
    ///
    /// # Errors
    ///
    /// [`ErroDaConta::ContaExiste`] quando esta identidade já tem conta; os
    /// de rede e de limite do serviço.
    pub async fn criar(&self, email: &str, senha_: &str) -> Result<(), ErroDaConta> {
        let email = email.trim();
        let identidade = zeroize::Zeroizing::new(self.identidade()?);
        let mut acaso = AcasoDoSistema;
        let sal = senha::novo_sal(&mut acaso);
        let chaves = self.derivar(senha_, sal).await?;
        let selado = cofre::selar(&chaves.cofre, &identidade, &mut acaso);
        let cliente = self.cliente()?;
        let desafio = cliente.desafio().await?;
        let pedido = PedidoCriarConta::assinar(
            &identidade,
            email.to_owned(),
            sal.into(),
            chaves.auth.into(),
            selado.try_into().map_err(|_| ErroDaConta::CofreNaoAbre)?,
            desafio,
        );
        cliente.criar(&pedido).await?;
        self.mudar(|disco| disco.email = Some(email.to_owned()))
    }

    /// Confirma o e-mail pelo link do e-mail, colado inteiro, ou só o token.
    ///
    /// # Errors
    ///
    /// [`ErroDaConta::TokenInvalido`], e os de rede.
    pub async fn confirmar(&self, link_ou_token: &str) -> Result<(), ErroDaConta> {
        let texto = link_ou_token.trim();
        let token = texto
            .split_once("token=")
            .map_or(texto, |(_, depois)| depois)
            .split(['&', '#', ' '])
            .next()
            .unwrap_or_default();
        if token.is_empty() {
            return Err(ErroDaConta::TokenInvalido);
        }
        self.cliente()?.confirmar(token).await
    }

    /// Entra na conta com e-mail e senha.
    ///
    /// Se a chave do cofre é a deste aparelho, entra
    /// ([`Entrou::MesmaPessoa`]). Se não, nada muda ainda e volta a troca
    /// para a tela confirmar ([`Entrou::OutraPessoa`], decisão C).
    ///
    /// # Errors
    ///
    /// [`ErroDaConta::Credenciais`], [`ErroDaConta::EmailNaoConfirmado`],
    /// [`ErroDaConta::CofreNaoAbre`], e os de rede.
    pub async fn entrar(&self, email: &str, senha_: &str) -> Result<Entrou, ErroDaConta> {
        let email = email.trim();
        let cliente = self.cliente()?;
        let sal = cliente.sal(email).await?;
        let chaves = self.derivar(senha_, *sal.bytes()).await?;
        let resposta = cliente
            .entrar(&PedidoEntrar {
                email: email.to_owned(),
                auth: chaves.auth.into(),
                aparelho: self.config.aparelho.clone(),
            })
            .await?;
        let aberta = match cofre::abrir_e_conferir(
            &chaves.cofre,
            resposta.cofre.bytes(),
            &resposta.chave_publica,
        ) {
            Ok(aberta) => aberta,
            Err(_) => {
                let _ = cliente.sair(&resposta.sessao).await;
                return Err(ErroDaConta::CofreNaoAbre);
            }
        };
        let aberta = zeroize::Zeroizing::new(aberta);
        let outros = self.outros_aparelhos(&cliente, &resposta.sessao).await;
        let deste = self.identidade()?;
        if *aberta == deste {
            self.mudar(|disco| {
                disco.email = Some(email.to_owned());
                disco.sessao = Some(resposta.sessao.clone());
                disco.lista = Lista::default();
                disco.sincronizado_em = None;
            })?;
            return Ok(Entrou::MesmaPessoa {
                outros_aparelhos: outros,
            });
        }
        Ok(Entrou::OutraPessoa(TrocaPendente {
            identidade: *aberta,
            sessao: Some(resposta.sessao),
            email: Some(email.to_owned()),
            resumo: ResumoDaTroca {
                codigo_atual: codigo_da(&deste),
                codigo_novo: codigo_da(&aberta),
                outros_aparelhos: outros,
            },
        }))
    }

    /// Quantos aparelhos além deste têm sessão aberta. Na dúvida (a lista não
    /// veio), zero: o aviso é conveniência.
    async fn outros_aparelhos(&self, cliente: &Cliente, sessao: &str) -> usize {
        cliente
            .aparelhos(sessao)
            .await
            .map_or(0, |lista| lista.aparelhos.len().saturating_sub(1))
    }

    /// Confirma a troca de pessoa (decisões C, G): a chave deste aparelho vai
    /// para o arquivo de identidades, a da conta entra no lugar, e a sessão
    /// (se veio de entrar) fica valendo.
    ///
    /// Os servidores que este aparelho hospeda passam para a pessoa nova na
    /// próxima subida (quem hospeda é declarado dono a cada subida, ADR 0064):
    /// a casca os lista na tela antes de chamar isto. Amigos e servidores
    /// guardados ficam, e somam às listas da conta na sincronização.
    ///
    /// # Errors
    ///
    /// [`ErroDaConta::Disco`] se o arquivo ou a chave nova não gravaram; nesse
    /// caso a chave de antes continua valendo.
    pub fn confirmar_troca(&self, troca: TrocaPendente) -> Result<EstadoDaConta, ErroDaConta> {
        let pasta = identidades::PastaDaIdentidade::nova(&self.config.pasta_da_identidade);
        pasta.trocar_para(&troca.identidade).map_err(|erro| {
            tracing::warn!(erro = %format!("{erro:#}"), "a troca de identidade não gravou");
            ErroDaConta::Disco
        })?;
        let sessao = troca.sessao.clone();
        let email = troca.email.clone();
        self.mudar(|disco| {
            if sessao.is_some() {
                disco.email = email;
            }
            disco.sessao = sessao;
            disco.lista = Lista::default();
            disco.sincronizado_em = None;
        })?;
        Ok(self.estado())
    }

    /// Desiste da troca: a sessão que entrar abriu é encerrada no serviço.
    pub async fn desistir_da_troca(&self, troca: TrocaPendente) {
        if let Some(sessao) = troca.sessao.as_deref() {
            if let Ok(cliente) = self.cliente() {
                let _ = cliente.sair(sessao).await;
            }
        }
    }

    /// Sai da conta neste aparelho (decisão H): encerra a sessão no serviço
    /// (se ele responder) e apaga a sessão e a lista daqui. A identidade fica.
    ///
    /// # Errors
    ///
    /// [`ErroDaConta::Disco`] se o estado não gravou.
    pub async fn sair(&self) -> Result<EstadoDaConta, ErroDaConta> {
        if let Ok(sessao) = self.sessao() {
            if let Ok(cliente) = self.cliente() {
                if let Err(erro) = cliente.sair(&sessao).await {
                    tracing::info!(
                        erro = erro.codigo(),
                        "a sessão não foi encerrada no serviço"
                    );
                }
            }
        }
        self.esquecer_sessao()?;
        Ok(self.estado())
    }

    fn esquecer_sessao(&self) -> Result<(), ErroDaConta> {
        self.mudar(|disco| {
            disco.sessao = None;
            disco.lista = Lista::default();
            disco.sincronizado_em = None;
        })
    }

    /// Uma ação com a sessão; a sessão vencida é esquecida aqui (a tela volta
    /// a ENTRAR).
    fn vencida<T>(&self, resultado: Result<T, ErroDaConta>) -> Result<T, ErroDaConta> {
        if resultado.as_ref().err() == Some(&ErroDaConta::SessaoVencida) {
            let _ = self.esquecer_sessao();
        }
        resultado
    }

    /// Os aparelhos com sessão aberta nesta conta.
    ///
    /// # Errors
    ///
    /// [`ErroDaConta::NaoEntrou`], [`ErroDaConta::SessaoVencida`], e os de
    /// rede.
    pub async fn aparelhos(&self) -> Result<Vec<Aparelho>, ErroDaConta> {
        let sessao = self.sessao()?;
        let resposta = self.cliente()?.aparelhos(&sessao).await;
        self.vencida(resposta).map(|r| r.aparelhos)
    }

    /// **A espera longa da conta** (`GET /v1/eventos`, desde a 2.0.7): sem
    /// marcas, as de agora, na hora; com elas, as de agora assim que alguma
    /// andar (o perfil trocado no painel ou noutro aparelho, a aparência de um
    /// servidor na VPS, o plano), ou as mesmas depois de 25 s. Quem chama
    /// compara e sincroniza; o serviço não lê as listas.
    ///
    /// # Errors
    ///
    /// [`ErroDaConta::NaoEntrou`], [`ErroDaConta::SessaoVencida`] (a sessão
    /// é esquecida, como nas outras rotas), e os de rede; um serviço antigo,
    /// sem a rota, responde `http_404`.
    pub async fn esperar_mudanca(
        &self,
        tem: Option<&MarcasDaConta>,
    ) -> Result<MarcasDaConta, ErroDaConta> {
        let sessao = self.sessao()?;
        let resposta = self.cliente()?.eventos(&sessao, tem).await;
        self.vencida(resposta)
    }

    /// Encerra um aparelho pela lista: só corta a sincronização dele (decisão
    /// H). Quem tem o aparelho continua com a chave.
    ///
    /// # Errors
    ///
    /// Os mesmos de [`Conta::aparelhos`].
    pub async fn encerrar_aparelho(&self, id: &str) -> Result<Vec<Aparelho>, ErroDaConta> {
        let sessao = self.sessao()?;
        let resposta = self.cliente()?.encerrar_aparelho(&sessao, id).await;
        self.vencida(resposta)?;
        self.aparelhos().await
    }

    /// Troca a senha da conta deste aparelho. Quem autoriza é a chave da
    /// identidade (o contrato); a sessão daqui fica, as outras caem.
    ///
    /// # Errors
    ///
    /// [`ErroDaConta::NaoEntrou`], [`ErroDaConta::SenhaVazia`], e os de rede.
    pub async fn trocar_senha(&self, nova: &str) -> Result<(), ErroDaConta> {
        let sessao = self.sessao()?;
        let identidade = zeroize::Zeroizing::new(self.identidade()?);
        let resposta = self
            .trocar_senha_com(&identidade, nova, Some(&sessao))
            .await;
        self.vencida(resposta)
    }

    async fn trocar_senha_com(
        &self,
        identidade: &[u8; 32],
        nova: &str,
        sessao: Option<&str>,
    ) -> Result<(), ErroDaConta> {
        let mut acaso = AcasoDoSistema;
        let sal = senha::novo_sal(&mut acaso);
        let chaves = self.derivar(nova, sal).await?;
        let selado = cofre::selar(&chaves.cofre, identidade, &mut acaso);
        let cliente = self.cliente()?;
        let desafio = cliente.desafio().await?;
        let pedido = PedidoTrocarSenha::assinar(
            identidade,
            sal.into(),
            chaves.auth.into(),
            selado.try_into().map_err(|_| ErroDaConta::CofreNaoAbre)?,
            desafio,
        );
        cliente.trocar_senha(&pedido, sessao).await
    }

    /// «Esqueci a senha» (decisões B, I): as 24 palavras dão a chave, e a
    /// chave assina a senha nova. Depois é entrar com ela (que diz se este
    /// aparelho é outra pessoa).
    ///
    /// # Errors
    ///
    /// [`ErroDaConta::Frase`], [`ErroDaConta::SenhaVazia`], e os de rede.
    pub async fn nova_senha_pela_frase(
        &self,
        palavras: &str,
        nova: &str,
    ) -> Result<(), ErroDaConta> {
        let chave = zeroize::Zeroizing::new(frase::ler(palavras).map_err(|_| ErroDaConta::Frase)?);
        self.trocar_senha_com(&chave, nova, None).await
    }

    /// Recuperar a identidade pela frase, **sem conta** (desenho, item 4):
    /// devolve a troca para a tela confirmar, ou `None` se a frase já é a
    /// deste aparelho.
    ///
    /// # Errors
    ///
    /// [`ErroDaConta::Frase`], [`ErroDaConta::Disco`].
    pub fn recuperar_pela_frase(
        &self,
        palavras: &str,
    ) -> Result<Option<TrocaPendente>, ErroDaConta> {
        let chave = zeroize::Zeroizing::new(frase::ler(palavras).map_err(|_| ErroDaConta::Frase)?);
        let deste = self.identidade()?;
        if *chave == deste {
            return Ok(None);
        }
        Ok(Some(TrocaPendente {
            identidade: *chave,
            sessao: None,
            email: None,
            resumo: ResumoDaTroca {
                codigo_atual: codigo_da(&deste),
                codigo_novo: codigo_da(&chave),
                outros_aparelhos: 0,
            },
        }))
    }

    /// A frase de 24 palavras da identidade deste aparelho, para mostrar em
    /// blocos (decisão 4). Só sob pedido explícito, depois do aviso da tela.
    ///
    /// # Errors
    ///
    /// [`ErroDaConta::Disco`] com a identidade ilegível.
    pub fn frase(&self) -> Result<Frase, ErroDaConta> {
        Ok(Frase::da_chave(&self.identidade()?))
    }

    /// As posições (de 1 a 24) que a confirmação da frase pede.
    #[must_use]
    pub fn posicoes_para_confirmar() -> Vec<usize> {
        frase::sortear_posicoes(&mut AcasoDoSistema, PALAVRAS_PARA_CONFIRMAR)
    }

    /// Confere as palavras digitadas nas posições pedidas.
    ///
    /// # Errors
    ///
    /// [`ErroDaConta::Disco`] com a identidade ilegível.
    pub fn conferir_frase(&self, respostas: &[(usize, String)]) -> Result<bool, ErroDaConta> {
        Ok(!respostas.is_empty() && self.frase()?.conferir(respostas))
    }

    /// «Remover minha identidade deste aparelho» (decisão H): a chave vai para
    /// o arquivo de identidades e nasce outra (um código novo). Sai da conta,
    /// porque a pessoa deste aparelho deixou de ser a dela.
    ///
    /// # Errors
    ///
    /// [`ErroDaConta::Disco`].
    pub async fn remover_identidade(&self) -> Result<EstadoDaConta, ErroDaConta> {
        let _ = self.sair().await?;
        let nova = zeroize::Zeroizing::new(rand::random::<[u8; 32]>());
        identidades::PastaDaIdentidade::nova(&self.config.pasta_da_identidade)
            .trocar_para(&nova)
            .map_err(|_| ErroDaConta::Disco)?;
        Ok(self.estado())
    }

    /// Exporta o que o serviço tem da conta (LGPD), como ele mandou.
    ///
    /// # Errors
    ///
    /// [`ErroDaConta::NaoEntrou`], e os de rede.
    pub async fn exportar(&self) -> Result<String, ErroDaConta> {
        let sessao = self.sessao()?;
        let resposta = self.cliente()?.exportar(&sessao).await;
        let valor = self.vencida(resposta)?;
        serde_json::to_string_pretty(&valor).map_err(|_| ErroDaConta::Disco)
    }

    /// Apaga a conta no serviço, assinado pela chave deste aparelho, e sai.
    /// A identidade fica: a pessoa continua sendo ela, sem conta.
    ///
    /// # Errors
    ///
    /// [`ErroDaConta::NaoEntrou`], e os de rede.
    pub async fn apagar(&self) -> Result<EstadoDaConta, ErroDaConta> {
        let sessao = self.sessao()?;
        let identidade = zeroize::Zeroizing::new(self.identidade()?);
        let cliente = self.cliente()?;
        let desafio = cliente.desafio().await?;
        let pedido = PedidoApagarConta::assinar(&identidade, desafio);
        let resposta = cliente.apagar(&pedido, Some(&sessao)).await;
        self.vencida(resposta)?;
        self.mudar(|disco| {
            disco.sessao = None;
            disco.email = None;
            disco.lista = Lista::default();
            disco.sincronizado_em = None;
        })?;
        Ok(self.estado())
    }

    /// Uma rodada de sincronização das listas ([`sincronia`]): traz o que
    /// mudou na conta e aplica em `fontes`, compara, e leva o que mudou aqui.
    ///
    /// # Errors
    ///
    /// [`ErroDaConta::NaoEntrou`], [`ErroDaConta::SessaoVencida`] (a sessão é
    /// esquecida), [`ErroDaConta::Disco`] se as fontes não leram ou gravaram
    /// (nada é levado), e os de rede.
    pub async fn sincronizar(
        &self,
        fontes: &mut (dyn sincronia::FontesLocais + Send),
    ) -> Result<sincronia::Sincronizou, ErroDaConta> {
        let sessao = self.sessao()?;
        let identidade = zeroize::Zeroizing::new(self.identidade()?);
        let chave = listas::ChaveDasListas::da_identidade(&identidade);
        let cliente = self.cliente()?;
        let mut lista = self.travado().lista.clone();
        let antes: std::collections::BTreeMap<String, listas::Conteudo> = lista
            .itens()
            .map(|(id, conteudo)| (id.to_owned(), conteudo.clone()))
            .collect();
        let resposta = cliente.listas(&sessao, lista.versao()).await;
        let resposta = self.vencida(resposta)?;
        let juntou = lista.juntar(&chave, &resposta);
        let (chegou, saiu) = sincronia::mudancas(&lista, &antes, &juntou.mudaram, fontes);
        let falha_de_disco = |erro: anyhow::Error| {
            tracing::warn!(erro = %format!("{erro:#}"), "as listas locais não leram ou gravaram");
            ErroDaConta::Disco
        };
        let imagens = seele_conta::imagens::ChaveDasImagens::das_listas(&chave);
        // O perfil inteiro que chegou: as imagens que este aparelho não tem
        // vêm do cofre antes de aplicar. Sem rede no meio, a rodada para aqui,
        // sem gravar nada, e a próxima tenta de novo.
        for conteudo in &chegou {
            if let listas::Conteudo::PerfilCompleto(perfil) = conteudo {
                self.baixar_imagens(&cliente, &sessao, &imagens, perfil, fontes)
                    .await?;
            }
        }
        fontes.aplicar(&chegou, &saiu).map_err(falha_de_disco)?;
        // As imagens do perfil daqui que a conta ainda não tem sobem antes do
        // item que aponta para elas.
        let ids_na_conta = sincronia::ids_da_lista(&lista);
        let (ids, subidas, perfil_falhou) = self
            .subir_imagens(&cliente, &sessao, &imagens, &ids_na_conta, fontes)
            .await?;
        sincronia::comparar(
            &mut lista,
            &chave,
            fontes,
            agora_ms(),
            &self.config.aparelho,
            &ids,
        )
        .map_err(falha_de_disco)?;
        let envio = lista
            .para_enviar(&chave, &mut AcasoDoSistema)
            .map_err(|_| ErroDaConta::Servico("grande_demais".to_owned()))?;
        let levou = envio.pedido.itens.len();
        if levou > 0 {
            let gravou = cliente.gravar_listas(&sessao, &envio.pedido).await;
            let gravou = match self.vencida(gravou) {
                Ok(gravou) => gravou,
                Err(erro) => {
                    // O item não foi: as imagens que subiram para ele sobram.
                    self.apagar_imagens(&cliente, &sessao, &subidas).await;
                    return Err(erro);
                }
            };
            lista.enviado(&envio, &gravou);
        }
        // Gravado o item novo, as imagens que ele deixou de usar saem do
        // cofre (e as que subiram e não entraram nele, também).
        let usadas = sincronia::ids_da_lista(&lista);
        let sobrando: Vec<String> = ids_na_conta
            .values()
            .chain(subidas.iter())
            .filter(|id| !usadas.values().any(|usada| usada == *id))
            .cloned()
            .collect();
        self.apagar_imagens(&cliente, &sessao, &sobrando).await;
        let agora = agora_ms();
        let perfil_completo = fontes.perfil_completo_que_chegou();
        let perfil = fontes
            .perfil_que_chegou()
            .filter(|_| perfil_antigo_e_mais_novo(&lista, &chave));
        self.mudar(|disco| {
            disco.lista = lista;
            disco.sincronizado_em = Some(agora);
        })?;
        Ok(sincronia::Sincronizou {
            trouxe: chegou.len().saturating_add(saiu.len()),
            levou,
            ilegiveis: juntou.ilegiveis.len(),
            perfil,
            perfil_completo,
            perfil_falhou,
            cloudflare: fontes.cloudflare_mudou(),
            preferencias: fontes.preferencias_que_chegaram(),
        })
    }

    /// Baixa do cofre as imagens do perfil que este aparelho não tem, abre e
    /// confere cada uma contra o sha256 do perfil, e as entrega às fontes.
    /// Uma imagem que não está no cofre, não abre ou não é a do perfil fica
    /// de fora (dito no registro): o perfil chega sem ela.
    async fn baixar_imagens(
        &self,
        cliente: &Cliente,
        sessao: &str,
        chave: &seele_conta::imagens::ChaveDasImagens,
        perfil: &listas::PerfilCompleto,
        fontes: &mut (dyn sincronia::FontesLocais + Send),
    ) -> Result<(), ErroDaConta> {
        for imagem in perfil.imagens() {
            if fontes.tem_imagem(&imagem.sha256) {
                continue;
            }
            if !seele_conta::imagens::id_valido(&imagem.id) {
                tracing::warn!("uma imagem do perfil da conta tem um id que não é do cofre");
                continue;
            }
            let cifrado = match cliente.ler_imagem(sessao, &imagem.id).await {
                Ok(cifrado) => cifrado,
                Err(ErroDaConta::Servico(codigo)) if codigo == "nao_encontrado" => {
                    tracing::warn!("uma imagem do perfil da conta não está no cofre");
                    continue;
                }
                Err(erro) => return self.vencida(Err(erro)),
            };
            match seele_conta::imagens::abrir(chave, &cifrado) {
                Ok(aberta) if aberta.sha256 == imagem.sha256 => {
                    fontes
                        .guardar_imagem(&imagem.sha256, &aberta.bytes)
                        .map_err(|erro| {
                            tracing::warn!(erro = %format!("{erro:#}"), "a imagem do perfil não gravou");
                            ErroDaConta::Disco
                        })?;
                }
                Ok(_) => tracing::warn!("uma imagem do cofre não é a que o perfil da conta diz"),
                Err(erro) => tracing::warn!(?erro, "uma imagem do cofre não abriu"),
            }
        }
        Ok(())
    }

    /// Sobe ao cofre as imagens do perfil daqui que a conta ainda não tem
    /// (`ids_na_conta`, por sha256). Devolve os ids por sha256 para o item,
    /// os ids que subiram agora, e a falha do perfil, se uma imagem não subiu:
    /// então o perfil sai desta rodada (o resto das listas segue) e o que
    /// subiu para ele é apagado. Na cota, as imagens que nenhum perfil usa
    /// (de uma corrida entre dois aparelhos) saem antes de tentar de novo.
    async fn subir_imagens(
        &self,
        cliente: &Cliente,
        sessao: &str,
        chave: &seele_conta::imagens::ChaveDasImagens,
        ids_na_conta: &std::collections::BTreeMap<String, String>,
        fontes: &mut (dyn sincronia::FontesLocais + Send),
    ) -> Result<
        (
            std::collections::BTreeMap<String, String>,
            Vec<String>,
            Option<String>,
        ),
        ErroDaConta,
    > {
        let mut ids = ids_na_conta.clone();
        let mut subidas = Vec::new();
        let Some(local) = fontes.perfil_completo() else {
            return Ok((ids, subidas, None));
        };
        let mut limpou = false;
        let mut falha = None;
        for imagem in local.imagens() {
            if ids.contains_key(&imagem.sha256) {
                continue;
            }
            let Some(bytes) = fontes.imagem(&imagem.sha256) else {
                falha = Some("imagem_sumiu".to_owned());
                break;
            };
            let selada =
                match seele_conta::imagens::selar(chave, &imagem.tipo, &bytes, &mut AcasoDoSistema)
                {
                    Ok(selada) => selada,
                    Err(erro) => {
                        tracing::warn!(?erro, "uma imagem do perfil não selou");
                        falha = Some("imagem_invalida".to_owned());
                        break;
                    }
                };
            let id = seele_conta::imagens::novo_id(&mut AcasoDoSistema);
            let mut gravou = cliente
                .gravar_imagem(sessao, &id, selada.cifrado.clone())
                .await;
            if gravou == Err(ErroDaConta::Cota) && !limpou {
                limpou = true;
                let usadas: Vec<String> = ids.values().chain(subidas.iter()).cloned().collect();
                self.limpar_imagens_soltas(cliente, sessao, &usadas).await;
                gravou = cliente.gravar_imagem(sessao, &id, selada.cifrado).await;
            }
            match gravou {
                Ok(()) => {
                    ids.insert(imagem.sha256.clone(), id.clone());
                    subidas.push(id);
                }
                Err(ErroDaConta::SessaoVencida) => {
                    self.apagar_imagens(cliente, sessao, &subidas).await;
                    return self.vencida(Err(ErroDaConta::SessaoVencida));
                }
                Err(erro) => {
                    tracing::info!(erro = %erro, "uma imagem do perfil não subiu ao cofre");
                    falha = Some(erro.codigo().to_owned());
                    break;
                }
            }
        }
        if falha.is_some() {
            fontes.sem_perfil_completo();
            self.apagar_imagens(cliente, sessao, &subidas).await;
            subidas.clear();
            return Ok((ids_na_conta.clone(), subidas, falha));
        }
        Ok((ids, subidas, None))
    }

    /// Apaga imagens do cofre, sem parar a rodada: uma que não sai fica para
    /// a limpeza da cota ([`Self::limpar_imagens_soltas`]).
    async fn apagar_imagens(&self, cliente: &Cliente, sessao: &str, ids: &[String]) {
        for id in ids {
            match cliente.apagar_imagem(sessao, id).await {
                Ok(()) => {}
                Err(ErroDaConta::Servico(codigo)) if codigo == "nao_encontrado" => {}
                Err(erro) => {
                    tracing::info!(erro = %erro, "uma imagem velha do perfil ficou no cofre")
                }
            }
        }
    }

    /// A cota do cofre encheu: as imagens que nenhum perfil usa (`usadas`)
    /// saem. A lista do cofre vem do `GET /v1/exportar`, a única rota que a
    /// dá; é rara (só na cota), então o custo dela não pesa.
    async fn limpar_imagens_soltas(&self, cliente: &Cliente, sessao: &str, usadas: &[String]) {
        let Ok(exportado) = cliente.exportar(sessao).await else {
            return;
        };
        let soltas: Vec<String> = exportado
            .get("imagens")
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|imagem| imagem.get("id").and_then(serde_json::Value::as_str))
            .filter(|id| !usadas.iter().any(|usada| usada == id))
            .map(ToOwned::to_owned)
            .collect();
        self.apagar_imagens(cliente, sessao, &soltas).await;
    }

    /// Os servidores da conta, como a última sincronização os deixou: os
    /// visitados em qualquer aparelho e os hospedados («hospedado no PC X»).
    #[must_use]
    pub fn servidores_da_conta(&self) -> Vec<listas::Servidor> {
        self.travado()
            .lista
            .itens()
            .filter_map(|(_, conteudo)| match conteudo {
                listas::Conteudo::Servidor(servidor) => Some(servidor.clone()),
                _ => None,
            })
            .collect()
    }

    /// O `home` desta conta.
    #[must_use]
    pub fn home(&self) -> &Path {
        &self.config.home
    }
}

/// O perfil antigo (só o nome) mudou depois do perfil inteiro? É o caso de um
/// app 2.0.1, que só conhece o antigo, trocar o nome: o nome dele vale por
/// cima. Sem perfil inteiro na conta, vale o antigo.
fn perfil_antigo_e_mais_novo(lista: &Lista, chave: &listas::ChaveDasListas) -> bool {
    let quando = |conteudo: listas::Conteudo| {
        lista
            .registro(&chave.id_do_item(&conteudo))
            .filter(|r| r.conteudo.is_some())
            .map(|r| r.mudado_em)
    };
    let antigo = quando(listas::Conteudo::Perfil(listas::Perfil {
        nome: None,
        avatar: None,
        banner: None,
    }));
    let inteiro = quando(listas::Conteudo::PerfilCompleto(listas::PerfilCompleto {
        revisao: 0,
        nome_exibido: String::new(),
        pronomes: String::new(),
        status: String::new(),
        bio: String::new(),
        cor: String::new(),
        efeito: String::new(),
        foto: None,
        capa: None,
    }));
    match (antigo, inteiro) {
        (Some(antigo), Some(inteiro)) => antigo > inteiro,
        _ => true,
    }
}

/// O código de uma chave (ADR 0060), como texto.
fn codigo_da(identidade: &[u8; 32]) -> String {
    let publica = ed25519_dalek::SigningKey::from_bytes(identidade)
        .verifying_key()
        .to_bytes();
    crate::Codigo::da_chave(&publica).to_string()
}
