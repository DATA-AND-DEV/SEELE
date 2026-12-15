#!/bin/sh
# A prova do casco do celular no emulador do Android: a voz segue com o app no
# fundo e um «jogo» tocando, medida com tom conhecido nas duas direções.
#
#   - a sonda (`crates/seele-conformance/tests/sonda_do_celular.rs`) sobe um
#     servidor no Mac e entra na sala com um microfone de mentira de 440 Hz; ela
#     escreve o que ouve, e o 1000 Hz no que ela ouve só pode ter vindo do
#     microfone do celular;
#   - `emulador.py` põe 1000 Hz no microfone do emulador (gRPC `injectAudio`),
#     tira o alto-falante dele (`streamAudio`) e mede ali o 440 Hz da sonda e o
#     1700 Hz do «jogo» (o Chrome tocando `jogo.wav`);
#   - a tela do celular: a sonda assiste e mede o som da tela. O «jogo» ali é
#     o Google Fotos tocando `seele-jogo.mp4` (1700 Hz; o Chrome proíbe a
#     captura do som dele), e o 440 Hz da sonda, que o celular toca no
#     alto-falante, não pode voltar pelo som da tela. Precisa do `ffmpeg`.
#
# Precisa do ambiente do Android do `LEIA-ME.md` (JDK, SDK, NDK) e de um AVD
# Pixel 7 com a imagem `system-images;android-36;google_apis;arm64-v8a`
# (`google_apis`, e não `google_apis_playstore`: o `adb root` é preciso para
# ler o estado da captura). Nada aqui toca a rede de fora: o emulador chega ao
# Mac por 10.0.2.2.
#
#   sh apps/seele-app/celular/prova/provar-android.sh [pasta-de-trabalho]
#
# `PROVA_SO_A_TELA=1` roda só a fase da tela (o botão TELA de verdade, o aviso
# do Android, a parada pela notificação e pelo botão, e as fotos), sem as
# fases da voz e o controle.
#
# `PROVA_GPU=host` sobe o emulador com a placa de vídeo do Mac, e não com o
# SwiftShader. **As fotos da tela valem só com ela**: o SwiftShader rasteriza a
# página do WebView em ladrilhos e, numa tela comprida, repete a primeira
# fileira deles mais abaixo (a «cópia fantasma do topo» da sessão, que não está
# no DOM nem no compositor; sessao-android, 05/12). A voz e o controle não
# dependem disso, e o padrão continua o SwiftShader, que roda sem placa.
#
# Escreve em <pasta>/prova.jsonl (o celular) e <pasta>/sonda.jsonl (a sonda).
set -eu

AQUI=$(cd "$(dirname "$0")" && pwd)
RAIZ=$(cd "$AQUI/../../../.." && pwd)
PASTA=${1:-$(mktemp -d)}
AVD=${SEELE_AVD:-seele-teste}
APK="$AQUI/../gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk"
PACOTE=tech.datadev.seele
: "${ANDROID_HOME:?monte o ambiente do Android (LEIA-ME.md)}"
export PATH="$ANDROID_HOME/platform-tools:$ANDROID_HOME/emulator:$PATH"
mkdir -p "$PASTA"
echo "pasta da prova: $PASTA"

# --- o Python da medida (gRPC do emulador + DevTools do WebView)
if [ ! -x "$PASTA/venv/bin/python" ]; then
  python3 -m venv "$PASTA/venv"
  "$PASTA/venv/bin/pip" -q install grpcio grpcio-tools websocket-client
fi
mkdir -p "$PASTA/grpc"
"$PASTA/venv/bin/python" -I -m grpc_tools.protoc -I "$ANDROID_HOME/emulator/lib" \
  --python_out="$PASTA/grpc" --grpc_python_out="$PASTA/grpc" \
  "$ANDROID_HOME/emulator/lib/emulator_controller.proto"

# --- o «jogo»: 4 minutos de 1700 Hz, servidos ao emulador pelo Mac
mkdir -p "$PASTA/www"
"$PASTA/venv/bin/python" -I - "$PASTA/www/jogo.wav" <<'EOF'
import math, struct, sys, wave
with wave.open(sys.argv[1], "wb") as w:
    w.setnchannels(1); w.setsampwidth(2); w.setframerate(48000)
    w.writeframes(b"".join(struct.pack("<h", int(0.3 * 32767 * math.sin(2 * math.pi * 1700 * i / 48000)))
                           for i in range(48000 * 240)))
EOF
python3 -m http.server 7890 --bind 127.0.0.1 --directory "$PASTA/www" >"$PASTA/http.log" 2>&1 &
HTTP=$!

# --- o «jogo» da tela: um vídeo de 4 minutos com o tom de 1700 Hz
ffmpeg -loglevel error -y -f lavfi -i "color=c=0x3050a0:s=320x240:r=15" \
  -f lavfi -i "sine=frequency=1700:sample_rate=48000" -t 240 -c:v libx264 \
  -pix_fmt yuv420p -preset veryfast -c:a aac -b:a 96k -shortest "$PASTA/seele-jogo.mp4"

# --- o emulador (sem janela) e o app
if ! adb get-state >/dev/null 2>&1; then
  emulator -avd "$AVD" -no-window -no-snapshot -no-boot-anim -grpc 8554 \
    -gpu "${PROVA_GPU:-swiftshader_indirect}" >"$PASTA/emulador.log" 2>&1 &
  adb wait-for-device
  until [ "$(adb shell getprop sys.boot_completed | tr -d '\r')" = 1 ]; do sleep 2; done
fi
adb root >/dev/null; sleep 2
adb install -r "$APK" | tail -1
# Cada sonda nasce com um certificado novo: a impressão guardada da rodada
# anterior recusaria a conexão (`PinChanged`). Dados do app do zero.
adb shell pm clear "$PACOTE" >/dev/null
adb shell pm grant "$PACOTE" android.permission.RECORD_AUDIO
adb shell pm grant "$PACOTE" android.permission.POST_NOTIFICATIONS
adb shell media volume --stream 3 --set 12 >/dev/null 2>&1 || true
# O Chrome sem a tela de boas-vindas (é ele quem toca o «jogo»)
adb shell 'echo "chrome --disable-fre --no-default-browser-check --no-first-run" > /data/local/tmp/chrome-command-line'
adb shell am set-debug-app --persistent com.android.chrome
adb push "$PASTA/seele-jogo.mp4" /sdcard/Movies/seele-jogo.mp4 | tail -1
adb shell am broadcast -a android.intent.action.MEDIA_SCANNER_SCAN_FILE \
  -d file:///sdcard/Movies/seele-jogo.mp4 >/dev/null

# --- a sonda
( cd "$RAIZ" && SONDA_PORTA=7801 SONDA_SEGUNDOS=900 cargo test -p seele-conformance \
    --test sonda_do_celular -- --ignored --nocapture 2>/dev/null | grep --line-buffered '^{' >"$PASTA/sonda.jsonl" ) &
SONDA=$!
until grep -q pronta "$PASTA/sonda.jsonl" 2>/dev/null; do sleep 2; done
# O `kill` do subshell não chega ao binário da sonda, que seguraria a porta
# para a próxima rodada: ele sai pelo nome.
trap 'kill $HTTP $SONDA 2>/dev/null || true; pkill -f "sonda_do_celular-" 2>/dev/null || true' EXIT

# --- as fases
cd "$AQUI"
if [ -z "${PROVA_SO_A_TELA:-}" ]; then
"$PASTA/venv/bin/python" -I emulador.py "$PASTA/grpc" "$PASTA/prova.jsonl" \
  abrir permissoes entrar frente:10 notificacao fundo medir:fundo:20 \
  jogo medir:fundo-com-jogo:20 mic-desligado medir:mic-desligado:8 \
  mic-ligado medir:mic-de-volta:8 botao-mudo notificacao medir:mudo-pela-notificacao:6 \
  botao-mudo medir:som-pela-notificacao:6 voltar medir:frente-de-novo:6 \
  botao-sair medir:saiu-pela-notificacao:4
fi

# --- a tela do celular, com o som do «jogo» e sem a voz da sala
# Pelo botão TELA da faixa de voz, tocado como um dedo (botao-tela-android):
# primeiro a recusa no aviso (volta ao estado de antes, sem erro), depois o
# aceite; a parada vem do «Parar a tela» da notificação (tocado na gaveta,
# com o SEELE de volta na frente: com o vídeo tocando o `uiautomator` não lê a
# tela) e, na segunda vez, do mesmo botão. As fotos ficam na pasta da prova (`PROVA_FOTOS` muda).
adb shell am force-stop "$PACOTE"
adb shell am force-stop com.android.chrome
"$PASTA/venv/bin/python" -I emulador.py "$PASTA/grpc" "$PASTA/prova.jsonl" \
  abrir entrar abrir-servidor ver-tela foto:botao-tela botao-tela-recusar foto:depois-da-recusa \
  botao-tela-aceitar foto:tela-no-ar notificacao medir:tela-sem-jogo:8 jogo-video medir:tela-com-jogo:20 \
  voltar parar-pela-notificacao medir:depois-da-tela:6 \
  botao-tela-aceitar medir:tela-de-novo:4 botao-tela-parar medir:depois-do-botao:4 \
  ajustes-fora foto:o-que-o-celular-nao-faz
adb shell am force-stop com.google.android.apps.photos
if [ -n "${PROVA_SO_A_TELA:-}" ]; then
  adb shell am force-stop "$PACOTE"
  "$PASTA/venv/bin/python" -I resumo.py "$PASTA/prova.jsonl" "$PASTA/sonda.jsonl"
  exit 0
fi

# --- o controle: sem o serviço em primeiro plano, o Android corta o microfone
# no fundo. Prova que a medida acima vem do serviço, e não do emulador ser
# frouxo.
adb shell am force-stop "$PACOTE"
adb shell am force-stop com.android.chrome
adb shell am force-stop com.android.settings
adb shell cmd appops set "$PACOTE" START_FOREGROUND deny
"$PASTA/venv/bin/python" -I emulador.py "$PASTA/grpc" "$PASTA/prova.jsonl" \
  abrir entrar medir:controle-frente:8 fundo medir:controle-fundo:15
adb shell cmd appops set "$PACOTE" START_FOREGROUND allow
adb shell am force-stop "$PACOTE"

python3 "$AQUI/resumo.py" "$PASTA/prova.jsonl" "$PASTA/sonda.jsonl"
echo "feito: $PASTA/prova.jsonl e $PASTA/sonda.jsonl"
