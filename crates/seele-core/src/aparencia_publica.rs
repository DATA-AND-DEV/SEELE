//! **A aparência pública de um servidor, pedida a ele antes de entrar** (ADR
//! 0080; pedido do dono de 05/12: «tem que puxar o banner de começo»).
//!
//! O cartão da tela inicial desenha o que os `conhecidos` guardam, e o banner
//! e o ícone animado só eram gravados por uma sessão aberta. [`sondar`] abre
//! a conexão de sempre (os endereços guardados, ou o `CHAMA` pelo ponto com as
//! marcas da impressão ou do código), confere quem atendeu **dentro do DTLS**,
//! e no `ctl` manda `PedirAparencia` no lugar do `Hello`. O servidor responde
//! o nome e as referências das imagens, e os bytes de uma imagem cujo hash
//! este aparelho não tem vêm pelo fluxo de imagem, na mesma conexão. Nenhuma
//! sessão abre: não há pessoa, pino, convite nem portaria.
//!
//! [`trazer_aparencias_publicas`] faz isso para os servidores da lista e grava
//! nos `conhecidos` (o cache, por hash), devolvendo os endereços cujo cartão
//! mudou.
//!
//! # Servidor antigo
//!
//! Um servidor 19 ou anterior (2.0.4–2.0.6) não conhece o pedido e recusa com
//! `Disconnecting { ProtocolViolation }`: [`Sondado::Antigo`]. O cartão fica
//! como estava, e quem chama não pergunta de novo tão cedo
//! ([`ESPERA_DEPOIS_DE_ANTIGO`]).

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use seele_proto::aparencia_publica::AparenciaPublica;
use seele_proto::codigo_do_servidor::CodigoDoServidor;
use seele_proto::control::{ClientMessage, DisconnectReason, ServerMessage};
use seele_proto::perfil::ImagemDoPerfil;
use seele_proto::volume::{PedidoDeImagem, RespostaDeImagem};

use crate::conhecidos::{Conhecido, Conhecidos, ImagemGrande};

/// O prazo da discagem direta, por lote: o de um candidato na corrida.
const PRAZO_DA_DISCAGEM: Duration = Duration::from_secs(4);

/// O prazo da resposta ao pedido, depois de a conexão abrir.
const PRAZO_DA_RESPOSTA: Duration = Duration::from_secs(5);

/// O prazo de uma imagem: um banner de 10 MiB por uma conexão de casa.
const PRAZO_DA_IMAGEM: Duration = Duration::from_secs(25);

/// De quanto em quanto tempo, no máximo, um servidor é sondado de novo.
pub const INTERVALO_POR_SERVIDOR: Duration = Duration::from_secs(10 * 60);

/// Depois de um servidor dizer que não conhece o pedido (2.0.6 ou anterior),
/// ele só é perguntado de novo depois disto: a atualização do servidor não
/// tem pressa de minutos.
pub const ESPERA_DEPOIS_DE_ANTIGO: Duration = Duration::from_secs(6 * 60 * 60);

/// Quantas sondagens correm ao mesmo tempo.
pub const SONDAGENS_SIMULTANEAS: usize = 4;

/// Onde achar o servidor, e o que conferir de quem atender.
#[derive(Debug, Clone)]
pub struct Alvo {
    /// Endereços para discar direto (o alvo e os caminhos guardados).
    pub enderecos: Vec<SocketAddr>,
    /// A impressão inteira guardada, em hexadecimal: a conferência de 256 bits.
    pub impressao: Option<String>,
    /// O código do servidor, quando não há impressão inteira: 95 bits.
    pub codigo: Option<CodigoDoServidor>,
    /// O ponto de encontro a chamar quando o direto não abre. `None`: nenhum.
    pub ponto: Option<String>,
}

/// Os hashes do que este aparelho já guarda: o que não mudou não viaja.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Guardados {
    /// O ícone PNG.
    pub icone: Option<[u8; 32]>,
    /// O banner.
    pub banner: Option<[u8; 32]>,
    /// O ícone animado.
    pub icone_animado: Option<[u8; 32]>,
}

/// Uma imagem grande da resposta: a referência e, se mudou e veio, os bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImagemTrazida {
    /// O que o servidor disse.
    pub referencia: ImagemDoPerfil,
    /// Os bytes, conferidos pelo hash e pelo tipo; `None` quando este aparelho
    /// já tinha aquele hash, ou quando eles não vieram.
    pub bytes: Option<Vec<u8>>,
}

/// A aparência que veio.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trazida {
    /// O nome.
    pub nome: String,
    /// O ícone PNG: o hash e, se mudou, os bytes.
    pub icone: Option<([u8; 32], Option<Vec<u8>>)>,
    /// O banner.
    pub banner: Option<ImagemTrazida>,
    /// O ícone animado.
    pub icone_animado: Option<ImagemTrazida>,
}

/// O que a sondagem achou.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sondado {
    /// O servidor mostrou a aparência.
    Publica(Box<Trazida>),
    /// O dono escondeu a aparência pública.
    Escondida,
    /// Um servidor que não conhece o pedido (protocolo 19 ou anterior).
    Antigo,
}

/// Por que a sondagem não achou nada.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FalhaDaSondagem {
    /// Nada a discar e nada a chamar.
    #[error("sem endereço nem marca para achar o servidor")]
    SemCaminho,
    /// Ninguém atendeu, pelo direto nem pelo ponto.
    #[error("o servidor não atendeu")]
    NaoAtendeu,
    /// Quem atendeu não é o servidor esperado (o DTLS mostrou outro
    /// certificado, ou uma sala pessoal).
    #[error("quem atendeu não é o servidor esperado")]
    OutroServidor,
    /// O servidor respondeu algo fora do combinado, ou nada no prazo.
    #[error("a resposta não veio ou não se leu: {0}")]
    Resposta(String),
}

fn hash(bytes: &[u8]) -> [u8; 32] {
    use sha2::Digest;
    sha2::Sha256::digest(bytes).into()
}

/// O tipo da imagem, pelo que os bytes dizem.
fn tipo_dos_bytes(bytes: &[u8]) -> Option<seele_proto::perfil::TipoDaImagem> {
    use seele_proto::imagem::ImageFormat;
    use seele_proto::perfil::TipoDaImagem;
    Some(match seele_proto::imagem::sniff(bytes)? {
        ImageFormat::Png => TipoDaImagem::Png,
        ImageFormat::Jpeg => TipoDaImagem::Jpeg,
        ImageFormat::Gif => TipoDaImagem::Gif,
        ImageFormat::Webp => TipoDaImagem::Webp,
    })
}

/// Abre a conexão: o direto primeiro, o ponto depois.
async fn abrir(
    alvo: &Alvo,
) -> Result<(crate::transporte::PontaDaSessao, crate::transporte::Conexao), FalhaDaSondagem> {
    let ponta = crate::transporte::abrir_ponta(None).map_err(|_| FalhaDaSondagem::NaoAtendeu)?;
    if !alvo.enderecos.is_empty() {
        if let Ok(conexao) = crate::client::discar(
            ponta.ponta(),
            alvo.enderecos.clone(),
            None,
            PRAZO_DA_DISCAGEM,
        )
        .await
        {
            return Ok((ponta, conexao));
        }
    }
    let marcas = match (&alvo.impressao, &alvo.codigo) {
        (Some(impressao), _) => crate::encontro::Marcas::do_servidor(impressao),
        (None, Some(codigo)) => Some(codigo.marcas()),
        (None, None) => None,
    };
    let (Some(marcas), Some(ponto)) = (marcas, alvo.ponto.as_deref()) else {
        return Err(if alvo.enderecos.is_empty() {
            FalhaDaSondagem::SemCaminho
        } else {
            FalhaDaSondagem::NaoAtendeu
        });
    };
    let chamada = crate::encontro::Chamada::preparar_no_ponto(ponto, marcas)
        .await
        .ok_or(FalhaDaSondagem::NaoAtendeu)?;
    let atendida = chamada
        .chamar(ponta.ponta(), crate::encontro::PRAZO_DA_CHAMADA)
        .await
        .map_err(|_| FalhaDaSondagem::NaoAtendeu)?;
    let conexao = crate::client::discar(
        ponta.ponta(),
        atendida.alvos(),
        Some(crate::client::PeloChama {
            credencial: atendida.credencial.clone(),
            espera_checagem_ipv6: false,
            relays: Vec::new(),
        }),
        PRAZO_DA_DISCAGEM,
    )
    .await
    .map_err(|_| FalhaDaSondagem::NaoAtendeu)?;
    Ok((ponta, conexao))
}

/// Confere quem atendeu, pelo certificado que o DTLS mostrou: a impressão
/// inteira, ou os 95 bits do código. Uma sala pessoal (que se apresenta com
/// a chave dela) não é servidor.
fn confere(alvo: &Alvo, conexao: &crate::transporte::Conexao) -> bool {
    if !conexao.apresentacao().is_empty() {
        return false;
    }
    let vista = conexao.impressao_dtls_do_par();
    match (&alvo.impressao, &alvo.codigo) {
        (Some(impressao), _) => crate::client::hex(&vista).eq_ignore_ascii_case(impressao.trim()),
        (None, Some(codigo)) => codigo.confere_impressao(&vista),
        (None, None) => false,
    }
}

/// Lê uma imagem pelo fluxo de imagem, conferida pelo hash, pelo tamanho e
/// pelo tipo.
async fn ler_imagem(
    conexao: &crate::transporte::Conexao,
    pedido: PedidoDeImagem,
    referencia: &ImagemDoPerfil,
) -> Option<Vec<u8>> {
    let lida = async {
        let (mut envio, mut entrada) = conexao.open_bi().await.ok()?;
        crate::frame::write_em(&mut envio, seele_proto::version::PROTOCOL_VERSION, &pedido)
            .await
            .ok()?;
        envio.finish().ok()?;
        let resposta: RespostaDeImagem = crate::frame::read(&mut entrada).await.ok()?;
        if resposta.erro.is_some() || resposta.bytes != u64::from(referencia.bytes) {
            return None;
        }
        let bytes = entrada
            .read_to_end(seele_proto::perfil::TETO_DA_IMAGEM)
            .await
            .ok()?;
        (bytes.len() as u64 == resposta.bytes
            && hash(&bytes) == referencia.hash
            && tipo_dos_bytes(&bytes) == Some(referencia.tipo))
        .then_some(bytes)
    };
    tokio::time::timeout(PRAZO_DA_IMAGEM, lida)
        .await
        .ok()
        .flatten()
}

/// **Pergunta a aparência pública a um servidor**, sem entrar nele.
///
/// Baixa o banner e o ícone animado só quando o hash é outro que o de
/// `guardados`; o ícone PNG vem sem bytes quando o hash já está guardado.
///
/// # Errors
///
/// [`FalhaDaSondagem`]: ninguém atendeu, atendeu outro servidor, ou a
/// resposta não veio.
pub async fn sondar(alvo: &Alvo, guardados: Guardados) -> Result<Sondado, FalhaDaSondagem> {
    let (_ponta, conexao) = abrir(alvo).await?;
    let resultado = conversar(alvo, &conexao, guardados).await;
    conexao.close(0, b"aparencia");
    resultado
}

async fn conversar(
    alvo: &Alvo,
    conexao: &crate::transporte::Conexao,
    guardados: Guardados,
) -> Result<Sondado, FalhaDaSondagem> {
    if !confere(alvo, conexao) {
        tracing::warn!(
            ofertada = %crate::client::hex(&conexao.impressao_dtls_do_par()),
            "a sondagem da aparência achou outro certificado: nada foi pedido"
        );
        return Err(FalhaDaSondagem::OutroServidor);
    }
    let (mut envio, mut recebe) = conexao
        .controle()
        .ok_or_else(|| FalhaDaSondagem::Resposta("sem canal de controle".into()))?;
    let ja_tem: Vec<[u8; 32]> = [guardados.icone, guardados.banner, guardados.icone_animado]
        .into_iter()
        .flatten()
        .collect();
    // Carimbado com a mínima da linha, como o `Hello`: todo servidor 2.x lê o
    // carimbo, e o antigo recusa o ordinal no mesmo número.
    crate::frame::write_em(
        &mut envio,
        seele_proto::version::VERSAO_MINIMA,
        &ClientMessage::PedirAparencia {
            faixa: seele_proto::version::FAIXA,
            ja_tem,
        },
    )
    .await
    .map_err(|erro| FalhaDaSondagem::Resposta(erro.to_string()))?;
    let resposta = tokio::time::timeout(
        PRAZO_DA_RESPOSTA,
        crate::frame::read::<ServerMessage>(&mut recebe),
    )
    .await
    .map_err(|_| FalhaDaSondagem::Resposta("sem resposta no prazo".into()))?
    .map_err(|erro| FalhaDaSondagem::Resposta(erro.to_string()))?;
    let aparencia = match resposta {
        ServerMessage::AparenciaPublica { aparencia: None } => return Ok(Sondado::Escondida),
        ServerMessage::AparenciaPublica {
            aparencia: Some(aparencia),
        } => aparencia,
        ServerMessage::Disconnecting {
            reason: DisconnectReason::ProtocolViolation,
        } => return Ok(Sondado::Antigo),
        outra => {
            return Err(FalhaDaSondagem::Resposta(format!(
                "resposta inesperada: {outra:?}"
            )))
        }
    };
    let AparenciaPublica {
        nome,
        icone,
        icone_animado,
        banner,
    } = aparencia;
    let mut trazida = Trazida {
        nome,
        icone: icone.map(|i| (i.hash, i.png)),
        banner: None,
        icone_animado: None,
    };
    if let Some(referencia) = banner {
        let bytes = if guardados.banner == Some(referencia.hash) {
            None
        } else {
            ler_imagem(
                conexao,
                PedidoDeImagem::LerDoBanner {
                    hash: referencia.hash,
                },
                &referencia,
            )
            .await
        };
        trazida.banner = Some(ImagemTrazida { referencia, bytes });
    }
    if let Some(referencia) = icone_animado {
        let bytes = if guardados.icone_animado == Some(referencia.hash) {
            None
        } else {
            ler_imagem(
                conexao,
                PedidoDeImagem::LerDoIcone {
                    hash: referencia.hash,
                },
                &referencia,
            )
            .await
        };
        trazida.icone_animado = Some(ImagemTrazida { referencia, bytes });
    }
    Ok(Sondado::Publica(Box::new(trazida)))
}

/// Onde achar o servidor de uma entrada da lista: o alvo e os caminhos
/// guardados, a impressão (ou o código) e o ponto do bilhete, ou o `ponto`
/// dado para quem só tem código ou impressão.
#[must_use]
pub fn alvo_da_entrada(entrada: &Conhecido, ponto: Option<&str>) -> Alvo {
    let mut enderecos: Vec<SocketAddr> = std::iter::once(entrada.alvo.as_str())
        .chain(entrada.caminhos.iter().map(String::as_str))
        .filter_map(|texto| texto.parse().ok())
        .collect();
    enderecos.dedup();
    let do_bilhete = entrada
        .bilhete_para_voltar()
        .ok()
        .flatten()
        .map(|bilhete| bilhete.ponto.clone());
    Alvo {
        enderecos,
        impressao: entrada.impressao.clone(),
        codigo: entrada
            .codigo
            .as_deref()
            .and_then(|texto| CodigoDoServidor::ler(texto).ok()),
        ponto: do_bilhete.or_else(|| ponto.map(str::to_owned)),
    }
}

/// Quando cada alvo foi sondado por último, e se respondeu como antigo.
#[derive(Debug, Default)]
pub struct Agenda {
    vistos: Mutex<BTreeMap<String, (Instant, bool)>>,
}

impl Agenda {
    /// Se `alvo` está na vez: nunca sondado, ou o intervalo passou.
    #[must_use]
    pub fn na_vez(&self, alvo: &str, agora: Instant) -> bool {
        let vistos = self
            .vistos
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        vistos.get(alvo).is_none_or(|(quando, antigo)| {
            let espera = if *antigo {
                ESPERA_DEPOIS_DE_ANTIGO
            } else {
                INTERVALO_POR_SERVIDOR
            };
            agora.duration_since(*quando) >= espera
        })
    }

    /// Anota a sondagem de `alvo`.
    pub fn anotar(&self, alvo: &str, agora: Instant, antigo: bool) {
        self.vistos
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(alvo.to_owned(), (agora, antigo));
    }
}

/// Grava nos `conhecidos` o que a sondagem trouxe e diz se o cartão mudou.
///
/// O nome e o ícone mudam juntos, como a lista os anota. Uma imagem que o
/// servidor não tem mais sai; uma que não veio (falhou a conferência, o
/// prazo) fica como estava.
///
/// # Errors
///
/// O disco que recusou gravar.
pub fn gravar(lista: &mut Conhecidos, alvo: &str, trazida: &Trazida) -> anyhow::Result<bool> {
    let Some(entrada) = lista.buscar(alvo).cloned() else {
        return Ok(false);
    };
    let mut mudou = false;
    let nome = trazida.nome.trim();
    let nome = (!nome.is_empty())
        .then(|| nome.to_owned())
        .or_else(|| entrada.nome.clone());
    let icone = match &trazida.icone {
        None => None,
        Some((_, Some(png))) => Some(png.clone()),
        // Sem bytes: o servidor viu o hash no `ja_tem`, e o guardado vale.
        Some((hash_dito, None)) => entrada
            .icone
            .clone()
            .filter(|guardado| hash(guardado) == *hash_dito),
    };
    if nome != entrada.nome || icone != entrada.icone {
        lista.anotar_aparencia(alvo, nome.as_deref(), icone.as_deref())?;
        mudou = true;
    }
    for (qual, imagem) in [
        (ImagemGrande::Banner, &trazida.banner),
        (ImagemGrande::IconeAnimado, &trazida.icone_animado),
    ] {
        let guardada = lista.imagem(alvo, qual);
        match imagem {
            None => {
                if guardada.is_some() {
                    lista.anotar_imagem(alvo, qual, None)?;
                    mudou = true;
                }
            }
            Some(ImagemTrazida {
                bytes: Some(bytes), ..
            }) => {
                if guardada.as_deref() != Some(bytes.as_slice()) {
                    lista.anotar_imagem(alvo, qual, Some(bytes))?;
                    mudou = true;
                }
            }
            Some(ImagemTrazida { bytes: None, .. }) => {}
        }
    }
    Ok(mudou)
}

/// Os hashes do que a lista guarda de `entrada`.
#[must_use]
pub fn guardados_de(lista: &Conhecidos, entrada: &Conhecido) -> Guardados {
    Guardados {
        icone: entrada.icone.as_deref().map(hash),
        banner: lista
            .imagem(&entrada.alvo, ImagemGrande::Banner)
            .as_deref()
            .map(hash),
        icone_animado: lista
            .imagem(&entrada.alvo, ImagemGrande::IconeAnimado)
            .as_deref()
            .map(hash),
    }
}

/// **Traz a aparência pública dos servidores da lista em `caminho`** e grava
/// nos `conhecidos`. Sonda só quem está na vez da `agenda` (e o servidor que
/// nunca respondeu), no máximo [`SONDAGENS_SIMULTANEAS`] ao mesmo tempo, e
/// devolve os endereços cujo cartão mudou.
///
/// `ponto` é o ponto de encontro para quem só tem a impressão ou o código
/// ([`crate::encontro::ponto_do_codigo_do_servidor_com`] em produção).
///
/// # Errors
///
/// O disco que recusou ler ou gravar a lista. Um servidor que não atendeu ou
/// não respondeu fica como estava, e o resto segue.
pub async fn trazer_aparencias_publicas(
    caminho: &Path,
    ponto: Option<&str>,
    agenda: &Agenda,
) -> anyhow::Result<Vec<String>> {
    let entradas = {
        let lista = Conhecidos::abrir(caminho.to_owned())?;
        let agora = Instant::now();
        lista
            .listar()
            .into_iter()
            .filter(|entrada| agenda.na_vez(&entrada.alvo, agora))
            .map(|entrada| {
                let guardados = guardados_de(&lista, &entrada);
                (alvo_da_entrada(&entrada, ponto), guardados, entrada.alvo)
            })
            .collect::<Vec<_>>()
    };
    let vagas = std::sync::Arc::new(tokio::sync::Semaphore::new(SONDAGENS_SIMULTANEAS));
    let mut tarefas = tokio::task::JoinSet::new();
    for (alvo, guardados, endereco) in entradas {
        let vagas = std::sync::Arc::clone(&vagas);
        tarefas.spawn(async move {
            let _vaga = vagas.acquire_owned().await.ok()?;
            let sondado = sondar(&alvo, guardados).await;
            Some((endereco, sondado))
        });
    }
    let mut respostas = Vec::new();
    while let Some(feita) = tarefas.join_next().await {
        if let Ok(Some(resposta)) = feita {
            respostas.push(resposta);
        }
    }
    let mut lista = Conhecidos::abrir(caminho.to_owned())?;
    let agora = Instant::now();
    let mut mudaram = Vec::new();
    for (endereco, sondado) in respostas {
        match sondado {
            Ok(Sondado::Publica(trazida)) => {
                agenda.anotar(&endereco, agora, false);
                if gravar(&mut lista, &endereco, &trazida)? {
                    mudaram.push(endereco);
                }
            }
            Ok(Sondado::Escondida) => agenda.anotar(&endereco, agora, false),
            Ok(Sondado::Antigo) => agenda.anotar(&endereco, agora, true),
            Err(falha) => {
                // Fora do ar agora: tenta de novo na próxima volta à tela, e
                // não antes do intervalo, para não martelar quem está offline.
                tracing::debug!(%falha, alvo = %endereco, "a aparência pública não veio");
                agenda.anotar(&endereco, agora, false);
            }
        }
    }
    mudaram.sort();
    mudaram.dedup();
    Ok(mudaram)
}
