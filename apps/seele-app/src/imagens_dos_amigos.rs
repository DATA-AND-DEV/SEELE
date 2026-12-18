//! As imagens de Amigos vêm de uma sessão já aberta. Um apelido é editável
//! e um número de pessoa só vale dentro do seu servidor. Nenhum deles, por
//! si só, identifica o contato da agenda.

use crate::sessoes::SessaoCliente;
use crate::Session;
use seele_ffi::perfis::{conferir_imagem, hash_de_hex, tipo_de_midia, ImagemNaTela, LadoDoPerfil};
use seele_ffi::{Codigo, Connection};
use seele_server::persistence::Persistence;

#[derive(serde::Serialize)]
pub(crate) struct ImagensDoAmigo {
    foto: Option<String>,
    capa: Option<String>,
}

fn autorizado(config: &str, codigo: &Codigo) -> bool {
    let caminho = crate::toque::caminho_da_agenda(config);
    seele_ffi::agenda::Agenda::abrir(caminho).is_ok_and(|agenda| {
        agenda
            .buscar(codigo)
            .is_some_and(|contato| contato.amigo && !contato.bloqueado)
    })
}

fn pessoa_hospedada(banco: &Persistence, codigo: &Codigo) -> Option<u64> {
    let mut encontrada = None;
    for membro in seele_server::permissions::Permissions::new(banco)
        .membros()
        .ok()?
    {
        let Some(publica) = seele_server::persistence::cego::identidade(banco, membro.id).ok()?
        else {
            continue;
        };
        if let Ok(chave) = <[u8; 32]>::try_from(publica) {
            if codigo.confere_chave(&chave) && encontrada.replace(membro.id.get()).is_some() {
                return None;
            }
        }
    }
    encontrada
}

async fn pessoa(session: &Session, conexao: &Connection, codigo: &Codigo) -> Option<u64> {
    let retrato = conexao.snapshot();
    if !matches!(retrato.link, seele_ffi::LinkState::Online) {
        return None;
    }
    // Nunca contornar a conferência da lista de um servidor cego.
    if retrato.cego.is_some() {
        return conexao.pessoa_do_contato(codigo);
    }
    // Em uma ligação, só a identidade do anfitrião foi conferida na discagem.
    // Um convidado ou a primeira pessoa da lista não é necessariamente ele.
    if conexao.codigo_da_ligacao().as_ref() == Some(codigo) {
        if retrato.link_state != seele_ffi::LinkTrust::Verified {
            return None;
        }
        return Some(conexao.cargos_na_tela().quadro?.proprietario?.get());
    }
    let impressao = conexao.impressao_do_servidor()?;
    let banco = {
        let hospedagens = session.hospedagens.lock().ok()?;
        let local = [&hospedagens.pessoal, &hospedagens.guardado]
            .into_iter()
            .flatten()
            .find(|h| {
                h.hospedagem
                    .impressao_digital()
                    .eq_ignore_ascii_case(&impressao)
            })?;
        local.hospedagem.persistence()
    };
    let guarda = banco.lock().await;
    pessoa_hospedada(&guarda, codigo)
}

fn miniatura(bytes: &[u8], capa: bool) -> Option<String> {
    conferir_imagem(bytes).ok()?;
    let teto = seele_ffi::reducao::Teto {
        largura: if capa { 288 } else { 96 },
        altura: if capa { 162 } else { 96 },
        quadros: 12,
        milissegundos: 2000,
    };
    let mut reduzida = seele_ffi::reducao::reduzir(bytes, &teto).ok()?.bytes;
    // Até uma imagem pequena pode trazer muitos quadros ou metadados.
    // Nessa situação só o primeiro quadro vai à lista.
    if reduzida.len() > 256 * 1024 {
        let quadro = image::load_from_memory(&reduzida).ok()?.to_rgba8();
        let mut png = std::io::Cursor::new(Vec::new());
        quadro.write_to(&mut png, image::ImageFormat::Png).ok()?;
        reduzida = png.into_inner();
    }
    let tipo = tipo_de_midia(conferir_imagem(&reduzida).ok()?);
    Some(format!(
        "data:{tipo};base64,{}",
        seele_ffi::base64_de(&reduzida)
    ))
}

async fn imagem(
    conexao: &Connection,
    pessoa: u64,
    lado: LadoDoPerfil,
    imagem: Option<&ImagemNaTela>,
) -> Option<String> {
    let hash = hash_de_hex(&imagem?.hash)?;
    let bytes = conexao.imagem_do_perfil(pessoa, lado, hash).await.ok()?;
    tauri::async_runtime::spawn_blocking(move || miniatura(&bytes, lado == LadoDoPerfil::Capa))
        .await
        .ok()?
}

async fn da_sessao(
    session: &Session,
    sala: &SessaoCliente,
    codigo: &Codigo,
) -> Option<ImagensDoAmigo> {
    if sala.marcas.encerrada().is_some() {
        return None;
    }
    let conexao = &sala.conexao;
    let carimbo = conexao.carimbo();
    let id = pessoa(session, conexao, codigo).await?;
    let perfil = conexao.perfil_de(id);
    let (foto, capa) = tokio::join!(
        imagem(
            conexao,
            id,
            LadoDoPerfil::Foto,
            perfil.as_ref().and_then(|p| p.foto.as_ref())
        ),
        imagem(
            conexao,
            id,
            LadoDoPerfil::Capa,
            perfil.as_ref().and_then(|p| p.capa.as_ref())
        ),
    );
    // O ícone nativo cabe também quando não há perfil oficial.
    let foto = foto.or_else(|| {
        let png = conexao.person_icon(id)?;
        Some(format!(
            "data:image/png;base64,{}",
            seele_ffi::base64_de(&png)
        ))
    });
    if sala.marcas.encerrada().is_some()
        || session.sessoes.buscar(sala.id()).is_none()
        || pessoa(session, conexao, codigo).await != Some(id)
        || carimbo != conexao.carimbo()
        || perfil != conexao.perfil_de(id)
    {
        return None;
    }
    (foto.is_some() || capa.is_some()).then_some(ImagensDoAmigo { foto, capa })
}

async fn ler(session: &Session, config: &str, codigo: &Codigo) -> Option<ImagensDoAmigo> {
    if !autorizado(config, codigo) {
        return None;
    }
    let vista = session.sessoes.vista();
    let mut salas = session.sessoes.todas();
    salas.sort_by_key(|s| {
        (
            s.conexao.codigo_da_ligacao().as_ref() != Some(codigo),
            Some(s.id()) != vista,
        )
    });
    for sala in salas {
        if let Some(imagens) = da_sessao(session, &sala, codigo).await {
            // A pessoa pode ter sido bloqueada ou removida durante o download.
            return (session.sessoes.vista() == vista && autorizado(config, codigo))
                .then_some(imagens);
        }
    }
    None
}

#[tauri::command]
pub(crate) async fn imagens_do_amigo(
    app: tauri::AppHandle,
    session: tauri::State<'_, Session>,
    codigo: String,
) -> Result<Option<ImagensDoAmigo>, ()> {
    let codigo = Codigo::ler(&codigo).map_err(|_| ())?;
    Ok(ler(&session, &crate::config_dir(&app), &codigo).await)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::sessoes::Marcas;
    use seele_ffi::ConnectConfig;
    use seele_server::{hospedagem::Hospedagem, persistence::Location};
    use std::sync::Arc;
    use std::time::Duration;

    fn png(largura: u32, altura: u32, cor: [u8; 3]) -> Vec<u8> {
        let mut saida = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_pixel(largura, altura, image::Rgb(cor))
            .write_to(&mut saida, image::ImageFormat::Png)
            .expect("PNG da prova");
        saida.into_inner()
    }

    #[test]
    fn reduz_antes_da_ponte_e_recusa_arquivos_ilegiveis() {
        use base64::Engine;
        let grande = png(960, 540, [10, 40, 100]);
        let url = miniatura(&grande, true).expect("miniatura");
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(url.strip_prefix("data:image/png;base64,").expect("PNG"))
            .expect("base64");
        assert_eq!(seele_ffi::reducao::medidas(&bytes), Ok((288, 162)));
        assert!(miniatura(b"sem imagem", false).is_none());
    }

    async fn entrar(
        porta: u16,
        home: &str,
        nome: &str,
        esperada: Option<String>,
    ) -> Arc<Connection> {
        let config = ConnectConfig {
            server: format!("127.0.0.1:{porta}"),
            alternate_servers: vec![],
            nickname: nome.into(),
            home: home.into(),
            join_secret: None,
            expected_fingerprint: esperada,
            codigo_esperado: None,
            bilhete: None,
            audio: false,
            capture_device: None,
            playback_device: None,
            relays: None,
        };
        tokio::task::spawn_blocking(move || Connection::connect(config))
            .await
            .expect("thread")
            .expect("entrada local")
            .0
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn o_codigo_traz_a_foto_e_a_capa_de_um_amigo_com_outro_nome() {
        let sessao = Session::default();
        let pasta = tempfile::tempdir().expect("pasta local");
        let config = pasta.path().join("um").display().to_string();
        let outra = pasta.path().join("dois").display().to_string();
        let banco = Location::File(pasta.path().join("casa.db"));
        let hospedada = Hospedagem::iniciar_local(0, banco, "Casa", None, |_| Ok(()))
            .await
            .expect("servidor de teste");
        let porta = hospedada.endereco().port();
        sessao.hospedagens.lock().expect("hospedagens").guardado =
            Some(crate::Hospedado::novo(hospedada, None));
        let eu = entrar(porta, &config, "Lua", None).await;
        let sala = sessao.sessoes.inserir(
            eu.clone(),
            format!("127.0.0.1:{porta}"),
            None,
            Marcas::nova(eu.carimbo().sessao),
        );
        let outro = entrar(porta, &outra, "Sol", None).await;
        let codigo = seele_ffi::codigo_desta_maquina(&outra).expect("código de Sol");
        let foto = png(48, 48, [210, 55, 5]);
        let capa = png(160, 90, [10, 50, 155]);
        let limite = Duration::from_secs(12);
        tokio::time::timeout(limite, async {
            while outro.protocolo_negociado() < 12 || outro.snapshot().me.is_none() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            outro
                .enviar_imagem_do_perfil(LadoDoPerfil::Foto, foto.clone())
                .await
                .expect("foto de Sol");
            outro
                .enviar_imagem_do_perfil(LadoDoPerfil::Capa, capa.clone())
                .await
                .expect("capa de Sol");
            let id = outro.snapshot().me.expect("pessoa");
            while !eu
                .perfil_de(id)
                .is_some_and(|p| p.foto.is_some() && p.capa.is_some())
            {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("perfil não chegou");
        assert!(ler(&sessao, &config, &codigo).await.is_none());
        let falso = Codigo::da_chave(&[17; 32]);
        crate::sala::adicionar_amigo_em(&config, &falso.to_string(), Some("Sol"))
            .expect("homônimo");
        assert!(ler(&sessao, &config, &falso).await.is_none());
        let salvo = codigo.to_string();
        crate::sala::adicionar_amigo_em(&config, &salvo, Some("Colega")).expect("amigo");
        let imagens = ler(&sessao, &config, &codigo)
            .await
            .expect("amigo com apelido próprio");
        assert!(imagens.foto.is_some() && imagens.capa.is_some());
        assert_eq!(imagens.foto, miniatura(&foto, false));
        assert_eq!(imagens.capa, miniatura(&capa, true));
        crate::sala::bloquear_em(&sessao, &config, &salvo, true).expect("bloquear");
        assert!(ler(&sessao, &config, &codigo).await.is_none());
        crate::sala::bloquear_em(&sessao, &config, &salvo, false).expect("desbloquear");
        crate::sala::tirar_dos_amigos_em(&config, &salvo).expect("remover");
        assert!(ler(&sessao, &config, &codigo).await.is_none());
        sessao.sessoes.tirar(sala.id());
        outro.disconnect();
        eu.disconnect();
        let host = sessao
            .hospedagens
            .lock()
            .expect("hospedagens")
            .guardado
            .take()
            .expect("casa");
        host.hospedagem.encerrar().await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn duas_maquinas_em_servidor_cego_reconhecem_o_contato_sem_consultar_o_banco() {
        use seele_server::{Daemon, ServerConfig};
        let pasta = tempfile::tempdir().expect("pasta de teste");
        let um = pasta.path().join("um").display().to_string();
        let dois = pasta.path().join("dois").display().to_string();
        let servidor = Arc::new(
            Daemon::bind(ServerConfig {
                name: "Ateliê".into(),
                listen: ([127, 0, 0, 1], 0).into(),
                modo_local: true,
                database: Location::File(pasta.path().join("atelie.db")),
                proprietario: Some(seele_ffi::impressao_desta_maquina(&um).expect("dono")),
                cego: true,
                ..Default::default()
            })
            .await
            .expect("subir servidor local"),
        );
        let porta = servidor.local_addr().expect("endereço local").port();
        let impressao = Some(servidor.fingerprint().to_owned());
        let daemon = Arc::clone(&servidor);
        let tarefa = tokio::spawn(async move { daemon.run().await });
        let sessao = Session::default();
        let lua = entrar(porta, &um, "Lua", impressao.clone()).await;
        let sala = sessao.sessoes.inserir(
            lua.clone(),
            format!("127.0.0.1:{porta}"),
            None,
            Marcas::nova(lua.carimbo().sessao),
        );
        let limite = Duration::from_secs(10);
        let pausa = Duration::from_millis(30);
        tokio::time::timeout(limite, async {
            while !lua.snapshot().cego.is_some_and(|c| c.tem_a_chave) {
                tokio::time::sleep(pausa).await;
            }
        })
        .await
        .expect("primeiro membro não abriu a sala");
        let sol = entrar(porta, &dois, "Sol", impressao).await;
        let codigo = seele_ffi::codigo_desta_maquina(&dois).expect("código do segundo membro");
        let salvo = codigo.to_string();
        crate::sala::adicionar_amigo_em(&um, &salvo, Some("Contato")).expect("adicionar");
        tokio::time::timeout(limite, async {
            while lua.pessoa_do_contato(&codigo).is_none()
                || !sol.snapshot().cego.is_some_and(|c| c.tem_a_chave)
            {
                tokio::time::sleep(pausa).await;
            }
        })
        .await
        .expect("lista da sala não confirmou o contato");
        assert_eq!(lua.pessoa_do_contato(&codigo), sol.snapshot().me);
        let foto = png(56, 56, [25, 90, 160]);
        let capa = png(320, 180, [200, 120, 40]);
        sol.enviar_imagem_do_perfil(LadoDoPerfil::Foto, foto.clone())
            .await
            .expect("foto");
        sol.enviar_imagem_do_perfil(LadoDoPerfil::Capa, capa.clone())
            .await
            .expect("capa");
        let imagens = tokio::time::timeout(limite, async {
            loop {
                if let Some(ficha) = ler(&sessao, &um, &codigo).await {
                    if ficha.foto.is_some() && ficha.capa.is_some() {
                        return ficha;
                    }
                }
                tokio::time::sleep(pausa).await;
            }
        })
        .await
        .expect("fotos do contato pela sessão");
        assert_eq!(imagens.foto, miniatura(&foto, false));
        assert_eq!(imagens.capa, miniatura(&capa, true));
        sessao.sessoes.tirar(sala.id());
        assert!(ler(&sessao, &um, &codigo).await.is_none());
        sol.disconnect();
        lua.disconnect();
        servidor.shutdown();
        let _ = tokio::time::timeout(limite, tarefa).await;
    }
}
