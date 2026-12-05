//! As rotas do contrato. Cada uma é síncrona e roda numa thread de bloqueio:
//! o Argon2id e o SQLite não têm o que ganhar com o executor.

use rusqlite::{params, OptionalExtension as _};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::json;

use crate::correio::{data_brasilia, textos};
use crate::http::{Pedido, Resposta};
use crate::servico::{
    enfileirar, Servico, PRAZO_DA_CONFIRMACAO, PRAZO_DA_SESSAO, PRAZO_DO_DESAFIO,
};
use crate::{beta, cripto, efeitos, interno, limites, plataforma};

/// O resultado de uma rota: a resposta de sucesso ou a de erro.
pub(crate) type Saida = Result<Resposta, Resposta>;

/// O teto do cofre (a chave da identidade cifrada, mais o que o C2 puser).
const COFRE_MAXIMO: usize = 4096;

pub(crate) fn atender(servico: &Servico, pedido: &Pedido) -> Resposta {
    let saida = match (pedido.metodo.as_str(), pedido.caminho.as_str()) {
        ("POST", "/v1/desafio") => desafio(servico, pedido),
        ("POST", "/v1/contas") => criar_conta(servico, pedido),
        ("POST", "/v1/confirmar") => confirmar_json(servico, pedido),
        ("GET", "/confirmar") => pagina_de_confirmar(pedido),
        ("POST", "/confirmar") => confirmar_formulario(servico, pedido),
        ("POST", "/v1/sal") => sal(servico, pedido),
        ("POST", "/v1/entrar") => entrar(servico, pedido),
        ("POST", "/v1/sair") => sair(servico, pedido),
        ("GET", "/v1/aparelhos") => aparelhos(servico, pedido),
        ("DELETE", caminho) if caminho.starts_with("/v1/aparelhos/") => encerrar_aparelho(
            servico,
            pedido,
            caminho.trim_start_matches("/v1/aparelhos/"),
        ),
        ("POST", "/v1/senha") => trocar_senha(servico, pedido),
        ("GET", "/v1/listas") => ler_listas(servico, pedido),
        ("POST", "/v1/listas") => gravar_listas(servico, pedido),
        ("PUT" | "GET" | "DELETE", caminho) if caminho.starts_with("/v1/imagens/") => {
            imagem(servico, pedido, caminho.trim_start_matches("/v1/imagens/"))
        }
        ("GET", "/v1/exportar") => exportar(servico, pedido),
        ("DELETE", "/v1/conta") => apagar_conta(servico, pedido),
        // O HEAD responde igual, e o hyper não escreve o corpo de um HEAD
        // (mantém o Content-Length): proxy de imagem e verificador de link
        // perguntam antes de baixar.
        ("GET" | "HEAD", "/email/chama@2x.png") => Ok(Resposta::png(textos::CHAMA_PNG)),
        // A plataforma (pedaço B do desenho de hospedagem, nomes e Premium) e
        // a rota interna da frota têm os roteadores delas.
        _ => plataforma::atender(servico, pedido)
            .or_else(|| beta::atender(servico, pedido))
            .or_else(|| efeitos::atender(servico, pedido))
            .or_else(|| interno::atender(servico, pedido))
            .unwrap_or_else(|| Err(Resposta::erro(404, "nao_encontrado"))),
    };
    saida.unwrap_or_else(|erro| erro)
}

// ---------------------------------------------------------------- ajudantes

pub(crate) fn interno<E: std::fmt::Display>(erro: E) -> Resposta {
    eprintln!("erro interno: {erro}");
    Resposta::erro(500, "interno")
}

pub(crate) fn invalido() -> Resposta {
    Resposta::erro(400, "pedido_invalido")
}

pub(crate) fn ler<T: DeserializeOwned>(pedido: &Pedido) -> Result<T, Resposta> {
    serde_json::from_slice(&pedido.corpo).map_err(|_| invalido())
}

pub(crate) fn ok(valor: serde_json::Value) -> Saida {
    Ok(Resposta::json(200, &valor))
}

/// Conta um pedido do IP na categoria; passou do teto, 429.
pub(crate) fn limitar_ip(
    servico: &Servico,
    pedido: &Pedido,
    categoria: &str,
    maximo: u32,
) -> Result<(), Resposta> {
    let banco = servico.banco();
    let cabe = limites::cabe(
        &banco,
        &limites::chave_do_ip(categoria, pedido.ip),
        servico.relogio.agora(),
        servico.config.limites.janela,
        maximo,
    )
    .map_err(interno)?;
    if cabe {
        Ok(())
    } else {
        Err(Resposta::erro(429, "limite"))
    }
}

/// Um e-mail aceitável: um `@` com algo dos dois lados, um ponto no domínio,
/// nada de espaço nem de controle (um `\r\n` aqui viraria um cabeçalho novo no
/// e-mail), até 254 bytes.
fn email_valido(email: &str) -> bool {
    if email.len() > 254 || email.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    match email.split_once('@') {
        Some((local, dominio)) => {
            !local.is_empty()
                && !dominio.contains('@')
                && dominio.contains('.')
                && !dominio.starts_with('.')
                && !dominio.ends_with('.')
        }
        None => false,
    }
}

pub(crate) fn normalizar_email(email: &str) -> String {
    email.trim().to_lowercase()
}

fn exato<const N: usize>(texto: &str) -> Option<[u8; N]> {
    cripto::de_b64_exato(texto, N)?.try_into().ok()
}

/// Gasta o desafio: vale se existia e não venceu, e some de qualquer jeito.
fn gastar_desafio(servico: &Servico, desafio: &str) -> Result<bool, Resposta> {
    let banco = servico.banco();
    let apagados = banco
        .execute(
            "DELETE FROM desafios WHERE desafio = ?1 AND expira > ?2",
            params![desafio, servico.relogio.agora()],
        )
        .map_err(interno)?;
    Ok(apagados == 1)
}

/// Confere desafio e assinatura de uma ação. O desafio é gasto antes da
/// assinatura ser olhada: uma assinatura errada também queima o desafio.
pub(crate) fn conferir_assinatura(
    servico: &Servico,
    acao: &str,
    chave_publica: &[u8; 32],
    desafio: &str,
    assinatura: &str,
    campos: &[&str],
) -> Result<(), Resposta> {
    if exato::<32>(desafio).is_none() || !gastar_desafio(servico, desafio)? {
        return Err(Resposta::erro(403, "desafio_invalido"));
    }
    let Some(assinatura) = exato::<64>(assinatura) else {
        return Err(Resposta::erro(403, "assinatura_invalida"));
    };
    let mensagem = cripto::mensagem_assinada(acao, desafio, campos);
    if cripto::assinatura_confere(chave_publica, &mensagem, &assinatura) {
        Ok(())
    } else {
        Err(Resposta::erro(403, "assinatura_invalida"))
    }
}

// ---------------------------------------------------------------- desafio

fn desafio(servico: &Servico, pedido: &Pedido) -> Saida {
    limitar_ip(
        servico,
        pedido,
        "desafio",
        servico.config.limites.desafios_por_ip,
    )?;
    let desafio = cripto::b64(&cripto::aleatorio::<32>().map_err(interno)?);
    servico
        .banco()
        .execute(
            "INSERT INTO desafios (desafio, expira) VALUES (?1, ?2)",
            params![desafio, servico.relogio.agora() + PRAZO_DO_DESAFIO],
        )
        .map_err(interno)?;
    ok(json!({ "desafio": desafio }))
}

// ---------------------------------------------------------------- criar conta

#[derive(Deserialize)]
struct CriarConta {
    chave_publica: String,
    email: String,
    sal: String,
    hash_auth_cliente: String,
    cofre: String,
    desafio: String,
    assinatura: String,
}

fn criar_conta(servico: &Servico, pedido: &Pedido) -> Saida {
    limitar_ip(
        servico,
        pedido,
        "criar",
        servico.config.limites.criar_por_ip,
    )?;
    let c: CriarConta = ler(pedido)?;
    let (Some(chave), Some(_), Some(auth), Some(_)) = (
        exato::<32>(&c.chave_publica),
        exato::<16>(&c.sal),
        exato::<32>(&c.hash_auth_cliente),
        cripto::de_b64_ate(&c.cofre, COFRE_MAXIMO),
    ) else {
        return Err(invalido());
    };
    if !email_valido(&c.email) {
        return Err(invalido());
    }
    conferir_assinatura(
        servico,
        "criar-conta",
        &chave,
        &c.desafio,
        &c.assinatura,
        &[
            &c.chave_publica,
            &c.email,
            &c.sal,
            &c.hash_auth_cliente,
            &c.cofre,
        ],
    )?;
    // O Argon2id antes de olhar o banco, e sempre: a resposta leva o mesmo
    // tempo quando o e-mail já tem dono.
    let hash = cripto::hash_auth(servico.config.argon, &auth).map_err(interno)?;
    let email_norm = normalizar_email(&c.email);
    let agora = servico.relogio.agora();
    let token = cripto::aleatorio::<32>().map_err(interno)?;

    let mut banco = servico.banco();
    let tx = banco.transaction().map_err(interno)?;
    let da_chave: Option<bool> = tx
        .query_row(
            "SELECT confirmada FROM contas WHERE chave_publica = ?1",
            params![c.chave_publica],
            |linha| linha.get(0),
        )
        .optional()
        .map_err(interno)?;
    match da_chave {
        Some(true) => return Err(Resposta::erro(409, "conta_existe")),
        // Uma tentativa anterior da mesma chave que não confirmou (o e-mail
        // errado, talvez): a nova a substitui.
        Some(false) => {
            tx.execute(
                "DELETE FROM contas WHERE chave_publica = ?1",
                params![c.chave_publica],
            )
            .map_err(interno)?;
        }
        None => {}
    }
    let do_email: Option<bool> = tx
        .query_row(
            "SELECT confirmada FROM contas WHERE email_norm = ?1",
            params![email_norm],
            |linha| linha.get(0),
        )
        .optional()
        .map_err(interno)?;
    match do_email {
        Some(true) => {
            // O e-mail é de outra conta. A resposta é a de sucesso, para não
            // dizer quais e-mails têm conta; quem recebe o aviso é o dono do
            // endereço.
            enfileirar(&tx, &textos::email_ja_tem_conta(&c.email), agora).map_err(interno)?;
            tx.commit().map_err(interno)?;
            return Ok(Resposta::json(201, &json!({})));
        }
        // Outra tentativa pendente com este e-mail: a mais nova vale (quem não
        // tem a caixa de entrada não confirma nenhuma das duas).
        Some(false) => {
            tx.execute(
                "DELETE FROM contas WHERE email_norm = ?1",
                params![email_norm],
            )
            .map_err(interno)?;
        }
        None => {}
    }
    tx.execute(
        "INSERT INTO contas (chave_publica, email, email_norm, sal, hash_auth, cofre, criada_em)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            c.chave_publica,
            c.email,
            email_norm,
            c.sal,
            hash,
            c.cofre,
            agora
        ],
    )
    .map_err(interno)?;
    tx.execute(
        "INSERT INTO confirmacoes (token_hash, chave_publica, expira) VALUES (?1, ?2, ?3)",
        params![
            cripto::sha256(&token).to_vec(),
            c.chave_publica,
            agora + PRAZO_DA_CONFIRMACAO
        ],
    )
    .map_err(interno)?;
    let link = format!(
        "{}/confirmar?token={}",
        servico.config.url_publica,
        cripto::b64(&token)
    );
    enfileirar(&tx, &textos::confirmar(&c.email, &link), agora).map_err(interno)?;
    tx.commit().map_err(interno)?;
    Ok(Resposta::json(201, &json!({})))
}

// ---------------------------------------------------------------- confirmar

/// Confirma o e-mail pelo token. `false` se o token não vale.
fn confirmar(servico: &Servico, pedido: &Pedido, token: &str) -> Result<bool, Resposta> {
    limitar_ip(
        servico,
        pedido,
        "confirmar",
        servico.config.limites.confirmar_por_ip,
    )?;
    let Some(token) = exato::<32>(token) else {
        return Ok(false);
    };
    let mut banco = servico.banco();
    let tx = banco.transaction().map_err(interno)?;
    let resumo = cripto::sha256(&token).to_vec();
    let chave: Option<String> = tx
        .query_row(
            "SELECT chave_publica FROM confirmacoes WHERE token_hash = ?1 AND expira > ?2",
            params![resumo, servico.relogio.agora()],
            |linha| linha.get(0),
        )
        .optional()
        .map_err(interno)?;
    let Some(chave) = chave else {
        return Ok(false);
    };
    tx.execute(
        "DELETE FROM confirmacoes WHERE token_hash = ?1",
        params![resumo],
    )
    .map_err(interno)?;
    tx.execute(
        "UPDATE contas SET confirmada = 1 WHERE chave_publica = ?1",
        params![chave],
    )
    .map_err(interno)?;
    tx.commit().map_err(interno)?;
    Ok(true)
}

#[derive(Deserialize)]
struct Token {
    token: String,
}

fn confirmar_json(servico: &Servico, pedido: &Pedido) -> Saida {
    let t: Token = ler(pedido)?;
    if confirmar(servico, pedido, &t.token)? {
        ok(json!({}))
    } else {
        Err(Resposta::erro(400, "token_invalido"))
    }
}

/// O token, se for só base64url (o que deixa pô-lo no HTML sem escapar).
fn token_limpo(texto: &str) -> Option<&str> {
    (!texto.is_empty()
        && texto.len() <= 64
        && texto
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
    .then_some(texto)
}

fn campo(texto: &str, nome: &str) -> Option<String> {
    texto
        .split('&')
        .filter_map(|par| par.split_once('='))
        .find(|(chave, _)| *chave == nome)
        .map(|(_, valor)| valor.to_owned())
}

fn pagina(titulo: &str, miolo: &str) -> String {
    format!(
        "<!DOCTYPE html><html lang=\"pt-BR\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <title>{titulo} · SEELE</title></head>\
         <body style=\"font-family: system-ui, sans-serif; max-width: 32rem; margin: 4rem auto; padding: 0 1rem\">\
         <h1>{titulo}</h1>{miolo}</body></html>"
    )
}

/// O link do e-mail. Ele **não** confirma sozinho: leitores de e-mail e
/// antivírus abrem links para olhar. A página mostra um botão, e é o envio do
/// formulário que confirma.
fn pagina_de_confirmar(pedido: &Pedido) -> Saida {
    let token = pedido
        .consulta
        .as_deref()
        .and_then(|consulta| campo(consulta, "token"));
    let Some(token) = token.as_deref().and_then(token_limpo) else {
        return Ok(Resposta::html(
            400,
            pagina(
                "Link inválido",
                "<p>Este link não está inteiro. Copie o link do e-mail de novo.</p>",
            ),
        ));
    };
    Ok(Resposta::html(
        200,
        pagina(
            "Confirmar o e-mail",
            &format!(
                "<p>Aperte o botão para confirmar este endereço na sua conta SEELE.</p>\
                 <form method=\"post\" action=\"/confirmar\">\
                 <input type=\"hidden\" name=\"token\" value=\"{token}\">\
                 <button type=\"submit\">Confirmar</button></form>"
            ),
        ),
    ))
}

fn confirmar_formulario(servico: &Servico, pedido: &Pedido) -> Saida {
    let texto = String::from_utf8_lossy(&pedido.corpo);
    let token = campo(&texto, "token").unwrap_or_default();
    if confirmar(servico, pedido, &token)? {
        Ok(Resposta::html(
            200,
            pagina(
                "E-mail confirmado",
                "<p>Pronto: o e-mail está confirmado. Volte ao SEELE e entre na conta.</p>",
            ),
        ))
    } else {
        Ok(Resposta::html(
            400,
            pagina(
                "Este link não vale mais",
                "<p>O link já foi usado ou passou de 48 horas. Crie a conta de novo, no app ou em get.seele.sh/conta.</p>",
            ),
        ))
    }
}

// ---------------------------------------------------------------- sal

#[derive(Deserialize)]
struct PedidoDeSal {
    email: String,
}

fn sal(servico: &Servico, pedido: &Pedido) -> Saida {
    limitar_ip(servico, pedido, "sal", servico.config.limites.sal_por_ip)?;
    let p: PedidoDeSal = ler(pedido)?;
    if p.email.len() > 254 {
        return Err(invalido());
    }
    let email_norm = normalizar_email(&p.email);
    let guardado: Option<String> = servico
        .banco()
        .query_row(
            "SELECT sal FROM contas WHERE email_norm = ?1",
            params![email_norm],
            |linha| linha.get(0),
        )
        .optional()
        .map_err(interno)?;
    let sal =
        guardado.unwrap_or_else(|| cripto::b64(&cripto::sal_falso(&servico.segredo, &email_norm)));
    ok(json!({ "sal": sal }))
}

// ---------------------------------------------------------------- sessão

/// Uma sessão válida: de qual conta, e o id dela.
pub(crate) struct Sessao {
    pub(crate) chave_publica: String,
    pub(crate) id: String,
}

/// A sessão do `Authorization: Bearer`, dada por vista agora; sem ela, 401.
pub(crate) fn sessao(servico: &Servico, pedido: &Pedido) -> Result<Sessao, Resposta> {
    sessao_com_limite(
        servico,
        pedido,
        "sessao",
        servico.config.limites.sessao_por_ip,
    )
}

/// [`sessao`], contando o pedido noutra chave de limite por IP (a espera
/// longa, `crate::eventos`, tem a dela).
pub(crate) fn sessao_com_limite(
    servico: &Servico,
    pedido: &Pedido,
    chave_do_limite: &str,
    maximo: u32,
) -> Result<Sessao, Resposta> {
    limitar_ip(servico, pedido, chave_do_limite, maximo)?;
    let nao = || Resposta::erro(401, "nao_autorizado");
    let token = pedido
        .sessao
        .as_deref()
        .and_then(exato::<32>)
        .ok_or_else(nao)?;
    let resumo = cripto::sha256(&token).to_vec();
    let agora = servico.relogio.agora();
    let banco = servico.banco();
    let achada: Option<(String, String)> = banco
        .query_row(
            "SELECT chave_publica, id FROM sessoes WHERE token_hash = ?1 AND visto_em + ?2 > ?3",
            params![resumo, PRAZO_DA_SESSAO, agora],
            |linha| Ok((linha.get(0)?, linha.get(1)?)),
        )
        .optional()
        .map_err(interno)?;
    let (chave_publica, id) = achada.ok_or_else(nao)?;
    banco
        .execute(
            "UPDATE sessoes SET visto_em = ?2 WHERE id = ?1",
            params![id, agora],
        )
        .map_err(interno)?;
    Ok(Sessao { chave_publica, id })
}

#[derive(Deserialize)]
struct Entrar {
    email: String,
    auth: String,
    aparelho: String,
}

/// O nome do aparelho, como a pessoa o verá na lista e no e-mail.
fn nome_valido(nome: &str) -> bool {
    let tamanho = nome.chars().count();
    (1..=64).contains(&tamanho) && !nome.chars().any(char::is_control)
}

fn entrar(servico: &Servico, pedido: &Pedido) -> Saida {
    let limites = &servico.config.limites;
    limitar_ip(servico, pedido, "entrar", limites.entrar_por_ip)?;
    let e: Entrar = ler(pedido)?;
    let Some(auth) = exato::<32>(&e.auth) else {
        return Err(invalido());
    };
    if e.email.len() > 254 || !nome_valido(&e.aparelho) {
        return Err(invalido());
    }
    let email_norm = normalizar_email(&e.email);
    let chave_das_falhas = format!("conta:{email_norm}");
    let agora = servico.relogio.agora();
    let conta: Option<(String, String, String, String, bool)> = {
        let banco = servico.banco();
        let falhas =
            limites::contagem(&banco, &chave_das_falhas, agora, limites.janela).map_err(interno)?;
        if falhas >= limites.falhas_por_conta {
            return Err(Resposta::erro(429, "limite"));
        }
        banco
            .query_row(
                "SELECT chave_publica, email, hash_auth, cofre, confirmada FROM contas WHERE email_norm = ?1",
                params![email_norm],
                |linha| {
                    Ok((
                        linha.get(0)?,
                        linha.get(1)?,
                        linha.get(2)?,
                        linha.get(3)?,
                        linha.get(4)?,
                    ))
                },
            )
            .optional()
            .map_err(interno)?
    };
    // Sem conta, o Argon2id roda do mesmo jeito, contra um hash qualquer: a
    // resposta leva o mesmo tempo e diz a mesma coisa.
    let hash = conta
        .as_ref()
        .map_or(servico.hash_de_ninguem.as_str(), |c| c.2.as_str());
    let confere = cripto::auth_confere(hash, &auth);
    let (chave_publica, email, cofre, confirmada) = match conta {
        Some((chave, email, _, cofre, confirmada)) if confere => (chave, email, cofre, confirmada),
        _ => {
            limites::somar(&servico.banco(), &chave_das_falhas, agora, limites.janela)
                .map_err(interno)?;
            return Err(Resposta::erro(401, "credenciais"));
        }
    };
    if !confirmada {
        return Err(Resposta::erro(403, "email_nao_confirmado"));
    }
    let token = cripto::aleatorio::<32>().map_err(interno)?;
    let id = cripto::b64(&cripto::aleatorio::<16>().map_err(interno)?);
    let mut banco = servico.banco();
    let tx = banco.transaction().map_err(interno)?;
    tx.execute(
        "INSERT INTO sessoes (id, token_hash, chave_publica, nome, criado_em, visto_em)
         VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
        params![
            id,
            cripto::sha256(&token).to_vec(),
            chave_publica,
            e.aparelho,
            agora
        ],
    )
    .map_err(interno)?;
    enfileirar(
        &tx,
        &textos::entrada_nova(&email, &e.aparelho, &data_brasilia(agora)),
        agora,
    )
    .map_err(interno)?;
    tx.commit().map_err(interno)?;
    ok(json!({
        "sessao": cripto::b64(&token),
        "chave_publica": chave_publica,
        "cofre": cofre,
    }))
}

fn sair(servico: &Servico, pedido: &Pedido) -> Saida {
    let s = sessao(servico, pedido)?;
    servico
        .banco()
        .execute("DELETE FROM sessoes WHERE id = ?1", params![s.id])
        .map_err(interno)?;
    ok(json!({}))
}

/// Os aparelhos (sessões) de uma conta, no formato do contrato.
fn lista_de_aparelhos(
    banco: &rusqlite::Connection,
    chave_publica: &str,
) -> rusqlite::Result<Vec<serde_json::Value>> {
    let mut consulta = banco.prepare(
        "SELECT id, nome, criado_em, visto_em FROM sessoes WHERE chave_publica = ?1 ORDER BY criado_em, id",
    )?;
    let linhas = consulta.query_map(params![chave_publica], |linha| {
        Ok(json!({
            "id": linha.get::<_, String>(0)?,
            "nome": linha.get::<_, String>(1)?,
            "criado_em": linha.get::<_, u64>(2)?,
            "visto_em": linha.get::<_, u64>(3)?,
        }))
    })?;
    linhas.collect()
}

fn aparelhos(servico: &Servico, pedido: &Pedido) -> Saida {
    let s = sessao(servico, pedido)?;
    let lista = lista_de_aparelhos(&servico.banco(), &s.chave_publica).map_err(interno)?;
    ok(json!({ "aparelhos": lista }))
}

/// Encerra um aparelho da própria conta. Só corta a sincronização dele: quem
/// tem o aparelho continua com a chave (decisão H do desenho).
fn encerrar_aparelho(servico: &Servico, pedido: &Pedido, id: &str) -> Saida {
    let s = sessao(servico, pedido)?;
    let apagados = servico
        .banco()
        .execute(
            "DELETE FROM sessoes WHERE id = ?1 AND chave_publica = ?2",
            params![id, s.chave_publica],
        )
        .map_err(interno)?;
    if apagados == 1 {
        ok(json!({}))
    } else {
        Err(Resposta::erro(404, "nao_encontrado"))
    }
}

// ---------------------------------------------------------------- trocar a senha

#[derive(Deserialize)]
struct TrocarSenha {
    chave_publica: String,
    novo_sal: String,
    novo_auth: String,
    novo_cofre: String,
    desafio: String,
    assinatura: String,
}

/// A sessão, se o pedido trouxe uma (e ela tem de valer); `None` se não trouxe.
fn sessao_opcional(servico: &Servico, pedido: &Pedido) -> Result<Option<Sessao>, Resposta> {
    if pedido.sessao.is_some() {
        sessao(servico, pedido).map(Some)
    } else {
        Ok(None)
    }
}

/// Se veio sessão, ela tem de ser da mesma conta que a chave assinou.
fn mesma_conta(sessao: Option<&Sessao>, chave_publica: &str) -> Result<(), Resposta> {
    match sessao {
        Some(s) if s.chave_publica != chave_publica => Err(Resposta::erro(403, "nao_autorizado")),
        _ => Ok(()),
    }
}

/// Troca a senha: um sal, uma chave de autenticação e um cofre novos. Quem
/// autoriza é a assinatura da chave, e não a sessão: vale logado e vale pela
/// frase de 24 palavras (decisão B do desenho). As outras sessões caem.
fn trocar_senha(servico: &Servico, pedido: &Pedido) -> Saida {
    limitar_ip(
        servico,
        pedido,
        "assinados",
        servico.config.limites.assinados_por_ip,
    )?;
    let atual = sessao_opcional(servico, pedido)?;
    let t: TrocarSenha = ler(pedido)?;
    let (Some(chave), Some(_), Some(auth), Some(_)) = (
        exato::<32>(&t.chave_publica),
        exato::<16>(&t.novo_sal),
        exato::<32>(&t.novo_auth),
        cripto::de_b64_ate(&t.novo_cofre, COFRE_MAXIMO),
    ) else {
        return Err(invalido());
    };
    mesma_conta(atual.as_ref(), &t.chave_publica)?;
    conferir_assinatura(
        servico,
        "trocar-senha",
        &chave,
        &t.desafio,
        &t.assinatura,
        &[&t.chave_publica, &t.novo_sal, &t.novo_auth, &t.novo_cofre],
    )?;
    let hash = cripto::hash_auth(servico.config.argon, &auth).map_err(interno)?;
    let agora = servico.relogio.agora();
    let mut banco = servico.banco();
    let tx = banco.transaction().map_err(interno)?;
    let email: Option<String> = tx
        .query_row(
            "SELECT email FROM contas WHERE chave_publica = ?1",
            params![t.chave_publica],
            |linha| linha.get(0),
        )
        .optional()
        .map_err(interno)?;
    let Some(email) = email else {
        return Err(Resposta::erro(404, "nao_encontrado"));
    };
    tx.execute(
        "UPDATE contas SET sal = ?2, hash_auth = ?3, cofre = ?4 WHERE chave_publica = ?1",
        params![t.chave_publica, t.novo_sal, hash, t.novo_cofre],
    )
    .map_err(interno)?;
    tx.execute(
        "DELETE FROM sessoes WHERE chave_publica = ?1 AND id IS NOT ?2",
        params![t.chave_publica, atual.as_ref().map(|s| s.id.as_str())],
    )
    .map_err(interno)?;
    enfileirar(
        &tx,
        &textos::senha_trocada(&email, &data_brasilia(agora)),
        agora,
    )
    .map_err(interno)?;
    tx.commit().map_err(interno)?;
    ok(json!({}))
}

// ---------------------------------------------------------------- listas

/// O teto de um item cifrado.
const ITEM_MAXIMO: usize = 64 * 1024;
/// Itens por pedido.
const ITENS_POR_PEDIDO: usize = 500;

fn id_valido(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.' || b == b':')
}

fn ler_listas(servico: &Servico, pedido: &Pedido) -> Saida {
    let s = sessao(servico, pedido)?;
    let desde = match pedido
        .consulta
        .as_deref()
        .and_then(|consulta| campo(consulta, "desde"))
    {
        Some(texto) => texto.parse::<u64>().map_err(|_| invalido())?,
        None => 0,
    };
    let banco = servico.banco();
    let versao: u64 = banco
        .query_row(
            "SELECT versao FROM contas WHERE chave_publica = ?1",
            params![s.chave_publica],
            |linha| linha.get(0),
        )
        .map_err(interno)?;
    let itens = itens_da_conta(&banco, &s.chave_publica, desde).map_err(interno)?;
    ok(json!({ "itens": itens, "versao": versao }))
}

fn itens_da_conta(
    banco: &rusqlite::Connection,
    chave_publica: &str,
    desde: u64,
) -> rusqlite::Result<Vec<serde_json::Value>> {
    let mut consulta = banco.prepare(
        "SELECT id, versao, apagado, cifrado FROM itens
         WHERE chave_publica = ?1 AND versao > ?2 ORDER BY versao",
    )?;
    let linhas = consulta.query_map(params![chave_publica, desde], |linha| {
        Ok(json!({
            "id": linha.get::<_, String>(0)?,
            "versao": linha.get::<_, u64>(1)?,
            "apagado": linha.get::<_, bool>(2)?,
            "cifrado": linha.get::<_, String>(3)?,
        }))
    })?;
    linhas.collect()
}

#[derive(Deserialize)]
struct ItemNovo {
    id: String,
    apagado: bool,
    cifrado: String,
}

#[derive(Deserialize)]
struct GravarListas {
    itens: Vec<ItemNovo>,
}

/// Grava itens. O servidor dá a cada um a próxima versão da conta, na ordem do
/// pedido; quem decide qual mudança vence é o cliente, pela junção por item
/// (o servidor não lê o que está cifrado). Tudo ou nada.
fn gravar_listas(servico: &Servico, pedido: &Pedido) -> Saida {
    let s = sessao(servico, pedido)?;
    let g: GravarListas = ler(pedido)?;
    if g.itens.len() > ITENS_POR_PEDIDO {
        return Err(invalido());
    }
    let mut tamanhos = Vec::with_capacity(g.itens.len());
    let mut vistos = std::collections::HashSet::new();
    for item in &g.itens {
        let bytes = cripto::de_b64_ate(&item.cifrado, ITEM_MAXIMO).ok_or_else(invalido)?;
        if !id_valido(&item.id) || !vistos.insert(item.id.as_str()) {
            return Err(invalido());
        }
        tamanhos.push(bytes.len() as u64);
    }
    let limites = &servico.config.limites;
    let mut banco = servico.banco();
    let tx = banco.transaction().map_err(interno)?;
    let (mut quantos, mut bytes): (u64, u64) = tx
        .query_row(
            "SELECT COUNT(*), COALESCE(SUM(bytes), 0) FROM itens WHERE chave_publica = ?1",
            params![s.chave_publica],
            |linha| Ok((linha.get(0)?, linha.get(1)?)),
        )
        .map_err(interno)?;
    let mut versao: u64 = tx
        .query_row(
            "SELECT versao FROM contas WHERE chave_publica = ?1",
            params![s.chave_publica],
            |linha| linha.get(0),
        )
        .map_err(interno)?;
    let mut gravados = Vec::with_capacity(g.itens.len());
    for (item, tamanho) in g.itens.iter().zip(tamanhos) {
        let anterior: Option<u64> = tx
            .query_row(
                "SELECT bytes FROM itens WHERE chave_publica = ?1 AND id = ?2",
                params![s.chave_publica, item.id],
                |linha| linha.get(0),
            )
            .optional()
            .map_err(interno)?;
        match anterior {
            Some(anterior) => bytes = bytes.saturating_sub(anterior),
            None => quantos += 1,
        }
        bytes += tamanho;
        if quantos > u64::from(limites.itens_por_conta) || bytes > limites.bytes_por_conta {
            // A transação cai sem commit: nada do pedido fica.
            return Err(Resposta::erro(413, "cota"));
        }
        versao += 1;
        tx.execute(
            "INSERT INTO itens (chave_publica, id, versao, apagado, cifrado, bytes)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(chave_publica, id) DO UPDATE SET
                 versao = ?3, apagado = ?4, cifrado = ?5, bytes = ?6",
            params![
                s.chave_publica,
                item.id,
                versao,
                item.apagado,
                item.cifrado,
                tamanho
            ],
        )
        .map_err(interno)?;
        gravados.push(json!({ "id": item.id, "versao": versao }));
    }
    tx.execute(
        "UPDATE contas SET versao = ?2 WHERE chave_publica = ?1",
        params![s.chave_publica, versao],
    )
    .map_err(interno)?;
    tx.commit().map_err(interno)?;
    servico.sinos.tocar(&s.chave_publica);
    ok(json!({ "versao": versao, "itens": gravados }))
}

// ---------------------------------------------------------------- imagens

/// O id de uma imagem do cofre: 32 bytes do acaso do cliente, em base64url
/// sem padding (43 caracteres).
fn id_de_imagem_valido(id: &str) -> bool {
    id.len() == 43 && exato::<32>(id).is_some()
}

/// O cofre de imagens (desde a 2.0.2): a foto e a capa do perfil completo,
/// cifradas no aparelho. O corpo do `PUT` e a resposta do `GET` são os bytes
/// cifrados, crus; o serviço não lê nada deles. O teto do corpo
/// (`http::CORPO_DA_IMAGEM`) é conferido antes de chegar aqui.
fn imagem(servico: &Servico, pedido: &Pedido, id: &str) -> Saida {
    let s = sessao(servico, pedido)?;
    if !id_de_imagem_valido(id) {
        return Err(invalido());
    }
    match pedido.metodo.as_str() {
        "PUT" => gravar_imagem(servico, pedido, &s, id),
        "GET" => {
            let cifrado: Option<Vec<u8>> = servico
                .banco()
                .query_row(
                    "SELECT cifrado FROM imagens WHERE chave_publica = ?1 AND id = ?2",
                    params![s.chave_publica, id],
                    |linha| linha.get(0),
                )
                .optional()
                .map_err(interno)?;
            cifrado
                .map(Resposta::binario)
                .ok_or_else(|| Resposta::erro(404, "nao_encontrado"))
        }
        _ => {
            let apagadas = servico
                .banco()
                .execute(
                    "DELETE FROM imagens WHERE chave_publica = ?1 AND id = ?2",
                    params![s.chave_publica, id],
                )
                .map_err(interno)?;
            if apagadas == 1 {
                ok(json!({}))
            } else {
                Err(Resposta::erro(404, "nao_encontrado"))
            }
        }
    }
}

/// Grava (ou regrava, no mesmo id) uma imagem, dentro da cota da conta.
fn gravar_imagem(servico: &Servico, pedido: &Pedido, s: &Sessao, id: &str) -> Saida {
    if pedido.corpo.is_empty() {
        return Err(invalido());
    }
    let tamanho = pedido.corpo.len() as u64;
    let cota = servico.config.limites.bytes_de_imagens_por_conta;
    let agora = servico.relogio.agora();
    let mut banco = servico.banco();
    let tx = banco.transaction().map_err(interno)?;
    // Regravar o mesmo id troca os bytes: o tamanho de antes sai da conta.
    let outras: u64 = tx
        .query_row(
            "SELECT COALESCE(SUM(bytes), 0) FROM imagens WHERE chave_publica = ?1 AND id <> ?2",
            params![s.chave_publica, id],
            |linha| linha.get(0),
        )
        .map_err(interno)?;
    let usados = outras.saturating_add(tamanho);
    if usados > cota {
        return Err(Resposta::erro(413, "cota"));
    }
    tx.execute(
        "INSERT INTO imagens (chave_publica, id, cifrado, bytes, criada_em)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(chave_publica, id) DO UPDATE SET
             cifrado = ?3, bytes = ?4, criada_em = ?5",
        params![s.chave_publica, id, pedido.corpo, tamanho, agora],
    )
    .map_err(interno)?;
    tx.commit().map_err(interno)?;
    ok(json!({ "id": id, "bytes": tamanho, "usados": usados, "cota": cota }))
}

/// As imagens do cofre de uma conta: o id, o tamanho e quando chegou (os
/// bytes cifrados ficam de fora do exportar: são opacos, e cada um se baixa
/// pelo `GET /v1/imagens/{id}`).
fn imagens_da_conta(
    banco: &rusqlite::Connection,
    chave_publica: &str,
) -> rusqlite::Result<Vec<serde_json::Value>> {
    let mut consulta = banco.prepare(
        "SELECT id, bytes, criada_em FROM imagens WHERE chave_publica = ?1 ORDER BY criada_em, id",
    )?;
    let linhas = consulta.query_map(params![chave_publica], |linha| {
        Ok(json!({
            "id": linha.get::<_, String>(0)?,
            "bytes": linha.get::<_, u64>(1)?,
            "criada_em": linha.get::<_, u64>(2)?,
        }))
    })?;
    linhas.collect()
}

// ---------------------------------------------------------------- exportar

/// Tudo o que o servidor tem da conta (LGPD), menos o que é segredo de
/// autenticação: o hash da chave de autenticação e as sessões (só o id e o
/// nome de cada aparelho saem).
fn exportar(servico: &Servico, pedido: &Pedido) -> Saida {
    let s = sessao(servico, pedido)?;
    let banco = servico.banco();
    let conta = banco
        .query_row(
            "SELECT chave_publica, email, confirmada, criada_em, sal, cofre, versao
             FROM contas WHERE chave_publica = ?1",
            params![s.chave_publica],
            |linha| {
                Ok(json!({
                    "chave_publica": linha.get::<_, String>(0)?,
                    "email": linha.get::<_, String>(1)?,
                    "confirmada": linha.get::<_, bool>(2)?,
                    "criada_em": linha.get::<_, u64>(3)?,
                    "sal": linha.get::<_, String>(4)?,
                    "cofre": linha.get::<_, String>(5)?,
                    "versao": linha.get::<_, u64>(6)?,
                }))
            },
        )
        .map_err(interno)?;
    let aparelhos = lista_de_aparelhos(&banco, &s.chave_publica).map_err(interno)?;
    let itens = itens_da_conta(&banco, &s.chave_publica, 0).map_err(interno)?;
    let imagens = imagens_da_conta(&banco, &s.chave_publica).map_err(interno)?;
    let plataforma = plataforma::exportar(&banco, &s.chave_publica).map_err(interno)?;
    ok(json!({
        "conta": conta,
        "aparelhos": aparelhos,
        "itens": itens,
        "imagens": imagens,
        "plataforma": plataforma,
    }))
}

// ---------------------------------------------------------------- apagar

#[derive(Deserialize)]
struct Apagar {
    chave_publica: String,
    desafio: String,
    assinatura: String,
}

/// Apaga a conta e tudo dela, na hora. Autoriza a assinatura da chave, como
/// trocar a senha. Fica só o aviso «a sua conta foi apagada» na fila de
/// e-mail, até ser mandado.
fn apagar_conta(servico: &Servico, pedido: &Pedido) -> Saida {
    limitar_ip(
        servico,
        pedido,
        "assinados",
        servico.config.limites.assinados_por_ip,
    )?;
    let atual = sessao_opcional(servico, pedido)?;
    let a: Apagar = ler(pedido)?;
    let Some(chave) = exato::<32>(&a.chave_publica) else {
        return Err(invalido());
    };
    mesma_conta(atual.as_ref(), &a.chave_publica)?;
    conferir_assinatura(
        servico,
        "apagar-conta",
        &chave,
        &a.desafio,
        &a.assinatura,
        &[&a.chave_publica],
    )?;
    let agora = servico.relogio.agora();
    let mut banco = servico.banco();
    let tx = banco.transaction().map_err(interno)?;
    let conta: Option<(String, String)> = tx
        .query_row(
            "SELECT email, email_norm FROM contas WHERE chave_publica = ?1",
            params![a.chave_publica],
            |linha| Ok((linha.get(0)?, linha.get(1)?)),
        )
        .optional()
        .map_err(interno)?;
    let Some((email, email_norm)) = conta else {
        return Err(Resposta::erro(404, "nao_encontrado"));
    };
    // As sessões, os itens, as imagens e as confirmações caem junto (ON
    // DELETE CASCADE).
    tx.execute(
        "DELETE FROM contas WHERE chave_publica = ?1",
        params![a.chave_publica],
    )
    .map_err(interno)?;
    tx.execute(
        "DELETE FROM tentativas WHERE chave = ?1",
        params![format!("conta:{email_norm}")],
    )
    .map_err(interno)?;
    tx.execute(
        "DELETE FROM correio WHERE lower(para) = ?1",
        params![email_norm],
    )
    .map_err(interno)?;
    enfileirar(
        &tx,
        &textos::conta_apagada(&email, &data_brasilia(agora)),
        agora,
    )
    .map_err(interno)?;
    tx.commit().map_err(interno)?;
    // Quem esperava esta conta acorda e recebe 401: ela não existe mais.
    servico.sinos.tocar(&a.chave_publica);
    ok(json!({}))
}
