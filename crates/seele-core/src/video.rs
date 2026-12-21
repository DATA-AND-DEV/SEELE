//! A cola: captura → codificador → teto.
//!
//! `seele-video` sabe tirar pixels da tela e transformá-los em H.264, e
//! [`crate::tela`] sabe quanto disso cabe no fio. **Nenhum dos dois chamava o
//! outro**, e o relatório da onda 1 registrou a falta com todas as letras:
//! *«`seele-core` não depende de `seele-video`, então nada liga captura →
//! encoder → `ajustar_teto` ainda»*. Este módulo é essa ligação, e a aresta que
//! ele usa é a que o [ADR 0002](../../../docs/adr/0002-regra-de-dependencia.md)
//! já permitia — `core` vê `proto`, `audio` e `video`.
//!
//! # Por que a decisão mora deste lado, e não dentro do codec
//!
//! Porque o §3.2 a pôs aqui: o teto é uma fração do caminho medido, pendurada
//! no sinal que a **voz** calcula, e a voz é conta de `seele-core`. O
//! codificador só sabe obedecer a um número — se ele decidisse quanto pode
//! gastar, o produto teria dois medidores discordando no primeiro dia ruim, que
//! é exatamente o que a regra 2 do §3.2 existe para impedir. O comentário do
//! `xtask check-deps` sobre `seele-video` diz a mesma coisa do outro lado: *«se
//! um dia ele precisar de `seele-core`, quer dizer que a decisão de o que
//! transmitir migrou para dentro do codec»*.
//!
//! # O que esta cola **não** faz
//!
//! Está escrito aqui e não num relatório porque é o que alguém precisa saber
//! antes de chamá-la:
//!
//! - **não abre fluxo e não escreve byte nenhum na rede.** Ela devolve
//!   [`QuadroCodificado`], e quem o entrega a [`crate::tela::Transmissao`] é
//!   quem tem a conexão. Juntar as duas coisas poria o codificador — que o §2
//!   manda morar numa thread própria, com prioridade abaixo do normal — dentro
//!   do runtime que carrega os datagramas de voz;
//! - **não cria thread.** Quem escolhe a thread e a prioridade é quem chama, e
//!   o §2 diz qual: própria, abaixo do normal, e **nunca** perto do caminho de
//!   áudio;
//! - **não troca a resolução sozinha.** Ela diz que o degrau mudou
//!   ([`Ajuste::ResolucaoPedida`]) e para por aí. A resolução vai no cabeçalho
//!   de abertura do fluxo (§3.6), então trocá-la é reabrir o fluxo — e isso é
//!   decisão de quem é dono da transmissão, não de uma cola;
//! - **não mede o caminho.** Continua a pergunta 2 do §8, e o padrão continua
//!   sendo o cano das provas.

use seele_video::codec::{
    armar, Cadencia, CodificaVideo, ConfigDoCodificador, QuadroCodificado, QuadroI420, Resolucao,
};
use seele_video::{BibliotecaDeVideo, ErroDeVideo};
use thiserror::Error;

use crate::tela::{menor_resolucao, MotivoDeParada, Prioridade, Teto, TetoDeVideo};
use seele_proto::signal::SignalBand;

/// De onde os quadros vêm.
///
/// Existe porque as duas capturas do §1 têm a mesma forma e nomes diferentes —
/// `CapturaDaTela::tomar` no macOS, `Captura::pegar` no Windows — e porque uma
/// cola que só compilasse num dos dois sistemas seria metade de uma cola. As
/// implementações estão logo abaixo, atrás de `cfg`, e o resto deste módulo não
/// sabe em que sistema está.
///
/// **`&self` e não `&mut self`, de propósito.** Quem escreve é a thread do
/// sistema operacional e quem lê é a thread do codificador; as duas capturas já
/// resolvem isso por dentro, com a vaga de uma posição só do §1. Pedir `&mut`
/// aqui obrigaria quem chama a pôr um cadeado em cima de algo que já é seguro.
///
/// # `None` não é morte
///
/// É estado normal, e o relatório do Windows mediu por quê: **a WGC só entrega
/// quadro quando a tela muda** — 2,0 a 2,9 quadros por segundo numa área de
/// trabalho parada, sem erro nenhum. Quem transmite não pode ler «nada chegou»
/// como «a captura morreu».
pub trait FonteDeQuadros {
    /// O quadro mais novo, ou `None` se nenhum chegou desde a última chamada.
    ///
    /// **Nunca uma fila.** A regra do §1 é da captura e as duas a cumprem: um
    /// quadro que chega e encontra a vaga ocupada substitui o que estava lá. Um
    /// quadro velho entregue tarde é pior que um quadro perdido.
    fn tomar(&self) -> Option<QuadroI420>;

    /// O som que a máquina está tocando, desde a última chamada.
    ///
    /// Vazio por padrão: uma captura que não sabe capturar som devolve nada, e
    /// a transmissão sai muda em vez de não sair. É o que faz este método poder
    /// nascer sem tocar em nenhum implementador de teste.
    ///
    /// **Uma fila, ao contrário de [`Self::tomar`].** A regra do §1 vale para
    /// imagem: um quadro velho entregue tarde é pior que um quadro perdido. Som
    /// é o contrário — uma amostra pulada é um estalo, e ninguém prefere o
    /// silêncio de agora ao som de um décimo de segundo atrás.
    ///
    /// Mono, a 48 kHz, que é a taxa da casa.
    fn tomar_som(&self) -> Vec<f32> {
        Vec::new()
    }

    /// Se a captura **acabou sem ninguém mandar**, e o que o sistema disse.
    ///
    /// É a outra metade do «`None` não é morte» ali em cima: como
    /// [`Self::tomar`] devolve `None` tanto para a tela parada quanto para a
    /// janela que fechou, alguém tem de dizer qual das duas é — e só a captura
    /// sabe. `None` aqui é «viva»; `Some` é o fim, com o detalhe cru para o
    /// `seele.log`.
    ///
    /// Quem pergunta é a [`crate::bomba`], a cada tique, e a resposta `Some`
    /// derruba a transmissão com [`crate::tela::MotivoDeQueda::Captura`].
    ///
    /// `None` por padrão: uma fonte que não sabe acabar sozinha — as de teste,
    /// a câmera de fora — nunca acaba por aqui.
    fn acabou(&self) -> Option<String> {
        None
    }
}

#[cfg(target_os = "macos")]
impl FonteDeQuadros for seele_video::captura::macos::CapturaDaTela {
    fn tomar(&self) -> Option<QuadroI420> {
        // O instante da captura fica para trás aqui, e é uma perda de verdade:
        // é com ele que se mede a **idade** do quadro que o codificador pegou,
        // que é a grandeza com que `spikes/tela-no-codec` decidiu entre
        // enfileirar e descartar. Quem quiser medi-la chama `tomar` do tipo
        // concreto; esta ponte carrega só o que as duas capturas têm em comum,
        // e a do Windows não carimba o instante.
        Self::tomar(self).map(|da_tela| da_tela.quadro)
    }

    /// O som vem do **mesmo** `SCStream` da imagem — ver
    /// `seele-video/src/captura/macos.rs`. É por isso que o macOS não precisa
    /// do caminho de loopback que o Windows usa.
    fn tomar_som(&self) -> Vec<f32> {
        // Um quinto de segundo por vez: mais que um tique de vídeo, para uma
        // pausa de captura não virar um buraco no som, e menos que a folga da
        // fila, para nunca esvaziá-la de uma vez.
        self.som().tomar(9_600)
    }

    /// O `didStopWithError` da ScreenCaptureKit: a janela fechou, a permissão
    /// foi tirada, ou a pessoa parou pelo indicador do sistema.
    fn acabou(&self) -> Option<String> {
        Self::acabou(self)
    }
}

/// A captura do Windows, com o som que a máquina está tocando ao lado dela.
///
/// **Duas capturas e não uma**, ao contrário do macOS, onde a imagem e o som
/// saem do mesmo `SCStream`. No Windows são coisas separadas: a imagem vem do
/// Desktop Duplication e o som vem do *loopback* do WASAPI, que é uma saída
/// aberta como entrada. Este par é o que as junta numa fonte só, para o resto
/// do produto não precisar saber de qual sistema está falando.
///
/// O som é opcional dentro do par: uma máquina que não empresta a saída — ou um
/// dispositivo que sumiu no meio — transmite **muda**, e não deixa de
/// transmitir. Mostrar a tela sem som é metade do que se queria; não mostrar
/// nada é zero.
#[cfg(target_os = "windows")]
pub struct CapturaComSom {
    imagem: seele_video::captura::windows::Captura,
    som: Option<SomDaTela>,
}

/// De onde o som da transmissão vem, no Windows.
///
/// **Uma captura por processo nos dois casos, e a diferença é o alcance.**
/// Compartilhando uma janela, o som é o do programa dela e de mais nada — foi o
/// pedido de campo: «deve enviar somente o áudio da janela selecionada, não de
/// todo o PC». Compartilhando um monitor, o som é o da máquina **menos a árvore
/// do SEELE** — ver [`som_sem_o_seele`].
///
/// Havia uma segunda variante, o *loopback* da saída inteira (`laco.rs`). Ela
/// levava junto a voz que o SEELE estava tocando, e quem assistia ouvia a
/// própria voz de volta. Saiu do produto: ver [`som_sem_o_seele`].
#[cfg(target_os = "windows")]
enum SomDaTela {
    /// Uma captura por processo: a árvore de uma janela, ou tudo menos a
    /// árvore do SEELE.
    ///
    /// Pequena: o que ela guarda é um anel e uma bandeira — o WASAPI mora na
    /// linha dela.
    DoPrograma(seele_audio::laco_por_processo::SomDoPrograma),
}

/// `Fonte` tem de ser `Send`: ela nasce na thread que abre a captura e vive na
/// do codificador. O `cpal::Stream` **não** é `Send` em todo backend — o WASAPI
/// o declara e é por isso que este par existe no Windows e não em toda parte.
///
/// Aqui, e não num comentário: no dia em que o cpal tirar aquele `unsafe impl`,
/// o erro aponta para esta linha e diz o nome do tipo, em vez de aparecer como
/// um limite não satisfeito no meio de `Captura for CapturaDoSistema`.
#[cfg(target_os = "windows")]
const _: fn() = || {
    fn exige_send<T: Send>() {}
    exige_send::<CapturaComSom>();
};

#[cfg(target_os = "windows")]
impl FonteDeQuadros for CapturaComSom {
    fn tomar(&self) -> Option<QuadroI420> {
        self.imagem.pegar()
    }

    fn tomar_som(&self) -> Vec<f32> {
        let Some(captura) = self.som.as_ref() else {
            return Vec::new();
        };
        // Um quinto de segundo por vez, como no macOS: mais que um tique de
        // vídeo, para uma pausa de captura não virar um buraco no som, e menos
        // que a folga do anel, para nunca esvaziá-lo de uma vez.
        const TETO: usize = 9_600;

        // A captura por processo já nasce em 48 kHz — ela **declara** o
        // formato em vez de aceitar o do dispositivo — e não bloqueia: quem
        // espera o evento do WASAPI é a linha dela, e aqui só se tira do anel.
        match captura {
            SomDaTela::DoPrograma(captura) => captura.tomar(TETO),
        }
    }

    /// O `on_closed` da WGC, ou a thread dela que saiu sozinha. **Quem decide
    /// é a imagem**: o som que some deixa a transmissão muda, e não a derruba.
    fn acabou(&self) -> Option<String> {
        self.imagem.acabou()
    }
}

/// A captura não recomeçou no degrau pedido.
///
/// Texto e não o erro da plataforma de propósito: `seele-video` tem **dois**
/// `ErroDeCaptura`, um por sistema, e nenhum dos dois existe no build do outro.
/// Um tipo que este crate pudesse nomear teria de ser inventado aqui e traduzido
/// duas vezes lá; é a mesma razão pela qual [`crate::tela::ErroDeTela::Fluxo`]
/// carrega o erro do `quinn` como texto.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("the capture would not start at {largura}×{altura}: {detalhe}")]
pub struct CapturaRecusou {
    /// A largura pedida, em pixels.
    pub largura: usize,
    /// A altura pedida, em pixels.
    pub altura: usize,
    /// O que o sistema disse, cru. Serve a quem depura e não a quem usa.
    pub detalhe: String,
}

impl CapturaRecusou {
    /// O erro de uma captura que recusou este degrau.
    #[must_use]
    pub fn nova(resolucao: Resolucao, detalhe: impl Into<String>) -> Self {
        Self::com_medidas((resolucao.largura(), resolucao.altura()), detalhe)
    }

    /// O tamanho efetivamente pedido à captura, inclusive em retrato.
    #[must_use]
    pub fn com_medidas((largura, altura): (usize, usize), detalhe: impl Into<String>) -> Self {
        Self {
            largura,
            altura,
            detalhe: detalhe.into(),
        }
    }
}

/// Quem sabe **começar** uma captura, e recomeçá-la noutro degrau.
///
/// # Por que uma fábrica e não uma captura pronta
///
/// Porque trocar de degrau não é ajustar nada: é recomeçar. A ScreenCaptureKit
/// é armada com largura e altura fixas — `CapturaDaTela::iniciar` põe
/// `with_width`/`with_height` na `SCStreamConfiguration` e o comentário dela diz
/// por quê: *«[`seele_video::codec::Codificador`] é armado com uma [`Resolucao`] e recusa qualquer
/// quadro de outro tamanho»*. Então um degrau novo tem três metades que andam
/// juntas — captura nova, codificador novo, fluxo novo (§3.6, a resolução mora
/// no cabeçalho de abertura) —, e uma captura entregue pronta deixaria a
/// primeira delas sem dono.
///
/// A [`crate::bomba::Bomba`] é quem as junta, e é para isso que ela pede isto em
/// vez de pedir uma [`FonteDeQuadros`].
pub trait Captura: Send + 'static {
    /// Proporção da fonte na abertura. Zero mantém os construtores antigos.
    fn tamanho_da_fonte(&self) -> (usize, usize) {
        (0, 0)
    }

    /// O mesmo par que o encoder e o fluxo já validaram.
    fn iniciar_com_medidas(
        &mut self,
        resolucao: Resolucao,
        cadencia: Cadencia,
        _medidas: (usize, usize),
    ) -> Result<Self::Fonte, CapturaRecusou> {
        self.iniciar(resolucao, cadencia)
    }

    /// De onde os quadros saem depois de começar.
    type Fonte: FonteDeQuadros + Send;

    /// Começa a capturar neste degrau, largando o que estava capturando antes.
    ///
    /// # Errors
    ///
    /// [`CapturaRecusou`] quando o sistema não começa — sem permissão, alvo que
    /// sumiu, degrau que a fonte não aceita.
    fn iniciar(
        &mut self,
        resolucao: Resolucao,
        cadencia: Cadencia,
    ) -> Result<Self::Fonte, CapturaRecusou>;
}

// ---------------------------------------------------------------------------
// A captura sem o tipo dela
// ---------------------------------------------------------------------------

/// Uma [`Captura`] com o tipo apagado, para caber num comando.
///
/// [`Captura`] tem tipo associado — a fonte que ela abre —, então não é objeto
/// seguro, e o `Comando` que leva a escolha da pessoa até o motor do
/// [`crate::enlace::Enlace`] é um enum de tipos concretos. Esta caixa é o que
/// reconcilia os dois.
///
/// **E é o que deixa a máquina de estados ser provada sem uma tela na frente.**
/// Se o comando carregasse [`CapturaDoSistema`], o único jeito de exercer
/// «pedido guardado → `ScreenShareStarted` → bomba nascendo» seria numa máquina
/// com monitor e com o TCC concedido, que é o mesmo que dizer que ele nunca
/// seria exercido.
pub struct CapturaEmCaixa(Box<dyn AbreCaptura>);

impl CapturaEmCaixa {
    /// Guarda uma captura qualquer na caixa.
    pub fn nova<C>(captura: C) -> Self
    where
        C: Captura,
        C::Fonte: 'static,
    {
        Self(Box::new(captura))
    }
}

impl std::fmt::Debug for CapturaEmCaixa {
    /// Só o nome: o que está dentro é um `SCStream` ou uma sessão da WGC, e
    /// nenhum dos dois tem o que dizer num log.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CapturaEmCaixa")
    }
}

/// A metade objeto-segura de [`Captura`]: a fonte também sai numa caixa.
trait AbreCaptura: Send {
    fn tamanho_da_fonte(&self) -> (usize, usize);
    fn iniciar_com_medidas(
        &mut self,
        resolucao: Resolucao,
        cadencia: Cadencia,
        medidas: (usize, usize),
    ) -> Result<Box<dyn FonteDeQuadros + Send>, CapturaRecusou>;
    fn iniciar(
        &mut self,
        resolucao: Resolucao,
        cadencia: Cadencia,
    ) -> Result<Box<dyn FonteDeQuadros + Send>, CapturaRecusou>;
}

impl<C> AbreCaptura for C
where
    C: Captura,
    C::Fonte: 'static,
{
    fn tamanho_da_fonte(&self) -> (usize, usize) {
        Captura::tamanho_da_fonte(self)
    }
    fn iniciar_com_medidas(
        &mut self,
        resolucao: Resolucao,
        cadencia: Cadencia,
        medidas: (usize, usize),
    ) -> Result<Box<dyn FonteDeQuadros + Send>, CapturaRecusou> {
        Captura::iniciar_com_medidas(self, resolucao, cadencia, medidas)
            .map(|fonte| Box::new(fonte) as Box<dyn FonteDeQuadros + Send>)
    }
    fn iniciar(
        &mut self,
        resolucao: Resolucao,
        cadencia: Cadencia,
    ) -> Result<Box<dyn FonteDeQuadros + Send>, CapturaRecusou> {
        Captura::iniciar(self, resolucao, cadencia)
            .map(|fonte| Box::new(fonte) as Box<dyn FonteDeQuadros + Send>)
    }
}

impl FonteDeQuadros for Box<dyn FonteDeQuadros + Send> {
    fn tomar(&self) -> Option<QuadroI420> {
        (**self).tomar()
    }

    fn tomar_som(&self) -> Vec<f32> {
        (**self).tomar_som()
    }

    // **Repassado à mão, e não pode faltar.** O método tem padrão no trait, e
    // um padrão numa caixa é a armadilha: sem esta linha tudo compila, a
    // captura de verdade diz que acabou, e a caixa — que é por onde toda
    // transmissão do produto passa — responde «viva» para sempre.
    fn acabou(&self) -> Option<String> {
        (**self).acabou()
    }
}

impl Captura for CapturaEmCaixa {
    fn tamanho_da_fonte(&self) -> (usize, usize) {
        self.0.tamanho_da_fonte()
    }
    fn iniciar_com_medidas(
        &mut self,
        resolucao: Resolucao,
        cadencia: Cadencia,
        medidas: (usize, usize),
    ) -> Result<Self::Fonte, CapturaRecusou> {
        self.0.iniciar_com_medidas(resolucao, cadencia, medidas)
    }
    type Fonte = Box<dyn FonteDeQuadros + Send>;

    fn iniciar(
        &mut self,
        resolucao: Resolucao,
        cadencia: Cadencia,
    ) -> Result<Self::Fonte, CapturaRecusou> {
        self.0.iniciar(resolucao, cadencia)
    }
}

// ---------------------------------------------------------------------------
// A captura desta máquina
// ---------------------------------------------------------------------------

/// O alvo nativo que [`FonteDeTela`] guarda, um por sistema.
///
/// Fora do macOS e do Windows é [`Infallible`](std::convert::Infallible), e
/// isso é o desenho e não um recheio: sem captura não há como construir uma
/// [`FonteDeTela`], então o tipo diz por construção o que
/// [`fontes_de_tela`] diria por erro.
///
/// No macOS vai num `Arc`: a `SCDisplay` e a `SCWindow` não são `Clone`, e a
/// prévia precisa de uma cópia do alvo para abrir **fora** da trava da lista
/// ([`AlvoDaPrevia`]). No Windows o `Alvo` já é `Clone` (o `HWND` e o
/// `HMONITOR` são `Copy`), e o `Arc` não serviria lá: eles são `Send` sem ser
/// `Sync`.
#[cfg(target_os = "macos")]
type AlvoDoSistema = std::sync::Arc<seele_video::captura::macos::Fonte>;
#[cfg(target_os = "windows")]
type AlvoDoSistema = seele_video::captura::windows::Alvo;
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
type AlvoDoSistema = std::convert::Infallible;

/// De onde os quadros saem depois que [`CapturaDoSistema`] começa.
#[cfg(target_os = "macos")]
type FonteDoSistema = seele_video::captura::macos::CapturaDaTela;
#[cfg(target_os = "windows")]
type FonteDoSistema = CapturaComSom;
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
type FonteDoSistema = std::convert::Infallible;

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
impl FonteDeQuadros for std::convert::Infallible {
    fn tomar(&self) -> Option<QuadroI420> {
        match *self {}
    }
}

/// O que o sistema operacional respondeu sobre gravar a tela.
///
/// Quatro respostas e não três: a última não é sobre a pessoa nem sobre o
/// sistema, é sobre **esta compilação**, e confundi-la com «negada» mandaria
/// quem usa procurar um ajuste que não existe. É a mesma razão pela qual o §4
/// separa consultar de pedir.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissaoDeTela {
    /// Dá para capturar agora.
    Concedida,
    /// O sistema disse não, e o caminho de volta são os Ajustes — no macOS o
    /// alerta do TCC não aparece duas vezes.
    Negada,
    /// Ninguém perguntou ainda, e perguntar pode dar `Concedida`.
    NaoPerguntada,
    /// Este build não tem captura de tela, então não há a quem perguntar.
    ///
    /// É o Linux da v1: o portal XDG exige `ashpd` mais `pipewire`, e com eles
    /// o binário deixa de ser autocontido — decisão de 22/08/2026, §7 item 5.
    SemCaptura,
}

/// **O que esta execução já ouviu do sistema quando pediu.**
///
/// O macOS tem uma resposta só para «nunca perguntaram» e «perguntaram e eu
/// disse não» (`CGPreflightScreenCaptureAccess` devolve falso nos dois), e
/// quem sabe distingui-los é quem pediu. A 1.0.0 não guardava isso: o pedido
/// negado dizia `Negada`, a consulta seguinte — a que toda tela faz ao se
/// redesenhar — dizia `NaoPerguntada` por cima, e a caixa de compartilhar
/// voltava a «este app ainda não pediu», com o botão de pedir, para sempre.
/// Relatado assim pelo dono: «não habilita nunca, fica num loop infinito».
///
/// Do processo, e não de uma sessão: a resposta do TCC é do processo, e o
/// sistema só a refaz quando o app reabre. Por isso também não vai ao disco —
/// a execução seguinte pode ter outra resposta, e uma memória velha a negaria.
#[cfg(any(target_os = "macos", test))]
struct MemoriaDoPedidoDeTela(std::sync::atomic::AtomicBool);

#[cfg(any(target_os = "macos", test))]
impl MemoriaDoPedidoDeTela {
    const fn nova() -> Self {
        Self(std::sync::atomic::AtomicBool::new(false))
    }

    /// A resposta de um **pedido**: o que o sistema disse, guardado.
    fn anotar_o_pedido(&self, concedida: bool) -> PermissaoDeTela {
        self.0
            .store(!concedida, std::sync::atomic::Ordering::Release);
        if concedida {
            PermissaoDeTela::Concedida
        } else {
            PermissaoDeTela::Negada
        }
    }

    /// A resposta de uma **consulta**: uma que nunca pediu não pode afirmar que
    /// foi negada, e uma que já ouviu o não não pode dizer que ninguém pediu.
    /// Concedida vence a memória: se o sistema passou a deixar, deixou.
    fn consultar(&self, concedida: bool) -> PermissaoDeTela {
        if concedida {
            PermissaoDeTela::Concedida
        } else if self.0.load(std::sync::atomic::Ordering::Acquire) {
            PermissaoDeTela::Negada
        } else {
            PermissaoDeTela::NaoPerguntada
        }
    }
}

/// A memória deste processo. Ver [`MemoriaDoPedidoDeTela`].
#[cfg(target_os = "macos")]
static PEDIDO_DE_TELA: MemoriaDoPedidoDeTela = MemoriaDoPedidoDeTela::nova();

/// Olha o que o sistema já concedeu, **sem** perguntar nada.
///
/// Barato e sem efeito colateral: dá para chamar toda vez que a tela de
/// escolher abre, e é o que se deve fazer — num app não assinado a concessão
/// morre a cada build.
///
/// No macOS devolve `Negada`, e não `NaoPerguntada`, depois de um
/// [`pedir_permissao_de_tela`] desta execução ter voltado negado: é o que tira
/// a tela do laço. Ver `MemoriaDoPedidoDeTela`.
#[must_use]
pub fn permissao_de_tela() -> PermissaoDeTela {
    #[cfg(target_os = "macos")]
    {
        PEDIDO_DE_TELA.consultar(seele_video::captura::macos::permissao().concedida())
    }
    // No Windows não há permissão de sistema para capturar a tela: a WGC
    // captura, e o único consentimento é o da nossa interface (§4).
    #[cfg(target_os = "windows")]
    {
        PermissaoDeTela::Concedida
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        PermissaoDeTela::SemCaptura
    }
}

/// Pede ao sistema, abrindo o alerta dele se ainda houver um a abrir.
///
/// **Não é a mesma coisa que [`permissao_de_tela`]**, e o §4 é quem separa: no
/// macOS o alerta do TCC aparece **uma vez só** por identidade assinada, então
/// uma consulta que perguntasse gastaria a única chance que a pessoa tem.
///
/// A resposta fica guardada para as consultas seguintes desta execução: depois
/// de um não, [`permissao_de_tela`] passa a dizer `Negada`.
#[must_use]
pub fn pedir_permissao_de_tela() -> PermissaoDeTela {
    #[cfg(target_os = "macos")]
    {
        PEDIDO_DE_TELA.anotar_o_pedido(seele_video::captura::macos::pedir_permissao().concedida())
    }
    #[cfg(not(target_os = "macos"))]
    {
        permissao_de_tela()
    }
}

/// Por que a lista de fontes não veio.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ErroDeFontes {
    /// Este build não tem captura de tela. Ver [`PermissaoDeTela::SemCaptura`].
    #[error("this build has no screen capture")]
    SemCaptura,
    /// O sistema não concedeu gravação de tela.
    ///
    /// Separado do resto porque é o único com conserto do lado de quem usa, e
    /// porque uma lista vazia diria a mesma coisa sem dizer o motivo — que é o
    /// beco que o §4 manda evitar.
    #[error("screen recording was not allowed")]
    SemPermissao,
    /// O sistema recusou, e o que ele disse vai junto para quem depura.
    #[error("the system would not list what can be shared: {0}")]
    SistemaRecusou(String),
}

/// Uma coisa que esta máquina pode transmitir: um monitor ou uma janela.
///
/// Carrega o alvo nativo por dentro, e por isso não é `Clone` nem atravessa a
/// fronteira do [ADR 0002](../../../docs/adr/0002-regra-de-dependencia.md)
/// inteira — a casca lê os campos e guarda a lista.
#[derive(Debug)]
pub struct FonteDeTela {
    id: u64,
    rotulo: String,
    monitor: bool,
    largura: u32,
    altura: u32,
    alvo: AlvoDoSistema,
}

impl FonteDeTela {
    /// Como esta fonte é chamada nesta listagem, e **só nesta**.
    ///
    /// É o índice, não um identificador do sistema, e a diferença é do
    /// Windows: um `Alvo` da WGC não
    /// publica `HWND` nenhum, então um número estável entre duas listagens não
    /// existe nos dois sistemas. Quem escolhe por este número tem de estar
    /// segurando a lista de onde ele saiu — que é o que a casca faz, porque a
    /// lista é o que ela acabou de desenhar.
    #[must_use]
    pub const fn id(&self) -> u64 {
        self.id
    }

    /// O rótulo que a interface mostra, montado pelo sistema que o conhece.
    #[must_use]
    pub fn rotulo(&self) -> &str {
        &self.rotulo
    }

    /// `true` para um monitor inteiro, `false` para uma janela.
    #[must_use]
    pub const fn monitor(&self) -> bool {
        self.monitor
    }

    /// Largura de agora, em pixels. **Não é promessa**: uma janela muda de
    /// tamanho enquanto é transmitida.
    #[must_use]
    pub const fn largura(&self) -> u32 {
        self.largura
    }

    /// Altura de agora, em pixels.
    #[must_use]
    pub const fn altura(&self) -> u32 {
        self.altura
    }

    /// O que o cabeçalho de abertura do fluxo declara (§3.6).
    #[must_use]
    pub const fn origem(&self) -> seele_proto::screen::ScreenSource {
        if self.monitor {
            seele_proto::screen::ScreenSource::Monitor
        } else {
            seele_proto::screen::ScreenSource::Window
        }
    }

    /// Quem sabe começar — e recomeçar — a captura desta fonte.
    #[must_use]
    pub fn captura(self) -> CapturaDoSistema {
        CapturaDoSistema { alvo: self.alvo }
    }
}

/// A prévia de uma fonte: uma imagem pequena do que ela mostra agora, em RGB
/// (três bytes por ponto, linha a linha).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviaDeTela {
    /// A largura, em pontos.
    pub largura: u32,
    /// A altura, em pontos.
    pub altura: u32,
    /// `largura × altura × 3` bytes.
    pub rgb: Vec<u8>,
}

/// O maior lado de uma prévia. O cartão da caixa de compartilhar tem cerca de
/// 190 pontos de largura; 320 cobre uma tela de densidade dupla sem pesar.
pub const LADO_DA_PREVIA: usize = 320;

/// Quanto se espera pelo primeiro quadro de uma fonte ao tirar a prévia dela.
/// Uma janela minimizada ou parada pode não entregar quadro nenhum.
pub const PRAZO_DA_PREVIA: std::time::Duration = std::time::Duration::from_millis(1200);

/// **Um quadro da captura reduzido a uma prévia.** Um ponto a cada `passo`, sem
/// média: para uma miniatura de 320 pontos, a diferença não se vê, e não custa
/// um quadro inteiro de trabalho por janela.
///
/// A conversão de cor é a do vídeo (BT.709, faixa limitada), que é o que a
/// captura entrega. `None` para um quadro sem lado, ou com planos menores do
/// que as medidas dizem.
#[must_use]
pub fn previa_do_quadro(quadro: &QuadroI420, lado_max: usize) -> Option<PreviaDeTela> {
    let (largura, altura) = (quadro.largura(), quadro.altura());
    if largura == 0 || altura == 0 || lado_max == 0 {
        return None;
    }
    let passo = largura.max(altura).div_ceil(lado_max).max(1);
    let (nova_largura, nova_altura) = ((largura / passo).max(1), (altura / passo).max(1));
    let largura_do_croma = largura.div_ceil(2);
    let (luma, u, v) = (quadro.luma(), quadro.croma_u(), quadro.croma_v());
    let mut rgb = Vec::with_capacity(nova_largura * nova_altura * 3);
    for linha in 0..nova_altura {
        let y_da_fonte = linha * passo;
        for coluna in 0..nova_largura {
            let x_da_fonte = coluna * passo;
            let no_croma = (y_da_fonte / 2) * largura_do_croma + x_da_fonte / 2;
            let y = i32::from(*luma.get(y_da_fonte * largura + x_da_fonte)?) - 16;
            let cb = i32::from(*u.get(no_croma)?) - 128;
            let cr = i32::from(*v.get(no_croma)?) - 128;
            // BT.709, faixa limitada, em ponto fixo de 10 bits.
            let base = 1192 * y;
            let ponto = |valor: i32| u8::try_from((valor >> 10).clamp(0, 255)).unwrap_or(u8::MAX);
            rgb.push(ponto(base + 1836 * cr));
            rgb.push(ponto(base - 218 * cb - 546 * cr));
            rgb.push(ponto(base + 2163 * cb));
        }
    }
    Some(PreviaDeTela {
        largura: u32::try_from(nova_largura).ok()?,
        altura: u32::try_from(nova_altura).ok()?,
        rgb,
    })
}

/// A prévia de uma fonte a caminho: já tirada (a foto do sistema, no macOS),
/// ou uma captura aberta de que se espera o primeiro quadro.
pub struct PreviaEmCurso(EstadoDaPrevia);

enum EstadoDaPrevia {
    #[cfg(target_os = "macos")]
    Pronta(Option<PreviaDeTela>),
    // Fora do macOS e do Windows ninguém a constrói: [`FonteDoSistema`] é
    // `Infallible` e [`FonteDeTela::comecar_previa`] não tem de onde tirar uma
    // captura. O clippy do Linux reprovava aqui («variant `Capturando` is never
    // constructed», 12/11/2026) e parava no `seele-core`, sem olhar os crates
    // que dependem dele. `expect` e não `allow`: no dia em que o Linux tiver
    // captura, é esta linha que avisa que sobrou.
    #[cfg_attr(
        not(any(target_os = "macos", target_os = "windows")),
        expect(
            dead_code,
            reason = "sem captura de tela neste sistema, a prévia não tem o que abrir"
        )
    )]
    Capturando(FonteDoSistema),
}

/// A foto do sistema, em RGBA, como a prévia em RGB. `None` se as medidas não
/// batem com os bytes.
#[cfg(target_os = "macos")]
fn previa_da_foto(largura: usize, altura: usize, rgba: &[u8]) -> Option<PreviaDeTela> {
    if largura == 0 || altura == 0 || rgba.len() < largura * altura * 4 {
        return None;
    }
    let mut rgb = Vec::with_capacity(largura * altura * 3);
    for ponto in rgba.chunks_exact(4).take(largura * altura) {
        rgb.extend_from_slice(ponto.get(..3)?);
    }
    Some(PreviaDeTela {
        largura: u32::try_from(largura).ok()?,
        altura: u32::try_from(altura).ok()?,
        rgb,
    })
}

impl std::fmt::Debug for PreviaEmCurso {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PreviaEmCurso")
    }
}

/// O que se vê ao olhar uma prévia em curso, sem esperar por ela.
#[derive(Debug)]
pub enum Olhada<P> {
    /// Veio: é esta.
    Veio(P),
    /// Não vem mais (a foto falhou, o quadro não serviu).
    NaoVem,
    /// Ainda não há quadro: olhar de novo adiante.
    Ainda,
}

impl PreviaEmCurso {
    /// Olha se a prévia já veio, **sem esperar**. Depois de [`Olhada::Veio`]
    /// ou [`Olhada::NaoVem`] não há mais o que olhar: quem chama a larga, e a
    /// captura fecha.
    pub fn olhar(&mut self) -> Olhada<PreviaDeTela> {
        match &mut self.0 {
            #[cfg(target_os = "macos")]
            EstadoDaPrevia::Pronta(previa) => previa.take().map_or(Olhada::NaoVem, Olhada::Veio),
            EstadoDaPrevia::Capturando(captura) => match FonteDeQuadros::tomar(captura) {
                Some(quadro) => {
                    previa_do_quadro(&quadro, LADO_DA_PREVIA).map_or(Olhada::NaoVem, Olhada::Veio)
                }
                None => Olhada::Ainda,
            },
        }
    }

    /// Espera o primeiro quadro, até `prazo`, e devolve a prévia dele. A
    /// captura fecha ao sair daqui.
    #[must_use]
    pub fn esperar(self, prazo: std::time::Duration) -> Option<PreviaDeTela> {
        let mut veio = None;
        colher_previas(vec![((), self)], prazo, Self::olhar, |(), previa| {
            veio = Some(previa);
        });
        veio
    }
}

/// De quanto em quanto se olha de novo o que ainda não veio.
const ENTRE_OLHADAS: std::time::Duration = std::time::Duration::from_millis(15);

/// Quanto se espera pela prévia de **uma** fonte pedida sob demanda. Menor que
/// [`PRAZO_DA_PREVIA`]: as prévias agora vêm uma por vez, e uma janela que não
/// entrega quadro (minimizada, parada) seguraria a vez das outras pelo prazo
/// inteiro. Uma fonte viva entrega o primeiro quadro bem antes disto.
pub const PRAZO_DA_PREVIA_SOB_DEMANDA: std::time::Duration = std::time::Duration::from_millis(600);

/// **A vaga única das prévias da caixa de compartilhar** (Windows, 21/12).
///
/// A 2.0.7 abria até oito capturas de uma vez, em até três lotes, só para
/// desenhar os cartões, e a caixa travava com uma placa dedicada e um monitor
/// grande enquanto a pessoa tentava escolher. Aqui:
///
/// - **no máximo uma prévia viva** no processo: a captura abre e fecha com a
///   vaga na mão;
/// - **a pedida agora cancela a anterior**: quem chega sobe a geração, e a que
///   estava esperando quadro desiste na próxima olhada (15 ms) e fecha;
/// - **[`Self::cancelar`] não espera nada**: a escolha da fonte e o fechar da
///   caixa só sobem a geração, e a prévia em curso sai sozinha.
///
/// Os tipos são parâmetros (`abrir`, `olhar`) para a regra ter teste sem tela.
#[derive(Debug)]
pub struct VagaDePrevia {
    geracao: std::sync::atomic::AtomicU64,
    vez: std::sync::Mutex<()>,
}

impl Default for VagaDePrevia {
    fn default() -> Self {
        Self::nova()
    }
}

impl VagaDePrevia {
    /// Uma vaga livre.
    #[must_use]
    pub const fn nova() -> Self {
        Self {
            geracao: std::sync::atomic::AtomicU64::new(0),
            vez: std::sync::Mutex::new(()),
        }
    }

    /// Cancela a prévia em curso e as que esperam a vez, **sem esperar** que
    /// elas fechem.
    pub fn cancelar(&self) {
        self.geracao
            .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
    }

    fn vale(&self, minha: u64) -> bool {
        self.geracao.load(std::sync::atomic::Ordering::Acquire) == minha
    }

    /// Tira **uma** prévia: cancela a anterior, espera a vez, abre com
    /// `abrir`, olha com `olhar` até `prazo` e fecha. `None` quando não veio,
    /// quando a captura não abriu, ou quando outra prévia ou um
    /// [`Self::cancelar`] chegou no meio.
    pub fn tirar<E, P>(
        &self,
        prazo: std::time::Duration,
        abrir: impl FnOnce() -> Result<E, String>,
        mut olhar: impl FnMut(&mut E) -> Olhada<P>,
    ) -> Option<P> {
        let minha = self
            .geracao
            .fetch_add(1, std::sync::atomic::Ordering::AcqRel)
            .wrapping_add(1);
        let _vez = self
            .vez
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !self.vale(minha) {
            return None;
        }
        let mut em_curso = match abrir() {
            Ok(em_curso) => em_curso,
            Err(erro) => {
                tracing::debug!(%erro, "a prévia desta fonte não abriu");
                return None;
            }
        };
        let fim = std::time::Instant::now() + prazo;
        loop {
            if !self.vale(minha) {
                return None;
            }
            match olhar(&mut em_curso) {
                Olhada::Veio(pronta) => return Some(pronta),
                Olhada::NaoVem => return None,
                Olhada::Ainda => {}
            }
            if std::time::Instant::now() >= fim {
                return None;
            }
            std::thread::sleep(ENTRE_OLHADAS);
        }
        // `em_curso` cai aqui, com a vez ainda na mão: a captura fecha antes
        // de a próxima abrir.
    }
}

/// **Colhe várias prévias abertas juntas**, entregando cada uma a `cada`
/// **assim que vem**, até `prazo` no todo.
///
/// Uma por vez, cada fonte que não entrega quadro (uma janela minimizada)
/// segurava a fila pelo prazo inteiro: medido no Windows, 4,2 s para oito
/// fontes com duas minimizadas, contra 0,5 s para as seis que têm imagem
/// quando abertas juntas. Aqui a que não vem só custa o prazo no fim, e a ela
/// mesma.
///
/// `olhar` é [`PreviaEmCurso::olhar`]; é parâmetro para a regra ter teste sem
/// tela.
pub fn colher_previas<C, E, P>(
    mut em_curso: Vec<(C, E)>,
    prazo: std::time::Duration,
    mut olhar: impl FnMut(&mut E) -> Olhada<P>,
    mut cada: impl FnMut(C, P),
) {
    let fim = std::time::Instant::now() + prazo;
    loop {
        let mut faltam = Vec::with_capacity(em_curso.len());
        for (chave, mut previa) in em_curso {
            match olhar(&mut previa) {
                Olhada::Veio(pronta) => cada(chave, pronta),
                Olhada::NaoVem => {}
                Olhada::Ainda => faltam.push((chave, previa)),
            }
        }
        em_curso = faltam;
        if em_curso.is_empty() || std::time::Instant::now() >= fim {
            return;
        }
        std::thread::sleep(ENTRE_OLHADAS);
    }
}

impl FonteDeTela {
    /// **Uma cópia barata do alvo, para a prévia** sob demanda: quem a pede
    /// copia isto com a trava da lista na mão, larga a trava, e só então abre
    /// a captura ([`AlvoDaPrevia::comecar_previa`]). Abrir com a trava tomada
    /// segurava a escolha da fonte enquanto o sistema inicializava a captura.
    #[must_use]
    pub fn alvo_da_previa(&self) -> AlvoDaPrevia {
        AlvoDaPrevia {
            alvo: self.alvo.clone(),
        }
    }

    /// [`AlvoDaPrevia::comecar_previa`] desta fonte, com quem chama segurando
    /// a fonte. A casca usa [`Self::alvo_da_previa`], para não abrir com a
    /// trava da lista tomada.
    ///
    /// # Errors
    ///
    /// O que o sistema disse ao recusar a captura.
    pub fn comecar_previa(&self) -> Result<PreviaEmCurso, String> {
        self.alvo_da_previa().comecar_previa()
    }
}

/// O alvo de uma fonte separado da lista, só para tirar a prévia dela. Ver
/// [`FonteDeTela::alvo_da_previa`].
pub struct AlvoDaPrevia {
    alvo: AlvoDoSistema,
}

impl std::fmt::Debug for AlvoDaPrevia {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AlvoDaPrevia")
    }
}

/// As medidas da captura de uma prévia no Windows: a fonte inteira cabendo no
/// dobro do lado da prévia (o cartão é desenhado em densidade dupla), pares.
/// Era o degrau de 540p: uma conversão de 960 × 540 por prévia para virar 320.
#[cfg_attr(
    all(not(target_os = "windows"), not(test)),
    expect(dead_code, reason = "só a captura do Windows abre com estas medidas")
)]
fn medidas_da_previa(largura: usize, altura: usize) -> (usize, usize) {
    let lado = LADO_DA_PREVIA * 2;
    if largura == 0 || altura == 0 {
        return (lado, lado / 2);
    }
    let passo = largura.max(altura).div_ceil(lado).max(1);
    let par = |valor: usize| (valor / passo).max(2) & !1;
    (par(largura), par(altura))
}

impl AlvoDaPrevia {
    /// **Abre a captura desta fonte só para a prévia** da caixa de
    /// compartilhar: no menor degrau e na menor cadência, e sem o som (no
    /// Windows, a captura de som de um programa é outra coisa a abrir, e uma
    /// miniatura não a ouve). Quem chama espera o quadro com
    /// [`PreviaEmCurso::esperar`], fora de qualquer trava.
    ///
    /// # Errors
    ///
    /// O que o sistema disse ao recusar a captura.
    pub fn comecar_previa(&self) -> Result<PreviaEmCurso, String> {
        #[cfg(target_os = "macos")]
        {
            let (largura, altura) = self.alvo.tamanho();
            // **A foto do sistema primeiro**: uma janela parada não entrega
            // quadro a uma captura, e ficaria sem prévia. Só se a foto não
            // sair (um macOS anterior ao 14) é que se abre a captura.
            // O dobro do lado: o cartão é desenhado em densidade dupla nas
            // telas de hoje, e a foto do sistema já sai do tamanho pedido.
            let passo = largura.max(altura).div_ceil(LADO_DA_PREVIA * 2).max(1);
            let foto = seele_video::captura::macos::foto(
                &self.alvo,
                (largura / passo).max(1),
                (altura / passo).max(1),
            );
            if let Ok((l, a, rgba)) = foto {
                return Ok(PreviaEmCurso(EstadoDaPrevia::Pronta(previa_da_foto(
                    l, a, &rgba,
                ))));
            }
            let medidas = seele_video::codec::medidas_para(Resolucao::P540, largura, altura);
            seele_video::captura::macos::CapturaDaTela::iniciar_com_medidas(
                &self.alvo,
                Resolucao::P540,
                Cadencia::Q8,
                medidas,
            )
            .map(|captura| PreviaEmCurso(EstadoDaPrevia::Capturando(captura)))
            .map_err(|erro| erro.to_string())
        }
        #[cfg(target_os = "windows")]
        {
            let (largura, altura) = self.alvo.tamanho();
            let medidas = medidas_da_previa(largura as usize, altura as usize);
            seele_video::captura::windows::Captura::iniciar_com_medidas(
                &self.alvo,
                Resolucao::P540,
                Cadencia::Q8,
                medidas,
            )
            .map(|imagem| {
                PreviaEmCurso(EstadoDaPrevia::Capturando(CapturaComSom {
                    imagem,
                    som: None,
                }))
            })
            .map_err(|erro| erro.to_string())
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            match self.alvo {}
        }
    }
}

/// **O menor lado de uma janela que alguém escolhe mostrar**, em pontos.
///
/// Uma janela de verdade do Mac tem, no mínimo, a barra de título (28 pontos)
/// e algum conteúdo embaixo; abaixo de 50 pontos de lado ela não serve para
/// nada que se mostre. Na prova de 21/12 passava pelo piso antigo, de 2 × 2,
/// uma janela auxiliar do Editor de Texto de 12 × 7, sem nada dentro. As
/// miniaturas do Stage Manager, as menores janelas de verdade da lista
/// (101 × 117 na mesma prova), ficam bem acima.
#[cfg(any(target_os = "macos", test))]
const MENOR_LADO_DA_JANELA: usize = 50;

/// Se uma janela deste tamanho entra na lista (ver [`MENOR_LADO_DA_JANELA`]).
#[cfg(any(target_os = "macos", test))]
const fn tamanho_de_janela_de_verdade(largura: usize, altura: usize) -> bool {
    largura >= MENOR_LADO_DA_JANELA && altura >= MENOR_LADO_DA_JANELA
}

/// O que entra na lista do Mac: os monitores, e das janelas só as que uma
/// pessoa escolhe mostrar.
///
/// Com o tamanho de verdade (21/12) a lista do sistema traz junto o que não é
/// janela de ninguém: a barra de menus e o Dock (camadas 24 e 20), janelas de
/// 1×1 de utilitários, janelas auxiliares pequenas e as molduras do Stage
/// Manager («WindowManager», na camada 0). Fica a camada 0, com tamanho de
/// janela de verdade, fora do Stage Manager. O filtro vem **antes** de
/// numerar: o `id` é a posição nesta lista, e a prévia e o compartilhar
/// procuram por ele.
#[cfg(target_os = "macos")]
fn janela_que_se_escolhe(fonte: &seele_video::captura::macos::Fonte) -> bool {
    use seele_video::captura::macos::Fonte;
    match fonte {
        Fonte::Monitor { .. } => true,
        Fonte::Janela {
            alvo, aplicativo, ..
        } => {
            let (largura, altura) = fonte.tamanho();
            alvo.window_layer() == 0
                && aplicativo.as_deref() != Some("WindowManager")
                && tamanho_de_janela_de_verdade(largura, altura)
        }
    }
}

#[cfg(test)]
mod o_tamanho_da_janela_do_mac {
    use super::{tamanho_de_janela_de_verdade, MENOR_LADO_DA_JANELA};

    #[test]
    fn a_janela_auxiliar_pequena_fica_fora_e_a_miniatura_do_stage_manager_fica() {
        // O ajudante de 12 × 7 do Editor de Texto (prova de 21/12) e os
        // tamanhos logo abaixo do piso ficam fora.
        assert!(!tamanho_de_janela_de_verdade(12, 7));
        assert!(!tamanho_de_janela_de_verdade(2, 2));
        assert!(!tamanho_de_janela_de_verdade(MENOR_LADO_DA_JANELA - 1, 800));
        assert!(!tamanho_de_janela_de_verdade(800, MENOR_LADO_DA_JANELA - 1));
        // A miniatura do Stage Manager e uma janela comum entram.
        assert!(tamanho_de_janela_de_verdade(101, 117));
        assert!(tamanho_de_janela_de_verdade(1100, 800));
        assert!(tamanho_de_janela_de_verdade(
            MENOR_LADO_DA_JANELA,
            MENOR_LADO_DA_JANELA
        ));
    }
}

/// O que esta máquina pode transmitir, na ordem em que o sistema enumera:
/// monitores primeiro, janelas depois.
///
/// # Errors
///
/// [`ErroDeFontes`], e o caso que **não** é erro está dito ali: uma sessão sem
/// monitor e sem janela devolve lista vazia, porque não ter o que compartilhar
/// é estado e não falha.
pub fn fontes_de_tela() -> Result<Vec<FonteDeTela>, ErroDeFontes> {
    #[cfg(target_os = "macos")]
    {
        use seele_video::captura::macos::{fontes, ErroDeCaptura, Fonte};

        let lista = match fontes() {
            Ok(lista) => lista,
            Err(ErroDeCaptura::SemPermissaoDeTela) => return Err(ErroDeFontes::SemPermissao),
            // Uma sessão sem tela — SSH, um agente de integração contínua.
            // Estado, e não falha: a lista é vazia e quem desenha o botão
            // decide não desenhá-lo.
            Err(ErroDeCaptura::NadaParaCapturar) => Vec::new(),
            Err(outro) => return Err(ErroDeFontes::SistemaRecusou(outro.to_string())),
        };

        Ok(lista
            .into_iter()
            .filter(janela_que_se_escolhe)
            .enumerate()
            .map(|(indice, fonte)| {
                let rotulo = fonte.rotulo();
                let (monitor, largura, altura) = match &fonte {
                    Fonte::Monitor {
                        largura, altura, ..
                    } => (true, *largura, *altura),
                    // **O tamanho da janela é o quadro da `SCWindow`** (o mesmo
                    // `tamanho()` que a captura usa para a proporção), em
                    // pontos, como o do monitor. Aqui ficava zero, «não sei»,
                    // e a caixa tira as fontes de tamanho zero: no Mac a lista
                    // não mostrava janela nenhuma desde a 0.13 (achado de
                    // 21/12). Uma janela de quadro vazio continua zero e
                    // continua fora da caixa.
                    Fonte::Janela { .. } => {
                        let (largura, altura) = fonte.tamanho();
                        (
                            false,
                            u32::try_from(largura).unwrap_or(u32::MAX),
                            u32::try_from(altura).unwrap_or(u32::MAX),
                        )
                    }
                };
                FonteDeTela {
                    id: indice as u64,
                    rotulo,
                    monitor,
                    largura,
                    altura,
                    alvo: std::sync::Arc::new(fonte),
                }
            })
            .collect())
    }
    #[cfg(target_os = "windows")]
    {
        use seele_video::captura::windows::{listar_janelas, listar_monitores, ErroDeCaptura};

        let monitores = match listar_monitores() {
            Ok(lista) => lista,
            // A mesma decisão do macOS: sem área de trabalho não é falha.
            Err(ErroDeCaptura::SemMonitor) => Vec::new(),
            Err(outro) => return Err(ErroDeFontes::SistemaRecusou(outro.to_string())),
        };
        let janelas =
            listar_janelas().map_err(|erro| ErroDeFontes::SistemaRecusou(erro.to_string()))?;

        Ok(monitores
            .into_iter()
            .chain(janelas)
            .enumerate()
            .map(|(indice, alvo)| {
                let (largura, altura) = alvo.tamanho();
                FonteDeTela {
                    id: indice as u64,
                    rotulo: alvo.nome().to_owned(),
                    monitor: alvo.e_monitor(),
                    largura,
                    altura,
                    alvo,
                }
            })
            .collect())
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        Err(ErroDeFontes::SemCaptura)
    }
}

/// A captura desta máquina, presa a uma fonte escolhida.
///
/// É o implementador de [`Captura`] que faltava: até aqui o trait era exportado
/// sem ninguém que o cumprisse fora dos testes, e a bomba não tinha o que ligar.
#[derive(Debug)]
pub struct CapturaDoSistema {
    alvo: AlvoDoSistema,
}

impl Captura for CapturaDoSistema {
    fn tamanho_da_fonte(&self) -> (usize, usize) {
        #[cfg(target_os = "macos")]
        {
            self.alvo.tamanho()
        }
        #[cfg(target_os = "windows")]
        {
            let (l, a) = self.alvo.tamanho();
            (l as usize, a as usize)
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            match self.alvo {}
        }
    }
    type Fonte = FonteDoSistema;

    fn iniciar(
        &mut self,
        resolucao: Resolucao,
        cadencia: Cadencia,
    ) -> Result<Self::Fonte, CapturaRecusou> {
        let (l, a) = Captura::tamanho_da_fonte(self);
        Captura::iniciar_com_medidas(
            self,
            resolucao,
            cadencia,
            seele_video::codec::medidas_para(resolucao, l, a),
        )
    }

    fn iniciar_com_medidas(
        &mut self,
        resolucao: Resolucao,
        cadencia: Cadencia,
        medidas: (usize, usize),
    ) -> Result<Self::Fonte, CapturaRecusou> {
        #[cfg(target_os = "macos")]
        {
            seele_video::captura::macos::CapturaDaTela::iniciar_com_medidas(
                &self.alvo, resolucao, cadencia, medidas,
            )
            .map_err(|erro| CapturaRecusou::com_medidas(medidas, erro.to_string()))
        }
        #[cfg(target_os = "windows")]
        {
            let imagem = seele_video::captura::windows::Captura::iniciar_com_medidas(
                &self.alvo, resolucao, cadencia, medidas,
            )
            .map_err(|erro| CapturaRecusou::com_medidas(medidas, erro.to_string()))?;
            // O som ao lado, e **sem derrubar a transmissão quando não abre**:
            // mostrar a tela sem som é metade do que se queria; não mostrar
            // nada é zero.
            // **`info!` e não `debug!` no caminho bom.** A pergunta que este log
            // responde é «a transmissão saiu muda por quê», e ela é feita depois
            // do fato, por alguém lendo o arquivo: um caminho bom silencioso não
            // distingue «abriu e não veio som» de «nem abriu».
            // **Uma janela leva o som dela; um monitor leva o da máquina.**
            //
            // E quando a captura por processo não abre — Windows anterior à
            // build 20348, ou a janela fechou entre a lista e agora —, a queda
            // é o som da máquina **sem o SEELE**, e nunca o da saída inteira:
            // ver [`som_sem_o_seele`].
            let som = match self.alvo.processo() {
                Some(processo) => {
                    match seele_audio::laco_por_processo::SomDoPrograma::abrir(processo) {
                        Ok(captura) => {
                            tracing::info!(
                                processo,
                                "o som deste programa abriu para a transmissão"
                            );
                            Some(SomDaTela::DoPrograma(captura))
                        }
                        Err(erro) => {
                            tracing::warn!(
                                %erro,
                                processo,
                                "não abri o som só deste programa; caio para o som da máquina sem o SEELE"
                            );
                            som_sem_o_seele()
                        }
                    }
                }
                None => som_sem_o_seele(),
            };
            Ok(CapturaComSom { imagem, som })
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            let _ = (resolucao, cadencia, medidas);
            match self.alvo {}
        }
    }
}

/// O que a pessoa escolheu como teto, e **todos são teto** (§5).
///
/// Teto e nunca piso: o sistema continua livre para ficar abaixo de cada um
/// destes números, e a regra de aceite do §3.2 depende disso — *a voz nunca
/// cede à tela*.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LimitesDeTela {
    /// Teto de banda em bits por segundo, ou `None` para «só o que o caminho
    /// permitir».
    pub banda_bps: Option<u32>,
    /// O degrau escolhido, que é o **maior** que pode sair.
    pub resolucao: Resolucao,
    /// A cadência escolhida, também máximo.
    pub cadencia: Cadencia,
    /// O que cede primeiro quando o orçamento aperta.
    ///
    /// Não é teto como os três acima: é **direção**. Os outros dizem «no
    /// máximo isto»; este diz o que sacrificar quando o máximo não couber. Ver
    /// [`crate::tela::Prioridade`].
    pub prioridade: Prioridade,
    /// Se o som da fonte vai junto com a imagem.
    ///
    /// R21: é o controle **de quem envia**, «incluir áudio». Ver
    /// [`crate::bomba::Arranjo::com_som`] para os três controles que precisam
    /// existir e por que este é um deles.
    ///
    /// `true` é o padrão: som é o que se espera de um vídeo compartilhado.
    pub com_som: bool,
}

impl LimitesDeTela {
    /// De que caminho a sonda parte quando esta resolução foi escolhida.
    ///
    /// **Derivado do limiar, e não escrito à mão.** Os três números eram
    /// 3, 5 e 8 Mbps, e o de 1080p ficava 2,4 Mbps abaixo do que o próprio
    /// degrau custa: 8 Mbps dão teto de 4,8 e o limiar são 6,24. Quem escolhia
    /// 1080p continuava em 720p — a opção inteira, decorativa, e sem erro
    /// nenhum a mostrar.
    ///
    /// É a armadilha que [`crate::tela::TETO_ESTIMADO_PARA_1080P_BPS`] já
    /// escreve sobre si mesma: *«duas constantes arredondadas em separado
    /// divergem; uma derivada da outra não pode»*. Aqui a divergência era entre
    /// o piso e o limiar que ele existe para alcançar.
    ///
    /// A conta é o inverso de `fracao_do`: se o vídeo leva
    /// [`crate::tela::FRACAO_DO_CAMINHO`] por cento do caminho, o caminho que
    /// compra um limiar é o limiar dividido por essa fração. A partida considera
    /// também a cadência e a prioridade: 60 fps não pode nascer com o orçamento
    /// de 30 fps. É uma hipótese inicial; medições e o limite escolhido continuam mandando.
    #[must_use]
    pub const fn caminho_inicial_bps(&self) -> u32 {
        let por_quadro = crate::tela::bits_por_quadro(self.resolucao);
        let movimento = matches!(self.prioridade, Prioridade::Movimento);
        let resolucao =
            por_quadro * crate::tela::CADENCIA_DE_REFERENCIA * if movimento { 2 } else { 1 };
        let cadencia = (if movimento {
            por_quadro / 4 * 3
        } else {
            por_quadro
        }) * self.cadencia.hz();
        let limiar = if cadencia > resolucao {
            cadencia
        } else {
            resolucao
        };
        ((limiar as u64 * 100) / crate::tela::FRACAO_DO_CAMINHO as u64) as u32
    }

    /// De que caminho a **sonda** parte: [`Self::caminho_inicial_bps`], e nunca
    /// acima do caminho que a banda escolhida usa.
    ///
    /// Com uma banda escolhida abaixo do que a resolução pede, a sonda partia
    /// de um caminho que o teto nunca ia usar — e a primeira dor encontrava a
    /// estimativa longe demais do teto para movê-lo. Medido em 10/11/2026, com
    /// a câmera (teto de 2,79 Mbps, partida em 9,3 Mbps de caminho): quatro
    /// janelas seguidas de fila, quatro recuos de 20%, e o orçamento só andou
    /// na quinta. Num gargalo de 1 Mbps são quatro segundos enchendo a fila
    /// antes de o primeiro corte chegar ao codificador.
    ///
    /// Partindo do caminho da escolha, o teto que vale é o desta perna desde a
    /// primeira janela, e a primeira dor numa janela cheia já é a medida
    /// ([`crate::caminho::Sonda::observar`]).
    ///
    /// **Só a semente da sonda.** A perna de quem hospeda, quando o servidor
    /// não declarou a subida, continua saindo de [`Self::caminho_inicial_bps`]:
    /// ela é dividida pelos espectadores, e amarrá-la à escolha cortaria o
    /// teto de quem transmite para duas pessoas pela metade.
    #[must_use]
    pub const fn semente_da_sonda_bps(&self) -> u32 {
        let inicial = self.caminho_inicial_bps();
        match self.banda_bps {
            Some(banda) => {
                let da_escolha =
                    ((banda as u64 * 100) / crate::tela::FRACAO_DO_CAMINHO as u64) as u32;
                if da_escolha < inicial {
                    da_escolha
                } else {
                    inicial
                }
            }
            None => inicial,
        }
    }
}

impl Default for LimitesDeTela {
    /// O que a lista fechada do §5 tem como padrão: 720p a 30, sem teto de
    /// banda próprio.
    fn default() -> Self {
        Self {
            banda_bps: None,
            resolucao: Resolucao::P720,
            cadencia: Cadencia::Q30,
            // O padrão é o do §2: texto. Compartilhar tela ainda é, na
            // maioria das vezes, mostrar uma tela.
            prioridade: Prioridade::Nitidez,
            // Com som, que é o que se espera de um vídeo compartilhado. A
            // limitação de quem está num sistema sem exclusão do próprio áudio
            // fica **escrita na tela** — ver `bomba::Arranjo::com_som` —, e não
            // resolvida por um padrão que entrega vídeo mudo em silêncio.
            com_som: true,
        }
    }
}

/// Tudo o que é preciso para começar a transmitir, menos o nome da transmissão.
///
/// O nome falta porque ele não existe ainda: `StartScreenShare` é um pedido, e
/// o [`ScreenId`](seele_proto::ids::ScreenId) volta depois, num
/// `ScreenShareStarted`. Esta estrutura é o que espera nesse intervalo.
///
/// **Duas formas, porque a imagem nasce em dois lugares.** A tela é capturada
/// e codificada aqui; a câmera chega codificada de fora, porque quem a alcança
/// é a janela. O que vem depois — o fluxo, o teto, o quadro-chave em fatias —
/// é o mesmo para as duas.
#[derive(Debug)]
pub enum PedidoDeTela {
    /// A tela ou a janela, capturada e codificada neste processo.
    DoSistema {
        /// O módulo do Cisco, já carregado.
        ///
        /// Vem pronto de quem chamou pelo mesmo argumento de
        /// `seele_video::modulo::procurar_em`: onde os arquivos do produto
        /// moram é decisão da casca, e uma biblioteca que adivinha `~/Library`
        /// passa a ter opinião sobre uma coisa que não é dela.
        biblioteca: BibliotecaDeVideo,
        /// Quem sabe começar a captura escolhida.
        captura: CapturaEmCaixa,
        /// Monitor ou janela, para o cabeçalho de abertura (§3.6).
        origem: seele_proto::screen::ScreenSource,
    },
    /// A câmera, ou a tela do celular: quadros H.264 que a casca codifica e
    /// empurra por [`crate::de_fora::EntradaDeFora`]. Sem módulo e sem captura
    /// deste lado; a origem que a abertura declara vem do par
    /// ([`crate::de_fora::QuadrosDeFora::origem`]).
    DeFora(crate::de_fora::QuadrosDeFora),
}

impl PedidoDeTela {
    /// O que o cabeçalho de abertura declara (§3.6).
    #[must_use]
    pub const fn origem(&self) -> seele_proto::screen::ScreenSource {
        match self {
            Self::DoSistema { origem, .. } => *origem,
            Self::DeFora(quadros) => quadros.origem(),
        }
    }
}

/// Por que o compartilhamento não anda.
#[derive(Debug, Error)]
pub enum ErroDeCompartilhamento {
    /// O teto disse para não transmitir. **Não é falha**: é o §3.2 respondendo
    /// que agora não dá, com o motivo que a interface escreve na língua da
    /// pessoa.
    #[error("the screen share cannot run: {0}")]
    Parado(#[source] MotivoDeParada),
    /// O codec ou o módulo do Cisco recusaram.
    #[error(transparent)]
    Video(#[from] ErroDeVideo),
}

/// O que saiu de um tique.
///
/// Três respostas e não um `Option`, porque «não veio quadro da tela» e «o
/// controle de taxa pulou este quadro» são coisas diferentes que a interface
/// mostra diferente — e um `None` para as duas ensinaria quem chama a tratá-las
/// igual.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Passo {
    /// A captura não tinha quadro novo. Estado normal — ver [`FonteDeQuadros`].
    SemQuadro,
    /// O controle de taxa do OpenH264 pulou este quadro para não estourar o
    /// teto.
    ///
    /// **Não é perda e não é erro.** No teto de 1200 kbps que a voz permite são
    /// 16,2% dos quadros em 1080p e 11,1% em 720p, medidos em duas máquinas. É
    /// exatamente o caso para o qual o §5 obriga a tela a mostrar o que está
    /// saindo ao lado do que foi pedido.
    PuladoPeloTeto,
    /// Saiu um quadro, pronto para [`crate::tela::Transmissao::enviar_quadro`].
    Quadro(QuadroCodificado),
}

/// O que mudou quando o teto andou.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ajuste {
    /// Nada mudou.
    Igual,
    /// Só o teto de banda mudou, e o codificador continua o mesmo.
    ///
    /// É um `SetOption` e não uma reconstrução, ao contrário do que a voz faz
    /// em `seele_audio::codec::VoiceEncoder::set_bitrate`: aqui refazer o
    /// encoder custaria um quadro-chave inteiro, que são 65 KiB e 446 ms do
    /// orçamento de 1200 kbps.
    TetoNovo {
        /// O teto que passou a valer.
        teto_bps: u32,
    },
    /// A cadência mudou, e a resolução não.
    ///
    /// Variante própria e não um campo em [`Self::TetoNovo`] porque as duas
    /// respondem perguntas diferentes na interface do §5 — «o que está saindo»
    /// tem dois números, e o que muda é quase sempre um só.
    ///
    /// **Baixar a cadência não reabre o fluxo.** Ao contrário da resolução, ela
    /// não vai no cabeçalho de abertura do §3.6, então quem recebe isto não tem
    /// nada a refazer: já está valendo.
    CadenciaNova {
        /// Quantos quadros por segundo passaram a valer.
        quadros_por_segundo: u32,
    },
    /// O degrau de resolução mudou, e o codificador **continua no antigo**.
    ///
    /// A resolução vai no cabeçalho de abertura do fluxo (§3.6), então trocá-la
    /// no meio é reabrir o fluxo com outro cabeçalho — e quem faz isso é o dono
    /// da transmissão. Esta cola avisa e obedece ao teto de banda mesmo assim,
    /// que é a parte que não pode esperar.
    ResolucaoPedida {
        /// O degrau em uso.
        de: Resolucao,
        /// O degrau que o teto de agora compraria.
        para: Resolucao,
        /// O teto que passou a valer.
        teto_bps: u32,
    },
    /// O vídeo parou, com motivo (§3.2).
    Parou(MotivoDeParada),
}

/// O que o teto manda o codificador fazer, sem tocar em codificador nenhum.
///
/// Separado do resto para poder ser conferido sem o módulo do Cisco na
/// máquina — é a decisão inteira, e ela é aritmética.
///
/// `escolha` é a resolução que a pessoa pediu, e ela é **teto** (§5): o degrau
/// que sai daqui é o menor entre o que ela pediu e o que o orçamento compra.
/// `None` quando o teto mandou parar: não há configuração para uma transmissão
/// que não acontece.
#[must_use]
pub fn config_para(
    teto: Teto,
    escolha: Resolucao,
    cadencia: Cadencia,
    prioridade: Prioridade,
) -> Option<ConfigDoCodificador> {
    let Teto::Bps(bps) = teto else { return None };
    let degrau = crate::tela::resolucao_para(bps, prioridade);
    let resolucao = menor_resolucao(degrau, escolha);
    Some(ConfigDoCodificador {
        medidas: None,
        resolucao,
        // **E a cadência cede, que é a outra metade do §2.**
        //
        // A regra é «a resolução segura, o quadro cede», e só a primeira metade
        // estava aqui: a cadência atravessava esta função intacta, fosse qual
        // fosse o orçamento. Funcionava por acidente enquanto o codificador era
        // o do Cisco, que jogava quadro fora sozinho; o codec do sistema não
        // joga, e borra os 30 que recebeu. Ver `tela::cadencia_para`.
        //
        // Depois da resolução e não antes: quantos bits um quadro precisa
        // depende de quantos pixels ele tem, e a resolução que vale é a que
        // acabou de sair do `menor_resolucao`.
        cadencia: crate::tela::cadencia_para(bps, resolucao, prioridade, cadencia),
        teto_bps: teto.bps(),
    })
}

/// Uma transmissão de tela viva, do lado de quem compartilha.
///
/// Guarda o codificador, o teto que está valendo e a escolha da pessoa, e é a
/// única coisa deste crate que conhece os dois lados.
///
/// É `Send` porque o §2 manda o codificador morar numa thread própria, com
/// prioridade abaixo do normal, e **nunca** no runtime que carrega os
/// datagramas de voz. Não é `Sync`, e isso é certo: dois lados codificando no
/// mesmo encoder embaralhariam a predição.
#[derive(Debug)]
pub struct Compartilhamento {
    biblioteca: BibliotecaDeVideo,
    /// Atrás da costura de propósito, e não um [`seele_video::codec::Codificador`] concreto.
    ///
    /// Ver [`CodificaVideo`]: é por aqui que o codificador por hardware entra,
    /// sem que esta cola precise saber qual está armado. Quem escolhe é
    /// [`armar`], num lugar só.
    codificador: Box<dyn CodificaVideo>,
    escolha_de_resolucao: Resolucao,
    tamanho_da_fonte: (usize, usize),
    /// A cadência que a pessoa escolheu, que é **teto e nunca piso** (§5).
    ///
    /// Guardada à parte do codificador de propósito: o codificador carrega a
    /// que **está valendo**, já reduzida pelo orçamento, e ler a escolha dele
    /// faria cada aperto virar o novo máximo — uma catraca que nunca devolve os
    /// 30 quadros depois que a sala esvazia.
    escolha_de_cadencia: Cadencia,
    prioridade: Prioridade,
    teto: Teto,
}

impl Compartilhamento {
    /// Arma o codificador para o teto de agora.
    ///
    /// # Errors
    ///
    /// [`ErroDeCompartilhamento::Parado`] quando o teto disse para não
    /// transmitir — o sinal está crítico ou o que sobrou não sustenta nem o
    /// piso. [`ErroDeCompartilhamento::Video`] quando o OpenH264 recusa a
    /// configuração.
    pub fn abrir(
        biblioteca: BibliotecaDeVideo,
        teto_de_video: &TetoDeVideo,
        faixa: SignalBand,
        escolha_de_resolucao: Resolucao,
        cadencia: Cadencia,
        prioridade: Prioridade,
    ) -> Result<Self, ErroDeCompartilhamento> {
        Self::abrir_para_fonte(
            biblioteca,
            teto_de_video,
            faixa,
            escolha_de_resolucao,
            cadencia,
            prioridade,
            (0, 0),
        )
    }

    /// Arma o encoder na proporção da fonte, com o mesmo orçamento do degrau.
    pub fn abrir_para_fonte(
        biblioteca: BibliotecaDeVideo,
        teto_de_video: &TetoDeVideo,
        faixa: SignalBand,
        escolha_de_resolucao: Resolucao,
        cadencia: Cadencia,
        prioridade: Prioridade,
        tamanho_da_fonte: (usize, usize),
    ) -> Result<Self, ErroDeCompartilhamento> {
        let teto = teto_de_video.teto(faixa);
        let mut config = match (
            teto,
            config_para(teto, escolha_de_resolucao, cadencia, prioridade),
        ) {
            (_, Some(config)) => config,
            (Teto::Parado(motivo), None) => return Err(ErroDeCompartilhamento::Parado(motivo)),
            // `config_para` só devolve `None` para um teto parado, e um teto
            // parado só tem essa forma. Este braço existe porque o compilador
            // não sabe disso e porque um `unwrap` aqui seria proibido pelo
            // `forbid` do workspace — e com razão.
            (Teto::Bps(_), None) => {
                return Err(ErroDeCompartilhamento::Parado(MotivoDeParada::AbaixoDoPiso))
            }
        };
        config.medidas = Some(seele_video::codec::medidas_para(
            config.resolucao,
            tamanho_da_fonte.0,
            tamanho_da_fonte.1,
        ));
        let codificador = armar(&biblioteca, config)?;
        Ok(Self {
            biblioteca,
            codificador,
            escolha_de_resolucao,
            tamanho_da_fonte,
            escolha_de_cadencia: cadencia,
            prioridade,
            teto,
        })
    }

    /// O teto que está valendo.
    #[must_use]
    pub const fn teto(&self) -> Teto {
        self.teto
    }

    /// A resolução com que o codificador está armado — a que **está saindo**, e
    /// não a que foi pedida.
    ///
    /// A diferença é a regra do §5: *a tela não promete a escolha*. Quem mostra
    /// «o que está saindo agora ao lado do que foi pedido» lê este número de um
    /// lado e [`Self::escolha_de_resolucao`] do outro.
    ///
    /// **Deixou de ser `const`** quando o codificador foi para trás da costura,
    /// e o mesmo vale para [`Self::cadencia`] e [`Self::quadros_por_segundo`]:
    /// método de trait não é `const`, e não há como ser enquanto a
    /// implementação for escolhida em tempo de execução — que é o ponto inteiro
    /// de haver costura. Ninguém as chamava em contexto `const`; se chamasse,
    /// isto não compilaria e a troca teria aparecido aqui em vez de em campo.
    #[must_use]
    pub fn resolucao(&self) -> Resolucao {
        self.codificador.resolucao()
    }

    /// Dimensões reais para captura e abertura do fluxo.
    pub fn medidas(&self) -> (usize, usize) {
        self.codificador.medidas()
    }

    /// Qual codificador está armado, pelo nome que a tela mostra. Ver
    /// [`CodificaVideo::nome`].
    ///
    /// Lido **depois de cada armar**, e não uma vez: trocar de degrau refaz o
    /// codificador ([`Self::refazer_com`]), e o do sistema que aceitou 720p
    /// pode recusar 1080p e deixar o de software no lugar.
    #[must_use]
    pub fn codificador(&self) -> &str {
        self.codificador.nome()
    }

    /// A resolução que a pessoa pediu, que é teto e nunca piso (§5).
    #[must_use]
    pub const fn escolha_de_resolucao(&self) -> Resolucao {
        self.escolha_de_resolucao
    }

    /// A cadência com que o codificador está armado.
    ///
    /// Existe porque quem gira o laço precisa dela para saber quanto dormir
    /// entre dois tiques — [`crate::tela::intervalo_de_quadro`] —, e ler isso do
    /// `Arranjo` que abriu a transmissão seria ler a intenção em vez do que o
    /// codificador de fato aceitou.
    #[must_use]
    pub fn cadencia(&self) -> Cadencia {
        self.codificador.cadencia()
    }

    /// Quantos quadros por segundo o codificador está armado para aceitar.
    #[must_use]
    pub fn quadros_por_segundo(&self) -> u32 {
        self.codificador.quadros_por_segundo()
    }

    /// Reage a um teto novo: aplica a banda e diz se o degrau mudou.
    ///
    /// **Isto é o §3.2 e o §5.1 virando código.** O teto muda quando o sinal da
    /// voz cai de faixa e também quando alguém entra ou sai da sala — a perna
    /// de quem hospeda é dividida pelo número de espectadores —, e as duas
    /// coisas chegam aqui pelo mesmo caminho, porque N já está dentro do teto.
    ///
    /// # Errors
    ///
    /// [`ErroDeCompartilhamento::Video`] se o OpenH264 recusar a banda nova.
    /// Um teto que mandou parar **não** é erro: volta como [`Ajuste::Parou`],
    /// porque parar com motivo é uma resposta do produto e não uma falha.
    pub fn ajustar(
        &mut self,
        teto_de_video: &TetoDeVideo,
        faixa: SignalBand,
    ) -> Result<Ajuste, ErroDeCompartilhamento> {
        let novo = teto_de_video.teto(faixa);
        self.teto = novo;
        let bps = match novo {
            Teto::Parado(motivo) => return Ok(Ajuste::Parou(motivo)),
            Teto::Bps(bps) => bps,
        };

        let mudou_a_banda = bps != self.codificador.teto_bps();
        if mudou_a_banda {
            // **O teto passa a aparecer no log**, e é a quarta vez nesta casa que
            // um mecanismo decide e não conta.
            //
            // Ele é quem escolhe entre 540p e 1080p, e nada dele chegava ao
            // arquivo: um relato de «muito pixelada» só podia ser respondido com
            // a resolução armada, que diz o **efeito** e não a causa. Com o
            // número aqui, «ficou em 540p» deixa de ser mistério e vira «a banda
            // medida era esta».
            //
            // Só na mudança, e não a cada tique: a sonda mexe no número o tempo
            // todo, e uma linha por medição afogaria o arquivo. Uma mudança de
            // teto é decisão, não medição.
            tracing::info!(
                de = self.codificador.teto_bps(),
                para = bps,
                "o teto de banda da tela mudou"
            );
            self.codificador.ajustar_teto(bps)?;
        }

        // O eixo entra aqui, e num lugar só: `resolucao_para` é
        // `resolucao_estimada_para` mais um degrau abaixo quando quem
        // compartilha escolheu movimento. A escolha explícita da pessoa continua
        // sendo teto por cima disso — os dois são teto, e manda o menor (§5).
        // O eixo entra aqui, e num lugar só: `resolucao_para` é
        // `resolucao_estimada_para` mais um limiar dobrado quando quem
        // compartilha escolheu movimento. A escolha explícita da pessoa continua
        // sendo teto por cima disso — os dois são teto, e manda o menor (§5).
        let degrau_novo = menor_resolucao(
            crate::tela::resolucao_para(bps, self.prioridade),
            self.escolha_de_resolucao,
        );

        // **A outra metade do §2, no caminho onde o teto de fato anda.**
        //
        // `config_para` já resolve isto ao armar, e era só ali: a sala que
        // cresce chega por aqui, não por lá. Sem estas linhas, seis
        // espectadores numa casa de 6 Mbps derrubavam a resolução para 540p e
        // deixavam a cadência em 30 — dez kbit por quadro, que é o bloco que o
        // relato chama de «pixelado».
        //
        // Contra `degrau_novo` e não contra a resolução armada: os bits que um
        // quadro precisa dependem de quantos pixels ele tem, e o degrau que vai
        // valer é o que acabou de sair.
        let cadencia_alvo =
            crate::tela::cadencia_para(bps, degrau_novo, self.prioridade, self.escolha_de_cadencia);
        let antes = self.codificador.quadros_por_segundo();
        let agora = self.codificador.ajustar_quadros(cadencia_alvo.hz())?;
        let mudou_a_cadencia = agora != antes;
        if mudou_a_cadencia {
            tracing::info!(
                de = antes,
                para = agora,
                teto_bps = bps,
                "a cadência da tela cedeu ao orçamento"
            );
        }

        // A ordem dos três é deliberada: a resolução ganha porque é a única que
        // obriga a reabrir o fluxo, e quem recebe `ResolucaoPedida` vai reler a
        // cadência ao refazer de qualquer forma.
        if degrau_novo != self.codificador.resolucao() {
            return Ok(Ajuste::ResolucaoPedida {
                de: self.codificador.resolucao(),
                para: degrau_novo,
                teto_bps: bps,
            });
        }
        if mudou_a_cadencia {
            return Ok(Ajuste::CadenciaNova {
                quadros_por_segundo: agora,
            });
        }
        if mudou_a_banda {
            return Ok(Ajuste::TetoNovo { teto_bps: bps });
        }
        Ok(Ajuste::Igual)
    }

    /// Refaz o codificador num degrau novo, depois de o fluxo ter sido reaberto.
    ///
    /// Custa um quadro-chave inteiro — 65 KiB, 446 ms do orçamento de 1200 kbps
    /// —, e é por isso que [`Self::ajustar`] não faz isto sozinho: um degrau que
    /// oscila entre dois valores queimaria o orçamento em quadros-chave e não
    /// mostraria tela nenhuma.
    ///
    /// # Errors
    ///
    /// [`ErroDeCompartilhamento::Video`] se o OpenH264 recusar a configuração.
    pub fn refazer_com(&mut self, resolucao: Resolucao) -> Result<(), ErroDeCompartilhamento> {
        let config = ConfigDoCodificador {
            medidas: Some(seele_video::codec::medidas_para(
                resolucao,
                self.tamanho_da_fonte.0,
                self.tamanho_da_fonte.1,
            )),
            resolucao,
            // **A escolha da pessoa, e não a cadência que está valendo.**
            //
            // Este campo é o **máximo** (§5), e o codificador carrega o valor já
            // reduzido pelo orçamento. Passar o reduzido faria cada reabertura
            // de fluxo virar o teto novo — quem escolheu 60 e passou por um
            // aperto nunca mais voltaria a 60, sem ninguém ter revogado a
            // escolha. Uma catraca, e silenciosa.
            cadencia: self.escolha_de_cadencia,
            teto_bps: self.teto.bps(),
        };
        self.codificador = armar(&self.biblioteca, config)?;
        // E o orçamento decide de novo, agora contra o degrau novo: os bits que
        // um quadro precisa dependem de quantos pixels ele tem — 208 k a 1080p
        // contra 52 k a 540p —, então a cadência da resolução velha não serve.
        let alvo = crate::tela::cadencia_para(
            self.teto.bps(),
            resolucao,
            self.prioridade,
            self.escolha_de_cadencia,
        );
        self.codificador.ajustar_quadros(alvo.hz())?;
        Ok(())
    }

    /// Um tique: pega o quadro mais novo da captura e codifica.
    ///
    /// `pedido_de_chave` é o §3.3 — quadro-chave **quando quem recebe pede**, e
    /// não de tempos em tempos.
    ///
    /// # Errors
    ///
    /// [`ErroDeCompartilhamento::Video`] com
    /// `ErroDeVideo::QuadroDeTamanhoErrado` quando a captura entrega um quadro
    /// de outro tamanho — que é o que acontece se alguém trocar o degrau sem
    /// reconfigurar a captura, e é um erro nomeado justamente para não virar um
    /// borrão sem explicação.
    pub fn passo(
        &mut self,
        fonte: &impl FonteDeQuadros,
        pedido_de_chave: bool,
    ) -> Result<Passo, ErroDeCompartilhamento> {
        let nova = fonte.tomar();
        let havia_imagem = nova.is_some();
        // A janela pode parar de mudar antes que a última saída fique pronta.
        match self
            .codificador
            .codificar_ou_colher(nova, pedido_de_chave)?
        {
            Some(codificado) => Ok(Passo::Quadro(codificado)),
            None if havia_imagem => Ok(Passo::PuladoPeloTeto),
            None => Ok(Passo::SemQuadro),
        }
    }
}

/// O som da máquina **menos a árvore do SEELE**, que é o que um monitor
/// compartilhado leva.
///
/// # Por que não o *loopback* da saída inteira
///
/// «Fui compartilhar a tela com um amigo e ele estava escutando a própria voz.»
/// O *loopback* da saída (`laco::CapturaDaSaida`) é tudo o que a máquina toca,
/// e a conversa que o SEELE está tocando está nela: quem compartilhava um
/// monitor devolvia à sala a voz da própria sala. O WASAPI não tem como tirar
/// um processo daquele fluxo; a ativação por processo tem —
/// `PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE`, com o PID deste
/// processo. A árvore inteira sai, e com ela o WebView2, que é filho do SEELE.
///
/// # E quando ela não abre
///
/// Windows anterior à build 20348. **A transmissão sai sem o som do
/// computador**, e não com o da saída inteira: mandar a voz de todo mundo de
/// volta a eles é pior que não mandar som nenhum. A tela já diz isso antes do
/// aperto — `seele_video::exclusao_medida_no_sistema` — e quem quer o som de
/// um jogo compartilha a janela dele.
///
/// **`info!` e não `debug!` no caminho bom.** A pergunta que este log responde é
/// «a transmissão saiu muda por quê», e ela é feita depois do fato, por alguém
/// lendo o arquivo: um caminho bom silencioso não distingue «abriu e não veio
/// som» de «nem abriu».
#[cfg(target_os = "windows")]
fn som_sem_o_seele() -> Option<SomDaTela> {
    let este = std::process::id();
    match seele_audio::laco_por_processo::SomDoPrograma::abrir_tudo_menos(este) {
        Ok(captura) => {
            tracing::info!(
                processo = este,
                "o som desta máquina, sem o SEELE, abriu para a transmissão"
            );
            Some(SomDaTela::DoPrograma(captura))
        }
        Err(erro) => {
            tracing::warn!(
                %erro,
                "não consegui tirar o SEELE do som da máquina; a transmissão sai sem o som do computador"
            );
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Mutex;

    use seele_video::modulo;

    use super::*;
    use crate::tela::{CAMINHO_DA_PROVA_BPS, PISO_DE_BANDA_BPS};

    /// **A sonda parte do caminho que a banda escolhida usa**, e não acima
    /// dele: com 2,79 Mbps escolhidos, o teto da primeira janela é o desta
    /// perna (60% da semente), e a primeira dor já o move. Medido em
    /// 10/11/2026: partindo de 9,3 Mbps, o orçamento só andava na quinta
    /// janela de fila. Sem escolha, ou com uma escolha acima do que a
    /// resolução pede, a semente é a de sempre.
    #[test]
    fn a_sonda_parte_do_caminho_que_a_escolha_usa() {
        let com = |banda_bps| LimitesDeTela {
            banda_bps,
            prioridade: Prioridade::Movimento,
            ..LimitesDeTela::default()
        };
        let inicial = com(None).caminho_inicial_bps();
        assert_eq!(com(None).semente_da_sonda_bps(), inicial);
        assert_eq!(com(Some(50_000_000)).semente_da_sonda_bps(), inicial);

        let escolha = crate::tela::TETO_ESTIMADO_PARA_720P_BPS;
        let semente = com(Some(escolha)).semente_da_sonda_bps();
        assert!(semente < inicial, "{semente} não ficou abaixo de {inicial}");
        // O teto que a sonda semeada dá é exatamente a escolha: a perna é a
        // nossa desde a primeira janela.
        let teto = crate::tela::TetoDeVideo::com_caminho(semente)
            .com_caminho_de_quem_hospeda(50_000_000)
            .com_escolha(Some(escolha))
            .teto(seele_proto::signal::SignalBand::Nominal);
        assert_eq!(teto, crate::tela::Teto::Bps(escolha));
        assert_eq!(
            crate::tela::TetoDeVideo::com_caminho(semente)
                .com_caminho_de_quem_hospeda(50_000_000)
                .teto(seele_proto::signal::SignalBand::Nominal),
            crate::tela::Teto::Bps(escolha),
            "sem a escolha, a perna desta máquina já dá o mesmo teto"
        );
        // A perna de quem hospeda não segue a escolha.
        assert_eq!(com(Some(escolha)).caminho_inicial_bps(), inicial);
    }

    /// **Cada piso compra a resolução que promete.**
    ///
    /// O piso existe para pular a escada, e um piso que não alcança o próprio
    /// degrau não pula nada: quem escolhe 1080p continua em 720p, em silêncio.
    /// Foi o que os 8 000 000 escritos à mão faziam — 4,8 Mbps de teto contra
    /// um limiar de 6,24.
    ///
    /// Irmão de `cada_limiar_compra_a_resolucao_que_promete`, que guarda a
    /// outra ponta da mesma tabela.
    #[test]
    fn cada_piso_inicial_compra_a_resolucao_que_promete() {
        for resolucao in [Resolucao::P540, Resolucao::P720, Resolucao::P1080] {
            let limites = LimitesDeTela {
                resolucao,
                ..LimitesDeTela::default()
            };
            let piso = limites.caminho_inicial_bps();
            let teto = (u64::from(piso) * u64::from(crate::tela::FRACAO_DO_CAMINHO) / 100) as u32;
            assert_eq!(
                crate::tela::resolucao_para(teto, crate::tela::Prioridade::Nitidez),
                resolucao,
                "o piso de {resolucao:?} são {piso} bps, que dão teto de {teto} e \
                 compram outro degrau: quem escolher {resolucao:?} continua no \
                 degrau de baixo, que é o pedido inteiro não atendido"
            );
        }
    }

    #[test]
    fn partida_considera_cadencia_e_prioridade_sem_ignorar_limite_de_banda() {
        for resolucao in [Resolucao::P540, Resolucao::P720, Resolucao::P1080] {
            for prioridade in [Prioridade::Nitidez, Prioridade::Movimento] {
                for cadencia in Cadencia::TODAS {
                    let limites = LimitesDeTela {
                        resolucao,
                        prioridade,
                        cadencia,
                        ..Default::default()
                    };
                    let caminho = limites.caminho_inicial_bps();
                    let teto =
                        TetoDeVideo::com_caminho(caminho).com_caminho_de_quem_hospeda(caminho);
                    let config = config_para(
                        teto.teto(SignalBand::Nominal),
                        resolucao,
                        cadencia,
                        prioridade,
                    )
                    .unwrap();
                    assert_eq!(config.resolucao, resolucao);
                    assert_eq!(config.cadencia, cadencia);
                    assert!(
                        teto.com_escolha(Some(1_200_000))
                            .teto(SignalBand::Nominal)
                            .bps()
                            <= 1_200_000
                    );
                }
            }
        }
    }

    /// A cola arma codificador **só** pela costura.
    ///
    /// Uma costura que alguém pode contornar não é costura: bastaria um
    /// `Codificador::novo` aqui para o codificador por hardware nascer valendo
    /// em metade dos caminhos. O compilador não pega isso — `Box::new` de um
    /// concreto satisfaz `Box<dyn CodificaVideo>` sem reclamar —, então quem
    /// pega é este teste, lendo o próprio arquivo.
    ///
    /// Ler o fonte é o mesmo recurso que `apps/seele-app/tests/frontend.rs` usa
    /// para as regras que não viram tipo. Aqui ele cobre uma invariante de uma
    /// linha e é o único jeito de cobri-la.
    #[test]
    fn a_cola_nao_arma_codificador_por_fora_da_costura() {
        let fonte = include_str!("video.rs");
        // A agulha é montada e não escrita: um literal com a chamada inteira
        // estaria **neste arquivo**, que é o arquivo que o teste lê, e ele
        // falharia sozinho. Foi o que aconteceu na primeira versão.
        let agulha = format!("{}::novo(", "Codificador");
        assert!(
            !fonte.contains(&agulha),
            "`video.rs` voltou a armar um `Codificador` concreto.\n\
             Quem arma é `seele_video::codec::armar`, e é lá que o codificador \
             por hardware entra com queda para o OpenH264: uma chamada direta \
             aqui fica de fora dessa escolha e some do dia da troca."
        );
    }

    /// Uma captura de mentira, para provar a cola sem uma tela na frente.
    ///
    /// A regra do §1 não é imitada aqui de propósito: quem descarta é a
    /// captura de verdade, e uma imitação que descartasse provaria a imitação.
    #[derive(Debug, Default)]
    struct FonteDeMentira {
        quadros: Mutex<Vec<QuadroI420>>,
    }

    impl FonteDeMentira {
        fn com(quadros: Vec<QuadroI420>) -> Self {
            Self {
                quadros: Mutex::new(quadros),
            }
        }
    }

    impl FonteDeQuadros for FonteDeMentira {
        fn tomar(&self) -> Option<QuadroI420> {
            self.quadros.lock().ok()?.pop()
        }
    }

    #[test]
    fn janela_parada_ainda_colhe_a_saida_do_codificador() {
        // Um único quadro da captura, cuja saída só fica pronta no tique
        // seguinte. Não depende da cadência ou do hardware do sistema.
        #[derive(Debug, Default)]
        struct Atrasado(Option<QuadroCodificado>);

        impl CodificaVideo for Atrasado {
            fn nome(&self) -> &str {
                "teste"
            }
            fn resolucao(&self) -> Resolucao {
                Resolucao::P720
            }
            fn cadencia(&self) -> Cadencia {
                Cadencia::Q30
            }
            fn quadros_por_segundo(&self) -> u32 {
                30
            }
            fn teto_bps(&self) -> u32 {
                CAMINHO_DA_PROVA_BPS
            }
            fn ajustar_teto(&mut self, _: u32) -> Result<(), ErroDeVideo> {
                Ok(())
            }
            fn ajustar_quadros(&mut self, hz: u32) -> Result<u32, ErroDeVideo> {
                Ok(hz)
            }

            fn codificar(
                &mut self,
                _: &QuadroI420,
                chave: bool,
            ) -> Result<Option<QuadroCodificado>, ErroDeVideo> {
                self.0 = Some(QuadroCodificado {
                    bytes: vec![42],
                    chave,
                });
                Ok(None)
            }

            fn codificar_ou_colher(
                &mut self,
                nova: Option<QuadroI420>,
                chave: bool,
            ) -> Result<Option<QuadroCodificado>, ErroDeVideo> {
                match nova {
                    Some(imagem) => self.codificar(&imagem, chave),
                    None => Ok(self.0.take()),
                }
            }
        }

        let Some(biblioteca) = biblioteca() else {
            return;
        };
        let mut tela = Compartilhamento {
            biblioteca,
            codificador: Box::new(Atrasado::default()),
            escolha_de_resolucao: Resolucao::P720,
            tamanho_da_fonte: (1280, 720),
            escolha_de_cadencia: Cadencia::Q30,
            prioridade: Prioridade::Nitidez,
            teto: TetoDeVideo::com_caminho(CAMINHO_DA_PROVA_BPS).teto(SignalBand::Nominal),
        };
        let fonte = FonteDeMentira::com(vec![quadro(Resolucao::P720, 8)]);
        assert!(!matches!(
            tela.passo(&fonte, true).unwrap(),
            Passo::Quadro(_)
        ));
        assert_eq!(
            tela.passo(&fonte, false).unwrap(),
            Passo::Quadro(QuadroCodificado {
                bytes: vec![42],
                chave: true
            })
        );
        assert_eq!(tela.passo(&fonte, false).unwrap(), Passo::SemQuadro);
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
    /// `seele-video/tests/ida_e_volta.rs`: o módulo do Cisco não pode morar
    /// neste repositório, e um teste que o exigisse seria vermelho em toda
    /// máquina limpa — um teste sempre vermelho é um teste que todo mundo
    /// aprende a ignorar.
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

    /// Um quadro com bordas duras, que é o conteúdo caro de uma tela de
    /// trabalho. Um quadro chapado sairia com trinta bytes e não provaria nada.
    fn quadro(resolucao: Resolucao, passo: usize) -> QuadroI420 {
        let (largura, altura) = (resolucao.largura(), resolucao.altura());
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

    #[test]
    fn o_teto_decide_a_configuracao_do_codificador_sem_precisar_de_codificador() {
        // A decisão inteira é aritmética, e esta é ela: o degrau sai do teto
        // (§5.1) e a escolha da pessoa fica por cima como teto (§5).
        // **Oito megabits, e eram quatro.** O número subiu com a régua e não
        // com a intenção: 4 Mbps compravam 1080p quando o limiar era 1,5 Mbps,
        // e não compram agora que ele é bits por pixel — 1080p a 4 Mbps e 30
        // quadros são 0,064 bpp. Oito é o teto que o produto pede, e o que ele
        // compra é o que este teste passa a prender.
        let fibra = Teto::Bps(8_000_000);
        let config = config_para(fibra, Resolucao::P1080, Cadencia::Q30, Prioridade::Nitidez)
            .expect("um teto de 8 Mbps compra alguma coisa");
        assert_eq!(config.resolucao, Resolucao::P1080);
        assert_eq!(config.teto_bps, 8_000_000);

        // A mesma fibra, com quem escolheu 540p: continua 540p.
        let modesto = config_para(fibra, Resolucao::P540, Cadencia::Q8, Prioridade::Nitidez)
            .expect("um teto de 8 Mbps compra alguma coisa");
        assert_eq!(modesto.resolucao, Resolucao::P540);
        assert_eq!(modesto.cadencia, Cadencia::Q8);

        // E o teto apertado não obedece a quem pediu 1080p.
        let apertado = config_para(
            Teto::Bps(500_000),
            Resolucao::P1080,
            Cadencia::Q30,
            Prioridade::Nitidez,
        )
        .expect("500 kbps ainda compram 540p");
        assert_eq!(apertado.resolucao, Resolucao::P540);

        // Parado não tem configuração: não há como armar um codificador para
        // uma transmissão que o §3.2 acabou de recusar.
        assert!(config_para(
            Teto::Parado(MotivoDeParada::SinalCritico),
            Resolucao::P720,
            Cadencia::Q30,
            Prioridade::Nitidez,
        )
        .is_none());
    }

    #[test]
    fn a_sala_que_cresce_faz_o_quadro_ceder_e_nao_so_a_resolucao() {
        // O §2: «a resolução segura, o quadro cede». `config_para` já cumpre isso
        // ao armar; este teste é a mesma regra no caminho onde o teto de fato
        // anda, que é alguém entrando na sala (§5.1) — e ali só a resolução
        // cedia.
        let Some(biblioteca) = biblioteca() else {
            return;
        };

        // Uma casa que hospeda com 6 Mbps de subida: 3,6 Mbps de teto sozinha,
        // que a régua compra como 720p a 30 quadros.
        let sozinho = TetoDeVideo::com_caminho(6_000_000)
            .com_caminho_de_quem_hospeda(6_000_000)
            .com_espectadores(1);
        let mut compartilhamento = Compartilhamento::abrir(
            biblioteca,
            &sozinho,
            SignalBand::Nominal,
            Resolucao::P1080,
            Cadencia::Q30,
            Prioridade::Nitidez,
        )
        .expect("armar o codificador com 3,6 Mbps de teto");
        assert_eq!(compartilhamento.resolucao(), Resolucao::P720);
        assert_eq!(compartilhamento.quadros_por_segundo(), 30);

        // Seis pessoas assistindo: 3,6 Mbps ÷ 6 = 600 kbps. Abaixo do limiar de
        // 720p, então o degrau é 540p; e 600 000 ÷ 52 000 = 11, que compra 8
        // quadros e não 30.
        let a_seis = sozinho.com_espectadores(6);
        assert_eq!(
            compartilhamento
                .ajustar(&a_seis, SignalBand::Nominal)
                .expect("baixar a banda do codificador"),
            Ajuste::ResolucaoPedida {
                de: Resolucao::P720,
                para: Resolucao::P540,
                teto_bps: 600_000,
            },
            "a resolução continua sendo a notícia maior: é ela que reabre o fluxo"
        );

        // **E o quadro cedeu junto, sem esperar a reabertura.** Baixar a
        // cadência não custa quadro-chave e não vai no cabeçalho do §3.6, então
        // não há razão para ela esperar o degrau.
        assert_eq!(
            compartilhamento.quadros_por_segundo(),
            8,
            "a sala cresceu, a resolução cedeu e o quadro ficou em 30: são 10 kbit \
             por quadro, que é o bloco que o relato chama de «pixelado»"
        );
    }

    #[test]
    fn a_cadencia_volta_quando_a_sala_esvazia() {
        // O contrário do teste acima, e ele existe porque um ajuste que só desce
        // é uma catraca: quem saísse da sala deixaria todo mundo a 8 quadros
        // para sempre. A escolha da pessoa é teto (§5) e continua alcançável.
        let Some(biblioteca) = biblioteca() else {
            return;
        };
        let sozinho = TetoDeVideo::com_caminho(6_000_000)
            .com_caminho_de_quem_hospeda(6_000_000)
            .com_espectadores(1);
        let mut compartilhamento = Compartilhamento::abrir(
            biblioteca,
            &sozinho,
            SignalBand::Nominal,
            Resolucao::P1080,
            Cadencia::Q30,
            Prioridade::Nitidez,
        )
        .expect("armar o codificador");

        let _ = compartilhamento
            .ajustar(&sozinho.com_espectadores(6), SignalBand::Nominal)
            .expect("apertar");
        assert_eq!(compartilhamento.quadros_por_segundo(), 8);

        // A sala esvazia. O codificador continua armado em 720p — ninguém
        // reabriu o fluxo —, então o degrau não muda e a notícia é a cadência.
        assert_eq!(
            compartilhamento
                .ajustar(&sozinho, SignalBand::Nominal)
                .expect("afrouxar"),
            Ajuste::CadenciaNova {
                quadros_por_segundo: 30
            }
        );
        assert_eq!(compartilhamento.quadros_por_segundo(), 30);
    }

    #[test]
    fn refazer_o_degrau_recalcula_a_cadencia_para_o_degrau_novo() {
        // **`refazer_com` arma um codificador do zero**, e um codificador recém-
        // armado mira `config.cadencia.hz()` — o máximo. Sem recalcular, toda
        // troca de degrau devolvia a cadência ao topo, mesmo com o orçamento
        // pagando um oitavo dela, e ela só voltava a ceder no `ajustar`
        // seguinte. Entre um e outro, o codec do sistema entrega 30 quadros
        // borrados de um orçamento que compra 8 nítidos.
        let Some(biblioteca) = biblioteca() else {
            return;
        };
        let sozinho = TetoDeVideo::com_caminho(6_000_000)
            .com_caminho_de_quem_hospeda(6_000_000)
            .com_espectadores(1);
        let mut compartilhamento = Compartilhamento::abrir(
            biblioteca,
            &sozinho,
            SignalBand::Nominal,
            Resolucao::P1080,
            Cadencia::Q30,
            Prioridade::Nitidez,
        )
        .expect("armar o codificador");

        let _ = compartilhamento
            .ajustar(&sozinho.com_espectadores(6), SignalBand::Nominal)
            .expect("apertar");
        compartilhamento
            .refazer_com(Resolucao::P540)
            .expect("refazer em 540p");

        assert_eq!(compartilhamento.resolucao(), Resolucao::P540);
        assert_eq!(
            compartilhamento.quadros_por_segundo(),
            8,
            "refazer o degrau devolveu a cadência ao máximo que a pessoa escolheu, \
             ignorando o orçamento que a pôs em 8"
        );

        // E a escolha continua sendo alcançável: 30 é teto, não foi revogado.
        let _ = compartilhamento
            .ajustar(&sozinho, SignalBand::Nominal)
            .expect("afrouxar");
        assert_eq!(compartilhamento.quadros_por_segundo(), 30);
    }

    #[test]
    fn a_sala_que_cresce_aperta_o_codificador_e_nao_a_voz() {
        // O caminho completo do §5.1, e é o que esta cola existe para fazer:
        // alguém entra na sala → a perna de quem hospeda é dividida por mais um
        // → o teto cai → o codificador obedece. Sem o codificador na mão o
        // teste ainda prova a metade que decide.
        let Some(biblioteca) = biblioteca() else {
            return;
        };

        // Uma casa que hospeda com 30 Mbps de subida, sozinha na sala.
        //
        // **Eram 6 Mbps**, e o número subiu com a régua e não com a intenção: a
        // forma que este teste prova é a escada de três degraus do §5.1 — o
        // primeiro compra o topo, o segundo só baixa a banda, o terceiro derruba
        // o degrau. Com os limiares em bits por pixel, 6 Mbps já entram abaixo
        // de 1080p e a escada perderia os dois primeiros degraus.
        let sozinho = TetoDeVideo::com_caminho(30_000_000)
            .com_caminho_de_quem_hospeda(30_000_000)
            .com_espectadores(1);
        let mut compartilhamento = Compartilhamento::abrir(
            biblioteca,
            &sozinho,
            SignalBand::Nominal,
            Resolucao::P1080,
            Cadencia::Q30,
            Prioridade::Nitidez,
        )
        .expect("armar o codificador com 18 Mbps de teto");
        assert_eq!(compartilhamento.resolucao(), Resolucao::P1080);
        assert_eq!(compartilhamento.teto(), Teto::Bps(18_000_000));

        // Entra a segunda pessoa: 18 Mbps ÷ 2 = 9, que ainda compra 1080p.
        let a_dois = sozinho.com_espectadores(2);
        assert_eq!(
            compartilhamento
                .ajustar(&a_dois, SignalBand::Nominal)
                .expect("baixar a banda do codificador"),
            Ajuste::TetoNovo {
                teto_bps: 9_000_000
            }
        );
        assert_eq!(compartilhamento.resolucao(), Resolucao::P1080);

        // Entra a terceira: 6 Mbps, um fio abaixo do limiar de 1080p, e aí o
        // degrau cai.
        let a_tres = sozinho.com_espectadores(3);
        assert_eq!(
            compartilhamento
                .ajustar(&a_tres, SignalBand::Nominal)
                .expect("baixar a banda do codificador"),
            Ajuste::ResolucaoPedida {
                de: Resolucao::P1080,
                para: Resolucao::P720,
                teto_bps: 6_000_000,
            }
        );
        // E o codificador **continua** em 1080p até alguém reabrir o fluxo: a
        // resolução mora no cabeçalho de abertura (§3.6), e trocá-la por baixo
        // faria quem recebe decodificar lixo.
        assert_eq!(compartilhamento.resolucao(), Resolucao::P1080);

        compartilhamento
            .refazer_com(Resolucao::P720)
            .expect("refazer o codificador em 720p");
        assert_eq!(compartilhamento.resolucao(), Resolucao::P720);

        // E a voz nunca cedeu: os 40% da subida desta casa continuam de pé em
        // toda a escada acima.
        for espectadores in [1, 2, 3] {
            assert_eq!(
                sozinho.com_espectadores(espectadores).reserva_da_voz(),
                12_000_000
            );
        }
    }

    #[test]
    fn a_cola_vai_da_captura_ao_quadro_codificado() {
        let Some(biblioteca) = biblioteca() else {
            return;
        };

        let teto = TetoDeVideo::com_caminho(CAMINHO_DA_PROVA_BPS);
        let mut compartilhamento = Compartilhamento::abrir(
            biblioteca,
            &teto,
            SignalBand::Nominal,
            Resolucao::P720,
            Cadencia::Q30,
            Prioridade::Nitidez,
        )
        .expect("armar o codificador no cano da prova");

        // Uma captura sem quadro novo não é uma captura morta (§ a WGC só
        // entrega quando a tela muda).
        let vazia = FonteDeMentira::default();
        assert_eq!(
            compartilhamento
                .passo(&vazia, false)
                .expect("um tique sem quadro"),
            Passo::SemQuadro
        );

        // E com quadro, sai H.264 de verdade: o primeiro é chave, com SPS e PPS
        // na frente, que é o que faz quem recebe conseguir abrir o fluxo.
        // **Da resolução que o codificador armou, e não de uma escrita à mão.**
        // O degrau sai da régua de `crate::tela`, e prender 720p aqui faz este
        // teste — que é sobre a cola ir da captura ao quadro codificado —
        // reprovar toda vez que a régua muda, com um erro que fala de tamanho de
        // quadro e não da coisa que ele prova.
        let degrau = compartilhamento.resolucao();
        let fonte = FonteDeMentira::com(vec![quadro(degrau, 0)]);
        let passo = compartilhamento
            .passo(&fonte, true)
            .expect("codificar o primeiro quadro");
        // Só no Windows o MFT pode anunciar a saída depois da entrega.
        // Mesma captura, até vinte tiques no total, sem injetar outra imagem.
        #[cfg(windows)]
        let passo = {
            let mut atual = passo;
            for _ in 1..20 {
                if matches!(atual, Passo::Quadro(_)) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_secs_f64(1.0 / 30.0));
                atual = compartilhamento
                    .passo(&fonte, true)
                    .expect("colher o primeiro quadro");
            }
            atual
        };
        let Passo::Quadro(primeiro) = passo else {
            panic!("o primeiro quadro tinha de sair, e sair como chave");
        };
        assert!(primeiro.chave, "o primeiro quadro de um fluxo é chave");
        assert!(
            primeiro.bytes.starts_with(&[0, 0, 0, 1]),
            "Annex-B começa com um código de início"
        );
        assert!(!primeiro.bytes.is_empty());
    }

    #[test]
    fn um_teto_parado_nao_arma_codificador_nenhum() {
        let Some(biblioteca) = biblioteca() else {
            return;
        };
        // §3.2: quem para é o vídeo, com motivo. Armar um codificador para
        // depois não usá-lo seria gastar memória para dizer «não».
        let teto = TetoDeVideo::com_caminho(PISO_DE_BANDA_BPS);
        let erro = Compartilhamento::abrir(
            biblioteca,
            &teto,
            SignalBand::Nominal,
            Resolucao::P720,
            Cadencia::Q30,
            Prioridade::Nitidez,
        )
        .expect_err("120 kbps estão abaixo do piso");
        assert!(matches!(
            erro,
            ErroDeCompartilhamento::Parado(MotivoDeParada::AbaixoDoPiso)
        ));
    }
}

#[cfg(test)]
mod a_memoria_do_pedido_de_tela {
    use super::*;

    /// **O laço da 1.0.0** (relato do dono em 13/11/2026: «não habilita nunca,
    /// fica num loop infinito»): o pedido voltava negado, a consulta seguinte
    /// dizia «ainda não perguntada» por cima, e a caixa de compartilhar
    /// oferecia o mesmo pedido de novo, sem fim. Depois de um pedido negado, a
    /// consulta desta execução diz `Negada`, que é a resposta com saída.
    #[test]
    fn a_consulta_depois_de_um_pedido_negado_diz_negada_e_nao_ainda_nao_perguntada() {
        let memoria = MemoriaDoPedidoDeTela::nova();
        assert_eq!(
            memoria.consultar(false),
            PermissaoDeTela::NaoPerguntada,
            "uma consulta que nunca pediu não pode afirmar que foi negada"
        );
        assert_eq!(memoria.anotar_o_pedido(false), PermissaoDeTela::Negada);
        for volta in 0..3 {
            assert_eq!(
                memoria.consultar(false),
                PermissaoDeTela::Negada,
                "a consulta {volta} depois do pedido negado voltou a dizer que ninguém pediu: \
                 é o laço da 1.0.0"
            );
        }
    }

    /// Concedida vence a memória, nos dois sentidos: o sistema que passou a
    /// deixar é lido como deixando, e um pedido atendido apaga o não de antes.
    #[test]
    fn a_concessao_vence_o_nao_que_ficou_guardado() {
        let memoria = MemoriaDoPedidoDeTela::nova();
        assert_eq!(memoria.anotar_o_pedido(false), PermissaoDeTela::Negada);
        assert_eq!(memoria.consultar(true), PermissaoDeTela::Concedida);
        assert_eq!(memoria.anotar_o_pedido(true), PermissaoDeTela::Concedida);
        assert_eq!(
            memoria.consultar(false),
            PermissaoDeTela::NaoPerguntada,
            "depois de um pedido atendido, o não antigo continuou guardado"
        );
    }
}

#[cfg(test)]
mod erro_de_captura_por_medidas {
    use super::*;
    #[test]
    fn a_recusa_nomeia_as_dimensoes_efetivas_e_preserva_o_construtor_antigo() {
        let vertical = CapturaRecusou::com_medidas((720, 1280), "driver recusou");
        assert_eq!((vertical.largura, vertical.altura), (720, 1280));
        assert!(vertical.to_string().contains("720×1280"));
        let antiga = CapturaRecusou::nova(Resolucao::P720, "driver recusou");
        assert_eq!((antiga.largura, antiga.altura), (1280, 720));
    }
}

#[cfg(test)]
mod a_vaga_da_previa {
    use super::{medidas_da_previa, Olhada, VagaDePrevia, LADO_DA_PREVIA};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    /// Uma captura de mentira que conta quantas estão abertas ao mesmo tempo.
    struct Aberta(Arc<AtomicUsize>);
    impl Drop for Aberta {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::SeqCst);
        }
    }

    #[test]
    fn nunca_ha_duas_previas_vivas() {
        let vaga = Arc::new(VagaDePrevia::nova());
        let vivas = Arc::new(AtomicUsize::new(0));
        let maior = Arc::new(AtomicUsize::new(0));
        let linhas: Vec<_> = (0..8)
            .map(|_| {
                let (vaga, vivas, maior) = (vaga.clone(), vivas.clone(), maior.clone());
                std::thread::spawn(move || {
                    vaga.tirar(
                        Duration::from_millis(80),
                        || {
                            let agora = vivas.fetch_add(1, Ordering::SeqCst) + 1;
                            maior.fetch_max(agora, Ordering::SeqCst);
                            std::thread::sleep(Duration::from_millis(5));
                            Ok(Aberta(vivas.clone()))
                        },
                        |_| Olhada::<()>::Ainda,
                    )
                })
            })
            .collect();
        for linha in linhas {
            assert!(linha.join().expect("a linha terminou").is_none());
        }
        assert_eq!(
            maior.load(Ordering::SeqCst),
            1,
            "duas prévias abertas juntas"
        );
        assert_eq!(vivas.load(Ordering::SeqCst), 0, "sobrou captura aberta");
    }

    #[test]
    fn cancelar_tira_a_previa_que_espera_quadro_sem_esperar_o_prazo() {
        let vaga = Arc::new(VagaDePrevia::nova());
        let vivas = Arc::new(AtomicUsize::new(0));
        let (v, c) = (vaga.clone(), vivas.clone());
        let linha = std::thread::spawn(move || {
            v.tirar(
                Duration::from_secs(30),
                || {
                    c.fetch_add(1, Ordering::SeqCst);
                    Ok(Aberta(c.clone()))
                },
                |_| Olhada::<()>::Ainda,
            )
        });
        while vivas.load(Ordering::SeqCst) == 0 {
            std::thread::sleep(Duration::from_millis(1));
        }
        let antes = Instant::now();
        vaga.cancelar();
        assert!(linha.join().expect("a linha terminou").is_none());
        assert!(
            antes.elapsed() < Duration::from_secs(1),
            "o cancelar esperou {:?}",
            antes.elapsed()
        );
        assert_eq!(vivas.load(Ordering::SeqCst), 0, "a captura não fechou");
    }

    #[test]
    fn a_pedida_depois_tira_a_vez_da_anterior() {
        let vaga = Arc::new(VagaDePrevia::nova());
        let vivas = Arc::new(AtomicUsize::new(0));
        let (v, c) = (vaga.clone(), vivas.clone());
        let anterior = std::thread::spawn(move || {
            v.tirar(
                Duration::from_secs(30),
                || {
                    c.fetch_add(1, Ordering::SeqCst);
                    Ok(Aberta(c.clone()))
                },
                |_| Olhada::<u8>::Ainda,
            )
        });
        while vivas.load(Ordering::SeqCst) == 0 {
            std::thread::sleep(Duration::from_millis(1));
        }
        let agora = vaga.tirar(Duration::from_secs(1), || Ok(()), |()| Olhada::Veio(7_u8));
        assert_eq!(agora, Some(7));
        assert!(anterior.join().expect("a linha terminou").is_none());
        assert_eq!(vivas.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn a_previa_que_nao_vem_desiste_no_prazo() {
        let vaga = VagaDePrevia::nova();
        let antes = Instant::now();
        let veio = vaga.tirar(
            Duration::from_millis(60),
            || Ok(()),
            |()| Olhada::<()>::Ainda,
        );
        assert!(veio.is_none());
        assert!(antes.elapsed() < Duration::from_millis(500));
        // E a vaga fica livre para a próxima.
        assert_eq!(
            vaga.tirar(Duration::from_millis(60), || Ok(()), |()| Olhada::Veio(1)),
            Some(1)
        );
    }

    #[test]
    fn a_captura_da_previa_e_pequena_e_par() {
        for (largura, altura) in [
            (3840, 2160),
            (2560, 1440),
            (1920, 1080),
            (1000, 3000),
            (7, 5),
            (0, 0),
        ] {
            let (l, a) = medidas_da_previa(largura, altura);
            assert!(
                l >= 2 && a >= 2 && l % 2 == 0 && a % 2 == 0,
                "{largura}×{altura} → {l}×{a}"
            );
            assert!(
                l <= LADO_DA_PREVIA * 2 && a <= LADO_DA_PREVIA * 2,
                "{largura}×{altura} → {l}×{a}"
            );
            assert!(
                l * a <= 960 * 540,
                "{largura}×{altura} → {l}×{a} passa do degrau de 540p"
            );
        }
        assert_eq!(medidas_da_previa(3840, 2160), (640, 360));
    }
}

/// **As janelas do Mac na lista, com tamanho e sem o que não é janela** (achado de
/// 21/12: a caixa não mostrava janela nenhuma desde a 0.13, porque a lista as
/// mandava com tamanho zero e a casca tira as de tamanho zero).
///
/// Medição na máquina de verdade, e por isso ignorada: precisa da permissão de
/// gravar a tela e de janelas abertas.
#[cfg(all(test, target_os = "macos"))]
mod as_janelas_do_mac {
    use super::fontes_de_tela;

    #[test]
    #[ignore = "medição: precisa da permissão de gravar a tela e de janelas abertas"]
    fn a_lista_do_mac_traz_janelas_com_tamanho_e_sem_o_que_nao_e_janela() {
        let lista = fontes_de_tela().expect("a lista de fontes");
        let janelas: Vec<_> = lista.iter().filter(|f| !f.monitor()).collect();
        for janela in &janelas {
            let (camada, na_tela) = match &*janela.alvo {
                seele_video::captura::macos::Fonte::Janela { alvo, .. } => {
                    (alvo.window_layer(), alvo.is_on_screen())
                }
                seele_video::captura::macos::Fonte::Monitor { .. } => (0, true),
            };
            println!(
                "  janela: {} · {}×{} · camada {camada} · na tela {na_tela}",
                janela.rotulo(),
                janela.largura(),
                janela.altura()
            );
        }
        let com_tamanho = janelas
            .iter()
            .filter(|j| j.largura() > 0 && j.altura() > 0)
            .count();
        println!("  {} janelas, {com_tamanho} com tamanho", janelas.len());
        assert!(
            com_tamanho > 0,
            "nenhuma janela com tamanho: a caixa não mostra nenhuma"
        );

        // A prévia e a captura não saem daqui: a foto do sistema e o fluxo da
        // ScreenCaptureKit exigem a sessão gráfica de um app, e num binário de
        // teste o CoreGraphics aborta (`CGS_REQUIRE_INIT`). As duas são
        // provadas no app de desenvolvimento.
        assert!(
            janelas.iter().all(|j| super::tamanho_de_janela_de_verdade(
                j.largura() as usize,
                j.altura() as usize
            )),
            "uma janela menor que o piso entrou na lista"
        );
    }
}
