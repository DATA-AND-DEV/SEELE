//! **A senha de um servidor, lembrada neste aparelho.**
//!
//! Um servidor com senha e sem a aprovação do dono não reconhece quem já
//! entrou: cobra a senha a cada abertura do app, e o app não a guardava. Aqui
//! ela fica no cofre do sistema (o Chaveiro do Mac, o Gerenciador de
//! Credenciais do Windows), nunca num arquivo do SEELE nem no registro. No
//! Linux ainda não há cofre aqui. Emenda ao ADR 0021.
//!
//! - **É do servidor, pela chave dele**, e não pelo endereço: só volta a sair
//!   para quem prova ser ele (`seele_ffi::segredo_guardado_pode_ir`).
//! - **E desta pessoa**: duas identidades na mesma máquina não a dividem.
//! - **Sem cofre, nada é guardado**, e a senha é pedida como sempre.
//! - **Some** quando o servidor não a aceita mais, quando a pessoa tira o
//!   servidor da lista e quando ela entra sem a caixa marcada.
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use keyring_core::{CredentialStore, Entry};
use zeroize::Zeroizing;

/// Com que nome a senha aparece no cofre do sistema.
const SERVICO: &str = "SEELE: senha de servidor";

/// O cofre pode pedir para ser aberto, e a pergunta pode ficar sem resposta. A
/// entrada não espera mais que isto por ele: segue sem a senha guardada.
const PACIENCIA: Duration = Duration::from_secs(8);

/// O cofre desta máquina. `None` sem um, e nas cascas do celular.
fn do_sistema() -> Option<Arc<CredentialStore>> {
    static LOJA: OnceLock<Option<Arc<CredentialStore>>> = OnceLock::new();
    LOJA.get_or_init(|| {
        abrir()
            .inspect_err(|erro| tracing::info!(%erro, "esta máquina não tem cofre de senhas"))
            .ok()
    })
    .clone()
}

/// Nos testes o cofre é de mentira, e o mesmo a bateria inteira: um `connect`
/// de teste nunca abre o Chaveiro de quem a roda.
#[cfg(test)]
fn abrir() -> keyring_core::Result<Arc<CredentialStore>> {
    Ok(keyring_core::mock::Store::new()?)
}

#[cfg(all(target_os = "macos", not(test)))]
fn abrir() -> keyring_core::Result<Arc<CredentialStore>> {
    Ok(apple_native_keyring_store::keychain::Store::new()?)
}

#[cfg(all(windows, not(test)))]
fn abrir() -> keyring_core::Result<Arc<CredentialStore>> {
    Ok(windows_native_keyring_store::Store::new()?)
}

#[cfg(not(any(target_os = "macos", windows, test)))]
fn abrir() -> keyring_core::Result<Arc<CredentialStore>> {
    Err(keyring_core::Error::NoDefaultStore)
}

/// De quem é a senha: a chave do servidor e a pessoa desta máquina.
fn dono(home: &str, servidor: &str) -> Option<String> {
    let pessoa = seele_ffi::impressao_desta_maquina(home).ok()?;
    Some(format!("{}/{pessoa}", servidor.to_ascii_lowercase()))
}

fn entrada(loja: &Arc<CredentialStore>, home: &str, servidor: &str) -> Option<Entry> {
    let dono = dono(home, servidor)?;
    // No Windows o padrão acompanha a conta de rede para outros computadores, e
    // a caixa promete «neste aparelho».
    #[cfg(all(windows, not(test)))]
    let entrada = {
        let so_aqui = std::collections::HashMap::from([("persistence", "Local")]);
        Entry::new_in_store_with_modifiers(loja, SERVICO, &dono, &so_aqui)
    };
    #[cfg(any(not(windows), test))]
    let entrada = Entry::new_in_store(loja, SERVICO, &dono);
    entrada.ok()
}

fn ler_em(loja: &Arc<CredentialStore>, home: &str, servidor: &str) -> Option<Zeroizing<String>> {
    match entrada(loja, home, servidor)?.get_password() {
        Ok(senha) => Some(Zeroizing::new(senha)),
        Err(keyring_core::Error::NoEntry) => None,
        // O erro diz o que o cofre respondeu, e nunca a senha.
        Err(erro) => {
            tracing::warn!(%erro, "o cofre do sistema não devolveu a senha do servidor");
            None
        }
    }
}

fn guardar_em(loja: &Arc<CredentialStore>, home: &str, servidor: &str, senha: &str) -> bool {
    entrada(loja, home, servidor).is_some_and(|entrada| {
        entrada
            .set_password(senha)
            .inspect_err(
                |erro| tracing::warn!(%erro, "o cofre do sistema não guardou a senha do servidor"),
            )
            .is_ok()
    })
}

/// Se há uma senha guardada, sem ler o segredo: abrir um menu não pode fazer o
/// Chaveiro perguntar nada, e no Mac até o «existe?» da biblioteca o leria.
#[cfg(all(target_os = "macos", not(test)))]
fn ha_em(loja: &Arc<CredentialStore>, home: &str, servidor: &str) -> bool {
    dono(home, servidor).is_some_and(|dono| {
        let pergunta =
            std::collections::HashMap::from([("service", SERVICO), ("user", dono.as_str())]);
        loja.search(&pergunta)
            .is_ok_and(|achadas| !achadas.is_empty())
    })
}

#[cfg(any(not(target_os = "macos"), test))]
fn ha_em(loja: &Arc<CredentialStore>, home: &str, servidor: &str) -> bool {
    entrada(loja, home, servidor).is_some_and(|entrada| entrada.get_credential().is_ok())
}

/// `true` quando o cofre confirma que ela não está mais lá.
fn esquecer_em(loja: &Arc<CredentialStore>, home: &str, servidor: &str) -> bool {
    match entrada(loja, home, servidor).map(|entrada| entrada.delete_credential()) {
        Some(Ok(()) | Err(keyring_core::Error::NoEntry)) => true,
        Some(Err(erro)) => {
            tracing::warn!(%erro, "o cofre do sistema não apagou a senha do servidor");
            false
        }
        None => false,
    }
}

/// Apaga todas as desta pessoa, pelo que o cofre tem com o nome do SEELE, e não
/// por uma lista nossa: uma lista ilegível deixaria senhas para trás.
fn esquecer_as_desta_pessoa_em(loja: &Arc<CredentialStore>, home: &str) -> bool {
    let Ok(pessoa) = seele_ffi::impressao_desta_maquina(home) else {
        return false;
    };
    #[cfg(all(windows, not(test)))]
    let pergunta = std::collections::HashMap::from([("pattern", SERVICO)]);
    #[cfg(any(not(windows), test))]
    let pergunta = std::collections::HashMap::from([("service", SERVICO)]);
    let achadas = match loja.search(&pergunta) {
        Ok(achadas) => achadas,
        Err(erro) => {
            tracing::warn!(%erro, "o cofre do sistema não disse que senhas guarda");
            return false;
        }
    };
    let desta = format!("/{pessoa}");
    let mut todas = true;
    for achada in achadas {
        let minha = achada
            .get_specifiers()
            .is_some_and(|(servico, dono)| servico == SERVICO && dono.ends_with(&desta));
        if minha {
            match achada.delete_credential() {
                Ok(()) | Err(keyring_core::Error::NoEntry) => {}
                Err(erro) => {
                    tracing::warn!(%erro, "o cofre do sistema não apagou uma senha de servidor");
                    todas = false;
                }
            }
        }
    }
    todas
}

/// Os servidores tirados da lista cuja senha o cofre não confirmou apagar: a
/// chave de cada um, uma por linha, e nunca a senha. A abertura seguinte tenta
/// de novo ([`terminar_de_esquecer`]).
fn a_apagar(home: &str) -> std::path::PathBuf {
    std::path::Path::new(home).join("senhas-a-apagar")
}

fn ler_a_apagar(home: &str) -> Vec<String> {
    let texto = std::fs::read_to_string(a_apagar(home)).unwrap_or_default();
    texto.lines().map(str::to_owned).collect()
}

/// Regrava a lista; vazia, o arquivo some.
fn gravar_a_apagar(home: &str, chaves: &[String]) {
    let caminho = a_apagar(home);
    let gravou = if chaves.is_empty() {
        match std::fs::remove_file(&caminho) {
            Err(erro) if erro.kind() != std::io::ErrorKind::NotFound => Err(erro),
            _ => Ok(()),
        }
    } else {
        std::fs::write(&caminho, chaves.join("\n"))
    };
    if let Err(erro) = gravou {
        tracing::warn!(%erro, "a lista de senhas por apagar não foi gravada");
    }
}

fn esquecer_com_o_servidor_em(loja: &Arc<CredentialStore>, home: &str, servidor: &str) {
    let servidor = servidor.to_ascii_lowercase();
    // Anotada antes: o cofre pode ficar esperando a pessoa, e o app fechar.
    let mut chaves = ler_a_apagar(home);
    if !chaves.contains(&servidor) {
        chaves.push(servidor.clone());
        gravar_a_apagar(home, &chaves);
    }
    if esquecer_em(loja, home, &servidor) {
        chaves.retain(|chave| *chave != servidor);
        gravar_a_apagar(home, &chaves);
    }
}

/// Uma conversa com o cofre, fora da linha da janela e com prazo.
async fn com_o_cofre<T: Send + 'static>(
    fazer: impl FnOnce(&Arc<CredentialStore>) -> T + Send + 'static,
) -> Option<T> {
    let tarefa =
        tauri::async_runtime::spawn_blocking(move || do_sistema().map(|loja| fazer(&loja)));
    tokio::time::timeout(PACIENCIA, tarefa)
        .await
        .inspect_err(|_| tracing::warn!("o cofre do sistema não respondeu a tempo"))
        .ok()?
        .ok()?
}

/// A senha guardada do servidor da chave `servidor`.
pub(crate) async fn ler(home: &str, servidor: &str) -> Option<Zeroizing<String>> {
    let (home, servidor) = (home.to_owned(), servidor.to_owned());
    com_o_cofre(move |loja| ler_em(loja, &home, &servidor))
        .await
        .flatten()
}

/// Depois de entrar com uma senha digitada: guarda, ou esquece a que havia.
pub(crate) async fn assentar(home: &str, servidor: &str, senha: Zeroizing<String>, lembrar: bool) {
    let (home, servidor) = (home.to_owned(), servidor.to_owned());
    com_o_cofre(move |loja| {
        if lembrar {
            // Voltou a este servidor e quis guardar: não há mais o que apagar.
            let mut chaves = ler_a_apagar(&home);
            if chaves.iter().any(|c| c.eq_ignore_ascii_case(&servidor)) {
                chaves.retain(|c| !c.eq_ignore_ascii_case(&servidor));
                gravar_a_apagar(&home, &chaves);
            }
            guardar_em(loja, &home, &servidor, &senha);
        } else {
            esquecer_em(loja, &home, &servidor);
        }
    })
    .await;
}

/// Se há uma senha guardada deste servidor.
pub(crate) async fn ha(home: &str, servidor: &str) -> bool {
    let (home, servidor) = (home.to_owned(), servidor.to_owned());
    com_o_cofre(move |loja| ha_em(loja, &home, &servidor))
        .await
        .unwrap_or(false)
}

/// A senha guardada deste servidor não serve mais, ou a pessoa não a quer aqui.
/// `false` quando o cofre não confirmou.
pub(crate) async fn esquecer(home: &str, servidor: &str) -> bool {
    let (home, servidor) = (home.to_owned(), servidor.to_owned());
    com_o_cofre(move |loja| esquecer_em(loja, &home, &servidor))
        .await
        .unwrap_or(false)
}

/// Como [`esquecer`], de um servidor tirado da lista: ele já não está à vista
/// para a pessoa tentar de novo, e então quem tenta é a abertura seguinte.
pub(crate) async fn esquecer_com_o_servidor(home: &str, servidor: &str) {
    let (home, servidor) = (home.to_owned(), servidor.to_owned());
    com_o_cofre(move |loja| esquecer_com_o_servidor_em(loja, &home, &servidor)).await;
}

/// Tenta de novo o que ficou por apagar, uma vez por abertura do app.
pub(crate) async fn terminar_de_esquecer(home: String) {
    // Sem nada pendente, o cofre nem é aberto.
    if ler_a_apagar(&home).is_empty() {
        return;
    }
    com_o_cofre(move |loja| {
        for servidor in ler_a_apagar(&home) {
            esquecer_com_o_servidor_em(loja, &home, &servidor);
        }
    })
    .await;
}

/// Todas as desta pessoa, quando ela sai da conta ou deixa de ser a deste PC.
/// `false` quando o cofre não confirmou; sem cofre, não havia o que apagar.
pub(crate) async fn esquecer_as_desta_pessoa(home: &str) -> bool {
    if !lembra_senhas().await {
        return true;
    }
    let home = home.to_owned();
    com_o_cofre(move |loja| esquecer_as_desta_pessoa_em(loja, &home))
        .await
        .unwrap_or(false)
}

/// Se há onde guardar: sem cofre, o diálogo da senha não oferece lembrar.
#[tauri::command]
pub(crate) async fn lembra_senhas() -> bool {
    com_o_cofre(|_| ()).await.is_some()
}

#[cfg(test)]
mod testes {
    use super::*;

    fn loja() -> Arc<CredentialStore> {
        keyring_core::mock::Store::new().expect("cofre de teste")
    }

    #[test]
    fn a_que_o_cofre_nao_apagou_sai_na_abertura_seguinte() {
        let loja = loja();
        let pasta = tempfile::tempdir().unwrap();
        let casa = pasta.path().to_str().unwrap();
        std::fs::write(pasta.path().join("identity.key"), [3_u8; 32]).unwrap();
        let servidor = "ef".repeat(32);
        assert!(guardar_em(&loja, casa, &servidor, "a que fica"));

        // O cofre falha uma vez, ao apagar.
        let presa = entrada(&loja, casa, &servidor).unwrap();
        presa
            .as_any()
            .downcast_ref::<keyring_core::mock::Cred>()
            .expect("credencial de mentira")
            .set_error(keyring_core::Error::Invalid(
                "cofre".into(),
                "fechado".into(),
            ));
        esquecer_com_o_servidor_em(&loja, casa, &servidor);
        assert!(ha_em(&loja, casa, &servidor), "o ensaio não falhou");
        assert_eq!(ler_a_apagar(casa), std::slice::from_ref(&servidor));
        let texto = std::fs::read_to_string(a_apagar(casa)).unwrap();
        assert!(!texto.contains("a que fica"), "a senha foi ao arquivo");

        // A abertura seguinte apaga, e o arquivo some.
        esquecer_com_o_servidor_em(&loja, casa, &servidor);
        assert!(!ha_em(&loja, casa, &servidor));
        assert!(!a_apagar(casa).exists());
    }

    #[test]
    fn a_senha_e_do_servidor_e_desta_pessoa_e_se_esquece() {
        let loja = loja();
        let (uma, outra) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (ana, bia) = (uma.path().to_str().unwrap(), outra.path().to_str().unwrap());
        for casa in [ana, bia] {
            std::fs::create_dir_all(casa).unwrap();
        }
        std::fs::write(uma.path().join("identity.key"), [1_u8; 32]).unwrap();
        std::fs::write(outra.path().join("identity.key"), [2_u8; 32]).unwrap();
        let (casa_a, casa_b) = ("AB".repeat(32), "cd".repeat(32));

        assert!(ler_em(&loja, ana, &casa_a).is_none());
        assert!(guardar_em(&loja, ana, &casa_a, "a primeira"));
        // Volta no mesmo servidor, escreva-se a chave como for.
        let lida = ler_em(&loja, ana, &casa_a.to_lowercase());
        assert_eq!(lida.as_deref().map(String::as_str), Some("a primeira"));
        assert!(
            ler_em(&loja, ana, &casa_b).is_none(),
            "foi a outro servidor"
        );
        assert!(ler_em(&loja, bia, &casa_a).is_none(), "foi a outra pessoa");
        // A senha trocada vale no lugar da antiga.
        assert!(guardar_em(&loja, ana, &casa_a, "a segunda"));
        let lida = ler_em(&loja, ana, &casa_a);
        assert_eq!(lida.as_deref().map(String::as_str), Some("a segunda"));
        assert!(ha_em(&loja, ana, &casa_a) && !ha_em(&loja, bia, &casa_a));
        assert!(esquecer_em(&loja, ana, &casa_a));
        assert!(ler_em(&loja, ana, &casa_a).is_none() && !ha_em(&loja, ana, &casa_a));
        // Esquecer o que não há não é erro.
        assert!(esquecer_em(&loja, ana, &casa_a));

        // Quem sai da conta leva as suas, de todos os servidores, e só elas.
        for (quem, casa) in [(ana, &casa_a), (ana, &casa_b), (bia, &casa_a)] {
            assert!(guardar_em(&loja, quem, casa, "uma"));
        }
        assert!(esquecer_as_desta_pessoa_em(&loja, ana));
        assert!(!ha_em(&loja, ana, &casa_a) && !ha_em(&loja, ana, &casa_b));
        assert!(ha_em(&loja, bia, &casa_a), "levou a de outra pessoa");
    }
}
