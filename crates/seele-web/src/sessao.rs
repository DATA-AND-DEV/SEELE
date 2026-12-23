//! A sessão do navegador: o `Room` do `seele-sessao`, dobrado pelas mesmas
//! mensagens que o desktop dobra, e o retrato montado pela mesma projeção
//! (`seele_sessao::retrato`). Tarefa 2.2 da F4, fase 2.
//!
//! **A entrada é o `adopt`, e não o `apply(Session)`.** É o que o `connect` do
//! desktop faz com a sessão que o aperto de mão entregou, e foi o segundo
//! achado da medida da 2.2 (`spikes/snapshot-no-wasm/`): dobrada como uma
//! mensagem qualquer, a `Session` não leva o apelido digitado, e a própria
//! pessoa aparece como «pessoa N».
//!
//! O aperto de mão em si é da sessão pelo navegador (Tarefa 2.6). Esta parte
//! começa com a `SessionInfo` na mão, e a conformidade dos dois produtores
//! (`dois_produtores_de_snapshot.rs`) a confere contra o desktop, mensagem a
//! mensagem.

use std::collections::BTreeMap;

use seele_proto::control::{decode_da_lista, Lido, ServerMessage};
use seele_proto::ids::ScreenId;
use seele_sessao::dobra::{self, Contador, Efeito};
use seele_sessao::retrato::{
    assistida_no_retrato, falas_da_minha_sala, foto_da_sala, LimitesDeTela, RetratoDaSala,
    TelaLigada,
};
use seele_sessao::state::Room;
use seele_sessao::SessionInfo;
use serde_json::{json, Value};

use crate::{DoServidor, ErroDaPonte};

/// Os números do retrato que **quem dobra** conta (a fase 2 da 2.2 os chamou
/// assim): a casca os relê para saber se algo mudou desde a última vez. A FFI
/// conta os mesmos, nos mesmos instantes, e a conformidade dos dois produtores
/// de eventos (`dois_produtores_de_eventos.rs`) confere.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Contados {
    /// Sobe no `ServerIconChanged`.
    pub icon_revision: u64,
    /// Sobe no `PersonIconChanged`.
    pub person_icons_revision: u64,
    /// Sobe quando a conversa muda.
    pub messages_revision: u64,
    /// Sobe quando os membros mudam, antes do `RosterChanged`.
    pub fora_do_ar_revision: u64,
}

impl Contados {
    /// Sobe o número que a dobra mandou subir.
    pub fn subir(&mut self, contador: Contador) {
        let numero = match contador {
            Contador::RetratoDoServidor => &mut self.icon_revision,
            Contador::RetratosDasPessoas => &mut self.person_icons_revision,
            Contador::Conversa => &mut self.messages_revision,
            Contador::ForaDoAr => &mut self.fora_do_ar_revision,
        };
        *numero += 1;
    }

    /// Os quatro, com os nomes de campo do `Snapshot`.
    #[must_use]
    pub fn em_json(&self) -> Value {
        json!({
            "icon_revision": self.icon_revision,
            "person_icons_revision": self.person_icons_revision,
            "messages_revision": self.messages_revision,
            "fora_do_ar_revision": self.fora_do_ar_revision,
        })
    }
}

/// O número de leitura das telas abertas pela nuvem: acima de todo `u32`
/// das alças dos fluxos do servidor.
const LEITURA_DA_NUVEM: u64 = 1 << 40;

/// A transmissão que esta pessoa escolheu, nos três estados do
/// `EscolhaDeTela` da FFI: o «ninguém escolheu» e o «escolheu nenhuma» dão o
/// mesmo retrato, e só se distinguem no que o `assistir(false)` faz.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EscolhaDeTela {
    /// Ninguém escolheu nada ainda, ou a escolhida acabou.
    NinguemEscolheu,
    /// A pessoa escolheu não assistir.
    Nenhuma,
    /// Esta.
    Esta(ScreenId),
}

impl EscolhaDeTela {
    /// A tela, quando há uma.
    #[must_use]
    pub const fn tela(self) -> Option<ScreenId> {
        match self {
            Self::Esta(tela) => Some(tela),
            Self::NinguemEscolheu | Self::Nenhuma => None,
        }
    }
}

/// O que o navegador sabe da sala, e as duas escolhas desta ponta que o
/// retrato precisa.
#[derive(Debug)]
pub struct Sessao {
    pub(crate) room: Room,
    /// O apelido digitado ao conectar, para antes de o roster conhecer esta
    /// pessoa.
    apelido: String,
    pub(crate) escolha: EscolhaDeTela,
    /// A transmissão que o servidor ligou sozinho, à parte da escolha: a mesma
    /// regra da FFI ([`TelaLigada`]). O fluxo de tela que abre e fecha chega
    /// por [`Self::ouvir_o_fluxo`].
    pub(crate) tela_ligada: TelaLigada,
    /// As voltas do enlace desta sessão, de um em um a partir de 1 (a geração
    /// do carimbo da FFI): sobe em cada [`Self::caiu`]. Uma tela ligada noutra
    /// volta não aparece no retrato desta.
    voltas: u64,
    pedido: Option<LimitesDeTela>,
    pub(crate) contados: Contados,
    /// Quantas entradas em sala esta conexão pediu: o número do `Ping` marcado
    /// que vai atrás de cada uma (`seele_sessao::assento`), contado como o
    /// motor do desktop conta, de um em um a partir de 1.
    pub(crate) entradas_pedidas: u64,
    /// O volume que esta pessoa escolheu para cada outra, pelo apelido (o
    /// `set_volume` do desktop): sem distinguir maiúsculas, até 400%.
    pub(crate) volumes: BTreeMap<String, u16>,
    /// Os canais cujo peso foi pedido e ainda não veio, na ordem do pedido: o
    /// `pending_weights` da FFI. O `ChannelWeighed` responde todos de um canal;
    /// a recusa do pedido responde o primeiro.
    pub(crate) pesos_pendentes: std::collections::VecDeque<seele_proto::ids::ChannelId>,
    /// As pendentes que a volta repete, na ordem e no compasso do desktop: a
    /// `Repeticao` do `seele_sessao::volta`, no relógio da página.
    pub(crate) repeticao: Repeticao<Duration>,
    /// A busca do buraco do histórico do canal aberto, enquanto ela anda: a
    /// `Buraco` do desktop, página por página, com as cercas.
    pub(crate) buraco: Option<Buraco<Duration>>,
    /// De onde os carimbos da próxima busca contam, levado de uma busca para a
    /// outra: um `Pong` velho não fecha uma página nova.
    pub(crate) carimbos_do_buraco: u64,
    /// Os `Ping` de rotina desta conexão, de um em um a partir de 1, como o
    /// `send_ping` do desktop: o `Pong` deles diz à bateria que o enlace vive.
    pub(crate) pings: u64,
}

use std::time::Duration;

use seele_proto::control::ClientMessage;
use seele_sessao::volta::{Buraco, Parada, Passo as PassoDoBuraco, Repeticao, Repetir};

/// O que a página escolheu e a volta repete ao servidor: o mudo e o isolamento
/// (o motor do desktop os lembra; aqui a página os guarda).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Escolhas {
    /// O microfone mudo.
    pub mudo: bool,
    /// O isolamento total.
    pub isolado: bool,
    /// O computador dormiu desde a queda: a volta não refaz a sala.
    pub dormiu: bool,
}

/// O volume mais alto que se escolhe para alguém: o `VOLUME_MAXIMO` da FFI.
pub const VOLUME_MAXIMO: u16 = 400;

impl Sessao {
    /// A sessão que o aperto de mão entregou, adotada como o desktop a adota.
    #[must_use]
    pub fn adotar(sessao: &SessionInfo, apelido: &str) -> Self {
        let mut room = Room::new();
        room.adopt(sessao, apelido);
        Self {
            room,
            apelido: apelido.to_owned(),
            escolha: EscolhaDeTela::NinguemEscolheu,
            tela_ligada: TelaLigada::default(),
            voltas: 1,
            pedido: None,
            contados: Contados::default(),
            entradas_pedidas: 0,
            volumes: BTreeMap::new(),
            pesos_pendentes: std::collections::VecDeque::new(),
            repeticao: Repeticao::default(),
            buraco: None,
            // O mesmo começo do laço da FFI.
            carimbos_do_buraco: 1,
            pings: 0,
        }
    }

    /// **Uma mensagem do servidor, dobrada, e os eventos que a casca recebe**,
    /// no JSON do `seele_ffi::Event`: a mesma função do `fold` da FFI
    /// (`seele_sessao::dobra::dobrar`), com os contadores subindo antes do
    /// aviso (a casca relê o número quando o evento chega), e cada evento
    /// serializado como veio. O que é desta ponta fica aqui: o volume
    /// escolhido de quem trocou de nome, as escolhas de tela e as recusas de
    /// transferência, drenadas no fim.
    ///
    /// O `ModReply` e o `ModAviso` não são estado da sala: vão direto à casca,
    /// sem passar pelo `Room`, como na FFI.
    pub fn dobrar_com_eventos(&mut self, mensagem: &ServerMessage) -> Vec<Value> {
        let mut eventos = Vec::new();
        for efeito in dobra::dobrar(&mut self.room, mensagem) {
            match efeito {
                // O volume escolhido segue quem trocou de nome, como no
                // `dobrar_no_room` da FFI.
                Efeito::Renomeou { antes, agora } => self.renomear_volume(&antes, &agora),
                // A malha do ADR 0036 é do áudio do app: a página não encolhe
                // o próprio microfone pela perda que o servidor contou.
                Efeito::PerdeuNaSubida { .. } => {}
                Efeito::Sobe(contador) => self.contados.subir(contador),
                Efeito::TelasAndaram { a_propria_saiu } => {
                    // As duas escolhas desta ponta seguem a sala, como as da
                    // FFI: o teto pedido some com a transmissão própria, e a
                    // tela escolhida, com a transmissão dela.
                    if a_propria_saiu {
                        self.pedido = None;
                    }
                    if self
                        .escolha
                        .tela()
                        .is_some_and(|escolhida| !self.room.telas.contains_key(&escolhida))
                    {
                        self.escolha = EscolhaDeTela::NinguemEscolheu;
                    }
                    // E a que o servidor ligou também morre com a transmissão.
                    self.tela_ligada.esquecer_se_saiu(&self.room);
                }
                // Serializar o evento não falha (nenhum mapa de chave não
                // textual, nenhum número fora do JSON); o `Null` só fecha o tipo.
                Efeito::Evento(evento) => {
                    eventos.push(serde_json::to_value(evento).unwrap_or(Value::Null));
                }
            }
        }
        eventos.extend(self.transferencias());
        eventos
    }

    /// **As recusas de transferência que o servidor mandou**, drenadas do
    /// `Room` depois de cada mensagem, como o laço da conexão do desktop faz
    /// (`drain_transfers`): cada uma vira o `TransferChanged` que a casca ouve.
    fn transferencias(&mut self) -> Vec<Value> {
        use seele_sessao::state::TransferNotice;
        self.room
            .transfers
            .drain(..)
            .map(|aviso| {
                let transfer = match aviso {
                    TransferNotice::Refused {
                        client_message_id,
                        reason,
                    } => json!({
                        "kind": "RefusedBecause",
                        "client_message_id": client_message_id.get(),
                        "reason": reason,
                    }),
                    TransferNotice::Unavailable { attachment, reason } => json!({
                        "kind": "Unavailable",
                        "attachment": attachment.get(),
                        "reason": reason,
                    }),
                    TransferNotice::VolumeRecusado { token, motivo } => json!({
                        "kind": "VolumeRecusado",
                        "token": token,
                        "motivo": motivo,
                    }),
                };
                json!({ "TransferChanged": { "transfer": transfer } })
            })
            .collect()
    }

    /// Senta a pessoa numa sala, sem pedir nada ao servidor: para os testes que
    /// comparam esta ponta com a do desktop a partir de uma sala.
    #[doc(hidden)]
    pub fn entrar_na_sala(&mut self, sala: seele_proto::ids::VoiceRoomId) {
        self.room.enter_voice_room(sala);
    }

    /// Os números que quem dobra conta.
    #[must_use]
    pub const fn contados(&self) -> Contados {
        self.contados
    }

    /// Uma mensagem do servidor, dobrada no `Room`.
    pub fn dobrar(&mut self, mensagem: &ServerMessage) {
        let _ = self.room.apply(mensagem);
    }

    /// Um quadro do servidor, como ele chega pelo fio: lido pelo mesmo
    /// decodificador da página, dobrado no `Room`, e devolvido à casca em JSON.
    ///
    /// Uma variante desconhecida é pulada, e não dobrada, como no desktop.
    ///
    /// # Errors
    ///
    /// Os de [`crate::decodificar_do_servidor`]: o carimbo de outra versão, o
    /// quadro torto e o grande demais.
    pub fn dobrar_quadro(&mut self, quadro: &[u8]) -> Result<DoServidor, ErroDaPonte> {
        match decode_da_lista::<ServerMessage>(quadro).map_err(ErroDaPonte::Fio)? {
            Lido::Mensagem(mensagem) => {
                self.dobrar(&mensagem);
                serde_json::to_string(&mensagem)
                    .map(DoServidor::Mensagem)
                    .map_err(|e| ErroDaPonte::Json(e.to_string()))
            }
            Lido::Desconhecida { ordinal } => Ok(DoServidor::Desconhecida { ordinal }),
        }
    }

    /// A transmissão que esta pessoa escolheu assistir.
    pub fn escolher_tela(&mut self, escolha: EscolhaDeTela) {
        self.escolha = escolha;
    }

    /// O `Room`, para quem lê o que o retrato não leva (a conversa, o FORA DO
    /// AR, as imagens).
    #[must_use]
    pub const fn room(&self) -> &Room {
        &self.room
    }

    /// Guarda o volume de alguém pelo apelido, no lugar do que havia com o
    /// mesmo nome em outra caixa: o `guardar_volume` da FFI.
    pub(crate) fn guardar_volume(&mut self, apelido: &str, percent: u16) {
        self.volumes
            .retain(|guardado, _| !guardado.eq_ignore_ascii_case(apelido));
        self.volumes
            .insert(apelido.to_owned(), percent.min(VOLUME_MAXIMO));
    }

    fn renomear_volume(&mut self, antes: &str, agora: &str) {
        let Some(dela) = self
            .volumes
            .keys()
            .find(|guardado| guardado.eq_ignore_ascii_case(antes))
            .cloned()
        else {
            return;
        };
        if let Some(percent) = self.volumes.remove(&dela) {
            self.guardar_volume(agora, percent);
        }
    }

    /// Os volumes escolhidos, como o `volumes_locais` do desktop os devolve.
    #[must_use]
    pub const fn volumes(&self) -> &BTreeMap<String, u16> {
        &self.volumes
    }

    /// O ganho de cada voz que tem volume escolhido, pela SSRC de agora: o
    /// `ganhos_a_aplicar` da FFI. Quem voltou com outra SSRC volta com o
    /// mesmo ganho.
    #[must_use]
    pub fn ganhos(&self) -> Vec<(u32, f32)> {
        let mut ganhos: Vec<(u32, f32)> = self
            .volumes
            .iter()
            .filter_map(|(apelido, percent)| {
                self.room
                    .ssrc_of(apelido)
                    .map(|ssrc| (ssrc.0, f32::from((*percent).min(VOLUME_MAXIMO)) / 100.0))
            })
            .collect();
        ganhos.sort_by_key(|(ssrc, _)| *ssrc);
        ganhos
    }

    /// **A volta**: a sessão nova por cima da sala velha, e o que o motor do
    /// desktop restabelece (`restabelecer`, e o `readotar_na_volta` da FFI).
    ///
    /// O `adopt` guarda a conversa, as pendentes e o canal aberto, e o assento
    /// que o servidor resgatou. Por cima vem o pedido: a sala em que a pessoa
    /// estava (sem senha, com o `Ping` marcado da conexão nova, contando de
    /// novo de 1) ou a saída; o canal aberto, e a primeira página da busca do
    /// buraco (a `Buraco` do desktop, com a cerca); o mudo e o isolamento
    /// escolhidos. As pendentes entram na fila da repetição, no relógio `agora`
    /// da página.
    pub(crate) fn readotar(
        &mut self,
        info: &SessionInfo,
        escolhas: Escolhas,
        agora: Duration,
    ) -> Vec<ClientMessage> {
        if escolhas.dormiu {
            self.room.dormiu();
        }
        let desejada = self.room.current_voice_room;
        let canal = self.room.current_channel;
        let apelido = self.apelido.clone();
        self.room.adopt(info, &apelido);
        self.entradas_pedidas = 0;
        self.pings = 0;
        let mut saida = Vec::new();
        if let Some(sala) = desejada {
            saida.push(ClientMessage::EnterVoiceRoom {
                voice_room: sala,
                password: None,
            });
            self.entradas_pedidas = 1;
            saida.push(ClientMessage::Ping {
                timestamp: seele_sessao::assento::carimbo_da_entrada(1),
            });
            self.room.enter_voice_room(sala);
        } else {
            // **Sempre**, e não só com o assento no retrato: quem saiu da sala no
            // meio da queda, ou dormiu nela, já não o tem aqui, e o servidor que
            // guardou a cadeira a devolveu a esta conexão. Sem cadeira, a saída
            // não faz nada lá, nem é anunciada.
            saida.push(ClientMessage::LeaveVoiceRoom);
            self.room.leave_voice_room();
        }
        if let Some(canal) = canal {
            saida.push(ClientMessage::JoinChannel { channel: canal });
        }
        if let Some(velho) = self.buraco.take() {
            self.carimbos_do_buraco = velho.sequencia();
        }
        if let Some((buraco, pagina)) = Buraco::abrir(&self.room, self.carimbos_do_buraco, agora) {
            self.buraco = Some(buraco);
            saida.extend(pagina_do_buraco(&pagina));
        }
        if escolhas.mudo {
            saida.push(ClientMessage::SetMuted(true));
        }
        if escolhas.isolado {
            saida.push(ClientMessage::SetTotalIsolation(true));
        }
        self.repeticao.na_volta(&self.room, agora);
        saida
    }

    /// O enlace caiu: o que estava saindo fica sem resposta (o
    /// `envios_sem_resposta` da FFI), a fila da repetição de uma volta
    /// anterior é esquecida, e a busca do buraco para (a próxima volta abre
    /// outra, contando os carimbos de onde esta parou).
    pub(crate) fn caiu(&mut self, eventos: &mut Vec<Value>) {
        if self.room.envios_sem_resposta() {
            self.a_conversa_mudou(eventos);
        }
        self.repeticao.esquecer();
        if let Some(velho) = self.buraco.take() {
            self.carimbos_do_buraco = velho.sequencia();
        }
        // Os pesos pedidos à conexão que caiu não vão ter resposta dela: quem
        // os esperava fica sabendo pela página (`null`, como no fim).
        self.pesos_pendentes.clear();
        // A volta seguinte é outra geração: a tela ligada antes da queda não
        // aparece no retrato dela.
        self.voltas = self.voltas.saturating_add(1);
        self.tela_ligada.nova_geracao();
    }

    /// **A imagem de uma tela que abriu ou fechou pela nuvem** (N7): entra
    /// na tela ligada como a leitura de um fluxo, com um número de leitura
    /// que nenhum fluxo do servidor tem (eles são `u32`).
    pub(crate) fn nuvem_tela(&mut self, tela: ScreenId, aberta: bool) {
        if aberta {
            self.tela_ligada
                .abriu(&self.room, tela, self.voltas, LEITURA_DA_NUVEM);
        } else {
            let _ = self.tela_ligada.fechou(tela, LEITURA_DA_NUVEM);
        }
    }

    /// A transmissão que esta sessão assiste: a escolhida, ou, sem escolha, a
    /// que está ligada nesta volta do enlace.
    #[must_use]
    pub fn tela_assistida(&self) -> Option<ScreenId> {
        match self.escolha {
            EscolhaDeTela::Esta(tela) => Some(tela),
            EscolhaDeTela::Nenhuma => None,
            EscolhaDeTela::NinguemEscolheu => self.tela_ligada.agora(self.voltas),
        }
    }

    /// **A transmissão que o servidor ligaria sozinho**, para a página pedir
    /// pela nuvem: sem escolha e sem nenhuma ligada, a primeira de outra
    /// pessoa na sala de voz confirmada.
    #[must_use]
    pub fn tela_padrao_da_nuvem(&self) -> Option<ScreenId> {
        if self.escolha != EscolhaDeTela::NinguemEscolheu
            || self.tela_ligada.agora(self.voltas).is_some()
        {
            return None;
        }
        let sala = self.room.sala_confirmada()?;
        self.room
            .telas
            .values()
            .find(|tela| tela.voice_room == sala && Some(tela.person) != self.room.me)
            .map(|tela| tela.screen)
    }

    /// **Os passos de um fluxo do servidor, para a tela ligada**: o
    /// `ScreenOpened` de uma leitura grava a tela que o servidor ligou, e o
    /// `ScreenClosed` só a apaga se for o fim **desta** leitura. A identidade
    /// da leitura é a alça do fluxo (`fluxo_novo`), como o número de leitura do
    /// `Aviso::TelaAbriu` do desktop. É o braço `TelaAbriu`/`TelaFechou` do
    /// laço da FFI.
    pub fn ouvir_o_fluxo(&mut self, passos: &[crate::fluxos::Passo], leitura: u32) {
        let tela_de = |evento: &Value, nome: &str| {
            evento
                .get(nome)
                .and_then(|corpo| corpo.get("screen"))
                .and_then(Value::as_u64)
                .and_then(|tela| u32::try_from(tela).ok())
                .map(ScreenId)
        };
        for passo in passos {
            let crate::fluxos::Passo::Evento(evento) = passo else {
                continue;
            };
            if let Some(tela) = tela_de(evento, "ScreenOpened") {
                self.tela_ligada
                    .abriu(&self.room, tela, self.voltas, u64::from(leitura));
            } else if let Some(tela) = tela_de(evento, "ScreenClosed") {
                let _ = self.tela_ligada.fechou(tela, u64::from(leitura));
            }
        }
    }

    /// **Uma mensagem do servidor, para a busca do buraco**: a página que ela
    /// fecha pede a seguinte, ou a busca para. O que sai ao fio, e o aviso da
    /// parada (para o console da página, como o `seele.log` do desktop).
    pub(crate) fn buraco_ouviu(
        &mut self,
        mensagem: &ServerMessage,
        agora: Duration,
    ) -> (Vec<ClientMessage>, Option<Value>) {
        match self
            .buraco
            .as_mut()
            .and_then(|buraco| buraco.ouvir(mensagem, agora))
        {
            Some(passo) => self.seguir_o_buraco(passo),
            None => (Vec::new(), None),
        }
    }

    /// **A vez do relógio**, a cada volta da página: a página do buraco que
    /// esperava, ou a cerca que não voltou; e as pendentes que a repetição
    /// solta agora, com a mesma chave, recusando a grande demais (o `repetir`
    /// do desktop). `agora_s` é a hora de uma pendente, em segundos desde 1970.
    pub(crate) fn vez(
        &mut self,
        agora: Duration,
        agora_s: i64,
        eventos: &mut Vec<Value>,
    ) -> (Vec<ClientMessage>, Option<Value>) {
        let (mut saida, aviso) = match self.buraco.as_mut().and_then(|buraco| buraco.vez(agora)) {
            Some(passo) => self.seguir_o_buraco(passo),
            None => (Vec::new(), None),
        };
        let mut mudou = false;
        for chave in self.repeticao.vez(agora) {
            match seele_sessao::volta::repetir(&mut self.room, chave, agora_s) {
                Repetir::Mandar {
                    canal,
                    corpo,
                    responde_a,
                    chave,
                } => {
                    mudou = true;
                    saida.push(ClientMessage::SendMessage {
                        channel: canal,
                        body: corpo,
                        replies_to: responde_a,
                        client_message_id: chave,
                    });
                }
                Repetir::Recusada => mudou = true,
                Repetir::Nada => {}
            }
        }
        if mudou {
            self.a_conversa_mudou(eventos);
        }
        (saida, aviso)
    }

    /// O que a busca mandou: a página, ou a parada, dita.
    fn seguir_o_buraco(&mut self, passo: PassoDoBuraco) -> (Vec<ClientMessage>, Option<Value>) {
        match passo {
            PassoDoBuraco::Pedir(pagina) => {
                let aviso = pagina.de_novo.map(|por_que| {
                    json!({
                        "buraco": "de-novo",
                        "por_que": format!("{por_que:?}"),
                        "canal": pagina.canal.0,
                        "cursor": pagina.cursor.map(|cursor| cursor.0),
                    })
                });
                (pagina_do_buraco(&pagina).to_vec(), aviso)
            }
            PassoDoBuraco::Parou(parada) => {
                let Some(parado) = self.buraco.take() else {
                    return (Vec::new(), None);
                };
                self.carimbos_do_buraco = parado.sequencia();
                let aviso = json!({
                    "buraco": format!("{parada:?}"),
                    // As três que deixam um pedaço de fora, como os `warn` do
                    // `seguir` da FFI; as outras são o buraco que fechou.
                    "alerta": matches!(parada, Parada::Teto | Parada::SemResposta | Parada::Comeco),
                    "canal": parado.canal().0,
                    "paginas": parado.paginas(),
                    "cursor": parado.cursor().map(|cursor| cursor.0),
                });
                (Vec::new(), Some(aviso))
            }
        }
    }

    /// Sobe a revisão da conversa e diz à casca: o `messages_changed` da FFI.
    pub(crate) fn a_conversa_mudou(&mut self, eventos: &mut Vec<Value>) {
        self.contados.messages_revision += 1;
        eventos.push(json!("MessagesChanged"));
    }

    /// O teto que esta pessoa escolheu para a própria transmissão.
    pub fn pedir(&mut self, pedido: Option<LimitesDeTela>) {
        self.pedido = pedido;
    }

    /// O retrato da sala, com os nomes de campo do `Snapshot`.
    #[must_use]
    pub fn retrato(&self) -> RetratoDaSala {
        self.foto(None, |_| None).1
    }

    /// O retrato e a perda que o servidor contou (`UplinkLoss`), que o
    /// `Snapshot` leva na telemetria e não no retrato da sala.
    ///
    /// `eu` e `outros` são a fala que a voz da página mediu, como em
    /// [`falas_da_minha_sala`].
    #[must_use]
    pub fn foto(
        &self,
        eu: Option<bool>,
        outros: impl Fn(u32) -> Option<bool>,
    ) -> (Option<f32>, RetratoDaSala) {
        // A assistida é a escolhida, ou — sem escolha — a que o servidor ligou
        // nesta volta: a mesma conta da FFI (`assistida_no_retrato`).
        let escolhida = match self.escolha {
            EscolhaDeTela::Esta(tela) => Some(Some(tela)),
            EscolhaDeTela::Nenhuma => Some(None),
            EscolhaDeTela::NinguemEscolheu => None,
        };
        let assistida = assistida_no_retrato(escolhida, self.tela_ligada.agora(self.voltas));
        let mut foto = foto_da_sala(&self.room, assistida, self.pedido);
        foto.vestir_a_fala(&falas_da_minha_sala(&self.room, eu, outros));
        let perda = foto.loss_fraction;
        (perda, foto.retrato(|| self.apelido.clone()))
    }
}

/// Uma página do buraco no fio: o `historico_com_cerca` do enlace do desktop
/// — o `FetchHistory`, e logo atrás o `Ping` com o carimbo que a fecha.
fn pagina_do_buraco(pagina: &seele_sessao::volta::Pagina) -> [ClientMessage; 2] {
    [
        ClientMessage::FetchHistory {
            channel: pagina.canal,
            cursor: pagina.cursor,
            limit: pagina.limite,
        },
        ClientMessage::Ping {
            timestamp: pagina.carimbo,
        },
    ]
}

/// **A conversa do canal aberto, como a casca a lê**: o `messages_of` da FFI,
/// no JSON do `seele_ffi::Message`. As confirmadas na ordem guardada, e as
/// pendentes desta ponta no fim, nas mesmas linhas, com `id` zero e o autor
/// próprio. A conformidade (`dois_produtores_da_conversa.rs`) confere contra a
/// FFI.
#[must_use]
pub fn conversa_de(room: &Room) -> Vec<Value> {
    use seele_proto::control::AttachmentState;
    let Some(aberto) = room.current_channel else {
        return Vec::new();
    };
    let mut lista: Vec<Value> = room
        .mensagens_do_canal(aberto)
        .iter()
        .map(|mensagem| {
            let mut linha = json!({
                "id": mensagem.id.0,
                "channel": mensagem.channel.0,
                "author": mensagem.author.0,
                "author_nickname": mensagem.author_nickname,
                "at_seconds": mensagem.at_seconds,
                "body": mensagem.body,
                "replies_to": mensagem.replies_to.map(|pai| pai.0),
                "own": mensagem.own,
                "edited": mensagem.edited,
                "mentions_me": mensagem.mentions_me,
                "estado": "Confirmada",
                "client_message_id": mensagem.client_message_id.map(|chave| chave.get().to_string()),
                "attachment": mensagem.attachment.as_ref().map(|anexo| json!({
                    "id": anexo.id.get(),
                    "file_name": anexo.file_name,
                    "declared_type": anexo.declared_type,
                    "byte_size": anexo.byte_size,
                    "expired": anexo.state == AttachmentState::Expired,
                })),
            });
            // A vista de uma mensagem cega (ADR 0076), só nela: num servidor
            // comum o JSON fica o mesmo da FFI, campo a campo.
            if let (Some(vista), Some(objeto)) = (
                seele_sessao::sala_cega::vista_cega(mensagem),
                linha.as_object_mut(),
            ) {
                objeto.insert("cego".into(), json!(vista));
            }
            linha
        })
        .collect();
    let eu = room.me.map_or(0, |pessoa| pessoa.0);
    let meu_nome = room
        .me
        .and_then(|pessoa| room.people.get(&pessoa))
        .map_or_else(String::new, |pessoa| pessoa.nickname.clone());
    lista.extend(room.pendentes_do_canal(aberto).map(|pendente| {
        json!({
            "id": 0,
            "channel": pendente.channel.0,
            "author": eu,
            "author_nickname": meu_nome,
            "at_seconds": pendente.at_seconds,
            "body": pendente.body,
            "replies_to": pendente.replies_to.map(|pai| pai.0),
            "own": true,
            "edited": false,
            "mentions_me": false,
            "estado": estado_do_envio(&pendente.estado),
            "client_message_id": pendente.client_message_id.get().to_string(),
            "attachment": null,
        })
    }));
    lista
}

/// O `EstadoDoEnvio` da FFI: a recusa do servidor vira `Recusada`, com o
/// motivo no JSON do `MessageRefusal`, que tem os nomes do `MotivoDaRecusa`.
fn estado_do_envio(estado: &seele_sessao::state::EstadoDoEnvio) -> Value {
    use seele_sessao::state::EstadoDoEnvio;
    match estado {
        EstadoDoEnvio::Enviando => json!("Enviando"),
        EstadoDoEnvio::SemResposta => json!("SemResposta"),
        EstadoDoEnvio::Falhou(motivo) => json!({ "Recusada": motivo }),
    }
}

/// O FORA DO AR, como a casca o lê: `[{id, nickname}]`, na ordem do `Room`.
#[must_use]
pub fn fora_do_ar_de(room: &Room) -> Vec<Value> {
    room.fora_do_ar()
        .into_iter()
        .map(|(id, nickname)| json!({ "id": id.0, "nickname": nickname }))
        .collect()
}
