//! **O aviso antes de atualizar para outra linha** (E4 da 0.17; ADR 0063).
//!
//! O botão de atualizar troca este app pela versão do topo do `latest.json`.
//! Quando essa versão fala outra linha de servidor — a 0.16 (Servidor 1) indo
//! para a 0.17 (Servidor 2), ou a 0.17 indo para uma futura linha 3 —, a troca
//! não é só um número: quem atualiza deixa de entrar nos servidores da linha
//! de antes, e quem ficou nela deixa de entrar nos desta. Isso tem de ser dito
//! **antes** de instalar, e não depois, com três saídas: cancelar, adiar ou
//! prosseguir.
//!
//! Este módulo é a decisão, sem rede e sem Tauri, para poder ser provada por
//! teste. O `main.rs` só a chama: `procurar_atualizacao` põe a [`Fronteira`] na
//! resposta, e `instalar_atualizacao` recusa uma travessia que não foi
//! confirmada para **aquela** versão ([`pode_instalar`]).
//!
//! # De onde vem a linha da versão nova
//!
//! O `latest.json` é um arquivo só para o atualizador e para o launcher
//! (`empacotar/manifesto.py`). O topo diz `version`, `notes` e `platforms`; a
//! lista `versions[]` diz, de cada versão, a `unit.server` («2.0», «1.0»). A
//! linha da nova sai de lá, pelo mesmo `Linha::do_servidor` do launcher. Sem a
//! entrada, ou com um `server` ilegível, a resposta é [`Fronteira::NaoSabe`] —
//! e não sabe **avisa**: um aviso a mais custa um clique, e um a menos custa a
//! pessoa descobrir pela sala vazia.
//!
//! # O que este módulo não alcança
//!
//! Ele roda na 0.17 em diante. **Quem está na 0.16 não tem este código**: o que
//! uma 0.16 mostra antes de instalar a 0.17 é só o campo `notes` do
//! `latest.json`, no bloco «O QUE MUDA» da configuração. O que dá para fazer por
//! esse lado sem tocar na 0.16 está em `docs/versoes-lado-a-lado.md`.

use std::path::Path;

use seele_lancador::Linha;

/// A relação entre a linha desta versão e a da versão oferecida.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub(crate) enum Fronteira {
    /// A mesma linha: atualizar não muda com quem se conversa. Sem aviso.
    Mesma {
        /// A linha, no texto canônico («2»).
        linha: String,
    },
    /// Outra linha: quem atualiza sai dos servidores de `de`, e entra nos de
    /// `para`. Aviso antes de instalar.
    Cruza {
        /// A linha desta versão.
        de: String,
        /// A linha da versão oferecida.
        para: String,
    },
    /// O manifesto não diz a linha da versão oferecida, ou esta versão não
    /// sabe a dela. Aviso, com a frase de quem não sabe.
    NaoSabe,
}

impl Fronteira {
    /// Se instalar exige a confirmação da pessoa.
    #[must_use]
    pub(crate) const fn pede_aviso(&self) -> bool {
        !matches!(self, Self::Mesma { .. })
    }
}

/// A fronteira entre `instalada` e `nova`.
#[must_use]
pub(crate) fn fronteira(instalada: Option<&Linha>, nova: Option<&Linha>) -> Fronteira {
    match (instalada, nova) {
        (Some(de), Some(para)) if de == para => Fronteira::Mesma {
            linha: de.como_texto(),
        },
        (Some(de), Some(para)) => Fronteira::Cruza {
            de: de.como_texto(),
            para: para.como_texto(),
        },
        _ => Fronteira::NaoSabe,
    }
}

/// A linha que o manifesto atribui a `versao`: a `unit.server` da entrada dela
/// em `versions[]`.
#[must_use]
pub(crate) fn linha_no_manifesto(manifesto: &serde_json::Value, versao: &str) -> Option<Linha> {
    manifesto
        .get("versions")?
        .as_array()?
        .iter()
        .find(|entrada| entrada.get("version").and_then(|v| v.as_str()) == Some(versao))?
        .get("unit")?
        .get("server")?
        .as_str()
        .and_then(|servidor| Linha::do_servidor(servidor).ok())
}

/// A fronteira de uma oferta do atualizador, pelo manifesto que veio com ela.
#[must_use]
pub(crate) fn fronteira_da_oferta(
    instalada: Option<&Linha>,
    manifesto: &serde_json::Value,
    versao_nova: &str,
) -> Fronteira {
    fronteira(
        instalada,
        linha_no_manifesto(manifesto, versao_nova).as_ref(),
    )
}

/// O que a pessoa escolheu diante do aviso.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Escolha {
    /// Não atualizar agora, e esquecer a oferta.
    Cancelar,
    /// Não atualizar agora, e lembrar que esta versão foi adiada: a próxima
    /// procura a mostra de novo, marcada como adiada, e ainda com o aviso.
    Adiar,
    /// Atualizar, sabendo da travessia.
    Prosseguir,
}

/// Por que a instalação foi recusada antes de baixar um byte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Recusa {
    /// A versão cruza a fronteira e a confirmação não veio, ou veio para outra
    /// versão.
    TravessiaNaoConfirmada,
    /// A pessoa cancelou ou adiou.
    NaoQuis,
}

/// Se a oferta `versao`, com esta `fronteira`, pode ser instalada pela
/// `escolha` e pela `confirmada` que a tela mandou.
///
/// - na mesma linha, basta não ter cancelado nem adiado;
/// - numa travessia, a tela tem de mandar `Prosseguir` **e** a versão que ela
///   mostrou no aviso: uma confirmação velha, de outra oferta, não serve.
///
/// # Errors
///
/// [`Recusa`], que diz qual das duas regras faltou.
pub(crate) fn pode_instalar(
    fronteira: &Fronteira,
    versao: &str,
    escolha: Escolha,
    confirmada: Option<&str>,
) -> Result<(), Recusa> {
    match escolha {
        Escolha::Cancelar | Escolha::Adiar => Err(Recusa::NaoQuis),
        Escolha::Prosseguir if !fronteira.pede_aviso() => Ok(()),
        Escolha::Prosseguir if confirmada == Some(versao) => Ok(()),
        Escolha::Prosseguir => Err(Recusa::TravessiaNaoConfirmada),
    }
}

/// O nome do arquivo do adiamento, ao lado das preferências.
pub(crate) const ARQUIVO_DO_ADIAMENTO: &str = "atualizacao-adiada";

/// Guarda que `versao` foi adiada.
///
/// # Errors
///
/// O erro do sistema ao gravar.
pub(crate) fn adiar(config: &Path, versao: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(config)?;
    std::fs::write(config.join(ARQUIVO_DO_ADIAMENTO), format!("{versao}\n"))
}

/// Esquece o adiamento, se houver.
pub(crate) fn esquecer_o_adiamento(config: &Path) {
    let _ = std::fs::remove_file(config.join(ARQUIVO_DO_ADIAMENTO));
}

/// Se `versao` é a que foi adiada.
#[must_use]
pub(crate) fn foi_adiada(config: &Path, versao: &str) -> bool {
    std::fs::read_to_string(config.join(ARQUIVO_DO_ADIAMENTO))
        .is_ok_and(|guardada| guardada.trim() == versao)
}

/// O que fazer com a escolha, do lado do disco: adiar grava, cancelar e
/// prosseguir esquecem o adiamento.
///
/// # Errors
///
/// O erro do sistema ao gravar o adiamento.
pub(crate) fn registrar_a_escolha(
    config: &Path,
    versao: &str,
    escolha: Escolha,
) -> std::io::Result<()> {
    match escolha {
        Escolha::Adiar => adiar(config, versao),
        Escolha::Cancelar | Escolha::Prosseguir => {
            esquecer_o_adiamento(config);
            Ok(())
        }
    }
}

// ------------------------------------------- a consulta de ao abrir (2.0.9)

/// O que o aviso de ao abrir lembra, ao lado das preferências.
pub(crate) const ARQUIVO_DO_AVISO: &str = "aviso-de-atualizacao.json";

/// Ao abrir, só com mais de seis horas desde a última resposta: quem abre e
/// fecha dez vezes pergunta uma. Com o app aberto, uma vez por dia.
const ESPERA_AO_ABRIR: u64 = 6 * 60 * 60;
const ESPERA_ABERTO: u64 = 24 * 60 * 60;

/// Onde as versões são publicadas. O endereço de uma versão é montado daqui.
const PAGINA_DAS_VERSOES: &str = "https://github.com/DATA-AND-DEV/SEELE-RELEASES/releases/tag/v";

#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Aviso {
    /// Quando o endereço respondeu pela última vez, em segundos desde 1970.
    consultado_em: u64,
    /// A versão mais nova que ele disse, ou nada: em dia.
    versao: Option<String>,
    /// A versão cujo aviso a pessoa fechou.
    fechado: Option<String>,
}

/// Quem está perguntando pela novidade.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Momento {
    /// Só o que já se sabe, sem sair da máquina: a entrada aparece com o aviso.
    Conhecida,
    /// O app acabou de abrir.
    AoAbrir,
    /// O app está aberto há um tempo.
    Aberto,
}

/// A versão nova já conhecida, para o aviso da entrada e a marca dos Ajustes.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub(crate) struct Novidade {
    pub(crate) versao: String,
    pub(crate) instalada: String,
    /// A pessoa já fechou o aviso desta versão: só a marca aparece.
    pub(crate) aviso_fechado: bool,
}

/// Os números de uma versão: `(maior, menor, correção, beta)`. A definitiva tem
/// `beta` no máximo, porque vem depois das betas dela. Fora destas duas formas,
/// `1.2.3` e `1.2.3-beta.4`, nada.
fn numeros(versao: &str) -> Option<(u32, u32, u32, u32)> {
    let numero = |texto: &str| {
        (!texto.is_empty() && texto.len() <= 6 && texto.bytes().all(|b| b.is_ascii_digit()))
            .then(|| texto.parse::<u32>().ok())
            .flatten()
    };
    let (base, beta) = match versao.split_once("-beta.") {
        Some((base, beta)) => (base, numero(beta)?),
        None => (versao, u32::MAX),
    };
    let mut partes = base.split('.');
    let lida = (
        numero(partes.next()?)?,
        numero(partes.next()?)?,
        numero(partes.next()?)?,
        beta,
    );
    partes.next().is_none().then_some(lida)
}

/// Se é uma versão publicada por nós: a forma certa, e não o `0.0.0` de um app
/// compilado do código.
#[must_use]
pub(crate) fn versao_oficial(versao: &str) -> bool {
    numeros(versao).is_some_and(|(maior, menor, correcao, _)| (maior, menor, correcao) != (0, 0, 0))
}

fn aviso_valido(bytes: &[u8]) -> bool {
    serde_json::from_slice::<Aviso>(bytes).is_ok()
}

fn ler_o_aviso(config: &Path) -> Aviso {
    seele_ffi::arquivo_local::ler(&config.join(ARQUIVO_DO_AVISO), aviso_valido)
        .ok()
        .flatten()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn gravar_o_aviso(config: &Path, aviso: &Aviso) -> std::io::Result<()> {
    std::fs::create_dir_all(config)?;
    seele_ffi::arquivo_local::gravar(
        &config.join(ARQUIVO_DO_AVISO),
        &serde_json::to_vec(aviso)?,
        aviso_valido,
    )
}

/// Se já é hora de perguntar de novo. Um relógio que voltou no tempo não
/// segura a consulta para sempre: a resposta «do futuro» não conta.
#[must_use]
pub(crate) fn hora_de_consultar(config: &Path, agora: u64, momento: Momento) -> bool {
    let espera = match momento {
        Momento::Conhecida => return false,
        Momento::AoAbrir => ESPERA_AO_ABRIR,
        Momento::Aberto => ESPERA_ABERTO,
    };
    agora
        .checked_sub(ler_o_aviso(config).consultado_em)
        .is_none_or(|passou| passou >= espera)
}

/// A oferta de quem recebe beta, das respostas dos dois canais: a versão mais
/// nova. Sem beta, com o canal dele fora do ar ou sem versão para este sistema,
/// vale o estável como veio, inclusive a falha dele.
pub(crate) fn a_mais_nova<T, E>(
    estavel: Result<Option<T>, E>,
    beta: Option<T>,
    versao: impl Fn(&T) -> &str,
) -> Result<Option<T>, E> {
    match (estavel, beta) {
        (Ok(Some(estavel)), Some(beta)) => Ok(Some(
            if numeros(versao(&beta)) > numeros(versao(&estavel)) {
                beta
            } else {
                estavel
            },
        )),
        (_, Some(beta)) => Ok(Some(beta)),
        (estavel, None) => estavel,
    }
}

/// Guarda a resposta de uma consulta: a versão nova, ou nenhuma. Uma versão que
/// não tem a forma das nossas conta como nenhuma.
///
/// **É também o freio de uma versão retirada**: quando o endereço deixa de
/// oferecê-la, a resposta seguinte a apaga daqui, e o aviso e a marca saem.
///
/// # Errors
///
/// O erro do sistema ao gravar.
pub(crate) fn guardar_a_consulta(
    config: &Path,
    agora: u64,
    versao: Option<&str>,
) -> std::io::Result<()> {
    let mut aviso = ler_o_aviso(config);
    aviso.consultado_em = agora;
    aviso.versao = versao.filter(|v| versao_oficial(v)).map(str::to_owned);
    gravar_o_aviso(config, &aviso)
}

/// A novidade que a última consulta deixou, se ainda for mais nova que a
/// `instalada`: depois de atualizar, ela some sem perguntar nada.
#[must_use]
pub(crate) fn novidade(config: &Path, instalada: &str) -> Option<Novidade> {
    let aviso = ler_o_aviso(config);
    let versao = aviso.versao.filter(|v| versao_oficial(v))?;
    (numeros(&versao)? > numeros(instalada)?).then(|| Novidade {
        aviso_fechado: aviso.fechado.as_deref() == Some(versao.as_str()),
        instalada: instalada.to_owned(),
        versao,
    })
}

/// Guarda que a pessoa fechou o aviso de `versao`: ele não volta para ela, e a
/// marca nos Ajustes continua.
///
/// # Errors
///
/// O erro do sistema ao gravar.
pub(crate) fn fechar_o_aviso(config: &Path, versao: &str) -> std::io::Result<()> {
    let mut aviso = ler_o_aviso(config);
    aviso.fechado = Some(versao.to_owned());
    gravar_o_aviso(config, &aviso)
}

/// A página pública de uma versão, montada aqui e só com o número conferido.
#[must_use]
pub(crate) fn pagina_da_versao(versao: &str) -> Option<String> {
    versao_oficial(versao).then(|| format!("{PAGINA_DAS_VERSOES}{versao}"))
}

#[cfg(test)]
mod testes {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn so_uma_versao_na_forma_das_nossas_vale() {
        for boa in ["2.0.9", "2.1.0", "2.1.0-beta.1", "10.0.0"] {
            assert!(versao_oficial(boa), "{boa}");
        }
        for ruim in [
            "0.0.0",
            "0.0.0-beta.1",
            "",
            "2.1",
            "2.1.0.0",
            "v2.1.0",
            "2.1.0-rc.1",
            "2.1.0-beta.",
            "2.1.0/../../x",
            "2.1.0 ",
            "2.1.0?x=1",
            "+2.1.0",
            "2.1.9999999",
        ] {
            assert!(!versao_oficial(ruim), "aceitou {ruim:?}");
            assert_eq!(pagina_da_versao(ruim), None);
        }
        assert_eq!(
            pagina_da_versao("2.1.0").as_deref(),
            Some("https://github.com/DATA-AND-DEV/SEELE-RELEASES/releases/tag/v2.1.0")
        );
        // A definitiva vem depois das betas dela, e a dez depois da nove.
        assert!(numeros("2.1.0") > numeros("2.1.0-beta.9"));
        assert!(numeros("2.10.0") > numeros("2.9.9"));
    }

    #[test]
    fn ao_abrir_pergunta_depois_de_seis_horas_e_aberto_uma_vez_por_dia() {
        let casa = tempfile::tempdir().unwrap();
        let config = casa.path();
        use Momento::{Aberto, AoAbrir, Conhecida};
        const HORA: u64 = 60 * 60;
        let agora = 1_800_000_000;
        assert!(hora_de_consultar(config, agora, AoAbrir), "a primeira vez");
        assert!(!hora_de_consultar(config, agora, Conhecida));
        guardar_a_consulta(config, agora, None).unwrap();
        assert!(!hora_de_consultar(config, agora + 6 * HORA - 1, AoAbrir));
        assert!(hora_de_consultar(config, agora + 6 * HORA, AoAbrir));
        assert!(!hora_de_consultar(config, agora + 24 * HORA - 1, Aberto));
        assert!(hora_de_consultar(config, agora + 24 * HORA, Aberto));
        assert!(
            hora_de_consultar(config, agora - 1, AoAbrir),
            "relógio atrasado"
        );
    }

    #[test]
    fn a_novidade_fica_entre_as_consultas_e_some_ao_atualizar() {
        let casa = tempfile::tempdir().unwrap();
        let config = casa.path();
        assert_eq!(novidade(config, "2.0.9"), None);
        guardar_a_consulta(config, 1, Some("2.1.0")).unwrap();
        let achada = novidade(config, "2.0.9").unwrap();
        assert_eq!(
            (achada.versao.as_str(), achada.aviso_fechado),
            ("2.1.0", false)
        );
        // Atualizado, nada; e o app de antes da versão achada não volta a avisar.
        assert_eq!(novidade(config, "2.1.0"), None);
        assert_eq!(novidade(config, "2.2.0"), None);
        assert_eq!(novidade(config, "0.0.0-dev"), None);
        // Em dia, ou com resposta torta, a marca sai.
        for resposta in [None, Some("<html>"), Some("0.0.0")] {
            guardar_a_consulta(config, 2, Some("2.1.0")).unwrap();
            guardar_a_consulta(config, 3, resposta).unwrap();
            assert_eq!(novidade(config, "2.0.9"), None, "{resposta:?}");
        }
    }

    #[test]
    fn quem_recebe_beta_fica_com_a_mais_nova_dos_dois_canais() {
        type Resposta = Result<Option<&'static str>, &'static str>;
        let escolher = |estavel: Resposta, beta| a_mais_nova(estavel, beta, |v| v);
        assert_eq!(
            escolher(Ok(Some("2.1.0")), Some("2.1.0-beta.3")),
            Ok(Some("2.1.0"))
        );
        assert_eq!(
            escolher(Ok(Some("2.0.9")), Some("2.1.0-beta.1")),
            Ok(Some("2.1.0-beta.1"))
        );
        // Em dia no estável, com uma beta no ar; e o estável fora do ar.
        assert_eq!(
            escolher(Ok(None), Some("2.1.0-beta.1")),
            Ok(Some("2.1.0-beta.1"))
        );
        assert_eq!(
            escolher(Err("sem rede"), Some("2.1.0-beta.1")),
            Ok(Some("2.1.0-beta.1"))
        );
        // Sem beta no ar (o endereço responde 404): o estável, como veio.
        assert_eq!(escolher(Ok(Some("2.1.0")), None), Ok(Some("2.1.0")));
        assert_eq!(escolher(Ok(None), None), Ok(None));
        assert_eq!(escolher(Err("sem rede"), None), Err("sem rede"));
    }

    #[test]
    fn uma_versao_retirada_deixa_de_ser_anunciada() {
        let casa = tempfile::tempdir().unwrap();
        let config = casa.path();
        guardar_a_consulta(config, 1, Some("2.1.0")).unwrap();
        assert!(novidade(config, "2.0.9").is_some());
        // O endereço voltou a apontar para a que já está instalada.
        guardar_a_consulta(config, 2, None).unwrap();
        assert_eq!(novidade(config, "2.0.9"), None);
        // Ou para uma intermediária: anuncia-se ela, e não a retirada.
        guardar_a_consulta(config, 3, Some("2.1.0")).unwrap();
        guardar_a_consulta(config, 4, Some("2.0.10")).unwrap();
        assert_eq!(novidade(config, "2.0.9").unwrap().versao, "2.0.10");
    }

    /// O `latest.json` cresce, e a 2.0.9 vai lê-lo por muito tempo: um campo
    /// que ela não conhece, no topo ou num pacote, não pode calar o aviso.
    #[test]
    fn um_campo_desconhecido_no_manifesto_nao_cala_o_aviso() {
        let manifesto = serde_json::json!({
            "version": "2.1.0", "notes": "x", "pub_date": "2027-01-10T12:00:00Z",
            "versions": [{ "version": "2.1.0", "unit": { "server": "3.0" }, "novo": [1] }],
            "sistema_minimo": { "macos": "12" }, "retirada": false,
            "platforms": { "darwin-aarch64": {
                "url": "https://exemplo.invalid/x.tar.gz", "signature": "x", "tamanho": 12, "outro": null
            } }
        });
        let lido: tauri_plugin_updater::RemoteRelease = serde_json::from_value(manifesto).unwrap();
        assert_eq!(lido.version.to_string(), "2.1.0");
        assert!(lido.download_url("darwin-aarch64").is_ok());
    }

    #[test]
    fn o_aviso_fechado_vale_so_para_aquela_versao() {
        let casa = tempfile::tempdir().unwrap();
        let config = casa.path().join("ainda-nao-existe");
        guardar_a_consulta(&config, 1, Some("2.1.0")).unwrap();
        fechar_o_aviso(&config, "2.1.0").unwrap();
        // Outra consulta com a mesma versão não o traz de volta.
        guardar_a_consulta(&config, 2, Some("2.1.0")).unwrap();
        assert!(novidade(&config, "2.0.9").unwrap().aviso_fechado);
        guardar_a_consulta(&config, 3, Some("2.1.1")).unwrap();
        assert!(!novidade(&config, "2.0.9").unwrap().aviso_fechado);
        // Adiar é outra escolha, de outra tela.
        assert!(!foi_adiada(&config, "2.1.0"));
    }

    fn linha(texto: &str) -> Linha {
        Linha::nova(texto).unwrap()
    }

    fn manifesto(entradas: &[(&str, &str)]) -> serde_json::Value {
        let topo = entradas.first().map_or("", |(versao, _)| *versao);
        serde_json::json!({
            "version": topo,
            "notes": "SEELE",
            "versions": entradas
                .iter()
                .map(|(versao, servidor)| serde_json::json!({
                    "version": versao,
                    "unit": { "protocol": 10, "mod_api": 6, "server": servidor },
                }))
                .collect::<Vec<_>>(),
        })
    }

    /// **Legado → nova avisa**: a 0.16 (linha 1) indo para a 0.17 (linha 2).
    #[test]
    fn do_legado_para_a_nova_avisa() {
        let m = manifesto(&[("0.17.0", "2.0"), ("0.16.0", "1.0")]);
        let f = fronteira_da_oferta(Some(&linha("1")), &m, "0.17.0");
        assert_eq!(
            f,
            Fronteira::Cruza {
                de: "1".into(),
                para: "2".into()
            }
        );
        assert!(f.pede_aviso());
    }

    /// **Nova → nova não avisa**: a 0.17.0 indo para a 0.17.1, as duas na 2.
    #[test]
    fn da_nova_para_a_nova_nao_avisa() {
        let m = manifesto(&[("0.17.1", "2.0"), ("0.17.0", "2.0")]);
        let f = fronteira_da_oferta(Some(&linha("2")), &m, "0.17.1");
        assert_eq!(f, Fronteira::Mesma { linha: "2".into() });
        assert!(!f.pede_aviso());
        assert_eq!(
            pode_instalar(&f, "0.17.1", Escolha::Prosseguir, None),
            Ok(())
        );
    }

    /// Uma futura linha 3 avisa a 0.17 do mesmo jeito.
    #[test]
    fn a_proxima_quebra_tambem_avisa() {
        let m = manifesto(&[("0.20.0", "3.0"), ("0.17.0", "2.0")]);
        assert!(fronteira_da_oferta(Some(&linha("2")), &m, "0.20.0").pede_aviso());
    }

    /// Sem a entrada da versão nova, ou com um `server` ilegível, não se sabe —
    /// e não saber avisa.
    #[test]
    fn sem_a_linha_no_manifesto_avisa() {
        let m = manifesto(&[("0.17.0", "2.0")]);
        assert_eq!(
            fronteira_da_oferta(Some(&linha("2")), &m, "0.18.0"),
            Fronteira::NaoSabe
        );
        let torto = manifesto(&[("0.18.0", "dois")]);
        assert_eq!(
            fronteira_da_oferta(Some(&linha("2")), &torto, "0.18.0"),
            Fronteira::NaoSabe
        );
        assert_eq!(fronteira_da_oferta(None, &m, "0.17.0"), Fronteira::NaoSabe);
        assert!(Fronteira::NaoSabe.pede_aviso());
        assert_eq!(
            fronteira_da_oferta(Some(&linha("2")), &serde_json::json!({}), "0.17.0"),
            Fronteira::NaoSabe
        );
    }

    /// **Cancelar não instala**, nem com a confirmação na mão.
    #[test]
    fn cancelar_nao_instala() {
        let f = fronteira(Some(&linha("1")), Some(&linha("2")));
        assert_eq!(
            pode_instalar(&f, "0.17.0", Escolha::Cancelar, Some("0.17.0")),
            Err(Recusa::NaoQuis)
        );
        let mesma = fronteira(Some(&linha("2")), Some(&linha("2")));
        assert_eq!(
            pode_instalar(&mesma, "0.17.1", Escolha::Cancelar, None),
            Err(Recusa::NaoQuis)
        );
    }

    /// **Prosseguir** instala uma travessia só com a confirmação **desta**
    /// versão. Uma confirmação de outra oferta, ou nenhuma, recusa.
    #[test]
    fn prosseguir_pede_a_confirmacao_desta_versao() {
        let f = fronteira(Some(&linha("1")), Some(&linha("2")));
        assert_eq!(
            pode_instalar(&f, "0.17.0", Escolha::Prosseguir, Some("0.17.0")),
            Ok(())
        );
        assert_eq!(
            pode_instalar(&f, "0.17.0", Escolha::Prosseguir, None),
            Err(Recusa::TravessiaNaoConfirmada)
        );
        assert_eq!(
            pode_instalar(&f, "0.17.1", Escolha::Prosseguir, Some("0.17.0")),
            Err(Recusa::TravessiaNaoConfirmada),
            "uma confirmação velha passou por uma oferta nova"
        );
    }

    /// **Adiar** não instala, grava a versão adiada, e a próxima procura sabe
    /// que foi ela. Uma versão mais nova não herda o adiamento; prosseguir e
    /// cancelar o esquecem.
    #[test]
    fn adiar_nao_instala_e_lembra_a_versao() {
        let dir = tempfile::tempdir().unwrap();
        let f = fronteira(Some(&linha("1")), Some(&linha("2")));
        assert_eq!(
            pode_instalar(&f, "0.17.0", Escolha::Adiar, Some("0.17.0")),
            Err(Recusa::NaoQuis)
        );
        registrar_a_escolha(dir.path(), "0.17.0", Escolha::Adiar).unwrap();
        assert!(foi_adiada(dir.path(), "0.17.0"));
        assert!(!foi_adiada(dir.path(), "0.17.1"));
        registrar_a_escolha(dir.path(), "0.17.0", Escolha::Prosseguir).unwrap();
        assert!(!foi_adiada(dir.path(), "0.17.0"));
        registrar_a_escolha(dir.path(), "0.17.0", Escolha::Adiar).unwrap();
        registrar_a_escolha(dir.path(), "0.17.0", Escolha::Cancelar).unwrap();
        assert!(!foi_adiada(dir.path(), "0.17.0"));
    }

    /// A forma que a tela lê: `{"tipo": "cruza", "de": "1", "para": "2"}`.
    #[test]
    fn a_fronteira_vai_para_a_tela_com_o_tipo() {
        assert_eq!(
            serde_json::to_value(fronteira(Some(&linha("1")), Some(&linha("2")))).unwrap(),
            serde_json::json!({ "tipo": "cruza", "de": "1", "para": "2" })
        );
        assert_eq!(
            serde_json::to_value(Fronteira::NaoSabe).unwrap(),
            serde_json::json!({ "tipo": "nao_sabe" })
        );
        let escolha: Escolha = serde_json::from_str("\"adiar\"").unwrap();
        assert_eq!(escolha, Escolha::Adiar);
    }
}
