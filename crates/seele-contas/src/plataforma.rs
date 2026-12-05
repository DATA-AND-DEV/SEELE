//! As rotas da plataforma: plano, assinatura, família, nomes, credencial, o
//! selo do perfil e os servidores da frota (desenho de hospedagem, nomes e Premium, pedaço B).
//!
//! **A chave geral.** Com [`crate::Config::premium_ligado`] desligado, as rotas
//! de leitura funcionam (o painel mostra a estrutura) e toda rota que
//! **contrata, compra ou cria** responde `403 premium_em_breve`: assinar,
//! convidar ou entrar numa família, reservar um nome. Gerir o que já existe
//! (apontar um nome para outro servidor, largar um nome, sair da família,
//! pedir a credencial) continua valendo, para o dono testar com a concessão
//! manual (`seele-contas conceder`).
//!
//! **Os direitos de uma conta** vêm da assinatura atual dela (`ativa` e dentro
//! do prazo) ou, para quem é membro de uma família, da assinatura do titular:
//! o membro ganha as chamadas pela VPS, e a cota de servidores e de nomes fica
//! com o titular **(escolha do coordenador)**.

use rusqlite::{params, Connection, OptionalExtension as _};
use serde::Deserialize;
use serde_json::{json, Value};

use seele_proto::codigo::Codigo;
use seele_proto::codigo_do_servidor::CodigoDoServidor;
use seele_proto::credencial_premium::{CredencialPremium, Direitos};
use seele_proto::nome_do_servidor::{self, NomeDoServidor, NomeInvalido};
use seele_proto::selo_do_perfil::{SeloDoPerfil, TipoDoSelo};
use seele_proto::selo_do_servidor::SeloDoServidor;

use crate::cobranca::{AvisoDeCobranca, ChaveDaConta, ErroDeCobranca, IdDaAssinatura};
use crate::cripto;
use crate::http::{Pedido, Resposta, CACHE_CURTO};
use crate::planos::{Plano, Planos};
use crate::rotas::{interno, invalido, ler, limitar_ip, normalizar_email, ok, sessao, Saida};
use crate::servico::Servico;

/// O roteador da plataforma. `None`: a rota não é dela.
pub(crate) fn atender(servico: &Servico, pedido: &Pedido) -> Option<Saida> {
    let caminho = pedido.caminho.as_str();
    let saida = match (pedido.metodo.as_str(), caminho) {
        ("GET", "/v1/plano") => plano(servico, pedido),
        ("POST", "/v1/assinatura") => assinar(servico, pedido),
        ("DELETE", "/v1/assinatura") => cancelar(servico, pedido),
        ("GET", "/v1/familia") => familia(servico, pedido),
        ("POST", "/v1/familia/convites") => convidar(servico, pedido),
        ("POST", "/v1/familia/aceitar") => aceitar(servico, pedido),
        ("DELETE", _) if caminho.starts_with("/v1/familia/membros/") => tirar_da_familia(
            servico,
            pedido,
            caminho.trim_start_matches("/v1/familia/membros/"),
        ),
        ("GET", "/v1/nomes") => nomes(servico, pedido),
        ("GET", _) if caminho.starts_with("/v1/nomes/disponivel/") => disponivel(
            servico,
            pedido,
            caminho.trim_start_matches("/v1/nomes/disponivel/"),
        ),
        ("POST", "/v1/nomes") => reservar(servico, pedido),
        ("PUT", _) if caminho.starts_with("/v1/nomes/") => {
            apontar(servico, pedido, caminho.trim_start_matches("/v1/nomes/"))
        }
        ("DELETE", _) if caminho.starts_with("/v1/nomes/") => {
            largar(servico, pedido, caminho.trim_start_matches("/v1/nomes/"))
        }
        ("GET", _) if caminho.starts_with("/v1/resolver/") => {
            resolver(servico, pedido, caminho.trim_start_matches("/v1/resolver/"))
        }
        ("GET", _) if caminho.starts_with("/v1/nome-do-codigo/") => nome_do_codigo(
            servico,
            pedido,
            caminho.trim_start_matches("/v1/nome-do-codigo/"),
        ),
        ("GET", _) if caminho.starts_with("/v1/selo-do-servidor/") => selo_do_servidor(
            servico,
            pedido,
            caminho.trim_start_matches("/v1/selo-do-servidor/"),
        ),
        ("POST", "/v1/credencial") => credencial(servico, pedido),
        ("POST", "/v1/selo") => selo(servico, pedido),
        ("POST", "/v1/aviso-de-cobranca") => aviso_de_cobranca(servico, pedido),
        ("GET", "/v1/servidores-na-vps") => servidores_na_vps(servico, pedido),
        ("GET", _) if caminho.starts_with("/v1/servidores-na-vps/") => {
            crate::aparencia_real::imagem_para_o_titular(
                servico,
                pedido,
                caminho.trim_start_matches("/v1/servidores-na-vps/"),
            )
        }
        ("POST", _)
            if caminho.starts_with("/v1/servidores-na-vps/") && caminho.ends_with("/aparencia") =>
        {
            let id = caminho
                .trim_start_matches("/v1/servidores-na-vps/")
                .trim_end_matches("/aparencia");
            aparencia(servico, pedido, id)
        }
        // Os MODs pelo painel (2.0.6).
        ("POST", _)
            if caminho.starts_with("/v1/servidores-na-vps/") && caminho.ends_with("/mods") =>
        {
            let id = caminho
                .trim_start_matches("/v1/servidores-na-vps/")
                .trim_end_matches("/mods");
            crate::mods_pelo_painel::pedir(servico, pedido, id)
        }
        _ => return None,
    };
    Some(saida)
}

// ---------------------------------------------------------------- ajudantes

/// `403 premium_em_breve` com a chave geral desligada.
fn exigir_premium_ligado(servico: &Servico) -> Result<(), Resposta> {
    if servico.config.premium_ligado {
        Ok(())
    } else {
        Err(Resposta::erro(403, "premium_em_breve"))
    }
}

fn planos(servico: &Servico) -> &Planos {
    &servico.config.plataforma.planos
}

/// A conta em bytes, da chave pública em base64url guardada.
fn chave_da_conta(chave_publica: &str) -> Option<ChaveDaConta> {
    cripto::de_b64_exato(chave_publica, 32)
        .and_then(|bytes| bytes.try_into().ok())
        .map(ChaveDaConta)
}

/// Uma resposta de erro da cobrança.
fn erro_de_cobranca(erro: &ErroDeCobranca) -> Resposta {
    match erro {
        ErroDeCobranca::Indisponivel => Resposta::erro(503, "cobranca_indisponivel"),
        ErroDeCobranca::AvisoInvalido => Resposta::erro(400, "pedido_invalido"),
        ErroDeCobranca::Provedor(texto) => {
            eprintln!("cobrança: {texto}");
            Resposta::erro(502, "cobranca")
        }
    }
}

/// A assinatura atual de uma conta: a mais nova que não está encerrada.
#[derive(Debug, Clone)]
pub(crate) struct Assinatura {
    pub(crate) id: i64,
    pub(crate) plano: String,
    pub(crate) estado: String,
    pub(crate) origem: String,
    pub(crate) ate: Option<u64>,
    pub(crate) carencia_ate: Option<u64>,
}

impl Assinatura {
    /// Se ela dá direito agora.
    fn vale(&self, agora: u64) -> bool {
        self.estado == "ativa" && self.ate.is_none_or(|ate| ate > agora)
    }
}

pub(crate) fn assinatura_atual(
    banco: &Connection,
    conta: &str,
) -> rusqlite::Result<Option<Assinatura>> {
    banco
        .query_row(
            "SELECT id, plano, estado, origem, ate, carencia_ate FROM assinaturas
             WHERE conta = ?1 AND estado != 'encerrada' ORDER BY id DESC LIMIT 1",
            params![conta],
            |linha| {
                Ok(Assinatura {
                    id: linha.get(0)?,
                    plano: linha.get(1)?,
                    estado: linha.get(2)?,
                    origem: linha.get(3)?,
                    ate: linha.get(4)?,
                    carencia_ate: linha.get(5)?,
                })
            },
        )
        .optional()
}

/// De onde vêm os direitos de uma conta.
#[derive(Debug, Clone)]
pub(crate) struct Situacao {
    /// A assinatura da própria conta, se houver (mesmo em carência).
    pub(crate) propria: Option<Assinatura>,
    /// A do titular, para um membro de família sem assinatura própria que
    /// valha.
    pub(crate) da_familia: Option<Assinatura>,
    /// O que a conta pode agora.
    pub(crate) direitos: Direitos,
}

fn direitos_do_plano(plano: &Plano) -> Direitos {
    Direitos {
        servidores_na_vps: plano.servidores_na_vps,
        chamadas_pela_vps: plano.chamadas_pela_vps,
        nomes: plano.nomes_incluidos,
    }
}

/// O titular da família em que a conta é membro (aceito), se houver.
fn titular_da_familia_de(banco: &Connection, conta: &str) -> rusqlite::Result<Option<String>> {
    banco
        .query_row(
            "SELECT f.titular FROM familia_membros m JOIN familias f ON f.id = m.familia
             WHERE m.conta = ?1 AND m.estado = 'membro'",
            params![conta],
            |linha| linha.get(0),
        )
        .optional()
}

pub(crate) fn situacao(
    banco: &Connection,
    planos: &Planos,
    conta: &str,
    agora: u64,
) -> rusqlite::Result<Situacao> {
    let propria = assinatura_atual(banco, conta)?;
    if let Some(assinatura) = propria.as_ref().filter(|a| a.vale(agora)) {
        let direitos = planos
            .plano(&assinatura.plano)
            .map(direitos_do_plano)
            .unwrap_or_default();
        return Ok(Situacao {
            propria,
            da_familia: None,
            direitos,
        });
    }
    let mut da_familia = None;
    let mut direitos = Direitos::default();
    if let Some(titular) = titular_da_familia_de(banco, conta)? {
        if let Some(assinatura) = assinatura_atual(banco, &titular)?.filter(|a| a.vale(agora)) {
            if let Some(plano) = planos
                .plano(&assinatura.plano)
                .filter(|p| p.pessoas_na_familia.is_some())
            {
                direitos.chamadas_pela_vps = plano.chamadas_pela_vps;
                da_familia = Some(assinatura);
            }
        }
    }
    Ok(Situacao {
        propria,
        da_familia,
        direitos,
    })
}

fn direitos_em_json(direitos: &Direitos) -> Value {
    json!({
        "servidores_na_vps": direitos.servidores_na_vps,
        "nomes": direitos.nomes,
        "chamadas_pela_vps": direitos.chamadas_pela_vps,
    })
}

// ---------------------------------------------------------------- plano

/// `GET /v1/plano`: o plano atual, os direitos e os números do `planos.toml`.
fn plano(servico: &Servico, pedido: &Pedido) -> Saida {
    let s = sessao(servico, pedido)?;
    let planos = planos(servico);
    let agora = servico.relogio.agora();
    let (situacao, beta_tester, isento, administrador) = {
        let banco = servico.banco();
        (
            situacao(&banco, planos, &s.chave_publica, agora).map_err(interno)?,
            e_beta_tester(&banco, &s.chave_publica).map_err(interno)?,
            e_isento_do_uso_justo(&banco, &s.chave_publica).map_err(interno)?,
            servico.config.plataforma.admin_no_painel
                && crate::beta::e_admin(&banco, &s.chave_publica).map_err(interno)?,
        )
    };
    let atual = match (&situacao.propria, &situacao.da_familia) {
        (Some(propria), _) if propria.vale(agora) || situacao.da_familia.is_none() => json!({
            "plano": propria.plano,
            "estado": propria.estado,
            "ate": propria.ate,
            "carencia_ate": propria.carencia_ate,
            "origem": propria.origem,
            "pela_familia": false,
        }),
        (_, Some(familia)) => json!({
            "plano": familia.plano,
            "estado": familia.estado,
            "ate": familia.ate,
            "carencia_ate": null,
            "origem": familia.origem,
            "pela_familia": true,
        }),
        _ => json!({
            "plano": "gratis",
            "estado": null,
            "ate": null,
            "carencia_ate": null,
            "origem": null,
            "pela_familia": false,
        }),
    };
    let lista: Vec<Value> = planos
        .planos
        .iter()
        .map(|p| {
            json!({
                "id": p.id,
                "nome": p.nome,
                "preco_centavos": p.preco_centavos,
                "moeda": p.moeda,
                "servidores_na_vps": p.servidores_na_vps,
                "nomes_incluidos": p.nomes_incluidos,
                "pessoas_na_familia": p.pessoas_na_familia,
                "chamadas_pela_vps": p.chamadas_pela_vps,
                "anexos_por_servidor_bytes": p.anexos_por_servidor_bytes,
                "trafego_por_servidor_bytes": p.trafego_por_servidor_bytes,
            })
        })
        .collect();
    ok(json!({
        "premium_ligado": servico.config.premium_ligado,
        "atual": atual,
        "beta_tester": beta_tester,
        "isento_uso_justo": isento,
        "administrador": administrador,
        "direitos": direitos_em_json(&situacao.direitos),
        "planos": lista,
        "nome_avulso_preco_centavos": planos.nome_avulso_preco_centavos,
        "carencia_dias": planos.carencia_dias,
    }))
}

// ---------------------------------------------------------------- assinatura

#[derive(Deserialize)]
struct PedidoDeAssinatura {
    plano: String,
}

/// `POST /v1/assinatura {plano}`: começa a assinatura pela cobrança.
fn assinar(servico: &Servico, pedido: &Pedido) -> Saida {
    let s = sessao(servico, pedido)?;
    exigir_premium_ligado(servico)?;
    let p: PedidoDeAssinatura = ler(pedido)?;
    if planos(servico).plano(&p.plano).is_none() {
        return Err(Resposta::erro(400, "plano_desconhecido"));
    }
    let conta = chave_da_conta(&s.chave_publica).ok_or_else(invalido)?;
    match servico.cobranca.iniciar_assinatura(&conta, &p.plano) {
        Ok(url) => ok(json!({ "url_de_pagamento": url.0 })),
        Err(erro) => Err(erro_de_cobranca(&erro)),
    }
}

/// `DELETE /v1/assinatura`: pede o cancelamento ao provedor. O estado muda
/// quando o aviso dele chegar ([`AvisoDeCobranca::AssinaturaEncerrada`]), e
/// a assinatura passa à carência. Uma concessão só o administrador revoga.
fn cancelar(servico: &Servico, pedido: &Pedido) -> Saida {
    let s = sessao(servico, pedido)?;
    let agora = servico.relogio.agora();
    let atual = assinatura_atual(&servico.banco(), &s.chave_publica)
        .map_err(interno)?
        .filter(|a| a.vale(agora))
        .ok_or_else(|| Resposta::erro(404, "sem_assinatura"))?;
    if atual.origem == "concessao" {
        return Err(Resposta::erro(403, "concessao"));
    }
    match servico.cobranca.cancelar(&IdDaAssinatura(atual.id)) {
        Ok(()) => Ok(Resposta::json(202, &json!({}))),
        Err(erro) => Err(erro_de_cobranca(&erro)),
    }
}

/// `POST /v1/aviso-de-cobranca`: o webhook do provedor. Com
/// [`crate::SemCobranca`], 404: não há provedor para avisar.
fn aviso_de_cobranca(servico: &Servico, pedido: &Pedido) -> Saida {
    let aviso = match servico
        .cobranca
        .interpretar_aviso(&pedido.corpo, &pedido.cabecalhos)
    {
        Ok(aviso) => aviso,
        Err(ErroDeCobranca::Indisponivel) => return Err(Resposta::erro(404, "nao_encontrado")),
        Err(erro) => return Err(erro_de_cobranca(&erro)),
    };
    let agora = servico.relogio.agora();
    let carencia = planos(servico).carencia_segundos();
    let mut banco = servico.banco();
    let tx = banco.transaction().map_err(interno)?;
    match aviso {
        AvisoDeCobranca::AssinaturaPaga { conta, plano, ate } => {
            let conta = cripto::b64(&conta.0);
            let atual = assinatura_atual(&tx, &conta).map_err(interno)?;
            match atual {
                Some(a) if a.origem == "cobranca" && a.plano == plano => {
                    tx.execute(
                        "UPDATE assinaturas SET estado = 'ativa', ate = ?2, carencia_ate = NULL
                         WHERE id = ?1",
                        params![a.id, ate],
                    )
                    .map_err(interno)?;
                }
                _ => {
                    tx.execute(
                        "UPDATE assinaturas SET estado = 'encerrada', ate = MIN(COALESCE(ate, ?2), ?2)
                         WHERE conta = ?1 AND estado != 'encerrada'",
                        params![conta, agora],
                    )
                    .map_err(interno)?;
                    tx.execute(
                        "INSERT INTO assinaturas (conta, plano, estado, origem, desde, ate)
                         VALUES (?1, ?2, 'ativa', 'cobranca', ?3, ?4)",
                        params![conta, plano, agora, ate],
                    )
                    .map_err(interno)?;
                }
            }
        }
        AvisoDeCobranca::AssinaturaEncerrada { conta } => {
            tx.execute(
                "UPDATE assinaturas SET estado = 'em_carencia',
                     ate = MIN(COALESCE(ate, ?2), ?2), carencia_ate = ?2 + ?3
                 WHERE conta = ?1 AND estado = 'ativa' AND origem = 'cobranca'",
                params![cripto::b64(&conta.0), agora, carencia],
            )
            .map_err(interno)?;
        }
        AvisoDeCobranca::NomePago { conta, nome, ate } => {
            // O nome tem de já estar com a conta: a compra começa por um
            // `POST /v1/nomes`, que hoje não guarda nada sem cota (não há
            // provedor). O provedor de verdade decide onde guardar o pedido.
            let mudou = tx
                .execute(
                    "UPDATE nomes SET origem = 'avulso', estado = 'ativo', vale_ate = ?3,
                         guardado_ate = NULL
                     WHERE nome = ?1 AND conta = ?2",
                    params![nome, cripto::b64(&conta.0), ate],
                )
                .map_err(interno)?;
            if mudou == 0 {
                eprintln!("cobrança: nome pago que não está com a conta; ignorado");
            }
        }
    }
    tx.commit().map_err(interno)?;
    ok(json!({}))
}

// ---------------------------------------------------------------- família

/// A família de que a conta é titular: o id e o teto.
fn familia_do_titular(banco: &Connection, titular: &str) -> rusqlite::Result<Option<i64>> {
    banco
        .query_row(
            "SELECT id FROM familias WHERE titular = ?1",
            params![titular],
            |linha| linha.get(0),
        )
        .optional()
}

/// O teto da família do titular: `pessoas_na_familia` do plano dele, se a
/// assinatura vale.
fn teto_da_familia(
    banco: &Connection,
    planos: &Planos,
    titular: &str,
    agora: u64,
) -> rusqlite::Result<Option<u8>> {
    Ok(assinatura_atual(banco, titular)?
        .filter(|a| a.vale(agora))
        .and_then(|a| planos.plano(&a.plano))
        .and_then(|p| p.pessoas_na_familia))
}

/// `GET /v1/familia` → `{titular, membros:[…], teto}`. O titular vê o
/// convidado (código ou e-mail) de cada convite; um membro vê só as contas.
fn familia(servico: &Servico, pedido: &Pedido) -> Saida {
    let s = sessao(servico, pedido)?;
    let agora = servico.relogio.agora();
    let banco = servico.banco();
    let titular = match familia_do_titular(&banco, &s.chave_publica).map_err(interno)? {
        Some(_) => Some(s.chave_publica.clone()),
        None => titular_da_familia_de(&banco, &s.chave_publica).map_err(interno)?,
    };
    let Some(titular) = titular else {
        let teto =
            teto_da_familia(&banco, planos(servico), &s.chave_publica, agora).map_err(interno)?;
        return ok(json!({ "titular": null, "membros": [], "teto": teto }));
    };
    let sou_titular = titular == s.chave_publica;
    let mut consulta = banco
        .prepare(
            "SELECT m.id, m.convidado, m.conta, m.estado, m.convidado_em, m.entrou_em
             FROM familia_membros m JOIN familias f ON f.id = m.familia
             WHERE f.titular = ?1 ORDER BY m.convidado_em, m.id",
        )
        .map_err(interno)?;
    let membros: Vec<Value> = consulta
        .query_map(params![titular], |linha| {
            let convidado: String = linha.get(1)?;
            let estado: String = linha.get(3)?;
            Ok((
                linha.get::<_, String>(0)?,
                convidado,
                linha.get::<_, Option<String>>(2)?,
                estado,
                linha.get::<_, u64>(4)?,
                linha.get::<_, Option<u64>>(5)?,
            ))
        })
        .map_err(interno)?
        .filter_map(Result::ok)
        .filter(|(_, _, _, estado, _, _)| sou_titular || estado == "membro")
        .map(|(id, convidado, conta, estado, convidado_em, entrou_em)| {
            json!({
                "id": id,
                "conta": conta,
                "convidado": if sou_titular { Some(convidado) } else { None },
                "estado": estado,
                "convidado_em": convidado_em,
                "entrou_em": entrou_em,
            })
        })
        .collect();
    let teto = teto_da_familia(&banco, planos(servico), &titular, agora).map_err(interno)?;
    ok(json!({ "titular": titular, "membros": membros, "teto": teto }))
}

#[derive(Deserialize)]
struct Convite {
    /// O código de pessoa (`@XXXX-XXXX-XXXX-XXXX`, com ou sem `@`) ou o
    /// e-mail da conta.
    para: String,
}

/// Como um convite fica guardado: `@` e o código de exibição, ou o e-mail
/// normalizado.
fn convidado_canonico(para: &str) -> Option<String> {
    let para = para.trim();
    if para.contains('@') && !para.starts_with('@') {
        let email = normalizar_email(para);
        return (email.len() <= 254 && !email.chars().any(char::is_whitespace)).then_some(email);
    }
    Codigo::ler(para.trim_start_matches('@'))
        .ok()
        .map(|codigo| format!("@{codigo}"))
}

/// `POST /v1/familia/convites {para}` → 201 `{id}`.
fn convidar(servico: &Servico, pedido: &Pedido) -> Saida {
    let s = sessao(servico, pedido)?;
    exigir_premium_ligado(servico)?;
    let c: Convite = ler(pedido)?;
    let convidado = convidado_canonico(&c.para).ok_or_else(invalido)?;
    let agora = servico.relogio.agora();
    let mut banco = servico.banco();
    let tx = banco.transaction().map_err(interno)?;
    let teto = teto_da_familia(&tx, planos(servico), &s.chave_publica, agora)
        .map_err(interno)?
        .ok_or_else(|| Resposta::erro(403, "sem_plano_familia"))?;
    let familia = match familia_do_titular(&tx, &s.chave_publica).map_err(interno)? {
        Some(id) => id,
        None => {
            tx.execute(
                "INSERT INTO familias (titular, criada_em) VALUES (?1, ?2)",
                params![s.chave_publica, agora],
            )
            .map_err(interno)?;
            tx.last_insert_rowid()
        }
    };
    let ocupados: u32 = tx
        .query_row(
            "SELECT COUNT(*) FROM familia_membros WHERE familia = ?1",
            params![familia],
            |linha| linha.get(0),
        )
        .map_err(interno)?;
    // O teto conta quem assina.
    if ocupados + 1 >= u32::from(teto) {
        return Err(Resposta::erro(409, "familia_cheia"));
    }
    let id = cripto::b64(&cripto::aleatorio::<16>().map_err(interno)?);
    let inseridos = tx
        .execute(
            "INSERT OR IGNORE INTO familia_membros (id, familia, convidado, estado, convidado_em)
             VALUES (?1, ?2, ?3, 'convidado', ?4)",
            params![id, familia, convidado, agora],
        )
        .map_err(interno)?;
    if inseridos == 0 {
        return Err(Resposta::erro(409, "ja_convidado"));
    }
    tx.commit().map_err(interno)?;
    Ok(Resposta::json(201, &json!({ "id": id })))
}

#[derive(Deserialize, Default)]
struct Aceite {
    /// A chave pública do titular, para quem tem mais de um convite.
    #[serde(default)]
    titular: Option<String>,
}

/// `POST /v1/familia/aceitar {titular?}`: aceita o convite feito ao código ou
/// ao e-mail da conta.
fn aceitar(servico: &Servico, pedido: &Pedido) -> Saida {
    let s = sessao(servico, pedido)?;
    exigir_premium_ligado(servico)?;
    let a: Aceite = if pedido.corpo.is_empty() {
        Aceite::default()
    } else {
        ler(pedido)?
    };
    let chave = chave_da_conta(&s.chave_publica).ok_or_else(invalido)?;
    let codigo = format!("@{}", Codigo::da_chave(&chave.0));
    let agora = servico.relogio.agora();
    let mut banco = servico.banco();
    let tx = banco.transaction().map_err(interno)?;
    if titular_da_familia_de(&tx, &s.chave_publica)
        .map_err(interno)?
        .is_some()
        || familia_do_titular(&tx, &s.chave_publica)
            .map_err(interno)?
            .is_some()
    {
        return Err(Resposta::erro(409, "ja_numa_familia"));
    }
    let email: String = tx
        .query_row(
            "SELECT email_norm FROM contas WHERE chave_publica = ?1",
            params![s.chave_publica],
            |linha| linha.get(0),
        )
        .map_err(interno)?;
    let convites: Vec<(String, String)> = {
        let mut consulta = tx
            .prepare(
                "SELECT m.id, f.titular FROM familia_membros m JOIN familias f ON f.id = m.familia
                 WHERE m.estado = 'convidado' AND m.convidado IN (?1, ?2)",
            )
            .map_err(interno)?;
        let linhas = consulta
            .query_map(params![codigo, email], |linha| {
                Ok((linha.get(0)?, linha.get(1)?))
            })
            .map_err(interno)?;
        linhas.collect::<rusqlite::Result<_>>().map_err(interno)?
    };
    let escolhido = match (&a.titular, convites.as_slice()) {
        (_, []) => return Err(Resposta::erro(404, "sem_convite")),
        (None, [um]) => um.clone(),
        (None, _) => return Err(Resposta::erro(409, "diga_o_titular")),
        (Some(titular), varios) => varios
            .iter()
            .find(|(_, t)| t == titular)
            .cloned()
            .ok_or_else(|| Resposta::erro(404, "sem_convite"))?,
    };
    tx.execute(
        "UPDATE familia_membros SET conta = ?2, estado = 'membro', entrou_em = ?3 WHERE id = ?1",
        params![escolhido.0, s.chave_publica, agora],
    )
    .map_err(interno)?;
    tx.commit().map_err(interno)?;
    ok(json!({ "titular": escolhido.1 }))
}

/// `DELETE /v1/familia/membros/{conta}`: o titular tira alguém (pela conta ou
/// pelo id do convite); um membro tira a si mesmo.
fn tirar_da_familia(servico: &Servico, pedido: &Pedido, alvo: &str) -> Saida {
    let s = sessao(servico, pedido)?;
    let banco = servico.banco();
    let apagados = banco
        .execute(
            "DELETE FROM familia_membros
             WHERE (conta = ?1 OR id = ?1)
               AND (conta = ?2
                    OR familia IN (SELECT id FROM familias WHERE titular = ?2))",
            params![alvo, s.chave_publica],
        )
        .map_err(interno)?;
    if apagados == 0 {
        return Err(Resposta::erro(404, "nao_encontrado"));
    }
    ok(json!({}))
}

// ---------------------------------------------------------------- nomes

/// `GET /v1/nomes` → `{nomes:[{nome, codigo, origem, estado, guardado_ate}]}`.
fn nomes(servico: &Servico, pedido: &Pedido) -> Saida {
    let s = sessao(servico, pedido)?;
    let lista = nomes_da_conta(&servico.banco(), &s.chave_publica).map_err(interno)?;
    ok(json!({ "nomes": lista }))
}

pub(crate) fn nomes_da_conta(banco: &Connection, conta: &str) -> rusqlite::Result<Vec<Value>> {
    let mut consulta = banco.prepare(
        "SELECT nome, codigo_do_servidor, origem, estado, guardado_ate FROM nomes
         WHERE conta = ?1 AND estado != 'liberado' ORDER BY nome",
    )?;
    let linhas = consulta.query_map(params![conta], |linha| {
        Ok(json!({
            "nome": linha.get::<_, String>(0)?,
            "codigo": linha.get::<_, String>(1)?,
            "origem": linha.get::<_, String>(2)?,
            "estado": linha.get::<_, String>(3)?,
            "guardado_ate": linha.get::<_, Option<u64>>(4)?,
        }))
    })?;
    linhas.collect()
}

/// Se o nome está tomado (ativo ou guardado, por qualquer conta).
fn nome_tomado(banco: &Connection, nome: &str) -> rusqlite::Result<bool> {
    banco.query_row(
        "SELECT COUNT(*) > 0 FROM nomes WHERE nome = ?1 AND estado != 'liberado'",
        params![nome],
        |linha| linha.get(0),
    )
}

/// O motivo de um nome inválido, como o painel o lê.
fn motivo(erro: NomeInvalido) -> &'static str {
    match erro {
        NomeInvalido::Reservado => "reservado",
        _ => "formato",
    }
}

/// `GET /v1/nomes/disponivel/{nome}`, sem sessão e com limite de taxa →
/// `{nome, disponivel, motivo?}`.
fn disponivel(servico: &Servico, pedido: &Pedido, texto: &str) -> Saida {
    limitar_ip(
        servico,
        pedido,
        "disponivel",
        servico.config.limites.disponivel_por_ip,
    )?;
    let nome = match NomeDoServidor::ler(texto) {
        Ok(nome) => nome,
        Err(erro) => {
            let eco: String = texto.chars().take(64).collect();
            return ok(json!({ "nome": eco, "disponivel": false, "motivo": motivo(erro) }));
        }
    };
    if nome_tomado(&servico.banco(), nome.as_str()).map_err(interno)? {
        ok(json!({ "nome": nome.as_str(), "disponivel": false, "motivo": "em_uso" }))
    } else {
        ok(json!({ "nome": nome.as_str(), "disponivel": true }))
    }
}

#[derive(Deserialize)]
struct Reserva {
    nome: String,
    codigo: String,
}

fn ler_codigo(texto: &str) -> Result<CodigoDoServidor, Resposta> {
    CodigoDoServidor::ler(texto).map_err(|_| Resposta::erro(400, "codigo_invalido"))
}

/// `POST /v1/nomes {nome, codigo}`: reserva com a cota incluída do plano; sem
/// cota, começa a compra avulsa pela cobrança.
///
/// **A cota incluída não depende do Premium ligado** (2.0.6): quem tem
/// assinatura em vigor, concessão do administrador incluída, reserva os nomes
/// do plano mesmo com `--premium-ligado` desligado. Só a compra além do plano
/// (202 `url_de_pagamento`) exige a chave; sem ela, 403 `premium_em_breve`.
/// Sem assinatura a cota é zero, então cai na compra: com a chave desligada,
/// 403 como antes (depois de conferir o corpo, o nome e se está em uso).
fn reservar(servico: &Servico, pedido: &Pedido) -> Saida {
    let s = sessao(servico, pedido)?;
    let r: Reserva = ler(pedido)?;
    let nome = NomeDoServidor::ler(&r.nome).map_err(|erro| {
        Resposta::json(
            400,
            &json!({ "erro": "nome_invalido", "motivo": motivo(erro) }),
        )
    })?;
    let codigo = ler_codigo(&r.codigo)?;
    let agora = servico.relogio.agora();
    let mut banco = servico.banco();
    let tx = banco.transaction().map_err(interno)?;
    if nome_tomado(&tx, nome.as_str()).map_err(interno)? {
        return Err(Resposta::erro(409, "em_uso"));
    }
    let direitos = situacao(&tx, planos(servico), &s.chave_publica, agora)
        .map_err(interno)?
        .direitos;
    let incluidos: u32 = tx
        .query_row(
            "SELECT COUNT(*) FROM nomes WHERE conta = ?1 AND origem = 'incluido'
             AND estado != 'liberado'",
            params![s.chave_publica],
            |linha| linha.get(0),
        )
        .map_err(interno)?;
    if incluidos >= u32::from(direitos.nomes) {
        drop(tx);
        drop(banco);
        exigir_premium_ligado(servico)?;
        let conta = chave_da_conta(&s.chave_publica).ok_or_else(invalido)?;
        return match servico
            .cobranca
            .iniciar_compra_de_nome(&conta, nome.as_str())
        {
            Ok(url) => Ok(Resposta::json(202, &json!({ "url_de_pagamento": url.0 }))),
            Err(erro) => Err(erro_de_cobranca(&erro)),
        };
    }
    gravar_nome(
        &tx,
        &nome,
        &s.chave_publica,
        &codigo,
        "incluido",
        None,
        agora,
    )
    .map_err(interno)?;
    tx.commit().map_err(interno)?;
    Ok(Resposta::json(
        201,
        &json!({
            "nome": nome.as_str(),
            "codigo": codigo.to_string(),
            "origem": "incluido",
            "estado": "ativo",
        }),
    ))
}

/// Grava um nome ativo, por cima de um `liberado` se houver.
pub(crate) fn gravar_nome(
    banco: &Connection,
    nome: &NomeDoServidor,
    conta: &str,
    codigo: &CodigoDoServidor,
    origem: &str,
    vale_ate: Option<u64>,
    agora: u64,
) -> rusqlite::Result<()> {
    banco.execute(
        "INSERT INTO nomes (nome, conta, codigo_do_servidor, origem, estado, vale_ate, criado_em)
         VALUES (?1, ?2, ?3, ?4, 'ativo', ?5, ?6)
         ON CONFLICT(nome) DO UPDATE SET conta = ?2, codigo_do_servidor = ?3, origem = ?4,
             estado = 'ativo', guardado_ate = NULL, vale_ate = ?5, criado_em = ?6",
        params![
            nome.as_str(),
            conta,
            codigo.to_string(),
            origem,
            vale_ate,
            agora
        ],
    )?;
    Ok(())
}

#[derive(Deserialize)]
struct Apontamento {
    codigo: String,
}

/// `PUT /v1/nomes/{nome} {codigo}`: aponta um nome ativo da conta para outro
/// servidor.
fn apontar(servico: &Servico, pedido: &Pedido, texto: &str) -> Saida {
    let s = sessao(servico, pedido)?;
    let nome = NomeDoServidor::ler(texto).map_err(|_| Resposta::erro(404, "nao_encontrado"))?;
    let a: Apontamento = ler(pedido)?;
    let codigo = ler_codigo(&a.codigo)?;
    let mudou = servico
        .banco()
        .execute(
            "UPDATE nomes SET codigo_do_servidor = ?3
             WHERE nome = ?1 AND conta = ?2 AND estado = 'ativo'",
            params![nome.as_str(), s.chave_publica, codigo.to_string()],
        )
        .map_err(interno)?;
    if mudou == 0 {
        return Err(Resposta::erro(404, "nao_encontrado"));
    }
    ok(json!({ "nome": nome.as_str(), "codigo": codigo.to_string() }))
}

/// `DELETE /v1/nomes/{nome}`: a conta larga o nome, que fica livre na hora.
fn largar(servico: &Servico, pedido: &Pedido, texto: &str) -> Saida {
    let s = sessao(servico, pedido)?;
    let nome = NomeDoServidor::ler(texto).map_err(|_| Resposta::erro(404, "nao_encontrado"))?;
    let mudou = servico
        .banco()
        .execute(
            "UPDATE nomes SET estado = 'liberado', guardado_ate = NULL
             WHERE nome = ?1 AND conta = ?2 AND estado != 'liberado'",
            params![nome.as_str(), s.chave_publica],
        )
        .map_err(interno)?;
    if mudou == 0 {
        return Err(Resposta::erro(404, "nao_encontrado"));
    }
    ok(json!({}))
}

/// `GET /v1/resolver/{nome}`: público, com limite de taxa e cache curto →
/// `{nome, codigo, assinatura}`; 404 `nome_nao_encontrado` se o nome não está
/// ativo.
fn resolver(servico: &Servico, pedido: &Pedido, texto: &str) -> Saida {
    limitar_ip(
        servico,
        pedido,
        "resolver",
        servico.config.limites.resolver_por_ip,
    )?;
    let Some(chave) = &servico.config.plataforma.chave_do_servico else {
        return Err(Resposta::erro(503, "sem_chave_do_servico"));
    };
    let nao = || Resposta::erro(404, "nome_nao_encontrado").com_cache(CACHE_CURTO);
    let nome = NomeDoServidor::ler(texto).map_err(|_| nao())?;
    let codigo: Option<String> = servico
        .banco()
        .query_row(
            "SELECT codigo_do_servidor FROM nomes WHERE nome = ?1 AND estado = 'ativo'",
            params![nome.as_str()],
            |linha| linha.get(0),
        )
        .optional()
        .map_err(interno)?;
    let codigo = codigo
        .and_then(|texto| CodigoDoServidor::ler(&texto).ok())
        .ok_or_else(nao)?;
    let assinatura = nome_do_servidor::assinar_apontamento(chave.assinante(), &nome, &codigo);
    Ok(Resposta::json(
        200,
        &json!({ "nome": nome.as_str(), "codigo": codigo.to_string(), "assinatura": assinatura }),
    )
    .com_cache(CACHE_CURTO))
}

/// `GET /v1/nome-do-codigo/{codigo}`, **público**: o caminho de volta do
/// [`resolver`]. Dado o código de um servidor, o nome ativo que aponta para
/// ele, com a **mesma** assinatura do apontamento, para o app conferir pela
/// mesma função (`conferir_apontamento`).
///
/// Existe para a tela não mostrar IP (pedido do dono de 04/12, «nada de IP à
/// vista»): sob o nome de um servidor aparece o `seele://nome` dele, e quem
/// entrou por convite ou por código não sabe o nome. O código é identidade
/// pública (ADR 0069), e o nome que aponta para ele já é público pelo
/// `resolver`: nada de novo fica à vista. Com mais de um nome no mesmo
/// código, o mais antigo (no empate, o primeiro em ordem alfabética), para a
/// resposta não variar de um pedido a outro.
/// O limite por IP é o do `resolver`, a mesma porta.
fn nome_do_codigo(servico: &Servico, pedido: &Pedido, texto: &str) -> Saida {
    limitar_ip(
        servico,
        pedido,
        "resolver",
        servico.config.limites.resolver_por_ip,
    )?;
    let Some(chave) = &servico.config.plataforma.chave_do_servico else {
        return Err(Resposta::erro(503, "sem_chave_do_servico"));
    };
    let nao = || Resposta::erro(404, "nome_nao_encontrado").com_cache(CACHE_CURTO);
    let codigo = CodigoDoServidor::ler(texto).map_err(|_| nao())?;
    let nome: Option<String> = servico
        .banco()
        .query_row(
            "SELECT nome FROM nomes WHERE codigo_do_servidor = ?1 AND estado = 'ativo'
             ORDER BY criado_em, nome LIMIT 1",
            params![codigo.to_string()],
            |linha| linha.get(0),
        )
        .optional()
        .map_err(interno)?;
    let nome = nome
        .and_then(|texto| NomeDoServidor::ler(&texto).ok())
        .ok_or_else(nao)?;
    let assinatura = nome_do_servidor::assinar_apontamento(chave.assinante(), &nome, &codigo);
    let mut corpo =
        json!({ "nome": nome.as_str(), "codigo": codigo.to_string(), "assinatura": assinatura });
    // O selo do servidor vai junto, quando há: o app que já lê esta rota
    // ignora o campo (a leitura dele não recusa campo a mais).
    if let Some(selo) = selo_do_codigo(servico, &codigo)? {
        if let Some(campos) = corpo.as_object_mut() {
            campos.insert("selo".to_owned(), json!(selo.emitir(chave.assinante())));
        }
    }
    Ok(Resposta::json(200, &corpo).com_cache(CACHE_CURTO))
}

// ---------------------------------------------------------------- selo do servidor

/// O selo de um servidor, se ele tem direito a um agora
/// (`seele_proto::selo_do_servidor`, escolha do dono de 04/12): o brilho no
/// cartão dele na tela inicial do app.
///
/// **Quem ganha:** o servidor cujo código está ligado a uma conta com selo
/// ([`tipo_do_selo_da_conta`]), por um dos dois laços que o banco já guarda:
///
/// - um **nome `seele://` ativo** da conta apontando para o código (`nomes`);
/// - um **servidor da frota** de que a conta é titular, fora os apagados
///   (`servidores_na_vps`, o código que a frota informou).
///
/// O nome pode apontar para qualquer código (o código é público, ADR 0069):
/// um titular Premium que aponta o nome dele para um servidor alheio dá a
/// esse servidor o brilho. É a mesma confiança do próprio nome — o serviço
/// já publica «seele://nome é este servidor» —, e o efeito é só desenho. Com
/// mais de uma conta ligada, vale o primeiro selo na ordem de [`melhor_selo`].
fn selo_do_codigo(
    servico: &Servico,
    codigo: &CodigoDoServidor,
) -> Result<Option<SeloDoServidor>, Resposta> {
    let agora = servico.relogio.agora();
    let banco = servico.banco();
    let mut consulta = banco
        .prepare(
            "SELECT conta FROM nomes WHERE codigo_do_servidor = ?1 AND estado = 'ativo'
             UNION
             SELECT conta_titular FROM servidores_na_vps
             WHERE codigo_do_servidor = ?1 AND estado != 'apagado'",
        )
        .map_err(interno)?;
    let contas: Vec<String> = consulta
        .query_map(params![codigo.to_string()], |linha| linha.get(0))
        .and_then(Iterator::collect)
        .map_err(interno)?;
    drop(consulta);
    let mut tipos = Vec::new();
    for conta in contas {
        // O que o dono escolheu mostrar (`efeitos.rs`): o selo sai rebaixado,
        // sem o efeito que ele desligou.
        let Some(tipo) =
            tipo_do_selo_da_conta(&banco, planos(servico), &conta, agora).map_err(interno)?
        else {
            continue;
        };
        let (efeitos, _) = crate::efeitos::da_conta(&banco, &conta).map_err(interno)?;
        if let Some(visivel) = crate::efeitos::visivel(tipo, efeitos) {
            tipos.push(visivel);
        }
    }
    Ok(melhor_selo(&tipos).map(|tipo| SeloDoServidor::novo(codigo, tipo, agora)))
}

/// Entre os selos das contas ligadas a um servidor, o que ele leva: o de
/// maior valor, na ordem «Premium · Beta tester», «Premium», e depois
/// qualquer outro. Uma função à parte para quem acrescentar um tipo ter um
/// lugar só para dizer onde ele entra.
fn melhor_selo(tipos: &[TipoDoSelo]) -> Option<TipoDoSelo> {
    const ORDEM: [TipoDoSelo; 3] = [
        TipoDoSelo::PremiumBeta,
        TipoDoSelo::Premium,
        TipoDoSelo::Beta,
    ];
    ORDEM
        .into_iter()
        .find(|tipo| tipos.contains(tipo))
        .or_else(|| tipos.first().copied())
}

/// `GET /v1/selo-do-servidor/{codigo}`, **público** → `{selo, codigo,
/// valido_ate}`; 404 `sem_selo`. O selo de um servidor sem nome `seele://`
/// (o `nome-do-codigo` já o leva quando há nome). O código é identidade
/// pública, e o selo só diz o que o brilho já mostra a quem vê o cartão.
/// Limite por IP próprio, do tamanho do do `resolver`.
fn selo_do_servidor(servico: &Servico, pedido: &Pedido, texto: &str) -> Saida {
    limitar_ip(
        servico,
        pedido,
        "selo-do-servidor",
        servico.config.limites.resolver_por_ip,
    )?;
    let Some(chave) = &servico.config.plataforma.chave_do_servico else {
        return Err(Resposta::erro(503, "sem_chave_do_servico"));
    };
    let nao = || Resposta::erro(404, "sem_selo").com_cache(CACHE_CURTO);
    let codigo = CodigoDoServidor::ler(texto).map_err(|_| nao())?;
    let selo = selo_do_codigo(servico, &codigo)?.ok_or_else(nao)?;
    Ok(Resposta::json(
        200,
        &json!({
            "selo": selo.emitir(chave.assinante()),
            "codigo": codigo.to_string(),
            "valido_ate": selo.valido_ate,
        }),
    )
    .com_cache(CACHE_CURTO))
}

// ---------------------------------------------------------------- credencial

/// `POST /v1/credencial` → `{credencial, vale_ate}`; 403 `sem_direito`.
fn credencial(servico: &Servico, pedido: &Pedido) -> Saida {
    let s = sessao(servico, pedido)?;
    let Some(chave) = &servico.config.plataforma.chave_do_servico else {
        return Err(Resposta::erro(503, "sem_chave_do_servico"));
    };
    let agora = servico.relogio.agora();
    let direitos = situacao(&servico.banco(), planos(servico), &s.chave_publica, agora)
        .map_err(interno)?
        .direitos;
    if !direitos.algum() {
        return Err(Resposta::erro(403, "sem_direito"));
    }
    let conta = chave_da_conta(&s.chave_publica).ok_or_else(invalido)?;
    let credencial = CredencialPremium::nova(conta.0, direitos, agora);
    ok(json!({
        "credencial": credencial.emitir(chave.assinante()),
        "vale_ate": credencial.vale_ate,
    }))
}

// ---------------------------------------------------------------- selo do perfil

/// **Qual selo uma conta tem agora**, ou `None`: a regra única do selo do
/// perfil (`POST /v1/selo`) e do selo dos servidores ligados à conta
/// ([`selo_do_codigo`]). Só o titular de uma assinatura que vale e dá algum
/// direito; com a marca de beta tester, «Premium · Beta tester».
pub(crate) fn tipo_do_selo_da_conta(
    banco: &Connection,
    planos: &Planos,
    conta: &str,
    agora: u64,
) -> rusqlite::Result<Option<TipoDoSelo>> {
    let situacao = situacao(banco, planos, conta, agora)?;
    let titular = situacao.da_familia.is_none()
        && situacao.propria.as_ref().is_some_and(|a| a.vale(agora))
        && situacao.direitos.algum();
    // A turma beta (desenho da turma beta, seção 1): com Premium de titular,
    // «Premium · Beta tester»; sem ele (membro de família e carência
    // incluídos), «Beta tester». A isenção do uso justo não entra no selo.
    let turma = e_beta_tester(banco, conta)?;
    Ok(match (titular, turma) {
        (true, true) => Some(TipoDoSelo::PremiumBeta),
        (true, false) => Some(TipoDoSelo::Premium),
        (false, true) => Some(TipoDoSelo::Beta),
        (false, false) => None,
    })
}

/// `POST /v1/selo` → `{selo, tipo, valido_ate}`; 403 `sem_selo`.
///
/// O selo «Premium» (ou «Premium · Beta tester», com a marca de
/// [`e_beta_tester`]) que o app põe no perfil que publica nos servidores
/// (`seele_proto::selo_do_perfil`). **Só o titular** de uma assinatura
/// própria que vale e dá algum direito: o membro de uma família ganha as
/// chamadas do titular, e não o selo — quem paga é quem aparece como
/// Premium **(escolha do coordenador)**. A chave geral não entra, como na
/// credencial: com ela desligada, só a concessão do administrador chega aqui.
fn selo(servico: &Servico, pedido: &Pedido) -> Saida {
    let s = sessao(servico, pedido)?;
    let Some(chave) = &servico.config.plataforma.chave_do_servico else {
        return Err(Resposta::erro(503, "sem_chave_do_servico"));
    };
    let agora = servico.relogio.agora();
    let banco = servico.banco();
    let tipo = tipo_do_selo_da_conta(&banco, planos(servico), &s.chave_publica, agora)
        .map_err(interno)?
        .ok_or_else(|| Resposta::erro(403, "sem_selo"))?;
    drop(banco);
    let conta = chave_da_conta(&s.chave_publica).ok_or_else(invalido)?;
    let selo = SeloDoPerfil::novo(&conta.0, tipo, agora);
    ok(json!({
        "selo": selo.emitir(chave.assinante()),
        "tipo": tipo.texto(),
        "valido_ate": selo.valido_ate,
    }))
}

// ---------------------------------------------------------------- servidores na VPS

/// O JSON guardado em `aparencia_pendente`, lido de volta.
pub(crate) fn aparencia_em_json(texto: Option<String>) -> Option<Value> {
    texto.and_then(|texto| serde_json::from_str(&texto).ok())
}

/// `GET /v1/servidores-na-vps` → `{servidores:[{id, codigo_do_servidor,
/// estado, aparencia_pendente?, aparencia_atual?, mods_pendente?,
/// mods_atuais?}]}`: os servidores de que a conta é titular, menos os
/// apagados. `aparencia_atual` (2.0.5): o que o servidor tem de fato, ver
/// [`crate::aparencia_real`]; os MODs (2.0.6), [`crate::mods_pelo_painel`].
fn servidores_na_vps(servico: &Servico, pedido: &Pedido) -> Saida {
    let s = sessao(servico, pedido)?;
    let banco = servico.banco();
    let mut consulta = banco
        .prepare(
            "SELECT id, codigo_do_servidor, estado, aparencia_pendente, aparencia_atual,
                    mods_pendente, mods_atuais
             FROM servidores_na_vps
             WHERE conta_titular = ?1 AND estado != 'apagado' ORDER BY criado_em, id",
        )
        .map_err(interno)?;
    let servidores: Vec<Value> = consulta
        .query_map(params![s.chave_publica], |linha| {
            let mut servidor = json!({
                "id": linha.get::<_, String>(0)?,
                "codigo_do_servidor": linha.get::<_, Option<String>>(1)?,
                "estado": linha.get::<_, String>(2)?,
            });
            if let Some(aparencia) = aparencia_em_json(linha.get(3)?) {
                if let Some(campos) = servidor.as_object_mut() {
                    campos.insert("aparencia_pendente".to_owned(), aparencia);
                }
            }
            if let Some(atual) = crate::aparencia_real::aparencia_atual_em_json(linha.get(4)?) {
                if let Some(campos) = servidor.as_object_mut() {
                    campos.insert("aparencia_atual".to_owned(), atual);
                }
            }
            for (coluna, campo) in [(5, "mods_pendente"), (6, "mods_atuais")] {
                if let Some(valor) = crate::mods_pelo_painel::em_json(linha.get(coluna)?) {
                    if let Some(campos) = servidor.as_object_mut() {
                        campos.insert(campo.to_owned(), valor);
                    }
                }
            }
            Ok(servidor)
        })
        .map_err(interno)?
        .collect::<rusqlite::Result<_>>()
        .map_err(interno)?;
    ok(json!({ "servidores": servidores }))
}

/// `POST /v1/servidores-na-vps/{id}/aparencia`: guarda a ordem de aparência
/// que o navegador do dono assinou, para a frota aplicar. O serviço não a lê
/// nem a confere (a chave de dono é do grupo, não da conta): só guarda um
/// objeto JSON, do titular, com a `imagem` e o `banner` (data URL em base64)
/// de até [`crate::http::TETO_DA_IMAGEM_DO_SERVIDOR`] cada (2.0.5; antes, o
/// corpo todo tinha 512 KiB). Maior: 413 `imagem_grande_demais`.
fn aparencia(servico: &Servico, pedido: &Pedido, id: &str) -> Saida {
    let s = sessao(servico, pedido)?;
    let ordem: Value = ler(pedido)?;
    if !ordem.is_object() {
        return Err(invalido());
    }
    for campo in ["imagem", "banner"] {
        let grande = ordem
            .get(campo)
            .and_then(Value::as_str)
            .and_then(crate::aparencia_real::bytes_da_data_url)
            .is_some_and(|n| n > crate::http::TETO_DA_IMAGEM_DO_SERVIDOR);
        if grande {
            return Err(Resposta::erro(413, "imagem_grande_demais"));
        }
    }
    let mudou = servico
        .banco()
        .execute(
            "UPDATE servidores_na_vps SET aparencia_pendente = ?3, atualizado_em = ?4
             WHERE id = ?1 AND conta_titular = ?2 AND estado != 'apagado'",
            params![
                id,
                s.chave_publica,
                ordem.to_string(),
                servico.relogio.agora()
            ],
        )
        .map_err(interno)?;
    if mudou == 0 {
        return Err(Resposta::erro(404, "nao_encontrado"));
    }
    ok(json!({}))
}

// ---------------------------------------------------------------- o relógio dos direitos

/// Anda os estados que dependem do tempo. Roda junto com a limpeza.
///
/// - assinatura `ativa` que passou de `ate` → `em_carencia` por
///   `carencia_dias`; `em_carencia` que passou da carência → `encerrada`;
/// - nome incluído de conta sem assinatura que valha, ou nome com `vale_ate`
///   vencido → `guardado` por `carencia_dias`; nome incluído guardado cuja
///   conta voltou a ter assinatura → `ativo` de novo; guardado que passou da
///   guarda → `liberado`.
pub(crate) fn manter(banco: &Connection, planos: &Planos, agora: u64) -> rusqlite::Result<()> {
    let carencia = planos.carencia_segundos();
    banco.execute(
        "UPDATE assinaturas SET estado = 'em_carencia', carencia_ate = ate + ?2
         WHERE estado = 'ativa' AND ate IS NOT NULL AND ate <= ?1",
        params![agora, carencia],
    )?;
    banco.execute(
        "UPDATE assinaturas SET estado = 'encerrada'
         WHERE estado = 'em_carencia' AND carencia_ate <= ?1",
        params![agora],
    )?;
    const COM_ASSINATURA: &str = "EXISTS (SELECT 1 FROM assinaturas a WHERE a.conta = nomes.conta
         AND a.estado = 'ativa' AND (a.ate IS NULL OR a.ate > ?1))";
    banco.execute(
        &format!(
            "UPDATE nomes SET estado = 'guardado', guardado_ate = ?1 + ?2
             WHERE estado = 'ativo' AND origem = 'incluido' AND NOT {COM_ASSINATURA}"
        ),
        params![agora, carencia],
    )?;
    banco.execute(
        "UPDATE nomes SET estado = 'guardado', guardado_ate = ?1 + ?2
         WHERE estado = 'ativo' AND vale_ate IS NOT NULL AND vale_ate <= ?1",
        params![agora, carencia],
    )?;
    banco.execute(
        &format!(
            "UPDATE nomes SET estado = 'ativo', guardado_ate = NULL
             WHERE estado = 'guardado' AND origem = 'incluido' AND {COM_ASSINATURA}"
        ),
        params![agora],
    )?;
    banco.execute(
        "UPDATE nomes SET estado = 'liberado', guardado_ate = NULL
         WHERE estado = 'guardado' AND guardado_ate <= ?1",
        params![agora],
    )?;
    Ok(())
}

/// O que sai no `GET /v1/exportar` sobre a plataforma.
/// **Esta conta é beta tester?** A marca que o administrador dá
/// (`seele-contas conceder --email … --beta`) e tira (`revogar --beta`), na
/// tabela `beta_testers`. `conta` é a chave pública em base64url, como em
/// `contas`.
///
/// Quem lê: a rota interna da frota (`titular_beta`, que tira o uso justo de
/// tráfego dos servidores do titular), o `GET /v1/plano` (`beta_tester`) e o
/// selo do perfil.
///
/// # Errors
///
/// O erro do SQLite.
pub fn e_beta_tester(banco: &Connection, conta: &str) -> rusqlite::Result<bool> {
    banco.query_row(
        "SELECT COUNT(*) > 0 FROM beta_testers WHERE conta = ?1",
        params![conta],
        |linha| linha.get(0),
    )
}

/// **Os servidores desta conta na VPS estão isentos do uso justo?** Desde a
/// 2.0.3, a isenção é uma coluna da turma (`beta_testers.isento_uso_justo`)
/// que só o administrador dá (`seele-contas conceder --beta`, sem
/// `--sem-isencao`); quem entra por convite não a tem. A rota interna da
/// frota a entrega no campo `titular_beta`, que mantém o nome de antes.
///
/// # Errors
///
/// O banco.
pub fn e_isento_do_uso_justo(banco: &Connection, conta: &str) -> rusqlite::Result<bool> {
    banco.query_row(
        "SELECT COUNT(*) > 0 FROM beta_testers WHERE conta = ?1 AND isento_uso_justo = 1",
        params![conta],
        |linha| linha.get(0),
    )
}

pub(crate) fn exportar(banco: &Connection, conta: &str) -> rusqlite::Result<Value> {
    let mut consulta = banco.prepare(
        "SELECT plano, estado, origem, desde, ate, carencia_ate FROM assinaturas
         WHERE conta = ?1 ORDER BY id",
    )?;
    let assinaturas: Vec<Value> = consulta
        .query_map(params![conta], |linha| {
            Ok(json!({
                "plano": linha.get::<_, String>(0)?,
                "estado": linha.get::<_, String>(1)?,
                "origem": linha.get::<_, String>(2)?,
                "desde": linha.get::<_, u64>(3)?,
                "ate": linha.get::<_, Option<u64>>(4)?,
                "carencia_ate": linha.get::<_, Option<u64>>(5)?,
            }))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(json!({
        "assinaturas": assinaturas,
        "nomes": nomes_da_conta(banco, conta)?,
        "beta_tester": e_beta_tester(banco, conta)?,
        "beta": crate::beta::exportar(banco, conta)?,
        "efeitos": crate::efeitos::exportar(banco, conta)?,
    }))
}
