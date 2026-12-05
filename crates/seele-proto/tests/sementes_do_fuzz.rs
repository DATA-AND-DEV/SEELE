//! As sementes do fuzz: entradas válidas de cada alvo de `fuzz/`, montadas
//! pelo código de verdade e guardadas em `fuzz/sementes/<alvo>/`.
//!
//! # Por que elas existem
//!
//! O libFuzzer parte de um corpus, e o de cada máquina mora em `/fuzz/corpus/`,
//! que o `.gitignore` deixa de fora: é achado local, e não fonte. Um runner de
//! CI começa sem nada, e o job de fuzz do `ci.yml` roda cada alvo por sessenta
//! segundos. As sementes dão a ele uma entrada válida de cada tipo para mutar.
//!
//! Onde elas pesam, medido em 05/10/2026 com dez segundos de cada alvo neste
//! Mac, com e sem elas (o `cov:` do libFuzzer, pontos de cobertura): o convite
//! foi de 86 para 601, e o datagrama do encontro de 52 para 168. O quadro de
//! controle quase não mudou (3 820 sem, 3 828 com): o postcard ele aprende
//! sozinho, e ali a semente vale pela conferência abaixo, que a prende à
//! versão do fio.
//!
//! # Por que este teste as confere, e só as escreve quando pedido
//!
//! Quem as produz são o `encode` dos quadros, o `encode_datagram` da mídia, o
//! `Display` do convite e os montadores do encontro — os mesmos que o produto
//! usa. Este teste os chama e compara o resultado com o que está no disco,
//! byte a byte. Uma semente editada à mão, ou deixada para trás por uma mudança
//! do fio, reprova aqui. A **próxima subida de `PROTOCOL_VERSION`** é o caso
//! certo: todo quadro de controle começa com ela, e o fuzz passaria a mutar
//! quadros que o analisador recusa no primeiro byte. O datagrama de mídia
//! começa com o número da voz, `MEDIA_HEADER_VERSION`, que desde o Servidor 1.0
//! não sobe junto com o protocolo — e é conferido pelo número dele.
//!
//! Para reescrevê-las depois de uma mudança do fio:
//!
//! ```text
//! SEELE_REGERAR_SEMENTES=1 cargo test -p seele-proto --test sementes_do_fuzz
//! ```
//!
//! Ele escreve o que gera e não apaga nada: um arquivo que sobrar no disco
//! reprova a conferência, com o nome dele, e quem decide o que fazer com ele
//! é quem o leu.
//!
//! Mora no `seele-proto` porque o `xtask`, que guarda o `ci.yml`, não depende
//! dele e não deve passar a depender.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "num teste, o pânico é o relatório"
)]

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::OnceLock;

use seele_proto::control::{decode, encode, ClientMessage, DisconnectReason, ServerMessage};
use seele_proto::encontro::{self, Marcas};
use seele_proto::ids::{ChannelId, ClientMessageId, VoiceRoomId};
use seele_proto::uri::{self, Bilhete, Convite};
use seele_proto::{
    oldest_supported_version, MediaHeader, MAX_PAYLOAD_LEN, MEDIA_HEADER_VERSION, PROTOCOL_VERSION,
};

/// A origem do navegador nos testes e no fuzz: de mentira, e não a do produto
/// (`ORIGEM_DO_NAVEGADOR`). A mesma de `fuzz/fuzz_targets/uri.rs`.
const ORIGEM_DOS_TESTES: &str = "origem.invalid";

/// Uma impressão digital qualquer, no formato de verdade: 64 hexadecimais.
const IMPRESSAO: &str = "3cbcfb0212da738f89c156de86eb280adee30fd6b907523b898fedcb2b1de5b9";

/// As sementes de um alvo: o nome do arquivo e os bytes dele.
type DoAlvo = BTreeMap<String, Vec<u8>>;

/// Os alvos cujo primeiro byte é um número de versão, e qual: o do protocolo
/// no controle, e o da voz na mídia (adendo de 08/10/2026, §7).
const ALVOS_COM_VERSAO: [(&str, u8); 2] = [
    ("control_frame", PROTOCOL_VERSION),
    ("media_header", MEDIA_HEADER_VERSION),
];

fn quadro<T>(mensagem: &T) -> Vec<u8>
where
    T: serde::Serialize + seele_proto::control::Validate,
{
    encode(mensagem).expect("uma semente é um quadro que o próprio `encode` aceita")
}

/// O que o alvo `control_frame` confere de cada entrada: o mesmo arquivo que o
/// alvo compila, e não uma cópia. Ver o cabeçalho dele.
#[path = "../../../fuzz/propriedades/control_frame.rs"]
mod propriedade_do_control_frame;

/// O nome da semente de [`relato_com_nan`].
const NOME_DO_RELATO_COM_NAN: &str = "cliente-relato-de-recepcao-com-nan";

/// **A entrada com que o fuzz do `ci.yml` reprovou** na primeira vez em que
/// rodou (12/11/2026, execução 43264412497; em base64,
/// `DT0AAQAAw//+AAAAIQAAAAAhugAAAAA=`): um relato de recepção com `NaN` no
/// jitter, seguido de quinze bytes que o `decode` não lê.
///
/// O defeito era do arnês, que comparava as mensagens, e `NaN != NaN` — ver
/// `fuzz/propriedades/control_frame.rs`. O quadro é montado pelo `encode`, como
/// os outros, com o mesmo `NaN` bit a bit; a cauda é a que o libFuzzer achou.
fn relato_com_nan() -> Vec<u8> {
    let mut achado = quadro(&ClientMessage::RelatoDeRecepcao(
        seele_proto::signal::Recepcao {
            perda: None,
            jitter_ms: Some(f32::from_bits(0xFFC3_0000)),
        },
    ));
    achado.extend_from_slice(&[
        0xFE, 0x00, 0x00, 0x00, 0x21, 0x00, 0x00, 0x00, 0x00, 0x21, 0xBA, 0x00, 0x00, 0x00, 0x00,
    ]);
    achado
}

/// O que cada alvo recebe, montado agora pelo código de verdade.
fn sementes() -> BTreeMap<&'static str, DoAlvo> {
    let mut todas = BTreeMap::new();

    // Os dois sentidos, porque o alvo decodifica os dois: o cliente lê o que o
    // servidor manda, o servidor lê o que o cliente manda, e só um dos lados
    // está atrás da autenticação.
    let mut controle = DoAlvo::new();
    controle.insert(
        "cliente-hello".to_owned(),
        quadro(&ClientMessage::Hello {
            join_secret: None,
            faixa: seele_proto::FAIXA,
            client: "seele 0.15.0".to_owned(),
            nickname: "ritsuko".to_owned(),
            public_key: vec![0x11; 32],
            material_e2ee: None,
            apis_de_mod: Vec::new(),
        }),
    );
    controle.insert(
        "cliente-hello-com-convite".to_owned(),
        quadro(&ClientMessage::Hello {
            join_secret: Some("7K4MNPQRSTVWXYZ23456".to_owned()),
            faixa: seele_proto::FAIXA,
            client: "seele 0.15.0".to_owned(),
            nickname: "maya".to_owned(),
            public_key: vec![0x12; 32],
            material_e2ee: None,
            apis_de_mod: Vec::new(),
        }),
    );
    controle.insert(
        "cliente-resposta".to_owned(),
        quadro(&ClientMessage::Response {
            proof: vec![0x22; 64],
        }),
    );
    controle.insert(
        "cliente-entrar-na-sala".to_owned(),
        quadro(&ClientMessage::EnterVoiceRoom {
            voice_room: VoiceRoomId(1),
            password: None,
        }),
    );
    controle.insert(
        "cliente-mensagem".to_owned(),
        quadro(&ClientMessage::SendMessage {
            channel: ChannelId(1),
            body: "olá, linha".to_owned(),
            replies_to: None,
            client_message_id: ClientMessageId(7),
        }),
    );
    controle.insert(
        "cliente-ping".to_owned(),
        quadro(&ClientMessage::Ping {
            timestamp: 1_700_000_000_000,
        }),
    );
    controle.insert(
        "servidor-desafio".to_owned(),
        quadro(&ServerMessage::Challenge {
            nonce: vec![0x33; 32],
        }),
    );
    controle.insert(
        "servidor-pong".to_owned(),
        quadro(&ServerMessage::Pong {
            timestamp: 1_700_000_000_000,
        }),
    );
    controle.insert(
        "servidor-desligando".to_owned(),
        quadro(&ServerMessage::Disconnecting {
            reason: DisconnectReason::ServerShuttingDown,
        }),
    );
    controle.insert(
        "servidor-identidade-apresentada".to_owned(),
        quadro(&ServerMessage::IdentidadeApresentada {
            pessoa: seele_proto::ids::PersonId(1),
            base: "é".repeat(16),
            tag: "A001".into(),
        }),
    );
    // O protocolo 12: um quadro de cada sentido, para o fuzz já partir de uma
    // variante que o analisador antigo não conhecia.
    controle.insert(
        "servidor-plataformas-dos-mods".to_owned(),
        quadro(&ServerMessage::PlataformasDosMods {
            mods: vec![seele_proto::mods::PlataformasDoMod {
                hash: "ab".repeat(32),
                plataformas: vec![
                    seele_proto::mods::Plataforma::App,
                    seele_proto::mods::Plataforma::Navegador,
                ],
            }],
        }),
    );
    controle.insert(
        "cliente-entrar-no-tunel".to_owned(),
        quadro(&ClientMessage::EntrarNoTunel {
            mod_id: "autor/nome".to_owned(),
            nome: "mc-1".to_owned(),
        }),
    );
    // A máquina: a oferta é o quadro mais largo do 12, e o aceite o mais curto.
    controle.insert(
        "servidor-pedido-de-maquina".to_owned(),
        quadro(&ServerMessage::PedidoDeMaquina {
            mod_id: "autor/nome".to_owned(),
            hash: "ab".repeat(32),
            servidor: "mc-1".to_owned(),
            pedido_por: seele_proto::ids::PersonId(1),
            oferta: Box::new(seele_proto::maquina::OfertaDeMaquina {
                titulo: "Minecraft".to_owned(),
                receita: "minecraft-java".to_owned(),
                versao_da_receita: "1.0.0".to_owned(),
                versao_do_jogo: "1.21.4".to_owned(),
                tuneis: vec![seele_proto::maquina::TunelOferecido {
                    nome: "mc-1".to_owned(),
                    protocolo: seele_proto::tunel::ProtocoloDeTunel::Tcp,
                    porta: 25565,
                }],
                artefatos: vec![seele_proto::maquina::ArtefatoOferecido {
                    nome: "server.jar".to_owned(),
                    url: "https://exemplo.com/server.jar".to_owned(),
                    tamanho: 1024,
                    hash: seele_proto::maquina::HashDeArtefato {
                        algoritmo: seele_proto::maquina::AlgoritmoDeHash::Sha1,
                        hex: "ab".repeat(20),
                    },
                    plataformas: vec![],
                }],
                pack: None,
                origens: vec!["exemplo.com".to_owned()],
                dominios_do_jogo: vec![],
                rodar: Some(seele_proto::maquina::ComandoOferecido {
                    comando: "java".to_owned(),
                    argumentos: vec!["-jar".to_owned(), "server.jar".to_owned()],
                }),
                disco_maximo: 1 << 30,
                termos: vec![],
                instalar: None,
                por_sistema: vec![],
            }),
            papel: seele_proto::maquina::PapelDaMaquina::Reserva,
        }),
    );
    controle.insert(
        "cliente-aceite-de-maquina".to_owned(),
        quadro(&ClientMessage::AceiteDeMaquina {
            mod_id: "autor/nome".to_owned(),
            servidor: "mc-1".to_owned(),
            resumo: "3c".repeat(32),
        }),
    );
    controle.insert(
        "cliente-nuvem-caiu".to_owned(),
        quadro(&ClientMessage::NuvemCaiu),
    );
    controle.insert(
        "cliente-nuvem-quero-publicar".to_owned(),
        quadro(&ClientMessage::NuvemQueroPublicar),
    );
    controle.insert(
        "servidor-nuvem-sua-vez".to_owned(),
        quadro(&ServerMessage::NuvemSuaVez),
    );
    // O 16 (a 2.0): o servidor cego (ADR 0076).
    controle.insert(
        "cliente-cego-nova-epoca".to_owned(),
        quadro(&ClientMessage::CegoNovaEpoca {
            epoca: 2,
            envelopes: vec![seele_proto::cego::EnvelopeDaChave {
                para: seele_proto::ids::PersonId(3),
                epoca: 2,
                selado: vec![0xE5; seele_proto::cego::BYTES_DO_SELADO],
            }],
        }),
    );
    controle.insert(
        "servidor-cego-gire".to_owned(),
        quadro(&ServerMessage::CegoGire {
            epoca: 3,
            membros: vec![seele_proto::cego::ChaveDeMembro {
                pessoa: seele_proto::ids::PersonId(3),
                identidade: vec![0x1D; 32],
                material: vec![0x3A; seele_proto::cego::BYTES_DO_MATERIAL],
            }],
        }),
    );
    // O 17: a lista de quem tem a chave (ADR 0076).
    let registro = seele_proto::quem_tem_a_chave::RegistroDaChave {
        epoca: 2,
        para: seele_proto::ids::PersonId(3),
        identidade_para: vec![0x1D; 32],
        material_para: vec![0x3A; seele_proto::cego::BYTES_DO_MATERIAL],
        nome_para: "Maya".into(),
        por: seele_proto::ids::PersonId(1),
        identidade_por: vec![0x2E; 32],
        quando: 1_796_300_000,
        resumo: vec![0x4F; 32],
        assinatura: vec![0x5A; 64],
    };
    controle.insert(
        "cliente-cego-registrar".to_owned(),
        quadro(&ClientMessage::CegoRegistrar {
            registros: vec![registro.clone()],
        }),
    );
    controle.insert(
        "servidor-cego-lista".to_owned(),
        quadro(&ServerMessage::CegoLista {
            entradas: vec![seele_proto::quem_tem_a_chave::EntradaDaLista {
                epoca: 2,
                para: seele_proto::ids::PersonId(3),
                registro: Some(registro),
            }],
            de_novo: true,
            resposta: false,
        }),
    );
    // O 18: o banner do servidor (SEELE 2.0.2): só a referência no controle.
    controle.insert(
        "cliente-tirar-banner-do-servidor".to_owned(),
        quadro(&ClientMessage::RemoveServerBanner),
    );
    controle.insert(
        "servidor-banner-do-servidor".to_owned(),
        quadro(&ServerMessage::ServerBannerChanged {
            banner: Some(seele_proto::perfil::ImagemDoPerfil {
                hash: [0x5B; 32],
                tipo: seele_proto::perfil::TipoDaImagem::Gif,
                bytes: 480_000,
            }),
        }),
    );
    // O 20: a chamada da mesma conta noutro aparelho (um lugar na chamada).
    controle.insert(
        "servidor-chamada-noutro-aparelho".to_owned(),
        quadro(&ServerMessage::ChamadaNoutroAparelho {
            voice_room: Some(seele_proto::ids::VoiceRoomId(2)),
            aparelho: "app no Mac".to_owned(),
            tirou_esta: true,
        }),
    );
    // O 18: o teto da tela do uso justo (SEELE 2.0.2).
    controle.insert(
        "servidor-teto-da-tela".to_owned(),
        quadro(&ServerMessage::TetoDaTela {
            altura: 720,
            quadros: 30,
            ate: 1_798_761_600,
        }),
    );
    // O 18: o selo do perfil (SEELE 2.0.2). O transporte é só um texto para
    // o fio; quem o confere é o app de quem vê.
    let selo = seele_proto::selo_do_perfil::SeloDoPerfil::novo(
        &[5; 32],
        seele_proto::selo_do_perfil::TipoDoSelo::Premium,
        1_796_342_400,
    )
    .emitir(&ed25519_dalek::SigningKey::from_bytes(&[7; 32]));
    controle.insert(
        "cliente-publicar-selo".to_owned(),
        quadro(&ClientMessage::PublicarSelo {
            selo: Some(selo.clone()),
        }),
    );
    controle.insert(
        "servidor-selo-do-membro".to_owned(),
        quadro(&ServerMessage::SeloDoMembro {
            pessoa: seele_proto::ids::PersonId(3),
            selo: Some(selo),
        }),
    );
    // O 18: o ícone animado do servidor (SEELE 2.0.2): só a referência.
    controle.insert(
        "servidor-icone-animado-do-servidor".to_owned(),
        quadro(&ServerMessage::ServerIconImageChanged {
            icone: Some(seele_proto::perfil::ImagemDoPerfil {
                hash: [0x1C; 32],
                tipo: seele_proto::perfil::TipoDaImagem::Gif,
                bytes: 220_000,
            }),
        }),
    );
    // O 20: a aparência pública (ADR 0080): o pedido de antes da sessão e a
    // resposta, com o ícone sem bytes e o banner por referência.
    controle.insert(
        "cliente-pedir-aparencia".to_owned(),
        quadro(&ClientMessage::PedirAparencia {
            faixa: seele_proto::version::Faixa {
                minima: 10,
                maxima: 20,
            },
            ja_tem: vec![[0x2A; 32]],
        }),
    );
    controle.insert(
        "servidor-aparencia-publica".to_owned(),
        quadro(&ServerMessage::AparenciaPublica {
            aparencia: Some(seele_proto::aparencia_publica::AparenciaPublica {
                nome: "casa".into(),
                icone: Some(seele_proto::aparencia_publica::IconePublico {
                    hash: [0x2A; 32],
                    png: None,
                }),
                icone_animado: None,
                banner: Some(seele_proto::perfil::ImagemDoPerfil {
                    hash: [0x2B; 32],
                    tipo: seele_proto::perfil::TipoDaImagem::Gif,
                    bytes: 300_000,
                }),
            }),
        }),
    );
    // O 19: o dono muda os MODs à distância (SEELE 2.0.5).
    controle.insert(
        "cliente-definir-conjunto-de-mods".to_owned(),
        quadro(&ClientMessage::DefinirConjuntoDeMods {
            ligados: vec![seele_proto::conjunto_de_mods::ModDoConjunto {
                id: "seele/estilo".into(),
                versao: "5.0.1".into(),
                hash: "79".repeat(32),
            }],
            base: "ab".repeat(32),
        }),
    );
    controle.insert(
        "servidor-conjunto-de-mods-definido".to_owned(),
        quadro(&ServerMessage::ConjuntoDeModsDefinido {
            identidade: "cd".repeat(32),
        }),
    );
    controle.insert(
        "servidor-conjunto-de-mods-recusado".to_owned(),
        quadro(&ServerMessage::ConjuntoDeModsRecusado {
            motivo: seele_proto::conjunto_de_mods::RecusaDoConjunto::ConjuntoMudou,
            mod_id: String::new(),
            atual: "cd".repeat(32),
        }),
    );
    controle.insert(NOME_DO_RELATO_COM_NAN.to_owned(), relato_com_nan());
    todas.insert("control_frame", controle);

    let mut midia = DoAlvo::new();
    let cabecalho = MediaHeader {
        ssrc: 0x0102_0304,
        seq: 1,
        timestamp: 960,
    };
    for (nome, carga) in [
        ("voz-curta", vec![0xFC, 0xFF, 0xFE]),
        ("voz-cheia", vec![0x5A; MAX_PAYLOAD_LEN]),
    ] {
        let mut datagrama = vec![0_u8; seele_proto::MAX_DATAGRAM_LEN];
        let tamanho = cabecalho
            .encode_datagram(&carga, &mut datagrama)
            .expect("uma semente é um datagrama que o próprio `encode_datagram` aceita");
        datagrama.truncate(tamanho);
        midia.insert(nome.to_owned(), datagrama);
    }
    todas.insert("media_header", midia);

    let mut versao = DoAlvo::new();
    versao.insert("versao-atual".to_owned(), vec![PROTOCOL_VERSION]);
    versao.insert(
        "versao-mais-antiga".to_owned(),
        vec![oldest_supported_version()],
    );
    // Dois bytes: o alvo lê o primeiro como carimbo e os dois como a faixa de
    // um `Hello`, e esta é a faixa desta build.
    versao.insert(
        "faixa-desta-build".to_owned(),
        vec![seele_proto::FAIXA.minima, seele_proto::FAIXA.maxima],
    );
    todas.insert("version_negotiation", versao);

    let mut convites = DoAlvo::new();
    convites.insert(
        "minimo".to_owned(),
        Convite::novo("server.exemplo:8383")
            .to_string()
            .into_bytes(),
    );
    convites.insert(
        "completo".to_owned(),
        Convite::novo("192.168.0.7:8383")
            .com_alternativos(["203.0.113.5:8383", "[2001:db8::7]:8383"])
            .com_bilhete(
                Bilhete::novo("encontro.exemplo:8384", "198.51.100.7:41234")
                    .expect("as duas metades do bilhete são endereços"),
            )
            .com_impressao_digital(IMPRESSAO)
            .com_token("7K4MNPQRSTVWXYZ23456")
            .com_voice_room(2)
            .com_versao("0.15.0")
            .to_string()
            .into_bytes(),
    );
    // As duas formas novas da 0.16: o link do navegador, na origem dos testes,
    // e o link da sala pessoal. Desde a 0.17 o link do navegador não leva mais
    // `wh=` nem `ate=` (os certificados curtos saíram com a WebTransport, ADR
    // 0063), e a versão é a do Servidor 2.0.
    convites.insert(
        "navegador".to_owned(),
        Convite::novo("198.51.100.7:8383")
            .com_impressao_digital(IMPRESSAO)
            .com_token("7K4MNPQRSTVWXYZ23456")
            .com_versao("2.0")
            .no_navegador(ORIGEM_DOS_TESTES, "/e")
            .expect("o convite tem fp")
            .into_bytes(),
    );
    convites.insert(
        "sala".to_owned(),
        uri::link_da_sala(&seele_proto::codigo::Codigo::da_chave(&[0; 32])).into_bytes(),
    );
    // O link curto do ADR 0069, na origem dos testes: o código de um servidor,
    // com o token, a sala e a versão no fragmento.
    convites.insert(
        "link_curto".to_owned(),
        uri::LinkCurto::novo(
            seele_proto::codigo_do_servidor::CodigoDoServidor::da_impressao_hex(IMPRESSAO)
                .expect("a impressão é um SHA-256 em hexadecimal"),
        )
        .com_token("7K4MNPQRSTVWXYZ23456")
        .com_voice_room(2)
        .com_versao("2.0")
        .no_navegador(ORIGEM_DOS_TESTES, "/")
        .expect("o token é do alfabeto")
        .into_bytes(),
    );
    // O convite curto (emenda de 30/11/2026 ao ADR 0069): o mesmo link curto,
    // no esquema do app.
    convites.insert(
        "convite_curto".to_owned(),
        uri::LinkCurto::novo(
            seele_proto::codigo_do_servidor::CodigoDoServidor::da_impressao_hex(IMPRESSAO)
                .expect("a impressão é um SHA-256 em hexadecimal"),
        )
        .com_token("7K4MNPQRSTVWXYZ23456")
        .com_voice_room(2)
        .com_versao("2.0")
        .link_do_app()
        .expect("o token é do alfabeto")
        .into_bytes(),
    );
    // E os convites curtos que não abrem (revisão do pacote C): o verificador
    // errado, o código cortado, e o código que fecha misturado com o `fp=`. O
    // `analisar` os lê como convite comum, e o fuzz parte deles para a regra
    // que os separa.
    let do_servidor =
        seele_proto::codigo_do_servidor::CodigoDoServidor::da_impressao_hex(IMPRESSAO)
            .expect("a impressão é um SHA-256 em hexadecimal")
            .to_string();
    let (corpo, ultimo) = do_servidor.split_at(do_servidor.len() - 1);
    let trocado = if ultimo == "0" { "1" } else { "0" };
    convites.insert(
        "convite_curto_verificador".to_owned(),
        format!("seele://{corpo}{trocado}").into_bytes(),
    );
    convites.insert(
        "convite_curto_cortado".to_owned(),
        format!("seele://{corpo}").into_bytes(),
    );
    convites.insert(
        "convite_curto_misturado".to_owned(),
        format!("seele://{do_servidor}?fp={IMPRESSAO}").into_bytes(),
    );
    // O convite por nome (emenda de 03/12/2026 ao ADR 0069), e o nome com
    // porta, que continua sendo o convite de sempre.
    convites.insert(
        "convite_por_nome".to_owned(),
        uri::LinkPorNome {
            nome: seele_proto::nome_do_servidor::NomeDoServidor::ler("clube-do-vale")
                .expect("é um nome"),
            token: Some("7K4MNPQRSTVWXYZ23456".to_owned()),
            voice_room: Some(2),
            versao: Some("2.0".to_owned()),
        }
        .link_do_app()
        .expect("o token é do alfabeto")
        .into_bytes(),
    );
    convites.insert(
        "convite_por_nome_com_porta".to_owned(),
        b"seele://clube-do-vale:8383".to_vec(),
    );
    todas.insert("uri", convites);

    let marcas = Marcas::do_servidor(IMPRESSAO).expect("a impressão forma marcas");
    let mut do_encontro = DoAlvo::new();
    do_encontro.insert("onde".to_owned(), encontro::onde(marcas.escuta()));
    do_encontro.insert(
        "leve".to_owned(),
        encontro::leve(
            "198.51.100.7:41234".parse().expect("endereço"),
            marcas.aviso(),
        ),
    );
    do_encontro.insert("moro".to_owned(), encontro::moro(marcas.servidor()));
    do_encontro.insert("quem".to_owned(), encontro::quem(marcas.servidor()));
    do_encontro.insert(
        "aqui".to_owned(),
        encontro::aqui(
            marcas.aviso(),
            "203.0.113.9:50000".parse().expect("endereço"),
        ),
    );
    // O ENC/2 (ADR 0062): cada pedido e cada resposta, pelos montadores do
    // produto. A marca é a do servidor da sala da chave de zeros, e a
    // assinatura é de mentira: o alvo confere o fio, e não a chave.
    let sala = Marcas::da_sala(&seele_proto::codigo::Codigo::da_chave(&[0; 32]));
    let dica: std::net::SocketAddr = "192.168.0.10:8385".parse().expect("endereço");
    let publico: std::net::SocketAddr = "203.0.113.9:50000".parse().expect("endereço");
    do_encontro.insert(
        "moro2".to_owned(),
        encontro::moro2(&encontro::Moro2 {
            marca: sala.servidor().clone(),
            chave: [0; 32],
            carimbo: 1_791_000_000,
            dicas: vec![dica],
            assinatura: [0xAB; 64],
            cookie: Some([0xC0; encontro::BYTES_DO_COOKIE]),
        }),
    );
    do_encontro.insert("quem2".to_owned(), encontro::quem2(sala.servidor()));
    for (nome, resposta) in [
        (
            "morou",
            encontro::Resposta2::Morou {
                marca: sala.servidor().clone(),
                endereco: publico,
                cookie: [0xC0; encontro::BYTES_DO_COOKIE],
            },
        ),
        (
            "desafio",
            encontro::Resposta2::Desafio {
                marca: sala.servidor().clone(),
                cookie: [0xC0; encontro::BYTES_DO_COOKIE],
            },
        ),
        (
            "aqui2",
            encontro::Resposta2::Aqui2 {
                marca: sala.servidor().clone(),
                endereco: publico,
                dicas: vec![dica],
            },
        ),
        (
            "ninguem",
            encontro::Resposta2::Ninguem {
                marca: sala.servidor().clone(),
            },
        ),
        (
            "recusa",
            encontro::Resposta2::Recusa {
                marca: sala.servidor().clone(),
                motivo: encontro::Motivo::Relogio,
                agora: 1_791_000_000,
            },
        ),
    ] {
        do_encontro.insert(nome.to_owned(), encontro::resposta2(&resposta));
    }

    // O ENC/3 (ADR 0063): cada pedido e cada resposta, pelos montadores do
    // produto, no mesmo alvo do datagrama, porque o mesmo socket os lê.
    let livres = Marcas::do_servidor(IMPRESSAO).expect("a impressão forma marcas");
    let credencial = encontro::Credencial::nova(&"Ab3".repeat(11)[..32])
        .expect("32 alfanuméricos são credencial");
    let candidato: std::net::SocketAddr = "198.51.100.20:50123".parse().expect("endereço");
    let id = [0x5A; encontro::BYTES_DO_ID];
    let chama = encontro::Chama {
        servidor: livres.servidor().clone(),
        escuta: livres.escuta().clone(),
        credencial: credencial.clone(),
        candidatos: vec![candidato],
    };
    do_encontro.insert(
        "moro3".to_owned(),
        encontro::moro3(&encontro::Moro2 {
            marca: sala.servidor().clone(),
            chave: [0; 32],
            carimbo: 1_792_000_000,
            dicas: vec![dica],
            assinatura: [0xAB; 64],
            cookie: Some([0xC0; encontro::BYTES_DO_COOKIE]),
        }),
    );
    do_encontro.insert(
        "mora3".to_owned(),
        encontro::mora3(livres.servidor(), Some(&[0xC0; encontro::BYTES_DO_COOKIE])),
    );
    do_encontro.insert("quem3".to_owned(), encontro::quem3(livres.servidor()));
    do_encontro.insert("chama".to_owned(), encontro::chama(&chama));
    do_encontro.insert(
        "atende".to_owned(),
        encontro::atende(&encontro::Atende {
            escuta: livres.escuta().clone(),
            id,
            endereco: publico,
            dicas: vec![dica],
            impressao: None,
        }),
    );
    // O `ATENDE` da sala pessoal da 1.0, com a impressão DTLS na segunda linha
    // (ADR 0068).
    do_encontro.insert(
        "atende-com-impressao".to_owned(),
        encontro::atende(&encontro::Atende {
            escuta: livres.escuta().clone(),
            id,
            endereco: publico,
            dicas: vec![dica],
            impressao: Some([0x5A; 32]),
        }),
    );
    for (nome, resposta) in [
        (
            "morou3",
            encontro::Resposta3::Morou {
                marca: livres.servidor().clone(),
                endereco: publico,
                cookie: [0xC0; encontro::BYTES_DO_COOKIE],
            },
        ),
        (
            "desafio3",
            encontro::Resposta3::Desafio {
                marca: livres.servidor().clone(),
                cookie: [0xC0; encontro::BYTES_DO_COOKIE],
            },
        ),
        (
            "aqui3",
            encontro::Resposta3::Aqui {
                marca: livres.servidor().clone(),
                endereco: publico,
                dicas: vec![dica],
            },
        ),
        (
            "ninguem3",
            encontro::Resposta3::Ninguem {
                marca: livres.servidor().clone(),
            },
        ),
        (
            "recusa3",
            encontro::Resposta3::Recusa {
                marca: livres.servidor().clone(),
                motivo: encontro::Motivo::Taxa,
                agora: 1_792_000_000,
            },
        ),
        (
            "calado3",
            encontro::Resposta3::Calado {
                marca: livres.servidor().clone(),
            },
        ),
        (
            "chamado3",
            encontro::Resposta3::Chamado(encontro::Chamado {
                escuta: livres.escuta().clone(),
                id,
                credencial: credencial.clone(),
                candidatos: vec![candidato, publico],
            }),
        ),
    ] {
        do_encontro.insert(nome.to_owned(), encontro::resposta3(&resposta));
    }
    todas.insert("datagrama_do_encontro", do_encontro);

    // O corpo do `POST /sinal/1` (SEELE-SINAL/1), que o ponto lê de qualquer
    // navegador, e as respostas que a página lê.
    let mut do_sinal = DoAlvo::new();
    do_sinal.insert(
        "chama".to_owned(),
        encontro::pedido_do_sinal(&chama).into_bytes(),
    );
    for (nome, resposta) in [
        (
            "aqui",
            encontro::RespostaDoSinal::Aqui {
                endereco: publico,
                dicas: vec![dica],
                impressao: None,
            },
        ),
        (
            "aqui-com-impressao",
            encontro::RespostaDoSinal::Aqui {
                endereco: publico,
                dicas: vec![dica],
                impressao: Some([0x5A; 32]),
            },
        ),
        ("ninguem", encontro::RespostaDoSinal::Ninguem),
        (
            "recusa",
            encontro::RespostaDoSinal::Recusa {
                motivo: encontro::Motivo::Cheio,
                agora: 1_792_000_000,
            },
        ),
        ("calado", encontro::RespostaDoSinal::Calado),
    ] {
        do_sinal.insert(
            nome.to_owned(),
            encontro::resposta_do_sinal(&resposta).into_bytes(),
        );
    }
    todas.insert("sinal_do_encontro", do_sinal);

    // O envelope dos canais (contrato D4, `seele_enlace::envelope`). O
    // `seele-proto` não depende do `seele-enlace` (ADR 0002), então os bytes
    // vão escritos aqui, pela tabela do D4. Quem confere que o montador do
    // enlace dá exatamente estes bytes é o teste
    // `as_sementes_do_fuzz_sao_as_do_montador`, no `seele-enlace` (pedido ao A).
    let mut do_envelope = DoAlvo::new();
    do_envelope.insert("dados".to_owned(), vec![0x00, 0x0a, 0x0b, 0x00, 0x00]);
    do_envelope.insert("fim".to_owned(), vec![0x01]);
    do_envelope.insert("corte".to_owned(), vec![0x02, 0x00, 0x00, 0x00, 0x02]);
    do_envelope.insert("apresentacao-vazia".to_owned(), vec![0x03]);
    let mut da_sala = vec![0x03];
    da_sala.extend_from_slice(&[0x11; 32]);
    da_sala.extend_from_slice(&[0x22; 64]);
    do_envelope.insert("apresentacao-da-sala".to_owned(), da_sala);
    // O crédito `0x04` (enlace-api.md Δ8): `limite` u64 big-endian, 9 bytes
    // exatos. O valor é o primeiro anúncio de quem lê, a janela de 1 MiB
    // (`MAX_FILA_DE_ENTRADA`), que é o que todo canal da linha 2 recebe ao abrir.
    do_envelope.insert(
        "credito".to_owned(),
        vec![0x04, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10, 0x00, 0x00],
    );
    todas.insert("envelope", do_envelope);

    todas
}

fn raiz() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn pasta_do(alvo: &str) -> PathBuf {
    raiz().join("fuzz/sementes").join(alvo)
}

/// O que está no disco para um alvo, por nome. Vazio se a pasta não existe.
fn no_disco(alvo: &str) -> DoAlvo {
    let mut achadas = DoAlvo::new();
    let Ok(leitura) = std::fs::read_dir(pasta_do(alvo)) else {
        return achadas;
    };
    for item in leitura {
        let caminho = item.expect("entrada de diretório").path();
        if !caminho.is_file() {
            continue;
        }
        let nome = caminho
            .file_name()
            .and_then(std::ffi::OsStr::to_str)
            .expect("nome de semente em UTF-8")
            .to_owned();
        let bytes = std::fs::read(&caminho).expect("a semente é legível");
        achadas.insert(nome, bytes);
    }
    achadas
}

/// Com `SEELE_REGERAR_SEMENTES=1`, escreve as sementes uma vez por processo.
///
/// Uma vez só, e antes de qualquer leitura: os testes deste arquivo correm em
/// paralelo, e um que lesse enquanto outro escreve veria metade de um arquivo.
fn regerar_se_pedido() {
    static FEITO: OnceLock<()> = OnceLock::new();
    if std::env::var("SEELE_REGERAR_SEMENTES").as_deref() != Ok("1") {
        return;
    }
    FEITO.get_or_init(|| {
        for (alvo, do_alvo) in sementes() {
            let pasta = pasta_do(alvo);
            std::fs::create_dir_all(&pasta).expect("a pasta das sementes é criável");
            for (nome, bytes) in do_alvo {
                std::fs::write(pasta.join(&nome), bytes).expect("a semente é gravável");
            }
        }
    });
}

#[test]
fn as_sementes_do_fuzz_estao_na_versao_do_fio() {
    regerar_se_pedido();
    for (alvo, versao) in ALVOS_COM_VERSAO {
        let achadas = no_disco(alvo);
        assert!(
            !achadas.is_empty(),
            "fuzz/sementes/{alvo} está vazia ou não existe, e o fuzz desse alvo começa do \
             nada no CI. Gere com SEELE_REGERAR_SEMENTES=1 cargo test -p seele-proto \
             --test sementes_do_fuzz"
        );
        for (nome, bytes) in &achadas {
            assert_eq!(
                bytes.first().copied(),
                Some(versao),
                "fuzz/sementes/{alvo}/{nome} não começa com a versão do fio ({versao}), \
                 e o primeiro byte é a primeira coisa que o analisador confere: o fuzz \
                 gastaria o tempo dele numa recusa só. Regere com SEELE_REGERAR_SEMENTES=1 \
                 cargo test -p seele-proto --test sementes_do_fuzz"
            );
        }
    }
}

#[test]
fn as_sementes_no_disco_sao_as_que_o_codigo_gera() {
    regerar_se_pedido();
    let mut divergencias = Vec::new();
    for (alvo, geradas) in sementes() {
        let achadas = no_disco(alvo);
        for (nome, bytes) in &geradas {
            match achadas.get(nome) {
                None => divergencias.push(format!("falta fuzz/sementes/{alvo}/{nome}")),
                Some(no_disco) if no_disco != bytes => divergencias.push(format!(
                    "fuzz/sementes/{alvo}/{nome} difere do que o código gera hoje"
                )),
                Some(_) => {}
            }
        }
        for nome in achadas.keys() {
            if !geradas.contains_key(nome) {
                divergencias.push(format!(
                    "fuzz/sementes/{alvo}/{nome} está no disco e o código não a gera: \
                     apague-a, ou acrescente quem a gera em `sementes()`"
                ));
            }
        }
    }
    assert!(
        divergencias.is_empty(),
        "as sementes do fuzz não são as que o código gera hoje — um fio que mudou, ou \
         uma semente editada à mão:\n  {}\n\
         Regere com SEELE_REGERAR_SEMENTES=1 cargo test -p seele-proto --test sementes_do_fuzz",
        divergencias.join("\n  ")
    );
}

/// As sementes de um alvo, que `sementes()` tem de ter.
fn do_alvo<'a>(todas: &'a BTreeMap<&'static str, DoAlvo>, alvo: &str) -> &'a DoAlvo {
    todas
        .get(alvo)
        .unwrap_or_else(|| panic!("`sementes()` não tem o alvo «{alvo}»"))
}

#[test]
fn toda_semente_e_uma_entrada_que_o_alvo_aceita() {
    // Uma semente recusada logo na entrada ensina ao fuzz só a recusa. Cada uma
    // tem de passar pelo analisador do alvo dela.
    let todas = sementes();

    for (nome, bytes) in do_alvo(&todas, "control_frame") {
        let aceita =
            decode::<ClientMessage>(bytes).is_ok() || decode::<ServerMessage>(bytes).is_ok();
        assert!(
            aceita,
            "a semente control_frame/{nome} não é um quadro que o `decode` aceite"
        );
    }
    for (nome, bytes) in do_alvo(&todas, "media_header") {
        assert!(
            MediaHeader::decode(bytes).is_ok(),
            "a semente media_header/{nome} não é um datagrama que o `decode` aceite"
        );
    }
    for (nome, bytes) in do_alvo(&todas, "version_negotiation") {
        let versao = bytes.first().copied().expect("a semente tem um byte");
        assert!(
            seele_proto::version::confere_o_carimbo(versao).is_ok(),
            "a semente version_negotiation/{nome} é uma versão que a negociação recusa"
        );
    }
    for (nome, bytes) in do_alvo(&todas, "uri") {
        let texto = std::str::from_utf8(bytes).expect("um convite é texto");
        assert!(
            uri::analisar(texto).is_ok()
                || uri::analisar_no_navegador(texto, ORIGEM_DOS_TESTES).is_ok()
                || matches!(uri::codigo_do_link(texto), Some(Ok(_)))
                || matches!(
                    uri::link_curto_do_texto(texto, ORIGEM_DOS_TESTES),
                    Some(Ok(_))
                ),
            "a semente uri/{nome} não é um convite, um link do navegador, um link da \
             sala nem um link curto que se leia: {texto}"
        );
    }
    for (nome, bytes) in do_alvo(&todas, "datagrama_do_encontro") {
        let aceita = encontro::analisar(bytes).is_some()
            || encontro::ler_aqui(bytes).is_some()
            || encontro::analisar2(bytes).is_some()
            || encontro::ler_resposta2(bytes).is_some()
            || encontro::analisar3(bytes).is_some()
            || encontro::ler_resposta3(bytes).is_some();
        assert!(
            aceita,
            "a semente datagrama_do_encontro/{nome} não é um pedido nem uma resposta, de \
             nenhuma das três versões, que se leia"
        );
    }
    for (nome, bytes) in do_alvo(&todas, "sinal_do_encontro") {
        let texto = std::str::from_utf8(bytes).expect("o sinal é texto");
        assert!(
            bytes.len() <= encontro::LIMITE_DO_SINAL,
            "a semente sinal_do_encontro/{nome} passa do teto do corpo"
        );
        assert!(
            encontro::ler_pedido_do_sinal(texto).is_some()
                || encontro::ler_resposta_do_sinal(texto).is_some(),
            "a semente sinal_do_encontro/{nome} não é um pedido nem uma resposta do sinal: {texto}"
        );
    }
    // O envelope: a tabela do D4, conferida aqui sem o `seele-enlace`. Uma tag
    // de cada, e cada corpo no tamanho da tag dele.
    for (nome, bytes) in do_alvo(&todas, "envelope") {
        let (tag, corpo) = bytes.split_first().expect("o envelope tem a tag");
        let certo = match tag {
            0x00 => (1..=16 * 1024).contains(&corpo.len()),
            0x01 => corpo.is_empty(),
            0x02 => corpo.len() == 4,
            0x03 => corpo.len() <= 512,
            // O crédito: o limite em 8 bytes, nem mais nem menos (Δ8).
            0x04 => corpo.len() == 8,
            _ => false,
        };
        assert!(certo, "a semente envelope/{nome} não é um envelope do D4");
    }
    // E o crédito tem semente: sem ela o fuzz começa sem nenhum `0x04` válido,
    // e o ramo que o lê só seria achado por sorte.
    assert!(
        do_alvo(&todas, "envelope")
            .iter()
            .any(|(_, bytes)| bytes.first() == Some(&0x04)),
        "o alvo envelope não tem semente do crédito 0x04"
    );
}

#[test]
fn toda_semente_do_control_frame_passa_pela_propriedade_do_alvo() {
    // **O alvo reprovou no CI com uma entrada que ninguém tinha visto**, porque
    // o fuzz não rodava em lugar nenhum. As sementes passam aqui pela mesma
    // propriedade que o alvo confere — o mesmo arquivo —, no `cargo test` dos
    // três sistemas, sem o nightly: a entrada que reprovou é uma delas.
    let todas = sementes();
    let do_controle = do_alvo(&todas, "control_frame");
    assert!(
        do_controle.contains_key(NOME_DO_RELATO_COM_NAN),
        "a semente control_frame/{NOME_DO_RELATO_COM_NAN} saiu de `sementes()`, e é ela que \
         prende a propriedade do alvo ao caso que o fuzz achou"
    );
    for (nome, bytes) in do_controle {
        let conferida = std::panic::catch_unwind(|| propriedade_do_control_frame::conferir(bytes));
        assert!(
            conferida.is_ok(),
            "a semente control_frame/{nome} reprova na propriedade do alvo \
             (fuzz/propriedades/control_frame.rs): o `cargo +nightly fuzz run control_frame` \
             do ci.yml reprovaria com ela na primeira entrada. O pânico está logo acima"
        );
    }
}

#[test]
fn o_relato_com_nan_e_lido_e_e_o_servidor_que_o_recusa() {
    // O que a propriedade do alvo supõe, dito aqui para o dia em que mudar: o
    // `decode` **aceita** um relato com `NaN`, a mensagem não é igual a ela
    // mesma, e quem recusa o número é `Recepcao::confere`, no servidor.
    let achado = relato_com_nan();
    let Ok(ClientMessage::RelatoDeRecepcao(relato)) = decode::<ClientMessage>(&achado) else {
        panic!("a entrada que o fuzz achou deixou de ser lida como um relato de recepção");
    };
    assert!(
        relato.jitter_ms.is_some_and(f32::is_nan),
        "o relato lido não tem mais `NaN` no jitter: {relato:?}"
    );
    #[allow(
        clippy::eq_op,
        reason = "a mensagem comparada com ela mesma é a pergunta"
    )]
    let igual_a_si = relato == relato;
    assert!(
        !igual_a_si,
        "um relato com `NaN` passou a ser igual a si mesmo, e a propriedade do alvo pode \
         voltar a comparar as mensagens"
    );
    assert_eq!(
        relato.confere(),
        Err(seele_proto::signal::RecepcaoRecusada::Jitter),
        "o `confere` do servidor deixou de recusar o `NaN` que o `decode` aceita"
    );
    // E os bytes voltam iguais: o `NaN` atravessa a ida e volta bit a bit.
    let quadro_de_novo = quadro(&ClientMessage::RelatoDeRecepcao(relato));
    assert_eq!(
        achado.get(..quadro_de_novo.len()),
        Some(quadro_de_novo.as_slice()),
        "o relato lido não se escreve de volta como os bytes de que saiu"
    );
}

/// Os nomes dos `[[bin]]` de `fuzz/Cargo.toml`.
fn alvos_do_fuzz() -> Vec<String> {
    let manifesto =
        std::fs::read_to_string(raiz().join("fuzz/Cargo.toml")).expect("fuzz/Cargo.toml é legível");
    let mut alvos = Vec::new();
    let mut num_bin = false;
    for linha in manifesto.lines().map(str::trim) {
        if linha.starts_with('[') {
            num_bin = linha == "[[bin]]";
            continue;
        }
        if !num_bin {
            continue;
        }
        if let Some(valor) = linha
            .strip_prefix("name")
            .map(str::trim_start)
            .and_then(|resto| resto.strip_prefix('='))
        {
            alvos.push(valor.trim().trim_matches('"').to_owned());
        }
    }
    alvos
}

#[test]
fn todo_alvo_do_fuzz_tem_sementes() {
    // O job de fuzz do `ci.yml` roda cada alvo a partir de
    // `fuzz/sementes/<alvo>`, e o libFuzzer recusa uma pasta que não existe. Um
    // alvo novo sem semente reprovaria lá, no Actions; aqui reprova antes.
    let alvos = alvos_do_fuzz();
    assert!(
        !alvos.is_empty(),
        "não achei nenhum `[[bin]]` em fuzz/Cargo.toml, e isso não é aprovação"
    );
    let geradas = sementes();
    for alvo in &alvos {
        assert!(
            geradas.contains_key(alvo.as_str()),
            "o alvo de fuzz «{alvo}» não tem sementes em `sementes()`, e o job de fuzz do \
             ci.yml o rodaria a partir de uma pasta que não existe"
        );
    }
}

#[test]
fn as_sementes_ficam_fora_do_conversor_de_fim_de_linha() {
    // As sementes são conferidas byte a byte, e o `* text=auto eol=lf` do
    // `.gitattributes` normaliza CRLF para LF no commit de tudo o que o Git
    // achar que é texto. Um quadro de controle sem byte nulo, com um 0x0D 0x0A
    // no meio, sairia do commit com um byte a menos, e o clone limpo
    // reprovaria a conferência sem ninguém ter mexido em nada.
    let regras = std::fs::read_to_string(raiz().join(".gitattributes"))
        .expect("o .gitattributes da raiz é legível");
    let protegidas = regras
        .lines()
        .map(str::trim)
        .filter(|linha| !linha.starts_with('#'))
        .any(|linha| {
            let mut campos = linha.split_whitespace();
            campos.next() == Some("fuzz/sementes/**") && campos.any(|campo| campo == "-text")
        });
    assert!(
        protegidas,
        "o .gitattributes não tem a linha `fuzz/sementes/** -text`, e uma semente que o Git \
         tome por texto pode perder bytes no commit"
    );
}
