//! Captura no macOS, pela ScreenCaptureKit.
//!
//! O §1 da spec escolheu a ScreenCaptureKit porque desde a depreciação do
//! `CGDisplayStream` ela é a única porta. Este arquivo é o passo 2 da ordem de
//! construção (§7): captura sozinha, imprimindo tamanho e cadência, na
//! plataforma de quem desenvolve — e é o passo que descobre se o §4 está certo
//! sobre o TCC.
//!
//! # O que sai daqui, e em que formato
//!
//! [`QuadroI420`], porque é o único formato que o OpenH264 aceita. Pedimos à
//! ScreenCaptureKit o formato `420v` — YCbCr 4:2:0 bi-planar, **intervalo de
//! TV** — e não BGRA, por dois motivos que se somam:
//!
//! 1. converter BGRA em I420 é uma matriz de cores por pixel, em ponto
//!    flutuante ou em tabela; converter `420v` em I420 é **desentrelaçar** o
//!    plano de croma, que é uma cópia de bytes. O compositor já fez a conta
//!    cara, na GPU, de graça;
//! 2. `420v` é intervalo de TV (16–235), que é o mesmo intervalo de
//!    [`QuadroI420::preto`] — «16 e 128 são o preto do intervalo de TV, que é o
//!    que um quadro de captura usa». Pedir `420f` traria intervalo cheio e o
//!    preto do codec deixaria de ser o preto da captura.
//!
//! **Isto não estava medido, e continua não estando.** `spikes/tela-no-codec`
//! diz na cara que a textura dele é real mas o movimento é sintetizado, e que a
//! conversão de espaço de cor e a cópia de `IOSurface` «somam ao do encoder».
//! Escolher `420v` reduz essa soma ao mínimo possível; não a mede.
//!
//! # A regra do §1, e como ela está escrita aqui
//!
//! **A captura descarta, nunca enfileira.** [`Vaga`] tem **uma** posição: o
//! quadro que chega substitui o que estava lá, e o que estava lá é contado como
//! descartado. Não há `Vec`, não há canal com fila, não há como crescer.
//!
//! # O que este arquivo **não** faz
//!
//! **Não desenha lista de escolha.** [`fontes`] devolve o que a
//! `SCShareableContent` enxerga, com rótulo e tamanho, e quem escolhe é a
//! casca. No macOS somos nós que desenhamos a lista (§4), ao contrário do
//! Linux — mas quem a desenha é a interface, não a biblioteca.
//!
//! **Não pede permissão sozinho.** [`permissao`] só olha e [`pedir_permissao`]
//! só pede; nada aqui pede por conta própria no meio de uma captura. O §4 é
//! explícito: conferir **antes de oferecer o botão**, em vez de descobrir pelo
//! fracasso.
//!
//! # O TCC, e o defeito que é diferente do microfone
//!
//! O `Info.plist` precisa ganhar `NSScreenCaptureUsageDescription`, com a mesma
//! forma e o mesmo motivo do `NSMicrophoneUsageDescription` que já está lá — e
//! o texto é para quem lê o alerta, não para o revisor de loja.
//!
//! **O `Entitlements.plist` não ganha nada.** Não existe direito de *hardened
//! runtime* para gravação de tela: não há `com.apple.security.screen-capture`
//! nem equivalente, e a ScreenCaptureKit é guardada **só** pelo TCC. O
//! comentário daquele arquivo convida a acrescentar um direito «por simetria»
//! com o do microfone; uma chave inventada não abre nada e suja um arquivo que
//! hoje diz exatamente uma coisa verdadeira (§4).
//!
//! E o defeito é outro: sem a chave do microfone o macOS nega **sem
//! perguntar**; com a tela o TCC guarda a concessão contra a **identidade
//! assinada**, e um app não assinado que muda de binário a perde a cada build.
//! O sintoma é o pior possível — funcionou ontem, hoje não, e nada mudou no
//! código.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use core_graphics::access::ScreenCaptureAccess;
use screencapturekit::cm::{CMSampleBufferExt, CMSampleBufferSCExt, CMTime, SCFrameStatus};
use screencapturekit::cv::CVPixelBuffer;
use screencapturekit::prelude::{
    PixelFormat, SCContentFilter, SCDisplay, SCShareableContent, SCStream, SCStreamConfiguration,
    SCStreamOutputTrait, SCStreamOutputType, SCWindow,
};
use screencapturekit::stream::delegate_trait::SCStreamDelegateTrait;

use super::fim::SinalDeFim;

use crate::codec::{Cadencia, QuadroI420, Resolucao};

/// **Uma foto parada de uma fonte**, em RGBA, já do tamanho pedido: a prévia
/// da caixa de compartilhar.
///
/// Pela foto do sistema (`SCScreenshotManager`, macOS 14 em diante), e não por
/// uma captura: uma janela que não muda não entrega quadro a uma captura, e a
/// prévia dela nunca chegaria (medido em 11/11/2026: WhatsApp, Docker e um
/// navegador parados ficaram sem quadro em 1,2 s cada).
///
/// # Errors
///
/// O que o sistema disse: sem permissão, um macOS que não tem a foto, ou uma
/// fonte que sumiu. Quem chama cai para a captura.
pub fn foto(
    fonte: &Fonte,
    largura: usize,
    altura: usize,
) -> Result<(usize, usize, Vec<u8>), String> {
    use screencapturekit::screenshot_manager::{CGImageExt, SCScreenshotManager};

    if !permissao().concedida() {
        return Err(ErroDeCaptura::SemPermissaoDeTela.to_string());
    }
    let filtro = match fonte {
        Fonte::Monitor { alvo, .. } => SCContentFilter::create()
            .with_display(alvo)
            .with_excluding_windows(&[])
            .build(),
        Fonte::Janela { alvo, .. } => SCContentFilter::create().with_window(alvo).build(),
    };
    let config = SCStreamConfiguration::new()
        .with_width(u32::try_from(largura.max(1)).unwrap_or(u32::MAX))
        .with_height(u32::try_from(altura.max(1)).unwrap_or(u32::MAX));
    let imagem =
        SCScreenshotManager::capture_image(&filtro, &config).map_err(|erro| erro.to_string())?;
    let rgba = imagem.rgba_data().map_err(|erro| erro.to_string())?;
    Ok((imagem.width(), imagem.height(), rgba))
}

use crate::erro::ErroDeVideo;

/// Por que a tela não foi capturada, sempre com um nome.
///
/// **Vive aqui e não em [`crate::erro`] por uma razão de tarefa, não de
/// desenho:** quem escreveu este arquivo não podia mexer naquele. Estes motivos
/// pertencem a `ErroDeVideo`, junto com os do módulo do Cisco, pelo mesmo
/// argumento que aquele arquivo já faz — *«todos os motivos de erro são
/// enumerados»* —, e a mudança é uma mudança de casa, não de conteúdo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroDeCaptura {
    /// O TCC não concedeu gravação de tela a este processo.
    ///
    /// **Não é falha de código, e quase nunca é falha de quem usa.** Num app
    /// não assinado a concessão é guardada contra a identidade do binário, e
    /// ela some sozinha a cada build (§4). Quem recebe isto oferece
    /// [`pedir_permissao`] e, se já tinha pedido, manda para Ajustes — o alerta
    /// do sistema só aparece **uma vez** por identidade.
    SemPermissaoDeTela,

    /// Não há nada para capturar: nenhum monitor e nenhuma janela.
    ///
    /// Acontece numa sessão sem tela — SSH, um agente de CI. É estado, não
    /// erro: o botão de compartilhar não deve estar lá.
    NadaParaCapturar,

    /// A ScreenCaptureKit recusou.
    ///
    /// A mensagem crua vai junto porque ela nomeia o domínio e o código do
    /// erro: serve a quem depura e não diz nada a quem usa.
    SistemaRecusou {
        /// O que se estava tentando fazer, em português.
        operacao: &'static str,
        /// O que a biblioteca disse.
        detalhe: String,
    },

    /// Chegou um quadro que não dá para ler.
    ///
    /// Formato de pixel inesperado, plano faltando, linha mais curta que a
    /// largura anunciada. Vale ter nome próprio porque a alternativa — entregar
    /// meio quadro — é a que produz imagem verde e ninguém sabe de onde veio.
    QuadroIlegivel {
        /// O que estava errado, em português.
        motivo: &'static str,
    },

    /// Os planos convertidos não formam um I420 do tamanho pedido.
    ///
    /// Envelopa [`ErroDeVideo::PlanosInconsistentes`], que é quem de fato
    /// confere — a conferência mora num lugar só, e é a do codec.
    PlanosRecusados(ErroDeVideo),
}

impl std::fmt::Display for ErroDeCaptura {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SemPermissaoDeTela => {
                write!(f, "o macOS não concedeu gravação de tela a este programa")
            }
            Self::NadaParaCapturar => write!(f, "não há monitor nem janela para capturar"),
            Self::SistemaRecusou { operacao, detalhe } => {
                write!(f, "a ScreenCaptureKit recusou {operacao}: {detalhe}")
            }
            Self::QuadroIlegivel { motivo } => write!(f, "quadro ilegível: {motivo}"),
            Self::PlanosRecusados(erro) => write!(f, "{erro}"),
        }
    }
}

impl std::error::Error for ErroDeCaptura {}

/// O que o TCC respondeu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Permissao {
    /// Dá para capturar agora.
    Concedida,
    /// Não dá. Ou nunca se pediu, ou a concessão foi perdida.
    Ausente,
}

impl Permissao {
    /// Se dá para capturar.
    #[must_use]
    pub const fn concedida(self) -> bool {
        matches!(self, Self::Concedida)
    }
}

/// Olha se o TCC já concedeu, **sem** abrir alerta nenhum.
///
/// `CGPreflightScreenCaptureAccess`, que é o que o §4 manda chamar antes de
/// oferecer o botão. Chamar isto é barato e não tem efeito colateral: dá para
/// chamar toda vez que a tela de compartilhar abre, e é o que se deve fazer,
/// porque a concessão de um app não assinado morre a cada build.
#[must_use]
pub fn permissao() -> Permissao {
    if ScreenCaptureAccess.preflight() {
        Permissao::Concedida
    } else {
        Permissao::Ausente
    }
}

/// Pede ao TCC, abrindo o alerta do sistema se ele ainda não foi mostrado.
///
/// `CGRequestScreenCaptureAccess`. **O alerta aparece uma vez só** por
/// identidade assinada: da segunda em diante esta função devolve o mesmo que
/// [`permissao`] sem mostrar nada, e o único caminho de volta é Ajustes. Por
/// isso ela não deve ser chamada em laço nem «para conferir» — para conferir
/// existe [`permissao`].
#[must_use]
pub fn pedir_permissao() -> Permissao {
    if ScreenCaptureAccess.request() {
        Permissao::Concedida
    } else {
        Permissao::Ausente
    }
}

/// Uma coisa que dá para transmitir: um monitor ou uma janela.
///
/// «Um app ou um monitor» é a mesma escolha para nós e duas coisas diferentes
/// para o sistema (§4). No macOS quem desenha a lista somos nós, com a
/// `SCShareableContent` — ao contrário do Linux, onde só o compositor enxerga.
pub enum Fonte {
    /// Um monitor inteiro.
    Monitor {
        /// O que a `CGDirectDisplayID` chama de identificador. Sobrevive a um
        /// desligar e ligar do mesmo monitor; **não** sobrevive a trocar de
        /// monitor.
        id: u32,
        /// Largura em pixels.
        largura: u32,
        /// Altura em pixels.
        altura: u32,
        /// O objeto da ScreenCaptureKit, que é o que o filtro precisa.
        alvo: SCDisplay,
    },
    /// Uma janela isolada.
    Janela {
        /// O identificador de janela do sistema.
        id: u32,
        /// O título, quando há um. Uma janela sem título é comum e não é
        /// defeito — é a interface que resolve o que mostrar no lugar.
        titulo: Option<String>,
        /// O nome do aplicativo dono, quando há.
        aplicativo: Option<String>,
        /// O objeto da ScreenCaptureKit.
        alvo: SCWindow,
    },
}

impl Fonte {
    /// Tamanho usado para preservar a proporção na abertura do fluxo.
    #[must_use]
    pub fn tamanho(&self) -> (usize, usize) {
        match self {
            Self::Monitor {
                largura, altura, ..
            } => (*largura as usize, *altura as usize),
            Self::Janela { alvo, .. } => {
                let frame = alvo.frame();
                (
                    frame.size.width.max(0.0) as usize,
                    frame.size.height.max(0.0) as usize,
                )
            }
        }
    }

    /// Um rótulo para a interface mostrar.
    ///
    /// Montado aqui e não na casca porque a regra de montagem é do sistema — o
    /// título pode faltar, o aplicativo pode faltar, e os dois faltando é uma
    /// janela real que a lista ainda precisa nomear.
    #[must_use]
    pub fn rotulo(&self) -> String {
        match self {
            Self::Monitor {
                id,
                largura,
                altura,
                ..
            } => format!("Monitor {id} ({largura}×{altura})"),
            Self::Janela {
                id,
                titulo,
                aplicativo,
                ..
            } => match (aplicativo.as_deref(), titulo.as_deref()) {
                (Some(app), Some(t)) => format!("{app} — {t}"),
                (Some(app), None) => app.to_owned(),
                (None, Some(t)) => t.to_owned(),
                (None, None) => format!("Janela {id}"),
            },
        }
    }
}

impl std::fmt::Debug for Fonte {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // `SCDisplay` e `SCWindow` são ponteiros opacos sem `Debug`, e o
        // ponteiro não diz nada a ninguém. **O título fica de fora:** é dado da
        // pessoa (o nome de um documento, de uma conversa), e um `?fonte` num
        // registro o gravaria (parecer de 21/12). Só o tipo e o número.
        match self {
            Self::Monitor {
                id,
                largura,
                altura,
                ..
            } => write!(f, "Fonte(Monitor {id} ({largura}×{altura}))"),
            Self::Janela { id, .. } => write!(f, "Fonte(Janela {id})"),
        }
    }
}

/// O que a `SCShareableContent` enxerga desta máquina.
///
/// # Errors
///
/// [`ErroDeCaptura::SemPermissaoDeTela`] quando o TCC não concedeu — e a
/// conferência é feita **antes** de chamar o sistema, porque sem permissão a
/// `SCShareableContent` devolve uma lista vazia ou um erro de domínio, e
/// nenhum dos dois diz que o problema é permissão.
///
/// [`ErroDeCaptura::NadaParaCapturar`] numa sessão sem tela, que é estado
/// normal e não falha.
pub fn fontes() -> Result<Vec<Fonte>, ErroDeCaptura> {
    if !permissao().concedida() {
        return Err(ErroDeCaptura::SemPermissaoDeTela);
    }

    let conteudo = SCShareableContent::create()
        // Janelas de área de trabalho e janelas escondidas não são coisas que
        // alguém escolhe transmitir; oferecê-las é uma lista de cento e tantas
        // entradas onde a pessoa procura a dela.
        .with_exclude_desktop_windows(true)
        .with_on_screen_windows_only(true)
        .get()
        .map_err(|erro| ErroDeCaptura::SistemaRecusou {
            operacao: "listar o que dá para compartilhar",
            detalhe: erro.to_string(),
        })?;

    let mut lista: Vec<Fonte> = conteudo
        .displays()
        .into_iter()
        .map(|monitor| Fonte::Monitor {
            id: monitor.display_id(),
            largura: monitor.width(),
            altura: monitor.height(),
            alvo: monitor,
        })
        .collect();

    lista.extend(conteudo.windows().into_iter().map(|janela| {
        Fonte::Janela {
            id: janela.window_id(),
            titulo: janela.title().filter(|t| !t.is_empty()),
            aplicativo: janela
                .owning_application()
                .map(|app| app.application_name())
                .filter(|n| !n.is_empty()),
            alvo: janela,
        }
    }));

    if lista.is_empty() {
        return Err(ErroDeCaptura::NadaParaCapturar);
    }
    Ok(lista)
}

/// Um quadro que saiu da tela, com o instante em que saiu.
///
/// O instante vai junto porque é o único jeito de medir a **idade** do quadro
/// que o codificador pegou, que é a grandeza que `spikes/tela-no-codec` usou
/// para decidir entre enfileirar e descartar: enfileirando ela cresce sem
/// limite (1,9 s em oito segundos de corrida), descartando ela fica em 3 ms.
#[derive(Debug, Clone)]
pub struct QuadroDaTela {
    /// Os pixels, prontos para o codificador.
    pub quadro: QuadroI420,
    /// Quando a ScreenCaptureKit entregou este quadro.
    pub capturado_em: Instant,
}

/// **Uma** posição. É aqui que a regra do §1 está escrita.
///
/// Não é uma fila com teto um: é uma posição. Um quadro que chega e encontra a
/// posição ocupada **substitui** o que estava lá, e o antigo é contado. A
/// diferença importa porque uma fila com teto um ainda teria a pergunta «e
/// quando encher?»; uma posição não tem essa pergunta.
///
/// A [`Vaga`] é a fronteira entre a thread da ScreenCaptureKit, que escreve, e
/// a thread do codificador, que lê — e o §2 manda que sejam threads diferentes,
/// com o codificador **nunca** perto do caminho do áudio.
#[derive(Debug, Default)]
pub struct Vaga {
    posicao: Mutex<Option<QuadroDaTela>>,
    escritos: AtomicU64,
    descartados: AtomicU64,
    sem_conteudo: AtomicU64,
    ilegiveis: AtomicU64,
}

/// A fila do som que a tela está tocando.
///
/// **Uma fila e não uma vaga**, ao contrário da imagem. Um quadro velho de
/// vídeo é lixo — quem chega tarde quer o de agora, e é por isso que a [`Vaga`]
/// substitui em vez de acumular. Som é o contrário: uma amostra pulada é um
/// estalo, e ninguém prefere o silêncio de agora ao som de um décimo de segundo
/// atrás.
///
/// O teto existe mesmo assim, porque uma fila sem teto que ninguém lê é memória
/// crescendo até o fim: meio segundo, a mesma folga do caminho do Windows.
#[derive(Debug, Default)]
pub struct FilaDeSom {
    amostras: Mutex<std::collections::VecDeque<f32>>,
    escritas: AtomicU64,
    perdidas: AtomicU64,
}

impl FilaDeSom {
    /// Meio segundo a 48 kHz, mono.
    const TETO: usize = 24_000;

    /// Guarda o que chegou, jogando fora o mais **velho** quando não cabe.
    ///
    /// O velho e não o novo: quem está atrasado meio segundo já perdeu a
    /// sincronia com a imagem, e insistir nele afasta o som cada vez mais.
    pub fn por(&self, amostras: &[f32]) {
        let mut fila = self.amostras.lock().unwrap_or_else(|e| e.into_inner());
        for amostra in amostras {
            if fila.len() >= Self::TETO {
                fila.pop_front();
                self.perdidas.fetch_add(1, Ordering::Relaxed);
            }
            fila.push_back(*amostra);
        }
        self.escritas
            .fetch_add(amostras.len() as u64, Ordering::Relaxed);
    }

    /// Tira até `quantas` amostras, na ordem em que chegaram.
    #[must_use]
    pub fn tomar(&self, quantas: usize) -> Vec<f32> {
        let mut fila = self.amostras.lock().unwrap_or_else(|e| e.into_inner());
        let quantas = quantas.min(fila.len());
        fila.drain(..quantas).collect()
    }

    /// Quantas amostras já entraram. Para provar que o caminho anda.
    #[must_use]
    pub fn escritas(&self) -> u64 {
        self.escritas.load(Ordering::Relaxed)
    }

    /// Quantas foram jogadas fora por ninguém as ler.
    #[must_use]
    pub fn perdidas(&self) -> u64 {
        self.perdidas.load(Ordering::Relaxed)
    }
}

impl Vaga {
    /// Põe um quadro, substituindo o que estiver lá.
    pub fn por(&self, quadro: QuadroDaTela) {
        // Um `Mutex` envenenado aqui guarda um `Option<QuadroDaTela>`, que é
        // bytes de imagem sem invariante nenhuma: não há estado meio-escrito
        // que possa enganar quem lê depois. Derrubar a captura porque outra
        // thread entrou em pânico seria trocar um defeito por um pior.
        let mut posicao = self.posicao.lock().unwrap_or_else(|e| e.into_inner());
        if posicao.replace(quadro).is_some() {
            self.descartados.fetch_add(1, Ordering::Relaxed);
        }
        self.escritos.fetch_add(1, Ordering::Relaxed);
    }

    /// Tira o quadro que estiver lá, deixando a posição vazia.
    #[must_use]
    pub fn tomar(&self) -> Option<QuadroDaTela> {
        self.posicao
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
    }

    /// Quantos quadros a ScreenCaptureKit entregou e couberam na posição.
    #[must_use]
    pub fn escritos(&self) -> u64 {
        self.escritos.load(Ordering::Relaxed)
    }

    /// Quantos foram substituídos antes de alguém pegá-los.
    ///
    /// **Não é perda de rede e não é defeito.** É a regra do §1 funcionando:
    /// significa que o codificador está mais devagar que a tela, e um quadro
    /// velho entregue tarde é pior que um quadro perdido.
    #[must_use]
    pub fn descartados(&self) -> u64 {
        self.descartados.load(Ordering::Relaxed)
    }

    /// Quantas amostras vieram sem pixels.
    ///
    /// A ScreenCaptureKit entrega uma amostra por intervalo mesmo quando **nada
    /// mudou na tela**; parte delas vem sem `IOSurface`. Não é erro: é o
    /// sistema dizendo que o quadro anterior continua valendo. Quem transmite
    /// não pode ler isto como «a captura morreu», e quem recebe continua com o
    /// último quadro até o próximo.
    #[must_use]
    pub fn sem_conteudo(&self) -> u64 {
        self.sem_conteudo.load(Ordering::Relaxed)
    }

    /// Quantas amostras chegaram com pixels que não deu para converter.
    ///
    /// Isto **é** defeito, e por isso é contado à parte de [`Vaga::sem_conteudo`]:
    /// misturar os dois esconderia um formato de pixel inesperado dentro de um
    /// número que sobe sozinho numa tela parada.
    #[must_use]
    pub fn ilegiveis(&self) -> u64 {
        self.ilegiveis.load(Ordering::Relaxed)
    }
}

/// O que a ScreenCaptureKit chama a cada amostra.
struct Entregador {
    vaga: Arc<Vaga>,
    largura: usize,
    altura: usize,
    som: Arc<FilaDeSom>,
    fim: Arc<SinalDeFim>,
}

/// Quem ouve o sistema dizer que o fluxo parou sem ninguém mandar.
///
/// O `SCStream` nascia **sem delegado**: a janela transmitida fechava, a
/// ScreenCaptureKit chamava `stream(_:didStopWithError:)`, e a biblioteca
/// escrevia a frase no `stderr` e seguia. Para quem lê a [`Vaga`], isso é
/// igual a uma tela parada — e a transmissão ficava no ar, congelada.
///
/// Um `stop_capture` pedido por nós **não** passa por aqui: a parada limpa
/// volta pelo retorno dele.
struct Vigia {
    fim: Arc<SinalDeFim>,
}

impl SCStreamDelegateTrait for Vigia {
    fn did_stop_with_error(&self, erro: screencapturekit::error::SCError) {
        self.fim.marcar(erro.to_string());
    }
}

/// O que se diz quando o fim veio pelo estado do quadro, e não pelo delegado.
const O_FLUXO_PAROU: &str = "the system stopped the capture stream (frame status: stopped)";

impl Entregador {
    /// Tira as amostras de um `CMSampleBuffer` de áudio e as põe na fila.
    ///
    /// O ScreenCaptureKit entrega `f32` — o formato nativo dele — em buffers
    /// **por canal**, e não intercalados. O que sai daqui é mono: a primeira
    /// lista é o primeiro canal, e é ela que vai. Misturar os canais somando
    /// dobraria o volume aparente de um som centralizado, e escolher um é a
    /// mesma decisão que a captura de voz já toma no `on_capture`.
    fn entregar_som(&self, amostra: &screencapturekit::cm::CMSampleBuffer) {
        use screencapturekit::cm::CMSampleBufferExt as _;

        let Some(lista) = amostra.audio_buffer_list() else {
            return;
        };
        let Some(primeiro) = lista.buffer(0) else {
            return;
        };
        let bytes = primeiro.data();
        // Quatro bytes por amostra. Um resto significa um formato que não é o
        // que se pediu, e nesse caso é melhor não entregar nada do que entregar
        // ruído — o silêncio é legível, o ruído não.
        if bytes.len() % 4 != 0 {
            return;
        }
        // `try_into` e não índices: `chunks_exact(4)` já garante o tamanho, mas
        // a garantia mora no iterador e não no tipo, e a folha de lints desta
        // casa recusa indexação que só um argumento sustenta.
        let amostras: Vec<f32> = bytes
            .chunks_exact(4)
            .filter_map(|quatro| quatro.try_into().ok().map(f32::from_le_bytes))
            .collect();
        self.som.por(&amostras);
    }
}

impl SCStreamOutputTrait for Entregador {
    fn did_output_sample_buffer(
        &self,
        amostra: screencapturekit::cm::CMSampleBuffer,
        tipo: SCStreamOutputType,
    ) {
        if tipo == SCStreamOutputType::Audio {
            self.entregar_som(&amostra);
            return;
        }
        if tipo != SCStreamOutputType::Screen {
            return;
        }
        // A decisão entre «sem conteúdo» e «converter» mora em [`classificar`]:
        // o motivo de o estado desconhecido não contar como «sem conteúdo» está
        // escrito lá, e os testes dela o guardam.
        match classificar(amostra.frame_status(), amostra.image_buffer()) {
            Destino::SemConteudo => {
                self.vaga.sem_conteudo.fetch_add(1, Ordering::Relaxed);
            }
            Destino::Acabou => {
                // Continua sendo uma amostra sem pixels, e é contada como tal;
                // a marca é o que a distingue de uma tela parada.
                self.vaga.sem_conteudo.fetch_add(1, Ordering::Relaxed);
                self.fim.marcar(O_FLUXO_PAROU);
            }
            Destino::Converter(imagem) => match converter(&imagem, self.largura, self.altura) {
                Ok(quadro) => self.vaga.por(QuadroDaTela {
                    quadro,
                    capturado_em: Instant::now(),
                }),
                Err(_) => {
                    // O motivo não vai para lugar nenhum daqui: esta função roda
                    // na fila de despacho da ScreenCaptureKit, onde não há a quem
                    // contar. O contador é o que atravessa para a outra thread, e
                    // quem lê a captura é quem decide o que fazer com ele.
                    self.vaga.ilegiveis.fetch_add(1, Ordering::Relaxed);
                }
            },
        }
    }
}

/// O que fazer com uma amostra de imagem que a ScreenCaptureKit entregou.
#[derive(Debug, PartialEq, Eq)]
enum Destino<I> {
    /// Nada a converter: conta em [`Vaga::sem_conteudo`] e o quadro anterior
    /// continua valendo.
    SemConteudo,
    /// O sistema parou o fluxo: não há pixels, e **não vai haver mais**.
    ///
    /// Separado de [`Destino::SemConteudo`] porque os dois pedem coisas
    /// opostas de quem transmite: a tela parada pede paciência, e o fluxo
    /// parado pede que a transmissão acabe e diga por quê.
    Acabou,
    /// Há pixels, e esta é a imagem que os tem.
    Converter(I),
}

/// Decide se uma amostra de imagem tem pixels a converter.
///
/// Separada do `CMSampleBuffer`, cujo anexo de estado só a ScreenCaptureKit
/// escreve, numa captura de pé, para que a decisão tenha teste sem tela e sem
/// TCC, em qualquer Mac: quem chama passa o estado do anexo
/// `SCStreamFrameInfo` e a imagem, se houver uma. A imagem é
/// genérica e não um `bool` para que o «converter» já traga o que converter —
/// sem um segundo lugar que confira de novo se ela existe.
///
/// `Idle`, `Blank` e `Suspended` são a tela dizendo que nada mudou, que está
/// em branco ou que o sistema suspendeu a captura. Uma amostra sem imagem
/// também não tem o que converter.
///
/// `Stopped` é outra coisa: o sistema parou o fluxo, e é o fim
/// ([`Destino::Acabou`]). Vale mesmo que a amostra traga uma imagem — o que
/// ela diz é que não vem mais nenhuma. **Não é o único aviso, nem o
/// principal**: nas versões medidas abaixo o estado vem `None` em toda
/// amostra, e quem ouve o fim é o delegado ([`Vigia`]).
///
/// **O desconhecido não conta como «sem conteúdo», e isso é medido.** Em
/// `screencapturekit` 8.0.1 sobre macOS 26.5 o acessor do anexo
/// `SCStreamFrameInfo` devolve `None` em **toda** amostra — 87 de 87 numa
/// corrida de três segundos, todas com uma imagem de 1280×720 dentro.
/// A primeira versão deste arquivo tratava `None` como «sem pixels» e
/// descartou 145 quadros seguidos sem uma linha de erro: a captura parecia
/// funcionar e não entregava nada. Medido de novo em 05/10/2026, na mesma
/// versão do crate sobre macOS 27.0.1: `None` em todas as 264 amostras de três
/// monitores, e a tela parada chegando como amostra sem imagem. Quem confere se
/// há pixels é a imagem, e não o estado.
fn classificar<I>(estado: Option<SCFrameStatus>, imagem: Option<I>) -> Destino<I> {
    if estado == Some(SCFrameStatus::Stopped) {
        return Destino::Acabou;
    }
    if estado.is_some_and(|estado| !estado.has_content()) {
        return Destino::SemConteudo;
    }
    imagem.map_or(Destino::SemConteudo, Destino::Converter)
}

/// Uma transmissão viva.
///
/// Uma por sala de voz — o §6 item 3 mantém fora da v1 mais de uma tela ao
/// mesmo tempo na mesma sala.
pub struct CapturaDaTela {
    fluxo: SCStream,
    vaga: Arc<Vaga>,
    largura: usize,
    altura: usize,
    som: Arc<FilaDeSom>,
    fim: Arc<SinalDeFim>,
}

impl CapturaDaTela {
    /// Começa a capturar, e volta assim que o sistema aceitar.
    ///
    /// `teto` e `cadencia` são **teto**, como manda o §5: a ScreenCaptureKit
    /// entrega **até** essa cadência e nunca mais que ela, e entrega menos
    /// sozinha quando a tela não muda. A resolução segura e o quadro cede.
    ///
    /// Construtor compatível com o tamanho padrão do degrau. A transmissão
    /// usa `iniciar_com_medidas` com a proporção da fonte e o tamanho do encoder.
    ///
    /// # Errors
    ///
    /// [`ErroDeCaptura::SemPermissaoDeTela`] quando o TCC não concedeu, e é
    /// conferido aqui de novo mesmo que a casca já tenha conferido: entre
    /// oferecer o botão e alguém clicar nele cabe uma reconstrução do binário,
    /// e é exatamente assim que a concessão some.
    ///
    /// [`ErroDeCaptura::SistemaRecusou`] quando a ScreenCaptureKit não começa.
    pub fn iniciar(
        fonte: &Fonte,
        teto: Resolucao,
        cadencia: Cadencia,
    ) -> Result<Self, ErroDeCaptura> {
        let medidas = (teto.largura(), teto.altura());
        Self::iniciar_com_medidas(fonte, teto, cadencia, medidas)
    }

    /// Usa exatamente as dimensões já escolhidas para encoder e cabeçalho.
    pub fn iniciar_com_medidas(
        fonte: &Fonte,
        teto: Resolucao,
        cadencia: Cadencia,
        medidas: (usize, usize),
    ) -> Result<Self, ErroDeCaptura> {
        let (largura, altura) = crate::codec::ConfigDoCodificador {
            resolucao: teto,
            medidas: Some(medidas),
            ..Default::default()
        }
        .medidas_efetivas()
        .map_err(ErroDeCaptura::PlanosRecusados)?;
        if !permissao().concedida() {
            return Err(ErroDeCaptura::SemPermissaoDeTela);
        }

        let filtro = match fonte {
            Fonte::Monitor { alvo, .. } => SCContentFilter::create()
                .with_display(alvo)
                .with_excluding_windows(&[])
                .build(),
            Fonte::Janela { alvo, .. } => SCContentFilter::create().with_window(alvo).build(),
        };

        let config = SCStreamConfiguration::new()
            .with_width(u32::try_from(largura).unwrap_or(u32::MAX))
            .with_height(u32::try_from(altura).unwrap_or(u32::MAX))
            // Ver o cabeçalho do módulo: `420v` já vem do compositor e é
            // intervalo de TV, o mesmo de `QuadroI420::preto`. BGRA custaria
            // uma matriz de cor por pixel para chegar no mesmo lugar.
            .with_pixel_format(PixelFormat::YCbCr_420v)
            // O teto de quadros, e o sistema fica livre para entregar menos.
            .with_minimum_frame_interval(&CMTime::new(
                1,
                i32::try_from(cadencia.hz()).unwrap_or(30),
            ))
            // A profundidade **da ScreenCaptureKit**, que não é a nossa: a
            // nossa é a [`Vaga`], que tem uma posição. Três é o mínimo que a
            // Apple documenta; pedir mais seria pedir ao sistema a fila que o
            // §1 acabou de recusar.
            .with_queue_depth(3)
            // O cursor entra porque quem mostra a tela está apontando para
            // coisas nela. O §6 item 12 deixa fora **desenhar** o cursor à
            // parte, com anotação e ponteiro; este é o que o compositor já
            // compôs, e ele é de graça.
            .with_shows_cursor(true)
            // §6 item 1: áudio da tela fica fora da v1 — permissão separada nos
            // três sistemas, mistura com o microfone, e eco. Dito por extenso
            // porque o padrão da biblioteca pode mudar e um `false` calado
            // ficaria a mercê disso.
            // **O som da máquina vem no mesmo fluxo da imagem.**
            //
            // É a razão de o macOS não precisar do caminho de loopback do
            // Windows: o ScreenCaptureKit entrega os dois pelo mesmo
            // `SCStream`, sob o mesmo consentimento de gravação de tela, e sem
            // um driver no meio. Estava escrito `false` desde que este arquivo
            // nasceu, e a transmissão saía muda.
            .with_captures_audio(true)
            // **E o áudio deste processo fica fora do que é capturado.**
            //
            // R21 da revisão da v15: «participantes se escutam quando alguém
            // transmite a tela inteira». O caminho é o que este `true` acima
            // abre — o compositor entrega o som da saída inteira, e a conversa
            // que o SEELE está tocando está nela. Sem esta linha, quem
            // compartilha um monitor devolve à sala a voz da própria sala, com
            // o atraso de ida e volta, que é exatamente a descrição do relato.
            //
            // **A exclusão é do processo, e não do dispositivo.** É o que
            // preserva a metade que importa: quem compartilha **continua
            // ouvindo todo mundo**. Silenciar os participantes no fone de quem
            // transmite seria outro recurso e uma perda de funcionalidade — o
            // review é explícito em que essa não é a solução.
            //
            // Cancelamento de eco de microfone também não substitui isto: o
            // retorno não passa pelo microfone, ele é capturado direto da saída.
            //
            // **O que esta linha não garante, dito por extenso.**
            //
            // `excludesCurrentProcessAudio` é do macOS 13. O
            // `tauri.conf.json` declara `minimumSystemVersion: 11.0`, e a
            // ScreenCaptureKit em si pede 12.3 — então há uma faixa, 12.3 a
            // 12.x, em que a captura funciona e **esta propriedade não existe**.
            // Nela a exclusão não acontece, e o produto não pode afirmar que
            // acontece: quem responde essa pergunta à pessoa é
            // `seele_video::exclusao_do_som_deste_processo`, e é ela que a tela
            // lê antes de prometer qualquer coisa.
            //
            // Não medi acusticamente em nenhuma das duas faixas nesta rodada. O
            // que está provado é o acoplamento — a propriedade é pedida, e o
            // relatório de capacidade diz em que versão ela vale.
            .with_excludes_current_process_audio(true)
            // O conteúdo é encaixado, não esticado, e o que sobra é preto — a
            // mesma cor do quadro preto do codec, para que a tarja não custe
            // bits nem chame atenção.
            .with_scales_to_fit(true)
            .with_preserves_aspect_ratio(true)
            .with_background_color(0.0, 0.0, 0.0);

        let vaga = Arc::new(Vaga::default());
        let som = Arc::new(FilaDeSom::default());
        let fim = Arc::new(SinalDeFim::default());
        // **Com delegado**: é por ele que o sistema diz que o fluxo parou sem
        // ninguém mandar — a janela fechou, a permissão foi tirada, a pessoa
        // parou pelo menu do sistema. Ver [`Vigia`].
        let mut fluxo = SCStream::new_with_delegate(
            &filtro,
            &config,
            Vigia {
                fim: Arc::clone(&fim),
            },
        );
        fluxo.add_output_handler(
            Entregador {
                vaga: Arc::clone(&vaga),
                largura,
                altura,
                som: Arc::clone(&som),
                fim: Arc::clone(&fim),
            },
            SCStreamOutputType::Screen,
        );
        // O mesmo entregador, para o outro tipo: é ele que sabe distinguir os
        // dois, e um segundo objeto seria a mesma decisão escrita duas vezes.
        fluxo.add_output_handler(
            Entregador {
                vaga: Arc::clone(&vaga),
                largura,
                altura,
                som: Arc::clone(&som),
                fim: Arc::clone(&fim),
            },
            SCStreamOutputType::Audio,
        );
        fluxo
            .start_capture()
            .map_err(|erro| ErroDeCaptura::SistemaRecusou {
                operacao: "começar a capturar",
                detalhe: erro.to_string(),
            })?;

        Ok(Self {
            fluxo,
            vaga,
            som,
            largura,
            altura,
            fim,
        })
    }

    /// Se a captura acabou sem ninguém mandar, e o que o sistema disse.
    ///
    /// `None` enquanto ela vive — inclusive quando não entrega quadro porque a
    /// tela não muda. `Some` quando a ScreenCaptureKit parou o fluxo: a janela
    /// transmitida fechou, a permissão foi tirada no meio, ou a pessoa parou
    /// pelo indicador do sistema.
    ///
    /// É o que distingue as duas coisas que, lidas só pela [`Vaga`], são
    /// iguais: `None` atrás de `None`.
    #[must_use]
    pub fn acabou(&self) -> Option<String> {
        super::fim::fim_da_captura(self.fim.acabou(), true)
    }

    /// A posição onde os quadros aparecem.
    ///
    /// Devolvida como [`Arc`] de propósito: quem codifica mora noutra thread
    /// (§2), e é ela que lê. Esta é a única fronteira entre as duas.
    /// A fila do som que a tela está tocando.
    ///
    /// Vazia quando ninguém toca nada — que é diferente de não haver caminho:
    /// silêncio também produz amostras, e é por isso que [`FilaDeSom::escritas`]
    /// distingue os dois.
    #[must_use]
    pub fn som(&self) -> Arc<FilaDeSom> {
        Arc::clone(&self.som)
    }

    /// A posição onde os quadros aparecem.
    ///
    /// Devolvida como [`Arc`] de propósito: quem codifica mora noutra thread
    /// (§2), e é ela que lê. Esta é a única fronteira entre as duas.
    #[must_use]
    pub fn vaga(&self) -> Arc<Vaga> {
        Arc::clone(&self.vaga)
    }

    /// Tira o quadro mais recente, se houver um.
    #[must_use]
    pub fn tomar(&self) -> Option<QuadroDaTela> {
        self.vaga.tomar()
    }

    /// O tamanho que os quadros têm, em pixels.
    #[must_use]
    pub const fn tamanho(&self) -> (usize, usize) {
        (self.largura, self.altura)
    }

    /// Para de capturar.
    ///
    /// # Errors
    ///
    /// [`ErroDeCaptura::SistemaRecusou`] se a ScreenCaptureKit reclamar. Parar
    /// duas vezes é um desses casos, e é por isso que isto consome `self`.
    pub fn parar(self) -> Result<(), ErroDeCaptura> {
        self.fluxo
            .stop_capture()
            .map_err(|erro| ErroDeCaptura::SistemaRecusou {
                operacao: "parar a captura",
                detalhe: erro.to_string(),
            })
    }
}

impl Drop for CapturaDaTela {
    fn drop(&mut self) {
        // Sem isto, largar a captura sem chamar `parar` deixa o indicador de
        // gravação de tela aceso — o sistema continua achando que estamos
        // transmitindo. É o defeito que a pessoa vê e não consegue explicar.
        // O erro morre aqui porque `drop` não tem a quem contar, e porque o
        // caminho que interessa é o de quem chamou `parar` e leu o resultado.
        let _ = self.fluxo.stop_capture();
    }
}

impl std::fmt::Debug for CapturaDaTela {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CapturaDaTela")
            .field("largura", &self.largura)
            .field("altura", &self.altura)
            .field("escritos", &self.vaga.escritos())
            .field("descartados", &self.vaga.descartados())
            .finish()
    }
}

/// Tira os pixels da imagem e monta o I420.
///
/// A amostra que chega **sem imagem** não passa por aqui: [`classificar`] a
/// conta como «sem conteúdo», que é como a tela parada se apresenta quando o
/// estado do quadro não vem junto. Não é erro, e por isso não sai daqui como
/// `Err`: distingui-los é o que mantém [`Vaga::ilegiveis`] significando defeito
/// de verdade.
fn converter(
    buffer: &CVPixelBuffer,
    largura: usize,
    altura: usize,
) -> Result<QuadroI420, ErroDeCaptura> {
    let travado = buffer
        .lock_read_only()
        .map_err(|_| ErroDeCaptura::QuadroIlegivel {
            motivo: "não deu para travar o buffer de pixels",
        })?;

    // Dois planos: luma, e croma entrelaçado. Um plano só significa que o
    // sistema entregou um formato empacotado — BGRA, por exemplo — e aí a
    // conversão daqui leria lixo em vez de falhar.
    if travado.plane_count() != 2 {
        return Err(ErroDeCaptura::QuadroIlegivel {
            motivo: "o formato de pixel não é bi-planar 4:2:0",
        });
    }
    // A ScreenCaptureKit pode entregar um buffer maior que o pedido — ela
    // alinha. Menor, não pode: seria pedir uma largura que não veio.
    if travado.width_of_plane(0) < largura || travado.height_of_plane(0) < altura {
        return Err(ErroDeCaptura::QuadroIlegivel {
            motivo: "o quadro veio menor que a resolução pedida",
        });
    }

    let luma: Vec<&[u8]> = (0..altura)
        .filter_map(|l| travado.plane_row(0, l))
        .collect();
    let linhas_croma = altura.div_ceil(2);
    let croma: Vec<&[u8]> = (0..linhas_croma)
        .filter_map(|l| travado.plane_row(1, l))
        .collect();

    montar_i420(largura, altura, &luma, &croma)
}

/// Copia as linhas úteis e desentrelaça o croma.
///
/// Separada da ScreenCaptureKit de propósito: é a única parte disto que dá para
/// testar sem uma tela, sem TCC e sem um Mac na frente de alguém, e é a parte
/// onde um erro produz imagem verde em vez de falha.
///
/// As linhas chegam **com o preenchimento do sistema**: `bytes_per_row` é maior
/// que a largura em pixels, porque o compositor alinha. Copiar a linha inteira
/// entortaria a imagem de um jeito característico — cada linha deslocada um
/// tanto para a esquerda da anterior.
fn montar_i420(
    largura: usize,
    altura: usize,
    luma: &[&[u8]],
    croma: &[&[u8]],
) -> Result<QuadroI420, ErroDeCaptura> {
    let colunas_croma = largura.div_ceil(2);
    let linhas_croma = altura.div_ceil(2);

    let mut y = Vec::with_capacity(largura * altura);
    for linha in luma.iter().take(altura) {
        let util = linha.get(..largura).ok_or(ErroDeCaptura::QuadroIlegivel {
            motivo: "uma linha de luma veio mais curta que a largura",
        })?;
        y.extend_from_slice(util);
    }

    let mut u = Vec::with_capacity(colunas_croma * linhas_croma);
    let mut v = Vec::with_capacity(colunas_croma * linhas_croma);
    for linha in croma.iter().take(linhas_croma) {
        let util = linha
            .get(..colunas_croma * 2)
            .ok_or(ErroDeCaptura::QuadroIlegivel {
                motivo: "uma linha de croma veio mais curta que a largura",
            })?;
        for par in util.chunks_exact(2) {
            if let [cb, cr] = par {
                u.push(*cb);
                v.push(*cr);
            }
        }
    }

    // Quem confere se os três planos fecham é o codec, e é ele quem tem de
    // conferir: um plano curto entregue ao C é leitura fora de área, e a
    // conferência num lugar só é a que não pode divergir da outra.
    QuadroI420::novo(largura, altura, y, u, v).map_err(ErroDeCaptura::PlanosRecusados)
}

/// Sem Gravação de Tela, um teste de captura pula — **a não ser que a bateria
/// exija a tela**.
///
/// A bateria do `publicar.sh` rodava de um terminal sem Gravação de Tela, e
/// todo teste daqui saía verde com um `PULADO` que ninguém lia. Foi assim que o
/// eco da tela inteira voltou na 2.0.4 sem nenhum teste ficar vermelho. Com
/// `SEELE_EXIGE_TELA=1`, que o `publicar.sh` liga no Mac, pular vira
/// reprovação, com a instrução de como conceder.
#[cfg(test)]
fn sem_tela_no_teste() {
    assert!(
        std::env::var_os("SEELE_EXIGE_TELA").is_none(),
        "SEELE_EXIGE_TELA está ligado e o TCC não concedeu Gravação de Tela a \
         este processo. Conceda ao terminal que roda a bateria (Ajustes do \
         Sistema > Privacidade e Segurança > Gravação de Tela e Áudio do \
         Sistema), abra-o de novo e rode outra vez."
    );
    eprintln!(
        "PULADO: o TCC não concedeu gravação de tela a este processo. Num app \
         não assinado a concessão morre a cada build (§4); em terminal, quem a \
         tem é o terminal."
    );
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::time::Duration;

    /// O `Debug` de `Fonte` não escreve o título nem o aplicativo da janela
    /// (não se monta uma `SCWindow` num teste: confere-se o código).
    #[test]
    fn o_debug_da_fonte_nao_escreve_o_titulo() {
        let corpo = include_str!("macos.rs")
            .split_once("impl std::fmt::Debug for Fonte {")
            .and_then(|(_, depois)| depois.split_once("\n}\n"))
            .map(|(corpo, _)| corpo)
            .expect("o Debug de Fonte sumiu");
        assert!(
            !["rotulo", "titulo", "aplicativo"]
                .iter()
                .any(|n| corpo.contains(n)),
            "o Debug de Fonte escreve o título ou o aplicativo da janela"
        );
    }

    /// Uma linha de luma com preenchimento: `largura` bytes úteis e mais lixo
    /// depois, que é exatamente o que o sistema entrega.
    fn linha(util: u8, largura: usize, preenchimento: usize) -> Vec<u8> {
        let mut l = vec![util; largura];
        l.extend(std::iter::repeat_n(0xFF, preenchimento));
        l
    }

    #[test]
    fn o_croma_entrelacado_vira_dois_planos() {
        // Cb e Cr diferentes de propósito: se a desentrelaçagem trocar os dois,
        // ou copiar o mesmo para os dois, este teste vê.
        let luma: Vec<Vec<u8>> = (0..4).map(|_| linha(0x40, 4, 60)).collect();
        let croma: Vec<Vec<u8>> = (0..2)
            .map(|_| {
                let mut l = vec![];
                for _ in 0..2 {
                    l.push(0x10);
                    l.push(0xE0);
                }
                l.extend(std::iter::repeat_n(0xFF, 60));
                l
            })
            .collect();

        let refs_luma: Vec<&[u8]> = luma.iter().map(Vec::as_slice).collect();
        let refs_croma: Vec<&[u8]> = croma.iter().map(Vec::as_slice).collect();
        let quadro = montar_i420(4, 4, &refs_luma, &refs_croma).expect("os planos fecham");

        assert_eq!(quadro.largura(), 4);
        assert_eq!(quadro.altura(), 4);
        assert_eq!(quadro.luma(), &[0x40; 16]);
        assert_eq!(quadro.croma_u(), &[0x10; 4]);
        assert_eq!(quadro.croma_v(), &[0xE0; 4]);
    }

    #[test]
    fn o_preenchimento_da_linha_nao_entra_no_quadro() {
        // O defeito que este teste guarda: copiar `bytes_per_row` inteiro em vez
        // de `largura`. A imagem sai entortando para a esquerda, linha a linha,
        // e ninguém adivinha a causa olhando.
        let luma: Vec<Vec<u8>> = (0..2).map(|_| linha(0x40, 2, 30)).collect();
        let croma = [{
            let mut l = vec![0x10, 0xE0];
            l.extend(std::iter::repeat_n(0xFF, 30));
            l
        }];

        let refs_luma: Vec<&[u8]> = luma.iter().map(Vec::as_slice).collect();
        let refs_croma: Vec<&[u8]> = croma.iter().map(Vec::as_slice).collect();
        let quadro = montar_i420(2, 2, &refs_luma, &refs_croma).expect("os planos fecham");

        assert!(
            !quadro.luma().contains(&0xFF),
            "o preenchimento da linha vazou para dentro do quadro"
        );
    }

    #[test]
    fn uma_linha_curta_e_recusada_com_nome() {
        let luma = [vec![0x40_u8; 3]];
        let refs_luma: Vec<&[u8]> = luma.iter().map(Vec::as_slice).collect();
        let erro = montar_i420(4, 1, &refs_luma, &[]).expect_err("a linha é mais curta que 4");
        assert!(matches!(erro, ErroDeCaptura::QuadroIlegivel { .. }));
    }

    #[test]
    fn faltando_linha_o_codec_e_quem_recusa() {
        // Só duas das quatro linhas de luma. A conferência é a do codec, e o
        // motivo tem de chegar inteiro em vez de virar um quadro meio preto.
        let luma: Vec<Vec<u8>> = (0..2).map(|_| linha(0x40, 4, 4)).collect();
        let refs_luma: Vec<&[u8]> = luma.iter().map(Vec::as_slice).collect();
        let erro = montar_i420(4, 4, &refs_luma, &[]).expect_err("faltam linhas");
        assert!(matches!(
            erro,
            ErroDeCaptura::PlanosRecusados(ErroDeVideo::PlanosInconsistentes { .. })
        ));
    }

    /// O defeito que esta função existe para guardar: um estado desconhecido
    /// tratado como «sem pixels».
    ///
    /// Em `screencapturekit` 8.0.1 sobre macOS 26.5 o anexo de estado vinha
    /// `None` em toda amostra, cada uma com imagem dentro, e a primeira versão
    /// da captura descartou 145 quadros seguidos sem uma linha de erro. O
    /// `from_raw(42)` é o estado que uma versão futura do sistema pode inventar:
    /// o acessor o devolve como `None` também.
    #[test]
    fn o_estado_desconhecido_com_imagem_e_convertido() {
        for estado in [
            None,
            SCFrameStatus::from_raw(42),
            SCFrameStatus::from_raw(-1),
        ] {
            assert_eq!(
                classificar(estado, Some("imagem")),
                Destino::Converter("imagem"),
                "uma amostra com imagem e estado desconhecido ({estado:?}) foi contada como \
                 «sem conteúdo»: é o defeito que já descartou 145 quadros seguidos sem uma \
                 linha de erro, com a captura parecendo funcionar e não entregando nada"
            );
        }
    }

    #[test]
    fn os_estados_sem_conteudo_nao_sao_convertidos() {
        for estado in [
            SCFrameStatus::Idle,
            SCFrameStatus::Blank,
            SCFrameStatus::Suspended,
        ] {
            assert_eq!(
                classificar(Some(estado), Some("imagem")),
                Destino::SemConteudo,
                "o estado {estado} diz que a amostra não traz quadro novo da tela, e ela \
                 foi mandada converter: a vaga receberia como quadro novo o que o sistema \
                 disse que não é"
            );
        }
    }

    /// **O fluxo parado não é uma tela parada.**
    ///
    /// Os dois chegam sem pixels, e até a 1.0 os dois eram contados como «sem
    /// conteúdo»: fechar a janela transmitida deixava a transmissão no ar,
    /// congelada no último quadro, porque nada dizia a quem transmite que não
    /// viria mais quadro nenhum.
    #[test]
    fn o_fluxo_parado_e_o_fim_e_nao_uma_tela_parada() {
        for imagem in [None, Some("imagem")] {
            assert_eq!(
                classificar(Some(SCFrameStatus::Stopped), imagem),
                Destino::Acabou,
                "o sistema disse que o fluxo parou (imagem: {imagem:?}) e a amostra foi \
                 contada como outra coisa: quem transmite esperaria para sempre por um \
                 quadro que não vem"
            );
        }
        // E o que a amostra marca é o que `acabou` devolve.
        let fim = SinalDeFim::default();
        assert_eq!(super::super::fim::fim_da_captura(fim.acabou(), true), None);
        fim.marcar(O_FLUXO_PAROU);
        assert_eq!(
            super::super::fim::fim_da_captura(fim.acabou(), true).as_deref(),
            Some(O_FLUXO_PAROU)
        );
    }

    /// O delegado é a porta principal: é por ele que a ScreenCaptureKit diz
    /// que a janela fechou, e o que ele ouve tem de chegar a `acabou`.
    #[test]
    fn o_que_o_delegado_ouve_vira_o_recado_do_fim() {
        let fim = Arc::new(SinalDeFim::default());
        let vigia = Vigia {
            fim: Arc::clone(&fim),
        };
        assert_eq!(fim.acabou(), None);
        vigia.did_stop_with_error(screencapturekit::error::SCError::StreamError(
            "a janela fechou".to_owned(),
        ));
        let recado = fim.acabou().expect("o delegado ouviu o fim e não o marcou");
        assert!(
            recado.contains("a janela fechou"),
            "o recado perdeu o que o sistema disse: {recado}"
        );
    }

    #[test]
    fn os_estados_com_conteudo_sao_convertidos() {
        for estado in [SCFrameStatus::Complete, SCFrameStatus::Started] {
            assert_eq!(
                classificar(Some(estado), Some("imagem")),
                Destino::Converter("imagem"),
                "o estado {estado} diz que há quadro novo, e a amostra foi contada como \
                 «sem conteúdo»: a imagem dela nunca chegaria a quem transmite"
            );
        }
    }

    #[test]
    fn sem_imagem_nao_ha_o_que_converter() {
        for estado in [
            None,
            Some(SCFrameStatus::Complete),
            Some(SCFrameStatus::Started),
            Some(SCFrameStatus::Idle),
        ] {
            assert_eq!(
                classificar::<&str>(estado, None),
                Destino::SemConteudo,
                "uma amostra sem imagem, com o estado {estado:?}, foi mandada converter: \
                 não há pixels nela, e ela tem de ser contada como «sem conteúdo»"
            );
        }
    }

    #[test]
    fn a_vaga_substitui_e_conta() {
        let vaga = Vaga::default();
        let quadro = |v: u8| QuadroDaTela {
            quadro: QuadroI420::novo(2, 2, vec![v; 4], vec![128; 1], vec![128; 1])
                .expect("2x2 fecha"),
            capturado_em: Instant::now(),
        };

        vaga.por(quadro(1));
        vaga.por(quadro(2));
        vaga.por(quadro(3));

        assert_eq!(vaga.descartados(), 2, "dois quadros foram substituídos");
        assert_eq!(vaga.escritos(), 3);
        let tirado = vaga.tomar().expect("há um quadro");
        assert_eq!(
            tirado.quadro.luma(),
            &[3; 4],
            "quem fica é o mais novo, nunca o mais velho"
        );
        assert!(vaga.tomar().is_none(), "a posição fica vazia depois");
    }

    /// A prova de campo: uma tela de verdade, com TCC de verdade.
    ///
    /// **Pula em voz alta** onde não há nenhum dos dois — uma sessão SSH, um
    /// agente de CI — porque um teste que passa por não ter rodado é pior que
    /// um teste vermelho.
    #[test]
    fn captura_um_quadro_da_tela_de_verdade() {
        if !permissao().concedida() {
            super::sem_tela_no_teste();
            return;
        }
        let lista = match fontes() {
            Ok(l) => l,
            Err(ErroDeCaptura::NadaParaCapturar) => {
                eprintln!("PULADO: esta máquina não tem monitor nem janela.");
                return;
            }
            Err(erro) => panic!("listar as fontes falhou: {erro}"),
        };
        let monitor = match lista.iter().find(|f| matches!(f, Fonte::Monitor { .. })) {
            Some(m) => m,
            None => {
                eprintln!("PULADO: nenhum monitor na lista.");
                return;
            }
        };

        let captura = CapturaDaTela::iniciar(monitor, Resolucao::P720, Cadencia::Q30)
            .expect("a captura começa");
        let comeco = Instant::now();
        let mut pego = None;
        while comeco.elapsed().as_secs_f64() < 3.0 {
            if let Some(q) = captura.tomar() {
                pego = Some(q);
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let vaga = captura.vaga();
        let quadro = pego.expect("um quadro chega em três segundos");

        assert_eq!(
            (quadro.quadro.largura(), quadro.quadro.altura()),
            (1280, 720),
            "o quadro sai com a resolução pedida"
        );
        assert_eq!(vaga.ilegiveis(), 0, "nenhum quadro chegou ilegível");
        assert!(
            quadro.quadro.luma().iter().any(|&p| p > 16),
            "o quadro veio todo preto — ou a tela está apagada, ou a conversão perdeu os pixels"
        );
        captura.parar().expect("a captura para");
    }

    /// Quantos segundos a medida ao longo do tempo dura.
    const SEGUNDOS_DA_MEDIDA: u64 = 3;

    /// O mínimo de amostras de imagem em **cada** segundo da medida, com
    /// pixels ou sem.
    ///
    /// A 30 quadros por segundo a ScreenCaptureKit entrega trinta amostras por
    /// segundo com a tela mudando ou não: numa tela parada elas chegam sem
    /// imagem e contam em [`Vaga::sem_conteudo`]. Medido em 05/10/2026 nos três
    /// monitores desta máquina, dois deles quase parados, e nas rodadas do
    /// teste de campo: de 28 a 30 em cada segundo.
    /// Dez é um terço disso — folga para uma máquina ocupada —, e uma captura
    /// que trava depois das primeiras amostras não chega lá.
    const MINIMO_DE_AMOSTRAS_POR_SEGUNDO: u64 = 10;

    /// Quantos quadros com imagem uma tela que muda dá em três segundos, no
    /// mínimo.
    ///
    /// É o que este teste cobrava de qualquer tela antes de separar a tela
    /// parada da captura travada. Continua cobrado de uma tela que muda.
    const QUADROS_DE_UMA_TELA_QUE_MUDA: u64 = 20;

    /// A partir de quantos quadros escritos num segundo quem lê tem de ter
    /// pegado pelo menos um naquele segundo.
    ///
    /// Quem lê olha a vaga a cada 5 ms, e a 30 por segundo o primeiro de três
    /// quadros escritos num segundo chegou pelo menos 66 ms antes do fim dele:
    /// quem lê o pega ainda ali, a não ser que tenha parado. Um ou dois quadros
    /// podem cair na virada e ser pegos no segundo seguinte, e por isso a regra
    /// começa em três.
    const ESCRITOS_QUE_QUEM_LE_NAO_PERDE: u64 = 3;

    /// O que chegou num segundo da medida.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    struct Segundo {
        /// Quadros com imagem que a captura pôs na vaga.
        escritos: u64,
        /// Amostras que chegaram sem nada a converter.
        sem_conteudo: u64,
        /// Quadros que quem lê tirou da vaga.
        pegos: u64,
    }

    impl Segundo {
        /// Toda amostra de imagem que chegou, com pixels ou sem.
        fn amostras(self) -> u64 {
            self.escritos + self.sem_conteudo
        }
    }

    /// O que a medida ao longo do tempo viu.
    #[derive(Debug)]
    struct Medida {
        /// Um por segundo, na ordem.
        segundos: Vec<Segundo>,
        /// Quadros substituídos na vaga antes de alguém pegá-los.
        descartados: u64,
        /// Amostras com pixels que não deu para converter.
        ilegiveis: u64,
    }

    impl Medida {
        fn soma(&self, campo: impl Fn(&Segundo) -> u64) -> u64 {
            self.segundos.iter().map(campo).sum()
        }

        fn por_segundo(&self, campo: impl Fn(&Segundo) -> u64) -> Vec<u64> {
            self.segundos.iter().map(campo).collect()
        }
    }

    impl std::fmt::Display for Medida {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(
                f,
                "amostras por segundo {:?} (escritos {:?}, sem conteúdo {:?}); pegos por quem \
                 lê {:?}; descartados {}; ilegíveis {}",
                self.por_segundo(|s| s.amostras()),
                self.por_segundo(|s| s.escritos),
                self.por_segundo(|s| s.sem_conteudo),
                self.por_segundo(|s| s.pegos),
                self.descartados,
                self.ilegiveis,
            )
        }
    }

    /// O que a medida concluiu, quando passa.
    #[derive(Debug, PartialEq, Eq)]
    enum Veredito {
        /// A tela mudou, e os quadros com imagem chegaram a quem lê.
        TelaQueMuda,
        /// Poucos quadros com imagem, e as amostras sem conteúdo continuaram
        /// chegando: a tela não mudou, e a captura não travou.
        TelaParada,
    }

    /// Lê a vaga por [`SEGUNDOS_DA_MEDIDA`] segundos, a cada 5 ms, como o
    /// codificador leria, e anota o que chegou em cada segundo.
    ///
    /// `tomar` é quem lê. No teste de campo é [`CapturaDaTela::tomar`]; nos
    /// simulacros é a vaga direto, ou um que para de entregar.
    fn medir(vaga: &Vaga, mut tomar: impl FnMut() -> Option<QuadroDaTela>) -> Medida {
        let comeco = Instant::now();
        let descartados_antes = vaga.descartados();
        let ilegiveis_antes = vaga.ilegiveis();
        let mut escritos_antes = vaga.escritos();
        let mut sem_conteudo_antes = vaga.sem_conteudo();
        let mut segundos = Vec::new();
        for n in 1..=SEGUNDOS_DA_MEDIDA {
            let fim = comeco + Duration::from_secs(n);
            let mut pegos = 0;
            while Instant::now() < fim {
                if tomar().is_some() {
                    pegos += 1;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            let escritos = vaga.escritos();
            let sem_conteudo = vaga.sem_conteudo();
            segundos.push(Segundo {
                escritos: escritos.saturating_sub(escritos_antes),
                sem_conteudo: sem_conteudo.saturating_sub(sem_conteudo_antes),
                pegos,
            });
            escritos_antes = escritos;
            sem_conteudo_antes = sem_conteudo;
        }
        Medida {
            segundos,
            descartados: vaga.descartados().saturating_sub(descartados_antes),
            ilegiveis: vaga.ilegiveis().saturating_sub(ilegiveis_antes),
        }
    }

    /// Separa «a tela não mudou» de «a captura travou» e de «um quadro foi
    /// jogado fora».
    ///
    /// `Err` traz o motivo da reprovação, com o que foi medido. As regras vão
    /// na ordem em que uma explica as outras: uma captura travada também deixa
    /// quem lê sem quadro, e é ela que a falha tem de nomear.
    fn julgar(medida: &Medida) -> Result<Veredito, String> {
        if medida.ilegiveis > 0 {
            return Err(format!(
                "a captura entregou {} amostra(s) ilegíveis: pixels que não deu para converter, \
                 um formato inesperado ou uma linha curta. Isso é defeito, e não tela parada. \
                 Medido: {medida}",
                medida.ilegiveis
            ));
        }
        for (n, segundo) in (1..).zip(&medida.segundos) {
            if segundo.amostras() < MINIMO_DE_AMOSTRAS_POR_SEGUNDO {
                return Err(format!(
                    "a captura parou de entregar amostras: no {n}º segundo chegaram {}, contando \
                     os quadros com imagem e as amostras sem conteúdo, e o mínimo é \
                     {MINIMO_DE_AMOSTRAS_POR_SEGUNDO} em cada um dos {SEGUNDOS_DA_MEDIDA} \
                     segundos (a 30 por segundo seriam trinta). Uma tela parada continua \
                     mandando amostras sem conteúdo, e por isso isto não é tela parada: a \
                     captura travou, ou entrega a menos de um terço da cadência pedida. \
                     Medido: {medida}",
                    segundo.amostras()
                ));
            }
        }
        let escritos = medida.soma(|s| s.escritos);
        let sem_conteudo = medida.soma(|s| s.sem_conteudo);
        let pegos = medida.soma(|s| s.pegos);
        if pegos == 0 {
            return Err(format!(
                "as amostras chegaram, e nenhum quadro com imagem chegou a quem lê em \
                 {SEGUNDOS_DA_MEDIDA} segundos. Uma tela parada ainda manda os quadros do \
                 começo (uns 17 no primeiro segundo, medido num monitor parado em 05/10/2026); \
                 tudo sem conteúdo é como a captura já descartou 145 quadros seguidos, sem uma \
                 linha de erro. Medido: {medida}"
            ));
        }
        for (n, segundo) in (1..).zip(&medida.segundos) {
            if segundo.escritos >= ESCRITOS_QUE_QUEM_LE_NAO_PERDE && segundo.pegos == 0 {
                return Err(format!(
                    "no {n}º segundo a captura escreveu {} quadros com imagem na vaga, e quem lê \
                     não pegou nenhum, olhando a cada 5 ms: quem lê parou de receber o que a \
                     captura entrega. Medido: {medida}",
                    segundo.escritos
                ));
            }
        }
        if pegos >= QUADROS_DE_UMA_TELA_QUE_MUDA {
            return Ok(Veredito::TelaQueMuda);
        }
        if sem_conteudo > escritos {
            return Ok(Veredito::TelaParada);
        }
        Err(format!(
            "a tela mudou — {escritos} quadros com imagem escritos contra {sem_conteudo} amostras \
             sem conteúdo — e quem lê pegou só {pegos} em {SEGUNDOS_DA_MEDIDA} segundos, menos \
             que {QUADROS_DE_UMA_TELA_QUE_MUDA}. A tela parada não explica isso. Medido: {medida}"
        ))
    }

    /// Uma medida montada à mão, segundo a segundo: `(escritos, sem_conteudo,
    /// pegos)`.
    fn medida_de(segundos: &[(u64, u64, u64)]) -> Medida {
        Medida {
            segundos: segundos
                .iter()
                .map(|&(escritos, sem_conteudo, pegos)| Segundo {
                    escritos,
                    sem_conteudo,
                    pegos,
                })
                .collect(),
            descartados: 0,
            ilegiveis: 0,
        }
    }

    /// A tela parada como ela chegou ao monitor externo desta máquina. A
    /// bateria do lote K1 mediu 17 quadros com imagem, todos no primeiro
    /// segundo, e 73 amostras sem conteúdo; a repartição das 73 por segundo é a
    /// que a medida de 05/10/2026 viu no mesmo monitor, trinta por segundo.
    #[test]
    fn a_tela_parada_passa_e_e_dita() {
        let medida = medida_de(&[(17, 13, 17), (0, 30, 0), (0, 30, 0)]);
        assert_eq!(
            julgar(&medida),
            Ok(Veredito::TelaParada),
            "uma tela parada, com as amostras chegando sem conteúdo a cada segundo, não foi \
             reconhecida como tela parada: o teste de campo reprova numa máquina cujo \
             primeiro monitor não mudou, ou passa sem dizer por quê ({medida})"
        );
    }

    #[test]
    fn a_tela_que_muda_passa() {
        let medida = medida_de(&[(30, 0, 30), (29, 0, 29), (30, 0, 30)]);
        assert_eq!(
            julgar(&medida),
            Ok(Veredito::TelaQueMuda),
            "uma captura que entregou trinta quadros com imagem em cada segundo não passou \
             como tela que muda ({medida})"
        );
    }

    #[test]
    fn um_segundo_sem_amostras_reprova() {
        let medida = medida_de(&[(30, 0, 30), (30, 0, 30), (1, 1, 1)]);
        let motivo = julgar(&medida).expect_err(
            "uma captura que deixou de mandar amostras no terceiro segundo passou: a captura \
             travada voltaria a passar como tela parada",
        );
        assert!(
            motivo.contains("parou de entregar amostras") && motivo.contains("3º segundo"),
            "a falha não diz que a captura parou de entregar amostras, nem em que segundo: \
             {motivo}"
        );
    }

    #[test]
    fn nenhum_quadro_com_imagem_reprova() {
        let medida = medida_de(&[(0, 30, 0), (0, 30, 0), (0, 30, 0)]);
        let motivo = julgar(&medida).expect_err(
            "noventa amostras, todas sem conteúdo, passaram: é o defeito que já descartou 145 \
             quadros seguidos, contado como tela parada",
        );
        assert!(
            motivo.contains("nenhum quadro com imagem"),
            "a falha não diz que nenhum quadro com imagem chegou: {motivo}"
        );
    }

    #[test]
    fn quem_le_e_para_de_receber_reprova() {
        let medida = medida_de(&[(30, 0, 30), (30, 0, 0), (30, 0, 0)]);
        let motivo = julgar(&medida).expect_err(
            "a captura escreveu trinta quadros por segundo e quem lê só os recebeu no primeiro \
             segundo, e a medida passou",
        );
        assert!(
            motivo.contains("quem lê não pegou nenhum") && motivo.contains("2º segundo"),
            "a falha não diz que quem lê parou de receber, nem em que segundo: {motivo}"
        );
    }

    #[test]
    fn poucos_quadros_com_a_tela_mudando_reprova() {
        let medida = medida_de(&[(30, 0, 5), (30, 0, 5), (30, 0, 5)]);
        let motivo = julgar(&medida).expect_err(
            "quinze quadros pegos com noventa escritos e nenhuma amostra sem conteúdo passaram: \
             a tela parada não explica isso, e a medida passaria dizendo que explica",
        );
        assert!(
            motivo.contains("a tela mudou"),
            "a falha não diz que a tela mudou e os quadros não chegaram: {motivo}"
        );
    }

    #[test]
    fn uma_amostra_ilegivel_reprova() {
        let mut medida = medida_de(&[(30, 0, 30), (30, 0, 30), (30, 0, 30)]);
        medida.ilegiveis = 1;
        let motivo = julgar(&medida).expect_err(
            "uma amostra com pixels que não deu para converter passou: um formato de pixel \
             inesperado ficaria escondido atrás de uma medida verde",
        );
        assert!(
            motivo.contains("ilegíve"),
            "a falha não diz que houve amostra ilegível: {motivo}"
        );
    }

    /// Um simulacro da captura: escreve na vaga, alternando um quadro com
    /// imagem e uma amostra sem conteúdo, até o prazo, e para.
    ///
    /// Escreve a cada 10 ms, mais depressa que a captura de verdade, para que
    /// uma máquina ocupada pela bateria inteira não o derrube abaixo de
    /// [`MINIMO_DE_AMOSTRAS_POR_SEGUNDO`] e troque o motivo da falha que os
    /// testes conferem.
    fn simular_captura(vaga: Arc<Vaga>, prazo: Duration) -> std::thread::JoinHandle<()> {
        std::thread::spawn(move || {
            let comeco = Instant::now();
            let mut com_imagem = true;
            while comeco.elapsed() < prazo {
                if com_imagem {
                    vaga.por(QuadroDaTela {
                        quadro: QuadroI420::preto(2, 2),
                        capturado_em: Instant::now(),
                    });
                } else {
                    vaga.sem_conteudo.fetch_add(1, Ordering::Relaxed);
                }
                com_imagem = !com_imagem;
                std::thread::sleep(Duration::from_millis(10));
            }
        })
    }

    /// A prova de que a medida de campo pega a captura que trava: o simulacro
    /// entrega amostras por um segundo e para, e [`medir`] mais [`julgar`] — os
    /// mesmos que o teste de campo usa — reprovam.
    #[test]
    fn uma_captura_que_para_depois_do_primeiro_segundo_reprova() {
        let vaga = Arc::new(Vaga::default());
        let simulacro = simular_captura(Arc::clone(&vaga), Duration::from_secs(1));
        let medida = medir(&vaga, || vaga.tomar());
        simulacro.join().expect("o simulacro termina");
        let motivo = julgar(&medida).expect_err(
            "uma captura que parou de entregar depois do primeiro segundo passou pela medida \
             de campo",
        );
        assert!(
            motivo.contains("parou de entregar amostras"),
            "a captura parou depois do primeiro segundo, e a falha não diz isso: {motivo}"
        );
    }

    /// O outro lado da mesma prova: o simulacro continua escrevendo, e o
    /// `tomar()` de quem lê para de entregar depois do primeiro segundo.
    #[test]
    fn um_tomar_que_para_depois_do_primeiro_segundo_reprova() {
        let vaga = Arc::new(Vaga::default());
        let simulacro = simular_captura(Arc::clone(&vaga), Duration::from_millis(3200));
        let comeco = Instant::now();
        let medida = medir(&vaga, || {
            if comeco.elapsed() < Duration::from_secs(1) {
                vaga.tomar()
            } else {
                None
            }
        });
        simulacro.join().expect("o simulacro termina");
        let motivo = julgar(&medida).expect_err(
            "um tomar() que parou de entregar depois do primeiro segundo passou pela medida de \
             campo, com a captura escrevendo quadros o tempo todo",
        );
        assert!(
            motivo.contains("quem lê não pegou nenhum"),
            "quem lê parou de receber depois do primeiro segundo, e a falha não diz isso: \
             {motivo}"
        );
    }

    /// A captura entrega quadros **ao longo do tempo**, e não um só.
    ///
    /// **O teste que faltava, e o defeito que ele encontra.** O outro teste de
    /// campo pega um quadro e para — é o que ele precisa para provar que a
    /// conversão não sai preta. Uma captura que entrega o primeiro e trava
    /// passa por ele inteira, e foi assim que o relato chegou: «compartilhamento
    /// de tela no Mac exibe apenas 1 frame».
    ///
    /// **A tela parada não é a captura travada, e o teste separa as duas.** Ele
    /// exigia vinte quadros com imagem de qualquer tela, com a frase «a tela
    /// parada não explica: o ScreenCaptureKit reentrega o mesmo quadro». Medido
    /// em 05/10/2026, num monitor externo parado: uns 17 quadros com imagem no
    /// primeiro segundo e, depois, só amostras **sem imagem**, perto de trinta
    /// por segundo — o sistema não reentrega o quadro, ele diz que o anterior
    /// continua valendo. O teste reprovava uma captura que funcionava.
    ///
    /// O que ele cobra agora é o que pode provar, e [`julgar`] diz as regras:
    /// as amostras continuam chegando em cada segundo, com imagem ou sem;
    /// pelo menos um quadro com imagem chega a quem lê; e uma tela que muda dá
    /// os vinte de antes. A tela parada passa **dizendo** que passou por isso,
    /// com os números. O que ele não separa sozinho de uma tela parada — uma
    /// amostra com imagem contada como «sem conteúdo» depois dos primeiros
    /// quadros — é de [`classificar`] e dos testes dela.
    #[test]
    fn a_captura_entrega_quadros_ao_longo_do_tempo() {
        if !permissao().concedida() {
            super::sem_tela_no_teste();
            return;
        }
        let lista = match fontes() {
            Ok(l) => l,
            Err(ErroDeCaptura::NadaParaCapturar) => {
                eprintln!("PULADO: esta máquina não tem monitor nem janela.");
                return;
            }
            Err(erro) => panic!("listar as fontes falhou: {erro}"),
        };
        let Some(monitor) = lista.iter().find(|f| matches!(f, Fonte::Monitor { .. })) else {
            eprintln!("PULADO: nenhum monitor na lista.");
            return;
        };

        let captura = CapturaDaTela::iniciar(monitor, Resolucao::P720, Cadencia::Q30)
            .expect("a captura começa");
        let vaga = captura.vaga();
        let medida = medir(&vaga, || captura.tomar());
        captura.parar().expect("a captura para");

        match julgar(&medida) {
            Ok(Veredito::TelaQueMuda) => eprintln!("MEDIDO em {monitor:?}: {medida}"),
            Ok(Veredito::TelaParada) => eprintln!(
                "TELA PARADA em {monitor:?}: quem lê pegou {} quadros com imagem em \
                 {SEGUNDOS_DA_MEDIDA} segundos, menos que os {QUADROS_DE_UMA_TELA_QUE_MUDA} de \
                 uma tela que muda, e as amostras continuaram chegando sem conteúdo — o sistema \
                 dizendo que o quadro anterior continua valendo. A captura não travou, e o teste \
                 passa por isso. Medido: {medida}",
                medida.soma(|s| s.pegos)
            ),
            Err(motivo) => panic!("{monitor:?}: {motivo}"),
        }
    }

    /// O som do sistema chega pelo mesmo fluxo da imagem.
    ///
    /// **Pula em voz alta** sem permissão ou sem monitor, como a prova da
    /// imagem — e pela mesma razão.
    ///
    /// Não afirma que há **barulho**: uma máquina em silêncio é um estado
    /// legítimo, e um teste que exigisse música seria um teste que falha por
    /// ninguém estar ouvindo nada. O que ele afirma é que o caminho existe e
    /// anda — o silêncio também produz amostras, e é a contagem que separa
    /// «ninguém está tocando» de «o áudio não está ligado».
    #[test]
    fn o_som_do_sistema_chega_junto_com_a_imagem() {
        if !permissao().concedida() {
            super::sem_tela_no_teste();
            return;
        }
        let lista = match fontes() {
            Ok(l) => l,
            Err(ErroDeCaptura::NadaParaCapturar) => {
                eprintln!("PULADO: esta máquina não tem monitor nem janela.");
                return;
            }
            Err(erro) => panic!("listar as fontes falhou: {erro}"),
        };
        let Some(monitor) = lista.iter().find(|f| matches!(f, Fonte::Monitor { .. })) else {
            eprintln!("PULADO: nenhum monitor na lista.");
            return;
        };

        // **Tocar, e não esperar que algo esteja tocando.**
        //
        // A versão anterior deste teste exigia só que *chegassem* buffers, e
        // passava com eles inteiramente zerados — que é exatamente o estado em
        // que a transmissão sai muda. Um sucesso que não é sucesso, o mesmo
        // padrão que já custou versões nesta casa. Medido: com o som do sistema
        // parado, `escritas` era 960 e o pico era 0,000000, e o teste ficava
        // verde.
        // **A captura primeiro, o som depois.** Escrito na ordem inversa, este
        // teste passou três vezes e falhou na quarta: o `Submarine.aiff` dura
        // cerca de um segundo e o `SCStream` demora a subir, então o som
        // acabava antes de haver quem o ouvisse. Tocar depois de a captura
        // estar de pé tira a corrida em vez de escondê-la com uma espera maior.
        let captura = CapturaDaTela::iniciar(monitor, Resolucao::P720, Cadencia::Q30)
            .expect("a captura começa");
        let som = captura.som();
        // O que a fila juntou enquanto a captura subia é silêncio de antes do
        // som, e só atrapalharia a leitura do pico.
        let _ = som.tomar(96_000);

        let mut tocando = match std::process::Command::new("afplay")
            .arg("/System/Library/Sounds/Submarine.aiff")
            .spawn()
        {
            Ok(filho) => filho,
            Err(_) => {
                captura.parar().expect("a captura para");
                eprintln!("PULADO: esta máquina não tem `afplay` para produzir som.");
                return;
            }
        };

        let comeco = Instant::now();
        let mut pico = 0.0_f32;
        while comeco.elapsed().as_secs_f64() < 5.0 && pico == 0.0 {
            for amostra in som.tomar(96_000) {
                pico = pico.max(amostra.abs());
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let escritas = som.escritas();
        captura.parar().expect("a captura para");
        let _ = tocando.kill();
        let _ = tocando.wait();

        assert!(
            escritas > 0,
            "nenhuma amostra de som em três segundos. O `with_captures_audio` \
             voltou a `false`, ou o entregador parou de atender o tipo `Audio` \
             — e a transmissão sai muda sem erro nenhum, que foi como este \
             defeito chegou do campo."
        );
        // O CI não tem caixa de som. Um runner do GitHub abre o `SCStream`, não
        // toca nada, e leria silêncio legítimo como defeito — um teste que
        // acusa por causa do lugar onde roda é pior que um teste fraco, porque
        // ensina a ignorá-lo.
        if std::env::var_os("CI").is_some() {
            eprintln!(
                "PARCIAL: em CI só se confere que o som chega ({escritas} amostras). \
                 O conteúdo é conferido em máquina com saída de áudio."
            );
            return;
        }
        assert!(
            pico > 0.0,
            "chegaram {escritas} amostras e todas são zero, com um som tocando \
             nesta máquina. Buffers do tamanho certo e conteúdo mudo é a \
             transmissão saindo sem som exatamente como o campo relatou: \
             «coloquei uma música no computador que estava transmitindo e não \
             ouvi»."
        );
    }
}

#[cfg(test)]
mod medicao_do_som_por_janela {
    use super::{fontes, Cadencia, CapturaDaTela, Fonte, Resolucao};
    use std::time::Instant;

    /// Ouve por até cinco segundos e devolve o pico.
    fn pico_de(captura: &CapturaDaTela) -> f32 {
        let som = captura.som();
        let _ = som.tomar(96_000);
        let mut tocando = match std::process::Command::new("afplay")
            .arg("/System/Library/Sounds/Submarine.aiff")
            .spawn()
        {
            Ok(filho) => filho,
            Err(_) => return -1.0,
        };
        let comeco = Instant::now();
        let mut pico = 0.0_f32;
        while comeco.elapsed().as_secs_f64() < 4.0 && pico == 0.0 {
            for amostra in som.tomar(96_000) {
                pico = pico.max(amostra.abs());
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let _ = tocando.kill();
        let _ = tocando.wait();
        pico
    }

    #[test]
    #[ignore = "medição: precisa de caixa de som e de uma janela na tela"]
    fn o_filtro_por_janela_isola_o_som_do_aplicativo() {
        // **O que este teste descobriu, e que ninguém sabia:** no macOS,
        // compartilhar uma janela já manda só o som do aplicativo dela. A
        // metade macOS de «mandar só o áudio da janela» estava pronta desde que
        // o `with_captures_audio` foi ligado, e o pedido de campo — «deve enviar
        // somente o áudio da janela selecionada, não de todo o PC» — é, aqui, um
        // pedido já atendido.
        //
        // Medido em 03/09/2026, macOS 26.6.2: monitor 0,047324, janela 0,000000.
        //
        // **Um experimento com controle, e não uma suposição.**
        //
        // A pergunta é se `SCContentFilter::with_window` já entrega só o som do
        // aplicativo daquela janela. O monitor é o controle: se ele ouvir o
        // `afplay` e a janela não, o filtro isola. Se **nenhum dos dois** ouvir,
        // a medição é nula — o som deste processo não chegou ao SCK, e já
        // aconteceu nesta casa de eu concluir defeito a partir disso.
        let Ok(lista) = fontes() else {
            eprintln!("PULADO: não consegui listar as fontes.");
            return;
        };
        let Some(monitor) = lista.iter().find(|f| matches!(f, Fonte::Monitor { .. })) else {
            eprintln!("PULADO: nenhum monitor na lista.");
            return;
        };
        let Some(janela) = lista.iter().find(|f| matches!(f, Fonte::Janela { .. })) else {
            eprintln!("PULADO: nenhuma janela na lista.");
            return;
        };

        let do_monitor = CapturaDaTela::iniciar(monitor, Resolucao::P720, Cadencia::Q30)
            .expect("a captura do monitor começa");
        let pico_do_monitor = pico_de(&do_monitor);
        do_monitor.parar().expect("para");

        let da_janela = CapturaDaTela::iniciar(janela, Resolucao::P720, Cadencia::Q30)
            .expect("a captura da janela começa");
        let pico_da_janela = pico_de(&da_janela);
        da_janela.parar().expect("para");

        println!("  monitor: pico {pico_do_monitor:.6}");
        println!("  janela : pico {pico_da_janela:.6}");

        if pico_do_monitor <= 0.0 {
            // **A medição nula é dita, e não confundida com um resultado.**
            // Já aconteceu nesta casa de eu concluir «a captura está quebrada» a
            // partir de um `afplay` que nunca chegou ao SCK.
            eprintln!(
                "PULADO: nem o monitor ouviu o `afplay` — o som deste processo \
                 não chegou ao SCK, e nada se conclui da janela."
            );
            return;
        }

        assert_eq!(
            pico_da_janela, 0.0,
            "o som de outro aplicativo entrou numa captura de janela.\n\
             Medido em 03/09/2026, macOS 26.6.2: monitor 0,047324 e janela \
             0,000000 — o `SCContentFilter::with_window` isolava o som do \
             aplicativo da janela. Se isto reprova, aquele comportamento mudou, \
             e compartilhar uma janela no macOS voltou a mandar o som do \
             computador inteiro."
        );
    }
}

#[cfg(test)]
mod a_janela_que_fecha {
    use super::{fontes, Cadencia, CapturaDaTela, Fonte, Resolucao};
    use std::time::{Duration, Instant};

    /// O texto do aviso que este teste abre, e pelo qual ele acha a janela.
    const AVISO: &str = "SEELE: medindo a janela que fecha";

    /// **Prova de campo: fechar a janela transmitida faz a captura dizer que
    /// acabou.**
    ///
    /// Abre uma janela de verdade — um aviso do `osascript`, que some sozinho
    /// em quatro segundos —, captura **só ela**, e espera o sistema contar que
    /// o fluxo parou. É a metade que os testes sem tela não alcançam: eles
    /// provam que o recado do delegado chega a `acabou`, e não que a
    /// ScreenCaptureKit chama o delegado quando a janela fecha.
    ///
    /// Ignorado por padrão porque põe uma janela na tela de quem roda.
    #[test]
    #[ignore = "prova de campo: abre um aviso na tela por quatro segundos e precisa de TCC"]
    fn fechar_a_janela_transmitida_faz_a_captura_dizer_que_acabou() {
        if !super::permissao().concedida() {
            eprintln!("PULADO: o TCC não concedeu gravação de tela a este processo.");
            return;
        }
        let mut aviso = std::process::Command::new("osascript")
            .arg("-e")
            .arg(format!(
                "display dialog \"{AVISO}\" buttons {{\"OK\"}} giving up after 4"
            ))
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("abrir o aviso com o osascript");
        let processo = i32::try_from(aviso.id()).expect("o pid cabe num i32");

        // A janela leva um instante para existir.
        let comeco = Instant::now();
        let janela = loop {
            let achada = fontes().ok().and_then(|lista| {
                lista.into_iter().find(|fonte| match fonte {
                    Fonte::Janela { alvo, .. } => alvo
                        .owning_application()
                        .is_some_and(|app| app.process_id() == processo),
                    Fonte::Monitor { .. } => false,
                })
            });
            if let Some(janela) = achada {
                break janela;
            }
            assert!(
                comeco.elapsed() < Duration::from_secs(3),
                "o aviso não apareceu na lista de janelas em três segundos"
            );
            std::thread::sleep(Duration::from_millis(50));
        };

        // Num binário de teste ninguém iniciou o CoreGraphics, e o filtro por
        // janela aborta sem ele (`CGS_REQUIRE_INIT`). No app quem o inicia é
        // o `NSApplication`; aqui, perguntar pelo monitor principal basta.
        let _ = core_graphics::display::CGDisplay::main();
        let captura = CapturaDaTela::iniciar(&janela, Resolucao::P720, Cadencia::Q30)
            .expect("a captura da janela começa");
        assert_eq!(
            captura.acabou(),
            None,
            "a janela está aberta e a captura já disse que acabou"
        );

        let _ = aviso.wait();
        let fechou = Instant::now();
        let recado = loop {
            if let Some(recado) = captura.acabou() {
                break recado;
            }
            assert!(
                fechou.elapsed() < Duration::from_secs(10),
                "a janela fechou há dez segundos e a captura segue dizendo que vive: a \
                 transmissão ficaria no ar, congelada no último quadro (quadros escritos: {})",
                captura.vaga().escritos()
            );
            std::thread::sleep(Duration::from_millis(20));
        };
        eprintln!(
            "MEDIDO: a captura disse que acabou {:?} depois de a janela fechar — «{recado}»",
            fechou.elapsed()
        );
    }
}
