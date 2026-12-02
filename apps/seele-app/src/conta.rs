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
use seele_ffi::conta::listas::{Perfil, Servidor as ServidorDaLista};
use seele_ffi::conta::sincronia::{FontesDaLinha, Sincronizou};
use seele_ffi::conta::{Conta, EstadoDaConta, ResumoDaTroca, TrocaPendente};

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
    pub(crate) async fn sincronizar(&self, config: &str) -> Result<Sincronizou, String> {
        let _vez = self.sincronia.lock().await;
        let conta = self.conta(config)?;
        let aparelho = nome_do_aparelho();
        let mut fontes = FontesDaLinha::nova(Path::new(config), &aparelho)
            .com_hospedados(hospedados(config))
            .com_perfil(Some(perfil_daqui(config)));
        let feito = conta
            .sincronizar(&mut fontes)
            .await
            .map_err(|e| codigo(&e))?;
        if let Some(perfil) = &feito.perfil {
            aplicar_perfil(config, perfil);
        }
        Ok(feito)
    }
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
    if let Err(erro) = armazem.gravar_textos(&entrada) {
        tracing::info!(
            ?erro,
            "o nome do perfil da conta não coube no perfil padrão"
        );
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
pub(crate) async fn sincronizar_ao_abrir<R: tauri::Runtime>(app: tauri::AppHandle<R>) {
    use tauri::Manager as _;
    let config = crate::config_dir(&app);
    let estado = app.state::<ContaDoApp>();
    let entrou = estado
        .conta(&config)
        .is_ok_and(|conta| conta.estado().entrou);
    if !entrou {
        return;
    }
    if let Err(falha) = estado.sincronizar(&config).await {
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
}
