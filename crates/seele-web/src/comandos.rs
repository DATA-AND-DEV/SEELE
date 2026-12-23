//! **Os comandos da sessão do navegador** (Tarefa 2.6 da F4): o que a casca
//! pede pela ponte e vira mensagem ao servidor, ou mexe no `Room`.
//!
//! Cada um faz o que o método da `seele_ffi::Connection` com o mesmo papel faz,
//! na mesma ordem: o que se apara, o que é recusado antes de sair (e com que
//! erro), o que sai no fio e o que muda no `Room` — e os eventos que a casca
//! ouve, com os contadores subindo antes. Os nomes e os argumentos são os do
//! `invoke` do desktop (o `#[tauri::command]` de `apps/seele-app/src/main.rs`,
//! com os argumentos em camelCase), e as respostas, o JSON que ele devolve.
//!
//! O que não é da sessão (a voz, as escolhas guardadas na origem, o seletor de
//! arquivo, a espera do `peso_da_linha`) fica na ponte, em JavaScript, e chama
//! daqui só o que vai ao fio.
//!
//! # O que não cabe no fio
//!
//! Um campo acima do teto (um nome de canal comprido, um motivo de banimento
//! longo) é recusado pelo `Validate` do `seele-proto` na hora de enquadrar. No
//! desktop, o motor diz isso no registro e segue (`recusar_aqui`): nada sai, a
//! sessão continua, e o comando já tinha respondido. Aqui é igual: a resposta é
//! a de sempre, e o motivo volta em [`Feito::nao_saiu`] para a página dizer no
//! console.

use seele_proto::cargos::{PedidoDeCargo, Permissao};
use seele_proto::control::{
    check_server_icon, AlertReason, AlertSeverity, ClientMessage, ControlError, MAX_NICKNAME_LEN,
};
use seele_proto::ids::{ChannelId, ClientMessageId, PersonId, RoleId, ScreenId, VoiceRoomId};
use seele_sessao::assento::carimbo_da_entrada;
use seele_sessao::comandos::{salas, texto, Casca, ErroDoComando, Pedido};
use seele_sessao::retrato::aviso_de;
use seele_sessao::search::Search;
use seele_sessao::state::Notice;
use serde_json::{json, Value};

use crate::ligacao::Ligacao;
use crate::sessao::{conversa_de, fora_do_ar_de, EscolhaDeTela, Sessao};

/// O tamanho da página de histórico que o `open_channel` pede: o
/// `HISTORY_PAGE` da FFI.
pub const PAGINA_DO_HISTORICO: u16 = 50;

/// As chaves das mensagens que esta página escreve: o
/// `next_client_message_id` da FFI.
///
/// **Uma por página, e não por conexão.** O servidor deduplica por autor e
/// chave, e uma pendente que a volta repete leva a mesma chave: se a contagem
/// recomeçasse a cada conexão, a mensagem nova de depois da volta teria a
/// chave de uma de antes, e o servidor a jogaria fora como repetida.
#[derive(Debug, Clone)]
pub struct Chaves {
    proxima: u64,
}

impl Chaves {
    /// A contagem desta página: os 32 bits de cima sorteados por quem a cria,
    /// os de baixo contando de 1, como no desktop.
    #[must_use]
    pub const fn com_semente(semente: u32) -> Self {
        Self {
            proxima: ((semente as u64) << 32) | 1,
        }
    }

    fn tirar(&mut self) -> ClientMessageId {
        let chave = self.proxima;
        self.proxima = self.proxima.wrapping_add(1);
        ClientMessageId(chave)
    }
}

/// **O que é da página, e não de uma conexão**: as chaves das mensagens e a
/// busca. No desktop, a busca mora no `Session` do app e atravessa as
/// conexões (`busca_andar` e `busca_limpar` respondem sem sessão nenhuma); aqui
/// ela mora na página, pelo mesmo motivo.
#[derive(Debug)]
pub struct DaPagina {
    /// As chaves das mensagens.
    pub chaves: Chaves,
    /// A busca corrente, com o cursor.
    pub busca: Option<Search>,
}

impl DaPagina {
    /// A página que acabou de carregar.
    #[must_use]
    pub const fn nova(semente: u32) -> Self {
        Self {
            chaves: Chaves::com_semente(semente),
            busca: None,
        }
    }
}

/// Um comando atendido: a resposta do `invoke`, os eventos, e o que não saiu.
#[derive(Debug, Clone, PartialEq)]
pub struct Feito {
    /// O que o `invoke` devolve.
    pub resposta: Value,
    /// Os eventos que a casca ouve, no JSON do `seele_ffi::Event`.
    pub eventos: Vec<Value>,
    /// O motivo de uma mensagem que o fio não levou (ver o doc do módulo).
    pub nao_saiu: Option<String>,
}

impl Feito {
    /// No JSON que a página lê: `{"resposta", "eventos", "nao_saiu"}`.
    #[must_use]
    pub fn em_json(&self) -> Value {
        json!({ "resposta": self.resposta, "eventos": self.eventos, "nao_saiu": self.nao_saiu })
    }
}

/// O que um comando pode dar: feito, ou o erro do `invoke` (o JSON do
/// `ConnectionError`, ou o texto de argumento inválido do Tauri).
pub type Atendido = Result<Feito, Value>;

/// Os comandos que esta camada atende. A ponte confere contra esta lista
/// (`bancada/ponte-web.cjs`): um comando da lista que a ponte não manda para cá
/// é um comando que ninguém atende.
pub const COMANDOS_DA_SESSAO: &[&str] = &[
    "apagar_cargo",
    "apagar_linha",
    "apagar_voice_room",
    "aplicar_icone_do_server",
    "abertura_da_tela",
    "ajustar_limites_da_tela",
    "assistir",
    "atribuir_cargo",
    "banidos",
    "banir_pessoa",
    "busca_andar",
    "busca_limpar",
    "buscar",
    "codec_da_tela",
    "codificacao_da_tela",
    // A câmera (protocolo 13): o mesmo `StartScreenShare` da tela, com o
    // portão de versão feito à mão (`tela::portao_da_fonte`).
    "compartilhar_camera",
    "compartilhar_tela",
    // Os três dos anexos que a ponte chama por dentro: o cabeçalho do envio,
    // o destino (com as regras do nome) e o pedido de um anexo ao servidor.
    "cabecalho_do_anexo",
    "criar_cargo",
    "criar_linha",
    "criar_voice_room",
    "desbanir_pessoa",
    "descartar_mensagem",
    // As duas regras da prévia de um link que a ponte pergunta sem sessão:
    // aonde a prévia não vai, e que mídia uma página de GIF declara.
    "destino_de_previa",
    "destino_do_anexo",
    "dispensar_aviso",
    "editar_cargo",
    // A mesa mínima de texto da 1.0 (protocolo 13): editar a própria
    // mensagem, desbanir e a lista de banidos. O portão de versão é o de
    // toda mensagem (`Ligacao::atender`).
    "editar_mensagem",
    "enter_voice_room",
    "escolher_apelido",
    // O perfil público (0.19, protocolo 12). Os bytes das imagens não passam
    // por aqui: vão pelo fluxo de imagem (`perfil_pedido`, na fronteira).
    "gravar_perfil",
    "explicar_permissoes",
    "expulsar_pessoa",
    // O banner do servidor (protocolo 18): se o servidor fala o banner, e
    // tirá-lo. Os bytes vão pelo fluxo de imagem (`banner_imagem_*`, na
    // fronteira), como os do perfil.
    "fala_o_banner",
    "icone_do_server",
    "imagem_da_pessoa",
    "leave_voice_room",
    "listar_banidos",
    "membros_fora_do_ar",
    // A regra pura da menção, para o autocompletar: sem sessão.
    "menciona",
    "messages",
    "midia_da_pagina",
    "minha_imagem",
    "mod_request",
    "mover_cargo",
    "mover_pessoa",
    "open_channel",
    "parar_de_compartilhar",
    "pedir_anexo",
    "pedir_cargos",
    "pedir_quadro_chave",
    "perfis",
    "selos",
    // A voz e a tela pela nuvem (protocolo 15; `nuvem-web.js`): a página diz
    // que pode, leva as descrições de sessão da segunda conexão a quem
    // hospeda, e relata o que recebeu. `nuvem_possivel` e `nuvem_recebido` não
    // são erro diante de um servidor que negociou menos (respondem `false`).
    // Uma consulta da ponte: a fonte da voz de uma pessoa (opaca para o
    // JavaScript), para a voz que chega pela nuvem entrar na recepção.
    "fonte_da_voz",
    "nuvem_abrir",
    "nuvem_abertura_da_tela",
    "nuvem_assistir_o_padrao",
    "nuvem_caiu",
    "nuvem_ler_abertura",
    "nuvem_possivel",
    "nuvem_publicar",
    "nuvem_quero_publicar",
    "nuvem_reassistir",
    "nuvem_recebido",
    "nuvem_resposta",
    "nuvem_tela",
    "nuvem_tela_da_pessoa",
    "peso_da_linha",
    "prever_cargo",
    // Os dois da volta, que a ponte chama por dentro: o `Ping` de rotina da
    // bateria e a repetição das pendentes.
    "ping_de_rotina",
    "reenviar_mensagem",
    // O relato de recepção (protocolo 13), que a ponte chama por dentro, uma
    // vez por segundo, com o que a voz que toca mediu.
    "relatar_recepcao",
    "remover_mensagem",
    "renomear_linha",
    "renomear_server",
    "renomear_voice_room",
    "revogar_cargo",
    "send_message",
    // Uma consulta da ponte, e não um comando da casca: a sala que o servidor
    // já não pode recusar e o número da voz desta conexão, para a voz abrir
    // como a `PortaDaVoz` do desktop abre (só na sala confirmada).
    "sala_da_voz",
    "set_muted",
    "set_total_isolation",
    "set_volume",
    "tirar_banner_do_servidor",
    "tirar_icone_do_server",
    "tirar_imagem_do_perfil",
    "volumes_locais",
    // **O servidor cego** (ADR 0076; `cego-web.js`): consultas e ordens da
    // ponte, e não comandos da casca. O `seele_web.wasm` não leva cripto: a
    // página abre as trancadas no `seele_web_cego.wasm` e devolve aqui o que
    // abriu, o espelho do chaveiro, e as mensagens cegas que ele quer mandar.
    "cego_abertas",
    "cego_canal_de",
    "cego_chaves",
    "cego_link_do_convite",
    "cego_link_do_navegador",
    "cego_dispensar_aviso",
    "cego_esperar",
    "cego_lista",
    "cego_mandar",
    "cego_nomes",
    "cego_trancadas",
];

/// O que um comando escreve e diz, montado antes de ir ao fio.
#[derive(Default)]
struct Saida {
    mensagens: Vec<ClientMessage>,
    eventos: Vec<Value>,
}

impl Saida {
    /// O pedido conferido por `seele_sessao::comandos`, se houver um.
    fn pedir(&mut self, pedido: Option<Pedido>) {
        self.mensagens.extend(pedido.map(ClientMessage::from));
    }
}

/// A recusa de um comando, no JSON que a página entregava ao JavaScript: o
/// mesmo do `ConnectionError` do desktop.
fn erro(erro: ErroDoComando) -> Value {
    json!(erro)
}

/// Atende um comando da casca, com a ligação desta página se houver uma.
/// `None` quando o comando não é desta camada.
///
/// `agora_s` é o relógio da página, em segundos desde 1970: a hora de uma
/// pendente, como o `agora_em_segundos` do desktop.
pub fn atender(
    ligacao: Option<&mut Ligacao>,
    comando: &str,
    args: &Value,
    pagina: &mut DaPagina,
    agora_s: i64,
) -> Option<Atendido> {
    if !COMANDOS_DA_SESSAO.contains(&comando) {
        return None;
    }
    // Os dois da busca que o desktop responde sem sessão.
    match comando {
        "busca_andar" => {
            let a = Args { comando, args };
            return Some(a.booleano("adiante").map(|adiante| {
                feito(pagina.busca.as_mut().map_or_else(estado_vazio, |busca| {
                    if adiante {
                        busca.next_match();
                    } else {
                        busca.previous_match();
                    }
                    estado_da_busca(busca)
                }))
            }));
        }
        "busca_limpar" => {
            pagina.busca = None;
            return Some(Ok(feito(Value::Null)));
        }
        // O codec que o navegador codifica, para a sonda de antes da sessão.
        "codec_da_tela" => return Some(Ok(feito(json!(crate::tela::CODEC_DO_NAVEGADOR)))),
        "destino_de_previa" => {
            let a = Args { comando, args };
            return Some(
                a.texto("host")
                    .map(|host| feito(json!(seele_sessao::preview::host_de_previa(&host)))),
            );
        }
        // A regra da menção, a mesma que a sessão usa para marcar
        // `mentions_me`: a casca a pergunta no autocompletar e no realce.
        "menciona" => {
            let a = Args { comando, args };
            return Some((|| {
                let corpo = a.texto("body")?;
                let apelido = a.texto("nickname")?;
                let marca = a.texto_opcional("tag")?;
                Ok(feito(json!(seele_sessao::mencao::menciona(
                    &corpo,
                    &apelido,
                    marca.as_deref()
                ))))
            })());
        }
        "midia_da_pagina" => {
            let a = Args { comando, args };
            return Some(a.texto("html").map(|html| {
                feito(json!(seele_sessao::preview::midia_declarada_pela_pagina(
                    &html
                )))
            }));
        }
        _ => {}
    }
    let Some(ligacao) = ligacao else {
        return Some(Err(json!("NotConnected")));
    };
    ligacao.atender(comando, args, pagina, agora_s)
}

const fn feito(resposta: Value) -> Feito {
    Feito {
        resposta,
        eventos: Vec::new(),
        nao_saiu: None,
    }
}

/// O `BuscaEstado` do desktop (`main.rs`): todos os casamentos, o do cursor,
/// qual ele é dentro da mensagem, e a posição de um em diante.
fn estado_da_busca(busca: &Search) -> Value {
    let (posicao, total) = busca.position();
    json!({
        "casamentos": busca.matches(),
        "atual": busca.current(),
        "ordinal": busca.ordinal_in_message().and_then(|ordinal| u32::try_from(ordinal).ok()),
        "posicao": u32::try_from(posicao).unwrap_or(0),
        "total": u32::try_from(total).unwrap_or(0),
    })
}

/// O `BuscaEstado::default()`: sem busca guardada.
fn estado_vazio() -> Value {
    json!({ "casamentos": [], "atual": null, "ordinal": null, "posicao": 0, "total": 0 })
}

/// Se este comando pede ou abre uma **câmera**: o `compartilhar_camera`, e a
/// abertura ou a codificação de um fluxo com a fonte `"camera"`.
fn pede_a_camera(comando: &str, args: &Value) -> bool {
    comando == "compartilhar_camera"
        || (matches!(comando, "abertura_da_tela" | "codificacao_da_tela")
            && args.get("fonte").and_then(Value::as_str) == Some("camera"))
}

impl Ligacao {
    /// Atende um comando da sessão desta ligação. `None` quando o comando não
    /// é desta camada.
    pub fn atender(
        &mut self,
        comando: &str,
        args: &Value,
        pagina: &mut DaPagina,
        agora_s: i64,
    ) -> Option<Atendido> {
        if !COMANDOS_DA_SESSAO.contains(&comando) {
            return None;
        }
        // **O portão da câmera, antes de qualquer coisa**: nem o pedido nem a
        // abertura de uma câmera saem para um servidor que negociou menos que
        // o protocolo dela. Ver `tela::portao_da_fonte`.
        if self.carimbo() != 0 && pede_a_camera(comando, args) {
            if let Err(erro) = crate::tela::portao_da_fonte(
                seele_proto::screen::ScreenSource::Camera,
                self.carimbo(),
            ) {
                return Some(Err(json!(erro)));
            }
        }
        // **O relato de recepção não é erro quando não sai**, como o
        // `Enlace::relatar_recepcao` do desktop: um servidor que negociou
        // menos que o 13 não conhece a mensagem, e na bateria não há fio. A
        // resposta diz `false`, nada é escrito, e o sinal desta pessoa segue,
        // lá, como sempre foi. Sem este braço o portão geral de baixo
        // devolveria `ServidorAntigo` uma vez por segundo.
        if comando == "relatar_recepcao"
            && (self.sessao_mut().is_none() || !o_servidor_ouve_o_relato(self.carimbo()))
        {
            return Some(Ok(Feito {
                resposta: json!(false),
                eventos: Vec::new(),
                nao_saiu: None,
            }));
        }
        // **A nuvem não é erro quando não sai**, pelo mesmo motivo do relato:
        // a página pergunta `nuvem_possivel` a todo servidor e relata o que
        // recebeu a cada 30 s; um servidor que negociou menos que o 15 (ou a
        // bateria, sem fio) ouve um `false`, e a voz e a tela seguem pelo
        // caminho de hoje.
        if matches!(comando, "nuvem_possivel" | "nuvem_recebido" | "nuvem_caiu")
            && (self.sessao_mut().is_none() || !o_servidor_ouve_a_nuvem(self.carimbo()))
        {
            return Some(Ok(Feito {
                resposta: json!(false),
                eventos: Vec::new(),
                nao_saiu: None,
            }));
        }
        let mut saida = Saida::default();
        let carimbo = self.carimbo();
        if self.sessao_mut().is_none() {
            // **Na bateria**, como o motor do desktop sem cliente: o comando
            // atende pela sessão guardada (a conversa segue legível, a pendente
            // fica para a repetição, a sala e o mudo ficam lembrados para a
            // volta), e o que iria ao fio é largado.
            let Some(sessao) = self.sessao_na_bateria() else {
                return Some(Err(json!("NotConnected")));
            };
            return Some(
                atender_na_sessao(sessao, comando, args, pagina, agora_s, carimbo, &mut saida).map(
                    |resposta| Feito {
                        resposta,
                        eventos: saida.eventos,
                        nao_saiu: None,
                    },
                ),
            );
        }
        let sessao = self.sessao_mut()?;
        let resposta =
            match atender_na_sessao(sessao, comando, args, pagina, agora_s, carimbo, &mut saida) {
                Ok(resposta) => resposta,
                Err(erro) => return Some(Err(erro)),
            };
        // **O portão de versão, antes de escrever qualquer coisa**: um verbo que
        // o servidor negociado não conhece (os do perfil, no protocolo 12, diante
        // de um 11) não sai, e o erro volta tipado à casca. Vale para toda
        // mensagem que um comando monta — a tabela é a do `seele-proto`.
        for mensagem in &saida.mensagens {
            if let Err(erro) = seele_sessao::perfil::portao_do_cliente(mensagem, self.carimbo()) {
                return Some(Err(json!(erro)));
            }
        }
        let mut nao_saiu = None;
        for mensagem in &saida.mensagens {
            if let Err(erro) = self.escrever(mensagem) {
                nao_saiu = Some(recusado_aqui(mensagem, &erro));
            }
        }
        Some(Ok(Feito {
            resposta,
            eventos: saida.eventos,
            nao_saiu,
        }))
    }
}

/// Se um servidor que negociou `negociado` conhece o relato de recepção
/// (`ClientMessage::RelatoDeRecepcao`): a mesma pergunta, pela mesma tabela,
/// do `o_servidor_ouve_o_relato` do `seele-core`. Zero, o «ainda sem aperto de
/// mão», também não ouve.
fn o_servidor_ouve_o_relato(negociado: u8) -> bool {
    let relato = ClientMessage::RelatoDeRecepcao(seele_proto::signal::Recepcao {
        perda: None,
        jitter_ms: None,
    });
    seele_sessao::perfil::portao_do_cliente(&relato, negociado).is_ok()
}

/// Se um servidor que negociou `negociado` distribui pela nuvem (protocolo
/// 15): a mesma tabela do portão de versão, pelo `NuvemPossivel`.
fn o_servidor_ouve_a_nuvem(negociado: u8) -> bool {
    seele_sessao::perfil::portao_do_cliente(&ClientMessage::NuvemPossivel, negociado).is_ok()
}

/// A frase do registro para uma mensagem que o fio não levou.
fn recusado_aqui(mensagem: &ClientMessage, erro: &ControlError) -> String {
    let nome = serde_json::to_value(mensagem)
        .ok()
        .and_then(|valor| match valor {
            Value::String(nome) => Some(nome),
            Value::Object(campos) => campos.keys().next().cloned(),
            _ => None,
        })
        .unwrap_or_default();
    format!("o fio recusou o {nome}: {erro:?}; nada saiu, e a sessão segue")
}

/// `carimbo` é o número que a sessão negociou: o dos quadros que a página
/// escreve ela mesma num fluxo próprio (o cabeçalho do anexo), e não só o do
/// controle. Um servidor 1.2 negocia o 13 e recusa um quadro 16.
#[allow(clippy::too_many_lines)]
fn atender_na_sessao(
    sessao: &mut Sessao,
    comando: &str,
    args: &Value,
    pagina: &mut DaPagina,
    agora_s: i64,
    carimbo: u8,
    saida: &mut Saida,
) -> Result<Value, Value> {
    let a = Args { comando, args };
    match comando {
        // ---------------------------------------------------- a conversa
        "open_channel" => {
            let channel = ChannelId(a.u32("channel")?);
            saida.mensagens.push(ClientMessage::JoinChannel { channel });
            sessao.room.open_channel(channel);
            // A página, e logo atrás a cerca dela: o `Pong` deste `Ping` diz à
            // sessão onde o histórico acaba e a conversa ao vivo começa — sem
            // ele, uma menção de ontem levantaria o aviso de agora. O mesmo
            // que o desktop manda (`Room::esperar_historico`).
            let cerca = sessao.room.esperar_historico(channel);
            saida.mensagens.push(ClientMessage::FetchHistory {
                channel,
                cursor: None,
                limit: PAGINA_DO_HISTORICO,
            });
            saida
                .mensagens
                .push(ClientMessage::Ping { timestamp: cerca });
            sessao.a_conversa_mudou(&mut saida.eventos);
            // As não lidas do canal que abriu zeraram, e moram na lista de
            // canais.
            saida.eventos.push(json!("ChannelsChanged"));
            Ok(Value::Null)
        }
        "send_message" => {
            let channel = ChannelId(a.u32("channel")?);
            let corpo = a.texto("body")?;
            // `repliesTo`, opcional: a mensagem a que esta responde (o
            // `send_reply` do desktop). A conta (o que se apara, o zero, o
            // teto) é a de `seele_sessao::comandos::texto::enviar`.
            // O corpo em branco responde a chave vazia antes de o `repliesTo`
            // ser lido, como sempre: um `repliesTo` torto não vira erro aqui.
            if corpo.trim().is_empty() {
                return Ok(json!(""));
            }
            let replies_to = a.u64_opcional("repliesTo")?;
            // Num servidor cego (ou que se espera cego), o corpo vai como a
            // página o cifrou (`cifrado`), e o claro fica só na pendente.
            let cifrado = corpo_cego_ou_recusa(sessao, &a)?;
            let Some(envio) = texto::enviar(Casca::Pagina, &corpo, replies_to).map_err(erro)?
            else {
                return Ok(json!(""));
            };
            let chave = pagina.chaves.tirar();
            sessao.room.anotar_resposta(
                channel,
                chave,
                envio.corpo.clone(),
                envio.responde_a,
                agora_s,
            );
            sessao.a_conversa_mudou(&mut saida.eventos);
            if let Some(recusa) = envio.recusa {
                if sessao.room.recusar_envio(chave, recusa) {
                    sessao.a_conversa_mudou(&mut saida.eventos);
                }
                return Ok(json!(chave.get().to_string()));
            }
            saida
                .mensagens
                .push(com_o_corpo(envio.mensagem(channel, chave), cifrado));
            Ok(json!(chave.get().to_string()))
        }
        "reenviar_mensagem" => {
            let Some(chave) = texto::chave_da_pendente(&a.texto("clientMessageId")?) else {
                return Ok(json!(false));
            };
            // A pendente guarda o claro: num servidor cego ela só sai de novo
            // cifrada outra vez pela página.
            let Ok(cifrado) = corpo_cego_ou_recusa(sessao, &a) else {
                return Ok(json!(false));
            };
            let Some((channel, corpo, replies_to)) = sessao
                .room
                .pendentes
                .iter()
                .find(|pendente| pendente.client_message_id == chave)
                .map(|pendente| (pendente.channel, pendente.body.clone(), pendente.replies_to))
            else {
                return Ok(json!(false));
            };
            if let Some(recusa) = grande_demais(&corpo) {
                if sessao.room.recusar_envio(chave, recusa) {
                    sessao.a_conversa_mudou(&mut saida.eventos);
                }
                return Ok(json!(true));
            }
            sessao
                .room
                .anotar_envio(channel, chave, corpo.clone(), agora_s);
            sessao.a_conversa_mudou(&mut saida.eventos);
            // A resposta anotada no primeiro envio vai junto.
            saida.mensagens.push(ClientMessage::SendMessage {
                channel,
                body: cifrado.unwrap_or(corpo),
                replies_to,
                client_message_id: chave,
            });
            Ok(json!(true))
        }
        "descartar_mensagem" => {
            let Some(chave) = texto::chave_da_pendente(&a.texto("clientMessageId")?) else {
                return Ok(Value::Null);
            };
            let corpo = sessao.room.descartar_envio(chave);
            if corpo.is_some() {
                sessao.a_conversa_mudou(&mut saida.eventos);
            }
            Ok(json!(corpo))
        }
        // Uma pendente não tem id de servidor: não há o que remover lá
        // (`seele_sessao::comandos::texto::remover_mensagem`).
        "remover_mensagem" => {
            let pedido = texto::remover_mensagem(a.u64("message")?).map_err(erro)?;
            saida.mensagens.push(pedido.into());
            Ok(Value::Null)
        }
        // **Editar a própria mensagem** (protocolo 13): as recusas locais do
        // desktop, com os mesmos nomes, pela mesma função
        // (`seele_sessao::comandos::texto::editar_mensagem`); o portão de
        // versão é o de toda mensagem.
        "editar_mensagem" => {
            let message = a.u64("message")?;
            // O zero é recusado antes de o corpo ser lido, como sempre: sem
            // `body`, editar o zero ainda é `UnknownMessage`.
            texto::remover_mensagem(message).map_err(erro)?;
            let pedido = texto::editar_mensagem(message, &a.texto("body")?).map_err(erro)?;
            let cifrado = corpo_cego_ou_recusa(sessao, &a)?;
            saida.mensagens.push(com_o_corpo(pedido.into(), cifrado));
            Ok(Value::Null)
        }
        "desbanir_pessoa" => {
            saida.mensagens.push(ClientMessage::UnbanPerson {
                person: PersonId(a.u64("person")?),
            });
            Ok(Value::Null)
        }
        // Pede, e não espera: a lista chega pelo `BanidosChanged`, e é lida
        // em `banidos`.
        "listar_banidos" => {
            saida.mensagens.push(ClientMessage::ListBans);
            Ok(Value::Null)
        }
        "banidos" => Ok(json!(seele_sessao::retrato::banidos_de(&sessao.room))),
        "messages" => Ok(Value::Array(conversa_de(&sessao.room))),
        // Sobre os corpos que o `messages` devolve, crus e com as pendentes,
        // como o `buscar` do desktop; o cursor atravessa a reconstrução
        // (`Search::resume_at`).
        "buscar" => {
            let termo = a.texto("termo")?;
            let conversa = conversa_de(&sessao.room);
            let corpos = conversa.iter().map(|mensagem| {
                mensagem
                    .get("body")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
            });
            let mut busca = Search::new(corpos, &termo);
            if let Some(anterior) = pagina.busca.as_ref().and_then(Search::current) {
                busca.resume_at(anterior);
            }
            let estado = estado_da_busca(&busca);
            pagina.busca = Some(busca);
            Ok(estado)
        }
        "membros_fora_do_ar" => Ok(Value::Array(fora_do_ar_de(&sessao.room))),
        "dispensar_aviso" => {
            if sessao.room.dispensar_aviso() {
                saida.eventos.push(json!("TelemetryChanged"));
            }
            Ok(Value::Null)
        }
        "escolher_apelido" => {
            let name = a.texto("apelido")?.trim().to_owned();
            if !name.is_empty() {
                saida.mensagens.push(ClientMessage::SetNickname { name });
            }
            Ok(Value::Null)
        }
        "icone_do_server" => Ok(json!(sessao.room.icon)),
        // **O perfil público** (0.19, protocolo 12): os mesmos três do desktop.
        // A leitura é da sala; os dois verbos validam como o desktop
        // (`Connection::gravar_perfil`) e o portão de versão é de quem escreve
        // no fio (`Ligacao::atender`).
        "perfis" => Ok(json!(sessao
            .room
            .perfis
            .values()
            .map(seele_sessao::perfil::perfil_na_tela)
            .collect::<Vec<_>>())),
        // **Os selos do perfil** (2.0.2): os que valem, conferidos aqui como no
        // desktop, contra a chave oficial do serviço e o relógio da página.
        // A página não tem conta do app, então nem o próprio selo é publicado
        // daqui, e todos são conferidos como os de outra pessoa.
        "selos" => Ok(json!(seele_sessao::perfil::selos_na_tela(
            &sessao.room.selos,
            seele_proto::credencial_premium::chave_oficial().as_ref(),
            None,
            None,
            u64::try_from(agora_s).unwrap_or(0),
        ))),
        "gravar_perfil" => {
            let revisao = a.u32("revisao")?;
            let entrada: seele_sessao::perfil::EntradaDoPerfil = a
                .campo("entrada")
                .and_then(|valor| serde_json::from_value(valor.clone()).ok())
                .ok_or_else(|| a.invalido("entrada", "os campos do perfil"))?;
            let mensagem = seele_sessao::perfil::montar_gravar(revisao, &entrada)
                .map_err(|erro| json!(erro))?;
            saida.mensagens.push(mensagem);
            Ok(Value::Null)
        }
        "tirar_imagem_do_perfil" => {
            let lado: seele_proto::perfil::LadoDoPerfil = a
                .campo("lado")
                .and_then(|valor| serde_json::from_value(valor.clone()).ok())
                .ok_or_else(|| a.invalido("lado", "Foto ou Capa"))?;
            saida
                .mensagens
                .push(seele_sessao::perfil::mensagem_de_tirar(lado));
            Ok(Value::Null)
        }
        "imagem_da_pessoa" => {
            let pessoa = PersonId(a.u64("person")?);
            Ok(json!(sessao.room.person_icons.get(&pessoa).map(
                |png| format!("data:image/png;base64,{}", base64(png))
            )))
        }
        // Pede um anexo ao servidor, que o manda num fluxo próprio; diz o que o
        // histórico sabe dele (o nome, o tipo alegado e o tamanho), ou `null`.
        "pedir_anexo" => {
            let anexo = a.u64("anexo")?;
            saida.mensagens.push(ClientMessage::FetchAttachment {
                attachment: seele_proto::ids::AttachmentId(anexo),
            });
            Ok(descricao_do_anexo(&sessao.room, anexo))
        }
        // O `destino_de` do desktop, com a pasta que a página diz: o anexo do
        // histórico, o nome conferido pelas regras de lá, e o nome ao lado.
        "destino_do_anexo" => {
            let anexo = a.u64("anexo")?;
            let pasta = a.texto("pasta")?;
            let Some((nome, _, _)) = crate::previa::anexo_no_historico(&sessao.room, anexo) else {
                return Err(
                    json!({ "reason": "AnexoDesconhecido", "claimed": "", "folder": pasta }),
                );
            };
            let mostrado = seele_sessao::nome_do_anexo::para_mostrar(&nome);
            match seele_sessao::nome_do_anexo::nome_seguro(&nome) {
                Ok(seguro) => Ok(json!({
                    "folder": pasta,
                    "file_name": seguro,
                    "beside": seele_sessao::nome_do_anexo::nome_ao_lado(seguro, 2),
                })),
                Err(_) => {
                    Err(json!({ "reason": "NomeRecusado", "claimed": mostrado, "folder": pasta }))
                }
            }
        }
        // O que vai na frente dos bytes de um anexo que sobe: o tipo do fluxo e
        // o `AttachmentHeader` enquadrado, com a chave da página (o número que o
        // `enviar_anexo` do desktop devolve). O hash é o dos bytes, em hex.
        "cabecalho_do_anexo" => {
            let hash = a.texto("hash")?;
            let Some(content_hash) = crate::ligacao::bytes_do_hex(&hash) else {
                return Err(json!(format!(
                    "invalid args `hash` for command `{comando}`: esperava 32 bytes em hex"
                )));
            };
            // Num servidor cego, o corpo é o cifrado (com o nome, o tipo e o
            // tamanho de verdade dentro) e o servidor só vê os neutros; os
            // bytes, o tamanho e o hash são os do arquivo cifrado.
            let cego = !sessao.room.pode_mandar_em_claro();
            let body = a.texto("body")?;
            if cego && !seele_sessao::sala_cega::e_corpo_cego(&body) {
                return Err(json!("ServidorCego"));
            }
            let (file_name, declared_type) = if cego {
                (
                    seele_proto::cego::NOME_NEUTRO.to_owned(),
                    seele_proto::cego::TIPO_NEUTRO.to_owned(),
                )
            } else {
                (a.texto("nome")?, a.texto("tipo")?)
            };
            let chave = pagina.chaves.tirar();
            let cabecalho = seele_proto::attachment::AttachmentHeader {
                channel: ChannelId(a.u32("channel")?),
                client_message_id: chave,
                body,
                replies_to: None,
                file_name,
                declared_type,
                declared_len: a.u64("tamanho")?,
                content_hash,
            };
            let mut fluxo = vec![seele_proto::stream::StreamType::Attachment.byte()];
            let enquadrado = seele_proto::control::encode_em(carimbo, &cabecalho)
                .and_then(|quadro| seele_proto::quadro::enquadrar(&quadro));
            match enquadrado {
                Ok(bytes) => {
                    fluxo.extend(bytes);
                    Ok(json!({ "id": chave.get(), "cabecalho": fluxo }))
                }
                // O que o fio não leva cai como a transferência do desktop cai:
                // a página o diz com o número, e nada sobe.
                Err(erro) => Ok(json!({ "id": chave.get(), "recusa": format!("{erro:?}") })),
            }
        }
        // ------------------------------------------- o servidor cego (ADR 0076)
        // A página sabe que o servidor é cego antes do `CegoEstado` (lembrado
        // pela impressão, ou o `cego=` do link): nada sai em claro até ele.
        "cego_esperar" => {
            sessao.room.esperar_cego();
            saida.eventos.push(json!("ServerChanged"));
            Ok(Value::Null)
        }
        // O que o chaveiro do `seele_web_cego.wasm` quer mandar: só as cegas.
        "cego_mandar" => {
            let mensagem = a
                .campo("mensagem")
                .and_then(mensagem_cega)
                .ok_or_else(|| a.invalido("mensagem", "uma mensagem cega"))?;
            saida.mensagens.push(mensagem);
            Ok(Value::Null)
        }
        // As trancadas de todos os canais, e quem sou eu (o autor que vai nos
        // dados associados do que esta página cifra).
        // O link de um convite com a chave (o `link_do_convite_cego` do app):
        // o endereço por onde a página entrou, a impressão, o token que o
        // servidor deu e o `cego=` que o chaveiro sorteou.
        // Quem entrou pelo código (`#CÓDIGO`) recebe o link curto.
        "cego_link_do_convite" => {
            let segredo = a
                .texto_opcional("segredo")?
                .and_then(|s| seele_proto::cego::segredo_do_link(&s).ok());
            Ok(json!(seele_proto::uri::link_do_convite_cego(
                &a.texto("endereco")?,
                a.texto_opcional("impressao")?,
                &a.texto("token")?,
                segredo,
            )))
        }
        // A forma do navegador de um convite do app (`seele://…`), ou `null`.
        "cego_link_do_navegador" => Ok(json!(seele_proto::uri::link_do_navegador_do_convite(
            &a.texto("link")?
        ))),
        // O canal de uma mensagem conhecida: a edição cega cifra para ele.
        "cego_canal_de" => {
            let id = a.u64("message")?;
            Ok(json!(sessao
                .room
                .mensagens
                .values()
                .flatten()
                .find(|mensagem| mensagem.id.0 == id)
                .map(|mensagem| mensagem.channel.0)))
        }
        "cego_trancadas" => Ok(json!({
            "eu": sessao.room.me.map(|pessoa| pessoa.0),
            "cego": sessao.room.e_cego(),
            "trancadas": sessao.room.mensagens_trancadas(),
        })),
        // O que o chaveiro abriu (e o que não abre), de volta ao `Room`.
        "cego_abertas" => {
            let mut mudou = seele_sessao::state::Changed::default();
            let lista = |campo: &str| -> Vec<Value> {
                a.campo(campo)
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default()
            };
            for (aberta, valor) in lista("abertas")
                .into_iter()
                .map(|v| (true, v))
                .chain(lista("nao_abriram").into_iter().map(|v| (false, v)))
            {
                let (Some(canal), Some(id), Some(corpo)) = (
                    valor.get("canal").and_then(Value::as_u64),
                    valor.get("id").and_then(Value::as_u64),
                    valor.get("corpo").and_then(Value::as_str),
                ) else {
                    continue;
                };
                let conteudo = if aberta {
                    match serde_json::from_value::<seele_sessao::sala_cega::Aberta>(valor.clone()) {
                        Ok(conteudo) => Some(conteudo),
                        Err(_) => continue,
                    }
                } else {
                    None
                };
                let Ok(canal) = u32::try_from(canal) else {
                    continue;
                };
                let feito = sessao.room.abrir_mensagem(
                    ChannelId(canal),
                    seele_proto::ids::MessageId(id),
                    corpo,
                    conteudo,
                );
                mudou.messages |= feito.messages;
                mudou.notice |= feito.notice;
            }
            if mudou.messages {
                sessao.a_conversa_mudou(&mut saida.eventos);
            }
            // A menção que só se sabe depois de abrir: o mesmo `NoticeRaised`
            // da dobra.
            if let (true, Some(aviso)) = (mudou.notice, sessao.room.notice.as_ref()) {
                saida.eventos.push(json!({
                    "NoticeRaised": { "notice": seele_sessao::retrato::aviso_de(aviso) }
                }));
            }
            Ok(json!(mudou.messages))
        }
        // O espelho do chaveiro: se tem a chave, a época, as épocas, e se
        // esta página criou a primeira (o aviso ao dono).
        "cego_chaves" => {
            let epocas: Vec<u32> = a
                .campo("epocas")
                .cloned()
                .and_then(|valor| serde_json::from_value(valor).ok())
                .unwrap_or_default();
            let feito = sessao.room.chaves_do_chaveiro(
                a.booleano("tem_a_chave")?,
                a.u32("epoca")?,
                epocas,
                a.campo("criou_a_primeira")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            );
            if feito.server {
                saida.eventos.push(json!("ServerChanged"));
            }
            Ok(json!(feito.server))
        }
        // A lista de quem tem a chave, conferida no `.wasm` do cego (ou
        // `null`: o servidor não a guarda), de volta ao retrato.
        "cego_lista" => {
            let lista = match a.campo("lista") {
                None | Some(Value::Null) => None,
                Some(valor) => Some(
                    serde_json::from_value::<seele_proto::quem_tem_a_chave::ListaConferida>(
                        valor.clone(),
                    )
                    .map_err(|_| a.invalido("lista", "uma lista conferida"))?,
                ),
            };
            let feito = sessao.room.lista_do_chaveiro(lista);
            if feito.server {
                saida.eventos.push(json!("ServerChanged"));
            }
            Ok(json!(feito.server))
        }
        // Os nomes que o `Room` conhece: vão no registro de quem recebe a
        // chave.
        "cego_nomes" => Ok(json!(sessao
            .room
            .nomes_conhecidos()
            .into_iter()
            .map(|(id, nome)| json!([id.0, nome]))
            .collect::<Vec<_>>())),
        "cego_dispensar_aviso" => {
            let dispensou = sessao.room.dispensar_aviso_ao_dono();
            if dispensou {
                saida.eventos.push(json!("ServerChanged"));
            }
            Ok(json!(dispensou))
        }
        "mod_request" => {
            let (request, id) = (a.u32("request")?, a.texto("id")?);
            let (channel, payload) = (ChannelId(a.u32("channel")?), a.texto("payload")?);
            // **A ação declarada** (API 7, capacidade `acoes`), como no comando
            // Tauri: com `acao`, o pedido vai como `AcaoDeMod`, e quem confere a
            // ação e a permissão é o servidor.
            saida.mensagens.push(match a.texto_opcional("acao")? {
                Some(acao) => ClientMessage::AcaoDeMod {
                    request,
                    id,
                    channel,
                    acao,
                    payload,
                },
                None => ClientMessage::ModRequest {
                    request,
                    id,
                    channel,
                    payload,
                },
            });
            Ok(Value::Null)
        }

        // ---------------------------------------------- o que se modera
        //
        // As salas, os canais e o nome do servidor: o nome em branco não sai,
        // pela regra de `seele_sessao::comandos::salas`.
        "criar_voice_room" => {
            let name = a.texto("name")?;
            let limit = a.u16("limit")?;
            let channel = a.u32_opcional("channel")?;
            saida.pedir(salas::criar_sala(name, limit, channel));
            Ok(Value::Null)
        }
        "criar_linha" => {
            saida.pedir(salas::criar_linha(a.texto("name")?));
            Ok(Value::Null)
        }
        "renomear_voice_room" => {
            let voice_room = a.u32("voiceRoom")?;
            let name = a.texto("name")?;
            saida.pedir(salas::renomear_sala(voice_room, name));
            Ok(Value::Null)
        }
        "renomear_linha" => {
            let channel = a.u32("channel")?;
            let name = a.texto("name")?;
            saida.pedir(salas::renomear_linha(channel, name));
            Ok(Value::Null)
        }
        "renomear_server" => {
            saida.pedir(salas::renomear_servidor(a.texto("name")?));
            Ok(Value::Null)
        }
        "expulsar_pessoa" => {
            saida.mensagens.push(ClientMessage::KickPerson {
                person: PersonId(a.u64("person")?),
            });
            Ok(Value::Null)
        }
        "banir_pessoa" => {
            saida.mensagens.push(ClientMessage::BanPerson {
                person: PersonId(a.u64("person")?),
                reason: a.texto_opcional("reason")?,
                expires_at: a.i64_opcional("expiresAt")?,
            });
            Ok(Value::Null)
        }
        "mover_pessoa" => {
            saida.mensagens.push(ClientMessage::MovePerson {
                person: PersonId(a.u64("person")?),
                voice_room: VoiceRoomId(a.u32("voiceRoom")?),
            });
            Ok(Value::Null)
        }
        "apagar_voice_room" => {
            saida.pedir(Some(salas::apagar_sala(a.u32("voiceRoom")?)));
            Ok(Value::Null)
        }
        "apagar_linha" => {
            saida.pedir(Some(salas::apagar_linha(a.u32("channel")?)));
            Ok(Value::Null)
        }
        // A resposta é o `ChannelWeighed`, e quem espera por ela é a ponte.
        "peso_da_linha" => {
            let channel = ChannelId(a.u32("channel")?);
            // Guardado **antes** de sair, como o `pending_weights` do desktop.
            sessao.pesos_pendentes.push_back(channel);
            saida
                .mensagens
                .push(ClientMessage::WeighChannel { channel });
            Ok(Value::Null)
        }
        "aplicar_icone_do_server" => {
            let icon = Some(a.bytes("icone")?);
            conferir_o_icone(icon.as_deref())?;
            saida.mensagens.push(ClientMessage::SetServerIcon { icon });
            Ok(Value::Null)
        }
        "tirar_icone_do_server" => {
            saida
                .mensagens
                .push(ClientMessage::SetServerIcon { icon: None });
            Ok(Value::Null)
        }
        // O banner do servidor (protocolo 18): num servidor 17 não há o que
        // perguntar nem o que tirar, e a página ouve o `ServidorAntigo` do
        // desktop em vez de um quadro que o servidor não entende.
        "fala_o_banner" => Ok(json!(
            seele_proto::vocabulario::desde_do_cliente(&ClientMessage::RemoveServerBanner)
                <= carimbo
        )),
        "tirar_banner_do_servidor" => {
            let tirar = ClientMessage::RemoveServerBanner;
            let exige = seele_proto::vocabulario::desde_do_cliente(&tirar);
            if exige > carimbo {
                return Err(json!({ "ServidorAntigo": { "negociado": carimbo, "exige": exige } }));
            }
            saida.mensagens.push(tirar);
            Ok(Value::Null)
        }
        // O `set_person_icon` da FFI, que a ponte chama depois de encolher a
        // imagem escolhida (`escolher_minha_imagem`), ao tirar
        // (`tirar_minha_imagem`) e ao entrar com o retrato guardado.
        "minha_imagem" => {
            let icon = a.bytes_opcional("icone")?;
            conferir_o_icone(icon.as_deref())?;
            saida.mensagens.push(ClientMessage::SetPersonIcon { icon });
            Ok(Value::Null)
        }

        // ------------------------------------------- a sala e as telas
        "enter_voice_room" => {
            let voice_room = VoiceRoomId(a.u32("voiceRoom")?);
            let senha = a.texto_opcional("senha")?;
            // A senha que o fio não leva é recusada aqui, com o aviso da recusa
            // de entrada: a mesma frase que o servidor daria.
            if senha
                .as_ref()
                .is_some_and(|senha| senha.len() > MAX_NICKNAME_LEN)
            {
                let recusa = Notice {
                    severity: AlertSeverity::Warning,
                    reason: AlertReason::VoiceRoomEntryRefused,
                    operator_text: None,
                };
                let notice = aviso_de(&recusa);
                sessao.room.notice = Some(recusa);
                saida
                    .eventos
                    .push(json!({ "NoticeRaised": { "notice": notice } }));
                return Ok(Value::Null);
            }
            saida.mensagens.push(ClientMessage::EnterVoiceRoom {
                voice_room,
                password: senha,
            });
            // O `Ping` marcado logo atrás: o `Pong` dele diz que a entrada não
            // foi recusada (`seele_sessao::assento`).
            sessao.entradas_pedidas += 1;
            saida.mensagens.push(ClientMessage::Ping {
                timestamp: carimbo_da_entrada(sessao.entradas_pedidas),
            });
            sessao.room.enter_voice_room(voice_room);
            saida.eventos.push(json!("RosterChanged"));
            Ok(Value::Null)
        }
        "leave_voice_room" => {
            saida.mensagens.push(ClientMessage::LeaveVoiceRoom);
            sessao.room.leave_voice_room();
            saida.eventos.push(json!("RosterChanged"));
            Ok(Value::Null)
        }
        "sala_da_voz" => Ok(json!({
            "sala": sessao.room.sala_confirmada().map(|sala| sala.0),
            "desejada": sessao.room.current_voice_room.map(|sala| sala.0),
            "voz": sessao.room.ssrc.map(|ssrc| ssrc.0),
        })),
        // A ordem dos erros é a do desktop: quem não está na sala, e depois a
        // página sem áudio (`comAudio`, que a ponte diz).
        "set_volume" => {
            let apelido = a.texto("nickname")?;
            let percent = a.u16("percent")?;
            if sessao.room.ssrc_of(&apelido).is_none() {
                return Err(json!("UnknownPerson"));
            }
            if !a.booleano("comAudio")? {
                return Err(json!("NoAudioDevice"));
            }
            sessao.guardar_volume(&apelido, percent);
            Ok(Value::Null)
        }
        "volumes_locais" => Ok(json!(sessao.volumes())),
        "set_muted" => {
            saida
                .mensagens
                .push(ClientMessage::SetMuted(a.booleano("on")?));
            Ok(Value::Null)
        }
        "set_total_isolation" => {
            saida
                .mensagens
                .push(ClientMessage::SetTotalIsolation(a.booleano("on")?));
            Ok(Value::Null)
        }
        "assistir" => {
            let tela = ScreenId(a.u32("tela")?);
            let quero = a.booleano("quero")?;
            let escolha = if quero {
                EscolhaDeTela::Esta(tela)
            } else if sessao.escolha.tela() == Some(tela)
                || sessao.escolha == EscolhaDeTela::NinguemEscolheu
            {
                EscolhaDeTela::Nenhuma
            } else {
                sessao.escolha
            };
            if escolha != sessao.escolha {
                sessao.escolha = escolha;
                saida.eventos.push(json!("ScreenChanged"));
            }
            // Devolver a que o servidor ligou é deixar de recebê-la (a mesma
            // linha do `assistir` da FFI).
            if !quero {
                sessao.tela_ligada.esquecer(tela);
            }
            saida.mensagens.push(if quero {
                ClientMessage::WatchScreen { screen: tela }
            } else {
                ClientMessage::UnwatchScreen { screen: tela }
            });
            Ok(Value::Null)
        }
        // **A tela que esta ponta compartilha** (3.10): o pedido fica guardado
        // (o `minha_transmissao.pedido` do retrato), e o servidor responde com o
        // `ScreenShareStarted` que abre o fluxo. Quem captura é a página.
        "compartilhar_tela" => {
            let limites = a.limites("limites")?;
            sessao.pedir(Some(limites));
            saida.mensagens.push(ClientMessage::StartScreenShare);
            Ok(Value::Null)
        }
        // **A câmera, no lugar da tela** (protocolo 13): o mesmo pedido e o
        // mesmo `StartScreenShare`, com os limites dela. O que a distingue é a
        // fonte na abertura do fluxo, e o portão de versão já passou
        // (`Ligacao::atender`).
        "compartilhar_camera" => {
            let limites = crate::tela::limites_da_camera(&a.limites("limites")?);
            sessao.pedir(Some(limites));
            saida.mensagens.push(ClientMessage::StartScreenShare);
            Ok(Value::Null)
        }
        // Idempotente: o pedido sai, e o servidor fica sabendo.
        "parar_de_compartilhar" => {
            sessao.pedir(None);
            saida.mensagens.push(ClientMessage::StopScreenShare);
            Ok(Value::Null)
        }
        // Só com a transmissão no ar, e nada no fio: o teto é desta ponta.
        "ajustar_limites_da_tela" => {
            let limites = a.limites("limites")?;
            if seele_sessao::retrato::minha_tela_de(&sessao.room, None).is_some() {
                sessao.pedir(Some(limites));
            }
            Ok(Value::Null)
        }
        "codificacao_da_tela" => {
            let limites = a.limites("limites")?;
            let (largura, altura) = (a.u32("largura")?, a.u32("altura")?);
            // Uma câmera tem o teto dela, peça a página o que pedir, e fica
            // com a codificação de antes (a cadência e a banda como pedidas):
            // a régua da tela não a alcança, à espera de decisão do dono.
            if a.fonte("fonte")? == seele_proto::screen::ScreenSource::Camera {
                Ok(crate::tela::codificacao_como_pedida(
                    &crate::tela::limites_da_camera(&limites),
                    largura,
                    altura,
                ))
            } else {
                Ok(crate::tela::codificacao(&limites, largura, altura))
            }
        }
        "abertura_da_tela" => {
            let lado = |nome: &str| -> Result<u16, Value> { a.u16(nome) };
            crate::tela::abertura(
                a.u32("tela")?,
                a.fonte("fonte")?,
                lado("largura")?,
                lado("altura")?,
            )
            .map(|bytes| json!(bytes))
            .map_err(|motivo| json!(format!("a abertura da tela: {motivo}")))
        }
        // O `Ping` de rotina: o `Pong` dele é o que a bateria conta.
        "ping_de_rotina" => {
            sessao.pings += 1;
            saida.mensagens.push(ClientMessage::Ping {
                timestamp: sessao.pings,
            });
            Ok(Value::Null)
        }
        // **O relato de recepção** (protocolo 13): o que a voz que toca mediu
        // na janela, com as unidades do desktop — a perda de 0 a 1 e o jitter
        // em milissegundos. `null` ou ausente é «não medido». A forma é a do
        // `Recepcao::medida`, a mesma porta do desktop: o que não é medida
        // (não finito, negativo) vira «não medido», e sem nenhum dos dois não
        // há relato — a resposta diz se saiu.
        "relatar_recepcao" => {
            #[allow(
                clippy::cast_possible_truncation,
                reason = "uma fração e milissegundos; f32 é o que o fio carrega"
            )]
            let numero = |nome: &str| a.campo(nome).and_then(Value::as_f64).map(|n| n as f32);
            match seele_proto::signal::Recepcao::medida(numero("perda"), numero("jitter_ms")) {
                Some(relato) => {
                    saida
                        .mensagens
                        .push(ClientMessage::RelatoDeRecepcao(relato));
                    Ok(json!(true))
                }
                None => Ok(json!(false)),
            }
        }
        // ----------------------------------- a nuvem (protocolo 15)
        //
        // A página só carrega as descrições de sessão da segunda conexão (a
        // com o SFU da Cloudflare): quem fala com a API é quem hospeda.
        // **A fonte da voz de uma pessoa**, para a voz que chega pela nuvem
        // (`voz_chegou_da_nuvem`, na instância da página): um bloco que o
        // JavaScript não lê e só repassa, como o dos ganhos — a SSRC não vira
        // número que ele use. `null` para quem a sala não conhece.
        "fonte_da_voz" => Ok(sessao
            .room
            .people
            .get(&PersonId(a.u64("pessoa")?))
            .and_then(|pessoa| pessoa.ssrc)
            .map_or(Value::Null, |ssrc| json!(ssrc.0.to_le_bytes()))),
        // **Qual transmissão pedir pela nuvem**: lá, assistir é sempre pedido
        // (a sala não empurra), e sem escolha a página pede a que o servidor
        // ligaria sozinho. A resposta é a tela pedida, ou `null`.
        // **A abertura da transmissão que sobe pela nuvem** (proposta da N6):
        // o `TelaPorMidia` de hoje, com os onze bytes que abririam o fluxo, a
        // cada geração; quem hospeda a repassa a quem assiste.
        "nuvem_abertura_da_tela" => {
            let lado = |nome: &str| -> Result<u16, Value> { a.u16(nome) };
            let fluxo = crate::tela::abertura(
                a.u32("tela")?,
                a.fonte("fonte")?,
                lado("largura")?,
                lado("altura")?,
            )
            .map_err(|motivo| json!(format!("a abertura da tela: {motivo}")))?;
            // O fluxo começa pelo byte do tipo; a abertura é o resto.
            let abertura = fluxo
                .get(1..)
                .and_then(|resto| resto.try_into().ok())
                .ok_or_else(|| json!("a abertura da tela: sem os onze bytes"))?;
            saida
                .mensagens
                .push(ClientMessage::TelaPorMidia { abertura });
            Ok(Value::Null)
        }
        // A abertura que chegou num `TelaPorMidia` a quem assiste pela nuvem:
        // de que tela é, a fonte e as medidas.
        "nuvem_ler_abertura" => {
            let bytes = a.bytes("abertura")?;
            let (abertura, _) = seele_proto::screen::ScreenHeader::decode(&bytes)
                .map_err(|erro| a.invalido("abertura", &format!("os onze bytes ({erro})")))?;
            Ok(json!({
                "tela": abertura.screen.0,
                "fonte": crate::tela::nome_da_fonte(abertura.source),
                "largura": abertura.width,
                "altura": abertura.height,
            }))
        }
        "nuvem_assistir_o_padrao" => Ok(match sessao.tela_padrao_da_nuvem() {
            Some(tela) => {
                saida
                    .mensagens
                    .push(ClientMessage::WatchScreen { screen: tela });
                json!(tela.0)
            }
            None => Value::Null,
        }),
        // A nuvem saiu: a transmissão que se assistia é pedida de novo pelo
        // caminho de hoje.
        "nuvem_reassistir" => Ok(match sessao.tela_assistida() {
            Some(tela) => {
                saida
                    .mensagens
                    .push(ClientMessage::WatchScreen { screen: tela });
                json!(tela.0)
            }
            None => Value::Null,
        }),
        // A imagem de uma tela abriu (ou fechou) pela nuvem: no retrato, como
        // a que o fluxo do servidor abre.
        "nuvem_tela" => {
            sessao.nuvem_tela(ScreenId(a.u32("tela")?), a.booleano("aberta")?);
            Ok(Value::Null)
        }
        // A transmissão de uma pessoa (a de uma faixa assinada), ou `null`.
        "nuvem_tela_da_pessoa" => {
            let pessoa = PersonId(a.u64("pessoa")?);
            Ok(sessao
                .room
                .telas
                .values()
                .find(|tela| tela.person == pessoa)
                .map_or(Value::Null, |tela| json!(tela.screen.0)))
        }
        "nuvem_possivel" => {
            saida.mensagens.push(ClientMessage::NuvemPossivel);
            Ok(json!(true))
        }
        "nuvem_abrir" => {
            saida.mensagens.push(ClientMessage::NuvemAbrir {
                oferta: a.texto("oferta")?,
            });
            Ok(Value::Null)
        }
        // **A vez de oferecer** (N11, ADR 0075): a página pede a vez sem SDP
        // e só cria a oferta da publicação com o `NuvemSuaVez`.
        "nuvem_quero_publicar" => {
            saida.mensagens.push(ClientMessage::NuvemQueroPublicar);
            Ok(Value::Null)
        }
        "nuvem_publicar" => {
            saida.mensagens.push(ClientMessage::NuvemPublicar {
                oferta: a.texto("oferta")?,
                faixas: a.faixas("faixas")?,
            });
            Ok(Value::Null)
        }
        "nuvem_resposta" => {
            saida.mensagens.push(ClientMessage::NuvemResposta {
                resposta: a.texto("resposta")?,
            });
            Ok(Value::Null)
        }
        "nuvem_recebido" => {
            saida.mensagens.push(ClientMessage::NuvemRecebido {
                bytes: a.u64("bytes")?,
            });
            Ok(json!(true))
        }
        // **A página viu a nuvem cair** (decisão do coordenador): nenhuma
        // faixa assinada trouxe pacote no limiar, ou o ICE caiu. Ela já voltou
        // ao caminho de hoje; quem hospeda passa a assinar por ela.
        "nuvem_caiu" => {
            saida.mensagens.push(ClientMessage::NuvemCaiu);
            Ok(json!(true))
        }
        "pedir_quadro_chave" => {
            saida.mensagens.push(ClientMessage::RequestKeyFrame {
                screen: ScreenId(a.u32("tela")?),
            });
            Ok(Value::Null)
        }
        // ------------------------------------------- os cargos (ADR 0064)
        //
        // Os nove do desktop (`apps/seele-app/src/cargos.rs`, de F), com as
        // mesmas respostas e recusas. O quadro, as suas e os apelidos são os do
        // `Room` DESTA ligação — uma instância do `.wasm` por sessão —, então a
        // sessão de origem é a que responde, e nada é guardado na página.
        "pedir_cargos" => {
            // **Só pergunta ao servidor enquanto não há quadro**, como o
            // desktop (`apps/seele-app/src/cargos.rs`, `pedir`). Depois do
            // primeiro, o servidor manda o novo sozinho a cada mudança, e a
            // casca sabe pelo `CargosChanged`. Perguntar a cada leitura era um
            // laço: a resposta andava a marca, o aviso fazia a camada reler, e a
            // releitura perguntava de novo (medido pelo G: 177 leituras em 13 s,
            // o aviso de ritmo do servidor por cima da tela).
            let tela = sessao
                .room
                .cargos
                .na_tela(&apelidos_conhecidos(&sessao.room));
            if tela.quadro.is_none() {
                saida.mensagens.push(ClientMessage::PedirCargos);
            }
            Ok(json!(tela))
        }
        "explicar_permissoes" => {
            let pessoa = PersonId(a.u64("pessoa")?);
            sessao
                .room
                .cargos
                .explicar_tudo(&apelidos_conhecidos(&sessao.room), pessoa)
                .map(|explicadas| json!(explicadas))
                .ok_or_else(|| json!("SemQuadro"))
        }
        "prever_cargo" => {
            let revisao = a.u64("revisao")?;
            let pedido = a.pedido_de_cargo("pedido")?;
            let eu = sessao.room.me.ok_or_else(|| json!("SemQuadro"))?;
            match sessao.room.cargos.prever(
                &apelidos_conhecidos(&sessao.room),
                eu,
                revisao,
                &pedido,
            ) {
                Some(Ok(previa)) => Ok(json!(previa)),
                Some(Err(motivo)) => Err(json!({ "CargoRecusado": { "motivo": motivo } })),
                None => Err(json!("SemQuadro")),
            }
        }
        "criar_cargo" | "editar_cargo" | "mover_cargo" | "apagar_cargo" | "atribuir_cargo"
        | "revogar_cargo" => {
            let revisao = a.u64("revisao")?;
            let pedido = pedido_de_cargo(&a)?;
            saida
                .mensagens
                .push(seele_proto::cargos::mensagem_do_pedido(revisao, pedido));
            Ok(Value::Null)
        }
        _ => Err(json!({ "ComandoDesconhecido": { "comando": comando } })),
    }
}

/// Os apelidos que esta sessão conhece: os membros do FORA DO AR e quem está
/// no roster — o `apelidos_conhecidos` da FFI.
fn apelidos_conhecidos(
    room: &seele_sessao::state::Room,
) -> std::collections::BTreeMap<PersonId, String> {
    let mut apelidos = room.membros.clone();
    for (id, pessoa) in &room.people {
        apelidos.insert(*id, pessoa.nickname.clone());
    }
    apelidos
}

/// O `PedidoDeCargo` de um dos seis verbos, dos argumentos do desktop
/// (`cargos::pedido`, em `apps/seele-app/src/cargos.rs`).
fn pedido_de_cargo(a: &Args<'_>) -> Result<PedidoDeCargo, Value> {
    let cargo = || a.u32("cargo").map(RoleId);
    let lista = |nome: &str| a.permissoes(nome);
    Ok(match a.comando {
        "criar_cargo" => PedidoDeCargo::Criar {
            nome: a.texto("nome")?,
            concede: lista("concede")?,
            restringe: lista("restringe")?,
        },
        "editar_cargo" => PedidoDeCargo::Editar {
            cargo: cargo()?,
            nome: a.texto("nome")?,
            concede: lista("concede")?,
            restringe: lista("restringe")?,
        },
        "mover_cargo" => PedidoDeCargo::Mover {
            cargo: cargo()?,
            posicao: a.u32("posicao")?,
        },
        "apagar_cargo" => PedidoDeCargo::Apagar { cargo: cargo()? },
        "atribuir_cargo" => PedidoDeCargo::Atribuir {
            pessoa: PersonId(a.u64("pessoa")?),
            cargo: cargo()?,
        },
        _ => PedidoDeCargo::Revogar {
            pessoa: PersonId(a.u64("pessoa")?),
            cargo: cargo()?,
        },
    })
}

/// **O corpo de um envio num servidor cego** (ADR 0076): `Ok(None)` num
/// servidor comum (vai o claro, como sempre); `Ok(Some(cifrado))` com o
/// `cifrado` que a página mandou, quando é um corpo cego; e a recusa
/// `"ServidorCego"` quando o servidor é (ou se espera que seja) cego e o corpo
/// não veio cifrado: **o claro nunca sai** para um servidor cego.
fn corpo_cego_ou_recusa(sessao: &Sessao, a: &Args<'_>) -> Result<Option<String>, Value> {
    if sessao.room.pode_mandar_em_claro() {
        return Ok(None);
    }
    match a.texto_opcional("cifrado")? {
        Some(cifrado) if seele_sessao::sala_cega::e_corpo_cego(&cifrado) => Ok(Some(cifrado)),
        _ => Err(json!("ServidorCego")),
    }
}

/// A mensagem com o corpo trocado pelo cifrado, quando há um.
/// Uma das quatro mensagens cegas do cliente, no JSON do `ClientMessage` que o
/// chaveiro escreve; `None` para qualquer outra. Lida à mão, e não por um
/// `serde_json::from_value::<ClientMessage>`, que traria ao `seele_web.wasm` o
/// `Deserialize` do enum inteiro (~110 KB medidos).
fn mensagem_cega(valor: &Value) -> Option<ClientMessage> {
    if valor.as_str() == Some("CegoPedirRemetente") {
        return Some(ClientMessage::CegoPedirRemetente);
    }
    let objeto = valor.as_object()?;
    if objeto.len() != 1 {
        return None;
    }
    let (nome, campos) = objeto.iter().next()?;
    let envelopes = || {
        serde_json::from_value::<Vec<seele_proto::cego::EnvelopeDaChave>>(
            campos.get("envelopes")?.clone(),
        )
        .ok()
    };
    match nome.as_str() {
        "CegoNovaEpoca" => Some(ClientMessage::CegoNovaEpoca {
            epoca: u32::try_from(campos.get("epoca")?.as_u64()?).ok()?,
            envelopes: envelopes()?,
        }),
        "CegoEntregar" => Some(ClientMessage::CegoEntregar {
            envelopes: envelopes()?,
        }),
        "CegoCriarConvite" => Some(ClientMessage::CegoCriarConvite {
            observacao: campos.get("observacao")?.as_str()?.to_owned(),
            entra_direto: campos.get("entra_direto")?.as_bool()?,
            envelope: serde_json::from_value(campos.get("envelope")?.clone()).ok()?,
        }),
        // A lista de quem tem a chave (o 17): os registros que a página
        // assinou. Só sai depois de o servidor mandar a lista.
        "CegoRegistrar" => Some(ClientMessage::CegoRegistrar {
            registros: serde_json::from_value(campos.get("registros")?.clone()).ok()?,
        }),
        _ => None,
    }
}

fn com_o_corpo(mut mensagem: ClientMessage, cifrado: Option<String>) -> ClientMessage {
    if let Some(cifrado) = cifrado {
        if let ClientMessage::SendMessage { body, .. } | ClientMessage::EditMessage { body, .. } =
            &mut mensagem
        {
            *body = cifrado;
        }
    }
    mensagem
}

/// O que o histórico sabe de um anexo: `{nome, tipo, tamanho}`, ou `null`.
fn descricao_do_anexo(room: &seele_sessao::state::Room, anexo: u64) -> Value {
    crate::previa::anexo_no_historico(room, anexo).map_or(
        Value::Null,
        |(nome, tipo, tamanho)| json!({ "nome": nome, "tipo": tipo, "tamanho": tamanho }),
    )
}

/// O corpo acima do teto do fio: o do desktop, do `seele_sessao::volta`.
use seele_sessao::volta::grande_demais;

/// O `check_server_icon` com os erros da FFI: o grande demais com o teto, e
/// todo o resto como «não é uma imagem».
fn conferir_o_icone(icone: Option<&[u8]>) -> Result<(), Value> {
    match check_server_icon(icone) {
        Ok(()) => Ok(()),
        Err(ControlError::FieldTooLong { limit, .. }) => {
            Err(json!({ "IconTooBig": { "limit_bytes": limit } }))
        }
        Err(_) => Err(json!("IconNotAPicture")),
    }
}

/// Os argumentos de um `invoke`, lidos como o Tauri os lê: o que falta ou vem
/// do tipo errado é recusado com a frase dele, e um `Option` ausente é `None`.
struct Args<'a> {
    comando: &'a str,
    args: &'a Value,
}

impl Args<'_> {
    fn campo(&self, nome: &str) -> Option<&Value> {
        self.args.get(nome).filter(|valor| !valor.is_null())
    }

    fn invalido(&self, nome: &str, esperado: &str) -> Value {
        json!(format!(
            "invalid args `{nome}` for command `{}`: esperava {esperado}",
            self.comando
        ))
    }

    fn u64(&self, nome: &str) -> Result<u64, Value> {
        self.campo(nome)
            .and_then(Value::as_u64)
            .ok_or_else(|| self.invalido(nome, "um inteiro sem sinal"))
    }

    fn u32(&self, nome: &str) -> Result<u32, Value> {
        u32::try_from(self.u64(nome)?).map_err(|_| self.invalido(nome, "um u32"))
    }

    fn u16(&self, nome: &str) -> Result<u16, Value> {
        u16::try_from(self.u64(nome)?).map_err(|_| self.invalido(nome, "um u16"))
    }

    fn u64_opcional(&self, nome: &str) -> Result<Option<u64>, Value> {
        self.campo(nome).map(|_| self.u64(nome)).transpose()
    }

    fn u32_opcional(&self, nome: &str) -> Result<Option<u32>, Value> {
        self.campo(nome).map(|_| self.u32(nome)).transpose()
    }

    fn i64_opcional(&self, nome: &str) -> Result<Option<i64>, Value> {
        self.campo(nome)
            .map(|valor| valor.as_i64().ok_or_else(|| self.invalido(nome, "um i64")))
            .transpose()
    }

    fn booleano(&self, nome: &str) -> Result<bool, Value> {
        self.campo(nome)
            .and_then(Value::as_bool)
            .ok_or_else(|| self.invalido(nome, "um booleano"))
    }

    /// A fonte de uma transmissão, pelo nome (`tela::nome_da_fonte`).
    fn fonte(&self, nome: &str) -> Result<seele_proto::screen::ScreenSource, Value> {
        self.campo(nome)
            .and_then(Value::as_str)
            .and_then(crate::tela::fonte_de)
            .ok_or_else(|| self.invalido(nome, "monitor, window ou camera"))
    }

    fn texto(&self, nome: &str) -> Result<String, Value> {
        self.campo(nome)
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| self.invalido(nome, "um texto"))
    }

    fn texto_opcional(&self, nome: &str) -> Result<Option<String>, Value> {
        self.campo(nome).map(|_| self.texto(nome)).transpose()
    }

    fn bytes(&self, nome: &str) -> Result<Vec<u8>, Value> {
        let lista = self
            .campo(nome)
            .and_then(Value::as_array)
            .ok_or_else(|| self.invalido(nome, "uma lista de bytes"))?;
        lista
            .iter()
            .map(|byte| {
                byte.as_u64()
                    .and_then(|byte| u8::try_from(byte).ok())
                    .ok_or_else(|| self.invalido(nome, "uma lista de bytes"))
            })
            .collect()
    }

    fn limites(&self, nome: &str) -> Result<seele_sessao::retrato::LimitesDeTela, Value> {
        self.campo(nome)
            .cloned()
            .and_then(|valor| serde_json::from_value(valor).ok())
            .ok_or_else(|| self.invalido(nome, "os limites da tela"))
    }

    fn bytes_opcional(&self, nome: &str) -> Result<Option<Vec<u8>>, Value> {
        self.campo(nome).map(|_| self.bytes(nome)).transpose()
    }

    fn pedido_de_cargo(&self, nome: &str) -> Result<PedidoDeCargo, Value> {
        self.campo(nome)
            .cloned()
            .and_then(|valor| serde_json::from_value(valor).ok())
            .ok_or_else(|| self.invalido(nome, "um PedidoDeCargo"))
    }

    /// As faixas de um `NuvemPublicar`: `[{"mid", "tipo"}]`, com o tipo pelo
    /// nome da variante de `TipoDeFaixa`.
    fn faixas(&self, nome: &str) -> Result<Vec<seele_proto::nuvem::FaixaPublicada>, Value> {
        self.campo(nome)
            .cloned()
            .and_then(|valor| serde_json::from_value(valor).ok())
            .ok_or_else(|| self.invalido(nome, "uma lista de {mid, tipo}"))
    }

    fn permissoes(&self, nome: &str) -> Result<Vec<Permissao>, Value> {
        self.campo(nome)
            .cloned()
            .and_then(|valor| serde_json::from_value(valor).ok())
            .ok_or_else(|| self.invalido(nome, "uma lista de Permissao"))
    }
}

/// Base64 padrão, com o preenchimento: o codificador do produto
/// (`seele_sessao::preview`), o mesmo alfabeto do `base64_de` da FFI.
#[must_use]
pub fn base64(bytes: &[u8]) -> String {
    let mut texto = String::with_capacity(bytes.len().div_ceil(3) * 4);
    seele_sessao::preview::encode_base64_publico(bytes, &mut texto);
    texto
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

    use super::*;
    use crate::ligacao::{Passo, Pedido};
    use seele_proto::control::MAX_BODY_LEN;
    use seele_proto::control::{decode, encode_em, ChannelInfo, Permission, ServerMessage};
    use seele_proto::ids::{MessageId, SessionId, Ssrc};
    use seele_proto::quadro::{enquadrar, Desenquadrador};
    use seele_proto::version::PROTOCOL_VERSION;

    const SEMENTE: u32 = 0xABCD;

    fn do_servidor(mensagem: &ServerMessage) -> Vec<u8> {
        enquadrar(&encode_em(PROTOCOL_VERSION, mensagem).unwrap()).unwrap()
    }

    /// Uma ligação já dentro da sessão, com o fio limpo.
    fn dentro() -> Ligacao {
        dentro_em(PROTOCOL_VERSION)
    }

    /// A mesma, com um servidor que carimba os quadros com `numero`: é o que
    /// a ligação grava como o protocolo negociado.
    fn dentro_em(numero: u8) -> Ligacao {
        let do_servidor =
            |mensagem: &ServerMessage| enquadrar(&encode_em(numero, mensagem).unwrap()).unwrap();
        let mut ligacao = Ligacao::abrir(Pedido {
            codigo: None,
            apelido: "marcela".into(),
            chave_publica: [5; 32],
            impressao: [7; 32],
            impressao_dtls: [8; 32],
            convite: None,
            aceito: None,
            material_e2ee: None,
        })
        .unwrap();
        let _ = ligacao.chegou(&do_servidor(&ServerMessage::Challenge {
            nonce: vec![3; 32],
        }));
        let _ = ligacao.assinado(&[9; 64]);
        let passos = ligacao.chegou(&do_servidor(&ServerMessage::Session {
            id: SessionId(41),
            person: PersonId(7),
            ssrc: Ssrc(700),
            server: "Casa".into(),
            voice_rooms: Vec::new(),
            channels: vec![ChannelInfo {
                id: ChannelId(1),
                name: "geral".into(),
            }],
            roles: Vec::new(),
            permissions: vec![Permission::Speak],
        }));
        assert_eq!(passos, vec![Passo::Entrou]);
        let _ = ligacao.para_o_fio();
        ligacao
    }

    fn escritos(ligacao: &mut Ligacao) -> Vec<ClientMessage> {
        let mut leitor = Desenquadrador::default();
        leitor.empurrar(&ligacao.para_o_fio());
        let mut quadros = Vec::new();
        while let Some(quadro) = leitor.proximo().unwrap() {
            quadros.push(decode::<ClientMessage>(&quadro).unwrap());
        }
        quadros
    }

    fn atender(ligacao: &mut Ligacao, chaves: &mut DaPagina, comando: &str, args: Value) -> Feito {
        ligacao
            .atender(comando, &args, chaves, 1_790_000_000)
            .expect("um comando da sessão")
            .expect("atendido")
    }

    /// **A ação declarada de MOD sai como `AcaoDeMod`** (API 7, capacidade
    /// `acoes`), e o pedido sem `acao` — ou com `acao: null` — continua o
    /// `ModRequest` de sempre. O navegador não decide nada: quem autoriza é o
    /// servidor.
    #[test]
    fn o_mod_request_com_acao_sai_como_acao_de_mod_e_sem_ela_como_mod_request() {
        let mut ligacao = dentro();
        let mut chaves = DaPagina::nova(SEMENTE);
        let _ = atender(
            &mut ligacao,
            &mut chaves,
            "mod_request",
            json!({ "request": 9, "id": "seele/mesa", "channel": 0, "acao": "fechar-mesa", "payload": "{}" }),
        );
        assert_eq!(
            escritos(&mut ligacao),
            vec![ClientMessage::AcaoDeMod {
                request: 9,
                id: "seele/mesa".into(),
                channel: ChannelId(0),
                acao: "fechar-mesa".into(),
                payload: "{}".into(),
            }]
        );
        for sem_acao in [
            json!({ "request": 10, "id": "seele/mesa", "channel": 1, "payload": "{}" }),
            json!({ "request": 10, "id": "seele/mesa", "channel": 1, "acao": null, "payload": "{}" }),
        ] {
            let _ = atender(&mut ligacao, &mut chaves, "mod_request", sem_acao);
            assert_eq!(
                escritos(&mut ligacao),
                vec![ClientMessage::ModRequest {
                    request: 10,
                    id: "seele/mesa".into(),
                    channel: ChannelId(1),
                    payload: "{}".into(),
                }]
            );
        }
    }

    /// O quadro em que a 7 (quem esta ligação é) tem a Gestão, com `ManageRoles`.
    fn quadro_de_cargos(revisao: u64) -> seele_proto::cargos::QuadroDeCargos {
        use seele_proto::cargos::{Atribuicao, Cargo, Permissao, NOME_DO_TODOS, TODOS};
        seele_proto::cargos::QuadroDeCargos {
            cargos: vec![
                Cargo {
                    id: RoleId(1),
                    nome: "Gestão".into(),
                    posicao: 1,
                    concede: vec![Permissao::Produto(Permission::ManageRoles)],
                    restringe: vec![],
                },
                Cargo {
                    id: TODOS,
                    nome: NOME_DO_TODOS.into(),
                    posicao: 0,
                    concede: vec![],
                    restringe: vec![],
                },
            ],
            atribuicoes: vec![Atribuicao {
                pessoa: PersonId(7),
                cargos: vec![RoleId(1)],
            }],
            proprietario: None,
            de_mods: vec![],
            revisao,
            dono_declarado: false,
        }
    }

    #[test]
    fn os_nove_comandos_de_cargos_atendem_pelo_room_desta_ligacao() {
        let mut ligacao = dentro();
        let mut chaves = DaPagina::nova(SEMENTE);
        // Antes do quadro: a explicação e a prévia dizem `SemQuadro`, como o desktop.
        assert_eq!(
            ligacao.atender(
                "explicar_permissoes",
                &json!({ "pessoa": 8 }),
                &mut chaves,
                0
            ),
            Some(Err(json!("SemQuadro")))
        );
        let antes = atender(&mut ligacao, &mut chaves, "pedir_cargos", json!({}));
        assert_eq!(antes.resposta["quadro"], Value::Null);
        assert_eq!(escritos(&mut ligacao), vec![ClientMessage::PedirCargos]);

        // O quadro chega pelo fio e é dobrado no `Room` desta ligação.
        let passos = ligacao.chegou(&do_servidor(&ServerMessage::QuadroDeCargos(
            quadro_de_cargos(12),
        )));
        // O aviso da mudança (o `Event::CargosChanged` da FFI), com a marca que
        // o retrato passa a ter no `cargos_revision`.
        let marca = ligacao
            .sessao_mut()
            .map(|sessao| sessao.retrato().cargos_revision)
            .expect("dentro da sessão");
        assert!(marca >= 1, "a marca dos cargos não andou");
        let eventos: Vec<Value> = passos
            .iter()
            .filter_map(|passo| match passo {
                Passo::Chegou { eventos, .. } => Some(eventos.clone()),
                _ => None,
            })
            .flatten()
            .collect();
        assert_eq!(
            eventos,
            vec![json!({ "CargosChanged": { "marca": marca } })],
            "o quadro de cargos não avisou a casca"
        );
        let tela = atender(&mut ligacao, &mut chaves, "pedir_cargos", json!({}));
        assert_eq!(tela.resposta["quadro"]["revisao"], 12);
        assert_eq!(tela.resposta["quadro"]["cargos"][0]["nome"], "Gestão");
        // Com o quadro na sessão, a leitura NÃO vai ao servidor (o laço do G):
        // o novo chega sozinho, avisado pelo `CargosChanged`.
        assert!(
            escritos(&mut ligacao).is_empty(),
            "com o quadro já na sessão, o pedir_cargos perguntou ao servidor de novo"
        );
        let _ = atender(&mut ligacao, &mut chaves, "pedir_cargos", json!({}));
        assert!(
            escritos(&mut ligacao).is_empty(),
            "a segunda leitura também perguntou"
        );

        let explicadas = atender(
            &mut ligacao,
            &mut chaves,
            "explicar_permissoes",
            json!({ "pessoa": 8 }),
        );
        assert_eq!(
            explicadas.resposta.as_array().map(Vec::len),
            Some(seele_proto::cargos::PERMISSOES_DO_PRODUTO.len())
        );

        // A prévia: a recusa que o servidor daria, na forma do desktop.
        assert_eq!(
            ligacao.atender(
                "prever_cargo",
                &json!({ "revisao": 12, "pedido": { "Atribuir": { "pessoa": 7, "cargo": 1 } } }),
                &mut chaves,
                0
            ),
            Some(Err(
                json!({ "CargoRecusado": { "motivo": "CargoAcimaDeVoce" } })
            ))
        );
        assert_eq!(
            ligacao.atender(
                "prever_cargo",
                &json!({ "revisao": 11, "pedido": { "Apagar": { "cargo": 1 } } }),
                &mut chaves,
                0
            ),
            Some(Err(
                json!({ "CargoRecusado": { "motivo": { "RevisaoVelha": { "atual": 12 } } } })
            ))
        );
        assert!(escritos(&mut ligacao).is_empty(), "a prévia não vai ao fio");

        // Os seis verbos saem com a revisão vista; quem decide é o servidor.
        for (comando, args) in [
            (
                "criar_cargo",
                json!({ "revisao": 12, "nome": "Mod", "concede": [{ "Produto": "Kick" }], "restringe": [] }),
            ),
            (
                "editar_cargo",
                json!({ "revisao": 12, "cargo": 1, "nome": "G", "concede": [], "restringe": [{ "Produto": "Ban" }] }),
            ),
            (
                "mover_cargo",
                json!({ "revisao": 12, "cargo": 1, "posicao": 2 }),
            ),
            ("apagar_cargo", json!({ "revisao": 12, "cargo": 1 })),
            (
                "atribuir_cargo",
                json!({ "revisao": 12, "pessoa": 8, "cargo": 1 }),
            ),
            (
                "revogar_cargo",
                json!({ "revisao": 12, "pessoa": 8, "cargo": 1 }),
            ),
        ] {
            let feito = atender(&mut ligacao, &mut chaves, comando, args);
            assert_eq!(feito.resposta, Value::Null, "{comando}");
            assert_eq!(feito.nao_saiu, None, "{comando}");
            assert_eq!(escritos(&mut ligacao).len(), 1, "{comando}");
        }
        let _ = atender(
            &mut ligacao,
            &mut chaves,
            "atribuir_cargo",
            json!({ "revisao": 12, "pessoa": 8, "cargo": 1 }),
        );
        assert_eq!(
            escritos(&mut ligacao),
            vec![ClientMessage::AtribuirCargo {
                revisao: 12,
                pessoa: PersonId(8),
                cargo: RoleId(1)
            }]
        );
        // O argumento torto é recusado com a frase do Tauri, e nada sai.
        let torto = ligacao.atender(
            "mover_cargo",
            &json!({ "revisao": 12, "cargo": 1 }),
            &mut chaves,
            0,
        );
        assert!(matches!(torto, Some(Err(Value::String(_)))), "{torto:?}");
        assert!(escritos(&mut ligacao).is_empty());
    }

    #[test]
    fn sem_sessao_e_not_connected_e_o_que_nao_e_da_sessao_nao_e_atendido() {
        let mut ligacao = Ligacao::abrir(Pedido {
            codigo: None,
            apelido: "a".into(),
            chave_publica: [5; 32],
            impressao: [7; 32],
            impressao_dtls: [8; 32],
            convite: None,
            aceito: None,
            material_e2ee: None,
        })
        .unwrap();
        let mut chaves = DaPagina::nova(SEMENTE);
        assert_eq!(
            ligacao.atender("messages", &json!({}), &mut chaves, 0),
            Some(Err(json!("NotConnected")))
        );
        assert_eq!(
            ligacao.atender("snapshot", &json!({}), &mut chaves, 0),
            None
        );
    }

    #[test]
    fn abrir_o_canal_pede_a_entrada_e_o_historico_e_avisa_a_conversa() {
        let mut ligacao = dentro();
        let mut chaves = DaPagina::nova(SEMENTE);
        let feito = atender(
            &mut ligacao,
            &mut chaves,
            "open_channel",
            json!({ "channel": 1 }),
        );
        assert_eq!(feito.resposta, Value::Null);
        // A conversa trocou, e as não lidas do canal que abriu zeraram.
        assert_eq!(
            feito.eventos,
            vec![json!("MessagesChanged"), json!("ChannelsChanged")]
        );
        // O pedido, e logo atrás a cerca da página: é o `Pong` dela que diz à
        // sessão onde o histórico acaba (`Room::esperar_historico`).
        assert_eq!(
            escritos(&mut ligacao),
            vec![
                ClientMessage::JoinChannel {
                    channel: ChannelId(1)
                },
                ClientMessage::FetchHistory {
                    channel: ChannelId(1),
                    cursor: None,
                    limit: 50
                },
                ClientMessage::Ping {
                    timestamp: seele_sessao::volta::carimbo_do_historico(ChannelId(1))
                },
            ]
        );
        let sessao = ligacao.sessao().unwrap();
        assert_eq!(sessao.room().current_channel, Some(ChannelId(1)));
        assert_eq!(sessao.contados().messages_revision, 1);
    }

    #[test]
    fn a_mensagem_sai_aparada_com_a_chave_da_pagina_e_fica_pendente() {
        let mut ligacao = dentro();
        let mut chaves = DaPagina::nova(SEMENTE);
        let _ = atender(
            &mut ligacao,
            &mut chaves,
            "open_channel",
            json!({ "channel": 1 }),
        );
        let _ = escritos(&mut ligacao);

        let vazia = atender(
            &mut ligacao,
            &mut chaves,
            "send_message",
            json!({ "channel": 1, "body": "  \n " }),
        );
        assert_eq!(vazia.resposta, json!(""));
        assert!(vazia.eventos.is_empty() && escritos(&mut ligacao).is_empty());

        let feito = atender(
            &mut ligacao,
            &mut chaves,
            "send_message",
            json!({ "channel": 1, "body": "  oi  " }),
        );
        let chave = (u64::from(SEMENTE) << 32) | 1;
        assert_eq!(feito.resposta, json!(chave.to_string()));
        assert_eq!(feito.eventos, vec![json!("MessagesChanged")]);
        assert_eq!(
            escritos(&mut ligacao),
            vec![ClientMessage::SendMessage {
                channel: ChannelId(1),
                body: "oi".into(),
                replies_to: None,
                client_message_id: ClientMessageId(chave),
            }]
        );
        let conversa = atender(&mut ligacao, &mut chaves, "messages", json!({})).resposta;
        assert_eq!(conversa[0]["estado"], "Enviando");
        assert_eq!(conversa[0]["client_message_id"], chave.to_string());
        assert_eq!(conversa[0]["author_nickname"], "marcela");

        // A segunda leva a chave seguinte.
        let segunda = atender(
            &mut ligacao,
            &mut chaves,
            "send_message",
            json!({ "channel": 1, "body": "e aí" }),
        );
        assert_eq!(segunda.resposta, json!((chave + 1).to_string()));
    }

    #[test]
    fn a_mensagem_grande_demais_fica_recusada_e_nao_sai() {
        let mut ligacao = dentro();
        let mut chaves = DaPagina::nova(SEMENTE);
        let _ = atender(
            &mut ligacao,
            &mut chaves,
            "open_channel",
            json!({ "channel": 1 }),
        );
        let _ = escritos(&mut ligacao);
        let corpo = "x".repeat(MAX_BODY_LEN + 1);
        let feito = atender(
            &mut ligacao,
            &mut chaves,
            "send_message",
            json!({ "channel": 1, "body": corpo }),
        );
        assert_eq!(
            feito.eventos,
            vec![json!("MessagesChanged"), json!("MessagesChanged")]
        );
        assert!(escritos(&mut ligacao).is_empty());
        let conversa = atender(&mut ligacao, &mut chaves, "messages", json!({})).resposta;
        assert_eq!(
            conversa[0]["estado"],
            json!({ "Recusada": { "TooLong": { "limit": 4096 } } })
        );

        // Reenviar a grande de novo a recusa, e não a manda.
        let chave = feito.resposta.as_str().unwrap().to_owned();
        let de_novo = atender(
            &mut ligacao,
            &mut chaves,
            "reenviar_mensagem",
            json!({ "clientMessageId": chave }),
        );
        assert_eq!(de_novo.resposta, json!(true));
        assert!(escritos(&mut ligacao).is_empty());

        // Descartar devolve o corpo, e só avisa quando havia o que descartar.
        let descartada = atender(
            &mut ligacao,
            &mut chaves,
            "descartar_mensagem",
            json!({ "clientMessageId": chave }),
        );
        assert_eq!(descartada.resposta, json!(corpo));
        assert_eq!(descartada.eventos, vec![json!("MessagesChanged")]);
        let outra_vez = atender(
            &mut ligacao,
            &mut chaves,
            "descartar_mensagem",
            json!({ "clientMessageId": chave }),
        );
        assert_eq!(outra_vez.resposta, Value::Null);
        assert!(outra_vez.eventos.is_empty());
        let torta = atender(
            &mut ligacao,
            &mut chaves,
            "reenviar_mensagem",
            json!({ "clientMessageId": "x" }),
        );
        assert_eq!(torta.resposta, json!(false));
    }

    #[test]
    fn reenviar_manda_de_novo_com_a_mesma_chave() {
        let mut ligacao = dentro();
        let mut chaves = DaPagina::nova(SEMENTE);
        let _ = atender(
            &mut ligacao,
            &mut chaves,
            "open_channel",
            json!({ "channel": 1 }),
        );
        let chave = atender(
            &mut ligacao,
            &mut chaves,
            "send_message",
            json!({ "channel": 1, "body": "oi" }),
        )
        .resposta;
        let _ = escritos(&mut ligacao);
        let feito = atender(
            &mut ligacao,
            &mut chaves,
            "reenviar_mensagem",
            json!({ "clientMessageId": chave }),
        );
        assert_eq!(feito.resposta, json!(true));
        let [ClientMessage::SendMessage {
            client_message_id, ..
        }] = escritos(&mut ligacao)[..]
        else {
            panic!("não saiu um SendMessage");
        };
        assert_eq!(client_message_id.get().to_string(), chave.as_str().unwrap());
    }

    #[test]
    fn a_entrada_na_sala_leva_o_ping_marcado_e_a_senha_longa_e_recusada_aqui() {
        let mut ligacao = dentro();
        let mut chaves = DaPagina::nova(SEMENTE);
        let feito = atender(
            &mut ligacao,
            &mut chaves,
            "enter_voice_room",
            json!({ "voiceRoom": 2, "senha": null }),
        );
        assert_eq!(feito.eventos, vec![json!("RosterChanged")]);
        assert_eq!(
            escritos(&mut ligacao),
            vec![
                ClientMessage::EnterVoiceRoom {
                    voice_room: VoiceRoomId(2),
                    password: None
                },
                ClientMessage::Ping {
                    timestamp: carimbo_da_entrada(1)
                },
            ]
        );
        let _ = atender(
            &mut ligacao,
            &mut chaves,
            "enter_voice_room",
            json!({ "voiceRoom": 3 }),
        );
        assert_eq!(
            escritos(&mut ligacao)[1],
            ClientMessage::Ping {
                timestamp: carimbo_da_entrada(2)
            }
        );

        let longa = atender(
            &mut ligacao,
            &mut chaves,
            "enter_voice_room",
            json!({ "voiceRoom": 4, "senha": "x".repeat(MAX_NICKNAME_LEN + 1) }),
        );
        assert!(escritos(&mut ligacao).is_empty());
        assert_eq!(
            longa.eventos,
            vec![json!({ "NoticeRaised": { "notice": {
                "severity": "Warning", "reason": "VoiceRoomEntryRefused", "operator_text": null
            } } })]
        );
    }

    #[test]
    fn assistir_segue_os_tres_estados_da_ffi() {
        let mut ligacao = dentro();
        let mut chaves = DaPagina::nova(SEMENTE);
        // Ninguém escolheu: não querer a 3 vira «nenhuma», e avisa.
        let feito = atender(
            &mut ligacao,
            &mut chaves,
            "assistir",
            json!({ "tela": 3, "quero": false }),
        );
        assert_eq!(feito.eventos, vec![json!("ScreenChanged")]);
        assert_eq!(
            escritos(&mut ligacao),
            vec![ClientMessage::UnwatchScreen {
                screen: ScreenId(3)
            }]
        );
        // Querer a 3, e depois não querer a 4: a escolha fica na 3, sem aviso.
        let _ = atender(
            &mut ligacao,
            &mut chaves,
            "assistir",
            json!({ "tela": 3, "quero": true }),
        );
        let outra = atender(
            &mut ligacao,
            &mut chaves,
            "assistir",
            json!({ "tela": 4, "quero": false }),
        );
        assert!(outra.eventos.is_empty());
        assert_eq!(
            ligacao.sessao().unwrap().escolha,
            EscolhaDeTela::Esta(ScreenId(3))
        );
    }

    #[test]
    fn nomes_em_branco_nao_saem_e_os_compridos_saem_ditos() {
        let mut ligacao = dentro();
        let mut chaves = DaPagina::nova(SEMENTE);
        for (comando, args) in [
            ("criar_linha", json!({ "name": "  " })),
            ("renomear_linha", json!({ "channel": 1, "name": "" })),
            ("renomear_server", json!({ "name": " " })),
            (
                "criar_voice_room",
                json!({ "name": "\t", "limit": 4, "channel": null }),
            ),
            ("renomear_voice_room", json!({ "voiceRoom": 2, "name": "" })),
            ("escolher_apelido", json!({ "apelido": "   " })),
        ] {
            let feito = atender(&mut ligacao, &mut chaves, comando, args);
            assert_eq!(feito.resposta, Value::Null, "{comando}");
            assert!(feito.nao_saiu.is_none(), "{comando}");
            assert!(
                escritos(&mut ligacao).is_empty(),
                "{comando} saiu em branco"
            );
        }
        let comprido = atender(
            &mut ligacao,
            &mut chaves,
            "criar_linha",
            json!({ "name": "x".repeat(49) }),
        );
        assert_eq!(comprido.resposta, Value::Null);
        assert!(comprido
            .nao_saiu
            .is_some_and(|motivo| motivo.contains("CreateChannel")));
        assert!(escritos(&mut ligacao).is_empty());
        let bom = atender(
            &mut ligacao,
            &mut chaves,
            "criar_linha",
            json!({ "name": "x".repeat(48) }),
        );
        assert!(bom.nao_saiu.is_none());
        assert_eq!(escritos(&mut ligacao).len(), 1);
    }

    /// **O banner do servidor só existe num servidor 18**: lá, `fala_o_banner`
    /// diz que sim e tirar escreve o `RemoveServerBanner`; num servidor 17,
    /// `fala_o_banner` diz que não, e tirar volta o `ServidorAntigo` do
    /// desktop sem escrever nada.
    #[test]
    fn o_banner_so_e_oferecido_e_tirado_num_servidor_18() {
        let mut chaves = DaPagina::nova(SEMENTE);
        let mut nova = dentro_em(18);
        assert_eq!(
            atender(&mut nova, &mut chaves, "fala_o_banner", json!({})).resposta,
            json!(true)
        );
        let _ = atender(
            &mut nova,
            &mut chaves,
            "tirar_banner_do_servidor",
            json!({}),
        );
        assert_eq!(escritos(&mut nova), vec![ClientMessage::RemoveServerBanner]);

        let mut antiga = dentro_em(17);
        assert_eq!(
            atender(&mut antiga, &mut chaves, "fala_o_banner", json!({})).resposta,
            json!(false)
        );
        let recusa = antiga
            .atender("tirar_banner_do_servidor", &json!({}), &mut chaves, 0)
            .unwrap()
            .unwrap_err();
        assert_eq!(
            recusa,
            json!({ "ServidorAntigo": { "negociado": 17, "exige": 18 } })
        );
        assert!(escritos(&mut antiga).is_empty());
    }

    #[test]
    fn os_erros_sao_os_do_desktop() {
        let mut ligacao = dentro();
        let mut chaves = DaPagina::nova(SEMENTE);
        let erro = |ligacao: &mut Ligacao, chaves: &mut DaPagina, comando: &str, args: Value| {
            ligacao
                .atender(comando, &args, chaves, 0)
                .unwrap()
                .unwrap_err()
        };
        assert_eq!(
            erro(
                &mut ligacao,
                &mut chaves,
                "remover_mensagem",
                json!({ "message": 0 })
            ),
            json!("UnknownMessage")
        );
        assert_eq!(
            erro(
                &mut ligacao,
                &mut chaves,
                "aplicar_icone_do_server",
                json!({ "icone": [1, 2, 3] })
            ),
            json!("IconNotAPicture")
        );
        assert_eq!(
            erro(
                &mut ligacao,
                &mut chaves,
                "aplicar_icone_do_server",
                json!({ "icone": vec![0; 8193] })
            ),
            json!({ "IconTooBig": { "limit_bytes": 8192 } })
        );
        assert!(erro(&mut ligacao, &mut chaves, "open_channel", json!({}))
            .as_str()
            .is_some_and(|frase| frase.contains("invalid args `channel`")));
        assert!(escritos(&mut ligacao).is_empty());
        // Tirar o ícone sempre passa.
        let _ = atender(
            &mut ligacao,
            &mut chaves,
            "tirar_icone_do_server",
            json!({}),
        );
        assert_eq!(
            escritos(&mut ligacao),
            vec![ClientMessage::SetServerIcon { icon: None }]
        );
    }

    #[test]
    fn a_busca_e_a_do_desktop_e_o_cursor_atravessa_a_reconstrucao() {
        let mut ligacao = dentro();
        let mut chaves = DaPagina::nova(SEMENTE);
        // Sem busca, andar e limpar respondem sem sessão, como no desktop.
        assert_eq!(
            atender_sem_ligacao(&mut chaves, "busca_andar", json!({ "adiante": true })),
            Ok(estado_vazio())
        );
        assert_eq!(
            atender_sem_ligacao(&mut chaves, "buscar", json!({ "termo": "x" })),
            Err(json!("NotConnected"))
        );
        let _ = atender(
            &mut ligacao,
            &mut chaves,
            "open_channel",
            json!({ "channel": 1 }),
        );
        for corpo in ["sync caiu", "o Sync voltou", "e o SYNC nem caiu"] {
            let _ = atender(
                &mut ligacao,
                &mut chaves,
                "send_message",
                json!({ "channel": 1, "body": corpo }),
            );
        }
        let achou = atender(
            &mut ligacao,
            &mut chaves,
            "buscar",
            json!({ "termo": "sync" }),
        )
        .resposta;
        assert_eq!(achou["total"], 3);
        assert_eq!(achou["posicao"], 1);
        assert_eq!(
            achou["atual"],
            json!({ "message": 0, "start": 0, "end": 4 })
        );
        let andou =
            atender_sem_ligacao(&mut chaves, "busca_andar", json!({ "adiante": true })).unwrap();
        assert_eq!(andou["posicao"], 2);
        // Uma mensagem nova e a busca de novo: o cursor fica na segunda.
        let _ = atender(
            &mut ligacao,
            &mut chaves,
            "send_message",
            json!({ "channel": 1, "body": "sync" }),
        );
        let refeita = atender(
            &mut ligacao,
            &mut chaves,
            "buscar",
            json!({ "termo": "sync" }),
        )
        .resposta;
        assert_eq!(
            (refeita["posicao"].clone(), refeita["total"].clone()),
            (json!(2), json!(4))
        );
        // E dá a volta pela ponta de trás.
        let _ = atender_sem_ligacao(&mut chaves, "busca_limpar", json!({}));
        let _ = atender(
            &mut ligacao,
            &mut chaves,
            "buscar",
            json!({ "termo": "sync" }),
        );
        let volta =
            atender_sem_ligacao(&mut chaves, "busca_andar", json!({ "adiante": false })).unwrap();
        assert_eq!(volta["posicao"], 4);
    }

    #[test]
    fn o_volume_segue_o_apelido_e_a_ordem_dos_erros_e_a_do_desktop() {
        let mut ligacao = dentro();
        let mut pagina = DaPagina::nova(SEMENTE);
        let _ = ligacao.chegou(&do_servidor(&ServerMessage::PersonPresent {
            profile: seele_proto::control::PersonProfile {
                id: PersonId(8),
                nickname: "Ana".into(),
                roles: Vec::new(),
                material_e2ee: None,
            },
            ssrc: Ssrc(800),
        }));
        let erro = |ligacao: &mut Ligacao, pagina: &mut DaPagina, args: Value| {
            ligacao
                .atender("set_volume", &args, pagina, 0)
                .unwrap()
                .err()
        };
        assert_eq!(
            erro(
                &mut ligacao,
                &mut pagina,
                json!({ "nickname": "bia", "percent": 50, "comAudio": false })
            ),
            Some(json!("UnknownPerson"))
        );
        assert_eq!(
            erro(
                &mut ligacao,
                &mut pagina,
                json!({ "nickname": "ana", "percent": 50, "comAudio": false })
            ),
            Some(json!("NoAudioDevice"))
        );
        assert_eq!(
            erro(
                &mut ligacao,
                &mut pagina,
                json!({ "nickname": "ana", "percent": 900, "comAudio": true })
            ),
            None
        );
        assert_eq!(ligacao.sessao().unwrap().ganhos(), vec![(800, 4.0)]);
        // Outra caixa, o mesmo nome: substitui.
        let _ = erro(
            &mut ligacao,
            &mut pagina,
            json!({ "nickname": "ANA", "percent": 50, "comAudio": true }),
        );
        assert_eq!(
            atender(&mut ligacao, &mut pagina, "volumes_locais", json!({})).resposta,
            json!({ "ANA": 50 })
        );
        // Trocou de nome: o volume vai junto. Voltou com outra SSRC: o ganho também.
        let _ = ligacao.chegou(&do_servidor(&ServerMessage::PersonRenamed {
            person: PersonId(8),
            nickname: "aninha".into(),
        }));
        assert_eq!(
            atender(&mut ligacao, &mut pagina, "volumes_locais", json!({})).resposta,
            json!({ "aninha": 50 })
        );
        let _ = ligacao.chegou(&do_servidor(&ServerMessage::PersonPresent {
            profile: seele_proto::control::PersonProfile {
                id: PersonId(8),
                nickname: "aninha".into(),
                roles: Vec::new(),
                material_e2ee: None,
            },
            ssrc: Ssrc(801),
        }));
        assert_eq!(ligacao.sessao().unwrap().ganhos(), vec![(801, 0.5)]);
    }

    fn atender_sem_ligacao(
        pagina: &mut DaPagina,
        comando: &str,
        args: Value,
    ) -> Result<Value, Value> {
        super::atender(None, comando, &args, pagina, 0)
            .expect("um comando da sessão")
            .map(|feito| feito.resposta)
    }

    #[test]
    fn o_anexo_tem_destino_pelas_regras_do_nome_e_o_cabecalho_volta_lido() {
        use seele_proto::attachment::AttachmentHeader;
        use seele_proto::control::{AttachmentInfo, AttachmentState};
        use seele_proto::ids::{AttachmentId, MessageId};
        let mut ligacao = dentro();
        let mut pagina = DaPagina::nova(SEMENTE);
        for (id, nome) in [
            (1_u64, "foto.png"),
            (2, "../.zshrc"),
            (3, "foto\u{202E}gnp.exe"),
        ] {
            let _ = ligacao.chegou(&do_servidor(&ServerMessage::MessageReceived {
                channel: ChannelId(1),
                id: MessageId(100 + id),
                author: PersonId(8),
                at_seconds: 1,
                author_nickname: "ana".into(),
                body: String::new(),
                replies_to: None,
                client_message_id: None,
                attachment: Some(AttachmentInfo {
                    id: AttachmentId(id),
                    file_name: nome.into(),
                    declared_type: "image/png".into(),
                    byte_size: 10,
                    state: AttachmentState::Available,
                }),
            }));
        }
        let destino = |ligacao: &mut Ligacao, pagina: &mut DaPagina, anexo: u64| {
            ligacao
                .atender(
                    "destino_do_anexo",
                    &json!({ "anexo": anexo, "pasta": "Downloads" }),
                    pagina,
                    0,
                )
                .unwrap()
                .map(|feito| feito.resposta)
        };
        assert_eq!(
            destino(&mut ligacao, &mut pagina, 1),
            Ok(json!({ "folder": "Downloads", "file_name": "foto.png", "beside": "foto (2).png" }))
        );
        assert_eq!(
            destino(&mut ligacao, &mut pagina, 2).unwrap_err()["reason"],
            "NomeRecusado"
        );
        let invisivel = destino(&mut ligacao, &mut pagina, 3).unwrap_err();
        assert_eq!(invisivel["reason"], "NomeRecusado");
        assert!(
            !invisivel["claimed"].as_str().unwrap().contains('\u{202E}'),
            "{invisivel}"
        );
        assert_eq!(
            destino(&mut ligacao, &mut pagina, 9),
            Err(json!({ "reason": "AnexoDesconhecido", "claimed": "", "folder": "Downloads" }))
        );

        let feito = atender(
            &mut ligacao,
            &mut pagina,
            "cabecalho_do_anexo",
            json!({ "channel": 1, "body": " oi ", "nome": "a.txt", "tipo": "text/plain", "tamanho": 3, "hash": "ab".repeat(32) }),
        );
        let bytes: Vec<u8> = feito.resposta["cabecalho"]
            .as_array()
            .unwrap()
            .iter()
            .map(|byte| u8::try_from(byte.as_u64().unwrap()).unwrap())
            .collect();
        assert_eq!(bytes[0], seele_proto::stream::StreamType::Attachment.byte());
        let mut leitor = Desenquadrador::default();
        leitor.empurrar(&bytes[1..]);
        let lido: AttachmentHeader = decode(&leitor.proximo().unwrap().unwrap()).unwrap();
        assert_eq!(
            lido.client_message_id.get(),
            feito.resposta["id"].as_u64().unwrap()
        );
        assert_eq!(
            (lido.body.as_str(), lido.declared_len, lido.content_hash),
            (" oi ", 3, [0xab; 32])
        );
        // Um anexo vazio não sai: a recusa vem com o número, como a queda do desktop.
        let vazio = atender(
            &mut ligacao,
            &mut pagina,
            "cabecalho_do_anexo",
            json!({ "channel": 1, "body": "", "nome": "a.txt", "tipo": "text/plain", "tamanho": 0, "hash": "ab".repeat(32) }),
        );
        assert!(vazio.resposta["recusa"].is_string() && vazio.resposta["id"].is_u64());
    }

    /// **O cabeçalho do anexo sai no número negociado**: um servidor 1.2
    /// negocia o 13, e o cabeçalho carimbado com o número desta build fazia
    /// o anexo «cair» logo depois de subir inteiro (medido com a página 2.0
    /// contra o servidor de bancada da 1.2.0).
    #[test]
    fn o_cabecalho_do_anexo_sai_no_numero_negociado() {
        for negociado in [13, PROTOCOL_VERSION] {
            let mut ligacao = dentro_em(negociado);
            let mut pagina = DaPagina::nova(SEMENTE);
            let feito = atender(
                &mut ligacao,
                &mut pagina,
                "cabecalho_do_anexo",
                json!({ "channel": 1, "body": "", "nome": "a.png", "tipo": "image/png", "tamanho": 4, "hash": "ab".repeat(32) }),
            );
            let bytes: Vec<u8> = feito.resposta["cabecalho"]
                .as_array()
                .unwrap()
                .iter()
                .map(|byte| u8::try_from(byte.as_u64().unwrap()).unwrap())
                .collect();
            let mut leitor = Desenquadrador::default();
            leitor.empurrar(&bytes[1..]);
            let quadro = leitor.proximo().unwrap().unwrap();
            assert_eq!(
                quadro[0], negociado,
                "o cabeçalho saiu carimbado com {}, numa sessão que negociou {negociado}",
                quadro[0]
            );
        }
    }

    #[test]
    fn as_regras_da_previa_de_link_respondem_sem_sessao() {
        let mut pagina = DaPagina::nova(SEMENTE);
        for (host, vale) in [
            ("tenor.com", true),
            ("127.0.0.1", false),
            ("[::ffff:192.168.0.1]", false),
            ("roteador.local", false),
            ("10.0.0.8", false),
        ] {
            assert_eq!(
                atender_sem_ligacao(&mut pagina, "destino_de_previa", json!({ "host": host })),
                Ok(json!(vale)),
                "{host}"
            );
        }
        assert_eq!(
            atender_sem_ligacao(
                &mut pagina,
                "midia_da_pagina",
                json!({ "html": r#"<META property="og:image" content="https://media.tenor.com/a.gif?x=1&amp;y=2">"# })
            ),
            Ok(json!("https://media.tenor.com/a.gif?x=1&y=2"))
        );
    }

    /// A volta pelo aperto inteiro: o `Hello` sem convite, o desafio assinado e
    /// a `Session` nova.
    fn voltar(
        ligacao: &mut Ligacao,
        escolhas: crate::sessao::Escolhas,
    ) -> Vec<crate::ligacao::Passo> {
        let pedido = crate::ligacao::Pedido {
            codigo: None,
            apelido: "marcela".into(),
            chave_publica: [5; 32],
            impressao: [7; 32],
            impressao_dtls: [8; 32],
            convite: None,
            aceito: None,
            material_e2ee: None,
        };
        ligacao.retomar(pedido, escolhas).unwrap();
        assert!(matches!(
            &escritos(ligacao)[..],
            [ClientMessage::Hello {
                join_secret: None,
                ..
            }]
        ));
        let _ = ligacao.chegou(&do_servidor(&ServerMessage::Challenge {
            nonce: vec![4; 32],
        }));
        let _ = ligacao.assinado(&[9; 64]);
        let _ = escritos(ligacao);
        ligacao.chegou(&do_servidor(&ServerMessage::Session {
            id: SessionId(42),
            person: PersonId(7),
            ssrc: Ssrc(701),
            server: "Casa".into(),
            voice_rooms: Vec::new(),
            channels: vec![ChannelInfo {
                id: ChannelId(1),
                name: "geral".into(),
            }],
            roles: Vec::new(),
            permissions: vec![Permission::Speak],
        }))
    }

    /// `Voltou` não confirma a reentrada. A ponte precisa distinguir a sala
    /// ainda desejada da ausência definitiva, sem interpretar o Ping em JS.
    #[test]
    fn a_sala_da_voz_distingue_a_restauracao_pendente_da_saida() {
        for desfecho in ["pong", "recusa", "apagada", "sair"] {
            let mut ligacao = dentro();
            let mut pagina = DaPagina::nova(SEMENTE);
            let _ = atender(
                &mut ligacao,
                &mut pagina,
                "enter_voice_room",
                json!({ "voiceRoom": 2 }),
            );
            let pong = ServerMessage::Pong {
                timestamp: carimbo_da_entrada(1),
            };
            let _ = ligacao.chegou(&do_servidor(&pong));
            let _ = escritos(&mut ligacao);
            let _ = ligacao.largar_para_voltar();
            assert_eq!(
                voltar(&mut ligacao, crate::sessao::Escolhas::default()),
                vec![Passo::Voltou]
            );
            let estado = atender(&mut ligacao, &mut pagina, "sala_da_voz", json!({})).resposta;
            assert_eq!(estado, json!({ "sala": null, "desejada": 2, "voz": 701 }));
            match desfecho {
                "pong" => {
                    let _ = ligacao.chegou(&do_servidor(&pong));
                }
                "recusa" => {
                    let _ = ligacao.chegou(&do_servidor(&ServerMessage::Alert {
                        severity: AlertSeverity::Warning,
                        reason: AlertReason::VoiceRoomEntryRefused,
                        operator_text: None,
                    }));
                }
                "apagada" => {
                    let _ = ligacao.chegou(&do_servidor(&ServerMessage::VoiceRoomDeleted {
                        voice_room: VoiceRoomId(2),
                    }));
                }
                _ => {
                    let _ = atender(&mut ligacao, &mut pagina, "leave_voice_room", json!({}));
                }
            }
            let estado = atender(&mut ligacao, &mut pagina, "sala_da_voz", json!({})).resposta;
            let sala = if desfecho == "pong" {
                json!(2)
            } else {
                Value::Null
            };
            assert_eq!(estado["sala"], sala, "{desfecho}");
            assert_eq!(estado["desejada"], sala, "{desfecho}");
            // A confirmação tardia de uma recusa/exclusão/saída não ressuscita a sala.
            let _ = ligacao.chegou(&do_servidor(&pong));
            let depois = atender(&mut ligacao, &mut pagina, "sala_da_voz", json!({})).resposta;
            assert_eq!(depois, estado, "{desfecho}");
        }
    }

    #[test]
    fn na_bateria_os_comandos_atendem_pela_sessao_guardada_e_nada_vai_ao_fio() {
        use crate::ligacao::Passo;
        use crate::sessao::Escolhas;
        let mut ligacao = dentro();
        let mut pagina = DaPagina::nova(SEMENTE);
        let _ = atender(
            &mut ligacao,
            &mut pagina,
            "open_channel",
            json!({ "channel": 1 }),
        );
        let _ = escritos(&mut ligacao);
        let _ = ligacao.largar_para_voltar();

        // A conversa segue legível, e a mensagem nova fica pendente, como no
        // motor do desktop sem cliente: nada sai, e nada é recusado.
        let chave = atender(
            &mut ligacao,
            &mut pagina,
            "send_message",
            json!({ "channel": 1, "body": "na bateria" }),
        );
        assert!(chave.nao_saiu.is_none());
        let conversa = atender(&mut ligacao, &mut pagina, "messages", json!({})).resposta;
        assert_eq!(conversa[0]["body"], "na bateria");
        assert_eq!(escritos(&mut ligacao), Vec::<ClientMessage>::new());

        // A volta a repete, com a chave que o comando devolveu.
        assert_eq!(
            voltar(&mut ligacao, Escolhas::default()),
            vec![Passo::Voltou]
        );
        let _ = escritos(&mut ligacao);
        // A vez do relógio da página solta a rajada da repetição.
        let _ = ligacao.vez(std::time::Duration::ZERO, 1_790_000_000);
        let [ClientMessage::SendMessage {
            client_message_id, ..
        }] = &escritos(&mut ligacao)[..]
        else {
            panic!("a mensagem da bateria não saiu na volta");
        };
        assert_eq!(
            client_message_id.get().to_string(),
            chave.resposta.as_str().unwrap()
        );
    }

    /// **A busca do buraco anda pela mensagem e pelo relógio**: a cerca de
    /// uma página vazia agenda a mesma de novo, a vez do relógio a pede, e a
    /// segunda vazia é o começo do canal, dito com o alerta.
    #[test]
    fn o_buraco_anda_pela_cerca_e_pela_vez_do_relogio() {
        use crate::ligacao::Passo;
        use seele_sessao::volta::MARCA_DO_PING_DO_BURACO;
        let mut ligacao = dentro();
        let mut pagina = DaPagina::nova(SEMENTE);
        let _ = atender(
            &mut ligacao,
            &mut pagina,
            "open_channel",
            json!({ "channel": 1 }),
        );
        let _ = escritos(&mut ligacao);
        let _ = ligacao.largar_para_voltar();
        let _ = voltar(&mut ligacao, crate::sessao::Escolhas::default());
        let _ = escritos(&mut ligacao);

        let pong = |carimbo| do_servidor(&ServerMessage::Pong { timestamp: carimbo });
        let passos = ligacao.chegou(&pong(MARCA_DO_PING_DO_BURACO | 1));
        assert_eq!(passos.len(), 1, "a página vazia não espera: {passos:?}");
        // Um segundo depois, a mesma página de novo.
        let (_, avisos) = ligacao.vez(std::time::Duration::from_secs(1), 1_790_000_000);
        assert!(matches!(&avisos[..], [Passo::Buraco(aviso)] if aviso["buraco"] == "de-novo"));
        assert!(matches!(
            &escritos(&mut ligacao)[..],
            [ClientMessage::FetchHistory { .. }, ClientMessage::Ping { timestamp }]
                if *timestamp == MARCA_DO_PING_DO_BURACO | 2
        ));
        let passos = ligacao.chegou(&pong(MARCA_DO_PING_DO_BURACO | 2));
        assert!(matches!(
            &passos[..],
            [Passo::Chegou { .. }, Passo::Buraco(aviso)]
                if aviso["buraco"] == "Comeco" && aviso["alerta"] == true
        ));
    }

    #[test]
    fn a_volta_readota_restabelece_e_repete_as_pendentes() {
        use crate::ligacao::Passo;
        use crate::sessao::Escolhas;
        use seele_sessao::volta::{MARCA_DO_PING_DO_BURACO, PAGINA_DO_BURACO};
        let mut ligacao = dentro();
        let mut pagina = DaPagina::nova(SEMENTE);
        let _ = atender(
            &mut ligacao,
            &mut pagina,
            "open_channel",
            json!({ "channel": 1 }),
        );
        let _ = atender(
            &mut ligacao,
            &mut pagina,
            "enter_voice_room",
            json!({ "voiceRoom": 2 }),
        );
        let chave = atender(
            &mut ligacao,
            &mut pagina,
            "send_message",
            json!({ "channel": 1, "body": "durante" }),
        )
        .resposta;
        let _ = escritos(&mut ligacao);

        // Caiu: o que saía fica sem resposta, e a sessão fica guardada.
        let eventos = ligacao.largar_para_voltar();
        assert_eq!(eventos, vec![json!("MessagesChanged")]);
        let conversa = conversa_de(&ligacao.sessao().unwrap().room);
        assert_eq!(conversa[0]["estado"], "SemResposta");

        assert_eq!(
            voltar(
                &mut ligacao,
                Escolhas {
                    mudo: true,
                    ..Escolhas::default()
                }
            ),
            vec![Passo::Voltou]
        );
        assert_eq!(
            escritos(&mut ligacao),
            vec![
                ClientMessage::EnterVoiceRoom {
                    voice_room: VoiceRoomId(2),
                    password: None
                },
                ClientMessage::Ping {
                    timestamp: carimbo_da_entrada(1)
                },
                ClientMessage::JoinChannel {
                    channel: ChannelId(1)
                },
                // A primeira página da busca do buraco, e a cerca dela.
                ClientMessage::FetchHistory {
                    channel: ChannelId(1),
                    cursor: None,
                    limit: PAGINA_DO_BURACO
                },
                ClientMessage::Ping {
                    timestamp: MARCA_DO_PING_DO_BURACO | 1
                },
                ClientMessage::SetMuted(true),
            ]
        );
        // A conversa ficou, e a pendente sai de novo com a mesma chave, na vez
        // do relógio da página.
        let (eventos, _) = ligacao.vez(std::time::Duration::ZERO, 1_790_000_000);
        assert_eq!(eventos, vec![json!("MessagesChanged")]);
        let [ClientMessage::SendMessage {
            client_message_id,
            body,
            ..
        }] = &escritos(&mut ligacao)[..]
        else {
            panic!("a pendente não saiu de novo");
        };
        assert_eq!(
            (client_message_id.get().to_string(), body.as_str()),
            (chave.as_str().unwrap().to_owned(), "durante")
        );
        // E o ping de rotina recomeça de 1 na conexão nova.
        let _ = atender(&mut ligacao, &mut pagina, "ping_de_rotina", json!({}));
        assert_eq!(
            escritos(&mut ligacao),
            vec![ClientMessage::Ping { timestamp: 1 }]
        );
    }

    /// **A moderação não abre o microfone de quem está fora de sala** (22/12/2026):
    /// um servidor de antes da 2.0.9 a senta mesmo assim, a página sai de lá, e o
    /// retrato leva a pergunta. Quem já está numa sala troca de sala, como sempre.
    #[test]
    fn mover_quem_esta_fora_sai_da_sala_e_pergunta() {
        let mut ligacao = dentro();
        let mover = do_servidor(&ServerMessage::MovedToVoiceRoom {
            voice_room: VoiceRoomId(2),
        });
        for vez in 1..=2 {
            let _ = ligacao.chegou(&mover);
            assert_eq!(escritos(&mut ligacao), vec![ClientMessage::LeaveVoiceRoom]);
            let sala = ligacao.sessao().unwrap().room();
            assert_eq!(sala.current_voice_room, None);
            assert_eq!(
                serde_json::to_value(sala.fora_da_chamada).unwrap(),
                json!({ "voice_room": 2, "motivo": "Moderacao", "vez": vez })
            );
        }

        let mut pagina = DaPagina::nova(SEMENTE);
        let _ = atender(
            &mut ligacao,
            &mut pagina,
            "enter_voice_room",
            json!({ "voiceRoom": 1 }),
        );
        let _ = escritos(&mut ligacao);
        let _ = ligacao.chegou(&mover);
        assert_eq!(escritos(&mut ligacao), Vec::<ClientMessage>::new());
        assert_eq!(
            ligacao.sessao().unwrap().room().current_voice_room,
            Some(VoiceRoomId(2))
        );
    }

    /// Quem dormiu na chamada volta ao servidor, e não à sala.
    #[test]
    fn a_volta_de_quem_dormiu_nao_refaz_a_sala() {
        use crate::sessao::Escolhas;
        let mut ligacao = dentro();
        let mut pagina = DaPagina::nova(SEMENTE);
        let _ = atender(
            &mut ligacao,
            &mut pagina,
            "enter_voice_room",
            json!({ "voiceRoom": 2 }),
        );
        let _ = escritos(&mut ligacao);
        let _ = ligacao.largar_para_voltar();
        let _ = voltar(
            &mut ligacao,
            Escolhas {
                dormiu: true,
                ..Escolhas::default()
            },
        );
        let mandou = escritos(&mut ligacao);
        assert!(
            !mandou
                .iter()
                .any(|mensagem| matches!(mensagem, ClientMessage::EnterVoiceRoom { .. })),
            "a volta de quem dormiu refez a sala"
        );
        assert!(
            mandou.contains(&ClientMessage::LeaveVoiceRoom),
            "o servidor não soube que ela saiu, e os outros a veem na sala: {mandou:?}"
        );
        let sala = ligacao.sessao().unwrap().room();
        assert_eq!(sala.current_voice_room, None);
        assert_eq!(
            serde_json::to_value(sala.fora_da_chamada).unwrap(),
            json!({ "voice_room": 2, "motivo": "Dormiu", "vez": 1 })
        );
    }

    #[test]
    fn o_base64_e_o_padrao() {
        for (bytes, esperado) in [
            (&b""[..], ""),
            (b"f", "Zg=="),
            (b"fo", "Zm8="),
            (b"foo", "Zm9v"),
            (b"foob", "Zm9vYg=="),
            (&[0xff, 0xfe, 0x00][..], "//4A"),
        ] {
            assert_eq!(base64(bytes), esperado);
        }
    }

    fn entrada_de_perfil() -> Value {
        json!({
            "nome_exibido": " Maya ", "pronomes": "", "status": "", "bio": "um\ndois",
            "cor": "#F2521F", "efeito": "Aurora",
        })
    }

    /// **O perfil no navegador faz o que o desktop faz**: valida com a regra do
    /// `seele-proto` (um erro por campo, e nada sai), apara, e escreve o
    /// `GravarPerfil` e o `TirarImagemDoPerfil` no fio de um servidor 12.
    #[test]
    fn gravar_e_tirar_o_perfil_saem_no_doze_e_os_campos_ruins_voltam_por_campo() {
        let mut ligacao = dentro();
        let mut chaves = DaPagina::nova(SEMENTE);
        let _ = atender(
            &mut ligacao,
            &mut chaves,
            "gravar_perfil",
            json!({ "revisao": 3, "entrada": entrada_de_perfil() }),
        );
        let _ = atender(
            &mut ligacao,
            &mut chaves,
            "tirar_imagem_do_perfil",
            json!({ "lado": "Capa" }),
        );
        assert_eq!(
            escritos(&mut ligacao),
            vec![
                ClientMessage::GravarPerfil {
                    revisao: 3,
                    nome_exibido: "Maya".into(),
                    pronomes: String::new(),
                    status: String::new(),
                    bio: "um\ndois".into(),
                    cor: [0xf2, 0x52, 0x1f],
                    efeito: seele_proto::perfil::Efeito::Aurora,
                },
                ClientMessage::TirarImagemDoPerfil {
                    lado: seele_proto::perfil::LadoDoPerfil::Capa
                },
            ]
        );

        let mut ruim = entrada_de_perfil();
        ruim["status"] = json!("a\nb");
        ruim["cor"] = json!("laranja");
        let recusa = ligacao
            .atender(
                "gravar_perfil",
                &json!({ "revisao": 3, "entrada": ruim }),
                &mut chaves,
                0,
            )
            .unwrap()
            .unwrap_err();
        assert_eq!(
            recusa["Campos"]["campos"].as_array().map(Vec::len),
            Some(2),
            "{recusa}"
        );
        assert!(escritos(&mut ligacao).is_empty(), "um perfil ruim saiu");
    }

    // ---------------------------------------- a mesa mínima de texto da 1.0

    fn dita(id: u64, autor: u64, canal: u32, corpo: &str) -> ServerMessage {
        ServerMessage::MessageReceived {
            channel: ChannelId(canal),
            id: MessageId(id),
            author: PersonId(autor),
            at_seconds: 1_700_000_000,
            author_nickname: format!("pessoa {autor}"),
            body: corpo.into(),
            replies_to: None,
            client_message_id: None,
            attachment: None,
        }
    }

    /// **A câmera não é pedida nem aberta num servidor 12**, e o erro volta
    /// tipado, com os dois números — o mesmo `ServidorAntigo` dos verbos do 13.
    ///
    /// O `StartScreenShare` da câmera é um verbo que o 12 conhece: o portão de
    /// toda mensagem (`portao_do_cliente`) o deixaria passar, e o servidor
    /// anunciaria à sala uma transmissão cujo fluxo ele recusa. O portão da
    /// câmera é feito à mão, em `Ligacao::atender`; tirá-lo de lá faz o pedido
    /// chegar ao fio. A tela, que o 12 conhece, continua saindo.
    #[test]
    fn um_servidor_doze_nao_recebe_o_pedido_nem_a_abertura_da_camera() {
        let limites = json!({ "banda_bps": null, "altura_maxima": 720, "quadros_maximos": 30 });
        let antigo = json!({ "ServidorAntigo": { "negociado": 12, "exige": 13 } });
        let mut chaves = DaPagina::nova(SEMENTE);

        let mut ligacao = dentro_em(12);
        for (comando, args) in [
            ("compartilhar_camera", json!({ "limites": limites })),
            (
                "abertura_da_tela",
                json!({ "tela": 7, "fonte": "camera", "largura": 1280, "altura": 720 }),
            ),
            (
                "codificacao_da_tela",
                json!({ "limites": limites, "fonte": "camera", "largura": 1280, "altura": 720 }),
            ),
        ] {
            assert_eq!(
                ligacao.atender(comando, &args, &mut chaves, 0),
                Some(Err(antigo.clone())),
                "{comando}"
            );
        }
        assert!(
            escritos(&mut ligacao).is_empty(),
            "o pedido da câmera foi ao fio de um servidor do 12"
        );
        // A tela é do 9, e sai no 12: o pedido e a abertura.
        let _ = atender(
            &mut ligacao,
            &mut chaves,
            "compartilhar_tela",
            json!({ "limites": limites }),
        );
        assert_eq!(
            escritos(&mut ligacao),
            vec![ClientMessage::StartScreenShare]
        );
        let abertura = atender(
            &mut ligacao,
            &mut chaves,
            "abertura_da_tela",
            json!({ "tela": 7, "fonte": "window", "largura": 1280, "altura": 720 }),
        );
        assert_eq!(
            abertura.resposta[1 + 5],
            1,
            "a janela não saiu como a fonte 1"
        );

        // Num servidor 13 a câmera é pedida, abre com a fonte dela, e nunca
        // passa de 720p a 30 — peça a página o que pedir.
        let mut ligacao = dentro();
        let _ = atender(
            &mut ligacao,
            &mut chaves,
            "compartilhar_camera",
            json!({ "limites": { "banda_bps": null, "altura_maxima": 1080, "quadros_maximos": 60 } }),
        );
        assert_eq!(
            escritos(&mut ligacao),
            vec![ClientMessage::StartScreenShare]
        );
        let abertura = atender(
            &mut ligacao,
            &mut chaves,
            "abertura_da_tela",
            json!({ "tela": 7, "fonte": "camera", "largura": 1280, "altura": 720 }),
        );
        assert_eq!(
            abertura.resposta[1 + 5],
            2,
            "a câmera não saiu como a fonte 2"
        );
        let codificacao = atender(
            &mut ligacao,
            &mut chaves,
            "codificacao_da_tela",
            json!({
                "limites": { "banda_bps": null, "altura_maxima": 1080, "quadros_maximos": 60 },
                "fonte": "camera", "largura": 1920, "altura": 1080
            }),
        );
        assert_eq!(
            (
                &codificacao.resposta["altura"],
                &codificacao.resposta["quadros"]
            ),
            (&json!(720), &json!(30)),
            "a câmera passou do teto dela: {}",
            codificacao.resposta
        );
        // Uma fonte que não existe não é adivinhada.
        assert!(matches!(
            ligacao.atender(
                "abertura_da_tela",
                &json!({ "tela": 7, "fonte": "tela", "largura": 1280, "altura": 720 }),
                &mut chaves,
                0
            ),
            Some(Err(_))
        ));
    }

    /// **A tela pede o orçamento coerente, e a câmera fica com o de antes**,
    /// pelo mesmo verbo: o pedido padrão da casca (720p, 60 quadros, sem banda)
    /// sai a 30 quadros em 2,79 Mbps com a escada do recuo; a câmera, a 30 em
    /// 1,2 Mbps e sem escada — a página não recua a câmera.
    #[test]
    fn a_tela_sai_com_o_orcamento_coerente_e_a_camera_como_antes() {
        let mut chaves = DaPagina::nova(SEMENTE);
        let mut ligacao = dentro();
        let limites = json!({ "banda_bps": null, "altura_maxima": 720, "quadros_maximos": 60 });
        let tela = atender(
            &mut ligacao,
            &mut chaves,
            "codificacao_da_tela",
            json!({ "limites": limites, "fonte": "monitor", "largura": 1920, "altura": 1080 }),
        );
        assert_eq!(
            (&tela.resposta["quadros"], &tela.resposta["banda_bps"]),
            (&json!(30), &json!(2_790_000)),
            "{}",
            tela.resposta
        );
        assert!(tela.resposta["recuo"]["degraus"].is_array());
        let camera = atender(
            &mut ligacao,
            &mut chaves,
            "codificacao_da_tela",
            json!({ "limites": limites, "fonte": "camera", "largura": 1920, "altura": 1080 }),
        );
        assert_eq!(
            (&camera.resposta["quadros"], &camera.resposta["banda_bps"]),
            (&json!(30), &json!(1_200_000)),
            "{}",
            camera.resposta
        );
        assert!(
            camera.resposta.get("recuo").is_none(),
            "a câmera ganhou recuo"
        );
    }

    /// **Nenhum verbo do protocolo 13 sai para um servidor 12**, e o erro
    /// volta tipado, com os dois números. Tirar o portão de `Ligacao::atender`
    /// faz o `EditMessage` chegar ao fio de um servidor que o pularia calado.
    #[test]
    fn um_servidor_doze_nao_recebe_os_verbos_do_treze() {
        let mut ligacao = dentro_em(12);
        assert_eq!(ligacao.carimbo(), 12);
        let mut chaves = DaPagina::nova(SEMENTE);
        let antigo = json!({ "ServidorAntigo": { "negociado": 12, "exige": 13 } });
        for (comando, args) in [
            ("editar_mensagem", json!({ "message": 5, "body": "outra" })),
            ("desbanir_pessoa", json!({ "person": 9 })),
            ("listar_banidos", json!({})),
        ] {
            assert_eq!(
                ligacao.atender(comando, &args, &mut chaves, 0),
                Some(Err(antigo.clone())),
                "{comando}"
            );
        }
        assert!(escritos(&mut ligacao).is_empty());
        // Responder é do 9, e sai no 12.
        let _ = atender(
            &mut ligacao,
            &mut chaves,
            "send_message",
            json!({ "channel": 1, "body": "respondo", "repliesTo": 5 }),
        );
        assert!(matches!(
            escritos(&mut ligacao).as_slice(),
            [ClientMessage::SendMessage {
                replies_to: Some(MessageId(5)),
                ..
            }]
        ));

        // Os mesmos três, num servidor 13, saem.
        let mut ligacao = dentro();
        for (comando, args) in [
            (
                "editar_mensagem",
                json!({ "message": 5, "body": "  outra  " }),
            ),
            ("desbanir_pessoa", json!({ "person": 9 })),
            ("listar_banidos", json!({})),
        ] {
            let _ = atender(&mut ligacao, &mut chaves, comando, args);
        }
        assert_eq!(
            escritos(&mut ligacao),
            vec![
                ClientMessage::EditMessage {
                    id: MessageId(5),
                    body: "outra".into()
                },
                ClientMessage::UnbanPerson {
                    person: PersonId(9)
                },
                ClientMessage::ListBans,
            ]
        );
    }

    /// **O relato de recepção sai com as unidades do desktop** — a perda de 0
    /// a 1, o jitter em milissegundos —, pela forma do `Recepcao::medida`: o
    /// que não é medida vira «não medido», e sem medida nenhuma não há relato.
    #[test]
    fn o_relato_de_recepcao_sai_como_o_do_desktop() {
        use seele_proto::signal::Recepcao;
        let mut ligacao = dentro();
        let mut chaves = DaPagina::nova(SEMENTE);
        for (args, saiu) in [
            (json!({ "perda": 0.125, "jitter_ms": 3.5 }), true),
            // Só o jitter foi medido: o `null` é «não medido», e não zero.
            (json!({ "perda": null, "jitter_ms": 7.0 }), true),
            // Nada medido: não há o que dizer.
            (json!({ "perda": null, "jitter_ms": null }), false),
            (json!({}), false),
            // Fora da faixa: a perda é aparada, o negativo não é medida.
            (json!({ "perda": 1.5, "jitter_ms": -2.0 }), true),
        ] {
            let feito = atender(&mut ligacao, &mut chaves, "relatar_recepcao", args.clone());
            assert_eq!(feito.resposta, json!(saiu), "{args}");
            assert!(feito.eventos.is_empty() && feito.nao_saiu.is_none());
        }
        let escritos = escritos(&mut ligacao);
        assert_eq!(
            escritos,
            vec![
                ClientMessage::RelatoDeRecepcao(Recepcao {
                    perda: Some(0.125),
                    jitter_ms: Some(3.5)
                }),
                ClientMessage::RelatoDeRecepcao(Recepcao {
                    perda: None,
                    jitter_ms: Some(7.0)
                }),
                ClientMessage::RelatoDeRecepcao(Recepcao {
                    perda: Some(1.0),
                    jitter_ms: None
                }),
            ]
        );
        for mensagem in &escritos {
            let ClientMessage::RelatoDeRecepcao(relato) = mensagem else {
                panic!("outra mensagem");
            };
            assert_eq!(relato.confere(), Ok(()), "o servidor recusaria {relato:?}");
        }
    }

    /// **Um servidor 12 não recebe o relato, e isso não é erro**: a página
    /// relata uma vez por segundo, e um `ServidorAntigo` por segundo seria um
    /// defeito. A resposta diz `false`, como o `Enlace::relatar_recepcao`.
    #[test]
    fn um_servidor_doze_nao_recebe_o_relato_e_nao_e_erro() {
        let mut ligacao = dentro_em(12);
        let mut chaves = DaPagina::nova(SEMENTE);
        let feito = atender(
            &mut ligacao,
            &mut chaves,
            "relatar_recepcao",
            json!({ "perda": 0.1, "jitter_ms": 3.0 }),
        );
        assert_eq!(feito.resposta, json!(false));
        assert!(escritos(&mut ligacao).is_empty());
        assert!(!o_servidor_ouve_o_relato(0));
        assert!(o_servidor_ouve_o_relato(13));
    }

    /// **Os verbos da nuvem (protocolo 15) saem como o fio os diz**: a página
    /// só move as descrições de sessão, opacas, e diz o que cada `mid` leva.
    #[test]
    fn os_verbos_da_nuvem_saem_no_fio_15() {
        use seele_proto::nuvem::{FaixaPublicada, TipoDeFaixa};
        let mut ligacao = dentro();
        let mut chaves = DaPagina::nova(SEMENTE);
        let possivel = atender(&mut ligacao, &mut chaves, "nuvem_possivel", json!({}));
        assert_eq!(possivel.resposta, json!(true));
        let _ = atender(
            &mut ligacao,
            &mut chaves,
            "nuvem_abrir",
            json!({ "oferta": "v=0 a" }),
        );
        let _ = atender(&mut ligacao, &mut chaves, "nuvem_quero_publicar", json!({}));
        let _ = atender(
            &mut ligacao,
            &mut chaves,
            "nuvem_publicar",
            json!({ "oferta": "v=0 b", "faixas": [
                { "mid": "0", "tipo": "Voz" },
                { "mid": "1", "tipo": "Tela" },
                { "mid": "2", "tipo": "SomDaTela" },
            ] }),
        );
        let _ = atender(
            &mut ligacao,
            &mut chaves,
            "nuvem_resposta",
            json!({ "resposta": "v=0 c" }),
        );
        let recebido = atender(
            &mut ligacao,
            &mut chaves,
            "nuvem_recebido",
            json!({ "bytes": 4096 }),
        );
        assert_eq!(recebido.resposta, json!(true));
        let caiu = atender(&mut ligacao, &mut chaves, "nuvem_caiu", json!({}));
        assert_eq!(caiu.resposta, json!(true));
        assert_eq!(
            escritos(&mut ligacao),
            vec![
                ClientMessage::NuvemPossivel,
                ClientMessage::NuvemAbrir {
                    oferta: "v=0 a".into()
                },
                ClientMessage::NuvemQueroPublicar,
                ClientMessage::NuvemPublicar {
                    oferta: "v=0 b".into(),
                    faixas: vec![
                        FaixaPublicada {
                            mid: "0".into(),
                            tipo: TipoDeFaixa::Voz
                        },
                        FaixaPublicada {
                            mid: "1".into(),
                            tipo: TipoDeFaixa::Tela
                        },
                        FaixaPublicada {
                            mid: "2".into(),
                            tipo: TipoDeFaixa::SomDaTela
                        },
                    ],
                },
                ClientMessage::NuvemResposta {
                    resposta: "v=0 c".into()
                },
                ClientMessage::NuvemRecebido { bytes: 4096 },
                ClientMessage::NuvemCaiu,
            ]
        );
    }

    /// **Um servidor 14 não ouve falar da nuvem, e isso não é erro**: a página
    /// pergunta uma vez, depois da entrada, e segue pelo caminho de hoje. O
    /// relato do que recebeu também não sai (sem nuvem não há o que relatar).
    #[test]
    fn um_servidor_catorze_nao_recebe_a_nuvem_e_nao_e_erro() {
        let mut ligacao = dentro_em(14);
        let mut chaves = DaPagina::nova(SEMENTE);
        for comando in ["nuvem_possivel", "nuvem_recebido", "nuvem_caiu"] {
            let feito = atender(&mut ligacao, &mut chaves, comando, json!({ "bytes": 1 }));
            assert_eq!(feito.resposta, json!(false), "{comando}");
        }
        assert!(escritos(&mut ligacao).is_empty());
        // Os da negociação, que a página nunca chama sem `NuvemLigada`, são
        // recusados pelo portão de versão, como todo verbo novo.
        let recusado = ligacao
            .atender("nuvem_abrir", &json!({ "oferta": "v=0" }), &mut chaves, 1)
            .unwrap();
        assert!(recusado.is_err());
        assert!(escritos(&mut ligacao).is_empty());
    }

    /// A fonte da voz de quem a sala conhece, opaca, e `null` de quem não.
    #[test]
    fn a_fonte_da_voz_e_a_ssrc_da_pessoa_num_bloco() {
        let mut ligacao = dentro();
        let mut chaves = DaPagina::nova(SEMENTE);
        let feito = atender(
            &mut ligacao,
            &mut chaves,
            "fonte_da_voz",
            json!({ "pessoa": 7 }),
        );
        assert_eq!(feito.resposta, json!(700_u32.to_le_bytes()));
        let feito = atender(
            &mut ligacao,
            &mut chaves,
            "fonte_da_voz",
            json!({ "pessoa": 99 }),
        );
        assert_eq!(feito.resposta, Value::Null);
        assert!(escritos(&mut ligacao).is_empty());
    }

    /// Uma ligação na sala 2, com a tela 30 da pessoa 8 nela, a 31 da 9 na
    /// sala 3, e a 32 desta pessoa (a 7) na sala 2.
    fn na_sala_com_telas() -> Ligacao {
        let mut ligacao = dentro();
        let sessao = ligacao.sessao_mut().unwrap();
        sessao.room.current_voice_room = Some(VoiceRoomId(2));
        for (sala, pessoa, tela) in [(2, 8, 32), (3, 9, 31), (2, 7, 30)] {
            sessao.room.apply(&ServerMessage::ScreenShareStarted {
                voice_room: VoiceRoomId(sala),
                person: PersonId(pessoa),
                screen: ScreenId(tela),
            });
        }
        ligacao
    }

    /// **Pela nuvem, assistir é sempre pedido** (contrato da N5): sem escolha
    /// nenhuma, a página pede a primeira transmissão de outra pessoa na sala
    /// dela, como o servidor ligava sozinho; com escolha, ou já assistindo,
    /// não pede nada.
    #[test]
    fn a_nuvem_pede_a_transmissao_que_o_servidor_ligaria() {
        let mut ligacao = na_sala_com_telas();
        let mut chaves = DaPagina::nova(SEMENTE);
        let feito = atender(
            &mut ligacao,
            &mut chaves,
            "nuvem_assistir_o_padrao",
            json!({}),
        );
        assert_eq!(feito.resposta, json!(32));
        assert_eq!(
            escritos(&mut ligacao),
            vec![ClientMessage::WatchScreen {
                screen: ScreenId(32)
            }]
        );
        // Já assistindo a 32 (aberta pela nuvem): nada.
        let _ = atender(
            &mut ligacao,
            &mut chaves,
            "nuvem_tela",
            json!({ "tela": 32, "aberta": true }),
        );
        let feito = atender(
            &mut ligacao,
            &mut chaves,
            "nuvem_assistir_o_padrao",
            json!({}),
        );
        assert_eq!(feito.resposta, Value::Null);
        assert!(escritos(&mut ligacao).is_empty());
        // A 32 fechou e a pessoa escolheu não ver: nada também.
        let _ = atender(
            &mut ligacao,
            &mut chaves,
            "nuvem_tela",
            json!({ "tela": 32, "aberta": false }),
        );
        let _ = atender(
            &mut ligacao,
            &mut chaves,
            "assistir",
            json!({ "tela": 32, "quero": false }),
        );
        let _ = escritos(&mut ligacao);
        let feito = atender(
            &mut ligacao,
            &mut chaves,
            "nuvem_assistir_o_padrao",
            json!({}),
        );
        assert_eq!(feito.resposta, Value::Null);
        assert!(escritos(&mut ligacao).is_empty());
    }

    /// A tela aberta pela nuvem entra no retrato como a que o fluxo abre, e a
    /// volta ao caminho de hoje pede de novo a que se assistia.
    #[test]
    fn a_tela_da_nuvem_e_a_assistida_e_a_volta_pede_de_novo() {
        let mut ligacao = na_sala_com_telas();
        let mut chaves = DaPagina::nova(SEMENTE);
        let _ = atender(
            &mut ligacao,
            &mut chaves,
            "nuvem_tela",
            json!({ "tela": 31, "aberta": true }),
        );
        assert_eq!(
            ligacao.sessao().unwrap().tela_assistida(),
            Some(ScreenId(31))
        );
        let feito = atender(&mut ligacao, &mut chaves, "nuvem_reassistir", json!({}));
        assert_eq!(feito.resposta, json!(31));
        assert_eq!(
            escritos(&mut ligacao),
            vec![ClientMessage::WatchScreen {
                screen: ScreenId(31)
            }]
        );
        // A escolha explícita vence a ligada.
        let _ = atender(
            &mut ligacao,
            &mut chaves,
            "assistir",
            json!({ "tela": 32, "quero": true }),
        );
        let _ = escritos(&mut ligacao);
        let feito = atender(&mut ligacao, &mut chaves, "nuvem_reassistir", json!({}));
        assert_eq!(feito.resposta, json!(32));
    }

    /// A transmissão de uma pessoa, pela faixa assinada que diz de quem é.
    #[test]
    fn a_tela_da_pessoa_e_a_que_ela_transmite() {
        let mut ligacao = na_sala_com_telas();
        let mut chaves = DaPagina::nova(SEMENTE);
        let feito = atender(
            &mut ligacao,
            &mut chaves,
            "nuvem_tela_da_pessoa",
            json!({ "pessoa": 9 }),
        );
        assert_eq!(feito.resposta, json!(31));
        let feito = atender(
            &mut ligacao,
            &mut chaves,
            "nuvem_tela_da_pessoa",
            json!({ "pessoa": 5 }),
        );
        assert_eq!(feito.resposta, Value::Null);
    }

    /// **A abertura de quem transmite pela nuvem vai pelo controle**
    /// (proposta da N6, aceita): o `TelaPorMidia` com os mesmos onze bytes que
    /// abririam o fluxo; e a que chega a quem assiste se lê com as medidas.
    #[test]
    fn a_abertura_da_tela_pela_nuvem_vai_e_volta_pelo_controle() {
        let mut ligacao = na_sala_com_telas();
        let mut chaves = DaPagina::nova(SEMENTE);
        let _ = atender(
            &mut ligacao,
            &mut chaves,
            "nuvem_abertura_da_tela",
            json!({ "tela": 30, "fonte": "window", "largura": 1280, "altura": 720 }),
        );
        let escritos = escritos(&mut ligacao);
        let [ClientMessage::TelaPorMidia { abertura }] = escritos.as_slice() else {
            panic!("saiu {escritos:?}");
        };
        let lida = atender(
            &mut ligacao,
            &mut chaves,
            "nuvem_ler_abertura",
            json!({ "abertura": abertura.to_vec() }),
        );
        assert_eq!(
            lida.resposta,
            json!({ "tela": 30, "fonte": "window", "largura": 1280, "altura": 720 })
        );
        let torta = ligacao
            .atender(
                "nuvem_ler_abertura",
                &json!({ "abertura": [1, 2, 3] }),
                &mut chaves,
                1,
            )
            .unwrap();
        assert!(torta.is_err());
    }

    /// O que não é uma faixa (um tipo desconhecido, sem `mid`) é recusado
    /// antes de sair, com o texto de argumento inválido.
    #[test]
    fn uma_faixa_torta_nao_sai() {
        let mut ligacao = dentro();
        let mut chaves = DaPagina::nova(SEMENTE);
        for faixas in [
            json!([{ "mid": "0", "tipo": "Fumaça" }]),
            json!([{ "tipo": "Voz" }]),
            json!(3),
        ] {
            let feito = ligacao
                .atender(
                    "nuvem_publicar",
                    &json!({ "oferta": "v=0", "faixas": faixas }),
                    &mut chaves,
                    1,
                )
                .unwrap();
            assert!(feito.is_err(), "{faixas}");
        }
        assert!(escritos(&mut ligacao).is_empty());
    }

    /// O que a edição recusa aqui, com os nomes do `ConnectionError` do
    /// desktop: a pendente, o corpo vazio e o corpo acima do teto.
    #[test]
    fn a_edicao_recusa_aqui_o_que_o_desktop_recusa() {
        let mut ligacao = dentro();
        let mut chaves = DaPagina::nova(SEMENTE);
        for (args, erro) in [
            (
                json!({ "message": 0, "body": "x" }),
                json!("UnknownMessage"),
            ),
            (
                json!({ "message": 5, "body": "  \n " }),
                json!("MensagemVazia"),
            ),
            (
                json!({ "message": 5, "body": "á".repeat(3_000) }),
                json!({ "MensagemGrandeDemais": { "limite_bytes": 4096 } }),
            ),
        ] {
            assert_eq!(
                ligacao.atender("editar_mensagem", &args, &mut chaves, 0),
                Some(Err(erro))
            );
        }
        assert_eq!(
            ligacao.atender(
                "send_message",
                &json!({ "channel": 1, "body": "x", "repliesTo": 0 }),
                &mut chaves,
                0
            ),
            Some(Err(json!("UnknownMessage")))
        );
        assert!(escritos(&mut ligacao).is_empty());
    }

    /// **A diferença que ficou** (pacote 5): responder ao zero com o corpo em
    /// branco é a chave vazia aqui, e `UnknownMessage` no app — a página
    /// apara antes de olhar o zero. Preservada, e não igualada: ver
    /// `seele_sessao::comandos::texto::enviar`.
    #[test]
    fn responder_ao_zero_em_branco_e_a_chave_vazia_na_pagina() {
        let mut ligacao = dentro();
        let mut chaves = DaPagina::nova(SEMENTE);
        let feito = atender(
            &mut ligacao,
            &mut chaves,
            "send_message",
            json!({ "channel": 1, "body": "   ", "repliesTo": 0 }),
        );
        assert_eq!(feito.resposta, json!(""));
        assert!(feito.eventos.is_empty());
        assert!(escritos(&mut ligacao).is_empty());
    }

    /// **Responder**: a pendente nasce com o `replies_to`, tentar de novo o
    /// mantém, e a conversa o leva no JSON — com o `mentions_me` ao lado.
    #[test]
    fn a_resposta_fica_na_pendente_e_o_tentar_de_novo_a_mantem() {
        let mut ligacao = dentro();
        let mut chaves = DaPagina::nova(SEMENTE);
        let _ = atender(
            &mut ligacao,
            &mut chaves,
            "open_channel",
            json!({ "channel": 1 }),
        );
        let _ = escritos(&mut ligacao);
        let chave = atender(
            &mut ligacao,
            &mut chaves,
            "send_message",
            json!({ "channel": 1, "body": "concordo", "repliesTo": 9 }),
        )
        .resposta;
        let _ = escritos(&mut ligacao);
        let conversa = atender(&mut ligacao, &mut chaves, "messages", json!({})).resposta;
        assert_eq!(conversa[0]["id"], 0);
        assert_eq!(conversa[0]["replies_to"], 9);
        assert_eq!(conversa[0]["mentions_me"], false);

        let de_novo = atender(
            &mut ligacao,
            &mut chaves,
            "reenviar_mensagem",
            json!({ "clientMessageId": chave }),
        );
        assert_eq!(de_novo.resposta, json!(true));
        assert!(
            matches!(
                escritos(&mut ligacao).as_slice(),
                [ClientMessage::SendMessage {
                    replies_to: Some(MessageId(9)),
                    ..
                }]
            ),
            "tentar de novo mandou a resposta solta"
        );
        // Sem `repliesTo`, como sempre.
        let _ = atender(
            &mut ligacao,
            &mut chaves,
            "send_message",
            json!({ "channel": 1, "body": "solta" }),
        );
        assert!(matches!(
            escritos(&mut ligacao).as_slice(),
            [ClientMessage::SendMessage {
                replies_to: None,
                ..
            }]
        ));
    }

    /// **A menção, as não lidas e o histórico, no navegador**: a página do
    /// canal recém-aberto marca e não avisa; depois da cerca, a menção avisa;
    /// e o que chega num canal fechado conta no retrato dele.
    #[test]
    fn a_mencao_avisa_fora_do_historico_e_conta_no_canal_fechado() {
        let mut ligacao = dentro();
        let mut chaves = DaPagina::nova(SEMENTE);
        let _ = atender(
            &mut ligacao,
            &mut chaves,
            "open_channel",
            json!({ "channel": 1 }),
        );
        let _ = escritos(&mut ligacao);
        let cerca = seele_sessao::volta::carimbo_do_historico(ChannelId(1));
        let sessao = ligacao.sessao_mut().unwrap();
        // A sessão desta ligação é a da `marcela`.
        sessao.dobrar_com_eventos(&ServerMessage::PersonRenamed {
            person: PersonId(7),
            nickname: "marcela".into(),
        });

        let do_historico = sessao.dobrar_com_eventos(&dita(1, 3, 1, "ontem, @marcela"));
        assert!(
            !do_historico.iter().any(|e| e.get("NoticeRaised").is_some()),
            "uma menção do histórico levantou o aviso: {do_historico:?}"
        );
        sessao.dobrar_com_eventos(&ServerMessage::Pong { timestamp: cerca });
        let ao_vivo = sessao.dobrar_com_eventos(&dita(2, 3, 1, "agora, @marcela"));
        assert!(
            ao_vivo
                .iter()
                .any(|e| e["NoticeRaised"]["notice"]["reason"] == json!("Mentioned")),
            "a menção ao vivo não avisou: {ao_vivo:?}"
        );
        // Num canal fechado: conta, e a lista de canais é avisada.
        let no_fechado = sessao.dobrar_com_eventos(&dita(3, 3, 2, "@marcela, no outro"));
        assert!(no_fechado.contains(&json!("ChannelsChanged")));
        assert_eq!(sessao.room.nao_lidas(ChannelId(2)), 1);
        assert_eq!(sessao.room.mencoes_nao_lidas(ChannelId(2)), 1);
        let retrato = serde_json::to_value(sessao.retrato().channels).unwrap();
        assert_eq!(
            retrato,
            json!([{ "id": 1, "name": "geral", "open": true, "nao_lidas": 0, "mencoes": 0 }])
        );

        let conversa = atender(&mut ligacao, &mut chaves, "messages", json!({})).resposta;
        assert_eq!(
            conversa
                .as_array()
                .unwrap()
                .iter()
                .map(|m| m["mentions_me"].clone())
                .collect::<Vec<_>>(),
            vec![json!(true), json!(true)]
        );
    }

    /// A regra pura da menção responde sem sessão, com a marca opcional.
    #[test]
    fn a_regra_da_mencao_responde_sem_sessao() {
        let mut chaves = DaPagina::nova(SEMENTE);
        let pergunta = |chaves: &mut DaPagina, args: Value| {
            super::atender(None, "menciona", &args, chaves, 0)
                .expect("da camada")
                .expect("atendido")
                .resposta
        };
        assert_eq!(
            pergunta(
                &mut chaves,
                json!({ "body": "oi @Ana!", "nickname": "ana" })
            ),
            json!(true)
        );
        assert_eq!(
            pergunta(
                &mut chaves,
                json!({ "body": "oi @anabela", "nickname": "ana" })
            ),
            json!(false)
        );
        assert_eq!(
            pergunta(
                &mut chaves,
                json!({ "body": "@ana#ZZZ9", "nickname": "ana", "tag": "K7Q2" })
            ),
            json!(false)
        );
        assert!(matches!(
            super::atender(None, "menciona", &json!({ "body": "x" }), &mut chaves, 0),
            Some(Err(Value::String(_)))
        ));
    }

    /// `banidos` lê o `Room`, e o fold avisa com `BanidosChanged` quando a
    /// lista fecha.
    #[test]
    fn os_banidos_do_room_chegam_a_casca_e_o_fold_avisa() {
        use seele_proto::control::Banido;
        let mut ligacao = dentro();
        let mut chaves = DaPagina::nova(SEMENTE);
        assert_eq!(
            atender(&mut ligacao, &mut chaves, "banidos", json!({})).resposta,
            json!([])
        );
        let sessao = ligacao.sessao_mut().unwrap();
        let eventos = sessao.dobrar_com_eventos(&ServerMessage::Banidos {
            banidos: vec![Banido {
                person: PersonId(3),
                nickname: "kaworu#A001".into(),
                reason: Some("spam".into()),
                expires_at: None,
                issued_by: Some(PersonId(7)),
            }],
            ultima: true,
        });
        assert_eq!(eventos, vec![json!("BanidosChanged")]);
        assert_eq!(
            atender(&mut ligacao, &mut chaves, "banidos", json!({})).resposta,
            json!([{
                "person": 3, "nickname": "kaworu#A001", "reason": "spam",
                "expires_at": null, "issued_by": 7,
            }])
        );
    }

    /// **Nada do protocolo 12 sai para um servidor 11**, e o erro volta tipado.
    /// Tirar o portão de `Ligacao::atender` faz o `GravarPerfil` chegar ao fio.
    #[test]
    fn um_servidor_onze_nao_recebe_os_verbos_do_perfil() {
        let mut ligacao = dentro_em(11);
        assert_eq!(ligacao.carimbo(), 11);
        let mut chaves = DaPagina::nova(SEMENTE);
        let antigo = json!({ "ServidorAntigo": { "negociado": 11, "exige": 12 } });
        for (comando, args) in [
            (
                "gravar_perfil",
                json!({ "revisao": 0, "entrada": entrada_de_perfil() }),
            ),
            ("tirar_imagem_do_perfil", json!({ "lado": "Foto" })),
        ] {
            assert_eq!(
                ligacao.atender(comando, &args, &mut chaves, 0),
                Some(Err(antigo.clone())),
                "{comando}"
            );
        }
        assert!(escritos(&mut ligacao).is_empty());
        // O que já existia segue saindo no 11.
        let _ = atender(&mut ligacao, &mut chaves, "pedir_cargos", json!({}));
        assert_eq!(escritos(&mut ligacao), vec![ClientMessage::PedirCargos]);
    }

    /// `selos` (2.0.2) devolve só os selos que valem: o `SeloDoMembro` chega
    /// ao `Room` e avisa a casca para reler, mas só o que a página confere é
    /// desenhado: ela não confia no que o servidor repassa.
    #[test]
    fn os_selos_da_pagina_sao_conferidos_e_sem_chave_nenhum_vale() {
        let mut ligacao = dentro();
        let mut chaves = DaPagina::nova(SEMENTE);
        assert_eq!(
            atender(&mut ligacao, &mut chaves, "selos", json!({})).resposta,
            json!([])
        );
        let sessao = ligacao.sessao_mut().unwrap();
        let eventos = sessao.dobrar_com_eventos(&ServerMessage::SeloDoMembro {
            pessoa: PersonId(3),
            selo: Some("um.selo".into()),
        });
        assert!(
            eventos.iter().any(|e| e.get("PerfisChanged").is_some()),
            "{eventos:?}"
        );
        assert_eq!(sessao.room.selos.len(), 1);
        // Um transporte que não é selo assinado não vale, com chave ou sem.
        assert_eq!(
            atender(&mut ligacao, &mut chaves, "selos", json!({})).resposta,
            json!([])
        );
    }

    /// `perfis` lê o `Room`, na forma que o desktop devolve; e o fold do
    /// navegador dá os avisos na ordem da FFI.
    #[test]
    fn os_perfis_do_room_chegam_a_casca_e_o_fold_avisa() {
        use seele_proto::perfil::{Efeito, PerfilPublico};
        let mut ligacao = dentro();
        let mut chaves = DaPagina::nova(SEMENTE);
        assert_eq!(
            atender(&mut ligacao, &mut chaves, "perfis", json!({})).resposta,
            json!([])
        );
        let perfil = PerfilPublico {
            pessoa: PersonId(3),
            revisao: 2,
            nome_exibido: "Ana".into(),
            pronomes: String::new(),
            status: String::new(),
            bio: String::new(),
            cor: [1, 2, 3],
            efeito: Efeito::Pulso,
            foto: None,
            capa: None,
        };
        let sessao = ligacao.sessao_mut().unwrap();
        let eventos = sessao.dobrar_com_eventos(&ServerMessage::PerfilMudou(perfil));
        assert_eq!(eventos, vec![json!({ "PerfisChanged": { "marca": 1 } })]);
        let eventos = sessao.dobrar_com_eventos(&ServerMessage::PerfilRecusado {
            motivo: seele_proto::perfil::RecusaDePerfil::RevisaoVelha,
            campos: vec![],
        });
        assert_eq!(
            eventos,
            vec![json!({ "PerfilRecusado": { "motivo": "RevisaoVelha", "campos": [] } })]
        );
        let lidos = atender(&mut ligacao, &mut chaves, "perfis", json!({})).resposta;
        assert_eq!(lidos[0]["pessoa"], 3);
        assert_eq!(lidos[0]["cor"], "#010203");
        assert_eq!(lidos[0]["efeito"], "Pulso");
    }

    // ------------------------------------------- o servidor cego (ADR 0076)

    /// Uma chave do grupo de mentira e o corpo cego que a página da Maria
    /// (pessoa 8) mandaria, pela cripto do `seele-proto` (só no teste nativo:
    /// o `seele_web.wasm` não a leva).
    fn corpo_da_maria(canal: u32, texto: &str) -> String {
        use seele_proto::cego::{cifrar_corpo, ChaveDoGrupo, Conteudo, Grupo};
        let chave = ChaveDoGrupo {
            epoca: 1,
            chave: [4; 32],
        };
        cifrar_corpo(
            &chave,
            &Grupo([2; 16]),
            ChannelId(canal),
            PersonId(8),
            [1; 12],
            &Conteudo::texto(texto),
        )
        .unwrap()
    }

    fn cega(ligacao: &mut Ligacao) {
        let passos = ligacao.chegou(&do_servidor(&ServerMessage::CegoEstado {
            grupo: seele_proto::cego::Grupo([2; 16]),
            epoca: 1,
        }));
        assert!(matches!(passos.as_slice(), [Passo::Chegou { .. }]));
    }

    /// **Num servidor cego o claro nunca sai.** Sem o `cifrado`, o
    /// `send_message`, a edição e o reenvio recusam e nada vai ao fio; com
    /// ele, o corpo do fio é o cifrado e a pendente mostra o claro. O mesmo
    /// antes do `CegoEstado`, quando a página já sabe que é cego.
    #[test]
    fn num_servidor_cego_o_claro_nunca_sai() {
        for antes_do_estado in [false, true] {
            let mut ligacao = dentro();
            let mut chaves = DaPagina::nova(SEMENTE);
            if antes_do_estado {
                let _ = atender(&mut ligacao, &mut chaves, "cego_esperar", json!({}));
            } else {
                cega(&mut ligacao);
            }
            let _ = atender(
                &mut ligacao,
                &mut chaves,
                "open_channel",
                json!({ "channel": 1 }),
            );
            let _ = escritos(&mut ligacao);
            let recusa = ligacao
                .atender(
                    "send_message",
                    &json!({ "channel": 1, "body": "bom dia" }),
                    &mut chaves,
                    0,
                )
                .unwrap();
            assert_eq!(recusa.err(), Some(json!("ServidorCego")));
            let recusa = ligacao
                .atender(
                    "send_message",
                    &json!({ "channel": 1, "body": "bom dia", "cifrado": "bom dia" }),
                    &mut chaves,
                    0,
                )
                .unwrap();
            assert_eq!(
                recusa.err(),
                Some(json!("ServidorCego")),
                "o cifrado tem de ser cego"
            );
            let recusa = ligacao
                .atender(
                    "editar_mensagem",
                    &json!({ "message": 3, "body": "bom dia" }),
                    &mut chaves,
                    0,
                )
                .unwrap();
            assert_eq!(recusa.err(), Some(json!("ServidorCego")));
            assert!(escritos(&mut ligacao).is_empty(), "o claro saiu");

            let cifrado = corpo_da_maria(1, "bom dia");
            let feito = atender(
                &mut ligacao,
                &mut chaves,
                "send_message",
                json!({ "channel": 1, "body": "bom dia", "cifrado": cifrado }),
            );
            let chave = feito.resposta.as_str().unwrap().to_owned();
            let [ClientMessage::SendMessage { body, .. }] = &escritos(&mut ligacao)[..] else {
                panic!("não saiu um SendMessage");
            };
            assert_eq!(body, &cifrado);
            let conversa = atender(&mut ligacao, &mut chaves, "messages", json!({}));
            assert_eq!(
                conversa.resposta[0]["body"], "bom dia",
                "a pendente mostra o claro"
            );

            // O reenvio só sai cifrado de novo.
            let sem = atender(
                &mut ligacao,
                &mut chaves,
                "reenviar_mensagem",
                json!({ "clientMessageId": chave }),
            );
            assert_eq!(sem.resposta, json!(false));
            assert!(escritos(&mut ligacao).is_empty());
            let de_novo = corpo_da_maria(1, "bom dia");
            let _ = atender(
                &mut ligacao,
                &mut chaves,
                "reenviar_mensagem",
                json!({ "clientMessageId": chave, "cifrado": de_novo }),
            );
            let [ClientMessage::SendMessage { body, .. }] = &escritos(&mut ligacao)[..] else {
                panic!("o reenvio não saiu");
            };
            assert_eq!(body, &de_novo);

            let _ = atender(
                &mut ligacao,
                &mut chaves,
                "editar_mensagem",
                json!({ "message": 3, "body": "boa tarde", "cifrado": cifrado }),
            );
            let [ClientMessage::EditMessage { body, .. }] = &escritos(&mut ligacao)[..] else {
                panic!("a edição não saiu");
            };
            assert_eq!(body, &cifrado);
        }
    }

    /// Num servidor comum, nada muda: o claro sai, e o `cifrado` é ignorado.
    #[test]
    fn num_servidor_comum_o_envio_e_o_de_sempre() {
        let mut ligacao = dentro();
        let mut chaves = DaPagina::nova(SEMENTE);
        let _ = atender(
            &mut ligacao,
            &mut chaves,
            "send_message",
            json!({ "channel": 1, "body": " oi ", "cifrado": "cego1:xx" }),
        );
        let [ClientMessage::SendMessage { body, .. }] = &escritos(&mut ligacao)[..] else {
            panic!("não saiu");
        };
        assert_eq!(body, "oi");
    }

    /// **O anexo num servidor cego** sobe com o nome e o tipo neutros, e o
    /// corpo tem de ser cego.
    #[test]
    fn o_anexo_num_servidor_cego_sobe_com_o_nome_e_o_tipo_neutros() {
        let mut ligacao = dentro();
        let mut chaves = DaPagina::nova(SEMENTE);
        cega(&mut ligacao);
        let args = |body: &str| {
            json!({ "channel": 1, "body": body, "nome": "férias.jpg", "tipo": "image/jpeg",
                    "tamanho": 100, "hash": "ab".repeat(32) })
        };
        let recusa = ligacao
            .atender("cabecalho_do_anexo", &args("legenda"), &mut chaves, 0)
            .unwrap();
        assert_eq!(recusa.err(), Some(json!("ServidorCego")));
        let feito = atender(
            &mut ligacao,
            &mut chaves,
            "cabecalho_do_anexo",
            args(&corpo_da_maria(1, "")),
        );
        let fluxo: Vec<u8> = serde_json::from_value(feito.resposta["cabecalho"].clone()).unwrap();
        let mut leitor = Desenquadrador::default();
        leitor.empurrar(&fluxo[1..]);
        let quadro = leitor.proximo().unwrap().unwrap();
        let cabecalho: seele_proto::attachment::AttachmentHeader = decode(&quadro).unwrap();
        assert_eq!(cabecalho.file_name, seele_proto::cego::NOME_NEUTRO);
        assert_eq!(cabecalho.declared_type, seele_proto::cego::TIPO_NEUTRO);
        assert!(!String::from_utf8_lossy(&fluxo).contains("férias"));
    }

    /// **A trancada sai, volta aberta e conta a menção.** A mensagem cega
    /// chega trancada (corpo vazio, `"cego": {"trancada": true}`), a página a
    /// lê em `cego_trancadas` com o autor e o canal, abre fora e devolve em
    /// `cego_abertas`; a que não abre fica `nao_abriu`.
    #[test]
    fn a_trancada_sai_volta_aberta_e_a_que_nao_abre_fica_marcada() {
        let mut ligacao = dentro();
        let mut chaves = DaPagina::nova(SEMENTE);
        cega(&mut ligacao);
        let _ = atender(
            &mut ligacao,
            &mut chaves,
            "open_channel",
            json!({ "channel": 1 }),
        );
        let _ = escritos(&mut ligacao);
        for (id, texto) in [(11, "oi @marcela"), (12, "torta")] {
            let _ = ligacao.chegou(&do_servidor(&ServerMessage::MessageReceived {
                channel: ChannelId(1),
                id: MessageId(id),
                author: PersonId(8),
                at_seconds: 1,
                author_nickname: "maria".into(),
                body: corpo_da_maria(1, texto),
                replies_to: None,
                client_message_id: None,
                attachment: None,
            }));
        }
        let conversa = atender(&mut ligacao, &mut chaves, "messages", json!({}));
        assert_eq!(conversa.resposta[0]["body"], "");
        assert_eq!(
            conversa.resposta[0]["cego"],
            json!({ "trancada": true, "nao_abriu": false })
        );

        let link = atender(
            &mut ligacao,
            &mut chaves,
            "cego_link_do_convite",
            json!({ "endereco": "casa.exemplo:8383", "impressao": "ab".repeat(32), "token": "TOK",
                    "segredo": seele_proto::cego::segredo_para_o_link(&[5; 32]) }),
        );
        let lido = seele_proto::uri::analisar(link.resposta.as_str().unwrap()).unwrap();
        assert_eq!(lido.token.as_deref(), Some("TOK"));
        assert_eq!(lido.segredo_cego.map(|s| s.0), Some([5; 32]));
        // **Quem entrou pelo link curto** (`#CÓDIGO`): o convite é o curto, e
        // se lê, e a forma do navegador dele também.
        let curto = atender(
            &mut ligacao,
            &mut chaves,
            "cego_link_do_convite",
            json!({ "endereco": "#7JYFP-0GJV9-SRZ2E-1AVFY", "impressao": "ab".repeat(32),
                    "token": "TOK", "segredo": seele_proto::cego::segredo_para_o_link(&[5; 32]) }),
        );
        let curto = curto.resposta.as_str().unwrap().to_owned();
        let lido = seele_proto::uri::convite_curto_do_texto(&curto)
            .unwrap()
            .unwrap();
        assert_eq!(lido.segredo_cego.map(|s| s.0), Some([5; 32]));
        let do_navegador = atender(
            &mut ligacao,
            &mut chaves,
            "cego_link_do_navegador",
            json!({ "link": curto }),
        );
        let do_navegador = do_navegador.resposta.as_str().unwrap().to_owned();
        let lido = seele_proto::uri::link_curto_do_texto(
            &do_navegador,
            seele_proto::uri::ORIGEM_DO_NAVEGADOR,
        )
        .unwrap()
        .unwrap();
        assert_eq!(lido.token.as_deref(), Some("TOK"));
        assert_eq!(lido.segredo_cego.map(|s| s.0), Some([5; 32]));
        let canal = atender(
            &mut ligacao,
            &mut chaves,
            "cego_canal_de",
            json!({ "message": 12 }),
        );
        assert_eq!(canal.resposta, json!(1));
        let nenhum = atender(
            &mut ligacao,
            &mut chaves,
            "cego_canal_de",
            json!({ "message": 99 }),
        );
        assert_eq!(nenhum.resposta, Value::Null);
        let lidas = atender(&mut ligacao, &mut chaves, "cego_trancadas", json!({}));
        assert_eq!(lidas.resposta["eu"], 7);
        assert_eq!(lidas.resposta["cego"], true);
        let trancadas = lidas.resposta["trancadas"].as_array().unwrap().clone();
        assert_eq!(trancadas.len(), 2);
        assert_eq!(trancadas[0]["autor"], 8);
        assert_eq!(trancadas[0]["canal"], 1);

        let feito = atender(
            &mut ligacao,
            &mut chaves,
            "cego_abertas",
            json!({
                "abertas": [{ "canal": 1, "id": 11, "corpo": trancadas[0]["corpo"], "texto": "oi @marcela", "anexo": null }],
                "nao_abriram": [{ "canal": 1, "id": 12, "corpo": trancadas[1]["corpo"] }],
            }),
        );
        assert_eq!(feito.resposta, json!(true));
        assert!(feito.eventos.contains(&json!("MessagesChanged")));
        let conversa = atender(&mut ligacao, &mut chaves, "messages", json!({}));
        assert_eq!(conversa.resposta[0]["body"], "oi @marcela");
        assert_eq!(conversa.resposta[0]["mentions_me"], true);
        assert_eq!(
            conversa.resposta[1]["cego"],
            json!({ "trancada": false, "nao_abriu": true })
        );
        // Uma abertura com o corpo errado (editada no meio) não vale.
        let nada = atender(
            &mut ligacao,
            &mut chaves,
            "cego_abertas",
            json!({ "abertas": [{ "canal": 1, "id": 11, "corpo": "cego1:outro", "texto": "x", "anexo": null }] }),
        );
        assert_eq!(nada.resposta, json!(false));
        assert!(
            atender(&mut ligacao, &mut chaves, "cego_trancadas", json!({})).resposta["trancadas"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }

    /// O espelho do chaveiro chega ao retrato, e o `cego_mandar` só leva as
    /// mensagens cegas.
    #[test]
    fn o_espelho_vai_ao_retrato_e_so_as_cegas_saem_pelo_cego_mandar() {
        let mut ligacao = dentro();
        let mut chaves = DaPagina::nova(SEMENTE);
        cega(&mut ligacao);
        let feito = atender(
            &mut ligacao,
            &mut chaves,
            "cego_chaves",
            json!({ "tem_a_chave": true, "epoca": 1, "epocas": [1], "criou_a_primeira": true }),
        );
        assert!(feito.eventos.contains(&json!("ServerChanged")));
        let retrato = serde_json::to_value(ligacao.sessao().unwrap().retrato()).unwrap();
        assert_eq!(retrato["cego"]["tem_a_chave"], true);
        assert_eq!(retrato["cego"]["aviso_ao_dono"], true);
        let _ = atender(&mut ligacao, &mut chaves, "cego_dispensar_aviso", json!({}));
        let retrato = serde_json::to_value(ligacao.sessao().unwrap().retrato()).unwrap();
        assert_eq!(retrato["cego"]["aviso_ao_dono"], false);

        let _ = atender(
            &mut ligacao,
            &mut chaves,
            "cego_mandar",
            json!({ "mensagem": "CegoPedirRemetente" }),
        );
        assert_eq!(
            escritos(&mut ligacao),
            vec![ClientMessage::CegoPedirRemetente]
        );
        // As outras três, no JSON que o chaveiro escreve (o do `ClientMessage`).
        let envelope = seele_proto::cego::EnvelopeDaChave {
            para: PersonId(8),
            epoca: 2,
            selado: vec![9; seele_proto::cego::BYTES_DO_SELADO],
        };
        let cegas = vec![
            ClientMessage::CegoNovaEpoca {
                epoca: 2,
                envelopes: vec![envelope.clone()],
            },
            ClientMessage::CegoEntregar {
                envelopes: vec![envelope],
            },
            ClientMessage::CegoCriarConvite {
                observacao: "tia".into(),
                entra_direto: true,
                envelope: vec![3; 12 + 36 + 16],
            },
            ClientMessage::CegoRegistrar {
                registros: vec![seele_proto::quem_tem_a_chave::RegistroDaChave {
                    epoca: 2,
                    para: PersonId(8),
                    identidade_para: vec![1; 32],
                    material_para: vec![2; seele_proto::cego::BYTES_DO_MATERIAL],
                    nome_para: "tia".into(),
                    por: PersonId(1),
                    identidade_por: vec![3; 32],
                    quando: 1_796_300_000,
                    resumo: vec![4; 32],
                    assinatura: vec![5; 64],
                }],
            },
        ];
        for cega in &cegas {
            let _ = atender(
                &mut ligacao,
                &mut chaves,
                "cego_mandar",
                json!({ "mensagem": serde_json::to_value(cega).unwrap() }),
            );
        }
        assert_eq!(escritos(&mut ligacao), cegas);
        let recusa = ligacao
            .atender(
                "cego_mandar",
                &json!({ "mensagem": { "Ping": { "timestamp": 1 } } }),
                &mut chaves,
                0,
            )
            .unwrap();
        assert!(recusa.is_err());
        assert!(escritos(&mut ligacao).is_empty());

        // A lista conferida vai ao retrato, e `null` a tira.
        let lista = seele_proto::quem_tem_a_chave::ListaConferida {
            pessoas: vec![],
            sumidas: vec![],
            duas_origens: false,
            codigo: "0000 0000 0000 0000".into(),
            alarmes: 0,
            para_conferir: 0,
        };
        let feito = atender(
            &mut ligacao,
            &mut chaves,
            "cego_lista",
            json!({ "lista": lista }),
        );
        assert!(feito.eventos.contains(&json!("ServerChanged")));
        let retrato = serde_json::to_value(ligacao.sessao().unwrap().retrato()).unwrap();
        assert_eq!(retrato["cego"]["lista"]["codigo"], "0000 0000 0000 0000");
        let _ = atender(
            &mut ligacao,
            &mut chaves,
            "cego_lista",
            json!({ "lista": null }),
        );
        let retrato = serde_json::to_value(ligacao.sessao().unwrap().retrato()).unwrap();
        assert!(retrato["cego"]["lista"].is_null());
    }

    /// O envelope do pedido vai ao `Hello` no formato do `cego::material`, e
    /// o torto é recusado antes de discar.
    #[test]
    fn o_material_do_pedido_vai_ao_hello() {
        let pedido = |publica: &str| {
            json!({ "apelido": "ana", "chave_publica": "05".repeat(32), "impressao": "07".repeat(32),
                    "impressao_dtls": "08".repeat(32),
                    "envelope": { "publica": publica, "assinatura": "02".repeat(64) } })
            .to_string()
        };
        assert!(Pedido::de_json(&pedido("0102")).is_err());
        let mut ligacao =
            Ligacao::abrir(Pedido::de_json(&pedido(&"01".repeat(32))).unwrap()).unwrap();
        let [ClientMessage::Hello { material_e2ee, .. }] = &escritos(&mut ligacao)[..] else {
            panic!("o Hello não saiu");
        };
        assert_eq!(
            material_e2ee.as_deref(),
            Some(&seele_proto::cego::material(&[1; 32], &[2; 64])[..])
        );
    }
}
