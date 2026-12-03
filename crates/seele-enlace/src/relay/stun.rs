//! O pedaço do STUN (RFC 8489) e do TURN (RFC 8656) que o cliente de relay
//! fala: ler e escrever mensagens, os endereços com XOR, a integridade com a
//! credencial de longo prazo, e o ChannelData.
//!
//! **Nada aqui confia no que chega.** Toda leitura confere tamanho antes de
//! tocar no byte, e uma mensagem malformada é `None`, nunca um pânico: o que
//! vem do servidor TURN é entrada da rede como qualquer outra.
//!
//! Público (escondido da documentação) só para o servidor TURN de teste em
//! `tests/`, que fala o mesmo fio. Os vetores do RFC 5769 conferem este codec
//! por fora, para um erro simétrico entre o cliente e o servidor de teste não
//! passar despercebido.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

/// O cookie mágico de todo STUN moderno.
pub const MAGIA: u32 = 0x2112_A442;
/// O cabeçalho de uma mensagem STUN.
pub const CABECALHO: usize = 20;
/// O XOR do FINGERPRINT (RFC 8489, 14.7): «STUN» em ASCII.
const XOR_DA_IMPRESSAO: u32 = 0x5354_554E;

/// Os métodos que o cliente usa.
pub mod metodo {
    /// Binding (só para reconhecer, nunca mandado ao servidor TURN).
    pub const BINDING: u16 = 0x001;
    /// Allocate.
    pub const ALLOCATE: u16 = 0x003;
    /// Refresh.
    pub const REFRESH: u16 = 0x004;
    /// Send (indicação).
    pub const SEND: u16 = 0x006;
    /// Data (indicação).
    pub const DATA: u16 = 0x007;
    /// CreatePermission.
    pub const CREATE_PERMISSION: u16 = 0x008;
    /// ChannelBind.
    pub const CHANNEL_BIND: u16 = 0x009;
}

/// Os atributos que o cliente lê ou escreve.
pub mod atributo {
    /// MAPPED-ADDRESS (só leitura, por compatibilidade).
    pub const MAPPED_ADDRESS: u16 = 0x0001;
    /// USERNAME.
    pub const USERNAME: u16 = 0x0006;
    /// MESSAGE-INTEGRITY.
    pub const MESSAGE_INTEGRITY: u16 = 0x0008;
    /// ERROR-CODE.
    pub const ERROR_CODE: u16 = 0x0009;
    /// CHANNEL-NUMBER.
    pub const CHANNEL_NUMBER: u16 = 0x000C;
    /// LIFETIME.
    pub const LIFETIME: u16 = 0x000D;
    /// XOR-PEER-ADDRESS.
    pub const XOR_PEER_ADDRESS: u16 = 0x0012;
    /// DATA.
    pub const DATA: u16 = 0x0013;
    /// REALM.
    pub const REALM: u16 = 0x0014;
    /// NONCE.
    pub const NONCE: u16 = 0x0015;
    /// XOR-RELAYED-ADDRESS.
    pub const XOR_RELAYED_ADDRESS: u16 = 0x0016;
    /// REQUESTED-TRANSPORT.
    pub const REQUESTED_TRANSPORT: u16 = 0x0019;
    /// XOR-MAPPED-ADDRESS.
    pub const XOR_MAPPED_ADDRESS: u16 = 0x0020;
    /// SOFTWARE.
    pub const SOFTWARE: u16 = 0x8022;
    /// FINGERPRINT.
    pub const FINGERPRINT: u16 = 0x8028;
}

/// A classe de uma mensagem STUN.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Classe {
    /// Pedido.
    Pedido,
    /// Indicação.
    Indicacao,
    /// Resposta de sucesso.
    Sucesso,
    /// Resposta de erro.
    Erro,
}

/// O tipo de mensagem (14 bits) a partir do método e da classe (RFC 8489, 5).
#[must_use]
pub fn tipo(metodo: u16, classe: Classe) -> u16 {
    let (c0, c1) = match classe {
        Classe::Pedido => (0, 0),
        Classe::Indicacao => (1, 0),
        Classe::Sucesso => (0, 1),
        Classe::Erro => (1, 1),
    };
    let m = metodo & 0x0FFF;
    (m & 0x000F) | ((m & 0x0070) << 1) | ((m & 0x0F80) << 2) | (c0 << 4) | (c1 << 8)
}

/// O método e a classe de um tipo de mensagem.
#[must_use]
pub fn separar_tipo(t: u16) -> (u16, Classe) {
    let metodo = (t & 0x000F) | ((t >> 1) & 0x0070) | ((t >> 2) & 0x0F80);
    let classe = match ((t >> 4) & 1, (t >> 8) & 1) {
        (0, 0) => Classe::Pedido,
        (1, 0) => Classe::Indicacao,
        (0, _) => Classe::Sucesso,
        _ => Classe::Erro,
    };
    (metodo, classe)
}

/// A chave da credencial de longo prazo: `MD5(usuário ":" realm ":" senha)`
/// (RFC 8489, 9.2.2). Sem SASLprep: as credenciais que o SEELE usa (as da
/// Cloudflare e as que o repasse emite) são ASCII.
#[must_use]
pub fn chave_longa(usuario: &str, realm: &str, senha: &str) -> [u8; 16] {
    use md5::Digest;
    let mut md5 = md5::Md5::new();
    md5.update(usuario.as_bytes());
    md5.update(b":");
    md5.update(realm.as_bytes());
    md5.update(b":");
    md5.update(senha.as_bytes());
    md5.finalize().into()
}

/// Uma mensagem STUN lida, com os atributos apontando para os bytes dela.
#[derive(Debug, Clone)]
pub struct Mensagem<'a> {
    /// O método.
    pub metodo: u16,
    /// A classe.
    pub classe: Classe,
    /// O identificador da transação.
    pub transacao: [u8; 12],
    bytes: &'a [u8],
    atributos: Vec<(u16, &'a [u8])>,
    /// Onde começa o MESSAGE-INTEGRITY, se houver.
    integridade_em: Option<usize>,
}

impl<'a> Mensagem<'a> {
    /// Lê uma mensagem STUN inteira. `None` para o que não for uma.
    #[must_use]
    pub fn ler(bytes: &'a [u8]) -> Option<Self> {
        let cabecalho = bytes.get(..CABECALHO)?;
        let t = u16::from_be_bytes([*cabecalho.first()?, *cabecalho.get(1)?]);
        if t & 0xC000 != 0 {
            return None;
        }
        let tamanho = usize::from(u16::from_be_bytes([*cabecalho.get(2)?, *cabecalho.get(3)?]));
        let magia = u32::from_be_bytes(cabecalho.get(4..8)?.try_into().ok()?);
        if magia != MAGIA || tamanho % 4 != 0 || bytes.len() != CABECALHO + tamanho {
            return None;
        }
        let transacao: [u8; 12] = cabecalho.get(8..20)?.try_into().ok()?;
        let (metodo, classe) = separar_tipo(t);
        let mut atributos = Vec::new();
        let mut integridade_em = None;
        let mut pos = CABECALHO;
        while pos < bytes.len() {
            let cab = bytes.get(pos..pos + 4)?;
            let tipo_attr = u16::from_be_bytes([*cab.first()?, *cab.get(1)?]);
            let len = usize::from(u16::from_be_bytes([*cab.get(2)?, *cab.get(3)?]));
            let valor = bytes.get(pos + 4..pos + 4 + len)?;
            if tipo_attr == atributo::MESSAGE_INTEGRITY && integridade_em.is_none() {
                integridade_em = Some(pos);
            }
            // Depois do MESSAGE-INTEGRITY só vale o FINGERPRINT (RFC 8489,
            // 14.5): o resto é ignorado, e não pode mudar o que foi conferido.
            if integridade_em.is_none_or(|em| em == pos || tipo_attr == atributo::FINGERPRINT) {
                atributos.push((tipo_attr, valor));
            }
            pos += 4 + len.div_ceil(4) * 4;
        }
        if pos != bytes.len() {
            return None;
        }
        Some(Self {
            metodo,
            classe,
            transacao,
            bytes,
            atributos,
            integridade_em,
        })
    }

    /// O valor do primeiro atributo deste tipo.
    #[must_use]
    pub fn atributo(&self, tipo: u16) -> Option<&'a [u8]> {
        self.atributos
            .iter()
            .find(|(t, _)| *t == tipo)
            .map(|(_, valor)| *valor)
    }

    /// Todos os valores deste tipo, na ordem.
    pub fn atributos(&self, tipo: u16) -> impl Iterator<Item = &'a [u8]> + '_ {
        self.atributos
            .iter()
            .filter(move |(t, _)| *t == tipo)
            .map(|(_, valor)| *valor)
    }

    /// Um atributo de texto (USERNAME, REALM, NONCE…).
    #[must_use]
    pub fn texto(&self, tipo: u16) -> Option<&'a str> {
        std::str::from_utf8(self.atributo(tipo)?).ok()
    }

    /// Um endereço com XOR (XOR-MAPPED-ADDRESS, XOR-PEER-ADDRESS…).
    #[must_use]
    pub fn endereco_xor(&self, tipo: u16) -> Option<SocketAddr> {
        ler_endereco_xor(self.atributo(tipo)?, &self.transacao)
    }

    /// Todos os endereços com XOR deste tipo.
    pub fn enderecos_xor(&self, tipo: u16) -> impl Iterator<Item = SocketAddr> + '_ {
        let transacao = self.transacao;
        self.atributos(tipo)
            .filter_map(move |valor| ler_endereco_xor(valor, &transacao))
    }

    /// Um atributo de 32 bits (LIFETIME).
    #[must_use]
    pub fn u32(&self, tipo: u16) -> Option<u32> {
        Some(u32::from_be_bytes(self.atributo(tipo)?.try_into().ok()?))
    }

    /// O código e o texto do ERROR-CODE.
    #[must_use]
    pub fn erro(&self) -> Option<(u16, String)> {
        let valor = self.atributo(atributo::ERROR_CODE)?;
        let classe = u16::from(*valor.get(2)? & 0x07);
        let numero = u16::from(*valor.get(3)?);
        let texto = String::from_utf8_lossy(valor.get(4..)?).into_owned();
        Some((classe * 100 + numero, texto))
    }

    /// Se a mensagem tem MESSAGE-INTEGRITY.
    #[must_use]
    pub fn tem_integridade(&self) -> bool {
        self.integridade_em.is_some()
    }

    /// Confere o MESSAGE-INTEGRITY com `chave` (RFC 8489, 14.5).
    #[must_use]
    pub fn confere(&self, chave: &[u8]) -> bool {
        let Some(em) = self.integridade_em else {
            return false;
        };
        let Some(recebido) = self.atributo(atributo::MESSAGE_INTEGRITY) else {
            return false;
        };
        let Some(antes) = self.bytes.get(..em) else {
            return false;
        };
        let (Some(inicio), Some(resto)) = (antes.get(..2), antes.get(4..)) else {
            return false;
        };
        // O tamanho do cabeçalho como se o MESSAGE-INTEGRITY fosse o último.
        let Ok(tamanho) = u16::try_from(em + 24 - CABECALHO) else {
            return false;
        };
        let calculado = crate::cripto::hmac_sha1(chave, &[inicio, &tamanho.to_be_bytes(), resto]);
        constante_igual(&calculado, recebido)
    }
}

/// Compara sem sair cedo.
fn constante_igual(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0_u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn ler_endereco_xor(valor: &[u8], transacao: &[u8; 12]) -> Option<SocketAddr> {
    let familia = *valor.get(1)?;
    let porta = u16::from_be_bytes([*valor.get(2)?, *valor.get(3)?]) ^ ((MAGIA >> 16) as u16);
    match familia {
        0x01 => {
            let ip: [u8; 4] = valor.get(4..8)?.try_into().ok()?;
            let ip = u32::from_be_bytes(ip) ^ MAGIA;
            Some(SocketAddr::new(IpAddr::V4(Ipv4Addr::from(ip)), porta))
        }
        0x02 => {
            let ip: [u8; 16] = valor.get(4..20)?.try_into().ok()?;
            let mut mascara = [0_u8; 16];
            mascara[..4].copy_from_slice(&MAGIA.to_be_bytes());
            mascara[4..].copy_from_slice(transacao);
            let mut saida = [0_u8; 16];
            for ((s, i), m) in saida.iter_mut().zip(ip).zip(mascara) {
                *s = i ^ m;
            }
            Some(SocketAddr::new(IpAddr::V6(Ipv6Addr::from(saida)), porta))
        }
        _ => None,
    }
}

/// O valor de um atributo de endereço com XOR.
#[must_use]
pub fn valor_endereco_xor(endereco: SocketAddr, transacao: &[u8; 12]) -> Vec<u8> {
    let porta = endereco.port() ^ ((MAGIA >> 16) as u16);
    let mut valor = Vec::with_capacity(20);
    match endereco.ip() {
        IpAddr::V4(ip) => {
            valor.extend_from_slice(&[0, 0x01]);
            valor.extend_from_slice(&porta.to_be_bytes());
            valor.extend_from_slice(&(u32::from(ip) ^ MAGIA).to_be_bytes());
        }
        IpAddr::V6(ip) => {
            valor.extend_from_slice(&[0, 0x02]);
            valor.extend_from_slice(&porta.to_be_bytes());
            let mut mascara = [0_u8; 16];
            mascara[..4].copy_from_slice(&MAGIA.to_be_bytes());
            mascara[4..].copy_from_slice(transacao);
            for (byte, m) in ip.octets().into_iter().zip(mascara) {
                valor.push(byte ^ m);
            }
        }
    }
    valor
}

/// Uma mensagem STUN sendo escrita.
#[derive(Debug, Clone)]
pub struct Escrita {
    buf: Vec<u8>,
    transacao: [u8; 12],
}

impl Escrita {
    /// Começa uma mensagem.
    #[must_use]
    pub fn nova(metodo: u16, classe: Classe, transacao: [u8; 12]) -> Self {
        let mut buf = Vec::with_capacity(128);
        buf.extend_from_slice(&tipo(metodo, classe).to_be_bytes());
        buf.extend_from_slice(&[0, 0]);
        buf.extend_from_slice(&MAGIA.to_be_bytes());
        buf.extend_from_slice(&transacao);
        Self { buf, transacao }
    }

    /// A transação desta mensagem.
    #[must_use]
    pub fn transacao(&self) -> [u8; 12] {
        self.transacao
    }

    fn acertar_tamanho(&mut self) {
        let tamanho = u16::try_from(self.buf.len() - CABECALHO).unwrap_or(u16::MAX);
        if let Some(campo) = self.buf.get_mut(2..4) {
            campo.copy_from_slice(&tamanho.to_be_bytes());
        }
    }

    /// Acrescenta um atributo, com o enchimento até 4 bytes.
    #[must_use]
    pub fn atributo(mut self, tipo: u16, valor: &[u8]) -> Self {
        let len = u16::try_from(valor.len()).unwrap_or(u16::MAX);
        self.buf.extend_from_slice(&tipo.to_be_bytes());
        self.buf.extend_from_slice(&len.to_be_bytes());
        self.buf.extend_from_slice(valor);
        let enchimento = valor.len().div_ceil(4) * 4 - valor.len();
        self.buf.extend(std::iter::repeat_n(0, enchimento));
        self.acertar_tamanho();
        self
    }

    /// Acrescenta um atributo de 32 bits.
    #[must_use]
    pub fn u32(self, tipo: u16, valor: u32) -> Self {
        self.atributo(tipo, &valor.to_be_bytes())
    }

    /// Acrescenta um endereço com XOR.
    #[must_use]
    pub fn endereco_xor(self, tipo: u16, endereco: SocketAddr) -> Self {
        let valor = valor_endereco_xor(endereco, &self.transacao);
        self.atributo(tipo, &valor)
    }

    /// Acrescenta um ERROR-CODE.
    #[must_use]
    pub fn erro(self, codigo: u16, texto: &str) -> Self {
        let mut valor = vec![
            0,
            0,
            u8::try_from(codigo / 100).unwrap_or(0),
            (codigo % 100) as u8,
        ];
        valor.extend_from_slice(texto.as_bytes());
        self.atributo(atributo::ERROR_CODE, &valor)
    }

    /// Acrescenta o MESSAGE-INTEGRITY com `chave`.
    #[must_use]
    pub fn integridade(mut self, chave: &[u8]) -> Self {
        let tamanho = u16::try_from(self.buf.len() + 24 - CABECALHO).unwrap_or(u16::MAX);
        if let Some(campo) = self.buf.get_mut(2..4) {
            campo.copy_from_slice(&tamanho.to_be_bytes());
        }
        let mac = crate::cripto::hmac_sha1(chave, &[&self.buf]);
        self.atributo(atributo::MESSAGE_INTEGRITY, &mac)
    }

    /// Acrescenta o FINGERPRINT.
    #[must_use]
    pub fn impressao(mut self) -> Self {
        let tamanho = u16::try_from(self.buf.len() + 8 - CABECALHO).unwrap_or(u16::MAX);
        if let Some(campo) = self.buf.get_mut(2..4) {
            campo.copy_from_slice(&tamanho.to_be_bytes());
        }
        let crc = crc32fast::hash(&self.buf) ^ XOR_DA_IMPRESSAO;
        self.u32(atributo::FINGERPRINT, crc)
    }

    /// Os bytes da mensagem.
    #[must_use]
    pub fn bytes(self) -> Vec<u8> {
        self.buf
    }
}

/// O menor e o maior número de canal (RFC 8656, 12).
pub const CANAIS: std::ops::RangeInclusive<u16> = 0x4000..=0x4FFF;

/// Se este primeiro byte é de um ChannelData (64 a 79, RFC 7983).
#[must_use]
pub fn e_channel_data(primeiro: u8) -> bool {
    (64..=79).contains(&primeiro)
}

/// Um ChannelData: o número, o tamanho e os dados (RFC 8656, 12.4). Sobre UDP
/// o enchimento não é preciso, e não vai.
#[must_use]
pub fn channel_data(numero: u16, dados: &[u8]) -> Vec<u8> {
    let mut saida = Vec::with_capacity(4 + dados.len());
    saida.extend_from_slice(&numero.to_be_bytes());
    saida.extend_from_slice(&u16::try_from(dados.len()).unwrap_or(u16::MAX).to_be_bytes());
    saida.extend_from_slice(dados);
    saida
}

/// Lê um ChannelData: o número e os dados. Aceita enchimento depois deles.
#[must_use]
pub fn ler_channel_data(bytes: &[u8]) -> Option<(u16, &[u8])> {
    let numero = u16::from_be_bytes([*bytes.first()?, *bytes.get(1)?]);
    if !CANAIS.contains(&numero) {
        return None;
    }
    let len = usize::from(u16::from_be_bytes([*bytes.get(2)?, *bytes.get(3)?]));
    Some((numero, bytes.get(4..4 + len)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(texto: &str) -> Vec<u8> {
        let limpo: String = texto.chars().filter(|c| !c.is_whitespace()).collect();
        (0..limpo.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&limpo[i..i + 2], 16).unwrap())
            .collect()
    }

    const SENHA_5769: &str = "VOkJxbRl1RmTxUk/WvJxBt";

    /// RFC 5769, 2.1: o pedido de amostra.
    fn pedido_5769() -> Vec<u8> {
        hex("000100582112a442b7e7a701bc34d686fa87dfae
             802200105354554e2074657374206 36c69656e74
             002400046e0001ff
             80290008932ff9b151263b36
             000600096576746a3a68367659202020
             000800149aeaa70cbfd8cb56781ef2b5b2d3f249c1b571a2
             80280004e57a3bcf")
    }

    /// RFC 5769, 2.2: a resposta IPv4 de amostra.
    fn resposta_5769() -> Vec<u8> {
        hex("0101003c2112a442b7e7a701bc34d686fa87dfae
             8022000b7465737420766563746f7220
             002000080001a147e112a643
             000800142b91f599fd9e90c38c7489f92af9ba53f06be7d7
             80280004c07d4c96")
    }

    #[test]
    fn o_pedido_do_rfc_5769_le_e_confere() {
        let bytes = pedido_5769();
        let m = Mensagem::ler(&bytes).unwrap();
        assert_eq!(m.metodo, metodo::BINDING);
        assert_eq!(m.classe, Classe::Pedido);
        assert_eq!(m.texto(atributo::USERNAME), Some("evtj:h6vY"));
        assert!(m.confere(SENHA_5769.as_bytes()));
        assert!(!m.confere(b"outra senha"));
    }

    #[test]
    fn a_resposta_do_rfc_5769_da_o_endereco_e_confere() {
        let bytes = resposta_5769();
        let m = Mensagem::ler(&bytes).unwrap();
        assert_eq!(m.classe, Classe::Sucesso);
        assert_eq!(
            m.endereco_xor(atributo::XOR_MAPPED_ADDRESS),
            Some("192.0.2.1:32853".parse().unwrap())
        );
        assert!(m.confere(SENHA_5769.as_bytes()));
    }

    #[test]
    fn escrever_o_pedido_do_rfc_5769_da_os_mesmos_bytes() {
        let transacao: [u8; 12] = hex("b7e7a701bc34d686fa87dfae").try_into().unwrap();
        let bytes = Escrita::nova(metodo::BINDING, Classe::Pedido, transacao)
            .atributo(atributo::SOFTWARE, b"STUN test client")
            .u32(0x0024, 0x6e00_01ff)
            .atributo(0x8029, &hex("932ff9b151263b36"))
            .atributo(atributo::USERNAME, b"evtj:h6vY")
            .integridade(SENHA_5769.as_bytes())
            .impressao()
            .bytes();
        // O RFC enche o USERNAME com espaços; aqui o enchimento é zero, que é
        // o que o RFC 8489 pede a quem escreve. Fora esses três bytes (e o
        // MAC e o CRC que dependem deles), é igual.
        let mut esperado = pedido_5769();
        esperado[73..76].copy_from_slice(&[0, 0, 0]);
        assert_eq!(bytes[..76], esperado[..76]);
        let lida = Mensagem::ler(&bytes).unwrap();
        assert!(lida.confere(SENHA_5769.as_bytes()));
    }

    #[test]
    fn o_tipo_vai_e_volta_para_cada_metodo_e_classe() {
        for m in [
            metodo::ALLOCATE,
            metodo::REFRESH,
            metodo::SEND,
            metodo::DATA,
            metodo::CREATE_PERMISSION,
            metodo::CHANNEL_BIND,
        ] {
            for c in [
                Classe::Pedido,
                Classe::Indicacao,
                Classe::Sucesso,
                Classe::Erro,
            ] {
                assert_eq!(separar_tipo(tipo(m, c)), (m, c));
            }
        }
        assert_eq!(tipo(metodo::ALLOCATE, Classe::Pedido), 0x0003);
        assert_eq!(tipo(metodo::ALLOCATE, Classe::Sucesso), 0x0103);
        assert_eq!(tipo(metodo::ALLOCATE, Classe::Erro), 0x0113);
        assert_eq!(tipo(metodo::SEND, Classe::Indicacao), 0x0016);
        assert_eq!(tipo(metodo::DATA, Classe::Indicacao), 0x0017);
    }

    #[test]
    fn a_chave_longa_e_o_md5_de_usuario_realm_senha() {
        // MD5("user:realm:pass"), calculado por fora.
        assert_eq!(
            chave_longa("user", "realm", "pass").to_vec(),
            hex("8493fbc53ba582fb4c044c456bdc40eb")
        );
    }

    #[test]
    fn enderecos_xor_vao_e_voltam_nas_duas_familias() {
        let transacao = [7_u8; 12];
        for endereco in ["203.0.113.9:50000", "[2001:db8::1]:3478"] {
            let endereco: SocketAddr = endereco.parse().unwrap();
            let bytes = Escrita::nova(metodo::SEND, Classe::Indicacao, transacao)
                .endereco_xor(atributo::XOR_PEER_ADDRESS, endereco)
                .bytes();
            let m = Mensagem::ler(&bytes).unwrap();
            assert_eq!(m.endereco_xor(atributo::XOR_PEER_ADDRESS), Some(endereco));
        }
    }

    #[test]
    fn o_erro_vai_e_volta() {
        let bytes = Escrita::nova(metodo::ALLOCATE, Classe::Erro, [1; 12])
            .erro(401, "Unauthorized")
            .bytes();
        let m = Mensagem::ler(&bytes).unwrap();
        assert_eq!(m.erro(), Some((401, "Unauthorized".to_owned())));
    }

    #[test]
    fn atributos_depois_da_integridade_sao_ignorados() {
        let bytes = Escrita::nova(metodo::ALLOCATE, Classe::Sucesso, [2; 12])
            .u32(atributo::LIFETIME, 600)
            .integridade(b"chave")
            .u32(atributo::LIFETIME, 1)
            .bytes();
        let m = Mensagem::ler(&bytes).unwrap();
        assert!(m.confere(b"chave"));
        assert_eq!(m.u32(atributo::LIFETIME), Some(600));
        assert_eq!(m.atributos(atributo::LIFETIME).count(), 1);
    }

    #[test]
    fn lixo_nunca_entra_em_panico() {
        let base = pedido_5769();
        for corte in 0..base.len() {
            let _ = Mensagem::ler(&base[..corte]);
        }
        let mut estragado = base.clone();
        for i in 0..estragado.len() {
            estragado[i] ^= 0xFF;
            let _ = Mensagem::ler(&estragado);
            let _ = ler_channel_data(&estragado);
            estragado[i] ^= 0xFF;
        }
        assert!(Mensagem::ler(&[]).is_none());
        assert!(ler_channel_data(&[0x40]).is_none());
    }

    #[test]
    fn o_channel_data_vai_e_volta_e_recusa_numero_fora_da_faixa() {
        let bytes = channel_data(0x4001, b"ola");
        assert!(e_channel_data(bytes[0]));
        assert_eq!(ler_channel_data(&bytes), Some((0x4001, &b"ola"[..])));
        let mut com_enchimento = bytes.clone();
        com_enchimento.push(0);
        assert_eq!(
            ler_channel_data(&com_enchimento),
            Some((0x4001, &b"ola"[..]))
        );
        assert!(ler_channel_data(&channel_data(0x3FFF, b"x")).is_none());
        assert!(ler_channel_data(&channel_data(0x4001, b"ola")[..5]).is_none());
    }
}
