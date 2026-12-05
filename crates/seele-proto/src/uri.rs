//! O endereço de um servidor como um texto que se manda para alguém.
//!
//! Fecha o ADR 0006, que estava `proposto` desde M2.
//!
//! ```text
//! seele://server.exemplo:8383/?fp=3cbcfb02…&convite=7K4M…
//! ```
//!
//! # O que carrega, e por quê
//!
//! **Endereço** — obrigatório. Sem ele não há nada.
//!
//! **`alt`, os outros endereços do mesmo server** — opcional, e a resposta a um
//! defeito de campo. Uma máquina tem vários endereços, e nenhum deles serve
//! para todo mundo: o da rede de casa não é alcançável de fora, o público que o
//! roteador abriu costuma não voltar para dentro — muitos roteadores domésticos
//! não fazem *hairpin* —, e o de uma VPN só serve a quem estiver na mesma VPN.
//! Enquanto o convite levava **um** endereço, alguma dessas situações sempre
//! perdia, e quem descobria era o amigo do outro lado, como "não conecta".
//!
//! O primeiro endereço continua sendo o do texto principal, e é ele que um
//! cliente antigo lê — por isso ele é o da rede local, que é o caso comum e o
//! que sempre funcionou. Os outros vêm em `alt`, separados por vírgula, na
//! ordem em que se tenta.
//!
//! **`enc`, o bilhete de encontro** — opcional, e o degrau 4 do ADR 0022. Duas
//! metades separadas por `/`: o endereço do **ponto de encontro** e o endereço
//! onde o anfitrião espera o aviso de que alguém quer entrar.
//!
//! ```text
//! ?enc=encontro.exemplo:8384/198.51.100.7:41234
//! ```
//!
//! As duas metades estão aqui, e não uma só, porque o ADR 0022 exige que o ponto
//! de encontro seja **trocável**: quem hospeda aponta para o seu, e o endereço
//! dele viaja no link. Um endereço compilado no cliente faria de "trocável" uma
//! frase que ninguém consegue exercer.
//!
//! Um cliente que não conhece este campo cai na regra do parâmetro desconhecido
//! e o ignora. Ele perde o degrau 4 e continua tendo todos os endereços do
//! `alt`, que é exatamente o que ele tinha antes de este campo existir.
//!
//! **`fp`, a impressão digital** — opcional e o motivo principal de isto
//! existir. O ADR 0003 fixa a chave do servidor no primeiro contato, e até aqui
//! esse primeiro contato era **cego**: o cliente aceitava o que aparecesse e
//! pedia para a pessoa conferir por outro canal, o que ninguém faz. Com a
//! impressão digital dentro do link, o primeiro contato é verificado — o
//! cliente compara antes de fixar, e um servidor no meio do caminho não passa.
//!
//! **`convite`, o token de uso único** — opcional. Um convite gasto que vaze
//! depois não vale nada, e é exatamente por isso que ele pode viajar num link
//! e uma senha não deveria. `specs/08-seguranca.md` já recomendava tokens por
//! esse motivo.
//!
//! # O que deliberadamente não carrega
//!
//! **A senha do servidor.** Seria conveniente e é a coisa errada: uma senha vale
//! para sempre e para todo mundo, e um link acaba em histórico de terminal,
//! backup de conversa, captura de tela. O convite existe justamente para
//! ocupar esse lugar. Quem usa senha digita a senha.
//!
//! **O apelido.** É de quem recebe, não de quem convida.
//!
//! # As duas formas da 0.16
//!
//! **O link da sala pessoal**, `seele://@XXXX-XXXX-XXXX-XXXX`: o código de
//! quem se liga, e nada mais ([`link_da_sala`], [`codigo_do_link`]). Não é um
//! convite, e [`analisar`] o recusa.
//!
//! **O link do navegador**, `https://<origem>/<caminho>#<corpo do seele://>`
//! — ADR 0057, emenda ao 0006. O fragmento é o corpo do `seele://` sem o
//! esquema, para haver um analisador só. A página o lê com
//! [`analisar_no_navegador`], com as regras dela; o desktop o lê com
//! [`analisar`]. A origem é [`ORIGEM_DO_NAVEGADOR`] (a D-web-2 do dono,
//! 15/10/2026).
//!
//! **Na 0.17 (a linha 2) o link do navegador mudou de sentido**: a página fala
//! WebRTC, e o `fp=` é o `a=fingerprint` que ela escreve na descrição do
//! anfitrião (contrato da 0.17, D3). Os hashes dos certificados curtos (`wh=`)
//! e a validade deles (`ate=`) saíram, e o bilhete do encontro (`enc=`) voltou:
//! é o ponto que dá à página o STUN e o sinal ([`crate::encontro::Chama`]).
//! Um link com `wh=`, ou com o `v=` de outra linha, é de um Servidor anterior,
//! e a página diz isso ([`ErroDoNavegador::OutraLinha`]) em vez de discar.
//!
//! # A forma do ADR 0069: o link curto
//!
//! `https://<origem>/#XXXXX-XXXXX-XXXXX-XXXXX`, com uma consulta opcional
//! **dentro do fragmento**: `?convite=<token>&room=<n>&v=<versão>`. O código é
//! o do servidor ([`crate::codigo_do_servidor`]), e o link não leva endereço,
//! `alt=`, `enc=` nem `fp=`: quem o abre acha o servidor pelo código, no ponto
//! de encontro padrão, e confere contra o código a impressão que o ponto
//! devolve. É uma emenda ao 0006, dita no ADR 0069. O link completo continua
//! existindo, e continua sendo a reserva.
//!
//! A leitura é [`link_curto_do_texto`], no molde de [`codigo_do_link`], e
//! **não muda o que [`analisar`] e [`analisar_no_navegador`] devolvem**: quem
//! quer o link curto pergunta por ele antes. A regra que separa os dois: um
//! fragmento que **não** traz `fp=` e cuja parte antes do `?` é candidata a
//! código (só letras, números, hífen e espaço, com pelo menos dez símbolos) é
//! um link curto, mesmo cortado ou com um símbolo errado, e o erro diz isso;
//! com `fp=`, é o convite de sempre, de um servidor cujo nome de máquina
//! parece um código.
//!
//! **O convite curto** `seele://XXXXX-XXXXX-XXXXX-XXXXX?convite=…` (emenda de
//! 30/11/2026 ao ADR 0069, pedida pelo dono: «o link curto também deveria
//! estar no convite, não só para o navegador»): o mesmo [`LinkCurto`], escrito
//! por [`LinkCurto::link_do_app`] e lido por [`convite_curto_do_texto`] (que
//! [`link_curto_do_texto`] chama). A regra que o separa de um convite comum
//! está lá, e é estreita: com `fp=`, `alt=`, `enc=`, porta ou ponto, é sempre o
//! convite de sempre. [`analisar`] não muda: para ele, `seele://CÓDIGO` continua
//! sendo um convite sem impressão para uma máquina com esse nome, e quem quer o
//! convite curto pergunta antes.

use std::fmt;

/// Esquema da URI. Registrado no ADR 0006.
pub const ESQUEMA: &str = "seele://";

/// Porta padrão, quando o texto não traz uma.
pub const PORTA_PADRAO: u16 = crate::transport::DEFAULT_PORT;

/// Quantos endereços cabem num convite.
///
/// Quatro, contando o principal. Cada um custa a quem recebe uma tentativa com
/// prazo antes de a sala abrir, e o link é para colar numa conversa. Um convite
/// que traga mais que isto não é recusado — os excedentes são ignorados, pela
/// mesma razão que um parâmetro desconhecido é: recusar link novo é o que faz
/// cliente velho virar parede.
pub const LIMITE_DE_ALVOS: usize = 4;

/// O começo do link da sala pessoal: `seele://@CÓDIGO` (spec de 23/09/2026,
/// «Como um texto colado é classificado»). Ver [`link_da_sala`] e
/// [`codigo_do_link`].
pub const ESQUEMA_DA_SALA: &str = "seele://@";

/// A origem do web app, para a forma `https://<origem>/<caminho>#<corpo>` do
/// link (ADR 0057, emenda ao 0006).
///
/// O host atual, sem esquema nem barra. A 0.18 recusa as origens aposentadas;
/// a recuperação de bilhetes locais usa uma API separada.
pub const ORIGEM_DO_NAVEGADOR: &str = "seele.sh";

/// Origens aposentadas, reconhecidas somente para produzir um erro explícito.
pub const ORIGENS_LEGADAS_DO_NAVEGADOR: [&str; 1] = ["web.seele.app.br"];

/// A origem atual contra a qual o produto valida convites externos.
#[must_use]
pub fn origem_do_link(_texto: &str) -> &'static str {
    ORIGEM_DO_NAVEGADOR
}

fn origem_aposentada(origem: &str) -> bool {
    let host = origem
        .split(':')
        .next()
        .unwrap_or(origem)
        .trim_end_matches('.');
    ORIGENS_LEGADAS_DO_NAVEGADOR
        .iter()
        .any(|legada| host.eq_ignore_ascii_case(legada))
}

fn link_aposentado(texto: &str) -> bool {
    texto.trim().strip_prefix("https://").is_some_and(|resto| {
        origem_aposentada(resto.split(['/', '#', '?']).next().unwrap_or(resto))
    })
}

/// O caminho do link do navegador que o produto escreve: **a raiz**
/// (D-web-4, decidida pela orquestradora em 16/10/2026). A página é uma só, e
/// o corpo inteiro vai no fragmento ([`Convite::link_do_navegador`]).
pub const CAMINHO_DO_NAVEGADOR: &str = "/";

/// O segredo do `cego=` de um link (ADR 0076): 32 bytes, escritos em
/// base64url sem preenchimento ([`crate::cego::segredo_para_o_link`]).
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct SegredoCego(pub [u8; 32]);

impl fmt::Debug for SegredoCego {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SegredoCego(…)")
    }
}

/// Um convite para entrar num servidor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Convite {
    /// `host` ou `host:porta`, como estava escrito.
    ///
    /// O primeiro endereço a tentar, e o único que um cliente anterior a este
    /// campo enxerga. Por isso ele é o da rede local: é o caso comum e o que
    /// sempre funcionou.
    pub alvo: String,
    /// Os outros endereços do mesmo servidor, na ordem em que se tenta.
    ///
    /// Vazio num convite antigo, e é assim que a compatibilidade se resolve nos
    /// dois sentidos: um convite de antes vira uma lista de um, e um cliente de
    /// antes lê `alt` como parâmetro desconhecido e o ignora.
    pub alternativos: Vec<String>,
    /// Onde bater para que o anfitrião fure o NAT, se o link trouxe um bilhete.
    ///
    /// Degrau 4 do ADR 0022. `None` num convite de um servidor que não precisou
    /// dele — o que alcança de fora por IPv6 ou por porta no roteador não tem
    /// terceiro nenhum no meio, e não deve ganhar um.
    pub bilhete: Option<Bilhete>,
    /// Impressão digital esperada do certificado, se o link a trouxe.
    pub impressao_digital: Option<String>,
    /// Token de uso único, se o link o trouxe.
    pub token: Option<String>,
    /// **O segredo do convite com a chave** (`cego=`, ADR 0076): os 32 bytes
    /// que abrem o envelope do convite num servidor cego. Vai **só no link**
    /// (e, na forma do navegador, só no fragmento): nunca no `Hello` nem em
    /// pedido nenhum ao servidor. O `Debug` não o mostra.
    pub segredo_cego: Option<SegredoCego>,
    /// sala de voz a entrar assim que conectar.
    pub voice_room: Option<u32>,
    /// Qual versão do SEELE hospeda este servidor, quando o link a traz.
    ///
    /// # Por que ela viaja no link, e não no fio
    ///
    /// Porque é **antes** de conectar que ela serve. O ADR 0046 quer que, ao
    /// entrar num servidor, o cliente rode a versão daquele servidor — e a
    /// janela em que essa decisão precisa ser tomada é a que existe antes de
    /// qualquer aperto de mão. Um servidor de uma versão anterior pode falar um
    /// protocolo que este cliente já não alcança: ele é recusado com
    /// `Incompatible` sem chegar a dizer uma palavra sobre si. O link chega
    /// antes disso, por uma conversa, e não depende de protocolo nenhum.
    ///
    /// `None` num link de antes deste campo, e num link de um servidor que não
    /// sabe a própria versão — um build feito à mão. Nos dois casos quem lê
    /// segue como sempre seguiu: tenta com o que tem.
    pub versao: Option<String>,
}

impl Convite {
    /// Um convite com o endereço e mais nada.
    #[must_use]
    pub fn novo(alvo: impl Into<String>) -> Self {
        Self {
            alvo: alvo.into(),
            alternativos: Vec::new(),
            bilhete: None,
            impressao_digital: None,
            token: None,
            segredo_cego: None,
            voice_room: None,
            versao: None,
        }
    }

    /// Acrescenta o segredo do convite com a chave (`cego=`, ADR 0076).
    #[must_use]
    pub const fn com_segredo_cego(mut self, segredo: [u8; 32]) -> Self {
        self.segredo_cego = Some(SegredoCego(segredo));
        self
    }

    /// Diz que versão hospeda este servidor.
    #[must_use]
    pub fn com_versao(mut self, versao: impl Into<String>) -> Self {
        self.versao = Some(versao.into());
        self
    }

    /// Acrescenta o bilhete de encontro. Degrau 4 do ADR 0022.
    #[must_use]
    pub fn com_bilhete(mut self, bilhete: Bilhete) -> Self {
        self.bilhete = Some(bilhete);
        self
    }

    /// Acrescenta os outros endereços do mesmo server, na ordem de tentativa.
    ///
    /// Endereço repetido é descartado, e a lista inteira cabe em
    /// [`LIMITE_DE_ALVOS`] contando o principal — quem monta o convite não
    /// precisa saber o limite de cor.
    #[must_use]
    pub fn com_alternativos<T: Into<String>>(
        mut self,
        alternativos: impl IntoIterator<Item = T>,
    ) -> Self {
        for alternativo in alternativos {
            let alternativo = alternativo.into();
            if alternativo == self.alvo || self.alternativos.contains(&alternativo) {
                continue;
            }
            if self.alternativos.len() + 1 >= LIMITE_DE_ALVOS {
                break;
            }
            self.alternativos.push(alternativo);
        }
        self
    }

    /// Todos os endereços deste convite, na ordem em que se tenta.
    ///
    /// O principal primeiro. É o que quem conecta percorre, e num convite
    /// antigo tem um item só — o caminho de antes, sem desvio.
    pub fn candidatos(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.alvo.as_str()).chain(self.alternativos.iter().map(String::as_str))
    }

    /// Acrescenta a impressão digital do certificado.
    #[must_use]
    pub fn com_impressao_digital(mut self, impressao: impl Into<String>) -> Self {
        self.impressao_digital = Some(impressao.into());
        self
    }

    /// Acrescenta um token de convite.
    #[must_use]
    pub fn com_token(mut self, token: impl Into<String>) -> Self {
        self.token = Some(token.into());
        self
    }

    /// Acrescenta a sala de voz de destino.
    #[must_use]
    pub fn com_voice_room(mut self, voice_room: u32) -> Self {
        self.voice_room = Some(voice_room);
        self
    }

    /// O alvo separado em máquina e porta. Ver [`separar`].
    ///
    /// # Errors
    ///
    /// Não falha para um convite vindo de [`analisar`], que já validou o alvo;
    /// falha para um montado à mão com [`Convite::novo`].
    pub fn endereco(&self) -> Result<Alvo<'_>, ErroDeUri> {
        separar(&self.alvo)
    }

    /// Todos os endereços já separados em máquina e porta, na ordem.
    ///
    /// # Errors
    ///
    /// O mesmo de [`Convite::endereco`], e pelo mesmo motivo: não falha para um
    /// convite vindo de [`analisar`].
    pub fn enderecos(&self) -> Result<Vec<Alvo<'_>>, ErroDeUri> {
        self.candidatos().map(separar).collect()
    }
}

/// O bilhete de encontro: onde bater, e para quem. Degrau 4 do ADR 0022.
///
/// # Por que duas metades e não um identificador
///
/// **Revisto em 03/09/2026:** o ponto de encontro passou a guardar o quarto,
/// um mapa `marca → endereço` em memória, com prazo, que o `MORO` do anfitrião
/// escreve e o `QUEM` lê; ver o cabeçalho de
/// [`crate::encontro`] e o ADR 0022, «O quarto, e por que a recusa foi
/// revista». O parágrafo abaixo fica como foi escrito, porque é ele que explica
/// as duas metades do bilhete; onde diz que o ponto é sem estado e que o
/// serviço no meio não precisa lembrar de nada, isso deixou de valer.
///
/// A alternativa óbvia era um número opaco — um "quarto" — que o ponto de
/// encontro traduzisse para o endereço do anfitrião. Isso obrigaria o ponto de
/// encontro a **guardar** essa tradução, e o ADR 0022 aceita este degrau com a
/// condição de ele ser sem estado. Escrevendo os dois endereços no bilhete, o
/// serviço no meio não precisa lembrar de nada — e o que ele não guarda ninguém
/// consegue tomar dele.
///
/// O preço está escrito em `docs/alcance-pela-internet.md`: quem tem o link
/// aprende o endereço público de quem hospeda sem precisar conectar. Quem
/// conecta aprenderia de qualquer forma, e um link é para dar a quem se convida.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bilhete {
    /// O ponto de encontro: `host[:porta]`.
    ///
    /// Vem do anfitrião e não do cliente, e é isso que faz o serviço ser
    /// trocável.
    pub ponto: String,
    /// Onde o anfitrião espera o aviso, como o ponto de encontro o vê.
    ///
    /// É para cá que quem quer entrar manda o `LEVE` de [`crate::encontro`]: o
    /// ponto de encontro repassa para este endereço o endereço de quem bateu, e
    /// é assim que o anfitrião sabe para onde furar.
    pub aviso: String,
}

impl Bilhete {
    /// Um bilhete, se as duas metades forem endereços.
    ///
    /// # Errors
    ///
    /// O mesmo [`ErroDeUri`] de um alvo torto: este texto acaba num `send_to`
    /// como qualquer outro endereço do convite. O ponto passa pela regra de
    /// [`separar_ponto`], a mesma de [`Bilhete::ponto`], e por isso o ponto
    /// vazio é recusado aqui, como [`Bilhete::ler`] já o recusava: um bilhete
    /// que este construtor aceita sempre separa o ponto.
    pub fn novo(ponto: impl Into<String>, aviso: impl Into<String>) -> Result<Self, ErroDeUri> {
        let (ponto, aviso) = (ponto.into(), aviso.into());
        let alvo = separar_ponto(&ponto)?;
        if ponto_aposentado(alvo.maquina) {
            return Err(ErroDeUri::DominioDescontinuado);
        }
        validar_alvo(&aviso)?;
        Ok(Self { ponto, aviso })
    }

    /// Lê a forma que viaja no link: `ponto/aviso`.
    ///
    /// # Errors
    ///
    /// [`ErroDeUri::BilheteInvalido`] se não houver as duas metades, e o erro do
    /// endereço se alguma delas não for um.
    pub fn ler(texto: &str) -> Result<Self, ErroDeUri> {
        // A barra não aparece em nenhum dos dois lados — nem num nome, nem num
        // IPv6 entre colchetes —, então ela separa sem ambiguidade.
        let (ponto, aviso) = texto.split_once('/').ok_or(ErroDeUri::BilheteInvalido)?;
        if ponto.is_empty() || aviso.is_empty() {
            return Err(ErroDeUri::BilheteInvalido);
        }
        Self::novo(ponto, aviso)
    }

    /// Recupera um bilhete já guardado neste dispositivo. Migra somente o host
    /// aposentado, offline, preservando porta e aviso. Nunca usar para convites
    /// externos: estes passam por [`Self::ler`].
    ///
    /// # Errors
    /// Os mesmos de [`Self::ler`] para dados locais inválidos.
    pub fn ler_guardado(texto: &str) -> Result<Self, ErroDeUri> {
        let (ponto, aviso) = texto.split_once('/').ok_or(ErroDeUri::BilheteInvalido)?;
        if ponto.is_empty() || aviso.is_empty() {
            return Err(ErroDeUri::BilheteInvalido);
        }
        Self::novo(remapear_ponto_legado(ponto), aviso)
    }

    /// O ponto de encontro, separado em máquina e porta.
    ///
    /// A porta padrão aqui **não** é a do servidor: um ponto de encontro atende na
    /// [`crate::encontro::PORTA_PADRAO`]. A regra é a de [`separar_ponto`], a
    /// mesma de quem tem só o texto do ponto: este método a delega, e não a repete.
    ///
    /// # Errors
    ///
    /// Não falha para um bilhete que veio de [`Bilhete::novo`] ou de
    /// [`Bilhete::ler`]. `ponto` é campo público, e um bilhete montado à mão com
    /// um texto que não é endereço recebe o mesmo [`ErroDeUri`] de [`separar_ponto`].
    pub fn ponto(&self) -> Result<Alvo<'_>, ErroDeUri> {
        separar_ponto(&self.ponto)
    }

    /// Onde o anfitrião espera o aviso.
    ///
    /// # Errors
    ///
    /// [`ErroDeUri::BilheteInvalido`] se esta metade for um nome: o `LEVE` do
    /// ponto de encontro carrega um endereço, e ninguém no caminho resolve nome.
    pub fn aviso(&self) -> Result<std::net::SocketAddr, ErroDeUri> {
        let alvo = separar(&self.aviso)?;
        let ip: std::net::IpAddr = alvo
            .maquina
            .parse()
            .map_err(|_| ErroDeUri::BilheteInvalido)?;
        Ok(std::net::SocketAddr::new(ip, alvo.porta))
    }

    /// O mesmo bilhete, com a porta do ponto de encontro escrita.
    ///
    /// Quem lê o bilhete por [`Bilhete::ponto`] não precisa disto, porque a
    /// porta padrão é aplicada lá. Quem precisa é o cliente anterior a
    /// [`separar_ponto`]: ele passava o texto cru a `lookup_host`, que recusa
    /// nome sem porta. Escrita, a porta viaja no link e dispensa a regra.
    ///
    /// # Errors
    ///
    /// O de [`Bilhete::ponto`]: não falha para um bilhete vindo de
    /// [`Bilhete::novo`] ou de [`Bilhete::ler`].
    pub fn com_porta_escrita(&self) -> Result<Self, ErroDeUri> {
        let alvo = self.ponto()?;
        let ponto = if alvo.maquina.contains(':') {
            format!("[{}]:{}", alvo.maquina, alvo.porta)
        } else {
            format!("{}:{}", alvo.maquina, alvo.porta)
        };
        Self::novo(ponto, self.aviso.clone())
    }
}

/// Se o host, sem porta, é exatamente um ponto de encontro aposentado.
/// Não substitui os guardas de produção, que também reconhecem esses nomes.
#[must_use]
pub fn ponto_aposentado(maquina: &str) -> bool {
    crate::encontro::PONTOS_LEGADOS
        .iter()
        .any(|legado| maquina.trim_end_matches('.').eq_ignore_ascii_case(legado))
}

/// Migração exclusiva de dados persistidos; não consulta DNS nem altera pins.
fn remapear_ponto_legado(ponto: &str) -> String {
    let Ok(alvo) = separar_ponto(ponto) else {
        return ponto.to_owned();
    };
    if !ponto_aposentado(alvo.maquina) {
        return ponto.to_owned();
    }
    if ponto.contains(':') {
        format!("{}:{}", crate::encontro::PONTO_PADRAO, alvo.porta)
    } else {
        crate::encontro::PONTO_PADRAO.to_owned()
    }
}

impl fmt::Display for Bilhete {
    fn fmt(&self, formatador: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatador, "{}/{}", self.ponto, self.aviso)
    }
}

/// Por que um texto não é um convite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroDeUri {
    /// O convite usa um domínio aposentado. Solicite um convite novo.
    DominioDescontinuado,
    /// Não começa com `seele://`.
    EsquemaDesconhecido,
    /// Não há endereço depois do esquema.
    SemEndereco,
    /// O endereço tem caractere que endereço não tem.
    EnderecoInvalido,
    /// Um IPv6 escrito sem colchetes.
    ///
    /// Erro próprio, e não [`ErroDeUri::EnderecoInvalido`], porque a correção é
    /// específica e quem colou o endereço consegue fazê-la: `2001:db8::1` vira
    /// `[2001:db8::1]`. Ver [`separar`].
    EnderecoIpv6SemColchetes,
    /// O bilhete de encontro não tem as duas metades, ou uma delas não serve.
    ///
    /// Erro próprio porque a correção é diferente: aqui não falta pontuação num
    /// endereço, falta metade do bilhete — e meio bilhete não leva a lugar
    /// nenhum. Ver [`Bilhete`].
    BilheteInvalido,
    /// A impressão digital não é hexadecimal de 64 caracteres.
    ImpressaoDigitalInvalida,
    /// O token tem caractere fora do alfabeto de convites.
    TokenInvalido,
    /// A sala de voz não é um número.
    VoiceRoomInvalido,
}

impl fmt::Display for ErroDeUri {
    fn fmt(&self, formatador: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatador, "{self:?}")
    }
}

impl std::error::Error for ErroDeUri {}

impl fmt::Display for Convite {
    /// Monta a URI. O que sai daqui é o que se manda para alguém.
    fn fmt(&self, formatador: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatador, "{ESQUEMA}{}", self.alvo)?;

        let mut separador = '?';
        // Antes da impressão digital e do token de propósito: um link cortado
        // na colagem perde o fim, e o fim tem de ser a parte cuja falta é
        // recusada em voz alta — a impressão digital — e não a que sumiria
        // calada, custando um endereço a quem tentar.
        if !self.alternativos.is_empty() {
            write!(formatador, "{separador}alt={}", self.alternativos.join(","))?;
            separador = '&';
        }
        // Ao lado do `alt`, e pelo mesmo motivo: é endereço, e o que se perde
        // ao perdê-lo é um caminho a tentar, não a verificação da identidade.
        if let Some(bilhete) = &self.bilhete {
            write!(formatador, "{separador}enc={bilhete}")?;
            separador = '&';
        }
        if let Some(impressao) = &self.impressao_digital {
            write!(formatador, "{separador}fp={impressao}")?;
            separador = '&';
        }
        if let Some(token) = &self.token {
            write!(formatador, "{separador}convite={token}")?;
            separador = '&';
        }
        // Ao lado do `convite=` (ADR 0076): é dele, e sem ele não abre nada.
        if let Some(segredo) = &self.segredo_cego {
            let segredo = crate::cego::segredo_para_o_link(&segredo.0);
            write!(formatador, "{separador}cego={segredo}")?;
            separador = '&';
        }
        if let Some(voice_room) = self.voice_room {
            write!(formatador, "{separador}room={voice_room}")?;
            separador = '&';
        }
        // **Por último**, e é a mesma ordem de sempre: o que fica no fim é o
        // que pode sumir numa colagem cortada sem custar a entrada. Um link sem
        // a versão continua entrando — perde-se a escolha da versão, não o
        // servidor.
        if let Some(versao) = &self.versao {
            write!(formatador, "{separador}v={versao}")?;
        }
        Ok(())
    }
}

/// Lê um convite escrito como texto.
///
/// Tudo é validado antes de virar `Convite`. Este texto chega colado de uma
/// conversa, e um endereço que passa sem conferência acaba num `connect`.
///
/// # Errors
///
/// [`ErroDeUri`] dizendo o que está errado. Aqui a mensagem específica ajuda e
/// não vaza nada: quem colou o link é quem vai corrigi-lo.
pub fn analisar(texto: &str) -> Result<Convite, ErroDeUri> {
    analisar_com_origem(texto, origem_do_link(texto))
}

/// [`analisar`], com a origem do navegador dada: é o que deixa os testes
/// exercitarem a forma `https` com uma origem de mentira (`origem.invalid`).
///
/// **O desktop lê o link do navegador** com o `fp`, ignorando o `wh=` e o
/// `ate=` (pedido da F4, item 19): eles servem à página, e o nativo confere o
/// certificado pelo TLS. Na forma `https` o `fp` é obrigatório também aqui, e o
/// bilhete do encontro não vale, porque ele não é escrito nessa forma.
fn analisar_com_origem(texto: &str, origem: &str) -> Result<Convite, ErroDeUri> {
    let texto = texto.trim();
    if texto.starts_with("https://") {
        let fragmento = fragmento_do_navegador(texto, origem).map_err(|erro| match erro {
            ErroDoNavegador::DominioDescontinuado => ErroDeUri::DominioDescontinuado,
            _ => ErroDeUri::EsquemaDesconhecido,
        })?;
        let mut convite = analisar_seele(&format!("{ESQUEMA}{fragmento}"))?;
        convite.bilhete = None;
        if convite.impressao_digital.is_none() {
            return Err(ErroDeUri::ImpressaoDigitalInvalida);
        }
        return Ok(convite);
    }
    analisar_seele(texto)
}

/// A leitura do `seele://`, que as duas formas dividem.
fn analisar_seele(texto: &str) -> Result<Convite, ErroDeUri> {
    // URLs compartilhadas podem codificar os colchetes do IPv6. Aceitar as
    // duas escritas sem decodificar separadores como %26 ou %3F, que poderiam
    // mudar os campos do convite. Escapes duplos continuam inválidos.
    let decodificado;
    let texto = if texto.contains('%') {
        decodificado = texto
            .replace("%5B", "[")
            .replace("%5b", "[")
            .replace("%5D", "]")
            .replace("%5d", "]");
        decodificado.as_str()
    } else {
        texto
    };
    let resto = texto
        .strip_prefix(ESQUEMA)
        .ok_or(ErroDeUri::EsquemaDesconhecido)?;

    // A barra antes da consulta é opcional: `seele://host?x=1` e
    // `seele://host/?x=1` são a mesma coisa, e as duas formas serão coladas.
    let (alvo, consulta) = match resto.split_once('?') {
        Some((alvo, consulta)) => (alvo.trim_end_matches('/'), consulta),
        None => (resto.trim_end_matches('/'), ""),
    };

    if alvo.is_empty() {
        return Err(ErroDeUri::SemEndereco);
    }
    validar_alvo(alvo)?;

    let mut convite = Convite::novo(alvo);
    for parte in consulta.split('&').filter(|p| !p.is_empty()) {
        let (chave, valor) = parte.split_once('=').unwrap_or((parte, ""));
        match chave {
            "fp" => {
                validar_impressao_digital(valor)?;
                convite.impressao_digital = Some(valor.to_ascii_lowercase());
            }
            "convite" => {
                validar_token(valor)?;
                convite.token = Some(valor.to_ascii_uppercase());
            }
            // O segredo do convite com a chave (ADR 0076). Um valor torto é
            // **ignorado**, e não recusado: sem ele a pessoa entra do mesmo
            // jeito e lê quando alguém do grupo estiver conectado.
            "cego" => {
                if let Ok(segredo) = crate::cego::segredo_do_link(valor) {
                    convite.segredo_cego = Some(SegredoCego(segredo));
                }
            }
            // Os outros endereços do mesmo servidor. Cada um é validado como o
            // principal: este texto termina num `connect` igual ao outro.
            "alt" => {
                for alternativo in valor.split(',').filter(|parte| !parte.is_empty()) {
                    validar_alvo(alternativo)?;
                    if alternativo == convite.alvo
                        || convite.alternativos.iter().any(|ja| ja == alternativo)
                    {
                        continue;
                    }
                    if convite.alternativos.len() + 1 >= LIMITE_DE_ALVOS {
                        break;
                    }
                    convite.alternativos.push(alternativo.to_owned());
                }
            }
            // O bilhete de encontro. Validado como os outros endereços, e pelo
            // mesmo motivo: as duas metades terminam num `send_to`.
            "enc" => convite.bilhete = Some(Bilhete::ler(valor)?),
            "room" => {
                convite.voice_room = Some(valor.parse().map_err(|_| ErroDeUri::VoiceRoomInvalido)?);
            }
            // A versão que hospeda, para o launcher decidir antes de conectar.
            //
            // **Conferida como versão**, e não aceita como texto: ela vira nome
            // de pasta no depósito de versões, e um valor com `..` ou com barra
            // seria travessia de diretório vinda de um link colado de uma
            // conversa. O `seele-lancador` tem a regra; aqui fica a forma
            // mínima que impede o pior, porque `seele-proto` não pode depender
            // dele — e um valor que não passa é **ignorado**, e não recusado:
            // recusar o link inteiro por causa de um campo novo malformado
            // trancaria a pessoa fora de um servidor que ela alcança.
            //
            // **Desde a 0.16, é a versão do servidor** («1.0»), e não a do app
            // (spec-mestre, §3, item 22). Um link antigo, com a versão do app
            // («0.15.1»), continua lido: quem decide o que ela quer dizer é o
            // launcher. E a forma ficou mais estreita: só números separados por
            // ponto, dois ou três, para que nada aqui vire caminho — o filtro
            // de antes deixava passar `..` (pedido da F4, regra 5).
            // Um valor que não serve cai no braço de baixo, e é ignorado.
            "v" if versao_serve(valor) => convite.versao = Some(valor.to_owned()),
            // Parâmetro desconhecido é ignorado, e de propósito: é o que
            // permite acrescentar um campo depois sem que clientes velhos
            // recusem links novos.
            _ => {}
        }
    }

    Ok(convite)
}

/// Se `valor` serve de versão num link: dois ou três números separados por
/// ponto, cada um com até quatro dígitos.
fn versao_serve(valor: &str) -> bool {
    let partes: Vec<&str> = valor.split('.').collect();
    (2..=3).contains(&partes.len())
        && partes.iter().all(|parte| {
            !parte.is_empty() && parte.len() <= 4 && parte.chars().all(|c| c.is_ascii_digit())
        })
}

/// O link da sala pessoal de quem tem `codigo`: `seele://@XXXX-XXXX-XXXX-XXXX`.
#[must_use]
pub fn link_da_sala(codigo: &crate::codigo::Codigo) -> String {
    format!("{ESQUEMA_DA_SALA}{codigo}")
}

/// O código de um link da sala, se `texto` é um.
///
/// `None` quando o texto não começa com [`ESQUEMA_DA_SALA`]: aí ele é outra
/// coisa (um convite, um endereço), e quem classifica é quem chamou. `Some`
/// com o erro do código quando ele começa como link da sala e o código não
/// fecha — inclusive o «erro de digitação» do verificador, que é dito sem
/// consultar a rede.
#[must_use]
pub fn codigo_do_link(
    texto: &str,
) -> Option<Result<crate::codigo::Codigo, crate::codigo::CodigoInvalido>> {
    let resto = texto.trim().strip_prefix(ESQUEMA_DA_SALA)?;
    let codigo = resto.split(['/', '?']).next().unwrap_or_default();
    Some(crate::codigo::Codigo::ler(codigo))
}

/// O link curto de um servidor (ADR 0069): o código dele e o que viaja na
/// consulta do fragmento.
///
/// **Sem endereço, sem `alt=`, sem `enc=` e sem `fp=`**: o código acha o
/// servidor no ponto de encontro padrão, e a impressão que o ponto devolve é
/// conferida contra ele. **E sem a senha**, pela razão de sempre (ADR 0006): o
/// tipo não tem campo para ela, e o teste
/// `a_senha_nunca_viaja_no_link_curto` falha no dia em que alguém o
/// acrescentar à escrita.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkCurto {
    /// O código do servidor.
    pub codigo: crate::codigo_do_servidor::CodigoDoServidor,
    /// O token de uso único, se o link o trouxe (`convite=`), em maiúsculas
    /// como [`analisar`] o devolve.
    pub token: Option<String>,
    /// A sala de voz a entrar assim que conectar (`room=`).
    pub voice_room: Option<u32>,
    /// A versão do servidor (`v=`), com a mesma regra do convite: um valor que
    /// não serve é ignorado. **A leitura não recusa outra linha**: o app passa
    /// a versão ao launcher (ADR 0046), e a página confere
    /// [`versao_e_desta_linha`] antes de discar.
    pub versao: Option<String>,
    /// **O segredo do convite com a chave** (`cego=`, ADR 0076), como no
    /// [`Convite::segredo_cego`]: é do `convite=`, e vai ao lado dele. Lido
    /// desde a 2.0.3; um valor torto é ignorado, como no convite. Um cliente
    /// de antes ignora o parâmetro e entra **sem a chave**, e por isso o app só
    /// escreve o link curto de um servidor cego quando todos o leem
    /// (`cego.js`, `LINK_CURTO_NO_CONVITE_CEGO`).
    pub segredo_cego: Option<SegredoCego>,
}

/// Por que um texto que tem a forma de um link curto não é um que se abra.
///
/// Só existe para o que [`link_curto_do_texto`] reconheceu como link curto:
/// todo o resto é «não é link curto» (`None`), e quem chamou o lê como outra
/// coisa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroDoLinkCurto {
    /// A origem aposentada. Solicite um link novo.
    DominioDescontinuado,
    /// Não é `https://` da origem configurada, ou não há origem configurada.
    OutraOrigem,
    /// Há uma consulta (`?`) antes do `#`: o token viajaria até o servidor da
    /// página.
    ConsultaForaDoFragmento,
    /// O fragmento é candidato a código e não é um: símbolos a menos ou a mais
    /// (o link cortado na conversa, que é o caso que motivou o link curto), um
    /// caractere fora do alfabeto, ou o verificador que não fecha (o «erro de
    /// digitação»). Tudo dito sem consultar a rede.
    Codigo(crate::codigo_do_servidor::CodigoDoServidorInvalido),
    /// Um campo da consulta não passa na regra que ele tem no convite (o
    /// `convite=` e o `room=`).
    Convite(ErroDeUri),
    /// **Um código do servidor que fecha, misturado com um endereço**: um
    /// `seele://CÓDIGO` com porta, ou com `fp=`, `alt=` ou `enc=` (emenda de
    /// 30/11/2026 ao ADR 0069). O convite comum leria o código como um nome de
    /// máquina e o mandaria ao DNS; a leitura recusa, e a frase pede o link de
    /// novo.
    MisturaComEndereco,
}

impl fmt::Display for ErroDoLinkCurto {
    fn fmt(&self, formatador: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatador, "{self:?}")
    }
}

impl std::error::Error for ErroDoLinkCurto {}

impl LinkCurto {
    /// O link curto deste código, e mais nada.
    #[must_use]
    pub fn novo(codigo: crate::codigo_do_servidor::CodigoDoServidor) -> Self {
        Self {
            codigo,
            token: None,
            voice_room: None,
            versao: None,
            segredo_cego: None,
        }
    }

    /// Acrescenta o segredo do convite com a chave (`cego=`, ADR 0076).
    #[must_use]
    pub const fn com_segredo_cego(mut self, segredo: [u8; 32]) -> Self {
        self.segredo_cego = Some(SegredoCego(segredo));
        self
    }

    /// Acrescenta um token de convite, **em maiúsculas**, como a leitura o
    /// devolve: escrever e ler de volta dá o mesmo `LinkCurto`.
    #[must_use]
    pub fn com_token(mut self, token: impl Into<String>) -> Self {
        self.token = Some(token.into().to_ascii_uppercase());
        self
    }

    /// Acrescenta a sala de voz de destino.
    #[must_use]
    pub fn com_voice_room(mut self, voice_room: u32) -> Self {
        self.voice_room = Some(voice_room);
        self
    }

    /// Diz que versão hospeda este servidor.
    #[must_use]
    pub fn com_versao(mut self, versao: impl Into<String>) -> Self {
        self.versao = Some(versao.into());
        self
    }

    /// Este link na origem e no caminho dados:
    /// `https://<origem><caminho>#<CÓDIGO>?convite=…&room=…&v=…`.
    ///
    /// Tudo vai no fragmento, que o navegador não manda a servidor nenhum,
    /// como no link completo. A ordem da consulta é a do convite: o que pode
    /// sumir numa colagem cortada sem custar a entrada (a versão) vem por
    /// último. Uma versão que a leitura ignoraria não é escrita.
    ///
    /// # Errors
    ///
    /// [`ErroDoLinkCurto::DominioDescontinuado`] para a origem aposentada, e
    /// [`ErroDoLinkCurto::Convite`] com [`ErroDeUri::TokenInvalido`] para um
    /// token que a leitura recusaria: o link escrito sempre se lê de volta.
    pub fn no_navegador(&self, origem: &str, caminho: &str) -> Result<String, ErroDoLinkCurto> {
        if origem_aposentada(origem) {
            return Err(ErroDoLinkCurto::DominioDescontinuado);
        }
        let caminho = if caminho.is_empty() || caminho.starts_with('/') {
            caminho.to_owned()
        } else {
            format!("/{caminho}")
        };
        let mut link = format!("https://{origem}{caminho}#{}", self.codigo);
        self.escrever_a_consulta(&mut link)?;
        Ok(link)
    }

    /// **O convite curto** (ADR 0069, emenda de 30/11/2026):
    /// `seele://XXXXX-XXXXX-XXXXX-XXXXX?convite=…&room=…&v=…`.
    ///
    /// O mesmo link curto, no esquema do app: o código na forma de exibição,
    /// com os hífens, no lugar do endereço, e a mesma consulta, na mesma
    /// ordem. Sem `fp=`, sem `alt=`, sem `enc=` e sem a senha. A leitura é a
    /// de [`link_curto_do_texto`]: escrever e ler de volta dá o mesmo
    /// `LinkCurto`.
    ///
    /// # Errors
    ///
    /// [`ErroDoLinkCurto::Convite`] com [`ErroDeUri::TokenInvalido`] para um
    /// token que a leitura recusaria.
    pub fn link_do_app(&self) -> Result<String, ErroDoLinkCurto> {
        let mut link = format!("{ESQUEMA}{}", self.codigo);
        self.escrever_a_consulta(&mut link)?;
        Ok(link)
    }

    /// A consulta das duas formas: o token, a sala e a versão, nesta ordem.
    /// Uma versão que a leitura ignoraria não é escrita.
    fn escrever_a_consulta(&self, link: &mut String) -> Result<(), ErroDoLinkCurto> {
        escrever_os_campos(
            link,
            self.token.as_deref(),
            self.segredo_cego.as_ref(),
            self.voice_room,
            self.versao.as_deref(),
        )
    }

    /// **O link curto que o produto escreve**: na origem do produto
    /// ([`ORIGEM_DO_NAVEGADOR`]) e na raiz ([`CAMINHO_DO_NAVEGADOR`]).
    ///
    /// # Errors
    ///
    /// Os de [`Self::no_navegador`]: na origem do produto, só o token que a
    /// leitura recusaria.
    pub fn link_do_navegador(&self) -> Result<String, ErroDoLinkCurto> {
        self.no_navegador(ORIGEM_DO_NAVEGADOR, CAMINHO_DO_NAVEGADOR)
    }
}

/// O link curto que `texto` é, se ele é um (ADR 0069).
///
/// - `None` quando o texto **não é link curto**: não é `https://` nem o convite
///   curto `seele://CÓDIGO` (ver [`convite_curto_do_texto`]), não tem
///   fragmento, o fragmento traz `fp=` — esse é o convite de sempre, de um
///   servidor com um nome de máquina que parece um código, e quem o lê é
///   [`analisar`] ou [`analisar_no_navegador`] —, ou a cabeça do fragmento não
///   é candidata a código.
/// - **Candidata a código** é a cabeça (a parte antes do `?`, sem a barra
///   final) feita só de letras, números, hífen e espaço — sem `.`, `:`, `[`
///   nem `]`, que são de endereço — e com pelo menos
///   [`MINIMO_DE_SIMBOLOS_DO_CANDIDATO`] símbolos. Alargar o reconhecimento
///   não muda o que entra: na forma `https`, todo convite legítimo traz
///   `fp=`, e um fragmento sem ele já era recusado. Muda só a frase do erro,
///   que passa a ser a do código cortado ou digitado errado, e não «sem
///   impressão digital».
/// - Sem consulta, a **pontuação que um chat cola no fim** (`.`, `,`, `;`,
///   `:`, `!`, `?`, `)`, `]`, `}`, `>`, aspas) sai da cabeça antes da leitura:
///   «entra em https://seele.sh/#CÓDIGO.» vale.
/// - `Some(Err(…))` quando ele é link curto e não se abre: as regras de origem
///   de [`analisar_no_navegador`] (a origem aposentada, outra origem, a
///   consulta fora do fragmento), o código cortado, com um caractere que não é
///   de código ou com o verificador que não fecha ([`ErroDoLinkCurto::Codigo`]),
///   ou um `convite=` ou `room=` torto.
/// - `Some(Ok(…))` com o código, o token, a sala e a versão.
///
/// Um parâmetro desconhecido é ignorado, como no convite: um `alt=` ou um
/// `enc=` que alguém acrescente não vira endereço nenhum, porque o link curto
/// acha o servidor pelo código. `origem` é a de [`analisar_no_navegador`]: a
/// página passa a dela, e o app passa [`origem_do_link`].
///
/// **E o convite curto `seele://CÓDIGO`** (emenda de 30/11/2026), lido por
/// [`convite_curto_do_texto`] com as regras dele, que não dependem da origem.
#[must_use]
pub fn link_curto_do_texto(
    texto: &str,
    origem: &str,
) -> Option<Result<LinkCurto, ErroDoLinkCurto>> {
    let texto = texto.trim();
    if texto.starts_with(ESQUEMA) {
        return convite_curto_do_texto(texto);
    }
    if !texto.starts_with("https://") {
        return None;
    }
    let (_, fragmento) = texto.split_once('#')?;
    let (antes, consulta) = fragmento.split_once('?').unwrap_or((fragmento, ""));
    let traz_fp = consulta
        .split('&')
        .any(|parte| parte == "fp" || parte.starts_with("fp="));
    if traz_fp {
        return None;
    }
    let cabeca = if consulta.is_empty() {
        antes.trim_end_matches(|c: char| c == '/' || PONTUACAO_DE_CHAT.contains(&c))
    } else {
        antes.trim_end_matches('/')
    };
    if !candidata_a_codigo(cabeca) {
        return None;
    }
    Some(ler_link_curto(texto, origem, cabeca, consulta))
}

/// Quantos símbolos, no mínimo, uma cabeça de fragmento precisa ter para ser
/// lida como um código de servidor (com erro, se for o caso): metade dos 20.
/// Abaixo disto, um fragmento curto e sem `fp=` não é tratado como código.
pub const MINIMO_DE_SIMBOLOS_DO_CANDIDATO: usize = 10;

/// O que um chat cola no fim de um link: o ponto final da frase, a vírgula,
/// o parêntese que fecha, as aspas.
const PONTUACAO_DE_CHAT: [char; 18] = [
    '.', ',', ';', ':', '!', '?', ')', ']', '}', '>', '"', '\'', '“', '”', '‘', '’', '«', '»',
];

/// Se a cabeça de um fragmento é candidata a código: só letras, números,
/// hífen e espaço, e pelo menos [`MINIMO_DE_SIMBOLOS_DO_CANDIDATO`] símbolos.
fn candidata_a_codigo(cabeca: &str) -> bool {
    let so_de_codigo = cabeca
        .chars()
        .all(|c| c.is_alphanumeric() || c == '-' || c == ' ');
    let simbolos = cabeca.chars().filter(|c| c.is_alphanumeric()).count();
    so_de_codigo && simbolos >= MINIMO_DE_SIMBOLOS_DO_CANDIDATO
}

/// **O convite curto** `seele://XXXXX-XXXXX-XXXXX-XXXXX[?convite=…&room=…&v=…]`
/// que `texto` é, se ele é um (ADR 0069, emenda de 30/11/2026).
///
/// O esquema é o dos convites, e a regra que separa o código de um nome de
/// máquina é estreita de propósito, para nenhum convite de antes mudar de
/// leitura sem motivo:
///
/// - `seele://@CÓDIGO` é a sala pessoal ([`codigo_do_link`]): `None`;
/// - com `fp=`, `alt=` ou `enc=` na consulta, ou com porta, é o convite de
///   sempre ([`analisar`]): `None`. **Menos quando a autoridade, sem a porta, é
///   um código do servidor que fecha** (20 símbolos, verificador certo, sem
///   separador ou na forma de exibição): aí é
///   [`ErroDoLinkCurto::MisturaComEndereco`], porque o convite comum mandaria o
///   código ao DNS;
/// - uma autoridade com `.`, `:` (a porta), `[`, `]`, `%` ou outro caractere que
///   não é letra, número ou hífen é endereço: `None`;
/// - **sem separador**, só 20 símbolos do alfabeto são código: com o
///   verificador certo, o código; com ele errado, código com erro. Outro
///   tamanho, ou um caractere fora do alfabeto (o `u`), é endereço: `None`;
/// - **com hífen**, só a forma de exibição
///   ([`crate::codigo_do_servidor::na_forma_de_exibicao`], a mesma regra do
///   código solto): 20 símbolos que fecham são código, e o resto (17 a 19 ou
///   21 ou mais símbolos, um caractere estranho, o verificador) é código com
///   erro. Fora dela, endereço: `None`.
///
/// Maiúsculas ou minúsculas, como o código solto. Sem consulta, a pontuação
/// que um chat cola no fim sai antes da leitura. A consulta é a do link curto
/// (`convite=`, `room=`, `v=`; o resto é ignorado), e a senha nunca vem (ADR
/// 0006).
///
/// **O que muda de leitura** em relação a antes desta emenda: um
/// `seele://<nome>` sem `fp=` e sem porta, cujo nome é um rótulo só, sem `u`,
/// com exatamente 20 letras e números, ou de quatro ou mais grupos de cinco
/// separados por hífen. Antes era um convite sem impressão para essa máquina.
/// Nenhum outro convite muda.
#[must_use]
pub fn convite_curto_do_texto(texto: &str) -> Option<Result<LinkCurto, ErroDoLinkCurto>> {
    use crate::codigo_do_servidor::{
        na_forma_de_exibicao, CodigoDoServidor, CodigoDoServidorInvalido,
    };
    let texto = texto.trim();
    if texto.starts_with(ESQUEMA_DA_SALA) {
        return None;
    }
    let resto = texto.strip_prefix(ESQUEMA)?;
    let (antes, consulta) = resto.split_once('?').unwrap_or((resto, ""));
    let com_endereco = consulta.split('&').any(|parte| {
        let chave = parte.split_once('=').map_or(parte, |(chave, _)| chave);
        matches!(chave, "fp" | "alt" | "enc")
    });
    // **Um código que fecha, misturado com um endereço** (a porta, ou `fp=`,
    // `alt=`, `enc=`): o convite comum leria o código como nome de máquina e o
    // resolveria no DNS. Só com o código inteiro e o verificador certo; outra
    // autoridade continua sendo o convite de sempre.
    let (sem_porta, com_porta) = match antes.trim_end_matches('/').rsplit_once(':') {
        Some((maquina, porta))
            if !porta.is_empty() && porta.chars().all(|c| c.is_ascii_digit()) =>
        {
            (maquina, true)
        }
        _ => (antes.trim_end_matches('/'), false),
    };
    if com_endereco || com_porta {
        let forma = !sem_porta.contains('-') || na_forma_de_exibicao(sem_porta);
        let so_de_codigo = sem_porta
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-');
        if so_de_codigo && forma && CodigoDoServidor::ler(sem_porta).is_ok() {
            return Some(Err(ErroDoLinkCurto::MisturaComEndereco));
        }
        return None;
    }
    let autoridade = if consulta.is_empty() {
        antes.trim_end_matches(|c: char| c == '/' || PONTUACAO_DE_CHAT.contains(&c))
    } else {
        antes.trim_end_matches('/')
    };
    if autoridade.is_empty()
        || !autoridade
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-')
    {
        return None;
    }
    let lido = CodigoDoServidor::ler(autoridade);
    let codigo = if autoridade.contains('-') {
        if !na_forma_de_exibicao(autoridade) {
            return None;
        }
        lido
    } else {
        match lido {
            Ok(codigo) => Ok(codigo),
            Err(CodigoDoServidorInvalido::Verificador) => {
                Err(CodigoDoServidorInvalido::Verificador)
            }
            // Outro tamanho, ou o `u`: um nome de máquina de um rótulo só.
            Err(_) => return None,
        }
    };
    Some(
        codigo
            .map_err(ErroDoLinkCurto::Codigo)
            .and_then(|codigo| ler_a_consulta(LinkCurto::novo(codigo), consulta)),
    )
}

/// **O convite por nome** `seele://serginho[?convite=…&room=…&v=…]` (desenho
/// de 03/12/2026, pedaço F; emenda de 03/12/2026 ao ADR 0069): o nome
/// personalizado de um servidor e o que viaja na consulta.
///
/// O nome não acha servidor nenhum sozinho: quem abre pergunta ao serviço de
/// contas (`GET /v1/resolver/{nome}`), confere a assinatura do serviço sobre
/// o nome e o código, e segue com [`LinkPorNome::com_codigo`] pelo caminho do
/// convite curto, que confere a impressão do servidor contra o código. Sem
/// endereço, sem `fp=`, `alt=` nem `enc=`, e sem a senha (ADR 0006).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkPorNome {
    /// O nome, já lido pela regra dos nomes
    /// ([`crate::nome_do_servidor::NomeDoServidor::ler`]), em minúsculas.
    pub nome: crate::nome_do_servidor::NomeDoServidor,
    /// O token de uso único (`convite=`), em maiúsculas, como no link curto.
    pub token: Option<String>,
    /// A sala de voz a entrar assim que conectar (`room=`).
    pub voice_room: Option<u32>,
    /// A versão do servidor (`v=`), com a regra do link curto.
    pub versao: Option<String>,
}

impl LinkPorNome {
    /// O link curto do código que o nome resolveu, com a consulta deste link:
    /// daqui em diante, é o caminho do convite curto.
    #[must_use]
    pub fn com_codigo(&self, codigo: crate::codigo_do_servidor::CodigoDoServidor) -> LinkCurto {
        LinkCurto {
            codigo,
            token: self.token.clone(),
            voice_room: self.voice_room,
            versao: self.versao.clone(),
            segredo_cego: None,
        }
    }

    /// Este convite, no esquema do app: `seele://<nome>?convite=…&room=…&v=…`.
    /// Ler de volta dá o mesmo `LinkPorNome`.
    ///
    /// # Errors
    ///
    /// [`ErroDoLinkCurto::Convite`] com [`ErroDeUri::TokenInvalido`] para um
    /// token que a leitura recusaria.
    pub fn link_do_app(&self) -> Result<String, ErroDoLinkCurto> {
        let mut link = format!("{ESQUEMA}{}", self.nome);
        escrever_os_campos(
            &mut link,
            self.token.as_deref(),
            None,
            self.voice_room,
            self.versao.as_deref(),
        )?;
        Ok(link)
    }
}

/// **O convite por nome** que `texto` é, se ele é um (emenda de 03/12/2026 ao
/// ADR 0069). A regra, estreita de propósito, e lida **depois** da do convite
/// curto:
///
/// - `seele://@…` é a sala pessoal: `None`;
/// - o que [`convite_curto_do_texto`] reconhece (um código, um código com
///   erro, a mistura de código e endereço) não é nome: `None`;
/// - com `fp=`, `alt=` ou `enc=` na consulta, é o convite de sempre: `None`;
/// - a autoridade (sem a barra final e, sem consulta, sem a pontuação que um
///   chat cola no fim) com `.`, `:` (a porta), `[`, `]`, `%`, `@`, `/` ou outro
///   caractere que não é letra, número ou hífen é endereço: `None`;
/// - e ela tem de ser um nome pela regra dos nomes
///   ([`crate::nome_do_servidor::NomeDoServidor::ler`]: 3 a 32 caracteres
///   `[a-z0-9-]`, sem hífen nas pontas, não `localhost`); maiúsculas valem e
///   viram minúsculas. O que não é nome continua sendo o convite de sempre
///   (`seele://ab`, `seele://localhost`): `None`.
///
/// `Some(Err(…))` só para um nome com a consulta torta (o `convite=` ou o
/// `room=`), com o erro do link curto. Parâmetro desconhecido é ignorado.
///
/// **O que muda de leitura**: um `seele://<nome>` sem ponto, sem porta e sem
/// `fp=`, `alt=` nem `enc=`, que antes era um convite sem impressão para a
/// máquina `<nome>` da rede local, passa a ser um nome. Quem quer a máquina
/// escreve a porta (`seele://meupc:8383`). [`analisar`] não muda: quem quer o
/// nome pergunta antes, como pelo convite curto.
#[must_use]
pub fn convite_por_nome_do_texto(texto: &str) -> Option<Result<LinkPorNome, ErroDoLinkCurto>> {
    let texto = texto.trim();
    if texto.starts_with(ESQUEMA_DA_SALA) {
        return None;
    }
    let resto = texto.strip_prefix(ESQUEMA)?;
    if convite_curto_do_texto(texto).is_some() {
        return None;
    }
    let (antes, consulta) = resto.split_once('?').unwrap_or((resto, ""));
    let com_endereco = consulta.split('&').any(|parte| {
        let chave = parte.split_once('=').map_or(parte, |(chave, _)| chave);
        matches!(chave, "fp" | "alt" | "enc")
    });
    if com_endereco {
        return None;
    }
    let autoridade = if consulta.is_empty() {
        antes.trim_end_matches(|c: char| c == '/' || PONTUACAO_DE_CHAT.contains(&c))
    } else {
        antes.trim_end_matches('/')
    };
    if !autoridade
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-')
    {
        return None;
    }
    let nome = crate::nome_do_servidor::NomeDoServidor::ler(autoridade).ok()?;
    Some(
        ler_os_campos(consulta).map(|(token, voice_room, versao)| LinkPorNome {
            nome,
            token,
            voice_room,
            versao,
        }),
    )
}

/// O resto de [`link_curto_do_texto`], para um texto que já é link curto.
fn ler_link_curto(
    texto: &str,
    origem: &str,
    codigo: &str,
    consulta: &str,
) -> Result<LinkCurto, ErroDoLinkCurto> {
    fragmento_do_navegador(texto, origem).map_err(|erro| match erro {
        ErroDoNavegador::DominioDescontinuado => ErroDoLinkCurto::DominioDescontinuado,
        ErroDoNavegador::ConsultaForaDoFragmento => ErroDoLinkCurto::ConsultaForaDoFragmento,
        _ => ErroDoLinkCurto::OutraOrigem,
    })?;
    let codigo = crate::codigo_do_servidor::CodigoDoServidor::ler(codigo)
        .map_err(ErroDoLinkCurto::Codigo)?;
    ler_a_consulta(LinkCurto::novo(codigo), consulta)
}

/// A consulta das duas formas do link curto: `convite=`, `room=` e `v=`, com as
/// regras do convite; parâmetro desconhecido é ignorado.
fn ler_a_consulta(mut link: LinkCurto, consulta: &str) -> Result<LinkCurto, ErroDoLinkCurto> {
    let (token, voice_room, versao) = ler_os_campos(consulta)?;
    link.token = token;
    link.voice_room = voice_room;
    link.versao = versao;
    link.segredo_cego = ler_o_segredo_cego(consulta);
    Ok(link)
}

/// O `cego=` de uma consulta do link curto (ADR 0076), com a regra do
/// convite: um valor torto é ignorado, e não recusado. Sem ele a pessoa entra
/// do mesmo jeito e lê quando alguém do grupo estiver conectado.
fn ler_o_segredo_cego(consulta: &str) -> Option<SegredoCego> {
    consulta
        .split('&')
        .filter_map(|parte| parte.split_once('='))
        .filter(|(chave, _)| *chave == "cego")
        .find_map(|(_, valor)| crate::cego::segredo_do_link(valor).ok())
        .map(SegredoCego)
}

/// A consulta do link curto e do convite por nome: o token, o segredo do
/// convite com a chave (só o link curto), a sala e a versão, nesta ordem — a
/// do convite. Uma versão que a leitura ignoraria não é escrita.
fn escrever_os_campos(
    link: &mut String,
    token: Option<&str>,
    segredo_cego: Option<&SegredoCego>,
    voice_room: Option<u32>,
    versao: Option<&str>,
) -> Result<(), ErroDoLinkCurto> {
    use fmt::Write as _;
    let mut separador = '?';
    if let Some(token) = token {
        validar_token(token).map_err(ErroDoLinkCurto::Convite)?;
        let _ = write!(link, "{separador}convite={token}");
        separador = '&';
    }
    if let Some(segredo) = segredo_cego {
        let segredo = crate::cego::segredo_para_o_link(&segredo.0);
        let _ = write!(link, "{separador}cego={segredo}");
        separador = '&';
    }
    if let Some(voice_room) = voice_room {
        let _ = write!(link, "{separador}room={voice_room}");
        separador = '&';
    }
    if let Some(versao) = versao.filter(|v| versao_serve(v)) {
        let _ = write!(link, "{separador}v={versao}");
    }
    Ok(())
}

/// O token, a sala e a versão de uma consulta do link curto ou do convite por
/// nome, com as regras do convite.
type CamposDaConsulta = (Option<String>, Option<u32>, Option<String>);

/// Lê os [`CamposDaConsulta`]; parâmetro desconhecido é ignorado.
fn ler_os_campos(consulta: &str) -> Result<CamposDaConsulta, ErroDoLinkCurto> {
    let (mut token, mut voice_room, mut versao) = (None, None, None);
    for parte in consulta.split('&').filter(|parte| !parte.is_empty()) {
        let (chave, valor) = parte.split_once('=').unwrap_or((parte, ""));
        match chave {
            "convite" => {
                validar_token(valor).map_err(ErroDoLinkCurto::Convite)?;
                token = Some(valor.to_ascii_uppercase());
            }
            "room" => {
                voice_room = Some(
                    valor
                        .parse()
                        .map_err(|_| ErroDoLinkCurto::Convite(ErroDeUri::VoiceRoomInvalido))?,
                );
            }
            "v" if versao_serve(valor) => versao = Some(valor.to_owned()),
            // Parâmetro desconhecido é ignorado, como no convite.
            _ => {}
        }
    }
    Ok((token, voice_room, versao))
}

/// Um convite lido da forma do navegador.
///
/// Na 0.17 é o convite inteiro, **com** o bilhete do encontro: o ponto do
/// `enc=` é o STUN e o sinal da página (contrato da 0.17, D7 e D8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConviteDoNavegador {
    /// O convite, como o `seele://` o daria.
    pub convite: Convite,
}

/// Por que um texto não é um link do navegador.
///
/// Só a página o lê: é o vocabulário dela, e o desktop continua com
/// [`ErroDeUri`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroDoNavegador {
    /// O convite usa a origem aposentada. Solicite um convite novo.
    DominioDescontinuado,
    /// Não é `https://` da origem configurada, ou não há origem configurada.
    OutraOrigem,
    /// Há uma consulta (`?`) antes do `#`. O convite nunca vai na consulta,
    /// que viaja até o servidor da página.
    ConsultaForaDoFragmento,
    /// Não há fragmento: o link não leva servidor nenhum.
    SemFragmento,
    /// O fragmento não é o corpo de um convite.
    Convite(ErroDeUri),
    /// Falta o `fp=`, que na forma do navegador é obrigatório: é ele que a
    /// página escreve como o `a=fingerprint` do anfitrião.
    SemImpressaoDigital,
    /// **O link é de um Servidor de outra linha** (a 0.16, o Servidor 1, ou
    /// anterior; ou um posterior a este): o `v=` diz outra linha, ou o link traz
    /// o `wh=` dos certificados curtos, que só a linha 1 escreve. A página da
    /// 0.17 fala WebRTC e não conversa com ele, e diz isso antes de discar.
    OutraLinha {
        /// O `v=` do link, quando ele traz um.
        versao: Option<String>,
    },
}

impl fmt::Display for ErroDoNavegador {
    fn fmt(&self, formatador: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatador, "{self:?}")
    }
}

impl std::error::Error for ErroDoNavegador {}

/// Se a versão do `v=` é da linha deste build: o mesmo número antes do primeiro
/// ponto que o de [`crate::version::VERSAO_DO_SERVIDOR`].
#[must_use]
pub fn versao_e_desta_linha(versao: &str) -> bool {
    let maior = |texto: &str| texto.split('.').next().map(str::to_owned);
    maior(versao) == maior(crate::version::VERSAO_DO_SERVIDOR)
}

/// O fragmento de um link `https://<origem>/<caminho>#<fragmento>`.
fn fragmento_do_navegador<'a>(texto: &'a str, origem: &str) -> Result<&'a str, ErroDoNavegador> {
    if link_aposentado(texto) || origem_aposentada(origem) {
        return Err(ErroDoNavegador::DominioDescontinuado);
    }
    if origem.is_empty() {
        return Err(ErroDoNavegador::OutraOrigem);
    }
    let resto = texto
        .trim()
        .strip_prefix("https://")
        .and_then(|resto| resto.strip_prefix(origem))
        .ok_or(ErroDoNavegador::OutraOrigem)?;
    let (caminho, fragmento) = resto.split_once('#').ok_or(ErroDoNavegador::SemFragmento)?;
    // Depois da origem vem o caminho, ou nada. Sem esta conferência,
    // `https://origem.invalid.outra.exemplo/` passaria pela origem.
    if !(caminho.is_empty() || caminho.starts_with('/')) {
        return Err(ErroDoNavegador::OutraOrigem);
    }
    if caminho.contains('?') {
        return Err(ErroDoNavegador::ConsultaForaDoFragmento);
    }
    if fragmento.is_empty() {
        return Err(ErroDoNavegador::SemFragmento);
    }
    Ok(fragmento)
}

/// Lê um link da forma do navegador, com as regras dela (ADR 0057, emenda ao
/// 0006; contrato da 0.17).
///
/// # Errors
///
/// [`ErroDoNavegador`], que diz qual regra o texto quebrou.
pub fn analisar_no_navegador(
    texto: &str,
    origem: &str,
) -> Result<ConviteDoNavegador, ErroDoNavegador> {
    let fragmento = fragmento_do_navegador(texto, origem)?;
    let consulta = fragmento
        .split_once('?')
        .map_or("", |(_, consulta)| consulta);
    let tem_hashes_da_linha_um = consulta
        .split('&')
        .any(|parte| parte == "wh" || parte.starts_with("wh="));
    // A linha vem antes de tudo: um link da 0.16 que falhasse por outra regra
    // seria dito «incompleto», e a frase certa é «abra a 0.16».
    let convite = analisar_seele(&format!("{ESQUEMA}{fragmento}"));
    let versao = convite.as_ref().ok().and_then(|lido| lido.versao.clone());
    if tem_hashes_da_linha_um || versao.as_deref().is_some_and(|v| !versao_e_desta_linha(v)) {
        return Err(ErroDoNavegador::OutraLinha { versao });
    }
    let convite = convite.map_err(ErroDoNavegador::Convite)?;
    if convite.impressao_digital.is_none() {
        return Err(ErroDoNavegador::SemImpressaoDigital);
    }
    Ok(ConviteDoNavegador { convite })
}

impl Convite {
    /// Este convite na forma do navegador:
    /// `https://<origem><caminho>#<corpo do seele://>`, com o bilhete.
    ///
    /// # Errors
    ///
    /// [`ErroDoNavegador::SemImpressaoDigital`] sem `fp`.
    pub fn no_navegador(&self, origem: &str, caminho: &str) -> Result<String, ErroDoNavegador> {
        if origem_aposentada(origem) {
            return Err(ErroDoNavegador::DominioDescontinuado);
        }
        if let Some(bilhete) = &self.bilhete {
            Bilhete::novo(&bilhete.ponto, &bilhete.aviso).map_err(ErroDoNavegador::Convite)?;
        }
        if self.impressao_digital.is_none() {
            return Err(ErroDoNavegador::SemImpressaoDigital);
        }
        let corpo = self.to_string();
        let corpo = corpo.strip_prefix(ESQUEMA).unwrap_or(&corpo);
        // Evita que detectores de links em mensagens tratem os colchetes do
        // IPv6 como pontuação externa e cortem o convite antes do fp.
        let corpo = corpo.replace('[', "%5B").replace(']', "%5D");
        let caminho = if caminho.is_empty() || caminho.starts_with('/') {
            caminho.to_owned()
        } else {
            format!("/{caminho}")
        };
        Ok(format!("https://{origem}{caminho}#{corpo}"))
    }

    /// **O link do navegador que o produto escreve**: na origem do produto
    /// ([`ORIGEM_DO_NAVEGADOR`]) e na raiz ([`CAMINHO_DO_NAVEGADOR`], D-web-4).
    ///
    /// O corpo inteiro — o endereço, a impressão, o `convite=`, o bilhete — vai
    /// no fragmento, que o navegador não manda a servidor nenhum: o host
    /// estático da origem nunca o recebe, e ele fica fora do registro de acesso
    /// dele. O teste `o_link_do_produto_leva_o_corpo_so_no_fragmento` segura
    /// isso.
    ///
    /// # Errors
    ///
    /// Os de [`Self::no_navegador`].
    pub fn link_do_navegador(&self) -> Result<String, ErroDoNavegador> {
        self.no_navegador(ORIGEM_DO_NAVEGADOR, CAMINHO_DO_NAVEGADOR)
    }
}

/// **O link de um convite com a chave de um servidor cego**: por onde a
/// sessão entrou (`endereco`), a impressão do certificado, o token que o
/// servidor deu e o `cego=` que o chaveiro sorteou. O segredo só existe neste
/// link: o servidor nunca o viu.
///
/// Quem entrou **pelo código** (`#CÓDIGO`, ADR 0069: o `seele://nome`, o
/// código colado, o link curto) não tem endereço para escrever, e o convite de
/// sempre saía `seele://#CÓDIGO?fp=…`, que nenhuma leitura abre (relato do
/// dono, 05/12). Para ele, o link é o **curto**, `seele://CÓDIGO?convite=…&
/// cego=…`: quem o abre acha o servidor pelo código, como o dono achou. Os
/// apps lêem o `cego=` do link curto desde a 2.0.3.
#[must_use]
pub fn link_do_convite_cego(
    endereco: &str,
    impressao: Option<String>,
    token: &str,
    segredo: Option<[u8; 32]>,
) -> String {
    let endereco = endereco.trim();
    if let Some(codigo) = endereco
        .strip_prefix('#')
        .and_then(|codigo| crate::codigo_do_servidor::CodigoDoServidor::ler(codigo).ok())
    {
        let mut curto = LinkCurto::novo(codigo);
        curto.token = Some(token.to_owned());
        curto.segredo_cego = segredo.map(SegredoCego);
        if let Ok(link) = curto.link_do_app() {
            return link;
        }
    }
    let mut convite = Convite::novo(endereco);
    convite.impressao_digital = impressao;
    convite.token = Some(token.to_owned());
    if let Some(segredo) = segredo {
        convite = convite.com_segredo_cego(segredo);
    }
    convite.to_string()
}

/// **A forma do navegador de um convite do app** (`seele://…`), para quem
/// não tem o app (relato do dono, 05/12: «não consigo pegar o link de
/// navegador»): o convite de sempre vira `https://<origem>/#<corpo>`, e o
/// convite curto vira o link curto `https://<origem>/#CÓDIGO?convite=…`, com
/// o `cego=` nos dois. `None` para o que não é convite, ou que a forma do
/// navegador não aceita (sem `fp=`).
#[must_use]
pub fn link_do_navegador_do_convite(link: &str) -> Option<String> {
    if let Some(curto) = convite_curto_do_texto(link) {
        return curto.ok()?.link_do_navegador().ok();
    }
    analisar(link).ok()?.link_do_navegador().ok()
}

/// Um alvo já separado em máquina e porta.
///
/// `maquina` vem **sem colchetes**: `[2001:db8::1]:8383` devolve
/// `2001:db8::1`. É a forma que `(maquina, porta).to_socket_addrs()` aceita e a
/// forma que se compara com um [`std::net::IpAddr`] — as duas coisas que quem
/// chama vai fazer em seguida.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Alvo<'a> {
    /// Nome ou endereço, sem colchetes e sem porta.
    pub maquina: &'a str,
    /// A porta escrita, ou [`PORTA_PADRAO`] se o texto não trouxe uma.
    pub porta: u16,
}

/// Separa `host[:porta]` em máquina e porta, entendendo IPv6.
///
/// # Por que isto não é um `rsplit_once(':')`
///
/// O separador de porta e o separador de um IPv6 são o mesmo caractere, e as
/// cascas resolviam isso com `rsplit_once(':')` — que em `[2001:db8::1]:8383`
/// devolve a máquina com colchetes (que nenhum resolvedor aceita) e em
/// `2001:db8::1` devolve `2001:db8:` na porta `1`, um endereço que não existe.
/// A regra da RFC 3986 é a dos colchetes, e ela mora aqui, uma vez.
///
/// # Errors
///
/// [`ErroDeUri::EnderecoIpv6SemColchetes`] quando o texto tem mais de um `:` e
/// nenhum colchete — o caso de quem copiou o endereço de um `ip addr` e colou
/// cru. [`ErroDeUri::EnderecoInvalido`] para o resto.
pub fn separar(alvo: &str) -> Result<Alvo<'_>, ErroDeUri> {
    separar_com(alvo, PORTA_PADRAO)
}

/// Separa o endereço de um **ponto de encontro** em máquina e porta.
///
/// É a regra de [`Bilhete::ponto`] para quem tem só o texto do ponto: um ponto
/// escrito sem porta atende na [`crate::encontro::PORTA_PADRAO`], e não na do
/// servidor. Ela existe porque o texto viaja sozinho (a lista de conhecidos o
/// guarda, e a consulta ao quarto o recebe assim). Quem o recebia passava o
/// texto cru a `lookup_host`, que recusa nome sem porta, e a pergunta ao
/// quarto nunca saiu (análise de 22/09/2026, §2.1).
///
/// # Errors
///
/// O mesmo [`ErroDeUri`] de um alvo torto: este texto acaba num `send_to`. E
/// [`ErroDeUri::EnderecoInvalido`] para o texto vazio, que `validar_alvo` deixa
/// passar: sem isto ele ia ao DNS como um nome, e a consulta ao quarto dizia
/// que o ponto «não resolveu», culpando o DNS por um link sem ponto.
pub fn separar_ponto(alvo: &str) -> Result<Alvo<'_>, ErroDeUri> {
    if alvo.is_empty() {
        return Err(ErroDeUri::EnderecoInvalido);
    }
    validar_alvo(alvo)?;
    separar_com(alvo, crate::encontro::PORTA_PADRAO)
}

/// O mesmo, dizendo qual é a porta de quem não escreveu uma.
///
/// Existe porque nem todo endereço que atravessa um convite é um servidor: o ponto
/// de encontro do degrau 4 atende noutra porta, e herdar a 8383 ali mandaria o
/// pedido para o lugar errado sem ninguém ter escrito nada errado.
fn separar_com(alvo: &str, padrao: u16) -> Result<Alvo<'_>, ErroDeUri> {
    if let Some(depois_do_colchete) = alvo.strip_prefix('[') {
        let (dentro, resto) = depois_do_colchete
            .split_once(']')
            .ok_or(ErroDeUri::EnderecoInvalido)?;
        if dentro.is_empty() {
            return Err(ErroDeUri::EnderecoInvalido);
        }
        let porta = if resto.is_empty() {
            padrao
        } else {
            resto
                .strip_prefix(':')
                .ok_or(ErroDeUri::EnderecoInvalido)?
                .parse()
                .map_err(|_| ErroDeUri::EnderecoInvalido)?
        };
        return Ok(Alvo {
            maquina: dentro,
            porta,
        });
    }

    match alvo.rsplit_once(':') {
        // Dois `:` e nenhum colchete só pode ser um IPv6 escrito cru. Tratá-lo
        // como `host:porta` produziria uma máquina que não existe e uma porta
        // que não foi pedida, e o erro apareceria muito longe daqui.
        Some((antes, _)) if antes.contains(':') => Err(ErroDeUri::EnderecoIpv6SemColchetes),
        Some((maquina, porta)) => {
            if maquina.is_empty() {
                return Err(ErroDeUri::EnderecoInvalido);
            }
            Ok(Alvo {
                maquina,
                porta: porta.parse().map_err(|_| ErroDeUri::EnderecoInvalido)?,
            })
        }
        None => Ok(Alvo {
            maquina: alvo,
            porta: padrao,
        }),
    }
}

/// Só o que aparece num `host[:porta]`.
///
/// Estreito por escolha. Este texto vira endereço de conexão, e a lista curta é
/// mais fácil de defender do que a lista de tudo que já foi visto por aí.
///
/// A separação faz parte da validação de propósito: um `Convite` que saiu de
/// [`analisar`] sempre se separa, e quem chama [`separar`] depois não precisa
/// tratar um erro que não pode acontecer.
fn validar_alvo(alvo: &str) -> Result<(), ErroDeUri> {
    if alvo.len() > 255 {
        return Err(ErroDeUri::EnderecoInvalido);
    }
    let permitido = alvo
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '[' | ']' | '_'));
    if !permitido {
        return Err(ErroDeUri::EnderecoInvalido);
    }
    // Uma porta que não é número transformaria o erro num `connect` estranho
    // lá adiante, longe daqui.
    separar(alvo).map(|_| ())
}

/// SHA-256 em hexadecimal: 64 caracteres, nada mais.
fn validar_impressao_digital(valor: &str) -> Result<(), ErroDeUri> {
    if valor.len() == 64 && valor.chars().all(|c| c.is_ascii_hexdigit()) {
        Ok(())
    } else {
        Err(ErroDeUri::ImpressaoDigitalInvalida)
    }
}

/// O alfabeto dos convites: base32 de Crockford, maiúsculas.
fn validar_token(valor: &str) -> Result<(), ErroDeUri> {
    if valor.is_empty() || valor.len() > 64 {
        return Err(ErroDeUri::TokenInvalido);
    }
    if valor.chars().all(|c| c.is_ascii_alphanumeric()) {
        Ok(())
    } else {
        Err(ErroDeUri::TokenInvalido)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FP: &str = "3cbcfb0212da738f89c156de86eb280adee30fd6b907523b898fedcb2b1de5b9";

    #[test]
    fn o_minimo_e_um_endereco() {
        let convite = analisar("seele://server.exemplo:8383").expect("analisar");
        assert_eq!(convite.alvo, "server.exemplo:8383");
        assert_eq!(convite.impressao_digital, None);
        assert_eq!(convite.token, None);
    }

    #[test]
    fn ida_e_volta_com_tudo() {
        let original = Convite::novo("server.exemplo:8383")
            .com_impressao_digital(FP)
            .com_token("7K4MNPQRSTVWXYZ23456")
            .com_voice_room(2);

        let texto = original.to_string();
        assert_eq!(analisar(&texto).expect("analisar"), original);
    }

    #[test]
    fn o_segredo_cego_vai_ao_lado_do_convite_e_volta() {
        let original = Convite::novo("server.exemplo:8383")
            .com_impressao_digital(FP)
            .com_token("7K4MNPQRSTVWXYZ23456")
            .com_segredo_cego([7; 32]);
        let texto = original.to_string();
        let segredo = crate::cego::segredo_para_o_link(&[7; 32]);
        assert!(
            texto.contains(&format!("convite=7K4MNPQRSTVWXYZ23456&cego={segredo}")),
            "{texto}"
        );
        let lido = analisar(&texto).expect("analisar");
        assert_eq!(lido, original);
        assert_eq!(lido.segredo_cego, Some(SegredoCego([7; 32])));
    }

    #[test]
    fn o_segredo_cego_do_link_curto_vai_ao_lado_do_convite_e_volta() {
        let codigo = crate::codigo_do_servidor::CodigoDoServidor::da_impressao(&[3; 32]);
        let link = LinkCurto::novo(codigo)
            .com_token("7K4MNPQRSTVWXYZ23456")
            .com_segredo_cego([7; 32])
            .com_voice_room(2);
        let escrito = link.link_do_app().expect("escreve");
        assert!(
            escrito.ends_with("?convite=7K4MNPQRSTVWXYZ23456&cego=BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc&room=2"),
            "{escrito}"
        );
        let lido = convite_curto_do_texto(&escrito)
            .expect("é curto")
            .expect("abre");
        assert_eq!(lido, link);
        assert_eq!(
            format!("{lido:?}").matches("Bwc").count(),
            0,
            "o segredo não vai ao Debug"
        );
        // Torto: ignorado, como no convite, e o resto do link continua valendo.
        let torto = format!("seele://{codigo}?convite=7K4MNPQRSTVWXYZ23456&cego=curto");
        let lido = convite_curto_do_texto(&torto)
            .expect("é curto")
            .expect("abre");
        assert_eq!(lido.segredo_cego, None);
        assert_eq!(lido.token.as_deref(), Some("7K4MNPQRSTVWXYZ23456"));
        // E o convite por nome não leva segredo ao link curto do código.
        let nome = convite_por_nome_do_texto("seele://os-amigos?convite=7K4MNPQRSTVWXYZ23456")
            .expect("nome")
            .expect("abre");
        assert_eq!(nome.com_codigo(codigo).segredo_cego, None);
    }

    #[test]
    fn o_segredo_cego_nao_aparece_no_debug() {
        let convite = Convite::novo("a:1").com_segredo_cego([7; 32]);
        let segredo = crate::cego::segredo_para_o_link(&[7; 32]);
        assert!(!format!("{convite:?}").contains(&segredo));
    }

    #[test]
    fn um_cego_torto_e_ignorado_e_o_convite_entra() {
        let lido = analisar(&format!(
            "seele://a:1?fp={FP}&convite=7K4MNPQRSTVWXYZ23456&cego=curto"
        ))
        .expect("analisar");
        assert_eq!(lido.segredo_cego, None);
        assert_eq!(lido.token.as_deref(), Some("7K4MNPQRSTVWXYZ23456"));
    }

    #[test]
    fn o_segredo_cego_vai_no_fragmento_do_link_do_navegador() {
        let convite = Convite::novo("server.exemplo:8383")
            .com_impressao_digital(FP)
            .com_token("7K4MNPQRSTVWXYZ23456")
            .com_segredo_cego([9; 32]);
        let link = convite.link_do_navegador().expect("link");
        let (antes, fragmento) = link.split_once('#').expect("fragmento");
        assert!(!antes.contains("cego="));
        assert!(fragmento.contains("cego="));
        let lido = analisar(&link).expect("o desktop lê a forma do navegador");
        assert_eq!(lido.segredo_cego, Some(SegredoCego([9; 32])));
    }

    #[test]
    fn a_barra_antes_da_consulta_e_opcional() {
        // As duas formas vão ser coladas, porque as duas parecem certas.
        let com = analisar(&format!("seele://host:8383/?fp={FP}")).expect("com");
        let sem = analisar(&format!("seele://host:8383?fp={FP}")).expect("sem");
        assert_eq!(com, sem);
    }

    #[test]
    fn espaco_em_volta_nao_atrapalha() {
        // Colar de uma conversa traz espaço e quebra de linha junto.
        let convite = analisar("  seele://host:8383\n").expect("analisar");
        assert_eq!(convite.alvo, "host:8383");
    }

    #[test]
    fn outro_esquema_e_recusado() {
        assert_eq!(
            analisar("https://server.exemplo"),
            Err(ErroDeUri::EsquemaDesconhecido)
        );
        assert_eq!(
            analisar("server.exemplo"),
            Err(ErroDeUri::EsquemaDesconhecido)
        );
    }

    #[test]
    fn um_endereco_com_coisa_estranha_nao_passa() {
        // Este texto vira um `connect`. A porta de entrada é aqui.
        for hostil in [
            "seele://host:8383/../../etc/passwd",
            "seele://host 8383",
            "seele://host;rm -rf /",
            "seele://host\u{0}mais",
            "seele://host|nc atacante 1",
        ] {
            assert_eq!(
                analisar(hostil),
                Err(ErroDeUri::EnderecoInvalido),
                "passou: {hostil}"
            );
        }
    }

    #[test]
    fn uma_impressao_digital_que_nao_e_uma_nao_passa() {
        // Aceitar uma impressão digital truncada seria pior que não ter
        // nenhuma: o cliente compararia e passaria achando que verificou.
        for ruim in ["abc", "", &FP[..63], &format!("{FP}0"), &"z".repeat(64)] {
            assert_eq!(
                analisar(&format!("seele://host?fp={ruim}")),
                Err(ErroDeUri::ImpressaoDigitalInvalida),
                "passou: {ruim}"
            );
        }
    }

    #[test]
    fn a_impressao_digital_normaliza_para_minusculas() {
        // O servidor imprime em minúsculas; alguém vai digitar em maiúsculas, e
        // a comparação depois é byte a byte.
        let convite =
            analisar(&format!("seele://host?fp={}", FP.to_uppercase())).expect("analisar");
        assert_eq!(convite.impressao_digital.as_deref(), Some(FP));
    }

    #[test]
    fn um_token_com_caractere_estranho_nao_passa() {
        for ruim in ["", "tem espaço", "tem/barra", "tem;ponto"] {
            assert!(
                matches!(
                    analisar(&format!("seele://host?convite={ruim}")),
                    Err(ErroDeUri::TokenInvalido)
                ),
                "passou: {ruim}"
            );
        }
    }

    #[test]
    fn um_convite_com_varios_enderecos_vai_e_volta_na_ordem() {
        // A ordem **é** o conteúdo: o primeiro é o da rede de casa, e é ele que
        // faz quem está na sala ao lado entrar sem esperar o prazo de um
        // endereço público que não volta para dentro.
        let original = Convite::novo("192.168.0.30:8383")
            .com_alternativos(["[2001:db8::1]:8383", "203.0.113.7:9000"])
            .com_impressao_digital(FP);

        let texto = original.to_string();
        let lido = analisar(&texto).expect("analisar");
        assert_eq!(lido, original, "o convite não voltou igual: {texto}");
        assert_eq!(
            lido.candidatos().collect::<Vec<_>>(),
            vec![
                "192.168.0.30:8383",
                "[2001:db8::1]:8383",
                "203.0.113.7:9000"
            ],
            "a ordem dos endereços mudou ao atravessar o link: {texto}"
        );
        assert_eq!(lido.enderecos().expect("separar todos").len(), 3);
    }

    #[test]
    fn um_convite_de_um_endereco_so_continua_sendo_o_de_antes() {
        // Compatibilidade para trás, e ela é literal: um convite gerado por uma
        // versão anterior tem de virar exatamente o que virava, uma lista de
        // um, sem `alt` nenhum no texto.
        let antigo = "seele://server.exemplo:8383";
        let lido = analisar(antigo).expect("analisar");
        assert!(lido.alternativos.is_empty());
        assert_eq!(
            lido.candidatos().collect::<Vec<_>>(),
            vec!["server.exemplo:8383"]
        );
        assert_eq!(lido.to_string(), antigo, "o convite antigo mudou de forma");
    }

    #[test]
    fn um_cliente_que_nao_conhece_alt_le_o_primeiro_endereco() {
        // Compatibilidade para frente. Um cliente anterior a este campo cai na
        // regra do parâmetro desconhecido e usa `alvo` — que por isso é o
        // endereço da rede local, e não o do degrau mais alto: quem tem cliente
        // velho volta a ter o comportamento que sempre funcionou, em vez de um
        // endereço público que a casa dele não devolve para dentro.
        let texto = Convite::novo("192.168.0.30:8383")
            .com_alternativos(["203.0.113.7:9000"])
            .to_string();
        let (antes, _) = texto.split_once("alt=").expect("o link não tem `alt`");
        let como_o_velho_veria = antes.trim_end_matches(['?', '&']);
        let velho = analisar(como_o_velho_veria).expect("analisar sem o alt");
        assert_eq!(velho.alvo, "192.168.0.30:8383");
    }

    #[test]
    fn um_endereco_alternativo_torto_e_recusado_como_o_principal() {
        // Este texto termina num `connect` igual ao outro. Um alternativo que
        // passasse sem conferência seria uma segunda porta de entrada com
        // metade da validação da primeira.
        for ruim in ["host 8383", "host;rm -rf /", "host|nc atacante 1"] {
            assert_eq!(
                analisar(&format!("seele://192.168.0.30:8383?alt={ruim}")),
                Err(ErroDeUri::EnderecoInvalido),
                "passou como alternativo: {ruim}"
            );
        }
        // E um IPv6 cru continua dizendo o que fazer, também aqui.
        assert_eq!(
            analisar("seele://192.168.0.30:8383?alt=2001:db8::1"),
            Err(ErroDeUri::EnderecoIpv6SemColchetes)
        );
    }

    #[test]
    fn o_link_nao_cresce_sem_limite_nem_repete_endereco() {
        // Cada endereço custa uma tentativa com prazo a quem recebe. E um
        // excedente é **ignorado**, não recusado: recusar link novo é o que faz
        // cliente velho virar parede, e a mesma regra vale para nós.
        let muitos: Vec<String> = (1..=9).map(|n| format!("192.168.0.{n}:8383")).collect();
        let convite = Convite::novo("192.168.0.30:8383").com_alternativos(muitos.clone());
        assert_eq!(convite.candidatos().count(), LIMITE_DE_ALVOS);

        let texto = format!("seele://192.168.0.30:8383?alt={}", muitos.join(","));
        let lido = analisar(&texto).expect("o excedente derrubou o link inteiro");
        assert_eq!(lido.candidatos().count(), LIMITE_DE_ALVOS);

        // Repetir o principal em `alt` é desperdício de tentativa, não erro.
        let repetido = Convite::novo("192.168.0.30:8383")
            .com_alternativos(["192.168.0.30:8383", "192.168.0.30:8383"]);
        assert_eq!(repetido.candidatos().count(), 1);
    }

    #[test]
    fn o_convite_cabe_todos_os_alvos_que_a_escada_entrega() {
        // Duas truncagens na mesma direção — `LIMITE_DE_CANDIDATOS` no
        // `seele-server` e `LIMITE_DE_ALVOS` aqui — e nenhuma das duas sabe da
        // outra. Enquanto os números forem iguais nada se perde; este teste é o que
        // faz alguém que mexa num deles descobrir o outro.
        // `const` e não `assert!` solto: os dois lados são constantes, então a
        // conferência cabe na compilação, e o clippy tem razão em cobrá-la ali.
        // Um teste que só reprova ao rodar deixa a janela entre editar a
        // constante e rodar a suíte, e é justamente nessa janela que alguém
        // encolhe o limite e vai embora.
        const { assert!(LIMITE_DE_ALVOS >= 4) };
    }

    #[test]
    fn um_bilhete_de_encontro_vai_e_volta_com_as_duas_metades() {
        // Duas metades e não uma: o endereço do ponto de encontro viaja no link
        // justamente para que ele seja trocável, que é a condição sob a qual o
        // ADR 0022 aceitou o degrau 4.
        let bilhete = Bilhete::novo("encontro.exemplo:8384", "198.51.100.7:41234").expect("bom");
        let original = Convite::novo("192.168.0.30:8383")
            .com_alternativos(["198.51.100.7:8383"])
            .com_bilhete(bilhete.clone())
            .com_impressao_digital(FP);

        let texto = original.to_string();
        let lido = analisar(&texto).expect("o convite com bilhete não se lê de volta");
        assert_eq!(lido, original, "o bilhete não voltou igual: {texto}");
        assert_eq!(lido.bilhete, Some(bilhete));
    }

    #[test]
    fn o_ponto_de_encontro_sem_porta_nao_herda_a_porta_do_server() {
        // Os dois lados do bilhete são endereços e **não** são o mesmo serviço:
        // 8383 é onde um servidor atende, e um ponto de encontro atende noutra
        // porta. Herdar a do servidor mandaria o pedido para o lugar errado sem
        // ninguém ter escrito nada errado.
        let bilhete = Bilhete::novo("encontro.exemplo", "198.51.100.7:41234").expect("bom");
        let ponto = bilhete.ponto().expect("separar o ponto");
        assert_eq!(ponto.maquina, "encontro.exemplo");
        assert_eq!(ponto.porta, crate::encontro::PORTA_PADRAO);
        assert_ne!(
            ponto.porta, PORTA_PADRAO,
            "o ponto herdou a porta do servidor"
        );
    }

    #[test]
    fn o_ponto_de_encontro_solto_ganha_a_porta_dele_e_nao_a_do_servidor() {
        // O texto do ponto viaja sozinho, na lista de conhecidos e na consulta
        // ao quarto, e a regra da porta tem de ir com ele. Sem ela, quem o
        // recebia o passava cru a `lookup_host`, e nome sem porta é recusado:
        // a pergunta ao quarto nunca saiu.
        assert_eq!(
            separar_ponto("encontro.seele.app.br"),
            Ok(Alvo {
                maquina: "encontro.seele.app.br",
                porta: crate::encontro::PORTA_PADRAO,
            }),
            "um ponto sem porta não ficou na porta do ponto de encontro"
        );
        assert_eq!(
            separar_ponto("[2001:db8::1]"),
            Ok(Alvo {
                maquina: "2001:db8::1",
                porta: crate::encontro::PORTA_PADRAO,
            }),
            "um IPv6 entre colchetes, sem porta, não ficou na porta do ponto de encontro"
        );
        assert_eq!(
            separar_ponto("encontro.exemplo:9000").map(|alvo| alvo.porta),
            Ok(9000),
            "a porta escrita deixou de mandar"
        );
        assert_eq!(
            separar_ponto("2001:db8::1"),
            Err(ErroDeUri::EnderecoIpv6SemColchetes),
            "um IPv6 cru, sem colchetes, virou ponto: a última metade dele passaria por porta"
        );
        assert!(
            separar_ponto("tem espaço").is_err(),
            "um texto que não é endereço virou ponto"
        );

        // E é a mesma regra do bilhete, e não uma cópia dela.
        let bilhete = Bilhete::novo("rendzvous.seele.sh", "198.51.100.7:41234").expect("bom");
        assert_eq!(
            bilhete.ponto(),
            separar_ponto("rendzvous.seele.sh"),
            "o bilhete e o texto solto separam o mesmo ponto de maneiras diferentes"
        );
    }

    #[test]
    fn um_ponto_vazio_nao_e_um_ponto_de_encontro() {
        // O T5d da pendência 51, item 17. O texto vazio passava por
        // `validar_alvo` e virava `Alvo { maquina: "", porta: 8384 }`, que ia
        // ao DNS. Medido neste Mac em 08/10/2026, o `getaddrinfo` do Rust
        // recusa o nome vazio («nodename nor servname provided»), e a consulta
        // ao quarto dizia no log que o ponto «não resolveu»: um link sem ponto
        // aparecia como DNS com defeito. Recusado aqui, ele é dito como o que
        // é, um texto que não é endereço.
        assert_eq!(
            separar_ponto(""),
            Err(ErroDeUri::EnderecoInvalido),
            "um ponto vazio virou ponto de encontro: ele vai ao DNS, e o log culpa o DNS por um \
             link sem ponto"
        );
        // E o bilhete recusa junto, como `Bilhete::ler` já recusava. Sem isto,
        // `Bilhete::novo("", …)` dava `Ok`, e o doc de `Bilhete::ponto` («não
        // falha para um bilhete que veio de `Bilhete::novo`») passava a mentir.
        assert_eq!(
            Bilhete::novo("", "198.51.100.7:41234"),
            Err(ErroDeUri::EnderecoInvalido),
            "um bilhete de ponto vazio foi montado: `Bilhete::ponto` falha para um bilhete que \
             veio de `Bilhete::novo`, contra o doc dele"
        );
        assert_eq!(
            Bilhete::ler("/198.51.100.7:41234"),
            Err(ErroDeUri::BilheteInvalido),
            "o bilhete do link de ponto vazio deixou de ser recusado"
        );
    }

    #[test]
    fn o_ponto_do_bilhete_delega_a_regra_e_nao_guarda_uma_copia_dela() {
        // `ponto` é campo público: um bilhete montado sem passar por `novo` ou
        // `ler` pode trazer um texto que não é endereço. A cópia da regra que
        // `Bilhete::ponto` tinha (`separar_com` cru) devolvia `Ok` para ele, e só
        // a regra única, que valida antes de separar, devolve `Err`. É o que
        // distingue «delega» de «repete»: com um ponto bom as duas dão o mesmo.
        for torto in ["tem espaço", "com/barra", "acentuação.exemplo"] {
            let bilhete = Bilhete {
                ponto: torto.to_owned(),
                aviso: "198.51.100.7:41234".to_owned(),
            };
            assert!(
                separar_ponto(torto).is_err(),
                "{torto:?} virou ponto no texto solto: este teste não mede nada"
            );
            assert_eq!(
                bilhete.ponto(),
                separar_ponto(torto),
                "`Bilhete::ponto` deixou de delegar a `separar_ponto` e voltou a ter a própria \
                 cópia da regra: {torto:?} passa por ponto num caminho e não no outro"
            );
        }
    }

    #[test]
    fn o_aviso_do_bilhete_e_um_endereco_e_nao_um_nome() {
        // O `LEVE` do ponto de encontro carrega um `SocketAddr`, e ele vem
        // daqui. Um nome deste lado seria um nome que alguém teria de resolver
        // no meio do caminho — e o ponto de encontro não resolve nada.
        let bilhete = Bilhete::novo("encontro.exemplo:8384", "[2001:db8::1]:41234").expect("bom");
        assert_eq!(
            bilhete.aviso().expect("ler o aviso"),
            "[2001:db8::1]:41234".parse().expect("endereço de teste")
        );

        let com_nome = Bilhete::novo("encontro.exemplo:8384", "casa.exemplo:41234").expect("bom");
        assert_eq!(com_nome.aviso(), Err(ErroDeUri::BilheteInvalido));
    }

    #[test]
    fn um_bilhete_pela_metade_ou_torto_e_recusado() {
        // As duas metades acabam num `send_to`. Um bilhete sem a barra, ou com
        // um endereço que não é um, é recusado aqui e não lá adiante.
        for ruim in [
            "sobarra",
            "/198.51.100.7:41234",
            "encontro.exemplo:8384/",
            "encontro.exemplo:8384/tem espaço:1",
            "encontro.exemplo:8384/198.51.100.7|nc atacante 1",
        ] {
            assert!(
                analisar(&format!("seele://192.168.0.30:8383?enc={ruim}")).is_err(),
                "passou como bilhete: {ruim}"
            );
        }
        // E um IPv6 cru continua dizendo o que fazer, também aqui.
        assert_eq!(
            analisar("seele://192.168.0.30:8383?enc=encontro.exemplo:8384/2001:db8::1"),
            Err(ErroDeUri::EnderecoIpv6SemColchetes)
        );
    }

    #[test]
    fn um_cliente_que_nao_conhece_enc_perde_o_degrau_4_e_nada_mais() {
        // Compatibilidade para frente, exercitada como a do `alt` foi: um
        // cliente anterior a este campo cai na regra do parâmetro desconhecido.
        // O que ele perde é o furo de NAT; o que ele mantém é a lista inteira de
        // endereços e a impressão digital, que é exatamente o que ele tinha.
        let texto = Convite::novo("192.168.0.30:8383")
            .com_alternativos(["198.51.100.7:41234"])
            .com_bilhete(Bilhete::novo("encontro.exemplo:8384", "198.51.100.7:41234").expect("bom"))
            .com_impressao_digital(FP)
            .to_string();

        // O que o velho enxerga: o mesmo texto, com `enc` caindo na cláusula
        // `_ => {}` do `analisar` dele.
        let como_o_velho_veria = texto.replace("enc=", "seiladoque=");
        let velho = analisar(&como_o_velho_veria).expect("o link novo derrubou o cliente velho");
        assert_eq!(velho.alvo, "192.168.0.30:8383");
        assert_eq!(velho.candidatos().count(), 2, "o velho perdeu endereços");
        assert_eq!(velho.impressao_digital.as_deref(), Some(FP));
        assert_eq!(velho.bilhete, None);
    }

    #[test]
    fn parametro_desconhecido_e_ignorado_em_vez_de_recusado() {
        // É o que permite acrescentar um campo depois sem que cliente velho
        // recuse link novo.
        let convite = analisar("seele://host:8383?futuro=1&room=3").expect("analisar");
        assert_eq!(convite.voice_room, Some(3));
    }

    #[test]
    fn a_senha_nunca_viaja_no_link() {
        // Decisão registrada, e um teste porque decisões sem teste voltam.
        // Uma senha vale para sempre; um convite gasto não vale nada.
        let texto = Convite::novo("host:8383")
            .com_impressao_digital(FP)
            .com_token("7K4MNPQRSTVWXYZ23456")
            .to_string();
        assert!(!texto.contains("senha"));
        assert!(!texto.contains("password"));
    }

    #[test]
    fn um_endereco_ipv6_atravessa_inteiro() {
        let convite = analisar("seele://[2001:db8::1]:8383").expect("analisar");
        assert_eq!(convite.alvo, "[2001:db8::1]:8383");
    }

    #[test]
    fn uma_porta_que_nao_e_numero_e_recusada_aqui_e_nao_la_adiante() {
        assert_eq!(
            analisar("seele://host:porta"),
            Err(ErroDeUri::EnderecoInvalido)
        );
    }

    #[test]
    fn todo_socketaddr_atravessa_o_convite_e_volta_igual() {
        // O lado de **quem gera**, que é o que faltava: os testes acima todos
        // olhavam para quem lê. Um convite recusado com uma frase bonita não
        // vale nada se fomos nós que o escrevemos torto.
        //
        // Quem monta um convite tem um `SocketAddr` na mão, e a única forma
        // segura de escrevê-lo é o `Display` dele — que põe os colchetes. Este
        // teste é o contrato entre as duas pontas.
        for texto in [
            "192.0.2.10:8383",
            "127.0.0.1:1",
            "[2001:db8::1]:8383",
            "[::1]:8383",
            // Forma longa: o `Display` encolhe, e a comparação é por endereço.
            "[2001:db8:0:0:0:0:0:1]:65535",
        ] {
            let endereco: std::net::SocketAddr = texto
                .parse()
                .unwrap_or_else(|_| panic!("teste torto: {texto}"));
            let convite = Convite::novo(endereco.to_string()).to_string();
            let lido = analisar(&convite).unwrap_or_else(|erro| {
                panic!("geramos um convite que não se lê: {convite} ({erro:?})")
            });
            let alvo = lido.endereco().expect("o alvo gerado não se separa");
            assert_eq!(alvo.porta, endereco.port(), "a porta mudou em {convite}");
            assert_eq!(
                alvo.maquina.parse::<std::net::IpAddr>().ok(),
                Some(endereco.ip()),
                "o endereço mudou em {convite}"
            );
        }
    }

    #[test]
    fn a_interpolacao_a_mao_e_justamente_a_que_nao_passa() {
        // É o que dá dente ao teste acima: `format!("{ip}:{porta}")` parece
        // certo, compila, e escreve um endereço que o analisador recusa. Foi
        // encontrado gerando convite no `seeled`, não lendo.
        let ip: std::net::IpAddr = "2001:db8::1".parse().expect("endereço de teste");
        let a_mao = format!("{ip}:{}", PORTA_PADRAO);
        assert_eq!(
            analisar(&format!("{ESQUEMA}{a_mao}")),
            Err(ErroDeUri::EnderecoIpv6SemColchetes),
            "a forma torta passou: {a_mao}"
        );

        let certo = std::net::SocketAddr::new(ip, PORTA_PADRAO).to_string();
        assert!(analisar(&format!("{ESQUEMA}{certo}")).is_ok(), "{certo}");
    }

    #[test]
    fn um_ipv6_se_separa_sem_os_colchetes_e_com_a_porta_escrita() {
        // Os colchetes são sintaxe de URI, não parte do endereço: nenhum
        // resolvedor aceita `[2001:db8::1]` e todo `IpAddr` aceita
        // `2001:db8::1`. Quem separava com `rsplit_once(':')` entregava o
        // primeiro.
        let alvo = separar("[2001:db8::1]:8383").expect("separar");
        assert_eq!(alvo.maquina, "2001:db8::1");
        assert_eq!(alvo.porta, 8383);
        assert!(
            alvo.maquina.parse::<std::net::IpAddr>().is_ok(),
            "a máquina não é um endereço: {}",
            alvo.maquina
        );
    }

    #[test]
    fn um_ipv6_sem_porta_fica_com_a_porta_padrao() {
        let alvo = separar("[2001:db8::1]").expect("separar");
        assert_eq!(alvo.maquina, "2001:db8::1");
        assert_eq!(alvo.porta, PORTA_PADRAO);
    }

    #[test]
    fn um_ipv6_sem_colchetes_diz_que_faltam_os_colchetes() {
        // O caso real: a pessoa roda `ip addr`, copia o endereço e cola cru.
        // `rsplit_once(':')` lia `2001:db8::1` como a máquina `2001:db8:` na
        // porta `1` — um endereço que não existe, e um erro que só aparecia lá
        // adiante, num `connect` que ninguém liga a este texto.
        for cru in ["2001:db8::1", "::1", "fe80::1%eth0"] {
            assert_eq!(
                separar(cru),
                Err(ErroDeUri::EnderecoIpv6SemColchetes),
                "passou cru: {cru}"
            );
        }
    }

    #[test]
    fn um_nome_e_um_ipv4_continuam_se_separando_como_antes() {
        assert_eq!(
            separar("server.exemplo:8383"),
            Ok(Alvo {
                maquina: "server.exemplo",
                porta: 8383
            })
        );
        assert_eq!(
            separar("192.0.2.10"),
            Ok(Alvo {
                maquina: "192.0.2.10",
                porta: PORTA_PADRAO
            })
        );
    }

    #[test]
    fn um_alvo_que_analisar_aceitou_sempre_se_separa() {
        // A invariante que faz `Convite::endereco` não precisar ser tratada
        // como falha provável: a validação e a separação são a mesma regra.
        for bom in [
            "seele://host",
            "seele://host:8383",
            "seele://[2001:db8::1]",
            "seele://[2001:db8::1]:8383",
            "seele://192.0.2.10:1",
        ] {
            let convite = analisar(bom).unwrap_or_else(|erro| panic!("{bom}: {erro:?}"));
            assert!(convite.endereco().is_ok(), "analisou e não separa: {bom}");
        }
    }

    #[test]
    fn um_ipv6_cru_no_link_e_recusado_com_o_motivo() {
        // O link inteiro, não só a separação: é `analisar` que a casca chama, e
        // é ele que tem de dizer o que fazer. `EnderecoInvalido` mandaria a
        // pessoa procurar um caractere errado que não existe.
        assert_eq!(
            analisar("seele://2001:db8::1"),
            Err(ErroDeUri::EnderecoIpv6SemColchetes)
        );
    }

    #[test]
    fn um_colchete_sem_fecho_nao_passa() {
        for torto in ["[2001:db8::1", "[]:8383", "[2001:db8::1]8383"] {
            assert_eq!(
                separar(torto),
                Err(ErroDeUri::EnderecoInvalido),
                "passou: {torto}"
            );
        }
    }

    #[test]
    fn um_bilhete_com_a_porta_escrita_serve_ao_cliente_que_nao_sabe_a_porta_padrao() {
        use std::net::ToSocketAddrs;

        let bilhete = Bilhete::novo("198.51.100.1", "198.51.100.7:41234")
            .expect("bom")
            .com_porta_escrita()
            .expect("um bilhete válido sempre ganha a porta");
        assert_eq!(bilhete.ponto, "198.51.100.1:8384");

        // `analisar` e `Bilhete::ler` são os da v0.15.0 (e2fac4d): é o link novo
        // lido pelo cliente velho.
        let link = Convite::novo("192.168.0.30:8383")
            .com_bilhete(bilhete.clone())
            .com_impressao_digital(FP)
            .to_string();
        let lido = analisar(&link)
            .expect("o link com a porta escrita derrubou a leitura")
            .bilhete
            .expect("o bilhete sumiu do link");
        assert_eq!(lido, bilhete, "o bilhete não voltou igual: {link}");

        // O que a v0.15.0 faz com esse texto: `lookup_host(ponto)` cru, que é
        // `ToSocketAddrs` de `str`. Com a porta, resolve.
        assert!(
            lido.ponto.as_str().to_socket_addrs().is_ok(),
            "o ponto com a porta escrita não resolve como texto cru, e o cliente 0.15.0 continua \
             sem perguntar ao quarto"
        );
        // E o link de antes, sem porta: a pergunta nem saía.
        assert!("198.51.100.1".to_socket_addrs().is_err());

        // Escrever de novo não muda nada, e a porta de quem escreveu fica.
        assert_eq!(
            Bilhete::novo("encontro.exemplo:9000", "198.51.100.7:41234")
                .expect("bom")
                .com_porta_escrita()
                .map(|bilhete| bilhete.ponto),
            Ok("encontro.exemplo:9000".to_owned())
        );
        assert_eq!(
            Bilhete::novo("[2001:db8::1]", "198.51.100.7:41234")
                .expect("bom")
                .com_porta_escrita()
                .map(|bilhete| bilhete.ponto),
            Ok("[2001:db8::1]:8384".to_owned())
        );
    }
}

/// Por que um nome público não pôde virar link.
///
/// Uma variante por recusa, com o motivo dentro, pela mesma regra que
/// `specs/02-protocolo.md` dá ao resto deste protocolo: nenhuma frase livre
/// atravessa para a interface — quem escreve a frase é a casca, e ela precisa
/// saber **qual** recusa foi para escrever a frase certa.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum NomeRecusado {
    /// Só espaço, ou nada.
    ///
    /// Separado de «não preencheu»: o campo vazio é a ausência de escolha e não
    /// é erro nenhum — é o link numérico de sempre. Um campo com três espaços é
    /// alguém que achou que preencheu.
    Vazio,
    /// Tem espaço no meio.
    ///
    /// Um nome com espaço não sobrevive a ser colado: quem recebe o link o vê
    /// partido em dois no meio da mensagem, e a metade da frente não leva a
    /// lugar nenhum.
    ComEspaco,
    /// Veio com esquema — `http://`, `https://`, `seele://`.
    ///
    /// É o erro mais comum de todos, porque a pessoa copia da barra do
    /// navegador. Recusado com nome próprio para a frase poder dizer o conserto
    /// em vez de dizer «inválido»: tire o `http://` da frente.
    ComEsquema,
    /// Tem barra.
    ///
    /// `casa.exemplo/sala` não é um endereço de servidor, é um caminho dentro
    /// de um. O `seele://` não tem caminho — o que vem depois da barra é
    /// consulta —, então uma barra aqui vira um link que analisa e aponta para
    /// outro lugar.
    ComBarra,
    /// Tem caractere que nome de máquina não tem.
    ///
    /// O resto: `?`, `#`, `@`, aspas, acentos. A lista do que **pode** é a de
    /// nome de máquina — letra, dígito, hífen e ponto —, mais os dois-pontos da
    /// porta, e é ela que decide.
    ComCaractereQueNaoServe,
}

impl fmt::Display for NomeRecusado {
    fn fmt(&self, formatador: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatador, "{self:?}")
    }
}

impl std::error::Error for NomeRecusado {}

/// Confere um nome público antes de ele virar link, e devolve-o aparado.
///
/// # Por que conferir aqui, e não deixar o link nascer torto
///
/// Porque um link torto **não falha na hora**: ele falha do outro lado, dias
/// depois, como «não conecta» na tela de outra pessoa. Quem hospedou já foi
/// dormir. É o defeito que este repositório chama de «o produto sabe e não
/// conta», e o momento de contar é enquanto quem digitou ainda está olhando.
///
/// # O que ele **não** confere, e é honesto dizer
///
/// Que o nome exista no DNS, e que ele aponte para esta máquina. Isso não se
/// sabe daqui — a resolução acontece na máquina de quem recebe o link, na rede
/// dela, e um nome que resolve aqui pode não resolver lá. Por isso a tela diz,
/// em vez de prometer: ver `docs/alcance-pela-internet.md`.
///
/// # Errors
///
/// [`NomeRecusado`], uma variante por motivo, para a casca escrever a frase.
pub fn conferir_nome_publico(nome: &str) -> Result<String, NomeRecusado> {
    let nome = nome.trim();
    if nome.is_empty() {
        return Err(NomeRecusado::Vazio);
    }
    // O esquema primeiro, e antes da barra: `http://casa.exemplo` tem as duas
    // coisas, e quem colou da barra do navegador precisa ler «tire o http://»
    // e não «tire a barra», que não diria o que fazer.
    let minusculo = nome.to_ascii_lowercase();
    if minusculo.contains("://") {
        return Err(NomeRecusado::ComEsquema);
    }
    if nome.contains('/') {
        return Err(NomeRecusado::ComBarra);
    }
    if nome.contains(char::is_whitespace) {
        return Err(NomeRecusado::ComEspaco);
    }
    if !nome
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.' || c == ':')
    {
        return Err(NomeRecusado::ComCaractereQueNaoServe);
    }
    Ok(nome.to_owned())
}

#[cfg(test)]
mod o_nome_publico {
    use super::{conferir_nome_publico, NomeRecusado};

    #[test]
    fn um_nome_de_maquina_passa_e_volta_aparado() {
        assert_eq!(
            conferir_nome_publico("  casa.exemplo.br  "),
            Ok("casa.exemplo.br".to_owned()),
            "o espaço em volta é de quem colou, e não do nome"
        );
        assert_eq!(
            conferir_nome_publico("casa.exemplo.br:8383"),
            Ok("casa.exemplo.br:8383".to_owned()),
            "a porta faz parte do alvo e não pode ser recusada com ele"
        );
    }

    #[test]
    fn cada_recusa_diz_qual_foi() {
        // Uma por uma, porque a frase que a tela escreve depende de **qual**
        // delas: «inválido» não diz o que fazer, e é o que havia antes de
        // existirem variantes.
        assert_eq!(conferir_nome_publico("   "), Err(NomeRecusado::Vazio));
        assert_eq!(
            conferir_nome_publico("http://casa.exemplo"),
            Err(NomeRecusado::ComEsquema),
            "o erro mais comum de todos — copiar da barra do navegador — tem \
             de ter nome próprio, ou a frase não diz «tire o http://»"
        );
        assert_eq!(
            conferir_nome_publico("seele://casa.exemplo"),
            Err(NomeRecusado::ComEsquema)
        );
        assert_eq!(
            conferir_nome_publico("casa.exemplo/sala"),
            Err(NomeRecusado::ComBarra)
        );
        assert_eq!(
            conferir_nome_publico("minha casa"),
            Err(NomeRecusado::ComEspaco)
        );
        assert_eq!(
            conferir_nome_publico("casa.exemplo?x=1"),
            Err(NomeRecusado::ComCaractereQueNaoServe)
        );
        assert_eq!(
            conferir_nome_publico("minha-casa.exemplo#topo"),
            Err(NomeRecusado::ComCaractereQueNaoServe)
        );
    }

    #[test]
    fn o_esquema_e_recusado_antes_da_barra() {
        // `http://casa.exemplo` tem esquema **e** barra. A ordem da conferência
        // é o que decide qual frase a pessoa lê, e ler «tire a barra» diante de
        // um `http://` manda apagar o caractere errado.
        assert_eq!(
            conferir_nome_publico("HTTP://casa.exemplo"),
            Err(NomeRecusado::ComEsquema),
            "e sem depender da caixa: quem cola da barra cola como estava lá"
        );
    }

    #[test]
    fn o_que_passa_daqui_analisa_como_link() {
        // A conferência só vale se o que ela aprova vira um link que o próprio
        // analisador deste arquivo lê de volta. Sem esta linha, ela poderia
        // aprovar um nome que produz uma URI que ninguém consegue abrir — que é
        // a definição de link quebrado, só que com um guarda verde ao lado.
        let nome = conferir_nome_publico("casa.exemplo.br").expect("nome bom");
        let texto = super::Convite::novo(nome.clone()).to_string();
        let de_volta = super::analisar(&texto).expect("o link montado tem de analisar");
        assert_eq!(de_volta.alvo, nome);
    }
}

#[cfg(test)]
mod a_versao_no_link {
    use super::{analisar, Convite};

    #[test]
    fn ela_atravessa_inteira_e_volta() {
        let texto = Convite::novo("casa.exemplo:8383")
            .com_impressao_digital("a".repeat(64))
            .com_versao("0.11.0")
            .to_string();
        assert!(texto.ends_with("&v=0.11.0"), "{texto}");
        assert_eq!(
            analisar(&texto).expect("o link montado analisa").versao,
            Some("0.11.0".to_owned())
        );
    }

    #[test]
    fn um_link_sem_versao_continua_sendo_um_link() {
        // A compatibilidade nos dois sentidos, que é a regra desta página: um
        // convite de antes deste campo vira `None`, e um cliente de antes lê
        // `v` como parâmetro desconhecido e o ignora.
        let velho = "seele://casa.exemplo:8383/?fp=".to_owned() + &"a".repeat(64);
        assert_eq!(analisar(&velho).expect("analisa").versao, None);
    }

    #[test]
    fn uma_versao_que_nao_serve_e_ignorada_sem_derrubar_o_link() {
        // **Ignorada e não recusada.** Este valor vira nome de pasta no
        // depósito de versões, então `..` e barra não podem passar — e recusar
        // o link inteiro por causa dele trancaria a pessoa fora de um servidor
        // que ela alcança perfeitamente.
        for veneno in ["../../etc", "a/b", "com espaço", "", &"x".repeat(65)] {
            let texto = format!(
                "seele://casa.exemplo:8383/?fp={}&v={veneno}",
                "a".repeat(64)
            );
            let lido = analisar(&texto).expect("o link continua valendo");
            assert_eq!(
                lido.versao, None,
                "«{veneno}» passou como versão e vira nome de pasta"
            );
            assert_eq!(lido.alvo, "casa.exemplo:8383", "o alvo se perdeu junto");
        }
    }
}

#[cfg(test)]
mod a_forma_do_navegador {
    //! O link `https://<origem>/<caminho>#<corpo do seele://>` do web app
    //! (ADR 0057, emenda ao 0006), na forma da 0.17: o corpo do `seele://`,
    //! com o bilhete do encontro, e sem os hashes dos certificados curtos.
    use super::*;

    const ORIGEM: &str = "origem.invalid";

    fn fp() -> String {
        "3cbcfb02".repeat(8)
    }

    fn wh() -> String {
        "ab".repeat(32)
    }

    fn link(fragmento: &str) -> String {
        format!("https://{ORIGEM}/e#{fragmento}")
    }

    #[test]
    fn na_forma_https_o_fp_e_obrigatorio() {
        let lido = analisar_no_navegador(&link(&format!("198.51.100.7:8383/?fp={}", fp())), ORIGEM)
            .unwrap();
        assert_eq!(lido.convite.alvo, "198.51.100.7:8383");
        assert_eq!(lido.convite.impressao_digital, Some(fp()));
        assert_eq!(
            analisar_no_navegador(&link("198.51.100.7:8383/"), ORIGEM),
            Err(ErroDoNavegador::SemImpressaoDigital)
        );
    }

    #[test]
    fn um_link_da_linha_um_e_dito_e_nao_discado() {
        // O `wh=` só a linha 1 escreve: é um link de Servidor 1 (a 0.16).
        assert_eq!(
            analisar_no_navegador(
                &link(&format!("198.51.100.7:8383/?fp={}&wh={}&ate=1", fp(), wh())),
                ORIGEM
            ),
            Err(ErroDoNavegador::OutraLinha { versao: None })
        );
        // O `v=` de outra linha, com ou sem `wh=`, antes ou depois.
        for (versao, com_hashes) in [
            ("1.0", true),
            ("1.0", false),
            ("0.15.1", false),
            ("3.0", false),
        ] {
            let hashes = if com_hashes {
                format!("&wh={}", wh())
            } else {
                String::new()
            };
            assert_eq!(
                analisar_no_navegador(
                    &link(&format!(
                        "198.51.100.7:8383/?fp={}&v={versao}{hashes}",
                        fp()
                    )),
                    ORIGEM
                ),
                Err(ErroDoNavegador::OutraLinha {
                    versao: Some(versao.to_owned())
                }),
                "{versao}"
            );
        }
        // Mesmo sem `fp=`, a linha é a primeira coisa dita.
        assert_eq!(
            analisar_no_navegador(&link("198.51.100.7:8383/?v=1.0"), ORIGEM),
            Err(ErroDoNavegador::OutraLinha {
                versao: Some("1.0".to_owned())
            })
        );
        // E o `v=` desta linha passa.
        let desta = crate::version::VERSAO_DO_SERVIDOR;
        assert!(analisar_no_navegador(
            &link(&format!("198.51.100.7:8383/?fp={}&v={desta}", fp())),
            ORIGEM
        )
        .is_ok());
    }

    #[test]
    fn a_linha_e_o_numero_antes_do_primeiro_ponto() {
        let desta = crate::version::VERSAO_DO_SERVIDOR;
        let maior = desta.split('.').next().unwrap();
        assert!(versao_e_desta_linha(desta));
        assert!(versao_e_desta_linha(&format!("{maior}.9")));
        assert!(!versao_e_desta_linha("1.0"));
        assert!(!versao_e_desta_linha("0.15.1"));
    }

    #[test]
    fn o_convite_em_query_string_e_recusado() {
        let texto = format!(
            "https://{ORIGEM}/e?convite=7K4M#198.51.100.7:8383/?fp={}",
            fp()
        );
        assert_eq!(
            analisar_no_navegador(&texto, ORIGEM),
            Err(ErroDoNavegador::ConsultaForaDoFragmento)
        );
    }

    #[test]
    fn so_a_origem_configurada_e_do_navegador() {
        let texto = format!("https://outra.invalid/e#198.51.100.7:8383/?fp={}", fp());
        assert_eq!(
            analisar_no_navegador(&texto, ORIGEM),
            Err(ErroDoNavegador::OutraOrigem)
        );
        assert_eq!(
            analisar_no_navegador(&link(&format!("198.51.100.7:8383/?fp={}", fp())), ""),
            Err(ErroDoNavegador::OutraOrigem),
            "sem origem configurada, nenhum link é do navegador"
        );
        assert_eq!(
            analisar_no_navegador(&format!("https://{ORIGEM}/e"), ORIGEM),
            Err(ErroDoNavegador::SemFragmento)
        );
        let parecida = format!(
            "https://{ORIGEM}.outra.exemplo/e#198.51.100.7:8383/?fp={}",
            fp()
        );
        assert_eq!(
            analisar_no_navegador(&parecida, ORIGEM),
            Err(ErroDoNavegador::OutraOrigem),
            "uma origem que só começa com o nome da configurada não é ela"
        );
    }

    #[test]
    fn o_bilhete_do_encontro_serve_ao_navegador() {
        // Na 0.17 o ponto do `enc=` é o STUN e o sinal da página (D7, D8).
        let texto = link(&format!(
            "198.51.100.7:8383/?enc=encontro.exemplo:8384/198.51.100.7:41234&fp={}",
            fp()
        ));
        let bilhete = analisar_no_navegador(&texto, ORIGEM)
            .unwrap()
            .convite
            .bilhete
            .expect("o bilhete fica");
        assert_eq!(bilhete.ponto, "encontro.exemplo:8384");
        assert_eq!(bilhete.aviso, "198.51.100.7:41234");
    }

    #[test]
    fn o_link_do_navegador_vai_e_volta_com_o_bilhete() {
        let convite = Convite::novo("198.51.100.7:8383")
            .com_impressao_digital(fp())
            .com_token("7K4MNPQRSTVWXYZ23456")
            .com_versao(crate::version::VERSAO_DO_SERVIDOR)
            .com_bilhete(Bilhete::novo("encontro.exemplo:8384", "198.51.100.7:41234").unwrap());
        let texto = convite.no_navegador(ORIGEM, "/e").unwrap();
        assert!(
            texto.starts_with("https://origem.invalid/e#198.51.100.7:8383"),
            "{texto}"
        );
        assert!(
            !texto.contains("wh="),
            "a linha 2 não escreve hashes: {texto}"
        );
        let lido = analisar_no_navegador(&texto, ORIGEM).unwrap();
        assert_eq!(lido.convite, convite);
    }

    /// **O link que o produto escreve leva o corpo só no fragmento** (D-web-4).
    ///
    /// Antes do `#` vem `https://<origem>/` e nada mais: nem caminho, nem
    /// consulta. O navegador manda ao host estático só essa parte, e por isso
    /// o endereço do servidor, a impressão, o token do convite e o bilhete não
    /// podem estar nela — iriam para o registro de acesso de quem hospeda a
    /// página. E o link volta inteiro pela leitura da página.
    #[test]
    fn o_link_do_produto_leva_o_corpo_so_no_fragmento() {
        let token = "7K4MNPQRSTVWXYZ23456";
        let convite = Convite::novo("198.51.100.7:8383")
            .com_impressao_digital(fp())
            .com_token(token)
            .com_versao(crate::version::VERSAO_DO_SERVIDOR)
            .com_bilhete(Bilhete::novo("encontro.exemplo:8384", "198.51.100.7:41234").unwrap());
        let texto = convite.link_do_navegador().unwrap();
        let (antes, fragmento) = texto.split_once('#').expect("o link tem fragmento");
        assert_eq!(
            antes,
            format!("https://{ORIGEM_DO_NAVEGADOR}/"),
            "antes do `#` vai algo além da origem e da raiz: {texto}"
        );
        for parte in ["198.51.100.7", &fp(), token, "encontro.exemplo"] {
            assert!(
                !antes.contains(parte) && fragmento.contains(parte),
                "`{parte}` não está só no fragmento: {texto}"
            );
        }
        let lido = analisar_no_navegador(&texto, ORIGEM_DO_NAVEGADOR).unwrap();
        assert_eq!(lido.convite, convite);
    }

    #[test]
    fn convites_externos_recusam_dominios_aposentados() {
        let convite = Convite::novo("198.51.100.7:8383").com_impressao_digital(fp());
        let novo = convite.link_do_navegador().unwrap();
        assert_eq!(analisar(&novo).unwrap(), convite);
        for host in [
            "web.seele.app.br",
            "WEB.Seele.App.BR.",
            "web.seele.app.br:443",
        ] {
            let antigo = novo.replacen(ORIGEM_DO_NAVEGADOR, host, 1);
            assert_eq!(analisar(&antigo), Err(ErroDeUri::DominioDescontinuado));
            assert_eq!(
                analisar_no_navegador(&antigo, host),
                Err(ErroDoNavegador::DominioDescontinuado)
            );
            assert_eq!(
                convite.no_navegador(host, "/"),
                Err(ErroDoNavegador::DominioDescontinuado)
            );
        }
        for host in [
            "web.seele.app.br.exemplo",
            "seele.sh.exemplo",
            "xseele.sh",
            "get.seele.sh",
        ] {
            let falso = novo.replacen(ORIGEM_DO_NAVEGADOR, host, 1);
            assert_eq!(
                analisar_no_navegador(&falso, origem_do_link(&falso)),
                Err(ErroDoNavegador::OutraOrigem)
            );
        }
    }

    #[test]
    fn somente_bilhetes_guardados_migram_o_ponto_aposentado() {
        for (ponto, esperado) in [
            ("encontro.seele.app.br", "rendzvous.seele.sh"),
            ("ENCONTRO.Seele.App.BR.", "rendzvous.seele.sh"),
            ("encontro.seele.app.br:9456", "rendzvous.seele.sh:9456"),
        ] {
            let texto = format!("{ponto}/198.51.100.7:41234");
            assert_eq!(
                Bilhete::novo(ponto, "198.51.100.7:41234"),
                Err(ErroDeUri::DominioDescontinuado)
            );
            assert_eq!(Bilhete::ler(&texto), Err(ErroDeUri::DominioDescontinuado));
            assert_eq!(
                analisar(&format!("seele://host?enc={texto}")),
                Err(ErroDeUri::DominioDescontinuado)
            );
            let guardado = Bilhete::ler_guardado(&texto).unwrap();
            assert_eq!(guardado.ponto, esperado);
            assert_eq!(guardado.aviso, "198.51.100.7:41234");
        }
        for ponto in [
            "encontro.seele.app.br.exemplo",
            "xencontro.seele.app.br",
            "rendzvous.seele.sh",
            "ponto.exemplo:9456",
        ] {
            let texto = format!("{ponto}/198.51.100.7:41234");
            assert_eq!(
                Bilhete::ler(&texto).unwrap(),
                Bilhete::ler_guardado(&texto).unwrap()
            );
            assert_eq!(Bilhete::ler_guardado(&texto).unwrap().ponto, ponto);
        }
        for invalido in ["sem-barra", "/198.51.100.7:41234", "encontro.seele.app.br/"] {
            assert!(Bilhete::ler_guardado(invalido).is_err());
        }
        let mut forjado = Convite::novo("host").com_impressao_digital(fp());
        forjado.bilhete = Some(Bilhete {
            ponto: "encontro.seele.app.br".into(),
            aviso: "198.51.100.7:41234".into(),
        });
        assert_eq!(
            forjado.link_do_navegador(),
            Err(ErroDoNavegador::Convite(ErroDeUri::DominioDescontinuado))
        );
    }

    #[test]
    fn um_link_do_navegador_sem_fp_nao_e_montado() {
        assert_eq!(
            Convite::novo("198.51.100.7:8383").no_navegador(ORIGEM, "/e"),
            Err(ErroDoNavegador::SemImpressaoDigital)
        );
    }

    /// **O desktop também abre o link do navegador**, com o `fp`. Pela origem
    /// configurada; com ela vazia, um link `https` continua não sendo um
    /// convite.
    #[test]
    fn o_desktop_le_o_link_do_navegador() {
        let texto = link(&format!("198.51.100.7:8383/?fp={}", fp()));
        let lido = analisar_com_origem(&texto, ORIGEM).unwrap();
        assert_eq!(lido.alvo, "198.51.100.7:8383");
        assert_eq!(lido.impressao_digital, Some(fp()));
        assert_eq!(
            analisar_com_origem(&link("198.51.100.7:8383/"), ORIGEM),
            Err(ErroDeUri::ImpressaoDigitalInvalida),
            "na forma https o fp é obrigatório também para o desktop"
        );
        assert_eq!(analisar(&texto), Err(ErroDeUri::EsquemaDesconhecido));
    }
}

#[cfg(test)]
mod o_link_da_sala {
    //! `seele://@CÓDIGO`: o link de quem liga pelo código (spec de 23/09,
    //! «Como um texto colado é classificado»).
    use super::*;
    use crate::codigo::{Codigo, CodigoInvalido};

    #[test]
    fn o_link_da_sala_vai_e_volta() {
        let codigo = Codigo::da_chave(&[0; 32]);
        let texto = link_da_sala(&codigo);
        assert_eq!(texto, "seele://@CSM7-NBFR-CAYQ-EV4Y");
        assert_eq!(codigo_do_link(&texto), Some(Ok(codigo)));
        assert_eq!(
            codigo_do_link("seele://@csm7nbfrcayqev4y/"),
            Some(Ok(codigo))
        );
    }

    #[test]
    fn um_codigo_digitado_errado_e_dito_e_um_endereco_nao_e_codigo() {
        assert_eq!(
            codigo_do_link("seele://@CSM7-NBFR-CAYQ-EV4Z"),
            Some(Err(CodigoInvalido::Verificador))
        );
        assert_eq!(codigo_do_link("seele://casa.exemplo:8383/"), None);
        assert_eq!(codigo_do_link("CSM7-NBFR-CAYQ-EV4Y"), None);
    }

    #[test]
    fn o_link_da_sala_nao_e_um_convite() {
        assert!(analisar("seele://@CSM7-NBFR-CAYQ-EV4Y").is_err());
    }
}

#[cfg(test)]
mod a_versao_do_servidor_no_link {
    //! O `v=` passa a ser a versão do **servidor** (spec-mestre §3, item 22),
    //! e nunca vira caminho: só números separados por ponto (pedido da F4,
    //! regra 5). Um valor que não serve é ignorado, como antes.
    use super::*;

    fn versao_de(valor: &str) -> Option<String> {
        analisar(&format!(
            "seele://casa.exemplo:8383/?fp={}&v={valor}",
            "a".repeat(64)
        ))
        .unwrap()
        .versao
    }

    #[test]
    fn so_numeros_separados_por_ponto_passam() {
        assert_eq!(versao_de("1.0"), Some("1.0".to_owned()));
        assert_eq!(versao_de("0.15.1"), Some("0.15.1".to_owned()));
        for veneno in ["..", "1..0", ".1", "1.", "1.0-rc", "a.b", "1.2.3.4", "1"] {
            assert_eq!(versao_de(veneno), None, "«{veneno}» passou");
        }
    }
}

#[cfg(test)]
mod o_link_curto {
    //! `https://<origem>/#XXXXX-XXXXX-XXXXX-XXXXX?convite=…&room=…&v=…`: o link
    //! curto de um servidor (ADR 0069).
    use super::*;
    use crate::codigo_do_servidor::{CodigoDoServidor, CodigoDoServidorInvalido};

    const ORIGEM: &str = "origem.invalid";
    const FP: &str = "3cbcfb0212da738f89c156de86eb280adee30fd6b907523b898fedcb2b1de5b9";
    /// O código de [`FP`], calculado fora do Rust (ver `codigo_do_servidor`).
    const CODIGO: &str = "7JYFP-0GJV9-SRZ2E-1AVFY";
    const TOKEN: &str = "7K4MNPQRSTVWXYZ23456";

    fn codigo() -> CodigoDoServidor {
        CodigoDoServidor::da_impressao_hex(FP).unwrap()
    }

    fn link(fragmento: &str) -> String {
        format!("https://{ORIGEM}/#{fragmento}")
    }

    #[test]
    fn o_link_curto_vai_e_volta_com_token_sala_e_versao() {
        let curto = LinkCurto::novo(codigo())
            .com_token(TOKEN)
            .com_voice_room(3)
            .com_versao(crate::version::VERSAO_DO_SERVIDOR);
        let texto = curto.no_navegador(ORIGEM, "/").unwrap();
        assert_eq!(
            texto,
            format!(
                "https://{ORIGEM}/#{CODIGO}?convite={TOKEN}&room=3&v={}",
                crate::version::VERSAO_DO_SERVIDOR
            )
        );
        assert_eq!(link_curto_do_texto(&texto, ORIGEM), Some(Ok(curto)));
        // O mínimo é o código e mais nada.
        let so_o_codigo = LinkCurto::novo(codigo());
        assert_eq!(
            so_o_codigo.no_navegador(ORIGEM, "").unwrap(),
            format!("https://{ORIGEM}#{CODIGO}")
        );
        assert_eq!(
            link_curto_do_texto(&link(CODIGO), ORIGEM),
            Some(Ok(so_o_codigo))
        );
    }

    /// **O link que o produto escreve leva tudo só no fragmento**, como o link
    /// completo (D-web-4): o token não vai ao registro de acesso do host da
    /// página. E ele não leva endereço, `alt=`, `enc=` nem `fp=`.
    #[test]
    fn o_link_curto_do_produto_leva_tudo_no_fragmento_e_nada_de_endereco() {
        let texto = LinkCurto::novo(codigo())
            .com_token(TOKEN)
            .link_do_navegador()
            .unwrap();
        let (antes, fragmento) = texto.split_once('#').unwrap();
        assert_eq!(antes, format!("https://{ORIGEM_DO_NAVEGADOR}/"));
        assert!(fragmento.contains(TOKEN) && fragmento.starts_with(CODIGO));
        for proibido in ["fp=", "alt=", "enc=", FP, &FP[..16]] {
            assert!(
                !texto.contains(proibido),
                "«{proibido}» no link curto: {texto}"
            );
        }
        assert!(
            texto.len() < 80,
            "o link curto deixou de ser curto ({} caracteres): {texto}",
            texto.len()
        );
        assert_eq!(
            link_curto_do_texto(&texto, origem_do_link(&texto)),
            Some(Ok(LinkCurto::novo(codigo()).com_token(TOKEN)))
        );
    }

    #[test]
    fn a_senha_nunca_viaja_no_link_curto() {
        // A decisão do ADR 0006, e um teste porque decisões sem teste voltam.
        let texto = LinkCurto::novo(codigo())
            .com_token(TOKEN)
            .com_voice_room(1)
            .com_versao("2.0")
            .link_do_navegador()
            .unwrap();
        assert!(!texto.contains("senha"), "{texto}");
        assert!(!texto.contains("password"), "{texto}");
        // E uma senha posta à mão num link não vira campo nenhum.
        let com_senha = link(&format!("{CODIGO}?senha=segredo&password=segredo"));
        assert_eq!(
            link_curto_do_texto(&com_senha, ORIGEM),
            Some(Ok(LinkCurto::novo(codigo())))
        );
    }

    #[test]
    fn a_leitura_e_tolerante_como_a_do_codigo() {
        for fragmento in [
            CODIGO.to_ascii_lowercase(),
            CODIGO.replace('-', ""),
            format!("{CODIGO}/"),
            format!("{CODIGO}/?room=2"),
            "7JYFP-OGJV9-SRZ2E-IAVFY".to_owned(),
        ] {
            let lido = link_curto_do_texto(&link(&fragmento), ORIGEM);
            assert_eq!(
                lido.map(|lido| lido.map(|curto| curto.codigo)),
                Some(Ok(codigo())),
                "{fragmento}"
            );
        }
        assert_eq!(
            link_curto_do_texto(&format!("  {}  ", link(CODIGO)), ORIGEM),
            Some(Ok(LinkCurto::novo(codigo())))
        );
        // O token sai em maiúsculas, como do convite.
        let lido = link_curto_do_texto(&link(&format!("{CODIGO}?convite=7k4m")), ORIGEM);
        assert_eq!(lido.unwrap().unwrap().token.as_deref(), Some("7K4M"));
    }

    /// **Escrever e ler de volta é identidade, também com o token em
    /// minúsculas**: `com_token` o guarda em maiúsculas, como a leitura o
    /// devolve.
    #[test]
    fn o_token_em_minusculas_vai_e_volta_igual() {
        let curto = LinkCurto::novo(codigo()).com_token("7k4mnpqrstvwxyz23456");
        assert_eq!(curto.token.as_deref(), Some(TOKEN));
        let texto = curto.no_navegador(ORIGEM, "/").unwrap();
        assert_eq!(link_curto_do_texto(&texto, ORIGEM), Some(Ok(curto)));
    }

    #[test]
    fn um_codigo_digitado_errado_e_dito_sem_consultar_a_rede() {
        assert_eq!(
            link_curto_do_texto(&link("7JYFP-0GJV9-SRZ2E-1AVFZ"), ORIGEM),
            Some(Err(ErroDoLinkCurto::Codigo(
                CodigoDoServidorInvalido::Verificador
            )))
        );
    }

    /// **O que não é link curto é `None`**, e quem lê é quem lia antes.
    #[test]
    fn o_que_nao_e_link_curto_e_none() {
        let completo = Convite::novo("198.51.100.7:8383")
            .com_impressao_digital(FP)
            .no_navegador(ORIGEM, "/")
            .unwrap();
        for texto in [
            completo.clone(),
            format!("seele://198.51.100.7:8383/?fp={FP}"),
            // O código puro, sem link: é para digitar, e quem o classifica é
            // quem chamou (`CodigoDoServidor::ler`).
            CODIGO.to_owned(),
            // `seele://CÓDIGO` era `None` aqui até a emenda de 30/11/2026: hoje
            // é o convite curto (`o_convite_curto_vai_e_volta_com_token_sala_e_versao`).
            format!("seele://@{CODIGO}"),
            "seele://@CSM7-NBFR-CAYQ-EV4Y".to_owned(),
            // Endereços: com `.`, `:` ou colchetes não é candidato a código.
            link("casa.exemplo:8383/?convite=7K4M"),
            link("servidordecasa.exemplo"),
            link("[2001:db8::7]:8383"),
            link("servidordecasa:8383"),
            // Menos de dez símbolos: curto demais para ser lido como código.
            link("7JYFP-0GJV"),
            link(""),
            format!("https://{ORIGEM}/"),
            "http://origem.invalid/#7JYFP-0GJV9-SRZ2E-1AVFY".to_owned(),
        ] {
            assert_eq!(link_curto_do_texto(&texto, ORIGEM), None, "{texto}");
        }
    }

    /// **O link curto cortado numa conversa é dito como link curto cortado**,
    /// e não como «convite sem impressão digital». É o caso que motivou o
    /// link curto (ADR 0069). Até esta correção, estes três davam `None`.
    #[test]
    fn o_link_curto_cortado_ou_com_simbolo_estranho_e_dito_como_codigo() {
        assert_eq!(
            link_curto_do_texto(&link("7JYFP-0GJV9-SRZ2E-1AVF"), ORIGEM),
            Some(Err(ErroDoLinkCurto::Codigo(
                CodigoDoServidorInvalido::Tamanho { simbolos: 19 }
            )))
        );
        assert_eq!(
            link_curto_do_texto(&link("7JYFP-0GJV9-SRZ2E-1AVFU"), ORIGEM),
            Some(Err(ErroDoLinkCurto::Codigo(
                CodigoDoServidorInvalido::Simbolo { caractere: 'U' }
            )))
        );
        // O código de uma pessoa num link do navegador: 16 símbolos.
        assert_eq!(
            link_curto_do_texto(&link("CSM7-NBFR-CAYQ-EV4Y"), ORIGEM),
            Some(Err(ErroDoLinkCurto::Codigo(
                CodigoDoServidorInvalido::Tamanho { simbolos: 16 }
            )))
        );
        // Cortado no meio de um grupo, com a consulta ainda lá.
        assert_eq!(
            link_curto_do_texto(&link("7JYFP-0GJV9-SR?convite=7K4M"), ORIGEM),
            Some(Err(ErroDoLinkCurto::Codigo(
                CodigoDoServidorInvalido::Tamanho { simbolos: 12 }
            )))
        );
        // E na origem do produto, que é como chega numa conversa.
        let cortado = format!("https://{ORIGEM_DO_NAVEGADOR}/#7JYFP-0GJV9-SRZ2E-1AVF");
        assert_eq!(
            link_curto_do_texto(&cortado, origem_do_link(&cortado)),
            Some(Err(ErroDoLinkCurto::Codigo(
                CodigoDoServidorInvalido::Tamanho { simbolos: 19 }
            )))
        );
        // Para o leitor de convite, o mesmo texto continua sendo o que era.
        assert_eq!(
            analisar_no_navegador(&link("7JYFP-0GJV9-SRZ2E-1AVF"), ORIGEM),
            Err(ErroDoNavegador::SemImpressaoDigital)
        );
    }

    /// **A pontuação que um chat cola no fim sai antes da leitura**, quando não
    /// há consulta: «entra em https://seele.sh/#CÓDIGO.» vale. Até esta
    /// correção, o ponto final dava `None`.
    #[test]
    fn a_pontuacao_de_chat_no_fim_nao_estraga_o_link() {
        for fim in [
            ".", ",", ";", ":", "!", "?", ")", "]", "}", ">", "\"", "'", "”", "»", ").", "/.", "!?",
        ] {
            assert_eq!(
                link_curto_do_texto(&link(&format!("{CODIGO}{fim}")), ORIGEM),
                Some(Ok(LinkCurto::novo(codigo()))),
                "{CODIGO}{fim}"
            );
        }
        // Sem consulta, a pontuação sai e um código cortado continua cortado.
        assert_eq!(
            link_curto_do_texto(&link("7JYFP-0GJV9-SRZ2E-1AVF."), ORIGEM),
            Some(Err(ErroDoLinkCurto::Codigo(
                CodigoDoServidorInvalido::Tamanho { simbolos: 19 }
            )))
        );
        // Um nome de máquina com ponto final continua sendo endereço.
        assert_eq!(link_curto_do_texto(&link("casa.exemplo."), ORIGEM), None);
    }

    /// **Um convite com `fp=` e nome de máquina de 20 caracteres continua
    /// `None`**, mesmo quando o nome seria lido como um código válido.
    #[test]
    fn um_convite_com_fp_e_nome_de_vinte_caracteres_continua_none() {
        for nome in ["servidorlaranjada123", CODIGO, "7JYFP0GJV9SRZ2E1AVFY"] {
            let texto = link(&format!("{nome}:8383/?fp={FP}"));
            assert_eq!(link_curto_do_texto(&texto, ORIGEM), None, "{texto}");
            let texto = link(&format!("{nome}/?fp={FP}&convite=7K4M"));
            assert_eq!(link_curto_do_texto(&texto, ORIGEM), None, "{texto}");
            assert!(analisar_no_navegador(&texto, ORIGEM).is_ok(), "{texto}");
        }
    }

    /// **Com `fp=`, é o convite de sempre**: um servidor cujo nome de máquina
    /// tem a forma de um código. A desambiguação do ADR 0069.
    #[test]
    fn com_fp_o_fragmento_e_o_convite_de_um_nome_de_maquina() {
        let texto = link(&format!("{CODIGO}/?fp={FP}"));
        assert_eq!(link_curto_do_texto(&texto, ORIGEM), None);
        let lido = analisar_no_navegador(&texto, ORIGEM).unwrap();
        assert_eq!(lido.convite.alvo, CODIGO);
        assert_eq!(lido.convite.impressao_digital.as_deref(), Some(FP));
        // Também com `fp=` depois de outros campos, e sem valor.
        assert_eq!(
            link_curto_do_texto(&link(&format!("{CODIGO}?convite=7K4M&fp={FP}")), ORIGEM),
            None
        );
        assert_eq!(
            link_curto_do_texto(&link(&format!("{CODIGO}?fp")), ORIGEM),
            None
        );
    }

    /// **O que `analisar` e `analisar_no_navegador` devolvem não mudou**: para
    /// eles, um link curto continua sendo um convite sem `fp=`, recusado como
    /// sempre. Quem quer o link curto pergunta por ele antes
    /// ([`link_curto_do_texto`]).
    #[test]
    fn analisar_e_analisar_no_navegador_nao_mudaram() {
        let texto = link(&format!("{CODIGO}?convite={TOKEN}"));
        assert_eq!(
            analisar_no_navegador(&texto, ORIGEM),
            Err(ErroDoNavegador::SemImpressaoDigital)
        );
        assert_eq!(
            analisar_com_origem(&texto, ORIGEM),
            Err(ErroDeUri::ImpressaoDigitalInvalida)
        );
        let do_produto = LinkCurto::novo(codigo()).link_do_navegador().unwrap();
        assert_eq!(
            analisar(&do_produto),
            Err(ErroDeUri::ImpressaoDigitalInvalida)
        );
    }

    #[test]
    fn as_regras_de_origem_valem_igual() {
        let certo = link(CODIGO);
        assert_eq!(
            link_curto_do_texto(&certo.replacen(ORIGEM, "outra.invalid", 1), ORIGEM),
            Some(Err(ErroDoLinkCurto::OutraOrigem))
        );
        assert_eq!(
            link_curto_do_texto(&format!("https://{ORIGEM}.outra.exemplo/#{CODIGO}"), ORIGEM),
            Some(Err(ErroDoLinkCurto::OutraOrigem)),
            "uma origem que só começa com o nome da configurada não é ela"
        );
        assert_eq!(
            link_curto_do_texto(&certo, ""),
            Some(Err(ErroDoLinkCurto::OutraOrigem)),
            "sem origem configurada, nenhum link é do navegador"
        );
        assert_eq!(
            link_curto_do_texto(&format!("https://{ORIGEM}/?convite=7K4M#{CODIGO}"), ORIGEM),
            Some(Err(ErroDoLinkCurto::ConsultaForaDoFragmento))
        );
        for host in [
            "web.seele.app.br",
            "WEB.Seele.App.BR.",
            "web.seele.app.br:443",
        ] {
            let antigo = format!("https://{host}/#{CODIGO}");
            assert_eq!(
                link_curto_do_texto(&antigo, ORIGEM_DO_NAVEGADOR),
                Some(Err(ErroDoLinkCurto::DominioDescontinuado)),
                "{host}"
            );
            assert_eq!(
                LinkCurto::novo(codigo()).no_navegador(host, "/"),
                Err(ErroDoLinkCurto::DominioDescontinuado)
            );
        }
    }

    #[test]
    fn os_campos_da_consulta_tem_as_regras_do_convite() {
        assert_eq!(
            link_curto_do_texto(&link(&format!("{CODIGO}?convite=7K4M!")), ORIGEM),
            Some(Err(ErroDoLinkCurto::Convite(ErroDeUri::TokenInvalido)))
        );
        assert_eq!(
            link_curto_do_texto(&link(&format!("{CODIGO}?room=sala")), ORIGEM),
            Some(Err(ErroDoLinkCurto::Convite(ErroDeUri::VoiceRoomInvalido)))
        );
        // Uma versão que não serve é ignorada, e não derruba o link.
        let lido = link_curto_do_texto(&link(&format!("{CODIGO}?v=../1")), ORIGEM);
        assert_eq!(lido, Some(Ok(LinkCurto::novo(codigo()))));
        // A de outra linha é lida: quem decide é quem chamou.
        let lido = link_curto_do_texto(&link(&format!("{CODIGO}?v=1.0")), ORIGEM);
        assert_eq!(
            lido.unwrap().unwrap().versao.as_deref(),
            Some("1.0"),
            "a leitura do link curto recusou a versão de outra linha"
        );
        // Desconhecidos, e os de endereço, são ignorados.
        let lido = link_curto_do_texto(
            &link(&format!(
                "{CODIGO}?futuro=1&alt=203.0.113.9:8383&enc=encontro.exemplo:8384/198.51.100.7:41234"
            )),
            ORIGEM,
        );
        assert_eq!(lido, Some(Ok(LinkCurto::novo(codigo()))));
    }

    #[test]
    fn o_link_curto_nao_escreve_o_que_a_leitura_recusaria() {
        assert_eq!(
            LinkCurto::novo(codigo())
                .com_token("tem espaço")
                .no_navegador(ORIGEM, "/"),
            Err(ErroDoLinkCurto::Convite(ErroDeUri::TokenInvalido))
        );
        // A versão que a leitura ignoraria não é escrita.
        assert_eq!(
            LinkCurto::novo(codigo())
                .com_versao("1.0-rc")
                .no_navegador(ORIGEM, "/")
                .unwrap(),
            link(CODIGO)
        );
    }

    /// **Um código que fecha, misturado com um endereço** (revisão do pacote C):
    /// a porta, ou `fp=`, `alt=` ou `enc=`, em qualquer posição da consulta.
    /// O convite comum mandaria o código ao DNS; a leitura recusa.
    #[test]
    fn o_codigo_misturado_com_um_endereco_e_recusado() {
        for texto in [
            format!("seele://{CODIGO}?fp={FP}"),
            format!("seele://{CODIGO}?fp"),
            format!("seele://{CODIGO}?convite=7K4M&fp={FP}"),
            format!("seele://{CODIGO}?alt=10.0.0.2:8383"),
            format!("seele://{CODIGO}?enc=encontro.exemplo:8384/203.0.113.7:8383"),
            format!("seele://{}:8383", CODIGO.replace('-', "")),
            format!("seele://{CODIGO}:8383/?convite=7K4M"),
            format!("seele://{}?fp={FP}", CODIGO.to_lowercase()),
        ] {
            assert_eq!(
                convite_curto_do_texto(&texto),
                Some(Err(ErroDoLinkCurto::MisturaComEndereco)),
                "{texto:?}"
            );
            // O `analisar` não muda: ele lê o convite comum (e recusa o `fp`
            // sem valor, como sempre recusou).
            assert_eq!(
                analisar(&texto).is_ok(),
                !texto.ends_with("?fp"),
                "{texto:?}"
            );
        }
    }

    /// **Os casos de borda da consulta e do esquema**, cada um com o que é.
    #[test]
    fn os_casos_de_borda_do_convite_curto() {
        // Um parâmetro desconhecido (`token=`) é ignorado, como no convite.
        assert_eq!(
            convite_curto_do_texto(&format!("seele://{CODIGO}?token=7K4M")),
            Some(Ok(LinkCurto::novo(codigo())))
        );
        // A sala torta é dita, como no link curto.
        assert_eq!(
            convite_curto_do_texto(&format!("seele://{CODIGO}?room=abc")),
            Some(Err(ErroDoLinkCurto::Convite(ErroDeUri::VoiceRoomInvalido)))
        );
        // Com consulta, a pontuação do fim é da consulta: o convite chega torto.
        assert_eq!(
            convite_curto_do_texto(&format!("seele://{CODIGO}?convite=7K4M.")),
            Some(Err(ErroDoLinkCurto::Convite(ErroDeUri::TokenInvalido)))
        );
        // Um `#` não é de código nem de endereço: não é convite curto.
        assert_eq!(
            convite_curto_do_texto(&format!("seele://{CODIGO}#frag")),
            None
        );
        // O esquema em maiúsculas não é o do SEELE, nem para o `analisar`.
        assert_eq!(convite_curto_do_texto(&format!("SEELE://{CODIGO}")), None);
        assert!(analisar(&format!("SEELE://{CODIGO}")).is_err());
    }

    /// **Nenhum convite que o `analisar` lê com impressão, outros endereços,
    /// bilhete ou porta vira código**: ou continua `None`, ou, com um código
    /// que fecha na autoridade, é a mistura. A propriedade, numa tabela.
    #[test]
    fn nenhum_convite_com_endereco_vira_codigo() {
        let alvos = [
            CODIGO.to_owned(),
            CODIGO.replace('-', ""),
            "7JYFP-0GJV9-SRZ2E-1AVFZ".to_owned(),
            "servidordecasa".to_owned(),
            "casa.exemplo".to_owned(),
            "192.168.0.7".to_owned(),
        ];
        let consultas = [
            format!("?fp={FP}"),
            "?alt=10.0.0.2:8383".to_owned(),
            "?enc=encontro.exemplo:8384/203.0.113.7:8383".to_owned(),
            format!("?convite=7K4M&fp={FP}"),
        ];
        for alvo in &alvos {
            for porta in ["", ":8383"] {
                for consulta in consultas.iter().map(String::as_str).chain([""]) {
                    let texto = format!("seele://{alvo}{porta}{consulta}");
                    let Ok(convite) = analisar(&texto) else {
                        continue;
                    };
                    let com_endereco = convite.impressao_digital.is_some()
                        || !convite.alternativos.is_empty()
                        || convite.bilhete.is_some()
                        || convite.alvo.contains(':');
                    if !com_endereco {
                        continue;
                    }
                    assert!(
                        matches!(
                            link_curto_do_texto(&texto, ORIGEM),
                            None | Some(Err(ErroDoLinkCurto::MisturaComEndereco))
                        ),
                        "{texto:?} virou código"
                    );
                }
            }
        }
    }

    // ---------------------------------- o convite curto `seele://CÓDIGO`

    #[test]
    fn o_convite_curto_vai_e_volta_com_token_sala_e_versao() {
        let curto = LinkCurto::novo(codigo())
            .com_token(TOKEN)
            .com_voice_room(3)
            .com_versao("1.2.0");
        let texto = curto.link_do_app().unwrap();
        assert_eq!(
            texto,
            format!("seele://{CODIGO}?convite={TOKEN}&room=3&v=1.2.0"),
            "o convite curto não é o esquema, o código com hífens e a consulta do link curto"
        );
        assert_eq!(convite_curto_do_texto(&texto), Some(Ok(curto.clone())));
        assert_eq!(link_curto_do_texto(&texto, ORIGEM), Some(Ok(curto)));
        let so = LinkCurto::novo(codigo());
        assert_eq!(so.link_do_app().unwrap(), format!("seele://{CODIGO}"));
        assert!(!so.link_do_app().unwrap().contains("fp="));
    }

    #[test]
    fn o_convite_curto_e_lido_de_qualquer_jeito_que_uma_pessoa_o_cola() {
        for texto in [
            format!("seele://{CODIGO}"),
            format!("seele://{}", CODIGO.to_lowercase()),
            format!("seele://{}", CODIGO.replace('-', "")),
            format!("seele://{CODIGO}/"),
            format!("  seele://{CODIGO}  "),
            format!("seele://{CODIGO}."),
            format!("seele://{CODIGO})"),
            format!("seele://{CODIGO}»"),
        ] {
            assert_eq!(
                convite_curto_do_texto(&texto),
                Some(Ok(LinkCurto::novo(codigo()))),
                "{texto:?}"
            );
        }
        assert_eq!(
            convite_curto_do_texto(&format!("seele://{CODIGO}/?convite=7k4m")),
            Some(Ok(LinkCurto::novo(codigo()).com_token("7K4M")))
        );
    }

    #[test]
    fn o_convite_curto_que_nao_abre_diz_o_motivo() {
        let com_erro = |erro| Some(Err(ErroDoLinkCurto::Codigo(erro)));
        assert_eq!(
            convite_curto_do_texto("seele://7JYFP-0GJV9-SRZ2E-1AVF"),
            com_erro(CodigoDoServidorInvalido::Tamanho { simbolos: 19 })
        );
        assert_eq!(
            convite_curto_do_texto("seele://7JYFP-0GJV9-SRZ2E-1AVFY-X"),
            com_erro(CodigoDoServidorInvalido::Tamanho { simbolos: 21 })
        );
        assert_eq!(
            convite_curto_do_texto("seele://7JYFP-0GJV9-SRZ2E-1AVFZ"),
            com_erro(CodigoDoServidorInvalido::Verificador)
        );
        assert_eq!(
            convite_curto_do_texto("seele://7jyfp0gjv9srz2e1avfz"),
            com_erro(CodigoDoServidorInvalido::Verificador)
        );
        assert_eq!(
            convite_curto_do_texto("seele://7JYFP-0GJV9-SRZ2E-1AVFU"),
            com_erro(CodigoDoServidorInvalido::Simbolo { caractere: 'U' })
        );
        assert_eq!(
            convite_curto_do_texto(&format!("seele://{CODIGO}?convite=a-b")),
            Some(Err(ErroDoLinkCurto::Convite(ErroDeUri::TokenInvalido)))
        );
    }

    /// **Nenhum convite de antes muda de leitura fora do caso estreito**: com
    /// `fp=`, `alt=`, `enc=`, porta, ponto, colchetes, a sala pessoal, um nome
    /// com `u`, outro tamanho sem separador, ou hífens fora dos grupos de cinco,
    /// o convite curto diz «não sou eu», e o [`analisar`] lê como sempre leu.
    #[test]
    fn os_convites_de_antes_continuam_convites() {
        for texto in [
            // Uma autoridade que não é um código que fecha, com endereço: o
            // convite comum, como sempre.
            format!("seele://7JYFP-0GJV9-SRZ2E-1AVFZ?fp={FP}"),
            format!("seele://7JYFP-0GJV9-SRZ2E-1AVF?fp={FP}"),
            "seele://7JYFP0GJV9SRZ2E1AVFZ:8383".to_owned(),
            format!("seele://servidordecasa?fp={FP}"),
            format!("seele://casa.exemplo:8383?convite=7K4M&fp={FP}"),
            format!("seele://{CODIGO}.local"),
            "seele://192.168.0.7:8383?fp=ab".to_owned(),
            "seele://casa.exemplo".to_owned(),
            "seele://[::1]:8383".to_owned(),
            "seele://servidor".to_owned(),
            "seele://casa-do-alexandre-01".to_owned(),
            "seele://my-home-media-server-001".to_owned(),
            "seele://meuservidordecasa2026".to_owned(),
            "seele://7JYFP0GJV9SRZ2E1AVF".to_owned(),
            "seele://7JYFP0GJV9SRZ2E1AVFYX".to_owned(),
            "seele://7JYF-P0GJ-V9SR-Z2E1-AVFY".to_owned(),
            "seele://@CSM7-NBFR-CAYQ-EV4Y".to_owned(),
            "seele://".to_owned(),
            format!("seele://{}%20", CODIGO),
        ] {
            assert_eq!(
                convite_curto_do_texto(&texto),
                None,
                "{texto:?} virou código"
            );
            assert_eq!(
                link_curto_do_texto(&texto, ORIGEM),
                None,
                "{texto:?} virou código"
            );
        }
        // E o `analisar` não muda para nenhum convite, nem para o curto, nem
        // para o misturado: ele continua um convite para uma máquina com esse
        // nome; quem lê o texto colado pergunta pelo convite curto antes.
        let lido = analisar(&format!("seele://{CODIGO}?convite={TOKEN}")).unwrap();
        assert_eq!(lido.alvo, CODIGO);
        assert_eq!(lido.impressao_digital, None);
        assert_eq!(lido.token.as_deref(), Some(TOKEN));
        let comum = analisar(&format!("seele://{CODIGO}?fp={FP}")).unwrap();
        assert_eq!(comum.impressao_digital.as_deref(), Some(FP));
    }
}

/// **O convite por nome** `seele://serginho` (emenda de 03/12/2026 ao ADR
/// 0069): o que vira nome, e sobretudo tudo o que **não pode** virar nome.
#[cfg(test)]
mod o_convite_por_nome {
    use super::*;
    use crate::nome_do_servidor::NomeDoServidor;

    const FP: &str = "3cbcfb0212da738f89c156de86eb280adee30fd6b907523b898fedcb2b1de5b9";
    /// O código da impressão acima, na forma de exibição.
    const CODIGO: &str = "7JYFP-0GJV9-SRZ2E-1AVFY";
    const TOKEN: &str = "7K4MNPQRSTVWXYZ23456";

    fn nome(texto: &str) -> NomeDoServidor {
        NomeDoServidor::ler(texto).unwrap()
    }

    fn so_o_nome(texto: &str) -> LinkPorNome {
        LinkPorNome {
            nome: nome(texto),
            token: None,
            voice_room: None,
            versao: None,
        }
    }

    #[test]
    fn um_nome_e_lido_de_qualquer_jeito_que_uma_pessoa_o_cola() {
        for texto in [
            "seele://serginho",
            "seele://serginho/",
            "  seele://serginho\n",
            "seele://SERGINHO",
            "seele://Serginho.",
            "seele://serginho!",
            "seele://serginho)",
            "seele://serginho»",
        ] {
            assert_eq!(
                convite_por_nome_do_texto(texto),
                Some(Ok(so_o_nome("serginho"))),
                "{texto:?}"
            );
        }
        for valido in ["abc", "clube-do-vale", "a1-b2", "2026", &"x".repeat(32)] {
            assert_eq!(
                convite_por_nome_do_texto(&format!("seele://{valido}")),
                Some(Ok(so_o_nome(valido))),
                "{valido:?}"
            );
        }
    }

    #[test]
    fn o_nome_vai_e_volta_com_token_sala_e_versao() {
        let link = LinkPorNome {
            token: Some(TOKEN.to_owned()),
            voice_room: Some(3),
            versao: Some("2.0.2".to_owned()),
            ..so_o_nome("serginho")
        };
        let escrito = link.link_do_app().unwrap();
        assert_eq!(
            escrito,
            format!("seele://serginho?convite={TOKEN}&room=3&v=2.0.2")
        );
        assert_eq!(convite_por_nome_do_texto(&escrito), Some(Ok(link.clone())));
        // O token em minúsculas volta em maiúsculas, e o parâmetro desconhecido
        // é ignorado, como no link curto.
        let lido = convite_por_nome_do_texto(&format!(
            "seele://serginho?convite={}&room=3&v=2.0.2&novo=1",
            TOKEN.to_lowercase()
        ));
        assert_eq!(lido, Some(Ok(link.clone())));
        // E segue pelo caminho do convite curto, com a mesma consulta.
        let codigo = crate::codigo_do_servidor::CodigoDoServidor::ler(CODIGO).unwrap();
        let curto = link.com_codigo(codigo);
        assert_eq!(
            curto,
            LinkCurto::novo(codigo)
                .com_token(TOKEN)
                .com_voice_room(3)
                .com_versao("2.0.2")
        );
    }

    #[test]
    fn um_nome_com_a_consulta_torta_diz_o_motivo() {
        assert_eq!(
            convite_por_nome_do_texto("seele://serginho?convite=ç"),
            Some(Err(ErroDoLinkCurto::Convite(ErroDeUri::TokenInvalido)))
        );
        assert_eq!(
            convite_por_nome_do_texto("seele://serginho?room=sala"),
            Some(Err(ErroDoLinkCurto::Convite(ErroDeUri::VoiceRoomInvalido)))
        );
    }

    /// **O que não pode virar nome**, e continua sendo o que era: o endereço
    /// (com ponto, com porta, IPv6, `localhost`), o código do servidor (válido,
    /// com erro, misturado com endereço), a sala pessoal (`@código`) e todo
    /// convite com `fp=`, `alt=` ou `enc=`.
    #[test]
    fn o_que_nao_pode_virar_nome() {
        for texto in [
            // Endereços.
            "seele://localhost".to_owned(),
            "seele://LOCALHOST".to_owned(),
            "seele://localhost:8383".to_owned(),
            "seele://casa.exemplo".to_owned(),
            "seele://serginho.local".to_owned(),
            "seele://192.168.0.7".to_owned(),
            "seele://192.168.0.7:8383".to_owned(),
            "seele://serginho:8383".to_owned(),
            "seele://serginho:8383/".to_owned(),
            "seele://[::1]".to_owned(),
            "seele://[::1]:8383".to_owned(),
            "seele://serg%69nho".to_owned(),
            "seele://ser_ginho".to_owned(),
            "seele://usuario@serginho".to_owned(),
            "seele://serginho/sala".to_owned(),
            "seele://sérginho".to_owned(),
            // Fora da regra dos nomes: reservado, tamanho, hífen nas pontas.
            "seele://admin".to_owned(),
            "seele://ab".to_owned(),
            format!("seele://{}", "x".repeat(33)),
            "seele://-serginho".to_owned(),
            "seele://serginho-".to_owned(),
            "seele://".to_owned(),
            // O código do servidor: válido, seguido ou na forma de exibição.
            format!("seele://{CODIGO}"),
            format!("seele://{}", CODIGO.replace('-', "")),
            format!("seele://{}", CODIGO.to_lowercase()),
            format!("seele://{CODIGO}?convite={TOKEN}"),
            // O código com erro: o verificador, o tamanho na forma de exibição.
            "seele://7JYFP0GJV9SRZ2E1AVFZ".to_owned(),
            "seele://7JYFP-0GJV9-SRZ2E-1AVF".to_owned(),
            "seele://7JYFP-0GJV9-SRZ2E-1AVFY-X".to_owned(),
            // O código misturado com endereço.
            format!("seele://{CODIGO}:8383"),
            format!("seele://{CODIGO}?fp={FP}"),
            // A sala pessoal.
            "seele://@CSM7-NBFR-CAYQ-EV4Y".to_owned(),
            "seele://@serginho".to_owned(),
            // Convites com endereço: `fp=`, `alt=`, `enc=`, em qualquer posição.
            format!("seele://serginho?fp={FP}"),
            "seele://serginho?fp".to_owned(),
            format!("seele://serginho?convite={TOKEN}&fp={FP}"),
            "seele://serginho?alt=10.0.0.2:8383".to_owned(),
            "seele://serginho?enc=encontro.exemplo:8384/203.0.113.7:8383".to_owned(),
            // Outros esquemas.
            "https://seele.sh/#serginho".to_owned(),
            "serginho".to_owned(),
        ] {
            assert_eq!(
                convite_por_nome_do_texto(&texto),
                None,
                "{texto:?} virou nome"
            );
        }
    }

    /// O nome é lido **depois** do convite curto: nada que o convite curto
    /// reconhece chega a ser nome, e o `analisar` não muda.
    #[test]
    fn o_convite_curto_vem_antes_e_o_analisar_nao_muda() {
        for texto in [
            format!("seele://{CODIGO}"),
            "seele://7JYFP0GJV9SRZ2E1AVFZ".to_owned(),
            format!("seele://{CODIGO}:8383"),
        ] {
            assert!(convite_curto_do_texto(&texto).is_some(), "{texto:?}");
            assert_eq!(convite_por_nome_do_texto(&texto), None, "{texto:?}");
        }
        let lido = analisar("seele://serginho").unwrap();
        assert_eq!(lido.alvo, "serginho");
        assert_eq!(lido.impressao_digital, None);
    }
}

#[cfg(test)]
mod o_convite_cego_e_o_navegador {
    use super::*;

    const CODIGO: &str = "7JYFP-0GJV9-SRZ2E-1AVFY";
    const FP: &str = "3cbcfb0212da738f89c156de86eb280adee30fd6b907523b898fedcb2b1de5b9";
    const TOKEN: &str = "7K4MNPQRSTVWXYZ23456";

    #[test]
    fn quem_entrou_pelo_codigo_convida_pelo_link_curto_que_se_le() {
        let link =
            link_do_convite_cego(&format!("#{CODIGO}"), Some(FP.into()), TOKEN, Some([7; 32]));
        assert!(!link.contains('#'), "{link}");
        let lido = convite_curto_do_texto(&link)
            .expect("é curto")
            .expect("abre");
        assert_eq!(lido.codigo.to_string(), CODIGO);
        assert_eq!(lido.token.as_deref(), Some(TOKEN));
        assert_eq!(lido.segredo_cego, Some(SegredoCego([7; 32])));

        let do_navegador = link_do_navegador_do_convite(&link).expect("navegador");
        assert!(
            do_navegador.starts_with(&format!("https://{ORIGEM_DO_NAVEGADOR}/#{CODIGO}?")),
            "{do_navegador}"
        );
        let lido = link_curto_do_texto(&do_navegador, ORIGEM_DO_NAVEGADOR)
            .expect("é curto")
            .expect("abre");
        assert_eq!(lido.token.as_deref(), Some(TOKEN));
        assert_eq!(lido.segredo_cego, Some(SegredoCego([7; 32])));
    }

    #[test]
    fn quem_entrou_pelo_endereco_convida_pelo_convite_de_sempre() {
        let link =
            link_do_convite_cego("216.238.100.11:9000", Some(FP.into()), TOKEN, Some([7; 32]));
        let lido = analisar(&link).expect("abre");
        assert_eq!(lido.alvo, "216.238.100.11:9000");
        assert_eq!(lido.token.as_deref(), Some(TOKEN));
        assert_eq!(lido.segredo_cego, Some(SegredoCego([7; 32])));

        let do_navegador = link_do_navegador_do_convite(&link).expect("navegador");
        assert_eq!(
            do_navegador,
            format!(
                "https://{ORIGEM_DO_NAVEGADOR}/#{}",
                link.trim_start_matches(ESQUEMA)
            )
        );
        let lido = analisar_no_navegador(&do_navegador, ORIGEM_DO_NAVEGADOR).expect("abre");
        assert_eq!(lido.convite.segredo_cego, Some(SegredoCego([7; 32])));
    }

    #[test]
    fn o_ipv6_e_o_que_nao_e_convite() {
        let link = link_do_convite_cego("[2001:db8::1]:9000", Some(FP.into()), TOKEN, None);
        let do_navegador = link_do_navegador_do_convite(&link).expect("navegador");
        assert!(
            do_navegador.contains("%5B2001:db8::1%5D:9000"),
            "{do_navegador}"
        );
        assert_eq!(link_do_navegador_do_convite("isto não é convite"), None);
        // Sem `fp=`, a forma do navegador não abre: nada de link torto.
        assert_eq!(
            link_do_navegador_do_convite("seele://216.238.100.11:9000?convite=7K4M"),
            None
        );
    }
}
