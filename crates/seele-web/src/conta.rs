//! A conta na página (C4; `docs/superpowers/specs/2026-12-01-conta-seele-design.md`,
//! decisões E e F).
//!
//! A página só **entra** na conta: criar é no app, porque as chaves do
//! WebCrypto da página não são exportáveis e não viram cofre nem 24 palavras.
//! Para entrar, ela precisa do que o app faz com o `seele-conta`, com o mesmo
//! resultado byte a byte: a senha vira as duas chaves (Argon2id com os
//! parâmetros fixos), o cofre abre com a chave do cofre e as listas abrem e
//! sobem cifradas com a chave que sai da identidade (decisão N).
//!
//! Tudo atrás de uma fronteira de JSON, [`operar`], com **um estado só**: a
//! chave do cofre, que o `derivar` guarda aqui para o `abrir` seguinte (o
//! cofre só chega na resposta de `POST /v1/entrar`, que pede a chave de
//! autenticação, e o Argon2id não roda duas vezes). Ela nunca vai ao
//! JavaScript, e some no `abrir`, dê ele certo ou não. O resto não tem
//! estado: a página guarda a lista (o JSON opaco de [`Lista`]) e a manda de
//! volta a cada chamada, como guarda a sessão do serviço. O acaso que os
//! selos pedem chega no pedido, do `crypto.getRandomValues`.
//!
//! | `acao` | pedido | resposta |
//! |---|---|---|
//! | `derivar` | `{senha, sal}` | `{auth}`: a chave de autenticação, para `POST /v1/entrar` |
//! | `abrir` | `{cofre, chave_publica}` | `{identidade, pkcs8, publica}` |
//! | `listas_juntar` | `{identidade, lista, resposta}` | `{lista, mudaram, ilegiveis, servidores, amigos}` |
//! | `listas_mudar` | `{identidade, lista, conteudo, agora_ms, aparelho}` | `{lista, id, servidores, amigos}` |
//! | `listas_enviar` | `{identidade, lista, acaso}` | `{pedido}`: o corpo de `POST /v1/listas` |
//! | `listas_enviado` | `{identidade, lista, enviada, resposta}` | `{lista, servidores, amigos}` |
//!
//! Todo binário vai em base64url sem padding, como no contrato da API. A
//! `lista` pode ser `null` (a primeira vez). Erro: `{"erro": código}`, com
//! `formato`, `senha-vazia`, `sem-senha` (um `abrir` sem `derivar` antes),
//! `nao-abre`, `outra-pessoa`, `versao`,
//! `acaso-curto` (com `precisa`, os bytes que faltam pedir) e
//! `acao-desconhecida`.
//!
//! **A chave da identidade sai daqui uma vez**, no `abrir`, em PKCS#8 (RFC
//! 8410): a página a importa no WebCrypto como **não exportável**, e é ela que
//! assina nos servidores e na sala pessoal enquanto a conta está aberta. Os
//! bytes crus (`identidade`) só servem às listas, e moram na memória da aba.

use seele_conta::api::{
    ChaveDeAuth, ChavePublica, Cofre, RespostaGravarListas, RespostaListas, Sal,
};
use seele_conta::cofre::{self, ErroDoCofre};
use seele_conta::listas::{ChaveDasListas, Conteudo, Lista};
use seele_conta::senha::{self, ChaveDoCofre, ErroDaSenha};
use seele_conta::Aleatorio;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};

/// O cabeçalho do PKCS#8 de uma chave privada Ed25519 (RFC 8410 §7): a
/// versão 0, o OID 1.3.101.112 e a `OCTET STRING` de 32 bytes que segue.
const CABECALHO_DO_PKCS8: [u8; 16] = [
    0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04, 0x20,
];

/// Os bytes do nonce de um selo (`seele-conta`, `cifra.rs`).
const BYTES_DO_NONCE: usize = 12;

/// O teto do acaso num pedido: um envio enorme é recusado antes de alocar.
const TETO_DO_ACASO: usize = 1 << 20;

type Binario = seele_conta::api::BinarioAte<TETO_DO_ACASO>;

thread_local! {
    /// A chave do cofre do último `derivar`, à espera do `abrir`.
    static CHAVE_DO_COFRE: std::cell::RefCell<Option<ChaveDoCofre>> =
        const { std::cell::RefCell::new(None) };
}

/// Uma ação da conta, em JSON (a tabela do módulo).
pub fn operar(texto: &str) -> Value {
    let pedido: Value = match serde_json::from_str(texto) {
        Ok(pedido) => pedido,
        Err(_) => return erro("formato"),
    };
    let resposta = match pedido.get("acao").and_then(Value::as_str) {
        Some("derivar") => derivar(&pedido),
        Some("abrir") => abrir(&pedido),
        Some("listas_juntar") => listas_juntar(&pedido),
        Some("listas_mudar") => listas_mudar(&pedido),
        Some("listas_enviar") => listas_enviar(&pedido),
        Some("listas_enviado") => listas_enviado(&pedido),
        _ => Err(erro("acao-desconhecida")),
    };
    resposta.unwrap_or_else(|e| e)
}

fn erro(codigo: &str) -> Value {
    json!({ "erro": codigo })
}

/// O campo `nome` do pedido, lido como `T`; senão, `formato`.
fn campo<T: DeserializeOwned>(pedido: &Value, nome: &str) -> Result<T, Value> {
    let valor = pedido.get(nome).cloned().unwrap_or(Value::Null);
    serde_json::from_value(valor).map_err(|_| erro("formato"))
}

fn derivar(pedido: &Value) -> Result<Value, Value> {
    let senha_dada: String = campo(pedido, "senha")?;
    let sal: Sal = campo(pedido, "sal")?;
    CHAVE_DO_COFRE.with(|c| c.borrow_mut().take());
    let chaves = senha::derivar(&senha_dada, sal.bytes()).map_err(|e| match e {
        ErroDaSenha::Vazia => erro("senha-vazia"),
        ErroDaSenha::Parametros => erro("formato"),
    })?;
    CHAVE_DO_COFRE.with(|c| *c.borrow_mut() = Some(chaves.cofre.clone()));
    Ok(json!({ "auth": ChaveDeAuth::from(chaves.auth).to_string() }))
}

fn abrir(pedido: &Value) -> Result<Value, Value> {
    let chave = CHAVE_DO_COFRE
        .with(|c| c.borrow_mut().take())
        .ok_or_else(|| erro("sem-senha"))?;
    let selado: Cofre = campo(pedido, "cofre")?;
    let conta: ChavePublica = campo(pedido, "chave_publica")?;
    let identidade =
        cofre::abrir_e_conferir(&chave, selado.bytes(), &conta).map_err(|e| match e {
            ErroDoCofre::Formato => erro("formato"),
            ErroDoCofre::Versao(_) => erro("versao"),
            ErroDoCofre::NaoAbre => erro("nao-abre"),
            ErroDoCofre::OutraPessoa => erro("outra-pessoa"),
        })?;
    let mut pkcs8 = CABECALHO_DO_PKCS8.to_vec();
    pkcs8.extend_from_slice(&identidade);
    Ok(json!({
        "identidade": ChaveDeAuth::from(identidade).to_string(),
        "pkcs8": base64url(pkcs8),
        "publica": conta.bytes().to_vec(),
    }))
}

fn base64url(bytes: Vec<u8>) -> String {
    Binario::try_from(bytes)
        .map(|b| b.to_string())
        .unwrap_or_default()
}

/// A chave das listas da identidade do pedido.
fn chave_das_listas(pedido: &Value) -> Result<ChaveDasListas, Value> {
    let identidade: ChaveDeAuth = campo(pedido, "identidade")?;
    Ok(ChaveDasListas::da_identidade(identidade.bytes()))
}

/// A lista do pedido; `null` é a lista vazia da primeira vez.
fn lista_de(pedido: &Value, nome: &str) -> Result<Lista, Value> {
    match pedido.get(nome) {
        None | Some(Value::Null) => Ok(Lista::default()),
        Some(_) => campo(pedido, nome),
    }
}

/// A lista e o que a página mostra dela: os servidores e os amigos, com o id.
fn com_a_vista(lista: &Lista, mut resposta: Value) -> Result<Value, Value> {
    let mut servidores = Vec::new();
    let mut amigos = Vec::new();
    for (id, conteudo) in lista.itens() {
        let destino = match conteudo {
            Conteudo::Servidor(_) => &mut servidores,
            Conteudo::Amigo(_) => &mut amigos,
            _ => continue,
        };
        let mut item = serde_json::to_value(conteudo).map_err(|_| erro("formato"))?;
        if let Some(objeto) = item.as_object_mut() {
            objeto.remove("tipo");
            objeto.insert("id".to_owned(), json!(id));
        }
        destino.push(item);
    }
    let lista = serde_json::to_value(lista).map_err(|_| erro("formato"))?;
    if let Some(objeto) = resposta.as_object_mut() {
        objeto.insert("lista".to_owned(), lista);
        objeto.insert("servidores".to_owned(), Value::Array(servidores));
        objeto.insert("amigos".to_owned(), Value::Array(amigos));
    }
    Ok(resposta)
}

fn listas_juntar(pedido: &Value) -> Result<Value, Value> {
    let chave = chave_das_listas(pedido)?;
    let mut lista = lista_de(pedido, "lista")?;
    let resposta: RespostaListas = campo(pedido, "resposta")?;
    let juntou = lista.juntar(&chave, &resposta);
    com_a_vista(
        &lista,
        json!({ "mudaram": juntou.mudaram, "ilegiveis": juntou.ilegiveis }),
    )
}

fn listas_mudar(pedido: &Value) -> Result<Value, Value> {
    let chave = chave_das_listas(pedido)?;
    let mut lista = lista_de(pedido, "lista")?;
    let conteudo: Conteudo = campo(pedido, "conteudo")?;
    if conteudo == Conteudo::Desconhecido {
        return Err(erro("formato"));
    }
    let agora_ms: u64 = campo(pedido, "agora_ms")?;
    let aparelho: String = campo(pedido, "aparelho")?;
    let id = lista.mudar(&chave, conteudo, agora_ms, &aparelho);
    com_a_vista(&lista, json!({ "id": id }))
}

/// O acaso que a página mandou, gasto do começo ao fim. Se acabar, enche de
/// zeros e anota: quem chamou recusa o resultado, que nunca sai.
struct AcasoDado {
    bytes: Vec<u8>,
    usado: usize,
    faltou: usize,
}

impl Aleatorio for AcasoDado {
    fn preencher(&mut self, destino: &mut [u8]) {
        for byte in destino {
            match self.bytes.get(self.usado) {
                Some(dado) => {
                    *byte = *dado;
                    self.usado += 1;
                }
                None => {
                    *byte = 0;
                    self.faltou += 1;
                }
            }
        }
    }
}

/// Zeros: só para refazer um envio que já subiu e cujos selos se jogam fora.
struct SoZeros;

impl Aleatorio for SoZeros {
    fn preencher(&mut self, destino: &mut [u8]) {
        destino.fill(0);
    }
}

fn listas_enviar(pedido: &Value) -> Result<Value, Value> {
    let chave = chave_das_listas(pedido)?;
    let lista = lista_de(pedido, "lista")?;
    let acaso: Binario = campo(pedido, "acaso")?;
    let mut acaso = AcasoDado {
        bytes: acaso.em_bytes(),
        usado: 0,
        faltou: 0,
    };
    let envio = lista
        .para_enviar(&chave, &mut acaso)
        .map_err(|_| erro("formato"))?;
    if acaso.faltou > 0 {
        let precisa = envio.pedido.itens.len() * BYTES_DO_NONCE;
        return Err(json!({ "erro": "acaso-curto", "precisa": precisa }));
    }
    Ok(json!({ "pedido": envio.pedido }))
}

/// O serviço gravou um envio. A `enviada` é a lista como estava quando o
/// envio saiu: dela se refaz o que foi enviado de cada item, e o que mudou
/// aqui no meio continua pendente.
fn listas_enviado(pedido: &Value) -> Result<Value, Value> {
    let chave = chave_das_listas(pedido)?;
    let mut lista = lista_de(pedido, "lista")?;
    let enviada = lista_de(pedido, "enviada")?;
    let resposta: RespostaGravarListas = campo(pedido, "resposta")?;
    let envio = enviada
        .para_enviar(&chave, &mut SoZeros)
        .map_err(|_| erro("formato"))?;
    lista.enviado(&envio, &resposta);
    com_a_vista(&lista, json!({}))
}

/// **Só para a bancada** (`prova`): o `POST /v1/contas` de uma conta de
/// teste, assinado pela identidade dada e com o cofre selado pela senha, como
/// o app o monta. A página de verdade não cria conta (decisão F), e o `.wasm`
/// dela sai sem esta porta.
///
/// Pedido: `{identidade, email, senha, sal, desafio, acaso}` (12 bytes de
/// acaso para o nonce do cofre). Resposta: o `PedidoCriarConta`, ou `{erro}`.
#[cfg(feature = "prova")]
pub fn criar_para_a_bancada(texto: &str) -> Value {
    use seele_conta::api::{Desafio, PedidoCriarConta};
    let feito = (|| {
        let pedido: Value = serde_json::from_str(texto).map_err(|_| erro("formato"))?;
        let identidade: ChaveDeAuth = campo(&pedido, "identidade")?;
        let email: String = campo(&pedido, "email")?;
        let senha_dada: String = campo(&pedido, "senha")?;
        let sal: Sal = campo(&pedido, "sal")?;
        let desafio: Desafio = campo(&pedido, "desafio")?;
        let acaso: Binario = campo(&pedido, "acaso")?;
        let mut acaso = AcasoDado {
            bytes: acaso.em_bytes(),
            usado: 0,
            faltou: 0,
        };
        let chaves = senha::derivar(&senha_dada, sal.bytes()).map_err(|_| erro("formato"))?;
        let selado = cofre::selar(&chaves.cofre, identidade.bytes(), &mut acaso);
        if acaso.faltou > 0 {
            return Err(json!({ "erro": "acaso-curto", "precisa": BYTES_DO_NONCE }));
        }
        let selado = Cofre::try_from(selado).map_err(|_| erro("formato"))?;
        let criar = PedidoCriarConta::assinar(
            identidade.bytes(),
            email,
            sal,
            ChaveDeAuth::from(chaves.auth),
            selado,
            desafio,
        );
        serde_json::to_value(criar).map_err(|_| erro("formato"))
    })();
    feito.unwrap_or_else(|e| e)
}
