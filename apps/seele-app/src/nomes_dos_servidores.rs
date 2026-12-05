//! **Os nomes `seele://` dos servidores**, conferidos e guardados neste
//! aparelho (pedido do dono de 04/12, «nada de IP à vista»).
//!
//! Embaixo do nome de um servidor — no cabeçalho da coluna de canais e nos
//! cartões de «Onde você está» — a tela mostra o `seele://nome` dele, se ele
//! tiver um, e senão o código do servidor. O nome vem de dois lugares:
//!
//! 1. **de quem abriu `seele://nome`**: o `resolver_nome` já conferiu a
//!    assinatura do serviço sobre o par nome–código, e o par fica guardado
//!    aqui ([`NomesDosServidores::lembrar`]);
//! 2. **do serviço de contas, pelo caminho de volta** (`GET
//!    /v1/nome-do-codigo/{codigo}`), com a mesma assinatura, conferida pelo
//!    núcleo (`seele_ffi::conta::nomes::nome_do_codigo`). É o que dá nome a um
//!    servidor em que se entrou por convite ou por código.
//!
//! O que fica guardado é cache, e não verdade: um nome conferido vale um dia,
//! um «sem nome» vale seis horas, e um serviço que não responde não apaga o
//! que já se sabia. Um arquivo que não se lê é um cache vazio. Nada aqui é
//! segredo: nome e código são públicos (ADR 0069).
//!
//! # O selo do servidor
//!
//! A mesma pergunta traz o **selo do servidor** (escolha do dono de 04/12:
//! o brilho no cartão de um servidor de conta Premium), assinado pelo serviço
//! sobre o código (`seele_proto::selo_do_servidor`). O arquivo guarda o
//! **transporte**, e cada leitura confere de novo — assinatura, código e
//! relógio ([`NomesDosServidores::selos`]): um selo vencido, de outro
//! servidor ou escrito à mão no arquivo não chega à tela. Um selo perto de
//! vencer é perguntado de novo; o servidor não entra em nada disso.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use seele_ffi::conta::nomes::ErroDoNome;
use seele_ffi::CodigoDoServidor;

/// Quanto vale um nome conferido, em segundos.
const VALE_COM_NOME: i64 = 24 * 3600;
/// Quanto vale um «este código não tem nome», em segundos.
const VALE_SEM_NOME: i64 = 6 * 3600;
/// Quantos códigos um pedido pergunta ao serviço, no máximo: a lista de
/// servidores não vira uma rajada contra o limite por IP do `resolver`.
const PERGUNTAS_POR_PEDIDO: usize = 8;
/// Quantos códigos o arquivo guarda; os mais velhos saem.
const TETO_DE_GUARDADOS: usize = 256;
/// Com quanto de validade a menos um selo guardado é perguntado de novo, em
/// segundos: o brilho não some de um servidor que continua Premium.
const RENOVAR_O_SELO_ANTES: u64 = 6 * 3600;

/// O que se sabe de um código.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Lembrado {
    /// O nome conferido, ou `None`: o serviço disse que não há.
    nome: Option<String>,
    /// Quando foi conferido, em segundos desde a época.
    em: i64,
    /// O selo do servidor, no transporte, como veio do serviço. Conferido de
    /// novo a cada leitura.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    selo: Option<String>,
    /// Se o serviço já disse se há selo. Falso numa linha de antes do selo,
    /// ou lembrada pelo `resolver_nome`, que não traz selo: é perguntada.
    #[serde(default)]
    selo_conhecido: bool,
}

/// O selo de um servidor, como a tela o recebe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct SeloNaTela {
    /// `premium` ou `premium_beta` (`premium::tipo_na_tela`).
    pub tipo: &'static str,
    /// Até quando vale, em segundos Unix: a tela tira o brilho nessa hora.
    pub valido_ate: u64,
}

/// O arquivo inteiro: código (na forma de exibição) → o que se sabe.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Arquivo {
    codigos: BTreeMap<String, Lembrado>,
}

/// O cache, em `<config>/nomes-dos-servidores.json`.
pub(crate) struct NomesDosServidores {
    caminho: PathBuf,
}

/// A chave do serviço que este aparelho conhece: a que confere os selos.
fn chave_do_servico() -> Option<[u8; 32]> {
    seele_ffi::conta::premium::chave_do_servico()
}

/// O selo guardado em `transporte`, se ele vale agora para `codigo`.
fn selo_que_vale(
    chave: Option<&[u8; 32]>,
    transporte: &str,
    codigo: &CodigoDoServidor,
    agora: i64,
) -> Option<seele_ffi::conta::nomes::SeloDoServidor> {
    seele_ffi::conta::nomes::selo_que_vale_com(
        chave?,
        transporte,
        codigo,
        u64::try_from(agora).ok()?,
    )
}

fn agora() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// O código na forma de exibição, ou `None` para um texto que não é código.
fn canonico(codigo: &str) -> Option<String> {
    CodigoDoServidor::ler(codigo).ok().map(|c| c.to_string())
}

impl NomesDosServidores {
    pub(crate) fn em(config: &str) -> Self {
        Self {
            caminho: PathBuf::from(config).join("nomes-dos-servidores.json"),
        }
    }

    fn ler(&self) -> Arquivo {
        std::fs::read(&self.caminho)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    fn gravar(&self, mut arquivo: Arquivo) {
        // Os mais velhos saem primeiro.
        while arquivo.codigos.len() > TETO_DE_GUARDADOS {
            let Some(velho) = arquivo
                .codigos
                .iter()
                .min_by_key(|(_, lembrado)| lembrado.em)
                .map(|(codigo, _)| codigo.clone())
            else {
                break;
            };
            arquivo.codigos.remove(&velho);
        }
        let Ok(bytes) = serde_json::to_vec(&arquivo) else {
            return;
        };
        if let Some(pasta) = self.caminho.parent() {
            let _ = std::fs::create_dir_all(pasta);
        }
        let novo = self.caminho.with_extension("json.novo");
        if std::fs::write(&novo, bytes).is_ok() {
            if let Err(erro) = std::fs::rename(&novo, &self.caminho) {
                tracing::debug!(%erro, "o cache dos nomes dos servidores não foi trocado");
            }
        }
    }

    /// Guarda um par nome–código **já conferido** (o `resolver_nome`).
    pub(crate) fn lembrar(&self, codigo: &str, nome: &str) {
        let Some(codigo) = canonico(codigo) else {
            return;
        };
        let mut arquivo = self.ler();
        // O selo de antes fica: o `resolver` não diz nada dele.
        let (selo, selo_conhecido) = arquivo
            .codigos
            .remove(&codigo)
            .map(|antes| (antes.selo, antes.selo_conhecido))
            .unwrap_or_default();
        arquivo.codigos.insert(
            codigo,
            Lembrado {
                nome: Some(nome.to_owned()),
                em: agora(),
                selo,
                selo_conhecido,
            },
        );
        self.gravar(arquivo);
    }

    /// **A marca dos efeitos andou** (2.0.6): algum dono ligou ou desligou o
    /// brilho ou o carimbo, e o selo de qualquer servidor pode ter mudado. Cada
    /// linha volta a «o serviço não disse», e a próxima [`Self::nomes`]
    /// pergunta de novo; o selo e o nome guardados continuam à vista até a
    /// resposta chegar.
    pub(crate) fn esquecer_os_selos(&self) {
        let mut arquivo = self.ler();
        if arquivo.codigos.is_empty() {
            return;
        }
        for lembrado in arquivo.codigos.values_mut() {
            lembrado.selo_conhecido = false;
        }
        self.gravar(arquivo);
    }

    /// **Os selos de `codigos` que valem agora**, só do que está guardado (a
    /// pergunta é a de [`Self::nomes`]): cada transporte conferido de novo
    /// contra a chave do serviço, o código e o relógio. A chave da resposta é
    /// o código como foi pedido; sem selo que valha, o código não aparece.
    pub(crate) fn selos(&self, codigos: &[String]) -> HashMap<String, SeloNaTela> {
        self.selos_com(chave_do_servico().as_ref(), codigos, agora())
    }

    fn selos_com(
        &self,
        chave: Option<&[u8; 32]>,
        codigos: &[String],
        agora: i64,
    ) -> HashMap<String, SeloNaTela> {
        let arquivo = self.ler();
        let mut selos = HashMap::new();
        for pedido in codigos {
            let Ok(codigo) = CodigoDoServidor::ler(pedido) else {
                continue;
            };
            let Some(transporte) = arquivo
                .codigos
                .get(&codigo.to_string())
                .and_then(|lembrado| lembrado.selo.as_deref())
            else {
                continue;
            };
            if let Some(selo) = selo_que_vale(chave, transporte, &codigo, agora) {
                selos.insert(
                    pedido.clone(),
                    SeloNaTela {
                        tipo: crate::premium::tipo_na_tela(selo.tipo),
                        valido_ate: selo.valido_ate,
                    },
                );
            }
        }
        selos
    }

    /// Os nomes que valem agora, sem perguntar a ninguém, e os códigos que
    /// precisam ser perguntados (vencidos ou nunca vistos), na ordem pedida.
    fn separar(&self, codigos: &[String], agora: i64) -> (HashMap<String, String>, Vec<String>) {
        self.separar_com(chave_do_servico().as_ref(), codigos, agora)
    }

    fn separar_com(
        &self,
        chave: Option<&[u8; 32]>,
        codigos: &[String],
        agora: i64,
    ) -> (HashMap<String, String>, Vec<String>) {
        let arquivo = self.ler();
        let mut achados = HashMap::new();
        let mut perguntar = Vec::new();
        for pedido in codigos {
            let Some(codigo) = canonico(pedido) else {
                continue;
            };
            let lembrado = arquivo.codigos.get(&codigo);
            // O selo pede a pergunta antes do nome quando o serviço nunca
            // disse nada dele (ou a marca dos efeitos andou:
            // [`Self::esquecer_os_selos`]), ou quando o guardado está perto de
            // vencer.
            let selo_em_dia = lembrado.is_some_and(|l| match &l.selo {
                None => l.selo_conhecido,
                Some(_) if !l.selo_conhecido => false,
                Some(transporte) => CodigoDoServidor::ler(&codigo)
                    .ok()
                    .and_then(|lido| selo_que_vale(chave, transporte, &lido, agora))
                    .is_some_and(|selo| {
                        selo.valido_ate
                            .saturating_sub(u64::try_from(agora).unwrap_or(0))
                            > RENOVAR_O_SELO_ANTES
                    }),
            });
            match lembrado {
                Some(Lembrado {
                    nome: Some(nome),
                    em,
                    ..
                }) if agora - em < VALE_COM_NOME && selo_em_dia => {
                    achados.insert(pedido.clone(), nome.clone());
                }
                Some(Lembrado { nome: None, em, .. })
                    if agora - em < VALE_SEM_NOME && selo_em_dia => {}
                lembrado => {
                    // Vencido: o nome de antes continua valendo enquanto o
                    // serviço não diz outra coisa.
                    if let Some(Lembrado {
                        nome: Some(nome), ..
                    }) = lembrado
                    {
                        achados.insert(pedido.clone(), nome.clone());
                    }
                    if !perguntar.contains(&codigo) {
                        perguntar.push(codigo);
                    }
                }
            }
        }
        perguntar.truncate(PERGUNTAS_POR_PEDIDO);
        (achados, perguntar)
    }

    /// **Os nomes de `codigos`**: os guardados que valem e, para os outros, a
    /// pergunta ao serviço de contas desta conta, conferida — que traz junto
    /// o selo do servidor, guardado para [`Self::selos`]. A chave da
    /// resposta é o código como foi pedido; código sem nome não aparece.
    pub(crate) async fn nomes(
        &self,
        conta: &crate::conta::ContaDoApp,
        config: &str,
        codigos: &[String],
    ) -> HashMap<String, String> {
        let (mut achados, perguntar) = self.separar(codigos, agora());
        if perguntar.is_empty() {
            return achados;
        }
        let Ok(aberta) = conta.conta(config) else {
            return achados;
        };
        let mut respostas = Vec::new();
        for codigo in &perguntar {
            let Ok(lido) = CodigoDoServidor::ler(codigo) else {
                continue;
            };
            match aberta.ficha_do_codigo(&lido).await {
                Ok(ficha) => respostas.push((
                    codigo.clone(),
                    ficha.nome.map(|n| n.to_string()),
                    ficha.selo,
                )),
                // Sem chave ou sem serviço: não adianta perguntar os outros.
                Err(ErroDoNome::SemChave | ErroDoNome::SemServico | ErroDoNome::Limite) => break,
                // Uma resposta que não confere não vira nome nem «sem nome».
                Err(erro) => {
                    tracing::warn!(%erro, "o nome de um servidor não conferiu");
                }
            }
        }
        if respostas.is_empty() {
            return achados;
        }
        let mut arquivo = self.ler();
        let em = agora();
        for (codigo, nome, selo) in respostas {
            for pedido in codigos {
                if canonico(pedido).as_deref() == Some(codigo.as_str()) {
                    match &nome {
                        Some(nome) => {
                            achados.insert(pedido.clone(), nome.clone());
                        }
                        None => {
                            achados.remove(pedido);
                        }
                    }
                }
            }
            arquivo.codigos.insert(
                codigo,
                Lembrado {
                    nome,
                    em,
                    selo,
                    selo_conhecido: true,
                },
            );
        }
        self.gravar(arquivo);
        achados
    }
}

#[cfg(test)]
mod testes {
    #![allow(clippy::unwrap_used, reason = "num teste, o pânico é o relatório")]
    use super::*;

    const A: &str = "7JYFP-0GJV9-SRZ2E-1AVFY";
    const B: &str = "040G2-08104-0G208-1040A";

    /// O selo Premium de [`A`] dos vetores do `seele_proto::selo_do_servidor`
    /// (chave de teste de semente `0x07`), emitido em [`EMITIDO`] e valendo
    /// um dia.
    const SELO_DE_A: &str = "ATdKWUZQMEdKVjlTUloyRTFBVkZZAICFyNgGgKjN2AY.\
                             Y7dxM1KAjHrQ0CtVkgZ45TL8okgSkiAmzuYCXj_teSzNrcGOgTAqTBfh6EjYp4RHhJ2wHaFIzX_7dIyAjbdIBw";
    const EMITIDO: i64 = 1_796_342_400;
    const UM_DIA: i64 = 24 * 3600;

    /// A pública da chave de teste do serviço.
    fn chave() -> [u8; 32] {
        seele_ffi::credencial_premium::chave_publica_do_texto(
            "6kpsY-KcUgq-9VB7Ey7F-ZVHdq6-vnuSQh7qaRRG0iw",
        )
        .unwrap()
    }

    fn marcar_o_selo_conhecido(nomes: &NomesDosServidores) {
        let mut arquivo = nomes.ler();
        for lembrado in arquivo.codigos.values_mut() {
            lembrado.selo_conhecido = true;
        }
        nomes.gravar(arquivo);
    }

    /// Guarda `codigo` com nome, conferido em `em`, e o `selo`.
    fn guardar(nomes: &NomesDosServidores, codigo: &str, em: i64, selo: Option<&str>) {
        let mut arquivo = nomes.ler();
        arquivo.codigos.insert(
            codigo.to_owned(),
            Lembrado {
                nome: Some("esquiz0boys".to_owned()),
                em,
                selo: selo.map(str::to_owned),
                selo_conhecido: true,
            },
        );
        nomes.gravar(arquivo);
    }

    #[test]
    fn o_selo_guardado_e_conferido_a_cada_leitura() {
        let (_pasta, nomes) = cache();
        guardar(&nomes, A, EMITIDO, Some(SELO_DE_A));
        let minusculo = A.replace('-', "").to_lowercase();
        let pedido = vec![minusculo.clone(), B.to_owned()];
        let selos = nomes.selos_com(Some(&chave()), &pedido, EMITIDO + 60);
        assert_eq!(selos.len(), 1);
        assert_eq!(
            selos.get(&minusculo),
            Some(&SeloNaTela {
                tipo: "premium",
                valido_ate: 1_796_428_800,
            })
        );
        // Vencido: nada, mesmo guardado.
        assert!(nomes
            .selos_com(Some(&chave()), &pedido, EMITIDO + UM_DIA)
            .is_empty());
        // Sem a chave do serviço, ou com outra: nada.
        assert!(nomes.selos_com(None, &pedido, EMITIDO + 60).is_empty());
        assert!(nomes
            .selos_com(Some(&[3; 32]), &pedido, EMITIDO + 60)
            .is_empty());
        // O selo de A escrito à mão na linha de B não vale para B.
        guardar(&nomes, B, EMITIDO, Some(SELO_DE_A));
        assert!(!nomes
            .selos_com(Some(&chave()), &[B.to_owned()], EMITIDO + 60)
            .contains_key(B));
        // Um selo adulterado (Premium virou Beta tester) também não.
        let adulterado = SELO_DE_A.replacen("AICF", "AYCF", 1);
        guardar(&nomes, A, EMITIDO, Some(&adulterado));
        assert!(nomes
            .selos_com(Some(&chave()), &[A.to_owned()], EMITIDO + 60)
            .is_empty());
    }

    #[test]
    fn o_selo_perto_de_vencer_e_perguntado_e_o_lembrar_nao_o_apaga() {
        let (_pasta, nomes) = cache();
        guardar(&nomes, A, EMITIDO, Some(SELO_DE_A));
        let pedido = vec![A.to_owned()];
        let chave = chave();
        let (achados, perguntar) = nomes.separar_com(Some(&chave), &pedido, EMITIDO + 60);
        assert_eq!(achados.get(A).map(String::as_str), Some("esquiz0boys"));
        assert!(
            perguntar.is_empty(),
            "selo novo e nome novo: nada a perguntar"
        );
        // A seis horas do fim (ou depois), o selo pede a pergunta; o nome
        // continua à vista.
        let quase = EMITIDO + UM_DIA - i64::try_from(RENOVAR_O_SELO_ANTES).unwrap();
        let (achados, perguntar) = nomes.separar_com(Some(&chave), &pedido, quase);
        assert_eq!(achados.get(A).map(String::as_str), Some("esquiz0boys"));
        assert_eq!(perguntar, pedido);
        // O `resolver_nome` lembra o par sem apagar o selo.
        nomes.lembrar(A, "esquiz0boys");
        assert!(!nomes
            .selos_com(Some(&chave), &pedido, EMITIDO + 60)
            .is_empty());
    }

    /// A marca dos efeitos andou: o selo novo e o nome novo voltam a ser
    /// perguntados, sem sumir da tela enquanto a resposta não vem.
    #[test]
    fn esquecer_os_selos_pede_a_pergunta_sem_tirar_o_que_esta_a_vista() {
        let (_pasta, nomes) = cache();
        guardar(&nomes, A, EMITIDO, Some(SELO_DE_A));
        guardar(&nomes, B, EMITIDO, None);
        let pedido = vec![A.to_owned(), B.to_owned()];
        let chave = chave();
        let (_, perguntar) = nomes.separar_com(Some(&chave), &pedido, EMITIDO + 60);
        assert!(perguntar.is_empty());
        nomes.esquecer_os_selos();
        let (achados, perguntar) = nomes.separar_com(Some(&chave), &pedido, EMITIDO + 60);
        assert_eq!(perguntar, pedido);
        assert_eq!(achados.get(A).map(String::as_str), Some("esquiz0boys"));
        assert_eq!(
            nomes.selos_com(Some(&chave), &pedido, EMITIDO + 60).len(),
            1,
            "o selo guardado continua à vista até a resposta"
        );
    }

    fn cache() -> (tempfile::TempDir, NomesDosServidores) {
        let pasta = tempfile::tempdir().unwrap();
        let nomes = NomesDosServidores::em(pasta.path().to_str().unwrap());
        (pasta, nomes)
    }

    #[test]
    fn o_lembrado_vale_um_dia_e_depois_e_perguntado_sem_sumir() {
        let (_pasta, nomes) = cache();
        nomes.lembrar(&A.replace('-', "").to_lowercase(), "esquiz0boys");
        let pedido = vec![A.to_owned(), B.to_owned()];
        let (achados, perguntar) = nomes.separar(&pedido, agora());
        assert_eq!(achados.get(A).map(String::as_str), Some("esquiz0boys"));
        // O `resolver` não diz se há selo: A é perguntado uma vez, com o
        // nome já à vista.
        assert_eq!(perguntar, vec![A.to_owned(), B.to_owned()]);
        marcar_o_selo_conhecido(&nomes);
        let (achados, perguntar) = nomes.separar(&pedido, agora());
        assert_eq!(achados.get(A).map(String::as_str), Some("esquiz0boys"));
        assert_eq!(perguntar, vec![B.to_owned()], "o desconhecido é perguntado");

        // Um dia depois: perguntado de novo, e o nome de antes continua.
        let (achados, perguntar) = nomes.separar(&pedido, agora() + VALE_COM_NOME + 1);
        assert_eq!(achados.get(A).map(String::as_str), Some("esquiz0boys"));
        assert_eq!(perguntar, vec![A.to_owned(), B.to_owned()]);
    }

    #[test]
    fn sem_nome_vale_seis_horas_e_texto_que_nao_e_codigo_nao_e_perguntado() {
        let (_pasta, nomes) = cache();
        let mut arquivo = nomes.ler();
        arquivo.codigos.insert(
            B.to_owned(),
            Lembrado {
                nome: None,
                em: agora(),
                selo: None,
                selo_conhecido: true,
            },
        );
        nomes.gravar(arquivo);
        let pedido = vec![B.to_owned(), "216.238.100.11:9000".to_owned()];
        let (achados, perguntar) = nomes.separar(&pedido, agora());
        assert!(achados.is_empty());
        assert!(perguntar.is_empty());
        let (_, perguntar) = nomes.separar(&pedido, agora() + VALE_SEM_NOME + 1);
        assert_eq!(perguntar, vec![B.to_owned()]);
    }

    #[test]
    fn o_arquivo_torto_e_cache_vazio_e_o_teto_tira_os_mais_velhos() {
        let (pasta, nomes) = cache();
        std::fs::write(pasta.path().join("nomes-dos-servidores.json"), b"{torto").unwrap();
        assert!(nomes.ler().codigos.is_empty());
        let mut arquivo = Arquivo::default();
        for i in 0..(TETO_DE_GUARDADOS + 3) {
            let codigo =
                CodigoDoServidor::da_impressao(&[u8::try_from(i % 251).unwrap(); 32]).to_string();
            arquivo.codigos.insert(
                format!("{codigo}-{i}"),
                Lembrado {
                    nome: None,
                    em: i64::try_from(i).unwrap(),
                    selo: None,
                    selo_conhecido: true,
                },
            );
        }
        nomes.gravar(arquivo);
        let lido = nomes.ler();
        assert_eq!(lido.codigos.len(), TETO_DE_GUARDADOS);
        assert!(
            lido.codigos.values().all(|l| l.em >= 3),
            "os mais velhos saíram"
        );
    }

    #[test]
    fn um_pedido_pergunta_no_maximo_oito() {
        let (_pasta, nomes) = cache();
        let pedido: Vec<String> = (0..20_u8)
            .map(|i| CodigoDoServidor::da_impressao(&[i; 32]).to_string())
            .collect();
        let (_, perguntar) = nomes.separar(&pedido, agora());
        assert_eq!(perguntar.len(), PERGUNTAS_POR_PEDIDO);
    }
}
