//! **Abrir `seele://nome`** (emenda de 03/12/2026 ao ADR 0069; desenho de
//! hospedagem, nomes e Premium, pedaço F).
//!
//! O nome não acha servidor nenhum sozinho. Quem abre:
//!
//! 1. pergunta ao serviço de contas `GET /v1/resolver/{nome}` (público, sem
//!    sessão), que responde `{nome, codigo, assinatura}`;
//! 2. confere que o nome da resposta é o pedido e a assinatura Ed25519 do
//!    serviço sobre o apontamento
//!    (`seele_proto::nome_do_servidor::conferir_apontamento`), contra a chave
//!    pública que este aparelho conhece ([`super::premium::chave_do_servico`]);
//! 3. e devolve o código, com que quem chama segue **pelo caminho do convite
//!    curto** (`LinkPorNome::com_codigo`), que confere a impressão do servidor
//!    contra o código.
//!
//! **Não precisa de conta.** Qualquer um abre um nome; o serviço é o que a
//! conta deste aparelho usa (o padrão, ou o que a pessoa escolheu).

use serde::Deserialize;

use seele_proto::codigo_do_servidor::CodigoDoServidor;
use seele_proto::nome_do_servidor::{conferir_apontamento, NomeDoServidor};
pub use seele_proto::selo_do_servidor::SeloDoServidor;

use super::{Cliente, Conta, ErroDaConta};

/// A resposta do `GET /v1/resolver/{nome}`.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct RespostaDoResolver {
    /// O nome, como o serviço o guarda.
    pub nome: String,
    /// O código do servidor, em qualquer escrita que a leitura do código
    /// aceite.
    pub codigo: String,
    /// A assinatura do serviço, em base64url sem `=`.
    pub assinatura: String,
    /// O selo do servidor, no `nome-do-codigo` de um servidor ligado a uma
    /// conta Premium (`seele_proto::selo_do_servidor`). Ausente no
    /// `resolver` e num serviço anterior ao selo.
    #[serde(default)]
    pub selo: Option<String>,
}

/// A resposta do `GET /v1/selo-do-servidor/{codigo}`: só o transporte
/// importa, e é ele que se confere.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct RespostaDoSelo {
    /// O selo, no transporte `base64url.base64url`.
    pub selo: String,
}

/// **O que o serviço sabe de um código**, conferido: o nome `seele://` que
/// aponta para ele e o selo do servidor (o brilho do cartão na tela inicial).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FichaDoCodigo {
    /// O nome, se houver um.
    pub nome: Option<NomeDoServidor>,
    /// O selo do servidor **no transporte**, já conferido agora contra a
    /// chave do serviço e o código pedido. É o transporte, e não o selo lido,
    /// para quem guarda poder conferir de novo a cada leitura
    /// ([`selo_que_vale`]): o que está em disco não é verdade.
    pub selo: Option<String>,
}

/// Os segundos Unix deste relógio.
fn agora() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// O selo do servidor `codigo` em `transporte`, se ele vale agora: a
/// assinatura da chave do serviço que este aparelho conhece, o código (que
/// quem chama tirou da impressão que conferiu) e o relógio. `None` em
/// qualquer outro caso — um selo que não confere é um cartão sem brilho.
#[must_use]
pub fn selo_que_vale(transporte: &str, codigo: &CodigoDoServidor) -> Option<SeloDoServidor> {
    let chave = super::premium::chave_do_servico()?;
    selo_que_vale_com(&chave, transporte, codigo, agora())
}

/// [`selo_que_vale`] com a chave e o relógio na mão: o que a casca usa para
/// conferir o que guardou, com a chave que [`super::premium::chave_do_servico`]
/// lhe deu.
#[must_use]
pub fn selo_que_vale_com(
    chave: &[u8; 32],
    transporte: &str,
    codigo: &CodigoDoServidor,
    agora: u64,
) -> Option<SeloDoServidor> {
    match SeloDoServidor::conferir_de(transporte, chave, codigo, agora) {
        Ok(selo) => Some(selo),
        Err(erro) => {
            tracing::info!(%erro, "o selo de um servidor não vale");
            None
        }
    }
}

/// **O nome e o selo de um código** (o caminho de volta do
/// [`nome_do_codigo`], mais o selo do servidor): `nome-do-codigo`, que traz
/// o selo junto quando há nome; sem nome, `selo-do-servidor`. Um selo que
/// não confere vira «sem selo» e não derruba o nome; um serviço anterior às
/// rotas do selo é «sem selo».
///
/// # Errors
///
/// [`ErroDoNome`], menos o `NaoAchado`: sem nome é `nome: None`.
pub async fn ficha_do_codigo(
    url: &str,
    chave: Option<&[u8; 32]>,
    codigo: &CodigoDoServidor,
) -> Result<FichaDoCodigo, ErroDoNome> {
    let chave = chave.ok_or(ErroDoNome::SemChave)?;
    let cliente = Cliente::novo(url).map_err(|_| ErroDoNome::SemServico)?;
    let agora = agora();
    let vale = |transporte: &str| {
        selo_que_vale_com(chave, transporte, codigo, agora).map(|_| transporte.to_owned())
    };
    match cliente.nome_do_codigo(codigo).await {
        Ok(resposta) => {
            let nome = conferir_de_volta(chave, codigo, &resposta)?;
            Ok(FichaDoCodigo {
                nome: Some(nome),
                selo: resposta.selo.as_deref().and_then(vale),
            })
        }
        Err(erro) if nao_achado(&erro) => match cliente.selo_do_servidor(codigo).await {
            Ok(resposta) => Ok(FichaDoCodigo {
                nome: None,
                selo: vale(&resposta.selo),
            }),
            Err(erro) if nao_achado(&erro) => Ok(FichaDoCodigo::default()),
            Err(erro) => Err(falha_do_servico(erro)),
        },
        Err(erro) => Err(falha_do_servico(erro)),
    }
}

/// O 404 do serviço: «sem nome», «sem selo», ou uma rota que ele não tem.
fn nao_achado(erro: &ErroDaConta) -> bool {
    matches!(
        erro,
        ErroDaConta::Servico(erro)
            if matches!(
                erro.as_str(),
                "nome_nao_encontrado" | "sem_selo" | "nao_encontrado" | "http_404"
            )
    )
}

fn falha_do_servico(erro: ErroDaConta) -> ErroDoNome {
    if matches!(erro, ErroDaConta::Limite) {
        return ErroDoNome::Limite;
    }
    tracing::info!(erro = %erro, "o serviço de nomes não respondeu");
    ErroDoNome::SemServico
}

/// Por que um nome não abriu. A frase é da casca (ADR 0012), pelo
/// [`ErroDoNome::codigo`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErroDoNome {
    /// O serviço respondeu que o nome não existe ou não está ativo (404).
    NaoAchado,
    /// O serviço de nomes não respondeu, ou respondeu outra coisa.
    SemServico,
    /// Pedidos demais: esperar um pouco (429).
    Limite,
    /// A resposta não é do serviço que este aparelho conhece: a assinatura
    /// não confere, ou é de outro nome, ou o código não lê.
    NaoConfere,
    /// Este aparelho não tem a chave pública do serviço para conferir.
    SemChave,
}

impl ErroDoNome {
    /// O nome estável, para a tela.
    #[must_use]
    pub fn codigo(self) -> &'static str {
        match self {
            Self::NaoAchado => "NomeNaoAchado",
            Self::SemServico => "NomeSemServico",
            Self::Limite => "NomeLimite",
            Self::NaoConfere => "NomeNaoConfere",
            Self::SemChave => "NomeSemChave",
        }
    }
}

impl std::fmt::Display for ErroDoNome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.codigo())
    }
}

impl std::error::Error for ErroDoNome {}

/// Resolve `nome` no serviço em `url`, conferindo contra `chave`.
///
/// # Errors
///
/// [`ErroDoNome`].
pub async fn resolver(
    url: &str,
    chave: Option<&[u8; 32]>,
    nome: &NomeDoServidor,
) -> Result<CodigoDoServidor, ErroDoNome> {
    // Sem a chave, nem se pergunta: uma resposta que não se confere não serve.
    let chave = chave.ok_or(ErroDoNome::SemChave)?;
    let cliente = Cliente::novo(url).map_err(|_| ErroDoNome::SemServico)?;
    let resposta = cliente.resolver(nome).await.map_err(|erro| match erro {
        ErroDaConta::Servico(codigo)
            if matches!(
                codigo.as_str(),
                "nome_nao_encontrado" | "nao_encontrado" | "http_404"
            ) =>
        {
            ErroDoNome::NaoAchado
        }
        ErroDaConta::Limite => ErroDoNome::Limite,
        outro => {
            tracing::info!(erro = %outro, "o serviço de nomes não respondeu");
            ErroDoNome::SemServico
        }
    })?;
    conferir(chave, nome, &resposta)
}

/// **O nome de um código** (pedido do dono de 04/12, «nada de IP à vista»):
/// pergunta ao serviço em `url` qual `seele://nome` aponta para `codigo` e
/// confere a resposta como a do [`resolver`]. `Ok(None)`: o código não tem
/// nome, ou o serviço ainda não conhece esta rota (um serviço anterior a ela
/// responde 404, e é a mesma coisa para a tela: mostrar o código).
///
/// # Errors
///
/// [`ErroDoNome`], menos o `NaoAchado`, que é `Ok(None)`.
pub async fn nome_do_codigo(
    url: &str,
    chave: Option<&[u8; 32]>,
    codigo: &CodigoDoServidor,
) -> Result<Option<NomeDoServidor>, ErroDoNome> {
    let chave = chave.ok_or(ErroDoNome::SemChave)?;
    let cliente = Cliente::novo(url).map_err(|_| ErroDoNome::SemServico)?;
    let resposta = match cliente.nome_do_codigo(codigo).await {
        Ok(resposta) => resposta,
        Err(ErroDaConta::Servico(erro))
            if matches!(
                erro.as_str(),
                "nome_nao_encontrado" | "nao_encontrado" | "http_404"
            ) =>
        {
            return Ok(None);
        }
        Err(ErroDaConta::Limite) => return Err(ErroDoNome::Limite),
        Err(outro) => {
            tracing::info!(erro = %outro, "o serviço de nomes não respondeu");
            return Err(ErroDoNome::SemServico);
        }
    };
    conferir_de_volta(chave, codigo, &resposta).map(Some)
}

/// A conferência do caminho de volta: o código da resposta é o pedido, e a
/// assinatura do serviço é sobre o par (nome, código).
fn conferir_de_volta(
    chave: &[u8; 32],
    codigo: &CodigoDoServidor,
    resposta: &RespostaDoResolver,
) -> Result<NomeDoServidor, ErroDoNome> {
    let da_resposta =
        CodigoDoServidor::ler(&resposta.codigo).map_err(|_| ErroDoNome::NaoConfere)?;
    if &da_resposta != codigo {
        return Err(ErroDoNome::NaoConfere);
    }
    let nome = NomeDoServidor::ler(&resposta.nome).map_err(|_| ErroDoNome::NaoConfere)?;
    conferir_apontamento(chave, &nome, codigo, &resposta.assinatura)
        .map_err(|_| ErroDoNome::NaoConfere)?;
    Ok(nome)
}

/// A conferência da resposta, à parte da rede.
fn conferir(
    chave: &[u8; 32],
    nome: &NomeDoServidor,
    resposta: &RespostaDoResolver,
) -> Result<CodigoDoServidor, ErroDoNome> {
    // O serviço responde pelo nome pedido, e não por outro: um apontamento
    // assinado de `outro` não abre `serginho`.
    let da_resposta = NomeDoServidor::ler(&resposta.nome).map_err(|_| ErroDoNome::NaoConfere)?;
    if &da_resposta != nome {
        return Err(ErroDoNome::NaoConfere);
    }
    let codigo = CodigoDoServidor::ler(&resposta.codigo).map_err(|_| ErroDoNome::NaoConfere)?;
    conferir_apontamento(chave, nome, &codigo, &resposta.assinatura)
        .map_err(|_| ErroDoNome::NaoConfere)?;
    Ok(codigo)
}

impl Conta {
    /// Resolve `nome` no serviço de contas desta conta (o padrão, ou o
    /// escolhido), com a chave do serviço que este aparelho conhece.
    ///
    /// # Errors
    ///
    /// [`ErroDoNome`].
    pub async fn resolver_nome(
        &self,
        nome: &NomeDoServidor,
    ) -> Result<CodigoDoServidor, ErroDoNome> {
        resolver(
            &self.url(),
            super::premium::chave_do_servico().as_ref(),
            nome,
        )
        .await
    }

    /// O nome e o selo de `codigo` no serviço de contas desta conta,
    /// conferidos ([`ficha_do_codigo`]).
    ///
    /// # Errors
    ///
    /// [`ErroDoNome`].
    pub async fn ficha_do_codigo(
        &self,
        codigo: &CodigoDoServidor,
    ) -> Result<FichaDoCodigo, ErroDoNome> {
        ficha_do_codigo(
            &self.url(),
            super::premium::chave_do_servico().as_ref(),
            codigo,
        )
        .await
    }

    /// O nome de `codigo` no serviço de contas desta conta, conferido
    /// ([`nome_do_codigo`]).
    ///
    /// # Errors
    ///
    /// [`ErroDoNome`].
    pub async fn nome_do_codigo(
        &self,
        codigo: &CodigoDoServidor,
    ) -> Result<Option<NomeDoServidor>, ErroDoNome> {
        nome_do_codigo(
            &self.url(),
            super::premium::chave_do_servico().as_ref(),
            codigo,
        )
        .await
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use ed25519_dalek::SigningKey;
    use seele_proto::nome_do_servidor::assinar_apontamento;

    fn chave() -> SigningKey {
        SigningKey::from_bytes(&[9; 32])
    }

    fn codigo() -> CodigoDoServidor {
        CodigoDoServidor::ler("7JYFP-0GJV9-SRZ2E-1AVFY").unwrap()
    }

    fn nome(texto: &str) -> NomeDoServidor {
        NomeDoServidor::ler(texto).unwrap()
    }

    fn resposta(nome_: &str, assinado: &str) -> RespostaDoResolver {
        RespostaDoResolver {
            nome: nome_.to_owned(),
            codigo: codigo().to_string(),
            assinatura: assinar_apontamento(&chave(), &nome(assinado), &codigo()),
            selo: None,
        }
    }

    /// O selo Premium de [`codigo`], emitido `ha` segundos antes de agora.
    fn selo(ha: u64) -> String {
        SeloDoServidor::novo(
            &codigo(),
            seele_proto::selo_do_servidor::TipoDoSelo::Premium,
            agora() - ha,
        )
        .emitir(&chave())
    }

    #[test]
    fn o_selo_vale_so_do_codigo_certo_assinado_e_no_prazo() {
        let publica = chave().verifying_key().to_bytes();
        let agora = agora();
        assert!(selo_que_vale_com(&publica, &selo(0), &codigo(), agora).is_some());
        // De outro servidor.
        let outro = CodigoDoServidor::da_impressao(&[1; 32]);
        assert!(selo_que_vale_com(&publica, &selo(0), &outro, agora).is_none());
        // Vencido: emitido há mais que a validade.
        let validade = seele_proto::selo_do_servidor::VALIDADE;
        assert!(selo_que_vale_com(&publica, &selo(validade), &codigo(), agora).is_none());
        // De outra chave, ou torto.
        let alheia = SigningKey::from_bytes(&[3; 32]).verifying_key().to_bytes();
        assert!(selo_que_vale_com(&alheia, &selo(0), &codigo(), agora).is_none());
        assert!(selo_que_vale_com(&publica, "torto", &codigo(), agora).is_none());
    }

    #[test]
    fn a_resposta_assinada_do_nome_pedido_da_o_codigo() {
        let publica = chave().verifying_key().to_bytes();
        assert_eq!(
            conferir(
                &publica,
                &nome("serginho"),
                &resposta("serginho", "serginho")
            ),
            Ok(codigo())
        );
        // O código pode vir sem hífen: a assinatura é sobre os 20 símbolos.
        let mut sem_hifen = resposta("serginho", "serginho");
        sem_hifen.codigo = sem_hifen.codigo.replace('-', "");
        assert_eq!(
            conferir(&publica, &nome("serginho"), &sem_hifen),
            Ok(codigo())
        );
    }

    #[test]
    fn o_que_nao_e_do_servico_ou_nao_e_do_nome_nao_confere() {
        let publica = chave().verifying_key().to_bytes();
        let outra = SigningKey::from_bytes(&[3; 32]).verifying_key().to_bytes();
        // Outra chave.
        assert_eq!(
            conferir(&outra, &nome("serginho"), &resposta("serginho", "serginho")),
            Err(ErroDoNome::NaoConfere)
        );
        // O apontamento assinado de outro nome, servido no lugar deste.
        assert_eq!(
            conferir(&publica, &nome("serginho"), &resposta("outro", "outro")),
            Err(ErroDoNome::NaoConfere)
        );
        assert_eq!(
            conferir(&publica, &nome("serginho"), &resposta("serginho", "outro")),
            Err(ErroDoNome::NaoConfere)
        );
        // O código trocado depois da assinatura.
        let mut trocado = resposta("serginho", "serginho");
        trocado.codigo = CodigoDoServidor::da_impressao(&[1; 32]).to_string();
        assert_eq!(
            conferir(&publica, &nome("serginho"), &trocado),
            Err(ErroDoNome::NaoConfere)
        );
        // Lixo.
        let mut torta = resposta("serginho", "serginho");
        torta.assinatura = "nao-e-assinatura".to_owned();
        assert_eq!(
            conferir(&publica, &nome("serginho"), &torta),
            Err(ErroDoNome::NaoConfere)
        );
    }

    #[test]
    fn o_caminho_de_volta_confere_o_codigo_pedido_e_a_assinatura() {
        let publica = chave().verifying_key().to_bytes();
        assert_eq!(
            conferir_de_volta(&publica, &codigo(), &resposta("serginho", "serginho")),
            Ok(nome("serginho"))
        );
        // O nome trocado depois da assinatura.
        assert_eq!(
            conferir_de_volta(&publica, &codigo(), &resposta("outro", "serginho")),
            Err(ErroDoNome::NaoConfere)
        );
        // A resposta é de outro código: não serve para este, mesmo assinada.
        let outro = CodigoDoServidor::da_impressao(&[1; 32]);
        assert_eq!(
            conferir_de_volta(&publica, &outro, &resposta("serginho", "serginho")),
            Err(ErroDoNome::NaoConfere)
        );
        let alheia = SigningKey::from_bytes(&[3; 32]).verifying_key().to_bytes();
        assert_eq!(
            conferir_de_volta(&alheia, &codigo(), &resposta("serginho", "serginho")),
            Err(ErroDoNome::NaoConfere)
        );
    }

    /// **A resolução pelo HTTP**, contra um serviço de nomes de mentira.
    mod pelo_servico {
        use super::*;
        use crate::conta::servidor_falso::ServidorFalso;

        fn corpo(nome_: &str, assinado: &str) -> String {
            let r = resposta(nome_, assinado);
            serde_json::json!({ "nome": r.nome, "codigo": r.codigo, "assinatura": r.assinatura })
                .to_string()
        }

        #[tokio::test]
        async fn o_nome_ativo_da_o_codigo_sem_sessao() {
            let servico = ServidorFalso::subir().await;
            servico.responder("/v1/resolver/serginho", 200, &corpo("serginho", "serginho"));
            let publica = chave().verifying_key().to_bytes();
            assert_eq!(
                resolver(&servico.url, Some(&publica), &nome("serginho")).await,
                Ok(codigo())
            );
            let pedidos = servico.pedidos();
            assert_eq!(pedidos.len(), 1);
            assert_eq!(pedidos[0].metodo, "GET");
            assert_eq!(pedidos[0].caminho, "/v1/resolver/serginho");
            assert!(
                !pedidos[0].com_sessao,
                "o resolver é público: nada de sessão"
            );
        }

        #[tokio::test]
        async fn o_codigo_da_o_nome_e_sem_nome_e_nenhum() {
            let servico = ServidorFalso::subir().await;
            let publica = chave().verifying_key().to_bytes();
            let caminho = format!("/v1/nome-do-codigo/{}", codigo());
            servico.responder(&caminho, 200, &corpo("serginho", "serginho"));
            assert_eq!(
                nome_do_codigo(&servico.url, Some(&publica), &codigo()).await,
                Ok(Some(nome("serginho")))
            );
            let pedidos = servico.pedidos();
            assert_eq!(pedidos[0].caminho, caminho);
            assert!(!pedidos[0].com_sessao, "público: nada de sessão");

            // Um serviço sem a rota, ou um código sem nome: nenhum nome.
            let outro = CodigoDoServidor::da_impressao(&[1; 32]);
            servico.responder(
                &format!("/v1/nome-do-codigo/{outro}"),
                404,
                r#"{"erro":"nome_nao_encontrado"}"#,
            );
            assert_eq!(
                nome_do_codigo(&servico.url, Some(&publica), &outro).await,
                Ok(None)
            );
            // Sem a chave, nem se pergunta.
            assert_eq!(
                nome_do_codigo(&servico.url, None, &codigo()).await,
                Err(ErroDoNome::SemChave)
            );
        }

        #[tokio::test]
        async fn a_ficha_traz_o_selo_com_nome_e_sem_nome() {
            let servico = ServidorFalso::subir().await;
            let publica = chave().verifying_key().to_bytes();
            // Com nome: o selo vem junto, e não se pergunta a outra rota.
            let mut com_selo: serde_json::Value =
                serde_json::from_str(&corpo("serginho", "serginho")).unwrap();
            let o_selo = selo(0);
            com_selo["selo"] = serde_json::json!(o_selo);
            servico.responder(
                &format!("/v1/nome-do-codigo/{}", codigo()),
                200,
                &com_selo.to_string(),
            );
            let ficha = ficha_do_codigo(&servico.url, Some(&publica), &codigo())
                .await
                .unwrap();
            assert_eq!(ficha.nome, Some(nome("serginho")));
            assert_eq!(ficha.selo, Some(o_selo));
            assert_eq!(servico.pedidos().len(), 1);

            // Sem nome: a rota do selo, sem sessão.
            let outro = CodigoDoServidor::da_impressao(&[1; 32]);
            let do_outro = SeloDoServidor::novo(
                &outro,
                seele_proto::selo_do_servidor::TipoDoSelo::PremiumBeta,
                agora(),
            )
            .emitir(&chave());
            servico.responder(
                &format!("/v1/nome-do-codigo/{outro}"),
                404,
                r#"{"erro":"nome_nao_encontrado"}"#,
            );
            servico.responder(
                &format!("/v1/selo-do-servidor/{outro}"),
                200,
                &serde_json::json!({ "selo": do_outro }).to_string(),
            );
            let ficha = ficha_do_codigo(&servico.url, Some(&publica), &outro)
                .await
                .unwrap();
            assert_eq!(ficha.nome, None);
            assert_eq!(ficha.selo, Some(do_outro.clone()));
            let pedidos = servico.pedidos();
            assert_eq!(
                pedidos.last().unwrap().caminho,
                format!("/v1/selo-do-servidor/{outro}")
            );
            assert!(pedidos.iter().all(|p| !p.com_sessao));

            // Um selo de outro servidor, servido para este: sem selo, e o
            // nome continua.
            let terceiro = CodigoDoServidor::da_impressao(&[2; 32]);
            servico.responder(
                &format!("/v1/nome-do-codigo/{terceiro}"),
                404,
                r#"{"erro":"nome_nao_encontrado"}"#,
            );
            servico.responder(
                &format!("/v1/selo-do-servidor/{terceiro}"),
                200,
                &serde_json::json!({ "selo": do_outro }).to_string(),
            );
            assert_eq!(
                ficha_do_codigo(&servico.url, Some(&publica), &terceiro).await,
                Ok(FichaDoCodigo::default())
            );
            // Um serviço sem a rota do selo: sem nome e sem selo, sem erro.
            let quarto = CodigoDoServidor::da_impressao(&[4; 32]);
            servico.responder(&format!("/v1/nome-do-codigo/{quarto}"), 404, "");
            servico.responder(&format!("/v1/selo-do-servidor/{quarto}"), 404, "");
            assert_eq!(
                ficha_do_codigo(&servico.url, Some(&publica), &quarto).await,
                Ok(FichaDoCodigo::default())
            );
            // Pedidos demais na rota do selo: o erro sobe, para não guardar
            // «sem selo» por engano.
            let quinto = CodigoDoServidor::da_impressao(&[5; 32]);
            servico.responder(&format!("/v1/nome-do-codigo/{quinto}"), 404, "");
            servico.responder(
                &format!("/v1/selo-do-servidor/{quinto}"),
                429,
                r#"{"erro":"limite"}"#,
            );
            assert_eq!(
                ficha_do_codigo(&servico.url, Some(&publica), &quinto).await,
                Err(ErroDoNome::Limite)
            );
        }

        #[tokio::test]
        async fn cada_falha_do_servico_diz_qual() {
            let servico = ServidorFalso::subir().await;
            let publica = chave().verifying_key().to_bytes();
            servico.responder(
                "/v1/resolver/sumido",
                404,
                r#"{"erro":"nome_nao_encontrado"}"#,
            );
            servico.responder("/v1/resolver/vazio", 404, "");
            servico.responder("/v1/resolver/apressado", 429, r#"{"erro":"limite"}"#);
            servico.responder("/v1/resolver/quebrado", 500, "oops");
            servico.responder("/v1/resolver/torto", 200, "não é json");
            servico.responder("/v1/resolver/serginho", 200, &corpo("outro", "outro"));
            for (pedido, esperado) in [
                ("sumido", ErroDoNome::NaoAchado),
                ("vazio", ErroDoNome::NaoAchado),
                ("apressado", ErroDoNome::Limite),
                ("quebrado", ErroDoNome::SemServico),
                ("torto", ErroDoNome::SemServico),
                ("serginho", ErroDoNome::NaoConfere),
            ] {
                assert_eq!(
                    resolver(&servico.url, Some(&publica), &nome(pedido)).await,
                    Err(esperado),
                    "{pedido}"
                );
            }
        }

        #[tokio::test]
        async fn sem_servico_ou_sem_chave_nao_abre_e_nao_pergunta() {
            let publica = chave().verifying_key().to_bytes();
            // Uma porta onde ninguém escuta.
            let ouvinte = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let fechado = format!("http://{}", ouvinte.local_addr().unwrap());
            drop(ouvinte);
            assert_eq!(
                resolver(&fechado, Some(&publica), &nome("serginho")).await,
                Err(ErroDoNome::SemServico)
            );
            // Sem TLS fora deste aparelho, o endereço nem serve.
            assert_eq!(
                resolver("http://contas.exemplo", Some(&publica), &nome("serginho")).await,
                Err(ErroDoNome::SemServico)
            );
            let servico = ServidorFalso::subir().await;
            servico.responder("/v1/resolver/serginho", 200, &corpo("serginho", "serginho"));
            assert_eq!(
                resolver(&servico.url, None, &nome("serginho")).await,
                Err(ErroDoNome::SemChave)
            );
            assert!(servico.pedidos().is_empty(), "sem chave, nem se pergunta");
        }
    }
}
