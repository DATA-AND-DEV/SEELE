#!/usr/bin/env node
// Embute `cliente/importador.js` no `cliente/main.js`, entre as duas marcas.
//
// O MOD da janela é **um script só** (o motor avalia o arquivo de `client`, e
// não há `import` nem `require` lá dentro). O importador mora em arquivo
// próprio para ser testado em node; este script o copia para dentro do
// `main.js`, e o teste `testes/embutido.test.cjs` reprova se os dois
// divergirem.
//
//   node mods/importar-do-discord/montar.cjs          (reescreve o main.js)
//   node mods/importar-do-discord/montar.cjs --conferir (só confere; sai 1 se divergir)

"use strict";

const fs = require("node:fs");
const path = require("node:path");

const COMECO = "// ---- importador.js (embutido por montar.cjs; não edite aqui) ----\n";
const FIM = "// ---- fim do importador.js ----\n";

const MAIN = path.join(__dirname, "cliente", "main.js");
const IMPORTADOR = path.join(__dirname, "cliente", "importador.js");

/** O `main.js` com o importador de agora entre as marcas. */
function montado(main, importador) {
  const i = main.indexOf(COMECO);
  const f = main.indexOf(FIM);
  if (i < 0 || f < i) throw new Error("as marcas do importador sumiram do main.js");
  const corpo = importador.endsWith("\n") ? importador : `${importador}\n`;
  return main.slice(0, i + COMECO.length) + corpo + main.slice(f);
}

/** O trecho embutido hoje no `main.js`. */
function embutido(main) {
  const i = main.indexOf(COMECO);
  const f = main.indexOf(FIM);
  if (i < 0 || f < i) return null;
  return main.slice(i + COMECO.length, f);
}

module.exports = { montado, embutido, MAIN, IMPORTADOR };

if (require.main === module) {
  const main = fs.readFileSync(MAIN, "utf8");
  const importador = fs.readFileSync(IMPORTADOR, "utf8");
  const novo = montado(main, importador);
  if (process.argv.includes("--conferir")) {
    if (novo !== main) {
      process.stderr.write("cliente/main.js não tem o importador.js de agora: rode node mods/importar-do-discord/montar.cjs\n");
      process.exit(1);
    }
    process.stdout.write("main.js em dia com importador.js\n");
  } else if (novo !== main) {
    fs.writeFileSync(MAIN, novo);
    process.stdout.write("main.js remontado\n");
  } else {
    process.stdout.write("main.js já estava em dia\n");
  }
}
