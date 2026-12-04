//! **O teto de anexos e a franquia de tráfego de cada servidor, pelo plano**
//! (`--planos`).
//!
//! Os números moram no `planos.toml` do serviço de contas
//! (`anexos_por_servidor_bytes` e `trafego_por_servidor_bytes`, um de cada
//! por plano), e o controlador lê o mesmo arquivo. Ele não confia em mais nada do arquivo: a cota de servidores vem da
//! credencial, assinada pelo serviço.
//!
//! # Como o plano é achado
//!
//! A `CredencialPremium` (versão 1, congelada) não diz o plano: diz os
//! direitos. Mas o serviço de contas monta os direitos **exatamente** com os
//! números do plano (`direitos_do_plano` em `seele-contas`), então o plano é o
//! que tem os mesmos `servidores_na_vps`, `chamadas_pela_vps` e
//! `nomes_incluidos`. Para isso nunca errar em silêncio, a leitura recusa um
//! arquivo em que dois planos com servidor têm os mesmos direitos e tetos (ou
//! franquias) diferentes: o controlador não sobe, e a frase diz por quê.
//!
//! Uma credencial que não casa com plano nenhum (o arquivo da frota e o das
//! contas divergiram, ou não há `--planos`) fica com [`ANEXOS_PADRAO`], o
//! número do Premium, e sem franquia de tráfego (o uso justo não se aplica a
//! quem a frota não sabe o plano: errar para o lado de não baixar a tela).

use seele_proto::credencial_premium::Direitos;
use serde::Deserialize;

/// O teto de anexos de um servidor quando o plano não diz: 5 GiB, o do
/// Premium (decisão do dono, 03/12/2026: «limite de 5 GB por servidor no
/// Premium»). Binário, como o `seeled anexos 5G` (ADR 0027).
pub const ANEXOS_PADRAO: u64 = 5 << 30;

/// Um plano, só no que a frota usa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlanoDaFrota {
    /// Os direitos que a credencial de quem assina traz.
    pub direitos: Direitos,
    /// O teto de anexos de cada servidor.
    pub anexos: u64,
    /// A franquia de tráfego de cada servidor, em bytes por mês (UTC), ou
    /// `None` sem franquia. Ver `controlador::uso_justo`.
    pub trafego: Option<u64>,
}

/// Os planos com servidor na VPS do SEELE.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlanosDaFrota(Vec<PlanoDaFrota>);

#[derive(Deserialize)]
struct Arquivo {
    #[serde(default, rename = "plano")]
    planos: Vec<PlanoNoArquivo>,
}

// Sem `deny_unknown_fields`: quem confere o arquivo inteiro é o serviço de
// contas. Aqui só se leem os campos que a frota usa.
#[derive(Deserialize)]
struct PlanoNoArquivo {
    id: String,
    #[serde(default)]
    servidores_na_vps: u8,
    #[serde(default)]
    nomes_incluidos: u8,
    #[serde(default)]
    chamadas_pela_vps: bool,
    #[serde(default)]
    anexos_por_servidor_bytes: Option<u64>,
    #[serde(default)]
    trafego_por_servidor_bytes: Option<u64>,
}

impl PlanosDaFrota {
    /// Lê o texto de um `planos.toml`.
    ///
    /// # Errors
    ///
    /// A frase, para a saída de erro da subida.
    pub fn do_texto(texto: &str) -> Result<Self, String> {
        let arquivo: Arquivo =
            toml::from_str(texto).map_err(|e| format!("planos.toml não lê: {e}"))?;
        let mut planos: Vec<(String, PlanoDaFrota)> = Vec::new();
        for p in arquivo.planos {
            if p.servidores_na_vps == 0 {
                continue;
            }
            let anexos = p.anexos_por_servidor_bytes.unwrap_or(ANEXOS_PADRAO);
            if anexos == 0 {
                return Err(format!(
                    "planos.toml: anexos_por_servidor_bytes do plano {:?} não pode ser 0",
                    p.id
                ));
            }
            if p.trafego_por_servidor_bytes == Some(0) {
                return Err(format!(
                    "planos.toml: trafego_por_servidor_bytes do plano {:?} não pode ser 0",
                    p.id
                ));
            }
            let plano = PlanoDaFrota {
                direitos: Direitos {
                    servidores_na_vps: p.servidores_na_vps,
                    chamadas_pela_vps: p.chamadas_pela_vps,
                    nomes: p.nomes_incluidos,
                },
                anexos,
                trafego: p.trafego_por_servidor_bytes,
            };
            if let Some((outro, _)) = planos.iter().find(|(_, q)| {
                q.direitos == plano.direitos
                    && (q.anexos != plano.anexos || q.trafego != plano.trafego)
            }) {
                return Err(format!(
                    "planos.toml: os planos {outro:?} e {:?} dão os mesmos direitos e tetos de \
                     anexos (ou franquias de tráfego) diferentes; a credencial não diz o plano, e \
                     a frota não saberia qual usar. Mude um número (nomes, servidores) ou iguale \
                     os tetos",
                    p.id
                ));
            }
            planos.push((p.id, plano));
        }
        Ok(Self(planos.into_iter().map(|(_, p)| p).collect()))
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

    /// O teto de anexos de um servidor de quem tem estes direitos, e se ele
    /// veio de um plano (`false`: [`ANEXOS_PADRAO`]).
    #[must_use]
    pub fn anexos_de(&self, direitos: &Direitos) -> (u64, bool) {
        self.0
            .iter()
            .find(|p| p.direitos == *direitos)
            .map_or((ANEXOS_PADRAO, false), |p| (p.anexos, true))
    }

    /// A franquia de tráfego por mês de um servidor de quem tem estes
    /// direitos; `None` sem franquia (ou sem plano que case).
    #[must_use]
    pub fn trafego_de(&self, direitos: &Direitos) -> Option<u64> {
        self.0
            .iter()
            .find(|p| p.direitos == *direitos)
            .and_then(|p| p.trafego)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn d(servidores: u8, chamadas: bool, nomes: u8) -> Direitos {
        Direitos {
            servidores_na_vps: servidores,
            chamadas_pela_vps: chamadas,
            nomes,
        }
    }

    #[test]
    fn o_exemplo_das_contas_da_5_e_10_gib() {
        let planos =
            PlanosDaFrota::do_texto(include_str!("../../../seele-contas/planos.exemplo.toml"))
                .unwrap();
        assert_eq!(planos.anexos_de(&d(2, true, 2)), (5 << 30, true), "Premium");
        // A Família com 1 servidor (decisão do dono, 04/12).
        assert_eq!(
            planos.anexos_de(&d(1, true, 3)),
            (10 << 30, true),
            "Família"
        );
        assert_eq!(planos.anexos_de(&d(9, true, 9)), (ANEXOS_PADRAO, false));
        // O uso justo: 300 GB por servidor nos dois; sem plano, sem franquia.
        assert_eq!(planos.trafego_de(&d(2, true, 2)), Some(300_000_000_000));
        assert_eq!(planos.trafego_de(&d(1, true, 3)), Some(300_000_000_000));
        assert_eq!(planos.trafego_de(&d(9, true, 9)), None);
    }

    #[test]
    fn sem_numero_vale_o_padrao_e_sem_servidor_nao_conta() {
        let planos = PlanosDaFrota::do_texto(
            "[[plano]]\nid = \"a\"\nservidores_na_vps = 1\n\
             [[plano]]\nid = \"so-nomes\"\nnomes_incluidos = 1\nanexos_por_servidor_bytes = 7\n",
        )
        .unwrap();
        assert_eq!(planos.anexos_de(&d(1, false, 0)), (ANEXOS_PADRAO, true));
        assert_eq!(planos.anexos_de(&d(0, false, 1)), (ANEXOS_PADRAO, false));
        assert_eq!(
            PlanosDaFrota::do_texto("").unwrap(),
            PlanosDaFrota::default()
        );
    }

    #[test]
    fn recusa_dois_planos_que_a_credencial_nao_separa() {
        let erro = PlanosDaFrota::do_texto(
            "[[plano]]\nid = \"a\"\nservidores_na_vps = 2\nanexos_por_servidor_bytes = 1\n\
             [[plano]]\nid = \"b\"\nservidores_na_vps = 2\nanexos_por_servidor_bytes = 2\n",
        )
        .unwrap_err();
        assert!(erro.contains("\"a\" e \"b\""), "{erro}");
        // Os mesmos direitos com o mesmo teto não confundem ninguém.
        assert!(PlanosDaFrota::do_texto(
            "[[plano]]\nid = \"a\"\nservidores_na_vps = 2\n\
             [[plano]]\nid = \"b\"\nservidores_na_vps = 2\n",
        )
        .is_ok());
        assert!(PlanosDaFrota::do_texto(
            "[[plano]]\nid = \"a\"\nservidores_na_vps = 2\nanexos_por_servidor_bytes = 0\n"
        )
        .is_err());
        assert!(PlanosDaFrota::do_texto(
            "[[plano]]\nid = \"a\"\nservidores_na_vps = 2\ntrafego_por_servidor_bytes = 1\n\
             [[plano]]\nid = \"b\"\nservidores_na_vps = 2\n",
        )
        .is_err());
        assert!(PlanosDaFrota::do_texto(
            "[[plano]]\nid = \"a\"\nservidores_na_vps = 2\ntrafego_por_servidor_bytes = 0\n"
        )
        .is_err());
        assert!(PlanosDaFrota::do_texto("[[plano]\n").is_err());
    }
}
