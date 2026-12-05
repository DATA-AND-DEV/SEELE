#!/bin/zsh
# Cria, uma vez, o certificado «SEELE Assinatura» no chaveiro de login desta
# máquina, para o pacote do macOS sair com uma assinatura que não muda de uma
# versão para a outra. Sem custo, sem conta da Apple.
#
#   zsh ~/SEELE/SEELE-RELEASES/certificado/criar-certificado-seele.zsh
#
# # Por quê
#
# O macOS guarda a permissão de gravar a tela junto da assinatura do app. O
# SEELE saía com assinatura ad-hoc, que é o hash do próprio código: cada versão
# tinha outro, e depois de atualizar a permissão aparecia ligada nos Ajustes e
# não valia. Assinado com este certificado, o macOS guarda a permissão pelo
# identificador do app mais o certificado, que são os mesmos em todas as
# versões: permitida uma vez, ela atravessa as atualizações.
#
# # O que este script faz, e o que não faz
#
# - Cria um par de chaves RSA e um certificado autoassinado de assinatura de
#   código, válido por 20 anos, com o nome «SEELE Assinatura».
# - Importa os dois no chaveiro de login **com a chave privada marcada como não
#   exportável** (`security import -x`): ela não sai do chaveiro, nem por este
#   script, nem pelo Acesso às Chaves. Os arquivos provisórios da criação ficam
#   numa pasta só sua (700) e são apagados ao sair, por onde sair.
# - Deixa o `codesign` usar a chave sem perguntar a cada build (pede a senha do
#   chaveiro de login uma vez, no terminal).
# - Marca o certificado como confiável **só para assinatura de código**, nas
#   suas configurações de confiança (o macOS pede a sua senha numa janela).
# - Assina uma cópia de um programa do sistema numa pasta provisória, para
#   provar que a identidade funciona, e mostra o requisito que o macOS vai
#   guardar.
#
# Não envia nada a lugar nenhum, não mexe em nenhum outro certificado, e não
# vale para o Gatekeeper (só a notarização paga vale): a primeira abertura de
# um SEELE baixado continua pelo «Abrir mesmo assim», como antes.
#
# Rodar de novo não cria outro: se o certificado já existe, o script só confere
# e mostra o que há. Se um dia a chave se perder (outro Mac sem migrar o
# chaveiro), rode de novo: sai um certificado novo, e quem usa o Mac permite a
# gravação de tela mais uma vez.

emulate -L zsh
setopt err_exit no_unset pipe_fail

readonly NOME="SEELE Assinatura"
# O chaveiro de login. `SEELE_CHAVEIRO` existe só para testar este script num
# chaveiro de mentira, sem tocar no de verdade; no uso normal, não ponha nada.
readonly CHAVEIRO="${SEELE_CHAVEIRO:-$HOME/Library/Keychains/login.keychain-db}"
readonly DIAS=7300
readonly OPENSSL=/usr/bin/openssl

morrer() {
  print -u2 -- ""
  for linha in "$@"; do print -u2 -- "$linha"; done
  exit 1
}
passo() { print -- "→ $1"; }
negrito() { if [[ -t 1 ]]; then print -- $'\e[1m'"$1"$'\e[0m'; else print -- "$1"; fi }

[[ "$(uname -s)" == Darwin ]] || morrer "Este script é só para o macOS."
[[ -x $OPENSSL ]] || morrer "Não achei $OPENSSL (o do sistema)."
[[ -f $CHAVEIRO ]] || morrer "Não achei o chaveiro de login em $CHAVEIRO."

# A identidade (certificado + chave) neste chaveiro, pelo nome entre aspas, ou
# nada. **Nunca falha**: com `err_exit` e `pipe_fail`, o `grep` que não acha
# (o caso da primeira vez) encerraria o script calado no `linha=$(identidade)`.
identidade() { security find-identity -p codesigning "$CHAVEIRO" 2>/dev/null | grep -F "\"$NOME\"" | head -n 1 || true }
confiavel() { security find-identity -v -p codesigning "$CHAVEIRO" 2>/dev/null | grep -qF "\"$NOME\"" }

PASTA=$(mktemp -d "${TMPDIR:-/tmp}/seele-certificado.XXXXXX")
chmod 700 "$PASTA"
trap 'rm -rf -- "${PASTA:?}"' EXIT INT TERM
umask 077

# Marca como confiável para assinatura de código, nas configurações do usuário.
# O macOS abre uma janela pedindo a senha. Recusar não impede de assinar (o
# `codesign` assina também sem a marca); só deixa a identidade fora da lista
# das «válidas».
marcar_confianca() {
  security find-certificate -c "$NOME" -p "$CHAVEIRO" > "$PASTA/certificado.pem"
  passo "marcando «$NOME» como confiável para assinatura de código (o macOS vai pedir a sua senha)"
  if ! security add-trusted-cert -r trustRoot -p codeSign -k "$CHAVEIRO" "$PASTA/certificado.pem"; then
    print -u2 -- "!  A confiança não foi marcada. Dá para assinar assim mesmo; rode de novo para tentar."
  fi
}

# Assina uma cópia de um programa do sistema e mostra o requisito designado.
provar() {
  cp /bin/echo "$PASTA/prova"
  passo "assinando uma cópia de teste (se o macOS perguntar pelo chaveiro, escolha «Sempre Permitir»)"
  codesign --force --sign "$NOME" --identifier tech.datadev.seele "$PASTA/prova"
  local requisito
  requisito=$(codesign -d -r- "$PASTA/prova" 2>/dev/null | sed -n 's/^#* *designated => //p')
  passo "o requisito que o macOS vai guardar: $requisito"
  # `leaf` ou `root`, conforme o `codesign` monta a cadeia: num certificado
  # autoassinado as duas são o hash do mesmo certificado.
  [[ $requisito == *'certificate leaf = H"'* || $requisito == *'certificate root = H"'* ]] ||
    morrer "A assinatura de teste não saiu com o certificado: $requisito"
}

linha=$(identidade)
if [[ -n $linha ]]; then
  negrito "O certificado «$NOME» já existe neste chaveiro. Nada foi criado."
  passo "impressão (SHA-1): $(print -- "$linha" | awk '{print $2}')"
  confiavel || marcar_confianca
  provar
  passo "pronto: o empacotamento do macOS usa «$NOME» sozinho."
  exit 0
fi

if security find-certificate -c "$NOME" "$CHAVEIRO" >/dev/null 2>&1; then
  morrer "Há um certificado «$NOME» no chaveiro de login sem a chave privada junto." \
    "Não mexo nele sozinho. Abra o Acesso às Chaves, apague esse certificado, e rode de novo."
fi

passo "criando o par de chaves e o certificado autoassinado «$NOME» (20 anos)"
cat > "$PASTA/certificado.cnf" <<FIM
[req]
distinguished_name = dn
prompt = no
x509_extensions = ext
[dn]
CN = $NOME
O = SEELE
[ext]
basicConstraints = critical, CA:false
keyUsage = critical, digitalSignature
extendedKeyUsage = critical, codeSigning
subjectKeyIdentifier = hash
FIM
$OPENSSL req -new -x509 -newkey rsa:3072 -nodes -sha256 -days $DIAS \
  -config "$PASTA/certificado.cnf" -keyout "$PASTA/chave.pem" -out "$PASTA/certificado.pem" 2>/dev/null

# O pacote só existe para o `security import` levar chave e certificado juntos;
# a senha dele é aleatória, vive só neste processo, e o pacote é apagado logo
# depois da importação.
SEELE_SENHA_DO_PACOTE=$($OPENSSL rand -hex 24)
export SEELE_SENHA_DO_PACOTE
$OPENSSL pkcs12 -export -name "$NOME" -inkey "$PASTA/chave.pem" -in "$PASTA/certificado.pem" \
  -passout env:SEELE_SENHA_DO_PACOTE -out "$PASTA/identidade.p12"
rm -f -- "$PASTA/chave.pem"

passo "importando no chaveiro de login, com a chave privada não exportável"
security import "$PASTA/identidade.p12" -k "$CHAVEIRO" -P "$SEELE_SENHA_DO_PACOTE" \
  -T /usr/bin/codesign -x >/dev/null
rm -f -- "$PASTA/identidade.p12"
unset SEELE_SENHA_DO_PACOTE

# Sem isto, cada build abre a janela «codesign quer usar a chave…». O macOS
# pede aqui a senha do chaveiro de login (a mesma do seu usuário), no terminal.
passo "deixando o codesign usar a chave sem perguntar a cada build (digite a senha do seu usuário)"
if ! security set-key-partition-list -S apple-tool:,apple:,codesign: -s -l "$NOME" "$CHAVEIRO" >/dev/null; then
  print -u2 -- "!  Não deu. No primeiro build o macOS vai perguntar; escolha «Sempre Permitir»."
fi

marcar_confianca

linha=$(identidade)
[[ -n $linha ]] || morrer "O certificado foi importado e a identidade não aparece. Confira no Acesso às Chaves."
passo "impressão (SHA-1): $(print -- "$linha" | awk '{print $2}')"
provar

print -- ""
negrito "Pronto. O certificado «$NOME» está no seu chaveiro de login, e só nele."
print -- "Na próxima publicação, o empacotamento do macOS assina com ele sozinho"
print -- "(empacotar/macos.sh e empacotar/publicar.sh). Depois de instalar essa versão,"
print -- "permita a gravação de tela uma última vez (o SEELE oferece «Refazer a permissão»"
print -- "ao abrir); nas atualizações seguintes ela continua valendo."
