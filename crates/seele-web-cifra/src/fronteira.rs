//! A fronteira do `seele_web_cifra.wasm` com o worker da nuvem.
//!
//! O mesmo molde da fronteira do `seele-web`: o JavaScript escreve num bloco
//! de [`alocar`], chama, e lê a saída em [`saida_ptr`] e [`saida_len`]. Os
//! códigos de volta: 0 deu certo (a saída é o quadro), 1 não deu (a saída é o
//! motivo, em texto).
//!
//! | exportação | o que faz |
//! |---|---|
//! | [`nuvem_chave`] | a chave do grupo de uma época (32 bytes) |
//! | [`nuvem_cifrador`] | um cifrador para uma faixa publicada: a alça, ou 0 |
//! | [`nuvem_soltar`] | esquece o cifrador de uma faixa que saiu |
//! | [`nuvem_cifrar`] | cifra um quadro da faixa da alça |
//! | [`nuvem_decifrar`] | decifra um quadro de uma faixa assinada |
//! | [`nuvem_voz_calada`] | o quadro da voz calada (o portão fechado) |
//! | [`nuvem_intervalo_da_voz_calada_ms`] | de quanto em quanto tempo ela sai |
//! | [`nuvem_vigia_chegou`] | chegou um pacote de uma faixa assinada |
//! | [`nuvem_vigia_assinou`] | uma faixa foi assinada agora |
//! | [`nuvem_vigia_calou`] | 1 se a nuvem calou (a queda), 0 se não |
#![allow(unsafe_code)]
#![deny(clippy::undocumented_unsafe_blocks)]

use std::cell::RefCell;

use crate::cifra::{tipo_de, CifraDaPagina, ErroDaNuvem};
use crate::vigia::Vigia;

thread_local! {
    static SAIDA: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static CIFRA: RefCell<Option<CifraDaPagina>> = const { RefCell::new(None) };
    static VIGIA: RefCell<Vigia> = const { RefCell::new(Vigia::novo()) };
}

fn dizer(bytes: Vec<u8>, codigo: u32) -> u32 {
    SAIDA.with(|s| *s.borrow_mut() = bytes);
    codigo
}

fn erro(texto: &str) -> u32 {
    dizer(texto.as_bytes().to_vec(), 1)
}

/// Os bytes que o JavaScript escreveu.
///
/// # Safety
///
/// `ptr` é o começo de um bloco vivo de pelo menos `len` bytes, de [`alocar`],
/// e ninguém mais o escreve durante a chamada.
unsafe fn entrada<'a>(ptr: *const u8, len: usize) -> &'a [u8] {
    if len == 0 {
        return &[];
    }
    // SAFETY: o contrato desta função: `ptr` é o começo de um bloco vivo de
    // pelo menos `len` bytes, alocado como `Vec<u8>` por `alocar`, e ninguém
    // mais o escreve durante a chamada (o `.wasm` tem uma thread só).
    unsafe { std::slice::from_raw_parts(ptr, len) }
}

fn com_a_cifra<T>(f: impl FnOnce(&mut CifraDaPagina) -> T) -> T {
    CIFRA.with(|c| f(c.borrow_mut().get_or_insert_with(CifraDaPagina::nova)))
}

/// Um bloco de `n` bytes para o JavaScript escrever.
#[no_mangle]
pub extern "C" fn alocar(n: usize) -> *mut u8 {
    let mut bloco = Vec::<u8>::with_capacity(n.max(1));
    let ptr = bloco.as_mut_ptr();
    std::mem::forget(bloco);
    ptr
}

/// Devolve um bloco de [`alocar`].
///
/// # Safety
///
/// `ptr` e `n` têm de ser os de um [`alocar`] ainda não liberado.
#[no_mangle]
pub unsafe extern "C" fn liberar(ptr: *mut u8, n: usize) {
    // SAFETY: `ptr` veio de um `Vec::with_capacity(n.max(1))` em `alocar`, que
    // foi esquecido sem mudar de capacidade; refazer o `Vec` com comprimento 0
    // e a mesma capacidade o devolve ao alocador sem ler o conteúdo.
    drop(unsafe { Vec::from_raw_parts(ptr, 0, n.max(1)) });
}

/// Onde está a saída da última chamada.
#[no_mangle]
pub extern "C" fn saida_ptr() -> *const u8 {
    SAIDA.with(|s| s.borrow().as_ptr())
}

/// Quantos bytes tem a saída da última chamada.
#[no_mangle]
pub extern "C" fn saida_len() -> usize {
    SAIDA.with(|s| s.borrow().len())
}

/// A chave do grupo de uma época (`ChaveDoGrupo`): 32 bytes.
///
/// # Safety
///
/// `ptr` e `len` como em [`entrada`].
#[no_mangle]
pub unsafe extern "C" fn nuvem_chave(epoca: u32, ptr: *const u8, len: usize) -> u32 {
    // SAFETY: repassa o contrato desta função ao de `entrada`.
    let bytes = unsafe { entrada(ptr, len) };
    let Ok(chave) = <[u8; 32]>::try_from(bytes) else {
        return erro("a chave do grupo não tem 32 bytes");
    };
    com_a_cifra(|cifra| cifra.chave(epoca, chave));
    dizer(Vec::new(), 0)
}

/// Um cifrador para uma faixa publicada: a alça, ou 0 com o motivo na saída.
#[no_mangle]
pub extern "C" fn nuvem_cifrador(remetente: u32, tipo: u32) -> u32 {
    let Some(tipo) = tipo_de(tipo) else {
        erro(&ErroDaNuvem::TipoDesconhecido.to_string());
        return 0;
    };
    match com_a_cifra(|cifra| cifra.cifrador(remetente, tipo)) {
        Ok(alca) => alca,
        Err(falha) => {
            erro(&falha.to_string());
            0
        }
    }
}

/// Esquece o cifrador de uma faixa que saiu.
#[no_mangle]
pub extern "C" fn nuvem_soltar(alca: u32) {
    com_a_cifra(|cifra| cifra.soltar(alca));
}

/// Cifra um quadro codificado da faixa da alça.
///
/// # Safety
///
/// `ptr` e `len` como em [`entrada`].
#[no_mangle]
pub unsafe extern "C" fn nuvem_cifrar(alca: u32, ptr: *const u8, len: usize) -> u32 {
    // SAFETY: repassa o contrato desta função ao de `entrada`.
    let quadro = unsafe { entrada(ptr, len) };
    match com_a_cifra(|cifra| cifra.cifrar(alca, quadro)) {
        Ok(cifrado) => dizer(cifrado, 0),
        Err(falha) => erro(&falha.to_string()),
    }
}

/// Decifra um quadro de uma faixa assinada.
///
/// # Safety
///
/// `ptr` e `len` como em [`entrada`].
#[no_mangle]
pub unsafe extern "C" fn nuvem_decifrar(
    tipo: u32,
    remetente: u32,
    ptr: *const u8,
    len: usize,
) -> u32 {
    // SAFETY: repassa o contrato desta função ao de `entrada`.
    let quadro = unsafe { entrada(ptr, len) };
    let Some(tipo) = tipo_de(tipo) else {
        return erro(&ErroDaNuvem::TipoDesconhecido.to_string());
    };
    match com_a_cifra(|cifra| cifra.decifrar(tipo, remetente, quadro)) {
        Ok(claro) => dizer(claro, 0),
        Err(falha) => erro(&falha.to_string()),
    }
}

/// O quadro da voz calada, que mantém a faixa da voz viva na nuvem com o
/// portão fechado.
#[no_mangle]
pub extern "C" fn nuvem_voz_calada() -> u32 {
    dizer(seele_proto::nuvem::QUADRO_DA_VOZ_CALADA.to_vec(), 0)
}

/// De quanto em quanto tempo sai a voz calada, em ms: a constante do
/// `seele-proto`, a mesma do app, para o worker não ter uma cópia dela.
#[no_mangle]
pub extern "C" fn nuvem_intervalo_da_voz_calada_ms() -> u32 {
    seele_proto::nuvem::INTERVALO_DA_VOZ_CALADA_MS
}

/// Chegou um pacote de uma faixa assinada, em `agora_ms` (o `performance.now()`
/// do worker).
#[no_mangle]
pub extern "C" fn nuvem_vigia_chegou(agora_ms: f64) {
    VIGIA.with(|v| v.borrow_mut().chegou(agora_ms));
}

/// Uma faixa foi assinada em `agora_ms`: o prazo da queda recomeça.
#[no_mangle]
pub extern "C" fn nuvem_vigia_assinou(agora_ms: f64) {
    VIGIA.with(|v| v.borrow_mut().assinou(agora_ms));
}

/// 1 se a nuvem calou (há `vozes` assinadas e nenhum pacote no limiar), 0 se
/// não.
#[no_mangle]
pub extern "C" fn nuvem_vigia_calou(agora_ms: f64, vozes: u32) -> u32 {
    VIGIA.with(|v| u32::from(v.borrow().calou(agora_ms, vozes)))
}
