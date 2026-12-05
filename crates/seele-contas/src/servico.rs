//! O serviço: o banco, o correio e o relógio.

use std::sync::{Arc, Mutex, MutexGuard};

use rusqlite::{params, Connection, OptionalExtension as _};

use crate::cobranca::{Cobranca, SemCobranca};
use crate::correio::{Correio, Mensagem};
use crate::{banco, cripto, limites, plataforma, Config, Relogio};

/// Quantas vezes uma mensagem é tentada antes de desistir.
const TENTATIVAS_DE_ENTREGA: u32 = 10;
/// Uma conta que não confirmou o e-mail some depois disto (segundos).
pub(crate) const PRAZO_DA_CONFIRMACAO: u64 = 48 * 3600;
/// Uma sessão parada por mais disto acaba (segundos).
pub(crate) const PRAZO_DA_SESSAO: u64 = 90 * 24 * 3600;
/// O desafio vale por isto (segundos), e uma vez só.
pub(crate) const PRAZO_DO_DESAFIO: u64 = 120;

/// O serviço de contas.
pub struct Servico {
    pub(crate) config: Config,
    pub(crate) relogio: Relogio,
    conexao: Mutex<Connection>,
    correio: Arc<dyn Correio>,
    /// A tomada do pagamento. Hoje, sempre [`SemCobranca`].
    pub(crate) cobranca: Arc<dyn Cobranca>,
    /// O segredo do sal falso, sorteado na primeira subida e guardado no banco.
    pub(crate) segredo: [u8; 32],
    /// Um hash de Argon2id que não é de ninguém, para o `/v1/entrar` de um
    /// e-mail sem conta custar o mesmo que o de um com conta.
    pub(crate) hash_de_ninguem: String,
    /// Quantas rotas rodam ao mesmo tempo. Cada Argon2id custa 19 MiB: sem
    /// teto, uma enxurrada de `/v1/entrar` de muitos IPs abriria centenas
    /// deles juntos e esgotaria a memória de uma VPS pequena. Os outros
    /// pedidos esperam a vez (o SQLite já os põe em fila de qualquer jeito).
    pub(crate) vagas: tokio::sync::Semaphore,
    /// Os sinos da espera longa (`GET /v1/eventos`): quem grava na conta
    /// toca o dela, e quem espera acorda.
    pub(crate) sinos: crate::eventos::Sinos,
}

impl std::fmt::Debug for Servico {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Servico")
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

/// Um erro ao abrir o serviço.
#[derive(Debug)]
pub struct ErroAoAbrir(pub String);

impl std::fmt::Display for ErroAoAbrir {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ErroAoAbrir {}

impl Servico {
    /// Abre o banco (criando o esquema se preciso) e monta o serviço, sem
    /// meio de pagamento ([`SemCobranca`]).
    pub fn abrir(
        config: Config,
        correio: Arc<dyn Correio>,
        relogio: Relogio,
    ) -> Result<Arc<Self>, ErroAoAbrir> {
        Self::abrir_com_cobranca(config, correio, relogio, Arc::new(SemCobranca))
    }

    /// [`Self::abrir`], com um meio de pagamento.
    pub fn abrir_com_cobranca(
        config: Config,
        correio: Arc<dyn Correio>,
        relogio: Relogio,
        cobranca: Arc<dyn Cobranca>,
    ) -> Result<Arc<Self>, ErroAoAbrir> {
        let erro = |e: rusqlite::Error| ErroAoAbrir(format!("banco {:?}: {e}", config.banco));
        let conexao = banco::abrir(&config.banco).map_err(erro)?;
        let segredo = segredo(&conexao).map_err(|e| ErroAoAbrir(e.to_string()))?;
        let hash_de_ninguem = cripto::hash_auth(config.argon, &[0; 32]).map_err(ErroAoAbrir)?;
        let vagas = std::thread::available_parallelism().map_or(2, |n| n.get().clamp(2, 8));
        Ok(Arc::new(Servico {
            vagas: tokio::sync::Semaphore::new(vagas),
            sinos: crate::eventos::Sinos::default(),
            hash_de_ninguem,
            config,
            relogio,
            conexao: Mutex::new(conexao),
            correio,
            cobranca,
            segredo,
        }))
    }

    /// A configuração com que foi aberto.
    pub fn config(&self) -> &Config {
        &self.config
    }

    pub(crate) fn banco(&self) -> MutexGuard<'_, Connection> {
        // Um pânico com o banco na mão não deixa a conexão num estado pior do
        // que uma transação desfeita: segue com ela.
        self.conexao
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Manda o que está na fila e já pode ir. Sem o banco na mão durante o
    /// envio: um SMTP lento não para os pedidos.
    pub async fn entregar_correio(&self) {
        let agora = self.relogio.agora();
        let pendentes: Vec<(i64, Mensagem, u32)> = {
            let banco = self.banco();
            let consulta = banco.prepare(
                "SELECT id, para, assunto, corpo, html, tentativas FROM correio
                 WHERE proxima <= ?1 ORDER BY id LIMIT 100",
            );
            match consulta.and_then(|mut consulta| {
                consulta
                    .query_map(params![agora], |linha| {
                        Ok((
                            linha.get(0)?,
                            Mensagem {
                                para: linha.get(1)?,
                                assunto: linha.get(2)?,
                                corpo: linha.get(3)?,
                                html: linha.get(4)?,
                            },
                            linha.get(5)?,
                        ))
                    })?
                    .collect()
            }) {
                Ok(pendentes) => pendentes,
                Err(erro) => {
                    eprintln!("correio: não consegui ler a fila: {erro}");
                    return;
                }
            }
        };
        for (id, mensagem, tentativas) in pendentes {
            let resultado = self.correio.enviar(&mensagem).await;
            let banco = self.banco();
            let gravado = match resultado {
                Ok(()) => banco.execute("DELETE FROM correio WHERE id = ?1", params![id]),
                Err(erro) if tentativas + 1 >= TENTATIVAS_DE_ENTREGA => {
                    eprintln!("correio: desisti de uma mensagem depois de {TENTATIVAS_DE_ENTREGA} tentativas: {erro}");
                    banco.execute("DELETE FROM correio WHERE id = ?1", params![id])
                }
                Err(erro) => {
                    eprintln!("correio: falhou ({erro}); tento de novo mais tarde");
                    // 1, 2, 4… minutos, até uma hora.
                    let espera = (60u64 << tentativas.min(6)).min(3600);
                    banco.execute(
                        "UPDATE correio SET tentativas = tentativas + 1, proxima = ?2 WHERE id = ?1",
                        params![id, agora + espera],
                    )
                }
            };
            if let Err(erro) = gravado {
                eprintln!("correio: não consegui atualizar a fila: {erro}");
            }
        }
    }

    /// Esquece o que venceu: desafios, janelas de tentativa, contas que nunca
    /// confirmaram o e-mail, sessões paradas. E anda o relógio dos direitos:
    /// assinaturas que venceram passam à carência, nomes sem direito ficam
    /// guardados e depois liberados (`plataforma::manter`).
    pub fn limpar(&self) {
        let agora = self.relogio.agora();
        let banco = self.banco();
        let resultado = (|| -> rusqlite::Result<()> {
            banco.execute("DELETE FROM desafios WHERE expira <= ?1", params![agora])?;
            banco.execute(
                "DELETE FROM confirmacoes WHERE expira <= ?1",
                params![agora],
            )?;
            banco.execute(
                "DELETE FROM contas WHERE confirmada = 0 AND criada_em + ?2 <= ?1",
                params![agora, PRAZO_DA_CONFIRMACAO],
            )?;
            banco.execute(
                "DELETE FROM sessoes WHERE visto_em + ?2 <= ?1",
                params![agora, PRAZO_DA_SESSAO],
            )?;
            // A janela dos erros do convite beta é de uma hora: a limpeza
            // espera a maior das duas.
            limites::limpar(
                &banco,
                agora,
                self.config
                    .limites
                    .janela
                    .max(crate::beta::JANELA_DO_ACEITE),
            )?;
            crate::beta::limpar(&banco, agora)?;
            crate::aparencia_real::limpar_as_orfas(&banco, agora)?;
            plataforma::manter(&banco, &self.config.plataforma.planos, agora)
        })();
        if let Err(erro) = resultado {
            eprintln!("limpeza: {erro}");
        }
    }
}

/// Põe uma mensagem na fila.
pub(crate) fn enfileirar(
    banco: &Connection,
    mensagem: &Mensagem,
    agora: u64,
) -> rusqlite::Result<()> {
    banco.execute(
        "INSERT INTO correio (para, assunto, corpo, html, proxima) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            mensagem.para,
            mensagem.assunto,
            mensagem.corpo,
            mensagem.html,
            agora
        ],
    )?;
    Ok(())
}

fn segredo(banco: &Connection) -> Result<[u8; 32], String> {
    let guardado: Option<Vec<u8>> = banco
        .query_row(
            "SELECT valor FROM meta WHERE chave = 'segredo-do-sal'",
            [],
            |linha| linha.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    if let Some(guardado) = guardado {
        return guardado
            .try_into()
            .map_err(|_| "segredo do sal com tamanho errado no banco".to_owned());
    }
    let novo = cripto::aleatorio::<32>().map_err(|e| e.to_string())?;
    banco
        .execute(
            "INSERT INTO meta (chave, valor) VALUES ('segredo-do-sal', ?1)",
            params![novo.to_vec()],
        )
        .map_err(|e| e.to_string())?;
    Ok(novo)
}
