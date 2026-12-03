//! O aparelho no registro da sala (conta SEELE, decisão M): com a mesma chave
//! em dois aparelhos «recebendo ligações», vale **o último que ligou** o
//! receber ligações, e o outro fica sabendo e pára de disputar.
//!
//! # O fio
//!
//! ```text
//! SEELE-ENC/3 MORO3 <marca> <chave> <carimbo> <dicas> <assinatura> <cookie>
//! APARELHO <id> <ligou> <assinatura do aparelho>
//!
//! SEELE-ENC/3 OUTRO <marca> <id de quem ficou> <prova>
//! ```
//!
//! - **A linha do aparelho vai depois do `MORO3` de sempre** ([`super::linhas`]).
//!   Um ponto de antes lê só a primeira linha, confere a assinatura de sempre e
//!   registra como hoje (os dois aparelhos se alternam, como hoje). Um ponto
//!   novo aplica a regra do aparelho.
//! - **A linha é assinada à parte**, pela mesma chave, sobre
//!   [`mensagem_do_aparelho`] (rótulo [`ROTULO_ASSINADO_DO_APARELHO`]): a marca,
//!   a chave, o carimbo do `MORO3` (o que prende a linha àquele registro), o
//!   `id` e o `ligou`. Não dá para mudar a assinatura do `MORO3`: o ponto de
//!   hoje deixaria de conferir e o app novo não se registraria nele. Sem a
//!   assinatura, quem está no caminho escreveria um `ligou` maior e calaria o
//!   aparelho de verdade.
//! - **`ligou`** são os segundos Unix em que este aparelho ligou o «receber
//!   ligações», e nunca passa do carimbo do `MORO3` (que o ponto confere contra
//!   o relógio dele): ninguém ganha a disputa com um relógio adiantado.
//! - **`OUTRO`** é a resposta do ponto novo ao `MORO3` do aparelho que perdeu,
//!   no lugar do `MOROU`: «suas ligações estão chegando no aparelho `id`». O
//!   registro não muda. A [`prova`] são os primeiros bytes da assinatura do
//!   `MORO3` que o causou, que só o aparelho, o caminho e o ponto conhecem:
//!   sem ela, qualquer um que soubesse o endereço da sala (o `QUEM3` o diz a
//!   quem tem o código) mandaria um `OUTRO` forjado e calaria a sala.
//!
//! **Sem a linha, o comportamento de hoje.** Quem tira a linha no caminho faz
//! o registro voltar à regra de antes (o carimbo mais novo vence): o mesmo que
//! quem está no caminho já consegue hoje.
//!
//! **O tamanho.** A linha tem uns 120 bytes. Com duas dicas IPv6 longas o `MORO3`
//! não deixa espaço para ela, e [`com_aparelho`] diz `None`: quem registra
//! manda com uma dica só, ou sem a linha (a regra de hoje).

use super::linhas;
use super::{
    campos, encher2, ler_base64, ler_numero, verbo3, Marca, BASE64, BYTES_DO_COOKIE, MAGIA3,
};

/// O rótulo da linha do aparelho no `MORO3`.
pub const ROTULO_DO_APARELHO: &str = "APARELHO";

/// O rótulo do que a chave da sala assina na linha do aparelho. Distinto de
/// todo outro rótulo do fio, para a assinatura de uma linha não valer como a
/// de outra mensagem.
pub const ROTULO_ASSINADO_DO_APARELHO: &[u8] = b"SEELE-ENC/3 aparelho\0";

/// Quantos bytes tem o identificador de um aparelho: sorteado uma vez por
/// aparelho e guardado com a identidade dele. Distingue os aparelhos de uma
/// pessoa, e nada além disso; o nome («PC do escritório») mora na conta.
pub const BYTES_DO_APARELHO: usize = 8;

/// Quantos bytes da assinatura do `MORO3` voltam no `OUTRO` ([`prova`]).
pub const BYTES_DA_PROVA: usize = 12;

/// Este aparelho, e quando ele ligou o «receber ligações».
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Aparelho {
    /// O identificador ([`BYTES_DO_APARELHO`]).
    pub id: [u8; BYTES_DO_APARELHO],
    /// Segundos Unix em que este aparelho ligou o «receber ligações». Não
    /// passa do carimbo do `MORO3`.
    pub ligou: u64,
}

/// A linha do aparelho, com a assinatura de [`mensagem_do_aparelho`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AparelhoAssinado {
    /// O aparelho.
    pub aparelho: Aparelho,
    /// A assinatura Ed25519 da chave da sala.
    pub assinatura: [u8; 64],
}

/// A resposta do ponto ao aparelho que perdeu a disputa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outro {
    /// A marca do `MORO3`.
    pub marca: Marca,
    /// O aparelho que ficou com as ligações.
    pub aparelho: [u8; BYTES_DO_APARELHO],
    /// [`prova`] do `MORO3` que o causou.
    pub prova: [u8; BYTES_DA_PROVA],
}

/// O que a chave da sala assina na linha do aparelho.
#[must_use]
pub fn mensagem_do_aparelho(
    marca: &Marca,
    chave: &[u8; 32],
    carimbo: u64,
    aparelho: &Aparelho,
) -> Vec<u8> {
    let marca = marca.texto().as_bytes();
    let mut mensagem = Vec::with_capacity(
        ROTULO_ASSINADO_DO_APARELHO.len() + 1 + marca.len() + 32 + 8 + BYTES_DO_APARELHO + 8,
    );
    mensagem.extend_from_slice(ROTULO_ASSINADO_DO_APARELHO);
    // Uma marca tem no máximo `LIMITE_DA_MARCA` (32) caracteres: cabe num byte.
    mensagem.push(u8::try_from(marca.len()).unwrap_or(u8::MAX));
    mensagem.extend_from_slice(marca);
    mensagem.extend_from_slice(chave);
    mensagem.extend_from_slice(&carimbo.to_be_bytes());
    mensagem.extend_from_slice(&aparelho.id);
    mensagem.extend_from_slice(&aparelho.ligou.to_be_bytes());
    mensagem
}

/// Anexa a linha do aparelho a um `MORO3` já montado ([`super::moro3`]).
///
/// `None` quando o datagrama não é um `MORO3`, quando `ligou` passa do
/// carimbo dele, ou quando a linha não cabe (ver o cabeçalho do módulo).
#[must_use]
pub fn com_aparelho(moro3: &[u8], assinado: &AparelhoAssinado) -> Option<Vec<u8>> {
    use base64::Engine as _;
    let Some(super::Pedido3::Moro3(pedido)) = super::analisar3(moro3) else {
        return None;
    };
    if assinado.aparelho.ligou > pedido.carimbo {
        return None;
    }
    let valor = format!(
        "{} {} {}",
        BASE64.encode(assinado.aparelho.id),
        assinado.aparelho.ligou,
        BASE64.encode(assinado.assinatura),
    );
    linhas::anexar(moro3, ROTULO_DO_APARELHO, &valor)
}

/// A linha do aparelho de um datagrama, na forma canônica. **Sem conferir a
/// assinatura** (é do ponto, que tem a chave do `MORO3` na mão) nem o `ligou`
/// contra o carimbo.
#[must_use]
pub fn aparelho(datagrama: &[u8]) -> Option<AparelhoAssinado> {
    let valor = linhas::ler(datagrama, ROTULO_DO_APARELHO)?;
    let [id, ligou, assinatura] = campos(&valor)?;
    Some(AparelhoAssinado {
        aparelho: Aparelho {
            id: ler_base64(id)?,
            ligou: ler_numero(ligou)?,
        },
        assinatura: ler_base64(assinatura)?,
    })
}

/// A prova que volta no `OUTRO`: os primeiros [`BYTES_DA_PROVA`] bytes da
/// assinatura do `MORO3`. O aparelho confere contra o último que mandou.
#[must_use]
pub fn prova(assinatura_do_moro3: &[u8; 64]) -> [u8; BYTES_DA_PROVA] {
    let mut prova = [0_u8; BYTES_DA_PROVA];
    prova.copy_from_slice(
        assinatura_do_moro3
            .get(..BYTES_DA_PROVA)
            .unwrap_or(&[0; BYTES_DA_PROVA]),
    );
    prova
}

/// Monta um `OUTRO`.
#[must_use]
pub fn outro(resposta: &Outro) -> Vec<u8> {
    use base64::Engine as _;
    encher2(format!(
        "{MAGIA3} OUTRO {} {} {}",
        resposta.marca,
        BASE64.encode(resposta.aparelho),
        BASE64.encode(resposta.prova),
    ))
}

/// Lê um `OUTRO`. `None` para todo o resto.
#[must_use]
pub fn ler_outro(datagrama: &[u8]) -> Option<Outro> {
    let (verbo, resto) = verbo3(datagrama)?;
    if verbo != "OUTRO" {
        return None;
    }
    let [marca, aparelho, prova] = campos(resto)?;
    Some(Outro {
        marca: Marca::nova(marca)?,
        aparelho: ler_base64(aparelho)?,
        prova: ler_base64(prova)?,
    })
}

// O cookie mede 16 bytes e a linha do aparelho foi contada com ele (o
// cabeçalho do módulo): se ele crescer, a conta do tamanho muda.
const _: () = assert!(BYTES_DO_COOKIE == 16);

#[cfg(test)]
mod testes {
    #![allow(
        clippy::expect_used,
        clippy::unwrap_used,
        reason = "num teste, o pânico é o relatório"
    )]

    use std::net::SocketAddr;

    use super::super::{analisar3, ler_resposta3, moro3, Moro2, Pedido3, TAMANHO3};
    use super::*;

    fn de(texto: &str) -> SocketAddr {
        texto.parse().unwrap()
    }

    fn um_moro3(dicas: Vec<SocketAddr>) -> Moro2 {
        Moro2 {
            marca: Marca::nova("pCSM7NBFRCAYQEV4s").unwrap(),
            chave: [7; 32],
            carimbo: 1_791_000_000,
            dicas,
            assinatura: [9; 64],
            cookie: Some([5; BYTES_DO_COOKIE]),
        }
    }

    fn uma_linha(ligou: u64) -> AparelhoAssinado {
        AparelhoAssinado {
            aparelho: Aparelho {
                id: [0xA1; BYTES_DO_APARELHO],
                ligou,
            },
            assinatura: [0x55; 64],
        }
    }

    #[test]
    fn a_linha_do_aparelho_volta_igual_e_o_ponto_antigo_le_o_moro3_de_sempre() {
        let pedido = um_moro3(vec![
            de("192.168.100.200:65535"),
            de("192.168.100.201:65535"),
        ]);
        let base = moro3(&pedido);
        let linha = uma_linha(1_790_999_000);
        let novo = com_aparelho(&base, &linha).expect("com dicas IPv4 a linha cabe");
        assert_eq!(novo.len(), TAMANHO3);
        assert_eq!(aparelho(&novo), Some(linha));
        assert_eq!(aparelho(&base), None);
        assert_eq!(analisar3(&novo), Some(Pedido3::Moro3(pedido)));
    }

    #[test]
    fn ligou_depois_do_carimbo_nao_se_anexa() {
        let base = moro3(&um_moro3(Vec::new()));
        assert!(com_aparelho(&base, &uma_linha(1_791_000_000)).is_some());
        assert_eq!(com_aparelho(&base, &uma_linha(1_791_000_001)), None);
    }

    #[test]
    fn so_um_moro3_leva_a_linha() {
        let quem = super::super::quem3(&Marca::nova("pAs").unwrap());
        assert_eq!(com_aparelho(&quem, &uma_linha(1)), None);
    }

    #[test]
    fn com_duas_dicas_ipv6_longas_a_linha_nao_cabe_e_com_uma_cabe() {
        let longa = |n: u8| {
            de(&format!(
                "[fdff:ffff:ffff:ffff:ffff:ffff:ffff:fff{n}]:65535"
            ))
        };
        let duas = moro3(&um_moro3(vec![longa(1), longa(2)]));
        assert_eq!(com_aparelho(&duas, &uma_linha(1)), None);
        let uma = moro3(&um_moro3(vec![longa(1)]));
        assert!(com_aparelho(&uma, &uma_linha(1)).is_some());
    }

    #[test]
    fn a_mensagem_assinada_muda_com_cada_campo() {
        let marca = Marca::nova("pCSM7NBFRCAYQEV4s").unwrap();
        let base = Aparelho {
            id: [1; BYTES_DO_APARELHO],
            ligou: 10,
        };
        let uma = mensagem_do_aparelho(&marca, &[7; 32], 20, &base);
        assert!(uma.starts_with(ROTULO_ASSINADO_DO_APARELHO));
        let outras = [
            mensagem_do_aparelho(
                &Marca::nova("pCSM7NBFRCAYQEV4e").unwrap(),
                &[7; 32],
                20,
                &base,
            ),
            mensagem_do_aparelho(&marca, &[8; 32], 20, &base),
            mensagem_do_aparelho(&marca, &[7; 32], 21, &base),
            mensagem_do_aparelho(
                &marca,
                &[7; 32],
                20,
                &Aparelho {
                    id: [2; BYTES_DO_APARELHO],
                    ..base
                },
            ),
            mensagem_do_aparelho(&marca, &[7; 32], 20, &Aparelho { ligou: 11, ..base }),
        ];
        for outra in outras {
            assert_ne!(outra, uma);
        }
    }

    #[test]
    fn o_outro_volta_igual_e_o_app_antigo_nao_o_le_como_nada() {
        let resposta = Outro {
            marca: Marca::nova("pCSM7NBFRCAYQEV4s").unwrap(),
            aparelho: [0xB2; BYTES_DO_APARELHO],
            prova: prova(&[0x77; 64]),
        };
        let datagrama = outro(&resposta);
        assert_eq!(datagrama.len(), TAMANHO3);
        assert_eq!(ler_outro(&datagrama), Some(resposta));
        assert_eq!(
            ler_resposta3(&datagrama),
            None,
            "verbo novo, que o antigo cala"
        );
        assert_eq!(
            analisar3(&datagrama),
            None,
            "e o ponto não o lê como pedido"
        );
    }

    #[test]
    fn a_prova_sao_os_primeiros_bytes_da_assinatura() {
        let mut assinatura = [0_u8; 64];
        for (i, byte) in assinatura.iter_mut().enumerate() {
            *byte = u8::try_from(i).unwrap();
        }
        assert_eq!(prova(&assinatura).to_vec(), (0..12).collect::<Vec<u8>>());
    }
}
