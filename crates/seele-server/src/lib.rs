//! `seeled` — the SEELE daemon. One instance is a **server Central**.
//!
//! `specs/04-servidor-seele.md` names three subsystems, and they are real module
//! boundaries rather than decoration:
//!
//! | Subsystem | Responsibility | Module |
//! |---|---|---|
//! | **PERMISSIONS** | Identity, authentication, sessions, roles | [`session`] |
//! | **MEDIA** | Media routing, forwarding, bandwidth | [`voice_room`] |
//! | **PERSISTENCE** | Persistent state, history, migrations | M3 |
//!
//! M2 builds PERMISSIONS's handshake and MEDIA's forwarding, with one fixed
//! voice room and no persistence.
//!
//! # Why this is a library as well as a binary
//!
//! `specs/10-convencoes.md` puts protocol coverage under "integration tests with
//! an in-process server". The acceptance criterion for M2 — three clients in a
//! voice room — therefore runs in CI, on a machine with no sound card and no second
//! host.

#![cfg_attr(
    test,
    allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)
)]

use std::net::SocketAddr;
use std::sync::Arc;

use anyhow::{Context, Result};
use seele_proto::ids::VoiceRoomId;

pub mod admissao;
pub mod alcance;
pub mod aparencia_publica;
pub mod autorizacao;
pub mod campainha;
pub mod cargos;
pub mod cego;
pub mod copia;
pub mod entradas_pela_ponte;
pub mod frame;
pub mod frota;
pub mod hospedagem;
pub mod maquinas;
pub mod midia;
pub mod mods;
pub mod nuvem;
pub mod pares;
pub mod perda_de_subida;
pub mod perfis;
pub mod permissions;
pub mod persistence;
pub mod portaria;
#[cfg(test)]
pub(crate) mod rastro_de_teste;
pub mod recepcao;
pub(crate) mod selos;
pub mod server;
pub mod session;
pub mod sinal;
pub mod taxa;
pub mod tela;
pub mod tls;
pub mod transfer;
pub mod transporte;
pub mod tuneis;
pub mod voice_room;

/// O vocabulário de fio de um ponto de encontro, e **só** ele.
///
/// Existe porque quem diagnostica a rede precisa
/// escrever e ler estes datagramas, e a regra de dependência do ADR 0002 não
/// deixa uma casca ver `seele-proto`.
///
/// # A lista é explícita, e o que ficou de fora é o ponto
///
/// `responder`, `responder_em`, `Vizinhanca` e `alcancavel` **não** saem daqui.
/// Eles são a política antiamplificação do ADR 0022 — até onde um `LEVE` pode
/// apontar, que portas são recusadas, o que faz o ponto de encontro calar — e
/// essa decisão é de quem opera um ponto de encontro, não de uma casca. Um
/// `pub use seele_proto::encontro;` inteiro os levava junto, e com eles a casca
/// passava a poder montar um refletor e escolher a política dele.
///
/// O que sai é o formato dos 96 bytes, que não tem decisão dentro.
///
/// # `check-deps` é cego para esta classe
///
/// `cargo xtask check-deps` lê o grafo do Cargo, e uma reexportação não é uma
/// aresta do Cargo. Alargar esta lista **não** faz o `check-deps` reprovar, e
/// quem contar com ele para pegar isto não vai pegar. A guarda é esta lista e a
/// revisão dela.
///
/// Note a diferença para [`alcance::encontro`], que é o **degrau 4** do lado do
/// anfitrião: aquele decide, este só escreve e lê datagramas.
pub mod encontro {
    /// O que a produção do diagnóstico usa: os construtores, o leitor da
    /// resposta, o tamanho fixo e a marca.
    pub use seele_proto::encontro::{furo, ler_aqui, leve, onde, Marca, TAMANHO};

    /// O que só o ponto de encontro de mentira do `mod testes` usa, para poder
    /// fazer o papel de um.
    ///
    /// `analisar` lê um pedido e **não julga o destino** — a frase é da
    /// documentação dele, e é por isso que ele pode sair e `responder_em` não:
    /// o julgamento é a política, e um duplo que herdasse a política do serviço
    /// público deixaria de ser um duplo, com a `Vizinhanca` escolhida por quem
    /// escreveu o teste. `aqui` monta a resposta, campo a campo, como o serviço
    /// a monta.
    pub use seele_proto::encontro::{analisar, aqui, Pedido};
}

/// Length of an Ed25519 public key, in bytes.
pub const PUBLIC_KEY_LEN: usize = seele_proto::control::PUBLIC_KEY_LEN;

/// Onde moram o código de um MOD e os arquivos que ele escreve.
///
/// **Duas raízes, e não uma** — plano de isolamento de 18/09, P0 «arquivos
/// mutáveis de servidores diferentes compartilham caminho».
///
/// Antes havia um caminho só, e o `dados/` saía de dentro dele:
/// `config/mods/<autor>/<nome>/dados`. Toda instância hospedada nesta máquina
/// recebia a mesma raiz, então o mesmo MOD em dois servidores lia e escrevia
/// **nos mesmos arquivos** — enquanto o `dados` chave-valor já estava
/// separado, corretamente, em bancos diferentes. Um avatar gravado num
/// servidor aparecia no outro.
///
/// A divisão segue o que cada metade é:
///
/// - **o pacote é imutável e conferido por hash.** Dois servidores que exigem
///   os mesmos bytes podem compartilhá-lo, e compartilhar é o certo: são os
///   mesmos bytes;
/// - **os arquivos são da instância.** Eles nascem de quem usa aquele
///   servidor, e não têm nada a ver com outro.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RaizesDosMods {
    /// Onde os pacotes verificados moram, por identificador.
    pub pacotes: std::path::PathBuf,
    /// Onde os arquivos mutáveis **desta instância** moram, por identificador.
    pub dados: std::path::PathBuf,
}

impl RaizesDosMods {
    /// A pasta do pacote com **estes bytes**.
    ///
    /// Por hash e não por identificador — plano de isolamento de 18/09, P1.
    /// Dois servidores desta máquina podem exigir conteúdos diferentes do
    /// mesmo MOD, e por identificador só um cabia: atualizar para um deixava o
    /// outro exigindo bytes que saíram do disco.
    #[must_use]
    // O nome literal, e não a constante do `seele-core`: este crate não o
    // tem na árvore, e puxá-lo para cá por uma palavra seria pagar uma
    // dependência inteira por ela. Quem guarda a constante é
    // `seele_core::mods::PACOTES`, e o guarda abaixo prende as duas juntas.
    pub fn pacote_de(&self, hash: &str) -> std::path::PathBuf {
        self.pacotes.join("mod-packages").join(hash)
    }

    /// A pasta mutável deste MOD, nesta instância.
    #[must_use]
    pub fn dados_de(&self, id: &str) -> std::path::PathBuf {
        self.dados.join(id)
    }
}

/// How a server is configured.
///
/// `specs/04-servidor-seele.md` describes a TOML file; M2 takes the same fields
/// as a struct and leaves parsing for M3, when there is persistent state worth
/// configuring.
#[derive(Debug, Clone)]
pub struct ServerConfig {
    /// Onde os MODs deste servidor moram em disco, se houver.
    ///
    /// `None` desliga MODs inteiramente, e é o padrão: um servidor que nunca
    /// ouviu falar de MOD não deve ganhar uma thread de interpretador por
    /// existir. ADR 0045.
    pub mods_dir: Option<RaizesDosMods>,
    /// De onde o dono, à distância, faz este servidor buscar os MODs
    /// (protocolo 19): o catálogo do SEELE com a chave embutida, e outro só
    /// nos testes. Sem flag no `seeled`, de propósito. Ver
    /// [`mods::a_distancia::FonteDoCatalogo`].
    pub catalogo_de_mods: mods::a_distancia::FonteDoCatalogo,
    /// What this server is called.
    pub name: String,
    /// Where to listen. UDP; QUIC needs no second port.
    ///
    /// O padrão é `[::]`, e a diferença importa: um socket IPv6 de pilha dupla
    /// atende as duas famílias, e `0.0.0.0` atende só IPv4. Era `0.0.0.0` até o
    /// degrau 2 do ADR 0022 — e por isso um servidor não atendia em IPv6 nem
    /// quando as duas pontas tinham. Ver [`alcance::abrir_escuta`].
    pub listen: SocketAddr,
    /// The one voice room M2 offers.
    pub voice_room: VoiceRoomId,
    /// Its display name.
    pub voice_room_name: String,
    /// How many people fit in it.
    pub voice_room_limit: u16,
    /// Nicknames that arrive as Observador rather than Pessoa.
    ///
    /// M3 brought real accounts, so this is now only a bootstrap convenience:
    /// somebody has to be able to configure the first roles before there is an
    /// operator to do it. Authorisation itself is PERMISSIONS's, always.
    pub observers: Vec<String>,
    /// Where PERSISTENCE keeps the database.
    pub database: crate::persistence::Location,
    /// Where the attachment blobs live. ADR 0027.
    ///
    /// `None` derives it: `anexos/` beside the database file. Beside it, and
    /// **not inside it** — a blob in SQLite frees pages without shrinking the
    /// file, so the worst case on disk would become the historical high-water
    /// mark rather than the ceiling, which is the one property this whole
    /// decision was taken for.
    ///
    /// Nothing to derive from means no attachments: a server in memory has no
    /// directory to own, and the honest answer to a transfer is
    /// `AttachmentRefusal::Unavailable` rather than a folder appearing in
    /// whatever directory the process happened to start in. Tests that want
    /// attachments say where.
    pub anexos: Option<std::path::PathBuf>,
    /// Onde moram as imagens dos perfis (foto e capa; 0.19,
    /// `docs/0.19/perfis-oficiais.md` §2).
    ///
    /// `None` deriva, como os [`Self::anexos`]: `perfis/` ao lado do banco, e
    /// nada num banco em memória — o envio é recusado com `SemPastaDePerfis`.
    /// **A sala pessoal diz a dela** (ADR 0068): o banco é de memória, mas sem
    /// pasta nenhuma imagem de perfil subia, e o cartão de quem está na
    /// ligação saía sem a capa que o mesmo cartão tem num servidor. A pasta é
    /// temporária e da sala ([`hospedagem::Hospedagem::iniciar_sala`]).
    pub perfis: Option<std::path::PathBuf>,
    /// Quanto a subida desta máquina carrega, em bits por segundo.
    ///
    /// O §5.1 do desenho de compartilhamento de tela pôs este número no meio do
    /// teto do vídeo — `caminho de quem hospeda × 60% ÷ N espectadores` —, e é
    /// a perna que estourava sem ser medida: com o servidor encaminhando, quem
    /// sobe N cópias é esta máquina.
    ///
    /// **Declarado, não medido**, e a diferença viaja no fio. `None` é o caso
    /// comum e quer dizer que ninguém sabe: a admissão daqui cai na hipótese de
    /// `crate::tela::CAMINHO_DO_SERVER_BPS` e o `HostUplink` sai **zero**, que
    /// pelo protocolo é «não medi» e não «zero bit por segundo». Ver
    /// `crate::tela::caminho_no_fio`.
    pub caminho_bps: Option<u32>,
    /// A partir de que versão do protocolo o anúncio de MODs sai.
    ///
    /// O padrão é [`seele_proto::mods::VERSAO_DO_ANUNCIO`] e **quase ninguém
    /// deve mexer nisto**. Nasceu por uma razão que tinha data de validade, e a
    /// data passou: enquanto a versão global do protocolo não alcançava a do
    /// anúncio, nenhum par conseguia aceitar coisa nenhuma, e sem esta porta o
    /// caminho verdadeiro — servidor de produção anunciando, cliente de
    /// produção aceitando — não rodava em lugar nenhum, nem em teste.
    ///
    /// **Desde 14/09/2026 o padrão já é alcançável** (`PROTOCOL_VERSION` subiu
    /// para 5 na integração conjunta com a malha), e os testes da costura em
    /// `crates/seele-conformance/tests/aceite_dos_mods.rs` correm sem tocar
    /// neste campo. O que sobrou para ele é o outro lado: **subir** o limiar,
    /// para exercitar o ramo dormente de propósito em vez de deixá-lo apodrecer
    /// — «existir não é funcionar».
    ///
    /// # O que baixar isto custa
    ///
    /// Mandar o anúncio a um par que não conhece a variante **mata o fluxo de
    /// controle dele**: o postcard indexa variante por posição, e um quadro
    /// desconhecido desloca a leitura para sempre. É a tela preta sem mensagem
    /// nenhuma. Por isso quem baixa o valor está declarando que as duas pontas
    /// são a mesma build — verdade num teste do workspace, e só nele. O
    /// arranque avisa no log de quem hospeda quando isto acontece.
    ///
    /// Não há como configurar isto de fora: [`ServerConfig`] não é
    /// desserializada de arquivo nenhum.
    pub versao_do_anuncio: u8,
    /// O que «mensagem confirmada» promete sobreviver. R14.
    ///
    /// O padrão é [`crate::persistence::Durabilidade::Normal`] — sobrevive à
    /// queda do processo, e não a uma queda de energia. Ver o doc daquele enum
    /// para a escolha e o que cada lado custa.
    pub durabilidade: crate::persistence::Durabilidade,
    /// Quantos dias de histórico este servidor guarda, se ele limita. R15.
    ///
    /// `None` é ilimitado, que é o padrão que `specs/04-servidor-seele.md`
    /// escreve. Um número liga a limpeza periódica — ver
    /// [`spawn_retencao`].
    ///
    /// # Por que ela é opcional, e por que ela precisa existir
    ///
    /// `Messages::prune` existia e **nada em produção a chamava**: a busca por
    /// chamadas encontrava só teste. Um servidor auto-hospedado crescia para
    /// sempre e a única saída era editar o banco à mão. R15 da revisão da v15.
    ///
    /// Opcional porque apagar conversa é decisão de quem hospeda, e o padrão do
    /// produto é guardar. Ligá-la é uma escolha com consequência, e a
    /// consequência é irreversível.
    pub retencao_em_dias: Option<u32>,
    /// De quanto em quanto tempo o teto da tela do uso justo é relido
    /// ([`persistence::tela_teto`]). O padrão é [`tela::RELEITURA_DO_TETO`];
    /// os testes encurtam, para não esperar meio minuto.
    pub releitura_do_teto: std::time::Duration,
    /// A identidade TLS, quando quem sobe o servidor já tem uma.
    ///
    /// `None` é o caso de sempre: lida do banco, ou gerada e guardada nele
    /// ([`tls::Identity::load_or_create`]). A sala pessoal passa a dela, feita
    /// da chave da pessoa por [`tls::Identity::da_semente`]. Essa **nunca vai
    /// para o banco**: é a chave da pessoa, e não a do servidor, e um banco que a
    /// guardasse seria uma segunda cópia da `identity.key` fora do lugar que o
    /// ADR 0017 protege.
    ///
    /// [`Daemon::bind`] a tira daqui antes de a configuração ir para as
    /// sessões, então nenhuma sessão segura a chave.
    pub identidade: Option<tls::Identity>,
    /// Quando este servidor é a sala pessoal de alguém, de quem ela é.
    ///
    /// `None` é todo servidor de sempre. Com uma [`recepcao::Sala`], o aperto
    /// de mão ganha a fase do toque (ADR 0059): quem liga é segurado até quem
    /// recebe decidir, e quem recebe entra sem tocar. A recepção fica em
    /// [`server::Server::recepcao`].
    pub sala: Option<recepcao::Sala>,
    /// O proprietário deste servidor, pela impressão da chave dele
    /// (`key_fingerprint`, 64 hexadecimais), declarado pela máquina que hospeda
    /// (ADR 0064). `None` não declara nada: o servidor sobe sem dono, ou com o
    /// que o banco já tem, e o arranque diz isso no registro
    /// (`cargos::aviso_sem_dono`). No `seeled`, `--proprietario <hex64>`.
    pub proprietario: Option<String>,
    /// **O modo local** (E9): atende só em loopback e não sobe a escada do
    /// ADR 0022 — nenhum UPnP, PCP nem ponto de encontro. O alcance relatado é
    /// [`alcance::Degrau::SoEstaMaquina`].
    ///
    /// Só quem constrói a configuração o liga (as provas, a build de teste do
    /// app, por `Hospedagem::iniciar_local`). **Nunca é padrão de produto e
    /// nunca vem da rede**: [`ServerConfig`] não é desserializada de lugar
    /// nenhum. Com ele, o `listen` é trocado por `127.0.0.1` na mesma porta,
    /// e o `::1` não é atendido (uma ponta, um socket).
    pub modo_local: bool,
    /// Se o servidor apresenta as pontas de um túnel de jogo uma à outra, para o
    /// caminho direto (a malha). **Padrão: ligado.**
    ///
    /// Desligado, o servidor não apresenta ninguém e todo túnel vai pela
    /// estrela, repassado por ele: é o que uma prova usa para forçar o caminho
    /// da estrela, e o que serve a quem hospeda e não quer a malha. A malha é
    /// alívio, nunca dependência: todo túnel funciona pela estrela.
    ///
    /// Quem apresenta as pontas é [`crate::tuneis::apresentar`], que lê a cópia
    /// guardada em [`crate::server::Server`].
    pub malha_para_tuneis: bool,
    /// **A nuvem de quem hospeda** (ADR 0075): o arquivo da credencial do SFU
    /// da Cloudflare e a base da API. `None` é o caminho de hoje para tudo, e
    /// é o padrão. Com ela, os membros 15 que sabem mandam a voz e a tela
    /// pela nuvem enquanto o arquivo disser que ela vale.
    pub nuvem: Option<crate::nuvem::ConfigDaNuvem>,
    /// **Quanto uma máquina de jogo aceita pode sumir antes de a metade de
    /// servidor ouvir `MaquinaSumiu`** (API 8 parte 7, a reserva). **Padrão:
    /// 60 s**, o prazo curto da spec. O servidor não passa a posse sozinho:
    /// ele só acorda a metade de servidor, que decide.
    pub prazo_da_maquina_sumida: std::time::Duration,
    /// **Nasce cego** (ADR 0076; no `seeled`, `--cego`): o texto, os anexos,
    /// a voz e a tela chegam cifrados com a chave do grupo, que este servidor
    /// não tem. Gravado no banco: um banco cego sobe cego mesmo com `false`, e
    /// um banco com mensagens em claro não nasce cego (não há conversão).
    pub cego: bool,
}

/// O padrão de [`ServerConfig::prazo_da_maquina_sumida`].
pub const PRAZO_DA_MAQUINA_SUMIDA: std::time::Duration = std::time::Duration::from_secs(60);

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            // Neutro, como todo o resto do que a pessoa lê: quem sobe um
            // `seeled` sem configurar nome vê «Servidor» e não o vocabulário
            // que saiu da interface. Os dois clientes que hospedam de dentro
            // passam «Casa» e nunca chegam aqui.
            name: "Servidor".into(),
            listen: SocketAddr::from((
                std::net::Ipv6Addr::UNSPECIFIED,
                seele_proto::transport::DEFAULT_PORT,
            )),
            voice_room: VoiceRoomId(1),
            // A sala que todo servidor nasce com. Este nome **aparece na
            // tela** de quem entra, e ficou para trás na troca de vocabulário
            // porque ela varreu `apps/` e a TUI, e não o servidor.
            voice_room_name: "SALA 1".into(),
            voice_room_limit: 15,
            observers: Vec::new(),
            database: crate::persistence::Location::Memory,
            // Sem MODs por padrão: uma thread de interpretador é caro demais
            // para um servidor que nunca ouviu falar deles. ADR 0045.
            mods_dir: None,
            catalogo_de_mods: mods::a_distancia::FonteDoCatalogo::default(),
            anexos: None,
            perfis: None,
            caminho_bps: None,
            versao_do_anuncio: seele_proto::mods::VERSAO_DO_ANUNCIO,
            durabilidade: crate::persistence::Durabilidade::default(),
            // Ilimitado, que é o padrão da spec. Ver o campo.
            retencao_em_dias: None,
            releitura_do_teto: tela::RELEITURA_DO_TETO,
            // A de sempre: a do banco.
            identidade: None,
            // Um servidor de sempre, e não uma sala pessoal.
            sala: None,
            // Ninguém declarado: quem hospeda declara (o app, a sala, o
            // `--proprietario` do `seeled`).
            proprietario: None,
            // A escada sobe, como sempre: o modo local é só de quem o pede.
            modo_local: false,
            // Ligada: a malha alivia o anfitrião, e a estrela cobre o resto.
            malha_para_tuneis: true,
            prazo_da_maquina_sumida: PRAZO_DA_MAQUINA_SUMIDA,
            // Sem nuvem: só quem hospeda a configura.
            nuvem: None,
            // Em claro, como sempre: cego só quem nasce cego.
            cego: false,
        }
    }
}

/// Os segundos UNIX de agora.
fn agora_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

/// Relê o teto da tela do uso justo a cada `intervalo`
/// ([`tela::RELEITURA_DO_TETO`] por padrão) e avisa as sessões quando ele
/// muda.
///
/// A frota grava a chave por outro processo (`seeled tela-teto`), com este
/// servidor no ar; e o teto vence sozinho na virada do mês, sem ninguém
/// gravar nada. As duas mudanças só se veem relendo, e reler uma linha a cada
/// meio minuto é mais simples e mais robusto que um aviso entre processos.
/// Ver [`persistence::tela_teto`].
fn spawn_teto_da_tela(
    persistence: Arc<tokio::sync::Mutex<persistence::Persistence>>,
    atual: Arc<std::sync::Mutex<Option<persistence::tela_teto::TetoDaTela>>>,
    events: tokio::sync::broadcast::Sender<server::Event>,
    intervalo: std::time::Duration,
) {
    tokio::spawn(async move {
        let mut relogio =
            tokio::time::interval(intervalo.max(std::time::Duration::from_millis(10)));
        relogio.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            relogio.tick().await;
            let lido = {
                let banco = persistence.lock().await;
                persistence::tela_teto::vigente(&banco, agora_unix())
            };
            let teto = match lido {
                Ok(teto) => teto,
                Err(erro) => {
                    tracing::warn!(%erro, "o teto da tela não se releu; fica o de antes");
                    continue;
                }
            };
            let mudou = {
                let mut guarda = atual.lock().unwrap_or_else(|e| e.into_inner());
                let mudou = *guarda != teto;
                *guarda = teto;
                mudou
            };
            if mudou {
                match teto {
                    Some(t) => tracing::info!(
                        altura = t.altura,
                        quadros = t.quadros,
                        ate = t.ate,
                        "uso justo: a tela deste servidor tem teto"
                    ),
                    None => tracing::info!("uso justo: a tela deste servidor está livre"),
                }
                let _ = events.send(server::Event::TetoDaTela { teto });
            }
        }
    });
}

/// Quantas horas entre duas limpezas de retenção.
///
/// Seis, e não uma: a janela é medida em dias, então o instante da limpeza não
/// precisa de precisão nenhuma — e uma passada de hora em hora seria seis vezes
/// mais I/O para apagar as mesmas linhas.
const INTERVALO_DA_RETENCAO: std::time::Duration = std::time::Duration::from_secs(6 * 60 * 60);

/// Liga a limpeza periódica do histórico. R15.
///
/// # Por que ela é uma tarefa, e não um passo do arranque
///
/// Porque um servidor fica de pé por semanas. Uma limpeza só no arranque
/// atenderia quem reinicia todo dia e ninguém mais — e quem hospeda em casa, que
/// é para quem este produto é, é justamente quem não reinicia.
///
/// A primeira passada acontece **ao ligar**, antes do primeiro intervalo: quem
/// acabou de escolher uma janela de retenção espera que ela valha para o que já
/// está lá, e não daqui a seis horas.
///
/// # O que ela apaga, e o que ela não
///
/// Mensagens mais velhas que a janela, por [`persistence::messages::Messages::prune`].
/// **Não** apaga anexos nem dados de MOD: os blobs têm o teto e a expiração
/// deles (ADR 0027), e o volume de MOD deliberadamente não tem quota (ADR 0048).
/// Uma limpeza que decidisse sobre os três seria uma limpeza escolhendo por quem
/// hospeda em duas coisas que ele já decidiu.
fn spawn_retencao(
    persistence: Arc<tokio::sync::Mutex<persistence::Persistence>>,
    dias: u32,
    events: tokio::sync::broadcast::Sender<server::Event>,
) {
    // Zero é «ilimitado» para o `prune`, e chegar aqui com zero seria uma tarefa
    // acordando de seis em seis horas para não fazer nada.
    if dias == 0 {
        tracing::warn!("retenção de zero dia é ilimitada; a limpeza não foi ligada");
        return;
    }
    tokio::spawn(async move {
        let mut relogio = tokio::time::interval(INTERVALO_DA_RETENCAO);
        relogio.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            relogio.tick().await;
            let apagadas = {
                let mut guarda = persistence.lock().await;
                let messages = persistence::messages::Messages::new(&mut guarda);
                match messages.prune(dias) {
                    Ok(quantas) => quantas,
                    Err(erro) => {
                        // **Dito, e não engolido.** Uma retenção que falha em
                        // silêncio é um disco que enche com quem hospeda achando
                        // que a limpeza está funcionando.
                        tracing::error!(%erro, dias, "a limpeza de histórico falhou");
                        continue;
                    }
                }
            };
            if apagadas > 0 {
                tracing::info!(
                    apagadas,
                    dias,
                    "histórico além da janela de retenção apagado"
                );
                // A sala fica sabendo: uma casca que tem a última página na tela
                // está mostrando mensagens que já não existem. Sem este aviso, a
                // próxima busca de histórico as perderia sem explicação.
                let _ = events.send(server::Event::HistoricoApagado { apagadas });
            }
        }
    });
}

/// Where the blobs go, given where the database is.
///
/// `anexos/` beside `seele.db`. A database with no file — the in-memory one
/// tests use — has nowhere to put them, and says so instead of guessing.
#[must_use]
pub fn diretorio_de_anexos(config: &ServerConfig) -> Option<std::path::PathBuf> {
    if let Some(escolhido) = &config.anexos {
        return Some(escolhido.clone());
    }
    match &config.database {
        persistence::Location::File(path) => Some(
            path.parent()
                .unwrap_or_else(|| std::path::Path::new("."))
                .join("anexos"),
        ),
        persistence::Location::Memory => None,
    }
}

/// Onde as imagens dos perfis moram: `perfis/` ao lado de `seele.db`
/// (`docs/0.19/perfis-oficiais.md`, §2), endereçadas pelo SHA-256.
///
/// O mesmo padrão de [`diretorio_de_anexos`], e pela mesma razão: ao lado, e não
/// dentro do banco. Um banco em memória não tem pasta, e diz isso em vez de
/// adivinhar — o envio é recusado com `SemPastaDePerfis`, e a migração marca a
/// imagem como `falhou:nao-gravada`. A não ser que a configuração diga uma
/// ([`ServerConfig::perfis`], a da sala pessoal): essa vence.
#[must_use]
pub fn diretorio_de_perfis(config: &ServerConfig) -> Option<std::path::PathBuf> {
    if let Some(escolhida) = &config.perfis {
        return Some(escolhida.clone());
    }
    match &config.database {
        persistence::Location::File(path) => Some(
            path.parent()
                .unwrap_or_else(|| std::path::Path::new("."))
                .join(persistence::perfis::PASTA_DAS_IMAGENS),
        ),
        persistence::Location::Memory => None,
    }
}

/// Creates the configured voice room and its Channel if they are not there yet.
///
/// M2 kept these in the config struct; M3 keeps them in PERSISTENCE so a restart
/// finds the same room rather than rebuilding it. Idempotent, because it runs
/// on every boot.
///
/// # A server opens with somewhere to go
///
/// This is what stops a fresh server being a screen that does not explain
/// itself. A room with na sala de voz offers nowhere to speak and no canal to write in;
/// the person who pressed **HOSPEDAR AQUI** looks at an empty list and has no
/// way to tell a working server from a broken one. So the first boot writes a
/// Channel called `geral` and one voice room bound to it, and there is somewhere to
/// stand from the first second.
///
/// # Why here, and not in the migration
///
/// A migration would look cheaper — one more `INSERT` in migration 1 — and it
/// is the wrong place, for two reasons that only show up later.
///
/// **A migration is irreversible and append-only** ([`persistence::schema`]). The
/// name of a voice room is not: `ClientMessage::RenameVoiceRoom` exists, and the whole
/// point of hosting your own server is that the rooms are yours. Seeded content
/// baked into a schema version would be a name the operator can change and the
/// history of the schema still claims.
///
/// **The voice room's name and limit come from [`ServerConfig`]**, which a migration
/// cannot see. Migrations run inside PERSISTENCE, before there is a config to
/// consult, and passing one in would make "which SQL is this database at" depend
/// on a runtime value.
///
/// `INSERT OR IGNORE` is what keeps it honest on the second boot: a voice room that
/// has since been renamed keeps its new name, because the conflicting insert is
/// skipped rather than applied.
///
/// # Why a flag, and not only `INSERT OR IGNORE`
///
/// Because the identifiers are written out by hand, `INSERT OR IGNORE` means
/// "unless row 1 is taken" — and once a channel can be **destroyed**, row 1 stops
/// being taken. A server whose operator destroyed `geral` on purpose, after a
/// confirmation promising that nothing brings it back, would find it again at
/// the next restart: same name, same identifier, empty. That is the product
/// contradicting its own confirmation with a `systemctl restart`, and it is not
/// a case `INSERT OR IGNORE` can tell apart from a first boot.
///
/// So the question this asks changed from "is row 1 free" to "has this database
/// ever been seeded", which is the question it always meant. The flag survives
/// deletion because nothing deletes it.
///
/// A database seeded by an older build has no flag and still has its rooms:
/// the first boot on this code writes the flag and the two inserts do nothing,
/// which is what `INSERT OR IGNORE` was already for.
const SEMEADO: &str = "semeado";

fn seed(persistence: &mut persistence::Persistence, config: &ServerConfig) -> Result<()> {
    let connection = persistence.connection();
    let ja: i64 = connection.query_row(
        "SELECT COUNT(*) FROM configuracao WHERE chave = ?1",
        [SEMEADO],
        |linha| linha.get(0),
    )?;
    if ja > 0 {
        return Ok(());
    }

    connection.execute(
        "INSERT OR IGNORE INTO channels (id, name) VALUES (1, 'geral')",
        [],
    )?;
    connection.execute(
        "INSERT OR IGNORE INTO voice_rooms (id, name, member_limit, channel_id)
         VALUES (?1, ?2, ?3, 1)",
        rusqlite::params![
            i64::from(config.voice_room.get()),
            config.voice_room_name,
            i64::from(config.voice_room_limit)
        ],
    )?;
    connection.execute(
        "INSERT INTO configuracao (chave, valor) VALUES (?1, '1')",
        [SEMEADO],
    )?;
    Ok(())
}

/// Os datagramas do ponto de encontro que chegam ao socket do servidor.
///
/// O enlace separa pelo primeiro byte o que não é STUN nem DTLS (RFC 7983) e
/// entrega aqui, uma vez por ponta. O `Daemon` o guarda numa caixa para que o
/// degrau 4 possa abri-lo, largá-lo e abri-lo de novo (`alcance::encontro`).
pub type CaixaDoEnc = Arc<tokio::sync::Mutex<tokio::sync::mpsc::Receiver<(SocketAddr, Vec<u8>)>>>;

/// A running server.
pub struct Daemon {
    /// O socket do servidor e todas as conexões WebRTC que passam por ele.
    ponta: transporte::Ponta,
    config: Arc<ServerConfig>,
    pilha: alcance::Pilha,
    /// O que chega ao socket e não é WebRTC: o ENC/3 do degrau 4.
    enc: Option<CaixaDoEnc>,
    fingerprint: String,
    /// A impressão do certificado DTLS efêmero, só numa sala pessoal.
    dtls_da_sala: Option<[u8; 32]>,
    registry: Arc<session::Registry>,
    server: Arc<server::Server>,
    voice_rooms: Arc<voice_room::VoiceRooms>,
}

impl Daemon {
    /// Binds the endpoint and starts the voice room task.
    ///
    /// # Errors
    ///
    /// Fails if the certificate cannot be generated or the socket cannot bind.
    pub async fn bind(mut config: ServerConfig) -> Result<Self> {
        // PERSISTENCE first: the handshake needs accounts before it can answer
        // anybody, and migrations run at boot (specs/04-servidor-seele.md).
        // A identidade TLS também mora nele, então ele vem antes dela.
        // **Com a durabilidade escolhida**, e não com um padrão escondido num
        // pragma. Ver `persistence::Durabilidade`: o que «confirmada» promete é
        // decisão de quem hospeda, e a frase que descreve a promessa mora no
        // mesmo lugar que a escolha.
        let mut persistence =
            persistence::Persistence::abrir_com(&config.database, config.durabilidade)?;
        tracing::info!(
            durabilidade = config.durabilidade.pragma(),
            "{}",
            config.durabilidade.promessa()
        );
        seed(&mut persistence, &config)?;

        // **O proprietário, antes de a primeira conexão existir** (ADR 0064):
        // não há mais «a primeira conta vira Comandante». Quem hospeda declara
        // o dono pela impressão da chave; sem declaração, o registro diz o que
        // fazer.
        if let Some(impressao) = &config.proprietario {
            cargos::declarar_proprietario(&persistence, impressao)
                .context("o proprietário declarado não foi gravado")?;
        } else if let Some(aviso) = cargos::aviso_sem_dono(&persistence) {
            tracing::warn!("{aviso}");
        }

        // **O servidor cego** (ADR 0076): nasce com `--cego`, ou sobe cego
        // porque o banco é cego. Antes de qualquer conexão, e antes da nuvem:
        // as duas juntas não sobem.
        let cego =
            cego::Cego::subir(&mut persistence, config.cego, config.nuvem.is_some())?.map(Arc::new);

        // Lida do banco, não gerada a cada vez. Sem isto, reiniciar o servidor
        // trocava a chave e todo cliente já conectado via `A CHAVE DO SERVIDOR
        // MUDOU` — o alerta bloqueante do ADR 0003 — e era recusado. O aviso
        // reservado para ataque disparando num reinício de rotina é como se
        // ensina a ignorá-lo.
        //
        // A sala pessoal traz a dela, e ela sai da configuração aqui: as
        // sessões recebem a configuração, e não precisam da chave.
        // A identidade que veio na configuração pode ser a de uma sala (a
        // semente da pessoa, `Identity::da_semente`); a do banco, nunca: uma
        // chave guardada que não é P-256 é recusada (R1).
        let dada = config.identidade.is_some();
        let identity = match config.identidade.take() {
            Some(identidade) => identidade,
            None => tls::Identity::load_or_create(
                &persistence,
                vec!["localhost".into(), config.listen.ip().to_string()],
            )?,
        };
        // **O que se apresenta no enlace** (D3): no `seeled`, o certificado
        // longo do banco é o DTLS, e a impressão é a de sempre; na sala, DTLS
        // efêmero e a apresentação `0x03` assinada. Uma chave guardada que não
        // é P-256 para aqui, com a frase, e nada é regerado (R1).
        let no_enlace = identity.no_enlace(dada)?;
        let sala = !no_enlace.apresentacao.is_empty();
        // A impressão do DTLS efêmero da sala, que ela diz ao ponto de encontro
        // no `ATENDE` (ADR 0068): o navegador a escreve antes de fechar o DTLS.
        let dtls_da_sala = sala.then(|| no_enlace.certificado.impressao());
        let impressao = no_enlace.impressao;
        let fingerprint = if sala {
            // A impressão da sala é a da chave, e não a do DTLS efêmero.
            no_enlace
                .impressao
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect()
        } else {
            identity.fingerprint()
        };
        drop(identity);

        // O socket de `alcance::abrir_escuta`, com o `IPV6_V6ONLY` escrito à
        // mão: `[::]` em pilha dupla, como sempre. O enlace é dono dele daqui em
        // diante (STUN, DTLS e o ENC/3 dividem a porta, RFC 7983).
        if config.modo_local {
            config.listen = SocketAddr::from(([127, 0, 0, 1], config.listen.port()));
            tracing::info!(escuta = %config.listen, "modo local: sem escada, só loopback");
        }
        let (socket, pilha) = alcance::abrir_escuta(config.listen)?;

        // **O balde antes do `Rtc`** (D2). O enlace o consulta antes de criar
        // um par para um Binding novo; ver `taxa::Portaria::admite`, que olha
        // sem gastar. `try_lock`: o motor do enlace não espera. Ocupada — a
        // sessão gastando uma ficha naquele instante —, o Binding é recusado e
        // quem liga repete o check em seguida.
        let portaria = Arc::new(tokio::sync::Mutex::new(taxa::Portaria::nova()));
        let anfitriao = transporte::ConfigDoAnfitriao {
            certificado: no_enlace.certificado,
            apresentacao: no_enlace.apresentacao,
            admitir: {
                let portaria = Arc::clone(&portaria);
                Arc::new(move |ip| {
                    portaria
                        .try_lock()
                        .is_ok_and(|mut portaria| portaria.admite(ip, std::time::Instant::now()))
                })
            },
        };
        let ponta = transporte::Ponta::de_socket(socket, Some(anfitriao))
            .with_context(|| format!("could not bind {}", config.listen))?;
        let enc = ponta
            .mensagens_enc()
            .map(|caixa| Arc::new(tokio::sync::Mutex::new(caixa)));
        tracing::info!(?pilha, escuta = %ponta.local_addr(), "o servidor está atendendo");
        // **A sonda de subida degradada** (ADR 0044), dita uma vez: o enlace
        // não mede perda nem congestionamento. Ver `tela::LeituraDaConexao`.
        tracing::info!(
            "a sonda de subida da 0.17 não vê perda nem congestionamento (o enlace não os mede): \
             ela fica parada na estimativa de partida, sem subir nem descer, e a subida não é \
             anunciada como medida"
        );

        // Before the mutex, because opening it sweeps the directory against the
        // table and both are still ours alone at this point. ADR 0027 wants the
        // ceiling standing before the first connection, not after.
        let anexos = match diretorio_de_anexos(&config) {
            Some(root) => Some(Arc::new(transfer::Vault::open(root, &persistence)?)),
            None => {
                tracing::info!("anexos: sem diretório, este servidor não guarda arquivo");
                None
            }
        };

        // **Os perfis do MOD PERFIS viram perfis do produto** (0.19,
        // `docs/0.19/perfis-oficiais.md`, §4), e o MOD sai desligado.
        //
        // **Antes do portão `ligados_de_outra_api`**, lá embaixo: um PERFIS de
        // uma API que esta linha não roda, ligado num banco antigo, impediria a
        // subida — e os perfis dele ficariam presos num servidor que não sobe.
        // E antes do mutex, como os anexos: o banco ainda é só nosso, e nenhuma
        // sessão pode ver um perfil pela metade. Não falha: um erro do banco
        // vira o relatório «migração incompleta» para quem hospeda, e a
        // próxima subida tenta de novo.
        {
            let dados_do_perfis = config
                .mods_dir
                .as_ref()
                .map(|raizes| raizes.dados_de(perfis::migracao::MOD_DOS_PERFIS));
            perfis::migracao::na_subida(
                &persistence,
                dados_do_perfis.as_deref(),
                diretorio_de_perfis(&config).as_deref(),
            );
            // A varredura dos órfãos de `perfis/` **depois** da migração:
            // antes, ela apagaria o que a migração copiou e ainda não gravou.
            // Uma falha só deixa arquivos sobrando, e é dita.
            if let Err(erro) = perfis::imagens::varrer_orfaos(
                diretorio_de_perfis(&config).as_deref(),
                &persistence,
            ) {
                tracing::error!(%erro, "perfis: a varredura das imagens órfãs falhou");
            }
        }

        // **Antes do mutex**, pela mesma razão que os anexos acima: o banco
        // ainda é nosso sozinho aqui, e o número tem de estar de pé antes da
        // primeira conexão. Um erro de leitura não impede o servidor de subir —
        // sem memória ele cai na ordem de sempre, que é o comportamento de
        // antes desta memória existir.
        //
        // **Só a memória que vale aqui** (0.17): medida na mesma rede, há
        // menos de `IDADE_MAXIMA`, pela linha 2, e grampeada no teto da
        // memória. A da 0.16 (só o número) não é usada.
        let rede = crate::persistence::subida::rede_de_agora();
        let memoria = crate::persistence::subida::lembrada_aqui(
            &persistence,
            crate::persistence::subida::agora(),
            rede.as_deref(),
        );
        let subida_lembrada = match memoria {
            Ok(Ok(bps)) => Some(bps),
            Ok(Err(porque)) => {
                tracing::info!(
                    ?porque,
                    "a subida medida guardada não vale nesta rede ou já envelheceu; não é usada"
                );
                None
            }
            Err(erro) => {
                tracing::warn!(%erro, "não deu para ler a subida medida do arranque anterior");
                None
            }
        };
        let caminho_do_arranque = tela::caminho_do_arranque(subida_lembrada, config.caminho_bps);
        match subida_lembrada {
            Some(bps) => tracing::info!(bps, "a sonda começa da subida medida da última vez"),
            None => tracing::info!(
                bps = caminho_do_arranque,
                "nenhuma subida medida que valha aqui; o arranque usa o declarado ou a hipótese"
            ),
        }

        // **O aviso de quem baixou o limiar do anúncio.** Ver
        // `ServerConfig::versao_do_anuncio`: abaixo da versão global, o anúncio
        // sai para pares que podem não conhecer a variante, e o fluxo de
        // controle deles morre sem uma palavra. É verdade num teste do
        // workspace, onde as duas pontas são a mesma build, e é um defeito em
        // qualquer outro lugar — então ele aparece no log.
        if config.versao_do_anuncio < seele_proto::mods::VERSAO_DO_ANUNCIO {
            tracing::warn!(
                limiar = config.versao_do_anuncio,
                padrao = seele_proto::mods::VERSAO_DO_ANUNCIO,
                "este servidor anuncia MODs abaixo da versão em que o anúncio viaja; \
                 um par publicado que receba o quadro perde o fluxo de controle"
            );
        }

        // O teto da tela do uso justo, como está agora: a primeira sessão já
        // o recebe, sem esperar a primeira releitura.
        let teto_da_tela = Arc::new(std::sync::Mutex::new(
            persistence::tela_teto::vigente(&persistence, agora_unix()).unwrap_or_else(|erro| {
                tracing::warn!(%erro, "o teto da tela não se leu; a tela sobe livre");
                None
            }),
        ));
        let persistence = Arc::new(tokio::sync::Mutex::new(persistence));

        let (events, _) = tokio::sync::broadcast::channel(server::ANEL_DO_BARRAMENTO);
        let writes = server::spawn_writer(Arc::clone(&persistence), events.clone());
        // **A retenção, quando quem hospeda a escolheu.** R15: `Messages::prune`
        // existia e nada em produção a chamava, então um servidor
        // auto-hospedado crescia para sempre e a única saída era editar o banco
        // à mão.
        if let Some(dias) = config.retencao_em_dias {
            spawn_retencao(Arc::clone(&persistence), dias, events.clone());
        }
        // A recepção da sala pessoal, quando este servidor é uma, ligada ao
        // mesmo barramento das sessões: é por ele que o desligar chega a quem
        // está dentro. E ligada a quem grava, que apaga o texto quando uma
        // ligação começa e quando ela acaba.
        let recepcao = config.sala.map(|sala| {
            Arc::new(recepcao::Recepcao::da_sala(sala, events.clone()).com_escrita(writes.clone()))
        });
        // O ator da nuvem, ligado ao barramento antes de a primeira conexão
        // poder começar uma tela.
        let nuvem = config
            .nuvem
            .clone()
            .map(|nuvem| crate::nuvem::Nuvem::iniciar(nuvem, events.subscribe()));
        let server = Arc::new(server::Server {
            mods_dir: config.mods_dir.clone(),
            conjunto_a_distancia: mods::a_distancia::ConjuntoADistancia::com_a_fonte(
                config.catalogo_de_mods.clone(),
            ),
            persistence,
            events,
            writes,
            slots: Arc::new(tokio::sync::Mutex::new(server::Slots::default())),
            occupancy: Arc::new(tokio::sync::Mutex::new(server::Occupancy::default())),
            presentes: Arc::new(tokio::sync::Mutex::new(server::Presentes::default())),
            subida: Arc::new(tokio::sync::Mutex::new(match subida_lembrada {
                Some(bps) => crate::tela::Subida::partindo_de(bps),
                None => crate::tela::Subida::nova(),
            })),
            portaria,
            atrasos: Arc::new(server::Atrasos::default()),
            desconhecidas: Arc::new(server::MensagensDesconhecidas::default()),
            desassentamentos: Arc::new(server::Desassentamentos::default()),
            telas: Arc::new(tokio::sync::Mutex::new(server::Telas::default())),
            pares: Arc::new(tokio::sync::Mutex::new(pares::Pares::nova())),
            tuneis: std::sync::Mutex::new(tuneis::Tuneis::default()),
            maquinas: std::sync::Mutex::new(maquinas::Maquinas::default()),
            malha_para_tuneis: config.malha_para_tuneis,
            prazo_da_maquina_sumida: config.prazo_da_maquina_sumida,
            anexos,
            perfis: diretorio_de_perfis(&config),
            caminho_bps: config.caminho_bps,
            teto_da_tela: Arc::clone(&teto_da_tela),
            selos: Arc::default(),
            versao_do_anuncio: config.versao_do_anuncio,
            esperas: Arc::new(std::sync::Mutex::new(mods::volume::Esperas::default())),
            mods_em_curso: Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
            pacotes_conferidos: Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
            avisador: Arc::new(crate::mods::aviso::Avisador::default()),
            avisador_de_maquinas: Arc::new(crate::mods::aviso::Avisador::default()),
            impressao,
            recepcao,
            nuvem,
            cego,
        });

        // Os MODs deste servidor, se houver pasta. ADR 0045.
        //
        // Aqui e não no `Daemon`: é o servidor montado que tem banco e
        // barramento, que são as duas coisas de que o despachante precisa. E
        // fica **depois** do `Server` existir, porque um MOD que reagisse a um
        // evento antes de haver sala reagiria a uma sala que não existe.
        if let Some(pasta_dos_mods) = &config.mods_dir {
            let banco = server.persistence.lock().await;
            // A API e o tema das linhas habilitadas antes das migrações 14
            // e 16, lidos dos bytes do hash numa leitura só. Antes de montar
            // qualquer anúncio, e ditos no registro quando não se preenchem
            // (D-fio-7, D-api-8).
            for queixa in crate::mods::preencher_api_e_tema(&banco, pasta_dos_mods) {
                tracing::warn!("MOD habilitado sem API ou tema conhecidos — {queixa}");
            }
            // E as permissões que cada MOD declara, para os cargos
            // autorizarem as ações dele (ADR 0064).
            for queixa in crate::mods::gravar_permissoes_declaradas(&banco, pasta_dos_mods) {
                tracing::warn!("MOD habilitado sem permissões gravadas — {queixa}");
            }
        }

        // **Um MOD ligado de uma API que esta linha não roda não deixa subir**
        // (achado do diagnóstico da 0.15.1). Cada visita seria recusada com
        // `ModsDeOutraApi` antes da portaria, e quem hospeda não veria batida
        // nenhuma: um servidor no ar que recusa todo mundo em silêncio. O app
        // já recusa antes de hospedar; o `seeled` subido direto sobre um banco
        // legado caía nisso. Aqui o erro diz qual MOD e o que fazer.
        if crate::mods::anuncio::o_anuncio_alcanca_alguem(config.versao_do_anuncio) {
            let de_outra_api = {
                let banco = server.persistence.lock().await;
                crate::mods::ligados_de_outra_api(&banco)?
            };
            if !de_outra_api.is_empty() {
                return Err(crate::mods::ModsDeOutraApiLigados { mods: de_outra_api }.into());
            }
        }

        if let Some(pasta_dos_mods) = config.mods_dir.clone() {
            let ligados = {
                let banco = server.persistence.lock().await;
                crate::persistence::mods::enabled(&banco).unwrap_or_default()
            };
            // O par, e não só o identificador: é o hash que diz **quais bytes**
            // este servidor exige, e outro servidor desta máquina pode exigir
            // outros do mesmo MOD.
            let exigidos: Vec<(String, String)> = ligados
                .into_iter()
                .map(|ligado| (ligado.id, ligado.hash))
                .collect();

            // **Com a pasta dos MODs, o despachante sobe sempre**, mesmo sem MOD
            // ligado. Só subia com algum, e o caminho normal do app é o outro:
            // HOSPEDAR AQUI e depois ligar o MOD. Sem o despachante, o MOD
            // ligado assim não recebia momento nenhum e as permissões dele nunca
            // eram gravadas — o CRIAR do Multiplayer desligado para a própria
            // anfitriã (e2e da API 8, 31/10; `tests/mod_ligado_com_o_servidor_de_pe.rs`).
            let (fontes, queixas) = crate::mods::carregar_do_disco(&pasta_dos_mods, &exigidos);
            let fontes = crate::mods::os_que_rodam_aqui(fontes, server.cego.is_some());
            for queixa in queixas {
                // Um MOD habilitado que não abre é dito em voz alta. O
                // silêncio aqui seria quem hospeda perguntando dias depois
                // por que a sala não faz o que ele ligou.
                tracing::error!("MOD habilitado e não carregado — {queixa}");
            }
            let (despachante, recusados) = crate::mods::despacho::Despachante::iniciar(fontes);
            for (id, falha) in recusados {
                tracing::error!(mod_id = %id, %falha, "MOD recusado ao subir; a sala sobe sem ele");
            }
            tokio::spawn(crate::mods::despacho::acompanhar(
                server.events.subscribe(),
                server.events.downgrade(),
                Arc::clone(&server.persistence),
                despachante,
                pasta_dos_mods.clone(),
                Arc::clone(&server.avisador),
                Arc::downgrade(&server),
            ));
        }

        // Desligar um MOD fecha os túneis dele, e uma mudança de cargo ou de
        // conjunto confere de novo quem está dentro. Com `Weak`: a tarefa não
        // segura o servidor de pé.
        tokio::spawn(tuneis::acompanhar_os_mods(Arc::downgrade(&server)));

        spawn_teto_da_tela(
            Arc::clone(&server.persistence),
            teto_da_tela,
            server.events.clone(),
            config.releitura_do_teto,
        );

        // A aparência que o dono manda pelo painel (2.0.5): só na frota, onde
        // o banco mora em `<id>/seele.db` e o dono está declarado. Ver
        // `frota`.
        if let (persistence::Location::File(banco), Some(dono)) =
            (&config.database, &config.proprietario)
        {
            if let Some((caixa, id)) = frota::caixa_do_banco(banco) {
                frota::vigiar_a_caixa(Arc::downgrade(&server), caixa, id, dono.clone());
            }
        }

        // Held seats have to be released even if nobody reconnects, or a server
        // slowly fills with places kept for people who left for good.
        let sweeper = Arc::clone(&server.slots);
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(std::time::Duration::from_secs(30));
            loop {
                ticker.tick().await;
                let freed = sweeper.lock().await.sweep(std::time::Instant::now());
                if freed > 0 {
                    tracing::info!(freed, "expired seats released");
                }
            }
        });

        // Uma tarefa por sala de voz, criada quando alguém entra. Antes havia
        // exatamente uma, a da sala de voz do `ServerConfig`, e toda sessão segurava
        // esse único remetente: correto enquanto um servidor tinha uma sala,
        // silenciosamente errado no instante em que passou a poder ter duas.
        let voice_rooms = Arc::new(voice_room::VoiceRooms::new(
            caminho_do_arranque,
            server.events.clone(),
        ));
        // A ponte da nuvem entrega a voz aos membros antigos pelas salas.
        if let Some(nuvem) = &server.nuvem {
            nuvem.salas(Arc::clone(&voice_rooms));
        }

        Ok(Self {
            ponta,
            config: Arc::new(config),
            pilha,
            enc,
            fingerprint,
            dtls_da_sala,
            registry: Arc::new(session::Registry::new()),
            server,
            voice_rooms,
        })
    }

    /// The address actually bound. Useful when the port was left as zero.
    ///
    /// # Errors
    ///
    /// Never since 0.17: the link knows its address. Kept as `Result` for the
    /// callers.
    pub fn local_addr(&self) -> Result<SocketAddr> {
        Ok(self.ponta.local_addr())
    }

    /// Se este servidor é cego (ADR 0076).
    #[must_use]
    pub fn e_cego(&self) -> bool {
        self.server.cego.is_some()
    }

    /// The certificate fingerprint a client pins. ADR 0003.
    ///
    /// No `seeled`, a do certificado DTLS, a mesma do banco e da 0.16. Na sala
    /// pessoal, a da chave dela (o SHA-256 dos 32 bytes), porque o DTLS da sala
    /// é efêmero.
    #[must_use]
    pub fn fingerprint(&self) -> &str {
        &self.fingerprint
    }

    /// **A impressão do certificado DTLS desta sala pessoal** (o SHA-256 do
    /// DER), ou `None` num servidor guardado.
    ///
    /// O DTLS da sala é efêmero (ADR 0063): [`Self::fingerprint`] é a da chave
    /// da pessoa, e não a dele. O nativo vê o certificado e confere a
    /// apresentação depois; o navegador só fecha o DTLS com a impressão escrita
    /// antes, e por isso a sala a diz ao ponto de encontro no `ATENDE` (ADR
    /// 0068). É pista: quem autentica a sala é a apresentação `0x03`, que a
    /// chave dela assina sobre esta mesma impressão.
    #[must_use]
    pub const fn impressao_dtls_da_sala(&self) -> Option<[u8; 32]> {
        self.dtls_da_sala
    }

    /// A ponta do enlace: o socket do servidor, para o degrau 4 do ADR 0022
    /// mandar o ENC/3 e furar o NAT pela porta em que o servidor atende.
    ///
    /// Até a 0.16 era o «espelho», um segundo descritor só de escrita, porque o
    /// quinn não emprestava o socket. O enlace é sans-IO e é dono dele: o mesmo
    /// socket escreve e lê o ENC/3 ([`Self::mensagens_enc`]).
    #[must_use]
    pub fn ponta(&self) -> transporte::Ponta {
        self.ponta.clone()
    }

    /// Os datagramas do ENC/3 que chegam ao socket do servidor. `None` só se o
    /// enlace já os tiver entregue a outro dono, o que este crate não faz.
    #[must_use]
    pub fn mensagens_enc(&self) -> Option<CaixaDoEnc> {
        self.enc.clone()
    }

    /// Que famílias de endereço esta escuta alcança. Degrau 2 do ADR 0022.
    ///
    /// Quem hospeda precisa poder dizer isto a quem está na frente da tela: um
    /// servidor que caiu para IPv4 é um servidor que ninguém só-IPv6 alcança, e essa
    /// é a diferença entre "não conecta" e "não conecta **porque**".
    #[must_use]
    pub fn pilha(&self) -> alcance::Pilha {
        self.pilha
    }

    /// Se este servidor está no modo local (só loopback, sem escada).
    #[must_use]
    pub fn modo_local(&self) -> bool {
        self.config.modo_local
    }

    /// A impressão digital lida direto do banco, sem subir servidor.
    ///
    /// É o que `seeled convite` precisa: o operador está com o servidor parado
    /// quando gera um convite, e o link tem de carregar a mesma impressão que
    /// o servidor vai apresentar depois.
    ///
    /// # Errors
    ///
    /// Falha se o banco não responder ou não tiver identidade ainda.
    pub fn fingerprint_do_banco(persistence: &persistence::Persistence) -> Result<String> {
        let cert: Vec<u8> = persistence.connection().query_row(
            "SELECT valor FROM configuracao WHERE chave = 'tls_cert'",
            [],
            |linha| linha.get(0),
        )?;
        Ok(seele_proto::transport::certificate_fingerprint(&cert))
    }

    /// A política de admissão deste server.
    ///
    /// # Errors
    ///
    /// Falha se o banco não responder.
    pub fn politica_de_admissao(&self) -> Result<admissao::Politica> {
        let guard = self
            .server
            .persistence
            .try_lock()
            .map_err(|_| anyhow::anyhow!("o banco está ocupado"))?;
        admissao::Politica::carregar(&guard)
    }

    /// Accepts connections until the link closes.
    ///
    /// One task per connection, as `specs/04-servidor-seele.md` requires. A
    /// connection arrives here already past ICE and DTLS: the link refused
    /// what did not pass its gates (integrity, the per-IP wait, the per-IP and
    /// total ceilings, and [`taxa::Portaria::admite`]). The native client and
    /// the browser arrive the same way since 0.17.
    ///
    /// # Errors
    ///
    /// Returns when the link is closed.
    pub async fn run(&self) -> Result<()> {
        while let Some(conexao) = self.ponta.aceitar().await {
            let config = Arc::clone(&self.config);
            let registry = Arc::clone(&self.registry);
            let server = Arc::clone(&self.server);
            let voice_rooms = Arc::clone(&self.voice_rooms);

            tokio::spawn(async move {
                let peer = conexao.remote_address();
                tracing::info!(%peer, "link unverified");

                if let Err(error) =
                    session::serve(conexao, config, registry, server, voice_rooms).await
                {
                    tracing::info!(%peer, %error, "session closed");
                }
            });
        }
        Ok(())
    }

    /// Borrows the shared state, for tests and for tooling.
    #[must_use]
    pub fn server(&self) -> &Arc<server::Server> {
        &self.server
    }

    /// As salas de voz vivas, for tests and for tooling.
    ///
    /// Existe para que um teste de ponta a ponta possa ler os contadores de uma
    /// sala — em particular o do guarda de sessão, que é a única prova de que
    /// uma conexão velha morreu **e foi barrada**, e não de que ela simplesmente
    /// não chegou a morrer. Ver [`voice_room::VoiceRooms::contadores`].
    #[must_use]
    pub fn voice_rooms(&self) -> &Arc<voice_room::VoiceRooms> {
        &self.voice_rooms
    }

    /// How many messages PERSISTENCE holds on o canal.
    ///
    /// The counterpart of [`Self::mensagens_da_linha`], and the one that answers
    /// "did anything get lost": a page is capped, a count is not. See
    /// [`persistence::messages::Messages::count`].
    ///
    /// # Errors
    ///
    /// Fails if the database is busy or does not answer.
    pub async fn quantas_mensagens(&self, channel: seele_proto::ids::ChannelId) -> Result<u64> {
        let mut guard = self.server.persistence.lock().await;
        persistence::messages::Messages::new(&mut guard).count(channel)
    }

    /// What PERSISTENCE actually recorded on o canal, newest first.
    ///
    /// One page, capped at [`persistence::messages::MAX_PAGE`] like every other
    /// reader of history — [`Self::quantas_mensagens`] is what counts.
    ///
    /// # Why this exists, and why it is not `Persistence::connection()`
    ///
    /// `docs/pendencias.md` #1 is a delivery bug, and a delivery bug has two
    /// legs: what the server **took in** and what it **handed out**. Measuring
    /// only the second leg cannot tell a message that was never stored from one
    /// that was stored and never sent, and those two have nothing in common but
    /// the symptom. So a test needs to see the first leg.
    ///
    /// The pendência recorded the obstacle as `Persistence::connection()` being
    /// `pub(crate)`. Making it public would have worked and would have been the
    /// wrong trade: it hands out a `rusqlite::Connection`, and from that moment
    /// the schema is the contract. A test that writes its own `SELECT` goes on
    /// passing after a migration renames a column and starts asserting about a
    /// table nobody meant it to know.
    ///
    /// This asks the question instead of the storage: *what is on this Channel?*
    /// It goes through [`persistence::messages::Messages`] — the same reader the
    /// session uses for `FetchHistory` — so a test and a client see the same
    /// answer by construction, and the schema stays behind the crate wall.
    ///
    /// # Errors
    ///
    /// Fails if the database is busy or does not answer.
    pub async fn mensagens_da_linha(
        &self,
        channel: seele_proto::ids::ChannelId,
        limite: u16,
    ) -> Result<Vec<persistence::messages::StoredMessage>> {
        let mut guard = self.server.persistence.lock().await;
        persistence::messages::Messages::new(&mut guard).history(channel, None, limite)
    }

    /// Para de aceitar e fecha o enlace, **na hora e sem avisar ninguém**.
    ///
    /// Síncrono de propósito: é o que o `Drop` de quem hospeda pode chamar, e
    /// um `drop` não espera nada. Quem estava dentro lê a conexão caindo, e não
    /// um motivo. Quem pode esperar chama [`Self::encerrar_avisando`], que avisa
    /// cada sessão antes e só então chega aqui.
    pub fn shutdown(&self) {
        self.ponta.fechar();
    }

    /// Avisa cada sessão de que o servidor vai cair, espera elas se
    /// despedirem até `prazo`, e só então fecha o enlace.
    ///
    /// # O defeito que isto conserta
    ///
    /// Quem hospeda saía por [`Self::shutdown`], e quem estava dentro lia uma
    /// queda de transporte: a casca dizia «não foi possível alcançar o
    /// servidor», e a bateria batia cinco minutos numa porta que ninguém ia
    /// atender. O protocolo tinha a frase certa, `ServerShuttingDown`, e ninguém
    /// a mandava.
    ///
    /// # Como
    ///
    /// Difunde [`server::Event::ServidorEncerrando`] com `reason`. Cada sessão o
    /// atende no braço da expulsão: escreve `Disconnecting { reason }`, espera
    /// até 1 s pela entrega (`session::despedir`) e fecha a conexão.
    ///
    /// A espera é pela **ponta**: ela volta quando não sobra conexão nenhuma
    /// nela ([`transporte::Ponta::conexoes_vivas`]), o que quer dizer que cada
    /// sessão se despediu e fechou. O prazo é o teto: uma conexão ainda no
    /// aperto, que não assinou o barramento, ou um par que não confirma a
    /// entrega, é fechada sem aviso pelo [`Self::shutdown`] do fim.
    pub async fn encerrar_avisando(
        &self,
        reason: seele_proto::control::DisconnectReason,
        prazo: std::time::Duration,
    ) {
        // Sem sessão nenhuma escutando, o `send` falha, e não há a quem avisar.
        let _ = self
            .server
            .events
            .send(server::Event::ServidorEncerrando { reason });
        if tokio::time::timeout(prazo, self.sem_conexoes())
            .await
            .is_err()
        {
            tracing::info!(
                conexoes = self.ponta.conexoes_vivas(),
                ?prazo,
                "o prazo da despedida acabou com conexões ainda na ponta: estas fecham agora, \
                 sem aviso"
            );
        }
        self.shutdown();
    }

    /// Volta quando a ponta não tem conexão nenhuma, nem no aperto.
    async fn sem_conexoes(&self) {
        while self.ponta.conexoes_vivas() > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    }

    /// Espera o enlace terminar de fechar as conexões.
    ///
    /// `shutdown` sinaliza e volta na hora. **O socket só volta ao sistema
    /// quando a última cópia da ponta cai** (o `Daemon`, a tarefa de aceitação
    /// e o degrau 4): quem vai reabrir a porta em seguida larga o `Daemon`
    /// depois disto, como `Hospedagem::encerrar` faz.
    pub async fn wait_idle(&self) {
        self.sem_conexoes().await;
    }
}

/// `$SEELE_ENCONTRO` nos testes deste crate: trocada com trava, e devolvida
/// pelo `Drop`.
///
/// A variável é do processo, e o `libtest` roda os testes deste binário em
/// paralelo, no mesmo processo. Dois testes a trocam:
/// `um_ponto_de_encontro_fora_do_ar_nao_atrapalha_nada` (`hospedagem.rs`) e
/// `desligar_o_degrau_4_e_uma_variavel_de_ambiente` (`alcance/encontro.rs`).
/// Cada um a devolvia à mão, no fim: um pânico no meio deixava a troca para os
/// testes seguintes, e nada impedia os dois de trocá-la ao mesmo tempo.
///
/// O molde é o `AmbienteDoEncontro` de `quarto_pelo_link.rs`, com uma
/// diferença: lá a `vaga` já serializa o binário inteiro, e aqui quem
/// serializa é a trava que o guarda segura.
///
/// # Quem sobe hospedagem também a toma
///
/// Todo teste deste crate que chama `Hospedagem::iniciar` toma o guarda com o
/// degrau 4 desligado ([`AmbienteDoEncontro::sem_degrau_4`]). Antes eles só
/// liam a variável, sem trava, e sem ela `Convocacao::do_ambiente` caía no
/// ponto de encontro de produção: numa máquina sem IPv4 global, cada rodada
/// registrava um servidor de teste no quarto da VPS. Medido no lote
/// G-servidor da F5: rodados junto com
/// `um_ponto_de_encontro_fora_do_ar_nao_atrapalha_nada`, os oito passavam, e
/// passavam porque liam o `nao` ou o buraco negro que **aquele** teste tinha
/// posto; rodados sem ele, os oito reprovavam no guarda
/// (`alcance::encontro::recusar_a_producao`). Qual ponto cada um usava
/// dependia de quem subia primeiro.
///
/// A trava serializa os que sobem hospedagem. Medido na mesma máquina: os oito
/// em 1,08 s em fila, contra 0,52 s em paralelo.
///
/// # Depois do padrão seguro, por que o `nao` continua
///
/// Desde a decisão (d), `Hospedagem::iniciar` sem a variável já não convoca
/// ponto nenhum. O `nao` explícito e a trava ficam pelo que o padrão não cobre:
/// outros testes deste binário **trocam** a variável — para o buraco negro, e
/// para um IP da VPS no teste do guarda de `iniciar` —, e um teste de
/// hospedagem que subisse sem a trava nesse meio-tempo leria o valor do outro.
#[cfg(test)]
pub(crate) mod ambiente_de_teste {
    use std::sync::{Mutex, MutexGuard, PoisonError};

    use crate::alcance::encontro::VARIAVEL;

    /// A trava de quem troca `$SEELE_ENCONTRO` nos testes deste crate. Quem a
    /// toma é [`AmbienteDoEncontro::guardar`].
    static TRAVA: Mutex<()> = Mutex::new(());

    /// Guarda `$SEELE_ENCONTRO` e a devolve ao que era quando o teste acaba,
    /// **inclusive em pânico**, e segura a [`TRAVA`] enquanto vive.
    ///
    /// Quem devolve é o `Drop`, e nenhum caminho precisa lembrar de chamar nada
    /// à mão. Crie-o **antes** de qualquer troca, e troque só por ele
    /// ([`Self::pedir`], [`Self::tirar`]).
    ///
    /// # Por que a trava é um campo
    ///
    /// O teste de `hospedagem.rs` é `#[tokio::test] async`, e segura a troca
    /// através de `.await`. Um `let _t = TRAVA.lock()` solto no corpo do teste
    /// faz o clippy reprovar por `await_holding_lock`, e o CI roda o clippy com
    /// `-D warnings`. O campo não dispara o lint, e segura a trava pelo mesmo
    /// tempo que a troca. Ele torna o futuro do teste `!Send`, o que o
    /// `#[tokio::test]` de uma thread aceita.
    ///
    /// A ordem da queda é a que importa: o corpo do `drop` devolve a variável,
    /// e só depois os campos caem, a trava com eles. O próximo teste que a
    /// tomar acha a variável como ela era.
    #[must_use = "a variável só volta quando o guarda cai; soltá-lo na hora a devolve cedo demais"]
    pub(crate) struct AmbienteDoEncontro {
        /// O que `$SEELE_ENCONTRO` era antes: `None` é «não estava definida».
        antes: Option<std::ffi::OsString>,
        /// A trava, segura até o guarda cair.
        _trava: MutexGuard<'static, ()>,
    }

    impl AmbienteDoEncontro {
        /// Toma a [`TRAVA`] e guarda o valor de agora, sem trocar nada.
        ///
        /// Espera quem a tiver. Uma trava envenenada também serve: quem entrou
        /// em pânico com ela já devolveu a variável, pelo `Drop`.
        pub(crate) fn guardar() -> Self {
            Self::guardar_sob(&TRAVA)
        }

        /// [`Self::guardar`] com o degrau 4 desligado (`nao`) até o guarda
        /// cair.
        ///
        /// É o de quem sobe hospedagem e não mede o degrau 4: nenhum pacote
        /// sai para ponto de encontro nenhum, e o de produção nem é lido.
        pub(crate) fn sem_degrau_4() -> Self {
            let ambiente = Self::guardar();
            ambiente.pedir("nao");
            ambiente
        }

        /// [`Self::guardar`], sob a trava que quem chama escolhe.
        ///
        /// Existe para os testes deste módulo: eles seguram a [`TRAVA`] por
        /// fora, para nenhum outro teste trocar a variável no meio da medida, e
        /// o guarda que eles provam toma outra.
        fn guardar_sob(trava: &'static Mutex<()>) -> Self {
            let trava = trava.lock().unwrap_or_else(PoisonError::into_inner);
            Self {
                antes: std::env::var_os(VARIAVEL),
                _trava: trava,
            }
        }

        /// Troca `$SEELE_ENCONTRO` por `valor`, até este guarda cair.
        pub(crate) fn pedir(&self, valor: &str) {
            std::env::set_var(VARIAVEL, valor);
        }

        /// Tira `$SEELE_ENCONTRO` do ambiente, até este guarda cair.
        pub(crate) fn tirar(&self) {
            std::env::remove_var(VARIAVEL);
        }
    }

    impl Drop for AmbienteDoEncontro {
        fn drop(&mut self) {
            match self.antes.take() {
                Some(valor) => std::env::set_var(VARIAVEL, valor),
                None => std::env::remove_var(VARIAVEL),
            }
        }
    }

    #[cfg(test)]
    mod testes {
        use super::*;

        #[test]
        fn o_ambiente_do_encontro_volta_mesmo_quando_o_teste_entra_em_panico() {
            // A `TRAVA` por fora, segura do começo ao fim: nenhum outro teste
            // troca a variável entre o pânico e a conferência. O guarda que se
            // prova toma outra trava, só deste teste: tomar a `TRAVA` por
            // dentro, com ela já tomada aqui, travaria o teste.
            //
            // Sem `AmbienteDoEncontro` por fora: um segundo teria o mesmo
            // `Drop`, e quebraria junto com o guarda que este teste prova.
            static SO_DESTE_TESTE: Mutex<()> = Mutex::new(());
            let _ninguem_mais_troca = TRAVA.lock().unwrap_or_else(PoisonError::into_inner);
            let antes = std::env::var_os(VARIAVEL);

            let resultado = std::panic::catch_unwind(|| {
                let ambiente = AmbienteDoEncontro::guardar_sob(&SO_DESTE_TESTE);
                ambiente.pedir("valor-que-o-panico-nao-pode-deixar-para-tras");
                panic!("pânico provocado de propósito, com a variável já trocada");
            });

            assert!(
                resultado.is_err(),
                "o pânico provocado não aconteceu: este teste não mede nada"
            );
            assert_eq!(
                std::env::var_os(VARIAVEL),
                antes,
                "um teste que entrou em pânico com `$SEELE_ENCONTRO` trocada deixou a troca \
                 para trás: todo teste seguinte deste binário fala com o ponto de encontro \
                 errado"
            );
        }

        #[test]
        fn o_ambiente_do_encontro_segura_a_trava_enquanto_vive() {
            // A trava tem de durar o guarda inteiro, e não só o `guardar`. Uma
            // trava só deste teste, e não a `TRAVA`: a de outro teste em curso
            // deixaria esta conferência passar sem o guarda segurar nada.
            //
            // E a `TRAVA` por fora, como no teste de pânico: o guarda lê a
            // variável ao nascer e a escreve ao cair. Sem ela, este teste lia a
            // variável trocada pelo de pânico e a escrevia de volta depois de
            // o outro a devolver, e o de pânico reprovava com uma frase falsa.
            static SO_DESTE_TESTE: Mutex<()> = Mutex::new(());
            let _ninguem_mais_troca = TRAVA.lock().unwrap_or_else(PoisonError::into_inner);
            let ambiente = AmbienteDoEncontro::guardar_sob(&SO_DESTE_TESTE);

            let tomada = matches!(
                SO_DESTE_TESTE.try_lock(),
                Err(std::sync::TryLockError::WouldBlock)
            );
            drop(ambiente);

            assert!(
                tomada,
                "a trava estava livre com um `AmbienteDoEncontro` vivo: dois testes trocam \
                 `$SEELE_ENCONTRO` ao mesmo tempo, e um lê o valor que o outro pôs"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::persistence::channels::Channels;
    use crate::persistence::{Location, Persistence};

    fn born(config: &ServerConfig) -> Persistence {
        let mut persistence = Persistence::open(&config.database).expect("open");
        seed(&mut persistence, config).expect("seed");
        persistence
    }

    #[test]
    fn a_new_server_opens_with_somewhere_to_go() {
        // A server with na sala de voz offers nowhere to speak and no canal to write in.
        // The person who pressed HOSPEDAR AQUI would look at an empty list with
        // no way to tell a working server from a broken one — and "hospede você
        // mesmo" would be a claim rather than a thing that happens.
        let config = ServerConfig::default();
        let persistence = born(&config);
        let dao = Channels::new(&persistence);

        // `dao` e não `channels`: o local que lista os canais também se chama
        // `channels` depois do rename, e sombrear o DAO com o resultado dele
        // fazia a linha seguinte pedir `voice_rooms()` a um `Vec`.
        let channels = dao.channels().expect("channels");
        assert_eq!(
            channels.len(),
            1,
            "a server opened with no canal: {channels:?}"
        );
        assert_eq!(channels[0].name, "geral");

        let voice_rooms = dao.voice_rooms().expect("voice_rooms");
        assert_eq!(
            voice_rooms.len(),
            1,
            "a server opened with na sala de voz: {voice_rooms:?}"
        );
        assert_eq!(voice_rooms[0].name, config.voice_room_name);
        assert_eq!(voice_rooms[0].limit, config.voice_room_limit);
        assert_eq!(
            voice_rooms[0].channel,
            Some(channels[0].id),
            "the opening voice room has no canal attached to it"
        );
        assert!(
            !voice_rooms[0].password_required,
            "the opening voice room is locked, and nobody has the key"
        );
    }

    #[test]
    fn a_second_boot_does_not_add_a_second_set_of_rooms() {
        // `seed` runs on every boot. Not being idempotent would mean a server
        // that has been restarted twenty times shows twenty `geral`s.
        let directory = tempfile::tempdir().expect("tempdir");
        let config = ServerConfig {
            database: Location::File(directory.path().join("seele.db")),
            ..ServerConfig::default()
        };

        drop(born(&config));
        let persistence = born(&config);

        let channels = Channels::new(&persistence);
        assert_eq!(channels.channels().expect("channels").len(), 1);
        assert_eq!(channels.voice_rooms().expect("voice_rooms").len(), 1);
    }

    #[test]
    fn a_renamed_opening_voice_room_keeps_its_new_name_across_a_restart() {
        // The seed and `RenameVoiceRoom` write the same row, and a seed that
        // overwrote would undo the rename on the next restart — silently, and
        // only for the room the server came with, which is the hardest kind of
        // bug to believe when somebody reports it.
        let directory = tempfile::tempdir().expect("tempdir");
        let config = ServerConfig {
            database: Location::File(directory.path().join("seele.db")),
            ..ServerConfig::default()
        };

        let persistence = born(&config);
        let voice_room = Channels::new(&persistence)
            .voice_rooms()
            .expect("voice_rooms")[0]
            .id;
        Channels::new(&persistence)
            .rename_voice_room(voice_room, "SALA-01 PONTE")
            .expect("rename");
        drop(persistence);

        let persistence = born(&config);
        let voice_rooms = Channels::new(&persistence)
            .voice_rooms()
            .expect("voice_rooms");
        assert_eq!(voice_rooms.len(), 1);
        assert_eq!(voice_rooms[0].name, "SALA-01 PONTE");
    }

    #[test]
    fn a_destroyed_opening_line_does_not_come_back_at_the_next_boot() {
        // The confirmation in front of `apagar_linha` promises that no screen
        // of this product brings the Channel back. A `systemctl restart` is not a
        // screen, and it was bringing this one back: the seed writes `channels`
        // row 1 by hand, `INSERT OR IGNORE` means "unless row 1 is taken", and
        // destroying the Channel is precisely what makes row 1 free again. Same
        // name, same identifier, empty — the product contradicting its own
        // confirmation.
        let directory = tempfile::tempdir().expect("tempdir");
        let config = ServerConfig {
            database: Location::File(directory.path().join("seele.db")),
            ..ServerConfig::default()
        };

        let persistence = born(&config);
        let channels = Channels::new(&persistence);
        let channel = channels.channels().expect("channels")[0].id;
        // The voice room bound to it is unbound by the delete; nothing else here
        // depends on that, and the voice room is not what this test is about.
        channels.delete_channel(channel).expect("delete");
        drop(persistence);

        let persistence = born(&config);
        assert!(
            Channels::new(&persistence)
                .channels()
                .expect("channels")
                .is_empty(),
            "o canal destroyed on purpose was written back by the next boot"
        );
    }

    #[test]
    fn a_destroyed_opening_voice_room_does_not_come_back_at_the_next_boot() {
        // The same for the voice room, which the seed also writes by identifier. It
        // takes a second room to get here at all, because the last voice room is
        // refused — and that is the shape a real server has when somebody
        // destroys the one it came with: they made theirs first.
        let directory = tempfile::tempdir().expect("tempdir");
        let config = ServerConfig {
            database: Location::File(directory.path().join("seele.db")),
            ..ServerConfig::default()
        };

        let persistence = born(&config);
        let channels = Channels::new(&persistence);
        let inicial = channels.voice_rooms().expect("voice_rooms")[0].id;
        channels
            .create_voice_room("SALA-02 PONTE", 8, None)
            .expect("voice room");
        channels.delete_voice_room(inicial).expect("delete");
        drop(persistence);

        let persistence = born(&config);
        let voice_rooms = Channels::new(&persistence)
            .voice_rooms()
            .expect("voice_rooms");
        assert_eq!(
            voice_rooms.len(),
            1,
            "the opening voice room was written back: {voice_rooms:?}"
        );
        assert_eq!(voice_rooms[0].name, "SALA-02 PONTE");
    }

    /// **Um MOD ligado de outra API não deixa o servidor subir** (achado do
    /// diagnóstico da 0.15.1): com ele, toda visita seria recusada antes da
    /// portaria, em silêncio para quem hospeda. A recusa nomeia o MOD e a ação.
    /// O controle: o mesmo banco com o MOD na API desta linha sobe.
    #[tokio::test]
    async fn um_mod_ligado_de_outra_api_nao_deixa_o_servidor_subir() {
        let directory = tempfile::tempdir().expect("tempdir");
        let ligar = |api: u32, banco: &std::path::Path| {
            let persistence =
                Persistence::open(&Location::File(banco.to_path_buf())).expect("open");
            crate::persistence::mods::enable(
                &persistence,
                &crate::persistence::mods::EnabledMod {
                    id: "fulano/legado".into(),
                    version: "1.0.0".into(),
                    hash: "ab".repeat(32),
                    repo: "https://example.invalid/legado".into(),
                    reach: Vec::new(),
                    server_half: false,
                    api,
                    tema: false,
                    plataformas: None,
                },
            )
            .expect("ligar o MOD");
        };
        let config = |banco: &std::path::Path| ServerConfig {
            listen: SocketAddr::from(([127, 0, 0, 1], 0)),
            database: Location::File(banco.to_path_buf()),
            ..ServerConfig::default()
        };

        let legado = directory.path().join("legado.db");
        ligar(4, &legado);
        let Err(erro) = Daemon::bind(config(&legado)).await else {
            panic!(
                "o servidor subiu com um MOD da API 4 ligado: recusaria toda visita em silêncio"
            );
        };
        let recusa = erro
            .downcast_ref::<crate::mods::ModsDeOutraApiLigados>()
            .unwrap_or_else(|| panic!("a recusa não é a dos MODs de outra API: {erro:#}"));
        assert_eq!(recusa.mods, vec![("fulano/legado".to_owned(), 4)]);
        let frase = erro.to_string();
        assert!(
            frase.contains("fulano/legado") && frase.contains("desligue"),
            "a frase não diz qual MOD nem o que fazer: {frase}"
        );

        let em_dia = directory.path().join("em-dia.db");
        ligar(seele_proto::mods::MOD_API_VERSION, &em_dia);
        let daemon = Daemon::bind(config(&em_dia))
            .await
            .expect("o MOD da API desta linha não deixou subir");
        daemon.shutdown();
    }

    #[test]
    fn a_server_seeded_by_an_older_build_is_not_seeded_twice() {
        // The upgrade path. A database from before the flag has its rooms and
        // no flag; the first boot on this code has to write the flag and leave
        // the rooms exactly as they are, which is what `INSERT OR IGNORE` was
        // already doing on its own.
        let directory = tempfile::tempdir().expect("tempdir");
        let config = ServerConfig {
            database: Location::File(directory.path().join("seele.db")),
            ..ServerConfig::default()
        };

        let persistence = born(&config);
        // Forget that this database was ever seeded, which is exactly the state
        // an older build leaves behind.
        persistence
            .connection()
            .execute("DELETE FROM configuracao WHERE chave = ?1", [SEMEADO])
            .expect("forget");
        Channels::new(&persistence)
            .rename_channel(
                Channels::new(&persistence).channels().expect("channels")[0].id,
                "avisos",
            )
            .expect("rename");
        drop(persistence);

        let persistence = born(&config);
        let channels = Channels::new(&persistence).channels().expect("channels");
        assert_eq!(channels.len(), 1, "a second `geral` appeared: {channels:?}");
        assert_eq!(channels[0].name, "avisos");
    }
}
