//! A senha vira duas chaves (autenticação e cofre), e o cofre guarda a chave
//! da identidade cifrada no aparelho.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use seele_conta::cofre::{self, ErroDoCofre};
use seele_conta::senha::{self, Parametros, PARAMETROS};
use seele_conta::Aleatorio;

/// Acaso de teste: determinístico, nunca para produção.
struct Contador(u64);

impl Aleatorio for Contador {
    fn preencher(&mut self, destino: &mut [u8]) {
        for byte in destino {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            *byte = (self.0 >> 56) as u8;
        }
    }
}

/// Parâmetros baratos para os testes que não medem o Argon2id em si.
const RAPIDOS: Parametros = Parametros {
    memoria_kib: 64,
    passadas: 1,
    paralelismo: 1,
};

#[test]
fn os_parametros_fixos_estao_no_recomendado() {
    // RFC 9106 §4, segunda escolha recomendada (64 MiB, t=3), com p=1: o wasm
    // da página é uma linha só, e o nativo tem de dar a mesma chave.
    assert_eq!(PARAMETROS.memoria_kib, 64 * 1024);
    assert_eq!(PARAMETROS.passadas, 3);
    assert_eq!(PARAMETROS.paralelismo, 1);
}

#[test]
fn a_derivacao_e_determinista_e_separa_as_duas_chaves() {
    let sal = [42u8; 16];
    let a = senha::derivar_com("correta cavalo bateria", &sal, RAPIDOS).unwrap();
    let b = senha::derivar_com("correta cavalo bateria", &sal, RAPIDOS).unwrap();
    assert_eq!(a.auth, b.auth);
    assert_eq!(a.cofre.bytes(), b.cofre.bytes());
    assert_ne!(
        &a.auth,
        a.cofre.bytes(),
        "autenticação e cofre não podem coincidir"
    );
}

#[test]
fn senha_ou_sal_diferentes_dao_chaves_diferentes() {
    let sal = [1u8; 16];
    let base = senha::derivar_com("senha", &sal, RAPIDOS).unwrap();
    let outra_senha = senha::derivar_com("senhA", &sal, RAPIDOS).unwrap();
    let outro_sal = senha::derivar_com("senha", &[2u8; 16], RAPIDOS).unwrap();
    assert_ne!(base.auth, outra_senha.auth);
    assert_ne!(base.auth, outro_sal.auth);
    assert_ne!(base.cofre.bytes(), outro_sal.cofre.bytes());
}

#[test]
fn a_senha_vai_em_nfc() {
    // «ação» composta (NFC) e decomposta (NFD, como o macOS às vezes entrega).
    let nfc = "a\u{e7}\u{e3}o";
    let nfd = "ac\u{327}a\u{303}o";
    assert_ne!(nfc, nfd);
    let sal = [3u8; 16];
    let a = senha::derivar_com(nfc, &sal, RAPIDOS).unwrap();
    let b = senha::derivar_com(nfd, &sal, RAPIDOS).unwrap();
    assert_eq!(a.auth, b.auth);
}

#[test]
fn senha_vazia_e_recusada() {
    assert!(senha::derivar_com("", &[0u8; 16], RAPIDOS).is_err());
}

/// O vetor fixo do nativo e do wasm: com os parâmetros de produção, esta senha
/// e este sal dão sempre estas chaves. Se o nativo e a página divergirem, a
/// conta criada num não abre no outro — o teste do wasm (C4) repete este vetor.
#[test]
fn o_vetor_fixo_com_os_parametros_de_producao() {
    let chaves = senha::derivar("SEELE é nosso", &[0x5e; 16]).unwrap();
    let auth: String = chaves.auth.iter().map(|b| format!("{b:02x}")).collect();
    let cofre: String = chaves
        .cofre
        .bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(auth, VETOR_AUTH);
    assert_eq!(cofre, VETOR_COFRE);
}

// Calculados fora deste código: Argon2id do `argon2-cffi` (a referência em C
// do PHC) e HKDF-SHA-256 com o `hmac` da biblioteca padrão do Python.
const VETOR_AUTH: &str = "b6ba78c1a1b6af501d52d30ffd507f3396e88ba949b722e2a0b2155ca01f428a";
const VETOR_COFRE: &str = "36b226447d8e9204c46a34710606f461621059163cb45d34e26d8b75d8cc6ee5";

#[test]
fn o_sal_novo_tem_16_bytes_do_acaso() {
    let mut acaso = Contador(7);
    let a = senha::novo_sal(&mut acaso);
    let b = senha::novo_sal(&mut acaso);
    assert_eq!(a.len(), 16);
    assert_ne!(a, b);
}

#[test]
fn o_cofre_sela_e_abre_a_identidade() {
    let chaves = senha::derivar_com("senha boa", &[9u8; 16], RAPIDOS).unwrap();
    let identidade = [0xabu8; 32];
    let mut acaso = Contador(1);
    let selado = cofre::selar(&chaves.cofre, &identidade, &mut acaso);
    assert!(selado.len() <= 4096, "o cofre do contrato tem até 4 KiB");
    assert!(!selado.windows(32).any(|w| w == identidade));
    assert_eq!(cofre::abrir(&chaves.cofre, &selado).unwrap(), identidade);
    // Dois selos da mesma chave não se repetem (nonce novo a cada vez).
    let de_novo = cofre::selar(&chaves.cofre, &identidade, &mut acaso);
    assert_ne!(selado, de_novo);
}

#[test]
fn o_cofre_recusa_senha_errada_e_bytes_mexidos() {
    let certa = senha::derivar_com("senha boa", &[9u8; 16], RAPIDOS).unwrap();
    let errada = senha::derivar_com("senha ruim", &[9u8; 16], RAPIDOS).unwrap();
    let mut acaso = Contador(2);
    let selado = cofre::selar(&certa.cofre, &[1u8; 32], &mut acaso);
    assert_eq!(
        cofre::abrir(&errada.cofre, &selado),
        Err(ErroDoCofre::NaoAbre)
    );
    let mut mexido = selado.clone();
    let ultimo = mexido.len() - 1;
    mexido[ultimo] ^= 1;
    assert_eq!(
        cofre::abrir(&certa.cofre, &mexido),
        Err(ErroDoCofre::NaoAbre)
    );
    assert_eq!(cofre::abrir(&certa.cofre, &[]), Err(ErroDoCofre::Formato));
    let mut outra_versao = selado.clone();
    outra_versao[0] = 0x7f;
    assert_eq!(
        cofre::abrir(&certa.cofre, &outra_versao),
        Err(ErroDoCofre::Versao(0x7f))
    );
}

#[test]
fn abrir_e_conferir_compara_com_a_chave_publica_da_conta() {
    let chaves = senha::derivar_com("x", &[4u8; 16], RAPIDOS).unwrap();
    let identidade = [0x11u8; 32];
    let publica = seele_conta::chave_publica(&identidade);
    let mut acaso = Contador(3);
    let selado = cofre::selar(&chaves.cofre, &identidade, &mut acaso);
    assert_eq!(
        cofre::abrir_e_conferir(&chaves.cofre, &selado, &publica).unwrap(),
        identidade
    );
    let outra = seele_conta::chave_publica(&[0x22u8; 32]);
    assert_eq!(
        cofre::abrir_e_conferir(&chaves.cofre, &selado, &outra),
        Err(ErroDoCofre::OutraPessoa)
    );
}
