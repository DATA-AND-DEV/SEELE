use super::a_entrada_velha_que_chega_tarde::{app, runtime, servidor, vez};
use super::sessoes::CarimboDaJanela;
use super::{
    caminho_dos_conhecidos, config_dir, connect, disconnect, senha_recusada, senhas, Entrada,
    FalhaDaEntrada, PortaConhecida, Session,
};
use seele_server::{admissao, Daemon};
use std::net::SocketAddr;
use std::time::Duration;
use tauri::test::MockRuntime;
use tauri::{AppHandle, Manager};

const PRAZO: Duration = Duration::from_secs(20);

async fn trocar_a_senha(servidor: &Daemon, senha: &str) {
    let mut banco = servidor.server().persistence.lock().await;
    admissao::definir_senha(&mut banco, Some(senha)).expect("a senha do servidor de teste");
}

/// Entra como a tela: a senha digitada e a caixa, ou nada, como quem volta.
async fn entrar(
    app: &AppHandle<MockRuntime>,
    alvo: SocketAddr,
    digitada: Option<(&str, bool)>,
) -> Result<Entrada, FalhaDaEntrada> {
    tokio::time::timeout(
        PRAZO,
        connect(
            app.clone(),
            app.state::<Session>(),
            alvo.to_string(),
            "Volta".into(),
            false,
            digitada.map(|(senha, _)| senha.to_owned()),
            digitada.map(|(_, lembrar)| lembrar),
            None,
        ),
    )
    .await
    .expect("o `connect` não voltou")
}

async fn sair(app: &AppHandle<MockRuntime>, entrada: &Entrada) {
    disconnect(
        app.clone(),
        app.state::<Session>(),
        CarimboDaJanela::da(entrada),
    )
    .await
    .expect("sair");
}

/// O cofre é escrito à parte da entrada: espera o que ele deve ter.
async fn o_cofre_tem(casa: &str, chave: &str, espera: Option<&str>) -> bool {
    let fim = tokio::time::Instant::now() + PRAZO;
    loop {
        let lida = senhas::ler(casa, chave).await;
        if lida.as_deref().map(String::as_str) == espera {
            return true;
        }
        if tokio::time::Instant::now() >= fim {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[test]
fn quem_volta_entra_sem_redigitar_e_a_senha_trocada_e_pedida_uma_vez() {
    let _vez = vez();
    runtime().block_on(async {
        let (alvo, servidor) = servidor("Com senha").await;
        trocar_a_senha(&servidor, "a primeira").await;
        let chave = servidor.fingerprint().to_owned();
        let app = app();
        let casa = config_dir(app);
        // Um endereço desta máquina não vai sozinho para a lista de servidores.
        // Posto à mão, como o de qualquer servidor em que a pessoa já entrou.
        {
            let mut lista =
                seele_ffi::conhecidos::Conhecidos::abrir(caminho_dos_conhecidos(app)).unwrap();
            lista.registrar(&alvo.to_string(), "Volta", None).unwrap();
            lista
                .anotar_caminhos(&alvo.to_string(), &[], None, Some(&chave))
                .unwrap();
        }

        // Sem nada guardado, a porta pede, e sabe que a pessoa já entrou.
        let falha = entrar(app, alvo, None).await.expect_err("entrou sem senha");
        assert!(senha_recusada(&falha.falha.error), "{falha:?}");
        assert_eq!(falha.porta, Some(PortaConhecida::Conhecida));

        // Uma senha errada, com a caixa marcada, não é guardada.
        let falha = entrar(app, alvo, Some(("errada", true)))
            .await
            .expect_err("entrou com a senha errada");
        assert_eq!(falha.porta, None, "a digitada errada não é a guardada");
        assert!(!senhas::ha(&casa, &chave).await, "guardou a senha errada");

        // Sem a caixa, entra e nada fica.
        let entrada = entrar(app, alvo, Some(("a primeira", false)))
            .await
            .expect("a senha certa não entrou");
        sair(app, &entrada).await;
        assert!(
            entrar(app, alvo, None).await.is_err(),
            "guardou sem a caixa"
        );

        // Com a caixa, a volta não pede.
        let entrada = entrar(app, alvo, Some(("a primeira", true)))
            .await
            .expect("a senha certa não entrou");
        assert!(o_cofre_tem(&casa, &chave, Some("a primeira")).await);
        sair(app, &entrada).await;
        let entrada = entrar(app, alvo, None)
            .await
            .expect("quem lembrou a senha teve de digitá-la de novo");
        sair(app, &entrada).await;

        // Trocada pelo dono: a guardada não serve, sai do cofre, e a porta diz
        // que era ela. Da segunda vez não há guardada a tentar.
        trocar_a_senha(&servidor, "a segunda").await;
        let falha = entrar(app, alvo, None)
            .await
            .expect_err("entrou com a antiga");
        assert_eq!(falha.porta, Some(PortaConhecida::Guardada));
        assert!(
            !senhas::ha(&casa, &chave).await,
            "a recusada ficou no cofre"
        );
        let falha = entrar(app, alvo, None).await.expect_err("entrou sem senha");
        assert_eq!(falha.porta, Some(PortaConhecida::Conhecida));

        // E entrar sem a caixa esquece a que havia.
        let entrada = entrar(app, alvo, Some(("a segunda", true)))
            .await
            .expect("a nova");
        assert!(o_cofre_tem(&casa, &chave, Some("a segunda")).await);
        sair(app, &entrada).await;
        let entrada = entrar(app, alvo, Some(("a segunda", false)))
            .await
            .expect("a nova");
        assert!(o_cofre_tem(&casa, &chave, None).await, "sem a caixa, ficou");
        sair(app, &entrada).await;

        // Nenhum arquivo da casa leva a senha.
        for arquivo in std::fs::read_dir(&casa).unwrap().flatten() {
            let Ok(bytes) = std::fs::read(arquivo.path()) else {
                continue;
            };
            for senha in ["a primeira", "a segunda"] {
                assert!(
                    !bytes.windows(senha.len()).any(|j| j == senha.as_bytes()),
                    "a senha está em {}",
                    arquivo.path().display()
                );
            }
        }
    });
}
