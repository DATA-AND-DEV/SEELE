//! O serviço de contas do SEELE (`docs/superpowers/specs/2026-12-01-conta-seele-design.md`).
//!
//! Um processo HTTP atrás do proxy TLS da VPS, com todo o estado num SQLite.
//! Ele guarda, por conta: a chave pública da identidade (que **é** a conta), o
//! e-mail, o sal e o hash da chave de autenticação, o cofre (a chave da
//! identidade cifrada no aparelho, que ele não consegue abrir) e as listas
//! cifradas. A senha nunca chega aqui; nem a chave. Desde a 2.0.2, também o
//! cofre de imagens: a foto e a capa do perfil, cifradas no aparelho.
//!
//! O contrato da API está no plano
//! (`docs/superpowers/plans/2026-12-01-alcance-e-conta.md`, «Contrato da API») e
//! as decisões que o completam em `docs/implantar-contas.md`.
//!
//! Desde a 2.0.2 ele guarda também os **direitos** (desenho de hospedagem,
//! nomes e Premium, pedaço B): a assinatura, a família, os nomes
//! personalizados e os servidores da frota. Tudo atrás de uma chave geral
//! desligada ([`Config::premium_ligado`]), com o pagamento numa tomada vazia
//! ([`Cobranca`], [`SemCobranca`]). Ele nunca guarda conteúdo de servidor.
//!
//! **Sem estado em memória que não possa cair:** desafios, sessões, limites de
//! tentativa e a fila de e-mail moram no banco. Matar o processo no meio de
//! qualquer coisa e subir de novo não perde nada que importe.
//! A única coisa em memória são os sinos da espera longa (`GET /v1/eventos`,
//! desde a 2.0.7): quem espera é acordado por eles, e um reinício só faz cada
//! aparelho pedir de novo.

pub mod administracao;
mod aparencia_real;
mod banco;
pub mod beta;
mod chave_do_servico;
mod cobranca;
mod correio;
mod cripto;
mod efeitos;
mod eventos;
mod http;
mod interno;
mod limites;
mod mods_pelo_painel;
mod planos;
mod plataforma;
mod rotas;
mod servico;

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

pub use chave_do_servico::ChaveDoServico;
pub use cobranca::{
    AvisoDeCobranca, ChaveDaConta, Cobranca, ErroDeCobranca, IdDaAssinatura, SemCobranca,
    UrlDePagamento,
};
pub use correio::smtp::{ModoTls, Smtp};
pub use correio::{Correio, CorreioMemoria, CorreioRegistro, Entrega, Mensagem};
pub use http::servir;
pub use planos::{Plano, Planos};
pub use servico::Servico;

/// O que muda de uma implantação para outra.
#[derive(Debug, Clone)]
pub struct Config {
    /// O arquivo SQLite. A pasta precisa existir.
    pub banco: PathBuf,
    /// O endereço público do serviço, sem a barra final, para o link de
    /// confirmação do e-mail (ex.: `https://contas.seele.exemplo`).
    pub url_publica: String,
    /// O custo do Argon2id com que o servidor guarda a chave de autenticação.
    pub argon: ParametrosArgon,
    /// Ler o IP de quem pede do `X-Forwarded-For` quando a conexão vem do
    /// próprio aparelho (o proxy TLS na mesma VPS). Sem isto, todo mundo teria
    /// o IP do proxy e um só limite de tentativas.
    pub confiar_proxy: bool,
    /// Os limites de tentativa e de tamanho.
    pub limites: Limites,
    /// As origens de navegador que podem chamar a API (CORS), como
    /// `https://seele.exemplo`: a página do navegador entra na conta (C4).
    /// Vazio, nenhuma.
    pub origens: Vec<String>,
    /// A chave geral do Premium (`--premium-ligado`), desligada por padrão.
    /// Desligada, as rotas de leitura funcionam e toda rota que contrata,
    /// compra ou cria responde `403 premium_em_breve`; a concessão manual do
    /// administrador (`seele-contas conceder`) continua valendo.
    pub premium_ligado: bool,
    /// Os planos, as chaves e o resto da plataforma.
    pub plataforma: Plataforma,
}

/// O que a plataforma (pedaço B) precisa além da conta.
#[derive(Debug, Clone, Default)]
pub struct Plataforma {
    /// Os números do `planos.toml` (`--planos`). Sem arquivo, nenhum plano.
    pub planos: Planos,
    /// A chave que assina a credencial Premium e os nomes
    /// (`--chave-do-servico`). Sem ela, `POST /v1/credencial` e
    /// `GET /v1/resolver/{nome}` respondem `503 sem_chave_do_servico`.
    pub chave_do_servico: Option<ChaveDoServico>,
    /// A chave pública Ed25519 da frota (`--chave-da-frota`). Sem ela, as rotas
    /// `/interno/` respondem 404.
    pub chave_da_frota: Option<[u8; 32]>,
    /// A Administração no painel (`--admin-no-painel`), desligada por padrão:
    /// desligada, toda rota `/v1/admin/*` responde 404 e `GET /v1/plano` diz
    /// `administrador: false`; a linha de comando continua valendo.
    pub admin_no_painel: bool,
}

/// O custo do Argon2id do servidor.
///
/// A entrada já é uma chave de 32 bytes que o aparelho tirou da senha com o
/// Argon2id dele (C2): o hash daqui não protege uma senha fraca, protege a
/// chave de autenticação se o banco vazar. O padrão é o mínimo recomendado pela
/// OWASP para o Argon2id (19 MiB, 2 passadas).
#[derive(Debug, Clone, Copy)]
pub struct ParametrosArgon {
    /// Memória em KiB.
    pub memoria_kib: u32,
    /// Passadas.
    pub passadas: u32,
    /// Paralelismo.
    pub paralelismo: u32,
}

impl ParametrosArgon {
    /// O padrão de produção.
    pub fn padrao() -> Self {
        ParametrosArgon {
            memoria_kib: 19 * 1024,
            passadas: 2,
            paralelismo: 1,
        }
    }

    /// Barato, só para testes.
    pub fn para_teste() -> Self {
        ParametrosArgon {
            memoria_kib: 64,
            passadas: 1,
            paralelismo: 1,
        }
    }
}

/// Os limites de tentativa (por IP e por conta, numa janela fixa) e de tamanho.
#[derive(Debug, Clone)]
pub struct Limites {
    /// A janela dos contadores, em segundos.
    pub janela: u64,
    /// Desafios pedidos por IP na janela.
    pub desafios_por_ip: u32,
    /// Contas criadas (tentativas) por IP na janela.
    pub criar_por_ip: u32,
    /// Pedidos de sal por IP na janela.
    pub sal_por_ip: u32,
    /// Confirmações (tentativas) por IP na janela.
    pub confirmar_por_ip: u32,
    /// Tentativas de entrar por IP na janela.
    pub entrar_por_ip: u32,
    /// Tentativas **erradas** de entrar por conta (e-mail) na janela.
    pub falhas_por_conta: u32,
    /// Pedidos assinados (trocar senha, apagar) por IP na janela.
    pub assinados_por_ip: u32,
    /// Pedidos com sessão por IP na janela.
    pub sessao_por_ip: u32,
    /// Itens guardados por conta.
    pub itens_por_conta: u32,
    /// Bytes de lista cifrada guardados por conta.
    pub bytes_por_conta: u64,
    /// Bytes do cofre de imagens (a foto e a capa do perfil, cifradas)
    /// guardados por conta.
    pub bytes_de_imagens_por_conta: u64,
    /// Perguntas «este nome está livre?» por IP na janela (sem sessão).
    pub disponivel_por_ip: u32,
    /// Resoluções de nome por IP na janela (sem sessão).
    pub resolver_por_ip: u32,
}

impl Limites {
    /// O padrão de produção.
    pub fn padrao() -> Self {
        Limites {
            janela: 15 * 60,
            desafios_por_ip: 120,
            criar_por_ip: 10,
            sal_por_ip: 60,
            confirmar_por_ip: 30,
            entrar_por_ip: 30,
            falhas_por_conta: 10,
            assinados_por_ip: 20,
            sessao_por_ip: 1200,
            itens_por_conta: 5000,
            bytes_por_conta: 16 * 1024 * 1024,
            bytes_de_imagens_por_conta: 25 * 1024 * 1024,
            disponivel_por_ip: 120,
            resolver_por_ip: 600,
        }
    }
}

/// O relógio do serviço, em segundos Unix. O de verdade, ou um que o teste anda.
#[derive(Debug, Clone)]
pub struct Relogio(Option<Arc<AtomicU64>>);

impl Relogio {
    /// O relógio do sistema.
    pub fn sistema() -> Self {
        Relogio(None)
    }

    /// Um relógio parado em `agora`, que só anda com [`Relogio::avancar`].
    pub fn manual(agora: u64) -> Self {
        Relogio(Some(Arc::new(AtomicU64::new(agora))))
    }

    /// Anda um relógio manual (no do sistema, não faz nada).
    pub fn avancar(&self, segundos: u64) {
        if let Some(manual) = &self.0 {
            manual.fetch_add(segundos, Ordering::SeqCst);
        }
    }

    /// Agora, em segundos Unix.
    pub fn agora(&self) -> u64 {
        match &self.0 {
            Some(manual) => manual.load(Ordering::SeqCst),
            None => SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0),
        }
    }
}
