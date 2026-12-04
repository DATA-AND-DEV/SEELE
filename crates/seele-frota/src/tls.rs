//! **O TLS mútuo entre o controlador e o agente**, com chaves Ed25519 e
//! alfinetes, sem autoridade certificadora nenhuma.
//!
//! Cada ponta gera, uma vez, uma chave Ed25519 e um certificado autoassinado
//! dela ([`Identidade`]), e guarda os dois numa pasta só sua. O **alfinete**
//! ([`Alfinete`]) é o SHA-256 do certificado: quem conhece o alfinete do outro
//! sabe com quem está falando.
//!
//! - O **agente** conhece o alfinete do controlador desde o nascimento (vai no
//!   cloud-init, que é público para quem tem o token da Vultr: um alfinete não
//!   é segredo) e só aceita conexão de quem apresenta esse certificado
//!   ([`config_do_agente`]). Sem certificado de cliente, nem o aperto de mão
//!   termina.
//! - O **controlador** aprende o alfinete do agente no registro ([`Alvo::Observar`]
//!   e [`prova_de_registro`]) e a partir daí só fala com ele
//!   ([`Alvo::Fixado`]).
//!
//! # O registro, sem confiar no primeiro contato
//!
//! O cloud-init leva também uma **ficha de registro**: 32 bytes sorteados pelo
//! controlador para aquele host. No primeiro contato o controlador aceita
//! qualquer certificado, anota o alfinete que viu, e pede a prova: o agente
//! responde `HMAC-SHA256(ficha, ROTULO_DO_REGISTRO || alfinete do próprio
//! certificado)`. O controlador confere com o alfinete **que ele viu**. Quem
//! estivesse no meio, com outro certificado, precisaria da ficha para provar
//! o dele; e repassar a prova do agente de verdade não serve, porque ela é
//! sobre o alfinete do agente, e não sobre o do intruso.
//!
//! Só TLS 1.3, e o provedor `ring` de sempre.

use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex};

use hmac::{Hmac, KeyInit as _, Mac as _};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::WebPkiSupportedAlgorithms;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::{CertificateError, DigitallySignedStruct, DistinguishedName, SignatureScheme};
use sha2::{Digest as _, Sha256};

/// O que vai antes do alfinete na prova de registro.
pub const ROTULO_DO_REGISTRO: &[u8] = b"seele/frota/registro/v1";

/// O SHA-256 de um certificado.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Alfinete(pub [u8; 32]);

impl std::fmt::Debug for Alfinete {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Alfinete({})", self.em_hex())
    }
}

impl Alfinete {
    /// O alfinete de um certificado em DER.
    #[must_use]
    pub fn do_certificado(der: &[u8]) -> Self {
        Self(Sha256::digest(der).into())
    }

    /// Em hexadecimal minúsculo, 64 caracteres.
    #[must_use]
    pub fn em_hex(&self) -> String {
        hex(&self.0)
    }

    /// De 64 hexadecimais.
    #[must_use]
    pub fn do_hex(texto: &str) -> Option<Self> {
        de_hex::<32>(texto).map(Self)
    }
}

/// Bytes em hexadecimal minúsculo.
#[must_use]
pub fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(s, "{b:02x}");
    }
    s
}

/// `N` bytes de `2N` hexadecimais (maiúsculas ou minúsculas).
#[must_use]
pub fn de_hex<const N: usize>(texto: &str) -> Option<[u8; N]> {
    let texto = texto.trim().as_bytes();
    if texto.len() != N * 2 {
        return None;
    }
    let mut saida = [0u8; N];
    for (byte, par) in saida.iter_mut().zip(texto.chunks_exact(2)) {
        let alto = char::from(*par.first()?).to_digit(16)?;
        let baixo = char::from(*par.get(1)?).to_digit(16)?;
        *byte = u8::try_from(alto * 16 + baixo).ok()?;
    }
    Some(saida)
}

/// A chave e o certificado de uma ponta.
#[derive(Clone)]
pub struct Identidade {
    certificado: Vec<u8>,
    chave_pkcs8: Vec<u8>,
}

impl std::fmt::Debug for Identidade {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Identidade")
            .field("alfinete", &self.alfinete())
            .finish_non_exhaustive()
    }
}

const ARQUIVO_DO_CERTIFICADO: &str = "certificado.der";
const ARQUIVO_DA_CHAVE: &str = "chave.pkcs8";

impl Identidade {
    /// Gera uma chave Ed25519 nova e o certificado autoassinado dela.
    ///
    /// # Errors
    ///
    /// O `rcgen` não gerou.
    pub fn gerar(nome: &str) -> io::Result<Self> {
        let chave = rcgen::KeyPair::generate_for(&rcgen::PKCS_ED25519).map_err(io::Error::other)?;
        let certificado = rcgen::CertificateParams::new(vec![nome.to_owned()])
            .map_err(io::Error::other)?
            .self_signed(&chave)
            .map_err(io::Error::other)?;
        Ok(Self {
            certificado: certificado.der().to_vec(),
            chave_pkcs8: chave.serialize_der(),
        })
    }

    /// Lê a identidade da `pasta`, ou gera uma e grava lá (a chave com `0600`).
    ///
    /// # Errors
    ///
    /// A pasta não abre ou não aceita escrita.
    pub fn carregar_ou_criar(pasta: &Path, nome: &str) -> io::Result<Self> {
        let certificado = pasta.join(ARQUIVO_DO_CERTIFICADO);
        let chave = pasta.join(ARQUIVO_DA_CHAVE);
        if certificado.exists() && chave.exists() {
            return Ok(Self {
                certificado: std::fs::read(certificado)?,
                chave_pkcs8: std::fs::read(chave)?,
            });
        }
        std::fs::create_dir_all(pasta)?;
        let nova = Self::gerar(nome)?;
        crate::arquivo::gravar_privado(&chave, &nova.chave_pkcs8)?;
        std::fs::write(certificado, &nova.certificado)?;
        Ok(nova)
    }

    /// O alfinete do certificado.
    #[must_use]
    pub fn alfinete(&self) -> Alfinete {
        Alfinete::do_certificado(&self.certificado)
    }

    fn cadeia(&self) -> Vec<CertificateDer<'static>> {
        vec![CertificateDer::from(self.certificado.clone())]
    }

    fn chave(&self) -> PrivateKeyDer<'static> {
        PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(self.chave_pkcs8.clone()))
    }
}

/// A prova de registro: `HMAC-SHA256(ficha, ROTULO_DO_REGISTRO || alfinete)`.
#[must_use]
pub fn prova_de_registro(ficha: &[u8; 32], alfinete: &Alfinete) -> [u8; 32] {
    let mut mac = <Hmac<Sha256>>::new_from_slice(ficha).unwrap_or_else(|_| {
        // O HMAC aceita chave de qualquer tamanho; isto não acontece.
        <Hmac<Sha256>>::new_from_slice(&[0]).unwrap_or_else(|_| unreachable!())
    });
    mac.update(ROTULO_DO_REGISTRO);
    mac.update(&alfinete.0);
    mac.finalize().into_bytes().into()
}

/// Compara sem atalho: o tempo não diz quantos bytes bateram.
#[must_use]
pub fn iguais(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Com quem o controlador aceita falar.
#[derive(Debug, Clone)]
pub enum Alvo {
    /// Só com o dono deste alfinete.
    Fixado(Alfinete),
    /// Com qualquer um, anotando o alfinete visto (o registro).
    Observar(Arc<Mutex<Option<Alfinete>>>),
}

fn provedor() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

fn algoritmos() -> WebPkiSupportedAlgorithms {
    rustls::crypto::ring::default_provider().signature_verification_algorithms
}

#[derive(Debug)]
struct VerificadorDoAgente {
    alvo: Alvo,
    algoritmos: WebPkiSupportedAlgorithms,
}

impl ServerCertVerifier for VerificadorDoAgente {
    fn verify_server_cert(
        &self,
        certificado: &CertificateDer<'_>,
        _intermediarios: &[CertificateDer<'_>],
        _nome: &ServerName<'_>,
        _ocsp: &[u8],
        _agora: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let visto = Alfinete::do_certificado(certificado);
        match &self.alvo {
            Alvo::Fixado(esperado) if iguais(&esperado.0, &visto.0) => {
                Ok(ServerCertVerified::assertion())
            }
            Alvo::Fixado(_) => Err(rustls::Error::InvalidCertificate(
                CertificateError::ApplicationVerificationFailure,
            )),
            Alvo::Observar(anotado) => {
                *anotado.lock().unwrap_or_else(|e| e.into_inner()) = Some(visto);
                Ok(ServerCertVerified::assertion())
            }
        }
    }

    fn verify_tls12_signature(
        &self,
        mensagem: &[u8],
        certificado: &CertificateDer<'_>,
        assinatura: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(mensagem, certificado, assinatura, &self.algoritmos)
    }

    fn verify_tls13_signature(
        &self,
        mensagem: &[u8],
        certificado: &CertificateDer<'_>,
        assinatura: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(mensagem, certificado, assinatura, &self.algoritmos)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algoritmos.supported_schemes()
    }
}

#[derive(Debug)]
struct VerificadorDoControlador {
    controlador: Alfinete,
    algoritmos: WebPkiSupportedAlgorithms,
}

impl ClientCertVerifier for VerificadorDoControlador {
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }

    fn verify_client_cert(
        &self,
        certificado: &CertificateDer<'_>,
        _intermediarios: &[CertificateDer<'_>],
        _agora: UnixTime,
    ) -> Result<ClientCertVerified, rustls::Error> {
        if iguais(
            &Alfinete::do_certificado(certificado).0,
            &self.controlador.0,
        ) {
            Ok(ClientCertVerified::assertion())
        } else {
            Err(rustls::Error::InvalidCertificate(
                CertificateError::ApplicationVerificationFailure,
            ))
        }
    }

    fn verify_tls12_signature(
        &self,
        mensagem: &[u8],
        certificado: &CertificateDer<'_>,
        assinatura: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(mensagem, certificado, assinatura, &self.algoritmos)
    }

    fn verify_tls13_signature(
        &self,
        mensagem: &[u8],
        certificado: &CertificateDer<'_>,
        assinatura: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(mensagem, certificado, assinatura, &self.algoritmos)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algoritmos.supported_schemes()
    }
}

/// O TLS do lado do controlador, ao falar com um agente.
///
/// # Errors
///
/// A chave da identidade não serve ao `rustls`.
pub fn config_do_controlador(
    identidade: &Identidade,
    alvo: Alvo,
) -> io::Result<rustls::ClientConfig> {
    rustls::ClientConfig::builder_with_provider(provedor())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(io::Error::other)?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(VerificadorDoAgente {
            alvo,
            algoritmos: algoritmos(),
        }))
        .with_client_auth_cert(identidade.cadeia(), identidade.chave())
        .map_err(io::Error::other)
}

/// O TLS do lado do agente: só o controlador do alfinete dado entra.
///
/// # Errors
///
/// A chave da identidade não serve ao `rustls`.
pub fn config_do_agente(
    identidade: &Identidade,
    controlador: Alfinete,
) -> io::Result<rustls::ServerConfig> {
    let mut config = rustls::ServerConfig::builder_with_provider(provedor())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(io::Error::other)?
        .with_client_cert_verifier(Arc::new(VerificadorDoControlador {
            controlador,
            algoritmos: algoritmos(),
        }))
        .with_single_cert(identidade.cadeia(), identidade.chave())
        .map_err(io::Error::other)?;
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(config)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn identidade_guardada_volta_igual() {
        let pasta = tempfile::tempdir().unwrap();
        let a = Identidade::carregar_ou_criar(pasta.path(), "agente").unwrap();
        let b = Identidade::carregar_ou_criar(pasta.path(), "agente").unwrap();
        assert_eq!(a.alfinete(), b.alfinete());
        assert_ne!(
            Identidade::gerar("agente").unwrap().alfinete(),
            a.alfinete()
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let modo = std::fs::metadata(pasta.path().join(ARQUIVO_DA_CHAVE))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(modo & 0o777, 0o600);
        }
    }

    #[test]
    fn alfinete_em_hex_e_de_volta() {
        let a = Identidade::gerar("x").unwrap().alfinete();
        assert_eq!(Alfinete::do_hex(&a.em_hex()), Some(a));
        assert_eq!(Alfinete::do_hex(&a.em_hex().to_uppercase()), Some(a));
        assert_eq!(Alfinete::do_hex("abc"), None);
    }

    #[test]
    fn a_prova_prende_a_ficha_e_o_alfinete() {
        let a = Alfinete([1; 32]);
        let b = Alfinete([2; 32]);
        assert_eq!(
            prova_de_registro(&[7; 32], &a),
            prova_de_registro(&[7; 32], &a)
        );
        assert_ne!(
            prova_de_registro(&[7; 32], &a),
            prova_de_registro(&[8; 32], &a)
        );
        assert_ne!(
            prova_de_registro(&[7; 32], &a),
            prova_de_registro(&[7; 32], &b)
        );
    }

    #[test]
    fn as_configs_sobem_com_ed25519() {
        let c = Identidade::gerar("controlador").unwrap();
        let a = Identidade::gerar("agente").unwrap();
        config_do_controlador(&c, Alvo::Fixado(a.alfinete())).unwrap();
        config_do_agente(&a, c.alfinete()).unwrap();
    }
}
