//! **A importação, do lado do app** (protocolo 16, ADR 0077): os quatro verbos
//! do proprietário, o anexo histórico pelo fluxo próprio, os lotes que cabem
//! no quadro e a cifra do servidor cego.
//!
//! O contrato do fio mora em [`seele_proto::importacao`]. O que está aqui é o
//! que o app faz antes de escrever nele:
//!
//! - **Correlação por `pedido`.** O motor dá o número, guarda a espera e
//!   entrega a [`seele_proto::importacao::RespostaDaImportacao`] que voltar
//!   com ele (`Enlace::importar`). Uma `Recusada` vira
//!   [`FalhaDaImportacao::Recusada`], com o nome em kebab-case para a casca.
//! - **Lotes que cabem.** [`lotes_que_cabem`] enche cada lote até o quadro
//!   inteiro caber em [`seele_proto::control::MAX_FRAME_LEN`] e até
//!   [`seele_proto::importacao::MAX_LOTE_DE_HISTORICO`] mensagens.
//! - **O ponto único da cifra cega.** [`cifrar_lote`] e [`cifrar_anexo`]: num
//!   servidor cego, cada corpo sai de `cego::cifrar_corpo` com a AD presa ao
//!   canal e à **pessoa importada** (a autora que todo membro confere), e os
//!   bytes do anexo saem da cifra de anexo do cego. Sem a chave da época, a
//!   recusa é local ([`FalhaDaImportacao::FaltaAChave`]) e nada vai ao fio.

use seele_proto::cego::{self, AnexoCego, ChaveDoGrupo, Conteudo, Grupo};
use seele_proto::control::{ClientMessage, MAX_FRAME_LEN};
pub use seele_proto::ids::{ChannelId, MessageId, PersonId, RoleId, VoiceRoomId};
use seele_proto::importacao::MAX_LOTE_DE_HISTORICO;
pub use seele_proto::importacao::{
    MensagemHistorica, RecusaDeImportacao, RespostaDaImportacao, TipoDeCanalImportado, DATA_MINIMA,
    MAX_NOME_IMPORTADO_LEN, MAX_ORIGEM_LEN,
};

/// O nome de arquivo que um anexo cego leva no cabeçalho (ADR 0076, «Os
/// anexos»): o nome de verdade vai dentro do corpo cifrado.
pub const NOME_DO_ANEXO_CEGO: &str = "cifrado";

/// O tipo que um anexo cego declara no cabeçalho, pela mesma razão.
pub const TIPO_DO_ANEXO_CEGO: &str = "application/octet-stream";

/// Um verbo de importação, ainda sem o número do pedido: quem o dá é o motor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerboDeImportacao {
    /// `ImportarCargo`.
    Cargo {
        /// A origem lá.
        origem: String,
        /// O nome.
        nome: String,
        /// O que concede.
        concede: Vec<seele_proto::cargos::Permissao>,
        /// O que restringe.
        restringe: Vec<seele_proto::cargos::Permissao>,
        /// A posição pedida.
        posicao: u32,
    },
    /// `ImportarCanal`.
    Canal {
        /// A origem lá.
        origem: String,
        /// O nome.
        nome: String,
        /// Texto ou voz.
        tipo: TipoDeCanalImportado,
        /// O cargo exigido para ler.
        leitura_exige: Option<seele_proto::ids::RoleId>,
        /// O cargo exigido para escrever.
        escrita_exige: Option<seele_proto::ids::RoleId>,
    },
    /// `ImportarPessoa`.
    Pessoa {
        /// A origem lá.
        origem: String,
        /// O nome.
        nome: String,
        /// A figura (PNG).
        icone: Option<Vec<u8>>,
    },
    /// `ImportarHistorico`: o lote já cabe e, no cego, já está cifrado.
    Historico {
        /// O canal.
        channel: ChannelId,
        /// As mensagens.
        lote: Vec<MensagemHistorica>,
    },
}

impl VerboDeImportacao {
    /// O verbo no fio, com o número do pedido.
    #[must_use]
    pub fn no_fio(self, pedido: u32) -> ClientMessage {
        match self {
            Self::Cargo {
                origem,
                nome,
                concede,
                restringe,
                posicao,
            } => ClientMessage::ImportarCargo {
                pedido,
                origem,
                nome,
                concede,
                restringe,
                posicao,
            },
            Self::Canal {
                origem,
                nome,
                tipo,
                leitura_exige,
                escrita_exige,
            } => ClientMessage::ImportarCanal {
                pedido,
                origem,
                nome,
                tipo,
                leitura_exige,
                escrita_exige,
            },
            Self::Pessoa {
                origem,
                nome,
                icone,
            } => ClientMessage::ImportarPessoa {
                pedido,
                origem,
                nome,
                icone,
            },
            Self::Historico { channel, lote } => ClientMessage::ImportarHistorico {
                pedido,
                channel,
                lote,
            },
        }
    }

    /// O nome do verbo, para o registro: **nunca** o que ele carrega.
    #[must_use]
    pub const fn nome(&self) -> &'static str {
        match self {
            Self::Cargo { .. } => "cargo",
            Self::Canal { .. } => "canal",
            Self::Pessoa { .. } => "pessoa",
            Self::Historico { .. } => "historico",
        }
    }
}

/// Por que um verbo de importação não deu certo. Cada uma tem um nome de lista
/// fechada ([`Self::nome`]), que é o que chega à casca e ao MOD.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FalhaDaImportacao {
    /// O servidor recusou, com o porquê.
    Recusada(RecusaDeImportacao),
    /// O servidor cego e este app sem a chave da época: nada saiu.
    FaltaAChave,
    /// O servidor negociou menos que 16 e não conhece a importação.
    ServidorAntigo,
    /// O pedido não passa nos tetos do fio (uma mensagem que sozinha não cabe
    /// num quadro, um nome longo): recusa local, antes do fio.
    ValorInvalido,
    /// A sessão acabou, a conexão caiu, ou o prazo venceu sem resposta.
    SemResposta,
}

impl FalhaDaImportacao {
    /// O nome, em kebab-case, de lista fechada.
    #[must_use]
    pub const fn nome(self) -> &'static str {
        match self {
            Self::Recusada(recusa) => nome_da_recusa(recusa),
            Self::FaltaAChave => "falta-a-chave",
            Self::ServidorAntigo => "servidor-antigo",
            Self::ValorInvalido => "valor-invalido",
            Self::SemResposta => "sessao-encerrada",
        }
    }
}

impl std::fmt::Display for FalhaDaImportacao {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.nome())
    }
}

impl std::error::Error for FalhaDaImportacao {}

/// O nome em kebab-case de uma recusa do servidor.
#[must_use]
pub const fn nome_da_recusa(recusa: RecusaDeImportacao) -> &'static str {
    match recusa {
        RecusaDeImportacao::SoODono => "so-o-dono",
        RecusaDeImportacao::OrigemInvalida => "origem-invalida",
        RecusaDeImportacao::NomeInvalido => "nome-invalido",
        RecusaDeImportacao::CanalNaoExiste => "canal-nao-existe",
        RecusaDeImportacao::CargoNaoExiste => "cargo-nao-existe",
        RecusaDeImportacao::AutorNaoImportado => "autor-nao-importado",
        RecusaDeImportacao::DataInvalida => "data-invalida",
        RecusaDeImportacao::AnexoGrande => "anexo-grande",
        RecusaDeImportacao::FiguraInvalida => "figura-invalida",
        RecusaDeImportacao::Falhou => "falhou",
        RecusaDeImportacao::ServidorCego => "servidor-cego",
    }
}

/// Divide as mensagens em lotes que cabem: cada lote, como
/// `ImportarHistorico` inteiro carimbado com `versao`, cabe em
/// [`MAX_FRAME_LEN`], e leva no máximo [`MAX_LOTE_DE_HISTORICO`]. A ordem é
/// mantida.
///
/// # Errors
///
/// [`FalhaDaImportacao::ValorInvalido`] quando uma mensagem não passa nos
/// tetos do fio sozinha (o corpo acima de 4 KiB, uma origem torta) ou a lista
/// está vazia.
pub fn lotes_que_cabem(
    channel: ChannelId,
    mensagens: Vec<MensagemHistorica>,
    versao: u8,
) -> Result<Vec<Vec<MensagemHistorica>>, FalhaDaImportacao> {
    if mensagens.is_empty() {
        return Err(FalhaDaImportacao::ValorInvalido);
    }
    let cabe = |lote: &[MensagemHistorica]| {
        let quadro = ClientMessage::ImportarHistorico {
            pedido: u32::MAX,
            channel,
            lote: lote.to_vec(),
        };
        seele_proto::control::encode_em(versao, &quadro).is_ok_and(|q| q.len() <= MAX_FRAME_LEN)
    };
    let mut lotes: Vec<Vec<MensagemHistorica>> = Vec::new();
    let mut atual: Vec<MensagemHistorica> = Vec::new();
    for mensagem in mensagens {
        seele_proto::importacao::check_mensagem(&mensagem)
            .map_err(|_| FalhaDaImportacao::ValorInvalido)?;
        atual.push(mensagem);
        if atual.len() > MAX_LOTE_DE_HISTORICO || !cabe(&atual) {
            let Some(sobra) = atual.pop() else {
                return Err(FalhaDaImportacao::ValorInvalido);
            };
            if atual.is_empty() {
                // Sozinha não cabe: nenhum lote a leva.
                return Err(FalhaDaImportacao::ValorInvalido);
            }
            lotes.push(std::mem::take(&mut atual));
            atual.push(sobra);
            if !cabe(&atual) {
                return Err(FalhaDaImportacao::ValorInvalido);
            }
        }
    }
    if !atual.is_empty() {
        lotes.push(atual);
    }
    Ok(lotes)
}

/// O que o app sabe do servidor desta sessão, para a cifra.
#[derive(Debug, Default)]
pub enum ModoDoServidor {
    /// Um servidor comum: o corpo vai como veio.
    #[default]
    Claro,
    /// Um servidor cego (`ServerMessage::CegoEstado`): o grupo e, se o app a
    /// tem, a chave da época atual.
    Cego {
        /// O grupo, preso a toda AD.
        grupo: Grupo,
        /// A chave da época atual, se este app a tem.
        chave: Option<ChaveDoGrupo>,
    },
}

impl ModoDoServidor {
    /// Se o servidor é cego.
    #[must_use]
    pub const fn e_cego(&self) -> bool {
        matches!(self, Self::Cego { .. })
    }
}

/// **O ponto único da cifra do histórico.** Num servidor claro, não mexe em
/// nada. Num cego, troca cada `corpo` pelo blob de `cego::cifrar_corpo`, com a
/// AD presa a `channel` e ao `autor` da mensagem (a pessoa importada), e um
/// nonce sorteado por mensagem.
///
/// # Errors
///
/// [`FalhaDaImportacao::FaltaAChave`] num servidor cego sem a chave da época;
/// [`FalhaDaImportacao::ValorInvalido`] para um texto acima de
/// [`cego::MAX_TEXTO`] (o corpo cifrado não caberia no fio).
pub fn cifrar_lote(
    modo: &ModoDoServidor,
    channel: ChannelId,
    lote: &mut [MensagemHistorica],
) -> Result<(), FalhaDaImportacao> {
    let ModoDoServidor::Cego { grupo, chave } = modo else {
        return Ok(());
    };
    let chave = chave.as_ref().ok_or(FalhaDaImportacao::FaltaAChave)?;
    for mensagem in lote.iter_mut() {
        let nonce = cego::acaso::<12>().map_err(|_| FalhaDaImportacao::ValorInvalido)?;
        mensagem.corpo = cego::cifrar_corpo(
            chave,
            grupo,
            channel,
            mensagem.autor,
            nonce,
            &Conteudo::texto(std::mem::take(&mut mensagem.corpo)),
        )
        .map_err(|_| FalhaDaImportacao::ValorInvalido)?;
    }
    Ok(())
}

/// Um anexo histórico pronto para o fluxo: o corpo da mensagem, o nome, o tipo
/// e os bytes que vão — cifrados, num servidor cego.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnexoPronto {
    /// O corpo da mensagem (no cego, o blob com o nome, o tipo e o tamanho de
    /// verdade dentro).
    pub corpo: String,
    /// O nome que o cabeçalho leva.
    pub file_name: String,
    /// O tipo que o cabeçalho leva.
    pub declared_type: String,
    /// Os bytes que sobem.
    pub bytes: Vec<u8>,
}

/// **O ponto único da cifra do anexo histórico.** Num servidor claro, devolve
/// tudo como veio. Num cego, o corpo leva o texto e o anexo de verdade
/// (`Conteudo { texto, anexo }`), o cabeçalho vai com
/// [`NOME_DO_ANEXO_CEGO`] e [`TIPO_DO_ANEXO_CEGO`] (ADR 0076), e os bytes saem
/// de `cego::cifrar_anexo` com um sal sorteado.
///
/// # Errors
///
/// Os de [`cifrar_lote`].
pub fn cifrar_anexo(
    modo: &ModoDoServidor,
    channel: ChannelId,
    autor: seele_proto::ids::PersonId,
    corpo: String,
    file_name: String,
    declared_type: String,
    bytes: Vec<u8>,
) -> Result<AnexoPronto, FalhaDaImportacao> {
    let ModoDoServidor::Cego { grupo, chave } = modo else {
        return Ok(AnexoPronto {
            corpo,
            file_name,
            declared_type,
            bytes,
        });
    };
    let chave = chave.as_ref().ok_or(FalhaDaImportacao::FaltaAChave)?;
    let nonce = cego::acaso::<12>().map_err(|_| FalhaDaImportacao::ValorInvalido)?;
    let sal = cego::acaso::<32>().map_err(|_| FalhaDaImportacao::ValorInvalido)?;
    let conteudo = Conteudo {
        texto: corpo,
        anexo: Some(AnexoCego {
            nome: file_name,
            tipo: declared_type,
            tamanho: bytes.len() as u64,
        }),
    };
    let corpo = cego::cifrar_corpo(chave, grupo, channel, autor, nonce, &conteudo)
        .map_err(|_| FalhaDaImportacao::ValorInvalido)?;
    let bytes =
        cego::cifrar_anexo(chave, sal, &bytes).map_err(|_| FalhaDaImportacao::ValorInvalido)?;
    Ok(AnexoPronto {
        corpo,
        file_name: NOME_DO_ANEXO_CEGO.to_owned(),
        declared_type: TIPO_DO_ANEXO_CEGO.to_owned(),
        bytes,
    })
}

/// **Se uma figura serve** para uma pessoa importada: a regra do ícone (PNG,
/// até 8 KiB, lado até 256), a mesma que o servidor confere.
#[must_use]
pub fn figura_cabe(bytes: &[u8]) -> bool {
    seele_proto::control::check_server_icon(Some(bytes)).is_ok()
}

/// **O nome curto e estável de um servidor no disco**: os 16 primeiros
/// hexadecimais do SHA-256 da impressão do certificado dele. O que o app usa
/// para guardar o aceite e o estado do importador por servidor.
#[must_use]
pub fn nome_do_servidor(impressao: &str) -> String {
    seele_proto::attachment::hash(impressao.as_bytes())
        .iter()
        .take(8)
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    fn mensagem(n: usize, corpo: &str) -> MensagemHistorica {
        MensagemHistorica {
            origem: format!("discord:{n}"),
            autor: PersonId(9),
            em_segundos: DATA_MINIMA + 10,
            corpo: corpo.to_owned(),
            cita: None,
        }
    }

    /// **Os lotes cabem no quadro e no teto**, na ordem: 100 mensagens curtas
    /// viram lotes de até 32, e 20 corpos de 3 KiB viram lotes de quatro
    /// (16 KiB por quadro).
    #[test]
    fn os_lotes_cabem_no_quadro_e_no_teto() {
        let v = seele_proto::version::PROTOCOL_VERSION;
        let curtas: Vec<_> = (0..100).map(|n| mensagem(n, "oi")).collect();
        let lotes = lotes_que_cabem(ChannelId(1), curtas, v).expect("lotes");
        assert!(lotes.iter().all(|l| l.len() <= MAX_LOTE_DE_HISTORICO));
        assert_eq!(lotes.iter().map(Vec::len).sum::<usize>(), 100);
        assert_eq!(lotes[0][0].origem, "discord:0");
        assert_eq!(
            lotes
                .last()
                .and_then(|l| l.last())
                .map(|m| m.origem.as_str()),
            Some("discord:99")
        );

        let longas: Vec<_> = (0..20).map(|n| mensagem(n, &"a".repeat(3_000))).collect();
        let lotes = lotes_que_cabem(ChannelId(1), longas, v).expect("lotes");
        assert!(lotes.len() >= 4, "{} lotes", lotes.len());
        for lote in &lotes {
            let quadro = ClientMessage::ImportarHistorico {
                pedido: 1,
                channel: ChannelId(1),
                lote: lote.clone(),
            };
            let bytes = seele_proto::control::encode_em(v, &quadro).expect("cabe");
            assert!(bytes.len() <= MAX_FRAME_LEN);
        }
    }

    /// Uma mensagem acima do teto do corpo, e a lista vazia, são recusa local.
    #[test]
    fn a_mensagem_que_nao_cabe_sozinha_e_recusada() {
        let v = seele_proto::version::PROTOCOL_VERSION;
        let grande = vec![mensagem(
            1,
            &"a".repeat(seele_proto::control::MAX_BODY_LEN + 1),
        )];
        assert_eq!(
            lotes_que_cabem(ChannelId(1), grande, v),
            Err(FalhaDaImportacao::ValorInvalido)
        );
        assert_eq!(
            lotes_que_cabem(ChannelId(1), Vec::new(), v),
            Err(FalhaDaImportacao::ValorInvalido)
        );
    }

    /// **No cego, o corpo sai cifrado com o autor importado na AD**: abre com
    /// a chave, o canal e a pessoa importada, e não abre com outro autor nem
    /// com outro canal; o texto em claro não está no corpo.
    #[test]
    fn no_cego_o_corpo_sai_cifrado_com_o_autor_importado() {
        let chave = ChaveDoGrupo::sortear(1).expect("chave");
        let grupo = Grupo([7; cego::BYTES_DO_GRUPO]);
        let modo = ModoDoServidor::Cego {
            grupo,
            chave: Some(chave),
        };
        let mut lote = vec![mensagem(1, "segredo do passado")];
        cifrar_lote(&modo, ChannelId(3), &mut lote).expect("cifra");
        let corpo = &lote[0].corpo;
        assert!(cego::e_corpo_cego(corpo));
        assert!(!corpo.contains("segredo"));
        let ModoDoServidor::Cego {
            chave: Some(chave), ..
        } = &modo
        else {
            unreachable!()
        };
        let aberto = cego::abrir_corpo(|_| Some(chave), &grupo, ChannelId(3), PersonId(9), corpo)
            .expect("abre com o autor importado");
        assert_eq!(aberto.texto, "segredo do passado");
        assert!(
            cego::abrir_corpo(|_| Some(chave), &grupo, ChannelId(3), PersonId(8), corpo).is_err()
        );
        assert!(
            cego::abrir_corpo(|_| Some(chave), &grupo, ChannelId(4), PersonId(9), corpo).is_err()
        );
    }

    /// Sem a chave da época, a recusa é local e o lote fica como estava; num
    /// servidor claro, nada muda.
    #[test]
    fn sem_a_chave_e_falta_a_chave_e_no_claro_nada_muda() {
        let modo = ModoDoServidor::Cego {
            grupo: Grupo([1; cego::BYTES_DO_GRUPO]),
            chave: None,
        };
        let mut lote = vec![mensagem(1, "oi")];
        assert_eq!(
            cifrar_lote(&modo, ChannelId(1), &mut lote),
            Err(FalhaDaImportacao::FaltaAChave)
        );
        assert_eq!(lote[0].corpo, "oi");
        cifrar_lote(&ModoDoServidor::Claro, ChannelId(1), &mut lote).expect("claro");
        assert_eq!(lote[0].corpo, "oi");
        assert_eq!(FalhaDaImportacao::FaltaAChave.nome(), "falta-a-chave");
    }

    /// **O anexo cego**: o cabeçalho vai com «cifrado» e o tipo genérico, os
    /// bytes abrem com a chave, e o nome de verdade está dentro do corpo.
    #[test]
    fn o_anexo_cego_esconde_o_nome_e_os_bytes() {
        let chave = ChaveDoGrupo::sortear(2).expect("chave");
        let grupo = Grupo([2; cego::BYTES_DO_GRUPO]);
        let modo = ModoDoServidor::Cego {
            grupo,
            chave: Some(chave),
        };
        let pronto = cifrar_anexo(
            &modo,
            ChannelId(5),
            PersonId(9),
            "olha".into(),
            "foto.png".into(),
            "image/png".into(),
            b"bytes da foto".to_vec(),
        )
        .expect("cifra");
        assert_eq!(pronto.file_name, NOME_DO_ANEXO_CEGO);
        assert_eq!(pronto.declared_type, TIPO_DO_ANEXO_CEGO);
        assert!(!pronto.bytes.windows(5).any(|w| w == b"bytes"));
        let ModoDoServidor::Cego {
            chave: Some(chave), ..
        } = &modo
        else {
            unreachable!()
        };
        let aberto = cego::abrir_corpo(
            |_| Some(chave),
            &grupo,
            ChannelId(5),
            PersonId(9),
            &pronto.corpo,
        )
        .expect("abre");
        assert_eq!(aberto.anexo.map(|a| a.nome), Some("foto.png".to_owned()));
        let claro = cego::decifrar_anexo(|_| Some(chave), &pronto.bytes).expect("abre os bytes");
        assert_eq!(claro, b"bytes da foto");
        // No claro, nada muda.
        let claro = cifrar_anexo(
            &ModoDoServidor::Claro,
            ChannelId(5),
            PersonId(9),
            "olha".into(),
            "foto.png".into(),
            "image/png".into(),
            b"x".to_vec(),
        )
        .expect("claro");
        assert_eq!(claro.file_name, "foto.png");
    }

    /// Cada recusa do servidor tem um nome, e nenhum se repete.
    #[test]
    fn cada_recusa_tem_um_nome_unico() {
        use RecusaDeImportacao::*;
        let todas = [
            SoODono,
            OrigemInvalida,
            NomeInvalido,
            CanalNaoExiste,
            CargoNaoExiste,
            AutorNaoImportado,
            DataInvalida,
            AnexoGrande,
            FiguraInvalida,
            Falhou,
            ServidorCego,
        ];
        let nomes: std::collections::BTreeSet<_> =
            todas.iter().map(|r| nome_da_recusa(*r)).collect();
        assert_eq!(nomes.len(), todas.len());
    }
}
