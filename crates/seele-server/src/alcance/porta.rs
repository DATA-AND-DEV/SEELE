//! Degrau 3 do ADR 0022: pedir a porta ao **próprio** roteador.
//!
//! Nenhum terceiro em lugar nenhum. O anfitrião fala com o roteador da casa
//! dele, o roteador abre a porta, e daí em diante o tráfego é direto. É o
//! degrau com a melhor relação entre esforço e casas resolvidas, e é o que o
//! ADR 0022 sugeriu fazer primeiro.
//!
//! # UPnP falha em silêncio, e falhar em silêncio é o defeito
//!
//! O ADR nomeia três casos em que isto não funciona — roteador com UPnP
//! desligado, operadora com CGNAT, condomínio — e é por isso que **todo
//! caminho daqui termina numa [`FalhaAoAbrir`] que diz qual foi**. Um pedido de
//! porta que não deu certo tem de dizer que não deu; quem hospeda precisa poder
//! contar isso a quem está na frente da tela, em vez de a pessoa ficar achando
//! que abriu.
//!
//! # O que a implementação ensinou, e o ADR não previa
//!
//! O ADR trata CGNAT como um caso em que **UPnP não funciona**. Não é bem
//! isso, e a diferença importa: nesses casos o roteador da casa quase sempre
//! atende o pedido e **abriria a porta com sucesso** — só que na WAN dele, que
//! é um endereço que não sai para a internet. O `AddPortMapping` devolveria
//! `Ok`, o mapeamento existiria, e não serviria absolutamente para nada.
//!
//! É a forma mais cruel do silêncio que este módulo existe para não ter: não é
//! um erro que se possa mostrar, é um sucesso mentiroso. Por isso o endereço
//! externo é perguntado **antes** de mapear e conferido contra as faixas que
//! não roteiam — inclusive a `100.64.0.0/10`, que a RFC 6598 reservou
//! exatamente para CGNAT. Ver [`FalhaAoAbrir::SemSaidaParaInternet`].
//!
//! Não é teoria: na primeira rede real em que isto rodou, o roteador que
//! respondeu à busca informou WAN `192.168.0.30` — ele mesmo pendurado em outro
//! roteador. A conferência pegou de primeira, e sem ela o servidor teria montado
//! um `seele://` para um endereço aonde ninguém chega.
//!
//! # Por que `igd-next`, e o que ele arrasta junto
//!
//! Medido, não escolhido por fama. Contra a árvore que este workspace já tem:
//!
//! | Candidato | Crates novos | O que resolve |
//! |---|---|---|
//! | `igd-next` | 6 | UPnP IGD |
//! | `crab_nat` | 1 | NAT-PMP e PCP, **sem** descobrir o gateway |
//! | `portmapper` | 31 | os três, e traz `netdev`, `iroh-metrics`, `objc2-*` |
//!
//! `portmapper` foi recusado pelo tamanho: 31 crates novos, incluindo
//! enumeração de interfaces e detecção de wifi, num daemon que por
//! `specs/04-servidor-seele.md` tem de caber em 1 vCPU e 512 MB.
//!
//! `igd-next` não é limpo e vale dizer: `attohttpc` é dependência **não
//! opcional** dele, então um segundo cliente HTTP entra mesmo usando só o
//! caminho assíncrono; e o `hyper` vem com a feature `http2` fixada, então o
//! `h2` é ligado para falar um protocolo que é HTTP/1.1 e SOAP. É desperdício
//! conhecido, e entrou assim mesmo porque UPnP IGD é o que a maioria dos
//! roteadores domésticos fala — e sem ele o degrau 3 não cumpre o que o ADR
//! promete, que é "resolver boa parte das casas".
//!
//! # Por que NAT-PMP e PCP ficaram de fora
//!
//! O ADR nomeia o degrau 3 como "UPnP / NAT-PMP", e só o UPnP chegou.
//! `crab_nat` custaria **um** crate e é bom, mas o próprio README dele diz que
//! não descobre o endereço do gateway e recomenda `netdev` para isso — e é o
//! `netdev` que custa caro (é de onde vinham os `objc2-core-wlan`,
//! `objc2-security` e afins na conta do `portmapper` acima). Pagar uma pilha de
//! enumeração de interfaces para cobrir a fatia de roteadores que fala PCP e
//! **não** fala UPnP não se paga hoje.
//!
//! Não é discordância do ADR: o degrau 3 é "o anfitrião pede a porta ao
//! roteador dele", e é o que acontece aqui. Fica registrado como o próximo
//! passo barato se aparecer descoberta de gateway sem esse custo.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::ops::RangeInclusive;
use std::time::Duration;

use igd_next::aio::tokio::Tokio;
use igd_next::aio::Gateway;
use igd_next::{PortMappingProtocol, SearchOptions};

/// Quanto tempo de validade o mapeamento pede ao roteador.
///
/// Uma hora, e não "para sempre". Um mapeamento permanente sobrevive ao
/// processo que o pediu: se o servidor morrer de mau jeito — queda de energia,
/// `kill -9`, pânico — a porta fica aberta no roteador apontando para uma
/// máquina que não atende mais, e ninguém nunca mais a fecha. Com prazo, o pior
/// caso se conserta sozinho em uma hora.
const VALIDADE: Duration = Duration::from_secs(3600);

/// De quanto em quanto tempo o mapeamento é renovado.
///
/// Bem antes da metade da [`VALIDADE`], de propósito: a renovação é um pedido
/// pela rede e pode falhar. Com esta margem cabem várias tentativas perdidas
/// antes de a porta realmente expirar debaixo de uma conversa em andamento.
const RENOVACAO: Duration = Duration::from_secs(1200);

/// Quanto tempo esperar um roteador aparecer.
///
/// O padrão do `igd-next` é 10 s, e 10 s é tempo demais: isto roda entre
/// apertar **HOSPEDAR AQUI** e a sala abrir. Numa rede sem UPnP a busca sempre
/// esgota o prazo, então este número é literalmente quanto a pessoa espera à
/// toa no pior caso.
const PROCURA: Duration = Duration::from_secs(3);

/// Para que esta porta é aberta.
///
/// Uma máquina pode ter duas regras no roteador ao mesmo tempo: a do servidor
/// guardado e a da sala pessoal (spec de 23/09, «A sala sempre se registra»).
/// As duas diferem em duas coisas: a âncora e o nome que aparece na lista do
/// roteador.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Papel {
    /// Um servidor guardado. A âncora é a [`PORTA_CANONICA`], de que depende
    /// um link guardado numa lista (ADR 0022, «O quarto»).
    Servidor,
    /// A sala pessoal. **Sem âncora:** ela é achada pelo quarto, pelo código
    /// (ADR 0060), e não por uma porta guardada num link. Recuar para a
    /// [`PORTA_CANONICA`] roubaria a regra do servidor guardado desta casa.
    Sala,
    /// A faixa do repasse, quando este PC serve de ponte a um amigo (ADR
    /// 0074). Sem âncora e sem recuo: ver [`abrir_faixa`].
    Repasse,
}

impl Papel {
    /// O nome que aparece na lista de encaminhamentos do roteador.
    ///
    /// Quem for olhar aquela tela merece ver de onde a regra veio, e distinguir
    /// as duas regras desta máquina.
    fn descricao(self) -> &'static str {
        match self {
            Self::Servidor => "SEELE servidor",
            Self::Sala => "SEELE sala",
            Self::Repasse => "SEELE ponte de amigo",
        }
    }

    /// A porta externa que este papel tenta antes de aceitar qualquer uma.
    fn ancora(self) -> Option<u16> {
        match self {
            Self::Servidor => Some(PORTA_CANONICA),
            Self::Sala | Self::Repasse => None,
        }
    }
}

/// Quantas regras do roteador [`devolver`] olha, no máximo, procurando a sua.
///
/// Uma casa tem poucas. O teto existe para um roteador que nunca diz «acabou».
const REGRAS_CONFERIDAS: u32 = 128;

/// A porta externa que o ADR 0022 promete como âncora estável — "O quarto",
/// que documenta o que uma lista de servidores salva e o que sobrevive a
/// fechar e abrir de novo.
///
/// Antes deste módulo aceitar qualquer porta que o roteador desse, o degrau 3
/// já era, na prática, a única das três linhas da tabela do ADR que sobrevivia
/// a um reinício — mas só enquanto a 8383 continuasse livre. Um link salvo
/// depende dela ser tentada de novo, e não trocada por outra à primeira
/// recusa.
const PORTA_CANONICA: u16 = seele_proto::transport::DEFAULT_PORT;

/// Por que não deu para abrir a porta.
///
/// Cada variante é uma frase diferente para quem hospeda, e é por isso que são
/// variantes e não uma string: as coisas que a pessoa pode fazer a respeito são
/// diferentes. Ligar UPnP no roteador é uma; trocar de operadora não é.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FalhaAoAbrir {
    /// Nenhum roteador respondeu à busca.
    ///
    /// UPnP desligado, ou um roteador que não fala UPnP, ou uma rede em que o
    /// multicast não chega ao roteador — condomínio, rede de empresa, hotel.
    /// Não dá para distinguir os três daqui, e prometer que dá seria pior.
    NenhumRoteador,
    /// O roteador respondeu e recusou o mapeamento.
    RoteadorRecusou(String),
    /// O roteador respondeu, e o endereço externo dele não sai para a internet.
    ///
    /// Dois casos caem aqui, e o ADR 0022 nomeia os dois. **CGNAT**: a
    /// operadora tem outro NAT em cima, e a WAN do roteador da casa é um
    /// endereço da faixa `100.64.0.0/10`. **NAT duplo**, o "condomínio": o
    /// roteador que respondeu está ele mesmo pendurado noutro roteador, e a WAN
    /// dele é um `192.168.x.x` — foi o que apareceu na primeira rede real em
    /// que isto rodou.
    ///
    /// Nos dois o mapeamento **daria certo** se fosse pedido, e não serviria
    /// para nada: a porta abriria num endereço aonde ninguém de fora chega. Por
    /// isso a pergunta vem antes do pedido. Antes do degrau 4 não há saída
    /// daqui, e o ADR 0022 manda dizer isso em voz alta em vez de deixar a
    /// pessoa descobrindo sozinha.
    SemSaidaParaInternet {
        /// O endereço que o roteador diz ser o dele.
        externo: IpAddr,
    },
    /// O roteador respondeu e não disse qual é o endereço externo dele.
    SemEnderecoExterno(String),
    /// O roteador respondeu, e nenhum endereço desta máquina está na rede dele.
    ///
    /// É o que uma VPN produz quando ela é a única coisa com endereço IPv4
    /// utilizável aqui: o roteador responde de `192.168.0.1` e o único endereço
    /// da máquina é o `172.16.0.2` do túnel. Pedir o mapeamento assim mesmo
    /// abriria a porta apontando para um endereço que não existe naquela rede —
    /// e o roteador diria `Ok`.
    SemEnderecoNaRedeDoRoteador {
        /// De onde o roteador respondeu.
        roteador: IpAddr,
    },
}

impl std::fmt::Display for FalhaAoAbrir {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            // Estas frases são lidas por quem acabou de apertar HOSPEDAR AQUI, e
            // não por quem escreveu isto. Duas regras saíram da auditoria de
            // 2026-08-24 e valem para todas as cinco: **nenhum termo de rede sem
            // a tradução junto** — `UPnP` fica porque é a palavra que a pessoa
            // vai procurar nos ajustes do roteador, `CGNAT` sai porque não é —,
            // e **o que dá para fazer vem antes do que aconteceu**, porque é a
            // parte que muda o dia de quem lê. O diagnóstico fino continua
            // inteiro no `tracing`, que é de quem investiga.
            Self::NenhumRoteador => write!(
                f,
                "o roteador não respondeu ao pedido de abrir uma porta — procure \
                 «UPnP» nos ajustes dele e ligue, se existir"
            ),
            Self::RoteadorRecusou(motivo) => {
                write!(f, "o roteador recusou abrir a porta: {motivo}")
            }
            Self::SemSaidaParaInternet { externo } => write!(
                f,
                "o roteador não tem endereço próprio na internet ({externo}) — a \
                 operadora divide um endereço entre várias casas, ou há um \
                 segundo roteador acima deste. Não há o que ajustar aqui."
            ),
            Self::SemEnderecoExterno(motivo) => write!(
                f,
                "o roteador não disse qual é o endereço dele na internet: {motivo}"
            ),
            Self::SemEnderecoNaRedeDoRoteador { roteador } => write!(
                f,
                "parece haver uma VPN ligada nesta máquina: desligue e gere o \
                 link de novo. O roteador respondeu de {roteador}, e nenhum \
                 endereço desta máquina está na rede dele."
            ),
        }
    }
}

impl std::error::Error for FalhaAoAbrir {}

/// Uma porta aberta no roteador, e a tarefa que a mantém aberta.
///
/// Descartar isto **não** fecha a porta no roteador: `Drop` não pode esperar, e
/// devolver a porta é um pedido pela rede. O que o `Drop` faz é parar de
/// renovar, e aí o prazo da [`VALIDADE`] fecha sozinho. Para devolver na hora,
/// [`PortaAberta::fechar`] — o mesmo desenho de `Hospedagem::encerrar`, e pelo
/// mesmo motivo.
pub struct PortaAberta {
    roteador: Gateway<Tokio>,
    externo: SocketAddr,
    /// O endereço desta máquina para onde a regra aponta. É ele que
    /// [`PortaAberta::fechar`] confere antes de apagar.
    interno: SocketAddr,
    renovacao: tokio::task::JoinHandle<()>,
    papel: Papel,
    /// Se a porta externa é a [`PORTA_CANONICA`], ou o recuo de "qualquer
    /// porta" — ver [`PortaAberta::aviso`].
    canonica: bool,
}

impl std::fmt::Debug for PortaAberta {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PortaAberta")
            .field("externo", &self.externo)
            .finish()
    }
}

impl PortaAberta {
    /// O endereço público em que quem está de fora bate.
    ///
    /// É o que vai no `seele://`. Pode ter porta diferente da interna: se a
    /// porta pedida já estava tomada no roteador, outra foi aceita — e o link
    /// carrega a porta, então isso não atrapalha ninguém.
    #[must_use]
    pub fn externo(&self) -> SocketAddr {
        self.externo
    }

    /// A frase para quem hospeda, quando a porta externa não é a
    /// [`PORTA_CANONICA`].
    ///
    /// `None` é o caso comum: o roteador aceitou a 8383, e um link salvo
    /// continua tendo por onde voltar depois de fechar e abrir de novo.
    /// `Some` só depois de [`mapear`] recuar para "qualquer porta" — nem a
    /// tentativa original nem a segunda, explícita pela 8383, bateram. O link
    /// gerado agora funciona, mas a próxima porta que o roteador der pode ser
    /// outra, e é isso que a frase diz.
    ///
    /// A sala pessoal nunca avisa: ela não tem âncora. Ver [`Papel::Sala`].
    #[must_use]
    pub fn aviso(&self) -> Option<String> {
        aviso_de_porta(self.papel, self.canonica, self.externo.port())
    }

    /// Devolve a porta ao roteador, **se a regra ainda for desta máquina**.
    ///
    /// Consome, e espera. Deixar a regra para trás no roteador é sujeira que
    /// sobrevive ao programa: aponta para uma máquina que não atende mais e só
    /// some quando o prazo vence.
    ///
    /// Apagava pelo número da porta externa. Se a regra desta máquina tinha
    /// caducado e outra máquina da casa ganhou a mesma porta, fechar levava o
    /// servidor dela junto. Ver [`devolver`].
    pub async fn fechar(self) {
        self.renovacao.abort();
        let porta = self.externo.port();
        match devolver(&self.roteador, porta, self.interno).await {
            Devolucao::Devolvida => tracing::info!(porta, "porta devolvida ao roteador"),
            Devolucao::JaNaoEstava => {
                tracing::info!(porta, "a regra desta porta já não estava no roteador");
            }
            Devolucao::DeOutraMaquina(dono) => tracing::warn!(
                porta,
                %dono,
                "a regra desta porta já é de outra máquina da casa; ficou onde estava"
            ),
            // Não é fatal: o prazo da VALIDADE fecha sozinho depois.
            Devolucao::NaoConferida => tracing::warn!(
                porta,
                "o roteador não mostrou de quem é a regra; ela fecha sozinha quando o prazo vencer"
            ),
            Devolucao::Recusada(erro) => {
                tracing::warn!(%erro, porta, "o roteador não devolveu a porta");
            }
        }
    }
}

impl Drop for PortaAberta {
    fn drop(&mut self) {
        self.renovacao.abort();
    }
}

/// Pede ao roteador que abra `porta` e a encaminhe para esta máquina.
///
/// # Qual endereço vai no pedido, e por que não é o da rota padrão
///
/// O roteador precisa de um endereço **na rede dele** para encaminhar. Antes
/// isto recebia um `SocketAddr` pronto, montado com o endereço da rota padrão —
/// e com uma VPN ligada esse endereço é o do túnel. O roteador aceitava, abria
/// a porta, e encaminhava para um endereço que não existe na LAN: mais um
/// sucesso mentiroso, da mesma família do CGNAT que este módulo já vigia.
///
/// Agora entram todos os endereços da máquina ([`super::interfaces`]) e a
/// escolha é feita **depois** de o roteador responder, contra a sub-rede dele —
/// que é a pergunta certa e tem resposta exata, sem heurística nenhuma.
///
/// # Errors
///
/// [`FalhaAoAbrir`], sempre dizendo qual dos casos foi. Ver o cabeçalho do
/// módulo: falhar em silêncio é o defeito que isto existe para não ter.
pub async fn abrir(
    candidatos: &[super::interfaces::Achado],
    porta: u16,
    papel: Papel,
) -> Result<PortaAberta, FalhaAoAbrir> {
    let (roteador, externo, interno) = achar_o_roteador(candidatos).await?;
    let interno = SocketAddr::new(interno, porta);

    let mapeamento = mapear(&roteador, interno, papel).await?;
    let externo = SocketAddr::new(externo, mapeamento.porta);
    tracing::info!(
        %externo,
        %interno,
        canonica = mapeamento.canonica,
        ?papel,
        "o roteador abriu a porta"
    );

    let renovacao = tokio::spawn(renovar(roteador.clone(), interno, mapeamento.porta, papel));

    Ok(PortaAberta {
        roteador,
        externo,
        interno,
        renovacao,
        papel,
        canonica: mapeamento.canonica,
    })
}

/// Acha o roteador, pergunta o endereço externo dele e escolhe o endereço
/// desta máquina na rede dele: o começo comum de [`abrir`] e [`abrir_faixa`].
async fn achar_o_roteador(
    candidatos: &[super::interfaces::Achado],
) -> Result<(Gateway<Tokio>, IpAddr, IpAddr), FalhaAoAbrir> {
    let opcoes = SearchOptions {
        timeout: Some(PROCURA),
        single_search_timeout: Some(PROCURA),
        ..SearchOptions::default()
    };
    let roteador = igd_next::aio::tokio::search_gateway(opcoes)
        .await
        .map_err(|erro| {
            tracing::info!(%erro, "nenhum roteador respondeu ao pedido de porta");
            FalhaAoAbrir::NenhumRoteador
        })?;

    // Antes de mapear, e de propósito. Atrás de CGNAT o mapeamento **dá certo**
    // e não serve para nada; perguntar primeiro é o que transforma um sucesso
    // mentiroso numa frase que a pessoa pode ler.
    let externo = roteador
        .get_external_ip()
        .await
        .map_err(|erro| FalhaAoAbrir::SemEnderecoExterno(erro.to_string()))?;
    if !global(externo) {
        return Err(FalhaAoAbrir::SemSaidaParaInternet { externo });
    }

    let endereco_do_roteador = roteador.addr.ip();
    let interno = escolher_interno(candidatos, endereco_do_roteador).ok_or({
        FalhaAoAbrir::SemEnderecoNaRedeDoRoteador {
            roteador: endereco_do_roteador,
        }
    })?;
    Ok((roteador, externo, interno))
}

/// A maior faixa que [`abrir_faixa`] pede. O repasse precisa de uma porta de
/// escuta e uma por alocação (o teto é de quatro); uma faixa maior que isto é
/// engano de quem chama, e não vai ao roteador de ninguém.
pub const MAIOR_FAIXA: usize = 16;

/// A faixa do repasse aberta no roteador, e a tarefa que a mantém aberta.
///
/// Como a [`PortaAberta`]: descartar só para de renovar, e o prazo da
/// [`VALIDADE`] fecha as regras sozinho; [`FaixaAberta::fechar`] devolve na
/// hora.
pub struct FaixaAberta {
    roteador: Gateway<Tokio>,
    externo: IpAddr,
    interno: IpAddr,
    portas: RangeInclusive<u16>,
    renovacao: tokio::task::JoinHandle<()>,
}

impl std::fmt::Debug for FaixaAberta {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FaixaAberta")
            .field("externo", &self.externo)
            .field("portas", &self.portas)
            .finish_non_exhaustive()
    }
}

impl FaixaAberta {
    /// O IP público do roteador, conferido como global antes de mapear: é o
    /// que o repasse anuncia (`ip_anunciado`). As portas de fora são as de
    /// dentro.
    #[must_use]
    pub fn externo(&self) -> IpAddr {
        self.externo
    }

    /// As portas abertas.
    #[must_use]
    pub fn portas(&self) -> RangeInclusive<u16> {
        self.portas.clone()
    }

    /// Devolve as regras da faixa que ainda são desta máquina.
    pub async fn fechar(self) {
        self.renovacao.abort();
        devolver_faixa(&self.roteador, self.interno, &self.portas).await;
    }
}

impl Drop for FaixaAberta {
    fn drop(&mut self) {
        self.renovacao.abort();
    }
}

/// Pede ao roteador que abra **a faixa inteira** do repasse (porta de escuta e
/// endereços repassados) para esta máquina, cada porta de fora igual à de
/// dentro.
///
/// Diferente de [`abrir`], sem recuo para «qualquer porta»: o repasse anuncia
/// a porta local no endereço repassado, e uma porta de fora diferente
/// mandaria o outro lado bater onde ninguém atende. Uma porta recusada desfaz
/// as que já abriram e diz qual foi.
///
/// # Errors
///
/// [`FalhaAoAbrir`], como em [`abrir`].
pub async fn abrir_faixa(
    candidatos: &[super::interfaces::Achado],
    portas: RangeInclusive<u16>,
) -> Result<FaixaAberta, FalhaAoAbrir> {
    let (roteador, externo, interno) = achar_o_roteador(candidatos).await?;
    mapear_faixa(&roteador, interno, &portas).await?;
    tracing::info!(%externo, %interno, ?portas, "o roteador abriu a faixa do repasse");
    let renovacao = tokio::spawn(renovar_faixa(roteador.clone(), interno, portas.clone()));
    Ok(FaixaAberta {
        roteador,
        externo,
        interno,
        portas,
        renovacao,
    })
}

/// Pede porta a porta, a mesma de fora e de dentro. Na primeira recusa, apaga
/// as que já tinham aberto (acabaram de ser pedidas por esta máquina: não há
/// dono a conferir) e diz qual porta foi.
async fn mapear_faixa<R: Roteador>(
    roteador: &R,
    interno: IpAddr,
    portas: &RangeInclusive<u16>,
) -> Result<(), FalhaAoAbrir> {
    if portas.clone().count() > MAIOR_FAIXA {
        return Err(FalhaAoAbrir::RoteadorRecusou(format!(
            "faixa {portas:?} maior que {MAIOR_FAIXA} portas"
        )));
    }
    let validade = u32::try_from(VALIDADE.as_secs()).unwrap_or(u32::MAX);
    let descricao = Papel::Repasse.descricao();
    let mut abertas = Vec::new();
    for porta in portas.clone() {
        let alvo = SocketAddr::new(interno, porta);
        let pedido = match roteador.add_port(porta, alvo, validade, descricao).await {
            Err(igd_next::AddPortError::OnlyPermanentLeasesSupported) => {
                roteador.add_port(porta, alvo, 0, descricao).await
            }
            outro => outro,
        };
        if let Err(erro) = pedido {
            for aberta in abertas {
                if let Err(erro) = roteador.remover(aberta).await {
                    tracing::warn!(%erro, porta = aberta, "não deu para desfazer a faixa pela metade");
                }
            }
            return Err(FalhaAoAbrir::RoteadorRecusou(format!(
                "porta {porta}: {erro}"
            )));
        }
        abertas.push(porta);
    }
    Ok(())
}

/// Devolve cada porta da faixa que ainda aponta para `interno` (ver
/// [`devolver`]).
async fn devolver_faixa<R: Roteador>(roteador: &R, interno: IpAddr, portas: &RangeInclusive<u16>) {
    for porta in portas.clone() {
        let devolucao = devolver(roteador, porta, SocketAddr::new(interno, porta)).await;
        tracing::info!(porta, ?devolucao, "porta da faixa do repasse devolvida");
    }
}

/// Mantém a faixa viva, como [`renovar`].
async fn renovar_faixa(roteador: Gateway<Tokio>, interno: IpAddr, portas: RangeInclusive<u16>) {
    let validade = u32::try_from(VALIDADE.as_secs()).unwrap_or(u32::MAX);
    let mut relogio = tokio::time::interval(RENOVACAO);
    relogio.tick().await;
    loop {
        relogio.tick().await;
        for porta in portas.clone() {
            if let Err(erro) = roteador
                .add_port(
                    PortMappingProtocol::UDP,
                    porta,
                    SocketAddr::new(interno, porta),
                    validade,
                    Papel::Repasse.descricao(),
                )
                .await
            {
                tracing::warn!(%erro, porta, "não deu para renovar a faixa do repasse");
            }
        }
    }
}

/// O que [`mapear`] devolve: a porta que o roteador deu, e se é a
/// [`PORTA_CANONICA`] ou o recuo.
struct Mapeamento {
    porta: u16,
    canonica: bool,
}

/// O que [`mapear`] e [`devolver`] precisam do roteador, e nada mais — só
/// para que a retentativa da [`PORTA_CANONICA`] e a conferência do dono da
/// regra possam ser exercidas sem uma rede de verdade. [`Gateway<Tokio>`]
/// implementa isto abaixo; o `#[cfg(test)]` ganha uma versão que devolve
/// respostas combinadas.
trait Roteador {
    async fn add_port(
        &self,
        externa: u16,
        interno: SocketAddr,
        validade: u32,
        descricao: &str,
    ) -> Result<(), igd_next::AddPortError>;

    async fn add_any_port(
        &self,
        interno: SocketAddr,
        validade: u32,
        descricao: &str,
    ) -> Result<u16, igd_next::AddAnyPortError>;

    /// A regra de número `indice` na lista do roteador.
    async fn entrada(
        &self,
        indice: u32,
    ) -> Result<igd_next::PortMappingEntry, igd_next::GetGenericPortMappingEntryError>;

    async fn remover(&self, externa: u16) -> Result<(), igd_next::RemovePortError>;
}

impl Roteador for Gateway<Tokio> {
    async fn add_port(
        &self,
        externa: u16,
        interno: SocketAddr,
        validade: u32,
        descricao: &str,
    ) -> Result<(), igd_next::AddPortError> {
        Gateway::add_port(
            self,
            PortMappingProtocol::UDP,
            externa,
            interno,
            validade,
            descricao,
        )
        .await
    }

    async fn add_any_port(
        &self,
        interno: SocketAddr,
        validade: u32,
        descricao: &str,
    ) -> Result<u16, igd_next::AddAnyPortError> {
        Gateway::add_any_port(self, PortMappingProtocol::UDP, interno, validade, descricao).await
    }

    async fn entrada(
        &self,
        indice: u32,
    ) -> Result<igd_next::PortMappingEntry, igd_next::GetGenericPortMappingEntryError> {
        Gateway::get_generic_port_mapping_entry(self, indice).await
    }

    async fn remover(&self, externa: u16) -> Result<(), igd_next::RemovePortError> {
        Gateway::remove_port(self, PortMappingProtocol::UDP, externa).await
    }
}

/// A frase para quem hospeda, quando a porta externa saiu da âncora.
///
/// Só o servidor guardado tem âncora, e só ele avisa. A spec de 23/09 achou o
/// aviso falso para a sala: a porta dela nunca foi a
/// [`PORTA_CANONICA`].
fn aviso_de_porta(papel: Papel, canonica: bool, externa: u16) -> Option<String> {
    let ancora = papel.ancora()?;
    (!canonica).then(|| {
        format!(
            "o roteador não abriu a porta {ancora} de sempre — abriu a {externa} no \
             lugar. o link funciona agora, mas pode não servir mais depois de reiniciar \
             o servidor"
        )
    })
}

/// O que aconteceu ao devolver uma porta.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Devolucao {
    /// A regra era desta máquina, e foi apagada.
    Devolvida,
    /// A regra já não estava no roteador.
    JaNaoEstava,
    /// A regra desta porta aponta para outra máquina, e ficou.
    DeOutraMaquina(String),
    /// O roteador não mostrou a lista, e a regra ficou para o prazo.
    NaoConferida,
    /// O roteador recusou apagar.
    Recusada(String),
}

/// Apaga a regra da porta `externa`, **só se ela apontar para `interno`**.
///
/// O `igd-next` 0.17 não pergunta por uma porta: só pela lista, regra a regra.
/// Então a lista é percorrida até a porta aparecer. Sem ver de quem a regra é,
/// apagar é apostar, e o lado seguro é deixá-la para o prazo da [`VALIDADE`].
async fn devolver<R: Roteador>(roteador: &R, externa: u16, interno: SocketAddr) -> Devolucao {
    let mut indice = 0;
    let dono = loop {
        if indice >= REGRAS_CONFERIDAS {
            return Devolucao::NaoConferida;
        }
        match roteador.entrada(indice).await {
            Ok(regra)
                if regra.external_port == externa && regra.protocol == PortMappingProtocol::UDP =>
            {
                break regra.internal_client;
            }
            Ok(_) => indice += 1,
            Err(igd_next::GetGenericPortMappingEntryError::SpecifiedArrayIndexInvalid) => {
                return Devolucao::JaNaoEstava;
            }
            Err(_) => return Devolucao::NaoConferida,
        }
    };
    if dono != interno.ip().to_string() {
        return Devolucao::DeOutraMaquina(dono);
    }
    match roteador.remover(externa).await {
        Ok(()) => Devolucao::Devolvida,
        Err(igd_next::RemovePortError::NoSuchPortMapping) => Devolucao::JaNaoEstava,
        Err(erro) => Devolucao::Recusada(erro.to_string()),
    }
}

/// Pede o mapeamento, contornando as duas recusas que são só uma negociação.
///
/// Roteadores domésticos discordam entre si sobre o que aceitam, e duas dessas
/// discordâncias não são falhas: um roteador que só faz mapeamento permanente e
/// um roteador cuja porta pedida já está tomada. Tratar as duas como erro
/// devolveria "não deu" para casas em que dá.
///
/// # Por que a porta tomada não cai direto em "qualquer uma"
///
/// O ADR 0022 sempre descreveu o degrau 3 como uma âncora estável — a
/// [`PORTA_CANONICA`], sempre — e é dela que depende um link guardado numa
/// lista de servidores: o anfitrião reavive o mapeamento a cada renovação
/// enquanto está no ar, mas na próxima vez que abrir o roteador pode já ter
/// esquecido a regra antiga e dar outra porta a quem pedir "qualquer uma". Por
/// isso, antes de aceitar qualquer porta, uma segunda tentativa pede a
/// [`PORTA_CANONICA`] explicitamente — e só se ela também não der é que
/// qualquer porta serve, como último recurso, exatamente como antes.
async fn mapear<R: Roteador>(
    roteador: &R,
    interno: SocketAddr,
    papel: Papel,
) -> Result<Mapeamento, FalhaAoAbrir> {
    let desejada = interno.port();
    let validade = u32::try_from(VALIDADE.as_secs()).unwrap_or(u32::MAX);
    let descricao = papel.descricao();

    match roteador
        .add_port(desejada, interno, validade, descricao)
        .await
    {
        Ok(()) => Ok(Mapeamento {
            porta: desejada,
            canonica: papel.ancora() == Some(desejada),
        }),

        // Roteador que só faz mapeamento permanente. Aceitamos, e o preço é a
        // regra sobreviver a uma queda feia — ver VALIDADE.
        Err(igd_next::AddPortError::OnlyPermanentLeasesSupported) => {
            tracing::info!("o roteador só faz mapeamento permanente; pedindo sem prazo");
            roteador
                .add_port(desejada, interno, 0, descricao)
                .await
                .map(|()| Mapeamento {
                    porta: desejada,
                    canonica: papel.ancora() == Some(desejada),
                })
                .map_err(|erro| FalhaAoAbrir::RoteadorRecusou(erro.to_string()))
        }

        // A porta pedida já está tomada, ou o roteador exige que a externa seja
        // igual à interna e não pode. Antes de aceitar qualquer porta, tenta a
        // canônica uma segunda vez — ver o comentário da função.
        Err(
            erro @ (igd_next::AddPortError::PortInUse
            | igd_next::AddPortError::SamePortValuesRequired),
        ) => {
            // A sala não tem âncora: vai direto a qualquer porta. Ver `Papel::Sala`.
            if let Some(ancora) = papel.ancora() {
                tracing::info!(
                    %erro,
                    porta = ancora,
                    "a porta pedida não deu; tentando a canônica de novo antes de qualquer uma"
                );
                match roteador
                    .add_port(ancora, interno, validade, descricao)
                    .await
                {
                    Ok(()) => {
                        return Ok(Mapeamento {
                            porta: ancora,
                            canonica: true,
                        })
                    }
                    Err(erro) => {
                        tracing::info!(%erro, "a canônica continua ocupada; pedindo qualquer uma");
                    }
                }
            } else {
                tracing::info!(%erro, "a porta pedida não deu; a sala pede qualquer uma");
            }
            roteador
                .add_any_port(interno, validade, descricao)
                .await
                .map(|porta| Mapeamento {
                    porta,
                    canonica: false,
                })
                .map_err(|erro| FalhaAoAbrir::RoteadorRecusou(erro.to_string()))
        }

        Err(erro) => Err(FalhaAoAbrir::RoteadorRecusou(erro.to_string())),
    }
}

/// Mantém o mapeamento vivo enquanto o servidor estiver de pé.
///
/// Sem isto a porta fecha no meio de uma conversa, uma hora depois de abrir, e
/// o sintoma é a pior coisa possível: funcionou, e parou de funcionar sem
/// ninguém mexer em nada.
///
/// Uma renovação perdida não é fatal e não interrompe o laço — a [`RENOVACAO`]
/// deixa margem para várias antes de a [`VALIDADE`] acabar.
async fn renovar(roteador: Gateway<Tokio>, interno: SocketAddr, porta: u16, papel: Papel) {
    let validade = u32::try_from(VALIDADE.as_secs()).unwrap_or(u32::MAX);
    let mut relogio = tokio::time::interval(RENOVACAO);
    // O primeiro tique sai na hora; este é o que renova, não o que abriu.
    relogio.tick().await;
    loop {
        relogio.tick().await;
        match roteador
            .add_port(
                PortMappingProtocol::UDP,
                porta,
                interno,
                validade,
                papel.descricao(),
            )
            .await
        {
            Ok(()) => tracing::debug!(porta, "mapeamento renovado"),
            Err(erro) => tracing::warn!(%erro, porta, "não deu para renovar o mapeamento"),
        }
    }
}

/// Qual endereço desta máquina o roteador consegue alcançar.
///
/// A conta é exata quando a enumeração trouxe a máscara: o roteador encaminha
/// para dentro da rede dele, e só um endereço na sub-rede dele serve. Quando
/// não há máscara — o recuo para o truque da rota padrão —, sobra o primeiro
/// endereço de placa de rede na faixa privada, que é o que aquele truque teria
/// devolvido de qualquer forma.
///
/// Nunca um endereço de túnel: é exatamente o que fazia o roteador encaminhar a
/// porta para lugar nenhum.
fn escolher_interno(candidatos: &[super::interfaces::Achado], roteador: IpAddr) -> Option<IpAddr> {
    use super::interfaces::Origem;

    candidatos
        .iter()
        .find(|achado| achado.na_mesma_rede(roteador))
        .or_else(|| {
            candidatos.iter().find(|achado| {
                achado.ip.is_ipv4() && achado.classe() == Origem::Fisica && achado.e_da_rede_local()
            })
        })
        .map(|achado| achado.ip)
}

/// Se este endereço é um em que alguém de fora conseguiria bater.
fn global(endereco: IpAddr) -> bool {
    match endereco {
        IpAddr::V4(quatro) => global_v4(quatro),
        IpAddr::V6(seis) => super::global_v6(seis),
    }
}

/// Se este IPv4 sai para a internet.
///
/// `Ipv4Addr::is_global` ainda não é estável, e o MSRV do ADR 0011 não espera
/// por ele. A faixa que importa aqui e que não tem método na std é a
/// `100.64.0.0/10`: a RFC 6598 a reservou para CGNAT, e é exatamente o caso que
/// o ADR 0022 diz não ter saída antes do degrau 4.
pub(super) fn global_v4(endereco: Ipv4Addr) -> bool {
    let [a, b, _, _] = endereco.octets();
    // 100.64.0.0/10 — CGNAT.
    let cgnat = a == 100 && (64..128).contains(&b);
    !endereco.is_private()
        && !endereco.is_loopback()
        && !endereco.is_link_local()
        && !endereco.is_broadcast()
        && !endereco.is_documentation()
        && !endereco.is_unspecified()
        && !cgnat
        // 0.0.0.0/8 e 240.0.0.0/4 (reservado) não são endereços de host.
        && a != 0
        && a < 240
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_faixa_de_cgnat_nao_conta_como_saida() {
        // A descoberta que este módulo existe para não repetir: atrás de CGNAT
        // o roteador **abre a porta** e devolve sucesso. Se `100.64.0.0/10`
        // passar por endereço global aqui, o servidor monta um `seele://` com um
        // endereço da operadora, manda para o amigo, e ninguém nunca descobre
        // por que "não conecta".
        for texto in [
            "100.64.0.1",
            "100.100.50.3",
            "100.127.255.254",
            "100.64.0.0",
            "100.127.255.255",
        ] {
            let endereco: Ipv4Addr = texto.parse().expect("endereço de teste inválido");
            assert!(!global_v4(endereco), "CGNAT passou por global: {texto}");
        }
        // E as bordas de fora da faixa continuam globais — /10 e não /8.
        for texto in ["100.63.255.255", "100.128.0.0", "100.0.0.1"] {
            let endereco: Ipv4Addr = texto.parse().expect("endereço de teste inválido");
            assert!(global_v4(endereco), "a faixa comeu demais: {texto}");
        }
    }

    #[test]
    fn as_faixas_privadas_tambem_nao_contam() {
        for texto in [
            "192.168.0.1",
            "10.0.0.1",
            "172.16.0.1",
            "127.0.0.1",
            "169.254.1.1",
            "0.0.0.0",
            "255.255.255.255",
        ] {
            let endereco: Ipv4Addr = texto.parse().expect("endereço de teste inválido");
            assert!(!global_v4(endereco), "passou por global: {texto}");
        }
    }

    #[test]
    fn um_endereco_publico_de_verdade_conta() {
        for texto in ["8.8.8.8", "1.1.1.1", "200.160.2.3"] {
            let endereco: Ipv4Addr = texto.parse().expect("endereço de teste inválido");
            assert!(global_v4(endereco), "recusou um endereço público: {texto}");
        }
    }

    #[test]
    fn a_renovacao_cabe_com_folga_dentro_da_validade() {
        // Renovar depois do prazo vencer é não renovar. A folga é para caber
        // várias tentativas perdidas: renovação é pedido pela rede, e a rede
        // aqui é justamente a que está com problema quando isto importa.
        const { assert!(RENOVACAO.as_secs() * 2 < VALIDADE.as_secs()) };
        // E o prazo não é "para sempre": um mapeamento permanente sobrevive a
        // um `kill -9` e fica apontando para ninguém.
        const { assert!(VALIDADE.as_secs() > 0) };
    }

    #[test]
    fn a_procura_nao_faz_ninguem_esperar_muito() {
        // Isto roda entre apertar HOSPEDAR AQUI e a sala abrir, e numa rede sem
        // UPnP a busca sempre esgota o prazo inteiro. O padrão do igd-next é
        // 10 s, que é tempo demais para uma pergunta cuja resposta mais comum
        // em rede ruim é "não".
        const { assert!(PROCURA.as_secs() <= 5) };
    }

    #[test]
    fn toda_falha_diz_o_que_aconteceu_sem_repetir_a_anterior() {
        // As variantes existem porque as frases são diferentes; se duas
        // dissessem a mesma coisa, seriam uma. E nenhuma pode sair vazia: uma
        // falha sem frase é o silêncio de volta, com mais passos.
        let falhas = [
            FalhaAoAbrir::NenhumRoteador,
            FalhaAoAbrir::RoteadorRecusou("ActionNotAuthorized".into()),
            FalhaAoAbrir::SemSaidaParaInternet {
                externo: IpAddr::from([100, 64, 0, 1]),
            },
            FalhaAoAbrir::SemEnderecoExterno("tempo esgotado".into()),
        ];
        let frases: Vec<String> = falhas.iter().map(ToString::to_string).collect();
        for frase in &frases {
            assert!(frase.len() > 20, "falha sem frase de verdade: {frase}");
        }
        for (indice, frase) in frases.iter().enumerate() {
            for outra in frases.iter().skip(indice + 1) {
                assert_ne!(frase, outra, "duas falhas dizem a mesma coisa");
            }
        }
        // A do CGNAT tem de carregar o endereço: é a informação que permite a
        // quem hospeda entender que o problema não está na máquina dele.
        assert!(
            frases
                .get(2)
                .is_some_and(|frase| frase.contains("100.64.0.1")),
            "a falha de CGNAT não diz qual era o endereço"
        );
    }

    /// Um roteador falso, só para [`mapear`]: registra toda porta externa
    /// pedida em `add_port`, e devolve `PortInUse` para as que estiverem na
    /// lista de ocupadas. `add_any_port` sempre dá certo, e devolve a porta
    /// combinada — é o recuo de último recurso, e não há o que testar nele
    /// além de "foi chamado".
    ///
    /// Para a devolução, ele guarda as regras do roteador como pares `(porta
    /// externa, cliente interno)` — `None` é um roteador que não lista — e anota
    /// as portas apagadas.
    #[derive(Default)]
    struct RoteadorFalso {
        ocupadas: Vec<u16>,
        externas_pedidas: std::sync::Mutex<Vec<u16>>,
        internos_pedidos: std::sync::Mutex<Vec<SocketAddr>>,
        descricoes: std::sync::Mutex<Vec<String>>,
        qualquer_porta_pedida: std::sync::atomic::AtomicUsize,
        regras: Option<Vec<(u16, &'static str)>>,
        apagadas: std::sync::Mutex<Vec<u16>>,
    }

    impl Roteador for RoteadorFalso {
        async fn add_port(
            &self,
            externa: u16,
            interno: SocketAddr,
            _validade: u32,
            descricao: &str,
        ) -> Result<(), igd_next::AddPortError> {
            self.externas_pedidas.lock().unwrap().push(externa);
            self.internos_pedidos.lock().unwrap().push(interno);
            self.descricoes.lock().unwrap().push(descricao.to_owned());
            if self.ocupadas.contains(&externa) {
                Err(igd_next::AddPortError::PortInUse)
            } else {
                Ok(())
            }
        }

        async fn add_any_port(
            &self,
            _interno: SocketAddr,
            _validade: u32,
            descricao: &str,
        ) -> Result<u16, igd_next::AddAnyPortError> {
            self.descricoes.lock().unwrap().push(descricao.to_owned());
            self.qualquer_porta_pedida
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(51234)
        }

        async fn entrada(
            &self,
            indice: u32,
        ) -> Result<igd_next::PortMappingEntry, igd_next::GetGenericPortMappingEntryError> {
            let Some(regras) = &self.regras else {
                return Err(igd_next::GetGenericPortMappingEntryError::ActionNotAuthorized);
            };
            let (externa, cliente) = regras
                .get(usize::try_from(indice).unwrap())
                .copied()
                .ok_or(igd_next::GetGenericPortMappingEntryError::SpecifiedArrayIndexInvalid)?;
            Ok(igd_next::PortMappingEntry {
                remote_host: String::new(),
                external_port: externa,
                protocol: PortMappingProtocol::UDP,
                internal_port: externa,
                internal_client: cliente.to_owned(),
                enabled: true,
                port_mapping_description: "SEELE sala".to_owned(),
                lease_duration: 3600,
            })
        }

        async fn remover(&self, externa: u16) -> Result<(), igd_next::RemovePortError> {
            self.apagadas.lock().unwrap().push(externa);
            Ok(())
        }
    }

    #[tokio::test]
    async fn a_porta_ocupada_tenta_a_canonica_de_novo_antes_de_pedir_qualquer_uma() {
        // Uma porta interna diferente de 8383, de propósito: se o teste usasse
        // a canônica como interna, a primeira e a segunda tentativa pediriam o
        // mesmo número por acaso, e não provaria que a segunda pede
        // especificamente PORTA_CANONICA — que é a âncora do ADR 0022, e não
        // "o que já tinha sido pedido antes".
        let interna = 9999;
        let roteador = RoteadorFalso {
            ocupadas: vec![interna, PORTA_CANONICA],
            ..Default::default()
        };
        let interno = SocketAddr::from(([192, 168, 0, 30], interna));

        let mapeamento = mapear(&roteador, interno, Papel::Servidor)
            .await
            .expect("o recuo para qualquer porta não pode falhar aqui");

        assert_eq!(
            *roteador.externas_pedidas.lock().unwrap(),
            vec![interna, PORTA_CANONICA],
            "a segunda tentativa tem de pedir a porta canônica, não repetir a primeira"
        );
        assert_eq!(
            roteador
                .qualquer_porta_pedida
                .load(std::sync::atomic::Ordering::SeqCst),
            1,
            "o recuo só entra depois de as duas tentativas por porta fixa falharem"
        );
        assert!(
            !mapeamento.canonica,
            "a porta do recuo não pode se dizer canônica"
        );
        assert_eq!(mapeamento.porta, 51234);
    }

    #[tokio::test]
    async fn a_porta_canonica_volta_a_servir_quando_o_mapeamento_antigo_ja_caducou() {
        // O caso que o relato de campo descreveu: a porta pedida não estava
        // livre no primeiro pedido, mas o mapeamento antigo para a 8383 já
        // tinha expirado no roteador — e a segunda tentativa, pela canônica,
        // encontra o lugar livre. Sem a retentativa, isto cairia direto em
        // "qualquer porta" e o link guardado deixaria de servir.
        struct RoteadorComRetentativa {
            chamadas: std::sync::atomic::AtomicUsize,
        }
        impl Roteador for RoteadorComRetentativa {
            async fn add_port(
                &self,
                externa: u16,
                _interno: SocketAddr,
                _validade: u32,
                _descricao: &str,
            ) -> Result<(), igd_next::AddPortError> {
                let numero = self
                    .chamadas
                    .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                if numero == 0 {
                    Err(igd_next::AddPortError::PortInUse)
                } else {
                    assert_eq!(
                        externa, PORTA_CANONICA,
                        "a segunda tentativa tem de pedir a porta canônica"
                    );
                    Ok(())
                }
            }

            async fn add_any_port(
                &self,
                _interno: SocketAddr,
                _validade: u32,
                _descricao: &str,
            ) -> Result<u16, igd_next::AddAnyPortError> {
                panic!("não devia recuar: a canônica respondeu na segunda tentativa")
            }

            async fn entrada(
                &self,
                _indice: u32,
            ) -> Result<igd_next::PortMappingEntry, igd_next::GetGenericPortMappingEntryError>
            {
                Err(igd_next::GetGenericPortMappingEntryError::ActionNotAuthorized)
            }

            async fn remover(&self, _externa: u16) -> Result<(), igd_next::RemovePortError> {
                Ok(())
            }
        }

        let roteador = RoteadorComRetentativa {
            chamadas: std::sync::atomic::AtomicUsize::new(0),
        };
        let interno = SocketAddr::from(([192, 168, 0, 30], 9999));
        let mapeamento = mapear(&roteador, interno, Papel::Servidor)
            .await
            .expect("a segunda tentativa deveria ter dado certo");

        assert_eq!(mapeamento.porta, PORTA_CANONICA);
        assert!(
            mapeamento.canonica,
            "quando a segunda tentativa bate, a porta é a canônica"
        );
    }

    #[tokio::test]
    async fn a_sala_nao_recua_para_a_porta_do_servidor_guardado() {
        // Spec de 23/09, «A sala sempre se registra». A sala é achada pelo
        // quarto, e não por uma porta guardada num link: ela não tem âncora.
        // Recuar para a 8383 roubaria a regra do servidor guardado desta casa.
        let roteador = RoteadorFalso {
            ocupadas: vec![8385],
            ..Default::default()
        };
        let interno = SocketAddr::from(([192, 168, 0, 30], 8385));

        let mapeamento = mapear(&roteador, interno, Papel::Sala)
            .await
            .expect("o recuo para qualquer porta não pode falhar aqui");

        assert_eq!(
            *roteador.externas_pedidas.lock().unwrap(),
            vec![8385],
            "a sala pediu a porta do servidor guardado, e roubaria a regra dele no roteador"
        );
        assert_eq!(
            roteador
                .qualquer_porta_pedida
                .load(std::sync::atomic::Ordering::SeqCst),
            1,
            "a sala com a porta ocupada não foi direto a qualquer porta"
        );
        assert_eq!(mapeamento.porta, 51234);
    }

    #[test]
    fn so_o_servidor_guardado_avisa_que_saiu_da_ancora() {
        assert_eq!(
            aviso_de_porta(Papel::Sala, false, 51234),
            None,
            "a sala não tem âncora: um aviso sobre a {PORTA_CANONICA} seria falso para ela"
        );
        let do_servidor = aviso_de_porta(Papel::Servidor, false, 51234)
            .expect("o servidor guardado fora da âncora tem de avisar");
        assert!(
            do_servidor.contains(&PORTA_CANONICA.to_string()) && do_servidor.contains("51234"),
            "o aviso não diz as duas portas: {do_servidor}"
        );
        assert_eq!(aviso_de_porta(Papel::Servidor, true, PORTA_CANONICA), None);
    }

    #[tokio::test]
    async fn cada_papel_tem_o_seu_nome_na_lista_do_roteador() {
        // Quem for olhar a lista de encaminhamentos do roteador precisa
        // distinguir as duas regras desta máquina.
        for (papel, nome) in [
            (Papel::Servidor, "SEELE servidor"),
            (Papel::Sala, "SEELE sala"),
        ] {
            let roteador = RoteadorFalso {
                ocupadas: vec![9999, PORTA_CANONICA],
                ..Default::default()
            };
            mapear(
                &roteador,
                SocketAddr::from(([192, 168, 0, 30], 9999)),
                papel,
            )
            .await
            .expect("o recuo não pode falhar aqui");
            let descricoes = roteador.descricoes.lock().unwrap().clone();
            assert!(
                !descricoes.is_empty() && descricoes.iter().all(|d| d == nome),
                "o papel {papel:?} pediu a porta com os nomes {descricoes:?}"
            );
        }
    }

    #[tokio::test]
    async fn devolver_apaga_a_propria_regra() {
        let interno = SocketAddr::from(([192, 168, 0, 30], 8385));
        let roteador = RoteadorFalso {
            regras: Some(vec![(8383, "192.168.0.30"), (8385, "192.168.0.30")]),
            ..Default::default()
        };
        assert_eq!(
            devolver(&roteador, 8385, interno).await,
            Devolucao::Devolvida
        );
        assert_eq!(*roteador.apagadas.lock().unwrap(), vec![8385]);
    }

    #[tokio::test]
    async fn devolver_nao_apaga_a_regra_de_outra_maquina() {
        // A regra desta máquina caducou, e outra máquina da casa ganhou a mesma
        // porta externa. Apagar pelo número levaria o servidor dela junto.
        let interno = SocketAddr::from(([192, 168, 0, 30], 8385));
        let roteador = RoteadorFalso {
            regras: Some(vec![(8385, "192.168.0.31")]),
            ..Default::default()
        };
        assert_eq!(
            devolver(&roteador, 8385, interno).await,
            Devolucao::DeOutraMaquina("192.168.0.31".to_owned())
        );
        assert!(
            roteador.apagadas.lock().unwrap().is_empty(),
            "fechar apagou a regra de outra máquina da casa"
        );
    }

    #[tokio::test]
    async fn uma_regra_que_ja_sumiu_nao_e_apagada() {
        let interno = SocketAddr::from(([192, 168, 0, 30], 8385));
        let roteador = RoteadorFalso {
            regras: Some(vec![(8383, "192.168.0.30")]),
            ..Default::default()
        };
        assert_eq!(
            devolver(&roteador, 8385, interno).await,
            Devolucao::JaNaoEstava
        );
        assert!(roteador.apagadas.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn sem_lista_no_roteador_a_regra_fica_para_o_prazo() {
        // Sem ver de quem é a regra, apagar é apostar. O prazo da VALIDADE
        // fecha sozinho, e é o lado seguro.
        let interno = SocketAddr::from(([192, 168, 0, 30], 8385));
        let roteador = RoteadorFalso::default();
        assert_eq!(
            devolver(&roteador, 8385, interno).await,
            Devolucao::NaoConferida
        );
        assert!(
            roteador.apagadas.lock().unwrap().is_empty(),
            "fechar apagou uma regra sem saber de quem ela era"
        );
    }

    /// A máquina do relato: WARP com a rota padrão, Ethernet com a rede de
    /// casa. Os dois endereços IPv4 são privados — é o que torna a faixa
    /// inútil aqui e a sub-rede do roteador a única pergunta que decide.
    fn a_maquina_do_relato() -> Vec<super::super::interfaces::Achado> {
        use super::super::interfaces::{Achado, Origem};
        vec![
            Achado {
                ip: IpAddr::from([172, 16, 0, 2]),
                mascara: Some(IpAddr::from([255, 255, 255, 255])),
                origem: Origem::Tunel,
            },
            Achado {
                ip: IpAddr::from([192, 168, 0, 30]),
                mascara: Some(IpAddr::from([255, 255, 255, 0])),
                origem: Origem::Fisica,
            },
        ]
    }

    #[test]
    fn o_roteador_recebe_o_endereco_da_rede_dele_e_nao_o_do_tunel() {
        // O defeito de campo no degrau 3: com a VPN ligada, o endereço pedido
        // ao roteador era o do túnel. O roteador dizia `Ok` e encaminhava a
        // porta para um endereço que não existe na rede dele.
        let escolhido = escolher_interno(&a_maquina_do_relato(), IpAddr::from([192, 168, 0, 1]));
        assert_eq!(escolhido, Some(IpAddr::from([192, 168, 0, 30])));
    }

    #[test]
    fn sem_nenhum_endereco_na_rede_do_roteador_o_pedido_nao_e_feito() {
        // Só o túnel. Não há para onde encaminhar, e inventar um endereço aqui
        // seria abrir uma porta que não leva a lugar nenhum — com sucesso.
        let so_tunel: Vec<_> = a_maquina_do_relato()
            .into_iter()
            .filter(|achado| achado.classe() == super::super::interfaces::Origem::Tunel)
            .collect();
        assert_eq!(
            escolher_interno(&so_tunel, IpAddr::from([192, 168, 0, 1])),
            None
        );
    }

    #[test]
    fn sem_mascara_sobra_a_placa_de_rede_na_faixa_privada() {
        // O recuo, para quando a enumeração de interfaces não existe: é o
        // mesmo endereço que o truque da rota padrão devolveria, e nunca o do
        // túnel.
        use super::super::interfaces::{Achado, Origem};
        let candidatos = [
            Achado {
                ip: IpAddr::from([172, 16, 0, 2]),
                mascara: None,
                origem: Origem::Tunel,
            },
            Achado {
                ip: IpAddr::from([192, 168, 0, 30]),
                mascara: None,
                origem: Origem::Fisica,
            },
        ];
        assert_eq!(
            escolher_interno(&candidatos, IpAddr::from([192, 168, 0, 1])),
            Some(IpAddr::from([192, 168, 0, 30]))
        );
    }

    #[tokio::test]
    async fn pedir_porta_numa_rede_sem_roteador_falha_dizendo_isso() {
        // O teste que quase não pode existir: precisa de rede de verdade. Então
        // ele afirma só o que vale nas duas situações — que a resposta chega
        // dentro do prazo e que, se for falha, é uma falha **nomeada**. Nunca
        // "passou calado".
        let candidatos = [super::super::interfaces::Achado {
            ip: IpAddr::from([192, 0, 2, 10]),
            mascara: Some(IpAddr::from([255, 255, 255, 0])),
            origem: super::super::interfaces::Origem::Fisica,
        }];
        let prazo = PROCURA + Duration::from_secs(5);

        let Ok(resultado) =
            tokio::time::timeout(prazo, abrir(&candidatos, 8383, Papel::Servidor)).await
        else {
            panic!("o pedido de porta não voltou em {prazo:?}, e travaria quem apertou HOSPEDAR");
        };

        match resultado {
            Err(falha) => {
                eprintln!("pulado (parcialmente): esta rede respondeu «{falha}»");
                assert!(
                    !falha.to_string().is_empty(),
                    "a falha não diz o que aconteceu"
                );
            }
            Ok(porta) => {
                // Há um roteador com UPnP nesta rede, e ele aceitou. Nesse caso
                // o mínimo que se pode exigir é que o endereço devolvido seja
                // utilizável — se não for, mapeamos para nada.
                assert!(
                    global(porta.externo().ip()),
                    "abriu a porta num endereço que não sai daqui: {}",
                    porta.externo()
                );
                assert_ne!(porta.externo().port(), 0, "abriu a porta zero");
                porta.fechar().await;
            }
        }
    }

    // ---- A faixa do repasse (plano de alcance, onda 4, parte B) ----

    const INTERNO: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 168, 0, 30));

    #[tokio::test]
    async fn a_faixa_do_repasse_abre_porta_a_porta_com_a_mesma_porta_de_fora_e_de_dentro() {
        // O repasse anuncia o endereço repassado com a porta local: a porta de
        // fora tem de ser a mesma, e nada de «qualquer porta».
        let roteador = RoteadorFalso::default();
        mapear_faixa(&roteador, INTERNO, &(8390..=8392))
            .await
            .expect("o roteador aceitou tudo");
        assert_eq!(
            *roteador.externas_pedidas.lock().unwrap(),
            vec![8390, 8391, 8392]
        );
        let internos = roteador.internos_pedidos.lock().unwrap().clone();
        assert_eq!(
            internos,
            vec![
                SocketAddr::new(INTERNO, 8390),
                SocketAddr::new(INTERNO, 8391),
                SocketAddr::new(INTERNO, 8392),
            ]
        );
        assert!(roteador
            .descricoes
            .lock()
            .unwrap()
            .iter()
            .all(|d| d == "SEELE ponte de amigo"));
        assert_eq!(
            roteador
                .qualquer_porta_pedida
                .load(std::sync::atomic::Ordering::SeqCst),
            0,
            "outra porta de fora não serve ao repasse"
        );
    }

    #[tokio::test]
    async fn uma_porta_da_faixa_recusada_desfaz_as_outras_e_diz_qual() {
        let roteador = RoteadorFalso {
            ocupadas: vec![8391],
            ..Default::default()
        };
        let falha = mapear_faixa(&roteador, INTERNO, &(8390..=8392))
            .await
            .expect_err("a 8391 está tomada");
        assert!(
            matches!(&falha, FalhaAoAbrir::RoteadorRecusou(motivo) if motivo.contains("8391")),
            "{falha:?}"
        );
        assert_eq!(
            *roteador.apagadas.lock().unwrap(),
            vec![8390],
            "a faixa pela metade não fica no roteador"
        );
        assert_eq!(
            *roteador.externas_pedidas.lock().unwrap(),
            vec![8390, 8391],
            "parou na recusada"
        );
    }

    #[tokio::test]
    async fn uma_faixa_grande_demais_nem_e_pedida() {
        let roteador = RoteadorFalso::default();
        assert!(mapear_faixa(&roteador, INTERNO, &(8000..=9000))
            .await
            .is_err());
        assert!(roteador.externas_pedidas.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn devolver_a_faixa_apaga_so_as_regras_desta_maquina() {
        let roteador = RoteadorFalso {
            regras: Some(vec![
                (8390, "192.168.0.30"),
                (8391, "192.168.0.99"),
                (8392, "192.168.0.30"),
            ]),
            ..Default::default()
        };
        devolver_faixa(&roteador, INTERNO, &(8390..=8392)).await;
        assert_eq!(*roteador.apagadas.lock().unwrap(), vec![8390, 8392]);
    }

    #[test]
    fn a_ponte_tem_o_seu_nome_e_nenhuma_ancora() {
        assert_eq!(Papel::Repasse.descricao(), "SEELE ponte de amigo");
        assert_eq!(Papel::Repasse.ancora(), None);
    }
}
