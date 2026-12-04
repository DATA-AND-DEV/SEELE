//! **O fio entre o controlador e o agente**: JSON sobre o HTTPS mútuo de
//! [`crate::tls`].
//!
//! As rotas do agente:
//!
//! - `GET /v1/registro` → [`Registro`]: o alfinete do agente e a prova de que
//!   ele tem a ficha do cloud-init;
//! - `GET /v1/carga` → [`Carga`];
//! - `GET /v1/servidores` → `[`[`ServidorNoHost`]`]`;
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
    /// Entrega ao servidor a ordem de instalar um mod, assinada pelo dono.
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
    },
    /// Feito.
    Feito,
}

/// O maior rótulo aceito numa ordem de criar.
pub const TETO_DO_ROTULO: usize = 64;

/// O maior texto de uma ordem do dono (aparência com imagem e banner).
pub const TETO_DA_ORDEM_DO_DONO: usize = 256 * 1024;

#[cfg(test)]
mod testes {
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
