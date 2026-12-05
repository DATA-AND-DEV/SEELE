//! **A lista de quem tem a chave** (ADR 0076, seção «A lista de quem tem a
//! chave»; protocolo 17).
//!
//! Cada vez que um app sela a chave de uma época para alguém, ele assina com
//! a identidade Ed25519 dele um [`RegistroDaChave`]: para quem selou (a
//! identidade e o material de chave que conferiu), com que nome via essa
//! pessoa, quando, e o resumo do envelope que mandou. O servidor guarda o
//! registro ao lado do envelope e entrega a lista a todos os membros
//! ([`EntradaDaLista`]); ele não consegue mudar uma vírgula sem quebrar a
//! assinatura, nem trocar o envelope sem quebrar o resumo.
//!
//! Quem lê a lista confere ([`conferir_lista`]) a assinatura de cada
//! registro, o material, e se quem selou **já tinha a chave** quando selou: a
//! cadeia começa em quem criou a primeira época e em você. O que sobra
//! — alguém que ninguém da cadeia selou, ou que chegou sem registro — é o que
//! a interface pede para conferir.
//!
//! Puro, sem E/S, sem relógio e sem acaso: o mesmo código no servidor (que
//! confere antes de guardar), no app, no `.wasm` da página e nos testes.

use std::collections::{BTreeMap, BTreeSet};

use sha2::{Digest as _, Sha256};

use crate::cego::{conferir_material, Grupo, BYTES_DO_MATERIAL};
use crate::ids::PersonId;

/// O tamanho do resumo SHA-256 de um envelope.
pub const BYTES_DO_RESUMO: usize = 32;

/// O tamanho de uma assinatura Ed25519.
pub const BYTES_DA_ASSINATURA: usize = 64;

/// O tamanho de uma identidade Ed25519.
pub const BYTES_DA_IDENTIDADE: usize = 32;

/// O maior nome num registro, em bytes UTF-8.
pub const MAX_NOME_NO_REGISTRO: usize = crate::control::MAX_CLIENT_NAME_LEN;

/// Quantos registros (ou entradas da lista) vão numa mensagem do fio, no
/// máximo. Um registro tem no máximo uns 380 bytes no fio: 32 deles cabem
/// folgados num quadro de [`crate::control::MAX_FRAME_LEN`].
pub const MAX_REGISTROS_POR_MENSAGEM: usize = 32;

const ROTULO_DO_REGISTRO: &[u8] = b"SEELE-CEGO-v1 registro\0";
const ROTULO_DO_CODIGO: &[u8] = b"SEELE-CEGO-v1 codigo da lista\0";

/// **Quem selou a chave de uma época para quem**, assinado por quem selou.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RegistroDaChave {
    /// A época da chave selada.
    pub epoca: u32,
    /// Para quem.
    pub para: PersonId,
    /// A identidade Ed25519 de quem recebeu ([`BYTES_DA_IDENTIDADE`]).
    pub identidade_para: Vec<u8>,
    /// O material de chave de quem recebeu, o que quem selou conferiu
    /// ([`BYTES_DO_MATERIAL`]): quem lê confere de novo que a chave para a qual
    /// se selou é mesmo daquela identidade.
    pub material_para: Vec<u8>,
    /// O nome com que quem selou via essa pessoa (até
    /// [`MAX_NOME_NO_REGISTRO`] bytes).
    pub nome_para: String,
    /// Quem selou.
    pub por: PersonId,
    /// A identidade Ed25519 de quem selou: é ela que assina.
    pub identidade_por: Vec<u8>,
    /// Quando, em segundos desde 1970, pelo relógio de quem selou.
    pub quando: u64,
    /// O SHA-256 do envelope selado ([`resumo_do_selado`]).
    pub resumo: Vec<u8>,
    /// A assinatura Ed25519 de [`o_que_o_registro_assina`].
    pub assinatura: Vec<u8>,
}

/// Uma linha da lista que o servidor entrega: um envelope guardado, e o
/// registro de quem o selou, se veio (um app 2.0.0 sela sem registrar).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct EntradaDaLista {
    /// A época.
    pub epoca: u32,
    /// Quem tem o envelope.
    pub para: PersonId,
    /// O registro assinado, se houver.
    pub registro: Option<RegistroDaChave>,
}

/// **Junta uma linha que chegou à lista que se tem.** Uma linha sem registro
/// não apaga um registro já visto: o servidor nunca tira um registro (nem um
/// envelope), e a linha do envelope novo pode chegar depois da do registro
/// (vêm por caminhos diferentes). A lista inteira (`de_novo`) começa do zero
/// e não passa por aqui.
pub fn juntar(lista: &mut BTreeMap<(u32, PersonId), EntradaDaLista>, entrada: EntradaDaLista) {
    let chave = (entrada.epoca, entrada.para);
    if entrada.registro.is_none() && lista.get(&chave).is_some_and(|e| e.registro.is_some()) {
        return;
    }
    lista.insert(chave, entrada);
}

/// O resumo de um envelope selado, que o registro assina.
#[must_use]
pub fn resumo_do_selado(selado: &[u8]) -> [u8; BYTES_DO_RESUMO] {
    Sha256::digest(selado).into()
}

fn com_tamanho(texto: &mut Vec<u8>, campo: &[u8]) {
    let tamanho = u16::try_from(campo.len()).unwrap_or(u16::MAX);
    texto.extend_from_slice(&tamanho.to_be_bytes());
    texto.extend_from_slice(campo.get(..usize::from(tamanho)).unwrap_or(campo));
}

/// O que a identidade de quem selou assina:
///
/// ```text
/// "SEELE-CEGO-v1 registro\0" ‖ grupo (16) ‖ época u32 BE ‖ para u64 BE
///   ‖ identidade_para (u16 BE + bytes) ‖ material_para (u16 BE + bytes)
///   ‖ nome_para (u16 BE + UTF-8) ‖ por u64 BE ‖ identidade_por (u16 BE + bytes)
///   ‖ quando u64 BE ‖ resumo (u16 BE + bytes)
/// ```
///
/// Cada campo de tamanho variável leva o tamanho na frente: dois registros
/// diferentes nunca assinam os mesmos bytes.
#[must_use]
pub fn o_que_o_registro_assina(grupo: &Grupo, registro: &RegistroDaChave) -> Vec<u8> {
    let mut texto = Vec::with_capacity(ROTULO_DO_REGISTRO.len() + 300);
    texto.extend_from_slice(ROTULO_DO_REGISTRO);
    texto.extend_from_slice(&grupo.0);
    texto.extend_from_slice(&registro.epoca.to_be_bytes());
    texto.extend_from_slice(&registro.para.0.to_be_bytes());
    com_tamanho(&mut texto, &registro.identidade_para);
    com_tamanho(&mut texto, &registro.material_para);
    com_tamanho(&mut texto, registro.nome_para.as_bytes());
    texto.extend_from_slice(&registro.por.0.to_be_bytes());
    com_tamanho(&mut texto, &registro.identidade_por);
    texto.extend_from_slice(&registro.quando.to_be_bytes());
    com_tamanho(&mut texto, &registro.resumo);
    texto
}

/// Por que um registro não confere.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub enum NaoConfere {
    /// A assinatura não é de quem diz que selou: o registro foi mudado, ou
    /// não foi essa pessoa que o escreveu.
    Assinatura,
    /// O material de chave não é da identidade de quem recebeu: a chave para
    /// a qual se selou não é dela.
    Material,
    /// O registro fala de outra época ou de outra pessoa que a linha da
    /// lista em que veio.
    ForaDoLugar,
    /// O envelope que você recebeu não é o que o registro diz.
    EnvelopeTrocado,
    /// A mesma pessoa aparece com duas identidades diferentes.
    IdentidadeTrocada,
}

/// Confere um registro sozinho: a forma, a assinatura de quem selou e o
/// material de quem recebeu. Não diz se quem selou tinha a chave
/// ([`conferir_lista`] diz).
///
/// # Errors
///
/// [`NaoConfere::Assinatura`] ou [`NaoConfere::Material`].
pub fn conferir_registro(grupo: &Grupo, registro: &RegistroDaChave) -> Result<(), NaoConfere> {
    use ed25519_dalek::{Signature, VerifyingKey};
    let identidade: [u8; BYTES_DA_IDENTIDADE] = registro
        .identidade_por
        .as_slice()
        .try_into()
        .map_err(|_| NaoConfere::Assinatura)?;
    let assinatura: [u8; BYTES_DA_ASSINATURA] = registro
        .assinatura
        .as_slice()
        .try_into()
        .map_err(|_| NaoConfere::Assinatura)?;
    if registro.resumo.len() != BYTES_DO_RESUMO {
        return Err(NaoConfere::Assinatura);
    }
    VerifyingKey::from_bytes(&identidade)
        .and_then(|chave| {
            chave.verify_strict(
                &o_que_o_registro_assina(grupo, registro),
                &Signature::from_bytes(&assinatura),
            )
        })
        .map_err(|_| NaoConfere::Assinatura)?;
    conferir_material(&registro.identidade_para, &registro.material_para)
        .map_err(|_| NaoConfere::Material)?;
    Ok(())
}

/// O teto de forma de um registro, no fio.
pub(crate) fn conferir_forma(
    registro: &RegistroDaChave,
) -> Result<(), crate::control::ControlError> {
    use crate::control::ControlError;
    let campo = |field| Err(ControlError::FieldOutOfRange { field });
    if registro.identidade_para.len() != BYTES_DA_IDENTIDADE {
        return campo("identidade_para");
    }
    if registro.material_para.len() != BYTES_DO_MATERIAL {
        return campo("material_para");
    }
    if registro.identidade_por.len() != BYTES_DA_IDENTIDADE {
        return campo("identidade_por");
    }
    if registro.resumo.len() != BYTES_DO_RESUMO {
        return campo("resumo");
    }
    if registro.assinatura.len() != BYTES_DA_ASSINATURA {
        return campo("assinatura");
    }
    if registro.nome_para.len() > MAX_NOME_NO_REGISTRO {
        return Err(ControlError::FieldTooLong {
            field: "nome_para",
            len: registro.nome_para.len(),
            limit: MAX_NOME_NO_REGISTRO,
        });
    }
    Ok(())
}

fn conferir_quantos(field: &'static str, len: usize) -> Result<(), crate::control::ControlError> {
    if len > MAX_REGISTROS_POR_MENSAGEM {
        return Err(crate::control::ControlError::FieldTooLong {
            field,
            len,
            limit: MAX_REGISTROS_POR_MENSAGEM,
        });
    }
    Ok(())
}

/// O teto de forma de um `CegoRegistrar`.
pub(crate) fn conferir_registros(
    registros: &[RegistroDaChave],
) -> Result<(), crate::control::ControlError> {
    conferir_quantos("registros", registros.len())?;
    registros.iter().try_for_each(conferir_forma)
}

/// O teto de forma de um `CegoLista`.
pub(crate) fn conferir_entradas(
    entradas: &[EntradaDaLista],
) -> Result<(), crate::control::ControlError> {
    conferir_quantos("entradas", entradas.len())?;
    entradas
        .iter()
        .filter_map(|entrada| entrada.registro.as_ref())
        .try_for_each(conferir_forma)
}

// ---------------------------------------------------------------------------
// A lista conferida
// ---------------------------------------------------------------------------

/// Em que pé está uma linha da lista, do melhor ao pior.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub enum Situacao {
    /// A assinatura confere, e quem selou já tinha a chave.
    Conferida,
    /// Chegou sem registro: quem selou usava um app que ainda não registra
    /// (a 2.0.0). Não dá para dizer quem adicionou.
    SemRegistro,
    /// A assinatura confere, mas quem selou não está na cadeia: ninguém que
    /// já tinha a chave a entregou a essa pessoa (ela entrou com a chave do
    /// convite, ou alguém de fora se pôs na lista). Confira se conhece.
    SemOrigem,
    /// Não confere: o servidor mudou alguma coisa.
    NaoConfere(NaoConfere),
}

impl Situacao {
    /// Se pede um aviso vermelho.
    #[must_use]
    pub const fn alarme(self) -> bool {
        matches!(self, Self::NaoConfere(_))
    }

    /// Se pede que alguém confira (amarelo).
    #[must_use]
    pub const fn confira(self) -> bool {
        matches!(self, Self::SemRegistro | Self::SemOrigem)
    }
}

/// Uma linha conferida: uma época de uma pessoa.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LinhaConferida {
    /// A época.
    pub epoca: u32,
    /// Quem selou, se houve registro.
    pub por: Option<PersonId>,
    /// Quando, se houve registro.
    pub quando: Option<u64>,
    /// A situação.
    pub situacao: Situacao,
}

/// Uma pessoa na lista, com o que a interface mostra.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PessoaNaLista {
    /// A pessoa.
    pub pessoa: PersonId,
    /// O nome com que foi registrada (o do registro mais novo); vazio sem
    /// registro: a interface usa o nome que conhece.
    pub nome: String,
    /// Se tem a chave da época atual.
    pub tem_a_atual: bool,
    /// Quem a adicionou: quem selou a primeira chave dela.
    pub adicionada_por: Option<PersonId>,
    /// O nome de quem a adicionou, como esse alguém se registrou.
    pub nome_de_quem_adicionou: Option<String>,
    /// Quando foi adicionada.
    pub quando: Option<u64>,
    /// Ela mesma criou a primeira chave do grupo.
    pub criou_a_chave: bool,
    /// A impressão curta da identidade, para comparar de viva voz.
    pub impressao: Option<String>,
    /// A pior situação entre as linhas dela.
    pub situacao: Situacao,
    /// As linhas, da época mais antiga à mais nova.
    pub linhas: Vec<LinhaConferida>,
}

/// Uma entrega que este app fez e que a lista não mostra como foi feita.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct EntregaSumida {
    /// A época.
    pub epoca: u32,
    /// Para quem.
    pub para: PersonId,
}

/// A lista inteira, conferida.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ListaConferida {
    /// Uma por pessoa: quem tem a chave atual primeiro, depois pelo nome.
    pub pessoas: Vec<PessoaNaLista>,
    /// Entregas deste app que o servidor não mostra.
    pub sumidas: Vec<EntregaSumida>,
    /// Mais de uma pessoa diz ter criado a primeira chave.
    pub duas_origens: bool,
    /// O código da lista: o mesmo para quem recebeu a mesma lista. Dá para
    /// comparar de viva voz.
    pub codigo: String,
    /// Quantas pessoas pedem aviso vermelho.
    pub alarmes: usize,
    /// Quantas pessoas pedem que alguém confira.
    pub para_conferir: usize,
}

/// O que este app sabe para conferir a lista.
#[derive(Debug, Clone, Copy)]
pub struct Contexto<'a> {
    /// O grupo.
    pub grupo: Grupo,
    /// A época atual do servidor.
    pub epoca_atual: u32,
    /// Quem é este app, e a identidade dele.
    pub eu: Option<(PersonId, &'a [u8])>,
    /// O resumo dos envelopes que este app recebeu, por época.
    pub meus_envelopes: &'a BTreeMap<u32, [u8; BYTES_DO_RESUMO]>,
    /// As entregas que este app registrou e que o servidor já respondeu:
    /// (época, para, resumo).
    pub minhas_entregas: &'a [(u32, PersonId, [u8; BYTES_DO_RESUMO])],
    /// **Este app criou a primeira época** (respondeu ao `CegoGire` da época
    /// 1): o auto-registro dele na época 1 é a origem, e o de outra pessoa na
    /// época 1 é de quem entrou por um convite com a chave (ela sela para si
    /// e se registra, e quem selou o convite não estava ligado), que pede
    /// conferência e não é uma segunda origem. Ver [`conferir_lista`].
    pub criei_a_primeira: bool,
    /// **A chave da época 1 deste app veio do envelope de um convite**: o
    /// auto-registro dele na época 1 (de um app que ainda se registrava ao
    /// abrir o convite) não é origem.
    pub primeira_do_convite: bool,
}

/// A impressão curta de uma identidade: os 8 primeiros bytes do SHA-256, em
/// quatro grupos.
#[must_use]
pub fn impressao_curta(identidade: &[u8]) -> String {
    let resumo: [u8; 32] = Sha256::digest(identidade).into();
    grupos_hex(resumo.get(..8).unwrap_or_default())
}

fn grupos_hex(bytes: &[u8]) -> String {
    bytes
        .chunks(2)
        .map(|par| par.iter().map(|b| format!("{b:02X}")).collect::<String>())
        .collect::<Vec<_>>()
        .join(" ")
}

/// O código da lista: o SHA-256 das linhas em ordem (época, pessoa), com o
/// conteúdo assinado e a assinatura de cada registro (ou nada). Quem recebeu a mesma lista vê o
/// mesmo código.
#[must_use]
pub fn codigo_da_lista(grupo: &Grupo, entradas: &[EntradaDaLista]) -> String {
    let mut ordem: Vec<&EntradaDaLista> = entradas.iter().collect();
    ordem.sort_by_key(|e| (e.epoca, e.para));
    let mut resumo = Sha256::new();
    resumo.update(ROTULO_DO_CODIGO);
    resumo.update(grupo.0);
    for entrada in ordem {
        resumo.update(entrada.epoca.to_be_bytes());
        resumo.update(entrada.para.0.to_be_bytes());
        match &entrada.registro {
            Some(registro) => {
                // O conteúdo inteiro, e não só a assinatura: um servidor que
                // muda um campo (e quebra a assinatura) muda o código também.
                let assinado = o_que_o_registro_assina(grupo, registro);
                resumo.update([1]);
                resumo.update(
                    u32::try_from(assinado.len())
                        .unwrap_or(u32::MAX)
                        .to_be_bytes(),
                );
                resumo.update(&assinado);
                resumo.update(&registro.assinatura);
            }
            None => resumo.update([0]),
        }
    }
    let feito: [u8; 32] = resumo.finalize().into();
    grupos_hex(feito.get(..8).unwrap_or_default())
}

/// **Confere a lista** que o servidor entregou.
#[must_use]
pub fn conferir_lista(contexto: &Contexto<'_>, entradas: &[EntradaDaLista]) -> ListaConferida {
    // Uma linha por (época, pessoa): a última que chegou vale.
    let mut linhas: BTreeMap<(u32, PersonId), &EntradaDaLista> = BTreeMap::new();
    for entrada in entradas {
        linhas.insert((entrada.epoca, entrada.para), entrada);
    }

    // 1. Cada registro sozinho.
    let mut situacoes: BTreeMap<(u32, PersonId), Situacao> = BTreeMap::new();
    let mut identidades: BTreeMap<PersonId, Vec<u8>> = BTreeMap::new();
    let mut trocadas: BTreeSet<PersonId> = BTreeSet::new();
    for (&(epoca, para), entrada) in &linhas {
        let situacao = match &entrada.registro {
            None => Situacao::SemRegistro,
            Some(registro) => {
                if registro.epoca != epoca || registro.para != para {
                    Situacao::NaoConfere(NaoConfere::ForaDoLugar)
                } else if let Err(motivo) = conferir_registro(&contexto.grupo, registro) {
                    Situacao::NaoConfere(motivo)
                } else {
                    let anterior = identidades
                        .entry(para)
                        .or_insert_with(|| registro.identidade_para.clone());
                    if *anterior != registro.identidade_para {
                        trocadas.insert(para);
                    }
                    // Ainda falta a cadeia: por enquanto, «sem origem».
                    Situacao::SemOrigem
                }
            }
        };
        situacoes.insert((epoca, para), situacao);
    }
    // A minha identidade, e o meu envelope.
    if let Some((eu, minha)) = contexto.eu {
        if identidades.get(&eu).is_some_and(|vista| vista != minha) {
            trocadas.insert(eu);
        }
        for (&(epoca, para), entrada) in &linhas {
            if para != eu {
                continue;
            }
            let (Some(registro), Some(meu)) =
                (&entrada.registro, contexto.meus_envelopes.get(&epoca))
            else {
                continue;
            };
            if registro.resumo != meu.as_slice() {
                situacoes.insert(
                    (epoca, para),
                    Situacao::NaoConfere(NaoConfere::EnvelopeTrocado),
                );
            }
        }
    }
    for pessoa in &trocadas {
        for ((_, para), situacao) in &mut situacoes {
            if para == pessoa && !situacao.alarme() {
                *situacao = Situacao::NaoConfere(NaoConfere::IdentidadeTrocada);
            }
        }
    }

    // 2. A cadeia: quem selou já tinha a chave.
    let validos: Vec<(u32, PersonId, &RegistroDaChave)> = linhas
        .iter()
        .filter(|(chave, _)| situacoes.get(chave) == Some(&Situacao::SemOrigem))
        .filter_map(|(&(epoca, para), entrada)| entrada.registro.as_ref().map(|r| (epoca, para, r)))
        .collect();
    // **As origens**: os auto-registros da época 1 («criei a chave»). Quem
    // entra por um convite com a chave numa época 1 também sela para si
    // (relato do dono, 05/12: todo servidor novo da VPS está na época 1), e
    // até a 2.0.6 se registrava assim: duas origens, e o alarme acendia na
    // cara de quem acabou de entrar. Este app sabe duas coisas de si (o
    // [`Contexto`]): se criou a época 1, os outros auto-registros dela são
    // de convidados; se a época 1 dele veio do convite, o auto-registro dele
    // não é origem. **Quem não sabe nada disso** (um terceiro membro) segue
    // vendo duas origens: o servidor não consegue fazer um convidado passar
    // por quem criou a chave, nem o contrário, para ninguém além de quem sabe.
    let e_eu = |para: PersonId, identidade: &[u8]| {
        contexto
            .eu
            .is_some_and(|(eu, minha)| eu == para && minha == identidade)
    };
    let origens: Vec<(u32, PersonId, Vec<u8>)> = validos
        .iter()
        .filter(|(epoca, para, r)| {
            *epoca == 1 && r.por == *para && r.identidade_por == r.identidade_para
        })
        .filter(|(_, para, r)| {
            let minha = e_eu(*para, &r.identidade_para);
            !(minha && contexto.primeira_do_convite) && (minha || !contexto.criei_a_primeira)
        })
        .map(|(epoca, para, r)| (*epoca, *para, r.identidade_para.clone()))
        .collect();
    let duas_origens = origens.len() > 1;
    // Quem tem a chave de cada época, pela cadeia: (época, pessoa, identidade).
    let mut na_cadeia: BTreeSet<(u32, PersonId, Vec<u8>)> = BTreeSet::new();
    let minha = contexto.eu.map(|(eu, id)| (eu, id.to_vec()));
    loop {
        let mut cresceu = false;
        for &(epoca, para, registro) in &validos {
            let chave = (epoca, para, registro.identidade_para.clone());
            if na_cadeia.contains(&chave) {
                continue;
            }
            let por = (registro.por, registro.identidade_por.clone());
            let fui_eu = minha.as_ref() == Some(&por);
            let e_a_origem = !duas_origens && origens.contains(&chave);
            let selou_quem_tinha = if registro.por == para {
                // Quem girou: tinha a época anterior.
                epoca > 1 && na_cadeia.contains(&(epoca - 1, por.0, por.1.clone()))
            } else {
                na_cadeia.contains(&(epoca, por.0, por.1.clone()))
            };
            if fui_eu || e_a_origem || selou_quem_tinha {
                na_cadeia.insert(chave);
                situacoes.insert((epoca, para), Situacao::Conferida);
                cresceu = true;
            }
        }
        if !cresceu {
            break;
        }
    }

    // 3. As entregas deste app que sumiram.
    let sumidas = contexto
        .minhas_entregas
        .iter()
        .filter(|(epoca, para, resumo)| {
            !linhas.get(&(*epoca, *para)).is_some_and(|entrada| {
                entrada
                    .registro
                    .as_ref()
                    .is_some_and(|r| r.resumo == resumo.as_slice())
            })
        })
        .map(|&(epoca, para, _)| EntregaSumida { epoca, para })
        .collect::<Vec<_>>();

    // 4. Por pessoa.
    let mut por_pessoa: BTreeMap<PersonId, Vec<(u32, &EntradaDaLista)>> = BTreeMap::new();
    for (&(epoca, para), entrada) in &linhas {
        por_pessoa.entry(para).or_default().push((epoca, entrada));
    }
    let nome_registrado = |pessoa: PersonId| -> Option<String> {
        linhas
            .iter()
            .rev()
            .filter(|((_, para), _)| *para == pessoa)
            .find_map(|(_, entrada)| entrada.registro.as_ref().map(|r| r.nome_para.clone()))
    };
    let mut pessoas: Vec<PessoaNaLista> = por_pessoa
        .into_iter()
        .map(|(pessoa, minhas)| {
            let linhas_dela: Vec<LinhaConferida> = minhas
                .iter()
                .map(|(epoca, entrada)| LinhaConferida {
                    epoca: *epoca,
                    por: entrada.registro.as_ref().map(|r| r.por),
                    quando: entrada.registro.as_ref().map(|r| r.quando),
                    situacao: situacoes
                        .get(&(*epoca, pessoa))
                        .copied()
                        .unwrap_or(Situacao::SemRegistro),
                })
                .collect();
            let primeira = minhas.first().and_then(|(_, e)| e.registro.as_ref());
            let criou_a_chave = minhas.first().is_some_and(|(epoca, e)| {
                e.registro
                    .as_ref()
                    .is_some_and(|r| origens.contains(&(*epoca, pessoa, r.identidade_para.clone())))
            });
            let adicionada_por = primeira.map(|r| r.por).filter(|por| *por != pessoa);
            PessoaNaLista {
                pessoa,
                nome: nome_registrado(pessoa).unwrap_or_default(),
                tem_a_atual: contexto.epoca_atual > 0
                    && minhas.iter().any(|(e, _)| *e == contexto.epoca_atual),
                adicionada_por,
                nome_de_quem_adicionou: adicionada_por.and_then(nome_registrado),
                quando: primeira.map(|r| r.quando),
                criou_a_chave,
                impressao: identidades.get(&pessoa).map(|id| impressao_curta(id)),
                situacao: linhas_dela
                    .iter()
                    .map(|l| l.situacao)
                    .max()
                    .unwrap_or(Situacao::SemRegistro),
                linhas: linhas_dela,
            }
        })
        .collect();
    pessoas.sort_by(|a, b| {
        b.tem_a_atual
            .cmp(&a.tem_a_atual)
            .then_with(|| a.nome.to_lowercase().cmp(&b.nome.to_lowercase()))
            .then_with(|| a.pessoa.cmp(&b.pessoa))
    });
    let alarmes = pessoas.iter().filter(|p| p.situacao.alarme()).count();
    let para_conferir = pessoas.iter().filter(|p| p.situacao.confira()).count();
    ListaConferida {
        codigo: codigo_da_lista(&contexto.grupo, entradas),
        pessoas,
        sumidas,
        duas_origens,
        alarmes,
        para_conferir,
    }
}

#[cfg(test)]
mod testes {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

    use super::*;
    use crate::cego::{material, o_que_se_assina, ChaveDeEnvelope};
    use ed25519_dalek::{Signer as _, SigningKey};

    const GRUPO: Grupo = Grupo([7; 16]);

    /// Uma pessoa de teste: a identidade e o material derivado dela.
    struct Gente {
        id: PersonId,
        chave: SigningKey,
        nome: &'static str,
    }

    impl Gente {
        fn nova(id: u64, semente: u8, nome: &'static str) -> Self {
            Self {
                id: PersonId(id),
                chave: SigningKey::from_bytes(&[semente; 32]),
                nome,
            }
        }

        fn identidade(&self) -> Vec<u8> {
            self.chave.verifying_key().as_bytes().to_vec()
        }

        fn material(&self) -> Vec<u8> {
            let publica = ChaveDeEnvelope::da_semente(&self.chave.to_bytes()).publica();
            let assinatura = self.chave.sign(&o_que_se_assina(&publica)).to_bytes();
            material(&publica, &assinatura)
        }

        /// `self` sela a época para `para` e registra.
        fn sela(&self, para: &Gente, epoca: u32, selado: &[u8]) -> EntradaDaLista {
            let mut registro = RegistroDaChave {
                epoca,
                para: para.id,
                identidade_para: para.identidade(),
                material_para: para.material(),
                nome_para: para.nome.to_owned(),
                por: self.id,
                identidade_por: self.identidade(),
                quando: 1_796_000_000 + u64::from(epoca),
                resumo: resumo_do_selado(selado).to_vec(),
                assinatura: Vec::new(),
            };
            registro.assinatura = self
                .chave
                .sign(&o_que_o_registro_assina(&GRUPO, &registro))
                .to_bytes()
                .to_vec();
            EntradaDaLista {
                epoca,
                para: para.id,
                registro: Some(registro),
            }
        }
    }

    fn contexto<'a>(
        eu: &'a Gente,
        id: &'a [u8],
        envelopes: &'a BTreeMap<u32, [u8; 32]>,
        entregas: &'a [(u32, PersonId, [u8; 32])],
    ) -> Contexto<'a> {
        Contexto {
            grupo: GRUPO,
            epoca_atual: 1,
            eu: Some((eu.id, id)),
            meus_envelopes: envelopes,
            minhas_entregas: entregas,
            criei_a_primeira: false,
            primeira_do_convite: false,
        }
    }

    fn tres() -> (Gente, Gente, Gente) {
        (
            Gente::nova(1, 1, "Ana"),
            Gente::nova(2, 2, "Bia"),
            Gente::nova(3, 3, "Caio"),
        )
    }

    fn situacao(lista: &ListaConferida, pessoa: &Gente) -> Situacao {
        lista
            .pessoas
            .iter()
            .find(|p| p.pessoa == pessoa.id)
            .unwrap()
            .situacao
    }

    #[test]
    fn a_cadeia_vai_de_quem_criou_a_quem_ela_adicionou() {
        let (ana, bia, caio) = tres();
        let entradas = vec![
            ana.sela(&ana, 1, b"a1"),
            ana.sela(&bia, 1, b"b1"),
            bia.sela(&caio, 1, b"c1"),
        ];
        let id = caio.identidade();
        let envelopes = BTreeMap::from([(1, resumo_do_selado(b"c1"))]);
        let lista = conferir_lista(&contexto(&caio, &id, &envelopes, &[]), &entradas);
        assert_eq!(lista.alarmes, 0);
        assert_eq!(lista.para_conferir, 0);
        assert!(lista
            .pessoas
            .iter()
            .all(|p| p.situacao == Situacao::Conferida));
        let ana_na_lista = lista.pessoas.iter().find(|p| p.pessoa == ana.id).unwrap();
        assert!(ana_na_lista.criou_a_chave);
        let caio_na_lista = lista.pessoas.iter().find(|p| p.pessoa == caio.id).unwrap();
        assert_eq!(caio_na_lista.adicionada_por, Some(bia.id));
        assert_eq!(caio_na_lista.nome_de_quem_adicionou.as_deref(), Some("Bia"));
        assert_eq!(caio_na_lista.nome, "Caio");
    }

    #[test]
    fn o_giro_continua_a_cadeia() {
        let (ana, bia, _) = tres();
        let entradas = vec![
            ana.sela(&ana, 1, b"a1"),
            ana.sela(&bia, 1, b"b1"),
            bia.sela(&bia, 2, b"b2"),
            bia.sela(&ana, 2, b"a2"),
        ];
        let id = ana.identidade();
        let vazio = BTreeMap::new();
        let mut ctx = contexto(&ana, &id, &vazio, &[]);
        ctx.epoca_atual = 2;
        let lista = conferir_lista(&ctx, &entradas);
        assert_eq!(lista.alarmes + lista.para_conferir, 0, "{lista:#?}");
        assert!(lista.pessoas.iter().all(|p| p.tem_a_atual));
    }

    #[test]
    fn alguem_que_se_pos_sozinho_na_lista_pede_conferencia() {
        let (ana, bia, _) = tres();
        let intrusa = Gente::nova(9, 9, "Bia ");
        let entradas = vec![
            ana.sela(&ana, 1, b"a1"),
            ana.sela(&bia, 1, b"b1"),
            intrusa.sela(&intrusa, 1, b"x1"),
        ];
        let id = bia.identidade();
        let vazio = BTreeMap::new();
        let lista = conferir_lista(&contexto(&bia, &id, &vazio, &[]), &entradas);
        // Duas «origens» na época 1: nenhuma vale, e a lista avisa.
        assert!(lista.duas_origens);
        assert!(situacao(&lista, &intrusa).confira());
    }

    #[test]
    fn quem_selou_sem_ter_a_chave_fica_sem_origem() {
        let (ana, bia, caio) = tres();
        let entradas = vec![ana.sela(&ana, 1, b"a1"), caio.sela(&bia, 1, b"b1")];
        let id = ana.identidade();
        let vazio = BTreeMap::new();
        let lista = conferir_lista(&contexto(&ana, &id, &vazio, &[]), &entradas);
        assert_eq!(situacao(&lista, &bia), Situacao::SemOrigem);
        assert_eq!(lista.para_conferir, 1);
    }

    #[test]
    fn um_registro_mudado_pelo_servidor_nao_confere() {
        let (ana, bia, caio) = tres();
        let mut entradas = vec![ana.sela(&ana, 1, b"a1"), ana.sela(&bia, 1, b"b1")];
        entradas[1].registro.as_mut().unwrap().nome_para = "Caio".into();
        let id = caio.identidade();
        let vazio = BTreeMap::new();
        let lista = conferir_lista(&contexto(&caio, &id, &vazio, &[]), &entradas);
        assert_eq!(
            situacao(&lista, &bia),
            Situacao::NaoConfere(NaoConfere::Assinatura)
        );
        assert_eq!(lista.alarmes, 1);
    }

    #[test]
    fn um_material_de_outra_pessoa_nao_confere() {
        let (ana, bia, caio) = tres();
        let mut entrada = ana.sela(&bia, 1, b"b1");
        let registro = entrada.registro.as_mut().unwrap();
        registro.material_para = caio.material();
        registro.assinatura = ana
            .chave
            .sign(&o_que_o_registro_assina(&GRUPO, registro))
            .to_bytes()
            .to_vec();
        assert_eq!(
            conferir_registro(&GRUPO, entrada.registro.as_ref().unwrap()),
            Err(NaoConfere::Material)
        );
    }

    #[test]
    fn um_registro_na_linha_de_outra_pessoa_nao_confere() {
        let (ana, bia, caio) = tres();
        let mut entradas = vec![ana.sela(&ana, 1, b"a1"), ana.sela(&bia, 1, b"b1")];
        entradas[1].para = caio.id;
        let id = ana.identidade();
        let vazio = BTreeMap::new();
        let lista = conferir_lista(&contexto(&ana, &id, &vazio, &[]), &entradas);
        assert_eq!(
            situacao(&lista, &caio),
            Situacao::NaoConfere(NaoConfere::ForaDoLugar)
        );
    }

    #[test]
    fn o_meu_envelope_trocado_nao_confere() {
        let (ana, bia, _) = tres();
        let entradas = vec![ana.sela(&ana, 1, b"a1"), ana.sela(&bia, 1, b"b1")];
        let id = bia.identidade();
        let envelopes = BTreeMap::from([(1, resumo_do_selado(b"outro"))]);
        let lista = conferir_lista(&contexto(&bia, &id, &envelopes, &[]), &entradas);
        assert_eq!(
            situacao(&lista, &bia),
            Situacao::NaoConfere(NaoConfere::EnvelopeTrocado)
        );
    }

    #[test]
    fn a_minha_entrega_escondida_aparece_como_sumida() {
        let (ana, bia, caio) = tres();
        let entradas = vec![ana.sela(&ana, 1, b"a1"), ana.sela(&bia, 1, b"b1")];
        let id = ana.identidade();
        let vazio = BTreeMap::new();
        let entregas = [
            (1, bia.id, resumo_do_selado(b"b1")),
            (1, caio.id, resumo_do_selado(b"c1")),
        ];
        let lista = conferir_lista(&contexto(&ana, &id, &vazio, &entregas), &entradas);
        assert_eq!(
            lista.sumidas,
            vec![EntregaSumida {
                epoca: 1,
                para: caio.id
            }]
        );
    }

    /// O servidor novo da VPS (época 1): Ana criou a chave e saiu; Bia entrou
    /// pelo convite com a chave e, como os apps até a 2.0.6, se registrou a
    /// si mesma (relato do dono, 05/12).
    fn convidada_que_se_registrou() -> (Gente, Gente, Vec<EntradaDaLista>) {
        let (ana, bia, _) = tres();
        let entradas = vec![ana.sela(&ana, 1, b"a1"), bia.sela(&bia, 1, b"b1")];
        (ana, bia, entradas)
    }

    #[test]
    fn quem_criou_ve_a_convidada_para_conferir_e_nao_duas_origens() {
        let (ana, bia, entradas) = convidada_que_se_registrou();
        let id = ana.identidade();
        let vazio = BTreeMap::new();
        let mut ctx = contexto(&ana, &id, &vazio, &[]);
        ctx.criei_a_primeira = true;
        let lista = conferir_lista(&ctx, &entradas);
        assert!(!lista.duas_origens, "{lista:#?}");
        assert_eq!(lista.alarmes, 0);
        assert_eq!(situacao(&lista, &ana), Situacao::Conferida);
        assert!(situacao(&lista, &bia).confira(), "{lista:#?}");
        let na_lista = |g: &Gente| {
            lista
                .pessoas
                .iter()
                .find(|p| p.pessoa == g.id)
                .unwrap()
                .criou_a_chave
        };
        assert!(na_lista(&ana) && !na_lista(&bia));
    }

    #[test]
    fn a_convidada_ve_quem_criou_e_nao_se_ve_origem() {
        let (ana, bia, entradas) = convidada_que_se_registrou();
        let id = bia.identidade();
        let vazio = BTreeMap::new();
        let mut ctx = contexto(&bia, &id, &vazio, &[]);
        ctx.primeira_do_convite = true;
        let lista = conferir_lista(&ctx, &entradas);
        assert!(!lista.duas_origens, "{lista:#?}");
        assert_eq!(lista.alarmes, 0);
        assert_eq!(situacao(&lista, &ana), Situacao::Conferida);
        let ana_na_lista = lista.pessoas.iter().find(|p| p.pessoa == ana.id).unwrap();
        let bia_na_lista = lista.pessoas.iter().find(|p| p.pessoa == bia.id).unwrap();
        assert!(ana_na_lista.criou_a_chave && !bia_na_lista.criou_a_chave);
    }

    #[test]
    fn quem_nao_sabe_de_nada_ainda_ve_duas_origens_no_registro_antigo() {
        // Um terceiro membro não sabe quem criou: o auto-registro antigo da
        // convidada segue sendo uma segunda origem para ele (a 2.0.4 também).
        let (ana, bia, mut entradas) = convidada_que_se_registrou();
        let caio = Gente::nova(3, 3, "Caio");
        entradas.push(ana.sela(&caio, 1, b"c1"));
        let id = caio.identidade();
        let vazio = BTreeMap::new();
        let lista = conferir_lista(&contexto(&caio, &id, &vazio, &[]), &entradas);
        assert!(lista.duas_origens);
        assert!(situacao(&lista, &ana).confira() && situacao(&lista, &bia).confira());
    }

    #[test]
    fn a_convidada_nova_sem_registro_nao_acende_nada_nem_para_quem_le_como_a_204() {
        // Da 2.0.6 em diante, quem abre o convite sela para si sem se
        // registrar: a linha dela chega sem registro. Sem nenhum sinal (o que
        // a 2.0.4 sabe), a lista confere a origem e só pede conferência dela.
        let (ana, bia, _) = tres();
        let caio = Gente::nova(3, 3, "Caio");
        let entradas = vec![
            ana.sela(&ana, 1, b"a1"),
            EntradaDaLista {
                epoca: 1,
                para: bia.id,
                registro: None,
            },
            ana.sela(&caio, 1, b"c1"),
        ];
        for (quem, id) in [
            (&ana, ana.identidade()),
            (&caio, caio.identidade()),
            (&bia, bia.identidade()),
        ] {
            let vazio = BTreeMap::new();
            let lista = conferir_lista(&contexto(quem, &id, &vazio, &[]), &entradas);
            assert!(!lista.duas_origens, "{}: {lista:#?}", quem.nome);
            assert_eq!(lista.alarmes, 0, "{}", quem.nome);
            assert_eq!(situacao(&lista, &ana), Situacao::Conferida, "{}", quem.nome);
            assert_eq!(
                situacao(&lista, &bia),
                Situacao::SemRegistro,
                "{}",
                quem.nome
            );
        }
    }

    #[test]
    fn duas_origens_de_verdade_seguem_acendendo_mesmo_para_a_convidada() {
        // Bia entrou pelo convite; Ana e uma intrusa se dizem origem. O sinal
        // de Bia tira só o auto-registro **dela**: as outras duas seguem
        // sendo duas origens.
        let (ana, bia, _) = tres();
        let intrusa = Gente::nova(9, 9, "Ana ");
        let entradas = vec![
            ana.sela(&ana, 1, b"a1"),
            intrusa.sela(&intrusa, 1, b"x1"),
            bia.sela(&bia, 1, b"b1"),
        ];
        let id = bia.identidade();
        let vazio = BTreeMap::new();
        let mut ctx = contexto(&bia, &id, &vazio, &[]);
        ctx.primeira_do_convite = true;
        let lista = conferir_lista(&ctx, &entradas);
        assert!(lista.duas_origens, "{lista:#?}");
        assert!(situacao(&lista, &ana).confira() && situacao(&lista, &intrusa).confira());
    }

    #[test]
    fn quem_criou_nao_tira_a_propria_origem_e_quem_entrou_pelo_convite_nao_e_criador() {
        // O sinal de quem criou não vale para o auto-registro de outra pessoa
        // se ele mesmo não se registrou: sem a origem dele na lista, os
        // auto-registros dos outros não viram origem, e não há alarme falso
        // nem cadeia inventada.
        let (ana, bia, _) = tres();
        let entradas = vec![bia.sela(&bia, 1, b"b1")];
        let id = ana.identidade();
        let vazio = BTreeMap::new();
        let mut ctx = contexto(&ana, &id, &vazio, &[]);
        ctx.criei_a_primeira = true;
        let lista = conferir_lista(&ctx, &entradas);
        assert!(!lista.duas_origens);
        assert!(situacao(&lista, &bia).confira(), "{lista:#?}");
        // E a mesma lista, para quem não sabe de nada: Bia é a única origem.
        let lista = conferir_lista(&contexto(&ana, &id, &vazio, &[]), &entradas);
        assert_eq!(situacao(&lista, &bia), Situacao::Conferida);
    }

    #[test]
    fn sem_registro_pede_conferencia_e_nao_alarme() {
        let (ana, bia, _) = tres();
        let entradas = vec![
            ana.sela(&ana, 1, b"a1"),
            EntradaDaLista {
                epoca: 1,
                para: bia.id,
                registro: None,
            },
        ];
        let id = ana.identidade();
        let vazio = BTreeMap::new();
        let lista = conferir_lista(&contexto(&ana, &id, &vazio, &[]), &entradas);
        assert_eq!(situacao(&lista, &bia), Situacao::SemRegistro);
        assert_eq!(lista.alarmes, 0);
    }

    #[test]
    fn o_codigo_e_o_mesmo_para_a_mesma_lista_em_qualquer_ordem() {
        let (ana, bia, caio) = tres();
        let mut entradas = vec![
            ana.sela(&ana, 1, b"a1"),
            ana.sela(&bia, 1, b"b1"),
            bia.sela(&caio, 1, b"c1"),
        ];
        let codigo = codigo_da_lista(&GRUPO, &entradas);
        entradas.reverse();
        assert_eq!(codigo_da_lista(&GRUPO, &entradas), codigo);
        entradas[0].registro.as_mut().unwrap().nome_para.push('!');
        assert_ne!(
            codigo_da_lista(&GRUPO, &entradas),
            codigo,
            "um campo mudado"
        );
        entradas.pop();
        assert_ne!(codigo_da_lista(&GRUPO, &entradas), codigo);
        assert_eq!(codigo.len(), 19, "quatro grupos de quatro: {codigo}");
    }

    #[test]
    fn os_bytes_assinados_prendem_cada_campo() {
        let (ana, bia, _) = tres();
        let base = ana.sela(&bia, 1, b"b1").registro.unwrap();
        let assinado = o_que_o_registro_assina(&GRUPO, &base);
        let mudancas: Vec<fn(&mut RegistroDaChave)> = vec![
            |r| r.epoca += 1,
            |r| r.para = PersonId(99),
            |r| r.nome_para.push('x'),
            |r| r.por = PersonId(99),
            |r| r.quando += 1,
            |r| r.resumo[0] ^= 1,
            |r| r.material_para[3] ^= 1,
            |r| r.identidade_para[3] ^= 1,
        ];
        for mudar in mudancas {
            let mut outro = base.clone();
            mudar(&mut outro);
            assert_ne!(o_que_o_registro_assina(&GRUPO, &outro), assinado);
        }
        assert_ne!(o_que_o_registro_assina(&Grupo([8; 16]), &base), assinado);
    }

    /// **O vetor fixo** do registro: os bytes assinados, a assinatura (a
    /// Ed25519 é determinística) e o código da lista. Outra implementação
    /// (a página, um cliente de terceiros) confere contra
    /// `tests/vetores/quem-tem-a-chave.txt`.
    #[test]
    fn vetores_fixos() {
        let (ana, bia, _) = tres();
        let entradas = vec![ana.sela(&ana, 1, b"a1"), ana.sela(&bia, 1, b"b1")];
        let registro = entradas[1].registro.as_ref().unwrap();
        let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
        let vistos = [
            ("assinado", hex(&o_que_o_registro_assina(&GRUPO, registro))),
            ("assinatura", hex(&registro.assinatura)),
            ("resumo", hex(&registro.resumo)),
            ("impressao", impressao_curta(&registro.identidade_para)),
            ("codigo", codigo_da_lista(&GRUPO, &entradas)),
        ];
        let gerados: String = vistos.iter().map(|(n, v)| format!("{n}\t{v}\n")).collect();
        let caminho = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/vetores/quem-tem-a-chave.txt"
        );
        if std::env::var_os("SEELE_REGERAR_VETORES_CEGOS").is_some() {
            std::fs::write(caminho, &gerados).unwrap();
            return;
        }
        let esperados = std::fs::read_to_string(caminho).unwrap();
        assert_eq!(gerados, esperados, "o formato do registro mudou");
    }
}
