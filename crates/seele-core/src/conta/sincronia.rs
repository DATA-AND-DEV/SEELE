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
//! - **O perfil** antigo (só o nome, para o app 2.0.1), dado pela casca e
//!   devolvido a ela quando mudou na conta ([`Sincronizou::perfil`]) e é mais
//!   novo que o perfil inteiro.
//! - **O perfil inteiro** (desde a 2.0.2, [`PerfilCompleto`]): os textos, a
//!   cor, o efeito e a foto e a capa. As imagens passam do teto de 64 KiB de
//!   um item: vão seladas para o cofre de imagens do serviço
//!   (`seele_conta::imagens`), e o item leva o id no cofre e o sha256 de cada
//!   uma. A rodada **sobe** as imagens que a conta ainda não tem antes de
//!   gravar o item, **baixa** as que este aparelho não tem (pelo sha256, nada
//!   se baixa duas vezes) e confere cada uma contra o sha256 do item, e
//!   **apaga** do cofre as que o item novo deixou de usar, depois de gravado.
//!   O perfil que chegou volta para a casca ([`Sincronizou::perfil_completo`]),
//!   que o aplica ao perfil padrão.
//! - **O Cloudflare da pessoa** (desde a 2.0.6, [`Cloudflare`]): a chave TURN
//!   do relay, o app do SFU da nuvem, os aceites e o teto, de
//!   [`crate::relay_cloudflare::RelayCloudflare`], quando a casca o dá
//!   ([`FontesDaLinha::com_cloudflare`]). O que chega da conta passa a ser o
//!   desta máquina (num aparelho que acabou de entrar, o da conta vence o que
//!   ele tinha); apagado na conta, a chave e o app saem daqui; apagados aqui
//!   (os dois), viram marca de apagado e saem das outras máquinas. Sair da
//!   conta não mexe nele: a casca pergunta se fica só nesta máquina ou sai
//!   daqui ([`crate::relay_cloudflare::RelayCloudflare::esquecer_chaves`]).
//! - **Preferências** (desde a 2.0.6): só as que a casca diz conhecer
//!   ([`FontesDaLinha::com_preferencias`]), e só depois de escolhidas uma vez
//!   neste aparelho (quem nunca escolheu não leva o padrão por cima da
//!   escolha de outro aparelho). A primeira é a dos efeitos dos outros
//!   (`EfeitosDosOutros`). Uma preferência nunca é apagada por faltar aqui.
//!
//! # «Sumiu daqui» só vale para o que este aparelho representa inteiro
//!
//! [`FontesLocais::representa`]: um servidor hospedado noutro aparelho, ou um
//! item de tipo que esta versão não conhece, nunca é apagado por não estar
//! aqui. E o perfil inteiro nunca é apagado por faltar
//! ([`FontesLocais::apaga_se_sumir`]): um aparelho que nunca salvou o perfil
//! padrão não o leva, e nem por isso tira o da conta.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};
use base64::Engine as _;
use serde::Serialize;

use seele_conta::listas::{
    Amigo, ChaveDasListas, Cloudflare, Conteudo, Lista, Perfil, PerfilCompleto, Preferencia,
    Servidor,
};

use crate::agenda::Agenda;
use crate::conhecidos::Conhecidos;
use crate::relay_cloudflare::RelayCloudflare;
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

    /// Um item que [`Self::representa`] e sumiu daqui vira marca de apagado?
    /// Por padrão, sim.
    fn apaga_se_sumir(&self, conteudo: &Conteudo) -> bool {
        self.representa(conteudo)
    }

    /// O perfil inteiro deste aparelho, se ele entra nesta rodada. As imagens
    /// podem vir com o `id` vazio: o id no cofre é da rodada.
    fn perfil_completo(&self) -> Option<PerfilCompleto> {
        None
    }

    /// Tira o perfil inteiro desta rodada (as imagens dele não subiram): ele
    /// fica para a próxima, e o resto das listas segue.
    fn sem_perfil_completo(&mut self) {}

    /// O perfil inteiro que chegou da conta, se mudou: a casca o aplica.
    fn perfil_completo_que_chegou(&self) -> Option<PerfilCompleto> {
        None
    }

    /// As preferências que chegaram da conta e mudaram: a casca as aplica.
    fn preferencias_que_chegaram(&self) -> Vec<Preferencia> {
        Vec::new()
    }

    /// Este aparelho já tem a imagem de `sha256`? Uma que ele tem não se
    /// baixa.
    fn tem_imagem(&self, sha256: &str) -> bool {
        let _ = sha256;
        false
    }

    /// Os bytes da imagem de `sha256`, conferidos contra ele.
    fn imagem(&self, sha256: &str) -> Option<Vec<u8>> {
        let _ = sha256;
        None
    }

    /// Guarda uma imagem que veio do cofre, já aberta e conferida contra o
    /// `sha256` do perfil.
    ///
    /// # Errors
    ///
    /// O disco recusou gravar.
    fn guardar_imagem(&mut self, sha256: &str, bytes: &[u8]) -> Result<()> {
        let _ = (sha256, bytes);
        Ok(())
    }

    /// A configuração do Cloudflare desta máquina mudou pela conta (chegou,
    /// trocou ou foi apagada): a casca avisa a tela.
    fn cloudflare_mudou(&self) -> bool {
        false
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
    /// O perfil antigo (só o nome), quando ele mudou na conta e é mais novo
    /// que o perfil inteiro (um app 2.0.1 trocou o nome): a casca aplica o
    /// nome.
    pub perfil: Option<Perfil>,
    /// O perfil inteiro da conta, quando ele mudou: a casca o aplica ao perfil
    /// padrão (as imagens já estão na pasta das imagens, pelo sha256).
    pub perfil_completo: Option<PerfilCompleto>,
    /// O perfil inteiro daqui não subiu nesta rodada (o código da falha: uma
    /// imagem que não coube na cota, ou que sumiu do disco). O resto subiu.
    pub perfil_falhou: Option<String>,
    /// A configuração do Cloudflare desta máquina mudou pela conta (chegou,
    /// trocou ou foi apagada): a casca avisa a tela. Nunca leva a chave.
    pub cloudflare: bool,
    /// As preferências que mudaram na conta (2.0.6): a casca aplica cada uma
    /// e avisa a tela.
    pub preferencias: Vec<Preferencia>,
}

/// O perfil inteiro como ele vai para a conta: cada imagem com o id dela no
/// cofre (`ids`, por sha256) e a revisão contada sobre a da conta. Quando o
/// conteúdo é o mesmo que a conta já tem, é o da conta, como está: nada muda.
pub(crate) fn perfil_para_a_conta(
    mut local: PerfilCompleto,
    na_conta: Option<&PerfilCompleto>,
    ids: &BTreeMap<String, String>,
) -> PerfilCompleto {
    if let Some(na_conta) = na_conta.filter(|c| c.mesmo_conteudo(&local)) {
        return na_conta.clone();
    }
    for imagem in local.foto.iter_mut().chain(local.capa.iter_mut()) {
        if let Some(id) = ids.get(&imagem.sha256) {
            imagem.id.clone_from(id);
        }
    }
    local.revisao = na_conta.map_or(1, |c| c.revisao.saturating_add(1));
    local
}

/// O perfil inteiro da lista, se há.
pub(crate) fn perfil_completo_da_lista(lista: &Lista) -> Option<&PerfilCompleto> {
    lista.itens().find_map(|(_, conteudo)| match conteudo {
        Conteudo::PerfilCompleto(perfil) => Some(perfil),
        _ => None,
    })
}

/// Os ids no cofre das imagens do perfil inteiro da lista, por sha256.
pub(crate) fn ids_da_lista(lista: &Lista) -> BTreeMap<String, String> {
    perfil_completo_da_lista(lista)
        .map(|perfil| {
            perfil
                .imagens()
                .filter(|i| !i.id.is_empty())
                .map(|i| (i.sha256.clone(), i.id.clone()))
                .collect()
        })
        .unwrap_or_default()
}

/// O que a rodada aplica e compara, sobre uma [`Lista`]: o miolo de
/// [`super::Conta::sincronizar`], sem rede (a rede vem por `trazer`/`levar`).
pub(crate) fn comparar(
    lista: &mut Lista,
    chave: &ChaveDasListas,
    fontes: &dyn FontesLocais,
    agora_ms: u64,
    aparelho: &str,
    ids_das_imagens: &BTreeMap<String, String>,
) -> Result<()> {
    let locais = fontes.ler()?;
    let mut vistos = std::collections::BTreeSet::new();
    for local in locais {
        let id = chave.id_do_item(&local);
        let local = match (local, lista.conteudo(&id)) {
            (Conteudo::PerfilCompleto(perfil), na_conta) => {
                let na_conta = match na_conta {
                    Some(Conteudo::PerfilCompleto(c)) => Some(c),
                    _ => None,
                };
                Conteudo::PerfilCompleto(perfil_para_a_conta(perfil, na_conta, ids_das_imagens))
            }
            (local, _) => local,
        };
        let completo = fontes.completar(local, lista.conteudo(&id));
        if lista.conteudo(&id) != Some(&completo) {
            lista.mudar(chave, completo, agora_ms, aparelho);
        }
        vistos.insert(id);
    }
    let sumidos: Vec<String> = lista
        .itens()
        .filter(|(id, conteudo)| !vistos.contains(*id) && fontes.apaga_se_sumir(conteudo))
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
    /// O perfil inteiro: se ele entra nas rodadas, o daqui (`None`: este
    /// aparelho nunca salvou um) e a pasta das imagens por sha256.
    perfil_completo: Option<(Option<PerfilCompleto>, PathBuf)>,
    perfil_completo_que_chegou: Option<PerfilCompleto>,
    /// O relay da Cloudflare deste app, se a configuração dele entra nas
    /// rodadas.
    cloudflare: Option<Arc<RelayCloudflare>>,
    cloudflare_mudou: bool,
    /// As preferências que esta casca conhece (pelo nome), cada uma com o
    /// valor daqui, ou `None` se nunca foi escolhida neste aparelho.
    preferencias: BTreeMap<String, Option<serde_json::Value>>,
    preferencias_que_chegaram: Vec<Preferencia>,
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
            perfil_completo: None,
            perfil_completo_que_chegou: None,
            cloudflare: None,
            cloudflare_mudou: false,
            preferencias: BTreeMap::new(),
            preferencias_que_chegaram: Vec::new(),
        }
    }

    /// A configuração do Cloudflare entra nas rodadas: `relay` é **a**
    /// instância do app (a mesma da tela e das ligações, para a configuração
    /// que chega valer na hora). Sem isto, o item do Cloudflare da conta não
    /// é aplicado aqui nem apagado por faltar aqui.
    #[must_use]
    pub fn com_cloudflare(mut self, relay: Arc<RelayCloudflare>) -> Self {
        self.cloudflare = Some(relay);
        self
    }

    /// As preferências que entram nas rodadas: cada nome que esta casca
    /// conhece, com o valor daqui (`None`: nunca escolhida neste aparelho, e
    /// nada sobe; a da conta chega). Só as daqui viram marca de nada: uma
    /// preferência nunca é apagada por faltar.
    #[must_use]
    pub fn com_preferencias(
        mut self,
        preferencias: impl IntoIterator<Item = (String, Option<serde_json::Value>)>,
    ) -> Self {
        self.preferencias = preferencias.into_iter().collect();
        self
    }

    /// O perfil inteiro entra nas rodadas: `perfil` é o deste aparelho
    /// (`None` quando ele nunca salvou o perfil padrão: nada sobe, e o da
    /// conta chega), e `pasta_das_imagens` é onde as imagens moram, cada uma
    /// num arquivo com o sha256 dela por nome (a pasta do perfil padrão). As
    /// que chegam da conta são gravadas ali.
    #[must_use]
    pub fn com_perfil_completo(
        mut self,
        perfil: Option<PerfilCompleto>,
        pasta_das_imagens: PathBuf,
    ) -> Self {
        self.perfil_completo = Some((perfil, pasta_das_imagens));
        self
    }

    /// O arquivo da imagem de `sha256`: só 64 hexadecimais viram caminho.
    fn arquivo_da_imagem(&self, sha256: &str) -> Option<PathBuf> {
        let (_, pasta) = self.perfil_completo.as_ref()?;
        (sha256.len() == 64 && sha256.bytes().all(|b| b.is_ascii_hexdigit()))
            .then(|| pasta.join(sha256.to_ascii_lowercase()))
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

    /// A configuração do Cloudflare que chegou (ou saiu) da conta vira a
    /// desta máquina.
    fn aplicar_cloudflare(&mut self, da_conta: Option<&Cloudflare>) -> Result<()> {
        let Some(relay) = &self.cloudflare else {
            return Ok(());
        };
        relay
            .aplicar_da_conta(da_conta)
            .context("a configuração do Cloudflare da conta não gravou")?;
        self.cloudflare_mudou = true;
        Ok(())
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
        if let Some((Some(perfil), _)) = &self.perfil_completo {
            itens.push(Conteudo::PerfilCompleto(perfil.clone()));
        }
        if let Some(cloudflare) = self.cloudflare.as_ref().and_then(|r| r.para_a_conta()) {
            itens.push(Conteudo::Cloudflare(cloudflare));
        }
        for (nome, valor) in &self.preferencias {
            if let Some(valor) = valor {
                itens.push(Conteudo::Preferencia(Preferencia {
                    nome: nome.clone(),
                    valor: valor.clone(),
                }));
            }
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
            Conteudo::PerfilCompleto(_) => self.perfil_completo.is_some(),
            Conteudo::Cloudflare(_) => self.cloudflare.is_some(),
            Conteudo::Preferencia(p) => self.preferencias.contains_key(&p.nome),
            Conteudo::Desconhecido => false,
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
                Conteudo::Cloudflare(_) => self.aplicar_cloudflare(None)?,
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
                    // **A impressão vem junto** (conserto «banner antes»): a
                    // chave natural do item é a impressão do servidor quando o
                    // outro aparelho a conhecia, e sem ela o servidor chegava
                    // aqui sem código, e nada o casava com o servidor da VPS
                    // de mesmo código (a aparência real, `aparencia_da_vps`),
                    // nem com o nome `seele://` e o selo. Uma chave que não é
                    // impressão (o endereço) não anota nada, e uma impressão
                    // que esta lista já tinha fica como estava.
                    let impressao = servidor.chave.as_str();
                    let e_impressao =
                        seele_proto::codigo_do_servidor::CodigoDoServidor::da_impressao_hex(
                            impressao,
                        )
                        .is_some();
                    let sem_impressao = conhecidos
                        .buscar(alvo)
                        .is_some_and(|c| c.impressao.is_none());
                    if e_impressao && sem_impressao {
                        conhecidos.anotar_caminhos(alvo, &[], None, Some(impressao))?;
                    }
                    let icone = Self::icone(servidor.icone.as_deref());
                    conhecidos.anotar_aparencia(alvo, Some(&servidor.nome), icone.as_deref())?;
                }
                Conteudo::Perfil(perfil) => {
                    self.perfil = Some(perfil.clone());
                    self.perfil_que_chegou = Some(perfil.clone());
                }
                Conteudo::PerfilCompleto(perfil) => {
                    if let Some((daqui, _)) = &mut self.perfil_completo {
                        *daqui = Some(perfil.clone());
                    }
                    self.perfil_completo_que_chegou = Some(perfil.clone());
                }
                Conteudo::Cloudflare(cloudflare) => self.aplicar_cloudflare(Some(cloudflare))?,
                Conteudo::Preferencia(p) => {
                    if let Some(daqui) = self.preferencias.get_mut(&p.nome) {
                        *daqui = Some(p.valor.clone());
                        self.preferencias_que_chegaram.retain(|v| v.nome != p.nome);
                        self.preferencias_que_chegaram.push(p.clone());
                    }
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

    fn apaga_se_sumir(&self, conteudo: &Conteudo) -> bool {
        !matches!(
            conteudo,
            Conteudo::PerfilCompleto(_) | Conteudo::Preferencia(_)
        ) && self.representa(conteudo)
    }

    fn preferencias_que_chegaram(&self) -> Vec<Preferencia> {
        self.preferencias_que_chegaram.clone()
    }

    fn perfil_completo(&self) -> Option<PerfilCompleto> {
        self.perfil_completo.as_ref().and_then(|(p, _)| p.clone())
    }

    fn sem_perfil_completo(&mut self) {
        if let Some((daqui, _)) = &mut self.perfil_completo {
            *daqui = None;
        }
    }

    fn perfil_completo_que_chegou(&self) -> Option<PerfilCompleto> {
        self.perfil_completo_que_chegou.clone()
    }

    fn cloudflare_mudou(&self) -> bool {
        self.cloudflare_mudou
    }

    fn tem_imagem(&self, sha256: &str) -> bool {
        self.arquivo_da_imagem(sha256).is_some_and(|a| a.is_file())
    }

    fn imagem(&self, sha256: &str) -> Option<Vec<u8>> {
        let bytes = std::fs::read(self.arquivo_da_imagem(sha256)?).ok()?;
        (seele_conta::imagens::sha256_hex(&bytes) == sha256.to_ascii_lowercase()).then_some(bytes)
    }

    fn guardar_imagem(&mut self, sha256: &str, bytes: &[u8]) -> Result<()> {
        let arquivo = self
            .arquivo_da_imagem(sha256)
            .context("uma imagem sem sha256 válido")?;
        crate::arquivo_local::gravar(&arquivo, bytes, |_| true)
            .with_context(|| format!("a imagem {sha256} do perfil não gravou"))
    }
}
