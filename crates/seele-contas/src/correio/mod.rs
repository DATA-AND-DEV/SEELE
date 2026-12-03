//! O e-mail: a fila no banco, quem entrega, os textos e o formato MIME.
//!
//! O pedido HTTP só grava a mensagem na tabela `correio`; o entregador
//! ([`crate::Servico::entregar_correio`]) manda e apaga. Assim a resposta não
//! espera o SMTP (nem conta pelo tempo se havia e-mail a mandar), e uma queda
//! no meio não perde a confirmação de ninguém.

pub(crate) mod mime;
pub(crate) mod smtp;
pub(crate) mod textos;

use std::future::Future;
use std::io::Write as _;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use mime::Cabecalhos;

/// Uma mensagem: o texto puro e, se houver, a mesma coisa em HTML.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mensagem {
    /// O endereço, como a pessoa escreveu.
    pub para: String,
    /// O assunto.
    pub assunto: String,
    /// O corpo, texto puro.
    pub corpo: String,
    /// O corpo em HTML. Com ele, a mensagem sai `multipart/alternative`.
    pub html: Option<String>,
}

/// Os segundos Unix de agora (zero se o relógio estiver antes de 1970).
fn agora_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// A mensagem inteira, pronta para o `DATA` do SMTP (ou para o registro).
pub(crate) fn mensagem_mime(
    cabecalhos: &Cabecalhos,
    mensagem: &Mensagem,
) -> Result<String, String> {
    let aleatorio = crate::cripto::aleatorio::<32>().map_err(|e| e.to_string())?;
    mime::montar(cabecalhos, mensagem, agora_unix(), aleatorio)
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
///
/// Primeiro o texto puro, legível (o link se copia dali), depois a mensagem
/// MIME exatamente como iria para o SMTP.
#[derive(Debug, Clone)]
pub struct CorreioRegistro {
    destino: Option<PathBuf>,
    cabecalhos: Cabecalhos,
}

impl CorreioRegistro {
    /// Na saída de erro.
    pub fn na_saida() -> Self {
        CorreioRegistro {
            destino: None,
            cabecalhos: Cabecalhos::default(),
        }
    }

    /// Acrescentando a um arquivo.
    pub fn no_arquivo(caminho: PathBuf) -> Self {
        CorreioRegistro {
            destino: Some(caminho),
            cabecalhos: Cabecalhos::default(),
        }
    }

    /// O remetente e o endereço de resposta dos cabeçalhos (padrão:
    /// `contas@seele.sh` e `contact@seele.sh`).
    pub fn com_remetente(
        mut self,
        remetente: &str,
        responder_para: Option<&str>,
    ) -> Result<Self, String> {
        self.cabecalhos = Cabecalhos::novos(remetente, responder_para)?;
        Ok(self)
    }
}

impl Correio for CorreioRegistro {
    fn enviar<'a>(&'a self, mensagem: &'a Mensagem) -> Entrega<'a> {
        Box::pin(async move {
            let mime = mensagem_mime(&self.cabecalhos, mensagem)?;
            let texto = format!(
                "--- e-mail (modo registrar) ---\nPara: {}\nAssunto: {}\n\n{}\n\
                 --- a mensagem MIME, como iria para o SMTP ---\n{}--- fim ---\n",
                mensagem.para, mensagem.assunto, mensagem.corpo, mime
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

/// Uma data Unix no horário de Brasília, para os textos: «3 de dezembro de
/// 2026, às 14:32 (horário de Brasília)». O servidor não sabe o fuso de cada
/// pessoa, e Brasília é o melhor palpite para um produto em português. UTC−3
/// fixo: o Brasil não tem horário de verão desde 2019.
pub(crate) fn data_brasilia(segundos: u64) -> String {
    const MESES: [&str; 12] = [
        "janeiro",
        "fevereiro",
        "março",
        "abril",
        "maio",
        "junho",
        "julho",
        "agosto",
        "setembro",
        "outubro",
        "novembro",
        "dezembro",
    ];
    let (ano, mes, dia, _, resto) = calendario(segundos.saturating_sub(3 * 3600));
    let nome_mes = MESES.get((mes - 1) as usize).copied().unwrap_or("janeiro");
    // O primeiro dia do mês se escreve com o ordinal: «1º de julho».
    let dia = if dia == 1 {
        "1º".to_owned()
    } else {
        dia.to_string()
    };
    format!(
        "{dia} de {nome_mes} de {ano}, às {:02}:{:02} (horário de Brasília)",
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
    fn a_data_sai_no_horario_de_brasilia() {
        // 2026-12-03 17:32 UTC.
        assert_eq!(
            data_brasilia(1_796_319_120),
            "3 de dezembro de 2026, às 14:32 (horário de Brasília)"
        );
        // 2027-01-15 08:00 UTC.
        assert_eq!(
            data_brasilia(1_800_000_000),
            "15 de janeiro de 2027, às 05:00 (horário de Brasília)"
        );
        // A virada do dia: 2000-03-01 02:00 UTC ainda é 29 de fevereiro.
        assert_eq!(
            data_brasilia(951_876_000),
            "29 de fevereiro de 2000, às 23:00 (horário de Brasília)"
        );
        // A virada do ano: 2027-01-01 01:05 UTC.
        assert_eq!(
            data_brasilia(1_798_765_500),
            "31 de dezembro de 2026, às 22:05 (horário de Brasília)"
        );
        // Em julho (inverno, quando haveria horário de verão no hemisfério
        // norte) continua UTC−3: 2026-07-01 12:00 UTC.
        assert_eq!(
            data_brasilia(1_782_907_200),
            "1º de julho de 2026, às 09:00 (horário de Brasília)"
        );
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
