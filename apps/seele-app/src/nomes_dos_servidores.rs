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

/// O que se sabe de um código.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Lembrado {
    /// O nome conferido, ou `None`: o serviço disse que não há.
    nome: Option<String>,
    /// Quando foi conferido, em segundos desde a época.
    em: i64,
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
        arquivo.codigos.insert(
            codigo,
            Lembrado {
                nome: Some(nome.to_owned()),
                em: agora(),
            },
        );
        self.gravar(arquivo);
    }

    /// Os nomes que valem agora, sem perguntar a ninguém, e os códigos que
    /// precisam ser perguntados (vencidos ou nunca vistos), na ordem pedida.
    fn separar(&self, codigos: &[String], agora: i64) -> (HashMap<String, String>, Vec<String>) {
        let arquivo = self.ler();
        let mut achados = HashMap::new();
        let mut perguntar = Vec::new();
        for pedido in codigos {
            let Some(codigo) = canonico(pedido) else {
                continue;
            };
            match arquivo.codigos.get(&codigo) {
                Some(Lembrado {
                    nome: Some(nome),
                    em,
                }) if agora - em < VALE_COM_NOME => {
                    achados.insert(pedido.clone(), nome.clone());
                }
                Some(Lembrado { nome: None, em }) if agora - em < VALE_SEM_NOME => {}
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
    /// pergunta ao serviço de contas desta conta, conferida. A chave da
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
            match aberta.nome_do_codigo(&lido).await {
                Ok(nome) => respostas.push((codigo.clone(), nome.map(|n| n.to_string()))),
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
        for (codigo, nome) in respostas {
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
            arquivo.codigos.insert(codigo, Lembrado { nome, em });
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
