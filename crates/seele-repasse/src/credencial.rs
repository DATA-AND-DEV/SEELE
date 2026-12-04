//! As credenciais que o repasse emite, e as NONCEs do desafio.
//!
//! Tudo deriva de um segredo sorteado na subida: a senha de uma credencial é
//! um HMAC do segredo, e a NONCE prende o endereço de quem pediu e a hora. Sem
//! o segredo não se adivinha nem uma nem outra, e reiniciar o repasse invalida
//! as duas.

use std::collections::{HashMap, VecDeque};
use std::fmt::Write as _;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

use hmac::{Hmac, Mac};
use sha1::Sha1;

use crate::stun::chave_de_longo_prazo;

/// Quantas credenciais vivas, no máximo; emitir mais esquece a mais antiga.
const TETO_DE_CREDENCIAIS: usize = 64;
/// Por quanto tempo uma NONCE vale (RFC 8489 recomenda uma hora; dez minutos
/// bastam para uma alocação, que renova muito antes).
const VIDA_DA_NONCE: Duration = Duration::from_secs(600);

/// Uma credencial emitida para um par de endereços.
#[derive(Debug, Clone)]
pub(crate) struct Emitida {
    pub(crate) chave: [u8; 16],
    pub(crate) par: [SocketAddr; 2],
    /// A conta que paga a banda desta credencial (o modo de serviço); `None`
    /// na ponte de um amigo, que só tem os tetos do repasse inteiro.
    pub(crate) conta: Option<Conta>,
    vence: Instant,
}

/// A conta de quem pediu a credencial, no modo de serviço: a chave pública da
/// identidade (32 bytes).
pub type Conta = [u8; 32];

/// `de` casa com o padrão: o mesmo IP e, se o padrão tem porta, a mesma porta.
/// Porta zero no padrão quer dizer qualquer porta daquele IP — o caso do NAT
/// simétrico, em que a porta de chegada não é a anunciada.
pub(crate) fn casa(padrao: SocketAddr, de: SocketAddr) -> bool {
    padrao.ip().to_canonical() == de.ip().to_canonical()
        && (padrao.port() == 0 || padrao.port() == de.port())
}

impl Emitida {
    /// Qual lado do par `de` é, e o outro: `Some(outro)`.
    pub(crate) fn outro_lado(&self, de: SocketAddr) -> Option<SocketAddr> {
        let [a, b] = self.par;
        if casa(a, de) {
            Some(b)
        } else if casa(b, de) {
            Some(a)
        } else {
            None
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(s, "{b:02x}");
    }
    s
}

/// As credenciais vivas e o segredo de onde elas saem.
pub(crate) struct Credenciais {
    segredo: [u8; 32],
    realm: String,
    inicio: Instant,
    contador: u64,
    vivas: HashMap<String, Emitida>,
    ordem: VecDeque<String>,
}

impl Credenciais {
    pub(crate) fn novas(segredo: [u8; 32], realm: String, inicio: Instant) -> Credenciais {
        Credenciais {
            segredo,
            realm,
            inicio,
            contador: 0,
            vivas: HashMap::new(),
            ordem: VecDeque::new(),
        }
    }

    pub(crate) fn realm(&self) -> &str {
        &self.realm
    }

    fn mac(&self, partes: &[&[u8]]) -> [u8; 20] {
        let mut mac = match Hmac::<Sha1>::new_from_slice(&self.segredo) {
            Ok(m) => m,
            // O HMAC aceita chave de qualquer tamanho; isto não acontece.
            Err(_) => return [0; 20],
        };
        for p in partes {
            mac.update(p);
        }
        mac.finalize().into_bytes().into()
    }

    /// Emite uma credencial para `par`, válida por `validade`.
    pub(crate) fn emitir(
        &mut self,
        par: [SocketAddr; 2],
        validade: Duration,
        conta: Option<Conta>,
        agora: Instant,
    ) -> (String, String) {
        self.varrer(agora);
        self.contador += 1;
        let n = self.contador.to_be_bytes();
        let marca = self.mac(&[b"usuario", &n]);
        let usuario = format!("{}{}", hex(&n), hex(marca.get(..4).unwrap_or_default()));
        let senha = hex(self.mac(&[b"senha", &n]).get(..16).unwrap_or_default());
        let chave = chave_de_longo_prazo(&usuario, &self.realm, &senha);
        while self.vivas.len() >= TETO_DE_CREDENCIAIS {
            let Some(velha) = self.ordem.pop_front() else {
                break;
            };
            self.vivas.remove(&velha);
        }
        self.vivas.insert(
            usuario.clone(),
            Emitida {
                chave,
                par,
                conta,
                vence: agora + validade,
            },
        );
        self.ordem.push_back(usuario.clone());
        (usuario, senha)
    }

    /// A credencial, se existe e não venceu.
    pub(crate) fn valida(&self, usuario: &str, agora: Instant) -> Option<&Emitida> {
        self.vivas.get(usuario).filter(|e| e.vence > agora)
    }

    /// `de` é um dos lados de alguma credencial viva?
    pub(crate) fn alguma_casa(&self, de: SocketAddr, agora: Instant) -> bool {
        self.vivas
            .values()
            .any(|e| e.vence > agora && e.outro_lado(de).is_some())
    }

    pub(crate) fn varrer(&mut self, agora: Instant) {
        self.vivas.retain(|_, e| e.vence > agora);
        let vivas = &self.vivas;
        self.ordem.retain(|u| vivas.contains_key(u));
    }

    fn marca_da_nonce(&self, de: SocketAddr, segundos: u32) -> [u8; 20] {
        let endereco = de.to_string();
        self.mac(&[b"nonce", &segundos.to_be_bytes(), endereco.as_bytes()])
    }

    /// Uma NONCE para `de`, agora.
    pub(crate) fn nonce(&self, de: SocketAddr, agora: Instant) -> String {
        let segundos = agora.saturating_duration_since(self.inicio).as_secs() as u32;
        let marca = self.marca_da_nonce(de, segundos);
        format!("{segundos:08x}{}", hex(marca.get(..8).unwrap_or_default()))
    }

    /// A NONCE foi dada a `de` por este repasse, e ainda vale?
    pub(crate) fn nonce_vale(&self, nonce: &[u8], de: SocketAddr, agora: Instant) -> bool {
        let Ok(texto) = std::str::from_utf8(nonce) else {
            return false;
        };
        let (Some(cabeca), Some(cauda)) = (texto.get(..8), texto.get(8..)) else {
            return false;
        };
        let Ok(segundos) = u32::from_str_radix(cabeca, 16) else {
            return false;
        };
        let dada = self.inicio + Duration::from_secs(u64::from(segundos));
        if dada > agora || agora.duration_since(dada) > VIDA_DA_NONCE {
            return false;
        }
        let esperada = hex(self
            .marca_da_nonce(de, segundos)
            .get(..8)
            .unwrap_or_default());
        // Comparação sem atalho: o tempo não diz quantos caracteres bateram.
        esperada.len() == cauda.len()
            && esperada
                .bytes()
                .zip(cauda.bytes())
                .fold(0u8, |acc, (a, b)| acc | (a ^ b))
                == 0
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod testes {
    use super::*;

    fn end(s: &str) -> SocketAddr {
        s.parse().unwrap()
    }

    fn novas(t0: Instant) -> Credenciais {
        Credenciais::novas([7; 32], "seele".into(), t0)
    }

    #[test]
    fn credenciais_diferentes_e_chave_coerente() {
        let t0 = Instant::now();
        let mut c = novas(t0);
        let par = [end("10.0.0.1:1000"), end("10.0.0.2:2000")];
        let (u1, s1) = c.emitir(par, Duration::from_secs(10), None, t0);
        let (u2, s2) = c.emitir(par, Duration::from_secs(10), None, t0);
        assert_ne!(u1, u2);
        assert_ne!(s1, s2);
        let e = c.valida(&u1, t0).unwrap();
        assert_eq!(e.chave, chave_de_longo_prazo(&u1, "seele", &s1));
        // Outro segredo, outra senha para o mesmo contador.
        let mut outra = Credenciais::novas([8; 32], "seele".into(), t0);
        assert_ne!(outra.emitir(par, Duration::from_secs(10), None, t0).1, s1);
    }

    #[test]
    fn vence() {
        let t0 = Instant::now();
        let mut c = novas(t0);
        let par = [end("10.0.0.1:1000"), end("10.0.0.2:2000")];
        let (u, _) = c.emitir(par, Duration::from_secs(10), None, t0);
        assert!(c.valida(&u, t0 + Duration::from_secs(9)).is_some());
        assert!(c.valida(&u, t0 + Duration::from_secs(10)).is_none());
        assert!(!c.alguma_casa(par[0], t0 + Duration::from_secs(11)));
    }

    #[test]
    fn tem_teto() {
        let t0 = Instant::now();
        let mut c = novas(t0);
        let par = [end("10.0.0.1:1000"), end("10.0.0.2:2000")];
        let (primeira, _) = c.emitir(par, Duration::from_secs(10), None, t0);
        for _ in 0..TETO_DE_CREDENCIAIS {
            c.emitir(par, Duration::from_secs(10), None, t0);
        }
        assert!(c.valida(&primeira, t0).is_none());
        assert_eq!(c.vivas.len(), TETO_DE_CREDENCIAIS);
    }

    #[test]
    fn lados_do_par() {
        let t0 = Instant::now();
        let mut c = novas(t0);
        let par = [end("10.0.0.1:1000"), end("10.0.0.2:0")];
        let (u, _) = c.emitir(par, Duration::from_secs(10), None, t0);
        let e = c.valida(&u, t0).unwrap().clone();
        assert_eq!(e.outro_lado(end("10.0.0.1:1000")), Some(par[1]));
        assert_eq!(e.outro_lado(end("10.0.0.1:1001")), None);
        assert_eq!(e.outro_lado(end("10.0.0.2:5555")), Some(par[0]));
        assert_eq!(e.outro_lado(end("10.0.0.3:1000")), None);
        // IPv4 mapeado em IPv6, como chega num soquete de pilha dupla.
        assert_eq!(e.outro_lado(end("[::ffff:10.0.0.1]:1000")), Some(par[1]));
    }

    #[test]
    fn nonce_presa_ao_endereco_e_a_hora() {
        let t0 = Instant::now();
        let c = novas(t0);
        let a = end("10.0.0.1:1000");
        let t1 = t0 + Duration::from_secs(5);
        let n = c.nonce(a, t1);
        assert!(c.nonce_vale(n.as_bytes(), a, t1));
        assert!(c.nonce_vale(n.as_bytes(), a, t1 + Duration::from_secs(599)));
        assert!(!c.nonce_vale(n.as_bytes(), a, t1 + Duration::from_secs(601)));
        assert!(!c.nonce_vale(n.as_bytes(), end("10.0.0.1:1001"), t1));
        assert!(!c.nonce_vale(b"lixo", a, t1));
        assert!(!c.nonce_vale(b"0000000zzzzzzzzzzzzzzzz", a, t1));
        let mut estragada = n.into_bytes();
        if let Some(ultimo) = estragada.last_mut() {
            *ultimo = if *ultimo == b'0' { b'1' } else { b'0' };
        }
        assert!(!c.nonce_vale(&estragada, a, t1));
        // Uma NONCE de outro repasse (outro segredo) não vale aqui.
        let outro = Credenciais::novas([9; 32], "seele".into(), t0);
        assert!(!c.nonce_vale(outro.nonce(a, t1).as_bytes(), a, t1));
    }
}
