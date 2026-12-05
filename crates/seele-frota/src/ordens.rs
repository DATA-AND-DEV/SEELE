//! **O fio entre o controlador e o agente**: JSON sobre o HTTPS mútuo de
//! [`crate::tls`].
//!
//! As rotas do agente:
//!
//! - `GET /v1/registro` → [`Registro`]: o alfinete do agente e a prova de que
//!   ele tem a ficha do cloud-init;
//! - `GET /v1/carga` → [`Carga`];
//! - `GET /v1/servidores` → `[`[`ServidorNoHost`]`]`, com a aparência real de
//!   cada um ([`ResumoDaAparencia`], 2.0.5) e o conjunto de MODs
//!   ([`ResumoDosMods`], 2.0.6);
//! - `GET /v1/servidores/{id}/imagem/{sha256}` → [`BytesDaImagem`]: uma imagem
//!   **atual** da aparência (404 `imagem_nao_encontrada` para o resto);
//! - `POST /v1/ordem` com uma [`Ordem`] → [`RespostaDoAgente`].
//!
//! Recusa é sempre `{"erro": "<código>"}` com um status 4xx ou 5xx.

use std::net::IpAddr;

use serde::{Deserialize, Serialize};

/// O identificador de um servidor da frota: 32 hexadecimais minúsculos,
/// sorteados pelo controlador. Vai no nome da unidade do systemd e no caminho
/// da pasta, então a forma é estrita.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct IdDoServidor(String);

impl IdDoServidor {
    /// Confere a forma.
    #[must_use]
    pub fn novo(texto: &str) -> Option<Self> {
        (texto.len() == 32
            && texto
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
        .then(|| Self(texto.to_owned()))
    }

    /// Um sorteado.
    ///
    /// # Errors
    ///
    /// O sistema não deu os bytes.
    pub fn sortear() -> std::io::Result<Self> {
        let mut bytes = [0u8; 16];
        getrandom::fill(&mut bytes).map_err(std::io::Error::other)?;
        Ok(Self(crate::tls::hex(&bytes)))
    }

    /// O texto.
    #[must_use]
    pub fn como_texto(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for IdDoServidor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl TryFrom<String> for IdDoServidor {
    type Error = &'static str;
    fn try_from(texto: String) -> Result<Self, Self::Error> {
        Self::novo(&texto).ok_or("id de servidor torto")
    }
}

impl From<IdDoServidor> for String {
    fn from(id: IdDoServidor) -> String {
        id.0
    }
}

/// A resposta de `GET /v1/registro`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Registro {
    /// O alfinete do certificado do agente, em hex.
    pub alfinete: String,
    /// `HMAC-SHA256(ficha, ROTULO_DO_REGISTRO || alfinete)`, em hex.
    pub prova: String,
}

/// A carga do host, que o controlador usa para escolher onde um servidor
/// nasce.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Carga {
    /// Servidores que contam (no ar ou parados; os dormindo não).
    pub servidores: u32,
    /// Bytes que entraram e saíram pela rede neste mês (UTC).
    pub banda_do_mes: u64,
    /// A carga média do último minuto por núcleo, em milésimos (1000 = um
    /// núcleo inteiro ocupado em média).
    pub cpu_por_mil: u32,
    /// O disco do host. Um agente que não mediu manda zeros (ou nada, se é
    /// de antes deste campo), e o controlador não põe servidor nenhum num
    /// host sem disco medido.
    #[serde(default)]
    pub disco: Disco,
}

/// O disco onde moram as pastas dos servidores, em bytes, do ponto de vista
/// do usuário `seele` (sem os blocos que o ext4 guarda para o root).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Disco {
    /// O que o usuário `seele` pode usar ao todo: ocupado + livre.
    pub total: u64,
    /// O que ainda está livre para ele.
    pub livre: u64,
    /// O que as pastas dos servidores ocupam hoje (banco, anexos, mods,
    /// perfis), somadas.
    pub dos_servidores: u64,
}

/// Em que pé um servidor está no host.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EstadoNoHost {
    /// Rodando.
    NoAr,
    /// Parado, mas volta quando o host reinicia.
    Parado,
    /// Desligado e sem voltar sozinho; os dados ficam.
    Dormindo,
}

/// Um servidor, como o agente o conhece.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServidorNoHost {
    /// O identificador.
    pub id: IdDoServidor,
    /// A porta UDP.
    pub porta: u16,
    /// O estado.
    pub estado: EstadoNoHost,
    /// Os bytes que entraram e saíram por este servidor neste mês (UTC),
    /// medidos pelo agente (a contabilidade de IP do systemd). Zero de um
    /// agente de antes deste campo, ou que não mediu.
    #[serde(default)]
    pub trafego_do_mes: u64,
    /// Se o servidor está com o teto da tela do uso justo
    /// ([`Ordem::TetoDaTela`]).
    #[serde(default)]
    pub teto_da_tela: bool,
    /// A aparência real do servidor (o nome e os hashes do ícone e do
    /// banner), lida do `seeled aparencia --json` quando o banco muda. `None`
    /// de um agente de antes dela (2.0.5), ou se ainda não se leu. Não vai
    /// ao `estado.json` do agente: é lida de novo a cada subida.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aparencia: Option<ResumoDaAparencia>,
    /// O conjunto de MODs ligado e a última ordem de MODs do painel, lidos do
    /// `seeled mods --json` junto com a aparência (2.0.6). `None` de um
    /// agente ou `seeled` de antes, ou se ainda não se leu. Também fora do
    /// `estado.json`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mods: Option<ResumoDosMods>,
}

/// Os tipos de imagem que a aparência aceita.
pub const TIPOS_DA_IMAGEM: [&str; 4] = ["image/png", "image/jpeg", "image/gif", "image/webp"];

/// O maior nome de servidor aceito no resumo, em caracteres.
pub const TETO_DO_NOME: usize = 128;

/// O teto de cada imagem da aparência que vai às contas e ao painel (o ícone
/// animado e o banner). Acima disso o resumo segue, a imagem não
/// (`grande_demais` nas contas). **Escolha do coordenador** (relatório do
/// painel-servidores, 04/12): 4 MiB.
pub const TETO_DA_IMAGEM_NO_PAINEL: u64 = 4 * 1024 * 1024;

fn sha256_que_serve(texto: &str) -> bool {
    texto.len() == 64
        && texto
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Uma imagem da aparência, como o `seeled aparencia --json` a descreve.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImagemDaAparencia {
    /// O SHA-256 dos bytes, 64 hex minúsculos.
    pub sha256: String,
    /// O tipo MIME, um de [`TIPOS_DA_IMAGEM`].
    pub tipo: String,
    /// O tamanho.
    pub bytes: u64,
}

impl ImagemDaAparencia {
    /// Se a forma serve.
    #[must_use]
    pub fn serve(&self) -> bool {
        sha256_que_serve(&self.sha256)
            && TIPOS_DA_IMAGEM.contains(&self.tipo.as_str())
            && self.bytes > 0
    }
}

/// A última ordem do dono que o `seeled` tratou (a caixa `ordens-do-dono/`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UltimaOrdemDoDono {
    /// O SHA-256 (hex) do texto da `assinatura` da ordem: o que a identifica.
    pub assinatura_sha256: String,
    /// `aplicada` ou `recusada`.
    pub resultado: String,
    /// O código da recusa.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motivo: Option<String>,
    /// Quando, em segundos UNIX.
    pub quando: u64,
}

/// **A aparência real de um servidor**, sem bytes: o que `seeled aparencia
/// --json` imprime.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResumoDaAparencia {
    /// O nome.
    pub nome: String,
    /// O ícone PNG (até 8 KiB).
    #[serde(default)]
    pub icone: Option<ImagemDaAparencia>,
    /// A versão animada do ícone, quando vale.
    #[serde(default)]
    pub icone_animado: Option<ImagemDaAparencia>,
    /// O banner.
    #[serde(default)]
    pub banner: Option<ImagemDaAparencia>,
    /// A última ordem do dono tratada.
    #[serde(default)]
    pub ultima_ordem: Option<UltimaOrdemDoDono>,
}

impl ResumoDaAparencia {
    /// Se a forma serve: o nome até [`TETO_DO_NOME`], sem controle, e cada
    /// imagem com hash, tipo e tamanho que servem.
    #[must_use]
    pub fn serve(&self) -> bool {
        let nome_serve =
            self.nome.chars().count() <= TETO_DO_NOME && !self.nome.chars().any(char::is_control);
        let ordem_serve = self.ultima_ordem.as_ref().is_none_or(|o| {
            sha256_que_serve(&o.assinatura_sha256)
                && matches!(o.resultado.as_str(), "aplicada" | "recusada")
                && o.motivo.as_ref().is_none_or(|m| {
                    m.len() <= 32 && m.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
                })
        });
        nome_serve
            && ordem_serve
            && [&self.icone, &self.icone_animado, &self.banner]
                .into_iter()
                .flatten()
                .all(ImagemDaAparencia::serve)
    }

    /// As imagens, com o nome de cada uma.
    pub fn imagens(&self) -> impl Iterator<Item = (&'static str, &ImagemDaAparencia)> {
        [
            ("icone", &self.icone),
            ("icone_animado", &self.icone_animado),
            ("banner", &self.banner),
        ]
        .into_iter()
        .filter_map(|(nome, imagem)| imagem.as_ref().map(|i| (nome, i)))
    }
}

/// A última ordem de MODs do painel que o `seeled` tratou.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UltimaOrdemDeMods {
    /// O SHA-256 (hex) do texto da `assinatura` da ordem: o que a identifica.
    pub assinatura_sha256: String,
    /// `aplicada` ou `recusada`.
    pub resultado: String,
    /// O código da recusa (`seele_server::frota::mods::Recusa::codigo`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motivo: Option<String>,
    /// O MOD da recusa, quando ela é de um.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mod_id: Option<String>,
    /// Quando, em segundos UNIX.
    pub quando: u64,
}

/// **O conjunto de MODs de um servidor**: o que `seeled mods --json` imprime
/// (2.0.6). A `identidade` é a do conjunto exigido, a `base` da próxima ordem
/// do painel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResumoDosMods {
    /// A identidade do conjunto (64 hex).
    pub identidade: String,
    /// Os MODs ligados: qual, de que versão e quais bytes.
    #[serde(default)]
    pub ligados: Vec<seele_proto::conjunto_de_mods::ModDoConjunto>,
    /// A última ordem de MODs tratada.
    #[serde(default)]
    pub ultima_ordem: Option<UltimaOrdemDeMods>,
}

/// Um código curto (`[a-z_]`, até 32): o motivo de uma recusa.
fn codigo_que_serve(codigo: &str) -> bool {
    codigo.len() <= 32 && codigo.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
}

impl ResumoDosMods {
    /// Se a forma serve: a identidade em hex, o conjunto na forma do
    /// protocolo (até 12, cada um com id, versão no teto e hash, sem
    /// repetir), e a última ordem com hash, resultado e motivo que servem.
    #[must_use]
    pub fn serve(&self) -> bool {
        let ordem_serve = self.ultima_ordem.as_ref().is_none_or(|o| {
            sha256_que_serve(&o.assinatura_sha256)
                && matches!(o.resultado.as_str(), "aplicada" | "recusada")
                && o.motivo.as_deref().is_none_or(codigo_que_serve)
                && o.mod_id.as_deref().is_none_or(|m| {
                    m.len() <= seele_proto::control::MAX_MOD_ID_LEN
                        && !m.chars().any(char::is_control)
                })
        });
        sha256_que_serve(&self.identidade)
            && seele_proto::conjunto_de_mods::conferir_pedido(&self.ligados, "").is_ok()
            && ordem_serve
    }
}

/// Os bytes de uma imagem da aparência: `GET /v1/servidores/{id}/imagem/{sha256}`
/// do agente, e `seeled aparencia --imagem <sha256>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BytesDaImagem {
    /// O SHA-256 dos bytes.
    pub sha256: String,
    /// O tipo MIME.
    pub tipo: String,
    /// Os bytes, em base64 padrão.
    pub base64: String,
}

/// Se o texto é um SHA-256 em hex minúsculo (o que vai a argumento do
/// `seeled` e a caminho de rota).
#[must_use]
pub fn e_sha256(texto: &str) -> bool {
    sha256_que_serve(texto)
}

/// Os tetos dos parâmetros de um PHC Argon2id aceito: a memória em KiB, as
/// passagens e as faixas. Os do `seeled` (`admissao::phc_que_serve`), repetidos
/// aqui porque a frota não depende do servidor. O padrão do crate `argon2`
/// (19 MiB, 2 passagens, 1 faixa) cabe com folga; um PHC de 4 GiB, que
/// derrubaria o host inteiro a cada senha conferida, não.
pub const TETO_DA_MEMORIA_DO_PHC: u32 = 64 * 1024;
/// Ver [`TETO_DA_MEMORIA_DO_PHC`].
pub const TETO_DAS_PASSAGENS_DO_PHC: u32 = 8;
/// Ver [`TETO_DA_MEMORIA_DO_PHC`].
pub const TETO_DAS_FAIXAS_DO_PHC: u32 = 4;
/// O maior PHC aceito, em bytes.
pub const TETO_DO_PHC: usize = 256;

/// **O hash Argon2id da senha de um servidor novo**, na forma PHC
/// (`$argon2id$v=19$m=…,t=…,p=…$sal$hash`), calculado no app de quem pediu:
/// a senha em texto claro nunca sai de lá.
///
/// A frota não o abre nem o confere contra senha nenhuma: só confere a forma
/// (e os tetos de custo) e o leva ao `seeled senha --phc-stdin` pela entrada
/// padrão, nunca por argumento. O `Debug` não o mostra.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct PhcDaSenha(String);

/// Um pedaço `$…` em base64 sem preenchimento, entre `minimo` e `maximo`.
fn b64_que_serve(texto: &str, minimo: usize, maximo: usize) -> bool {
    (minimo..=maximo).contains(&texto.len())
        && texto
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/')
}

impl PhcDaSenha {
    /// Confere a forma: Argon2id, versão 19, `m`, `t` e `p` nos tetos, sal e
    /// hash em base64. `None` para o resto.
    #[must_use]
    pub fn novo(texto: &str) -> Option<Self> {
        if texto.len() > TETO_DO_PHC {
            return None;
        }
        let partes: Vec<&str> = texto.split('$').collect();
        let ["", "argon2id", "v=19", parametros, sal, hash] = partes.as_slice() else {
            return None;
        };
        let mut lidos = [None::<u32>; 3];
        for (i, (nome, valor)) in parametros
            .split(',')
            .map(|p| p.split_once('=').unwrap_or((p, "")))
            .enumerate()
        {
            let esperado = ["m", "t", "p"].get(i)?;
            if nome != *esperado || valor.is_empty() || !valor.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            *lidos.get_mut(i)? = Some(valor.parse().ok()?);
        }
        let [Some(m), Some(t), Some(p)] = lidos else {
            return None;
        };
        let custo_que_serve = (1..=TETO_DAS_FAIXAS_DO_PHC).contains(&p)
            && (1..=TETO_DAS_PASSAGENS_DO_PHC).contains(&t)
            && m >= 8 * p
            && m <= TETO_DA_MEMORIA_DO_PHC;
        (custo_que_serve && b64_que_serve(sal, 11, 64) && b64_que_serve(hash, 16, 86))
            .then(|| Self(texto.to_owned()))
    }

    /// O texto, para a entrada padrão do `seeled` e para o banco do
    /// controlador. Nunca para registro.
    #[must_use]
    pub fn como_texto(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for PhcDaSenha {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PhcDaSenha(…)")
    }
}

impl TryFrom<String> for PhcDaSenha {
    type Error = &'static str;
    fn try_from(texto: String) -> Result<Self, Self::Error> {
        Self::novo(&texto).ok_or("o hash da senha não é um Argon2id que sirva")
    }
}

impl From<PhcDaSenha> for String {
    fn from(phc: PhcDaSenha) -> String {
        phc.0
    }
}

/// **Quem pode entrar** num servidor novo: os dois modos do HOSPEDAR do PC.
/// Nos dois, o dono entra pelo convite de dono (que entra direto e dispensa
/// a senha) e é declarado pelo `--proprietario`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(tag = "modo", rename_all = "snake_case")]
pub enum PortaDoServidor {
    /// «Com a sua aprovação»: a portaria ligada (`seeled portaria ligar`).
    /// O padrão, como no PC, e o de um pedido sem o campo (app antigo).
    #[default]
    Portao,
    /// «Com senha»: a senha gravada (`seeled senha --phc-stdin`) e a portaria
    /// desligada (`seeled portaria desligar`).
    Senha {
        /// O hash, calculado no app.
        senha_phc: PhcDaSenha,
    },
}

impl PortaDoServidor {
    /// O nome do modo, para o banco e para os registros (sem o hash).
    #[must_use]
    pub fn modo(&self) -> &'static str {
        match self {
            Self::Portao => "portao",
            Self::Senha { .. } => "senha",
        }
    }
}

/// Uma linha de servidor (como `LinhaParaHospedar.linha` do app): `M` (M ≥ 1)
/// ou `0.N` (N ≥ 1), no máximo 16 bytes. Confere só a forma.
#[must_use]
pub fn linha_que_serve(texto: &str) -> bool {
    let numero =
        |n: &str| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) && !n.starts_with('0');
    texto.len() <= 16
        && match texto.split_once('.') {
            Some(("0", menor)) => numero(menor),
            Some(_) => false,
            None => numero(texto),
        }
}

/// Uma ordem do controlador.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ordem", rename_all = "snake_case")]
pub enum Ordem {
    /// Cria um servidor cego, com o convite de dono, e liga.
    Criar {
        /// O identificador, sorteado pelo controlador.
        id: IdDoServidor,
        /// A chave pública da identidade de quem pediu, em 64 hex: vira o
        /// `--proprietario` (a impressão dela) do `seeled`.
        dono: String,
        /// O IP público do host, que vai no convite.
        ip_publico: IpAddr,
        /// A observação do convite (o nome que a pessoa deu), curta.
        rotulo: String,
        /// O teto de anexos do servidor, em bytes (ADR 0027), que vem do
        /// plano. O agente o grava com `seeled anexos` antes da primeira
        /// subida. Obrigatório: um agente que não o lesse deixaria o servidor
        /// no padrão de 1 GiB sem ninguém saber.
        anexos_teto: u64,
        /// A linha de servidor pedida; `None` (controlador antigo) é a do
        /// `seeled` do host. Hoje um host roda um `seeled` só, e quem confere
        /// a linha é o controlador.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        linha: Option<String>,
        /// Quem pode entrar. Ausente (controlador antigo): o portão.
        #[serde(default)]
        porta: PortaDoServidor,
    },
    /// Para (volta quando o host reiniciar).
    Parar {
        /// O servidor.
        id: IdDoServidor,
    },
    /// Dorme: para e não volta sozinho. Os dados ficam.
    Dormir {
        /// O servidor.
        id: IdDoServidor,
    },
    /// Acorda quem dormia, ou liga quem estava parado.
    Acordar {
        /// O servidor.
        id: IdDoServidor,
    },
    /// Apaga: para e remove os dados.
    Apagar {
        /// O servidor.
        id: IdDoServidor,
    },
    /// Entrega ao servidor a ordem de aparência assinada pelo dono no painel.
    AplicarAparencia {
        /// O servidor.
        id: IdDoServidor,
        /// A ordem, como o navegador do dono a assinou. A frota não a abre.
        ordem_do_dono: String,
    },
    /// Entrega ao servidor a ordem de MODs assinada pelo dono no painel: o
    /// **conjunto inteiro** que ele quer ligado (instalar e remover são o
    /// mesmo pedido). O agente a deixa como `<carimbo>-mod.ordem`, e o
    /// `seeled` 2.0.6 a aplica (`seele_server::frota::mods`); um `seeled` de
    /// antes a deixa na caixa sem efeito. O nome ficou o de antes da 2.0.6
    /// para um agente 2.0.5 entender a ordem de um controlador novo.
    InstalarMod {
        /// O servidor.
        id: IdDoServidor,
        /// A ordem, como o navegador do dono a assinou. A frota não a abre.
        ordem_do_dono: String,
    },
    /// Põe ou tira o teto da tela do uso justo de tráfego
    /// (`seeled tela-teto 720p30` ou `livre`), com o servidor no ar.
    TetoDaTela {
        /// O servidor.
        id: IdDoServidor,
        /// `true` põe o teto (720p a 30, até o começo do mês seguinte);
        /// `false` tira.
        teto: bool,
    },
}

impl Ordem {
    /// O servidor de que a ordem trata.
    #[must_use]
    pub fn id(&self) -> &IdDoServidor {
        match self {
            Self::Criar { id, .. }
            | Self::Parar { id }
            | Self::Dormir { id }
            | Self::Acordar { id }
            | Self::Apagar { id }
            | Self::AplicarAparencia { id, .. }
            | Self::InstalarMod { id, .. }
            | Self::TetoDaTela { id, .. } => id,
        }
    }
}

/// O que o agente responde a uma ordem.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "resposta", rename_all = "snake_case")]
pub enum RespostaDoAgente {
    /// O servidor nasceu.
    Criado {
        /// A porta UDP.
        porta: u16,
        /// O convite de dono, `seele://…`, de uso único. O agente não o
        /// guarda.
        convite_de_dono: String,
        /// O código do servidor (ADR 0069), quando a impressão veio no
        /// convite.
        codigo: Option<String>,
        /// O modo de entrar que o agente aplicou (`portao`, `senha`).
        /// `None` de um agente de antes dele, que cria o servidor sem senha e
        /// com a portaria nunca decidida: o controlador avisa no registro.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        porta_aplicada: Option<String>,
    },
    /// Feito.
    Feito,
}

/// O maior rótulo aceito numa ordem de criar.
pub const TETO_DO_ROTULO: usize = 64;

/// O maior texto de uma ordem do dono (aparência com imagem e banner): duas
/// imagens de [`TETO_DA_IMAGEM_NO_PAINEL`] em data URL (base64, 4/3) e folga,
/// o mesmo teto do corpo do painel nas contas (`CORPO_DA_APARENCIA`) e o do
/// arquivo que o `seeled` lê (`frota::TETO_DO_ARQUIVO`).
pub const TETO_DA_ORDEM_DO_DONO: usize = 12 * 1024 * 1024;

#[cfg(test)]
pub(crate) mod testes {
    use super::*;

    #[test]
    fn o_id_e_estrito() {
        assert!(IdDoServidor::novo(&"a".repeat(32)).is_some());
        assert!(IdDoServidor::novo(&"A".repeat(32)).is_none());
        assert!(IdDoServidor::novo("../etc").is_none());
        let s = IdDoServidor::sortear().unwrap();
        assert_eq!(IdDoServidor::novo(s.como_texto()), Some(s));
        assert!(serde_json::from_str::<IdDoServidor>("\"x\"").is_err());
    }

    #[test]
    fn a_ordem_no_fio() {
        let id = IdDoServidor::novo(&"0".repeat(32)).unwrap();
        let o = Ordem::Dormir { id: id.clone() };
        let texto = serde_json::to_string(&o).unwrap();
        assert_eq!(texto, format!("{{\"ordem\":\"dormir\",\"id\":\"{id}\"}}"));
        assert_eq!(serde_json::from_str::<Ordem>(&texto).unwrap(), o);
        assert_eq!(o.id(), &id);
        let teto = Ordem::TetoDaTela {
            id: id.clone(),
            teto: true,
        };
        let texto = serde_json::to_string(&teto).unwrap();
        assert_eq!(
            texto,
            format!("{{\"ordem\":\"teto_da_tela\",\"id\":\"{id}\",\"teto\":true}}")
        );
        assert_eq!(serde_json::from_str::<Ordem>(&texto).unwrap(), teto);
    }

    /// Um PHC do Argon2id padrão do crate (o que o app calcula).
    pub(crate) const PHC: &str = "$argon2id$v=19$m=19456,t=2,p=1$c2FsdGRlbWVudGlyYTEy$\
        QkFTRTY0REVNRU5USVJBUVVFVEVNMzJCWVRFU0FRVUlPSw";

    #[test]
    fn o_phc_so_passa_argon2id_com_custo_que_o_host_aguenta() {
        let phc = PhcDaSenha::novo(PHC).unwrap();
        assert_eq!(phc.como_texto(), PHC);
        // O `Debug` não o mostra (o `Criacao` e a `Ordem` são `Debug`).
        assert_eq!(format!("{phc:?}"), "PhcDaSenha(…)");
        let porta = PortaDoServidor::Senha {
            senha_phc: phc.clone(),
        };
        assert!(!format!("{porta:?}").contains("argon2"));
        for torto in [
            "",
            "senha em claro",
            "$argon2i$v=19$m=19456,t=2,p=1$c2FsdGRlbWVudGlyYTEy$QkFTRTY0REVNRU5USVJB",
            "$argon2id$v=16$m=19456,t=2,p=1$c2FsdGRlbWVudGlyYTEy$QkFTRTY0REVNRU5USVJB",
            // 4 GiB de memória: derrubaria o host a cada senha conferida.
            "$argon2id$v=19$m=4194304,t=2,p=1$c2FsdGRlbWVudGlyYTEy$QkFTRTY0REVNRU5USVJB",
            "$argon2id$v=19$m=19456,t=99,p=1$c2FsdGRlbWVudGlyYTEy$QkFTRTY0REVNRU5USVJB",
            "$argon2id$v=19$t=2,m=19456,p=1$c2FsdGRlbWVudGlyYTEy$QkFTRTY0REVNRU5USVJB",
            "$argon2id$v=19$m=19456,t=2,p=1$curto$QkFTRTY0REVNRU5USVJB",
            "$argon2id$v=19$m=19456,t=2,p=1$c2FsdGRlbWVudGlyYTEy$QkFT RTY0REVNRU5USVJB",
            "$argon2id$v=19$m=19456,t=2,p=1$c2FsdGRlbWVudGlyYTEy$QkFTRTY0REVNRU5USVJB$x",
        ] {
            assert!(PhcDaSenha::novo(torto).is_none(), "{torto}");
        }
        assert!(PhcDaSenha::novo(&format!("{PHC}{}", "A".repeat(300))).is_none());
    }

    #[test]
    fn a_ordem_de_criar_leva_a_linha_e_a_porta_e_le_a_de_antes() {
        let id = IdDoServidor::novo(&"0".repeat(32)).unwrap();
        let o = Ordem::Criar {
            id: id.clone(),
            dono: "ab".repeat(32),
            ip_publico: "203.0.113.7".parse().unwrap(),
            rotulo: "Clube".into(),
            anexos_teto: 1 << 30,
            linha: Some("2".into()),
            porta: PortaDoServidor::Senha {
                senha_phc: PhcDaSenha::novo(PHC).unwrap(),
            },
        };
        let texto = serde_json::to_string(&o).unwrap();
        assert!(texto.contains("\"linha\":\"2\""), "{texto}");
        assert!(
            texto.contains(&format!(
                "\"porta\":{{\"modo\":\"senha\",\"senha_phc\":\"{PHC}\"}}"
            )),
            "{texto}"
        );
        assert_eq!(serde_json::from_str::<Ordem>(&texto).unwrap(), o);
        // A ordem de um controlador de antes: sem linha, e o portão.
        let antiga = format!(
            "{{\"ordem\":\"criar\",\"id\":\"{id}\",\"dono\":\"{}\",\"ip_publico\":\"203.0.113.7\",\
             \"rotulo\":\"x\",\"anexos_teto\":1}}",
            "ab".repeat(32)
        );
        let Ordem::Criar { linha, porta, .. } = serde_json::from_str(&antiga).unwrap() else {
            panic!("não leu a ordem de antes");
        };
        assert_eq!((linha, porta), (None, PortaDoServidor::Portao));
        // Um PHC torto no fio não vira ordem.
        let torta = antiga.replace(
            "\"anexos_teto\":1",
            "\"anexos_teto\":1,\"porta\":{\"modo\":\"senha\",\"senha_phc\":\"claro\"}",
        );
        assert!(serde_json::from_str::<Ordem>(&torta).is_err());
    }

    #[test]
    fn a_forma_da_linha() {
        for boa in ["1", "2", "12", "0.15", "0.1"] {
            assert!(linha_que_serve(boa), "{boa}");
        }
        for torta in ["", "0", "02", "2.0", "0.0", "0.", "x", "1.2.3", "../2"] {
            assert!(!linha_que_serve(torta), "{torta}");
        }
    }

    #[test]
    fn o_servidor_de_um_agente_de_antes_le_sem_trafego_e_sem_teto() {
        let id = "0".repeat(32);
        let lido: ServidorNoHost = serde_json::from_str(&format!(
            "{{\"id\":\"{id}\",\"porta\":9000,\"estado\":\"no_ar\"}}"
        ))
        .unwrap();
        assert_eq!((lido.trafego_do_mes, lido.teto_da_tela), (0, false));
    }
}
