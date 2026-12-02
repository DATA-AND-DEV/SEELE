//! Um cliente TURN de teste, escrito à parte do codec do crate.
//!
//! Monta as mensagens à mão (RFC 8489/8656) e confere o MESSAGE-INTEGRITY e o
//! FINGERPRINT de toda resposta autenticada: se o servidor e o cliente
//! dividissem o codec, um erro dos dois passaria nos testes e quebraria com o
//! cliente de verdade.

#![allow(dead_code, unreachable_pub, missing_docs)]

use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::time::Duration;

use hmac::{Hmac, Mac};
use md5::{Digest, Md5};
use sha1::Sha1;

pub const MAGIA: u32 = 0x2112_A442;

pub const ALLOCATE: u16 = 0x003;
pub const REFRESH: u16 = 0x004;
pub const SEND: u16 = 0x006;
pub const DATA: u16 = 0x007;
pub const CREATE_PERMISSION: u16 = 0x008;
pub const CHANNEL_BIND: u16 = 0x009;
pub const BINDING: u16 = 0x001;

pub const USERNAME: u16 = 0x0006;
pub const MESSAGE_INTEGRITY: u16 = 0x0008;
pub const ERROR_CODE: u16 = 0x0009;
pub const CHANNEL_NUMBER: u16 = 0x000C;
pub const LIFETIME: u16 = 0x000D;
pub const XOR_PEER_ADDRESS: u16 = 0x0012;
pub const DATA_ATTR: u16 = 0x0013;
pub const REALM: u16 = 0x0014;
pub const NONCE: u16 = 0x0015;
pub const XOR_RELAYED_ADDRESS: u16 = 0x0016;
pub const REQUESTED_TRANSPORT: u16 = 0x0019;
pub const XOR_MAPPED_ADDRESS: u16 = 0x0020;
pub const FINGERPRINT: u16 = 0x8028;

pub const CURTO: Duration = Duration::from_millis(300);
pub const LONGO: Duration = Duration::from_secs(2);

/// Classe da mensagem, nos dois bits espalhados do tipo.
fn tipo(metodo: u16, classe: u16) -> u16 {
    (metodo & 0x000F)
        | ((metodo & 0x0070) << 1)
        | ((metodo & 0x0F80) << 2)
        | ((classe & 0b01) << 4)
        | ((classe & 0b10) << 7)
}

fn classe_de(tipo: u16) -> u16 {
    ((tipo >> 4) & 0b01) | ((tipo >> 7) & 0b10)
}

fn metodo_de(tipo: u16) -> u16 {
    (tipo & 0x000F) | ((tipo >> 1) & 0x0070) | ((tipo >> 2) & 0x0F80)
}

pub fn atributo(t: u16, v: &[u8]) -> Vec<u8> {
    let mut a = Vec::new();
    a.extend_from_slice(&t.to_be_bytes());
    a.extend_from_slice(&(v.len() as u16).to_be_bytes());
    a.extend_from_slice(v);
    while a.len() % 4 != 0 {
        a.push(0);
    }
    a
}

pub fn xor_endereco(endereco: SocketAddr, tx: &[u8; 12]) -> Vec<u8> {
    let mut v = vec![0u8];
    let porta = endereco.port() ^ (MAGIA >> 16) as u16;
    match endereco.ip() {
        IpAddr::V4(ip) => {
            v.push(1);
            v.extend_from_slice(&porta.to_be_bytes());
            let x = u32::from(ip) ^ MAGIA;
            v.extend_from_slice(&x.to_be_bytes());
        }
        IpAddr::V6(ip) => {
            v.push(2);
            v.extend_from_slice(&porta.to_be_bytes());
            let mut chave = MAGIA.to_be_bytes().to_vec();
            chave.extend_from_slice(tx);
            for (b, k) in ip.octets().iter().zip(chave) {
                v.push(b ^ k);
            }
        }
    }
    v
}

pub fn ler_xor(v: &[u8], tx: &[u8; 12]) -> SocketAddr {
    let porta = u16::from_be_bytes([v[2], v[3]]) ^ (MAGIA >> 16) as u16;
    match v[1] {
        1 => {
            let x = u32::from_be_bytes([v[4], v[5], v[6], v[7]]) ^ MAGIA;
            SocketAddr::new(IpAddr::from(x.to_be_bytes()), porta)
        }
        _ => {
            let mut chave = MAGIA.to_be_bytes().to_vec();
            chave.extend_from_slice(tx);
            let mut o = [0u8; 16];
            for i in 0..16 {
                o[i] = v[4 + i] ^ chave[i];
            }
            SocketAddr::new(IpAddr::from(o), porta)
        }
    }
}

pub fn chave(usuario: &str, realm: &str, senha: &str) -> [u8; 16] {
    let mut h = Md5::new();
    h.update(format!("{usuario}:{realm}:{senha}").as_bytes());
    h.finalize().into()
}

/// Monta uma mensagem; com `chave`, acrescenta MESSAGE-INTEGRITY e FINGERPRINT.
pub fn montar(
    metodo: u16,
    classe: u16,
    tx: &[u8; 12],
    atributos: &[Vec<u8>],
    chave: Option<&[u8; 16]>,
) -> Vec<u8> {
    let corpo: Vec<u8> = atributos.concat();
    let cabecalho = |len: usize| {
        let mut c = Vec::new();
        c.extend_from_slice(&tipo(metodo, classe).to_be_bytes());
        c.extend_from_slice(&(len as u16).to_be_bytes());
        c.extend_from_slice(&MAGIA.to_be_bytes());
        c.extend_from_slice(tx);
        c
    };
    let Some(chave) = chave else {
        let mut m = cabecalho(corpo.len());
        m.extend_from_slice(&corpo);
        return m;
    };
    let mut m = cabecalho(corpo.len() + 24);
    m.extend_from_slice(&corpo);
    let mut mac = Hmac::<Sha1>::new_from_slice(chave).unwrap();
    mac.update(&m);
    let mi = mac.finalize().into_bytes();
    let mut m = cabecalho(corpo.len() + 24 + 8);
    m.extend_from_slice(&corpo);
    m.extend_from_slice(&atributo(MESSAGE_INTEGRITY, &mi));
    let crc = crc32fast::hash(&m) ^ 0x5354_554E;
    m.extend_from_slice(&atributo(FINGERPRINT, &crc.to_be_bytes()));
    m
}

/// Uma mensagem STUN lida pelo cliente de teste.
#[derive(Debug, Clone)]
pub struct Lida {
    pub metodo: u16,
    pub classe: u16,
    pub tx: [u8; 12],
    pub atributos: Vec<(u16, Vec<u8>)>,
    pub bruta: Vec<u8>,
}

impl Lida {
    pub fn attr(&self, t: u16) -> Option<&[u8]> {
        self.atributos
            .iter()
            .find(|(tt, _)| *tt == t)
            .map(|(_, v)| v.as_slice())
    }

    pub fn codigo_de_erro(&self) -> Option<u16> {
        let v = self.attr(ERROR_CODE)?;
        Some(u16::from(v[2] & 0x07) * 100 + u16::from(v[3]))
    }

    /// Confere o MESSAGE-INTEGRITY e o FINGERPRINT, como um cliente de verdade.
    pub fn confere(&self, chave: &[u8; 16]) -> bool {
        let m = &self.bruta;
        let mut pos = 20;
        let mut mi_em = None;
        let mut fp_em = None;
        while pos + 4 <= m.len() {
            let t = u16::from_be_bytes([m[pos], m[pos + 1]]);
            let l = u16::from_be_bytes([m[pos + 2], m[pos + 3]]) as usize;
            if t == MESSAGE_INTEGRITY {
                mi_em = Some(pos);
            }
            if t == FINGERPRINT {
                fp_em = Some(pos);
            }
            pos += 4 + l.div_ceil(4) * 4;
        }
        let (Some(mi), Some(fp)) = (mi_em, fp_em) else {
            return false;
        };
        let mut copia = m[..mi].to_vec();
        let len = (mi + 24 - 20) as u16;
        copia[2..4].copy_from_slice(&len.to_be_bytes());
        let mut mac = Hmac::<Sha1>::new_from_slice(chave).unwrap();
        mac.update(&copia);
        let ok_mi = mac.verify_slice(&m[mi + 4..mi + 24]).is_ok();
        let crc = crc32fast::hash(&m[..fp]) ^ 0x5354_554E;
        let ok_fp = m[fp + 4..fp + 8] == crc.to_be_bytes();
        ok_mi && ok_fp
    }
}

pub fn ler(m: &[u8]) -> Option<Lida> {
    if m.len() < 20 || m[0] & 0xC0 != 0 {
        return None;
    }
    let t = u16::from_be_bytes([m[0], m[1]]);
    let len = u16::from_be_bytes([m[2], m[3]]) as usize;
    if u32::from_be_bytes([m[4], m[5], m[6], m[7]]) != MAGIA || 20 + len != m.len() {
        return None;
    }
    let mut tx = [0u8; 12];
    tx.copy_from_slice(&m[8..20]);
    let mut atributos = Vec::new();
    let mut pos = 20;
    while pos + 4 <= m.len() {
        let at = u16::from_be_bytes([m[pos], m[pos + 1]]);
        let l = u16::from_be_bytes([m[pos + 2], m[pos + 3]]) as usize;
        atributos.push((at, m[pos + 4..pos + 4 + l].to_vec()));
        pos += 4 + l.div_ceil(4) * 4;
    }
    Some(Lida {
        metodo: metodo_de(t),
        classe: classe_de(t),
        tx,
        atributos,
        bruta: m.to_vec(),
    })
}

pub fn canal_de(m: &[u8]) -> Option<(u16, Vec<u8>)> {
    if m.len() < 4 || !(0x40..=0x4F).contains(&m[0]) {
        return None;
    }
    let n = u16::from_be_bytes([m[0], m[1]]);
    let l = u16::from_be_bytes([m[2], m[3]]) as usize;
    Some((n, m.get(4..4 + l)?.to_vec()))
}

pub fn canal(n: u16, dados: &[u8]) -> Vec<u8> {
    let mut m = n.to_be_bytes().to_vec();
    m.extend_from_slice(&(dados.len() as u16).to_be_bytes());
    m.extend_from_slice(dados);
    m
}

static CONTADOR: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);

pub fn nova_tx() -> [u8; 12] {
    let n = CONTADOR.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut tx = [0x5Au8; 12];
    tx[8..].copy_from_slice(&n.to_be_bytes());
    tx
}

pub fn soquete() -> UdpSocket {
    UdpSocket::bind("127.0.0.1:0").unwrap()
}

/// Recebe um datagrama, ou nada até `espera`.
pub fn receber(s: &UdpSocket, espera: Duration) -> Option<(Vec<u8>, SocketAddr)> {
    s.set_read_timeout(Some(espera)).unwrap();
    let mut buf = [0u8; 2048];
    match s.recv_from(&mut buf) {
        Ok((n, de)) => Some((buf[..n].to_vec(), de)),
        Err(_) => None,
    }
}

/// O que veio de volta de um pedido.
#[derive(Debug)]
pub enum Resposta {
    Sucesso(Lida),
    Erro(u16, Lida),
    Nada,
}

impl Resposta {
    pub fn sucesso(self) -> Lida {
        match self {
            Resposta::Sucesso(l) => l,
            outra => panic!("esperava sucesso, veio {outra:?}"),
        }
    }

    pub fn erro(&self) -> Option<u16> {
        match self {
            Resposta::Erro(c, _) => Some(*c),
            _ => None,
        }
    }

    pub fn nada(&self) -> bool {
        matches!(self, Resposta::Nada)
    }
}

/// Um cliente TURN de uma alocação.
pub struct Cliente {
    pub soquete: UdpSocket,
    pub servidor: SocketAddr,
    pub usuario: String,
    pub senha: String,
    pub realm: Option<String>,
    pub nonce: Option<Vec<u8>>,
}

impl Cliente {
    pub fn novo(soquete: UdpSocket, servidor: SocketAddr, cred: &(String, String)) -> Self {
        Cliente {
            soquete,
            servidor,
            usuario: cred.0.clone(),
            senha: cred.1.clone(),
            realm: None,
            nonce: None,
        }
    }

    pub fn endereco(&self) -> SocketAddr {
        self.soquete.local_addr().unwrap()
    }

    fn chave(&self) -> Option<[u8; 16]> {
        Some(chave(&self.usuario, self.realm.as_deref()?, &self.senha))
    }

    /// Manda um pedido e espera a resposta da mesma transação, ignorando o
    /// resto (dados que chegarem no meio ficam perdidos — os testes não
    /// misturam as duas coisas).
    fn uma_vez(&self, metodo: u16, atributos: &[Vec<u8>]) -> Resposta {
        let tx = nova_tx();
        let mut attrs = atributos.to_vec();
        let chave = self.chave();
        if let (Some(realm), Some(nonce)) = (&self.realm, &self.nonce) {
            attrs.push(atributo(USERNAME, self.usuario.as_bytes()));
            attrs.push(atributo(REALM, realm.as_bytes()));
            attrs.push(atributo(NONCE, nonce));
        }
        let m = montar(metodo, 0b00, &tx, &attrs, chave.as_ref());
        self.soquete.send_to(&m, self.servidor).unwrap();
        let fim = std::time::Instant::now() + LONGO;
        loop {
            let resta = fim.saturating_duration_since(std::time::Instant::now());
            if resta.is_zero() {
                return Resposta::Nada;
            }
            let Some((bytes, _)) = receber(&self.soquete, resta.min(CURTO)) else {
                if resta <= CURTO {
                    return Resposta::Nada;
                }
                continue;
            };
            let Some(lida) = ler(&bytes) else { continue };
            if lida.tx != tx {
                continue;
            }
            return match lida.classe {
                0b10 => Resposta::Sucesso(lida),
                0b11 => Resposta::Erro(lida.codigo_de_erro().unwrap_or(0), lida),
                _ => continue,
            };
        }
    }

    /// Um pedido autenticado: o 401/438 do começo traz o REALM e a NONCE, e o
    /// pedido segue com a credencial. Toda resposta autenticada é conferida.
    pub fn pedir(&mut self, metodo: u16, atributos: &[Vec<u8>]) -> Resposta {
        let mut r = self.uma_vez(metodo, atributos);
        for _ in 0..2 {
            let Resposta::Erro(c @ (401 | 438), l) = &r else {
                break;
            };
            let (Some(realm), Some(nonce)) = (l.attr(REALM), l.attr(NONCE)) else {
                break;
            };
            if *c == 401 && self.nonce.is_some() && l.attr(MESSAGE_INTEGRITY).is_none() {
                // Já mandou credencial e voltou 401: a credencial é que não vale.
                let novo_nonce = nonce.to_vec();
                if Some(&novo_nonce) == self.nonce.as_ref() {
                    break;
                }
            }
            self.realm = Some(String::from_utf8(realm.to_vec()).unwrap());
            self.nonce = Some(nonce.to_vec());
            r = self.uma_vez(metodo, atributos);
        }
        if let (Resposta::Sucesso(l), Some(chave)) = (&r, self.chave()) {
            assert!(l.confere(&chave), "MESSAGE-INTEGRITY ou FINGERPRINT errado");
        }
        r
    }

    pub fn alocar(&mut self) -> Result<SocketAddr, Resposta> {
        let transporte = atributo(REQUESTED_TRANSPORT, &[17, 0, 0, 0]);
        match self.pedir(ALLOCATE, &[transporte]) {
            Resposta::Sucesso(l) => {
                let v = l.attr(XOR_RELAYED_ADDRESS).expect("XOR-RELAYED-ADDRESS");
                let mapeado = l.attr(XOR_MAPPED_ADDRESS).expect("XOR-MAPPED-ADDRESS");
                assert_eq!(ler_xor(mapeado, &l.tx), self.endereco());
                assert!(l.attr(LIFETIME).is_some());
                Ok(ler_xor(v, &l.tx))
            }
            outra => Err(outra),
        }
    }

    pub fn renovar(&mut self, segundos: u32) -> Resposta {
        self.pedir(REFRESH, &[atributo(LIFETIME, &segundos.to_be_bytes())])
    }

    pub fn permitir(&mut self, par: SocketAddr) -> Resposta {
        // O XOR do IPv4 não depende da transação; para IPv6 a transação vai
        // dentro de `pedir`, então os testes usam IPv4.
        self.pedir(
            CREATE_PERMISSION,
            &[atributo(XOR_PEER_ADDRESS, &xor_endereco(par, &[0; 12]))],
        )
    }

    pub fn ligar_canal(&mut self, numero: u16, par: SocketAddr) -> Resposta {
        let mut n = numero.to_be_bytes().to_vec();
        n.extend_from_slice(&[0, 0]);
        self.pedir(
            CHANNEL_BIND,
            &[
                atributo(CHANNEL_NUMBER, &n),
                atributo(XOR_PEER_ADDRESS, &xor_endereco(par, &[0; 12])),
            ],
        )
    }

    /// Send indication: sem credencial, como manda o RFC.
    pub fn enviar(&self, par: SocketAddr, dados: &[u8]) {
        let tx = nova_tx();
        let m = montar(
            SEND,
            0b01,
            &tx,
            &[
                atributo(XOR_PEER_ADDRESS, &xor_endereco(par, &tx)),
                atributo(DATA_ATTR, dados),
            ],
            None,
        );
        self.soquete.send_to(&m, self.servidor).unwrap();
    }

    pub fn enviar_canal(&self, numero: u16, dados: &[u8]) {
        self.soquete
            .send_to(&canal(numero, dados), self.servidor)
            .unwrap();
    }

    /// O próximo dado repassado: `(par, dados)`, de uma Data indication ou de
    /// um ChannelData (o par vira o número do canal em `canal`).
    pub fn receber_dados(&self, espera: Duration) -> Option<Recebido> {
        let (bytes, _) = receber(&self.soquete, espera)?;
        if let Some((n, dados)) = canal_de(&bytes) {
            return Some(Recebido::Canal(n, dados));
        }
        let l = ler(&bytes)?;
        if l.metodo == DATA && l.classe == 0b01 {
            let par = ler_xor(l.attr(XOR_PEER_ADDRESS)?, &l.tx);
            return Some(Recebido::Dados(par, l.attr(DATA_ATTR)?.to_vec()));
        }
        Some(Recebido::Outro(bytes))
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Recebido {
    Dados(SocketAddr, Vec<u8>),
    Canal(u16, Vec<u8>),
    Outro(Vec<u8>),
}
