//! O codificador do sistema, no Windows: Media Foundation.
//!
//! # Por que este módulo existe
//!
//! O mesmo motivo do irmão de macOS, e agora com número: medido no Mac, o
//! codificador do sistema custa **4,6× menos CPU** que o OpenH264 no mesmo
//! quadro e no mesmo teto — 0,50 ms contra 2,29 ms por quadro de 1080p. Quem
//! transmite é quase sempre quem está jogando, e essa diferença sai do mesmo
//! processador que desenha o jogo.
//!
//! # O `unsafe` daqui
//!
//! ADR 0041. `seele-video` declara o próprio bloco de lints com `deny`, e o
//! `allow` vive nos módulos de plataforma — este e o `macos.rs` — e em nenhum
//! outro arquivo do crate.
//!
//! # Só os que fornecem a própria saída
//!
//! `tirar_saida` chama `ProcessOutput` sem amostra de saída, e isso só vale para o
//! MFT que aloca a dele — os de hardware. O «H264 Encoder MFT» de software da
//! Microsoft, que é o que uma máquina sem codificador de hardware enumera,
//! espera a amostra de quem chama e responde `E_INVALIDARG` a todo quadro. Por
//! isso [`Codificador::novo`] **pergunta** (`GetOutputStreamInfo`) e recusa o
//! que não fornece: a recusa é o que faz [`super::armar`] cair para o OpenH264
//! em vez de armar um codificador que nunca entrega um quadro.
//!
//! A tabela do que cada um respondeu, medida em 12/11/2026 numa máquina com
//! placa da NVIDIA (`MFTEnumEx` com as bandeiras do produto, nesta ordem):
//!
//! | codificador                  | tipo               | bandeiras | fornece |
//! |------------------------------|--------------------|-----------|---------|
//! | «NVIDIA H.264 Encoder MFT»   | hardware, assínc.  | 0x103     | sim     |
//! | «Microsoft AVC DX12 Encoder» | hardware, assínc.  | 0x100     | sim     |
//! | «H264 Encoder MFT»           | software, síncrono | 0x0       | não     |
//!
//! # Durante a transmissão
//!
//! Cada `METransformNeedInput` autoriza uma entrega. O fluxo guarda as
//! permissões entre tiques e colhe `METransformHaveOutput` mesmo com a
//! captura parada. O MFT assíncrono não bloqueia a bomba esperando evento.
//! Se ele falhar ou parar de responder, a reserva de [`super::armar`]
//! recomeça pelo OpenH264 com um quadro-chave.
#![allow(unsafe_code)]

use windows::core::{Interface as _, GUID};
use windows::Win32::Media::MediaFoundation::{
    eAVEncCommonRateControlMode_CBR, CODECAPI_AVEncCommonMeanBitRate,
    CODECAPI_AVEncCommonRateControlMode, CODECAPI_AVEncMPVDefaultBPictureCount,
    CODECAPI_AVEncMPVGOPSize, CODECAPI_AVEncVideoForceKeyFrame, CODECAPI_AVLowLatencyMode,
    ICodecAPI, IMFActivate, IMFMediaEventGenerator, IMFMediaType, IMFSample, IMFTransform, MEError,
    METransformHaveOutput, METransformNeedInput, MFCreateMediaType, MFCreateMemoryBuffer,
    MFCreateSample, MFMediaType_Video, MFShutdown, MFStartup, MFTEnumEx,
    MFT_FRIENDLY_NAME_Attribute, MFVideoFormat_H264, MFVideoFormat_NV12,
    MFVideoInterlace_Progressive, MFT_CATEGORY_VIDEO_ENCODER, MFT_ENUM_FLAG,
    MFT_ENUM_FLAG_ASYNCMFT, MFT_ENUM_FLAG_HARDWARE, MFT_ENUM_FLAG_SORTANDFILTER,
    MFT_ENUM_FLAG_SYNCMFT, MFT_INPUT_STREAM_DOES_NOT_ADDREF, MFT_INPUT_STREAM_INFO,
    MFT_MESSAGE_COMMAND_FLUSH, MFT_MESSAGE_NOTIFY_BEGIN_STREAMING,
    MFT_MESSAGE_NOTIFY_END_OF_STREAM, MFT_MESSAGE_NOTIFY_END_STREAMING,
    MFT_MESSAGE_NOTIFY_START_OF_STREAM, MFT_OUTPUT_DATA_BUFFER,
    MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES, MFT_OUTPUT_STREAM_PROVIDES_SAMPLES,
    MFT_REGISTER_TYPE_INFO, MF_EVENT_FLAG_NO_WAIT, MF_E_NO_EVENTS_AVAILABLE,
    MF_E_TRANSFORM_NEED_MORE_INPUT, MF_MT_AVG_BITRATE, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE,
    MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE, MF_TRANSFORM_ASYNC,
    MF_TRANSFORM_ASYNC_UNLOCK, MF_VERSION,
};

use super::assincrono::{Amostras, Evento, Fluxo, Saida, Transformador};
use super::{Cadencia, Resolucao};
use crate::ErroDeVideo;

fn recusa(operacao: &'static str, detalhe: impl std::fmt::Display) -> ErroDeVideo {
    ErroDeVideo::CodecRecusou {
        operacao,
        detalhe: detalhe.to_string(),
    }
}

/// Liga o Media Foundation, uma vez.
/// Liga o Media Foundation, uma vez por codificador, e desliga com ele.
///
/// **Era uma vez por processo e nunca desligava**, com a justificativa de que
/// desligar arriscaria derrubar o subsistema debaixo de um codificador nascendo
/// ao mesmo tempo. A justificativa estava errada por desconhecimento meu:
/// `MFStartup` e `MFShutdown` são contados pelo próprio Media Foundation, e a
/// documentação pede exatamente um `MFShutdown` para cada `MFStartup`. Aninhar é
/// o uso previsto, não um risco.
///
/// **E não foi isto que devolveu a memória.** Medido nos dois estados, na mesma
/// máquina: largar o codificador devolve até 219,1 MB sem o par, e 219,3 com
/// ele. Diferença nenhuma. Quem devolveu os 25 MB foi o `ShutdownObject` do
/// ativador, no `Drop`; o subsistema não estava segurando nada.
///
/// Fica assim mesmo assim, porque parear é o contrato: um `MFStartup` sem o
/// `MFShutdown` correspondente é uma dívida que não aparece hoje e que muda de
/// preço quando a Microsoft quiser. Mas fica **registrado que não é otimização**,
/// para ninguém tirar conclusão errada de um número que não mudou.
fn comecar() -> Result<(), ErroDeVideo> {
    // SAFETY: chamada de inicialização do subsistema, sem ponteiros nossos.
    // `MFSTARTUP_NOSOCKET` não serve: o encoder é do subsistema completo.
    unsafe { MFStartup(MF_VERSION, 0) }.map_err(|erro| recusa("iniciar o Media Foundation", erro))
}

/// Onde [`procurar`] olha.
///
/// Existe por causa da segunda: a máquina em que este código é testado tem
/// codificador de hardware, e o defeito que custou a tela a quem não tem só
/// aparece quando a enumeração devolve o de software primeiro.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Busca {
    /// A do produto: hardware primeiro, e a ordem é do sistema.
    DoProduto,
    /// Só os síncronos de software — o que `MFTEnumEx` devolve a uma máquina
    /// sem codificador de hardware (máquina virtual, driver básico, o runner do
    /// CI). Só os testes pedem.
    #[cfg(test)]
    SoDeSoftware,
}

impl Busca {
    fn bandeiras(self) -> MFT_ENUM_FLAG {
        match self {
            Self::DoProduto => {
                MFT_ENUM_FLAG_HARDWARE
                    | MFT_ENUM_FLAG_ASYNCMFT
                    | MFT_ENUM_FLAG_SYNCMFT
                    | MFT_ENUM_FLAG_SORTANDFILTER
            }
            #[cfg(test)]
            Self::SoDeSoftware => MFT_ENUM_FLAG_SYNCMFT | MFT_ENUM_FLAG_SORTANDFILTER,
        }
    }
}

/// Procura um codificador de H.264 que aceite NV12, preferindo o de hardware.
///
/// **Hardware primeiro, e a ordem é do sistema.** `MFT_ENUM_FLAG_SORTANDFILTER`
/// manda o próprio Media Foundation ordenar o resultado pelo mérito que ele
/// conhece — e ele conhece melhor que uma lista escrita aqui, que envelheceria a
/// cada driver novo.
///
/// Assíncronos entram na busca porque **quase todo encoder de hardware é
/// assíncrono**: excluí-los seria pedir hardware e aceitar só software. O preço
/// é o laço de eventos em `assincrono::Fluxo`.
fn procurar(busca: Busca) -> Result<(IMFActivate, IMFTransform), ErroDeVideo> {
    let entrada = MFT_REGISTER_TYPE_INFO {
        guidMajorType: MFMediaType_Video,
        guidSubtype: MFVideoFormat_NV12,
    };
    let saida = MFT_REGISTER_TYPE_INFO {
        guidMajorType: MFMediaType_Video,
        guidSubtype: MFVideoFormat_H264,
    };

    let mut achados: *mut Option<IMFActivate> = std::ptr::null_mut();
    let mut quantos: u32 = 0;
    // SAFETY: os dois descritores vivem até o fim desta função, e os dois
    // destinos são locais válidos. A lista devolvida é nossa para liberar.
    unsafe {
        MFTEnumEx(
            MFT_CATEGORY_VIDEO_ENCODER,
            busca.bandeiras(),
            Some(&entrada),
            Some(&saida),
            &mut achados,
            &mut quantos,
        )
    }
    .map_err(|erro| recusa("procurar um codificador de H.264", erro))?;

    if quantos == 0 || achados.is_null() {
        return Err(recusa(
            "procurar um codificador de H.264",
            "esta máquina não oferece nenhum",
        ));
    }

    // SAFETY: `MFTEnumEx` acabou de garantir `quantos` elementos em `achados`.
    let lista = unsafe { std::slice::from_raw_parts(achados, quantos as usize) };
    let primeiro = lista.first().and_then(Clone::clone);
    // A lista inteira é liberada, inclusive o que não vamos usar: cada elemento
    // é uma referência COM, e o vetor é do alocador do sistema.
    for item in lista {
        drop(item.clone());
    }
    // SAFETY: o ponteiro veio de `MFTEnumEx`, que documenta `CoTaskMemFree`.
    unsafe { windows::Win32::System::Com::CoTaskMemFree(Some(achados.cast())) };

    let ativador =
        primeiro.ok_or_else(|| recusa("procurar um codificador de H.264", "a lista veio vazia"))?;
    // SAFETY: o ativador é o que o sistema acabou de entregar.
    let transformador = unsafe { ativador.ActivateObject::<IMFTransform>() }
        .map_err(|erro| recusa("ativar o codificador de H.264", erro))?;
    // **O ativador vai junto, e não é zelo.** Ver o `Drop`: quem desmonta o que
    // `ActivateObject` montou é `ShutdownObject`, e para chamá-lo é preciso
    // ainda ter o ativador na mão.
    Ok((ativador, transformador))
}

/// O nome que o sistema dá ao codificador, para o registro dizer **qual** foi.
///
/// «O codificador do sistema» são vários: o do fabricante da placa, o da
/// Microsoft sobre DX12, o de software. Quem lê o registro depois precisa saber
/// de qual a linha está falando.
fn nome_de(ativador: &IMFActivate) -> String {
    let mut texto = windows::core::PWSTR::null();
    let mut letras = 0_u32;
    // SAFETY: os dois destinos são locais válidos, e a cadeia devolvida é nossa
    // para liberar.
    let leu = unsafe {
        ativador.GetAllocatedString(&MFT_FRIENDLY_NAME_Attribute, &mut texto, &mut letras)
    };
    if leu.is_err() || texto.is_null() {
        return "sem nome".to_owned();
    }
    // SAFETY: o sistema acabou de entregar uma cadeia terminada em zero.
    let nome = unsafe { texto.to_string() }.unwrap_or_else(|_| "sem nome".to_owned());
    // SAFETY: `GetAllocatedString` documenta `CoTaskMemFree`.
    unsafe { windows::Win32::System::Com::CoTaskMemFree(Some(texto.0.cast())) };
    nome
}

/// A operação da recusa de um codificador que não fornece a própria saída.
///
/// Uma constante porque o teste a reconhece pelo nome: ver
/// `o_codificador_de_software_e_recusado_ao_armar`.
const CONFERIR_A_SAIDA: &str = "conferir como o codificador entrega a saída";

/// Se o MFT aloca as amostras de saída, pelo que `GetOutputStreamInfo` disse.
///
/// `PROVIDES_SAMPLES` é o MFT que sempre aloca; `CAN_PROVIDE_SAMPLES`, o que
/// aloca quando quem chama não passa nenhuma. Os dois aceitam o `pSample` nulo
/// de [`Codificador::colher`]. Sem nenhuma das duas, a amostra é de quem chama.
const fn fornece_as_amostras(bandeiras: u32) -> bool {
    let fornece =
        (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES.0) as u32;
    bandeiras & fornece != 0
}

/// Um tipo de mídia com major, subtipo e as medidas que os dois lados pedem.
fn tipo(
    subtipo: GUID,
    dimensoes: (usize, usize),
    quadros: u32,
    teto_bps: Option<u32>,
) -> Result<IMFMediaType, ErroDeVideo> {
    // SAFETY: cria um objeto novo, sem entrada nossa.
    let tipo =
        unsafe { MFCreateMediaType() }.map_err(|erro| recusa("criar um tipo de mídia", erro))?;

    // Largura e altura num `u64` só, e numerador e denominador da taxa noutro:
    // é a forma que o Media Foundation usa para pares, e escrever à mão é o que
    // evita depender de um utilitário que só existe em C++.
    let medidas = (u64::from(u32::try_from(dimensoes.0).unwrap_or(u32::MAX)) << 32)
        | u64::from(u32::try_from(dimensoes.1).unwrap_or(u32::MAX));
    let taxa = (u64::from(quadros) << 32) | 1;

    // SAFETY: todas as chaves são estáticas do sistema e os valores são escalares.
    unsafe {
        tipo.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
            .and_then(|()| tipo.SetGUID(&MF_MT_SUBTYPE, &subtipo))
            .and_then(|()| tipo.SetUINT64(&MF_MT_FRAME_SIZE, medidas))
            .and_then(|()| tipo.SetUINT64(&MF_MT_FRAME_RATE, taxa))
            .and_then(|()| {
                tipo.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
            })
            .and_then(|()| match teto_bps {
                Some(bps) => tipo.SetUINT32(&MF_MT_AVG_BITRATE, bps),
                None => Ok(()),
            })
    }
    .map_err(|erro| recusa("descrever o tipo de mídia", erro))?;
    Ok(tipo)
}

/// O codificador por hardware do Windows.
pub struct Codificador {
    /// Quem montou o transformador, guardado para poder desmontá-lo.
    ///
    /// Ver [`Drop`]: soltar a interface do transformador **não** libera o que o
    /// `ActivateObject` alocou, e sem esta referência não há como pedir.
    ativador: IMFActivate,
    transformador: IMFTransform,
    /// O nome que o sistema dá a este codificador. Ver [`nome_de`].
    nome: String,
    /// Presente quando o transformador é assíncrono, que é o caso da maioria
    /// dos de hardware. É por ele que o laço sabe quando entregar e quando
    /// colher.
    eventos: Option<IMFMediaEventGenerator>,
    resolucao: Resolucao,
    medidas: (usize, usize),
    cadencia: Cadencia,
    quadros_por_segundo: u32,
    teto_bps: u32,
    /// O carimbo do próximo quadro, em unidades de 100 ns — a unidade do
    /// Media Foundation.
    contador: i64,
    /// A conversão em NV12 usa sempre a mesma área local. As amostras
    /// entregues ao MFT têm outra vida, regida por GetInputStreamInfo.
    nv12: Vec<u8>,
    amostras: Amostras<IMFSample>,
    fluxo: Fluxo,
    /// A recusa do pedido de quadro-chave já foi dita (uma vez por codificador).
    disse_da_chave: bool,
}

// Tanto a imagem em espera como o NV12 local podem conter a tela inteira.
impl std::fmt::Debug for Codificador {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Codificador")
            .field("nome", &self.nome)
            .field("assincrono", &self.eventos.is_some())
            .finish_non_exhaustive()
    }
}

// SAFETY: as interfaces COM daqui são todas de apartamento livre — o MFT é
// criado sem `CoInitialize` de STA e a documentação do Media Foundation trata
// codificadores como utilizáveis de qualquer thread. O que elas não admitem é
// uso concorrente, e nenhum caminho daqui as compartilha: o `Codificador` não é
// `Sync` e todo método que as toca pede `&mut self`. É a mesma afirmação que
// `macos.rs` faz sobre a sessão do VideoToolbox, e pelo mesmo motivo: o §2 manda
// o codificador morar numa thread própria, e é a bomba que a cria.
unsafe impl Send for Codificador {}

impl Codificador {
    /// Arma o codificador do sistema para a escolha de quem compartilha.
    ///
    /// # Errors
    ///
    /// [`ErroDeVideo::CodecRecusou`] em qualquer passo. Quem chama **cai para o
    /// software**: ver [`super::armar`].
    pub fn novo(config: &super::ConfigDoCodificador) -> Result<Self, ErroDeVideo> {
        Self::novo_com(config, Busca::DoProduto)
    }

    /// O [`Self::novo`], dizendo onde procurar.
    ///
    /// # Errors
    ///
    /// As de [`Self::novo`].
    pub(super) fn novo_com(
        config: &super::ConfigDoCodificador,
        busca: Busca,
    ) -> Result<Self, ErroDeVideo> {
        let medidas = config.medidas_efetivas()?;
        comecar()?;
        // **Uma recusa desfaz o que montou.** Recusar deixou de ser raro: numa
        // máquina sem codificador de hardware é o que acontece a cada vez que a
        // tela é armada — e ela é rearmada a cada troca de degrau. O `Drop` só
        // existe para o codificador que nasceu; daqui até ele nascer, quem
        // devolve a sessão do ativador e o `MFStartup` é este caminho.
        let montado = procurar(busca).and_then(|(ativador, transformador)| {
            let nome = nome_de(&ativador);
            match Self::preparar(&transformador, &nome, config, medidas) {
                Ok(eventos) => Ok((ativador, transformador, nome, eventos)),
                Err(erro) => {
                    // SAFETY: o ativador é o que montou este transformador, e os
                    // dois ainda são válidos.
                    let _ = unsafe { ativador.ShutdownObject() };
                    Err(erro)
                }
            }
        });
        let (ativador, transformador, nome, eventos) = match montado {
            Ok(montado) => montado,
            Err(erro) => {
                // SAFETY: fecha o `MFStartup` de `comecar`, logo acima.
                let _ = unsafe { MFShutdown() };
                return Err(erro);
            }
        };

        // SAFETY: o tipo de entrada do fluxo 0 já foi definido em preparar.
        // Sem informação positiva, o MFT pode reter a amostra até depois
        // de ProcessOutput. Um rodízio de quatro amostras não prova soltura.
        let mut info = MFT_INPUT_STREAM_INFO::default();
        let bandeiras = unsafe { transformador.GetInputStreamInfo(0, &mut info) }
            .ok()
            .map(|()| info.dwFlags);
        let (largura, altura) = medidas;
        Ok(Self {
            ativador,
            transformador,
            nome,
            eventos,
            resolucao: config.resolucao,
            medidas,
            cadencia: config.cadencia,
            quadros_por_segundo: config.cadencia.hz(),
            teto_bps: config.teto_bps,
            contador: 0,
            amostras: Amostras::novas(bandeiras, MFT_INPUT_STREAM_DOES_NOT_ADDREF.0 as u32),
            fluxo: Fluxo::default(),
            disse_da_chave: false,
            // Y inteiro mais um plano de croma com metade das linhas.
            nv12: vec![0; largura * altura + largura * altura.div_ceil(2)],
        })
    }

    /// O nome que o sistema dá ao codificador armado.
    #[must_use]
    pub fn nome(&self) -> &str {
        &self.nome
    }

    /// Ajusta, negocia e abre o fluxo do transformador recém-ativado.
    ///
    /// Devolve a fila de eventos, quando ele é assíncrono.
    fn preparar(
        transformador: &IMFTransform,
        nome: &str,
        config: &super::ConfigDoCodificador,
        medidas: (usize, usize),
    ) -> Result<Option<IMFMediaEventGenerator>, ErroDeVideo> {
        let quadros = config.cadencia.hz();

        // **Assíncrono precisa ser destrancado antes de qualquer outra coisa.**
        //
        // Um MFT de hardware nasce trancado, e o `MF_TRANSFORM_ASYNC_UNLOCK` é o
        // contrato de que quem chama sabe conduzir o laço de eventos. Sem ele
        // todo `ProcessInput` responde `E_NOTIMPL`, que é um erro que não diz
        // nada sobre o que falta.
        // SAFETY: o transformador é o que o sistema acabou de ativar.
        let atributos = unsafe { transformador.GetAttributes() }
            .map_err(|erro| recusa("ler os atributos do codificador", erro))?;
        // SAFETY: chave estática do sistema.
        let assincrono = unsafe { atributos.GetUINT32(&MF_TRANSFORM_ASYNC) }.unwrap_or(0) == 1;
        if assincrono {
            // SAFETY: idem.
            unsafe { atributos.SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1) }
                .map_err(|erro| recusa("destrancar o codificador assíncrono", erro))?;
        }

        // **O que o macOS ganhou e este caminho não tinha.**
        //
        // Lá foram declarados tempo real, ausência de reordenação, cadência e
        // intervalo de quadro-chave. Aqui só o teto ia no tipo de saída, e o
        // resto ficava no que o driver achasse — que varia de fabricante para
        // fabricante e é a diferença entre uma conversa e um arquivo. O relato
        // que trouxe isto: «está mais pixelado que antes», no Windows.
        //
        // Nenhum destes é obrigatório e nenhum derruba nada ao falhar: um MFT
        // que não expõe o botão simplesmente não muda de comportamento.
        //
        // Latência baixa **antes** dos tipos, que é o que a documentação do MFT
        // pede: depois de negociado, o modo já não muda.
        botao_dito(
            transformador,
            "AVLowLatencyMode",
            &CODECAPI_AVLowLatencyMode,
            Valor::Booleano(true),
        );
        // Taxa constante e a média igual ao teto. Sem dizer o modo, o padrão de
        // vários encoders é mirar **qualidade** e ignorar o número — e um teto
        // ignorado é uma imagem que não usa a banda que tem.
        botao_dito(
            transformador,
            "AVEncCommonRateControlMode",
            &CODECAPI_AVEncCommonRateControlMode,
            Valor::Ui4(u32::try_from(eAVEncCommonRateControlMode_CBR.0).unwrap_or(0)),
        );
        botao_dito(
            transformador,
            "AVEncCommonMeanBitRate",
            &CODECAPI_AVEncCommonMeanBitRate,
            Valor::Ui4(config.teto_bps),
        );
        // Zero quadros B, pela mesma razão que o macOS desliga a reordenação:
        // um quadro que só decodifica depois do que vem adiante troca latência
        // por bits, e esta é uma conversa.
        botao_dito(
            transformador,
            "AVEncMPVDefaultBPictureCount",
            &CODECAPI_AVEncMPVDefaultBPictureCount,
            Valor::Ui4(0),
        );
        // Um quadro-chave por conta própria a cada dois segundos, como no
        // macOS: é o piso que faz quem chega atrasado não esperar para sempre
        // se ninguém pedir.
        botao_dito(
            transformador,
            "AVEncMPVGOPSize",
            &CODECAPI_AVEncMPVGOPSize,
            Valor::Ui4(quadros.saturating_mul(2)),
        );

        // **A saída primeiro.** Um codificador não sabe descrever a entrada que
        // aceita antes de saber o que tem de produzir, e a ordem inversa faz o
        // `SetInputType` recusar tudo. Está na documentação do MFT e é o erro
        // mais comum deste caminho.
        let saida = tipo(MFVideoFormat_H264, medidas, quadros, Some(config.teto_bps))?;
        // SAFETY: o tipo vive até o fim desta função e o índice 0 é o único
        // fluxo que um codificador de vídeo tem.
        unsafe { transformador.SetOutputType(0, &saida, 0) }
            .map_err(|erro| recusa("declarar a saída do codificador", erro))?;

        let entrada = tipo(MFVideoFormat_NV12, medidas, quadros, None)?;
        // SAFETY: idem.
        unsafe { transformador.SetInputType(0, &entrada, 0) }
            .map_err(|erro| recusa("declarar a entrada do codificador", erro))?;

        // **Quem aloca a amostra de saída: perguntado, e não suposto.**
        //
        // `colher` chama `ProcessOutput` sem amostra, e isso só vale para o MFT
        // que fornece a dele. Este código supunha que os outros responderiam
        // `MF_E_TRANSFORM_NEED_MORE_INPUT`; medido em 12/11/2026, o «H264
        // Encoder MFT» de software da Microsoft — bandeiras 0x0, `cbSize` de
        // 1 728 000 a 720p — responde `E_INVALIDARG` (0x80070057) a todo
        // quadro. Como ele é o que `MFTEnumEx` devolve primeiro a uma máquina
        // sem codificador de hardware, `novo` passava, o OpenH264 nunca era
        // tentado e a transmissão abria sem imagem nenhuma. Apareceu no runner
        // do CI, que não tem placa de vídeo.
        //
        // Recusar aqui é o que devolve a queda ao [`super::armar`]. Conduzir o
        // de software — alocando a amostra de `cbSize` em `colher` — funciona
        // (30 quadros de 30, chave a pedido), e não é o que este caminho faz:
        // o codificador do sistema está aqui para tirar o custo da CPU, e o de
        // software da Microsoft seria um terceiro codificador, sem medida
        // nenhuma, no lugar do que o §2 escolheu e mediu.
        //
        // Depois dos tipos, e não antes: é só então que a resposta vale (o
        // `cbSize` do de software é zero até a saída ser declarada).
        //
        // SAFETY: o transformador é nosso e o fluxo 0 é o único de saída.
        let fluxo = unsafe { transformador.GetOutputStreamInfo(0) }.map_err(|erro| {
            recusa(
                CONFERIR_A_SAIDA,
                format!("«{nome}» não disse quem aloca as amostras ({erro})"),
            )
        })?;
        if !fornece_as_amostras(fluxo.dwFlags) {
            return Err(recusa(
                CONFERIR_A_SAIDA,
                format!(
                    "«{nome}» não fornece as próprias amostras de saída (bandeiras 0x{:x}), \
                     e este caminho só conduz os que fornecem, que são os de hardware",
                    fluxo.dwFlags
                ),
            ));
        }

        // SAFETY: mensagens de ciclo de vida, sem ponteiros nossos.
        unsafe {
            transformador
                .ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)
                .and_then(|()| transformador.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0))
        }
        .map_err(|erro| recusa("iniciar o fluxo do codificador", erro))?;

        if assincrono {
            transformador
                .cast::<IMFMediaEventGenerator>()
                .map(Some)
                .map_err(|erro| recusa("obter a fila de eventos do codificador", erro))
        } else {
            Ok(None)
        }
    }

    /// Converte o I420 da captura no NV12 que o Media Foundation aceita.
    ///
    /// **É a única conversão que este caminho faz, e ela existe porque os dois
    /// lados discordam.** A captura entrega três planos — Y, U e V separados —
    /// e o codificador do Windows quer dois: Y, e um plano com U e V
    /// **intercalados**. Não há como pedir I420 a ele; NV12 é o formato que todo
    /// encoder de hardware do Windows aceita, e é o que a documentação chama de
    /// preferido.
    ///
    /// O macOS não paga isto: o `CVPixelBuffer` aceita os três planos como
    /// estão.
    fn para_nv12(&mut self, quadro: &super::QuadroI420) -> Result<(), ErroDeVideo> {
        let (largura, altura) = self.medidas;
        let luma = largura * altura;
        let (meia_largura, meia_altura) = (largura.div_ceil(2), altura.div_ceil(2));

        let y = quadro.luma();
        let u = quadro.croma_u();
        let v = quadro.croma_v();
        if y.len() < luma
            || u.len() < meia_largura * meia_altura
            || v.len() < meia_largura * meia_altura
        {
            return Err(recusa(
                "converter o quadro para NV12",
                "os planos do quadro são menores que a resolução armada",
            ));
        }

        let Some(destino_y) = self.nv12.get_mut(..luma) else {
            return Err(recusa(
                "converter o quadro para NV12",
                "o rascunho encolheu",
            ));
        };
        destino_y.copy_from_slice(y.get(..luma).unwrap_or_default());

        // O croma intercalado, uma amostra de cada por vez.
        for i in 0..meia_largura * meia_altura {
            let (Some(cu), Some(cv)) = (u.get(i), v.get(i)) else {
                break;
            };
            // `split_first_mut` e não índices: o `indexing_slicing` desta
            // casa é `warn`, e um caminho de `unsafe` é o último lugar onde
            // convém ensinar alguém a conviver com aviso.
            let Some([u_destino, v_destino]) = self
                .nv12
                .get_mut(luma + i * 2..luma + i * 2 + 2)
                .and_then(|par| <&mut [u8; 2]>::try_from(par).ok())
            else {
                break;
            };
            *u_destino = *cu;
            *v_destino = *cv;
        }
        Ok(())
    }
}

impl Codificador {
    /// Embrulha o NV12 já convertido numa amostra com carimbo e duração.
    fn amostra(&mut self) -> Result<IMFSample, ErroDeVideo> {
        let tamanho = u32::try_from(self.nv12.len()).unwrap_or(u32::MAX);
        let amostra = self.amostras.obter(|| {
            // SAFETY: criam objetos novos, sem entrada nossa.
            let nova =
                unsafe { MFCreateSample() }.map_err(|erro| recusa("criar a amostra", erro))?;
            // SAFETY: idem.
            let buffer = unsafe { MFCreateMemoryBuffer(tamanho) }
                .map_err(|erro| recusa("criar o buffer da amostra", erro))?;
            // SAFETY: a amostra é nossa e ainda não foi entregue a ninguém.
            unsafe { nova.AddBuffer(&buffer) }.map_err(|erro| recusa("montar a amostra", erro))?;
            Ok(nova)
        })?;
        // SAFETY: a amostra tem exatamente um buffer, posto acima.
        let buffer = unsafe { amostra.GetBufferByIndex(0) }
            .map_err(|erro| recusa("reencontrar o buffer da amostra", erro))?;

        let mut destino: *mut u8 = std::ptr::null_mut();
        let mut cabe: u32 = 0;
        // SAFETY: os dois destinos são locais válidos; o `Unlock` vem antes de
        // qualquer saída desta função.
        unsafe { buffer.Lock(&mut destino, Some(&mut cabe), None) }
            .map_err(|erro| recusa("trancar o buffer da amostra", erro))?;
        if destino.is_null() || (cabe as usize) < self.nv12.len() {
            // SAFETY: trancado logo acima.
            let _ = unsafe { buffer.Unlock() };
            return Err(recusa(
                "trancar o buffer da amostra",
                "o sistema deu menos espaço do que o quadro ocupa",
            ));
        }
        // SAFETY: `cabe` bytes são graváveis em `destino`, o quadro cabe —
        // conferido acima — e as duas regiões não se sobrepõem.
        unsafe { std::ptr::copy_nonoverlapping(self.nv12.as_ptr(), destino, self.nv12.len()) };
        // SAFETY: trancado logo acima.
        unsafe { buffer.Unlock() }.map_err(|erro| recusa("soltar o buffer da amostra", erro))?;
        // SAFETY: o comprimento é o que acabou de ser escrito.
        unsafe { buffer.SetCurrentLength(tamanho) }
            .map_err(|erro| recusa("declarar o tamanho da amostra", erro))?;

        // Carimbo e duração em unidades de 100 ns, que é a unidade do Media
        // Foundation. Sem eles o controle de taxa não tem eixo do tempo e o
        // teto vira sugestão.
        let duracao = 10_000_000_i64 / i64::from(self.quadros_por_segundo.max(1));
        // SAFETY: a amostra foi criada agora ou o MFT garantiu a devolução.
        unsafe {
            amostra
                .SetSampleTime(self.contador)
                .and_then(|()| amostra.SetSampleDuration(duracao))
        }
        .map_err(|erro| recusa("montar a amostra", erro))?;
        Ok(amostra)
    }

    /// Tira um quadro pronto, se houver.
    ///
    /// `Ok(None)` quando o codificador ainda precisa de mais entrada — que é a
    /// resposta normal nos primeiros quadros e **não** é erro.
    fn tirar_saida(&self) -> Result<Option<Saida>, ErroDeVideo> {
        let mut saida = [MFT_OUTPUT_DATA_BUFFER::default()];
        let mut estado = 0_u32;
        // **Sem amostra nossa, e só porque `novo` conferiu.** O MFT que chega
        // até aqui disse que fornece as dele e preenche `pSample`; o que espera
        // a de quem chama responde `E_INVALIDARG` a esta chamada, e é recusado
        // em `novo` por isso mesmo — ver o comentário de lá.
        //
        // SAFETY: o vetor de saída é local e o transformador é nosso.
        let resultado = unsafe { self.transformador.ProcessOutput(0, &mut saida, &mut estado) };
        if let Err(erro) = resultado {
            // `MF_E_TRANSFORM_NEED_MORE_INPUT` é o codificador dizendo que ainda
            // não fechou nada. É o caminho normal, e tratá-lo como falha faria
            // o primeiro quadro derrubar a transmissão.
            if erro.code() == MF_E_TRANSFORM_NEED_MORE_INPUT {
                return Ok(None);
            }
            return Err(recusa("colher um quadro do codificador", erro));
        }

        // **Tomar a posse, e não clonar.** Aqui vazavam 200 MB.
        //
        // `pSample` e `pEvents` são `ManuallyDrop`: o Rust não os solta, porque
        // quem decide é o contrato do MFT — e num codificador que fornece as
        // próprias amostras, o contrato é que **quem chama passa a responder por
        // elas**. Clonar levava a contagem a dois e soltava um: a referência que
        // o sistema entregou ficava viva para sempre, uma por quadro codificado.
        //
        // O sintoma foi relatado assim: «antes o SEELE nunca passava dos 20 MB,
        // agora está consumindo quase 200 MB». A 60 quadros por segundo, cada
        // amostra segurando o buffer codificado e, num MFT de hardware,
        // possivelmente uma superfície da GPU.
        //
        // SAFETY: `saida` é nosso, local, e é descartado logo abaixo — deixar o
        // `ManuallyDrop` inválido depois de tirar o valor é exatamente o uso que
        // `take` documenta.
        let Some(primeiro) = saida.first_mut() else {
            return Ok(None);
        };
        let recolhida = unsafe { std::mem::ManuallyDrop::take(&mut primeiro.pSample) };
        // A coleção de eventos vem pelo mesmo contrato e quase sempre vazia;
        // soltá-la é a mesma obrigação, e esquecê-la seria o mesmo vazamento em
        // ponto miúdo.
        drop(unsafe { std::mem::ManuallyDrop::take(&mut primeiro.pEvents) });
        let Some(amostra) = recolhida else {
            return Ok(None);
        };
        // SAFETY: a amostra é a que o MFT acabou de entregar.
        let buffer = unsafe { amostra.ConvertToContiguousBuffer() }
            .map_err(|erro| recusa("juntar os pedaços do quadro", erro))?;

        let mut inicio: *mut u8 = std::ptr::null_mut();
        let mut comprimento: u32 = 0;
        // SAFETY: destinos locais; o `Unlock` vem antes de sair.
        unsafe { buffer.Lock(&mut inicio, None, Some(&mut comprimento)) }
            .map_err(|erro| recusa("trancar o quadro pronto", erro))?;
        let bytes = if inicio.is_null() {
            Vec::new()
        } else {
            // SAFETY: o sistema acabou de garantir `comprimento` bytes legíveis.
            unsafe { std::slice::from_raw_parts(inicio, comprimento as usize) }.to_vec()
        };
        // SAFETY: trancado logo acima.
        let _ = unsafe { buffer.Unlock() };

        if bytes.is_empty() {
            return Ok(None);
        }
        // O Media Foundation entrega **Annex-B** para `MFVideoFormat_H264`, com
        // SPS e PPS já na frente do IDR — ao contrário do VideoToolbox, que
        // entrega AVCC e guarda os parâmetros à parte. Aqui não há conversão a
        // fazer; só falta saber se este quadro é porta de entrada.
        let chave = super::nal_e_chave(&bytes);
        // SAFETY: a amostra devolvida pelo MFT ainda está viva. Sem
        // carimbo, a saída por si só comprova progresso. Uma entrega
        // anterior conhecida não deve quitar a imagem que veio depois.
        let carimbo = unsafe { amostra.GetSampleTime() }.ok();
        Ok(Some(Saida {
            quadro: super::QuadroCodificado { chave, bytes },
            carimbo,
        }))
    }
}

/// O valor de um botão do `ICodecAPI`, **no tipo que a propriedade declara**.
///
/// A documentação de cada propriedade fixa o tipo: `VT_UI4` para o
/// `AVEncVideoForceKeyFrame`, o `AVEncMPVGOPSize`, o
/// `AVEncCommonRateControlMode`, o `AVEncCommonMeanBitRate` e o
/// `AVEncMPVDefaultBPictureCount`, e `VT_BOOL` para o `AVLowLatencyMode`. Até
/// 26/10/2026 todos iam como `VT_I4`, com o resultado descartado, e no Windows
/// real não saía quadro-chave nenhum depois do primeiro. Com os tipos certos,
/// os testes de `testes` passaram num Windows real (Media Foundation, 4 de 4) e
/// a tela voltou a abrir para quem chega no meio (26/10/2026).
#[derive(Debug, Clone, Copy)]
enum Valor {
    /// `VT_UI4`.
    Ui4(u32),
    /// `VT_BOOL`.
    Booleano(bool),
}

/// Um botão do `ICodecAPI`, quando o codificador oferece um.
///
/// **Falhar aqui não derruba nada.** Nem todo MFT expõe `ICodecAPI`, e os que
/// expõem não expõem os mesmos botões: pedir um quadro-chave a quem não atende
/// deve custar um quadro-chave a menos, e não a transmissão inteira. Mas a
/// recusa **é dita**, a quem chama: em silêncio, foi ela que escondeu o tipo
/// errado.
fn botao(transformador: &IMFTransform, chave: &GUID, valor: Valor) -> Result<(), String> {
    let api = transformador
        .cast::<ICodecAPI>()
        .map_err(|erro| format!("o codificador não expõe ICodecAPI ({erro})"))?;
    let valor = match valor {
        Valor::Ui4(numero) => windows::Win32::System::Variant::VARIANT::from(numero),
        Valor::Booleano(ligado) => windows::Win32::System::Variant::VARIANT::from(ligado),
    };
    // SAFETY: a chave é estática do sistema e o valor vive até o fim da chamada.
    unsafe { api.SetValue(chave, &raw const valor) }.map_err(|erro| erro.to_string())
}

/// O [`botao`] da montagem: a recusa vai ao registro uma vez, com o nome do
/// botão. É uma linha por botão por codificador montado, e não por quadro.
fn botao_dito(transformador: &IMFTransform, nome: &'static str, chave: &GUID, valor: Valor) {
    if let Err(erro) = botao(transformador, chave, valor) {
        tracing::warn!(botao = nome, ?valor, %erro, "o codificador do Windows recusou um ajuste");
    }
}

/// Mantém o COM aberto nesta thread até o último Release do MFT.
pub(super) fn apartamento_de_desmonte() -> Result<impl Drop, ()> {
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
    struct Apartamento(std::marker::PhantomData<*const ()>);
    impl Drop for Apartamento {
        fn drop(&mut self) {
            // SAFETY: o guarda é local da thread em que a abertura teve êxito.
            unsafe { CoUninitialize() };
        }
    }
    // SAFETY: thread própria, sem STA e sem ponteiros do chamador.
    // Tanto S_OK como S_FALSE exigem o fechamento na mesma thread.
    let estado = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    if estado.is_ok() {
        Ok(Apartamento(std::marker::PhantomData))
    } else {
        tracing::error!(
            ?estado,
            "o Windows não abriu o COM para desmontar o codificador"
        );
        Err(())
    }
}

impl Drop for Codificador {
    /// Avisa o transformador de que acabou, antes de soltá-lo.
    ///
    /// **Soltar a interface não é a mesma coisa que encerrar o fluxo.** Um MFT
    /// de hardware segura recursos da GPU entre o `NOTIFY_BEGIN_STREAMING` e o
    /// `NOTIFY_END_STREAMING`, e a contagem de referências do COM não sabe
    /// disso: quem tem de dizer que acabou é quem começou.
    ///
    /// Importa mais do que parece porque este objeto **morre com frequência**.
    /// Trocar de degrau na escada de resolução recomeça captura, codificador e
    /// fluxo juntos — o §3.6 —, e um log de campo mostrou três recomeços em
    /// trinta segundos. Cada sessão abandonada sem aviso é um pedaço de memória
    /// que só volta quando o processo morre.
    ///
    /// Erros são ignorados: já estamos no caminho de desmonte, e não há a quem
    /// contar.
    fn drop(&mut self) {
        // SAFETY: mensagens de ciclo de vida, sem ponteiros nossos, num
        // transformador que ainda é válido — ele só é solto depois deste bloco.
        unsafe {
            let _ = self
                .transformador
                .ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0);
            // Na troca para software, descarte também as entradas e saídas
            // em voo. Nada da referência antiga segue o novo quadro-chave.
            if self.eventos.is_some() {
                let _ = self
                    .transformador
                    .ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0);
            }
            let _ = self
                .transformador
                .ProcessMessage(MFT_MESSAGE_NOTIFY_END_STREAMING, 0);
            // **E desmontar o que foi montado.** Medido: sem esta linha, largar
            // o codificador devolvia 12 MB dos 70 que ele custa — o resto ficava
            // no processo até ele morrer. É o relato de campo: «depois que paro
            // de transmitir ele fica em 70~80 MB, sendo que antes ficava em
            // 7~15».
            //
            // A contagem de referências do COM não alcança isto. O objeto nasceu
            // de `IMFActivate::ActivateObject`, e quem desfaz esse par é
            // `ShutdownObject` — soltar a interface do transformador libera a
            // interface, não a sessão que o driver abriu por baixo.
            let _ = self.ativador.ShutdownObject();
            // E o subsistema, uma vez para cada `MFStartup`. Ele é contado pelo
            // próprio Media Foundation: este par fecha o que este codificador
            // abriu, e não o de mais ninguém.
            let _ = MFShutdown();
        }
    }
}

impl Codificador {
    fn botao(&self, chave: &GUID, valor: Valor) -> Result<(), String> {
        botao(&self.transformador, chave, valor)
    }
}

impl super::CodificaVideo for Codificador {
    fn nome(&self) -> &str {
        Self::nome(self)
    }

    fn medidas(&self) -> (usize, usize) {
        self.medidas
    }

    fn resolucao(&self) -> Resolucao {
        self.resolucao
    }

    fn cadencia(&self) -> Cadencia {
        self.cadencia
    }

    fn quadros_por_segundo(&self) -> u32 {
        self.quadros_por_segundo
    }

    fn teto_bps(&self) -> u32 {
        self.teto_bps
    }

    fn ajustar_teto(&mut self, teto_bps: u32) -> Result<(), ErroDeVideo> {
        // Pelo `ICodecAPI` e **não** refazendo o tipo de saída: trocar o tipo no
        // meio do fluxo obriga a renegociar, e renegociar custa um quadro-chave
        // — que é exatamente o que a costura promete que mudar o teto não custa.
        if let Err(erro) = self.botao(&CODECAPI_AVEncCommonMeanBitRate, Valor::Ui4(teto_bps)) {
            // Uma vez por troca de teto, que é rara (a escada de qualidade), e
            // não por quadro.
            tracing::debug!(%erro, teto_bps, "o codificador do Windows recusou o teto novo");
        }
        self.teto_bps = teto_bps;
        Ok(())
    }

    fn ajustar_quadros(&mut self, quadros_por_segundo: u32) -> Result<u32, ErroDeVideo> {
        let valendo = quadros_por_segundo.clamp(super::PISO_DE_QUADROS, self.cadencia.hz());
        // **Só o número, e não o tipo de mídia.** Trocar `MF_MT_FRAME_RATE` com
        // o fluxo aberto exige `MFT_MESSAGE_COMMAND_FLUSH` mais `SetOutputType`,
        // e as duas juntas custam um IDR — que é exatamente o preço que esta
        // porta existe para não pagar.
        //
        // O que faz o MFT gastar mais bits em cada quadro é receber menos
        // quadros com a duração certa, e `self.quadros_por_segundo` já é quem
        // calcula `SetSampleTime` e `SetSampleDuration` em `amostra`. O CBR
        // persegue a média ao longo de um segundo qualquer que seja a contagem.
        self.quadros_por_segundo = valendo;
        Ok(valendo)
    }

    fn codificar(
        &mut self,
        quadro: &super::QuadroI420,
        pedido_de_chave: bool,
    ) -> Result<Option<super::QuadroCodificado>, ErroDeVideo> {
        self.codificar_ou_colher(Some(quadro.clone()), pedido_de_chave)
    }

    fn codificar_ou_colher(
        &mut self,
        nova: Option<super::QuadroI420>,
        pedido_de_chave: bool,
    ) -> Result<Option<super::QuadroCodificado>, ErroDeVideo> {
        if let Some(quadro) = &nova {
            if (quadro.largura(), quadro.altura()) != self.medidas {
                return Err(ErroDeVideo::QuadroDeTamanhoErrado {
                    esperado: self.medidas,
                    recebido: (quadro.largura(), quadro.altura()),
                });
            }
        }
        if self.eventos.is_none() {
            let Some(quadro) = nova else {
                return Ok(None);
            };
            let resultado = self
                .entregar(&quadro, pedido_de_chave)
                .and_then(|_| self.tirar_saida())
                .map(|saida| saida.map(|s| s.quadro));
            self.fluxo.ultima = Some(quadro);
            return resultado;
        }

        // O laço usa o MFT como porta de entrada e saída. Devolva o estado
        // mesmo no erro, para a reserva aproveitar a imagem mais recente.
        let mut fluxo = std::mem::take(&mut self.fluxo);
        let passo = fluxo.avancar(self, nova, pedido_de_chave, std::time::Instant::now());
        self.fluxo = fluxo;
        passo
    }
}

impl super::reserva::Sistema for Codificador {
    fn tomar_ultima(&mut self) -> Option<super::QuadroI420> {
        self.nv12 = Vec::new();
        self.fluxo.ultima.take()
    }
}

impl Transformador for Codificador {
    fn evento(&mut self) -> Result<Option<Evento>, ErroDeVideo> {
        let Some(eventos) = &self.eventos else {
            return Ok(None);
        };
        // SAFETY: o MFT armado é o dono da fila. Sem espera para a bomba
        // poder ler a próxima ordem mesmo quando o driver silencia.
        let evento = match unsafe { eventos.GetEvent(MF_EVENT_FLAG_NO_WAIT) } {
            Ok(evento) => evento,
            Err(erro) if erro.code() == MF_E_NO_EVENTS_AVAILABLE => return Ok(None),
            Err(erro) => return Err(recusa("consultar o codificador", erro)),
        };
        // SAFETY: o evento retornado segue vivo durante as duas consultas.
        unsafe { evento.GetStatus() }
            .and_then(|estado| estado.ok())
            .map_err(|erro| recusa("ler o estado do codificador", erro))?;
        let tipo = unsafe { evento.GetType() }
            .map_err(|erro| recusa("ler o evento do codificador", erro))?;
        Ok(Some(if tipo == METransformNeedInput.0 as u32 {
            Evento::Entrada
        } else if tipo == METransformHaveOutput.0 as u32 {
            Evento::Saida
        } else if tipo == MEError.0 as u32 {
            return Err(recusa("ler o evento do codificador", "MEError"));
        } else {
            Evento::Outro
        }))
    }

    fn entregar(
        &mut self,
        quadro: &super::QuadroI420,
        pedido_de_chave: bool,
    ) -> Result<i64, ErroDeVideo> {
        self.para_nv12(quadro)?;
        if pedido_de_chave {
            // O fluxo assíncrono reconhece pelo carimbo quando este
            // pedido já teve resposta. Uma recusa é dita só uma vez.
            if let Err(erro) = self.botao(&CODECAPI_AVEncVideoForceKeyFrame, Valor::Ui4(1)) {
                if !self.disse_da_chave {
                    self.disse_da_chave = true;
                    tracing::warn!(%erro, "o codificador do Windows recusou o pedido de quadro-chave");
                }
            }
        }
        let amostra = self.amostra()?;
        let carimbo = self.contador;
        self.contador = self
            .contador
            .saturating_add(10_000_000 / i64::from(self.quadros_por_segundo.max(1)));

        // SAFETY: a amostra continua viva durante a chamada. O MFT
        // que a retém adquire sua própria referência.
        unsafe { self.transformador.ProcessInput(0, &amostra, 0) }
            .map_err(|erro| recusa("entregar um quadro ao codificador", erro))?;
        Ok(carimbo)
    }

    fn colher(&mut self) -> Result<Option<Saida>, ErroDeVideo> {
        self.tirar_saida()
    }
}

#[cfg(test)]
mod testes {
    use super::super::{CodificaVideo as _, ConfigDoCodificador, QuadroI420};
    use super::*;

    /// Um quadro com bordas, que é o conteúdo caro de uma tela de trabalho.
    fn quadro(resolucao: Resolucao, passo: usize) -> QuadroI420 {
        let (largura, altura) = (resolucao.largura(), resolucao.altura());
        let mut luma = Vec::with_capacity(largura * altura);
        for linha in 0..altura {
            for coluna in 0..largura {
                let claro = ((coluna + passo) / 8 + linha / 12).is_multiple_of(2);
                luma.push(if claro { 235 } else { 16 });
            }
        }
        let croma = vec![128_u8; largura.div_ceil(2) * altura.div_ceil(2)];
        QuadroI420::novo(largura, altura, luma, croma.clone(), croma)
            .expect("os planos de um I420 montado aqui")
    }

    fn config(resolucao: Resolucao) -> ConfigDoCodificador {
        ConfigDoCodificador {
            medidas: None,
            resolucao,
            cadencia: Cadencia::Q30,
            teto_bps: 2_000_000,
        }
    }

    /// O primeiro quadro sai como porta de entrada, em Annex-B.
    ///
    /// A prova irmã da do `macos.rs`, e a única que roda numa máquina de
    /// verdade: este arquivo é compilado a partir de um Mac e **nunca foi
    /// executado** até este teste rodar no runner do CI. Ver o cabeçalho.
    #[test]
    fn o_primeiro_quadro_e_porta_de_entrada() {
        let resolucao = Resolucao::P720;
        let mut codificador = match Codificador::novo(&config(resolucao)) {
            Ok(codificador) => codificador,
            Err(erro) => {
                eprintln!("PULADO: esta máquina não deu um codificador de H.264 ({erro}).");
                return;
            }
        };

        // O MFT pode pedir mais imagens ou ainda estar trabalhando.
        // Quando não houver saída, dê ao driver um tique como o da bomba.
        let mut primeiro = None;
        for i in 0..20 {
            if let Some(saiu) = codificador
                .codificar(&quadro(resolucao, i), i == 0)
                .expect("codificar")
            {
                primeiro = Some(saiu);
                break;
            }
            std::thread::sleep(std::time::Duration::from_secs_f64(1.0 / 30.0));
        }
        let primeiro = primeiro.expect("nenhum quadro saiu em vinte entregas");

        assert!(
            primeiro.chave,
            "o primeiro quadro que saiu não é porta de entrada; quem chegar \
             depois nunca vai conseguir abrir a transmissão"
        );
        assert_eq!(
            primeiro.bytes.get(..4),
            Some(&[0, 0, 0, 1][..]),
            "o Media Foundation devia entregar Annex-B e não entregou; \
             se ele passou a entregar AVCC, este caminho precisa converter \
             como o `macos.rs` converte"
        );
    }

    /// Codifica até sair um quadro, com o pedido de chave ligado enquanto a
    /// chave não sai (a regra da `seele-core::bomba`), e devolve quantas
    /// entregas custou e se saiu chave.
    fn ate_sair(
        codificador: &mut Codificador,
        resolucao: Resolucao,
        passo: &mut usize,
        pedir: bool,
    ) -> Option<(usize, bool)> {
        for entregas in 1..=20 {
            *passo += 1;
            if let Some(saiu) = codificador
                .codificar(&quadro(resolucao, *passo), pedir)
                .expect("codificar")
            {
                return Some((entregas, saiu.chave));
            }
            std::thread::sleep(std::time::Duration::from_secs_f64(1.0 / 30.0));
        }
        None
    }

    /// **O pedido de quadro-chave vale depois do primeiro**, no meio do fluxo.
    ///
    /// O defeito de 26/10/2026: o primeiro IDR saía (o teste acima passava) e
    /// nenhum outro, nem pedido — o `ForceKeyFrame` ia como `VT_I4`, e a
    /// propriedade é `VT_UI4`. Quem entrava numa transmissão já em curso
    /// esperava para sempre. Aqui: a porta de entrada, dez quadros comuns, e
    /// depois o pedido, que tem de sair como chave em poucas entregas.
    #[test]
    fn o_pedido_de_quadro_chave_vale_no_meio_do_fluxo() {
        let resolucao = Resolucao::P720;
        let mut codificador = match Codificador::novo(&config(resolucao)) {
            Ok(codificador) => codificador,
            Err(erro) => {
                eprintln!("PULADO: esta máquina não deu um codificador de H.264 ({erro}).");
                return;
            }
        };
        let mut passo = 0;
        let (_, primeiro) =
            ate_sair(&mut codificador, resolucao, &mut passo, true).expect("o primeiro quadro");
        assert!(primeiro, "o primeiro quadro não é porta de entrada");

        // Dez quadros sem pedido, bem antes do GOP de 2 s (60 quadros a 30 por
        // segundo): eles são o «meio do fluxo», e não podem ser chave.
        let mut comuns = 0;
        for _ in 0..10 {
            if let Some((_, chave)) = ate_sair(&mut codificador, resolucao, &mut passo, false) {
                if !chave {
                    comuns += 1;
                }
            }
        }
        assert!(
            comuns > 0,
            "nenhum quadro comum saiu depois do primeiro: sem eles este teste não prova o meio do fluxo"
        );

        // O pedido, ligado até a chave sair, como a bomba faz.
        let mut entregas_ate_a_chave = None;
        let mut entregas = 0;
        while entregas < 10 {
            let Some((custou, chave)) = ate_sair(&mut codificador, resolucao, &mut passo, true)
            else {
                break;
            };
            entregas += custou;
            if chave {
                entregas_ate_a_chave = Some(entregas);
                break;
            }
        }
        assert!(
            entregas_ate_a_chave.is_some(),
            "o pedido de quadro-chave no meio do fluxo não produziu chave em 10 entregas: quem \
             entra numa transmissão em curso nunca abre a tela"
        );
    }

    /// **O GOP de 2 s vale**: sem pedido nenhum, sai uma chave por conta própria
    /// dentro de três intervalos (180 quadros a 30 por segundo).
    #[test]
    fn sai_um_quadro_chave_sozinho_pelo_gop() {
        let resolucao = Resolucao::P720;
        let mut codificador = match Codificador::novo(&config(resolucao)) {
            Ok(codificador) => codificador,
            Err(erro) => {
                eprintln!("PULADO: esta máquina não deu um codificador de H.264 ({erro}).");
                return;
            }
        };
        let mut passo = 0;
        let (_, primeiro) =
            ate_sair(&mut codificador, resolucao, &mut passo, true).expect("o primeiro quadro");
        assert!(primeiro, "o primeiro quadro não é porta de entrada");
        let mut chave_sozinha = false;
        for _ in 0..180 {
            if let Some((_, chave)) = ate_sair(&mut codificador, resolucao, &mut passo, false) {
                if chave {
                    chave_sozinha = true;
                    break;
                }
            }
        }
        assert!(
            chave_sozinha,
            "nenhum quadro-chave sozinho em 180 quadros: o GOP de 2 s não está valendo"
        );
    }

    /// As bandeiras medidas em 12/11/2026, e o que cada uma manda fazer.
    ///
    /// 0x103 é o «NVIDIA H.264 Encoder MFT» e 0x100 o «Microsoft AVC DX12
    /// Encoder», os dois de hardware; 0x0 é o «H264 Encoder MFT» de software.
    #[test]
    fn so_quem_fornece_as_amostras_e_conduzido() {
        assert!(fornece_as_amostras(0x103));
        assert!(fornece_as_amostras(0x100));
        assert!(fornece_as_amostras(
            MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES.0 as u32
        ));
        assert!(!fornece_as_amostras(0x0));
        // Amostra inteira, uma por buffer, tamanho fixo: nenhuma delas diz
        // quem aloca.
        assert!(!fornece_as_amostras(0x7));
    }

    /// **A máquina sem codificador de hardware**: o de software é recusado ao
    /// armar, e a recusa diz por quê.
    ///
    /// O defeito de 12/11/2026, que só o runner do CI mostrou porque só ele não
    /// tem placa de vídeo: `novo` aceitava o «H264 Encoder MFT» de software, e
    /// todo quadro morria em `colher` com `E_INVALIDARG` (0x80070057). Com
    /// `novo` passando, o [`super::super::armar`] nunca caía para o OpenH264 —
    /// e a pessoa ficava com uma transmissão aberta e sem imagem.
    ///
    /// Aqui a enumeração é restrita ao software, que é o que aquela máquina
    /// enxerga. Os dois desfechos honestos passam: ou `novo` recusa dizendo o
    /// motivo, ou entrega um codificador **que codifica**. O que reprova é o
    /// terceiro — armar e não entregar quadro —, que é o defeito.
    #[test]
    fn o_codificador_de_software_e_recusado_ao_armar() {
        let resolucao = Resolucao::P720;
        let mut codificador = match Codificador::novo_com(&config(resolucao), Busca::SoDeSoftware) {
            Err(ErroDeVideo::CodecRecusou { operacao, detalhe }) => {
                if operacao == "procurar um codificador de H.264" {
                    eprintln!(
                        "PULADO: esta máquina não tem codificador de H.264 de software ({detalhe})."
                    );
                    return;
                }
                assert_eq!(
                    operacao, CONFERIR_A_SAIDA,
                    "o codificador de software foi recusado por outro motivo ({detalhe}): \
                     a recusa que este teste guarda é a de quem não fornece as amostras"
                );
                assert!(
                    detalhe.contains("não fornece as próprias amostras"),
                    "a recusa não diz o motivo a quem lê o registro: {detalhe}"
                );
                return;
            }
            Err(outro) => panic!("uma recusa sem nome: {outro:?}"),
            Ok(codificador) => codificador,
        };

        // Ele disse que fornece as amostras: então tem de entregar um quadro.
        let mut passo = 0;
        let saiu = ate_sair(&mut codificador, resolucao, &mut passo, true);
        assert!(
            saiu.is_some(),
            "«{}» foi aceito ao armar e não entregou quadro em vinte entregas",
            codificador.nome()
        );
    }

    /// Um quadro de outro tamanho é recusado antes de tocar no sistema.
    #[test]
    fn um_quadro_de_outro_tamanho_e_recusado() {
        let mut codificador = match Codificador::novo(&config(Resolucao::P720)) {
            Ok(codificador) => codificador,
            Err(erro) => {
                eprintln!("PULADO: esta máquina não deu um codificador de H.264 ({erro}).");
                return;
            }
        };
        let erro = codificador
            .codificar(&quadro(Resolucao::P540, 0), true)
            .expect_err("um quadro de 540p num codificador de 720p tem de ser recusado");
        assert!(matches!(erro, ErroDeVideo::QuadroDeTamanhoErrado { .. }));
    }
}

#[cfg(test)]
mod medida_de_memoria {
    use super::super::{CodificaVideo as _, ConfigDoCodificador, QuadroI420};
    use super::*;

    /// O conjunto de trabalho deste processo, em MB.
    fn memoria_mb() -> f64 {
        use windows::Win32::System::ProcessStatus::{
            GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
        };
        use windows::Win32::System::Threading::GetCurrentProcess;

        let mut info = PROCESS_MEMORY_COUNTERS::default();
        let tamanho = u32::try_from(std::mem::size_of::<PROCESS_MEMORY_COUNTERS>()).unwrap_or(0);
        // SAFETY: o destino é um local válido do tamanho declarado, e o
        // pseudo-handle do processo atual não precisa ser fechado.
        let ok = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut info, tamanho) };
        if ok.is_err() {
            return 0.0;
        }
        info.WorkingSetSize as f64 / (1024.0 * 1024.0)
    }

    fn quadro(resolucao: Resolucao, passo: usize) -> QuadroI420 {
        let (largura, altura) = (resolucao.largura(), resolucao.altura());
        let mut luma = Vec::with_capacity(largura * altura);
        for linha in 0..altura {
            for coluna in 0..largura {
                luma.push(if ((coluna + passo) / 8 + linha / 12).is_multiple_of(2) {
                    235
                } else {
                    16
                });
            }
        }
        let croma = vec![128_u8; largura.div_ceil(2) * altura.div_ceil(2)];
        QuadroI420::novo(largura, altura, luma, croma.clone(), croma).expect("os planos")
    }

    /// Quanto o codificador custa, e se o custo **cresce**.
    ///
    /// A pergunta veio de campo: «estou acostumado com o SEELE a 15 MB;
    /// compartilhando tela ele vai para 120». Duas coisas muito diferentes podem
    /// produzir isso — um custo fixo de sessão de hardware, que é o preço do
    /// que se está usando, ou um vazamento, que é defeito. Só medir duas
    /// rodadas iguais separa as duas: se a segunda custa como a primeira, vaza.
    ///
    /// Não reprova por número: o custo legítimo de um MFT de hardware varia por
    /// driver e por GPU, e um limiar fixo aqui reprovaria máquina honesta. O que
    /// ele imprime é o que responde.
    #[test]
    fn quanto_o_codificador_segura_de_memoria() {
        let resolucao = Resolucao::P1080;
        let config = ConfigDoCodificador {
            medidas: None,
            resolucao,
            cadencia: Cadencia::Q60,
            teto_bps: 4_000_000,
        };
        // Os quadros são montados antes de tudo: eles também ocupam memória, e
        // medi-los junto com o codificador confundiria as duas contas.
        let quadros: Vec<QuadroI420> = (0..60).map(|p| quadro(resolucao, p)).collect();
        let antes = memoria_mb();

        let mut codificador = match Codificador::novo(&config) {
            Ok(codificador) => codificador,
            Err(erro) => {
                eprintln!("PULADO: esta máquina não deu um codificador de H.264 ({erro}).");
                return;
            }
        };
        let armado = memoria_mb();

        let mut marcos = Vec::new();
        for rodada in 0..5 {
            for (i, q) in quadros.iter().enumerate() {
                let _ = codificador.codificar(q, rodada == 0 && i == 0);
            }
            marcos.push(memoria_mb());
        }

        // **E depois de largar.** É a outra metade da pergunta, e a que o
        // relato de campo faz: «depois que paro de transmitir ele fica em 70~80
        // MB, sendo que antes ficava em 7~15. Não deveria voltar ao normal?».
        //
        // Largar o codificador tem de devolver a sessão do MFT. Se o número não
        // cair aqui, ou o `Drop` não está encerrando o que devia, ou o Windows
        // segura as páginas no conjunto de trabalho até haver pressão — e as
        // duas pedem trabalhos diferentes.
        drop(codificador);
        std::thread::sleep(std::time::Duration::from_millis(500));
        let depois_de_largar = memoria_mb();

        eprintln!(
            "MEMÓRIA 1080p60: antes {antes:.1} MB | armado {armado:.1} MB (+{:.1}) | \
             depois de 60, 120, 180, 240, 300 quadros: {} | largado {depois_de_largar:.1} MB",
            armado - antes,
            marcos
                .iter()
                .map(|m| format!("{m:.1}"))
                .collect::<Vec<_>>()
                .join(" ")
        );
    }

    /// Quanto cem recusas deixam no processo.
    ///
    /// Recusar deixou de ser raro: numa máquina sem codificador de hardware o
    /// de software é recusado **a cada vez que a tela é armada**, e ela é
    /// rearmada a cada troca de degrau. Uma recusa que não devolvesse a sessão
    /// do ativador e o `MFStartup` seria o vazamento do relato de campo, só que
    /// sem transmissão nenhuma por hardware para explicá-lo.
    ///
    /// Medido em 12/11/2026, com a enumeração restrita ao software: **−0,6 MB**
    /// depois de cem recusas com o desmonte de `novo_com`, **+27,6 MB** sem ele.
    ///
    /// Não reprova por número, pelo motivo da medida de cima e por mais um: o
    /// conjunto de trabalho é do processo inteiro, e os outros testes deste
    /// binário alocam quadros de 1080p ao mesmo tempo — rodando junto com eles
    /// ela já imprimiu +86 MB com o desmonte no lugar. **O número só responde
    /// com `--test-threads=1`.**
    #[test]
    fn quanto_cem_recusas_deixam_no_processo() {
        let config = ConfigDoCodificador {
            medidas: None,
            resolucao: Resolucao::P720,
            cadencia: Cadencia::Q30,
            teto_bps: 2_000_000,
        };
        let antes = memoria_mb();
        let mut recusas = 0;
        for _ in 0..100 {
            if Codificador::novo_com(&config, Busca::SoDeSoftware).is_err() {
                recusas += 1;
            }
        }
        let depois = memoria_mb();
        eprintln!(
            "RECUSAS: {recusas} de 100 | antes {antes:.1} MB | depois {depois:.1} MB ({:+.1})",
            depois - antes
        );
    }
}
