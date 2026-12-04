//! A sincronização das listas da conta (desenho da conta, item 5; decisões A,
//! G, L).
//!
//! Uma rodada ([`super::Conta::sincronizar`]) é: **trazer** o que mudou na
//! conta desde a última vez e aplicar aqui, **comparar** o que este aparelho
//! tem com a lista sincronizada (o que mudou aqui vira item novo; o que sumiu
//! daqui vira marca de apagado) e **levar** o que ficou pendente. A junção é a
//! do `seele_conta::listas` (o último que mudou vence, por item).
//!
//! # O que sincroniza (só a linha 1, decisão L)
//!
//! - **AMIGOS** da agenda: código, o nome que eu dei, e a lembrança «é ponte».
//!   A agenda ainda não guarda a lembrança (é da parte P5): até lá, o valor da
//!   conta é mantido como veio, e [`FontesDaLinha`] é o único lugar a ligar
//!   quando a agenda souber.
//! - **Servidores visitados** (`conhecidos`): a chave natural é a impressão
//!   digital (a mesma em todo aparelho) ou, sem ela, o endereço; vão o nome, o
//!   endereço e o ícone.
//! - **Servidores hospedados** neste aparelho, dados pela casca: nos outros
//!   aparelhos aparecem como «hospedado no PC X» ([`super::Conta::servidores_da_conta`])
//!   e **não** entram nos conhecidos de lá (o banco não sai daqui).
//! - **O perfil** (o nome; a foto e a capa passam do teto de 64 KiB de um item
//!   e ficam por aparelho), dado pela casca e devolvido a ela quando mudou na
//!   conta ([`Sincronizou::perfil`]).
//! - Preferências: nenhuma nesta entrega. As que fazem sentido entre aparelhos
//!   (tema, idioma) ainda moram na webview, não no núcleo.
//!
//! # «Sumiu daqui» só vale para o que este aparelho representa inteiro
//!
//! [`FontesLocais::representa`]: um servidor hospedado noutro aparelho, ou um
//! item de tipo que esta versão não conhece, nunca é apagado por não estar
//! aqui.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use base64::Engine as _;
use serde::Serialize;

use seele_conta::listas::{Amigo, ChaveDasListas, Conteudo, Lista, Perfil, Servidor};

use crate::agenda::Agenda;
use crate::conhecidos::Conhecidos;
use crate::Codigo;

/// O que este aparelho tem, e onde aplicar o que vem da conta.
pub trait FontesLocais {
    /// Tudo o que este aparelho tem dos tipos que ele representa.
    ///
    /// # Errors
    ///
    /// O disco recusou ler.
    fn ler(&self) -> Result<Vec<Conteudo>>;

    /// Este item é representado por inteiro aqui? Só esses viram marca de
    /// apagado quando somem daqui.
    fn representa(&self, conteudo: &Conteudo) -> bool;

    /// Aplica o que mudou na conta: `chegou` (novo ou mudado) e `saiu`
    /// (apagado), só itens que [`Self::representa`].
    ///
    /// # Errors
    ///
    /// O disco recusou gravar: a rodada para antes de levar qualquer coisa.
    fn aplicar(&mut self, chegou: &[Conteudo], saiu: &[Conteudo]) -> Result<()>;

    /// O item como ele deve ir para a conta, dado o que a conta já tem dele:
    /// o que este aparelho não sabe (a lembrança «é ponte», hoje) fica como
    /// estava.
    fn completar(&self, local: Conteudo, na_conta: Option<&Conteudo>) -> Conteudo {
        let _ = na_conta;
        local
    }

    /// O perfil que chegou da conta, se mudou: a casca o aplica.
    fn perfil_que_chegou(&self) -> Option<Perfil> {
        None
    }
}

/// O que uma rodada fez.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Sincronizou {
    /// Itens que vieram da conta e mudaram algo aqui.
    pub trouxe: usize,
    /// Itens levados à conta.
    pub levou: usize,
    /// Itens da conta que não abriram (outra chave, bytes mexidos).
    pub ilegiveis: usize,
    /// O perfil da conta, quando ele mudou: a casca o aplica.
    pub perfil: Option<Perfil>,
}

/// O que a rodada aplica e compara, sobre uma [`Lista`]: o miolo de
/// [`super::Conta::sincronizar`], sem rede (a rede vem por `trazer`/`levar`).
pub(crate) fn comparar(
    lista: &mut Lista,
    chave: &ChaveDasListas,
    fontes: &dyn FontesLocais,
    agora_ms: u64,
    aparelho: &str,
) -> Result<()> {
    let locais = fontes.ler()?;
    let mut vistos = std::collections::BTreeSet::new();
    for local in locais {
        let id = chave.id_do_item(&local);
        let completo = fontes.completar(local, lista.conteudo(&id));
        if lista.conteudo(&id) != Some(&completo) {
            lista.mudar(chave, completo, agora_ms, aparelho);
        }
        vistos.insert(id);
    }
    let sumidos: Vec<String> = lista
        .itens()
        .filter(|(id, conteudo)| !vistos.contains(*id) && fontes.representa(conteudo))
        .map(|(id, _)| id.to_owned())
        .collect();
    for id in sumidos {
        lista.apagar(&id, agora_ms, aparelho);
    }
    Ok(())
}

/// O que mudou com uma junção: os itens que chegaram e os que saíram, dos que
/// este aparelho representa. `antes` é o conteúdo de cada id antes da junção
/// (um apagado só diz o id; o conteúdo de antes diz o que tirar daqui).
pub(crate) fn mudancas(
    lista: &Lista,
    antes: &BTreeMap<String, Conteudo>,
    mudaram: &[String],
    fontes: &dyn FontesLocais,
) -> (Vec<Conteudo>, Vec<Conteudo>) {
    let mut chegou = Vec::new();
    let mut saiu = Vec::new();
    for id in mudaram {
        match lista.conteudo(id) {
            Some(conteudo) if fontes.representa(conteudo) => chegou.push(conteudo.clone()),
            Some(_) => {}
            None => {
                if let Some(anterior) = antes.get(id).filter(|c| fontes.representa(c)) {
                    saiu.push(anterior.clone());
                }
            }
        }
    }
    (chegou, saiu)
}

/// As fontes da linha 1 no disco: a agenda e os conhecidos do `home`, mais o
/// que a casca sabe (os servidores hospedados aqui e o perfil).
#[derive(Debug, Clone)]
pub struct FontesDaLinha {
    agenda: PathBuf,
    conhecidos: PathBuf,
    aparelho: String,
    hospedados: Vec<Servidor>,
    perfil: Option<Perfil>,
    perfil_que_chegou: Option<Perfil>,
}

impl FontesDaLinha {
    /// As fontes do `home`, para o aparelho de nome `aparelho` (o nome que
    /// vai em «hospedado no PC X»).
    #[must_use]
    pub fn nova(home: &Path, aparelho: &str) -> Self {
        Self {
            agenda: home.join("agenda"),
            conhecidos: home.join("conhecidos"),
            aparelho: aparelho.to_owned(),
            hospedados: Vec::new(),
            perfil: None,
            perfil_que_chegou: None,
        }
    }

    /// Os servidores hospedados neste aparelho (`hospedado_em` é posto aqui,
    /// com o nome do aparelho).
    #[must_use]
    pub fn com_hospedados(mut self, hospedados: Vec<Servidor>) -> Self {
        let aparelho = self.aparelho.clone();
        self.hospedados = hospedados
            .into_iter()
            .map(|mut s| {
                s.hospedado_em = Some(aparelho.clone());
                s
            })
            .collect();
        self
    }

    /// O perfil deste aparelho. `None`: o perfil não entra nesta rodada.
    #[must_use]
    pub fn com_perfil(mut self, perfil: Option<Perfil>) -> Self {
        self.perfil = perfil;
        self
    }

    fn do_conhecido(conhecido: &crate::conhecidos::Conhecido) -> Servidor {
        Servidor {
            chave: conhecido
                .impressao
                .clone()
                .unwrap_or_else(|| conhecido.alvo.clone()),
            nome: conhecido
                .nome
                .clone()
                .unwrap_or_else(|| conhecido.alvo.clone()),
            endereco: Some(conhecido.alvo.clone()),
            convite: None,
            icone: conhecido.icone.as_ref().map(|bytes| {
                format!(
                    "data:image/png;base64,{}",
                    base64::engine::general_purpose::STANDARD.encode(bytes)
                )
            }),
            hospedado_em: None,
        }
    }

    fn icone(texto: Option<&str>) -> Option<Vec<u8>> {
        let dados = texto?.split_once("base64,")?.1;
        base64::engine::general_purpose::STANDARD.decode(dados).ok()
    }
}

impl FontesLocais for FontesDaLinha {
    fn ler(&self) -> Result<Vec<Conteudo>> {
        let mut itens = Vec::new();
        let agenda = Agenda::abrir(self.agenda.clone()).context("a agenda não abriu")?;
        for contato in agenda.amigos() {
            itens.push(Conteudo::Amigo(Amigo {
                codigo: contato.codigo.to_string(),
                nome: contato.nome.clone().unwrap_or_default(),
                // A lembrança «é ponte» da ponte de um amigo (desenho de
                // alcance §3): o que o amigo disse da última vez que se falaram.
                e_ponte: contato.repasse.is_some_and(|lembranca| lembranca.repassa),
            }));
        }
        let conhecidos =
            Conhecidos::abrir(self.conhecidos.clone()).context("os conhecidos não abriram")?;
        for conhecido in conhecidos.listar() {
            itens.push(Conteudo::Servidor(Self::do_conhecido(&conhecido)));
        }
        itens.extend(self.hospedados.iter().cloned().map(Conteudo::Servidor));
        if let Some(perfil) = &self.perfil {
            itens.push(Conteudo::Perfil(perfil.clone()));
        }
        Ok(itens)
    }

    fn representa(&self, conteudo: &Conteudo) -> bool {
        match conteudo {
            Conteudo::Amigo(_) => true,
            Conteudo::Servidor(s) => match &s.hospedado_em {
                None => s.endereco.is_some(),
                Some(onde) => *onde == self.aparelho,
            },
            Conteudo::Perfil(_) => self.perfil.is_some(),
            Conteudo::PerfilCompleto(_) | Conteudo::Preferencia(_) | Conteudo::Desconhecido => {
                false
            }
        }
    }

    fn aplicar(&mut self, chegou: &[Conteudo], saiu: &[Conteudo]) -> Result<()> {
        let mut agenda = Agenda::abrir(self.agenda.clone()).context("a agenda não abriu")?;
        let mut conhecidos =
            Conhecidos::abrir(self.conhecidos.clone()).context("os conhecidos não abriram")?;
        for item in saiu {
            match item {
                Conteudo::Amigo(amigo) => {
                    if let Ok(codigo) = Codigo::ler(&amigo.codigo) {
                        agenda.tirar_dos_amigos(codigo)?;
                    }
                }
                Conteudo::Servidor(Servidor {
                    endereco: Some(alvo),
                    hospedado_em: None,
                    ..
                }) => conhecidos.esquecer(alvo)?,
                _ => {}
            }
        }
        for item in chegou {
            match item {
                Conteudo::Amigo(amigo) => {
                    if let Ok(codigo) = Codigo::ler(&amigo.codigo) {
                        agenda.adicionar_amigo(codigo, &amigo.nome)?;
                        // O «é ponte» que outro aparelho aprendeu só preenche o
                        // que esta agenda não sabe: com o instante zero, uma
                        // lembrança daqui (de uma conversa de verdade) sempre
                        // vence (`Agenda::lembrar_repasse`).
                        let sem_lembranca =
                            agenda.buscar(&codigo).is_some_and(|c| c.repasse.is_none());
                        if sem_lembranca && amigo.e_ponte {
                            agenda.lembrar_repasse(codigo, true, 0)?;
                        }
                    }
                }
                Conteudo::Servidor(servidor) if servidor.hospedado_em.is_none() => {
                    let Some(alvo) = servidor.endereco.as_deref() else {
                        continue;
                    };
                    if conhecidos.buscar(alvo).is_none() {
                        conhecidos.registrar(alvo, "", None)?;
                    }
                    let icone = Self::icone(servidor.icone.as_deref());
                    conhecidos.anotar_aparencia(alvo, Some(&servidor.nome), icone.as_deref())?;
                }
                Conteudo::Perfil(perfil) => {
                    self.perfil = Some(perfil.clone());
                    self.perfil_que_chegou = Some(perfil.clone());
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn completar(&self, local: Conteudo, na_conta: Option<&Conteudo>) -> Conteudo {
        match (local, na_conta) {
            // Um amigo de quem esta agenda ainda não tem lembrança «é ponte»
            // fica com o que a conta tem: um aparelho que nunca falou com ele
            // não apaga o que outro aprendeu. Com lembrança, vale a daqui.
            (Conteudo::Amigo(mut amigo), Some(Conteudo::Amigo(da_conta))) => {
                let sem_lembranca = Agenda::abrir(self.agenda.clone()).is_ok_and(|agenda| {
                    Codigo::ler(&amigo.codigo).is_ok_and(|codigo| {
                        agenda.buscar(&codigo).is_some_and(|c| c.repasse.is_none())
                    })
                });
                if sem_lembranca {
                    amigo.e_ponte = da_conta.e_ponte;
                }
                Conteudo::Amigo(amigo)
            }
            (local, _) => local,
        }
    }

    fn perfil_que_chegou(&self) -> Option<Perfil> {
        self.perfil_que_chegou.clone()
    }
}
