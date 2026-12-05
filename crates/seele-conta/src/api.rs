//! Os tipos do contrato HTTP do serviço de contas (plano «alcance e conta»,
//! «Contrato da API»; o C1 implementa, este módulo tipa) e a assinatura das
//! ações que só a chave da identidade autoriza.
//!
//! JSON sobre HTTPS, prefixo `/v1`. Todo binário vai em **base64url sem
//! padding**, com tamanho conferido na leitura: chave pública 32 bytes, sal 16,
//! autenticação 32, desafio 32, assinatura 64, cofre até 4 KiB, item cifrado
//! até 64 KiB. A imagem do cofre de imagens (desde a 2.0.2) é a exceção: vai
//! crua no corpo de `PUT /v1/imagens/{id}` e volta crua no `GET`, até
//! [`TETO_DA_IMAGEM_CIFRADA`]. A sessão vai no cabeçalho `Authorization: Bearer <sessao>`
//! ([`cabecalho_da_sessao`]). Erro: `{"erro": "<código>"}` ([`ErroDaApi`]).
//!
//! # A assinatura
//!
//! Criar a conta, trocar a senha e apagar a conta são assinados pela chave da
//! identidade sobre um desafio de uso único do serviço:
//!
//! ```text
//! corpo    = cada campo da ação, no texto exato do JSON, seguido de "\n"
//! mensagem = "SEELE-CONTA-v1\n" + ação + "\n" + desafio + "\n" + hex(sha256(corpo))
//! ```
//!
//! com o desafio no texto base64url e o hex em minúsculas. Os campos de cada
//! ação, em ordem: `criar-conta` = chave_publica, email, sal,
//! hash_auth_cliente, cofre; `trocar-senha` = chave_publica, novo_sal,
//! novo_auth, novo_cofre; `apagar-conta` = chave_publica; `elevar-sessao`
//! (desde a 2.0.3, a Administração do painel) = chave_publica. A mensagem tem bem
//! mais de 32 bytes e começa com rótulo próprio: um servidor SEELE 0.15
//! malicioso, que assina qualquer desafio de 32 bytes (ADR 0061), não obtém
//! dali uma assinatura que valha na conta (decisão J).

use std::fmt;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::de::{self, Deserializer, Visitor};
use serde::{Deserialize, Serialize, Serializer};
use sha2::{Digest, Sha256};

/// O rótulo que abre toda mensagem assinada para o serviço de contas.
pub const ROTULO: &str = "SEELE-CONTA-v1";

/// O teto do cofre no contrato.
pub const TETO_DO_COFRE: usize = 4 * 1024;
/// O teto de um item cifrado das listas no contrato.
pub const TETO_DO_ITEM: usize = 64 * 1024;
/// O teto do corpo de `PUT /v1/imagens/{id}`: a imagem de até 10 MiB e o
/// envelope do selo ([`crate::imagens`]).
pub const TETO_DA_IMAGEM_CIFRADA: usize = crate::imagens::TETO_DA_IMAGEM_CIFRADA;
/// O espaço do cofre de imagens por conta: 25 MiB (413 `cota` acima disso).
pub const COTA_DE_IMAGENS: u64 = 25 * 1024 * 1024;

/// Um binário de tamanho fixo, em base64url sem padding no JSON.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Binario<const N: usize>([u8; N]);

impl<const N: usize> Binario<N> {
    /// Os bytes.
    pub fn bytes(&self) -> &[u8; N] {
        &self.0
    }
}

impl<const N: usize> From<[u8; N]> for Binario<N> {
    fn from(bytes: [u8; N]) -> Self {
        Self(bytes)
    }
}

impl<const N: usize> fmt::Display for Binario<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&URL_SAFE_NO_PAD.encode(self.0))
    }
}

impl<const N: usize> fmt::Debug for Binario<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Binario<{N}>({self})")
    }
}

impl<const N: usize> Serialize for Binario<N> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de, const N: usize> Deserialize<'de> for Binario<N> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let bytes = deserializer.deserialize_str(Base64Ate(N))?;
        let fixo: [u8; N] = bytes
            .try_into()
            .map_err(|bytes: Vec<u8>| de::Error::invalid_length(bytes.len(), &"o tamanho exato"))?;
        Ok(Self(fixo))
    }
}

/// Um binário de tamanho variável com teto, em base64url sem padding no JSON.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct BinarioAte<const MAX: usize>(Vec<u8>);

impl<const MAX: usize> BinarioAte<MAX> {
    /// Os bytes.
    pub fn bytes(&self) -> &[u8] {
        &self.0
    }

    /// Os bytes, por valor.
    pub fn em_bytes(self) -> Vec<u8> {
        self.0
    }
}

/// Um binário acima do teto do contrato.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AcimaDoTeto {
    /// O tamanho que veio.
    pub tamanho: usize,
    /// O teto.
    pub teto: usize,
}

impl<const MAX: usize> TryFrom<Vec<u8>> for BinarioAte<MAX> {
    type Error = AcimaDoTeto;

    fn try_from(bytes: Vec<u8>) -> Result<Self, Self::Error> {
        if bytes.len() > MAX {
            Err(AcimaDoTeto {
                tamanho: bytes.len(),
                teto: MAX,
            })
        } else {
            Ok(Self(bytes))
        }
    }
}

impl<const MAX: usize> fmt::Display for BinarioAte<MAX> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&URL_SAFE_NO_PAD.encode(&self.0))
    }
}

impl<const MAX: usize> fmt::Debug for BinarioAte<MAX> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "BinarioAte<{MAX}>({} bytes)", self.0.len())
    }
}

impl<const MAX: usize> Serialize for BinarioAte<MAX> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de, const MAX: usize> Deserialize<'de> for BinarioAte<MAX> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let bytes = deserializer.deserialize_str(Base64Ate(MAX))?;
        Ok(Self(bytes))
    }
}

/// Lê base64url sem padding até `0` bytes, conferindo o tamanho do texto
/// **antes** de alocar.
struct Base64Ate(usize);

impl Visitor<'_> for Base64Ate {
    type Value = Vec<u8>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "base64url sem padding de até {} bytes", self.0)
    }

    fn visit_str<E: de::Error>(self, texto: &str) -> Result<Self::Value, E> {
        let teto_do_texto = self.0.div_ceil(3) * 4;
        if texto.len() > teto_do_texto {
            return Err(E::invalid_length(texto.len(), &self));
        }
        let bytes = URL_SAFE_NO_PAD
            .decode(texto)
            .map_err(|_| E::invalid_value(de::Unexpected::Str(texto), &self))?;
        if bytes.len() > self.0 {
            return Err(E::invalid_length(bytes.len(), &self));
        }
        Ok(bytes)
    }
}

/// A conta: a chave pública Ed25519 da identidade.
pub type ChavePublica = Binario<32>;
/// O sal da senha da conta.
pub type Sal = Binario<16>;
/// A chave de autenticação que sai da senha ([`crate::senha`]).
pub type ChaveDeAuth = Binario<32>;
/// O desafio de uso único do serviço.
pub type Desafio = Binario<32>;
/// Uma assinatura Ed25519.
pub type Assinatura = Binario<64>;
/// O cofre selado ([`crate::cofre`]).
pub type Cofre = BinarioAte<TETO_DO_COFRE>;
/// Um item cifrado das listas ([`crate::listas`]).
pub type Cifrado = BinarioAte<TETO_DO_ITEM>;

/// As ações que a chave assina.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Acao {
    /// `POST /v1/contas`.
    CriarConta,
    /// `POST /v1/senha`.
    TrocarSenha,
    /// `DELETE /v1/conta`.
    ApagarConta,
    /// `POST /v1/admin/elevar` (desde a 2.0.3): a Administração do painel
    /// pede a senha de novo e esta assinatura, sobre `[chave_publica]`.
    ElevarSessao,
}

impl Acao {
    /// O nome da ação na mensagem assinada.
    pub fn nome(self) -> &'static str {
        match self {
            Acao::CriarConta => "criar-conta",
            Acao::TrocarSenha => "trocar-senha",
            Acao::ApagarConta => "apagar-conta",
            Acao::ElevarSessao => "elevar-sessao",
        }
    }
}

/// A mensagem que a chave assina para uma ação (ver o topo do módulo).
pub fn mensagem_assinada(acao: Acao, desafio: &Desafio, campos: &[&str]) -> Vec<u8> {
    let mut corpo = Sha256::new();
    for campo in campos {
        corpo.update(campo.as_bytes());
        corpo.update(b"\n");
    }
    let resumo: String = corpo
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!("{ROTULO}\n{}\n{desafio}\n{resumo}", acao.nome()).into_bytes()
}

fn assinar(identidade: &[u8; 32], mensagem: &[u8]) -> Assinatura {
    let chave = SigningKey::from_bytes(identidade);
    Assinatura::from(chave.sign(mensagem).to_bytes())
}

/// Confere uma assinatura da conta sobre uma mensagem (forma estrita do
/// Ed25519, a mesma que o serviço deve usar).
pub fn verificar(conta: &ChavePublica, mensagem: &[u8], assinatura: &Assinatura) -> bool {
    VerifyingKey::from_bytes(conta.bytes()).is_ok_and(|chave| {
        chave
            .verify_strict(mensagem, &Signature::from_bytes(assinatura.bytes()))
            .is_ok()
    })
}

/// `POST /v1/desafio` → isto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RespostaDesafio {
    /// O desafio, de uso único, que expira em 2 minutos.
    pub desafio: Desafio,
}

/// `POST /v1/contas`: cria a conta e manda o e-mail de confirmação.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PedidoCriarConta {
    /// A conta.
    pub chave_publica: ChavePublica,
    /// O e-mail, como a pessoa digitou (o serviço não o normaliza na
    /// assinatura).
    pub email: String,
    /// O sal da senha.
    pub sal: Sal,
    /// A chave de autenticação ([`crate::senha::ChavesDaSenha::auth`]).
    pub hash_auth_cliente: ChaveDeAuth,
    /// O cofre selado.
    pub cofre: Cofre,
    /// O desafio de `POST /v1/desafio`.
    pub desafio: Desafio,
    /// A assinatura de `criar-conta`.
    pub assinatura: Assinatura,
}

impl PedidoCriarConta {
    /// Monta e assina o pedido com a chave da identidade.
    pub fn assinar(
        identidade: &[u8; 32],
        email: String,
        sal: Sal,
        hash_auth_cliente: ChaveDeAuth,
        cofre: Cofre,
        desafio: Desafio,
    ) -> Self {
        let mut pedido = Self {
            chave_publica: crate::chave_publica(identidade),
            email,
            sal,
            hash_auth_cliente,
            cofre,
            desafio,
            assinatura: Assinatura::from([0u8; 64]),
        };
        pedido.assinatura = assinar(identidade, &pedido.mensagem());
        pedido
    }

    /// A mensagem que a assinatura cobre.
    pub fn mensagem(&self) -> Vec<u8> {
        mensagem_assinada(
            Acao::CriarConta,
            &self.desafio,
            &[
                &self.chave_publica.to_string(),
                &self.email,
                &self.sal.to_string(),
                &self.hash_auth_cliente.to_string(),
                &self.cofre.to_string(),
            ],
        )
    }

    /// A assinatura vale para estes campos e esta conta?
    pub fn verificar(&self) -> bool {
        verificar(&self.chave_publica, &self.mensagem(), &self.assinatura)
    }
}

/// `POST /v1/confirmar`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PedidoConfirmar {
    /// O token do e-mail de confirmação.
    pub token: String,
}

/// `POST /v1/sal`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PedidoSal {
    /// O e-mail da conta.
    pub email: String,
}

/// `POST /v1/sal` → isto (um sal falso e estável para e-mail que não existe).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RespostaSal {
    /// O sal da senha da conta.
    pub sal: Sal,
}

/// `POST /v1/entrar` (exige e-mail confirmado: senão, 403
/// [`erros::EMAIL_NAO_CONFIRMADO`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PedidoEntrar {
    /// O e-mail da conta.
    pub email: String,
    /// A chave de autenticação.
    pub auth: ChaveDeAuth,
    /// O nome deste aparelho, como aparece na lista de aparelhos.
    pub aparelho: String,
}

/// `POST /v1/entrar` → isto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RespostaEntrar {
    /// A sessão, para o cabeçalho `Authorization`.
    pub sessao: String,
    /// A conta.
    pub chave_publica: ChavePublica,
    /// O cofre, para abrir com a chave do cofre.
    pub cofre: Cofre,
}

/// Um aparelho conectado à conta.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Aparelho {
    /// O identificador, para `DELETE /v1/aparelhos/{id}`.
    pub id: String,
    /// O nome dado em `POST /v1/entrar`.
    pub nome: String,
    /// Quando entrou, em segundos Unix.
    pub criado_em: u64,
    /// Quando foi visto por último, em segundos Unix.
    pub visto_em: u64,
}

/// `GET /v1/aparelhos` → isto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RespostaAparelhos {
    /// Os aparelhos com sessão aberta.
    pub aparelhos: Vec<Aparelho>,
}

/// `POST /v1/senha`: troca a senha, logado ou pela frase (a assinatura da
/// chave é o que autoriza).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PedidoTrocarSenha {
    /// A conta.
    pub chave_publica: ChavePublica,
    /// O sal novo.
    pub novo_sal: Sal,
    /// A chave de autenticação da senha nova.
    pub novo_auth: ChaveDeAuth,
    /// O cofre selado com a chave do cofre da senha nova.
    pub novo_cofre: Cofre,
    /// O desafio de `POST /v1/desafio`.
    pub desafio: Desafio,
    /// A assinatura de `trocar-senha`.
    pub assinatura: Assinatura,
}

impl PedidoTrocarSenha {
    /// Monta e assina o pedido com a chave da identidade.
    pub fn assinar(
        identidade: &[u8; 32],
        novo_sal: Sal,
        novo_auth: ChaveDeAuth,
        novo_cofre: Cofre,
        desafio: Desafio,
    ) -> Self {
        let mut pedido = Self {
            chave_publica: crate::chave_publica(identidade),
            novo_sal,
            novo_auth,
            novo_cofre,
            desafio,
            assinatura: Assinatura::from([0u8; 64]),
        };
        pedido.assinatura = assinar(identidade, &pedido.mensagem());
        pedido
    }

    /// A mensagem que a assinatura cobre.
    pub fn mensagem(&self) -> Vec<u8> {
        mensagem_assinada(
            Acao::TrocarSenha,
            &self.desafio,
            &[
                &self.chave_publica.to_string(),
                &self.novo_sal.to_string(),
                &self.novo_auth.to_string(),
                &self.novo_cofre.to_string(),
            ],
        )
    }

    /// A assinatura vale para estes campos e esta conta?
    pub fn verificar(&self) -> bool {
        verificar(&self.chave_publica, &self.mensagem(), &self.assinatura)
    }
}

/// `DELETE /v1/conta`: apaga tudo da conta no serviço.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PedidoApagarConta {
    /// A conta.
    pub chave_publica: ChavePublica,
    /// O desafio de `POST /v1/desafio`.
    pub desafio: Desafio,
    /// A assinatura de `apagar-conta`.
    pub assinatura: Assinatura,
}

impl PedidoApagarConta {
    /// Monta e assina o pedido com a chave da identidade.
    pub fn assinar(identidade: &[u8; 32], desafio: Desafio) -> Self {
        let mut pedido = Self {
            chave_publica: crate::chave_publica(identidade),
            desafio,
            assinatura: Assinatura::from([0u8; 64]),
        };
        pedido.assinatura = assinar(identidade, &pedido.mensagem());
        pedido
    }

    /// A mensagem que a assinatura cobre.
    pub fn mensagem(&self) -> Vec<u8> {
        mensagem_assinada(
            Acao::ApagarConta,
            &self.desafio,
            &[&self.chave_publica.to_string()],
        )
    }

    /// A assinatura vale para esta conta?
    pub fn verificar(&self) -> bool {
        verificar(&self.chave_publica, &self.mensagem(), &self.assinatura)
    }
}

/// Um item das listas como o serviço o guarda.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemDaLista {
    /// O id opaco ([`crate::listas::ChaveDasListas::id_do_item`]).
    pub id: String,
    /// A versão que o serviço atribuiu (o contador da conta).
    pub versao: u64,
    /// A marca de apagado.
    pub apagado: bool,
    /// O item cifrado.
    pub cifrado: Cifrado,
}

/// `GET /v1/listas?desde={versao}` → isto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RespostaListas {
    /// Os itens mudados depois de `desde`.
    pub itens: Vec<ItemDaLista>,
    /// A versão da conta agora: o próximo `desde`.
    pub versao: u64,
}

/// `GET /v1/eventos` (sessão, desde a 2.0.7) → isto: as marcas da conta
/// agora. A espera longa responde quando alguma difere da que o aparelho
/// mandou, ou depois de 25 s com as mesmas (`docs/implantar-contas.md`, «A
/// espera longa da conta»).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarcasDaConta {
    /// A versão das listas (a do [`RespostaListas::versao`]).
    pub listas: u64,
    /// O resumo dos servidores da conta na VPS (lista, estado, código e
    /// aparência real), em hex.
    pub aparencia: String,
    /// O resumo do plano e da marca beta, em hex.
    pub conta: String,
    /// A marca global dos efeitos Premium dos donos.
    pub efeitos: u64,
}

impl MarcasDaConta {
    /// O caminho da espera a partir destas marcas.
    pub fn caminho(&self) -> String {
        format!(
            "{}?listas={}&aparencia={}&conta={}&efeitos={}",
            rotas::EVENTOS,
            self.listas,
            self.aparencia,
            self.conta,
            self.efeitos
        )
    }
}

/// Um item enviado em `POST /v1/listas` (a versão quem dá é o serviço).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemParaGravar {
    /// O id opaco.
    pub id: String,
    /// A marca de apagado.
    pub apagado: bool,
    /// O item cifrado.
    pub cifrado: Cifrado,
}

/// `POST /v1/listas` (sessão).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PedidoGravarListas {
    /// Os itens mudados neste aparelho.
    pub itens: Vec<ItemParaGravar>,
}

/// A versão que o serviço deu a um item gravado.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersaoDoItem {
    /// O id do item.
    pub id: String,
    /// A versão dada.
    pub versao: u64,
}

/// `POST /v1/listas` → isto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RespostaGravarListas {
    /// A versão da conta depois da gravação.
    pub versao: u64,
    /// A versão de cada item gravado.
    pub itens: Vec<VersaoDoItem>,
}

/// O corpo de toda resposta de erro.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErroDaApi {
    /// O código do erro ([`erros`]).
    pub erro: String,
}

impl ErroDaApi {
    /// É este código?
    pub fn e(&self, codigo: &str) -> bool {
        self.erro == codigo
    }
}

/// Os códigos de erro do serviço que o cliente trata pelo nome.
pub mod erros {
    /// `POST /v1/entrar` antes de confirmar o e-mail (HTTP 403).
    pub const EMAIL_NAO_CONFIRMADO: &str = "email_nao_confirmado";
    /// A conta passou do espaço das listas ou do cofre de imagens (HTTP 413).
    pub const COTA: &str = "cota";
}

/// O cabeçalho da sessão: `Authorization: Bearer <sessao>`.
pub fn cabecalho_da_sessao(sessao: &str) -> (&'static str, String) {
    ("Authorization", format!("Bearer {sessao}"))
}

/// Os caminhos do contrato.
pub mod rotas {
    /// `POST`: um desafio novo.
    pub const DESAFIO: &str = "/v1/desafio";
    /// `POST`: cria a conta.
    pub const CONTAS: &str = "/v1/contas";
    /// `POST`: confirma o e-mail.
    pub const CONFIRMAR: &str = "/v1/confirmar";
    /// `POST`: o sal de um e-mail.
    pub const SAL: &str = "/v1/sal";
    /// `POST`: entra.
    pub const ENTRAR: &str = "/v1/entrar";
    /// `POST` (sessão): sai.
    pub const SAIR: &str = "/v1/sair";
    /// `GET` (sessão): os aparelhos.
    pub const APARELHOS: &str = "/v1/aparelhos";
    /// `POST`: troca a senha.
    pub const SENHA: &str = "/v1/senha";
    /// `GET` e `POST` (sessão): as listas.
    pub const LISTAS: &str = "/v1/listas";
    /// `GET` (sessão): a espera longa da conta ([`super::MarcasDaConta`]).
    pub const EVENTOS: &str = "/v1/eventos";
    /// `GET` (sessão): exporta os dados da conta.
    pub const EXPORTAR: &str = "/v1/exportar";
    /// `DELETE`: apaga a conta.
    pub const CONTA: &str = "/v1/conta";
    /// O cofre de imagens (sessão): `PUT`, `GET` e `DELETE` em
    /// [`imagem`]`(id)`.
    pub const IMAGENS: &str = "/v1/imagens";

    /// `PUT` (sessão, corpo binário = a imagem cifrada), `GET` (devolve o
    /// cifrado) e `DELETE` (sessão): uma imagem do cofre.
    pub fn imagem(id: &str) -> String {
        format!("{IMAGENS}/{id}")
    }

    /// `DELETE` (sessão): encerra um aparelho.
    pub fn aparelho(id: &str) -> String {
        format!("{APARELHOS}/{id}")
    }

    /// `GET` (sessão): as listas mudadas depois de `versao`.
    pub fn listas_desde(versao: u64) -> String {
        format!("{LISTAS}?desde={versao}")
    }
}
