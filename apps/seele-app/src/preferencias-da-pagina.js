// As preferências que só a página guarda, também num arquivo (2.0.9).
//
// Entra pela janela do computador (`preferencias_da_pagina.rs`), antes de todo
// script da página; a página do navegador e o celular não têm este arquivo.
//
// - Ao abrir, o que a página não tem vem do arquivo. O que ela já tem fica
//   como está, e vai para o arquivo.
// - Ao gravar ou apagar uma destas chaves, o arquivo acompanha.
//
// Só na primeira carga da janela: numa recarga, o que veio na abertura já pode
// ser antigo, e uma preferência que a pessoa tirou voltaria.
((guardadas) => {
  "use strict";
  let pagina;
  try {
    pagina = localStorage;
  } catch {
    return;
  }
  const chaves = Object.keys(guardadas);
  const mandar = (chave, valor) => {
    globalThis.__TAURI_INTERNALS__?.invoke("guardar_preferencia_da_pagina", { chave, valor })
      .catch((falha) => console.warn("a preferência não foi para o arquivo:", chave, falha));
  };
  const { getItem, setItem, removeItem } = Storage.prototype;
  Storage.prototype.setItem = function (chave, valor) {
    try {
      return setItem.call(this, chave, valor);
    } finally {
      if (this === pagina && chaves.includes(String(chave))) mandar(String(chave), String(valor));
    }
  };
  Storage.prototype.removeItem = function (chave) {
    try {
      return removeItem.call(this, chave);
    } finally {
      if (this === pagina && chaves.includes(String(chave))) mandar(String(chave), null);
    }
  };
  const JA = "seele.preferencias.lidas";
  try {
    if (getItem.call(sessionStorage, JA)) return;
    setItem.call(sessionStorage, JA, "sim");
  } catch {
    return;
  }
  for (const chave of chaves) {
    try {
      const daPagina = getItem.call(pagina, chave);
      if (daPagina === null) {
        if (guardadas[chave] !== null) setItem.call(pagina, chave, guardadas[chave]);
      } else if (daPagina !== guardadas[chave]) {
        // A ponte do app pode chegar depois deste script.
        addEventListener("DOMContentLoaded", () => mandar(chave, getItem.call(pagina, chave)), { once: true });
      }
    } catch {
      // Sem armazenamento, cada tela já tem o seu padrão.
    }
  }
})
