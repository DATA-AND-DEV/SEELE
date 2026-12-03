//! **Um servidor para as bancadas do navegador** (Tarefa 2.6 da F4): hospedado
//! como o app hospeda (`Hospedagem::iniciar`), com o banco numa pasta
//! temporária.
//!
//!     cargo run -p seele-server --example servidor_da_bancada [--local] [--proprietario <hex64>] [--senha <senha>] [pasta-de-um-mod]
//!
//! **`--senha <senha>`**: o servidor nasce com esta senha e sem a portaria,
//! como o app o sobe quando quem hospeda escolhe COM SENHA (as mesmas duas
//! funções, no `antes_de_aceitar`). Para a bancada da senha pelo link do
//! navegador (`senha-pelo-link-do-navegador.cjs`).
//!
//! **`--local`**: o modo local (E9, `Hospedagem::iniciar_local`). Atende só em
//! `127.0.0.1` e não sobe a escada, sem UPnP, PCP nem ponto de encontro. A
//! bancada não depende da LAN nem do roteador, e o `endereco` sai em
//! `127.0.0.1`. Sem a opção, o exemplo hospeda como o app e pode abrir porta
//! no roteador real. A saída ganha `"local"`.
//!
//! **`--proprietario <hex64>`**, igual ao do `seeled` (ADR 0064): declara o dono
//! pela impressão da chave dele, antes de aceitar a primeira conexão. Sem dono
//! ninguém tem GERIR CARGOS (o assento por chegada saiu na 0.17), e a bancada
//! de cargos não teria quem os gerisse. Uma impressão que não é hex de 64
//! caracteres faz o exemplo sair com erro, sem subir. A saída ganha
//! `"proprietario"` (`null` sem a opção).
//!
//! A primeira linha da saída é um JSON com o que a bancada precisa para entrar
//! pela página: `{"endereco", "impressao", "link"}`. O `"ate"` saiu na 0.17: o link
//! do navegador não vence mais (sem certificados curtos).
//!
//! **O link é o que a tela de quem hospeda mostra** (D-web-6): o convite que o
//! `hospedar` do app devolve sem nome público (`convite_com_nome(None)`),
//! passado ao `Hospedagem::link_do_navegador` — o mesmo que o comando
//! `link_do_navegador` da casca chama. Até a D-web-6 este exemplo montava o
//! link à mão, com as janelas que valiam agora; a bancada provava um link que o
//! produto não dava a ninguém. `endereco` é o alvo desse convite: o endereço da
//! rede desta máquina que a escada achou, e não `127.0.0.1`.
//!
//! O servidor fica de pé até a entrada padrão fechar: a bancada o encerra
//! fechando o tubo, e um processo esquecido não segura a porta. Ao sair ele
//! encerra a hospedagem, que devolve a porta do roteador, se a escada abriu
//! uma.
//!
//! **Com um MOD** (a pasta do pacote, a que tem o `mod.json`): o servidor o
//! exige de quem entra, como o `servidor-com-mod` — instalado por hash
//! (`instalar_de_pasta`) e ligado antes da subida, para a subida carregar a
//! metade de servidor. A saída ganha `"mod": {"id", "version", "hash"}`.
//!
//! **`--nuvem-de-teste`** (ADR 0075): sobe o `SfuDeTeste` do `seele-enlace`
//! no mesmo processo, grava na pasta temporária um arquivo da nuvem com a
//! credencial dele e o aceite, e hospeda com a nuvem apontada para ele. A
//! saída ganha `"nuvem": {"api": "http://127.0.0.1:<porta>/v1"}` (`null` sem a
//! opção). Uma linha `derrubar-nuvem` na entrada padrão derruba o SFU de teste
//! (`SfuDeTeste::derrubar`), para provar a volta ao caminho de hoje.
//!
//! **`--nuvem-da-cloudflare <pasta>`** (a medida da onda 3, fora do CI): a
//! nuvem é a **Cloudflare de verdade**, com a credencial do dono lida de
//! `SEELE_CF_SFU_APP_ID` e `SEELE_CF_SFU_SEGREDO` (o comando que sobe o
//! exemplo as carrega; nunca impressas). O arquivo da nuvem nasce em
//! `<pasta>` — na medida, um disco de RAM — e é apagado ao sair, junto com
//! a pasta temporária. A saída ganha `"nuvem": {"api": "cloudflare"}`. Sem
//! as duas variáveis, o exemplo sai com erro antes de subir.
//!
//! **Não é o `seeled`**, nem o app inteiro: sem arquivo de configuração, sem
//! ponto de encontro (`iniciar`, e não o `iniciar_com_o_ponto_padrao` do
//! botão HOSPEDAR), e com a portaria desligada, como num banco novo.

#![allow(clippy::print_stdout, reason = "a saída é o contrato com a bancada")]

use anyhow::Result;
use seele_server::hospedagem::{Hospedagem, OpcoesDoGuardado, PontoDoGuardado};
use seele_server::mods::instalar::{instalar_de_pasta, raizes_de_um_mundo};
use seele_server::persistence::mods::{enable, EnabledMod};
use seele_server::persistence::{Location, Persistence};

/// Apaga o arquivo da credencial quando sai de escopo (a saída por erro).
struct ApagarAoSair(Option<std::path::PathBuf>);

impl Drop for ApagarAoSair {
    fn drop(&mut self) {
        if let Some(arquivo) = &self.0 {
            let _ = std::fs::remove_file(arquivo);
        }
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    // **O rastro**, só com `RUST_LOG` (por exemplo
    // `RUST_LOG=seele_server::nuvem=debug`), no stderr, que a bancada herda:
    // o que se lê quando um caso falha (N9). Sem a variável, nada muda.
    if std::env::var_os("RUST_LOG").is_some() {
        let _ = tracing_subscriber::fmt()
            .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
            .with_writer(std::io::stderr)
            .try_init();
    }
    // O banco e os anexos numa pasta própria, apagada ao sair: os anexos
    // nascem ao lado do banco, e sem eles o servidor recusa todo anexo com
    // `Unavailable`, e a bancada não provaria a subida.
    let pasta = std::env::temp_dir().join(format!("servidor-da-bancada-{}", std::process::id()));
    let mundo = pasta.join("mundo");
    std::fs::create_dir_all(&mundo)?;
    let banco = Location::File(mundo.join("seele.db"));
    let mut exigido = serde_json::Value::Null;
    let mut raizes = None;
    let mut proprietario: Option<String> = None;
    let mut origem = None;
    let mut local = false;
    let mut nuvem_de_teste = false;
    let mut nuvem_da_cloudflare: Option<std::path::PathBuf> = None;
    let mut senha: Option<String> = None;
    let mut argumentos = std::env::args_os().skip(1);
    while let Some(argumento) = argumentos.next() {
        if argumento == "--senha" {
            senha = Some(
                argumentos
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("`--senha` precisa da senha"))?
                    .into_string()
                    .map_err(|_| anyhow::anyhow!("`--senha`: a senha não é texto"))?,
            );
            continue;
        }
        if argumento == "--proprietario" {
            let impressao = argumentos
                .next()
                .ok_or_else(|| {
                    anyhow::anyhow!("`--proprietario` precisa da impressão (hex64) do dono")
                })?
                .into_string()
                .map_err(|_| anyhow::anyhow!("`--proprietario`: a impressão não é texto"))?;
            proprietario = Some(impressao);
        } else if argumento == "--local" {
            local = true;
        } else if argumento == "--nuvem-de-teste" {
            nuvem_de_teste = true;
        } else if argumento == "--nuvem-da-cloudflare" {
            nuvem_da_cloudflare = Some(
                argumentos
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("`--nuvem-da-cloudflare` precisa da pasta"))?
                    .into(),
            );
        } else {
            origem = Some(argumento);
        }
    }
    if let Some(origem) = origem {
        let dos_mods = raizes_de_um_mundo(&mundo);
        let (manifesto, hash) = instalar_de_pasta(std::path::Path::new(&origem), &dos_mods)?;
        enable(
            &Persistence::open(&banco)?,
            &EnabledMod {
                id: manifesto.id.clone(),
                version: manifesto.version.clone(),
                hash: hash.clone(),
                repo: manifesto.repo.clone(),
                reach: manifesto.reach.clone(),
                server_half: manifesto.server.is_some(),
                api: manifesto.api,
                tema: false,
                plataformas: None,
            },
        )?;
        exigido =
            serde_json::json!({ "id": manifesto.id, "version": manifesto.version, "hash": hash });
        raizes = Some(dos_mods);
    }
    let dono = proprietario.clone();
    let antes_de_aceitar = move |persistence: &mut Persistence| {
        if let Some(impressao) = &dono {
            seele_server::cargos::declarar_proprietario(persistence, impressao)?;
        }
        if let Some(senha) = &senha {
            seele_server::admissao::definir_senha(persistence, Some(senha))?;
            seele_server::portaria::ligar(persistence, false)?;
        }
        Ok(())
    };
    let sfu = if nuvem_de_teste {
        Some(seele_enlace::teste::sfu::SfuDeTeste::subir().await)
    } else {
        None
    };
    let nuvem = match &sfu {
        Some(sfu) => {
            let arquivo = pasta.join("nuvem.json");
            seele_nuvem::credencial::ArquivoDaNuvem {
                sfu: Some(
                    seele_nuvem::credencial::CredencialDoSfu::nova(sfu.app_id(), sfu.segredo())
                        .map_err(|erro| {
                            anyhow::anyhow!("a credencial do SFU de teste: {erro:?}")
                        })?,
                ),
                aceite_nuvem: Some(seele_nuvem::credencial::VERSAO_DO_ACEITE_DA_NUVEM),
                ..seele_nuvem::credencial::ArquivoDaNuvem::default()
            }
            .gravar(&arquivo)?;
            Some(seele_server::nuvem::ConfigDaNuvem::nova(
                arquivo,
                seele_nuvem::api::Url::parse(&sfu.url())?,
            ))
        }
        None => match &nuvem_da_cloudflare {
            Some(pasta_da_credencial) => {
                let ler = |nome: &str| {
                    std::env::var(nome)
                        .map_err(|_| anyhow::anyhow!("`--nuvem-da-cloudflare` precisa de {nome}"))
                };
                let arquivo =
                    pasta_da_credencial.join(format!("nuvem-{}.json", std::process::id()));
                seele_nuvem::credencial::ArquivoDaNuvem {
                    sfu: Some(
                        seele_nuvem::credencial::CredencialDoSfu::nova(
                            &ler("SEELE_CF_SFU_APP_ID")?,
                            &ler("SEELE_CF_SFU_SEGREDO")?,
                        )
                        .map_err(|erro| anyhow::anyhow!("a credencial do ambiente: {erro:?}"))?,
                    ),
                    aceite_nuvem: Some(seele_nuvem::credencial::VERSAO_DO_ACEITE_DA_NUVEM),
                    ..seele_nuvem::credencial::ArquivoDaNuvem::default()
                }
                .gravar(&arquivo)?;
                Some(seele_server::nuvem::ConfigDaNuvem::da_cloudflare(arquivo))
            }
            None => None,
        },
    };
    let arquivo_da_credencial = nuvem_da_cloudflare
        .is_some()
        .then(|| nuvem.as_ref().map(|config| config.arquivo.clone()))
        .flatten();
    // Um erro na subida (o `?` abaixo) também apaga o arquivo da credencial.
    let _apagar_ao_sair = ApagarAoSair(arquivo_da_credencial.clone());
    let opcoes = OpcoesDoGuardado {
        pasta_dos_mods: raizes,
        ponto: if local {
            PontoDoGuardado::Local
        } else {
            PontoDoGuardado::DoAmbiente
        },
        nuvem,
        ..OpcoesDoGuardado::novas(0, banco, "Bancada")
    };
    let hospedagem = Hospedagem::iniciar_guardado(opcoes, antes_de_aceitar).await?;
    let convite = hospedagem.convite_com_nome(None);
    let link = hospedagem
        .link_do_navegador(&convite)
        .map_err(|sem| anyhow::anyhow!("o link do navegador não saiu: {sem:?}"))?;
    let alvo = seele_proto::uri::analisar(&convite)
        .map_err(|erro| anyhow::anyhow!("o convite não se lê: {erro:?}"))?
        .alvo;
    println!(
        "{}",
        serde_json::json!({
            "endereco": alvo,
            "impressao": hospedagem.impressao_digital(),
            "link": link.link,
            "mod": exigido,
            "proprietario": proprietario,
            "local": local,
            "nuvem": match (&sfu, &arquivo_da_credencial) {
                (Some(sfu), _) => serde_json::json!({ "api": sfu.url() }),
                (None, Some(_)) => serde_json::json!({ "api": "cloudflare" }),
                (None, None) => serde_json::Value::Null,
            },
        })
    );

    // Até a bancada fechar o tubo. Cada linha é um pedido: hoje, só
    // `derrubar-nuvem`.
    let (linhas, mut pedidos) = tokio::sync::mpsc::unbounded_channel::<String>();
    let leitora = tokio::task::spawn_blocking(move || {
        for linha in std::io::stdin().lines() {
            let Ok(linha) = linha else { break };
            let _ = linhas.send(linha);
        }
    });
    // **Ou até um sinal** (N14): a bancada que acaba encerra o servidor com
    // `kill` (SIGTERM), e o Ctrl-C de quem roda à mão é SIGINT. Sem isto, o
    // processo morria ali, e o `nuvem-<pid>.json` — com a credencial do dono,
    // no `--nuvem-da-cloudflare` — ficava na pasta.
    let mut sigterm = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    let por_sinal = loop {
        tokio::select! {
            pedido = pedidos.recv() => match pedido {
                Some(pedido) => {
                    if pedido.trim() == "derrubar-nuvem" {
                        if let Some(sfu) = &sfu {
                            sfu.derrubar();
                        }
                    }
                }
                None => break false,
            },
            _ = sigterm.recv() => break true,
            _ = tokio::signal::ctrl_c() => break true,
        }
    };
    // O arquivo da credencial sai primeiro: o encerramento pode demorar, e um
    // segundo sinal não o espera.
    if let Some(arquivo) = &arquivo_da_credencial {
        let _ = std::fs::remove_file(arquivo);
    }
    if !por_sinal {
        // A leitora só acaba com a entrada fechada; depois de um sinal ela
        // pode estar presa no `stdin`, e o processo sai sem esperá-la.
        leitora.await?;
    }
    hospedagem.encerrar().await;
    let _ = std::fs::remove_dir_all(&pasta);
    if por_sinal {
        // A leitora presa no `stdin` seguraria o fim do runtime.
        std::process::exit(0);
    }
    Ok(())
}
