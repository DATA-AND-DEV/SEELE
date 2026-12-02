//! **A opção «Deixar meus amigos usarem este PC como ponte»** (desenho de
//! alcance, §3), guardada: ligada ou não (desligada por padrão), o teto do mês
//! em GB, e o que já passou no mês. O mesmo jeito do relay da Cloudflare
//! (`crate::relay_cloudflare`): um JSON pequeno, regravado inteiro, o mês em
//! UTC, e o uso que zera sozinho quando o mês vira.

use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use anyhow::{Context as _, Result};
use serde::{Deserialize, Serialize};

use super::PoliticaDoRepasse;

/// O teto padrão: 50 GB por mês (o padrão do `seele-repasse`).
pub const TETO_PADRAO_GB: u32 = 50;

/// O maior teto que a tela aceita.
pub const TETO_MAXIMO_GB: u32 = 10_000;

const GB: u64 = 1_000_000_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct UsoDoMes {
    mes: String,
    bytes: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct EmDisco {
    ligada: bool,
    teto_gb: Option<u32>,
    uso: Option<UsoDoMes>,
}

impl EmDisco {
    fn teto_gb(&self) -> u32 {
        self.teto_gb
            .unwrap_or(TETO_PADRAO_GB)
            .clamp(1, TETO_MAXIMO_GB)
    }

    fn usados_em(&self, mes: &str) -> u64 {
        self.uso
            .as_ref()
            .filter(|uso| uso.mes == mes)
            .map_or(0, |uso| uso.bytes)
    }
}

/// O que a tela mostra.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EstadoDaOpcao {
    /// Se a opção está ligada.
    pub ligada: bool,
    /// O teto do mês, em GB.
    pub teto_gb: u32,
    /// O que já passou neste mês, em bytes.
    pub usados_no_mes: u64,
    /// O mês (`AAAA-MM`, UTC).
    pub mes: String,
}

/// A opção desta instalação. Uma por app, segura entre tarefas.
#[derive(Debug)]
pub struct OpcaoDoRepasse {
    caminho: PathBuf,
    estado: Mutex<EmDisco>,
}

impl OpcaoDoRepasse {
    /// Lê o arquivo, ou começa do padrão (desligada) sem criá-lo.
    ///
    /// # Errors
    ///
    /// Arquivo ilegível ou corrompido sem cópia de recuperação: os bytes são
    /// preservados, nunca trocados pelo padrão.
    pub fn abrir(caminho: PathBuf) -> Result<Self> {
        let estado = crate::arquivo_local::ler(&caminho, valido)
            .with_context(|| format!("não consegui ler {}", caminho.display()))?
            .map(|bytes| serde_json::from_slice::<EmDisco>(&bytes))
            .transpose()?
            .unwrap_or_default();
        Ok(Self {
            caminho,
            estado: Mutex::new(estado),
        })
    }

    fn travado(&self) -> MutexGuard<'_, EmDisco> {
        self.estado
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn mudar(&self, mudar: impl FnOnce(&mut EmDisco)) -> Result<()> {
        let mut estado = self.travado();
        let mut novo = estado.clone();
        mudar(&mut novo);
        let bytes = serde_json::to_vec(&novo)?;
        crate::arquivo_local::gravar(&self.caminho, &bytes, valido)
            .with_context(|| format!("não consegui gravar {}", self.caminho.display()))?;
        *estado = novo;
        Ok(())
    }

    /// Liga ou desliga.
    ///
    /// # Errors
    ///
    /// O arquivo não gravou.
    pub fn ligar(&self, ligada: bool) -> Result<()> {
        self.mudar(|estado| estado.ligada = ligada)
    }

    /// Define o teto do mês em GB (entre 1 e [`TETO_MAXIMO_GB`]) e devolve o
    /// que ficou.
    ///
    /// # Errors
    ///
    /// O arquivo não gravou.
    pub fn definir_teto_gb(&self, gb: u32) -> Result<u32> {
        let gb = gb.clamp(1, TETO_MAXIMO_GB);
        self.mudar(|estado| estado.teto_gb = Some(gb))?;
        Ok(gb)
    }

    /// O estado agora.
    #[must_use]
    pub fn estado(&self) -> EstadoDaOpcao {
        self.estado_em(crate::relay_cloudflare::agora_em_segundos())
    }

    fn estado_em(&self, agora: i64) -> EstadoDaOpcao {
        let estado = self.travado();
        let mes = crate::relay_cloudflare::mes_de(agora);
        EstadoDaOpcao {
            ligada: estado.ligada,
            teto_gb: estado.teto_gb(),
            usados_no_mes: estado.usados_em(&mes),
            mes,
        }
    }

    /// Guarda o que passou no mês **até agora** (o total, não a diferença: o
    /// repasse conta a partir do que a política deu ao subir). Um total menor
    /// que o guardado no mesmo mês não desce o guardado.
    ///
    /// # Errors
    ///
    /// O arquivo não gravou.
    pub fn anotar_total_do_mes(&self, bytes: u64) -> Result<()> {
        self.anotar_em(bytes, crate::relay_cloudflare::agora_em_segundos())
    }

    fn anotar_em(&self, bytes: u64, agora: i64) -> Result<()> {
        let mes = crate::relay_cloudflare::mes_de(agora);
        self.mudar(|estado| {
            let antes = estado.usados_em(&mes);
            estado.uso = Some(UsoDoMes {
                mes,
                bytes: antes.max(bytes),
            });
        })
    }

    /// A política da hora, com o que só quem embute sabe: a rede é medida? e
    /// o IP por onde este PC é alcançável de fora.
    #[must_use]
    pub fn politica(
        &self,
        rede_medida: Option<bool>,
        ip_publico: Option<IpAddr>,
    ) -> PoliticaDoRepasse {
        let estado = self.estado();
        PoliticaDoRepasse {
            ligada: estado.ligada,
            teto_bytes: u64::from(estado.teto_gb).saturating_mul(GB),
            usado_no_mes: estado.usados_no_mes,
            rede_medida,
            ip_publico,
        }
    }
}

fn valido(bytes: &[u8]) -> bool {
    serde_json::from_slice::<EmDisco>(bytes).is_ok()
}

#[cfg(test)]
mod testes {
    #![allow(clippy::unwrap_used, reason = "num teste, o pânico é o relatório")]

    use super::*;

    /// 2026-11-30T23:59:59Z e o segundo seguinte.
    const FIM_DE_NOVEMBRO: i64 = 1_796_083_199;
    const COMECO_DE_DEZEMBRO: i64 = 1_796_083_200;

    fn pasta(nome: &str) -> PathBuf {
        let pasta =
            std::env::temp_dir().join(format!("seele-opcao-repasse-{}-{nome}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        std::fs::create_dir_all(&pasta).unwrap();
        pasta.join("repasse-de-amigo")
    }

    #[test]
    fn nasce_desligada_e_a_politica_diz_desligada() {
        let opcao = OpcaoDoRepasse::abrir(pasta("nasce")).unwrap();
        let estado = opcao.estado();
        assert!(!estado.ligada);
        assert_eq!(estado.teto_gb, TETO_PADRAO_GB);
        assert_eq!(
            opcao
                .politica(Some(false), Some(IpAddr::from([203, 0, 113, 1])))
                .pode_servir(),
            Err(super::super::AgoraNao::Desligada)
        );
    }

    #[test]
    fn ligar_e_o_teto_voltam_ao_reabrir_e_o_teto_tem_limites() {
        let caminho = pasta("volta");
        let opcao = OpcaoDoRepasse::abrir(caminho.clone()).unwrap();
        opcao.ligar(true).unwrap();
        assert_eq!(opcao.definir_teto_gb(0).unwrap(), 1);
        assert_eq!(opcao.definir_teto_gb(u32::MAX).unwrap(), TETO_MAXIMO_GB);
        opcao.definir_teto_gb(7).unwrap();
        let de_novo = OpcaoDoRepasse::abrir(caminho).unwrap();
        let estado = de_novo.estado();
        assert!(estado.ligada);
        assert_eq!(estado.teto_gb, 7);
        let politica = de_novo.politica(Some(false), Some(IpAddr::from([203, 0, 113, 1])));
        assert_eq!(politica.teto_bytes, 7 * GB);
    }

    #[test]
    fn o_uso_zera_quando_o_mes_vira_e_nunca_desce_no_mesmo_mes() {
        let opcao = OpcaoDoRepasse::abrir(pasta("mes")).unwrap();
        opcao.anotar_em(5 * GB, FIM_DE_NOVEMBRO).unwrap();
        opcao.anotar_em(3 * GB, FIM_DE_NOVEMBRO).unwrap();
        assert_eq!(opcao.estado_em(FIM_DE_NOVEMBRO).usados_no_mes, 5 * GB);
        assert_eq!(opcao.estado_em(COMECO_DE_DEZEMBRO).usados_no_mes, 0);
        assert_eq!(opcao.estado_em(COMECO_DE_DEZEMBRO).mes, "2026-12");
    }

    #[test]
    fn no_teto_a_politica_diz_no_teto() {
        let opcao = OpcaoDoRepasse::abrir(pasta("teto")).unwrap();
        opcao.ligar(true).unwrap();
        opcao.definir_teto_gb(1).unwrap();
        opcao.anotar_total_do_mes(GB).unwrap();
        assert_eq!(
            opcao
                .politica(Some(false), Some(IpAddr::from([203, 0, 113, 1])))
                .pode_servir(),
            Err(super::super::AgoraNao::NoTeto)
        );
    }
}
