// SEELE — a ponte iOS do plugin `seele-celular`: a sessão de áudio da chamada.
//
// A voz é do Rust (o `cpal` abre o RemoteIO do CoreAudio) e não depende da
// página. O que o iOS exige para ela continuar com o app no fundo, e com o
// jogo tocando junto, mora aqui:
//
// - a categoria `playAndRecord` no modo `voiceChat`, com `mixWithOthers`: o
//   som do jogo continua junto, em vez de a chamada calá-lo (e de o jogo calar
//   a chamada); `defaultToSpeaker` para o alto-falante e não o fone de ouvido
//   do aparelho; Bluetooth em HFP e A2DP;
// - a categoria entra **na carga do plugin**, antes de o Rust abrir qualquer
//   aparelho: o RemoteIO aberto na categoria padrão (`soloAmbient`) não grava;
// - o modo de fundo `audio` (no `Info.ios.plist` do casco) é o que deixa o
//   processo vivo enquanto a sessão está ativa e o áudio corre;
// - a interrupção (ligação, Siri, alarme) e a volta dela: o aviso vai ao Rust,
//   que reabre os aparelhos quando ela acaba, e à interface.
//
// O que só a conta paga liga (CallKit para a chamada aparecer como ligação do
// sistema, PushKit para tocar com o app fechado) está descrito em
// `apps/seele-app/celular/LEIA-ME.md`, e nada aqui depende disso.

import AVFoundation
import CallKit
import Tauri
import UIKit
import WebKit

class ArgsDaChamada: Decodable {
  let titulo: String
  let texto: String
  let mudo: Bool
}

class SeeleCelularPlugin: Plugin {
  private var naChamada = false
  private let ligacoes = CXCallObserver()

  override init() {
    super.init()
    configurarASessao()
    let centro = NotificationCenter.default
    centro.addObserver(
      self, selector: #selector(interrompida(_:)),
      name: AVAudioSession.interruptionNotification, object: nil)
    centro.addObserver(
      self, selector: #selector(servicosReiniciados(_:)),
      name: AVAudioSession.mediaServicesWereResetNotification, object: nil)
    centro.addObserver(
      self, selector: #selector(foiProFundo(_:)),
      name: UIApplication.didEnterBackgroundNotification, object: nil)
    centro.addObserver(
      self, selector: #selector(voltouPraFrente(_:)),
      name: UIApplication.willEnterForegroundNotification, object: nil)
  }

  /// A categoria da chamada. Sem ativar: ativar é entrar na chamada.
  private func configurarASessao() {
    let sessao = AVAudioSession.sharedInstance()
    let opcoes: AVAudioSession.CategoryOptions = [
      .mixWithOthers, .defaultToSpeaker, .allowBluetoothHFP, .allowBluetoothA2DP,
    ]
    do {
      try sessao.setCategory(.playAndRecord, mode: .voiceChat, options: opcoes)
    } catch {
      NSLog("SEELE: a categoria da sessão de áudio não entrou: \(error)")
    }
  }

  private func avisar(_ aviso: JSObject) {
    trigger("aviso", data: aviso)
  }

  @objc public func entrarNaChamada(_ invoke: Invoke) throws {
    _ = try invoke.parseArgs(ArgsDaChamada.self)
    if !naChamada {
      configurarASessao()
      do {
        try AVAudioSession.sharedInstance().setActive(true)
        naChamada = true
      } catch {
        invoke.reject("a sessão de áudio não ativou: \(error.localizedDescription)")
        return
      }
    }
    invoke.resolve()
  }

  @objc public func sairDaChamada(_ invoke: Invoke) throws {
    if naChamada {
      naChamada = false
      // Devolve o som aos outros apps (o jogo volta ao volume dele). Falha se
      // o Rust ainda tiver o RemoteIO aberto: aí fica ativa até ele fechar.
      do {
        try AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
      } catch {
        NSLog("SEELE: a sessão de áudio não desativou: \(error)")
      }
    }
    invoke.resolve()
  }

  @objc public func abrirAjustes(_ invoke: Invoke) throws {
    DispatchQueue.main.async {
      if let endereco = URL(string: UIApplication.openSettingsURLString) {
        UIApplication.shared.open(endereco)
      }
    }
    invoke.resolve()
  }

  /// As margens seguras da janela, em pontos (o pixel do CSS). No iOS o
  /// WKWebView já as dá ao `env(safe-area-inset-*)`; a interface usa o maior
  /// dos dois, então isto só cobre o caso de o `env()` vir zerado.
  @objc public func margens(_ invoke: Invoke) throws {
    DispatchQueue.main.async {
      let janela = UIApplication.shared.connectedScenes
        .compactMap { ($0 as? UIWindowScene)?.windows.first { $0.isKeyWindow } }
        .first
      let margens = janela?.safeAreaInsets ?? .zero
      invoke.resolve([
        "topo": margens.top, "pe": margens.bottom, "esq": margens.left, "dir": margens.right,
      ])
    }
  }

  private func estadoDoMicrofone() -> String {
    if #available(iOS 17.0, *) {
      switch AVAudioApplication.shared.recordPermission {
      case .granted: return "granted"
      case .denied: return "denied"
      default: return "prompt"
      }
    }
    switch AVAudioSession.sharedInstance().recordPermission {
    case .granted: return "granted"
    case .denied: return "denied"
    default: return "prompt"
    }
  }

  /// Só o microfone: no iOS a chamada não precisa de notificação (o
  /// indicador do sistema já mostra), e o Rust lê a ausência como «concedida».
  @objc override public func checkPermissions(_ invoke: Invoke) {
    invoke.resolve(["microfone": estadoDoMicrofone()])
  }

  @objc override public func requestPermissions(_ invoke: Invoke) {
    let responder: (Bool) -> Void = { _ in
      invoke.resolve(["microfone": self.estadoDoMicrofone()])
    }
    if #available(iOS 17.0, *) {
      AVAudioApplication.requestRecordPermission(completionHandler: responder)
    } else {
      AVAudioSession.sharedInstance().requestRecordPermission(responder)
    }
  }

  // ------------------------------------------------------------ a interrupção

  private func motivoAgora() -> String {
    if ligacoes.calls.contains(where: { !$0.hasEnded }) {
      return "ligacao"
    }
    return "outro-app"
  }

  @objc private func interrompida(_ aviso: Notification) {
    guard naChamada,
      let info = aviso.userInfo,
      let valor = info[AVAudioSessionInterruptionTypeKey] as? UInt,
      let tipo = AVAudioSession.InterruptionType(rawValue: valor)
    else { return }
    switch tipo {
    case .began:
      var motivo = motivoAgora()
      if #available(iOS 14.5, *),
        let razao = info[AVAudioSessionInterruptionReasonKey] as? UInt,
        razao == AVAudioSession.InterruptionReason.builtInMicMuted.rawValue
      {
        motivo = "sistema"
      }
      avisar(["tipo": "microfone", "estado": "cortado", "motivo": motivo])
    case .ended:
      // Volta sempre: numa chamada de voz não há o que esperar da opção
      // `shouldResume`, que existe para música que o sistema não quer de volta.
      do {
        try AVAudioSession.sharedInstance().setActive(true)
      } catch {
        NSLog("SEELE: a sessão de áudio não voltou depois da interrupção: \(error)")
      }
      avisar(["tipo": "microfone", "estado": "devolvido", "motivo": motivoAgora()])
    @unknown default:
      break
    }
  }

  /// O servidor de mídia do iOS caiu e voltou: a sessão volta ao estado de
  /// fábrica, e a categoria precisa entrar de novo.
  @objc private func servicosReiniciados(_ aviso: Notification) {
    configurarASessao()
    if naChamada {
      try? AVAudioSession.sharedInstance().setActive(true)
      avisar(["tipo": "microfone", "estado": "devolvido", "motivo": "sistema"])
    }
  }

  @objc private func foiProFundo(_ aviso: Notification) {
    avisar(["tipo": "vista", "estado": "fundo"])
  }

  @objc private func voltouPraFrente(_ aviso: Notification) {
    avisar(["tipo": "vista", "estado": "frente"])
  }
}

@_cdecl("init_plugin_seele_celular")
func initPlugin() -> Plugin {
  return SeeleCelularPlugin()
}
