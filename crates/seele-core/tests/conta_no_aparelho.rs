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
        let pasta = tempfile::tempdir().unwrap();
        let correio = CorreioMemoria::default();
        let config = Config {
            banco: pasta.path().join("contas.db"),
            url_publica: "https://contas.exemplo".to_owned(),
            argon: ParametrosArgon::para_teste(),
            confiar_proxy: false,
            limites: Limites::padrao(),
            origens: Vec::new(),
            premium_ligado: false,
            plataforma: seele_contas::Plataforma::default(),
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
}
