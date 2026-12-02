//! O e-mail: a fila no banco, quem entrega e os textos.
//!
//! O pedido HTTP só grava a mensagem na tabela `correio`; o entregador
//! ([`crate::Servico::entregar_correio`]) manda e apaga. Assim a resposta não
//! espera o SMTP (nem conta pelo tempo se havia e-mail a mandar), e uma queda
//! no meio não perde a confirmação de ninguém.

pub(crate) mod smtp;

use std::future::Future;
use std::io::Write as _;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

/// Uma mensagem de texto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mensagem {
    /// O endereço, como a pessoa escreveu.
    pub para: String,
    /// O assunto.
    pub assunto: String,
    /// O corpo, texto puro.
    pub corpo: String,
}

/// A entrega futura de um [`Correio`].
pub type Entrega<'a> = Pin<Box<dyn Future<Output = Result<(), String>> + Send + 'a>>;

/// Quem entrega as mensagens da fila.
pub trait Correio: Send + Sync {
    /// Manda uma mensagem. Erro = fica na fila e tenta de novo mais tarde.
    fn enviar<'a>(&'a self, mensagem: &'a Mensagem) -> Entrega<'a>;
}

/// Guarda as mensagens na memória. Para testes.
#[derive(Debug, Clone, Default)]
pub struct CorreioMemoria(Arc<Mutex<Vec<Mensagem>>>);

impl CorreioMemoria {
    /// Tudo o que já foi mandado, na ordem.
    pub fn mensagens(&self) -> Vec<Mensagem> {
        self.0.lock().map(|m| m.clone()).unwrap_or_default()
    }
}

impl Correio for CorreioMemoria {
    fn enviar<'a>(&'a self, mensagem: &'a Mensagem) -> Entrega<'a> {
        Box::pin(async move {
            self.0
                .lock()
                .map_err(|_| "memória envenenada".to_owned())?
                .push(mensagem.clone());
            Ok(())
        })
    }
}

/// O modo «registrar em log»: escreve a mensagem inteira num arquivo (ou na
/// saída de erro), em vez de mandar. Para testar a implantação antes de ter o
/// SMTP. **Não use em produção:** o link de confirmação fica no log.
#[derive(Debug, Clone)]
pub struct CorreioRegistro {
    destino: Option<PathBuf>,
}

impl CorreioRegistro {
    /// Na saída de erro.
    pub fn na_saida() -> Self {
        CorreioRegistro { destino: None }
    }

    /// Acrescentando a um arquivo.
    pub fn no_arquivo(caminho: PathBuf) -> Self {
        CorreioRegistro {
            destino: Some(caminho),
        }
    }
}

impl Correio for CorreioRegistro {
    fn enviar<'a>(&'a self, mensagem: &'a Mensagem) -> Entrega<'a> {
        Box::pin(async move {
            let texto = format!(
                "--- e-mail (modo registrar) ---\nPara: {}\nAssunto: {}\n\n{}\n--- fim ---\n",
                mensagem.para, mensagem.assunto, mensagem.corpo
            );
            match &self.destino {
                None => {
                    eprint!("{texto}");
                    Ok(())
                }
                Some(caminho) => std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(caminho)
                    .and_then(|mut arquivo| arquivo.write_all(texto.as_bytes()))
                    .map_err(|e| e.to_string()),
            }
        })
    }
}

/// Os textos das mensagens.
pub(crate) mod textos {
    use super::Mensagem;

    pub(crate) fn confirmar(para: &str, link: &str) -> Mensagem {
        Mensagem {
            para: para.to_owned(),
            assunto: "Confirme o seu e-mail na conta SEELE".to_owned(),
            corpo: format!(
                "Olá!\n\n\
                 Alguém (provavelmente você) criou uma conta SEELE com este endereço. \
                 Para confirmar, abra o link abaixo e aperte o botão:\n\n\
                 {link}\n\n\
                 O link vale por 48 horas. Se não foi você, ignore esta mensagem: \
                 sem a confirmação, ninguém entra na conta por este endereço.\n"
            ),
        }
    }

    pub(crate) fn email_ja_tem_conta(para: &str) -> Mensagem {
        Mensagem {
            para: para.to_owned(),
            assunto: "Tentaram criar uma conta SEELE com o seu e-mail".to_owned(),
            corpo: "Olá!\n\n\
                    Alguém tentou criar uma conta SEELE com este endereço, que já tem uma \
                    conta. Nada mudou na sua conta.\n\n\
                    Se foi você, entre com a sua senha. Se esqueceu a senha, troque-a pela \
                    frase de 24 palavras.\n"
                .to_owned(),
        }
    }

    pub(crate) fn entrada_nova(para: &str, aparelho: &str, quando: &str) -> Mensagem {
        Mensagem {
            para: para.to_owned(),
            assunto: "Nova entrada na sua conta SEELE".to_owned(),
            corpo: format!(
                "Olá!\n\n\
                 A sua conta SEELE acabou de ser aberta num aparelho:\n\n\
                 Aparelho: {aparelho}\nQuando: {quando}\n\n\
                 Se foi você, não precisa fazer nada. Se não foi, troque a senha pela \
                 frase de 24 palavras e encerre esse aparelho em Configurações › Conta.\n"
            ),
        }
    }

    pub(crate) fn senha_trocada(para: &str, quando: &str) -> Mensagem {
        Mensagem {
            para: para.to_owned(),
            assunto: "A senha da sua conta SEELE mudou".to_owned(),
            corpo: format!(
                "Olá!\n\n\
                 A senha da sua conta SEELE foi trocada em {quando}, e os outros \
                 aparelhos conectados saíram.\n\n\
                 Se não foi você, alguém tem a sua frase de 24 palavras ou a chave de um \
                 aparelho seu: troque a senha de novo pela frase e, se puder, troque de \
                 identidade.\n"
            ),
        }
    }

    pub(crate) fn conta_apagada(para: &str, quando: &str) -> Mensagem {
        Mensagem {
            para: para.to_owned(),
            assunto: "A sua conta SEELE foi apagada".to_owned(),
            corpo: format!(
                "Olá!\n\n\
                 A sua conta SEELE foi apagada em {quando}. O servidor de contas não \
                 guarda mais nada dela; o backup expira no prazo dele.\n\n\
                 A sua identidade continua nos seus aparelhos e nas suas 24 palavras.\n"
            ),
        }
    }
}

/// O calendário de um instante Unix: (ano, mês, dia, dia da semana com
/// domingo = 0, segundos do dia). O algoritmo `civil_from_days` de Howard
/// Hinnant.
fn calendario(segundos: u64) -> (i64, i64, i64, i64, u64) {
    let dias = (segundos / 86_400) as i64;
    let z = dias + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let dia = doy - (153 * mp + 2) / 5 + 1;
    let mes = if mp < 10 { mp + 3 } else { mp - 9 };
    let ano = yoe + era * 400 + i64::from(mes <= 2);
    // 1970-01-01 foi uma quinta-feira.
    let semana = (dias + 4).rem_euclid(7);
    (ano, mes, dia, semana, segundos % 86_400)
}

/// Uma data Unix como `2027-01-15 08:00 UTC`, para os textos.
pub(crate) fn data_utc(segundos: u64) -> String {
    let (ano, mes, dia, _, resto) = calendario(segundos);
    format!(
        "{ano:04}-{mes:02}-{dia:02} {:02}:{:02} UTC",
        resto / 3600,
        (resto % 3600) / 60
    )
}

/// Uma data Unix no formato do cabeçalho `Date` (RFC 5322 §3.3).
pub(crate) fn data_rfc5322(segundos: u64) -> String {
    const SEMANA: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const MESES: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let (ano, mes, dia, semana, resto) = calendario(segundos);
    let nome_semana = SEMANA.get(semana as usize).copied().unwrap_or("Sun");
    let nome_mes = MESES.get((mes - 1) as usize).copied().unwrap_or("Jan");
    format!(
        "{nome_semana}, {dia:02} {nome_mes} {ano:04} {:02}:{:02}:{:02} +0000",
        resto / 3600,
        (resto % 3600) / 60,
        resto % 60
    )
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_data_sai_no_calendario_certo() {
        assert_eq!(data_utc(0), "1970-01-01 00:00 UTC");
        assert_eq!(data_utc(951_782_400), "2000-02-29 00:00 UTC");
        assert_eq!(data_utc(1_800_000_000), "2027-01-15 08:00 UTC");
    }

    #[test]
    fn a_data_do_cabecalho_tem_o_dia_da_semana() {
        assert_eq!(data_rfc5322(0), "Thu, 01 Jan 1970 00:00:00 +0000");
        assert_eq!(
            data_rfc5322(1_800_000_000),
            "Fri, 15 Jan 2027 08:00:00 +0000"
        );
    }
}
