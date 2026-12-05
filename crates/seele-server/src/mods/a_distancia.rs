//! **O dono muda os MODs deste servidor à distância** (protocolo 19, SEELE
//! 2.0.5; a forma em [`seele_proto::conjunto_de_mods`]).
//!
//! Até a 2.0.4 só a janela que hospeda mudava o conjunto, gravando direto no
//! banco. Um servidor longe dela (a frota do SEELE, uma VPS própria) não
//! tinha caminho nenhum, e o dono lia «Só o dono do servidor pode alterar os
//! mods». Aqui o servidor recebe do dono **qual MOD, de que versão e quais
//! bytes**, busca no catálogo assinado o que ainda não tem e aplica, num ato,
//! como o SALVAR da janela.
//!
//! # A ordem, e ela é o contrato
//!
//! 1. Só o dono declarado (quem chama confere, pela sessão).
//! 2. Um pedido por vez neste servidor.
//! 3. Tudo o que falta é baixado e conferido **antes** da primeira escrita no
//!    banco: o catálogo pela assinatura contra a chave embutida, a lista de
//!    revogações também, o plano pelo `planejar` do app, o hash pedido contra
//!    o publicado, os bytes contra o hash do conjunto, e só então o disco,
//!    pela estufa de [`super::instalar::instalar_de_pasta`] (uma cópia que
//!    falha no meio não deixa no cache uma pasta cujo nome mente).
//! 4. Cada manifesto é conferido: o MOD incorporado, a metade de servidor que
//!    não roda num servidor cego.
//! 5. O banco, numa transação ([`crate::persistence::mods::definir_conjunto`]),
//!    com a base conferida de novo sob o cadeado; e a resposta vai à fila da
//!    sessão **ainda com o cadeado na mão**, para chegar antes da queda
//!    `ModsMudaram` (a sessão a escreve antes de se despedir).
//!
//! Uma recusa em qualquer passo não muda o conjunto. Um pacote baixado e não
//! usado fica no cache por hash, como todo pacote: são bytes conferidos, e a
//! varredura do cache é a de sempre.
//!
//! # Por que pelo catálogo, e não pelo fio
//!
//! Os bytes poderiam vir do app do dono, mas aí o servidor teria de acreditar
//! no que o cliente diz que o catálogo publicou. Pelo catálogo ele confere
//! sozinho, com a mesma chave que o app compila (`apps/seele-app/chaves/mods.pub`).
//! E a unidade da frota (`seele-cego@.service`) deixa a saída HTTPS: só
//! `RestrictAddressFamilies`, sem `IPAddressDeny`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use seele_proto::conjunto_de_mods::{ModDoConjunto, RecusaDoConjunto};
use seele_proto::control::ServerMessage;
use seele_proto::mods::Manifest;
use seele_sessao::catalogo::{self, FalhaNoCatalogo};

/// A chave pública do catálogo de MODs, a mesma que o app e a página
/// compilam (`apps/seele-app/chaves/mods.pub`). Nunca uma chave que venha
/// junto do arquivo.
pub const CHAVE_DO_CATALOGO: &str = include_str!("../../../../apps/seele-app/chaves/mods.pub");

/// Quanto cada busca no catálogo pode levar. O do app é o mesmo.
const PRAZO_DA_BUSCA: Duration = Duration::from_secs(20);

/// O maior arquivo que se aceita do catálogo, contado enquanto chega.
const TETO_DO_ARQUIVO: usize = 16 * 1024 * 1024;

/// O maior pacote inteiro, somados os arquivos.
const TETO_DO_PACOTE: usize = 64 * 1024 * 1024;

/// De onde o servidor busca os MODs: o endereço e a chave que confere.
///
/// **Não há flag para trocar.** O padrão é o catálogo do SEELE com a chave
/// embutida; só os testes montam outra fonte, pelo [`crate::ServerConfig`]. Um
/// endereço que o operador pudesse trocar seria um endereço que alguém troca
/// por ele (a mesma regra de `seele_sessao::catalogo::ENDERECO`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FonteDoCatalogo {
    /// Sem a barra do fim, como [`catalogo::ENDERECO`].
    pub endereco: String,
    /// O conteúdo do `.pub` do minisign.
    pub chave: String,
}

impl Default for FonteDoCatalogo {
    fn default() -> Self {
        Self {
            endereco: catalogo::ENDERECO.to_owned(),
            chave: CHAVE_DO_CATALOGO.to_owned(),
        }
    }
}

/// O estado do conjunto à distância de um servidor: a fonte e a trava de um
/// pedido por vez.
#[derive(Debug, Default)]
pub struct ConjuntoADistancia {
    /// De onde buscar.
    pub fonte: FonteDoCatalogo,
    /// Há um pedido em andamento.
    ocupado: AtomicBool,
}

impl ConjuntoADistancia {
    /// Com esta fonte.
    #[must_use]
    pub fn com_a_fonte(fonte: FonteDoCatalogo) -> Self {
        Self {
            fonte,
            ocupado: AtomicBool::new(false),
        }
    }
}

/// A trava de um pedido por vez, solta ao sair do escopo.
struct Vez<'a>(&'a AtomicBool);

impl Drop for Vez<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// Uma recusa, com o MOD quando é de um.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recusa {
    /// Por quê.
    pub motivo: RecusaDoConjunto,
    /// Qual MOD, ou vazio.
    pub mod_id: String,
    /// A identidade de agora, na `ConjuntoMudou`.
    pub atual: String,
}

impl Recusa {
    fn de(motivo: RecusaDoConjunto, mod_id: &str) -> Self {
        Self {
            motivo,
            mod_id: mod_id.to_owned(),
            atual: String::new(),
        }
    }

    /// O quadro que vai a quem pediu.
    #[must_use]
    pub fn quadro(self) -> ServerMessage {
        ServerMessage::ConjuntoDeModsRecusado {
            motivo: self.motivo,
            mod_id: self.mod_id,
            atual: self.atual,
        }
    }
}

/// A recusa de uma falha do catálogo, com o conselho certo.
fn recusa_do_catalogo(falha: &FalhaNoCatalogo, mod_id: &str) -> Recusa {
    let motivo = match falha {
        FalhaNoCatalogo::NaoRespondeu(_) => RecusaDoConjunto::CatalogoForaDoAr,
        FalhaNoCatalogo::AssinaturaDoCatalogoRecusada
        | FalhaNoCatalogo::NaoEUmCatalogo(_)
        | FalhaNoCatalogo::MaisNovoQueEsteBuild { .. } => RecusaDoConjunto::CatalogoRecusado,
        FalhaNoCatalogo::NaoEstaNoCatalogo(_) => RecusaDoConjunto::NaoEstaNoCatalogo,
        FalhaNoCatalogo::Revogada { .. } => RecusaDoConjunto::Revogada,
        FalhaNoCatalogo::ConteudoDivergente { .. } => RecusaDoConjunto::ConteudoDivergente,
        FalhaNoCatalogo::NaoInstalou(_) => RecusaDoConjunto::NaoInstalou,
        FalhaNoCatalogo::NaoAplicou(_) => RecusaDoConjunto::BancoNaoRespondeu,
    };
    tracing::warn!(
        mod_id,
        ?falha,
        "conjunto à distância: o catálogo não serviu"
    );
    Recusa::de(motivo, mod_id)
}

/// Busca um endereço com prazo e teto, contando os bytes enquanto chegam.
fn buscar(
    cliente: &reqwest::blocking::Client,
    url: &str,
    teto: usize,
) -> Result<Vec<u8>, FalhaNoCatalogo> {
    let nao_respondeu =
        |erro: &dyn std::fmt::Display| FalhaNoCatalogo::NaoRespondeu(erro.to_string());
    let mut resposta = cliente
        .get(url)
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .map_err(|erro| nao_respondeu(&erro))?;
    let mut bytes = Vec::new();
    let mut pedaco = [0_u8; 64 * 1024];
    loop {
        let lidos =
            std::io::Read::read(&mut resposta, &mut pedaco).map_err(|erro| nao_respondeu(&erro))?;
        if lidos == 0 {
            return Ok(bytes);
        }
        if bytes.len() + lidos > teto {
            return Err(FalhaNoCatalogo::NaoRespondeu(format!(
                "{url}: maior que {teto} bytes"
            )));
        }
        bytes.extend_from_slice(pedaco.get(..lidos).unwrap_or_default());
    }
}

/// O catálogo e as revogações, conferidos. Separado para buscar uma vez só
/// por pedido, por mais MODs que faltem.
struct CatalogoConferido {
    cliente: reqwest::blocking::Client,
    catalogo: catalogo::Catalogo,
    revogacoes: catalogo::Revogacoes,
}

fn conferir_o_catalogo(fonte: &FonteDoCatalogo) -> Result<CatalogoConferido, FalhaNoCatalogo> {
    // O provedor de criptografia, pelo idioma de `mundo::buscar_bytes`:
    // `rustls-no-provider` entra em pânico sem ele.
    let _ = rustls::crypto::ring::default_provider().install_default();
    let cliente = reqwest::blocking::Client::builder()
        .timeout(PRAZO_DA_BUSCA)
        .build()
        .map_err(|erro| FalhaNoCatalogo::NaoRespondeu(erro.to_string()))?;
    let assinado = |caminho: &str| -> Result<(Vec<u8>, String), FalhaNoCatalogo> {
        let url = format!("{}/{caminho}", fonte.endereco);
        let bytes = buscar(&cliente, &url, TETO_DO_ARQUIVO)?;
        let assinatura = buscar(&cliente, &format!("{url}.minisig"), 4096)?;
        let assinatura = String::from_utf8(assinatura)
            .map_err(|_| FalhaNoCatalogo::AssinaturaDoCatalogoRecusada)?;
        Ok((bytes, assinatura))
    };
    // A lista de revogações que não responde **não** vira lista vazia, pela
    // razão do app: seguir sem ela é instalar sem saber se a versão saiu.
    let (bytes, assinatura) = assinado("catalogo.json")?;
    let catalogo = catalogo::ler_catalogo(&bytes, &assinatura, &fonte.chave)?;
    let (bytes, assinatura) = assinado("revogacoes.json")?;
    let revogacoes = catalogo::ler_revogacoes(&bytes, &assinatura, &fonte.chave)?;
    Ok(CatalogoConferido {
        cliente,
        catalogo,
        revogacoes,
    })
}

/// Baixa uma versão do catálogo, confere e a guarda no cache por hash.
/// Devolve o manifesto dos bytes guardados.
fn baixar_e_guardar(
    fonte: &FonteDoCatalogo,
    conferido: &CatalogoConferido,
    raizes: &crate::RaizesDosMods,
    pedido: &ModDoConjunto,
) -> Result<Manifest, Recusa> {
    let id = pedido.id.as_str();
    let plano = catalogo::planejar(
        &conferido.catalogo,
        &conferido.revogacoes,
        id,
        &pedido.versao,
    )
    .map_err(|falha| recusa_do_catalogo(&falha, id))?;
    // **O hash pedido é o publicado.** Sem isto, o dono que leu uma versão
    // na tela e o catálogo que publicou outra sob o mesmo número divergiriam
    // em silêncio, e o servidor exigiria bytes que ninguém escolheu.
    if !plano.hash.eq_ignore_ascii_case(&pedido.hash) {
        tracing::warn!(mod_id = id, pedido = %pedido.hash, publicado = %plano.hash, "conjunto à distância: o hash pedido não é o do catálogo");
        return Err(Recusa::de(RecusaDoConjunto::ConteudoDivergente, id));
    }
    let mut baixados = Vec::with_capacity(plano.arquivos.len());
    let mut total = 0_usize;
    for (relativo, url) in &plano.arquivos {
        // O `planejar` escreve as URLs no endereço do catálogo do SEELE; uma
        // fonte de teste troca só o começo.
        let url = url
            .strip_prefix(catalogo::ENDERECO)
            .map_or_else(|| url.clone(), |resto| format!("{}{resto}", fonte.endereco));
        let bytes = buscar(&conferido.cliente, &url, TETO_DO_ARQUIVO)
            .map_err(|falha| recusa_do_catalogo(&falha, id))?;
        total = total.saturating_add(bytes.len());
        if total > TETO_DO_PACOTE {
            return Err(recusa_do_catalogo(
                &FalhaNoCatalogo::NaoRespondeu(format!("pacote maior que {TETO_DO_PACOTE} bytes")),
                id,
            ));
        }
        baixados.push((relativo.clone(), bytes));
    }
    catalogo::conferir_conjunto(&mut baixados, &plano.hash)
        .map_err(|falha| recusa_do_catalogo(&falha, id))?;
    guardar(raizes, &plano.hash, &baixados).map_err(|erro| {
        tracing::error!(mod_id = id, %erro, "conjunto à distância: o disco não guardou o pacote");
        Recusa::de(RecusaDoConjunto::NaoInstalou, id)
    })?;
    ler_do_cache(raizes, pedido).ok_or_else(|| Recusa::de(RecusaDoConjunto::NaoServe, id))
}

/// Escreve os arquivos conferidos numa passagem e os guarda pelo caminho de
/// sempre ([`super::instalar::instalar_de_pasta`]), que recalcula o hash.
fn guardar(
    raizes: &crate::RaizesDosMods,
    hash: &str,
    baixados: &[(String, Vec<u8>)],
) -> anyhow::Result<()> {
    let passagem = raizes.pacotes.join(".mods-baixados").join(hash);
    let _ = std::fs::remove_dir_all(&passagem);
    let escrito = (|| -> anyhow::Result<String> {
        for (relativo, bytes) in baixados {
            // O caminho vem do catálogo assinado, e mesmo assim é conferido:
            // nada de `..` nem caminho absoluto.
            let relativo_ok = std::path::Path::new(relativo)
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_)));
            anyhow::ensure!(relativo_ok, "caminho fora do pacote: {relativo}");
            let destino = passagem.join(relativo);
            if let Some(pai) = destino.parent() {
                std::fs::create_dir_all(pai)?;
            }
            std::fs::write(destino, bytes)?;
        }
        let (_, guardado) = super::instalar::instalar_de_pasta(&passagem, raizes)?;
        Ok(guardado)
    })();
    let _ = std::fs::remove_dir_all(&passagem);
    let guardado = escrito?;
    anyhow::ensure!(
        guardado == hash,
        "o pacote guardado deu {guardado}, e não {hash}"
    );
    Ok(())
}

/// O manifesto do pacote que este servidor já tem sob o hash pedido, se ele
/// está lá **e** os bytes são os que o nome promete, **e** é do MOD pedido.
fn ler_do_cache(raizes: &crate::RaizesDosMods, pedido: &ModDoConjunto) -> Option<Manifest> {
    let pasta = raizes.pacote_de(&pedido.hash);
    if !pasta.join("mod.json").is_file() {
        return None;
    }
    let mut arquivos = Vec::new();
    super::pedidos::package(&pasta, &pasta, &mut arquivos).ok()?;
    let (manifesto, conteudo) = seele_sessao::mods::ler_pacote(&mut arquivos).ok()?;
    (seele_proto::mods::hex(&conteudo) == pedido.hash && manifesto.id == pedido.id)
        .then_some(manifesto)
}

/// A linha do banco de um pacote: a mesma construção do `habilitado_de` do
/// app (os campos todos no mesmo ato que o hash).
fn linha_de(manifesto: Manifest, hash: &str) -> crate::persistence::mods::EnabledMod {
    let lido = seele_sessao::mods::ModInstalado::lido(manifesto, hash.to_owned());
    crate::persistence::mods::EnabledMod {
        id: lido.id,
        version: lido.version,
        hash: lido.hash,
        repo: lido.repo,
        reach: lido.reach,
        server_half: lido.server,
        api: lido.api,
        tema: lido.tema,
        plataformas: Some(lido.plataformas),
    }
}

/// Os pacotes de cada MOD pedido, do cache ou do catálogo, e conferidos para
/// este servidor. **Bloqueante** (rede e disco): roda fora do executor.
///
/// # Errors
///
/// A primeira [`Recusa`]; nada foi escrito no banco.
pub fn preparar(
    fonte: &FonteDoCatalogo,
    raizes: &crate::RaizesDosMods,
    cego: bool,
    ligados: &[ModDoConjunto],
) -> Result<Vec<crate::persistence::mods::EnabledMod>, Recusa> {
    if let Err(incorporado) =
        super::incorporados::conferir_conjunto(ligados.iter().map(|l| l.id.as_str()))
    {
        return Err(Recusa::de(RecusaDoConjunto::NaoServe, &incorporado.id));
    }

    let mut conferido = None;
    let mut linhas = Vec::with_capacity(ligados.len());
    for pedido in ligados {
        let manifesto = match ler_do_cache(raizes, pedido) {
            Some(manifesto) => manifesto,
            // Sem versão, «o servidor já tem estes bytes»: se não tem, o
            // catálogo não tem como achá-los.
            None if pedido.versao.is_empty() => {
                return Err(Recusa::de(RecusaDoConjunto::NaoEstaNoCatalogo, &pedido.id));
            }
            None => {
                if conferido.is_none() {
                    conferido = Some(
                        conferir_o_catalogo(fonte)
                            .map_err(|falha| recusa_do_catalogo(&falha, &pedido.id))?,
                    );
                }
                let Some(conferido) = conferido.as_ref() else {
                    return Err(Recusa::de(RecusaDoConjunto::CatalogoForaDoAr, &pedido.id));
                };
                baixar_e_guardar(fonte, conferido, raizes, pedido)?
            }
        };
        if !seele_proto::mods::APIS_ACEITAS.contains(&manifesto.api) {
            return Err(Recusa::de(RecusaDoConjunto::NaoServe, &pedido.id));
        }
        linhas.push(linha_de(manifesto, &pedido.hash));
    }

    // **O que não rodaria aqui não é exigido.** Num servidor cego, a metade de
    // servidor que lê mensagens nunca sobe (`os_que_rodam_aqui`): exigir o MOD
    // seria pedir a todo mundo que aceite algo que este servidor não roda.
    if cego {
        let exigidos: Vec<(String, String)> = linhas
            .iter()
            .map(|l| (l.id.clone(), l.hash.clone()))
            .collect();
        let (fontes, _) = super::carregar_do_disco(raizes, &exigidos);
        for metade in fontes {
            if crate::cego::mod_le_mensagens(&metade.fonte) {
                return Err(Recusa::de(
                    RecusaDoConjunto::NaoRodaNesteServidor,
                    &metade.id,
                ));
            }
        }
    }
    Ok(linhas)
}

/// Atende um `DefinirConjuntoDeMods` **do dono** (quem chama conferiu) e põe
/// a resposta em `para_quem_pediu`. Feito para rodar numa tarefa própria: a
/// busca no catálogo pode levar segundos, e o laço da sessão não espera.
pub async fn atender(
    server: Arc<crate::server::Server>,
    ligados: Vec<ModDoConjunto>,
    base: String,
    para_quem_pediu: tokio::sync::mpsc::Sender<ServerMessage>,
) {
    let resposta = definir(&server, ligados, base, Some(&para_quem_pediu)).await;
    if let Err(recusa) = resposta {
        let _ = para_quem_pediu.send(recusa.quadro()).await;
    }
}

/// **O mesmo caminho, sem sessão**: a ordem de MODs que o dono assinou no
/// painel e a frota deixou na caixa `ordens-do-dono/` (SEELE 2.0.6,
/// [`crate::frota::mods`]). Quem chama já conferiu a assinatura contra o
/// `--proprietario`. Devolve a identidade do conjunto que passou a valer.
///
/// # Errors
///
/// A [`Recusa`]; nada mudou.
pub async fn definir_pelo_painel(
    server: &crate::server::Server,
    ligados: Vec<ModDoConjunto>,
    base: String,
) -> Result<String, Recusa> {
    definir(server, ligados, base, None).await
}

/// O caminho inteiro: a trava, a preparação fora do executor, e o banco.
/// No sucesso, a resposta já foi posta na fila de quem pediu pelo fio (sob o
/// cadeado do banco), e a identidade nova volta.
async fn definir(
    server: &crate::server::Server,
    ligados: Vec<ModDoConjunto>,
    base: String,
    para_quem_pediu: Option<&tokio::sync::mpsc::Sender<ServerMessage>>,
) -> Result<String, Recusa> {
    let Some(raizes) = server.mods_dir.clone() else {
        return Err(Recusa::de(RecusaDoConjunto::SemMods, ""));
    };
    let estado = &server.conjunto_a_distancia;
    if estado.ocupado.swap(true, Ordering::AcqRel) {
        return Err(Recusa::de(RecusaDoConjunto::EmAndamento, ""));
    }
    let _vez = Vez(&estado.ocupado);

    // A base conferida já aqui, para não baixar nada à toa; e de novo sob o
    // cadeado, porque a janela que hospeda pode gravar no meio.
    conferir_a_base(server, &base).await?;

    let fonte = estado.fonte.clone();
    let cego = server.cego.is_some();
    let linhas = tokio::task::spawn_blocking(move || preparar(&fonte, &raizes, cego, &ligados))
        .await
        .map_err(|erro| {
            tracing::error!(%erro, "conjunto à distância: a preparação caiu");
            Recusa::de(RecusaDoConjunto::NaoInstalou, "")
        })??;

    let banco = server.persistence.lock().await;
    let atual = identidade_de(&banco)?;
    if !base.is_empty() && base != atual {
        return Err(Recusa {
            motivo: RecusaDoConjunto::ConjuntoMudou,
            mod_id: String::new(),
            atual,
        });
    }
    crate::persistence::mods::definir_conjunto(&banco, &linhas).map_err(|erro| {
        tracing::error!(%erro, "conjunto à distância: o banco não gravou");
        Recusa::de(RecusaDoConjunto::BancoNaoRespondeu, "")
    })?;
    let identidade = identidade_de(&banco)?;
    tracing::info!(%identidade, mods = linhas.len(), "o dono mudou o conjunto de MODs à distância");
    // **Ainda com o cadeado.** A sessão do dono acorda com a mudança e lê o
    // banco antes de se despedir; com a resposta já na fila, ela a escreve
    // antes da despedida.
    // `try_send`, e não `send`: com a fila cheia, esperar aqui segurando o
    // banco travaria a sessão que precisa do banco para esvaziá-la.
    let Some(para_quem_pediu) = para_quem_pediu else {
        return Ok(identidade);
    };
    let quadro = ServerMessage::ConjuntoDeModsDefinido {
        identidade: identidade.clone(),
    };
    let sobrou = match para_quem_pediu.try_send(quadro) {
        Ok(()) => None,
        Err(tokio::sync::mpsc::error::TrySendError::Full(quadro)) => Some(quadro),
        Err(tokio::sync::mpsc::error::TrySendError::Closed(_)) => None,
    };
    drop(banco);
    if let Some(quadro) = sobrou {
        let _ = para_quem_pediu.send(quadro).await;
    }
    Ok(identidade)
}

async fn conferir_a_base(server: &crate::server::Server, base: &str) -> Result<(), Recusa> {
    if base.is_empty() {
        return Ok(());
    }
    let banco = server.persistence.lock().await;
    let atual = identidade_de(&banco)?;
    if base == atual {
        Ok(())
    } else {
        Err(Recusa {
            motivo: RecusaDoConjunto::ConjuntoMudou,
            mod_id: String::new(),
            atual,
        })
    }
}

fn identidade_de(banco: &crate::persistence::Persistence) -> Result<String, Recusa> {
    super::anuncio::conjunto_exigido(banco)
        .map(|conjunto| conjunto.identidade)
        .map_err(|_| Recusa::de(RecusaDoConjunto::BancoNaoRespondeu, ""))
}
