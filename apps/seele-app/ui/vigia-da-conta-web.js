// SEELE — o vigia da conta na página (2.0.7, tempo real).
//
// O par do `apps/seele-app/src/vigia_da_conta.rs` no navegador: com a conta
// aberta nesta página, ela fica na espera longa do serviço de contas
// (`GET /v1/eventos`, `crates/seele-contas/src/eventos.rs`, pelo
// `contaDaPagina().esperar(marcas)` da `conta-web.js`) e, quando a conta muda
// — o perfil trocado no painel ou noutro aparelho, um servidor da VPS que
// nasceu ou mudou de cara —, sincroniza na hora pelo caminho de sempre
// (`contaDaPagina().sincronizar()`), que grava o perfil no padrão desta origem
// e avisa a tela (`seele://perfil-padrao-da-conta`, `seele:conta-web`).
//
// E diz à tela o que andou, como o app diz:
// - `seele://conta-mudou` `{ listas, aparencia, conta }`;
// - `seele://efeitos-premium` `{ marca }` (a marca global dos efeitos dos
//   donos: a tela inicial relê os selos).
//
// **Só na página.** No app a conta é do Rust, e este arquivo não faz nada.
// Sem conta, nada vai à rede (confere o estado local a cada segundo). Com a aba
// escondida, a espera para e volta quando ela aparece: a primeira resposta
// de volta já traz o que mudou enquanto isso. Uma falha de rede espera e
// tenta de novo, dobrando até um minuto; um serviço sem a rota (antigo) é
// perguntado de novo a cada dez minutos.

"use strict";

/** As regras do vigia, puras, para a bancada e os testes. */
const vigiaDaContaWeb = (() => {
  const RECUO_INICIAL_MS = 1000;
  const RECUO_MAXIMO_MS = 60_000;
  const SEM_SESSAO_MS = 1000;
  const SERVICO_ANTIGO_MS = 10 * 60_000;

  /**
   * O que andou de `antes` para `agora`. A primeira resposta (sem `antes`)
   * conta como as listas e a aparência terem andado (uma rodada a mais é um
   * `GET` vazio) e nada a dizer à tela.
   */
  function oQueAndou(antes, agora) {
    if (!antes) return { listas: true, aparencia: true, conta: true, efeitos: false, primeira: true };
    return {
      listas: antes.listas !== agora.listas,
      aparencia: antes.aparencia !== agora.aparencia,
      conta: antes.conta !== agora.conta,
      efeitos: antes.efeitos !== agora.efeitos,
      primeira: false,
    };
  }

  /** Quanto esperar depois de uma falha, e o próximo recuo. */
  function depoisDaFalha(falha, recuo) {
    if (falha === "sessao_vencida" || falha === "sem-conta") {
      return { esquecer: true, esperaMs: SEM_SESSAO_MS, recuo: RECUO_INICIAL_MS };
    }
    if (falha?.status === 404) return { esquecer: false, esperaMs: SERVICO_ANTIGO_MS, recuo: RECUO_INICIAL_MS };
    return { esquecer: false, esperaMs: recuo, recuo: Math.min(recuo * 2, RECUO_MAXIMO_MS) };
  }

  /** Estado do laço. */
  const estado = { tem: null, recuo: RECUO_INICIAL_MS, ligado: false, voltas: 0 };

  function emitir(evento, carga) {
    if (typeof emitirNaPonte === "function") emitirNaPonte(evento, carga);
  }

  function abaVisivel() {
    return new Promise((pronto) => {
      if (typeof document === "undefined" || !document.hidden) return pronto();
      const ver = () => {
        if (document.hidden) return;
        document.removeEventListener("visibilitychange", ver);
        pronto();
      };
      document.addEventListener("visibilitychange", ver);
    });
  }

  /** Uma volta; devolve quanto esperar antes da próxima (ms). */
  async function volta() {
    const conta = contaDaPagina();
    if (conta.ler().estado !== "dentro") {
      estado.tem = null;
      return SEM_SESSAO_MS;
    }
    await abaVisivel();
    try {
      const agora = await conta.esperar(estado.tem);
      const andou = oQueAndou(estado.tem, agora);
      estado.tem = agora;
      estado.recuo = RECUO_INICIAL_MS;
      estado.voltas += 1;
      if (andou.listas || andou.aparencia) {
        await conta.sincronizar().catch((falha) => console.warn("conta: a conta mudou, mas as listas não sincronizaram:", falha));
      }
      if (!andou.primeira && (andou.listas || andou.aparencia || andou.conta || andou.efeitos)) {
        emitir("seele://conta-mudou", { listas: andou.listas, aparencia: andou.aparencia, conta: andou.conta });
      }
      if (!andou.primeira && andou.efeitos) emitir("seele://efeitos-premium", { marca: agora.efeitos });
      return 0;
    } catch (falha) {
      const depois = depoisDaFalha(falha, estado.recuo);
      estado.recuo = depois.recuo;
      if (depois.esquecer) estado.tem = null;
      return depois.esperaMs;
    }
  }

  async function laco() {
    for (;;) {
      const espera = await volta();
      if (espera > 0) await new Promise((pronto) => setTimeout(pronto, espera));
    }
  }

  /** Liga o laço uma vez, só na página e só com a `conta-web.js` que espera. */
  function ligar() {
    if (estado.ligado) return false;
    if (typeof PONTE_NO_LUGAR_DO_TAURI === "undefined" || !PONTE_NO_LUGAR_DO_TAURI) return false;
    if (typeof contaDaPagina !== "function" || typeof contaDaPagina().esperar !== "function") return false;
    estado.ligado = true;
    laco().catch((falha) => {
      estado.ligado = false;
      console.warn("conta: o vigia parou:", falha);
    });
    return true;
  }

  return { oQueAndou, depoisDaFalha, ligar, estado };
})();

vigiaDaContaWeb.ligar();
