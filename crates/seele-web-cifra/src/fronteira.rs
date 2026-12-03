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
//!
//! **O servidor cego** (ADR 0076; `crate::cego`), só com a feature `cego` (o
//! `seele_web_cego.wasm`, que a página carrega na thread dela; o
//! `seele_web_cifra.wasm` do worker da nuvem não as leva):
//!
//! | exportação | o que faz |
//! |---|---|
//! | `cego_acaso` | mistura bytes do `crypto.getRandomValues` (antes de toda operação que sorteia) |
//! | `cego_operar` | um pedido de JSON ao chaveiro (`cego::Pedido`): 0, e a resposta em JSON |
//! | `cego_anexo_novo` | um cifrador de anexo: a alça (o cabeçalho na saída), ou 0 |
//! | `cego_anexo_bloco` | o próximo bloco cifrado de um anexo |
//! | `cego_anexo_decifrar` | um anexo inteiro decifrado |
//! | `cego_midia_cifrador` | um cifrador com o rodapé cego para uma fonte: a alça, ou 0 |
//! | `cego_midia_soltar` | esquece o cifrador de uma fonte que fechou |
//! | `cego_midia_cifrar` | cifra a carga do codec da fonte da alça |
//! | `cego_midia_decifrar` | decifra um quadro: o remetente (u32, little-endian) e a carga |
#![allow(unsafe_code)]
#![deny(clippy::undocumented_unsafe_blocks)]

use std::cell::RefCell;

#[cfg(feature = "cego")]
use crate::cego::CegoDaPagina;
use crate::cifra::{tipo_de, CifraDaPagina, ErroDaNuvem};
use crate::vigia::Vigia;

thread_local! {
    static SAIDA: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static CIFRA: RefCell<Option<CifraDaPagina>> = const { RefCell::new(None) };
    static VIGIA: RefCell<Vigia> = const { RefCell::new(Vigia::novo()) };
}

#[cfg(feature = "cego")]
thread_local! {
    static CEGO: RefCell<Option<CegoDaPagina>> = const { RefCell::new(None) };
}

#[cfg(feature = "cego")]
fn com_o_cego<T>(f: impl FnOnce(&mut CegoDaPagina) -> T) -> T {
    CEGO.with(|c| f(c.borrow_mut().get_or_insert_with(CegoDaPagina::nova)))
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

/// Mistura bytes sorteados pela página (`crypto.getRandomValues`, 32 ou mais)
/// no acaso do chaveiro cego.
///
/// # Safety
///
/// `ptr` e `len` como em [`entrada`].
#[cfg(feature = "cego")]
#[no_mangle]
pub unsafe extern "C" fn cego_acaso(ptr: *const u8, len: usize) {
    // SAFETY: repassa o contrato desta função ao de `entrada`.
    let bytes = unsafe { entrada(ptr, len) };
    com_o_cego(|cego| cego.misturar_acaso(bytes));
}

/// Um pedido de JSON ao chaveiro cego: 0, e a resposta em JSON na saída.
///
/// # Safety
///
/// `ptr` e `len` como em [`entrada`].
#[cfg(feature = "cego")]
#[no_mangle]
pub unsafe extern "C" fn cego_operar(ptr: *const u8, len: usize) -> u32 {
    // SAFETY: repassa o contrato desta função ao de `entrada`.
    let bytes = unsafe { entrada(ptr, len) };
    let Ok(texto) = std::str::from_utf8(bytes) else {
        return dizer(br#"{"erro":"utf8"}"#.to_vec(), 0);
    };
    let resposta = com_o_cego(|cego| cego.operar(texto));
    dizer(resposta.to_string().into_bytes(), 0)
}

/// Um cifrador de anexo com a chave atual: a alça, com o cabeçalho do
/// arquivo cifrado na saída; 0 com o motivo na saída.
#[cfg(feature = "cego")]
#[no_mangle]
pub extern "C" fn cego_anexo_novo() -> u32 {
    match com_o_cego(CegoDaPagina::anexo_novo) {
        Ok((alca, cabecalho)) => {
            dizer(cabecalho, 0);
            alca
        }
        Err(falha) => {
            erro(&format!("{falha:?}"));
            0
        }
    }
}

/// O próximo bloco de um anexo (`ultimo` 1 no último, que esquece a alça).
///
/// # Safety
///
/// `ptr` e `len` como em [`entrada`].
#[cfg(feature = "cego")]
#[no_mangle]
pub unsafe extern "C" fn cego_anexo_bloco(
    alca: u32,
    ptr: *const u8,
    len: usize,
    ultimo: u32,
) -> u32 {
    // SAFETY: repassa o contrato desta função ao de `entrada`.
    let claro = unsafe { entrada(ptr, len) };
    match com_o_cego(|cego| cego.anexo_bloco(alca, claro, ultimo != 0)) {
        Ok(bloco) => dizer(bloco, 0),
        Err(falha) => erro(&format!("{falha:?}")),
    }
}

/// Um anexo cego inteiro, decifrado.
///
/// # Safety
///
/// `ptr` e `len` como em [`entrada`].
#[cfg(feature = "cego")]
#[no_mangle]
pub unsafe extern "C" fn cego_anexo_decifrar(ptr: *const u8, len: usize) -> u32 {
    // SAFETY: repassa o contrato desta função ao de `entrada`.
    let cifrado = unsafe { entrada(ptr, len) };
    match com_o_cego(|cego| cego.anexo_decifrar(cifrado)) {
        Ok(claro) => dizer(claro, 0),
        Err(falha) => erro(&format!("{falha:?}")),
    }
}

/// Um cifrador de mídia com o rodapé cego, para uma fonte nova (`tipo` como
/// em [`nuvem_cifrador`]), com o remetente do `CegoRemetente`: a alça, ou 0
/// com o motivo na saída.
#[cfg(feature = "cego")]
#[no_mangle]
pub extern "C" fn cego_midia_cifrador(remetente: u32, tipo: u32) -> u32 {
    let Some(tipo) = tipo_de(tipo) else {
        erro(&ErroDaNuvem::TipoDesconhecido.to_string());
        return 0;
    };
    match com_o_cego(|cego| cego.midia_cifrador(remetente, tipo.carga())) {
        Ok(alca) => alca,
        Err(falha) => {
            erro(&falha.to_string());
            0
        }
    }
}

/// Esquece o cifrador de mídia de uma fonte que fechou.
#[cfg(feature = "cego")]
#[no_mangle]
pub extern "C" fn cego_midia_soltar(alca: u32) {
    com_o_cego(|cego| cego.midia_soltar(alca));
}

/// Cifra a carga do codec da fonte da alça.
///
/// # Safety
///
/// `ptr` e `len` como em [`entrada`].
#[cfg(feature = "cego")]
#[no_mangle]
pub unsafe extern "C" fn cego_midia_cifrar(alca: u32, ptr: *const u8, len: usize) -> u32 {
    // SAFETY: repassa o contrato desta função ao de `entrada`.
    let quadro = unsafe { entrada(ptr, len) };
    match com_o_cego(|cego| cego.midia_cifrar(alca, quadro)) {
        Ok(cifrado) => dizer(cifrado, 0),
        Err(falha) => erro(&falha.to_string()),
    }
}

/// Decifra um quadro que chegou pelo servidor cego: na saída, o remetente
/// (u32, little-endian) e a carga do codec.
///
/// # Safety
///
/// `ptr` e `len` como em [`entrada`].
#[cfg(feature = "cego")]
#[no_mangle]
pub unsafe extern "C" fn cego_midia_decifrar(tipo: u32, ptr: *const u8, len: usize) -> u32 {
    // SAFETY: repassa o contrato desta função ao de `entrada`.
    let quadro = unsafe { entrada(ptr, len) };
    let Some(tipo) = tipo_de(tipo) else {
        return erro(&ErroDaNuvem::TipoDesconhecido.to_string());
    };
    match com_o_cego(|cego| cego.midia_decifrar(tipo.carga(), quadro)) {
        Ok((remetente, claro)) => {
            let mut saida = Vec::with_capacity(4 + claro.len());
            saida.extend_from_slice(&remetente.to_le_bytes());
            saida.extend_from_slice(&claro);
            dizer(saida, 0)
        }
        Err(falha) => erro(&falha.to_string()),
    }
}
