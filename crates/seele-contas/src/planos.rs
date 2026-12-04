//! Os números do Premium: o `planos.toml`, lido na subida (`--planos`).
//!
//! O desenho de hospedagem, nomes e Premium (pedaço B) põe preço, cotas e
//! carência num arquivo, e não no código: quando o dono decidir o preço e o
//! meio de pagamento, preenche os números e liga a chave geral, sem
//! recompilar. O repositório traz um `planos.exemplo.toml` com valores
//! **provisórios**.
//!
//! O arquivo também publica a chave pública do serviço
//! (`chave_publica_do_servico`), a que confere a credencial Premium e a
//! assinatura de um nome. Na subida, o serviço confere que ela é a pública da
//! chave que ele tem.

use serde::{Deserialize, Serialize};

/// A carência quando o arquivo não diz: 30 dias.
pub(crate) const CARENCIA_PADRAO: u32 = 30;

/// Um plano, como o painel o mostra.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plano {
    /// O identificador, como o `conceder --plano` e o `POST /v1/assinatura`
    /// o escrevem (`premium`, `familia`).
    pub id: String,
    /// O nome mostrado.
    pub nome: String,
    /// O preço em centavos, ausente enquanto não houver preço.
    #[serde(default)]
    pub preco_centavos: Option<u64>,
    /// A moeda (`BRL`), ausente enquanto não houver preço.
    #[serde(default)]
    pub moeda: Option<String>,
    /// Quantos servidores na VPS do SEELE.
    #[serde(default)]
    pub servidores_na_vps: u8,
    /// Quantos nomes incluídos.
    #[serde(default)]
    pub nomes_incluidos: u8,
    /// Quantas pessoas cabem na família, contando quem assina. Só no plano
    /// família.
    #[serde(default)]
    pub pessoas_na_familia: Option<u8>,
    /// Se as chamadas pessoais podem passar pelo retransmissor do SEELE.
    #[serde(default)]
    pub chamadas_pela_vps: bool,
    /// O teto de anexos de cada servidor na VPS do SEELE, em bytes (ADR 0027:
    /// o que o `seeled anexos` grava). Ausente, a frota usa o padrão dela,
    /// 5 GiB. Quem lê o número para valer é a frota (`seele-frota
    /// --planos`), que o grava no servidor antes da primeira subida e o
    /// conta na admissão por disco; aqui ele só é conferido e mostrado.
    #[serde(default)]
    pub anexos_por_servidor_bytes: Option<u64>,
    /// O uso justo de tráfego de cada servidor na VPS do SEELE, em bytes por
    /// mês (UTC), entrada e saída somadas. Passou disso, a tela daquele
    /// servidor desce para 720p a 30 até o mês virar (a não ser que o titular
    /// seja beta tester). Ausente, sem franquia. Como o teto de anexos, quem
    /// lê para valer é a frota; aqui ele só é conferido e mostrado.
    #[serde(default)]
    pub trafego_por_servidor_bytes: Option<u64>,
}

/// O arquivo inteiro.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Planos {
    /// A chave pública do serviço em base64url (43 caracteres), publicada
    /// aqui para quem confere a credencial e os nomes.
    #[serde(default)]
    pub chave_publica_do_servico: Option<String>,
    /// O preço de um nome avulso, para quem não é Premium. Ausente enquanto
    /// não houver preço.
    #[serde(default)]
    pub nome_avulso_preco_centavos: Option<u64>,
    /// Quantos dias um nome fica guardado, e uma assinatura em carência,
    /// depois que o direito acaba.
    #[serde(default = "carencia_padrao")]
    pub carencia_dias: u32,
    /// Os planos, na ordem em que o painel os mostra.
    #[serde(default, rename = "plano")]
    pub planos: Vec<Plano>,
}

fn carencia_padrao() -> u32 {
    CARENCIA_PADRAO
}

impl Default for Planos {
    /// Sem arquivo: nenhum plano, carência padrão. O painel mostra «Grátis» e
    /// nada para contratar.
    fn default() -> Self {
        Planos {
            chave_publica_do_servico: None,
            nome_avulso_preco_centavos: None,
            carencia_dias: CARENCIA_PADRAO,
            planos: Vec::new(),
        }
    }
}

impl Planos {
    /// Lê e confere o texto de um `planos.toml`.
    ///
    /// # Errors
    ///
    /// A frase do erro, para a saída de erro da subida.
    pub fn do_texto(texto: &str) -> Result<Self, String> {
        let planos: Planos =
            toml::from_str(texto).map_err(|e| format!("planos.toml não lê: {e}"))?;
        let mut vistos = std::collections::HashSet::new();
        for plano in &planos.planos {
            let id_ok = !plano.id.is_empty()
                && plano.id.len() <= 32
                && plano
                    .id
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
            if !id_ok || plano.id == "gratis" {
                return Err(format!(
                    "planos.toml: o id {:?} precisa ser de 1 a 32 caracteres de [a-z0-9-], e não «gratis»",
                    plano.id
                ));
            }
            if !vistos.insert(plano.id.as_str()) {
                return Err(format!(
                    "planos.toml: o plano {:?} aparece duas vezes",
                    plano.id
                ));
            }
            if plano.preco_centavos.is_some() != plano.moeda.is_some() {
                return Err(format!(
                    "planos.toml: o plano {:?} precisa de preco_centavos e moeda juntos, ou de nenhum",
                    plano.id
                ));
            }
            if plano.anexos_por_servidor_bytes == Some(0) {
                return Err(format!(
                    "planos.toml: anexos_por_servidor_bytes do plano {:?} não pode ser 0",
                    plano.id
                ));
            }
            if plano.trafego_por_servidor_bytes == Some(0) {
                return Err(format!(
                    "planos.toml: trafego_por_servidor_bytes do plano {:?} não pode ser 0 \
                     (sem franquia, tire a linha)",
                    plano.id
                ));
            }
            if plano.pessoas_na_familia == Some(0) || plano.pessoas_na_familia == Some(1) {
                return Err(format!(
                    "planos.toml: pessoas_na_familia do plano {:?} conta quem assina: pelo menos 2",
                    plano.id
                ));
            }
        }
        if let Some(chave) = &planos.chave_publica_do_servico {
            seele_proto::credencial_premium::chave_publica_do_texto(chave).map_err(|_| {
                "planos.toml: chave_publica_do_servico não é uma chave Ed25519 em base64url"
                    .to_owned()
            })?;
        }
        Ok(planos)
    }

    /// Lê o arquivo.
    ///
    /// # Errors
    ///
    /// A frase do erro.
    pub fn do_arquivo(caminho: &std::path::Path) -> Result<Self, String> {
        let texto = std::fs::read_to_string(caminho)
            .map_err(|e| format!("planos {}: {e}", caminho.display()))?;
        Self::do_texto(&texto)
    }

    /// O plano de id `id`.
    pub fn plano(&self, id: &str) -> Option<&Plano> {
        self.planos.iter().find(|plano| plano.id == id)
    }

    /// A carência em segundos.
    pub fn carencia_segundos(&self) -> u64 {
        u64::from(self.carencia_dias) * 24 * 3600
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod testes {
    use super::*;

    #[test]
    fn o_exemplo_do_repositorio_le() {
        let texto = include_str!("../planos.exemplo.toml");
        let planos = Planos::do_texto(texto).unwrap();
        // Os números do dono (03/12): Premium R$ 30, Família R$ 50.
        let premium = planos.plano("premium").unwrap();
        assert_eq!(premium.servidores_na_vps, 2);
        assert_eq!(premium.nomes_incluidos, 2);
        assert_eq!(premium.preco_centavos, Some(3000));
        assert_eq!(premium.moeda.as_deref(), Some("BRL"));
        assert_eq!(premium.anexos_por_servidor_bytes, Some(5 << 30));
        assert_eq!(premium.trafego_por_servidor_bytes, Some(300_000_000_000));
        let familia = planos.plano("familia").unwrap();
        assert_eq!(familia.pessoas_na_familia, Some(6));
        // A Família com 1 servidor (decisão do dono, 04/12).
        assert_eq!(familia.servidores_na_vps, 1);
        assert_eq!(familia.nomes_incluidos, 3);
        assert_eq!(familia.preco_centavos, Some(5000));
        assert_eq!(familia.anexos_por_servidor_bytes, Some(10 << 30));
        assert_eq!(familia.trafego_por_servidor_bytes, Some(300_000_000_000));
        assert_eq!(planos.nome_avulso_preco_centavos, None);
    }

    #[test]
    fn sem_carencia_vale_a_padrao_e_sem_planos_e_vazio() {
        let planos = Planos::do_texto("").unwrap();
        assert_eq!(planos, Planos::default());
        assert_eq!(planos.carencia_segundos(), 30 * 24 * 3600);
    }

    #[test]
    fn recusa_o_que_nao_e_do_contrato() {
        for texto in [
            "[[plano]]\nid = \"gratis\"\nnome = \"x\"",
            "[[plano]]\nid = \"Premium\"\nnome = \"x\"",
            "[[plano]]\nid = \"a\"\nnome = \"x\"\n[[plano]]\nid = \"a\"\nnome = \"y\"",
            "[[plano]]\nid = \"a\"\nnome = \"x\"\npreco_centavos = 100",
            "[[plano]]\nid = \"a\"\nnome = \"x\"\npessoas_na_familia = 1",
            "[[plano]]\nid = \"a\"\nnome = \"x\"\nanexos_por_servidor_bytes = 0",
            "[[plano]]\nid = \"a\"\nnome = \"x\"\ntrafego_por_servidor_bytes = 0",
            "[[plano]]\nid = \"a\"\nnome = \"x\"\ncampo_que_nao_existe = 1",
            "chave_publica_do_servico = \"curta\"",
        ] {
            assert!(Planos::do_texto(texto).is_err(), "{texto}");
        }
    }
}
