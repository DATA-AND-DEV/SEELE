#!/usr/bin/env python3
"""A bancada da página num servidor cego (ADR 0076): o navegador de verdade
contra um `seeled --cego` de verdade.

**O que ela prova.** As bancadas da casca usam um duble do Tauri, e as do
`xtask web` rodam os `.wasm` no node, sem servidor. Esta sobe um `seeled
--cego` num banco novo, serve o pacote da página (`cargo xtask pacote-web`) em
127.0.0.1 e põe duas páginas no Chromium, cada uma com o próprio IndexedDB:

1. **Ana entra com o convite do dono**: a página manda a chave de envelope no
   `Hello`, responde ao pedido da primeira época e fica com a chave
   (`tem_a_chave`), sem que a chave do grupo vá a disco.
2. **Ana escreve** e lê de volta o claro; no banco do servidor o corpo é
   `cego1:` e o claro não aparece em lugar nenhum.
3. **Ana sai, e Bia entra** por um convite comum: sem ninguém com a chave
   online, a mensagem de Ana chega **trancada** («ainda sem a chave») e a
   página não quebra.
4. **Ana volta** (a mesma origem, o registro guardado): recebe de novo a chave
   selada para o envelope dela, sela para Bia, e a trancada de Bia **abre
   sozinha**.
5. **Bia responde** cifrado, e Ana lê.
6. **Ana manda um anexo** de mais de um bloco: no servidor ele tem o nome e o
   tipo neutros e os bytes cifrados; Bia o baixa e o abre igual ao que saiu.
4b. **Quem tem a chave** (a lista, o fio 17): a página assina pelo WebCrypto
   o que sela, o servidor guarda, e Ana e Bia veem a mesma lista (o mesmo
   código), tudo conferido: Ana criou a chave, Bia foi adicionada por Ana.
8. **O servidor adultera a lista**: um registro mudado no banco (o nome de
   Bia) não confere na página de Ana quando ela volta, e o selo acusa.
7. **«Convidar pessoas» leva a chave**: Ana é dona e não hospeda (como o dono
   numa VPS); o botão sob a lista de membros aparece para ela, abre a seção
   CONVITES E SEGURANÇA das Configurações no «Convidar com a chave» (nunca A
   PORTA) e o link criado traz o `cego=`. Bia, sem a
   permissão, não vê o botão.

A voz e a tela cifradas não entram: o Chromium sem cabeça não captura
microfone nem tela aqui, e a cifra da mídia é provada nos testes nativos do
`seele-web-cifra` (o rodapé, a troca de época, a carga calada).

Com `--servidor-antigo` (um `seeled` 2.0.0, fio 16, que não guarda a lista):
o 4b confere que nenhuma das páginas tem a lista e que o painel diz, em
palavras simples, que este servidor ainda não a mostra; o 8 não roda. É a
prova de que a página nova segue entrando, conversando e trocando a chave
num servidor publicado.

Uso:
    cargo build -p seele-server --bin seeled && cargo xtask pacote-web
    python3 tools/bancada-cega.py
    python3 tools/bancada-cega.py --pacote target/pacote-web --seeled target/debug/seeled

Precisa do Playwright com o Chromium (`python3 -m pip install playwright` e
`python3 -m playwright install chromium`). Sai com 1 se algo reprovar.
"""

import argparse
import contextlib
import functools
import http.server
import pathlib
import re
import socket
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time

from playwright.sync_api import sync_playwright

RAIZ = pathlib.Path(__file__).resolve().parent.parent
PRAZO_MS = 30_000

ENTRAR = """async ([link, apelido]) => {
  const identidade = await identidadeDaPagina();
  await identidade.abrir(link);
  const feito = await identidade.entrar(apelido);
  return feito && feito.ok ? "ok" : JSON.stringify(feito ?? null);
}"""

VOLTAR = """async ([apelido]) => {
  const identidade = await identidadeDaPagina();
  const [servidor] = await identidade.conhecidos();
  if (!servidor) return "nenhum servidor guardado";
  const feito = await identidade.entrarNoConhecido(servidor.impressao, apelido);
  return feito && feito.ok ? "ok" : JSON.stringify(feito ?? null);
}"""

ESTADO = """() => {
  const sessao = sessaoDaPonte.atual;
  if (!sessao || sessao.acabou) return null;
  const retrato = sessao.retrato();
  const sala = retrato?.sala ?? retrato ?? {};
  return {
    cego: sala.cego ?? null,
    canais: (sala.channels ?? []).map((canal) => canal.id),
    chaveiro: sessao.cego ? { ativo: sessao.cego.ativo(), aberto: sessao.cego.aberto(), contas: { ...sessao.cego.contas } } : null,
  };
}"""

MENSAGENS = """async ([canal]) => {
  await invocarNaPonte("open_channel", { channel: canal });
  return (await invocarNaPonte("messages", {})).map((m) => ({ id: m.id, body: m.body, cego: m.cego ?? null }));
}"""

ESCREVER = """async ([canal, texto]) => invocarNaPonte("send_message", { channel: canal, body: texto })"""

DIAGNOSTICO_DO_CONVITE = """() => ({
  tela: [...document.querySelectorAll("section.tela")].filter((t) => !t.hidden).map((t) => t.id),
  escondido: document.getElementById("pessoas-convidar")?.hidden ?? null,
  permissao: typeof retratoDoMenuDoServidor === "undefined" ? "sem menu" : retratoDoMenuDoServidor?.may_customise_server ?? null,
  cego: typeof retratoDoMenuDoServidor === "undefined" ? null : Boolean(retratoDoMenuDoServidor?.cego),
})"""

DIAGNOSTICO_DO_FOCO = """() => ({
  ativo: document.activeElement?.id ?? null,
  campoVisivel: document.getElementById("cego-convite-para-quem")?.checkVisibility() ?? null,
  camadaVisivel: document.getElementById("tela-server")?.checkVisibility() ?? null,
})"""

SAIR = """async () => { await invocarNaPonte("disconnect", {}); return true; }"""

CONTEUDO_DO_ANEXO = "fotos da praia, " * 9000

ANEXAR = """async ([canal, conteudo]) => {
  ALCAS_DA_PONTE.set("bancada-cega", { arquivo: new File([conteudo], "praia.txt", { type: "text/plain" }) });
  return invocarNaPonte("enviar_anexo", { channel: canal, body: "as fotos", caminho: "bancada-cega", nome: "praia.txt", tipo: "text/plain" });
}"""

BAIXAR = """async ([canal]) => {
  await invocarNaPonte("open_channel", { channel: canal });
  const mensagem = (await invocarNaPonte("messages", {})).find((m) => m.body === "as fotos" && m.attachment);
  if (!mensagem) return null;
  const lido = await receberUmAnexo(sessaoDaPonte.atual, mensagem.attachment.id);
  return { nome: mensagem.attachment.file_name, texto: lido.bytes ? new TextDecoder().decode(lido.bytes) : null, lido: Object.keys(lido) };
}"""


class Manipulador(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *_):
        pass


def porta_livre(tipo=socket.SOCK_STREAM):
    with socket.socket(socket.AF_INET, tipo) as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


@functools.cache
def origem_do_web_app():
    """A origem do web app, lida do lugar único dela (a `ORIGEM_DO_NAVEGADOR`
    do `seele-proto`, como faz o `xtask/web/links.mjs`), e não copiada."""
    texto = (RAIZ / "crates/seele-proto/src/uri.rs").read_text(encoding="utf-8")
    achado = re.search(r'pub const ORIGEM_DO_NAVEGADOR: &str = "([^"]+)"', texto)
    if not achado:
        sys.exit("não achei a ORIGEM_DO_NAVEGADOR em crates/seele-proto/src/uri.rs")
    return achado.group(1)


def link_do_navegador(seele):
    return f"https://{origem_do_web_app()}/#" + seele.removeprefix("seele://")


class Bancada:
    def __init__(self):
        self.falhas = []

    def confere(self, caso, condicao, detalhe=""):
        print(("  ok    " if condicao else "  FALHA ") + caso + ("" if condicao else f": {detalhe}"))
        if not condicao:
            self.falhas.append(f"{caso}: {detalhe}")
        return condicao


def esperar(pagina, funcao, args=None, prazo_ms=PRAZO_MS, intervalo=0.25):
    """Repete `funcao` na página até ela dar verdadeiro; devolve o último valor."""
    ate = time.monotonic() + prazo_ms / 1000
    valor = None
    while time.monotonic() < ate:
        valor = pagina.evaluate(funcao, args) if args is not None else pagina.evaluate(funcao)
        if valor:
            return valor
        time.sleep(intervalo)
    return valor


def main():
    argumentos = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    argumentos.add_argument("--pacote", default=str(RAIZ / "target/pacote-web"))
    argumentos.add_argument("--seeled", default=str(RAIZ / "target/debug/seeled"))
    argumentos.add_argument("--mostrar", action="store_true", help="o Chromium com janela")
    argumentos.add_argument("--servidor-antigo", action="store_true",
                            help="o seeled é o 2.0.0 (fio 16): sem a lista de quem tem a chave")
    a = argumentos.parse_args()
    pacote = pathlib.Path(a.pacote)
    if not (pacote / "seele_web_cego.wasm").exists():
        sys.exit(f"sem o pacote da página em {pacote}: rode `cargo xtask pacote-web`")
    bancada = Bancada()

    with tempfile.TemporaryDirectory(prefix="bancada-cega-") as pasta, contextlib.ExitStack() as pilha:
        pasta = pathlib.Path(pasta)
        banco = pasta / "seele.db"
        porta = porta_livre(socket.SOCK_DGRAM)
        endereco = f"127.0.0.1:{porta}"
        ambiente = {"SEELE_DB": str(banco), "PATH": "/usr/bin:/bin", "RUST_LOG": "info"}
        registro = open(pasta / "seeled.log", "w")
        servidor = subprocess.Popen([a.seeled, "--cego", endereco], cwd=pasta, env=ambiente,
                                    stdout=registro, stderr=subprocess.STDOUT)
        pilha.callback(servidor.wait)
        pilha.callback(servidor.terminate)
        time.sleep(3)

        def convite(*extra):
            saida = subprocess.run([a.seeled, "convite", *extra, "--endereco", endereco], cwd=pasta,
                                   env=ambiente, capture_output=True, text=True, check=True).stdout
            achado = re.search(r"seele://\S+", saida)
            if not achado:
                sys.exit(f"o seeled não deu convite: {saida}")
            return link_do_navegador(achado.group(0))

        do_dono = convite("--dono")
        da_bia = convite("bia")

        manipulador = functools.partial(Manipulador, directory=str(pacote))
        http_servidor = http.server.ThreadingHTTPServer(("127.0.0.1", 0), manipulador)
        threading.Thread(target=http_servidor.serve_forever, daemon=True).start()
        pilha.callback(http_servidor.shutdown)
        pagina_url = f"http://127.0.0.1:{http_servidor.server_address[1]}/index.html"

        with sync_playwright() as pw:
            navegador = pw.chromium.launch(headless=not a.mostrar)
            contexto_ana = navegador.new_context()
            contexto_bia = navegador.new_context()

            def abrir(contexto, quem):
                pagina = contexto.new_page()
                pagina.on("console", lambda m: print(f"    [{quem}] {m.text}") if m.type in ("warning", "error") and "cego" in m.text else None)
                pagina.goto(pagina_url)
                pagina.wait_for_function("typeof identidadeDaPagina === 'function' && typeof criarOCegoDaSessao === 'function'")
                return pagina

            print("1. Ana entra com o convite do dono")
            ana = abrir(contexto_ana, "ana")
            bancada.confere("Ana entrou", ana.evaluate(ENTRAR, [do_dono, "ana"]) == "ok")
            estado = esperar(ana, "() => { const e = (" + ESTADO + ")(); return e?.cego?.tem_a_chave ? e : null; }")
            bancada.confere("Ana tem a chave da época 1", bool(estado), str(estado))
            if not estado:
                return relatar(bancada, pasta)
            canal = estado["canais"][0]
            bancada.confere("o chaveiro da Ana está aberto", estado["chaveiro"] and estado["chaveiro"]["aberto"], str(estado))

            print("2. Ana escreve, e o servidor guarda o cifrado")
            ana.evaluate(ESCREVER, [canal, "segredo de família"])
            lidas = esperar(ana, "async ([c]) => { const m = await (" + MENSAGENS + ")([c]); return m.some((x) => x.id && x.body === 'segredo de família') ? m : null; }", [canal])
            bancada.confere("Ana lê o próprio claro, confirmado", bool(lidas), str(lidas))
            corpos = [linha[0] for linha in sqlite3.connect(banco).execute("SELECT body FROM messages")]
            bancada.confere("no banco, o corpo é cego1:", bool(corpos) and all(c.startswith("cego1:") for c in corpos), str(corpos)[:200])
            bancada.confere("no banco, o claro não aparece", not any("segredo" in c for c in corpos))

            print("3. Ana sai, e Bia entra sem ninguém com a chave")
            ana.evaluate(SAIR)
            ana.close()
            bia = abrir(contexto_bia, "bia")
            bancada.confere("Bia entrou", bia.evaluate(ENTRAR, [da_bia, "bia"]) == "ok")
            trancada = esperar(bia, "async ([c]) => { const m = await (" + MENSAGENS + ")([c]); return m.some((x) => x.cego?.trancada) ? m : null; }", [canal])
            bancada.confere("a mensagem de Ana chega trancada", bool(trancada), str(trancada))
            estado_bia = bia.evaluate(ESTADO)
            bancada.confere("Bia ainda sem a chave, e a sessão de pé",
                            estado_bia is not None and not (estado_bia["cego"] or {}).get("tem_a_chave"), str(estado_bia))
            recusa = bia.evaluate("async ([c]) => { try { await invocarNaPonte('send_message', { channel: c, body: 'oi' }); return 'saiu'; } catch (e) { return String(e); } }", [canal])
            bancada.confere("sem a chave, o envio é recusado e o claro não sai", recusa == "AindaSemAChave", recusa)

            print("4. Ana volta, e a trancada de Bia abre sozinha")
            ana = abrir(contexto_ana, "ana")
            bancada.confere("Ana voltou pelo registro guardado", ana.evaluate(VOLTAR, ["ana"]) == "ok")
            aberta = esperar(bia, "async ([c]) => { const m = await (" + MENSAGENS + ")([c]); return m.some((x) => x.body === 'segredo de família') ? m : null; }", [canal])
            bancada.confere("a trancada de Bia abriu", bool(aberta), str(trancada))

            if a.servidor_antigo:
                print("4b. Servidor 2.0.0: sem a lista, e o painel diz isso")
                sem_lista = "() => { const e = (" + ESTADO + ")(); return e?.cego && e.cego.tem_a_chave && e.cego.lista === null ? e : null; }"
                bancada.confere("Ana, com a chave, sem a lista", bool(esperar(ana, sem_lista)), str(ana.evaluate(ESTADO))[:300])
                bancada.confere("Bia, com a chave, sem a lista", bool(esperar(bia, sem_lista)), str(bia.evaluate(ESTADO))[:300])
                frase = esperar(ana, "() => { const r = document.getElementById('cego-quem-resumo'); return r && !r.hidden && r.textContent === FRASES_DO_CEGO.quemSemLista ? r.textContent : null; }")
                bancada.confere("o painel diz que este servidor ainda não mostra a lista",
                                frase == ana.evaluate("() => FRASES_DO_CEGO.quemSemLista"), str(frase))
                tabelas = [linha[0] for linha in sqlite3.connect(banco).execute("SELECT name FROM sqlite_master WHERE type = 'table'")]
                bancada.confere("o servidor 2.0.0 não tem onde guardar registros (e nenhum chegou a ele quebrado)",
                                "cego_registros" not in tabelas, str(tabelas))
            print("4b. Quem tem a chave: a mesma lista nas duas páginas, conferida")
            if a.servidor_antigo:
                print("    (pulado: servidor 2.0.0)")
            lista_ana = None
            if not a.servidor_antigo:
                com_lista = "() => { const e = (" + ESTADO + ")(); const l = e?.cego?.lista; return l && l.pessoas.length === 2 && l.pessoas.every((p) => p.situacao === 'Conferida') ? l : null; }"
                lista_ana = esperar(ana, com_lista)
                lista_bia = esperar(bia, com_lista)
                bancada.confere("Ana vê duas pessoas com a chave, tudo conferido", bool(lista_ana), str(ana.evaluate(ESTADO))[:400])
                bancada.confere("Bia vê a mesma lista (o mesmo código)",
                                bool(lista_ana) and bool(lista_bia) and lista_ana["codigo"] == lista_bia["codigo"],
                                f"{(lista_ana or {}).get('codigo')} / {(lista_bia or {}).get('codigo')}")
                if lista_ana:
                    # O nome no registro é o que o `Room` conhece: o apelido com a
                    # marca do servidor (`bia#H5SA`).
                    por_nome = {p["nome"].split("#")[0]: p for p in lista_ana["pessoas"]}
                    bancada.confere("Ana criou a chave, e Bia foi adicionada por Ana",
                                    por_nome.get("ana", {}).get("criou_a_chave") is True
                                    and (por_nome.get("bia", {}).get("nome_de_quem_adicionou") or "").startswith("ana"),
                                    str(por_nome)[:600])
                registros = list(sqlite3.connect(banco).execute("SELECT epoca, pessoa, nome_para FROM cego_registros"))
                envelopes = list(sqlite3.connect(banco).execute("SELECT epoca, pessoa FROM cego_envelopes"))
                bancada.confere("o servidor guardou um registro assinado para cada entrega",
                                len(registros) == len(envelopes) and len(registros) >= 2, f"{registros} / {envelopes}")

            print("5. Bia responde, e Ana lê")
            bia.evaluate(ESCREVER, [canal, "recebido, mana"])
            resposta = esperar(ana, "async ([c]) => { const m = await (" + MENSAGENS + ")([c]); return m.some((x) => x.body === 'recebido, mana') ? m : null; }", [canal])
            bancada.confere("Ana lê a resposta de Bia", bool(resposta), str(resposta))
            corpos = [linha[0] for linha in sqlite3.connect(banco).execute("SELECT body FROM messages")]
            bancada.confere("no banco, nada em claro", all(c.startswith("cego1:") for c in corpos) and not any("mana" in c for c in corpos))

            print("6. Ana manda um anexo, e Bia o baixa e abre")
            ana.evaluate(ANEXAR, [canal, CONTEUDO_DO_ANEXO])
            baixado = esperar(bia, BAIXAR, [canal], intervalo=0.5)
            bancada.confere("Bia abre o anexo igual ao que saiu", bool(baixado) and baixado["texto"] == CONTEUDO_DO_ANEXO,
                            str(baixado)[:200])
            anexos = list(sqlite3.connect(banco).execute("SELECT file_name, declared_type, byte_size FROM attachments"))
            bancada.confere("no servidor, o nome e o tipo neutros e o tamanho do cifrado",
                            len(anexos) == 1 and anexos[0][:2] == ("cifrado", "application/octet-stream")
                            and anexos[0][2] > len(CONTEUDO_DO_ANEXO), str(anexos))
            if baixado:
                print(f"    (a conversa de Bia mostra o anexo como {baixado['nome']!r})")

            print("7. «Convidar pessoas» nos membros leva a chave")
            # A bancada dirige a ponte e não mostra a tela da sessão: o que se
            # lê é o `hidden` que a regra põe, e o clique vai pelo próprio botão.
            mostrado = "(id) => { const no = document.getElementById(id); return Boolean(no) && !no.hidden; }"
            botao_da_ana = esperar(ana, mostrado, "pessoas-convidar")
            bancada.confere("Ana, dona sem hospedar, tem «Convidar pessoas» nos membros", bool(botao_da_ana),
                            str(ana.evaluate(DIAGNOSTICO_DO_CONVITE)))
            bancada.confere("Bia, sem a permissão, não tem «Convidar pessoas»",
                            bia.evaluate("() => document.getElementById('pessoas-convidar')?.hidden === true"),
                            str(bia.evaluate(DIAGNOSTICO_DO_CONVITE)))
            if botao_da_ana:
                ana.evaluate("() => document.getElementById('pessoas-convidar').click()")
                # Desde 0fabda24 (04/12) o convite com a chave não é mais um
                # popover no body: é a seção CONVITES E SEGURANÇA das
                # Configurações do servidor (`abrirConviteCego`, cego.js). O
                # botão abre a camada nessa seção, com o foco no «Para quem», e
                # nunca A PORTA (`painel-porta`), cujo link não leva a chave.
                aberto = esperar(ana, "() => { const m = " + mostrado + "; return m('tela-server') && m('cego-painel') && m('cego-convite') && document.getElementById('secao-cego')?.getAttribute('aria-current') === 'true' ? { porta: m('painel-porta') } : null; }")
                foco = esperar(ana, "() => document.activeElement?.id === 'cego-convite-para-quem' ? document.activeElement.id : null", prazo_ms=3000)
                bancada.confere("o botão abre CONVITES E SEGURANÇA no «Convidar com a chave», e não A PORTA",
                                bool(aberto) and not aberto["porta"] and foco == "cego-convite-para-quem",
                                f"{aberto} / foco: {foco} / " + str(ana.evaluate(DIAGNOSTICO_DO_FOCO)))
                ana.evaluate("() => { document.getElementById('cego-convite-para-quem').value = 'carla'; document.getElementById('cego-convite-criar').click(); }")
                link = esperar(ana, "() => document.getElementById('cego-convite-link')?.value || null")
                bancada.confere("o link criado leva a chave (cego=)", bool(link) and "cego=" in link,
                                str(link)[:120] + " / " + str(ana.evaluate("() => document.getElementById('cego-convite-situacao')?.textContent")))

            if not a.servidor_antigo:
                print("8. O servidor adultera a lista, e a página de Ana acusa")
                ana.evaluate(SAIR)
                ana.close()
                com_banco = sqlite3.connect(banco)
                mudados = com_banco.execute("UPDATE cego_registros SET nome_para = 'intrusa' WHERE nome_para LIKE 'bia%'").rowcount
                com_banco.commit()
                bancada.confere("o banco tinha o registro de Bia para adulterar", mudados >= 1, str(mudados))
                com_banco.close()
                ana = abrir(contexto_ana, "ana")
                bancada.confere("Ana voltou", ana.evaluate(VOLTAR, ["ana"]) == "ok")
                alarme = esperar(ana, "() => { const l = (" + ESTADO + ")()?.cego?.lista; return l && l.alarmes > 0 ? l : null; }")
                bancada.confere("o registro mudado não confere na página de Ana", bool(alarme), str(ana.evaluate(ESTADO))[:400])
                if alarme:
                    mudada = [p for p in alarme["pessoas"] if p["nome"] == "intrusa"]
                    bancada.confere("a entrada mudada vem marcada «não confere»",
                                    len(mudada) == 1 and "NaoConfere" in (mudada[0]["situacao"] or {}), str(mudada)[:300])
                    bancada.confere("o código da lista mudou", alarme["codigo"] != (lista_ana or {}).get("codigo"),
                                    f"{alarme['codigo']} / {(lista_ana or {}).get('codigo')}")
                    selo = esperar(ana, "() => document.getElementById('cego-selo')?.dataset.alarme === 'sim' ? document.getElementById('cego-selo').textContent : null")
                    bancada.confere("o selo do servidor cego acusa", bool(selo), str(selo))
            navegador.close()
        return relatar(bancada, pasta)


def relatar(bancada, pasta):
    registro = pasta / "seeled.log"
    if registro.exists():
        # O protocolo que cada entrada negociou: é o que diz se a prova foi
        # mesmo entre versões diferentes.
        negociados = sorted({m.group(1) for m in re.finditer(r"protocolo\S*?=\S*?(\d+)", re.sub(r"\x1b\[[0-9;]*m", "", registro.read_text()))})
        print(f"\nprotocolos negociados no seeled: {', '.join(negociados) or 'nenhum'}")
    if bancada.falhas:
        print("\nREPROVOU:\n  " + "\n  ".join(bancada.falhas))
        registro = pasta / "seeled.log"
        if registro.exists():
            print("\núltimas linhas do seeled:\n" + "\n".join(registro.read_text().splitlines()[-25:]))
        return 1
    print("\na página no servidor cego: tudo certo")
    return 0


if __name__ == "__main__":
    sys.exit(main())
