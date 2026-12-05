"""A prova do casco do celular no emulador do Android: o lado do celular.

Fala com o emulador por dois caminhos:

- o gRPC dele (`-grpc 8554`): `injectAudio` põe um tom de 1000 Hz no
  microfone do Android, e `streamAudio` tira o som do alto-falante, onde se
  mede (Goertzel) o tom de 440 Hz da sonda e o de 1700 Hz do «jogo»;
- o DevTools do WebView do app (`adb forward` para o socket
  `webview_devtools_remote_<pid>`), por onde se chamam os mesmos comandos que a
  interface chama (`connect`, `enter_voice_room`, `celular_permissoes`).

Uso (o roteiro `provar-android.sh` monta o ambiente):

    python emulador.py <pasta-dos-stubs-grpc> <saida.jsonl> <fase>...

Cada fase escreve linhas JSON por segundo em <saida.jsonl>. Não é parte do
produto nem da bateria: é a medida que o relatório cita.
"""

import json
import math
import os
import re
import struct
import subprocess
import sys
import threading
import time
import urllib.request

PASTA_DOS_STUBS = sys.argv[1]
SAIDA = sys.argv[2]
FASES = sys.argv[3:]
sys.path.insert(0, PASTA_DOS_STUBS)

import grpc  # noqa: E402
import emulator_controller_pb2 as pb  # noqa: E402
import emulator_controller_pb2_grpc as pbg  # noqa: E402
import websocket  # noqa: E402

ADB = os.environ.get("ADB", "adb")
PACOTE = "tech.datadev.seele"
TAXA = 48_000
SERVIDOR = os.environ.get("PROVA_SERVIDOR", "10.0.2.2:7801")


def adb(*argumentos, verificar=True):
    resultado = subprocess.run([ADB, *argumentos], capture_output=True, text=True)
    if verificar and resultado.returncode != 0:
        raise RuntimeError(f"adb {' '.join(argumentos)}: {resultado.stderr.strip()}")
    return resultado.stdout


def registrar(linha):
    linha["quando"] = round(time.time(), 3)
    with open(SAIDA, "a", encoding="utf-8") as arquivo:
        arquivo.write(json.dumps(linha, ensure_ascii=False) + "\n")
    print(json.dumps(linha, ensure_ascii=False), flush=True)


def energia(amostras, hz):
    """Goertzel, normalizado: um seno de amplitude a dá perto de a²/4."""
    if not amostras:
        return 0.0
    coeficiente = 2.0 * math.cos(2.0 * math.pi * hz / TAXA)
    s1 = s2 = 0.0
    for amostra in amostras:
        s0 = amostra + coeficiente * s1 - s2
        s2, s1 = s1, s0
    potencia = s1 * s1 + s2 * s2 - coeficiente * s1 * s2
    return potencia / (len(amostras) ** 2)


# ------------------------------------------------------------------ o gRPC


canal = grpc.insecure_channel("localhost:8554")
controle = pbg.EmulatorControllerStub(canal)
# O microfone do emulador só aceita a injeção na taxa dele, 44,1 kHz (37.3):
# em 48 kHz o `injectAudio` responde OK e o Android lê zeros.
TAXA_DO_MICROFONE = 44_100
FORMATO = pb.AudioFormat(
    samplingRate=TAXA_DO_MICROFONE,
    channels=pb.AudioFormat.Mono,
    format=pb.AudioFormat.AUD_FMT_S16,
)


class Microfone(threading.Thread):
    """Põe o tom de 1000 Hz no microfone do emulador enquanto `ligado`."""

    def __init__(self):
        super().__init__(daemon=True)
        self.ligado = threading.Event()
        self.ligado.set()

    # O microfone do emulador (37.3) só entrega a injeção a uma captura que
    # já estava aberta quando ela começou, e uma injeção que termina não volta
    # para a mesma captura: medido, as duas dão OK no gRPC e zeros no Android.
    # Por isso uma injeção só, contínua, começada depois da entrada na sala
    # (`main`). `mic-desligado` manda zeros pelo mesmo fluxo.
    JANELA = float("inf")

    def pacotes(self):
        n = 0
        bloco = TAXA_DO_MICROFONE // 50  # 20 ms
        proxima = time.monotonic()
        fim = proxima + self.JANELA
        while time.monotonic() < fim:
            if self.ligado.is_set():
                amostras = [
                    int(0.3 * 32767 * math.sin(2 * math.pi * 1000 * (n + i) / TAXA_DO_MICROFONE))
                    for i in range(bloco)
                ]
            else:
                amostras = [0] * bloco
            n += bloco
            yield pb.AudioPacket(format=FORMATO, audio=struct.pack(f"<{bloco}h", *amostras))
            proxima += 0.02
            time.sleep(max(0.0, proxima - time.monotonic()))

    def run(self):
        while True:
            try:
                controle.injectAudio(self.pacotes())
            except grpc.RpcError as erro:
                registrar({"aviso": "injectAudio caiu", "erro": str(erro.code())})
                time.sleep(1)


class AltoFalante(threading.Thread):
    """Guarda o último segundo do que o Android tocou."""

    def __init__(self):
        super().__init__(daemon=True)
        self.ultimo = []
        self.novas = 0
        self.trava = threading.Lock()

    def run(self):
        formato = pb.AudioFormat(
            samplingRate=TAXA,
            channels=pb.AudioFormat.Mono,
            format=pb.AudioFormat.AUD_FMT_S16,
            mode=pb.AudioFormat.MODE_REAL_TIME,
        )
        while True:
            try:
                for pacote in controle.streamAudio(formato):
                    n = len(pacote.audio) // 2
                    amostras = [v / 32768.0 for v in struct.unpack(f"<{n}h", pacote.audio)]
                    with self.trava:
                        self.ultimo.extend(amostras)
                        self.ultimo = self.ultimo[-TAXA:]
                        self.novas += n
            except grpc.RpcError as erro:
                registrar({"aviso": "streamAudio caiu", "erro": str(erro.code())})
                time.sleep(1)

    def medir(self):
        with self.trava:
            trecho = list(self.ultimo[-9600:])
            # Quantas amostras chegaram desde a última medida: um tom puro dá
            # a mesma energia em toda janela (200 ms são ciclos inteiros de 440
            # e de 1700 Hz), e é este número que mostra que o som é novo.
            novas, self.novas = self.novas, 0
        return {
            "fala_amostras_novas": novas,
            "fala_e440": round(energia(trecho, 440), 6),
            "fala_e1700": round(energia(trecho, 1700), 6),
            "fala_e1000": round(energia(trecho, 1000), 6),
        }


# ------------------------------------------------------------------ o WebView


class Pagina:
    def __init__(self):
        # O soquete leva o pid de quem o abriu; outros WebViews do sistema
        # também abrem o seu.
        pid = adb("shell", "pidof", PACOTE, verificar=False).strip()
        soquete = f"webview_devtools_remote_{pid}"
        if not pid or soquete not in adb("shell", "cat", "/proc/net/unix"):
            raise RuntimeError("o WebView do app não expõe o DevTools (o app está aberto?)")
        adb("forward", "tcp:9333", f"localabstract:{soquete}")
        paginas = json.load(urllib.request.urlopen("http://127.0.0.1:9333/json", timeout=10))
        alvo = next(p for p in paginas if p.get("type") == "page")
        self.ws = websocket.create_connection(alvo["webSocketDebuggerUrl"], timeout=60, suppress_origin=True)
        self.n = 0

    def avaliar(self, expressao):
        self.n += 1
        self.ws.send(json.dumps({
            "id": self.n,
            "method": "Runtime.evaluate",
            "params": {"expression": expressao, "awaitPromise": True, "returnByValue": True},
        }))
        while True:
            resposta = json.loads(self.ws.recv())
            if resposta.get("id") == self.n:
                resultado = resposta.get("result", {})
                if "exceptionDetails" in resultado:
                    return {"excecao": resultado["exceptionDetails"].get("exception", {}).get("description")}
                return resultado.get("result", {}).get("value")


# ------------------------------------------------------------------ as fases


def estado_do_android():
    """O que o sistema diz da captura deste app e do serviço."""
    audio = adb("shell", "dumpsys", "audio", verificar=False)
    silenciado = None
    for linha in audio.splitlines():
        if PACOTE in linha or "silenced" in linha.lower():
            if "silenced:true" in linha.replace(" ", "").lower() or "silenced=true" in linha.replace(" ", "").lower():
                silenciado = True
            elif silenciado is None and ("silenced:false" in linha.replace(" ", "").lower() or "silenced=false" in linha.replace(" ", "").lower()):
                silenciado = False
    servicos = adb("shell", "dumpsys", "activity", "services", PACOTE, verificar=False)
    return {
        "servico_em_primeiro_plano": "isForeground=true" in servicos,
        "captura_silenciada": silenciado,
    }


def textos_na_tela():
    """Os textos da tela agora e o centro de cada um, pelo `uiautomator`."""
    adb("shell", "uiautomator", "dump", "/sdcard/seele-prova.xml", verificar=False)
    xml = adb("shell", "cat", "/sdcard/seele-prova.xml", verificar=False)
    achados = {}
    for no in re.findall(r"<node [^>]*>", xml):
        texto = re.search(r'text="([^"]+)"', no)
        caixa = re.search(r'bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"', no)
        if texto and caixa:
            x0, y0, x1, y1 = map(int, caixa.groups())
            achados.setdefault(texto.group(1), ((x0 + x1) // 2, (y0 + y1) // 2))
    return achados


def medir(rotulo, segundos, alto_falante):
    for _ in range(segundos):
        time.sleep(1)
        linha = {"fase": rotulo}
        linha.update(alto_falante.medir())
        linha.update(estado_do_android())
        registrar(linha)


def main():
    microfone = Microfone()
    alto_falante = AltoFalante()
    alto_falante.start()
    pagina = None
    for fase in FASES:
        if fase == "abrir":
            adb("shell", "am", "start", "-n", f"{PACOTE}/.MainActivity")
            time.sleep(8)
            pagina = Pagina()
            registrar({"fase": "abrir", "marca": pagina.avaliar(
                "({casca: document.documentElement.dataset.casca, nativo: document.documentElement.dataset.nativo, ponte: typeof globalThis.CELULAR_NATIVO})")})
        elif fase == "permissoes":
            registrar({"fase": "permissoes", "estado": pagina.avaliar("CELULAR_NATIVO.permissoes()")})
        elif fase == "entrar":
            resposta = pagina.avaliar(f"""(async () => {{
                const inv = window.__TAURI__.core.invoke;
                // Microfone sempre aberto e sem a redução de ruído: o padrão
                // é apertar para falar (ninguém aperta no emulador), e um tom
                // contínuo é o ruído estacionário que a redução existe para
                // apagar. A sonda faz o mesmo do lado dela.
                await inv('set_voice_mode', {{mode: 'Open'}});
                await inv('ajustar_reducao_de_ruido', {{forca: 0}});
                const e = await inv('connect', {{server: '{SERVIDOR}', nickname: 'celular', audio: true, joinSecret: null, tentativa: null}});
                const sala = e.snapshot.voice_rooms[0].id;
                await inv('enter_voice_room', {{carimbo: e.carimbo, voiceRoom: sala}});
                return {{carimbo: e.carimbo, sala, servidor: e.snapshot.server}};
            }})().catch((erro) => ({{erro: JSON.stringify(erro)}}))""")
            registrar({"fase": "entrar", "resposta": resposta})
            time.sleep(1)
            if not microfone.is_alive():
                microfone.start()
            time.sleep(2)
        elif fase.startswith("frente:"):
            medir("frente", int(fase.split(":")[1]), alto_falante)
        elif fase == "fundo":
            # Outro app na frente, como um jogo: o SEELE vai para o fundo. Não
            # o HOME: com o Pixel Launcher na frente, a escuta do «Ok Google»
            # abre a dela, e o microfone virtual do emulador (37.3) entrega a
            # injeção só a ela — o SEELE lê zeros, com o Android dizendo que a
            # captura dele está ativa e não silenciada (`Sil n` no
            # AudioFlinger). Medido; num celular de verdade o microfone serve
            # as duas capturas. `fundo-home` deixa repetir.
            adb("shell", "am", "start", "-a", "android.settings.SETTINGS")
            registrar({"fase": "fundo", "feito": "Ajustes na frente"})
            time.sleep(2)
        elif fase == "fundo-home":
            adb("shell", "input", "keyevent", "KEYCODE_HOME")
            registrar({"fase": "fundo-home", "feito": "HOME"})
            time.sleep(2)
        elif fase == "jogo":
            # O «jogo»: o Chrome tocando um tom de 1700 Hz, servido pelo Mac
            # (`provar-android.sh`). O Chrome não dá play sozinho num arquivo
            # de áudio; o toque é no botão do player, no meio da tela do
            # Pixel 7 do AVD da prova.
            adb("shell", "am", "start", "-a", "android.intent.action.VIEW",
                "-d", os.environ.get("PROVA_JOGO", "http://10.0.2.2:7890/jogo.wav"),
                "-n", "com.android.chrome/com.google.android.apps.chrome.Main")
            time.sleep(4)
            adb("shell", "input", "tap", "215", "1437")
            registrar({"fase": "jogo", "feito": "Chrome tocando o tom de 1700 Hz na frente"})
            time.sleep(2)
        elif fase == "jogo-video":
            # O «jogo» da prova da tela: o Chrome marca o som dele como proibido
            # à captura (`FLAG_NO_MEDIA_PROJECTION`, medido no `dumpsys audio`),
            # então a tela do celular o captura mudo — com razão. O Google
            # Fotos toca um vídeo com o tom de 1700 Hz (`seele-jogo.mp4`, que
            # o `provar-android.sh` põe em /sdcard/Movies) e deixa capturar.
            linhas = adb("shell", "content", "query", "--uri", "content://media/external/video/media",
                         "--projection", "_id:_display_name", verificar=False)
            achado = re.search(r"_id=(\d+), _display_name=seele-jogo\.mp4", linhas)
            if not achado:
                raise SystemExit("o vídeo do jogo (seele-jogo.mp4) não está no emulador")
            adb("shell", "am", "start", "-a", "android.intent.action.VIEW",
                "-d", f"content://media/external/video/media/{achado.group(1)}", "-t", "video/mp4")
            registrar({"fase": "jogo-video", "feito": "Google Fotos tocando o vídeo de 1700 Hz na frente"})
            time.sleep(4)
        elif fase.startswith("medir:"):
            _, rotulo, segundos = fase.split(":")
            medir(rotulo, int(segundos), alto_falante)
        elif fase == "mic-desligado":
            microfone.ligado.clear()
            registrar({"fase": "mic-desligado"})
        elif fase == "mic-ligado":
            microfone.ligado.set()
            registrar({"fase": "mic-ligado"})
        elif fase == "voltar":
            adb("shell", "am", "start", "-n", f"{PACOTE}/.MainActivity")
            time.sleep(3)
        elif fase in ("botao-mudo", "botao-sair"):
            # O mesmo `Intent` que o botão da notificação manda ao serviço (o
            # serviço não é exportado: precisa do `adb root`).
            acao = "MUDO" if fase == "botao-mudo" else "SAIR"
            adb("shell", "am", "startservice", "-n", f"{PACOTE}/.celular.ChamadaService",
                "-a", f"tech.datadev.seele.chamada.{acao}")
            time.sleep(2)
            estado = pagina.avaliar("""(async () => {
                const r = await window.__TAURI__.core.invoke('snapshot', {carimbo: {sessao: 1, geracao: 1}});
                const s = r.snapshot || r;
                return {mudo: s.muted, na_sala: (s.voice_rooms || []).some((v) => v.occupied_by_us)};
            })().catch((erro) => ({erro: String(erro)}))""") if pagina else None
            registrar({"fase": fase, "estado": estado})
        elif fase == "tela":
            # A tela do celular para a sala, pela ponte (`mostrarTela`), com o
            # som; a folha do sistema é aceita aqui como a pessoa aceitaria:
            # «Compartilhar a tela inteira», e «Compartilhar tela».
            pagina.avaliar("""(() => {
                window.__tela = 'esperando';
                CELULAR_NATIVO.mostrarTela(
                    {banda_bps: null, altura_maxima: 720, quadros_maximos: 30, prioridade: 'nitidez', com_som: true},
                    {sessao: 1, geracao: 1})
                  .then((r) => { window.__tela = r; })
                  .catch((e) => { window.__tela = {erro: JSON.stringify(e)}; });
            })()""")
            tocados = []
            for _ in range(10):
                time.sleep(1.5)
                if pagina.avaliar("window.__tela") != "esperando":
                    break
                botoes = textos_na_tela()
                for texto in ("Share one app", "Share entire screen", "Share screen", "Start now",
                              "Compartilhar um app", "Compartilhar a tela inteira",
                              "Compartilhar tela", "Iniciar agora"):
                    if texto in botoes and texto not in tocados[-1:]:
                        adb("shell", "input", "tap", *map(str, botoes[texto]))
                        tocados.append(texto)
                        break
            time.sleep(1)
            registrar({"fase": "tela", "tocados": tocados, "resposta": pagina.avaliar("window.__tela")})
        elif fase == "parar-tela":
            resposta = pagina.avaliar("""window.__TAURI__.core.invoke('parar_de_compartilhar',
                {carimbo: {sessao: 1, geracao: 1}}).then(() => 'parada').catch((e) => JSON.stringify(e))""")
            registrar({"fase": "parar-tela", "resposta": resposta})
            time.sleep(2)
        elif fase == "notificacao":
            # Só a notificação do app: o bloco `NotificationRecord` dele até o
            # próximo.
            linhas, dentro = [], False
            for l in adb("shell", "dumpsys", "notification", "--noredact").splitlines():
                if "NotificationRecord(" in l:
                    dentro = f"pkg={PACOTE}" in l
                if dentro and any(k in l for k in ("android.title=", "android.text=", "actions=", "\"", "flags=", "fgServiceShown")):
                    linhas.append(l.strip())
            registrar({"fase": "notificacao", "texto": linhas[:20]})
        else:
            raise SystemExit(f"fase desconhecida: {fase}")


if __name__ == "__main__":
    main()
