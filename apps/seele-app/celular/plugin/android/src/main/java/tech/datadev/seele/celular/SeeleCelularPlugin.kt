// SEELE — a ponte Android do plugin `seele-celular`.
//
// Quem chama é o Rust do app (`src/celular.rs`), nunca a página. Os métodos
// ligam e desligam o serviço da chamada (`ChamadaService`), respondem pelas
// permissões e levam ao Rust, por um canal só («aviso»), o que o sistema diz:
// um botão da notificação, o microfone cortado ou devolvido, o app no fundo ou
// na frente.

package tech.datadev.seele.celular

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.core.content.ContextCompat
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.Permission
import app.tauri.annotation.PermissionCallback
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

@InvokeArg
class ArgsDaChamada {
    var titulo: String = ""
    var texto: String = ""
    var mudo: Boolean = false
}

@InvokeArg
class ArgsDasPermissoes {
    var permissions: List<String>? = null
}

@TauriPlugin(
    permissions = [
        Permission(strings = [Manifest.permission.RECORD_AUDIO], alias = "microfone"),
        Permission(strings = [Manifest.permission.POST_NOTIFICATIONS], alias = "notificacoes"),
    ]
)
class SeeleCelularPlugin(private val activity: Activity) : Plugin(activity) {
    companion object {
        /** O plugin vivo, para o serviço avisar o Rust. Um app, um plugin. */
        @Volatile
        var atual: SeeleCelularPlugin? = null

        /** O aviso fixo só é permissão de tempo de uso a partir do Android 13. */
        private val NOTIFICACAO_E_PERMISSAO = Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU
    }

    init {
        atual = this
        // O Rust do app precisa da máquina Java e do `Context` (o `cpal` para
        // abrir o som, o verificador de certificados do `reqwest`), e o Tauri
        // não os entrega: `src/jni_inicio.rs`. Aqui, antes de o Rust pedir
        // qualquer coisa ao plugin.
        try {
            iniciarNativo(activity.applicationContext)
        } catch (erro: UnsatisfiedLinkError) {
            android.util.Log.e("SeeleCelular", "o Rust não exportou iniciarNativo", erro)
        }
    }

    private external fun iniciarNativo(contexto: android.content.Context)

    /** Manda ao Rust um aviso do sistema. */
    fun avisar(aviso: JSObject) {
        trigger("aviso", aviso)
    }

    @Command
    fun entrarNaChamada(invoke: Invoke) {
        val args = invoke.parseArgs(ArgsDaChamada::class.java)
        val intent = Intent(activity, ChamadaService::class.java).apply {
            action = ChamadaService.LIGAR
            putExtra(ChamadaService.TITULO, args.titulo)
            putExtra(ChamadaService.TEXTO, args.texto)
            putExtra(ChamadaService.MUDO_EXTRA, args.mudo)
        }
        try {
            ContextCompat.startForegroundService(activity, intent)
            invoke.resolve()
        } catch (erro: Exception) {
            // Android 12+: um serviço em primeiro plano só nasce com o app na
            // frente. A entrada na sala é um toque, então isso não deveria
            // acontecer; se acontecer, o Rust registra e a voz segue enquanto
            // o app estiver na frente.
            invoke.reject("o serviço da chamada não subiu: ${erro.message}")
        }
    }

    @Command
    fun sairDaChamada(invoke: Invoke) {
        val intent = Intent(activity, ChamadaService::class.java).apply {
            action = ChamadaService.DESLIGAR
        }
        if (ChamadaService.ligado) {
            activity.startService(intent)
        }
        invoke.resolve()
    }

    @Command
    fun abrirAjustes(invoke: Invoke) {
        val intent = Intent(
            Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
            Uri.fromParts("package", activity.packageName, null)
        ).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        activity.startActivity(intent)
        invoke.resolve()
    }

    /**
     * O estado por apelido, com uma correção: antes do Android 13 o aviso fixo
     * não é permissão de tempo de uso, e o sistema responderia «negada» para
     * algo que ninguém pode pedir.
     */
    @Command
    @PermissionCallback
    override fun checkPermissions(invoke: Invoke) {
        invoke.resolve(estados())
    }

    @Command
    override fun requestPermissions(invoke: Invoke) {
        val args = invoke.parseArgs(ArgsDasPermissoes::class.java)
        val pedidas = (args.permissions ?: listOf("microfone", "notificacoes"))
            .filter { it == "microfone" || (it == "notificacoes" && NOTIFICACAO_E_PERMISSAO) }
        if (pedidas.isEmpty()) {
            invoke.resolve(estados())
            return
        }
        requestPermissionForAliases(pedidas.toTypedArray(), invoke, "checkPermissions")
    }

    private fun estados(): JSObject {
        val resposta = JSObject()
        for ((apelido, estado) in getPermissionStates()) {
            resposta.put(apelido, estado.toString())
        }
        if (!NOTIFICACAO_E_PERMISSAO) {
            resposta.put("notificacoes", "granted")
        }
        return resposta
    }

    override fun onResume() {
        avisar(JSObject().put("tipo", "vista").put("estado", "frente"))
    }

    override fun onStop() {
        avisar(JSObject().put("tipo", "vista").put("estado", "fundo"))
    }
}
