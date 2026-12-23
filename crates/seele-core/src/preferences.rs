//! Settings that stay on this machine.
//!
//! The comp calls the screen these belong to "Terminal server · configuração
//! local", and the word that matters is *local*: none of this is sent anywhere,
//! none of it follows the person to another computer, and every one of them is
//! about the hardware in front of the person rather than about the server.
//!
//! Today there are two — which microphone to open, and where the sound comes
//! out. They are here rather than in the desktop shell because the terminal
//! client has the same questions to answer, and a preference written down by one
//! client and ignored by the other is a preference that appears to have been
//! forgotten.
//!
//! # Why not in `conhecidos`
//!
//! That file is one line per server, and this is not per server. A microphone
//! chosen while visiting one server is the same microphone at the next one, and
//! folding it in there would either repeat it on every line or invent a line for
//! a server nobody visited.
//!
//! # Format
//!
//! One setting per line, name and value separated by a tab:
//!
//! ```text
//! capture <TAB> coreaudio:AppleUSBAudioEngine:Focusrite:Scarlett Solo:1
//! playback <TAB> coreaudio:AppleHDAEngineOutput:1:0:1:0
//! ```
//!
//! Text, and a name per line rather than a fixed column order, for the reason
//! `conhecidos` gives and one more: a version of this file written by an older
//! build is missing lines rather than misaligned, so an unknown name is skipped
//! and a missing one is simply unset. Neither can turn into the wrong value.
//!
//! A file that cannot be read is an empty one. Refusing to start a client
//! because a settings file got truncated would be the wrong trade — the whole
//! product still works with every default.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::voice::VoiceMode;

/// The name of the microphone setting on disk.
///
/// Written once here rather than at both ends: a reader and a writer that
/// disagree about the spelling is a setting that saves and never loads, and
/// nothing about that failure is visible.
const CAPTURE: &str = "capture";

/// The name of the sound-output setting on disk.
///
/// Spelled once, for the reason [`CAPTURE`] gives.
const PLAYBACK: &str = "playback";

/// The name of the microphone-gate setting on disk.
///
/// Spelled once, for the reason [`CAPTURE`] gives.
const VOICE_MODE: &str = "voice_mode";

/// O nome, em disco, do padrão do microfone **desta instalação**.
///
/// Não é escolha de ninguém: é o que
/// [`Preferences::assentar_o_padrao_do_microfone`] escreve uma vez, e o valor é
/// um dos nomes de [`VoiceMode::as_str`].
const PADRAO_DO_MICROFONE: &str = "padrao_do_microfone";

/// The name of the push-to-talk key setting on disk.
///
/// Spelled once, for the reason [`CAPTURE`] gives.
const PUSH_TO_TALK_KEY: &str = "push_to_talk_key";

/// The name of the local nickname setting on disk.
///
/// Spelled once, for the reason [`CAPTURE`] gives.
const NICKNAME: &str = "nickname";
/// Quantos pares esta máquina aceita atender. `0` é «não empresto».
const PARES_QUE_ATENDE: &str = "pares_que_atende";
/// Se aceita que o próprio endereço seja entregue a quem for servi-la.
const ASSISTE_POR_PAR: &str = "assiste_por_par";
/// A maior subida que a sonda já mediu **nesta máquina**, em bits por segundo.
const CAMINHO_DA_MAQUINA: &str = "caminho_da_maquina_bps";
/// Os domínios cuja prévia automática esta pessoa liberou. ADR 0053.
const PREVIAS_CONSENTIDAS: &str = "previas_consentidas";
/// Quanto da supressão de ruído do microfone, em milésimos. F02.
const SUPRESSAO_DE_RUIDO: &str = "supressao_de_ruido";
/// A sensibilidade da ativação por voz, em milésimos de dBFS. F01.
const ABERTURA_DA_VOZ: &str = "abertura_da_voz_dbfs_milesimos";
/// Se a sala pessoal sobe: «Não receber ligações», no PERFIL. `sim` ou `nao`.
const RECEBER_LIGACOES: &str = "receber_ligacoes";
/// Se a tecla de falar vale com outra janela na frente. `sim` ou `nao`.
const TECLA_DE_FALAR_GLOBAL: &str = "tecla_de_falar_global";
/// Se o sistema avisa com a janela fora da frente. `sim` ou `nao`.
const NOTIFICACOES_DO_SISTEMA: &str = "notificacoes_do_sistema";
/// Se o selo Premium vai ao perfil nos servidores. `sim` ou `nao`.
const MOSTRAR_SELO: &str = "mostrar_selo";
/// Se o atualizador procura no canal beta (2.0.3, só da turma). `sim` ou `nao`.
const CANAL_BETA: &str = "canal_beta";
/// Se o app pergunta sozinho, ao abrir, se há versão nova (2.0.9). `sim` ou `nao`.
const PROCURAR_AO_ABRIR: &str = "procurar_atualizacao_ao_abrir";
/// Os efeitos dos outros que esta pessoa vê (2.0.6): ver [`EfeitosDosOutros`].
const EFEITOS_DOS_OUTROS: &str = "efeitos_dos_outros";

/// **Os efeitos especiais dos outros que esta pessoa quer ver** (2.0.6,
/// CONFIGURAÇÕES › APARÊNCIA, pedido do dono de 05/12): o brilho e o carimbo
/// nos cartões de servidor, a moldura animada, o selo no perfil das pessoas e
/// o banner dos servidores.
///
/// Cada um é `None` («automático»), `Some(true)` ou `Some(false)`. O
/// automático liga, menos o que se mexe (o brilho e a moldura) quando o
/// sistema pede menos movimento: quem decide isso é a tela, que lê
/// `prefers-reduced-motion`. Viaja entre os aparelhos pela conta (o item
/// `Preferencia` de nome [`EfeitosDosOutros::NOME`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct EfeitosDosOutros {
    /// O brilho no cartão de um servidor Premium.
    #[serde(default)]
    pub brilho: Option<bool>,
    /// O carimbo «bancada beta» no cartão do servidor de quem é da turma.
    #[serde(default)]
    pub carimbo: Option<bool>,
    /// A moldura animada em volta da foto (Aurora, Brilho, Pulso, Prisma).
    /// Desligada, o anel fica, parado.
    #[serde(default)]
    pub moldura: Option<bool>,
    /// O selo no perfil das pessoas (Premium, Beta tester).
    #[serde(default)]
    pub selo: Option<bool>,
    /// O banner dos servidores, nos cartões da inicial e no alto da lista de
    /// canais. Acrescentado depois: quem não o conhece o ignora (o `serde`
    /// não recusa campo a mais, e [`Self::ler`] pula nome desconhecido).
    #[serde(default)]
    pub banner: Option<bool>,
}

impl EfeitosDosOutros {
    /// O nome do item `Preferencia` na conta.
    pub const NOME: &'static str = "efeitos_dos_outros";

    /// A linha no arquivo: `brilho:auto carimbo:sim moldura:nao selo:auto banner:auto`.
    fn escrever(&self) -> String {
        let um = |v: Option<bool>| match v {
            None => "auto",
            Some(true) => "sim",
            Some(false) => "nao",
        };
        format!(
            "brilho:{} carimbo:{} moldura:{} selo:{} banner:{}",
            um(self.brilho),
            um(self.carimbo),
            um(self.moldura),
            um(self.selo),
            um(self.banner)
        )
    }

    /// Lê a linha do arquivo. O que não se entende fica automático.
    fn ler(texto: &str) -> Self {
        let mut efeitos = Self::default();
        for par in texto.split_whitespace() {
            let Some((nome, valor)) = par.split_once(':') else {
                continue;
            };
            let valor = match valor {
                "sim" => Some(true),
                "nao" => Some(false),
                _ => None,
            };
            match nome {
                "brilho" => efeitos.brilho = valor,
                "carimbo" => efeitos.carimbo = valor,
                "moldura" => efeitos.moldura = valor,
                "selo" => efeitos.selo = valor,
                "banner" => efeitos.banner = valor,
                _ => {}
            }
        }
        efeitos
    }
}

/// The local settings, on disk.
#[derive(Debug, Clone, Default)]
pub struct Preferences {
    path: PathBuf,
    capture: Option<String>,
    playback: Option<String>,
    voice_mode: Option<VoiceMode>,
    /// O modo de quem não escolheu, **nesta instalação**. `None` é «ninguém
    /// assentou ainda»: ver [`Preferences::assentar_o_padrao_do_microfone`].
    padrao_do_microfone: Option<VoiceMode>,
    /// Se o arquivo já existia quando foi aberto. Não vai para o disco: é uma
    /// das duas provas de que esta instalação já era usada.
    havia_arquivo: bool,
    push_to_talk_key: Option<String>,
    nickname: Option<String>,
    /// As duas metades do consentimento do caminho entre pares — §5.
    ///
    /// **Guardadas, e não perguntadas a cada sessão.** O consentimento viaja na
    /// declaração de identidade, que sai a cada conexão; se ele não
    /// sobrevivesse ao fechamento da janela, quem optou por emprestar teria de
    /// optar de novo toda vez — e um opt-in que se perde é um opt-in que
    /// ninguém usa.
    ///
    /// Ausente é `0` e `false`, que é «não participo». O padrão de quem nunca
    /// escolheu é não participar, e é o que o §5 manda.
    pares_que_atende: Option<u8>,
    assiste_por_par: Option<bool>,
    /// A maior subida que a sonda já mediu nesta máquina.
    ///
    /// **Da máquina, e não do servidor.** A lista de conhecidos já guarda uma
    /// medida por servidor visitado, e ela é mais específica — o caminho até
    /// cada servidor é diferente. Mas ela não cobre dois casos, e os dois doem:
    /// um servidor hospedado **aqui** nunca entra naquela lista, de propósito,
    /// e a primeira visita a um servidor novo não tem entrada nenhuma.
    ///
    /// Nos dois, a sonda partia de `CAMINHO_DA_PROVA_BPS` — 2 Mbps —, e 60%
    /// disso não compra 720p. Medido: o primeiro segundo é 540p mesmo com o
    /// loopback por baixo e cinquenta megabits de subida, porque a perna que
    /// aperta não é o cano, é o que a sonda mediu.
    ///
    /// A subida é da máquina; o caminho até cada servidor é que difere. Por isso
    /// este número é um **ponto de partida**, e o da lista de conhecidos, quando
    /// existe, tem precedência.
    ///
    /// Desde a 0.17 com data e rede ([`crate::caminho::CaminhoLembrado`]): o
    /// número solto que a 0.16 gravava não se lê, e a medida de outra rede ou
    /// de mais de uma semana não semeia.
    caminho_da_maquina: Option<crate::caminho::CaminhoLembrado>,
    /// Os domínios cuja prévia automática esta pessoa liberou. ADR 0053.
    ///
    /// # Por que ela é uma lista de sim, e não de não
    ///
    /// Porque o padrão é não buscar. Antes do ADR 0053 bastava o caminho de um
    /// link terminar em extensão de imagem para esta janela ir buscá-lo: ler uma
    /// mensagem era fazer uma requisição ao servidor de quem a escreveu, que
    /// aprendia dali o endereço de origem de quem lê e a hora. Uma lista de
    /// proibidos erraria no dia em que alguém colasse um domínio que não está
    /// nela — e erraria para o lado de deixar passar.
    ///
    /// Vazia é o estado de toda instalação nova, e nela nenhuma prévia é
    /// buscada sozinha. O que a janela oferece no lugar é um botão.
    previas_consentidas: Vec<String>,
    /// Quanto da supressão de ruído do microfone, em milésimos. F02.
    ///
    /// `None` é o padrão do produto — ligada. Gravada porque F02 pede um controle
    /// com opção de desligar, e um interruptor que volta sozinho a cada abertura
    /// não é um controle.
    supressao_de_ruido: Option<u32>,
    /// A sensibilidade da ativação por voz, em milésimos de dBFS. F01.
    ///
    /// `None` é o padrão, que depende de a supressão estar ligada — ver
    /// `seele_core::voice`. F01 pede que «o ajuste persista após reiniciar», e é
    /// este campo.
    ///
    /// Negativa: dBFS é relativa ao máximo. Milésimos porque a interface oferece
    /// meio decibel de passo.
    abertura_da_voz_dbfs_milesimos: Option<i32>,
    /// Se a sala pessoal sobe (tarefa 23 da F7). `None` é «não escolhido», e
    /// quem nunca escolheu recebe: ver [`Preferences::receber_ligacoes`].
    receber_ligacoes: Option<bool>,
    /// Se a tecla de falar vale com outra janela na frente. `None` é «não
    /// escolhido», e quem nunca escolheu não tem atalho no sistema: ver
    /// [`Preferences::tecla_de_falar_global`].
    tecla_de_falar_global: Option<bool>,
    /// Se o sistema avisa com a janela fora da frente: a menção, a batida na
    /// porta de quem hospeda, a ligação que chega. `None` é «não escolhido», e
    /// quem nunca escolheu não é avisado pelo sistema: ver
    /// [`Preferences::notificacoes_do_sistema`].
    notificacoes_do_sistema: Option<bool>,
    /// Se o selo do perfil (Premium, Premium · Beta tester) vai ao perfil que
    /// o app publica nos servidores. `None` é «não escolhido», e quem nunca
    /// escolheu mostra: ver [`Preferences::mostrar_selo`].
    mostrar_selo: Option<bool>,
    /// «Receber as versões beta» (2.0.3): `None` é «não escolhido», que é não
    /// receber. Ver [`Preferences::canal_beta`].
    canal_beta: Option<bool>,
    /// «Procurar atualizações ao abrir» (2.0.9): `None` é «não escolhido», que
    /// é procurar. Ver [`Preferences::procurar_atualizacao_ao_abrir`].
    procurar_atualizacao_ao_abrir: Option<bool>,
    /// Os efeitos dos outros (2.0.6). `None` é «nunca escolhido»: tudo
    /// automático, e nada vai à conta daqui.
    efeitos_dos_outros: Option<EfeitosDosOutros>,
}

impl Preferences {
    /// Reads the settings, or starts with the defaults.
    ///
    /// # Errors
    ///
    /// Directory access or corruption without a valid recovery copy. Existing
    /// unreadable data is preserved, never treated as an unwritten file.
    pub fn open(path: PathBuf) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("could not create {}", parent.display()))?;
        }

        let mut settings = Self {
            path,
            capture: None,
            playback: None,
            voice_mode: None,
            padrao_do_microfone: None,
            havia_arquivo: false,
            push_to_talk_key: None,
            nickname: None,
            pares_que_atende: None,
            assiste_por_par: None,
            caminho_da_maquina: None,
            previas_consentidas: Vec::new(),
            supressao_de_ruido: None,
            abertura_da_voz_dbfs_milesimos: None,
            receber_ligacoes: None,
            tecla_de_falar_global: None,
            notificacoes_do_sistema: None,
            mostrar_selo: None,
            canal_beta: None,
            procurar_atualizacao_ao_abrir: None,
            efeitos_dos_outros: None,
        };
        if let Some(bytes) = crate::arquivo_local::ler(&settings.path, arquivo_valido)? {
            settings.havia_arquivo = true;
            let text = String::from_utf8(bytes)?;
            for line in text.lines() {
                let Some((name, value)) = line.split_once('\t') else {
                    continue;
                };
                let value = value.trim();
                let value = (!value.is_empty()).then(|| value.to_owned());
                // An unknown name is a setting from a newer build, and skipping
                // it is the only honest thing this one can do with it.
                match name.trim() {
                    CAPTURE => settings.capture = value,
                    PLAYBACK => settings.playback = value,
                    // A name this build does not know for a mode it does not
                    // know reads as unset, not as the default: see
                    // `VoiceMode::from_name`.
                    VOICE_MODE => {
                        settings.voice_mode = value.as_deref().and_then(VoiceMode::from_name)
                    }
                    // Um nome que esta versão não conhece lê como não
                    // assentado, pela mesma regra do `voice_mode` acima.
                    PADRAO_DO_MICROFONE => {
                        settings.padrao_do_microfone =
                            value.as_deref().and_then(VoiceMode::from_name)
                    }
                    PUSH_TO_TALK_KEY => settings.push_to_talk_key = value,
                    NICKNAME => settings.nickname = value,
                    // Um número que não é número lê como não escrito, e não
                    // como zero: o segundo seria esta versão decidindo «não
                    // empresto» por causa de um arquivo torto.
                    PARES_QUE_ATENDE => {
                        settings.pares_que_atende = value.as_deref().and_then(|v| v.parse().ok())
                    }
                    CAMINHO_DA_MAQUINA => {
                        settings.caminho_da_maquina = value
                            .as_deref()
                            .and_then(crate::caminho::CaminhoLembrado::ler)
                    }
                    // Separados por espaço, que é o que o formato de linha
                    // permite — o `\t` separa nome de valor.
                    SUPRESSAO_DE_RUIDO => {
                        settings.supressao_de_ruido = value.as_deref().and_then(|v| v.parse().ok())
                    }
                    ABERTURA_DA_VOZ => {
                        settings.abertura_da_voz_dbfs_milesimos =
                            value.as_deref().and_then(|v| v.parse().ok())
                    }
                    PREVIAS_CONSENTIDAS => {
                        settings.previas_consentidas = value
                            .as_deref()
                            .map(|lista| {
                                lista
                                    .split_whitespace()
                                    .map(str::to_ascii_lowercase)
                                    .collect()
                            })
                            .unwrap_or_default()
                    }
                    ASSISTE_POR_PAR => {
                        settings.assiste_por_par = match value.as_deref() {
                            Some("sim") => Some(true),
                            Some("nao") => Some(false),
                            _ => None,
                        }
                    }
                    RECEBER_LIGACOES => {
                        settings.receber_ligacoes = match value.as_deref() {
                            Some("sim") => Some(true),
                            Some("nao") => Some(false),
                            _ => None,
                        }
                    }
                    TECLA_DE_FALAR_GLOBAL => {
                        settings.tecla_de_falar_global = match value.as_deref() {
                            Some("sim") => Some(true),
                            Some("nao") => Some(false),
                            _ => None,
                        }
                    }
                    NOTIFICACOES_DO_SISTEMA => {
                        settings.notificacoes_do_sistema = match value.as_deref() {
                            Some("sim") => Some(true),
                            Some("nao") => Some(false),
                            _ => None,
                        }
                    }
                    MOSTRAR_SELO => {
                        settings.mostrar_selo = match value.as_deref() {
                            Some("sim") => Some(true),
                            Some("nao") => Some(false),
                            _ => None,
                        }
                    }
                    CANAL_BETA => {
                        settings.canal_beta = match value.as_deref() {
                            Some("sim") => Some(true),
                            Some("nao") => Some(false),
                            _ => None,
                        }
                    }
                    PROCURAR_AO_ABRIR => {
                        settings.procurar_atualizacao_ao_abrir = match value.as_deref() {
                            Some("sim") => Some(true),
                            Some("nao") => Some(false),
                            _ => None,
                        }
                    }
                    EFEITOS_DOS_OUTROS => {
                        settings.efeitos_dos_outros = value.as_deref().map(EfeitosDosOutros::ler);
                    }
                    _ => {}
                }
            }
        }
        Ok(settings)
    }

    /// Which microphone to open, as a `CaptureDevice` id.
    ///
    /// `None` is the machine's default, and is what every client did before
    /// there was a screen to choose on.
    ///
    /// A device that is no longer plugged in still reads back from here. That is
    /// deliberate: the caller falls back to the default for *this* session and
    /// leaves the preference alone, so plugging the interface back in restores
    /// the choice instead of requiring it to be made again.
    #[must_use]
    pub fn capture(&self) -> Option<&str> {
        self.capture.as_deref()
    }

    /// Writes down which microphone to open. `None` goes back to the default.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be written.
    pub fn set_capture(&mut self, device: Option<&str>) -> Result<()> {
        // A tab or a newline inside an id would make the next read see one
        // setting as two, or as none.
        self.capture = device
            .map(sanitise)
            .filter(|device| !device.trim().is_empty());
        self.write()
    }

    /// Where the sound comes out, as a `PlaybackDevice` id.
    ///
    /// `None` is the machine's default. Everything [`Preferences::capture`] says
    /// about a device that is no longer plugged in holds here too, and matters
    /// more: falling back to the machine's speakers for one session makes no
    /// sound of its own, so a preference erased on the way would be a choice
    /// that vanished without anything to notice.
    #[must_use]
    pub fn playback(&self) -> Option<&str> {
        self.playback.as_deref()
    }

    /// Writes down where the sound comes out. `None` goes back to the default.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be written.
    pub fn set_playback(&mut self, device: Option<&str>) -> Result<()> {
        self.playback = device
            .map(sanitise)
            .filter(|device| !device.trim().is_empty());
        self.write()
    }

    /// How the person chose the microphone to open. `None` is «never chose»,
    /// and what is in force then is [`Preferences::modo_do_microfone`].
    ///
    /// A default is an argument about a person who has not chosen. Somebody
    /// who has chosen voice activation and finds push-to-talk again the next
    /// morning — or the other way around — was not protected by the default:
    /// they were ignored by it.
    #[must_use]
    pub const fn voice_mode(&self) -> Option<VoiceMode> {
        self.voice_mode
    }

    /// Writes down how the microphone opens. `None` goes back to the default
    /// of this installation.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be written.
    pub fn set_voice_mode(&mut self, mode: Option<VoiceMode>) -> Result<()> {
        self.voice_mode = mode;
        self.write()
    }

    /// Como o microfone abre agora: o que a pessoa escolheu; sem escolha, o
    /// padrão assentado nesta instalação.
    ///
    /// **Sem nenhum dos dois, a tecla** ([`VoiceMode::DE_QUEM_JA_USAVA`]), e
    /// não o modo de quem chega. Uma instalação que ninguém assentou é uma de
    /// que não se sabe nada — o disco recusou a escrita, ou quem abriu o
    /// arquivo foi um cliente que não assenta —, e errar para o lado da tecla é
    /// um microfone que espera; errar para o outro é um que abre sozinho na
    /// máquina de quem nunca pediu.
    #[must_use]
    pub fn modo_do_microfone(&self) -> VoiceMode {
        self.voice_mode
            .or(self.padrao_do_microfone)
            .unwrap_or(VoiceMode::DE_QUEM_JA_USAVA)
    }

    /// O padrão assentado nesta instalação, ou `None` se ninguém assentou.
    #[must_use]
    pub const fn padrao_do_microfone(&self) -> Option<VoiceMode> {
        self.padrao_do_microfone
    }

    /// Se o arquivo de preferências já existia quando foi aberto.
    ///
    /// Uma das provas de que a instalação já era usada; a outra é a chave da
    /// identidade, e quem sabe onde ela mora é quem chama.
    #[must_use]
    pub const fn havia_arquivo(&self) -> bool {
        self.havia_arquivo
    }

    /// Assenta, **uma vez**, o modo de quem não escolheu nesta instalação, e o
    /// devolve.
    ///
    /// # Por que isto é escrito, e não calculado
    ///
    /// O padrão passou da tecla para o microfone aberto, e o pedido é sobre quem chega: «o
    /// padrão agora para novos usuários». A escolha só vai para o disco quando
    /// a pessoa escolhe, então «nunca escolheu» é o estado de quem instalou
    /// hoje **e** o de quem usa há um ano sem abrir a configuração. Trocar o
    /// padrão sem separar os dois faria o microfone do segundo passar a abrir
    /// sozinho depois de uma atualização, sem ele ter mexido em nada.
    ///
    /// O que separa os dois só existe na primeira abertura desta versão:
    /// depois dela, a instalação nova também tem chave e arquivo. Por isso a
    /// resposta é gravada na hora em que é verdadeira, e nunca mais refeita.
    ///
    /// `ja_usava` é de quem chama. Já assentado, não escreve nada e devolve o
    /// que estava.
    ///
    /// # Errors
    ///
    /// Falha se o arquivo não puder ser escrito. O valor **não** fica na
    /// memória nesse caso: [`Self::modo_do_microfone`] continua respondendo a
    /// tecla, que é o lado seguro.
    pub fn assentar_o_padrao_do_microfone(&mut self, ja_usava: bool) -> Result<VoiceMode> {
        if let Some(assentado) = self.padrao_do_microfone {
            return Ok(assentado);
        }
        let padrao = if ja_usava {
            VoiceMode::DE_QUEM_JA_USAVA
        } else {
            VoiceMode::DE_QUEM_CHEGA
        };
        self.padrao_do_microfone = Some(padrao);
        if let Err(erro) = self.write() {
            self.padrao_do_microfone = None;
            return Err(erro);
        }
        Ok(padrao)
    }

    /// Which key opens the microphone in push-to-talk, or `None` for the space bar.
    ///
    /// A `KeyboardEvent.code` — `Space`, `KeyF`, `ControlLeft`. **Opaque here**,
    /// exactly like a device id: this side never decides what a key means, it
    /// only remembers which one was chosen. The shell that reads keyboards is
    /// the only place that can name them, and it is the only place that does.
    ///
    /// The layout-independent `code` and not `key`: `key` on an AZERTY keyboard
    /// gives a different letter for the same physical spot, so a choice made on
    /// one layout would land somewhere else on another.
    #[must_use]
    pub fn push_to_talk_key(&self) -> Option<&str> {
        self.push_to_talk_key.as_deref()
    }

    /// Writes down which key opens the microphone. `None` goes back to the space bar.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be written.
    pub fn set_push_to_talk_key(&mut self, key: Option<&str>) -> Result<()> {
        self.push_to_talk_key = key.map(sanitise).filter(|key| !key.trim().is_empty());
        self.write()
    }

    /// O apelido com que se entra, quando não se disse outro.
    ///
    /// # Por que ele mora aqui, e não no servidor
    ///
    /// Porque é **antes** de haver servidor. A comp da 0.9.0 tira o campo de
    /// apelido da tela de entrada e o põe num perfil que se abre sem sessão
    /// nenhuma — e um nome escolhido antes de conectar não tem onde ser gravado
    /// a não ser aqui.
    ///
    /// O apelido **do servidor** é outra coisa e continua sendo dele: cada
    /// servidor guarda o seu, único, e trocá-lo lá é o `SetNickname`. Este é o
    /// que se leva ao entrar num servidor novo, e o que o `conhecidos` já
    /// grava por servidor sobrescreve para os que já se conhece.
    #[must_use]
    pub fn nickname(&self) -> Option<&str> {
        self.nickname.as_deref()
    }

    /// Escreve o apelido de entrada. `None` volta a não ter nenhum.
    ///
    /// # Errors
    ///
    /// Falha se o arquivo não puder ser escrito.
    pub fn set_nickname(&mut self, nickname: Option<&str>) -> Result<()> {
        self.nickname = nickname
            .map(sanitise)
            .filter(|nickname| !nickname.trim().is_empty());
        self.write()
    }

    /// A semente que a maior subida medida nesta máquina dá **agora, nesta
    /// rede**, ou `None`: nada medido, outra rede, mais de uma semana, ou o
    /// número sem data da 0.16. Grampeada em
    /// [`crate::caminho::TETO_DA_SEMENTE_BPS`].
    #[must_use]
    pub fn caminho_da_maquina(&self) -> Option<u32> {
        self.caminho_da_maquina_em(
            crate::conhecidos::agora_em_segundos(),
            &crate::caminho::ambiente_desta_maquina(),
        )
    }

    /// [`Self::caminho_da_maquina`] num instante e numa rede ditos.
    #[must_use]
    pub fn caminho_da_maquina_em(&self, agora: i64, ambiente: &str) -> Option<u32> {
        self.caminho_da_maquina
            .as_ref()
            .and_then(|lembrado| lembrado.semente(agora, ambiente))
    }

    /// Anota uma medida nova, **se ela for maior que a guardada**.
    ///
    /// Maior, e não a última: a sonda mede o que a janela carregou, e uma
    /// transmissão curta num momento ruim mede pouco sem que o cano tenha
    /// encolhido. Guardar o menor faria a próxima sessão começar pior por causa
    /// de um instante, e a sonda desce sozinha quando dói — subir é que custa
    /// os vinte e cinco segundos.
    ///
    /// Zero não anota nada: é o que a sonda devolve quando ninguém compartilhou
    /// tela, e não é uma medida de zero.
    ///
    /// # Errors
    ///
    /// Falha se o arquivo não puder ser escrito.
    pub fn anotar_caminho_da_maquina(&mut self, bps: u32) -> Result<()> {
        self.anotar_caminho_da_maquina_em(
            bps,
            crate::conhecidos::agora_em_segundos(),
            &crate::caminho::ambiente_desta_maquina(),
        )
    }

    /// [`Self::anotar_caminho_da_maquina`] num instante e numa rede ditos.
    ///
    /// «A maior» vale **dentro da mesma rede e da mesma semana**: uma medida
    /// guardada que já não semeia (outra rede, velha, da 0.16) não segura a
    /// nova, por menor que a nova seja.
    ///
    /// # Errors
    ///
    /// Falha se o arquivo não puder ser escrito.
    pub fn anotar_caminho_da_maquina_em(
        &mut self,
        bps: u32,
        agora: i64,
        ambiente: &str,
    ) -> Result<()> {
        let segura = self
            .caminho_da_maquina
            .as_ref()
            .is_some_and(|antes| antes.semente(agora, ambiente).is_some() && antes.bps >= bps);
        if bps == 0 || segura {
            return Ok(());
        }
        self.caminho_da_maquina = Some(crate::caminho::CaminhoLembrado {
            bps,
            medido_em: agora,
            ambiente: ambiente.to_owned(),
        });
        self.write()
    }

    /// O consentimento guardado: quantos pares atende, e se aceita ser servida.
    ///
    /// Ausente é «não participo», que é o padrão de quem nunca escolheu.
    #[must_use]
    pub fn caminho_entre_pares(&self) -> (u8, bool) {
        (
            self.pares_que_atende.unwrap_or(0),
            self.assiste_por_par.unwrap_or(false),
        )
    }

    /// Escreve as duas metades do consentimento.
    ///
    /// # Errors
    ///
    /// Falha se o arquivo não puder ser escrito.
    pub fn set_caminho_entre_pares(
        &mut self,
        pares_que_atende: u8,
        assiste_por_par: bool,
    ) -> Result<()> {
        self.pares_que_atende = Some(pares_que_atende);
        self.assiste_por_par = Some(assiste_por_par);
        self.write()
    }

    /// Quanto da supressão de ruído do microfone, de zero a um. F02.
    ///
    /// `None` é «não escolhido», e quem lê aplica o padrão do produto. Não é
    /// zero: zero é uma escolha — «desligada» — e confundir as duas faria uma
    /// instalação nova nascer sem filtro.
    #[must_use]
    pub fn supressao_de_ruido(&self) -> Option<f32> {
        self.supressao_de_ruido.map(|milesimos| {
            #[allow(
                clippy::cast_precision_loss,
                reason = "mil milésimos cabem exatos num f32"
            )]
            let forca = milesimos as f32 / 1000.0;
            forca
        })
    }

    /// Escreve quanto da supressão de ruído aplicar. `None` volta ao padrão.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be written.
    pub fn set_supressao_de_ruido(&mut self, forca: Option<f32>) -> Result<()> {
        self.supressao_de_ruido = forca.map(|valor| {
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "o valor é fixado entre 0 e 1 antes da conversão"
            )]
            let milesimos = (valor.clamp(0.0, 1.0) * 1000.0) as u32;
            milesimos
        });
        self.write()
    }

    /// A sensibilidade da ativação por voz, em dBFS. F01.
    ///
    /// `None` é o padrão do produto, que depende de a supressão estar ligada.
    #[must_use]
    pub fn abertura_da_voz_dbfs(&self) -> Option<f32> {
        self.abertura_da_voz_dbfs_milesimos.map(|milesimos| {
            #[allow(
                clippy::cast_precision_loss,
                reason = "a faixa é de −72 a −24 dBFS; em milésimos cabe exata num f32"
            )]
            let dbfs = milesimos as f32 / 1000.0;
            dbfs
        })
    }

    /// Escreve a sensibilidade da ativação por voz. `None` volta ao padrão.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be written.
    pub fn set_abertura_da_voz_dbfs(&mut self, dbfs: Option<f32>) -> Result<()> {
        self.abertura_da_voz_dbfs_milesimos = dbfs.map(|valor| {
            #[allow(
                clippy::cast_possible_truncation,
                reason = "a faixa é de −72 a −24 dBFS; em milésimos cabe folgado num i32"
            )]
            let milesimos = (valor * 1000.0) as i32;
            milesimos
        });
        self.write()
    }

    /// Se a prévia automática deste domínio já foi liberada. ADR 0053.
    ///
    /// A comparação é por **sufixo de ponto**, como a dos domínios de GIF:
    /// liberar `exemplo.com` alcança `cdn.exemplo.com`, e o ponto é o que impede
    /// `naoexemplo.com` de se passar por ele. Sem o ponto, qualquer domínio que
    /// termine nessas letras entraria — e quem escolhe o domínio é quem escreveu
    /// a mensagem.
    #[must_use]
    pub fn previa_consentida(&self, dominio: &str) -> bool {
        let alvo = dominio.to_ascii_lowercase();
        self.previas_consentidas
            .iter()
            .any(|liberado| alvo == *liberado || alvo.ends_with(&format!(".{liberado}")))
    }

    /// Libera a prévia automática deste domínio. ADR 0053.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be written.
    pub fn consentir_previa(&mut self, dominio: &str) -> Result<()> {
        let alvo = sanitise(dominio).to_ascii_lowercase();
        // Espaço é o separador da linha, então um «domínio» com espaço dentro
        // viraria dois ao ser lido de volta. Um host legítimo não tem nenhum.
        if alvo.is_empty() || alvo.split_whitespace().count() != 1 {
            return Ok(());
        }
        if self.previa_consentida(&alvo) {
            return Ok(());
        }
        self.previas_consentidas.push(alvo);
        self.write()
    }

    /// Retira a liberação deste domínio, se ela existir. ADR 0053.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be written.
    pub fn esquecer_previa(&mut self, dominio: &str) -> Result<()> {
        let alvo = dominio.to_ascii_lowercase();
        let antes = self.previas_consentidas.len();
        self.previas_consentidas
            .retain(|liberado| *liberado != alvo);
        if self.previas_consentidas.len() == antes {
            return Ok(());
        }
        self.write()
    }

    /// Os domínios liberados, para a tela que os lista e os revoga.
    #[must_use]
    pub fn previas_consentidas(&self) -> &[String] {
        &self.previas_consentidas
    }

    /// Se a sala pessoal sobe: «Não receber ligações», no PERFIL, desliga a
    /// sala inteira (tarefa 23 da F7).
    ///
    /// **Quem nunca escolheu recebe.** O código só serve se tocar, e uma
    /// instalação que nascesse surda daria um número que ninguém atende.
    #[must_use]
    pub fn receber_ligacoes(&self) -> bool {
        self.receber_ligacoes.unwrap_or(true)
    }

    /// Escreve a escolha de receber ligações.
    ///
    /// # Errors
    ///
    /// Falha se o arquivo não puder ser escrito.
    pub fn set_receber_ligacoes(&mut self, receber: bool) -> Result<()> {
        self.receber_ligacoes = Some(receber);
        self.write()
    }

    /// Se a tecla de falar vale com outra janela na frente.
    ///
    /// **Quem nunca escolheu não tem.** Um atalho do sistema tira a tecla dos
    /// outros programas enquanto vale, e isso só se faz a quem pediu.
    #[must_use]
    pub fn tecla_de_falar_global(&self) -> bool {
        self.tecla_de_falar_global.unwrap_or(false)
    }

    /// Escreve a escolha da tecla de falar fora da janela.
    ///
    /// # Errors
    ///
    /// Falha se o arquivo não puder ser escrito.
    pub fn set_tecla_de_falar_global(&mut self, ligada: bool) -> Result<()> {
        self.tecla_de_falar_global = Some(ligada);
        self.write()
    }

    /// Se o sistema avisa com a janela fora da frente.
    ///
    /// **Quem nunca escolheu não é avisado.** Uma notificação aparece por cima
    /// do que a pessoa está fazendo, e na tela bloqueada; e o sistema pergunta
    /// uma vez só se o programa pode mandá-las. Uma pergunta que chega sem
    /// ninguém ter pedido ensina a responder não — o mesmo argumento da
    /// permissão de captura de tela —, então ligar é um gesto, e o padrão é
    /// desligada.
    #[must_use]
    pub fn notificacoes_do_sistema(&self) -> bool {
        self.notificacoes_do_sistema.unwrap_or(false)
    }

    /// Escreve a escolha das notificações do sistema.
    ///
    /// # Errors
    ///
    /// Falha se o arquivo não puder ser escrito.
    pub fn set_notificacoes_do_sistema(&mut self, ligadas: bool) -> Result<()> {
        self.notificacoes_do_sistema = Some(ligadas);
        self.write()
    }

    /// Se o selo do perfil vai ao perfil nos servidores: «Mostrar o selo no
    /// perfil», em CONFIGURAÇÕES › CONTA.
    ///
    /// **Quem nunca escolheu mostra.** O selo é o que a pessoa comprou, e
    /// esconder é um gesto dela; o serviço nem sabe da escolha.
    #[must_use]
    pub fn mostrar_selo(&self) -> bool {
        self.mostrar_selo.unwrap_or(true)
    }

    /// Escreve a escolha de mostrar o selo.
    ///
    /// # Errors
    ///
    /// Falha se o arquivo não puder ser escrito.
    pub fn set_mostrar_selo(&mut self, mostrar: bool) -> Result<()> {
        self.mostrar_selo = Some(mostrar);
        self.write()
    }

    /// **«Receber as versões beta»** (CONFIGURAÇÕES › CONTA › Programa beta,
    /// 2.0.3). **Quem nunca escolheu não recebe**: uma versão beta pode ter
    /// defeitos, e é a pessoa da turma que pede. A casca só a cumpre com o
    /// selo da turma conferido; sem ele, o canal é o estável.
    #[must_use]
    pub fn canal_beta(&self) -> bool {
        self.canal_beta.unwrap_or(false)
    }

    /// Escreve a escolha do canal beta.
    ///
    /// # Errors
    ///
    /// Falha se o arquivo não puder ser escrito.
    pub fn set_canal_beta(&mut self, receber: bool) -> Result<()> {
        self.canal_beta = Some(receber);
        self.write()
    }

    /// **«Procurar atualizações ao abrir»** (2.0.9; emenda ao ADR 0026). **Quem
    /// nunca escolheu procura**: sem isso, quem não abre a configuração não
    /// fica sabendo que há versão nova. Só pergunta; baixar e instalar
    /// continuam pedindo o aperto da pessoa.
    #[must_use]
    pub fn procurar_atualizacao_ao_abrir(&self) -> bool {
        self.procurar_atualizacao_ao_abrir.unwrap_or(true)
    }

    /// Escreve a escolha de procurar ao abrir.
    ///
    /// # Errors
    ///
    /// Falha se o arquivo não puder ser escrito.
    pub fn set_procurar_atualizacao_ao_abrir(&mut self, procurar: bool) -> Result<()> {
        self.procurar_atualizacao_ao_abrir = Some(procurar);
        self.write()
    }

    /// **Os efeitos dos outros que esta pessoa vê** (CONFIGURAÇÕES ›
    /// APARÊNCIA). `None`: nunca escolheu (tudo automático).
    #[must_use]
    pub fn efeitos_dos_outros(&self) -> Option<EfeitosDosOutros> {
        self.efeitos_dos_outros
    }

    /// Escreve os efeitos dos outros (os escolhidos aqui, ou os que vieram de
    /// outro aparelho pela conta).
    ///
    /// # Errors
    ///
    /// Falha se o arquivo não puder ser escrito.
    pub fn set_efeitos_dos_outros(&mut self, efeitos: EfeitosDosOutros) -> Result<()> {
        self.efeitos_dos_outros = Some(efeitos);
        self.write()
    }

    fn write(&self) -> Result<()> {
        // Every setting, not only the one that just changed: this rewrites the
        // whole file, so a line left out here is a line deleted from disk. That
        // is how a second setting turns into a bug in the first one.
        let mut text = String::new();
        let modo = self.voice_mode.map(|mode| mode.as_str().to_owned());
        let padrao_do_microfone = self
            .padrao_do_microfone
            .map(|mode| mode.as_str().to_owned());
        let pares = self.pares_que_atende.map(|n| n.to_string());
        let assiste = self
            .assiste_por_par
            .map(|sim| if sim { "sim" } else { "nao" }.to_owned());
        let caminho = self
            .caminho_da_maquina
            .as_ref()
            .map(crate::caminho::CaminhoLembrado::escrever);
        let previas =
            (!self.previas_consentidas.is_empty()).then(|| self.previas_consentidas.join(" "));
        let supressao = self.supressao_de_ruido.map(|m| m.to_string());
        let abertura = self.abertura_da_voz_dbfs_milesimos.map(|m| m.to_string());
        let receber = self
            .receber_ligacoes
            .map(|sim| if sim { "sim" } else { "nao" }.to_owned());
        let tecla_global = self
            .tecla_de_falar_global
            .map(|sim| if sim { "sim" } else { "nao" }.to_owned());
        let notificacoes = self
            .notificacoes_do_sistema
            .map(|sim| if sim { "sim" } else { "nao" }.to_owned());
        let selo = self
            .mostrar_selo
            .map(|sim| if sim { "sim" } else { "nao" }.to_owned());
        let canal_beta = self
            .canal_beta
            .map(|sim| if sim { "sim" } else { "nao" }.to_owned());
        let procurar_ao_abrir = self
            .procurar_atualizacao_ao_abrir
            .map(|sim| if sim { "sim" } else { "nao" }.to_owned());
        let efeitos = self.efeitos_dos_outros.map(|e| e.escrever());
        for (name, value) in [
            (CAPTURE, &self.capture),
            (PLAYBACK, &self.playback),
            (VOICE_MODE, &modo),
            (PADRAO_DO_MICROFONE, &padrao_do_microfone),
            (PUSH_TO_TALK_KEY, &self.push_to_talk_key),
            (NICKNAME, &self.nickname),
            (PARES_QUE_ATENDE, &pares),
            (ASSISTE_POR_PAR, &assiste),
            (CAMINHO_DA_MAQUINA, &caminho),
            (PREVIAS_CONSENTIDAS, &previas),
            (SUPRESSAO_DE_RUIDO, &supressao),
            (ABERTURA_DA_VOZ, &abertura),
            (RECEBER_LIGACOES, &receber),
            (TECLA_DE_FALAR_GLOBAL, &tecla_global),
            (NOTIFICACOES_DO_SISTEMA, &notificacoes),
            (MOSTRAR_SELO, &selo),
            (CANAL_BETA, &canal_beta),
            (PROCURAR_AO_ABRIR, &procurar_ao_abrir),
            (EFEITOS_DOS_OUTROS, &efeitos),
        ] {
            let Some(value) = value else {
                continue;
            };
            text.push_str(name);
            text.push('\t');
            text.push_str(value);
            text.push('\n');
        }
        write_private(&self.path, text.as_bytes())
            .with_context(|| format!("could not write {}", self.path.display()))
    }
}

/// Removes what would break the format.
fn sanitise(value: &str) -> String {
    value
        .chars()
        .filter(|character| *character != '\t' && *character != '\n' && *character != '\r')
        .collect()
}

/// A mesma gravação restrita e **atômica** da identidade e da lista de visitados.
///
/// # Por que ela passou a ser a de lá
///
/// Havia duas cópias desta função — esta e a de [`crate::identity`] — e elas
/// divergiram: a de lá ganhou `sync_all` e esta não, e nenhuma das duas era
/// atômica. R13 da revisão da v15 consertou a de lá; deixar esta como estava
/// seria consertar metade de um defeito que aparece nos dois arquivos.
///
/// O estrago aqui é menor que o dos pins e não é nulo: este arquivo é reescrito
/// **inteiro** a cada mudança — ver [`Preferences::write`] —, então uma escrita
/// interrompida não perde uma preferência, perde todas.
fn arquivo_valido(bytes: &[u8]) -> bool {
    std::str::from_utf8(bytes).is_ok_and(|texto| {
        !texto.contains('\0')
            && texto
                .lines()
                .all(|linha| linha.is_empty() || linha.contains('\t'))
    })
}

fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    crate::arquivo_local::gravar(path, bytes, arquivo_valido)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let mut path = std::env::temp_dir();
        path.push(format!("seele-preferences-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        path.join("preferences")
    }

    #[test]
    fn a_chosen_microphone_survives_the_process() {
        // The whole reason this file exists. A picker whose pick is forgotten
        // when the window closes is a picker that has to be used every day.
        let path = scratch("survives");
        {
            let mut settings = Preferences::open(path.clone()).expect("open");
            settings
                .set_capture(Some("coreaudio:Scarlett Solo"))
                .expect("write");
        }
        let settings = Preferences::open(path).expect("reopen");
        assert_eq!(settings.capture(), Some("coreaudio:Scarlett Solo"));
    }

    #[test]
    fn a_chosen_output_survives_the_process() {
        let path = scratch("output-survives");
        {
            let mut settings = Preferences::open(path.clone()).expect("open");
            settings
                .set_playback(Some("coreaudio:Studio Display Speakers"))
                .expect("write");
        }
        let settings = Preferences::open(path).expect("reopen");
        assert_eq!(
            settings.playback(),
            Some("coreaudio:Studio Display Speakers")
        );
    }

    #[test]
    fn writing_one_setting_does_not_erase_the_other() {
        // The defect a second setting invents. `write` rewrites the whole file,
        // so a setter that forgot to put the other line back would delete it —
        // and the way that shows up is somebody choosing an output and finding
        // their microphone quietly back on the machine's default the next time
        // they start, with nothing anywhere connecting the two.
        // **Cada ajuste novo multiplica esta armadilha**, e por isso os quatro
        // são escritos um por um, na ordem em que um esquecimento apareceria:
        // quem escreve o último é quem tem mais chance de ter deixado os
        // outros três de fora do `write`.
        let path = scratch("both");
        {
            let mut settings = Preferences::open(path.clone()).expect("open");
            settings.set_capture(Some("alsa:hw:1,0")).expect("write");
            settings.set_playback(Some("alsa:hw:2,0")).expect("write");
            settings
                .set_voice_mode(Some(VoiceMode::VoiceActivated))
                .expect("write");
            settings.set_push_to_talk_key(Some("KeyF")).expect("write");
            settings.set_nickname(Some("marcela")).expect("write");
        }
        let settings = Preferences::open(path).expect("reopen");
        assert_eq!(settings.capture(), Some("alsa:hw:1,0"));
        assert_eq!(settings.playback(), Some("alsa:hw:2,0"));
        assert_eq!(settings.voice_mode(), Some(VoiceMode::VoiceActivated));
        assert_eq!(settings.push_to_talk_key(), Some("KeyF"));
        assert_eq!(settings.nickname(), Some("marcela"));
    }

    #[test]
    fn o_modo_escolhido_atravessa_o_processo() {
        // O pedido que trouxe este ajuste: quem escolhe voz não quer achar
        // push-to-talk de volta amanhã. Os três, porque um `match` que
        // esquecesse um ramo só erraria naquele.
        for modo in [
            VoiceMode::PushToTalk,
            VoiceMode::VoiceActivated,
            VoiceMode::Open,
        ] {
            let path = scratch(&format!("modo-{}", modo.as_str()));
            {
                let mut settings = Preferences::open(path.clone()).expect("open");
                settings.set_voice_mode(Some(modo)).expect("write");
            }
            let settings = Preferences::open(path).expect("reopen");
            assert_eq!(settings.voice_mode(), Some(modo), "{}", modo.as_str());
        }
    }

    #[test]
    fn um_modo_que_esta_versao_nao_conhece_le_como_nao_escolhido() {
        // Uma versão mais nova pode escrever um quarto modo. Esta não pode
        // adivinhar qual é — e transformá-lo em push-to-talk seria sobrescrever
        // uma escolha que ela apenas não entendeu. Fica sem valor, que é o que
        // o cabeçalho do módulo promete para nome desconhecido.
        let path = scratch("modo-do-futuro");
        // O `open` é quem cria o diretório; semear antes dele escreveria no nada.
        Preferences::open(path.clone()).expect("criar o diretório");
        std::fs::write(&path, "voice_mode\tsussurro\n").expect("semear");
        let settings = Preferences::open(path).expect("open");
        assert_eq!(settings.voice_mode(), None);
    }

    // ---- o padrão de quem não escolheu (pedido do dono, 13/11/2026) ----

    #[test]
    fn quem_chega_numa_instalacao_nova_fala_sem_tecla() {
        // O pedido: «o padrão agora para novos usuários […] é o microfone
        // aberto, não usando o botão». Instalação nova é a que não tinha nem
        // arquivo nem chave quando esta versão abriu pela primeira vez.
        let path = scratch("padrao-de-quem-chega");
        let mut settings = Preferences::open(path.clone()).expect("open");
        assert!(!settings.havia_arquivo(), "a pasta nova já tinha arquivo");
        assert_eq!(
            settings
                .assentar_o_padrao_do_microfone(false)
                .expect("assentar"),
            VoiceMode::DE_QUEM_CHEGA
        );
        assert_eq!(settings.modo_do_microfone(), VoiceMode::DE_QUEM_CHEGA);
        // E não é escolha: a pessoa continua sem ter escolhido nada.
        assert_eq!(settings.voice_mode(), None);
        // O sempre aberto, e não a tecla (decisão do dono, 13/11/2026).
        assert_eq!(VoiceMode::DE_QUEM_CHEGA, VoiceMode::Open);

        // **A segunda abertura não muda de ideia.** Agora há arquivo (e, no
        // produto, chave): refeita a conta, a instalação nova viraria uma que
        // «já usava», e o microfone de quem chegou ontem voltaria para a tecla.
        let mut de_novo = Preferences::open(path).expect("reopen");
        assert!(de_novo.havia_arquivo());
        assert_eq!(
            de_novo
                .assentar_o_padrao_do_microfone(true)
                .expect("assentar de novo"),
            VoiceMode::DE_QUEM_CHEGA,
            "a segunda abertura refez a conta e devolveu a tecla a quem chegou ontem"
        );
        assert_eq!(de_novo.modo_do_microfone(), VoiceMode::DE_QUEM_CHEGA);
    }

    #[test]
    fn quem_ja_usava_e_nunca_escolheu_continua_na_tecla() {
        // O outro lado do mesmo pedido: a escolha só vai para o disco quando a
        // pessoa escolhe, então quem usa há um ano sem abrir a configuração
        // tem o mesmo arquivo de quem instalou hoje — sem `voice_mode`. Sem
        // separar os dois, a atualização abriria o microfone dele sozinho.
        let path = scratch("padrao-de-quem-ja-usava");
        {
            // Uma instalação de antes: tem apelido e microfone, e nenhum modo.
            let mut antiga = Preferences::open(path.clone()).expect("open");
            antiga.set_nickname(Some("marcela")).expect("write");
            antiga.set_capture(Some("alsa:hw:1,0")).expect("write");
        }
        let mut settings = Preferences::open(path.clone()).expect("reopen");
        assert!(settings.havia_arquivo());
        assert_eq!(settings.voice_mode(), None);
        assert_eq!(
            settings
                .assentar_o_padrao_do_microfone(settings.havia_arquivo())
                .expect("assentar"),
            VoiceMode::PushToTalk
        );
        assert_eq!(settings.modo_do_microfone(), VoiceMode::PushToTalk);
        // Assentar não apagou o que já estava lá, e fica para a próxima abertura.
        let depois = Preferences::open(path).expect("reopen");
        assert_eq!(depois.nickname(), Some("marcela"));
        assert_eq!(depois.capture(), Some("alsa:hw:1,0"));
        assert_eq!(depois.padrao_do_microfone(), Some(VoiceMode::PushToTalk));
        assert_eq!(depois.modo_do_microfone(), VoiceMode::PushToTalk);
        assert_eq!(depois.voice_mode(), None);
    }

    #[test]
    fn quem_escolheu_continua_com_o_que_escolheu() {
        // Os três modos, nas duas instalações: o padrão é um argumento sobre
        // quem não escolheu, e não toca em quem escolheu — inclusive em quem
        // escolheu a tecla de propósito numa instalação nova, e em quem
        // escolheu a voz numa antiga.
        for ja_usava in [false, true] {
            for modo in [
                VoiceMode::PushToTalk,
                VoiceMode::VoiceActivated,
                VoiceMode::Open,
            ] {
                let path = scratch(&format!("escolhido-{}-{ja_usava}", modo.as_str()));
                {
                    let mut settings = Preferences::open(path.clone()).expect("open");
                    settings.set_voice_mode(Some(modo)).expect("write");
                }
                let mut settings = Preferences::open(path.clone()).expect("reopen");
                settings
                    .assentar_o_padrao_do_microfone(ja_usava)
                    .expect("assentar");
                assert_eq!(settings.voice_mode(), Some(modo));
                assert_eq!(settings.modo_do_microfone(), modo, "{}", modo.as_str());
                let depois = Preferences::open(path).expect("reopen");
                assert_eq!(depois.modo_do_microfone(), modo, "{}", modo.as_str());
            }
        }
    }

    #[test]
    fn uma_instalacao_que_ninguem_assentou_fica_na_tecla() {
        // O lado seguro de não saber. Sem escolha e sem padrão assentado — o
        // disco recusou a escrita, ou o arquivo foi aberto por um cliente que
        // não assenta —, o microfone espera a tecla: o engano para o outro lado
        // é um microfone que abre sozinho na máquina de quem nunca pediu.
        let settings = Preferences::open(scratch("ninguem-assentou")).expect("open");
        assert_eq!(settings.padrao_do_microfone(), None);
        assert_eq!(settings.modo_do_microfone(), VoiceMode::PushToTalk);

        // E um padrão que esta versão não sabe ler é um que ninguém assentou.
        let path = scratch("padrao-do-futuro");
        Preferences::open(path.clone()).expect("criar o diretório");
        std::fs::write(&path, "padrao_do_microfone\tsussurro\n").expect("semear");
        let settings = Preferences::open(path).expect("open");
        assert_eq!(settings.padrao_do_microfone(), None);
        assert_eq!(settings.modo_do_microfone(), VoiceMode::PushToTalk);
    }

    #[test]
    fn voltar_ao_padrao_volta_ao_padrao_desta_instalacao() {
        // `set_voice_mode(None)` é «desfazer a escolha», e o que vale depois é
        // o padrão assentado aqui, e não um padrão único para todo mundo.
        for (ja_usava, esperado) in [
            (false, VoiceMode::DE_QUEM_CHEGA),
            (true, VoiceMode::DE_QUEM_JA_USAVA),
        ] {
            let path = scratch(&format!("volta-ao-padrao-{ja_usava}"));
            let mut settings = Preferences::open(path.clone()).expect("open");
            settings
                .assentar_o_padrao_do_microfone(ja_usava)
                .expect("assentar");
            settings
                .set_voice_mode(Some(VoiceMode::Open))
                .expect("write");
            assert_eq!(settings.modo_do_microfone(), VoiceMode::Open);
            settings.set_voice_mode(None).expect("write");
            let depois = Preferences::open(path).expect("reopen");
            assert_eq!(depois.modo_do_microfone(), esperado);
        }
    }

    #[test]
    fn a_tecla_nao_pode_quebrar_o_formato() {
        // Uma tabulação dentro do valor faria a próxima leitura ver dois
        // ajustes onde há um. O `code` de um teclado nunca teria uma — mas o
        // que chega aqui vem da casca, e o que a casca manda é dela.
        let path = scratch("tecla-suja");
        {
            let mut settings = Preferences::open(path.clone()).expect("open");
            settings
                .set_push_to_talk_key(Some("Key\tF\nplayback\tfalso"))
                .expect("write");
        }
        let settings = Preferences::open(path).expect("reopen");
        assert_eq!(settings.push_to_talk_key(), Some("KeyFplaybackfalso"));
        assert_eq!(
            settings.playback(),
            None,
            "a tecla inventou um segundo ajuste"
        );
    }

    #[test]
    fn the_two_settings_do_not_read_as_each_other() {
        // Both are ids of the same shape, written with the same grammar, and a
        // reader that matched the wrong name would send somebody's speakers to
        // the microphone. The compiler has nothing to say about it: they are
        // both `Option<String>`.
        let path = scratch("crossed");
        {
            let mut settings = Preferences::open(path.clone()).expect("open");
            settings.set_capture(Some("o microfone")).expect("write");
        }
        let settings = Preferences::open(path).expect("reopen");
        assert_eq!(settings.capture(), Some("o microfone"));
        assert_eq!(
            settings.playback(),
            None,
            "the microphone was read back as the sound output"
        );
    }

    #[test]
    fn nothing_written_down_means_the_machines_default() {
        let settings = Preferences::open(scratch("unset")).expect("open");
        assert_eq!(settings.capture(), None);
        assert_eq!(settings.playback(), None);
    }

    #[test]
    fn going_back_to_the_default_erases_the_choice() {
        // Not merely "stops being applied": the line has to leave the file, or
        // the next build to read it would find the old id still sitting there.
        let path = scratch("cleared");
        {
            let mut settings = Preferences::open(path.clone()).expect("open");
            settings.set_capture(Some("alsa:hw:1,0")).expect("write");
            settings.set_capture(None).expect("clear");
        }
        let text = std::fs::read_to_string(&path).expect("read");
        assert!(
            !text.contains("alsa:hw:1,0"),
            "the cleared id is still in the file: {text:?}"
        );
        assert_eq!(Preferences::open(path).expect("reopen").capture(), None);
    }

    #[test]
    fn an_id_with_a_tab_in_it_cannot_forge_a_second_setting() {
        // `cpal` builds ids out of strings the operating system hands over, and
        // this file's whole grammar is one tab per line. Without the filter, an
        // id carrying one would be read back as a different, shorter id.
        let path = scratch("forged");
        {
            let mut settings = Preferences::open(path.clone()).expect("open");
            settings
                .set_capture(Some("coreaudio:Mic\tcapture\televado"))
                .expect("write");
        }
        let settings = Preferences::open(path).expect("reopen");
        assert_eq!(settings.capture(), Some("coreaudio:Miccaptureelevado"));
    }

    #[test]
    fn an_output_id_with_a_tab_in_it_cannot_forge_the_microphone_setting() {
        // Worse than the same hole on the capture side, and that is why it gets
        // its own test rather than being assumed from the twin: with two
        // settings in one file, an unfiltered tab in an output id writes a
        // `capture` line. Choosing where the sound comes out would change which
        // microphone opens, and nothing on either screen would connect the two.
        let path = scratch("forged-capture");
        {
            let mut settings = Preferences::open(path.clone()).expect("open");
            settings
                .set_playback(Some("coreaudio:Caixa\ncapture\tum microfone alheio"))
                .expect("write");
        }
        let settings = Preferences::open(path).expect("reopen");
        assert_eq!(
            settings.capture(),
            None,
            "an output id wrote itself a microphone setting"
        );
    }

    #[test]
    fn preferences_recover_after_truncation() {
        let path = scratch("recover");
        let mut settings = Preferences::open(path.clone()).unwrap();
        settings.set_capture(Some("Microfone escolhido")).unwrap();
        std::fs::write(&path, b"\0").unwrap();
        let restored = Preferences::open(path.clone()).unwrap();
        assert_eq!(restored.capture(), Some("Microfone escolhido"));
        assert_eq!(std::fs::read(path).unwrap(), b"\0");
    }

    #[test]
    fn corrupted_preferences_are_not_silently_reset() {
        // A settings file that got truncated must not stop a client from
        // starting. Every default still works.
        let path = scratch("nonsense");
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("mkdir");
        }
        std::fs::write(&path, "\0\u{feff}not a setting\nfuturo\tvalor\n").expect("write");

        let antes = std::fs::read(&path).unwrap();
        assert!(Preferences::open(path.clone()).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), antes);
    }

    /// **O consentimento da malha sobrevive ao fechamento da janela.**
    ///
    /// Ele viaja na declaração de identidade, que sai a cada conexão. Se não
    /// fosse guardado, quem optou por emprestar teria de optar de novo toda
    /// vez — e um opt-in que se perde é um opt-in que ninguém usa.
    #[test]
    fn o_consentimento_do_caminho_entre_pares_atravessa_o_fechamento() {
        let caminho = scratch("malha-atravessa");

        {
            let mut p = Preferences::open(caminho.clone()).expect("abrir");
            assert_eq!(
                p.caminho_entre_pares(),
                (0, false),
                "o padrão é não participar"
            );
            p.set_caminho_entre_pares(1, true).expect("gravar");
        }

        let relido = Preferences::open(caminho).expect("reabrir");
        assert_eq!(relido.caminho_entre_pares(), (1, true));
    }

    /// E desligar é um estado gravado, e não a ausência de arquivo: sem isto,
    /// «desliguei» e «nunca escolhi» seriam indistinguíveis no disco — e a
    /// primeira escrita seguinte poderia ressuscitar a escolha antiga.
    #[test]
    fn desligar_a_malha_e_gravado_e_nao_apagado() {
        let caminho = scratch("malha-desligada");

        {
            let mut p = Preferences::open(caminho.clone()).expect("abrir");
            p.set_caminho_entre_pares(1, true).expect("ligar");
            p.set_caminho_entre_pares(0, false).expect("desligar");
        }

        let texto = std::fs::read_to_string(&caminho).expect("ler o arquivo");
        assert!(
            texto.contains("pares_que_atende\t0"),
            "o zero foi gravado: {texto}"
        );
        assert!(
            texto.contains("assiste_por_par\tnao"),
            "o não foi gravado: {texto}"
        );
        assert_eq!(
            Preferences::open(caminho)
                .expect("reabrir")
                .caminho_entre_pares(),
            (0, false)
        );
    }

    /// **A subida da máquina só sobe.**
    ///
    /// A sonda mede o que a janela carregou, e uma transmissão curta num
    /// momento ruim mede pouco sem que o cano tenha encolhido. Guardar o menor
    /// faria a sessão seguinte começar pior por causa de um instante — e a
    /// sonda desce sozinha quando dói; subir é que custa os vinte e cinco
    /// segundos.
    #[test]
    fn a_subida_da_maquina_guarda_a_maior_e_ignora_o_instante_ruim() {
        // Abaixo de `TETO_DA_SEMENTE_BPS`, para o teto não esconder a regra.
        // Instante e rede ditos: a rede da máquina pode mudar entre duas linhas.
        let (agora, rede) = (1_800_000_000_i64, "rede-da-bancada");
        let caminho = scratch("caminho-da-maquina");
        let mut p = Preferences::open(caminho.clone()).expect("abrir");
        assert_eq!(
            p.caminho_da_maquina_em(agora, rede),
            None,
            "nada medido ainda"
        );

        p.anotar_caminho_da_maquina_em(4_000_000, agora, rede)
            .expect("primeira");
        assert_eq!(p.caminho_da_maquina_em(agora, rede), Some(4_000_000));

        p.anotar_caminho_da_maquina_em(1_000_000, agora, rede)
            .expect("um instante ruim");
        assert_eq!(
            p.caminho_da_maquina_em(agora, rede),
            Some(4_000_000),
            "uma janela ruim não encolhe o que a máquina já provou carregar"
        );

        p.anotar_caminho_da_maquina_em(6_000_000, agora, rede)
            .expect("cano maior");
        assert_eq!(p.caminho_da_maquina_em(agora, rede), Some(6_000_000));

        assert_eq!(
            Preferences::open(caminho)
                .expect("reabrir")
                .caminho_da_maquina_em(agora, rede),
            Some(6_000_000),
            "e atravessa o fechamento da janela"
        );
    }

    /// **A subida lembrada não fala pela rede de hoje.** Decisão da 0.17: a de
    /// outra rede, a de mais de uma semana e o número sem data da 0.16 não
    /// semeiam, e nenhuma semeia acima de `TETO_DA_SEMENTE_BPS`. E «a maior»
    /// só segura dentro da mesma rede: a medida de outra rede não impede a nova.
    #[test]
    fn a_subida_da_maquina_e_conferida_pela_rede_pela_idade_e_tem_teto() {
        use crate::caminho::{IDADE_MAXIMA_DA_LEMBRANCA_S, TETO_DA_SEMENTE_BPS};
        let casa = "enlace-0.17|192.168.0.10|-";
        let trabalho = "enlace-0.17|10.20.0.33|-";
        let agora = 1_800_000_000_i64;
        let caminho = scratch("caminho-da-maquina-conferido");
        let mut p = Preferences::open(caminho.clone()).expect("abrir");

        p.anotar_caminho_da_maquina_em(50_000_000, agora, casa)
            .expect("casa");
        assert_eq!(
            p.caminho_da_maquina_em(agora, casa),
            Some(TETO_DA_SEMENTE_BPS),
            "a semente passou do teto"
        );
        assert_eq!(p.caminho_da_maquina_em(agora, trabalho), None);
        assert_eq!(
            p.caminho_da_maquina_em(agora + IDADE_MAXIMA_DA_LEMBRANCA_S + 1, casa),
            None,
            "uma medida de mais de uma semana semeou"
        );

        // No trabalho, uma medida menor substitui a de casa: a de casa não
        // vale lá, e não pode segurar o lugar.
        p.anotar_caminho_da_maquina_em(3_000_000, agora + 60, trabalho)
            .expect("trabalho");
        assert_eq!(
            p.caminho_da_maquina_em(agora + 60, trabalho),
            Some(3_000_000)
        );

        // A linha da 0.16: o número solto não se lê.
        std::fs::write(&caminho, "caminho_da_maquina_bps\t12480000\n").expect("escrever");
        let da_016 = Preferences::open(caminho).expect("reabrir");
        assert_eq!(da_016.caminho_da_maquina_em(agora, casa), None);
        assert_eq!(da_016.caminho_da_maquina(), None);
    }

    /// «Não receber ligações», no PERFIL (tarefa 23 da F7): o padrão de quem
    /// nunca escolheu é receber, a escolha atravessa o processo, e escrevê-la
    /// não apaga as outras.
    #[test]
    fn esconder_o_selo_atravessa_o_processo_e_o_padrao_e_mostrar() {
        let caminho = scratch("mostrar-selo");
        assert!(
            Preferences::open(caminho.clone())
                .expect("abrir")
                .mostrar_selo(),
            "uma instalação nova nasceu escondendo o selo"
        );
        {
            let mut p = Preferences::open(caminho.clone()).expect("abrir");
            p.set_receber_ligacoes(false).expect("ligações");
            p.set_mostrar_selo(false).expect("esconder");
        }
        let p = Preferences::open(caminho.clone()).expect("reabrir");
        assert!(!p.mostrar_selo(), "o selo voltou depois de escondido");
        assert!(!p.receber_ligacoes(), "esconder o selo apagou as ligações");
        {
            let mut p = Preferences::open(caminho.clone()).expect("abrir");
            p.set_mostrar_selo(true).expect("mostrar");
        }
        assert!(Preferences::open(caminho).expect("reabrir").mostrar_selo());
    }

    /// Os efeitos dos outros (2.0.6): nunca escolhidos é `None`; a escolha
    /// atravessa o processo com o automático, o sim e o não de cada um, e
    /// escrevê-la não apaga o selo nem o canal beta. Uma linha torta lê
    /// automático, sem derrubar o arquivo.
    #[test]
    fn os_efeitos_dos_outros_atravessam_o_processo_sem_apagar_vizinhos() {
        let caminho = scratch("efeitos-dos-outros");
        assert_eq!(
            Preferences::open(caminho.clone())
                .expect("abrir")
                .efeitos_dos_outros(),
            None
        );
        let escolha = EfeitosDosOutros {
            brilho: Some(false),
            carimbo: None,
            moldura: Some(true),
            selo: Some(false),
            banner: Some(false),
        };
        {
            let mut p = Preferences::open(caminho.clone()).expect("abrir");
            p.set_mostrar_selo(false).expect("esconder");
            p.set_efeitos_dos_outros(escolha).expect("efeitos");
            p.set_canal_beta(true).expect("canal");
        }
        let p = Preferences::open(caminho.clone()).expect("reabrir");
        assert_eq!(p.efeitos_dos_outros(), Some(escolha));
        assert!(!p.mostrar_selo());
        assert!(p.canal_beta());
        assert_eq!(
            EfeitosDosOutros::ler("brilho:talvez moldura:nao lixo selo:sim:x"),
            EfeitosDosOutros {
                moldura: Some(false),
                ..EfeitosDosOutros::default()
            }
        );
        assert_eq!(EfeitosDosOutros::ler(&escolha.escrever()), escolha);
        // A linha de antes do banner (2.0.6 sem ele) lê com o banner automático.
        assert_eq!(
            EfeitosDosOutros::ler("brilho:nao carimbo:auto moldura:auto selo:sim"),
            EfeitosDosOutros {
                brilho: Some(false),
                selo: Some(true),
                ..EfeitosDosOutros::default()
            }
        );
        // E o JSON que viaja pela conta, com e sem o campo novo.
        let antigo: EfeitosDosOutros =
            serde_json::from_str(r#"{"brilho":false,"carimbo":null,"moldura":null,"selo":true}"#)
                .expect("json de antes");
        assert_eq!(antigo.banner, None);
        let novo: EfeitosDosOutros = serde_json::from_str(r#"{"banner":false,"futuro":true}"#)
            .expect("json com campo a mais");
        assert_eq!(novo.banner, Some(false));
    }

    /// O canal beta: quem nunca escolheu fica no estável, a escolha atravessa
    /// o processo, e escrevê-la não apaga o selo.
    #[test]
    fn o_canal_beta_comeca_desligado_e_atravessa_o_processo() {
        let caminho = scratch("canal-beta");
        assert!(!Preferences::open(caminho.clone())
            .expect("abrir")
            .canal_beta());
        {
            let mut p = Preferences::open(caminho.clone()).expect("abrir");
            p.set_mostrar_selo(false).expect("esconder");
            p.set_canal_beta(true).expect("ligar");
        }
        let p = Preferences::open(caminho.clone()).expect("reabrir");
        assert!(p.canal_beta(), "o canal beta não ficou ligado");
        assert!(!p.mostrar_selo(), "ligar o canal beta apagou o selo");
        {
            let mut p = Preferences::open(caminho.clone()).expect("abrir");
            p.set_canal_beta(false).expect("desligar");
        }
        assert!(!Preferences::open(caminho).expect("reabrir").canal_beta());
    }

    /// Procurar ao abrir (2.0.9): quem nunca escolheu procura, a escolha
    /// atravessa o processo, e escrevê-la não mexe no canal beta.
    #[test]
    fn procurar_ao_abrir_comeca_ligado_e_atravessa_o_processo() {
        let caminho = scratch("procurar-ao-abrir");
        {
            let mut p = Preferences::open(caminho.clone()).expect("abrir");
            assert!(p.procurar_atualizacao_ao_abrir());
            p.set_canal_beta(true).expect("canal");
            p.set_procurar_atualizacao_ao_abrir(false)
                .expect("desligar");
        }
        let mut p = Preferences::open(caminho.clone()).expect("reabrir");
        assert!(!p.procurar_atualizacao_ao_abrir(), "o desligado voltou");
        assert!(p.canal_beta(), "desligar a procura apagou o canal beta");
        p.set_procurar_atualizacao_ao_abrir(true).expect("ligar");
        assert!(Preferences::open(caminho)
            .expect("reabrir")
            .procurar_atualizacao_ao_abrir());
    }

    #[test]
    fn nao_receber_ligacoes_atravessa_o_processo_e_o_padrao_e_receber() {
        let caminho = scratch("receber-ligacoes");
        assert!(
            Preferences::open(caminho.clone())
                .expect("abrir")
                .receber_ligacoes(),
            "uma instalação nova nasceu sem receber ligações"
        );
        {
            let mut p = Preferences::open(caminho.clone()).expect("abrir");
            p.set_nickname(Some("marcela")).expect("apelido");
            p.set_receber_ligacoes(false).expect("desligar");
        }
        let p = Preferences::open(caminho.clone()).expect("reabrir");
        assert!(
            !p.receber_ligacoes(),
            "a sala voltou ligada depois de a pessoa a desligar"
        );
        assert_eq!(p.nickname(), Some("marcela"), "desligar apagou o apelido");
        {
            let mut p = Preferences::open(caminho.clone()).expect("abrir");
            p.set_receber_ligacoes(true).expect("religar");
        }
        assert!(Preferences::open(caminho)
            .expect("reabrir")
            .receber_ligacoes());
    }

    /// A tecla de falar fora da janela: desligada em quem nunca escolheu, a
    /// escolha atravessa o processo, e escrevê-la não apaga a tecla; nem a
    /// tecla a apaga.
    #[test]
    fn a_tecla_de_falar_global_nasce_desligada_e_atravessa_o_processo() {
        let caminho = scratch("tecla-global");
        assert!(
            !Preferences::open(caminho.clone())
                .expect("abrir")
                .tecla_de_falar_global(),
            "uma instalação nova nasceu com atalho no sistema sem ninguém pedir"
        );
        {
            let mut p = Preferences::open(caminho.clone()).expect("abrir");
            p.set_push_to_talk_key(Some("KeyF")).expect("tecla");
            p.set_tecla_de_falar_global(true).expect("ligar");
        }
        {
            let mut p = Preferences::open(caminho.clone()).expect("reabrir");
            assert!(p.tecla_de_falar_global(), "a escolha não atravessou");
            assert_eq!(p.push_to_talk_key(), Some("KeyF"), "ligar apagou a tecla");
            p.set_push_to_talk_key(Some("KeyG"))
                .expect("trocar a tecla");
        }
        let mut p = Preferences::open(caminho.clone()).expect("reabrir");
        assert!(
            p.tecla_de_falar_global(),
            "trocar a tecla desligou o atalho"
        );
        p.set_tecla_de_falar_global(false).expect("desligar");
        assert!(!Preferences::open(caminho)
            .expect("reabrir")
            .tecla_de_falar_global());
    }

    /// As notificações do sistema: desligadas em quem nunca escolheu, a
    /// escolha atravessa o processo, e escrevê-la não apaga outra preferência;
    /// nem outra a apaga (o arquivo é reescrito inteiro a cada gravação).
    #[test]
    fn as_notificacoes_do_sistema_nascem_desligadas_e_atravessam_o_processo() {
        let caminho = scratch("notificacoes-do-sistema");
        assert!(
            !Preferences::open(caminho.clone())
                .expect("abrir")
                .notificacoes_do_sistema(),
            "uma instalação nova nasceu avisando pelo sistema sem ninguém pedir"
        );
        {
            let mut p = Preferences::open(caminho.clone()).expect("abrir");
            p.set_tecla_de_falar_global(true).expect("tecla");
            p.set_notificacoes_do_sistema(true).expect("ligar");
        }
        {
            let mut p = Preferences::open(caminho.clone()).expect("reabrir");
            assert!(p.notificacoes_do_sistema(), "a escolha não atravessou");
            assert!(
                p.tecla_de_falar_global(),
                "ligar as notificações apagou a tecla de fora da janela"
            );
            p.set_receber_ligacoes(false).expect("outra preferência");
        }
        let mut p = Preferences::open(caminho.clone()).expect("reabrir");
        assert!(
            p.notificacoes_do_sistema(),
            "gravar outra preferência desligou as notificações"
        );
        p.set_notificacoes_do_sistema(false).expect("desligar");
        assert!(!Preferences::open(caminho)
            .expect("reabrir")
            .notificacoes_do_sistema());
    }

    /// Zero é «ninguém compartilhou tela», e não uma medida de zero.
    #[test]
    fn zero_nao_e_medida_e_nao_apaga_a_que_havia() {
        let caminho = scratch("caminho-zero");
        let mut p = Preferences::open(caminho).expect("abrir");
        // Instante e rede ditos: a rede da máquina pode mudar entre duas linhas,
        // e aí a medida deixa de valer, que é o certo e não é o que se prova aqui.
        let (agora, rede) = (1_800_000_000_i64, "rede-da-bancada");
        p.anotar_caminho_da_maquina_em(8_000_000, agora, rede)
            .expect("medir");
        p.anotar_caminho_da_maquina_em(0, agora, rede)
            .expect("sessão sem tela");
        assert_eq!(p.caminho_da_maquina_em(agora, rede), Some(8_000_000));
    }
}
