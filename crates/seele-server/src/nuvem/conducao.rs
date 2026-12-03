//! **A condução da nuvem** (ADR 0075): a regra inteira, sem rede e sem
//! relógio próprio. Recebe [`Evento`]s — da sessão de cada membro, das
//! respostas da API do SFU, do tique — e devolve [`Efeito`]s: mensagens a
//! mandar a um membro e chamadas à API. Quem executa é o ator
//! ([`super::Nuvem`]).
//!
//! # O que cada membro assina sai de uma conta, e não de uma fila
//!
//! A cada evento, a condução recalcula o que cada membro **deveria** assinar
//! ([`Conducao::desejadas`]) e compara com o que ele assina: o que sobra é
//! fechado, o que falta é assinado. Entrar e sair de sala, pedir e largar uma
//! tela, perder e ganhar a permissão de falar, alguém sair do servidor — tudo
//! vira a mesma conta. Uma fila de «assine isto», «feche aquilo» erraria na
//! primeira corrida entre duas mudanças.
//!
//! # Uma coisa de cada vez por membro
//!
//! A sessão de um membro no SFU é uma conexão WebRTC: uma renegociação no
//! meio de outra é recusada (a Cloudflare responde 406). Por isso cada membro
//! tem no máximo **uma** coisa em aberto ([`Ocupacao`]): uma chamada à API, um
//! `NuvemAssinar` esperando a `NuvemResposta`, ou a vez de oferecer dada a ele.
//! O que chega enquanto isso espera (`NuvemAbrir` fica guardado, o pedido de
//! vez também; as assinaturas saem da conta seguinte).
//!
//! # A vez de oferecer (N11)
//!
//! Duas ofertas cruzadas — a do membro (`NuvemPublicar`) e a nossa
//! (`NuvemAssinar`) — não têm conserto com a Cloudflare: o membro que desfaz a
//! dele recebe na oferta dela o mesmo `mid` com outro mapa de extensões, e o
//! navegador recusa. Por isso a colisão saiu do protocolo: o membro pede a vez
//! (`NuvemQueroPublicar`, sem SDP), e quem hospeda a dá (`NuvemSuaVez`) só
//! quando ele não tem nada em aberto; com a vez dada, **nenhum `NuvemAssinar`
//! sai a esse membro** até a `NuvemPublicada` (ou o erro, que desliga a
//! nuvem). Só com a vez o membro cria a oferta. Um `NuvemPublicar` sem vez é
//! recusado, e a vez vence em [`PRAZO_DA_VEZ`].
//!
//! # Assinar só o que já tem pacotes: a sonda
//!
//! A Cloudflare só assina uma faixa que já manda pacotes, e uma assinatura
//! recusada **prende a sessão inteira** de quem pediu (achados 3 e 4 da
//! prova): um membro que pedisse para assistir uma tela ainda sem pacotes
//! perderia a voz. Por isso, antes de assinar para um membro, o servidor
//! **sonda** a faixa ([`Chamada::Sondar`]): abre uma sessão descartável e
//! tenta assinar ali. Se passa, a faixa está pronta e a assinatura de verdade
//! sai na sessão do membro; se a faixa ainda não manda, a sessão presa é a
//! descartável, e a sonda se repete no próximo [`Evento::Tique`].
//!
//! # A saúde da API
//!
//! Com todo mundo assinado, nenhuma chamada sai, e uma Cloudflare que sumiu
//! não seria notada. A cada [`INTERVALO_DO_TESTE`] com a nuvem ligada e alguém
//! nela, o servidor testa a API ([`Chamada::Testar`]); um erro é uma falha.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::time::{Duration, Instant};

use seele_nuvem::api::{nome_de_faixa, Assinatura, ErroDoSfu, IdDeSessao};
use seele_proto::control::ServerMessage;
use seele_proto::ids::{PersonId, ScreenId, SessionId, VoiceRoomId};
use seele_proto::nuvem::{
    FaixaAssinada, FaixaPublicada, MotivoDaNuvem, RemetenteDaFaixa, TipoDeFaixa,
    MAX_FAIXAS_POR_MENSAGEM,
};
use seele_proto::screen::SCREEN_HEADER_LEN;

use super::chave::Chaveiro;

/// Depois de uma falha da API, quanto tempo a nuvem fica desligada antes de
/// tentar de novo. A cota e o desligar de quem hospeda não têm espera: voltam
/// quando o arquivo diz que vale.
pub const ESPERA_DEPOIS_DA_FALHA: Duration = Duration::from_secs(10 * 60);

/// De quanto em quanto tempo a API é testada com a nuvem ligada.
pub const INTERVALO_DO_TESTE: Duration = Duration::from_secs(30);

/// **A ponte**: a sessão de quem hospeda na nuvem, que assina para os membros
/// antigos (o 14 e a página sem transformação, que nunca dizem
/// `NuvemPossivel`) o que eles precisam — a voz de quem fala na sala deles e
/// a tela que eles assistem —, decifra e entrega pelo caminho de hoje
/// (`super::ponte`). Para a condução é um membro como os outros, sem pessoa.
pub const PONTE: SessionId = SessionId(u64::MAX);

/// **O prazo da vez** (N11): quem recebeu `NuvemSuaVez` e não mandou o
/// `NuvemPublicar` nesse tempo perde a vez, e as assinaturas dele seguem. O
/// `NuvemPublicar` que chega depois não tem vez e é recusado.
pub const PRAZO_DA_VEZ: Duration = Duration::from_secs(5);

/// De quanto em quanto tempo uma faixa sem pacotes é sondada de novo.
pub const INTERVALO_DA_RESSONDA: Duration = Duration::from_secs(1);

/// A janela das quedas: se dois ou mais membros distintos de uma sala, e
/// metade ou mais dela, mandarem `NuvemCaiu` dentro dela, a nuvem desliga
/// para todos (decisão do
/// coordenador de 02/12/2026).
pub const JANELA_DAS_QUEDAS: Duration = Duration::from_secs(5);

/// Quantos membros distintos precisam cair na [`JANELA_DAS_QUEDAS`] para a
/// nuvem desligar para todos: um só passa só ele para a ponte.
pub const MINIMO_DE_QUEDAS: usize = 2;

/// A taxa nominal de cada tipo de faixa, em bytes por segundo, para a
/// estimativa do uso: o que a Cloudflare entrega a quem assina. Os números do
/// desenho: a tela de jogo a 6 Mbit/s, a voz a ~32 kbit/s (com folga para os
/// cabeçalhos).
#[must_use]
pub const fn bytes_por_segundo(tipo: TipoDeFaixa) -> u64 {
    match tipo {
        TipoDeFaixa::Voz | TipoDeFaixa::SomDaTela => 40_000 / 8,
        TipoDeFaixa::Tela | TipoDeFaixa::Camera => 6_000_000 / 8,
    }
}

/// O que acontece, visto pela condução.
#[derive(Debug)]
pub enum Evento {
    /// Uma conexão entrou no servidor.
    Entrou {
        /// A conexão.
        sessao: SessionId,
        /// De quem.
        pessoa: PersonId,
        /// O protocolo que ela negociou.
        versao: u8,
        /// Se pode falar agora.
        fala: bool,
    },
    /// A conexão acabou (saiu, caiu, expulsa, banida).
    Saiu {
        /// A conexão.
        sessao: SessionId,
    },
    /// `ClientMessage::NuvemPossivel`.
    Possivel {
        /// Quem mandou.
        sessao: SessionId,
    },
    /// `ClientMessage::NuvemAbrir`.
    Abrir {
        /// Quem mandou.
        sessao: SessionId,
        /// A oferta.
        oferta: String,
    },
    /// `ClientMessage::NuvemPublicar`.
    Publicar {
        /// Quem mandou.
        sessao: SessionId,
        /// A oferta.
        oferta: String,
        /// As faixas.
        faixas: Vec<FaixaPublicada>,
    },
    /// `ClientMessage::NuvemQueroPublicar`: o membro pede a vez de oferecer.
    QueroPublicar {
        /// Quem mandou.
        sessao: SessionId,
    },
    /// `ClientMessage::NuvemResposta`.
    Resposta {
        /// Quem mandou.
        sessao: SessionId,
        /// A resposta.
        resposta: String,
    },
    /// `ClientMessage::NuvemRecebido`.
    Recebido {
        /// Quem mandou.
        sessao: SessionId,
        /// Os bytes relatados.
        bytes: u64,
    },
    /// A conexão mudou de sala de voz (`None`: saiu de todas).
    Sala {
        /// A conexão.
        sessao: SessionId,
        /// A sala de agora.
        sala: Option<VoiceRoomId>,
    },
    /// A permissão de falar desta pessoa mudou (os cargos).
    Fala {
        /// A pessoa.
        pessoa: PersonId,
        /// Se pode falar agora.
        fala: bool,
    },
    /// `WatchScreen` (`sim`) ou `UnwatchScreen` (`!sim`), já conferido contra
    /// as telas da sala pela sessão.
    Assistir {
        /// Quem quer assistir.
        sessao: SessionId,
        /// A transmissão.
        screen: ScreenId,
        /// De quem ela é.
        dono: PersonId,
        /// Assistir ou largar.
        sim: bool,
    },
    /// `ClientMessage::TelaPorMidia` de quem transmite pela nuvem: a abertura
    /// da geração atual da tela dele (os onze bytes do `ScreenHeader`).
    Abertura {
        /// Quem transmite.
        sessao: SessionId,
        /// A abertura.
        abertura: [u8; SCREEN_HEADER_LEN],
    },
    /// Uma transmissão de tela começou (o barramento).
    TelaComecou {
        /// A transmissão.
        screen: ScreenId,
        /// De quem.
        dono: PersonId,
    },
    /// Uma transmissão de tela acabou (o barramento).
    TelaAcabou {
        /// A transmissão.
        screen: ScreenId,
    },
    /// Uma chamada à API voltou.
    Respondeu {
        /// O número do pedido ([`Efeito::Chamar`]).
        pedido: u64,
        /// O que voltou.
        resultado: Result<Resposta, ErroDoSfu>,
    },
    /// O que o arquivo da nuvem diz agora: `None` é «vale»; `Some` é o motivo
    /// de não valer.
    Valer {
        /// O motivo de não valer, se houver.
        motivo: Option<MotivoDaNuvem>,
    },
    /// O tique periódico (o ator manda a cada segundo): a troca de época de
    /// hora em hora, a sonda de novo das faixas ainda sem pacotes, o teste da
    /// API.
    Tique,
    /// `NuvemCaiu`: a nuvem caiu para este membro, que já voltou ao caminho
    /// de hoje. Ele passa para a ponte; metade da sala em
    /// [`JANELA_DAS_QUEDAS`] desliga a nuvem de todos.
    Caiu {
        /// Quem.
        sessao: SessionId,
    },
    /// A ponte entra (`sim`) ou sai. Sair não troca a época: quem hospeda é
    /// quem faz a chave.
    Ponte {
        /// Entra ou sai.
        sim: bool,
    },
}

/// Uma chamada à API do SFU.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Chamada {
    /// `sessions/new` com a oferta.
    Abrir {
        /// A oferta.
        oferta: String,
    },
    /// `tracks/new` local.
    Publicar {
        /// A sessão de quem publica.
        sfu: IdDeSessao,
        /// A oferta.
        oferta: String,
        /// `(mid, nome)`.
        faixas: Vec<(String, String)>,
    },
    /// `tracks/new` remota.
    Assinar {
        /// A sessão de quem assina.
        sfu: IdDeSessao,
        /// `(sessão de quem publica, nome)`.
        de: Vec<(IdDeSessao, String)>,
    },
    /// `renegotiate`.
    Renegociar {
        /// A sessão.
        sfu: IdDeSessao,
        /// A resposta do membro.
        resposta: String,
    },
    /// `tracks/close`.
    Fechar {
        /// A sessão.
        sfu: IdDeSessao,
        /// Os `mid`s.
        mids: Vec<String>,
    },
    /// A sonda: numa sessão descartável, se esta faixa já pode ser assinada.
    /// Volta [`Resposta::Sondada`]; um erro que não é da faixa (a API fora, o
    /// segredo recusado) volta como erro.
    Sondar {
        /// `(sessão de quem publica, nome)`.
        de: (IdDeSessao, String),
    },
    /// A saúde da API (`sessions/new` vazia). Volta [`Resposta::Feito`].
    Testar,
}

/// O que uma chamada devolveu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resposta {
    /// De [`Chamada::Abrir`].
    Aberta {
        /// A sessão aberta.
        sfu: IdDeSessao,
        /// A resposta SDP.
        sdp: String,
    },
    /// De [`Chamada::Publicar`].
    Publicada {
        /// A resposta SDP.
        sdp: String,
    },
    /// De [`Chamada::Assinar`].
    Assinada(Assinatura),
    /// De [`Chamada::Sondar`]: se a faixa já pode ser assinada.
    Sondada {
        /// Pronta: tem pacotes.
        pronta: bool,
    },
    /// De [`Chamada::Renegociar`], [`Chamada::Fechar`] e [`Chamada::Testar`].
    Feito,
}

/// O que a condução manda fazer.
#[derive(Debug, Clone, PartialEq)]
pub enum Efeito {
    /// Escrever esta mensagem a esta conexão.
    Mandar {
        /// A conexão.
        sessao: SessionId,
        /// A mensagem.
        mensagem: ServerMessage,
    },
    /// Chamar a API; a resposta volta em [`Evento::Respondeu`] com o mesmo
    /// `pedido`.
    Chamar {
        /// O número do pedido.
        pedido: u64,
        /// A chamada.
        chamada: Chamada,
    },
}

/// Uma faixa que um membro publica.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Publicada {
    mid: String,
    nome: String,
    tipo: TipoDeFaixa,
    remetente: u32,
}

/// O que identifica uma faixa publicada para quem assina: a conexão de quem
/// publica e o nome aleatório.
type Origem = (SessionId, String);

/// Uma faixa que um membro assina.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Assinada {
    mid: String,
    origem: Origem,
    tipo: TipoDeFaixa,
}

/// Uma faixa a assinar, com o que o membro precisa saber dela.
#[derive(Debug, Clone, PartialEq, Eq)]
struct AAssinar {
    origem: Origem,
    sfu_de_quem_publica: IdDeSessao,
    pessoa: PersonId,
    tipo: TipoDeFaixa,
    remetente: u32,
}

/// A coisa que um membro tem em aberto.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Ocupacao {
    /// Uma chamada à API, ainda sem resposta.
    Chamando(u64),
    /// Um `NuvemAssinar` mandado, esperando a `NuvemResposta`.
    EsperandoResposta,
    /// A vez de oferecer, dada neste instante: esperando o `NuvemPublicar`.
    Vez(Instant),
}

/// Para que foi uma chamada em voo.
#[derive(Debug, Clone)]
enum Proposito {
    Abrir,
    Publicar(Vec<Publicada>),
    Assinar(Vec<AAssinar>),
    Renegociar,
    /// Fechar faixas da sessão de um membro vivo; `avisar` manda o
    /// `NuvemFechou`.
    Fechar {
        mids: Vec<String>,
    },
    /// Fechar o que sobrou de uma sessão que não é mais de ninguém (o membro
    /// saiu, trocou de sessão, ou a nuvem desligou): ninguém espera.
    Limpar,
    /// A sonda de uma faixa.
    Sondar(Origem),
    /// O teste da API.
    Testar,
}

#[derive(Debug, Default)]
struct Membro {
    pessoa: Option<PersonId>,
    versao: u8,
    fala: bool,
    possivel: bool,
    /// Recebeu a chave do grupo (e recebe as trocas).
    tem_chave: bool,
    /// Recebeu `NuvemLigada` e ainda não `NuvemDesligada`.
    ligado: bool,
    /// Mandou `NuvemCaiu`: está no caminho de hoje, e a ponte assina por ele
    /// até ele dizer `NuvemPossivel` de novo ou a nuvem religar.
    caiu: bool,
    sfu: Option<IdDeSessao>,
    sala: Option<VoiceRoomId>,
    assiste: BTreeSet<ScreenId>,
    publicadas: Vec<Publicada>,
    assinadas: Vec<Assinada>,
    ocupacao: Option<Ocupacao>,
    /// Pediu a vez de oferecer (`NuvemQueroPublicar`) e ainda não a recebeu.
    quer_vez: bool,
    abrir_pendente: Option<String>,
    publicar_pendente: Option<(String, Vec<FaixaPublicada>)>,
    /// O que este membro relatou desde o último [`Conducao::tomar_uso`].
    relatado: u64,
    /// A abertura da tela que chegou antes de a sessão do SFU abrir (achado
    /// B da medida na Cloudflare: o app que transmite logo que a nuvem liga):
    /// vale quando a sessão abre, e some se a pessoa parar de transmitir.
    abertura_pendente: Option<[u8; SCREEN_HEADER_LEN]>,
}

impl Membro {
    fn ativo(&self) -> bool {
        self.ligado && self.sfu.is_some()
    }
}

/// A condução da nuvem de um servidor.
#[derive(Debug)]
pub struct Conducao {
    chaveiro: Chaveiro,
    /// A nuvem vale e está ligada.
    ligada: bool,
    /// Quando a API falhou pela última vez (a espera para religar).
    falhou_em: Option<Instant>,
    membros: BTreeMap<SessionId, Membro>,
    /// Transmissão → dono.
    telas: BTreeMap<ScreenId, PersonId>,
    proximo_pedido: u64,
    em_voo: HashMap<u64, (Option<SessionId>, Proposito)>,
    /// As faixas que a sonda achou com pacotes.
    prontas: BTreeSet<Origem>,
    /// As faixas sendo sondadas agora.
    sondando: BTreeSet<Origem>,
    /// As que a sonda achou sem pacotes: sondadas de novo no próximo tique.
    sem_pacotes: BTreeSet<Origem>,
    /// A abertura da geração atual da tela de cada pessoa que transmite pela
    /// nuvem: vai a quem assina a faixa da tela dela.
    aberturas: BTreeMap<PersonId, [u8; SCREEN_HEADER_LEN]>,
    /// De quanto em quanto tempo a API é testada.
    intervalo_do_teste: Duration,
    /// Quando a API foi testada pela última vez (ou a nuvem ligou).
    ultimo_teste: Option<Instant>,
    /// Um teste da API em voo.
    testando: bool,
    /// As quedas recentes: quando, quem e em que sala.
    quedas: Vec<(Instant, SessionId, VoiceRoomId)>,
    /// Quando as faixas sem pacotes foram sondadas de novo pela última vez:
    /// o tique é de 200 ms, e a sonda (duas chamadas à API) segue a cada
    /// segundo.
    ultima_ressonda: Option<Instant>,
}

impl Conducao {
    /// Uma condução desligada, com o chaveiro dado. Liga no primeiro
    /// [`Evento::Valer`] sem motivo.
    #[must_use]
    pub fn nova(chaveiro: Chaveiro) -> Self {
        Self {
            chaveiro,
            ligada: false,
            falhou_em: None,
            membros: BTreeMap::new(),
            telas: BTreeMap::new(),
            proximo_pedido: 1,
            em_voo: HashMap::new(),
            prontas: BTreeSet::new(),
            sondando: BTreeSet::new(),
            sem_pacotes: BTreeSet::new(),
            aberturas: BTreeMap::new(),
            intervalo_do_teste: INTERVALO_DO_TESTE,
            ultimo_teste: None,
            quedas: Vec::new(),
            ultima_ressonda: None,
            testando: false,
        }
    }

    /// A mesma condução, testando a API a cada `intervalo` (os testes).
    #[must_use]
    pub fn com_teste_a_cada(mut self, intervalo: Duration) -> Self {
        self.intervalo_do_teste = intervalo;
        self
    }

    /// Os membros antigos: os que não disseram `NuvemPossivel` (14, ou a
    /// página sem transformação).
    fn antigos(&self) -> impl Iterator<Item = (&SessionId, &Membro)> {
        self.membros
            .iter()
            .filter(|(&s, m)| s != PONTE && (!m.possivel || m.caiu) && m.pessoa.is_some())
    }

    /// Se a ponte é necessária agora: a nuvem ligada, alguém publicando nela,
    /// e um membro antigo numa sala de voz ou assistindo uma tela.
    #[must_use]
    pub fn precisa_da_ponte(&self) -> bool {
        self.ligada
            && self
                .membros
                .iter()
                .any(|(&s, m)| s != PONTE && m.ativo() && !m.publicadas.is_empty())
            && self
                .antigos()
                .any(|(_, m)| m.sala.is_some() || !m.assiste.is_empty())
    }

    /// Se a ponte está na condução.
    #[must_use]
    pub fn tem_ponte(&self) -> bool {
        self.membros.contains_key(&PONTE)
    }

    /// Para cada pessoa numa sala de voz, a sala e os membros antigos dela
    /// (sem a própria pessoa): a quem a ponte entrega a voz que decifra. Só
    /// quem tem algum antigo para ouvir entra.
    #[must_use]
    pub fn ouvintes_da_ponte(&self) -> BTreeMap<PersonId, (VoiceRoomId, Vec<PersonId>)> {
        let mut ouvintes = BTreeMap::new();
        for (&sessao, membro) in &self.membros {
            let (Some(pessoa), Some(sala)) = (membro.pessoa, membro.sala) else {
                continue;
            };
            if sessao == PONTE {
                continue;
            }
            let antigos: Vec<PersonId> = self
                .antigos()
                .filter(|(_, m)| m.sala == Some(sala))
                .filter_map(|(_, m)| m.pessoa)
                .filter(|&p| p != pessoa)
                .collect();
            if !antigos.is_empty() {
                ouvintes.insert(pessoa, (sala, antigos));
            }
        }
        ouvintes
    }

    /// Se a nuvem está ligada.
    #[must_use]
    pub fn ligada(&self) -> bool {
        self.ligada
    }

    /// A época atual da chave do grupo.
    #[must_use]
    pub fn epoca(&self) -> u32 {
        self.chaveiro.epoca()
    }

    /// O chaveiro (para quem hospeda decifrar o que repassa).
    #[must_use]
    pub fn chaveiro(&self) -> &Chaveiro {
        &self.chaveiro
    }

    /// Se esta conexão está na nuvem (recebeu `NuvemLigada`, e a sessão do
    /// SFU está aberta ou abrindo): a tela que ela transmite sobe pela nuvem,
    /// e o `TelaPorMidia` dela é da nuvem, e não da mídia RTP até quem
    /// hospeda. O membro transmite pela nuvem assim que a vê ligada, antes de
    /// a sessão abrir (achado B): a abertura fica guardada até ela abrir.
    #[must_use]
    pub fn na_nuvem(&self, sessao: SessionId) -> bool {
        self.ligada && self.membros.get(&sessao).is_some_and(|m| m.ligado)
    }

    /// Se `WatchScreen` desta conexão, de uma transmissão de `dono`, vai pela
    /// nuvem: quem assiste e quem transmite estão os dois na nuvem. Senão, o
    /// caminho de hoje.
    #[must_use]
    pub fn assiste_pela_nuvem(&self, sessao: SessionId, dono: PersonId) -> bool {
        self.ligada
            && self.membros.get(&sessao).is_some_and(Membro::ativo)
            && self
                .membros
                .values()
                .any(|m| m.pessoa == Some(dono) && m.ativo())
    }

    /// O uso estimado de `intervalo` (as faixas assinadas agora × o tempo, à
    /// taxa nominal de cada tipo) e o relatado pelos membros desde a última
    /// vez, que zera.
    pub fn tomar_uso(&mut self, intervalo: Duration) -> (u64, u64) {
        let mut estimado: u64 = 0;
        let mut relatado: u64 = 0;
        for membro in self.membros.values_mut() {
            for faixa in &membro.assinadas {
                let bytes = u128::from(bytes_por_segundo(faixa.tipo))
                    .saturating_mul(intervalo.as_millis())
                    / 1000;
                estimado = estimado.saturating_add(u64::try_from(bytes).unwrap_or(u64::MAX));
            }
            relatado = relatado.saturating_add(std::mem::take(&mut membro.relatado));
        }
        (estimado, relatado)
    }

    /// Trata um evento e devolve o que fazer, na ordem.
    pub fn tratar(&mut self, evento: Evento, agora: Instant) -> Vec<Efeito> {
        let mut efeitos = Vec::new();
        match evento {
            Evento::Entrou {
                sessao,
                pessoa,
                versao,
                fala,
            } => {
                let membro = self.membros.entry(sessao).or_default();
                membro.pessoa = Some(pessoa);
                membro.versao = versao;
                membro.fala = fala;
            }
            Evento::Saiu { sessao } => self.saiu(sessao, agora, &mut efeitos),
            Evento::Caiu { sessao } => self.caiu(sessao, agora, &mut efeitos),
            Evento::Ponte { sim: true } => {
                let membro = self.membros.entry(PONTE).or_default();
                membro.versao = seele_proto::PROTOCOL_VERSION;
                self.possivel(PONTE, &mut efeitos);
            }
            Evento::Ponte { sim: false } => self.saiu(PONTE, agora, &mut efeitos),
            Evento::Possivel { sessao } => self.possivel(sessao, &mut efeitos),
            Evento::Abrir { sessao, oferta } => {
                if let Some(membro) = self.membros.get_mut(&sessao).filter(|m| m.ligado) {
                    membro.abrir_pendente = Some(oferta);
                }
            }
            Evento::Publicar {
                sessao,
                oferta,
                faixas,
            } => {
                if let Some(membro) = self.membros.get_mut(&sessao).filter(|m| m.ligado) {
                    if matches!(membro.ocupacao, Some(Ocupacao::Vez(_))) {
                        membro.ocupacao = None;
                        membro.publicar_pendente = Some((oferta, faixas));
                    } else {
                        tracing::warn!(
                            %sessao,
                            "nuvem: NuvemPublicar sem a vez (NuvemSuaVez); recusado"
                        );
                    }
                }
            }
            Evento::QueroPublicar { sessao } => {
                if let Some(membro) = self.membros.get_mut(&sessao).filter(|m| m.ligado) {
                    if !matches!(membro.ocupacao, Some(Ocupacao::Vez(_))) {
                        membro.quer_vez = true;
                    }
                }
            }
            Evento::Resposta { sessao, resposta } => {
                self.resposta(sessao, resposta, &mut efeitos);
            }
            Evento::Recebido { sessao, bytes } => {
                if let Some(membro) = self.membros.get_mut(&sessao).filter(|m| m.ligado) {
                    membro.relatado = membro.relatado.saturating_add(bytes);
                }
            }
            Evento::Sala { sessao, sala } => {
                if let Some(membro) = self.membros.get_mut(&sessao) {
                    membro.sala = sala;
                }
            }
            Evento::Fala { pessoa, fala } => {
                for membro in self.membros.values_mut() {
                    if membro.pessoa == Some(pessoa) {
                        membro.fala = fala;
                    }
                }
            }
            Evento::Assistir {
                sessao,
                screen,
                dono,
                sim,
            } => {
                if sim {
                    self.telas.insert(screen, dono);
                }
                if let Some(membro) = self.membros.get_mut(&sessao) {
                    if sim {
                        membro.assiste.insert(screen);
                    } else {
                        membro.assiste.remove(&screen);
                    }
                }
            }
            Evento::Abertura { sessao, abertura } => self.abertura(sessao, abertura, &mut efeitos),
            Evento::TelaComecou { screen, dono } => {
                self.telas.insert(screen, dono);
            }
            Evento::TelaAcabou { screen } => self.tela_acabou(screen),
            Evento::Respondeu { pedido, resultado } => {
                self.respondeu(pedido, resultado, agora, &mut efeitos);
            }
            Evento::Valer { motivo } => match motivo {
                None => self.ligar(agora, &mut efeitos),
                Some(motivo) => self.desligar(motivo, agora, &mut efeitos),
            },
            Evento::Tique => {
                if self.chaveiro.venceu(agora) {
                    self.trocar_chave(agora, &mut efeitos);
                }
                if self.ultima_ressonda.is_none_or(|quando| {
                    agora.saturating_duration_since(quando) >= INTERVALO_DA_RESSONDA
                }) {
                    self.ultima_ressonda = Some(agora);
                    self.sem_pacotes.clear();
                }
                self.testar(agora, &mut efeitos);
                self.vencer_as_vezes(agora);
            }
        }
        self.reconciliar(agora, &mut efeitos);
        efeitos
    }

    fn possivel(&mut self, sessao: SessionId, efeitos: &mut Vec<Efeito>) {
        let ligada = self.ligada;
        let chave = self.chaveiro.para_o_fio();
        let Some(membro) = self.membros.get_mut(&sessao) else {
            return;
        };
        if membro.versao < 15 || (membro.possivel && !membro.caiu) {
            return;
        }
        membro.possivel = true;
        membro.caiu = false;
        if ligada {
            ligar_membro(sessao, membro, &chave, efeitos);
        }
    }

    fn saiu(&mut self, sessao: SessionId, agora: Instant, efeitos: &mut Vec<Efeito>) {
        let Some(membro) = self.membros.remove(&sessao) else {
            return;
        };
        if let Some(sfu) = membro.sfu {
            let mids: Vec<String> = membro
                .publicadas
                .iter()
                .map(|p| p.mid.clone())
                .chain(membro.assinadas.iter().map(|a| a.mid.clone()))
                .collect();
            self.limpar(sfu, mids, efeitos);
        }
        if membro.tem_chave && sessao != PONTE {
            // Quem saiu levou a chave: a próxima época não é dele.
            self.trocar_chave(agora, efeitos);
        }
    }

    /// [`Evento::Caiu`]: o membro sai da nuvem sem sair do grupo (a época não
    /// troca), o que ele tinha nela é fechado, e ele vira um antigo para a
    /// ponte. Metade da sala caindo em [`JANELA_DAS_QUEDAS`] é a nuvem, e não
    /// o membro: desliga para todos.
    fn caiu(&mut self, sessao: SessionId, agora: Instant, efeitos: &mut Vec<Efeito>) {
        let Some(membro) = self
            .membros
            .get_mut(&sessao)
            .filter(|m| m.ligado && !m.caiu && sessao != PONTE)
        else {
            return;
        };
        tracing::info!(%sessao, "nuvem: um membro disse que a nuvem caiu para ele; passa para a ponte");
        membro.caiu = true;
        membro.ligado = false;
        membro.ocupacao = None;
        membro.quer_vez = false;
        membro.abrir_pendente = None;
        membro.publicar_pendente = None;
        membro.abertura_pendente = None;
        let sala = membro.sala;
        if let Some(sfu) = membro.sfu.take() {
            let mids: Vec<String> = membro
                .publicadas
                .drain(..)
                .map(|p| p.mid)
                .chain(membro.assinadas.drain(..).map(|a| a.mid))
                .collect();
            self.limpar(sfu, mids, efeitos);
        }
        let Some(sala) = sala else {
            return;
        };
        self.quedas
            .retain(|(quando, _, _)| agora.saturating_duration_since(*quando) < JANELA_DAS_QUEDAS);
        self.quedas.push((agora, sessao, sala));
        let caidos: BTreeSet<SessionId> = self
            .quedas
            .iter()
            .filter(|(_, s, sl)| *sl == sala && self.membros.contains_key(s))
            .map(|(_, s, _)| *s)
            .collect();
        let na_sala = self
            .membros
            .iter()
            .filter(|(&s, m)| s != PONTE && m.sala == Some(sala))
            .count();
        // Um membro sozinho nunca tira a nuvem dos outros (a pausa da voz do
        // WebKit ao renegociar parece queda): são precisos dois distintos, e
        // que sejam metade ou mais da sala.
        if caidos.len() >= MINIMO_DE_QUEDAS && caidos.len() * 2 >= na_sala {
            tracing::warn!(
                caidos = caidos.len(),
                na_sala,
                "nuvem: metade da sala caiu em poucos segundos; a nuvem desliga para todos"
            );
            self.quedas.clear();
            self.desligar(MotivoDaNuvem::Falha, agora, efeitos);
        }
    }

    fn abertura(
        &mut self,
        sessao: SessionId,
        abertura: [u8; SCREEN_HEADER_LEN],
        efeitos: &mut Vec<Efeito>,
    ) {
        let Some(membro) = self.membros.get_mut(&sessao) else {
            return;
        };
        let Some(pessoa) = membro.pessoa else {
            return;
        };
        if !membro.ativo() {
            // A sessão do SFU ainda não abriu: vale quando abrir.
            membro.abertura_pendente = Some(abertura);
            return;
        }
        self.aberturas.insert(pessoa, abertura);
        // A geração nova, a quem já assina a tela desta pessoa.
        let de_quem: BTreeSet<SessionId> = self
            .membros
            .iter()
            .filter(|(_, m)| m.pessoa == Some(pessoa))
            .map(|(&s, _)| s)
            .collect();
        for (&outra, membro) in &self.membros {
            if membro
                .assinadas
                .iter()
                .any(|a| e_imagem(a.tipo) && de_quem.contains(&a.origem.0))
            {
                efeitos.push(Efeito::Mandar {
                    sessao: outra,
                    mensagem: ServerMessage::TelaPorMidia { faixa: 0, abertura },
                });
            }
        }
    }

    fn tela_acabou(&mut self, screen: ScreenId) {
        if let Some(dono) = self.telas.remove(&screen) {
            if !self.telas.values().any(|d| *d == dono) {
                self.aberturas.remove(&dono);
                for membro in self.membros.values_mut() {
                    if membro.pessoa == Some(dono) {
                        membro.abertura_pendente = None;
                    }
                }
            }
        }
        for membro in self.membros.values_mut() {
            membro.assiste.remove(&screen);
        }
    }

    fn resposta(&mut self, sessao: SessionId, resposta: String, efeitos: &mut Vec<Efeito>) {
        let pedido = self.pedido();
        let Some(membro) = self.membros.get_mut(&sessao) else {
            return;
        };
        if membro.ocupacao != Some(Ocupacao::EsperandoResposta) {
            tracing::debug!(%sessao, "nuvem: NuvemResposta sem NuvemAssinar em aberto");
            return;
        }
        let Some(sfu) = membro.sfu.clone() else {
            return;
        };
        membro.ocupacao = Some(Ocupacao::Chamando(pedido));
        self.em_voo
            .insert(pedido, (Some(sessao), Proposito::Renegociar));
        efeitos.push(Efeito::Chamar {
            pedido,
            chamada: Chamada::Renegociar { sfu, resposta },
        });
    }

    fn respondeu(
        &mut self,
        pedido: u64,
        resultado: Result<Resposta, ErroDoSfu>,
        agora: Instant,
        efeitos: &mut Vec<Efeito>,
    ) {
        let Some((sessao, proposito)) = self.em_voo.remove(&pedido) else {
            return;
        };
        match (&proposito, &resultado) {
            (Proposito::Sondar(origem), Ok(resposta)) => {
                self.sondando.remove(origem);
                if *resposta == (Resposta::Sondada { pronta: true }) {
                    self.prontas.insert(origem.clone());
                } else {
                    self.sem_pacotes.insert(origem.clone());
                }
                return;
            }
            (Proposito::Testar, Ok(_)) => {
                self.testando = false;
                return;
            }
            (Proposito::Sondar(_) | Proposito::Testar, Err(erro)) => {
                tracing::warn!(codigo = erro.codigo(), "nuvem: a API do SFU falhou");
                self.desligar(MotivoDaNuvem::Falha, agora, efeitos);
                return;
            }
            _ => {}
        }
        let falha = match (&proposito, &resultado) {
            // Fechar é melhor esforço: a faixa sai da conta mesmo assim.
            (Proposito::Fechar { .. } | Proposito::Limpar, _) => false,
            (_, Err(_)) => true,
            (Proposito::Assinar(_), Ok(Resposta::Assinada(a))) => a.oferta.is_none(),
            _ => false,
        };
        if let Err(erro) = &resultado {
            tracing::warn!(codigo = erro.codigo(), "nuvem: a API do SFU respondeu erro");
        }
        // A conexão saiu, ou a nuvem desligou, enquanto a chamada voava: o que
        // voltou não é de ninguém. Uma sessão aberta para ninguém não tem faixa
        // a fechar, e a Cloudflare a esquece sozinha (nunca conectou).
        let vivo = sessao.and_then(|s| {
            self.membros
                .get(&s)
                .filter(|m| m.ligado && m.ocupacao == Some(Ocupacao::Chamando(pedido)))
                .map(|_| s)
        });
        let Some(sessao) = vivo else {
            return;
        };
        if falha {
            self.desligar(MotivoDaNuvem::Falha, agora, efeitos);
            return;
        }
        let mut limpar = None;
        let mut abertura_guardada = None;
        let Some(membro) = self.membros.get_mut(&sessao) else {
            return;
        };
        membro.ocupacao = None;
        match (proposito, resultado) {
            (Proposito::Abrir, Ok(Resposta::Aberta { sfu, sdp })) => {
                abertura_guardada = membro.abertura_pendente.take();
                if let Some(velha) = membro.sfu.replace(sfu) {
                    let mids = membro
                        .publicadas
                        .drain(..)
                        .map(|p| p.mid)
                        .chain(membro.assinadas.drain(..).map(|a| a.mid))
                        .collect();
                    limpar = Some((velha, mids));
                }
                efeitos.push(Efeito::Mandar {
                    sessao,
                    mensagem: ServerMessage::NuvemAberta { resposta: sdp },
                });
            }
            (Proposito::Publicar(novas), Ok(Resposta::Publicada { sdp })) => {
                let remetentes = novas
                    .iter()
                    .map(|p| RemetenteDaFaixa {
                        mid: p.mid.clone(),
                        remetente: p.remetente,
                    })
                    .collect();
                for nova in novas {
                    membro.publicadas.retain(|p| p.mid != nova.mid);
                    membro.publicadas.push(nova);
                }
                efeitos.push(Efeito::Mandar {
                    sessao,
                    mensagem: ServerMessage::NuvemPublicada {
                        resposta: sdp,
                        remetentes,
                    },
                });
            }
            (Proposito::Assinar(itens), Ok(Resposta::Assinada(assinatura))) => {
                let Some(oferta) = assinatura.oferta else {
                    return;
                };
                // A abertura de cada tela que chega nesta assinatura, logo
                // depois dela: é o que diz a quem assiste as medidas e o
                // codec do que vai decodificar.
                let mut aberturas_novas = Vec::new();
                for item in &itens {
                    if let Some(abertura) = e_imagem(item.tipo)
                        .then(|| self.aberturas.get(&item.pessoa))
                        .flatten()
                    {
                        if !aberturas_novas.contains(abertura) {
                            aberturas_novas.push(*abertura);
                        }
                    }
                }
                let Some(membro) = self.membros.get_mut(&sessao) else {
                    return;
                };
                let faixas = itens
                    .iter()
                    .zip(&assinatura.mids)
                    .map(|(item, mid)| FaixaAssinada {
                        mid: mid.clone(),
                        pessoa: item.pessoa,
                        tipo: item.tipo,
                        remetente: item.remetente,
                    })
                    .collect();
                for (item, mid) in itens.into_iter().zip(assinatura.mids) {
                    membro.assinadas.push(Assinada {
                        mid,
                        origem: item.origem,
                        tipo: item.tipo,
                    });
                }
                membro.ocupacao = Some(Ocupacao::EsperandoResposta);
                efeitos.push(Efeito::Mandar {
                    sessao,
                    mensagem: ServerMessage::NuvemAssinar { oferta, faixas },
                });
                for abertura in aberturas_novas {
                    efeitos.push(Efeito::Mandar {
                        sessao,
                        mensagem: ServerMessage::TelaPorMidia { faixa: 0, abertura },
                    });
                }
            }
            (Proposito::Fechar { mids }, _) => {
                membro.assinadas.retain(|a| !mids.contains(&a.mid));
                efeitos.push(Efeito::Mandar {
                    sessao,
                    mensagem: ServerMessage::NuvemFechou { mids },
                });
            }
            _ => {}
        }
        if let Some((sfu, mids)) = limpar {
            self.limpar(sfu, mids, efeitos);
        }
        if let Some(abertura) = abertura_guardada {
            self.abertura(sessao, abertura, efeitos);
        }
    }

    fn ligar(&mut self, agora: Instant, efeitos: &mut Vec<Efeito>) {
        if self.ligada
            || self.falhou_em.is_some_and(|quando| {
                agora.saturating_duration_since(quando) < ESPERA_DEPOIS_DA_FALHA
            })
        {
            return;
        }
        self.ligada = true;
        self.ultimo_teste = Some(agora);
        let chave = self.chaveiro.para_o_fio();
        for (&sessao, membro) in &mut self.membros {
            if membro.possivel {
                ligar_membro(sessao, membro, &chave, efeitos);
            }
        }
    }

    fn desligar(&mut self, motivo: MotivoDaNuvem, agora: Instant, efeitos: &mut Vec<Efeito>) {
        if motivo == MotivoDaNuvem::Falha {
            self.falhou_em = Some(agora);
        }
        if !self.ligada {
            return;
        }
        self.ligada = false;
        let mut limpar = Vec::new();
        for (&sessao, membro) in &mut self.membros {
            if !membro.ligado {
                continue;
            }
            membro.ligado = false;
            membro.ocupacao = None;
            membro.quer_vez = false;
            membro.abertura_pendente = None;
            membro.abrir_pendente = None;
            membro.publicar_pendente = None;
            if let Some(sfu) = membro.sfu.take() {
                let mids: Vec<String> = membro
                    .publicadas
                    .drain(..)
                    .map(|p| p.mid)
                    .chain(membro.assinadas.drain(..).map(|a| a.mid))
                    .collect();
                limpar.push((sfu, mids));
            }
            efeitos.push(Efeito::Mandar {
                sessao,
                mensagem: ServerMessage::NuvemDesligada { motivo },
            });
        }
        self.em_voo
            .retain(|_, (_, p)| matches!(p, Proposito::Limpar));
        self.prontas.clear();
        self.sondando.clear();
        self.sem_pacotes.clear();
        self.testando = false;
        // Com a API fora, fechar só falharia de novo. Na cota e no desligar,
        // fechar é o que para de gastar.
        if motivo != MotivoDaNuvem::Falha {
            for (sfu, mids) in limpar {
                self.limpar(sfu, mids, efeitos);
            }
        }
    }

    fn trocar_chave(&mut self, agora: Instant, efeitos: &mut Vec<Efeito>) {
        if self.chaveiro.trocar(agora).is_err() {
            tracing::error!("nuvem: sem acaso para a chave nova; a nuvem desliga");
            self.desligar(MotivoDaNuvem::Falha, agora, efeitos);
            return;
        }
        let chave = self.chaveiro.para_o_fio();
        for (&sessao, membro) in &self.membros {
            if membro.tem_chave {
                efeitos.push(Efeito::Mandar {
                    sessao,
                    mensagem: chave.clone(),
                });
            }
        }
    }

    /// Fecha o que sobrou de uma sessão do SFU que não é mais de ninguém.
    fn limpar(&mut self, sfu: IdDeSessao, mids: Vec<String>, efeitos: &mut Vec<Efeito>) {
        for lote in mids.chunks(MAX_FAIXAS_POR_MENSAGEM) {
            let pedido = self.pedido();
            self.em_voo.insert(pedido, (None, Proposito::Limpar));
            efeitos.push(Efeito::Chamar {
                pedido,
                chamada: Chamada::Fechar {
                    sfu: sfu.clone(),
                    mids: lote.to_vec(),
                },
            });
        }
    }

    fn testar(&mut self, agora: Instant, efeitos: &mut Vec<Efeito>) {
        let alguem = self.membros.values().any(Membro::ativo);
        let vencido = self.ultimo_teste.is_none_or(|quando| {
            agora.saturating_duration_since(quando) >= self.intervalo_do_teste
        });
        if !self.ligada || !alguem || self.testando || !vencido {
            return;
        }
        self.ultimo_teste = Some(agora);
        self.testando = true;
        let pedido = self.pedido();
        self.em_voo.insert(pedido, (None, Proposito::Testar));
        efeitos.push(Efeito::Chamar {
            pedido,
            chamada: Chamada::Testar,
        });
    }

    /// A vez dada há [`PRAZO_DA_VEZ`] sem o `NuvemPublicar` volta: o membro
    /// sumiu ou travou, e as assinaturas dele não esperam mais.
    fn vencer_as_vezes(&mut self, agora: Instant) {
        for (sessao, membro) in &mut self.membros {
            if let Some(Ocupacao::Vez(desde)) = membro.ocupacao {
                if agora.saturating_duration_since(desde) >= PRAZO_DA_VEZ {
                    tracing::warn!(%sessao, "nuvem: a vez venceu sem o NuvemPublicar");
                    membro.ocupacao = None;
                }
            }
        }
    }

    fn pedido(&mut self) -> u64 {
        let pedido = self.proximo_pedido;
        self.proximo_pedido = self.proximo_pedido.wrapping_add(1);
        pedido
    }

    /// O que `sessao` deveria assinar agora: a voz de quem está na mesma sala
    /// e pode falar, e as faixas de tela de quem ela pediu para assistir.
    fn desejadas(&self, sessao: SessionId) -> Vec<AAssinar> {
        let Some(eu) = self.membros.get(&sessao).filter(|m| m.ativo()) else {
            return Vec::new();
        };
        // As salas cuja voz esta sessão ouve e os donos das telas que ela
        // assiste. A ponte ouve e assiste por todos os membros antigos.
        let por_quem: Vec<&Membro> = if sessao == PONTE {
            self.antigos().map(|(_, m)| m).collect()
        } else {
            vec![eu]
        };
        let salas: BTreeSet<VoiceRoomId> = por_quem.iter().filter_map(|m| m.sala).collect();
        let donos: BTreeSet<PersonId> = por_quem
            .iter()
            .flat_map(|m| m.assiste.iter())
            .filter_map(|screen| self.telas.get(screen).copied())
            .collect();
        let mut desejadas = Vec::new();
        for (&outra, membro) in &self.membros {
            if outra == sessao || !membro.ativo() || membro.pessoa == eu.pessoa {
                continue;
            }
            let (Some(sfu), Some(pessoa)) = (membro.sfu.as_ref(), membro.pessoa) else {
                continue;
            };
            for faixa in &membro.publicadas {
                let quer = match faixa.tipo {
                    TipoDeFaixa::Voz => {
                        membro.fala && membro.sala.is_some_and(|s| salas.contains(&s))
                    }
                    TipoDeFaixa::Tela | TipoDeFaixa::Camera | TipoDeFaixa::SomDaTela => {
                        donos.contains(&pessoa)
                    }
                };
                if quer {
                    desejadas.push(AAssinar {
                        origem: (outra, faixa.nome.clone()),
                        sfu_de_quem_publica: sfu.clone(),
                        pessoa,
                        tipo: faixa.tipo,
                        remetente: faixa.remetente,
                    });
                }
            }
        }
        desejadas
    }

    /// Para cada membro sem nada em aberto, a próxima coisa: abrir, publicar,
    /// dar a vez, fechar o que sobra, assinar o que falta.
    fn reconciliar(&mut self, agora: Instant, efeitos: &mut Vec<Efeito>) {
        if !self.ligada {
            return;
        }
        // As prontas que não são mais publicadas por ninguém saem da lista.
        let publicadas: BTreeSet<Origem> = self
            .membros
            .iter()
            .filter(|(_, m)| m.ativo())
            .flat_map(|(&s, m)| m.publicadas.iter().map(move |p| (s, p.nome.clone())))
            .collect();
        self.prontas.retain(|o| publicadas.contains(o));
        self.sem_pacotes.retain(|o| publicadas.contains(o));
        let sessoes: Vec<SessionId> = self.membros.keys().copied().collect();
        for sessao in sessoes {
            let (desejadas, a_sondar): (Vec<AAssinar>, Vec<AAssinar>) = self
                .desejadas(sessao)
                .into_iter()
                .partition(|d| self.prontas.contains(&d.origem));
            for item in a_sondar {
                if self.sondando.contains(&item.origem) || self.sem_pacotes.contains(&item.origem) {
                    continue;
                }
                let pedido = self.pedido();
                self.sondando.insert(item.origem.clone());
                self.em_voo
                    .insert(pedido, (None, Proposito::Sondar(item.origem.clone())));
                efeitos.push(Efeito::Chamar {
                    pedido,
                    chamada: Chamada::Sondar {
                        de: (item.sfu_de_quem_publica, item.origem.1),
                    },
                });
            }
            let pedido = self.proximo_pedido;
            let Some(membro) = self.membros.get_mut(&sessao) else {
                continue;
            };
            if !membro.ligado || membro.ocupacao.is_some() {
                continue;
            }
            // A vez vem antes de fechar e de assinar: é a publicação dele que
            // os outros esperam para assinar. A oferta guardada (já com a
            // vez) sai antes, em `proxima`.
            if membro.quer_vez
                && membro.sfu.is_some()
                && membro.abrir_pendente.is_none()
                && membro.publicar_pendente.is_none()
            {
                membro.quer_vez = false;
                membro.ocupacao = Some(Ocupacao::Vez(agora));
                efeitos.push(Efeito::Mandar {
                    sessao,
                    mensagem: ServerMessage::NuvemSuaVez,
                });
                continue;
            }
            let Some((chamada, proposito)) = proxima(membro, desejadas, &mut self.chaveiro) else {
                continue;
            };
            membro.ocupacao = Some(Ocupacao::Chamando(pedido));
            self.proximo_pedido = self.proximo_pedido.wrapping_add(1);
            self.em_voo.insert(pedido, (Some(sessao), proposito));
            efeitos.push(Efeito::Chamar { pedido, chamada });
        }
    }
}

/// A próxima chamada de um membro sem nada em aberto, se houver.
fn proxima(
    membro: &mut Membro,
    desejadas: Vec<AAssinar>,
    chaveiro: &mut Chaveiro,
) -> Option<(Chamada, Proposito)> {
    if let Some(oferta) = membro.abrir_pendente.take() {
        return Some((Chamada::Abrir { oferta }, Proposito::Abrir));
    }
    let sfu = membro.sfu.clone()?;
    if let Some((oferta, faixas)) = membro.publicar_pendente.take() {
        let mut novas = Vec::with_capacity(faixas.len());
        for faixa in faixas {
            let Some(remetente) = chaveiro.remetente() else {
                tracing::error!("nuvem: os remetentes acabaram");
                return None;
            };
            novas.push(Publicada {
                mid: faixa.mid,
                nome: nome_de_faixa(),
                tipo: faixa.tipo,
                remetente,
            });
        }
        let pares = novas
            .iter()
            .map(|p| (p.mid.clone(), p.nome.clone()))
            .collect();
        return Some((
            Chamada::Publicar {
                sfu,
                oferta,
                faixas: pares,
            },
            Proposito::Publicar(novas),
        ));
    }
    let sobram: Vec<String> = membro
        .assinadas
        .iter()
        .filter(|a| !desejadas.iter().any(|d| d.origem == a.origem))
        .map(|a| a.mid.clone())
        .take(MAX_FAIXAS_POR_MENSAGEM)
        .collect();
    if !sobram.is_empty() {
        return Some((
            Chamada::Fechar {
                sfu,
                mids: sobram.clone(),
            },
            Proposito::Fechar { mids: sobram },
        ));
    }
    let faltam: Vec<AAssinar> = desejadas
        .into_iter()
        .filter(|d| !membro.assinadas.iter().any(|a| a.origem == d.origem))
        .take(MAX_FAIXAS_POR_MENSAGEM)
        .collect();
    if faltam.is_empty() {
        return None;
    }
    let de = faltam
        .iter()
        .map(|d| (d.sfu_de_quem_publica.clone(), d.origem.1.clone()))
        .collect();
    Some((Chamada::Assinar { sfu, de }, Proposito::Assinar(faltam)))
}

/// A tela e a câmera: as faixas que têm abertura.
const fn e_imagem(tipo: TipoDeFaixa) -> bool {
    matches!(tipo, TipoDeFaixa::Tela | TipoDeFaixa::Camera)
}

fn ligar_membro(
    sessao: SessionId,
    membro: &mut Membro,
    chave: &ServerMessage,
    efeitos: &mut Vec<Efeito>,
) {
    if membro.ligado {
        return;
    }
    membro.caiu = false;
    membro.tem_chave = true;
    membro.ligado = true;
    efeitos.push(Efeito::Mandar {
        sessao,
        mensagem: chave.clone(),
    });
    efeitos.push(Efeito::Mandar {
        sessao,
        mensagem: ServerMessage::NuvemLigada,
    });
}

#[cfg(test)]
#[path = "conducao_testes.rs"]
mod testes;
