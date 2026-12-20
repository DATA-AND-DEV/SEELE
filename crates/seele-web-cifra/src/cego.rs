//! **O servidor cego na página** (ADR 0076): o chaveiro do
//! `seele_sessao::cego`, o mesmo do app, atrás de uma operação de JSON
//! ([`CegoDaPagina::operar`]) e de três alças de bytes (o anexo, a mídia).
//!
//! # Por que aqui, e não no `seele_web.wasm`
//!
//! O `seele_web.wasm` da página tem teto (`TETO_DO_WASM_DA_PAGINA`) e já não
//! leva o AES-GCM por causa dele. A cripto cega soma o AES-GCM, o X25519, o
//! SHA-256 e a conferência Ed25519 do material, então mora neste `.wasm`, que
//! a página carrega **na thread dela** (uma instância à parte da do worker da
//! nuvem) quando entra num servidor. O `Room` do `seele_web.wasm` guarda o
//! corpo cifrado e marca a mensagem como trancada; quem abre é este chaveiro,
//! e o que abriu volta ao `Room` pela casca (decisão do coordenador,
//! 03/12/2026).
//!
//! # O que atravessa a fronteira
//!
//! - **As mensagens cegas do servidor** chegam no JSON do `seele-web` (o
//!   mesmo `serde` do `ServerMessage`), e **o que mandar de volta** sai no
//!   JSON do `ClientMessage`, que a página leva ao `codificar` do
//!   `seele_web.wasm`. Os dois por enums espelho ([`CegoDoServidor`],
//!   [`CegoDoCliente`]) com os mesmos nomes e os mesmos tipos de campo: o
//!   JSON é o mesmo byte a byte, e este `.wasm` não leva o vocabulário inteiro
//!   do fio (o teste `o_espelho_fala_o_json_do_fio` confere).
//! - **O acaso** vem do `crypto.getRandomValues` da página, misturado aqui
//!   ([`Acaso`]): sem ele, nada que sorteia anda.
//! - **A chave de envelope** (os 32 bytes da X25519 desta pessoa neste
//!   servidor) entra no [`Pedido::Abrir`] e sai uma vez, no
//!   [`Pedido::ChaveNova`], para a página a guardar cifrada pelo WebCrypto.
//!   Ela não vai a mais lugar nenhum.

use std::collections::BTreeMap;

use seele_proto::cego::{
    self, AnexoCego, ChaveDeEnvelope, ChaveDeMembro, Conteudo, EnvelopeDaChave, ErroCego, Grupo,
    RecusaCega,
};
use seele_proto::cifra_de_midia::{Carga, Cifrador, Decifrador, ErroDeCifra};
use seele_proto::control::{ClientMessage, ServerMessage};
use seele_proto::ids::{ChannelId, PersonId};
use seele_proto::quem_tem_a_chave::{EntradaDaLista, RegistroDaChave};
use seele_sessao::cego::Chaveiro;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest as _, Sha256};

/// O acaso da página: o que o `crypto.getRandomValues` entrega, misturado
/// num estado de 32 bytes, e esticado por SHA-256 com um contador. Cada
/// pedido que sorteia vem depois de uma mistura nova (a casca mistura antes
/// de toda operação), e o estado anda a cada saída: o que saiu não se
/// recupera do estado de depois.
#[derive(Default)]
pub struct Acaso {
    estado: [u8; 32],
    semeado: bool,
    contador: u64,
}

impl core::fmt::Debug for Acaso {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Acaso")
            .field("semeado", &self.semeado)
            .finish_non_exhaustive()
    }
}

/// O rótulo da mistura e da saída.
const ROTULO_DO_ACASO: &[u8] = b"SEELE-pagina acaso\0";

impl Acaso {
    /// Mistura bytes sorteados pela página. Menos de 32 de uma vez não
    /// semeiam (só misturam).
    pub fn misturar(&mut self, bytes: &[u8]) {
        let mut h = Sha256::new();
        h.update(ROTULO_DO_ACASO);
        h.update(self.estado);
        h.update(bytes);
        self.estado = h.finalize().into();
        self.semeado |= bytes.len() >= 32;
    }

    /// Se já recebeu acaso bastante para sortear.
    #[must_use]
    pub const fn semeado(&self) -> bool {
        self.semeado
    }

    /// Enche `buf`. Só depois de [`Self::semeado`]: quem chama confere antes.
    pub fn encher(&mut self, buf: &mut [u8]) {
        for pedaco in buf.chunks_mut(32) {
            self.contador = self.contador.wrapping_add(1);
            let mut h = Sha256::new();
            h.update(ROTULO_DO_ACASO);
            h.update(self.estado);
            h.update(self.contador.to_be_bytes());
            let bloco: [u8; 32] = h.finalize().into();
            let n = pedaco.len();
            pedaco.copy_from_slice(bloco.get(..n).unwrap_or(&bloco));
            // O estado anda: a saída de agora não sai do estado de depois.
            let mut h = Sha256::new();
            h.update(ROTULO_DO_ACASO);
            h.update(bloco);
            h.update(self.estado);
            self.estado = h.finalize().into();
        }
    }
}

/// As mensagens cegas do servidor, com os nomes e os campos do
/// `ServerMessage`: o JSON do `seele-web` cabe aqui sem o vocabulário inteiro.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[allow(missing_docs)]
pub enum CegoDoServidor {
    CegoEstado {
        grupo: Grupo,
        epoca: u32,
    },
    CegoChaves {
        envelopes: Vec<EnvelopeDaChave>,
    },
    CegoGire {
        epoca: u32,
        membros: Vec<ChaveDeMembro>,
    },
    CegoFaltaChave {
        membro: ChaveDeMembro,
        epocas: Vec<u32>,
    },
    CegoEnvelopeDoConvite {
        envelope: Vec<u8>,
    },
    CegoConviteCriado {
        token: String,
    },
    CegoRemetente {
        remetente: u32,
    },
    CegoRecusado {
        motivo: RecusaCega,
    },
    CegoLista {
        entradas: Vec<EntradaDaLista>,
        de_novo: bool,
        resposta: bool,
    },
}

impl From<CegoDoServidor> for ServerMessage {
    fn from(m: CegoDoServidor) -> Self {
        match m {
            CegoDoServidor::CegoEstado { grupo, epoca } => Self::CegoEstado { grupo, epoca },
            CegoDoServidor::CegoChaves { envelopes } => Self::CegoChaves { envelopes },
            CegoDoServidor::CegoGire { epoca, membros } => Self::CegoGire { epoca, membros },
            CegoDoServidor::CegoFaltaChave { membro, epocas } => {
                Self::CegoFaltaChave { membro, epocas }
            }
            CegoDoServidor::CegoEnvelopeDoConvite { envelope } => {
                Self::CegoEnvelopeDoConvite { envelope }
            }
            CegoDoServidor::CegoConviteCriado { token } => Self::CegoConviteCriado { token },
            CegoDoServidor::CegoRemetente { remetente } => Self::CegoRemetente { remetente },
            CegoDoServidor::CegoRecusado { motivo } => Self::CegoRecusado { motivo },
            CegoDoServidor::CegoLista {
                entradas,
                de_novo,
                resposta,
            } => Self::CegoLista {
                entradas,
                de_novo,
                resposta,
            },
        }
    }
}

/// O que o chaveiro manda ao servidor, com os nomes e os campos do
/// `ClientMessage`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[allow(missing_docs)]
pub enum CegoDoCliente {
    CegoNovaEpoca {
        epoca: u32,
        envelopes: Vec<EnvelopeDaChave>,
    },
    CegoEntregar {
        envelopes: Vec<EnvelopeDaChave>,
    },
    CegoCriarConvite {
        observacao: String,
        entra_direto: bool,
        envelope: Vec<u8>,
    },
    CegoPedirRemetente,
    CegoRegistrar {
        registros: Vec<RegistroDaChave>,
    },
}

impl CegoDoCliente {
    /// O espelho de uma mensagem cega do cliente; `None` para as outras (o
    /// chaveiro só devolve cegas).
    #[must_use]
    pub fn de(m: seele_proto::control::ClientMessage) -> Option<Self> {
        use seele_proto::control::ClientMessage as C;
        match m {
            C::CegoNovaEpoca { epoca, envelopes } => Some(Self::CegoNovaEpoca { epoca, envelopes }),
            C::CegoEntregar { envelopes } => Some(Self::CegoEntregar { envelopes }),
            C::CegoCriarConvite {
                observacao,
                entra_direto,
                envelope,
            } => Some(Self::CegoCriarConvite {
                observacao,
                entra_direto,
                envelope,
            }),
            C::CegoPedirRemetente => Some(Self::CegoPedirRemetente),
            C::CegoRegistrar { registros } => Some(Self::CegoRegistrar { registros }),
            _ => None,
        }
    }
}

/// O arquivo de uma mensagem cega, no JSON da casca.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnexoNaCasca {
    /// O nome de verdade.
    pub nome: String,
    /// O tipo de verdade.
    pub tipo: String,
    /// O tamanho em claro.
    pub tamanho: u64,
}

/// Uma mensagem trancada que a casca pede para abrir.
#[derive(Debug, Clone, Deserialize)]
pub struct Trancada {
    /// O que a casca usa para devolvê-la ao `Room`: volta como veio.
    pub id: Value,
    /// O canal.
    pub canal: u32,
    /// O autor.
    pub autor: u64,
    /// O corpo `cego1:…`.
    pub corpo: String,
}

/// Os pedidos de [`CegoDaPagina::operar`], no JSON da casca.
#[derive(Debug, Deserialize)]
pub enum Pedido {
    /// Uma chave de envelope nova para um servidor: devolve os 32 bytes (a
    /// página os guarda cifrados), a pública e o que a identidade assina.
    ChaveNova,
    /// **A chave de envelope da conta**: derivada da semente Ed25519 da
    /// identidade, como o app nativo a deriva (`ChaveDeEnvelope::da_semente`,
    /// o `seele_core::cego::chave_de_envelope`). Com a conta aberta, a página
    /// tem os 32 bytes da identidade (o cofre que a conta abriu) e entra com
    /// a chave da conta: publicar esta, e não uma sorteada, é publicar o mesmo
    /// material do app da mesma pessoa, e os envelopes da chave do grupo que o
    /// servidor guarda para ela abrem aqui também. Devolve o mesmo que o
    /// [`Pedido::ChaveNova`].
    ChaveDaSemente {
        /// A semente da identidade da conta, em hex.
        semente: String,
    },
    /// O que assinar para uma chave guardada (a pública e a mensagem).
    Preparar {
        /// A chave guardada, em hex.
        chave: String,
    },
    /// O `material_e2ee` do `Hello`.
    Material {
        /// A pública X25519, em hex.
        publica: String,
        /// A assinatura Ed25519 do WebCrypto, em hex.
        assinatura: String,
    },
    /// Começa o chaveiro desta entrada (depois da `Session`).
    Abrir {
        /// O `person` da `Session`.
        eu: u64,
        /// A chave de envelope desta pessoa neste servidor, em hex.
        chave: String,
        /// O `cego=` do link, quando a entrada foi por um convite com a chave.
        convite: Option<String>,
        /// A identidade Ed25519 desta entrada (a pública, em hex), para
        /// registrar o que selar e conferir a lista (o 17). Sem ela, sela sem
        /// registrar, como a 2.0.0.
        #[serde(default)]
        identidade: Option<String>,
        /// O `material_e2ee` desta entrada, em hex.
        #[serde(default)]
        material: Option<String>,
    },
    /// Os nomes que a página conhece e a hora de agora (segundos desde
    /// 1970): vão nos registros do que o chaveiro selar.
    Nomes {
        /// `[id, nome]`.
        nomes: Vec<(u64, String)>,
        /// Agora, em segundos.
        agora: u64,
    },
    /// Os registros que a página assinou (o `por_assinar` de uma resposta,
    /// com a `assinatura` posta): devolve o que mandar ao servidor.
    Registrar {
        /// Os registros assinados.
        registros: Vec<RegistroDaChave>,
    },
    /// A lista de quem tem a chave, conferida (ou `null`).
    Lista,
    /// Uma mensagem cega do servidor, no JSON do `ServerMessage`.
    Receber(Value),
    /// Cifra um corpo para o canal.
    Cifrar {
        /// O canal.
        canal: u32,
        /// O texto.
        texto: String,
        /// O arquivo, se houver.
        anexo: Option<AnexoNaCasca>,
    },
    /// Abre um corpo.
    AbrirCorpo {
        /// O canal.
        canal: u32,
        /// O autor.
        autor: u64,
        /// O corpo.
        corpo: String,
    },
    /// Abre as trancadas que der: as que abrem voltam, as outras ficam.
    AbrirTrancadas(Vec<Trancada>),
    /// Um convite com a chave.
    Convite {
        /// Para quem.
        observacao: String,
        /// Entra direto.
        entra_direto: bool,
    },
    /// O tamanho que um arquivo de `claro` bytes terá cifrado.
    TamanhoCifrado(u64),
    /// O estado do chaveiro, para a casca.
    Estado,
    /// Esquece o chaveiro (a entrada acabou).
    Fechar,
}

/// Por que a cifra cega da mídia não deu conta de um quadro.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErroDaMidiaCega {
    /// Este app ainda não tem a chave da época atual.
    SemChave,
    /// A alça não é de um cifrador vivo.
    SemCifrador,
    /// O que a cifra recusou.
    Cifra(ErroDeCifra),
}

impl core::fmt::Display for ErroDaMidiaCega {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::SemChave => f.write_str("ainda sem a chave"),
            Self::SemCifrador => f.write_str("sem cifrador nesta alça"),
            Self::Cifra(erro) => write!(f, "{erro:?}"),
        }
    }
}

/// Um cifrador de mídia vivo: o remetente que o servidor deu e a carga.
struct Vivo {
    cifrador: Cifrador,
    remetente: u32,
    carga: Carga,
}

/// O servidor cego de uma página: o chaveiro da entrada, o acaso, os
/// cifradores de anexo e de mídia, e o decifrador da mídia.
#[derive(Default)]
pub struct CegoDaPagina {
    acaso: Acaso,
    chaveiro: Option<Chaveiro>,
    anexos: BTreeMap<u32, cego::CifradorDeAnexo>,
    midia: BTreeMap<u32, Vivo>,
    decifrador: Decifrador,
    ultima_alca: u32,
}

impl core::fmt::Debug for CegoDaPagina {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("CegoDaPagina")
            .field("chaveiro", &self.chaveiro)
            .field("midia", &self.midia.len())
            .finish_non_exhaustive()
    }
}

fn hex(bytes: &[u8]) -> String {
    use core::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

fn de_hex<const N: usize>(texto: &str) -> Option<[u8; N]> {
    if texto.len() != N * 2 || !texto.is_ascii() {
        return None;
    }
    let mut saida = [0_u8; N];
    for (i, byte) in saida.iter_mut().enumerate() {
        *byte = u8::from_str_radix(texto.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    Some(saida)
}

fn erro(texto: &str) -> Value {
    json!({ "erro": texto })
}

/// Um `ErroCego` no JSON da casca: «ainda sem a chave» leva a época.
fn erro_cego(falha: ErroCego) -> Value {
    match falha {
        ErroCego::SemChave(epoca) => json!({ "erro": "SemChave", "epoca": epoca }),
        outro => json!({ "erro": format!("{outro:?}") }),
    }
}

fn conteudo_em_json(conteudo: Conteudo) -> Value {
    json!({
        "texto": conteudo.texto,
        "anexo": conteudo.anexo.map(|a| AnexoNaCasca { nome: a.nome, tipo: a.tipo, tamanho: a.tamanho }),
    })
}

impl CegoDaPagina {
    /// Sem chaveiro, sem acaso.
    #[must_use]
    pub fn nova() -> Self {
        Self::default()
    }

    /// Mistura o acaso que a página sorteou.
    pub fn misturar_acaso(&mut self, bytes: &[u8]) {
        self.acaso.misturar(bytes);
    }

    /// O chaveiro desta entrada, se há um.
    #[must_use]
    pub const fn chaveiro(&self) -> Option<&Chaveiro> {
        self.chaveiro.as_ref()
    }

    fn estado(&self) -> Value {
        match &self.chaveiro {
            None => json!({ "aberto": false }),
            Some(c) => json!({
                "aberto": true,
                "cego": c.e_cego(),
                "epoca": c.epoca_atual(),
                "tem_a_chave": c.tem_a_chave(),
                "epocas": c.epocas().collect::<Vec<_>>(),
            }),
        }
    }

    /// Um pedido da casca, em JSON; a resposta, em JSON.
    pub fn operar(&mut self, texto: &str) -> Value {
        let pedido: Pedido = match serde_json::from_str(texto) {
            Ok(p) => p,
            Err(falha) => return json!({ "erro": "json", "texto": falha.to_string() }),
        };
        match pedido {
            Pedido::ChaveNova => {
                if !self.acaso.semeado() {
                    return erro("SemAcaso");
                }
                let mut bytes = [0_u8; 32];
                self.acaso.encher(&mut bytes);
                let chave = ChaveDeEnvelope::de_bytes(bytes);
                let publica = chave.publica();
                json!({
                    "chave": hex(&chave.bytes()),
                    "publica": hex(&publica),
                    "assinar": hex(&cego::o_que_se_assina(&publica)),
                })
            }
            Pedido::ChaveDaSemente { semente } => {
                let Some(semente) = de_hex::<32>(&semente) else {
                    return erro("semente");
                };
                let chave = ChaveDeEnvelope::da_semente(&semente);
                let publica = chave.publica();
                json!({
                    "chave": hex(&chave.bytes()),
                    "publica": hex(&publica),
                    "assinar": hex(&cego::o_que_se_assina(&publica)),
                })
            }
            Pedido::Preparar { chave } => {
                let Some(bytes) = de_hex::<32>(&chave) else {
                    return erro("chave");
                };
                let publica = ChaveDeEnvelope::de_bytes(bytes).publica();
                json!({ "publica": hex(&publica), "assinar": hex(&cego::o_que_se_assina(&publica)) })
            }
            Pedido::Material {
                publica,
                assinatura,
            } => match (de_hex::<32>(&publica), de_hex::<64>(&assinatura)) {
                (Some(p), Some(a)) => json!({ "material": hex(&cego::material(&p, &a)) }),
                _ => erro("material"),
            },
            Pedido::Abrir {
                eu,
                chave,
                convite,
                identidade,
                material,
            } => {
                let Some(bytes) = de_hex::<32>(&chave) else {
                    return erro("chave");
                };
                let mut chaveiro = Chaveiro::novo(PersonId(eu), ChaveDeEnvelope::de_bytes(bytes));
                match (
                    identidade.as_deref().and_then(de_hex::<32>),
                    material
                        .as_deref()
                        .and_then(de_hex::<{ cego::BYTES_DO_MATERIAL }>),
                ) {
                    (Some(identidade), Some(material)) => {
                        chaveiro = chaveiro.com_identidade(identidade.to_vec(), material.to_vec());
                    }
                    (None, None) => {}
                    _ => return erro("identidade"),
                }
                if let Some(link) = convite {
                    match cego::segredo_do_link(&link) {
                        Ok(segredo) => chaveiro = chaveiro.com_segredo_do_convite(segredo),
                        Err(falha) => return erro_cego(falha),
                    }
                }
                self.chaveiro = Some(chaveiro);
                self.midia.clear();
                self.anexos.clear();
                self.decifrador = Decifrador::default();
                self.estado()
            }
            Pedido::Receber(mensagem) => self.receber(mensagem),
            Pedido::Nomes { nomes, agora } => {
                let Some(chaveiro) = self.chaveiro.as_mut() else {
                    return erro("SemChaveiro");
                };
                chaveiro.conhecer_nomes(nomes.into_iter().map(|(id, nome)| (PersonId(id), nome)));
                chaveiro.agora(agora);
                Value::Null
            }
            Pedido::Registrar { registros } => {
                let Some(chaveiro) = self.chaveiro.as_mut() else {
                    return erro("SemChaveiro");
                };
                let enviar: Vec<CegoDoCliente> = chaveiro
                    .registrar(registros)
                    .into_iter()
                    .filter_map(CegoDoCliente::de)
                    .collect();
                json!({ "enviar": enviar, "lista": chaveiro.lista_conferida() })
            }
            Pedido::Lista => json!(self.chaveiro.as_ref().and_then(Chaveiro::lista_conferida)),
            Pedido::Cifrar {
                canal,
                texto,
                anexo,
            } => {
                let Some(chaveiro) = &self.chaveiro else {
                    return erro("SemChaveiro");
                };
                if !self.acaso.semeado() {
                    return erro("SemAcaso");
                }
                let conteudo = Conteudo {
                    texto,
                    anexo: anexo.map(|a| AnexoCego {
                        nome: a.nome,
                        tipo: a.tipo,
                        tamanho: a.tamanho,
                    }),
                };
                let acaso = &mut self.acaso;
                match chaveiro.cifrar_corpo(ChannelId(canal), &conteudo, &mut |b| acaso.encher(b)) {
                    Ok(corpo) => json!({ "corpo": corpo }),
                    Err(falha) => erro_cego(falha),
                }
            }
            Pedido::AbrirCorpo {
                canal,
                autor,
                corpo,
            } => {
                let Some(chaveiro) = &self.chaveiro else {
                    return erro("SemChaveiro");
                };
                match chaveiro.abrir_corpo(ChannelId(canal), PersonId(autor), &corpo) {
                    Ok(conteudo) => conteudo_em_json(conteudo),
                    Err(falha) => erro_cego(falha),
                }
            }
            Pedido::AbrirTrancadas(trancadas) => {
                let Some(chaveiro) = &self.chaveiro else {
                    return json!({ "abertas": [], "trancadas": trancadas.len() });
                };
                // Cada uma volta com o canal, o id e o corpo, que é o que o
                // `Room::abrir_mensagem` confere; «ainda sem a chave» fica
                // trancada, e a que não abre com a chave que há vai em
                // `nao_abriram` (não volta a ser tentada).
                let mut abertas = Vec::new();
                let mut nao_abriram = Vec::new();
                let mut ficaram = 0_usize;
                for t in trancadas {
                    let chave = json!({ "id": t.id, "canal": t.canal, "corpo": t.corpo });
                    match chaveiro.abrir_corpo(ChannelId(t.canal), PersonId(t.autor), &t.corpo) {
                        Ok(conteudo) => {
                            let mut aberta = conteudo_em_json(conteudo);
                            if let (Some(objeto), Value::Object(chave)) =
                                (aberta.as_object_mut(), chave)
                            {
                                objeto.extend(chave);
                            }
                            abertas.push(aberta);
                        }
                        Err(ErroCego::SemChave(_)) => ficaram += 1,
                        Err(_) => nao_abriram.push(chave),
                    }
                }
                json!({ "abertas": abertas, "nao_abriram": nao_abriram, "trancadas": ficaram })
            }
            Pedido::Convite {
                observacao,
                entra_direto,
            } => {
                let Some(chaveiro) = &self.chaveiro else {
                    return erro("SemChaveiro");
                };
                if !self.acaso.semeado() {
                    return erro("SemAcaso");
                }
                let acaso = &mut self.acaso;
                match chaveiro.convite(observacao, entra_direto, &mut |b| acaso.encher(b)) {
                    Ok((segredo, pedido)) => json!({
                        "segredo": cego::segredo_para_o_link(&segredo),
                        "enviar": CegoDoCliente::de(pedido),
                    }),
                    Err(falha) => erro_cego(falha),
                }
            }
            Pedido::TamanhoCifrado(claro) => json!(cego::tamanho_do_anexo_cifrado(claro)),
            Pedido::Estado => self.estado(),
            Pedido::Fechar => {
                self.chaveiro = None;
                self.midia.clear();
                self.anexos.clear();
                self.decifrador = Decifrador::default();
                self.estado()
            }
        }
    }

    fn receber(&mut self, mensagem: Value) -> Value {
        let Some(chaveiro) = self.chaveiro.as_mut() else {
            return erro("SemChaveiro");
        };
        let lida: CegoDoServidor = match serde_json::from_value(mensagem) {
            Ok(m) => m,
            // Uma mensagem que não é cega não é deste chaveiro.
            Err(_) => return json!({ "nao_e_cega": true }),
        };
        let precisa_de_acaso = matches!(
            lida,
            CegoDoServidor::CegoGire { .. }
                | CegoDoServidor::CegoFaltaChave { .. }
                | CegoDoServidor::CegoEnvelopeDoConvite { .. }
        );
        if precisa_de_acaso && !self.acaso.semeado() {
            return erro("SemAcaso");
        }
        let acaso = &mut self.acaso;
        let recebido = chaveiro.receber(&lida.into(), &mut |b| acaso.encher(b));
        let lista = chaveiro.lista_conferida();
        if recebido.chaves_novas {
            self.trocar_chaves_da_midia();
        }
        // Este app respondeu ao pedido da primeira época: é o dono, e a
        // interface lhe diz que perder todos os aparelhos é perder o histórico.
        let criou_a_primeira = recebido
            .enviar
            .iter()
            .any(|m| matches!(m, ClientMessage::CegoNovaEpoca { epoca: 1, .. }));
        let enviar: Vec<CegoDoCliente> = recebido
            .enviar
            .into_iter()
            .filter_map(CegoDoCliente::de)
            .collect();
        // Os registros do que acabou de ser selado: a página assina
        // `assinar` com a identidade (WebCrypto) e devolve em `Registrar`.
        let por_assinar: Vec<Value> = recebido
            .por_assinar
            .iter()
            .map(|p| json!({ "registro": p.registro, "assinar": hex(&p.assinar) }))
            .collect();
        let mut resposta = json!({
            "enviar": enviar,
            "por_assinar": por_assinar,
            "lista_mudou": recebido.lista_mudou,
            "lista": lista,
            "chaves_novas": recebido.chaves_novas,
            "recusa": recebido.recusa,
            "convite_criado": recebido.convite_criado,
            "remetente": recebido.remetente,
            "criou_a_primeira": criou_a_primeira,
        });
        if let (Some(objeto), Value::Object(estado)) = (resposta.as_object_mut(), self.estado()) {
            objeto.extend(estado);
        }
        resposta
    }

    /// Chegaram chaves: o decifrador passa a aceitar as duas épocas mais
    /// novas, e cada cifrador vivo recomeça na chave atual com o **mesmo**
    /// remetente (o contrato da N5, ADR 0076).
    fn trocar_chaves_da_midia(&mut self) {
        let Some(chaveiro) = &self.chaveiro else {
            return;
        };
        let mut chaves = chaveiro.chaves_de_midia();
        chaves.sort_by_key(|c| c.epoca);
        for chave in &chaves {
            self.decifrador.trocar_chave(chave);
        }
        if let Some(atual) = chaveiro.chave_de_midia_atual() {
            for vivo in self.midia.values_mut() {
                if vivo.cifrador.epoca() < atual.epoca {
                    vivo.cifrador = Cifrador::novo_cego(&atual, vivo.remetente);
                }
            }
        }
    }

    fn proxima_alca(&mut self) -> u32 {
        self.ultima_alca = self.ultima_alca.wrapping_add(1).max(1);
        self.ultima_alca
    }

    /// Um cifrador de anexo com a chave atual: a alça e o cabeçalho (os
    /// primeiros bytes do arquivo cifrado).
    ///
    /// # Errors
    ///
    /// O `ErroCego` (`SemChave`), ou `Forma` sem chaveiro ou sem acaso.
    pub fn anexo_novo(&mut self) -> Result<(u32, Vec<u8>), ErroCego> {
        let chaveiro = self.chaveiro.as_ref().ok_or(ErroCego::Forma)?;
        if !self.acaso.semeado() {
            return Err(ErroCego::SemAcaso);
        }
        let acaso = &mut self.acaso;
        let cifrador = chaveiro.cifrador_de_anexo(&mut |b| acaso.encher(b))?;
        let cabecalho = cifrador.cabecalho().to_vec();
        let alca = self.proxima_alca();
        self.anexos.insert(alca, cifrador);
        Ok((alca, cabecalho))
    }

    /// O próximo bloco de um anexo (até `cego::BLOCO_DO_ANEXO` bytes de
    /// claro). O último esquece a alça.
    ///
    /// # Errors
    ///
    /// `Forma` sem a alça, ou o que a cifra recusou.
    pub fn anexo_bloco(
        &mut self,
        alca: u32,
        claro: &[u8],
        ultimo: bool,
    ) -> Result<Vec<u8>, ErroCego> {
        let cifrador = self.anexos.get_mut(&alca).ok_or(ErroCego::Forma)?;
        let bloco = cifrador.bloco(claro, ultimo);
        if ultimo || bloco.is_err() {
            self.anexos.remove(&alca);
        }
        bloco
    }

    /// Decifra um anexo inteiro.
    ///
    /// # Errors
    ///
    /// Os de `cego::decifrar_anexo`; `Forma` sem chaveiro.
    pub fn anexo_decifrar(&self, cifrado: &[u8]) -> Result<Vec<u8>, ErroCego> {
        self.chaveiro
            .as_ref()
            .ok_or(ErroCego::Forma)?
            .decifrar_anexo(cifrado)
    }

    /// Um cifrador de mídia com o rodapé cego, para uma fonte nova, com o
    /// remetente que o servidor deu (`CegoRemetente`): a alça.
    ///
    /// # Errors
    ///
    /// [`ErroDaMidiaCega::SemChave`] sem a chave da época atual.
    pub fn midia_cifrador(&mut self, remetente: u32, carga: Carga) -> Result<u32, ErroDaMidiaCega> {
        let chave = self
            .chaveiro
            .as_ref()
            .and_then(Chaveiro::chave_de_midia_atual)
            .ok_or(ErroDaMidiaCega::SemChave)?;
        let alca = self.proxima_alca();
        self.midia.insert(
            alca,
            Vivo {
                cifrador: Cifrador::novo_cego(&chave, remetente),
                remetente,
                carga,
            },
        );
        Ok(alca)
    }

    /// Esquece um cifrador de mídia: a fonte fechou. O remetente dele não
    /// volta (a fonte que reabre pede outro).
    pub fn midia_soltar(&mut self, alca: u32) {
        self.midia.remove(&alca);
    }

    /// Cifra a carga do codec (o Opus, o H.264) da fonte da alça.
    ///
    /// # Errors
    ///
    /// [`ErroDaMidiaCega::SemCifrador`], ou o que a cifra recusou.
    pub fn midia_cifrar(&mut self, alca: u32, quadro: &[u8]) -> Result<Vec<u8>, ErroDaMidiaCega> {
        let vivo = self
            .midia
            .get_mut(&alca)
            .ok_or(ErroDaMidiaCega::SemCifrador)?;
        vivo.cifrador
            .cifrar(vivo.carga, quadro)
            .map_err(ErroDaMidiaCega::Cifra)
    }

    /// Decifra um quadro que chegou pelo servidor cego: o remetente (do
    /// rodapé, conferido pela etiqueta) e a carga do codec.
    ///
    /// # Errors
    ///
    /// O que a cifra recusou (curto, época desconhecida, repetido,
    /// adulterado).
    pub fn midia_decifrar(
        &mut self,
        carga: Carga,
        quadro: &[u8],
    ) -> Result<(u32, Vec<u8>), ErroDaMidiaCega> {
        self.decifrador
            .decifrar_cego(carga, quadro)
            .map_err(ErroDaMidiaCega::Cifra)
    }
}

#[cfg(test)]
mod testes {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

    use super::*;
    use ed25519_dalek::Signer as _;

    /// Uma página com acaso, uma identidade Ed25519 de semente fixa, e a
    /// chave de envelope sorteada como a página sorteia.
    struct Pagina {
        cego: CegoDaPagina,
        id: u64,
        identidade: ed25519_dalek::SigningKey,
        chave: String,
        material: Vec<u8>,
    }

    fn op(cego: &mut CegoDaPagina, pedido: Value) -> Value {
        cego.operar(&pedido.to_string())
    }

    impl Pagina {
        fn nova(id: u64, semente: u8) -> Self {
            let mut cego = CegoDaPagina::nova();
            cego.misturar_acaso(&[semente; 64]);
            let nova = op(&mut cego, json!("ChaveNova"));
            let identidade = ed25519_dalek::SigningKey::from_bytes(&[semente; 32]);
            let assinar: Vec<u8> = (0..nova["assinar"].as_str().unwrap().len() / 2)
                .map(|i| {
                    u8::from_str_radix(&nova["assinar"].as_str().unwrap()[i * 2..i * 2 + 2], 16)
                        .unwrap()
                })
                .collect();
            let assinatura = identidade.sign(&assinar).to_bytes();
            let material = op(
                &mut cego,
                json!({ "Material": { "publica": nova["publica"], "assinatura": hex(&assinatura) } }),
            );
            let material: Vec<u8> = {
                let h = material["material"].as_str().unwrap();
                (0..h.len() / 2)
                    .map(|i| u8::from_str_radix(&h[i * 2..i * 2 + 2], 16).unwrap())
                    .collect()
            };
            let chave = nova["chave"].as_str().unwrap().to_owned();
            Self {
                cego,
                id,
                identidade,
                chave,
                material,
            }
        }

        fn membro(&self) -> ChaveDeMembro {
            ChaveDeMembro {
                pessoa: PersonId(self.id),
                identidade: self.identidade.verifying_key().as_bytes().to_vec(),
                material: self.material.clone(),
            }
        }

        fn entrar(&mut self, convite: Option<&str>) {
            let r = op(
                &mut self.cego,
                json!({ "Abrir": { "eu": self.id, "chave": self.chave, "convite": convite } }),
            );
            assert_eq!(r["aberto"], true, "{r}");
            self.receber(&ServerMessage::CegoEstado {
                grupo: Grupo([7; 16]),
                epoca: 0,
            });
        }

        /// Uma mensagem do servidor pelo JSON do fio (o do `seele-web`).
        fn receber(&mut self, m: &ServerMessage) -> Value {
            let json = serde_json::to_value(m).unwrap();
            op(&mut self.cego, json!({ "Receber": json }))
        }
    }

    /// O que a página mandaria: pelo JSON do `ClientMessage` de verdade.
    fn enviados(r: &Value) -> Vec<ClientMessage> {
        r["enviar"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| serde_json::from_value(m.clone()).unwrap())
            .collect()
    }

    fn chaves_para(envelopes: &[EnvelopeDaChave], para: u64) -> ServerMessage {
        ServerMessage::CegoChaves {
            envelopes: envelopes
                .iter()
                .filter(|e| e.para == PersonId(para))
                .cloned()
                .collect(),
        }
    }

    /// O dono cria a época 1 para ele e para a página da Maria.
    fn dono_e_maria() -> (Pagina, Pagina) {
        let mut dono = Pagina::nova(1, 1);
        let mut maria = Pagina::nova(2, 2);
        dono.entrar(None);
        maria.entrar(None);
        let r = dono.receber(&ServerMessage::CegoGire {
            epoca: 1,
            membros: vec![dono.membro(), maria.membro()],
        });
        let [ClientMessage::CegoNovaEpoca { envelopes, .. }] = &enviados(&r)[..] else {
            panic!("{r}");
        };
        assert_eq!(envelopes.len(), 2, "o material da página confere");
        assert_eq!(r["criou_a_primeira"], true);
        let r = dono.receber(&chaves_para(envelopes, 1));
        assert_eq!(r["chaves_novas"], true);
        assert_eq!(r["tem_a_chave"], true);
        assert_eq!(
            maria.receber(&chaves_para(envelopes, 2))["chaves_novas"],
            true
        );
        (dono, maria)
    }

    /// **A página registra o que sela e confere a lista** (o 17), pelo JSON:
    /// abre com a identidade, vê a lista do servidor, sela no giro, assina
    /// `assinar` (aqui com a Ed25519 do teste; na página, o WebCrypto) e
    /// manda o `CegoRegistrar`.
    #[test]
    fn a_pagina_registra_o_que_sela_e_confere_a_lista() {
        let mut dono = Pagina::nova(1, 1);
        let maria = Pagina::nova(2, 2);
        let identidade = hex(dono.identidade.verifying_key().as_bytes());
        let material = hex(&dono.material);
        let r = op(
            &mut dono.cego,
            json!({ "Abrir": { "eu": 1, "chave": dono.chave, "convite": null,
                               "identidade": identidade, "material": material } }),
        );
        assert_eq!(r["aberto"], true, "{r}");
        dono.receber(&ServerMessage::CegoEstado {
            grupo: Grupo([7; 16]),
            epoca: 0,
        });
        assert!(
            op(&mut dono.cego, json!("Lista")).is_null(),
            "sem a lista do servidor"
        );
        let r = dono.receber(&ServerMessage::CegoLista {
            entradas: vec![],
            de_novo: true,
            resposta: false,
        });
        assert_eq!(r["lista_mudou"], true);
        assert!(r["lista"].is_object());
        op(
            &mut dono.cego,
            json!({ "Nomes": { "nomes": [[1, "Dono"], [2, "Maria"]], "agora": 1_796_300_000_u64 } }),
        );
        let r = dono.receber(&ServerMessage::CegoGire {
            epoca: 1,
            membros: vec![dono.membro(), maria.membro()],
        });
        let [ClientMessage::CegoNovaEpoca { envelopes, .. }] = &enviados(&r)[..] else {
            panic!("{r}");
        };
        let envelopes = envelopes.clone();
        let por_assinar = r["por_assinar"].as_array().unwrap();
        assert_eq!(por_assinar.len(), 2);
        let registros: Vec<Value> = por_assinar
            .iter()
            .map(|p| {
                let assinar: Vec<u8> = {
                    let h = p["assinar"].as_str().unwrap();
                    (0..h.len() / 2)
                        .map(|i| u8::from_str_radix(&h[i * 2..i * 2 + 2], 16).unwrap())
                        .collect()
                };
                let mut registro = p["registro"].clone();
                registro["assinatura"] = json!(dono.identidade.sign(&assinar).to_bytes().to_vec());
                registro
            })
            .collect();
        let r = op(
            &mut dono.cego,
            json!({ "Registrar": { "registros": registros } }),
        );
        let [ClientMessage::CegoRegistrar { registros }] = &enviados(&r)[..] else {
            panic!("{r}");
        };
        assert_eq!(registros[1].nome_para, "Maria");
        // O servidor devolve as chaves e responde com as linhas guardadas.
        dono.receber(&chaves_para(&envelopes, 1));
        let entradas: Vec<EntradaDaLista> = envelopes
            .iter()
            .map(|e| EntradaDaLista {
                epoca: e.epoca,
                para: e.para,
                registro: registros.iter().find(|r| r.para == e.para).cloned(),
            })
            .collect();
        let r = dono.receber(&ServerMessage::CegoLista {
            entradas,
            de_novo: false,
            resposta: true,
        });
        let lista = &r["lista"];
        assert_eq!(lista["alarmes"], 0, "{lista}");
        assert_eq!(lista["para_conferir"], 0, "{lista}");
        assert_eq!(lista["pessoas"].as_array().unwrap().len(), 2);
        assert_eq!(lista["sumidas"].as_array().unwrap().len(), 0);
    }

    fn registro_de_teste() -> RegistroDaChave {
        RegistroDaChave {
            epoca: 2,
            para: PersonId(4),
            identidade_para: vec![5; 32],
            material_para: vec![6; 97],
            nome_para: "Maria".into(),
            por: PersonId(1),
            identidade_por: vec![7; 32],
            quando: 1_796_300_000,
            resumo: vec![8; 32],
            assinatura: vec![9; 64],
        }
    }

    /// A chave de envelope da conta, na página, é a do app nativo da mesma
    /// pessoa: a mesma pública (a `to_montgomery` da Ed25519) e o mesmo
    /// escalar, sem acaso nenhum.
    #[test]
    fn a_chave_da_semente_e_a_do_app_nativo() {
        let semente = [7_u8; 32];
        let mut cego = CegoDaPagina::nova();
        let derivada = op(
            &mut cego,
            json!({ "ChaveDaSemente": { "semente": hex(&semente) } }),
        );
        let nativa = ChaveDeEnvelope::da_semente(&semente);
        let montgomery = ed25519_dalek::SigningKey::from_bytes(&semente)
            .verifying_key()
            .to_montgomery()
            .to_bytes();
        assert_eq!(derivada["publica"], json!(hex(&montgomery)));
        assert_eq!(derivada["publica"], json!(hex(&nativa.publica())));
        assert_eq!(derivada["chave"], json!(hex(&nativa.bytes())));
        assert_eq!(
            derivada["assinar"],
            json!(hex(&cego::o_que_se_assina(&montgomery)))
        );
        // A mesma semente, a mesma chave; outra semente, outra.
        let de_novo = op(
            &mut cego,
            json!({ "ChaveDaSemente": { "semente": hex(&semente) } }),
        );
        assert_eq!(de_novo, derivada);
        let outra = op(
            &mut cego,
            json!({ "ChaveDaSemente": { "semente": hex(&[8_u8; 32]) } }),
        );
        assert_ne!(outra["publica"], derivada["publica"]);
        // Uma semente torta é recusada, sem chave.
        let torta = op(&mut cego, json!({ "ChaveDaSemente": { "semente": "abc" } }));
        assert!(torta.get("chave").is_none(), "{torta}");
        assert!(torta.get("erro").is_some(), "{torta}");
    }

    #[test]
    fn o_espelho_fala_o_json_do_fio() {
        let envelope = EnvelopeDaChave {
            para: PersonId(3),
            epoca: 2,
            selado: vec![1, 2, 3],
        };
        let membro = ChaveDeMembro {
            pessoa: PersonId(4),
            identidade: vec![5; 32],
            material: vec![6; 97],
        };
        let do_servidor = [
            ServerMessage::CegoEstado {
                grupo: Grupo([9; 16]),
                epoca: 4,
            },
            ServerMessage::CegoChaves {
                envelopes: vec![envelope.clone()],
            },
            ServerMessage::CegoGire {
                epoca: 5,
                membros: vec![membro.clone()],
            },
            ServerMessage::CegoFaltaChave {
                membro: membro.clone(),
                epocas: vec![1, 2],
            },
            ServerMessage::CegoEnvelopeDoConvite {
                envelope: vec![1; 40],
            },
            ServerMessage::CegoConviteCriado { token: "t".into() },
            ServerMessage::CegoRemetente { remetente: 8 },
            ServerMessage::CegoRecusado {
                motivo: RecusaCega::EpocaFora,
            },
            ServerMessage::CegoLista {
                entradas: vec![
                    EntradaDaLista {
                        epoca: 2,
                        para: PersonId(4),
                        registro: Some(registro_de_teste()),
                    },
                    EntradaDaLista {
                        epoca: 2,
                        para: PersonId(5),
                        registro: None,
                    },
                ],
                de_novo: true,
                resposta: false,
            },
        ];
        for m in do_servidor {
            let json = serde_json::to_value(&m).unwrap();
            let espelho: CegoDoServidor = serde_json::from_value(json.clone()).unwrap();
            assert_eq!(serde_json::to_value(&espelho).unwrap(), json);
            assert_eq!(ServerMessage::from(espelho), m);
        }
        let do_cliente = [
            ClientMessage::CegoNovaEpoca {
                epoca: 1,
                envelopes: vec![envelope.clone()],
            },
            ClientMessage::CegoEntregar {
                envelopes: vec![envelope],
            },
            ClientMessage::CegoCriarConvite {
                observacao: "Maria".into(),
                entra_direto: true,
                envelope: vec![2; 50],
            },
            ClientMessage::CegoPedirRemetente,
            ClientMessage::CegoRegistrar {
                registros: vec![registro_de_teste()],
            },
        ];
        for m in do_cliente {
            let espelho = CegoDoCliente::de(m.clone()).unwrap();
            assert_eq!(
                serde_json::to_value(&espelho).unwrap(),
                serde_json::to_value(&m).unwrap()
            );
        }
        assert!(CegoDoCliente::de(ClientMessage::Ping { timestamp: 1 }).is_none());
    }

    #[test]
    fn a_pagina_escreve_e_a_outra_le_e_sem_a_chave_fica_trancada() {
        let (mut dono, mut maria) = dono_e_maria();
        let r = op(
            &mut dono.cego,
            json!({ "Cifrar": { "canal": 3, "texto": "bom dia", "anexo": null } }),
        );
        let corpo = r["corpo"].as_str().unwrap().to_owned();
        assert!(corpo.starts_with(cego::PREFIXO_DO_CORPO));
        assert!(!corpo.contains("bom dia"));
        let aberto = op(
            &mut maria.cego,
            json!({ "AbrirCorpo": { "canal": 3, "autor": 1, "corpo": corpo } }),
        );
        assert_eq!(aberto["texto"], "bom dia");
        // Outro canal ou outro autor não abre.
        let torto = op(
            &mut maria.cego,
            json!({ "AbrirCorpo": { "canal": 4, "autor": 1, "corpo": corpo } }),
        );
        assert_eq!(torto["erro"], "NaoAbriu");

        // Quem entra agora fica sem a chave até um membro entregar.
        let mut ana = Pagina::nova(5, 5);
        ana.entrar(None);
        ana.receber(&ServerMessage::CegoEstado {
            grupo: Grupo([7; 16]),
            epoca: 1,
        });
        let trancada = json!([{ "id": "m9", "canal": 3, "autor": 1, "corpo": corpo }]);
        let r = op(&mut ana.cego, json!({ "AbrirTrancadas": trancada }));
        assert_eq!(r["abertas"], json!([]));
        assert_eq!(r["trancadas"], 1);
        let sem = op(
            &mut ana.cego,
            json!({ "Cifrar": { "canal": 3, "texto": "oi", "anexo": null } }),
        );
        assert_eq!(sem, json!({ "erro": "SemChave", "epoca": 1 }));

        let r = maria.receber(&ServerMessage::CegoFaltaChave {
            membro: ana.membro(),
            epocas: vec![1],
        });
        let [ClientMessage::CegoEntregar { envelopes }] = &enviados(&r)[..] else {
            panic!("{r}");
        };
        assert_eq!(
            ana.receber(&chaves_para(envelopes, 5))["chaves_novas"],
            true
        );
        let torta = json!([{ "id": 4, "canal": 9, "autor": 1, "corpo": corpo }]);
        let r = op(&mut ana.cego, json!({ "AbrirTrancadas": torta }));
        assert_eq!(
            r["nao_abriram"],
            json!([{ "id": 4, "canal": 9, "corpo": corpo }])
        );
        let r = op(&mut ana.cego, json!({ "AbrirTrancadas": trancada }));
        assert_eq!(r["abertas"][0]["id"], "m9");
        assert_eq!(r["abertas"][0]["canal"], 3);
        assert_eq!(r["abertas"][0]["corpo"], corpo);
        assert_eq!(r["abertas"][0]["texto"], "bom dia");
        assert_eq!(r["trancadas"], 0);
    }

    #[test]
    fn o_anexo_vai_cifrado_e_o_nome_vai_no_corpo() {
        let (mut dono, mut maria) = dono_e_maria();
        let arquivo: Vec<u8> = (0..150_000_u32).map(|i| (i % 251) as u8).collect();
        let (alca, mut cifrado) = dono.cego.anexo_novo().unwrap();
        let pedacos: Vec<&[u8]> = arquivo.chunks(cego::BLOCO_DO_ANEXO).collect();
        for (i, pedaco) in pedacos.iter().enumerate() {
            cifrado.extend(
                dono.cego
                    .anexo_bloco(alca, pedaco, i + 1 == pedacos.len())
                    .unwrap(),
            );
        }
        let tamanho = op(&mut dono.cego, json!({ "TamanhoCifrado": arquivo.len() }));
        assert_eq!(tamanho, json!(cifrado.len()));
        assert!(
            dono.cego.anexo_bloco(alca, b"x", true).is_err(),
            "a alça foi esquecida"
        );
        assert_eq!(maria.cego.anexo_decifrar(&cifrado).unwrap(), arquivo);

        let r = op(
            &mut dono.cego,
            json!({ "Cifrar": { "canal": 1, "texto": "", "anexo": { "nome": "férias.jpg", "tipo": "image/jpeg", "tamanho": arquivo.len() } } }),
        );
        let corpo = r["corpo"].as_str().unwrap();
        assert!(!corpo.contains("férias"));
        let aberto = op(
            &mut maria.cego,
            json!({ "AbrirCorpo": { "canal": 1, "autor": 1, "corpo": corpo } }),
        );
        assert_eq!(aberto["anexo"]["nome"], "férias.jpg");
        assert_eq!(aberto["anexo"]["tamanho"], arquivo.len());
    }

    #[test]
    fn a_voz_e_a_tela_vao_com_o_rodape_cego_e_trocam_de_epoca_com_o_mesmo_remetente() {
        let (mut dono, mut maria) = dono_e_maria();
        let voz = dono.cego.midia_cifrador(11, Carga::Voz).unwrap();
        let opus = [0x78_u8, 1, 2, 3, 4, 5];
        let cifrado = dono.cego.midia_cifrar(voz, &opus).unwrap();
        assert_eq!(
            maria.cego.midia_decifrar(Carga::Voz, &cifrado).unwrap(),
            (11, opus.to_vec())
        );
        assert!(
            maria.cego.midia_decifrar(Carga::Voz, &cifrado).is_err(),
            "repetido"
        );

        // A época 2: o cifrador vivo troca de chave e fica com o remetente.
        let r = dono.receber(&ServerMessage::CegoGire {
            epoca: 2,
            membros: vec![dono.membro(), maria.membro()],
        });
        let [ClientMessage::CegoNovaEpoca { envelopes, .. }] = &enviados(&r)[..] else {
            panic!("{r}");
        };
        dono.receber(&chaves_para(envelopes, 1));
        let novo = dono.cego.midia_cifrar(voz, b"depois").unwrap();
        // Maria ainda não tem a 2: não decifra.
        assert!(maria.cego.midia_decifrar(Carga::Voz, &novo).is_err());
        maria.receber(&chaves_para(envelopes, 2));
        let novo = dono.cego.midia_cifrar(voz, b"depois 2").unwrap();
        assert_eq!(
            maria.cego.midia_decifrar(Carga::Voz, &novo).unwrap(),
            (11, b"depois 2".to_vec())
        );
        dono.cego.midia_soltar(voz);
        assert_eq!(
            dono.cego.midia_cifrar(voz, b"x"),
            Err(ErroDaMidiaCega::SemCifrador)
        );
    }

    #[test]
    fn sem_chave_nao_ha_cifrador_de_midia_e_sem_acaso_nada_sorteia() {
        let mut ana = Pagina::nova(5, 5);
        ana.entrar(None);
        assert_eq!(
            ana.cego.midia_cifrador(1, Carga::Voz),
            Err(ErroDaMidiaCega::SemChave)
        );
        let mut crua = CegoDaPagina::nova();
        assert_eq!(
            op(&mut crua, json!("ChaveNova")),
            json!({ "erro": "SemAcaso" })
        );
        crua.misturar_acaso(&[1; 16]);
        assert_eq!(
            op(&mut crua, json!("ChaveNova")),
            json!({ "erro": "SemAcaso" }),
            "16 bytes não semeiam"
        );
    }

    #[test]
    fn o_convite_com_a_chave_abre_na_entrada_pela_pagina() {
        let (mut dono, _) = dono_e_maria();
        let r = op(
            &mut dono.cego,
            json!({ "Convite": { "observacao": "Ana", "entra_direto": true } }),
        );
        let segredo = r["segredo"].as_str().unwrap().to_owned();
        let ClientMessage::CegoCriarConvite { envelope, .. } =
            serde_json::from_value(r["enviar"].clone()).unwrap()
        else {
            panic!("{r}");
        };
        let mut ana = Pagina::nova(5, 5);
        ana.entrar(Some(&segredo));
        let r = ana.receber(&ServerMessage::CegoEnvelopeDoConvite { envelope });
        assert_eq!(r["chaves_novas"], true);
        assert_eq!(r["tem_a_chave"], true);
        let [ClientMessage::CegoEntregar { envelopes }] = &enviados(&r)[..] else {
            panic!("{r}");
        };
        assert!(envelopes.iter().all(|e| e.para == PersonId(5)));
    }

    #[test]
    fn a_chave_guardada_da_a_mesma_publica_e_o_hex_torto_e_recusado() {
        let mut p = Pagina::nova(1, 9);
        let preparado = op(&mut p.cego, json!({ "Preparar": { "chave": p.chave } }));
        assert_eq!(
            cego::conferir_material(p.identidade.verifying_key().as_bytes(), &p.material)
                .map(|publica| hex(&publica))
                .unwrap(),
            preparado["publica"].as_str().unwrap()
        );
        assert_eq!(
            op(&mut p.cego, json!({ "Preparar": { "chave": "zz" } })),
            json!({ "erro": "chave" })
        );
        assert_eq!(
            op(
                &mut p.cego,
                json!({ "Receber": { "Ping": { "timestamp": 1 } } })
            ),
            json!({ "erro": "SemChaveiro" })
        );
        p.entrar(None);
        assert_eq!(
            op(
                &mut p.cego,
                json!({ "Receber": { "Pong": { "timestamp": 1 } } })
            ),
            json!({ "nao_e_cega": true })
        );
    }

    #[test]
    fn o_acaso_nao_repete_e_anda() {
        let mut a = Acaso::default();
        a.misturar(&[3; 32]);
        let mut x = [0_u8; 48];
        let mut y = [0_u8; 48];
        a.encher(&mut x);
        a.encher(&mut y);
        assert_ne!(x, y);
        assert_ne!(x[..32], x[16..]);
    }
}
