//! MEDIA encaminha a tela, como já encaminha a voz.
//!
//! `docs/superpowers/specs/2026-08-22-compartilhamento-de-tela-design.md` §5.1,
//! decidido em 22/08/2026: **o servidor encaminha.** A alternativa B pedia um
//! caminho cliente↔cliente que este produto nunca teve e só trocaria quem paga;
//! a C — só quem hospeda compartilha — entregava o recurso pela metade.
//!
//! A onda 1 deixou o plano de controle inteiro (quem começou, quem parou, quem
//! pediu quadro-chave) e **nada bombeando os bytes**. Isto é a bomba.
//!
//! # Fluxo, e nunca datagrama
//!
//! O §3.1 é medido e não argumentado: `send_datagram` põe voz e vídeo na mesma
//! fila FIFO do `quinn-proto`, que descarta o **mais velho** quando enche —
//! 16,1% da voz perdida e 2,16 s de atraso com o buffer padrão, e 98,1%
//! descartada ao encolher o buffer. Nada aqui toca em datagrama: o que chega
//! num fluxo unidirecional sai em fluxos unidirecionais.
//!
//! # O servidor nunca olha dentro do quadro
//!
//! É a mesma regra que `specs/04-servidor-seele.md` dá para o Opus, e pelo
//! mesmo motivo: é ela que mantém a CPU do servidor plana e que deixa o E2EE de
//! mídia (`specs/09`) ser um acréscimo em vez de uma reescrita. O que o
//! [`Enquadramento`] lê são os cinco bytes que separam um quadro do outro —
//! tipo e tamanho — e nada além disso. Cinco bytes não são um decodificador.
//!
//! # O formato mora no `seele-proto`
//!
//! O cabeçalho de cada quadro, os tipos, o teto e o enquadramento que conta
//! bytes vêm de `seele_proto::screen`, a mesma leitura do cliente e do
//! celular. Até 09/10/2026 eles estavam escritos aqui e no `seele-core`, com
//! um comentário dizendo que um crate de transporte não teria dono; o dono é o
//! `seele-proto`, que já tinha a abertura do mesmo fluxo (a P13 do plano F1b).
//!
//! [`FRACAO_DO_CAMINHO`] e [`PISO_DE_BANDA_BPS`] continuam gêmeos dos de
//! `seele_core::tela`: são política de banda de cada ponta, e não formato.

use std::time::{Duration, Instant};

use seele_proto::ids::ScreenId;
use tokio::sync::mpsc;

/// Que fração do caminho medido o vídeo pode ocupar, em por cento.
///
/// 60, e é medida: com o vídeo pedindo 1200 kbps num caminho de 2000, a voz
/// volta para 23,1 ms de p50 e 0% de perda; solto, ela vai a 225,7 ms no mesmo
/// cano (§3.2).
pub const FRACAO_DO_CAMINHO: u32 = 60;

/// Abaixo deste teto o compartilhamento **para**, em bits por segundo.
///
/// §2 pede piso com nome: *«se o encoder não sustenta nem o piso, o
/// compartilhamento para, com motivo enumerado»*. O número é extrapolação —
/// nenhuma linha de `spikes/tela-no-codec` rodou abaixo de 1200 kbps de teto —
/// e está aqui com o mesmo valor que `seele_core::tela::PISO_DE_BANDA_BPS`.
pub const PISO_DE_BANDA_BPS: u32 = 200_000;

/// O caminho de subida que se **assume** para este servidor, em bits por segundo.
///
/// **Hipótese, e escrita como hipótese.** O §8 pergunta 2 continua aberta —
/// ninguém mede quanto cabe num caminho que não está sendo enchido — e o
/// produto não tem resposta. Assume-se o cano sobre o qual as duas provas
/// rodaram, 2000 kbps de subida, que é a única suposição com número atrás.
///
/// É o número que o §5.1 chama de *«caminho de quem hospeda»*, e é a perna que
/// o produto até agora **não media**: o teto saía do caminho de quem
/// compartilha, e com o servidor encaminhando é a subida do servidor que estoura
/// primeiro.
///
/// Só a admissão deste lado sai daqui. **No fio ele não vai** — ver
/// [`caminho_no_fio`], e a diferença entre os dois é o assunto inteiro destas
/// vinte linhas.
///
/// # Ele já foi 8 Mbps por um release, e voltou
///
/// A v0.14.0 o subiu para 8 Mbps «para permitir os perfis de resolução
/// escolhidos no cliente». **Não permitiu, e cegou a medida.** As duas metades,
/// medidas:
///
/// Este número é o ponto de partida de [`SondaDaSubida`], e num servidor sem
/// ninguém compartilhando tela `permitido_bps` é zero — então `cheia` é falso e
/// a **única** porta para uma medida é o piso demonstrado, que exige
/// `entregue_bps > antes`. Uma sala de quatro pessoas conversando entrega
/// 6 a 7,2 Mbps (medido em `tests/subida_no_arranque.rs`). Contra 2 Mbps ela
/// ultrapassa e o servidor aprende o cano; contra 8 Mbps não ultrapassa, `mediu`
/// nunca vira verdadeiro, e este servidor fica na hipótese para sempre — sem
/// nada para o portão de admissão, sem nada para o fio, e sem nada para o disco
/// lembrar no arranque seguinte.
///
/// E o que a subida comprava não era 1080p. O teto é
/// [`FRACAO_DO_CAMINHO`] disto, e o limiar de 1080p do cliente são 6 240 000 bps
/// — que pedem **10,4 Mbps** de caminho. A 8 Mbps o teto é 4 800 000, que compra
/// 720p; a 2 Mbps ele compra 540p no primeiro segundo e 720p assim que a
/// primeira janela mede. Trocou-se a medida por um degrau nos primeiros
/// segundos, e a escada daria o mesmo degrau sozinha.
///
/// Quem quiser mexer neste número de novo: `a_hipotese_deixa_o_piso_demonstrado
/// _disparar` é o guarda, e ele diz o que quebra.
pub const CAMINHO_DO_SERVER_BPS: u32 = 2_000_000;

/// Com que subida o portão de admissão nasce.
///
/// A ordem é **medida lembrada, depois declarado, depois hipótese** — a mesma
/// que [`caminho_no_fio`] usa, e pela razão que o doc dela dá: a medida vence o
/// declarado porque uma foi conferida contra o cano e a outra foi digitada.
///
/// A única diferença é o fundo. No fio o fundo é zero, que pelo §5.1 quer dizer
/// «não medi» e faz o termo sumir do `min` do outro lado. Aqui o fundo é
/// [`CAMINHO_DO_SERVER_BPS`], porque o portão **tem** de decidir alguma coisa
/// quando alguém aperta o botão, e a hipótese erra para o lado de encerrar
/// cedo — que é o lado que o §3.2 manda errar.
///
/// Zero lembrado é tratado como nada lembrado, pela mesma regra que
/// [`caminho_do_server`] já aplica ao declarado: não é uma medida, é a falta de
/// uma.
#[must_use]
pub fn caminho_do_arranque(lembrada: Option<u32>, declarado: Option<u32>) -> u32 {
    lembrada
        .filter(|bps| *bps > 0)
        .unwrap_or_else(|| caminho_do_server(declarado))
}

/// A subida por que este servidor divide N ao admitir uma transmissão.
///
/// O que o operador declarou, ou a hipótese de [`CAMINHO_DO_SERVER_BPS`].
/// Zero declarado é tratado como nada declarado: um caminho de zero bit por
/// segundo pararia toda transmissão deste servidor, e um campo de configuração em
/// branco não é um pedido para desligar o recurso.
///
/// Recusar-se a admitir sem um número seria a outra escolha, e é pior: um
/// servidor que não sabe a própria subida ainda tem de decidir o que faz quando
/// alguém aperta o botão, e a hipótese de 2000 kbps é conservadora — ela erra
/// para o lado de encerrar cedo, que é o lado que o §3.2 manda errar.
#[must_use]
pub fn caminho_do_server(declarado: Option<u32>) -> u32 {
    declarado
        .filter(|bps| *bps > 0)
        .unwrap_or(CAMINHO_DO_SERVER_BPS)
}

/// O que o servidor diz da própria subida no `HostUplink`, em bits por segundo.
///
/// **Zero quer dizer «não medi»**, o mesmo contrato do `——` que o resto do
/// produto usa, e quem recebe trata isso como ausência — o termo do §5.1 some
/// do `min` em vez de virar um teto de zero.
///
/// A diferença para [`caminho_do_server`] é que a hipótese **não atravessa o
/// fio**. Dentro desta máquina ela é uma decisão de admissão, e assumir é o que
/// se faz na falta de medida; posta no fio ela vira uma promessa de banda que
/// ninguém conferiu, e o cliente a usaria para escolher resolução. Uma medida
/// inventada é pior que a ausência declarada.
///
/// **Agora há medida, e a objeção que estava escrita aqui continua certa.** Este
/// parágrafo dizia que somar o que já saiu daria «um piso demonstrado, não uma
/// capacidade», e que num servidor parado isso desabaria abaixo do piso do §2 e
/// pararia transmissões que cabiam. Está certo — e é exatamente por isso que
/// [`Subida`] **descarta** toda janela que não encheu o teto: uma sala parada
/// não é notícia sobre o cano. Só janela cheia move a estimativa, e é a mesma
/// disciplina que a sonda do cliente usa.
///
/// A ordem é medida, depois declarado, depois nada. A medida vence o declarado
/// porque o operador declara de memória e a medida vem do cano; e a **hipótese**
/// continua sem atravessar o fio, porque ela não é nem uma coisa nem outra —
/// ver [`Subida::medida`].
#[must_use]
pub fn caminho_no_fio(declarado: Option<u32>, medido: Option<u32>) -> u32 {
    medido
        .or_else(|| declarado.filter(|bps| *bps > 0))
        .unwrap_or(0)
}

/// De quanto em quanto tempo o servidor relê o teto da tela do uso justo
/// (`persistence::tela_teto`), que a frota grava com o servidor no ar.
///
/// Trinta segundos: a franquia é de um mês, e o teto entrar meio minuto depois
/// não muda a conta de ninguém; uma leitura de uma linha a cada meio minuto
/// não custa nada.
pub const RELEITURA_DO_TETO: Duration = Duration::from_secs(30);

/// Se uma abertura de tela desta `altura` passa do teto do uso justo.
///
/// Só a altura: é o que o cabeçalho da abertura diz
/// (`seele_proto::screen::ScreenHeader`), e a cadência o servidor não vê — o
/// quadro é cego. Uma janela de 1280×720 cabe num teto de 720; uma tela de
/// 1920×1080, não.
#[must_use]
pub fn passa_do_teto(altura: u16, teto: Option<crate::persistence::tela_teto::TetoDaTela>) -> bool {
    teto.is_some_and(|teto| altura > teto.altura)
}

/// Quantas aberturas de transmissão esperam por espectador.
///
/// Abrir é raro — uma por transmissão —, então isto é folga e não medida. O
/// que precisa de fila é o corpo, e ele tem a sua em [`Pedaco`].
pub const ABERTURAS_DEPTH: usize = 4;

/// Quantos pedaços de tela esperam por espectador antes do corte.
///
/// O teto de memória do servidor sai daqui: no pior caso são
/// `ABERTURAS_DEPTH + PEDACOS_DEPTH` pedaços de [`LEITURA_LEN`] por espectador,
/// meio megabyte, e um servidor é dimensionado em 512 MB
/// (`specs/04-servidor-seele.md`). Cheia, a fila **corta aquele espectador** —
/// nunca descarta um pedaço — pelo motivo que [`Pedaco`] escreve.
pub const PEDACOS_DEPTH: usize = 64;

/// Quantos bytes do fluxo de quem compartilha se lê de uma vez.
pub const LEITURA_LEN: usize = 8 * 1024;

/// Prioridade do fluxo de tela, abaixo de tudo o mais que o servidor escreve.
///
/// O controle é `crate::transfer::CONTROL_PRIORITY` e as transferências são
/// `TRANSFER_PRIORITY`. A tela fica abaixo das duas, e a ordem importa menos do
/// que parece: o §3.2 é explícito em que prioridade dentro do QUIC **não
/// alcança** a fila do gargalo, que é onde a voz sofre. Isto só arruma a ordem
/// de saída desta máquina.
pub const PRIORIDADE_DA_TELA: i32 = -2;

/// Código com que um fluxo de tela é cortado.
///
/// Cortar e não terminar, e a diferença é a frase que quem assiste lê: um fluxo
/// **terminado** é «a transmissão acabou», e um fluxo **cortado** é «a sua
/// cópia se perdeu». Terminar um fluxo truncado ensinaria o espectador a
/// chamar de fim o que foi uma queda.
pub const CODIGO_DE_CORTE: u32 = 1;

/// O teto que a subida do servidor impõe a cada cópia, em bits por segundo.
///
/// É a **primeira linha** do `min` do §5.1, e é a linha que faltava:
///
/// ```text
/// teto = min(
///     caminho de quem HOSPEDA × 60% ÷ N espectadores,   ← esta
///     caminho de quem COMPARTILHA × 60%,
///     o que a pessoa escolheu (§5),
/// )
/// ```
///
/// `None` quando nem [`PISO_DE_BANDA_BPS`] cabe: aí não há teto baixo, há a
/// resposta de que esta subida não carrega esta sala. Zero espectador conta
/// como um, porque uma transmissão que ninguém assiste ainda é uma transmissão
/// que a primeira pessoa a entrar vai assistir.
#[must_use]
pub fn teto_do_hospedeiro(caminho_bps: u32, espectadores: usize) -> Option<u32> {
    // Em `u64` pelo motivo que `seele_core::tela` já dá: `caminho × 60` estoura
    // `u32` a partir de uns 71 Mbit/s, que é uma fibra doméstica comum, e um
    // teto que dá a volta vira um teto minúsculo — o defeito apareceria só na
    // casa boa.
    let cabe = (u64::from(caminho_bps) * u64::from(FRACAO_DO_CAMINHO)) / 100;
    let n = espectadores.max(1) as u64;
    let por_espectador = u32::try_from(cabe / n).unwrap_or(u32::MAX);
    (por_espectador >= PISO_DE_BANDA_BPS).then_some(por_espectador)
}

// ---------------------------------------------------------------------------
// A subida deste servidor, medida em vez de suposta
// ---------------------------------------------------------------------------

/// De quanto em quanto tempo a subida é reavaliada.
///
/// Um segundo, e é o mesmo número da sonda do cliente de propósito: uma janela
/// curta demais mede rajada de codificador em vez de caminho, e uma longa demais
/// deixa a estimativa atrás da realidade justamente quando a sala cresce.
pub const JANELA_DA_SUBIDA: Duration = Duration::from_secs(1);

/// Quanto do permitido a janela tem de ter gasto para valer como medida.
///
/// **A objeção que este módulo escreveu contra si mesmo, e a resposta.** O doc
/// de [`caminho_no_fio`] dizia que somar o que saiu daria «um piso demonstrado,
/// não uma capacidade», e que num servidor parado isso desabaria abaixo do piso
/// e pararia transmissões que cabiam. Está certo, e é exatamente por isso que
/// uma janela que **não** encheu o teto nunca move a estimativa: ela não diz
/// nada sobre o cano, diz que não havia o que mandar.
///
/// **70%, e o número anterior contradizia a própria justificativa.**
///
/// Estava escrito 85%, com esta razão ao lado: «`spikes/tela-no-codec` mediu o
/// OpenH264 entregando 872 de 1200 kbps em 720p, e exigir mais descartaria toda
/// janela boa». A conta não fecha — 872 de 1200 são **72,7%**, e exigir 85% já
/// descartava toda janela boa. O raciocínio estava certo e o número ficou doze
/// pontos acima dele.
///
/// O efeito é uma estimativa que sobe enquanto o conteúdo é exigente e **para**
/// quando ele acomoda: o codificador entrega o que a cena pede, que é menos que
/// o teto, a janela deixa de contar como cheia, e a estimativa congela onde
/// estava. Em campo isso apareceu como 720p60 estável — boa imagem, e presa a um
/// degrau abaixo do que o cano comportava.
///
/// Setenta é abaixo do que o codificador de fato entrega quando está confortável,
/// então uma transmissão saudável conta como cheia e a estimativa continua
/// subindo. O risco de subir sem o vídeo estar usando tudo é o de sondar sem
/// dado — e ele é limitado pelo outro lado da regra: só sobe com perda abaixo de
/// [`PERDA_QUE_ACALMA`], e recua acima de [`PERDA_QUE_DOI`]. Sondar demais custa
/// uma janela e volta.
pub const OCUPACAO_MINIMA: u32 = 70;
/// A partir de que fração de perda a estimativa recua, em por cento.
///
/// **A estimativa recuava com um pacote perdido, e era isso que a fazia
/// oscilar.** A condição era binária — «perdeu algum, ou houve algum evento de
/// congestionamento» —, e um pacote perdido por segundo é rotina em qualquer
/// rede com wifi no meio. O efeito em campo foi relatado assim: «às vezes ela
/// ficava boa, às vezes ficava péssima, não tinha uma ordem certa». A estimativa
/// subia 25%, um pacote caía, ela desabava, e recomeçava.
///
/// Nenhum controle de congestionamento sério lê perda assim. O do WebRTC recua
/// acima de 10%, sobe abaixo de 2%, e **segura** entre os dois — porque a perda
/// que importa é a que o cano produz por estar cheio, e um pacote solto não diz
/// nada sobre o tamanho do cano.
///
/// Os dois números daqui são os de lá, e não uma invenção: são o ponto de
/// operação de uma década de vídeo em tempo real na internet.
pub const PERDA_QUE_DOI: u32 = 10;
/// Abaixo de que fração de perda a estimativa pode subir, em por cento.
///
/// Entre [`PERDA_QUE_DOI`] e este número a estimativa **segura**: nem sobe nem
/// desce. É a faixa em que a perda existe e não é o cano falando — insistir em
/// subir ali é procurar a dor, e recuar é abrir mão de banda que está lá.
pub const PERDA_QUE_ACALMA: u32 = 2;

/// Quanto a estimativa sobe por janela cheia e sem dor, em por cento.
pub const SUBIDA: u32 = 125;

/// De quanto ela sobe quando o caminho é **curto**, em por cento.
///
/// O irmão de `seele_core::caminho::SUBIDA_DE_CAMINHO_CURTO`, e pelo mesmo
/// motivo: o teto da tela é o **menor** entre esta perna e a de quem
/// compartilha, então acelerar só um lado não acelera nada.
///
/// O que torna um passo grande arriscado é o tempo até saber que ele errou.
/// Sobre um caminho de dois milissegundos o retorno é quase imediato — errar
/// para cima custa uma janela e volta —, e o freio continua sendo o mesmo: só
/// sobe com a janela cheia e a perda calma.
///
/// Medido em campo, numa LAN: da suposição de 2 Mbps até 6 Mbps de teto foram
/// dezessete segundos, e são os primeiros segundos que alguém olha.
pub const SUBIDA_DE_CAMINHO_CURTO: u32 = 200;

/// Até que ida e volta um caminho conta como curto.
///
/// Cinco milissegundos, conservador de propósito: uma LAN fica abaixo de dois, e
/// um servidor na mesma cidade por fibra costuma passar de cinco. Quem estiver na
/// faixa duvidosa continua com o passo antigo.
pub const IDA_E_VOLTA_CURTA: Duration = Duration::from_millis(5);

/// Quanto a estimativa recua quando doeu e não dá para dizer o tamanho.
pub const QUEDA: u32 = 80;

/// O maior valor que a estimativa pode alcançar, em bits por segundo.
///
/// **Um gigabit, e a razão de ele ter subido de cinquenta megabits está no
/// braço do piso demonstrado.** O doc antigo dizia que «o número importa menos
/// do que parece», e a razão era boa enquanto valeu: subir era 25% por janela
/// **cheia**, encher exigia o vídeo de fato gastar o que recebeu, e sair de
/// 2 Mbps e chegar aqui levava uns quinze segundos de tráfego real. O teto
/// quase nunca era alcançado, então quase nunca cortava.
///
/// Desde que uma janela que entregou mais do que a estimativa passou a levá-la
/// **direto** para o que passou, ele corta na primeira janela. E cinquenta
/// megabits não descrevem mais uma máquina: uma fibra doméstica de 500/250 tem
/// cinco vezes isso de subida, e um VPS de 1 Gbps, vinte.
///
/// O que ele é continua o mesmo, e é por isso que ele continua existindo: uma
/// parede contra número absurdo — um contador que deu a volta, um banco
/// adulterado —, e nunca uma política sobre o tamanho das casas. Nada aqui
/// **promete** um gigabit a ninguém: a estimativa só chega onde o cano
/// comprovadamente levou.
pub const TETO_DA_SUBIDA_BPS: u32 = 1_000_000_000;

/// O menor valor que a estimativa pode alcançar.
///
/// Conta, e não literal: é o ponto em que [`FRACAO_DO_CAMINHO`] ainda deixa
/// [`PISO_DE_BANDA_BPS`] para um espectador. Abaixo daqui quem responde é o
/// `None` de [`teto_do_hospedeiro`], que é a resposta com motivo — e não uma
/// estimativa cada vez menor.
///
/// **`div_ceil` e não `/`.** A divisão inteira truncava para 333 333, e
/// 333 333 × 60% devolve 199 999 — um bit abaixo do piso, fazendo
/// [`teto_do_hospedeiro`] responder `None` por arredondamento em vez de por
/// decisão. O teste `a_subida_nunca_cai_abaixo_do_que_o_piso_do_video_exige`
/// existe por causa disso e confere as duas pontas, não só a constante.
pub const PISO_DA_SUBIDA_BPS: u32 =
    ((PISO_DE_BANDA_BPS as u64 * 100).div_ceil(FRACAO_DO_CAMINHO as u64)) as u32;

const _: () = assert!(
    (PISO_DA_SUBIDA_BPS as u64 * FRACAO_DO_CAMINHO as u64) / 100 >= PISO_DE_BANDA_BPS as u64,
    "o piso da subida não sustenta o piso da banda depois da fração"
);

/// O que as conexões do servidor contaram neste instante, somadas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LeituraDaSubida {
    /// `udp_tx.bytes` de **todas** as conexões, somado.
    ///
    /// Todas e não só as que assistem: o cano é um só, e voz, controle e tela
    /// disputam o mesmo. O que se mede é o cano.
    pub bytes_enviados: u64,
    /// Pacotes perdidos, somados. **`None` quando alguma conexão não mede**
    /// (o enlace da 0.17 não mede): uma soma com um buraco não é uma soma.
    pub pacotes_perdidos: Option<u64>,
    /// Quantos datagramas saíram, para a perda virar **fração**.
    ///
    /// Sem este número a perda é uma contagem, e uma contagem não distingue um
    /// pacote em dez mil de mil em dez mil. Ver a nota de [`PERDA_QUE_DOI`].
    pub pacotes_enviados: u64,
    /// Eventos de congestionamento, somados. `None` como acima.
    pub eventos_de_congestionamento: Option<u64>,
    /// O que a sala tinha licença de gastar na janela, em bits por segundo.
    ///
    /// [`teto_do_hospedeiro`] vezes o número de espectadores — o teto é **por
    /// cópia**, e o que sai do cano são todas elas.
    pub permitido_bps: u32,
    /// O menor ida e volta entre as conexões desta janela.
    ///
    /// Menor e não médio: o que se quer saber é se **existe** um caminho curto,
    /// porque é ele que devolve a resposta depressa. Ver
    /// [`SUBIDA_DE_CAMINHO_CURTO`]. `None` quando não há conexão nenhuma.
    pub menor_ida_e_volta: Option<Duration>,
}

/// Onde uma janela começou.
#[derive(Debug, Clone, Copy)]
struct JanelaDaSubida {
    abriu: Instant,
    leitura: LeituraDaSubida,
}

/// A profundidade da subida deste servidor, medida enquanto ele empurra cópias.
///
/// **Parente da sonda do cliente, e não a mesma coisa.** Aquela mede *um*
/// caminho — o do compartilhador até aqui. Esta mede o cano deste servidor
/// carregando N cópias para N pares diferentes, então soma sobre conexões e
/// trata dor em qualquer uma como dor no cano. A regra de descartar janela
/// limitada por conteúdo é a mesma, e é o que impede as duas de confundir
/// «ninguém mandou nada» com «o cano é estreito».
///
/// Pura: recebe o instante e a leitura, devolve a estimativa. Não lê relógio,
/// não fala com o `quinn`.
#[derive(Debug, Clone, Copy)]
pub struct SondaDaSubida {
    estimativa_bps: u32,
    /// Até onde a subida larga pode ir depois da primeira dor.
    limite_bps: Option<u32>,
    janela: Option<JanelaDaSubida>,
    /// Quantas janelas fecharam sem medida de perda e foram descartadas.
    janelas_sem_medida: u64,
}

impl Default for SondaDaSubida {
    fn default() -> Self {
        Self::nova()
    }
}

impl SondaDaSubida {
    /// Começa na suposição de sempre, que continua sendo o único número com
    /// medida atrás — ver [`CAMINHO_DO_SERVER_BPS`].
    #[must_use]
    pub const fn nova() -> Self {
        Self {
            estimativa_bps: CAMINHO_DO_SERVER_BPS,
            limite_bps: None,
            janela: None,
            janelas_sem_medida: 0,
        }
    }

    /// Uma sonda que parte de uma medida lembrada, e não da hipótese.
    ///
    /// Gêmea de `seele_core::caminho::Sonda::partindo_de`, e as duas ressalvas
    /// dela valem aqui:
    ///
    /// **Grampeada na faixa que a escada admite.** Memória não autoriza começar
    /// fora dela — um banco adulterado, ou uma constante que mudou entre
    /// versões, não pode pôr a sonda num valor que ela própria nunca
    /// alcançaria.
    ///
    /// **Não põe [`Self::limite_bps`]**, e isso é decisão: uma medida lembrada é
    /// de onde partir, não uma borda encontrada. A histerese existe para o que
    /// doeu **nesta** sessão, e herdá-la de ontem impediria a sonda de descobrir
    /// que o cano cresceu.
    #[must_use]
    pub const fn partindo_de(bps: u32) -> Self {
        Self {
            estimativa_bps: if bps < PISO_DA_SUBIDA_BPS {
                PISO_DA_SUBIDA_BPS
            } else if bps > TETO_DA_SUBIDA_BPS {
                TETO_DA_SUBIDA_BPS
            } else {
                bps
            },
            limite_bps: None,
            janela: None,
            janelas_sem_medida: 0,
        }
    }

    /// A subida que este servidor acredita ter agora.
    #[must_use]
    pub const fn estimativa(&self) -> u32 {
        self.estimativa_bps
    }

    /// Quantas janelas fecharam sem medida de perda (o enlace da 0.17 não a
    /// tem) e foram descartadas sem mover a estimativa.
    #[must_use]
    pub const fn janelas_sem_medida(&self) -> u64 {
        self.janelas_sem_medida
    }

    /// Uma leitura. Devolve a estimativa nova **quando ela mudou**.
    ///
    /// `None` na maior parte das vezes, e isso é o normal: a janela ainda não
    /// fechou, ou fechou sem dizer nada sobre o cano.
    pub fn observar(&mut self, agora: Instant, leitura: &LeituraDaSubida) -> Option<u32> {
        let Some(janela) = self.janela else {
            self.janela = Some(JanelaDaSubida {
                abriu: agora,
                leitura: *leitura,
            });
            return None;
        };
        let decorrido = agora.saturating_duration_since(janela.abriu);
        if decorrido < JANELA_DA_SUBIDA {
            return None;
        }
        self.janela = Some(JanelaDaSubida {
            abriu: agora,
            leitura: *leitura,
        });

        let antes = self.estimativa_bps;

        // **Sem medida de dor, a sonda fica parada** (revisão da 0.17). O
        // enlace não mede perda nem congestionamento, e esta sonda decide subir
        // pela ausência deles: sem o sinal, «não doeu» seria um zero
        // inventado, e o vídeo ganharia licença sobre bits que a voz usa. Então
        // a janela é contada e descartada: nem sobe nem desce, e a estimativa
        // continua a de partida (a hipótese, ou a medida lembrada).
        let (
            Some(perdidos_agora),
            Some(perdidos_antes),
            Some(congestao_agora),
            Some(congestao_antes),
        ) = (
            leitura.pacotes_perdidos,
            janela.leitura.pacotes_perdidos,
            leitura.eventos_de_congestionamento,
            janela.leitura.eventos_de_congestionamento,
        )
        else {
            self.janelas_sem_medida = self.janelas_sem_medida.saturating_add(1);
            return None;
        };

        let bytes = leitura
            .bytes_enviados
            .saturating_sub(janela.leitura.bytes_enviados);
        let segundos = decorrido.as_secs_f64().max(0.001);
        let entregue_bps =
            u32::try_from(((bytes as f64 * 8.0) / segundos) as u64).unwrap_or(u32::MAX);

        // A perda como **fração do que saiu**, e não como contagem. Ver
        // `PERDA_QUE_DOI`: a contagem fazia um pacote solto derrubar a
        // estimativa, e um pacote solto por segundo é rotina.
        let perdidos = perdidos_agora.saturating_sub(perdidos_antes);
        let enviados = leitura
            .pacotes_enviados
            .saturating_sub(janela.leitura.pacotes_enviados);
        // Sem pacote nenhum na janela não há fração a calcular, e zero é a
        // resposta certa: nada saiu, nada se perdeu.
        let perda_pct = perdidos
            .saturating_mul(100)
            .checked_div(enviados)
            .and_then(|pct| u32::try_from(pct).ok())
            .unwrap_or(0);
        let doeu = perda_pct >= PERDA_QUE_DOI;
        // **O campo que era somado e ninguém lia.** `eventos_de_congestionamento`
        // entra em `LeituraDaSubida` desde que ela existe e não decidia nada.
        // Passa a decidir aqui, que é a única janela desta sonda cuja evidência
        // não é o vídeo enchendo a própria licença — ver o braço do piso
        // demonstrado, abaixo.
        let congestionou = congestao_agora.saturating_sub(congestao_antes) > 0;
        // A faixa do meio segura: nem sobe nem desce. É onde a perda existe e
        // não é o cano falando.
        let calma = perda_pct <= PERDA_QUE_ACALMA;
        let permitido = janela.leitura.permitido_bps;
        let cheia = permitido > 0
            && u64::from(entregue_bps) * 100 >= u64::from(permitido) * u64::from(OCUPACAO_MINIMA);

        if doeu && cheia {
            // Doeu enchendo: o cano acaba onde a janela entregou. É a única
            // leitura que dá um número em vez de uma direção.
            self.estimativa_bps = entregue_bps;
            self.limite_bps = Some(entregue_bps);
        } else if doeu {
            // Doeu sem encher — outra coisa apertou o caminho. Recua um passo,
            // sem fingir saber o tamanho.
            self.estimativa_bps = (u64::from(antes) * u64::from(QUEDA) / 100) as u32;
        } else if cheia && calma {
            // O passo depende do comprimento do caminho: ver
            // [`SUBIDA_DE_CAMINHO_CURTO`]. Sem medida de ida e volta ainda, o
            // passo é o de sempre — supor caminho curto sem evidência seria a
            // suposição que esta sonda existe para não fazer.
            let quanto = match janela.leitura.menor_ida_e_volta {
                Some(volta) if volta <= IDA_E_VOLTA_CURTA => SUBIDA_DE_CAMINHO_CURTO,
                _ => SUBIDA,
            };
            let passo = (u64::from(antes) * u64::from(quanto) / 100) as u32;
            let teto = self.limite_bps.unwrap_or(TETO_DA_SUBIDA_BPS);
            self.estimativa_bps = passo.min(teto).min(TETO_DA_SUBIDA_BPS);
        } else if entregue_bps > antes && calma && !congestionou {
            // **O piso demonstrado**, e é a janela que esta sonda descartava.
            //
            // Sem transmissão, `permitido` é zero e `cheia` é falso — mas o cano
            // não estava parado: dez pessoas conversando são 6,5 Mbps saindo
            // daqui. Uma estimativa menor do que o que a máquina acabou de
            // empurrar está errada, e a própria janela é a prova.
            //
            // **Vai para o que passou, e nunca um passo além.** O `SUBIDA` de
            // 25% é sondagem, e sondar é pedir ao cano mais do que se sabe que
            // ele dá — legítimo quando quem pede é o vídeo dentro da própria
            // licença, e não quando o que encheu a janela foi a voz. Aqui só se
            // afirma o que foi medido.
            //
            // **E a barra é mais alta que o `doeu` das outras janelas**, que é
            // perda ≥ `PERDA_QUE_DOI` e nada mais. O teto do vídeo é
            // `FRACAO_DO_CAMINHO` da estimativa **por cima** do que a voz já
            // gasta; levantá-la a partir de um cano que já está reclamando daria
            // ao vídeo licença sobre bits que a voz está usando, e a regra que
            // não se negocia é que a voz nunca cede à tela (§3.2). Perda calma
            // não basta: o cano não pode ter reclamado nenhuma vez.
            let teto = self.limite_bps.unwrap_or(TETO_DA_SUBIDA_BPS);
            self.estimativa_bps = entregue_bps.min(teto).min(TETO_DA_SUBIDA_BPS);
        }
        // E o quinto caso — não doeu, não encheu e não entregou mais do que se
        // acreditava — não move nada. É a tela parada com a sala quieta, e ela
        // não é notícia sobre o cano.

        self.estimativa_bps = self
            .estimativa_bps
            .clamp(PISO_DA_SUBIDA_BPS, TETO_DA_SUBIDA_BPS);
        (self.estimativa_bps != antes).then_some(self.estimativa_bps)
    }
}

/// O que **uma** conexão contou.
///
/// # A sonda degradada da 0.17 (ADR 0044)
///
/// Até a 0.16 os quatro números vinham do `quinn`. Na 0.17 vêm da
/// [`seele_enlace::Leitura`], e **dois deles não existem lá**: o SCTP do
/// `str0m` não expõe perdas nem eventos de congestionamento (`seele_enlace::Leitura`,
/// «Leitura»). Eles chegam aqui como **zero**, que não é «não perdeu nada»: é
/// «ninguém mediu». Com isso a sonda só sabe subir pelo que passou (o piso
/// demonstrado e a janela cheia) e nunca veria o cano reclamar. Por isso eles
/// chegam como **`None`**, e não como zero: com `None`, a
/// [`SondaDaSubida`] descarta a janela e **não sobe nem desce**
/// (`janelas_sem_medida`). A estimativa fica na de partida — a hipótese de
/// [`CAMINHO_DO_SERVER_BPS`], ou a medida lembrada —, e o `HostUplink` não sai
/// (`Subida::medida` continua `None`, «não medi»). É conservador de propósito:
/// sem evidência de que o cano aguenta mais, a tela não ganha licença sobre a
/// voz. Isso é dito no registro quando o servidor sobe (`Daemon::bind`).
///
/// O ida e volta pode faltar (antes do primeiro check respondido, o enlace deixa
/// `ida_e_volta` em `None`; desde 26/10/2026 o anfitrião é ICE completo e checa,
/// e não mais ICE-lite). Aqui ele vira `None`, e a soma ignora quem não mediu,
/// em vez de um zero que a sonda leria como «caminho curto».
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LeituraDaConexao {
    /// Bytes UDP que saíram para o par.
    pub bytes_enviados: u64,
    /// Pacotes perdidos. **`None` na 0.17**: o enlace não mede (ver acima).
    pub pacotes_perdidos: Option<u64>,
    /// Quantos datagramas saíram, para a perda virar **fração**.
    ///
    /// Sem este número a perda é uma contagem, e uma contagem não distingue um
    /// pacote em dez mil de mil em dez mil. Ver a nota de [`PERDA_QUE_DOI`].
    pub pacotes_enviados: u64,
    /// Eventos de congestionamento. **`None` na 0.17**: o enlace não mede.
    pub eventos_de_congestionamento: Option<u64>,
    /// O ida e volta que esta conexão está medindo, quando mede.
    ///
    /// Não entra na conta de banda: entra na **pressa** dela. Ver
    /// [`SUBIDA_DE_CAMINHO_CURTO`].
    pub ida_e_volta: Option<Duration>,
}

impl LeituraDaConexao {
    /// A leitura do enlace, como ele a dá: o que ele não mede chega `None`
    /// (hoje, perdas e congestionamento, sempre; `seele_enlace::Leitura` diz por quê).
    #[must_use]
    pub fn do_enlace(leitura: seele_enlace::Leitura) -> Self {
        Self {
            bytes_enviados: leitura.bytes_enviados,
            pacotes_perdidos: leitura.pacotes_perdidos,
            pacotes_enviados: leitura.pacotes_enviados,
            eventos_de_congestionamento: leitura.eventos_de_congestionamento,
            ida_e_volta: leitura.ida_e_volta,
        }
    }
}

impl From<seele_enlace::Leitura> for LeituraDaConexao {
    fn from(leitura: seele_enlace::Leitura) -> Self {
        Self::do_enlace(leitura)
    }
}

/// A subida do servidor, somada sobre as conexões que existem agora.
///
/// **Por que somar aqui e não em cada sessão.** O cano é um só e as conexões são
/// muitas: uma sessão sozinha vê a fatia dela e nunca o total, e é o total que
/// enche o cano. Este é o único lugar do servidor que enxerga todas.
///
/// Guarda o último contador de cada conexão, e não um acumulado próprio, porque
/// os contadores do `quinn` são por conexão e morrem com ela — somar deltas de
/// uma conexão que fechou contaria a saída dela duas vezes, uma no delta e outra
/// na ausência.
#[derive(Debug, Default)]
pub struct Subida {
    sonda: SondaDaSubida,
    por_conexao: std::collections::HashMap<u64, LeituraDaConexao>,
    /// Se a estimativa já saiu da suposição alguma vez.
    ///
    /// **A hipótese não atravessa o fio**, e o doc de [`caminho_no_fio`] diz por
    /// quê: posta lá ela vira uma promessa de banda que ninguém conferiu. Só
    /// depois de uma janela cheia mover a estimativa é que existe medida para
    /// declarar.
    mediu: bool,
    /// Quantos assistem à transmissão de agora. Zero quando não há nenhuma.
    ///
    /// Mora aqui porque é ele que decide **o que o cano tinha licença de
    /// gastar**, e sem isso não há como distinguir «não coube» de «não havia o
    /// que mandar» — a distinção inteira desta medida.
    espectadores: u32,
}

impl Subida {
    /// Uma subida que ainda não mediu nada.
    #[must_use]
    pub fn nova() -> Self {
        Self {
            sonda: SondaDaSubida::nova(),
            por_conexao: std::collections::HashMap::new(),
            mediu: false,
            espectadores: 0,
        }
    }

    /// Uma subida que parte da medida que o arranque anterior deixou.
    ///
    /// Nasce com `mediu` verdadeiro, e isso é o ponto: uma medida lembrada **é**
    /// uma medida, não a hipótese. Ela atravessa para o portão de admissão e
    /// para o fio no primeiro segundo, sem esperar uma janela nova a confirmar
    /// — guardar o número e depois não usá-lo seria o defeito que esta onda
    /// inteira conserta.
    ///
    /// O que ela custa está escrito em `crate::persistence::subida`: a medida
    /// pode ser de outra rede, e aqui ela governa o teto de todo mundo na sala.
    #[must_use]
    pub fn partindo_de(bps: u32) -> Self {
        Self {
            sonda: SondaDaSubida::partindo_de(bps),
            por_conexao: std::collections::HashMap::new(),
            mediu: true,
            espectadores: 0,
        }
    }

    /// A subida **medida**, ou `None` enquanto ela ainda é a suposição.
    ///
    /// É o único valor que pode ir para o fio.
    #[must_use]
    pub const fn medida(&self) -> Option<u32> {
        if self.mediu {
            Some(self.sonda.estimativa())
        } else {
            None
        }
    }

    /// Quantas janelas a sonda descartou por falta de medida de perda.
    #[must_use]
    pub const fn janelas_sem_medida(&self) -> u64 {
        self.sonda.janelas_sem_medida()
    }

    /// Quantos estão assistindo agora. Zero quando a transmissão acabou.
    pub fn assistindo(&mut self, quantos: u32) {
        self.espectadores = quantos;
    }

    /// O que o cano tinha licença de gastar, em bits por segundo.
    ///
    /// [`teto_do_hospedeiro`] é **por cópia**; o que sai do cano são todas elas.
    /// Zero sem transmissão, e é o que faz toda janela ser descartada nesse
    /// caso.
    fn permitido_bps(&self) -> u32 {
        if self.espectadores == 0 {
            return 0;
        }
        teto_do_hospedeiro(self.sonda.estimativa(), self.espectadores as usize)
            .map_or(0, |por_copia| por_copia.saturating_mul(self.espectadores))
    }

    /// A subida que este servidor acredita ter agora.
    #[must_use]
    pub const fn estimativa(&self) -> u32 {
        self.sonda.estimativa()
    }

    /// Uma leitura de uma conexão. Devolve a estimativa **quando ela mudou**.
    ///
    /// O que o cano tinha licença de gastar sai de [`Self::permitido_bps`], e
    /// é **zero quando não há transmissão nenhuma** — aí toda janela é
    /// descartada: um servidor sem tela não está enchendo o cano, e o que ele
    /// mede não diz nada sobre ele.
    pub fn observar(
        &mut self,
        agora: Instant,
        quem: u64,
        conexao: LeituraDaConexao,
    ) -> Option<u32> {
        self.por_conexao.insert(quem, conexao);
        // As somas começam medidas (zero de nada); uma conexão que não mede
        // as torna `None`.
        let mut soma = LeituraDaSubida {
            permitido_bps: self.permitido_bps(),
            pacotes_perdidos: Some(0),
            eventos_de_congestionamento: Some(0),
            ..LeituraDaSubida::default()
        };
        for leitura in self.por_conexao.values() {
            soma.bytes_enviados = soma.bytes_enviados.saturating_add(leitura.bytes_enviados);
            soma.pacotes_perdidos = match (soma.pacotes_perdidos, leitura.pacotes_perdidos) {
                (Some(soma), Some(esta)) => Some(soma.saturating_add(esta)),
                _ => None,
            };
            // Quem não mediu não entra: um zero aqui seria lido como «caminho
            // curto», e a sonda subiria com a pressa de quem está perto.
            if let Some(volta) = leitura.ida_e_volta {
                soma.menor_ida_e_volta = Some(match soma.menor_ida_e_volta {
                    Some(menor) if menor <= volta => menor,
                    _ => volta,
                });
            }
            soma.eventos_de_congestionamento = match (
                soma.eventos_de_congestionamento,
                leitura.eventos_de_congestionamento,
            ) {
                (Some(soma), Some(esta)) => Some(soma.saturating_add(esta)),
                _ => None,
            };
        }
        let andou = self.sonda.observar(agora, &soma);
        if andou.is_some() {
            self.mediu = true;
        }
        andou
    }

    /// Uma conexão foi embora.
    ///
    /// Sem isto a soma carregaria para sempre os contadores de quem saiu, e a
    /// janela seguinte veria os bytes dela sumirem de uma vez — um delta
    /// negativo que o `saturating_sub` transforma em zero, e uma janela boa
    /// virando «não entregou nada».
    pub fn esquecer(&mut self, quem: u64) {
        self.por_conexao.remove(&quem);
    }
}

/// Um pedaço de uma transmissão a caminho de um espectador.
///
/// **Não há variante de descarte, e é de propósito.** Um fluxo QUIC é uma
/// sequência ordenada de bytes: descartar um pedaço no meio não atrasa um
/// espectador, desloca o enquadramento dele para sempre — o quadro seguinte
/// leria o meio do anterior como cabeçalho. Onde o áudio descarta
/// (`VoiceRoom::forward`, «old audio helps nobody»), a tela **corta**: quem não
/// acompanha perde a transmissão inteira e sabe disso, o que é uma frase
/// verdadeira, em vez de receber lixo indistinguível de um encoder quebrado.
#[derive(Debug)]
pub enum Pedaco {
    /// Bytes crus do fluxo de quem compartilha, como chegaram.
    Bytes(Vec<u8>),
    /// A transmissão acabou por vontade de quem a mandava.
    Fim,
}

/// O convite a assistir uma transmissão, entregue à sessão de um espectador.
///
/// Um cano novo por transmissão, e não um cano por sessão: é o fechamento dele
/// que diz a [`bombear`] se o fluxo termina ou é cortado, sem uma segunda
/// bandeira que pudesse discordar do canal.
#[derive(Debug)]
pub struct AberturaDeTela {
    /// Qual transmissão.
    pub screen: ScreenId,
    /// O cabeçalho de abertura, **byte por byte como quem compartilha o
    /// escreveu**. O servidor não o reescreve: ele já foi conferido, e o
    /// `ScreenId` dentro dele é o que o próprio servidor atribuiu.
    ///
    /// **Com uma exceção, de um byte**: a fonte de uma câmera (protocolo 13)
    /// vai escrita como monitor na cópia de quem negociou menos, que recusaria
    /// o código que não conhece. Quem reescreve é a sala, ao convidar
    /// (`VoiceRoom::ligar`, por `seele_proto::screen::abertura_para`).
    pub abertura: Vec<u8>,
    /// Por onde o corpo chega.
    pub pedacos: mpsc::Receiver<Pedaco>,
}

/// Por que o servidor encerrou uma transmissão que ninguém mandou parar.
///
/// Enumerado, como `specs/02-protocolo.md` manda em toda razão: quem recebe
/// isto tem de escrever uma frase, e uma string de erro não deixa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FimDaTela {
    /// A sala cresceu além do que a subida deste servidor carrega.
    ///
    /// §5.1: a subida do hospedeiro é `N × teto`, e com N grande o suficiente
    /// nem o piso do §2 cabe. Parar é a escalada que o §3.2 escreve — *«quando
    /// o sinal cai de faixa, quem baixa é o vídeo; se continuar caindo, quem
    /// para é o vídeo»* —, e a alternativa seria a sala inteira picotando por
    /// causa da tela, que é o produto quebrado.
    AlemDoQueOHospedeiroCarrega,
    /// O fluxo deixou de ser um fluxo de tela.
    ///
    /// O `seele_proto::screen::Enquadramento` recusou um cabeçalho de quadro:
    /// um tipo desconhecido, um quadro vazio ou um tamanho acima do teto.
    /// Encaminhar depois disso seria encaminhar lixo para N pessoas. O motivo
    /// exato vai ao registro, em `voice_room`.
    FluxoMalformado,
    /// A permissão de compartilhar a tela foi revogada (os cargos, ADR 0064):
    /// a transmissão para na hora, no servidor, e nada mais dela é
    /// encaminhado.
    PermissaoRevogada,
}

/// Escreve as transmissões de uma sala no fluxo de um espectador.
///
/// Uma tarefa por sessão, dona da conexão de saída daquele espectador. O laço é
/// deliberadamente burro: abre um fluxo por transmissão, escreve o que vem, e
/// **termina ou corta** conforme o cano tenha dito [`Pedaco::Fim`] ou tenha
/// simplesmente fechado. Essas são as duas maneiras de uma transmissão acabar
/// para uma pessoa, e elas são frases diferentes na tela dela.
///
/// O `write_all` é onde a contrapressão mora: um espectador lento faz esta
/// tarefa parar, a fila dele encher, e o [`crate::voice_room::VoiceRoom`] cortá-lo. Nunca
/// faz o servidor esperar e nunca faz os outros esperarem.
///
/// Com `midia` preenchida, o par ligou o vídeo por RTP (ADR 0067): a
/// transmissão não abre canal, e os mesmos pedaços saem como quadros na mídia da conexão
/// (`crate::midia::SaidaPorMidia`).
pub async fn bombear(
    conexao: crate::transporte::Conexao,
    mut aberturas: mpsc::Receiver<AberturaDeTela>,
    midia: std::sync::Arc<std::sync::OnceLock<crate::midia::SaidaPorMidia>>,
) {
    while let Some(mut convite) = aberturas.recv().await {
        if let Some(midia) = midia.get() {
            midia.escrever(convite).await;
            continue;
        }
        let Ok(mut fluxo) = conexao.open_uni().await else {
            return;
        };
        let _ = fluxo.set_priority(PRIORIDADE_DA_TELA);
        // O byte de tipo antes do cabeçalho de abertura, e a regra vale nos
        // dois sentidos: quem recebe tem um `accept_uni` só e mais de um uso
        // para ele. Separar por aritmética sobre o conteúdo é o que o §5.2
        // chama de dívida, e o pior erro de protocolo que existe é um fluxo
        // lido como o tipo errado.
        let marca = [seele_proto::stream::StreamType::Screen.byte()];
        if fluxo.write_all(&marca).await.is_err() {
            continue;
        }
        if fluxo.write_all(&convite.abertura).await.is_err() {
            continue;
        }
        let mut limpo = false;
        while let Some(pedaco) = convite.pedacos.recv().await {
            match pedaco {
                Pedaco::Bytes(bytes) => {
                    if fluxo.write_all(&bytes).await.is_err() {
                        break;
                    }
                }
                Pedaco::Fim => {
                    limpo = true;
                    break;
                }
            }
        }
        if limpo {
            let _ = fluxo.finish();
        } else {
            // `reset` e não `finish`: ver [`CODIGO_DE_CORTE`].
            let _ = fluxo.reset(CODIGO_DE_CORTE);
        }
    }
}

#[cfg(test)]
mod tests {
    // ---- a sonda da subida ----

    /// Uma leitura com os contadores acumulados que se quer.
    /// Uma leitura de janela.
    ///
    /// `pacotes_enviados` sai de uma conta e não de um argumento: a perda virou
    /// **fração**, e uma leitura de teste que não dissesse quantos pacotes
    /// saíram faria toda perda parecer 100%. Mil e duzentos bytes por
    /// datagrama, que é o que cabe num caminho comum sem fragmentar.
    /// A mesma leitura, dizendo que o caminho é curto.
    fn leitura_de_perto(bytes: u64, permitido_bps: u32) -> LeituraDaSubida {
        LeituraDaSubida {
            menor_ida_e_volta: Some(Duration::from_millis(1)),
            ..leitura(bytes, 0, permitido_bps)
        }
    }

    /// Numa LAN a estimativa sobe o dobro por janela.
    ///
    /// O relato que trouxe isto: «momentos de muito movimento pixeliza demais».
    /// A imagem feia era a sonda engatinhando — dezessete segundos, medidos em
    /// campo, da suposição de 2 Mbps até 6 Mbps de teto — e são os primeiros
    /// segundos que alguém olha.
    ///
    /// O que muda é a pressa e não a confiança: o freio continua sendo a janela
    /// cheia e a perda calma, e o passo maior só vale onde o retorno chega em
    /// milissegundos.
    #[test]
    fn um_caminho_curto_sobe_mais_depressa_que_um_longo() {
        let permitido = 1_000_000;
        let cheio = bytes_em_um_segundo(permitido);

        let subir = |de_perto: bool| {
            let mut sonda = SondaDaSubida::nova();
            let inicio = Instant::now();
            let mut bytes = 0;
            for segundo in 1..=3 {
                bytes += cheio;
                let leitura = if de_perto {
                    leitura_de_perto(bytes, permitido)
                } else {
                    leitura(bytes, 0, permitido)
                };
                sonda.observar(inicio + Duration::from_secs(segundo), &leitura);
            }
            sonda.estimativa()
        };

        let perto = subir(true);
        let longe = subir(false);
        assert!(
            perto > longe,
            "o caminho curto não subiu mais que o longo: {perto} contra {longe}"
        );
        // O dobro por janela contra 25%: em três janelas a diferença é grande o
        // bastante para não ser ruído de arredondamento.
        assert!(
            perto >= longe * 3 / 2,
            "o caminho curto subiu, mas devagar demais para valer a mudança: \
             {perto} contra {longe}"
        );
    }

    fn leitura(bytes: u64, perdidos: u64, permitido_bps: u32) -> LeituraDaSubida {
        LeituraDaSubida {
            bytes_enviados: bytes,
            pacotes_perdidos: Some(perdidos),
            pacotes_enviados: bytes / 1200,
            eventos_de_congestionamento: Some(0),
            permitido_bps,
            // Sem ida e volta: estes testes fixam o passo no de sempre, e é o
            // que se quer — quem afirma sobre o passo curto é o teste próprio
            // dele, e os outros não devem mudar de resultado por causa disso.
            menor_ida_e_volta: None,
        }
    }

    /// Quantos bytes saem em um segundo a uma dada taxa.
    fn bytes_em_um_segundo(bps: u32) -> u64 {
        u64::from(bps) / 8
    }

    #[test]
    fn uma_sala_parada_nao_derruba_a_subida() {
        // **A objeção que o doc de `caminho_no_fio` levantou contra medir**, e a
        // razão de ela não valer: somar o que saiu daria um piso demonstrado, e
        // num servidor parado desabaria abaixo do piso do §2. Não desaba, porque
        // janela que não encheu o teto não move nada.
        let mut sonda = SondaDaSubida::nova();
        let inicio = Instant::now();
        let permitido = 1_000_000;
        let mut bytes = 0;
        for segundo in 1..=60 {
            bytes += bytes_em_um_segundo(20_000);
            sonda.observar(
                inicio + Duration::from_secs(segundo),
                &leitura(bytes, 0, permitido),
            );
        }
        assert_eq!(
            sonda.estimativa(),
            CAMINHO_DO_SERVER_BPS,
            "uma sala parada mexeu na estimativa da subida: o servidor passou a \
             confundir «ninguém mandou nada» com «o cano é estreito»"
        );
    }

    /// A mesma leitura, com o congestionamento que o cano relatou.
    fn leitura_com_congestionamento(
        bytes: u64,
        eventos: u64,
        permitido_bps: u32,
    ) -> LeituraDaSubida {
        LeituraDaSubida {
            eventos_de_congestionamento: Some(eventos),
            ..leitura(bytes, 0, permitido_bps)
        }
    }

    /// A leitura como o enlace da 0.17 a dá: sem perda e sem
    /// congestionamento medidos.
    fn leitura_sem_medida(bytes: u64, permitido_bps: u32) -> LeituraDaSubida {
        LeituraDaSubida {
            pacotes_perdidos: None,
            eventos_de_congestionamento: None,
            ..leitura(bytes, 0, permitido_bps)
        }
    }

    /// **Sem medida de perda, a sonda não sobe** (revisão da 0.17): janelas
    /// cheias, que com perda medida em zero subiriam a estimativa, não a movem
    /// quando o enlace não mede. E nada vai ao fio: `Subida::medida` continua
    /// `None`, «não medi», e não «zero perda medida».
    #[test]
    fn sem_medida_de_perda_a_subida_nao_cresce_nem_se_anuncia() {
        let permitido = 1_000_000;
        let cheio = bytes_em_um_segundo(permitido * 2);
        let inicio = Instant::now();

        let mut medida = SondaDaSubida::nova();
        let mut sem = SondaDaSubida::nova();
        let mut bytes = 0;
        for segundo in 1..=10 {
            bytes += cheio;
            let agora = inicio + Duration::from_secs(segundo);
            medida.observar(agora, &leitura(bytes, 0, permitido));
            sem.observar(agora, &leitura_sem_medida(bytes, permitido));
        }
        assert!(
            medida.estimativa() > CAMINHO_DO_SERVER_BPS,
            "a sonda de controle não subiu: o teste não mede nada"
        );
        assert_eq!(
            sem.estimativa(),
            CAMINHO_DO_SERVER_BPS,
            "sem medida de perda a sonda cresceu: a tela ganhou licença sobre a voz sem evidência"
        );
        assert!(
            sem.janelas_sem_medida() >= 8,
            "{}",
            sem.janelas_sem_medida()
        );

        // E pela `Subida`, com uma conexão do enlace: nada se anuncia.
        let mut subida = Subida::nova();
        subida.assistindo(3);
        let mut enviados = 0;
        for segundo in 1..=10 {
            enviados += cheio;
            let andou = subida.observar(
                inicio + Duration::from_secs(segundo),
                1,
                LeituraDaConexao::do_enlace(seele_enlace::Leitura {
                    bytes_enviados: enviados,
                    pacotes_enviados: enviados / 1200,
                    ..seele_enlace::Leitura::default()
                }),
            );
            assert_eq!(andou, None);
        }
        assert_eq!(
            subida.medida(),
            None,
            "a subida se anunciou medida sem medida de perda"
        );
    }

    /// Uma conexão que não mede contamina a soma: com duas, uma medindo e uma
    /// não, a sonda também fica parada, porque o cano é um só.
    #[test]
    fn uma_conexao_sem_medida_deixa_a_soma_sem_medida() {
        let mut subida = Subida::nova();
        subida.assistindo(2);
        let inicio = Instant::now();
        let por_segundo = bytes_em_um_segundo(4_000_000);
        for segundo in 1..=10 {
            let total = por_segundo * segundo;
            let agora = inicio + Duration::from_secs(segundo);
            subida.observar(
                agora,
                1,
                LeituraDaConexao {
                    bytes_enviados: total,
                    pacotes_perdidos: Some(0),
                    pacotes_enviados: total / 1200,
                    eventos_de_congestionamento: Some(0),
                    ida_e_volta: None,
                },
            );
            subida.observar(
                agora,
                2,
                LeituraDaConexao {
                    bytes_enviados: total,
                    pacotes_enviados: total / 1200,
                    ..LeituraDaConexao::default()
                },
            );
        }
        assert_eq!(subida.estimativa(), CAMINHO_DO_SERVER_BPS);
        assert_eq!(subida.medida(), None);
    }

    #[test]
    fn uma_casa_de_fibra_nao_e_cortada_pelo_teto_da_estimativa() {
        // **O teto deixou de ser inalcançável no dia em que o piso demonstrado
        // entrou.** O doc dele dizia que «o número importa menos do que
        // parece», e a razão era boa: subir era 25% por janela cheia, e sair de
        // 2 Mbps para lá levava uns quinze segundos de tráfego real que só o
        // vídeo produzia. Agora uma janela que entregou 200 Mbps leva a
        // estimativa a 200 Mbps de uma vez, e o teto passou a cortar.
        //
        // Cinquenta megabits não descrevem mais uma máquina: uma fibra
        // doméstica de 500/250 tem cinco vezes isso de subida, e um VPS de
        // 1 Gbps, vinte. O teto continua sendo o que sempre foi — uma parede
        // contra número absurdo, e não uma política sobre o tamanho das casas.
        let mut sonda = SondaDaSubida::nova();
        let inicio = Instant::now();
        let cano = 200_000_000;
        let mut bytes = 0;
        for segundo in 1..=3 {
            bytes += bytes_em_um_segundo(cano);
            sonda.observar(inicio + Duration::from_secs(segundo), &leitura(bytes, 0, 0));
        }
        assert_eq!(
            sonda.estimativa(),
            cano,
            "uma casa de 200 Mbps foi contada como se tivesse {TETO_DA_SUBIDA_BPS}"
        );
    }

    #[test]
    fn a_ordem_do_arranque_e_medida_declarado_hipotese() {
        // A mesma ordem que `caminho_no_fio` já usa para o fio: *«a medida vence
        // o declarado»*. Aqui ela decide com que número o portão de admissão
        // nasce, e a única diferença é o fundo — no fio o fundo é zero, que
        // quer dizer «não medi»; no arranque o fundo é a hipótese, porque o
        // portão tem de decidir alguma coisa quando alguém aperta o botão.
        assert_eq!(
            caminho_do_arranque(Some(42_000_000), Some(9_000_000)),
            42_000_000,
            "o declarado venceu a medida"
        );
        assert_eq!(caminho_do_arranque(None, Some(9_000_000)), 9_000_000);
        assert_eq!(caminho_do_arranque(None, None), CAMINHO_DO_SERVER_BPS);
        // Zero declarado já era tratado como nada declarado; zero lembrado
        // segue a mesma regra, pelo mesmo motivo — não é uma medida, é a falta
        // de uma.
        assert_eq!(caminho_do_arranque(Some(0), None), CAMINHO_DO_SERVER_BPS);
    }

    #[test]
    fn a_sonda_que_lembra_a_medida_nao_recomeca_da_hipotese() {
        // **O tateio acontecia em todo arranque.** A sonda começa na hipótese e
        // sobe por evidência; sem memória, o servidor reaprende de manhã o que
        // mediu ontem à noite — e o portão de `d1c75bb`, que divide esse número
        // por N, recomeça recusando a partir do sétimo espectador.
        //
        // Gêmeo de `seele_core::caminho::Sonda::partindo_de`, e com a mesma
        // ressalva escrita lá: memória é de onde partir, não uma borda
        // encontrada — `limite_bps` continua vazio, ou a histerese de ontem
        // impediria a sonda de descobrir que o cano cresceu.
        let sonda = SondaDaSubida::partindo_de(42_000_000);
        assert_eq!(sonda.estimativa(), 42_000_000);

        // **Grampeado na faixa que a escada admite**, nos dois sentidos:
        // memória não autoriza começar fora dela. Um banco adulterado, ou uma
        // constante que mudou entre versões, não pode pôr a sonda num valor que
        // ela própria nunca alcançaria.
        assert_eq!(
            SondaDaSubida::partindo_de(u32::MAX).estimativa(),
            TETO_DA_SUBIDA_BPS,
            "uma memória absurda pôs a sonda acima do que a escada alcança"
        );
        assert_eq!(
            SondaDaSubida::partindo_de(1).estimativa(),
            PISO_DA_SUBIDA_BPS,
            "uma memória minúscula pôs a sonda abaixo do piso que o vídeo exige"
        );
    }

    #[test]
    fn a_subida_que_lembra_ja_nasce_medida() {
        // Uma medida lembrada **é** uma medida, e não a hipótese: ela tem de
        // atravessar para o portão e para o fio no primeiro segundo, sem
        // esperar uma janela nova a confirmar. O contrário — nascer com o número
        // certo e mentir «não medi» até alguém encher o cano — seria guardar o
        // número e não usá-lo, que é o defeito que esta onda inteira conserta.
        let subida = Subida::partindo_de(42_000_000);
        assert_eq!(subida.medida(), Some(42_000_000));
        assert_eq!(Subida::nova().medida(), None, "a hipótese virou medida");
    }

    #[test]
    fn a_conversa_que_enche_o_cano_ensina_a_subida_antes_da_primeira_tela() {
        // **O tateio de catorze segundos no começo de toda transmissão.**
        //
        // A sonda só aprendia por uma evidência: o vídeo ter gastado
        // `OCUPACAO_MINIMA` do que o teto lhe permitia. Sem transmissão,
        // `permitido_bps` é zero, toda janela é descartada, e a primeira tela
        // de uma call abre na hipótese de 2 Mbps — subindo 25% por janela até
        // alcançar o cano, com o portão recusando espectador durante a subida.
        //
        // Existe uma segunda evidência, e ela é mais forte que a primeira: **se
        // o cano entregou mais bits do que a estimativa dizia caber, o cano é
        // pelo menos esse tamanho.** Não é palpite nem passo cego — é o que a
        // máquina comprovadamente empurrou. Dez pessoas conversando são 6,5
        // Mbps saindo daqui, e uma estimativa de 2 Mbps que os vê passar está
        // errada, com a própria janela como prova.
        let mut sonda = SondaDaSubida::nova();
        let inicio = Instant::now();
        let voz_bps = 8_000_000;
        let mut bytes = 0;
        for segundo in 1..=3 {
            bytes += bytes_em_um_segundo(voz_bps);
            // `permitido` zero: ninguém está transmitindo tela nenhuma.
            sonda.observar(inicio + Duration::from_secs(segundo), &leitura(bytes, 0, 0));
        }
        assert_eq!(
            sonda.estimativa(),
            voz_bps,
            "o cano carregou 8 Mbps sem reclamar e a estimativa ficou na hipótese: \
             a primeira tela desta call vai abrir tateando"
        );
    }

    #[test]
    fn o_cano_que_reclama_nao_levanta_a_subida_por_mais_que_entregue() {
        // **A metade que protege a voz, e a razão de ela ser mais dura que o
        // «doeu» das outras janelas.**
        //
        // O `doeu` desta sonda é perda ≥ `PERDA_QUE_DOI`, e só. Isso basta para
        // uma janela em que o **vídeo** encheu a própria licença: ali a
        // estimativa e o gasto são a mesma perna, e 60% dela continua sendo
        // 60% dela.
        //
        // A janela que esta onda passou a aceitar é outra coisa: o que a encheu
        // foi voz, e o teto do vídeo é 60% da estimativa **por cima** do que a
        // voz já gasta. Levantá-la a partir de um cano que já está reclamando
        // seria dar ao vídeo licença sobre bits que a voz está usando — e a
        // regra que não se negocia é que a voz nunca cede à tela (§3.2).
        //
        // Então esta janela exige silêncio de verdade: perda calma **e** nenhum
        // evento de congestionamento novo. `eventos_de_congestionamento` era
        // somado em `LeituraDaSubida` e não era lido por ninguém; passa a ser
        // lido aqui, que é onde ele decide algo.
        let mut sonda = SondaDaSubida::nova();
        let inicio = Instant::now();
        let mut bytes = 0;
        let mut eventos = 0;
        for segundo in 1..=3 {
            bytes += bytes_em_um_segundo(8_000_000);
            eventos += 1;
            sonda.observar(
                inicio + Duration::from_secs(segundo),
                &leitura_com_congestionamento(bytes, eventos, 0),
            );
        }
        assert_eq!(
            sonda.estimativa(),
            CAMINHO_DO_SERVER_BPS,
            "o cano reclamou e a estimativa subiu assim mesmo: o teto do vídeo \
             passa a cobrir bits que a voz está usando"
        );
    }

    /// **A hipótese tem de ser baixa o bastante para uma sala normal prová-la.**
    ///
    /// Num servidor sem ninguém compartilhando tela, `permitido_bps` é zero,
    /// `cheia` é falso, e a **única** porta para uma medida é o piso
    /// demonstrado — que exige `entregue_bps > antes`. Se
    /// [`CAMINHO_DO_SERVER_BPS`] nascer acima do que uma conversa comum empurra,
    /// essa porta não abre nunca: `mediu` fica falso, o fio não recebe medida
    /// nenhuma, o portão de admissão fica na suposição e o disco não tem o que
    /// lembrar para o arranque seguinte.
    ///
    /// **Aconteceu.** A v0.14.0 subiu a hipótese de 2 para 8 Mbps, e os dois
    /// testes de `tests/subida_no_arranque.rs` reprovaram com «o servidor
    /// continua sem medida nenhuma». Aqueles dois levam sete segundos e sobem
    /// quatro conexões QUIC de verdade; este roda em microssegundos e diz a
    /// mesma coisa, que é o que ele existe para fazer — o guarda que faltava
    /// entre mexer na constante e descobrir pela bateria.
    ///
    /// Os 6 Mbps são a ponta de baixo do que aqueles testes mediram numa sala de
    /// quatro pessoas conversando: 5 971 788 e 7 243 691 bps.
    #[test]
    fn a_hipotese_deixa_o_piso_demonstrado_disparar() {
        const CONVERSA_DE_QUATRO_BPS: u32 = 6_000_000;

        let mut sonda = SondaDaSubida::nova();
        let inicio = Instant::now();
        // Sem tela: `permitido` é zero, e é esse o caso que importa.
        sonda.observar(inicio, &leitura(0, 0, 0));
        let andou = sonda.observar(
            inicio + Duration::from_secs(1),
            &leitura(bytes_em_um_segundo(CONVERSA_DE_QUATRO_BPS), 0, 0),
        );

        assert!(
            andou.is_some(),
            "uma sala de quatro conversando empurrou {CONVERSA_DE_QUATRO_BPS} bps \
             por este cano e a estimativa não se moveu de {} bps: a hipótese \
             nasceu acima do que uma conversa demonstra, o piso demonstrado não \
             dispara, e este servidor nunca sai da suposição — nem para o fio, \
             nem para o portão, nem para o disco",
            CAMINHO_DO_SERVER_BPS
        );
    }

    #[test]
    fn encher_o_teto_sem_dor_levanta_a_subida() {
        // O caso que o relato de campo pedia: numa rede que aguenta, a
        // estimativa tem de sair da suposição em vez de ficar presa nela.
        let mut sonda = SondaDaSubida::nova();
        let inicio = Instant::now();
        let mut bytes = 0;
        for segundo in 1..=12 {
            let permitido =
                (u64::from(sonda.estimativa()) * u64::from(FRACAO_DO_CAMINHO) / 100) as u32;
            bytes += bytes_em_um_segundo(permitido);
            sonda.observar(
                inicio + Duration::from_secs(segundo),
                &leitura(bytes, 0, permitido),
            );
        }
        assert!(
            sonda.estimativa() > CAMINHO_DO_SERVER_BPS * 4,
            "doze janelas cheias e sem dor levaram a subida só a {} bps: a \
             estimativa não sai da suposição, e uma LAN continua tratada como \
             internet ruim",
            sonda.estimativa()
        );
    }

    #[test]
    fn a_dor_com_o_teto_cheio_fixa_a_subida_no_que_passou() {
        // Doer enchendo é a única leitura que dá um **número**: o cano acaba
        // onde a janela entregou. Um recuo por fator aqui chutaria.
        let mut sonda = SondaDaSubida::nova();
        let inicio = Instant::now();
        let permitido = 1_000_000;
        let entregue = 900_000;
        // **Perda de 20%**, e não sete pacotes soltos. A regra deixou de ser
        // «perdeu algum» e passou a ser fração — ver `PERDA_QUE_DOI`. Sete
        // pacotes em noventa e três são 7,5%, que hoje é a faixa que segura, e é
        // a mesma leitura que fazia a estimativa oscilar quando ela contava.
        let saidos = bytes_em_um_segundo(entregue) / 1200;
        sonda.observar(inicio, &leitura(0, 0, permitido));
        let novo = sonda.observar(
            inicio + Duration::from_secs(1),
            &leitura(bytes_em_um_segundo(entregue), saidos / 5, permitido),
        );
        assert_eq!(
            novo,
            Some(entregue),
            "doeu com o teto cheio e a subida não virou o que a janela de fato \
             carregou"
        );
    }

    #[test]
    fn a_subida_nunca_cai_abaixo_do_que_o_piso_do_video_exige() {
        // Abaixo daqui quem responde é o `None` de `teto_do_hospedeiro`, que é
        // uma resposta com motivo. Uma estimativa cada vez menor seria o produto
        // desistindo em silêncio.
        let mut sonda = SondaDaSubida::nova();
        let inicio = Instant::now();
        let mut bytes = 0;
        let mut perdidos = 0;
        for segundo in 1..=40 {
            perdidos += 3;
            bytes += bytes_em_um_segundo(10_000);
            sonda.observar(
                inicio + Duration::from_secs(segundo),
                &leitura(bytes, perdidos, 1_000_000),
            );
        }
        assert!(
            sonda.estimativa() >= PISO_DA_SUBIDA_BPS,
            "a subida caiu a {} bps, abaixo do piso de {}",
            sonda.estimativa(),
            PISO_DA_SUBIDA_BPS
        );
        assert!(
            teto_do_hospedeiro(sonda.estimativa(), 1).is_some(),
            "a subida caiu tanto que o teto do hospedeiro virou `None` por \
             aritmética, e não por decisão"
        );
    }

    #[test]
    fn antes_da_janela_fechar_a_sonda_nao_responde() {
        // Ler mais vezes que o necessário é barato; **mover** a estimativa antes
        // da janela fechar mediria rajada de codificador em vez de caminho.
        let mut sonda = SondaDaSubida::nova();
        let inicio = Instant::now();
        sonda.observar(inicio, &leitura(0, 0, 1_000_000));
        for centesimo in 1..=9 {
            assert_eq!(
                sonda.observar(
                    inicio + Duration::from_millis(centesimo * 100),
                    &leitura(bytes_em_um_segundo(900_000), 0, 1_000_000)
                ),
                None,
                "a sonda respondeu antes de a janela de {JANELA_DA_SUBIDA:?} fechar"
            );
        }
    }

    use super::*;

    #[test]
    fn o_teto_do_hospedeiro_e_dividido_pelos_espectadores() {
        // A primeira linha do min do §5.1, e a razão inteira desta onda: com o
        // servidor encaminhando, a subida que estoura é a dele.
        assert_eq!(teto_do_hospedeiro(2_000_000, 1), Some(1_200_000));
        assert_eq!(teto_do_hospedeiro(2_000_000, 4), Some(300_000));
        // Zero espectador conta como um: quem entrar daqui a um segundo assiste
        // à mesma transmissão.
        assert_eq!(
            teto_do_hospedeiro(2_000_000, 0),
            teto_do_hospedeiro(2_000_000, 1)
        );
    }

    #[test]
    fn a_hipotese_admite_aqui_dentro_e_nao_atravessa_o_fio() {
        // As duas respostas à mesma pergunta, e elas **têm** de discordar. Sem
        // número declarado, a admissão daqui cai na hipótese das provas — que
        // erra para o lado de encerrar cedo — e o fio leva zero, que pelo §5.1
        // quer dizer «não medi» e faz o termo sumir do `min` do outro lado.
        // Mandar a hipótese seria prometer 2000 kbps que ninguém conferiu.
        assert_eq!(caminho_do_server(None), CAMINHO_DO_SERVER_BPS);
        assert_eq!(caminho_no_fio(None, None), 0);
    }

    #[test]
    fn o_que_o_operador_declara_vale_nos_dois_lugares() {
        // Declarado, as duas contas partem do mesmo número — que é a regra 2 do
        // §3.2: nada de um segundo medidor discordando do primeiro.
        assert_eq!(caminho_do_server(Some(50_000_000)), 50_000_000);
        assert_eq!(caminho_no_fio(Some(50_000_000), None), 50_000_000);
    }

    #[test]
    fn zero_declarado_e_um_campo_em_branco_e_nao_um_pedido_para_desligar() {
        // Um caminho de zero bit por segundo pararia toda transmissão deste
        // servidor, e no fio ele já quer dizer «não medi». Ler os dois como
        // ausência é o que impede uma configuração meio preenchida de desligar
        // o recurso em silêncio.
        assert_eq!(caminho_do_server(Some(0)), CAMINHO_DO_SERVER_BPS);
        assert_eq!(caminho_no_fio(Some(0), None), 0);
    }

    #[test]
    fn a_medida_vence_o_que_o_operador_declarou() {
        // Precedência, e ela tem um lado certo: o operador declara de memória e
        // a medida vem do cano. Quando as duas existem, a que foi conferida
        // manda — e é a única forma de um número errado no arquivo de
        // configuração deixar de estrangular a tela para sempre.
        assert_eq!(
            caminho_no_fio(Some(2_000_000), Some(40_000_000)),
            40_000_000
        );
        // E sem medida, o declarado continua valendo: ele é melhor que nada.
        assert_eq!(caminho_no_fio(Some(2_000_000), None), 2_000_000);
    }

    #[test]
    fn a_suposicao_nunca_atravessa_o_fio() {
        // A regra que o doc de `caminho_no_fio` escreve: posta no fio, a
        // hipótese vira uma promessa de banda que ninguém conferiu. Uma sonda
        // recém-criada tem estimativa — a suposição — e **não** tem medida.
        let subida = Subida::nova();
        assert_eq!(subida.estimativa(), CAMINHO_DO_SERVER_BPS);
        assert_eq!(subida.medida(), None, "a suposição vazou para o fio");
        assert_eq!(caminho_no_fio(None, subida.medida()), 0);
    }

    #[test]
    fn abaixo_do_piso_nao_ha_teto_baixo_ha_parada() {
        // §2: «se o encoder não sustenta nem o piso, o compartilhamento para,
        // com motivo enumerado». Um teto de 170 kbps devolvido como número
        // faria o produto prometer uma imagem que não existe.
        assert_eq!(teto_do_hospedeiro(2_000_000, 6), Some(PISO_DE_BANDA_BPS));
        assert_eq!(teto_do_hospedeiro(2_000_000, 7), None);
    }

    #[test]
    fn o_teto_nao_da_a_volta_numa_casa_de_fibra() {
        // `caminho × 60` estoura `u32` a partir de uns 71 Mbit/s. Feito em
        // `u32` isto devolveria um teto minúsculo, e só na casa boa.
        assert_eq!(teto_do_hospedeiro(900_000_000, 1), Some(540_000_000));
    }
}

#[cfg(test)]
mod a_sonda_em_lan {
    use super::{
        LeituraDaConexao, Subida, CAMINHO_DO_SERVER_BPS, JANELA_DA_SUBIDA, TETO_DA_SUBIDA_BPS,
    };
    use std::time::Instant;

    /// Numa LAN a sonda tem de **subir**, e a pergunta é se ela sobe.
    ///
    /// O sintoma relatado em campo: áudio perfeito e vídeo muito pixelado entre
    /// duas máquinas na mesma rede. A suspeita é que a perna do anfitrião fica
    /// travada na suposição de 2 Mbps — que dá teto de 1,2 Mbps, e 1,2 Mbps para
    /// jogo em 720p é exatamente «pixelado».
    ///
    /// Este teste encena o caso: uma pessoa assistindo, e janelas que entregam
    /// o que a estimativa permitiu, sem perda e sem congestionamento. É a LAN.
    #[test]
    fn com_uma_pessoa_assistindo_e_sem_dor_a_estimativa_sobe() {
        let inicio = Instant::now();
        let mut subida = Subida::nova();
        subida.assistindo(1);

        assert_eq!(
            subida.estimativa(),
            CAMINHO_DO_SERVER_BPS,
            "a sonda não parte da suposição"
        );

        let mut bytes = 0_u64;
        // Vinte segundos de transmissão saudável.
        for volta in 1..=20_u32 {
            // O que a estimativa de agora permite, entregue inteiro: é o que a
            // LAN faz. Oito bits por byte, uma janela de um segundo.
            let permitido = subida.estimativa() / 100 * super::FRACAO_DO_CAMINHO;
            bytes += u64::from(permitido) / 8;
            subida.observar(
                inicio + JANELA_DA_SUBIDA * volta,
                1,
                LeituraDaConexao {
                    bytes_enviados: bytes,
                    pacotes_perdidos: Some(0),
                    pacotes_enviados: bytes / 1200,
                    eventos_de_congestionamento: Some(0),
                    ida_e_volta: Some(std::time::Duration::from_millis(40)),
                },
            );
        }

        assert!(
            subida.estimativa() > CAMINHO_DO_SERVER_BPS * 4,
            "em vinte segundos de LAN sem dor a estimativa saiu de {} e chegou só a {} — \
             a perna do anfitrião está travada na suposição, e é ela que trava o vídeo",
            CAMINHO_DO_SERVER_BPS,
            subida.estimativa()
        );
        assert!(subida.estimativa() <= TETO_DA_SUBIDA_BPS);
        assert!(
            subida.medida().is_some(),
            "a estimativa andou e a medida continuou sendo `None`, então nada disso \
             atravessa o fio e o cliente segue com a suposição"
        );
    }
}
