//! A sala pessoal desta máquina (tarefa 23 da F7; ADRs 0059 e 0060): a segunda
//! hospedagem do app, a que atende pelo código da pessoa.
//!
//! **Sobe sozinha, em segundo plano, no `setup`.** A escada custa até ~4 s, e
//! a janela não espera por ela: o estado chega à casca pelo canal
//! [`CANAL_DA_SALA`], e quem abrir a tela depois do anúncio lê o mesmo estado
//! pelo comando `estado_da_sala`, no `main.rs` com os outros comandos.
//!
//! - **A semente nunca atravessa a webview.** Ela sai da FFI
//!   (`seele_ffi::semente_da_sala`) só dentro de [`subir_em`], e vai direto a
//!   `Hospedagem::iniciar_sala`. Nenhum comando a devolve; o guarda é
//!   `a_semente_da_sala_nunca_atravessa_a_webview`, no `frontend.rs`.
//! - **O ponto é o da produção**, o mesmo de quem liga
//!   (`seele_ffi::ponto_de_encontro`). Enquanto a VPS não fala o ENC/2, a sala
//!   sobe e registra assim mesmo: sem resposta em dois reavivamentos, o
//!   registro vira [`Registro::SemResposta`], o `seele.log` diz (a linha é do
//!   `seele-server`), e a casca diz «SEU CÓDIGO NÃO ESTÁ ACHÁVEL AGORA». Não há
//!   volta pela versão 1: as marcas da sala só existem assinadas.
//! - **Uma porta 8385 ocupada é dita**, e não engolida: [`FalhaDaSala::PortaOcupada`]
//!   vira a frase «NINGUÉM CONSEGUE TE LIGAR AGORA».

use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager, Runtime};

/// O canal por onde o estado da sala chega à casca.
///
/// Separado do canal de eventos da sessão pelo mesmo motivo do canal do
/// atualizador: a sala vive sem sessão nenhuma, e quem ouve a conversa não tem
/// por que peneirar o estado dela.
pub(crate) const CANAL_DA_SALA: &str = "seele://sala";

/// Como está a sala pessoal desta máquina, do jeito que a casca a recebe.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "estado")]
pub(crate) enum EstadoDaSala {
    /// Subindo: a escada leva até ~4 s. É também o estado antes de a tarefa
    /// do `setup` começar.
    Subindo,
    /// Desligada pela pessoa: «Não receber ligações», no PERFIL. Ninguém
    /// consegue ligar, e é escolha, e não falha.
    Desligada,
    /// No ar, atendendo na porta da sala.
    NoAr {
        /// Se o código está achável pelo ponto de encontro, e por que não.
        registro: Registro,
        /// Windows: o firewall não deixa chegar a este executável, com o motivo,
        /// a frase com o que fazer e se o botão resolve (D-sala-1;
        /// [`crate::firewall::NaTela`]). `None` fora do Windows, quando está tudo
        /// certo e quando não se sabe. A mesma leitura do HOSPEDAR.
        firewall: Option<crate::firewall::NaTela>,
    },
    /// Não subiu, e o motivo.
    Falhou {
        /// Por que não subiu.
        motivo: FalhaDaSala,
    },
}

impl Default for EstadoDaSala {
    /// Subindo: a sala sobe no `setup`, e até a tarefa dele responder, é o que
    /// é verdade.
    fn default() -> Self {
        Self::Subindo
    }
}

/// Se o código desta máquina está achável pelo ponto de encontro (ENC/2), o
/// espelho de `seele_server::alcance::encontro::EstadoDoRegistro` que a casca
/// recebe.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "registro")]
pub(crate) enum Registro {
    /// Sem ponto de encontro: `$SEELE_ENCONTRO` o desligou. Só quem está na
    /// mesma rede acha a sala, e só pelo endereço.
    SemPonto,
    /// Logo depois da subida, antes da primeira resposta do ponto.
    Esperando,
    /// Quem liga pelo código acha esta máquina.
    Registrado,
    /// O ponto recusou porque os relógios diferem demais. Positivo: o daqui
    /// está adiantado.
    RelogioTorto {
        /// O relógio daqui menos o do ponto, em segundos.
        diferenca_s: i64,
    },
    /// O ponto recusou: `velho`, `cheio`, `taxa` ou `relogio`, como o fio diz.
    Recusado {
        /// O motivo, como o fio o escreve.
        motivo: &'static str,
    },
    /// O ponto não aceitou o próprio cookie: esta máquina parece sair para a
    /// internet por mais de um endereço.
    CookieRecusado,
    /// O ponto não respondeu a dois registros seguidos: fora do ar, ou anterior
    /// ao ENC/2.
    SemResposta,
    /// As ligações desta pessoa estão chegando noutro aparelho dela, o último
    /// que ligou o receber (conta SEELE, decisão M): este parou de disputar.
    OutroAparelho,
}

/// Por que a sala não subiu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub(crate) enum FalhaDaSala {
    /// A porta da sala (8385) está em uso: outro SEELE aberto, ou outro
    /// programa. «NINGUÉM CONSEGUE TE LIGAR AGORA».
    PortaOcupada,
    /// A identidade desta máquina não abriu: sem ela não há semente, e sem
    /// semente não há sala.
    IdentidadeIndisponivel,
    /// Qualquer outra falha da subida; o motivo vai ao `seele.log`.
    NaoSubiu,
}

/// O registro, dito à casca.
pub(crate) fn registro_de(
    estado: Option<seele_server::alcance::encontro::EstadoDoRegistro>,
) -> Registro {
    use seele_server::alcance::encontro::EstadoDoRegistro as Estado;
    match estado {
        None => Registro::SemPonto,
        Some(Estado::Esperando) => Registro::Esperando,
        Some(Estado::Registrado) => Registro::Registrado,
        Some(Estado::RelogioTorto { diferenca_s }) => Registro::RelogioTorto { diferenca_s },
        Some(Estado::Recusado(motivo)) => Registro::Recusado {
            motivo: motivo.texto(),
        },
        Some(Estado::CookieRecusado) => Registro::CookieRecusado,
        Some(Estado::SemResposta) => Registro::SemResposta,
        Some(Estado::OutroAparelho { .. }) => Registro::OutroAparelho,
    }
}

/// Sobe a sala desta máquina: a semente e o apelido da pasta de dados
/// `config`, na `porta`, registrando no `ponto` quando há.
///
/// Separada de [`subir`] para o teste subir uma sala de verdade sem janela:
/// porta zero e sem ponto (`sem_atencoes`).
///
/// `atencoes` monta o que a sala atende além do `CHAMADO` (a ponte de um amigo
/// e o aceite: `crate::repasse_de_amigo`); quem a chama com a semente é a
/// própria subida da sala, no `seele-server`.
pub(crate) async fn subir_em(
    config: &str,
    porta: u16,
    ponto: Option<String>,
    atencoes: impl FnOnce(&[u8; 32]) -> seele_server::alcance::encontro::AtencoesDaSala,
) -> Result<seele_server::hospedagem::Hospedagem, FalhaDaSala> {
    let semente = seele_ffi::semente_da_sala(config).map_err(|erro| {
        tracing::warn!(
            ?erro,
            "a sala não sobe: a identidade desta máquina não abriu"
        );
        FalhaDaSala::IdentidadeIndisponivel
    })?;
    // O apelido com que se entra, quando a pessoa já disse um. É o nome da
    // conta de quem recebe, na sala: quem liga vê o nome que quem recebe usa.
    let apelido =
        seele_ffi::preferences::Preferences::open(std::path::Path::new(config).join("preferences"))
            .ok()
            .and_then(|preferencias| preferencias.nickname().map(str::to_owned))
            .unwrap_or_else(|| "SEELE".to_owned());
    let apelido = nome_da_sala(&apelido);
    // **O modo local (E9), só na build de teste**: a sala sobe só em loopback,
    // sem escada e sem registro no ponto de encontro. Ver `crate::modo_local`.
    let subida = if crate::modo_local() {
        tracing::info!("modo local: a sala pessoal sobe sem escada, só em loopback");
        // O simulador de iOS divide a rede com o Mac. Só nessa prévia local
        // deixe o sistema escolher uma porta livre para a sala pessoal,
        // preservando a 8385 do desktop e a porta pedida em testes explícitos.
        #[cfg(all(debug_assertions, target_os = "ios", target_env = "sim"))]
        let porta = if porta == seele_server::hospedagem::PORTA_DA_SALA {
            0
        } else {
            porta
        };
        seele_server::hospedagem::Hospedagem::iniciar_sala_local(porta, semente.bytes(), apelido)
            .await
    } else {
        // Este aparelho no registro (decisão M): o id guardado com a
        // identidade e a hora em que o receber ligou, que é agora.
        let aparelho = seele_ffi::aparelho_desta_maquina(config).map(|id| {
            seele_server::alcance::encontro::Aparelho {
                id,
                ligou: std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs()),
            }
        });
        seele_server::hospedagem::Hospedagem::iniciar_sala_completa(
            porta,
            semente.bytes(),
            apelido,
            ponto,
            aparelho,
            atencoes,
        )
        .await
    };
    subida.map_err(|erro| {
        let falha = match crate::classificar(&erro) {
            crate::FalhaAoHospedar::PortaOcupada => FalhaDaSala::PortaOcupada,
            _ => FalhaDaSala::NaoSubiu,
        };
        tracing::warn!(?falha, erro = %format!("{erro:#}"), "a sala pessoal não subiu");
        falha
    })
}

/// A sala sem a ponte de um amigo nem o aceite: a dos testes.
#[cfg(test)]
pub(crate) fn sem_atencoes(_: &[u8; 32]) -> seele_server::alcance::encontro::AtencoesDaSala {
    seele_server::alcance::encontro::AtencoesDaSala::default()
}

/// O nome com que a sala sobe: o apelido gravado, **cortado na última fronteira
/// de caractere dentro do teto do nome do servidor** (lote S64 da F5; pendência
/// 58, item 55).
///
/// O nome vai no `Session` de quem entra, sob o teto do fio, em bytes. Um
/// apelido gravado antes do lote C55 pode passar dele: a v0.15.1 contava 32
/// caracteres no perfil, e 22 ideogramas são 66 B. Sem o corte, a sala subia e
/// tocava, e quem entrava, já atendido, era recusado com `ProtocolViolation`, o
/// dono inclusive («PROTOCOLO VIOLADO», na janela dele).
///
/// Cortado, e não trocado pelo «SEELE»: quem liga continua lendo o nome de
/// quem recebe. Só o nome do servidor tem teto aqui: a conta de quem recebe
/// aceita o mesmo nome, e ele não sai da sala enquanto o dono não entra, e o
/// dono entra com um apelido que cabe (o C55 recusa o outro antes de discar).
fn nome_da_sala(apelido: &str) -> &str {
    let teto = seele_ffi::Connection::limites_dos_campos().nome_do_servidor;
    if apelido.len() <= teto {
        return apelido;
    }
    let cortado = &apelido[..apelido.floor_char_boundary(teto)];
    tracing::warn!(
        bytes = apelido.len(),
        teto,
        ficou = cortado.len(),
        "o apelido gravado passa do teto do nome do servidor, em bytes: a sala sobe com ele \
         cortado, e o PERFIL o mostra inteiro"
    );
    cortado
}

/// Onde e como a sala sobe. A janela de verdade usa [`Subida::da_producao`];
/// os testes sobem com porta zero e sem ponto.
pub(crate) struct Subida {
    /// A pasta de dados: a identidade, o apelido e a escolha de receber.
    pub(crate) config: String,
    /// A porta da sala.
    pub(crate) porta: u16,
    /// O ponto de encontro em que a sala se registra.
    pub(crate) ponto: Option<String>,
}

impl Subida {
    /// A da janela: a pasta de dados do app, a porta da sala (8385), e o ponto
    /// de quem liga, que é a leitura única do ambiente.
    pub(crate) fn da_producao(app: &AppHandle) -> Self {
        Self {
            config: crate::config_dir(app),
            porta: seele_server::hospedagem::PORTA_DA_SALA,
            ponto: seele_ffi::ponto_de_encontro(),
        }
    }
}

/// A subida do `setup`: respeita «Não receber ligações». Roda numa tarefa
/// própria.
pub(crate) async fn subir<R: Runtime>(app: AppHandle<R>, subida: Subida) {
    let receber = seele_ffi::preferences::Preferences::open(
        std::path::Path::new(&subida.config).join("preferences"),
    )
    .map_or(true, |preferencias| preferencias.receber_ligacoes());
    if !receber {
        anunciar(&app, EstadoDaSala::Desligada);
        return;
    }
    subir_agora(app, subida).await;
}

/// Sobe a sala, guarda-a nas hospedagens e anuncia cada mudança do registro
/// até ela cair.
pub(crate) async fn subir_agora<R: Runtime>(app: AppHandle<R>, subida: Subida) {
    anunciar(&app, EstadoDaSala::Subindo);
    let repasse = app
        .try_state::<Arc<crate::repasse_de_amigo::RepasseDoApp>>()
        .map(|estado| Arc::clone(&estado));
    let atencoes = |semente: &[u8; 32]| {
        repasse.as_ref().map_or_else(Default::default, |repasse| {
            repasse.atencoes(&app, &subida.config, *semente)
        })
    };
    let sala = match subir_em(&subida.config, subida.porta, subida.ponto, atencoes).await {
        Ok(sala) => sala,
        Err(motivo) => {
            anunciar(&app, EstadoDaSala::Falhou { motivo });
            return;
        }
    };
    // A ponte de um amigo só serve com caminho alcançável: o IP de fora sai
    // do alcance desta sala.
    if let Some(repasse) = &repasse {
        repasse.anotar_alcance(sala.alcance());
    }
    // **O relay de quem hospeda** (plano de alcance, onda 3, parte H): quem
    // liga sem caminho direto entra pela Cloudflare de quem recebe.
    sala.usar_o_relay(crate::rede::relay_de_quem_hospeda_do_app(&app));
    let registro = sala.registro_no_quarto();
    let recepcao = sala.recepcao();
    // **Os bloqueados da agenda, antes de tudo o mais.** A sala já aceita
    // conexões quando `iniciar_sala` volta, e cada linha daqui até lá é uma
    // janela em que quem foi bloqueado tocaria.
    if let Some(recepcao) = &recepcao {
        aplicar_os_bloqueados(recepcao, &subida.config);
    }
    // Assinada **antes** de a sala ir para as hospedagens: um toque que chegue
    // no instante seguinte já tem quem o ouça.
    let campainha = recepcao.map(|recepcao| recepcao.assinar());
    if let Some(largada) = guardar_se_ainda_subindo(&app.state::<crate::Session>(), sala) {
        tracing::info!("a sala terminou de subir depois de desligada, e desce");
        largada.encerrar().await;
        return;
    }
    match campainha {
        Some(avisos) => {
            let alarme = crate::toque::AlarmeDaJanela::novo(app.clone(), subida.config.clone());
            tokio::spawn(crate::toque::ouvir(
                app.clone(),
                avisos,
                subida.config.clone(),
                alarme,
            ));
        }
        None => tracing::error!("a sala subiu sem campainha: ninguém vai ouvir quem tocar"),
    }
    let firewall = crate::firewall_deste_executavel();
    let no_ar = |registro| EstadoDaSala::NoAr {
        registro,
        firewall: firewall.clone(),
    };
    let Some(mut registro) = registro else {
        anunciar(&app, no_ar(Registro::SemPonto));
        return;
    };
    let primeiro = *registro.borrow_and_update();
    anunciar(&app, no_ar(registro_de(Some(primeiro))));
    // Até a sala cair: o emissor do registro vive com a escada dela.
    while registro.changed().await.is_ok() {
        let agora = *registro.borrow_and_update();
        anunciar(&app, no_ar(registro_de(Some(agora))));
    }
}

/// Guarda nas hospedagens a sala que acabou de subir, **se ninguém a desligou
/// enquanto ela subia**: a escada leva segundos, e a pessoa pode desligar no
/// meio dela. Devolve a sala a quem chamou, para descer, quando o estado já
/// não é [`EstadoDaSala::Subindo`]; `None` é a sala guardada.
pub(crate) fn guardar_se_ainda_subindo(
    sessao: &crate::Session,
    sala: seele_server::hospedagem::Hospedagem,
) -> Option<seele_server::hospedagem::Hospedagem> {
    let Ok(mut hospedagens) = sessao.hospedagens.lock() else {
        tracing::error!("a sala subiu e não há onde guardá-la: as hospedagens envenenaram");
        return Some(sala);
    };
    let subindo = sessao
        .sala
        .lock()
        .is_ok_and(|estado| *estado == EstadoDaSala::Subindo);
    if !subindo {
        return Some(sala);
    }
    hospedagens.pessoal = Some(crate::Hospedado::novo(sala, None));
    None
}

/// Desliga a sala: «Não receber ligações». Quem estiver nela, ou tocando,
/// ouve «chamada encerrada».
///
/// O estado vira [`EstadoDaSala::Desligada`] **antes** da despedida: uma
/// subida em curso confere o estado ao terminar
/// ([`guardar_se_ainda_subindo`]), e desce sozinha.
///
/// `encerrar`, e não o `despedir` da saída do app: os dois avisam quem está
/// dentro, e só o `encerrar` espera a porta voltar ao sistema. O app continua
/// aberto, e religar em seguida tem de achar a 8385 livre.
pub(crate) async fn desligar<R: Runtime>(app: &AppHandle<R>) {
    let sala = app
        .state::<crate::Session>()
        .hospedagens
        .lock()
        .ok()
        .and_then(|mut hospedagens| hospedagens.pessoal.take());
    anunciar(app, EstadoDaSala::Desligada);
    if let Some(sala) = sala {
        sala.hospedagem.encerrar().await;
    }
    // A ponte desce com a sala, e o que passou no mês fica guardado.
    if let Some(repasse) = app.try_state::<Arc<crate::repasse_de_amigo::RepasseDoApp>>() {
        repasse.sala_desceu(std::path::Path::new(&crate::config_dir(app)));
    }
}

/// A porta em que a sala desta máquina atende, quando está no ar.
pub(crate) fn porta_da_sala(sessao: &crate::Session) -> Option<u16> {
    sessao.hospedagens.lock().ok().and_then(|hospedagens| {
        hospedagens
            .pessoal
            .as_ref()
            .map(|sala| sala.hospedagem.endereco().port())
    })
}

/// Se `server` é a sala desta máquina: um endereço desta máquina, na porta em
/// que a sala atende.
pub(crate) fn e_a_sala_daqui(server: &str, porta_da_sala: Option<u16>) -> bool {
    porta_da_sala.is_some() && crate::porta_desta_maquina(server) == porta_da_sala
}

/// O código que o `connect` confere quando o alvo é a sala desta máquina: o
/// desta máquina (o ATENDER, tarefa 27 da F7). `None` para todo outro alvo.
///
/// A sala apresenta a chave da pessoa, e não um certificado que lista nenhuma
/// guardou: sem isto, entrar na própria sala seria um primeiro contato cego.
pub(crate) fn codigo_se_for_a_sala(
    sessao: &crate::Session,
    server: &str,
    home: &str,
) -> Option<seele_ffi::Codigo> {
    if !e_a_sala_daqui(server, porta_da_sala(sessao)) {
        return None;
    }
    seele_ffi::codigo_desta_maquina(home)
        .map_err(|erro| {
            tracing::warn!(
                ?erro,
                "o código desta máquina não saiu: a entrada na sala segue sem conferi-lo"
            );
        })
        .ok()
}

/// O que o ATENDER devolve à casca.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub(crate) struct Atendido {
    /// A sessão desta janela já está na sala: atender acaba aqui.
    pub(crate) ja_na_sala: bool,
    /// Onde a casca entra para atender, quando não está: a sala desta máquina.
    /// O `connect` a confere pelo código desta máquina ([`codigo_se_for_a_sala`]).
    pub(crate) alvo: String,
}

/// Por que atender, recusar ou encerrar não aconteceu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub(crate) enum FalhaAoAtender {
    /// A sala não está no ar.
    SemSala,
    /// O toque já tinha parado: quem ligava desistiu, o prazo venceu, ou ele já
    /// foi decidido.
    JaParou,
}

/// A campainha da sala no ar, e a porta dela.
fn campainha(
    sessao: &crate::Session,
) -> Result<(std::sync::Arc<seele_server::recepcao::Recepcao>, u16), FalhaAoAtender> {
    let hospedagens = sessao
        .hospedagens
        .lock()
        .map_err(|_| FalhaAoAtender::SemSala)?;
    let sala = hospedagens
        .pessoal
        .as_ref()
        .ok_or(FalhaAoAtender::SemSala)?;
    let recepcao = sala.hospedagem.recepcao().ok_or(FalhaAoAtender::SemSala)?;
    Ok((recepcao, sala.hospedagem.endereco().port()))
}

/// O toque de `quem`, se ainda toca.
fn toque_de(
    sessao: &crate::Session,
    quem: &str,
) -> Result<seele_server::campainha::IdDoToque, FalhaAoAtender> {
    sessao
        .toques
        .lock()
        .ok()
        .and_then(|toques| toques.de(quem))
        .ok_or(FalhaAoAtender::JaParou)
}

/// ATENDER, os dois primeiros passos de «Atender, nesta ordem» (spec de 23/09):
/// decidir na campainha, e parar aí se a sessão já está na sala. O resto
/// (desmontar só o cliente e entrar na sala) é da casca, pelo `connect`, com o
/// [`Atendido::alvo`].
pub(crate) fn atender_em(sessao: &crate::Session, quem: &str) -> Result<Atendido, FalhaAoAtender> {
    let (recepcao, porta) = campainha(sessao)?;
    let toque = toque_de(sessao, quem)?;
    if !recepcao.atender(toque) {
        return Err(FalhaAoAtender::JaParou);
    }
    Ok(Atendido {
        ja_na_sala: crate::onde_estou_na(sessao) == crate::OndeEstou::Pessoal,
        alvo: format!("127.0.0.1:{porta}"),
    })
}

/// RECUSAR: quem ligava ouve a recusa, e a campainha segura um novo toque dela
/// por um tempo.
pub(crate) fn recusar_em(sessao: &crate::Session, quem: &str) -> Result<(), FalhaAoAtender> {
    let (recepcao, _) = campainha(sessao)?;
    let toque = toque_de(sessao, quem)?;
    if recepcao.recusar(toque) {
        Ok(())
    } else {
        Err(FalhaAoAtender::JaParou)
    }
}

/// Encerra a ligação: quem estava dentro ouve «chamada encerrada». Devolve
/// quantos estavam.
///
/// É a saída da falha dupla do ATENDER: quem recebe não conseguiu entrar na
/// própria sala, e quem já foi atendido não pode ficar lá sozinho. Quando quem
/// recebe está na sala, sair dela já encerra (a sessão dele avisa a
/// campainha, no `seele-server`).
pub(crate) fn encerrar_a_ligacao_em(sessao: &crate::Session) -> Result<usize, FalhaAoAtender> {
    let (recepcao, _) = campainha(sessao)?;
    Ok(recepcao.desligar().len())
}

/// SEU CÓDIGO: o código desta máquina, o do dono da sala que ela sobe.
pub(crate) fn meu_codigo_em(config: &str) -> Option<String> {
    seele_ffi::codigo_desta_maquina(config)
        .map(|codigo| codigo.to_string())
        .map_err(|erro| tracing::warn!(?erro, "SEU CÓDIGO não saiu: a identidade não abriu"))
        .ok()
}

/// Por que a agenda não mudou.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub(crate) enum FalhaNaAgenda {
    /// O texto não é um código: o verificador não fecha.
    CodigoInvalido,
    /// É o código desta máquina: ninguém é amigo de si mesmo. Só o
    /// `adicionar_amigo` recusa por isto.
    SeuCodigo,
    /// A agenda não abriu ou não gravou; o motivo vai ao `seele.log`.
    NaoGravou,
}

/// Uma pessoa da agenda, do jeito que a tela a mostra.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub(crate) struct ContatoNaTela {
    /// O código: a única coisa da linha que é prova.
    pub(crate) codigo: String,
    /// Como **eu** chamo esta pessoa.
    pub(crate) nome: Option<String>,
    /// O apelido que ela usou da última vez: o que **ela** diz.
    pub(crate) apelido: Option<String>,
    /// A última ligação, em segundos desde a época.
    pub(crate) visto_em: Option<i64>,
    /// `liguei`, `recebi` ou `perdida`.
    pub(crate) direcao: Option<&'static str>,
    /// Se as ligações dela são recusadas sem tocar.
    pub(crate) bloqueado: bool,
    /// Se eu a pus na lista de amigos.
    pub(crate) amigo: bool,
    /// O alvo canônico com que se liga para ela, `@CÓDIGO`
    /// (`seele_ffi::alvo_do_codigo`): o `server` do `connect`. A tela não o
    /// monta.
    pub(crate) alvo: String,
}

impl ContatoNaTela {
    fn de(contato: &seele_ffi::agenda::Contato) -> Self {
        use seele_ffi::agenda::Direcao;
        Self {
            codigo: contato.codigo.to_string(),
            nome: contato.nome.clone(),
            apelido: contato.apelido.clone(),
            visto_em: contato.visto_em,
            direcao: contato.direcao.map(|direcao| match direcao {
                Direcao::Liguei => "liguei",
                Direcao::Recebi => "recebi",
                Direcao::Perdida => "perdida",
            }),
            bloqueado: contato.bloqueado,
            amigo: contato.amigo,
            alvo: seele_ffi::alvo_do_codigo(&contato.codigo),
        }
    }
}

fn agenda_em(config: &str) -> Result<seele_ffi::agenda::Agenda, FalhaNaAgenda> {
    seele_ffi::agenda::Agenda::abrir(crate::toque::caminho_da_agenda(config)).map_err(|erro| {
        tracing::warn!(erro = %format!("{erro:#}"), "a agenda não abriu");
        FalhaNaAgenda::NaoGravou
    })
}

fn codigo_lido(codigo: &str) -> Result<seele_ffi::Codigo, FalhaNaAgenda> {
    seele_ffi::Codigo::ler(codigo).map_err(|_| FalhaNaAgenda::CodigoInvalido)
}

/// A agenda, para a tela.
pub(crate) fn contatos_em(config: &str) -> Result<Vec<ContatoNaTela>, FalhaNaAgenda> {
    Ok(agenda_em(config)?
        .listar()
        .iter()
        .map(ContatoNaTela::de)
        .collect())
}

/// A lista de amigos, para a tela: os contatos que a pessoa adicionou, na
/// ordem do arquivo.
pub(crate) fn amigos_em(config: &str) -> Result<Vec<ContatoNaTela>, FalhaNaAgenda> {
    Ok(agenda_em(config)?.amigos().map(ContatoNaTela::de).collect())
}

/// Põe um código na lista de amigos, com o nome, quando vem um. Recusa o que
/// não fecha e o código desta máquina **antes** de abrir a agenda: nada é
/// gravado. Sem a identidade, nenhum código é «o seu», como no `ler_entrada`.
pub(crate) fn adicionar_amigo_em(
    config: &str,
    codigo: &str,
    nome: Option<&str>,
) -> Result<(), FalhaNaAgenda> {
    let codigo = codigo_lido(codigo)?;
    if seele_ffi::codigo_desta_maquina(config).is_ok_and(|meu| meu == codigo) {
        return Err(FalhaNaAgenda::SeuCodigo);
    }
    agenda_em(config)?
        .adicionar_amigo(codigo, nome.unwrap_or_default())
        .map_err(|erro| {
            tracing::warn!(erro = %format!("{erro:#}"), "o amigo não foi gravado na agenda");
            FalhaNaAgenda::NaoGravou
        })
}

/// Tira da lista de amigos, e só: o nome, o histórico, o bloqueio e o pin
/// ficam.
pub(crate) fn tirar_dos_amigos_em(config: &str, codigo: &str) -> Result<(), FalhaNaAgenda> {
    let codigo = codigo_lido(codigo)?;
    agenda_em(config)?.tirar_dos_amigos(codigo).map_err(|erro| {
        tracing::warn!(erro = %format!("{erro:#}"), "o amigo não foi tirado da agenda");
        FalhaNaAgenda::NaoGravou
    })
}

/// Dá um nome a uma pessoa da agenda. Um nome vazio tira o nome.
pub(crate) fn dar_nome_em(config: &str, codigo: &str, nome: &str) -> Result<(), FalhaNaAgenda> {
    let codigo = codigo_lido(codigo)?;
    agenda_em(config)?.dar_nome(codigo, nome).map_err(|erro| {
        tracing::warn!(erro = %format!("{erro:#}"), "o nome não foi gravado na agenda");
        FalhaNaAgenda::NaoGravou
    })
}

/// Bloqueia ou desbloqueia, e leva a lista à campainha **ao vivo**: quem estava
/// tocando e passou a estar bloqueado para de tocar como recusado.
pub(crate) fn bloquear_em(
    sessao: &crate::Session,
    config: &str,
    codigo: &str,
    bloqueado: bool,
) -> Result<(), FalhaNaAgenda> {
    let codigo = codigo_lido(codigo)?;
    let mut agenda = agenda_em(config)?;
    agenda.bloquear(codigo, bloqueado).map_err(|erro| {
        tracing::warn!(erro = %format!("{erro:#}"), "o bloqueio não foi gravado na agenda");
        FalhaNaAgenda::NaoGravou
    })?;
    if let Ok((recepcao, _)) = campainha(sessao) {
        recepcao.definir_bloqueados(agenda.bloqueados());
    }
    Ok(())
}

/// A lista de bloqueados da agenda, levada à campainha que acabou de subir.
fn aplicar_os_bloqueados(recepcao: &seele_server::recepcao::Recepcao, config: &str) {
    match agenda_em(config) {
        Ok(agenda) => recepcao.definir_bloqueados(agenda.bloqueados()),
        Err(_) => tracing::warn!(
            "a sala subiu sem a lista de bloqueados: a agenda não abriu, e quem foi bloqueado \
             toca"
        ),
    }
}

/// Guarda o estado, para quem perguntar depois, e o anuncia à casca.
fn anunciar<R: Runtime>(app: &AppHandle<R>, estado: EstadoDaSala) {
    tracing::info!(?estado, "sala pessoal");
    if let Ok(mut guardado) = app.state::<crate::Session>().sala.lock() {
        guardado.clone_from(&estado);
    }
    if let Err(erro) = app.emit(CANAL_DA_SALA, &estado) {
        tracing::warn!(%erro, "o estado da sala não chegou à casca");
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "num teste, o pânico é o relatório"
)]
mod a_sala_pessoal {
    use super::{
        adicionar_amigo_em, amigos_em, atender_em, bloquear_em, contatos_em, dar_nome_em, desligar,
        e_a_sala_daqui, encerrar_a_ligacao_em, guardar_se_ainda_subindo, meu_codigo_em,
        porta_da_sala, recusar_em, registro_de, subir, subir_em, tirar_dos_amigos_em, Atendido,
        ContatoNaTela, EstadoDaSala, FalhaAoAtender, FalhaDaSala, FalhaNaAgenda, Registro, Subida,
    };
    use tauri::Manager;

    /// Uma pasta de dados com a chave desta «máquina» dentro.
    fn casa_com_a_chave(semente: u8) -> tempfile::TempDir {
        let casa = tempfile::tempdir().unwrap();
        std::fs::write(casa.path().join("identity.key"), [semente; 32]).unwrap();
        casa
    }

    #[tokio::test]
    async fn a_sala_sobe_com_a_chave_desta_maquina_e_com_a_campainha() {
        let casa = casa_com_a_chave(3);
        let sala = subir_em(casa.path().to_str().unwrap(), 0, None, super::sem_atencoes)
            .await
            .expect("a sala não subiu");
        // **A impressão da sala é a da chave da pessoa** desde o enlace da 0.17
        // (D3 do E): o DTLS da sala é efêmero, e quem liga pelo código confere
        // a apresentação assinada e pina o SHA-256 da chave pública
        // (`seele_core::client::conferir_quem_atendeu`). É a mesma conta da
        // impressão desta máquina (`key_fingerprint`), então a sala de pé tem
        // de dizer exatamente essa. O certificado de `Identity::da_semente`,
        // que era a impressão até a 0.16, não é mais o que se pina.
        let desta_maquina =
            seele_ffi::impressao_desta_maquina(casa.path().to_str().unwrap()).unwrap();
        assert_eq!(
            sala.impressao_digital(),
            desta_maquina,
            "a sala subiu com outra chave: o código desta máquina não tocaria nela"
        );
        let de_outra = casa_com_a_chave(4);
        assert_ne!(
            sala.impressao_digital(),
            seele_ffi::impressao_desta_maquina(de_outra.path().to_str().unwrap()).unwrap(),
            "a impressão da sala não depende da chave"
        );
        assert!(sala.recepcao().is_some(), "a sala subiu sem campainha");
        sala.encerrar().await;
    }

    #[test]
    fn a_porta_ocupada_e_dita() {
        // O teste do modo local muda a variável do processo. Mantenha o
        // mesmo modo da primeira escuta até a última, sem mudar o ambiente.
        let _vez = crate::a_entrada_velha_que_chega_tarde::vez();
        crate::a_entrada_velha_que_chega_tarde::runtime().block_on(conferir_ocupantes());
    }

    async fn conferir_ocupantes() {
        // **Três ocupantes, e não só o `[::]` do `std`** (pendência 65): este
        // teste rodou pela primeira vez no Windows em 15/10 e reprovou — o
        // `[::]` do `std` lá é só IPv6, e a sala subia ao lado dele, só em IPv4.
        // Na escuta completa, os três são «a porta 8385 está em uso».
        let casa = casa_com_a_chave(3);
        let outra_casa = casa_com_a_chave(4);
        let Ok(outra) = subir_em(
            outra_casa.path().to_str().unwrap(),
            0,
            None,
            super::sem_atencoes,
        )
        .await
        else {
            panic!("a primeira sala não subiu");
        };
        let porta = outra.endereco().port();
        let so_quatro = std::net::UdpSocket::bind("0.0.0.0:0").unwrap();
        // A porta sorteada pelo IPv6 pode já estar ocupada em IPv4, até
        // pelo vizinho acima. Confira que o terceiro caso isola mesmo o IPv6.
        let so_seis = (0..8)
            .find_map(|_| {
                use socket2::{Domain, Protocol, Socket, Type};
                let socket = Socket::new(Domain::IPV6, Type::DGRAM, Some(Protocol::UDP)).unwrap();
                socket.set_only_v6(true).unwrap();
                socket
                    .bind(&std::net::SocketAddr::from((std::net::Ipv6Addr::UNSPECIFIED, 0)).into())
                    .unwrap();
                let porta = socket.local_addr().unwrap().as_socket().unwrap().port();
                match std::net::UdpSocket::bind(("127.0.0.1", porta)) {
                    Ok(_) => Some(socket),
                    Err(erro) if erro.kind() == std::io::ErrorKind::AddrInUse => None,
                    Err(erro) => panic!("não foi possível conferir a porta local: {erro}"),
                }
            })
            .expect("uma porta ocupada só em IPv6");
        for (quem, porta, so_ipv6) in [
            ("outra sala", porta, false),
            (
                "um programa só IPv4",
                so_quatro.local_addr().unwrap().port(),
                false,
            ),
            (
                "um programa só IPv6",
                so_seis.local_addr().unwrap().as_socket().unwrap().port(),
                true,
            ),
        ] {
            let subida = subir_em(
                casa.path().to_str().unwrap(),
                porta,
                None,
                super::sem_atencoes,
            )
            .await;
            if so_ipv6 && crate::modo_local() {
                // O modo local pede exclusivamente 127.0.0.1. O socket
                // IPV6_V6ONLY não ocupa esse endereço nem essa família.
                let sala = subida.expect("a porta IPv4 local continua disponível");
                assert_eq!(
                    sala.endereco(),
                    std::net::SocketAddr::from(([127, 0, 0, 1], porta))
                );
                sala.encerrar().await;
                continue;
            }
            assert_eq!(
                subida.as_ref().err(),
                Some(&FalhaDaSala::PortaOcupada),
                "com {quem} na porta {porta}, a sala subiu ou falhou por outro motivo, e a \
                 casca não diria «a porta 8385 está em uso»"
            );
            if let Ok(sala) = subida {
                sala.encerrar().await;
            }
        }
        outra.encerrar().await;
        drop((so_quatro, so_seis));
    }

    #[tokio::test]
    async fn sem_a_identidade_a_sala_diz_por_que() {
        // A pasta de dados é um arquivo: a chave não tem onde ser criada.
        let arquivo = tempfile::NamedTempFile::new().unwrap();
        let subida = subir_em(
            arquivo.path().to_str().unwrap(),
            0,
            None,
            super::sem_atencoes,
        )
        .await;
        assert_eq!(subida.err(), Some(FalhaDaSala::IdentidadeIndisponivel));
    }

    #[test]
    fn cada_estado_do_registro_chega_a_casca_com_o_seu_nome() {
        use seele_server::alcance::encontro::EstadoDoRegistro as E;
        assert_eq!(registro_de(None), Registro::SemPonto);
        assert_eq!(registro_de(Some(E::Esperando)), Registro::Esperando);
        assert_eq!(registro_de(Some(E::Registrado)), Registro::Registrado);
        assert_eq!(
            registro_de(Some(E::RelogioTorto { diferenca_s: -400 })),
            Registro::RelogioTorto { diferenca_s: -400 }
        );
        assert_eq!(
            registro_de(Some(E::CookieRecusado)),
            Registro::CookieRecusado
        );
        assert_eq!(registro_de(Some(E::SemResposta)), Registro::SemResposta);
        // O `Recusado` não se monta daqui: o motivo é do `seele-proto`, que o
        // app não vê, e chega como `Motivo::texto`, o nome do fio.
    }

    #[test]
    fn o_estado_chega_a_casca_com_os_nomes_que_ela_le() {
        let estado = EstadoDaSala::NoAr {
            registro: Registro::RelogioTorto { diferenca_s: 400 },
            firewall: None,
        };
        assert_eq!(
            serde_json::to_value(&estado).unwrap(),
            serde_json::json!({
                "estado": "NoAr",
                "registro": { "registro": "RelogioTorto", "diferenca_s": 400 },
                "firewall": null,
            })
        );
        // E o firewall com o motivo e o botão, com os nomes que a
        // `camada-sala.js` e a `tela-boot.js` leem.
        let com_firewall = EstadoDaSala::NoAr {
            registro: Registro::Registrado,
            firewall: Some(crate::firewall::NaTela {
                motivo: crate::firewall::Motivo::OutraCopia,
                frase: "a frase".to_owned(),
                abrir_resolve: false,
            }),
        };
        assert_eq!(
            serde_json::to_value(&com_firewall)
                .unwrap()
                .get("firewall")
                .cloned()
                .unwrap(),
            serde_json::json!({ "motivo": "OutraCopia", "frase": "a frase", "abrir_resolve": false })
        );
        assert_eq!(
            serde_json::to_value(EstadoDaSala::Falhou {
                motivo: FalhaDaSala::PortaOcupada
            })
            .unwrap(),
            serde_json::json!({ "estado": "Falhou", "motivo": "PortaOcupada" })
        );
    }

    /// O app de verdade não sobe sem janela; o runtime falso do Tauri sobe, com a
    /// mesma `Session` que o `main` gerencia.
    fn app_de_teste() -> tauri::App<tauri::test::MockRuntime> {
        tauri::test::mock_builder()
            .manage(crate::Session::default())
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .expect("o app de teste não montou")
    }

    /// A subida de um teste: porta zero e sem ponto de encontro.
    fn subida_de_teste(casa: &tempfile::TempDir) -> Subida {
        Subida {
            config: casa.path().to_str().unwrap().to_owned(),
            porta: 0,
            ponto: None,
        }
    }

    fn estado(app: &tauri::App<tauri::test::MockRuntime>) -> EstadoDaSala {
        app.state::<crate::Session>().sala.lock().unwrap().clone()
    }

    fn no_ar(app: &tauri::App<tauri::test::MockRuntime>) -> bool {
        app.state::<crate::Session>()
            .hospedagens
            .lock()
            .unwrap()
            .pessoal
            .is_some()
    }

    #[tokio::test]
    async fn quem_escolheu_nao_receber_ligacoes_abre_o_app_sem_sala() {
        let casa = casa_com_a_chave(4);
        seele_ffi::preferences::Preferences::open(casa.path().join("preferences"))
            .unwrap()
            .set_receber_ligacoes(false)
            .unwrap();
        let app = app_de_teste();

        subir(app.handle().clone(), subida_de_teste(&casa)).await;

        assert_eq!(estado(&app), EstadoDaSala::Desligada);
        assert!(
            !no_ar(&app),
            "a sala subiu para quem escolheu «Não receber ligações»"
        );
    }

    #[tokio::test]
    async fn a_sala_que_sobe_fica_nas_hospedagens_e_desligar_a_despede() {
        let casa = casa_com_a_chave(4);
        let app = app_de_teste();

        subir(app.handle().clone(), subida_de_teste(&casa)).await;
        assert_eq!(
            estado(&app),
            EstadoDaSala::NoAr {
                registro: Registro::SemPonto,
                firewall: crate::firewall_deste_executavel(),
            }
        );
        assert!(no_ar(&app), "a sala subiu e não ficou nas hospedagens");
        let porta = porta_da_sala(&app.state::<crate::Session>());

        desligar(app.handle()).await;

        assert_eq!(estado(&app), EstadoDaSala::Desligada);
        assert!(!no_ar(&app), "a sala desligada ficou nas hospedagens");
        // A porta voltou: a sala foi despedida, e não só esquecida.
        let porta = porta.expect("a sala atendia numa porta");
        assert!(
            std::net::UdpSocket::bind(("::", porta)).is_ok(),
            "a sala desligada continua segurando a porta {porta}"
        );
    }

    /// **A sala que termina de subir depois de desligada desce.** A escada
    /// leva segundos, e a pessoa pode desligar no meio dela: sem esta conferência,
    /// a sala ficaria no ar com o PERFIL dizendo que ela está desligada.
    #[tokio::test]
    async fn a_sala_que_termina_de_subir_depois_do_desligar_nao_fica() {
        let casa = casa_com_a_chave(4);
        let app = app_de_teste();
        let sessao = app.state::<crate::Session>();

        *sessao.sala.lock().unwrap() = EstadoDaSala::Desligada;
        let sala = subir_em(casa.path().to_str().unwrap(), 0, None, super::sem_atencoes)
            .await
            .unwrap();
        let Some(largada) = guardar_se_ainda_subindo(&sessao, sala) else {
            panic!("a sala que terminou de subir depois do desligar ficou nas hospedagens");
        };
        largada.encerrar().await;
        assert!(!no_ar(&app));

        *sessao.sala.lock().unwrap() = EstadoDaSala::Subindo;
        let sala = subir_em(casa.path().to_str().unwrap(), 0, None, super::sem_atencoes)
            .await
            .unwrap();
        assert!(
            guardar_se_ainda_subindo(&sessao, sala).is_none(),
            "a sala que subiu sem ninguém desligar não foi guardada"
        );
        desligar(app.handle()).await;
    }

    /// A sala de verdade nas hospedagens do app de teste, com o vigia da
    /// campainha ouvindo (e um alarme que anota em vez de tocar).
    async fn sala_no_ar(
        app: &tauri::App<tauri::test::MockRuntime>,
        casa: &tempfile::TempDir,
    ) -> (std::sync::Arc<seele_server::recepcao::Recepcao>, u16) {
        let sessao = app.state::<crate::Session>();
        *sessao.sala.lock().unwrap() = EstadoDaSala::Subindo;
        let sala = subir_em(casa.path().to_str().unwrap(), 0, None, super::sem_atencoes)
            .await
            .unwrap();
        let porta = sala.endereco().port();
        let recepcao = sala.recepcao().unwrap();
        let avisos = recepcao.assinar();
        assert!(guardar_se_ainda_subindo(&sessao, sala).is_none());
        tokio::spawn(crate::toque::ouvir(
            app.handle().clone(),
            avisos,
            casa.path().to_str().unwrap().to_owned(),
            crate::toque::AlarmeAnotado::default(),
        ));
        (recepcao, porta)
    }

    /// A decisão que chegou a quem ligava, com prazo: uma regressão que deixe
    /// o toque sem decisão reprova aqui, e não trava a suíte (nenhuma sessão
    /// vence o toque num teste sem rede).
    async fn decidido(
        decisao: tokio::sync::oneshot::Receiver<seele_server::campainha::Desfecho>,
    ) -> Option<seele_server::campainha::Desfecho> {
        tokio::time::timeout(std::time::Duration::from_secs(2), decisao)
            .await
            .ok()
            .and_then(Result::ok)
    }

    /// Espera o toque chegar à faixa, e devolve quem toca.
    async fn quem_toca(app: &tauri::App<tauri::test::MockRuntime>) -> String {
        for _ in 0..200 {
            let faixa = app
                .state::<crate::Session>()
                .toques
                .lock()
                .unwrap()
                .na_faixa();
            if let Some(tocando) = faixa.first() {
                return tocando.quem.clone();
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!("o toque não chegou à faixa");
    }

    #[tokio::test]
    async fn atender_decide_na_campainha_e_diz_por_onde_entrar_na_sala() {
        let casa = casa_com_a_chave(4);
        let app = app_de_teste();
        let (recepcao, porta) = sala_no_ar(&app, &casa).await;
        let seele_server::recepcao::Entrada::Toca { decisao, .. } =
            recepcao.chegou([2; 32], "rafa")
        else {
            panic!("a campainha não tocou");
        };
        let quem = quem_toca(&app).await;

        let atendido = atender_em(&app.state::<crate::Session>(), &quem);

        assert_eq!(
            atendido,
            Ok(Atendido {
                ja_na_sala: false,
                alvo: format!("127.0.0.1:{porta}"),
            })
        );
        assert_eq!(
            decidido(decisao).await,
            Some(seele_server::campainha::Desfecho::Atendida),
            "quem ligava não soube que foi atendido"
        );
        assert_eq!(
            atender_em(&app.state::<crate::Session>(), &quem),
            Err(FalhaAoAtender::JaParou),
            "atender duas vezes o mesmo toque passou"
        );
        desligar(app.handle()).await;
    }

    #[tokio::test]
    async fn recusar_decide_na_campainha() {
        let casa = casa_com_a_chave(4);
        let app = app_de_teste();
        let (recepcao, _) = sala_no_ar(&app, &casa).await;
        let seele_server::recepcao::Entrada::Toca { decisao, .. } =
            recepcao.chegou([2; 32], "rafa")
        else {
            panic!("a campainha não tocou");
        };
        let quem = quem_toca(&app).await;

        assert_eq!(recusar_em(&app.state::<crate::Session>(), &quem), Ok(()));
        assert_eq!(
            decidido(decisao).await,
            Some(seele_server::campainha::Desfecho::Recusada)
        );
        assert_eq!(
            recusar_em(&app.state::<crate::Session>(), "ninguem"),
            Err(FalhaAoAtender::JaParou)
        );
        desligar(app.handle()).await;
    }

    #[tokio::test]
    async fn sem_a_sala_no_ar_nao_ha_quem_atender() {
        let app = app_de_teste();
        assert_eq!(
            atender_em(&app.state::<crate::Session>(), "alguem"),
            Err(FalhaAoAtender::SemSala)
        );
        assert_eq!(
            encerrar_a_ligacao_em(&app.state::<crate::Session>()),
            Err(FalhaAoAtender::SemSala)
        );
    }

    /// **A falha dupla não deixa ninguém sozinho na sala** (spec de 23/09,
    /// «Atender, nesta ordem»): quem já foi atendido está dentro, e encerrar a
    /// ligação o tira com `ChamadaEncerrada`.
    #[tokio::test]
    async fn encerrar_a_ligacao_tira_quem_ja_foi_atendido() {
        let casa = casa_com_a_chave(4);
        let app = app_de_teste();
        let (recepcao, _) = sala_no_ar(&app, &casa).await;
        let _toca = recepcao.chegou([2; 32], "rafa");
        let quem = quem_toca(&app).await;
        atender_em(&app.state::<crate::Session>(), &quem).unwrap();

        assert_eq!(
            encerrar_a_ligacao_em(&app.state::<crate::Session>()),
            Ok(1),
            "quem foi atendido ficou na sala depois de a ligação acabar"
        );
        desligar(app.handle()).await;
    }

    /// Quem recebe, conectado pela ponte à própria sala, conferindo o próprio
    /// código: como o ATENDER entra.
    async fn conectar_o_dono(
        casa: &tempfile::TempDir,
        porta: u16,
    ) -> std::sync::Arc<seele_ffi::Connection> {
        let home = casa.path().to_str().unwrap().to_owned();
        let config = seele_ffi::ConnectConfig {
            server: format!("127.0.0.1:{porta}"),
            alternate_servers: Vec::new(),
            nickname: "dona".into(),
            codigo_esperado: Some(seele_ffi::codigo_desta_maquina(&home).unwrap()),
            home,
            join_secret: None,
            expected_fingerprint: None,
            bilhete: None,
            audio: false,
            capture_device: None,
            playback_device: None,
            relays: None,
        };
        let (conexao, _) =
            tokio::task::spawn_blocking(move || seele_ffi::Connection::connect(config))
                .await
                .unwrap()
                .expect("quem recebe não entrou na própria sala");
        conexao
    }

    /// **A sessão na própria sala é `Pessoal` pela chave** (o encontro com o
    /// lote X da F5). A conexão do ATENDER confere o código, e a impressão que
    /// ela grava é a da sala: é por ela que o `onde_estou_na` responde. O
    /// endereço da sessão não decide nada: escrito como um nome de fora desta
    /// máquina, a resposta continua `Pessoal`.
    #[tokio::test]
    async fn a_sessao_na_propria_sala_e_pessoal_pela_chave_e_nao_pelo_endereco() {
        let casa = casa_com_a_chave(4);
        let app = app_de_teste();
        let (_recepcao, porta) = sala_no_ar(&app, &casa).await;
        let conexao = conectar_o_dono(&casa, porta).await;
        let sessao = app.state::<crate::Session>();
        let da_sala = sessao
            .hospedagens
            .lock()
            .unwrap()
            .pessoal
            .as_ref()
            .unwrap()
            .hospedagem
            .impressao_digital()
            .to_owned();
        let conferida = conexao.impressao_do_servidor();
        assert!(
            conferida
                .as_deref()
                .is_some_and(|impressao| impressao.eq_ignore_ascii_case(&da_sala)),
            "a conexão que entrou pelo código gravou {conferida:?}, e a sala é {da_sala}"
        );

        *sessao.connection.lock().unwrap() = Some(std::sync::Arc::clone(&conexao));
        for endereco in [
            format!("127.0.0.1:{porta}"),
            format!("casa.exemplo:{porta}"),
        ] {
            *sessao.endereco_da_sessao.lock().unwrap() = Some(endereco.clone());
            assert_eq!(
                crate::onde_estou_na(&sessao),
                crate::OndeEstou::Pessoal,
                "a sessão na própria sala, aberta por {endereco}, não foi dita na sala: o \
                 ATENDER de dentro da sala trocaria de servidor para entrar onde já está"
            );
        }

        tokio::task::spawn_blocking(move || {
            conexao.encerrar_e_esperar(std::time::Duration::from_secs(5))
        })
        .await
        .unwrap();
        desligar(app.handle()).await;
    }

    /// **Quem já está na sala atende sem trocar de servidor.** A sessão é a de
    /// quem recebe, conectada pela ponte à própria sala e conferida pelo
    /// próprio código, como o ATENDER entra.
    #[tokio::test]
    async fn quem_ja_esta_na_sala_atende_sem_trocar_de_servidor() {
        let casa = casa_com_a_chave(4);
        let app = app_de_teste();
        let (recepcao, porta) = sala_no_ar(&app, &casa).await;
        let alvo = format!("127.0.0.1:{porta}");
        let conexao = conectar_o_dono(&casa, porta).await;
        {
            let sessao = app.state::<crate::Session>();
            *sessao.connection.lock().unwrap() = Some(std::sync::Arc::clone(&conexao));
            *sessao.endereco_da_sessao.lock().unwrap() = Some(alvo.clone());
        }
        let _toca = recepcao.chegou([2; 32], "rafa");
        let quem = quem_toca(&app).await;

        assert_eq!(
            atender_em(&app.state::<crate::Session>(), &quem),
            Ok(Atendido {
                ja_na_sala: true,
                alvo,
            })
        );
        tokio::task::spawn_blocking(move || {
            conexao.encerrar_e_esperar(std::time::Duration::from_secs(5))
        })
        .await
        .unwrap();
        desligar(app.handle()).await;
    }

    /// **Um apelido gravado acima do teto do nome do servidor não fecha a sala**
    /// (lote S64 da F5; pendência 58, item 55). A sala sobe com o apelido
    /// gravado como nome, e o nome vai no `Session` de quem entra, sob o teto
    /// do fio, em bytes. A v0.15.1 contava 32 **caracteres** no perfil, e 22
    /// ideogramas são 66 B. Medido antes do conserto: a sala subia e tocava, e
    /// quem entrava, já atendido, recebia `Disconnecting { ProtocolViolation }`
    /// («PROTOCOLO VIOLADO»), o dono inclusive, a cada tentativa.
    ///
    /// Quem entra aqui é o dono, pelo código, como o ATENDER entra. É a única
    /// entrada de cliente na sala que o produto tem hoje: o cliente de quem liga
    /// ainda não lê o `Tocando` (tarefa 6e da F7), e o `Session` que o servidor
    /// manda é o mesmo para os dois. O dono entra com um apelido curto, porque o
    /// gravado o C55 já recusa antes de discar.
    #[test]
    fn um_apelido_gravado_acima_do_teto_do_nome_do_servidor_nao_impede_ninguem_de_entrar() {
        let teto = seele_ffi::Connection::limites_dos_campos().nome_do_servidor;
        let gravado = "語".repeat(22);
        assert!(
            gravado.len() > teto,
            "o apelido da prova cabe no teto de {teto} B: a prova não prova nada"
        );
        let casa = casa_com_a_chave(4);
        seele_ffi::preferences::Preferences::open(casa.path().join("preferences"))
            .unwrap()
            .set_nickname(Some(&gravado))
            .unwrap();
        let app = app_de_teste();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();

        let (nome, rastro) = crate::rastro_de_teste::capturar(|| {
            runtime.block_on(async {
                let (_recepcao, porta) = sala_no_ar(&app, &casa).await;
                let conexao = conectar_o_dono(&casa, porta).await;
                let mut nome = String::new();
                for _ in 0..200 {
                    nome = conexao.snapshot().server;
                    if !nome.is_empty() {
                        break;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                }
                tokio::task::spawn_blocking(move || {
                    conexao.encerrar_e_esperar(std::time::Duration::from_secs(5))
                })
                .await
                .unwrap();
                desligar(app.handle()).await;
                nome
            })
        });

        assert_eq!(
            nome,
            "語".repeat(21),
            "quem entrou não vê o apelido cortado na última fronteira de caractere dentro de \
             {teto} B"
        );
        assert!(
            rastro.contains("WARN")
                && rastro.contains("o apelido gravado passa do teto do nome do servidor")
                && rastro.contains("bytes=66")
                && rastro.contains(&format!("teto={teto}"))
                && rastro.contains("ficou=63"),
            "o seele.log não diz que o apelido foi cortado:\n{rastro}"
        );
    }

    /// SEU CÓDIGO é o do dono da sala que esta máquina sobe: o número que toca
    /// aqui.
    #[tokio::test]
    async fn seu_codigo_e_o_do_dono_da_sala_desta_maquina() {
        let casa = casa_com_a_chave(4);
        let config = casa.path().to_str().unwrap();
        let sala = subir_em(config, 0, None, super::sem_atencoes)
            .await
            .unwrap();
        let dono = sala.recepcao().unwrap().sala().dono;
        assert_eq!(
            meu_codigo_em(config),
            Some(seele_ffi::Codigo::da_chave(&dono).to_string()),
            "SEU CÓDIGO não é o da sala: quem ligasse para ele não tocaria aqui"
        );
        sala.encerrar().await;
    }

    /// **Bloquear quem está tocando para o toque como recusado** (tarefa 29 da
    /// F7): a lista vai à campainha ao vivo, e a próxima vez não toca.
    #[tokio::test]
    async fn bloquear_quem_esta_tocando_para_o_toque_e_a_proxima_nao_toca() {
        let casa = casa_com_a_chave(4);
        let config = casa.path().to_str().unwrap().to_owned();
        let app = app_de_teste();
        let (recepcao, _) = sala_no_ar(&app, &casa).await;
        let seele_server::recepcao::Entrada::Toca { decisao, .. } =
            recepcao.chegou([2; 32], "rafa")
        else {
            panic!("a campainha não tocou");
        };
        quem_toca(&app).await;
        let rafa = seele_ffi::Codigo::da_chave(&[2; 32]).to_string();

        assert_eq!(
            bloquear_em(&app.state::<crate::Session>(), &config, &rafa, true),
            Ok(())
        );

        assert_eq!(
            decidido(decisao).await,
            Some(seele_server::campainha::Desfecho::Recusada),
            "quem foi bloqueado enquanto tocava continuou tocando"
        );
        assert!(
            matches!(
                recepcao.chegou([2; 32], "rafa"),
                seele_server::recepcao::Entrada::Recusada(_)
            ),
            "quem foi bloqueado tocou de novo"
        );
        assert_eq!(
            bloquear_em(&app.state::<crate::Session>(), &config, &rafa, false),
            Ok(())
        );
        assert!(
            matches!(
                recepcao.chegou([2; 32], "rafa"),
                seele_server::recepcao::Entrada::Toca { .. }
            ),
            "quem foi desbloqueado não toca"
        );
        desligar(app.handle()).await;
    }

    /// **Quem foi bloqueado continua bloqueado quando o app reabre.** A agenda
    /// guarda a lista, e a sala a aplica ao subir: sem isso, cada abertura do
    /// app desbloquearia todo mundo sem dizer nada.
    #[tokio::test]
    async fn quem_foi_bloqueado_continua_bloqueado_quando_a_sala_sobe_de_novo() {
        let casa = casa_com_a_chave(4);
        let config = casa.path().to_str().unwrap().to_owned();
        seele_ffi::agenda::Agenda::abrir(crate::toque::caminho_da_agenda(&config))
            .unwrap()
            .bloquear(seele_ffi::Codigo::da_chave(&[2; 32]), true)
            .unwrap();
        let app = app_de_teste();

        subir(app.handle().clone(), subida_de_teste(&casa)).await;

        let (recepcao, _) = super::campainha(&app.state::<crate::Session>()).unwrap();
        assert!(
            matches!(
                recepcao.chegou([2; 32], "rafa"),
                seele_server::recepcao::Entrada::Recusada(_)
            ),
            "a sala subiu sem a lista de bloqueados da agenda"
        );
        desligar(app.handle()).await;
    }

    #[test]
    fn a_agenda_chega_a_tela_com_o_nome_e_o_bloqueio() {
        let casa = casa_com_a_chave(4);
        let config = casa.path().to_str().unwrap();
        let app = app_de_teste();
        let rafa = seele_ffi::Codigo::da_chave(&[2; 32]).to_string();

        assert_eq!(dar_nome_em(config, &rafa, "Rafa"), Ok(()));
        assert_eq!(
            bloquear_em(&app.state::<crate::Session>(), config, &rafa, true),
            Ok(())
        );

        assert_eq!(
            contatos_em(config),
            Ok(vec![ContatoNaTela {
                codigo: rafa,
                nome: Some("Rafa".into()),
                apelido: None,
                visto_em: None,
                direcao: None,
                bloqueado: true,
                amigo: false,
                alvo: seele_ffi::alvo_do_codigo(&seele_ffi::Codigo::da_chave(&[2; 32])),
            }])
        );
    }

    /// **A lista de amigos chega à tela e sobrevive ao app reabrir** (0.17):
    /// `amigos` traz só quem foi adicionado, com o alvo `@CÓDIGO` canônico com
    /// que se liga, e a agenda inteira diz quem é amigo.
    #[test]
    fn adicionar_um_amigo_chega_a_tela_com_o_alvo_e_sobrevive_a_reabrir() {
        let casa = casa_com_a_chave(4);
        let config = casa.path().to_str().unwrap();
        let rafa = seele_ffi::Codigo::da_chave(&[2; 32]);
        let bia = seele_ffi::Codigo::da_chave(&[3; 32]).to_string();
        // Escrito à mão, minúsculo e sem hífens: entra como o código canônico.
        let escrito = rafa.to_string().replace('-', "").to_lowercase();

        assert_eq!(adicionar_amigo_em(config, &escrito, Some("Rafa")), Ok(()));
        assert_eq!(dar_nome_em(config, &bia, "Bia"), Ok(()));

        let amigos = amigos_em(config).unwrap();
        assert_eq!(
            amigos,
            vec![ContatoNaTela {
                codigo: rafa.to_string(),
                nome: Some("Rafa".into()),
                apelido: None,
                visto_em: None,
                direcao: None,
                bloqueado: false,
                amigo: true,
                alvo: seele_ffi::alvo_do_codigo(&rafa),
            }],
            "a lista de amigos não é só quem foi adicionado"
        );
        assert!(
            amigos
                .first()
                .is_some_and(|amigo| amigo.alvo == format!("@{rafa}")),
            "o alvo do amigo não é o @CÓDIGO"
        );
        let todos = contatos_em(config).unwrap();
        assert_eq!(
            todos
                .iter()
                .map(|c| (c.codigo.clone(), c.amigo))
                .collect::<Vec<_>>(),
            vec![(rafa.to_string(), true), (bia, false)]
        );
        // O app que reabre lê o mesmo arquivo do zero.
        assert_eq!(amigos_em(config).unwrap(), amigos);
    }

    /// **O código que não fecha e o próprio código não viram amigo**, com o
    /// motivo tipado, e nada é gravado.
    #[test]
    fn o_codigo_invalido_e_o_proprio_codigo_nao_viram_amigo_e_nada_e_gravado() {
        let casa = casa_com_a_chave(4);
        let config = casa.path().to_str().unwrap();
        let meu = meu_codigo_em(config).expect("a identidade de teste não abriu");

        assert_eq!(
            adicionar_amigo_em(config, "K9P2-CSM7-NBFR-AYQ4", Some("x")),
            Err(FalhaNaAgenda::CodigoInvalido)
        );
        assert_eq!(
            adicionar_amigo_em(config, &meu, Some("eu")),
            Err(FalhaNaAgenda::SeuCodigo),
            "o próprio código entrou nos amigos"
        );
        assert_eq!(
            adicionar_amigo_em(config, &meu.replace('-', "").to_lowercase(), None),
            Err(FalhaNaAgenda::SeuCodigo),
            "o próprio código, escrito de outro jeito, entrou nos amigos"
        );
        assert!(
            !crate::toque::caminho_da_agenda(config).exists(),
            "uma recusa gravou a agenda"
        );
        assert_eq!(amigos_em(config), Ok(vec![]));
        assert_eq!(
            tirar_dos_amigos_em(config, "K9P2-CSM7-NBFR-AYQ4"),
            Err(FalhaNaAgenda::CodigoInvalido)
        );
    }

    /// **Tirar dos amigos preserva o bloqueio, o nome e o histórico**, e o pin
    /// `@CÓDIGO` do arquivo de conhecidos fica como estava.
    #[test]
    fn tirar_dos_amigos_preserva_o_bloqueio_o_nome_o_historico_e_o_pin() {
        let casa = casa_com_a_chave(4);
        let config = casa.path().to_str().unwrap();
        let app = app_de_teste();
        let rafa = seele_ffi::Codigo::da_chave(&[2; 32]);
        let agenda = crate::toque::caminho_da_agenda(config);
        let pins = agenda.with_file_name("pins");
        let pin = format!("{}\tpino\n", seele_ffi::alvo_do_codigo(&rafa));
        std::fs::create_dir_all(pins.parent().unwrap()).unwrap();
        std::fs::write(&pins, &pin).unwrap();
        seele_ffi::agenda::Agenda::abrir(agenda)
            .unwrap()
            .anotar_ligacao(rafa, "rafa", seele_ffi::agenda::Direcao::Perdida, 7)
            .unwrap();
        let codigo = rafa.to_string();
        assert_eq!(adicionar_amigo_em(config, &codigo, Some("Rafa")), Ok(()));
        assert_eq!(
            bloquear_em(&app.state::<crate::Session>(), config, &codigo, true),
            Ok(())
        );

        assert_eq!(tirar_dos_amigos_em(config, &codigo), Ok(()));

        assert_eq!(amigos_em(config), Ok(vec![]));
        assert_eq!(
            contatos_em(config),
            Ok(vec![ContatoNaTela {
                codigo,
                nome: Some("Rafa".into()),
                apelido: Some("rafa".into()),
                visto_em: Some(7),
                direcao: Some("perdida"),
                bloqueado: true,
                amigo: false,
                alvo: seele_ffi::alvo_do_codigo(&rafa),
            }]),
            "tirar dos amigos levou o bloqueio, o nome ou o histórico"
        );
        assert_eq!(
            std::fs::read_to_string(&pins).unwrap(),
            pin,
            "tirar dos amigos mexeu no pin"
        );
    }

    /// **Uma ligação perdida ou recebida de quem não é amigo não vira amigo**,
    /// pelo caminho que a campainha usa para anotar.
    #[test]
    fn uma_ligacao_perdida_ou_recebida_nao_faz_amigo() {
        let casa = casa_com_a_chave(4);
        let config = casa.path().to_str().unwrap();
        let mut agenda =
            seele_ffi::agenda::Agenda::abrir(crate::toque::caminho_da_agenda(config)).unwrap();
        for (n, direcao) in [
            (2, seele_ffi::agenda::Direcao::Perdida),
            (3, seele_ffi::agenda::Direcao::Recebi),
            (5, seele_ffi::agenda::Direcao::Liguei),
        ] {
            agenda
                .anotar_ligacao(seele_ffi::Codigo::da_chave(&[n; 32]), "x", direcao, 1)
                .unwrap();
        }
        assert_eq!(contatos_em(config).unwrap().len(), 3);
        assert_eq!(
            amigos_em(config),
            Ok(vec![]),
            "uma ligação anotada fez amigo"
        );
    }

    #[test]
    fn um_codigo_que_nao_fecha_nao_entra_na_agenda() {
        let casa = casa_com_a_chave(4);
        let app = app_de_teste();
        assert_eq!(
            bloquear_em(
                &app.state::<crate::Session>(),
                casa.path().to_str().unwrap(),
                "K9P2-CSM7-NBFR-AYQ4",
                true
            ),
            Err(FalhaNaAgenda::CodigoInvalido)
        );
    }

    /// O `connect` confere pelo código desta máquina só a sala desta máquina: um
    /// endereço daqui, na porta em que ela atende, e com ela no ar.
    #[test]
    fn so_a_sala_desta_maquina_se_confere_pelo_codigo_desta_maquina() {
        for alvo in ["127.0.0.1:8385", "localhost:8385", "[::1]:8385"] {
            assert!(e_a_sala_daqui(alvo, Some(8385)), "{alvo} é a sala daqui");
        }
        for (alvo, porta) in [
            ("127.0.0.1:8383", Some(8385)),
            ("192.168.1.20:8385", Some(8385)),
            ("casa.exemplo:8385", Some(8385)),
            ("127.0.0.1:8385", None),
            // Sem sala no ar e com um alvo de fora, as duas portas são «nenhuma»:
            // e nenhuma não é igual a nenhuma.
            ("casa.exemplo:8383", None),
        ] {
            assert!(
                !e_a_sala_daqui(alvo, porta),
                "{alvo} com a sala em {porta:?} foi conferido pelo código desta máquina"
            );
        }
    }

    /// **Produção sobe na porta da sala, com o ponto de quem liga.** Os testes
    /// sobem com porta zero e sem ponto, e só este texto prova o que a janela
    /// de verdade faz: a subida dela é a [`Subida::da_producao`], e toda subida
    /// do `main.rs` passa por ela.
    #[test]
    fn a_janela_sobe_a_sala_na_porta_dela_com_o_ponto_de_quem_liga() {
        let compacto =
            |texto: &str| -> String { texto.chars().filter(|c| !c.is_whitespace()).collect() };
        let fonte = include_str!("sala.rs");
        let da_producao = fonte
            .split("pub(crate) fn da_producao(app: &AppHandle) -> Self {")
            .nth(1)
            .and_then(|depois| depois.split("\n    }\n").next())
            .unwrap();
        assert!(
            compacto(da_producao).contains(
                "config:crate::config_dir(app),porta:seele_server::hospedagem::PORTA_DA_SALA,ponto:seele_ffi::ponto_de_encontro(),"
            ),
            "a janela não sobe a sala na 8385 com o ponto de quem liga: quem liga pelo código \
             pergunta num ponto em que esta sala não se registrou"
        );
        // Com os módulos de teste do `main.rs`, que moram em `testes/`: a
        // conta é a do arquivo inteiro, como era quando eles eram texto dele.
        let main = compacto(
            &[
                include_str!("main.rs"),
                &crate::fonte_dos_modulos_de_teste(),
            ]
            .concat(),
        );
        let subidas =
            main.matches("sala::subir(").count() + main.matches("sala::subir_agora(").count();
        assert!(
            subidas >= 2,
            "o `main.rs` não sobe a sala no `setup` e no religar"
        );
        assert_eq!(
            main.matches("sala::Subida::da_producao(").count(),
            subidas,
            "uma subida do `main.rs` não passa pela `Subida::da_producao`"
        );
    }
}
