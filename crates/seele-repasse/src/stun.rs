//! O pedaço do STUN (RFC 8489) e do TURN (RFC 8656) que o repasse fala.
//!
//! Lê e escreve o cabeçalho, os atributos, os endereços com XOR, o
//! MESSAGE-INTEGRITY da credencial de longo prazo, o FINGERPRINT e o
//! ChannelData. Toda leitura é de entrada não confiável: nada aqui indexa sem
//! conferir o tamanho, e uma mensagem malformada vira `None`, nunca pânico.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use hmac::{Hmac, Mac};
use md5::{Digest, Md5};
use sha1::Sha1;

/// O cookie mágico do RFC 8489.
pub(crate) const MAGIA: u32 = 0x2112_A442;
const XOR_DO_FINGERPRINT: u32 = 0x5354_554E;
const CABECALHO: usize = 20;

pub(crate) mod metodo {
    pub(crate) const ALLOCATE: u16 = 0x003;
    pub(crate) const REFRESH: u16 = 0x004;
    pub(crate) const SEND: u16 = 0x006;
    pub(crate) const DATA: u16 = 0x007;
    pub(crate) const CREATE_PERMISSION: u16 = 0x008;
    pub(crate) const CHANNEL_BIND: u16 = 0x009;
}

pub(crate) mod atributo {
    pub(crate) const USERNAME: u16 = 0x0006;
    pub(crate) const MESSAGE_INTEGRITY: u16 = 0x0008;
    pub(crate) const ERROR_CODE: u16 = 0x0009;
    pub(crate) const UNKNOWN_ATTRIBUTES: u16 = 0x000A;
    pub(crate) const CHANNEL_NUMBER: u16 = 0x000C;
    pub(crate) const LIFETIME: u16 = 0x000D;
    pub(crate) const XOR_PEER_ADDRESS: u16 = 0x0012;
    pub(crate) const DATA: u16 = 0x0013;
    pub(crate) const REALM: u16 = 0x0014;
    pub(crate) const NONCE: u16 = 0x0015;
    pub(crate) const XOR_RELAYED_ADDRESS: u16 = 0x0016;
    pub(crate) const REQUESTED_ADDRESS_FAMILY: u16 = 0x0017;
    pub(crate) const REQUESTED_TRANSPORT: u16 = 0x0019;
    pub(crate) const DONT_FRAGMENT: u16 = 0x001A;
    pub(crate) const XOR_MAPPED_ADDRESS: u16 = 0x0020;
    pub(crate) const MESSAGE_INTEGRITY_SHA256: u16 = 0x001C;
    pub(crate) const FINGERPRINT: u16 = 0x8028;
}

/// A classe da mensagem (os dois bits C1 C0 do tipo).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Classe {
    Pedido,
    Indicacao,
    Sucesso,
    Erro,
}

impl Classe {
    fn bits(self) -> u16 {
        match self {
            Classe::Pedido => 0b00,
            Classe::Indicacao => 0b01,
            Classe::Sucesso => 0b10,
            Classe::Erro => 0b11,
        }
    }

    fn de(bits: u16) -> Classe {
        match bits & 0b11 {
            0b00 => Classe::Pedido,
            0b01 => Classe::Indicacao,
            0b10 => Classe::Sucesso,
            _ => Classe::Erro,
        }
    }
}

fn tipo(metodo: u16, classe: Classe) -> u16 {
    let c = classe.bits();
    (metodo & 0x000F)
        | ((metodo & 0x0070) << 1)
        | ((metodo & 0x0F80) << 2)
        | ((c & 0b01) << 4)
        | ((c & 0b10) << 7)
}

fn u16_em(bytes: &[u8], pos: usize) -> Option<u16> {
    let b = bytes.get(pos..pos.checked_add(2)?)?;
    Some(u16::from_be_bytes([*b.first()?, *b.get(1)?]))
}

fn u32_em(bytes: &[u8], pos: usize) -> Option<u32> {
    let b = bytes.get(pos..pos.checked_add(4)?)?;
    let mut a = [0u8; 4];
    a.copy_from_slice(b);
    Some(u32::from_be_bytes(a))
}

/// Uma mensagem STUN lida, que empresta os bytes de onde veio.
#[derive(Debug)]
pub(crate) struct Mensagem<'a> {
    pub(crate) metodo: u16,
    pub(crate) classe: Classe,
    pub(crate) transacao: [u8; 12],
    atributos: Vec<(u16, &'a [u8])>,
    /// Onde começa o atributo MESSAGE-INTEGRITY, se houver.
    integridade_em: Option<usize>,
    bytes: &'a [u8],
}

/// Lê uma mensagem STUN. `None` para o que não for uma mensagem bem-formada:
/// os dois primeiros bits zero, o cookie, o tamanho igual ao datagrama e
/// múltiplo de 4, e atributos que cabem.
///
/// Depois do MESSAGE-INTEGRITY só o FINGERPRINT conta (RFC 8489 §14.5); o
/// resto é ignorado, como manda o RFC.
pub(crate) fn ler(bytes: &[u8]) -> Option<Mensagem<'_>> {
    let primeiro = *bytes.first()?;
    if primeiro & 0xC0 != 0 || bytes.len() < CABECALHO {
        return None;
    }
    let t = u16_em(bytes, 0)?;
    let tamanho = usize::from(u16_em(bytes, 2)?);
    if u32_em(bytes, 4)? != MAGIA
        || !tamanho.is_multiple_of(4)
        || CABECALHO + tamanho != bytes.len()
    {
        return None;
    }
    let mut transacao = [0u8; 12];
    transacao.copy_from_slice(bytes.get(8..CABECALHO)?);
    let mut atributos = Vec::new();
    let mut integridade_em = None;
    let mut pos = CABECALHO;
    while pos < bytes.len() {
        let at = u16_em(bytes, pos)?;
        let l = usize::from(u16_em(bytes, pos + 2)?);
        let valor = bytes.get(pos + 4..pos + 4 + l)?;
        let proximo = pos + 4 + l.div_ceil(4) * 4;
        if proximo > bytes.len() {
            return None;
        }
        if integridade_em.is_none() || at == atributo::FINGERPRINT {
            atributos.push((at, valor));
        }
        if at == atributo::MESSAGE_INTEGRITY && integridade_em.is_none() {
            integridade_em = Some(pos);
        }
        if at == atributo::FINGERPRINT {
            break;
        }
        pos = proximo;
    }
    Some(Mensagem {
        metodo: (t & 0x000F) | ((t >> 1) & 0x0070) | ((t >> 2) & 0x0F80),
        classe: Classe::de(((t >> 4) & 0b01) | ((t >> 7) & 0b10)),
        transacao,
        atributos,
        integridade_em,
        bytes,
    })
}

impl<'a> Mensagem<'a> {
    /// O primeiro atributo do tipo pedido.
    pub(crate) fn atributo(&self, t: u16) -> Option<&'a [u8]> {
        self.atributos
            .iter()
            .find(|(tt, _)| *tt == t)
            .map(|(_, v)| *v)
    }

    /// Todos os atributos do tipo pedido, na ordem.
    pub(crate) fn todos(&self, t: u16) -> impl Iterator<Item = &'a [u8]> + '_ {
        self.atributos
            .iter()
            .filter(move |(tt, _)| *tt == t)
            .map(|(_, v)| *v)
    }

    /// Os tipos de atributo da mensagem (antes do MESSAGE-INTEGRITY).
    pub(crate) fn tipos(&self) -> impl Iterator<Item = u16> + '_ {
        self.atributos.iter().map(|(t, _)| *t)
    }

    pub(crate) fn tem_integridade(&self) -> bool {
        self.integridade_em.is_some()
    }

    /// Confere o MESSAGE-INTEGRITY (HMAC-SHA1) com a chave, em tempo constante.
    pub(crate) fn confere_integridade(&self, chave: &[u8]) -> bool {
        let Some(em) = self.integridade_em else {
            return false;
        };
        let (Some(antes), Some(recebido)) = (self.bytes.get(..em), self.bytes.get(em + 4..em + 24))
        else {
            return false;
        };
        let Ok(mut mac) = Hmac::<Sha1>::new_from_slice(chave) else {
            return false;
        };
        // O tamanho do cabeçalho conta até o fim do MESSAGE-INTEGRITY.
        let tamanho = (em + 24 - CABECALHO) as u16;
        mac.update(antes.get(..2).unwrap_or_default());
        mac.update(&tamanho.to_be_bytes());
        mac.update(antes.get(4..).unwrap_or_default());
        mac.verify_slice(recebido).is_ok()
    }
}

/// A chave da credencial de longo prazo: MD5(usuario ":" realm ":" senha).
///
/// Sem SASLprep: o repasse emite usuário e senha em hexadecimal, e o realm é
/// ASCII, então o SASLprep não muda nada do que ele mesmo aceita.
pub(crate) fn chave_de_longo_prazo(usuario: &str, realm: &str, senha: &str) -> [u8; 16] {
    let mut h = Md5::new();
    h.update(usuario.as_bytes());
    h.update(b":");
    h.update(realm.as_bytes());
    h.update(b":");
    h.update(senha.as_bytes());
    h.finalize().into()
}

/// Lê um endereço com XOR (XOR-MAPPED/PEER/RELAYED-ADDRESS).
pub(crate) fn ler_endereco_xor(valor: &[u8], transacao: &[u8; 12]) -> Option<SocketAddr> {
    let familia = *valor.get(1)?;
    let porta = u16_em(valor, 2)? ^ (MAGIA >> 16) as u16;
    let ip = match (familia, valor.len()) {
        (0x01, 8) => IpAddr::V4(Ipv4Addr::from(u32_em(valor, 4)? ^ MAGIA)),
        (0x02, 20) => {
            let chave = chave_xor_v6(transacao);
            let mut o = [0u8; 16];
            for (i, b) in o.iter_mut().enumerate() {
                *b = valor.get(4 + i)? ^ chave.get(i)?;
            }
            IpAddr::V6(Ipv6Addr::from(o))
        }
        _ => return None,
    };
    Some(SocketAddr::new(ip, porta))
}

fn chave_xor_v6(transacao: &[u8; 12]) -> [u8; 16] {
    let mut chave = [0u8; 16];
    let (cookie, resto) = chave.split_at_mut(4);
    cookie.copy_from_slice(&MAGIA.to_be_bytes());
    resto.copy_from_slice(transacao);
    chave
}

fn endereco_xor(endereco: SocketAddr, transacao: &[u8; 12]) -> Vec<u8> {
    let porta = endereco.port() ^ (MAGIA >> 16) as u16;
    let mut v = Vec::with_capacity(20);
    match endereco.ip() {
        IpAddr::V4(ip) => {
            v.extend_from_slice(&[0, 0x01]);
            v.extend_from_slice(&porta.to_be_bytes());
            v.extend_from_slice(&(u32::from(ip) ^ MAGIA).to_be_bytes());
        }
        IpAddr::V6(ip) => {
            v.extend_from_slice(&[0, 0x02]);
            v.extend_from_slice(&porta.to_be_bytes());
            for (b, k) in ip.octets().iter().zip(chave_xor_v6(transacao)) {
                v.push(b ^ k);
            }
        }
    }
    v
}

/// Monta uma mensagem STUN, atributo por atributo.
pub(crate) struct Escritor {
    bytes: Vec<u8>,
    transacao: [u8; 12],
}

impl Escritor {
    pub(crate) fn novo(metodo: u16, classe: Classe, transacao: [u8; 12]) -> Escritor {
        let mut bytes = Vec::with_capacity(128);
        bytes.extend_from_slice(&tipo(metodo, classe).to_be_bytes());
        bytes.extend_from_slice(&[0, 0]);
        bytes.extend_from_slice(&MAGIA.to_be_bytes());
        bytes.extend_from_slice(&transacao);
        Escritor { bytes, transacao }
    }

    fn acertar_tamanho(&mut self, extra: usize) {
        let tamanho = (self.bytes.len() + extra - CABECALHO) as u16;
        if let Some(campo) = self.bytes.get_mut(2..4) {
            campo.copy_from_slice(&tamanho.to_be_bytes());
        }
    }

    pub(crate) fn atributo(&mut self, t: u16, valor: &[u8]) -> &mut Escritor {
        self.bytes.extend_from_slice(&t.to_be_bytes());
        self.bytes
            .extend_from_slice(&(valor.len() as u16).to_be_bytes());
        self.bytes.extend_from_slice(valor);
        while !self.bytes.len().is_multiple_of(4) {
            self.bytes.push(0);
        }
        self.acertar_tamanho(0);
        self
    }

    pub(crate) fn endereco(&mut self, t: u16, endereco: SocketAddr) -> &mut Escritor {
        let v = endereco_xor(endereco, &self.transacao);
        self.atributo(t, &v)
    }

    /// ERROR-CODE sem frase: a frase é opcional, e cada byte a menos é um byte
    /// a menos numa resposta que pode ir a quem não se provou.
    pub(crate) fn erro(&mut self, codigo: u16) -> &mut Escritor {
        let classe = (codigo / 100) as u8;
        let numero = (codigo % 100) as u8;
        self.atributo(atributo::ERROR_CODE, &[0, 0, classe, numero])
    }

    pub(crate) fn integridade(&mut self, chave: &[u8]) -> &mut Escritor {
        self.acertar_tamanho(24);
        let Ok(mut mac) = Hmac::<Sha1>::new_from_slice(chave) else {
            return self;
        };
        mac.update(&self.bytes);
        let mi = mac.finalize().into_bytes();
        self.atributo(atributo::MESSAGE_INTEGRITY, &mi)
    }

    pub(crate) fn digital(mut self) -> Vec<u8> {
        self.acertar_tamanho(8);
        let crc = crc32fast::hash(&self.bytes) ^ XOR_DO_FINGERPRINT;
        self.atributo(atributo::FINGERPRINT, &crc.to_be_bytes());
        self.bytes
    }
}

/// O número do canal e os dados de um ChannelData (RFC 8656 §12.4).
///
/// O tamanho declarado tem de caber no datagrama; o enchimento até 4 bytes é
/// opcional sobre UDP e é aceito.
pub(crate) fn ler_canal(bytes: &[u8]) -> Option<(u16, &[u8])> {
    let numero = u16_em(bytes, 0)?;
    if !numero_de_canal_valido(numero) {
        return None;
    }
    let l = usize::from(u16_em(bytes, 2)?);
    Some((numero, bytes.get(4..4 + l)?))
}

pub(crate) fn escrever_canal(numero: u16, dados: &[u8]) -> Vec<u8> {
    let mut m = Vec::with_capacity(4 + dados.len());
    m.extend_from_slice(&numero.to_be_bytes());
    m.extend_from_slice(&(dados.len() as u16).to_be_bytes());
    m.extend_from_slice(dados);
    m
}

pub(crate) fn numero_de_canal_valido(numero: u16) -> bool {
    (0x4000..=0x4FFF).contains(&numero)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod testes {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    /// RFC 5769 §2.2, a resposta IPv4 de exemplo: confere a leitura, o XOR do
    /// endereço e o FINGERPRINT (recalculado igual pelo escritor).
    #[test]
    fn le_a_resposta_ipv4_do_rfc_5769() {
        let m = hex(
            "0101003c2112a442b7e7a701bc34d686fa87dfae8022000b7465737420766563746f72\
             20002000080001a147e112a643000800142b91f599fd9e90c38c7489f92af9ba53f06be7\
             d780280004c07d4c96",
        );
        let lida = ler(&m).unwrap();
        assert_eq!(lida.metodo, 0x001);
        assert_eq!(lida.classe, Classe::Sucesso);
        assert!(lida.tem_integridade());
        let end = ler_endereco_xor(
            lida.atributo(atributo::XOR_MAPPED_ADDRESS).unwrap(),
            &lida.transacao,
        )
        .unwrap();
        assert_eq!(end, "192.0.2.1:32853".parse().unwrap());
        let crc = crc32fast::hash(&m[..m.len() - 8]) ^ XOR_DO_FINGERPRINT;
        assert_eq!(&m[m.len() - 4..], &crc.to_be_bytes());
    }

    /// Um Allocate autenticado montado por outra implementação (Python,
    /// `hmac`/`hashlib`/`zlib`), com a chave MD5("alice:seele:segredo").
    const ALLOCATE_AUTENTICADO: &str = "000300482112a442b7e7a701bc34d686fa87dfae0019000411000000\
        00060005616c696365000000001400057365656c650000000015000461626364000800148e3047c93b571f5f\
        749526d69a3f1165dc93f5ee802800048d65712d";

    #[test]
    fn confere_a_integridade_de_outra_implementacao() {
        let m = hex(ALLOCATE_AUTENTICADO);
        let lida = ler(&m).unwrap();
        assert_eq!(lida.metodo, metodo::ALLOCATE);
        assert_eq!(lida.classe, Classe::Pedido);
        assert_eq!(lida.atributo(atributo::USERNAME).unwrap(), b"alice");
        let chave = chave_de_longo_prazo("alice", "seele", "segredo");
        assert_eq!(
            chave.to_vec(),
            hex("d117f6f95f722b7ad7a48475199d6457"),
            "MD5 conferido com `md5`"
        );
        assert!(lida.confere_integridade(&chave));
        assert!(!lida.confere_integridade(&chave_de_longo_prazo("alice", "seele", "outra")));
    }

    #[test]
    fn integridade_estragada_nao_confere() {
        let mut m = hex(ALLOCATE_AUTENTICADO);
        m[24] ^= 1; // dentro do REQUESTED-TRANSPORT
        let lida = ler(&m).unwrap();
        assert!(!lida.confere_integridade(&chave_de_longo_prazo("alice", "seele", "segredo")));
    }

    #[test]
    fn o_escritor_reproduz_a_outra_implementacao() {
        let m = hex(ALLOCATE_AUTENTICADO);
        let mut tx = [0u8; 12];
        tx.copy_from_slice(&m[8..20]);
        let chave = chave_de_longo_prazo("alice", "seele", "segredo");
        let mut e = Escritor::novo(metodo::ALLOCATE, Classe::Pedido, tx);
        e.atributo(atributo::REQUESTED_TRANSPORT, &[17, 0, 0, 0])
            .atributo(atributo::USERNAME, b"alice")
            .atributo(atributo::REALM, b"seele")
            .atributo(atributo::NONCE, b"abcd")
            .integridade(&chave);
        assert_eq!(e.digital(), m);
    }

    #[test]
    fn ignora_atributos_depois_da_integridade() {
        let tx = [9u8; 12];
        let chave = [1u8; 16];
        let mut e = Escritor::novo(metodo::REFRESH, Classe::Pedido, tx);
        e.atributo(atributo::LIFETIME, &600u32.to_be_bytes())
            .integridade(&chave)
            .atributo(atributo::USERNAME, b"depois");
        let m = e.digital();
        let lida = ler(&m).unwrap();
        assert!(lida.atributo(atributo::USERNAME).is_none());
        assert!(lida.atributo(atributo::FINGERPRINT).is_some());
    }

    #[test]
    fn enderecos_xor_ida_e_volta() {
        let tx = [3u8; 12];
        for end in ["203.0.113.9:4242", "[2001:db8::7]:5000"] {
            let end: SocketAddr = end.parse().unwrap();
            let v = endereco_xor(end, &tx);
            assert_eq!(ler_endereco_xor(&v, &tx), Some(end));
        }
        assert_eq!(ler_endereco_xor(&[0, 1, 0], &tx), None);
        assert_eq!(ler_endereco_xor(&[0, 3, 0, 0, 0, 0, 0, 0], &tx), None);
    }

    #[test]
    fn recusa_o_malformado_sem_panico() {
        let boa = hex(ALLOCATE_AUTENTICADO);
        // Cada prefixo, cada byte trocado: nunca pânico.
        for n in 0..boa.len() {
            let _ = ler(&boa[..n]);
            let mut m = boa.clone();
            m[n] = m[n].wrapping_add(0x55);
            if let Some(l) = ler(&m) {
                let _ = l.confere_integridade(&[0; 16]);
            }
        }
        assert!(ler(&[]).is_none());
        // Primeiro bit ligado, cookie errado, tamanho que não bate.
        let mut m = boa.clone();
        m[0] |= 0x80;
        assert!(ler(&m).is_none());
        let mut m = boa.clone();
        m[4] = 0;
        assert!(ler(&m).is_none());
        let mut m = boa.clone();
        m.push(0);
        assert!(ler(&m).is_none());
        // Atributo que diz ser maior do que cabe.
        let mut m = boa;
        m[22] = 0xFF;
        assert!(ler(&m).is_none());
    }

    #[test]
    fn channel_data() {
        let m = escrever_canal(0x4001, b"abc");
        assert_eq!(ler_canal(&m), Some((0x4001, &b"abc"[..])));
        let mut com_enchimento = m.clone();
        com_enchimento.push(0);
        assert_eq!(ler_canal(&com_enchimento), Some((0x4001, &b"abc"[..])));
        assert_eq!(ler_canal(&m[..5]), None, "tamanho declarado não cabe");
        assert_eq!(ler_canal(&escrever_canal(0x5000, b"x")), None);
        assert_eq!(ler_canal(&escrever_canal(0x3FFF, b"x")), None);
    }

    #[test]
    fn o_tipo_espalha_metodo_e_classe() {
        assert_eq!(tipo(metodo::ALLOCATE, Classe::Pedido), 0x0003);
        assert_eq!(tipo(metodo::ALLOCATE, Classe::Sucesso), 0x0103);
        assert_eq!(tipo(metodo::ALLOCATE, Classe::Erro), 0x0113);
        assert_eq!(tipo(metodo::SEND, Classe::Indicacao), 0x0016);
        assert_eq!(tipo(metodo::DATA, Classe::Indicacao), 0x0017);
        assert_eq!(tipo(metodo::CHANNEL_BIND, Classe::Sucesso), 0x0109);
    }
}
