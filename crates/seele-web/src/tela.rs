//! **A tela que o PC compartilha pelo navegador** (Tarefa 3.10 da F4): o que
//! vai no fio, e com que medidas.
//!
//! Quem captura e codifica é o navegador (o `getDisplayMedia` e o
//! `VideoEncoder`, em `compartilhar-web.js`); quem diz o que vai no fluxo é
//! este módulo: o byte do tipo e a abertura da tela, o cabeçalho de cada quadro
//! (`seele_proto::screen`), e as medidas e a cadência que os limites pedidos
//! dão, pelos degraus do desktop.
//!
//! **Os degraus são os do desktop, e não cópias**: as três resoluções, as
//! quatro cadências, o teto da prova, o `medidas_para`, o codec e o teto da
//! câmera moram em `seele_proto::degraus`, de onde o `seele_video::codec` (que
//! é nativo e não vai para o `wasm`) também os lê.

use seele_proto::degraus;
use seele_proto::ids::ScreenId;
use seele_proto::screen::{
    cabecalho_de_quadro, ScreenCodec, ScreenHeader, ScreenSource, TipoDeQuadro, SCREEN_HEADER_LEN,
};
use seele_proto::stream::StreamType;
use seele_sessao::retrato::{LimitesDeTela, Prioridade};
use serde_json::{json, Value};

/// **O H.264 que o navegador codifica**: o
/// `seele_proto::degraus::CODEC_H264_DA_CASCA`, o mesmo da câmera do app.
///
/// Quem decide o perfil é quem codifica, e a casca não escreve perfil nenhum à
/// mão (o guarda
/// `the_decoder_profile_is_read_from_the_stream_and_never_spelled_out`). Quem
/// decodifica lê o perfil do SPS, como sempre.
pub const CODEC_DO_NAVEGADOR: &str = seele_proto::degraus::CODEC_H264_DA_CASCA;

/// **O piso de banda da tela da página**: o
/// `seele_proto::degraus::TETO_DA_PROVA_BPS`, o único teto que alguém mediu
/// (1,2 Mbps). Até a régua do quadro chegar à página, era o teto padrão, fixo
/// para qualquer degrau e cadência; agora o padrão sobe com a escolha
/// ([`teto_padrao_bps`]) e este é o chão: nem o padrão nem o recuo
/// ([`passo_do_recuo`]) descem abaixo dele. Uma banda escolhida abaixo dele
/// vale assim mesmo: a escolha é teto.
///
/// É também o que a câmera e a chamada pessoal continuam recebendo sem banda
/// escolhida ([`codificacao_como_pedida`]).
pub const PISO_DE_BANDA_BPS: u32 = seele_proto::degraus::TETO_DA_PROVA_BPS;

/// **O teto de banda da tela quando quem compartilha não escolheu um**: o
/// orçamento de nitidez do que de fato sai (`bits_por_quadro` são os bits de
/// nitidez das medidas codificadas) na cadência escolhida, nunca acima da
/// cadência de referência (30) e nunca abaixo de [`PISO_DE_BANDA_BPS`].
///
/// Para 720p cheio, que é o padrão da casca (com 60 quadros pedidos), dá
/// **2,79 Mbps**; para 540p, 1,56 Mbps; para 1080p, 6,24 Mbps. Uma janela menor
/// que o degrau paga pelos pixels dela: 800×600 dá 1,44 Mbps em qualquer
/// degrau acima, e não os 6,24 de 1080p (que seriam 0,43 bit por pixel).
///
/// # Por que este número, e não mais
///
/// - É o limiar a partir do qual o próprio desktop diz que o teto compra o
///   degrau (`seele_core::tela::TETO_ESTIMADO_PARA_720P_BPS` e o de 1080p, a
///   régua de 0,10 bit por pixel vezes 30 quadros). Um teto menor que este, no
///   degrau escolhido, é a imagem borrada do relato: 720p a 60 quadros em
///   1,2 Mbps eram 0,022 bit por pixel, um quinto do que texto pede.
/// - **É o único destes que tem medida**: no segundo adendo de
///   `docs/medidas/2026-11-10-tela-do-produto-sob-perda.md`, o produto inteiro
///   preso em 2790 kbps (720p, 30 quadros) passou sem perda a 32 ms e 29,9
///   quadros por segundo, nos primeiros 20 s e entre o 40º e o 60º. O app parte
///   **mais alto** que isto (5580 kbps, depois 4650) e desce pela sonda dele;
///   a página não tem sonda, e por isso fica no limiar e não acima.
/// - 1080p a 6,24 Mbps fica abaixo dos ≈9,3 Mbps que a fila do volume de
///   64 KiB deixou passar a 62 ms de ida e volta (item 8 da mesma medida; a
///   página tem a mesma fila, `LIMIAR_DO_VOLUME` em `rtc-web.js`). Com ida e
///   volta maior a vazão dessa fila cai (≈ 64 KiB ÷ ida e volta), e quem
///   segura isso é o recuo, e não este número.
/// - **Moderado também porque a página não vê a perna de quem hospeda**: o
///   servidor repassa os bytes a cada espectador, e o app divide a subida dele
///   por N (`TetoDeVideo`); a página não divide nada. Subir acima do limiar
///   empurraria esse custo para a subida do anfitrião.
#[must_use]
pub fn teto_padrao_bps(bits_por_quadro: u32, quadros_maximos: u32) -> u32 {
    let quadros = degraus::cadencia_ate(quadros_maximos).min(degraus::CADENCIA_DE_REFERENCIA);
    bits_por_quadro
        .saturating_mul(quadros)
        .max(PISO_DE_BANDA_BPS)
}

/// O que um quadro custa na tela da página, pelo eixo escolhido: a régua de
/// nitidez (`nitidez`, os bits das medidas que saem), ou três quartos dela para
/// movimento (as duas de `seele_proto::degraus`, as mesmas do
/// `seele_core::tela::cadencia_para`).
fn preco_do_quadro(nitidez: u32, prioridade: Prioridade) -> u32 {
    match prioridade {
        Prioridade::Nitidez => nitidez,
        Prioridade::Movimento => degraus::bits_por_quadro_em_movimento(nitidez),
    }
}

/// As medidas do degrau pedido na proporção da fonte, e nunca acima do que a
/// fonte tem.
fn medidas(limites: &LimitesDeTela, fonte_largura: u32, fonte_altura: u32) -> (u32, u32) {
    let degrau = degraus::degrau_ate(limites.altura_maxima);
    let (largura, altura) = degraus::medidas_para(degrau, fonte_largura, fonte_altura);
    // Nunca ampliar: uma janela pequena vai do tamanho dela. **Não é a conta
    // do app** (`seele_ffi::codificacao_da_camera` arredonda a fonte para par,
    // sem refazer a proporção): para uma fonte de lado ímpar as duas podem
    // diferir em 2 pixels. Ficou como estava.
    if fonte_largura > 0 && fonte_altura > 0 && fonte_altura < altura {
        degraus::medidas_para(
            (fonte_largura / 2 * 2, fonte_altura / 2 * 2),
            fonte_largura,
            fonte_altura,
        )
    } else {
        (largura, altura)
    }
}

/// **O que o codificador do navegador recebe para a tela**: as medidas, a
/// cadência, o teto de banda e a escada do recuo.
///
/// As medidas são as dos degraus do desktop (a mesma regra do
/// `limites_do_nucleo` da FFI, `seele_proto::degraus::degrau_ate`): o maior
/// degrau que cabe na altura pedida, e nunca acima do que a fonte tem.
///
/// **A cadência é a que o teto paga**, e não a pedida: a maior que cabe no
/// teto com os bits por quadro do que de fato sai (`seele_proto::degraus::
/// cadencia_que_cabe`, a conta do `seele_core::tela::cadencia_para`), nunca
/// acima da pedida. É o §2 — a resolução segura, o quadro cede —, e é tela:
/// texto tem de ser legível. O teto é o escolhido, ou [`teto_padrao_bps`].
///
/// **O preço é o das medidas codificadas, e não o do degrau**
/// (`seele_proto::degraus::bits_por_quadro_das_medidas`): nas medidas de um
/// degrau é o número do degrau (o mesmo do desktop), e uma janela menor que o
/// degrau, que sai do tamanho dela, paga pelos pixels que tem. O desktop cobra
/// pelo degrau; a diferença só aparece abaixo dele.
///
/// Uma banda escolhida de **zero** não é uma escolha (o codificador não sabe o
/// que fazer com `bitrate: 0`): vale como sem escolha.
///
/// Antes disto a cadência era a pedida e o teto, 1,2 Mbps fixos: com o padrão
/// da casca (720p, 60 quadros) cada quadro recebia 20 000 bits, 0,022 bit por
/// pixel, e a transmissão começava borrada. Agora o mesmo pedido dá 720p a 30
/// quadros em 2,79 Mbps, 0,10 bit por pixel.
///
/// `recuo` é a escada de [`escada_do_recuo`], que a página desce quando a fila
/// de escrita cresce ([`passo_do_recuo`]). Quem não a conhece (uma página
/// antiga) usa só os quatro números, que já são coerentes.
#[must_use]
pub fn codificacao(limites: &LimitesDeTela, fonte_largura: u32, fonte_altura: u32) -> Value {
    let (largura, altura) = medidas(limites, fonte_largura, fonte_altura);
    let nitidez = degraus::bits_por_quadro_das_medidas(largura, altura);
    let teto = limites
        .banda_bps
        .filter(|banda| *banda > 0)
        .unwrap_or_else(|| teto_padrao_bps(nitidez, limites.quadros_maximos));
    let preco = preco_do_quadro(nitidez, limites.prioridade);
    let quadros = degraus::cadencia_que_cabe(teto, preco, limites.quadros_maximos);
    let escada: Vec<Value> = escada_do_recuo(quadros, teto, preco)
        .into_iter()
        .map(|(quadros, banda)| json!([quadros, banda]))
        .collect();
    json!({
        "codec": CODEC_DO_NAVEGADOR,
        "largura": largura,
        "altura": altura,
        "quadros": quadros,
        "banda_bps": teto,
        "recuo": { "degraus": escada },
    })
}

/// **A codificação de antes, com a cadência e a banda como pedidas**: a
/// cadência pedida pelo degrau de baixo, e a banda escolhida ou
/// [`PISO_DE_BANDA_BPS`]. Sem escada de recuo.
///
/// Ficou para quem a mudança da tela não alcança, de propósito:
///
/// - **a câmera**, que tem o teto dela (720p a 30) e uma diferença conhecida
///   com o app na banda (`seele_proto::degraus::banda_da_camera`), à espera de
///   decisão do dono;
/// - **a chamada pessoal** (`chamada.rs`), que passa 1,2 Mbps escolhidos pelo
///   padrão do JavaScript (`compartilhar-pessoal-web.js`). Pela regra da tela,
///   720p em 1,2 Mbps dariam 8 quadros; mudar o padrão dela pede conhecer o
///   enlace dela, que não é o da sala.
#[must_use]
pub fn codificacao_como_pedida(
    limites: &LimitesDeTela,
    fonte_largura: u32,
    fonte_altura: u32,
) -> Value {
    let (largura, altura) = medidas(limites, fonte_largura, fonte_altura);
    json!({
        "codec": CODEC_DO_NAVEGADOR,
        "largura": largura,
        "altura": altura,
        "quadros": degraus::cadencia_ate(limites.quadros_maximos),
        "banda_bps": limites.banda_bps.unwrap_or(PISO_DE_BANDA_BPS),
    })
}

// ------------------------------------------------- o recuo da tela da página

/// **A escada do recuo**: os pares (quadros, banda) por onde a tela da página
/// desce quando a fila cresce, do primeiro (o que a abertura configura) ao
/// último.
///
/// **Primeiro a cadência, depois a banda**, e a nitidez por quadro segura em
/// cada degrau: cada cadência abaixo da inicial leva a banda que paga os bits
/// por quadro dela (`quadros × preço`), entre o piso e o teto; e, chegada a
/// menor cadência, um último degrau leva a banda ao piso. O piso é
/// [`PISO_DE_BANDA_BPS`] (1,2 Mbps a 8 quadros), ou o teto escolhido, se a
/// escolha foi menor: o recuo nunca passa da escolha.
///
/// Para o padrão de 720p: 30 quadros em 2,79 Mbps, 15 em 1,395 Mbps, 8 em
/// 1,2 Mbps. Para 1080p: 30 em 6,24, 15 em 3,12, 8 em 1,664, 8 em 1,2.
///
/// **Com uma banda escolhida de 1,2 Mbps ou menos, a banda nunca desce**: o
/// piso é a própria escolha. Só a cadência pode ceder, e só se ela começou
/// acima de 8 — o que, nesse teto, quer dizer uma imagem pequena (540p, ou uma
/// janela menor). A 720p ou mais a escada tem um degrau só, e **não há
/// recuo**: a página manda o que a pessoa escolheu, e a fila que crescer fica
/// por conta do descarte de quadros que já existia.
#[must_use]
pub fn escada_do_recuo(quadros: u32, teto_bps: u32, preco_do_quadro: u32) -> Vec<(u32, u32)> {
    let piso = PISO_DE_BANDA_BPS.min(teto_bps);
    let mut escada = vec![(quadros, teto_bps)];
    for hz in degraus::CADENCIAS.iter().rev().filter(|hz| **hz < quadros) {
        escada.push((
            *hz,
            hz.saturating_mul(preco_do_quadro).clamp(piso, teto_bps),
        ));
    }
    // Chegada a menor cadência, a banda desce ao piso.
    if let Some(&(menor, banda)) = escada.last() {
        if banda > piso {
            escada.push((menor, piso));
        }
    }
    escada.dedup();
    escada
}

/// **A fila que conta como cheia**, em milissegundos: a idade do pedaço mais
/// velho que ainda espera a escrita do fluxo.
///
/// O vídeo da página vai por um canal confiável (ADR 0066): banda de menos não
/// vira perda, vira **atraso crescente**, e a fila de escrita é onde ele
/// aparece primeiro. A página não lê perda nem banda do caminho; a idade da
/// fila é de graça e é dela.
///
/// 400 ms é bem mais que um quadro-chave na banda do degrau: a chave de 1080p
/// (65 KiB, a medida do ADR 0066) leva uns 85 ms a 6,24 Mbps. No piso
/// (1,2 Mbps) a mesma chave leva uns 440 ms e passa do limiar por um instante,
/// mas não fica acima dele por [`FILA_CHEIA_POR_MS`] seguidos: uma chave
/// sozinha não derruba degrau, uma fila que não escoa derruba.
pub const FILA_CHEIA_MS: f64 = 400.0;

/// Quanto tempo a fila tem de ficar cheia, sem interrupção, para a tela descer
/// um degrau.
pub const FILA_CHEIA_POR_MS: f64 = 1_000.0;

/// O menor intervalo entre duas descidas: o tempo de a fila que já estava lá
/// escoar na banda nova antes de ser lida como falta de banda outra vez.
pub const ENTRE_DESCIDAS_MS: f64 = 3_000.0;

/// **A fila que conta como folgada**, em milissegundos. Entre esta e
/// [`FILA_CHEIA_MS`] o recuo não conta nada: é a histerese que impede a tela
/// de oscilar em torno de um limiar só.
pub const FILA_FOLGADA_MS: f64 = 50.0;

/// Quanto tempo a fila tem de ficar folgada para a tela subir um degrau, da
/// primeira vez: dez vezes o que a descida pede, porque descer cedo demais
/// custa nitidez e subir cedo demais custa atraso.
pub const FOLGA_MINIMA_MS: f64 = 10_000.0;

/// A espera mais longa para subir: cada subida que volta a descer dentro de
/// [`SUBIDA_QUE_FALHOU_MS`] dobra a espera da próxima, até aqui.
pub const FOLGA_MAXIMA_MS: f64 = 80_000.0;

/// Uma descida até este tempo depois de uma subida diz que a subida não
/// coube.
pub const SUBIDA_QUE_FALHOU_MS: f64 = 30_000.0;

/// **O estado do recuo da tela da página**, que a página guarda e devolve a
/// cada medida. Os tempos são do relógio da página (`performance.now()`), em
/// milissegundos.
#[derive(Debug, Clone, PartialEq)]
pub struct Recuo {
    /// O degrau da escada em que a tela está (0 é o da abertura).
    pub degrau: usize,
    /// Desde quando a fila está cheia, sem interrupção.
    pub cheia_desde_ms: Option<f64>,
    /// Desde quando a fila está folgada, sem interrupção.
    pub folgada_desde_ms: Option<f64>,
    /// A última descida.
    pub ultima_descida_ms: Option<f64>,
    /// A última subida.
    pub ultima_subida_ms: Option<f64>,
    /// Quanto tempo de folga a próxima subida pede.
    pub folga_exigida_ms: f64,
}

impl Default for Recuo {
    fn default() -> Self {
        Self {
            degrau: 0,
            cheia_desde_ms: None,
            folgada_desde_ms: None,
            ultima_descida_ms: None,
            ultima_subida_ms: None,
            folga_exigida_ms: FOLGA_MINIMA_MS,
        }
    }
}

/// **Um passo da máquina do recuo**: o estado de agora, dada a idade da fila.
///
/// - **Desce um degrau** quando a fila passou de [`FILA_CHEIA_MS`] por
///   [`FILA_CHEIA_POR_MS`] seguidos e a última descida tem mais de
///   [`ENTRE_DESCIDAS_MS`]. Uma descida logo depois de uma subida (menos de
///   [`SUBIDA_QUE_FALHOU_MS`]) dobra a folga que a próxima subida pede.
/// - **Sobe um degrau** quando a fila ficou abaixo de [`FILA_FOLGADA_MS`] pela
///   folga exigida (de [`FOLGA_MINIMA_MS`] a [`FOLGA_MAXIMA_MS`]).
/// - Nunca passa do primeiro degrau (o teto) nem do último (o piso).
///
/// **`descartou` conta como fila cheia**, qualquer que seja a idade: a página
/// diz se, desde a última medida, jogou fora um quadro porque a fila de
/// escrita estava no teto dela (`FILA_DA_TELA`, oito escritas, em
/// `compartilhar-web.js`). Sem isto a idade satura **abaixo** do limiar: oito
/// escritas são uns 270 ms de vídeo a 30 quadros, e menos ainda com o som da
/// tela, que escreve 50 vezes por segundo na mesma fila. A fila ficaria presa
/// no teto do descarte, com uma chave a cada descarte, e o recuo parado —
/// justo o caso que ele existe para tirar.
///
/// Uma idade que não é um número finito não diz nada: os relógios recomeçam e
/// o degrau fica.
#[must_use]
pub fn passo_do_recuo(
    estado: &Recuo,
    degraus_da_escada: usize,
    agora_ms: f64,
    fila_ms: f64,
    descartou: bool,
) -> Recuo {
    // `f64::max` ignora um `NaN`: um descarte vale como fila cheia sempre.
    let fila_ms = if descartou {
        fila_ms.max(FILA_CHEIA_MS)
    } else {
        fila_ms
    };
    let mut novo = estado.clone();
    let ultimo = degraus_da_escada.saturating_sub(1);
    novo.degrau = novo.degrau.min(ultimo);
    if !fila_ms.is_finite() || !agora_ms.is_finite() {
        novo.cheia_desde_ms = None;
        novo.folgada_desde_ms = None;
        return novo;
    }
    if fila_ms >= FILA_CHEIA_MS {
        novo.folgada_desde_ms = None;
        let desde = *novo.cheia_desde_ms.get_or_insert(agora_ms);
        let descansou = novo
            .ultima_descida_ms
            .is_none_or(|descida| agora_ms - descida >= ENTRE_DESCIDAS_MS);
        if agora_ms - desde >= FILA_CHEIA_POR_MS && descansou && novo.degrau < ultimo {
            novo.degrau += 1;
            novo.cheia_desde_ms = None;
            novo.ultima_descida_ms = Some(agora_ms);
            let subida_falhou = novo
                .ultima_subida_ms
                .is_some_and(|subida| agora_ms - subida < SUBIDA_QUE_FALHOU_MS);
            novo.folga_exigida_ms = if subida_falhou {
                (novo.folga_exigida_ms * 2.0).min(FOLGA_MAXIMA_MS)
            } else {
                FOLGA_MINIMA_MS
            };
        }
    } else if fila_ms <= FILA_FOLGADA_MS {
        novo.cheia_desde_ms = None;
        let desde = *novo.folgada_desde_ms.get_or_insert(agora_ms);
        if agora_ms - desde >= novo.folga_exigida_ms && novo.degrau > 0 {
            novo.degrau -= 1;
            novo.folgada_desde_ms = None;
            novo.ultima_subida_ms = Some(agora_ms);
        }
    } else {
        novo.cheia_desde_ms = None;
        novo.folgada_desde_ms = None;
    }
    novo
}

impl Recuo {
    /// O estado em JSON, como a página o guarda.
    #[must_use]
    pub fn em_json(&self) -> Value {
        json!({
            "degrau": self.degrau,
            "cheia_desde_ms": self.cheia_desde_ms,
            "folgada_desde_ms": self.folgada_desde_ms,
            "ultima_descida_ms": self.ultima_descida_ms,
            "ultima_subida_ms": self.ultima_subida_ms,
            "folga_exigida_ms": self.folga_exigida_ms,
        })
    }

    /// O estado que a página guardou; `null` (ou ausente) é o começo. `None`
    /// para um estado que não é deste formato.
    #[must_use]
    pub fn de_json(valor: &Value) -> Option<Self> {
        if valor.is_null() {
            return Some(Self::default());
        }
        let objeto = valor.as_object()?;
        let tempo = |nome: &str| -> Option<Option<f64>> {
            match objeto.get(nome) {
                None | Some(Value::Null) => Some(None),
                Some(numero) => numero.as_f64().map(Some),
            }
        };
        Some(Self {
            degrau: usize::try_from(objeto.get("degrau")?.as_u64()?).ok()?,
            cheia_desde_ms: tempo("cheia_desde_ms")?,
            folgada_desde_ms: tempo("folgada_desde_ms")?,
            ultima_descida_ms: tempo("ultima_descida_ms")?,
            ultima_subida_ms: tempo("ultima_subida_ms")?,
            folga_exigida_ms: objeto
                .get("folga_exigida_ms")?
                .as_f64()?
                .clamp(FOLGA_MINIMA_MS, FOLGA_MAXIMA_MS),
        })
    }
}

/// **O recuo pela fronteira**: `{ degraus, estado, agora_ms, fila_ms,
/// descartou }` → `{ estado, quadros, banda_bps, mudou }`, com `degraus` a
/// escada de [`codificacao`], `estado` o que a última resposta devolveu (`null`
/// no começo) e `descartou` (opcional, falso se ausente) o de
/// [`passo_do_recuo`]. `mudou` diz se o degrau trocou, e só então a página
/// reconfigura o codificador. `None` para um pedido fora do formato, inclusive
/// um degrau de zero quadros ou zero bits: ele chegaria ao `VideoEncoder` como
/// `bitrate: 0`.
#[must_use]
pub fn recuo_pela_fronteira(pedido: &Value) -> Option<Value> {
    let escada: Vec<(u32, u32)> = pedido
        .get("degraus")?
        .as_array()?
        .iter()
        .map(|par| {
            let par = par.as_array()?;
            let numero = |valor: &Value| u32::try_from(valor.as_u64()?).ok();
            match par.as_slice() {
                [quadros, banda] => Some((numero(quadros)?, numero(banda)?))
                    .filter(|(quadros, banda)| *quadros > 0 && *banda > 0),
                _ => None,
            }
        })
        .collect::<Option<_>>()?;
    let antes = Recuo::de_json(pedido.get("estado").unwrap_or(&Value::Null))?;
    let agora_ms = pedido.get("agora_ms")?.as_f64()?;
    let fila_ms = pedido.get("fila_ms")?.as_f64()?;
    let descartou = match pedido.get("descartou") {
        None | Some(Value::Null) => false,
        Some(valor) => valor.as_bool()?,
    };
    let depois = passo_do_recuo(&antes, escada.len(), agora_ms, fila_ms, descartou);
    let (quadros, banda) = *escada.get(depois.degrau)?;
    Some(json!({
        "estado": depois.em_json(),
        "quadros": quadros,
        "banda_bps": banda,
        "mudou": depois.degrau != antes.degrau,
    }))
}

/// O nome com que a fonte de uma transmissão atravessa para a casca, no
/// `source` do `ScreenOpened`: o mesmo texto do `seele_ffi::ScreenKind`, que a
/// conformidade (`dois_produtores_da_tela.rs`) prende ao do desktop.
#[must_use]
pub const fn nome_da_fonte(fonte: ScreenSource) -> &'static str {
    match fonte {
        ScreenSource::Monitor => "monitor",
        ScreenSource::Window => "window",
        ScreenSource::Camera => "camera",
    }
}

/// A fonte que a página declara, pelo nome de [`nome_da_fonte`]. `None` para
/// um nome que não existe: a abertura não sai com uma fonte adivinhada.
#[must_use]
pub fn fonte_de(nome: &str) -> Option<ScreenSource> {
    [
        ScreenSource::Monitor,
        ScreenSource::Window,
        ScreenSource::Camera,
    ]
    .into_iter()
    .find(|fonte| nome_da_fonte(*fonte) == nome)
}

/// Os limites de uma câmera: os pedidos, nunca acima do teto da câmera
/// (`seele_proto::degraus::TETO_DA_CAMERA`, 720p a 30, o mesmo do app), e sem
/// som — a voz de quem fala já vai pela voz.
#[must_use]
pub fn limites_da_camera(limites: &LimitesDeTela) -> LimitesDeTela {
    let (altura, quadros) = degraus::TETO_DA_CAMERA;
    LimitesDeTela {
        altura_maxima: limites.altura_maxima.min(altura),
        quadros_maximos: limites.quadros_maximos.min(quadros),
        prioridade: seele_sessao::retrato::Prioridade::Movimento,
        com_som: false,
        // **Sem teto de banda: diferença conhecida, à espera de decisão do
        // dono.** O app passa o teto que a medida de 10/11/2026 pediu
        // (`seele_ffi::teto_de_banda_da_camera`); a página passa `None`, e o
        // pedido segue como veio. A conta é a mesma, e o teto é o parâmetro.
        banda_bps: degraus::banda_da_camera(limites.banda_bps, None),
    }
}

/// **O portão da câmera**, feito à mão: a fonte 2 nasceu no protocolo 13, e
/// as tabelas `desde` do `seele-proto` cobrem mensagens de controle, e não um
/// byte de cabeçalho de fluxo. Um servidor do 12 anunciaria a transmissão à
/// sala e recusaria a abertura dela; aqui o pedido não chega a sair, e o erro
/// é o mesmo `ServidorAntigo` dos verbos do 13.
///
/// # Errors
///
/// [`seele_sessao::perfil::ErroDoPerfil::ServidorAntigo`], com os dois números.
pub fn portao_da_fonte(
    fonte: ScreenSource,
    negociado: u8,
) -> Result<(), seele_sessao::perfil::ErroDoPerfil> {
    if negociado < fonte.desde() {
        return Err(seele_sessao::perfil::ErroDoPerfil::ServidorAntigo {
            negociado,
            exige: fonte.desde(),
        });
    }
    Ok(())
}

/// O começo do fluxo da tela: o byte do tipo e a abertura (o H.264 Baseline
/// que o navegador codifica).
///
/// # Errors
///
/// A abertura que o `seele-proto` recusa (uma medida fora da faixa).
pub fn abertura(
    tela: u32,
    fonte: ScreenSource,
    largura: u16,
    altura: u16,
) -> Result<Vec<u8>, String> {
    let mut abertura = [0_u8; SCREEN_HEADER_LEN];
    ScreenHeader {
        version: 1,
        screen: ScreenId(tela),
        source: fonte,
        codec: ScreenCodec::H264Baseline,
        width: largura,
        height: altura,
    }
    .encode(&mut abertura)
    .map_err(|erro| erro.to_string())?;
    let mut fluxo = vec![StreamType::Screen.byte()];
    fluxo.extend(abertura);
    Ok(fluxo)
}

/// O cabeçalho de um quadro: o tipo (0 comum, 1 chave, 2 som) e o tamanho.
/// `None` para um tipo que não existe.
#[must_use]
pub fn cabecalho(tipo: u32, tamanho: u32) -> Option<[u8; 5]> {
    let tipo = match tipo {
        0 => TipoDeQuadro::Comum,
        1 => TipoDeQuadro::Chave,
        2 => TipoDeQuadro::Som,
        _ => return None,
    };
    Some(cabecalho_de_quadro(tipo, tamanho))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

    use super::*;
    use crate::fluxos::{FluxoQueChega, Passo};
    use seele_sessao::retrato::Prioridade;

    fn limites(altura: u32, quadros: u32, banda: Option<u32>) -> LimitesDeTela {
        LimitesDeTela {
            banda_bps: banda,
            altura_maxima: altura,
            quadros_maximos: quadros,
            prioridade: Prioridade::default(),
            com_som: true,
        }
    }

    #[test]
    fn os_limites_caem_no_degrau_de_baixo_e_nunca_ampliam() {
        assert_eq!(
            codificacao(&limites(1000, 25, None), 1920, 1080),
            json!({
                "codec": CODEC_DO_NAVEGADOR, "largura": 1280, "altura": 720,
                "quadros": 15, "banda_bps": 1_395_000,
                "recuo": { "degraus": [[15, 1_395_000], [8, 1_200_000]] },
            })
        );
        assert_eq!(
            codificacao(&limites(100, 1, Some(500_000)), 1920, 1080)["altura"],
            540
        );
        assert_eq!(
            codificacao(&limites(1080, 60, None), 800, 600)["altura"],
            600
        );
    }

    #[test]
    fn o_fluxo_que_sai_e_o_que_o_leitor_le() {
        let mut fluxo = abertura(7, ScreenSource::Monitor, 1280, 720).unwrap();
        for (tipo, corpo) in [(1_u32, &b"chave"[..]), (2, b"som"), (0, b"comum")] {
            fluxo.extend(cabecalho(tipo, u32::try_from(corpo.len()).unwrap()).unwrap());
            fluxo.extend(corpo);
        }
        let mut leitor = FluxoQueChega::novo();
        let passos = leitor.chegou(&fluxo);
        assert!(
            matches!(&passos[0], Passo::Evento(evento) if evento["ScreenOpened"]["screen"] == 7)
        );
        assert!(matches!(&passos[2], Passo::SomDaTela { tela: 7, .. }));
        assert_eq!(passos.len(), 4);
        assert_eq!(cabecalho(9, 1), None);
    }

    /// **A câmera sai com a fonte 2 e é lida como câmera**, e o portão a
    /// recusa para um servidor do 12 — a tela e a janela, que ele conhece,
    /// continuam passando.
    #[test]
    fn a_camera_abre_com_a_fonte_dela_e_o_portao_a_recusa_no_doze() {
        let fluxo = abertura(7, ScreenSource::Camera, 1280, 720).unwrap();
        assert_eq!(fluxo[1 + 5], 2, "a câmera não saiu como a fonte 2");
        let passos = FluxoQueChega::novo().chegou(&fluxo);
        assert!(
            matches!(&passos[0], Passo::Evento(evento) if evento["ScreenOpened"]["source"] == "camera")
        );

        assert_eq!(
            portao_da_fonte(ScreenSource::Camera, 12),
            Err(seele_sessao::perfil::ErroDoPerfil::ServidorAntigo {
                negociado: 12,
                exige: 13
            })
        );
        assert_eq!(portao_da_fonte(ScreenSource::Camera, 13), Ok(()));
        assert_eq!(portao_da_fonte(ScreenSource::Window, 12), Ok(()));
        assert_eq!(portao_da_fonte(ScreenSource::Monitor, 10), Ok(()));
    }

    /// Os nomes vão e voltam, e um nome que não existe não vira fonte nenhuma.
    #[test]
    fn a_fonte_atravessa_pelo_nome_e_um_nome_estranho_nao_e_adivinhado() {
        for fonte in [
            ScreenSource::Monitor,
            ScreenSource::Window,
            ScreenSource::Camera,
        ] {
            assert_eq!(fonte_de(nome_da_fonte(fonte)), Some(fonte));
        }
        assert_eq!(fonte_de("tela"), None);
    }

    /// **A câmera nunca passa de 720p a 30, e vai sem som**, peça a casca o
    /// que pedir.
    #[test]
    fn os_limites_da_camera_tem_teto_e_nao_levam_som() {
        let pedidos = limites(1080, 60, Some(900_000));
        let da_camera = limites_da_camera(&pedidos);
        assert_eq!(
            (da_camera.altura_maxima, da_camera.quadros_maximos),
            degraus::TETO_DA_CAMERA
        );
        assert!(!da_camera.com_som);
        assert_eq!(da_camera.banda_bps, Some(900_000));
        assert_eq!(
            limites_da_camera(&limites(540, 15, None)).altura_maxima,
            540
        );
        assert_eq!(
            codificacao_como_pedida(&da_camera, 1280, 720)["quadros"],
            30,
            "a cadência da câmera não saiu pelos degraus"
        );
    }

    /// Bits por pixel por quadro de uma codificação.
    fn bits_por_pixel(codificacao: &Value) -> f64 {
        let numero = |nome: &str| codificacao[nome].as_f64().unwrap();
        numero("banda_bps") / numero("quadros") / (numero("largura") * numero("altura"))
    }

    /// **O relato: «as transmissões começam numa qualidade péssima».** O
    /// pedido padrão da casca (720p, 60 quadros, sem banda) saía a 60 quadros
    /// em 1,2 Mbps, 0,022 bit por pixel. Agora sai a 30 quadros em 2,79 Mbps,
    /// e cada quadro passa o piso de nitidez de 0,10.
    #[test]
    fn o_padrao_da_casca_sai_com_cadencia_e_banda_coerentes() {
        let padrao = codificacao(&limites(720, 60, None), 1920, 1080);
        assert_eq!(
            (&padrao["altura"], &padrao["quadros"], &padrao["banda_bps"]),
            (&json!(720), &json!(30), &json!(2_790_000))
        );
        assert!(bits_por_pixel(&padrao) >= 0.10, "{padrao}");
        // Os três degraus cheios, sem banda escolhida: o orçamento de 30
        // quadros de cada um. Numa tela que não é 16:9 (o MacBook) as medidas
        // ficam um pouco abaixo do orçamento de pixels, e o preço também. Em
        // todas, 0,10 bit por pixel.
        for (altura, banda) in [(540, 1_560_000_u32), (720, 2_790_000), (1080, 6_240_000)] {
            let cheia = codificacao(&limites(altura, 60, None), 3840, 2160);
            assert_eq!(
                (&cheia["quadros"], &cheia["banda_bps"]),
                (&json!(30), &json!(banda))
            );
            assert!(bits_por_pixel(&cheia) >= 0.10, "{cheia}");
            let macbook = codificacao(&limites(altura, 60, None), 3024, 1964);
            assert_eq!(macbook["quadros"], 30);
            assert!(macbook["banda_bps"].as_u64().unwrap() <= u64::from(banda));
            assert!(bits_por_pixel(&macbook) >= 0.10, "{macbook}");
        }
        // Sem banda escolhida, o teto padrão acompanha a cadência pedida, sem
        // descer do piso: 720p a 8 quadros não ganha 2,79 Mbps.
        let (p720, p1080) = (degraus::bits_por_quadro(1), degraus::bits_por_quadro(2));
        assert_eq!(teto_padrao_bps(p720, 8), PISO_DE_BANDA_BPS);
        assert_eq!(teto_padrao_bps(p720, 15), 1_395_000);
        assert_eq!(teto_padrao_bps(p1080, 8), 1_664_000);
        assert_eq!(
            teto_padrao_bps(p1080, 60),
            6_240_000,
            "passou da cadência de referência"
        );
    }

    /// **A banda escolhida vale**, e o que ela não paga sai em quadros, e não
    /// em nitidez.
    #[test]
    fn a_banda_escolhida_e_respeitada_e_a_cadencia_cede() {
        let estreita = codificacao(&limites(720, 60, Some(1_200_000)), 1920, 1080);
        assert_eq!(
            (&estreita["quadros"], &estreita["banda_bps"]),
            (&json!(8), &json!(1_200_000))
        );
        let larga = codificacao(&limites(720, 60, Some(8_000_000)), 1920, 1080);
        assert_eq!(
            (&larga["quadros"], &larga["banda_bps"]),
            (&json!(60), &json!(8_000_000))
        );
        // Abaixo do piso, a escolha ainda manda: o piso é do padrão e do recuo,
        // e não da pessoa.
        let menor = codificacao(&limites(540, 30, Some(500_000)), 1920, 1080);
        assert_eq!(
            (&menor["quadros"], &menor["banda_bps"]),
            (&json!(8), &json!(500_000))
        );
        assert_eq!(menor["recuo"]["degraus"], json!([[8, 500_000]]));
        // Movimento paga três quartos por quadro, como no app.
        let mut movimento = limites(720, 60, Some(4_000_000));
        movimento.prioridade = Prioridade::Movimento;
        assert_eq!(codificacao(&movimento, 1920, 1080)["quadros"], 30);
        assert_eq!(
            codificacao(&limites(720, 60, Some(4_000_000)), 1920, 1080)["quadros"],
            30
        );
        movimento.banda_bps = Some(2_500_000);
        assert_eq!(codificacao(&movimento, 1920, 1080)["quadros"], 30);
        assert_eq!(
            codificacao(&limites(720, 60, Some(2_500_000)), 1920, 1080)["quadros"],
            15
        );
    }

    /// **A câmera e a chamada pessoal ficam com a codificação de antes**, número
    /// por número: a cadência pedida, e a banda escolhida ou 1,2 Mbps.
    #[test]
    fn a_codificacao_como_pedida_e_a_de_antes() {
        assert_eq!(
            codificacao_como_pedida(&limites(1000, 25, None), 1920, 1080),
            json!({ "codec": CODEC_DO_NAVEGADOR, "largura": 1280, "altura": 720, "quadros": 15, "banda_bps": 1_200_000 })
        );
        assert_eq!(
            codificacao_como_pedida(&limites(720, 30, Some(1_200_000)), 1920, 1080)["quadros"],
            30
        );
        assert_eq!(PISO_DE_BANDA_BPS, 1_200_000);
    }

    #[test]
    fn a_escada_desce_primeiro_a_cadencia_e_depois_a_banda() {
        let preco = degraus::bits_por_quadro;
        assert_eq!(
            escada_do_recuo(30, 2_790_000, preco(1)),
            vec![(30, 2_790_000), (15, 1_395_000), (8, 1_200_000)]
        );
        assert_eq!(
            escada_do_recuo(30, 6_240_000, preco(2)),
            vec![
                (30, 6_240_000),
                (15, 3_120_000),
                (8, 1_664_000),
                (8, 1_200_000)
            ]
        );
        assert_eq!(
            escada_do_recuo(30, 1_560_000, preco(0)),
            vec![(30, 1_560_000), (15, 1_200_000), (8, 1_200_000)]
        );
        assert_eq!(
            escada_do_recuo(60, 8_000_000, preco(1)),
            vec![
                (60, 8_000_000),
                (30, 2_790_000),
                (15, 1_395_000),
                (8, 1_200_000)
            ]
        );
        assert_eq!(
            escada_do_recuo(8, 1_200_000, preco(1)),
            vec![(8, 1_200_000)]
        );
        // Nenhum degrau passa do teto nem desce do piso, e nenhum sobe.
        for (quadros, teto, indice) in [(30, 2_790_000, 1), (60, 8_000_000, 2), (15, 900_000, 0)] {
            let escada = escada_do_recuo(quadros, teto, preco(indice));
            assert!(escada
                .windows(2)
                .all(|par| par[1].0 <= par[0].0 && par[1].1 <= par[0].1));
            assert!(escada
                .iter()
                .all(|(q, b)| *q >= 8 && *b <= teto && *b >= PISO_DE_BANDA_BPS.min(teto)));
        }
    }

    /// Roda a máquina com uma fila fixa de `ms_de_fila`, de 250 em 250 ms, por
    /// `duracao_ms`, a partir de `agora`. Devolve o estado e o novo agora.
    fn rodar(
        mut estado: Recuo,
        degraus: usize,
        agora: f64,
        duracao_ms: f64,
        ms_de_fila: f64,
    ) -> (Recuo, f64) {
        let mut t = agora;
        while t < agora + duracao_ms {
            t += 250.0;
            estado = passo_do_recuo(&estado, degraus, t, ms_de_fila, false);
        }
        (estado, t)
    }

    #[test]
    fn o_recuo_desce_com_a_fila_cheia_e_respeita_o_piso() {
        // Fila cheia por menos que o sustento: nada.
        let (estado, _) = rodar(Recuo::default(), 3, 0.0, 750.0, 900.0);
        assert_eq!(estado.degrau, 0);
        // Por mais que o sustento: um degrau, e não dois, até o intervalo
        // entre descidas passar.
        let (estado, t) = rodar(Recuo::default(), 3, 0.0, 2_500.0, 900.0);
        assert_eq!(estado.degrau, 1);
        // Cheia para sempre: desce até o último e para lá.
        let (estado, _) = rodar(estado, 3, t, 60_000.0, 900.0);
        assert_eq!(estado.degrau, 2, "passou do piso");
        // Uma chave sozinha (fila alta por meio segundo) não derruba nada.
        let (estado, t) = rodar(Recuo::default(), 3, 0.0, 500.0, 900.0);
        let (estado, _) = rodar(estado, 3, t, 2_000.0, 10.0);
        assert_eq!(estado.degrau, 0);
    }

    #[test]
    fn o_recuo_sobe_com_folga_e_respeita_o_teto() {
        let (descido, t) = rodar(Recuo::default(), 3, 0.0, 5_000.0, 900.0);
        assert_eq!(descido.degrau, 2);
        // Folga por menos que a mínima: fica.
        let (estado, _) = rodar(descido.clone(), 3, t, FOLGA_MINIMA_MS - 500.0, 0.0);
        assert_eq!(estado.degrau, 2);
        // Folga pela mínima: um degrau. Folga para sempre: até o teto, e não além.
        let (estado, t2) = rodar(descido, 3, t, FOLGA_MINIMA_MS + 250.0, 0.0);
        assert_eq!(estado.degrau, 1);
        let (estado, _) = rodar(estado, 3, t2, 120_000.0, 0.0);
        assert_eq!(estado.degrau, 0, "não voltou ao teto");
        // Uma fila no meio (entre folgada e cheia) não conta para lado nenhum.
        let (estado, _) = rodar(
            Recuo {
                degrau: 1,
                ..Recuo::default()
            },
            3,
            0.0,
            120_000.0,
            200.0,
        );
        assert_eq!(estado.degrau, 1);
    }

    /// **Não oscila**: um caminho que só cabe no degrau 1 faz a tela subir e
    /// descer, e cada subida que volta a descer dobra a espera da próxima. Em
    /// cinco minutos, poucas trocas, e cada vez mais espaçadas.
    #[test]
    fn o_recuo_nao_oscila_num_caminho_que_so_cabe_no_degrau_de_baixo() {
        let mut estado = Recuo {
            degrau: 1,
            ..Recuo::default()
        };
        let mut trocas = Vec::new();
        let mut t = 0.0;
        while t < 300_000.0 {
            t += 250.0;
            // No degrau 0 a fila enche; no 1, folga.
            let fila = if estado.degrau == 0 { 900.0 } else { 0.0 };
            let antes = estado.degrau;
            estado = passo_do_recuo(&estado, 3, t, fila, false);
            if estado.degrau != antes {
                trocas.push(t);
            }
        }
        assert!(
            trocas.len() <= 10,
            "trocou {} vezes: {trocas:?}",
            trocas.len()
        );
        let intervalos: Vec<f64> = trocas.windows(2).map(|par| par[1] - par[0]).collect();
        let subidas: Vec<f64> = intervalos.iter().copied().skip(1).step_by(2).collect();
        assert!(
            subidas.windows(2).all(|par| par[1] >= par[0]),
            "a espera para subir não cresceu: {intervalos:?}"
        );
        assert!(estado.folga_exigida_ms >= FOLGA_MINIMA_MS * 4.0);
        assert!(estado.folga_exigida_ms <= FOLGA_MAXIMA_MS);
    }

    #[test]
    fn o_recuo_pela_fronteira_diz_o_degrau_e_quando_mudou() {
        let degraus = json!([[30, 2_790_000], [15, 1_395_000], [8, 1_200_000]]);
        let primeiro = recuo_pela_fronteira(&json!({
            "degraus": degraus, "estado": null, "agora_ms": 0.0, "fila_ms": 900.0
        }))
        .unwrap();
        assert_eq!(
            (
                &primeiro["quadros"],
                &primeiro["banda_bps"],
                &primeiro["mudou"]
            ),
            (&json!(30), &json!(2_790_000), &json!(false))
        );
        let segundo = recuo_pela_fronteira(&json!({
            "degraus": degraus, "estado": primeiro["estado"], "agora_ms": 1_250.0, "fila_ms": 900.0
        }))
        .unwrap();
        assert_eq!(
            (
                &segundo["quadros"],
                &segundo["banda_bps"],
                &segundo["mudou"]
            ),
            (&json!(15), &json!(1_395_000), &json!(true))
        );
        // O estado vai e volta igual.
        let estado = Recuo::de_json(&segundo["estado"]).unwrap();
        assert_eq!(Recuo::de_json(&estado.em_json()), Some(estado));
        // Fora do formato: nada.
        for torto in [
            json!({ "degraus": [], "estado": null, "agora_ms": 0.0, "fila_ms": 0.0 }),
            json!({ "degraus": [[30]], "estado": null, "agora_ms": 0.0, "fila_ms": 0.0 }),
            json!({ "degraus": degraus, "estado": { "degrau": "um" }, "agora_ms": 0.0, "fila_ms": 0.0 }),
            json!({ "degraus": degraus, "estado": null, "fila_ms": 0.0 }),
        ] {
            assert_eq!(recuo_pela_fronteira(&torto), None, "{torto}");
        }
        // Um estado de uma escada maior não sai da escada desta.
        let fora = recuo_pela_fronteira(&json!({
            "degraus": degraus, "estado": { "degrau": 9, "folga_exigida_ms": 10_000.0 },
            "agora_ms": 0.0, "fila_ms": 200.0
        }))
        .unwrap();
        assert_eq!(fora["quadros"], 8);
    }

    /// **Uma janela menor que o degrau paga pelos pixels dela**: 1080p
    /// escolhido numa janela de 1280×720 sai como 720p sai (2,79 Mbps, e não
    /// 6,24); uma de 800×600, a 1,44 Mbps. A banda escolhida continua valendo.
    #[test]
    fn uma_fonte_menor_que_o_degrau_paga_pelo_que_sai() {
        let janela = codificacao(&limites(1080, 60, None), 1280, 720);
        assert_eq!(
            (
                &janela["largura"],
                &janela["altura"],
                &janela["quadros"],
                &janela["banda_bps"]
            ),
            (&json!(1280), &json!(720), &json!(30), &json!(2_790_000))
        );
        let pequena = codificacao(&limites(720, 60, None), 800, 600);
        assert_eq!(
            (
                &pequena["largura"],
                &pequena["altura"],
                &pequena["quadros"],
                &pequena["banda_bps"]
            ),
            (&json!(800), &json!(600), &json!(30), &json!(1_440_000))
        );
        let bpp = bits_por_pixel(&pequena);
        assert!((0.10..0.11).contains(&bpp), "{pequena}");
        // Uma janela bem pequena fica no piso, e o piso paga mais quadros, até
        // a escolha.
        let minuscula = codificacao(&limites(720, 30, None), 400, 300);
        assert_eq!(
            (&minuscula["quadros"], &minuscula["banda_bps"]),
            (&json!(30), &json!(1_200_000))
        );
        // A escolha da pessoa não muda com o tamanho da janela.
        let escolhida = codificacao(&limites(1080, 60, Some(5_000_000)), 800, 600);
        assert_eq!(escolhida["banda_bps"], 5_000_000);
    }

    /// Uma banda escolhida de zero vale como sem escolha, e nunca chega ao
    /// codificador como `bitrate: 0`.
    #[test]
    fn uma_banda_escolhida_de_zero_nao_vira_bitrate_zero() {
        let zero = codificacao(&limites(720, 60, Some(0)), 1920, 1080);
        assert_eq!(zero, codificacao(&limites(720, 60, None), 1920, 1080));
        assert!(recuo_pela_fronteira(&json!({
            "degraus": [[30, 0]], "estado": null, "agora_ms": 0.0, "fila_ms": 0.0
        }))
        .is_none());
        assert!(recuo_pela_fronteira(&json!({
            "degraus": [[0, 1_200_000]], "estado": null, "agora_ms": 0.0, "fila_ms": 0.0
        }))
        .is_none());
    }

    /// **Movimento na escada**: o preço é três quartos, e a escada desce pelo
    /// preço de movimento, sem passar do piso.
    #[test]
    fn a_escada_de_movimento_desce_pelo_preco_de_movimento() {
        let mut pedidos = limites(720, 60, Some(4_000_000));
        pedidos.prioridade = Prioridade::Movimento;
        let movimento = codificacao(&pedidos, 1920, 1080);
        // 30 × 69 750 = 2,09 Mbps; 15 × 69 750 fica abaixo do piso.
        assert_eq!(
            movimento["recuo"]["degraus"],
            json!([[30, 4_000_000], [15, 1_200_000], [8, 1_200_000]])
        );
        pedidos.banda_bps = Some(8_000_000);
        assert_eq!(
            codificacao(&pedidos, 1920, 1080)["recuo"]["degraus"],
            json!([
                [60, 8_000_000],
                [30, 2_092_500],
                [15, 1_200_000],
                [8, 1_200_000]
            ])
        );
        let nitidez = codificacao(&limites(720, 60, Some(8_000_000)), 1920, 1080);
        assert_eq!(
            nitidez["recuo"]["degraus"],
            json!([
                [60, 8_000_000],
                [30, 2_790_000],
                [15, 1_395_000],
                [8, 1_200_000]
            ])
        );
    }

    /// **O descarte por fila cheia conta como fila cheia**: uma fila presa no
    /// teto do descarte, com a idade abaixo do limiar (200 ms), desce; a mesma
    /// idade sem descarte não desce.
    #[test]
    fn o_descarte_por_fila_cheia_derruba_o_degrau_mesmo_com_a_idade_baixa() {
        let rodar_com = |descartou: bool| {
            let mut estado = Recuo::default();
            let mut t = 0.0;
            while t < 5_000.0 {
                t += 200.0;
                estado = passo_do_recuo(&estado, 3, t, 200.0, descartou);
            }
            estado.degrau
        };
        assert_eq!(rodar_com(false), 0, "a idade no meio desceu sem descarte");
        assert!(
            rodar_com(true) >= 1,
            "o descarte não contou como fila cheia"
        );
        // Um descarte com idade não finita ainda é fila cheia.
        let um = passo_do_recuo(&Recuo::default(), 3, 0.0, f64::NAN, true);
        assert_eq!(um.cheia_desde_ms, Some(0.0));
        // Pela fronteira, `descartou` é opcional e tem de ser booleano.
        let pedido = |descartou: Value| {
            recuo_pela_fronteira(&json!({
                "degraus": [[30, 2_790_000], [15, 1_395_000]], "estado": null,
                "agora_ms": 0.0, "fila_ms": 0.0, "descartou": descartou
            }))
        };
        assert_eq!(
            pedido(json!(true)).unwrap()["estado"]["cheia_desde_ms"],
            json!(0.0)
        );
        assert_eq!(
            pedido(Value::Null).unwrap()["estado"]["cheia_desde_ms"],
            Value::Null
        );
        assert_eq!(pedido(json!("sim")), None);
    }

    /// **O contrato do recuo em JSON, gravado**: uma sequência de pedidos e as
    /// respostas desta conta, em `tests/vetores/recuo-da-tela.json`. A bancada
    /// `recuo-da-tela.cjs` passa os mesmos vetores pelo `decidirORecuo` da
    /// página, que assim fala com a forma de verdade e não com a do duble. Se a
    /// forma mudar, este teste reprova; regravar é
    /// `SEELE_REGERAR_VETORES=1 cargo test -p seele-web vetores_do_recuo`.
    #[test]
    fn os_vetores_do_recuo_sao_os_desta_conta() {
        let escada = json!([[30, 2_790_000], [15, 1_395_000], [8, 1_200_000]]);
        let roteiro: [(f64, f64, Option<bool>); 9] = [
            (1_000.0, 0.0, None),
            (1_200.0, 600.0, Some(false)),
            (2_300.0, 700.0, Some(false)),
            (2_500.0, 150.0, Some(true)),
            (6_000.0, 150.0, Some(true)),
            (6_200.0, 20.0, Some(false)),
            (16_300.0, 10.0, Some(false)),
            (16_500.0, 200.0, Some(false)),
            (16_700.0, 0.0, Some(false)),
        ];
        let mut estado = Value::Null;
        let mut vetores = Vec::new();
        for (agora_ms, fila_ms, descartou) in roteiro {
            let mut pedido = json!({
                "degraus": escada, "estado": estado, "agora_ms": agora_ms, "fila_ms": fila_ms
            });
            if let Some(descartou) = descartou {
                pedido["descartou"] = json!(descartou);
            }
            let resposta = recuo_pela_fronteira(&pedido).unwrap();
            estado = resposta["estado"].clone();
            vetores.push(json!({ "pedido": pedido, "resposta": resposta }));
        }
        let vetores = Value::Array(vetores);
        // O roteiro passa pelos três degraus e volta: a gravação não é vazia.
        let quadros: Vec<&Value> = vetores
            .as_array()
            .unwrap()
            .iter()
            .map(|v| &v["resposta"]["quadros"])
            .collect();
        assert!(
            quadros.contains(&&json!(15)) && quadros.contains(&&json!(8)),
            "{quadros:?}"
        );
        let caminho = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/vetores/recuo-da-tela.json");
        if std::env::var("SEELE_REGERAR_VETORES").as_deref() == Ok("1") {
            std::fs::create_dir_all(caminho.parent().unwrap()).unwrap();
            let texto = serde_json::to_string_pretty(&vetores).unwrap();
            std::fs::write(&caminho, texto + "\n").unwrap();
        }
        let gravados: Value =
            serde_json::from_str(&std::fs::read_to_string(&caminho).unwrap()).unwrap();
        assert_eq!(
            gravados, vetores,
            "o contrato do recuo mudou: regrave os vetores"
        );
    }
}
