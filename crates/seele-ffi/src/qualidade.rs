//! **O aviso de qualidade durante a ligação**: as barras de cada pessoa e a
//! frase que diz de que lado está o problema.
//!
//! # Por que existe
//!
//! Uma ligação pelo Wi-Fi picotou muito e ninguém soube por quê: o servidor
//! compunha o sinal de cada pessoa, a interface já não o desenhava no cartão,
//! e quem ouvia a voz picar não tinha como saber se a culpa era da internet
//! dele ou da do outro. Aqui se decide, **no núcleo e não na casca** (a regra
//! do topo de `base.js`: uma casca que sabe os limiares discorda da outra no
//! dia em que um dos dois muda), uma frase só, sem jargão, que some quando a
//! ligação melhora.
//!
//! # Com que número
//!
//! O `signal` de cada pessoa ([`Person::signal`]), que já atravessa o fio no
//! `PersonState`. O servidor o compõe do **caminho daquela pessoa até ele**: a
//! perda de subida da voz dela, a perda que ela relata da voz que ouve
//! (`ClientMessage::RelatoDeRecepcao`, protocolo 13) **descontada** da subida
//! de quem fala, o jitter relatado e a ida e volta do ICE
//! (`seele-server/src/sinal.rs`). É a regra «a voz de X chega ruim para mim e
//! boa para os outros ⇒ o problema é a minha descida; ruim para todos ⇒ a
//! subida de X» — feita pelo servidor, que é o único que vê as duas pontas. O
//! fio não muda.
//!
//! # Os limiares, e a medição que os escolheu
//!
//! Medidos em 01/12 (`docs/medidas/2026-12-01-voz-sob-wifi.md`): os 60 traces
//! da grade, reproduzidos no `JitterBuffer` **real** com a
//! `JanelaDeRecepcao` **real** (a perda que o cliente relata) e o `Signal`
//! **real** do servidor, um passo por segundo, nas quatro fases de relógio.
//! Fala contínua, buffer do produto. «Aceso» é a fração do tempo com a frase
//! na tela, pela regra abaixo:
//!
//! | perfil | sinal p50 | min | aceso, sem FEC | aceso, com FEC (modelado) |
//! |---|---|---|---|---|
//! | limpo (LAN) | 100 | 100 | **0 %** | 0 % |
//! | wifi-sem-perda (só travadas) | 97 | 96 | 0 % | 0 % |
//! | wifi1 | 89 | 77 | 12 % | 0 % |
//! | wifi3 | 82 | 73 | **58 %** | 31 % |
//! | inet+wifi2 | 78 | 68 | 76 % | 43 % |
//! | aleat5 (5 % aleatória) | 79 | 74 | 75 % | 0 % |
//!
//! - **Acende abaixo de [`ACENDE_ABAIXO_DE`] (80), depois de
//!   [`ACENDE_DEPOIS`] (3 s) seguidos.** A LAN limpa nunca sai de 100, e só
//!   as travadas do rádio (sem perda) não passam de 96: nenhuma das duas
//!   chega perto. O wifi3 passa abaixo de 80 em um terço dos segundos, em
//!   episódios de vários segundos. O 80 também deixa de fora a ida e volta
//!   sozinha: sem perda nem jitter, 200 ms dão sinal 82 e só passa de ~220 ms
//!   para baixo de 80 — latência alta não é «internet instável», e a voz não
//!   pica por ela.
//! - **Apaga em [`APAGA_EM`] (85) ou acima, depois de [`APAGA_DEPOIS`] (10 s)
//!   seguidos.** É a histerese que não deixa piscar: o sinal do wifi3 oscila
//!   entre 73 e 86 em ondas de 10 a 20 s, e entre 80 e 84 o estado não muda.
//!   Nos traces de 60 s a frase acende de uma a uma vez e meia por minuto no
//!   wifi3, com 5 ou com 10 s de espera; o que os 10 s compram é não apagar
//!   num respiro entre duas ondas e voltar logo depois (aceso 51 % do tempo
//!   com 5 s, 58 % com 10 s). O wifi1 (1 % em rajada) só acende no pior
//!   trecho. Traces de um minuto não medem o compasso de uma chamada longa.
//! - O sinal já chega suavizado (média móvel de α = 0,2 por segundo, no
//!   servidor); os 3 s aqui são sobre o número suavizado, e por isso uma
//!   rajada isolada não acende.
//!
//! # De que lado: o que a topologia deixa afirmar
//!
//! O sinal de uma pessoa é o do caminho dela **até o servidor**. Isso só
//! separa os lados quando cada pessoa tem o próprio caminho — e numa sala
//! hospedada na máquina de alguém da sala, essa pessoa não tem caminho
//! nenhum: ela entra por `127.0.0.1`, e o sinal dela fica em ~100 mesmo com
//! o Wi-Fi dela ruim. Na ligação pessoal (ADR 0068) é sempre assim: quem
//! recebe hospeda a sala. Por isso a regra depende de [`Anfitriao`]:
//!
//! - **[`Anfitriao::Ninguem`]** (um servidor que não roda na máquina de
//!   ninguém daqui, até onde esta conexão sabe): quem está instável é do
//!   próprio lado. Todos instáveis ao mesmo tempo é a rede do servidor, ou
//!   azar — a frase não culpa ninguém.
//! - **[`Anfitriao::Eu`]** (esta conexão é por loopback: o servidor roda
//!   aqui). O meu sinal não diz nada. Com **um** convidado só há um caminho, e
//!   não há como saber de que ponta dele está o problema: a frase não culpa
//!   ninguém. Com dois ou mais, todos instáveis ⇒ a minha internet; só alguns
//!   ⇒ a deles.
//! - **[`Anfitriao::Outro`]** (esta conexão discou o código de alguém: estou
//!   na sala pessoal dele, e ele está nela por loopback). Não sei qual pessoa
//!   do retrato é ele. A dois, é um caminho só: não culpa ninguém. Com três ou
//!   mais: se eu estou bem, o caminho até quem hospeda está bom, e quem está
//!   instável é do próprio lado; se eu estou instável e há **dois** ou mais
//!   bem (quem hospeda, que está sempre bem, e mais um convidado), a minha
//!   internet; se todos menos um estão instáveis, provavelmente é quem
//!   hospeda — mas não sei quem é, e a frase não culpa ninguém.
//!
//! # O que este aviso **não** sabe
//!
//! - **Um servidor hospedado em casa por alguém que joga da mesma máquina**,
//!   visto por um convidado, parece [`Anfitriao::Ninguem`]: o convidado não
//!   tem como saber que o anfitrião está em loopback. A dois, com o Wi-Fi de
//!   quem hospeda ruim, a frase diria «a sua internet» a quem está no cabo. O
//!   protocolo não diz quem hospeda, e o fio não muda nesta entrega.
//! - **Subida e descida não se separam na frase**: «a internet de João está
//!   instável» vale para as duas. A voz que pica é a de João para quem ouve,
//!   e a dos outros para João.
//! - O sinal inclui a ida e volta: acima de ~220 ms sem perda nenhuma ele
//!   passa de 80, e acende. Um caminho de 250 ms já atrapalha a conversa,
//!   mas a frase diria «instável» a uma ligação apenas longe.
//! - O que o servidor ainda não mediu vale 100 (`Signal::value`): uma pessoa
//!   calada, sem vídeo e que não ouve ninguém falar não tem perda medida.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use crate::types::{Person, SignalBand};

/// Abaixo deste sinal, sustentado por [`ACENDE_DEPOIS`], a pessoa está
/// instável. Ver a tabela no topo do módulo.
pub const ACENDE_ABAIXO_DE: u8 = 80;

/// Por quanto tempo seguido o sinal precisa ficar abaixo de
/// [`ACENDE_ABAIXO_DE`] para acender.
pub const ACENDE_DEPOIS: Duration = Duration::from_secs(3);

/// Neste sinal ou acima, sustentado por [`APAGA_DEPOIS`], a pessoa volta a
/// estar bem. O piso da faixa nominal (`NOMINAL_FLOOR`): entre 80 e 84 o
/// estado não muda, e é isso que não deixa a frase piscar.
pub const APAGA_EM: u8 = 85;

/// Por quanto tempo seguido o sinal precisa ficar em [`APAGA_EM`] ou acima
/// para apagar.
pub const APAGA_DEPOIS: Duration = Duration::from_secs(10);

/// Quem, desta sala, está na máquina do servidor — e portanto não tem
/// caminho, nem sinal que diga alguma coisa dele. Ver o topo do módulo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Anfitriao {
    /// Ninguém daqui, até onde esta conexão sabe: um servidor de fora.
    #[default]
    Ninguem,
    /// Esta máquina: a conexão é por loopback.
    Eu,
    /// Alguém da sala, sem que se saiba qual pessoa do retrato: esta conexão
    /// discou o código de alguém e está na sala pessoal dele.
    Outro,
}

/// De que lado a frase diz que está o problema.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum Lado {
    /// «A sua internet está instável.»
    Meu,
    /// «A internet de João está instável.» — a pessoa vem em
    /// [`Aviso::pessoa`].
    DeAlguem,
    /// Mais de uma pessoa, e não eu.
    DeAlgumas,
    /// Não dá para saber de que ponta: a frase não culpa ninguém.
    DaLigacao,
}

/// A frase que a ligação mostra, decidida. O texto é da casca
/// (`ui/frases.js`); o lado e a pessoa são daqui.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct Aviso {
    /// De que lado.
    pub lado: Lado,
    /// De quem, quando o lado é [`Lado::DeAlguem`].
    pub pessoa: Option<u64>,
}

/// As barras de uma pessoa.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct BarrasDaPessoa {
    /// Quem.
    pub id: u64,
    /// A faixa que as barras desenham: três na nominal, duas na degradada,
    /// uma na crítica. É a do sinal da pessoa, menos para quem está na
    /// máquina do servidor, que não tem sinal próprio — ver
    /// [`VigiaDaQualidade::observar`].
    pub faixa: SignalBand,
    /// Se esta pessoa, pela histerese, está instável agora.
    pub instavel: bool,
}

/// A qualidade da sala de voz em que esta conexão está.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct QualidadeDaSala {
    /// Uma por pessoa da sala, na ordem do retrato.
    pub pessoas: Vec<BarrasDaPessoa>,
    /// A frase, quando há uma.
    pub aviso: Option<Aviso>,
}

/// A histerese de uma pessoa.
#[derive(Debug, Clone, Copy, Default)]
struct Estado {
    instavel: bool,
    /// Desde quando o sinal está do outro lado do limiar que muda o estado:
    /// abaixo de [`ACENDE_ABAIXO_DE`] enquanto estável, em [`APAGA_EM`] ou
    /// acima enquanto instável. `None` enquanto não está.
    desde: Option<Instant>,
}

impl Estado {
    fn observar(&mut self, sinal: u8, agora: Instant) {
        let (atravessou, espera) = if self.instavel {
            (sinal >= APAGA_EM, APAGA_DEPOIS)
        } else {
            (sinal < ACENDE_ABAIXO_DE, ACENDE_DEPOIS)
        };
        if !atravessou {
            self.desde = None;
            return;
        }
        let desde = *self.desde.get_or_insert(agora);
        if agora.saturating_duration_since(desde) >= espera {
            self.instavel = !self.instavel;
            self.desde = None;
        }
    }
}

/// O vigia de uma conexão: guarda a histerese de cada pessoa entre um
/// retrato e o seguinte.
///
/// O tempo é o de quem chama. A janela pede o retrato duas vezes por segundo
/// enquanto a sessão está à vista, e outras telas pedem fora desse compasso;
/// como a regra é por tempo decorrido, e não por número de amostras, um
/// retrato a mais não acelera nada.
#[derive(Debug, Default)]
pub struct VigiaDaQualidade {
    estados: BTreeMap<u64, Estado>,
}

impl VigiaDaQualidade {
    /// Um vigia sem histórico.
    #[must_use]
    pub fn novo() -> Self {
        Self::default()
    }

    /// Uma olhada na sala de voz em que esta conexão está, `pessoas` como o
    /// retrato as traz (com [`Person::is_self`] marcando esta conexão).
    ///
    /// `None` com menos de duas pessoas: sozinho não há ligação a avisar. O
    /// histórico de quem saiu é esquecido.
    pub fn observar(
        &mut self,
        agora: Instant,
        anfitriao: Anfitriao,
        pessoas: &[Person],
    ) -> Option<QualidadeDaSala> {
        self.estados
            .retain(|id, _| pessoas.iter().any(|pessoa| pessoa.id == *id));
        if pessoas.len() < 2 {
            self.estados.clear();
            return None;
        }
        for pessoa in pessoas {
            self.estados
                .entry(pessoa.id)
                .or_default()
                .observar(pessoa.signal, agora);
        }
        let instavel = |pessoa: &Person| self.estados.get(&pessoa.id).is_some_and(|e| e.instavel);
        let aviso = atribuir(anfitriao, pessoas, instavel);
        let pessoas = pessoas
            .iter()
            .map(|pessoa| BarrasDaPessoa {
                id: pessoa.id,
                faixa: faixa_efetiva(anfitriao, pessoas, pessoa),
                instavel: instavel(pessoa),
            })
            .collect();
        Some(QualidadeDaSala { pessoas, aviso })
    }
}

/// A faixa das barras de uma pessoa.
///
/// Quem está na máquina do servidor não tem caminho, e o sinal dele (~100)
/// não diz nada. Para ele vale o **melhor** caminho que passa por ele: se até o
/// melhor está ruim, a rede dele está ruim; se algum está bom, a dele está. A
/// dois, isso é o caminho único da ligação — as barras dos dois cartões
/// dizem a mesma coisa, porque é uma coisa só.
fn faixa_efetiva(anfitriao: Anfitriao, pessoas: &[Person], pessoa: &Person) -> SignalBand {
    let melhor_dos_outros = |de: &Person| {
        pessoas
            .iter()
            .filter(|outra| outra.id != de.id)
            .max_by_key(|outra| outra.signal)
            .map_or(de.sync_band, |outra| outra.sync_band)
    };
    match anfitriao {
        Anfitriao::Eu if pessoa.is_self => melhor_dos_outros(pessoa),
        // A dois, o outro é quem hospeda: as barras dele são as do caminho,
        // que é o meu.
        Anfitriao::Outro if pessoas.len() == 2 && !pessoa.is_self => pessoas
            .iter()
            .find(|outra| outra.is_self)
            .map_or(pessoa.sync_band, |eu| eu.sync_band),
        _ => pessoa.sync_band,
    }
}

/// De que lado está o problema, pela topologia. Ver o topo do módulo.
fn atribuir(
    anfitriao: Anfitriao,
    pessoas: &[Person],
    instavel: impl Fn(&Person) -> bool,
) -> Option<Aviso> {
    let total = pessoas.len();
    let eu = pessoas.iter().find(|pessoa| pessoa.is_self);
    let eu_instavel = eu.is_some_and(&instavel);
    let instaveis: Vec<&Person> = pessoas.iter().filter(|p| instavel(p)).collect();
    let outros_instaveis: Vec<&Person> = instaveis
        .iter()
        .copied()
        .filter(|pessoa| !pessoa.is_self)
        .collect();
    let dos_outros = |outros: &[&Person]| match outros {
        [] => None,
        [so] => Some(Aviso {
            lado: Lado::DeAlguem,
            pessoa: Some(so.id),
        }),
        _ => Some(aviso(Lado::DeAlgumas)),
    };

    match anfitriao {
        Anfitriao::Ninguem => {
            if instaveis.is_empty() {
                None
            } else if instaveis.len() == total {
                Some(aviso(Lado::DaLigacao))
            } else if eu_instavel {
                Some(aviso(Lado::Meu))
            } else {
                dos_outros(&outros_instaveis)
            }
        }
        Anfitriao::Eu => {
            // O meu sinal é o de um loopback: só os convidados contam.
            let convidados = total - usize::from(eu.is_some());
            if outros_instaveis.is_empty() {
                None
            } else if convidados == 1 {
                Some(aviso(Lado::DaLigacao))
            } else if outros_instaveis.len() == convidados {
                Some(aviso(Lado::Meu))
            } else {
                dos_outros(&outros_instaveis)
            }
        }
        Anfitriao::Outro => {
            if instaveis.is_empty() {
                None
            } else if total == 2 {
                Some(aviso(Lado::DaLigacao))
            } else if !eu_instavel {
                // O meu caminho até quem hospeda está bom: a rede dele está
                // bem, e quem está instável é do próprio lado.
                dos_outros(&outros_instaveis)
            } else if instaveis.len() + 2 <= total {
                Some(aviso(Lado::Meu))
            } else {
                Some(aviso(Lado::DaLigacao))
            }
        }
    }
}

const fn aviso(lado: Lado) -> Aviso {
    Aviso { lado, pessoa: None }
}

/// O que uma conexão guarda para o aviso: quem hospeda, decidido ao abrir,
/// e a histerese, que anda a cada retrato.
#[derive(Debug, Default)]
pub struct QualidadeDaConexao {
    anfitriao: Anfitriao,
    vigia: std::sync::Mutex<VigiaDaQualidade>,
}

impl QualidadeDaConexao {
    /// Para uma conexão com este anfitrião.
    #[must_use]
    pub fn nova(anfitriao: Anfitriao) -> Self {
        Self {
            anfitriao,
            vigia: std::sync::Mutex::new(VigiaDaQualidade::novo()),
        }
    }

    /// Quem hospeda, pelo alvo que a conexão discou: o código de alguém é a
    /// sala pessoal dele ([`Anfitriao::Outro`]); um endereço de loopback é
    /// esta máquina ([`Anfitriao::Eu`] — a própria sala pessoal e o servidor
    /// do HOSPEDAR entram por `127.0.0.1`); o resto é de fora.
    #[must_use]
    pub fn anfitriao_do_alvo(
        codigo_de_pessoa: bool,
        endereco: Option<std::net::SocketAddr>,
    ) -> Anfitriao {
        if codigo_de_pessoa {
            Anfitriao::Outro
        } else if endereco.is_some_and(|endereco| endereco.ip().is_loopback()) {
            Anfitriao::Eu
        } else {
            Anfitriao::Ninguem
        }
    }

    /// Uma olhada na sala em que esta conexão está, se está em alguma.
    pub fn olhar(&self, salas: &[crate::types::VoiceRoom]) -> Option<QualidadeDaSala> {
        let pessoas = salas
            .iter()
            .find(|sala| sala.occupied_by_us)
            .map_or(&[][..], |sala| sala.people.as_slice());
        // Um cadeado envenenado é um retrato que entrou em pânico no meio da
        // conta: o estado de lá é uma histerese, e recomeçar dela é seguro.
        let mut vigia = self
            .vigia
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        vigia.observar(Instant::now(), self.anfitriao, pessoas)
    }
}

#[cfg(test)]
#[path = "testes/qualidade.rs"]
mod testes;
