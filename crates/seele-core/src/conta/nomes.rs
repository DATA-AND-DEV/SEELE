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
        }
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
