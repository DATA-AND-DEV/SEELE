//! O aceite da ponte de um amigo, cifrado, repassado pelo ponto (alcance,
//! decisão 7): «A ligação vai passar pelo PC de Maria, amiga de Alexandre.
//! Aceitar?» chega a quem recebe **antes** de qualquer candidato da ponte, e o
//! ponto só fica sabendo que houve uma pergunta.
//!
//! # O fio
//!
//! ```text
//! SEELE-ENC/3 CONSULTA <escuta> <envelope>          quem liga → ponto
//! SEELE-ENC/3 CONSULTADO <escuta> <id> <envelope>   ponto → escuta da sala
//! SEELE-ENC/3 DECIDE <escuta> <id> <decisão>        escuta da sala → ponto
//! SEELE-ENC/3 DECIDIU <escuta> <decisão>            ponto → quem liga
//! ```
//!
//! É a forma do `CHAMA`/`CHAMADO`/`ATENDE`: o `id` de 128 bits é sorteado pelo
//! ponto e só a escuta o recebe, o `DECIDE` só vale do IP da escuta, e cada
//! datagrama tem os 384 bytes de sempre (nada amplifica). Sem `DECIDE` no
//! prazo, quem liga ouve `CALADO`; sem sala, `NINGUEM`; acima do limite,
//! `RECUSA` — as respostas de sempre ([`super::Resposta3`]). Só marcas de sala
//! ([`super::e_marca_de_sala`]): entrar num servidor pela ponte não pede
//! aceite (decisão 6).
//!
//! Um ponto de antes não conhece os verbos e cala; quem liga trata o silêncio
//! como «sem ponto novo» e a ponte não entra na ligação pessoal.
//!
//! # O envelope
//!
//! Quem liga sela para a **chave do código** de quem recebe; só a dona da
//! chave abre. A escolha (registrada aqui, como o plano pede):
//!
//! - **Ed25519 → X25519**: a chave pública da sala (Edwards) vira o ponto de
//!   Montgomery equivalente (`to_montgomery`), e a semente de 32 bytes da
//!   identidade (`identity.key`) dá o escalar pelo mesmo SHA-512 do Ed25519
//!   (RFC 8032, 5.1.5). É a conversão do `crypto_sign_ed25519_pk_to_curve25519`
//!   do libsodium. Nenhuma chave nova a guardar ou a distribuir: o código já é
//!   o compromisso com a chave.
//! - **Selagem anônima** (como o `crypto_box_seal`): uma chave X25519 efêmera
//!   por pedido, sorteada por quem chama; o segredo é
//!   SHA-256(rótulo ‖ X25519 ‖ efêmera ‖ destinatária), um para a ida e outro,
//!   de rótulo próprio, para a volta. **AES-256-GCM** (o `aes-gcm` que o
//!   `seele-enlace` já usa, sem recurso novo): a chave é de uso único, então o
//!   nonce da ida é fixo; o da volta é o próprio valor da decisão, para que
//!   selar «aceito» e «recusado» com a mesma chave nunca repita o nonce.
//! - **Tamanho fixo**: o texto vai enchido até [`BYTES_DO_TEXTO`], e a decisão
//!   também, para o ponto não aprender o tamanho dos nomes nem o que foi
//!   decidido.
//!
//! **Quem liga pega a chave da sala no `AQUI` do `QUEM3`**
//! ([`super::linhas::chave`]) e a confere contra o código
//! ([`crate::codigo::Codigo::confere_chave`]) **antes** de selar: o ponto não
//! consegue trocá-la por uma que o código aceite. A resposta só abre com o
//! segredo da volta, que só quem selou e a dona da chave têm: o «aceito» é
//! dela. Os nomes são o que quem liga diz (informativos, desenho §3).

use aes_gcm::aead::AeadInPlace as _;
use aes_gcm::{Aes256Gcm, KeyInit as _};
use curve25519_dalek::edwards::CompressedEdwardsY;
use curve25519_dalek::montgomery::MontgomeryPoint;
use sha2::{Digest as _, Sha256, Sha512};

use super::{
    campos, e_marca_de_sala, encher2, ler_base64, verbo3, Marca, BASE64, BYTES_DO_ID, MAGIA3,
};

/// O maior nome (de quem liga, ou de quem repassa), em bytes UTF-8.
pub const LIMITE_DO_NOME: usize = 64;

/// O tamanho do texto selado, sempre: a versão, os dois nomes com o
/// comprimento de cada um, e zeros.
pub const BYTES_DO_TEXTO: usize = 160;

/// O tamanho do envelope: a chave efêmera, o texto e a etiqueta do GCM.
pub const BYTES_DO_ENVELOPE: usize = 32 + BYTES_DO_TEXTO + 16;

/// O tamanho da decisão selada: 16 bytes de texto e a etiqueta.
pub const BYTES_DA_DECISAO: usize = 16 + 16;

const VERSAO: u8 = 1;
const ROTULO_DA_IDA: &[u8] = b"SEELE-ACEITE-v1 ida\0";
const ROTULO_DA_VOLTA: &[u8] = b"SEELE-ACEITE-v1 volta\0";

/// O que quem liga conta a quem recebe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PedidoDeAceite {
    /// O nome de quem liga, como ele se apresenta.
    pub quem_liga: String,
    /// O nome do amigo cujo PC vai repassar a ligação.
    pub quem_repassa: String,
}

/// O que quem recebe decidiu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decisao {
    /// Pode passar pela ponte.
    Aceito,
    /// Não pode: a ligação diz que não há caminho.
    Recusado,
}

impl Decisao {
    fn byte(self) -> u8 {
        match self {
            Self::Aceito => 1,
            Self::Recusado => 2,
        }
    }
}

/// O segredo da volta: sela e abre a [`Decisao`] daquele pedido, e nada mais.
#[derive(Clone, PartialEq, Eq)]
pub struct Volta([u8; 32]);

impl std::fmt::Debug for Volta {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Volta(…)")
    }
}

/// Por que um envelope não selou ou não abriu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ErroDoAceite {
    /// A chave da sala não é um ponto Ed25519 que sirva (não descomprime, ou
    /// é de ordem pequena), ou a troca deu o ponto neutro.
    #[error("a chave da sala não serve para selar")]
    Chave,
    /// Um nome vazio, longo demais, ou com caractere de controle.
    #[error("nome vazio, longo demais ou com caractere de controle")]
    Nome,
    /// O envelope (ou a decisão) não abriu, ou abriu fora da forma.
    #[error("o envelope não abriu")]
    Envelope,
}

/// Sela o pedido para a chave Ed25519 da sala (32 bytes, a que o código
/// confere). `efemera` são 32 bytes sorteados por quem chama, **um para cada
/// pedido**. Devolve o envelope e o segredo da volta.
///
/// # Errors
///
/// [`ErroDoAceite::Chave`] para uma chave que não serve;
/// [`ErroDoAceite::Nome`] para um nome fora de [`nome_serve`].
pub fn selar_pedido(
    chave_da_sala: &[u8; 32],
    efemera: [u8; 32],
    pedido: &PedidoDeAceite,
) -> Result<([u8; BYTES_DO_ENVELOPE], Volta), ErroDoAceite> {
    if !nome_serve(&pedido.quem_liga) || !nome_serve(&pedido.quem_repassa) {
        return Err(ErroDoAceite::Nome);
    }
    let destinataria = montgomery_da_chave(chave_da_sala)?;
    let publica = MontgomeryPoint::mul_base_clamped(efemera);
    let comum = destinataria.mul_clamped(efemera);
    let (ida, volta) = segredos(&comum, &publica, &destinataria)?;

    let mut texto = [0_u8; BYTES_DO_TEXTO];
    escrever_texto(&mut texto, pedido);
    let etiqueta = Aes256Gcm::new(&ida.into())
        .encrypt_in_place_detached(&[0_u8; 12].into(), ROTULO_DA_IDA, &mut texto)
        .map_err(|_| ErroDoAceite::Envelope)?;

    let mut envelope = [0_u8; BYTES_DO_ENVELOPE];
    let (cabeca, resto) = envelope.split_at_mut(32);
    let (corpo, fim) = resto.split_at_mut(BYTES_DO_TEXTO);
    cabeca.copy_from_slice(publica.as_bytes());
    corpo.copy_from_slice(&texto);
    fim.copy_from_slice(&etiqueta);
    Ok((envelope, Volta(volta)))
}

/// Abre um envelope com a semente da identidade da sala (os 32 bytes do
/// `identity.key`). Devolve o pedido e o segredo da volta.
///
/// # Errors
///
/// [`ErroDoAceite::Envelope`] para um envelope que não é para esta chave, foi
/// mexido, ou abre fora da forma; [`ErroDoAceite::Chave`] para uma chave
/// efêmera de ordem pequena.
pub fn abrir_pedido(
    semente_da_sala: &[u8; 32],
    envelope: &[u8; BYTES_DO_ENVELOPE],
) -> Result<(PedidoDeAceite, Volta), ErroDoAceite> {
    let escalar = escalar_da_semente(semente_da_sala);
    let destinataria = MontgomeryPoint::mul_base_clamped(escalar);
    let (cabeca, resto) = envelope.split_at(32);
    let (corpo, fim) = resto.split_at(BYTES_DO_TEXTO);
    let publica = MontgomeryPoint(cabeca.try_into().map_err(|_| ErroDoAceite::Envelope)?);
    let comum = publica.mul_clamped(escalar);
    let (ida, volta) = segredos(&comum, &publica, &destinataria)?;

    let mut texto: [u8; BYTES_DO_TEXTO] = corpo.try_into().map_err(|_| ErroDoAceite::Envelope)?;
    let etiqueta: [u8; 16] = fim.try_into().map_err(|_| ErroDoAceite::Envelope)?;
    Aes256Gcm::new(&ida.into())
        .decrypt_in_place_detached(
            &[0_u8; 12].into(),
            ROTULO_DA_IDA,
            &mut texto,
            &etiqueta.into(),
        )
        .map_err(|_| ErroDoAceite::Envelope)?;
    Ok((ler_texto(&texto)?, Volta(volta)))
}

/// Sela a decisão de quem recebe para quem pediu.
#[must_use]
pub fn selar_decisao(volta: &Volta, decisao: Decisao) -> [u8; BYTES_DA_DECISAO] {
    let mut texto = [0_u8; 16];
    texto[0] = VERSAO;
    texto[1] = decisao.byte();
    let etiqueta = Aes256Gcm::new(&volta.0.into())
        .encrypt_in_place_detached(&nonce_da_volta(decisao).into(), ROTULO_DA_VOLTA, &mut texto)
        // Com um buffer de 16 bytes o GCM não falha; a etiqueta zerada só não
        // abriria do outro lado.
        .unwrap_or_default();
    let mut selada = [0_u8; BYTES_DA_DECISAO];
    let (corpo, fim) = selada.split_at_mut(16);
    corpo.copy_from_slice(&texto);
    fim.copy_from_slice(&etiqueta);
    selada
}

/// Abre a decisão com o segredo da volta do pedido que quem liga selou.
///
/// # Errors
///
/// [`ErroDoAceite::Envelope`] para uma decisão que não é daquele pedido, foi
/// mexida, ou abre fora da forma.
pub fn abrir_decisao(
    volta: &Volta,
    selada: &[u8; BYTES_DA_DECISAO],
) -> Result<Decisao, ErroDoAceite> {
    let (corpo, fim) = selada.split_at(16);
    let etiqueta: [u8; 16] = fim.try_into().map_err(|_| ErroDoAceite::Envelope)?;
    for decisao in [Decisao::Aceito, Decisao::Recusado] {
        let mut texto: [u8; 16] = corpo.try_into().map_err(|_| ErroDoAceite::Envelope)?;
        let abriu = Aes256Gcm::new(&volta.0.into())
            .decrypt_in_place_detached(
                &nonce_da_volta(decisao).into(),
                ROTULO_DA_VOLTA,
                &mut texto,
                &etiqueta.into(),
            )
            .is_ok();
        let forma = texto[0] == VERSAO
            && texto[1] == decisao.byte()
            && texto.iter().skip(2).all(|byte| *byte == 0);
        if abriu && forma {
            return Ok(decisao);
        }
    }
    Err(ErroDoAceite::Envelope)
}

/// Se este texto pode ir como nome: não vazio, até [`LIMITE_DO_NOME`] bytes,
/// sem caractere de controle.
#[must_use]
pub fn nome_serve(nome: &str) -> bool {
    !nome.is_empty() && nome.len() <= LIMITE_DO_NOME && !nome.chars().any(char::is_control)
}

fn nonce_da_volta(decisao: Decisao) -> [u8; 12] {
    [decisao.byte(); 12]
}

pub(crate) fn montgomery_da_chave(chave: &[u8; 32]) -> Result<MontgomeryPoint, ErroDoAceite> {
    let ponto = CompressedEdwardsY(*chave)
        .decompress()
        .filter(|ponto| !ponto.is_small_order())
        .ok_or(ErroDoAceite::Chave)?;
    Ok(ponto.to_montgomery())
}

/// O escalar do Ed25519 (RFC 8032, 5.1.5): a metade baixa do SHA-512 da
/// semente. O `mul_clamped` faz o grampo.
pub(crate) fn escalar_da_semente(semente: &[u8; 32]) -> [u8; 32] {
    let resumo = Sha512::digest(semente);
    let mut escalar = [0_u8; 32];
    escalar.copy_from_slice(resumo.get(..32).unwrap_or(&[0; 32]));
    escalar
}

fn segredos(
    comum: &MontgomeryPoint,
    publica: &MontgomeryPoint,
    destinataria: &MontgomeryPoint,
) -> Result<([u8; 32], [u8; 32]), ErroDoAceite> {
    if comum.as_bytes().iter().all(|byte| *byte == 0) {
        return Err(ErroDoAceite::Chave);
    }
    let derivar = |rotulo: &[u8]| -> [u8; 32] {
        let mut resumo = Sha256::new();
        resumo.update(rotulo);
        resumo.update(comum.as_bytes());
        resumo.update(publica.as_bytes());
        resumo.update(destinataria.as_bytes());
        resumo.finalize().into()
    };
    Ok((derivar(ROTULO_DA_IDA), derivar(ROTULO_DA_VOLTA)))
}

fn escrever_texto(texto: &mut [u8; BYTES_DO_TEXTO], pedido: &PedidoDeAceite) {
    let mut posicao = 0;
    let mut por = |bytes: &[u8]| {
        for byte in bytes {
            if let Some(lugar) = texto.get_mut(posicao) {
                *lugar = *byte;
            }
            posicao += 1;
        }
    };
    por(&[VERSAO]);
    for nome in [&pedido.quem_liga, &pedido.quem_repassa] {
        // `nome_serve` já garantiu até 64 bytes: cabe num byte, e os dois
        // cabem nos 160.
        por(&[u8::try_from(nome.len()).unwrap_or(0)]);
        por(nome.as_bytes());
    }
}

fn ler_texto(texto: &[u8; BYTES_DO_TEXTO]) -> Result<PedidoDeAceite, ErroDoAceite> {
    let ruim = ErroDoAceite::Envelope;
    let (versao, mut resto) = texto.split_first().ok_or(ruim)?;
    if *versao != VERSAO {
        return Err(ruim);
    }
    let mut nomes = [String::new(), String::new()];
    for nome in &mut nomes {
        let (tamanho, depois) = resto.split_first().ok_or(ruim)?;
        let tamanho = usize::from(*tamanho);
        let bytes = depois.get(..tamanho).ok_or(ruim)?;
        let lido = std::str::from_utf8(bytes).map_err(|_| ruim)?;
        if !nome_serve(lido) {
            return Err(ruim);
        }
        *nome = lido.to_owned();
        resto = depois.get(tamanho..).ok_or(ruim)?;
    }
    if resto.iter().any(|byte| *byte != 0) {
        return Err(ruim);
    }
    let [quem_liga, quem_repassa] = nomes;
    Ok(PedidoDeAceite {
        quem_liga,
        quem_repassa,
    })
}

// ---------------------------------------------------------------------------
// O fio
// ---------------------------------------------------------------------------

/// O pedido de quem liga ao ponto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Consulta {
    /// A marca da escuta da sala ([`super::Marcas::da_sala`]).
    pub escuta: Marca,
    /// O envelope selado para a chave da sala.
    pub envelope: [u8; BYTES_DO_ENVELOPE],
}

/// A consulta que o ponto repassa à escuta da sala.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Consultado {
    /// A marca da escuta, para a sala conferir que é com ela.
    pub escuta: Marca,
    /// O número desta consulta, que volta no [`Decide`].
    pub id: [u8; BYTES_DO_ID],
    /// O envelope de quem liga, como chegou.
    pub envelope: [u8; BYTES_DO_ENVELOPE],
}

/// A resposta da sala a um [`Consultado`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decide {
    /// A marca da escuta do [`Consultado`].
    pub escuta: Marca,
    /// O `id` do [`Consultado`].
    pub id: [u8; BYTES_DO_ID],
    /// A decisão selada ([`selar_decisao`]).
    pub decisao: [u8; BYTES_DA_DECISAO],
}

/// A decisão que o ponto devolve a quem liga.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decidiu {
    /// A marca da escuta da consulta.
    pub escuta: Marca,
    /// A decisão selada, como a sala a mandou.
    pub decisao: [u8; BYTES_DA_DECISAO],
}

/// Os pedidos novos que chegam ao ponto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PedidoDoAceite {
    /// De quem liga.
    Consulta(Consulta),
    /// Da escuta da sala.
    Decide(Decide),
}

/// Monta um `CONSULTA`.
#[must_use]
pub fn consulta(pedido: &Consulta) -> Vec<u8> {
    use base64::Engine as _;
    encher2(format!(
        "{MAGIA3} CONSULTA {} {}",
        pedido.escuta,
        BASE64.encode(pedido.envelope)
    ))
}

/// Monta um `CONSULTADO`.
#[must_use]
pub fn consultado(repasse: &Consultado) -> Vec<u8> {
    use base64::Engine as _;
    encher2(format!(
        "{MAGIA3} CONSULTADO {} {} {}",
        repasse.escuta,
        BASE64.encode(repasse.id),
        BASE64.encode(repasse.envelope)
    ))
}

/// Monta um `DECIDE`.
#[must_use]
pub fn decide(resposta: &Decide) -> Vec<u8> {
    use base64::Engine as _;
    encher2(format!(
        "{MAGIA3} DECIDE {} {} {}",
        resposta.escuta,
        BASE64.encode(resposta.id),
        BASE64.encode(resposta.decisao)
    ))
}

/// Monta um `DECIDIU`.
#[must_use]
pub fn decidiu(resposta: &Decidiu) -> Vec<u8> {
    use base64::Engine as _;
    encher2(format!(
        "{MAGIA3} DECIDIU {} {}",
        resposta.escuta,
        BASE64.encode(resposta.decisao)
    ))
}

/// Lê um `CONSULTA` ou um `DECIDE`. `None` para o resto, e para marca que não
/// é de sala.
#[must_use]
pub fn analisar(datagrama: &[u8]) -> Option<PedidoDoAceite> {
    let (verbo, resto) = verbo3(datagrama)?;
    match verbo {
        "CONSULTA" => {
            let [escuta, envelope] = campos(resto)?;
            Some(PedidoDoAceite::Consulta(Consulta {
                escuta: marca_de_sala(escuta)?,
                envelope: ler_base64(envelope)?,
            }))
        }
        "DECIDE" => {
            let [escuta, id, decisao] = campos(resto)?;
            Some(PedidoDoAceite::Decide(Decide {
                escuta: marca_de_sala(escuta)?,
                id: ler_base64(id)?,
                decisao: ler_base64(decisao)?,
            }))
        }
        _ => None,
    }
}

/// Lê um `CONSULTADO` (a sala).
#[must_use]
pub fn ler_consultado(datagrama: &[u8]) -> Option<Consultado> {
    let (verbo, resto) = verbo3(datagrama)?;
    if verbo != "CONSULTADO" {
        return None;
    }
    let [escuta, id, envelope] = campos(resto)?;
    Some(Consultado {
        escuta: marca_de_sala(escuta)?,
        id: ler_base64(id)?,
        envelope: ler_base64(envelope)?,
    })
}

/// Lê um `DECIDIU` (quem liga).
#[must_use]
pub fn ler_decidiu(datagrama: &[u8]) -> Option<Decidiu> {
    let (verbo, resto) = verbo3(datagrama)?;
    if verbo != "DECIDIU" {
        return None;
    }
    let [escuta, decisao] = campos(resto)?;
    Some(Decidiu {
        escuta: marca_de_sala(escuta)?,
        decisao: ler_base64(decisao)?,
    })
}

fn marca_de_sala(texto: &str) -> Option<Marca> {
    Marca::nova(texto).filter(e_marca_de_sala)
}

#[cfg(test)]
mod testes {
    #![allow(
        clippy::expect_used,
        clippy::unwrap_used,
        clippy::indexing_slicing,
        reason = "num teste, o pânico é o relatório"
    )]

    use curve25519_dalek::edwards::EdwardsPoint;

    use super::super::{analisar3, ler_resposta3, LIMITE_DA_MARCA, TAMANHO3};
    use super::*;

    /// O vetor 1 do RFC 8032 (7.1): a semente e a chave pública Ed25519.
    const SEMENTE: [u8; 32] = [
        0x9d, 0x61, 0xb1, 0x9d, 0xef, 0xfd, 0x5a, 0x60, 0xba, 0x84, 0x4a, 0xf4, 0x92, 0xec, 0x2c,
        0xc4, 0x44, 0x49, 0xc5, 0x69, 0x7b, 0x32, 0x69, 0x19, 0x70, 0x3b, 0xac, 0x03, 0x1c, 0xae,
        0x7f, 0x60,
    ];
    const PUBLICA: [u8; 32] = [
        0xd7, 0x5a, 0x98, 0x01, 0x82, 0xb1, 0x0a, 0xb7, 0xd5, 0x4b, 0xfe, 0xd3, 0xc9, 0x64, 0x07,
        0x3a, 0x0e, 0xe1, 0x72, 0xf3, 0xda, 0xa6, 0x23, 0x25, 0xaf, 0x02, 0x1a, 0x68, 0xf7, 0x07,
        0x51, 0x1a,
    ];

    fn um_pedido() -> PedidoDeAceite {
        PedidoDeAceite {
            quem_liga: "Alexandre".to_owned(),
            quem_repassa: "Maria".to_owned(),
        }
    }

    fn publica_de(semente: &[u8; 32]) -> [u8; 32] {
        EdwardsPoint::mul_base_clamped(escalar_da_semente(semente))
            .compress()
            .to_bytes()
    }

    #[test]
    fn a_chave_publica_sai_da_semente_como_no_ed25519() {
        assert_eq!(publica_de(&SEMENTE), PUBLICA, "RFC 8032, vetor 1");
    }

    #[test]
    fn so_a_dona_da_chave_abre_e_a_decisao_volta_so_para_quem_pediu() {
        let (envelope, volta_de_quem_liga) =
            selar_pedido(&PUBLICA, [0x42; 32], &um_pedido()).unwrap();
        let (lido, volta_da_sala) = abrir_pedido(&SEMENTE, &envelope).unwrap();
        assert_eq!(lido, um_pedido());
        assert_eq!(volta_da_sala, volta_de_quem_liga);

        for decisao in [Decisao::Aceito, Decisao::Recusado] {
            let selada = selar_decisao(&volta_da_sala, decisao);
            assert_eq!(abrir_decisao(&volta_de_quem_liga, &selada), Ok(decisao));
        }

        // Outra semente não abre.
        assert_eq!(
            abrir_pedido(&[0x11; 32], &envelope),
            Err(ErroDoAceite::Envelope)
        );
        // A volta de outro pedido não abre esta decisão.
        let (_, outra_volta) = selar_pedido(&PUBLICA, [0x43; 32], &um_pedido()).unwrap();
        let selada = selar_decisao(&volta_da_sala, Decisao::Aceito);
        assert_eq!(
            abrir_decisao(&outra_volta, &selada),
            Err(ErroDoAceite::Envelope)
        );
    }

    #[test]
    fn um_byte_mexido_nao_abre() {
        let (envelope, volta) = selar_pedido(&PUBLICA, [0x42; 32], &um_pedido()).unwrap();
        for posicao in [0, 31, 32, 100, BYTES_DO_ENVELOPE - 1] {
            let mut mexido = envelope;
            mexido[posicao] ^= 1;
            assert!(abrir_pedido(&SEMENTE, &mexido).is_err(), "byte {posicao}");
        }
        let selada = selar_decisao(&volta, Decisao::Recusado);
        for posicao in [0, 15, 16, BYTES_DA_DECISAO - 1] {
            let mut mexida = selada;
            mexida[posicao] ^= 1;
            assert!(abrir_decisao(&volta, &mexida).is_err(), "byte {posicao}");
        }
    }

    #[test]
    fn o_tamanho_nao_conta_o_nome_nem_a_decisao() {
        let curto = selar_pedido(&PUBLICA, [1; 32], &um_pedido()).unwrap().0;
        let longo = selar_pedido(
            &PUBLICA,
            [1; 32],
            &PedidoDeAceite {
                quem_liga: "ç".repeat(LIMITE_DO_NOME / 2),
                quem_repassa: "M".repeat(LIMITE_DO_NOME),
            },
        )
        .unwrap()
        .0;
        assert_eq!(curto.len(), longo.len());
        let (_, volta) = selar_pedido(&PUBLICA, [1; 32], &um_pedido()).unwrap();
        let sim = selar_decisao(&volta, Decisao::Aceito);
        let nao = selar_decisao(&volta, Decisao::Recusado);
        assert_eq!(sim.len(), nao.len());
        assert_ne!(sim, nao);
    }

    #[test]
    fn nome_vazio_longo_ou_com_controle_nao_sela() {
        for ruim in ["", "a\nb", "\u{7}", &"x".repeat(LIMITE_DO_NOME + 1)] {
            let pedido = PedidoDeAceite {
                quem_liga: ruim.to_owned(),
                quem_repassa: "Maria".to_owned(),
            };
            assert_eq!(
                selar_pedido(&PUBLICA, [1; 32], &pedido).map(|_| ()),
                Err(ErroDoAceite::Nome),
                "{ruim:?}"
            );
        }
    }

    #[test]
    fn chave_que_nao_serve_nao_sela() {
        // O ponto neutro (ordem pequena) e um y que não descomprime.
        let mut neutro = [0_u8; 32];
        neutro[0] = 1;
        let mut nao_descomprime = [0_u8; 32];
        nao_descomprime[0] = 2;
        for chave in [neutro, nao_descomprime] {
            assert_eq!(
                selar_pedido(&chave, [1; 32], &um_pedido()).map(|_| ()),
                Err(ErroDoAceite::Chave)
            );
        }
        // Uma efêmera de ordem pequena no envelope dá o ponto neutro: recusa.
        let (mut envelope, _) = selar_pedido(&PUBLICA, [1; 32], &um_pedido()).unwrap();
        envelope[..32].copy_from_slice(&[0; 32]);
        assert_eq!(
            abrir_pedido(&SEMENTE, &envelope).map(|_| ()),
            Err(ErroDoAceite::Chave)
        );
    }

    #[test]
    fn o_fio_volta_igual_tem_o_tamanho_fixo_e_o_ponto_antigo_cala() {
        let escuta = Marca::nova("pCSM7NBFRCAYQEV4e").unwrap();
        let envelope = [0xCD; BYTES_DO_ENVELOPE];
        let pedido = Consulta {
            escuta: escuta.clone(),
            envelope,
        };
        let resposta = Decide {
            escuta: escuta.clone(),
            id: [0x0F; BYTES_DO_ID],
            decisao: [0x3C; BYTES_DA_DECISAO],
        };
        for (datagrama, esperado) in [
            (consulta(&pedido), PedidoDoAceite::Consulta(pedido.clone())),
            (decide(&resposta), PedidoDoAceite::Decide(resposta.clone())),
        ] {
            assert_eq!(datagrama.len(), TAMANHO3);
            assert_eq!(analisar(&datagrama), Some(esperado));
            assert_eq!(analisar3(&datagrama), None, "o ponto de antes cala");
        }
        let repasse = Consultado {
            escuta: escuta.clone(),
            id: [0x0F; BYTES_DO_ID],
            envelope,
        };
        let volta = Decidiu {
            escuta,
            decisao: [0x3C; BYTES_DA_DECISAO],
        };
        let datagrama = consultado(&repasse);
        assert_eq!(datagrama.len(), TAMANHO3);
        assert_eq!(ler_consultado(&datagrama), Some(repasse));
        assert_eq!(ler_resposta3(&datagrama), None, "o app de antes cala");
        let datagrama = decidiu(&volta);
        assert_eq!(datagrama.len(), TAMANHO3);
        assert_eq!(ler_decidiu(&datagrama), Some(volta));
        assert_eq!(ler_resposta3(&datagrama), None);
    }

    #[test]
    fn o_maior_consultado_cabe() {
        let escuta = Marca::nova(&format!("p{}", "e".repeat(LIMITE_DA_MARCA - 1))).unwrap();
        let repasse = Consultado {
            escuta,
            id: [0xFF; BYTES_DO_ID],
            envelope: [0xFF; BYTES_DO_ENVELOPE],
        };
        let datagrama = consultado(&repasse);
        assert_eq!(
            ler_consultado(&datagrama),
            Some(repasse),
            "não pode truncar"
        );
    }

    #[test]
    fn so_marca_de_sala_consulta() {
        let servidor = Marca::nova("3cbcfb0212da738fe").unwrap();
        let datagrama = consulta(&Consulta {
            escuta: servidor,
            envelope: [0; BYTES_DO_ENVELOPE],
        });
        assert_eq!(analisar(&datagrama), None);
    }
}
