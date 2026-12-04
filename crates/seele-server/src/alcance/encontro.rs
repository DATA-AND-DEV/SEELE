//! Degrau 4 do ADR 0022: furo de NAT com ponto de encontro, **pelo ENC/3**
//! (ADR 0063, a linha 2; o fio do ENC/3 em `seele_proto::encontro` e em
//! `docs/ponto-de-encontro.md`).
//!
//! É o degrau que faz "manda o link e funciona" virar verdade numa casa com
//! CGNAT ou com o UPnP desligado — onde os degraus 2 e 3 não têm o que fazer e a
//! escada parava no 1.
//!
//! # O que acontece, na ordem
//!
//! 1. Pelo socket **do servidor** — o mesmo em que o WebRTC atende, a 8383 —,
//!    o anfitrião registra as duas marcas dele no quarto: `MORA3` num servidor
//!    guardado, `MORO3` assinado na sala pessoal. O ponto responde `DESAFIO`
//!    com um cookie, o registro sai de novo com ele, e o `MOROU` diz o
//!    endereço público deste socket: é ele que entra no convite como mais um
//!    candidato.
//! 2. Quem liga manda `CHAMA` ao ponto (o nativo por UDP, o navegador pelo
//!    `POST /sinal/1`), com a credencial ICE e até dois candidatos próprios.
//! 3. O ponto repassa um `CHAMADO` a este socket. O anfitrião **fura** (Binding
//!    Indications do socket 8383 para os candidatos, `Ponta::furar`) e responde
//!    `ATENDE` com o endereço público. O ponto devolve `AQUI` a quem ligou, e o
//!    ICE de quem liga entra pelo NAT recém-aberto.
//!
//! # Um socket só
//!
//! Até a 0.16 havia dois: o do servidor, que o quinn possuía e não emprestava
//! (daí o «espelho», um descritor só de escrita), e uma escuta de avisos
//! própria, que lia as respostas. O enlace da 0.17 é sans-IO e é dono do
//! socket: o que não é STUN nem DTLS chega por `Ponta::mensagens_enc` (RFC
//! 7983), e as duas marcas saem do mesmo socket, como o fio do ENC/3 prevê.
//!
//! # O que o anfitrião limita (R2 da revisão da 0.17)
//!
//! Os candidatos do `CHAMADO` vêm de quem liga e ninguém os autentica: um
//! terceiro os escolhe, e o anfitrião manda Indications a eles. Por isso:
//!
//! - só os que `encontro::serve_de_candidato` aceita, aqui **e** no enlace;
//! - no máximo [`CHAMADOS_POR_MINUTO`] chamados atendidos por minuto;
//! - e o teto do próprio enlace: até 3 candidatos, 5 Indications de 20 B cada,
//!   30 furos por minuto (`seele_enlace::{CANDIDATOS_POR_FURO,
//!   INDICACOES_POR_CANDIDATO, FUROS_POR_MINUTO}`).
//!
//! Só o ENC/3 sai daqui: nada do ENC/1 nem do ENC/2. Um ponto da 0.16 não
//! acha um servidor da 0.17, e essa é a quebra decidida (D6).
//!
//! # O que isto não faz, e não vai fazer
//!
//! **NAT simétrico dos dois lados não fura.** O srflx de quem liga é medido
//! contra o ponto, e com mapeamento dependente do destino ele não serve. A frase
//! do degrau 4 diz "deve funcionar" e não "funciona". **Nada disto foi medido
//! num NAT real**: os testes são em laço local.
//!
//! **Nada do que é dito passa por aqui.** O ponto de encontro apresenta e sai; o
//! DTLS e o TOFU do ADR 0003 continuam ponta a ponta, e a impressão digital
//! continua sendo conferida contra a do servidor. O que ele aprende é metadado —
//! que endereço falou com que endereço, e quando —, e isso está escrito em
//! `docs/alcance-pela-internet.md` em vez de ficar implícito.

use std::collections::VecDeque;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use seele_proto::encontro::{self, Marca, Marcas, Resposta3};
use seele_proto::uri::Bilhete;

use crate::transporte::Ponta;
use crate::CaixaDoEnc;

/// O pedido de aceite e a decisão, para quem embute a sala e responde.
pub use seele_proto::encontro::aceite::{Decisao, PedidoDeAceite};
/// O ponto de encontro do projeto, os endereços de reserva dele e a variável
/// que o troca moram em `seele_proto::encontro`, com a leitura do ambiente
/// (`ponto_escolhido`) e a regra que diz se um texto aponta para a produção
/// (`aponta_para_a_producao`): quem liga também precisa deles, e o
/// `seele-core` não vê o `seele-server` (ADR 0002).
///
/// **Padrão só do caminho de produção** (a decisão (d) do lote G-servidor da
/// F5): quem pede o [`PONTO_PADRAO`] é [`Convocacao::com_o_ponto_padrao`].
/// Sem a variável, [`Convocacao::do_ambiente`] não convoca ponto nenhum, e é
/// com ele que os testes sobem.
pub use seele_proto::encontro::{PONTO_PADRAO, VARIAVEL};

pub(crate) use seele_proto::encontro::REDE_DO_PADRAO;

mod relay_de_quem_hospeda;
pub use relay_de_quem_hospeda::{
    RelayDoAnfitriao, JANELA_DA_TENTATIVA, PRAZO_DA_ALOCACAO_DO_ANFITRIAO, TENTATIVAS_PELO_RELAY,
    TENTATIVAS_PELO_RELAY_POR_MINUTO,
};

/// Este aparelho no registro da sala (conta SEELE, decisão M): o id de 8
/// bytes guardado com a identidade e quando ele ligou o «receber ligações».
/// Vai na linha `APARELHO` do `MORO3` ([`Convocacao::com_o_aparelho`]).
pub use seele_proto::encontro::aparelho::Aparelho;

/// Quanto tempo se espera pelo ponto de encontro antes de seguir a escada.
///
/// Um segundo: uma ida e volta a um servidor na internet custa entre 20 ms e
/// 200 ms numa rede doméstica, e isto roda entre apertar **HOSPEDAR AQUI** e a
/// sala abrir. Com o ponto fora do ar, todo anfitrião de rede difícil paga este
/// número inteiro, e paga exatamente no caminho que já vai terminar em más
/// notícias. O registro da 0.17 são duas idas e voltas (`DESAFIO`, depois
/// `MOROU`), e elas cabem.
pub const PRAZO: Duration = Duration::from_secs(1);

/// De quanto em quanto tempo o registro é repetido enquanto o prazo corre.
const REPETICAO: Duration = Duration::from_millis(300);

/// De quanto em quanto tempo o registro é reavivado.
///
/// Um mapeamento de NAT para UDP some sozinho depois de um tempo de silêncio, e
/// os roteadores mais apertados esquecem em 30 segundos. Quinze é metade disso
/// (o fio do ENC/3: «a cada 15 s»).
const REAVIVAR: Duration = Duration::from_secs(15);

/// Quantos `CHAMADO`s o anfitrião atende por minuto (R2).
///
/// Cada um custa até 3 × 5 Indications de 20 B a endereços que um terceiro
/// escolheu. Trinta por minuto é o mesmo teto de furos do enlace
/// (`seele_enlace::FUROS_POR_MINUTO`): uma entrada legítima é um `CHAMADO` por
/// tentativa, e uma casa com três sessões reconectando cabe com folga.
pub const CHAMADOS_POR_MINUTO: usize = 30;

/// A janela de [`CHAMADOS_POR_MINUTO`].
const JANELA_DOS_CHAMADOS: Duration = Duration::from_secs(60);

/// Quantos pedidos da ponte de um amigo a sala atende por minuto (desenho de
/// alcance, §3). Cada um custa abrir um envelope e conferir uma assinatura, e
/// a resposta é menor que o pedido; uma ligação pede duas vezes, com
/// repetições.
pub const PEDIDOS_DE_REPASSE_POR_MINUTO: usize = 60;

/// Quantas consultas de aceite a sala atende por minuto (desenho de alcance,
/// decisão 7): cada uma pergunta a uma pessoa.
pub const CONSULTAS_POR_MINUTO: usize = 6;

/// Quem atende, na sala, os pedidos da ponte de um amigo
/// (`seele_proto::repasse_de_amigo`): recebe a origem e o datagrama, e devolve
/// a resposta, ou `None` para calar. Quem embute (o app) sabe dos amigos, da
/// opção e do teto; aqui só se entrega.
pub type AtendeRepasse = Arc<dyn Fn(SocketAddr, &[u8]) -> Option<Vec<u8>> + Send + Sync>;

/// O que a sala responde a uma consulta de aceite: pergunta à pessoa («A
/// ligação vai passar pelo PC de Maria, amiga de Alexandre. Aceitar?») e
/// devolve a decisão. Sem resposta no prazo do ponto, quem liga ouve `CALADO`.
pub type DecideAceite = Arc<
    dyn Fn(
            encontro::aceite::PedidoDeAceite,
        )
            -> std::pin::Pin<Box<dyn std::future::Future<Output = encontro::aceite::Decisao> + Send>>
        + Send
        + Sync,
>;

/// **O que a sala pessoal atende além do `CHAMADO`** (desenho de alcance):
/// os pedidos da ponte de um amigo, direto no socket, e as consultas de
/// aceite que o ponto novo repassa. As duas opcionais: sem elas, a sala é a de
/// sempre, e o que chega para elas é largado.
#[derive(Clone, Default)]
pub struct AtencoesDaSala {
    /// Os pedidos da ponte de um amigo.
    pub repasse: Option<AtendeRepasse>,
    /// As consultas de aceite.
    pub aceite: Option<DecideAceite>,
}

impl std::fmt::Debug for AtencoesDaSala {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AtencoesDaSala")
            .field("repasse", &self.repasse.is_some())
            .field("aceite", &self.aceite.is_some())
            .finish()
    }
}

/// Por que o degrau 4 não deu.
///
/// Variantes, e não um texto, pelo mesmo motivo do degrau 3: o que a pessoa pode
/// fazer a respeito é diferente em cada uma.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FalhaNoEncontro {
    /// A configuração explícita ainda usa o domínio de encontro aposentado.
    DominioDescontinuado,
    /// Ninguém pediu um ponto de encontro — `$SEELE_ENCONTRO=nao`.
    ///
    /// Não é falha de rede e não vira frase de erro: é uma escolha de quem
    /// hospeda, e ela é respeitada em silêncio.
    Desligado,
    /// O nome do ponto de encontro não resolve.
    NaoResolve(String),
    /// O ponto de encontro não respondeu ao registro no prazo: fora do ar,
    /// firewall de saída, uma rede que não deixa UDP sair, ou um ponto anterior
    /// ao ENC/3 (que cala para a magia nova).
    SemResposta,
    /// O ponto respondeu e recusou o registro.
    Recusado(encontro::Motivo),
    /// O ponto não aceitou o cookie que ele mesmo acabou de dar: esta máquina
    /// parece sair para a internet por mais de um endereço.
    CookieRecusado,
    /// O socket do servidor não entrega os datagramas do ponto a este degrau:
    /// outro encontro ainda está de pé nele.
    SemCaixa,
    /// O ponto deu as ligações desta pessoa a outro aparelho dela, que ligou o
    /// «receber ligações» depois deste (decisão M).
    OutroAparelho,
}

impl std::fmt::Display for FalhaNoEncontro {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::DominioDescontinuado => write!(
                f,
                "{VARIAVEL} usa domínio descontinuado: atualize a configuração para {PONTO_PADRAO}"
            ),
            Self::Desligado => write!(
                f,
                "o ponto de encontro está desligado nesta máquina ({VARIAVEL})"
            ),
            // Duas frases, e a diferença não é zelo: elas apontam para pessoas
            // diferentes. Quando o nome é o **nosso** e ele não resolve, a
            // causa é que ninguém o publicou ainda, e não é desta máquina.
            // Quando é um que a pessoa escolheu, a suspeita é do lado dela.
            Self::NaoResolve(nome) if nome == PONTO_PADRAO => write!(
                f,
                "o serviço que abre caminho pela internet ainda não está no ar — \
                 não é problema desta máquina"
            ),
            Self::NaoResolve(nome) => write!(
                f,
                "não achei «{nome}»: confira o endereço, ou esta máquina está sem \
                 internet"
            ),
            Self::SemResposta => write!(
                f,
                "o serviço não respondeu — pode estar fora do ar, ou esta rede \
                 pode estar bloqueando a saída"
            ),
            Self::Recusado(encontro::Motivo::Relogio) => write!(
                f,
                "o serviço recusou o registro porque o relógio desta máquina e o dele \
                 diferem demais: confira se a data e a hora estão automáticas"
            ),
            Self::Recusado(encontro::Motivo::Cheio) => {
                write!(f, "o serviço está cheio agora e não guardou este servidor")
            }
            Self::Recusado(encontro::Motivo::Taxa) => write!(
                f,
                "o serviço está recusando os registros desta rede por excesso; ele tenta \
                 de novo sozinho"
            ),
            Self::Recusado(encontro::Motivo::Velho) => write!(
                f,
                "o serviço tem um registro mais novo deste mesmo servidor, vindo de outro \
                 endereço"
            ),
            Self::CookieRecusado => write!(
                f,
                "o serviço não aceitou a resposta desta máquina: ela parece sair para a \
                 internet por mais de um endereço"
            ),
            Self::SemCaixa => write!(
                f,
                "o servidor já tem um registro no serviço de pé, e não abriu outro"
            ),
            Self::OutroAparelho => write!(
                f,
                "as ligações desta pessoa estão chegando noutro aparelho dela"
            ),
        }
    }
}

impl std::error::Error for FalhaNoEncontro {}

/// O socket do servidor, como o degrau 4 o usa: a ponta do enlace, para
/// escrever o ENC/3 e furar, e a caixa dos datagramas do ENC/3 que chegam a ela.
#[derive(Clone)]
pub struct PeloServidor {
    /// A ponta do servidor (`Daemon::ponta`).
    pub ponta: Ponta,
    /// O que chega a ela e não é WebRTC (`Daemon::mensagens_enc`).
    pub enc: CaixaDoEnc,
}

impl std::fmt::Debug for PeloServidor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PeloServidor")
            .field("ponta", &self.ponta)
            .finish_non_exhaustive()
    }
}

/// O que o degrau 4 precisa saber para tentar.
///
/// Existe para o degrau ser **fácil de não usar**: um `None` em
/// [`super::Escada::subir`], e nenhum pacote sai desta máquina para ninguém.
#[derive(Debug)]
pub struct Convocacao {
    /// O socket em que o servidor atende. Tem de ser este e não outro: o NAT
    /// mapeia por porta interna, e o furo abre caminho para o socket de onde
    /// sai.
    pub pelo: PeloServidor,
    /// As marcas deste anfitrião no quarto, **prontas**: um servidor guardado
    /// as tira da impressão digital ([`Marcas::do_servidor`]); a sala, do
    /// código.
    pub marcas: Marcas,
    /// O endereço do ponto de encontro, como texto.
    pub ponto: String,
    /// A escuta do servidor: a porta e as famílias das dicas de rede local que
    /// vão no `ATENDE` (e no `MORO3` da sala).
    pub escuta: super::Escuta,
    /// Quem assina o registro: só a sala pessoal tem (`MORO3`). Um servidor
    /// guardado registra pelo `MORA3`, sem assinatura.
    pub assinante: Option<Assinante>,
    /// A impressão do certificado DTLS com que este anfitrião atende, que vai
    /// no `ATENDE`. Na sala, a do DTLS efêmero (ADR 0068), dada por
    /// [`Self::com_a_impressao_dtls`]. No servidor guardado, a do certificado
    /// longo, que é a do `fp=` ([`Self::para_servidor`], ADR 0069): é o que
    /// quem tem só o código do servidor não tem, e o ponto repassa a ele.
    pub impressao_dtls: Option<[u8; 32]>,
    /// O que a sala atende além do `CHAMADO` ([`AtencoesDaSala`]). Só a sala
    /// ([`Self::com_atencoes`]).
    pub atencoes: AtencoesDaSala,
    /// O relay de quem hospeda ([`Self::com_relay`]): a sala e o servidor.
    pub relay: Option<RelayDoAnfitriao>,
}

impl Convocacao {
    /// A convocação da sala pessoal: as marcas saem do código da chave, e o
    /// registro sai assinado por ela, com o cookie do ponto (`MORO3`).
    #[must_use]
    pub fn para_sala(
        pelo: PeloServidor,
        escuta: super::Escuta,
        chave: ed25519_dalek::SigningKey,
        ponto: impl Into<String>,
    ) -> Self {
        let assinante = Assinante::novo(chave);
        Self {
            pelo,
            marcas: assinante.marcas(),
            ponto: ponto.into(),
            escuta,
            assinante: Some(assinante),
            impressao_dtls: None,
            atencoes: AtencoesDaSala::default(),
            relay: None,
        }
    }

    /// **O relay de quem hospeda** (plano de alcance, onda 3, parte H): quem
    /// entra sem caminho direto e chama de novo pelo ponto recebe, no segundo
    /// `ATENDE` da mesma tentativa, o endereço numa alocação **deste**
    /// anfitrião ([`RelayDoAnfitriao`]). Vale para a sala e para o servidor
    /// guardado. Também se troca com o encontro de pé
    /// ([`Encontro::usar_o_relay`]).
    #[must_use]
    pub fn com_relay(mut self, relay: Option<RelayDoAnfitriao>) -> Self {
        self.relay = relay;
        self
    }

    /// **O que esta sala atende além do `CHAMADO`** (desenho de alcance): a
    /// ponte de um amigo e o aceite. Numa convocação que não é assinada (um
    /// servidor guardado) não muda nada: entrar num servidor pela ponte não
    /// pede aceite, e quem serve de ponte é a sala.
    #[must_use]
    pub fn com_atencoes(mut self, atencoes: AtencoesDaSala) -> Self {
        if self.assinada() {
            self.atencoes = atencoes;
        }
        self
    }

    /// **A impressão DTLS que esta sala diz ao atender um chamado** (ADR
    /// 0068). O DTLS da sala é efêmero, e o navegador só o fecha com a
    /// impressão escrita antes: ela vai no `ATENDE`, e o ponto a repassa a quem
    /// ligou pelo sinal. **Só muda a da sala**: numa convocação que não é
    /// assinada isto não muda nada, porque a impressão de um servidor guardado
    /// é a do certificado longo dele, que [`Self::para_servidor`] já tirou da
    /// impressão digital, e ninguém a troca por outra.
    #[must_use]
    pub fn com_a_impressao_dtls(mut self, impressao: Option<[u8; 32]>) -> Self {
        if self.assinada() {
            self.impressao_dtls = impressao;
        }
        self
    }

    /// **Este aparelho no registro da sala** (conta SEELE, decisão M): com a
    /// mesma pessoa em dois aparelhos «recebendo ligações», o ponto novo dá as
    /// ligações ao último que ligou o receber e manda `OUTRO` ao outro, que
    /// para de disputar ([`EstadoDoRegistro::OutroAparelho`]). Um ponto de
    /// antes ignora a linha. Só muda a sala; `None`, o registro de sempre.
    #[must_use]
    pub fn com_o_aparelho(mut self, aparelho: Option<Aparelho>) -> Self {
        if let Some(assinante) = self.assinante.take() {
            self.assinante = Some(assinante.com_o_aparelho(aparelho));
        }
        self
    }

    /// Se o registro sai assinado: a sala pessoal.
    ///
    /// A sala registra sempre, mesmo com IPv4 global, e o encontro dela não é
    /// largado na escada: ela só é achável pelo quarto. É a pergunta que a
    /// escada faz.
    #[must_use]
    pub fn assinada(&self) -> bool {
        self.assinante.is_some()
    }

    /// A convocação de um servidor guardado, com as marcas tiradas da
    /// impressão digital.
    ///
    /// **A impressão vai também no `ATENDE`** (ADR 0069): quem entra só com o
    /// código do servidor não tem o `fp=`, e o ponto lhe repassa a impressão
    /// que o servidor disse, para ele conferir contra o código. É a impressão
    /// digital em bytes, a mesma `a=fingerprint` do DTLS (ADR 0063); um texto
    /// que não é uma impressão de 64 caracteres hexadecimais (só os testes o
    /// passam) forma marcas e não diz impressão nenhuma.
    ///
    /// Devolve `None` quando a impressão digital não forma marca: sem marca não
    /// há o que registrar, e o degrau não é tentado.
    #[must_use]
    pub fn para_servidor(
        pelo: PeloServidor,
        impressao_digital: &str,
        escuta: super::Escuta,
        ponto: impl Into<String>,
    ) -> Option<Self> {
        Some(Self {
            pelo,
            marcas: Marcas::do_servidor(impressao_digital)?,
            ponto: ponto.into(),
            escuta,
            assinante: None,
            impressao_dtls: seele_proto::codigo_do_servidor::impressao_de_hex(impressao_digital),
            atencoes: AtencoesDaSala::default(),
            relay: None,
        })
    }

    /// O que o ambiente pediu, e **nada** sem ele.
    ///
    /// Lê `$SEELE_ENCONTRO`: um endereço troca o ponto de encontro, e `nao` ou
    /// vazio desligam o degrau. **Sem a variável, `None`**: é o padrão seguro
    /// (decisão (d) do lote G-servidor da F5), e esquecer o ambiente custa «sem
    /// degrau 4», e não um servidor de teste no quarto de produção.
    #[must_use]
    pub fn do_ambiente(
        pelo: PeloServidor,
        impressao_digital: &str,
        escuta: super::Escuta,
    ) -> Option<Self> {
        Self::do_ambiente_ou(pelo, impressao_digital, escuta, None)
    }

    /// O que o ambiente pediu, e o [`PONTO_PADRAO`] quando a variável não
    /// existe. **Só a produção chama isto**: o botão HOSPEDAR do app.
    #[must_use]
    pub fn com_o_ponto_padrao(
        pelo: PeloServidor,
        impressao_digital: &str,
        escuta: super::Escuta,
    ) -> Option<Self> {
        Self::do_ambiente_ou(pelo, impressao_digital, escuta, Some(PONTO_PADRAO))
    }

    fn do_ambiente_ou(
        pelo: PeloServidor,
        impressao_digital: &str,
        escuta: super::Escuta,
        sem_a_variavel: Option<&str>,
    ) -> Option<Self> {
        let escolhido =
            encontro::ponto_escolhido(std::env::var(VARIAVEL).ok().as_deref(), sem_a_variavel)?;
        let convocacao = Self::para_servidor(pelo, impressao_digital, escuta, escolhido);
        if convocacao.is_none() {
            tracing::warn!(
                "a impressão digital deste servidor não forma marca; o degrau 4 fica de fora"
            );
        }
        convocacao
    }
}

/// Quem assina o registro da sala no ponto (`MORO3`): a chave de identidade
/// da pessoa, a mesma do código e da apresentação da sala.
#[derive(Clone)]
pub struct Assinante {
    chave: ed25519_dalek::SigningKey,
    /// Este aparelho, quando a sala diz qual é (decisão M).
    aparelho: Option<Aparelho>,
}

/// Sem a chave: ela não aparece em log nenhum.
impl std::fmt::Debug for Assinante {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Assinante").finish_non_exhaustive()
    }
}

impl Assinante {
    /// O assinante desta chave.
    #[must_use]
    pub fn novo(chave: ed25519_dalek::SigningKey) -> Self {
        Self {
            chave,
            aparelho: None,
        }
    }

    /// O mesmo assinante, dizendo este aparelho na linha `APARELHO`.
    #[must_use]
    pub fn com_o_aparelho(mut self, aparelho: Option<Aparelho>) -> Self {
        self.aparelho = aparelho;
        self
    }

    /// Um `MORO3` assinado desta marca, com a linha do aparelho quando há:
    /// os bytes e a assinatura do `MORO3` (a do [`encontro::aparelho::prova`]).
    ///
    /// A linha não cabe com duas dicas IPv6 longas (`seele_proto`): aí o
    /// registro vai com a primeira dica só, e, se nem assim, sem a linha (a
    /// regra de antes).
    pub(crate) fn moro3(
        &self,
        marca: &Marca,
        carimbo: u64,
        dicas: Vec<SocketAddr>,
        cookie: Option<[u8; encontro::BYTES_DO_COOKIE]>,
    ) -> (Vec<u8>, [u8; 64]) {
        let assinado = |dicas: Vec<SocketAddr>| {
            use ed25519_dalek::Signer as _;
            let chave = self.chave.verifying_key().to_bytes();
            let mensagem = encontro::mensagem_do_moro3(marca, &chave, carimbo, &dicas);
            encontro::Moro2 {
                marca: marca.clone(),
                chave,
                carimbo,
                dicas,
                assinatura: self.chave.sign(&mensagem).to_bytes(),
                cookie,
            }
        };
        let moro = assinado(dicas.clone());
        let base = encontro::moro3(&moro);
        let Some(aparelho) = self.aparelho else {
            return (base, moro.assinatura);
        };
        let aparelho = Aparelho {
            ligou: aparelho.ligou.min(carimbo),
            ..aparelho
        };
        let com_linha = |moro: &encontro::Moro2| {
            use ed25519_dalek::Signer as _;
            let mensagem = encontro::aparelho::mensagem_do_aparelho(
                &moro.marca,
                &moro.chave,
                moro.carimbo,
                &aparelho,
            );
            let linha = encontro::aparelho::AparelhoAssinado {
                aparelho,
                assinatura: self.chave.sign(&mensagem).to_bytes(),
            };
            encontro::aparelho::com_aparelho(&encontro::moro3(moro), &linha)
        };
        if let Some(bytes) = com_linha(&moro) {
            return (bytes, moro.assinatura);
        }
        if dicas.len() > 1 {
            let uma = assinado(dicas.into_iter().take(1).collect());
            if let Some(bytes) = com_linha(&uma) {
                return (bytes, uma.assinatura);
            }
        }
        (base, moro.assinatura)
    }

    /// As marcas da sala desta chave (`Marcas::da_sala`).
    #[must_use]
    pub fn marcas(&self) -> Marcas {
        Marcas::da_sala(&seele_proto::codigo::Codigo::da_chave(
            &self.chave.verifying_key().to_bytes(),
        ))
    }
}

/// Como está o registro assinado da sala no ponto, para a casca dizer
/// («SEU CÓDIGO NÃO ESTÁ ACHÁVEL AGORA», e o motivo).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EstadoDoRegistro {
    /// Logo depois da subida, antes da primeira resposta.
    Esperando,
    /// O último `MORO3` foi guardado: quem liga pelo código acha esta máquina.
    Registrado,
    /// O ponto recusou porque os relógios diferem além da tolerância
    /// (`TOLERANCIA_DO_CARIMBO`, 300 s).
    RelogioTorto {
        /// O relógio daqui menos o do ponto, em segundos: positivo, o daqui
        /// está adiantado.
        diferenca_s: i64,
    },
    /// O ponto recusou por outro motivo: cheio, excesso de pedidos desta rede,
    /// ou um registro mais novo desta chave vindo de outro endereço.
    Recusado(encontro::Motivo),
    /// O ponto não aceitou o cookie que ele mesmo acabou de dar: esta máquina
    /// parece sair para a internet por mais de um endereço.
    CookieRecusado,
    /// O ponto não respondeu aos dois últimos registros: ou está fora do ar, ou
    /// é anterior ao ENC/3.
    SemResposta,
    /// As ligações desta pessoa estão chegando noutro aparelho dela, o último
    /// que ligou o «receber ligações» (decisão M): este parou de disputar o
    /// registro até a sala subir de novo.
    OutroAparelho {
        /// O id do aparelho que ficou com as ligações.
        aparelho: [u8; encontro::aparelho::BYTES_DO_APARELHO],
    },
}

/// Quantos reavivamentos seguidos sem resposta viram
/// [`EstadoDoRegistro::SemResposta`]. Dois: um pacote perdido não vira
/// «o ponto não respondeu».
const SILENCIOS_ATE_DIZER: u8 = 2;

/// O registro das duas marcas no quarto, de um servidor guardado ou da sala:
/// monta os pedidos a cada envio, guarda o cookie e o endereço público, e
/// transforma a resposta do ponto em estado.
struct Registro {
    marcas: Marcas,
    escuta: super::Escuta,
    assinante: Option<Assinante>,
    /// A impressão DTLS que o anfitrião diz no `ATENDE`: a da sala (ADR
    /// 0068), ou a do servidor guardado (ADR 0069).
    impressao_dtls: Option<[u8; 32]>,
    /// O estado que a casca lê, só na sala.
    estado: Option<tokio::sync::watch::Sender<EstadoDoRegistro>>,
    /// O cookie que o ponto deu a este IP, pelo `DESAFIO` ou pelo `MOROU`.
    cookie: Option<[u8; encontro::BYTES_DO_COOKIE]>,
    /// O carimbo do último `MORO3`, para dizer de quanto é a diferença dos
    /// relógios quando o ponto recusa.
    ultimo_carimbo: u64,
    /// Um registro saiu e a resposta ainda não veio.
    pendente: bool,
    /// Quantos reavivamentos seguidos ficaram sem resposta.
    silencios: u8,
    /// Se o registro já saiu de novo neste tique, por um `DESAFIO`.
    reenviou: bool,
    /// O endereço público do socket, como o `MOROU` da marca do servidor o
    /// disse. É o que vai no `ATENDE` e no convite.
    publico: Option<SocketAddr>,
    /// O mesmo, pela marca da escuta: o `aviso` do bilhete.
    aviso: Option<SocketAddr>,
    /// A última recusa, para `abrir` dizer qual foi.
    recusa: Option<encontro::Motivo>,
    /// O ponto recusou o cookie que deu.
    cookie_recusado: bool,
    /// A assinatura do último `MORO3` da marca do servidor: a prova que um
    /// `OUTRO` de verdade traz de volta.
    ultima_assinatura: Option<[u8; 64]>,
    /// O aparelho que ficou com as ligações, depois de um `OUTRO` conferido:
    /// daí em diante este não registra mais.
    outro: Option<[u8; encontro::aparelho::BYTES_DO_APARELHO]>,
    /// O que a sala atende além do `CHAMADO`.
    atencoes: AtencoesDaSala,
    /// O relay de quem hospeda e as tentativas que ele acompanha.
    relay: relay_de_quem_hospeda::RelayNoEncontro,
}

impl Registro {
    fn novo(convocacao: &Convocacao) -> Self {
        Self {
            marcas: convocacao.marcas.clone(),
            escuta: convocacao.escuta,
            assinante: convocacao.assinante.clone(),
            impressao_dtls: convocacao.impressao_dtls,
            estado: None,
            cookie: None,
            ultimo_carimbo: 0,
            pendente: false,
            silencios: 0,
            reenviou: false,
            publico: None,
            aviso: None,
            recusa: None,
            cookie_recusado: false,
            ultima_assinatura: None,
            outro: None,
            atencoes: convocacao.atencoes.clone(),
            relay: relay_de_quem_hospeda::RelayNoEncontro::com(convocacao.relay.clone()),
        }
    }

    /// O começo de um reavivamento: um registro anterior sem resposta conta
    /// como silêncio, e [`SILENCIOS_ATE_DIZER`] seguidos viram
    /// [`EstadoDoRegistro::SemResposta`].
    fn no_tique(&mut self) {
        if self.pendente {
            self.silencios = self.silencios.saturating_add(1);
            if self.silencios >= SILENCIOS_ATE_DIZER {
                self.mudar(EstadoDoRegistro::SemResposta);
            }
        }
        self.pendente = true;
        self.reenviou = false;
    }

    /// As dicas de rede local desta máquina, recalculadas a cada envio (uma
    /// troca de Wi-Fi muda a dica no tique seguinte).
    fn dicas(&self) -> Vec<SocketAddr> {
        dicas_desta_maquina(self.escuta, &super::interfaces::descobrir())
    }

    /// Os dois pedidos deste envio, com o cookie que se tem: o da escuta e o
    /// do servidor. Na sala, assinados agora, com o carimbo de agora, e as
    /// dicas só no do servidor.
    ///
    /// Nenhum depois de um `OUTRO` conferido: o aparelho que perdeu não
    /// disputa (decisão M).
    fn pedidos(&mut self) -> Vec<Vec<u8>> {
        if self.outro.is_some() {
            return Vec::new();
        }
        let Some(assinante) = self.assinante.clone() else {
            return vec![
                encontro::mora3(self.marcas.escuta(), self.cookie.as_ref()),
                encontro::mora3(self.marcas.servidor(), self.cookie.as_ref()),
            ];
        };
        let carimbo = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |desde| desde.as_secs());
        self.ultimo_carimbo = carimbo;
        let dicas = self.dicas();
        let (da_escuta, _) =
            assinante.moro3(self.marcas.escuta(), carimbo, Vec::new(), self.cookie);
        let (do_servidor, assinatura) =
            assinante.moro3(self.marcas.servidor(), carimbo, dicas, self.cookie);
        self.ultima_assinatura = Some(assinatura);
        vec![da_escuta, do_servidor]
    }

    /// Ouve um `OUTRO` do ponto: só o da marca do servidor, com a prova do
    /// último `MORO3` dela, vale (sem a prova, quem soubesse o endereço da
    /// sala a calaria). Devolve se valeu.
    fn ouviu_outro(&mut self, outro: &encontro::aparelho::Outro) -> bool {
        let confere = outro.marca == *self.marcas.servidor()
            && self
                .ultima_assinatura
                .is_some_and(|assinatura| encontro::aparelho::prova(&assinatura) == outro.prova);
        if !confere {
            tracing::debug!("encontro: um OUTRO sem a prova do último registro; ignorado");
            return false;
        }
        self.outro = Some(outro.aparelho);
        self.pendente = false;
        self.silencios = 0;
        self.mudar(EstadoDoRegistro::OutroAparelho {
            aparelho: outro.aparelho,
        });
        true
    }

    /// Ouve uma resposta do ponto ao registro. Devolve se o registro tem de
    /// sair de novo agora: o primeiro `DESAFIO` do tique, com o cookie novo.
    ///
    /// **Só a marca do servidor decide o estado**: as duas marcas recebem a
    /// mesma resposta (o cookie é por IP), e contar as duas faria o segundo
    /// `DESAFIO` do mesmo envio parecer um cookie recusado. A da escuta só
    /// anota o endereço do aviso.
    fn ouviu(&mut self, resposta: &Resposta3) -> bool {
        let servidor = self.marcas.servidor().clone();
        match resposta {
            Resposta3::Morou {
                marca,
                endereco,
                cookie,
            } => {
                self.cookie = Some(*cookie);
                if *marca == servidor {
                    self.pendente = false;
                    self.silencios = 0;
                    self.publico = Some(*endereco);
                    self.recusa = None;
                    self.mudar(EstadoDoRegistro::Registrado);
                } else if marca == self.marcas.escuta() {
                    self.aviso = Some(*endereco);
                }
                false
            }
            Resposta3::Desafio { marca, cookie } if *marca == servidor => {
                self.pendente = false;
                self.silencios = 0;
                self.cookie = Some(*cookie);
                if self.reenviou {
                    self.cookie_recusado = true;
                    self.mudar(EstadoDoRegistro::CookieRecusado);
                    return false;
                }
                self.reenviou = true;
                true
            }
            Resposta3::Recusa {
                marca,
                motivo,
                agora,
            } if *marca == servidor => {
                self.pendente = false;
                self.silencios = 0;
                self.recusa = Some(*motivo);
                if *motivo == encontro::Motivo::Relogio {
                    let diferenca_s =
                        i64::try_from(i128::from(self.ultimo_carimbo) - i128::from(*agora))
                            .unwrap_or(i64::MAX);
                    self.mudar(EstadoDoRegistro::RelogioTorto { diferenca_s });
                } else {
                    self.mudar(EstadoDoRegistro::Recusado(*motivo));
                }
                false
            }
            _ => false,
        }
    }

    /// Muda o estado, e diz no `seele.log` (em `info`, o nível que ele grava)
    /// só quando muda: o reavivamento sai a cada 15 s, e a mesma linha a cada
    /// 15 s inundaria o log. Num servidor guardado não há estado para a casca,
    /// e só o log fala.
    fn mudar(&self, novo: EstadoDoRegistro) {
        if let Some(estado) = &self.estado {
            if *estado.borrow() == novo {
                return;
            }
        }
        match novo {
            EstadoDoRegistro::Esperando => {}
            EstadoDoRegistro::Registrado => tracing::info!(
                "encontro: este servidor está registrado no ponto (ENC/3); quem tem o link, ou \
                 o código, acha esta máquina"
            ),
            EstadoDoRegistro::RelogioTorto { diferenca_s } => tracing::info!(
                diferenca_s,
                "encontro: o ponto recusou o registro porque o relógio desta máquina e o dele \
                 diferem em {diferenca_s} s (a tolerância é de 300 s): confira se a data e a \
                 hora estão automáticas"
            ),
            EstadoDoRegistro::Recusado(motivo) => tracing::info!(
                motivo = motivo.texto(),
                "encontro: o ponto recusou o registro deste servidor"
            ),
            EstadoDoRegistro::CookieRecusado => tracing::info!(
                "encontro: o ponto não aceita o cookie que acabou de dar a esta máquina: ela \
                 parece sair para a internet por mais de um endereço"
            ),
            EstadoDoRegistro::SemResposta => tracing::info!(
                "encontro: o ponto não respondeu ao registro (ENC/3) nos últimos dois \
                 reavivamentos: ou ele está fora do ar, ou é anterior ao ENC/3"
            ),
            EstadoDoRegistro::OutroAparelho { .. } => tracing::info!(
                "encontro: as ligações desta pessoa estão chegando noutro aparelho dela; \
                 este parou de disputar o registro"
            ),
        }
        if let Some(estado) = &self.estado {
            estado.send_replace(novo);
        }
    }
}

/// As dicas de rede local: os endereços das placas de rede físicas desta
/// máquina que a escuta serve, na porta dela, só os que
/// `encontro::serve_de_dica` aceita (rede de casa, sem escopo), IPv4 primeiro,
/// no máximo `encontro::LIMITE_DE_DICAS`.
///
/// Só as placas físicas: um túnel ou uma ponte de máquina virtual não é a rede
/// da casa de quem liga.
#[must_use]
pub fn dicas_desta_maquina(
    escuta: super::Escuta,
    achados: &[super::interfaces::Achado],
) -> Vec<SocketAddr> {
    let mut dicas: Vec<SocketAddr> = achados
        .iter()
        .filter(|achado| {
            achado.classe() == super::interfaces::Origem::Fisica && escuta.serve(achado.ip)
        })
        .map(|achado| SocketAddr::new(achado.ip, escuta.porta()))
        .filter(|dica| encontro::serve_de_dica(*dica))
        .collect();
    dicas.sort_by_key(|dica| u8::from(dica.is_ipv6()));
    dicas.dedup();
    dicas.truncate(encontro::LIMITE_DE_DICAS);
    dicas
}

/// Um encontro aberto: o que o convite precisa dizer, e a tarefa que o mantém.
pub struct Encontro {
    ponto: String,
    aviso: SocketAddr,
    publico: SocketAddr,
    tarefa: tokio::task::JoinHandle<()>,
    /// O estado do registro assinado, numa sala; `None` num servidor guardado.
    registro: Option<tokio::sync::watch::Receiver<EstadoDoRegistro>>,
    /// O relay de quem hospeda, dividido com a tarefa.
    relay: Arc<std::sync::Mutex<Option<RelayDoAnfitriao>>>,
}

impl std::fmt::Debug for Encontro {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Encontro")
            .field("ponto", &self.ponto)
            .field("aviso", &self.aviso)
            .field("publico", &self.publico)
            .finish_non_exhaustive()
    }
}

impl Encontro {
    /// Como está o registro assinado da sala no ponto, para a casca dizer; muda
    /// a cada resposta do ponto. `None` num servidor guardado.
    #[must_use]
    pub fn registro(&self) -> Option<tokio::sync::watch::Receiver<EstadoDoRegistro>> {
        self.registro.clone()
    }

    /// O endereço público do servidor, para entrar no convite como candidato.
    #[must_use]
    pub fn publico(&self) -> SocketAddr {
        self.publico
    }

    /// O bilhete que vai no `seele://`, **com a porta do ponto escrita**: um
    /// nome sem porta não passa por `lookup_host`.
    #[must_use]
    pub fn bilhete(&self) -> Bilhete {
        Bilhete::novo(&self.ponto, self.aviso.to_string())
            .and_then(|bilhete| bilhete.com_porta_escrita())
            .unwrap_or(Bilhete {
                ponto: self.ponto.clone(),
                aviso: self.aviso.to_string(),
            })
    }

    /// **Troca o relay de quem hospeda** com o encontro de pé (a chave colada
    /// depois de hospedar, ou tirada): vale a partir do próximo `CHAMADO`.
    /// `None` desliga; as alocações que já servem a alguém seguem até a
    /// ligação acabar.
    pub fn usar_o_relay(&self, relay: Option<RelayDoAnfitriao>) {
        *self
            .relay
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = relay;
    }

    /// Para de reavivar o registro e de atender chamados.
    ///
    /// Nada precisa ser devolvido a ninguém: ao contrário do degrau 3, aqui não
    /// ficou regra nenhuma num roteador.
    pub fn fechar(self) {
        self.tarefa.abort();
    }
}

impl Drop for Encontro {
    /// Para a tarefa mesmo sem [`Encontro::fechar`]: o `JoinHandle` largado
    /// **não** a para, e ela seguraria uma cópia da ponta (o socket do
    /// servidor, e a porta presa) e a caixa do ENC/3 para sempre.
    fn drop(&mut self) {
        self.tarefa.abort();
    }
}

/// Sobe o degrau 4, ou diz por que não deu.
///
/// Nunca demora mais que [`PRAZO`], e essa é a promessa que importa: com o ponto
/// de encontro fora do ar, tudo o que funcionava continua funcionando um segundo
/// depois.
///
/// # Errors
///
/// [`FalhaNoEncontro`], sempre dizendo qual dos casos foi.
pub async fn abrir(convocacao: &Convocacao) -> Result<Encontro, FalhaNoEncontro> {
    validar_ponto_configurado(&convocacao.ponto)?;
    let ate = tokio::time::Instant::now() + PRAZO;
    let candidatos = resolver(&convocacao.ponto, ate).await?;

    // A caixa do ENC/3 é uma só por socket, e o encontro é dono dela enquanto
    // vive: a tarefa a leva. Outro encontro de pé nela é um defeito de quem
    // chamou, e é dito em vez de dividir as respostas entre dois leitores.
    let mut caixa = Arc::clone(&convocacao.pelo.enc)
        .try_lock_owned()
        .map_err(|_| FalhaNoEncontro::SemCaixa)?;
    // O que sobrou de um encontro anterior neste socket não é resposta a este.
    while caixa.try_recv().is_ok() {}

    let mut registro = Registro::novo(convocacao);
    let ponta = &convocacao.pelo.ponta;

    // Um de cada vez, até um responder, e **cada um com a sua fatia do
    // prazo**: um nome com A e AAAA vira dois candidatos, e um endereço que
    // engole em silêncio não pode comer a vez do próximo.
    let quantos = candidatos.len().max(1);
    let mut ponto = None;
    for alvo in candidatos {
        let agora = tokio::time::Instant::now();
        let sobra = ate.saturating_duration_since(agora);
        let fatia = agora + sobra / u32::try_from(quantos).unwrap_or(1);
        registro.reenviou = false;
        match tokio::time::timeout_at(fatia, subir_no(ponta, &mut caixa, alvo, &mut registro)).await
        {
            Ok(Ok(())) => {
                ponto = Some(alvo);
                break;
            }
            Ok(Err(()))
                if registro.recusa.is_some()
                    || registro.cookie_recusado
                    || registro.outro.is_some() =>
            {
                break
            }
            Ok(Err(())) => continue,
            Err(_) if tokio::time::Instant::now() < ate => continue,
            Err(_) => break,
        }
    }
    let (Some(ponto), Some(publico)) = (ponto, registro.publico) else {
        if let Some(motivo) = registro.recusa {
            return Err(FalhaNoEncontro::Recusado(motivo));
        }
        if registro.cookie_recusado {
            return Err(FalhaNoEncontro::CookieRecusado);
        }
        if registro.outro.is_some() {
            return Err(FalhaNoEncontro::OutroAparelho);
        }
        return Err(FalhaNoEncontro::SemResposta);
    };
    let aviso = registro.aviso.unwrap_or(publico);

    tracing::info!(%publico, ponto = %convocacao.ponto, "degrau 4: o ponto de encontro nos viu (ENC/3)");

    let leitor = convocacao.assinante.as_ref().map(|_| {
        let (estado, leitor) = tokio::sync::watch::channel(EstadoDoRegistro::Registrado);
        registro.estado = Some(estado);
        leitor
    });
    let relay = Arc::clone(&registro.relay.relay);
    let tarefa = tokio::spawn(atender(ponta.clone(), caixa, ponto, registro));

    Ok(Encontro {
        ponto: convocacao.ponto.clone(),
        aviso,
        publico,
        tarefa,
        registro: leitor,
        relay,
    })
}

/// **O anúncio de um `seeled` no ponto** (ADR 0079): o degrau 4 sozinho, sem
/// escada, para quem já é o degrau 1 e quer ser achado pelo código.
///
/// Um servidor numa VPS tem IPv4 global e não precisa de apresentação para
/// ser alcançado; quem chega com o **link completo** chega direto. Mas quem
/// chega só com o código (`seele://CÓDIGO`) ou com um nome (`seele://nome`,
/// que o serviço de contas resolve num código) não tem endereço nenhum: acha o
/// servidor pelas marcas do código no ponto, e o ponto só conhece quem se
/// registrou. Por isso o `seeled --anunciar` registra as marcas do servidor
/// pelo `MORA3`, pelo próprio socket, com a impressão do certificado longo no
/// `ATENDE` — a mesma [`Convocacao::para_servidor`] e o mesmo [`abrir`] do
/// HOSPEDAR do app —, e **não** pede nada a roteador nenhum (UPnP, PCP): numa
/// VPS não há roteador a pedir.
///
/// **Insiste.** O [`abrir`] desiste em [`PRAZO`], que é o certo para quem
/// apertou HOSPEDAR e espera a sala abrir; um daemon que sobe com o ponto fora
/// do ar ficaria sem código até reiniciar. Aqui a tentativa se repete, com a
/// espera de [`espera_do_anuncio`], até o ponto responder. Depois, o encontro
/// de pé reaviva o registro a cada 15 s, como sempre, e um ponto que reinicia
/// volta a conhecer o servidor no próximo reavivar.
///
/// Só desiste do que não melhora esperando: o ponto aposentado e a caixa do
/// ENC/3 já tomada (que é defeito de quem chamou).
pub struct Anuncio {
    tarefa: tokio::task::JoinHandle<()>,
    estado: tokio::sync::watch::Receiver<EstadoDoAnuncio>,
}

/// Como está o [`Anuncio`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EstadoDoAnuncio {
    /// Ainda não houve `MOROU`: a próxima tentativa sai na espera dita.
    Tentando {
        /// Quantas tentativas já falharam.
        falhas: u32,
        /// Por que a última não deu, na frase de [`FalhaNoEncontro`].
        ultima: Option<String>,
    },
    /// O ponto viu o servidor neste endereço público, e o registro está de pé.
    Anunciado {
        /// O endereço público que o ponto viu (o do `MOROU`).
        publico: SocketAddr,
    },
    /// Não há o que tentar de novo; o motivo, na frase de [`FalhaNoEncontro`].
    Desistiu(String),
}

impl std::fmt::Debug for Anuncio {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Anuncio")
            .field("estado", &*self.estado.borrow())
            .finish_non_exhaustive()
    }
}

impl Anuncio {
    /// O estado, que muda a cada tentativa.
    #[must_use]
    pub fn estado(&self) -> tokio::sync::watch::Receiver<EstadoDoAnuncio> {
        self.estado.clone()
    }

    /// Para de anunciar: o registro deixa de ser reavivado e some do ponto
    /// quando o prazo dele vence.
    pub fn parar(self) {
        self.tarefa.abort();
    }
}

impl Drop for Anuncio {
    /// O encontro mora na tarefa; largar o anúncio a para, pelo motivo de
    /// `Drop for Encontro`.
    fn drop(&mut self) {
        self.tarefa.abort();
    }
}

/// A primeira espera entre duas tentativas do [`Anuncio`].
pub const PRIMEIRA_ESPERA_DO_ANUNCIO: Duration = Duration::from_secs(5);

/// A maior espera entre duas tentativas do [`Anuncio`]: cinco minutos, para um
/// ponto que volta não esperar mais que isso por quem está na fila.
pub const MAIOR_ESPERA_DO_ANUNCIO: Duration = Duration::from_secs(300);

/// Quanto o [`Anuncio`] espera depois de `falhas` tentativas sem resposta:
/// [`PRIMEIRA_ESPERA_DO_ANUNCIO`], dobrando, até [`MAIOR_ESPERA_DO_ANUNCIO`].
#[must_use]
pub fn espera_do_anuncio(falhas: u32) -> Duration {
    let dobras = falhas.saturating_sub(1).min(16);
    PRIMEIRA_ESPERA_DO_ANUNCIO
        .saturating_mul(1 << dobras)
        .min(MAIOR_ESPERA_DO_ANUNCIO)
}

/// Começa o [`Anuncio`] desta convocação, numa tarefa própria. Volta na hora.
#[must_use]
pub fn anunciar(convocacao: Convocacao) -> Anuncio {
    let (escrita, estado) = tokio::sync::watch::channel(EstadoDoAnuncio::Tentando {
        falhas: 0,
        ultima: None,
    });
    let tarefa = tokio::spawn(async move {
        let mut falhas = 0_u32;
        let encontro = loop {
            match abrir(&convocacao).await {
                Ok(encontro) => break encontro,
                Err(
                    falha @ (FalhaNoEncontro::SemCaixa | FalhaNoEncontro::DominioDescontinuado),
                ) => {
                    tracing::warn!(%falha, "o anúncio no ponto desistiu");
                    let _ = escrita.send(EstadoDoAnuncio::Desistiu(falha.to_string()));
                    return;
                }
                Err(falha) => {
                    falhas = falhas.saturating_add(1);
                    let espera = espera_do_anuncio(falhas);
                    tracing::info!(%falha, ?espera, "o ponto não viu este servidor; tento de novo");
                    let _ = escrita.send(EstadoDoAnuncio::Tentando {
                        falhas,
                        ultima: Some(falha.to_string()),
                    });
                    tokio::time::sleep(espera).await;
                }
            }
        };
        tracing::info!(publico = %encontro.publico(), ponto = %convocacao.ponto, "anunciado no ponto");
        let _ = escrita.send(EstadoDoAnuncio::Anunciado {
            publico: encontro.publico(),
        });
        // O encontro vive enquanto esta tarefa vive: é ele que reaviva o
        // registro e atende os `CHAMADO`s. Parar o anúncio aborta a tarefa e
        // larga o encontro, que para a dele.
        let _encontro = encontro;
        std::future::pending::<()>().await;
    });
    Anuncio { tarefa, estado }
}

/// Registra as duas marcas em `alvo` até o `MOROU` da marca do servidor, ou
/// até o ponto recusar. Repete a cada [`REPETICAO`] (um datagrama perdido não
/// custa o degrau), e na hora com o cookie de um `DESAFIO`.
async fn subir_no(
    ponta: &Ponta,
    caixa: &mut tokio::sync::mpsc::Receiver<(SocketAddr, Vec<u8>)>,
    alvo: SocketAddr,
    registro: &mut Registro,
) -> Result<(), ()> {
    loop {
        for pedido in registro.pedidos() {
            // Um envio que **falha** é este endereço que não serve (outra
            // família, sem rota): volta na hora, e o próximo candidato tem a
            // vez dele, em vez de esperar resposta de um pacote que não saiu.
            if let Err(erro) = ponta.enviar_bruto(alvo, &pedido) {
                tracing::debug!(%erro, %alvo, "o registro não saiu; este endereço não serve");
                return Err(());
            }
        }
        let ate = tokio::time::Instant::now() + REPETICAO;
        loop {
            match tokio::time::timeout_at(ate, caixa.recv()).await {
                Err(_) => break,
                Ok(None) => return Err(()),
                Ok(Some((origem, bytes))) => {
                    if !e_do_ponto(origem, alvo) {
                        continue;
                    }
                    if let Some(outro) = encontro::aparelho::ler_outro(&bytes) {
                        if registro.ouviu_outro(&outro) {
                            return Err(());
                        }
                        continue;
                    }
                    let Some(resposta) = encontro::ler_resposta3(&bytes) else {
                        continue;
                    };
                    let reenviar = registro.ouviu(&resposta);
                    if registro.publico.is_some() {
                        return Ok(());
                    }
                    if registro.recusa.is_some() || registro.cookie_recusado {
                        return Err(());
                    }
                    if reenviar {
                        break;
                    }
                }
            }
        }
    }
}

// Recusar antes do DNS impede registro e emissão de um bilhete aposentado.
fn validar_ponto_configurado(texto: &str) -> Result<(), FalhaNoEncontro> {
    let alvo = seele_proto::uri::separar_ponto(texto)
        .map_err(|_| FalhaNoEncontro::NaoResolve(texto.to_owned()))?;
    if seele_proto::uri::ponto_aposentado(alvo.maquina) {
        return Err(FalhaNoEncontro::DominioDescontinuado);
    }
    Ok(())
}

/// Onde o ponto de encontro atende, resolvendo o nome se for um nome.
async fn resolver(
    texto: &str,
    ate: tokio::time::Instant,
) -> Result<Vec<SocketAddr>, FalhaNoEncontro> {
    // A mesma regra que separa o ponto do link separa o do ambiente
    // (`separar_ponto`): a porta padrão de um ponto de encontro não é a de um
    // servidor, e essa regra mora em um lugar só.
    let alvo = seele_proto::uri::separar_ponto(texto)
        .ok()
        .map(|alvo| (alvo.maquina.to_owned(), alvo.porta));
    let Some((maquina, porta)) = alvo else {
        return Err(FalhaNoEncontro::NaoResolve(texto.to_owned()));
    };

    // Nos testes, antes do DNS: ver [`recusar_a_producao`].
    recusar_a_producao(texto, "alcance::encontro::resolver, antes do DNS");

    let procura = tokio::time::timeout_at(ate, tokio::net::lookup_host((maquina, porta)))
        .await
        .map_err(|_| FalhaNoEncontro::NaoResolve(texto.to_owned()))?;

    // **Todos**, e não o primeiro, e **IPv4 primeiro**: o reflexo do primeiro
    // que responde é o que vai no link de outra pessoa, e um reflexo IPv4
    // alcança quase todo mundo. Os IPv6 viajam no `alt=`.
    let mut achados: Vec<SocketAddr> = procura.map(Iterator::collect).unwrap_or_default();
    achados.sort_by_key(|achado| u8::from(achado.is_ipv6()));

    if !achados.is_empty() {
        return Ok(achados);
    }

    // O nome não resolveu. Se ele é o **nosso**, há uma rede embaixo; se é o de
    // outra pessoa, não há — um recuo não atravessa a escolha de ninguém.
    if texto == PONTO_PADRAO {
        if let Some(alvo) = rede_do_padrao() {
            tracing::info!(%texto, %alvo, "o nome não resolveu; usando o endereço de reserva");
            return Ok(vec![alvo]);
        }
    }
    Err(FalhaNoEncontro::NaoResolve(texto.to_owned()))
}

/// O endereço de reserva que serve **esta** máquina, IPv4 primeiro (ver
/// [`resolver`]).
fn rede_do_padrao() -> Option<SocketAddr> {
    let mut candidatos: Vec<SocketAddr> = REDE_DO_PADRAO
        .iter()
        .filter_map(|texto| texto.parse::<SocketAddr>().ok())
        .collect();
    candidatos.sort_by_key(|alvo| u8::from(alvo.is_ipv6()));
    candidatos.first().copied()
}

// A feature do guarda nunca entra num build otimizado: ver o `Cargo.toml`.
#[cfg(all(feature = "recusar-encontro-de-producao", not(debug_assertions)))]
compile_error!(
    "a feature `recusar-encontro-de-producao` é só de teste e não pode ir num build otimizado: \
     com ela, hospedar com o ponto de encontro padrão entra em pânico. Ela vem da \
     `[dev-dependencies]` do `seele-conformance`; quem a ligou num build de release está \
     empacotando o guarda dos testes junto com o produto"
);

/// O guarda dos testes: nenhum deles fala com o ponto de encontro de produção.
///
/// Sem `$SEELE_ENCONTRO`, um teste que subia hospedagem registrava a marca de
/// um servidor de teste no quarto da VPS de produção. Desde a decisão (d) a
/// primeira parede é o padrão seguro; esta é a segunda, e age em
/// [`resolver`] (antes do DNS) e em `Hospedagem::iniciar` (antes da escada).
/// Ligada nos testes deste crate e com a feature `recusar-encontro-de-producao`.
#[cfg(any(test, feature = "recusar-encontro-de-producao"))]
#[track_caller]
pub(crate) fn recusar_a_producao(ponto: &str, onde: &str) {
    assert!(
        !encontro::aponta_para_a_producao(ponto),
        "um teste ia falar com o ponto de encontro de produção («{ponto}», pego em {onde}): cada \
         rodada registraria um servidor de teste no quarto da VPS de produção e deixaria lá o IP \
         desta máquina, e o teste passaria a depender da rede de fora. Aponte um ponto local, ou \
         desligue o degrau 4 com `{VARIAVEL}=nao`, pelo `AmbienteDoEncontro` do teste"
    );
}

/// Fora dos testes, nada: ver a versão ligada logo acima.
#[cfg(not(any(test, feature = "recusar-encontro-de-producao")))]
pub(crate) fn recusar_a_producao(_ponto: &str, _onde: &str) {}

/// Por que um datagrama do degrau 4 não saiu.
#[derive(Debug, Clone, PartialEq, Eq)]
struct NaoSaiu {
    /// Por que, como o log o escreve.
    motivo: String,
    /// A fila de saída estava cheia (`WouldBlock`): passa sozinha, e o tique
    /// seguinte manda de novo.
    passageira: bool,
}

impl std::fmt::Display for NaoSaiu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.motivo)
    }
}

/// Os dois pedidos de cada tique de [`atender`], pelo socket do servidor.
/// Os dois saem sempre, e a falha que conta é a primeira que não é passageira.
fn registrar(ponta: &Ponta, ponto: SocketAddr, registro: &mut Registro) -> Result<(), NaoSaiu> {
    let mut falha: Option<NaoSaiu> = None;
    for pedido in registro.pedidos() {
        if let Err(erro) = ponta.enviar_bruto(ponto, &pedido) {
            let agora = NaoSaiu {
                motivo: format!(
                    "o registro não saiu pelo socket do servidor rumo a {ponto}: {erro}"
                ),
                passageira: erro.kind() == std::io::ErrorKind::WouldBlock,
            };
            if falha
                .as_ref()
                .is_none_or(|antes| antes.passageira && !agora.passageira)
            {
                falha = Some(agora);
            }
        }
    }
    falha.map_or(Ok(()), Err)
}

/// Se o registro no quarto está saindo, para o log dizer só quando isso muda:
/// uma linha na primeira falha depois de um registro bom, e uma na volta. Uma
/// falha passageira (fila cheia) não muda nada e fica em `debug`.
#[derive(Debug, Default)]
struct RegistroNoQuarto {
    falhando: bool,
}

impl RegistroNoQuarto {
    fn anotar(&mut self, ponto: SocketAddr, saiu: Result<(), NaoSaiu>) {
        match saiu {
            Err(falha) if falha.passageira => {
                tracing::debug!(%ponto, motivo = %falha, "encontro: fila de saída cheia; o tique seguinte manda de novo");
            }
            Err(motivo) if !self.falhando => {
                self.falhando = true;
                tracing::info!(
                    %ponto,
                    %motivo,
                    "encontro: o registro no quarto deixou de sair; quem procura este anfitrião \
                     não o acha até ele voltar"
                );
            }
            Ok(()) if self.falhando => {
                self.falhando = false;
                tracing::info!(%ponto, "encontro: o registro no quarto voltou a sair");
            }
            Ok(()) | Err(_) => {}
        }
    }
}

/// Se este datagrama veio de onde o ponto de encontro atende.
///
/// **Compara o endereço, não a porta**: um ponto atrás de um balanceador
/// responde de porta efêmera, e quem consegue forjar um endereço de origem
/// forja a porta junto. Um `CHAMADO` forjado direto neste socket, de fora do
/// ponto, não fura nada.
/// Atende um pedido da ponte de um amigo que chegou direto ao socket: entrega
/// a quem embute e devolve a resposta à origem, que **nunca é maior** que o
/// pedido. Sem quem atenda, ou acima do teto por minuto, cala.
fn atender_repasse(
    ponta: &Ponta,
    origem: SocketAddr,
    bytes: &[u8],
    registro: &Registro,
    janela: &mut VecDeque<tokio::time::Instant>,
) {
    let Some(atende) = registro.atencoes.repasse.as_ref() else {
        return;
    };
    if !cabe_mais_um(janela, PEDIDOS_DE_REPASSE_POR_MINUTO) {
        tracing::debug!("repasse de amigo: pedidos demais neste minuto; calado");
        return;
    }
    let Some(resposta) = atende(origem, bytes) else {
        return;
    };
    if resposta.len() > bytes.len() {
        tracing::warn!("repasse de amigo: a resposta era maior que o pedido; não saiu");
        return;
    }
    if let Err(erro) = ponta.enviar_bruto(origem, &resposta) {
        tracing::debug!(%erro, "repasse de amigo: a resposta não saiu");
    }
}

/// Atende um `CONSULTADO` do ponto (o aceite da ponte, cifrado): abre o
/// envelope com a chave da sala, pergunta a quem embute (a pessoa decide) e
/// manda o `DECIDE` ao ponto, numa tarefa à parte — a pessoa leva segundos, e
/// o laço continua atendendo.
fn atender_consulta(
    ponta: &Ponta,
    ponto: SocketAddr,
    consultado: encontro::aceite::Consultado,
    registro: &Registro,
    janela: &mut VecDeque<tokio::time::Instant>,
) {
    let (Some(decide), Some(assinante)) = (registro.atencoes.aceite.as_ref(), &registro.assinante)
    else {
        return;
    };
    if consultado.escuta != *registro.marcas.escuta() {
        tracing::debug!("aceite: um CONSULTADO para outra escuta; ignorado");
        return;
    }
    if !cabe_mais_um(janela, CONSULTAS_POR_MINUTO) {
        tracing::warn!("aceite: consultas demais neste minuto; esta fica sem resposta");
        return;
    }
    let Ok((pedido, volta)) =
        encontro::aceite::abrir_pedido(&assinante.chave.to_bytes(), &consultado.envelope)
    else {
        tracing::debug!("aceite: um envelope que não abre com esta chave; ignorado");
        return;
    };
    let decidindo = decide(pedido);
    let ponta = ponta.clone();
    tokio::spawn(async move {
        let decisao = decidindo.await;
        let resposta = encontro::aceite::decide(&encontro::aceite::Decide {
            escuta: consultado.escuta,
            id: consultado.id,
            decisao: encontro::aceite::selar_decisao(&volta, decisao),
        });
        tracing::info!(?decisao, "aceite: a sala decidiu");
        if let Err(erro) = ponta.enviar_bruto(ponto, &resposta) {
            tracing::debug!(%erro, "aceite: o DECIDE não saiu");
        }
    });
}

fn e_do_ponto(origem: SocketAddr, ponto: SocketAddr) -> bool {
    origem.ip().to_canonical() == ponto.ip().to_canonical()
}

/// Se ainda cabe um chamado na janela de um minuto (R2).
fn cabe_mais_um_chamado(chamados: &mut VecDeque<tokio::time::Instant>) -> bool {
    cabe_mais_um(chamados, CHAMADOS_POR_MINUTO)
}

/// Se ainda cabe mais um na janela de um minuto, com este teto.
fn cabe_mais_um(janela: &mut VecDeque<tokio::time::Instant>, teto: usize) -> bool {
    let agora = tokio::time::Instant::now();
    while janela
        .front()
        .is_some_and(|quando| agora.duration_since(*quando) >= JANELA_DOS_CHAMADOS)
    {
        janela.pop_front();
    }
    if janela.len() >= teto {
        return false;
    }
    janela.push_back(agora);
    true
}

/// O que o anfitrião faz com um `CHAMADO` (o fio do ENC/3, `docs/ponto-de-encontro.md`):
/// confere a marca, aplica o teto, fura os candidatos que servem e responde
/// `ATENDE` ao ponto, pelo mesmo socket. Devolve quantos candidatos furou, ou
/// `None` quando não atendeu.
fn atender_chamado(
    ponta: &Ponta,
    origem: SocketAddr,
    chamado: &encontro::Chamado,
    registro: &Registro,
    chamados: &mut VecDeque<tokio::time::Instant>,
) -> Option<usize> {
    if chamado.escuta != *registro.marcas.escuta() {
        // A marca de outra escuta: um ponto confuso, ou alguém chutando.
        tracing::debug!("encontro: um CHAMADO para outra escuta; ignorado");
        return None;
    }
    let publico = registro.publico?;
    if !cabe_mais_um_chamado(chamados) {
        tracing::warn!(
            teto = CHAMADOS_POR_MINUTO,
            "encontro: chamados demais neste minuto; este não foi atendido (o ponto responde \
             CALADO a quem ligou)"
        );
        return None;
    }
    let validos = chamado
        .candidatos
        .iter()
        .filter(|candidato| encontro::serve_de_candidato(**candidato))
        .count();
    let descartados = chamado.candidatos.len() - validos;
    let atende = encontro::Atende {
        escuta: chamado.escuta.clone(),
        id: chamado.id,
        endereco: publico,
        dicas: registro.dicas(),
        // A sala diz a do DTLS efêmero (ADR 0068), e o servidor guardado a do
        // certificado longo, para quem chega só com o código dele (ADR 0069).
        // Vai numa segunda linha do datagrama, que um ponto de antes da 1.0
        // não lê: para ele, é o `ATENDE` de sempre.
        impressao: registro.impressao_dtls,
    };
    // O relay de quem hospeda (onda 3, parte H): só na segunda chamada da
    // mesma tentativa, e dentro dos tetos dele.
    let alocacao = match registro.relay.decidir(chamado, origem) {
        relay_de_quem_hospeda::Decisao::DeSempre => None,
        relay_de_quem_hospeda::Decisao::ComAlocacao(alocacao) => Some(alocacao),
        relay_de_quem_hospeda::Decisao::Esperar => return Some(0),
        relay_de_quem_hospeda::Decisao::Alocar(fonte) => {
            tokio::spawn(relay_de_quem_hospeda::alocar_e_atender(
                relay_de_quem_hospeda::AtenderDepois {
                    ponta: ponta.clone(),
                    origem,
                    chamado: chamado.clone(),
                    atende,
                    relay: registro.relay.clone(),
                    fonte,
                },
            ));
            return Some(0);
        }
    };
    let furados =
        relay_de_quem_hospeda::responder(ponta, origem, chamado, &atende, alocacao.as_ref());
    tracing::info!(
        furados,
        descartados,
        com_relay = alocacao.is_some(),
        "degrau 4: alguém está ligando por aqui; furando e atendendo"
    );
    Some(furados)
}

/// O laço que mantém o degrau 4 de pé enquanto o servidor estiver no ar:
/// reaviva o registro a cada [`REAVIVAR`] e atende os `CHAMADO`s.
///
/// O primeiro tique sai na hora, de propósito: o `interval` completa o
/// primeiro `tick` imediatamente, e o quarto fica sabendo de novo logo depois
/// da subida.
async fn atender(
    ponta: Ponta,
    mut caixa: tokio::sync::OwnedMutexGuard<tokio::sync::mpsc::Receiver<(SocketAddr, Vec<u8>)>>,
    ponto: SocketAddr,
    mut registro: Registro,
) {
    let mut relogio = tokio::time::interval(REAVIVAR);
    let mut chamados = VecDeque::new();
    let mut repasses = VecDeque::new();
    let mut consultas = VecDeque::new();
    let mut no_quarto = RegistroNoQuarto::default();
    loop {
        tokio::select! {
            _ = relogio.tick() => {
                registro.relay.somar_o_uso();
                registro.no_tique();
                no_quarto.anotar(ponto, registrar(&ponta, ponto, &mut registro));
            }
            recebido = caixa.recv() => {
                let Some((origem, bytes)) = recebido else { break };
                // A ponte de um amigo fala direto com a sala, de qualquer
                // origem: quem pede é conferido pela assinatura e pela lista
                // de amigos, não pelo IP.
                if seele_proto::repasse_de_amigo::e_pedido(&bytes) {
                    atender_repasse(&ponta, origem, &bytes, &registro, &mut repasses);
                    continue;
                }
                if !e_do_ponto(origem, ponto) {
                    tracing::debug!(%origem, "ENC/3 de fora do ponto de encontro; ignorado");
                    continue;
                }
                if let Some(outro) = encontro::aparelho::ler_outro(&bytes) {
                    registro.ouviu_outro(&outro);
                    continue;
                }
                if let Some(consultado) = encontro::aceite::ler_consultado(&bytes) {
                    atender_consulta(&ponta, ponto, consultado, &registro, &mut consultas);
                    continue;
                }
                let Some(resposta) = encontro::ler_resposta3(&bytes) else { continue };
                if let Resposta3::Chamado(chamado) = &resposta {
                    let _ = atender_chamado(&ponta, origem, chamado, &registro, &mut chamados);
                    continue;
                }
                if registro.ouviu(&resposta) {
                    no_quarto.anotar(ponto, registrar(&ponta, ponto, &mut registro));
                }
            }
        }
    }
}

#[cfg(test)]
#[allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "num teste, o pânico é o relatório"
)]
pub(crate) mod testes {
    use super::*;
    use crate::alcance::{Escuta, Pilha};
    use seele_proto::encontro::{Pedido3, PORTA_PADRAO};
    use std::net::Ipv6Addr;

    const IMPRESSAO: &str = "3cbcfb0212da738f89c156de86eb280adee30fd6b907523b898fedcb2b1de5b9";
    const COOKIE: [u8; encontro::BYTES_DO_COOKIE] = [7; encontro::BYTES_DO_COOKIE];

    /// Uma ponta do enlace num socket real: `[::]` de pilha dupla pelo bind
    /// do `seeled` (`alcance::abrir_escuta`), ou 127.0.0.1 onde não há pilha
    /// dupla.
    async fn pelo() -> PeloServidor {
        let ponta = match crate::alcance::abrir_escuta(SocketAddr::from((Ipv6Addr::UNSPECIFIED, 0)))
        {
            Ok((socket, _)) => Ponta::de_socket(socket, None).expect("ponta"),
            Err(_) => Ponta::abrir(SocketAddr::from(([127, 0, 0, 1], 0)), None)
                .await
                .expect("ponta"),
        };
        let enc = Arc::new(tokio::sync::Mutex::new(
            ponta.mensagens_enc().expect("a caixa do ENC/3"),
        ));
        PeloServidor { ponta, enc }
    }

    fn escuta(pelo: &PeloServidor) -> Escuta {
        Escuta::nova(pelo.ponta.local_addr().port(), Pilha::Dupla)
    }

    pub(crate) type Caderno = Arc<std::sync::Mutex<Vec<(Pedido3, SocketAddr)>>>;

    /// Um ponto de teste do ENC/3: a um registro sem o [`COOKIE`] responde
    /// `DESAFIO`; com ele, `MOROU` com o endereço visto, ou o que `recusar`
    /// disser. Anota tudo o que chega, com quem mandou.
    ///
    /// `pub(crate)` para o teste do link curto na hospedagem de verdade
    /// (`hospedagem::o_link_curto`), que precisa de um ponto local.
    pub(crate) async fn ponto_de_teste(
        recusar: Option<encontro::Motivo>,
    ) -> (Arc<tokio::net::UdpSocket>, SocketAddr, Caderno) {
        let (socket, onde, caderno, _) = ponto_de_teste_com_resto(recusar).await;
        (socket, onde, caderno)
    }

    /// O que o ponto de teste recebeu e não é um pedido do ENC/3 de antes (o
    /// `DECIDE`, por exemplo), com quem mandou.
    type Resto = Arc<std::sync::Mutex<Vec<(Vec<u8>, SocketAddr)>>>;

    /// O [`ponto_de_teste`] que guarda também o [`Resto`].
    async fn ponto_de_teste_com_resto(
        recusar: Option<encontro::Motivo>,
    ) -> (Arc<tokio::net::UdpSocket>, SocketAddr, Caderno, Resto) {
        let socket = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        servir_o_ponto_de_teste(socket, recusar)
    }

    /// O corpo do [`ponto_de_teste`], num socket já ligado: o teste do
    /// anúncio sobe o ponto numa porta que antes ficou calada.
    fn servir_o_ponto_de_teste(
        socket: tokio::net::UdpSocket,
        recusar: Option<encontro::Motivo>,
    ) -> (Arc<tokio::net::UdpSocket>, SocketAddr, Caderno, Resto) {
        let resto: Resto = Arc::default();
        let sobra = Arc::clone(&resto);
        let socket = Arc::new(socket);
        let onde = socket.local_addr().unwrap();
        let caderno: Caderno = Arc::new(std::sync::Mutex::new(Vec::new()));
        let anotador = Arc::clone(&caderno);
        let servico = Arc::clone(&socket);
        tokio::spawn(async move {
            let mut balde = [0_u8; encontro::TAMANHO3 + 1];
            while let Ok((lidos, de)) = servico.recv_from(&mut balde).await {
                let Some(pedido) = balde.get(..lidos).and_then(encontro::analisar3) else {
                    sobra.lock().unwrap().push((balde[..lidos].to_vec(), de));
                    continue;
                };
                anotador.lock().unwrap().push((pedido.clone(), de));
                let (marca, cookie) = match &pedido {
                    Pedido3::Mora3 { marca, cookie } => (marca.clone(), *cookie),
                    Pedido3::Moro3(moro) => (moro.marca.clone(), moro.cookie),
                    _ => continue,
                };
                let resposta = match (cookie, recusar) {
                    (Some(c), None) if c == COOKIE => encontro::Resposta3::Morou {
                        marca,
                        endereco: de,
                        cookie: COOKIE,
                    },
                    (Some(c), Some(motivo)) if c == COOKIE => encontro::Resposta3::Recusa {
                        marca,
                        motivo,
                        agora: 0,
                    },
                    _ => encontro::Resposta3::Desafio {
                        marca,
                        cookie: COOKIE,
                    },
                };
                let _ = servico.send_to(&encontro::resposta3(&resposta), de).await;
            }
        });
        (socket, onde, caderno, resto)
    }

    /// O endereço como o socket do ponto o vê, em forma canônica.
    fn canonico(endereco: SocketAddr) -> SocketAddr {
        SocketAddr::new(endereco.ip().to_canonical(), endereco.port())
    }

    #[test]
    fn a_espera_do_anuncio_dobra_ate_cinco_minutos() {
        let esperas: Vec<u64> = (1..=9).map(|f| espera_do_anuncio(f).as_secs()).collect();
        assert_eq!(esperas, [5, 10, 20, 40, 80, 160, 300, 300, 300]);
        assert_eq!(espera_do_anuncio(0), PRIMEIRA_ESPERA_DO_ANUNCIO);
        assert_eq!(espera_do_anuncio(u32::MAX), MAIOR_ESPERA_DO_ANUNCIO);
    }

    /// **O anúncio insiste** (ADR 0079): um `seeled` que sobe com o ponto
    /// calado não fica sem código até reiniciar. A primeira tentativa esgota o
    /// prazo, a segunda acha o ponto que subiu na mesma porta, e o registro
    /// fica de pé, com as duas marcas pelo `MORA3` e a impressão no `ATENDE`.
    #[tokio::test]
    async fn o_anuncio_insiste_ate_o_ponto_responder() {
        let pelo = pelo().await;
        let local = pelo.ponta.local_addr().port();
        // A porta do ponto, calada: ninguém lê o que chega.
        let calado = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let onde = calado.local_addr().unwrap();
        let convocacao =
            Convocacao::para_servidor(pelo.clone(), IMPRESSAO, escuta(&pelo), onde.to_string())
                .unwrap();
        let anuncio = anunciar(convocacao);
        let mut estado = anuncio.estado();

        let falhou = tokio::time::timeout(
            PRAZO * 3,
            estado.wait_for(|e| matches!(e, EstadoDoAnuncio::Tentando { falhas: 1, .. })),
        )
        .await
        .expect("a primeira tentativa não terminou no prazo")
        .unwrap()
        .clone();
        assert_eq!(
            falhou,
            EstadoDoAnuncio::Tentando {
                falhas: 1,
                ultima: Some(FalhaNoEncontro::SemResposta.to_string())
            }
        );

        // O ponto sobe na mesma porta durante a espera.
        drop(calado);
        let socket = tokio::net::UdpSocket::bind(onde).await.unwrap();
        let (ponto, _, caderno, _) = servir_o_ponto_de_teste(socket, None);

        let anunciado = tokio::time::timeout(
            PRIMEIRA_ESPERA_DO_ANUNCIO + PRAZO * 3,
            estado.wait_for(|e| matches!(e, EstadoDoAnuncio::Anunciado { .. })),
        )
        .await
        .expect("o anúncio não insistiu")
        .unwrap()
        .clone();
        let EstadoDoAnuncio::Anunciado { publico } = anunciado else {
            unreachable!()
        };
        assert_eq!(
            publico.port(),
            local,
            "o público não é o do socket do servidor"
        );

        // De pé: um CHAMADO é atendido com a impressão do certificado longo.
        let marcas = Marcas::do_servidor(IMPRESSAO).unwrap();
        chamar(&ponto, publico, &chamado(marcas.escuta(), 7, Vec::new())).await;
        let ate = tokio::time::Instant::now() + Duration::from_secs(2);
        while atendes(&caderno).is_empty() && tokio::time::Instant::now() < ate {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let atende = atendes(&caderno)
            .pop()
            .expect("o anunciado não atendeu o CHAMADO");
        assert_eq!(
            atende.impressao,
            seele_proto::codigo_do_servidor::impressao_de_hex(IMPRESSAO),
            "o ATENDE do anunciado não disse a impressão do certificado longo"
        );

        // Parar larga o encontro e devolve a caixa do ENC/3.
        anuncio.parar();
        let ate = tokio::time::Instant::now() + Duration::from_secs(1);
        while pelo.enc.try_lock().is_err() && tokio::time::Instant::now() < ate {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(
            pelo.enc.try_lock().is_ok(),
            "parar o anúncio não largou a caixa do ENC/3"
        );
    }

    #[tokio::test]
    async fn o_anuncio_desiste_do_ponto_aposentado() {
        let pelo = pelo().await;
        let aposentado = format!("{}:8384", seele_proto::encontro::PONTOS_LEGADOS[0]);
        let convocacao =
            Convocacao::para_servidor(pelo.clone(), IMPRESSAO, escuta(&pelo), aposentado).unwrap();
        let anuncio = anunciar(convocacao);
        let mut estado = anuncio.estado();
        let fim = tokio::time::timeout(
            Duration::from_secs(2),
            estado.wait_for(|e| matches!(e, EstadoDoAnuncio::Desistiu(_))),
        )
        .await
        .expect("o anúncio não desistiu do ponto aposentado")
        .unwrap()
        .clone();
        assert_eq!(
            fim,
            EstadoDoAnuncio::Desistiu(FalhaNoEncontro::DominioDescontinuado.to_string())
        );
    }

    #[tokio::test]
    async fn o_registro_sai_nas_duas_marcas_e_repete_com_o_cookie_do_desafio() {
        let pelo = pelo().await;
        let local = pelo.ponta.local_addr().port();
        let (_ponto, onde, caderno) = ponto_de_teste(None).await;
        let convocacao =
            Convocacao::para_servidor(pelo.clone(), IMPRESSAO, escuta(&pelo), onde.to_string())
                .unwrap();
        let aberto = abrir(&convocacao).await.expect("o degrau 4 abriu");
        assert_eq!(
            aberto.publico().port(),
            local,
            "o público não é o do socket do servidor"
        );
        assert!(aberto.publico().ip().to_canonical().is_loopback());

        let anotados = caderno.lock().unwrap().clone();
        let marcas = Marcas::do_servidor(IMPRESSAO).unwrap();
        for marca in [marcas.escuta(), marcas.servidor()] {
            assert!(
                anotados.iter().any(|(p, _)| *p
                    == Pedido3::Mora3 {
                        marca: marca.clone(),
                        cookie: None
                    }),
                "o primeiro MORA3 de {marca} não saiu: {anotados:?}"
            );
            assert!(
                anotados.iter().any(|(p, _)| *p
                    == Pedido3::Mora3 {
                        marca: marca.clone(),
                        cookie: Some(COOKIE)
                    }),
                "o MORA3 de {marca} não repetiu com o cookie do DESAFIO: {anotados:?}"
            );
        }
        // **Só o ENC/3** sai daqui: nenhum ENC/1 nem ENC/2 (D6).
        assert!(anotados
            .iter()
            .all(|(p, _)| matches!(p, Pedido3::Mora3 { .. })));
        // E tudo saiu do socket do servidor, e não de uma escuta própria.
        assert!(anotados.iter().all(|(_, de)| de.port() == local));
    }

    /// Manda um `CHAMADO` do ponto de teste para o anfitrião.
    async fn chamar(ponto: &tokio::net::UdpSocket, para: SocketAddr, chamado: &encontro::Chamado) {
        let destino = canonico(para);
        let resposta = encontro::Resposta3::Chamado(chamado.clone());
        ponto
            .send_to(&encontro::resposta3(&resposta), destino)
            .await
            .unwrap();
    }

    fn chamado(escuta: &Marca, id: u8, candidatos: Vec<SocketAddr>) -> encontro::Chamado {
        encontro::Chamado {
            escuta: escuta.clone(),
            id: [id; encontro::BYTES_DO_ID],
            credencial: encontro::Credencial::nova(&"U".repeat(32)).unwrap(),
            candidatos,
        }
    }

    /// Os `ATENDE` que o ponto de teste anotou.
    fn atendes(caderno: &Caderno) -> Vec<encontro::Atende> {
        caderno
            .lock()
            .unwrap()
            .iter()
            .filter_map(|(p, _)| match p {
                Pedido3::Atende(a) => Some(a.clone()),
                _ => None,
            })
            .collect()
    }

    /// Conta as Binding Indications (20 B, tipo 0x0011) que chegam a `alvo`.
    async fn contar_indicacoes(alvo: &tokio::net::UdpSocket, por: Duration) -> usize {
        let mut contadas = 0;
        let mut balde = [0_u8; 64];
        let ate = tokio::time::Instant::now() + por;
        while let Ok(Ok((lidos, _))) =
            tokio::time::timeout_at(ate, alvo.recv_from(&mut balde)).await
        {
            if lidos == 20 && balde[0] == 0x00 && balde[1] == 0x11 {
                contadas += 1;
            }
        }
        contadas
    }

    #[tokio::test]
    async fn um_chamado_fura_os_candidatos_que_servem_e_atende_com_o_publico() {
        let pelo = pelo().await;
        let (ponto, onde, caderno) = ponto_de_teste(None).await;
        let convocacao =
            Convocacao::para_servidor(pelo.clone(), IMPRESSAO, escuta(&pelo), onde.to_string())
                .unwrap();
        let aberto = abrir(&convocacao).await.unwrap();
        let alvo = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let candidato = alvo.local_addr().unwrap();
        let marcas = Marcas::do_servidor(IMPRESSAO).unwrap();
        chamar(
            &ponto,
            aberto.publico(),
            &chamado(marcas.escuta(), 1, vec![candidato]),
        )
        .await;

        let indicacoes = contar_indicacoes(&alvo, Duration::from_millis(1500)).await;
        assert!(
            (1..=seele_enlace::INDICACOES_POR_CANDIDATO).contains(&indicacoes),
            "o furo mandou {indicacoes} Indications ao candidato (teto de {} por CHAMADO); \
             atendes {:?}; contadores {:?}",
            seele_enlace::INDICACOES_POR_CANDIDATO,
            atendes(&caderno),
            pelo.ponta.contadores()
        );
        let atendidos = atendes(&caderno);
        assert_eq!(atendidos.len(), 1, "{atendidos:?}");
        assert_eq!(atendidos[0].id, [1; encontro::BYTES_DO_ID]);
        assert_eq!(atendidos[0].endereco, aberto.publico());
        assert_eq!(&atendidos[0].escuta, marcas.escuta());
    }

    /// **Um candidato que não serve é descartado aqui, e não só no ponto**
    /// (R2). Pelo fio ele nem chega: o `CHAMADO` com um candidato fora da forma
    /// canônica cala no `ler_resposta3`. Este teste entrega o chamado direto,
    /// como um ponto que deixasse passar o faria.
    #[tokio::test]
    async fn um_candidato_que_nao_serve_e_descartado_pelo_anfitriao() {
        let pelo = pelo().await;
        let convocacao =
            Convocacao::para_servidor(pelo.clone(), IMPRESSAO, escuta(&pelo), "127.0.0.1:9")
                .unwrap();
        let mut registro = Registro::novo(&convocacao);
        registro.publico = Some(SocketAddr::from(([198, 51, 100, 7], 8383)));
        let alvo = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let bom = alvo.local_addr().unwrap();
        let ruins = [
            SocketAddr::from(([127, 0, 0, 1], 80)),
            SocketAddr::from(([0, 0, 0, 0], 4000)),
            SocketAddr::from(([224, 0, 0, 1], 4000)),
        ];
        let mut candidatos = ruins.to_vec();
        candidatos.push(bom);
        let mut chamados = VecDeque::new();
        let origem = SocketAddr::from(([127, 0, 0, 1], 9));
        let furados = atender_chamado(
            &pelo.ponta,
            origem,
            &chamado(convocacao.marcas.escuta(), 9, candidatos),
            &registro,
            &mut chamados,
        );
        assert_eq!(
            furados,
            Some(1),
            "o anfitrião furou candidatos que não servem"
        );
        assert!(contar_indicacoes(&alvo, Duration::from_millis(1200)).await >= 1);
        // Só candidatos ruins: nenhum furo, e o ATENDE ainda sai (ele vai ao
        // ponto, e não a um terceiro).
        let so_ruins = atender_chamado(
            &pelo.ponta,
            origem,
            &chamado(convocacao.marcas.escuta(), 10, ruins.to_vec()),
            &registro,
            &mut chamados,
        );
        assert_eq!(so_ruins, Some(0));
    }

    #[tokio::test]
    async fn um_chamado_de_outra_escuta_ou_de_fora_do_ponto_nao_fura_nem_atende() {
        let pelo = pelo().await;
        let (ponto, onde, caderno) = ponto_de_teste(None).await;
        let convocacao =
            Convocacao::para_servidor(pelo.clone(), IMPRESSAO, escuta(&pelo), onde.to_string())
                .unwrap();
        let aberto = abrir(&convocacao).await.unwrap();
        let alvo = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let candidato = alvo.local_addr().unwrap();

        // Outra escuta, vindo do ponto.
        let outra = Marca::nova("outraescuta").unwrap();
        chamar(
            &ponto,
            aberto.publico(),
            &chamado(&outra, 2, vec![candidato]),
        )
        .await;
        // A marca certa, vinda de fora do ponto (::1, outro endereço).
        let marcas = Marcas::do_servidor(IMPRESSAO).unwrap();
        if let Ok(estranho) = tokio::net::UdpSocket::bind("[::1]:0").await {
            let destino = SocketAddr::from((Ipv6Addr::LOCALHOST, aberto.publico().port()));
            let resposta =
                encontro::Resposta3::Chamado(chamado(marcas.escuta(), 3, vec![candidato]));
            let _ = estranho
                .send_to(&encontro::resposta3(&resposta), destino)
                .await;
        }
        assert_eq!(
            contar_indicacoes(&alvo, Duration::from_millis(800)).await,
            0
        );
        assert!(atendes(&caderno).is_empty(), "{:?}", atendes(&caderno));
    }

    #[tokio::test]
    async fn o_teto_de_chamados_por_minuto_cala_o_excedente() {
        let pelo = pelo().await;
        let (ponto, onde, caderno) = ponto_de_teste(None).await;
        let convocacao =
            Convocacao::para_servidor(pelo.clone(), IMPRESSAO, escuta(&pelo), onde.to_string())
                .unwrap();
        let aberto = abrir(&convocacao).await.unwrap();
        let marcas = Marcas::do_servidor(IMPRESSAO).unwrap();
        for id in 0..u8::try_from(CHAMADOS_POR_MINUTO + 5).unwrap() {
            chamar(
                &ponto,
                aberto.publico(),
                &chamado(marcas.escuta(), id, Vec::new()),
            )
            .await;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(
            atendes(&caderno).len(),
            CHAMADOS_POR_MINUTO,
            "o anfitrião atendeu além do teto de chamados por minuto (R2)"
        );
    }

    #[tokio::test]
    async fn um_ponto_de_encontro_que_nao_existe_nao_segura_ninguem() {
        // Um endereço de documentação (RFC 5737): aceita o envio e nunca
        // responde.
        let pelo = pelo().await;
        let convocacao =
            Convocacao::para_servidor(pelo.clone(), IMPRESSAO, escuta(&pelo), "192.0.2.1:8384")
                .unwrap();
        let comeco = std::time::Instant::now();
        let falha = abrir(&convocacao)
            .await
            .expect_err("um buraco negro respondeu");
        assert_eq!(falha, FalhaNoEncontro::SemResposta);
        assert!(comeco.elapsed() < PRAZO + Duration::from_millis(500));
        // E a caixa volta: um encontro novo no mesmo socket abre.
        assert!(pelo.enc.try_lock().is_ok(), "a caixa do ENC/3 ficou presa");
    }

    #[tokio::test]
    async fn a_recusa_do_ponto_e_dita_com_o_motivo() {
        let pelo = pelo().await;
        let (_ponto, onde, _caderno) = ponto_de_teste(Some(encontro::Motivo::Cheio)).await;
        let convocacao =
            Convocacao::para_servidor(pelo.clone(), IMPRESSAO, escuta(&pelo), onde.to_string())
                .unwrap();
        assert_eq!(
            abrir(&convocacao).await.unwrap_err(),
            FalhaNoEncontro::Recusado(encontro::Motivo::Cheio)
        );
    }

    #[tokio::test]
    async fn a_sala_registra_moro3_assinado_e_o_estado_diz_registrado() {
        let pelo = pelo().await;
        let (_ponto, onde, caderno) = ponto_de_teste(None).await;
        let chave = ed25519_dalek::SigningKey::from_bytes(&[42; 32]);
        let publica = chave.verifying_key();
        let convocacao =
            Convocacao::para_sala(pelo.clone(), escuta(&pelo), chave, onde.to_string());
        assert!(convocacao.assinada());
        let aberto = abrir(&convocacao).await.unwrap();
        assert_eq!(
            *aberto.registro().unwrap().borrow(),
            EstadoDoRegistro::Registrado
        );
        let anotados = caderno.lock().unwrap().clone();
        let moros: Vec<_> = anotados
            .iter()
            .filter_map(|(p, _)| match p {
                Pedido3::Moro3(m) => Some(m.clone()),
                _ => None,
            })
            .collect();
        assert!(!moros.is_empty());
        for moro in moros {
            assert_eq!(moro.chave, publica.to_bytes());
            let mensagem =
                encontro::mensagem_do_moro3(&moro.marca, &moro.chave, moro.carimbo, &moro.dicas);
            publica
                .verify_strict(
                    &mensagem,
                    &ed25519_dalek::Signature::from_bytes(&moro.assinatura),
                )
                .expect("o MORO3 não confere com o rótulo do ENC/3");
        }
        assert!(
            anotados
                .iter()
                .all(|(p, _)| !matches!(p, Pedido3::Mora3 { .. })),
            "a sala registrou sem assinatura"
        );
    }

    /// **A sala diz a impressão DTLS dela no `ATENDE`, e o servidor guardado
    /// diz a do certificado longo dele** (ADR 0068 e ADR 0069). É por ela que o
    /// navegador fecha o DTLS com a sala, cujo certificado é efêmero, e que
    /// quem chega só com o código de um servidor confere contra o código. Até
    /// o ADR 0069 este teste afirmava que o servidor guardado não a dizia.
    #[tokio::test]
    async fn a_sala_e_o_servidor_guardado_dizem_cada_um_a_sua_impressao_no_atende() {
        const DTLS: [u8; 32] = [0x5A; 32];
        let alvo = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let candidato = alvo.local_addr().unwrap();

        // A sala, com a impressão que a hospedagem lhe dá.
        let pelo_da_sala = pelo().await;
        let (ponto, onde, caderno) = ponto_de_teste(None).await;
        let chave = ed25519_dalek::SigningKey::from_bytes(&[42; 32]);
        let convocacao = Convocacao::para_sala(
            pelo_da_sala.clone(),
            escuta(&pelo_da_sala),
            chave,
            onde.to_string(),
        )
        .com_a_impressao_dtls(Some(DTLS));
        let marcas = convocacao.marcas.clone();
        let aberto = abrir(&convocacao).await.unwrap();
        chamar(
            &ponto,
            aberto.publico(),
            &chamado(marcas.escuta(), 1, vec![candidato]),
        )
        .await;
        let _ = contar_indicacoes(&alvo, Duration::from_millis(1500)).await;
        let da_sala = atendes(&caderno);
        assert_eq!(da_sala.len(), 1, "{da_sala:?}");
        assert_eq!(
            da_sala[0].impressao,
            Some(DTLS),
            "a sala atendeu sem dizer a impressão DTLS: o navegador não fecha o DTLS com ela"
        );

        // O servidor guardado diz a dele, a do `fp=`, mesmo que alguém lhe dê
        // outra: a impressão de um servidor não se troca.
        let pelo_do_guardado = pelo().await;
        let (ponto, onde, caderno) = ponto_de_teste(None).await;
        let convocacao = Convocacao::para_servidor(
            pelo_do_guardado.clone(),
            IMPRESSAO,
            escuta(&pelo_do_guardado),
            onde.to_string(),
        )
        .unwrap()
        .com_a_impressao_dtls(Some(DTLS));
        let aberto = abrir(&convocacao).await.unwrap();
        let marcas = Marcas::do_servidor(IMPRESSAO).unwrap();
        chamar(
            &ponto,
            aberto.publico(),
            &chamado(marcas.escuta(), 2, vec![candidato]),
        )
        .await;
        let _ = contar_indicacoes(&alvo, Duration::from_millis(1500)).await;
        let do_guardado = atendes(&caderno);
        assert_eq!(do_guardado.len(), 1, "{do_guardado:?}");
        assert!(do_guardado[0].impressao.is_some());
        assert_eq!(
            do_guardado[0].impressao,
            seele_proto::codigo_do_servidor::impressao_de_hex(IMPRESSAO),
            "o servidor guardado não disse a impressão do certificado dele no ATENDE: quem \
             chega só com o código não tem contra o que fechar o DTLS"
        );
    }

    #[test]
    fn configuracao_aposentada_e_recusada_sem_resolver_o_nome() {
        for host in [
            "encontro.seele.app.br",
            "ENCONTRO.Seele.App.BR.",
            "encontro.seele.app.br:9456",
        ] {
            assert_eq!(
                validar_ponto_configurado(host),
                Err(FalhaNoEncontro::DominioDescontinuado)
            );
        }
        for host in [
            PONTO_PADRAO,
            "encontro.seele.app.br.exemplo",
            "xencontro.seele.app.br",
            "127.0.0.1:9456",
        ] {
            assert_eq!(validar_ponto_configurado(host), Ok(()));
        }
        let erro = FalhaNoEncontro::DominioDescontinuado.to_string();
        assert!(erro.contains(VARIAVEL));
        assert!(erro.contains(PONTO_PADRAO));
    }

    #[tokio::test]
    async fn configuracao_aposentada_nao_abre_registro_nem_bilhete() {
        let pelo = pelo().await;
        let convocacao = Convocacao::para_servidor(
            pelo.clone(),
            IMPRESSAO,
            escuta(&pelo),
            "encontro.seele.app.br",
        )
        .unwrap();
        assert!(matches!(
            abrir(&convocacao).await,
            Err(FalhaNoEncontro::DominioDescontinuado)
        ));
        assert!(pelo.enc.try_lock().is_ok());
    }

    #[tokio::test]
    async fn o_ponto_do_ambiente_segue_a_regra_do_ponto_do_link() {
        let ate = tokio::time::Instant::now() + PRAZO;
        assert_eq!(
            super::resolver("127.0.0.1", ate).await,
            Ok(vec![SocketAddr::from(([127, 0, 0, 1], PORTA_PADRAO))]),
        );
        for torto in ["tem espaço", ""] {
            assert_eq!(
                super::resolver(torto, ate).await,
                Err(FalhaNoEncontro::NaoResolve(torto.to_owned())),
            );
        }
    }

    #[test]
    fn a_rede_do_padrao_existe_e_e_ipv4() {
        let escolhido = super::rede_do_padrao();
        assert!(
            escolhido.is_some_and(|alvo| alvo.is_ipv4()),
            "{escolhido:?}"
        );
    }

    #[tokio::test]
    async fn o_recuo_nunca_atravessa_o_ponto_que_outra_pessoa_escolheu() {
        let ate = tokio::time::Instant::now() + super::PRAZO;
        assert!(super::resolver("encontro.invalido.invalid:8384", ate)
            .await
            .is_err());
    }

    #[test]
    fn o_ponto_padrao_que_nao_resolve_nao_culpa_a_maquina_de_quem_hospeda() {
        let nosso = FalhaNoEncontro::NaoResolve(PONTO_PADRAO.to_owned()).to_string();
        assert!(!nosso.contains("está sem DNS"), "{nosso}");
        assert!(nosso.contains("não está no ar"), "{nosso}");
        assert!(!nosso.contains(VARIAVEL), "{nosso}");
        let dela = FalhaNoEncontro::NaoResolve("encontro.davi.exemplo".to_owned()).to_string();
        assert!(dela.contains("esta máquina"), "{dela}");
    }

    #[tokio::test]
    async fn as_marcas_saem_da_impressao_digital_e_nada_mais() {
        let pelo = pelo().await;
        let convocacao =
            Convocacao::para_servidor(pelo.clone(), IMPRESSAO, escuta(&pelo), PONTO_PADRAO)
                .unwrap();
        assert_eq!(convocacao.marcas, Marcas::do_servidor(IMPRESSAO).unwrap());
        assert!(!convocacao.assinada());
        assert!(
            Convocacao::para_servidor(pelo.clone(), "curto", escuta(&pelo), PONTO_PADRAO).is_none()
        );
    }

    #[tokio::test]
    async fn desligar_o_degrau_4_e_uma_variavel_de_ambiente() {
        let pelo = pelo().await;
        let e = escuta(&pelo);
        let ambiente = crate::ambiente_de_teste::AmbienteDoEncontro::guardar();
        ambiente.pedir("nao");
        assert!(Convocacao::do_ambiente(pelo.clone(), IMPRESSAO, e).is_none());
        ambiente.pedir("");
        assert!(Convocacao::do_ambiente(pelo.clone(), IMPRESSAO, e).is_none());
        ambiente.pedir("meu.ponto:9000");
        assert_eq!(
            Convocacao::do_ambiente(pelo.clone(), IMPRESSAO, e).map(|c| c.ponto),
            Some("meu.ponto:9000".to_owned())
        );
        ambiente.pedir("nao");
        assert!(Convocacao::com_o_ponto_padrao(pelo.clone(), IMPRESSAO, e).is_none());
        ambiente.tirar();
        assert_eq!(
            Convocacao::com_o_ponto_padrao(pelo.clone(), IMPRESSAO, e).map(|c| c.ponto),
            Some(PONTO_PADRAO.to_owned())
        );
        assert!(
            Convocacao::do_ambiente(pelo, IMPRESSAO, e).is_none(),
            "sem a variável, `do_ambiente` convocou um ponto"
        );
    }

    #[tokio::test]
    async fn o_bilhete_do_link_escreve_a_porta_do_ponto() {
        let aviso = SocketAddr::from(([198, 51, 100, 7], 41234));
        let com = |ponto: &str| Encontro {
            ponto: ponto.to_owned(),
            aviso,
            publico: SocketAddr::from(([198, 51, 100, 7], 8383)),
            tarefa: tokio::spawn(async {}),
            registro: None,
            relay: Arc::default(),
        };
        assert_eq!(com(PONTO_PADRAO).bilhete().ponto, "rendzvous.seele.sh:8384");
        assert_eq!(com("[2001:db8::1]").bilhete().ponto, "[2001:db8::1]:8384");
        assert_eq!(com("meu.ponto:9000").bilhete().ponto, "meu.ponto:9000");
        assert_eq!(com(PONTO_PADRAO).bilhete().aviso, aviso.to_string());
    }

    #[tokio::test]
    #[should_panic(expected = "pego em alcance::encontro::resolver, antes do DNS")]
    async fn resolver_o_ip_da_vps_de_producao_reprova_antes_do_primeiro_pacote() {
        let ate = tokio::time::Instant::now() + PRAZO;
        let _ = super::resolver("216.128.168.216:8384", ate).await;
    }

    #[test]
    fn as_dicas_sao_da_placa_de_rede_local_ipv4_primeiro_e_no_maximo_duas() {
        use crate::alcance::interfaces::{Achado, Origem};
        let achado = |ip: &str, origem| Achado {
            ip: ip.parse().unwrap(),
            mascara: None,
            origem,
        };
        let achados = [
            achado("fd12::5", Origem::Fisica),
            achado("8.8.8.8", Origem::Fisica),
            achado("10.8.0.2", Origem::Tunel),
            achado("192.168.0.10", Origem::Fisica),
            achado("172.17.0.1", Origem::Virtual),
            achado("192.168.1.10", Origem::Fisica),
            achado("192.168.1.11", Origem::Fisica),
        ];
        assert_eq!(
            dicas_desta_maquina(Escuta::nova(8385, Pilha::Dupla), &achados),
            vec![
                SocketAddr::from(([192, 168, 0, 10], 8385)),
                SocketAddr::from(([192, 168, 1, 10], 8385)),
            ],
        );
        assert_eq!(
            dicas_desta_maquina(Escuta::nova(8385, Pilha::SoIpv6), &achados),
            vec![SocketAddr::from((
                "fd12::5".parse::<Ipv6Addr>().unwrap(),
                8385
            ))],
        );
    }

    #[test]
    fn a_janela_de_chamados_fecha_no_teto() {
        let mut chamados = VecDeque::new();
        for _ in 0..CHAMADOS_POR_MINUTO {
            assert!(cabe_mais_um_chamado(&mut chamados));
        }
        assert!(!cabe_mais_um_chamado(&mut chamados));
    }

    // **O aparelho no registro da sala** (conta SEELE, decisão M; parte C3).

    fn um_aparelho() -> Aparelho {
        Aparelho {
            id: [0xA1; seele_proto::encontro::aparelho::BYTES_DO_APARELHO],
            ligou: 1_700_000_000,
        }
    }

    fn moro_da(pedidos: &[Vec<u8>], marca: &Marca) -> (Vec<u8>, encontro::Moro2) {
        pedidos
            .iter()
            .find_map(|bytes| match encontro::analisar3(bytes) {
                Some(Pedido3::Moro3(moro)) if moro.marca == *marca => Some((bytes.clone(), moro)),
                _ => None,
            })
            .expect("o MORO3 desta marca")
    }

    #[tokio::test]
    async fn a_sala_com_aparelho_assina_a_linha_e_so_o_outro_com_prova_cala_o_registro() {
        use seele_proto::encontro::aparelho;
        let pelo = pelo().await;
        let chave = ed25519_dalek::SigningKey::from_bytes(&[42; 32]);
        let publica = chave.verifying_key();
        let convocacao = Convocacao::para_sala(pelo.clone(), escuta(&pelo), chave, "127.0.0.1:9")
            .com_o_aparelho(Some(um_aparelho()));
        let mut registro = Registro::novo(&convocacao);
        let (estado, leitor) = tokio::sync::watch::channel(EstadoDoRegistro::Registrado);
        registro.estado = Some(estado);

        let pedidos = registro.pedidos();
        assert_eq!(pedidos.len(), 2);
        for pedido in &pedidos {
            let Some(Pedido3::Moro3(moro)) = encontro::analisar3(pedido) else {
                panic!("um MORO3");
            };
            let linha = aparelho::aparelho(pedido).expect("a linha do aparelho");
            assert_eq!(linha.aparelho, um_aparelho());
            let mensagem = aparelho::mensagem_do_aparelho(
                &moro.marca,
                &moro.chave,
                moro.carimbo,
                &linha.aparelho,
            );
            publica
                .verify_strict(
                    &mensagem,
                    &ed25519_dalek::Signature::from_bytes(&linha.assinatura),
                )
                .expect("a linha do aparelho não confere");
        }

        // Um OUTRO forjado (sem a prova) não cala nada.
        let servidor = registro.marcas.servidor().clone();
        let outro = |prova| aparelho::Outro {
            marca: servidor.clone(),
            aparelho: [0xB2; 8],
            prova,
        };
        assert!(!registro.ouviu_outro(&outro([0; aparelho::BYTES_DA_PROVA])));
        assert_eq!(*leitor.borrow(), EstadoDoRegistro::Registrado);

        // O de verdade, com a prova do último MORO3: para de disputar.
        let (_, ultimo) = moro_da(&registro.pedidos(), &servidor);
        assert!(registro.ouviu_outro(&outro(aparelho::prova(&ultimo.assinatura))));
        assert_eq!(
            *leitor.borrow(),
            EstadoDoRegistro::OutroAparelho {
                aparelho: [0xB2; 8]
            }
        );
        assert!(
            registro.pedidos().is_empty(),
            "o aparelho que perdeu não disputa"
        );
    }

    #[tokio::test]
    async fn sem_aparelho_o_registro_e_o_de_sempre() {
        let pelo = pelo().await;
        let chave = ed25519_dalek::SigningKey::from_bytes(&[42; 32]);
        let convocacao = Convocacao::para_sala(pelo.clone(), escuta(&pelo), chave, "127.0.0.1:9");
        let mut registro = Registro::novo(&convocacao);
        for pedido in registro.pedidos() {
            assert_eq!(seele_proto::encontro::aparelho::aparelho(&pedido), None);
        }
    }

    #[test]
    fn com_duas_dicas_ipv6_longas_a_linha_vai_com_uma_dica_so() {
        let chave = ed25519_dalek::SigningKey::from_bytes(&[42; 32]);
        let assinante = Assinante::novo(chave).com_o_aparelho(Some(um_aparelho()));
        let marca = assinante.marcas().servidor().clone();
        let dicas: Vec<SocketAddr> = vec![
            "[fd12:3456:789a:bcde:f012:3456:789a:bcde]:65535"
                .parse()
                .unwrap(),
            "[fd12:3456:789a:bcde:f012:3456:789a:bcdf]:65535"
                .parse()
                .unwrap(),
        ];
        let (bytes, _) = assinante.moro3(&marca, 1_700_000_100, dicas, Some(COOKIE));
        let Some(Pedido3::Moro3(moro)) = encontro::analisar3(&bytes) else {
            panic!("um MORO3");
        };
        assert_eq!(moro.dicas.len(), 1, "uma dica só, para a linha caber");
        assert!(seele_proto::encontro::aparelho::aparelho(&bytes).is_some());
        // E sem aparelho, as duas dicas vão como sempre.
        let sem = Assinante::novo(ed25519_dalek::SigningKey::from_bytes(&[42; 32]));
        let dicas2 = vec![
            "[fd12:3456:789a:bcde:f012:3456:789a:bcde]:65535"
                .parse()
                .unwrap(),
            "[fd12:3456:789a:bcde:f012:3456:789a:bcdf]:65535"
                .parse()
                .unwrap(),
        ];
        let (bytes, _) = sem.moro3(&marca, 1_700_000_100, dicas2, Some(COOKIE));
        let Some(Pedido3::Moro3(moro)) = encontro::analisar3(&bytes) else {
            panic!("um MORO3");
        };
        assert_eq!(moro.dicas.len(), 2);
    }

    #[tokio::test]
    async fn o_outro_do_ponto_chega_a_sala_no_ar_e_o_estado_diz() {
        use seele_proto::encontro::aparelho;
        let pelo = pelo().await;
        let (ponto, onde, caderno) = ponto_de_teste(None).await;
        let chave = ed25519_dalek::SigningKey::from_bytes(&[42; 32]);
        let convocacao =
            Convocacao::para_sala(pelo.clone(), escuta(&pelo), chave, onde.to_string())
                .com_o_aparelho(Some(um_aparelho()));
        let servidor = convocacao.marcas.servidor().clone();
        let aberto = abrir(&convocacao).await.unwrap();
        let mut registro = aberto.registro().unwrap();
        let ultimo = caderno
            .lock()
            .unwrap()
            .iter()
            .rev()
            .find_map(|(p, _)| match p {
                Pedido3::Moro3(m) if m.marca == servidor => Some(m.clone()),
                _ => None,
            })
            .unwrap();
        let resposta = aparelho::outro(&aparelho::Outro {
            marca: servidor,
            aparelho: [0xC3; 8],
            prova: aparelho::prova(&ultimo.assinatura),
        });
        ponto.send_to(&resposta, aberto.publico()).await.unwrap();
        tokio::time::timeout(
            Duration::from_secs(3),
            registro.wait_for(|e| matches!(e, EstadoDoRegistro::OutroAparelho { .. })),
        )
        .await
        .expect("o OUTRO não chegou ao estado")
        .unwrap();
    }

    /// Uma sala com quem atenda a ponte de um amigo e o aceite.
    async fn sala_com(
        atencoes: AtencoesDaSala,
    ) -> (
        Encontro,
        Arc<tokio::net::UdpSocket>,
        Resto,
        ed25519_dalek::SigningKey,
    ) {
        let pelo = pelo().await;
        let (ponto, onde, _caderno, resto) = ponto_de_teste_com_resto(None).await;
        let chave = ed25519_dalek::SigningKey::from_bytes(&[42; 32]);
        let convocacao =
            Convocacao::para_sala(pelo.clone(), escuta(&pelo), chave.clone(), onde.to_string())
                .com_atencoes(atencoes);
        let aberto = abrir(&convocacao).await.unwrap();
        (aberto, ponto, resto, chave)
    }

    /// **A sala entrega o pedido da ponte de um amigo, de qualquer origem, a
    /// quem embute, e devolve a resposta**, nunca maior que o pedido (desenho
    /// de alcance, §3).
    #[tokio::test]
    async fn o_pedido_da_ponte_chega_a_quem_embute_e_a_resposta_volta() {
        use seele_proto::repasse_de_amigo::{MAGIA, TAMANHO_DA_RESPOSTA, TAMANHO_DO_PEDIDO};
        let vistos = Arc::new(std::sync::Mutex::new(Vec::new()));
        let anotar = Arc::clone(&vistos);
        let atencoes = AtencoesDaSala {
            repasse: Some(Arc::new(move |origem, bytes: &[u8]| {
                anotar.lock().unwrap().push(origem);
                // O primeiro byte depois da magia diz o que responder.
                match bytes[MAGIA.len()] {
                    1 => Some(vec![b'S'; TAMANHO_DA_RESPOSTA]),
                    2 => Some(vec![b'S'; TAMANHO_DO_PEDIDO + 1]),
                    _ => None,
                }
            })),
            aceite: None,
        };
        let (aberto, _ponto, _, _) = sala_com(atencoes).await;
        let quem = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let mut pedido = vec![0_u8; TAMANHO_DO_PEDIDO];
        pedido[..MAGIA.len()].copy_from_slice(MAGIA);

        for (tipo, deve_voltar) in [(1_u8, true), (2, false), (3, false)] {
            pedido[MAGIA.len()] = tipo;
            quem.send_to(&pedido, canonico(aberto.publico()))
                .await
                .unwrap();
            let mut balde = [0_u8; 1024];
            let lido =
                tokio::time::timeout(Duration::from_millis(500), quem.recv_from(&mut balde)).await;
            match lido {
                Ok(Ok((lidos, _))) => {
                    assert!(deve_voltar, "tipo {tipo}: voltou o que não devia");
                    assert_eq!(lidos, TAMANHO_DA_RESPOSTA);
                }
                _ => assert!(!deve_voltar, "tipo {tipo}: a resposta não voltou"),
            }
        }
        let vistos = vistos.lock().unwrap();
        assert_eq!(vistos.len(), 3);
        assert!(vistos
            .iter()
            .all(|origem| origem.port() == quem.local_addr().unwrap().port()));
    }

    /// Sem quem atenda, o pedido da ponte é largado em silêncio.
    #[tokio::test]
    async fn sem_quem_atenda_o_pedido_da_ponte_cala() {
        use seele_proto::repasse_de_amigo::{MAGIA, TAMANHO_DO_PEDIDO};
        let (aberto, _ponto, _, _) = sala_com(AtencoesDaSala::default()).await;
        let quem = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let mut pedido = vec![0_u8; TAMANHO_DO_PEDIDO];
        pedido[..MAGIA.len()].copy_from_slice(MAGIA);
        quem.send_to(&pedido, canonico(aberto.publico()))
            .await
            .unwrap();
        let mut balde = [0_u8; 1024];
        assert!(
            tokio::time::timeout(Duration::from_millis(400), quem.recv_from(&mut balde))
                .await
                .is_err()
        );
    }

    /// **O aceite da ponte**: o `CONSULTADO` que o ponto repassa abre com a
    /// chave da sala, quem embute decide, e o `DECIDE` volta ao ponto com a
    /// decisão que só quem pediu abre (desenho de alcance, decisão 7).
    #[tokio::test]
    async fn a_consulta_do_ponto_vira_pergunta_e_a_decisao_volta_selada() {
        use encontro::aceite::{self, Decisao, PedidoDeAceite};
        let perguntas = Arc::new(std::sync::Mutex::new(Vec::new()));
        let anotar = Arc::clone(&perguntas);
        let atencoes = AtencoesDaSala {
            repasse: None,
            aceite: Some(Arc::new(move |pedido: PedidoDeAceite| {
                anotar.lock().unwrap().push(pedido.clone());
                let decisao = if pedido.quem_repassa == "Maria" {
                    Decisao::Aceito
                } else {
                    Decisao::Recusado
                };
                Box::pin(async move { decisao })
            })),
        };
        let (aberto, ponto, resto, chave) = sala_com(atencoes).await;
        let marcas = Assinante::novo(chave.clone()).marcas();

        for (id, repassa, esperada) in [
            (1_u8, "Maria", Decisao::Aceito),
            (2, "Zé", Decisao::Recusado),
        ] {
            let pedido = PedidoDeAceite {
                quem_liga: "Alexandre".to_owned(),
                quem_repassa: repassa.to_owned(),
            };
            let (envelope, volta) =
                aceite::selar_pedido(&chave.verifying_key().to_bytes(), [id; 32], &pedido).unwrap();
            let consultado = aceite::consultado(&aceite::Consultado {
                escuta: marcas.escuta().clone(),
                id: [id; encontro::BYTES_DO_ID],
                envelope,
            });
            ponto
                .send_to(&consultado, canonico(aberto.publico()))
                .await
                .unwrap();
            let ate = tokio::time::Instant::now() + Duration::from_secs(2);
            let decide = loop {
                let achado = resto.lock().unwrap().iter().find_map(|(bytes, _)| {
                    match aceite::analisar(bytes) {
                        Some(aceite::PedidoDoAceite::Decide(d))
                            if d.id == [id; encontro::BYTES_DO_ID] =>
                        {
                            Some(d)
                        }
                        _ => None,
                    }
                });
                if let Some(decide) = achado {
                    break decide;
                }
                assert!(
                    tokio::time::Instant::now() < ate,
                    "o DECIDE não chegou ao ponto"
                );
                tokio::time::sleep(Duration::from_millis(20)).await;
            };
            assert_eq!(&decide.escuta, marcas.escuta());
            assert_eq!(aceite::abrir_decisao(&volta, &decide.decisao), Ok(esperada));
        }
        assert_eq!(perguntas.lock().unwrap().len(), 2);
    }

    /// Um `CONSULTADO` que não vem do ponto não chega a quem decide.
    #[tokio::test]
    async fn a_consulta_de_fora_do_ponto_nao_pergunta_nada() {
        use encontro::aceite::{self, Decisao, PedidoDeAceite};
        let perguntou = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let p = Arc::clone(&perguntou);
        let atencoes = AtencoesDaSala {
            repasse: None,
            aceite: Some(Arc::new(move |_: PedidoDeAceite| {
                p.store(true, std::sync::atomic::Ordering::Relaxed);
                Box::pin(async { Decisao::Aceito })
            })),
        };
        let (aberto, _ponto, _, chave) = sala_com(atencoes).await;
        let marcas = Assinante::novo(chave.clone()).marcas();
        let pedido = PedidoDeAceite {
            quem_liga: "A".to_owned(),
            quem_repassa: "B".to_owned(),
        };
        let (envelope, _) =
            aceite::selar_pedido(&chave.verifying_key().to_bytes(), [5; 32], &pedido).unwrap();
        let estranho = tokio::net::UdpSocket::bind("127.0.0.2:0")
            .await
            .or(tokio::net::UdpSocket::bind("127.0.0.1:0").await)
            .unwrap();
        let consultado = aceite::consultado(&aceite::Consultado {
            escuta: marcas.escuta().clone(),
            id: [5; encontro::BYTES_DO_ID],
            envelope,
        });
        estranho
            .send_to(&consultado, canonico(aberto.publico()))
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(300)).await;
        // No laço, o ponto e o estranho podem ter o mesmo IP (127.0.0.1): aí o
        // teste não distingue, e só confere quando o IP é outro.
        if estranho.local_addr().unwrap().ip() != std::net::Ipv4Addr::LOCALHOST {
            assert!(!perguntou.load(std::sync::atomic::Ordering::Relaxed));
        }
    }
}
