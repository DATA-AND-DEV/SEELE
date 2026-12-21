//! A bomba: quem gira o laço da tela, e onde ele gira.
//!
//! [`crate::video`] sabe transformar um quadro capturado em [`QuadroCodificado`]
//! e [`crate::tela`] sabe escrever bytes num fluxo QUIC dentro de um teto.
//! **Nada chamava os dois em sequência**, e o sintoma era exato: apertar
//! «compartilhar» devolvia `ScreenShareUnavailable` com todas as peças prontas
//! na máquina. Este módulo é o laço que faltava.
//!
//! # As quatro decisões que este arquivo carrega
//!
//! 1. **Uma thread do sistema operacional, e não uma tarefa do runtime.** O §2
//!    da spec de compartilhamento de tela é explícito: *«o encoder mora numa
//!    thread própria, com prioridade abaixo do normal, e **nunca** no runtime
//!    que carrega os datagramas de voz nem perto do caminho de áudio»*. Uma
//!    `tokio::task` — mesmo com `spawn_blocking` — mora no mesmo executor que
//!    entrega os datagramas de voz; a única maneira de a promessa ser verdade é
//!    a thread ser nossa. O que este crate **não** consegue fazer é baixar a
//!    prioridade dela: `unsafe_code` é `forbid` no workspace e não existe API
//!    segura de prioridade de thread na `std`. Por isso [`ligar`] recebe
//!    `ao_nascer`, que roda **na thread nova** antes do primeiro quadro — é o
//!    lugar de quem tem a exceção nomeada (o `seele-ffi`, as bindings de áudio)
//!    chamar `setpriority`/`SetThreadPriority`. Quem não tem passa `|| {}`, e a
//!    ausência fica visível na chamada em vez de ficar escondida aqui.
//!
//! 2. **A thread não escreve na rede.** Ela devolve [`EventoDaBomba`] por um
//!    canal e quem tem a conexão escreve — [`escoar`]. Codificar é CPU e
//!    escrever é E/S; juntar os dois poria o encoder do lado de dentro do
//!    runtime da voz de novo, pela porta dos fundos.
//!
//! 3. **Trocar de degrau é recomeçar três coisas, não ajustar uma.** A
//!    resolução mora no cabeçalho de abertura do fluxo (§3.6), a
//!    `SCStreamConfiguration` é armada com largura e altura fixas, e o
//!    [`Codificador`](seele_video::codec::Codificador) recusa quadro de outro
//!    tamanho. Então um degrau novo é **captura nova, codificador novo, fluxo
//!    novo**, e é isso que a [`geração`](QuadroParaOFio::geracao) numera: um
//!    quadro só vale no fluxo da geração dele. O gatilho é o
//!    [`Ajuste::ResolucaoPedida`] que a onda 2 deixou pronto.
//!
//! 4. **Descarta antes de codificar, nunca enfileira imagem velha.** A regra é do §1 e
//!    `spikes/tela-no-codec` a mediu: enfileirando, a idade do quadro que sai
//!    cresce sem limite (958 ms de mediana em oito segundos, e nada nesse
//!    caminho para de crescer); descartando, ela fica em 3 ms. A captura já
//!    obedece por dentro. Com confirmação local do escoadouro, só se codifica
//!    o próximo quadro quando o anterior terminou de sair, incluindo as fatias
//!    da chave. Não se espera ACK de rede. Recusas excepcionais pedem chave;
//!    os deltas dependentes não chegam ao espelho nem ao fio. Os eventos de controle é que
//!    esperam — ver `pendentes`, e o comentário lá diz por que a ordem entre
//!    eles e os quadros não pode se perder.
//!
//! # O que este módulo **não** faz
//!
//! **Não mede o caminho, e agora alguém mede.** Quem mede é a
//! [`crate::caminho::Sonda`], do outro lado do canal: ela lê os contadores do
//! transporte enquanto **esta bomba** enche o cano — a tela é a coisa que
//! enche, e era essa a pergunta 2 do §8. O que chega aqui continua sendo o
//! resultado pronto, um [`TetoDeVideo`] com as três pernas do §5.1 já dentro
//! ([`crate::state::Room::teto_de_video`] junta os espectadores, a subida de
//! quem hospeda e a medida desta máquina), mais a [`SignalBand`] à parte.
//!
//! E a divisão de trabalho não mudou, porque ela é de propósito: RTT, jitter e
//! perda (ADR 0024) dizem se o caminho está **doendo**, e é a voz que os lê; o
//! `PathStats` do `quinn` diz quanto o caminho **aguentou**, e é a sonda que o
//! lê. São duas perguntas diferentes, e responder uma com a outra seria
//! inventar uma medida — ou cobrar duas vezes pelo mesmo sintoma, que é o que o
//! cabeçalho de [`crate::caminho`] chama de segunda armadilha.

mod cabecalhos;
mod memoria;

use memoria::FonteComMemoria;

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use seele_proto::ids::ScreenId;
use seele_proto::screen::{ScreenCodec, ScreenHeader, ScreenSource};
use seele_proto::signal::SignalBand;
use seele_video::codec::{Cadencia, QuadroCodificado, Resolucao};
use seele_video::BibliotecaDeVideo;
use tokio::sync::mpsc as canal;

use crate::tela::{
    intervalo_de_quadro, ErroDeTela, MotivoDeParada, MotivoDeQueda, TetoDeVideo, Transmissao,
};
use crate::video::{
    Ajuste, Captura, CapturaRecusou, Compartilhamento, ErroDeCompartilhamento, FonteDeQuadros,
    Passo,
};

/// O nome da thread do codificador.
///
/// Fixo e público porque é por ele que se acha o culpado num `sample`, num
/// Instruments ou num despejo de pilha — uma thread sem nome num relatório de
/// travamento é uma thread que ninguém sabe de quem é. E porque quem tiver como
/// baixar a prioridade dela de fora precisa saber o que procurar.
pub const NOME_DA_THREAD: &str = "seele-tela";

/// Quantos eventos cabem no canal entre a bomba e quem escreve no fio.
///
/// Oito, e o número tem forma: a 30 quadros por segundo são 266 ms de folga, que
/// é mais do que a fila de 262 ms do gargalo que `spikes/tela-no-transporte`
/// mediu. Maior que isso seria a fila que o §1 recusa; menor faria uma pausa de
/// escalonamento virar quadro largado.
pub const CAPACIDADE_DO_CANAL: usize = 8;

/// Quantas vezes a thread tenta entregar o próprio [`EventoDaBomba::Fim`].
///
/// Vinte tentativas de 5 ms são 100 ms de teimosia, que é o teto de quanto
/// [`Bomba::parar`] pode esperar por causa disto. O número existe para haver
/// teto: sem ele, um consumidor vivo e travado prenderia a junção para sempre.
const TENTATIVAS_DO_FIM: u32 = 20;

/// Quanto se espera entre duas tentativas de entregar o fim.
const ESPERA_ENTRE_TENTATIVAS: Duration = Duration::from_millis(5);

// ---------------------------------------------------------------------------
// O que entra e o que sai
// ---------------------------------------------------------------------------

/// O que se manda para a bomba.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ordem {
    /// O teto andou.
    ///
    /// Uma ordem só para as três coisas que o mexem, porque as três chegam pelo
    /// mesmo lugar e nenhuma delas é mais verdadeira que a outra: o sinal da voz
    /// mudando de faixa, alguém entrando ou saindo da sala (`ScreenViewers`), e
    /// a subida de quem hospeda sendo medida de novo (`HostUplink`). O N já mora
    /// **dentro** do [`TetoDeVideo`] pela perna de quem hospeda (§5.1) — quem
    /// mandasse a contagem por fora estaria pedindo à bomba que refizesse a
    /// conta que [`crate::tela`] já faz.
    Teto {
        /// O teto de agora, com as três pernas do §5.1 dentro dele.
        teto: TetoDeVideo,
        /// A faixa em que o sinal da voz está.
        faixa: SignalBand,
    },
    /// Alguém que está assistindo não tem de que predizer (§3.3).
    ///
    /// Sob demanda e nunca periódico: um quadro-chave de 1080p custa 65 KiB,
    /// quatro vezes um quadro comum, que são 446 ms do orçamento de 1200 kbps.
    Chave,
    /// Ativa confirmação local para descartar antes, nunca depois do encoder.
    ConfirmarQuadros,
    /// O envio terminou para este quadro (ou ele foi recusado). Não é ACK de rede.
    QuadroConcluido {
        /// Geração do fluxo.
        geracao: u64,
        /// Sequência local do quadro.
        sequencia: u64,
    },
    /// A pessoa mexeu nos próprios tetos (§5).
    ///
    /// Separada de [`Self::Teto`] porque as duas mexem em coisas diferentes e
    /// por motivos diferentes: aquela é a medida — o que a rede e a voz
    /// permitem agora — e esta é a escolha, que é teto e nunca piso. Quem as
    /// juntasse numa só faria a próxima medida apagar a escolha da pessoa, ou o
    /// contrário.
    ///
    /// **Recomeça o fluxo.** Uma resolução nova pede um cabeçalho novo, e o
    /// cabeçalho vai na abertura: não há como dizer «daqui para frente é 720p»
    /// dentro de um fluxo que abriu dizendo 1080p. Quem assiste vê a imagem
    /// piscar uma vez, e é o preço honesto de trocar de tamanho.
    Escolha {
        /// A altura máxima escolhida.
        resolucao: Resolucao,
        /// A cadência máxima escolhida.
        cadencia: Cadencia,
    },
    /// Pelo canal, uma chave passou do balde e saiu deixando dívida, que só
    /// estará paga em `cheio_em`.
    ///
    /// Duas consequências, as duas na bomba: nenhuma chave é codificada antes
    /// disso — ela seria jogada fora pelo balde, e era o que acontecia a cada
    /// tique —, e o degrau desce um, para a próxima chave caber e os deltas
    /// voltarem a passar. No degrau mais baixo só a primeira vale.
    ///
    /// **De um fluxo só.** A ordem diz de qual geração veio a chave, e a bomba
    /// ignora a de um fluxo que já acabou: sem isso, uma chave de 1080p que
    /// chegasse depois de a pessoa escolher 720p descia o degrau novo, e uma
    /// chave grande custava dois degraus pela transmissão inteira.
    ChaveAcimaDoBalde {
        /// O fluxo da chave que deixou a dívida.
        geracao: u64,
        /// Quando o balde do canal volta a encher.
        cheio_em: Instant,
    },
    /// A pessoa apertou parar.
    Parar,
}

/// Um quadro codificado, endereçado a um fluxo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuadroParaOFio {
    /// Sequência local, usada apenas para liberar o próximo tique de codificação.
    pub sequencia: u64,
    /// De que fluxo este quadro é.
    ///
    /// **Sem isto o degrau novo entrega lixo.** Entre o instante em que a bomba
    /// refaz o codificador e o instante em que quem tem a conexão abre o fluxo
    /// novo cabe um quadro do codificador antigo; escrevê-lo no cabeçalho novo
    /// faria quem recebe decodificar 1080p como se fosse 720p. A geração é o
    /// que deixa [`escoar`] jogá-lo fora sem precisar adivinhar.
    pub geracao: u64,
    /// Se dá para começar a decodificar por ele.
    pub chave: bool,
    /// Os bytes, em Annex-B, como o encoder os produziu.
    pub bytes: Vec<u8>,
}

/// O que a bomba tem a dizer.
///
/// **A ordem entre eles é o contrato.** Um [`EventoDaBomba::Fluxo`] sempre chega
/// antes do primeiro quadro daquela geração, e um quadro nunca chega antes do
/// fluxo dele. É o que permite a [`escoar`] ser um laço sem estado escondido.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventoDaBomba {
    /// Um fluxo novo tem de ser aberto antes do próximo quadro.
    ///
    /// Sai na abertura e a cada troca de degrau, e as duas são a mesma coisa
    /// pelo motivo do §3.6: a resolução mora no cabeçalho, então mudá-la é abrir
    /// outro fluxo. Um caminho só para os dois casos é um caminho só para errar.
    Fluxo {
        /// A geração que os próximos quadros vão carregar.
        geracao: u64,
        /// O degrau com que o codificador foi armado — o que **está saindo**, e
        /// não o que foi pedido (§5).
        resolucao: Resolucao,
        /// Dimensões efetivas pares; o degrau limita sua área.
        medidas: (usize, usize),
        /// O teto que está valendo, para o balde do fluxo novo.
        teto_bps: u32,
    },
    /// Só a banda mudou; o fluxo continua o mesmo.
    ///
    /// É um `SetOption` no encoder e um balde reajustado no fluxo, e nenhum dos
    /// dois custa quadro-chave — que é a razão de [`Ajuste`] separar este caso
    /// do de cima.
    Teto {
        /// O teto que passou a valer.
        teto_bps: u32,
    },
    /// Um quadro pronto para [`Transmissao::enviar_quadro`].
    Quadro(QuadroParaOFio),
    /// Um pacote de som já codificado, para ir junto com a imagem.
    ///
    /// Separado do [`Self::Quadro`] porque o destino no fio é outro tipo de
    /// quadro, e porque ele **não passa pelo teto**: o som custa menos de 3% do
    /// orçamento do vídeo e é a metade da transmissão que continua útil quando a
    /// imagem engasga.
    Som(Vec<u8>),
    /// Um tique sem quadro novo, para o que ficou pela metade poder andar.
    ///
    /// Existe por um defeito de campo: «a tela ficou travada pra mim que estou
    /// compartilhando e pra quem tá assistindo, em um frame só».
    ///
    /// Um quadro-chave viaja em [`FATIAS_DO_QUADRO_CHAVE`] fatias, e
    /// [`Transmissao::enviar_quadro`] escreve **uma por chamada** — e só é
    /// chamada quando um quadro novo chega. Nos dois tiques que não produzem
    /// quadro, `SemQuadro` e `PuladoPeloTeto`, ela não era chamada, e o
    /// quadro-chave em voo parava no ar. Enquanto ele está em voo todo quadro
    /// que chega é descartado, inclusive o do espelho local: por isso quem
    /// compartilha congela junto com quem assiste, e não sobra nem sintoma que
    /// separe os dois.
    ///
    /// Não é preciso a tela estar parada. `PuladoPeloTeto` é o controle de taxa
    /// do OpenH264 pulando por conta própria — 16,2% dos quadros em 1080p no
    /// teto de 1200 kbps —, e quatro pulos seguidos bastam.
    ///
    /// É a metade que faltava do conserto que o som já tinha: «um tique sem
    /// imagem nova — a tela parada — não é um tique sem som» está escrito em
    /// [`Bomba::escoar_som`] desde então. Também não é um tique sem fatia.
    ///
    /// [`FATIAS_DO_QUADRO_CHAVE`]: crate::tela::FATIAS_DO_QUADRO_CHAVE
    Escoar,
    /// O vídeo parou, com motivo (§3.2).
    ///
    /// **A bomba continua viva.** Parar é a resposta do produto a um sinal
    /// crítico ou a um teto abaixo do piso, e as duas coisas voltam sozinhas: a
    /// próxima [`Ordem::Teto`] que couber rearma o codificador e sai um
    /// [`EventoDaBomba::Fluxo`] novo. Uma bomba que morresse aqui obrigaria a
    /// casca a distinguir «parou porque o sinal caiu» de «parou porque a pessoa
    /// apertou», que é justamente a distinção que o §3.6 quer manter.
    Parou(MotivoDeParada),
    /// A thread acabou, e com que erro se houve um.
    ///
    /// Sempre o último. `None` é o fim pedido — [`Ordem::Parar`], ou a
    /// [`Bomba`] largada. `Some` é a bomba que **morreu**: ninguém mandou, e
    /// quem escoa devolve isto como [`ErroDeTela::Produtor`] para o motor do
    /// enlace encerrar a transmissão de verdade e dizer por quê.
    Fim(Option<QuedaDaBomba>),
}

/// Por que a bomba morreu sem ninguém mandar.
///
/// **O motivo é enumerado e o detalhe é texto**, e os dois têm leitores
/// diferentes. O motivo atravessa até a casca, que escreve «o codificador
/// recusou» ou «a captura parou» na língua da pessoa. O detalhe é o que o
/// sistema disse, e vai ao `seele.log`: era só ele que existia, numa `String`,
/// e uma `String` não deixa ninguém escolher a frase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuedaDaBomba {
    /// O que recusou: o codificador ou a captura.
    pub motivo: MotivoDeQueda,
    /// O que o sistema disse, cru. Serve a quem depura e não a quem usa.
    pub detalhe: String,
}

impl QuedaDaBomba {
    /// O codificador recusou: ao armar, num quadro, ou ao trocar de degrau.
    fn do_codificador(erro: &impl std::fmt::Display) -> Self {
        Self {
            motivo: MotivoDeQueda::Codificador,
            detalhe: erro.to_string(),
        }
    }

    /// A captura recusou entregar a imagem.
    fn da_captura(erro: &CapturaRecusou) -> Self {
        Self {
            motivo: MotivoDeQueda::Captura,
            detalhe: erro.to_string(),
        }
    }

    /// A captura acabou sozinha no meio: a janela transmitida fechou, ou o
    /// sistema parou o fluxo.
    fn da_captura_que_acabou(detalhe: String) -> Self {
        Self {
            motivo: MotivoDeQueda::Captura,
            detalhe,
        }
    }
}

/// **A captura acabou → a transmissão cai, com o motivo `Captura`.**
///
/// A decisão inteira, fora do laço para ter teste sem codec e em qualquer
/// sistema. `None` é seguir: não há fonte (o vídeo está pausado pelo sinal, e
/// a captura foi largada de propósito), ou a fonte está viva — inclusive a que
/// não entrega quadro porque a tela não muda.
///
/// # O defeito
///
/// Fechar a janela compartilhada deixava a transmissão «no ar» e congelada.
/// As duas capturas sabiam (o `on_closed` da WGC, o `didStopWithError` da
/// ScreenCaptureKit) e ninguém perguntava: para o laço, `tomar()` devolvendo
/// `None` era só mais um tique de tela parada. O servidor seguia anunciando a
/// tela, o botão seguia em PARAR DE COMPARTILHAR, e quem assistia ficava
/// olhando o último quadro.
///
/// Daqui em diante o caminho é o que já existia para a bomba que morre:
/// [`EventoDaBomba::Fim`] com erro, [`ErroDeTela::Produtor`], e o motor do
/// enlace encerra de verdade, avisa o servidor e diz por quê.
fn queda_se_a_captura_acabou(fonte: Option<&impl FonteDeQuadros>) -> Option<QuedaDaBomba> {
    fonte
        .and_then(FonteDeQuadros::acabou)
        .map(QuedaDaBomba::da_captura_que_acabou)
}

impl std::fmt::Display for QuedaDaBomba {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.detalhe)
    }
}

// ---------------------------------------------------------------------------
// O arranjo e a alça
// ---------------------------------------------------------------------------

/// Com o que a bomba começa.
///
/// Uma estrutura e não quatro argumentos porque três deles são teto (§5) e o
/// quarto é a medida por baixo — vê-los juntos na chamada é o que impede alguém
/// de passar a escolha da pessoa onde vai o degrau do teto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Arranjo {
    /// O teto, com as três pernas do §5.1.
    pub teto: TetoDeVideo,
    /// A faixa em que o sinal da voz está agora.
    pub faixa: SignalBand,
    /// A resolução que a pessoa escolheu, que é teto e nunca piso (§5).
    pub escolha_de_resolucao: Resolucao,
    /// A cadência que a pessoa escolheu, também teto.
    pub cadencia: Cadencia,
    /// O que cede primeiro quando o orçamento aperta. Ver
    /// [`seele_core::tela::Prioridade`](crate::tela::Prioridade).
    pub prioridade: crate::tela::Prioridade,
    /// Se o som da fonte vai junto com a imagem.
    ///
    /// # Por que ele é uma escolha, e de quem
    ///
    /// R21 da revisão da v15. Três controles distintos precisam existir, e este é
    /// o **de quem envia**: «incluir áudio». Os outros dois são o volume de quem
    /// assiste — `Voice::set_volume_da_tela` — e a exclusão do áudio do SEELE na
    /// captura, que é comportamento padrão onde o sistema a suporta e **não
    /// existe** onde ele não suporta (ver
    /// `seele_video::exclusao_do_som_deste_processo`).
    ///
    /// É esta escolha que dá uma saída a quem está num sistema sem exclusão: em
    /// vez de o produto afirmar que o eco foi resolvido, ele diz que naquela
    /// máquina a saída inteira entra, e oferece transmitir sem áudio.
    ///
    /// `true` é o padrão de quem não escolheu, porque o som é o que se espera de
    /// um vídeo compartilhado — e é por isso que a limitação precisa estar
    /// **escrita na tela**, e não só disponível num interruptor.
    pub com_som: bool,
}

/// A alça de uma bomba viva.
///
/// Largar a alça para a bomba: o [`Drop`] manda [`Ordem::Parar`] e espera a
/// thread. É a segunda maneira de parar, e existe para que um caminho de erro
/// que esqueça de parar não deixe uma thread codificando uma tela que ninguém
/// está vendo.
#[derive(Debug)]
pub struct Bomba {
    ordens: mpsc::Sender<Ordem>,
    thread: Option<JoinHandle<()>>,
    largados: Arc<AtomicU64>,
    codificador: CodificadorEmUso,
}

/// Qual codificador de vídeo a bomba armou, dito pela thread dela a quem está
/// do lado de fora.
///
/// **O motor sabia e a tela não contava.** O `armar` escolhe entre o
/// codificador do sistema e o de software, e a escolha só ia ao `seele.log`:
/// quem transmitia e via a CPU subir não tinha como saber que tinha caído para
/// software. Esta placa é por onde o nome sai da thread.
///
/// Uma placa compartilhada, como os `largados`, e não um campo do
/// [`EventoDaBomba::Fluxo`]: o nome é o da máquina (num Mac o VideoToolbox,
/// noutra o de software), e o fluxo é comparado inteiro pelos testes do
/// contrato de ordem, que não podem depender de em que máquina rodam.
///
/// **Escrita antes de o `Fluxo` sair**, na mesma thread: quem lê ao receber o
/// fluxo acha o nome do codificador que o abriu, ou o de um mais novo.
#[derive(Debug, Clone, Default)]
pub struct CodificadorEmUso(Arc<std::sync::Mutex<Option<String>>>);

impl CodificadorEmUso {
    /// A bomba registra a abertura ou a troca de motor neste mesmo fluxo.
    pub fn dizer(&self, nome: &str) {
        // Um cadeado envenenado fica com o nome de antes: é uma `String`, e
        // quem a escreve não entra em pânico com ela na mão.
        let mut guardado = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if guardado.as_deref() != Some(nome) {
            *guardado = Some(nome.to_owned());
        }
    }

    /// O nome do codificador armado. `None` enquanto nenhum armou, e sempre
    /// numa transmissão que a bomba não codifica (a câmera, que a janela
    /// codifica: ver `crate::de_fora`).
    #[must_use]
    pub fn nome(&self) -> Option<String> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}

impl Bomba {
    /// Diz que o teto andou.
    ///
    /// Devolve `false` quando a thread já acabou — o que não é erro: é a mesma
    /// coisa que o `Fim` que já saiu pelo canal de eventos disse.
    pub fn teto(&self, teto: TetoDeVideo, faixa: SignalBand) -> bool {
        self.ordens.send(Ordem::Teto { teto, faixa }).is_ok()
    }

    /// Diz que a pessoa mexeu nos próprios tetos. Ver [`Ordem::Escolha`].
    ///
    /// Devolve `false` quando a thread já acabou, como [`Self::teto`].
    pub fn escolha(&self, resolucao: Resolucao, cadencia: Cadencia) -> bool {
        self.ordens
            .send(Ordem::Escolha {
                resolucao,
                cadencia,
            })
            .is_ok()
    }

    /// Pede um quadro-chave (§3.3).
    ///
    /// Pedir duas vezes antes do próximo tique produz **um** quadro-chave: a
    /// bomba guarda uma vaga e não uma fila, pela mesma conta que
    /// [`crate::state::Room::chave_pedida`] faz do outro lado.
    pub fn chave(&self) -> bool {
        self.ordens.send(Ordem::Chave).is_ok()
    }

    /// Devolve a alça do escoadouro para confirmação local e pedido de chave. Ver
    /// [`PedidoDeChave`].
    #[must_use]
    pub fn pedido_de_chave(&self) -> PedidoDeChave {
        PedidoDeChave(self.ordens.clone(), self.codificador.clone())
    }

    /// Qual codificador de vídeo está armado. Ver [`CodificadorEmUso`].
    #[must_use]
    pub fn codificador(&self) -> Option<String> {
        self.codificador.nome()
    }

    /// Quantos quadros foram largados por quem escreve estar atrasado.
    ///
    /// Não é perda de rede e não é erro: é o §1 valendo na fronteira. Vale para
    /// a tela de diagnóstico, ao lado dos descartes do próprio teto.
    #[must_use]
    pub fn largados(&self) -> u64 {
        self.largados.load(Ordering::Relaxed)
    }

    /// Para a bomba e espera a thread acabar.
    ///
    /// Bloqueia por no máximo um intervalo de quadro — 200 ms no pior caso, que
    /// é o piso de 5 quadros por segundo. Chamar isto é melhor que largar a alça
    /// só por ser explícito; o [`Drop`] faz o mesmo.
    pub fn parar(mut self) {
        self.encerrar();
    }

    fn encerrar(&mut self) {
        let _ = self.ordens.send(Ordem::Parar);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Bomba {
    fn drop(&mut self) {
        self.encerrar();
    }
}

/// Liga a bomba: cria a thread e devolve a alça e o canal de eventos.
///
/// `ao_nascer` roda **na thread nova**, antes de qualquer captura, e é onde a
/// prioridade do §2 é baixada por quem tiver como — ver o cabeçalho deste
/// módulo. `|| {}` é uma resposta legítima, e é a que este crate consegue dar
/// sozinho.
///
/// Nada de vídeo acontece aqui: a captura e o codificador nascem **dentro** da
/// thread, e o primeiro [`EventoDaBomba::Fluxo`] é o que diz que deu certo. Um
/// erro de armar volta por [`EventoDaBomba::Fim`], pelo mesmo caminho de todo o
/// resto — quem chama tem um lugar só para olhar em vez de dois.
///
/// # Errors
///
/// [`std::io::Error`] se o sistema não cria a thread.
pub fn ligar<C>(
    biblioteca: BibliotecaDeVideo,
    captura: C,
    arranjo: Arranjo,
    ao_nascer: impl FnOnce() + Send + 'static,
) -> std::io::Result<(Bomba, canal::Receiver<EventoDaBomba>)>
where
    C: Captura,
{
    let (manda_ordem, recebe_ordem) = mpsc::channel();
    let (manda_evento, recebe_evento) = canal::channel(CAPACIDADE_DO_CANAL);
    let largados = Arc::new(AtomicU64::new(0));
    let codificador = CodificadorEmUso::default();

    let laco = Laco {
        // Um codificador por transmissão, com o perfil de som de tela
        // (`codificador_do_som`). `None` é uma máquina cujo Opus não abriu: a
        // imagem continua indo, muda.
        //
        // **E `None` também quando quem envia escolheu não incluir áudio.** Não é
        // só não codificar: `escoar_som` desiste na primeira linha quando não há
        // codificador, então a captura de som nem é lida — que é o que «sem
        // áudio» tem de querer dizer numa máquina onde a captura leva a conversa
        // inteira. Ver `Arranjo::com_som`.
        som: codificador_do_som(arranjo.com_som),
        conta_do_som: (0, 0),
        sobra: VecDeque::new(),
        biblioteca,
        captura,
        fonte: None,
        ultima_chave: Instant::now(),
        chave_segura_ate: None,
        limite_por_chave: None,
        arranjo,
        compartilhamento: None,
        geracao: 0,
        sequencia: 0,
        confirmar_quadros: false,
        aguardando_quadro: None,
        pendentes: VecDeque::new(),
        fechado: false,
        ordens: recebe_ordem,
        para: manda_evento,
        largados: Arc::clone(&largados),
        codificador: codificador.clone(),
    };

    let thread = thread::Builder::new()
        .name(NOME_DA_THREAD.to_owned())
        .spawn(move || {
            ao_nascer();
            laco.rodar();
        })?;

    Ok((
        Bomba {
            ordens: manda_ordem,
            thread: Some(thread),
            largados,
            codificador,
        },
        recebe_evento,
    ))
}

// ---------------------------------------------------------------------------
// O laço, que mora na thread
// ---------------------------------------------------------------------------

/// O que fazer depois de uma ordem.
enum Andamento {
    /// Continuar.
    Segue,
    /// Acabou — a pessoa pediu, ou não há mais ninguém do outro lado.
    Para,
}

/// Sem chave há este tempo, a próxima é pedida, com a fonte mexendo ou não.
///
/// O GOP do codificador conta quadros, e não tempo: a 2 quadros por segundo —
/// a WGC numa área de trabalho quase parada — 60 quadros são 30 s, e com a
/// janela parada são nunca. Esta é a rede para o pedido de chave que se perdeu.
///
/// **A conta da banda.** O custo é `chave × 8 / intervalo`, e só existe quando
/// nenhuma chave saiu no intervalo — com a fonte mexendo a 30 quadros o GOP já
/// manda uma a cada 2 s, e esta não soma nada. Uma chave de 1080p com texto
/// fica entre 30 e 100 KB: a 5 s, 48 a 160 kbps; com a janela parada, o resto
/// do teto está ocioso, porque não há delta nenhum para mandar. A medida da
/// RTX (`MEDIDAS-NA-RTX.md`, M4) fecha o número.
const CHAVE_POR_TEMPO: Duration = Duration::from_secs(5);

/// Se a última chave saiu há [`CHAVE_POR_TEMPO`] ou mais.
fn chave_vencida(ultima: Instant, agora: Instant) -> bool {
    agora.saturating_duration_since(ultima) >= CHAVE_POR_TEMPO
}

/// O menor intervalo entre duas chaves pedidas, por fluxo, venha o pedido de
/// onde vier — quem assiste, quem escoa, a chave por tempo — e pelo caminho
/// que for. A primeira depois de um segundo quieto sai na hora.
///
/// Um par que pede sem parar custa, no máximo, uma chave por segundo de CPU a
/// quem transmite, e não uma por tique. Quem assiste honestamente já espera de
/// 1 a 16 s entre pedidos (`palco-imagem.js`), e o caminho por mídia já tinha
/// 2 s (`ENTRE_CHAVES_PELA_MIDIA`); este é o piso para todos.
const ENTRE_CHAVES: Duration = Duration::from_secs(1);

/// Se um pedido de chave pode ser atendido agora: um segundo desde a última, e
/// o balde do canal sem dívida ([`Ordem::ChaveAcimaDoBalde`]).
fn chave_liberada(ultima: Instant, segura_ate: Option<Instant>, agora: Instant) -> bool {
    agora.saturating_duration_since(ultima) >= ENTRE_CHAVES
        && segura_ate.is_none_or(|ate| agora >= ate)
}

/// O degrau logo abaixo, ou `None` no mais baixo.
fn degrau_abaixo(resolucao: Resolucao) -> Option<Resolucao> {
    let i = Resolucao::TODAS.iter().position(|r| *r == resolucao)?;
    i.checked_sub(1)
        .and_then(|j| Resolucao::TODAS.get(j).copied())
}

/// O menor dos dois degraus.
fn menor_degrau(a: Resolucao, b: Resolucao) -> Resolucao {
    let posicao = |r: Resolucao| Resolucao::TODAS.iter().position(|x| *x == r);
    if posicao(a) <= posicao(b) {
        a
    } else {
        b
    }
}

struct Laco<C: Captura> {
    biblioteca: BibliotecaDeVideo,
    captura: C,
    /// A fonte da captura, com a última imagem guardada para o pedido de
    /// chave com a janela parada (`memoria`).
    fonte: Option<FonteComMemoria<C::Fonte>>,
    /// Quando saiu a última chave, para a chave por tempo
    /// ([`CHAVE_POR_TEMPO`]) e o piso entre chaves ([`ENTRE_CHAVES`]).
    ultima_chave: Instant,
    /// Nenhuma chave antes deste instante: o balde do canal está em dívida
    /// ([`Ordem::ChaveAcimaDoBalde`]). Um fluxo novo tem balde novo e zera.
    chave_segura_ate: Option<Instant>,
    /// O degrau mais alto que esta transmissão pode usar depois de uma chave
    /// que não coube no balde. Um teto melhor não o sobe (seria voltar às
    /// fotos); só a pessoa o solta, escolhendo de novo ([`Ordem::Escolha`]).
    /// Se a chave voltar a não caber, ele desce de novo.
    limite_por_chave: Option<Resolucao>,
    arranjo: Arranjo,
    compartilhamento: Option<Compartilhamento>,
    geracao: u64,
    sequencia: u64,
    confirmar_quadros: bool,
    aguardando_quadro: Option<(u64, u64)>,
    /// Eventos de controle que não couberam no canal ainda.
    ///
    /// **Eles esperam e os quadros não**, e a assimetria é o ponto: perder um
    /// [`EventoDaBomba::Fluxo`] faria os quadros da geração seguinte serem
    /// escritos num cabeçalho que anuncia outra resolução, enquanto perder um
    /// quadro é a política desta casa desde `specs/03-audio.md`. Enquanto houver
    /// pendente, nenhum quadro passa na frente — é o que mantém a ordem que o
    /// [`EventoDaBomba`] promete.
    pendentes: VecDeque<EventoDaBomba>,
    fechado: bool,
    ordens: mpsc::Receiver<Ordem>,
    para: canal::Sender<EventoDaBomba>,
    largados: Arc<AtomicU64>,
    /// Por onde o nome do codificador de vídeo sai desta thread. Ver
    /// [`CodificadorEmUso`].
    codificador: CodificadorEmUso,
    /// O codificador do som da tela, quando esta máquina tem um.
    ///
    /// `None` é uma transmissão muda, e não uma transmissão que não sai: a
    /// imagem é o assunto, e o som é o que a acompanha.
    som: Option<seele_audio::codec::VoiceEncoder>,
    /// Quantas amostras a captura já entregou, e quantos pacotes saíram.
    ///
    /// **Existe para o log dizer onde o som parou**, e não para telemetria. As
    /// duas metades separadas porque elas apontam para lugares diferentes: zero
    /// amostras é a captura não entregando — o dispositivo não abriu, ou o
    /// sistema não empresta a saída. Amostras sem pacotes é tudo o que chegou
    /// ser silêncio exato, ou o codificador recusando.
    ///
    /// Sem os dois separados, «a transmissão saiu muda» é uma frase sem lugar
    /// para procurar — e foi assim que ela chegou de campo duas vezes.
    conta_do_som: (u64, u64),
    /// As amostras que sobraram de um pacote de 20 ms para o próximo.
    ///
    /// A captura entrega o que juntou desde o último tique, e o tique do vídeo
    /// não é múltiplo do passo do codec. Sem esta sobra, cada tique jogaria fora
    /// o resto — que é um pedaço de som a cada 33 ms, ou seja, um chiado.
    sobra: VecDeque<f32>,
}

impl<C: Captura> Laco<C> {
    fn rodar(mut self) {
        let erro = self.girar();
        // **O `Fim` é a única mensagem que não pode ser largada**, e por isso
        // ele é o único ponto deste arquivo que insiste: é ela que distingue
        // «a thread parou porque mandaram» de «a thread morreu», e quem espera
        // não tem outra maneira de saber qual das duas foi. Insiste por pouco
        // tempo e com teto — o canal pode estar cheio de quadros que ninguém
        // teve tempo de ler —, e desiste calado se o outro lado sumiu, porque
        // aí o fim já aconteceu de fato.
        let mut evento = EventoDaBomba::Fim(erro);
        for _ in 0..TENTATIVAS_DO_FIM {
            match self.para.try_send(evento) {
                Ok(()) => return,
                Err(canal::error::TrySendError::Full(devolvido)) => {
                    evento = devolvido;
                    thread::sleep(ESPERA_ENTRE_TENTATIVAS);
                }
                Err(canal::error::TrySendError::Closed(_)) => return,
            }
        }
    }

    /// O laço inteiro. Devolve o erro que o matou, se houve um.
    fn girar(&mut self) -> Option<QuedaDaBomba> {
        let mut pedido_de_chave = false;

        if let Err(erro) = self.armar() {
            return Some(erro);
        }
        let mut proximo = Instant::now();

        loop {
            // Parado não gira em vazio: sem teto não há o que codificar, e
            // queimar CPU para não produzir nada é exatamente a disputa com a
            // voz que o §2 proíbe. Espera por uma ordem, que é a única coisa
            // que pode desparar.
            while self.compartilhamento.is_none() {
                let Ok(ordem) = self.ordens.recv() else {
                    return None;
                };
                match self.aplicar(ordem, &mut pedido_de_chave) {
                    Ok(Andamento::Segue) => {}
                    Ok(Andamento::Para) => return None,
                    Err(erro) => return Some(erro),
                }
                if self.fechado {
                    return None;
                }
                proximo = Instant::now();
            }

            loop {
                match self.ordens.try_recv() {
                    Ok(ordem) => match self.aplicar(ordem, &mut pedido_de_chave) {
                        Ok(Andamento::Segue) => {}
                        Ok(Andamento::Para) => return None,
                        Err(erro) => return Some(erro),
                    },
                    Err(mpsc::TryRecvError::Empty) => break,
                    // A alça morreu sem passar por `parar`. É o mesmo fim.
                    Err(mpsc::TryRecvError::Disconnected) => return None,
                }
            }
            if self.fechado {
                return None;
            }
            // Uma ordem pode ter parado o vídeo. Volta ao topo para esperar em
            // vez de codificar sem teto.
            if self.compartilhamento.is_none() {
                continue;
            }

            // Antes do tique, e a cada um: a captura que acabou não entrega
            // mais quadro, e o tique leria isso como tela parada para sempre.
            if let Some(queda) = queda_se_a_captura_acabou(self.fonte.as_ref()) {
                return Some(queda);
            }

            self.escoar_pendentes();
            // A chave por tempo: quem perdeu o pedido, ou o pedido que se
            // perdeu, volta a ver imagem sem ninguém mexer na janela.
            let agora = Instant::now();
            if chave_vencida(self.ultima_chave, agora) {
                pedido_de_chave = true;
            }
            // O pedido fica guardado; só é levado ao codificador quando pode
            // sair ([`ENTRE_CHAVES`], e o balde sem dívida).
            let chave_agora =
                pedido_de_chave && chave_liberada(self.ultima_chave, self.chave_segura_ate, agora);
            // A captura já guarda só o quadro mais recente. Esperar aqui mantém
            // as referências H.264 intactas e continua escoando áudio e chave.
            let passo = if (self.confirmar_quadros && self.aguardando_quadro.is_some())
                || !self.pendentes.is_empty()
                || self.para.capacity() == 0
            {
                Ok(Passo::SemQuadro)
            } else {
                // Chave pedida e janela parada: a última imagem volta ao
                // codificador e sai como chave (`memoria`).
                if chave_agora {
                    if let Some(fonte) = self.fonte.as_ref() {
                        fonte.repetir_se_parada(agora);
                    }
                }
                self.tique(chave_agora)
            };
            match passo {
                Ok(Passo::SemQuadro | Passo::PuladoPeloTeto) => self.pedir_escoamento(),
                Ok(Passo::Quadro(codificado)) => {
                    // O pedido só é atendido quando o quadro-chave de fato saiu:
                    // o controle de taxa do OpenH264 pula quadros por conta
                    // própria — 16,2% em 1080p no teto de 1200 kbps —, e apagar
                    // o pedido num quadro pulado deixaria quem pediu esperando
                    // um quadro-chave que nunca foi feito.
                    if codificado.chave {
                        pedido_de_chave = false;
                        self.ultima_chave = Instant::now();
                    }
                    if !self.entregar(codificado) {
                        pedido_de_chave = true;
                    }
                }
                // O tique só reprova no codificador: a captura sem quadro
                // novo é `SemQuadro`, e não erro (`FonteDeQuadros`).
                Err(erro) => return Some(QuedaDaBomba::do_codificador(&erro)),
            }
            // O som, a cada tique, e **fora** do `match` do quadro: um tique
            // sem imagem nova — a tela parada — não é um tique sem som.
            self.escoar_som();

            if self.fechado {
                return None;
            }

            proximo = self.dormir(proximo);
        }
    }

    /// Um tique do codificador, com os empréstimos separados por campo.
    /// Tira o som que a captura juntou e o entrega em pacotes de 20 ms.
    ///
    /// # Por que aqui, e não numa thread própria
    ///
    /// Porque é aqui que a captura está viva. Uma thread só para o som teria de
    /// receber a fonte, e a fonte é a mesma do vídeo no macOS — o som sai do
    /// `SCStream` da imagem. Duas donas do mesmo objeto seriam dois lugares
    /// para o mesmo ciclo de vida.
    ///
    /// O ritmo do vídeo é o do som: a 30 quadros por segundo este laço acorda a
    /// cada 33 ms e entrega um ou dois pacotes de 20 ms. Não é jitter que
    /// alguém ouça — o outro lado recebe por fluxo ordenado e toca em fila —, e
    /// o custo de acordar uma thread a mais para 32 kbps não se paga.
    ///
    /// # Silêncio não viaja
    ///
    /// Um pacote todo em zero é descartado antes de entrar no fio. Quem
    /// compartilha uma janela parada não paga nada, e o Opus já distingue
    /// silêncio de som baixo melhor do que um limiar aqui distinguiria.
    fn escoar_som(&mut self) {
        let Some(fonte) = self.fonte.as_ref() else {
            return;
        };
        if self.som.is_none() {
            return;
        }
        let chegaram = fonte.tomar_som();
        let primeiras = self.conta_do_som.0 == 0 && !chegaram.is_empty();
        self.conta_do_som.0 += chegaram.len() as u64;
        if primeiras {
            tracing::info!("o som da tela começou a chegar da captura");
        }
        self.sobra.extend(chegaram);

        // Os pacotes são feitos antes de qualquer um sair, para o empréstimo do
        // codificador acabar antes de `entregar_evento` pegar `self` de novo.
        let mut pacotes = Vec::new();
        while self.sobra.len() >= seele_audio::FRAME_SAMPLES {
            let quadro: Vec<f32> = self.sobra.drain(..seele_audio::FRAME_SAMPLES).collect();
            // Silêncio exato é o que uma máquina que não toca nada produz, e
            // mandá-lo é gastar 96 kbps para dizer «nada».
            if quadro.iter().all(|amostra| *amostra == 0.0) {
                continue;
            }
            if let Some(Ok(pacote)) = self.som.as_mut().map(|codec| codec.encode(&quadro)) {
                pacotes.push(pacote);
            }
        }
        let primeiros = self.conta_do_som.1 == 0 && !pacotes.is_empty();
        self.conta_do_som.1 += pacotes.len() as u64;
        if primeiros {
            tracing::info!("o som da tela começou a sair para o fio");
        }
        for pacote in pacotes {
            self.entregar_evento(EventoDaBomba::Som(pacote));
        }
    }

    fn tique(&mut self, pedido_de_chave: bool) -> Result<Passo, ErroDeCompartilhamento> {
        let (Some(compartilhamento), Some(fonte)) =
            (self.compartilhamento.as_mut(), self.fonte.as_ref())
        else {
            return Ok(Passo::SemQuadro);
        };
        let passo = compartilhamento.passo(fonte, pedido_de_chave)?;
        // A troca para OpenH264 também pode ocorrer dentro deste passo.
        #[cfg(target_os = "windows")]
        self.codificador.dizer(compartilhamento.codificador());
        Ok(passo)
    }

    /// Dorme até o próximo tique e devolve o instante do tique seguinte.
    ///
    /// **Não acumula dívida.** Se um tique demorou mais que o intervalo — o
    /// quadro-chave de 1080p custa 8,4 ms, e uma máquina que estrangula por calor
    /// custa mais —, o relógio é reancorado no agora em vez de a bomba tentar
    /// «recuperar» disparando tiques em rajada. Recuperar aqui seria pedir à CPU
    /// justamente no instante em que ela já não está dando conta.
    fn dormir(&self, proximo: Instant) -> Instant {
        let intervalo = self
            .compartilhamento
            .as_ref()
            .map_or(Duration::ZERO, |compartilhamento| {
                intervalo_de_quadro(compartilhamento.quadros_por_segundo())
            });
        let alvo = proximo + intervalo;
        let agora = Instant::now();
        if alvo > agora {
            thread::sleep(alvo - agora);
            alvo
        } else {
            agora
        }
    }

    fn aplicar(
        &mut self,
        ordem: Ordem,
        pedido_de_chave: &mut bool,
    ) -> Result<Andamento, QuedaDaBomba> {
        match ordem {
            Ordem::ConfirmarQuadros => {
                self.confirmar_quadros = true;
                Ok(Andamento::Segue)
            }
            Ordem::QuadroConcluido { geracao, sequencia } => {
                if self.aguardando_quadro == Some((geracao, sequencia)) {
                    self.aguardando_quadro = None;
                }
                Ok(Andamento::Segue)
            }
            Ordem::Parar => Ok(Andamento::Para),
            Ordem::Chave => {
                *pedido_de_chave = true;
                Ok(Andamento::Segue)
            }
            Ordem::ChaveAcimaDoBalde { geracao, cheio_em } => {
                // A dívida de um fluxo velho morreu com o balde dele, e o
                // degrau dele já não é o de agora.
                if geracao == self.geracao {
                    self.chave_acima_do_balde(cheio_em)?;
                }
                Ok(Andamento::Segue)
            }
            Ordem::Teto { teto, faixa } => {
                self.arranjo.teto = teto;
                self.arranjo.faixa = faixa;
                self.teto_andou()?;
                Ok(Andamento::Segue)
            }
            Ordem::Escolha {
                resolucao,
                cadencia,
            } => {
                // Nada a fazer quando a escolha é a que já vale: rearmar
                // recomeçaria o fluxo, e a imagem de todo mundo piscaria porque
                // alguém apertou APLICAR sem ter mexido em nada. Com o limite
                // da chave em vigor, a mesma escolha **muda** algo: ela o solta.
                if self.arranjo.escolha_de_resolucao == resolucao
                    && self.arranjo.cadencia == cadencia
                    && self.limite_por_chave.is_none()
                {
                    return Ok(Andamento::Segue);
                }
                // Escolher de novo é a pessoa pedindo o degrau dela de volta.
                // Se a chave ainda não couber, a próxima ordem desce outra vez.
                self.limite_por_chave = None;
                self.arranjo.escolha_de_resolucao = resolucao;
                self.arranjo.cadencia = cadencia;
                // `armar` e não `teto_andou`: a escolha entra na conta lá
                // dentro, junto com o teto medido, e é ela que decide o degrau.
                // O `Compartilhamento` de agora foi construído com a escolha
                // velha e não sabe reconsiderá-la.
                self.armar()?;
                Ok(Andamento::Segue)
            }
        }
    }

    /// Reage a um teto novo, que é o §3.2 e o §5.1 virando movimento.
    fn teto_andou(&mut self) -> Result<(), QuedaDaBomba> {
        let (teto, faixa) = (self.arranjo.teto, self.arranjo.faixa);
        let ajuste = match self.compartilhamento.as_mut() {
            Some(compartilhamento) => compartilhamento.ajustar(&teto, faixa),
            // Estava parado. Um teto que agora cabe rearma tudo, e é assim que
            // um sinal que voltou devolve a tela sem ninguém apertar nada.
            None => return self.armar(),
        };
        match ajuste {
            Ok(Ajuste::Igual) => Ok(()),
            // **Nada a fazer, e é o ponto.** A cadência não viaja no cabeçalho
            // do §3.6, então baixá-la não abre fluxo; e o laço já lê
            // `quadros_por_segundo()` a cada `dormir()`, então o intervalo entre
            // tiques passou a ser o novo sozinho, antes desta linha existir.
            //
            // **Sem evento**, ao contrário do irmão de baixo, e isso é decisão:
            // `EventoDaBomba::Teto` é consumido aqui dentro, para reajustar o
            // balde do fluxo — a cadência não mexe em balde nenhum. O §5 pede
            // que a interface mostre o que está saindo ao lado do que foi
            // pedido, e ela hoje não mostra cadência nenhuma: inventar um evento
            // agora seria código morto num caminho quente. Quando a interface
            // ganhar esse número, é aqui que ele sai.
            Ok(Ajuste::CadenciaNova { .. }) => Ok(()),
            Ok(Ajuste::TetoNovo { teto_bps }) => {
                self.emitir(EventoDaBomba::Teto { teto_bps });
                Ok(())
            }
            // O degrau caiu ou subiu: captura nova, codificador novo, fluxo
            // novo. Nesta ordem — a captura primeiro, porque o codificador
            // recusa quadro do tamanho antigo e um quadro do tamanho antigo é o
            // que a captura antiga ainda tem na vaga.
            Ok(Ajuste::ResolucaoPedida { para, teto_bps, .. }) => {
                self.trocar_de_degrau(para, teto_bps)
            }
            Ok(Ajuste::Parou(motivo)) => {
                // A captura vai junto: continuar capturando uma tela que não
                // sai da máquina é gastar CPU e memória para nada, e no macOS
                // é manter o indicador do sistema aceso mentindo para quem
                // compartilha.
                self.compartilhamento = None;
                self.fonte = None;
                self.emitir(EventoDaBomba::Parou(motivo));
                Ok(())
            }
            Err(erro) => Err(QuedaDaBomba::do_codificador(&erro)),
        }
    }

    fn trocar_de_degrau(&mut self, para: Resolucao, teto_bps: u32) -> Result<(), QuedaDaBomba> {
        let cadencia = self.arranjo.cadencia;
        self.fonte = None;
        let Some(compartilhamento) = self.compartilhamento.as_mut() else {
            return Ok(());
        };
        compartilhamento
            .refazer_com(para)
            .map_err(|erro| QuedaDaBomba::do_codificador(&erro))?;
        let medidas = compartilhamento.medidas();
        // O degrau novo refez o codificador, e o do sistema pode ter recusado
        // este: o nome é dito de novo, antes de o fluxo sair.
        self.codificador.dizer(compartilhamento.codificador());
        let fonte = self
            .captura
            .iniciar_com_medidas(para, cadencia, medidas)
            .map_err(|erro: CapturaRecusou| QuedaDaBomba::da_captura(&erro))?;
        self.fonte = Some(FonteComMemoria::nova(fonte));
        self.ultima_chave = Instant::now();
        self.chave_segura_ate = None;
        self.geracao += 1;
        self.aguardando_quadro = None;
        self.emitir(EventoDaBomba::Fluxo {
            geracao: self.geracao,
            resolucao: para,
            medidas,
            teto_bps,
        });
        Ok(())
    }

    /// Uma chave passou do balde do canal ([`Ordem::ChaveAcimaDoBalde`]).
    ///
    /// Segura as chaves até o balde encher e desce um degrau, que é o que faz
    /// a próxima chave caber e os deltas voltarem — em vez de o canal virar
    /// uma sequência de fotos, uma por balde cheio. No degrau mais baixo não há
    /// para onde descer, e só a espera vale.
    fn chave_acima_do_balde(&mut self, cheio_em: Instant) -> Result<(), QuedaDaBomba> {
        self.chave_segura_ate = Some(cheio_em);
        let Some(de) = self
            .compartilhamento
            .as_ref()
            .map(Compartilhamento::resolucao)
        else {
            return Ok(());
        };
        let Some(para) = degrau_abaixo(de) else {
            return Ok(());
        };
        tracing::info!(
            ?de,
            ?para,
            "a chave da tela não coube no balde do canal; a tela desce um degrau"
        );
        self.limite_por_chave = Some(para);
        // Fluxo novo, balde novo: a espera acima deixa de valer em `armar`.
        self.armar()
    }

    /// Arma captura e codificador para o teto de agora.
    ///
    /// Um teto que mandou parar **não** é erro: sai como
    /// [`EventoDaBomba::Parou`] e a bomba fica esperando o próximo teto.
    fn armar(&mut self) -> Result<(), QuedaDaBomba> {
        let arranjo = self.arranjo;
        // A escolha da pessoa é teto, e o limite por chave também: manda o
        // menor (§5).
        let escolha = self
            .limite_por_chave
            .map_or(arranjo.escolha_de_resolucao, |limite| {
                menor_degrau(limite, arranjo.escolha_de_resolucao)
            });
        let compartilhamento = match Compartilhamento::abrir_para_fonte(
            self.biblioteca.clone(),
            &arranjo.teto,
            arranjo.faixa,
            escolha,
            arranjo.cadencia,
            arranjo.prioridade,
            self.captura.tamanho_da_fonte(),
        ) {
            Ok(compartilhamento) => compartilhamento,
            Err(ErroDeCompartilhamento::Parado(motivo)) => {
                self.compartilhamento = None;
                self.fonte = None;
                self.emitir(EventoDaBomba::Parou(motivo));
                return Ok(());
            }
            Err(ErroDeCompartilhamento::Video(erro)) => {
                return Err(QuedaDaBomba::do_codificador(&erro));
            }
        };

        let resolucao = compartilhamento.resolucao();
        let teto_bps = compartilhamento.teto().bps();
        let medidas = compartilhamento.medidas();
        self.codificador.dizer(compartilhamento.codificador());
        // Depois do codificador: se o OpenH264 recusar a configuração, não vale
        // ter acendido o indicador de captura do sistema para nada.
        let fonte = self
            .captura
            .iniciar_com_medidas(resolucao, compartilhamento.cadencia(), medidas)
            .map_err(|erro: CapturaRecusou| QuedaDaBomba::da_captura(&erro))?;

        self.compartilhamento = Some(compartilhamento);
        self.fonte = Some(FonteComMemoria::nova(fonte));
        // Codificador novo: o primeiro quadro dele já é chave, e o fluxo novo
        // tem balde novo, cheio.
        self.ultima_chave = Instant::now();
        self.chave_segura_ate = None;
        self.geracao += 1;
        self.aguardando_quadro = None;
        self.emitir(EventoDaBomba::Fluxo {
            geracao: self.geracao,
            resolucao,
            medidas,
            teto_bps,
        });
        Ok(())
    }

    // -----------------------------------------------------------------------
    // A saída
    // -----------------------------------------------------------------------

    fn emitir(&mut self, evento: EventoDaBomba) {
        self.pendentes.push_back(evento);
        self.escoar_pendentes();
    }

    fn escoar_pendentes(&mut self) {
        while let Some(evento) = self.pendentes.pop_front() {
            match self.para.try_send(evento) {
                Ok(()) => {}
                Err(canal::error::TrySendError::Full(evento)) => {
                    self.pendentes.push_front(evento);
                    return;
                }
                Err(canal::error::TrySendError::Closed(_)) => {
                    self.pendentes.clear();
                    self.fechado = true;
                    return;
                }
            }
        }
    }

    /// Põe um evento na fila de saída, respeitando a ordem dos pendentes.
    /// Pede ao laço de envio que ande com o quadro-chave que ficou no ar.
    ///
    /// `try_send` cru e descarte no cheio, em vez de [`Self::entregar_evento`]:
    /// dois pedidos de escoar são o mesmo pedido, e enfileirá-los encheria a
    /// fila de cópias de uma ordem que o próximo tique repete de graça.
    ///
    /// E nada quando há pendente. A ordem entre os eventos é o contrato desta
    /// bomba — um `Fluxo` sempre antes do primeiro quadro dele —, e furar a fila
    /// para escoar seria pagar com a única garantia que o laço de envio tem. Uma
    /// fila com pendente também não é o caso que este pedido existe para
    /// resolver: ali o canal está cheio de quadro, e quadro escoa sozinho.
    fn pedir_escoamento(&mut self) {
        if !self.pendentes.is_empty() {
            return;
        }
        match self.para.try_send(EventoDaBomba::Escoar) {
            Ok(()) | Err(canal::error::TrySendError::Full(_)) => {}
            Err(canal::error::TrySendError::Closed(_)) => self.fechado = true,
        }
    }

    fn entregar_evento(&mut self, evento: EventoDaBomba) {
        if !self.pendentes.is_empty() {
            self.pendentes.push_back(evento);
            self.escoar_pendentes();
            return;
        }
        match self.para.try_send(evento) {
            Ok(()) => {}
            Err(canal::error::TrySendError::Full(evento)) => {
                self.pendentes.push_back(evento);
            }
            Err(canal::error::TrySendError::Closed(_)) => self.fechado = true,
        }
    }

    fn entregar(&mut self, codificado: QuadroCodificado) -> bool {
        // Ordem antes de tudo: um quadro que passasse na frente de um `Fluxo`
        // pendente seria escrito no cabeçalho errado do outro lado.
        if !self.pendentes.is_empty() {
            self.largados.fetch_add(1, Ordering::Relaxed);
            return false;
        }
        self.sequencia += 1;
        let quadro = QuadroParaOFio {
            sequencia: self.sequencia,
            geracao: self.geracao,
            chave: codificado.chave,
            bytes: codificado.bytes,
        };
        match self.para.try_send(EventoDaBomba::Quadro(quadro)) {
            Ok(()) => {
                self.aguardando_quadro = Some((self.geracao, self.sequencia));
                true
            }
            // Descarta, nunca enfileira. §1, e medido: enfileirar leva a idade
            // do quadro que sai de 3 ms a 958 ms de mediana, crescendo sem
            // limite.
            Err(canal::error::TrySendError::Full(_)) => {
                self.largados.fetch_add(1, Ordering::Relaxed);
                false
            }
            Err(canal::error::TrySendError::Closed(_)) => {
                self.fechado = true;
                false
            }
        }
    }
}

// ---------------------------------------------------------------------------
// O outro lado: quem escreve no fio
// ---------------------------------------------------------------------------

/// Uma alça da [`Bomba`] para pedir chave e confirmar o término local do envio.
///
/// Existe para o laço que escoa ([`escoar_com_espelho`]) pedir a chave quando
/// descarta um quadro que outros usariam de referência — um quadro acima do
/// teto do fio ou do orçamento. A confirmação libera a próxima codificação
/// somente depois de terminarem as fatias; geração e sequência recusam ACKs antigos.
///
/// E carrega a placa do codificador ([`CodificadorEmUso`]): é por esta alça
/// que quem escoa diz ao espelho qual codificador abriu o fluxo.
#[derive(Debug, Clone)]
pub struct PedidoDeChave(mpsc::Sender<Ordem>, CodificadorEmUso);

impl PedidoDeChave {
    /// Uma alça para quem escoa uma transmissão que **não** vem da bomba, e o
    /// lado que lê os pedidos dela (`crate::de_fora`: a câmera, codificada
    /// pela casca). As confirmações de quadro chegam por ali também, e quem
    /// está de fora as ignora: não há codificador deste lado a segurar.
    pub(crate) fn de_fora() -> (Self, mpsc::Receiver<Ordem>) {
        let (manda, recebe) = mpsc::channel();
        // A placa fica vazia: quem codifica a câmera é a janela.
        (Self(manda, CodificadorEmUso::default()), recebe)
    }

    /// Qual codificador de vídeo a bomba desta alça armou. Ver
    /// [`CodificadorEmUso`].
    #[must_use]
    pub fn codificador(&self) -> Option<String> {
        self.1.nome()
    }

    fn ativar_confirmacao(&self) {
        let _ = self.0.send(Ordem::ConfirmarQuadros);
    }

    /// Diz à bomba que uma chave do fluxo `geracao` saiu com dívida
    /// ([`Ordem::ChaveAcimaDoBalde`]).
    fn chave_acima_do_balde(&self, geracao: u64, cheio_em: Instant) {
        let _ = self.0.send(Ordem::ChaveAcimaDoBalde { geracao, cheio_em });
    }

    fn concluir(&self, geracao: u64, sequencia: u64) {
        let _ = self.0.send(Ordem::QuadroConcluido { geracao, sequencia });
    }

    /// Pede um quadro-chave. `false` quando a thread da bomba já acabou.
    pub fn pedir(&self) -> bool {
        self.0.send(Ordem::Chave).is_ok()
    }
}

/// O que uma transmissão inteira somou.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Contagem {
    /// Quantos fluxos foram abertos. Um por degrau (§3.6).
    pub fluxos: u64,
    /// Quantos quadros saíram inteiros.
    pub enviados: u64,
    /// Quantos o teto ou o quadro-chave em voo descartaram.
    pub descartados: u64,
    /// Quantos quadros passaram do teto do fio (`MAX_QUADRO_LEN`, 4 MiB) e
    /// foram descartados. Contados à parte dos de cima porque não são
    /// política de orçamento: são um codificador mandando o que o fio não
    /// carrega. Cada um foi dito no registro e pediu quadro-chave.
    pub grandes_demais: u64,
    /// Quantos bytes foram para o fio, cabeçalhos incluídos.
    pub bytes: u64,
}

/// Um punho da conexão que só sabe escoar uma tela.
///
/// Existe para que a conexão continue privada dentro do
/// [`Client`](crate::Client) e mesmo assim dê para escoar **de outra tarefa**:
/// [`escoar`] pede um empréstimo, e um empréstimo do `Client` não atravessa um
/// `tokio::spawn` — quem escoa vive tanto quanto a transmissão, e o motor do
/// enlace precisa continuar lendo a conexão enquanto isso.
///
/// É barato: uma `Conexao` do enlace é um punho de `Arc`.
#[derive(Clone)]
pub struct Escoadouro {
    conexao: crate::transporte::Conexao,
    /// Com isto, a transmissão sobe pela mídia RTP da conexão (ADR 0067) em
    /// vez de pelo canal `u`.
    midia: Option<SaidaDeMidia>,
    /// Num servidor cego (ADR 0076), a cifra dos quadros e do som.
    cega: Option<crate::midia_cega::MidiaCega>,
}

/// Por onde uma transmissão sobe pela mídia RTP: o remetente, e por onde a
/// abertura de cada geração chega ao motor do enlace, que é quem a escreve no
/// controle (`ClientMessage::TelaPorMidia`).
#[derive(Clone, Debug)]
pub struct SaidaDeMidia {
    /// O remetente da mídia da conexão.
    pub remetente: crate::transporte::RemetenteDeMidia,
    /// A fila do que a mídia diz ao motor.
    pub avisos: tokio::sync::mpsc::UnboundedSender<crate::client::DaMidia>,
    /// A nuvem da conexão (ADR 0075), quando o servidor a fala.
    pub nuvem: Option<crate::nuvem::membro::TelaNaNuvem>,
}

impl std::fmt::Debug for Escoadouro {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Escoadouro")
            .field("conexao", &self.conexao.stable_id())
            .finish()
    }
}

impl Escoadouro {
    /// Um escoadouro sobre esta conexão.
    #[must_use]
    pub const fn nova(conexao: crate::transporte::Conexao) -> Self {
        Self {
            conexao,
            midia: None,
            cega: None,
        }
    }

    /// O mesmo escoadouro, cifrando cada quadro e o som num servidor cego
    /// (ADR 0076). Num servidor comum a cifra deixa passar como veio.
    #[must_use]
    pub fn com_midia_cega(mut self, cega: crate::midia_cega::MidiaCega) -> Self {
        self.cega = Some(cega);
        self
    }

    /// O mesmo escoadouro, com a transmissão subindo pela mídia RTP.
    #[must_use]
    pub fn pela_midia(mut self, midia: SaidaDeMidia) -> Self {
        self.midia = Some(midia);
        self
    }

    /// O mesmo que [`escoar`], sobre a conexão que este punho segura.
    ///
    /// # Errors
    ///
    /// O que [`escoar`] devolve.
    pub async fn escoar(
        &self,
        tela: ScreenId,
        fonte: ScreenSource,
        eventos: &mut canal::Receiver<EventoDaBomba>,
    ) -> Result<Contagem, ErroDeTela> {
        escoar_com_espelho(
            &self.conexao,
            self.midia.as_ref(),
            tela,
            fonte,
            eventos,
            |_| {},
            None,
            self.cega.as_ref(),
        )
        .await
    }

    /// O mesmo, com um espelho que vê o que está saindo.
    ///
    /// # Errors
    ///
    /// O que [`escoar`] devolve.
    pub async fn escoar_espelhado(
        &self,
        tela: ScreenId,
        fonte: ScreenSource,
        eventos: &mut canal::Receiver<EventoDaBomba>,
        espelho: impl FnMut(EspelhoDaTela<'_>),
        pedido_de_chave: Option<&PedidoDeChave>,
    ) -> Result<Contagem, ErroDeTela> {
        escoar_com_espelho(
            &self.conexao,
            self.midia.as_ref(),
            tela,
            fonte,
            eventos,
            espelho,
            pedido_de_chave,
            self.cega.as_ref(),
        )
        .await
    }
}

/// O que o espelho de quem transmite vê passar.
///
/// # Por que existe
///
/// O servidor não devolve a transmissão a quem a produziu — `VoiceRoom::ligar` tira o
/// autor da lista de espectadores de propósito, porque mandar de volta o que
/// acabou de subir é pagar a banda duas vezes. O efeito colateral é que quem
/// compartilha era a única pessoa da sala que não via o que estava mostrando.
///
/// Este espelho fecha isso do lado de cá: os quadros já existem, já estão
/// comprimidos, e passar um punho deles para a casca não custa nem um byte de
/// rede. É também o que permite conferir a transmissão inteira numa máquina só.
#[derive(Debug)]
pub enum EspelhoDaTela<'a> {
    /// Um fluxo abriu, com este tamanho.
    Abriu {
        /// Largura em pixels.
        largura: u16,
        /// Altura em pixels.
        altura: u16,
        /// A mesma placa que a bomba atualiza quando o motor muda sem abrir
        /// outro fluxo. `None` sem alça e na câmera, que a janela codifica.
        codificador: Option<CodificadorEmUso>,
    },
    /// Um quadro foi escrito no fio.
    Quadro {
        /// Se dá para começar a decodificar por ele.
        chave: bool,
        /// O quadro, em Annex-B.
        bytes: &'a [u8],
    },
    /// O teto parou o vídeo, e o fluxo fechou. A bomba segue viva: a volta é
    /// um [`Self::Abriu`] novo.
    ///
    /// # O silêncio que isto fecha
    ///
    /// O [`EventoDaBomba::Parou`] chegava a quem escoa **com** o motivo, e quem
    /// escoa o jogava fora (`Parou(_)`): fechava o fluxo e não contava a
    /// ninguém. Quem transmitia ficava olhando o próprio espelho congelado, com
    /// o botão em PARAR DE COMPARTILHAR, sem saber que a sala já não via nada
    /// — nem que a tela volta sozinha. O produto sabia e não contava.
    Parou(MotivoDeParada),
}

/// Escoa o que a bomba produz para dentro da conexão que já existe.
///
/// É a metade de E/S do laço, e mora do lado assíncrono de propósito: escrever
/// num fluxo QUIC é esperar, e esperar é o que um runtime faz bem. O que **não**
/// pode estar aqui é o encoder — ver o cabeçalho deste módulo.
///
/// Volta quando a bomba disser [`EventoDaBomba::Fim`] ou quando o canal fechar,
/// e fecha o fluxo aberto antes de voltar: o fim do fluxo é a segunda maneira de
/// dizer «parei» (§3.6).
///
/// # Errors
///
/// [`ErroDeTela`] quando a conexão não abre um fluxo, quando o cabeçalho não
/// passa em `ScreenHeader::check`, ou quando o fluxo morre no meio de um quadro.
pub async fn escoar(
    conexao: &crate::transporte::Conexao,
    tela: ScreenId,
    fonte: ScreenSource,
    eventos: &mut canal::Receiver<EventoDaBomba>,
) -> Result<Contagem, ErroDeTela> {
    escoar_com_espelho(conexao, None, tela, fonte, eventos, |_| {}, None, None).await
}

/// [`escoar`], com alguém olhando o que passa. Ver [`EspelhoDaTela`].
///
/// O espelho é chamado **depois** de o byte ir para o fluxo, e nunca antes:
/// mostrar a quem transmite um quadro que a rede recusou seria a única tela da
/// sala mentindo, e ela é justamente a de quem tem de decidir se para.
///
/// # Errors
///
/// As mesmas de [`escoar`].
// O oitavo é a cifra cega (ADR 0076): cada um é um eixo diferente de por onde
// e como sai, e juntá-los num tipo seria um tipo só para contar argumentos.
#[allow(clippy::too_many_arguments)]
pub async fn escoar_com_espelho(
    conexao: &crate::transporte::Conexao,
    midia: Option<&SaidaDeMidia>,
    tela: ScreenId,
    fonte: ScreenSource,
    eventos: &mut canal::Receiver<EventoDaBomba>,
    mut espelho: impl FnMut(EspelhoDaTela<'_>),
    pedido_de_chave: Option<&PedidoDeChave>,
    cega: Option<&crate::midia_cega::MidiaCega>,
) -> Result<Contagem, ErroDeTela> {
    if let Some(pedido) = pedido_de_chave {
        pedido.ativar_confirmacao();
    }
    let mut transmissao: Option<Transmissao> = None;
    let mut geracao = 0_u64;
    let mut chave_pendente = None;
    let mut precisa_chave = false;
    let mut contagem = Contagem::default();
    // O SPS e o PPS do fluxo de agora, para a chave que vier sem eles.
    let mut cabecalhos = cabecalhos::CabecalhosDaChave::default();

    while let Some(evento) = eventos.recv().await {
        match evento {
            EventoDaBomba::Fluxo {
                geracao: nova,
                resolucao: _,
                medidas,
                teto_bps,
            } => {
                if let Some(velha) = transmissao.take() {
                    somar(&mut contagem, &velha);
                    velha.encerrar();
                }
                let cabecalho = ScreenHeader {
                    version: seele_proto::screen::SCREEN_HEADER_VERSION,
                    screen: tela,
                    source: fonte,
                    codec: ScreenCodec::H264Baseline,
                    // Os três degraus do §5 cabem num `u16` com folga de uma
                    // ordem de grandeza; o `unwrap_or` está aqui porque
                    // `expect` é `deny` neste workspace e não porque o caso
                    // exista.
                    width: u16::try_from(medidas.0).unwrap_or(u16::MAX),
                    height: u16::try_from(medidas.1).unwrap_or(u16::MAX),
                };
                transmissao = Some(match midia {
                    Some(saida) => {
                        let (nova, abertura) = Transmissao::abrir_por_midia(
                            saida.remetente.clone(),
                            cabecalho,
                            teto_bps,
                            Instant::now(),
                        )?;
                        let nova = nova
                            .pela_nuvem(saida.nuvem.clone())
                            .com_midia_cega(cega.cloned());
                        // A abertura vai pelo controle, e quem escreve nele é
                        // o motor. Sem motor para ouvir, a transmissão acabou.
                        saida
                            .avisos
                            .send(crate::client::DaMidia::Abertura(abertura))
                            .map_err(|_| ErroDeTela::Fluxo("o enlace acabou".into()))?;
                        nova
                    }
                    None => Transmissao::abrir(conexao, cabecalho, teto_bps, Instant::now())
                        .await?
                        .com_midia_cega(cega.cloned()),
                });
                geracao = nova;
                chave_pendente = None;
                precisa_chave = false;
                cabecalhos.esquecer();
                contagem.fluxos += 1;
                espelho(EspelhoDaTela::Abriu {
                    largura: cabecalho.width,
                    altura: cabecalho.height,
                    codificador: pedido_de_chave
                        .filter(|p| p.codificador().is_some())
                        .map(|p| p.1.clone()),
                });
            }
            EventoDaBomba::Teto { teto_bps } => {
                if let Some(viva) = transmissao.as_mut() {
                    viva.ajustar_teto(teto_bps, Instant::now());
                }
            }
            EventoDaBomba::Som(pacote) => {
                // Sem passar pelo teto e sem esperar quadro-chave em voo:
                // ver `Transmissao::enviar_som` sobre por que o som não cede.
                if let Some(viva) = transmissao.as_mut() {
                    viva.enviar_som(&pacote).await?;
                }
            }
            EventoDaBomba::Escoar => {
                if let Some(viva) = transmissao.as_mut() {
                    viva.escoar_chave().await?;
                    if !viva.chave_em_voo() {
                        if let Some((g, n)) = chave_pendente.take() {
                            if let Some(pedido) = pedido_de_chave {
                                pedido.concluir(g, n);
                            }
                        }
                    }
                }
            }
            EventoDaBomba::Quadro(quadro) => {
                // De um fluxo que já fechou. Escrevê-lo no fluxo de agora seria
                // entregar 1080p sob um cabeçalho que anuncia 720p.
                if quadro.geracao != geracao {
                    continue;
                }
                if precisa_chave && !quadro.chave {
                    contagem.descartados += 1;
                    if let Some(pedido) = pedido_de_chave {
                        pedido.concluir(quadro.geracao, quadro.sequencia);
                    }
                    continue;
                }
                // Antes do fio e do espelho: a chave que sai é a que arma.
                let bytes = cabecalhos.completar(&quadro.bytes, quadro.chave);
                if let Some(viva) = transmissao.as_mut() {
                    let envio = viva
                        .enviar_quadro(&bytes, quadro.chave, Instant::now())
                        .await?;
                    // A chave saiu com dívida: a bomba segura as próximas e
                    // desce o degrau (`Ordem::ChaveAcimaDoBalde`).
                    if let Some(cheio_em) = viva.tomar_chave_com_divida() {
                        if let Some(pedido) = pedido_de_chave {
                            pedido.chave_acima_do_balde(quadro.geracao, cheio_em);
                        }
                    }
                    // **Acima do teto do fio, dito e seguido de chave.** Com o
                    // teto em 4 MiB, acima do quadro cru de 1080p, isto é um
                    // codificador doente, e o quadro descartado era referência
                    // dos que vêm depois: quem assiste decodificaria imagem
                    // quebrada até alguém pedir um quadro-chave. O laço pede, e
                    // diz no registro, em vez de somar o descarte calado com os
                    // do orçamento.
                    if envio
                        == crate::tela::Envio::Descartado(
                            crate::tela::MotivoDeDescarte::GrandeDemais,
                        )
                    {
                        contagem.grandes_demais += 1;
                        let pediu_chave = pedido_de_chave.is_some_and(PedidoDeChave::pedir);
                        tracing::warn!(
                            tamanho = bytes.len(),
                            teto = crate::tela::MAX_QUADRO_LEN,
                            pediu_chave,
                            "um quadro de tela passou do teto do fio e foi descartado; o próximo \
                             sai como quadro-chave"
                        );
                    }
                    if matches!(envio, crate::tela::Envio::Descartado(_)) {
                        if (!precisa_chave || quadro.chave)
                            && bytes.len() <= crate::tela::MAX_QUADRO_LEN
                        {
                            if let Some(pedido) = pedido_de_chave {
                                pedido.pedir();
                            }
                        }
                        precisa_chave = true;
                    } else if quadro.chave {
                        precisa_chave = false;
                    }
                    if !viva.chave_em_voo() {
                        if let Some((g, n)) = chave_pendente.take() {
                            if let Some(pedido) = pedido_de_chave {
                                pedido.concluir(g, n);
                            }
                        }
                    }
                    if envio == crate::tela::Envio::Espalhando {
                        chave_pendente = Some((quadro.geracao, quadro.sequencia));
                    } else if let Some(pedido) = pedido_de_chave {
                        pedido.concluir(quadro.geracao, quadro.sequencia);
                    }
                    // Só o que de fato saiu. Um quadro descartado pelo teto não
                    // chega a ninguém, e ver no próprio espelho um quadro que a
                    // sala não recebeu é o tipo de mentira que faz alguém
                    // concluir que está tudo bem enquanto ninguém vê nada.
                    if !matches!(envio, crate::tela::Envio::Descartado(_)) {
                        espelho(EspelhoDaTela::Quadro {
                            chave: quadro.chave,
                            bytes: &bytes,
                        });
                    }
                }
            }
            // §3.2: quem para é o vídeo. O fluxo fecha e a sala fica sabendo
            // pelo fim dele; a bomba continua viva esperando o teto voltar, e
            // quando voltar chega um `Fluxo` novo.
            EventoDaBomba::Parou(motivo) => {
                if let Some(velha) = transmissao.take() {
                    somar(&mut contagem, &velha);
                    velha.encerrar();
                }
                // Depois de fechar, pelo mesmo motivo de o espelho do quadro
                // vir depois do byte: o que se diz a quem transmite é o que já
                // aconteceu no fio.
                espelho(EspelhoDaTela::Parou(motivo));
            }
            EventoDaBomba::Fim(erro) => {
                if let Some(velha) = transmissao.take() {
                    somar(&mut contagem, &velha);
                    velha.encerrar();
                }
                return match erro {
                    // Com o motivo junto: é ele que o motor do enlace leva à
                    // casca quando a transmissão cai sem ninguém mandar.
                    Some(queda) => Err(ErroDeTela::Produtor {
                        motivo: queda.motivo,
                        detalhe: queda.detalhe,
                    }),
                    None => Ok(contagem),
                };
            }
        }
    }

    if let Some(velha) = transmissao.take() {
        somar(&mut contagem, &velha);
        velha.encerrar();
    }
    Ok(contagem)
}

fn somar(contagem: &mut Contagem, transmissao: &Transmissao) {
    let (enviados, descartados, bytes) = transmissao.contagem();
    contagem.enviados += enviados;
    contagem.descartados += descartados;
    contagem.bytes += bytes;
}

/// O codificador do som de uma transmissão, ou nenhum quando quem envia
/// escolheu não incluir áudio.
///
/// **O de som de tela, e não o de voz.** Até a 0.19 era o de voz: modo `Voip`
/// e 48 kbps, que é o certo para fala e o errado para o que a máquina toca.
fn codificador_do_som(com_som: bool) -> Option<seele_audio::codec::VoiceEncoder> {
    if com_som {
        seele_audio::codec::VoiceEncoder::para_som_de_tela().ok()
    } else {
        None
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::path::PathBuf;
    use std::sync::atomic::AtomicUsize;
    use std::sync::Mutex;

    use seele_video::codec::QuadroI420;
    use seele_video::modulo;

    use super::*;
    use crate::tela::Recepcao;
    use crate::video::FonteDeQuadros;

    /// Quanto um teste espera por um evento antes de desistir.
    ///
    /// Generoso de propósito: a bomba dorme um intervalo de quadro entre tiques
    /// (33 ms a 30 quadros) e uma máquina de integração contínua carregada
    /// atrasa mais que isso. Um teste que falha por escalonamento é um teste que
    /// ensina a gente a re-rodar em vez de a olhar.
    ///
    /// # Sessenta segundos, e eram cinco
    ///
    /// O número deixou de ser sobre escalonamento. Ele passou a ser sobre o que
    /// o sistema cobra para criar a **primeira** sessão de codificação do
    /// processo. Medido num Mac, com o codec do sistema em uso:
    ///
    /// ```text
    /// VTCompressionSessionCreate, 1ª do processo:  19,04 s
    /// VTCompressionSessionCreate, as seguintes:     1,8 ms
    /// ```
    ///
    /// Dezenove segundos numa chamada só; todo o resto de `Laco::armar` é
    /// microssegundo. É o serviço de codificação do sistema subindo, uma vez por
    /// processo — e **não** é a thread própria que o §2 exige:
    /// `armar_o_codificador_custa_o_mesmo_em_qualquer_thread`, em `seele-video`,
    /// mede 1,8 ms dos dois lados e existe para prender essa distinção.
    ///
    /// Em paralelo, as sete bombas deste módulo disputam essa primeira sessão e
    /// todas esperam por ela. Com cinco segundos, as sete reprovavam.
    ///
    /// # Por que isto ficou escondido
    ///
    /// Porque estes testes **pulam** quando o módulo do Cisco não está na
    /// máquina, que é o caso normal — e quem pula conta como quem passou. Eles
    /// só apareceram quando alguém apontou `SEELE_OPENH264` para medir outra
    /// coisa, e então falhavam os sete. Um teste que sai cedo em silêncio é um
    /// teste que não existe.
    ///
    /// O que este número não pode virar é generoso a ponto de deixar de pegar
    /// uma bomba travada, que é a razão de ele existir. Sessenta são três vezes
    /// o pior caso medido.
    pub(crate) const PACIENCIA: Duration = Duration::from_secs(60);

    /// A ociosidade do QUIC nos testes que armam a bomba **depois** do aperto.
    ///
    /// Maior que [`PACIENCIA`], e é só isso que ela precisa ser: com ela menor,
    /// o prazo que vale é o dela, que ninguém mediu, e a mensagem que sai é um
    /// «timed out» que não diz quem parou.
    const OCIOSIDADE: Duration = Duration::from_secs(2 * PACIENCIA.as_secs());

    /// O par QUIC de quem arma a bomba depois do aperto. Ver [`OCIOSIDADE`].
    ///
    /// **A intermitente da décima integração** (10/10): «aceitar o fluxo:
    /// Fluxo("timed out")», uma vez na bateria, e verde sozinho. Com o
    /// [`crate::tela::tests::par`], a conexão cai com o padrão do `quinn`,
    /// 30 s sem pacote nenhum, e esses 30 s correm enquanto `Laco::armar`
    /// espera a primeira sessão de codificação do processo — a que custou
    /// 19 s medidos (ver [`PACIENCIA`]). Na bateria, em série, o teste que
    /// atravessa a conexão é o primeiro do processo a armar o codificador, e
    /// é ele que paga essa sessão.
    ///
    /// O que foi medido: a mensagem só sai com 30 s de silêncio entre o aperto
    /// e o primeiro byte do fluxo (parar quem recebe dá outra), e a thread da
    /// bomba parada 35 s antes de armar a dá palavra por palavra. Que a
    /// primeira sessão passou de 30 s na máquina carregada é a única causa
    /// dessa ordem nessa janela, e não foi vista acontecer.
    pub(crate) async fn par_paciente() -> (crate::transporte::Conexao, crate::transporte::Conexao) {
        crate::tela::tests::par_com_ociosidade(OCIOSIDADE).await
    }

    /// O fluxo da tela, esperado com a [`PACIENCIA`] deste módulo.
    ///
    /// Se ela acabar, diz quem parou: a tarefa que escoa terminou (com erro,
    /// sem abrir fluxo) ou continua esperando a bomba armar.
    pub(crate) async fn aceitar_com_paciencia(
        entrada: &crate::transporte::Conexao,
        escoou: impl Fn() -> bool,
    ) -> Recepcao {
        match tokio::time::timeout(PACIENCIA, Recepcao::aceitar(entrada)).await {
            Ok(recepcao) => recepcao.expect("aceitar o fluxo"),
            Err(_) => panic!(
                "nenhum fluxo de tela chegou em {PACIENCIA:?}: {}",
                if escoou() {
                    "a tarefa que escoa já terminou, sem abrir fluxo"
                } else {
                    "a tarefa que escoa ainda espera a bomba armar"
                }
            ),
        }
    }

    // -----------------------------------------------------------------------
    // As mentiras
    // -----------------------------------------------------------------------

    /// Uma captura de mentira, que anota em que degrau foi mandada começar.
    ///
    /// A anotação é o ponto: o §3.6 diz que trocar de degrau é recomeçar a
    /// captura, e sem esta lista o teste provaria só que o codificador mudou —
    /// que é a metade que não quebra.
    #[derive(Debug, Default, Clone)]
    struct CapturaDeMentira {
        inicios: Arc<Mutex<Vec<(usize, usize)>>>,
    }

    impl CapturaDeMentira {
        fn inicios(&self) -> Vec<(usize, usize)> {
            self.inicios.lock().unwrap().clone()
        }
    }

    /// Uma fonte que sempre tem quadro novo.
    ///
    /// **Não imita o descarte do §1 de propósito**, pela mesma razão que a
    /// `FonteDeMentira` de [`crate::video`] não imita: quem descarta é a captura
    /// de verdade, e uma imitação que descartasse provaria a imitação.
    #[derive(Debug)]
    struct FonteDeMentira {
        largura: usize,
        altura: usize,
        passo: AtomicUsize,
    }

    impl FonteDeQuadros for FonteDeMentira {
        fn tomar(&self) -> Option<QuadroI420> {
            let passo = self.passo.fetch_add(1, Ordering::Relaxed);
            Some(quadro(self.largura, self.altura, passo))
        }
    }

    impl Captura for CapturaDeMentira {
        type Fonte = FonteDeMentira;

        fn iniciar(
            &mut self,
            resolucao: Resolucao,
            _cadencia: Cadencia,
        ) -> Result<Self::Fonte, CapturaRecusou> {
            self.inicios
                .lock()
                .unwrap()
                .push((resolucao.largura(), resolucao.altura()));
            Ok(FonteDeMentira {
                largura: resolucao.largura(),
                altura: resolucao.altura(),
                passo: AtomicUsize::new(0),
            })
        }
    }

    /// Uma tela que não muda: a captura abre, e a fonte nunca tem quadro novo.
    ///
    /// Não é um caso de laboratório. É o §1: macOS e Windows só entregam quadro
    /// quando a imagem mudou, então uma janela parada produz exatamente isto —
    /// tique atrás de tique com `tomar()` devolvendo `None`.
    #[derive(Debug, Default, Clone)]
    struct CapturaParada;

    #[derive(Debug)]
    struct FonteParada;

    impl FonteDeQuadros for FonteParada {
        fn tomar(&self) -> Option<QuadroI420> {
            None
        }
    }

    impl Captura for CapturaParada {
        type Fonte = FonteParada;

        fn iniciar(
            &mut self,
            _resolucao: Resolucao,
            _cadencia: Cadencia,
        ) -> Result<Self::Fonte, CapturaRecusou> {
            Ok(FonteParada)
        }
    }

    /// Uma janela que mostra uma imagem e para: um quadro, e depois nada, viva.
    ///
    /// Guarda os inícios como a [`CapturaDeMentira`]. É a captura dos testes
    /// que contam chaves pedidas: parada, a fonte só volta ao codificador
    /// quando uma chave é pedida (`memoria`), e o GOP do codificador do
    /// sistema, que conta quadros, não solta chave nenhuma por conta própria.
    #[derive(Debug, Default, Clone)]
    struct CapturaDeUmQuadro {
        inicios: Arc<Mutex<Vec<(usize, usize)>>>,
    }

    impl CapturaDeUmQuadro {
        fn inicios(&self) -> Vec<(usize, usize)> {
            self.inicios.lock().unwrap().clone()
        }
    }

    #[derive(Debug)]
    struct FonteDeUmQuadro {
        largura: usize,
        altura: usize,
        dada: std::sync::atomic::AtomicBool,
    }

    impl FonteDeQuadros for FonteDeUmQuadro {
        fn tomar(&self) -> Option<QuadroI420> {
            (!self.dada.swap(true, Ordering::Relaxed)).then(|| quadro(self.largura, self.altura, 0))
        }
    }

    impl Captura for CapturaDeUmQuadro {
        type Fonte = FonteDeUmQuadro;

        fn iniciar(
            &mut self,
            resolucao: Resolucao,
            _cadencia: Cadencia,
        ) -> Result<Self::Fonte, CapturaRecusou> {
            self.inicios
                .lock()
                .unwrap()
                .push((resolucao.largura(), resolucao.altura()));
            Ok(FonteDeUmQuadro {
                largura: resolucao.largura(),
                altura: resolucao.altura(),
                dada: std::sync::atomic::AtomicBool::new(false),
            })
        }
    }

    /// Uma fonte muda de imagem e **com** som, para provar o elo seguinte.
    ///
    /// O som escoa fora do `match` do quadro — «um tique sem imagem nova não é
    /// um tique sem som» —, então não ter imagem não atrapalha: separa.
    #[derive(Debug, Default, Clone)]
    struct CapturaComTom;

    #[derive(Debug)]
    struct FonteComTom;

    impl FonteDeQuadros for FonteComTom {
        fn tomar(&self) -> Option<QuadroI420> {
            None
        }

        fn tomar_som(&self) -> Vec<f32> {
            // Um tom, e não uma constante: o silêncio exato é descartado de
            // propósito antes de entrar no fio, e um bloco de `0.5` repetido
            // passaria por qualquer coisa. Meio período de seno por amostra dá
            // um sinal que o Opus tem o que codificar.
            (0..seele_audio::FRAME_SAMPLES * 2)
                .map(|i| {
                    let fase = i as f32 / 48_000.0 * 440.0 * std::f32::consts::TAU;
                    fase.sin() * 0.25
                })
                .collect()
        }
    }

    impl Captura for CapturaComTom {
        type Fonte = FonteComTom;

        fn iniciar(
            &mut self,
            _resolucao: Resolucao,
            _cadencia: Cadencia,
        ) -> Result<Self::Fonte, CapturaRecusou> {
            Ok(FonteComTom)
        }
    }

    /// A janela que fecha no meio: entrega `bons` quadros, e daí em diante
    /// não entrega mais nada e diz que acabou — que é como as duas capturas de
    /// verdade se apresentam.
    #[derive(Debug)]
    struct FonteQueFecha {
        largura: usize,
        altura: usize,
        bons: usize,
        passo: AtomicUsize,
    }

    impl FonteDeQuadros for FonteQueFecha {
        fn tomar(&self) -> Option<QuadroI420> {
            let passo = self.passo.fetch_add(1, Ordering::Relaxed);
            (passo < self.bons).then(|| quadro(self.largura, self.altura, passo))
        }

        fn acabou(&self) -> Option<String> {
            (self.passo.load(Ordering::Relaxed) >= self.bons)
                .then(|| "the shared window was closed".to_owned())
        }
    }

    #[derive(Debug)]
    struct CapturaQueFecha;

    impl Captura for CapturaQueFecha {
        type Fonte = FonteQueFecha;

        fn iniciar(
            &mut self,
            resolucao: Resolucao,
            _cadencia: Cadencia,
        ) -> Result<Self::Fonte, CapturaRecusou> {
            Ok(FonteQueFecha {
                largura: resolucao.largura(),
                altura: resolucao.altura(),
                bons: 3,
                passo: AtomicUsize::new(0),
            })
        }
    }

    /// **A captura que acabou vira queda com o motivo `Captura` — e a tela
    /// parada não.**
    ///
    /// Sem codec e em qualquer sistema, de propósito: a decisão não pode morar
    /// só num teste que pula onde o módulo do Cisco não está, nem num arquivo
    /// `cfg(windows)` que não roda no Mac de quem escreve.
    ///
    /// **A caixa é metade do teste.** Toda transmissão do produto passa por
    /// `CapturaEmCaixa`, cuja fonte é um `Box<dyn FonteDeQuadros>`; `acabou` tem
    /// padrão no trait, e uma caixa que não o repassasse responderia «viva»
    /// para sempre, com tudo compilando.
    #[test]
    fn a_captura_que_acabou_vira_queda_com_o_motivo_captura() {
        let fechada = FonteQueFecha {
            largura: 16,
            altura: 16,
            bons: 0,
            passo: AtomicUsize::new(0),
        };
        let queda = queda_se_a_captura_acabou(Some(&fechada))
            .expect("a captura disse que acabou e a bomba seguiria transmitindo o último quadro");
        assert_eq!(queda.motivo, MotivoDeQueda::Captura);
        assert_eq!(
            queda.detalhe, "the shared window was closed",
            "o detalhe é o que o `seele.log` tem para mostrar"
        );

        // Pela caixa, que é por onde o produto passa.
        let mut em_caixa = crate::video::CapturaEmCaixa::nova(CapturaQueFecha);
        let fonte = em_caixa
            .iniciar(Resolucao::P720, Cadencia::Q30)
            .expect("a captura de mentira abre");
        assert_eq!(
            queda_se_a_captura_acabou(Some(&fonte)),
            None,
            "a captura ainda tem quadros a entregar e já foi dada por acabada"
        );
        while fonte.tomar().is_some() {}
        assert_eq!(
            queda_se_a_captura_acabou(Some(&fonte)).map(|queda| queda.motivo),
            Some(MotivoDeQueda::Captura),
            "a fonte dentro da caixa disse que acabou e a caixa não repassou: é por ela que \
             toda transmissão do produto passa, e a janela fechada ficaria no ar, congelada"
        );

        // A tela parada **não** é o fim: `None` atrás de `None`, e viva.
        assert_eq!(queda_se_a_captura_acabou(Some(&FonteParada)), None);
        // E pausado pelo sinal não há fonte: nada a derrubar.
        assert_eq!(queda_se_a_captura_acabou(None::<&FonteParada>), None);
    }

    /// O mesmo, pela bomba de verdade: a janela fecha **no meio**, e a thread
    /// acaba dizendo que foi a captura — em vez de girar para sempre sem
    /// quadro, que era o defeito.
    #[test]
    fn a_janela_que_fecha_no_meio_derruba_a_bomba_com_o_motivo_captura() {
        let Some(biblioteca) = biblioteca() else {
            return;
        };
        let fibra = TetoDeVideo::com_caminho(20_000_000)
            .com_caminho_de_quem_hospeda(20_000_000)
            .com_espectadores(1);
        let (bomba, mut eventos) = ligar(
            biblioteca,
            crate::video::CapturaEmCaixa::nova(CapturaQueFecha),
            arranjo(fibra, SignalBand::Nominal, Resolucao::P720),
            || {},
        )
        .expect("criar a thread da tela");
        assert!(matches!(
            esperar(&mut eventos),
            Some(EventoDaBomba::Fluxo { geracao: 1, .. })
        ));
        let mut quadros = 0_u32;
        // **Com prazo, e não só com a paciência de `esperar`.** A bomba que
        // segue de pé depois de a janela fechar não fica calada: ela pede
        // escoamento a cada tique, e um laço que só esperasse o próximo evento
        // giraria para sempre — o guarda penduraria em vez de reprovar.
        let prazo = Instant::now() + Duration::from_secs(10);
        let fim = loop {
            let evento = esperar(&mut eventos);
            assert!(
                Instant::now() < prazo && evento.is_some(),
                "a janela fechou e a bomba seguiu de pé, sem quadro e sem fim: é a \
                 transmissão que fica no ar, congelada"
            );
            match evento {
                Some(EventoDaBomba::Quadro(_)) => quadros += 1,
                Some(EventoDaBomba::Fim(fim)) => break fim,
                _ => {}
            }
        };
        assert!(
            quadros >= 1,
            "a bomba caiu antes do primeiro quadro: o caso é o do meio da transmissão"
        );
        let queda = fim.expect("a janela fechou e a bomba disse que parou a pedido");
        assert_eq!(
            queda.motivo,
            MotivoDeQueda::Captura,
            "quem acabou foi a captura: {queda:?}"
        );
        drop(bomba);
    }

    /// O som que a captura entrega chega ao fio como pacote Opus.
    ///
    /// O elo entre «a captura ouviu» e «o outro lado ouviu». O de baixo está
    /// provado em `seele-video`, onde o teste do macOS toca um som e exige
    /// ouvi-lo; deste ponto em diante quem responde é esta bomba, e o relato de
    /// campo — «coloquei uma música no computador que estava transmitindo e não
    /// ouvi» — não dizia em qual dos dois o som se perdia.
    #[test]
    fn o_som_da_captura_vira_pacote_no_fio() {
        let Some(biblioteca) = biblioteca() else {
            return;
        };
        let fibra = TetoDeVideo::com_caminho(20_000_000)
            .com_caminho_de_quem_hospeda(20_000_000)
            .com_espectadores(1);
        let (bomba, mut eventos) = ligar(
            biblioteca,
            CapturaComTom,
            arranjo(fibra, SignalBand::Nominal, Resolucao::P1080),
            || {},
        )
        .expect("criar a thread da tela");

        let mut viu_som = false;
        for _ in 0..40 {
            match esperar(&mut eventos) {
                Some(EventoDaBomba::Som(pacote)) => {
                    assert!(!pacote.is_empty(), "o pacote de som saiu vazio");
                    viu_som = true;
                    break;
                }
                Some(_) => {}
                None => break,
            }
        }
        drop(bomba);

        assert!(
            viu_som,
            "a captura entregou som e nenhum pacote saiu para o fio.\n\
             É a metade de baixo do relato «não ouvi»: a máquina ouviu, o \
             codificador de voz não produziu, e a transmissão sai muda sem erro."
        );
    }

    /// A tela parada tem de pedir o escoamento do que ficou pela metade.
    ///
    /// O defeito de campo: «a tela ficou travada pra mim que estou
    /// compartilhando e pra quem tá assistindo, em um frame só». O quadro-chave
    /// viaja em fatias e cada fatia precisa de uma chamada; as chamadas vinham
    /// só dos quadros novos; sem quadro novo a chave parava no ar. E enquanto
    /// ela está no ar todo quadro que chega é descartado — o do espelho local
    /// junto —, que é por que os dois lados congelam iguais.
    #[test]
    fn um_tique_sem_imagem_pede_para_escoar_o_que_ficou_no_ar() {
        let Some(biblioteca) = biblioteca() else {
            return;
        };
        let fibra = TetoDeVideo::com_caminho(20_000_000)
            .com_caminho_de_quem_hospeda(20_000_000)
            .com_espectadores(1);
        let (bomba, mut eventos) = ligar(
            biblioteca,
            CapturaParada,
            arranjo(fibra, SignalBand::Nominal, Resolucao::P1080),
            || {},
        )
        .expect("criar a thread da tela");

        assert_eq!(
            esperar(&mut eventos),
            Some(EventoDaBomba::Fluxo {
                geracao: 1,
                resolucao: Resolucao::P1080,
                medidas: (1920, 1080),
                teto_bps: 12_000_000,
            })
        );
        assert_eq!(
            esperar(&mut eventos),
            Some(EventoDaBomba::Escoar),
            "a tela parada não pediu escoamento, e um quadro-chave em voo \
             ficaria no ar para sempre — com os dois lados congelados"
        );
        drop(bomba);
    }

    /// Um quadro com bordas duras, que é o conteúdo caro de uma tela de
    /// trabalho. Um quadro chapado sairia com trinta bytes e não provaria nada.
    fn quadro(largura: usize, altura: usize, passo: usize) -> QuadroI420 {
        let mut y = Vec::with_capacity(largura * altura);
        for linha in 0..altura {
            for coluna in 0..largura {
                let claro = ((coluna + passo) / 8 + linha / 12).is_multiple_of(2);
                y.push(if claro { 235 } else { 16 });
            }
        }
        let croma = vec![128; largura.div_ceil(2) * altura.div_ceil(2)];
        QuadroI420::novo(largura, altura, y, croma.clone(), croma)
            .expect("os planos de um I420 montado aqui")
    }

    /// Onde procurar o módulo do Cisco, na ordem: o que quem roda apontou,
    /// depois a pasta de build.
    fn pastas() -> Vec<PathBuf> {
        let mut pastas = Vec::new();
        if let Some(apontado) = std::env::var_os("SEELE_OPENH264") {
            let caminho = PathBuf::from(apontado);
            pastas.push(if caminho.is_dir() {
                caminho
            } else {
                caminho.parent().map_or(caminho.clone(), PathBuf::from)
            });
        }
        pastas.push(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("..")
                .join("..")
                .join("target"),
        );
        pastas
    }

    /// A biblioteca, ou `None` com o motivo impresso.
    ///
    /// **Pula em vez de falhar, e o motivo é a licença**, o mesmo de
    /// `crate::video`: o módulo do Cisco não pode morar neste repositório, e um
    /// teste que o exigisse seria vermelho em toda máquina limpa.
    fn biblioteca() -> Option<BibliotecaDeVideo> {
        match BibliotecaDeVideo::procurar_e_carregar(&pastas()) {
            Ok(biblioteca) => Some(biblioteca),
            Err(motivo) => {
                let onde = modulo::publicado_para_este_sistema()
                    .map_or_else(|| "—".to_owned(), |m| m.url());
                // Ver `seele-video/tests/ida_e_volta.rs`: onde o codec é
                // exigido, faltar é falha e não licença para pular.
                // Só onde **há** módulo publicado. No Linux o Cisco não
                // publica nada, e ali pular é a resposta certa e não um buraco.
                assert!(
                    std::env::var_os("SEELE_EXIGE_CODEC").is_none()
                        || modulo::publicado_para_este_sistema().is_none(),
                    "SEELE_EXIGE_CODEC está ligado, este sistema tem módulo publicado \
                     e ele não está aqui: {motivo}.\n  Buscar: {onde}"
                );
                eprintln!(
                    "PULADO: {motivo}.\n  O produto não vem com codec, e é a licença que impõe \
                     isso.\n  Busque {onde} e aponte-o com SEELE_OPENH264.\n  Ligue \
                     SEELE_EXIGE_CODEC para que faltar vire falha em vez de pulo."
                );
                None
            }
        }
    }

    /// O próximo evento, ou `None` se a paciência acabar.
    ///
    /// Sondagem e não `blocking_recv` porque um teste que espera para sempre não
    /// é um teste que falha: é uma bateria que trava.
    fn esperar(eventos: &mut canal::Receiver<EventoDaBomba>) -> Option<EventoDaBomba> {
        let limite = Instant::now() + PACIENCIA;
        loop {
            match eventos.try_recv() {
                Ok(evento) => return Some(evento),
                Err(canal::error::TryRecvError::Empty) => {
                    if Instant::now() >= limite {
                        return None;
                    }
                    thread::sleep(Duration::from_millis(2));
                }
                Err(canal::error::TryRecvError::Disconnected) => return None,
            }
        }
    }

    /// O próximo evento que não é quadro.
    ///
    /// Com prazo próprio: quadros chegando sem parar não o seguram para sempre.
    fn esperar_controle(eventos: &mut canal::Receiver<EventoDaBomba>) -> Option<EventoDaBomba> {
        let limite = Instant::now() + PACIENCIA;
        loop {
            if Instant::now() >= limite {
                return None;
            }
            match esperar(eventos)? {
                EventoDaBomba::Quadro(_) | EventoDaBomba::Som(_) => {}
                outro => return Some(outro),
            }
        }
    }

    /// O arranjo que os testes deste módulo usam.
    ///
    /// **Os tetos daqui andaram com a régua de `crate::tela`, e o que eles
    /// provam não.** Os limiares passaram a ser bits por pixel, então 6 Mbps de
    /// subida deixaram de comprar 1080p e o cano da prova deixou de comprar
    /// 720p. Cada teto escrito nos testes abaixo é o menor que ainda faz aquele
    /// teste exercitar o degrau que ele nomeia.
    fn arranjo(teto: TetoDeVideo, faixa: SignalBand, escolha: Resolucao) -> Arranjo {
        Arranjo {
            prioridade: crate::tela::Prioridade::Nitidez,
            teto,
            faixa,
            escolha_de_resolucao: escolha,
            cadencia: Cadencia::Q30,
            // Com som, que é o padrão de quem não escolheu. Os testes deste
            // módulo são sobre o teto de vídeo; o caminho do som tem os dele em
            // `escoar_som`.
            com_som: true,
        }
    }

    // -----------------------------------------------------------------------
    // As provas
    // -----------------------------------------------------------------------

    /// **A razão desta onda existir**, num teste: a bomba nasce, gira, entrega
    /// quadros, e morre quando mandam.
    ///
    /// Antes dela `Connection::compartilhar_tela` devolvia `ScreenShareUnavailable`
    /// com todas as peças prontas na máquina — captura, codec, teto e transporte
    /// existiam e ninguém os chamava em sequência. Se este teste ficar vermelho,
    /// o recurso voltou a ser um botão que não faz nada.
    #[test]
    fn a_bomba_vai_da_captura_ao_quadro_e_para_quando_mandam() {
        let Some(biblioteca) = biblioteca() else {
            return;
        };
        let captura = CapturaDeMentira::default();
        let (bomba, mut eventos) = ligar(
            biblioteca,
            captura.clone(),
            arranjo(
                // **As duas pernas**, e não só a desta máquina: a de quem
                // hospeda parte de `CAMINHO_DA_PROVA_BPS` enquanto o
                // `HostUplink` não chega, e o `min` do §5.1 manda nela. Subir
                // uma só deixa o teto preso em 1,2 Mbps.
                TetoDeVideo::com_caminho(8_000_000).com_caminho_de_quem_hospeda(8_000_000),
                SignalBand::Nominal,
                Resolucao::P720,
            ),
            || {},
        )
        .expect("criar a thread da tela");

        // 1 — o primeiro evento é o fluxo, sempre. Quem escreve no fio precisa
        // do cabeçalho antes do primeiro byte de quadro (§3.6).
        assert_eq!(
            esperar(&mut eventos),
            Some(EventoDaBomba::Fluxo {
                geracao: 1,
                resolucao: Resolucao::P720,
                medidas: (1280, 720),
                teto_bps: 4_800_000,
            }),
            "a bomba entregou quadro antes de dizer em que fluxo ele vai"
        );
        assert_eq!(
            captura.inicios(),
            vec![(1280, 720)],
            "a captura tinha de começar no degrau que o teto comprou"
        );

        // 2 — e depois saem quadros de verdade, no fluxo que acabou de ser
        // anunciado. O primeiro é chave, com SPS e PPS na frente.
        let mut primeiro = None;
        for _ in 0..4 {
            if let Some(EventoDaBomba::Quadro(quadro)) = esperar(&mut eventos) {
                primeiro = Some(quadro);
                break;
            }
        }
        let primeiro = primeiro.expect("um quadro codificado em quatro tiques");
        assert_eq!(primeiro.geracao, 1);
        assert!(primeiro.chave, "o primeiro quadro de um fluxo é chave");
        assert!(
            primeiro.bytes.starts_with(&[0, 0, 0, 1]),
            "Annex-B começa com um código de início"
        );

        // 3 — e a thread morre quando mandam, dizendo que morreu de propósito.
        bomba.parar();
        let fim = loop {
            match esperar(&mut eventos) {
                Some(EventoDaBomba::Quadro(_)) => {}
                outro => break outro,
            }
        };
        assert_eq!(
            fim,
            Some(EventoDaBomba::Fim(None)),
            "a thread tinha de dizer que o fim foi pedido, e não que morreu"
        );
    }

    /// §3.6 e §5.1: **trocar de degrau é abrir um fluxo novo**, e são três
    /// coisas que recomeçam juntas — captura, codificador e fluxo.
    ///
    /// A escada é a do §5.1, e a mesma de `crate::video`: entra gente, a perna
    /// de quem hospeda é dividida por mais um, o teto cai, e o degrau que o
    /// orçamento compra cai com ele.
    ///
    /// Se a captura **não** recomeçar, o codificador recusa o próximo quadro com
    /// `QuadroDeTamanhoErrado` e a bomba morre — que é exatamente o defeito que
    /// esta prova existe para prender.
    #[test]
    fn trocar_de_degrau_recomeca_captura_codificador_e_fluxo() {
        let Some(biblioteca) = biblioteca() else {
            return;
        };
        let fibra = TetoDeVideo::com_caminho(20_000_000)
            .com_caminho_de_quem_hospeda(20_000_000)
            .com_espectadores(1);
        let captura = CapturaDeMentira::default();
        let (bomba, mut eventos) = ligar(
            biblioteca,
            captura.clone(),
            arranjo(fibra, SignalBand::Nominal, Resolucao::P1080),
            || {},
        )
        .expect("criar a thread da tela");

        assert_eq!(
            esperar(&mut eventos),
            Some(EventoDaBomba::Fluxo {
                geracao: 1,
                resolucao: Resolucao::P1080,
                medidas: (1920, 1080),
                teto_bps: 12_000_000,
            })
        );

        // Entram mais duas pessoas: 12 Mbps ÷ 3 = 4, que é abaixo do limiar de
        // 1080p e acima do de 720p.
        assert!(bomba.teto(fibra.com_espectadores(3), SignalBand::Nominal));

        assert_eq!(
            esperar_controle(&mut eventos),
            Some(EventoDaBomba::Fluxo {
                geracao: 2,
                resolucao: Resolucao::P720,
                medidas: (1280, 720),
                teto_bps: 4_000_000,
            }),
            "o degrau caiu e ninguém abriu fluxo novo: quem recebe leria 720p \
             sob um cabeçalho que anuncia 1080p"
        );
        assert_eq!(
            captura.inicios(),
            vec![(1920, 1080), (1280, 720)],
            "a captura tinha de recomeçar no degrau novo"
        );

        // E os quadros que saem depois são do fluxo novo, não do velho.
        let mut vistos = 0_u32;
        for _ in 0..8 {
            if let Some(EventoDaBomba::Quadro(quadro)) = esperar(&mut eventos) {
                assert_eq!(quadro.geracao, 2, "quadro do fluxo velho no fluxo novo");
                vistos += 1;
                if vistos == 2 {
                    break;
                }
            }
        }
        assert!(vistos > 0, "nenhum quadro saiu depois de trocar de degrau");
        bomba.parar();
    }

    /// **Uma bomba que morre diz o que a matou, e quem escoa repassa.**
    ///
    /// O fim com erro era uma `String`: «o codificador foi armado para 1280x720
    /// e recebeu 640x360». Serve ao `seele.log` e não serve à pessoa — ninguém
    /// escreve uma frase a partir dela sem adivinhar. O motor do enlace precisa
    /// do motivo enumerado para a casca dizer «o codificador recusou» ou «a
    /// captura parou» (`Aviso::TelaCaiu`), e este é o lugar em que ele nasce.
    ///
    /// Os dois casos são os de campo: o codificador recusando um quadro **no
    /// meio** da transmissão, e a captura recusando recomeçar quando a pessoa
    /// troca de degrau.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_bomba_que_morre_diz_se_foi_o_codificador_ou_a_captura() {
        /// Entrega `bons` quadros do tamanho pedido e depois um do tamanho
        /// errado, que o codificador recusa.
        #[derive(Debug)]
        struct FonteQueEntorta {
            largura: usize,
            altura: usize,
            bons: usize,
            passo: AtomicUsize,
        }
        impl FonteDeQuadros for FonteQueEntorta {
            fn tomar(&self) -> Option<QuadroI420> {
                let passo = self.passo.fetch_add(1, Ordering::Relaxed);
                if passo < self.bons {
                    Some(quadro(self.largura, self.altura, passo))
                } else {
                    Some(quadro(self.largura / 2, self.altura / 2, passo))
                }
            }
        }
        #[derive(Debug)]
        struct CapturaQueEntorta;
        impl Captura for CapturaQueEntorta {
            type Fonte = FonteQueEntorta;
            fn iniciar(
                &mut self,
                resolucao: Resolucao,
                _cadencia: Cadencia,
            ) -> Result<Self::Fonte, CapturaRecusou> {
                Ok(FonteQueEntorta {
                    largura: resolucao.largura(),
                    altura: resolucao.altura(),
                    bons: 3,
                    passo: AtomicUsize::new(0),
                })
            }
        }
        /// Começa uma vez, e recusa recomeçar: a janela que fechou.
        #[derive(Debug, Default)]
        struct CapturaQueNaoRecomeca {
            inicios: usize,
        }
        impl Captura for CapturaQueNaoRecomeca {
            type Fonte = FonteDeMentira;
            fn iniciar(
                &mut self,
                resolucao: Resolucao,
                _cadencia: Cadencia,
            ) -> Result<Self::Fonte, CapturaRecusou> {
                self.inicios += 1;
                if self.inicios > 1 {
                    return Err(CapturaRecusou::nova(resolucao, "a janela fechou"));
                }
                Ok(FonteDeMentira {
                    largura: resolucao.largura(),
                    altura: resolucao.altura(),
                    passo: AtomicUsize::new(0),
                })
            }
        }

        let Some(biblioteca) = biblioteca() else {
            return;
        };
        let fibra = TetoDeVideo::com_caminho(20_000_000)
            .com_caminho_de_quem_hospeda(20_000_000)
            .com_espectadores(1);

        // ---- o codificador recusa um quadro no meio
        let (bomba, mut eventos) = ligar(
            biblioteca.clone(),
            CapturaQueEntorta,
            arranjo(fibra, SignalBand::Nominal, Resolucao::P720),
            || {},
        )
        .expect("criar a thread da tela");
        assert!(matches!(
            esperar(&mut eventos),
            Some(EventoDaBomba::Fluxo { geracao: 1, .. })
        ));
        let mut quadros = 0_u32;
        let fim = loop {
            match esperar(&mut eventos) {
                Some(EventoDaBomba::Quadro(_)) => quadros += 1,
                Some(EventoDaBomba::Fim(fim)) => break fim,
                Some(_) => {}
                None => panic!("a bomba não disse que acabou"),
            }
        };
        assert!(
            quadros >= 1,
            "a bomba morreu antes do primeiro quadro: o caso é o do meio da transmissão"
        );
        let queda =
            fim.expect("o codificador recusou um quadro e a bomba disse que parou a pedido");
        assert_eq!(
            queda.motivo,
            MotivoDeQueda::Codificador,
            "quem recusou foi o codificador: {queda:?}"
        );
        assert!(
            !queda.detalhe.is_empty(),
            "o detalhe é o que o `seele.log` tem para mostrar"
        );
        drop(bomba);

        // ---- a captura recusa recomeçar, e quem escoa repassa o motivo
        let (saida, _entrada) = par_paciente().await;
        let (bomba, mut eventos) = ligar(
            biblioteca,
            CapturaQueNaoRecomeca::default(),
            arranjo(fibra, SignalBand::Nominal, Resolucao::P1080),
            || {},
        )
        .expect("criar a thread da tela");
        let escoando = tokio::spawn(async move {
            escoar(&saida, ScreenId(7), ScreenSource::Monitor, &mut eventos).await
        });
        // A pessoa baixa o próprio teto: a captura tem de recomeçar noutro
        // degrau, e é aí que ela recusa. A ordem espera na fila da bomba até o
        // primeiro fluxo armar.
        assert!(bomba.escolha(Resolucao::P720, Cadencia::Q30));
        let fim = tokio::time::timeout(PACIENCIA, escoando)
            .await
            .expect("quem escoa não voltou: a bomba morta não disse o fim")
            .expect("a tarefa de escoar");
        match fim {
            Err(ErroDeTela::Produtor { motivo, detalhe }) => {
                assert_eq!(
                    motivo,
                    MotivoDeQueda::Captura,
                    "quem recusou foi a captura: {detalhe}"
                );
                assert_eq!(
                    ErroDeTela::Produtor { motivo, detalhe }.motivo_de_queda(),
                    MotivoDeQueda::Captura
                );
            }
            outro => panic!(
                "a captura recusou recomeçar e quem escoa devolveu {outro:?}: o motor do enlace \
                 leria isto como um fim limpo, ou como um fluxo que caiu"
            ),
        }
        drop(bomba);
    }

    #[test]
    fn a_escolha_da_pessoa_troca_o_degrau_e_a_mesma_escolha_nao_troca_nada() {
        // Até a 0.7.14 este botão respondia erro. A bomba não tinha ordem que
        // trocasse a escolha da pessoa — `Ordem` era `Teto`, `Chave` e `Parar`
        // —, e a ponte preferiu recusar a aceitar um terço do pedido e escrever
        // os três números no painel como se todos tivessem pegado.
        let Some(biblioteca) = biblioteca() else {
            return;
        };
        // Fibra de sobra, e uma pessoa só: assim o degrau é decidido pela
        // escolha e não pelo teto, que é justamente o que este teste mede.
        let fibra = TetoDeVideo::com_caminho(20_000_000)
            .com_caminho_de_quem_hospeda(20_000_000)
            .com_espectadores(1);
        let captura = CapturaDeMentira::default();
        let (bomba, mut eventos) = ligar(
            biblioteca,
            captura.clone(),
            arranjo(fibra, SignalBand::Nominal, Resolucao::P1080),
            || {},
        )
        .expect("criar a thread da tela");

        let Some(EventoDaBomba::Fluxo { resolucao, .. }) = esperar(&mut eventos) else {
            panic!("a bomba não abriu o primeiro fluxo");
        };
        assert_eq!(resolucao, Resolucao::P1080);

        // A pessoa baixa o próprio teto para 720p.
        assert!(bomba.escolha(Resolucao::P720, Cadencia::Q30));
        let Some(EventoDaBomba::Fluxo {
            geracao, resolucao, ..
        }) = esperar_controle(&mut eventos)
        else {
            panic!("a escolha não abriu fluxo novo");
        };
        assert_eq!(resolucao, Resolucao::P720, "a escolha não pegou");
        assert_eq!(
            geracao, 2,
            "o fluxo tinha de recomeçar: o tamanho vai no cabeçalho"
        );
        assert_eq!(
            captura.inicios(),
            vec![(1920, 1080), (1280, 720)],
            "a captura tinha de recomeçar no degrau novo"
        );

        // E a mesma escolha de novo não faz nada. Sem esta guarda, apertar
        // APLICAR duas vezes piscaria a imagem de todo mundo da sala por causa
        // de um clique que não mudou nada.
        assert!(bomba.escolha(Resolucao::P720, Cadencia::Q30));
        let mut fluxos = 0_u32;
        for _ in 0..12 {
            match esperar(&mut eventos) {
                Some(EventoDaBomba::Fluxo { .. }) => fluxos += 1,
                Some(_) => {}
                None => break,
            }
        }
        assert_eq!(fluxos, 0, "a mesma escolha recomeçou o fluxo à toa");
        assert_eq!(
            captura.inicios().len(),
            2,
            "a captura recomeçou por causa de uma escolha que não mudou"
        );

        bomba.parar();
    }

    /// §3.2: **quem para é o vídeo, e parar não é morrer.**
    ///
    /// *«Uma conversa com a tela travando é o produto funcionando; uma conversa
    /// picotando porque alguém abriu a tela é o produto quebrado.»* A outra
    /// metade da frase é esta: quando o sinal volta, a tela volta sozinha, sem
    /// ninguém apertar nada. Uma bomba que morresse no sinal crítico obrigaria a
    /// casca a distinguir «parou porque o sinal caiu» de «parou porque a pessoa
    /// apertou» — a distinção que o §3.6 existe para manter.
    #[test]
    fn o_sinal_critico_para_o_video_e_o_sinal_que_volta_o_rearma() {
        let Some(biblioteca) = biblioteca() else {
            return;
        };
        let teto = TetoDeVideo::com_caminho(8_000_000).com_caminho_de_quem_hospeda(8_000_000);
        let captura = CapturaDeMentira::default();
        let (bomba, mut eventos) = ligar(
            biblioteca,
            captura.clone(),
            arranjo(teto, SignalBand::Nominal, Resolucao::P720),
            || {},
        )
        .expect("criar a thread da tela");

        assert!(matches!(
            esperar(&mut eventos),
            Some(EventoDaBomba::Fluxo { geracao: 1, .. })
        ));

        assert!(bomba.teto(teto, SignalBand::Critical));
        assert_eq!(
            esperar_controle(&mut eventos),
            Some(EventoDaBomba::Parou(MotivoDeParada::SinalCritico)),
            "o sinal crítico tinha de parar o vídeo com motivo, e não em silêncio"
        );

        // E parou de verdade. Quatro intervalos de quadro depois, nada saiu:
        // uma bomba que continuasse codificando com o fluxo fechado gastaria a
        // CPU que o §2 mandou não disputar com a voz, e gastaria justamente
        // quando o sinal está crítico.
        thread::sleep(Duration::from_millis(120));
        assert!(
            matches!(eventos.try_recv(), Err(canal::error::TryRecvError::Empty)),
            "a bomba continuou produzindo depois de o vídeo ter parado"
        );

        // O sinal volta, e a tela volta com ele — fluxo novo, captura nova.
        assert!(bomba.teto(teto, SignalBand::Nominal));
        assert_eq!(
            esperar_controle(&mut eventos),
            Some(EventoDaBomba::Fluxo {
                geracao: 2,
                resolucao: Resolucao::P720,
                medidas: (1280, 720),
                teto_bps: 4_800_000,
            }),
            "o sinal voltou e a tela não voltou com ele"
        );
        assert_eq!(captura.inicios(), vec![(1280, 720), (1280, 720)]);
        bomba.parar();
    }

    /// **Um quadro acima do teto do fio é dito, contado à parte e seguido de
    /// quadro-chave** (a P13 do plano F1b, pedido da orquestradora).
    ///
    /// Com o teto em 4 MiB (D-fio-9), acima do quadro I420 cru de 1080p, isto
    /// só acontece com um codificador doente. Mesmo assim: o quadro descartado
    /// era a referência dos que vêm depois, e quem assiste decodificaria imagem
    /// quebrada até alguém pedir um quadro-chave. O laço pede, e diz no
    /// registro o tamanho e o teto, em vez de somar o descarte calado com os do
    /// orçamento.
    ///
    /// Num runtime de uma thread só, e com o registro capturado nesta thread:
    /// a linha sai de dentro do laço, que roda aqui.
    #[test]
    fn um_quadro_acima_do_teto_do_fio_e_dito_contado_e_pede_quadro_chave() {
        let rastro = crate::rastro_de_teste::Rastro::a_partir_de(tracing::Level::WARN);
        let _guarda = tracing::subscriber::set_default(rastro.clone());
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("o runtime do teste");
        let (contagem, ordem) = runtime.block_on(async {
            let (saida, _entrada) = crate::tela::tests::par().await;
            let (manda, mut eventos) = canal::channel(8);
            let (manda_ordem, recebe_ordem) = mpsc::channel();
            let pedido = PedidoDeChave(manda_ordem, CodificadorEmUso::default());
            let escoando = tokio::spawn(async move {
                escoar_com_espelho(
                    &saida,
                    None,
                    ScreenId(1),
                    ScreenSource::Monitor,
                    &mut eventos,
                    |_| {},
                    Some(&pedido),
                    None,
                )
                .await
            });
            for evento in [
                EventoDaBomba::Fluxo {
                    geracao: 1,
                    resolucao: Resolucao::P720,
                    medidas: (1280, 720),
                    teto_bps: 8_000_000,
                },
                EventoDaBomba::Quadro(QuadroParaOFio {
                    sequencia: 1,
                    geracao: 1,
                    chave: false,
                    bytes: vec![0; crate::tela::MAX_QUADRO_LEN + 1],
                }),
                EventoDaBomba::Fim(None),
            ] {
                manda.send(evento).await.expect("o laço está ouvindo");
            }
            let contagem = escoando
                .await
                .expect("a tarefa de escoar")
                .expect("o laço acabou bem");
            (
                contagem,
                recebe_ordem.try_iter().find(|ordem| *ordem == Ordem::Chave),
            )
        });

        assert_eq!(contagem.grandes_demais, 1, "{contagem:?}");
        assert_eq!(
            ordem,
            Some(Ordem::Chave),
            "o quadro descartado era referência dos próximos, e ninguém pediu chave"
        );
        let linhas = rastro.linhas();
        assert!(
            linhas
                .iter()
                .any(|linha| linha.contains("passou do teto do fio") && linha.contains("4194305")),
            "o descarte não foi dito no registro com o tamanho: {linhas:#?}"
        );
    }

    /// **A pausa pelo sinal chega a quem transmite, com o motivo, e a volta
    /// também.**
    ///
    /// Sem codec: os eventos são os que a bomba manda, postos à mão no canal.
    /// O que se prende é quem escoa — era ele que recebia o `Parou(motivo)` e
    /// o jogava fora.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_pausa_pelo_sinal_e_dita_ao_espelho_com_o_motivo_e_a_volta_tambem() {
        let (saida, _entrada) = par_paciente().await;
        let (manda, mut eventos) = canal::channel(16);
        let fluxo = |geracao| EventoDaBomba::Fluxo {
            geracao,
            resolucao: Resolucao::P540,
            medidas: (960, 540),
            teto_bps: 1_000_000,
        };
        for evento in [
            fluxo(1),
            EventoDaBomba::Parou(MotivoDeParada::SinalCritico),
            fluxo(2),
            EventoDaBomba::Parou(MotivoDeParada::AbaixoDoPiso),
            EventoDaBomba::Fim(None),
        ] {
            manda.send(evento).await.unwrap();
        }
        let mut vistos = Vec::new();
        escoar_com_espelho(
            &saida,
            None,
            ScreenId(44),
            ScreenSource::Monitor,
            &mut eventos,
            |evento| {
                vistos.push(match evento {
                    EspelhoDaTela::Abriu { .. } => "abriu".to_owned(),
                    EspelhoDaTela::Quadro { .. } => "quadro".to_owned(),
                    EspelhoDaTela::Parou(motivo) => format!("parou: {motivo:?}"),
                });
            },
            None,
            None,
        )
        .await
        .expect("escoar até o fim pedido");
        assert_eq!(
            vistos,
            [
                "abriu",
                "parou: SinalCritico",
                "abriu",
                "parou: AbaixoDoPiso"
            ],
            "o teto parou o vídeo e quem escoa não disse a quem transmite — ou disse sem o \
             motivo, ou fora de ordem: a pessoa ficaria olhando o espelho congelado sem \
             saber que a sala não vê nada"
        );
    }

    /// **O espelho diz qual codificador abriu o fluxo**, pelo nome que a
    /// thread da bomba escreveu na placa.
    ///
    /// É o caminho por onde o nome sai do motor: a thread o diz
    /// ([`CodificadorEmUso::dizer`]), quem escoa o lê da alça ao abrir o fluxo, e
    /// o espelho o leva ao `Aviso::TelaAbriu`. Sem alça, ou com a placa vazia (a
    /// câmera), o espelho diz `None` em vez de um nome inventado.
    ///
    /// Sem o módulo do Cisco: os eventos são escritos à mão, e o nome também.
    #[tokio::test(flavor = "multi_thread")]
    async fn o_espelho_diz_qual_codificador_abriu_o_fluxo() {
        async fn aberto_com(pedido: Option<PedidoDeChave>) -> Vec<Option<String>> {
            let (saida, _entrada) = par_paciente().await;
            let (manda, mut eventos) = canal::channel(4);
            for evento in [
                EventoDaBomba::Fluxo {
                    geracao: 1,
                    resolucao: Resolucao::P720,
                    medidas: (1280, 720),
                    teto_bps: 4_000_000,
                },
                EventoDaBomba::Fim(None),
            ] {
                manda.send(evento).await.expect("o canal cabe os dois");
            }
            let mut ditos = Vec::new();
            escoar_com_espelho(
                &saida,
                None,
                ScreenId(1),
                ScreenSource::Monitor,
                &mut eventos,
                |visto| {
                    if let EspelhoDaTela::Abriu { codificador, .. } = visto {
                        ditos.push(codificador);
                    }
                },
                pedido.as_ref(),
                None,
            )
            .await
            .expect("o laço acabou bem");
            // Sem novo Fluxo nem reabertura: o primeiro nome ficou velho
            // assim que o motor mudou no meio da transmissão.
            if let Some(alca) = pedido.filter(|p| p.codificador().is_some()) {
                assert_eq!(
                    ditos
                        .first()
                        .and_then(Option::as_ref)
                        .and_then(CodificadorEmUso::nome)
                        .as_deref(),
                    Some("MFT de teste")
                );
                alca.1.dizer(seele_video::codec::NOME_DO_OPENH264);
            }
            ditos
                .into_iter()
                .map(|placa| placa.and_then(|p| p.nome()))
                .collect()
        }

        let (manda_ordem, _ordens) = mpsc::channel();
        let placa = CodificadorEmUso::default();
        placa.dizer("MFT de teste");
        assert_eq!(
            aberto_com(Some(PedidoDeChave(manda_ordem, placa))).await,
            vec![Some(seele_video::codec::NOME_DO_OPENH264.to_owned())],
            "depois da troca, o espelho continua com o nome do motor antigo"
        );

        let (manda_ordem, _ordens) = mpsc::channel();
        assert_eq!(
            aberto_com(Some(PedidoDeChave(
                manda_ordem,
                CodificadorEmUso::default()
            )))
            .await,
            vec![None],
            "com a placa vazia (a câmera, que a janela codifica) o espelho inventou um nome"
        );
        assert_eq!(
            aberto_com(None).await,
            vec![None],
            "sem alça nenhuma o espelho inventou um nome"
        );
    }

    /// **A bomba diz o codificador que armou antes de o fluxo sair.**
    ///
    /// Pela thread de verdade: quem recebe o primeiro `Fluxo` já acha o nome
    /// na alça, e é o nome de um codificador desta casa. Precisa do módulo do
    /// Cisco (`SEELE_OPENH264`), como os outros testes que armam a bomba.
    #[test]
    fn a_bomba_diz_o_codificador_que_armou_antes_de_o_fluxo_sair() {
        let Some(biblioteca) = biblioteca() else {
            return;
        };
        let fibra = TetoDeVideo::com_caminho(20_000_000)
            .com_caminho_de_quem_hospeda(20_000_000)
            .com_espectadores(1);
        let (bomba, mut eventos) = ligar(
            biblioteca,
            CapturaParada,
            arranjo(fibra, SignalBand::Nominal, Resolucao::P720),
            || {},
        )
        .expect("criar a thread da tela");
        let alca = bomba.pedido_de_chave();
        assert!(
            matches!(esperar(&mut eventos), Some(EventoDaBomba::Fluxo { .. })),
            "a bomba não abriu fluxo"
        );
        let nome = alca.codificador();
        assert!(
            nome.as_deref().is_some_and(|nome| !nome.trim().is_empty()),
            "o fluxo abriu e a bomba não disse qual codificador o abriu: {nome:?}"
        );
        assert_eq!(
            nome,
            bomba.codificador(),
            "a alça e a bomba dizem nomes diferentes"
        );
        bomba.parar();
    }

    /// A bomba inteira, ligada num par QUIC de verdade: da captura ao byte que
    /// o outro lado lê.
    ///
    /// É o fecho do ciclo, e o que ele prende que nenhum dos testes acima prende
    /// é a tradução do [`EventoDaBomba::Fluxo`] em cabeçalho de abertura: a
    /// resolução que quem recebe lê é a que o **codificador** está usando, e não
    /// a que a pessoa pediu (§5, *a tela não promete a escolha*).
    #[tokio::test(flavor = "multi_thread")]
    async fn descarte_por_orcamento_nao_entrega_predicoes_quebradas_ao_espelho() {
        let (saida, _entrada) = par_paciente().await;
        let (manda, mut eventos) = canal::channel(16);
        let (manda_ordem, recebe_ordem) = mpsc::channel();
        let pedido = PedidoDeChave(manda_ordem, CodificadorEmUso::default());
        manda
            .send(EventoDaBomba::Fluxo {
                geracao: 1,
                resolucao: Resolucao::P540,
                medidas: (960, 540),
                teto_bps: 8_000,
            })
            .await
            .unwrap();
        for (sequencia, chave, tamanho) in [(1, false, 1200), (2, false, 40), (3, true, 40)] {
            manda
                .send(EventoDaBomba::Quadro(QuadroParaOFio {
                    geracao: 1,
                    sequencia,
                    chave,
                    bytes: vec![sequencia as u8; tamanho],
                }))
                .await
                .unwrap();
        }
        for _ in 0..4 {
            manda.send(EventoDaBomba::Escoar).await.unwrap();
        }
        manda
            .send(EventoDaBomba::Quadro(QuadroParaOFio {
                geracao: 1,
                sequencia: 4,
                chave: false,
                bytes: vec![4; 40],
            }))
            .await
            .unwrap();
        manda.send(EventoDaBomba::Fim(None)).await.unwrap();
        let mut vistos = Vec::new();
        let contagem = escoar_com_espelho(
            &saida,
            None,
            ScreenId(43),
            ScreenSource::Monitor,
            &mut eventos,
            |evento| {
                if let EspelhoDaTela::Quadro { bytes, .. } = evento {
                    vistos.push(bytes.first().copied().unwrap());
                }
            },
            Some(&pedido),
            None,
        )
        .await
        .unwrap();
        assert_eq!(
            vistos,
            vec![3, 4],
            "o delta depois do quadro perdido não pode aparecer"
        );
        assert_eq!(contagem.descartados, 2);
        assert_eq!(
            recebe_ordem
                .try_iter()
                .filter(|o| *o == Ordem::Chave)
                .count(),
            1
        );
    }

    /// O próximo quadro codificado em até `prazo`, ou `None`.
    fn proximo_quadro(
        eventos: &mut canal::Receiver<EventoDaBomba>,
        prazo: Duration,
    ) -> Option<QuadroParaOFio> {
        let limite = Instant::now() + prazo;
        while Instant::now() < limite {
            match eventos.try_recv() {
                Ok(EventoDaBomba::Quadro(quadro)) => return Some(quadro),
                Ok(_) | Err(canal::error::TryRecvError::Empty) => {
                    thread::sleep(Duration::from_millis(2));
                }
                Err(canal::error::TryRecvError::Disconnected) => return None,
            }
        }
        None
    }

    /// **Com a janela parada, o pedido de chave é atendido** com a última
    /// imagem, em menos de um segundo. Antes, o pedido ficava guardado até a
    /// captura mandar um quadro novo, e a janela parada não manda: quem entrou
    /// depois via um quadro só, ou preto, até alguém mexer na janela.
    #[test]
    fn com_a_janela_parada_o_pedido_de_chave_sai_com_a_ultima_imagem() {
        let Some(biblioteca) = biblioteca() else {
            return;
        };
        let (bomba, mut eventos) = ligar(
            biblioteca,
            CapturaDeUmQuadro::default(),
            arranjo(
                TetoDeVideo::com_caminho(8_000_000).com_caminho_de_quem_hospeda(8_000_000),
                SignalBand::Nominal,
                Resolucao::P540,
            ),
            || {},
        )
        .expect("criar a thread da tela");
        let primeiro = proximo_quadro(&mut eventos, PACIENCIA).expect("o quadro da janela");
        assert!(primeiro.chave);
        // A janela já parou: nada sai sem pedido. Mais de um segundo, que é
        // o piso entre chaves: o pedido seguinte é o primeiro, e sai na hora.
        assert!(
            proximo_quadro(&mut eventos, ENTRE_CHAVES + Duration::from_millis(200)).is_none(),
            "saiu quadro sem pedido com a janela parada"
        );

        let pediu = Instant::now();
        assert!(bomba.chave());
        let resposta = proximo_quadro(&mut eventos, Duration::from_secs(2));
        let demorou = pediu.elapsed();
        bomba.parar();
        let resposta = resposta.expect("com a janela parada, o pedido de chave ficou sem resposta");
        assert!(resposta.chave, "a resposta ao pedido não saiu como chave");
        assert!(
            demorou < Duration::from_millis(500),
            "a chave levou {demorou:?}, e quem entrou ficou esse tempo sem imagem"
        );
        assert_eq!(
            resposta.geracao, primeiro.geracao,
            "a chave saiu noutro fluxo"
        );
    }

    /// A janela em que um fluxo novo tem de atender a algum pedido de chave.
    ///
    /// Era de 600 ms, e sob carga reprovava sem defeito: a chave de abertura
    /// saía atrasada e empurrava o piso de [`ENTRE_CHAVES`] para depois da
    /// janela. Agora a janela só começa depois da chave de abertura
    /// ([`esperar_a_chave_de_abertura`]) e de um piso inteiro, e é folgada.
    ///
    /// Folgada sem deixar passar defeito porque os testes que a usam capturam
    /// uma janela parada ([`CapturaDeUmQuadro`]): sem quadro novo, o GOP do
    /// VideoToolbox e do Media Foundation (uma chave a cada dois segundos de
    /// quadros, sem pedido e sem olhar o balde) não solta nada, e toda chave
    /// que sai na janela foi pedida. Com a captura mexendo, aquela chave caía
    /// na janela e as mutações MB4 e MN1 de `mutar-parte1.py` sobreviviam.
    const JANELA_DOS_PEDIDOS: Duration = Duration::from_secs(3);

    /// Espera a chave com que o fluxo `geracao` abre.
    ///
    /// É a do codificador novo: sai sem pedido e sem passar pelo balde. A janela
    /// dos pedidos começa depois dela, e não depois do `Fluxo`: atrasada pela
    /// carga, ela empurrava o piso para dentro da janela.
    fn esperar_a_chave_de_abertura(eventos: &mut canal::Receiver<EventoDaBomba>, geracao: u64) {
        let limite = Instant::now() + PACIENCIA;
        while let Some(quadro) =
            proximo_quadro(eventos, limite.saturating_duration_since(Instant::now()))
        {
            if quadro.geracao == geracao && quadro.chave {
                return;
            }
        }
        panic!("o fluxo {geracao} não abriu com chave");
    }

    /// Conta as chaves que saem em `duracao` com um pedido a cada 10 ms.
    fn chaves_com_pedidos_sem_parar(
        bomba: &Bomba,
        eventos: &mut canal::Receiver<EventoDaBomba>,
        duracao: Duration,
    ) -> Vec<Duration> {
        let inicio = Instant::now();
        let mut chaves = Vec::new();
        while inicio.elapsed() < duracao {
            let _ = bomba.chave();
            while let Ok(evento) = eventos.try_recv() {
                if let EventoDaBomba::Quadro(quadro) = evento {
                    if quadro.chave {
                        chaves.push(inicio.elapsed());
                    }
                }
            }
            thread::sleep(Duration::from_millis(10));
        }
        chaves
    }

    /// **Um par que pede chave sem parar não passa de uma por segundo**, com a
    /// janela parada (a última imagem refeita) e com a janela mexendo — o teto
    /// é de quem transmite, venha o pedido de onde vier. Sem ele eram 13 em
    /// 3 s parada, e uma por quadro mexendo.
    #[test]
    fn um_par_pedindo_sem_parar_nao_passa_de_uma_chave_por_segundo() {
        let Some(biblioteca) = biblioteca() else {
            return;
        };
        let teto = || TetoDeVideo::com_caminho(8_000_000).com_caminho_de_quem_hospeda(8_000_000);
        let (parada, mut eventos) = ligar(
            biblioteca.clone(),
            CapturaDeUmQuadro::default(),
            arranjo(teto(), SignalBand::Nominal, Resolucao::P540),
            || {},
        )
        .expect("criar a thread da tela");
        proximo_quadro(&mut eventos, PACIENCIA).expect("o quadro da janela");
        let chaves = chaves_com_pedidos_sem_parar(&parada, &mut eventos, Duration::from_secs(3));
        parada.parar();
        assert!(
            (2..=3).contains(&chaves.len()),
            "janela parada: {} chaves em 3 s ({chaves:?})",
            chaves.len()
        );
        for par in chaves.windows(2) {
            if let [antes, depois] = par {
                assert!(
                    *depois - *antes >= ENTRE_CHAVES - Duration::from_millis(50),
                    "duas chaves a menos de um segundo: {chaves:?}"
                );
            }
        }

        let (mexendo, mut eventos) = ligar(
            biblioteca,
            CapturaDeMentira::default(),
            arranjo(teto(), SignalBand::Nominal, Resolucao::P540),
            || {},
        )
        .expect("criar a thread da tela");
        proximo_quadro(&mut eventos, PACIENCIA).expect("o primeiro quadro");
        let chaves = chaves_com_pedidos_sem_parar(&mexendo, &mut eventos, Duration::from_secs(3));
        mexendo.parar();
        // As do GOP do próprio codificador também contam aqui: três pedidas,
        // no máximo, e as que o codificador põe sozinho.
        assert!(
            chaves.len() <= 5,
            "janela mexendo: {} chaves em 3 s ({chaves:?})",
            chaves.len()
        );
    }

    /// **A chave que não coube no balde desce o degrau, e no mais baixo segura
    /// as chaves até o balde encher.** Antes, o canal virava uma sequência de
    /// fotos e o codificador gastava uma chave por tique, jogada fora.
    #[test]
    fn a_chave_acima_do_balde_desce_o_degrau_e_no_piso_segura_as_chaves() {
        let Some(biblioteca) = biblioteca() else {
            return;
        };
        let fibra = || {
            TetoDeVideo::com_caminho(20_000_000)
                .com_caminho_de_quem_hospeda(20_000_000)
                .com_espectadores(1)
        };
        let captura = CapturaDeUmQuadro::default();
        let (bomba, mut eventos) = ligar(
            biblioteca,
            captura.clone(),
            arranjo(fibra(), SignalBand::Nominal, Resolucao::P1080),
            || {},
        )
        .expect("criar a thread da tela");
        let Some(EventoDaBomba::Fluxo {
            resolucao,
            mut geracao,
            ..
        }) = esperar(&mut eventos)
        else {
            panic!("a bomba não abriu o primeiro fluxo");
        };
        assert_eq!(resolucao, Resolucao::P1080);
        let pedido = bomba.pedido_de_chave();

        for esperado in [Resolucao::P720, Resolucao::P540] {
            pedido.chave_acima_do_balde(geracao, Instant::now() + Duration::from_secs(60));
            // O próximo fluxo, e só ele: uma reabertura no mesmo degrau antes
            // da descida é uma chave a mais e uma piscada para quem assiste.
            exigir_fluxo(
                &mut eventos,
                (esperado, geracao + 1),
                "o degrau não desceu um, ou o fluxo reabriu antes no mesmo degrau",
            );
            geracao += 1;
            if esperado == Resolucao::P720 {
                // O fluxo novo tem balde novo: a espera do velho (60 s) não
                // fica, e um pedido é atendido no ritmo de sempre.
                esperar_a_chave_de_abertura(&mut eventos, geracao);
                thread::sleep(ENTRE_CHAVES);
                while eventos.try_recv().is_ok() {}
                let soltas = chaves_com_pedidos_sem_parar(&bomba, &mut eventos, JANELA_DOS_PEDIDOS);
                assert!(
                    !soltas.is_empty(),
                    "o degrau novo herdou a espera da dívida do fluxo velho: {soltas:?}"
                );
            }
        }
        assert_eq!(
            captura.inicios(),
            vec![(1920, 1080), (1280, 720), (960, 540)],
            "a captura tinha de recomeçar em cada degrau, uma vez só"
        );

        // No piso: nada para descer, e nenhuma chave antes de o balde encher,
        // por mais que peçam. A chave de abertura do 540p sai antes: atrasada
        // pela carga, ela caía na janela e parecia uma chave com o balde em
        // dívida.
        esperar_a_chave_de_abertura(&mut eventos, geracao);
        thread::sleep(ENTRE_CHAVES);
        while eventos.try_recv().is_ok() {}
        let cheio_em = Instant::now() + Duration::from_millis(1_500);
        pedido.chave_acima_do_balde(geracao, cheio_em);
        let chaves = chaves_com_pedidos_sem_parar(&bomba, &mut eventos, Duration::from_secs(3));
        let comeco = cheio_em - Duration::from_millis(1_500);
        let primeira = chaves.first().copied();
        assert!(
            primeira.is_some_and(|t| comeco + t >= cheio_em - Duration::from_millis(50)),
            "uma chave saiu com o balde em dívida, para ser jogada fora: {chaves:?}"
        );

        // E o limite fica: um teto maior não sobe o degrau de volta.
        let _ = bomba.teto(
            TetoDeVideo::com_caminho(40_000_000)
                .com_caminho_de_quem_hospeda(40_000_000)
                .com_espectadores(1),
            SignalBand::Nominal,
        );
        let mut subiu = None;
        let limite = Instant::now() + Duration::from_secs(1);
        while Instant::now() < limite {
            if let Ok(EventoDaBomba::Fluxo { resolucao, .. }) = eventos.try_recv() {
                subiu = Some(resolucao);
            }
            thread::sleep(Duration::from_millis(10));
        }
        bomba.parar();
        assert_eq!(subiu, None, "o degrau subiu de volta às fotos");
    }

    /// O próximo `Fluxo`, com prazo: `None` quando nenhum abriu.
    fn proximo_fluxo(
        eventos: &mut canal::Receiver<EventoDaBomba>,
        prazo: Duration,
    ) -> Option<(Resolucao, u64)> {
        let limite = Instant::now() + prazo;
        while Instant::now() < limite {
            match eventos.try_recv() {
                Ok(EventoDaBomba::Fluxo {
                    resolucao, geracao, ..
                }) => return Some((resolucao, geracao)),
                Ok(_) => {}
                Err(_) => thread::sleep(Duration::from_millis(5)),
            }
        }
        None
    }

    /// Exige que o próximo `Fluxo` seja `esperado`. Se não for, reprova com
    /// todos os eventos de controle do segundo e meio seguinte: uma reabertura
    /// no mesmo degrau apareceu três vezes sob carga de fora, e não sob
    /// instrumentação, e é esta lista que diz de onde ela vem.
    fn exigir_fluxo(
        eventos: &mut canal::Receiver<EventoDaBomba>,
        esperado: (Resolucao, u64),
        motivo: &str,
    ) {
        let veio = proximo_fluxo(eventos, PACIENCIA);
        if veio == Some(esperado) {
            return;
        }
        let mut depois = Vec::new();
        let fim = Instant::now() + Duration::from_millis(1_500);
        while Instant::now() < fim {
            match eventos.try_recv() {
                Ok(EventoDaBomba::Quadro(_) | EventoDaBomba::Som(_)) => {}
                Ok(outro) => depois.push(format!("{outro:?}")),
                Err(_) => thread::sleep(Duration::from_millis(5)),
            }
        }
        panic!("{motivo}: veio {veio:?}, esperado {esperado:?}; depois: {depois:?}");
    }

    /// **Escolher de novo solta o limite da chave (C1).** A mesma escolha, que
    /// sem limite não faz nada, com o limite em vigor sobe o degrau de volta;
    /// e uma escolha diferente também o solta. Se a chave voltar a não caber,
    /// desce de novo.
    #[test]
    fn escolher_de_novo_solta_o_limite_da_chave() {
        let Some(biblioteca) = biblioteca() else {
            return;
        };
        let fibra = TetoDeVideo::com_caminho(20_000_000)
            .com_caminho_de_quem_hospeda(20_000_000)
            .com_espectadores(1);
        let (bomba, mut eventos) = ligar(
            biblioteca,
            CapturaDeMentira::default(),
            arranjo(fibra, SignalBand::Nominal, Resolucao::P1080),
            || {},
        )
        .expect("criar a thread da tela");
        exigir_fluxo(
            &mut eventos,
            (Resolucao::P1080, 1),
            "o fluxo esperado não abriu",
        );
        let pedido = bomba.pedido_de_chave();
        let longe = || Instant::now() + Duration::from_secs(60);

        pedido.chave_acima_do_balde(1, longe());
        exigir_fluxo(
            &mut eventos,
            (Resolucao::P720, 2),
            "o fluxo esperado não abriu",
        );
        // A mesma escolha de antes (1080p): solta o limite.
        assert!(bomba.escolha(Resolucao::P1080, Cadencia::Q30));
        exigir_fluxo(
            &mut eventos,
            (Resolucao::P1080, 3),
            "a escolha de novo não soltou o limite da chave",
        );

        // Desce de novo, e uma escolha diferente também solta.
        pedido.chave_acima_do_balde(3, longe());
        exigir_fluxo(
            &mut eventos,
            (Resolucao::P720, 4),
            "o fluxo esperado não abriu",
        );
        assert!(bomba.escolha(Resolucao::P540, Cadencia::Q30));
        exigir_fluxo(
            &mut eventos,
            (Resolucao::P540, 5),
            "o fluxo esperado não abriu",
        );
        assert!(bomba.escolha(Resolucao::P1080, Cadencia::Q30));
        exigir_fluxo(
            &mut eventos,
            (Resolucao::P1080, 6),
            "a escolha diferente não soltou o limite da chave",
        );
        bomba.parar();
    }

    /// **A dívida de um fluxo velho não mexe no fluxo novo (C2).** A corrida
    /// é esta: em 1080p a pessoa escolhe 720p, e logo atrás chega a ordem da
    /// chave de 1080p. Antes, ela descia o degrau novo (720p → 540p) e o
    /// prendia até o fim da transmissão.
    #[test]
    fn a_divida_de_um_fluxo_velho_nao_desce_o_degrau_novo() {
        let Some(biblioteca) = biblioteca() else {
            return;
        };
        let fibra = TetoDeVideo::com_caminho(20_000_000)
            .com_caminho_de_quem_hospeda(20_000_000)
            .com_espectadores(1);
        let (bomba, mut eventos) = ligar(
            biblioteca,
            CapturaDeUmQuadro::default(),
            arranjo(fibra, SignalBand::Nominal, Resolucao::P1080),
            || {},
        )
        .expect("criar a thread da tela");
        exigir_fluxo(
            &mut eventos,
            (Resolucao::P1080, 1),
            "o fluxo esperado não abriu",
        );
        let pedido = bomba.pedido_de_chave();

        assert!(bomba.escolha(Resolucao::P720, Cadencia::Q30));
        pedido.chave_acima_do_balde(1, Instant::now() + Duration::from_secs(60));
        exigir_fluxo(
            &mut eventos,
            (Resolucao::P720, 2),
            "o fluxo esperado não abriu",
        );
        esperar_a_chave_de_abertura(&mut eventos, 2);
        assert_eq!(
            proximo_fluxo(&mut eventos, Duration::from_millis(800)),
            None,
            "a dívida do fluxo de 1080p desceu o degrau de 720p"
        );
        // E não segura as chaves do fluxo novo.
        thread::sleep(ENTRE_CHAVES);
        while eventos.try_recv().is_ok() {}
        let chaves = chaves_com_pedidos_sem_parar(&bomba, &mut eventos, JANELA_DOS_PEDIDOS);
        bomba.parar();
        assert!(
            !chaves.is_empty(),
            "a dívida do fluxo velho segurou as chaves do novo: {chaves:?}"
        );
    }

    /// **Trocar de degrau pelo teto solta a espera da dívida (C3a).** No piso a
    /// ordem só segura as chaves; se o teto então sobe o degrau, o fluxo novo
    /// tem balde novo e cheio, e a espera do velho não vale mais.
    #[test]
    fn trocar_de_degrau_pelo_teto_solta_a_espera_da_divida() {
        let Some(biblioteca) = biblioteca() else {
            return;
        };
        // 12 Mbps para doze pessoas: 1 Mbps, que só compra 540p.
        let fibra = TetoDeVideo::com_caminho(20_000_000).com_caminho_de_quem_hospeda(20_000_000);
        let (bomba, mut eventos) = ligar(
            biblioteca,
            CapturaDeUmQuadro::default(),
            arranjo(
                fibra.com_espectadores(12),
                SignalBand::Nominal,
                Resolucao::P1080,
            ),
            || {},
        )
        .expect("criar a thread da tela");
        exigir_fluxo(
            &mut eventos,
            (Resolucao::P540, 1),
            "o fluxo esperado não abriu",
        );
        bomba
            .pedido_de_chave()
            .chave_acima_do_balde(1, Instant::now() + Duration::from_secs(60));
        // Sai gente: o teto volta a comprar 1080p, e `trocar_de_degrau` abre o
        // fluxo novo.
        assert!(bomba.teto(fibra.com_espectadores(1), SignalBand::Nominal));
        exigir_fluxo(
            &mut eventos,
            (Resolucao::P1080, 2),
            "o fluxo esperado não abriu",
        );
        esperar_a_chave_de_abertura(&mut eventos, 2);
        thread::sleep(ENTRE_CHAVES);
        while eventos.try_recv().is_ok() {}
        let chaves = chaves_com_pedidos_sem_parar(&bomba, &mut eventos, JANELA_DOS_PEDIDOS);
        bomba.parar();
        assert!(
            !chaves.is_empty(),
            "o degrau novo herdou a espera de 60 s da dívida do velho: {chaves:?}"
        );
    }

    /// Quem escoa leva à bomba a chave que saiu com dívida, e só ela: cada
    /// rodada abre um fluxo novo, com o balde cheio.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_chave_com_divida_vira_ordem_para_a_bomba() {
        let (saida, _entrada) = par_paciente().await;
        let mut por_rodada = Vec::new();
        for tamanho in [500, 3_000] {
            let (manda, mut eventos) = canal::channel(32);
            let (manda_ordem, recebe_ordem) = mpsc::channel();
            let pedido = PedidoDeChave(manda_ordem, CodificadorEmUso::default());
            // 8 kbps: 1 000 bytes de balde.
            manda
                .send(EventoDaBomba::Fluxo {
                    geracao: 1,
                    resolucao: Resolucao::P540,
                    medidas: (960, 540),
                    teto_bps: 8_000,
                })
                .await
                .unwrap();
            manda
                .send(EventoDaBomba::Quadro(QuadroParaOFio {
                    geracao: 1,
                    sequencia: 1,
                    chave: true,
                    bytes: vec![0x65; tamanho],
                }))
                .await
                .unwrap();
            for _ in 0..crate::tela::FATIAS_DO_QUADRO_CHAVE {
                manda.send(EventoDaBomba::Escoar).await.unwrap();
            }
            manda.send(EventoDaBomba::Fim(None)).await.unwrap();
            let antes = Instant::now();
            escoar_com_espelho(
                &saida,
                None,
                ScreenId(45),
                ScreenSource::Window,
                &mut eventos,
                |_| {},
                Some(&pedido),
                None,
            )
            .await
            .unwrap();
            let dividas: Vec<Duration> = recebe_ordem
                .try_iter()
                .filter_map(|ordem| match ordem {
                    // A geração da chave vai junto (C2): o quadro era do fluxo 1.
                    Ordem::ChaveAcimaDoBalde {
                        geracao: 1,
                        cheio_em,
                    } => Some(cheio_em.saturating_duration_since(antes)),
                    _ => None,
                })
                .collect();
            por_rodada.push(dividas);
        }
        assert_eq!(
            por_rodada.first().map(Vec::len),
            Some(0),
            "a chave que coube no balde virou dívida: {por_rodada:?}"
        );
        // 3 005 bytes num balde de 1 000 que repõe 1 000 por segundo: cheio de
        // novo cerca de 3 s depois.
        let segunda = por_rodada.get(1).cloned().unwrap_or_default();
        assert_eq!(
            segunda.len(),
            1,
            "a chave acima do balde não virou ordem: {por_rodada:?}"
        );
        assert!(
            segunda.iter().all(|d| *d >= Duration::from_millis(2_500)),
            "{segunda:?}"
        );
    }

    /// **A chave por tempo** sai com a janela parada e sem pedido nenhum, para
    /// o pedido que se perdeu no caminho.
    #[test]
    fn com_a_janela_parada_sai_uma_chave_por_tempo() {
        let Some(biblioteca) = biblioteca() else {
            return;
        };
        let (bomba, mut eventos) = ligar(
            biblioteca,
            CapturaDeUmQuadro::default(),
            arranjo(
                TetoDeVideo::com_caminho(8_000_000).com_caminho_de_quem_hospeda(8_000_000),
                SignalBand::Nominal,
                Resolucao::P540,
            ),
            || {},
        )
        .expect("criar a thread da tela");
        let primeiro = proximo_quadro(&mut eventos, PACIENCIA).expect("o quadro da janela");
        let saiu = Instant::now();
        let seguinte = proximo_quadro(&mut eventos, CHAVE_POR_TEMPO + Duration::from_secs(2))
            .map(|quadro| (quadro, saiu.elapsed()));
        // E uma só: a chave que saiu zera o relógio, e não vira rajada.
        let rajada = proximo_quadro(&mut eventos, Duration::from_secs(1));
        bomba.parar();
        assert!(rajada.is_none(), "a chave por tempo virou rajada");
        assert!(primeiro.chave);
        let (seguinte, quando) = seguinte.expect("nenhuma chave por tempo com a janela parada");
        assert!(seguinte.chave);
        assert!(
            quando >= CHAVE_POR_TEMPO - Duration::from_millis(100),
            "a chave por tempo saiu cedo demais: {quando:?}"
        );
    }

    #[test]
    fn a_chave_so_e_liberada_um_segundo_depois_e_sem_divida() {
        let t = Instant::now();
        assert!(!chave_liberada(t, None, t));
        assert!(!chave_liberada(
            t,
            None,
            t + ENTRE_CHAVES - Duration::from_millis(1)
        ));
        assert!(chave_liberada(t, None, t + ENTRE_CHAVES));
        let divida = t + Duration::from_secs(3);
        assert!(!chave_liberada(t, Some(divida), t + Duration::from_secs(2)));
        assert!(chave_liberada(t, Some(divida), divida));
        assert_eq!(degrau_abaixo(Resolucao::P1080), Some(Resolucao::P720));
        assert_eq!(degrau_abaixo(Resolucao::P540), None);
        assert_eq!(
            menor_degrau(Resolucao::P1080, Resolucao::P540),
            Resolucao::P540
        );
    }

    #[test]
    fn a_chave_vence_no_intervalo_e_nao_antes() {
        let t = Instant::now();
        assert!(!chave_vencida(t, t));
        assert!(!chave_vencida(
            t,
            t + CHAVE_POR_TEMPO - Duration::from_millis(1)
        ));
        assert!(chave_vencida(t, t + CHAVE_POR_TEMPO));
        // Relógio que anda para trás não vence nada.
        assert!(!chave_vencida(t + Duration::from_secs(60), t));
    }

    /// **Toda chave que sai leva SPS e PPS**, mesmo quando o codificador só os
    /// pôs na primeira. É o caminho de hardware simulado: o MFT do Windows pode
    /// mandar os cabeçalhos uma vez só, e quem entra depois recebia chave atrás
    /// de chave que o visor não arma («um frame só», ou preto).
    #[tokio::test(flavor = "multi_thread")]
    async fn a_chave_sem_cabecalhos_sai_com_os_do_fluxo() {
        let (saida, _entrada) = par_paciente().await;
        let (manda, mut eventos) = canal::channel(32);
        let nal = |corpo: &[u8]| [&[0_u8, 0, 0, 1][..], corpo].concat();
        let sps = [0x67, 0x42, 0xc0, 0x1f, 0xda, 0x01];
        let pps = [0x68, 0xce, 0x3c, 0x80];
        let primeira = [nal(&sps), nal(&pps), nal(&[0x65, 0x88, 0x84, 1])].concat();
        let delta = nal(&[0x41, 0x9a, 0x02, 2]);
        let segunda = nal(&[0x65, 0x88, 0x84, 3]);
        let fluxo = |geracao| EventoDaBomba::Fluxo {
            geracao,
            resolucao: Resolucao::P540,
            medidas: (960, 540),
            teto_bps: 8_000_000,
        };
        let quadros = [
            (1, true, &primeira),
            (2, false, &delta),
            (3, true, &segunda),
        ];
        manda.send(fluxo(1)).await.unwrap();
        for (sequencia, chave, bytes) in quadros {
            manda
                .send(EventoDaBomba::Quadro(QuadroParaOFio {
                    geracao: 1,
                    sequencia,
                    chave,
                    bytes: bytes.clone(),
                }))
                .await
                .unwrap();
            for _ in 0..crate::tela::FATIAS_DO_QUADRO_CHAVE {
                manda.send(EventoDaBomba::Escoar).await.unwrap();
            }
        }
        // Um fluxo novo é um codificador novo: o que estava guardado não vale.
        manda.send(fluxo(2)).await.unwrap();
        manda
            .send(EventoDaBomba::Quadro(QuadroParaOFio {
                geracao: 2,
                sequencia: 4,
                chave: true,
                bytes: segunda.clone(),
            }))
            .await
            .unwrap();
        manda.send(EventoDaBomba::Fim(None)).await.unwrap();
        let mut vistos = Vec::new();
        escoar_com_espelho(
            &saida,
            None,
            ScreenId(44),
            ScreenSource::Window,
            &mut eventos,
            |evento| {
                if let EspelhoDaTela::Quadro { chave, bytes } = evento {
                    vistos.push((chave, super::cabecalhos::tipos(bytes)));
                }
            },
            None,
            None,
        )
        .await
        .unwrap();
        assert_eq!(
            vistos,
            vec![
                (true, vec![7, 8, 5]),
                (false, vec![1]),
                (true, vec![7, 8, 5]),
                (true, vec![5]),
            ],
            "uma chave saiu sem o SPS e o PPS que o fluxo já tinha mostrado"
        );
    }

    /// O mesmo contrato com o **OpenH264 de verdade**, pela bomba: toda chave —
    /// a primeira e as pedidas no meio — sai com SPS e PPS.
    #[test]
    fn toda_chave_do_openh264_sai_com_sps_e_pps() {
        let Some(biblioteca) = biblioteca() else {
            return;
        };
        let (bomba, mut eventos) = ligar(
            biblioteca,
            CapturaDeMentira::default(),
            arranjo(
                TetoDeVideo::com_caminho(8_000_000).com_caminho_de_quem_hospeda(8_000_000),
                SignalBand::Nominal,
                Resolucao::P540,
            ),
            || {},
        )
        .expect("criar a thread da tela");
        let mut cabecalhos = super::cabecalhos::CabecalhosDaChave::default();
        let mut chaves = Vec::new();
        let mut quadros = 0;
        while chaves.len() < 4 && quadros < 240 {
            match esperar(&mut eventos) {
                Some(EventoDaBomba::Quadro(quadro)) => {
                    quadros += 1;
                    if quadros % 10 == 0 {
                        bomba.chave();
                    }
                    if quadro.chave {
                        let cru = super::cabecalhos::tipos(&quadro.bytes);
                        let saiu =
                            super::cabecalhos::tipos(&cabecalhos.completar(&quadro.bytes, true));
                        chaves.push((cru, saiu));
                    }
                }
                Some(_) => {}
                None => break,
            }
        }
        bomba.parar();
        assert!(
            chaves.len() >= 3,
            "o OpenH264 não atendeu os pedidos: {chaves:?}"
        );
        for (cru, saiu) in &chaves {
            for tipos in [cru, saiu] {
                assert!(
                    tipos.contains(&7) && tipos.contains(&8) && tipos.contains(&5),
                    "uma chave do OpenH264 sem SPS, PPS ou IDR: {chaves:?}"
                );
            }
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn confirmacao_local_preserva_referencias_durante_chave_em_fatias() {
        let Some(biblioteca) = biblioteca() else {
            return;
        };
        let mut decoder = seele_video::codec::Decodificador::novo(&biblioteca).unwrap();
        let (saida, entrada) = par_paciente().await;
        let barreira = Arc::new(std::sync::Barrier::new(2));
        let outra = Arc::clone(&barreira);
        let (bomba, mut eventos) = ligar(
            biblioteca,
            CapturaDeMentira::default(),
            arranjo(
                TetoDeVideo::com_caminho(20_000_000).com_caminho_de_quem_hospeda(20_000_000),
                SignalBand::Nominal,
                Resolucao::P720,
            ),
            move || {
                outra.wait();
            },
        )
        .unwrap();
        let pedido = bomba.pedido_de_chave();
        pedido.ativar_confirmacao();
        barreira.wait();
        let escoando = tokio::spawn(async move {
            escoar_com_espelho(
                &saida,
                None,
                ScreenId(42),
                ScreenSource::Monitor,
                &mut eventos,
                |_| {},
                Some(&pedido),
                None,
            )
            .await
        });
        let mut recepcao = aceitar_com_paciencia(&entrada, || escoando.is_finished()).await;
        let mut decodificados = 0;
        for _ in 0..12 {
            // A paciência de 60 s, e não 5 s: sob carga o fluxo fica lento sem
            // travar (até 7,6 s por quadro, medido com 8 processos), e o que
            // este teste prende são as referências, não o tempo.
            let quadro = tokio::time::timeout(PACIENCIA, recepcao.proximo_quadro())
                .await
                .expect("o quadro não chegou nem em 60 s: o fluxo travou")
                .unwrap()
                .unwrap();
            if decoder.decodificar(&quadro.bytes).unwrap().is_some() {
                decodificados += 1;
            }
        }
        bomba.parar();
        let contagem = escoando.await.unwrap().unwrap();
        assert_eq!(
            contagem.descartados, 0,
            "não descarte referências H.264: {contagem:?}"
        );
        assert!(decodificados >= 10, "{decodificados} quadros decodificados");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_captura_vertical_atravessa_o_fluxo_com_dimensoes_reais() {
        let Some(biblioteca) = biblioteca() else {
            return;
        };
        struct CapturaVertical;
        impl Captura for CapturaVertical {
            type Fonte = FonteDeMentira;
            fn tamanho_da_fonte(&self) -> (usize, usize) {
                (1080, 1920)
            }
            fn iniciar(
                &mut self,
                resolucao: Resolucao,
                cadencia: Cadencia,
            ) -> Result<Self::Fonte, CapturaRecusou> {
                Captura::iniciar_com_medidas(self, resolucao, cadencia, (720, 1280))
            }
            fn iniciar_com_medidas(
                &mut self,
                _: Resolucao,
                _: Cadencia,
                medidas: (usize, usize),
            ) -> Result<Self::Fonte, CapturaRecusou> {
                assert_eq!(medidas, (720, 1280));
                Ok(FonteDeMentira {
                    largura: medidas.0,
                    altura: medidas.1,
                    passo: AtomicUsize::new(0),
                })
            }
        }
        let (saida, entrada) = par_paciente().await;
        let captura = crate::video::CapturaEmCaixa::nova(CapturaVertical);
        let (bomba, mut eventos) = ligar(
            biblioteca,
            captura,
            arranjo(
                TetoDeVideo::com_caminho(20_000_000).com_caminho_de_quem_hospeda(20_000_000),
                SignalBand::Nominal,
                Resolucao::P720,
            ),
            || {},
        )
        .expect("bomba vertical");
        let escoando = tokio::spawn(async move {
            escoar(&saida, ScreenId(7), ScreenSource::Monitor, &mut eventos).await
        });
        let mut recepcao = aceitar_com_paciencia(&entrada, || escoando.is_finished()).await;
        assert_eq!(
            (recepcao.cabecalho().width, recepcao.cabecalho().height),
            (720, 1280)
        );
        let quadro = recepcao
            .proximo_quadro()
            .await
            .expect("ler quadro")
            .expect("primeiro quadro");
        assert!(quadro.chave());
        bomba.parar();
        escoando.await.expect("tarefa").expect("fluxo");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_bomba_atravessa_a_conexao_e_o_outro_lado_le_o_que_saiu() {
        let Some(biblioteca) = biblioteca() else {
            return;
        };
        let (saida, entrada) = par_paciente().await;

        let captura = CapturaDeMentira::default();
        // Quem escolheu 1080p num cano de 2 Mbps recebe 720p, e é o caso para o
        // qual a regra «a tela não promete a escolha» existe.
        let (bomba, mut eventos) = ligar(
            biblioteca,
            captura,
            arranjo(
                // **As duas pernas**, e não só a desta máquina: a de quem
                // hospeda parte de `CAMINHO_DA_PROVA_BPS` enquanto o
                // `HostUplink` não chega, e o `min` do §5.1 manda nela. Subir
                // uma só deixa o teto preso em 1,2 Mbps.
                TetoDeVideo::com_caminho(8_000_000).com_caminho_de_quem_hospeda(8_000_000),
                SignalBand::Nominal,
                Resolucao::P1080,
            ),
            || {},
        )
        .expect("criar a thread da tela");

        let escoando = tokio::spawn(async move {
            escoar(
                &saida,
                ScreenId(0x00C0_FFEE),
                ScreenSource::Monitor,
                &mut eventos,
            )
            .await
        });

        let mut recepcao = aceitar_com_paciencia(&entrada, || escoando.is_finished()).await;
        assert_eq!(recepcao.cabecalho().width, 1280);
        assert_eq!(recepcao.cabecalho().height, 720);
        assert_eq!(recepcao.cabecalho().screen, ScreenId(0x00C0_FFEE));

        let primeiro = recepcao
            .proximo_quadro()
            .await
            .expect("ler o primeiro quadro")
            .expect("o fluxo não podia ter acabado");
        assert!(primeiro.chave(), "o primeiro quadro de um fluxo é chave");
        assert!(!primeiro.bytes.is_empty());

        // Bloqueia a thread do teste por no máximo um intervalo de quadro; a
        // bateria roda em runtime de várias threads justamente por isto.
        bomba.parar();
        let contagem = escoando
            .await
            .expect("a tarefa de escoar")
            .expect("escoar até o fim");
        assert_eq!(contagem.fluxos, 1);
        assert!(contagem.enviados >= 1, "nenhum quadro chegou ao fio");
        assert!(contagem.bytes > 0);
    }

    /// A transmissão codifica o som com o perfil de som de tela, e não com o
    /// de voz; e «sem áudio» é codificador nenhum, não um que não é usado.
    #[test]
    fn o_som_da_transmissao_usa_o_perfil_de_som_de_tela() {
        let com = codificador_do_som(true).expect("o Opus abre nesta máquina");
        assert_eq!(
            com.bitrate_bps(),
            seele_audio::codec::BITRATE_DO_SOM_DE_TELA_BPS,
            "o som da transmissão voltou para o codificador de voz"
        );
        assert!(codificador_do_som(false).is_none());
    }
}
