//! As linhas a mais de um datagrama do ENC/3: o que o ponto novo (alcance e
//! conta, 01/12/2026) diz e ouve sem quebrar ninguém.
//!
//! # O truque, de novo
//!
//! Toda leitura deste fio, desde o ENC/1, pára na primeira quebra de linha
//! ([`super::analisar3`], [`super::ler_resposta3`]). Foi assim que a impressão
//! DTLS entrou no `ATENDE` (ADR 0068): numa segunda linha, que um ponto de
//! antes lê como enchimento. Este módulo generaliza o truque: depois da
//! primeira linha vêm zero ou mais **linhas rotuladas** (`RÓTULO valor`), cada
//! uma terminada em `\n`, e então o enchimento de sempre.
//!
//! - **Quem não conhece um rótulo, ignora a linha.** Um ponto ou um app de
//!   antes continua lendo só a primeira linha, como sempre.
//! - **A ordem que importa:** o ponto de produção de hoje (12/11/2026) lê a
//!   impressão DTLS **só na segunda linha** (`impressao_na_segunda_linha`).
//!   Por isso [`super::atende`] continua pondo o `DTLS` lá, e quem anexa
//!   linhas ([`anexar`]) as põe **depois** de tudo o que já havia.
//! - **Uma escrita só:** um rótulo que aparece duas vezes, ou com valor fora da
//!   forma canônica, é «não disse».
//!
//! # As linhas
//!
//! - [`ROTULO_DO_RELAY`]: o candidato `relay` de quem hospeda (alcance, §2): no
//!   `ATENDE`, o anfitrião o diz; no `AQUI` do ENC/3 que responde a um
//!   `CHAMA`, o ponto o repassa a quem liga pelo app. **Nunca no sinal**: a
//!   página antiga recusa a linha inteira do `AQUI` com um campo a mais.
//! - [`ROTULO_DA_CHAVE`]: a chave Ed25519 da sala, no `AQUI` que responde a um
//!   `QUEM3` de marca de sala. É o que quem liga precisa para selar a consulta
//!   do aceite ([`super::aceite`]) para quem recebe. **Pista, e não prova**:
//!   quem liga confere a chave contra o código
//!   ([`crate::codigo::Codigo::confere_chave`]) antes de usá-la, e o ponto não
//!   consegue trocá-la por outra que o código aceite.

use std::net::SocketAddr;

use super::{ler_base64, ler_endereco, serve_de_candidato, BASE64, ENCHIMENTO, MAGIA3, TAMANHO3};

/// O rótulo da linha do candidato `relay`: `RELAY <endereço>[,<endereço>]`.
pub const ROTULO_DO_RELAY: &str = "RELAY";

/// O rótulo da linha da chave da sala: `CHAVE <chave Ed25519 em base64url>`.
pub const ROTULO_DA_CHAVE: &str = "CHAVE";

/// Quantos candidatos `relay` cabem numa linha: um por família (o TURN aloca
/// um endereço por família pedida).
pub const LIMITE_DE_RELAYS: usize = 2;

/// Anexa `RÓTULO valor` depois da última linha de um datagrama do ENC/3, e
/// enche de novo até [`TAMANHO3`].
///
/// `None` quando o datagrama não é um do ENC/3 na forma canônica (tamanho,
/// magia, enchimento só de pontos depois da última quebra de linha), quando o
/// rótulo ou o valor têm espaço no lugar errado ou quebra de linha, quando o
/// rótulo já está lá, ou quando a linha não cabe. **Quem chama decide o que
/// fazer sem ela**: o datagrama de antes continua valendo como era.
#[must_use]
pub fn anexar(datagrama: &[u8], rotulo: &str, valor: &str) -> Option<Vec<u8>> {
    let rotulo_bom = !rotulo.is_empty() && rotulo.bytes().all(|byte| byte.is_ascii_uppercase());
    let valor_bom = !valor.is_empty()
        && !valor.starts_with(' ')
        && !valor.ends_with(' ')
        && !valor.contains(['\n', '\r']);
    if !rotulo_bom || !valor_bom || ja_tem(datagrama, rotulo) {
        return None;
    }
    let texto = texto_sem_enchimento(datagrama)?;
    let mut novo = Vec::with_capacity(TAMANHO3);
    novo.extend_from_slice(texto);
    novo.extend_from_slice(rotulo.as_bytes());
    novo.push(b' ');
    novo.extend_from_slice(valor.as_bytes());
    novo.push(b'\n');
    if novo.len() > TAMANHO3 {
        return None;
    }
    novo.resize(TAMANHO3, ENCHIMENTO);
    Some(novo)
}

/// O valor da linha `RÓTULO valor` de um datagrama do ENC/3, se ela aparece
/// uma vez só, depois da primeira linha.
#[must_use]
pub fn ler(datagrama: &[u8], rotulo: &str) -> Option<String> {
    if datagrama.len() != TAMANHO3 || !datagrama.starts_with(MAGIA3.as_bytes()) {
        return None;
    }
    let texto = std::str::from_utf8(datagrama).ok()?;
    let mut achadas = texto.split('\n').skip(1).filter_map(|linha| {
        linha
            .strip_prefix(rotulo)
            .and_then(|resto| resto.strip_prefix(' '))
    });
    let valor = achadas.next()?;
    achadas.next().is_none().then(|| valor.to_owned())
}

/// Anexa a linha do candidato `relay` ([`ROTULO_DO_RELAY`]) a um `ATENDE`
/// (quem hospeda) ou a um `AQUI` do ENC/3 (o ponto, para quem liga pelo app).
///
/// `None` sem relay, com mais de [`LIMITE_DE_RELAYS`], com um que
/// [`serve_de_candidato`] recusa, repetido, ou quando não cabe ([`anexar`]).
#[must_use]
pub fn com_relays(datagrama: &[u8], relays: &[SocketAddr]) -> Option<Vec<u8>> {
    if relays.is_empty() || !relays_canonicos(relays) {
        return None;
    }
    let valor = relays
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(",");
    anexar(datagrama, ROTULO_DO_RELAY, &valor)
}

/// Os candidatos `relay` que o datagrama diz ([`ROTULO_DO_RELAY`]). Vazio
/// quando não diz, ou quando a linha não está na forma canônica: um relay que
/// não se lê é um relay que não existe, e a ligação segue pela escada de
/// sempre.
#[must_use]
pub fn relays(datagrama: &[u8]) -> Vec<SocketAddr> {
    let Some(valor) = ler(datagrama, ROTULO_DO_RELAY) else {
        return Vec::new();
    };
    let lidos: Option<Vec<SocketAddr>> = valor.split(',').map(ler_endereco).collect();
    lidos
        .filter(|lidos| !lidos.is_empty() && relays_canonicos(lidos))
        .unwrap_or_default()
}

/// Anexa a chave da sala ([`ROTULO_DA_CHAVE`]) a um `AQUI` do ENC/3.
#[must_use]
pub fn com_chave(datagrama: &[u8], chave: &[u8; 32]) -> Option<Vec<u8>> {
    use base64::Engine as _;
    anexar(datagrama, ROTULO_DA_CHAVE, &BASE64.encode(chave))
}

/// A chave da sala que o datagrama diz ([`ROTULO_DA_CHAVE`]), na escrita
/// canônica. **Pista**: confira contra o código antes de usar.
#[must_use]
pub fn chave(datagrama: &[u8]) -> Option<[u8; 32]> {
    ler_base64(&ler(datagrama, ROTULO_DA_CHAVE)?)
}

fn relays_canonicos(relays: &[SocketAddr]) -> bool {
    let sem_repetir = relays
        .iter()
        .enumerate()
        .all(|(i, relay)| !relays.get(..i).unwrap_or_default().contains(relay));
    relays.len() <= LIMITE_DE_RELAYS
        && sem_repetir
        && relays.iter().all(|relay| serve_de_candidato(*relay))
}

fn ja_tem(datagrama: &[u8], rotulo: &str) -> bool {
    std::str::from_utf8(datagrama).is_ok_and(|texto| {
        texto.split('\n').skip(1).any(|linha| {
            linha
                .strip_prefix(rotulo)
                .is_some_and(|resto| resto.starts_with(' '))
        })
    })
}

/// O texto até a última quebra de linha, inclusive, se o resto é só
/// enchimento e o datagrama é um do ENC/3.
fn texto_sem_enchimento(datagrama: &[u8]) -> Option<&[u8]> {
    if datagrama.len() != TAMANHO3 || !datagrama.starts_with(MAGIA3.as_bytes()) {
        return None;
    }
    let fim = datagrama.iter().rposition(|byte| *byte == b'\n')?;
    let (texto, enchimento) = datagrama.split_at(fim + 1);
    (enchimento.iter().all(|byte| *byte == ENCHIMENTO) && std::str::from_utf8(texto).is_ok())
        .then_some(texto)
}

#[cfg(test)]
mod testes {
    #![allow(
        clippy::expect_used,
        clippy::unwrap_used,
        reason = "num teste, o pânico é o relatório"
    )]

    use super::super::{
        analisar3, atende, ler_resposta3, resposta3, Atende, Marca, Pedido3, Resposta3, BYTES_DO_ID,
    };
    use super::*;

    fn de(texto: &str) -> SocketAddr {
        texto.parse().unwrap()
    }

    fn marca(texto: &str) -> Marca {
        Marca::nova(texto).unwrap()
    }

    fn maior_v6() -> SocketAddr {
        de("[2fff:ffff:ffff:ffff:ffff:ffff:ffff:ffff]:65535")
    }

    fn um_atende(impressao: Option<[u8; 32]>) -> Atende {
        Atende {
            escuta: marca("pCSM7NBFRCAYQEV4e"),
            id: [0xAB; BYTES_DO_ID],
            endereco: de("203.0.113.7:8383"),
            dicas: vec![de("10.0.0.2:8383")],
            impressao,
        }
    }

    /// A leitura do ponto de produção de hoje, congelada: a impressão é a
    /// segunda linha, e só ela.
    fn impressao_como_o_ponto_de_hoje(datagrama: &[u8]) -> Option<String> {
        let texto = std::str::from_utf8(datagrama).ok()?;
        let segunda = texto.split('\n').nth(1)?;
        segunda.strip_prefix("DTLS ").map(str::to_owned)
    }

    #[test]
    fn o_relay_anexado_ao_atende_se_le_e_a_primeira_linha_nao_muda() {
        let base = atende(&um_atende(Some([3; 32])));
        let relay = de("198.51.100.20:3478");
        let novo = com_relays(&base, &[relay, maior_v6()]).unwrap();
        assert_eq!(novo.len(), TAMANHO3);
        assert_eq!(relays(&novo), vec![relay, maior_v6()]);
        // Quem lê só a primeira linha lê o mesmo `ATENDE`, com a impressão.
        assert_eq!(analisar3(&novo), analisar3(&base));
        let Some(Pedido3::Atende(lido)) = analisar3(&novo) else {
            panic!("o ATENDE com relay tem de continuar sendo um ATENDE");
        };
        assert_eq!(lido.impressao, Some([3; 32]));
        // O ponto de produção de hoje continua achando a impressão na segunda
        // linha: o relay vem depois dela.
        assert!(impressao_como_o_ponto_de_hoje(&novo).is_some());
    }

    #[test]
    fn sem_impressao_o_relay_vai_na_segunda_linha_e_nao_vira_impressao() {
        let base = atende(&um_atende(None));
        let novo = com_relays(&base, &[de("198.51.100.20:3478")]).unwrap();
        let Some(Pedido3::Atende(lido)) = analisar3(&novo) else {
            panic!("continua um ATENDE");
        };
        assert_eq!(lido.impressao, None);
        assert_eq!(impressao_como_o_ponto_de_hoje(&novo), None);
    }

    #[test]
    fn o_relay_no_aqui_nao_muda_o_que_o_app_antigo_le() {
        let aqui = resposta3(&Resposta3::Aqui {
            marca: marca("pCSM7NBFRCAYQEV4s"),
            endereco: maior_v6(),
            dicas: vec![de("192.168.100.200:65535"), de("192.168.100.201:65535")],
        });
        let novo = com_relays(&aqui, &[maior_v6(), de("198.51.100.20:65535")]).unwrap();
        assert_eq!(ler_resposta3(&novo), ler_resposta3(&aqui));
        assert_eq!(relays(&novo).len(), 2);
        assert!(relays(&aqui).is_empty(), "sem a linha, sem relay");
    }

    #[test]
    fn o_relay_que_nao_serve_de_candidato_nao_entra_nem_se_le() {
        let base = atende(&um_atende(None));
        assert_eq!(com_relays(&base, &[]), None);
        assert_eq!(
            com_relays(&base, &[de("198.51.100.20:80")]),
            None,
            "porta baixa"
        );
        assert_eq!(com_relays(&base, &[de("0.0.0.0:3478")]), None);
        let tres = [
            de("198.51.100.20:3478"),
            de("198.51.100.21:3478"),
            de("198.51.100.22:3478"),
        ];
        assert_eq!(com_relays(&base, &tres), None, "mais que o limite");
        let repetido = [de("198.51.100.20:3478"), de("198.51.100.20:3478")];
        assert_eq!(com_relays(&base, &repetido), None);
        // Escrita à mão, fora da forma canônica: não se lê.
        for valor in ["198.51.100.20:03478", "198.51.100.20:80", "-", "", "x"] {
            if let Some(torto) = anexar(&base, ROTULO_DO_RELAY, valor) {
                assert!(relays(&torto).is_empty(), "{valor}");
            }
        }
    }

    #[test]
    fn um_rotulo_repetido_e_nao_disse() {
        let base = atende(&um_atende(None));
        let um = anexar(&base, ROTULO_DO_RELAY, "198.51.100.20:3478").unwrap();
        assert_eq!(
            anexar(&um, ROTULO_DO_RELAY, "198.51.100.21:3478"),
            None,
            "anexar não repete o rótulo"
        );
        // Feito à mão, repetido, não se lê.
        let texto = std::str::from_utf8(&um).unwrap().replacen(
            "RELAY 198.51.100.20:3478\n",
            "RELAY 198.51.100.20:3478\nRELAY 198.51.100.21:3478\n",
            1,
        );
        let mut torto = texto.into_bytes();
        torto.truncate(TAMANHO3);
        assert!(relays(&torto).is_empty());
    }

    #[test]
    fn o_que_nao_cabe_nao_se_anexa_e_nada_amplifica() {
        let base = atende(&um_atende(Some([3; 32])));
        let enorme = "A".repeat(TAMANHO3);
        assert_eq!(anexar(&base, "LIXO", &enorme), None);
        assert_eq!(anexar(&base, "lixo", "1"), None, "rótulo só em maiúsculas");
        assert_eq!(anexar(&base, "LIXO", "a\nb"), None);
        assert_eq!(
            anexar(&base[..100], "LIXO", "1"),
            None,
            "só o ENC/3 inteiro"
        );
        assert_eq!(
            anexar(&super::super::quem2(&marca("pAs")), "LIXO", "1"),
            None,
            "só o ENC/3"
        );
    }

    #[test]
    fn a_chave_no_aqui_volta_igual_e_o_app_antigo_nao_a_ve() {
        let aqui = resposta3(&Resposta3::Aqui {
            marca: marca("pCSM7NBFRCAYQEV4e"),
            endereco: maior_v6(),
            dicas: vec![de("192.168.100.200:65535"), de("192.168.100.201:65535")],
        });
        let novo = com_chave(&aqui, &[0xEE; 32]).unwrap();
        assert_eq!(chave(&novo), Some([0xEE; 32]));
        assert_eq!(chave(&aqui), None);
        assert_eq!(ler_resposta3(&novo), ler_resposta3(&aqui));
    }

    #[test]
    fn o_maior_atende_com_impressao_e_dois_relays_cabe() {
        let maior = Atende {
            escuta: marca(&"e".repeat(super::super::LIMITE_DA_MARCA)),
            id: [0xFF; BYTES_DO_ID],
            endereco: maior_v6(),
            dicas: vec![
                de("[fdff:ffff:ffff:ffff:ffff:ffff:ffff:fff1]:65535"),
                de("[fdff:ffff:ffff:ffff:ffff:ffff:ffff:fff2]:65535"),
            ],
            impressao: Some([0xFF; 32]),
        };
        let relays_maiores = [
            de("[2fff:ffff:ffff:ffff:ffff:ffff:ffff:fff1]:65535"),
            de("[2fff:ffff:ffff:ffff:ffff:ffff:ffff:fff2]:65535"),
        ];
        let novo = com_relays(&atende(&maior), &relays_maiores).expect("tem de caber");
        assert_eq!(relays(&novo), relays_maiores.to_vec());
    }
}
