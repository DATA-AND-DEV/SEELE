//! Os bytes-ouro da linha 2: cada mensagem das duas listas de cima, cada
//! cabeçalho de fluxo e de datagrama, o enquadramento e a recusa, como o fio os
//! carrega.
//!
//! Nasceu em 24/10/2026 como cópia do guarda da linha 1, que virou o registro
//! congelado de `tests/fio_1_0.rs` (ADR 0063).
//!
//! # Por que eles existem
//!
//! O ADR 0058 escreve que **uma linha nunca quebra o fio**: variante nova só no
//! fim, campo novo nunca, nada que se remova ou reordene. Um guarda que só faz
//! ida e volta não pega nada disso — os dois lados são o mesmo codec, e
//! qualquer mudança volta igual. O que pega é comparar com os bytes de antes.
//!
//! # Rascunho e congelado
//!
//! O arquivo `tests/fio_2_0.txt` começa por `# estado: rascunho` ou
//! `# estado: congelado`, e cada linha seguinte é `nome<TAB>hex`.
//!
//! - **Rascunho** (até a 0.17 sair): o vocabulário da 2.0 ainda está entrando.
//!   Quando os bytes não batem, o guarda reprova **e** escreve o que gerou em
//!   `tests/fio_2_0.txt.novo`; quem regera lê o diff entre os dois e, se a
//!   mudança é de propósito, troca um pelo outro. `SEELE_REGERAR_FIO=1`
//!   reescreve o arquivo direto, como antes.
//! - **Congelado** (no commit que publica a 0.17): a regeração só **acrescenta**
//!   nomes novos, e reprova se um nome que já existe mudou de bytes. É a regra
//!   do ADR 0058 escrita como teste.
//!
//! ```text
//! cargo test -p seele-proto --test fio_2_0
//! diff crates/seele-proto/tests/fio_2_0.txt crates/seele-proto/tests/fio_2_0.txt.novo
//! ```

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "num teste, o pânico é o relatório"
)]

use std::collections::BTreeSet;
use std::path::PathBuf;

use seele_proto::cargos::{
    Altura, Atribuicao, Cargo, ChaveDeMod, Permissao, PermissaoDeModNoQuadro, QuadroDeCargos,
    RecusaDeAcaoDeMod, RecusaDeCargo, SuasPermissoes,
};
use seele_proto::cifra_de_midia::BytesDaChave;
use seele_proto::conjunto_de_mods::{ModDoConjunto, RecusaDoConjunto};
use seele_proto::control::{
    encode_em, recusa_por_versao, AlertReason, AlertSeverity, AttachmentInfo, AttachmentRefusal,
    AttachmentState, Banido, CausaDaRecusa, ChannelInfo, ClientMessage, ConsentimentoDePar,
    DisconnectReason, ListaDeCima, Membro, MessageRefusal, MotivoDeFalhaDePar, Permission,
    PersonProfile, PersonState, Presence, Role, ServerMessage, Subsystem, SubsystemHealth,
    Telemetry, VoiceRoomInfo,
};
use seele_proto::ids::{
    AttachmentId, ChannelId, ClientMessageId, MessageId, PersonId, RoleId, ScreenId, SessionId,
    Ssrc, VoiceRoomId,
};
use seele_proto::maquina::{
    AlgoritmoDeHash, ArtefatoOferecido, ComandoOferecido, ComandosDoSistema, HashDeArtefato,
    MotivoDaDispensa, MotivoDaParadaDeMaquina, MotivoDaRecusaDeMaquina, OfertaDeMaquina,
    PapelDaMaquina, TermoOferecido, TunelOferecido,
};
use seele_proto::mods::{ModAnunciado, Plataforma, PlataformasDoMod};
use seele_proto::nuvem::{
    FaixaAssinada, FaixaPublicada, MotivoDaNuvem, RemetenteDaFaixa, TipoDeFaixa,
};
use seele_proto::perfil::{
    CampoDoPerfil, Efeito, ErroDeCampo, ImagemDoPerfil, LadoDoPerfil, MotivoDoCampo, PerfilPublico,
    RecusaDePerfil, TipoDaImagem,
};
use seele_proto::screen::{
    cabecalho_de_quadro, LeitorDeTela, LidoDaTela, ScreenCodec, ScreenHeader, ScreenSource,
    TipoDeQuadro, SCREEN_HEADER_VERSION,
};
use seele_proto::stream::StreamType;
use seele_proto::tunel::{
    AberturaDeTunel, MotivoDoFimDoTunel, ProtocoloDeTunel, RecusaDeTunel, SinalDeTunel,
    TipoDeCanalDeTunel,
};
use seele_proto::volume::{PedidoDeImagem, RespostaDeImagem, VolumeHeader, VolumeRefusal};
use seele_proto::MediaHeader;
const FAIXA: seele_proto::version::Faixa = seele_proto::version::Faixa {
    minima: 10,
    maxima: 10,
};
fn encode<T: serde::Serialize + seele_proto::control::Validate>(
    m: &T,
) -> Result<Vec<u8>, seele_proto::control::ControlError> {
    encode_em(10, m)
}

/// Onde os bytes-ouro moram, a partir da raiz do crate.
const ARQUIVO: &str = "tests/fio_2_0.txt";

/// Onde o guarda escreve o que gerou quando os bytes não batem.
const NOVO: &str = "tests/fio_2_0.txt.novo";

/// Uma impressão digital no formato de verdade: 64 hexadecimais.
const IMPRESSAO: &str = "3cbcfb0212da738f89c156de86eb280adee30fd6b907523b898fedcb2b1de5b9";

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn perfil() -> PersonProfile {
    PersonProfile {
        id: PersonId(42),
        nickname: "maya".into(),
        roles: vec![RoleId(1)],
        material_e2ee: None,
    }
}

/// Um anúncio de um MOD só, com a identidade do conjunto calculada como o
/// servidor a calcula: `check_anuncio` recusa um conjunto que não bate.
fn mods_exigidos() -> ServerMessage {
    let mut mods = vec![ModAnunciado {
        id: "autor/nome".into(),
        version: "1.0.0".into(),
        hash: "ab".repeat(32),
        repo: "https://github.com/autor/nome".into(),
        reach: vec![],
        no_servidor: false,
        api: 6,
        tema: true,
    }];
    let conjunto = seele_proto::mods::hex(&seele_proto::mods::identidade_do_conjunto(&mut mods));
    ServerMessage::ModsExigidos { mods, conjunto }
}

/// Um exemplar de cada variante de `ClientMessage`, **na ordem do código**, com
/// campos mínimos e válidos.
fn clientes() -> Vec<(&'static str, ClientMessage)> {
    vec![
        (
            "Hello",
            ClientMessage::Hello {
                join_secret: Some("7K4MNPQRSTVWXYZ23456".into()),
                faixa: FAIXA,
                client: "seele 0.17.0".into(),
                nickname: "ritsuko".into(),
                public_key: vec![0x11; 32],
                material_e2ee: None,
                apis_de_mod: vec![6],
            },
        ),
        (
            "Response",
            ClientMessage::Response {
                proof: vec![0x22; 64],
            },
        ),
        (
            "EnterVoiceRoom",
            ClientMessage::EnterVoiceRoom {
                voice_room: VoiceRoomId(1),
                password: None,
            },
        ),
        ("LeaveVoiceRoom", ClientMessage::LeaveVoiceRoom),
        (
            "JoinChannel",
            ClientMessage::JoinChannel {
                channel: ChannelId(1),
            },
        ),
        (
            "SendMessage",
            ClientMessage::SendMessage {
                channel: ChannelId(1),
                body: "olá, linha".into(),
                replies_to: Some(MessageId(3)),
                client_message_id: ClientMessageId(4),
            },
        ),
        (
            "FetchHistory",
            ClientMessage::FetchHistory {
                channel: ChannelId(1),
                cursor: None,
                limit: 50,
            },
        ),
        ("SetMuted", ClientMessage::SetMuted(true)),
        ("SetTotalIsolation", ClientMessage::SetTotalIsolation(false)),
        ("SetPresence", ClientMessage::SetPresence(Presence::Away)),
        ("Ping", ClientMessage::Ping { timestamp: 1_234 }),
        (
            "CreateVoiceRoom",
            ClientMessage::CreateVoiceRoom {
                name: "SALA-02".into(),
                limit: 8,
                channel: None,
            },
        ),
        (
            "CreateChannel",
            ClientMessage::CreateChannel {
                name: "geral".into(),
            },
        ),
        (
            "RenameVoiceRoom",
            ClientMessage::RenameVoiceRoom {
                voice_room: VoiceRoomId(1),
                name: "SALA-03".into(),
            },
        ),
        (
            "RenameChannel",
            ClientMessage::RenameChannel {
                channel: ChannelId(1),
                name: "avisos".into(),
            },
        ),
        (
            "KickPerson",
            ClientMessage::KickPerson {
                person: PersonId(7),
            },
        ),
        (
            "BanPerson",
            ClientMessage::BanPerson {
                person: PersonId(7),
                reason: None,
                expires_at: Some(1_800_000_000),
            },
        ),
        (
            "RemoveMessage",
            ClientMessage::RemoveMessage {
                message: MessageId(3),
            },
        ),
        (
            "MovePerson",
            ClientMessage::MovePerson {
                person: PersonId(7),
                voice_room: VoiceRoomId(2),
            },
        ),
        (
            "DeleteVoiceRoom",
            ClientMessage::DeleteVoiceRoom {
                voice_room: VoiceRoomId(2),
            },
        ),
        (
            "DeleteChannel",
            ClientMessage::DeleteChannel {
                channel: ChannelId(2),
            },
        ),
        (
            "WeighChannel",
            ClientMessage::WeighChannel {
                channel: ChannelId(2),
            },
        ),
        (
            "FetchAttachment",
            ClientMessage::FetchAttachment {
                attachment: AttachmentId(9),
            },
        ),
        (
            "RenameServer",
            ClientMessage::RenameServer {
                name: "Casa".into(),
            },
        ),
        ("SetServerIcon", ClientMessage::SetServerIcon { icon: None }),
        ("StartScreenShare", ClientMessage::StartScreenShare),
        ("StopScreenShare", ClientMessage::StopScreenShare),
        (
            "RequestKeyFrame",
            ClientMessage::RequestKeyFrame {
                screen: ScreenId(5),
            },
        ),
        ("SetPersonIcon", ClientMessage::SetPersonIcon { icon: None }),
        (
            "SetNickname",
            ClientMessage::SetNickname {
                name: "maya".into(),
            },
        ),
        (
            "WatchScreen",
            ClientMessage::WatchScreen {
                screen: ScreenId(5),
            },
        ),
        (
            "UnwatchScreen",
            ClientMessage::UnwatchScreen {
                screen: ScreenId(5),
            },
        ),
        (
            "EmprestarSubida",
            ClientMessage::EmprestarSubida {
                consentimento: ConsentimentoDePar::de_ninguem(),
                impressao: IMPRESSAO.into(),
                locais: vec![],
            },
        ),
        (
            "ParFalhou",
            ClientMessage::ParFalhou {
                screen: ScreenId(5),
                motivo: MotivoDeFalhaDePar::NaoAlcancou,
            },
        ),
        (
            "AceitarMods",
            ClientMessage::AceitarMods {
                conjunto: IMPRESSAO.into(),
            },
        ),
        ("RecusarMods", ClientMessage::RecusarMods),
        (
            "ModRequest",
            ClientMessage::ModRequest {
                request: 1,
                id: "autor/nome".into(),
                channel: ChannelId(1),
                payload: "{}".into(),
            },
        ),
        // ---- cargos e permissões (ADR 0064) ----
        (
            "CriarCargo",
            ClientMessage::CriarCargo {
                revisao: 7,
                nome: "Música".into(),
                concede: vec![
                    Permissao::Produto(Permission::Speak),
                    Permissao::DeMod(chave_de_mod()),
                ],
                restringe: vec![Permissao::Produto(Permission::AttachFile)],
            },
        ),
        (
            "EditarCargo",
            ClientMessage::EditarCargo {
                revisao: 7,
                cargo: RoleId(5),
                nome: "Música".into(),
                concede: vec![Permissao::Produto(Permission::ShareScreen)],
                restringe: vec![],
            },
        ),
        (
            "MoverCargo",
            ClientMessage::MoverCargo {
                revisao: 7,
                cargo: RoleId(5),
                posicao: 2,
            },
        ),
        (
            "ApagarCargo",
            ClientMessage::ApagarCargo {
                revisao: 7,
                cargo: RoleId(5),
            },
        ),
        (
            "AtribuirCargo",
            ClientMessage::AtribuirCargo {
                revisao: 7,
                pessoa: PersonId(42),
                cargo: RoleId(5),
            },
        ),
        (
            "RevogarCargo",
            ClientMessage::RevogarCargo {
                revisao: 7,
                pessoa: PersonId(42),
                cargo: RoleId(5),
            },
        ),
        ("PedirCargos", ClientMessage::PedirCargos),
        (
            "AcaoDeMod",
            ClientMessage::AcaoDeMod {
                request: 2,
                id: "seele/mesa".into(),
                channel: ChannelId(1),
                acao: "fechar-mesa".into(),
                payload: "{}".into(),
            },
        ),
        // O protocolo 12: o túnel de jogo.
        (
            "ServirTunel",
            ClientMessage::ServirTunel {
                mod_id: "seele/mesa".into(),
                nome: "mc-1".into(),
                protocolo: ProtocoloDeTunel::Tcp,
                porta: 25565,
            },
        ),
        (
            "PararTunel",
            ClientMessage::PararTunel {
                mod_id: "seele/mesa".into(),
                nome: "mc-1".into(),
            },
        ),
        (
            "EntrarNoTunel",
            ClientMessage::EntrarNoTunel {
                mod_id: "seele/mesa".into(),
                nome: "mc-1".into(),
            },
        ),
        (
            "SairDoTunel",
            ClientMessage::SairDoTunel {
                mod_id: "seele/mesa".into(),
                nome: "mc-1".into(),
            },
        ),
        (
            "TunelFalhou",
            ClientMessage::TunelFalhou {
                mod_id: "seele/mesa".into(),
                nome: "mc-1".into(),
                motivo: MotivoDeFalhaDePar::CaiuNoMeio,
            },
        ),
        (
            "AceiteDeMaquina",
            ClientMessage::AceiteDeMaquina {
                mod_id: "seele/mesa".into(),
                servidor: "mc-1".into(),
                resumo: "3c".repeat(32),
            },
        ),
        (
            "RecusaDeMaquina",
            ClientMessage::RecusaDeMaquina {
                mod_id: "seele/mesa".into(),
                servidor: "mc-1".into(),
                motivo: MotivoDaRecusaDeMaquina::PacoteDiferente,
            },
        ),
        (
            "MaquinaParada",
            ClientMessage::MaquinaParada {
                mod_id: "seele/mesa".into(),
                servidor: "mc-1".into(),
                motivo: MotivoDaParadaDeMaquina::MetadeFalhou,
            },
        ),
        (
            "PedidoDaMaquina",
            ClientMessage::PedidoDaMaquina {
                request: 7,
                mod_id: "seele/mesa".into(),
                servidor: "mc-1".into(),
                payload: "{\"cmd\":\"list\"}".into(),
            },
        ),
        // O perfil público nativo (0.19, protocolo 12).
        (
            "GravarPerfil",
            ClientMessage::GravarPerfil {
                revisao: 3,
                nome_exibido: "Maya".into(),
                pronomes: "ela/dela".into(),
                status: "ao vivo".into(),
                bio: "oi\ntchau".into(),
                cor: [0xf2, 0x52, 0x1f],
                efeito: Efeito::Aurora,
            },
        ),
        (
            "TirarImagemDoPerfil",
            ClientMessage::TirarImagemDoPerfil {
                lado: LadoDoPerfil::Capa,
            },
        ),
        (
            "EditMessage",
            ClientMessage::EditMessage {
                id: MessageId(3),
                body: "olá, linha (editada)".into(),
            },
        ),
        (
            "UnbanPerson",
            ClientMessage::UnbanPerson {
                person: PersonId(7),
            },
        ),
        ("ListBans", ClientMessage::ListBans),
        ("MidiaLigada", ClientMessage::MidiaLigada),
        (
            "TelaPorMidia",
            ClientMessage::TelaPorMidia {
                abertura: [1, 0, 0, 0, 7, 0, 0, 5, 0, 2, 208],
            },
        ),
        (
            "RelatoDeRecepcao",
            ClientMessage::RelatoDeRecepcao(seele_proto::signal::Recepcao {
                perda: Some(0.25),
                jitter_ms: Some(12.5),
            }),
        ),
        // O «não medido» de cada campo tem byte próprio no fio.
        (
            "RelatoDeRecepcao.SoPerda",
            ClientMessage::RelatoDeRecepcao(seele_proto::signal::Recepcao {
                perda: Some(1.0),
                jitter_ms: None,
            }),
        ),
        // O 14: a entrada num servidor pela ponte de um amigo (ADR 0074).
        (
            "EntroPelaPonte",
            ClientMessage::EntroPelaPonte {
                ponte: "Maria".into(),
            },
        ),
        // O 15: a voz e a tela pela nuvem de quem hospeda (desenho de
        // 02/12/2026).
        ("NuvemPossivel", ClientMessage::NuvemPossivel),
        (
            "NuvemAbrir",
            ClientMessage::NuvemAbrir {
                oferta: "v=0".into(),
            },
        ),
        (
            "NuvemPublicar",
            ClientMessage::NuvemPublicar {
                oferta: "v=0".into(),
                faixas: vec![
                    FaixaPublicada {
                        mid: "0".into(),
                        tipo: TipoDeFaixa::Voz,
                    },
                    FaixaPublicada {
                        mid: "1".into(),
                        tipo: TipoDeFaixa::Tela,
                    },
                    FaixaPublicada {
                        mid: "2".into(),
                        tipo: TipoDeFaixa::Camera,
                    },
                    FaixaPublicada {
                        mid: "3".into(),
                        tipo: TipoDeFaixa::SomDaTela,
                    },
                ],
            },
        ),
        (
            "NuvemResposta",
            ClientMessage::NuvemResposta {
                resposta: "v=0".into(),
            },
        ),
        (
            "NuvemRecebido",
            ClientMessage::NuvemRecebido { bytes: 1_000_000 },
        ),
        ("NuvemCaiu", ClientMessage::NuvemCaiu),
        ("NuvemQueroPublicar", ClientMessage::NuvemQueroPublicar),
        // O 16 (a 2.0): o servidor cego (ADR 0076).
        (
            "CegoNovaEpoca",
            ClientMessage::CegoNovaEpoca {
                epoca: 2,
                envelopes: vec![envelope_cego()],
            },
        ),
        (
            "CegoEntregar",
            ClientMessage::CegoEntregar {
                envelopes: vec![envelope_cego()],
            },
        ),
        (
            "CegoCriarConvite",
            ClientMessage::CegoCriarConvite {
                observacao: "Maya".into(),
                entra_direto: true,
                envelope: vec![0xC0; 12 + 36 + 16],
            },
        ),
        ("CegoPedirRemetente", ClientMessage::CegoPedirRemetente),
        // O 17: a lista de quem tem a chave (ADR 0076). 74–77 são reservas
        // do importador e não são mensagens: ver `as_reservas_nao_sao_mensagens`.
        (
            "CegoRegistrar",
            ClientMessage::CegoRegistrar {
                registros: vec![registro_cego()],
            },
        ),
        // O 18: o banner do servidor (SEELE 2.0.2). Os bytes vão pelo fluxo
        // de imagem (ver `fluxo:pedido-de-imagem:enviar-ao-banner`).
        ("RemoveServerBanner", ClientMessage::RemoveServerBanner),
        // O 18: o selo do perfil (SEELE 2.0.2).
        (
            "PublicarSelo",
            ClientMessage::PublicarSelo {
                selo: Some(selo_do_perfil()),
            },
        ),
        (
            "PublicarSelo.None",
            ClientMessage::PublicarSelo { selo: None },
        ),
        // A moldura Prisma da turma beta (SEELE 2.0.3), no 18: um ordinal
        // novo no fim do `Efeito`, não uma mensagem nova. Sai com o carimbo
        // 18 (ver `carimbo`); abaixo dele, o codificador escreve a Aurora.
        (
            "GravarPerfil.Prisma",
            ClientMessage::GravarPerfil {
                revisao: 3,
                nome_exibido: "Maya".into(),
                pronomes: "ela/dela".into(),
                status: "ao vivo".into(),
                bio: "oi\ntchau".into(),
                cor: [0xf2, 0x52, 0x1f],
                efeito: Efeito::Prisma,
            },
        ),
        // O 19: o dono muda os MODs à distância (SEELE 2.0.5).
        (
            "DefinirConjuntoDeMods",
            ClientMessage::DefinirConjuntoDeMods {
                ligados: vec![
                    ModDoConjunto {
                        id: "seele/estilo".into(),
                        versao: "5.0.1".into(),
                        hash: "79".repeat(32),
                    },
                    ModDoConjunto {
                        id: "seele/multiplayer".into(),
                        versao: String::new(),
                        hash: "21".repeat(32),
                    },
                ],
                base: "ab".repeat(32),
            },
        ),
        (
            "DefinirConjuntoDeMods.Vazio",
            ClientMessage::DefinirConjuntoDeMods {
                ligados: vec![],
                base: String::new(),
            },
        ),
        // O 20: a aparência pública (ADR 0080).
        (
            "PedirAparencia",
            ClientMessage::PedirAparencia {
                faixa: seele_proto::version::Faixa {
                    minima: 10,
                    maxima: 20,
                },
                ja_tem: vec![[0x11; 32]],
            },
        ),
        (
            "DefinirAparenciaPublica",
            ClientMessage::DefinirAparenciaPublica { publica: false },
        ),
    ]
}

/// Um selo de verdade (a assinatura Ed25519 é determinística): o
/// `PremiumBeta` da pessoa de semente `0x05`, pela chave de teste `0x07`.
fn selo_do_perfil() -> String {
    seele_proto::selo_do_perfil::SeloDoPerfil::novo(
        &ed25519_dalek::SigningKey::from_bytes(&[5; 32])
            .verifying_key()
            .to_bytes(),
        seele_proto::selo_do_perfil::TipoDoSelo::PremiumBeta,
        1_796_342_400,
    )
    .emitir(&ed25519_dalek::SigningKey::from_bytes(&[7; 32]))
}

/// O registro dos exemplares (a forma, não uma assinatura que confere).
fn registro_cego() -> seele_proto::quem_tem_a_chave::RegistroDaChave {
    seele_proto::quem_tem_a_chave::RegistroDaChave {
        epoca: 2,
        para: PersonId(42),
        identidade_para: vec![0x1D; 32],
        material_para: vec![0x3A; seele_proto::cego::BYTES_DO_MATERIAL],
        nome_para: "Maya".into(),
        por: PersonId(7),
        identidade_por: vec![0x2E; 32],
        quando: 1_796_300_000,
        resumo: vec![0x4F; 32],
        assinatura: vec![0x5A; 64],
    }
}

/// O envelope cego dos exemplares.
fn envelope_cego() -> seele_proto::cego::EnvelopeDaChave {
    seele_proto::cego::EnvelopeDaChave {
        para: PersonId(42),
        epoca: 2,
        selado: vec![0xE5; seele_proto::cego::BYTES_DO_SELADO],
    }
}

/// O membro cego dos exemplares.
fn membro_cego() -> seele_proto::cego::ChaveDeMembro {
    seele_proto::cego::ChaveDeMembro {
        pessoa: PersonId(42),
        identidade: vec![0x1D; 32],
        material: vec![0x3A; seele_proto::cego::BYTES_DO_MATERIAL],
    }
}

/// O perfil dos exemplares: com foto e sem capa.
fn perfil_publico() -> PerfilPublico {
    PerfilPublico {
        pessoa: PersonId(42),
        revisao: 3,
        nome_exibido: "Maya".into(),
        pronomes: "ela/dela".into(),
        status: "ao vivo".into(),
        bio: "oi\ntchau".into(),
        cor: [0xf2, 0x52, 0x1f],
        efeito: Efeito::Brilho,
        foto: Some(ImagemDoPerfil {
            hash: [0xab; 32],
            tipo: TipoDaImagem::Webp,
            bytes: 2048,
        }),
        capa: None,
    }
}

/// A oferta com todos os campos preenchidos.
fn oferta_cheia() -> OfertaDeMaquina {
    OfertaDeMaquina {
        titulo: "Minecraft 1.21".into(),
        receita: "minecraft-java".into(),
        versao_da_receita: "1.0.0".into(),
        versao_do_jogo: "1.21.4".into(),
        tuneis: vec![TunelOferecido {
            nome: "mc-1".into(),
            protocolo: ProtocoloDeTunel::Tcp,
            porta: 25565,
        }],
        artefatos: vec![ArtefatoOferecido {
            nome: "server.jar".into(),
            url: "https://piston-data.mojang.com/server.jar".into(),
            tamanho: 51_000_000,
            hash: HashDeArtefato {
                algoritmo: AlgoritmoDeHash::Sha1,
                hex: "ab".repeat(20),
            },
            plataformas: vec!["mac-aarch64".into(), "mac-x64".into()],
        }],
        pack: Some(HashDeArtefato {
            algoritmo: AlgoritmoDeHash::Sha512,
            hex: "cd".repeat(64),
        }),
        origens: vec!["piston-data.mojang.com".into()],
        dominios_do_jogo: vec!["sessionserver.mojang.com".into()],
        rodar: Some(ComandoOferecido {
            comando: "java".into(),
            argumentos: vec!["-jar".into(), "server.jar".into(), "nogui".into()],
        }),
        disco_maximo: 4 * 1024 * 1024 * 1024,
        termos: vec![TermoOferecido {
            titulo: "EULA".into(),
            url: "https://aka.ms/MinecraftEULA".into(),
        }],
        instalar: Some(ComandoOferecido {
            comando: "java".into(),
            argumentos: vec![
                "-jar".into(),
                "fabric-installer.jar".into(),
                "server".into(),
            ],
        }),
        por_sistema: vec![ComandosDoSistema {
            plataformas: vec!["windows-x64".into()],
            rodar: Some(ComandoOferecido {
                comando: "java/bin/java.exe".into(),
                argumentos: vec!["@libraries/x/win_args.txt".into(), "nogui".into()],
            }),
            instalar: None,
        }],
    }
}

/// A chave de MOD dos exemplares.
fn chave_de_mod() -> ChaveDeMod {
    ChaveDeMod {
        mod_id: "seele/mesa".into(),
        acao: "fechar-mesa".into(),
    }
}

/// Um exemplar de cada variante de `ServerMessage`, **na ordem do código**.
#[allow(clippy::too_many_lines, reason = "uma linha por variante, e são 41")]
fn servidores() -> Vec<(&'static str, ServerMessage)> {
    vec![
        (
            "IdentidadeApresentada",
            ServerMessage::IdentidadeApresentada {
                pessoa: PersonId(1),
                base: "ritsuko".into(),
                tag: "A001".into(),
            },
        ),
        (
            "Challenge",
            ServerMessage::Challenge {
                nonce: vec![0x33; 32],
            },
        ),
        (
            "Session",
            ServerMessage::Session {
                id: SessionId(7),
                person: PersonId(42),
                ssrc: Ssrc(0xABCD),
                server: "Casa".into(),
                voice_rooms: vec![VoiceRoomInfo {
                    id: VoiceRoomId(1),
                    name: "SALA-01 CENTRAL".into(),
                    limit: 15,
                    password_required: false,
                    channel: Some(ChannelId(1)),
                }],
                channels: vec![ChannelInfo {
                    id: ChannelId(1),
                    name: "geral".into(),
                }],
                roles: vec![Role {
                    id: RoleId(1),
                    name: "Person".into(),
                    permissions: vec![Permission::EnterVoiceRoom, Permission::Speak],
                }],
                permissions: vec![Permission::EnterVoiceRoom, Permission::Speak],
            },
        ),
        (
            "PersonJoined",
            ServerMessage::PersonJoined {
                voice_room: VoiceRoomId(1),
                profile: perfil(),
                ssrc: Ssrc(99),
            },
        ),
        (
            "PersonLeft",
            ServerMessage::PersonLeft {
                voice_room: VoiceRoomId(1),
                person: PersonId(42),
            },
        ),
        (
            "PersonState",
            ServerMessage::PersonState(PersonState {
                person: PersonId(42),
                muted: true,
                total_isolation: false,
                speaking: true,
                presence: Presence::Available,
                signal: 3,
            }),
        ),
        (
            "MessageReceived",
            ServerMessage::MessageReceived {
                channel: ChannelId(1),
                id: MessageId(3),
                author: PersonId(42),
                at_seconds: 1_790_000_000,
                author_nickname: "maya".into(),
                body: "olá".into(),
                replies_to: None,
                client_message_id: Some(ClientMessageId(4)),
                attachment: Some(AttachmentInfo {
                    id: AttachmentId(9),
                    file_name: "foto.png".into(),
                    declared_type: "image/png".into(),
                    byte_size: 1_024,
                    state: AttachmentState::Available,
                }),
            },
        ),
        (
            "MessageEdited",
            ServerMessage::MessageEdited {
                channel: ChannelId(1),
                id: MessageId(3),
                body: "olá de novo".into(),
            },
        ),
        (
            "MessageRemoved",
            ServerMessage::MessageRemoved {
                channel: ChannelId(1),
                id: MessageId(3),
            },
        ),
        (
            "Telemetry",
            ServerMessage::Telemetry(Telemetry {
                // Linha 2: os três são `Option`, e o exemplar leva os dois
                // casos — medido e «não medido».
                rtt_ms: Some(12.5),
                jitter_ms: Some(1.25),
                loss_fraction: None,
                subsystems: vec![(Subsystem::Media, SubsystemHealth::Nominal)],
            }),
        ),
        (
            "Alert",
            ServerMessage::Alert {
                severity: AlertSeverity::Info,
                reason: AlertReason::Mentioned,
                operator_text: None,
            },
        ),
        // O motivo da 1.0 dentro de um quadro de sempre: o ordinal do pedido
        // (29, o `SetNickname`: `cliente:SetNickname` começa por `09 1d`) e a
        // causa.
        (
            "Alert.PedidoRecusado",
            ServerMessage::Alert {
                severity: AlertSeverity::Warning,
                reason: AlertReason::PedidoRecusado {
                    pedido: 29,
                    causa: CausaDaRecusa::NomeTomado,
                },
                operator_text: None,
            },
        ),
        ("Pong", ServerMessage::Pong { timestamp: 1_234 }),
        (
            "Disconnecting",
            ServerMessage::Disconnecting {
                reason: DisconnectReason::Incompatible,
            },
        ),
        (
            "VoiceRoomCreated",
            ServerMessage::VoiceRoomCreated {
                voice_room: VoiceRoomInfo {
                    id: VoiceRoomId(2),
                    name: "SALA-02".into(),
                    limit: 8,
                    password_required: true,
                    channel: None,
                },
            },
        ),
        (
            "ChannelCreated",
            ServerMessage::ChannelCreated {
                channel: ChannelInfo {
                    id: ChannelId(2),
                    name: "avisos".into(),
                },
            },
        ),
        (
            "VoiceRoomRenamed",
            ServerMessage::VoiceRoomRenamed {
                voice_room: VoiceRoomId(2),
                name: "SALA-03".into(),
            },
        ),
        (
            "ChannelRenamed",
            ServerMessage::ChannelRenamed {
                channel: ChannelId(2),
                name: "recados".into(),
            },
        ),
        (
            "MovedToVoiceRoom",
            ServerMessage::MovedToVoiceRoom {
                voice_room: VoiceRoomId(2),
            },
        ),
        (
            "VoiceRoomDeleted",
            ServerMessage::VoiceRoomDeleted {
                voice_room: VoiceRoomId(2),
            },
        ),
        (
            "ChannelDeleted",
            ServerMessage::ChannelDeleted {
                channel: ChannelId(2),
            },
        ),
        (
            "ChannelWeighed",
            ServerMessage::ChannelWeighed {
                channel: ChannelId(1),
                messages: 10,
                authors: 2,
                oldest_at_seconds: Some(1_790_000_000),
            },
        ),
        (
            "AttachmentRefused",
            ServerMessage::AttachmentRefused {
                client_message_id: ClientMessageId(4),
                reason: AttachmentRefusal::NoRoom,
            },
        ),
        (
            "AttachmentUnavailable",
            ServerMessage::AttachmentUnavailable {
                attachment: AttachmentId(9),
                reason: AttachmentRefusal::Expired,
            },
        ),
        (
            "ServerRenamed",
            ServerMessage::ServerRenamed {
                name: "Casa".into(),
            },
        ),
        (
            "ServerIconChanged",
            ServerMessage::ServerIconChanged { icon: None },
        ),
        (
            "ScreenShareStarted",
            ServerMessage::ScreenShareStarted {
                voice_room: VoiceRoomId(1),
                person: PersonId(42),
                screen: ScreenId(5),
            },
        ),
        (
            "ScreenShareStopped",
            ServerMessage::ScreenShareStopped {
                voice_room: VoiceRoomId(1),
                screen: ScreenId(5),
            },
        ),
        (
            "KeyFrameRequested",
            ServerMessage::KeyFrameRequested {
                screen: ScreenId(5),
                person: PersonId(42),
            },
        ),
        (
            "ScreenViewers",
            ServerMessage::ScreenViewers {
                tela: ScreenId(5),
                quantos: 2,
            },
        ),
        ("HostUplink", ServerMessage::HostUplink { bps: 2_000_000 }),
        (
            "PersonPresent",
            ServerMessage::PersonPresent {
                profile: perfil(),
                ssrc: Ssrc(99),
            },
        ),
        (
            "PersonGone",
            ServerMessage::PersonGone {
                person: PersonId(42),
            },
        ),
        ("UplinkLoss", ServerMessage::UplinkLoss { fraction: 0.25 }),
        (
            "PersonIconChanged",
            ServerMessage::PersonIconChanged {
                person: PersonId(42),
                icon: None,
            },
        ),
        (
            "PersonRenamed",
            ServerMessage::PersonRenamed {
                person: PersonId(42),
                nickname: "maya".into(),
            },
        ),
        (
            "SirvaTelaPara",
            ServerMessage::SirvaTelaPara {
                screen: ScreenId(5),
                enderecos: vec![],
                impressao: IMPRESSAO.into(),
            },
        ),
        (
            "AssistaTelaPor",
            ServerMessage::AssistaTelaPor {
                screen: ScreenId(5),
                enderecos: vec![],
                impressao: IMPRESSAO.into(),
            },
        ),
        ("ModsExigidos", mods_exigidos()),
        (
            "ModReply",
            ServerMessage::ModReply {
                request: 1,
                part: 0,
                total: 1,
                payload: "{}".into(),
            },
        ),
        (
            "Instancia",
            ServerMessage::Instancia {
                identidade: "0123456789abcdef0123456789abcdef".into(),
            },
        ),
        (
            "VolumeRecusado",
            ServerMessage::VolumeRecusado {
                token: "tok".into(),
                motivo: VolumeRefusal::SemEspera,
            },
        ),
        (
            "MessageRejected",
            ServerMessage::MessageRejected {
                channel: ChannelId(1),
                client_message_id: ClientMessageId(4),
                reason: MessageRefusal::NoSuchChannel,
            },
        ),
        // A razão do rascunho da linha 1: a repetição de uma mensagem que a
        // moderação apagou.
        (
            "MessageRejected.Apagada",
            ServerMessage::MessageRejected {
                channel: ChannelId(1),
                client_message_id: ClientMessageId(4),
                reason: MessageRefusal::Apagada,
            },
        ),
        ("Tocando", ServerMessage::Tocando { prazo_s: 45 }),
        (
            "Membros",
            ServerMessage::Membros {
                membros: vec![Membro {
                    id: PersonId(42),
                    nickname: "maya".into(),
                }],
                fim: true,
            },
        ),
        (
            "MembroNovo",
            ServerMessage::MembroNovo {
                membro: Membro {
                    id: PersonId(43),
                    nickname: "shinji".into(),
                },
            },
        ),
        (
            "MembroBanido",
            ServerMessage::MembroBanido {
                person: PersonId(43),
            },
        ),
        (
            "HashesDoNavegador",
            ServerMessage::HashesDoNavegador {
                janelas: vec![seele_proto::control::JanelaDoNavegador {
                    hash: [0xC3; 32],
                    nao_antes: 1_790_000_000,
                    nao_depois: 1_791_123_200,
                }],
            },
        ),
        (
            "ModAviso",
            ServerMessage::ModAviso {
                mod_id: "seele/mesa".into(),
                canal: Some(ChannelId(1)),
                carga: r#"{"rodada":2}"#.into(),
            },
        ),
        (
            "TemaMudou",
            ServerMessage::TemaMudou {
                tema: Some(seele_proto::control::TemaDoServidor {
                    mod_id: "seele/estilo".into(),
                    valores: r##"{"acento":"#c86b1f"}"##.into(),
                }),
            },
        ),
        // ---- cargos e permissões (ADR 0064) ----
        (
            "QuadroDeCargos",
            ServerMessage::QuadroDeCargos(QuadroDeCargos {
                cargos: vec![
                    Cargo {
                        id: RoleId(5),
                        nome: "Música".into(),
                        posicao: 1,
                        concede: vec![
                            Permissao::Produto(Permission::Speak),
                            Permissao::DeMod(chave_de_mod()),
                        ],
                        restringe: vec![Permissao::Produto(Permission::AttachFile)],
                    },
                    Cargo {
                        id: RoleId(0),
                        nome: "@everyone".into(),
                        posicao: 0,
                        concede: vec![Permissao::Produto(Permission::ReadChannel)],
                        restringe: vec![],
                    },
                ],
                atribuicoes: vec![Atribuicao {
                    pessoa: PersonId(42),
                    cargos: vec![RoleId(5)],
                }],
                proprietario: Some(PersonId(1)),
                de_mods: vec![PermissaoDeModNoQuadro {
                    chave: chave_de_mod(),
                    nome: "Fechar a mesa".into(),
                }],
                revisao: 8,
                dono_declarado: true,
            }),
        ),
        (
            "SuasPermissoes",
            ServerMessage::SuasPermissoes(SuasPermissoes {
                permissoes: vec![Permission::ReadChannel, Permission::Speak],
                de_mods: vec![chave_de_mod()],
                proprietario: false,
                altura: Altura::Cargo(1),
            }),
        ),
        (
            "CargoRecusado",
            ServerMessage::CargoRecusado {
                motivo: RecusaDeCargo::NaoPodeConceder {
                    permissao: Permissao::Produto(Permission::Ban),
                },
            },
        ),
        // O protocolo 12: as plataformas antes da entrada e o túnel de jogo.
        (
            "PlataformasDosMods",
            ServerMessage::PlataformasDosMods {
                mods: vec![PlataformasDoMod {
                    hash: "ab".repeat(32),
                    plataformas: vec![Plataforma::App, Plataforma::Navegador],
                }],
            },
        ),
        (
            "TunelConcedido",
            ServerMessage::TunelConcedido {
                mod_id: "seele/mesa".into(),
                nome: "mc-1".into(),
                protocolo: ProtocoloDeTunel::Udp,
                porta: 19132,
            },
        ),
        (
            "TunelRecusado",
            ServerMessage::TunelRecusado {
                mod_id: "seele/mesa".into(),
                nome: "mc-1".into(),
                motivo: RecusaDeTunel::SemPermissao,
            },
        ),
        (
            "SirvaTunelPara",
            ServerMessage::SirvaTunelPara {
                mod_id: "seele/mesa".into(),
                nome: "mc-1".into(),
                quem: PersonId(42),
                enderecos: vec!["203.0.113.5:41234".parse().unwrap()],
                impressao: IMPRESSAO.into(),
            },
        ),
        (
            "AlcanceTunelPor",
            ServerMessage::AlcanceTunelPor {
                mod_id: "seele/mesa".into(),
                nome: "mc-1".into(),
                quem: PersonId(42),
                enderecos: vec!["198.51.100.7:41234".parse().unwrap()],
                impressao: IMPRESSAO.into(),
            },
        ),
        (
            "TunelEncerrado",
            ServerMessage::TunelEncerrado {
                mod_id: "seele/mesa".into(),
                nome: "mc-1".into(),
                motivo: MotivoDoFimDoTunel::SemPermissao,
            },
        ),
        (
            "TunelRetirado",
            ServerMessage::TunelRetirado {
                mod_id: "seele/mesa".into(),
                nome: "mc-1".into(),
                quem: PersonId(42),
            },
        ),
        (
            "PedidoDeMaquina",
            ServerMessage::PedidoDeMaquina {
                mod_id: "seele/mesa".into(),
                hash: "ab".repeat(32),
                servidor: "mc-1".into(),
                pedido_por: PersonId(42),
                oferta: Box::new(oferta_cheia()),
                papel: PapelDaMaquina::Reserva,
            },
        ),
        (
            "AvisoParaMaquina",
            ServerMessage::AvisoParaMaquina {
                mod_id: "seele/mesa".into(),
                servidor: "mc-1".into(),
                carga: "{\"evento\":\"ola\"}".into(),
            },
        ),
        (
            "MaquinaDispensada",
            ServerMessage::MaquinaDispensada {
                mod_id: "seele/mesa".into(),
                servidor: "mc-1".into(),
                motivo: MotivoDaDispensa::OutroPedido,
            },
        ),
        // O perfil público nativo (0.19, protocolo 12).
        (
            "Perfis",
            ServerMessage::Perfis {
                parte: vec![perfil_publico()],
                ultima: true,
            },
        ),
        ("PerfilMudou", ServerMessage::PerfilMudou(perfil_publico())),
        // A Prisma (SEELE 2.0.3, no 18): ver `GravarPerfil.Prisma`.
        (
            "PerfilMudou.Prisma",
            ServerMessage::PerfilMudou(PerfilPublico {
                efeito: Efeito::Prisma,
                ..perfil_publico()
            }),
        ),
        (
            "PerfilRecusado",
            ServerMessage::PerfilRecusado {
                motivo: RecusaDePerfil::Campos,
                campos: vec![ErroDeCampo {
                    campo: CampoDoPerfil::Bio,
                    motivo: MotivoDoCampo::Longo,
                }],
            },
        ),
        (
            "PendenciaDoPerfil",
            ServerMessage::PendenciaDoPerfil {
                faltou: vec![LadoDoPerfil::Capa],
            },
        ),
        (
            "Banidos",
            ServerMessage::Banidos {
                banidos: vec![
                    Banido {
                        person: PersonId(7),
                        nickname: "kaworu".into(),
                        reason: Some("spam".into()),
                        expires_at: Some(1_800_000_000),
                        issued_by: Some(PersonId(42)),
                    },
                    Banido {
                        person: PersonId(8),
                        nickname: "gendo".into(),
                        reason: None,
                        expires_at: None,
                        issued_by: None,
                    },
                ],
                ultima: true,
            },
        ),
        (
            "TelaPorMidia",
            ServerMessage::TelaPorMidia {
                faixa: 0,
                abertura: [1, 0, 0, 0, 7, 2, 0, 5, 0, 2, 208],
            },
        ),
        (
            "FimDaTelaPorMidia",
            ServerMessage::FimDaTelaPorMidia {
                faixa: 0,
                limpo: false,
            },
        ),
        // O 14: a marca «entrou pela ponte de Maria» (ADR 0074), e a que tira.
        (
            "PelaPonte",
            ServerMessage::PelaPonte {
                pessoa: PersonId(42),
                ponte: Some("Maria".into()),
            },
        ),
        (
            "PelaPonte.SemMarca",
            ServerMessage::PelaPonte {
                pessoa: PersonId(42),
                ponte: None,
            },
        ),
        // O 15: a voz e a tela pela nuvem de quem hospeda.
        (
            "NuvemAberta",
            ServerMessage::NuvemAberta {
                resposta: "v=0".into(),
            },
        ),
        (
            "NuvemPublicada",
            ServerMessage::NuvemPublicada {
                resposta: "v=0".into(),
                remetentes: vec![RemetenteDaFaixa {
                    mid: "1".into(),
                    remetente: 300,
                }],
            },
        ),
        (
            "NuvemAssinar",
            ServerMessage::NuvemAssinar {
                oferta: "v=0".into(),
                faixas: vec![FaixaAssinada {
                    mid: "4".into(),
                    pessoa: PersonId(42),
                    tipo: TipoDeFaixa::Tela,
                    remetente: 300,
                }],
            },
        ),
        (
            "NuvemFechou",
            ServerMessage::NuvemFechou {
                mids: vec!["4".into()],
            },
        ),
        (
            "ChaveDoGrupo",
            ServerMessage::ChaveDoGrupo {
                epoca: 300,
                chave: BytesDaChave([0x33; 32]),
            },
        ),
        ("NuvemLigada", ServerMessage::NuvemLigada),
        (
            "NuvemDesligada",
            ServerMessage::NuvemDesligada {
                motivo: MotivoDaNuvem::Cota,
            },
        ),
        (
            "NuvemDesligada.Falha",
            ServerMessage::NuvemDesligada {
                motivo: MotivoDaNuvem::Falha,
            },
        ),
        (
            "NuvemDesligada.Desligada",
            ServerMessage::NuvemDesligada {
                motivo: MotivoDaNuvem::Desligada,
            },
        ),
        ("NuvemSuaVez", ServerMessage::NuvemSuaVez),
        // O 16 (a 2.0): o servidor cego (ADR 0076).
        (
            "CegoEstado",
            ServerMessage::CegoEstado {
                grupo: seele_proto::cego::Grupo([0x6B; 16]),
                epoca: 2,
            },
        ),
        (
            "CegoChaves",
            ServerMessage::CegoChaves {
                envelopes: vec![envelope_cego()],
            },
        ),
        (
            "CegoGire",
            ServerMessage::CegoGire {
                epoca: 3,
                membros: vec![membro_cego()],
            },
        ),
        (
            "CegoFaltaChave",
            ServerMessage::CegoFaltaChave {
                membro: membro_cego(),
                epocas: vec![1, 2],
            },
        ),
        (
            "CegoEnvelopeDoConvite",
            ServerMessage::CegoEnvelopeDoConvite {
                envelope: vec![0xC0; 12 + 36 + 16],
            },
        ),
        (
            "CegoConviteCriado",
            ServerMessage::CegoConviteCriado {
                token: "ABCD2345".into(),
            },
        ),
        (
            "CegoRemetente",
            ServerMessage::CegoRemetente { remetente: 77 },
        ),
        (
            "CegoRecusado",
            ServerMessage::CegoRecusado {
                motivo: seele_proto::cego::RecusaCega::EpocaFora,
            },
        ),
        // O 17: a lista de quem tem a chave (ADR 0076). 86 é reserva do
        // importador e não é mensagem.
        (
            "CegoLista",
            ServerMessage::CegoLista {
                entradas: vec![
                    seele_proto::quem_tem_a_chave::EntradaDaLista {
                        epoca: 2,
                        para: PersonId(42),
                        registro: Some(registro_cego()),
                    },
                    seele_proto::quem_tem_a_chave::EntradaDaLista {
                        epoca: 2,
                        para: PersonId(43),
                        registro: None,
                    },
                ],
                de_novo: true,
                resposta: false,
            },
        ),
        // O 18: o banner do servidor (SEELE 2.0.2).
        (
            "ServerBannerChanged",
            ServerMessage::ServerBannerChanged {
                banner: Some(ImagemDoPerfil {
                    hash: [0x5B; 32],
                    tipo: TipoDaImagem::Gif,
                    bytes: 480_000,
                }),
            },
        ),
        (
            "ServerBannerChanged.None",
            ServerMessage::ServerBannerChanged { banner: None },
        ),
        // O 18: o uso justo de tráfego (SEELE 2.0.2).
        (
            "TetoDaTela",
            ServerMessage::TetoDaTela {
                altura: 720,
                quadros: 30,
                ate: 1_798_761_600,
            },
        ),
        (
            "TetoDaTela.Livre",
            ServerMessage::TetoDaTela {
                altura: 0,
                quadros: 0,
                ate: 0,
            },
        ),
        // O 18: o selo do perfil (SEELE 2.0.2).
        (
            "SeloDoMembro",
            ServerMessage::SeloDoMembro {
                pessoa: PersonId(3),
                selo: Some(selo_do_perfil()),
            },
        ),
        (
            "SeloDoMembro.None",
            ServerMessage::SeloDoMembro {
                pessoa: PersonId(3),
                selo: None,
            },
        ),
        // O 18: o ícone animado do servidor (SEELE 2.0.2).
        (
            "ServerIconImageChanged",
            ServerMessage::ServerIconImageChanged {
                icone: Some(ImagemDoPerfil {
                    hash: [0x1C; 32],
                    tipo: TipoDaImagem::Gif,
                    bytes: 220_000,
                }),
            },
        ),
        (
            "ServerIconImageChanged.None",
            ServerMessage::ServerIconImageChanged { icone: None },
        ),
        // O 19: o dono muda os MODs à distância (SEELE 2.0.5).
        (
            "ConjuntoDeModsDefinido",
            ServerMessage::ConjuntoDeModsDefinido {
                identidade: "cd".repeat(32),
            },
        ),
        (
            "ConjuntoDeModsRecusado.ConjuntoMudou",
            ServerMessage::ConjuntoDeModsRecusado {
                motivo: RecusaDoConjunto::ConjuntoMudou,
                mod_id: String::new(),
                atual: "cd".repeat(32),
            },
        ),
        (
            "ConjuntoDeModsRecusado.CatalogoForaDoAr",
            ServerMessage::ConjuntoDeModsRecusado {
                motivo: RecusaDoConjunto::CatalogoForaDoAr,
                mod_id: "seele/multiplayer".into(),
                atual: String::new(),
            },
        ),
        // O 20: um lugar na chamada (SEELE 2.0.6).
        (
            "ChamadaNoutroAparelho.Informada",
            ServerMessage::ChamadaNoutroAparelho {
                voice_room: Some(VoiceRoomId(1)),
                aparelho: "app no Mac".into(),
                tirou_esta: false,
            },
        ),
        (
            "ChamadaNoutroAparelho.Tirada",
            ServerMessage::ChamadaNoutroAparelho {
                voice_room: Some(VoiceRoomId(2)),
                aparelho: "navegador".into(),
                tirou_esta: true,
            },
        ),
        (
            "ChamadaNoutroAparelho.Saiu",
            ServerMessage::ChamadaNoutroAparelho {
                voice_room: None,
                aparelho: String::new(),
                tirou_esta: false,
            },
        ),
        // O 20: a aparência pública (ADR 0080).
        (
            "AparenciaPublica",
            ServerMessage::AparenciaPublica {
                aparencia: Some(seele_proto::aparencia_publica::AparenciaPublica {
                    nome: "esquiz0boys".into(),
                    icone: Some(seele_proto::aparencia_publica::IconePublico {
                        hash: [0x11; 32],
                        png: None,
                    }),
                    icone_animado: None,
                    banner: Some(seele_proto::perfil::ImagemDoPerfil {
                        hash: [0x22; 32],
                        tipo: seele_proto::perfil::TipoDaImagem::Gif,
                        bytes: 300_000,
                    }),
                }),
            },
        ),
        (
            "AparenciaPublica.Escondida",
            ServerMessage::AparenciaPublica { aparencia: None },
        ),
        (
            "AparenciaPublicaDefinida",
            ServerMessage::AparenciaPublicaDefinida { publica: true },
        ),
        (
            "MessageRejected.ServidorCego",
            ServerMessage::MessageRejected {
                channel: ChannelId(1),
                client_message_id: ClientMessageId(4),
                reason: MessageRefusal::ServidorCego,
            },
        ),
    ]
}

/// O que viaja fora das duas listas: o enquadramento, a recusa, o datagrama de
/// voz, a abertura de um fluxo de tela, o byte de tipo de cada fluxo e os
/// cabeçalhos de anexo e de volume.
fn cabecalhos() -> Vec<(String, Vec<u8>)> {
    let mut todos = vec![
        (
            "quadro:enquadramento".to_owned(),
            seele_proto::quadro::enquadrar(&[10, 11, 0]).unwrap(),
        ),
        ("recusa:8".to_owned(), recusa_por_versao(8).to_vec()),
        ("recusa:9".to_owned(), recusa_por_versao(9).to_vec()),
        ("recusa:10".to_owned(), recusa_por_versao(10).to_vec()),
    ];

    // As razões de fim da linha 1 que a linha 2 herdou, do ordinal 18 em
    // diante: os bytes de um
    // `Disconnecting` com cada uma, porque é nele que elas viajam.
    for (nome, razao) in [
        ("ChamadaEncerrada", DisconnectReason::ChamadaEncerrada),
        ("NinguemAtendeu", DisconnectReason::NinguemAtendeu),
        ("ChamadaRecusada", DisconnectReason::ChamadaRecusada),
        (
            "ModsDeOutraApi",
            DisconnectReason::ModsDeOutraApi {
                apis: seele_proto::control::mascara_de_apis(&[7]),
            },
        ),
    ] {
        todos.push((
            format!("motivo:{nome}"),
            encode(&ServerMessage::Disconnecting { reason: razao }).unwrap(),
        ));
    }
    // A do 14, com o carimbo em que ela nasceu: só sai a quem negociou o 14.
    let ponte_recusada = ServerMessage::Disconnecting {
        reason: DisconnectReason::PonteRecusada,
    };
    todos.push((
        "motivo:PonteRecusada".to_owned(),
        encode_em(
            seele_proto::vocabulario::desde(&ponte_recusada),
            &ponte_recusada,
        )
        .unwrap(),
    ));

    let mut voz = [0_u8; seele_proto::HEADER_LEN + 2];
    let len = MediaHeader {
        ssrc: 0xDEAD_BEEF,
        seq: 0x1234,
        timestamp: 0x0009_6000,
    }
    .encode_datagram(&[0xFC, 0xFF], &mut voz)
    .unwrap();
    todos.push(("datagrama:voz".to_owned(), voz[..len].to_vec()));

    let mut tela = [0_u8; seele_proto::screen::SCREEN_HEADER_LEN];
    ScreenHeader {
        version: SCREEN_HEADER_VERSION,
        screen: ScreenId(5),
        source: ScreenSource::Monitor,
        codec: ScreenCodec::H264Baseline,
        width: 1920,
        height: 1080,
    }
    .encode(&mut tela)
    .unwrap();
    todos.push(("fluxo:abertura-de-tela".to_owned(), tela.to_vec()));

    // Os quadros que seguem a abertura, um de cada tipo: o cabeçalho de cinco
    // bytes e um corpo curto (o começo de uma NAL H.264, ou dois bytes de
    // Opus). É o que o servidor, o desktop e o celular leem igual.
    for (nome, tipo, corpo) in [
        ("comum", TipoDeQuadro::Comum, &[0, 0, 0, 1, 0x41][..]),
        ("chave", TipoDeQuadro::Chave, &[0, 0, 0, 1, 0x65][..]),
        ("som", TipoDeQuadro::Som, &[0xFC, 0xFF][..]),
    ] {
        let mut quadro = cabecalho_de_quadro(tipo, u32::try_from(corpo.len()).unwrap()).to_vec();
        quadro.extend_from_slice(corpo);
        todos.push((format!("fluxo:quadro-de-tela:{nome}"), quadro));
    }

    for (nome, tipo) in [
        ("anexo", StreamType::Attachment),
        ("tela", StreamType::Screen),
        ("volume-de-mod", StreamType::ModVolume),
    ] {
        todos.push((format!("fluxo:tipo:{nome}"), vec![tipo.byte()]));
    }

    todos.push((
        "fluxo:cabecalho-de-anexo".to_owned(),
        encode(&seele_proto::attachment::AttachmentHeader {
            channel: ChannelId(1),
            client_message_id: ClientMessageId(4),
            body: "segue".into(),
            replies_to: None,
            file_name: "foto.png".into(),
            declared_type: "image/png".into(),
            declared_len: 1_024,
            content_hash: [0x5A; 32],
        })
        .unwrap(),
    ));
    todos.push((
        "fluxo:entrega-de-anexo".to_owned(),
        encode(&seele_proto::attachment::AttachmentDelivery {
            attachment: AttachmentId(9),
            byte_size: 1_024,
            content_hash: [0x5A; 32],
        })
        .unwrap(),
    ));
    todos.push((
        "fluxo:cabecalho-de-volume".to_owned(),
        encode(&VolumeHeader {
            mod_id: "autor/nome".into(),
            token: "tok".into(),
        })
        .unwrap(),
    ));
    todos.push((
        "fluxo:pedido-de-imagem".to_owned(),
        encode(&PedidoDeImagem::Ler {
            mod_id: "autor/nome".into(),
            channel: ChannelId(1),
            payload: "{}".into(),
        })
        .unwrap(),
    ));
    // O túnel (12): a primeira mensagem de todo canal `t` e `j`, e o que corre
    // no canal de controle de um túnel UDP.
    todos.push((
        "tunel:abertura-tcp".to_owned(),
        encode_em(
            12,
            &AberturaDeTunel {
                mod_id: "seele/mesa".into(),
                nome: "mc-1".into(),
                fluxo: 1,
                tipo: TipoDeCanalDeTunel::Tcp,
                de: None,
            },
        )
        .unwrap(),
    ));
    todos.push((
        "tunel:abertura-udp-pela-estrela".to_owned(),
        encode_em(
            12,
            &AberturaDeTunel {
                mod_id: "seele/mesa".into(),
                nome: "mc-1".into(),
                fluxo: 7,
                tipo: TipoDeCanalDeTunel::Udp,
                de: Some(PersonId(42)),
            },
        )
        .unwrap(),
    ));
    todos.push((
        "tunel:ping".to_owned(),
        encode_em(12, &SinalDeTunel::Ping { n: 3 }).unwrap(),
    ));
    todos.push((
        "fluxo:pedido-de-imagem:enviar-ao-perfil".to_owned(),
        encode(&PedidoDeImagem::EnviarAoPerfil {
            lado: LadoDoPerfil::Foto,
            bytes: 2_048,
        })
        .unwrap(),
    ));
    todos.push((
        "fluxo:pedido-de-imagem:ler-do-perfil".to_owned(),
        encode(&PedidoDeImagem::LerDoPerfil {
            pessoa: PersonId(42),
            lado: LadoDoPerfil::Capa,
            hash: [0xab; 32],
        })
        .unwrap(),
    ));
    // O 18: o banner do servidor, pelo fluxo de imagem.
    todos.push((
        "fluxo:pedido-de-imagem:enviar-ao-banner".to_owned(),
        encode(&PedidoDeImagem::EnviarAoBanner { bytes: 300_000 }).unwrap(),
    ));
    todos.push((
        "fluxo:pedido-de-imagem:ler-do-banner".to_owned(),
        encode(&PedidoDeImagem::LerDoBanner { hash: [0x5B; 32] }).unwrap(),
    ));
    // O 18: o ícone animado do servidor, pelo mesmo fluxo.
    todos.push((
        "fluxo:pedido-de-imagem:enviar-ao-icone".to_owned(),
        encode(&PedidoDeImagem::EnviarAoIcone {
            png: [0x2D; 32],
            bytes: 220_000,
        })
        .unwrap(),
    ));
    todos.push((
        "fluxo:pedido-de-imagem:ler-do-icone".to_owned(),
        encode(&PedidoDeImagem::LerDoIcone { hash: [0x1C; 32] }).unwrap(),
    ));
    todos.push((
        "fluxo:resposta-de-imagem".to_owned(),
        encode(&RespostaDeImagem {
            erro: None,
            bytes: 1_024,
        })
        .unwrap(),
    ));

    // A câmera (protocolo 13): a mesma abertura, com a fonte no código 2. No
    // fim da lista, porque o arquivo está congelado e só cresce para baixo.
    let mut camera = [0_u8; seele_proto::screen::SCREEN_HEADER_LEN];
    ScreenHeader {
        version: SCREEN_HEADER_VERSION,
        screen: ScreenId(5),
        source: ScreenSource::Camera,
        codec: ScreenCodec::H264Baseline,
        width: 1280,
        height: 720,
    }
    .encode(&mut camera)
    .unwrap();
    todos.push(("fluxo:abertura-de-tela:camera".to_owned(), camera.to_vec()));
    todos
}

/// O carimbo de um exemplar: o número em que a variante nasceu, ou o 18
/// para os que levam a Prisma (`seele_proto::perfil::DESDE_A_PRISMA`), que é
/// um valor novo dentro de uma variante velha e, abaixo dele, sairia Aurora.
fn carimbo(nome: &str, desde: u8) -> u8 {
    if nome.ends_with(".Prisma") {
        seele_proto::perfil::DESDE_A_PRISMA
    } else {
        desde.max(10)
    }
}

fn exemplares() -> Vec<(String, Vec<u8>)> {
    let mut todos = Vec::new();
    for (nome, mensagem) in clientes() {
        // Como os servidores: com o carimbo do número em que a variante nasceu,
        // que para os verbos do 12 não é o 10.
        todos.push((
            format!("cliente:{nome}"),
            encode_em(
                carimbo(nome, seele_proto::vocabulario::desde_do_cliente(&mensagem)),
                &mensagem,
            )
            .unwrap(),
        ));
    }
    for (nome, mensagem) in servidores() {
        todos.push((
            format!("servidor:{nome}"),
            encode_em(
                carimbo(nome, seele_proto::vocabulario::desde(&mensagem)),
                &mensagem,
            )
            .unwrap(),
        ));
    }
    todos.extend(cabecalhos());
    todos
}

/// O ordinal que o postcard escreveu: o byte 1, porque toda lista de cima cabe
/// num byte de varint (menos de 128 variantes).
fn ordinais(quadros: &[(String, Vec<u8>)], prefixo: &str) -> BTreeSet<u32> {
    quadros
        .iter()
        .filter(|(nome, _)| nome.starts_with(prefixo))
        .map(|(_, bytes)| u32::from(bytes[1]))
        .collect()
}

/// **Toda variante das duas listas tem um exemplar**, e o nome dele é o da
/// variante. Uma variante nova sem exemplar reprova aqui, dizendo qual.
///
/// Um exemplar a mais para a mesma variante, que prende a forma de um motivo
/// aninhado, leva o nome da variante, um ponto e o nome do motivo
/// (`Alert.PedidoRecusado`): é a parte antes do ponto que tem de bater.
#[test]
fn toda_variante_das_listas_de_cima_tem_um_exemplar() {
    let todos = exemplares();
    let listas = [
        (
            "cliente:",
            ClientMessage::CONHECIDAS,
            seele_proto::vocabulario::variantes::<ClientMessage>().unwrap(),
            ClientMessage::RESERVADAS,
        ),
        (
            "servidor:",
            ServerMessage::CONHECIDAS,
            seele_proto::vocabulario::variantes::<ServerMessage>().unwrap(),
            ServerMessage::RESERVADAS,
        ),
    ];
    for (prefixo, conhecidas, nomes, reservadas) in listas {
        let tem = ordinais(&todos, prefixo);
        let faltam: Vec<&str> = (0..conhecidas)
            .filter(|ordinal| !tem.contains(ordinal) && !reservadas.contains(ordinal))
            .map(|ordinal| nomes[ordinal as usize])
            .collect();
        assert!(faltam.is_empty(), "sem exemplar em {prefixo} {faltam:?}");

        // E o nome de cada exemplar é o da variante no ordinal que ele ocupa:
        // um exemplar com o nome trocado prenderia os bytes certos sob o nome
        // errado.
        for (nome, bytes) in todos.iter().filter(|(n, _)| n.starts_with(prefixo)) {
            let variante = nomes[usize::from(bytes[1])];
            assert_eq!(
                nome[prefixo.len()..].split('.').next().unwrap_or_default(),
                variante,
                "o exemplar {nome} está no ordinal de {variante}"
            );
        }
    }
}

#[test]
fn o_fio_bate_com_os_bytes_ouro() {
    let caminho = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(ARQUIVO);
    let gerado = exemplares();
    let lido = std::fs::read_to_string(&caminho).unwrap_or_default();
    let congelado = lido.lines().next() == Some("# estado: congelado");
    let guardado: Vec<(String, String)> = lido
        .lines()
        .filter(|linha| !linha.starts_with('#'))
        .filter_map(|linha| linha.split_once('\t'))
        .map(|(nome, bytes)| (nome.to_owned(), bytes.to_owned()))
        .collect();

    if std::env::var_os("SEELE_REGERAR_FIO").is_some() {
        let mudaram: Vec<&str> = guardado
            .iter()
            .filter(|(nome, bytes)| {
                gerado
                    .iter()
                    .any(|(outro, novos)| outro == nome && hex(novos) != *bytes)
            })
            .map(|(nome, _)| nome.as_str())
            .collect();
        assert!(
            !congelado || mudaram.is_empty(),
            "o fio está congelado (ADR 0058) e estes quadros mudaram de bytes: {mudaram:?}"
        );
        let sumiram: Vec<&str> = guardado
            .iter()
            .filter(|(nome, _)| !gerado.iter().any(|(outro, _)| outro == nome))
            .map(|(nome, _)| nome.as_str())
            .collect();
        assert!(
            !congelado || sumiram.is_empty(),
            "o fio está congelado (ADR 0058) e estes quadros sumiram: {sumiram:?}"
        );
        std::fs::write(&caminho, texto_regerado(congelado, &gerado)).unwrap();
        return;
    }

    let diferentes: Vec<&str> = gerado
        .iter()
        .filter(|(nome, bytes)| {
            guardado
                .iter()
                .find(|(outro, _)| outro == nome)
                .map(|(_, guardados)| guardados.as_str())
                != Some(hex(bytes).as_str())
        })
        .map(|(nome, _)| nome.as_str())
        .collect();
    let sumiram: Vec<&str> = guardado
        .iter()
        .filter(|(nome, _)| !gerado.iter().any(|(outro, _)| outro == nome))
        .map(|(nome, _)| nome.as_str())
        .collect();
    let novo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(NOVO);
    if diferentes.is_empty() && sumiram.is_empty() {
        let _ = std::fs::remove_file(&novo);
        return;
    }
    std::fs::write(&novo, texto_regerado(congelado, &gerado)).unwrap();
    panic!(
        "estes quadros não batem com {ARQUIVO}: {diferentes:?}, e estes sumiram do código: \
         {sumiram:?}. O que o código gera está em {NOVO}. Se o fio mudou de propósito e o \
         estado é rascunho, leia o diff entre os dois e troque um pelo outro. Se o estado é \
         congelado, a mudança quebra a linha 2 (ADR 0058, ADR 0063)."
    );
}

/// O arquivo inteiro, como o código o gera, com o cabeçalho que já tinha.
fn texto_regerado(congelado: bool, gerado: &[(String, Vec<u8>)]) -> String {
    let cabeca = if congelado {
        "# estado: congelado"
    } else {
        "# estado: rascunho"
    };
    let corpo: String = gerado
        .iter()
        .map(|(nome, bytes)| format!("{nome}\t{}\n", hex(bytes)))
        .collect();
    format!("{cabeca}\n{corpo}")
}

/// **Os enums que viajam dentro das mensagens não mudam de ordem.**
///
/// Até a 0.15 nenhum deles tinha guarda (análise de 22/09, §3.2): o guarda dos
/// ordinais de `control.rs` só conta as duas listas de cima. Uma razão de
/// `Disconnecting` reordenada faria um par ler «banido» onde o servidor disse
/// «expulso», sem erro nenhum.
///
/// Acrescentar no fim é permitido numa 1.x, mas só com o portão de quem manda
/// (`session::entende_a_mensagem`): a variante nova só sai para quem a
/// entende. Por isso o acréscimo também reprova aqui — ele tem de ser decidido,
/// e não escorregar.
#[test]
fn os_enums_aninhados_nao_mudam_de_ordem() {
    use seele_proto::vocabulario::variantes;

    /// O nome do enum, a lista que o `serde` dá e a lista presa aqui.
    type Caso = (
        &'static str,
        Option<&'static [&'static str]>,
        &'static [&'static str],
    );

    let casos: [Caso; 30] = [
        // A moldura e o selo do perfil: a Prisma (ordinal 4) e o Beta tester
        // (ordinal 2) entram no 18 da 2.0.3, só no fim.
        (
            "Efeito",
            variantes::<Efeito>(),
            &["Nenhum", "Aurora", "Brilho", "Pulso", "Prisma"],
        ),
        (
            "TipoDoSelo",
            variantes::<seele_proto::selo_do_perfil::TipoDoSelo>(),
            &["Premium", "PremiumBeta", "Beta"],
        ),
        // O 15 (a voz e a tela pela nuvem): os dois nasceram com ele.
        (
            "TipoDeFaixa",
            variantes::<TipoDeFaixa>(),
            &["Voz", "Tela", "Camera", "SomDaTela"],
        ),
        (
            "MotivoDaNuvem",
            variantes::<MotivoDaNuvem>(),
            &["Cota", "Falha", "Desligada"],
        ),
        (
            "DisconnectReason",
            variantes::<DisconnectReason>(),
            &[
                "Incompatible",
                "CredentialRejected",
                "HandshakeTimeout",
                "Kicked",
                "Banned",
                "ServerFull",
                "ScheduledMaintenance",
                "ServerShuttingDown",
                "Timeout",
                "ProtocolViolation",
                "RateLimited",
                "FellBehind",
                "AdmissionPending",
                "AdmissionDenied",
                "NicknameTaken",
                "ModsRecusados",
                "ModsMudaram",
                "ModsIndisponiveis",
                "ChamadaEncerrada",
                "NinguemAtendeu",
                "ChamadaRecusada",
                "ModsDeOutraApi",
                "PonteRecusada",
            ],
        ),
        (
            "AlertReason",
            variantes::<AlertReason>(),
            &[
                "Mentioned",
                "SubsystemChanged",
                "SyncDegraded",
                "VoiceRoomEntryRefused",
                "PermissionDenied",
                "VoiceRoomFull",
                "OperatorNotice",
                "RateLimited",
                "MovedByOperator",
                "VoiceRoomDeleted",
                "ChannelDeleted",
                "LastVoiceRoom",
                "ScreenShareTaken",
                "ScreenShareOverHostUplink",
                "VoiceRoomOverHostUplink",
                "RetencaoApagouHistorico",
                "PedidoRecusado",
            ],
        ),
        (
            "CausaDaRecusa",
            variantes::<CausaDaRecusa>(),
            &["NaoExiste", "NomeTomado", "FalhaDoServidor"],
        ),
        (
            "AlertSeverity",
            variantes::<AlertSeverity>(),
            &["Info", "Warning", "Critical"],
        ),
        (
            "MessageRefusal",
            variantes::<MessageRefusal>(),
            &[
                "PermissionDenied",
                "NoSuchChannel",
                "TooLong",
                "StorageFailed",
                "Apagada",
                "ServidorCego",
            ],
        ),
        (
            "AttachmentRefusal",
            variantes::<AttachmentRefusal>(),
            &[
                "NotAllowed",
                "TooLarge",
                "NoRoom",
                "SizeMismatch",
                "HashDidNotMatch",
                "RateLimited",
                "Unavailable",
                "NotFound",
                "Expired",
                "Malformed",
            ],
        ),
        (
            "AttachmentState",
            variantes::<AttachmentState>(),
            &["Available", "Expired"],
        ),
        (
            "MotivoDeFalhaDePar",
            variantes::<MotivoDeFalhaDePar>(),
            &[
                "NaoAlcancou",
                "ImpressaoNaoBate",
                "CaiuNoMeio",
                "ParouDeMandar",
                "NaoFuiAceito",
            ],
        ),
        (
            "Permission",
            variantes::<Permission>(),
            &[
                "ViewVoiceRoom",
                "EnterVoiceRoom",
                "Speak",
                "ReadChannel",
                "WriteChannel",
                "RemoveMessage",
                "MovePerson",
                "Kick",
                "Ban",
                "ManageVoiceRooms",
                "ManageRoles",
                "AdministerServer",
                "AttachFile",
                "ShareScreen",
                "Administrator",
            ],
        ),
        ("Permissao", variantes::<Permissao>(), &["Produto", "DeMod"]),
        ("Altura", variantes::<Altura>(), &["Cargo", "Proprietario"]),
        (
            "RecusaDeCargo",
            variantes::<RecusaDeCargo>(),
            &[
                "SemPermissao",
                "CargoAcimaDeVoce",
                "PessoaAcimaDeVoce",
                "Proprietario",
                "NaoPodeConceder",
                "AtingeQuemEstaAcima",
                "GanhoAlemDaSuaAutoridade",
                "PermissaoDesconhecida",
                "CargoNaoExiste",
                "PessoaNaoExiste",
                "CargoProtegido",
                "NomeInvalido",
                "NomeTomado",
                "LimiteDeCargos",
                "PosicaoInvalida",
                "QuadroCheio",
                "FalhaDoServidor",
                "RevisaoVelha",
            ],
        ),
        (
            "RecusaDeAcaoDeMod",
            variantes::<RecusaDeAcaoDeMod>(),
            &["NaoDeclarada", "SemPermissao"],
        ),
        (
            "Presence",
            variantes::<Presence>(),
            &["Available", "Away", "DoNotDisturb"],
        ),
        (
            "Subsystem",
            variantes::<Subsystem>(),
            &["Permissions", "Media", "Persistence"],
        ),
        (
            "SubsystemHealth",
            variantes::<SubsystemHealth>(),
            &["Nominal", "Degraded", "Failed"],
        ),
        (
            "VolumeRefusal",
            variantes::<VolumeRefusal>(),
            &["SemEspera", "TipoRecusado", "NaoGravei", "Incompleto"],
        ),
        (
            "ProtocoloDeTunel",
            variantes::<ProtocoloDeTunel>(),
            &["Tcp", "Udp"],
        ),
        (
            "RecusaDeTunel",
            variantes::<RecusaDeTunel>(),
            &[
                "NaoExiste",
                "SemPermissao",
                "AcaoNaoDeclarada",
                "ModSemPorta",
                "NomeTomado",
                "MaquinaSaiu",
                "TuneisDemais",
                "CanaisEsgotados",
                "ServidorAntigo",
                "PortaLocalOcupada",
                "SemResposta",
                "ForaDoAceite",
            ],
        ),
        (
            "AlgoritmoDeHash",
            variantes::<AlgoritmoDeHash>(),
            &["Sha1", "Sha256", "Sha512"],
        ),
        (
            "MotivoDaRecusaDeMaquina",
            variantes::<MotivoDaRecusaDeMaquina>(),
            &[
                "PeloDono",
                "SemTela",
                "SoNoApp",
                "PacoteDiferente",
                "OfertaInvalida",
            ],
        ),
        (
            "MotivoDaParadaDeMaquina",
            variantes::<MotivoDaParadaDeMaquina>(),
            &["PeloDono", "Revogada", "AppFechou", "MetadeFalhou"],
        ),
        (
            "MotivoDaDispensa",
            variantes::<MotivoDaDispensa>(),
            &["ModDesligado", "OutroPedido", "SemAceite"],
        ),
        (
            "MotivoDoFimDoTunel",
            variantes::<MotivoDoFimDoTunel>(),
            &[
                "MaquinaParou",
                "MaquinaSaiu",
                "ModDesligado",
                "SemPermissao",
                "PessoaSaiu",
                "AnfitriaoCaiu",
            ],
        ),
        (
            "TipoDeCanalDeTunel",
            variantes::<TipoDeCanalDeTunel>(),
            &["Tcp", "Udp", "Controle"],
        ),
        (
            "RecusaCega",
            variantes::<seele_proto::cego::RecusaCega>(),
            &[
                "EpocaFora",
                "SemPermissao",
                "EnvelopeInvalido",
                "FalhaDoServidor",
                "NaoECego",
            ],
        ),
    ];
    let mut errados = Vec::new();
    for (nome, do_serde, preso) in casos {
        let do_serde = do_serde.unwrap_or_else(|| panic!("{nome} deixou de ser enum"));
        if do_serde != preso {
            errados.push(format!("{nome}: {do_serde:?}"));
        }
    }
    assert!(
        errados.is_empty(),
        "estes enums mudaram — leia o ADR 0058 antes de mexer:\n{}",
        errados.join("\n")
    );

    // O `Incompatible` no ordinal 0 é congelado para sempre (ADR 0058): é por
    // ele que toda build, desde a 0.11, lê a recusa de outra linha.
    assert_eq!(
        variantes::<DisconnectReason>().unwrap()[0],
        "Incompatible",
        "o Incompatible saiu do ordinal 0, congelado pelo ADR 0058"
    );
}

/// Os códigos de um byte da abertura de tela e do tipo de fluxo, que não
/// passam pelo `serde` e por isso não estão no teste acima.
#[test]
fn os_codigos_de_um_byte_nao_mudam() {
    assert_eq!(ScreenSource::Monitor.code(), 0);
    assert_eq!(ScreenSource::Window.code(), 1);
    assert_eq!(ScreenSource::Camera.code(), 2);
    assert_eq!(ScreenCodec::H264Baseline.code(), 0);
    assert_eq!(StreamType::Attachment.byte(), 1);
    assert_eq!(StreamType::Screen.byte(), 2);
    assert_eq!(StreamType::ModVolume.byte(), 3);
    assert_eq!(TipoDeQuadro::Comum.byte(), 0);
    assert_eq!(TipoDeQuadro::Chave.byte(), 1);
    assert_eq!(TipoDeQuadro::Som.byte(), 2);
}

/// **Os quadros de tela do ouro voltam inteiros pelo leitor.** O teste de cima
/// prende o que se escreve; este prende o que se lê, com os bytes do arquivo:
/// a abertura e os três quadros, emendados como num fluxo, saem na ordem e com
/// o corpo de cada um.
#[test]
fn os_quadros_de_tela_do_ouro_voltam_pelo_leitor() {
    let caminho = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(ARQUIVO);
    let lido = std::fs::read_to_string(&caminho).unwrap();
    let de = |nome: &str| -> Vec<u8> {
        let hex = lido
            .lines()
            .find_map(|linha| linha.strip_prefix(&format!("{nome}\t")))
            .unwrap_or_else(|| panic!("o ouro não tem {nome}"));
        (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect()
    };
    let mut fluxo = de("fluxo:abertura-de-tela");
    for nome in ["comum", "chave", "som"] {
        fluxo.extend(de(&format!("fluxo:quadro-de-tela:{nome}")));
    }
    let mut leitor = LeitorDeTela::novo();
    leitor.empurrar(&fluxo).unwrap();
    let saiu: Vec<LidoDaTela> = std::iter::from_fn(|| leitor.proximo()).collect();
    assert!(matches!(saiu.first(), Some(LidoDaTela::Abertura(_))));
    let quadros: Vec<(TipoDeQuadro, Vec<u8>)> = saiu
        .into_iter()
        .filter_map(|l| match l {
            LidoDaTela::Quadro { tipo, bytes } => Some((tipo, bytes)),
            LidoDaTela::Abertura(_) => None,
        })
        .collect();
    assert_eq!(
        quadros,
        vec![
            (TipoDeQuadro::Comum, vec![0, 0, 0, 1, 0x41]),
            (TipoDeQuadro::Chave, vec![0, 0, 0, 1, 0x65]),
            (TipoDeQuadro::Som, vec![0xFC, 0xFF]),
        ]
    );
}

/// **As reservas do importador (74–77 do cliente, 86 do servidor) não são
/// mensagens** (ADR 0077, protocolo 17): ocupam o ordinal para o 78 e o 87
/// existirem, e quem as recebe recusa. O `encode` não as escreve, o `decode`
/// as recusa com `Reservado`, e a leitura da lista de cima as pula como
/// desconhecidas, como um par 16 fazia.
#[test]
fn as_reservas_nao_sao_mensagens() {
    use seele_proto::control::{decode, decode_da_lista, ControlError, Lido};
    for ordinal in ClientMessage::RESERVADAS {
        let quadro = [17_u8, u8::try_from(*ordinal).unwrap()];
        assert_eq!(
            decode::<ClientMessage>(&quadro),
            Err(ControlError::Reservado),
            "cliente {ordinal}"
        );
        assert_eq!(
            decode_da_lista::<ClientMessage>(&quadro),
            Ok(Lido::Desconhecida { ordinal: *ordinal })
        );
    }
    for ordinal in ServerMessage::RESERVADAS {
        let quadro = [17_u8, u8::try_from(*ordinal).unwrap()];
        assert_eq!(
            decode::<ServerMessage>(&quadro),
            Err(ControlError::Reservado),
            "servidor {ordinal}"
        );
        assert_eq!(
            decode_da_lista::<ServerMessage>(&quadro),
            Ok(Lido::Desconhecida { ordinal: *ordinal })
        );
    }
    assert_eq!(
        encode_em(17, &ClientMessage::ReservadoAoImportador74),
        Err(ControlError::Reservado)
    );
    assert_eq!(
        encode_em(17, &ServerMessage::ReservadoAoImportador86),
        Err(ControlError::Reservado)
    );
    // E as novas: 78 e 87.
    assert_eq!(
        u32::try_from(
            seele_proto::vocabulario::variantes::<ClientMessage>()
                .unwrap()
                .iter()
                .position(|n| *n == "CegoRegistrar")
                .unwrap()
        )
        .unwrap(),
        78
    );
    assert_eq!(
        u32::try_from(
            seele_proto::vocabulario::variantes::<ServerMessage>()
                .unwrap()
                .iter()
                .position(|n| *n == "CegoLista")
                .unwrap()
        )
        .unwrap(),
        87
    );
}

/// **O banner do servidor entra no 18** (SEELE 2.0.2): o `RemoveServerBanner` no
/// ordinal 79 do cliente e o `ServerBannerChanged` no 88 do servidor, logo
/// depois dos do 17, e as reservas do importador continuam onde estavam.
#[test]
fn o_banner_entra_no_18_nos_proximos_ordinais() {
    let posicao = |nomes: &[&str], nome: &str| nomes.iter().position(|n| *n == nome).unwrap();
    let do_cliente = seele_proto::vocabulario::variantes::<ClientMessage>().unwrap();
    let do_servidor = seele_proto::vocabulario::variantes::<ServerMessage>().unwrap();
    assert_eq!(posicao(do_cliente, "RemoveServerBanner"), 79);
    assert_eq!(posicao(do_servidor, "ServerBannerChanged"), 88);
    assert_eq!(ClientMessage::RESERVADAS, &[74, 75, 76, 77]);
    assert_eq!(ServerMessage::RESERVADAS, &[86]);
    const { assert!(seele_proto::version::PROTOCOL_VERSION >= 18) };
}

/// **O teto da tela do uso justo entra no 18** (SEELE 2.0.2), de carona no
/// número ainda não publicado: o `TetoDaTela` no ordinal 89 do servidor, logo
/// depois do banner. Nenhuma variante nova no cliente.
#[test]
fn o_teto_da_tela_entra_no_18_depois_do_banner() {
    let posicao = |nomes: &[&str], nome: &str| nomes.iter().position(|n| *n == nome).unwrap();
    let do_cliente = seele_proto::vocabulario::variantes::<ClientMessage>().unwrap();
    let do_servidor = seele_proto::vocabulario::variantes::<ServerMessage>().unwrap();
    assert_eq!(posicao(do_servidor, "TetoDaTela"), 89);
    assert_eq!(posicao(do_cliente, "RemoveServerBanner"), 79);
    const { assert!(seele_proto::version::PROTOCOL_VERSION >= 18) };
}

/// **O selo do perfil entra no 18** (SEELE 2.0.2), também de carona no número
/// ainda não publicado: o `PublicarSelo` no ordinal 80 do cliente, logo depois
/// do banner, e o `SeloDoMembro` no 90 do servidor, logo depois do teto da
/// tela. São os últimos de cada lista.
#[test]
fn o_selo_do_perfil_entra_no_18_no_fim_das_listas() {
    let posicao = |nomes: &[&str], nome: &str| nomes.iter().position(|n| *n == nome).unwrap();
    let do_cliente = seele_proto::vocabulario::variantes::<ClientMessage>().unwrap();
    let do_servidor = seele_proto::vocabulario::variantes::<ServerMessage>().unwrap();
    assert_eq!(posicao(do_cliente, "PublicarSelo"), 80);
    assert_eq!(posicao(do_servidor, "SeloDoMembro"), 90);
    assert!(do_cliente.len() >= 81);
    const { assert!(seele_proto::version::PROTOCOL_VERSION >= 18) };
}

/// **O ícone animado do servidor entra no 18** (SEELE 2.0.2), de carona no
/// número ainda não publicado: o `ServerIconImageChanged` no ordinal 91 do
/// servidor, logo depois do selo. O cliente não ganha verbo: pôr é um envio
/// pelo fluxo (`EnviarAoIcone`), e tirar é o `SetServerIcon` de sempre.
#[test]
fn o_icone_animado_entra_no_18_no_fim_da_lista_do_servidor() {
    let posicao = |nomes: &[&str], nome: &str| nomes.iter().position(|n| *n == nome).unwrap();
    let do_cliente = seele_proto::vocabulario::variantes::<ClientMessage>().unwrap();
    let do_servidor = seele_proto::vocabulario::variantes::<ServerMessage>().unwrap();
    assert_eq!(posicao(do_servidor, "ServerIconImageChanged"), 91);
    assert!(do_servidor.len() >= 92);
    assert!(do_cliente.len() >= 81);
    const { assert!(seele_proto::version::PROTOCOL_VERSION >= 18) };
}

/// **O dono muda os MODs à distância no 19** (SEELE 2.0.5): o
/// `DefinirConjuntoDeMods` no ordinal 81 do cliente e as duas respostas no 92 e
/// 93 do servidor, logo depois das do 18. O 18 já foi publicado (2.0.3 e
/// 2.0.4), e por isso nada disto pegou carona nele.
#[test]
fn o_conjunto_a_distancia_entra_no_19_no_fim_das_listas() {
    let posicao = |nomes: &[&str], nome: &str| nomes.iter().position(|n| *n == nome).unwrap();
    let do_cliente = seele_proto::vocabulario::variantes::<ClientMessage>().unwrap();
    let do_servidor = seele_proto::vocabulario::variantes::<ServerMessage>().unwrap();
    assert_eq!(posicao(do_cliente, "DefinirConjuntoDeMods"), 81);
    assert_eq!(posicao(do_servidor, "ConjuntoDeModsDefinido"), 92);
    assert_eq!(posicao(do_servidor, "ConjuntoDeModsRecusado"), 93);
    const { assert!(seele_proto::version::PROTOCOL_VERSION >= 19) };
}

/// **A aparência pública entra no 20** (ADR 0080): o `PedirAparencia` e o
/// `DefinirAparenciaPublica` nos ordinais 82 e 83 do cliente, a
/// `AparenciaPublica` e a `AparenciaPublicaDefinida` nos 95 e 96 do servidor.
/// O 94 é o `ChamadaNoutroAparelho` (um lugar na chamada), que divide o 20
/// numa tabela só.
#[test]
fn a_aparencia_publica_entra_no_20_no_fim_das_listas() {
    let posicao = |nomes: &[&str], nome: &str| nomes.iter().position(|n| *n == nome).unwrap();
    let do_cliente = seele_proto::vocabulario::variantes::<ClientMessage>().unwrap();
    let do_servidor = seele_proto::vocabulario::variantes::<ServerMessage>().unwrap();
    assert_eq!(posicao(do_cliente, "PedirAparencia"), 82);
    assert_eq!(posicao(do_cliente, "DefinirAparenciaPublica"), 83);
    assert_eq!(posicao(do_servidor, "ChamadaNoutroAparelho"), 94);
    assert_eq!(posicao(do_servidor, "AparenciaPublica"), 95);
    assert_eq!(posicao(do_servidor, "AparenciaPublicaDefinida"), 96);
    assert_eq!(do_cliente.len(), 84);
    assert_eq!(do_servidor.len(), 97);
    assert_eq!(ClientMessage::RESERVADAS, &[74, 75, 76, 77]);
    assert_eq!(ServerMessage::RESERVADAS, &[86]);
    assert_eq!(seele_proto::version::PROTOCOL_VERSION, 20);
}

/// **Um servidor 19 recusa o pedido de aparência, e é assim que o app sabe.**
/// O quadro sai carimbado com a mínima da linha (10), como o `Hello`: um
/// servidor 19 passa o carimbo e não conhece o ordinal 82, então o `decode`
/// dele falha (e ele responde `ProtocolViolation`, no mesmo carimbo). A
/// escolha do dono só vai a quem negociou o 20.
#[test]
fn o_19_nao_le_o_pedido_de_aparencia() {
    use seele_proto::vocabulario::{desde, desde_do_cliente};
    let pedido = ClientMessage::PedirAparencia {
        faixa: seele_proto::version::Faixa {
            minima: 10,
            maxima: 20,
        },
        ja_tem: vec![],
    };
    let quadro = encode_em(10, &pedido).unwrap();
    assert_eq!(quadro[0], 10);
    assert_eq!(quadro[1], 82, "o ordinal que um servidor 19 não tem");
    assert_eq!(desde_do_cliente(&pedido), 20);
    assert_eq!(
        desde(&ServerMessage::AparenciaPublicaDefinida { publica: true }),
        20
    );
}

/// **Um lugar na chamada no 20** (SEELE 2.0.6): o `ChamadaNoutroAparelho` no
/// ordinal 94 do servidor, logo depois das do 19. O 19 já foi publicado
/// (2.0.5), e por isso ele não pegou carona nele. O cliente não ganhou verbo:
/// entrar na chamada por outro aparelho continua sendo o `EnterVoiceRoom` de
/// sempre.
#[test]
fn a_chamada_noutro_aparelho_entra_no_20_no_fim_da_lista_do_servidor() {
    let posicao = |nomes: &[&str], nome: &str| nomes.iter().position(|n| *n == nome).unwrap();
    let do_cliente = seele_proto::vocabulario::variantes::<ClientMessage>().unwrap();
    let do_servidor = seele_proto::vocabulario::variantes::<ServerMessage>().unwrap();
    assert_eq!(posicao(do_servidor, "ChamadaNoutroAparelho"), 94);
    assert_eq!(do_cliente.len(), 84);
    assert_eq!(do_servidor.len(), 97);
    assert_eq!(seele_proto::version::PROTOCOL_VERSION, 20);
}

/// **Os dois sentidos com o 19**: um servidor 20 não manda o
/// `ChamadaNoutroAparelho` a um par 19 (o portão é `desde`), e o quadro
/// carimbado com 20 é recusado por quem só fala até o 19.
#[test]
fn o_19_nunca_ve_a_chamada_noutro_aparelho() {
    use seele_proto::vocabulario::desde;
    let aviso = ServerMessage::ChamadaNoutroAparelho {
        voice_room: Some(VoiceRoomId(1)),
        aparelho: "navegador".into(),
        tirou_esta: true,
    };
    assert_eq!(desde(&aviso), 20);
    let quadro = encode_em(20, &aviso).unwrap();
    assert_eq!(quadro[0], 20);
    assert!(
        seele_proto::version::confere_o_carimbo(quadro[0]).is_ok(),
        "esta build fala o 20"
    );
}

/// O nome do aparelho tem teto: quem lê não aloca o que o par quiser.
#[test]
fn o_nome_do_aparelho_tem_teto() {
    let no_teto = ServerMessage::ChamadaNoutroAparelho {
        voice_room: None,
        aparelho: "a".repeat(seele_proto::control::MAX_NOME_DO_APARELHO_LEN),
        tirou_esta: false,
    };
    assert!(encode_em(20, &no_teto).is_ok());
    let acima = ServerMessage::ChamadaNoutroAparelho {
        voice_room: None,
        aparelho: "a".repeat(seele_proto::control::MAX_NOME_DO_APARELHO_LEN + 1),
        tirou_esta: false,
    };
    assert!(encode_em(20, &acima).is_err());
}

/// **Os dois sentidos com o 18**: um servidor 19 não manda as respostas a um
/// par 18, e um app 19 não manda o pedido a um servidor 18. Um quadro do 19
/// carimbado com 19 é recusado por quem só fala até o 18 (o carimbo vem
/// antes do corpo), e o portão de versão é o que evita mandá-lo.
#[test]
fn o_18_nunca_ve_o_conjunto_a_distancia() {
    use seele_proto::vocabulario::{desde, desde_do_cliente};
    let pedido = ClientMessage::DefinirConjuntoDeMods {
        ligados: vec![],
        base: String::new(),
    };
    assert_eq!(desde_do_cliente(&pedido), 19);
    for resposta in [
        ServerMessage::ConjuntoDeModsDefinido {
            identidade: "cd".repeat(32),
        },
        ServerMessage::ConjuntoDeModsRecusado {
            motivo: RecusaDoConjunto::NaoEODono,
            mod_id: String::new(),
            atual: String::new(),
        },
    ] {
        assert_eq!(desde(&resposta), 19, "{resposta:?}");
        // O carimbo de quem fala até o 19 vai no primeiro byte.
        let quadro = encode_em(19, &resposta).unwrap();
        assert_eq!(quadro[0], 19);
    }
}
