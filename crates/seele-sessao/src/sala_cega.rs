//! **O servidor cego dentro do `Room`** (ADR 0076), o mesmo no app e na página.
//!
//! O `Room` não abre nada sozinho sem a feature `cego`: ele guarda o corpo
//! cifrado de cada mensagem cega (`cego1:…`), a mostra **trancada** («ainda
//! sem a chave») e espera que alguém de fora a abra
//! ([`Room::mensagens_trancadas`] → [`Room::abrir_mensagem`]). É o caminho da
//! página: o `seele_web.wasm` não leva a cripto, e o `seele_web_cifra.wasm`
//! abre e devolve.
//!
//! Com a feature `cego` (o app nativo), a casca **arma** o `Room` com a chave
//! de envelope da pessoa ([`Room::armar_cego`]) e ele passa a ter o
//! [`Chaveiro`](crate::cego::Chaveiro): dobra as `Cego*` nele, guarda o que
//! mandar ao servidor ([`Room::cego_a_mandar`]) e abre as trancadas sozinho
//! quando a chave chega — pela mesma [`Room::abrir_mensagem`] que a página
//! chama. Os dois caminhos dão o mesmo `Room` (o teste
//! `os_dois_caminhos_dao_o_mesmo_retrato`).
//!
//! # O que fica aqui, e não no chaveiro
//!
//! O que a interface lê ([`RetratoCego`], [`VistaCega`]): se o servidor é
//! cego, se este app tem a chave, as épocas, o aviso ao dono na primeira
//! época, a última recusa. Sem a feature, o espelho do chaveiro chega por
//! [`Room::chaves_do_chaveiro`].

use seele_proto::cego::{RecusaCega, PREFIXO_DO_CORPO};
use seele_proto::control::{ClientMessage, ServerMessage};
use seele_proto::ids::{ChannelId, MessageId, PersonId};
use seele_proto::quem_tem_a_chave::ListaConferida;

use crate::state::{Changed, Room};

/// Se um corpo é um corpo cego (`cego1:…`). Só o prefixo: abrir é do chaveiro.
#[must_use]
pub fn e_corpo_cego(corpo: &str) -> bool {
    corpo.starts_with(PREFIXO_DO_CORPO)
}

/// Se a mensagem do servidor é uma das cegas (ADR 0076), que a casca entrega
/// ao chaveiro quando o `Room` não está armado.
#[must_use]
pub const fn e_mensagem_cega(mensagem: &ServerMessage) -> bool {
    matches!(
        mensagem,
        ServerMessage::CegoEstado { .. }
            | ServerMessage::CegoChaves { .. }
            | ServerMessage::CegoGire { .. }
            | ServerMessage::CegoFaltaChave { .. }
            | ServerMessage::CegoEnvelopeDoConvite { .. }
            | ServerMessage::CegoConviteCriado { .. }
            | ServerMessage::CegoRemetente { .. }
            | ServerMessage::CegoRecusado { .. }
            | ServerMessage::CegoLista { .. }
    )
}

/// Em que pé está uma mensagem cega.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Abertura {
    /// Abriu: o `body` da mensagem é o texto de verdade.
    Aberta,
    /// Ainda sem a chave da época dela: abre sozinha quando a chave chegar.
    SemChave,
    /// Não abre com a chave que este app tem: um byte mudado, outro canal ou
    /// outro autor. Não é «ainda sem a chave», e não volta a ser tentada.
    NaoAbriu,
}

/// O que o `Room` guarda de uma mensagem cega.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MensagemCega {
    /// O corpo como chegou (`cego1:…`): é por ele que ela abre depois.
    pub cifrado: String,
    /// Se abriu.
    pub abertura: Abertura,
    /// Chegou ao vivo (não do histórico) e de outra pessoa: se, ao abrir, ela
    /// chamar quem está logado, o aviso da menção sobe nessa hora.
    pub aviso_ao_abrir: bool,
}

/// O arquivo de verdade de uma mensagem cega, de dentro do corpo cifrado:
/// o servidor só vê o nome e o tipo neutros.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AnexoReal {
    /// O nome.
    pub nome: String,
    /// O tipo declarado.
    pub tipo: String,
    /// O tamanho em claro.
    pub tamanho: u64,
}

/// Uma mensagem aberta, como quem abriu a devolve ao `Room`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Aberta {
    /// O texto.
    pub texto: String,
    /// O arquivo, se houver.
    pub anexo: Option<AnexoReal>,
}

/// Uma mensagem que espera a chave: o que quem abre de fora precisa.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Trancada {
    /// O canal (vai nos dados associados).
    pub canal: ChannelId,
    /// A mensagem.
    pub id: MessageId,
    /// Quem escreveu (vai nos dados associados).
    pub autor: PersonId,
    /// O corpo cifrado, para conferir na volta.
    pub corpo: String,
}

/// Um convite com a chave que o servidor criou: o link leva `convite=token`
/// e `cego=segredo`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ConviteCriado {
    /// O token do convite.
    pub token: String,
    /// O segredo para o `cego=` do link (base64url), quando quem pediu foi
    /// este `Room` armado. `None` quando quem guarda o segredo é a casca.
    pub segredo: Option<String>,
}

/// O que este `Room` sabe do servidor cego.
#[derive(Debug, Clone, Default)]
pub struct SalaCega {
    /// O servidor disse que é cego (`CegoEstado`).
    pub servidor_cego: bool,
    /// A casca já sabe que é cego (a impressão lembrada, ou o `cego=` do
    /// link) e o `CegoEstado` ainda não chegou: nada sai em claro.
    pub esperado: bool,
    /// A época atual do servidor (0: o dono ainda não criou a primeira).
    pub epoca_do_servidor: u32,
    /// Se o chaveiro tem a chave da época atual.
    pub tem_a_chave: bool,
    /// As épocas que o chaveiro tem.
    pub epocas: Vec<u32>,
    /// Este app criou a primeira época (é o dono): a interface diz que
    /// perder todos os aparelhos é perder o histórico.
    pub aviso_ao_dono: bool,
    /// A última recusa cega do servidor.
    pub recusa: Option<RecusaCega>,
    /// Sobe a cada chave nova: quem cifra e decifra mídia refaz os seus.
    pub marca_das_chaves: u64,
    /// **A lista de quem tem a chave, conferida** (o 17): `None` enquanto o
    /// servidor não a mandou (um servidor 2.0.0 nunca manda).
    pub lista: Option<ListaConferida>,
    a_mandar: Vec<ClientMessage>,
    convites: Vec<ConviteCriado>,
    remetentes: Vec<u32>,
    #[cfg(feature = "cego")]
    armado: Option<armado::Armado>,
}

/// O retrato do servidor cego, para a interface. `None` num servidor comum.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct RetratoCego {
    /// Se este app tem a chave da época atual (sem ela, não dá para escrever).
    pub tem_a_chave: bool,
    /// A época atual do servidor.
    pub epoca: u32,
    /// As épocas que este app tem.
    pub epocas: Vec<u32>,
    /// Sabe-se que é cego e o servidor ainda não confirmou: espere.
    pub esperando: bool,
    /// Mostre ao dono o aviso da primeira época.
    pub aviso_ao_dono: bool,
    /// A última recusa cega.
    pub recusa: Option<RecusaCega>,
    /// Sobe a cada chave nova.
    pub marca_das_chaves: u64,
    /// **Quem tem a chave**, conferida por este app. `None` num servidor que
    /// não guarda a lista (o 2.0.0): a interface diz isso em palavras simples.
    pub lista: Option<ListaConferida>,
}

/// O que a interface desenha de uma mensagem cega. `None` numa comum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct VistaCega {
    /// «Ainda sem a chave»: o corpo está vazio e abre sozinho depois.
    pub trancada: bool,
    /// Não abriu com a chave que há: não vai abrir.
    pub nao_abriu: bool,
}

/// A vista cega de uma mensagem.
#[must_use]
pub fn vista_cega(mensagem: &crate::state::Message) -> Option<VistaCega> {
    mensagem.cego.as_ref().map(|cega| VistaCega {
        trancada: cega.abertura == Abertura::SemChave,
        nao_abriu: cega.abertura == Abertura::NaoAbriu,
    })
}

/// O retrato cego da sala.
#[must_use]
pub fn retrato_cego(room: &Room) -> Option<RetratoCego> {
    let cego = &room.cego;
    (cego.servidor_cego || cego.esperado).then(|| RetratoCego {
        tem_a_chave: cego.tem_a_chave,
        epoca: cego.epoca_do_servidor,
        epocas: cego.epocas.clone(),
        esperando: cego.esperado && !cego.servidor_cego,
        aviso_ao_dono: cego.aviso_ao_dono,
        recusa: cego.recusa,
        marca_das_chaves: cego.marca_das_chaves,
        lista: cego.lista.clone(),
    })
}

impl Room {
    /// A casca sabe que este servidor é cego antes do `CegoEstado` (a
    /// impressão do certificado lembrada, ou o `cego=` do link): até ele
    /// chegar, nada sai em claro ([`Self::pode_mandar_em_claro`]).
    pub fn esperar_cego(&mut self) {
        self.cego.esperado = true;
    }

    /// Se dá para mandar texto e anexo **em claro**: só num servidor que não
    /// é cego nem se espera que seja.
    #[must_use]
    pub const fn pode_mandar_em_claro(&self) -> bool {
        !self.cego.servidor_cego && !self.cego.esperado
    }

    /// Se o servidor disse que é cego.
    #[must_use]
    pub const fn e_cego(&self) -> bool {
        self.cego.servidor_cego
    }

    /// O que mandar ao servidor que as `Cego*` provocaram (só num `Room`
    /// armado). Drenado depois de cada dobra, como as transferências.
    pub fn cego_a_mandar(&mut self) -> Vec<ClientMessage> {
        std::mem::take(&mut self.cego.a_mandar)
    }

    /// Os convites com a chave que o servidor criou, drenados.
    pub fn convites_criados(&mut self) -> Vec<ConviteCriado> {
        std::mem::take(&mut self.cego.convites)
    }

    /// Os remetentes de mídia que o servidor deu (`CegoRemetente`), drenados,
    /// na ordem dos pedidos.
    pub fn remetentes_chegados(&mut self) -> Vec<u32> {
        std::mem::take(&mut self.cego.remetentes)
    }

    /// O dono leu o aviso da primeira época.
    pub fn dispensar_aviso_ao_dono(&mut self) -> bool {
        std::mem::replace(&mut self.cego.aviso_ao_dono, false)
    }

    /// O espelho do chaveiro, de quem o tem fora do `Room` (a página).
    /// `criou_a_primeira` quando este app respondeu ao `CegoGire` da época 1.
    pub fn chaves_do_chaveiro(
        &mut self,
        tem_a_chave: bool,
        epoca_atual: u32,
        epocas: Vec<u32>,
        criou_a_primeira: bool,
    ) -> Changed {
        let mut changed = Changed::default();
        let novas = epocas.iter().any(|e| !self.cego.epocas.contains(e));
        let cego = &mut self.cego;
        if novas {
            cego.marca_das_chaves = cego.marca_das_chaves.wrapping_add(1);
        }
        let antes = (cego.tem_a_chave, cego.epoca_do_servidor, cego.aviso_ao_dono);
        cego.tem_a_chave = tem_a_chave;
        cego.epoca_do_servidor = cego.epoca_do_servidor.max(epoca_atual);
        cego.epocas = epocas;
        cego.aviso_ao_dono |= criou_a_primeira;
        changed.server =
            novas || antes != (cego.tem_a_chave, cego.epoca_do_servidor, cego.aviso_ao_dono);
        changed
    }

    /// **O espelho da lista conferida**, de quem a confere fora do `Room` (a
    /// página, pelo `.wasm` do cego).
    pub fn lista_do_chaveiro(&mut self, lista: Option<ListaConferida>) -> Changed {
        let mut changed = Changed::default();
        if self.cego.lista != lista {
            self.cego.lista = lista;
            changed.server = true;
        }
        changed
    }

    /// Os nomes que este `Room` conhece, para o registro de quem recebe a
    /// chave: o dos membros, e por cima o de quem está aqui.
    #[must_use]
    pub fn nomes_conhecidos(&self) -> Vec<(PersonId, String)> {
        let mut nomes: std::collections::BTreeMap<PersonId, String> = self.membros.clone();
        for (id, pessoa) in &self.people {
            nomes.insert(*id, pessoa.nickname.clone());
        }
        nomes.into_iter().collect()
    }

    /// As mensagens cegas que esperam a chave, de todos os canais.
    #[must_use]
    pub fn mensagens_trancadas(&self) -> Vec<Trancada> {
        self.mensagens
            .values()
            .flatten()
            .filter_map(|mensagem| {
                let cega = mensagem.cego.as_ref()?;
                (cega.abertura == Abertura::SemChave).then(|| Trancada {
                    canal: mensagem.channel,
                    id: mensagem.id,
                    autor: mensagem.author,
                    corpo: cega.cifrado.clone(),
                })
            })
            .collect()
    }

    /// **Uma mensagem trancada, aberta por quem tem a chave.** `corpo` é o
    /// cifrado que ela tinha quando foi aberta: se ela foi editada no meio do
    /// caminho, a abertura velha não vale. `None` em `aberta` é «não abriu»
    /// (não é falta de chave: não volta a ser tentada).
    ///
    /// O texto vira o `body`; o anexo de verdade troca o nome, o tipo e o
    /// tamanho neutros do `attachment`; a menção é conferida aqui, e o aviso
    /// sobe se a mensagem chegou ao vivo enquanto estava trancada.
    pub fn abrir_mensagem(
        &mut self,
        canal: ChannelId,
        id: MessageId,
        corpo: &str,
        aberta: Option<Aberta>,
    ) -> Changed {
        let mut changed = Changed::default();
        let mencionavel = self.apelido_mencionavel();
        let Some(mensagem) = self
            .mensagens
            .get_mut(&canal)
            .and_then(|lista| lista.iter_mut().find(|m| m.id == id))
        else {
            return changed;
        };
        let Some(cega) = mensagem.cego.as_mut() else {
            return changed;
        };
        if cega.cifrado != corpo || cega.abertura != Abertura::SemChave {
            return changed;
        }
        let Some(aberta) = aberta else {
            cega.abertura = Abertura::NaoAbriu;
            changed.messages = true;
            return changed;
        };
        cega.abertura = Abertura::Aberta;
        let avisar = std::mem::replace(&mut cega.aviso_ao_abrir, false);
        mensagem.mentions_me = !mensagem.own
            && mencionavel.is_some_and(|(base, tag)| {
                crate::mencao::menciona(&aberta.texto, &base, tag.as_deref())
            });
        mensagem.body = aberta.texto;
        if let (Some(anexo), Some(real)) = (mensagem.attachment.as_mut(), aberta.anexo) {
            anexo.file_name = real.nome;
            anexo.declared_type = real.tipo;
            anexo.byte_size = real.tamanho;
        }
        if avisar && mensagem.mentions_me {
            self.notice = Some(crate::state::Notice {
                severity: seele_proto::control::AlertSeverity::Info,
                reason: seele_proto::control::AlertReason::Mentioned,
                operator_text: None,
            });
            changed.notice = true;
        }
        changed.messages = true;
        changed
    }

    /// O que o `MessageReceived` e o `MessageEdited` fazem com um corpo:
    /// o que mostrar e, se ele é cego, o que guardar. Um corpo cego chega
    /// trancado; um `Room` armado tenta abrir logo depois
    /// ([`Self::tentar_abrir`]).
    pub(crate) fn corpo_que_chega(corpo: &str, ao_vivo: bool) -> (String, Option<MensagemCega>) {
        if e_corpo_cego(corpo) {
            (
                String::new(),
                Some(MensagemCega {
                    cifrado: corpo.to_owned(),
                    abertura: Abertura::SemChave,
                    aviso_ao_abrir: ao_vivo,
                }),
            )
        } else {
            (corpo.to_owned(), None)
        }
    }

    /// Uma mensagem cega acabou de chegar ou mudar: um `Room` armado tenta
    /// abri-la já. Sem a feature (ou sem armar), não faz nada: quem abre é
    /// a casca.
    pub(crate) fn tentar_abrir(&mut self, canal: ChannelId, id: MessageId) -> Changed {
        #[cfg(feature = "cego")]
        {
            self.abrir_com_o_chaveiro(Some((canal, id)))
        }
        #[cfg(not(feature = "cego"))]
        {
            let _ = (canal, id);
            Changed::default()
        }
    }

    /// Uma `Cego*` do servidor, dobrada: o que não precisa de cripto (o
    /// estado, a recusa, o convite criado, o remetente) e, num `Room`
    /// armado, o chaveiro.
    pub(crate) fn dobrar_cego(&mut self, mensagem: &ServerMessage) -> Changed {
        let mut changed = Changed::default();
        match mensagem {
            ServerMessage::CegoEstado { epoca, .. } => {
                self.cego.servidor_cego = true;
                self.cego.esperado = false;
                self.cego.epoca_do_servidor = self.cego.epoca_do_servidor.max(*epoca);
                changed.server = true;
            }
            ServerMessage::CegoRecusado { motivo } => {
                self.cego.recusa = Some(*motivo);
                changed.server = true;
            }
            ServerMessage::CegoGire { epoca, .. } => {
                self.cego.epoca_do_servidor =
                    self.cego.epoca_do_servidor.max(epoca.saturating_sub(1));
            }
            ServerMessage::CegoConviteCriado { token } => {
                #[cfg(feature = "cego")]
                let segredo = self.segredo_do_convite_no_ar();
                #[cfg(not(feature = "cego"))]
                let segredo = None;
                self.cego.convites.push(ConviteCriado {
                    token: token.clone(),
                    segredo,
                });
                changed.server = true;
            }
            ServerMessage::CegoRemetente { remetente } => self.cego.remetentes.push(*remetente),
            _ => {}
        }
        #[cfg(feature = "cego")]
        {
            let pelo_chaveiro = self.dobrar_no_chaveiro(mensagem);
            changed.server |= pelo_chaveiro.server;
            changed.messages |= pelo_chaveiro.messages;
            changed.notice |= pelo_chaveiro.notice;
        }
        changed
    }
}

/// O `Room` armado: o chaveiro dentro dele (só com a feature `cego`).
#[cfg(feature = "cego")]
mod armado {
    use std::collections::VecDeque;

    use seele_proto::cego::{ChaveDeEnvelope, Conteudo, ErroCego};
    use seele_proto::codigo::Codigo;
    use seele_proto::control::{ClientMessage, ServerMessage};
    use seele_proto::ids::{ChannelId, MessageId, PersonId};

    use super::{Aberta, AnexoReal};
    use crate::cego::Chaveiro;
    use crate::state::{Changed, Room};

    /// O acaso do sistema, que a casca dá: `getrandom` no app.
    pub type Acaso = fn(&mut [u8]);

    /// **Quem assina os registros da lista** (o 17): a identidade da pessoa,
    /// dada pela casca (a `identity.key` no app nativo).
    #[derive(Clone)]
    pub struct Assinador(pub std::sync::Arc<Assinar>);

    /// O que assina: os bytes, e a assinatura Ed25519.
    pub type Assinar = dyn Fn(&[u8]) -> [u8; 64] + Send + Sync;

    impl core::fmt::Debug for Assinador {
        fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
            f.write_str("Assinador(..)")
        }
    }

    #[derive(Debug, Clone)]
    struct QuemAssina {
        identidade: Vec<u8>,
        material: Vec<u8>,
        assinador: Assinador,
    }

    #[derive(Debug, Clone)]
    pub(super) struct Armado {
        chave: ChaveDeEnvelope,
        segredo_do_link: Option<[u8; 32]>,
        acaso: Acaso,
        chaveiro: Option<Chaveiro>,
        convites_no_ar: VecDeque<[u8; 32]>,
        /// O envelope do convite que chegou antes do segredo do link.
        envelope_do_convite: Option<ServerMessage>,
        quem_assina: Option<QuemAssina>,
    }

    impl From<Conteudo> for Aberta {
        fn from(conteudo: Conteudo) -> Self {
            Self {
                texto: conteudo.texto,
                anexo: conteudo.anexo.map(|anexo| AnexoReal {
                    nome: anexo.nome,
                    tipo: anexo.tipo,
                    tamanho: anexo.tamanho,
                }),
            }
        }
    }

    impl Room {
        /// **Arma o `Room` com o chaveiro** (o app nativo): a chave de
        /// envelope da pessoa (`ChaveDeEnvelope::da_semente`), o segredo do
        /// `cego=` do link, se entrou por um, e o acaso do sistema. O
        /// chaveiro nasce quando o `Room` souber quem é esta pessoa (o
        /// `adopt`), e dura a sessão inteira, reconexões incluídas: as chaves
        /// voltam do servidor a cada entrada, e as que já estão aqui não
        /// precisam esperar.
        pub fn armar_cego(
            &mut self,
            chave: ChaveDeEnvelope,
            segredo_do_link: Option<[u8; 32]>,
            acaso: Acaso,
        ) {
            if segredo_do_link.is_some() {
                self.cego.esperado = true;
            }
            self.cego.armado = Some(Armado {
                chave,
                segredo_do_link,
                acaso,
                chaveiro: None,
                convites_no_ar: VecDeque::new(),
                envelope_do_convite: None,
                quem_assina: None,
            });
            self.nascer_o_chaveiro();
        }

        /// **Registra o que selar** (a lista de quem tem a chave, o 17): a
        /// identidade Ed25519 da pessoa, o `material_e2ee` que ela publica e
        /// quem assina com a identidade. Depois de [`Self::armar_cego`]. Num
        /// servidor que não guarda a lista, nada muda.
        pub fn assinar_registros_cegos(
            &mut self,
            identidade: Vec<u8>,
            material: Vec<u8>,
            assinador: Assinador,
        ) {
            let Some(armado) = self.cego.armado.as_mut() else {
                return;
            };
            if let Some(chaveiro) = armado.chaveiro.take() {
                armado.chaveiro =
                    Some(chaveiro.com_identidade(identidade.clone(), material.clone()));
            }
            armado.quem_assina = Some(QuemAssina {
                identidade,
                material,
                assinador,
            });
        }

        /// **O segredo do `cego=` do link**, entregue depois de armar (a casca
        /// lê o link e conecta antes de entregá-lo). Se o envelope do convite
        /// já chegou, ele é aberto agora: as chaves entram e as trancadas
        /// abrem.
        pub fn entregar_segredo_do_link(&mut self, segredo: [u8; 32]) -> Changed {
            self.cego.esperado |= !self.cego.servidor_cego;
            let Some(armado) = self.cego.armado.as_mut() else {
                return Changed::default();
            };
            armado.segredo_do_link = Some(segredo);
            if let Some(chaveiro) = armado.chaveiro.take() {
                armado.chaveiro = Some(chaveiro.com_segredo_do_convite(segredo));
            }
            match armado.envelope_do_convite.take() {
                Some(envelope) => self.dobrar_no_chaveiro(&envelope),
                None => Changed::default(),
            }
        }

        /// O chaveiro, quando o `Room` está armado e sabe quem é.
        #[must_use]
        pub fn chaveiro(&self) -> Option<&Chaveiro> {
            self.cego.armado.as_ref()?.chaveiro.as_ref()
        }

        pub(crate) fn reabrir_contatos(&mut self) {
            if let Some(chaveiro) = self.cego.armado.as_mut().and_then(|a| a.chaveiro.as_mut()) {
                chaveiro.reabrir_contatos();
            }
        }

        /// O único outro membro confirmado pelo código nesta sessão cega.
        /// Não depende de a pessoa estar em uma chamada ou presente agora.
        #[must_use]
        pub fn pessoa_do_contato(&self, codigo: &Codigo) -> Option<PersonId> {
            let chaveiro = self.chaveiro()?;
            if self.ended.is_some()
                || !self.e_cego()
                || self.cego.epoca_do_servidor != chaveiro.epoca_atual()
            {
                return None;
            }
            chaveiro.pessoa_do_contato(self.me?, &self.instancia, codigo)
        }

        /// O acaso do `Room` armado.
        #[must_use]
        pub fn acaso_cego(&self) -> Option<Acaso> {
            self.cego.armado.as_ref().map(|a| a.acaso)
        }

        /// Cifra um texto (e a descrição do arquivo) para o canal.
        ///
        /// # Errors
        ///
        /// [`ErroCego::Forma`] num `Room` não armado ou antes do
        /// `CegoEstado`; [`ErroCego::SemChave`] («ainda sem a chave»);
        /// [`ErroCego::Longo`].
        pub fn cifrar_corpo(
            &self,
            canal: ChannelId,
            conteudo: &Conteudo,
        ) -> Result<String, ErroCego> {
            let armado = self.cego.armado.as_ref().ok_or(ErroCego::Forma)?;
            let chaveiro = armado.chaveiro.as_ref().ok_or(ErroCego::Forma)?;
            let mut acaso = armado.acaso;
            chaveiro.cifrar_corpo(canal, conteudo, &mut acaso)
        }

        /// Um cifrador de anexo com a chave da época atual.
        ///
        /// # Errors
        ///
        /// Os de [`Chaveiro::cifrador_de_anexo`], e [`ErroCego::Forma`] num
        /// `Room` não armado.
        pub fn cifrador_de_anexo(&self) -> Result<seele_proto::cego::CifradorDeAnexo, ErroCego> {
            let armado = self.cego.armado.as_ref().ok_or(ErroCego::Forma)?;
            let chaveiro = armado.chaveiro.as_ref().ok_or(ErroCego::Forma)?;
            let mut acaso = armado.acaso;
            chaveiro.cifrador_de_anexo(&mut acaso)
        }

        /// O pedido de um convite com a chave. O segredo fica guardado até
        /// o `CegoConviteCriado` chegar, e sai em
        /// [`Room::convites_criados`] junto com o token.
        ///
        /// # Errors
        ///
        /// Os de [`Chaveiro::convite`], e [`ErroCego::Forma`] num `Room`
        /// não armado.
        pub fn pedir_convite_cego(
            &mut self,
            observacao: String,
            entra_direto: bool,
        ) -> Result<ClientMessage, ErroCego> {
            let armado = self.cego.armado.as_mut().ok_or(ErroCego::Forma)?;
            let chaveiro = armado.chaveiro.as_ref().ok_or(ErroCego::Forma)?;
            let mut acaso = armado.acaso;
            let (segredo, pedido) = chaveiro.convite(observacao, entra_direto, &mut acaso)?;
            armado.convites_no_ar.push_back(segredo);
            Ok(pedido)
        }

        pub(super) fn segredo_do_convite_no_ar(&mut self) -> Option<String> {
            let segredo = self.cego.armado.as_mut()?.convites_no_ar.pop_front()?;
            Some(seele_proto::cego::segredo_para_o_link(&segredo))
        }

        fn nascer_o_chaveiro(&mut self) {
            let Some(me) = self.me else { return };
            let Some(armado) = self.cego.armado.as_mut() else {
                return;
            };
            if armado.chaveiro.is_some() {
                return;
            }
            let mut chaveiro = Chaveiro::novo(me, armado.chave.clone());
            if let Some(segredo) = armado.segredo_do_link {
                chaveiro = chaveiro.com_segredo_do_convite(segredo);
            }
            if let Some(quem) = &armado.quem_assina {
                chaveiro = chaveiro.com_identidade(quem.identidade.clone(), quem.material.clone());
            }
            armado.chaveiro = Some(chaveiro);
        }

        pub(super) fn dobrar_no_chaveiro(&mut self, mensagem: &ServerMessage) -> Changed {
            self.nascer_o_chaveiro();
            let nomes = self.nomes_conhecidos();
            let Some(armado) = self.cego.armado.as_mut() else {
                return Changed::default();
            };
            let Some(chaveiro) = armado.chaveiro.as_mut() else {
                return Changed::default();
            };
            if matches!(mensagem, ServerMessage::CegoEnvelopeDoConvite { .. })
                && armado.segredo_do_link.is_none()
            {
                armado.envelope_do_convite = Some(mensagem.clone());
                return Changed::default();
            }
            let mut acaso = armado.acaso;
            chaveiro.conhecer_nomes(nomes);
            chaveiro.agora(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs()),
            );
            let mut recebido = chaveiro.receber(mensagem, &mut acaso);
            // Os registros do que acabou de ser selado, assinados aqui, saem
            // depois dos envelopes.
            if let Some(quem) = &armado.quem_assina {
                let assinados: Vec<_> = std::mem::take(&mut recebido.por_assinar)
                    .into_iter()
                    .map(|mut por| {
                        por.registro.assinatura = (quem.assinador.0)(&por.assinar).to_vec();
                        por.registro
                    })
                    .collect();
                if !assinados.is_empty() {
                    let registrar = chaveiro.registrar(assinados);
                    recebido.enviar.extend(registrar);
                }
            }
            // Conferida de novo a cada mensagem cega (são raras): a época atual,
            // as chaves e a lista mudam a conferência.
            let (lista, contatos_mudaram) =
                chaveiro.lista_da_sala(&self.instancia, mensagem, recebido.chaves_novas);
            let criou_a_primeira = recebido
                .enviar
                .iter()
                .any(|m| matches!(m, ClientMessage::CegoNovaEpoca { epoca: 1, .. }));
            let (tem, atual, epocas) = (
                chaveiro.tem_a_chave(),
                chaveiro.epoca_atual(),
                chaveiro.epocas().collect(),
            );
            self.cego.a_mandar.extend(recebido.enviar);
            let mut changed = self.chaves_do_chaveiro(tem, atual, epocas, criou_a_primeira);
            changed.server |= self.lista_do_chaveiro(lista).server || contatos_mudaram;
            if recebido.chaves_novas {
                let abertas = self.abrir_com_o_chaveiro(None);
                changed.messages |= abertas.messages;
                changed.notice |= abertas.notice;
            }
            changed
        }

        /// Abre com o chaveiro as trancadas (todas, ou só uma).
        pub(super) fn abrir_com_o_chaveiro(
            &mut self,
            so_esta: Option<(ChannelId, MessageId)>,
        ) -> Changed {
            let mut changed = Changed::default();
            let Some(chaveiro) = self.chaveiro() else {
                return changed;
            };
            let abertas: Vec<(super::Trancada, Option<Aberta>)> = self
                .mensagens_trancadas()
                .into_iter()
                .filter(|t| so_esta.is_none_or(|(c, i)| (c, i) == (t.canal, t.id)))
                .filter_map(|t| {
                    let aberta = match chaveiro.abrir_corpo(t.canal, t.autor, &t.corpo) {
                        Ok(conteudo) => Some(Aberta::from(conteudo)),
                        Err(ErroCego::SemChave(_)) => return None,
                        Err(_) => None,
                    };
                    Some((t, aberta))
                })
                .collect();
            for (t, aberta) in abertas {
                let uma = self.abrir_mensagem(t.canal, t.id, &t.corpo, aberta);
                changed.messages |= uma.messages;
                changed.notice |= uma.notice;
            }
            changed
        }
    }
}

#[cfg(feature = "cego")]
pub use armado::{Acaso, Assinador, Assinar};

#[cfg(test)]
mod testes {
    use super::*;
    use seele_proto::cego::Grupo;
    use seele_proto::control::{AttachmentInfo, AttachmentState};
    use seele_proto::ids::{AttachmentId, SessionId, Ssrc};

    const EU: PersonId = PersonId(1);
    const ANA: PersonId = PersonId(2);
    const GERAL: ChannelId = ChannelId(1);

    fn sala() -> Room {
        let mut room = Room::new();
        room.adopt(
            &crate::SessionInfo {
                id: SessionId(1),
                person: EU,
                ssrc: Ssrc(10),
                server: "Casa".into(),
                voice_rooms: Vec::new(),
                channels: vec![seele_proto::control::ChannelInfo {
                    id: GERAL,
                    name: "geral".into(),
                }],
                permissions: Vec::new(),
            },
            "marcela",
        );
        room
    }

    fn recebida(id: u64, autor: PersonId, corpo: &str, anexo: bool) -> ServerMessage {
        ServerMessage::MessageReceived {
            channel: GERAL,
            id: MessageId(id),
            author: autor,
            at_seconds: 1_790_000_000,
            author_nickname: "ana".into(),
            body: corpo.into(),
            replies_to: None,
            client_message_id: None,
            attachment: anexo.then(|| AttachmentInfo {
                id: AttachmentId(id),
                file_name: seele_proto::cego::NOME_NEUTRO.into(),
                declared_type: seele_proto::cego::TIPO_NEUTRO.into(),
                byte_size: 999,
                state: AttachmentState::Available,
            }),
        }
    }

    fn estado() -> ServerMessage {
        ServerMessage::CegoEstado {
            grupo: Grupo([1; 16]),
            epoca: 1,
        }
    }

    #[test]
    fn sem_quem_abra_a_cega_fica_trancada_e_abre_quando_injetada() {
        let mut room = sala();
        assert!(room.pode_mandar_em_claro());
        room.apply(&estado());
        assert!(room.e_cego() && !room.pode_mandar_em_claro());
        room.apply(&recebida(5, ANA, "cego1:AAAA", true));
        let m = &room.mensagens_do_canal(GERAL)[0];
        assert_eq!(m.body, "");
        assert_eq!(
            vista_cega(m),
            Some(VistaCega {
                trancada: true,
                nao_abriu: false
            })
        );
        let trancadas = room.mensagens_trancadas();
        assert_eq!(trancadas.len(), 1);
        assert_eq!(trancadas[0].corpo, "cego1:AAAA");

        // Um corpo que não é o que estava (editada no caminho) não abre.
        let nada = room.abrir_mensagem(GERAL, MessageId(5), "cego1:BBBB", None);
        assert!(!nada.any());
        let mudou = room.abrir_mensagem(
            GERAL,
            MessageId(5),
            "cego1:AAAA",
            Some(Aberta {
                texto: "oi @marcela".into(),
                anexo: Some(AnexoReal {
                    nome: "foto.png".into(),
                    tipo: "image/png".into(),
                    tamanho: 123,
                }),
            }),
        );
        assert!(mudou.messages);
        assert!(
            mudou.notice,
            "chegou ao vivo trancada: a menção avisa ao abrir"
        );
        let m = &room.mensagens_do_canal(GERAL)[0];
        assert_eq!(m.body, "oi @marcela");
        assert!(m.mentions_me);
        let anexo = m.attachment.as_ref().unwrap();
        assert_eq!(
            (
                anexo.file_name.as_str(),
                anexo.declared_type.as_str(),
                anexo.byte_size
            ),
            ("foto.png", "image/png", 123)
        );
        assert!(room.mensagens_trancadas().is_empty());
    }

    #[test]
    fn a_que_nao_abre_nao_e_tentada_de_novo() {
        let mut room = sala();
        room.apply(&estado());
        room.apply(&recebida(5, ANA, "cego1:AAAA", false));
        room.abrir_mensagem(GERAL, MessageId(5), "cego1:AAAA", None);
        assert_eq!(
            vista_cega(&room.mensagens_do_canal(GERAL)[0]),
            Some(VistaCega {
                trancada: false,
                nao_abriu: true
            })
        );
        assert!(room.mensagens_trancadas().is_empty());
    }

    #[test]
    fn um_servidor_comum_nao_muda_nada() {
        let mut room = sala();
        room.apply(&recebida(5, ANA, "bom dia", false));
        let m = &room.mensagens_do_canal(GERAL)[0];
        assert_eq!(m.body, "bom dia");
        assert!(m.cego.is_none());
        assert!(retrato_cego(&room).is_none());
        let foto = serde_json::to_value(
            crate::retrato::foto_da_sala(&room, None, None).retrato(String::new),
        )
        .unwrap();
        assert!(
            foto.get("cego").is_none(),
            "fora do JSON num servidor comum"
        );
    }

    #[test]
    fn esperado_cego_nao_deixa_sair_em_claro_ate_o_estado() {
        let mut room = sala();
        room.esperar_cego();
        assert!(!room.pode_mandar_em_claro());
        assert!(retrato_cego(&room).unwrap().esperando);
        room.apply(&estado());
        let retrato = retrato_cego(&room).unwrap();
        assert!(!retrato.esperando);
        assert_eq!(retrato.epoca, 1);
        assert!(!retrato.tem_a_chave);
    }

    #[test]
    fn convite_criado_e_remetente_saem_drenados() {
        let mut room = sala();
        room.apply(&estado());
        room.apply(&ServerMessage::CegoConviteCriado {
            token: "tok".into(),
        });
        room.apply(&ServerMessage::CegoRemetente { remetente: 7 });
        room.apply(&ServerMessage::CegoRecusado {
            motivo: RecusaCega::EpocaFora,
        });
        assert_eq!(room.convites_criados()[0].token, "tok");
        assert!(room.convites_criados().is_empty());
        assert_eq!(room.remetentes_chegados(), vec![7]);
        assert_eq!(
            retrato_cego(&room).unwrap().recusa,
            Some(RecusaCega::EpocaFora)
        );
    }

    #[cfg(feature = "cego")]
    mod armado {
        use super::*;
        use crate::cego::Chaveiro;
        use seele_proto::cego::{
            material, o_que_se_assina, ChaveDeEnvelope, ChaveDeMembro, Conteudo, EnvelopeDaChave,
        };
        use seele_proto::codigo::Codigo;
        use seele_proto::quem_tem_a_chave::EntradaDaLista;

        fn acaso(buf: &mut [u8]) {
            let _ = getrandom_de_teste(buf);
        }

        /// Um acaso de teste sem dependência: um contador global misturado.
        fn getrandom_de_teste(buf: &mut [u8]) -> Option<()> {
            use std::sync::atomic::{AtomicU64, Ordering};
            static N: AtomicU64 = AtomicU64::new(0x5eed);
            for b in buf.iter_mut() {
                let n = N.fetch_add(0x9e37_79b9_7f4a_7c15, Ordering::Relaxed);
                *b = (n >> 29) as u8 ^ (n >> 7) as u8;
            }
            Some(())
        }

        fn semente(pessoa: PersonId) -> [u8; 32] {
            [u8::try_from(pessoa.0).unwrap(); 32]
        }

        fn membro(pessoa: PersonId) -> ChaveDeMembro {
            use ed25519_dalek::Signer as _;
            let identidade = ed25519_dalek::SigningKey::from_bytes(&semente(pessoa));
            let publica = ChaveDeEnvelope::da_semente(&semente(pessoa)).publica();
            let assinatura = identidade.sign(&o_que_se_assina(&publica)).to_bytes();
            ChaveDeMembro {
                pessoa,
                identidade: identidade.verifying_key().as_bytes().to_vec(),
                material: material(&publica, &assinatura),
            }
        }

        fn armada() -> Room {
            let mut room = sala();
            room.armar_cego(ChaveDeEnvelope::da_semente(&semente(EU)), None, acaso);
            room
        }

        /// O dono (EU) cria a época 1 pelo `Room` armado; devolve os envelopes.
        fn primeira_epoca(room: &mut Room) -> Vec<EnvelopeDaChave> {
            room.apply(&ServerMessage::CegoEstado {
                grupo: Grupo([1; 16]),
                epoca: 0,
            });
            room.apply(&ServerMessage::CegoGire {
                epoca: 1,
                membros: vec![membro(EU), membro(ANA)],
            });
            let mandar = room.cego_a_mandar();
            let [ClientMessage::CegoNovaEpoca { envelopes, .. }] = &mandar[..] else {
                panic!("{mandar:?}");
            };
            envelopes.clone()
        }

        fn chaves_para(envelopes: &[EnvelopeDaChave], para: PersonId) -> ServerMessage {
            ServerMessage::CegoChaves {
                envelopes: envelopes
                    .iter()
                    .filter(|e| e.para == para)
                    .cloned()
                    .collect(),
            }
        }

        fn codigo(pessoa: PersonId) -> Codigo {
            Codigo::da_chave(&membro(pessoa).identidade.try_into().unwrap())
        }

        fn com_registros(
            membros: Vec<ChaveDeMembro>,
        ) -> (Room, Vec<EntradaDaLista>, ServerMessage) {
            use ed25519_dalek::Signer as _;
            let mut room = armada();
            room.apply(&ServerMessage::Instancia {
                identidade: "casa".into(),
            });
            let eu = membro(EU);
            let chave = ed25519_dalek::SigningKey::from_bytes(&semente(EU));
            room.assinar_registros_cegos(
                eu.identidade.clone(),
                eu.material.clone(),
                Assinador(std::sync::Arc::new(move |bytes: &[u8]| {
                    chave.sign(bytes).to_bytes()
                })),
            );
            room.apply(&ServerMessage::CegoEstado {
                grupo: Grupo([1; 16]),
                epoca: 0,
            });
            assert!(
                retrato_cego(&room).unwrap().lista.is_none(),
                "sem a lista do servidor, nada a mostrar"
            );
            room.apply(&ServerMessage::CegoLista {
                entradas: vec![],
                de_novo: true,
                resposta: false,
            });
            assert!(retrato_cego(&room).unwrap().lista.is_some());
            let quantidade = membros.len();
            room.apply(&ServerMessage::CegoGire { epoca: 1, membros });
            let mandar = room.cego_a_mandar();
            let [ClientMessage::CegoNovaEpoca { envelopes, .. }, ClientMessage::CegoRegistrar { registros }] =
                &mandar[..]
            else {
                panic!("{mandar:?}");
            };
            assert_eq!(registros.len(), quantidade);
            let entradas: Vec<_> = envelopes
                .iter()
                .map(|e| EntradaDaLista {
                    epoca: e.epoca,
                    para: e.para,
                    registro: registros.iter().find(|r| r.para == e.para).cloned(),
                })
                .collect();
            let chaves = chaves_para(envelopes, EU);
            room.apply(&chaves);
            room.apply(&ServerMessage::CegoLista {
                entradas: entradas.clone(),
                de_novo: false,
                resposta: true,
            });
            (room, entradas, chaves)
        }

        /// **O `Room` armado registra o que sela** num servidor que guarda a
        /// lista: o `CegoRegistrar` sai depois do `CegoNovaEpoca`, assinado
        /// pela identidade, e a lista conferida chega ao retrato.
        #[test]
        fn o_room_armado_registra_o_que_sela_e_mostra_a_lista() {
            let (room, ..) = com_registros(vec![membro(EU), membro(ANA)]);
            let lista = retrato_cego(&room).unwrap().lista.unwrap();
            assert_eq!(lista.pessoas.len(), 2);
            assert_eq!(lista.alarmes + lista.para_conferir, 0, "{lista:#?}");
            assert!(lista.pessoas.iter().all(|p| p.tem_a_atual));
        }

        #[test]
        fn contato_so_pelo_codigo_inteiro_de_uma_pessoa_confirmada() {
            let (mut room, mut entradas, _) = com_registros(vec![membro(EU), membro(ANA)]);
            let ana = codigo(ANA);
            assert_eq!(room.pessoa_do_contato(&ana), Some(ANA));
            assert_eq!(room.pessoa_do_contato(&codigo(EU)), None);
            // Código válido com os mesmos 70 bits iniciais da identidade fictícia.
            let quase = Codigo::ler("D8W0-7NFG-B682-M70P").unwrap();
            assert_eq!(&ana.dado()[..14], &quase.dado()[..14]);
            assert_eq!(room.pessoa_do_contato(&quase), None);

            // Um alarme até em outra pessoa invalida a associação.
            let eu = entradas.iter_mut().find(|e| e.para == EU).unwrap();
            eu.registro.as_mut().unwrap().assinatura.clear();
            room.apply(&ServerMessage::CegoLista {
                entradas,
                de_novo: false,
                resposta: false,
            });
            assert_eq!(room.cego.lista.as_ref().unwrap().alarmes, 1);
            assert_eq!(room.pessoa_do_contato(&ana), None);
        }

        #[test]
        fn contato_ambiguo_mesmo_com_duas_assinaturas_validas() {
            let mut outra = membro(ANA);
            outra.pessoa = PersonId(3);
            let (room, ..) = com_registros(vec![membro(EU), membro(ANA), outra]);
            let lista = room.cego.lista.as_ref().unwrap();
            assert_eq!(lista.pessoas.len(), 3);
            assert_eq!(lista.alarmes + lista.para_conferir, 0);
            assert_eq!(room.pessoa_do_contato(&codigo(ANA)), None);
        }

        #[test]
        fn contato_na_volta_espera_a_lista_e_o_envelope_da_mesma_sala() {
            let (mut room, entradas, chaves) = com_registros(vec![membro(EU), membro(ANA)]);
            let ana = codigo(ANA);
            let instancia = ServerMessage::Instancia {
                identidade: "casa".into(),
            };
            room.apply(&ServerMessage::Session {
                id: SessionId(2),
                person: EU,
                ssrc: Ssrc(10),
                server: "Casa".into(),
                voice_rooms: vec![],
                channels: vec![],
                roles: vec![],
                permissions: vec![],
            });
            room.apply(&instancia);
            room.apply(&estado());
            room.apply(&ServerMessage::CegoLista {
                entradas: entradas.clone(),
                de_novo: false,
                resposta: false,
            });
            room.apply(&chaves);
            assert_eq!(room.pessoa_do_contato(&ana), None, "só um delta");
            room.apply(&ServerMessage::CegoLista {
                entradas,
                de_novo: true,
                resposta: false,
            });
            assert_eq!(room.pessoa_do_contato(&ana), None, "lista ainda em partes");
            assert!(room.apply(&chaves).server, "a tela precisa reler o vínculo");
            assert_eq!(room.pessoa_do_contato(&ana), Some(ANA));
            room.apply(&ServerMessage::Instancia {
                identidade: "outra".into(),
            });
            assert_eq!(room.pessoa_do_contato(&ana), None);
            room.apply(&instancia);
            assert_eq!(
                room.pessoa_do_contato(&ana),
                None,
                "sem ressuscitar a lista"
            );
        }

        #[test]
        fn contato_nao_reaparece_ao_alternar_de_grupo() {
            let (mut room, ..) = com_registros(vec![membro(EU), membro(ANA)]);
            let ana = codigo(ANA);
            room.apply(&ServerMessage::CegoEstado {
                grupo: Grupo([2; 16]),
                epoca: 1,
            });
            assert_eq!(room.pessoa_do_contato(&ana), None);
            room.apply(&estado());
            assert_eq!(room.pessoa_do_contato(&ana), None);
        }

        #[test]
        fn contato_sem_origem_nao_basta_mesmo_com_assinatura_valida() {
            use ed25519_dalek::Signer as _;
            use seele_proto::quem_tem_a_chave::o_que_o_registro_assina;
            let (mut room, mut entradas, _) = com_registros(vec![membro(EU), membro(ANA)]);
            let e = entradas.iter_mut().find(|e| e.para == ANA).unwrap();
            let r = e.registro.as_mut().unwrap();
            r.por = PersonId(3);
            r.identidade_por = membro(r.por).identidade;
            let terceira = ed25519_dalek::SigningKey::from_bytes(&semente(r.por));
            r.assinatura = terceira
                .sign(&o_que_o_registro_assina(&Grupo([1; 16]), r))
                .to_bytes()
                .to_vec();
            room.apply(&ServerMessage::CegoLista {
                entradas,
                de_novo: false,
                resposta: false,
            });
            let lista = room.cego.lista.as_ref().unwrap();
            assert_eq!((lista.alarmes, lista.para_conferir), (0, 1));
            assert_eq!(room.pessoa_do_contato(&codigo(ANA)), None);
        }

        #[test]
        fn o_room_armado_cria_a_epoca_avisa_o_dono_e_abre_sozinho() {
            let mut room = armada();
            let envelopes = primeira_epoca(&mut room);
            assert!(retrato_cego(&room).unwrap().aviso_ao_dono);
            // A Ana escreve (o chaveiro dela, de fora).
            let mut ana = Chaveiro::novo(ANA, ChaveDeEnvelope::da_semente(&semente(ANA)));
            ana.receber(&estado(), &mut |_| {});
            ana.receber(&chaves_para(&envelopes, ANA), &mut |_| {});
            let corpo = ana
                .cifrar_corpo(GERAL, &Conteudo::texto("antes da chave"), &mut acaso_mut())
                .unwrap();
            room.apply(&recebida(5, ANA, &corpo, false));
            assert_eq!(
                room.mensagens_do_canal(GERAL)[0].body,
                "",
                "ainda sem a chave"
            );
            let mudou = room.apply(&chaves_para(&envelopes, EU));
            assert!(mudou.messages, "a chave chegou: reabre");
            assert_eq!(room.mensagens_do_canal(GERAL)[0].body, "antes da chave");
            let retrato = retrato_cego(&room).unwrap();
            assert!(retrato.tem_a_chave);
            assert_eq!(retrato.epocas, vec![1]);
            assert_eq!(retrato.marca_das_chaves, 1);
            // E a que chega já com a chave abre na hora.
            let corpo = ana
                .cifrar_corpo(GERAL, &Conteudo::texto("depois"), &mut acaso_mut())
                .unwrap();
            room.apply(&recebida(6, ANA, &corpo, false));
            assert_eq!(room.mensagens_do_canal(GERAL)[1].body, "depois");
            // O que eu escrevo sai cifrado e a Ana abre.
            let meu = room.cifrar_corpo(GERAL, &Conteudo::texto("meu")).unwrap();
            assert_eq!(ana.abrir_corpo(GERAL, EU, &meu).unwrap().texto, "meu");
            assert!(room.dispensar_aviso_ao_dono());
            assert!(!retrato_cego(&room).unwrap().aviso_ao_dono);
        }

        fn acaso_mut() -> impl FnMut(&mut [u8]) {
            |b: &mut [u8]| acaso(b)
        }

        #[test]
        fn a_edicao_cega_abre_de_novo() {
            let mut room = armada();
            let envelopes = primeira_epoca(&mut room);
            room.apply(&chaves_para(&envelopes, EU));
            let um = room.cifrar_corpo(GERAL, &Conteudo::texto("um")).unwrap();
            room.apply(&recebida(5, ANA, &um, false));
            // (cifrado como EU; o autor no AD é ANA, então não abre.)
            assert!(
                vista_cega(&room.mensagens_do_canal(GERAL)[0])
                    .unwrap()
                    .nao_abriu
            );
            let mut ana = Chaveiro::novo(ANA, ChaveDeEnvelope::da_semente(&semente(ANA)));
            ana.receber(&estado(), &mut |_| {});
            ana.receber(&chaves_para(&envelopes, ANA), &mut |_| {});
            let dois = ana
                .cifrar_corpo(GERAL, &Conteudo::texto("dois"), &mut acaso_mut())
                .unwrap();
            room.apply(&ServerMessage::MessageEdited {
                channel: GERAL,
                id: MessageId(5),
                body: dois,
            });
            let m = &room.mensagens_do_canal(GERAL)[0];
            assert_eq!(m.body, "dois");
            assert!(m.edited);
        }

        #[test]
        fn o_convite_pedido_volta_com_o_segredo() {
            let mut room = armada();
            let envelopes = primeira_epoca(&mut room);
            room.apply(&chaves_para(&envelopes, EU));
            let pedido = room.pedir_convite_cego("Ana".into(), true).unwrap();
            assert!(matches!(pedido, ClientMessage::CegoCriarConvite { .. }));
            room.apply(&ServerMessage::CegoConviteCriado {
                token: "tok".into(),
            });
            let [convite] = &room.convites_criados()[..] else {
                panic!()
            };
            let segredo = convite.segredo.as_deref().unwrap();
            assert!(seele_proto::cego::segredo_do_link(segredo).is_ok());
        }

        #[test]
        fn o_segredo_que_chega_depois_do_envelope_abre_o_convite() {
            let mut dono = armada();
            let envelopes = primeira_epoca(&mut dono);
            dono.apply(&chaves_para(&envelopes, EU));
            let ClientMessage::CegoCriarConvite { envelope, .. } =
                dono.pedir_convite_cego("Ana".into(), true).unwrap()
            else {
                panic!()
            };
            dono.apply(&ServerMessage::CegoConviteCriado {
                token: "tok".into(),
            });
            let segredo = dono.convites_criados()[0].segredo.clone().unwrap();
            let segredo = seele_proto::cego::segredo_do_link(&segredo).unwrap();

            // A Ana entra pelo link: o envelope chega antes de a casca
            // entregar o segredo.
            let mut ana = Room::new();
            ana.adopt(
                &crate::SessionInfo {
                    id: SessionId(2),
                    person: ANA,
                    ssrc: Ssrc(20),
                    server: "Casa".into(),
                    voice_rooms: Vec::new(),
                    channels: Vec::new(),
                    permissions: Vec::new(),
                },
                "ana",
            );
            ana.armar_cego(ChaveDeEnvelope::da_semente(&semente(ANA)), None, acaso);
            ana.apply(&estado());
            ana.apply(&ServerMessage::CegoEnvelopeDoConvite { envelope });
            assert!(!retrato_cego(&ana).unwrap().tem_a_chave);
            let mudou = ana.entregar_segredo_do_link(segredo);
            assert!(mudou.server);
            assert!(retrato_cego(&ana).unwrap().tem_a_chave);
            assert!(matches!(
                &ana.cego_a_mandar()[..],
                [ClientMessage::CegoEntregar { .. }]
            ));
        }

        /// **Os dois caminhos dão o mesmo retrato**: o `Room` armado (o app)
        /// e o `Room` desarmado que recebe a abertura de fora (a página), com
        /// as mesmas mensagens do servidor.
        #[test]
        fn os_dois_caminhos_dao_o_mesmo_retrato() {
            let mut armado = armada();
            let envelopes = primeira_epoca(&mut armado);
            let mut ana = Chaveiro::novo(ANA, ChaveDeEnvelope::da_semente(&semente(ANA)));
            ana.receber(&estado(), &mut |_| {});
            ana.receber(&chaves_para(&envelopes, ANA), &mut |_| {});
            let mut conteudo = Conteudo::texto("olá @marcela");
            conteudo.anexo = Some(seele_proto::cego::AnexoCego {
                nome: "nota.txt".into(),
                tipo: "text/plain".into(),
                tamanho: 4,
            });
            let corpo = ana
                .cifrar_corpo(GERAL, &conteudo, &mut acaso_mut())
                .unwrap();

            // O que o servidor manda, na mesma ordem, aos dois.
            let fio = vec![
                ServerMessage::CegoEstado {
                    grupo: Grupo([1; 16]),
                    epoca: 1,
                },
                recebida(5, ANA, &corpo, true),
                recebida(6, ANA, "cego1:torto", false),
                chaves_para(&envelopes, EU),
            ];
            for m in &fio {
                armado.apply(m);
            }

            // O desarmado: a casca leva as Cego* ao chaveiro dela e injeta.
            let mut injetado = sala();
            let mut chaveiro = Chaveiro::novo(EU, ChaveDeEnvelope::da_semente(&semente(EU)));
            for m in &fio {
                injetado.apply(m);
                if e_mensagem_cega(m) {
                    let r = chaveiro.receber(m, &mut acaso_mut());
                    injetado.chaves_do_chaveiro(
                        chaveiro.tem_a_chave(),
                        chaveiro.epoca_atual(),
                        chaveiro.epocas().collect(),
                        false,
                    );
                    let _ = r;
                }
                for t in injetado.mensagens_trancadas() {
                    match chaveiro.abrir_corpo(t.canal, t.autor, &t.corpo) {
                        Ok(c) => {
                            injetado.abrir_mensagem(t.canal, t.id, &t.corpo, Some(c.into()));
                        }
                        Err(seele_proto::cego::ErroCego::SemChave(_)) => {}
                        Err(_) => {
                            injetado.abrir_mensagem(t.canal, t.id, &t.corpo, None);
                        }
                    }
                }
            }
            // O aviso ao dono é do armado, que criou a época antes (fora do
            // fio comum): igualado aqui para comparar o resto.
            injetado.cego.aviso_ao_dono = armado.cego.aviso_ao_dono;

            let retrato = |room: &Room| {
                serde_json::to_value(
                    crate::retrato::foto_da_sala(room, None, None).retrato(String::new),
                )
                .unwrap()
            };
            assert_eq!(retrato(&injetado), retrato(&armado));
            assert_eq!(
                injetado.mensagens_do_canal(GERAL),
                armado.mensagens_do_canal(GERAL)
            );
            let m = &armado.mensagens_do_canal(GERAL)[0];
            assert_eq!(m.body, "olá @marcela");
            assert_eq!(m.attachment.as_ref().unwrap().file_name, "nota.txt");
            assert!(
                vista_cega(&armado.mensagens_do_canal(GERAL)[1])
                    .unwrap()
                    .nao_abriu
            );
        }
    }
}
