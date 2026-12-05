//! A conta no aparelho (C3) contra o serviço de contas de verdade
//! (`seele-contas`), subido numa porta local, pelo HTTP de verdade.
//!
//! Cada «casa» é uma pasta de dados com a sua `identity.key`: duas casas são
//! dois aparelhos. O que se prova é o que o desenho promete
//! (`docs/superpowers/specs/2026-12-01-conta-seele-design.md`): criar com a
//! identidade que existe não muda o código, entrar noutro aparelho vira a mesma
//! pessoa, a troca guarda a identidade antiga, a frase recupera, as listas
//! convergem e sair não troca de pessoa.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use seele_conta::senha::Parametros;
use seele_contas::{Config, CorreioMemoria, Limites, ParametrosArgon, Relogio, Servico};
use seele_core::conta::{ConfigDaConta, Conta, Entrou, ErroDaConta};

/// Argon2id barato: o de produção leva segundos num build de depuração.
const LEVE: Parametros = Parametros {
    memoria_kib: 8,
    passadas: 1,
    paralelismo: 1,
};

/// O serviço de contas numa porta local, com o correio em memória.
struct Servidor {
    url: String,
    servico: Arc<Servico>,
    correio: CorreioMemoria,
    _pasta: tempfile::TempDir,
}

impl Servidor {
    async fn subir() -> Self {
        Self::subir_com(Limites::padrao()).await
    }

    async fn subir_com(limites: Limites) -> Self {
        Self::subir_com_plataforma(limites, seele_contas::Plataforma::default()).await
    }

    /// Com a chave pública da frota: as rotas `/interno/` existem, e o teste
    /// faz o papel da frota ([`frota::pedir`]).
    async fn subir_com_frota() -> Self {
        Self::subir_com_plataforma(
            Limites::padrao(),
            seele_contas::Plataforma {
                chave_da_frota: Some(frota::chave().verifying_key().to_bytes()),
                ..seele_contas::Plataforma::default()
            },
        )
        .await
    }

    async fn subir_com_plataforma(limites: Limites, plataforma: seele_contas::Plataforma) -> Self {
        let pasta = tempfile::tempdir().unwrap();
        let correio = CorreioMemoria::default();
        let config = Config {
            banco: pasta.path().join("contas.db"),
            url_publica: "https://contas.exemplo".to_owned(),
            argon: ParametrosArgon::para_teste(),
            confiar_proxy: false,
            limites,
            origens: Vec::new(),
            premium_ligado: false,
            plataforma,
        };
        let servico =
            Servico::abrir(config, Arc::new(correio.clone()), Relogio::sistema()).unwrap();
        let ouvinte = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endereco = ouvinte.local_addr().unwrap();
        tokio::spawn(seele_contas::servir(ouvinte, Arc::clone(&servico)));
        Self {
            url: format!("http://{endereco}"),
            servico,
            correio,
            _pasta: pasta,
        }
    }

    /// O link de confirmação do último e-mail para `para`, como a pessoa o
    /// colaria.
    async fn link_de_confirmacao(&self, para: &str) -> String {
        self.servico.entregar_correio().await;
        let mensagens = self.correio.mensagens();
        let email = mensagens
            .iter()
            .rev()
            .find(|m| m.para == para && m.corpo.contains("/confirmar?token="))
            .expect("e-mail de confirmação");
        email
            .corpo
            .split_whitespace()
            .find(|palavra| palavra.contains("/confirmar?token="))
            .unwrap()
            .to_owned()
    }
}

/// Um aparelho: a pasta de dados (com a identidade nela).
struct Casa {
    pasta: tempfile::TempDir,
}

impl Casa {
    fn com_identidade(semente: u8) -> Self {
        let pasta = tempfile::tempdir().unwrap();
        std::fs::write(pasta.path().join("identity.key"), [semente; 32]).unwrap();
        Self { pasta }
    }

    fn caminho(&self) -> &Path {
        self.pasta.path()
    }

    fn chave(&self) -> Vec<u8> {
        std::fs::read(self.caminho().join("identity.key")).unwrap()
    }

    fn conta(&self, servidor: &Servidor, aparelho: &str) -> Conta {
        Conta::abrir(ConfigDaConta {
            home: self.caminho().to_path_buf(),
            pasta_da_identidade: self.caminho().to_path_buf(),
            url: servidor.url.clone(),
            aparelho: aparelho.to_owned(),
            parametros: LEVE,
        })
        .unwrap()
    }

    fn arquivo(&self, nome: &str) -> PathBuf {
        self.caminho().join(nome)
    }
}

const EMAIL: &str = "ana@exemplo.com";
const SENHA: &str = "uma senha boa";

/// Cria a conta na casa e confirma o e-mail.
async fn conta_criada(servidor: &Servidor, casa: &Casa) -> Conta {
    let conta = casa.conta(servidor, "PC da sala");
    conta.criar(EMAIL, SENHA).await.unwrap();
    let link = servidor.link_de_confirmacao(EMAIL).await;
    conta.confirmar(&link).await.unwrap();
    conta
}

#[tokio::test]
async fn criar_a_conta_usa_a_identidade_do_aparelho_e_o_codigo_nao_muda() {
    let servidor = Servidor::subir().await;
    let casa = Casa::com_identidade(7);
    let antes = casa.chave();
    let conta = casa.conta(&servidor, "PC da sala");
    let codigo = conta.codigo().unwrap();

    conta.criar(EMAIL, SENHA).await.unwrap();
    assert_eq!(casa.chave(), antes, "criar a conta não troca a chave");
    assert_eq!(conta.codigo().unwrap(), codigo);
    assert_eq!(conta.estado().email.as_deref(), Some(EMAIL));
    assert!(!conta.estado().entrou);

    // Antes de confirmar o e-mail, entrar diz isso.
    let erro = conta.entrar(EMAIL, SENHA).await.unwrap_err();
    assert_eq!(erro, ErroDaConta::EmailNaoConfirmado);

    let link = servidor.link_de_confirmacao(EMAIL).await;
    conta.confirmar(&link).await.unwrap();
    let entrou = conta.entrar(EMAIL, SENHA).await.unwrap();
    assert!(matches!(entrou, Entrou::MesmaPessoa { .. }), "{entrou:?}");
    assert!(conta.estado().entrou);
    assert_eq!(casa.chave(), antes);
}

#[tokio::test]
async fn a_senha_errada_e_dita_e_nao_entra() {
    let servidor = Servidor::subir().await;
    let casa = Casa::com_identidade(7);
    let conta = conta_criada(&servidor, &casa).await;
    let erro = conta.entrar(EMAIL, "outra senha").await.unwrap_err();
    assert_eq!(erro, ErroDaConta::Credenciais);
    assert!(!conta.estado().entrou);
}

#[tokio::test]
async fn criar_de_novo_com_a_mesma_identidade_diz_que_a_conta_existe() {
    let servidor = Servidor::subir().await;
    let casa = Casa::com_identidade(7);
    let conta = conta_criada(&servidor, &casa).await;
    let erro = conta.criar("outro@exemplo.com", SENHA).await.unwrap_err();
    assert_eq!(erro, ErroDaConta::ContaExiste);
}

#[tokio::test]
async fn entrar_noutro_aparelho_pergunta_e_a_troca_vira_a_mesma_pessoa_guardando_a_antiga() {
    let servidor = Servidor::subir().await;
    let pc = Casa::com_identidade(7);
    let conta_pc = conta_criada(&servidor, &pc).await;
    let codigo_da_conta = conta_pc.codigo().unwrap();
    conta_pc.entrar(EMAIL, SENHA).await.unwrap();

    // O notebook já é outra pessoa: entrar não troca nada sozinho.
    let notebook = Casa::com_identidade(9);
    let antiga = notebook.chave();
    let conta_nb = notebook.conta(&servidor, "notebook");
    let codigo_antigo = conta_nb.codigo().unwrap();
    let Entrou::OutraPessoa(troca) = conta_nb.entrar(EMAIL, SENHA).await.unwrap() else {
        panic!("o notebook era outra pessoa");
    };
    assert_eq!(notebook.chave(), antiga, "nada muda antes de confirmar");
    assert!(!conta_nb.estado().entrou);
    assert_eq!(troca.resumo().codigo_atual, codigo_antigo);
    assert_eq!(troca.resumo().codigo_novo, codigo_da_conta);
    assert_eq!(troca.resumo().outros_aparelhos, 1, "o PC está aberto");
    assert!(!format!("{troca:?}").contains(&format!("{:?}", [7u8; 32])));

    let estado = conta_nb.confirmar_troca(troca).unwrap();
    assert!(estado.entrou);
    assert_eq!(estado.codigo.as_deref(), Some(codigo_da_conta.as_str()));
    assert_eq!(notebook.chave(), pc.chave(), "a mesma chave nos dois");

    // A antiga está no arquivo, e a frase dela a recupera.
    let pasta = seele_core::conta::identidades::PastaDaIdentidade::nova(notebook.caminho());
    let arquivadas = pasta.arquivadas();
    assert_eq!(arquivadas.len(), 1);
    assert_eq!(arquivadas[0].codigo, codigo_antigo);
    let frase = pasta.frase_da_arquivada(&arquivadas[0].nome).unwrap();
    assert_eq!(frase.chave().to_vec(), antiga);
}

#[tokio::test]
async fn desistir_da_troca_nao_muda_a_pessoa_nem_deixa_sessao_aberta() {
    let servidor = Servidor::subir().await;
    let pc = Casa::com_identidade(7);
    let conta_pc = conta_criada(&servidor, &pc).await;
    conta_pc.entrar(EMAIL, SENHA).await.unwrap();
    let notebook = Casa::com_identidade(9);
    let antiga = notebook.chave();
    let conta_nb = notebook.conta(&servidor, "notebook");
    let Entrou::OutraPessoa(troca) = conta_nb.entrar(EMAIL, SENHA).await.unwrap() else {
        panic!("outra pessoa");
    };
    conta_nb.desistir_da_troca(troca).await;
    assert_eq!(notebook.chave(), antiga);
    assert_eq!(
        conta_pc.aparelhos().await.unwrap().len(),
        1,
        "a sessão do notebook foi encerrada"
    );
}

#[tokio::test]
async fn sair_nao_troca_de_pessoa_e_remover_a_identidade_arquiva_e_cria_outra() {
    let servidor = Servidor::subir().await;
    let casa = Casa::com_identidade(7);
    let antes = casa.chave();
    let conta = conta_criada(&servidor, &casa).await;
    conta.entrar(EMAIL, SENHA).await.unwrap();

    let estado = conta.sair().await.unwrap();
    assert!(!estado.entrou);
    assert_eq!(casa.chave(), antes, "sair não troca de pessoa (decisão H)");
    assert_eq!(conta.aparelhos().await.unwrap_err(), ErroDaConta::NaoEntrou);

    conta.entrar(EMAIL, SENHA).await.unwrap();
    let estado = conta.remover_identidade().await.unwrap();
    assert!(!estado.entrou);
    assert_ne!(casa.chave(), antes, "uma chave nova");
    let pasta = seele_core::conta::identidades::PastaDaIdentidade::nova(casa.caminho());
    assert_eq!(pasta.arquivadas().len(), 1);
}

#[tokio::test]
async fn a_frase_recupera_a_identidade_sem_conta_e_redefine_a_senha() {
    let servidor = Servidor::subir().await;
    let pc = Casa::com_identidade(7);
    let conta_pc = conta_criada(&servidor, &pc).await;
    let palavras = conta_pc.frase().unwrap().palavras().join(" ");

    // Sem conta: um aparelho novo vira a pessoa pela frase.
    let novo = Casa::com_identidade(11);
    let conta_novo = novo.conta(&servidor, "aparelho novo");
    let troca = conta_novo
        .recuperar_pela_frase(&palavras)
        .unwrap()
        .expect("outra pessoa");
    assert_eq!(troca.resumo().codigo_novo, conta_pc.codigo().unwrap());
    conta_novo.confirmar_troca(troca).unwrap();
    assert_eq!(novo.chave(), pc.chave());
    assert!(!conta_novo.estado().entrou, "recuperar não entra em conta");
    assert!(conta_novo
        .recuperar_pela_frase(&palavras)
        .unwrap()
        .is_none());

    // Frase torta: dito.
    assert_eq!(
        conta_novo
            .recuperar_pela_frase("abacate abacate")
            .unwrap_err(),
        ErroDaConta::Frase
    );

    // Esqueci a senha: a frase assina a nova, e a nova entra.
    conta_novo
        .nova_senha_pela_frase(&palavras, "senha nova")
        .await
        .unwrap();
    assert_eq!(
        conta_novo.entrar(EMAIL, SENHA).await.unwrap_err(),
        ErroDaConta::Credenciais
    );
    assert!(matches!(
        conta_novo.entrar(EMAIL, "senha nova").await.unwrap(),
        Entrou::MesmaPessoa { .. }
    ));
}

#[tokio::test]
async fn a_confirmacao_da_frase_confere_as_posicoes() {
    let servidor = Servidor::subir().await;
    let casa = Casa::com_identidade(7);
    let conta = casa.conta(&servidor, "PC");
    let frase = conta.frase().unwrap();
    let posicoes = Conta::posicoes_para_confirmar();
    assert_eq!(posicoes.len(), seele_core::conta::PALAVRAS_PARA_CONFIRMAR);
    let certas: Vec<(usize, String)> = posicoes
        .iter()
        .map(|&p| (p, frase.palavras()[p - 1].to_owned()))
        .collect();
    assert!(conta.conferir_frase(&certas).unwrap());
    let mut erradas = certas.clone();
    erradas[0].1 = "zebra".to_owned();
    assert!(!conta.conferir_frase(&erradas).unwrap());
    assert!(!conta.conferir_frase(&[]).unwrap());
}

#[tokio::test]
async fn aparelhos_trocar_senha_exportar_e_apagar() {
    let servidor = Servidor::subir().await;
    let pc = Casa::com_identidade(7);
    let conta_pc = conta_criada(&servidor, &pc).await;
    conta_pc.entrar(EMAIL, SENHA).await.unwrap();
    // O mesmo aparelho em segunda pasta de dados (a mesma chave).
    let outra = Casa::com_identidade(7);
    let conta_outra = outra.conta(&servidor, "notebook");
    let Entrou::MesmaPessoa { outros_aparelhos } = conta_outra.entrar(EMAIL, SENHA).await.unwrap()
    else {
        panic!("a mesma pessoa");
    };
    assert_eq!(outros_aparelhos, 1, "o aviso do segundo aparelho");

    let aparelhos = conta_pc.aparelhos().await.unwrap();
    assert_eq!(aparelhos.len(), 2);
    let notebook = aparelhos.iter().find(|a| a.nome == "notebook").unwrap();
    let restantes = conta_pc.encerrar_aparelho(&notebook.id).await.unwrap();
    assert_eq!(restantes.len(), 1);
    // O notebook descobre na próxima ação, e esquece a sessão.
    assert_eq!(
        conta_outra.aparelhos().await.unwrap_err(),
        ErroDaConta::SessaoVencida
    );
    assert!(!conta_outra.estado().entrou);

    conta_pc.trocar_senha("senha trocada").await.unwrap();
    assert!(conta_pc.estado().entrou, "a sessão de quem trocou fica");
    assert_eq!(
        conta_outra.entrar(EMAIL, SENHA).await.unwrap_err(),
        ErroDaConta::Credenciais
    );

    let exportado = conta_pc.exportar().await.unwrap();
    assert!(exportado.contains(EMAIL), "{exportado}");

    let estado = conta_pc.apagar().await.unwrap();
    assert!(!estado.entrou);
    assert_eq!(estado.email, None);
    assert_eq!(
        conta_pc.entrar(EMAIL, "senha trocada").await.unwrap_err(),
        ErroDaConta::Credenciais
    );
    assert_eq!(pc.chave(), vec![7; 32], "apagar a conta não apaga a pessoa");
}

#[tokio::test]
async fn sem_servico_diz_sem_rede_e_o_endereco_tem_de_ser_https() {
    let casa = Casa::com_identidade(7);
    let conta = Conta::abrir(ConfigDaConta {
        home: casa.caminho().to_path_buf(),
        pasta_da_identidade: casa.caminho().to_path_buf(),
        url: "http://127.0.0.1:9".to_owned(),
        aparelho: "PC".to_owned(),
        parametros: LEVE,
    })
    .unwrap();
    assert_eq!(
        conta.criar(EMAIL, SENHA).await.unwrap_err(),
        ErroDaConta::SemRede
    );
    assert_eq!(
        conta.definir_url("http://contas.exemplo").unwrap_err(),
        ErroDaConta::Url
    );
    let estado = conta.definir_url("https://contas.exemplo/").unwrap();
    assert_eq!(estado.url, "https://contas.exemplo");
    assert!(!estado.url_padrao);
    // O estado sobrevive ao processo.
    let de_novo = Conta::abrir(ConfigDaConta {
        home: casa.caminho().to_path_buf(),
        pasta_da_identidade: casa.caminho().to_path_buf(),
        url: "http://127.0.0.1:9".to_owned(),
        aparelho: "PC".to_owned(),
        parametros: LEVE,
    })
    .unwrap();
    assert_eq!(de_novo.estado().url, "https://contas.exemplo");
    assert!(conta.definir_url("").unwrap().url_padrao);
}

mod listas {
    use super::*;
    use seele_core::agenda::Agenda;
    use seele_core::conhecidos::Conhecidos;
    use seele_core::conta::listas::{Perfil, Servidor as ServidorDaLista};
    use seele_core::conta::sincronia::FontesDaLinha;
    use seele_core::Codigo;

    fn maria() -> Codigo {
        Codigo::da_chave(&[33; 32])
    }

    fn fontes(casa: &Casa, aparelho: &str, hospedados: Vec<ServidorDaLista>) -> FontesDaLinha {
        FontesDaLinha::nova(casa.caminho(), aparelho).com_hospedados(hospedados)
    }

    fn amigos(casa: &Casa) -> Vec<(String, Option<String>)> {
        Agenda::abrir(casa.arquivo("agenda"))
            .unwrap()
            .amigos()
            .map(|c| (c.codigo.to_string(), c.nome.clone()))
            .collect()
    }

    #[tokio::test]
    async fn as_listas_convergem_entre_dois_aparelhos_e_apagar_viaja() {
        let servidor = Servidor::subir().await;
        let pc = Casa::com_identidade(7);
        let conta_pc = conta_criada(&servidor, &pc).await;
        conta_pc.entrar(EMAIL, SENHA).await.unwrap();
        let nb = Casa::com_identidade(7);
        let conta_nb = nb.conta(&servidor, "notebook");
        conta_nb.entrar(EMAIL, SENHA).await.unwrap();

        // No PC: uma amiga, um servidor visitado e um hospedado aqui.
        Agenda::abrir(pc.arquivo("agenda"))
            .unwrap()
            .adicionar_amigo(maria(), "Maria")
            .unwrap();
        let mut conhecidos = Conhecidos::abrir(pc.arquivo("conhecidos")).unwrap();
        conhecidos
            .registrar("casa.exemplo:8383", "ana", None)
            .unwrap();
        conhecidos
            .anotar_aparencia("casa.exemplo:8383", Some("Casa"), Some(&[1, 2, 3]))
            .unwrap();
        let hospedado = ServidorDaLista {
            chave: "hospedado-rpg".to_owned(),
            nome: "Mesa de RPG".to_owned(),
            endereco: None,
            convite: None,
            icone: None,
            hospedado_em: Some("PC da sala".to_owned()),
        };
        let mut no_pc =
            fontes(&pc, "PC da sala", vec![hospedado.clone()]).com_perfil(Some(Perfil {
                nome: Some("Ana".to_owned()),
                avatar: None,
                banner: None,
            }));
        let feito = conta_pc.sincronizar(&mut no_pc).await.unwrap();
        assert_eq!(feito.levou, 4, "{feito:?}");

        // No notebook, tudo chega: a amiga na agenda, o servidor nos
        // conhecidos, o hospedado só como «hospedado no PC da sala».
        let mut no_nb = fontes(&nb, "notebook", Vec::new()).com_perfil(Some(Perfil {
            nome: None,
            avatar: None,
            banner: None,
        }));
        let feito = conta_nb.sincronizar(&mut no_nb).await.unwrap();
        assert_eq!(
            amigos(&nb),
            [(maria().to_string(), Some("Maria".to_owned()))]
        );
        let visitados = Conhecidos::abrir(nb.arquivo("conhecidos"))
            .unwrap()
            .listar();
        assert_eq!(visitados.len(), 1);
        assert_eq!(visitados[0].alvo, "casa.exemplo:8383");
        assert_eq!(visitados[0].nome.as_deref(), Some("Casa"));
        assert_eq!(visitados[0].icone.as_deref(), Some(&[1u8, 2, 3][..]));
        assert_eq!(
            feito.perfil.and_then(|p| p.nome).as_deref(),
            Some("Ana"),
            "o perfil da conta volta para a casca aplicar"
        );
        let da_conta = conta_nb.servidores_da_conta();
        assert!(da_conta.contains(&hospedado), "{da_conta:?}");

        // O notebook tira a amiga; o PC fica sabendo.
        Agenda::abrir(nb.arquivo("agenda"))
            .unwrap()
            .tirar_dos_amigos(maria())
            .unwrap();
        let mut no_nb = fontes(&nb, "notebook", Vec::new());
        conta_nb.sincronizar(&mut no_nb).await.unwrap();
        let mut no_pc = fontes(&pc, "PC da sala", vec![hospedado.clone()]);
        conta_pc.sincronizar(&mut no_pc).await.unwrap();
        assert!(amigos(&pc).is_empty(), "apagar viaja como marca");
        // E o servidor hospedado continua: o notebook não o representa.
        assert!(conta_pc.servidores_da_conta().contains(&hospedado));

        // A sincronização de novo, sem mudança, não leva nada.
        let mut no_pc = fontes(&pc, "PC da sala", vec![hospedado]);
        let feito = conta_pc.sincronizar(&mut no_pc).await.unwrap();
        assert_eq!((feito.trouxe, feito.levou), (0, 0), "{feito:?}");
    }

    #[tokio::test]
    async fn sem_conta_sincronizar_diz_nao_entrou_e_nao_toca_em_nada() {
        let servidor = Servidor::subir().await;
        let casa = Casa::com_identidade(7);
        let conta = casa.conta(&servidor, "PC");
        let mut fontes = fontes(&casa, "PC", Vec::new());
        assert_eq!(
            conta.sincronizar(&mut fontes).await.unwrap_err(),
            ErroDaConta::NaoEntrou
        );
        assert!(!casa.arquivo("agenda").exists());
    }

    /// **As duas frentes se encontram aqui**: a ponte de um amigo (desenho de
    /// alcance §3) guarda na agenda quem disse que é ponte, e a conta leva essa
    /// lembrança a outro aparelho. O notebook, que nunca falou com a Maria, já
    /// sabe procurá-la como ponte; e uma lembrança de verdade dele não é
    /// trocada pela da conta.
    #[tokio::test]
    async fn a_lembranca_e_ponte_viaja_pela_conta_e_nao_apaga_a_daqui() {
        let servidor = Servidor::subir().await;
        let pc = Casa::com_identidade(7);
        let conta_pc = conta_criada(&servidor, &pc).await;
        conta_pc.entrar(EMAIL, SENHA).await.unwrap();
        let nb = Casa::com_identidade(7);
        let conta_nb = nb.conta(&servidor, "notebook");
        conta_nb.entrar(EMAIL, SENHA).await.unwrap();

        let mut agenda_pc = Agenda::abrir(pc.arquivo("agenda")).unwrap();
        agenda_pc.adicionar_amigo(maria(), "Maria").unwrap();
        assert!(agenda_pc.lembrar_repasse(maria(), true, 1_000).unwrap());
        drop(agenda_pc);
        conta_pc
            .sincronizar(&mut fontes(&pc, "PC", Vec::new()))
            .await
            .unwrap();

        conta_nb
            .sincronizar(&mut fontes(&nb, "notebook", Vec::new()))
            .await
            .unwrap();
        let agenda_nb = Agenda::abrir(nb.arquivo("agenda")).unwrap();
        let lembranca = agenda_nb.buscar(&maria()).and_then(|c| c.repasse);
        assert_eq!(
            lembranca.map(|l| l.repassa),
            Some(true),
            "o notebook não ficou sabendo que a Maria é ponte"
        );
        assert_eq!(
            agenda_nb.amigos_que_repassam().len(),
            1,
            "a Maria tem de entrar na busca de pontes do notebook"
        );
        drop(agenda_nb);

        // O notebook fala com a Maria e ela diz que não serve mais: a lembrança
        // dele vale, e uma sincronização não a desfaz.
        let mut agenda_nb = Agenda::abrir(nb.arquivo("agenda")).unwrap();
        assert!(agenda_nb.lembrar_repasse(maria(), false, 2_000).unwrap());
        drop(agenda_nb);
        conta_nb
            .sincronizar(&mut fontes(&nb, "notebook", Vec::new()))
            .await
            .unwrap();
        let agenda_nb = Agenda::abrir(nb.arquivo("agenda")).unwrap();
        assert_eq!(
            agenda_nb
                .buscar(&maria())
                .and_then(|c| c.repasse)
                .map(|l| l.repassa),
            Some(false)
        );
    }

    #[tokio::test]
    async fn quem_ja_tinha_amigos_soma_aos_da_conta() {
        let servidor = Servidor::subir().await;
        let pc = Casa::com_identidade(7);
        let conta_pc = conta_criada(&servidor, &pc).await;
        conta_pc.entrar(EMAIL, SENHA).await.unwrap();
        Agenda::abrir(pc.arquivo("agenda"))
            .unwrap()
            .adicionar_amigo(maria(), "Maria")
            .unwrap();
        conta_pc
            .sincronizar(&mut fontes(&pc, "PC", Vec::new()))
            .await
            .unwrap();

        // O notebook era outra pessoa, com outro amigo: troca e soma.
        let nb = Casa::com_identidade(9);
        let rafa = Codigo::da_chave(&[44; 32]);
        Agenda::abrir(nb.arquivo("agenda"))
            .unwrap()
            .adicionar_amigo(rafa, "Rafa")
            .unwrap();
        let conta_nb = nb.conta(&servidor, "notebook");
        let Entrou::OutraPessoa(troca) = conta_nb.entrar(EMAIL, SENHA).await.unwrap() else {
            panic!("outra pessoa");
        };
        conta_nb.confirmar_troca(troca).unwrap();
        conta_nb
            .sincronizar(&mut fontes(&nb, "notebook", Vec::new()))
            .await
            .unwrap();
        let mut nomes: Vec<_> = amigos(&nb).into_iter().filter_map(|(_, n)| n).collect();
        nomes.sort();
        assert_eq!(nomes, ["Maria", "Rafa"]);
        conta_pc
            .sincronizar(&mut fontes(&pc, "PC", Vec::new()))
            .await
            .unwrap();
        let mut nomes: Vec<_> = amigos(&pc).into_iter().filter_map(|(_, n)| n).collect();
        nomes.sort();
        assert_eq!(nomes, ["Maria", "Rafa"]);
    }

    /// **O banner da VPS chega ao aparelho novo antes da primeira entrada**
    /// (relato do dono de 05/12, app 2.0.4 no Mac e no Windows: «tem que
    /// entrar a primeira vez para ele puxar»), contra o serviço de contas de
    /// verdade, com o teste no papel da frota.
    ///
    /// O PC entrou no servidor da VPS (pelo convite de dono: a impressão está
    /// guardada) e sincronizou. O notebook entra na conta: o servidor chega à
    /// lista dele **com a impressão**, e por ela com o código (antes chegava
    /// só com o endereço, sem código, e nada o casava com a VPS). A frota leva
    /// a aparência real ao serviço, e o notebook a traz para o cartão: o
    /// banner, o ícone animado, o ícone e o nome, sem nunca ter entrado.
    #[tokio::test]
    async fn o_banner_da_vps_chega_ao_aparelho_novo_antes_da_primeira_entrada() {
        let servidor = Servidor::subir_com_frota().await;
        let pc = Casa::com_identidade(7);
        let conta_pc = conta_criada(&servidor, &pc).await;
        conta_pc.entrar(EMAIL, SENHA).await.unwrap();

        let impressao = "ab".repeat(32);
        let codigo =
            seele_proto::codigo_do_servidor::CodigoDoServidor::da_impressao_hex(&impressao)
                .unwrap()
                .to_string();
        let alvo = "216.238.100.11:9000";
        let mut conhecidos = Conhecidos::abrir(pc.arquivo("conhecidos")).unwrap();
        conhecidos.registrar(alvo, "ana", None).unwrap();
        conhecidos
            .anotar_caminhos(alvo, &[], None, Some(&impressao))
            .unwrap();
        conhecidos
            .anotar_aparencia(alvo, Some("esquiz0boys"), None)
            .unwrap();
        conta_pc
            .sincronizar(&mut fontes(&pc, "PC da sala", Vec::new()))
            .await
            .unwrap();

        let nb = Casa::com_identidade(7);
        let conta_nb = nb.conta(&servidor, "notebook");
        conta_nb.entrar(EMAIL, SENHA).await.unwrap();
        conta_nb
            .sincronizar(&mut fontes(&nb, "notebook", Vec::new()))
            .await
            .unwrap();
        let chegou = Conhecidos::abrir(nb.arquivo("conhecidos")).unwrap();
        let entrada = chegou.buscar(alvo).expect("o servidor chega pela conta");
        assert_eq!(
            entrada.codigo.as_deref(),
            Some(codigo.as_str()),
            "o servidor da conta chega com a impressão, e por ela com o código"
        );
        assert!(
            !entrada.tem_banner,
            "sem a aparência real, ainda sem banner"
        );

        // A frota: o servidor na VPS desta conta, as imagens e a aparência.
        let titular = frota::hex(
            ed25519_dalek::SigningKey::from_bytes(&[7; 32])
                .verifying_key()
                .as_bytes(),
        );
        let id = "0123456789abcdef0123456789abcdef";
        let r = frota::pedir(
            &servidor,
            "PUT",
            &format!("/interno/v1/servidores-na-vps/{id}"),
            serde_json::to_vec(&serde_json::json!({
                "conta_titular": titular, "codigo_do_servidor": codigo,
                "host_da_frota": "sao-1", "estado": "no_ar",
                "bancado_por": { "assinatura_de": titular },
            }))
            .unwrap(),
        )
        .await;
        assert_eq!(r, 204);
        let banner = frota::gif(300, 100, 1);
        let animado = frota::gif(64, 64, 2);
        for bytes in [&banner, &animado] {
            let caminho = format!("/interno/v1/imagens-de-servidor/{}", frota::sha(bytes));
            assert_eq!(
                frota::pedir(&servidor, "PUT", &caminho, bytes.clone()).await,
                204
            );
        }
        let imagem = |bytes: &[u8]| serde_json::json!({ "sha256": frota::sha(bytes), "tipo": "image/gif", "bytes": bytes.len() });
        let r = frota::pedir(
            &servidor,
            "PUT",
            &format!("/interno/v1/servidores-na-vps/{id}/aparencia-atual"),
            serde_json::to_vec(&serde_json::json!({
                "nome": "esquiz0boys", "icone": null,
                "icone_animado": imagem(&animado), "banner": imagem(&banner),
            }))
            .unwrap(),
        )
        .await;
        assert_eq!(r, 204);

        let mudaram = conta_nb
            .trazer_aparencias_da_vps(&nb.arquivo("conhecidos"))
            .await
            .unwrap();
        assert_eq!(mudaram, vec![alvo.to_owned()]);
        let depois = Conhecidos::abrir(nb.arquivo("conhecidos")).unwrap();
        let entrada = depois.buscar(alvo).unwrap();
        assert!(entrada.tem_banner && entrada.tem_icone_animado);
        assert_eq!(depois.banner(alvo).as_deref(), Some(banner.as_slice()));
        assert_eq!(
            depois.icone_animado(alvo).as_deref(),
            Some(animado.as_slice())
        );

        // Quem não é titular (outra conta) não vê os servidores da VPS desta.
        let outra = Casa::com_identidade(8);
        let conta_outra = outra.conta(&servidor, "outro");
        conta_outra.criar("bia@exemplo.com", SENHA).await.unwrap();
        let link = servidor.link_de_confirmacao("bia@exemplo.com").await;
        conta_outra.confirmar(&link).await.unwrap();
        conta_outra.entrar("bia@exemplo.com", SENHA).await.unwrap();
        assert!(conta_outra.servidores_na_vps().await.unwrap().is_empty());
        assert!(conta_outra
            .imagem_do_servidor_na_vps(id, &frota::sha(&banner))
            .await
            .is_err());
    }

    /// **O produtor da bancada `banner-antes.cjs`** (ignorado por padrão): o
    /// mesmo roteiro, contra o serviço de contas de verdade, com dois
    /// servidores no PC — o da VPS (cego, com a aparência real nas contas) e
    /// um hospedado em casa (não cego, sem servidor na VPS) —, e o que o
    /// notebook tem em cada fase gravado em `SEELE_BANCADA_SAIDA/fases.json`:
    /// `antes` (a lista que chegou pela conta), `depois` (a aparência real
    /// trazida) e `trocado` (o dono trocou o banner pelo painel). A bancada
    /// desenha a tela inicial com estas listas e estas imagens, e põe na
    /// pasta, antes, `banner-1.gif`, `banner-2.gif` e `icone-animado.gif`.
    ///
    /// ```text
    /// SEELE_BANCADA_SAIDA=/tmp/x cargo test -p seele-core --test conta_no_aparelho \
    ///   bancada_banner_antes -- --ignored
    /// ```
    #[tokio::test]
    #[ignore = "produz os dados da bancada banner-antes.cjs (SEELE_BANCADA_SAIDA)"]
    async fn bancada_banner_antes() {
        let saida = std::path::PathBuf::from(
            std::env::var("SEELE_BANCADA_SAIDA").expect("SEELE_BANCADA_SAIDA"),
        );
        std::fs::create_dir_all(&saida).unwrap();
        let servidor = Servidor::subir_com_frota().await;
        let pc = Casa::com_identidade(7);
        let conta_pc = conta_criada(&servidor, &pc).await;
        conta_pc.entrar(EMAIL, SENHA).await.unwrap();

        let impressao_vps = "ab".repeat(32);
        let codigo_vps =
            seele_proto::codigo_do_servidor::CodigoDoServidor::da_impressao_hex(&impressao_vps)
                .unwrap()
                .to_string();
        let impressao_casa = "cd".repeat(32);
        let (vps, casa) = ("216.238.100.11:9000", "192.168.0.39:8383");
        let png = std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../apps/seele-app/icons/32x32.png"),
        )
        .unwrap();
        let mut conhecidos = Conhecidos::abrir(pc.arquivo("conhecidos")).unwrap();
        for (alvo, impressao, nome) in [
            (vps, &impressao_vps, "esquiz0boys"),
            (casa, &impressao_casa, "Casa do Alex"),
        ] {
            conhecidos.registrar(alvo, "Alex", None).unwrap();
            conhecidos
                .anotar_caminhos(alvo, &[], None, Some(impressao))
                .unwrap();
            conhecidos
                .anotar_aparencia(alvo, Some(nome), Some(&png))
                .unwrap();
        }
        conta_pc
            .sincronizar(&mut fontes(&pc, "PC da sala", Vec::new()))
            .await
            .unwrap();

        let nb = Casa::com_identidade(7);
        let conta_nb = nb.conta(&servidor, "notebook");
        conta_nb.entrar(EMAIL, SENHA).await.unwrap();
        conta_nb
            .sincronizar(&mut fontes(&nb, "notebook", Vec::new()))
            .await
            .unwrap();

        let titular = frota::hex(
            ed25519_dalek::SigningKey::from_bytes(&[7; 32])
                .verifying_key()
                .as_bytes(),
        );
        let id = "0123456789abcdef0123456789abcdef";
        let corpo = serde_json::json!({
            "conta_titular": titular, "codigo_do_servidor": codigo_vps,
            "host_da_frota": "sao-1", "estado": "no_ar",
            "bancado_por": { "assinatura_de": titular },
        });
        let caminho = format!("/interno/v1/servidores-na-vps/{id}");
        assert_eq!(
            frota::pedir(
                &servidor,
                "PUT",
                &caminho,
                serde_json::to_vec(&corpo).unwrap()
            )
            .await,
            204
        );
        // As imagens são da bancada (GIFs de verdade, animados), postas por ela
        // na mesma pasta.
        let banners = saida.clone();
        let gravar_aparencia = |banner: Vec<u8>, animado: Vec<u8>| {
            let servidor = &servidor;
            async move {
                for bytes in [&banner, &animado] {
                    let caminho = format!("/interno/v1/imagens-de-servidor/{}", frota::sha(bytes));
                    assert_eq!(
                        frota::pedir(servidor, "PUT", &caminho, bytes.clone()).await,
                        204
                    );
                }
                let imagem = |bytes: &[u8]| serde_json::json!({ "sha256": frota::sha(bytes), "tipo": "image/gif", "bytes": bytes.len() });
                let corpo = serde_json::json!({
                    "nome": "esquiz0boys", "icone": null,
                    "icone_animado": imagem(&animado), "banner": imagem(&banner),
                });
                let caminho = format!("/interno/v1/servidores-na-vps/{id}/aparencia-atual");
                assert_eq!(
                    frota::pedir(
                        servidor,
                        "PUT",
                        &caminho,
                        serde_json::to_vec(&corpo).unwrap()
                    )
                    .await,
                    204
                );
            }
        };
        let ler = |nome: &str| std::fs::read(banners.join(nome)).unwrap();

        let caminho_nb = nb.arquivo("conhecidos");
        let fase = |mudaram: Vec<String>| {
            let lista = Conhecidos::abrir(caminho_nb.clone()).unwrap();
            let data = |bytes: Option<Vec<u8>>| {
                bytes.map(|b| {
                    format!(
                        "data:image/gif;base64,{}",
                        base64::Engine::encode(&base64::engine::general_purpose::STANDARD, b)
                    )
                })
            };
            serde_json::json!({
                "mudaram": mudaram,
                "conhecidos": lista.listar(),
                "banners": { vps: data(lista.banner(vps)), casa: data(lista.banner(casa)) },
                "animados": { vps: data(lista.icone_animado(vps)), casa: data(lista.icone_animado(casa)) },
            })
        };
        let antes = fase(Vec::new());
        gravar_aparencia(ler("banner-1.gif"), ler("icone-animado.gif")).await;
        let mudaram = conta_nb
            .trazer_aparencias_da_vps(&caminho_nb)
            .await
            .unwrap();
        assert_eq!(mudaram, vec![vps.to_owned()]);
        let depois = fase(mudaram);
        gravar_aparencia(ler("banner-2.gif"), ler("icone-animado.gif")).await;
        let mudaram = conta_nb
            .trazer_aparencias_da_vps(&caminho_nb)
            .await
            .unwrap();
        assert_eq!(mudaram, vec![vps.to_owned()]);
        let trocado = fase(mudaram);
        std::fs::write(
            saida.join("fases.json"),
            serde_json::to_vec_pretty(&serde_json::json!({
                "antes": antes, "depois": depois, "trocado": trocado,
            }))
            .unwrap(),
        )
        .unwrap();
    }
}

/// **O perfil inteiro na conta** (desde a 2.0.2): os textos e a foto e a capa
/// saem de um aparelho e chegam iguais ao outro, as imagens pelo cofre.
mod perfil_completo {
    use super::*;
    use seele_conta::imagens::sha256_hex;
    use seele_core::conta::listas::{Imagem, PerfilCompleto};
    use seele_core::conta::sincronia::FontesDaLinha;

    const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 1, 2, 3, 4];
    const GIF: &[u8] = b"GIF89a\x01\x00\x01\x00\x00\x00\x00;";
    const WEBP: &[u8] = b"RIFF\x0c\x00\x00\x00WEBPVP8 ";

    /// A pasta das imagens do perfil padrão de uma casa.
    fn pasta(casa: &Casa) -> PathBuf {
        casa.arquivo("perfil-padrao").join("imagens")
    }

    /// Guarda a imagem na pasta, pelo sha256, e devolve a referência sem id
    /// (como o app a monta do perfil padrão).
    fn guardada(casa: &Casa, bytes: &[u8], tipo: &str) -> Imagem {
        let sha256 = sha256_hex(bytes);
        std::fs::create_dir_all(pasta(casa)).unwrap();
        std::fs::write(pasta(casa).join(&sha256), bytes).unwrap();
        Imagem {
            id: String::new(),
            tipo: tipo.to_owned(),
            bytes: bytes.len() as u32,
            sha256,
        }
    }

    fn perfil(foto: Option<Imagem>, capa: Option<Imagem>) -> PerfilCompleto {
        PerfilCompleto {
            revisao: 7,
            nome_exibido: "Ana".to_owned(),
            pronomes: "ela/dela".to_owned(),
            status: "no ar".to_owned(),
            bio: "um\ndois".to_owned(),
            cor: "#b48cff".to_owned(),
            efeito: "Brilho".to_owned(),
            foto,
            capa,
        }
    }

    fn fontes(casa: &Casa, aparelho: &str, perfil: Option<PerfilCompleto>) -> FontesDaLinha {
        FontesDaLinha::nova(casa.caminho(), aparelho).com_perfil_completo(perfil, pasta(casa))
    }

    async fn imagens_no_cofre(conta: &Conta) -> Vec<String> {
        let exportado: serde_json::Value =
            serde_json::from_str(&conta.exportar().await.unwrap()).unwrap();
        exportado["imagens"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["id"].as_str().unwrap().to_owned())
            .collect()
    }

    async fn dois_aparelhos(servidor: &Servidor) -> (Casa, Conta, Casa, Conta) {
        let pc = Casa::com_identidade(7);
        let conta_pc = conta_criada(servidor, &pc).await;
        conta_pc.entrar(EMAIL, SENHA).await.unwrap();
        let nb = Casa::com_identidade(7);
        let conta_nb = nb.conta(servidor, "notebook");
        conta_nb.entrar(EMAIL, SENHA).await.unwrap();
        (pc, conta_pc, nb, conta_nb)
    }

    #[tokio::test]
    async fn o_perfil_com_foto_e_capa_sai_de_um_aparelho_e_chega_igual_ao_outro() {
        let servidor = Servidor::subir().await;
        let (pc, conta_pc, nb, conta_nb) = dois_aparelhos(&servidor).await;

        // O PC salvou o perfil padrão com foto e capa.
        let daqui = perfil(
            Some(guardada(&pc, PNG, "image/png")),
            Some(guardada(&pc, GIF, "image/gif")),
        );
        let feito = conta_pc
            .sincronizar(&mut fontes(&pc, "PC", Some(daqui.clone())))
            .await
            .unwrap();
        assert_eq!(feito.levou, 1, "{feito:?}");
        assert_eq!(feito.perfil_falhou, None);
        assert_eq!(imagens_no_cofre(&conta_pc).await.len(), 2);

        // O notebook nunca salvou um perfil: não leva nada, e recebe tudo.
        let feito = conta_nb
            .sincronizar(&mut fontes(&nb, "notebook", None))
            .await
            .unwrap();
        assert_eq!(feito.levou, 0, "o notebook levou um perfil que não tinha");
        let chegou = feito.perfil_completo.expect("o perfil inteiro chegou");
        assert!(chegou.mesmo_conteudo(&daqui), "{chegou:?}");
        assert_eq!(chegou.revisao, 1, "a revisão é a da conta");
        assert!(chegou
            .imagens()
            .all(|i| seele_conta::imagens::id_valido(&i.id)));
        for bytes in [PNG, GIF] {
            assert_eq!(
                std::fs::read(pasta(&nb).join(sha256_hex(bytes))).unwrap(),
                bytes,
                "a imagem não chegou igual"
            );
        }
        // Aplicado o perfil, a próxima rodada não muda nada.
        let feito = conta_nb
            .sincronizar(&mut fontes(&nb, "notebook", Some(chegou.clone())))
            .await
            .unwrap();
        assert_eq!((feito.trouxe, feito.levou), (0, 0), "{feito:?}");

        // O notebook troca a capa: a nova sobe, a velha sai do cofre, e o PC
        // baixa só a nova (a foto ele já tem).
        let mut trocado = chegou.clone();
        trocado.capa = Some(guardada(&nb, WEBP, "image/webp"));
        trocado.bio = "trocada no notebook".to_owned();
        let feito = conta_nb
            .sincronizar(&mut fontes(&nb, "notebook", Some(trocado.clone())))
            .await
            .unwrap();
        assert_eq!(feito.levou, 1, "{feito:?}");
        let no_cofre = imagens_no_cofre(&conta_nb).await;
        assert_eq!(
            no_cofre.len(),
            2,
            "a capa velha ficou no cofre: {no_cofre:?}"
        );
        let feito = conta_pc
            .sincronizar(&mut fontes(&pc, "PC", Some(daqui)))
            .await
            .unwrap();
        let no_pc = feito.perfil_completo.expect("a troca chegou ao PC");
        assert!(no_pc.mesmo_conteudo(&trocado));
        assert_eq!(no_pc.revisao, 2);
        assert_eq!(
            feito.levou, 0,
            "o PC regravou o perfil que acabou de receber"
        );
        assert_eq!(
            std::fs::read(pasta(&pc).join(sha256_hex(WEBP))).unwrap(),
            WEBP
        );
    }

    /// **Sem espaço no cofre, o perfil espera e o resto segue**: a falha é
    /// dita, nada fica pela metade (nem item sem imagem, nem imagem solta).
    #[tokio::test]
    async fn sem_espaco_no_cofre_o_perfil_fica_para_depois_e_o_resto_sobe() {
        let servidor = Servidor::subir_com(Limites {
            bytes_de_imagens_por_conta: 50,
            ..Limites::padrao()
        })
        .await;
        let (pc, conta_pc, _nb, _conta_nb) = dois_aparelhos(&servidor).await;
        seele_core::agenda::Agenda::abrir(pc.arquivo("agenda"))
            .unwrap()
            .adicionar_amigo(seele_core::Codigo::da_chave(&[33; 32]), "Maria")
            .unwrap();
        let mut grande = PNG.to_vec();
        grande.resize(200, 0);
        let daqui = perfil(Some(guardada(&pc, &grande, "image/png")), None);
        let feito = conta_pc
            .sincronizar(&mut fontes(&pc, "PC", Some(daqui)))
            .await
            .unwrap();
        assert_eq!(feito.perfil_falhou.as_deref(), Some("cota"));
        assert_eq!(feito.levou, 1, "a amiga não subiu: {feito:?}");
        assert!(imagens_no_cofre(&conta_pc).await.is_empty());
    }

    /// **Uma imagem mexida no cofre não entra**: o perfil chega, e a imagem que
    /// não é a do sha256 dele fica de fora.
    #[tokio::test]
    async fn uma_imagem_que_nao_confere_com_o_sha256_fica_de_fora() {
        let servidor = Servidor::subir().await;
        let (pc, conta_pc, nb, conta_nb) = dois_aparelhos(&servidor).await;
        let daqui = perfil(Some(guardada(&pc, PNG, "image/png")), None);
        conta_pc
            .sincronizar(&mut fontes(&pc, "PC", Some(daqui)))
            .await
            .unwrap();
        // Troca os bytes guardados no cofre pelos de outra imagem da mesma conta.
        let banco = rusqlite::Connection::open(&servidor.servico.config().banco).unwrap();
        let chave = seele_conta::imagens::ChaveDasImagens::da_identidade(&[7; 32]);
        struct Zeros;
        impl seele_conta::Aleatorio for Zeros {
            fn preencher(&mut self, destino: &mut [u8]) {
                destino.fill(0);
            }
        }
        let outra = seele_conta::imagens::selar(&chave, "image/gif", GIF, &mut Zeros).unwrap();
        banco
            .execute("UPDATE imagens SET cifrado = ?1", [outra.cifrado])
            .unwrap();
        let feito = conta_nb
            .sincronizar(&mut fontes(&nb, "notebook", None))
            .await
            .unwrap();
        assert!(feito.perfil_completo.is_some());
        assert!(!pasta(&nb).join(sha256_hex(GIF)).exists());
        assert!(!pasta(&nb).join(sha256_hex(PNG)).exists());
    }

    /// **Um app 2.0.1 só conhece o `perfil` antigo** e o regrava com o nome:
    /// o item inteiro fica como estava (ninguém o apaga), e o nome novo, mais
    /// novo que ele, volta para a casca aplicar por cima. Quando os dois mudam
    /// juntos (o mesmo aparelho 2.0.2), vale o inteiro.
    #[tokio::test]
    async fn o_nome_trocado_por_um_app_2_0_1_vale_por_cima_do_perfil_inteiro() {
        use seele_core::conta::listas::Perfil;
        let servidor = Servidor::subir().await;
        let (pc, conta_pc, nb, conta_nb) = dois_aparelhos(&servidor).await;
        let nome = |n: &str| {
            Some(Perfil {
                nome: Some(n.to_owned()),
                avatar: None,
                banner: None,
            })
        };
        let daqui = perfil(Some(guardada(&pc, PNG, "image/png")), None);
        conta_pc
            .sincronizar(&mut fontes(&pc, "PC", Some(daqui.clone())).com_perfil(nome("Ana")))
            .await
            .unwrap();
        // O notebook faz as vezes do 2.0.1: o perfil antigo, e nada do inteiro.
        let como_2_0_1 = || FontesDaLinha::nova(nb.caminho(), "notebook 2.0.1");
        let feito = conta_nb
            .sincronizar(&mut como_2_0_1().com_perfil(nome("Ana")))
            .await
            .unwrap();
        assert_eq!(feito.levou, 0);
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        let feito = conta_nb
            .sincronizar(&mut como_2_0_1().com_perfil(nome("Ana Maria")))
            .await
            .unwrap();
        assert_eq!(feito.levou, 1, "{feito:?}");

        let feito = conta_pc
            .sincronizar(&mut fontes(&pc, "PC", Some(daqui.clone())).com_perfil(nome("Ana")))
            .await
            .unwrap();
        assert_eq!(
            feito.perfil.and_then(|p| p.nome).as_deref(),
            Some("Ana Maria"),
            "o nome do 2.0.1 não chegou"
        );
        assert_eq!(feito.perfil_completo, None, "o inteiro não mudou");
        assert!(
            !imagens_no_cofre(&conta_pc).await.is_empty(),
            "o 2.0.1 apagou a foto"
        );
    }
}

/// O papel da frota nas rotas `/interno/` do serviço de contas: a assinatura
/// Ed25519 do contrato (`seele_contas::interno`).
mod frota {
    use super::Servidor;
    use ed25519_dalek::{Signer as _, SigningKey};
    use sha2::{Digest as _, Sha256};

    pub(super) fn chave() -> SigningKey {
        SigningKey::from_bytes(&[33; 32])
    }

    pub(super) fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    pub(super) fn sha(bytes: &[u8]) -> String {
        hex(&Sha256::digest(bytes))
    }

    /// Um GIF de verdade, `largura`×`altura`, com uma cor que muda por `cor`.
    pub(super) fn gif(largura: u16, altura: u16, cor: u8) -> Vec<u8> {
        let mut g = b"GIF89a".to_vec();
        g.extend_from_slice(&largura.to_le_bytes());
        g.extend_from_slice(&altura.to_le_bytes());
        g.extend_from_slice(&[0x80, 0, 0, cor, 0x40, 0x80, 0xff, 0xff, 0xff]);
        g.extend_from_slice(b",\x00\x00\x00\x00");
        g.extend_from_slice(&largura.to_le_bytes());
        g.extend_from_slice(&altura.to_le_bytes());
        g.extend_from_slice(b"\x00\x02\x02D\x01\x00;");
        g
    }

    /// Um pedido assinado como a frota assina; devolve o status.
    pub(super) async fn pedir(
        servidor: &Servidor,
        metodo: &str,
        caminho: &str,
        corpo: Vec<u8>,
    ) -> u16 {
        let carimbo = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs()
            .to_string();
        let mut mensagem = b"seele/frota/interno/v1\n".to_vec();
        for parte in [metodo.as_bytes(), caminho.as_bytes(), carimbo.as_bytes()] {
            mensagem.extend_from_slice(parte);
            mensagem.push(b'\n');
        }
        mensagem.extend_from_slice(&Sha256::digest(&corpo));
        let assinatura = base64::Engine::encode(
            &base64::engine::general_purpose::URL_SAFE_NO_PAD,
            chave().sign(&mensagem).to_bytes(),
        );
        reqwest::Client::new()
            .request(
                metodo.parse().unwrap(),
                format!("{}{caminho}", servidor.url),
            )
            .header("Seele-Frota-Carimbo", carimbo)
            .header("Seele-Frota-Assinatura", assinatura)
            .body(corpo)
            .send()
            .await
            .unwrap()
            .status()
            .as_u16()
    }
}
