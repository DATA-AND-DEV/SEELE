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
//! | `listas_juntar` | `{identidade, lista, resposta}` | `{lista, mudaram, ilegiveis, servidores, amigos, perfil}` |
//! | `listas_mudar` | `{identidade, lista, conteudo, agora_ms, aparelho}` | `{lista, id, servidores, amigos, perfil}` |
//! | `listas_enviar` | `{identidade, lista, acaso}` | `{pedido}`: o corpo de `POST /v1/listas` |
//! | `listas_enviado` | `{identidade, lista, enviada, resposta}` | `{lista, servidores, amigos, perfil}` |
//! | `imagem_selar` | `{identidade, bytes, tipo, acaso}` (12 bytes do nonce) | `{cifrado, sha256}`: o corpo de `PUT /v1/imagens/{id}` |
//! | `imagem_abrir` | `{identidade, cifrado}` (a resposta de `GET /v1/imagens/{id}`) | `{bytes, tipo, sha256}` |
//! | `perfil_validar` | `{perfil}` | `{perfil}` normalizado, ou `{erro: "perfil-invalido", campo, motivo}` |
//!
//! **O perfil inteiro** (desde a 2.0.2; `seele_conta::listas::PerfilCompleto`):
//! `{revisao, nome_exibido, pronomes, status, bio, cor, efeito, foto, capa}`,
//! cada imagem `{id, tipo, bytes, sha256}` ou `null`. O `perfil` das respostas
//! das listas é o que a página mostra: o `perfil_completo` da lista ou, sem
//! ele, um feito do nome do `perfil` antigo (revisão 0, sem imagens), ou
//! `null`. O `listas_mudar` aceita o conteúdo `{tipo: "perfil_completo", …}`:
//! ele passa pela mesma regra do `perfil_validar` e a revisão é contada aqui
//! (a do perfil da lista mais um; o mesmo conteúdo não muda nada). A página
//! grava também o `perfil` antigo só com o nome (`{tipo: "perfil", nome}`),
//! para o app 2.0.1. Para trocar a foto: `imagem_selar`, um id de 32 bytes do
//! `crypto.getRandomValues` em base64url, `PUT /v1/imagens/{id}`, o
//! `listas_mudar` com o perfil apontando para ele, o envio, e só então o
//! `DELETE` da imagem velha. Ao ler: `GET` de cada imagem cujo `sha256` a
//! página ainda não tem, `imagem_abrir`, e o `sha256` aberto tem de ser o do
//! perfil (senão, a imagem não é a dele e fica de fora).
//!
//! **O Cloudflare da pessoa não entra na página** (desde a 2.0.6;
//! `seele_conta::listas::Cloudflare`). A conta leva a chave do relay e o app
//! do SFU entre as máquinas do app, e a página não usa nenhum dos dois: no
//! navegador não há relay da pessoa (REDE é recusada pela ponte), e na nuvem
//! quem fala com a Cloudflare em nome da página é quem hospeda. Entregar a
//! credencial ao navegador seria alargar a exposição (a lista que a página
//! guarda vive no JavaScript) sem nenhum uso. Por isso o `listas_juntar`
//! deixa de fora o item do Cloudflare **antes de abrir** (o id dele se sabe
//! sem abrir nada, `ChaveDasListas::id_da_cloudflare`): o segredo não chega a
//! existir em claro nem na memória do `.wasm`. E o `listas_mudar` recusa o
//! `{tipo: "cloudflare"}`: a página não grava, nem por cima, o que não lê.
//!
//! A regra do `perfil_validar` é a do servidor (`seele_proto::perfil::validar`):
//! os textos medidos em code points e aparados, sem controles, a cor
//! `#rrggbb` (devolvida em minúsculas), o efeito um dos nomes de
//! `seele_proto::perfil::Efeito` (`Nenhum`, `Aurora`, `Brilho`, `Pulso` e,
//! desde a 2.0.3, `Prisma`, a moldura da turma beta: como no servidor, que
//! guarda e repassa o que a pessoa escolheu, aqui não se confere o selo; quem
//! vê só desenha a Prisma com o selo da turma, e a página só a oferece a quem
//! o tem); cada imagem com um id do cofre, o tipo um de
//! `image/png`, `image/jpeg`, `image/gif`, `image/webp`, de 1 byte a 10 MiB, e
//! o `sha256` em 64 hexadecimais (devolvido em minúsculas). O `campo` do erro é
//! o primeiro que não passou (`nome_exibido`, `pronomes`, `status`, `bio`,
//! `cor`, `efeito`, `foto`, `capa`) e o `motivo` é `longo`, `controle` ou
//! `formato`.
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
use seele_conta::imagens::{self, ChaveDasImagens, ErroDaImagem};
use seele_conta::listas::{ChaveDasListas, Conteudo, Imagem, Lista, PerfilCompleto};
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
        Some("imagem_selar") => imagem_selar(&pedido),
        Some("imagem_abrir") => imagem_abrir(&pedido),
        Some("perfil_validar") => perfil_validar(&pedido),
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
    let perfil = serde_json::to_value(perfil_da_lista(lista)).map_err(|_| erro("formato"))?;
    let lista = serde_json::to_value(lista).map_err(|_| erro("formato"))?;
    if let Some(objeto) = resposta.as_object_mut() {
        objeto.insert("lista".to_owned(), lista);
        objeto.insert("servidores".to_owned(), Value::Array(servidores));
        objeto.insert("amigos".to_owned(), Value::Array(amigos));
        objeto.insert("perfil".to_owned(), perfil);
    }
    Ok(resposta)
}

/// O perfil que a página mostra: o inteiro, ou um feito do nome do antigo
/// (o de quem só tem o app 2.0.1), ou nenhum.
fn perfil_da_lista(lista: &Lista) -> Option<PerfilCompleto> {
    let mut antigo = None;
    for (_, conteudo) in lista.itens() {
        match conteudo {
            Conteudo::PerfilCompleto(perfil) => return Some(perfil.clone()),
            Conteudo::Perfil(perfil) => antigo = perfil.nome.clone(),
            _ => {}
        }
    }
    antigo.map(|nome| PerfilCompleto {
        revisao: 0,
        nome_exibido: nome,
        pronomes: String::new(),
        status: String::new(),
        bio: String::new(),
        cor: seele_proto::perfil::cor_em_texto(seele_proto::perfil::COR_PADRAO),
        efeito: "Nenhum".to_owned(),
        foto: None,
        capa: None,
    })
}

/// Um efeito que o servidor guarda: um nome de `seele_proto::perfil::Efeito`,
/// lido pelo próprio enum, para a Prisma (2.0.3) e os que vierem não ficarem
/// de fora daqui como ficaram até a 2.0.3.
fn efeito_conhecido(efeito: &str) -> bool {
    serde_json::from_value::<seele_proto::perfil::Efeito>(Value::String(efeito.to_owned())).is_ok()
}

fn invalido(campo: &str, motivo: &str) -> Value {
    json!({ "erro": "perfil-invalido", "campo": campo, "motivo": motivo })
}

/// Uma imagem do perfil com a forma certa, normalizada (o sha256 em
/// minúsculas).
fn imagem_valida(campo: &str, imagem: &Option<Imagem>) -> Result<Option<Imagem>, Value> {
    let Some(imagem) = imagem else {
        return Ok(None);
    };
    let sha256 = imagem.sha256.to_ascii_lowercase();
    let tipo_aceito = seele_proto::imagem::ImageFormat::ALL
        .iter()
        .any(|formato| formato.media_type() == imagem.tipo);
    let tamanho = usize::try_from(imagem.bytes).unwrap_or(usize::MAX);
    if !imagens::id_valido(&imagem.id)
        || !tipo_aceito
        || !(1..=imagens::TETO_DA_IMAGEM).contains(&tamanho)
        || sha256.len() != 64
        || !sha256.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(invalido(campo, "formato"));
    }
    Ok(Some(Imagem {
        sha256,
        ..imagem.clone()
    }))
}

/// O perfil pela regra do servidor (o topo do módulo), normalizado.
fn validar_perfil(perfil: &PerfilCompleto) -> Result<PerfilCompleto, Value> {
    use seele_proto::perfil::{CampoDoPerfil, EntradaDePerfil, MotivoDoCampo};
    let validado = seele_proto::perfil::validar(&EntradaDePerfil {
        nome_exibido: &perfil.nome_exibido,
        pronomes: &perfil.pronomes,
        status: &perfil.status,
        bio: &perfil.bio,
        cor: &perfil.cor,
    })
    .map_err(|erros| {
        let Some(primeiro) = erros.first() else {
            return invalido("nome_exibido", "formato");
        };
        let campo = match primeiro.campo {
            CampoDoPerfil::NomeExibido => "nome_exibido",
            CampoDoPerfil::Pronomes => "pronomes",
            CampoDoPerfil::Status => "status",
            CampoDoPerfil::Bio => "bio",
            CampoDoPerfil::Cor => "cor",
        };
        let motivo = match primeiro.motivo {
            MotivoDoCampo::Longo => "longo",
            MotivoDoCampo::Controle => "controle",
            MotivoDoCampo::Formato => "formato",
        };
        invalido(campo, motivo)
    })?;
    if !efeito_conhecido(&perfil.efeito) {
        return Err(invalido("efeito", "formato"));
    }
    Ok(PerfilCompleto {
        revisao: perfil.revisao,
        nome_exibido: validado.nome_exibido,
        pronomes: validado.pronomes,
        status: validado.status,
        bio: validado.bio,
        cor: seele_proto::perfil::cor_em_texto(validado.cor),
        efeito: perfil.efeito.clone(),
        foto: imagem_valida("foto", &perfil.foto)?,
        capa: imagem_valida("capa", &perfil.capa)?,
    })
}

fn perfil_validar(pedido: &Value) -> Result<Value, Value> {
    let perfil: PerfilCompleto = campo(pedido, "perfil")?;
    let validado = validar_perfil(&perfil)?;
    Ok(json!({ "perfil": validado }))
}

/// O teto de uma imagem num pedido, em claro ou cifrada.
type BinarioDaImagem = seele_conta::api::BinarioAte<{ imagens::TETO_DA_IMAGEM_CIFRADA }>;

fn erro_da_imagem(e: ErroDaImagem) -> Value {
    match e {
        ErroDaImagem::Vazia => erro("imagem-vazia"),
        ErroDaImagem::Grande { .. } => erro("imagem-grande"),
        ErroDaImagem::Tipo => erro("imagem-tipo"),
        ErroDaImagem::NaoAbre => erro("nao-abre"),
        ErroDaImagem::Formato => erro("formato"),
    }
}

/// Sela uma imagem do perfil para o cofre. O tipo tem de ser o dos bytes
/// (`seele_proto::imagem::sniff`): a página não guarda na conta o que o
/// servidor recusaria.
fn imagem_selar(pedido: &Value) -> Result<Value, Value> {
    let identidade: ChaveDeAuth = campo(pedido, "identidade")?;
    let bytes: BinarioDaImagem = campo(pedido, "bytes")?;
    let tipo: String = campo(pedido, "tipo")?;
    let acaso: Binario = campo(pedido, "acaso")?;
    let bytes = bytes.em_bytes();
    if bytes.is_empty() {
        return Err(erro("imagem-vazia"));
    }
    if bytes.len() > imagens::TETO_DA_IMAGEM {
        return Err(erro("imagem-grande"));
    }
    let do_conteudo = seele_proto::imagem::sniff(&bytes).map(|f| f.media_type());
    if do_conteudo != Some(tipo.as_str()) {
        return Err(erro("imagem-tipo"));
    }
    let mut acaso = AcasoDado {
        bytes: acaso.em_bytes(),
        usado: 0,
        faltou: 0,
    };
    let chave = ChaveDasImagens::da_identidade(identidade.bytes());
    let selada = imagens::selar(&chave, &tipo, &bytes, &mut acaso).map_err(erro_da_imagem)?;
    if acaso.faltou > 0 {
        return Err(json!({ "erro": "acaso-curto", "precisa": BYTES_DO_NONCE }));
    }
    Ok(json!({ "cifrado": base64url_da_imagem(selada.cifrado), "sha256": selada.sha256 }))
}

/// Abre uma imagem do cofre.
fn imagem_abrir(pedido: &Value) -> Result<Value, Value> {
    let identidade: ChaveDeAuth = campo(pedido, "identidade")?;
    let cifrado: BinarioDaImagem = campo(pedido, "cifrado")?;
    let chave = ChaveDasImagens::da_identidade(identidade.bytes());
    let aberta = imagens::abrir(&chave, cifrado.bytes()).map_err(erro_da_imagem)?;
    Ok(json!({
        "bytes": base64url_da_imagem(aberta.bytes),
        "tipo": aberta.tipo,
        "sha256": aberta.sha256,
    }))
}

fn base64url_da_imagem(bytes: Vec<u8>) -> String {
    BinarioDaImagem::try_from(bytes)
        .map(|b| b.to_string())
        .unwrap_or_default()
}

/// O perfil inteiro como vai para a lista: validado e com a revisão contada
/// sobre a do perfil que a lista já tem. O mesmo conteúdo é o da lista, como
/// está.
fn perfil_para_a_lista(lista: &Lista, perfil: &PerfilCompleto) -> Result<PerfilCompleto, Value> {
    let mut validado = validar_perfil(perfil)?;
    let na_lista = lista.itens().find_map(|(_, conteudo)| match conteudo {
        Conteudo::PerfilCompleto(p) => Some(p),
        _ => None,
    });
    if let Some(na_lista) = na_lista.filter(|p| p.mesmo_conteudo(&validado)) {
        return Ok(na_lista.clone());
    }
    validado.revisao = na_lista.map_or(1, |p| p.revisao.saturating_add(1));
    Ok(validado)
}

fn listas_juntar(pedido: &Value) -> Result<Value, Value> {
    let chave = chave_das_listas(pedido)?;
    let mut lista = lista_de(pedido, "lista")?;
    let mut resposta: RespostaListas = campo(pedido, "resposta")?;
    // O Cloudflare da pessoa fica de fora sem ser aberto (o módulo, acima).
    let id_da_cloudflare = chave.id_da_cloudflare();
    resposta.itens.retain(|item| item.id != id_da_cloudflare);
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
    let conteudo = match conteudo {
        Conteudo::Desconhecido | Conteudo::Cloudflare(_) => return Err(erro("formato")),
        Conteudo::PerfilCompleto(perfil) => {
            Conteudo::PerfilCompleto(perfil_para_a_lista(&lista, &perfil)?)
        }
        outro => outro,
    };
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
