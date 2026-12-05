#!/bin/sh
# Cria a chave de assinatura do SEELE para Android, FORA do repositório.
#
# Quem roda é o dono, uma vez, na máquina que publica. A chave assina todo .apk
# de release: perdida, o Android recusa instalar uma versão nova por cima da
# antiga (cada pessoa teria de desinstalar e perder os dados do app); vazada,
# qualquer um publica um .apk que o Android aceita como atualização. Guarde a
# pasta num cofre (o mesmo lugar da chave do Tauri em ~/.tauri) e faça cópia.
#
#   sh apps/seele-app/celular/criar-chave-android.sh
#
# Cria:
#   ~/.seele-android/seele-android.jks         a chave (PKCS12, RSA 4096, 30 anos)
#   ~/.seele-android/keystore.properties       onde ela está e o apelido (chmod 600)
#
# O Gradle (`gen/android/app/build.gradle.kts`) lê o keystore.properties desse
# lugar, ou do caminho em $SEELE_ANDROID_ASSINATURA. Sem ele, o build de release
# sai sem assinatura e o de depuração usa a chave de depuração do Android.
set -eu

PASTA="${SEELE_ANDROID_PASTA:-$HOME/.seele-android}"
CHAVE="$PASTA/seele-android.jks"
PROPRIEDADES="$PASTA/keystore.properties"
APELIDO="seele"

if [ -e "$CHAVE" ]; then
  echo "Já existe uma chave em $CHAVE. Não vou sobrescrever: apague-a à mão se for mesmo trocar." >&2
  exit 1
fi

if ! command -v keytool >/dev/null 2>&1; then
  if [ -x /opt/homebrew/opt/openjdk@17/bin/keytool ]; then
    PATH="/opt/homebrew/opt/openjdk@17/bin:$PATH"
  else
    echo "Falta o keytool (vem com o Java): brew install openjdk@17" >&2
    exit 1
  fi
fi

mkdir -p "$PASTA"
chmod 700 "$PASTA"

printf "Senha da chave (mínimo 6 caracteres, não aparece na tela): "
stty -echo; read -r SENHA; stty echo; echo
printf "Repita a senha: "
stty -echo; read -r SENHA2; stty echo; echo
if [ "$SENHA" != "$SENHA2" ] || [ "${#SENHA}" -lt 6 ]; then
  echo "As senhas não conferem, ou têm menos de 6 caracteres." >&2
  exit 1
fi

keytool -genkeypair -v \
  -keystore "$CHAVE" -storetype PKCS12 \
  -alias "$APELIDO" -keyalg RSA -keysize 4096 -validity 10950 \
  -storepass "$SENHA" -keypass "$SENHA" \
  -dname "CN=SEELE, O=DataDev, C=BR"
chmod 600 "$CHAVE"

umask 077
cat > "$PROPRIEDADES" <<PROPS
storeFile=$CHAVE
keyAlias=$APELIDO
password=$SENHA
PROPS
chmod 600 "$PROPRIEDADES"

echo
echo "Pronto. A chave está em $CHAVE e o Gradle a acha por $PROPRIEDADES."
echo "Guarde a pasta $PASTA num cofre e faça uma cópia fora deste computador."
