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
| Mostrar a tela | MediaProjection + codificador H.264 do aparelho, com o som dos outros apps (AudioPlaybackCapture) e **nunca** a voz da chamada | precisa da conta paga (ReplayKit) |

**A tela do Android** (`CELULAR_NATIVO.mostrarTela(limites)`): a pessoa toca em
TELA, o sistema pergunta («Compartilhar a tela inteira» → «Compartilhar tela»),
e a captura entra na mesma transmissão de tela do computador — quem assiste vê
uma tela, e não uma câmera. O serviço da chamada passa a ser também
`mediaProjection` (Android 14+ exige). O som vem dos outros apps; a voz da
chamada fica de fora por duas travas, cada uma bastaria: `excludeUid` na
captura e `android:allowAudioPlaybackCapture="false"` no manifesto (o sistema
marca o som do SEELE como proibido a captura). **Um app que proíbe a captura
do som dele** (o Chrome, por exemplo) vai mudo: a imagem segue, e o registro
diz «o som da tela do celular … pico=0.0». Parar: `parar_de_compartilhar`, ou
«Parar» no aviso do sistema.

Onde mora cada peça:

- `../src/celular.rs`: a marca da casca (`data-casca="celular"`,
  `data-nativo`), o vigia que liga o serviço quando há voz, os botões da
  notificação e as permissões;
- `plugin/`: o plugin `tauri-plugin-seele-celular` (Kotlin em
  `plugin/android`, Swift em `plugin/ios`); em `plugin/src/jni_inicio.rs`, a
  máquina Java que o `cpal` (áudio) e o verificador de certificados do
  `reqwest` pedem no Android e que o Tauri não entrega (o único `unsafe` do
  plugin, isolado como o do `seele-video`); em `TelaDoCelular.kt` e
  `plugin/src/jni_tela.rs` + `tela.rs`, a tela do Android (os quadros e o som
  vão ao Rust por métodos nativos, e dali à transmissão pela FFI:
  `compartilhar_tela_de_fora`, `quadro_da_camera`, `som_da_tela_de_fora`);
- `../ui/ponte-celular.js`: os ganchos que a interface do celular usa
  (`CELULAR_NATIVO`, eventos `seele:celular-*`, e as margens do sistema em
  `--nativo-seguro-topo|pe|esq|dir`);
- `gen/android`, `gen/apple`: os projetos gerados pelo `cargo tauri android|ios
  init` (com a assinatura de release no `gen/android/app/build.gradle.kts`);
- `gerar-apk-release.sh`, `criar-chave-android.sh`: o .apk de release e a
  chave dele; `gerar-ios.sh`: o app do iOS (Simulador ou iPhone) sem o
  `cargo tauri ios build`;
- `vendor/swift-rs`: ver `vendor/LEIA-ME.md`;
- `prova/`: a prova no emulador (tom conhecido nas duas direções, e a tela com
  o som do «jogo» sem a voz da sala): `sh prova/provar-android.sh` monta tudo
  e termina com `prova/resumo.py`.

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
   (aparece depois da primeira instalação; o iPhone reinicia).
2. No Mac: Xcode › Settings › Accounts › «+» › Apple ID (o seu, pessoal). Ali
   aparece a equipe «<seu nome> (Personal Team)»; o Team ID (10 letras e
   números) está no mesmo painel, ou em `security find-identity -v -p
   codesigning` depois do primeiro build.
3. Na raiz do repositório, com o iPhone no cabo:

   ```sh
   EQUIPE=<Team ID> ID=tech.datadev.seele.<voce> \
     sh apps/seele-app/celular/gerar-ios.sh iphone
   xcrun devicectl list devices            # o identificador do iPhone
   xcrun devicectl device install app --device <iPhone> <o .app que o script mostrou>
   ```

   O `ID` tem de ser só seu (a equipe pessoal não pode usar o identificador
   que a conta da empresa vai registrar).
4. Na primeira vez: no iPhone, Ajustes › Geral › VPN e Gerenciamento de
   Dispositivos › confie no seu Apple ID. Depois, abra o SEELE e permita o
   microfone.

**Este modo `iphone` não foi testado aqui** (não há iPhone nesta máquina); o
modo `simulador` do mesmo script foi. Se o `xcodebuild` reclamar da
assinatura, o caminho do Xcode também serve: nesta pasta, `cargo tauri ios
dev --open` (abre o Xcode e **fica rodando**; deixe o terminal aberto), no
Xcode › alvo `seele-celular_iOS` › Signing & Capabilities marque
«Automatically manage signing», escolha a equipe pessoal, troque o Bundle
Identifier, escolha o iPhone no topo e aperte ▶. Nesse caminho o app carrega a
página do Mac (modo de desenvolvimento): só funciona com o Mac por perto, e o
iPhone pede «Rede local». Com o Xcode aberto direto (Finder, `open
...xcodeproj`) a fase «Build Rust Code» para em «failed to read CLI options:
... Connection refused»: ela pede as opções ao `cargo tauri ios dev`.

**No Simulador** (sem iPhone):

```sh
sh apps/seele-app/celular/gerar-ios.sh simulador
xcrun simctl boot "iPhone 16"           # qualquer iPhone de `xcrun simctl list devices`
xcrun simctl install booted target/ios-xcode/Build/Products/debug-iphonesimulator/SEELE.app
xcrun simctl launch booted tech.datadev.seele
```

Por que o script e não o `cargo tauri ios build --target aarch64-sim`: a CLI
recusa compilar quando falta o runtime do Simulador da mesma versão do SDK
(«Xcode Simulator SDK 27.2 is not installed» com o runtime 27.0 instalado; o
27.2 são uns 8 GB em Xcode › Settings › Components). Com ele instalado, o
comando da CLI também serve.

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

- Compartilhar a tela no iPhone: precisa da conta paga (acima);
  `CELULAR_NATIVO.podeMostrarTela` é `false` lá.
- A tela do Android não segue a rotação no meio da transmissão: as medidas são
  as da hora em que ela começou (girar deixa a imagem com faixas pretas).
- Câmera no celular: a interface não oferece.
- Hospedar um servidor no celular: compila (é o mesmo app), mas não é um caso
  pensado para o celular.
