//! **O Premium e os nomes, do lado da casca** (desenho de hospedagem, nomes e
//! Premium, `docs/superpowers/specs/2026-12-03-hospedagem-nomes-e-premium-design.md`,
//! pedaço F e a parte do app do pedaço D).
//!
//! A regra mora no núcleo (`seele_ffi::conta::premium`, `conta::nomes`,
//! `frota`, `retransmissor_do_seele`); aqui fica o que a tela lê e o que a
//! escada das chamadas recebe:
//!
//! - **«Na VPS do SEELE»** no HOSPEDAR: desabilitada com «Premium · em breve»
//!   enquanto a chave geral está desligada ou a credencial não dá servidores
//!   ([`estado`]); com direito, [`hospedar_na_vps`] pede o servidor à frota e
//!   devolve o convite de dono, por onde a tela entra como dono. O pedido leva
//!   as mesmas escolhas do «Neste computador»: a linha (a versão que vai
//!   hospedar, entre as que a frota oferece, [`TelaDoPremium::linhas_na_vps`])
//!   e quem pode entrar (com a aprovação, ou com senha). **A senha em texto
//!   claro não sai daqui**: vira o hash Argon2id do próprio servidor
//!   (`seele_server::admissao::hash_da_senha`) antes de ir à frota.
//! - **`seele://nome`**: [`resolver_nome`] pergunta ao serviço de contas,
//!   confere a assinatura e devolve o convite curto do código, que a tela
//!   segue como um código de servidor, mostrando «nome → código».
//! - **O degrau do retransmissor do SEELE** ([`degrau_do_seele`]), só nas
//!   ligações pessoais e só com o endereço configurado e uma conta aberta; a
//!   credencial é perguntada na hora em que o direto não abriu, e sem ela (ou
//!   com a chave desligada) o degrau não pede nada a ninguém.
//!
//! - **O selo do perfil** («Premium», «Premium · Beta tester»): [`meu_selo`]
//!   diz à tela o selo desta conta e se ele vai aos servidores (a escolha
//!   «Mostrar o selo no perfil», nas preferências deste aparelho);
//!   [`selo_a_publicar`] dá o transporte que a sessão publica. O núcleo pede,
//!   confere e renova o selo (`seele_ffi::conta::premium`).
//!
//! **A credencial nunca atravessa a webview**: a tela só vê o resumo. O
//! transporte do selo atravessa só de volta ao núcleo, nunca à tela.

use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;

use crate::conta::ContaDoApp;

/// O que a tela de HOSPEDAR lê do Premium.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct TelaDoPremium {
    /// A chave geral do serviço.
    pub premium_ligado: bool,
    /// Se há uma conta aberta neste aparelho.
    pub com_conta: bool,
    /// Quantos servidores a credencial dá na VPS do SEELE.
    pub servidores_na_vps: u8,
    /// Se a credencial dá as chamadas pela VPS do SEELE.
    pub chamadas_pela_vps: bool,
    /// Se este aparelho conhece uma frota a quem pedir.
    pub frota_configurada: bool,
    /// Se o «Na VPS do SEELE» se acende: a chave, a cota e a frota.
    pub pode_hospedar_na_vps: bool,
    /// As linhas que a VPS do SEELE hospeda agora (ids, como
    /// `LinhaParaHospedar.linha`). Vazio = não perguntou (sem direito) ou não
    /// soube: a tela trata como só a linha desta janela.
    pub linhas_na_vps: Vec<String>,
}

/// O Premium desta conta, para a tela. Nunca falha: sem conta, sem rede ou
/// sem chave do serviço, tudo desligado.
pub(crate) async fn estado(conta: &ContaDoApp, config: &str) -> TelaDoPremium {
    let mut tela = estado_sem_linhas(conta, config).await;
    // Só quem pode hospedar pergunta à frota: para os outros, nada vai à rede.
    if tela.pode_hospedar_na_vps {
        tela.linhas_na_vps = linhas_da_frota().await;
    }
    tela
}

/// As linhas que a frota hospeda; vazio sem frota, sem rede ou sem resposta
/// que leia (a pergunta tem prazo curto).
async fn linhas_da_frota() -> Vec<String> {
    let Some(url) = seele_ffi::frota::url_da_frota() else {
        return Vec::new();
    };
    match seele_ffi::frota::ClienteDaFrota::novo(&url) {
        Ok(cliente) => cliente.linhas().await.unwrap_or_else(|erro| {
            tracing::info!(%erro, "a frota não disse as linhas que hospeda");
            Vec::new()
        }),
        Err(_) => Vec::new(),
    }
}

/// [`estado`] sem perguntar as linhas à frota.
async fn estado_sem_linhas(conta: &ContaDoApp, config: &str) -> TelaDoPremium {
    let frota_configurada = seele_ffi::frota::url_da_frota().is_some();
    let premium = match conta.conta(config) {
        Ok(conta) => conta.premium().await,
        Err(_) => seele_ffi::conta::premium::EstadoDoPremium::default(),
    };
    tela_de(premium, frota_configurada)
}

/// A tela de um [`seele_ffi::conta::premium::EstadoDoPremium`].
fn tela_de(
    premium: seele_ffi::conta::premium::EstadoDoPremium,
    frota_configurada: bool,
) -> TelaDoPremium {
    TelaDoPremium {
        premium_ligado: premium.premium_ligado,
        com_conta: premium.com_conta,
        servidores_na_vps: premium.direitos.servidores_na_vps,
        chamadas_pela_vps: premium.direitos.chamadas_pela_vps,
        frota_configurada,
        pode_hospedar_na_vps: premium.pode_hospedar_na_vps() && frota_configurada,
        linhas_na_vps: Vec::new(),
    }
}

/// O selo desta conta, para CONFIGURAÇÕES › CONTA e o «Seu perfil».
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct TelaDoSelo {
    /// `premium`, `premium_beta`, `beta` (desde a 2.0.3), ou `None` sem selo.
    pub tipo: Option<&'static str>,
    /// «Premium», «Premium · Beta tester» ou «Beta tester»; vazio sem selo.
    pub nome: &'static str,
    /// Se o selo vai ao perfil nos servidores (a escolha da pessoa).
    pub mostrar: bool,
}

/// O nome de um tipo de selo para a tela, o mesmo de
/// `seele_core::perfil::SeloNaTela`. Vale também para o selo do servidor
/// (`nomes_dos_servidores.rs`), que é do mesmo tipo.
pub(crate) fn tipo_na_tela(tipo: seele_ffi::selo_do_perfil::TipoDoSelo) -> &'static str {
    match tipo {
        seele_ffi::selo_do_perfil::TipoDoSelo::Premium => "premium",
        seele_ffi::selo_do_perfil::TipoDoSelo::PremiumBeta => "premium_beta",
        seele_ffi::selo_do_perfil::TipoDoSelo::Beta => "beta",
    }
}

/// **O selo desta conta, agora.** Nunca falha: sem conta, sem assinatura
/// própria ou sem rede, sem selo.
pub(crate) async fn meu_selo(conta: &ContaDoApp, config: &str, mostrar: bool) -> TelaDoSelo {
    let selo = match conta.conta(config) {
        Ok(conta) => conta.selo_do_perfil().await,
        Err(_) => None,
    };
    TelaDoSelo {
        tipo: selo.as_ref().map(|s| tipo_na_tela(s.tipo)),
        nome: selo.as_ref().map_or("", |s| s.tipo.nome_acessivel()),
        mostrar,
    }
}

/// Os efeitos Premium que esta conta mostra (2.0.6), para CONFIGURAÇÕES ›
/// CONTA.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct TelaDosEfeitos {
    /// O selo no perfil.
    pub selo: bool,
    /// O brilho nos servidores desta conta.
    pub brilho: bool,
    /// O carimbo nos servidores desta conta.
    pub carimbo: bool,
    /// Se veio do serviço agora. Sem ele, o brilho e o carimbo não se mudam
    /// (a tela os mostra desabilitados) e o selo é o deste aparelho.
    pub servico: bool,
}

/// O que a tela recebe: o do serviço, ou, sem ele, o selo deste aparelho. O
/// selo que veio do serviço fica guardado aqui, para o `publicar_selo`.
pub(crate) fn tela_dos_efeitos(
    app: &tauri::AppHandle,
    do_servico: Option<seele_ffi::conta::efeitos::MeusEfeitos>,
    mostrar_daqui: bool,
) -> TelaDosEfeitos {
    let Some(lido) = do_servico else {
        return TelaDosEfeitos {
            selo: mostrar_daqui,
            brilho: true,
            carimbo: true,
            servico: false,
        };
    };
    if lido.selo != mostrar_daqui {
        let guardou = seele_ffi::preferences::Preferences::open(
            std::path::PathBuf::from(crate::config_dir(app)).join("preferences"),
        )
        .and_then(|mut p| p.set_mostrar_selo(lido.selo));
        if let Err(erro) = guardou {
            tracing::warn!(erro = %format!("{erro:#}"), "o selo da conta não foi guardado aqui");
        }
    }
    TelaDosEfeitos {
        selo: lido.selo,
        brilho: lido.brilho,
        carimbo: lido.carimbo,
        servico: true,
    }
}

/// **O canal beta** (2.0.3): o `latest.json` de um lançamento de etiqueta
/// fixa, `canal-beta`, no mesmo repositório das versões estáveis, assinado
/// pela mesma chave. Ele ainda não existe: publicar é do fluxo de versões
/// (ver o relatório do núcleo beta). Sem ele, a consulta beta volta «sem
/// rede» e nada se instala.
pub(crate) const CANAL_BETA: &str =
    "https://github.com/DATA-AND-DEV/SEELE-RELEASES/releases/download/canal-beta/latest.json";

/// A turma beta desta conta e a escolha do canal beta deste aparelho, para
/// CONFIGURAÇÕES › CONTA › Programa beta.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct TelaDaTurma {
    /// O que o serviço disse (`GET /v1/beta`).
    #[serde(flatten)]
    pub turma: seele_ffi::conta::beta::TurmaBeta,
    /// «Receber as versões beta», neste aparelho.
    pub canal_beta: bool,
}

/// Se esta conta tem o selo da turma agora (conferido): é o que libera o
/// canal beta. Nunca falha: sem conta ou sem rede, não.
pub(crate) async fn sou_da_turma(conta: &ContaDoApp, config: &str) -> bool {
    let Ok(conta) = conta.conta(config) else {
        return false;
    };
    conta
        .selo_do_perfil()
        .await
        .is_some_and(|selo| selo.tipo.e_da_turma())
}

/// **O transporte que a sessão publica**: o selo desta conta, se a pessoa
/// quer mostrá-lo; `None` (que tira o selo do servidor) se não quer, se não há
/// conta ou se não há selo.
pub(crate) async fn selo_a_publicar(
    conta: &ContaDoApp,
    config: &str,
    mostrar: bool,
) -> Option<String> {
    if !mostrar {
        return None;
    }
    conta
        .conta(config)
        .ok()?
        .selo_do_perfil()
        .await
        .map(|selo| selo.transporte)
}

/// Quanto se espera a frota criar um host novo.
const PRAZO_DA_FROTA: Duration = Duration::from_secs(10 * 60);
/// De quanto em quanto se pergunta à frota enquanto ela cria.
const INTERVALO_DA_FROTA: Duration = Duration::from_secs(5);

/// Quem pode entrar, como vai à frota: `None` é o portão; com senha, ela é
/// conferida com a regra do HOSPEDAR e vira o hash do servidor, fora do
/// executor assíncrono (Argon2 é caro de propósito).
///
/// # Errors
///
/// `"senha_invalida"` (a regra; a tela já a confere antes), ou
/// `"senha_sem_hash"` quando o Argon2 falhou.
async fn porta_do_pedido(senha: Option<String>) -> Result<seele_ffi::frota::PortaDoPedido, String> {
    let Some(senha) = senha else {
        return Ok(seele_ffi::frota::PortaDoPedido::Portao);
    };
    let senha =
        crate::senha_do_servidor::conferir(&senha).map_err(|_| "senha_invalida".to_owned())?;
    let senha_phc =
        tokio::task::spawn_blocking(move || seele_server::admissao::hash_da_senha(senha.texto()))
            .await
            .map_err(|_| "senha_sem_hash".to_owned())?
            .map_err(|erro| {
                tracing::warn!(erro = %format!("{erro:#}"), "o hash da senha não saiu");
                "senha_sem_hash".to_owned()
            })?;
    Ok(seele_ffi::frota::PortaDoPedido::Senha { senha_phc })
}

/// **Pede um servidor à frota** e devolve o convite de dono. Só com a chave
/// ligada, cota e frota: sem isso, `"premium_em_breve"`, e nada vai à rede.
///
/// `linha` é a versão que vai hospedar (`None`: a padrão da frota); `senha`
/// em texto claro, `None` para «Com a sua aprovação». A senha nunca vai a
/// registro nem à frota: só o hash.
///
/// # Errors
///
/// `"premium_em_breve"`, `"senha_invalida"`, `"senha_sem_hash"`, ou o código
/// do [`seele_ffi::frota::ErroDaFrota`] (`linha_indisponivel`,
/// `porta_invalida`…).
pub(crate) async fn hospedar_na_vps(
    conta: &ContaDoApp,
    config: &str,
    nome: &str,
    linha: Option<String>,
    senha: Option<String>,
) -> Result<String, String> {
    if !estado_sem_linhas(conta, config).await.pode_hospedar_na_vps {
        return Err("premium_em_breve".to_owned());
    }
    let pedido = seele_ffi::frota::PedidoDeServidor {
        nome: nome.trim().to_owned(),
        linha: linha.filter(|l| !l.trim().is_empty()),
        porta: porta_do_pedido(senha).await?,
    };
    let url = seele_ffi::frota::url_da_frota()
        .ok_or_else(|| seele_ffi::frota::ErroDaFrota::SemFrota.codigo().to_owned())?;
    let cliente =
        seele_ffi::frota::ClienteDaFrota::novo(&url).map_err(|erro| erro.codigo().to_owned())?;
    let aberta = conta.conta(config)?;
    let (id, convite) = seele_ffi::frota::pedir_e_esperar(
        &cliente,
        || {
            let aberta = Arc::clone(&aberta);
            async move {
                aberta
                    .credencial_premium()
                    .await
                    .map(|credencial| credencial.transporte)
            }
        },
        &pedido,
        INTERVALO_DA_FROTA,
        PRAZO_DA_FROTA,
    )
    .await
    .map_err(|erro| erro.codigo().to_owned())?;
    tracing::info!(%id, linha = ?pedido.linha, "a frota do SEELE deu o servidor");
    Ok(convite)
}

/// Um nome resolvido, para a tela: o nome, o código e o convite curto por onde
/// a entrada segue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct NomeResolvido {
    /// O nome, em minúsculas.
    pub nome: String,
    /// O código do servidor, na forma de exibição.
    pub codigo: String,
    /// O convite curto `seele://CÓDIGO?…`, com a consulta do link do nome.
    pub convite_curto: String,
}

/// **Abre `seele://nome`**: lê o link, pergunta ao serviço de contas desta
/// conta, confere a assinatura e devolve o convite curto do código.
///
/// # Errors
///
/// `"NomeInvalido"` para um texto que não é convite por nome, ou o código do
/// `seele_ffi::conta::nomes::ErroDoNome`.
pub(crate) async fn resolver_nome(
    conta: &ContaDoApp,
    config: &str,
    link: &str,
) -> Result<NomeResolvido, String> {
    let Some(Ok(lido)) = seele_ffi::uri::convite_por_nome_do_texto(link) else {
        return Err("NomeInvalido".to_owned());
    };
    let codigo = conta
        .conta(config)
        .map_err(|_| {
            seele_ffi::conta::nomes::ErroDoNome::SemServico
                .codigo()
                .to_owned()
        })?
        .resolver_nome(&lido.nome)
        .await
        .map_err(|erro| erro.codigo().to_owned())?;
    let convite_curto = lido
        .com_codigo(codigo)
        .link_do_app()
        .map_err(|_| "NomeInvalido".to_owned())?;
    Ok(NomeResolvido {
        nome: lido.nome.to_string(),
        codigo: codigo.to_string(),
        convite_curto,
    })
}

/// **O degrau do retransmissor do SEELE** de uma ligação pessoal: `None` sem
/// endereço configurado ou sem conta aberta. Com ele, a fonte pergunta a
/// credencial na hora (só a dá com a chave ligada e `chamadas_pela_vps`), e
/// sem credencial não pede nada ao retransmissor.
pub(crate) fn degrau_do_seele(
    conta: Option<&ContaDoApp>,
    config: &str,
) -> Option<seele_ffi::FonteDeRelays> {
    let url = seele_ffi::retransmissor_do_seele::url_do_retransmissor()?;
    let aberta = conta?.conta(config).ok()?;
    if !aberta.estado().entrou {
        return None;
    }
    Some(seele_ffi::retransmissor_do_seele::fonte(url, move || {
        let aberta = Arc::clone(&aberta);
        async move {
            aberta
                .credencial_premium()
                .await
                .filter(|credencial| credencial.credencial.direitos.chamadas_pela_vps)
                .map(|credencial| credencial.transporte)
        }
    }))
}

#[cfg(test)]
mod testes {
    #![allow(clippy::indexing_slicing, reason = "num teste, o pânico é o relatório")]
    use super::*;
    use seele_ffi::conta::premium::EstadoDoPremium;

    #[test]
    fn a_vps_do_seele_so_acende_com_a_chave_a_cota_e_a_frota() {
        let com_direito = EstadoDoPremium {
            premium_ligado: true,
            com_conta: true,
            direitos: seele_ffi::credencial_premium::Direitos {
                servidores_na_vps: 2,
                chamadas_pela_vps: true,
                nomes: 2,
            },
        };
        assert!(tela_de(com_direito, true).pode_hospedar_na_vps);
        assert!(
            !tela_de(com_direito, false).pode_hospedar_na_vps,
            "sem frota"
        );
        let desligada = EstadoDoPremium {
            premium_ligado: false,
            ..com_direito
        };
        assert!(
            !tela_de(desligada, true).pode_hospedar_na_vps,
            "chave desligada"
        );
        assert!(!tela_de(EstadoDoPremium::default(), true).pode_hospedar_na_vps);
        let json = serde_json::to_value(tela_de(desligada, false)).unwrap();
        assert_eq!(json["premium_ligado"], false);
        assert_eq!(json["servidores_na_vps"], 2);
        assert!(json.get("transporte").is_none() && json.get("credencial").is_none());
    }

    /// Sem conta, o degrau não existe, com ou sem endereço.
    #[test]
    fn sem_conta_o_degrau_do_seele_nao_existe() {
        assert!(degrau_do_seele(None, "/nao/existe").is_none());
    }
}
