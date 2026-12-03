//! A agenda: os códigos com quem esta máquina já falou.
//!
//! Spec de 23/09, «"SEU CÓDIGO" e a agenda». Chaveada pelo código, e não pelo
//! endereço: o código é o «número de telefone», e um endereço muda quando a
//! pessoa troca de rede.
//!
//! # Conveniência, e não segurança
//!
//! O mesmo raciocínio de [`crate::conhecidos`]. A chave inteira de quem já
//! ligou fica no arquivo de pins, sob `@CÓDIGO`, e é ela que decide se quem
//! atendeu é quem diz ser. Esta lista só lembra como **eu** chamo a pessoa,
//! que apelido ela usou da última vez, quando foi e se está bloqueada. Apagar
//! este arquivo desbloqueia todo mundo e esquece os nomes, e não enfraquece
//! conexão nenhuma.
//!
//! # Formato
//!
//! Uma linha por código, campos separados por tabulação:
//!
//! ```text
//! K9P2-CSM7-NBFR-AYQ3 <TAB> Rafa <TAB> rafa <TAB> 1738000000 <TAB> recebi <TAB> 0 <TAB> 1
//! ```
//!
//! código, o nome que eu dei, o apelido visto, a última ligação, a direção, o
//! bloqueio e, desde a 0.17, se é amigo. Desde o alcance (01/12/2026), mais
//! duas: o que o amigo disse da última vez sobre ser ponte (`1`, `0` ou
//! vazio) e quando disse. Texto, porque alguém vai querer
//! editar à mão. Colunas novas vão sempre no fim: uma linha de antes de uma
//! coluna a lê vazia (a de amigo, como `false`).
//!
//! # Amigos
//!
//! **Só a pessoa faz um amigo** ([`Agenda::adicionar_amigo`]). Uma ligação
//! ([`Agenda::anotar_ligacao`]), perdida, recebida ou feita, nunca marca nem
//! desmarca, e nunca troca o nome que eu dei. Tirar dos amigos
//! ([`Agenda::tirar_dos_amigos`]) só desmarca: a linha, o nome, o histórico e
//! o bloqueio ficam, e o pin `@CÓDIGO` do arquivo de conhecidos, que é o que
//! prova quem a pessoa é, não é tocado por nada daqui.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use seele_proto::codigo::Codigo;

/// Para que lado foi a última ligação.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direcao {
    /// Eu liguei.
    Liguei,
    /// Ligaram, e eu atendi.
    Recebi,
    /// Ligaram, e ninguém atendeu: a «chamada perdida» da spec.
    Perdida,
}

impl Direcao {
    fn texto(self) -> &'static str {
        match self {
            Self::Liguei => "liguei",
            Self::Recebi => "recebi",
            Self::Perdida => "perdida",
        }
    }

    fn ler(texto: &str) -> Option<Self> {
        match texto {
            "liguei" => Some(Self::Liguei),
            "recebi" => Some(Self::Recebi),
            "perdida" => Some(Self::Perdida),
            _ => None,
        }
    }
}

/// O que um amigo disse, da última vez, sobre deixar o PC dele servir de
/// ponte (desenho de alcance, decisão 8): é só entre os lembrados como ponte
/// que quem liga procura, no aperto, e nunca na lista inteira.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LembrancaDoRepasse {
    /// Se ele disse que repassa.
    pub repassa: bool,
    /// Quando disse, em segundos desde a época.
    pub quando: i64,
}

/// Uma pessoa da agenda.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contato {
    /// O código: a única coisa desta linha que é prova.
    pub codigo: Codigo,
    /// Como eu chamo esta pessoa. Nunca trocado pelo que veio do outro lado.
    pub nome: Option<String>,
    /// O apelido que ela usou da última vez: o que **ela** diz.
    pub apelido: Option<String>,
    /// A última ligação, em segundos desde a época.
    pub visto_em: Option<i64>,
    /// Para que lado foi a última ligação.
    pub direcao: Option<Direcao>,
    /// Se as ligações dela são recusadas sem tocar.
    pub bloqueado: bool,
    /// Se eu a pus na lista de amigos. Só a pessoa marca: uma ligação não.
    pub amigo: bool,
    /// O que ela disse da última vez sobre ser ponte. `None`: nunca disse
    /// (ou é de antes da lembrança).
    pub repasse: Option<LembrancaDoRepasse>,
}

/// A agenda, em disco.
#[derive(Debug, Clone)]
pub struct Agenda {
    caminho: PathBuf,
    contatos: Vec<Contato>,
}

impl Agenda {
    /// Lê a agenda, ou começa uma vazia.
    ///
    /// Uma linha ilegível é pulada: isto é conveniência, e recusar abrir o app
    /// por uma agenda corrompida seria a troca errada. O mesmo vale para um
    /// código com o verificador errado, que é uma linha editada à mão.
    ///
    /// # Errors
    ///
    /// Falha se o diretório não puder ser criado ou não houver cópia válida dos dados existentes.
    pub fn abrir(caminho: PathBuf) -> Result<Self> {
        if let Some(pai) = caminho.parent() {
            std::fs::create_dir_all(pai)
                .with_context(|| format!("não consegui criar {}", pai.display()))?;
        }
        let contatos = ler(&caminho)?;
        Ok(Self { caminho, contatos })
    }

    /// Todos, na ordem do arquivo. A casca ordena pelo que quiser mostrar.
    #[must_use]
    pub fn listar(&self) -> &[Contato] {
        &self.contatos
    }

    /// A pessoa deste código, se ela está na agenda.
    #[must_use]
    pub fn buscar(&self, codigo: &Codigo) -> Option<&Contato> {
        self.contatos
            .iter()
            .find(|contato| contato.codigo == *codigo)
    }

    /// Anota uma ligação: o apelido que veio, quando e para que lado.
    ///
    /// # Errors
    ///
    /// Falha se o arquivo não puder ser gravado.
    pub fn anotar_ligacao(
        &mut self,
        codigo: Codigo,
        apelido: &str,
        direcao: Direcao,
        quando: i64,
    ) -> Result<()> {
        let apelido = Some(limpo(apelido)).filter(|a| !a.is_empty());
        self.mudar(codigo, |contato| {
            contato.apelido = apelido;
            contato.visto_em = Some(quando);
            contato.direcao = Some(direcao);
        })
    }

    /// Dá um nome a uma pessoa. Um nome vazio tira o nome.
    ///
    /// # Errors
    ///
    /// Falha se o arquivo não puder ser gravado.
    pub fn dar_nome(&mut self, codigo: Codigo, nome: &str) -> Result<()> {
        let nome = Some(limpo(nome)).filter(|n| !n.is_empty());
        self.mudar(codigo, |contato| contato.nome = nome)
    }

    /// Bloqueia ou desbloqueia. Bloquear quem nunca ligou cria a linha.
    ///
    /// # Errors
    ///
    /// Falha se o arquivo não puder ser gravado.
    pub fn bloquear(&mut self, codigo: Codigo, bloqueado: bool) -> Result<()> {
        self.mudar(codigo, |contato| contato.bloqueado = bloqueado)
    }

    /// Põe na lista de amigos, e grava o nome que veio. Um nome vazio mantém
    /// o que já havia. Quem nunca ligou ganha a linha.
    ///
    /// # Errors
    ///
    /// Falha se o arquivo não puder ser gravado.
    pub fn adicionar_amigo(&mut self, codigo: Codigo, nome: &str) -> Result<()> {
        let nome = Some(limpo(nome)).filter(|n| !n.is_empty());
        self.mudar(codigo, |contato| {
            contato.amigo = true;
            if nome.is_some() {
                contato.nome = nome;
            }
        })
    }

    /// Tira da lista de amigos, e **só** isso: a linha, o nome, o apelido, o
    /// histórico e o bloqueio ficam.
    ///
    /// # Errors
    ///
    /// Falha se o arquivo não puder ser gravado.
    pub fn tirar_dos_amigos(&mut self, codigo: Codigo) -> Result<()> {
        self.mudar(codigo, |contato| contato.amigo = false)
    }

    /// Os amigos, na ordem do arquivo.
    pub fn amigos(&self) -> impl Iterator<Item = &Contato> {
        self.contatos.iter().filter(|contato| contato.amigo)
    }

    /// Guarda o que este código disse sobre ser ponte, numa conversa (desenho
    /// de alcance, decisão 8). **Só para amigos**: o que um desconhecido diz
    /// não cria linha nem muda nada (`Ok(false)`). Uma lembrança mais velha que
    /// a guardada não a troca.
    ///
    /// # Errors
    ///
    /// Falha se o arquivo não puder ser gravado.
    pub fn lembrar_repasse(&mut self, codigo: Codigo, repassa: bool, quando: i64) -> Result<bool> {
        let amigo_mais_novo = self.buscar(&codigo).is_some_and(|contato| {
            contato.amigo && contato.repasse.is_none_or(|velha| velha.quando <= quando)
        });
        if !amigo_mais_novo {
            return Ok(false);
        }
        self.mudar(codigo, |contato| {
            contato.repasse = Some(LembrancaDoRepasse { repassa, quando });
        })?;
        Ok(true)
    }

    /// Os amigos lembrados como ponte, do que disse mais recentemente para o
    /// mais antigo: os únicos que quem liga procura no aperto.
    #[must_use]
    pub fn amigos_que_repassam(&self) -> Vec<&Contato> {
        let mut lembrados: Vec<&Contato> = self
            .amigos()
            .filter(|contato| contato.repasse.is_some_and(|l| l.repassa) && !contato.bloqueado)
            .collect();
        lembrados.sort_by_key(|contato| std::cmp::Reverse(contato.repasse.map(|l| l.quando)));
        lembrados
    }

    /// Os códigos bloqueados: a lista que a campainha da sala lê.
    #[must_use]
    pub fn bloqueados(&self) -> Vec<Codigo> {
        self.contatos
            .iter()
            .filter(|contato| contato.bloqueado)
            .map(|contato| contato.codigo)
            .collect()
    }

    /// Muda a linha deste código, criada vazia se não havia, e grava.
    ///
    /// **Sobre o arquivo como ele está, e não sobre o que esta agenda leu ao
    /// abrir.** Quem anota abre a agenda na hora — o toque que termina, o nome
    /// dado, a ligação feita —, e duas abertas antes de qualquer uma gravar
    /// perdiam uma das escritas: a segunda regravava o arquivo com a lista
    /// velha dela. Agora ler, mudar e gravar acontecem sob a trava
    /// ([`crate::conhecidos::travar`]), e a gravação é trocada inteira pelo
    /// `rename` ([`gravar`]).
    fn mudar(&mut self, codigo: Codigo, mudanca: impl FnOnce(&mut Contato)) -> Result<()> {
        let _trava = crate::conhecidos::travar(&self.caminho)?;
        let mut contatos = ler(&self.caminho)
            .with_context(|| format!("não consegui ler {}", self.caminho.display()))?;
        match contatos.iter_mut().find(|c| c.codigo == codigo) {
            Some(contato) => mudanca(contato),
            None => {
                let mut novo = Contato {
                    codigo,
                    nome: None,
                    apelido: None,
                    visto_em: None,
                    direcao: None,
                    bloqueado: false,
                    amigo: false,
                    repasse: None,
                };
                mudanca(&mut novo);
                contatos.push(novo);
            }
        }
        gravar(&self.caminho, &contatos)?;
        self.contatos = contatos;
        Ok(())
    }
}

/// Os contatos do arquivo. Um arquivo que ainda não existe é uma agenda vazia,
/// e uma linha ilegível é pulada — inclusive a que não é UTF-8, sem levar as
/// outras junto.
fn arquivo_valido(bytes: &[u8]) -> bool {
    std::str::from_utf8(bytes).is_ok_and(|texto| {
        texto
            .lines()
            .all(|linha| linha.is_empty() || ler_linha(linha).is_some())
    })
}

fn ler(caminho: &Path) -> std::io::Result<Vec<Contato>> {
    let bytes = crate::arquivo_local::ler(caminho, arquivo_valido)?.unwrap_or_default();
    Ok(String::from_utf8_lossy(&bytes)
        .lines()
        .filter_map(ler_linha)
        .collect())
}

/// Grava a agenda **inteira de uma vez**: num arquivo ao lado, trocado pelo
/// `rename`. Quem lê no meio vê a agenda de antes ou a de depois, e nunca uma
/// pela metade. A sala que sobe lê os [`Agenda::bloqueados`] uma vez e os
/// leva à campainha: lidos pela metade, quem está bloqueado tocaria enquanto
/// ela estivesse no ar.
fn gravar(caminho: &Path, contatos: &[Contato]) -> Result<()> {
    let texto: String = contatos
        .iter()
        .map(|c| {
            // As duas colunas do alcance só saem quando há o que dizer: a
            // linha de quem nunca disse nada sobre ser ponte fica byte a byte
            // a de antes.
            let repasse = c.repasse.map_or_else(String::new, |l| {
                format!("\t{}\t{}", u8::from(l.repassa), l.quando)
            });
            format!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}{}\n",
                c.codigo,
                c.nome.as_deref().unwrap_or(""),
                c.apelido.as_deref().unwrap_or(""),
                c.visto_em.map_or_else(String::new, |v| v.to_string()),
                c.direcao.map_or("", Direcao::texto),
                u8::from(c.bloqueado),
                u8::from(c.amigo),
                repasse,
            )
        })
        .collect();
    crate::arquivo_local::gravar(caminho, texto.as_bytes(), arquivo_valido).map_err(Into::into)
}

/// Uma linha do arquivo, ou nada se ela não se lê.
fn ler_linha(linha: &str) -> Option<Contato> {
    let mut campos = linha.split('\t');
    let codigo = Codigo::ler(campos.next()?).ok()?;
    let texto = |campo: Option<&str>| campo.map(str::to_owned).filter(|t| !t.is_empty());
    let nome = texto(campos.next());
    let apelido = texto(campos.next());
    let visto_em = campos.next().and_then(|v| v.parse().ok());
    let direcao = campos.next().and_then(Direcao::ler);
    let bloqueado = campos.next() == Some("1");
    // A coluna da 0.17: uma linha de antes dela não tem o campo, e não é amigo.
    let amigo = campos.next() == Some("1");
    // As duas do alcance: sem elas (ou fora da forma), nunca disse.
    let repassa = match campos.next() {
        Some("1") => Some(true),
        Some("0") => Some(false),
        _ => None,
    };
    let quando = campos.next().and_then(|q| q.parse().ok());
    let repasse = repassa
        .zip(quando)
        .map(|(repassa, quando)| LembrancaDoRepasse { repassa, quando });
    Some(Contato {
        codigo,
        nome,
        apelido,
        visto_em,
        direcao,
        bloqueado,
        amigo,
        repasse,
    })
}

/// Um texto que cabe numa coluna: todo caractere de controle, tabulação e
/// quebra inclusive, vira espaço. O apelido vem da rede, e um `\n` nele
/// abriria uma linha nova com o que o outro lado quisesse escrever.
fn limpo(texto: &str) -> String {
    texto
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .trim()
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn codigo(n: u8) -> Codigo {
        Codigo::da_chave(&[n; 32])
    }

    /// Um arquivo de agenda numa pasta só deste teste. O `seele-core` não tem
    /// `tempfile`, e `conhecidos.rs` faz o mesmo: o pid e o nome do teste na
    /// pasta, para dois testes em paralelo não se encontrarem.
    fn nova(nome: &str) -> PathBuf {
        let pasta =
            std::env::temp_dir().join(format!("seele-agenda-{}-{nome}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        pasta.join("agenda")
    }

    #[test]
    fn uma_ligacao_anotada_volta_ao_reabrir() {
        let caminho = nova("volta");
        let mut agenda = Agenda::abrir(caminho.clone()).unwrap();
        agenda
            .anotar_ligacao(codigo(2), "rafa", Direcao::Recebi, 1_738_000_000)
            .unwrap();

        let de_novo = Agenda::abrir(caminho).unwrap();
        assert_eq!(
            de_novo.buscar(&codigo(2)),
            Some(&Contato {
                codigo: codigo(2),
                nome: None,
                apelido: Some("rafa".into()),
                visto_em: Some(1_738_000_000),
                direcao: Some(Direcao::Recebi),
                bloqueado: false,
                amigo: false,
                repasse: None,
            }),
            "a ligação anotada não sobreviveu ao reabrir"
        );
    }

    #[test]
    fn o_nome_que_dei_nao_e_trocado_pelo_apelido_que_veio() {
        let caminho = nova("nome");
        let mut agenda = Agenda::abrir(caminho).unwrap();
        agenda.dar_nome(codigo(2), "Rafa da escola").unwrap();
        agenda
            .anotar_ligacao(codigo(2), "outro nome", Direcao::Perdida, 5)
            .unwrap();
        let contato = agenda.buscar(&codigo(2)).unwrap();
        assert_eq!(
            contato.nome.as_deref(),
            Some("Rafa da escola"),
            "o apelido que veio do outro lado trocou o nome que eu dei"
        );
        assert_eq!(contato.apelido.as_deref(), Some("outro nome"));
        assert_eq!(contato.direcao, Some(Direcao::Perdida));
    }

    #[test]
    fn um_apelido_com_tabulacao_ou_quebra_nao_quebra_o_arquivo() {
        let caminho = nova("tabulacao");
        let mut agenda = Agenda::abrir(caminho.clone()).unwrap();
        agenda
            .anotar_ligacao(codigo(2), "a\tb\nc", Direcao::Recebi, 1)
            .unwrap();
        agenda
            .anotar_ligacao(codigo(3), "ok", Direcao::Liguei, 2)
            .unwrap();

        let de_novo = Agenda::abrir(caminho).unwrap();
        assert_eq!(
            de_novo.listar().len(),
            2,
            "um apelido vindo da rede abriu uma linha nova no arquivo"
        );
        assert_eq!(
            de_novo.buscar(&codigo(2)).unwrap().apelido.as_deref(),
            Some("a b c")
        );
    }

    #[test]
    fn agenda_corrompida_sem_copia_nao_vira_agenda_nova() {
        let caminho = nova("ilegivel");
        std::fs::create_dir_all(caminho.parent().unwrap()).unwrap();
        let valido = codigo(2).to_string();
        // O mesmo código com o último símbolo trocado: o verificador não bate.
        let mut torto = valido.clone();
        let ultimo = torto.pop().unwrap();
        torto.push(if ultimo == '0' { '1' } else { '0' });
        std::fs::write(
            &caminho,
            format!(
                "lixo sem tabulação\n{torto}\t\tx\t1\trecebi\t0\n{valido}\t\trafa\t1\trecebi\t0\n"
            ),
        )
        .unwrap();

        let antes = std::fs::read(&caminho).unwrap();
        assert!(Agenda::abrir(caminho.clone()).is_err());
        assert_eq!(std::fs::read(&caminho).unwrap(), antes);
    }

    #[test]
    fn bloquear_poe_o_codigo_na_lista_da_campainha_e_sobrevive_ao_reabrir() {
        let caminho = nova("bloqueio");
        let mut agenda = Agenda::abrir(caminho.clone()).unwrap();
        agenda.bloquear(codigo(9), true).unwrap();
        assert!(
            agenda.buscar(&codigo(9)).is_some(),
            "bloquear quem nunca ligou não criou a linha"
        );
        assert_eq!(agenda.bloqueados(), vec![codigo(9)]);

        let mut de_novo = Agenda::abrir(caminho).unwrap();
        assert_eq!(
            de_novo.bloqueados(),
            vec![codigo(9)],
            "o bloqueio se perdeu ao reabrir"
        );
        de_novo.bloquear(codigo(9), false).unwrap();
        assert!(
            de_novo.bloqueados().is_empty(),
            "desbloquear não tirou da lista"
        );
    }

    /// **A lista de amigos** (0.17): adicionar marca, grava o nome que veio e
    /// sobrevive ao reabrir; um nome vazio não apaga o que eu já tinha dado.
    #[test]
    fn adicionar_um_amigo_persiste_e_um_nome_vazio_nao_apaga_o_nome() {
        let caminho = nova("amigo-adicionar");
        let mut agenda = Agenda::abrir(caminho.clone()).unwrap();
        agenda.adicionar_amigo(codigo(2), "Rafa").unwrap();
        agenda.dar_nome(codigo(3), "Bia").unwrap();
        agenda.adicionar_amigo(codigo(3), "  ").unwrap();

        let de_novo = Agenda::abrir(caminho).unwrap();
        let rafa = de_novo
            .buscar(&codigo(2))
            .expect("o amigo novo não criou a linha");
        assert!(
            rafa.amigo,
            "o amigo adicionado não voltou como amigo ao reabrir"
        );
        assert_eq!(rafa.nome.as_deref(), Some("Rafa"));
        let bia = de_novo.buscar(&codigo(3)).unwrap();
        assert!(bia.amigo);
        assert_eq!(
            bia.nome.as_deref(),
            Some("Bia"),
            "adicionar com o nome vazio apagou o nome que eu tinha dado"
        );
        assert_eq!(
            de_novo.amigos().map(|c| c.codigo).collect::<Vec<_>>(),
            vec![codigo(2), codigo(3)]
        );
    }

    /// **Tirar dos amigos só desmarca**: o nome, o apelido, o histórico e o
    /// bloqueio ficam, e o arquivo de pins ao lado nem é aberto.
    #[test]
    fn tirar_dos_amigos_so_desmarca_e_nao_toca_no_resto_nem_nos_pins() {
        let caminho = nova("amigo-tirar");
        std::fs::create_dir_all(caminho.parent().unwrap()).unwrap();
        let pins = caminho.with_file_name("pins");
        let pin = format!("@{}\tabc\n", codigo(2));
        std::fs::write(&pins, &pin).unwrap();
        let mut agenda = Agenda::abrir(caminho.clone()).unwrap();
        agenda
            .anotar_ligacao(codigo(2), "rafa", Direcao::Recebi, 1_738_000_000)
            .unwrap();
        agenda.adicionar_amigo(codigo(2), "Rafa").unwrap();
        agenda.bloquear(codigo(2), true).unwrap();

        agenda.tirar_dos_amigos(codigo(2)).unwrap();

        let de_novo = Agenda::abrir(caminho).unwrap();
        assert_eq!(
            de_novo.buscar(&codigo(2)),
            Some(&Contato {
                codigo: codigo(2),
                nome: Some("Rafa".into()),
                apelido: Some("rafa".into()),
                visto_em: Some(1_738_000_000),
                direcao: Some(Direcao::Recebi),
                bloqueado: true,
                amigo: false,
                repasse: None,
            }),
            "tirar dos amigos levou junto o nome, o histórico ou o bloqueio"
        );
        assert_eq!(de_novo.amigos().count(), 0);
        assert_eq!(
            std::fs::read_to_string(&pins).unwrap(),
            pin,
            "tirar dos amigos mexeu no arquivo de pins"
        );
    }

    /// **Uma ligação nunca faz amigo**: a perdida e a recebida de quem não é
    /// amigo continuam não sendo, e a de um amigo não tira a amizade nem o
    /// nome que eu dei.
    #[test]
    fn uma_ligacao_nao_marca_nem_desmarca_amigo_nem_troca_o_nome() {
        let caminho = nova("amigo-ligacao");
        let mut agenda = Agenda::abrir(caminho.clone()).unwrap();
        agenda
            .anotar_ligacao(codigo(4), "estranho", Direcao::Perdida, 1)
            .unwrap();
        agenda
            .anotar_ligacao(codigo(5), "conhecido", Direcao::Recebi, 2)
            .unwrap();
        agenda.adicionar_amigo(codigo(6), "Caio").unwrap();
        agenda
            .anotar_ligacao(codigo(6), "outro nome", Direcao::Liguei, 3)
            .unwrap();

        let de_novo = Agenda::abrir(caminho).unwrap();
        assert!(
            !de_novo.buscar(&codigo(4)).unwrap().amigo,
            "uma chamada perdida virou amigo"
        );
        assert!(
            !de_novo.buscar(&codigo(5)).unwrap().amigo,
            "uma ligação recebida virou amigo"
        );
        let caio = de_novo.buscar(&codigo(6)).unwrap();
        assert!(caio.amigo, "uma ligação tirou a amizade");
        assert_eq!(caio.nome.as_deref(), Some("Caio"));
    }

    /// **Uma linha de antes da coluna** (as seis colunas da 0.16) lê como
    /// amigo=false, e gravar de novo preserva tudo e acrescenta a coluna no fim.
    #[test]
    fn uma_linha_antiga_sem_a_coluna_le_como_nao_amigo_e_o_round_trip_preserva() {
        let caminho = nova("amigo-antiga");
        std::fs::create_dir_all(caminho.parent().unwrap()).unwrap();
        let antiga = format!("{}\tRafa\trafa\t1738000000\trecebi\t1\n", codigo(2));
        std::fs::write(&caminho, &antiga).unwrap();

        let mut agenda = Agenda::abrir(caminho.clone()).unwrap();
        let rafa = agenda.buscar(&codigo(2)).unwrap().clone();
        assert!(!rafa.amigo, "a linha antiga, sem a coluna, leu como amigo");
        assert!(rafa.bloqueado);

        agenda.dar_nome(codigo(3), "Bia").unwrap();
        let gravado = std::fs::read_to_string(&caminho).unwrap();
        assert!(
            gravado.starts_with(&format!(
                "{}\tRafa\trafa\t1738000000\trecebi\t1\t0\n",
                codigo(2)
            )),
            "a coluna nova não foi no fim, ou a linha antiga mudou: {gravado:?}"
        );
        assert_eq!(
            Agenda::abrir(caminho).unwrap().buscar(&codigo(2)),
            Some(&rafa)
        );
    }

    #[cfg(unix)]
    #[test]
    fn o_arquivo_nasce_so_para_o_dono() {
        use std::os::unix::fs::PermissionsExt;
        let caminho = nova("permissao");
        let mut agenda = Agenda::abrir(caminho.clone()).unwrap();
        agenda.bloquear(codigo(2), true).unwrap();
        let modo = std::fs::metadata(&caminho).unwrap().permissions().mode() & 0o777;
        assert_eq!(
            modo, 0o600,
            "a agenda ficou legível para outras contas desta máquina"
        );
    }

    /// **Duas agendas abertas antes de qualquer uma gravar** (`F7/progress.md`,
    /// «a agenda é um arquivo regravado inteiro»). Quem anota abre a agenda na
    /// hora — o toque que termina, o nome dado, a ligação feita —, e a segunda
    /// a gravar regravava o arquivo com a lista que leu ao abrir: o que a
    /// primeira tinha escrito sumia.
    #[test]
    fn duas_agendas_abertas_antes_de_gravar_nao_perdem_nenhuma_escrita() {
        let caminho = nova("duas-abertas");
        let mut do_toque = Agenda::abrir(caminho.clone()).unwrap();
        let mut do_nome = Agenda::abrir(caminho.clone()).unwrap();

        do_toque
            .anotar_ligacao(codigo(1), "ana", Direcao::Perdida, 1_738_000_000)
            .unwrap();
        do_toque
            .anotar_ligacao(codigo(3), "caio", Direcao::Recebi, 1_738_000_001)
            .unwrap();
        // Um nome dado à mesma pessoa no instante em que o toque dela termina,
        // e um contato novo, acrescentado quase junto.
        do_nome.dar_nome(codigo(1), "Ana").unwrap();
        do_nome.dar_nome(codigo(2), "Bia").unwrap();

        let de_volta = Agenda::abrir(caminho).unwrap();
        let ana = de_volta
            .buscar(&codigo(1))
            .expect("a pessoa que tocou sumiu da agenda");
        assert_eq!(
            (ana.nome.as_deref(), ana.visto_em, ana.direcao),
            (Some("Ana"), Some(1_738_000_000), Some(Direcao::Perdida)),
            "o nome e o toque da mesma pessoa não ficaram os dois"
        );
        assert!(
            de_volta.buscar(&codigo(3)).is_some(),
            "o contato que o toque acrescentou se perdeu quando o nome foi gravado"
        );
        assert_eq!(
            de_volta.buscar(&codigo(2)).and_then(|c| c.nome.as_deref()),
            Some("Bia")
        );
        assert_eq!(
            do_nome.listar().len(),
            3,
            "a agenda que gravou o nome não ficou com o que está no arquivo"
        );
    }

    /// **Muitas escritas ao mesmo tempo, cada uma pela sua agenda.** Cada
    /// linha abre a agenda, espera as outras abrirem, e acrescenta os seus
    /// contatos, um por gravação: nenhum pode faltar no fim.
    ///
    /// Várias gravações por linha, e não uma: a trava posta na própria agenda,
    /// que o `rename` troca, só deixa duas gravações entrarem juntas quando
    /// três se cruzam, e com uma gravação por linha isso quase não acontecia.
    #[test]
    fn escritas_ao_mesmo_tempo_nao_perdem_nenhum_contato() {
        const LINHAS: u8 = 16;
        const POR_LINHA: u8 = 8;
        let caminho = nova("ao-mesmo-tempo");
        let largada = std::sync::Arc::new(std::sync::Barrier::new(usize::from(LINHAS)));
        let linhas: Vec<_> = (0..LINHAS)
            .map(|linha| {
                let caminho = caminho.clone();
                let largada = std::sync::Arc::clone(&largada);
                std::thread::spawn(move || {
                    let mut agenda = Agenda::abrir(caminho).unwrap();
                    largada.wait();
                    for n in linha * POR_LINHA..(linha + 1) * POR_LINHA {
                        agenda.dar_nome(codigo(n), &format!("pessoa {n}")).unwrap();
                    }
                })
            })
            .collect();
        for linha in linhas {
            linha.join().expect("uma escrita caiu");
        }

        let de_volta = Agenda::abrir(caminho).unwrap();
        let faltam: Vec<u8> = (0..LINHAS * POR_LINHA)
            .filter(|n| de_volta.buscar(&codigo(*n)).is_none())
            .collect();
        assert!(
            faltam.is_empty(),
            "escritas ao mesmo tempo perderam {} de {} contatos: {faltam:?}",
            faltam.len(),
            LINHAS * POR_LINHA
        );
    }

    /// **Quem lê no meio de uma gravação vê a agenda inteira**, a de antes ou
    /// a de depois. A sala que sobe lê os `bloqueados` uma vez e os leva à
    /// campainha: uma agenda lida pela metade deixaria tocar quem está
    /// bloqueado enquanto a sala estivesse no ar.
    #[test]
    fn quem_le_no_meio_de_uma_gravacao_ve_a_agenda_inteira() {
        const ANTES: u8 = 120;
        const GRAVACOES: u8 = 120;
        let caminho = nova("no-meio");
        let mut agenda = Agenda::abrir(caminho.clone()).unwrap();
        for n in 0..ANTES {
            agenda.bloquear(codigo(n), true).unwrap();
        }

        let parar = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let leitora = {
            let caminho = caminho.clone();
            let parar = std::sync::Arc::clone(&parar);
            std::thread::spawn(move || {
                let mut menor = usize::MAX;
                let mut leituras = 0_u32;
                while !parar.load(std::sync::atomic::Ordering::Relaxed) {
                    let vistos = Agenda::abrir(caminho.clone()).unwrap().bloqueados().len();
                    menor = menor.min(vistos);
                    leituras += 1;
                }
                (menor, leituras)
            })
        };
        for n in 0..GRAVACOES {
            // Um nome a cada gravação: o arquivo é regravado inteiro, cada vez
            // um pouco maior.
            agenda
                .dar_nome(codigo(n), &format!("pessoa número {n}"))
                .unwrap();
        }
        parar.store(true, std::sync::atomic::Ordering::Relaxed);
        let (menor, leituras) = leitora.join().expect("a leitora caiu");

        assert!(leituras > 0, "a leitora não leu nenhuma vez");
        assert_eq!(
            menor,
            usize::from(ANTES),
            "uma leitura no meio da gravação viu {menor} de {ANTES} bloqueados, em {leituras} \
             leituras: a sala que subisse ali deixaria tocar quem está bloqueado"
        );
    }

    #[test]
    fn so_amigo_e_lembrado_como_ponte_e_a_lembranca_volta_ao_reabrir() {
        let caminho = nova("repasse");
        let mut agenda = Agenda::abrir(caminho.clone()).unwrap();
        agenda.adicionar_amigo(codigo(2), "Maria").unwrap();
        agenda
            .anotar_ligacao(codigo(3), "estranho", Direcao::Recebi, 1)
            .unwrap();

        assert!(agenda.lembrar_repasse(codigo(2), true, 100).unwrap());
        assert!(
            !agenda.lembrar_repasse(codigo(3), true, 100).unwrap(),
            "quem não é amigo não vira ponte lembrada"
        );
        assert!(
            !agenda.lembrar_repasse(codigo(4), true, 100).unwrap(),
            "um desconhecido não ganha linha"
        );
        assert!(agenda.buscar(&codigo(4)).is_none());

        let de_novo = Agenda::abrir(caminho).unwrap();
        assert_eq!(
            de_novo.buscar(&codigo(2)).unwrap().repasse,
            Some(LembrancaDoRepasse {
                repassa: true,
                quando: 100
            })
        );
        assert_eq!(de_novo.buscar(&codigo(3)).unwrap().repasse, None);
        let lembrados: Vec<Codigo> = de_novo
            .amigos_que_repassam()
            .iter()
            .map(|c| c.codigo)
            .collect();
        assert_eq!(lembrados, vec![codigo(2)]);
    }

    #[test]
    fn desligar_e_dito_na_proxima_conversa_e_o_velho_nao_troca_o_novo() {
        let caminho = nova("repasse-desliga");
        let mut agenda = Agenda::abrir(caminho).unwrap();
        agenda.adicionar_amigo(codigo(2), "Maria").unwrap();
        agenda.adicionar_amigo(codigo(5), "Rafa").unwrap();
        agenda.lembrar_repasse(codigo(2), true, 100).unwrap();
        agenda.lembrar_repasse(codigo(5), true, 200).unwrap();
        let ordem: Vec<Codigo> = agenda
            .amigos_que_repassam()
            .iter()
            .map(|c| c.codigo)
            .collect();
        assert_eq!(ordem, vec![codigo(5), codigo(2)], "o mais recente primeiro");

        assert!(!agenda.lembrar_repasse(codigo(2), false, 50).unwrap());
        assert!(agenda.lembrar_repasse(codigo(2), false, 300).unwrap());
        let ordem: Vec<Codigo> = agenda
            .amigos_que_repassam()
            .iter()
            .map(|c| c.codigo)
            .collect();
        assert_eq!(ordem, vec![codigo(5)]);

        agenda.bloquear(codigo(5), true).unwrap();
        assert!(
            agenda.amigos_que_repassam().is_empty(),
            "um bloqueado não é procurado"
        );
    }

    #[test]
    fn uma_linha_de_antes_da_lembranca_le_sem_ela_e_volta_igual() {
        let caminho = nova("repasse-antes");
        std::fs::create_dir_all(caminho.parent().unwrap()).unwrap();
        let linha = format!("{}\tMaria\t\t\t\t0\t1\n", codigo(2));
        std::fs::write(&caminho, &linha).unwrap();
        let mut agenda = Agenda::abrir(caminho.clone()).unwrap();
        let maria = agenda.buscar(&codigo(2)).unwrap();
        assert!(maria.amigo);
        assert_eq!(maria.repasse, None);
        agenda.lembrar_repasse(codigo(2), false, 7).unwrap();
        let texto = std::fs::read_to_string(&caminho).unwrap();
        assert!(texto.ends_with("\t0\t1\t0\t7\n"), "{texto:?}");
    }
}
