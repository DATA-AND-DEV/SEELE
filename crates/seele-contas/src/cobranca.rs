//! A tomada do pagamento: o trait [`Cobranca`], e a única implementação de
//! hoje, [`SemCobranca`], que responde [`ErroDeCobranca::Indisponivel`] a tudo.
//!
//! O desenho de hospedagem, nomes e Premium (pedaço B) constrói o Premium de
//! verdade, mas desligado, porque ainda não há meio de pagamento nem preço. Um
//! provedor (Stripe, Pix…) entra depois como mais uma implementação, sem mexer
//! nas rotas. **O estado de uma assinatura muda só por um [`AvisoDeCobranca`]
//! ou pela concessão do administrador** (`seele-contas conceder`): nenhuma rota
//! dá direito sem um dos dois.

/// A conta, pela chave pública da identidade.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChaveDaConta(pub [u8; 32]);

/// Para onde mandar a pessoa pagar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UrlDePagamento(pub String);

/// Uma assinatura, pelo id dela na tabela `assinaturas`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IdDaAssinatura(pub i64);

/// O que o provedor diz num aviso (webhook) já conferido.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AvisoDeCobranca {
    /// A assinatura do `plano` está paga até `ate` (segundos Unix).
    AssinaturaPaga {
        /// De quem.
        conta: ChaveDaConta,
        /// Qual plano do `planos.toml`.
        plano: String,
        /// Até quando.
        ate: u64,
    },
    /// A assinatura acabou (cancelada ou sem pagamento): passa à carência.
    AssinaturaEncerrada {
        /// De quem.
        conta: ChaveDaConta,
    },
    /// Um nome avulso pago até `ate`.
    NomePago {
        /// De quem.
        conta: ChaveDaConta,
        /// O nome, já na forma canônica.
        nome: String,
        /// Até quando.
        ate: u64,
    },
}

/// Por que a cobrança não andou.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroDeCobranca {
    /// Não há meio de pagamento ligado.
    Indisponivel,
    /// O aviso não é do provedor (assinatura errada) ou não lê.
    AvisoInvalido,
    /// O provedor recusou; o texto é para o registro, não para a pessoa.
    Provedor(String),
}

impl std::fmt::Display for ErroDeCobranca {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ErroDeCobranca::Indisponivel => f.write_str("sem meio de pagamento"),
            ErroDeCobranca::AvisoInvalido => f.write_str("aviso de cobrança inválido"),
            ErroDeCobranca::Provedor(texto) => write!(f, "o provedor recusou: {texto}"),
        }
    }
}

impl std::error::Error for ErroDeCobranca {}

/// O meio de pagamento.
pub trait Cobranca: Send + Sync {
    /// Começa a assinatura do `plano` e devolve para onde mandar a pessoa.
    fn iniciar_assinatura(
        &self,
        conta: &ChaveDaConta,
        plano: &str,
    ) -> Result<UrlDePagamento, ErroDeCobranca>;
    /// Começa a compra de um nome avulso.
    fn iniciar_compra_de_nome(
        &self,
        conta: &ChaveDaConta,
        nome: &str,
    ) -> Result<UrlDePagamento, ErroDeCobranca>;
    /// Cancela uma assinatura no provedor.
    fn cancelar(&self, assinatura: &IdDaAssinatura) -> Result<(), ErroDeCobranca>;
    /// Uma notificação assinada do provedor (webhook), já com a assinatura conferida.
    fn interpretar_aviso(
        &self,
        corpo: &[u8],
        cabecalhos: &[(String, String)],
    ) -> Result<AvisoDeCobranca, ErroDeCobranca>;
}

/// Sem meio de pagamento: tudo é [`ErroDeCobranca::Indisponivel`].
#[derive(Debug, Clone, Copy, Default)]
pub struct SemCobranca;

impl Cobranca for SemCobranca {
    fn iniciar_assinatura(
        &self,
        _conta: &ChaveDaConta,
        _plano: &str,
    ) -> Result<UrlDePagamento, ErroDeCobranca> {
        Err(ErroDeCobranca::Indisponivel)
    }

    fn iniciar_compra_de_nome(
        &self,
        _conta: &ChaveDaConta,
        _nome: &str,
    ) -> Result<UrlDePagamento, ErroDeCobranca> {
        Err(ErroDeCobranca::Indisponivel)
    }

    fn cancelar(&self, _assinatura: &IdDaAssinatura) -> Result<(), ErroDeCobranca> {
        Err(ErroDeCobranca::Indisponivel)
    }

    fn interpretar_aviso(
        &self,
        _corpo: &[u8],
        _cabecalhos: &[(String, String)],
    ) -> Result<AvisoDeCobranca, ErroDeCobranca> {
        Err(ErroDeCobranca::Indisponivel)
    }
}
