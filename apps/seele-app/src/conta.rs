//! CONFIGURAÇÕES › CONTA (desenho da conta; plano, parte C3), do lado da casca.
//!
//! A regra mora em `seele_core::conta` (pela `seele_ffi::conta`, ADR 0002);
//! aqui ficam a instância única do app, a troca de pessoa esperando a
//! confirmação, o que só a casca sabe (os servidores hospedados aqui, o perfil
//! padrão, o nome deste aparelho) e a tradução para o que a tela lê.
//!
//! **A chave nunca atravessa a webview.** A troca pendente (a chave da conta,
//! aberta do cofre) fica aqui, em memória; a tela só vê o resumo. A frase de
//! 24 palavras é a exceção que o desenho pede (decisão 4): ela vai à tela só
//! por [`frase_em_blocos`], quando a pessoa pede para vê-la, depois do aviso.

use std::path::Path;
use std::sync::{Arc, Mutex};

use seele_ffi::conta::identidades::{IdentidadeArquivada, PastaDaIdentidade};
use seele_ffi::conta::listas::{
    Imagem as ImagemDaConta, Perfil, PerfilCompleto, Servidor as ServidorDaLista,
};
use seele_ffi::conta::sincronia::{FontesDaLinha, Sincronizou};
use seele_ffi::conta::{Conta, EstadoDaConta, ResumoDaTroca, TrocaPendente};
use seele_ffi::preferences::EfeitosDosOutros;
use seele_ffi::relay_cloudflare::RelayCloudflare;

/// A conta deste app, aberta uma vez e dividida entre os comandos.
#[derive(Default)]
pub(crate) struct ContaDoApp {
    conta: Mutex<Option<Arc<Conta>>>,
    /// A troca de pessoa esperando o «trocar» da tela (decisões C, G).
    troca: Mutex<Option<TrocaPendente>>,
    /// Uma sincronização de cada vez: duas rodadas ao mesmo tempo levariam o
    /// mesmo item duas vezes.
    sincronia: tokio::sync::Mutex<()>,
}

/// O código de uma falha, para a tela escolher a frase (`FRASES_DA_CONTA.erros`).
pub(crate) fn codigo(erro: &seele_ffi::conta::ErroDaConta) -> String {
    erro.codigo().to_owned()
}

impl ContaDoApp {
    /// A conta, aberta na primeira vez que alguém pede.
    ///
    /// # Errors
    ///
    /// `"disco"` com o estado ilegível.
    pub(crate) fn conta(&self, config: &str) -> Result<Arc<Conta>, String> {
        let mut aberta = self
            .conta
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(conta) = aberta.as_ref() {
            return Ok(Arc::clone(conta));
        }
        let conta =
            Arc::new(seele_ffi::abrir_conta(config, &nome_do_aparelho()).map_err(|e| codigo(&e))?);
        *aberta = Some(Arc::clone(&conta));
        Ok(conta)
    }

    /// Guarda a troca pendente (a anterior, se havia, é largada).
    pub(crate) fn guardar_troca(&self, troca: TrocaPendente) {
        *self
            .troca
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(troca);
    }

    /// Tira a troca pendente.
    pub(crate) fn tirar_troca(&self) -> Option<TrocaPendente> {
        self.troca
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
    }

    /// O resumo da troca pendente, se há.
    pub(crate) fn resumo_da_troca(&self) -> Option<ResumoDaTroca> {
        self.troca
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
            .map(|troca| troca.resumo().clone())
    }

    /// Uma rodada de sincronização, uma de cada vez.
    ///
    /// # Errors
    ///
    /// O código da falha.
    pub(crate) async fn sincronizar(
        &self,
        config: &str,
        cloudflare: Option<Arc<RelayCloudflare>>,
    ) -> Result<Sincronizou, String> {
        let _vez = self.sincronia.lock().await;
        let conta = self.conta(config)?;
        let aparelho = nome_do_aparelho();
        let mut fontes = FontesDaLinha::nova(Path::new(config), &aparelho)
            .com_preferencias(preferencias_daqui(config))
            .com_hospedados(hospedados(config))
            .com_perfil(Some(perfil_daqui(config)))
            .com_perfil_completo(
                perfil_completo_daqui(config),
                armazem(config).pasta_das_imagens(),
            );
        // O Cloudflare da pessoa vai junto com a conta (desde a 2.0.6), pela
        // instância única do relay: o que chega vale na hora para a tela e as
        // ligações. Sem o relay (arquivo ilegível), o item da conta não é
        // aplicado nem apagado.
        if let Some(relay) = cloudflare {
            fontes = fontes.com_cloudflare(relay);
        }
        let feito = conta
            .sincronizar(&mut fontes)
            .await
            .map_err(|e| codigo(&e))?;
        // O perfil inteiro primeiro; o nome do antigo só chega quando é mais
        // novo que ele (um app 2.0.1 o trocou), e vale por cima.
        if let Some(perfil) = &feito.perfil_completo {
            aplicar_perfil_completo(config, perfil);
        }
        if let Some(perfil) = &feito.perfil {
            aplicar_perfil(config, perfil);
        }
        if let Some(falha) = &feito.perfil_falhou {
            tracing::info!(falha, "o perfil padrão não subiu para a conta nesta rodada");
        }
        aplicar_preferencias(config, &feito.preferencias);
        Ok(feito)
    }
}

/// O que fazer com o Cloudflare desta máquina ao sair da conta: a tela
/// pergunta (`conta_sair`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CloudflareAoSair {
    /// Fica só nesta máquina, como estava (o padrão).
    Manter,
    /// Sai daqui (a chave e o app); a conta e as outras máquinas ficam com ele.
    Apagar,
}

impl CloudflareAoSair {
    /// A escolha como a tela a manda: nada ou `"manter"`, ou `"apagar"`.
    ///
    /// # Errors
    ///
    /// `"formato"` com outra palavra.
    pub(crate) fn da_tela(escolha: Option<&str>) -> Result<Self, String> {
        match escolha {
            None | Some("manter") => Ok(Self::Manter),
            Some("apagar") => Ok(Self::Apagar),
            Some(_) => Err("formato".to_owned()),
        }
    }
}

/// As preferências que esta casca leva à conta (2.0.6): hoje, só os efeitos
/// dos outros. `None` quando nunca foram escolhidas aqui: nada sobe.
fn preferencias_daqui(config: &str) -> Vec<(String, Option<serde_json::Value>)> {
    let efeitos = seele_ffi::preferences::Preferences::open(Path::new(config).join("preferences"))
        .ok()
        .and_then(|p| p.efeitos_dos_outros())
        .and_then(|e| serde_json::to_value(e).ok());
    vec![(EfeitosDosOutros::NOME.to_owned(), efeitos)]
}

/// Aplica as preferências que chegaram da conta. Uma que não se lê fica de
/// fora (a daqui continua).
fn aplicar_preferencias(config: &str, chegaram: &[seele_ffi::conta::listas::Preferencia]) {
    for preferencia in chegaram {
        if preferencia.nome != EfeitosDosOutros::NOME {
            continue;
        }
        let Ok(efeitos) = serde_json::from_value::<EfeitosDosOutros>(preferencia.valor.clone())
        else {
            tracing::warn!("os efeitos dos outros que chegaram da conta não se leram");
            continue;
        };
        let gravou =
            seele_ffi::preferences::Preferences::open(Path::new(config).join("preferences"))
                .and_then(|mut p| p.set_efeitos_dos_outros(efeitos));
        if let Err(erro) = gravou {
            tracing::warn!(erro = %format!("{erro:#}"), "os efeitos dos outros não foram guardados");
        }
    }
}

impl ContaDoApp {
    /// **Sai da conta** neste aparelho e, se a pessoa escolheu, apaga o
    /// Cloudflare daqui. Com a vez da sincronização: uma rodada no meio não
    /// vê o Cloudflare sumir antes de a sessão acabar (veria uma marca de
    /// apagado e a levaria às outras máquinas). Apagado depois de sair, ele
    /// sai só daqui: a conta e as outras máquinas ficam com ele.
    ///
    /// # Errors
    ///
    /// O código da falha; `"disco"` se o Cloudflare não saiu daqui (a conta
    /// já saiu).
    pub(crate) async fn sair(
        &self,
        config: &str,
        cloudflare: CloudflareAoSair,
        relay: impl FnOnce() -> Result<Arc<RelayCloudflare>, String>,
    ) -> Result<(), String> {
        let _vez = self.sincronia.lock().await;
        self.conta(config)?.sair().await.map_err(|e| codigo(&e))?;
        if cloudflare == CloudflareAoSair::Apagar {
            relay()?.esquecer_chaves().map_err(|erro| {
                tracing::warn!(erro = %format!("{erro:#}"), "o Cloudflare não saiu desta máquina");
                "disco".to_owned()
            })?;
        }
        Ok(())
    }
}

/// O evento que diz à tela que os efeitos dos outros mudaram pela conta
/// (outro aparelho escolheu): ela os relê e redesenha.
pub(crate) const EVENTO_DOS_EFEITOS_DOS_OUTROS: &str = "seele://efeitos-dos-outros";

/// O evento que diz à tela que o perfil padrão mudou pela conta: ela o relê e
/// o leva aos servidores que o seguem (`ui/perfil-padrao.js`).
pub(crate) const EVENTO_DO_PERFIL_DA_CONTA: &str = "seele://perfil-padrao-da-conta";

/// O evento que diz à tela que uma rodada da conta terminou: os servidores que
/// chegaram já estão nos conhecidos, e a tela inicial relê a lista (e os da
/// VPS) por `ui/camada-servidores.js`. Sem ele, entrar na conta pelas
/// CONFIGURAÇÕES (um diálogo sobre a tela inicial) gravava os servidores no
/// disco e a lista à vista só os mostrava ao reabrir o app (relato do dono de
/// 05/12, no Windows).
pub(crate) const EVENTO_DOS_SERVIDORES_DA_CONTA: &str = "seele://servidores-da-conta";

/// O evento que diz à tela que a configuração do Cloudflare desta máquina
/// mudou pela conta (chegou, trocou ou foi apagada noutra máquina): ela relê
/// o estado do relay e da nuvem (`ui/configuracoes.js`). Não leva nada.
pub(crate) const EVENTO_DO_CLOUDFLARE_DA_CONTA: &str = "seele://cloudflare-da-conta";

/// O relay da Cloudflare do app, se ele abre: o que a rodada da conta usa.
fn relay_do_app(app: &tauri::AppHandle, config: &str) -> Option<Arc<RelayCloudflare>> {
    use tauri::Manager as _;
    app.try_state::<crate::rede::RelayDoApp>()
        .and_then(|estado| estado.relay(Path::new(config)).ok())
}

/// Uma rodada de sincronização, e o que a casca faz quando o perfil chegou da
/// conta: o retrato desta máquina sai da foto nova, e a tela fica sabendo. A
/// tela inicial fica sabendo sempre ([`EVENTO_DOS_SERVIDORES_DA_CONTA`]): a
/// rodada pode ter trazido servidores.
///
/// # Errors
///
/// O código da falha.
pub(crate) async fn sincronizar_e_avisar(
    app: &tauri::AppHandle,
    estado: &ContaDoApp,
) -> Result<Sincronizou, String> {
    use tauri::Emitter as _;
    let config = crate::config_dir(app);
    let feito = estado
        .sincronizar(&config, relay_do_app(app, &config))
        .await?;
    if feito.cloudflare {
        if let Err(erro) = app.emit(EVENTO_DO_CLOUDFLARE_DA_CONTA, ()) {
            tracing::warn!(%erro, "a tela não soube do Cloudflare que chegou da conta");
        }
    }
    if feito.perfil_completo.is_some() || feito.perfil.is_some() {
        crate::retrato_do_perfil_padrao(app).await;
        if let Err(erro) = app.emit(EVENTO_DO_PERFIL_DA_CONTA, ()) {
            tracing::warn!(%erro, "a tela não soube do perfil que chegou da conta");
        }
    }
    if let Err(erro) = app.emit(EVENTO_DOS_SERVIDORES_DA_CONTA, ()) {
        tracing::warn!(%erro, "a tela não soube dos servidores que chegaram da conta");
    }
    if feito
        .preferencias
        .iter()
        .any(|p| p.nome == EfeitosDosOutros::NOME)
    {
        if let Err(erro) = app.emit(EVENTO_DOS_EFEITOS_DOS_OUTROS, ()) {
            tracing::warn!(%erro, "a tela não soube dos efeitos que chegaram da conta");
        }
    }
    Ok(feito)
}

/// **Salvou o perfil padrão** (ou mudou o Cloudflare em CONFIGURAÇÕES ›
/// REDE): com a conta aberta, uma rodada em segundo plano leva o perfil
/// inteiro (e as imagens novas) e a configuração do Cloudflare para a conta.
/// Sem conta, nada (nem um pedido à rede).
pub(crate) fn sincronizar_depois_de_salvar(app: &tauri::AppHandle) {
    use tauri::Manager as _;
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let config = crate::config_dir(&app);
        let estado = app.state::<ContaDoApp>();
        let entrou = estado
            .conta(&config)
            .is_ok_and(|conta| conta.estado().entrou);
        if !entrou {
            return;
        }
        if let Err(falha) = sincronizar_e_avisar(&app, &estado).await {
            tracing::info!(falha, "o que mudou aqui não foi para a conta agora");
        }
    });
}

/// O nome deste aparelho na lista de aparelhos da conta e em «hospedado no PC
/// X»: o nome do computador, quando o sistema o diz; senão, um genérico.
pub(crate) fn nome_do_aparelho() -> String {
    let do_sistema = ["COMPUTERNAME", "HOSTNAME"]
        .iter()
        .find_map(|variavel| std::env::var(variavel).ok())
        .or_else(|| {
            std::process::Command::new("hostname")
                .output()
                .ok()
                .and_then(|saida| String::from_utf8(saida.stdout).ok())
        });
    nome_limpo(do_sistema.as_deref())
}

/// O nome como o serviço aceita: sem controle, de 1 a 64 caracteres, e sem o
/// `.local` que o macOS pendura.
fn nome_limpo(nome: Option<&str>) -> String {
    let nome: String = nome
        .unwrap_or_default()
        .trim()
        .trim_end_matches(".local")
        .chars()
        .filter(|c| !c.is_control())
        .take(64)
        .collect();
    if nome.trim().is_empty() {
        "Este computador".to_owned()
    } else {
        nome
    }
}

/// Os servidores hospedados neste aparelho, como itens da lista da conta. A
/// chave leva o id deste aparelho: o id do servidor é sorteado por máquina, e
/// dois aparelhos podiam ter o mesmo.
pub(crate) fn hospedados(config: &str) -> Vec<ServidorDaLista> {
    let aparelho = seele_ffi::aparelho_desta_maquina(config)
        .map(|id| id.iter().map(|b| format!("{b:02x}")).collect::<String>())
        .unwrap_or_default();
    hospedados_de(&crate::servidores::listar(config), &aparelho)
}

fn hospedados_de(
    servidores: &[crate::servidores::Servidor],
    aparelho: &str,
) -> Vec<ServidorDaLista> {
    servidores
        .iter()
        .map(|servidor| ServidorDaLista {
            chave: format!("hospedado/{aparelho}/{}", servidor.id),
            nome: if servidor.nome.trim().is_empty() {
                "Servidor sem nome".to_owned()
            } else {
                servidor.nome.clone()
            },
            endereco: None,
            convite: None,
            icone: None,
            hospedado_em: None,
        })
        .collect()
}

/// Os nomes dos servidores hospedados aqui: a tela de troca os lista antes de
/// confirmar (decisão G: eles passam para a pessoa nova na próxima subida).
pub(crate) fn nomes_dos_hospedados(config: &str) -> Vec<String> {
    hospedados(config).into_iter().map(|s| s.nome).collect()
}

fn armazem(config: &str) -> crate::perfil_padrao::Armazem {
    crate::perfil_padrao::Armazem::em(Path::new(config).join("perfil-padrao"))
}

/// O perfil deste aparelho, para a conta: o nome exibido do perfil padrão.
fn perfil_daqui(config: &str) -> Perfil {
    perfil_do_padrao(&armazem(config).ler())
}

fn perfil_do_padrao(padrao: &crate::perfil_padrao::PerfilPadrao) -> Perfil {
    Perfil {
        nome: Some(padrao.nome_exibido.clone()).filter(|n| !n.trim().is_empty()),
        avatar: None,
        banner: None,
    }
}

/// O perfil inteiro deste aparelho, para a conta: o perfil padrão, com as
/// imagens pelo sha256 (o id no cofre é da rodada, `seele_core`). `None`
/// quando o padrão nunca foi salvo: nada sobe, e o da conta chega.
fn perfil_completo_daqui(config: &str) -> Option<PerfilCompleto> {
    perfil_completo_do_padrao(&armazem(config).ler())
}

fn perfil_completo_do_padrao(
    padrao: &crate::perfil_padrao::PerfilPadrao,
) -> Option<PerfilCompleto> {
    if padrao.revisao == 0 {
        return None;
    }
    let imagem = |i: &crate::perfil_padrao::ImagemDoPadrao| ImagemDaConta {
        id: String::new(),
        tipo: i.tipo.clone(),
        bytes: i.bytes,
        sha256: i.hash.to_ascii_lowercase(),
    };
    Some(PerfilCompleto {
        revisao: padrao.revisao,
        nome_exibido: padrao.nome_exibido.clone(),
        pronomes: padrao.pronomes.clone(),
        status: padrao.status.clone(),
        bio: padrao.bio.clone(),
        cor: padrao.cor.clone(),
        efeito: serde_json::to_value(padrao.efeito)
            .ok()
            .and_then(|v| v.as_str().map(ToOwned::to_owned))
            .unwrap_or_default(),
        foto: padrao.foto.as_ref().map(imagem),
        capa: padrao.capa.as_ref().map(imagem),
    })
}

/// **Aplica o perfil inteiro que chegou da conta** ao perfil padrão, que segue
/// o caminho de sempre para os servidores que o seguem. Os textos passam pela
/// regra do servidor (`gravar_textos`); cada imagem, já na pasta pelo sha256
/// (o núcleo a baixou e conferiu), passa por `conferir_imagem`
/// (`guardar_imagem`). O que a regra recusa fica como estava, dito no
/// registro; uma imagem que não chegou também.
fn aplicar_perfil_completo(config: &str, perfil: &PerfilCompleto) {
    use seele_ffi::perfis::LadoDoPerfil;
    let armazem = armazem(config);
    let padrao = armazem.ler();
    let efeito = serde_json::from_value(serde_json::Value::String(perfil.efeito.clone()))
        .unwrap_or(padrao.efeito);
    let entrada = seele_ffi::perfis::EntradaDoPerfil {
        nome_exibido: perfil.nome_exibido.clone(),
        pronomes: perfil.pronomes.clone(),
        status: perfil.status.clone(),
        bio: perfil.bio.clone(),
        cor: perfil.cor.clone(),
        efeito,
    };
    match armazem.gravar_textos(&entrada) {
        Ok(gravado) => levar_o_nome_ao_apelido(config, &gravado.nome_exibido),
        Err(erro) => tracing::info!(
            ?erro,
            "os textos do perfil da conta não couberam no perfil padrão"
        ),
    }
    for (lado, imagem) in [
        (LadoDoPerfil::Foto, &perfil.foto),
        (LadoDoPerfil::Capa, &perfil.capa),
    ] {
        let agora = armazem.ler();
        let atual = match lado {
            LadoDoPerfil::Foto => agora.foto.as_ref(),
            LadoDoPerfil::Capa => agora.capa.as_ref(),
        };
        match imagem {
            None => {
                if atual.is_some() {
                    if let Err(erro) = armazem.tirar_imagem(lado) {
                        tracing::warn!(?erro, "não tirei a imagem do perfil padrão");
                    }
                }
            }
            Some(imagem) if atual.is_some_and(|a| a.hash.eq_ignore_ascii_case(&imagem.sha256)) => {}
            Some(imagem) => match armazem.bytes_baixados(&imagem.sha256) {
                Some(bytes) => {
                    if let Err(erro) = armazem.guardar_imagem(lado, &bytes) {
                        tracing::info!(?erro, "uma imagem do perfil da conta foi recusada");
                        armazem.soltar_baixada(&imagem.sha256);
                    }
                }
                None => tracing::info!("uma imagem do perfil da conta não chegou a este aparelho"),
            },
        }
    }
}

/// Aplica o perfil que chegou da conta: só o nome, pela regra do servidor
/// (`gravar_textos`). Um nome que a regra recusa fica de fora.
fn aplicar_perfil(config: &str, perfil: &Perfil) {
    let Some(nome) = perfil.nome.as_deref() else {
        return;
    };
    let armazem = armazem(config);
    let padrao = armazem.ler();
    let entrada = seele_ffi::perfis::EntradaDoPerfil {
        nome_exibido: nome.to_owned(),
        pronomes: padrao.pronomes,
        status: padrao.status,
        bio: padrao.bio,
        cor: padrao.cor,
        efeito: padrao.efeito,
    };
    match armazem.gravar_textos(&entrada) {
        Ok(gravado) => levar_o_nome_ao_apelido(config, &gravado.nome_exibido),
        Err(erro) => tracing::info!(
            ?erro,
            "o nome do perfil da conta não coube no perfil padrão"
        ),
    }
}

/// **Logou, traz o nome** (pedido do dono de 05/12): o «Seu perfil» da tela
/// inicial escreve o apelido desta máquina (`apelido_local`), e não o nome do
/// perfil padrão. O nome que chegou da conta vira também o apelido; um nome em
/// branco não apaga o de antes.
fn levar_o_nome_ao_apelido(config: &str, nome: &str) {
    let nome = nome.trim();
    if nome.is_empty() {
        return;
    }
    match seele_ffi::preferences::Preferences::open(Path::new(config).join("preferences")) {
        Ok(mut ajustes) if ajustes.nickname() != Some(nome) => {
            if let Err(erro) = ajustes.set_nickname(Some(nome)) {
                tracing::warn!(%erro, "o nome da conta não virou o apelido desta máquina");
            }
        }
        Ok(_) => {}
        Err(erro) => tracing::warn!(%erro, "as preferências não abriram para o nome da conta"),
    }
}

/// O que CONFIGURAÇÕES › CONTA desenha.
#[derive(Debug, serde::Serialize)]
pub(crate) struct TelaDaConta {
    /// O estado da conta.
    pub(crate) estado: EstadoDaConta,
    /// As identidades guardadas no arquivo deste aparelho.
    pub(crate) arquivadas: Vec<IdentidadeArquivada>,
    /// Os servidores da conta, da última sincronização.
    pub(crate) servidores: Vec<ServidorDaLista>,
    /// A troca de pessoa esperando confirmação, se há.
    pub(crate) troca: Option<TelaDaTroca>,
}

/// O que entrar devolve.
#[derive(Debug, serde::Serialize)]
pub(crate) struct Entrada {
    /// Quantos outros aparelhos têm sessão aberta: mais de zero, a tela avisa
    /// que só um deve ficar recebendo ligações (decisão M, até o ponto novo).
    pub(crate) outros_aparelhos: usize,
    /// A tela, com a troca pendente quando este PC era outra pessoa.
    pub(crate) tela: TelaDaConta,
}

/// O que a tela de troca mostra (decisões C, G).
#[derive(Debug, serde::Serialize)]
pub(crate) struct TelaDaTroca {
    /// Quem este aparelho é e quem vai ser.
    #[serde(flatten)]
    pub(crate) resumo: ResumoDaTroca,
    /// Os servidores hospedados aqui, que passam para a pessoa nova.
    pub(crate) hospedados: Vec<String>,
}

/// A tela inteira.
pub(crate) fn tela(conta: &ContaDoApp, config: &str) -> Result<TelaDaConta, String> {
    let aberta = conta.conta(config)?;
    let pasta = seele_ffi::pasta_da_identidade(
        Path::new(config),
        std::env::var(seele_ffi::VARIAVEL_DA_IDENTIDADE)
            .ok()
            .as_deref(),
    );
    Ok(TelaDaConta {
        estado: aberta.estado(),
        arquivadas: PastaDaIdentidade::nova(&pasta).arquivadas(),
        servidores: aberta.servidores_da_conta(),
        troca: conta.resumo_da_troca().map(|resumo| TelaDaTroca {
            resumo,
            hospedados: nomes_dos_hospedados(config),
        }),
    })
}

/// A frase em blocos numerados, e as posições que a confirmação vai pedir.
#[derive(Debug, serde::Serialize)]
pub(crate) struct FraseNaTela {
    /// Seis blocos de quatro `(posição, palavra)`, posições de 1 a 24.
    pub(crate) blocos: Vec<Vec<(usize, String)>>,
    /// As posições a confirmar.
    pub(crate) posicoes: Vec<usize>,
}

/// A frase de uma chave, em blocos.
pub(crate) fn frase_em_blocos(frase: &seele_ffi::conta::Frase) -> FraseNaTela {
    FraseNaTela {
        blocos: frase
            .blocos()
            .iter()
            .map(|bloco| bloco.iter().map(|(n, p)| (*n, (*p).to_owned())).collect())
            .collect(),
        posicoes: Conta::posicoes_para_confirmar(),
    }
}

/// Ao abrir o app: com sessão aberta, uma rodada de sincronização. Sem conta,
/// nada (nem um pedido à rede). Uma falha fica no log: a tela tem o botão.
pub(crate) async fn sincronizar_ao_abrir(app: tauri::AppHandle) {
    use tauri::Manager as _;
    let config = crate::config_dir(&app);
    let estado = app.state::<ContaDoApp>();
    let entrou = estado
        .conta(&config)
        .is_ok_and(|conta| conta.estado().entrou);
    if !entrou {
        return;
    }
    if let Err(falha) = sincronizar_e_avisar(&app, &estado).await {
        tracing::info!(falha, "a sincronização da conta ao abrir não deu");
    }
}

/// A identidade mudou (troca, recuperação, remoção): a sala pessoal no ar
/// atende com a chave de antes, então desce e sobe de novo com a nova.
pub(crate) async fn religar_a_sala<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    use tauri::Manager as _;
    let no_ar = app
        .state::<crate::Session>()
        .hospedagens
        .lock()
        .is_ok_and(|hospedagens| hospedagens.pessoal.is_some());
    if !no_ar {
        return;
    }
    crate::sala::desligar(app).await;
    let subida = crate::sala::Subida {
        config: crate::config_dir(app),
        porta: seele_server::hospedagem::PORTA_DA_SALA,
        ponto: seele_ffi::ponto_de_encontro(),
    };
    tauri::async_runtime::spawn(crate::sala::subir(app.clone(), subida));
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_nome_do_aparelho_e_limpo_e_nunca_vazio() {
        assert_eq!(nome_limpo(Some("MacBook-da-Ana.local\n")), "MacBook-da-Ana");
        assert_eq!(nome_limpo(Some("  ")), "Este computador");
        assert_eq!(nome_limpo(None), "Este computador");
        assert_eq!(nome_limpo(Some(&"x".repeat(100))).chars().count(), 64);
    }

    #[test]
    fn os_hospedados_levam_o_aparelho_na_chave_e_um_nome() {
        let servidores: Vec<crate::servidores::Servidor> =
            serde_json::from_value(serde_json::json!([
                { "id": "mesa-rpg", "nome": "Mesa de RPG" },
                { "id": "sem-nome", "nome": "  " }
            ]))
            .unwrap();
        let itens = hospedados_de(&servidores, "a1b2");
        let chaves: Vec<&str> = itens.iter().map(|s| s.chave.as_str()).collect();
        let nomes: Vec<&str> = itens.iter().map(|s| s.nome.as_str()).collect();
        assert_eq!(
            chaves,
            ["hospedado/a1b2/mesa-rpg", "hospedado/a1b2/sem-nome"]
        );
        assert_eq!(nomes, ["Mesa de RPG", "Servidor sem nome"]);
        assert!(
            itens.iter().all(|s| s.endereco.is_none()),
            "o banco não sai daqui"
        );
    }

    #[test]
    fn o_perfil_vai_e_volta_pelo_nome_exibido() {
        let dir = std::env::temp_dir().join(format!(
            "seele-conta-perfil-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.to_str().unwrap();
        assert_eq!(perfil_daqui(config).nome, None, "sem perfil, sem nome");
        aplicar_perfil(
            config,
            &Perfil {
                nome: Some("Ana".to_owned()),
                avatar: None,
                banner: None,
            },
        );
        assert_eq!(perfil_daqui(config).nome.as_deref(), Some("Ana"));
    }

    fn pasta_de_config(nome: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "seele-conta-{nome}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 1, 2, 3, 4];

    #[test]
    fn a_escolha_do_cloudflare_ao_sair_vem_da_tela_e_o_padrao_e_manter() {
        assert_eq!(
            CloudflareAoSair::da_tela(None),
            Ok(CloudflareAoSair::Manter)
        );
        assert_eq!(
            CloudflareAoSair::da_tela(Some("manter")),
            Ok(CloudflareAoSair::Manter)
        );
        assert_eq!(
            CloudflareAoSair::da_tela(Some("apagar")),
            Ok(CloudflareAoSair::Apagar)
        );
        assert_eq!(
            CloudflareAoSair::da_tela(Some("Apagar")),
            Err("formato".to_owned())
        );
    }

    /// **Sair da conta** mantém o Cloudflare só nesta máquina, ou o apaga
    /// daqui, como a pessoa escolheu (sem sessão aberta, nada vai à rede). As
    /// credenciais são falsas.
    #[test]
    fn sair_mantem_ou_apaga_o_cloudflare_desta_maquina() {
        let dir = pasta_de_config("sair-cloudflare");
        let config = dir.to_str().unwrap();
        let relay = Arc::new(RelayCloudflare::abrir(dir.join(crate::rede::ARQUIVO)).unwrap());
        relay.configurar("idfalso0123", "tokenFalso-0123").unwrap();
        relay
            .configurar_sfu("appfalso0123", "segredoFalso-0123")
            .unwrap();
        relay.aceitar(true).unwrap();
        let estado = ContaDoApp::default();
        tauri::async_runtime::block_on(async {
            estado
                .sair(config, CloudflareAoSair::Manter, || {
                    panic!("manter não abre o relay")
                })
                .await
                .unwrap();
            assert!(relay.para_a_conta().is_some(), "manter apagou");
            estado
                .sair(config, CloudflareAoSair::Apagar, || Ok(Arc::clone(&relay)))
                .await
                .unwrap();
        });
        assert_eq!(relay.para_a_conta(), None, "apagar não apagou");
        assert!(relay.estado().aceito, "o aceite fica");
        assert_eq!(
            RelayCloudflare::abrir(dir.join(crate::rede::ARQUIVO))
                .unwrap()
                .para_a_conta(),
            None,
            "o arquivo ficou com a chave"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// **Um padrão nunca salvo não sobe**: num aparelho novo, o perfil da
    /// conta chega e não é coberto por um vazio.
    #[test]
    fn o_padrao_nunca_salvo_nao_vai_para_a_conta() {
        let dir = pasta_de_config("nunca-salvo");
        assert_eq!(perfil_completo_daqui(dir.to_str().unwrap()), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// **O perfil inteiro da conta vira o padrão desta máquina**: os textos pela
    /// regra do servidor, a foto que o núcleo baixou para a pasta (pelo sha256)
    /// e a capa que não existe mais, tirada. Depois, o perfil daqui é o mesmo
    /// que chegou: a próxima rodada não leva nada de volta.
    #[test]
    fn o_perfil_inteiro_da_conta_vira_o_padrao_e_volta_igual() {
        use seele_ffi::perfis::LadoDoPerfil;
        let dir = pasta_de_config("perfil-inteiro");
        let config = dir.to_str().unwrap();
        let gif: &[u8] = b"GIF89a\x01\x00\x01\x00\x00\x00\x00;";
        armazem(config)
            .guardar_imagem(LadoDoPerfil::Capa, gif)
            .unwrap();
        let sha = seele_ffi::conta::listas::Imagem {
            id: "x".repeat(43),
            tipo: "image/png".to_owned(),
            bytes: PNG.len() as u32,
            sha256: {
                use std::fmt::Write as _;
                seele_ffi::perfis::hash_da_imagem(PNG)
                    .iter()
                    .fold(String::new(), |mut t, b| {
                        let _ = write!(t, "{b:02x}");
                        t
                    })
            },
        };
        // O núcleo baixou a foto para a pasta das imagens.
        let pasta = armazem(config).pasta_das_imagens();
        std::fs::create_dir_all(&pasta).unwrap();
        std::fs::write(pasta.join(&sha.sha256), PNG).unwrap();
        let da_conta = PerfilCompleto {
            revisao: 4,
            nome_exibido: "Ana".to_owned(),
            pronomes: "ela/dela".to_owned(),
            status: "no ar".to_owned(),
            bio: "um\ndois".to_owned(),
            cor: "#b48cff".to_owned(),
            efeito: "Brilho".to_owned(),
            foto: Some(sha),
            capa: None,
        };
        aplicar_perfil_completo(config, &da_conta);
        let padrao = armazem(config).ler();
        assert_eq!(padrao.nome_exibido, "Ana");
        let ajustes = seele_ffi::preferences::Preferences::open(dir.join("preferences")).unwrap();
        assert_eq!(
            ajustes.nickname(),
            Some("Ana"),
            "o nome da conta não chegou ao «Seu perfil» da tela inicial"
        );
        assert_eq!(padrao.efeito, seele_ffi::perfis::Efeito::Brilho);
        assert_eq!(
            padrao.foto.as_ref().map(|f| f.tipo.as_str()),
            Some("image/png")
        );
        assert_eq!(padrao.capa, None, "a capa que a conta tirou ficou");
        let daqui = perfil_completo_daqui(config).unwrap();
        assert!(daqui.mesmo_conteudo(&da_conta), "{daqui:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// **Uma imagem que a regra recusa não entra**, e o arquivo baixado sai.
    #[test]
    fn uma_imagem_da_conta_que_a_regra_recusa_nao_entra() {
        let dir = pasta_de_config("recusada");
        let config = dir.to_str().unwrap();
        let bytes = b"nao sou imagem".to_vec();
        let sha256: String = seele_ffi::perfis::hash_da_imagem(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let pasta = armazem(config).pasta_das_imagens();
        std::fs::create_dir_all(&pasta).unwrap();
        std::fs::write(pasta.join(&sha256), &bytes).unwrap();
        let mut da_conta = perfil_completo_do_padrao(&crate::perfil_padrao::PerfilPadrao {
            revisao: 1,
            ..Default::default()
        })
        .unwrap();
        da_conta.foto = Some(seele_ffi::conta::listas::Imagem {
            id: String::new(),
            tipo: "image/png".to_owned(),
            bytes: bytes.len() as u32,
            sha256: sha256.clone(),
        });
        aplicar_perfil_completo(config, &da_conta);
        assert_eq!(armazem(config).ler().foto, None);
        assert!(
            !pasta.join(&sha256).exists(),
            "a imagem recusada ficou no disco"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// **Ponta a ponta com um `seele-contas` de verdade** (desde a 2.0.2): a
    /// máquina A salva o perfil padrão com foto e capa, cria a conta e
    /// sincroniza; a máquina B (outra pasta de config, outra identidade) entra
    /// com o e-mail e a senha, confirma a troca de pessoa como a tela faz,
    /// sincroniza e fica com o mesmo padrão, imagens
    /// incluídas. O que cada uma mostra no «Seu perfil» (o `perfil_padrao`
    /// da tela) vai para `SEELE_E2E_SAIDA/{a,b}.json`, para as capturas.
    ///
    /// Ignorado: pede o serviço no ar. `SEELE_CONTAS` (a URL),
    /// `SEELE_E2E_CORREIO` (o `--registro` do modo registrar, de onde sai o
    /// link de confirmação), `SEELE_E2E_FOTO` e `SEELE_E2E_CAPA` (PNGs) e
    /// `SEELE_E2E_SAIDA` (uma pasta vazia):
    /// `cargo test -p seele-app --bin seele-app ponta_a_ponta -- --ignored`.
    #[test]
    #[ignore = "pede um seele-contas local no ar"]
    fn ponta_a_ponta_o_perfil_inteiro_vai_da_maquina_a_para_a_b() {
        use seele_ffi::perfis::{Efeito, EntradaDoPerfil, LadoDoPerfil};
        let var = |nome: &str| std::env::var(nome).unwrap_or_else(|_| panic!("falta {nome}"));
        let saida = std::path::PathBuf::from(var("SEELE_E2E_SAIDA"));
        let correio = var("SEELE_E2E_CORREIO");
        let foto = std::fs::read(var("SEELE_E2E_FOTO")).unwrap();
        let capa = std::fs::read(var("SEELE_E2E_CAPA")).unwrap();
        let (a, b) = (saida.join("maquina-a"), saida.join("maquina-b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let (a, b) = (
            a.to_str().unwrap().to_owned(),
            b.to_str().unwrap().to_owned(),
        );
        let email = format!("perfil-{}@exemplo.com", std::process::id());
        let senha = "Perfil inteiro na conta 2026";

        // A: o padrão salvo aqui, como a tela salva.
        armazem(&a)
            .gravar_textos(&EntradaDoPerfil {
                nome_exibido: "Ana Lima".to_owned(),
                pronomes: "ela/dela".to_owned(),
                status: "jogando no Clube do Vale".to_owned(),
                bio: "Desenho de dia, jogo de noite.\nFoto e capa vindas da outra máquina."
                    .to_owned(),
                cor: "#b48cff".to_owned(),
                efeito: Efeito::Aurora,
            })
            .unwrap();
        armazem(&a)
            .guardar_imagem(LadoDoPerfil::Foto, &foto)
            .unwrap();
        armazem(&a)
            .guardar_imagem(LadoDoPerfil::Capa, &capa)
            .unwrap();

        tauri::async_runtime::block_on(async {
            let maquina_a = ContaDoApp::default();
            let conta = maquina_a.conta(&a).unwrap();
            conta.criar(&email, senha).await.unwrap();
            // O e-mail sai pela fila do serviço, não na resposta: espera o registro.
            let token_no_registro = || {
                let log = std::fs::read_to_string(&correio).unwrap_or_default();
                log.split("--- e-mail (modo registrar) ---")
                    .filter(|m| m.contains(&format!("Para: {email}")))
                    .filter_map(|m| m.split("confirmar?token=").nth(1))
                    .last()
                    .and_then(|depois| {
                        depois
                            .split(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_')
                            .next()
                    })
                    .map(str::to_owned)
            };
            let mut link = None;
            for _ in 0..100 {
                link = token_no_registro();
                if link.is_some() {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            }
            let link = link.expect("o link de confirmação não chegou ao registro do correio");
            conta.confirmar(&link).await.unwrap();
            let entrou = conta.entrar(&email, senha).await.unwrap();
            assert!(matches!(
                entrou,
                seele_ffi::conta::Entrou::MesmaPessoa { .. }
            ));
            let subiu = maquina_a.sincronizar(&a, None).await.unwrap();
            assert_eq!(subiu.perfil_falhou, None);

            // B já tem a identidade dela (a do primeiro uso): entrar pede a
            // troca, e a pessoa confirma, como em `conta_confirmar_troca`.
            let maquina_b = ContaDoApp::default();
            let conta_b = maquina_b.conta(&b).unwrap();
            match conta_b.entrar(&email, senha).await.unwrap() {
                seele_ffi::conta::Entrou::MesmaPessoa { .. } => {}
                seele_ffi::conta::Entrou::OutraPessoa(troca) => {
                    assert!(conta_b.confirmar_troca(troca).unwrap().entrou);
                }
            }
            let chegou = maquina_b.sincronizar(&b, None).await.unwrap();
            assert!(
                chegou.perfil_completo.is_some(),
                "o perfil inteiro não chegou à B"
            );
            // Uma segunda rodada de cada lado não muda nada.
            let de_novo = maquina_a.sincronizar(&a, None).await.unwrap();
            assert!(
                de_novo.perfil_completo.is_none(),
                "a A recebeu de volta o que mandou"
            );
        });

        let (pa, pb) = (armazem(&a).ler(), armazem(&b).ler());
        assert_eq!(
            (
                &pb.nome_exibido,
                &pb.pronomes,
                &pb.status,
                &pb.bio,
                &pb.cor,
                pb.efeito
            ),
            (
                &pa.nome_exibido,
                &pa.pronomes,
                &pa.status,
                &pa.bio,
                &pa.cor,
                pa.efeito
            )
        );
        assert_eq!(pb.foto, pa.foto, "a foto da B não é a da A");
        assert_eq!(pb.capa, pa.capa, "a capa da B não é a da A");
        for (lado, imagem) in [
            (LadoDoPerfil::Foto, &pb.foto),
            (LadoDoPerfil::Capa, &pb.capa),
        ] {
            let hash = &imagem.as_ref().unwrap().hash;
            assert_eq!(
                armazem(&b).bytes_da_imagem(lado, hash).unwrap(),
                armazem(&a).bytes_da_imagem(lado, hash).unwrap()
            );
        }
        for (nome, config) in [("a", &a), ("b", &b)] {
            let tela = serde_json::to_string_pretty(&armazem(config).na_tela()).unwrap();
            std::fs::write(saida.join(format!("{nome}.json")), tela).unwrap();
        }
    }
}
