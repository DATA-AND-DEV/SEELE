//! H.264 baseline pelo OpenH264, configurado como o §2 e o §5 decidiram, e
//! nada além disso.
//!
//! # As escolhas, e por que cada uma
//!
//! | | de onde vem | por quê |
//! |---|---|---|
//! | CAVLC, ou seja perfil baseline | §2 | é o único perfil que o OpenH264 codifica, e é o que o navegador e o telefone falam sem tradução |
//! | modo de taxa por **bitrate** | §3.2 | o vídeo tem teto; o encoder que interessa é o que respeita um teto |
//! | **uma fatia, uma thread** | `spikes/tela-no-codec` | quatro fatias dão 2,4× de quadros por 2,5× de CPU e sobem o descarte de 16,2% para 23,9% |
//! | quadro-chave **sob demanda** | §3.3 | numa conversa entre dois pares não há quem entre no meio da transmissão |
//! | resolução escolhida, quadro cede | §2 | texto continua legível a 8 quadros e vira borrão se a resolução baixar |
//!
//! # O que o encoder faz sozinho, e o que ele não faz
//!
//! [`Codificador::codificar`] é síncrono: entra um quadro, sai um quadro, e ele
//! volta quando terminou. **Ele não enfileira e não descarta por falta de
//! tempo** — não tem fila, não tem thread interna e não sabe que existe um
//! relógio. Quem decide o que fazer com um quadro que chegou enquanto o
//! anterior era codificado é quem captura, e a regra do §1 é descartar o velho.
//!
//! A única coisa que ele faz por conta própria é pular quadro por **falta de
//! bits**, e isso aparece como `Ok(None)`. Não é erro e não pode ser tratado
//! como perda: no teto de 1200 kbps que a voz permite são 16% dos quadros em
//! 1080p e 11% em 720p, medidos. É exatamente o caso para o qual o §5 obriga a
//! interface a mostrar o que está saindo ao lado do que foi pedido.

use std::num::NonZeroUsize;

use shiguredo_openh264::{
    Decoder, EncodeOptions, EncodedFrame, Encoder, EncoderConfig, EntropyCodingMode, FrameType,
    RateControlMode, SliceMode,
};

use crate::erro::ErroDeVideo;
use crate::modulo::BibliotecaDeVideo;

/// O piso da faixa automática de quadros por segundo (§2).
///
/// **Não é uma opção de interface.** O §5 é explícito: o menor que se oferece a
/// escolher é 8, porque «texto continua legível a 8 quadros»; escolher 5 seria
/// escolher desistir, e desistir é o que o sistema faz sozinho, com motivo
/// enumerado, quando nem o piso se sustenta.
pub const PISO_DE_QUADROS: u32 = 5;

/// O único teto de banda que alguém mediu, em bits por segundo.
///
/// **Não é configuração**, e pôr este número num arquivo de ajustes seria trair
/// o §3.2: o teto do vídeo é uma **fração do caminho medido** — 60% —, pendurada
/// no sinal que a voz já calcula (ADR 0024), e não um valor fixo. Ele está aqui
/// porque é o teto sob o qual as duas provas rodaram, e porque um padrão
/// precisa existir antes de haver medida do caminho.
///
/// A lista de tetos que a interface vai oferecer continua **em aberto**: o §5
/// fecha as resoluções e os quadros e diz, com todas as letras, que fixar as
/// bandas exige medir quanto o caminho aguenta — a pergunta 2 do §8.
///
/// O número mora em `seele_proto::degraus`, onde o navegador também o lê.
pub const TETO_DA_PROVA_BPS: u32 = seele_proto::degraus::TETO_DA_PROVA_BPS;

/// As três resoluções que o §5 fechou, depois de `spikes/tela-no-codec` medir.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Resolucao {
    /// 960×540. O piso da lista.
    ///
    /// Abaixo dele o encoder deixa de conseguir gastar o orçamento — 360p rende
    /// 416 kbps dos 1200 disponíveis —, e aí baixar a resolução torra nitidez
    /// sem devolver nada. Quem quer gastar menos internet mexe no teto de banda,
    /// que é o controle desenhado para isso.
    P540,
    /// 1280×720. O padrão.
    #[default]
    P720,
    /// 1920×1080.
    ///
    /// Entra por medida: custa 0,073 de um núcleo no M5 Pro e 0,105 no Ryzen a
    /// 30 quadros. E entra com o que a mesma medida diz — no teto de 1200 kbps o
    /// próprio controle de taxa descarta 16% dos quadros.
    P1080,
}

impl Resolucao {
    /// As três, da menor para a maior. **Não há uma quarta**: o §6 item 10
    /// mantém fora tudo acima de 1080p, e a medida não mudou isso.
    pub const TODAS: [Self; 3] = [Self::P540, Self::P720, Self::P1080];

    /// O degrau em (largura, altura), lido da tabela que o navegador também lê
    /// (`seele_proto::degraus::DEGRAUS`), na mesma ordem de [`Self::TODAS`].
    const fn medidas(self) -> (u32, u32) {
        let [p540, p720, p1080] = seele_proto::degraus::DEGRAUS;
        match self {
            Self::P540 => p540,
            Self::P720 => p720,
            Self::P1080 => p1080,
        }
    }

    /// Largura em pixels.
    #[must_use]
    pub const fn largura(self) -> usize {
        self.medidas().0 as usize
    }

    /// Altura em pixels.
    #[must_use]
    pub const fn altura(self) -> usize {
        self.medidas().1 as usize
    }

    /// O degrau que uma altura máxima escolhida dá: **para baixo, sempre**, e
    /// nunca abaixo do piso (`seele_proto::degraus::indice_do_degrau`, a mesma
    /// regra do navegador).
    #[must_use]
    pub fn ate(altura_maxima: u32) -> Self {
        match seele_proto::degraus::indice_do_degrau(altura_maxima) {
            0 => Self::P540,
            1 => Self::P720,
            _ => Self::P1080,
        }
    }
}

/// As medidas que um degrau ganha quando a tela não é 16:9.
///
/// # O defeito que isto existe para nomear
///
/// Os três degraus do §5 são todos 16:9. Uma tela de MacBook é **3024 × 1964**,
/// ou seja 1,54:1, e a captura do macOS pede `preserves_aspect_ratio` com
/// `scales_to_fit` — então o conteúdo entra deitado e o resto vira tarja:
///
/// | degrau pedido | o que a tela do Mac ocupa | tarja |
/// |---|---|---|
/// | 1280 × 720 | **1108** × 720 | 13,4% da largura |
/// | 1920 × 1080 | **1663** × 1080 | 13,4% |
///
/// A tarja é preta e quase não custa bits — isso o código já sabia. O que ela
/// custa e ninguém contava é **resolução**: o produto anuncia 720p e entrega
/// 1108 pixels de largura de conteúdo, 13% menos detalhe horizontal que a mesma
/// transmissão feita de um monitor 16:9. É por isso que uma live feita do Mac
/// sai visivelmente mais mole que a mesma live feita do Windows.
///
/// # O que esta função devolve
///
/// As medidas na proporção da fonte com **até o orçamento de pixels do
/// degrau**, sem tarjas. O limite de 1920 por lado também vale: uma fonte muito
/// larga ou alta usa menos área para continuar cabendo no protocolo.
///
/// Ambas pares, que é o que o 4:2:0 exige: um plano de croma tem metade de cada
/// lado, e lado ímpar não tem metade inteira.
///
/// Ver `as_medidas_seguem_a_proporcao_da_fonte` para o que ela devolve numa tela
/// de MacBook. **Sem exemplo no doc**, e não por preguiça: um doctest deste
/// crate não linka — o `build.rs` do `screencapturekit` publica o rpath do Swift
/// por `cargo:rustc-link-arg`, o Cargo o ignora vindo de dependência, e o
/// `.cargo/config.toml` que conserta isso não alcança doctests.
#[must_use]
pub fn medidas_para(
    degrau: Resolucao,
    fonte_largura: usize,
    fonte_altura: usize,
) -> (usize, usize) {
    // A conta mora em `seele_proto::degraus`, onde o navegador também a lê.
    // Uma fonte sem lado não tem proporção: fica o degrau, que é o que a lista
    // do §5 promete e o que todo teste deste crate espera.
    let lado = |valor: usize| u32::try_from(valor).unwrap_or(u32::MAX);
    let (largura, altura) = seele_proto::degraus::medidas_para(
        (lado(degrau.largura()), lado(degrau.altura())),
        lado(fonte_largura),
        lado(fonte_altura),
    );
    (largura as usize, altura as usize)
}

const fn degrau_maximo_lado() -> usize {
    Resolucao::P1080.largura()
}

/// Os três tetos de quadros por segundo que o §5 fechou.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Cadencia {
    /// 8 por segundo, o menor que se oferece — o número que o §2 nomeia como o
    /// ponto em que texto ainda se lê.
    Q8,
    /// 15 por segundo.
    Q15,
    /// 30 por segundo. **O padrão**, e continua sendo.
    #[default]
    Q30,
    /// 60 por segundo, para quem está mostrando movimento.
    ///
    /// # O item 10 que isto emenda, e por que a emenda é honesta
    ///
    /// O §6 item 10 do design do compartilhamento punha «mais de 30 quadros»
    /// fora da v1 com uma razão de uma linha: *«nada disso cabe no §2 nem no
    /// §3»*. Duas razões, e as duas foram olhadas antes de mexer aqui.
    ///
    /// **O §2 (codec e captura) mudou, e mudou por medida.** O que não cabia
    /// era a CPU: no Ryzen 7 5800X3D o caminho de captura do Windows gastava
    /// 17,69 ms por quadro, e a 60 quadros um quadro chega a cada 16,6 ms — a
    /// thread ficava permanentemente para trás. **Impossível, não difícil.**
    /// A troca do laço de conversão pôs isso em 7,42 ms, com 55% de folga, e o
    /// codificador custa 0,105 de núcleo a 1080p30 na mesma máquina.
    ///
    /// **O §3 (transporte) não mudou, e é por isso que isto não é uma promessa
    /// de qualidade.** O §5 diz a verdade que governa aqui: *«1080p a 1 Mbps e
    /// 720p a 1 Mbps gastam o mesmo»*. Sessenta quadros não pedem mais banda —
    /// pedem **metade dos bytes por quadro** dentro do mesmo teto. Quem
    /// escolher isto num caminho estreito troca nitidez por fluidez, e é
    /// exatamente essa a troca que [`crate::codec::Cadencia`] existe para
    /// oferecer e que a [`Prioridade`](../../seele_core/tela/enum.Prioridade.html)
    /// nomeia.
    ///
    /// Por isso não é o padrão e não vai ser: 30 continua servindo o caso que o
    /// §2 nomeia — mostrar texto —, e quem está mostrando um jogo é quem tem a
    /// pergunta que este degrau responde.
    ///
    /// O que **continua** fora do item 10, intocado: HDR e mais de 1080p.
    Q60,
}

impl Cadencia {
    /// As quatro, da menor para a maior.
    pub const TODAS: [Self; 4] = [Self::Q8, Self::Q15, Self::Q30, Self::Q60];

    /// Quadros por segundo, lidos da tabela que o navegador também lê
    /// (`seele_proto::degraus::CADENCIAS`), na mesma ordem de [`Self::TODAS`].
    #[must_use]
    pub const fn hz(self) -> u32 {
        let [q8, q15, q30, q60] = seele_proto::degraus::CADENCIAS;
        match self {
            Self::Q8 => q8,
            Self::Q15 => q15,
            Self::Q30 => q30,
            Self::Q60 => q60,
        }
    }

    /// A cadência que um máximo de quadros escolhido dá, com a regra de
    /// [`Resolucao::ate`] (`seele_proto::degraus::indice_da_cadencia`).
    #[must_use]
    pub fn ate(quadros_maximos: u32) -> Self {
        match seele_proto::degraus::indice_da_cadencia(quadros_maximos) {
            0 => Self::Q8,
            1 => Self::Q15,
            2 => Self::Q30,
            _ => Self::Q60,
        }
    }
}

/// O que a pessoa escolheu, e é **tudo teto** (§5).
///
/// A regra que não se negocia: o que se escolhe é o **máximo**, e o sistema
/// continua livre para ficar abaixo. Se virar piso, a regra de aceite do §3.2
/// cai — *a voz nunca cede à tela* — e volta o que o `tela-no-transporte`
/// mediu: 225 ms de atraso na voz contra 22 ms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ConfigDoCodificador {
    /// Dimensões efetivas pares, limitadas pela área do degrau. `None` mantém
    /// o quadro padrão 16:9 dos construtores existentes.
    pub medidas: Option<(usize, usize)>,
    /// A resolução, que **segura**: é o quadro que cede, não ela.
    pub resolucao: Resolucao,
    /// O máximo de quadros por segundo. Por baixo dele roda a faixa automática
    /// de [`PISO_DE_QUADROS`] a [`Cadencia::hz`].
    pub cadencia: Cadencia,
    /// O teto de banda, em bits por segundo.
    ///
    /// Zero significa [`TETO_DA_PROVA_BPS`], que é o que [`Default`] entrega —
    /// e o valor de verdade é 60% do caminho medido (§3.2).
    pub teto_bps: u32,
}

impl ConfigDoCodificador {
    /// As dimensões validadas que captura, encoder e cabeçalho compartilham.
    pub fn medidas_efetivas(&self) -> Result<(usize, usize), ErroDeVideo> {
        let (largura, altura) = self
            .medidas
            .unwrap_or((self.resolucao.largura(), self.resolucao.altura()));
        let area = largura.checked_mul(altura);
        if largura < 2
            || altura < 2
            || largura % 2 != 0
            || altura % 2 != 0
            || largura > degrau_maximo_lado()
            || altura > degrau_maximo_lado()
            || area.is_none_or(|area| area > self.resolucao.largura() * self.resolucao.altura())
        {
            return Err(ErroDeVideo::CodecRecusou {
                operacao: "validar as medidas do vídeo",
                detalhe: format!("{largura}×{altura} excede o degrau ou não tem lados pares"),
            });
        }
        Ok((largura, altura))
    }

    /// O teto de banda em uso, resolvendo o zero para [`TETO_DA_PROVA_BPS`].
    #[must_use]
    pub const fn teto_efetivo_bps(&self) -> u32 {
        if self.teto_bps == 0 {
            TETO_DA_PROVA_BPS
        } else {
            self.teto_bps
        }
    }
}

/// Um quadro em I420 (YUV 4:2:0 planar), que é o único formato que o OpenH264
/// aceita e o único que ele devolve.
///
/// Os planos vêm empacotados: `y` tem `largura × altura` bytes, `u` e `v` têm
/// `⌈largura/2⌉ × ⌈altura/2⌉` cada. **A captura converte para cá**, e essa
/// conversão tem custo próprio — `spikes/tela-no-codec` não a mediu, e diz isso
/// na cara.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuadroI420 {
    largura: usize,
    altura: usize,
    y: Vec<u8>,
    u: Vec<u8>,
    v: Vec<u8>,
}

/// Quantos bytes o plano de luma tem.
#[must_use]
pub const fn bytes_de_luma(largura: usize, altura: usize) -> usize {
    largura * altura
}

/// Quantos bytes cada plano de croma tem.
#[must_use]
pub const fn bytes_de_croma(largura: usize, altura: usize) -> usize {
    largura.div_ceil(2) * altura.div_ceil(2)
}

impl QuadroI420 {
    /// Monta um quadro a partir dos três planos.
    ///
    /// # Errors
    ///
    /// [`ErroDeVideo::PlanosInconsistentes`] se os tamanhos não fecham. A
    /// binding devolveria «invalid input YUV size», que não diz qual plano nem
    /// qual lado errou; um plano curto entregue ao C é leitura fora de área.
    pub fn novo(
        largura: usize,
        altura: usize,
        y: Vec<u8>,
        u: Vec<u8>,
        v: Vec<u8>,
    ) -> Result<Self, ErroDeVideo> {
        let esperado = (
            bytes_de_luma(largura, altura),
            bytes_de_croma(largura, altura),
            bytes_de_croma(largura, altura),
        );
        let recebido = (y.len(), u.len(), v.len());
        if recebido != esperado {
            return Err(ErroDeVideo::PlanosInconsistentes { esperado, recebido });
        }
        Ok(Self {
            largura,
            altura,
            y,
            u,
            v,
        })
    }

    /// Um quadro preto, para quem precisa de um quadro e não de uma imagem.
    #[must_use]
    pub fn preto(largura: usize, altura: usize) -> Self {
        // 16 e 128 são o preto do intervalo de TV, que é o que um quadro de
        // captura usa. Zerar tudo daria verde.
        Self {
            largura,
            altura,
            y: vec![16; bytes_de_luma(largura, altura)],
            u: vec![128; bytes_de_croma(largura, altura)],
            v: vec![128; bytes_de_croma(largura, altura)],
        }
    }

    /// Largura em pixels.
    #[must_use]
    pub const fn largura(&self) -> usize {
        self.largura
    }

    /// Altura em pixels.
    #[must_use]
    pub const fn altura(&self) -> usize {
        self.altura
    }

    /// O plano de luma.
    #[must_use]
    pub fn luma(&self) -> &[u8] {
        &self.y
    }

    /// O plano de croma azul.
    #[must_use]
    pub fn croma_u(&self) -> &[u8] {
        &self.u
    }

    /// O plano de croma vermelho.
    #[must_use]
    pub fn croma_v(&self) -> &[u8] {
        &self.v
    }
}

/// Um quadro já codificado, em Annex-B, pronto para o fluxo do §3.6.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuadroCodificado {
    /// Se é quadro-chave, ou seja se quem recebe pode começar a decodificar por
    /// ele.
    ///
    /// Num quadro-chave os bytes **já trazem SPS e PPS na frente**. Isso é
    /// decisão desta camada, não da binding: ela devolve os três separados, e
    /// mandar só o `data` produziria um fluxo que nenhum decoder abre. É a
    /// primeira coisa que o teste de ida-e-volta prova.
    pub chave: bool,
    /// Os bytes, com códigos de início Annex-B.
    ///
    /// **Um quadro-chave de 1080p tem 65 KiB**, quatro vezes um quadro comum, e
    /// 65 KiB são 446 ms do orçamento inteiro de 1200 kbps. O §3.3 manda
    /// espalhá-los por alguns intervalos de quadro em vez de despejá-los num
    /// tique — quem faz isso é o transporte, e é por isso que este campo é um
    /// `Vec` inteiro e não um `write` direto no fluxo.
    pub bytes: Vec<u8>,
}

const INICIO_ANNEX_B: [u8; 4] = [0, 0, 0, 1];

fn montar_annex_b(quadro: &EncodedFrame) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(quadro.data.len() + 64);
    for parametro in quadro.sps_list.iter().chain(quadro.pps_list.iter()) {
        bytes.extend_from_slice(&INICIO_ANNEX_B);
        bytes.extend_from_slice(parametro);
    }
    // A binding separa SPS e PPS do resto e devolve os dois **sem** código de
    // início. Recolocá-los na frente é o que faz o quadro-chave ser
    // autossuficiente, que é a única propriedade que interessa nele.
    bytes.extend_from_slice(&quadro.data);
    bytes
}

/// Um fluxo de saída. Um por transmissão.
///
/// O codificador do sistema no macOS: VideoToolbox. Ver o ADR 0041.
///
/// O nome é da plataforma e não «hardware», e isso é a convenção que
/// `captura/macos.rs` e `captura/windows.rs` já seguem: o `mod` é gateado por
/// `cfg`, então o nome do arquivo **é** a guarda — `xtask/tests/plataforma.rs`
/// conta com isso e reprovou o nome antigo. E abre o lugar do `codec/windows.rs`
/// do Media Foundation sem que um dos dois tenha de mudar de nome depois.
#[cfg(target_os = "macos")]
pub mod macos;

/// O codificador do sistema no Windows: Media Foundation. Ver o ADR 0041.
#[cfg(target_os = "windows")]
pub mod windows;

#[cfg(any(target_os = "windows", test))]
mod assincrono;
#[cfg(any(target_os = "windows", test))]
mod reserva;
#[cfg(any(target_os = "windows", test))]
pub use reserva::trocas_para_software;

/// O que a cola precisa de um codificador, seja ele qual for.
///
/// # Por que existe
///
/// Quem transmite um jogo divide a CPU com ele. Por isso `armar` tenta
/// primeiro o motor do sistema e deixa o mesmo caminho para o software.
///
/// Uma captura pode entregar uma imagem antes de o codificador do sistema
/// ter uma saída. A bomba oferece a captura mais recente ou consulta o
/// trabalho pendente. O mesmo contrato vale para o OpenH264 se for preciso
/// trocar de codificador durante o compartilhamento.
///
/// Só entra no contrato o que a transmissão usa. `ajustar_quadros` ficou
/// de fora enquanto só o `Codificador` o conhecia. Hoje a reserva precisa
/// herdar, além do teto, a cadência em uso. Voltar aos 60 quadros iniciais
/// depois de uma redução gastaria justamente a CPU que se quis poupar.
///
/// # O que fica de fora, e por quê
///
/// **Construir.** Armar o OpenH264 pede uma [`BibliotecaDeVideo`], que é o
/// módulo do Cisco carregado do disco; um codificador de hardware não vai
/// querer nada disso. Quem escolhe é [`armar`], que é a outra metade desta
/// costura.
///
/// `Send` e não `Sync` no contrato, pela mesma razão que está escrita no
/// [`Codificador`]: o §2 manda o encoder morar numa thread própria, e dois
/// lados codificando no mesmo embaralhariam a predição.
pub trait CodificaVideo: Send + std::fmt::Debug {
    /// **Qual codificador é este**, pelo nome que a tela mostra a quem
    /// transmite.
    ///
    /// O [`armar`] escolhe entre o do sistema e o de software e só o registro
    /// ficava sabendo qual: quem via a CPU subir numa transmissão não tinha na
    /// tela a única informação que explica («caiu para software»). O nome sobe
    /// daqui até o retrato da sessão, e não atravessa o fio.
    ///
    /// O de software é [`NOME_DO_OPENH264`]; o do macOS é
    /// `macos::NOME_DO_VIDEOTOOLBOX`; o do Windows é o que o Media Foundation
    /// dá ao transformador armado (o da placa de vídeo, com o nome do
    /// fabricante).
    fn nome(&self) -> &str;

    /// A resolução com que está armado — a que **está saindo**, e não a que
    /// alguém pediu.
    fn resolucao(&self) -> Resolucao;

    /// Dimensões reais do quadro, independentes do rótulo do degrau.
    fn medidas(&self) -> (usize, usize) {
        (self.resolucao().largura(), self.resolucao().altura())
    }

    /// A cadência com que está armado.
    fn cadencia(&self) -> Cadencia;

    /// Quantos quadros por segundo ele foi mandado produzir.
    fn quadros_por_segundo(&self) -> u32;

    /// O teto de banda que está valendo, em bits por segundo.
    fn teto_bps(&self) -> u32;

    /// Muda o teto sem refazer o codificador — e sem custar um quadro-chave.
    ///
    /// # Errors
    ///
    /// [`ErroDeVideo::CodecRecusou`] quando o codificador não aceita o número.
    fn ajustar_teto(&mut self, teto_bps: u32) -> Result<(), ErroDeVideo>;

    /// Muda quantos quadros por segundo ele mira, dentro da faixa automática.
    ///
    /// **Não custa quadro-chave e não reabre o fluxo**, e é essa a diferença
    /// para a resolução: a resolução mora no cabeçalho de abertura do §3.6 e
    /// trocá-la é recomeçar captura, codificador e fluxo; a cadência não viaja
    /// no fio, então baixá-la é uma propriedade de sessão e nada mais.
    ///
    /// O pedido é **grampeado** entre [`PISO_DE_QUADROS`] e a cadência com que
    /// este codificador foi armado — que é teto e nunca piso (§5) —, e o que
    /// volta é o valor que passou a valer, não o que se pediu.
    ///
    /// # Por que isto entrou no contrato
    ///
    /// O doc deste trait dizia que `ajustar_quadros` ficava de fora *«porque
    /// ninguém o chama — pôr no contrato uma coisa que ninguém pede é obrigar
    /// toda implementação futura a inventar uma resposta para uma pergunta que
    /// não é feita»*. A regra continua boa; o que mudou é que a pergunta passou
    /// a ser feita. O §2 manda o quadro ceder quando o orçamento aperta, e sem
    /// esta porta só o codificador de software sabia obedecer: os do sistema
    /// entregam todos os quadros e borram cada um.
    ///
    /// # Errors
    ///
    /// [`ErroDeVideo::CodecRecusou`] quando o codificador não aceita o número.
    fn ajustar_quadros(&mut self, quadros_por_segundo: u32) -> Result<u32, ErroDeVideo>;

    /// Recebe a última imagem da captura por valor. Um tique sem
    /// imagem ainda pode ter saída no codificador assíncrono. Os síncronos
    /// só trabalham quando há imagem nova.
    ///
    /// # Errors
    ///
    /// Os mesmos de [`Self::codificar`].
    fn codificar_ou_colher(
        &mut self,
        nova: Option<QuadroI420>,
        pedido_de_chave: bool,
    ) -> Result<Option<QuadroCodificado>, ErroDeVideo> {
        match nova {
            Some(imagem) => self.codificar(&imagem, pedido_de_chave),
            None => Ok(None),
        }
    }

    /// Codifica um quadro. `Ok(None)` pode ser o controle de taxa pulando
    /// um quadro ou o codificador assíncrono ainda trabalhando.
    ///
    /// # Errors
    ///
    /// [`ErroDeVideo::QuadroDeTamanhoErrado`] se o quadro não é do tamanho com
    /// que ele foi armado; [`ErroDeVideo::CodecRecusou`] se o codificador
    /// recusar.
    fn codificar(
        &mut self,
        quadro: &QuadroI420,
        pedido_de_chave: bool,
    ) -> Result<Option<QuadroCodificado>, ErroDeVideo>;
}

/// O nome do codificador de software, como a tela o mostra.
///
/// Com «software» escrito: é a palavra que diz a quem transmite por que a CPU
/// subiu. Os do sistema levam o nome que o sistema lhes dá.
pub const NOME_DO_OPENH264: &str = "OpenH264 (software)";

impl CodificaVideo for Codificador {
    fn nome(&self) -> &str {
        NOME_DO_OPENH264
    }

    fn medidas(&self) -> (usize, usize) {
        self.medidas
    }

    fn resolucao(&self) -> Resolucao {
        Self::resolucao(self)
    }

    fn cadencia(&self) -> Cadencia {
        Self::cadencia(self)
    }

    fn quadros_por_segundo(&self) -> u32 {
        Self::quadros_por_segundo(self)
    }

    fn teto_bps(&self) -> u32 {
        Self::teto_bps(self)
    }

    fn ajustar_teto(&mut self, teto_bps: u32) -> Result<(), ErroDeVideo> {
        Self::ajustar_teto(self, teto_bps)
    }

    fn ajustar_quadros(&mut self, quadros_por_segundo: u32) -> Result<u32, ErroDeVideo> {
        Self::ajustar_quadros(self, quadros_por_segundo)
    }

    fn codificar(
        &mut self,
        quadro: &QuadroI420,
        pedido_de_chave: bool,
    ) -> Result<Option<QuadroCodificado>, ErroDeVideo> {
        Self::codificar(self, quadro, pedido_de_chave)
    }
}

/// Se um fluxo Annex-B carrega um IDR — ou seja, se alguém pode entrar por ele.
///
/// O tipo do NAL são os cinco bits baixos do byte que segue o código de início,
/// e 5 é IDR. Serve para os codificadores que já entregam Annex-B, que é o caso
/// do Media Foundation; o VideoToolbox entrega AVCC e decide isso enquanto
/// converte, porque ali a varredura já acontece de qualquer forma.
#[must_use]
pub fn nal_e_chave(bytes: &[u8]) -> bool {
    let mut i = 0;
    while i + 4 < bytes.len() {
        let (salto, cabeca) = match bytes.get(i..i + 4) {
            Some([0, 0, 0, 1]) => (4, bytes.get(i + 4)),
            Some([0, 0, 1, _]) => (3, bytes.get(i + 3)),
            _ => {
                i += 1;
                continue;
            }
        };
        if cabeca.is_some_and(|b| b & 0x1F == 5) {
            return true;
        }
        i += salto;
    }
    false
}

/// Arma o melhor codificador que esta máquina tem para o que foi pedido.
///
/// O macOS tenta o VideoToolbox e o Windows tenta o Media Foundation.
/// Se a abertura falhar, ambos usam o OpenH264. No Windows o mesmo módulo
/// também fica de reserva para uma falha depois da abertura.
/// A queda é obrigatória. Uma máquina sem aceleração ou um driver que
/// recusa 1080p60 não pode perder o compartilhamento por isso.
///
/// # Errors
///
/// [`ErroDeVideo::CodecRecusou`] quando nenhum codificador aceita a
/// configuração.
pub fn armar(
    biblioteca: &BibliotecaDeVideo,
    config: ConfigDoCodificador,
) -> Result<Box<dyn CodificaVideo>, ErroDeVideo> {
    // **O hardware primeiro, e a queda é obrigatória.**
    //
    // Uma máquina sem suporte, um driver que recusa esta resolução, uma sessão
    // que o sistema não concede — nada disso pode custar o compartilhamento
    // inteiro. Quem transmite não fica sabendo por um erro na tela, e sim por
    // não sentir a CPU.
    //
    // `info!` e não `debug!` nos dois desfechos: a pergunta que este log
    // responde é «por que este computador ferveu transmitindo», e ela é feita
    // depois do fato, por alguém lendo o arquivo.
    #[cfg(target_os = "windows")]
    {
        armar_no_windows(biblioteca, config, windows::Busca::DoProduto)
    }

    #[cfg(not(target_os = "windows"))]
    {
        #[cfg(target_os = "macos")]
        match macos::Codificador::novo(&config) {
            Ok(codificador) => {
                tracing::info!(
                    resolucao = ?config.resolucao,
                    "a tela vai pelo codificador do sistema"
                );
                return Ok(Box::new(codificador));
            }
            Err(erro) => {
                tracing::info!(
                    %erro,
                    "o codificador do sistema recusou; a tela vai por software"
                );
            }
        }

        Ok(Box::new(Codificador::novo(biblioteca, config)?))
    }
}

/// O [`armar`] do Windows, dizendo onde procurar o codificador do sistema.
///
/// Separado por causa da `busca`: é por ela que o teste põe esta máquina no
/// lugar de uma sem codificador de hardware e confere **a queda inteira** — que
/// sai um quadro —, e não só a recusa. O produto só passa
/// [`windows::Busca::DoProduto`].
///
/// **As duas linhas do registro dizem qual codificador**, pelo nome que o
/// sistema dá. «O do sistema» são vários, e a recusa de um deles — a do de
/// software, que não fornece as próprias amostras — é o que explica, a quem lê
/// depois, por que a CPU subiu.
#[cfg(target_os = "windows")]
fn armar_no_windows(
    biblioteca: &BibliotecaDeVideo,
    config: ConfigDoCodificador,
    busca: windows::Busca,
) -> Result<Box<dyn CodificaVideo>, ErroDeVideo> {
    match reserva::ComReserva::novo(biblioteca, || {
        windows::Codificador::novo_com(&config, busca)
    }) {
        Ok(codificador) => {
            tracing::info!(
                resolucao = ?config.resolucao,
                codificador = codificador.nome(),
                "a tela vai pelo codificador do sistema"
            );
            return Ok(Box::new(codificador));
        }
        Err(erro) => {
            tracing::info!(
                %erro,
                "o codificador do sistema recusou; a tela vai por software (OpenH264)"
            );
        }
    }

    Ok(Box::new(Codificador::novo(biblioteca, config)?))
}

/// É `Send` porque o §2 manda o encoder morar numa **thread própria**, com
/// prioridade abaixo do normal, e nunca no runtime que carrega os datagramas de
/// voz. Não é `Sync`, e isso é certo: dois lados codificando no mesmo encoder
/// embaralhariam a predição.
#[derive(Debug)]
pub struct Codificador {
    encoder: Encoder,
    medidas: (usize, usize),
    resolucao: Resolucao,
    cadencia: Cadencia,
    quadros_por_segundo: u32,
    teto_bps: u32,
}

impl Codificador {
    /// Arma um codificador com a escolha de quem compartilha.
    ///
    /// # Errors
    ///
    /// [`ErroDeVideo::CodecRecusou`] se o OpenH264 não aceitar a configuração.
    pub fn novo(
        biblioteca: &BibliotecaDeVideo,
        config: ConfigDoCodificador,
    ) -> Result<Self, ErroDeVideo> {
        Self::novo_com_entropia(biblioteca, config, EntropyCodingMode::Cabac)
    }

    /// O mesmo, escolhendo o modo de entropia.
    ///
    /// Existe para `examples/entropia.rs` poder **medir** CAVLC contra CABAC no
    /// mesmo conteúdo, em vez de a escolha continuar sendo feita por leitura de
    /// documentação — que é como ela foi feita, e errado: o comentário abaixo
    /// dizia que CABAC levaria o OpenH264 ao perfil High, e o fonte do binding
    /// diz que a capacidade fica em «Constrained Baseline + CABAC».
    ///
    /// Público porque a medição mora fora deste módulo; não é para uso na
    /// composição do produto, que passa por [`Self::novo`].
    pub fn novo_com_entropia(
        biblioteca: &BibliotecaDeVideo,
        config: ConfigDoCodificador,
        entropia: EntropyCodingMode,
    ) -> Result<Self, ErroDeVideo> {
        let resolucao = config.resolucao;
        let medidas = config.medidas_efetivas()?;
        let quadros = config.cadencia.hz();
        let teto = config.teto_efetivo_bps();

        let mut bruta =
            EncoderConfig::new(medidas.0, medidas.1, teto as usize, quadros as usize, 1);
        // Modo bitrate, e não qualidade: o §3.2 diz que o vídeo tem teto, e este
        // é o único modo em que o OpenH264 respeita um. É também o único em que
        // ele pula quadro sozinho — o que é informação, não defeito, e sai daqui
        // como `Ok(None)`.
        bruta.rate_control_mode = Some(RateControlMode::Bitrate);
        // **CABAC, e era CAVLC até 2026-08-31.**
        //
        // O comentário que estava aqui dizia que «CAVLC é o que faz o OpenH264
        // escolher o perfil baseline; CABAC o levaria a High». Isso está errado,
        // e o fonte do binding diz o contrário com todas as letras:
        // «PRO_MAIN/PRO_HIGH são aceitos por `InitializeExt`, mas a capacidade
        // real fica em **Constrained Baseline + CABAC**; a transformada 8×8
        // (exigida por High) não está implementada».
        //
        // Medido em `examples/entropia.rs`, mesmo conteúdo e mesmo teto: CABAC
        // gasta **13,4% menos bytes a 540p e 15,7% menos a 720p** com teto de
        // 6 Mbps. A 1200 kbps os dois empatam, porque ali o controle de taxa
        // está saturado e nenhum dos dois tem folga para gastar melhor — o que
        // significa que o ganho aparece exatamente onde havia banda sobrando,
        // que é a rede local.
        //
        // E o outro lado decodifica: o mesmo exemplo faz a ida e volta pelo
        // `Decodificador`, e os quadros voltam inteiros. Era a pergunta que
        // decidia — a razão 4 do §2 é «é o codec que o outro lado fala», e uma
        // economia que só nós entendêssemos seria incompatibilidade, não
        // economia.
        bruta.entropy_coding_mode = Some(entropia);
        // Zero é «nenhum quadro-chave periódico», que é o §3.3: chave **sob
        // demanda**, quando quem recebe pede. O preço do periódico está medido —
        // forçar um a cada 2 s tira 21% dos quadros por segundo e sobe o
        // descarte de 16,2% para 17,6%, para um receptor que não precisava.
        //
        // **Hoje esta linha não muda comportamento nenhum**, e vale escrever em
        // vez de deixar sugerido o contrário: o `GetDefaultParams` do OpenH264
        // já entrega zero, e tirá-la daqui não deixa nenhum teste vermelho —
        // conferido por mutação. Ela fica porque um padrão de biblioteca não é
        // uma decisão nossa: no dia em que o OpenH264 mudar o dele, o §3.3
        // cairia em silêncio.
        bruta.intra_period = Some(0);
        // E a detecção de mudança de cena **desligada**, que é a outra porta
        // por onde um quadro-chave entra sem ninguém pedir.
        //
        // O padrão do OpenH264 é ligada, e para vídeo natural ela é a coisa
        // certa: depois de um corte, prever a partir do quadro velho não
        // adianta. Para tela é o contrário — trocar de janela, rolar um texto
        // ou tocar um vídeo dispara «mudança de cena» o tempo todo, e cada
        // disparo custa os mesmos 65 KiB de um chave, que são 446 ms do
        // orçamento inteiro no teto medido.
        //
        // O §3.3 decidiu o oposto disto por medida: o chave é **espalhado e sob
        // demanda**, porque forçar um a cada 2 s tira 21% dos quadros e sobe o
        // descarte de 16,2% para 17,6%. Um encoder inserindo chaves por conta
        // própria desfaz aquela decisão sem que ninguém a tenha revogado.
        //
        // Esta linha **muda comportamento**, ao contrário da de cima:
        // `sem_pedido_nao_ha_quadro_chave_depois_do_primeiro` contava quatro
        // chaves onde só o primeiro é permitido, e foi assim que ela apareceu.
        bruta.scene_change_detection = Some(false);
        // Uma fatia, uma thread, e as duas linhas andam juntas: o OpenH264 só
        // paraleliza **entre fatias**, então pedir mais threads sem fatiar não
        // faz nada, e fatiar custa qualidade porque a predição não atravessa
        // fatia. Medido em duas máquinas: 2,4× de quadros por 2,5× de CPU, com o
        // descarte subindo de 16,2% para 23,9%. Numa máquina que entrega
        // dezesseis vezes o necessário, isso é qualidade jogada fora por
        // latência que ninguém pediu — e seriam três threads que o §2 não
        // desenhou, ao lado da única que ele desenhou.
        bruta.slice_mode = Some(SliceMode::Single);
        bruta.thread_count = NonZeroUsize::new(1);

        let encoder = Encoder::new(biblioteca.lib.clone(), bruta).map_err(|erro| {
            ErroDeVideo::CodecRecusou {
                operacao: "armar o codificador",
                detalhe: erro.to_string(),
            }
        })?;

        Ok(Self {
            encoder,
            medidas,
            resolucao,
            cadencia: config.cadencia,
            quadros_por_segundo: quadros,
            teto_bps: teto,
        })
    }

    /// A resolução com que ele foi armado. Ela não cede (§2).
    #[must_use]
    pub const fn resolucao(&self) -> Resolucao {
        self.resolucao
    }

    /// O teto de quadros que quem compartilha escolheu.
    #[must_use]
    pub const fn cadencia(&self) -> Cadencia {
        self.cadencia
    }

    /// Quantos quadros por segundo ele está mirando agora, dentro da faixa.
    #[must_use]
    pub const fn quadros_por_segundo(&self) -> u32 {
        self.quadros_por_segundo
    }

    /// O teto de banda em uso, em bits por segundo.
    #[must_use]
    pub const fn teto_bps(&self) -> u32 {
        self.teto_bps
    }

    /// Muda o teto de banda sem refazer o codificador.
    ///
    /// **Isto é o §3.2 virando código.** O teto é uma fração do caminho medido,
    /// e o caminho muda enquanto a conversa acontece: quando o sinal da voz cai
    /// de faixa, quem baixa é o vídeo. Por isso é um `SetOption` e não uma
    /// reconstrução — ao contrário do que a voz faz em
    /// `seele_audio::codec::VoiceEncoder::set_bitrate`, aqui refazer o encoder
    /// custaria um quadro-chave inteiro, que são 65 KiB e 446 ms de orçamento.
    ///
    /// # Errors
    ///
    /// [`ErroDeVideo::CodecRecusou`] se o OpenH264 recusar o valor.
    pub fn ajustar_teto(&mut self, teto_bps: u32) -> Result<(), ErroDeVideo> {
        if teto_bps == self.teto_bps {
            return Ok(());
        }
        self.encoder
            .set_bitrate(teto_bps as usize)
            .map_err(|erro| ErroDeVideo::CodecRecusou {
                operacao: "mudar o teto de banda",
                detalhe: erro.to_string(),
            })?;
        self.teto_bps = teto_bps;
        Ok(())
    }

    /// Muda quantos quadros por segundo ele mira, dentro da faixa automática.
    ///
    /// O pedido é **grampeado** entre [`PISO_DE_QUADROS`] e a cadência que a
    /// pessoa escolheu, e devolve o que ficou valendo. É a regra do §5 escrita
    /// em código: a escolha é teto, nunca piso, e quem quiser mais que ela não
    /// consegue por aqui.
    ///
    /// Abaixo do piso não se degrada: o §2 manda **parar**, com motivo
    /// enumerado. Degradar para sempre é como um instrumento falso, consultado
    /// justamente quando algo deu errado.
    ///
    /// # Errors
    ///
    /// [`ErroDeVideo::CodecRecusou`] se o OpenH264 recusar o valor.
    pub fn ajustar_quadros(&mut self, quadros_por_segundo: u32) -> Result<u32, ErroDeVideo> {
        let valendo = quadros_por_segundo.clamp(PISO_DE_QUADROS, self.cadencia.hz());
        if valendo == self.quadros_por_segundo {
            return Ok(valendo);
        }
        self.encoder
            .set_frame_rate(valendo as usize, 1)
            .map_err(|erro| ErroDeVideo::CodecRecusou {
                operacao: "mudar os quadros por segundo",
                detalhe: erro.to_string(),
            })?;
        self.quadros_por_segundo = valendo;
        Ok(valendo)
    }

    /// Codifica um quadro.
    ///
    /// `pedido_de_chave` é o §3.3: quadro-chave **quando quem recebe pede**, e
    /// não de tempos em tempos.
    ///
    /// `Ok(None)` é o controle de taxa tendo pulado este quadro para não
    /// estourar o teto. **Não é perda e não é erro** — é o comportamento que o
    /// §5 obriga a interface a mostrar, porque quem escolheu 1080p num caminho
    /// doméstico recebe uns 25 quadros e não 30.
    ///
    /// # Errors
    ///
    /// [`ErroDeVideo::QuadroDeTamanhoErrado`] se o quadro não é do tamanho com
    /// que o codificador foi armado. [`ErroDeVideo::CodecRecusou`] se o
    /// OpenH264 recusar.
    pub fn codificar(
        &mut self,
        quadro: &QuadroI420,
        pedido_de_chave: bool,
    ) -> Result<Option<QuadroCodificado>, ErroDeVideo> {
        if (quadro.largura(), quadro.altura()) != self.medidas {
            return Err(ErroDeVideo::QuadroDeTamanhoErrado {
                esperado: self.medidas,
                recebido: (quadro.largura(), quadro.altura()),
            });
        }

        let opcoes = EncodeOptions {
            force_idr: pedido_de_chave,
        };
        let saida = self
            .encoder
            .encode(quadro.luma(), quadro.croma_u(), quadro.croma_v(), &opcoes)
            .map_err(|erro| ErroDeVideo::CodecRecusou {
                operacao: "codificar um quadro",
                detalhe: erro.to_string(),
            })?;

        Ok(saida.map(|bruto| {
            let chave = bruto.frame_type == FrameType::Idr;
            let bytes = montar_annex_b(&bruto);
            // A descrição de cor entra aqui, e só no quadro-chave: é ele que
            // carrega o SPS. O `EncoderConfig` do binding não tem campo de cor,
            // e sem VUI quem recebe adivinha — errado a 540p, que tem menos que
            // as 576 linhas do corte da regra. Ver `crate::vui`.
            //
            // Varrer só o quadro-chave, e não todos: chave é sob demanda (§3.3),
            // então isto não é custo por quadro. E `com_descricao_de_cor`
            // devolve o fluxo intacto quando não há SPS, quando ele já tem VUI,
            // ou quando não foi reconhecido — nunca um fluxo pela metade.
            let bytes = if chave {
                crate::vui::com_descricao_de_cor(&bytes)
            } else {
                bytes
            };
            QuadroCodificado { chave, bytes }
        }))
    }
}

/// Um fluxo de entrada. Um por transmissão que se está assistindo.
///
/// **Quanto custa decodificar não foi medido.** `spikes/tela-no-codec` mediu só
/// o encode e diz isso na cara. Quem recebe também gasta CPU, e o número não
/// existe.
#[derive(Debug)]
pub struct Decodificador {
    decoder: Decoder,
}

impl Decodificador {
    /// Arma um decodificador.
    ///
    /// # Errors
    ///
    /// [`ErroDeVideo::CodecRecusou`] se o OpenH264 não criar o decoder.
    pub fn novo(biblioteca: &BibliotecaDeVideo) -> Result<Self, ErroDeVideo> {
        Decoder::new(biblioteca.lib.clone())
            .map(|decoder| Self { decoder })
            .map_err(|erro| ErroDeVideo::CodecRecusou {
                operacao: "armar o decodificador",
                detalhe: erro.to_string(),
            })
    }

    /// Decodifica um quadro Annex-B.
    ///
    /// `Ok(None)` quando os bytes não completaram um quadro — parâmetros
    /// sozinhos, por exemplo. É estado normal de um fluxo que acabou de abrir,
    /// e não motivo para desistir dele.
    ///
    /// # Errors
    ///
    /// [`ErroDeVideo::CodecRecusou`] se o OpenH264 recusar os bytes.
    pub fn decodificar(&mut self, bytes: &[u8]) -> Result<Option<QuadroI420>, ErroDeVideo> {
        let saida = self
            .decoder
            .decode(bytes)
            .map_err(|erro| ErroDeVideo::CodecRecusou {
                operacao: "decodificar um quadro",
                detalhe: erro.to_string(),
            })?;
        saida.map(|bruto| empacotar(&bruto)).transpose()
    }
}

/// O decoder devolve planos com **passo maior que a largura** — ele alinha as
/// linhas para o SIMD. Copiar linha a linha é o que transforma isso num I420
/// empacotado; entregar os planos crus com o passo perdido daria uma imagem
/// enviesada, que é o defeito clássico deste ponto do código.
fn empacotar(quadro: &shiguredo_openh264::DecodedFrame) -> Result<QuadroI420, ErroDeVideo> {
    let largura = quadro.width();
    let altura = quadro.height();

    let y = compactar(quadro.y_plane(), quadro.y_stride(), largura, altura);
    let u = compactar(
        quadro.u_plane(),
        quadro.u_stride(),
        largura.div_ceil(2),
        altura.div_ceil(2),
    );
    let v = compactar(
        quadro.v_plane(),
        quadro.v_stride(),
        largura.div_ceil(2),
        altura.div_ceil(2),
    );

    QuadroI420::novo(largura, altura, y, u, v)
}

fn compactar(plano: &[u8], passo: usize, largura: usize, altura: usize) -> Vec<u8> {
    let mut saida = Vec::with_capacity(largura * altura);
    for linha in 0..altura {
        let inicio = linha * passo;
        // `chunks` em vez de índice: `indexing_slicing` é aviso nesta casa
        // justamente porque um passo mentiroso vindo de FFI viraria pânico.
        let resto = plano.get(inicio..).unwrap_or_default();
        saida.extend_from_slice(resto.get(..largura).unwrap_or(resto));
    }
    saida
}

#[cfg(test)]
mod testes {

    #[test]
    fn as_medidas_seguem_a_proporcao_da_fonte() {
        // Uma tela de MacBook: 3024 × 1964, que é 1,54:1 e não 16:9.
        let (largura, altura) = medidas_para(Resolucao::P720, 3024, 1964);
        assert_eq!((largura, altura), (1190, 772));

        // **A mesma área do degrau**, dentro de um por cento: o orçamento de
        // pixels é o que a régua de `seele_core::tela` usa para decidir a
        // cadência, então mudar a forma não pode mudar o preço.
        let orcamento = Resolucao::P720.largura() * Resolucao::P720.altura();
        assert!(
            (largura * altura).abs_diff(orcamento) * 100 < orcamento,
            "{largura}×{altura} saiu de {orcamento} pixels por mais de 1%"
        );

        // E é mais largura de conteúdo do que a tarja deixava: 1108 × 720 era o
        // que cabia dentro de 1280 × 720 preservando a proporção.
        assert!(largura > 1108, "não ganhou detalhe horizontal nenhum");

        // Numa tela 16:9 o degrau sai intocado, que é o que a lista do §5
        // promete e o que todo o resto deste crate espera.
        assert_eq!(medidas_para(Resolucao::P720, 1920, 1080), (1280, 720));
        assert_eq!(medidas_para(Resolucao::P1080, 3840, 2160), (1920, 1080));

        // Lados pares, sempre: o croma do 4:2:0 tem metade de cada lado.
        for (l, a) in [
            medidas_para(Resolucao::P540, 3024, 1964),
            medidas_para(Resolucao::P1080, 3024, 1964),
            medidas_para(Resolucao::P720, 2560, 1080),
        ] {
            assert_eq!(l % 2, 0, "largura ímpar: {l}");
            assert_eq!(a % 2, 0, "altura ímpar: {a}");
        }

        // Uma fonte sem lado não tem proporção, e aí fica o degrau.
        assert_eq!(medidas_para(Resolucao::P720, 0, 0), (1280, 720));
    }

    #[test]
    fn medidas_verticais_e_extremas_cabem_no_degrau_e_no_fio() {
        for degrau in Resolucao::TODAS {
            for (l, a) in [(1080, 1920), (5120, 1440), (1, usize::MAX), (usize::MAX, 1)] {
                let medidas = medidas_para(degrau, l, a);
                assert!(medidas.0 >= 2 && medidas.1 >= 2);
                assert!(medidas.0 <= 1920 && medidas.1 <= 1920);
                assert_eq!(medidas.0 % 2, 0);
                assert_eq!(medidas.1 % 2, 0);
                assert!(medidas.0 * medidas.1 <= degrau.largura() * degrau.altura());
                assert!(ConfigDoCodificador {
                    resolucao: degrau,
                    medidas: Some(medidas),
                    ..Default::default()
                }
                .medidas_efetivas()
                .is_ok());
            }
        }
        assert_eq!(medidas_para(Resolucao::P720, 1080, 1920), (720, 1280));
        for medidas in [
            (0, 720),
            (721, 1280),
            (1920, 1920),
            (usize::MAX, usize::MAX),
        ] {
            assert!(ConfigDoCodificador {
                medidas: Some(medidas),
                ..Default::default()
            }
            .medidas_efetivas()
            .is_err());
        }
    }

    use super::*;

    /// Prova em tempo de compilação do que o §2 exige: o encoder mora numa
    /// thread própria, com prioridade abaixo do normal, e nunca no runtime que
    /// carrega os datagramas de voz. Se um campo não-`Send` entrar aqui, essa
    /// frase deixa de ser possível e este teste é onde se descobre.
    const fn _e_send<T: Send>() {}
    const _: () = _e_send::<Codificador>();
    const _: () = _e_send::<Decodificador>();
    const _: () = _e_send::<QuadroI420>();

    #[test]
    fn a_lista_de_resolucoes_e_a_que_o_spike_fechou() {
        // O §5 deixou esta lista em aberto de propósito até haver medida, e
        // `spikes/tela-no-codec` a fechou. Cada linha aqui tem um motivo escrito
        // na spec, e uma quarta entrada precisaria do seu.
        assert_eq!(Resolucao::TODAS.len(), 3);
        assert_eq!(Resolucao::default(), Resolucao::P720);
        assert_eq!(
            Resolucao::TODAS.map(|r| (r.largura(), r.altura())),
            [(960, 540), (1280, 720), (1920, 1080)]
        );
        // §6 item 10: nada acima de 1080p, e a medida não mudou isso.
        assert!(Resolucao::TODAS.iter().all(|r| r.altura() <= 1080));
        // 360p ficou de fora com número: rende 416 kbps dos 1200 disponíveis,
        // ou seja torra nitidez sem gastar o orçamento que já tinha.
        assert!(Resolucao::TODAS.iter().all(|r| r.altura() >= 540));
    }

    #[test]
    fn a_lista_de_quadros_nao_oferece_o_piso() {
        // O 5 é o piso da faixa automática, e escolher o piso é escolher
        // desistir. Desistir é o que o sistema faz sozinho, com motivo
        // enumerado — não é uma opção de tela (§5).
        assert_eq!(Cadencia::TODAS.map(Cadencia::hz), [8, 15, 30, 60]);
        assert!(!Cadencia::TODAS.iter().any(|c| c.hz() == PISO_DE_QUADROS));

        // **30 continua o padrão, e o teto passou a 60** (ADR 0040). O teto
        // subiu por medida — o caminho de captura do Windows caiu de 17,69 ms
        // por quadro para 7,42, e o intervalo de 60 quadros é 16,6 —, mas o
        // padrão não sobe junto: dentro do mesmo teto de banda, 60 quadros dão
        // metade dos bytes a cada um, e quem compartilha texto perde com isso.
        //
        // As duas linhas juntas, e não uma: um dia em que o padrão virasse 60
        // por descuido passaria despercebido se aqui só se cobrasse o teto.
        assert_eq!(Cadencia::default(), Cadencia::Q30);
        assert!(Cadencia::TODAS.iter().all(|c| c.hz() <= 60));
    }

    #[test]
    fn os_planos_de_um_i420_fecham_a_conta() {
        // Um plano curto entregue ao C é leitura fora de área, e a binding
        // devolveria «invalid input YUV size» sem dizer qual dos três.
        let erro = QuadroI420::novo(4, 4, vec![0; 16], vec![0; 4], vec![0; 3])
            .expect_err("o plano V está curto");
        assert_eq!(
            erro,
            ErroDeVideo::PlanosInconsistentes {
                esperado: (16, 4, 4),
                recebido: (16, 4, 3),
            }
        );

        // Ímpar arredonda para cima nos dois eixos, que é o que 4:2:0 quer
        // dizer, e é onde uma conta com divisão inteira erra por uma linha.
        assert_eq!(bytes_de_croma(1919, 1079), 960 * 540);
        QuadroI420::novo(3, 3, vec![0; 9], vec![0; 4], vec![0; 4]).expect("3x3 é um I420 válido");
    }

    #[test]
    fn o_teto_zero_cai_no_da_prova() {
        assert_eq!(
            ConfigDoCodificador::default().teto_efetivo_bps(),
            TETO_DA_PROVA_BPS
        );
        assert_eq!(
            ConfigDoCodificador {
                medidas: None,
                teto_bps: 640_000,
                ..ConfigDoCodificador::default()
            }
            .teto_efetivo_bps(),
            640_000
        );
    }

    #[test]
    fn o_quadro_chave_leva_sps_e_pps_na_frente() {
        // Sem módulo do Cisco não há encoder para produzir um, então a montagem
        // é testada aqui sobre um `EncodedFrame` armado à mão. É a única parte
        // do caminho que é nossa, e é a que produziria um fluxo que nenhum
        // decoder abre se estivesse errada.
        let bruto = EncodedFrame {
            frame_type: FrameType::Idr,
            sps_list: vec![vec![0x67, 0x42]],
            pps_list: vec![vec![0x68, 0xCE]],
            data: vec![0, 0, 0, 1, 0x65, 0x88],
        };

        assert_eq!(
            montar_annex_b(&bruto),
            vec![
                0, 0, 0, 1, 0x67, 0x42, // SPS, com o código de início recolocado
                0, 0, 0, 1, 0x68, 0xCE, // PPS
                0, 0, 0, 1, 0x65, 0x88, // e o quadro, que já vinha com o dele
            ]
        );
    }

    #[test]
    fn um_quadro_comum_nao_ganha_parametros_que_nao_tem() {
        let bruto = EncodedFrame {
            frame_type: FrameType::P,
            sps_list: Vec::new(),
            pps_list: Vec::new(),
            data: vec![0, 0, 0, 1, 0x41, 0x9A],
        };
        assert_eq!(montar_annex_b(&bruto), bruto.data);
    }

    #[test]
    fn compactar_joga_fora_o_enchimento_de_cada_linha() {
        // Duas linhas de 3 pixels num plano de passo 5. Guardar o enchimento
        // enviesaria a imagem em um pixel por linha, que é o defeito clássico
        // deste ponto e o que não aparece num teste de tamanho.
        let plano = vec![1, 2, 3, 9, 9, 4, 5, 6, 9, 9];
        assert_eq!(compactar(&plano, 5, 3, 2), vec![1, 2, 3, 4, 5, 6]);
    }

    /// **A queda inteira, na máquina sem codificador de hardware**: armar com a
    /// enumeração restrita ao software entrega um codificador de que sai um
    /// quadro-chave em Annex-B.
    ///
    /// É a outra metade de `windows::testes::o_codificador_de_software_e_recusado_ao_armar`:
    /// aquele guarda a recusa, este guarda o que a pessoa vê — tela. Antes do
    /// conserto de 12/11/2026 o `armar` devolvia o «H264 Encoder MFT» de
    /// software, e todo quadro morria com `E_INVALIDARG` (0x80070057).
    ///
    /// Precisa do módulo do Cisco, que o produto não distribui: `SEELE_OPENH264`
    /// aponta para ele, como nos testes de `tests/`.
    #[cfg(target_os = "windows")]
    #[test]
    fn sem_codificador_de_hardware_a_tela_sai_por_software() {
        let mut pastas = Vec::new();
        if let Some(apontado) = std::env::var_os("SEELE_OPENH264") {
            let caminho = std::path::PathBuf::from(apontado);
            pastas.push(if caminho.is_dir() {
                caminho
            } else {
                caminho
                    .parent()
                    .map(std::path::PathBuf::from)
                    .unwrap_or(caminho)
            });
        }
        pastas.push(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("..")
                .join("..")
                .join("target"),
        );
        let biblioteca = match BibliotecaDeVideo::procurar_e_carregar(&pastas) {
            Ok(biblioteca) => biblioteca,
            Err(motivo) => {
                eprintln!(
                    "PULADO: {motivo}. Sem o módulo do Cisco não há para onde cair; \
                     aponte-o com SEELE_OPENH264."
                );
                return;
            }
        };

        let resolucao = Resolucao::P720;
        let config = ConfigDoCodificador {
            medidas: None,
            resolucao,
            cadencia: Cadencia::Q30,
            teto_bps: 2_000_000,
        };
        let mut codificador = armar_no_windows(&biblioteca, config, windows::Busca::SoDeSoftware)
            .expect("armar numa máquina sem codificador de hardware");

        let (largura, altura) = (resolucao.largura(), resolucao.altura());
        let mut primeiro = None;
        for passo in 0..20 {
            // Bordas duras, que é o conteúdo de uma tela de trabalho.
            let luma = (0..largura * altura)
                .map(|i| {
                    let (linha, coluna) = (i / largura, i % largura);
                    if ((coluna + passo) / 8 + linha / 12).is_multiple_of(2) {
                        235
                    } else {
                        16
                    }
                })
                .collect();
            let croma = vec![128_u8; largura.div_ceil(2) * altura.div_ceil(2)];
            let quadro = QuadroI420::novo(largura, altura, luma, croma.clone(), croma)
                .expect("os planos de um I420 montado aqui");
            if let Some(saiu) = codificador
                .codificar(&quadro, true)
                .expect("codificar numa máquina sem codificador de hardware")
            {
                primeiro = Some(saiu);
                break;
            }
        }
        let primeiro = primeiro.expect("nenhum quadro saiu em vinte entregas");
        assert!(primeiro.chave, "o primeiro quadro não é porta de entrada");
        assert_eq!(primeiro.bytes.get(..4), Some(&[0, 0, 0, 1][..]));
    }

    #[test]
    fn compactar_nao_entra_em_panico_com_um_passo_mentiroso() {
        // O passo vem de FFI. `specs/08-seguranca.md` é o motivo de
        // `indexing_slicing` ser aviso mesmo em teste: um número absurdo tem de
        // devolver pouco, nunca derrubar quem estava assistindo.
        assert!(compactar(&[1, 2, 3], 999, 3, 2).len() <= 6);
        assert_eq!(compactar(&[], 4, 2, 2), Vec::<u8>::new());
    }
}
