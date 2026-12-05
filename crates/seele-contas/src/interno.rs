//! A rota interna da frota (desenho de hospedagem, nomes e Premium, pedaços B
//! e C): o controlador da frota grava em `servidores_na_vps` e lê se cada
//! servidor ainda está bancado.
//!
//! O contrato, aprovado pelo coordenador em 03/12:
//!
//! - `PUT /interno/v1/servidores-na-vps/{id}` (id: 32 hex minúsculos, sorteado
//!   pela frota), corpo `{conta_titular: hex64, codigo_do_servidor:
//!   "XXXXX-…"|null, host_da_frota, estado: criando|no_ar|dormindo|apagado,
//!   bancado_por: {assinatura_de: hex64}|{contribuicoes: true}}` → 204,
//!   idempotente.
//! - `GET /interno/v1/servidores-na-vps` → `{servidores:[{id, conta_titular,
//!   estado, bancado, titular_beta, sem_bancar_desde, aparencia_pendente?}]}`.
//!   `titular_beta` (desde a 2.0.2): os servidores do titular não têm o uso
//!   justo de tráfego. **Desde a 2.0.3 ele é a isenção**
//!   (`plataforma::e_isento_do_uso_justo`), e não «está na turma beta»: quem
//!   entra na turma por convite não a tem. O nome fica (a frota implantada o
//!   lê); nas linhas de antes o valor é o mesmo, porque a isenção nasceu em 1
//!   para elas. Um `titular_isento` com o nome certo fica para quando a frota
//!   for reimplantada. Uma frota de antes da 2.0.2 ignora o campo.
//! - A aparência real (2.0.5): `PUT /interno/v1/imagens-de-servidor/{sha256}`
//!   e `PUT /interno/v1/servidores-na-vps/{id}/aparencia-atual`. Ver
//!   [`crate::aparencia_real`]. Um servidor que vira `apagado` perde a
//!   aparência real.
//! - **Autenticação:** `Seele-Frota-Carimbo` (segundos Unix, ±300 s do
//!   relógio do serviço) e `Seele-Frota-Assinatura` = base64url sem `=` da
//!   Ed25519 da frota sobre `seele/frota/interno/v1\n` ‖ MÉTODO ‖ `\n` ‖
//!   caminho (sem a consulta) ‖ `\n` ‖ carimbo (o texto do cabeçalho) ‖ `\n`
//!   ‖ SHA-256 do corpo (32 bytes crus; o do corpo vazio no GET).
//! - A chave pública da frota vem por `--chave-da-frota <hex64>`; sem ela,
//!   tudo em `/interno/` responde 404.
//!
//! Quando um servidor passa a `dormindo`, o titular recebe um e-mail com a
//! data em que ele vira `apagado` (agora + `carencia_dias`).

use rusqlite::{params, Connection, OptionalExtension as _};
use serde::Deserialize;
use serde_json::json;

use seele_proto::codigo_do_servidor::CodigoDoServidor;

use crate::aparencia_real;
use crate::correio::{data_brasilia, textos};
use crate::cripto;
use crate::http::{Pedido, Resposta};
use crate::plataforma::aparencia_em_json;
use crate::rotas::{interno, invalido, ler, Saida};
use crate::servico::{enfileirar, Servico};

/// O rótulo da mensagem que a frota assina.
pub(crate) const ROTULO: &[u8] = b"seele/frota/interno/v1\n";

/// Quanto o carimbo pode se afastar do relógio do serviço, em segundos.
pub(crate) const FOLGA: u64 = 300;

const PREFIXO: &str = "/interno/v1/servidores-na-vps";
const ATUAL: &str = "/aparencia-atual";
const MODS_ATUAIS: &str = "/mods-atuais";
const IMAGENS: &str = "/interno/v1/imagens-de-servidor/";

/// O roteador interno. `None`: a rota não é dele.
pub(crate) fn atender(servico: &Servico, pedido: &Pedido) -> Option<Saida> {
    if !pedido.caminho.starts_with("/interno/") {
        return None;
    }
    let Some(chave) = servico.config.plataforma.chave_da_frota else {
        return Some(Err(Resposta::erro(404, "nao_encontrado")));
    };
    if let Err(resposta) = autenticar(servico, pedido, &chave) {
        return Some(Err(resposta));
    }
    let caminho = pedido.caminho.as_str();
    Some(match pedido.metodo.as_str() {
        "GET" if caminho == PREFIXO => listar(servico),
        // A aparência real (2.0.5), antes do PUT genérico, que leria
        // `{id}/aparencia-atual` como id.
        "PUT" if caminho.starts_with(IMAGENS) => {
            aparencia_real::gravar_imagem(servico, pedido, &caminho[IMAGENS.len()..])
        }
        "PUT" if caminho.starts_with(PREFIXO) && caminho.ends_with(ATUAL) => {
            match caminho
                .get(PREFIXO.len()..caminho.len() - ATUAL.len())
                .and_then(|resto| resto.strip_prefix('/'))
                .filter(|id| id_valido(id))
            {
                Some(id) => aparencia_real::gravar_aparencia_atual(servico, pedido, id),
                None => Err(Resposta::erro(404, "nao_encontrado")),
            }
        }
        // Os MODs reais (2.0.6), também antes do PUT genérico.
        "PUT" if caminho.starts_with(PREFIXO) && caminho.ends_with(MODS_ATUAIS) => {
            match caminho
                .get(PREFIXO.len()..caminho.len() - MODS_ATUAIS.len())
                .and_then(|resto| resto.strip_prefix('/'))
                .filter(|id| id_valido(id))
            {
                Some(id) => crate::mods_pelo_painel::gravar_mods_atuais(servico, pedido, id),
                None => Err(Resposta::erro(404, "nao_encontrado")),
            }
        }
        "PUT" if caminho.starts_with(PREFIXO) && caminho.len() > PREFIXO.len() => {
            match caminho
                .get(PREFIXO.len()..)
                .and_then(|resto| resto.strip_prefix('/'))
            {
                Some(id) => gravar(servico, pedido, id),
                None => Err(Resposta::erro(404, "nao_encontrado")),
            }
        }
        _ => Err(Resposta::erro(404, "nao_encontrado")),
    })
}

/// A mensagem que a frota assina.
pub(crate) fn mensagem(metodo: &str, caminho: &str, carimbo: &str, corpo: &[u8]) -> Vec<u8> {
    let mut mensagem = Vec::with_capacity(ROTULO.len() + caminho.len() + 64);
    mensagem.extend_from_slice(ROTULO);
    mensagem.extend_from_slice(metodo.as_bytes());
    mensagem.push(b'\n');
    mensagem.extend_from_slice(caminho.as_bytes());
    mensagem.push(b'\n');
    mensagem.extend_from_slice(carimbo.as_bytes());
    mensagem.push(b'\n');
    mensagem.extend_from_slice(&cripto::sha256(corpo));
    mensagem
}

fn autenticar(servico: &Servico, pedido: &Pedido, chave: &[u8; 32]) -> Result<(), Resposta> {
    let nao = || Resposta::erro(401, "frota_nao_autorizada");
    let (carimbo, assinatura) = pedido.frota.as_ref().ok_or_else(nao)?;
    let instante: u64 = carimbo.parse().map_err(|_| nao())?;
    if instante.abs_diff(servico.relogio.agora()) > FOLGA {
        return Err(nao());
    }
    // Sem `=`, como a frota manda; com `=`, por tolerância.
    let assinatura: [u8; 64] = cripto::de_b64_exato(assinatura.trim_end_matches('='), 64)
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or_else(nao)?;
    let mensagem = mensagem(&pedido.metodo, &pedido.caminho, carimbo, &pedido.corpo);
    if cripto::assinatura_confere(chave, &mensagem, &assinatura) {
        Ok(())
    } else {
        Err(nao())
    }
}

/// 64 caracteres hexadecimais (qualquer caixa) → 32 bytes.
fn de_hex64(texto: &str) -> Option<[u8; 32]> {
    seele_proto::codigo_do_servidor::impressao_de_hex(texto)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A conta guardada (base64url) em hex, como a frota a escreve.
fn conta_em_hex(chave_publica: &str) -> String {
    cripto::de_b64_exato(chave_publica, 32)
        .map(|bytes| hex(&bytes))
        .unwrap_or_default()
}

#[derive(Deserialize)]
#[serde(untagged)]
enum BancadoPor {
    Assinatura { assinatura_de: String },
    Contribuicoes { contribuicoes: bool },
}

#[derive(Deserialize)]
struct Gravar {
    conta_titular: String,
    codigo_do_servidor: Option<String>,
    host_da_frota: String,
    estado: String,
    bancado_por: BancadoPor,
}

fn id_valido(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn host_valido(host: &str) -> bool {
    (1..=64).contains(&host.len())
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b':'))
}

/// `PUT /interno/v1/servidores-na-vps/{id}` → 204.
fn gravar(servico: &Servico, pedido: &Pedido, id: &str) -> Saida {
    if !id_valido(id) {
        return Err(invalido());
    }
    let g: Gravar = ler(pedido)?;
    let titular = cripto::b64(&de_hex64(&g.conta_titular).ok_or_else(invalido)?);
    let codigo = match &g.codigo_do_servidor {
        Some(texto) => Some(
            CodigoDoServidor::ler(texto)
                .map_err(|_| invalido())?
                .to_string(),
        ),
        None => None,
    };
    if !host_valido(&g.host_da_frota)
        || !matches!(
            g.estado.as_str(),
            "criando" | "no_ar" | "dormindo" | "apagado"
        )
    {
        return Err(invalido());
    }
    let bancado_por = match &g.bancado_por {
        BancadoPor::Assinatura { assinatura_de } => format!(
            "assinatura:{}",
            cripto::b64(&de_hex64(assinatura_de).ok_or_else(invalido)?)
        ),
        BancadoPor::Contribuicoes {
            contribuicoes: true,
        } => "contribuicoes".to_owned(),
        BancadoPor::Contribuicoes {
            contribuicoes: false,
        } => return Err(invalido()),
    };
    let agora = servico.relogio.agora();
    let mut banco = servico.banco();
    let tx = banco.transaction().map_err(interno)?;
    let antes: Option<String> = tx
        .query_row(
            "SELECT estado FROM servidores_na_vps WHERE id = ?1",
            params![id],
            |linha| linha.get(0),
        )
        .optional()
        .map_err(interno)?;
    tx.execute(
        "INSERT INTO servidores_na_vps (id, conta_titular, codigo_do_servidor, host_da_frota,
             estado, bancado_por, criado_em, atualizado_em)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)
         ON CONFLICT(id) DO UPDATE SET conta_titular = ?2, codigo_do_servidor = ?3,
             host_da_frota = ?4, estado = ?5, bancado_por = ?6, atualizado_em = ?7,
             aparencia_atual = CASE WHEN ?5 = 'apagado' THEN NULL ELSE aparencia_atual END,
             mods_atuais = CASE WHEN ?5 = 'apagado' THEN NULL ELSE mods_atuais END,
             mods_pendente = CASE WHEN ?5 = 'apagado' THEN NULL ELSE mods_pendente END",
        params![
            id,
            titular,
            codigo,
            g.host_da_frota,
            g.estado,
            bancado_por,
            agora
        ],
    )
    .map_err(interno)?;
    // O aviso sai uma vez por adormecimento: um PUT repetido não manda outro.
    if g.estado == "dormindo" && antes.as_deref() != Some("dormindo") {
        let email: Option<String> = tx
            .query_row(
                "SELECT email FROM contas WHERE chave_publica = ?1",
                params![titular],
                |linha| linha.get(0),
            )
            .optional()
            .map_err(interno)?;
        if let Some(email) = email {
            let apagado_em = agora + servico.config.plataforma.planos.carencia_segundos();
            let servidor = codigo.as_deref().unwrap_or("(ainda sem código)");
            enfileirar(
                &tx,
                &textos::servidor_dormindo(&email, servidor, &data_brasilia(apagado_em)),
                agora,
            )
            .map_err(interno)?;
        }
    }
    tx.commit().map_err(interno)?;
    // O servidor nasceu, mudou de estado ou de código: a tela inicial e o
    // painel do titular ficam sabendo (`crate::eventos`).
    servico.sinos.tocar(&titular);
    Ok(Resposta::vazia())
}

/// Se a conta tem uma assinatura que vale agora, e até quando valeu a última
/// que acabou.
fn bancado_pela_assinatura(
    banco: &Connection,
    conta: &str,
    agora: u64,
) -> rusqlite::Result<(bool, Option<u64>)> {
    banco.query_row(
        "SELECT
             COALESCE(MAX(estado = 'ativa' AND (ate IS NULL OR ate > ?2)), 0),
             MAX(CASE WHEN ate IS NOT NULL AND ate <= ?2 THEN ate END)
         FROM assinaturas WHERE conta = ?1",
        params![conta, agora],
        |linha| Ok((linha.get(0)?, linha.get(1)?)),
    )
}

fn bancado_pelas_contribuicoes(
    banco: &Connection,
    servidor: &str,
    agora: u64,
) -> rusqlite::Result<(bool, Option<u64>)> {
    banco.query_row(
        "SELECT COALESCE(MAX(desde <= ?2 AND ate > ?2), 0), MAX(CASE WHEN ate <= ?2 THEN ate END)
         FROM contribuicoes WHERE servidor = ?1",
        params![servidor, agora],
        |linha| Ok((linha.get(0)?, linha.get(1)?)),
    )
}

/// `GET /interno/v1/servidores-na-vps`. `bancado`: o titular (ou quem
/// `bancado_por` diz) tem assinatura que vale, ou há contribuição ativa.
/// `sem_bancar_desde`: com `bancado` falso, o fim do último direito que
/// bancava o servidor, ou a criação dele se nunca houve.
fn listar(servico: &Servico) -> Saida {
    let agora = servico.relogio.agora();
    let banco = servico.banco();
    type Linha = (
        String,
        String,
        String,
        String,
        Option<String>,
        u64,
        Option<String>,
    );
    let linhas: Vec<Linha> = {
        let mut consulta = banco
            .prepare(
                "SELECT id, conta_titular, estado, bancado_por, aparencia_pendente, criado_em,
                        mods_pendente
                 FROM servidores_na_vps ORDER BY criado_em, id",
            )
            .map_err(interno)?;
        let linhas = consulta
            .query_map([], |linha| {
                Ok((
                    linha.get(0)?,
                    linha.get(1)?,
                    linha.get(2)?,
                    linha.get(3)?,
                    linha.get(4)?,
                    linha.get(5)?,
                    linha.get(6)?,
                ))
            })
            .map_err(interno)?;
        linhas.collect::<rusqlite::Result<_>>().map_err(interno)?
    };
    let mut servidores = Vec::with_capacity(linhas.len());
    for (id, titular, estado, bancado_por, aparencia, criado_em, mods) in linhas {
        let mut contas = vec![titular.clone()];
        if let Some(outra) = bancado_por.strip_prefix("assinatura:") {
            if outra != titular {
                contas.push(outra.to_owned());
            }
        }
        let mut bancado = false;
        let mut fim = None::<u64>;
        for conta in &contas {
            let (vale, ultimo) = bancado_pela_assinatura(&banco, conta, agora).map_err(interno)?;
            bancado |= vale;
            fim = fim.max(ultimo);
        }
        let (vale, ultimo) = bancado_pelas_contribuicoes(&banco, &id, agora).map_err(interno)?;
        bancado |= vale;
        fim = fim.max(ultimo);
        let mut servidor = json!({
            "id": id,
            "conta_titular": conta_em_hex(&titular),
            "estado": estado,
            "bancado": bancado,
            "titular_beta": crate::plataforma::e_isento_do_uso_justo(&banco, &titular).map_err(interno)?,
            "sem_bancar_desde": if bancado { None } else { Some(fim.unwrap_or(criado_em).max(criado_em)) },
        });
        if let Some(aparencia) = aparencia_em_json(aparencia) {
            if let Some(campos) = servidor.as_object_mut() {
                campos.insert("aparencia_pendente".to_owned(), aparencia);
            }
        }
        if let Some(mods) = crate::mods_pelo_painel::em_json(mods) {
            if let Some(campos) = servidor.as_object_mut() {
                campos.insert("mods_pendente".to_owned(), mods);
            }
        }
        servidores.push(servidor);
    }
    Ok(Resposta::json(200, &json!({ "servidores": servidores })))
}
