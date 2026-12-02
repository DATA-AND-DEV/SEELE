//! **O uso da nuvem e o teto** (desenho «a voz e a tela pela nuvem», decisões
//! do coordenador depois da revisão).
//!
//! O teto mensal **é um só para o relay TURN e o SFU**: a cota grátis de 1.000
//! GB é da conta, e os dois a dividem. É o mesmo
//! [`RelayCloudflare::definir_teto_gb`] do relay, e o uso dos dois mora no
//! mesmo arquivo, em contas separadas do mesmo mês.
//!
//! # Como se conta
//!
//! Quem hospeda não vê os bytes que a Cloudflare entrega. Ele soma, a cada
//! intervalo, **o maior** entre a estimativa (a taxa medida de cada faixa × o
//! tempo de cada assinatura, que ele conhece porque é ele quem assina, mais a
//! cópia que ele mesmo assina para os membros antigos) e o que os membros
//! dizem ter recebido (`NuvemRecebido`, no fio 15): [`RelayCloudflare::somar_sfu`].
//!
//! # Os 90%
//!
//! A nuvem desliga ao chegar a **90% do teto** ([`limite_da_nuvem`]), para a
//! margem de erro da conta nunca virar cobrança. O relay continua até 100%. O
//! mês vira como no relay: um uso de outro mês vale zero.

use crate::nuvem::credencial::{SemNuvem, VERSAO_DO_ACEITE_DA_NUVEM};
use crate::relay_cloudflare::{agora_em_segundos, mes_de, RelayCloudflare, UsoDoMes};

/// Até onde a nuvem vai, em bytes, num teto dado: 90% dele.
#[must_use]
pub fn limite_da_nuvem(teto: u64) -> u64 {
    // Dividir antes não estoura; o arredondamento é para baixo, a favor de
    // quem paga.
    teto / 10 * 9 + teto % 10 * 9 / 10
}

impl RelayCloudflare {
    /// Soma ao mês o uso do SFU de um intervalo: **o maior** entre o
    /// `estimado` por quem hospeda e o `relatado` pelos membros, em bytes.
    ///
    /// Grava no disco a cada chamada: chame-a a cada intervalo (o fio 15 diz
    /// 30 s), e não a cada pacote. Uma falha de disco fica no registro e não
    /// derruba a sala.
    pub fn somar_sfu(&self, estimado: u64, relatado: u64) {
        self.somar_sfu_em(estimado, relatado, agora_em_segundos());
    }

    pub(crate) fn somar_sfu_em(&self, estimado: u64, relatado: u64, agora: i64) {
        let bytes = estimado.max(relatado);
        if bytes == 0 {
            return;
        }
        let mes = mes_de(agora);
        let resultado = self.mudar(|e| {
            let antes = UsoDoMes::em(e.uso_sfu.as_ref(), &mes);
            e.uso_sfu = Some(UsoDoMes {
                mes,
                bytes: antes.saturating_add(bytes),
            });
        });
        if let Err(erro) = resultado {
            tracing::warn!(erro = %format!("{erro:#}"), bytes, "não consegui somar o uso da nuvem");
        }
    }

    /// Se a voz e a tela deste servidor podem sair pela nuvem agora: há
    /// credencial, o aceite da nuvem foi dado, e o mês (o relay e a nuvem
    /// juntos) não chegou a 90% do teto.
    #[must_use]
    pub fn nuvem_permitida(&self) -> bool {
        self.nuvem_permitida_em(agora_em_segundos())
    }

    pub(crate) fn nuvem_permitida_em(&self, agora: i64) -> bool {
        self.motivo_sem_nuvem_em(agora).is_none()
    }

    /// Por que a nuvem não é permitida agora, ou `None` quando é.
    #[must_use]
    pub fn motivo_sem_nuvem(&self) -> Option<SemNuvem> {
        self.motivo_sem_nuvem_em(agora_em_segundos())
    }

    pub(crate) fn motivo_sem_nuvem_em(&self, agora: i64) -> Option<SemNuvem> {
        let estado = self.travado();
        if estado.sfu.is_none() {
            return Some(SemNuvem::SemCredencial);
        }
        if estado.aceite_nuvem != Some(VERSAO_DO_ACEITE_DA_NUVEM) {
            return Some(SemNuvem::SemAceite);
        }
        let usados = estado.usados_em(&mes_de(agora));
        let teto = estado.teto_em_bytes();
        (usados >= limite_da_nuvem(teto)).then_some(SemNuvem::NaCota { usados, teto })
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::nuvem::credencial::SemNuvem;
    use crate::nuvem::teste::ApiDeMentira;
    use crate::relay_cloudflare::{Motivo, RelayCloudflare};
    use std::path::{Path, PathBuf};

    /// 2026-11-30T23:59:59Z e o segundo seguinte.
    const FIM_DE_NOVEMBRO: i64 = 1_796_083_199;
    const COMECO_DE_DEZEMBRO: i64 = 1_796_083_200;
    const GB: u64 = 1_000_000_000;

    const APP: &str = "2a95132c15732412d22c1476fa83f27a";
    const SEGREDO: &str = "66bcf64aa8907b9f9d90ac17746a77ce394c393b92b3916633dc02846e608ad4";

    fn pasta() -> PathBuf {
        let p =
            std::env::temp_dir().join(format!("seele-nuvem-uso-{:016x}", rand::random::<u64>()));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    fn relay_em(dir: &Path, api: &str) -> RelayCloudflare {
        RelayCloudflare::com_apis(
            dir.join("relay-cloudflare"),
            api,
            "http://127.0.0.1:9",
            false,
        )
        .unwrap()
    }

    /// O SFU configurado, aceito, com teto de 1 GB.
    fn pronta(dir: &Path) -> RelayCloudflare {
        let relay = relay_em(dir, "http://127.0.0.1:9");
        relay.configurar_sfu(APP, SEGREDO).unwrap();
        relay.aceitar_nuvem(true).unwrap();
        relay.definir_teto_gb(1).unwrap();
        relay
    }

    #[test]
    fn soma_o_maior_entre_o_estimado_e_o_relatado() {
        let relay = pronta(&pasta());
        relay.somar_sfu_em(100, 40, COMECO_DE_DEZEMBRO);
        relay.somar_sfu_em(10, 70, COMECO_DE_DEZEMBRO);
        let estado = relay.estado_da_nuvem_em(COMECO_DE_DEZEMBRO);
        assert_eq!(estado.usados_pela_nuvem, 170);
        assert_eq!(estado.usados_pelo_relay, 0);
        assert_eq!(estado.usados_no_mes, 170);
    }

    #[test]
    fn a_nuvem_desliga_a_partir_de_noventa_por_cento_do_teto() {
        let relay = pronta(&pasta());
        assert!(relay.nuvem_permitida_em(COMECO_DE_DEZEMBRO));
        relay.somar_sfu_em(GB * 9 / 10 - 1, 0, COMECO_DE_DEZEMBRO);
        assert!(relay.nuvem_permitida_em(COMECO_DE_DEZEMBRO));
        relay.somar_sfu_em(0, 1, COMECO_DE_DEZEMBRO);
        assert!(!relay.nuvem_permitida_em(COMECO_DE_DEZEMBRO));
        assert_eq!(
            relay.motivo_sem_nuvem_em(COMECO_DE_DEZEMBRO),
            Some(SemNuvem::NaCota {
                usados: GB * 9 / 10,
                teto: GB
            })
        );
        assert!(!relay.estado_da_nuvem_em(COMECO_DE_DEZEMBRO).permitida);
        // Subir o teto devolve a nuvem.
        relay.definir_teto_gb(2).unwrap();
        assert!(relay.nuvem_permitida_em(COMECO_DE_DEZEMBRO));
    }

    #[test]
    fn o_teto_e_um_so_para_o_relay_e_a_nuvem() {
        let relay = pronta(&pasta());
        relay.somar_uso_em(GB / 2, COMECO_DE_DEZEMBRO);
        relay.somar_sfu_em(GB * 4 / 10, 0, COMECO_DE_DEZEMBRO);
        // 90% juntando os dois: a nuvem para.
        assert!(!relay.nuvem_permitida_em(COMECO_DE_DEZEMBRO));
        let estado = relay.estado_da_nuvem_em(COMECO_DE_DEZEMBRO);
        assert_eq!(
            (
                estado.usados_pelo_relay,
                estado.usados_pela_nuvem,
                estado.usados_no_mes
            ),
            (GB / 2, GB * 4 / 10, GB * 9 / 10)
        );
        // E o relay conta a nuvem no teto dele.
        assert_eq!(
            relay.estado_em(COMECO_DE_DEZEMBRO).usados_no_mes,
            GB * 9 / 10
        );
    }

    #[tokio::test]
    async fn o_relay_para_no_teto_contando_a_nuvem() {
        let api = ApiDeMentira::sempre(
            201,
            r#"{"iceServers":[{"urls":["turn:t:3478"],"username":"u","credential":"c"}]}"#,
        )
        .await;
        let relay = relay_em(&pasta(), &api.url);
        relay.configurar("0123456789abcdef", "token").unwrap();
        relay.aceitar(true).unwrap();
        relay.definir_teto_gb(1).unwrap();
        relay.somar_sfu_em(GB, 0, COMECO_DE_DEZEMBRO);
        assert_eq!(
            relay.relays_para_ligacao_em(COMECO_DE_DEZEMBRO).await,
            Err(Motivo::NoTeto {
                usados: GB,
                teto: GB
            })
        );
        assert!(api.pedidos().is_empty());
    }

    #[test]
    fn o_uso_da_nuvem_zera_na_virada_do_mes() {
        let dir = pasta();
        let relay = pronta(&dir);
        relay.somar_sfu_em(GB, 0, FIM_DE_NOVEMBRO);
        assert!(!relay.nuvem_permitida_em(FIM_DE_NOVEMBRO));
        assert!(relay.nuvem_permitida_em(COMECO_DE_DEZEMBRO));
        let dezembro = relay.estado_da_nuvem_em(COMECO_DE_DEZEMBRO);
        assert_eq!(
            (dezembro.usados_pela_nuvem, dezembro.mes.as_str()),
            (0, "2026-12")
        );
        relay.somar_sfu_em(5, 3, COMECO_DE_DEZEMBRO);
        assert_eq!(
            relay
                .estado_da_nuvem_em(COMECO_DE_DEZEMBRO)
                .usados_pela_nuvem,
            5
        );
        // Gravado: volta depois de reabrir.
        let relay = relay_em(&dir, "http://127.0.0.1:9");
        assert_eq!(
            relay
                .estado_da_nuvem_em(COMECO_DE_DEZEMBRO)
                .usados_pela_nuvem,
            5
        );
    }

    #[test]
    fn sem_credencial_ou_aceite_a_nuvem_nao_e_permitida() {
        let relay = relay_em(&pasta(), "http://127.0.0.1:9");
        assert!(!relay.nuvem_permitida());
        assert_eq!(
            relay.motivo_sem_nuvem_em(COMECO_DE_DEZEMBRO),
            Some(SemNuvem::SemCredencial)
        );
        relay.configurar_sfu(APP, SEGREDO).unwrap();
        assert_eq!(
            relay.motivo_sem_nuvem_em(COMECO_DE_DEZEMBRO),
            Some(SemNuvem::SemAceite)
        );
        relay.aceitar_nuvem(true).unwrap();
        assert!(relay.nuvem_permitida());
        assert_eq!(relay.motivo_sem_nuvem_em(COMECO_DE_DEZEMBRO), None);
    }

    #[test]
    fn somar_zero_nao_grava() {
        let dir = pasta();
        let relay = relay_em(&dir, "http://127.0.0.1:9");
        relay.somar_sfu(0, 0);
        assert!(std::fs::read_dir(&dir).unwrap().next().is_none());
    }

    #[test]
    fn a_cota_da_nuvem_e_noventa_por_cento() {
        assert_eq!(limite_da_nuvem(GB), GB * 9 / 10);
        assert_eq!(limite_da_nuvem(500 * GB), 450 * GB);
        let exato = u128::from(u64::MAX) * 9 / 10;
        assert_eq!(u128::from(limite_da_nuvem(u64::MAX)), exato);
        assert_eq!(limite_da_nuvem(15), 13);
    }
}
