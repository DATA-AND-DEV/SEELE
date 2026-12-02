//! O gerente de uma chegada: dar nome a cada etapa de uma conexão.
//!
//! Só existe do lado de **quem entra**. Quem hospeda sobe a escada do ADR 0022
//! uma vez, antes de existir par nenhum, e o que ela produz não é uma conexão —
//! é uma frase e uma lista de endereços para o `seele://`. Ciclo de vida com
//! começo, tentativas e fim só existe deste lado, e é por isso que as duas
//! metades não compartilham máquina de estados nenhuma: a costura entre elas
//! continua sendo o link e o `SEELE-ENC/1`.
//!
//! # O que este módulo conserta
//!
//! Um teste de campo com duas casas falhou e ninguém soube dizer **em que
//! ponto**, porque não havia ponto nomeado: quatro candidatos eram tentados em
//! série atrás de um spinner mudo, e o que sobrava no fim era um erro só — o de
//! um dos quatro. [`Etapa`] dá nome a cada instante dessa travessia e
//! [`Chegada::trilha`] os guarda em ordem, com o relógio, para que a pergunta
//! «tentei quatro candidatos, qual deu o quê» tenha resposta.
//!
//! A trilha **não acrescenta conhecimento**: todo endereço dentro dela já
//! estava com quem a lê, que o recebeu do que digitou, do convite, da lista de
//! conhecidos ou da resposta do quarto sobre o mesmo servidor. O custo de
//! privacidade continua em zero: nenhum deles é novo para quem vê a trilha, e o
//! endereço que o quarto devolve é o que ele **diz ser** do servidor que a
//! pessoa pediu. Um ponto hostil, ou quem ocupou a marca, pode apontar para
//! outro; quem decide se é o servidor é a impressão, conferida dentro do TLS.
//!
//! # Três estados que não existem aqui
//!
//! O desenho de fora que originou este ciclo assume ICE, e três dos estados
//! dele não descrevem nada que aconteça neste lado:
//!
//! - `DISCOVERING` e `CANDIDATES_FOUND` — quem entra não descobre candidato
//!   nenhum. Eles chegam prontos: do `seele://`, já ordenados e já truncados, da
//!   lista de conhecidos, ou da resposta do quarto sobre o mesmo servidor, que
//!   entra na frente (`crate::encontro::onde_mora_hoje`). A descoberta é do
//!   outro lado e aconteceu antes deste processo existir; ler uma resposta
//!   pronta não é descobrir.
//!
//!   Uma ligação pelo código lê a mesma resposta pronta, só que **dentro** da
//!   chegada: um código não carrega endereço nenhum, e a pergunta ao quarto é
//!   o primeiro passo dela, [`Etapa::Localizando`] ([`Chegada::para_o_codigo`]).
//! - `NAT_TRAVERSAL_FAILED` e `DISCOVERY_FAILED` — o que se observa é «todos os
//!   candidatos falharam». Atribuir isso ao furo é chute, e quem responde por
//!   quê é o diagnóstico do `connection --rede`, que mede em vez de supor.
//!
//! O quarto, `PATH_ESTABLISHED`, era inafirmável enquanto nada deste lado
//! aprendesse que o furo abriu. Deixou de ser: quem entra **pode ler** o
//! datagrama `FURO`, que vem do anfitrião. Ler o `FURO` não decide em quem se
//! confia: ele só antecipa o **instante** da tentativa, não escolhe para onde
//! conectar, e a conferência do aperto de mão continua a mesma. Ele virou
//! [`Etapa::CaminhoAberto`], com o que está escrito lá.
//!
//! # Uso único
//!
//! Uma [`Chegada`] atravessa uma vez e morre: [`Chegada::chegar`] consome o
//! objeto. Uma reconexão constrói outra, e é assim que ela passa a ter a lista
//! inteira de candidatos em vez do endereço único com que
//! [`crate::enlace::Enlace`] reconecta hoje.

use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ed25519_dalek::SigningKey;
use seele_proto::codigo::Codigo;
use seele_proto::uri::Bilhete;
use tokio::sync::watch;

use crate::client::ConnectError;
use crate::encontro::{FalhaAoLocalizar, Localizacao};
use crate::enlace::{Destino, DoQuarto, Enlace, Esperada};
use crate::tofu::PinStore;

/// O endereço de enfeite dos exemplares de [`Etapa::TODAS`].
///
/// `0.0.0.0:0` de propósito: quem ler um destes num log tem de reconhecer na
/// hora que está olhando para um exemplar de variante, e não para um candidato
/// que alguém tentou.
const EXEMPLO: SocketAddr = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0));

/// Onde uma chegada está.
///
/// Os nomes são **identificadores estáveis, nunca frases**, pela mesma regra de
/// `Degrau::nome()`: a frase que uma pessoa lê mora na casca — ADR 0012 e 0023
/// — e o Rust exporta o nome que a casca usa como chave. Renomear uma variante
/// daqui quebra a tela de todo mundo, e é para ser assim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Etapa {
    /// Ainda parada, com o convite lido e nada tentado.
    Parada {
        /// Quantos endereços o convite trouxe.
        candidatos: u8,
        /// O link trouxe `enc=` **e** o primeiro candidato tem impressão
        /// digital.
        ///
        /// É exatamente isso, e o nome diz as duas metades porque a bandeira
        /// não sabe mais do que elas. Em particular ela **não** promete que
        /// vai haver aviso: `crate::encontro::Batida::preparar` exige mais —
        /// impressão de pelo menos 16 caracteres, uma `Marca` que se deixe
        /// fazer com eles, um `bilhete.aviso()` que seja um endereço, o nome do
        /// ponto de encontro resolvido dentro do prazo, e um socket local que
        /// abra. Com o ponto de encontro fora do ar, ou com um nome que não
        /// resolve — os dois casos que a seção 1 do spec nomeia por escrito —
        /// esta bandeira continua verdadeira, [`Etapa::Avisando`] é publicada e
        /// nenhum datagrama sai.
        ///
        /// Isso não estraga nada, e é de propósito que fique escrito em vez de
        /// consertado aqui: nenhum endereço do convite depende do aviso, e a
        /// aresta que não existe (`Avisando → Desistiu`) é o que garante isso.
        /// Apertar a bandeira exigiria tentar `preparar` antes de publicar a
        /// etapa, o que é trabalho do passo seguinte da migração — quando o
        /// laço mudar de casa e esta camada passar a ver o envio.
        com_bilhete_e_impressao: bool,
    },
    /// Perguntando ao ponto de encontro onde a sala de um código mora.
    ///
    /// Só numa ligação ([`Chegada::para_o_codigo`]), que nasce parada com zero
    /// candidatos: um código não carrega endereço nenhum, e é o quarto quem dá
    /// os candidatos — as dicas de rede local e o servidor visto de fora.
    ///
    /// Por isso, ao contrário do aviso, esta etapa **pode** reprovar a chegada:
    /// `Localizando → Desistiu` existe, com o motivo em
    /// [`ConnectError::NaoLocalizou`]. Sem ponto, código não funciona; link com
    /// endereço continua funcionando.
    Localizando {
        /// O ponto de encontro a quem se pergunta: `host[:porta]`.
        ponto: String,
    },
    /// Avisando o ponto de encontro de que estamos chegando.
    Avisando {
        /// O ponto de encontro, como o convite o escreveu: `host[:porta]`.
        ponto: String,
    },
    /// Um aperto de mão correndo contra um endereço do convite.
    Tentando {
        /// Qual da lista, contando do zero.
        candidato: u8,
        /// De quantos.
        de: u8,
        /// O endereço.
        onde: SocketAddr,
        /// Um `LEVE` saiu pelo ponto de encontro por causa **deste** candidato.
        ///
        /// A metade da informação de que [`Caminho`] é feito, e a única que não
        /// se pode ler do endereço: `EnderecoPublico` e `FuroDeNat` são os dois
        /// IPv4 público, e o que os separa é o aviso. Sem este campo a tabela
        /// não é computável e a tela acabaria adivinhando.
        ///
        /// Verdadeiro quando `crate::enlace` conseguiu mandar o datagrama por
        /// este candidato — nem o bilhete sozinho, nem a intenção: o envio.
        /// Falso no candidato que não precisa de furo, no convite sem `enc=`, e
        /// no aviso que o sistema recusou. Ver `avisar_pelo_candidato`, que é
        /// quem decide, e a bandeira de [`Etapa::Parada`], que promete bem
        /// menos que isto.
        avisou: bool,
    },
    /// Um `FURO` com a marca certa chegou: o caminho até aqui abriu.
    ///
    /// **Marca não é autenticação**, e isso fica escrito no tipo em vez de num
    /// documento: os primeiros dígitos de uma impressão digital que já viaja no
    /// link não provam nada sobre quem mandou o pacote. Esta etapa não decide
    /// para onde conectar nem dispensa conferência nenhuma do aperto de mão —
    /// ela só antecipa o **instante** da tentativa, encurtando a espera do furo
    /// quando ele chega antes dela.
    CaminhoAberto {
        /// De onde o furo veio.
        onde: SocketAddr,
    },
    /// Quem recebe está sendo chamado: uma sala pessoal mandou `Tocando`
    /// (tarefa 16 da F7, o 6e do Plano 5).
    ///
    /// O candidato que tocou venceu a corrida: ninguém mais começa, e quem
    /// corria é largado, porque a mesma pessoa chegando por outro caminho seria
    /// um segundo toque. Daqui só se sai para [`Etapa::Dentro`], quando atendem,
    /// ou para [`Etapa::Desistiu`], com a razão da sala.
    Tocando {
        /// Qual da lista tocou, contando do zero: o índice da [`Etapa::Tentando`]
        /// dele.
        candidato: u8,
        /// O prazo do toque que a sala mandou, em segundos.
        prazo_s: u16,
    },
    /// Dentro: o aperto de mão terminou e há sessão.
    Dentro,
    /// Quem liga desistiu antes de entrar (tarefa 16 da F7, o
    /// `cancelar_ligacao`): a chegada em voo foi largada inteira.
    ///
    /// **Uma etapa própria, e não um [`Etapa::Desistiu`]**: a máquina proíbe
    /// `Avisando → Desistiu` (o aviso nunca reprova uma chegada) e só deixa o
    /// último candidato desistir. Quem cancela no meio da corrida quebraria as
    /// duas regras, e elas continuam valendo para o que é falha. Daqui não se
    /// sai.
    Cancelada,
    /// Nenhum candidato entrou, e este é o motivo.
    ///
    /// Carrega o [`ConnectError`] que já existe, inteiro. Achatar `PinChanged`
    /// e `InviteMismatch` num «falhou» apagaria o alarme do ADR 0003: são os
    /// dois erros desta lista que **não são de rede**.
    Desistiu(ConnectError),
}

impl Etapa {
    /// Um exemplar de cada etapa que esta máquina pode publicar.
    ///
    /// # Por que uma lista, e não três
    ///
    /// Havia três: esta, o array do teste de conformidade e a lista do guarda
    /// da casca — as três escritas à mão, e **nenhuma ligada ao enum**. Uma
    /// variante nova atravessava o `seele-ffi` e caía no «falha que esta tela
    /// não sabe nomear» no meio de uma conexão que ia bem, sem que teste nenhum
    /// acendesse: o compilador cobra o braço de [`Etapa::nome`] e a travessia
    /// do `seele-ffi`, e não cobra lista nenhuma escrita à mão.
    ///
    /// As outras duas agora leem esta. A da casca chega por
    /// `seele_ffi::ConnectStage::todas`, porque o ADR 0002 não deixa
    /// `apps/seele-app` ver o núcleo — e é por isso que a versão anterior
    /// disto, que dizia existir «para a casca poder cobrar cobertura total»,
    /// não podia cumprir o que prometia.
    ///
    /// O buraco não fechou; ele passou a ser **um só**, e tem guarda:
    /// `estados.rs` confere que esta lista tem uma entrada por braço do `match`
    /// de [`Etapa::nome`], que é o que o compilador cobra de verdade. Uma
    /// variante nova que não entre aqui acende lá.
    ///
    /// Os valores são de exemplo e não significam nada — o que se lê deles é a
    /// variante.
    pub const TODAS: [Self; 9] = [
        Self::Parada {
            candidatos: 0,
            com_bilhete_e_impressao: false,
        },
        Self::Localizando {
            ponto: String::new(),
        },
        Self::Avisando {
            ponto: String::new(),
        },
        Self::Tentando {
            candidato: 0,
            de: 0,
            onde: EXEMPLO,
            avisou: false,
        },
        Self::CaminhoAberto { onde: EXEMPLO },
        Self::Tocando {
            candidato: 0,
            prazo_s: 0,
        },
        Self::Dentro,
        Self::Desistiu(ConnectError::Unreachable),
        Self::Cancelada,
    ];

    /// O nome estável que atravessa para a casca.
    #[must_use]
    pub fn nome(&self) -> &'static str {
        match self {
            Self::Parada { .. } => "Parada",
            Self::Localizando { .. } => "Localizando",
            Self::Avisando { .. } => "Avisando",
            Self::Tentando { .. } => "Tentando",
            Self::CaminhoAberto { .. } => "CaminhoAberto",
            Self::Tocando { .. } => "Tocando",
            Self::Dentro => "Dentro",
            Self::Desistiu(_) => "Desistiu",
            Self::Cancelada => "Cancelada",
        }
    }

    /// Se desta etapa se pode ir para a que tem este nome.
    ///
    /// A máquina inteira em uma função pura, para ela ser conferível sem socket
    /// nenhum. O destino entra como nome e não como valor porque a legalidade
    /// não depende do conteúdo do destino — depende de onde se está.
    ///
    /// # A ausência que é requisito: não existe `Avisando → Desistiu`
    ///
    /// Um ponto de encontro fora do ar, um nome que não resolve, um convite sem
    /// impressão digital — **nenhum deles pode reprovar uma chegada**, porque
    /// nenhum endereço do convite depende dele. O degrau 4 é o de cima da
    /// escada, e perdê-lo não perde os de baixo. Hoje isso é garantido por um
    /// prazo de 600 ms lá em `crate::encontro`; aqui é uma transição que não se
    /// pode escrever, que é mais barato de conferir e não depende do relógio.
    ///
    /// # A linha do spec que esta máquina passou a cobrar
    ///
    /// «Do **último** candidato para `Desistiu`». Ela era frouxa aqui, e a
    /// razão era de observação: [`Chegada::chegar`] via o primeiro candidato e
    /// o fim, e não os do meio, então o índice do último não existia para ser
    /// comparado. **Essa precondição foi cumprida** — o laço de
    /// [`crate::enlace::Enlace`] passou a contar cada candidato com o índice
    /// dele ([`crate::enlace::Tentativa`]) —, e a regra é cobrada:
    /// `Tentando{i} → Desistiu` exige `i + 1 == de`.
    ///
    /// O que ela pega é uma desistência anunciada com candidatos ainda por
    /// tentar, que é a forma que um passo perdido no meio do caminho toma
    /// quando ele chega aqui.
    ///
    /// # A linha que continua frouxa, e por um motivo que não é observação
    ///
    /// A tabela diz `Tentando|CaminhoAberto → Tentando{i+1}`. Aqui
    /// `Tentando → Tentando` vale com **qualquer** índice, inclusive o mesmo, e
    /// o mesmo para `CaminhoAberto → Tentando`. O motivo agora é outro: **o
    /// destino entra como nome e não como valor**, então o índice de destino
    /// não está nesta função para ser comparado com nada.
    ///
    /// E isso é a forma da função, não um acidente dela: a legalidade de sair
    /// de onde se está não depende do conteúdo de aonde se vai, e passar o
    /// destino inteiro faria o `match` casar sobre dois valores para cobrar uma
    /// única aresta. A conta `i + 1` é sequencial por construção — o laço conta
    /// com `enumerate` —, e quem a quebrasse quebraria antes o índice que a
    /// regra de cima já cobra.
    ///
    /// Nenhuma das duas afrouxa a ausência que é requisito, que é a de cima.
    ///
    /// # As arestas de uma ligação
    ///
    /// `Parada → Localizando` só com zero candidatos: é a forma com que
    /// [`Chegada::para_o_codigo`] nasce, e um convite com endereços não
    /// pergunta ao quarto antes da corrida. De `Localizando` sai-se para
    /// `Avisando`, para `Tentando` ou para `Desistiu`, e esta última é honesta
    /// pela razão oposta à do aviso: numa ligação, os candidatos **dependem**
    /// do quarto.
    ///
    /// `Tocando` vem de uma tentativa, e dele só se sai para `Dentro` ou para
    /// `Desistiu`, de qualquer candidato: quem tocou levou a corrida, e não há
    /// próximo a tentar. Uma `Tentando` depois dele seria um segundo toque.
    ///
    /// # Cancelar
    ///
    /// `Cancelada` sai de qualquer etapa que não é fim, e de nenhuma que é:
    /// quem liga desiste quando quer, até entrar. As regras de cima continuam
    /// sendo sobre falhas, e é por isso que cancelar não passa por `Desistiu`.
    #[must_use]
    pub fn transicao_legal(atual: &Self, para: &str) -> bool {
        match (atual, para) {
            // Só com `enc=` no link e impressão digital no primeiro
            // candidato, que é o que a bandeira sabe — e não mais que isso.
            // Ver o que ela promete, e o que ela não promete, em `Parada`.
            (
                Self::Parada {
                    com_bilhete_e_impressao: true,
                    ..
                },
                "Avisando",
            ) => true,
            // Sem candidato nenhum não há o que tentar. É a única desistência
            // que não passa por uma tentativa, e ela é honesta: um convite sem
            // endereço não tem aonde chegar.
            (Self::Parada { candidatos, .. }, "Tentando") => *candidatos > 0,
            (Self::Parada { candidatos: 0, .. }, "Desistiu" | "Localizando") => true,
            (Self::Localizando { .. }, "Avisando" | "Tentando" | "Desistiu") => true,
            (Self::Avisando { .. }, "Tentando") => true,
            // Só do último candidato. Uma desistência com endereços ainda por
            // tentar é a forma que um passo perdido toma quando chega aqui —
            // ver a seção sobre esta linha no doc.
            //
            // Em `u16` porque os dois campos saturam em `u8::MAX`: um convite de
            // mais de 255 endereços não existe, e `candidato + 1` em `u8` seria
            // um estouro à espera dele.
            (Self::Tentando { candidato, de, .. }, "Desistiu") => {
                u16::from(*candidato) + 1 == u16::from(*de)
            }
            (Self::Tentando { .. }, "CaminhoAberto" | "Tentando" | "Tocando" | "Dentro") => true,
            (Self::CaminhoAberto { .. }, "Tentando" | "Tocando" | "Dentro" | "Desistiu") => true,
            (Self::Tocando { .. }, "Dentro" | "Desistiu") => true,
            (Self::Dentro | Self::Desistiu(_) | Self::Cancelada, "Cancelada") => false,
            (_, "Cancelada") => true,
            _ => false,
        }
    }
}

/// Por qual caminho a conversa saiu, depois que ela saiu.
///
/// Quatro nomes estáveis, no padrão de `Degrau::nome()` e pela mesma regra de
/// [`Etapa`]: a frase que uma pessoa lê mora na casca (ADR 0012 e 0023), e o
/// Rust exporta a chave.
///
/// **Não é a escada do ADR 0022, e não podia ser.** A escada tem cinco degraus
/// e é o que **quem hospeda** conseguiu anunciar, antes de existir par nenhum;
/// isto é por onde **quem entra** de fato passou, e só existe depois de haver
/// sessão. Dois dos nomes se repetem entre as duas listas — `FuroDeNat` e
/// `Ipv6Direto` — e são fatos diferentes sobre lados diferentes, o que é por que
/// a casca os arquiva em dicionários separados.
///
/// # De onde estes quatro saem
///
/// De duas coisas, e só delas, porque só elas quem entra sabe:
///
/// 1. **a forma do endereço que venceu** — privado, IPv6 global ou IPv4 público;
/// 2. **se um `LEVE` saiu por aquele candidato**, que é decisão desta camada e
///    está gravada em [`Etapa::Tentando`].
///
/// | o que venceu | `LEVE` saiu por ele? | nome |
/// |---|---|---|
/// | endereço privado | não | [`Caminho::RedeLocal`] |
/// | IPv6 global | — | [`Caminho::Ipv6Direto`] |
/// | IPv4 público | não | [`Caminho::EnderecoPublico`] |
/// | IPv4 público | **sim** | [`Caminho::FuroDeNat`] |
///
/// `EnderecoPublico` e `FuroDeNat` **não se distinguem pela forma do endereço**:
/// os dois são IPv4 público. O que os separa é o aviso.
///
/// # O grau de certeza, escrito aqui porque não é «prova»
///
/// Mandar um `LEVE` não prova que o furo abriu. A conexão pode ter subido por um
/// caminho que já estava aberto — uma porta mapeada no roteador, um NAT de cone
/// cheio, um endereço que nunca precisou de furo nenhum. O que `FuroDeNat`
/// afirma é o que se observou: **o candidato que venceu é público, e nós
/// avisamos por ele**. Evidência forte, e não prova.
///
/// É o **mesmo grau de certeza** com que o anfitrião declara `Degrau::FuroDeNat`
/// do outro lado — e é por isso que a frase daquele degrau diz «deve funcionar»
/// e não «funciona». Quem provaria é o datagrama `FURO`, e quem o lê é o
/// `seele-udp`, que vem depois do portão de campo e pode nem ser construído.
/// Enquanto ele não existir, isto é o que há; e isto é muito melhor que
/// «DIRECT», que apagaria a distinção inteira — em `FuroDeNat` a conversa **é**
/// direta, e alguém soube que ela existe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Caminho {
    /// O endereço que venceu não é roteável fora daqui: a mesma rede, ou a
    /// mesma máquina.
    ///
    /// # Loopback conta — **na forma escrita**, e não na mapeada
    ///
    /// `127.0.0.1:8383` sai como `RedeLocal`. `[::ffff:127.0.0.1]:8383` **não**:
    /// ele sai como [`Caminho::EnderecoPublico`], ou como
    /// [`Caminho::FuroDeNat`] se o link trouxer `enc=`.
    ///
    /// Não é descuido, é consistência comprada de propósito. [`Caminho::de`]
    /// faz **a mesma** pergunta que decide se o `LEVE` sai — `e_publico`, que
    /// testa loopback no endereço como ele está escrito. Canonizar aqui daria
    /// uma classificação mais bonita e duas respostas diferentes para o mesmo
    /// endereço: o laço mandaria o aviso e a tela diria que ninguém precisou
    /// dele. Entre a pureza e as duas metades concordarem, concordar vale mais.
    ///
    /// O preço não custa segurança, e é o mesmo argumento que `e_publico` já
    /// carrega: o candidato decide apenas **se** o `LEVE` sai, nunca **para
    /// onde** o anfitrião fura — o destino do furo é `bilhete.aviso()`, fixado
    /// em `crate::encontro::Batida::preparar`. Um candidato mal classificado não
    /// redireciona pacote contra terceiro nenhum.
    ///
    /// # O caso real em que isso aparece
    ///
    /// Um servidor cujo ponto de encontro roda **na mesma máquina**, atrás de um
    /// socket de pilha dupla — o arranjo de quem hospeda na máquina de
    /// desenvolvimento. O ponto observa a origem de quem bateu como
    /// `::ffff:127.0.0.1` e publica isso no convite;
    /// `alcance::anunciar_com_porta` empurra o endereço refletido para a lista
    /// conferindo só a família, sem filtro de loopback nenhum.
    ///
    /// Quem entra por aquele link vê no rodapé **`FURO DE NAT`** sobre uma
    /// conversa que nunca saiu da máquina. A frase não é falsa no que ela
    /// afirma — o candidato é público para esta classificação, e nós avisamos
    /// por ele —, e é o mesmo grau de certeza do resto: evidência do que se
    /// observou, e não prova do que aconteceu. Em campo, entre duas casas, o
    /// arranjo não existe.
    RedeLocal,
    /// Um endereço IPv6 global respondeu, e não houve NAT no caminho.
    ///
    /// Vale **com ou sem** aviso, e a assimetria com o IPv4 é deliberada: um
    /// `LEVE` sai por qualquer candidato público, IPv6 inclusive, mas o que o
    /// anfitrião abre lá é buraco de firewall e não tradução de endereço.
    /// Chamar isso de `FuroDeNat` poria a palavra NAT onde não houve NAT.
    Ipv6Direto,
    /// Um IPv4 público respondeu sem que precisássemos avisar ninguém.
    ///
    /// O degrau que uma porta mapeada no roteador produz, e o que um servidor com
    /// endereço próprio produz sempre.
    EnderecoPublico,
    /// Um IPv4 público respondeu, e avisamos o ponto de encontro por ele.
    ///
    /// A leitura honesta está no cabeçalho do enum: evidência forte, não prova.
    FuroDeNat,
}

impl Caminho {
    /// Um exemplar de cada caminho, para quem precisa cobrir todos.
    ///
    /// Pela mesma regra de [`Etapa::TODAS`], e pelo mesmo motivo: a casca cobra
    /// cobertura de frase contra uma lista, e uma lista escrita à mão que o
    /// compilador não liga ao enum deixa uma variante nova atravessar calada.
    /// O guarda desta é `estados.rs`, que a confere contra os braços do `match`
    /// de [`Caminho::nome`] — que é o que o compilador cobra de verdade.
    pub const TODOS: [Self; 4] = [
        Self::RedeLocal,
        Self::Ipv6Direto,
        Self::EnderecoPublico,
        Self::FuroDeNat,
    ];

    /// O nome estável que atravessa para a casca.
    #[must_use]
    pub fn nome(&self) -> &'static str {
        match self {
            Self::RedeLocal => "RedeLocal",
            Self::Ipv6Direto => "Ipv6Direto",
            Self::EnderecoPublico => "EnderecoPublico",
            Self::FuroDeNat => "FuroDeNat",
        }
    }

    /// A tabela do cabeçalho, em código.
    ///
    /// `avisou` é lido **depois** da forma, e só quando ela é IPv4 público: é a
    /// única linha da tabela em que a forma não decide sozinha.
    #[must_use]
    pub fn de(onde: SocketAddr, avisou: bool) -> Self {
        // A mesma pergunta que decide se um `LEVE` sai, feita pela mesma
        // função: privado, loopback, sem destino e multicast são todos «nada
        // atravessou a internet». Duplicar o critério aqui deixaria os dois
        // discordarem, e o desacordo apareceria como uma tela dizendo
        // `EnderecoPublico` sobre um `192.168.x.x`.
        if !crate::enlace::e_publico(onde.ip()) {
            return Self::RedeLocal;
        }
        // Na forma canônica: um `::ffff:203.0.113.7` é IPv4 público escrito de
        // outro jeito, e é **a forma comum** — é assim que o ponto de encontro
        // reflete a origem de quem está atrás de pilha dupla. Sem canonizar,
        // todo candidato refletido viraria `Ipv6Direto`.
        match onde.ip().to_canonical() {
            IpAddr::V6(_) => Self::Ipv6Direto,
            IpAddr::V4(_) if avisou => Self::FuroDeNat,
            IpAddr::V4(_) => Self::EnderecoPublico,
        }
    }
}

/// Por qual caminho esta trilha saiu, se ela saiu.
///
/// `None` é a resposta certa em três casos, e nos três a casca não escreve nada:
/// uma trilha vazia, uma chegada que não chegou, e uma que chegou sem nenhuma
/// tentativa registrada. **Inventar um nome quando não se sabe é a mentira
/// confiante que o ADR 0022 existe para não produzir** — e «DIRECT», o nome que
/// se inventaria, é justamente o que apaga a distinção que importa.
///
/// Lê a **última** [`Etapa::Tentando`] antes de [`Etapa::Dentro`], que é a que
/// venceu: as anteriores falharam, e o laço só publica um passo por candidato.
///
/// **Menos quando alguém tocou** (tarefa 16 da F7): quem venceu é o candidato
/// da [`Etapa::Tocando`], e a última tentativa pode ser de outro, que começou
/// antes do toque e foi largado nele.
#[must_use]
pub fn caminho(trilha: &[Passo]) -> Option<Caminho> {
    let dentro = trilha
        .iter()
        .rposition(|passo| passo.etapa == Etapa::Dentro)?;
    let antes = trilha.get(..dentro)?;
    let quem_tocou = antes.iter().rev().find_map(|passo| match passo.etapa {
        Etapa::Tocando { candidato, .. } => Some(candidato),
        _ => None,
    });
    antes.iter().rev().find_map(|passo| match &passo.etapa {
        Etapa::Tentando {
            candidato,
            onde,
            avisou,
            ..
        } if quem_tocou.is_none_or(|tocou| tocou == *candidato) => {
            Some(Caminho::de(*onde, *avisou))
        }
        Etapa::Tentando { .. }
        | Etapa::Parada { .. }
        | Etapa::Localizando { .. }
        | Etapa::Avisando { .. }
        | Etapa::CaminhoAberto { .. }
        | Etapa::Tocando { .. }
        | Etapa::Dentro
        | Etapa::Desistiu(_)
        | Etapa::Cancelada => None,
    })
}

/// Uma etapa e quando ela aconteceu.
///
/// Um por transição, **nunca por retentativa interna**: o aviso que sai três
/// vezes por candidato é um passo só, porque quem lê a trilha está perguntando
/// por onde a conexão passou e não quantos pacotes saíram.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passo {
    /// Onde a chegada estava.
    pub etapa: Etapa,
    /// Quanto tempo depois do começo desta chegada.
    pub em: Duration,
}

/// Uma travessia, do convite lido até a sessão — ou até o motivo de não haver.
///
/// De uso único: [`Chegada::chegar`] consome o objeto. Ver o cabeçalho do
/// módulo.
pub struct Chegada {
    /// Os endereços do convite, na ordem em que o anfitrião os ordenou.
    destinos: Vec<Destino>,
    /// O ponto de encontro do link, quando ele trouxe um.
    bilhete: Option<Bilhete>,
    /// O relógio de que a trilha mede as distâncias.
    nascida: Instant,
    /// Por onde esta chegada passou, em ordem.
    trilha: Vec<Passo>,
    /// Para quem acompanha ao vivo.
    estado: watch::Sender<Etapa>,
    /// Numa ligação, o que se pergunta ao quarto antes da corrida. Consumido
    /// por [`Chegada::chegar`].
    pelo_codigo: Option<PeloCodigo>,
    /// Na volta a um servidor guardado, o quarto perguntado **junto** com a
    /// corrida. Ver [`Chegada::com_o_quarto`].
    quarto: Option<Quarto>,
    /// Na entrada pelo código de um servidor, o modelo dos candidatos e o
    /// ponto a quem chamar. Consumido por [`Chegada::chegar`]. Ver
    /// [`Chegada::para_o_codigo_do_servidor`].
    pelo_ponto: Option<PeloPonto>,
    /// Quem dá os relays, quando o caminho direto não abrir. Ver
    /// [`Chegada::com_relays`].
    relays: Option<crate::enlace::FonteDeRelays>,
}

/// O que a entrada pelo código de um servidor sabe antes do `AQUI` (ADR
/// 0069): como os endereços que o ponto der viram candidatos, e a quem chamar.
struct PeloPonto {
    /// O destino cujas regras os endereços do `AQUI` herdam. O endereço dele
    /// não é discado.
    modelo: Destino,
    /// O ponto de encontro; `None` quando `$SEELE_ENCONTRO` o desligou.
    ponto: Option<String>,
}

/// O quarto do ponto de encontro, para quem volta a um servidor guardado: com
/// que impressão perguntar onde ele mora hoje, e como o endereço que o quarto
/// der vira candidato.
pub struct Quarto {
    impressao: String,
    candidato: Box<dyn Fn(SocketAddr) -> Destino + Send + Sync>,
}

impl Quarto {
    /// `impressao` é a conferida: a do link desta sessão, ou a que a lista
    /// guardou. `candidato` monta o destino de um endereço do jeito que quem
    /// chama monta os outros (na FFI, `build_destino`): o endereço de hoje é um
    /// candidato que ninguém escolheu, e a conferência dele é a dos outros.
    #[must_use]
    pub fn novo(
        impressao: impl Into<String>,
        candidato: impl Fn(SocketAddr) -> Destino + Send + Sync + 'static,
    ) -> Self {
        Self {
            impressao: impressao.into(),
            candidato: Box::new(candidato),
        }
    }
}

/// O que uma ligação sabe antes de localizar a sala: o código, a quem
/// perguntar, e com que nome aparecer.
struct PeloCodigo {
    codigo: Codigo,
    /// O ponto de encontro; `None` quando `$SEELE_ENCONTRO` o desligou.
    ponto: Option<String>,
    apelido: String,
}

impl std::fmt::Debug for Chegada {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Sem o código: ele é de quem se procura, e o log do quarto também
        // não o escreve.
        formatter
            .debug_struct("Chegada")
            .field("candidatos", &self.destinos.len())
            .field("bilhete", &self.bilhete.is_some())
            .field("passos", &self.trilha.len())
            .field("pelo_codigo", &self.pelo_codigo.is_some())
            .field("quarto", &self.quarto.is_some())
            .field("pelo_ponto", &self.pelo_ponto.is_some())
            .finish()
    }
}

impl Chegada {
    /// Uma chegada parada, com o convite já lido.
    ///
    /// Nada de rede acontece aqui: o relógio começa a correr e a trilha ganha o
    /// primeiro passo, que é [`Etapa::Parada`].
    #[must_use]
    pub fn nova(destinos: Vec<Destino>, bilhete: Option<Bilhete>) -> Self {
        let candidatos = u8::try_from(destinos.len()).unwrap_or(u8::MAX);
        // As duas metades que a bandeira nomeia, e nada além delas: se o
        // aviso vai mesmo sair é `Batida::preparar` quem decide, e ela decide
        // depois daqui. Ver `Etapa::Parada`.
        let com_bilhete_e_impressao = bilhete.is_some()
            && destinos
                .first()
                .is_some_and(|destino| destino.impressao_esperada().is_some());
        let parada = Etapa::Parada {
            candidatos,
            com_bilhete_e_impressao,
        };
        let (estado, _) = watch::channel(parada.clone());
        Self {
            destinos,
            bilhete,
            nascida: Instant::now(),
            trilha: vec![Passo {
                etapa: parada,
                em: Duration::ZERO,
            }],
            estado,
            pelo_codigo: None,
            quarto: None,
            pelo_ponto: None,
            relays: None,
        }
    }

    /// Esta chegada pergunta ao quarto onde o servidor mora hoje **junto** com
    /// a corrida, e não antes dela (a pendência 55).
    ///
    /// Antes, quem voltava a um servidor guardado perguntava primeiro, e só
    /// depois corria: até 1,5 s de prazo do quarto, pagos também por quem estava
    /// na mesma casa, com o ponto ou o DNS mudos. Agora:
    ///
    /// - quem não precisa de furo começa na hora, e quem já ganhava continua
    ///   ganhando sem esperar o quarto;
    /// - quem precisa de furo espera a resposta, como esperava, e avisa a escuta
    ///   de hoje quando o quarto a confirma
    ///   ([`crate::encontro::bilhete_desta_volta`]);
    /// - o endereço de hoje entra na corrida quando chega, se não é nenhum dos
    ///   que já correm (pela chave de pino), e a trilha o conta.
    ///
    /// Só vale com bilhete: o ponto é o dele. Sem bilhete, ou com uma impressão
    /// que não dá marcas, a chegada é a de sempre.
    #[must_use]
    pub fn com_o_quarto(mut self, quarto: Quarto) -> Self {
        self.quarto = Some(quarto);
        self
    }

    /// **Esta chegada pode passar por um relay** (desenho de alcance): quando o
    /// anfitrião atendeu pelo ponto e nem o caminho que o ponto viu nem o IPv6
    /// abriram, `relays` é chamada, o primeiro relay que alocar é usado, e quem
    /// liga chama de novo com o endereço nele (a volta pelo relay,
    /// `enlace::pelo_relay`). Uma chegada que abre direto nunca chama `relays`.
    ///
    /// Vale para o que passa pelo ponto: a ligação pelo código de uma pessoa, a
    /// entrada pelo código de um servidor e o convite com bilhete.
    #[must_use]
    pub fn com_relays(mut self, relays: crate::enlace::FonteDeRelays) -> Self {
        self.relays = Some(relays);
        self
    }

    /// Uma ligação parada: o código de uma pessoa, ainda sem endereço nenhum.
    ///
    /// Nasce em [`Etapa::Parada`] com zero candidatos. Os candidatos vêm do
    /// quarto, em [`Chegada::chegar`]: [`Etapa::Localizando`] pergunta onde a
    /// sala mora, e a resposta vira a lista — as dicas de rede local primeiro,
    /// o servidor visto de fora depois, todos conferidos pelo código dentro do
    /// TLS (ADR 0060) —, e o bilhete do `LEVE`, com a escuta que o quarto deu.
    ///
    /// `ponto` é o de [`crate::encontro::ponto_de_quem_liga`] na produção, e o
    /// do teste nos testes. `None` desiste com
    /// [`FalhaAoLocalizar::SemPonto`], sem perguntar a ninguém.
    #[must_use]
    pub fn para_o_codigo(codigo: Codigo, ponto: Option<String>, apelido: String) -> Self {
        let mut chegada = Self::nova(Vec::new(), None);
        chegada.pelo_codigo = Some(PeloCodigo {
            codigo,
            ponto,
            apelido,
        });
        chegada
    }

    /// **A entrada pelo código de um servidor** (ADR 0069), parada: ainda sem
    /// endereço nenhum.
    ///
    /// Nasce em [`Etapa::Parada`] com zero candidatos, como uma ligação. Em
    /// [`Chegada::chegar`], [`Etapa::Localizando`] chama o servidor pelo ponto
    /// (o `CHAMA` do degrau 4, com as marcas que `modelo` dá) e os endereços
    /// do `AQUI` viram os candidatos, cada um herdando as regras de `modelo`:
    /// a esperada ([`Esperada::CodigoDoServidor`] na primeira entrada, ou
    /// [`Esperada::Certificado`] com a impressão inteira na volta), a chave de
    /// pino, o apelido, o segredo e o aceite. O endereço do modelo não é
    /// discado. É o caminho de um convite com bilhete, sem os endereços do
    /// convite ([`Enlace::conectar_pelo_ponto`]).
    ///
    /// `ponto` é o [`crate::encontro::PONTO_PADRAO`] na produção, e o do teste
    /// nos testes. `None` desiste com [`FalhaAoLocalizar::SemPonto`], sem
    /// perguntar a ninguém.
    #[must_use]
    pub fn para_o_codigo_do_servidor(modelo: Destino, ponto: Option<String>) -> Self {
        let mut chegada = Self::nova(Vec::new(), None);
        chegada.pelo_ponto = Some(PeloPonto { modelo, ponto });
        chegada
    }

    /// Onde esta chegada está, agora e a cada mudança.
    ///
    /// Um `watch` e não uma fila: quem desenha quer o estado atual, e uma tela
    /// que ficou para trás não tem nada a ganhar desenhando as etapas antigas
    /// uma a uma. Quem quer a história inteira lê a trilha, que a guarda.
    #[must_use]
    pub fn acompanhar(&self) -> watch::Receiver<Etapa> {
        self.estado.subscribe()
    }

    /// Por onde esta chegada passou até agora.
    #[must_use]
    pub fn trilha(&self) -> &[Passo] {
        &self.trilha
    }

    /// Atravessa: tenta os candidatos do convite e devolve a sessão.
    ///
    /// # O que esta versão vê
    ///
    /// O laço de candidatos continua em [`crate::enlace::Enlace`], inteiro e sem
    /// uma linha movida — com o aviso por candidato, a repetição em tarefa de
    /// fundo e o prazo curto do candidato distante. O que mudou é que ele
    /// **conta o que está fazendo**: cada candidato, no instante em que a
    /// tentativa dele começa, e com o aviso já decidido. Antes desta tarefa esta
    /// camada observava o primeiro candidato e o fim, e os do meio atravessavam
    /// sem nome — a trilha dizia menos do que a pergunta que ela existe para
    /// responder.
    ///
    /// Nada aqui é inventado: um passo por candidato que o laço de fato tentou,
    /// publicado quando ele o tenta. O canal é ouvido **junto** com a conexão, e
    /// esvaziado depois dela, para que o último candidato — o que ganhou, ou o
    /// que perdeu por último — esteja na trilha antes de [`Etapa::Dentro`] ou de
    /// [`Etapa::Desistiu`].
    ///
    /// # Por que o `avisou` só existe aqui
    ///
    /// Porque é o laço quem manda o `LEVE`, e a resposta só existe depois do
    /// envio. Esta camada publicava a primeira tentativa **antes** de chamar o
    /// laço, então um `avisou` escrito ali seria sempre um chute — e é dele que
    /// [`Caminho`] é feito.
    ///
    /// # Errors
    ///
    /// [`Frustrada`], que é o [`ConnectError`] de sempre **mais a trilha**. O
    /// motivo escolhido é o mesmo de [`crate::enlace::Enlace::conectar_entre`]:
    /// o de quem respondeu, se algum respondeu.
    pub async fn chegar(
        self,
        chave: SigningKey,
        pins: Arc<dyn PinStore>,
    ) -> Result<Chegado, Frustrada> {
        self.chegar_ate(chave, pins, std::future::pending()).await
    }

    /// [`Self::chegar`], até `cancelado` ficar pronto: quem liga desistiu
    /// (tarefa 16 da F7, o `cancelar_ligacao`).
    ///
    /// Cancelar larga a chegada em voo inteira — a pergunta ao ponto de
    /// encontro, ou a corrida com todos os candidatos e o QUIC de cada um —, e a
    /// trilha acaba em [`Etapa::Cancelada`], com [`ConnectError::Cancelada`]
    /// como motivo. Uma sala que tocava vê a conexão fechar, que para ela é
    /// `ParouDeTocar(Cancelada)`.
    ///
    /// # Errors
    ///
    /// O mesmo de [`Self::chegar`], e [`ConnectError::Cancelada`].
    pub async fn chegar_ate(
        mut self,
        chave: SigningKey,
        pins: Arc<dyn PinStore>,
        cancelado: impl std::future::Future<Output = ()>,
    ) -> Result<Chegado, Frustrada> {
        tokio::pin!(cancelado);
        // O código de um servidor: a corrida inteira é a do degrau 4, sem
        // endereço nenhum de antes.
        if let Some(PeloPonto { modelo, ponto }) = self.pelo_ponto.take() {
            let Some(ponto) = ponto else {
                return Err(self.desistir(ConnectError::NaoLocalizou(FalhaAoLocalizar::SemPonto)));
            };
            self.marcar(Etapa::Localizando {
                ponto: ponto.clone(),
            });
            let (contando, mut tentativas) = tokio::sync::mpsc::unbounded_channel();
            let mut de = 0_u8;
            let conectando = Enlace::conectar_pelo_ponto(
                modelo,
                &ponto,
                chave,
                pins,
                contando,
                self.relays.clone(),
            );
            tokio::pin!(conectando);
            let resultado = loop {
                tokio::select! {
                    // `biased` pela razão da corrida de baixo: o passo sai ao
                    // vivo, e o esvaziamento garante que nenhum se perde.
                    biased;
                    Some(andamento) = tentativas.recv() => self.andou(andamento, &mut de),
                    () = &mut cancelado => break None,
                    resultado = &mut conectando => break Some(resultado),
                }
            };
            while let Ok(andamento) = tentativas.try_recv() {
                self.andou(andamento, &mut de);
            }
            return self.terminar(resultado);
        }
        // Numa ligação, o quarto vem antes da corrida: é ele quem dá os
        // candidatos. A consulta em paralelo com a rede local é dos servidores
        // guardados (a pendência 55), e não daqui.
        if let Some(pelo_codigo) = self.pelo_codigo.take() {
            let localizado = tokio::select! {
                biased;
                () = &mut cancelado => None,
                localizado = self.localizar(pelo_codigo) => Some(localizado),
            };
            match localizado {
                None => return Err(self.cancelar()),
                Some(Err(erro)) => return Err(self.desistir(erro)),
                Some(Ok(())) => {}
            }
        }

        let mut de = u8::try_from(self.destinos.len()).unwrap_or(u8::MAX);
        if self.destinos.is_empty() {
            // Um convite sem endereço nenhum. Ninguém chama assim, e desistir
            // com o motivo na mão é melhor que devolver uma chegada que não
            // consta de lugar nenhum.
            return Err(self.desistir(ConnectError::Unreachable));
        }

        // O aviso é publicado sob as mesmas condições em que ele sai — ver a
        // bandeira em `Etapa::Parada`. Que o `LEVE` de um candidato específico
        // tenha saído ou não é assunto do laço, e é ele quem responde, um
        // candidato por vez, no `avisou` de cada `Tentando`.
        if let Some(ponto) = self.ponto_a_avisar() {
            self.marcar(Etapa::Avisando { ponto });
        }

        let destinos = std::mem::take(&mut self.destinos);
        let bilhete = self.bilhete.clone();
        let (contando, mut tentativas) = tokio::sync::mpsc::unbounded_channel();
        // O quarto, quando esta chegada o pergunta: junto com a corrida, e com
        // a resposta entregue a ela quando vier.
        let consulta = self.consulta_ao_quarto();
        let ja_correm: Vec<String> = destinos
            .iter()
            .map(|destino| destino.chave_do_pin.clone())
            .collect();
        let (entrega, recebe) = tokio::sync::oneshot::channel();
        let mut entrega = consulta.is_some().then_some(entrega);
        let recebe = consulta.is_some().then_some(recebe);
        let mut perguntado = consulta.is_none();
        let perguntando = async move {
            match consulta {
                Some((ponto, marcas)) => {
                    crate::encontro::localizar3(&ponto, &marcas, crate::encontro::PRAZO_DO_QUARTO)
                        .await
                }
                None => std::future::pending().await,
            }
        };
        tokio::pin!(perguntando);
        let conectando = Enlace::conectar_entre_com_o_quarto(
            destinos,
            bilhete,
            chave,
            pins,
            contando,
            recebe,
            self.relays.clone(),
        );
        tokio::pin!(conectando);

        let resultado = loop {
            tokio::select! {
                // `biased` de propósito, e é sobre **quando** o passo é
                // publicado e não sobre se ele é: o esvaziamento lá embaixo
                // garante que nenhum se perde. Com a escolha aleatória do
                // `select!`, um candidato que entrou na fila enquanto a conexão
                // ficava pronta sairia às vezes ao vivo e às vezes em bloco no
                // fim — e a etapa ao vivo existe para acompanhar a travessia,
                // não para resumi-la depois.
                biased;
                Some(andamento) = tentativas.recv() => self.andou(andamento, &mut de),
                no_quarto = &mut perguntando, if !perguntado => {
                    perguntado = true;
                    if let Some(entrega) = entrega.take() {
                        let do_quarto = self.do_quarto(&no_quarto, &ja_correm);
                        // Um candidato a mais na conta: é por ela que a trilha
                        // sabe qual tentativa é a última, e só a última desiste.
                        if do_quarto.candidato.is_some() {
                            de = de.saturating_add(1);
                        }
                        // A corrida pode ter acabado neste mesmo instante; aí
                        // ninguém ouve, e não há o que entregar.
                        let _ = entrega.send(do_quarto);
                    }
                }
                // Depois dos passos já contados, e antes da conexão: um
                // cancelamento no mesmo instante em que ela fica pronta é a
                // vontade de quem apertou.
                () = &mut cancelado => break None,
                resultado = &mut conectando => break Some(resultado),
            }
        };
        // O que o laço mandou no mesmo instante em que terminou. Sem isto, o
        // candidato que venceu ficaria de fora da trilha justamente por ter
        // vencido — e é dele que sai o [`Caminho`].
        while let Ok(andamento) = tentativas.try_recv() {
            self.andou(andamento, &mut de);
        }
        self.terminar(resultado)
    }

    /// O fim de uma corrida: `None` é quem liga que desistiu, e o resto é a
    /// sessão ou o motivo de não haver.
    fn terminar(
        mut self,
        resultado: Option<Result<Enlace, ConnectError>>,
    ) -> Result<Chegado, Frustrada> {
        let Some(resultado) = resultado else {
            return Err(self.cancelar());
        };

        match resultado {
            Ok(enlace) => {
                self.marcar(Etapa::Dentro);
                Ok(Chegado {
                    enlace,
                    trilha: self.trilha,
                })
            }
            Err(erro) => Err(self.desistir(erro)),
        }
    }

    /// Publica o que o laço contou: um candidato que ele acabou de começar a
    /// tentar, ou o que tocou.
    ///
    /// Um candidato além da conta (os endereços que o `AQUI` do degrau 4 deu, e
    /// que nenhum convite trazia) aumenta a conta: é por ela que a trilha sabe
    /// qual tentativa é a última, e só a última desiste.
    fn andou(&mut self, andamento: crate::enlace::Andamento, de: &mut u8) {
        use crate::enlace::Andamento;
        match andamento {
            Andamento::Tentando(tentativa) => {
                *de = (*de).max(tentativa.candidato.saturating_add(1));
                self.marcar(Etapa::Tentando {
                    candidato: tentativa.candidato,
                    de: *de,
                    onde: tentativa.onde,
                    avisou: tentativa.avisou,
                });
            }
            Andamento::Tocando { candidato, prazo_s } => {
                self.marcar(Etapa::Tocando { candidato, prazo_s });
            }
        }
    }

    /// Pergunta ao quarto onde a sala do código mora, e faz da resposta os
    /// candidatos e o bilhete desta chegada.
    ///
    /// Pergunta o ENC/3 e o ENC/2 **juntos** (R6 da revisão): quem só é achado
    /// pelo ENC/2 está numa 0.16, e a chegada desiste com
    /// [`ConnectError::LinhaLegada`], que a tela traduz por «essa pessoa está
    /// no Servidor 1 (0.16)», com a ação de abrir a linha legada.
    async fn localizar(&mut self, pelo_codigo: PeloCodigo) -> Result<(), ConnectError> {
        let PeloCodigo {
            codigo,
            ponto,
            apelido,
        } = pelo_codigo;
        let Some(ponto) = ponto else {
            return Err(ConnectError::NaoLocalizou(FalhaAoLocalizar::SemPonto));
        };
        self.marcar(Etapa::Localizando {
            ponto: ponto.clone(),
        });
        let localizacao = match crate::encontro::localizar_com_a_linha(
            &ponto,
            &crate::encontro::Marcas::da_sala(&codigo),
            crate::encontro::PRAZO_DO_QUARTO,
        )
        .await
        {
            crate::encontro::LocalizacaoComLinha::Achada(achada) => achada,
            crate::encontro::LocalizacaoComLinha::NaLinhaUm => {
                return Err(ConnectError::LinhaLegada);
            }
            crate::encontro::LocalizacaoComLinha::NaoAchou(falha) => falha,
        };
        let (destinos, bilhete) = candidatos_da_sala(localizacao, codigo, &ponto, &apelido)
            .map_err(ConnectError::NaoLocalizou)?;
        self.destinos = destinos;
        self.bilhete = bilhete;
        Ok(())
    }

    /// O ponto e as marcas com que se pergunta ao quarto, quando esta chegada
    /// pergunta: com o quarto, com bilhete, e com uma impressão que dá marcas.
    fn consulta_ao_quarto(&self) -> Option<(String, crate::encontro::Marcas)> {
        let quarto = self.quarto.as_ref()?;
        let bilhete = self.bilhete.as_ref()?;
        let marcas = crate::encontro::Marcas::do_servidor(&quarto.impressao)?;
        Some((bilhete.ponto.clone(), marcas))
    }

    /// O que o quarto disse, para a corrida: o endereço de hoje como candidato,
    /// quando ele não é nenhum dos que já correm, e o bilhete desta volta.
    ///
    /// «Já corre» é pela chave de pino, que quem monta os candidatos escreve na
    /// forma canônica (na FFI, `chave_do_servidor`): o mesmo servidor com dois
    /// candidatos receberia dois apertos de mão e dois `Hello`, e um perdedor
    /// poderia desfazer o pin que o vencedor fixou.
    ///
    /// Desde a 0.17 o quarto é o do ENC/3 (`QUEM3`), e o bilhete não muda: o
    /// `CHAMA` vai ao ponto, que sabe a escuta de hoje sem ninguém dizer.
    fn do_quarto(&self, no_quarto: &Localizacao, ja_correm: &[String]) -> DoQuarto {
        let Some(quarto) = &self.quarto else {
            return DoQuarto::default();
        };
        let servidor = match no_quarto {
            Localizacao::Achada { servidor, .. } => *servidor,
            _ => None,
        };
        let candidato = servidor
            .map(|endereco| (quarto.candidato)(endereco))
            .filter(|destino| !ja_correm.contains(&destino.chave_do_pin));
        DoQuarto { candidato }
    }

    /// O ponto de encontro que vai ser avisado, se algum vai.
    ///
    /// Pela marca do primeiro destino, que é o que a batida usa: a de um
    /// servidor sai da impressão, e a de uma sala, do código.
    fn ponto_a_avisar(&self) -> Option<String> {
        let bilhete = self.bilhete.as_ref()?;
        self.destinos.first()?.marca_do_aviso()?;
        Some(bilhete.ponto.clone())
    }

    /// Fecha a chegada no motivo, e entrega a trilha a quem vai lê-la.
    /// Quem liga desistiu: a trilha acaba em [`Etapa::Cancelada`].
    fn cancelar(mut self) -> Frustrada {
        self.marcar(Etapa::Cancelada);
        Frustrada {
            motivo: ConnectError::Cancelada,
            trilha: self.trilha,
        }
    }

    fn desistir(mut self, motivo: ConnectError) -> Frustrada {
        self.marcar(Etapa::Desistiu(motivo.clone()));
        Frustrada {
            motivo,
            trilha: self.trilha,
        }
    }

    /// Publica uma transição, se ela existir nesta máquina.
    ///
    /// A conferência é aqui, e não num auxiliar que só o teste chama, porque é
    /// esta linha que faz de [`Etapa::transicao_legal`] uma regra em vez de uma
    /// opinião: uma aresta que a máquina não tem não entra na trilha nem sai no
    /// `watch`, e o passo que falta acende o teste que espera por ele.
    fn marcar(&mut self, etapa: Etapa) {
        let legal = self
            .trilha
            .last()
            .is_some_and(|passo| Etapa::transicao_legal(&passo.etapa, etapa.nome()));
        if !legal {
            tracing::error!(
                para = etapa.nome(),
                "uma transição que a máquina de estados da chegada não tem"
            );
            return;
        }
        self.trilha.push(Passo {
            etapa: etapa.clone(),
            em: self.nascida.elapsed(),
        });
        // `send` só falha quando não há ninguém ouvindo, que é o caso comum: a
        // trilha é o registro, e o `watch` é a comodidade de quem desenha.
        let _ = self.estado.send(etapa);
    }
}

/// Os candidatos de uma ligação, e o bilhete do `LEVE`, a partir do que o
/// quarto disse: ou o motivo de não haver onde conectar.
///
/// # A ordem: as dicas primeiro, o servidor depois
///
/// As dicas são os endereços de rede local da sala, e quem está na mesma casa
/// entra por elas sem precisar que o roteador faça *hairpin* — a volta de um
/// pacote para o endereço público da própria rede, que muito roteador
/// doméstico não faz. Para quem está em outra casa, uma dica não responde, e
/// a corrida passa ao servidor em 250 ms (RFC 8305): o custo de tentá-las
/// primeiro é esse, e só ele.
///
/// O servidor que repete uma dica não entra duas vezes.
///
/// # O que cada candidato leva
///
/// O código, como [`Esperada::Codigo`]: quem atender tem de ser a sala dele,
/// conferida dentro do TLS antes do `Hello` (ADR 0060). O nome TLS é o da
/// sala, e o pino é o `@CÓDIGO`. A sala não tem MOD, e nada a aceitar.
fn candidatos_da_sala(
    localizacao: Localizacao,
    codigo: Codigo,
    ponto: &str,
    apelido: &str,
) -> Result<(Vec<Destino>, Option<Bilhete>), FalhaAoLocalizar> {
    let (servidor, escuta, dicas) = match localizacao {
        Localizacao::Achada {
            servidor,
            escuta,
            dicas,
        } => (servidor, escuta, dicas),
        Localizacao::NinguemMora => return Err(FalhaAoLocalizar::NinguemMora),
        Localizacao::Enc2Calado => return Err(FalhaAoLocalizar::Enc2Calado),
        Localizacao::PontoRecusou => return Err(FalhaAoLocalizar::PontoRecusou),
        Localizacao::PontoMudo => return Err(FalhaAoLocalizar::PontoMudo),
        Localizacao::PontoNaoResolve => return Err(FalhaAoLocalizar::PontoNaoResolve),
    };

    let mut enderecos = dicas;
    if let Some(servidor) = servidor.filter(|servidor| !enderecos.contains(servidor)) {
        enderecos.push(servidor);
    }
    if enderecos.is_empty() {
        return Err(FalhaAoLocalizar::SoAEscuta);
    }

    let destinos = enderecos
        .into_iter()
        .map(|servidor| Destino {
            servidor,
            nome_tls: seele_proto::transport::NOME_DA_SALA.to_owned(),
            chave_do_pin: crate::confere_codigo::chave_do_pino(&codigo),
            apelido: apelido.to_owned(),
            segredo: None,
            esperada: Some(Esperada::Codigo(codigo)),
            // A bandeira é do TOFU por endereço, que uma ligação não usa: o
            // pino dela é o `@CÓDIGO`, e quem o confere é o `ConfereCodigo`.
            o_pino_prova_o_servidor: false,
            aceito: None,
        })
        .collect();

    // O bilhete leva o ponto do `CHAMA` do degrau 4 (o ponto sabe a escuta de
    // hoje, e o aviso do bilhete não é lido desde a 0.17). Um `SocketAddr`
    // escrito é sempre um endereço que o bilhete aceita; se um dia não for, o
    // log diz.
    let bilhete = escuta.or(servidor).and_then(|escuta| {
        Bilhete::novo(ponto.to_owned(), escuta.to_string())
            .inspect_err(|erro| {
                tracing::info!(
                    ?erro,
                    %escuta,
                    %ponto,
                    "ligação: a escuta que o quarto deu não coube no bilhete; nenhum LEVE sai"
                );
            })
            .ok()
    });
    Ok((destinos, bilhete))
}

/// Uma chegada que chegou: a sessão, e por onde ela passou.
///
/// Simétrico de [`Frustrada`], e pela mesma razão. A trilha sobrevivia à falha e
/// **morria com o sucesso**, o que deixava a pergunta «por qual caminho esta
/// conversa saiu» sem lugar de onde ser respondida — a [`Chegada`] é de uso
/// único e já morreu quando este valor existe. Quem quer o nome pronto chama
/// [`Chegado::caminho`]; quem quer a história inteira lê a trilha.
#[derive(Debug)]
pub struct Chegado {
    /// A sessão.
    pub enlace: Enlace,
    /// Por onde a chegada passou, em ordem, terminando em [`Etapa::Dentro`].
    pub trilha: Vec<Passo>,
}

impl Chegado {
    /// Por qual caminho esta conversa saiu.
    ///
    /// `None` quando a trilha não sabe dizer — e a casca, então, não escreve
    /// nada. Ver [`caminho`].
    #[must_use]
    pub fn caminho(&self) -> Option<Caminho> {
        caminho(&self.trilha)
    }
}

/// Uma chegada que não chegou: o motivo, e por onde ela passou.
///
/// A trilha é lida daqui e não do objeto porque a [`Chegada`] é de uso único e
/// já morreu quando este valor existe. Ela sobrevive à falha de propósito —
/// «tentei quatro candidatos, o primeiro deu prazo esgotado em 4 s, o quarto
/// recusou» é o dado que faltou quando o teste de campo das duas casas falhou.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frustrada {
    motivo: ConnectError,
    trilha: Vec<Passo>,
}

impl Frustrada {
    /// Por que não deu.
    #[must_use]
    pub fn motivo(&self) -> &ConnectError {
        &self.motivo
    }

    /// Por onde a chegada passou antes de acabar.
    #[must_use]
    pub fn trilha(&self) -> &[Passo] {
        &self.trilha
    }
}

impl From<Frustrada> for ConnectError {
    /// Para quem só quer o erro de sempre.
    fn from(frustrada: Frustrada) -> Self {
        frustrada.motivo
    }
}

impl std::fmt::Display for Frustrada {
    /// Para log e para `Error`, nunca para uma pessoa: a frase é da casca.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "{:?} depois de {} passos",
            self.motivo,
            self.trilha.len()
        )
    }
}

impl std::error::Error for Frustrada {}

#[cfg(test)]
mod tests {
    use super::*;

    fn destino(porta: u16) -> Destino {
        Destino {
            servidor: SocketAddr::from(([127, 0, 0, 1], porta)),
            nome_tls: "localhost".into(),
            chave_do_pin: format!("127.0.0.1:{porta}"),
            apelido: "pessoa".into(),
            segredo: None,
            esperada: Some(crate::enlace::Esperada::Certificado(
                "0123456789abcdef0123".into(),
            )),
            o_pino_prova_o_servidor: true,
            aceito: None,
        }
    }

    fn bilhete() -> Bilhete {
        let Ok(bilhete) = Bilhete::novo("encontro.exemplo:8384", "203.0.113.7:8383") else {
            panic!("o bilhete de teste deixou de ser um bilhete");
        };
        bilhete
    }

    #[test]
    fn uma_transicao_que_a_maquina_nao_tem_nao_entra_na_trilha() {
        // A conferência de `transicao_legal` tem de estar **na fiação**, e não
        // só num auxiliar que o teste chama: uma regra que só o teste consulta
        // é uma regra que a produção não tem.
        let mut chegada = Chegada::nova(vec![destino(1)], None);
        chegada.marcar(Etapa::Dentro);

        assert_eq!(
            chegada.trilha().len(),
            1,
            "`Parada → Dentro` não existe, e ainda assim foi publicada: {:?}",
            chegada.trilha()
        );
        assert!(matches!(
            chegada.trilha().first().map(|passo| &passo.etapa),
            Some(Etapa::Parada { .. })
        ));
    }

    #[test]
    fn um_convite_sem_impressao_digital_nao_promete_aviso_nenhum() {
        // Sem a impressão digital não sai datagrama nenhum — a marca do aviso é
        // feita dela. Publicar `Avisando` aqui seria a tela afirmando um degrau
        // que não vai acontecer, que é o mesmo defeito do log que dizia
        // «avisamos o ponto de encontro» com o envio recusado.
        let mut cego = destino(1);
        cego.esperada = None;
        let chegada = Chegada::nova(vec![cego], Some(bilhete()));

        assert!(chegada.ponto_a_avisar().is_none());
        assert!(
            matches!(
                chegada.trilha().first().map(|passo| &passo.etapa),
                Some(Etapa::Parada {
                    com_bilhete_e_impressao: false,
                    ..
                })
            ),
            "{:?}",
            chegada.trilha()
        );

        let com_impressao = Chegada::nova(vec![destino(1)], Some(bilhete()));
        assert_eq!(
            com_impressao.ponto_a_avisar().as_deref(),
            Some("encontro.exemplo:8384")
        );
    }

    #[test]
    fn a_trilha_mede_o_tempo_desde_o_comeco_e_nao_desde_o_passo_anterior() {
        // «O primeiro deu prazo esgotado em 4 s» é uma frase sobre o começo da
        // chegada. Medir desde o passo anterior daria a mesma trilha com outro
        // significado, e ninguém notaria lendo os números.
        let mut chegada = Chegada::nova(vec![destino(1)], None);
        std::thread::sleep(Duration::from_millis(20));
        chegada.marcar(Etapa::Tentando {
            candidato: 0,
            de: 1,
            onde: SocketAddr::from(([127, 0, 0, 1], 1)),
            avisou: false,
        });
        std::thread::sleep(Duration::from_millis(20));
        chegada.marcar(Etapa::Desistiu(ConnectError::Unreachable));

        let Some(primeiro) = chegada.trilha().get(1) else {
            panic!("a tentativa não entrou na trilha");
        };
        let Some(fim) = chegada.trilha().get(2) else {
            panic!("a desistência não entrou na trilha");
        };
        assert!(
            fim.em >= primeiro.em + Duration::from_millis(15),
            "o segundo passo teria de estar ao menos 20 ms depois do primeiro, e \
             está em {:?} contra {:?}",
            fim.em,
            primeiro.em
        );
    }

    /// Um passo qualquer, sem relógio: o que se lê dele é a etapa.
    fn passo(etapa: Etapa) -> Passo {
        Passo {
            etapa,
            em: Duration::ZERO,
        }
    }

    /// Uma tentativa contra `onde`, com ou sem aviso.
    fn tentando(onde: &str, avisou: bool) -> Passo {
        let Ok(onde) = onde.parse::<SocketAddr>() else {
            panic!("o endereço de teste `{onde}` não é um endereço");
        };
        passo(Etapa::Tentando {
            candidato: 0,
            de: 1,
            onde,
            avisou,
        })
    }

    #[test]
    fn sem_saber_o_caminho_a_casca_nao_escreve_nada() {
        // «DIRECT» não é dizível: a escada tem cinco degraus, e a distinção que
        // essa palavra apagaria é justamente a que importa — em `FuroDeNat` a
        // conversa é direta **e** alguém soube que ela existe.
        //
        // Inventar um nome quando não se sabe é a mentira confiante que o ADR
        // 0022 existe para não produzir. `None` é a resposta certa, e a casca
        // cala.
        assert_eq!(caminho(&[]), None);
        assert_eq!(
            caminho(&[passo(Etapa::Dentro)]),
            None,
            "chegar não diz por onde; quem diz é a tentativa que venceu"
        );
        assert_eq!(
            caminho(&[
                tentando("203.0.113.7:8383", true),
                passo(Etapa::Desistiu(ConnectError::Unreachable)),
            ]),
            None,
            "uma chegada que não chegou não saiu por caminho nenhum"
        );
    }

    #[test]
    fn a_forma_do_endereco_decide_o_caminho_e_o_aviso_desempata() {
        // A tabela da seção 5 do spec, inteira, e a linha que ela existe para
        // ter: `EnderecoPublico` e `FuroDeNat` são **os dois** IPv4 público, e o
        // que os separa é o aviso. Um `Caminho::de` que ignorasse `avisou`
        // continuaria certo em três das quatro linhas.
        let caminho_de = |onde: &str, avisou: bool| {
            let Ok(onde) = onde.parse::<SocketAddr>() else {
                panic!("o endereço de teste `{onde}` não é um endereço");
            };
            Caminho::de(onde, avisou).nome()
        };

        assert_eq!(caminho_de("192.168.1.5:8383", false), "RedeLocal");
        assert_eq!(caminho_de("[fd00::1]:8383", false), "RedeLocal");
        assert_eq!(caminho_de("127.0.0.1:8383", false), "RedeLocal");
        assert_eq!(caminho_de("[2001:db8::1]:8383", false), "Ipv6Direto");
        assert_eq!(caminho_de("203.0.113.7:8383", false), "EnderecoPublico");
        assert_eq!(caminho_de("203.0.113.7:8383", true), "FuroDeNat");

        // A forma mapeada é **o caso comum** do candidato refletido: é assim que
        // um ponto de encontro atrás de pilha dupla enxerga quem bateu. Sem
        // canonizar, todo candidato refletido viraria `Ipv6Direto` e a linha
        // acima nunca aconteceria em campo.
        assert_eq!(caminho_de("[::ffff:203.0.113.7]:8383", true), "FuroDeNat");
        assert_eq!(caminho_de("[::ffff:192.168.1.5]:8383", false), "RedeLocal");

        // Um IPv6 global avisado continua sendo IPv6 direto: o `LEVE` sai por
        // qualquer candidato público, mas o que o anfitrião abre lá é buraco de
        // firewall, e não tradução de endereço nenhuma.
        assert_eq!(caminho_de("[2001:db8::1]:8383", true), "Ipv6Direto");

        // O loopback **mapeado** não é rede local, e a assimetria com a linha
        // do `127.0.0.1` acima é uma decisão que fica presa aqui em vez de ficar
        // só no doc. `Caminho::de` faz a mesma pergunta que decide se o `LEVE`
        // sai, e ela testa loopback na forma escrita; canonizar daria uma
        // classificação mais bonita e duas respostas diferentes para o mesmo
        // endereço — o laço avisando e a tela dizendo que ninguém precisou.
        //
        // Quem paga é o arranjo em que o ponto de encontro roda na mesma
        // máquina, atrás de pilha dupla. Ver `Caminho::RedeLocal`.
        assert_eq!(
            caminho_de("[::ffff:127.0.0.1]:8383", false),
            "EnderecoPublico"
        );
        assert_eq!(caminho_de("[::ffff:127.0.0.1]:8383", true), "FuroDeNat");
    }

    #[test]
    fn uma_desistencia_com_candidatos_por_tentar_nao_e_uma_desistencia() {
        // A linha do spec que esta tarefa passou a cobrar. Ela era frouxa
        // enquanto esta camada via o primeiro candidato e o fim; o laço passou a
        // contar cada um com o índice dele, e a precondição que o doc nomeava
        // deixou de ser hipótese.
        //
        // O que ela pega: um passo perdido no meio do caminho chega aqui como
        // uma desistência anunciada com endereços ainda por tentar.
        let tentando = |candidato: u8, de: u8| Etapa::Tentando {
            candidato,
            de,
            onde: EXEMPLO,
            avisou: false,
        };

        assert!(
            !Etapa::transicao_legal(&tentando(0, 3), "Desistiu"),
            "desistir no primeiro de três é desistir com dois endereços que \
             ninguém tentou"
        );
        assert!(!Etapa::transicao_legal(&tentando(1, 3), "Desistiu"));
        assert!(
            Etapa::transicao_legal(&tentando(2, 3), "Desistiu"),
            "o último candidato falhou e a chegada não pôde acabar"
        );
        assert!(
            Etapa::transicao_legal(&tentando(0, 1), "Desistiu"),
            "um convite de um endereço só desiste no primeiro, que é o último"
        );

        // As outras saídas de uma tentativa não dependem do índice: qualquer
        // candidato pode ser o que vence, e o próximo pode ser tentado de
        // qualquer um.
        for saida in ["Dentro", "Tentando", "CaminhoAberto"] {
            assert!(
                Etapa::transicao_legal(&tentando(0, 3), saida),
                "`Tentando → {saida}` deixou de valer no primeiro candidato"
            );
        }
    }

    /// Uma tentativa do candidato `candidato` de `de`, contra `onde`.
    fn tentando_o(candidato: u8, de: u8, onde: &str, avisou: bool) -> Passo {
        let Ok(onde) = onde.parse::<SocketAddr>() else {
            panic!("o endereço de teste `{onde}` não é um endereço");
        };
        passo(Etapa::Tentando {
            candidato,
            de,
            onde,
            avisou,
        })
    }

    #[test]
    fn cancelar_sai_de_qualquer_etapa_antes_do_fim_e_de_nenhuma_depois() {
        // Tarefa 16 da F7: quem liga desiste quando quer, até entrar. Uma etapa
        // própria, e não `Desistiu`: o aviso nunca reprova uma chegada, e só o
        // último candidato desiste, e cancelar no meio quebraria as duas.
        for etapa in &Etapa::TODAS {
            let fim = matches!(etapa, Etapa::Dentro | Etapa::Desistiu(_) | Etapa::Cancelada);
            assert_eq!(
                Etapa::transicao_legal(etapa, "Cancelada"),
                !fim,
                "`{} → Cancelada`",
                etapa.nome()
            );
        }
        for etapa in &Etapa::TODAS {
            assert!(
                !Etapa::transicao_legal(&Etapa::Cancelada, etapa.nome()),
                "`Cancelada → {}` vale, e cancelar é fim",
                etapa.nome()
            );
        }
    }

    /// Um endereço que recebe e nunca responde, e o destino dele.
    fn mudo() -> (std::net::UdpSocket, Destino) {
        let Ok(socket) = std::net::UdpSocket::bind(SocketAddr::from(([127, 0, 0, 1], 0))) else {
            panic!("o socket mudo não abriu");
        };
        let Ok(onde) = socket.local_addr() else {
            panic!("o socket mudo não sabe onde está");
        };
        (socket, destino(onde.port()))
    }

    #[tokio::test]
    async fn cancelar_no_meio_da_corrida_acaba_em_cancelada_sem_esperar_os_prazos() {
        // Três candidatos que nunca respondem: sem cancelar, a corrida queimaria
        // o prazo. Desde a 0.17 os três vão num agente ICE só, e começam juntos:
        // três `Tentando` antes de cancelar.
        let (mudos, destinos): (Vec<_>, Vec<_>) = (0..3).map(|_| mudo()).unzip();
        let comeco = Instant::now();
        let resultado = Chegada::nova(destinos, None)
            .chegar_ate(
                SigningKey::from_bytes(&[7; 32]),
                Arc::new(crate::tofu::MemoryPinStore::new()),
                tokio::time::sleep(Duration::from_millis(400)),
            )
            .await;
        let Err(frustrada) = resultado else {
            panic!("três endereços mudos deixaram alguém entrar");
        };

        assert_eq!(frustrada.motivo(), &ConnectError::Cancelada);
        let nomes: Vec<&str> = frustrada
            .trilha()
            .iter()
            .map(|passo| passo.etapa.nome())
            .collect();
        assert_eq!(
            nomes,
            ["Parada", "Tentando", "Tentando", "Tentando", "Cancelada"],
            "a trilha de quem cancelou no meio da corrida"
        );
        assert!(
            comeco.elapsed() < Duration::from_secs(2),
            "cancelar esperou a corrida: {:?}",
            comeco.elapsed()
        );
        drop(mudos);
    }

    #[tokio::test]
    async fn cancelar_enquanto_localiza_acaba_em_cancelada() {
        // Um ponto de encontro que nunca responde: sem cancelar, a ligação
        // esperaria o prazo do quarto inteiro.
        let (ponto, _) = mudo();
        let Ok(onde) = ponto.local_addr() else {
            panic!("o ponto mudo não sabe onde está");
        };
        let codigo = Codigo::da_chave(&[9; 32]);
        let comeco = Instant::now();
        let resultado = Chegada::para_o_codigo(codigo, Some(onde.to_string()), "pessoa".into())
            .chegar_ate(
                SigningKey::from_bytes(&[7; 32]),
                Arc::new(crate::tofu::MemoryPinStore::new()),
                tokio::time::sleep(Duration::from_millis(200)),
            )
            .await;
        let Err(frustrada) = resultado else {
            panic!("um ponto mudo deixou alguém entrar");
        };

        assert_eq!(frustrada.motivo(), &ConnectError::Cancelada);
        let nomes: Vec<&str> = frustrada
            .trilha()
            .iter()
            .map(|passo| passo.etapa.nome())
            .collect();
        assert_eq!(nomes, ["Parada", "Localizando", "Cancelada"]);
        assert!(
            comeco.elapsed() < crate::encontro::PRAZO_DO_QUARTO,
            "cancelar esperou o quarto: {:?}",
            comeco.elapsed()
        );
    }

    #[test]
    fn com_toque_o_caminho_e_o_de_quem_tocou_e_nao_o_da_ultima_tentativa() {
        // Tarefa 16 da F7. O 0 toca depois que o 1 começou: a última tentativa
        // da trilha é a do 1, que foi largado no toque, e quem entrou foi o 0.
        let trilha = vec![
            passo(Etapa::Parada {
                candidatos: 2,
                com_bilhete_e_impressao: true,
            }),
            tentando_o(0, 2, "203.0.113.7:8385", true),
            tentando_o(1, 2, "192.168.1.5:8385", false),
            passo(Etapa::Tocando {
                candidato: 0,
                prazo_s: 45,
            }),
            passo(Etapa::Dentro),
        ];

        assert_eq!(caminho(&trilha).map(|c| c.nome()), Some("FuroDeNat"));
    }

    #[test]
    fn do_toque_so_se_sai_para_dentro_ou_para_a_razao_da_sala() {
        // Tarefa 16 da F7: quem tocou levou a corrida.
        let tocando = Etapa::Tocando {
            candidato: 0,
            prazo_s: 45,
        };
        for saida in ["Dentro", "Desistiu"] {
            assert!(
                Etapa::transicao_legal(&tocando, saida),
                "`Tocando → {saida}` não vale"
            );
        }
        for proibida in [
            "Tentando",
            "CaminhoAberto",
            "Tocando",
            "Avisando",
            "Localizando",
            "Parada",
        ] {
            assert!(
                !Etapa::transicao_legal(&tocando, proibida),
                "`Tocando → {proibida}` vale, e depois de um toque nada mais corre"
            );
        }
        // Toca qualquer candidato, e não só o último.
        let primeiro_de_tres = Etapa::Tentando {
            candidato: 0,
            de: 3,
            onde: EXEMPLO,
            avisou: false,
        };
        assert!(Etapa::transicao_legal(&primeiro_de_tres, "Tocando"));
        assert!(Etapa::transicao_legal(
            &Etapa::CaminhoAberto { onde: EXEMPLO },
            "Tocando"
        ));
    }

    #[test]
    fn o_caminho_e_o_da_tentativa_que_venceu_e_nao_o_da_primeira() {
        // O defeito que esta ordem evita, e que a versão anterior desta camada
        // teria produzido: ela publicava **só** a primeira tentativa, então uma
        // conexão que subisse pelo terceiro candidato seria nomeada pelo
        // primeiro. Quatro endereços num convite, e o primeiro é o da rede de
        // casa — a tela diria `RedeLocal` sobre uma conversa que atravessou a
        // internet.
        let trilha = vec![
            passo(Etapa::Parada {
                candidatos: 3,
                com_bilhete_e_impressao: true,
            }),
            tentando("192.168.1.5:8383", false),
            tentando("203.0.113.7:8383", true),
            passo(Etapa::Dentro),
        ];

        assert_eq!(caminho(&trilha).map(|c| c.nome()), Some("FuroDeNat"));
    }

    #[tokio::test]
    async fn um_candidato_que_falha_sem_ceder_a_vez_ainda_entra_na_trilha() {
        // O passo que se perde sem o esvaziamento do canal depois do laço, e a
        // única forma de perdê-lo: o `select!` só volta a olhar a fila quando a
        // conexão cede a vez, e uma tentativa que falha **sem ceder** leva o
        // laço inteiro ao fim numa poltrona só. O candidato é contado, o
        // `select!` quebra no resultado, e a `Tentando` fica na fila.
        //
        // Um nome TLS com espaço é exatamente esse caso: o quinn recusa antes de
        // mandar pacote nenhum, e `Endpoint::connect` devolve erro na hora. É o
        // mesmo truque de `furo.rs`, usado lá para medir o que o laço faz quando
        // uma tentativa acaba depressa.
        //
        // Sem este teste a linha do esvaziamento é uma guarda que nunca dispara,
        // e uma guarda que nunca dispara não guarda propriedade nenhuma — é o
        // argumento que este arquivo já faz sobre o `max` que não existe em
        // `gravar_jitter_de_chegada`.
        let mut impossivel = destino(1);
        impossivel.nome_tls = "nome inválido com espaço".into();
        let chegada = Chegada::nova(vec![impossivel], None);

        let Err(frustrada) = chegada
            .chegar(
                SigningKey::from_bytes(&[7; 32]),
                Arc::new(crate::tofu::MemoryPinStore::new()),
            )
            .await
        else {
            panic!("um nome TLS inválido deixou alguém entrar");
        };

        assert!(
            frustrada
                .trilha()
                .iter()
                .any(|passo| matches!(passo.etapa, Etapa::Tentando { .. })),
            "o candidato foi tentado e não consta da trilha: {:?}",
            frustrada.trilha()
        );
    }

    #[test]
    fn so_uma_ligacao_localiza_e_localizar_pode_reprovar() {
        // As arestas da ligação. `Parada → Localizando` só com zero candidatos:
        // um convite com endereços não pergunta ao quarto antes da corrida. E
        // `Localizando → Desistiu` existe pela razão oposta à do aviso: numa
        // ligação, os candidatos dependem do quarto.
        let parada = |candidatos: u8| Etapa::Parada {
            candidatos,
            com_bilhete_e_impressao: false,
        };
        assert!(Etapa::transicao_legal(&parada(0), "Localizando"));
        assert!(
            !Etapa::transicao_legal(&parada(2), "Localizando"),
            "um convite com dois endereços passou a localizar antes da corrida"
        );

        let localizando = Etapa::Localizando {
            ponto: "encontro.exemplo:8384".into(),
        };
        for saida in ["Avisando", "Tentando", "Desistiu"] {
            assert!(
                Etapa::transicao_legal(&localizando, saida),
                "`Localizando → {saida}` deixou de valer"
            );
        }
        for saida in ["Parada", "Localizando", "CaminhoAberto", "Dentro"] {
            assert!(
                !Etapa::transicao_legal(&localizando, saida),
                "`Localizando → {saida}` não existe, e foi aceita"
            );
        }
    }

    /// O código das ligações de teste.
    fn codigo() -> Codigo {
        Codigo::da_chave(&[3; 32])
    }

    fn endereco(texto: &str) -> SocketAddr {
        let Ok(endereco) = texto.parse() else {
            panic!("o endereço de teste `{texto}` não é um endereço");
        };
        endereco
    }

    #[test]
    fn os_candidatos_de_uma_ligacao_sao_as_dicas_e_depois_o_servidor() {
        // Quem está na mesma casa entra pela dica, sem depender do *hairpin*
        // do roteador. Com o servidor na frente, a mesma casa esperaria o
        // endereço público falhar antes de tentar a rede local.
        let achada = Localizacao::Achada {
            servidor: Some(endereco("203.0.113.7:8385")),
            escuta: Some(endereco("203.0.113.7:41000")),
            dicas: vec![endereco("192.168.1.5:8385"), endereco("10.0.0.5:8385")],
        };
        let Ok((destinos, bilhete)) =
            candidatos_da_sala(achada, codigo(), "encontro.exemplo:8384", "pessoa")
        else {
            panic!("uma sala achada não deu candidato nenhum");
        };

        let onde: Vec<SocketAddr> = destinos.iter().map(|destino| destino.servidor).collect();
        assert_eq!(
            onde,
            vec![
                endereco("192.168.1.5:8385"),
                endereco("10.0.0.5:8385"),
                endereco("203.0.113.7:8385"),
            ],
            "as dicas não vêm antes do servidor"
        );
        for destino in &destinos {
            assert_eq!(destino.esperada, Some(Esperada::Codigo(codigo())));
            assert_eq!(destino.nome_tls, seele_proto::transport::NOME_DA_SALA);
            assert_eq!(
                destino.chave_do_pin,
                crate::confere_codigo::chave_do_pino(&codigo())
            );
            assert_eq!(destino.apelido, "pessoa");
            assert_eq!(destino.segredo, None);
        }

        let Some(bilhete) = bilhete else {
            panic!("a escuta que o quarto deu não virou bilhete");
        };
        assert_eq!(bilhete.ponto, "encontro.exemplo:8384");
        assert_eq!(bilhete.aviso().ok(), Some(endereco("203.0.113.7:41000")));
    }

    #[test]
    fn o_servidor_que_repete_uma_dica_nao_entra_duas_vezes() {
        let achada = Localizacao::Achada {
            servidor: Some(endereco("192.168.1.5:8385")),
            escuta: None,
            dicas: vec![endereco("192.168.1.5:8385")],
        };
        let Ok((destinos, bilhete)) = candidatos_da_sala(achada, codigo(), "p:8384", "pessoa")
        else {
            panic!("uma sala achada não deu candidato nenhum");
        };
        assert_eq!(destinos.len(), 1, "{destinos:?}");
        // Sem escuta, o bilhete leva o ponto pelo servidor: o `CHAMA` do
        // degrau 4 vai ao ponto, que sabe a escuta sem ninguém dizer.
        assert_eq!(
            bilhete.map(|bilhete| bilhete.ponto),
            Some("p:8384".to_owned()),
            "sem escuta, a ligação perdeu o ponto do CHAMA"
        );
    }

    #[test]
    fn cada_resposta_sem_onde_conectar_e_um_motivo() {
        // Cada uma é uma frase diferente na tela (spec de 23/09, «Erros e
        // frases»): achatá-las num «não alcancei» mandaria quem liga procurar
        // defeito de rede quando a pessoa só está com o SEELE fechado.
        for (localizacao, motivo) in [
            (Localizacao::NinguemMora, FalhaAoLocalizar::NinguemMora),
            (Localizacao::Enc2Calado, FalhaAoLocalizar::Enc2Calado),
            (Localizacao::PontoRecusou, FalhaAoLocalizar::PontoRecusou),
            (Localizacao::PontoMudo, FalhaAoLocalizar::PontoMudo),
            (
                Localizacao::PontoNaoResolve,
                FalhaAoLocalizar::PontoNaoResolve,
            ),
            (
                Localizacao::Achada {
                    servidor: None,
                    escuta: Some(endereco("203.0.113.7:41000")),
                    dicas: Vec::new(),
                },
                FalhaAoLocalizar::SoAEscuta,
            ),
        ] {
            assert_eq!(
                candidatos_da_sala(localizacao.clone(), codigo(), "p:8384", "pessoa")
                    .map(|(destinos, _)| destinos.len()),
                Err(motivo),
                "{localizacao:?}"
            );
        }

        // Só as dicas, sem o servidor, ainda dá onde conectar.
        let so_dicas = Localizacao::Achada {
            servidor: None,
            escuta: None,
            dicas: vec![endereco("192.168.1.5:8385")],
        };
        assert_eq!(
            candidatos_da_sala(so_dicas, codigo(), "p:8384", "pessoa")
                .map(|(destinos, _)| destinos.len()),
            Ok(1)
        );
    }

    #[tokio::test]
    async fn sem_ponto_uma_ligacao_desiste_sem_perguntar_a_ninguem() {
        // `$SEELE_ENCONTRO` desligado: código não funciona, e a chegada diz
        // isso em vez de cair num «não alcancei» de um endereço que não existe.
        let chegada = Chegada::para_o_codigo(codigo(), None, "pessoa".into());
        let Err(frustrada) = chegada
            .chegar(
                SigningKey::from_bytes(&[7; 32]),
                Arc::new(crate::tofu::MemoryPinStore::new()),
            )
            .await
        else {
            panic!("uma ligação sem ponto de encontro entrou em algum lugar");
        };

        assert_eq!(
            frustrada.motivo(),
            &ConnectError::NaoLocalizou(FalhaAoLocalizar::SemPonto)
        );
        let etapas: Vec<&str> = frustrada
            .trilha()
            .iter()
            .map(|passo| passo.etapa.nome())
            .collect();
        assert_eq!(etapas, ["Parada", "Desistiu"]);
    }

    /// Uma volta a um servidor guardado em `alvo`, com o quarto, e o bilhete
    /// guardado com o aviso `198.51.100.4:41000`.
    fn volta_com_o_quarto(alvo: &str) -> Chegada {
        let destino = |servidor: SocketAddr| Destino {
            servidor,
            nome_tls: "localhost".into(),
            chave_do_pin: servidor.to_string(),
            apelido: "pessoa".into(),
            segredo: None,
            esperada: Some(Esperada::Certificado(
                "3cbcfb0212da738f89c156de86eb280adee30fd6b907523b898fedcb2b1de5b9".into(),
            )),
            o_pino_prova_o_servidor: false,
            aceito: None,
        };
        let Ok(guardado) = Bilhete::novo("encontro.exemplo:8384", "198.51.100.4:41000") else {
            panic!("o bilhete de teste deixou de ser um bilhete");
        };
        Chegada::nova(vec![destino(endereco(alvo))], Some(guardado)).com_o_quarto(Quarto::novo(
            "3cbcfb0212da738f89c156de86eb280adee30fd6b907523b898fedcb2b1de5b9",
            destino,
        ))
    }

    #[test]
    fn o_endereco_de_hoje_que_ja_corre_nao_entra_de_novo() {
        // A regra que o `connect` do app fazia com `ja_esta_na_corrida`, e que
        // mora aqui desde a 14b: o mesmo servidor com dois candidatos recebe
        // dois apertos de mão e dois `Hello`, e um perdedor pode desfazer o pin
        // que o vencedor fixou.
        let chegada = volta_com_o_quarto("203.0.113.7:8383");
        let ja_correm = vec!["203.0.113.7:8383".to_owned()];

        let mesmo = Localizacao::Achada {
            servidor: Some(endereco("203.0.113.7:8383")),
            escuta: None,
            dicas: Vec::new(),
        };
        assert!(chegada.do_quarto(&mesmo, &ja_correm).candidato.is_none());

        let outro = Localizacao::Achada {
            servidor: Some(endereco("203.0.113.9:8383")),
            escuta: None,
            dicas: Vec::new(),
        };
        assert_eq!(
            chegada
                .do_quarto(&outro, &ja_correm)
                .candidato
                .map(|destino| destino.servidor),
            Some(endereco("203.0.113.9:8383"))
        );
    }

    #[tokio::test]
    async fn quem_acompanha_ve_a_etapa_mudar() {
        // O `watch` é a metade que a tela lê. Ele nasce em `Parada` e anda com
        // a trilha; um `send` que sumisse deixaria o spinner mudo que esta
        // tarefa existe para acabar.
        let mut chegada = Chegada::nova(vec![destino(1)], None);
        let mut olhos = chegada.acompanhar();
        assert!(matches!(&*olhos.borrow_and_update(), Etapa::Parada { .. }));

        chegada.marcar(Etapa::Tentando {
            candidato: 0,
            de: 1,
            onde: SocketAddr::from(([127, 0, 0, 1], 1)),
            avisou: false,
        });
        assert!(olhos.has_changed().unwrap_or(false));
        assert!(matches!(
            &*olhos.borrow(),
            Etapa::Tentando { candidato: 0, .. }
        ));
    }

    /// O modelo da entrada pelo código de um servidor: o destino de sempre,
    /// esperando o código. O endereço não é discado.
    fn modelo_do_codigo() -> (seele_proto::codigo_do_servidor::CodigoDoServidor, Destino) {
        let codigo = seele_proto::codigo_do_servidor::CodigoDoServidor::da_impressao(&[0x3c; 32]);
        let mut modelo = destino(9);
        modelo.esperada = Some(Esperada::CodigoDoServidor(codigo));
        modelo.chave_do_pin = format!("#{codigo}");
        modelo.o_pino_prova_o_servidor = false;
        (codigo, modelo)
    }

    /// Um ponto de mentira que responde a todo `CHAMA` com `resposta`, e
    /// guarda a marca de servidor que o `CHAMA` trouxe.
    fn ponto_que_responde(
        resposta: fn(seele_proto::encontro::Marca) -> seele_proto::encontro::Resposta3,
    ) -> (
        SocketAddr,
        std::sync::mpsc::Receiver<seele_proto::encontro::Marca>,
    ) {
        let Ok(socket) = std::net::UdpSocket::bind(SocketAddr::from(([127, 0, 0, 1], 0))) else {
            panic!("o ponto de mentira não abriu");
        };
        let Ok(onde) = socket.local_addr() else {
            panic!("o ponto de mentira não sabe onde está");
        };
        let (viu, marcas) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut balde = [0_u8; 2048];
            while let Ok((n, de)) = socket.recv_from(&mut balde) {
                let Some(datagrama) = balde.get(..n) else {
                    continue;
                };
                if let Some(seele_proto::encontro::Pedido3::Chama(chama)) =
                    seele_proto::encontro::analisar3(datagrama)
                {
                    let _ = viu.send(chama.servidor.clone());
                    let _ = socket.send_to(
                        &seele_proto::encontro::resposta3(&resposta(chama.servidor)),
                        de,
                    );
                }
            }
        });
        (onde, marcas)
    }

    #[tokio::test]
    async fn sem_ponto_o_codigo_do_servidor_desiste_sem_perguntar_a_ninguem() {
        let (_, modelo) = modelo_do_codigo();
        let Err(frustrada) = Chegada::para_o_codigo_do_servidor(modelo, None)
            .chegar(
                SigningKey::from_bytes(&[7; 32]),
                Arc::new(crate::tofu::MemoryPinStore::new()),
            )
            .await
        else {
            panic!("uma entrada pelo código sem ponto entrou em algum lugar");
        };
        assert_eq!(
            frustrada.motivo(),
            &ConnectError::NaoLocalizou(FalhaAoLocalizar::SemPonto)
        );
        let nomes: Vec<&str> = frustrada.trilha().iter().map(|p| p.etapa.nome()).collect();
        assert_eq!(nomes, ["Parada", "Desistiu"]);
    }

    /// **Ninguém registrado com a marca, e o servidor que não respondeu**: os
    /// erros que já existem para o degrau 4 de um convite com bilhete, e o
    /// `CHAMA` levou as marcas que saem do código.
    #[tokio::test]
    async fn o_codigo_do_servidor_chama_pelo_ponto_com_as_marcas_do_codigo() {
        for (resposta, motivo) in [
            (
                (|marca| seele_proto::encontro::Resposta3::Ninguem { marca })
                    as fn(_) -> seele_proto::encontro::Resposta3,
                FalhaAoLocalizar::NinguemMora,
            ),
            (
                |marca| seele_proto::encontro::Resposta3::Calado { marca },
                FalhaAoLocalizar::AnfitriaoCalado,
            ),
        ] {
            let (codigo, modelo) = modelo_do_codigo();
            let (ponto, marcas_vistas) = ponto_que_responde(resposta);
            let Err(frustrada) =
                Chegada::para_o_codigo_do_servidor(modelo, Some(ponto.to_string()))
                    .chegar(
                        SigningKey::from_bytes(&[7; 32]),
                        Arc::new(crate::tofu::MemoryPinStore::new()),
                    )
                    .await
            else {
                panic!("um ponto que diz {motivo:?} deixou alguém entrar");
            };
            assert_eq!(frustrada.motivo(), &ConnectError::NaoLocalizou(motivo));
            let nomes: Vec<&str> = frustrada.trilha().iter().map(|p| p.etapa.nome()).collect();
            assert_eq!(nomes, ["Parada", "Localizando", "Desistiu"], "{motivo:?}");
            assert_eq!(
                marcas_vistas.try_recv().ok().as_ref(),
                Some(codigo.marcas().servidor()),
                "o CHAMA não levou a marca de servidor que o código dá"
            );
        }
    }

    #[tokio::test]
    async fn cancelar_a_entrada_pelo_codigo_do_servidor_acaba_em_cancelada() {
        let (ponto, _) = mudo();
        let Ok(onde) = ponto.local_addr() else {
            panic!("o ponto mudo não sabe onde está");
        };
        let (_, modelo) = modelo_do_codigo();
        let comeco = Instant::now();
        let Err(frustrada) = Chegada::para_o_codigo_do_servidor(modelo, Some(onde.to_string()))
            .chegar_ate(
                SigningKey::from_bytes(&[7; 32]),
                Arc::new(crate::tofu::MemoryPinStore::new()),
                tokio::time::sleep(Duration::from_millis(200)),
            )
            .await
        else {
            panic!("um ponto mudo deixou alguém entrar");
        };
        assert_eq!(frustrada.motivo(), &ConnectError::Cancelada);
        let nomes: Vec<&str> = frustrada.trilha().iter().map(|p| p.etapa.nome()).collect();
        assert_eq!(nomes, ["Parada", "Localizando", "Cancelada"]);
        assert!(
            comeco.elapsed() < Duration::from_secs(2),
            "{:?}",
            comeco.elapsed()
        );
    }
}
