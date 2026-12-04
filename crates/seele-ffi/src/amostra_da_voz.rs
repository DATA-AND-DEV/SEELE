//! **Uma amostra da voz de uma sessão**, para o registro local de cada chamada
//! (desenho de 01/12/2026, «Voz que aguenta Wi-Fi», objetivo 3).
//!
//! A casca grava um arquivo por chamada, uma linha por segundo; esta é a linha
//! crua, como a FFI a sabe. Só números e nomes de aparelho e de caminho:
//! **nunca áudio, nunca texto de mensagem**. Quem decide o que vira arquivo,
//! e quando, é a casca (`apps/seele-app/src/registro_de_chamada.rs`).
//!
//! Os contadores vêm **cumulativos**, como a camada de áudio os conta: a casca
//! faz a diferença entre duas amostras e grava a janela do último segundo. Uma
//! fração cumulativa não serviria, pelo motivo de `seele_audio::recepcao`: dez
//! segundos ruins no começo ficariam no número até o fim.

use std::net::SocketAddr;

/// O que se sabe da voz de uma sessão neste instante. Ver o módulo.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct AmostraDaVoz {
    /// O ida-e-volta ao servidor, quando medido.
    pub rtt_ms: Option<f64>,
    /// A faixa de bitrate em que o microfone desta ponta codifica agora.
    pub bitrate_bps: u32,
    /// A perda que o servidor mediu na **subida** desta ponta (o que os
    /// outros deixam de ouvir dela), quando um servidor que mede a mandou.
    pub perda_na_subida: Option<f32>,
    /// O enlace está na bateria de reconexão: caiu, e está voltando.
    pub reconectando: bool,
    /// Por qual caminho a conversa saiu (`seele_core::chegada::Caminho`):
    /// `RedeLocal`, `Ipv6Direto`, `EnderecoPublico` ou `FuroDeNat`.
    pub caminho: Option<&'static str>,
    /// O par que o ICE escolheu (`seele_core::enlace::ParEscolhido`).
    pub par: Option<ParDaVoz>,
    /// O nome do amigo cujo PC repassa o caminho, quando ele anda pela ponte
    /// de um amigo («pela ponte de Maria»).
    pub ponte: Option<String>,
    /// A voz sai e chega pela nuvem de quem hospeda (ADR 0075), e não pelo
    /// caminho acima.
    pub pela_nuvem: bool,
    /// O microfone aberto, pelo nome que o sistema dá.
    pub entrada: Option<String>,
    /// A saída aberta, pelo nome que o sistema dá.
    pub saida: Option<String>,
    /// Uma por pessoa que esta ponta ouve agora.
    pub fontes: Vec<FonteDaVoz>,
}

/// O par do ICE, como a casca o grava.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct ParDaVoz {
    /// O endereço do outro lado.
    pub endereco: SocketAddr,
    /// O endereço não era nenhum dos discados: candidato refletido pelo par.
    pub fora_dos_discados: bool,
    /// O caminho anda por um relay: `relay_cloudflare` (o relay da Cloudflare
    /// de quem liga) ou `ponte` (o repasse do PC de um amigo). `None` é
    /// direto.
    pub relay: Option<&'static str>,
}

/// O que esta ponta contou de uma pessoa que ela ouve. Cumulativo.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
pub struct FonteDaVoz {
    /// O número da fonte no servidor. Não é o nome de ninguém.
    pub ssrc: u32,
    /// Lugares que deviam ter tocado voz (tocados, ocultados, silenciados).
    pub lugares: u64,
    /// Desses, os que ficaram sem quadro.
    pub faltaram: u64,
    /// Os lugares preenchidos pelo PLC do Opus.
    pub ocultados: u64,
    /// O jitter de chegada, suavizado (RFC 3550), em milissegundos.
    pub jitter_ms: f64,
    /// Quanto o buffer segura agora, em milissegundos.
    pub profundidade_ms: f64,
    /// O alvo do buffer agora, em milissegundos.
    pub alvo_ms: f64,
    /// Trechos de 60 ms ou mais sem voz (`seele_audio::sobressaltos`).
    pub lacunas: u64,
    /// Chegadas depois de mais de 100 ms sem nada, com quem fala falando.
    pub travadas: u64,
    /// A mais longa dessas travadas, em milissegundos.
    pub maior_travada_ms: f64,
    /// Lugares refeitos pelo FEC in-band do Opus (ADR 0070), cumulativos:
    /// `SourceTelemetry::recuperados_por_fec`. Estão dentro de `faltaram`.
    ///
    /// `Option` porque o formato do registro já o grava assim: `None` fica para
    /// uma camada de áudio que não conte (hoje toda fonte nativa conta).
    pub recuperados_por_fec: Option<u64>,
}

impl FonteDaVoz {
    /// A fonte como a camada de áudio a conta.
    #[must_use]
    pub fn da(fonte: &seele_core::SourceTelemetry) -> Self {
        Self {
            ssrc: fonte.ssrc,
            lugares: fonte.expected_frames,
            faltaram: fonte.missing_frames,
            ocultados: fonte.concealed_frames,
            jitter_ms: fonte.jitter_ms,
            profundidade_ms: fonte.jitter_depth_ms,
            alvo_ms: fonte.alvo_ms,
            lacunas: fonte.sobressaltos.lacunas,
            travadas: fonte.sobressaltos.travadas,
            maior_travada_ms: fonte.sobressaltos.maior_travada_ms,
            recuperados_por_fec: Some(fonte.recuperados_por_fec),
        }
    }
}

impl ParDaVoz {
    /// O par como o núcleo o sabe.
    #[must_use]
    pub fn de(par: seele_core::enlace::ParEscolhido) -> Self {
        Self {
            endereco: par.endereco,
            fora_dos_discados: par.fora_dos_discados,
            relay: par.relay.map(|relay| match relay {
                seele_core::enlace::TipoDeRelay::SuaCloudflare => "relay_cloudflare",
                seele_core::enlace::TipoDeRelay::Repasse => "ponte",
                seele_core::enlace::TipoDeRelay::DoSeele => "relay_do_seele",
            }),
        }
    }
}

/// A perda de subida guardada num átomo: os bits do `f32`, e este valor para
/// «nenhum servidor mandou». Nenhuma fração em 0..=1 tem estes bits (é um NaN).
pub(crate) const SEM_PERDA_NA_SUBIDA: u32 = u32::MAX;

/// Lê a perda de subida guardada pelo átomo.
pub(crate) fn perda_na_subida_de(bits: u32) -> Option<f32> {
    (bits != SEM_PERDA_NA_SUBIDA).then(|| f32::from_bits(bits))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_fonte_leva_os_contadores_da_camada_de_audio() {
        let fonte = seele_core::SourceTelemetry {
            ssrc: 7,
            expected_frames: 500,
            missing_frames: 12,
            concealed_frames: 9,
            jitter_ms: 3.5,
            jitter_depth_ms: 80.0,
            alvo_ms: 40.0,
            sobressaltos: seele_core::sobressaltos::ContagemDeSobressaltos {
                lacunas: 2,
                travadas: 3,
                maior_travada_ms: 180.0,
            },
            recuperados_por_fec: 4,
            ..seele_core::SourceTelemetry::default()
        };
        let lida = FonteDaVoz::da(&fonte);
        assert_eq!(lida.ssrc, 7);
        assert_eq!((lida.lugares, lida.faltaram, lida.ocultados), (500, 12, 9));
        assert_eq!((lida.profundidade_ms, lida.alvo_ms), (80.0, 40.0));
        assert_eq!((lida.lacunas, lida.travadas), (2, 3));
        assert_eq!(lida.maior_travada_ms, 180.0);
        assert_eq!(lida.recuperados_por_fec, Some(4));
    }

    #[test]
    fn a_perda_de_subida_distingue_nenhuma_de_zero() {
        assert_eq!(perda_na_subida_de(SEM_PERDA_NA_SUBIDA), None);
        assert_eq!(perda_na_subida_de(0.0_f32.to_bits()), Some(0.0));
        assert_eq!(perda_na_subida_de(0.25_f32.to_bits()), Some(0.25));
    }
}
