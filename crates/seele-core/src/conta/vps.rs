//! **Os servidores da VPS do titular, do lado do app** (relato do dono de
//! 05/12: «entrei na minha máquina Windows, coloquei minha conta, e ele não
//! puxou os servidores para a lista de servidores da tela inicial»).
//!
//! A lista sincronizada da conta ([`super::sincronia`]) leva os servidores
//! **visitados**: um servidor que a frota criou e em que ninguém entrou ainda
//! não está em lista nenhuma. Quem sabe dele é o serviço de contas, pelo
//! `GET /v1/servidores-na-vps` (o mesmo que o painel do site lê). A tela
//! inicial junta os dois: os conhecidos deste aparelho e, dos da VPS, os que
//! ainda não estão entre eles (pelo código do servidor).
//!
//! Daqui só sai o que a tela precisa para desenhar o cartão e entrar: o id, o
//! código (o alvo é `#CÓDIGO`, ADR 0069), o nome e o estado. Um servidor que
//! ainda não tem código (a frota está criando) ou cujo código não confere não
//! vira cartão: não haveria por onde entrar.

use serde::{Deserialize, Serialize};

use seele_proto::codigo_do_servidor::CodigoDoServidor;

use super::{Conta, ErroDaConta};

/// Um servidor da VPS do titular, como a tela inicial o desenha.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ServidorNaVps {
    /// O id do servidor na frota.
    pub id: String,
    /// O código do servidor, na forma de exibição (`XXXXX-XXXXX-XXXXX-XXXXX`).
    pub codigo: String,
    /// O nome: o que o servidor diz que tem (`aparencia_atual`), senão o que o
    /// dono pediu e a frota ainda não aplicou (`aparencia_pendente`).
    pub nome: Option<String>,
    /// O estado na frota (`no_ar`, `dormindo`…), como veio.
    pub estado: String,
}

#[derive(Deserialize)]
struct Resposta {
    #[serde(default)]
    servidores: Vec<Linha>,
}

#[derive(Deserialize)]
struct Linha {
    id: String,
    #[serde(default)]
    codigo_do_servidor: Option<String>,
    #[serde(default)]
    estado: String,
    #[serde(default)]
    aparencia_atual: Option<Aparencia>,
    #[serde(default)]
    aparencia_pendente: Option<Aparencia>,
}

#[derive(Deserialize)]
struct Aparencia {
    #[serde(default)]
    nome: Option<String>,
}

/// O nome que vale de uma aparência: aparado, e nada quando vazio.
fn nome_de(aparencia: Option<&Aparencia>) -> Option<String> {
    let nome = aparencia?.nome.as_deref()?.trim();
    (!nome.is_empty()).then(|| nome.to_owned())
}

impl Linha {
    fn servidor(self) -> Option<ServidorNaVps> {
        let codigo = CodigoDoServidor::ler(self.codigo_do_servidor.as_deref()?.trim()).ok()?;
        if self.estado == "apagado" {
            return None;
        }
        let nome = nome_de(self.aparencia_atual.as_ref())
            .or_else(|| nome_de(self.aparencia_pendente.as_ref()));
        Some(ServidorNaVps {
            id: self.id,
            codigo: codigo.to_string(),
            nome,
            estado: self.estado,
        })
    }
}

impl Conta {
    /// **Os servidores da VPS desta conta** (`GET /v1/servidores-na-vps`), só
    /// os que têm por onde entrar. Sem sessão aberta, a lista vazia, e nada vai
    /// à rede: a tela inicial pergunta sempre, com conta ou sem.
    ///
    /// # Errors
    ///
    /// Os de rede e do serviço; a sessão vencida é esquecida
    /// ([`ErroDaConta::SessaoVencida`]).
    pub async fn servidores_na_vps(&self) -> Result<Vec<ServidorNaVps>, ErroDaConta> {
        let Ok(sessao) = self.sessao() else {
            return Ok(Vec::new());
        };
        let resposta: Result<Resposta, ErroDaConta> = self
            .cliente()?
            .pedir_json(reqwest::Method::GET, "/v1/servidores-na-vps", None, &sessao)
            .await;
        let resposta = self.vencida(resposta)?;
        Ok(resposta
            .servidores
            .into_iter()
            .filter_map(Linha::servidor)
            .collect())
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::conta::servidor_falso::ServidorFalso;
    use crate::conta::{ConfigDaConta, PARAMETROS};

    const CODIGO: &str = "HGGAN-47VNY-SBMNK-9T2NK";

    /// Uma conta com (ou sem) sessão, apontando para `url`.
    fn conta(url: &str, sessao: Option<&str>) -> (Conta, tempfile::TempDir) {
        let pasta = tempfile::tempdir().unwrap();
        let estado = serde_json::json!({ "url": url, "sessao": sessao });
        std::fs::write(pasta.path().join(crate::conta::ARQUIVO), estado.to_string()).unwrap();
        let conta = Conta::abrir(ConfigDaConta {
            home: pasta.path().to_owned(),
            pasta_da_identidade: pasta.path().to_owned(),
            url: url.to_owned(),
            aparelho: "teste".to_owned(),
            parametros: PARAMETROS,
        })
        .unwrap();
        (conta, pasta)
    }

    #[tokio::test]
    async fn sem_sessao_a_lista_e_vazia_e_nada_vai_a_rede() {
        let servico = ServidorFalso::subir().await;
        let (conta, _pasta) = conta(&servico.url, None);
        assert_eq!(conta.servidores_na_vps().await, Ok(Vec::new()));
        assert!(servico.pedidos().is_empty(), "nem um pedido sem conta");
    }

    #[tokio::test]
    async fn os_servidores_do_titular_vem_com_codigo_nome_e_estado() {
        let servico = ServidorFalso::subir().await;
        servico.responder(
            "/v1/servidores-na-vps",
            200,
            &serde_json::json!({ "servidores": [
                { "id": "a1", "codigo_do_servidor": CODIGO.to_lowercase(), "estado": "no_ar",
                  "aparencia_atual": { "nome": "  Esquiz0boys  " },
                  "aparencia_pendente": { "nome": "Outro nome" } },
                { "id": "b2", "codigo_do_servidor": null, "estado": "criando" },
                { "id": "c3", "codigo_do_servidor": "nao-e-codigo", "estado": "no_ar" },
                { "id": "d4", "codigo_do_servidor": "040G2-08104-0G208-1040A", "estado": "dormindo",
                  "aparencia_pendente": { "nome": "Saguadins" } },
                { "id": "e5", "codigo_do_servidor": "7JYFP-0GJV9-SRZ2E-1AVFY", "estado": "no_ar",
                  "aparencia_atual": { "nome": "   " } },
                { "id": "f6", "codigo_do_servidor": "7JYFP-0GJV9-SRZ2E-1AVFY", "estado": "apagado" }
            ] })
            .to_string(),
        );
        let (conta, _pasta) = conta(&servico.url, Some("s-1"));
        let lista = conta.servidores_na_vps().await.unwrap();
        assert_eq!(
            lista,
            vec![
                ServidorNaVps {
                    id: "a1".into(),
                    codigo: CODIGO.into(),
                    nome: Some("Esquiz0boys".into()),
                    estado: "no_ar".into(),
                },
                ServidorNaVps {
                    id: "d4".into(),
                    codigo: "040G2-08104-0G208-1040A".into(),
                    nome: Some("Saguadins".into()),
                    estado: "dormindo".into(),
                },
                ServidorNaVps {
                    id: "e5".into(),
                    codigo: "7JYFP-0GJV9-SRZ2E-1AVFY".into(),
                    nome: None,
                    estado: "no_ar".into(),
                },
            ],
            "sem código, código torto e apagado ficam fora; o nome atual vence o pendente"
        );
        let pedidos = servico.pedidos();
        assert_eq!(pedidos.len(), 1);
        assert_eq!(pedidos[0].metodo, "GET");
        assert!(
            pedidos[0].com_sessao,
            "a rota é do titular: vai com a sessão"
        );
    }

    #[tokio::test]
    async fn a_sessao_vencida_e_esquecida() {
        let servico = ServidorFalso::subir().await;
        servico.responder("/v1/servidores-na-vps", 401, r#"{"erro":"nao_autorizado"}"#);
        let (conta, _pasta) = conta(&servico.url, Some("s-velha"));
        assert_eq!(
            conta.servidores_na_vps().await,
            Err(ErroDaConta::SessaoVencida)
        );
        assert!(!conta.estado().entrou, "a tela volta a ENTRAR");
        assert_eq!(conta.servidores_na_vps().await, Ok(Vec::new()));
    }
}
