// A tela do celular para a sala: a imagem pelo MediaProjection, codificada em
// H.264 pelo codificador de hardware, e o som dos outros apps (o jogo) pelo
// AudioPlaybackCapture. Os dois vão ao Rust pelos métodos nativos de
// `NativoDaTela`, que os põem na mesma transmissão de tela do computador.
//
// **A voz dos outros nunca volta para a sala.** O SEELE toca a voz da chamada,
// e o AudioPlaybackCapture pegaria esse som junto com o do jogo. Duas travas,
// cada uma bastaria sozinha:
//   - `excludeUid(Process.myUid())` na configuração da captura: o som deste app
//     fica de fora do que é capturado;
//   - `android:allowAudioPlaybackCapture="false"` no manifesto: o sistema não
//     entrega o som deste app a captura nenhuma (nem à dele mesmo).
// A prova é a mesma da frente eco-da-tela: a sala toca 440 Hz no celular, o
// jogo toca 1700 Hz, e no som da tela que chega à sala o 1700 aparece e o 440
// não.
//
// **O quadro-chave é sob demanda.** O codificador nasce com um intervalo
// enorme entre quadros-chave; o Rust pede um quando alguém precisa
// (`pedirQuadroChave`), como faz com a câmera da janela.

package tech.datadev.seele.celular

import android.annotation.SuppressLint
import android.content.Context
import android.hardware.display.DisplayManager
import android.hardware.display.VirtualDisplay
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioPlaybackCaptureConfiguration
import android.media.AudioRecord
import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaFormat
import android.media.projection.MediaProjection
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.HandlerThread
import android.os.Process
import android.util.Log

/** Os métodos nativos, na biblioteca do app (`plugin/src/jni_tela.rs`). */
object NativoDaTela {
    /** Um quadro H.264 Annex-B; devolve quantos estão na fila, ou -1 se recusado. */
    @JvmStatic external fun quadro(bytes: ByteArray, chave: Boolean): Int

    /** `quantos` amostras intercaladas de 16 bits do som da tela. */
    @JvmStatic external fun som(amostras: ShortArray, quantos: Int, taxa: Int, canais: Int)

    /** A captura parou sem o Rust pedir (o sistema, ou a pessoa pelo aviso do sistema). */
    @JvmStatic external fun parou(motivo: String)
}

/** O que o Rust pediu ao codificador: medidas, cadência e teto de banda. */
data class Codificacao(val largura: Int, val altura: Int, val quadros: Int, val bits: Int)

class TelaDoCelular(
    private val contexto: Context,
    private val projecao: MediaProjection,
    private val codificacao: Codificacao,
) {
    companion object {
        private const val ETIQUETA = "SeeleTela"
        private const val TAXA = 48_000
        private const val CANAIS = 2
        /** 10 ms de som por entrega, como a voz. */
        private const val AMOSTRAS_POR_VEZ = TAXA / 100 * CANAIS

        /** A captura ligada agora: uma por app. */
        @Volatile
        var atual: TelaDoCelular? = null
            private set
    }

    private val linha = HandlerThread("seele-tela").apply { start() }
    private val mao = Handler(linha.looper)
    private var codificador: MediaCodec? = null
    private var tela: VirtualDisplay? = null
    private var gravador: AudioRecord? = null
    private var linhaDoSom: Thread? = null
    @Volatile private var ligada = false
    /** SPS e PPS: vão na frente de todo quadro-chave, para quem entra no meio. */
    private var cabecalho: ByteArray? = null
    /** Quantos quadros saíram do codificador, para o registro. */
    private var saidos = 0L

    private val aoParar = object : MediaProjection.Callback() {
        override fun onStop() {
            if (ligada) {
                desligar()
                NativoDaTela.parou("sistema")
            }
        }
    }

    fun ligar() {
        atual?.desligar()
        atual = this
        ligada = true
        // Desde o Android 14 o callback vem antes da tela virtual, ou ela não nasce.
        projecao.registerCallback(aoParar, mao)
        ligarAImagem()
        ligarOSom()
    }

    fun pedirQuadroChave() {
        Log.d(ETIQUETA, "quadro-chave pedido")
        val parametros = Bundle().apply { putInt(MediaCodec.PARAMETER_KEY_REQUEST_SYNC_FRAME, 0) }
        try {
            codificador?.setParameters(parametros)
        } catch (erro: IllegalStateException) {
            Log.w(ETIQUETA, "o codificador não aceitou o pedido de quadro-chave", erro)
        }
    }

    /**
     * O teto de banda do fluxo andou. O codificador mira em 85% dele: quem mira
     * no teto o estoura a cada quadro mais gordo, e o balde do fluxo descarta o
     * que estoura.
     */
    fun mudarBanda(teto: Int) {
        if (teto <= 0) return
        val parametros = Bundle().apply { putInt(MediaCodec.PARAMETER_KEY_VIDEO_BITRATE, teto / 100 * 85) }
        try {
            codificador?.setParameters(parametros)
        } catch (erro: IllegalStateException) {
            Log.w(ETIQUETA, "o codificador não aceitou a banda nova", erro)
        }
    }

    fun desligar() {
        if (!ligada) return
        ligada = false
        if (atual === this) atual = null
        linhaDoSom?.interrupt()
        try { gravador?.stop() } catch (_: IllegalStateException) {}
        gravador?.release()
        gravador = null
        tela?.release()
        tela = null
        try { codificador?.stop() } catch (_: IllegalStateException) {}
        codificador?.release()
        codificador = null
        projecao.unregisterCallback(aoParar)
        projecao.stop()
        linha.quitSafely()
    }

    private fun ligarAImagem() {
        val formato = MediaFormat.createVideoFormat(
            MediaFormat.MIMETYPE_VIDEO_AVC, codificacao.largura, codificacao.altura
        ).apply {
            setInteger(MediaFormat.KEY_COLOR_FORMAT, MediaCodecInfo.CodecCapabilities.COLOR_FormatSurface)
            setInteger(MediaFormat.KEY_BIT_RATE, codificacao.bits)
            setInteger(MediaFormat.KEY_FRAME_RATE, codificacao.quadros)
            setInteger(MediaFormat.KEY_BITRATE_MODE, MediaCodecInfo.EncoderCapabilities.BITRATE_MODE_VBR)
            // Quadro-chave só quando pedido: o primeiro, e os de `pedirQuadroChave`.
            setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, 3600)
            // A tela parada não para o fluxo: o último quadro se repete a cada 100 ms.
            setLong(MediaFormat.KEY_REPEAT_PREVIOUS_FRAME_AFTER, 100_000L)
            // Baseline (sem quadro B, sem CABAC): o que o decodificador do
            // computador (OpenH264) e o da janela leem.
            setInteger(MediaFormat.KEY_PROFILE, MediaCodecInfo.CodecProfileLevel.AVCProfileBaseline)
            setInteger(MediaFormat.KEY_LEVEL, MediaCodecInfo.CodecProfileLevel.AVCLevel4)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) setInteger(MediaFormat.KEY_MAX_B_FRAMES, 0)
        }
        val codec = MediaCodec.createEncoderByType(MediaFormat.MIMETYPE_VIDEO_AVC)
        codec.setCallback(object : MediaCodec.Callback() {
            override fun onInputBufferAvailable(codec: MediaCodec, indice: Int) {}

            override fun onOutputBufferAvailable(codec: MediaCodec, indice: Int, info: MediaCodec.BufferInfo) {
                val saida = try { codec.getOutputBuffer(indice) } catch (_: IllegalStateException) { null }
                if (saida != null && info.size > 0) {
                    val bytes = ByteArray(info.size)
                    saida.position(info.offset)
                    saida.get(bytes, 0, info.size)
                    entregar(bytes, info.flags)
                }
                try { codec.releaseOutputBuffer(indice, false) } catch (_: IllegalStateException) {}
            }

            override fun onError(codec: MediaCodec, erro: MediaCodec.CodecException) {
                Log.e(ETIQUETA, "o codificador de vídeo falhou", erro)
                if (ligada) {
                    desligar()
                    NativoDaTela.parou("codificador")
                }
            }

            override fun onOutputFormatChanged(codec: MediaCodec, formato: MediaFormat) {}
        }, mao)
        codec.configure(formato, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
        val superficie = codec.createInputSurface()
        codec.start()
        codificador = codec
        val densidade = contexto.resources.displayMetrics.densityDpi
        tela = projecao.createVirtualDisplay(
            "seele-tela", codificacao.largura, codificacao.altura, densidade,
            DisplayManager.VIRTUAL_DISPLAY_FLAG_AUTO_MIRROR, superficie, null, mao
        )
    }

    private fun entregar(bytes: ByteArray, bandeiras: Int) {
        if (bandeiras and MediaCodec.BUFFER_FLAG_CODEC_CONFIG != 0) {
            cabecalho = bytes
            return
        }
        val chave = bandeiras and MediaCodec.BUFFER_FLAG_KEY_FRAME != 0
        val quadro = if (chave) (cabecalho ?: ByteArray(0)) + bytes else bytes
        val naFila = NativoDaTela.quadro(quadro, chave)
        saidos += 1
        // O primeiro, os quadros-chave, e depois um a cada potência de dois.
        if (chave || saidos and (saidos - 1) == 0L) Log.i(ETIQUETA, "quadro $saidos: chave=$chave ${quadro.size} bytes, fila=$naFila")
        if (naFila < 0 && !chave) {
            // Recusado (fila cheia, ou a transmissão ainda sem nome): o próximo
            // tem de ser chave, ou quem assiste decodifica lixo.
            pedirQuadroChave()
        }
    }

    @SuppressLint("MissingPermission") // o microfone já foi concedido para a chamada
    private fun ligarOSom() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) return // AudioPlaybackCapture nasceu no 10
        val configuracao = AudioPlaybackCaptureConfiguration.Builder(projecao)
            .addMatchingUsage(AudioAttributes.USAGE_MEDIA)
            .addMatchingUsage(AudioAttributes.USAGE_GAME)
            .addMatchingUsage(AudioAttributes.USAGE_UNKNOWN)
            .excludeUid(Process.myUid())
            .build()
        val formato = AudioFormat.Builder()
            .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
            .setSampleRate(TAXA)
            .setChannelMask(AudioFormat.CHANNEL_IN_STEREO)
            .build()
        val minimo = AudioRecord.getMinBufferSize(TAXA, AudioFormat.CHANNEL_IN_STEREO, AudioFormat.ENCODING_PCM_16BIT)
        val gravando = try {
            AudioRecord.Builder()
                .setAudioPlaybackCaptureConfig(configuracao)
                .setAudioFormat(formato)
                .setBufferSizeInBytes(maxOf(minimo, AMOSTRAS_POR_VEZ * 2 * 4))
                .build()
        } catch (erro: Exception) {
            // Sem o som a imagem segue: a sala vê o jogo sem ouvir.
            Log.w(ETIQUETA, "o som da tela não abriu; segue só a imagem", erro)
            return
        }
        gravador = gravando
        gravando.startRecording()
        linhaDoSom = Thread({
            Process.setThreadPriority(Process.THREAD_PRIORITY_URGENT_AUDIO)
            val pedaco = ShortArray(AMOSTRAS_POR_VEZ)
            while (ligada && !Thread.currentThread().isInterrupted) {
                val lidos = gravando.read(pedaco, 0, pedaco.size)
                if (lidos > 0) NativoDaTela.som(pedaco, lidos, TAXA, CANAIS)
                else if (lidos < 0) break
            }
        }, "seele-som-da-tela").apply { start() }
    }
}
