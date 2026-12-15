// SEELE — o serviço da chamada no Android.
//
// **Por que existe.** A voz é do Rust e roda em threads próprias, mas o Android
// não deixa um app no fundo capturar o microfone: desde o Android 14, só com um
// serviço em primeiro plano do tipo `microphone` aberto enquanto o app estava na
// frente. Sem ele, ao abrir o jogo, a captura passa a entregar silêncio (e o
// processo vira candidato a ser morto). É o mesmo motivo de o Discord mostrar
// a notificação fixa durante a chamada.
//
// O serviço não toca nem grava nada: quem faz isso é o AAudio, pelo `cpal`, do
// lado do Rust. Aqui mora o que segura o processo vivo e audível:
//
// - a notificação «Na chamada · <sala>», com «Desligar/Ligar microfone» e
//   «Sair da chamada», que avisam o Rust (o app pode estar dormindo);
// - o foco de áudio pedido como «pode abaixar os outros»
//   (`AUDIOFOCUS_GAIN_TRANSIENT_MAY_DUCK`): o jogo abaixa em vez de parar, e
//   quando é o jogo que pede o foco, a chamada **não** solta nada: perder o
//   foco aqui não para a captura nem a voz dos outros;
// - a CPU e o Wi-Fi acordados com a tela apagada;
// - o vigia da captura (Android 10+): quando o sistema silencia o microfone
//   deste app (uma ligação, outro app com prioridade), o Rust e a interface
//   ficam sabendo, e de novo quando ele volta;
// - a tela, quando a pessoa a compartilha (`TELA_LIGAR`): desde o Android 14 o
//   MediaProjection só nasce dentro de um serviço em primeiro plano do tipo
//   `mediaProjection`, pedido **depois** do consentimento. O mesmo serviço sobe
//   de novo com o tipo a mais, e a mesma notificação fica, agora dizendo
//   «Mostrando a sua tela» e com o botão «Parar a tela» (`TELA_PARAR`,
//   botao-tela-android), que para a captura e avisa o Rust, que para a
//   transmissão: o mesmo caminho de quando o sistema tira a captura.

package tech.datadev.seele.celular

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.media.AudioRecordingConfiguration
import android.media.projection.MediaProjectionManager
import android.net.wifi.WifiManager
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.content.ContextCompat
import app.tauri.plugin.JSObject

class ChamadaService : Service() {
    companion object {
        const val LIGAR = "tech.datadev.seele.chamada.LIGAR"
        const val DESLIGAR = "tech.datadev.seele.chamada.DESLIGAR"
        const val MUDO = "tech.datadev.seele.chamada.MUDO"
        const val SAIR = "tech.datadev.seele.chamada.SAIR"
        const val TITULO = "titulo"
        const val TEXTO = "texto"
        const val MUDO_EXTRA = "mudo"
        const val TELA_LIGAR = "tech.datadev.seele.chamada.TELA_LIGAR"
        const val TELA_DESLIGAR = "tech.datadev.seele.chamada.TELA_DESLIGAR"
        /** O botão «Parar a tela» da notificação: a pessoa, e não o Rust, para. */
        const val TELA_PARAR = "tech.datadev.seele.chamada.TELA_PARAR"
        const val CODIGO = "codigo"
        const val DADOS = "dados"
        const val LARGURA = "largura"
        const val ALTURA = "altura"
        const val QUADROS = "quadros"
        const val BITS = "bits"

        private const val CANAL = "chamada"
        private const val ID_DA_NOTIFICACAO = 7301
        private const val ETIQUETA = "SeeleChamada"

        /** Se o serviço está de pé: o `sairDaChamada` não acorda um serviço morto. */
        @Volatile
        var ligado = false
            private set
    }

    private val audio by lazy { getSystemService(Context.AUDIO_SERVICE) as AudioManager }
    private var foco: AudioFocusRequest? = null
    private var vigiaDaCaptura: AudioManager.AudioRecordingCallback? = null
    private var cortado = false
    private var acordado: PowerManager.WakeLock? = null
    private var wifi: WifiManager.WifiLock? = null
    private var ultimaNotificacao: Notification? = null
    private var comTela = false
    /** O que a notificação diz agora: ela é refeita quando a tela liga e desliga. */
    private var titulo = "Na chamada"
    private var texto = ""
    private var mudo = false

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            LIGAR -> {
                mostrar(
                    intent.getStringExtra(TITULO) ?: "Na chamada",
                    intent.getStringExtra(TEXTO) ?: "",
                    intent.getBooleanExtra(MUDO_EXTRA, false)
                )
                if (!ligado) {
                    ligado = true
                    segurar()
                }
            }
            MUDO -> avisar(JSObject().put("tipo", "acao").put("acao", "mudo"))
            SAIR -> avisar(JSObject().put("tipo", "acao").put("acao", "sair"))
            DESLIGAR -> desligar()
            TELA_LIGAR -> ligarATela(intent)
            TELA_DESLIGAR -> desligarATela()
            TELA_PARAR -> pararATelaPelaNotificacao()
            // Recriado pelo sistema sem pedido (não deveria, com START_NOT_STICKY):
            // sem a chamada do Rust por trás, não há o que segurar.
            else -> desligar()
        }
        return START_NOT_STICKY
    }

    override fun onDestroy() {
        soltar()
        ligado = false
        super.onDestroy()
    }

    private fun avisar(aviso: JSObject) {
        val plugin = SeeleCelularPlugin.atual
        if (plugin == null) {
            Log.w(ETIQUETA, "aviso sem plugin vivo: ${aviso}")
            return
        }
        plugin.avisar(aviso)
    }

    private fun desligar() {
        desligarATela()
        soltar()
        ligado = false
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
            stopForeground(STOP_FOREGROUND_REMOVE)
        } else {
            @Suppress("DEPRECATION")
            stopForeground(true)
        }
        stopSelf()
    }

    // ---------------------------------------------------------------- a notificação

    private fun mostrar(titulo: String, texto: String, mudo: Boolean) {
        this.titulo = titulo
        this.texto = texto
        this.mudo = mudo
        val gerente = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            // Importância baixa: fica na gaveta e na barra, sem som e sem
            // saltar por cima do jogo.
            val canal = NotificationChannel(CANAL, "Chamada de voz", NotificationManager.IMPORTANCE_LOW)
            canal.description = "O aviso fixo enquanto você está numa chamada do SEELE."
            canal.setShowBadge(false)
            gerente.createNotificationChannel(canal)
        }

        val abrir = packageManager.getLaunchIntentForPackage(packageName)?.apply {
            flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_REORDER_TO_FRONT
        }
        val aoTocar = abrir?.let {
            PendingIntent.getActivity(this, 0, it, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        }

        // Com a tela no ar, a notificação diz isso antes do servidor, e ganha o
        // botão de parar: quem está no jogo para por aqui, sem voltar ao app.
        val textoAgora = if (comTela) listOf("Mostrando a sua tela", texto).filter { it.isNotEmpty() }.joinToString(" · ") else texto
        val construtor = NotificationCompat.Builder(this, CANAL)
            .setSmallIcon(R.drawable.ic_seele_chamada)
            .setContentTitle(titulo)
            .setContentText(textoAgora)
            .setOngoing(true)
            .setSilent(true)
            .setShowWhen(true)
            .setUsesChronometer(true)
            .setCategory(NotificationCompat.CATEGORY_CALL)
            .setPriority(NotificationCompat.PRIORITY_LOW)
            .setVisibility(NotificationCompat.VISIBILITY_PUBLIC)
            .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
            .setContentIntent(aoTocar)
            .addAction(0, if (mudo) "Ligar microfone" else "Desligar microfone", acao(MUDO, 1))
            .addAction(0, "Sair da chamada", acao(SAIR, 2))
        if (comTela) construtor.addAction(0, "Parar a tela", acao(TELA_PARAR, 3))
        val notificacao = construtor.build()

        ultimaNotificacao = notificacao
        iniciarEmPrimeiroPlano(notificacao)
    }

    private fun acao(qual: String, codigo: Int): PendingIntent {
        val intent = Intent(this, ChamadaService::class.java).setAction(qual)
        return PendingIntent.getService(this, codigo, intent, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
    }

    /**
     * O tipo `microphone` só vale com a permissão dada: pedido sem ela, o
     * Android 14 recusa o serviço inteiro. Sem microfone a pessoa ainda ouve,
     * então o serviço sobe como `mediaPlayback` sozinho.
     */
    private fun iniciarEmPrimeiroPlano(notificacao: Notification) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            val comMicrofone = ContextCompat.checkSelfPermission(this, android.Manifest.permission.RECORD_AUDIO) ==
                PackageManager.PERMISSION_GRANTED
            var tipo = ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK
            if (comMicrofone) tipo = tipo or ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE
            if (comTela) tipo = tipo or ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION
            startForeground(ID_DA_NOTIFICACAO, notificacao, tipo)
        } else {
            startForeground(ID_DA_NOTIFICACAO, notificacao)
        }
    }

    // ---------------------------------------------------------------- a tela

    /**
     * Liga a captura com o consentimento que a atividade recebeu. Só dentro de
     * uma chamada: a tela é mostrada a uma sala de voz, e sem o serviço de pé
     * não há notificação a que o tipo `mediaProjection` se prenda.
     */
    private fun ligarATela(intent: Intent) {
        val notificacao = ultimaNotificacao
        val dados: Intent? = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            intent.getParcelableExtra(DADOS, Intent::class.java)
        } else {
            @Suppress("DEPRECATION")
            intent.getParcelableExtra(DADOS)
        }
        if (!ligado || notificacao == null || dados == null || Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) {
            NativoDaTela.parou("sem-chamada")
            return
        }
        comTela = true
        try {
            // A notificação refeita já sobe com o tipo `mediaProjection`.
            mostrar(titulo, texto, mudo)
            val gerente = getSystemService(Context.MEDIA_PROJECTION_SERVICE) as MediaProjectionManager
            val projecao = gerente.getMediaProjection(intent.getIntExtra(CODIGO, 0), dados)
                ?: throw IllegalStateException("o consentimento não valeu")
            TelaDoCelular(
                this, projecao,
                Codificacao(
                    intent.getIntExtra(LARGURA, 1280), intent.getIntExtra(ALTURA, 720),
                    intent.getIntExtra(QUADROS, 30), intent.getIntExtra(BITS, 2_500_000)
                )
            ).ligar()
        } catch (erro: Exception) {
            Log.e(ETIQUETA, "a tela não ligou", erro)
            comTela = false
            mostrar(titulo, texto, mudo)
            NativoDaTela.parou("falhou")
        }
    }

    private fun desligarATela() {
        TelaDoCelular.atual?.desligar()
        if (comTela) {
            comTela = false
            if (ligado) mostrar(titulo, texto, mudo)
        }
    }

    /**
     * «Parar a tela», na notificação: a captura para aqui, e o Rust fica
     * sabendo pelo mesmo `parou` de quando o sistema a tira (a transmissão
     * para, e a interface volta ao estado de antes pelo retrato).
     */
    private fun pararATelaPelaNotificacao() {
        val tinha = comTela || TelaDoCelular.atual != null
        desligarATela()
        if (tinha) NativoDaTela.parou("notificacao")
    }

    // ------------------------------------------------- o que segura a chamada viva

    private fun segurar() {
        pedirOFoco()
        vigiarACaptura()
        val energia = getSystemService(Context.POWER_SERVICE) as PowerManager
        acordado = energia.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "seele:chamada").apply {
            setReferenceCounted(false)
            acquire()
        }
        val gerenteWifi = applicationContext.getSystemService(Context.WIFI_SERVICE) as WifiManager
        val modo = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            WifiManager.WIFI_MODE_FULL_LOW_LATENCY
        } else {
            @Suppress("DEPRECATION")
            WifiManager.WIFI_MODE_FULL_HIGH_PERF
        }
        wifi = gerenteWifi.createWifiLock(modo, "seele:chamada").apply {
            setReferenceCounted(false)
            acquire()
        }
    }

    private fun soltar() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            foco?.let { audio.abandonAudioFocusRequest(it) }
        }
        foco = null
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            vigiaDaCaptura?.let { audio.unregisterAudioRecordingCallback(it) }
        }
        vigiaDaCaptura = null
        acordado?.takeIf { it.isHeld }?.release()
        acordado = null
        wifi?.takeIf { it.isHeld }?.release()
        wifi = null
    }

    /**
     * Pede o foco como chamada de voz que pode abaixar os outros. O ouvinte
     * **não larga nada** em perda nenhuma: o jogo que pede o foco depois não
     * cala a chamada. Quando a perda é do tipo «pode abaixar», o próprio
     * Android abaixa a voz dos outros (o `setWillPauseWhenDucked(false)`).
     */
    private fun pedirOFoco() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
        val atributos = AudioAttributes.Builder()
            .setUsage(AudioAttributes.USAGE_VOICE_COMMUNICATION)
            .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH)
            .build()
        val pedido = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT_MAY_DUCK)
            .setAudioAttributes(atributos)
            .setWillPauseWhenDucked(false)
            .setAcceptsDelayedFocusGain(true)
            .setOnAudioFocusChangeListener { mudanca ->
                Log.i(ETIQUETA, "foco de áudio mudou: $mudanca (a chamada segue)")
            }
            .build()
        foco = pedido
        val resultado = audio.requestAudioFocus(pedido)
        Log.i(ETIQUETA, "foco de áudio pedido: $resultado")
    }

    /**
     * Android 10+: o sistema conta a este app quando a captura dele é
     * silenciada — a ligação que chega, ou outro app com prioridade no
     * microfone. O AAudio segue entregando quadros (zerados) e volta sozinho;
     * o que falta é a pessoa saber, e é isso que o aviso leva.
     */
    private fun vigiarACaptura() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) return
        val vigia = object : AudioManager.AudioRecordingCallback() {
            override fun onRecordingConfigChanged(configs: MutableList<AudioRecordingConfiguration>) {
                val silenciado = configs.any { it.isClientSilenced }
                if (silenciado == cortado) return
                cortado = silenciado
                val motivo = when (audio.mode) {
                    AudioManager.MODE_IN_CALL, AudioManager.MODE_RINGTONE -> "ligacao"
                    AudioManager.MODE_IN_COMMUNICATION -> "outro-app"
                    else -> if (silenciado) "outro-app" else "desconhecido"
                }
                avisar(
                    JSObject()
                        .put("tipo", "microfone")
                        .put("estado", if (silenciado) "cortado" else "devolvido")
                        .put("motivo", motivo)
                )
            }
        }
        audio.registerAudioRecordingCallback(vigia, null)
        vigiaDaCaptura = vigia
    }
}
