//! **O vigia da conta** (2.0.7): com a sessão aberta, o app fica pendurado na
//! espera longa do serviço de contas (`GET /v1/eventos`,
//! `crates/seele-contas/src/eventos.rs`) e, quando a conta muda — o perfil
//! trocado no painel ou noutro aparelho, a aparência de um servidor na VPS, o
//! plano —, sincroniza na hora pelo caminho de sempre
//! ([`crate::conta::sincronizar_e_avisar`]). É ela que avisa a tela:
//!
//! - `seele://perfil-padrao-da-conta` quando o perfil chegou (a tela o relê e
//!   o leva aos servidores que seguem o padrão, `ui/perfil-padrao.js`);
//! - `seele://servidores-da-conta` ao fim de toda rodada (a tela inicial relê
//!   os servidores e a aparência dos da VPS);
//! - e o que mais a rodada souber (o Cloudflare da conta…).
//!
//! E este arquivo emite dois avisos próprios, sem rodada:
//!
//! - [`EVENTO_DA_CONTA`] `{listas, aparencia, conta}`: o que andou (quem
//!   desenha algo da conta que não é das listas, como o plano e os efeitos,
//!   relê quando `conta` é verdadeiro);
//! - [`EVENTO_DOS_EFEITOS`] `{marca}`: a marca global dos efeitos Premium dos
//!   donos andou (a tela inicial relê os selos dos servidores).
//!
//! Sem conta, o vigia não pede nada à rede: confere o estado local a cada
//! [`SEM_SESSAO`]. Uma falha de rede espera e tenta de novo, dobrando até
//! [`RECUO_MAXIMO`]; um serviço sem a rota (antigo) é perguntado de novo só
//! depois de [`SERVICO_ANTIGO`].

use std::time::Duration;

use seele_ffi::conta::{ErroDaConta, MarcasDaConta};
use serde::Serialize;

use crate::conta::ContaDoApp;

/// O que andou, para a tela: `seele://conta-mudou`.
pub(crate) const EVENTO_DA_CONTA: &str = "seele://conta-mudou";

/// A marca global dos efeitos Premium andou: `seele://efeitos-premium`.
pub(crate) const EVENTO_DOS_EFEITOS: &str = "seele://efeitos-premium";

/// De quanto em quanto tempo o vigia confere, sem rede, se a conta abriu.
const SEM_SESSAO: Duration = Duration::from_secs(1);
/// A primeira espera depois de uma falha de rede.
const RECUO_INICIAL: Duration = Duration::from_secs(1);
/// A maior espera depois de falhas seguidas.
const RECUO_MAXIMO: Duration = Duration::from_secs(60);
/// Um serviço sem a rota (`http_404`) é perguntado de novo depois disto.
const SERVICO_ANTIGO: Duration = Duration::from_secs(10 * 60);

/// O que andou entre duas respostas da espera.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub(crate) struct Andou {
    /// As listas (o perfil, os amigos, os servidores visitados…).
    pub(crate) listas: bool,
    /// A lista ou a aparência dos servidores da conta na VPS.
    pub(crate) aparencia: bool,
    /// O plano ou a marca beta.
    pub(crate) conta: bool,
    /// A marca global dos efeitos Premium.
    #[serde(skip)]
    pub(crate) efeitos: bool,
}

impl Andou {
    /// Se a rodada de sincronização tem o que trazer.
    pub(crate) fn sincroniza(self) -> bool {
        self.listas || self.aparencia
    }

    /// Se há algo a dizer à tela.
    pub(crate) fn algo(self) -> bool {
        self.listas || self.aparencia || self.conta || self.efeitos
    }
}

/// O que andou de `antes` para `agora`. A primeira resposta (sem `antes`)
/// conta como tudo ter andado menos os efeitos: entre a sincronização de
/// abrir o app (ou de entrar) e esta resposta, a conta pode ter mudado, e uma
/// rodada a mais custa um `GET` que volta vazio.
pub(crate) fn o_que_andou(antes: Option<&MarcasDaConta>, agora: &MarcasDaConta) -> Andou {
    match antes {
        None => Andou {
            listas: true,
            aparencia: true,
            conta: true,
            efeitos: false,
        },
        Some(antes) => Andou {
            listas: antes.listas != agora.listas,
            aparencia: antes.aparencia != agora.aparencia,
            conta: antes.conta != agora.conta,
            efeitos: antes.efeitos != agora.efeitos,
        },
    }
}

/// O que fazer depois de uma falha da espera.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DepoisDaFalha {
    /// A sessão acabou (ou nunca houve): esquece as marcas e volta a conferir
    /// o estado local.
    SemSessao,
    /// Espera isto e tenta de novo, com as mesmas marcas.
    Esperar(Duration),
}

/// A espera depois de `erro`, e o próximo recuo.
pub(crate) fn depois_da_falha(erro: &ErroDaConta, recuo: Duration) -> (DepoisDaFalha, Duration) {
    match erro {
        ErroDaConta::NaoEntrou | ErroDaConta::SessaoVencida => {
            (DepoisDaFalha::SemSessao, RECUO_INICIAL)
        }
        ErroDaConta::Servico(codigo) if codigo == "http_404" => {
            (DepoisDaFalha::Esperar(SERVICO_ANTIGO), RECUO_INICIAL)
        }
        _ => (DepoisDaFalha::Esperar(recuo), (recuo * 2).min(RECUO_MAXIMO)),
    }
}

/// Uma volta da espera: `Ok(None)` sem conta aberta (nada foi à rede);
/// `Ok(Some(andou))` com o que andou desde `tem`, que passa a ser as marcas de
/// agora. Sem Tauri: é o que o teste de ponta a ponta das duas máquinas usa.
///
/// # Errors
///
/// Os da espera ([`seele_ffi::conta::Conta::esperar_mudanca`]); com a sessão
/// vencida, `tem` é esquecido.
pub(crate) async fn uma_volta(
    estado: &ContaDoApp,
    config: &str,
    tem: &mut Option<MarcasDaConta>,
) -> Result<Option<Andou>, ErroDaConta> {
    let conta = match estado.conta(config) {
        Ok(conta) if conta.estado().entrou => conta,
        _ => {
            *tem = None;
            return Ok(None);
        }
    };
    match conta.esperar_mudanca(tem.as_ref()).await {
        Ok(agora) => {
            let andou = o_que_andou(tem.as_ref(), &agora);
            *tem = Some(agora);
            Ok(Some(andou))
        }
        Err(erro) => {
            if matches!(erro, ErroDaConta::NaoEntrou | ErroDaConta::SessaoVencida) {
                *tem = None;
            }
            Err(erro)
        }
    }
}

/// O laço do vigia, até o fim do app.
pub(crate) async fn vigiar(app: tauri::AppHandle) {
    use tauri::{Emitter as _, Manager as _};
    let config = crate::config_dir(&app);
    let mut tem: Option<MarcasDaConta> = None;
    let mut recuo = RECUO_INICIAL;
    loop {
        let estado = app.state::<ContaDoApp>();
        let primeira = tem.is_none();
        match uma_volta(&estado, &config, &mut tem).await {
            Ok(None) => tokio::time::sleep(SEM_SESSAO).await,
            Ok(Some(andou)) => {
                recuo = RECUO_INICIAL;
                if andou.sincroniza() {
                    if let Err(falha) = crate::conta::sincronizar_e_avisar(&app, &estado).await {
                        tracing::info!(falha, "a conta mudou, mas a rodada não deu");
                    }
                }
                // A primeira resposta só alinha as marcas: nada a dizer à tela
                // além do que a rodada já disse.
                if !primeira && andou.algo() {
                    if let Err(erro) = app.emit(EVENTO_DA_CONTA, andou) {
                        tracing::warn!(%erro, "a tela não soube que a conta mudou");
                    }
                }
                // Os efeitos: a marca que andou, ou, na primeira resposta, a
                // marca de agora com `alinhou` — a tela troca o relógio de
                // reserva (60 s) pela espera e só renova se o relógio tinha
                // visto outra.
                if let (Some(agora), true) = (tem.as_ref(), primeira || andou.efeitos) {
                    let carga = serde_json::json!({ "marca": agora.efeitos, "alinhou": primeira });
                    if let Err(erro) = app.emit(EVENTO_DOS_EFEITOS, carga) {
                        tracing::warn!(%erro, "a tela não soube dos efeitos novos");
                    }
                }
            }
            Err(erro) => {
                let (depois, proximo) = depois_da_falha(&erro, recuo);
                recuo = proximo;
                if let DepoisDaFalha::Esperar(espera) = depois {
                    tracing::debug!(erro = erro.codigo(), ?espera, "a espera da conta falhou");
                    tokio::time::sleep(espera).await;
                }
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod testes {
    use super::*;

    fn marcas(listas: u64, aparencia: &str, conta: &str, efeitos: u64) -> MarcasDaConta {
        MarcasDaConta {
            listas,
            aparencia: aparencia.to_owned(),
            conta: conta.to_owned(),
            efeitos,
        }
    }

    #[test]
    fn cada_marca_diz_o_que_andou() {
        let antes = marcas(3, "aa", "cc", 1);
        assert_eq!(o_que_andou(Some(&antes), &antes), Andou::default());
        assert!(!o_que_andou(Some(&antes), &antes).algo());
        let listas = o_que_andou(Some(&antes), &marcas(4, "aa", "cc", 1));
        assert!(listas.listas && listas.sincroniza());
        assert!(!listas.aparencia && !listas.conta && !listas.efeitos);
        let aparencia = o_que_andou(Some(&antes), &marcas(3, "ab", "cc", 1));
        assert!(aparencia.aparencia && aparencia.sincroniza() && !aparencia.listas);
        let conta = o_que_andou(Some(&antes), &marcas(3, "aa", "cd", 1));
        assert!(conta.conta && conta.algo() && !conta.sincroniza());
        let efeitos = o_que_andou(Some(&antes), &marcas(3, "aa", "cc", 2));
        assert!(efeitos.efeitos && efeitos.algo() && !efeitos.sincroniza());
    }

    #[test]
    fn a_primeira_resposta_sincroniza_uma_vez() {
        let andou = o_que_andou(None, &marcas(0, "aa", "cc", 9));
        assert!(andou.sincroniza());
        assert!(!andou.efeitos, "a marca global não é mudança na primeira");
    }

    #[test]
    fn a_carga_do_evento_nao_leva_os_efeitos() {
        let carga = serde_json::to_value(Andou {
            listas: true,
            aparencia: false,
            conta: true,
            efeitos: true,
        })
        .unwrap();
        assert_eq!(
            carga,
            serde_json::json!({ "listas": true, "aparencia": false, "conta": true })
        );
    }

    #[test]
    fn a_falha_de_rede_recua_dobrando_ate_o_teto() {
        let mut recuo = RECUO_INICIAL;
        let mut esperas = Vec::new();
        for _ in 0..9 {
            let (depois, proximo) = depois_da_falha(&ErroDaConta::SemRede, recuo);
            let DepoisDaFalha::Esperar(espera) = depois else {
                panic!("sem rede espera");
            };
            esperas.push(espera.as_secs());
            recuo = proximo;
        }
        assert_eq!(esperas, [1, 2, 4, 8, 16, 32, 60, 60, 60]);
    }

    #[test]
    fn sessao_vencida_esquece_e_servico_antigo_espera_longe() {
        let (depois, recuo) = depois_da_falha(&ErroDaConta::SessaoVencida, Duration::from_secs(32));
        assert_eq!(depois, DepoisDaFalha::SemSessao);
        assert_eq!(recuo, RECUO_INICIAL);
        let (depois, _) = depois_da_falha(&ErroDaConta::NaoEntrou, RECUO_INICIAL);
        assert_eq!(depois, DepoisDaFalha::SemSessao);
        let (depois, _) =
            depois_da_falha(&ErroDaConta::Servico("http_404".to_owned()), RECUO_INICIAL);
        assert_eq!(depois, DepoisDaFalha::Esperar(SERVICO_ANTIGO));
    }

    fn armazem(config: &str) -> crate::perfil_padrao::Armazem {
        crate::perfil_padrao::Armazem::em(std::path::Path::new(config).join("perfil-padrao"))
    }

    /// **Ponta a ponta com um `seele-contas` de verdade, medindo** (2.0.7): a
    /// máquina A e a B na mesma conta; a B fica na espera, como o vigia; a A
    /// troca o nome (e, na terceira rodada, a foto) e sincroniza, como o
    /// «Seu perfil» faz ao salvar. Mede, por rodada, do fim do salvar da A
    /// até o perfil novo estar no padrão da B (o que a tela da B lê no
    /// `seele://perfil-padrao-da-conta`), e grava em
    /// `SEELE_E2E_SAIDA/tempo-real.json`.
    ///
    /// Ignorado: pede o serviço no ar. As mesmas variáveis do
    /// `ponta_a_ponta_o_perfil_inteiro_vai_da_maquina_a_para_a_b`:
    /// `cargo test -p seele-app --bin seele-app ponta_a_ponta_tempo_real -- --ignored`.
    #[test]
    #[ignore = "pede um seele-contas local no ar"]
    fn ponta_a_ponta_tempo_real_o_perfil_salvo_na_a_chega_a_b_em_menos_de_3_s() {
        use seele_ffi::perfis::{Efeito, EntradaDoPerfil, LadoDoPerfil};
        use std::time::Instant;
        let var = |nome: &str| std::env::var(nome).unwrap_or_else(|_| panic!("falta {nome}"));
        let saida = std::path::PathBuf::from(var("SEELE_E2E_SAIDA"));
        let correio = var("SEELE_E2E_CORREIO");
        let foto = std::fs::read(var("SEELE_E2E_FOTO")).unwrap();
        let (a, b) = (saida.join("tempo-real-a"), saida.join("tempo-real-b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let (a, b) = (
            a.to_str().unwrap().to_owned(),
            b.to_str().unwrap().to_owned(),
        );
        let email = format!("tempo-real-{}@exemplo.com", std::process::id());
        let senha = "Tempo real na conta 2026";
        let textos = |nome: &str| EntradaDoPerfil {
            nome_exibido: nome.to_owned(),
            pronomes: String::new(),
            status: String::new(),
            bio: String::new(),
            cor: "#f2521f".to_owned(),
            efeito: Efeito::Nenhum,
        };
        armazem(&a).gravar_textos(&textos("Ana")).unwrap();

        let medidas = tauri::async_runtime::block_on(async {
            let maquina_a = ContaDoApp::default();
            let conta = maquina_a.conta(&a).unwrap();
            conta.criar(&email, senha).await.unwrap();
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
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            conta.confirmar(&link.unwrap()).await.unwrap();
            conta.entrar(&email, senha).await.unwrap();
            maquina_a.sincronizar(&a, None).await.unwrap();

            let maquina_b = ContaDoApp::default();
            let conta_b = maquina_b.conta(&b).unwrap();
            if let seele_ffi::conta::Entrou::OutraPessoa(troca) =
                conta_b.entrar(&email, senha).await.unwrap()
            {
                assert!(conta_b.confirmar_troca(troca).unwrap().entrou);
            }
            maquina_b.sincronizar(&b, None).await.unwrap();
            let mut tem = None;
            let alinhou = uma_volta(&maquina_b, &b, &mut tem).await.unwrap().unwrap();
            assert!(alinhou.sincroniza(), "a primeira resposta alinha");

            let mut medidas = Vec::new();
            for rodada in 1..=5_u32 {
                let nome = format!("Ana {rodada}");
                let com_foto = rodada == 3;
                let na_b = async {
                    loop {
                        let andou = uma_volta(&maquina_b, &b, &mut tem).await.unwrap().unwrap();
                        if andou.sincroniza() {
                            maquina_b.sincronizar(&b, None).await.unwrap();
                            let padrao = armazem(&b).ler();
                            if padrao.nome_exibido == nome {
                                return (Instant::now(), padrao.foto.clone());
                            }
                        }
                    }
                };
                let na_a = async {
                    tokio::time::sleep(Duration::from_millis(400)).await;
                    armazem(&a).gravar_textos(&textos(&nome)).unwrap();
                    if com_foto {
                        armazem(&a)
                            .guardar_imagem(LadoDoPerfil::Foto, &foto)
                            .unwrap();
                    }
                    maquina_a.sincronizar(&a, None).await.unwrap();
                    Instant::now()
                };
                let ((chegou, foto_na_b), salvou) =
                    tokio::time::timeout(Duration::from_secs(20), async {
                        tokio::join!(na_b, na_a)
                    })
                    .await
                    .expect("o perfil não chegou à B em 20 s");
                let levou = chegou.saturating_duration_since(salvou);
                if com_foto {
                    assert_eq!(foto_na_b, armazem(&a).ler().foto);
                }
                medidas.push(serde_json::json!({
                    "rodada": rodada,
                    "com_foto": com_foto,
                    "ms_do_salvar_da_a_ate_a_b": levou.as_millis(),
                }));
                assert!(levou < Duration::from_secs(3), "rodada {rodada}: {levou:?}");
            }
            medidas
        });
        std::fs::write(
            saida.join("tempo-real.json"),
            serde_json::to_string_pretty(&medidas).unwrap(),
        )
        .unwrap();
    }
}
