# O SEELE no celular (casco nativo: Android e iOS)

O app do celular é **o mesmo app do computador**: este pacote (`seele-celular`)
compila o mesmo `../src/main.rs` como biblioteca do Tauri mobile, com a mesma
`../ui/`. A interface do celular (`ui/celular-*`) já existia para o navegador;
aqui ela roda dentro de um app de verdade, e a voz é a do desktop, toda no Rust
(`seele-ffi`; o `cpal` fala AAudio no Android e CoreAudio no iOS).

**O motivo de existir** é a voz que continua enquanto a pessoa joga. No
navegador do celular, quando o jogo toma o som ou a aba vai para o fundo, o
microfone da página para. No app:

| | Android | iOS |
|---|---|---|
| App no fundo | serviço em primeiro plano `microphone` + `mediaPlayback`, com a notificação «Na chamada · <sala>» (Desligar/Ligar microfone, Sair da chamada) | sessão de áudio ativa + modo de fundo `audio` |
| Jogo tocando junto | foco de áudio «pode abaixar os outros»; perder o foco não para nada | `playAndRecord` + `voiceChat` + `mixWithOthers` |
| Ligação, Siri, outro app no microfone | o sistema silencia a captura; o app avisa a interface e volta sozinho | interrupção; o app reabre os aparelhos quando ela acaba |
| Tela apagada | wake lock parcial + Wi-Fi em baixa latência, só durante a chamada | o modo `audio` cobre |

Onde mora cada peça:

- `../src/celular.rs`: a marca da casca (`data-casca="celular"`,
  `data-nativo`), o vigia que liga o serviço quando há voz, os botões da
  notificação e as permissões;
- `plugin/`: o plugin `tauri-plugin-seele-celular` (Kotlin em
  `plugin/android`, Swift em `plugin/ios`); em `plugin/src/jni_inicio.rs`, a
  máquina Java que o `cpal` (áudio) e o verificador de certificados do
  `reqwest` pedem no Android e que o Tauri não entrega (o único `unsafe` do
  plugin, isolado como o do `seele-video`);
- `../ui/ponte-celular.js`: os ganchos que a interface do celular usa
  (`CELULAR_NATIVO`, eventos `seele:celular-*`);
- `gen/android`, `gen/apple`: os projetos gerados pelo `cargo tauri android|ios
  init` (com a assinatura de release no `gen/android/app/build.gradle.kts`);
- `vendor/swift-rs`: ver `vendor/LEIA-ME.md`;
- `prova/`: a prova no emulador (tom conhecido nas duas direções):
  `sh prova/provar-android.sh` monta tudo e termina com `prova/resumo.py`.

## Instalar no Android do dono (o .apk de depuração)

Não precisa de loja nem de conta. O .apk de depuração é assinado com a chave
de depuração do Android desta máquina.

1. No Mac, com o ambiente montado (ver «Compilar», abaixo):
   `cargo tauri android build --debug --apk --target aarch64` nesta pasta. O
   arquivo sai em
   `gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk`.
2. Leve o arquivo ao celular (cabo, Google Drive, Telegram, o que for) e toque
   nele. O Android pede para permitir «instalar apps desconhecidos» para o app
   que abriu o arquivo (o Files, o Chrome, o Drive): permita **só para ele**.
   - Ou, com o cabo e a «Depuração USB» ligada nas Opções do desenvolvedor:
     `adb install -r app-universal-debug.apk`.
3. Abra o SEELE. Na primeira sala de voz, o app explica e pede o microfone e
   (Android 13+) as notificações. As duas são precisas para a voz seguir com o
   jogo aberto: sem a de notificações a voz segue, só o aviso fixo não aparece.
4. Alguns fabricantes (Xiaomi, Samsung, Huawei) matam apps no fundo mesmo com
   o serviço: se a voz cair depois de alguns minutos com a tela apagada, em
   Ajustes › Apps › SEELE › Bateria, escolha «Sem restrições».

### O .apk de release (o que vai para o celular do dono e, depois, o get.seele.sh)

`sh gerar-apk-release.sh`: só arm64, com LTO e sem símbolos, assinado. O
arquivo sai em `gen/android/app/build/outputs/apk/arm64/release/`.

- **A chave definitiva** é do dono: `sh criar-chave-android.sh`, uma vez (cria
  `~/.seele-android/seele-android.jks` e `keystore.properties`, fora do
  repositório; guarde num cofre, como a do Tauri em `~/.tauri`).
- **Até ela existir**, há uma chave de teste em
  `~/.seele-android/seele-android-teste.jks` (senha aleatória, só no
  `keystore-teste.properties`, chmod 600):
  `SEELE_ANDROID_ASSINATURA=~/.seele-android/keystore-teste.properties sh gerar-apk-release.sh`.
- Atualizar por cima só funciona com a **mesma** chave: o .apk da chave de
  teste e o da definitiva não se substituem (é desinstalar e instalar, e os
  dados do app no celular vão junto).

## Instalar no iPhone do dono (Xcode, equipe pessoal grátis)

Enquanto a conta da empresa não sai, o Xcode instala apps no próprio iPhone com
a «equipe pessoal» (Personal Team) do Apple ID, de graça. **A instalação vale
7 dias**: depois disso o app não abre, e é só repetir o passo 5 (os dados
ficam).

1. No iPhone: Ajustes › Privacidade e Segurança › **Modo de Desenvolvedor**
   (aparece depois do primeiro passo 5; o iPhone reinicia).
2. No Mac: Xcode › Settings › Accounts › «+» › Apple ID (o seu, pessoal).
3. Nesta pasta: `cargo tauri ios build --open` não é preciso; abra direto o
   projeto: `open gen/apple/seele-celular.xcodeproj`.
4. No Xcode, alvo `seele-celular_iOS` › Signing & Capabilities: marque
   «Automatically manage signing», escolha **Team: <seu nome> (Personal
   Team)** e troque o Bundle Identifier para algo só seu, por exemplo
   `tech.datadev.seele.alexandre` (a equipe pessoal não pode usar um
   identificador que a conta da empresa vai registrar).
5. Ligue o iPhone no cabo, escolha-o no topo da janela do Xcode e aperte ▶. Na
   primeira vez: no iPhone, Ajustes › Geral › VPN e Gerenciamento de
   Dispositivos › confie no seu Apple ID.
6. O ▶ do Xcode roda o `cargo tauri ios xcode-script`, que compila o Rust. O
   Xcode aberto pelo Finder não herda o `PATH` do terminal: se ele não achar o
   `cargo`, abra pelo terminal (`open gen/apple/seele-celular.xcodeproj`
   depois de `export PATH="$HOME/.cargo/bin:$PATH"`).

**No Simulador** (sem iPhone): `cargo tauri ios dev` escolhe um Simulador, ou
`cargo tauri ios build --debug --target aarch64-sim` gera o `.app` em
`gen/apple/build/arm64-sim/`.

### O que só a conta paga liga (pronto para quando ela sair)

- **CallKit**: a chamada aparece como ligação do sistema (tela bloqueada,
  histórico, «atender» do fone Bluetooth). O plugin já trata a sessão de áudio
  do jeito que o CallKit espera (`playAndRecord` + `voiceChat`); falta o
  `CXProvider`, que precisa de um app assinado pela empresa para valer.
- **PushKit (VoIP push)**: tocar uma chamada com o app fechado. O modo de fundo
  `voip` já está no `Info.ios.plist`; falta o certificado de push VoIP e o
  servidor mandando o push. Desde o iOS 13 todo push VoIP **tem** de abrir uma
  chamada no CallKit: os dois entram juntos.
- **TestFlight e App Store**: distribuir sem cabo e sem os 7 dias.
- **Compartilhar a tela no iPhone** (ReplayKit, extensão de broadcast): precisa
  de um App Group, que a equipe pessoal não tem.
- Trocar o Bundle Identifier de volta para `tech.datadev.seele` e escolher o
  time da empresa no passo 4.

## Compilar (a máquina de quem compila)

- Rust com os alvos: `rustup target add aarch64-linux-android aarch64-apple-ios
  aarch64-apple-ios-sim` (o `rust-toolchain.toml` fixa a versão).
- `cargo install tauri-cli --version "^2"`.
- iOS: Xcode (testado com o 27.2) e `brew install xcodegen cocoapods`.
- Android, tudo no espaço do usuário, sem sudo:

  ```sh
  brew install openjdk@17
  brew install --cask android-commandlinetools
  export JAVA_HOME=/opt/homebrew/opt/openjdk@17/libexec/openjdk.jdk/Contents/Home
  export ANDROID_HOME=$HOME/Library/Android/sdk
  sdkmanager --sdk_root=$ANDROID_HOME "platform-tools" "build-tools;35.0.0" \
    "platforms;android-36" "ndk;28.2.13676358"
  export NDK_HOME=$ANDROID_HOME/ndk/28.2.13676358
  # O CMake do libopus procura o NDK por estas duas:
  export ANDROID_NDK_ROOT=$NDK_HOME ANDROID_NDK=$NDK_HOME
  # O bindgen do QuickJS (rquickjs) precisa dos cabeçalhos do Android:
  export BINDGEN_EXTRA_CLANG_ARGS_aarch64_linux_android="--sysroot=$NDK_HOME/toolchains/llvm/prebuilt/darwin-x86_64/sysroot"
  ```

  Para `cargo check`/`clippy --target aarch64-linux-android` fora do
  `cargo tauri`, o compilador e o linker são os da **API 26**
  (`$NDK_HOME/toolchains/llvm/prebuilt/darwin-x86_64/bin/aarch64-linux-android26-clang`
  em `CC_aarch64_linux_android` e `CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER`):
  o `libaaudio` do `cpal` não existe antes dela (o erro é `unable to find
  library -laaudio`).

  Medido nesta máquina: 8,9 GB em `~/Library/Android/sdk` (NDK 2,8 GB, imagem
  do emulador 4,3 GB, emulador 1,2 GB), 5,6 GB do AVD da prova em
  `~/.android/avd`, 1,6 GB de cache do Gradle e 305 MB do JDK. Só para
  compilar, sem o emulador: perto de 6 GB.
- Os projetos já estão gerados em `gen/`. Se precisar gerar de novo:
  `cargo tauri android init --ci` / `cargo tauri ios init --ci` nesta pasta (a
  pasta `src/` existe só para o `xcodegen`, ver `src/LEIA-ME.md`), e reponha a
  assinatura de release no `gen/android/app/build.gradle.kts`.

## O que fica de fora por enquanto

- Compartilhar a tela no Android (MediaProjection, com o som do jogo por
  AudioPlaybackCapture e **sem** a voz recebida): próxima etapa deste ramo. Até
  lá `CELULAR_NATIVO.podeMostrarTela` é `false`.
- Câmera no celular: a interface não oferece.
- Hospedar um servidor no celular: compila (é o mesmo app), mas não é um caso
  pensado para o celular.
