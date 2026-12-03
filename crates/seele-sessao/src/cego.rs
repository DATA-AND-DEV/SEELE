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

use std::collections::BTreeMap;

use seele_proto::cego::{
    self, ChaveDeEnvelope, ChaveDeMembro, ChaveDoGrupo, Conteudo, EnvelopeDaChave, ErroCego, Grupo,
    MAX_ENVELOPES_POR_MENSAGEM, MAX_EPOCAS_NO_CONVITE,
};
use seele_proto::cifra_de_midia::ChaveDaEpoca;
use seele_proto::control::{ClientMessage, ServerMessage};
use seele_proto::ids::{ChannelId, PersonId};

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
                    recebido.enviar.push(nova);
                }
            }
            ServerMessage::CegoFaltaChave { membro, epocas } => {
                recebido.enviar.extend(self.entregar(membro, epocas, acaso));
            }
            ServerMessage::CegoEnvelopeDoConvite { envelope } => {
                let (novas, enviar) = self.abrir_o_convite(envelope, acaso);
                recebido.chaves_novas = novas;
                recebido.enviar.extend(enviar);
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

    fn guardar(&mut self, envelopes: &[EnvelopeDaChave]) -> bool {
        let Some(grupo) = self.grupo else {
            return false;
        };
        let mut novas = false;
        for envelope in envelopes.iter().filter(|e| e.para == self.eu) {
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
}
