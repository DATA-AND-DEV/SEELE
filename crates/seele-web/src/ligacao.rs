//! **A ligação do navegador**: o aperto de mão e o fluxo de controle de uma
//! sessão, sem rede (Tarefa 2.6 da F4).
//!
//! A página abre a WebTransport e o fluxo bidirecional de controle, e daí em
//! diante só carrega bytes: os que chegam do fluxo entram em
//! [`Ligacao::chegou`], e os que saem ela tira de [`Ligacao::para_o_fio`] e
//! escreve. Quanto pesa um quadro, que carimbo ele leva, o que se responde a um
//! desafio e o que uma resposta quer dizer moram aqui, no mesmo `seele-proto`
//! do desktop: **nenhuma linha do protocolo em JavaScript**
//! (`specs/06-clientes-gui.md:19`).
//!
//! O aperto é o do desktop (`seele_core::client::handshake` e `concluir`):
//! o `Hello` com a mínima desta build, o carimbo da primeira resposta conferido
//! antes do `decode` (ADR 0058), a prova sobre a impressão **que a conexão
//! conferiu** (o `fp=` do link, que é o certificado longo: medição 3 do ADR
//! 0057), o anúncio de MODs comparado com o que já foi aceito, e a sessão.
//!
//! **A chave não passa por aqui.** A identidade do navegador é uma chave
//! Ed25519 da WebCrypto que não se exporta (`identidade-web.js`): a ligação
//! devolve os bytes a assinar ([`Passo::Assinar`]), a página assina, e a
//! assinatura volta por [`Ligacao::assinado`]. É o S2 do adendo de 08/10/2026,
//! §9, do lado de cá: o que se assina é a mensagem que o `seele-proto` monta,
//! e nunca bytes vindos do fio.
//!
//! # A ligação pelo código (ADR 0068)
//!
//! Quando o pedido traz o código de uma pessoa, quem atende é a sala pessoal
//! dela, e a página só sabe o código. A impressão DTLS veio do ponto de
//! encontro, que não é confiável. Por isso **o `Hello` não existe até a
//! apresentação conferir**: a ligação nasce em `Etapa::Apresentacao`, com a
//! fila de saída vazia, e [`Ligacao::apresentada`] confere a assinatura da sala
//! sobre a impressão DTLS desta conexão, o código contra a chave e o pino da
//! chave inteira. É a mesma função do desktop
//! (`seele_sessao::confere_codigo::confere_apresentacao`), com os mesmos 96
//! bytes de apresentação. Uma chave que não bate acaba a entrada
//! sem que nada do que a página diria chegue a quem atendeu.
//!
//! Uma recusa sai no JSON do `seele_ffi::ConnectionError`, com as mesmas
//! regras do `classify_connect_failure` da FFI: a casca diz a mesma frase nas
//! duas, e a conformidade (`dois_produtores_de_recusa.rs`) confere.

use seele_proto::codigo::Codigo;
use seele_proto::control::{
    decode, decode_da_lista, encode_em, ClientMessage, ControlError, Lido, ServerMessage,
    MAX_NICKNAME_LEN, NONCE_LEN,
};
use seele_proto::mods::{ModAnunciado, Plataforma, PlataformasDoMod};
use seele_proto::quadro::{enquadrar, Desenquadrador};
use seele_proto::version::{
    confere_o_carimbo, linha_de, linha_do_protocolo, Linha, FAIXA, VERSAO_MINIMA,
};
use seele_sessao::confere_codigo::FalhaDoCodigo;
use seele_sessao::retrato::EndReason;
use seele_sessao::SessionInfo;
use serde_json::{json, Value};

use crate::sessao::Sessao;

/// Como o navegador se apresenta no `Hello`: `navegador/` e o número do
/// pacote, quando quem empacota o põe, e nunca o do `Cargo.toml` (o mesmo
/// cuidado do `quem_sou_eu` do desktop); sem ele, `navegador/local`.
#[must_use]
pub fn quem_sou_eu() -> String {
    format!(
        "navegador/{}",
        option_env!("SEELE_VERSAO").unwrap_or("local")
    )
}

/// O `verify_strict` do Ed25519 que a conferência do código
/// (`seele_sessao::confere_codigo`) pede: uma chave que não é ponto válido
/// também não confere.
fn assinatura_confere(chave: &[u8; 32], mensagem: &[u8], assinatura: &[u8; 64]) -> bool {
    ed25519_dalek::VerifyingKey::from_bytes(chave).is_ok_and(|verificadora| {
        verificadora
            .verify_strict(mensagem, &ed25519_dalek::Signature::from_bytes(assinatura))
            .is_ok()
    })
}

/// O que a página sabe antes de discar.
#[derive(Debug, Clone)]
pub struct Pedido {
    /// O código de quem se chama, numa ligação pelo código (ADR 0068). Com
    /// ele, quem atende é uma sala pessoal: o `Hello` espera a apresentação
    /// ([`Ligacao::apresentada`]), e o `Tocando` é uma resposta legítima.
    pub codigo: Option<Codigo>,
    /// O apelido digitado.
    pub apelido: String,
    /// A chave pública Ed25519 desta identidade.
    pub chave_publica: [u8; 32],
    /// A impressão do certificado do servidor, o `fp=` do link: é a que a
    /// página escreveu como o `a=fingerprint` do anfitrião, e que o DTLS
    /// conferiu (contrato da 0.17, D3). **Numa ligação pelo código ela não vem
    /// da página**: é a da chave que a sala provou, posta por
    /// [`Ligacao::apresentada`].
    pub impressao: [u8; 32],
    /// A impressão do certificado DTLS **desta** página nesta conexão (o
    /// `RTCCertificate` efêmero que ela gerou), que a prova D5 leva.
    pub impressao_dtls: [u8; 32],
    /// O segredo do convite, quando a entrada é por convite.
    pub convite: Option<String>,
    /// O conjunto de MODs que esta pessoa já aceitou neste servidor.
    pub aceito: Option<String>,
}

impl Pedido {
    /// O pedido no JSON da página: `{"apelido", "chave_publica", "impressao",
    /// "impressao_dtls", "convite", "aceito"}`, com a chave e as impressões em
    /// hex (64 dígitos) e os dois últimos podendo faltar. Numa ligação pelo
    /// código, `{"codigo": "XXXX-…"}` no lugar da `impressao`, que a página não
    /// tem como saber.
    ///
    /// # Errors
    ///
    /// O texto que não é esse objeto, numa frase para o registro.
    pub fn de_json(texto: &str) -> Result<Self, String> {
        let lido: Value = serde_json::from_str(texto).map_err(|erro| erro.to_string())?;
        let texto_de = |campo: &str| -> Result<Option<String>, String> {
            match lido.get(campo) {
                None | Some(Value::Null) => Ok(None),
                Some(Value::String(valor)) => Ok(Some(valor.clone())),
                Some(_) => Err(format!("`{campo}` não é texto")),
            }
        };
        let trinta_e_dois = |campo: &str| -> Result<[u8; 32], String> {
            let hex = texto_de(campo)?.ok_or_else(|| format!("falta `{campo}`"))?;
            bytes_do_hex(&hex).ok_or_else(|| format!("`{campo}` não tem 32 bytes em hex"))
        };
        let codigo = match texto_de("codigo")? {
            None => None,
            Some(texto) => Some(
                Codigo::ler(&texto).map_err(|erro| format!("`codigo` não é um código: {erro}"))?,
            ),
        };
        Ok(Self {
            codigo,
            apelido: texto_de("apelido")?.ok_or("falta `apelido`")?,
            chave_publica: trinta_e_dois("chave_publica")?,
            // Com um código, a impressão é a da chave que a sala provar.
            impressao: if codigo.is_some() {
                [0; 32]
            } else {
                trinta_e_dois("impressao")?
            },
            impressao_dtls: trinta_e_dois("impressao_dtls")?,
            convite: texto_de("convite")?,
            aceito: texto_de("aceito")?,
        })
    }
}

/// 32 bytes de 64 dígitos hex, em maiúsculas ou minúsculas.
pub(crate) fn bytes_do_hex(hex: &str) -> Option<[u8; 32]> {
    if hex.len() != 64 || !hex.is_ascii() {
        return None;
    }
    let mut bytes = [0_u8; 32];
    for (byte, par) in bytes.iter_mut().zip(hex.as_bytes().chunks(2)) {
        *byte = u8::from_str_radix(std::str::from_utf8(par).ok()?, 16).ok()?;
    }
    Some(bytes)
}

/// 32 bytes em 64 dígitos hex minúsculos.
#[must_use]
pub(crate) fn hex_de(bytes: &[u8; 32]) -> String {
    use std::fmt::Write as _;
    bytes
        .iter()
        .fold(String::with_capacity(64), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");
            hex
        })
}

/// Em que ponto do aperto a ligação está.
#[derive(Debug)]
enum Etapa {
    /// Uma ligação pelo código: o `Hello` está guardado, e nada sai antes de a
    /// apresentação da sala conferir ([`Ligacao::apresentada`]).
    Apresentacao(Box<Pedido>),
    /// O `Hello` saiu; a primeira resposta é o desafio.
    Desafio,
    /// O desafio chegou; a página está assinando.
    Assinando,
    /// A prova saiu; vem a sessão, o anúncio de MODs ou uma recusa.
    Resposta,
    /// As plataformas dos MODs chegaram (protocolo 12); só o anúncio pode vir
    /// agora.
    Anuncio,
    /// Aguarda uma única decisão da campainha, sem renovar o prazo.
    Tocando,
    /// A sessão está aberta.
    Dentro(Box<Sessao>),
    /// Acabou, por recusa ou por erro: nada mais se lê.
    Fim,
}

/// O que a página tem de fazer depois de um pedaço de bytes.
#[derive(Debug, Clone, PartialEq)]
pub enum Passo {
    /// A campainha pessoal aguarda atendimento; prazo com folga limitada.
    Tocando {
        /// Prazo anunciado pela sala (máximo 45 segundos).
        prazo_s: u16,
    },
    /// Assinar estes bytes com a chave da identidade, e devolver a assinatura
    /// por [`Ligacao::assinado`].
    Assinar(Vec<u8>),
    /// A sessão abriu: o retrato já se lê.
    Entrou,
    /// A sessão voltou depois de uma queda, por cima da sala velha
    /// ([`Ligacao::retomar`]).
    Voltou,
    /// Uma mensagem dobrada: ela em JSON, e os eventos que a casca ouve.
    Chegou {
        /// A mensagem, no JSON do `ServerMessage`.
        mensagem: Value,
        /// Os eventos, no JSON do `seele_ffi::Event`.
        eventos: Vec<Value>,
    },
    /// Uma mensagem de um vocabulário mais novo: pulada, como no desktop.
    Desconhecida {
        /// O ordinal que veio.
        ordinal: u32,
    },
    /// A entrada não aconteceu: o motivo no JSON do `ConnectionError`. Depois
    /// dele, a página escreve o que estiver em [`Ligacao::para_o_fio`], fecha
    /// o envio e espera um pouco antes de largar a conexão (a recusa que não
    /// chega não é uma recusa: `seele_core::client::concluir`).
    Recusada(Value),
    /// O fluxo de controle se perdeu (um quadro torto ou grande demais): a
    /// sessão acabou. O motivo, para o registro.
    Perdida(String),
    /// O servidor recusou o peso de uma linha que esta ponta pediu: o primeiro
    /// pedido na fila, que a página rejeita com o `PedidoRecusado` do desktop.
    /// O aviso não é dobrado, como no `receber` da FFI.
    PesoRecusado {
        /// O canal do pedido recusado.
        canal: u32,
        /// O motivo, no JSON do `CausaDaRecusa`.
        causa: Value,
    },
    /// A busca do buraco do histórico parou, ou pediu uma página de novo: o
    /// que o `seguir` do desktop diz no `seele.log`, para o console da página
    /// (`alerta` quando um pedaço ficou de fora).
    Buraco(Value),
    /// O servidor pediu a esta pessoa que rodasse uma máquina de jogo, e o
    /// navegador recusou sozinho (`SoNoApp`): para o console da página, como
    /// o `seele.log` do desktop diz a recusa sem tela. A casca não recebe o
    /// pedido.
    MaquinaRecusada {
        /// `autor/nome` do MOD.
        mod_id: String,
        /// O servidor de jogo.
        servidor: String,
        /// `so-no-app`, ou o porquê de a recusa não ter saído
        /// (`servidor-antigo`, `nao-coube`).
        motivo: &'static str,
    },
}

impl Passo {
    /// O passo no JSON que a página lê: `{"assinar": [bytes]}`, `"entrou"`,
    /// `{"chegou": mensagem, "eventos": […]}`, `{"desconhecida": N}`,
    /// `{"recusada": ConnectionError}` ou `{"perdida": texto}`.
    #[must_use]
    pub fn em_json(&self) -> Value {
        match self {
            Self::Tocando { prazo_s } => json!({ "tocando": { "prazo_s": prazo_s } }),
            Self::Assinar(bytes) => json!({ "assinar": bytes }),
            Self::Entrou => json!("entrou"),
            Self::Voltou => json!("voltou"),
            Self::Chegou { mensagem, eventos } => json!({ "chegou": mensagem, "eventos": eventos }),
            Self::Desconhecida { ordinal } => json!({ "desconhecida": ordinal }),
            Self::Recusada(motivo) => json!({ "recusada": motivo }),
            Self::Perdida(motivo) => json!({ "perdida": motivo }),
            Self::PesoRecusado { canal, causa } => {
                json!({ "peso_recusado": { "channel": canal, "causa": causa } })
            }
            Self::Buraco(aviso) => json!({ "buraco": aviso }),
            Self::MaquinaRecusada {
                mod_id,
                servidor,
                motivo,
            } => json!({ "maquina_recusada": {
                "mod_id": mod_id,
                "servidor": servidor,
                "motivo": motivo,
            } }),
        }
    }
}

/// O aperto de mão e a sessão de uma conexão do navegador.
#[derive(Debug)]
pub struct Ligacao {
    /// O código de quem se chama, numa ligação pelo código.
    codigo: Option<Codigo>,
    etapa: Etapa,
    apelido: String,
    impressao: [u8; 32],
    /// A impressão DTLS desta página na conexão de agora: a volta traz a da
    /// conexão nova ([`Ligacao::retomar`]).
    impressao_dtls: [u8; 32],
    aceito: Option<String>,
    /// O número que toda escrita leva: a mínima até a primeira resposta, e o
    /// carimbo dela depois.
    carimbo: u8,
    entrada: Desenquadrador,
    saida: Vec<u8>,
    medida: Medida,
    /// A sessão de uma conexão que caiu, guardada para a volta.
    guardada: Option<Box<Sessao>>,
    /// O relógio da página na última volta ([`Ligacao::vez`]): a busca do
    /// buraco e a repetição medem os prazos por ele.
    relogio: std::time::Duration,
    /// A volta em curso: a sessão velha e as escolhas que se repetem.
    voltando: Option<(Box<Sessao>, crate::sessao::Escolhas)>,
    /// O `Disconnecting { FellBehind }` desta CONEXÃO já foi dobrado (pelo
    /// quadro, ou pelo código do fechamento): o outro não conta duas vezes.
    /// Volta a `false` a cada conexão nova ([`Ligacao::retomar`]).
    ficou_para_tras: bool,
    /// O que o servidor 12 disse sobre onde cada MOD roda, antes do anúncio.
    /// Fica `None` com um servidor 11, que não manda o quadro.
    plataformas: Option<Vec<PlataformasDoMod>>,
    /// O anúncio desta conexão já passou: as plataformas que chegassem agora
    /// não valem para ele, e são violação de protocolo.
    anuncio_visto: bool,
}

/// O sinal desta ponta: o `Signal` do `seele-proto`, alimentado a cada volta
/// como o `medir_a_volta` da FFI o alimenta.
#[derive(Debug, Default)]
struct Medida {
    sinal: seele_proto::signal::Signal,
    rtt_micros: u64,
    jitter_ms: f32,
}

impl Ligacao {
    /// Abre a ligação: o `Hello` fica esperando em [`Ligacao::para_o_fio`].
    ///
    /// # Errors
    ///
    /// O apelido que o fio não leva sai no JSON do
    /// `ConnectionError::ApelidoGrandeDemais`, **antes de discar**, como no
    /// desktop (lote C55 da F5). Um `Hello` que não passa na validação sai
    /// como `Unreachable`, que é o que o desktop diria de um `Hello` que não
    /// saiu.
    pub fn abrir(pedido: Pedido) -> Result<Self, Value> {
        if pedido.apelido.len() > MAX_NICKNAME_LEN {
            return Err(json!({ "ApelidoGrandeDemais": { "limite_bytes": MAX_NICKNAME_LEN } }));
        }
        let mut ligacao = Self {
            etapa: Etapa::Desafio,
            codigo: pedido.codigo,
            apelido: pedido.apelido.clone(),
            impressao: pedido.impressao,
            impressao_dtls: pedido.impressao_dtls,
            aceito: pedido.aceito.clone(),
            carimbo: VERSAO_MINIMA,
            entrada: Desenquadrador::default(),
            saida: Vec::new(),
            medida: Medida::default(),
            guardada: None,
            voltando: None,
            relogio: std::time::Duration::ZERO,
            ficou_para_tras: false,
            plataformas: None,
            anuncio_visto: false,
        };
        ligacao.comecar(pedido)?;
        Ok(ligacao)
    }

    /// O primeiro passo do aperto: o `Hello`, ou, numa ligação pelo código, a
    /// espera pela apresentação da sala, com o `Hello` guardado.
    fn comecar(&mut self, pedido: Pedido) -> Result<(), Value> {
        if pedido.codigo.is_some() {
            self.etapa = Etapa::Apresentacao(Box::new(pedido));
            return Ok(());
        }
        self.etapa = Etapa::Desafio;
        self.dizer_ola(pedido)
    }

    /// **Confere quem atendeu uma ligação pelo código, antes do `Hello`** (ADR
    /// 0068; no desktop, `seele_core::confere_codigo::ConfereCodigo`).
    ///
    /// `apresentacao` é a mensagem `0x03` da sala (a chave Ed25519 e a
    /// assinatura dela), e `impressao_dtls` é a impressão com que **o
    /// navegador conferiu o DTLS desta conexão**: a que o ponto de encontro
    /// disse, e que a página escreveu como o `a=fingerprint`. Confere, nesta
    /// ordem:
    ///
    /// 1. a assinatura da chave sobre essa impressão
    ///    (`seele_proto::assinatura::apresentacao_da_sala`), com
    ///    `verify_strict`: prova que quem tem a chave é quem está do outro lado
    ///    deste DTLS, e que a pista do ponto era verdadeira;
    /// 2. o código contra a chave;
    /// 3. o `pino`, a chave inteira de uma ligação completa anterior, quando há
    ///    uma: 256 bits, e não os 75 do código.
    ///
    /// Com tudo certo, o `Hello` vai para a fila ([`Ligacao::para_o_fio`]), a
    /// prova passa a amarrar a impressão da chave da sala, e a chave volta para
    /// a página a fixar depois de uma ligação completa.
    ///
    /// # Errors
    ///
    /// O JSON do `ConnectionError` do desktop: `CodigoNaoBate` (com `veio:
    /// null` quando nem era a chave de uma pessoa provada) ou
    /// `SePassouPorCodigo`. **Depois de uma recusa a ligação acabou**: o
    /// `Hello` foi largado, e nada sai. Fora de uma ligação pelo código,
    /// `"Unreachable"`.
    pub fn apresentada(
        &mut self,
        apresentacao: &[u8],
        impressao_dtls: &[u8; 32],
        pino: Option<&[u8; 32]>,
    ) -> Result<[u8; 32], Value> {
        // Só uma ligação pelo código, e antes do `Hello`, tem o que conferir.
        // Em qualquer outro ponto a ligação fica como estava.
        let pedido = match std::mem::replace(&mut self.etapa, Etapa::Fim) {
            Etapa::Apresentacao(pedido) => pedido,
            outra => {
                self.etapa = outra;
                return Err(json!("Unreachable"));
            }
        };
        let Some(esperado) = pedido.codigo else {
            return Err(json!("Unreachable"));
        };
        // A conta é a do desktop, a mesma função (`seele_sessao::confere_codigo`);
        // aqui só o Ed25519 que ela pede e o JSON da recusa. O pino da página é
        // a chave inteira, e a conta compara impressões da chave: a mesma
        // comparação.
        let pino = pino.map(|pino| seele_proto::transport::key_fingerprint(pino));
        let chave = seele_sessao::confere_codigo::confere_apresentacao(
            esperado,
            pino.as_deref(),
            apresentacao,
            impressao_dtls,
            assinatura_confere,
        )
        .map_err(|falha| match falha {
            FalhaDoCodigo::NaoEhChaveDePessoa { esperado } => json!({ "CodigoNaoBate": {
                "esperado": esperado.to_string(),
                "veio": null,
            } }),
            FalhaDoCodigo::CodigoNaoBate { esperado, veio } => json!({ "CodigoNaoBate": {
                "esperado": esperado.to_string(),
                "veio": veio.to_string(),
            } }),
            FalhaDoCodigo::SePassouPor { codigo } => {
                json!({ "SePassouPorCodigo": { "codigo": codigo.to_string() } })
            }
        })?;
        // A impressão que a prova amarra é a da chave da sala, como no desktop
        // (`conferir_quem_atendeu`): a sala confere pela dela, e não pelo DTLS
        // efêmero.
        self.impressao = seele_proto::transport::certificate_digest(&chave);
        self.etapa = Etapa::Desafio;
        self.dizer_ola(*pedido)?;
        Ok(chave)
    }

    fn dizer_ola(&mut self, pedido: Pedido) -> Result<(), Value> {
        self.escrever(&ClientMessage::Hello {
            faixa: FAIXA,
            apis_de_mod: seele_proto::mods::APIS_ACEITAS.to_vec(),
            client: quem_sou_eu(),
            nickname: pedido.apelido,
            public_key: pedido.chave_publica.to_vec(),
            join_secret: pedido.convite,
            material_e2ee: None,
        })
        .map_err(|_| json!("Unreachable"))
    }

    /// **O enlace caiu, e a página vai tentar voltar**: a sessão fica guardada
    /// (a conversa, as pendentes, os volumes, a busca), e o que estava saindo
    /// fica sem resposta. Os eventos dizem à casca o que mudou. Sem sessão
    /// aberta, nada.
    pub fn largar_para_voltar(&mut self) -> Vec<Value> {
        let mut eventos = Vec::new();
        if let Etapa::Dentro(mut sessao) = std::mem::replace(&mut self.etapa, Etapa::Fim) {
            sessao.caiu(&mut eventos);
            self.guardada = Some(sessao);
        } else if let Some(sessao) = self.guardada.as_mut() {
            sessao.caiu(&mut eventos);
        }
        eventos
    }

    /// **A volta**: um aperto de mão novo com a sessão guardada, por uma
    /// conexão nova. O `Hello` fica esperando em [`Ligacao::para_o_fio`], e a
    /// `Session` que vier é readotada por cima da sala velha
    /// ([`Passo::Voltou`]).
    ///
    /// # Errors
    ///
    /// Sem sessão guardada (`"NotConnected"`), ou o `Hello` que não sai.
    pub fn retomar(
        &mut self,
        pedido: Pedido,
        escolhas: crate::sessao::Escolhas,
    ) -> Result<(), Value> {
        let sessao = match std::mem::replace(&mut self.etapa, Etapa::Fim) {
            Etapa::Dentro(sessao) => sessao,
            _ => self.guardada.take().ok_or_else(|| json!("NotConnected"))?,
        };
        self.codigo = pedido.codigo;
        self.apelido.clone_from(&pedido.apelido);
        self.impressao = pedido.impressao;
        self.impressao_dtls = pedido.impressao_dtls;
        self.aceito.clone_from(&pedido.aceito);
        self.carimbo = VERSAO_MINIMA;
        self.entrada = Desenquadrador::default();
        self.saida.clear();
        // Uma conexão nova: o código da velha não contamina esta.
        self.ficou_para_tras = false;
        self.voltando = Some((sessao, escolhas));
        // A volta de uma ligação pelo código confere de novo quem atendeu: a
        // conexão é outra, e a apresentação de uma não vale na outra.
        self.comecar(pedido)
    }

    /// Os bytes que esperam para ir ao fluxo de controle, já enquadrados. Sai
    /// tudo de uma vez, e a fila fica vazia.
    pub fn para_o_fio(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.saida)
    }

    /// A sessão, depois do [`Passo::Entrou`], e também a guardada durante a
    /// volta: o retrato segue legível na bateria, como no desktop.
    #[must_use]
    pub fn sessao(&self) -> Option<&Sessao> {
        match &self.etapa {
            Etapa::Dentro(sessao) => Some(sessao),
            _ => self
                .guardada
                .as_deref()
                .or_else(|| self.voltando.as_ref().map(|(sessao, _)| &**sessao)),
        }
    }

    /// A sessão, para os comandos que mexem nas escolhas desta ponta.
    pub fn sessao_mut(&mut self) -> Option<&mut Sessao> {
        match &mut self.etapa {
            Etapa::Dentro(sessao) => Some(sessao),
            _ => None,
        }
    }

    /// A sessão guardada pela queda, na bateria ou no aperto da volta: a que
    /// os comandos atendem sem fio, como o motor do desktop sem cliente.
    pub(crate) fn sessao_na_bateria(&mut self) -> Option<&mut Sessao> {
        if let Some(sessao) = self.guardada.as_deref_mut() {
            return Some(sessao);
        }
        self.voltando.as_mut().map(|(sessao, _)| &mut **sessao)
    }

    /// Uma volta da medida: o tempo de ida e volta que o transporte estimou, o
    /// jitter de chegada da voz e a pior perda que ela contou. Diz se o que a
    /// casca mostra mudou (o `TelemetryChanged`), pela regra do
    /// `medir_a_volta` da FFI: o sinal, o tempo de ida e volta por mais de um
    /// milissegundo, ou o jitter.
    pub fn medir(&mut self, rtt_micros: u64, jitter_ms: f32, perda: f32) -> bool {
        #[allow(
            clippy::cast_precision_loss,
            reason = "um tempo de ida e volta em microssegundos cabe folgado no f32"
        )]
        let rtt_ms = rtt_micros as f32 / 1000.0;
        let antes = self.medida.sinal.value();
        let sinal = self.medida.sinal.update(seele_proto::signal::SyncInputs {
            rtt_ms,
            jitter_ms,
            loss_fraction: perda,
        });
        let rtt_antes = std::mem::replace(&mut self.medida.rtt_micros, rtt_micros);
        let jitter_antes = std::mem::replace(&mut self.medida.jitter_ms, jitter_ms);
        sinal != antes
            || rtt_antes.abs_diff(rtt_micros) > 1_000
            || (jitter_antes - jitter_ms).abs() >= 0.1
    }

    /// A telemetria que esta ponta mede, com a perda que o servidor contou:
    /// os campos do `Telemetry` do `Snapshot` que não são do áudio.
    ///
    /// `perda_contada` é `None` quando o servidor não mediu (linha 2: a
    /// `Telemetry` leva `Option`), e vai à página como `null` — nunca como 0.
    #[must_use]
    pub fn telemetria(&self, perda_contada: Option<f32>) -> Value {
        #[allow(
            clippy::cast_precision_loss,
            reason = "um tempo de ida e volta em microssegundos cabe folgado no f32"
        )]
        let rtt_ms = self.medida.rtt_micros as f32 / 1000.0;
        let sinal = self.medida.sinal.value();
        json!({
            "rtt_ms": rtt_ms,
            "jitter_ms": self.medida.jitter_ms,
            "loss_fraction": perda_contada,
            "signal": sinal,
            "sync_band": seele_sessao::retrato::SignalBand::from(
                seele_proto::signal::SignalBand::of(sinal)
            ),
        })
    }

    /// O carimbo desta sessão.
    #[must_use]
    pub const fn carimbo(&self) -> u8 {
        self.carimbo
    }

    /// Uma mensagem do cliente, para o fio, com o carimbo da sessão.
    ///
    /// # Errors
    ///
    /// A mensagem que não passa na validação do `seele-proto`, ou que não cabe
    /// num quadro.
    pub fn escrever(&mut self, mensagem: &ClientMessage) -> Result<(), ControlError> {
        let quadro = encode_em(self.carimbo, mensagem)?;
        self.saida.extend(enquadrar(&quadro)?);
        Ok(())
    }

    /// A assinatura da página sobre os bytes do [`Passo::Assinar`].
    ///
    /// Fora da hora (sem desafio pendente), não faz nada: a página não manda
    /// prova que ninguém pediu.
    pub fn assinado(&mut self, assinatura: &[u8]) -> Vec<Passo> {
        if !matches!(self.etapa, Etapa::Assinando) {
            return Vec::new();
        }
        let resposta = ClientMessage::Response {
            proof: assinatura.to_vec(),
        };
        if self.escrever(&resposta).is_err() {
            return self.recusar(json!("Unreachable"));
        }
        self.etapa = Etapa::Resposta;
        // Uma conexão nova (ou a volta): nada do que a anterior disse vale.
        self.plataformas = None;
        self.anuncio_visto = false;
        Vec::new()
    }

    /// Bytes do fluxo de controle, como chegaram: em qualquer pedaço.
    pub fn chegou(&mut self, bytes: &[u8]) -> Vec<Passo> {
        self.entrada.empurrar(bytes);
        let mut passos = Vec::new();
        loop {
            if matches!(self.etapa, Etapa::Fim) {
                return passos;
            }
            match self.entrada.proximo() {
                Ok(Some(quadro)) => passos.extend(self.um_quadro(&quadro)),
                Ok(None) => return passos,
                Err(erro) => {
                    passos.extend(self.perder(&erro));
                    return passos;
                }
            }
        }
    }

    /// **O fluxo de controle acabou, com o código do fechamento** (o `0x02
    /// codigo` do `ctl`, a auditoria Astra item 4). Com
    /// [`seele_proto::transport::CODIGO_FICOU_PARA_TRAS`] e sem o quadro nesta
    /// conexão, dobra no `Room` o mesmo `Disconnecting { FellBehind }` que o
    /// quadro dobraria — a queda com nome, que não acaba a sessão — e só então
    /// a queda de sempre ([`Ligacao::fluxo_acabou`]). Qualquer outro código
    /// (o 0, os cortes do enlace, as recusas do core, um desconhecido) é a
    /// queda de sempre: nunca se infere `FellBehind` de outro corte.
    pub fn fluxo_acabou_com(&mut self, codigo: u32) -> Vec<Passo> {
        let mut passos = Vec::new();
        if codigo == seele_proto::transport::CODIGO_FICOU_PARA_TRAS && !self.ficou_para_tras {
            if let Etapa::Dentro(sessao) = &mut self.etapa {
                let despedida = ServerMessage::Disconnecting {
                    reason: seele_proto::control::DisconnectReason::FellBehind,
                };
                let eventos = sessao.dobrar_com_eventos(&despedida);
                self.ficou_para_tras = true;
                if let Ok(mensagem) = serde_json::to_value(&despedida) {
                    passos.push(Passo::Chegou { mensagem, eventos });
                }
            }
        }
        passos.extend(self.fluxo_acabou());
        passos
    }

    /// O fluxo de controle acabou sem recusa nenhuma: no aperto, é o
    /// `Unreachable` do desktop («no Challenge came back»); dentro, a sessão
    /// caiu.
    pub fn fluxo_acabou(&mut self) -> Vec<Passo> {
        match self.etapa {
            Etapa::Fim => Vec::new(),
            Etapa::Dentro(_) => {
                if let Etapa::Dentro(sessao) = std::mem::replace(&mut self.etapa, Etapa::Fim) {
                    self.guardada = Some(sessao);
                }
                vec![Passo::Perdida("o fluxo de controle acabou".into())]
            }
            Etapa::Apresentacao(_)
            | Etapa::Desafio
            | Etapa::Assinando
            | Etapa::Resposta
            | Etapa::Anuncio
            | Etapa::Tocando => self.recusar(json!("Unreachable")),
        }
    }

    /// **A vez do relógio da página** (a cada volta da medida): a página do
    /// buraco que esperava, a cerca que não voltou, e as pendentes que a
    /// repetição solta agora, escritas para [`Ligacao::para_o_fio`]. Devolve os
    /// eventos da casca e os avisos do buraco. Fora de uma sessão, só guarda o
    /// relógio, que a volta lê ao readotar.
    pub fn vez(&mut self, agora: std::time::Duration, agora_s: i64) -> (Vec<Value>, Vec<Passo>) {
        self.relogio = agora;
        let Etapa::Dentro(sessao) = &mut self.etapa else {
            return (Vec::new(), Vec::new());
        };
        let mut eventos = Vec::new();
        let (saem, aviso) = sessao.vez(agora, agora_s, &mut eventos);
        for mensagem in &saem {
            // O que não cabe no fio não sai, como o motor do desktop.
            let _ = self.escrever(mensagem);
        }
        (eventos, aviso.map(Passo::Buraco).into_iter().collect())
    }

    fn um_quadro(&mut self, quadro: &[u8]) -> Vec<Passo> {
        match std::mem::replace(&mut self.etapa, Etapa::Fim) {
            // Quem atendeu falou antes de ser conferido: a página nem disse
            // `Hello`, e não há o que responder a isto.
            Etapa::Apresentacao(_) => self.recusar(classificar_protocolo()),
            Etapa::Desafio => self.desafio(quadro),
            Etapa::Assinando => {
                // O servidor não fala antes da prova: o desktop nem leria.
                self.recusar(classificar_protocolo())
            }
            Etapa::Tocando => match decode::<ServerMessage>(quadro) {
                Ok(
                    resposta
                    @ (ServerMessage::Session { .. } | ServerMessage::Disconnecting { .. }),
                ) => self.resposta(resposta),
                _ => self.recusar(classificar_protocolo()),
            },
            Etapa::Resposta => match decode::<ServerMessage>(quadro) {
                Ok(resposta) => self.resposta(resposta),
                Err(_) => self.recusar(json!("Unreachable")),
            },
            // Depois das plataformas só o anúncio é legítimo: a sessão sem ele, ou
            // uma segunda lista, é violação — o desktop faz o mesmo.
            Etapa::Anuncio => match decode::<ServerMessage>(quadro) {
                Ok(anuncio @ ServerMessage::ModsExigidos { .. }) => self.resposta(anuncio),
                Ok(_) => self.recusar(classificar_protocolo()),
                Err(_) => self.recusar(json!("Unreachable")),
            },
            Etapa::Dentro(mut sessao) => {
                let mut buraco = None;
                let passo = match decode_da_lista::<ServerMessage>(quadro) {
                    Ok(Lido::Mensagem(ServerMessage::PedidoDeMaquina {
                        mod_id, servidor, ..
                    })) => {
                        let passo = self.recusar_maquina(mod_id, servidor);
                        self.etapa = Etapa::Dentro(sessao);
                        return vec![passo];
                    }
                    Ok(Lido::Mensagem(mensagem)) => {
                        if matches!(
                            mensagem,
                            ServerMessage::Disconnecting {
                                reason: seele_proto::control::DisconnectReason::FellBehind
                            }
                        ) {
                            self.ficou_para_tras = true;
                        }
                        if let Some(recusa) = peso_recusado(&mut sessao, &mensagem) {
                            self.etapa = Etapa::Dentro(sessao);
                            return vec![recusa];
                        }
                        let eventos = sessao.dobrar_com_eventos(&mensagem);
                        // A busca do buraco ouve a mesma mensagem: a página
                        // que ela fecha pede a seguinte.
                        let (saem, aviso) = sessao.buraco_ouviu(&mensagem, self.relogio);
                        for pedido in &saem {
                            let _ = self.escrever(pedido);
                        }
                        if let Some(aviso) = aviso {
                            buraco = Some(Passo::Buraco(aviso));
                        }
                        serde_json::to_value(&mensagem)
                            .map(|mensagem| Passo::Chegou { mensagem, eventos })
                            .map_err(|erro| erro.to_string())
                    }
                    Ok(Lido::Desconhecida { ordinal }) => Ok(Passo::Desconhecida { ordinal }),
                    Err(erro) => Err(format!("{erro:?}")),
                };
                match passo {
                    Ok(passo) => {
                        self.etapa = Etapa::Dentro(sessao);
                        let mut passos = vec![passo];
                        passos.extend(buraco);
                        passos
                    }
                    Err(motivo) => {
                        self.guardada = Some(sessao);
                        vec![Passo::Perdida(motivo)]
                    }
                }
            }
            Etapa::Fim => Vec::new(),
        }
    }

    /// Um pedido de máquina de jogo, que o navegador não roda (Desvio 5).
    ///
    /// Recusado na hora com `SoNoApp`, e não ignorado: a metade de servidor do
    /// MOD fica sabendo (`MaquinaRecusou`) e pode pedir a outra pessoa, em vez
    /// de esperar um aceite que nunca vem. O carimbo é conferido antes, como o
    /// desktop faz com todo verbo do 12: um servidor que manda o pedido fala o
    /// 12, mas a conferência não custa e o fluxo desalinhado custaria a sessão.
    fn recusar_maquina(&mut self, mod_id: String, servidor: String) -> Passo {
        let recusa = ClientMessage::RecusaDeMaquina {
            mod_id: mod_id.clone(),
            servidor: servidor.clone(),
            motivo: seele_proto::maquina::MotivoDaRecusaDeMaquina::SoNoApp,
        };
        let motivo = if seele_proto::vocabulario::desde_do_cliente(&recusa) > self.carimbo {
            "servidor-antigo"
        } else if self.escrever(&recusa).is_err() {
            "nao-coube"
        } else {
            seele_proto::maquina::nome_da_recusa(
                &seele_proto::maquina::MotivoDaRecusaDeMaquina::SoNoApp,
            )
        };
        Passo::MaquinaRecusada {
            mod_id,
            servidor,
            motivo,
        }
    }

    /// A primeira resposta: o carimbo antes do `decode`, e o desafio.
    fn desafio(&mut self, quadro: &[u8]) -> Vec<Passo> {
        let Some(&numero) = quadro.first() else {
            return self.recusar(json!("Unreachable"));
        };
        match confere_o_carimbo(numero) {
            Ok(carimbo) => self.carimbo = carimbo,
            Err(_) => return self.recusar(outra_linha(numero)),
        }
        match decode::<ServerMessage>(quadro) {
            Ok(ServerMessage::Challenge { nonce }) => {
                // O nonce tem exatamente 32 bytes, ou o cliente não assina.
                let Ok(nonce) = <[u8; NONCE_LEN]>::try_from(nonce.as_slice()) else {
                    return self.recusar(classificar_protocolo());
                };
                self.etapa = Etapa::Assinando;
                // A prova D5 (contrato da 0.17): presa à impressão do servidor
                // e à do certificado DTLS desta conexão, que o servidor confere
                // com o que viu. Quem repassa o desafio por outra conexão não
                // tem o certificado desta.
                vec![Passo::Assinar(seele_proto::assinatura::prova_de_cliente_2(
                    &self.impressao,
                    &self.impressao_dtls,
                    &nonce,
                ))]
            }
            Ok(ServerMessage::Disconnecting { reason }) => self.recusar(recusada(reason.into())),
            Ok(_) => self.recusar(classificar_protocolo()),
            Err(_) => self.recusar(json!("Unreachable")),
        }
    }

    /// Depois da prova: o anúncio de MODs, a sessão, ou a recusa.
    fn resposta(&mut self, resposta: ServerMessage) -> Vec<Passo> {
        match resposta {
            ServerMessage::Tocando { prazo_s }
                if self.codigo.is_some() && (1..=45).contains(&prazo_s) =>
            {
                self.etapa = Etapa::Tocando;
                vec![Passo::Tocando { prazo_s }]
            }
            ServerMessage::PlataformasDosMods { mods } if !self.anuncio_visto => {
                self.plataformas = Some(mods);
                self.etapa = Etapa::Anuncio;
                Vec::new()
            }
            ServerMessage::ModsExigidos { mods, conjunto } => {
                self.anuncio_visto = true;
                if self.aceito.as_deref() == Some(conjunto.as_str()) {
                    if self
                        .escrever(&ClientMessage::AceitarMods {
                            conjunto: conjunto.clone(),
                        })
                        .is_err()
                    {
                        return self.recusar(json!("Unreachable"));
                    }
                    // Aceito uma vez: um segundo anúncio na mesma ligação não
                    // se aceita sozinho.
                    self.aceito = None;
                    self.etapa = Etapa::Resposta;
                    Vec::new()
                } else {
                    // **Recusa explícita, e não sumir**: quem hospeda distingue
                    // «leu e não quis» de «a conexão caiu».
                    let _ = self.escrever(&ClientMessage::RecusarMods);
                    self.recusar(mods_nao_aceitos(
                        &mods,
                        &conjunto,
                        self.plataformas.as_deref(),
                    ))
                }
            }
            ServerMessage::Session {
                id,
                person,
                ssrc,
                server,
                voice_rooms,
                channels,
                permissions,
                ..
            } => {
                let info = SessionInfo {
                    id,
                    person,
                    ssrc,
                    server,
                    voice_rooms,
                    channels,
                    permissions,
                };
                if let Some((mut sessao, escolhas)) = self.voltando.take() {
                    let restabelecer = sessao.readotar(&info, escolhas, self.relogio);
                    self.etapa = Etapa::Dentro(sessao);
                    for mensagem in &restabelecer {
                        // O que não cabe no fio não sai, como o motor do desktop.
                        let _ = self.escrever(mensagem);
                    }
                    return vec![Passo::Voltou];
                }
                self.etapa = Etapa::Dentro(Box::new(Sessao::adotar(&info, &self.apelido)));
                vec![Passo::Entrou]
            }
            ServerMessage::Disconnecting { reason } => self.recusar(recusada(reason.into())),
            _ => self.recusar(classificar_protocolo()),
        }
    }

    fn recusar(&mut self, motivo: Value) -> Vec<Passo> {
        self.etapa = Etapa::Fim;
        // Uma volta recusada devolve a sessão à guarda: a página decide se tenta
        // de novo ou encerra.
        if let Some((sessao, _)) = self.voltando.take() {
            self.guardada = Some(sessao);
        }
        vec![Passo::Recusada(motivo)]
    }

    fn perder(&mut self, erro: &ControlError) -> Vec<Passo> {
        match std::mem::replace(&mut self.etapa, Etapa::Fim) {
            Etapa::Dentro(sessao) => {
                self.guardada = Some(sessao);
                vec![Passo::Perdida(format!("{erro:?}"))]
            }
            outra => {
                self.etapa = outra;
                self.recusar(json!("Unreachable"))
            }
        }
    }
}

/// **O `receber` da FFI, antes de dobrar**: o peso que chegou responde todos
/// os pedidos daquele canal, e a recusa de um pedido de peso, com pedido na
/// fila, responde o primeiro e não é dobrada (o aviso não aparece, porque quem
/// pediu já ouve a recusa).
fn peso_recusado(sessao: &mut Sessao, mensagem: &ServerMessage) -> Option<Passo> {
    use seele_proto::control::{nome_do_pedido, AlertReason};
    match mensagem {
        ServerMessage::ChannelWeighed { channel, .. } => {
            sessao.pesos_pendentes.retain(|pedido| pedido != channel);
            None
        }
        ServerMessage::Alert {
            reason: AlertReason::PedidoRecusado { pedido, causa },
            ..
        } if nome_do_pedido(*pedido) == Some("WeighChannel") => {
            let canal = sessao.pesos_pendentes.pop_front()?;
            Some(Passo::PesoRecusado {
                canal: canal.0,
                causa: serde_json::to_value(seele_sessao::retrato::CausaDaRecusa::from(*causa))
                    .unwrap_or(Value::Null),
            })
        }
        _ => None,
    }
}

/// `Refused { reason }`, no JSON do `ConnectionError`.
fn recusada(motivo: EndReason) -> Value {
    json!({ "Refused": { "reason": motivo } })
}

/// A violação de protocolo do desktop: `Refused { reason: Incompatible }`.
fn classificar_protocolo() -> Value {
    recusada(EndReason::Incompatible)
}

/// `OutraLinha`, com a versão do servidor quando ela é de uma linha anterior
/// (o Servidor 1, a 0.16, ou antes: `Linha::e_anterior`) e o aviso de que é
/// mais nova: as regras do `classify_connect_failure`.
fn outra_linha(numero: u8) -> Value {
    let linha = linha_de(numero);
    let servidor = if linha.is_some_and(Linha::e_anterior) {
        linha_do_protocolo(numero)
    } else {
        None
    };
    json!({ "OutraLinha": {
        "numero": numero,
        "servidor": servidor,
        "mais_nova": matches!(linha, Some(Linha::Posterior { .. })),
    } })
}

/// `ModsNaoAceitos`, com os MODs no JSON do `ModExigido` (o anúncio sem a
/// `api`, e com `plataformas` quando o servidor 12 as disse para aquele hash).
fn mods_nao_aceitos(
    mods: &[ModAnunciado],
    conjunto: &str,
    plataformas: Option<&[PlataformasDoMod]>,
) -> Value {
    let mods: Vec<Value> = mods
        .iter()
        .map(|anunciado| {
            let mut item = json!({
                "id": anunciado.id,
                "version": anunciado.version,
                "hash": anunciado.hash,
                "repo": anunciado.repo,
                "reach": anunciado.reach,
                "no_servidor": anunciado.no_servidor,
                "tema": anunciado.tema,
            });
            // Ausente, e não vazio, quando o servidor não disse (um 11): é o
            // mesmo contrato do `ModExigido` do desktop.
            if let Some(dita) =
                plataformas.and_then(|lista| lista.iter().find(|dita| dita.hash == anunciado.hash))
            {
                let nomes: Vec<&str> = dita
                    .plataformas
                    .iter()
                    .map(|p| match p {
                        Plataforma::App => "app",
                        Plataforma::Navegador => "navegador",
                    })
                    .collect();
                if let Some(campos) = item.as_object_mut() {
                    campos.insert("plataformas".into(), json!(nomes));
                }
            }
            item
        })
        .collect();
    json!({ "ModsNaoAceitos": { "mods": mods, "conjunto": conjunto } })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

    use super::*;
    use seele_proto::control::{decode as decodificar, DisconnectReason, Permission};
    use seele_proto::ids::{PersonId, SessionId, Ssrc};
    use seele_proto::version::PROTOCOL_VERSION;

    fn pedido() -> Pedido {
        Pedido {
            codigo: None,
            apelido: "marcela".into(),
            chave_publica: [5; 32],
            impressao: [7; 32],
            impressao_dtls: [8; 32],
            convite: Some("segredo".into()),
            aceito: None,
        }
    }

    /// Os quadros que a ligação escreveu, decodificados.
    fn escritos(ligacao: &mut Ligacao) -> Vec<(u8, ClientMessage)> {
        let mut leitor = Desenquadrador::default();
        leitor.empurrar(&ligacao.para_o_fio());
        let mut quadros = Vec::new();
        while let Some(quadro) = leitor.proximo().unwrap() {
            quadros.push((quadro[0], decodificar::<ClientMessage>(&quadro).unwrap()));
        }
        quadros
    }

    fn do_servidor(mensagem: &ServerMessage) -> Vec<u8> {
        enquadrar(&encode_em(PROTOCOL_VERSION, mensagem).unwrap()).unwrap()
    }

    fn sessao() -> ServerMessage {
        ServerMessage::Session {
            id: SessionId(41),
            person: PersonId(7),
            ssrc: Ssrc(700),
            server: "Casa".into(),
            voice_rooms: Vec::new(),
            channels: Vec::new(),
            roles: Vec::new(),
            permissions: vec![Permission::Speak],
        }
    }

    /// A semente de quem é chamado pelo código.
    const DONA: [u8; 32] = [42; 32];
    /// A impressão do DTLS efêmero da sala, como o ponto a disse à página.
    const DTLS_DA_SALA: [u8; 32] = [0x5A; 32];

    fn chave_de(semente: [u8; 32]) -> ed25519_dalek::SigningKey {
        ed25519_dalek::SigningKey::from_bytes(&semente)
    }

    fn codigo_de(semente: [u8; 32]) -> Codigo {
        Codigo::da_chave(&chave_de(semente).verifying_key().to_bytes())
    }

    /// A apresentação que a sala de `semente` manda para o DTLS `impressao`:
    /// os 96 bytes do `seele_server::tls::apresentacao_da_sala`.
    fn apresentacao_de(semente: [u8; 32], impressao: &[u8; 32]) -> Vec<u8> {
        use ed25519_dalek::Signer as _;
        let chave = chave_de(semente);
        let mut bytes = chave.verifying_key().to_bytes().to_vec();
        bytes.extend_from_slice(
            &chave
                .sign(&seele_proto::assinatura::apresentacao_da_sala(impressao))
                .to_bytes(),
        );
        bytes
    }

    /// O pedido de uma ligação pelo código de `DONA`.
    fn pedido_pelo_codigo() -> Pedido {
        Pedido {
            codigo: Some(codigo_de(DONA)),
            impressao: [0; 32],
            convite: None,
            ..pedido()
        }
    }

    fn aguardando_resposta(pessoal: bool) -> Ligacao {
        let mut ligacao = if pessoal {
            let mut ligacao = Ligacao::abrir(pedido_pelo_codigo()).unwrap();
            ligacao
                .apresentada(&apresentacao_de(DONA, &DTLS_DA_SALA), &DTLS_DA_SALA, None)
                .unwrap();
            ligacao
        } else {
            Ligacao::abrir(pedido()).unwrap()
        };
        ligacao.chegou(&do_servidor(&ServerMessage::Challenge {
            nonce: vec![3; 32],
        }));
        ligacao.assinado(&[9; 64]);
        ligacao
    }

    /// **Antes da apresentação, nada sai** (ADR 0068): a ligação pelo código
    /// nasce com a fila vazia, e só a apresentação que confere põe o `Hello`
    /// nela. A prova que vem depois amarra a impressão da chave da sala, como
    /// no desktop, e não o DTLS efêmero.
    #[test]
    fn pelo_codigo_o_hello_so_existe_depois_de_a_apresentacao_conferir() {
        let mut ligacao = Ligacao::abrir(pedido_pelo_codigo()).unwrap();
        assert!(
            ligacao.para_o_fio().is_empty(),
            "o `Hello` saiu antes de quem atendeu provar que é o dono do código"
        );
        let chave = ligacao
            .apresentada(&apresentacao_de(DONA, &DTLS_DA_SALA), &DTLS_DA_SALA, None)
            .expect("a sala certa não foi aceita");
        assert_eq!(chave, chave_de(DONA).verifying_key().to_bytes());
        let escritos = escritos(&mut ligacao);
        assert!(
            matches!(escritos.as_slice(), [(_, ClientMessage::Hello { .. })]),
            "depois da apresentação o `Hello` não saiu: {escritos:?}"
        );
        let passos = ligacao.chegou(&do_servidor(&ServerMessage::Challenge {
            nonce: vec![3; 32],
        }));
        assert_eq!(
            passos,
            vec![Passo::Assinar(seele_proto::assinatura::prova_de_cliente_2(
                &seele_proto::transport::certificate_digest(&chave),
                &pedido().impressao_dtls,
                &[3; 32],
            ))],
            "a prova não amarra a impressão da chave da sala"
        );
    }

    /// **A apresentação de outra chave derruba a entrada** (ADR 0068, o teste
    /// pedido): quem atendeu prova uma chave, e ela não é a do código discado.
    /// Nada do que a página diria sai, nem depois.
    #[test]
    fn a_apresentacao_de_outra_chave_derruba_a_entrada_antes_do_hello() {
        const OUTRA: [u8; 32] = [7; 32];
        let mut ligacao = Ligacao::abrir(pedido_pelo_codigo()).unwrap();
        let recusa = ligacao
            .apresentada(&apresentacao_de(OUTRA, &DTLS_DA_SALA), &DTLS_DA_SALA, None)
            .expect_err("a chave de outra pessoa foi aceita no lugar do dono do código");
        assert_eq!(
            recusa,
            json!({ "CodigoNaoBate": {
                "esperado": codigo_de(DONA).to_string(),
                "veio": codigo_de(OUTRA).to_string(),
            } })
        );
        assert!(
            ligacao.para_o_fio().is_empty(),
            "o `Hello` saiu para quem não é o dono do código"
        );
        // A entrada acabou: nem a apresentação certa a reabre, nem um quadro.
        assert_eq!(
            ligacao.apresentada(&apresentacao_de(DONA, &DTLS_DA_SALA), &DTLS_DA_SALA, None),
            Err(json!("Unreachable"))
        );
        assert!(ligacao
            .chegou(&do_servidor(&ServerMessage::Challenge {
                nonce: vec![3; 32]
            }))
            .is_empty());
        assert!(ligacao.para_o_fio().is_empty());
    }

    /// A chave certa, com a assinatura sobre **outro** DTLS: uma apresentação
    /// copiada de outra conexão, ou uma impressão trocada no caminho pelo ponto.
    /// E o que nem é a apresentação de uma sala (um servidor atendeu, ou o
    /// tamanho não é o do formato).
    #[test]
    fn a_apresentacao_que_nao_prova_este_dtls_nao_entra() {
        let de_outro_dtls = apresentacao_de(DONA, &[0x11; 32]);
        let certa = apresentacao_de(DONA, &DTLS_DA_SALA);
        let mut curta = certa.clone();
        curta.pop();
        let mut longa = certa.clone();
        longa.push(0);
        let mut assinatura_trocada = certa.clone();
        *assinatura_trocada.last_mut().unwrap() ^= 1;
        for (caso, apresentacao) in [
            ("a assinatura é sobre outro DTLS", de_outro_dtls),
            ("um servidor atendeu, sem apresentação", Vec::new()),
            ("95 bytes", curta),
            ("97 bytes", longa),
            ("a assinatura não confere", assinatura_trocada),
        ] {
            let mut ligacao = Ligacao::abrir(pedido_pelo_codigo()).unwrap();
            assert_eq!(
                ligacao.apresentada(&apresentacao, &DTLS_DA_SALA, None),
                Err(json!({ "CodigoNaoBate": {
                    "esperado": codigo_de(DONA).to_string(),
                    "veio": null,
                } })),
                "{caso}"
            );
            assert!(ligacao.para_o_fio().is_empty(), "{caso}: o `Hello` saiu");
        }
    }

    /// **O pino é a chave inteira** (ADR 0060, «Força»): depois de uma ligação
    /// completa, uma chave diferente com o mesmo código não entra. Não dá para
    /// fabricar aqui uma colisão de 75 bits, então o pino é o de outra chave: o
    /// que se prova é que ele é conferido, e contra a chave provada.
    #[test]
    fn o_pino_de_uma_ligacao_anterior_e_conferido_contra_a_chave_inteira() {
        let da_dona = chave_de(DONA).verifying_key().to_bytes();
        let mut ligacao = Ligacao::abrir(pedido_pelo_codigo()).unwrap();
        assert_eq!(
            ligacao.apresentada(
                &apresentacao_de(DONA, &DTLS_DA_SALA),
                &DTLS_DA_SALA,
                Some(&da_dona)
            ),
            Ok(da_dona),
            "a chave que é a do pino foi recusada"
        );
        let mut ligacao = Ligacao::abrir(pedido_pelo_codigo()).unwrap();
        assert_eq!(
            ligacao.apresentada(
                &apresentacao_de(DONA, &DTLS_DA_SALA),
                &DTLS_DA_SALA,
                Some(&[9; 32])
            ),
            Err(json!({ "SePassouPorCodigo": { "codigo": codigo_de(DONA).to_string() } })),
            "uma chave que não é a do pino entrou"
        );
        assert!(ligacao.para_o_fio().is_empty());
    }

    /// Quem atendeu fala antes de ser conferido, e a entrada acaba; e uma
    /// ligação que não é pelo código não tem apresentação a conferir, e segue
    /// como estava.
    #[test]
    fn a_apresentacao_so_vale_numa_ligacao_pelo_codigo_e_antes_do_hello() {
        let mut ligacao = Ligacao::abrir(pedido_pelo_codigo()).unwrap();
        assert!(matches!(
            ligacao
                .chegou(&do_servidor(&ServerMessage::Challenge {
                    nonce: vec![3; 32]
                }))
                .as_slice(),
            [Passo::Recusada(_)]
        ));
        assert!(ligacao.para_o_fio().is_empty());

        let mut comum = Ligacao::abrir(pedido()).unwrap();
        assert_eq!(
            comum.apresentada(&apresentacao_de(DONA, &DTLS_DA_SALA), &DTLS_DA_SALA, None),
            Err(json!("Unreachable"))
        );
        assert!(
            matches!(
                escritos(&mut comum).as_slice(),
                [(_, ClientMessage::Hello { .. })]
            ),
            "uma apresentação a mais derrubou a ligação com um servidor"
        );
    }

    /// O pedido no JSON da página: o código no lugar da impressão.
    #[test]
    fn o_pedido_pelo_codigo_dispensa_a_impressao_e_recusa_um_codigo_torto() {
        let base = |extra: &str| {
            format!(
                r#"{{"apelido":"ana","chave_publica":"{}","impressao_dtls":"{}"{extra}}}"#,
                "05".repeat(32),
                "08".repeat(32),
            )
        };
        let codigo = codigo_de(DONA);
        let lido = Pedido::de_json(&base(&format!(r#","codigo":"{codigo}""#))).unwrap();
        assert_eq!(lido.codigo, Some(codigo));
        assert!(
            Pedido::de_json(&base("")).is_err(),
            "sem código, a impressão continua obrigatória"
        );
        assert!(Pedido::de_json(&base(r#","codigo":"AAAA-AAAA-AAAA-AAAA""#)).is_err());
        assert!(Pedido::de_json(&base(r#","codigo":7"#)).is_err());
    }

    #[test]
    fn campainha_pessoal_atende_recusa_e_cancela() {
        for desfecho in 0..3 {
            let mut ligacao = aguardando_resposta(true);
            assert_eq!(
                ligacao.chegou(&do_servidor(&ServerMessage::Tocando { prazo_s: 45 })),
                vec![Passo::Tocando { prazo_s: 45 }]
            );
            let passos = match desfecho {
                0 => ligacao.chegou(&do_servidor(&sessao())),
                1 => ligacao.chegou(&do_servidor(&ServerMessage::Disconnecting {
                    reason: DisconnectReason::AdmissionPending,
                })),
                _ => ligacao.fluxo_acabou(),
            };
            if desfecho == 0 {
                assert_eq!(passos, vec![Passo::Entrou]);
            } else {
                assert!(matches!(passos.as_slice(), [Passo::Recusada(_)]));
            }
        }
    }

    #[test]
    fn campainha_nao_admite_servidor_prazo_falso_ou_ciclo() {
        for (pessoal, prazo_s) in [(false, 45), (true, 0), (true, 46), (true, u16::MAX)] {
            let mut ligacao = aguardando_resposta(pessoal);
            assert!(matches!(
                ligacao
                    .chegou(&do_servidor(&ServerMessage::Tocando { prazo_s }))
                    .as_slice(),
                [Passo::Recusada(_)]
            ));
        }
        for mensagem in [
            ServerMessage::Tocando { prazo_s: 45 },
            ServerMessage::ModsExigidos {
                mods: vec![],
                conjunto: seele_proto::mods::hex(&seele_proto::mods::identidade_do_conjunto(
                    &mut [],
                )),
            },
            ServerMessage::Challenge { nonce: vec![3; 32] },
        ] {
            let mut ligacao = aguardando_resposta(true);
            ligacao.chegou(&do_servidor(&ServerMessage::Tocando { prazo_s: 45 }));
            assert!(matches!(
                ligacao.chegou(&do_servidor(&mensagem)).as_slice(),
                [Passo::Recusada(_)]
            ));
            assert!(ligacao.chegou(&do_servidor(&sessao())).is_empty());
        }
    }

    /// Uma ligação dentro da sessão.
    fn dentro() -> Ligacao {
        let mut ligacao = Ligacao::abrir(pedido()).unwrap();
        let _ = ligacao.chegou(&do_servidor(&ServerMessage::Challenge {
            nonce: vec![3; 32],
        }));
        let _ = ligacao.assinado(&[9; 64]);
        assert_eq!(ligacao.chegou(&do_servidor(&sessao())), vec![Passo::Entrou]);
        let _ = ligacao.para_o_fio();
        ligacao
    }

    fn despedidas_em(passos: &[Passo]) -> usize {
        passos
            .iter()
            .filter(|passo| {
                matches!(passo, Passo::Chegou { mensagem, .. }
                    if mensagem == &serde_json::to_value(ServerMessage::Disconnecting {
                        reason: DisconnectReason::FellBehind,
                    }).unwrap())
            })
            .count()
    }

    fn algum_fim(passos: &[Passo]) -> bool {
        passos.iter().any(|passo| {
            matches!(passo, Passo::Chegou { eventos, .. }
                if eventos.iter().any(|evento| evento.get("Ended").is_some()))
        })
    }

    #[test]
    fn o_codigo_de_quem_ficou_para_tras_e_a_mesma_despedida_do_quadro_uma_vez_por_conexao() {
        use seele_proto::transport::CODIGO_FICOU_PARA_TRAS;
        // 1. O código, sem o quadro: a despedida `FellBehind` dobrada, sem fim,
        // e depois a queda de sempre (a sessão fica guardada para a volta).
        let mut ligacao = dentro();
        let passos = ligacao.fluxo_acabou_com(CODIGO_FICOU_PARA_TRAS);
        assert_eq!(despedidas_em(&passos), 1, "{passos:?}");
        assert!(
            !algum_fim(&passos),
            "ficar para trás não acaba a sessão: {passos:?}"
        );
        assert!(
            matches!(passos.last(), Some(Passo::Perdida(_))),
            "{passos:?}"
        );
        assert!(
            ligacao.sessao().is_some(),
            "a sessão não ficou guardada para a volta"
        );

        // 2. O quadro e depois o código: uma despedida só.
        let mut ligacao = dentro();
        let pelo_quadro = ligacao.chegou(&do_servidor(&ServerMessage::Disconnecting {
            reason: DisconnectReason::FellBehind,
        }));
        assert_eq!(despedidas_em(&pelo_quadro), 1);
        let passos = ligacao.fluxo_acabou_com(CODIGO_FICOU_PARA_TRAS);
        assert_eq!(
            despedidas_em(&passos),
            0,
            "o código contou de novo a despedida do quadro: {passos:?}"
        );
        assert!(
            matches!(passos.as_slice(), [Passo::Perdida(_)]),
            "{passos:?}"
        );

        // 3. Nenhum outro código vira `FellBehind`: o fecho comum, os cortes do
        // enlace, as recusas do core e um desconhecido.
        for codigo in [
            0,
            1,
            2,
            3,
            0x5345_0010,
            0x5345_0020,
            0x5345_0031,
            0xDEAD_BEEF,
        ] {
            let mut ligacao = dentro();
            let passos = ligacao.fluxo_acabou_com(codigo);
            assert!(
                matches!(passos.as_slice(), [Passo::Perdida(_)]),
                "{codigo:#x}: {passos:?}"
            );
        }

        // 4. Uma conexão nova é contada de novo, e a velha não a contamina.
        let mut ligacao = dentro();
        let _ = ligacao.fluxo_acabou_com(CODIGO_FICOU_PARA_TRAS);
        ligacao
            .retomar(pedido(), crate::sessao::Escolhas::default())
            .unwrap();
        let _ = ligacao.chegou(&do_servidor(&ServerMessage::Challenge {
            nonce: vec![3; 32],
        }));
        let _ = ligacao.assinado(&[9; 64]);
        assert_eq!(ligacao.chegou(&do_servidor(&sessao())), vec![Passo::Voltou]);
        let passos = ligacao.fluxo_acabou_com(CODIGO_FICOU_PARA_TRAS);
        assert_eq!(
            despedidas_em(&passos),
            1,
            "a conexão nova herdou a despedida da velha: {passos:?}"
        );

        // 5. No aperto (antes da sessão), o código não inventa despedida.
        let mut ligacao = Ligacao::abrir(pedido()).unwrap();
        let passos = ligacao.fluxo_acabou_com(CODIGO_FICOU_PARA_TRAS);
        assert_eq!(despedidas_em(&passos), 0, "{passos:?}");
    }

    #[test]
    fn o_hello_sai_com_a_minima_e_a_prova_e_a_do_proto() {
        let mut ligacao = Ligacao::abrir(pedido()).unwrap();
        let hello = escritos(&mut ligacao);
        assert_eq!(hello.len(), 1);
        assert_eq!(hello[0].0, VERSAO_MINIMA);
        let ClientMessage::Hello {
            nickname,
            public_key,
            join_secret,
            ..
        } = &hello[0].1
        else {
            panic!("não saiu um Hello: {:?}", hello[0].1);
        };
        assert_eq!(nickname, "marcela");
        assert_eq!(public_key, &vec![5; 32]);
        assert_eq!(join_secret.as_deref(), Some("segredo"));

        // O desafio chega em dois pedaços, e a ligação espera o quadro inteiro.
        let desafio = do_servidor(&ServerMessage::Challenge { nonce: vec![3; 32] });
        let (comeco, resto) = desafio.split_at(3);
        assert!(ligacao.chegou(comeco).is_empty());
        let passos = ligacao.chegou(resto);
        assert_eq!(
            passos,
            vec![Passo::Assinar(seele_proto::assinatura::prova_de_cliente_2(
                &[7; 32], &[8; 32], &[3; 32]
            ))]
        );
        assert!(ligacao.assinado(&[9; 64]).is_empty());
        let prova = escritos(&mut ligacao);
        assert_eq!(
            prova,
            vec![(
                PROTOCOL_VERSION,
                ClientMessage::Response { proof: vec![9; 64] }
            )]
        );

        assert_eq!(ligacao.chegou(&do_servidor(&sessao())), vec![Passo::Entrou]);
        assert_eq!(ligacao.sessao().unwrap().retrato().nickname, "marcela");
    }

    #[test]
    fn o_pedido_da_pagina_e_lido_em_hex_e_o_torto_e_dito() {
        let lido = Pedido::de_json(&format!(
            r#"{{"apelido":"ana","chave_publica":"{}","impressao":"{}","impressao_dtls":"{}","convite":null}}"#,
            "0A".repeat(32),
            "ff".repeat(32),
            "01".repeat(32)
        ))
        .unwrap();
        assert_eq!(lido.chave_publica, [10; 32]);
        assert_eq!(lido.impressao, [255; 32]);
        assert_eq!(lido.impressao_dtls, [1; 32]);
        assert_eq!(lido.convite, None);
        assert_eq!(lido.aceito, None);
        for torto in [
            r#"{"apelido":"ana"}"#.to_owned(),
            format!(
                r#"{{"apelido":"ana","chave_publica":"{}","impressao":"{}"}}"#,
                "0".repeat(63),
                "f".repeat(64)
            ),
            format!(
                r#"{{"apelido":"ana","chave_publica":"{}","impressao":"{}"}}"#,
                "zz".repeat(32),
                "f".repeat(64)
            ),
            format!(
                r#"{{"apelido":1,"chave_publica":"{}","impressao":"{}"}}"#,
                "0".repeat(64),
                "f".repeat(64)
            ),
            "[]".to_owned(),
        ] {
            assert!(Pedido::de_json(&torto).is_err(), "{torto}");
        }
    }

    #[test]
    fn o_carimbo_de_outra_linha_e_conferido_antes_do_decode() {
        let mut ligacao = Ligacao::abrir(pedido()).unwrap();
        let passos = ligacao.chegou(&enquadrar(&[7, 0, 0]).unwrap());
        let [Passo::Recusada(motivo)] = passos.as_slice() else {
            panic!("não recusou: {passos:?}");
        };
        assert_eq!(motivo["OutraLinha"]["numero"], 7);
    }

    #[test]
    fn a_recusa_do_servidor_leva_o_motivo() {
        let mut ligacao = Ligacao::abrir(pedido()).unwrap();
        let passos = ligacao.chegou(&do_servidor(&ServerMessage::Disconnecting {
            reason: DisconnectReason::NicknameTaken,
        }));
        assert_eq!(
            passos,
            vec![Passo::Recusada(
                json!({ "Refused": { "reason": "NicknameTaken" } })
            )]
        );
    }

    #[test]
    fn o_apelido_grande_demais_nem_disca() {
        let mut pedido = pedido();
        pedido.apelido = "x".repeat(MAX_NICKNAME_LEN + 1);
        assert_eq!(
            Ligacao::abrir(pedido).unwrap_err(),
            json!({ "ApelidoGrandeDemais": { "limite_bytes": MAX_NICKNAME_LEN } })
        );
    }

    #[test]
    fn mods_aceitos_seguem_e_os_outros_sao_recusados_com_nome() {
        let c1 = seele_proto::mods::hex(&seele_proto::mods::identidade_do_conjunto(&mut []));
        let c0 = "0".repeat(64);
        let anuncio = ServerMessage::ModsExigidos {
            mods: Vec::new(),
            conjunto: c1.clone(),
        };
        for (aceito, aceita) in [(Some(c1.clone()), true), (Some(c0), false), (None, false)] {
            let mut pedido = pedido();
            pedido.aceito = aceito;
            let mut ligacao = Ligacao::abrir(pedido).unwrap();
            let _ = escritos(&mut ligacao);
            let _ = ligacao.chegou(&do_servidor(&ServerMessage::Challenge {
                nonce: vec![3; 32],
            }));
            let _ = ligacao.assinado(&[9; 64]);
            let _ = escritos(&mut ligacao);
            let passos = ligacao.chegou(&do_servidor(&anuncio));
            let saiu = escritos(&mut ligacao);
            if aceita {
                assert!(passos.is_empty(), "{passos:?}");
                assert_eq!(
                    saiu,
                    vec![(
                        PROTOCOL_VERSION,
                        ClientMessage::AceitarMods {
                            conjunto: c1.clone()
                        }
                    )]
                );
                assert_eq!(ligacao.chegou(&do_servidor(&sessao())), vec![Passo::Entrou]);
            } else {
                assert_eq!(saiu, vec![(PROTOCOL_VERSION, ClientMessage::RecusarMods)]);
                assert_eq!(
                    passos,
                    vec![Passo::Recusada(
                        json!({ "ModsNaoAceitos": { "mods": [], "conjunto": c1 } })
                    )]
                );
            }
        }
    }

    /// Uma ligação que mandou a prova e espera o que vem depois dela.
    fn depois_da_prova(aceito: Option<String>) -> Ligacao {
        let mut pedido = pedido();
        pedido.aceito = aceito;
        let mut ligacao = Ligacao::abrir(pedido).unwrap();
        let _ = escritos(&mut ligacao);
        let _ = ligacao.chegou(&do_servidor(&ServerMessage::Challenge {
            nonce: vec![3; 32],
        }));
        let _ = ligacao.assinado(&[9; 64]);
        let _ = escritos(&mut ligacao);
        ligacao
    }

    fn um_anunciado(hash_de: u8) -> ModAnunciado {
        ModAnunciado {
            id: format!("fulano/mod-{hash_de:02x}"),
            version: "1.0.0".into(),
            hash: format!("{hash_de:02x}").repeat(32),
            repo: "https://github.com/seele/exemplo".into(),
            reach: Vec::new(),
            no_servidor: false,
            api: 8,
            tema: false,
        }
    }

    fn plataformas_de(hash_de: u8, lista: Vec<seele_proto::mods::Plataforma>) -> ServerMessage {
        ServerMessage::PlataformasDosMods {
            mods: vec![seele_proto::mods::PlataformasDoMod {
                hash: format!("{hash_de:02x}").repeat(32),
                plataformas: lista,
            }],
        }
    }

    fn anuncio_de(mods: Vec<ModAnunciado>) -> (ServerMessage, String) {
        let mut ordenados = mods.clone();
        let conjunto =
            seele_proto::mods::hex(&seele_proto::mods::identidade_do_conjunto(&mut ordenados));
        (
            ServerMessage::ModsExigidos {
                mods,
                conjunto: conjunto.clone(),
            },
            conjunto,
        )
    }

    /// **As plataformas chegam antes do anúncio e saem no JSON da recusa**, pelo
    /// hash, como o desktop as junta no `ModExigido`; um servidor 11 (sem o
    /// quadro) não tem o campo.
    #[test]
    fn as_plataformas_ditas_antes_do_anuncio_saem_no_json_da_recusa() {
        use seele_proto::mods::Plataforma;
        let (anuncio, _) = anuncio_de(vec![um_anunciado(0xa1), um_anunciado(0xb2)]);

        let mut ligacao = depois_da_prova(None);
        assert!(ligacao
            .chegou(&do_servidor(&plataformas_de(0xa1, vec![Plataforma::App])))
            .is_empty());
        let passos = ligacao.chegou(&do_servidor(&anuncio));
        let [Passo::Recusada(recusa)] = passos.as_slice() else {
            panic!("o anúncio não virou a recusa: {passos:?}");
        };
        let mods = &recusa["ModsNaoAceitos"]["mods"];
        let de = |hash_de: u8| {
            mods.as_array()
                .unwrap()
                .iter()
                .find(|m| m["hash"] == format!("{hash_de:02x}").repeat(32))
                .unwrap()
                .clone()
        };
        assert_eq!(de(0xa1)["plataformas"], json!(["app"]));
        assert!(
            de(0xb2).get("plataformas").is_none(),
            "um MOD que o servidor não marcou ganhou uma marca: {}",
            de(0xb2)
        );

        // Sem o quadro (servidor 11): nenhum MOD leva o campo.
        let mut ligacao = depois_da_prova(None);
        let passos = ligacao.chegou(&do_servidor(&anuncio));
        let [Passo::Recusada(recusa)] = passos.as_slice() else {
            panic!("{passos:?}");
        };
        assert!(recusa["ModsNaoAceitos"]["mods"]
            .as_array()
            .unwrap()
            .iter()
            .all(|m| m.get("plataformas").is_none()));
    }

    /// **Duas vezes, ou depois do anúncio, é violação de protocolo.**
    #[test]
    fn as_plataformas_repetidas_ou_tardias_sao_violacao_de_protocolo() {
        use seele_proto::mods::Plataforma;
        let dita = plataformas_de(0xa1, vec![Plataforma::App]);
        let (anuncio, conjunto) = anuncio_de(vec![um_anunciado(0xa1)]);
        let violacao = |passos: &[Passo]| matches!(passos, [Passo::Recusada(m)] if *m == classificar_protocolo());

        let mut ligacao = depois_da_prova(None);
        ligacao.chegou(&do_servidor(&dita));
        assert!(violacao(&ligacao.chegou(&do_servidor(&dita))));

        // Depois do anúncio aceito: no lugar da sessão.
        let mut ligacao = depois_da_prova(Some(conjunto));
        assert!(ligacao.chegou(&do_servidor(&anuncio)).is_empty());
        assert!(violacao(&ligacao.chegou(&do_servidor(&dita))));

        // E um quadro que não é o anúncio, depois delas.
        let mut ligacao = depois_da_prova(None);
        ligacao.chegou(&do_servidor(&dita));
        assert!(violacao(&ligacao.chegou(&do_servidor(&sessao()))));
    }

    /// **O navegador não é máquina de jogo** (Desvio 5): baixar e executar o
    /// servidor de um jogo só o app faz. O pedido é recusado aqui com
    /// `SoNoApp`, a página só o põe no console, e nada chega à casca — que
    /// nem teria onde mostrá-lo.
    #[test]
    fn o_navegador_recusa_ser_maquina() {
        use seele_proto::maquina::{MotivoDaRecusaDeMaquina, OfertaDeMaquina};
        let mut ligacao = dentro();
        let pedido = ServerMessage::PedidoDeMaquina {
            mod_id: "seele/jogo".into(),
            hash: "ab".repeat(32),
            servidor: "mundo".into(),
            pedido_por: PersonId(3),
            oferta: Box::new(OfertaDeMaquina {
                titulo: "Minecraft".into(),
                receita: "minecraft-java".into(),
                versao_da_receita: "1.0.0".into(),
                versao_do_jogo: "1.21.4".into(),
                tuneis: vec![],
                artefatos: vec![],
                pack: None,
                origens: vec![],
                dominios_do_jogo: vec![],
                rodar: None,
                disco_maximo: 0,
                termos: vec![],
                instalar: None,
                por_sistema: vec![],
            }),
            papel: seele_proto::maquina::PapelDaMaquina::Reserva,
        };

        let passos = ligacao.chegou(&do_servidor(&pedido));
        assert!(
            !passos
                .iter()
                .any(|passo| matches!(passo, Passo::Chegou { .. })),
            "o pedido de máquina chegou à casca do navegador: {passos:?}"
        );
        assert_eq!(
            passos.iter().map(Passo::em_json).collect::<Vec<_>>(),
            vec![json!({ "maquina_recusada": {
                "mod_id": "seele/jogo",
                "servidor": "mundo",
                "motivo": "so-no-app",
            } })],
            "a recusa não foi dita à página, que é quem a põe no console"
        );
        let escritos = escritos(&mut ligacao);
        assert_eq!(
            escritos.iter().map(|(_, m)| m.clone()).collect::<Vec<_>>(),
            vec![ClientMessage::RecusaDeMaquina {
                mod_id: "seele/jogo".into(),
                servidor: "mundo".into(),
                motivo: MotivoDaRecusaDeMaquina::SoNoApp,
            }]
        );
    }
}
