//! As preferências que só a página guardava, num arquivo ao lado das outras.
//!
//! Alertas sonoros, largura das divisórias, quem desenha cada lugar dos MODs, o
//! modo de desenvolvedor e o aviso lido do microfone moravam só no
//! `localStorage` da janela. Limpar os dados da `WebView`, ou trocar a interface
//! por uma que não tenha página, perdia tudo. Desde a 2.0.9 elas também ficam
//! em [`ARQUIVO`], na pasta de dados.
//!
//! O script de `preferencias-da-pagina.js` entra na janela antes dos da página:
//! põe nela o que faltar e manda para cá o que mudar. O arquivo nunca apaga o
//! que a página já tem.
//!
//! **O que entra é o que está na lista, no formato da lista.** Nada de texto
//! livre: um valor fora do formato é recusado, e um endereço com convite,
//! código ou conta não vai para o disco por aqui.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;

pub(crate) const ARQUIVO: &str = "preferencias-da-janela.json";

/// O maior valor aceito. O maior de verdade é o mapa da apresentação dos MODs,
/// uma linha curta por servidor e por lugar.
const TETO: usize = 64 * 1024;

const ALERTAS: &str = "seele.alertas.v1";
const DIVISORIAS: &str = "seele.ramal.divisorias.v1";
const APRESENTACAO: &str = "seele.mods.apresentacao";
const DESENVOLVEDOR: &str = "seele.mods.desenvolvedor";
const MICROFONE: &str = "seele.aviso-do-microfone-por-voz.v1";

const CHAVES: [&str; 5] = [ALERTAS, DIVISORIAS, APRESENTACAO, DESENVOLVEDOR, MICROFONE];

type Guardadas = BTreeMap<String, String>;

/// Uma gravação por vez: cada uma lê o arquivo, muda uma chave e o escreve.
static GRAVANDO: Mutex<()> = Mutex::new(());

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Alertas {
    ligado: bool,
    volume: f64,
    grupos: BTreeMap<String, bool>,
}

/// O valor como vai para o disco, ou `None` se não é desta chave.
fn conferido(chave: &str, valor: &str) -> Option<String> {
    if valor.len() > TETO {
        return None;
    }
    match chave {
        DESENVOLVEDOR | MICROFONE => (valor == "sim").then(|| valor.to_owned()),
        ALERTAS => serde_json::from_str::<Alertas>(valor)
            .ok()
            .and_then(|alertas| serde_json::to_string(&alertas).ok()),
        DIVISORIAS => serde_json::from_str::<BTreeMap<String, u32>>(valor)
            .ok()
            .and_then(|medidas| serde_json::to_string(&medidas).ok()),
        APRESENTACAO => {
            let mut escolhas = serde_json::from_str::<BTreeMap<String, String>>(valor).ok()?;
            // A chave é o servidor e o lugar da tela. Um servidor escrito como
            // link pode trazer convite, código ou conta: essa linha fica só na
            // página.
            escolhas.retain(|lugar, _| !lugar.contains(['?', '#', '@']));
            serde_json::to_string(&escolhas).ok()
        }
        _ => None,
    }
}

fn valido(bytes: &[u8]) -> bool {
    serde_json::from_slice::<Guardadas>(bytes).is_ok()
}

/// O que o arquivo tem de cada chave da lista. Sem arquivo, ou com ele
/// ilegível, nada.
fn ler(pasta: &Path) -> Guardadas {
    let lidas: Guardadas = seele_ffi::arquivo_local::ler(&pasta.join(ARQUIVO), valido)
        .ok()
        .flatten()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    lidas
        .into_iter()
        .filter_map(|(chave, valor)| conferido(&chave, &valor).map(|valor| (chave, valor)))
        .collect()
}

/// Grava uma preferência, ou a tira do arquivo com `None`.
fn guardar(pasta: &Path, chave: &str, valor: Option<&str>) -> Result<(), &'static str> {
    if !CHAVES.contains(&chave) {
        return Err("chave");
    }
    let valor = match valor {
        Some(valor) => Some(conferido(chave, valor).ok_or("valor")?),
        None => None,
    };
    let _uma_por_vez = GRAVANDO.lock().map_err(|_| "gravar")?;
    let mut guardadas = ler(pasta);
    let antes = guardadas.clone();
    match valor {
        Some(valor) => guardadas.insert(chave.to_owned(), valor),
        None => guardadas.remove(chave),
    };
    if guardadas == antes {
        return Ok(());
    }
    std::fs::create_dir_all(pasta).map_err(|_| "gravar")?;
    let bytes = serde_json::to_vec(&guardadas).map_err(|_| "gravar")?;
    seele_ffi::arquivo_local::gravar(&pasta.join(ARQUIVO), &bytes, valido).map_err(|_| "gravar")
}

/// O script da janela, com o que o arquivo tem. Toda chave da lista vai, com
/// `null` na que falta: é dela que o script tira o que acompanhar.
pub(crate) fn script(pasta: &Path) -> String {
    let guardadas = ler(pasta);
    let todas: BTreeMap<&str, Option<&String>> = CHAVES
        .iter()
        .map(|chave| (*chave, guardadas.get(*chave)))
        .collect();
    let dados = serde_json::to_string(&todas).unwrap_or_else(|_| "{}".to_owned());
    format!("{}({dados});", include_str!("preferencias-da-pagina.js"))
}

/// A página gravou ou apagou uma destas preferências. O motivo volta como uma
/// palavra, e a página só o anota: a escolha já vale nela.
#[tauri::command]
pub(crate) fn guardar_preferencia_da_pagina(
    app: tauri::AppHandle,
    chave: String,
    valor: Option<String>,
) -> Result<(), &'static str> {
    guardar(
        Path::new(&crate::config_dir(&app)),
        &chave,
        valor.as_deref(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const ESCOLHAS: [(&str, &str); 5] = [
        (
            ALERTAS,
            r#"{"ligado":false,"volume":0.25,"grupos":{"mensagem":false}}"#,
        ),
        (DIVISORIAS, r#"{"canais":328,"lateral":120}"#),
        (
            APRESENTACAO,
            "{\"casa.exemplo:8383\\u0000pessoa.cartao\":\":nativo\"}",
        ),
        (DESENVOLVEDOR, "sim"),
        (MICROFONE, "sim"),
    ];

    #[test]
    fn as_cinco_voltam_do_arquivo_e_apagar_uma_nao_mexe_nas_outras() {
        let casa = tempfile::tempdir().unwrap();
        assert!(ler(casa.path()).is_empty());
        for (chave, valor) in ESCOLHAS {
            guardar(casa.path(), chave, Some(valor)).unwrap();
        }
        let lidas = ler(casa.path());
        for (chave, valor) in ESCOLHAS {
            // O disco pode trocar a ordem dos campos; «sim» não é JSON e vale o texto.
            let como_json = |texto: &str| {
                serde_json::from_str::<serde_json::Value>(texto)
                    .unwrap_or_else(|_| serde_json::Value::from(texto))
            };
            assert_eq!(
                lidas.get(chave).map(|lida| como_json(lida)),
                Some(como_json(valor)),
                "{chave}"
            );
        }
        guardar(casa.path(), DESENVOLVEDOR, None).unwrap();
        let sem_uma = ler(casa.path());
        assert_eq!(sem_uma.len(), 4);
        assert!(!sem_uma.contains_key(DESENVOLVEDOR));
    }

    #[test]
    fn so_entra_o_que_esta_na_lista_e_no_formato_dela() {
        let casa = tempfile::tempdir().unwrap();
        for (chave, valor) in [
            ("seele.conversa", "oi"),
            (DESENVOLVEDOR, "minha senha"),
            (MICROFONE, ""),
            (
                ALERTAS,
                r#"{"ligado":true,"volume":1,"grupos":{},"senha":"x"}"#,
            ),
            (ALERTAS, r#"{"ligado":true,"volume":"alto","grupos":{}}"#),
            (DIVISORIAS, r#"{"canais":"largo"}"#),
            (APRESENTACAO, r#"["x"]"#),
        ] {
            assert!(
                guardar(casa.path(), chave, Some(valor)).is_err(),
                "{chave} aceitou {valor}"
            );
        }
        let grande = format!("{{\"a\":\"{}\"}}", "x".repeat(TETO));
        assert!(guardar(casa.path(), APRESENTACAO, Some(&grande)).is_err());
        assert!(!casa.path().join(ARQUIVO).exists());
    }

    #[test]
    fn um_link_com_convite_nao_vai_para_o_arquivo() {
        let casa = tempfile::tempdir().unwrap();
        let mapa = serde_json::json!({
            "seele://casa.exemplo:8383?convite=SEGREDO\u{0}pessoa.cartao": ":nativo",
            "pessoa@casa.exemplo\u{0}pessoa.cartao": ":nativo",
            "casa.exemplo#SEGREDO\u{0}pessoa.cartao": ":nativo",
            "casa.exemplo:8383\u{0}pessoa.cartao": ":nativo",
        });
        guardar(casa.path(), APRESENTACAO, Some(&mapa.to_string())).unwrap();
        let bruto = std::fs::read_to_string(casa.path().join(ARQUIVO)).unwrap();
        assert!(bruto.contains("casa.exemplo:8383"));
        assert!(!bruto.contains("SEGREDO") && !bruto.contains('@'));
    }

    #[test]
    fn arquivo_estragado_nao_impede_a_janela_e_nao_e_escrito_por_cima() {
        let casa = tempfile::tempdir().unwrap();
        let arquivo = casa.path().join(ARQUIVO);
        std::fs::write(&arquivo, b"{isto nao e json").unwrap();
        assert!(ler(casa.path()).is_empty());
        assert!(script(casa.path()).contains("\"seele.alertas.v1\":null"));
        // A regra de todo arquivo local: o que não se lê fica preservado.
        assert!(guardar(casa.path(), MICROFONE, Some("sim")).is_err());
        assert_eq!(std::fs::read(&arquivo).unwrap(), b"{isto nao e json");
    }

    #[test]
    fn o_script_leva_todas_as_chaves_e_o_que_o_arquivo_tem() {
        let casa = tempfile::tempdir().unwrap();
        guardar(casa.path(), DIVISORIAS, Some(r#"{"canais":328}"#)).unwrap();
        let script = script(casa.path());
        for chave in CHAVES {
            assert!(script.contains(chave), "{chave}");
        }
        assert!(script.contains(r#""seele.ramal.divisorias.v1":"{\"canais\":328}""#));
        assert!(script.trim_end().ends_with("});"));
    }
}
