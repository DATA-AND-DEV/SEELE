//! **A ponte de um amigo, do lado da casca** (desenho de alcance, §3).
//!
//! No código, «repasse de amigo»: «ponte» já é a ponte FFI/Tauri.
//!
//! A regra mora em `seele_core::repasse_de_amigo` (via `seele_ffi`); aqui
//! ficam:
//!
//! - a opção guardada (Configurações › Rede), uma instância por app;
//! - **o lado da ponte**: o que a sala pessoal atende quando um amigo pede
//!   (`AtencoesDaSala::repasse`), com a lista de AMIGOS da agenda, a rede
//!   medida e o caminho de fora: o IP de fora (IPv6 direto ou IP próprio) ou,
//!   quando a sala abriu porta no roteador, a faixa fixa do repasse aberta no
//!   mesmo roteador por UPnP quando um amigo pede (onda 4, parte B);
//! - **o aceite de quem recebe**: a consulta cifrada vira a pergunta na tela
//!   (`aceite-da-ponte`), e a resposta volta pelo comando
//!   `responder_aceite_da_ponte`; sem resposta no prazo, é «recusado»;
//! - **o lado de quem liga**: a ponte como o último degrau dos relays de uma
//!   ligação, depois do retransmissor do SEELE (Premium) e da Cloudflare.

use std::collections::HashMap;
use std::net::IpAddr;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use seele_ffi::repasse_de_amigo::opcao::{EstadoDaOpcao, OpcaoDoRepasse};
use seele_ffi::repasse_de_amigo::{
    AgoraNao, AmigoQueRepassa, AtendenteDoRepasse, PedidoDePortas, PoliticaDoRepasse,
    PortasNoRoteador, PORTAS_DO_REPASSE,
};
use seele_server::alcance::encontro::{AtencoesDaSala, AtendeRepasse, DecideAceite};
use tauri::{AppHandle, Emitter, Runtime};

/// O nome do arquivo, na pasta de configuração do app.
pub(crate) const ARQUIVO: &str = "repasse-de-amigo";

/// O canal em que a pergunta do aceite chega à tela.
pub(crate) const CANAL_DO_ACEITE: &str = "seele://aceite-da-ponte";

/// Quanto a pessoa tem para decidir: um pouco menos que os 25 s do ponto, para
/// a resposta chegar antes do `CALADO`.
const PRAZO_PARA_DECIDIR: Duration = Duration::from_secs(23);

/// De quanto em quanto a rede medida é lida e o uso do repasse é guardado.
const VOLTA_DE_FUNDO: Duration = Duration::from_secs(60);

/// A pergunta que a tela mostra.
#[derive(Debug, Clone, serde::Serialize)]
pub(crate) struct PerguntaDoAceite {
    /// O número que volta em `responder_aceite_da_ponte`.
    pub(crate) id: u64,
    /// Quem liga, como ele se apresenta.
    pub(crate) quem_liga: String,
    /// O amigo dele cujo PC vai repassar.
    pub(crate) quem_repassa: String,
}

/// O que a tela de Configurações › Rede mostra da ponte.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub(crate) struct EstadoDaPonteNaTela {
    /// A opção, o teto e o uso.
    #[serde(flatten)]
    pub(crate) opcao: EstadoDaOpcao,
    /// `None` quando pode servir agora; senão, o código do motivo
    /// (`desligada`, `rede_medida`, `sem_caminho`, `no_teto`).
    pub(crate) agora_nao: Option<&'static str>,
}

/// O código de um «agora não», para a tela e o registro.
pub(crate) fn codigo_do_motivo(motivo: AgoraNao) -> &'static str {
    match motivo {
        AgoraNao::Desligada => "desligada",
        AgoraNao::NoTeto => "no_teto",
        AgoraNao::RedeMedida => "rede_medida",
        AgoraNao::SemCaminho => "sem_caminho",
        AgoraNao::Ocupada => "ocupada",
    }
}

/// O IP por onde a sala é alcançável **direto** de fora, sem furo: só o IPv6
/// global (degrau 2) e o IP próprio (degrau 1, IPv4). A porta no roteador abre
/// só a porta da sala, e não a do repasse; o furo pelo ponto não serve a quem
/// chega por relay. Nos dois, na dúvida, não serve.
pub(crate) fn ip_de_fora(
    degrau: seele_server::alcance::Degrau,
    alvos: &[std::net::SocketAddr],
) -> Option<IpAddr> {
    use seele_server::alcance::Degrau;
    let quer_v6 = match degrau {
        Degrau::Ipv6Direto => true,
        Degrau::EnderecoDireto => false,
        _ => return None,
    };
    alvos
        .iter()
        .map(std::net::SocketAddr::ip)
        .find(|ip| ip.is_ipv6() == quer_v6)
}

/// Se a sala abriu porta no roteador por UPnP: então o mesmo roteador é
/// perguntado pela faixa do repasse quando um amigo pede.
pub(crate) fn porta_no_roteador(degrau: seele_server::alcance::Degrau) -> bool {
    degrau == seele_server::alcance::Degrau::PortaNoRoteador
}

/// **O pedido da faixa do repasse ao roteador** (onda 4, parte B): só quando
/// a sala abriu a porta dela no mesmo roteador (`sala_no_roteador`), pela
/// UPnP do `seele-server`, com a porta de fora igual à de dentro. Devolver
/// despacha a devolução numa tarefa do runtime em que a faixa abriu.
fn mapeador(
    sala_no_roteador: Arc<Mutex<bool>>,
) -> impl Fn(std::ops::RangeInclusive<u16>) -> PedidoDePortas + Send + Sync + 'static {
    move |portas| {
        let sala_no_roteador = *sala_no_roteador
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        Box::pin(async move {
            if !sala_no_roteador {
                return Err("a sala não abriu porta no roteador".to_owned());
            }
            let achados = tokio::task::spawn_blocking(seele_server::alcance::interfaces::descobrir)
                .await
                .map_err(|erro| erro.to_string())?;
            let faixa = seele_server::alcance::porta::abrir_faixa(&achados, portas)
                .await
                .map_err(|falha| falha.to_string())?;
            let ip = faixa.externo();
            let tokio = tokio::runtime::Handle::current();
            Ok(PortasNoRoteador::novas(ip, move || {
                tokio.spawn(faixa.fechar());
            }))
        })
    }
}

/// O estado da ponte neste app: a opção, o atendente da sala de pé, o que
/// a casca sabe da rede, e os aceites esperando resposta.
#[derive(Default)]
pub(crate) struct RepasseDoApp {
    opcao: Mutex<Option<Arc<OpcaoDoRepasse>>>,
    atendente: Mutex<Option<Arc<AtendenteDoRepasse>>>,
    ip_de_fora: Arc<Mutex<Option<IpAddr>>>,
    /// Se a sala de pé abriu porta no roteador ([`porta_no_roteador`]).
    sala_no_roteador: Arc<Mutex<bool>>,
    rede_medida: Arc<Mutex<Option<bool>>>,
    aceites: Arc<Mutex<HashMap<u64, tokio::sync::oneshot::Sender<bool>>>>,
    proximo: Arc<AtomicU64>,
}

impl RepasseDoApp {
    /// A opção, aberta na primeira vez que alguém pede.
    ///
    /// # Errors
    ///
    /// `"disco"` com o arquivo ilegível.
    pub(crate) fn opcao(&self, pasta: &Path) -> Result<Arc<OpcaoDoRepasse>, String> {
        let mut aberta = self.opcao.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(opcao) = aberta.as_ref() {
            return Ok(Arc::clone(opcao));
        }
        let opcao = OpcaoDoRepasse::abrir(pasta.join(ARQUIVO)).map_err(|erro| {
            tracing::warn!(erro = %format!("{erro:#}"), "a opção da ponte não abriu");
            "disco".to_owned()
        })?;
        let opcao = Arc::new(opcao);
        *aberta = Some(Arc::clone(&opcao));
        Ok(opcao)
    }

    /// O que a tela mostra.
    ///
    /// # Errors
    ///
    /// `"disco"`.
    pub(crate) fn estado(&self, pasta: &Path) -> Result<EstadoDaPonteNaTela, String> {
        let opcao = self.opcao(pasta)?;
        let atendente = self
            .atendente
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let sala_no_roteador = *self
            .sala_no_roteador
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        // Com a sala de pé e porta no roteador, o atendente sabe se a faixa
        // abriu ou foi recusada; sem porta, vale o IP de fora.
        let agora = match atendente {
            Some(atendente) if sala_no_roteador => atendente.pode_servir_agora(),
            _ => self.politica_com(&opcao).pode_servir().map(|_| ()),
        };
        Ok(EstadoDaPonteNaTela {
            opcao: opcao.estado(),
            agora_nao: agora.err().map(codigo_do_motivo),
        })
    }

    fn politica_com(&self, opcao: &OpcaoDoRepasse) -> PoliticaDoRepasse {
        opcao.politica(
            *self
                .rede_medida
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
            *self
                .ip_de_fora
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        )
    }

    /// Anota o alcance da sala que subiu: é dele que sai o IP de fora.
    pub(crate) fn anotar_alcance(&self, alcance: Option<&seele_server::alcance::Alcance>) {
        let ip = alcance.and_then(|alcance| ip_de_fora(alcance.degrau(), alcance.alvos()));
        *self
            .ip_de_fora
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = ip;
        *self
            .sala_no_roteador
            .lock()
            .unwrap_or_else(PoisonError::into_inner) =
            alcance.is_some_and(|alcance| porta_no_roteador(alcance.degrau()));
    }

    /// A sala desceu: o repasse desce junto, e o uso é guardado.
    pub(crate) fn sala_desceu(&self, pasta: &Path) {
        let atendente = self
            .atendente
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let (Some(atendente), Ok(opcao)) = (atendente, self.opcao(pasta)) {
            if let Some(total) = atendente.encerrar() {
                let _ = opcao.anotar_total_do_mes(total);
            }
        }
        *self
            .ip_de_fora
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = None;
        *self
            .sala_no_roteador
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = false;
    }

    /// Responde a um aceite que a tela mostrou. `false` quando ele já não
    /// espera (o prazo passou).
    pub(crate) fn responder_aceite(&self, id: u64, aceito: bool) -> bool {
        self.aceites
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&id)
            .is_some_and(|esperando| esperando.send(aceito).is_ok())
    }

    /// **O que a sala pessoal atende além do `CHAMADO`**: os pedidos da ponte
    /// de um amigo e o aceite. Sobe também a volta de fundo que lê a rede
    /// medida e guarda o uso do repasse, enquanto este app viver.
    pub(crate) fn atencoes<R: Runtime>(
        self: &Arc<Self>,
        app: &AppHandle<R>,
        config: &str,
        semente: [u8; 32],
    ) -> AtencoesDaSala {
        let pasta = std::path::PathBuf::from(config);
        let Ok(opcao) = self.opcao(&pasta) else {
            return AtencoesDaSala::default();
        };
        let agenda = crate::toque::caminho_da_agenda(config);
        let e_amigo = move |codigo: &seele_ffi::Codigo| {
            seele_ffi::agenda::Agenda::abrir(agenda.clone()).is_ok_and(|agenda| {
                agenda
                    .buscar(codigo)
                    .is_some_and(|contato| contato.amigo && !contato.bloqueado)
            })
        };
        let atendente = self.montar_atendente(semente, &opcao, e_amigo);
        self.volta_de_fundo(&atendente, &opcao);

        let atendendo = Arc::clone(&atendente);
        let opcao_do_uso = Arc::clone(&opcao);
        let repasse: AtendeRepasse = Arc::new(move |origem, datagrama| {
            let resposta = atendendo.atender(origem, datagrama);
            if let Some(total) = atendendo.usado_no_mes() {
                let _ = opcao_do_uso.anotar_total_do_mes(total);
            }
            resposta
        });

        let app = app.clone();
        let aceites = Arc::clone(&self.aceites);
        let proximo = Arc::clone(&self.proximo);
        let aceite: DecideAceite = Arc::new(move |pedido| {
            let id = proximo.fetch_add(1, Ordering::Relaxed);
            let (responde, resposta) = tokio::sync::oneshot::channel();
            aceites
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(id, responde);
            let pergunta = PerguntaDoAceite {
                id,
                quem_liga: pedido.quem_liga,
                quem_repassa: pedido.quem_repassa,
            };
            if let Err(erro) = app.emit(CANAL_DO_ACEITE, &pergunta) {
                tracing::warn!(%erro, "a pergunta do aceite da ponte não chegou à tela");
            }
            let aceites = Arc::clone(&aceites);
            Box::pin(async move {
                let aceito = tokio::time::timeout(PRAZO_PARA_DECIDIR, resposta)
                    .await
                    .ok()
                    .and_then(Result::ok)
                    .unwrap_or(false);
                aceites
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .remove(&id);
                if aceito {
                    seele_server::alcance::encontro::Decisao::Aceito
                } else {
                    seele_server::alcance::encontro::Decisao::Recusado
                }
            })
        });
        AtencoesDaSala {
            repasse: Some(repasse),
            aceite: Some(aceite),
        }
    }

    /// O atendente da sala: a política da hora, a faixa fixa do repasse e o
    /// pedido dela ao roteador. Fica guardado para a tela e para descer com a
    /// sala.
    fn montar_atendente(
        self: &Arc<Self>,
        semente: [u8; 32],
        opcao: &Arc<OpcaoDoRepasse>,
        e_amigo: impl Fn(&seele_ffi::Codigo) -> bool + Send + Sync + 'static,
    ) -> Arc<AtendenteDoRepasse> {
        let estado = Arc::clone(self);
        let opcao_da_politica = Arc::clone(opcao);
        let atendente = Arc::new(
            AtendenteDoRepasse::novo(semente, e_amigo, move || {
                estado.politica_com(&opcao_da_politica)
            })
            .com_portas(PORTAS_DO_REPASSE)
            .com_mapeador(mapeador(Arc::clone(&self.sala_no_roteador))),
        );
        *self
            .atendente
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(Arc::clone(&atendente));
        atendente
    }

    /// Lê a rede medida agora e de minuto em minuto, e guarda o uso do
    /// repasse, enquanto o atendente viver. A cada volta, o atendente se
    /// arruma: o repasse ocioso desce e a faixa volta ao roteador.
    fn volta_de_fundo(&self, atendente: &Arc<AtendenteDoRepasse>, opcao: &Arc<OpcaoDoRepasse>) {
        let Ok(tokio) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let atendente = Arc::downgrade(atendente);
        let opcao = Arc::clone(opcao);
        let rede_medida = Arc::clone(&self.rede_medida);
        tokio.spawn(async move {
            loop {
                let medida = tokio::task::spawn_blocking(crate::rede_medida::medir)
                    .await
                    .ok()
                    .flatten();
                *rede_medida.lock().unwrap_or_else(PoisonError::into_inner) = medida;
                let Some(atendente) = atendente.upgrade() else {
                    return;
                };
                if let Some(total) = atendente.usado_no_mes() {
                    let _ = opcao.anotar_total_do_mes(total);
                }
                // O uso já ficou guardado acima: o repasse ocioso pode descer.
                atendente.arrumar();
                drop(atendente);
                tokio::time::sleep(VOLTA_DE_FUNDO).await;
            }
        });
    }
}

/// **A ponte como o último degrau de uma ligação**: os amigos lembrados como
/// ponte, da agenda; o aceite pedido a quem recebe quando é uma ligação
/// pessoal (`aceite_de`). `None` sem amigo lembrado ou sem ponto: a ligação
/// segue como antes.
pub(crate) fn fonte_da_ligacao(
    config: &str,
    ponto: Option<String>,
    meu_nome: &str,
    aceite_de: Option<seele_ffi::Codigo>,
) -> Option<seele_ffi::FonteDeRelays> {
    let ponto = ponto?;
    let agenda = seele_ffi::agenda::Agenda::abrir(crate::toque::caminho_da_agenda(config)).ok()?;
    let amigos: Vec<AmigoQueRepassa> = agenda
        .amigos_que_repassam()
        .into_iter()
        .map(|contato| AmigoQueRepassa {
            codigo: contato.codigo,
            nome: contato
                .nome
                .clone()
                .or_else(|| contato.apelido.clone())
                .unwrap_or_else(|| contato.codigo.to_string()),
        })
        .collect();
    if amigos.is_empty() {
        return None;
    }
    seele_ffi::fonte_da_ponte(config, ponto, amigos, meu_nome, aceite_de).ok()
}

/// **Por onde a ponte entra numa conexão**, e quem a aceita (desenho de
/// alcance, decisão 6; ADR 0074).
///
/// - `None`: a própria sala desta máquina, que não precisa de ponte;
/// - `Some(Some(código))`: a ligação pessoal (`@CÓDIGO`), com o aceite pedido a
///   quem recebe;
/// - `Some(None)`: a entrada num servidor, **sem aceite a cada entrada**: quem
///   hospeda decidiu de antemão pela opção «aceitar entradas por ponte de
///   amigos», e a entrada declara a ponte ao servidor (protocolo 14).
pub(crate) fn ponte_na_entrada(
    server: &str,
    e_a_propria_sala: bool,
) -> Option<Option<seele_ffi::Codigo>> {
    if e_a_propria_sala {
        return None;
    }
    let pessoal = server
        .trim()
        .strip_prefix('@')
        .and_then(|codigo| seele_ffi::Codigo::ler(codigo).ok());
    Some(pessoal)
}

/// **A escada dos relays de uma ligação** (desenho de alcance, decisão 1; e o
/// degrau Premium do desenho de 03/12/2026, pedaço D, com a correção do dono
/// no mesmo dia), nesta ordem: **o retransmissor do SEELE**, quando quem monta
/// a escada o deu (só nas ligações pessoais, com a credencial e a chave geral
/// ligada, `premium::degrau_do_seele`); a Cloudflare de quem liga; e a ponte de
/// um amigo. Cada degrau só é perguntado sem o de cima.
///
/// O retransmissor do SEELE vem **antes** da Cloudflare porque é para isso que
/// o Premium existe: «quando a pessoa é premium, vai ser usada a VPS do SEELE
/// para facilitar a conexão nas chamadas pessoais». Quem paga não gasta a cota
/// da própria Cloudflare. A Cloudflare continua para todo mundo, Premium ou
/// não: sem o degrau do SEELE, a escada é a de antes.
pub(crate) fn com_a_ponte(
    relays: Option<seele_ffi::RelaysDaLigacao>,
    do_seele: Option<seele_ffi::FonteDeRelays>,
    ponte: Option<seele_ffi::FonteDeRelays>,
) -> Option<seele_ffi::RelaysDaLigacao> {
    let somar_uso_da_cloudflare: Arc<dyn Fn(u64) + Send + Sync> = match &relays {
        Some(relays) => Arc::clone(&relays.somar_uso_da_cloudflare),
        None => Arc::new(|_| {}),
    };
    let mut fontes: Vec<seele_ffi::FonteDeRelays> = Vec::with_capacity(3);
    fontes.extend(do_seele);
    fontes.extend(relays.map(|relays| relays.fonte));
    fontes.extend(ponte);
    let fonte = if fontes.len() > 1 {
        seele_ffi::FonteDeRelays::em_sequencia(fontes)
    } else {
        fontes.pop()?
    };
    Some(seele_ffi::RelaysDaLigacao {
        fonte,
        somar_uso_da_cloudflare,
    })
}

/// Pergunta, numa tarefa de fundo, se o amigo de uma ligação pessoal é ponte
/// (ver [`lembrar_depois_da_conversa`]). Sem runtime (um teste síncrono) ou
/// no modo local, não pergunta nada.
pub(crate) fn lembrar_em_segundo_plano(config: &str, codigo: seele_ffi::Codigo) {
    if crate::modo_local() {
        return;
    }
    let Ok(tokio) = tokio::runtime::Handle::try_current() else {
        return;
    };
    tokio.spawn(lembrar_depois_da_conversa(
        config.to_owned(),
        seele_ffi::ponto_de_encontro(),
        codigo,
    ));
}

/// **Lembrar se um amigo é ponte, depois de uma conversa com ele** (decisão
/// 8): pergunta à sala dele pelo canal selado e guarda na agenda. Só amigos;
/// sem resposta, não muda nada.
pub(crate) async fn lembrar_depois_da_conversa(
    config: String,
    ponto: Option<String>,
    codigo: seele_ffi::Codigo,
) {
    let Some(ponto) = ponto else { return };
    let caminho = crate::toque::caminho_da_agenda(&config);
    let amigo = seele_ffi::agenda::Agenda::abrir(caminho.clone())
        .is_ok_and(|agenda| agenda.buscar(&codigo).is_some_and(|contato| contato.amigo));
    if !amigo {
        return;
    }
    let Some(repassa) = seele_ffi::perguntar_se_repassa(&config, &ponto, &codigo).await else {
        return;
    };
    let quando = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX));
    if let Ok(mut agenda) = seele_ffi::agenda::Agenda::abrir(caminho) {
        match agenda.lembrar_repasse(codigo, repassa, quando) {
            Ok(true) => tracing::info!(repassa, "agenda: um amigo disse se é ponte"),
            Ok(false) => {}
            Err(erro) => tracing::warn!(%erro, "agenda: a lembrança da ponte não gravou"),
        }
    }
}

#[cfg(test)]
mod testes {
    #![allow(clippy::unwrap_used, reason = "num teste, o pânico é o relatório")]

    use super::*;

    /// A ponte entra também na entrada num servidor, sem aceite; na ligação
    /// pessoal, com o aceite de quem recebe; na própria sala, não entra.
    #[test]
    fn a_ponte_entra_no_servidor_sem_aceite_e_na_ligacao_com() {
        let codigo = seele_ffi::Codigo::da_chave(&[7; 32]);
        assert_eq!(
            ponte_na_entrada(&format!("@{codigo}"), false),
            Some(Some(codigo)),
            "ligação pessoal: aceite de quem recebe"
        );
        assert_eq!(
            ponte_na_entrada("casa.example:8383", false),
            Some(None),
            "servidor: a ponte entra, e quem aceita é a opção de quem hospeda"
        );
        assert_eq!(ponte_na_entrada(&format!("@{codigo}"), true), None);
    }

    #[test]
    fn so_ipv6_direto_e_ip_proprio_servem_de_ponte() {
        use seele_server::alcance::Degrau;
        let v4: std::net::SocketAddr = "203.0.113.5:8385".parse().unwrap();
        let v6: std::net::SocketAddr = "[2001:db8::5]:8385".parse().unwrap();
        let alvos = [v4, v6];
        assert_eq!(ip_de_fora(Degrau::EnderecoDireto, &alvos), Some(v4.ip()));
        assert_eq!(ip_de_fora(Degrau::Ipv6Direto, &alvos), Some(v6.ip()));
        assert_eq!(ip_de_fora(Degrau::Ipv6Direto, &[v4]), None, "sem IPv6, não");
        for degrau in [
            Degrau::PortaNoRoteador,
            Degrau::FuroDeNat,
            Degrau::RedeLocalOuVpn,
            Degrau::SoRedeLocal,
            Degrau::SoEstaMaquina,
        ] {
            assert_eq!(ip_de_fora(degrau, &alvos), None, "{degrau:?}");
        }
    }

    #[test]
    fn a_tela_ve_desligada_por_padrao_e_o_motivo_da_hora() {
        let pasta = std::env::temp_dir().join(format!("seele-app-ponte-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        std::fs::create_dir_all(&pasta).unwrap();
        let estado = RepasseDoApp::default();
        let tela = estado.estado(&pasta).unwrap();
        assert!(!tela.opcao.ligada);
        assert_eq!(tela.agora_nao, Some("desligada"));

        estado.opcao(&pasta).unwrap().ligar(true).unwrap();
        // Sem saber a rede: na dúvida, não serve.
        assert_eq!(
            estado.estado(&pasta).unwrap().agora_nao,
            Some("rede_medida")
        );
        *estado.rede_medida.lock().unwrap() = Some(false);
        assert_eq!(
            estado.estado(&pasta).unwrap().agora_nao,
            Some("sem_caminho")
        );
        *estado.ip_de_fora.lock().unwrap() = Some("203.0.113.5".parse().unwrap());
        assert_eq!(estado.estado(&pasta).unwrap().agora_nao, None);
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn so_a_porta_no_roteador_pede_a_faixa_ao_roteador() {
        use seele_server::alcance::Degrau;
        assert!(porta_no_roteador(Degrau::PortaNoRoteador));
        for degrau in [
            Degrau::EnderecoDireto,
            Degrau::Ipv6Direto,
            Degrau::FuroDeNat,
            Degrau::RedeLocalOuVpn,
            Degrau::SoRedeLocal,
            Degrau::SoEstaMaquina,
        ] {
            assert!(!porta_no_roteador(degrau), "{degrau:?}");
        }
    }

    #[tokio::test]
    async fn sem_a_sala_no_roteador_o_roteador_nem_e_perguntado() {
        let pedir = mapeador(Arc::new(Mutex::new(false)));
        let recusa = pedir(PORTAS_DO_REPASSE).await.unwrap_err();
        assert!(recusa.contains("roteador"), "{recusa}");
    }

    #[tokio::test]
    async fn a_tela_conta_a_porta_no_roteador_como_caminho() {
        let pasta =
            std::env::temp_dir().join(format!("seele-app-ponte-roteador-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        std::fs::create_dir_all(&pasta).unwrap();
        let estado = Arc::new(RepasseDoApp::default());
        let opcao = estado.opcao(&pasta).unwrap();
        opcao.ligar(true).unwrap();
        *estado.rede_medida.lock().unwrap() = Some(false);
        let atendente = estado.montar_atendente([0x51; 32], &opcao, |_| true);
        assert_eq!(
            estado.estado(&pasta).unwrap().agora_nao,
            Some("sem_caminho"),
            "a sala sem porta no roteador"
        );
        *estado.sala_no_roteador.lock().unwrap() = true;
        assert_eq!(
            estado.estado(&pasta).unwrap().agora_nao,
            None,
            "a faixa vai ser pedida ao mesmo roteador"
        );
        estado.sala_desceu(&pasta);
        assert!(!*estado.sala_no_roteador.lock().unwrap());
        assert_eq!(atendente.usado_no_mes(), None);
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn um_aceite_respondido_depois_do_prazo_nao_vale() {
        let estado = RepasseDoApp::default();
        assert!(!estado.responder_aceite(7, true), "nada esperando o 7");
        let (responde, mut resposta) = tokio::sync::oneshot::channel();
        estado.aceites.lock().unwrap().insert(3, responde);
        assert!(estado.responder_aceite(3, true));
        assert_eq!(resposta.try_recv(), Ok(true));
        assert!(!estado.responder_aceite(3, false), "respondido uma vez só");
    }

    fn relay(origem: seele_ffi::OrigemDoRelay) -> seele_ffi::Relay {
        seele_ffi::Relay {
            endereco: "127.0.0.1:3478".parse().unwrap(),
            usuario: "u".to_owned(),
            senha: "s".to_owned(),
            origem,
        }
    }

    /// Uma fonte que dá `relays` e conta quantas vezes foi perguntada.
    fn contando(
        relays: Vec<seele_ffi::Relay>,
    ) -> (
        seele_ffi::FonteDeRelays,
        Arc<std::sync::atomic::AtomicUsize>,
    ) {
        let vezes = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let conta = Arc::clone(&vezes);
        let fonte = seele_ffi::FonteDeRelays::nova(move || {
            conta.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            std::future::ready(relays.clone())
        });
        (fonte, vezes)
    }

    /// **A escada, na ordem do desenho**: o retransmissor do SEELE (Premium),
    /// a Cloudflare de quem liga, a ponte de um amigo; cada degrau só sem o de
    /// cima, e sem o degrau do SEELE a escada é a de antes.
    #[tokio::test]
    async fn o_retransmissor_do_seele_vem_antes_da_cloudflare_e_da_ponte() {
        let destino = seele_ffi::DestinoDoRelay {
            ips_do_anfitriao: vec!["203.0.113.7".parse().unwrap()],
        };
        let da_cloudflare = |fonte| seele_ffi::RelaysDaLigacao {
            fonte,
            somar_uso_da_cloudflare: Arc::new(|_| {}),
        };
        let do_seele = vec![relay(seele_ffi::OrigemDoRelay::DoSeele)];
        let cf = vec![relay(seele_ffi::OrigemDoRelay::SuaCloudflare)];
        let da_ponte = vec![relay(seele_ffi::OrigemDoRelay::Repasse {
            nome: "Maria".to_owned(),
        })];

        // Premium com o SEELE respondendo: o do SEELE, e nem a Cloudflare nem
        // a ponte são perguntadas (quem paga não gasta a própria cota).
        let (seele, _) = contando(do_seele.clone());
        let (nuvem, vezes_da_cloudflare) = contando(cf.clone());
        let (ponte, vezes_da_ponte) = contando(da_ponte.clone());
        let escada = com_a_ponte(Some(da_cloudflare(nuvem)), Some(seele), Some(ponte)).unwrap();
        assert_eq!(escada.fonte.pedir(destino.clone()).await, do_seele);
        assert_eq!(
            vezes_da_cloudflare.load(std::sync::atomic::Ordering::SeqCst),
            0
        );
        assert_eq!(vezes_da_ponte.load(std::sync::atomic::Ordering::SeqCst), 0);

        // O do SEELE sem relay (recusado, ou sem credencial): a Cloudflare.
        let (seele, vezes_do_seele) = contando(Vec::new());
        let (nuvem, _) = contando(cf.clone());
        let (ponte, vezes_da_ponte) = contando(da_ponte.clone());
        let escada = com_a_ponte(Some(da_cloudflare(nuvem)), Some(seele), Some(ponte)).unwrap();
        assert_eq!(escada.fonte.pedir(destino.clone()).await, cf);
        assert_eq!(vezes_do_seele.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert_eq!(vezes_da_ponte.load(std::sync::atomic::Ordering::SeqCst), 0);

        // Nem o SEELE nem a Cloudflare: a ponte.
        let (seele, _) = contando(Vec::new());
        let (nuvem, _) = contando(Vec::new());
        let (ponte, _) = contando(da_ponte.clone());
        let escada = com_a_ponte(Some(da_cloudflare(nuvem)), Some(seele), Some(ponte)).unwrap();
        assert_eq!(escada.fonte.pedir(destino.clone()).await, da_ponte);

        // Sem o degrau do SEELE (quem não é Premium): a de antes, Cloudflare
        // primeiro e a ponte depois.
        let (nuvem, _) = contando(cf.clone());
        let (ponte, vezes_da_ponte) = contando(da_ponte.clone());
        let escada = com_a_ponte(Some(da_cloudflare(nuvem)), None, Some(ponte)).unwrap();
        assert_eq!(escada.fonte.pedir(destino.clone()).await, cf);
        assert_eq!(vezes_da_ponte.load(std::sync::atomic::Ordering::SeqCst), 0);
        let (ponte, _) = contando(da_ponte.clone());
        let escada = com_a_ponte(None, None, Some(ponte)).unwrap();
        assert_eq!(escada.fonte.pedir(destino.clone()).await, da_ponte);
        assert!(com_a_ponte(None, None, None).is_none());
    }
}
