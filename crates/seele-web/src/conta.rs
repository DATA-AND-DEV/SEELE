//! A conta na página (C4; `docs/superpowers/specs/2026-12-01-conta-seele-design.md`,
//! decisões E e F, com o acréscimo de 03/12/2026).
//!
//! A página **entra** na conta e, desde 03/12/2026, também a **cria**. As
//! chaves que a página já tinha são do WebCrypto e não exportáveis, então não
//! viram cofre nem 24 palavras: criar pelo navegador gera uma **identidade
//! nova** aqui dentro, do acaso do `crypto.getRandomValues`, e dela sai tudo o
//! que o app faria com a dele, pelo mesmo `seele-conta` e na mesma ordem
//! (`seele_core::conta::Conta::criar`): o sal, o Argon2id com os parâmetros
//! fixos, o cofre e a assinatura do desafio. Para a mesma identidade, senha,
//! sal, nonce e desafio, o `POST /v1/contas` daqui é o do app byte a byte
//! (`tests/conta.rs`, e o mesmo vetor dentro do `.wasm` em
//! `xtask/web/conta.mjs`).
//!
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
//! volta a cada chamada, como guarda a sessão do serviço. O acaso que a
//! identidade nova, o sal e os selos pedem chega no pedido, do
//! `crypto.getRandomValues`.
//!
//! | `acao` | pedido | resposta |
//! |---|---|---|
//! | `derivar` | `{senha, sal}` | `{auth}`: a chave de autenticação, para `POST /v1/entrar` |
//! | `abrir` | `{cofre, chave_publica}` | `{identidade, pkcs8, publica}` |
//! | `gerar` | `{acaso, quantas?}` (32 bytes da identidade + 64 do sorteio; 3 posições sem `quantas`) | `{identidade, blocos, posicoes}` |
//! | `conferir` | `{identidade, respostas}` (`[[posição, palavra], …]`) | `{confere}` |
//! | `criar` | `{identidade, email, senha, desafio, acaso}` (16 do sal + 12 do nonce) | `{pedido, pkcs8, publica}` |
//! | `ler_frase` | `{frase}` (o texto como a pessoa digitou ou colou) | `{identidade, publica}` |
//! | `listas_juntar` | `{identidade, lista, resposta}` | `{lista, mudaram, ilegiveis, servidores, amigos}` |
//! | `listas_mudar` | `{identidade, lista, conteudo, agora_ms, aparelho}` | `{lista, id, servidores, amigos}` |
//! | `listas_enviar` | `{identidade, lista, acaso}` | `{pedido}`: o corpo de `POST /v1/listas` |
//! | `listas_enviado` | `{identidade, lista, enviada, resposta}` | `{lista, servidores, amigos}` |
//!
//! Todo binário vai em base64url sem padding, como no contrato da API, menos
//! a `publica` do `abrir` e do `criar`, que é a lista dos 32 bytes (`[n, …]`)
//! para o `importKey("raw", …)` do WebCrypto; a `publica` do `ler_frase` é
//! base64url, a forma de `chave_publica` no `POST /v1/senha`. A
//! `lista` pode ser `null` (a primeira vez). Erro: `{"erro": código}`, com
//! `formato`, `senha-vazia`, `sem-senha` (um `abrir` sem `derivar` antes),
//! `nao-abre`, `outra-pessoa`, `versao`,
//! `acaso-curto` (com `precisa`, os bytes que faltam pedir),
//! `frase-quantidade` (com `achadas`, quantas palavras vieram),
//! `frase-palavras` (com `erradas`, `[{posicao, palavra, sugestao}]`: posição
//! de 1 a 24, a palavra já sem acento e em minúsculas, e a da lista mais
//! próxima ou `null`), `frase-checagem` (todas na lista, mas alguma trocada
//! ou fora de ordem) e `acao-desconhecida`.
//!
//! **«Esqueci a senha»** (o `POST /v1/senha` sem sessão, decisão B): o
//! `ler_frase` dá a identidade das 24 palavras; o `criar` dela, com a senha
//! nova, dá o sal, a autenticação, o cofre e o PKCS#8; e a página assina
//! `trocar-senha` com a chave importada, como o painel já faz ao trocar a
//! senha de quem está logado.
//!
//! **A chave da identidade sai daqui em PKCS#8** (RFC 8410), no `abrir` e no
//! `criar`: a página a importa no WebCrypto como **não exportável**, e é ela
//! que assina nos servidores e na sala pessoal enquanto a conta está aberta.
//! Os bytes crus (`identidade`) servem às listas e, ao criar, às 24 palavras
//! e ao cofre, e moram na memória da aba.

use seele_conta::api::{
    ChaveDeAuth, ChavePublica, Cofre, Desafio, PedidoCriarConta, RespostaGravarListas,
    RespostaListas, Sal,
};
use seele_conta::cofre::{self, ErroDoCofre};
use seele_conta::frase::{self, ErroDaFrase, Frase};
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

/// Os bytes do acaso de `criar`: o sal, depois o nonce do cofre, na ordem em
/// que o app os tira (`seele_core::conta::Conta::criar`).
const ACASO_DE_CRIAR: usize = senha::TAMANHO_DO_SAL + BYTES_DO_NONCE;

/// Os bytes do acaso de `gerar` além da identidade: o sorteio das posições
/// rejeita um byte de vez em quando, e 64 sobram para as quatro.
const ACASO_DO_SORTEIO: usize = 64;

/// Quantas palavras a confirmação pede quando o pedido não diz: as três da
/// página de criar do get.seele.sh. O app pede quatro
/// (`seele_core::conta::PALAVRAS_PARA_CONFIRMAR`), e quem chama pode pedir
/// outro número em `quantas` (de 1 a 24).
pub const PALAVRAS_PARA_CONFIRMAR: usize = 3;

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
        Some("gerar") => gerar(&pedido),
        Some("conferir") => conferir(&pedido),
        Some("criar") => criar(&pedido),
        Some("ler_frase") => ler_frase(&pedido),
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
    Ok(json!({
        "identidade": ChaveDeAuth::from(identidade).to_string(),
        "pkcs8": pkcs8(&identidade),
        "publica": conta.bytes().to_vec(),
    }))
}

/// A chave da identidade em PKCS#8 (RFC 8410), em base64url, para o WebCrypto.
fn pkcs8(identidade: &[u8; 32]) -> String {
    let mut pkcs8 = CABECALHO_DO_PKCS8.to_vec();
    pkcs8.extend_from_slice(identidade);
    base64url(pkcs8)
}

/// Uma identidade nova para criar a conta pelo navegador (decisão F, com o
/// acréscimo de 03/12/2026): os 32 primeiros bytes do acaso **são** a chave,
/// como os 32 bytes do `rand` são a `identity.key` do app. Do resto saem as
/// posições que a confirmação pede. Nada vai ao serviço aqui: a conta só se
/// cria depois de a pessoa conferir as palavras.
fn gerar(pedido: &Value) -> Result<Value, Value> {
    let acaso: Binario = campo(pedido, "acaso")?;
    let bytes = acaso.em_bytes();
    let precisa = 32 + ACASO_DO_SORTEIO;
    let (Some(chave), Some(resto)) = (bytes.get(..32), bytes.get(32..)) else {
        return Err(json!({ "erro": "acaso-curto", "precisa": precisa }));
    };
    let mut identidade = [0u8; 32];
    identidade.copy_from_slice(chave);
    let mut sorteio = AcasoDado {
        bytes: resto.to_vec(),
        usado: 0,
        faltou: 0,
    };
    let quantas = match pedido.get("quantas") {
        None | Some(Value::Null) => PALAVRAS_PARA_CONFIRMAR,
        Some(_) => campo::<usize>(pedido, "quantas")?,
    };
    if !(1..=frase::PALAVRAS_NA_FRASE).contains(&quantas) {
        return Err(erro("formato"));
    }
    let posicoes = frase::sortear_posicoes(&mut sorteio, quantas);
    if sorteio.faltou > 0 {
        return Err(json!({ "erro": "acaso-curto", "precisa": precisa }));
    }
    let blocos = Frase::da_chave(&identidade).blocos();
    Ok(json!({
        "identidade": ChaveDeAuth::from(identidade).to_string(),
        "blocos": blocos,
        "posicoes": posicoes,
    }))
}

/// Confere as palavras que a pessoa digitou nas posições sorteadas, como o
/// `conta_conferir_frase` do app (maiúsculas e acentos não importam).
fn conferir(pedido: &Value) -> Result<Value, Value> {
    let identidade: ChaveDeAuth = campo(pedido, "identidade")?;
    let respostas: Vec<(usize, String)> = campo(pedido, "respostas")?;
    let confere = Frase::da_chave(identidade.bytes()).conferir(&respostas);
    Ok(json!({ "confere": confere }))
}

/// A identidade que as 24 palavras escrevem, lidas como o app as lê
/// (`seele_core::conta`, ao entrar pela frase): maiúsculas, acentos, números
/// dos blocos, pontuação e quebras de linha não importam.
fn ler_frase(pedido: &Value) -> Result<Value, Value> {
    let texto: String = campo(pedido, "frase")?;
    let identidade = frase::ler(&texto).map_err(|e| match e {
        ErroDaFrase::Quantidade { achadas } => {
            json!({ "erro": "frase-quantidade", "achadas": achadas })
        }
        ErroDaFrase::Palavras(erradas) => {
            let erradas: Vec<Value> = erradas
                .into_iter()
                .map(|e| json!({ "posicao": e.posicao, "palavra": e.palavra, "sugestao": e.sugestao }))
                .collect();
            json!({ "erro": "frase-palavras", "erradas": erradas })
        }
        ErroDaFrase::Checagem => erro("frase-checagem"),
    })?;
    Ok(json!({
        "identidade": ChaveDeAuth::from(identidade).to_string(),
        "publica": seele_conta::chave_publica(&identidade).to_string(),
    }))
}

/// O `POST /v1/contas` da identidade dada, como o app o monta
/// (`seele_core::conta::Conta::criar`): o sal novo, a senha derivada, o cofre
/// selado e a assinatura de `criar-conta` sobre o desafio. O acaso traz o sal
/// e o nonce, nessa ordem.
fn criar(pedido: &Value) -> Result<Value, Value> {
    let identidade: ChaveDeAuth = campo(pedido, "identidade")?;
    let email: String = campo(pedido, "email")?;
    let senha_dada: String = campo(pedido, "senha")?;
    let desafio: Desafio = campo(pedido, "desafio")?;
    let acaso: Binario = campo(pedido, "acaso")?;
    let mut acaso = AcasoDado {
        bytes: acaso.em_bytes(),
        usado: 0,
        faltou: 0,
    };
    let sal = senha::novo_sal(&mut acaso);
    let criar = pedido_de_criar(
        identidade.bytes(),
        email.trim().to_owned(),
        &senha_dada,
        sal,
        desafio,
        &mut acaso,
    )?;
    if acaso.faltou > 0 {
        return Err(json!({ "erro": "acaso-curto", "precisa": ACASO_DE_CRIAR }));
    }
    let publica = criar.chave_publica.bytes().to_vec();
    let criar = serde_json::to_value(criar).map_err(|_| erro("formato"))?;
    Ok(json!({
        "pedido": criar,
        "pkcs8": pkcs8(identidade.bytes()),
        "publica": publica,
    }))
}

/// Deriva a senha, sela o cofre (o nonce sai de `acaso`) e assina o pedido.
fn pedido_de_criar(
    identidade: &[u8; 32],
    email: String,
    senha_dada: &str,
    sal: [u8; senha::TAMANHO_DO_SAL],
    desafio: Desafio,
    acaso: &mut AcasoDado,
) -> Result<PedidoCriarConta, Value> {
    let chaves = senha::derivar(senha_dada, &sal).map_err(|e| match e {
        ErroDaSenha::Vazia => erro("senha-vazia"),
        ErroDaSenha::Parametros => erro("formato"),
    })?;
    let selado = cofre::selar(&chaves.cofre, identidade, acaso);
    let selado = Cofre::try_from(selado).map_err(|_| erro("formato"))?;
    Ok(PedidoCriarConta::assinar(
        identidade,
        email,
        Sal::from(sal),
        ChaveDeAuth::from(chaves.auth),
        selado,
        desafio,
    ))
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
/// teste com a identidade **e o sal** dados (o `criar` de verdade tira o sal
/// do acaso). O `.wasm` da página sai sem esta porta.
///
/// Pedido: `{identidade, email, senha, sal, desafio, acaso}` (12 bytes de
/// acaso para o nonce do cofre). Resposta: o `PedidoCriarConta`, ou `{erro}`.
#[cfg(feature = "prova")]
pub fn criar_para_a_bancada(texto: &str) -> Value {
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
        let criar = pedido_de_criar(
            identidade.bytes(),
            email,
            &senha_dada,
            *sal.bytes(),
            desafio,
            &mut acaso,
        )
        .map_err(|_| erro("formato"))?;
        if acaso.faltou > 0 {
            return Err(json!({ "erro": "acaso-curto", "precisa": BYTES_DO_NONCE }));
        }
        serde_json::to_value(criar).map_err(|_| erro("formato"))
    })();
    feito.unwrap_or_else(|e| e)
}
