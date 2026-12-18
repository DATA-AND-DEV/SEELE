//! **O chaveiro do servidor cego** (ADR 0076), o mesmo no app e na página.
//!
//! Puro: recebe as mensagens cegas do servidor e devolve o que mandar de
//! volta; o acaso entra por quem chama (`getrandom` no app,
//! `crypto.getRandomValues` na página). Ele guarda as chaves das épocas
//! **só na memória**: elas voltam do servidor, seladas, a cada entrada.
//!
//! O que a casca faz com ele:
//!
//! 1. ao entrar num servidor, cria um com a [`ChaveDeEnvelope`] da pessoa e
//!    o `person` da `Session` ([`Chaveiro::novo`]) e, se entrou por um link
//!    com `cego=`, entrega o segredo ([`Chaveiro::com_segredo_do_convite`]);
//! 2. passa a ele toda `ServerMessage` cega ([`Chaveiro::receber`]) e manda
//!    o que ele devolver;
//! 3. cifra o que sai ([`Chaveiro::cifrar_corpo`], [`Chaveiro::cifrador_de_anexo`])
//!    e abre o que chega ([`Chaveiro::abrir_corpo`], [`Chaveiro::decifrar_anexo`]);
//!    um [`ErroCego::SemChave`] é «ainda sem a chave», não um erro: a
//!    mensagem abre quando a chave chegar ([`Recebido::chaves_novas`]).

use std::collections::{BTreeMap, VecDeque};

use seele_proto::cego::{
    self, ChaveDeEnvelope, ChaveDeMembro, ChaveDoGrupo, Conteudo, EnvelopeDaChave, ErroCego, Grupo,
    MAX_ENVELOPES_POR_MENSAGEM, MAX_EPOCAS_NO_CONVITE,
};
use seele_proto::cifra_de_midia::ChaveDaEpoca;
use seele_proto::codigo::Codigo;
use seele_proto::control::{ClientMessage, ServerMessage};
use seele_proto::ids::{ChannelId, PersonId};
use seele_proto::quem_tem_a_chave::{
    self, EntradaDaLista, ListaConferida, RegistroDaChave, Situacao, BYTES_DO_RESUMO,
    MAX_REGISTROS_POR_MENSAGEM,
};

/// O que uma mensagem cega do servidor provocou.
#[derive(Debug, Default, PartialEq)]
pub struct Recebido {
    /// O que mandar ao servidor, na ordem.
    pub enviar: Vec<ClientMessage>,
    /// Chegaram chaves que este app não tinha: reabra o que ficou
    /// «ainda sem a chave», e troque os cifradores de mídia vivos.
    pub chaves_novas: bool,
    /// O servidor recusou um pedido cego.
    pub recusa: Option<cego::RecusaCega>,
    /// O token de um convite com a chave que esta pessoa pediu.
    pub convite_criado: Option<String>,
    /// Um remetente de mídia que o servidor deu.
    pub remetente: Option<u32>,
    /// **Os registros a assinar** (o 17): um por envelope que este app
    /// acabou de selar, num servidor que guarda a lista. A casca assina
    /// [`PorAssinar::assinar`] com a identidade da pessoa, põe a assinatura no
    /// registro e entrega a [`Chaveiro::registrar`].
    pub por_assinar: Vec<PorAssinar>,
    /// A lista de quem tem a chave mudou: leia [`Chaveiro::lista_conferida`].
    pub lista_mudou: bool,
}

/// Um registro que espera a assinatura da identidade de quem selou.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PorAssinar {
    /// O registro, com a assinatura vazia.
    pub registro: RegistroDaChave,
    /// Os bytes que a identidade assina
    /// ([`quem_tem_a_chave::o_que_o_registro_assina`]).
    pub assinar: Vec<u8>,
}

/// Um envelope que este app selou, com quem o recebe.
struct Selagem<'a> {
    membro: &'a ChaveDeMembro,
    envelope: &'a EnvelopeDaChave,
}

/// O que o chaveiro sabe da lista de quem tem a chave.
#[derive(Debug, Clone, Default)]
struct Lista {
    /// O servidor mandou a lista (é 17 ou acima): registre o que selar.
    tem: bool,
    linhas: BTreeMap<(u32, PersonId), EntradaDaLista>,
    /// O resumo de cada envelope que chegou para mim.
    meus_resumos: BTreeMap<u32, [u8; BYTES_DO_RESUMO]>,
    /// As entregas de cada `CegoRegistrar` que ainda espera a resposta.
    no_ar: VecDeque<Vec<(u32, PersonId, [u8; BYTES_DO_RESUMO])>>,
    /// As entregas que o servidor já respondeu.
    respondidas: Vec<(u32, PersonId, [u8; BYTES_DO_RESUMO])>,
}

/// Quem este app é, para registrar o que sela: a identidade Ed25519, o
/// material publicado no `Hello` e os nomes que a casca conhece.
#[derive(Debug, Clone, Default)]
struct QuemSela {
    identidade: Vec<u8>,
    material: Vec<u8>,
    nomes: BTreeMap<PersonId, String>,
    agora: u64,
}

/// Só do Room armado. Não vai ao retrato nem ao Debug do chaveiro.
#[derive(Clone, Default)]
struct Contatos {
    origem: Option<(String, Grupo)>,
    etapa: Etapa,
    // Codigo não implementa Ord. Sua forma canônica inclui o verificador.
    por_codigo: BTreeMap<String, Option<PersonId>>,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Etapa {
    #[default]
    SemEstado,
    SemLista,
    SemEnvelope,
    Pronta,
}

/// As chaves do grupo que este app tem, num servidor cego.
#[derive(Clone)]
pub struct Chaveiro {
    eu: PersonId,
    minha: ChaveDeEnvelope,
    grupo: Option<Grupo>,
    epoca_atual: u32,
    chaves: BTreeMap<u32, ChaveDoGrupo>,
    segredo_do_convite: Option<[u8; 32]>,
    lista: Lista,
    contatos: Contatos,
    quem_sela: Option<QuemSela>,
    /// Este chaveiro criou a época 1 (respondeu ao `CegoGire` dela): a
    /// conferência da lista sabe que a origem é ele.
    criei_a_primeira: bool,
    /// A chave da época 1 deste chaveiro veio do envelope do convite.
    primeira_do_convite: bool,
}

impl core::fmt::Debug for Chaveiro {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Chaveiro")
            .field("eu", &self.eu)
            .field("cego", &self.grupo.is_some())
            .field("epoca_atual", &self.epoca_atual)
            .field("epocas", &self.chaves.keys().collect::<Vec<_>>())
            .finish_non_exhaustive()
    }
}

impl Chaveiro {
    /// Para a pessoa `eu` (o `person` da `Session`), com a chave de envelope
    /// dela: [`ChaveDeEnvelope::da_semente`] no app,
    /// [`ChaveDeEnvelope::de_bytes`] na página.
    #[must_use]
    pub fn novo(eu: PersonId, minha: ChaveDeEnvelope) -> Self {
        Self {
            eu,
            minha,
            grupo: None,
            epoca_atual: 0,
            chaves: BTreeMap::new(),
            segredo_do_convite: None,
            lista: Lista::default(),
            contatos: Contatos::default(),
            quem_sela: None,
            criei_a_primeira: false,
            primeira_do_convite: false,
        }
    }

    /// **Quem esta pessoa é**, para registrar o que selar (a lista de quem
    /// tem a chave): a identidade Ed25519 (32 bytes) e o `material_e2ee` que
    /// ela publicou no `Hello`. Sem isto, o chaveiro sela sem registrar,
    /// como a 2.0.0, e confere a lista sem saber quem é.
    #[must_use]
    pub fn com_identidade(mut self, identidade: Vec<u8>, material: Vec<u8>) -> Self {
        self.contatos.por_codigo.clear();
        self.quem_sela = Some(QuemSela {
            identidade,
            material,
            ..QuemSela::default()
        });
        self
    }

    /// Os nomes que a casca conhece: vão no registro de quem recebe.
    pub fn conhecer_nomes(&mut self, nomes: impl IntoIterator<Item = (PersonId, String)>) {
        if let Some(quem) = self.quem_sela.as_mut() {
            quem.nomes.extend(nomes);
        }
    }

    /// A hora de agora, em segundos desde 1970: vai no registro. O chaveiro
    /// não tem relógio (roda no `.wasm`).
    pub fn agora(&mut self, segundos: u64) {
        if let Some(quem) = self.quem_sela.as_mut() {
            quem.agora = segundos;
        }
    }

    /// Se o servidor guarda a lista de quem tem a chave (mandou uma
    /// `CegoLista`). Um servidor 2.0.0 nunca manda.
    #[must_use]
    pub const fn servidor_mostra_a_lista(&self) -> bool {
        self.lista.tem
    }

    /// **A lista de quem tem a chave, conferida** por este app. `None` antes
    /// do `CegoEstado` ou num servidor que não a guarda.
    #[must_use]
    pub fn lista_conferida(&self) -> Option<ListaConferida> {
        let grupo = self.grupo?;
        if !self.lista.tem {
            return None;
        }
        let entradas: Vec<EntradaDaLista> = self.lista.linhas.values().cloned().collect();
        let identidade = self.quem_sela.as_ref().map(|q| q.identidade.clone());
        Some(quem_tem_a_chave::conferir_lista(
            &quem_tem_a_chave::Contexto {
                grupo,
                epoca_atual: self.epoca_atual,
                eu: identidade.as_deref().map(|id| (self.eu, id)),
                meus_envelopes: &self.lista.meus_resumos,
                minhas_entregas: &self.lista.respondidas,
                criei_a_primeira: self.criei_a_primeira,
                primeira_do_convite: self.primeira_do_convite,
            },
            &entradas,
        ))
    }

    /// As chaves duram pela reconexão. A associação com um perfil, não.
    pub(crate) fn reabrir_contatos(&mut self) {
        self.contatos.etapa = Etapa::SemEstado;
        self.contatos.por_codigo.clear();
    }

    /// Confere uma vez, tanto para o retrato quanto para a consulta. O
    /// envelope local vem depois da última parte da lista. Na volta, até
    /// uma lista idêntica precisa desse novo sinal para liberar os contatos.
    pub(crate) fn lista_da_sala(
        &mut self,
        instancia: &str,
        mensagem: &ServerMessage,
        chaves_novas: bool,
    ) -> (Option<ListaConferida>, bool) {
        use Etapa::{Pronta, SemEnvelope, SemEstado, SemLista};
        let lista = self.lista_conferida();
        let c = &mut self.contatos;
        let antes = c.etapa;
        c.por_codigo.clear();
        match mensagem {
            ServerMessage::CegoEstado { grupo, epoca } if !instancia.is_empty() => {
                let (sala, esperado) = c
                    .origem
                    .get_or_insert_with(|| (instancia.to_owned(), *grupo));
                if sala != instancia || esperado != grupo || *epoca < self.epoca_atual {
                    c.etapa = SemEstado;
                } else if antes == SemEstado {
                    c.etapa = SemLista;
                }
            }
            ServerMessage::CegoLista { de_novo: true, .. } if antes != SemEstado => {
                c.etapa = SemEnvelope;
            }
            ServerMessage::CegoChaves { envelopes } if antes == SemEnvelope => {
                if envelopes
                    .iter()
                    .any(|e| e.para == self.eu && e.epoca == self.epoca_atual)
                {
                    c.etapa = Pronta;
                }
            }
            ServerMessage::CegoEnvelopeDoConvite { .. } if antes == SemEnvelope && chaves_novas => {
                c.etapa = Pronta;
            }
            _ => {}
        }
        let pronta = c.etapa == Pronta;
        if pronta && self.tem_a_chave() {
            if let Some(lista) = &lista {
                self.indexar_contatos(lista);
            }
        }
        (lista, pronta != (antes == Pronta))
    }

    /// A conferência garante uma chave por pessoa entre épocas. Outra
    /// pessoa com o mesmo código, mesmo pendente, veta a associação.
    fn indexar_contatos(&mut self, lista: &ListaConferida) {
        if lista.alarmes != 0 || lista.duas_origens || !lista.sumidas.is_empty() {
            return;
        }
        let Some(minha) = self
            .quem_sela
            .as_ref()
            .and_then(|q| q.identidade.as_slice().try_into().ok())
        else {
            return;
        };
        let ids = &mut self.contatos.por_codigo;
        ids.insert(Codigo::da_chave(minha).to_string(), None);
        for p in &lista.pessoas {
            let Some(registro) = p.linhas.iter().rev().find_map(|linha| {
                self.lista
                    .linhas
                    .get(&(linha.epoca, p.pessoa))?
                    .registro
                    .as_ref()
            }) else {
                continue;
            };
            let Ok(chave) = registro.identidade_para.as_slice().try_into() else {
                continue;
            };
            let id = (p.tem_a_atual && p.situacao == Situacao::Conferida && p.pessoa != self.eu)
                .then_some(p.pessoa);
            ids.entry(Codigo::da_chave(chave).to_string())
                .and_modify(|id| *id = None)
                .or_insert(id);
        }
    }

    pub(crate) fn pessoa_do_contato(
        &self,
        eu: PersonId,
        instancia: &str,
        codigo: &Codigo,
    ) -> Option<PersonId> {
        let (origem, grupo) = self.contatos.origem.as_ref()?;
        if instancia != origem || self.grupo != Some(*grupo) || self.eu != eu {
            return None;
        }
        self.contatos
            .por_codigo
            .get(&codigo.to_string())
            .copied()
            .flatten()
    }

    /// **Os registros assinados**, em mensagens para o servidor. Cada
    /// mensagem espera a sua resposta: é por ela que a lista confere que o que
    /// este app entregou aparece.
    pub fn registrar(&mut self, registros: Vec<RegistroDaChave>) -> Vec<ClientMessage> {
        registros
            .chunks(MAX_REGISTROS_POR_MENSAGEM)
            .map(|parte| {
                self.lista.no_ar.push_back(
                    parte
                        .iter()
                        .filter_map(|r| {
                            let resumo: [u8; BYTES_DO_RESUMO] =
                                r.resumo.as_slice().try_into().ok()?;
                            Some((r.epoca, r.para, resumo))
                        })
                        .collect(),
                );
                ClientMessage::CegoRegistrar {
                    registros: parte.to_vec(),
                }
            })
            .collect()
    }

    /// Os registros a assinar dos envelopes que este app acabou de selar.
    fn por_assinar(&self, selagens: &[Selagem<'_>]) -> Vec<PorAssinar> {
        let (Some(grupo), Some(quem), true) = (self.grupo, self.quem_sela.as_ref(), self.lista.tem)
        else {
            return Vec::new();
        };
        selagens
            .iter()
            .map(|selagem| {
                let mut nome = quem
                    .nomes
                    .get(&selagem.membro.pessoa)
                    .cloned()
                    .unwrap_or_default();
                while nome.len() > quem_tem_a_chave::MAX_NOME_NO_REGISTRO {
                    nome.pop();
                }
                let registro = RegistroDaChave {
                    epoca: selagem.envelope.epoca,
                    para: selagem.membro.pessoa,
                    identidade_para: selagem.membro.identidade.clone(),
                    material_para: selagem.membro.material.clone(),
                    nome_para: nome,
                    por: self.eu,
                    identidade_por: quem.identidade.clone(),
                    quando: quem.agora,
                    resumo: quem_tem_a_chave::resumo_do_selado(&selagem.envelope.selado).to_vec(),
                    assinatura: Vec::new(),
                };
                PorAssinar {
                    assinar: quem_tem_a_chave::o_que_o_registro_assina(&grupo, &registro),
                    registro,
                }
            })
            .collect()
    }

    /// Eu, como membro para quem selar.
    fn eu_como_membro(&self) -> Option<ChaveDeMembro> {
        let quem = self.quem_sela.as_ref()?;
        Some(ChaveDeMembro {
            pessoa: self.eu,
            identidade: quem.identidade.clone(),
            material: quem.material.clone(),
        })
    }

    fn receber_a_lista(&mut self, entradas: &[EntradaDaLista], de_novo: bool, resposta: bool) {
        self.lista.tem = true;
        if de_novo {
            self.lista.linhas.clear();
        }
        for entrada in entradas {
            quem_tem_a_chave::juntar(&mut self.lista.linhas, entrada.clone());
        }
        if resposta {
            if let Some(entregas) = self.lista.no_ar.pop_front() {
                self.lista.respondidas.extend(entregas);
            }
        }
    }

    /// O segredo do convite (o `cego=` do link), para abrir o
    /// `CegoEnvelopeDoConvite` quando ele chegar.
    #[must_use]
    pub fn com_segredo_do_convite(mut self, segredo: [u8; 32]) -> Self {
        self.segredo_do_convite = Some(segredo);
        self
    }

    /// Se o servidor disse que é cego (`CegoEstado`). Até lá, o app não
    /// manda texto nem anexo a um servidor que ele sabe cego.
    #[must_use]
    pub const fn e_cego(&self) -> bool {
        self.grupo.is_some()
    }

    /// O id do grupo, depois do `CegoEstado`.
    #[must_use]
    pub const fn grupo(&self) -> Option<Grupo> {
        self.grupo
    }

    /// A época atual do servidor (0: o dono ainda não criou a primeira).
    #[must_use]
    pub const fn epoca_atual(&self) -> u32 {
        self.epoca_atual
    }

    /// Se este app tem a chave da época atual: sem ela, não dá para escrever.
    #[must_use]
    pub fn tem_a_chave(&self) -> bool {
        self.chaves.contains_key(&self.epoca_atual)
    }

    /// As épocas que este app tem.
    pub fn epocas(&self) -> impl Iterator<Item = u32> + '_ {
        self.chaves.keys().copied()
    }

    /// A chave da época atual, se este app a tem.
    #[must_use]
    pub fn chave_atual(&self) -> Option<&ChaveDoGrupo> {
        self.chaves.get(&self.epoca_atual)
    }

    /// A chave de uma época.
    #[must_use]
    pub fn chave(&self, epoca: u32) -> Option<&ChaveDoGrupo> {
        self.chaves.get(&epoca)
    }

    /// As chaves de mídia das duas épocas mais novas, para o
    /// `Decifrador::com_chaves` (que aceita a atual e a anterior).
    #[must_use]
    pub fn chaves_de_midia(&self) -> Vec<ChaveDaEpoca> {
        self.chaves
            .values()
            .rev()
            .take(2)
            .map(ChaveDoGrupo::chave_de_midia)
            .collect()
    }

    /// A chave de mídia da época atual, para o `Cifrador::novo_cego`.
    #[must_use]
    pub fn chave_de_midia_atual(&self) -> Option<ChaveDaEpoca> {
        self.chave_atual().map(ChaveDoGrupo::chave_de_midia)
    }

    /// Passa uma mensagem do servidor. As que não são cegas não fazem nada.
    /// `acaso` enche um buffer de bytes sorteados.
    pub fn receber(
        &mut self,
        mensagem: &ServerMessage,
        acaso: &mut dyn FnMut(&mut [u8]),
    ) -> Recebido {
        let mut recebido = Recebido::default();
        match mensagem {
            ServerMessage::CegoEstado { grupo, epoca } => {
                self.grupo = Some(*grupo);
                self.epoca_atual = self.epoca_atual.max(*epoca);
            }
            ServerMessage::CegoChaves { envelopes } => {
                recebido.chaves_novas = self.guardar(envelopes);
            }
            ServerMessage::CegoGire { epoca, membros } => {
                if let Some(nova) = self.gire(*epoca, membros, acaso) {
                    self.criei_a_primeira |= *epoca == 1;
                    recebido.por_assinar = self.assinar_o_que_sai(&nova, membros);
                    recebido.enviar.push(nova);
                }
            }
            ServerMessage::CegoFaltaChave { membro, epocas } => {
                let enviar = self.entregar(membro, epocas, acaso);
                for mensagem in &enviar {
                    recebido
                        .por_assinar
                        .extend(self.assinar_o_que_sai(mensagem, std::slice::from_ref(membro)));
                }
                recebido.enviar.extend(enviar);
            }
            ServerMessage::CegoEnvelopeDoConvite { envelope } => {
                // **Sela para si e não se registra** (2.0.6). Até aqui, quem
                // abria o convite assinava um auto-registro: numa época 1
                // (todo servidor novo da VPS) ele era uma segunda «origem», e
                // a lista acendia o alarme para todos, ela inclusive (relato
                // do dono, 05/12). Sem registro, a linha dela pede só que se
                // confira, em qualquer app que leia a lista, a 2.0.4 também:
                // é o que o ADR 0076 promete a quem entra pelo convite. O
                // servidor não exige registro, e quem selou o convite (o dono)
                // não estava ligado para registrar.
                let (novas, enviar) = self.abrir_o_convite(envelope, acaso);
                recebido.chaves_novas = novas;
                recebido.enviar.extend(enviar);
            }
            ServerMessage::CegoLista {
                entradas,
                de_novo,
                resposta,
            } => {
                self.receber_a_lista(entradas, *de_novo, *resposta);
                recebido.lista_mudou = true;
            }
            ServerMessage::CegoConviteCriado { token } => {
                recebido.convite_criado = Some(token.clone());
            }
            ServerMessage::CegoRemetente { remetente } => {
                recebido.remetente = Some(*remetente);
            }
            ServerMessage::CegoRecusado { motivo } => recebido.recusa = Some(*motivo),
            _ => {}
        }
        recebido
    }

    /// Os registros a assinar dos envelopes de uma mensagem que sai
    /// (`CegoNovaEpoca`, `CegoEntregar`), com os membros para quem se selou
    /// (eu entro sozinho).
    fn assinar_o_que_sai(
        &self,
        mensagem: &ClientMessage,
        membros: &[ChaveDeMembro],
    ) -> Vec<PorAssinar> {
        let envelopes = match mensagem {
            ClientMessage::CegoNovaEpoca { envelopes, .. }
            | ClientMessage::CegoEntregar { envelopes } => envelopes,
            _ => return Vec::new(),
        };
        let eu = self.eu_como_membro();
        let selagens: Vec<Selagem<'_>> = envelopes
            .iter()
            .filter_map(|envelope| {
                let membro = membros
                    .iter()
                    .find(|m| m.pessoa == envelope.para)
                    .or_else(|| eu.as_ref().filter(|eu| eu.pessoa == envelope.para))?;
                Some(Selagem { membro, envelope })
            })
            .collect();
        self.por_assinar(&selagens)
    }

    fn guardar(&mut self, envelopes: &[EnvelopeDaChave]) -> bool {
        let Some(grupo) = self.grupo else {
            return false;
        };
        let mut novas = false;
        for envelope in envelopes.iter().filter(|e| e.para == self.eu) {
            self.lista.meus_resumos.insert(
                envelope.epoca,
                quem_tem_a_chave::resumo_do_selado(&envelope.selado),
            );
            if self.chaves.contains_key(&envelope.epoca) {
                continue;
            }
            if let Ok(chave) = cego::abrir(
                &self.minha,
                &grupo,
                envelope.epoca,
                self.eu,
                &envelope.selado,
            ) {
                self.epoca_atual = self.epoca_atual.max(chave.epoca);
                self.chaves.insert(chave.epoca, chave);
                novas = true;
            }
        }
        novas
    }

    /// Sela `chave` para cada membro cujo material confere com a identidade.
    fn selar_para(
        &self,
        membros: &[ChaveDeMembro],
        chaves: &[&ChaveDoGrupo],
        acaso: &mut dyn FnMut(&mut [u8]),
    ) -> Vec<EnvelopeDaChave> {
        let Some(grupo) = self.grupo else {
            return Vec::new();
        };
        let mut envelopes = Vec::new();
        for membro in membros {
            let Ok(publica) = cego::conferir_material(&membro.identidade, &membro.material) else {
                continue;
            };
            for chave in chaves {
                let mut efemera = [0_u8; 32];
                acaso(&mut efemera);
                if let Ok(selado) = cego::selar(&publica, efemera, &grupo, membro.pessoa, chave) {
                    envelopes.push(EnvelopeDaChave {
                        para: membro.pessoa,
                        epoca: chave.epoca,
                        selado: selado.to_vec(),
                    });
                }
            }
        }
        envelopes
    }

    fn gire(
        &mut self,
        epoca: u32,
        membros: &[ChaveDeMembro],
        acaso: &mut dyn FnMut(&mut [u8]),
    ) -> Option<ClientMessage> {
        // Só a época seguinte à que este app tem, e só uma vez: a chave nova
        // vale quando o servidor a devolve selada (`CegoChaves`), e não antes
        // (outro membro pode ter girado primeiro).
        let seguinte = self.chaves.keys().next_back().map_or(1, |e| e + 1);
        if epoca != seguinte || self.grupo.is_none() {
            return None;
        }
        let mut bytes = [0_u8; 32];
        acaso(&mut bytes);
        let nova = ChaveDoGrupo {
            epoca,
            chave: bytes,
        };
        let mut envelopes = self.selar_para(membros, &[&nova], acaso);
        // Quem gira sempre recebe a sua, mesmo se o servidor não a listou.
        if !envelopes.iter().any(|e| e.para == self.eu) {
            let mut efemera = [0_u8; 32];
            acaso(&mut efemera);
            let grupo = self.grupo?;
            let selado =
                cego::selar(&self.minha.publica(), efemera, &grupo, self.eu, &nova).ok()?;
            envelopes.push(EnvelopeDaChave {
                para: self.eu,
                epoca,
                selado: selado.to_vec(),
            });
        }
        envelopes.truncate(MAX_ENVELOPES_POR_MENSAGEM);
        Some(ClientMessage::CegoNovaEpoca { epoca, envelopes })
    }

    fn entregar(
        &self,
        membro: &ChaveDeMembro,
        epocas: &[u32],
        acaso: &mut dyn FnMut(&mut [u8]),
    ) -> Vec<ClientMessage> {
        let chaves: Vec<&ChaveDoGrupo> = epocas.iter().filter_map(|e| self.chaves.get(e)).collect();
        if chaves.is_empty() || membro.pessoa == self.eu {
            return Vec::new();
        }
        self.selar_para(std::slice::from_ref(membro), &chaves, acaso)
            .chunks(MAX_ENVELOPES_POR_MENSAGEM)
            .map(|pedaco| ClientMessage::CegoEntregar {
                envelopes: pedaco.to_vec(),
            })
            .collect()
    }

    fn abrir_o_convite(
        &mut self,
        envelope: &[u8],
        acaso: &mut dyn FnMut(&mut [u8]),
    ) -> (bool, Vec<ClientMessage>) {
        let (Some(grupo), Some(segredo)) = (self.grupo, self.segredo_do_convite) else {
            return (false, Vec::new());
        };
        let Ok(chaves) = cego::abrir_convite(&segredo, &grupo, envelope) else {
            return (false, Vec::new());
        };
        let mut minhas = Vec::new();
        for chave in chaves {
            if self.chaves.contains_key(&chave.epoca) {
                continue;
            }
            let mut efemera = [0_u8; 32];
            acaso(&mut efemera);
            if let Ok(selado) = cego::selar(&self.minha.publica(), efemera, &grupo, self.eu, &chave)
            {
                minhas.push(EnvelopeDaChave {
                    para: self.eu,
                    epoca: chave.epoca,
                    selado: selado.to_vec(),
                });
            }
            self.primeira_do_convite |= chave.epoca == 1;
            self.epoca_atual = self.epoca_atual.max(chave.epoca);
            self.chaves.insert(chave.epoca, chave);
        }
        let novas = !minhas.is_empty();
        // As chaves do convite ficam guardadas no servidor, seladas para mim:
        // na próxima entrada elas voltam sem o link.
        let enviar = if novas {
            vec![ClientMessage::CegoEntregar { envelopes: minhas }]
        } else {
            Vec::new()
        };
        (novas, enviar)
    }

    /// O pedido de um convite com a chave: o segredo (que vai **só no link**,
    /// com [`cego::segredo_para_o_link`]) e a mensagem para o servidor.
    ///
    /// # Errors
    ///
    /// [`ErroCego::SemChave`] sem época nenhuma; [`ErroCego::Forma`] num
    /// servidor que não disse que é cego.
    pub fn convite(
        &self,
        observacao: String,
        entra_direto: bool,
        acaso: &mut dyn FnMut(&mut [u8]),
    ) -> Result<([u8; 32], ClientMessage), ErroCego> {
        let grupo = self.grupo.ok_or(ErroCego::Forma)?;
        let chaves: Vec<ChaveDoGrupo> = self
            .chaves
            .values()
            .rev()
            .take(MAX_EPOCAS_NO_CONVITE)
            .rev()
            .cloned()
            .collect();
        if chaves.is_empty() {
            return Err(ErroCego::SemChave(self.epoca_atual));
        }
        let mut segredo = [0_u8; 32];
        acaso(&mut segredo);
        let mut nonce = [0_u8; 12];
        acaso(&mut nonce);
        let envelope = cego::selar_convite(&segredo, nonce, &grupo, &chaves)?;
        Ok((
            segredo,
            ClientMessage::CegoCriarConvite {
                observacao,
                entra_direto,
                envelope,
            },
        ))
    }

    /// Cifra uma mensagem para o canal com a chave da época atual.
    ///
    /// # Errors
    ///
    /// [`ErroCego::SemChave`] («ainda sem a chave»: não dá para escrever),
    /// [`ErroCego::Longo`], ou [`ErroCego::Forma`] antes do `CegoEstado`.
    pub fn cifrar_corpo(
        &self,
        canal: ChannelId,
        conteudo: &Conteudo,
        acaso: &mut dyn FnMut(&mut [u8]),
    ) -> Result<String, ErroCego> {
        let grupo = self.grupo.ok_or(ErroCego::Forma)?;
        let chave = self
            .chave_atual()
            .ok_or(ErroCego::SemChave(self.epoca_atual))?;
        let mut nonce = [0_u8; 12];
        acaso(&mut nonce);
        cego::cifrar_corpo(chave, &grupo, canal, self.eu, nonce, conteudo)
    }

    /// Abre o corpo de uma mensagem de `autor` no canal.
    ///
    /// # Errors
    ///
    /// [`ErroCego::SemChave`] (ainda sem a chave daquela época),
    /// [`ErroCego::NaoAbriu`], [`ErroCego::Forma`].
    pub fn abrir_corpo(
        &self,
        canal: ChannelId,
        autor: PersonId,
        corpo: &str,
    ) -> Result<Conteudo, ErroCego> {
        let grupo = self.grupo.ok_or(ErroCego::Forma)?;
        cego::abrir_corpo(|e| self.chaves.get(&e), &grupo, canal, autor, corpo)
    }

    /// Um cifrador de anexo com a chave da época atual e um sal sorteado.
    ///
    /// # Errors
    ///
    /// [`ErroCego::SemChave`].
    pub fn cifrador_de_anexo(
        &self,
        acaso: &mut dyn FnMut(&mut [u8]),
    ) -> Result<cego::CifradorDeAnexo, ErroCego> {
        let chave = self
            .chave_atual()
            .ok_or(ErroCego::SemChave(self.epoca_atual))?;
        let mut sal = [0_u8; 32];
        acaso(&mut sal);
        Ok(cego::CifradorDeAnexo::novo(chave, sal))
    }

    /// Decifra um anexo inteiro.
    ///
    /// # Errors
    ///
    /// Os de [`cego::decifrar_anexo`].
    pub fn decifrar_anexo(&self, cifrado: &[u8]) -> Result<Vec<u8>, ErroCego> {
        cego::decifrar_anexo(|e| self.chaves.get(&e), cifrado)
    }
}

#[cfg(test)]
mod testes {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

    use super::*;
    use seele_proto::cego::{material, o_que_se_assina};
    use seele_proto::quem_tem_a_chave::Situacao;

    /// Um acaso de teste: sempre muda, nunca repete.
    fn acaso() -> impl FnMut(&mut [u8]) {
        let mut n = 0_u8;
        move |buf: &mut [u8]| {
            for b in buf.iter_mut() {
                n = n.wrapping_add(37);
                *b = n;
            }
        }
    }

    /// Uma pessoa com identidade Ed25519 (semente fixa) e o material dela.
    struct Pessoa {
        id: PersonId,
        semente: [u8; 32],
    }

    impl Pessoa {
        fn membro(&self) -> ChaveDeMembro {
            use ed25519_dalek::Signer as _;
            let identidade = ed25519_dalek::SigningKey::from_bytes(&self.semente);
            let publica = ChaveDeEnvelope::da_semente(&self.semente).publica();
            let assinatura = identidade.sign(&o_que_se_assina(&publica)).to_bytes();
            ChaveDeMembro {
                pessoa: self.id,
                identidade: identidade.verifying_key().as_bytes().to_vec(),
                material: material(&publica, &assinatura),
            }
        }
        fn chaveiro(&self) -> Chaveiro {
            let mut c = Chaveiro::novo(self.id, ChaveDeEnvelope::da_semente(&self.semente));
            c.receber(
                &ServerMessage::CegoEstado {
                    grupo: Grupo([1; 16]),
                    epoca: 0,
                },
                &mut |_| {},
            );
            c
        }
    }

    const DONO: Pessoa = Pessoa {
        id: PersonId(1),
        semente: [1; 32],
    };
    const MARIA: Pessoa = Pessoa {
        id: PersonId(2),
        semente: [2; 32],
    };

    /// O servidor de mentira: devolve os envelopes de cada um.
    fn chaves_para(envelopes: &[EnvelopeDaChave], para: PersonId) -> ServerMessage {
        ServerMessage::CegoChaves {
            envelopes: envelopes
                .iter()
                .filter(|e| e.para == para)
                .cloned()
                .collect(),
        }
    }

    #[test]
    fn o_dono_cria_a_primeira_epoca_e_maria_le_o_que_ele_escreveu() {
        let mut acaso = acaso();
        let mut dono = DONO.chaveiro();
        let mut maria = MARIA.chaveiro();
        let gire = ServerMessage::CegoGire {
            epoca: 1,
            membros: vec![DONO.membro(), MARIA.membro()],
        };
        let r = dono.receber(&gire, &mut acaso);
        let [ClientMessage::CegoNovaEpoca {
            epoca: 1,
            envelopes,
        }] = &r.enviar[..]
        else {
            panic!("{r:?}");
        };
        assert_eq!(envelopes.len(), 2);
        assert!(
            !dono.tem_a_chave(),
            "a chave só vale quando o servidor devolve"
        );
        assert!(
            dono.receber(&chaves_para(envelopes, DONO.id), &mut acaso)
                .chaves_novas
        );
        assert!(
            maria
                .receber(&chaves_para(envelopes, MARIA.id), &mut acaso)
                .chaves_novas
        );

        let corpo = dono
            .cifrar_corpo(ChannelId(1), &Conteudo::texto("bom dia"), &mut acaso)
            .unwrap();
        assert_eq!(
            maria
                .abrir_corpo(ChannelId(1), DONO.id, &corpo)
                .unwrap()
                .texto,
            "bom dia"
        );
    }

    #[test]
    fn quem_entra_depois_recebe_de_quem_tem_e_ate_la_fica_sem_a_chave() {
        let mut acaso = acaso();
        let mut dono = DONO.chaveiro();
        let r = dono.receber(
            &ServerMessage::CegoGire {
                epoca: 1,
                membros: vec![DONO.membro()],
            },
            &mut acaso,
        );
        let ClientMessage::CegoNovaEpoca { envelopes, .. } = &r.enviar[0] else {
            panic!()
        };
        dono.receber(&chaves_para(envelopes, DONO.id), &mut acaso);
        let corpo = dono
            .cifrar_corpo(ChannelId(3), &Conteudo::texto("antes de Maria"), &mut acaso)
            .unwrap();

        let mut maria = MARIA.chaveiro();
        maria.receber(
            &ServerMessage::CegoEstado {
                grupo: Grupo([1; 16]),
                epoca: 1,
            },
            &mut acaso,
        );
        assert_eq!(
            maria.abrir_corpo(ChannelId(3), DONO.id, &corpo),
            Err(ErroCego::SemChave(1))
        );
        assert_eq!(
            maria.cifrar_corpo(ChannelId(3), &Conteudo::texto("x"), &mut acaso),
            Err(ErroCego::SemChave(1))
        );
        let r = dono.receber(
            &ServerMessage::CegoFaltaChave {
                membro: MARIA.membro(),
                epocas: vec![1, 9],
            },
            &mut acaso,
        );
        let [ClientMessage::CegoEntregar { envelopes }] = &r.enviar[..] else {
            panic!("{r:?}")
        };
        assert_eq!(envelopes.len(), 1, "só a época que o dono tem");
        assert!(
            maria
                .receber(&chaves_para(envelopes, MARIA.id), &mut acaso)
                .chaves_novas
        );
        assert_eq!(
            maria
                .abrir_corpo(ChannelId(3), DONO.id, &corpo)
                .unwrap()
                .texto,
            "antes de Maria"
        );
    }

    #[test]
    fn o_giro_deixa_quem_saiu_sem_a_chave_nova_e_a_velha_continua_abrindo() {
        let mut acaso = acaso();
        let mut dono = DONO.chaveiro();
        let mut maria = MARIA.chaveiro();
        let r = dono.receber(
            &ServerMessage::CegoGire {
                epoca: 1,
                membros: vec![DONO.membro(), MARIA.membro()],
            },
            &mut acaso,
        );
        let ClientMessage::CegoNovaEpoca { envelopes, .. } = &r.enviar[0] else {
            panic!()
        };
        dono.receber(&chaves_para(envelopes, DONO.id), &mut acaso);
        maria.receber(&chaves_para(envelopes, MARIA.id), &mut acaso);
        let velho = dono
            .cifrar_corpo(ChannelId(1), &Conteudo::texto("velho"), &mut acaso)
            .unwrap();

        // Maria foi banida: o servidor pede a época 2 sem ela.
        let r = dono.receber(
            &ServerMessage::CegoGire {
                epoca: 2,
                membros: vec![DONO.membro()],
            },
            &mut acaso,
        );
        let ClientMessage::CegoNovaEpoca {
            epoca: 2,
            envelopes,
        } = &r.enviar[0]
        else {
            panic!()
        };
        assert!(envelopes.iter().all(|e| e.para != MARIA.id));
        dono.receber(&chaves_para(envelopes, DONO.id), &mut acaso);
        assert_eq!(dono.epoca_atual(), 2);
        let novo = dono
            .cifrar_corpo(ChannelId(1), &Conteudo::texto("novo"), &mut acaso)
            .unwrap();
        assert_eq!(
            maria.abrir_corpo(ChannelId(1), DONO.id, &novo),
            Err(ErroCego::SemChave(2))
        );
        assert_eq!(
            dono.abrir_corpo(ChannelId(1), DONO.id, &velho)
                .unwrap()
                .texto,
            "velho"
        );
        // Um segundo pedido da mesma época (outro já girou) não gira de novo.
        assert!(dono
            .receber(
                &ServerMessage::CegoGire {
                    epoca: 2,
                    membros: vec![DONO.membro()]
                },
                &mut acaso
            )
            .enviar
            .is_empty());
    }

    #[test]
    fn o_convite_com_a_chave_abre_na_hora_e_fica_guardado_selado() {
        let mut acaso = acaso();
        let mut dono = DONO.chaveiro();
        let r = dono.receber(
            &ServerMessage::CegoGire {
                epoca: 1,
                membros: vec![DONO.membro()],
            },
            &mut acaso,
        );
        let ClientMessage::CegoNovaEpoca { envelopes, .. } = &r.enviar[0] else {
            panic!()
        };
        dono.receber(&chaves_para(envelopes, DONO.id), &mut acaso);
        let (segredo, pedido) = dono.convite("Maria".into(), true, &mut acaso).unwrap();
        let ClientMessage::CegoCriarConvite { envelope, .. } = pedido else {
            panic!()
        };

        let mut maria = MARIA.chaveiro().com_segredo_do_convite(segredo);
        let r = maria.receber(
            &ServerMessage::CegoEnvelopeDoConvite { envelope },
            &mut acaso,
        );
        assert!(r.chaves_novas);
        assert!(maria.tem_a_chave());
        let [ClientMessage::CegoEntregar { envelopes }] = &r.enviar[..] else {
            panic!("{r:?}")
        };
        assert!(envelopes.iter().all(|e| e.para == MARIA.id));
        // O que ela selou para si abre numa entrada nova, sem o link.
        let mut de_novo = MARIA.chaveiro();
        assert!(
            de_novo
                .receber(&chaves_para(envelopes, MARIA.id), &mut acaso)
                .chaves_novas
        );
    }

    #[test]
    fn material_torto_nao_recebe_envelope() {
        let mut acaso = acaso();
        let mut dono = DONO.chaveiro();
        let mut torta = MARIA.membro();
        torta.material[3] ^= 1;
        let r = dono.receber(
            &ServerMessage::CegoGire {
                epoca: 1,
                membros: vec![DONO.membro(), torta],
            },
            &mut acaso,
        );
        let ClientMessage::CegoNovaEpoca { envelopes, .. } = &r.enviar[0] else {
            panic!()
        };
        assert_eq!(envelopes.len(), 1);
        assert_eq!(envelopes[0].para, DONO.id);
    }

    #[test]
    fn a_midia_e_o_anexo_usam_as_chaves_do_chaveiro() {
        let mut acaso = acaso();
        let mut dono = DONO.chaveiro();
        let r = dono.receber(
            &ServerMessage::CegoGire {
                epoca: 1,
                membros: vec![DONO.membro()],
            },
            &mut acaso,
        );
        let ClientMessage::CegoNovaEpoca { envelopes, .. } = &r.enviar[0] else {
            panic!()
        };
        dono.receber(&chaves_para(envelopes, DONO.id), &mut acaso);
        let mut cifrador = seele_proto::cifra_de_midia::Cifrador::novo_cego(
            &dono.chave_de_midia_atual().unwrap(),
            5,
        );
        let quadro = cifrador
            .cifrar(seele_proto::cifra_de_midia::Carga::Voz, b"opus")
            .unwrap();
        let mut decifrador =
            seele_proto::cifra_de_midia::Decifrador::com_chaves(&dono.chaves_de_midia());
        assert_eq!(
            decifrador
                .decifrar_cego(seele_proto::cifra_de_midia::Carga::Voz, &quadro)
                .unwrap(),
            (5, b"opus".to_vec())
        );
        let mut anexo = dono.cifrador_de_anexo(&mut acaso).unwrap();
        let mut cifrado = anexo.cabecalho().to_vec();
        cifrado.extend(anexo.bloco(b"conteudo", true).unwrap());
        assert_eq!(dono.decifrar_anexo(&cifrado).unwrap(), b"conteudo");
    }

    // ---- a lista de quem tem a chave (o 17) ----

    impl Pessoa {
        fn assinante(&self) -> ed25519_dalek::SigningKey {
            ed25519_dalek::SigningKey::from_bytes(&self.semente)
        }

        fn chaveiro_que_registra(&self) -> Chaveiro {
            let membro = self.membro();
            let mut c = self
                .chaveiro()
                .com_identidade(membro.identidade, membro.material);
            c.conhecer_nomes([(DONO.id, "Dono".to_owned()), (MARIA.id, "Maria".to_owned())]);
            c.agora(1_796_300_000);
            c
        }

        /// Assina o que o chaveiro pediu e devolve os `CegoRegistrar`.
        fn assinar(
            &self,
            chaveiro: &mut Chaveiro,
            por_assinar: Vec<PorAssinar>,
        ) -> Vec<ClientMessage> {
            use ed25519_dalek::Signer as _;
            let assinados = por_assinar
                .into_iter()
                .map(|mut p| {
                    p.registro.assinatura = self.assinante().sign(&p.assinar).to_bytes().to_vec();
                    p.registro
                })
                .collect();
            chaveiro.registrar(assinados)
        }
    }

    fn lista_vazia() -> ServerMessage {
        ServerMessage::CegoLista {
            entradas: vec![],
            de_novo: true,
            resposta: false,
        }
    }

    /// O servidor de mentira guardando: envelope e registro viram linhas.
    fn linhas(envelopes: &[EnvelopeDaChave], registrar: &[ClientMessage]) -> Vec<EntradaDaLista> {
        let registros: Vec<&RegistroDaChave> = registrar
            .iter()
            .flat_map(|m| match m {
                ClientMessage::CegoRegistrar { registros } => registros.iter().collect(),
                _ => Vec::new(),
            })
            .collect();
        envelopes
            .iter()
            .map(|e| EntradaDaLista {
                epoca: e.epoca,
                para: e.para,
                registro: registros
                    .iter()
                    .find(|r| r.epoca == e.epoca && r.para == e.para)
                    .map(|r| (*r).clone()),
            })
            .collect()
    }

    #[test]
    fn num_servidor_sem_a_lista_o_chaveiro_sela_sem_registrar() {
        let mut acaso = acaso();
        let mut dono = DONO.chaveiro_que_registra();
        let r = dono.receber(
            &ServerMessage::CegoGire {
                epoca: 1,
                membros: vec![DONO.membro()],
            },
            &mut acaso,
        );
        assert_eq!(r.enviar.len(), 1);
        assert!(
            r.por_assinar.is_empty(),
            "um servidor 2.0.0 não guarda registro"
        );
        assert!(!dono.servidor_mostra_a_lista());
        assert!(dono.lista_conferida().is_none());
    }

    #[test]
    fn com_a_lista_cada_envelope_ganha_um_registro_e_tudo_confere() {
        let mut acaso = acaso();
        let mut dono = DONO.chaveiro_que_registra();
        let mut maria = MARIA.chaveiro_que_registra();
        dono.receber(&lista_vazia(), &mut acaso);
        maria.receber(&lista_vazia(), &mut acaso);
        assert!(dono.servidor_mostra_a_lista());

        // O dono cria a primeira época, sela para os dois e registra.
        let r = dono.receber(
            &ServerMessage::CegoGire {
                epoca: 1,
                membros: vec![DONO.membro(), MARIA.membro()],
            },
            &mut acaso,
        );
        let [ClientMessage::CegoNovaEpoca { envelopes, .. }] = &r.enviar[..] else {
            panic!("{r:?}");
        };
        assert_eq!(r.por_assinar.len(), 2);
        assert_eq!(r.por_assinar[1].registro.nome_para, "Maria");
        let envelopes = envelopes.clone();
        let registrar = DONO.assinar(&mut dono, r.por_assinar);
        assert_eq!(registrar.len(), 1);

        // O servidor devolve as chaves e a lista: a resposta ao dono, e a
        // linha a linha à Maria.
        dono.receber(&chaves_para(&envelopes, DONO.id), &mut acaso);
        maria.receber(&chaves_para(&envelopes, MARIA.id), &mut acaso);
        let entradas = linhas(&envelopes, &registrar);
        assert!(entradas.iter().all(|e| e.registro.is_some()));
        dono.receber(
            &ServerMessage::CegoLista {
                entradas: entradas.clone(),
                de_novo: false,
                resposta: true,
            },
            &mut acaso,
        );
        maria.receber(
            &ServerMessage::CegoLista {
                entradas,
                de_novo: false,
                resposta: false,
            },
            &mut acaso,
        );
        let do_dono = dono.lista_conferida().unwrap();
        let da_maria = maria.lista_conferida().unwrap();
        assert_eq!(do_dono.codigo, da_maria.codigo);
        for lista in [&do_dono, &da_maria] {
            assert_eq!(lista.alarmes + lista.para_conferir, 0, "{lista:#?}");
            assert!(lista.sumidas.is_empty());
            assert_eq!(lista.pessoas.len(), 2);
        }
        let maria_na_lista = da_maria
            .pessoas
            .iter()
            .find(|p| p.pessoa == MARIA.id)
            .unwrap();
        assert_eq!(maria_na_lista.adicionada_por, Some(DONO.id));
        assert_eq!(
            maria_na_lista.nome_de_quem_adicionou.as_deref(),
            Some("Dono")
        );
    }

    /// **O servidor novo da VPS** (relato do dono, 05/12): o dono cria a
    /// época 1 sozinho, cria o convite com a chave e sai; Maria abre o
    /// convite. Devolve o dono, Maria, as linhas que o servidor guardaria e
    /// os envelopes que Maria selou para si.
    fn a_vps_com_a_convidada(
        acaso: &mut dyn FnMut(&mut [u8]),
    ) -> (
        Chaveiro,
        Chaveiro,
        Vec<EntradaDaLista>,
        Vec<EnvelopeDaChave>,
        Recebido,
    ) {
        let mut dono = DONO.chaveiro_que_registra();
        dono.receber(&lista_vazia(), acaso);
        let r = dono.receber(
            &ServerMessage::CegoGire {
                epoca: 1,
                membros: vec![DONO.membro()],
            },
            acaso,
        );
        let [ClientMessage::CegoNovaEpoca { envelopes, .. }] = &r.enviar[..] else {
            panic!("{r:?}");
        };
        let do_dono = envelopes.clone();
        let registrar = DONO.assinar(&mut dono, r.por_assinar);
        dono.receber(&chaves_para(&do_dono, DONO.id), acaso);
        let (segredo, pedido) = dono.convite("Maria".into(), true, acaso).unwrap();
        let ClientMessage::CegoCriarConvite { envelope, .. } = pedido else {
            panic!()
        };
        let mut maria = MARIA
            .chaveiro_que_registra()
            .com_segredo_do_convite(segredo);
        maria.receber(&lista_vazia(), acaso);
        let r = maria.receber(&ServerMessage::CegoEnvelopeDoConvite { envelope }, acaso);
        let [ClientMessage::CegoEntregar { envelopes }] = &r.enviar[..] else {
            panic!("{r:?}");
        };
        let da_maria = envelopes.clone();
        let entradas = linhas(&do_dono, &registrar)
            .into_iter()
            .chain(linhas(&da_maria, &[]))
            .collect();
        (dono, maria, entradas, da_maria, r)
    }

    fn com_a_lista(chaveiro: &mut Chaveiro, entradas: &[EntradaDaLista]) -> ListaConferida {
        chaveiro.receber(
            &ServerMessage::CegoLista {
                entradas: entradas.to_vec(),
                de_novo: true,
                resposta: false,
            },
            &mut acaso(),
        );
        chaveiro.lista_conferida().unwrap()
    }

    #[test]
    fn quem_abre_o_convite_sela_para_si_sem_se_registrar_e_ninguem_ve_alarme() {
        let mut acaso = acaso();
        let (mut dono, mut maria, entradas, _, r) = a_vps_com_a_convidada(&mut acaso);
        assert!(maria.tem_a_chave());
        assert!(
            r.por_assinar.is_empty(),
            "quem abre o convite não assina auto-registro: {:?}",
            r.por_assinar.len()
        );
        assert!(!r
            .enviar
            .iter()
            .any(|m| matches!(m, ClientMessage::CegoRegistrar { .. })));
        // O dono, Maria e um terceiro que não sabe de nada (como a 2.0.4).
        let mut terceiro = DONO.chaveiro_que_registra();
        for (quem, chaveiro) in [
            ("dono", &mut dono),
            ("maria", &mut maria),
            ("terceiro", &mut terceiro),
        ] {
            let lista = com_a_lista(chaveiro, &entradas);
            assert!(!lista.duas_origens, "{quem}: {lista:#?}");
            assert_eq!(lista.alarmes, 0, "{quem}");
            let dela = lista.pessoas.iter().find(|p| p.pessoa == MARIA.id).unwrap();
            assert_eq!(dela.situacao, Situacao::SemRegistro, "{quem}");
            assert!(!dela.criou_a_chave, "{quem}");
        }
    }

    #[test]
    fn o_auto_registro_antigo_da_convidada_nao_acende_para_quem_sabe_e_acende_para_quem_nao_sabe() {
        let mut acaso = acaso();
        let (mut dono, mut maria, mut entradas, da_maria, _) = a_vps_com_a_convidada(&mut acaso);
        // Como a 2.0.4 fazia: Maria assina o auto-registro do que selou.
        let entregar = ClientMessage::CegoEntregar {
            envelopes: da_maria.clone(),
        };
        let por_assinar = maria.assinar_o_que_sai(&entregar, &[]);
        assert_eq!(por_assinar.len(), 1);
        let registrar = MARIA.assinar(&mut maria, por_assinar);
        entradas.retain(|e| e.para != MARIA.id);
        entradas.extend(linhas(&da_maria, &registrar));
        assert!(dono.criei_a_primeira && maria.primeira_do_convite);
        for (quem, chaveiro) in [("dono", &mut dono), ("maria", &mut maria)] {
            let lista = com_a_lista(chaveiro, &entradas);
            assert!(!lista.duas_origens, "{quem}: {lista:#?}");
            let do_dono = lista.pessoas.iter().find(|p| p.pessoa == DONO.id).unwrap();
            assert!(
                do_dono.criou_a_chave && do_dono.situacao == Situacao::Conferida,
                "{quem}: {lista:#?}"
            );
        }
        // Um terceiro (ou quem voltou numa sessão nova) não sabe: duas origens.
        let mut terceiro = DONO.chaveiro_que_registra();
        assert!(com_a_lista(&mut terceiro, &entradas).duas_origens);
    }

    #[test]
    fn a_entrega_que_o_servidor_esconde_aparece_para_quem_a_fez() {
        let mut acaso = acaso();
        let mut dono = DONO.chaveiro_que_registra();
        dono.receber(&lista_vazia(), &mut acaso);
        let r = dono.receber(
            &ServerMessage::CegoGire {
                epoca: 1,
                membros: vec![DONO.membro(), MARIA.membro()],
            },
            &mut acaso,
        );
        let [ClientMessage::CegoNovaEpoca { envelopes, .. }] = &r.enviar[..] else {
            panic!();
        };
        let envelopes = envelopes.clone();
        let registrar = DONO.assinar(&mut dono, r.por_assinar);
        dono.receber(&chaves_para(&envelopes, DONO.id), &mut acaso);
        // O servidor responde só com a linha do dono: a da Maria some.
        let so_a_minha: Vec<EntradaDaLista> = linhas(&envelopes, &registrar)
            .into_iter()
            .filter(|e| e.para == DONO.id)
            .collect();
        dono.receber(
            &ServerMessage::CegoLista {
                entradas: so_a_minha,
                de_novo: false,
                resposta: true,
            },
            &mut acaso,
        );
        let lista = dono.lista_conferida().unwrap();
        assert_eq!(lista.sumidas.len(), 1);
        assert_eq!(lista.sumidas[0].para, MARIA.id);
    }

    #[test]
    fn a_linha_do_envelope_que_chega_depois_nao_apaga_o_registro() {
        let mut acaso = acaso();
        let mut dono = DONO.chaveiro_que_registra();
        dono.receber(&lista_vazia(), &mut acaso);
        let r = dono.receber(
            &ServerMessage::CegoGire {
                epoca: 1,
                membros: vec![DONO.membro()],
            },
            &mut acaso,
        );
        let [ClientMessage::CegoNovaEpoca { envelopes, .. }] = &r.enviar[..] else {
            panic!();
        };
        let envelopes = envelopes.clone();
        let registrar = DONO.assinar(&mut dono, r.por_assinar);
        dono.receber(&chaves_para(&envelopes, DONO.id), &mut acaso);
        let com = linhas(&envelopes, &registrar);
        dono.receber(
            &ServerMessage::CegoLista {
                entradas: com,
                de_novo: false,
                resposta: true,
            },
            &mut acaso,
        );
        dono.receber(
            &ServerMessage::CegoLista {
                entradas: linhas(&envelopes, &[]),
                de_novo: false,
                resposta: false,
            },
            &mut acaso,
        );
        let lista = dono.lista_conferida().unwrap();
        assert_eq!(
            lista.pessoas[0].situacao,
            quem_tem_a_chave::Situacao::Conferida
        );
    }
}
