//! **A rede deste PC é móvel ou medida?** (desenho de alcance, §3): a ponte de
//! um amigo nunca serve numa rede assim. Melhor esforço por plataforma, e **na
//! dúvida, não serve** (`None`).
//!
//! - **Windows:** o custo da conexão com a internet
//!   (`NetworkInformation.GetInternetConnectionProfile().GetConnectionCost()`),
//!   pelo PowerShell: `Unrestricted` é livre; `Fixed` e `Variable`, medida.
//! - **Linux:** a propriedade `Metered` do NetworkManager, pelo `busctl`
//!   (`1`/`3` sim, `2`/`4` não, `0` não se sabe).
//! - **macOS:** a interface da rota padrão (`route -n get default`) e o nome
//!   da porta de hardware dela (`networksetup -listallhardwareports`): Wi‑Fi,
//!   Ethernet e afins são livres; iPhone, Bluetooth e celular, medidas. **Não
//!   pega** o Wi‑Fi ligado ao ponto de acesso de um celular (o macOS só diz
//!   «cara» pela API do Network.framework, que pediria `unsafe`): o texto da
//!   opção diz isso.
//!
//! Cada leitura chama um programa do sistema com prazo curto; quem pergunta é
//! uma tarefa de fundo, de minuto em minuto, e nunca o caminho de um pedido.

#[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
use std::process::Command;
#[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
use std::time::Duration;

/// Quanto se espera cada programa do sistema.
#[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
const PRAZO: Duration = Duration::from_secs(3);

/// Mede agora. Bloqueia (chama programas do sistema): use numa tarefa de
/// bloqueio.
pub(crate) fn medir() -> Option<bool> {
    #[cfg(target_os = "windows")]
    {
        let saida = rodar(
            "powershell",
            &[
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "[void][Windows.Networking.Connectivity.NetworkInformation,Windows.Networking.\
                 Connectivity,ContentType=WindowsRuntime]; \
                 $p=[Windows.Networking.Connectivity.NetworkInformation]::\
                 GetInternetConnectionProfile(); \
                 if ($p) { $p.GetConnectionCost().NetworkCostType }",
            ],
        )?;
        custo_do_windows(&saida)
    }
    #[cfg(target_os = "linux")]
    {
        let saida = rodar(
            "busctl",
            &[
                "get-property",
                "org.freedesktop.NetworkManager",
                "/org/freedesktop/NetworkManager",
                "org.freedesktop.NetworkManager",
                "Metered",
            ],
        )?;
        medida_do_network_manager(&saida)
    }
    #[cfg(target_os = "macos")]
    {
        let rota = rodar("/sbin/route", &["-n", "get", "default"])?;
        let interface = interface_da_rota(&rota)?;
        let portas = rodar("/usr/sbin/networksetup", &["-listallhardwareports"])?;
        medida_pela_porta(&nome_da_porta(&portas, &interface)?)
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    {
        None
    }
}

/// Roda um programa com prazo, e devolve a saída se ele terminou bem.
#[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
fn rodar(programa: &str, argumentos: &[&str]) -> Option<String> {
    let mut comando = Command::new(programa);
    comando
        .args(argumentos)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt as _;
        // Sem a janela de console piscando na frente do app.
        comando.creation_flags(0x0800_0000);
    }
    let mut filho = comando.spawn().ok()?;
    let ate = std::time::Instant::now() + PRAZO;
    loop {
        match filho.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) | Err(_) => return None,
            Ok(None) if std::time::Instant::now() >= ate => {
                let _ = filho.kill();
                let _ = filho.wait();
                return None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(30)),
        }
    }
    let mut saida = String::new();
    std::io::Read::read_to_string(filho.stdout.as_mut()?, &mut saida).ok()?;
    Some(saida)
}

/// O `NetworkCostType` do Windows.
#[cfg_attr(not(any(test, target_os = "windows")), allow(dead_code))]
fn custo_do_windows(saida: &str) -> Option<bool> {
    match saida.trim() {
        "Unrestricted" => Some(false),
        "Fixed" | "Variable" => Some(true),
        _ => None,
    }
}

/// A resposta do `busctl` à propriedade `Metered` (`u 4`).
#[cfg_attr(not(any(test, target_os = "linux")), allow(dead_code))]
fn medida_do_network_manager(saida: &str) -> Option<bool> {
    match saida.trim().strip_prefix("u ")?.trim() {
        "1" | "3" => Some(true),
        "2" | "4" => Some(false),
        _ => None,
    }
}

/// A interface da rota padrão, na saída do `route -n get default`.
#[cfg_attr(not(any(test, target_os = "macos")), allow(dead_code))]
fn interface_da_rota(saida: &str) -> Option<String> {
    saida.lines().find_map(|linha| {
        linha
            .trim()
            .strip_prefix("interface:")
            .map(|resto| resto.trim().to_owned())
            .filter(|interface| !interface.is_empty())
    })
}

/// O nome da porta de hardware de uma interface, na saída do
/// `networksetup -listallhardwareports`.
#[cfg_attr(not(any(test, target_os = "macos")), allow(dead_code))]
fn nome_da_porta(saida: &str, interface: &str) -> Option<String> {
    let mut porta = None;
    for linha in saida.lines() {
        let linha = linha.trim();
        if let Some(nome) = linha.strip_prefix("Hardware Port:") {
            porta = Some(nome.trim().to_owned());
        } else if linha
            .strip_prefix("Device:")
            .is_some_and(|dispositivo| dispositivo.trim() == interface)
        {
            return porta;
        }
    }
    None
}

/// Se o nome de uma porta de hardware do macOS é de rede medida.
#[cfg_attr(not(any(test, target_os = "macos")), allow(dead_code))]
fn medida_pela_porta(nome: &str) -> Option<bool> {
    let nome = nome.to_lowercase();
    let medidas = [
        "iphone",
        "ipad",
        "bluetooth",
        "cellular",
        "celular",
        "android",
    ];
    let livres = ["wi-fi", "ethernet", "thunderbolt", "lan", "airport"];
    if medidas.iter().any(|m| nome.contains(m)) {
        Some(true)
    } else if livres.iter().any(|l| nome.contains(l)) {
        Some(false)
    } else {
        None
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_custo_do_windows() {
        assert_eq!(custo_do_windows("Unrestricted\r\n"), Some(false));
        assert_eq!(custo_do_windows("Fixed"), Some(true));
        assert_eq!(custo_do_windows("Variable"), Some(true));
        assert_eq!(custo_do_windows("Unknown"), None);
        assert_eq!(custo_do_windows(""), None);
    }

    #[test]
    fn o_metered_do_network_manager() {
        assert_eq!(medida_do_network_manager("u 1\n"), Some(true));
        assert_eq!(medida_do_network_manager("u 3"), Some(true));
        assert_eq!(medida_do_network_manager("u 2"), Some(false));
        assert_eq!(medida_do_network_manager("u 4"), Some(false));
        assert_eq!(medida_do_network_manager("u 0"), None);
        assert_eq!(medida_do_network_manager("lixo"), None);
    }

    #[test]
    fn a_porta_da_rota_padrao_no_macos() {
        let rota = "   route to: default\ndestination: default\n  gateway: 192.168.0.1\n  \
                    interface: en0\n      flags: <UP,GATEWAY,DONE,STATIC,PRCLONING>\n";
        assert_eq!(interface_da_rota(rota).as_deref(), Some("en0"));
        let portas = "\nHardware Port: Ethernet\nDevice: en1\nEthernet Address: a\n\n\
                      Hardware Port: Wi-Fi\nDevice: en0\nEthernet Address: b\n\n\
                      Hardware Port: iPhone USB\nDevice: en7\n";
        assert_eq!(nome_da_porta(portas, "en0").as_deref(), Some("Wi-Fi"));
        assert_eq!(nome_da_porta(portas, "en7").as_deref(), Some("iPhone USB"));
        assert_eq!(nome_da_porta(portas, "en9"), None);
        assert_eq!(medida_pela_porta("Wi-Fi"), Some(false));
        assert_eq!(
            medida_pela_porta("Thunderbolt Ethernet Slot 1"),
            Some(false)
        );
        assert_eq!(medida_pela_porta("iPhone USB"), Some(true));
        assert_eq!(medida_pela_porta("Bluetooth PAN"), Some(true));
        assert_eq!(medida_pela_porta("Coisa nova"), None);
    }
}
