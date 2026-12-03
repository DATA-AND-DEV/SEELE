//! As listas que a conta sincroniza entre os aparelhos: servidores, amigos,
//! perfil e preferências (desenho da conta, «O que entra», item 5, e decisões
//! A, L e N).
//!
//! - **A chave sai da identidade** (decisão N): `HKDF-SHA-256(ikm =
//!   identidade, sem sal, info = "seele-listas-v1")`. As 24 palavras recuperam
//!   a identidade e, com ela, as listas.
//! - **O servidor de contas não lê nada** (decisão A): cada item vai cifrado, e
//!   o id dele é um HMAC da chave natural do item (o código do amigo, a chave
//!   do servidor…) com uma subchave das listas. Dois aparelhos que lembram o
//!   mesmo amigo chegam ao mesmo id sem combinar nada, e o serviço não sabe
//!   quem é o amigo. O id entra no contexto autenticado da cifra: o serviço
//!   não troca o conteúdo de um item pelo de outro.
//! - **A junção é por item**: o último que mudou vence (`mudado_em`, com o
//!   nome do aparelho e a marca de apagado para desempatar igual nos dois
//!   lados); apagar é uma marca que também viaja, nunca um sumiço. A versão
//!   que o serviço dá (o contador da conta) serve só para pedir «o que mudou
//!   desde»; quem vence quem é decidido aqui, no cliente.
//!
//! O tempo chega como argumento (milissegundos Unix, do relógio do aparelho),
//! e uma mudança nova num aparelho nunca fica com tempo menor que a anterior do
//! mesmo item, mesmo que o relógio tenha voltado.

use std::collections::BTreeMap;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use hkdf::Hkdf;
use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use zeroize::Zeroize;

use crate::api::{
    Cifrado, ItemParaGravar, PedidoGravarListas, RespostaGravarListas, RespostaListas, TETO_DO_ITEM,
};
use crate::cifra;
use crate::Aleatorio;

const ROTULO_DAS_LISTAS: &[u8] = b"seele-listas-v1";
const INFO_CIFRA: &[u8] = b"seele-listas-v1/cifra";
const INFO_IDS: &[u8] = b"seele-listas-v1/ids";
const CONTEXTO: &str = "seele-listas-v1\n";
/// O id é o HMAC truncado em 16 bytes: 128 bits, sem colisão por acaso.
const BYTES_DO_ID: usize = 16;
/// A versão do texto dentro da cifra.
const VERSAO_DO_REGISTRO: u8 = 1;

/// A chave das listas, e as duas subchaves que saem dela (a da cifra e a dos
/// ids). Some da memória ao sair de cena.
#[derive(Clone)]
pub struct ChaveDasListas {
    raiz: [u8; 32],
    cifra: [u8; 32],
    ids: [u8; 32],
}

impl ChaveDasListas {
    /// A chave das listas da identidade (decisão N).
    pub fn da_identidade(identidade: &[u8; 32]) -> Self {
        let mut raiz = [0u8; 32];
        let mut cifra = [0u8; 32];
        let mut ids = [0u8; 32];
        // 32 bytes estão sempre dentro do limite do HKDF-SHA-256 (255 × 32):
        // os `expand` abaixo não falham.
        let _ = Hkdf::<Sha256>::new(None, identidade).expand(ROTULO_DAS_LISTAS, &mut raiz);
        let subchaves = Hkdf::<Sha256>::new(None, &raiz);
        let _ = subchaves.expand(INFO_CIFRA, &mut cifra);
        let _ = subchaves.expand(INFO_IDS, &mut ids);
        Self { raiz, cifra, ids }
    }

    /// A chave das listas em si (a das subchaves).
    pub fn bytes(&self) -> &[u8; 32] {
        &self.raiz
    }

    /// O id opaco de um item: o mesmo em todo aparelho da pessoa, e só dela.
    pub fn id_do_item(&self, conteudo: &Conteudo) -> String {
        let (tipo, chave) = conteudo.chave_natural();
        // O HMAC aceita chave de qualquer tamanho.
        let mut mac = match <Hmac<Sha256> as KeyInit>::new_from_slice(&self.ids) {
            Ok(mac) => mac,
            Err(_) => return String::new(),
        };
        mac.update(tipo.as_bytes());
        mac.update(b"\n");
        mac.update(chave.as_bytes());
        let resumo = mac.finalize().into_bytes();
        URL_SAFE_NO_PAD.encode(resumo.get(..BYTES_DO_ID).unwrap_or_default())
    }
}

impl Drop for ChaveDasListas {
    fn drop(&mut self) {
        self.raiz.zeroize();
        self.cifra.zeroize();
        self.ids.zeroize();
    }
}

impl std::fmt::Debug for ChaveDasListas {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ChaveDasListas(…)")
    }
}

/// Um servidor em que a pessoa entra (ou que ela hospeda em algum aparelho).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Servidor {
    /// O que identifica o servidor entre os aparelhos (o código dele, ADR
    /// 0069, ou o endereço, para os que não têm código). É a chave natural do
    /// item: mudar isto é outro item.
    pub chave: String,
    /// O nome como aparece na lista.
    pub nome: String,
    /// O endereço para entrar, se houver.
    #[serde(default)]
    pub endereco: Option<String>,
    /// O convite para entrar, se houver.
    #[serde(default)]
    pub convite: Option<String>,
    /// O ícone (URL de dados ou referência), se houver.
    #[serde(default)]
    pub icone: Option<String>,
    /// Se um aparelho da pessoa hospeda este servidor, o nome dele («hospedado
    /// no PC X»); o banco não sai de lá.
    #[serde(default)]
    pub hospedado_em: Option<String>,
}

/// Um AMIGO da agenda.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Amigo {
    /// O código pessoal do amigo (ADR 0060): a chave natural do item.
    pub codigo: String,
    /// O nome que a pessoa deu a ele.
    pub nome: String,
    /// A lembrança «é ponte» da frente de alcance: este amigo se ofereceu
    /// como ponte.
    #[serde(default)]
    pub e_ponte: bool,
}

/// O perfil da pessoa: um item só por conta.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Perfil {
    /// O nome.
    #[serde(default)]
    pub nome: Option<String>,
    /// O avatar.
    #[serde(default)]
    pub avatar: Option<String>,
    /// O banner.
    #[serde(default)]
    pub banner: Option<String>,
}

/// Uma preferência que faz sentido entre aparelhos. Quais são é de quem usa o
/// crate; aqui é só nome e valor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Preferencia {
    /// O nome da preferência: a chave natural do item.
    pub nome: String,
    /// O valor.
    pub valor: serde_json::Value,
}

/// O que um item guarda.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Conteudo {
    /// Um servidor.
    Servidor(Servidor),
    /// Um amigo.
    Amigo(Amigo),
    /// O perfil.
    Perfil(Perfil),
    /// Uma preferência.
    Preferencia(Preferencia),
    /// Um tipo que um aparelho mais novo gravou e esta versão não conhece.
    /// Fica na lista para a junção, mas não se cria nem se regrava daqui.
    #[serde(other)]
    Desconhecido,
}

impl Conteudo {
    /// O tipo e a chave natural do item, de onde sai o id.
    fn chave_natural(&self) -> (&'static str, &str) {
        match self {
            Conteudo::Servidor(s) => ("servidor", &s.chave),
            Conteudo::Amigo(a) => ("amigo", &a.codigo),
            Conteudo::Perfil(_) => ("perfil", ""),
            Conteudo::Preferencia(p) => ("preferencia", &p.nome),
            Conteudo::Desconhecido => ("desconhecido", ""),
        }
    }
}

/// O que vai cifrado em cada item: o conteúdo e quando e onde mudou.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Registro {
    /// Quando mudou, em milissegundos Unix do relógio do aparelho.
    pub mudado_em: u64,
    /// O nome do aparelho que mudou (desempata a junção).
    pub aparelho: String,
    /// O conteúdo; `None` é a marca de apagado.
    pub conteudo: Option<Conteudo>,
}

/// O registro como vai dentro da cifra, com a versão do formato.
#[derive(Serialize, Deserialize)]
struct RegistroNoFio {
    v: u8,
    mudado_em: u64,
    aparelho: String,
    conteudo: Option<Conteudo>,
}

/// Por que um item não cifrou ou não abriu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroDaLista {
    /// Não abre: outra chave, outro id, ou bytes mexidos.
    NaoAbre,
    /// Abriu, mas o texto não é um registro.
    Formato,
    /// Cifrado, passa do teto de um item no contrato (64 KiB).
    Grande {
        /// O id do item.
        id: String,
    },
}

fn contexto(id: &str) -> Vec<u8> {
    format!("{CONTEXTO}{id}").into_bytes()
}

/// Cifra um registro para o item `id`.
pub fn cifrar(
    chave: &ChaveDasListas,
    id: &str,
    registro: &Registro,
    acaso: &mut impl Aleatorio,
) -> Result<Vec<u8>, ErroDaLista> {
    let no_fio = RegistroNoFio {
        v: VERSAO_DO_REGISTRO,
        mudado_em: registro.mudado_em,
        aparelho: registro.aparelho.clone(),
        conteudo: registro.conteudo.clone(),
    };
    let texto = serde_json::to_vec(&no_fio).map_err(|_| ErroDaLista::Formato)?;
    cifrar_bruto(chave, id, &texto, acaso)
}

/// Cifra um texto já pronto para o item `id`. Serve para quem precisa montar
/// o texto à mão (os testes de compatibilidade); o caminho normal é
/// [`cifrar`].
pub fn cifrar_bruto(
    chave: &ChaveDasListas,
    id: &str,
    texto: &[u8],
    acaso: &mut impl Aleatorio,
) -> Result<Vec<u8>, ErroDaLista> {
    let cifrado = cifra::selar(&chave.cifra, &contexto(id), texto, acaso);
    if cifrado.len() > TETO_DO_ITEM {
        return Err(ErroDaLista::Grande { id: id.to_owned() });
    }
    Ok(cifrado)
}

/// Abre o item `id`.
pub fn decifrar(chave: &ChaveDasListas, id: &str, cifrado: &[u8]) -> Result<Registro, ErroDaLista> {
    let texto =
        cifra::abrir(&chave.cifra, &contexto(id), cifrado).map_err(|_| ErroDaLista::NaoAbre)?;
    let no_fio: RegistroNoFio = serde_json::from_slice(&texto).map_err(|_| ErroDaLista::Formato)?;
    Ok(Registro {
        mudado_em: no_fio.mudado_em,
        aparelho: no_fio.aparelho,
        conteudo: no_fio.conteudo,
    })
}

/// `a` vence `b` na junção? Quem mudou por último; no empate, o nome do
/// aparelho maior; no mesmo instante e aparelho, a marca de apagado. A ordem
/// é total, então os dois lados decidem igual.
pub fn vence(a: &Registro, b: &Registro) -> bool {
    let chave = |r: &Registro| (r.mudado_em, r.aparelho.clone(), r.conteudo.is_none());
    chave(a) > chave(b)
}

/// Um item na lista local.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Entrada {
    registro: Registro,
    /// A versão que o serviço deu, se ele já tem o item.
    versao: Option<u64>,
    /// Mudou aqui e ainda não subiu.
    pendente: bool,
}

/// O que uma junção trouxe.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Juntou {
    /// Os ids que mudaram aqui por causa do serviço.
    pub mudaram: Vec<String>,
    /// Os ids que vieram e não abriram (outra chave ou bytes mexidos):
    /// ficaram de fora.
    pub ilegiveis: Vec<String>,
}

/// Um envio montado por [`Lista::para_enviar`]: o pedido e o que foi enviado
/// de cada item, para [`Lista::enviado`] saber se nada mudou no meio.
#[derive(Debug, Clone)]
pub struct Envio {
    /// O corpo de `POST /v1/listas`.
    pub pedido: PedidoGravarListas,
    enviados: BTreeMap<String, Registro>,
}

/// A lista sincronizada deste aparelho. Guarda-se em JSON (serde) entre uma
/// sessão e outra.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Lista {
    entradas: BTreeMap<String, Entrada>,
    versao: u64,
}

impl Lista {
    /// A versão da conta até onde esta lista já leu: o `desde` do próximo
    /// `GET /v1/listas`.
    pub fn versao(&self) -> u64 {
        self.versao
    }

    /// Muda (ou cria) um item neste aparelho e devolve o id dele.
    /// [`Conteudo::Desconhecido`] não se cria: devolve o id e não muda nada.
    pub fn mudar(
        &mut self,
        chave: &ChaveDasListas,
        conteudo: Conteudo,
        agora_ms: u64,
        aparelho: &str,
    ) -> String {
        let id = chave.id_do_item(&conteudo);
        if conteudo != Conteudo::Desconhecido {
            self.gravar_local(&id, Some(conteudo), agora_ms, aparelho);
        }
        id
    }

    /// Apaga um item neste aparelho (deixa a marca). `false` se não havia o
    /// item ou ele já estava apagado.
    pub fn apagar(&mut self, id: &str, agora_ms: u64, aparelho: &str) -> bool {
        let existe = self
            .entradas
            .get(id)
            .is_some_and(|e| e.registro.conteudo.is_some());
        if existe {
            self.gravar_local(id, None, agora_ms, aparelho);
        }
        existe
    }

    fn gravar_local(
        &mut self,
        id: &str,
        conteudo: Option<Conteudo>,
        agora_ms: u64,
        aparelho: &str,
    ) {
        let anterior = self.entradas.get(id);
        let mudado_em = anterior
            .map(|e| agora_ms.max(e.registro.mudado_em.saturating_add(1)))
            .unwrap_or(agora_ms);
        let versao = anterior.and_then(|e| e.versao);
        self.entradas.insert(
            id.to_owned(),
            Entrada {
                registro: Registro {
                    mudado_em,
                    aparelho: aparelho.to_owned(),
                    conteudo,
                },
                versao,
                pendente: true,
            },
        );
    }

    /// O conteúdo de um item, se ele existe e não está apagado.
    pub fn conteudo(&self, id: &str) -> Option<&Conteudo> {
        self.entradas
            .get(id)
            .and_then(|e| e.registro.conteudo.as_ref())
    }

    /// O registro de um item, apagado ou não.
    pub fn registro(&self, id: &str) -> Option<&Registro> {
        self.entradas.get(id).map(|e| &e.registro)
    }

    /// Os itens que não estão apagados, em ordem de id.
    pub fn itens(&self) -> impl Iterator<Item = (&str, &Conteudo)> {
        self.entradas
            .iter()
            .filter_map(|(id, e)| e.registro.conteudo.as_ref().map(|c| (id.as_str(), c)))
    }

    /// Junta o que veio de `GET /v1/listas?desde=…`.
    pub fn juntar(&mut self, chave: &ChaveDasListas, resposta: &RespostaListas) -> Juntou {
        let mut juntou = Juntou::default();
        for item in &resposta.itens {
            let remoto = match decifrar(chave, &item.id, item.cifrado.bytes()) {
                Ok(remoto) => remoto,
                Err(_) => {
                    juntou.ilegiveis.push(item.id.clone());
                    continue;
                }
            };
            match self.entradas.get_mut(&item.id) {
                None => {
                    self.entradas.insert(
                        item.id.clone(),
                        Entrada {
                            registro: remoto,
                            versao: Some(item.versao),
                            pendente: false,
                        },
                    );
                    juntou.mudaram.push(item.id.clone());
                }
                Some(local) => {
                    local.versao = Some(local.versao.map_or(item.versao, |v| v.max(item.versao)));
                    if vence(&remoto, &local.registro) {
                        local.registro = remoto;
                        local.pendente = false;
                        juntou.mudaram.push(item.id.clone());
                    } else if remoto == local.registro {
                        // O serviço já tem exatamente isto.
                        local.pendente = false;
                    } else {
                        // O daqui é mais novo: tem de subir por cima.
                        local.pendente = true;
                    }
                }
            }
        }
        self.versao = self.versao.max(resposta.versao);
        juntou
    }

    /// Monta o `POST /v1/listas` com o que mudou aqui e ainda não subiu.
    pub fn para_enviar(
        &self,
        chave: &ChaveDasListas,
        acaso: &mut impl Aleatorio,
    ) -> Result<Envio, ErroDaLista> {
        let mut itens = Vec::new();
        let mut enviados = BTreeMap::new();
        for (id, entrada) in &self.entradas {
            if !entrada.pendente || entrada.registro.conteudo == Some(Conteudo::Desconhecido) {
                continue;
            }
            let cifrado = cifrar(chave, id, &entrada.registro, acaso)?;
            let cifrado =
                Cifrado::try_from(cifrado).map_err(|_| ErroDaLista::Grande { id: id.clone() })?;
            itens.push(ItemParaGravar {
                id: id.clone(),
                apagado: entrada.registro.conteudo.is_none(),
                cifrado,
            });
            enviados.insert(id.clone(), entrada.registro.clone());
        }
        Ok(Envio {
            pedido: PedidoGravarListas { itens },
            enviados,
        })
    }

    /// O serviço gravou o envio: anota as versões e tira a pendência dos
    /// itens que não mudaram de novo enquanto o envio ia.
    ///
    /// A versão da lista ([`Lista::versao`]) não avança aqui: outros aparelhos
    /// podem ter gravado no meio, e quem os traz é a próxima junção.
    pub fn enviado(&mut self, envio: &Envio, resposta: &RespostaGravarListas) {
        for item in &resposta.itens {
            let (Some(entrada), Some(enviado)) = (
                self.entradas.get_mut(&item.id),
                envio.enviados.get(&item.id),
            ) else {
                continue;
            };
            entrada.versao = Some(entrada.versao.map_or(item.versao, |v| v.max(item.versao)));
            if entrada.registro == *enviado {
                entrada.pendente = false;
            }
        }
    }
}
