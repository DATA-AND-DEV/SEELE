//! **A ponte de um amigo, no fio** (desenho de alcance, §3): o que quem liga
//! pergunta ao app de um amigo que deixa o PC servir de repasse, e o que ele
//! responde.
//!
//! O nome no código é «repasse de amigo»: «ponte» já é a ponte FFI/Tauri.
//!
//! # Onde viaja
//!
//! **Direto, de quem liga ao socket da sala pessoal do amigo**, nunca pelo
//! ponto de encontro: a ponte é, por definição, alcançável de fora (porta no
//! roteador, IPv6 global ou IP público), e quem liga a achou pelo código como
//! acha qualquer sala (o `QUEM3`). Começa por [`MAGIA`] (primeiro byte `S`,
//! 83): o socket do enlace, que separa pelo primeiro byte (RFC 7983), o põe na
//! fila de texto do ENC, ao lado dos datagramas do ponto, e o servidor da sala
//! o entrega a quem atende.
//!
//! # As duas perguntas
//!
//! - [`Pergunta::PodeServir`]: «você pode servir agora?», **sem dizer o
//!   destino**. A resposta é [`Resposta::Sirvo`] ou [`Resposta::AgoraNao`]. É
//!   com ela que quem liga mede o atraso (a de menor atraso vence).
//! - [`Pergunta::CredencialPara`]: depois do aceite de quem recebe, e só então,
//!   «a credencial para este destino». A resposta é [`Resposta::Credencial`]:
//!   o endereço do TURN embutido (o `seele-repasse`), o usuário e a senha
//!   curtos, emitidos para **o par** (o IP de quem pediu, como a ponte o vê, e
//!   o IP do destino), ou [`Resposta::AgoraNao`].
//!
//! **Quem não é amigo da ponte não recebe resposta nenhuma**: nem «agora não»
//! (quem atende decide, este módulo só monta e abre).
//!
//! # O envelope, e quem prova o quê
//!
//! O pedido vai **selado para a chave do código do amigo**, com a mesma
//! selagem do aceite ([`crate::encontro::aceite`]: Ed25519 → X25519, chave
//! efêmera por pedido, AES-256-GCM), com rótulos próprios. Dentro dele, quem
//! pede põe a **chave pública dele e uma assinatura Ed25519** sobre
//! [`crate::assinatura::pedido_de_repasse`] — que amarra a chave efêmera, a
//! chave do amigo, a pergunta e o instante. A ponte confere a assinatura e
//! procura o código daquela chave entre os AMIGOS dela.
//!
//! A resposta volta selada com o **segredo da volta** daquele pedido, que só
//! quem selou e a dona da chave do amigo têm: uma resposta que abre é **da
//! ponte de verdade** (a mesma conferência pela chave do código de uma
//! ligação, sem ligação nenhuma). O nonce da resposta vai junto e é sorteado
//! por quem responde: um pedido repetido (UDP perde pacote) ganha resposta nova
//! sem repetir o nonce sob a mesma chave.
//!
//! # Tamanhos
//!
//! O pedido tem sempre [`TAMANHO_DO_PEDIDO`] bytes e a resposta sempre
//! [`TAMANHO_DA_RESPOSTA`], menor: **nada amplifica**, e o tamanho não conta
//! qual foi a pergunta nem a resposta.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use aes_gcm::aead::AeadInPlace as _;
use aes_gcm::{Aes256Gcm, KeyInit as _};
use curve25519_dalek::montgomery::MontgomeryPoint;
use sha2::{Digest as _, Sha256};

use crate::encontro::aceite::{escalar_da_semente, montgomery_da_chave};

/// O começo de todo datagrama deste fio. 16 bytes, texto: cai na fila do ENC
/// do socket do enlace, e nenhum ponto de encontro o confunde com um verbo
/// dele (os dele começam por `SEELE-ENC/`).
pub const MAGIA: &[u8; 16] = b"SEELE-REPASSE/1 ";

/// O texto selado do pedido, sempre deste tamanho.
pub const BYTES_DO_TEXTO_DO_PEDIDO: usize = 176;

/// O tamanho do pedido: a magia, a chave efêmera, o texto e a etiqueta.
pub const TAMANHO_DO_PEDIDO: usize = MAGIA.len() + 32 + BYTES_DO_TEXTO_DO_PEDIDO + 16;

/// O texto selado da resposta, sempre deste tamanho.
pub const BYTES_DO_TEXTO_DA_RESPOSTA: usize = 160;

/// O tamanho da resposta: a magia, o nonce, o texto e a etiqueta. Menor que o
/// pedido (preso em teste).
pub const TAMANHO_DA_RESPOSTA: usize = MAGIA.len() + 12 + BYTES_DO_TEXTO_DA_RESPOSTA + 16;

/// O maior usuário, e a maior senha, que cabem numa credencial.
pub const LIMITE_DA_CREDENCIAL: usize = 64;

/// Quanto um pedido pode estar longe do relógio de quem atende, para os dois
/// lados: um pedido velho repetido por um terceiro não abre conversa nova.
pub const TOLERANCIA_DO_INSTANTE_MS: u64 = 120_000;

const VERSAO: u8 = 1;
const ROTULO_DA_IDA: &[u8] = b"SEELE-REPASSE/1 ida\0";
const ROTULO_DA_VOLTA: &[u8] = b"SEELE-REPASSE/1 volta\0";

/// O que quem liga pergunta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pergunta {
    /// «Você pode servir agora?», sem destino.
    PodeServir,
    /// «A credencial para este destino»: o IP de quem recebe a ligação.
    CredencialPara(IpAddr),
}

impl Pergunta {
    fn tipo(self) -> u8 {
        match self {
            Self::PodeServir => 1,
            Self::CredencialPara(_) => 2,
        }
    }

    fn destino(self) -> Option<IpAddr> {
        match self {
            Self::PodeServir => None,
            Self::CredencialPara(ip) => Some(ip),
        }
    }
}

/// Por que a ponte não serve agora. Vai ao registro de quem liga e à frase.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgoraNao {
    /// A opção «deixar meus amigos usarem este PC como ponte» está desligada.
    Desligada,
    /// O teto do mês chegou.
    NoTeto,
    /// A rede deste PC é móvel ou medida (ou não se sabe).
    RedeMedida,
    /// Este PC não é alcançável de fora agora.
    SemCaminho,
    /// O repasse não subiu, ou está cheio de alocações.
    Ocupada,
}

impl AgoraNao {
    fn byte(self) -> u8 {
        match self {
            Self::Desligada => 1,
            Self::NoTeto => 2,
            Self::RedeMedida => 3,
            Self::SemCaminho => 4,
            Self::Ocupada => 5,
        }
    }

    fn de(byte: u8) -> Option<Self> {
        Some(match byte {
            1 => Self::Desligada,
            2 => Self::NoTeto,
            3 => Self::RedeMedida,
            4 => Self::SemCaminho,
            5 => Self::Ocupada,
            _ => return None,
        })
    }
}

/// A credencial curta do TURN embutido do amigo, para um par.
#[derive(Clone, PartialEq, Eq)]
pub struct CredencialDoRepasse {
    /// Onde o TURN embutido escuta.
    pub endereco: SocketAddr,
    /// O usuário (até [`LIMITE_DA_CREDENCIAL`] bytes).
    pub usuario: String,
    /// A senha (até [`LIMITE_DA_CREDENCIAL`] bytes).
    pub senha: String,
    /// Por quantos segundos ela vale.
    pub validade_s: u32,
}

impl std::fmt::Debug for CredencialDoRepasse {
    /// Sem a senha.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CredencialDoRepasse")
            .field("endereco", &self.endereco)
            .field("validade_s", &self.validade_s)
            .finish_non_exhaustive()
    }
}

/// O que a ponte responde.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resposta {
    /// Pode servir agora.
    Sirvo,
    /// Não pode agora, e por quê.
    AgoraNao(AgoraNao),
    /// A credencial para o par pedido.
    Credencial(CredencialDoRepasse),
}

/// Um pedido aberto pela ponte. **A assinatura ainda não foi conferida**: quem
/// atende confere [`PedidoAberto::assinatura`] contra
/// [`PedidoAberto::quem_pede`] sobre [`PedidoAberto::mensagem_assinada`] antes
/// de olhar a pergunta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PedidoAberto {
    /// A pergunta.
    pub pergunta: Pergunta,
    /// A chave Ed25519 de quem pede.
    pub quem_pede: [u8; 32],
    /// O instante do pedido, em ms Unix, como quem pede o diz.
    pub instante_ms: u64,
    /// A assinatura de quem pede.
    pub assinatura: [u8; 64],
    /// O que a assinatura cobre ([`crate::assinatura::pedido_de_repasse`]).
    pub mensagem_assinada: Vec<u8>,
    /// O segredo da volta, para selar a resposta.
    pub volta: VoltaDoRepasse,
}

/// O segredo da volta de um pedido: sela e abre a [`Resposta`] dele.
#[derive(Clone, PartialEq, Eq)]
pub struct VoltaDoRepasse([u8; 32]);

impl std::fmt::Debug for VoltaDoRepasse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("VoltaDoRepasse(…)")
    }
}

/// Por que um pedido ou uma resposta não selou ou não abriu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ErroDoRepasse {
    /// A chave do amigo não é um ponto Ed25519 que sirva.
    #[error("a chave do amigo não serve para selar")]
    Chave,
    /// Não é um datagrama deste fio, ou não abriu, ou abriu fora da forma.
    #[error("o datagrama não abriu")]
    Envelope,
    /// Uma credencial que não cabe (usuário ou senha longos demais, vazios).
    #[error("a credencial não cabe")]
    Credencial,
}

/// Se o datagrama é deste fio (só olha a magia e o tamanho de um pedido).
#[must_use]
pub fn e_pedido(datagrama: &[u8]) -> bool {
    datagrama.len() == TAMANHO_DO_PEDIDO && datagrama.starts_with(MAGIA)
}

/// O que a chave de quem pede assina, dado o que vai no envelope: a mensagem
/// de [`crate::assinatura::pedido_de_repasse`] para esta pergunta.
#[must_use]
pub fn mensagem_do_pedido(
    efemera_publica: &[u8; 32],
    chave_do_amigo: &[u8; 32],
    pergunta: Pergunta,
    instante_ms: u64,
) -> Vec<u8> {
    crate::assinatura::pedido_de_repasse(
        efemera_publica,
        chave_do_amigo,
        pergunta.tipo(),
        &ip_em_bytes(pergunta.destino()),
        instante_ms,
    )
}

/// A chave X25519 pública de uma efêmera: o que vai na frente do pedido e o
/// que a assinatura de quem pede amarra.
#[must_use]
pub fn publica_da_efemera(efemera: [u8; 32]) -> [u8; 32] {
    MontgomeryPoint::mul_base_clamped(efemera).to_bytes()
}

/// Sela um pedido para a chave Ed25519 do amigo (a que o código dele
/// confere). `efemera` são 32 bytes sorteados, **um para cada pedido**, e
/// `assinar` assina a mensagem ([`mensagem_do_pedido`]) com a chave de quem
/// pede.
///
/// # Errors
///
/// [`ErroDoRepasse::Chave`] para uma chave que não serve.
pub fn selar_pedido(
    chave_do_amigo: &[u8; 32],
    efemera: [u8; 32],
    quem_pede: &[u8; 32],
    pergunta: Pergunta,
    instante_ms: u64,
    assinar: impl FnOnce(&[u8]) -> [u8; 64],
) -> Result<([u8; TAMANHO_DO_PEDIDO], VoltaDoRepasse), ErroDoRepasse> {
    let destinataria = montgomery_da_chave(chave_do_amigo).map_err(|_| ErroDoRepasse::Chave)?;
    let publica = MontgomeryPoint::mul_base_clamped(efemera);
    let comum = destinataria.mul_clamped(efemera);
    let (ida, volta) = segredos(&comum, &publica, &destinataria)?;
    let assinatura = assinar(&mensagem_do_pedido(
        publica.as_bytes(),
        chave_do_amigo,
        pergunta,
        instante_ms,
    ));

    let mut texto = [0_u8; BYTES_DO_TEXTO_DO_PEDIDO];
    let mut escrita = Escrita::nova(&mut texto);
    escrita.por(&[VERSAO, pergunta.tipo()]);
    escrita.por(quem_pede);
    escrita.por(&assinatura);
    escrita.por(&instante_ms.to_be_bytes());
    escrita.por(&ip_em_bytes(pergunta.destino()));

    let etiqueta = Aes256Gcm::new(&ida.into())
        .encrypt_in_place_detached(&[0_u8; 12].into(), ROTULO_DA_IDA, &mut texto)
        .map_err(|_| ErroDoRepasse::Envelope)?;

    let mut pedido = [0_u8; TAMANHO_DO_PEDIDO];
    let mut saida = Escrita::nova(&mut pedido);
    saida.por(MAGIA);
    saida.por(publica.as_bytes());
    saida.por(&texto);
    saida.por(&etiqueta);
    Ok((pedido, VoltaDoRepasse(volta)))
}

/// Abre um pedido com a semente da identidade da ponte (os 32 bytes do
/// `identity.key`). **Não confere a assinatura** ([`PedidoAberto`]).
///
/// # Errors
///
/// [`ErroDoRepasse::Envelope`] para o que não é um pedido para esta chave,
/// foi mexido, ou abre fora da forma; [`ErroDoRepasse::Chave`] para uma chave
/// efêmera de ordem pequena.
pub fn abrir_pedido(
    semente_da_ponte: &[u8; 32],
    datagrama: &[u8],
) -> Result<PedidoAberto, ErroDoRepasse> {
    let ruim = ErroDoRepasse::Envelope;
    if !e_pedido(datagrama) {
        return Err(ruim);
    }
    let escalar = escalar_da_semente(semente_da_ponte);
    let destinataria = MontgomeryPoint::mul_base_clamped(escalar);
    let resto = datagrama.get(MAGIA.len()..).ok_or(ruim)?;
    let (cabeca, resto) = resto.split_at_checked(32).ok_or(ruim)?;
    let (corpo, fim) = resto
        .split_at_checked(BYTES_DO_TEXTO_DO_PEDIDO)
        .ok_or(ruim)?;
    let publica = MontgomeryPoint(cabeca.try_into().map_err(|_| ruim)?);
    let comum = publica.mul_clamped(escalar);
    let (ida, volta) = segredos(&comum, &publica, &destinataria)?;

    let mut texto: [u8; BYTES_DO_TEXTO_DO_PEDIDO] = corpo.try_into().map_err(|_| ruim)?;
    let etiqueta: [u8; 16] = fim.try_into().map_err(|_| ruim)?;
    Aes256Gcm::new(&ida.into())
        .decrypt_in_place_detached(
            &[0_u8; 12].into(),
            ROTULO_DA_IDA,
            &mut texto,
            &etiqueta.into(),
        )
        .map_err(|_| ruim)?;

    let mut leitura = Leitura::nova(&texto);
    let [versao, tipo] = leitura.bytes::<2>().ok_or(ruim)?;
    if versao != VERSAO {
        return Err(ruim);
    }
    let quem_pede = leitura.bytes::<32>().ok_or(ruim)?;
    let assinatura = leitura.bytes::<64>().ok_or(ruim)?;
    let instante_ms = u64::from_be_bytes(leitura.bytes::<8>().ok_or(ruim)?);
    let destino = ip_de_bytes(&leitura.bytes::<17>().ok_or(ruim)?).map_err(|()| ruim)?;
    if !leitura.so_zeros() {
        return Err(ruim);
    }
    let pergunta = match (tipo, destino) {
        (1, None) => Pergunta::PodeServir,
        (2, Some(ip)) => Pergunta::CredencialPara(ip),
        _ => return Err(ruim),
    };
    let chave_do_amigo = chave_publica_da_semente(semente_da_ponte);
    let mensagem_assinada =
        mensagem_do_pedido(publica.as_bytes(), &chave_do_amigo, pergunta, instante_ms);
    Ok(PedidoAberto {
        pergunta,
        quem_pede,
        instante_ms,
        assinatura,
        mensagem_assinada,
        volta: VoltaDoRepasse(volta),
    })
}

/// Sela a resposta de um pedido. `nonce` são 12 bytes sorteados por quem
/// responde, a cada resposta.
///
/// # Errors
///
/// [`ErroDoRepasse::Credencial`] para uma credencial que não cabe.
pub fn selar_resposta(
    volta: &VoltaDoRepasse,
    nonce: [u8; 12],
    resposta: &Resposta,
) -> Result<[u8; TAMANHO_DA_RESPOSTA], ErroDoRepasse> {
    let mut texto = [0_u8; BYTES_DO_TEXTO_DA_RESPOSTA];
    let mut escrita = Escrita::nova(&mut texto);
    match resposta {
        Resposta::Sirvo => escrita.por(&[VERSAO, 1]),
        Resposta::AgoraNao(motivo) => escrita.por(&[VERSAO, 2, motivo.byte()]),
        Resposta::Credencial(credencial) => {
            let cabe = |texto: &str| {
                !texto.is_empty()
                    && texto.len() <= LIMITE_DA_CREDENCIAL
                    && !texto.chars().any(char::is_control)
            };
            if !cabe(&credencial.usuario) || !cabe(&credencial.senha) {
                return Err(ErroDoRepasse::Credencial);
            }
            escrita.por(&[VERSAO, 3]);
            escrita.por(&ip_em_bytes(Some(credencial.endereco.ip())));
            escrita.por(&credencial.endereco.port().to_be_bytes());
            for campo in [&credencial.usuario, &credencial.senha] {
                escrita.por(&[u8::try_from(campo.len()).map_err(|_| ErroDoRepasse::Credencial)?]);
                escrita.por(campo.as_bytes());
            }
            escrita.por(&credencial.validade_s.to_be_bytes());
        }
    }
    let etiqueta = Aes256Gcm::new(&volta.0.into())
        .encrypt_in_place_detached(&nonce.into(), ROTULO_DA_VOLTA, &mut texto)
        .map_err(|_| ErroDoRepasse::Envelope)?;
    let mut selada = [0_u8; TAMANHO_DA_RESPOSTA];
    let mut saida = Escrita::nova(&mut selada);
    saida.por(MAGIA);
    saida.por(&nonce);
    saida.por(&texto);
    saida.por(&etiqueta);
    Ok(selada)
}

/// Abre a resposta com o segredo da volta do pedido que quem liga selou.
///
/// # Errors
///
/// [`ErroDoRepasse::Envelope`] para o que não é a resposta daquele pedido,
/// foi mexido, ou abre fora da forma.
pub fn abrir_resposta(volta: &VoltaDoRepasse, datagrama: &[u8]) -> Result<Resposta, ErroDoRepasse> {
    let ruim = ErroDoRepasse::Envelope;
    if datagrama.len() != TAMANHO_DA_RESPOSTA || !datagrama.starts_with(MAGIA) {
        return Err(ruim);
    }
    let resto = datagrama.get(MAGIA.len()..).ok_or(ruim)?;
    let (nonce, resto) = resto.split_at_checked(12).ok_or(ruim)?;
    let (corpo, fim) = resto
        .split_at_checked(BYTES_DO_TEXTO_DA_RESPOSTA)
        .ok_or(ruim)?;
    let nonce: [u8; 12] = nonce.try_into().map_err(|_| ruim)?;
    let mut texto: [u8; BYTES_DO_TEXTO_DA_RESPOSTA] = corpo.try_into().map_err(|_| ruim)?;
    let etiqueta: [u8; 16] = fim.try_into().map_err(|_| ruim)?;
    Aes256Gcm::new(&volta.0.into())
        .decrypt_in_place_detached(&nonce.into(), ROTULO_DA_VOLTA, &mut texto, &etiqueta.into())
        .map_err(|_| ruim)?;

    let mut leitura = Leitura::nova(&texto);
    let [versao, tipo] = leitura.bytes::<2>().ok_or(ruim)?;
    if versao != VERSAO {
        return Err(ruim);
    }
    let resposta = match tipo {
        1 => Resposta::Sirvo,
        2 => Resposta::AgoraNao(AgoraNao::de(leitura.bytes::<1>().ok_or(ruim)?[0]).ok_or(ruim)?),
        3 => {
            let ip = ip_de_bytes(&leitura.bytes::<17>().ok_or(ruim)?)
                .ok()
                .flatten()
                .ok_or(ruim)?;
            let porta = u16::from_be_bytes(leitura.bytes::<2>().ok_or(ruim)?);
            let mut campos = [String::new(), String::new()];
            for campo in &mut campos {
                let [tamanho] = leitura.bytes::<1>().ok_or(ruim)?;
                let bytes = leitura.fatia(usize::from(tamanho)).ok_or(ruim)?;
                let lido = std::str::from_utf8(bytes).map_err(|_| ruim)?;
                if lido.is_empty()
                    || lido.len() > LIMITE_DA_CREDENCIAL
                    || lido.chars().any(char::is_control)
                {
                    return Err(ruim);
                }
                lido.clone_into(campo);
            }
            let validade_s = u32::from_be_bytes(leitura.bytes::<4>().ok_or(ruim)?);
            let [usuario, senha] = campos;
            Resposta::Credencial(CredencialDoRepasse {
                endereco: SocketAddr::new(ip, porta),
                usuario,
                senha,
                validade_s,
            })
        }
        _ => return Err(ruim),
    };
    if !leitura.so_zeros() {
        return Err(ruim);
    }
    Ok(resposta)
}

/// A chave pública Ed25519 de uma semente (RFC 8032, 5.1.5).
#[must_use]
pub fn chave_publica_da_semente(semente: &[u8; 32]) -> [u8; 32] {
    curve25519_dalek::edwards::EdwardsPoint::mul_base_clamped(escalar_da_semente(semente))
        .compress()
        .to_bytes()
}

fn segredos(
    comum: &MontgomeryPoint,
    publica: &MontgomeryPoint,
    destinataria: &MontgomeryPoint,
) -> Result<([u8; 32], [u8; 32]), ErroDoRepasse> {
    if comum.as_bytes().iter().all(|byte| *byte == 0) {
        return Err(ErroDoRepasse::Chave);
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

/// Um IP (ou nenhum) em 17 bytes: a família (`0` nenhum, `4`, `6`) e o IP,
/// encostado à esquerda, com zeros.
fn ip_em_bytes(ip: Option<IpAddr>) -> [u8; 17] {
    let mut bytes = [0_u8; 17];
    match ip.map(|ip| ip.to_canonical()) {
        None => {}
        Some(IpAddr::V4(quatro)) => {
            bytes[0] = 4;
            bytes[1..5].copy_from_slice(&quatro.octets());
        }
        Some(IpAddr::V6(seis)) => {
            bytes[0] = 6;
            bytes[1..].copy_from_slice(&seis.octets());
        }
    }
    bytes
}

/// O contrário de [`ip_em_bytes`], na forma canônica: `Err` fora dela.
fn ip_de_bytes(bytes: &[u8; 17]) -> Result<Option<IpAddr>, ()> {
    let (familia, resto) = bytes.split_first().ok_or(())?;
    match familia {
        0 if resto.iter().all(|byte| *byte == 0) => Ok(None),
        4 if resto
            .get(4..)
            .is_some_and(|zeros| zeros.iter().all(|b| *b == 0)) =>
        {
            let octetos: [u8; 4] = resto.get(..4).ok_or(())?.try_into().map_err(|_| ())?;
            Ok(Some(IpAddr::V4(Ipv4Addr::from(octetos))))
        }
        6 => {
            let octetos: [u8; 16] = resto.try_into().map_err(|_| ())?;
            let ip = Ipv6Addr::from(octetos);
            // Um IPv4 mapeado vai como `4`: uma escrita só.
            if ip.to_ipv4_mapped().is_some() {
                return Err(());
            }
            Ok(Some(IpAddr::V6(ip)))
        }
        _ => Err(()),
    }
}

struct Escrita<'a> {
    destino: &'a mut [u8],
    posicao: usize,
}

impl<'a> Escrita<'a> {
    fn nova(destino: &'a mut [u8]) -> Self {
        Self {
            destino,
            posicao: 0,
        }
    }

    /// Escreve o que couber: os tamanhos são fixos e presos em teste.
    fn por(&mut self, bytes: &[u8]) {
        for byte in bytes {
            if let Some(lugar) = self.destino.get_mut(self.posicao) {
                *lugar = *byte;
            }
            self.posicao += 1;
        }
    }
}

struct Leitura<'a> {
    bytes: &'a [u8],
}

impl<'a> Leitura<'a> {
    fn nova(bytes: &'a [u8]) -> Self {
        Self { bytes }
    }

    fn fatia(&mut self, tamanho: usize) -> Option<&'a [u8]> {
        let (lida, resto) = self.bytes.split_at_checked(tamanho)?;
        self.bytes = resto;
        Some(lida)
    }

    fn bytes<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.fatia(N)?.try_into().ok()
    }

    fn so_zeros(&self) -> bool {
        self.bytes.iter().all(|byte| *byte == 0)
    }
}

#[cfg(test)]
mod testes {
    #![allow(
        clippy::expect_used,
        clippy::unwrap_used,
        clippy::indexing_slicing,
        reason = "num teste, o pânico é o relatório"
    )]

    use super::*;

    /// O vetor 1 do RFC 8032 (7.1): a semente e a chave pública Ed25519.
    const SEMENTE: [u8; 32] = [
        0x9d, 0x61, 0xb1, 0x9d, 0xef, 0xfd, 0x5a, 0x60, 0xba, 0x84, 0x4a, 0xf4, 0x92, 0xec, 0x2c,
        0xc4, 0x44, 0x49, 0xc5, 0x69, 0x7b, 0x32, 0x69, 0x19, 0x70, 0x3b, 0xac, 0x03, 0x1c, 0xae,
        0x7f, 0x60,
    ];

    const QUEM_PEDE: [u8; 32] = [7; 32];

    fn amigo() -> [u8; 32] {
        chave_publica_da_semente(&SEMENTE)
    }

    fn selar(pergunta: Pergunta, efemera: u8) -> ([u8; TAMANHO_DO_PEDIDO], VoltaDoRepasse) {
        selar_pedido(
            &amigo(),
            [efemera; 32],
            &QUEM_PEDE,
            pergunta,
            1_796_000_000_000,
            |mensagem| {
                // Uma «assinatura» de teste que depende da mensagem: o
                // conferir de verdade é de quem atende (ed25519 no núcleo).
                let resumo: [u8; 32] = Sha256::digest(mensagem).into();
                let mut assinatura = [0; 64];
                assinatura[..32].copy_from_slice(&resumo);
                assinatura
            },
        )
        .unwrap()
    }

    #[test]
    fn a_resposta_nunca_e_maior_que_o_pedido() {
        const { assert!(TAMANHO_DA_RESPOSTA < TAMANHO_DO_PEDIDO) };
        // O texto do pedido cabe: versão, tipo, chave, assinatura, instante, IP.
        const { assert!(2 + 32 + 64 + 8 + 17 <= BYTES_DO_TEXTO_DO_PEDIDO) };
        // A maior credencial cabe na resposta.
        const { assert!(2 + 17 + 2 + 2 * (1 + LIMITE_DA_CREDENCIAL) + 4 <= BYTES_DO_TEXTO_DA_RESPOSTA) };
    }

    #[test]
    fn a_ponte_abre_o_pedido_e_ve_quem_pede_e_a_pergunta() {
        let destino: IpAddr = "203.0.113.9".parse().unwrap();
        for pergunta in [Pergunta::PodeServir, Pergunta::CredencialPara(destino)] {
            let (pedido, volta) = selar(pergunta, 0x42);
            assert!(e_pedido(&pedido));
            assert!(pedido.starts_with(b"S"), "cai na fila de texto do enlace");
            let aberto = abrir_pedido(&SEMENTE, &pedido).unwrap();
            assert_eq!(aberto.pergunta, pergunta);
            assert_eq!(aberto.quem_pede, QUEM_PEDE);
            assert_eq!(aberto.instante_ms, 1_796_000_000_000);
            assert_eq!(aberto.volta, volta);
            // A mensagem assinada é a que quem pede assinou.
            let resumo: [u8; 32] = Sha256::digest(&aberto.mensagem_assinada).into();
            assert_eq!(aberto.assinatura[..32], resumo);
        }
    }

    #[test]
    fn a_mensagem_assinada_amarra_a_efemera_a_ponte_a_pergunta_e_o_instante() {
        let e = publica_da_efemera([1; 32]);
        let base = mensagem_do_pedido(&e, &amigo(), Pergunta::PodeServir, 5);
        let ip: IpAddr = "198.51.100.1".parse().unwrap();
        for outra in [
            mensagem_do_pedido(
                &publica_da_efemera([2; 32]),
                &amigo(),
                Pergunta::PodeServir,
                5,
            ),
            mensagem_do_pedido(&e, &[9; 32], Pergunta::PodeServir, 5),
            mensagem_do_pedido(&e, &amigo(), Pergunta::CredencialPara(ip), 5),
            mensagem_do_pedido(&e, &amigo(), Pergunta::PodeServir, 6),
        ] {
            assert_ne!(base, outra);
        }
        assert!(base.starts_with(crate::assinatura::ROTULO_PEDIDO_DE_REPASSE));
    }

    #[test]
    fn outra_semente_nao_abre_e_um_byte_mexido_nao_abre() {
        let (pedido, _) = selar(Pergunta::PodeServir, 0x42);
        assert_eq!(
            abrir_pedido(&[0x11; 32], &pedido),
            Err(ErroDoRepasse::Envelope)
        );
        for posicao in [16, 47, 48, 100, TAMANHO_DO_PEDIDO - 1] {
            let mut mexido = pedido;
            mexido[posicao] ^= 1;
            assert!(abrir_pedido(&SEMENTE, &mexido).is_err(), "byte {posicao}");
        }
        assert!(abrir_pedido(&SEMENTE, &pedido[..TAMANHO_DO_PEDIDO - 1]).is_err());
    }

    #[test]
    fn so_quem_pediu_abre_a_resposta_e_cada_uma_volta_inteira() {
        let (pedido, volta_de_quem_pede) = selar(Pergunta::CredencialPara([1; 4].into()), 0x42);
        let aberto = abrir_pedido(&SEMENTE, &pedido).unwrap();
        let credencial = CredencialDoRepasse {
            endereco: "[2001:db8::1]:3478".parse().unwrap(),
            usuario: "u".repeat(LIMITE_DA_CREDENCIAL),
            senha: "segredo".to_owned(),
            validade_s: 7200,
        };
        for resposta in [
            Resposta::Sirvo,
            Resposta::AgoraNao(AgoraNao::Desligada),
            Resposta::AgoraNao(AgoraNao::NoTeto),
            Resposta::AgoraNao(AgoraNao::RedeMedida),
            Resposta::AgoraNao(AgoraNao::SemCaminho),
            Resposta::AgoraNao(AgoraNao::Ocupada),
            Resposta::Credencial(credencial.clone()),
            Resposta::Credencial(CredencialDoRepasse {
                endereco: "192.0.2.7:50000".parse().unwrap(),
                ..credencial.clone()
            }),
        ] {
            let selada = selar_resposta(&aberto.volta, [3; 12], &resposta).unwrap();
            assert_eq!(selada.len(), TAMANHO_DA_RESPOSTA);
            assert_eq!(abrir_resposta(&volta_de_quem_pede, &selada), Ok(resposta));
        }
        // A volta de outro pedido não abre.
        let (_, outra) = selar(Pergunta::PodeServir, 0x43);
        let selada = selar_resposta(&aberto.volta, [3; 12], &Resposta::Sirvo).unwrap();
        assert_eq!(
            abrir_resposta(&outra, &selada),
            Err(ErroDoRepasse::Envelope)
        );
        // Um byte mexido não abre.
        for posicao in [16, 27, 28, TAMANHO_DA_RESPOSTA - 1] {
            let mut mexida = selada;
            mexida[posicao] ^= 1;
            assert!(abrir_resposta(&volta_de_quem_pede, &mexida).is_err());
        }
    }

    #[test]
    fn uma_credencial_que_nao_cabe_nao_sela() {
        let (_, volta) = selar(Pergunta::PodeServir, 1);
        let longa = CredencialDoRepasse {
            endereco: "192.0.2.7:3478".parse().unwrap(),
            usuario: "u".repeat(LIMITE_DA_CREDENCIAL + 1),
            senha: "s".to_owned(),
            validade_s: 1,
        };
        assert_eq!(
            selar_resposta(&volta, [0; 12], &Resposta::Credencial(longa.clone())),
            Err(ErroDoRepasse::Credencial)
        );
        let vazia = CredencialDoRepasse {
            usuario: String::new(),
            ..longa
        };
        assert_eq!(
            selar_resposta(&volta, [0; 12], &Resposta::Credencial(vazia)),
            Err(ErroDoRepasse::Credencial)
        );
    }

    #[test]
    fn o_ip_tem_uma_escrita_so() {
        for ip in [
            None,
            Some("10.0.0.1".parse::<IpAddr>().unwrap()),
            Some("2001:db8::7".parse().unwrap()),
        ] {
            assert_eq!(ip_de_bytes(&ip_em_bytes(ip)), Ok(ip));
        }
        // Um IPv4 mapeado em IPv6 vira `4`.
        let mapeado: IpAddr = "::ffff:10.0.0.1".parse().unwrap();
        assert_eq!(ip_em_bytes(Some(mapeado))[0], 4);
        let mut sujo = ip_em_bytes(Some("10.0.0.1".parse().unwrap()));
        sujo[10] = 1;
        assert!(ip_de_bytes(&sujo).is_err());
        let mut familia = [0_u8; 17];
        familia[0] = 5;
        assert!(ip_de_bytes(&familia).is_err());
    }

    #[test]
    fn a_chave_publica_da_semente_e_a_do_rfc() {
        assert_eq!(amigo()[..4], [0xd7, 0x5a, 0x98, 0x01], "RFC 8032, vetor 1");
    }
}
