//! O ponto de encontro do degrau 4 do ADR 0022.
//!
//! Ele apresenta duas máquinas atrás de NAT uma à outra e sai do caminho. O
//! áudio e o texto **nunca** passam por aqui: quando este processo já não
//! importa mais é que a conversa começa.
//!
//! # O que ele é
//!
//! Um laço que recebe um datagrama e responde. A decisão sobre `ONDE` e `LEVE`
//! é [`seele_proto::encontro::responder`], uma função sem estado: o que sai
//! depende só do que entrou. `MORO` e `QUEM` são as duas linhas que passam pelo
//! quarto; `MORO2` e `QUEM2`, as do ENC/2, passam pelo quarto assinado
//! ([`assinado`]). Os dois quartos e o limite por prefixo ([`taxa`]) são o
//! único estado deste processo (a seção abaixo diz o que ele guarda). Não tem
//! banco, não tem arquivo, não tem sessão; reiniciá-lo no meio de uma
//! apresentação custa uma repetição de 96 bytes (384 no ENC/2), e esvazia os
//! quartos.
//!
//! # As duas versões, ao mesmo tempo
//!
//! A magia separa as duas (`SEELE-ENC/1` e `SEELE-ENC/2`, ADR 0062), e o
//! tamanho também: 96 bytes numa, 384 na outra, pedido e resposta. Quem está
//! na 0.15 fala a versão 1 e não muda nada. A sala pessoal registra pela
//! versão 2, assinada pela chave da pessoa, e quem liga pelo código pergunta
//! pela versão 2.
//!
//! # O ponto novo (alcance e conta)
//!
//! Por cima do ENC/3, e sem mudar nada que um app de antes leia (as linhas a
//! mais de `seele_proto::encontro::linhas`): o `RELAY` que o `ATENDE` de quem
//! hospeda diz vai no `AQUI` de quem liga pelo app; a `CHAVE` da sala vai no
//! `AQUI` do `QUEM3`; a consulta do aceite da ponte passa selada
//! ([`consultas`]); e a linha do aparelho no `MORO3` decide qual aparelho da
//! mesma pessoa recebe as ligações ([`assinado::QuartoAssinado::morar_com_aparelho`]).
//! `docs/ponto-de-encontro.md` tem o roteiro de publicação.
//!
//! É de propósito que ele seja assim tão pequeno. O ADR 0022 aceita este degrau
//! com a condição de o ponto de encontro ser **trocável** — quem hospeda aponta
//! para o seu, e o endereço vai no `seele://`. Um serviço difícil de subir
//! transformaria essa condição numa frase educada que ninguém exerce.
//!
//! # O que ele aprende, e o que ele guarda
//!
//! Aprende **metadado**: que endereço falou com que endereço, e quando. É o
//! custo que o ADR 0022 nomeia em voz alta, e é real.
//!
//! Guarda **o quarto**, um mapa de marca (os 16 primeiros dos 64 caracteres da
//! impressão digital do servidor, e uma letra) para o endereço em que o
//! anfitrião disse morar. Fica em memória, com teto de 4096 marcas. Uma entrada
//! vale 60 segundos desde o último `MORO`: vencida, deixa de responder ao
//! `QUEM`, e continua na memória até o quarto encher e chegar uma marca nova
//! (`Quarto::morar`, que só então varre o que venceu), um `MORO` novo da mesma
//! marca a substituir, ou o processo reiniciar.
//!
//! Guarda também **o quarto assinado** do ENC/2: a marca de cada sala, o
//! endereço, a chave, o maior carimbo e até duas dicas de rede local, com teto
//! de 16 384 marcas e 128 vivas por prefixo; **o limite por prefixo**, dois
//! baldes por `/32` ou `/64` que fez um pedido do ENC/2 nos últimos segundos; e
//! **o segredo dos cookies** do `MORO2` ([`cookie`]), sorteado na subida. Nada
//! vai a disco, e reiniciar o processo esvazia os três e sorteia outro segredo.
//!
//! **O relógio de parede passa a importar.** O carimbo do `MORO2` é conferido
//! contra ele, com tolerância de 300 s: uma máquina com o relógio torto recusa
//! o registro de toda sala, e cada pessoa lê no `seele.log` que o relógio dela
//! difere do do ponto.
//!
//! Por padrão nem imprime: o registro de quem falou com quem é justamente a
//! coisa que este projeto não quer que exista, e um log ligado por padrão seria
//! criá-la por conveniência de quem depura. `--barulhento` existe para quem
//! estiver investigando um problema, e diz na cara o que passa a escrever.
//!
//! # Duas famílias, dois sockets
//!
//! Sem `socket2` e sem confiar no `IPV6_V6ONLY`, cujo padrão muda de sistema
//! para sistema — o degrau 2 deste mesmo ADR mediu isso e apanhou. Um socket
//! IPv4 e um IPv6, cada um numa linha de execução, é a versão que funciona
//! igual no Linux, no BSD e no Windows sem dependência nenhuma.

pub mod assinado;
pub mod chamadas;
pub mod consultas;
pub mod cookie;
pub mod enc3;
pub mod sinal;
pub mod stun;
pub mod taxa;

use std::collections::HashMap;
use std::io;
use std::net::{SocketAddr, UdpSocket};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use seele_proto::encontro::aceite::{self, PedidoDoAceite};
use seele_proto::encontro::aparelho::{self as aparelho_do_fio, Outro};
use seele_proto::encontro::linhas;
use seele_proto::encontro::{
    alcancavel, analisar, analisar2, analisar3, aqui, e_marca_de_sala, responder_em, resposta2,
    resposta3, Marca, Moro2, Motivo, Pedido, Pedido2, Pedido3, Resposta, Resposta2, Resposta3,
    Vizinhanca, MAGIA3, TAMANHO2,
};

/// O que aconteceu com um datagrama.
///
/// Existe para o teste poder afirmar as duas coisas que importam: que um pedido
/// legítimo foi atendido, e que o resto foi **calado** — nunca respondido "não".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Movimento {
    /// Alguém foi apresentado a alguém.
    Levado {
        /// De onde veio o pedido.
        de: SocketAddr,
        /// Para onde o aviso foi.
        para: SocketAddr,
    },
    /// O datagrama não era deste protocolo, ou pedia o que não se faz.
    ///
    /// A resposta é o silêncio, e não uma recusa: um refletor que responde a
    /// tudo é útil para quem estiver medindo o que ele responde.
    Calado {
        /// De onde veio.
        de: SocketAddr,
    },
}

/// Por quanto tempo um endereço registrado com `MORO` continua valendo.
///
/// Quatro vezes o intervalo de reavivamento do anfitrião, que é de quinze
/// segundos. Três pacotes perdidos seguidos não podem apagar quem está no ar; um
/// servidor que fechou não pode continuar sendo apontado por minutos.
const PRAZO_DO_QUARTO: Duration = Duration::from_secs(60);

/// Quantas marcas cabem no quarto ao mesmo tempo.
///
/// **É um teto de memória, e ele existe porque escrever aqui é de graça.**
/// Qualquer um manda `MORO` com a marca que inventar, e sem teto isso é um jeito
/// de encher a RAM de quem opera o serviço com 96 bytes por vez. Cheio, o quarto
/// primeiro varre o que venceu; se ainda estiver cheio, recusa a marca nova em
/// silêncio — quem está dentro já está no ar, e derrubar quem funciona para
/// caber quem acabou de chegar é a troca errada.
const MARCAS_NO_QUARTO: usize = 4096;

/// De quanto em quanto tempo, no máximo, o laço olha as chamadas vencidas.
const VOLTA_DA_VARREDURA: Duration = Duration::from_millis(250);

/// Onde cada marca disse que mora, e desde quando.
///
/// **A memória deste processo, e o ADR 0022 a recusava.** A revisão de
/// 03/09/2026 está escrita no cabeçalho de `seele_proto::encontro`, com o que
/// ela custa. O resumo do que vive aqui: um mapa dos 16 primeiros caracteres da
/// impressão digital (e uma letra) para um endereço, em RAM, com prazo. Nunca em
/// disco. Nunca no `--barulhento`. Ao lado dele moram o quarto assinado do
/// ENC/2 ([`assinado`], ADR 0062) e o limite por prefixo ([`taxa`]), com as
/// mesmas regras: em memória, e nunca escritos.
///
/// `Mutex` e não `RwLock`: as duas famílias são duas linhas de execução e cada
/// datagrama toca o mapa uma vez, então não há leitura concorrente longa a
/// proteger. Um `RwLock` aqui seria complexidade paga por nada.
#[derive(Debug, Default)]
pub struct Quarto {
    moradores: Mutex<HashMap<String, (SocketAddr, Instant)>>,
    /// O quarto do ENC/2, onde só a chave da sala registra. Separado deste de
    /// propósito: ver [`assinado`].
    assinados: assinado::QuartoAssinado,
    /// O limite por prefixo, só do ENC/2: ver [`taxa`].
    taxa: taxa::Taxa,
    /// O segredo dos cookies do `MORO2`, sorteado na subida: ver [`cookie`].
    /// Um só para as duas famílias, como o resto do quarto.
    cookies: cookie::Cookies,
    /// O quarto assinado do ENC/3 (as salas da 0.17): separado do ENC/2, para
    /// uma 0.16 não achar uma sala da 0.17 ([`enc3`]).
    assinados3: assinado::QuartoAssinado,
    /// O quarto livre do ENC/3 (os servidores guardados da 0.17).
    livres3: enc3::QuartoLivre,
    /// As chamadas que esperam `ATENDE`.
    chamadas: enc3::Chamadas,
    /// As consultas do aceite da ponte que esperam `DECIDE` ([`consultas`]).
    consultas: consultas::Consultas,
    /// Os sockets das escutas que dividem este quarto: o `CHAMADO` sai pelo da
    /// família da escuta do anfitrião, venha a chamada de onde vier.
    sockets: Mutex<Vec<Arc<UdpSocket>>>,
}

impl Quarto {
    /// Um quarto vazio.
    #[must_use]
    pub fn novo() -> Self {
        Self::default()
    }

    /// Registra que esta marca mora neste endereço, ou recusa em silêncio.
    ///
    /// **Quem escreveu primeiro fica, enquanto o prazo não vencer.** É a defesa
    /// contra tomar o lugar de alguém, e ela não é autenticação — este serviço
    /// não tem chave nenhuma para conferir. Ver o cabeçalho de
    /// `seele_proto::encontro`: o anfitrião reavive o dele a cada quinze
    /// segundos, então o lugar dele só está livre quando ele está fora do ar
    /// há mais que o prazo, quando ele não se registra neste ponto, e logo
    /// depois de este processo reiniciar, até o próximo registro dele. **A
    /// exceção é a marca da escuta de um anfitrião 0.15.0**: ele nunca a
    /// registra, e ela está sempre livre para quem chegar primeiro.
    ///
    /// O próprio morador **pode** se mudar: é do mesmo endereço que ele reavive,
    /// e é para o endereço novo que ele escreve quando o NAT lhe deu outro.
    fn morar(&self, marca: &str, onde: SocketAddr) {
        let Ok(mut moradores) = self.moradores.lock() else {
            return;
        };
        let agora = Instant::now();

        match moradores.get(marca) {
            // Quem já mora aqui reavive, e pode ter mudado de endereço.
            Some((antigo, _)) if antigo.ip() == onde.ip() => {}
            // Outro endereço, e o prazo do morador ainda não venceu: fica quem
            // estava. O IP e não o socket inteiro, porque a porta é justamente
            // o que muda — comparar o socket faria todo remapeamento de NAT
            // parecer um impostor.
            Some((_, desde)) if agora.duration_since(*desde) < PRAZO_DO_QUARTO => return,
            Some(_) | None => {}
        }

        if moradores.len() >= MARCAS_NO_QUARTO && !moradores.contains_key(marca) {
            moradores.retain(|_, (_, desde)| agora.duration_since(*desde) < PRAZO_DO_QUARTO);
            if moradores.len() >= MARCAS_NO_QUARTO {
                return;
            }
        }
        moradores.insert(marca.to_owned(), (onde, agora));
    }

    /// Onde esta marca mora, se ela morar em algum lugar e o prazo não venceu.
    fn onde_mora(&self, marca: &str) -> Option<SocketAddr> {
        let moradores = self.moradores.lock().ok()?;
        let (onde, desde) = moradores.get(marca)?;
        (Instant::now().duration_since(*desde) < PRAZO_DO_QUARTO).then_some(*onde)
    }

    /// Quantas marcas moram aqui agora. Para o teste, e para nada mais.
    #[must_use]
    pub fn quantos(&self) -> usize {
        self.moradores.lock().map_or(0, |m| m.len())
    }

    /// O quarto assinado do ENC/2, que este quarto divide com quem divide ele.
    #[must_use]
    pub fn assinados(&self) -> &assinado::QuartoAssinado {
        &self.assinados
    }

    /// As chamadas do ENC/3 que esperam `ATENDE`.
    #[must_use]
    pub fn chamadas(&self) -> &enc3::Chamadas {
        &self.chamadas
    }

    /// As consultas do aceite da ponte que esperam `DECIDE`.
    #[must_use]
    pub fn consultas(&self) -> &consultas::Consultas {
        &self.consultas
    }

    /// Anota o socket de uma escuta, para o `CHAMADO` poder sair por ele.
    fn anotar(&self, socket: &Arc<UdpSocket>) {
        self.sockets
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(Arc::clone(socket));
    }

    /// Manda um datagrama pelo socket da família do destino. Sem socket
    /// daquela família, nada sai: a chamada termina em `CALADO`.
    fn enviar(&self, destino: SocketAddr, datagrama: &[u8]) {
        let sockets = self
            .sockets
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let da_familia = sockets.iter().find(|socket| {
            socket
                .local_addr()
                .is_ok_and(|local| local.is_ipv6() == destino.is_ipv6())
        });
        if let Some(socket) = da_familia {
            let _ = socket.send_to(datagrama, destino);
        }
    }
}

/// Um ponto de encontro escutando numa porta.
#[derive(Debug)]
pub struct Ponto {
    socket: Arc<UdpSocket>,
    vizinhanca: Vizinhanca,
    barulhento: bool,
    /// Compartilhado entre as duas famílias: um anfitrião registra por uma e
    /// quem procura pode perguntar pela outra.
    quarto: Arc<Quarto>,
}

/// O relógio de parede, em segundos Unix: o carimbo do `MORO2` é conferido
/// contra ele, e é ele que vai na `RECUSA`. Um relógio antes de 1970 vale zero,
/// e todo carimbo é recusado pelo relógio, que é o que se quer dizer.
pub(crate) fn agora_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |desde| desde.as_secs())
}

/// Liga o socket, dizendo ao sistema qual família ele atende.
///
/// # Por que não é `UdpSocket::bind`
///
/// Este processo abre **uma escuta por família**, e para isso o socket IPv6
/// precisa ser exclusivamente IPv6. Não dizer isso não deixa a decisão em
/// aberto: o Linux resolve por conta própria e faz o socket de pilha dupla, que
/// tenta cobrir IPv4 também, colide com o IPv4 que já subiu, e falha com
/// `Address already in use`.
///
/// O efeito é pior que uma falha barulhenta, porque o serviço **continua de
/// pé**: sobra só IPv4, o `systemctl status` diz `active (running)`, e quem
/// hospeda por IPv6 nunca é apresentado a ninguém. Foi assim que apareceu, numa
/// VPS de verdade, com o log dizendo exatamente isso e ninguém lendo o log.
///
/// A `std` não tem como marcar `IPV6_V6ONLY`, e é só para isso que o `socket2`
/// entra aqui.
fn ligar(escuta: SocketAddr) -> io::Result<UdpSocket> {
    let dominio = if escuta.is_ipv6() {
        socket2::Domain::IPV6
    } else {
        socket2::Domain::IPV4
    };
    let socket = socket2::Socket::new(dominio, socket2::Type::DGRAM, Some(socket2::Protocol::UDP))?;
    if escuta.is_ipv6() {
        socket.set_only_v6(true)?;
    }
    socket.bind(&escuta.into())?;
    Ok(socket.into())
}

impl Ponto {
    /// Abre a escuta.
    ///
    /// # Errors
    ///
    /// Falha se a porta já estiver em uso ou a família não existir nesta
    /// máquina — o caso comum de uma VPS sem IPv6.
    pub fn abrir(escuta: SocketAddr, vizinhanca: Vizinhanca) -> io::Result<Self> {
        Self::abrir_com_quarto(escuta, vizinhanca, Arc::new(Quarto::novo()))
    }

    /// O mesmo, dividindo o quarto com outra escuta.
    ///
    /// **As duas famílias têm de dividir**, ou um anfitrião que registrou por
    /// IPv4 fica invisível para quem pergunta por IPv6 — e a resposta seria o
    /// silêncio, que é indistinguível de «esse servidor não existe».
    ///
    /// # Errors
    ///
    /// O mesmo de [`Self::abrir`].
    pub fn abrir_com_quarto(
        escuta: SocketAddr,
        vizinhanca: Vizinhanca,
        quarto: Arc<Quarto>,
    ) -> io::Result<Self> {
        let socket = Arc::new(ligar(escuta)?);
        quarto.anotar(&socket);
        Ok(Self {
            socket,
            vizinhanca,
            barulhento: false,
            quarto,
        })
    }

    /// O quarto deste ponto, para quem quiser dividi-lo com outra escuta.
    #[must_use]
    pub fn quarto(&self) -> Arc<Quarto> {
        Arc::clone(&self.quarto)
    }

    /// Liga o registro de quem falou com quem.
    ///
    /// Desligado por padrão, e a assimetria é a decisão: este processo aprende
    /// metadado de qualquer jeito — está no caminho —, mas **escrevê-lo** é uma
    /// escolha, e a escolha padrão é não.
    #[must_use]
    pub fn barulhento(mut self, ligado: bool) -> Self {
        self.barulhento = ligado;
        self
    }

    /// Onde ele acabou escutando. Útil quando a porta pedida foi zero.
    ///
    /// # Errors
    ///
    /// Falha se o sistema não disser onde o socket ligou.
    pub fn endereco(&self) -> io::Result<SocketAddr> {
        self.socket.local_addr()
    }

    /// Recebe um datagrama e responde, se for o caso. O `MORO` fica no quarto; o
    /// resto não é guardado.
    ///
    /// # Errors
    ///
    /// Falha se a leitura do socket falhar. Um envio que falha **não** é erro
    /// daqui: o destino de um `LEVE` é escolhido por quem pediu, e uma rota que
    /// não existe é problema dele, não motivo para derrubar o serviço.
    pub fn atender(&self) -> io::Result<Movimento> {
        // **Um byte a mais** que o maior datagrama do protocolo. Num balde do
        // tamanho exato, o Linux e o macOS truncam sem erro, e o pedaço
        // truncado de um datagrama maior era analisado como um pedido (medido
        // no macOS em 08/10/2026: um `ONDE` com um byte a mais era respondido).
        // Com o byte a mais, todo datagrama maior que o ENC/2 chega com
        // `TAMANHO2 + 1` e não forma pedido nenhum, nas duas versões.
        let mut balde = [0_u8; TAMANHO2 + 1];
        let (lidos, de) = self.socket.recv_from(&mut balde)?;

        let recebido = balde.get(..lidos);
        if let Some(datagrama) = recebido.filter(|datagrama| stun::parece_stun(datagrama)) {
            return Ok(self.atender_stun(datagrama, de));
        }
        let resposta = match recebido {
            Some(datagrama)
                if datagrama.len() == TAMANHO2 && datagrama.starts_with(MAGIA3.as_bytes()) =>
            {
                self.atender3(datagrama, de)
            }
            Some(datagrama) if datagrama.len() == TAMANHO2 => self.atender2(datagrama, de),
            _ => self.atender1(recebido, de),
        };

        let Some(resposta) = resposta else {
            if self.barulhento {
                eprintln!("calado para {de} ({lidos} bytes)");
            }
            return Ok(Movimento::Calado { de });
        };

        if let Err(erro) = self.socket.send_to(&resposta.datagrama, resposta.destino) {
            // Não é fatal e não vira erro: quem pediu escolheu o destino.
            if self.barulhento {
                eprintln!("não deu para avisar {}: {erro}", resposta.destino);
            }
        } else if self.barulhento {
            eprintln!("apresentei {de} a {}", resposta.destino);
        }
        Ok(Movimento::Levado {
            de,
            para: resposta.destino,
        })
    }

    /// A versão 1: o quarto de `MORO` e `QUEM`, e a decisão sem estado de
    /// `ONDE` e `LEVE`. Igual ao que era antes do ENC/2.
    fn atender1(&self, recebido: Option<&[u8]>, de: SocketAddr) -> Option<Resposta> {
        // O quarto, antes da decisão sem estado. `MORO` registra e depois é
        // respondido como um `ONDE` qualquer, lá dentro; `QUEM` é a única linha
        // deste protocolo que a função livre não sabe responder, porque a
        // resposta dela não está no pedido — está aqui.
        //
        // **Nada disto é impresso, nem com `--barulhento`.** Aquela bandeira
        // liga o registro de quem falou com quem, que é metadado de passagem;
        // o quarto é metadado guardado, e escrevê-lo em disco seria fazer
        // justamente a coisa que o prazo existe para evitar.
        let do_quarto = recebido.and_then(analisar).and_then(|pedido| match pedido {
            Pedido::Moro { marca } => {
                self.quarto.morar(marca.texto(), de);
                None
            }
            Pedido::Quem { marca } => self.quarto.onde_mora(marca.texto()).map(|onde| Resposta {
                destino: de,
                datagrama: aqui(&marca, onde),
            }),
            Pedido::Onde { .. } | Pedido::Leve { .. } => None,
        });

        do_quarto
            .or_else(|| recebido.and_then(|recebido| responder_em(recebido, de, self.vizinhanca)))
    }

    /// A versão 2 (ADR 0062): o `MORO2` no quarto assinado e o `QUEM2` que
    /// sempre responde, sempre a quem pediu e com o tamanho do pedido.
    ///
    /// A ordem é a do custo. O limite por prefixo vem antes da assinatura, que
    /// é o que custa; a assinatura vem antes do relógio, para que só quem tem a
    /// chave ouça a hora do ponto. Uma assinatura que não confere é calada.
    ///
    /// **Nada disto é impresso, nem com `--barulhento`**, pelo motivo do quarto
    /// da versão 1: o registro é metadado guardado.
    fn atender2(&self, datagrama: &[u8], de: SocketAddr) -> Option<Resposta> {
        let resposta = match analisar2(datagrama)? {
            Pedido2::Moro2(moro) => self.registrar(&moro, de)?,
            Pedido2::Quem2 { marca } => self.responder_quem2(marca, de)?,
        };
        Some(Resposta {
            destino: de,
            datagrama: resposta2(&resposta),
        })
    }

    /// O `MORO2`, nesta ordem: o cookie, o limite, a assinatura, o quarto.
    ///
    /// **O cookie vem antes do limite** (D-enc-4): um `MORO2` sem ele, ou com
    /// um que não confere para este IP, ouve o `DESAFIO` e não gasta o balde de
    /// registro. Quem forja a origem não recebe o cookie do IP que forja, então
    /// não esvazia o balde de ninguém nem registra em nome de ninguém. O
    /// `DESAFIO` tem o tamanho do pedido e vai a quem pediu, como o `ONDE`.
    fn registrar(&self, moro: &Moro2, de: SocketAddr) -> Option<Resposta2> {
        let agora = agora_unix();
        let marca = moro.marca.clone();
        let cookie_valido = moro
            .cookie
            .is_some_and(|cookie| self.quarto.cookies.confere(de.ip(), &cookie, agora));
        if !cookie_valido {
            return Some(Resposta2::Desafio {
                marca,
                cookie: self.quarto.cookies.emitir(de.ip(), agora),
            });
        }
        match self
            .quarto
            .taxa
            .pedir(de.ip(), taxa::Classe::Registro, Instant::now())
        {
            taxa::Decisao::Recusa { dizer: false } => return None,
            taxa::Decisao::Recusa { dizer: true } => {
                return Some(Resposta2::Recusa {
                    marca,
                    motivo: Motivo::Taxa,
                    agora,
                })
            }
            taxa::Decisao::Passa => {}
        }
        if !assinado::conferir(moro) {
            return None;
        }
        Some(
            match self.quarto.assinados.morar(moro, de, Instant::now(), agora) {
                Ok(()) => Resposta2::Morou {
                    marca,
                    endereco: de,
                    cookie: self.quarto.cookies.emitir(de.ip(), agora),
                },
                Err(motivo) => Resposta2::Recusa {
                    marca,
                    motivo,
                    agora,
                },
            },
        )
    }

    /// O `QUEM2`: o limite de perguntas, e a resposta, que sempre vem dentro
    /// dele. Sem cookie: a pergunta não guarda nada, e o balde dela é outro.
    fn responder_quem2(&self, marca: Marca, de: SocketAddr) -> Option<Resposta2> {
        match self
            .quarto
            .taxa
            .pedir(de.ip(), taxa::Classe::Pergunta, Instant::now())
        {
            taxa::Decisao::Recusa { dizer: false } => None,
            taxa::Decisao::Recusa { dizer: true } => Some(Resposta2::Recusa {
                marca,
                motivo: Motivo::Taxa,
                agora: agora_unix(),
            }),
            taxa::Decisao::Passa => Some(
                match self.quarto.assinados.onde_mora(&marca, Instant::now()) {
                    Some((endereco, dicas)) => Resposta2::Aqui2 {
                        marca,
                        endereco,
                        dicas,
                    },
                    None => Resposta2::Ninguem { marca },
                },
            ),
        }
    }

    /// O STUN Binding ([`stun`]): o endereço visto, com o balde próprio.
    fn atender_stun(&self, datagrama: &[u8], de: SocketAddr) -> Movimento {
        let resposta = stun::responder(datagrama, de).filter(|_| {
            self.quarto
                .taxa
                .pedir(de.ip(), taxa::Classe::Stun, Instant::now())
                == taxa::Decisao::Passa
        });
        match resposta {
            Some(resposta) => {
                let _ = self.socket.send_to(&resposta, de);
                Movimento::Levado { de, para: de }
            }
            None => Movimento::Calado { de },
        }
    }

    /// A versão 3 ([`enc3`]): o registro e a pergunta da 0.17, e a chamada.
    ///
    /// **Nada disto é impresso, nem com `--barulhento`**, como no ENC/2.
    fn atender3(&self, datagrama: &[u8], de: SocketAddr) -> Option<Resposta> {
        if let Some(pedido) = aceite::analisar(datagrama) {
            return self.atender_aceite(pedido, de);
        }
        let agora = agora_unix();
        let resposta = match analisar3(datagrama)? {
            Pedido3::Moro3(moro) => {
                return Some(Resposta {
                    destino: de,
                    datagrama: self.registrar3(&moro, datagrama, de)?,
                })
            }
            Pedido3::Mora3 { marca, cookie } => self.registrar_livre(marca, cookie, de)?,
            Pedido3::Quem3 { marca } => {
                match self.taxa(de, taxa::Classe::Pergunta, &marca, agora)? {
                    Some(recusa) => recusa,
                    None => match enc3::onde_mora3(&self.quarto, &marca, Instant::now()) {
                        Some((endereco, dicas)) => {
                            return Some(Resposta {
                                destino: de,
                                datagrama: self.aqui_do_quem3(marca, endereco, dicas),
                            })
                        }
                        None => Resposta3::Ninguem { marca },
                    },
                }
            }
            Pedido3::Chama(chama) => {
                if let Some(recusa) =
                    self.taxa(de, taxa::Classe::Chamada, &chama.servidor, agora)?
                {
                    recusa
                } else {
                    let quem = enc3::QuemLiga::Udp {
                        socket: Arc::clone(&self.socket),
                        para: de,
                    };
                    match enc3::chamar(&self.quarto, &chama, Some(de), self.vizinhanca, quem, agora)
                    {
                        // A resposta vem pelo `ATENDE`, ou pelo `CALADO` da varredura.
                        Ok(_) => return None,
                        Err(caixa) => caixa.1,
                    }
                }
            }
            Pedido3::Atende(atende) => {
                // O `ATENDE` não ouve resposta: quem a ouve é quem ligou.
                if let Some((quem, resposta, impressao)) =
                    self.quarto.chamadas.atendida(&atende, de)
                {
                    let relays = self.relays_do_atende(datagrama);
                    quem.entregar_com_tudo(resposta, impressao, &relays);
                }
                return None;
            }
        };
        Some(Resposta {
            destino: de,
            datagrama: resposta3(&resposta),
        })
    }

    /// O balde do ENC/3: `None` cala, `Some(None)` passa, `Some(Some(recusa))`
    /// diz a recusa.
    fn taxa(
        &self,
        de: SocketAddr,
        classe: taxa::Classe,
        marca: &Marca,
        agora: u64,
    ) -> Option<Option<Resposta3>> {
        match self.quarto.taxa.pedir(de.ip(), classe, Instant::now()) {
            taxa::Decisao::Passa => Some(None),
            taxa::Decisao::Recusa { dizer: false } => None,
            taxa::Decisao::Recusa { dizer: true } => Some(Some(Resposta3::Recusa {
                marca: marca.clone(),
                motivo: Motivo::Taxa,
                agora,
            })),
        }
    }

    /// O `MORA3`: o cookie, o limite, e o quarto livre do ENC/3.
    fn registrar_livre(
        &self,
        marca: Marca,
        cookie: Option<[u8; seele_proto::encontro::BYTES_DO_COOKIE]>,
        de: SocketAddr,
    ) -> Option<Resposta3> {
        let agora = agora_unix();
        let cookie_valido =
            cookie.is_some_and(|cookie| self.quarto.cookies.confere(de.ip(), &cookie, agora));
        if !cookie_valido {
            return Some(Resposta3::Desafio {
                marca,
                cookie: self.quarto.cookies.emitir(de.ip(), agora),
            });
        }
        if let Some(recusa) = self.taxa(de, taxa::Classe::Registro, &marca, agora)? {
            return Some(recusa);
        }
        Some(
            match self.quarto.livres3.morar(marca.texto(), de, Instant::now()) {
                Ok(()) => Resposta3::Morou {
                    marca,
                    endereco: de,
                    cookie: self.quarto.cookies.emitir(de.ip(), agora),
                },
                Err(motivo) => Resposta3::Recusa {
                    marca,
                    motivo,
                    agora,
                },
            },
        )
    }

    /// O `MORO3`: as regras do `MORO2`, no quarto assinado do ENC/3, e a
    /// linha do aparelho, quando ela vem e confere
    /// ([`assinado::QuartoAssinado::morar_com_aparelho`]). O aparelho que
    /// perdeu a disputa ouve `OUTRO` no lugar do `MOROU`.
    fn registrar3(&self, moro: &Moro2, datagrama: &[u8], de: SocketAddr) -> Option<Vec<u8>> {
        let agora = agora_unix();
        let marca = moro.marca.clone();
        let cookie_valido = moro
            .cookie
            .is_some_and(|cookie| self.quarto.cookies.confere(de.ip(), &cookie, agora));
        if !cookie_valido {
            return Some(resposta3(&Resposta3::Desafio {
                marca,
                cookie: self.quarto.cookies.emitir(de.ip(), agora),
            }));
        }
        if let Some(recusa) = self.taxa(de, taxa::Classe::Registro, &marca, agora)? {
            return Some(resposta3(&recusa));
        }
        if !assinado::conferir3(moro) {
            return None;
        }
        let aparelho = aparelho_do_fio::aparelho(datagrama)
            .filter(|linha| assinado::conferir_aparelho(moro, linha))
            .map(|linha| linha.aparelho);
        Some(
            match self.quarto.assinados3.morar_com_aparelho(
                moro,
                aparelho.as_ref(),
                de,
                Instant::now(),
                agora,
            ) {
                Ok(assinado::Desfecho::Morou) => resposta3(&Resposta3::Morou {
                    marca,
                    endereco: de,
                    cookie: self.quarto.cookies.emitir(de.ip(), agora),
                }),
                Ok(assinado::Desfecho::Outro(ficou)) => aparelho_do_fio::outro(&Outro {
                    marca,
                    aparelho: ficou,
                    prova: aparelho_do_fio::prova(&moro.assinatura),
                }),
                Err(motivo) => resposta3(&Resposta3::Recusa {
                    marca,
                    motivo,
                    agora,
                }),
            },
        )
    }

    /// O `AQUI` de um `QUEM3`, com a chave da sala numa linha a mais quando a
    /// marca é de sala ([`linhas::com_chave`]): é com ela que quem liga sela a
    /// consulta do aceite. Um app de antes lê só a primeira linha.
    fn aqui_do_quem3(&self, marca: Marca, endereco: SocketAddr, dicas: Vec<SocketAddr>) -> Vec<u8> {
        let chave = e_marca_de_sala(&marca)
            .then(|| self.quarto.assinados3.chave_de(&marca, Instant::now()))
            .flatten();
        let aqui = resposta3(&Resposta3::Aqui {
            marca,
            endereco,
            dicas,
        });
        chave
            .and_then(|chave| linhas::com_chave(&aqui, &chave))
            .unwrap_or(aqui)
    }

    /// Os candidatos `relay` que o `ATENDE` diz, só os que a vizinhança deixa
    /// alcançar: na internet, um relay em rede privada faria quem liga bater
    /// dentro da própria casa.
    fn relays_do_atende(&self, datagrama: &[u8]) -> Vec<SocketAddr> {
        linhas::relays(datagrama)
            .into_iter()
            .filter(|relay| match self.vizinhanca {
                Vizinhanca::Internet => alcancavel(*relay),
                Vizinhanca::TambemAqui => true,
            })
            .collect()
    }

    /// O `CONSULTA` e o `DECIDE` ([`consultas`]).
    ///
    /// **Nada disto é impresso, nem com `--barulhento`**, como o resto do ENC/3.
    fn atender_aceite(&self, pedido: PedidoDoAceite, de: SocketAddr) -> Option<Resposta> {
        match pedido {
            PedidoDoAceite::Consulta(consulta) => {
                let agora = agora_unix();
                let resposta =
                    match self.taxa(de, taxa::Classe::Chamada, &consulta.escuta, agora)? {
                        Some(recusa) => recusa,
                        None => match consultas::consultar(
                            &self.quarto,
                            &consulta,
                            Arc::clone(&self.socket),
                            de,
                            agora,
                        ) {
                            // A resposta vem pelo `DECIDE`, ou pelo `CALADO` da varredura.
                            Ok(()) => return None,
                            Err(resposta) => resposta,
                        },
                    };
                Some(Resposta {
                    destino: de,
                    datagrama: resposta3(&resposta),
                })
            }
            PedidoDoAceite::Decide(decide) => {
                // O `DECIDE` não ouve resposta: quem a ouve é quem perguntou.
                if let Some((socket, para, datagrama)) = self.quarto.consultas.decidida(&decide, de)
                {
                    let _ = socket.send_to(&datagrama, para);
                }
                None
            }
        }
    }

    /// Atende para sempre.
    ///
    /// Só volta se a **leitura** falhar por um motivo que não é de um
    /// datagrama só ([`erro_de_um_datagrama`]): esses são calados, e o serviço
    /// segue. A leitura tem prazo curto, e a cada volta as chamadas do ENC/3
    /// vencidas ouvem `CALADO`.
    ///
    /// # Errors
    ///
    /// O erro de leitura que o fez parar.
    pub fn servir(&self) -> io::Result<std::convert::Infallible> {
        self.socket.set_read_timeout(Some(VOLTA_DA_VARREDURA))?;
        loop {
            self.quarto.chamadas.varrer(Instant::now());
            self.quarto.consultas.varrer(Instant::now());
            match self.atender() {
                Ok(_) => {}
                Err(erro)
                    if matches!(
                        erro.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) => {}
                Err(erro) if erro_de_um_datagrama(&erro) => {
                    if self.barulhento {
                        eprintln!("um datagrama não se leu, e foi calado: {erro}");
                    }
                }
                Err(erro) => return Err(erro),
            }
        }
    }
}

/// Se este erro de leitura é de um datagrama só, e não do socket.
///
/// No Windows, um datagrama maior que o balde dá erro na leitura
/// (`WSAEMSGSIZE`, 10040), e o «porta fechada» de um envio anterior também
/// (`WSAECONNRESET`, que a `std` lê como `ConnectionReset`). Com o `servir`
/// parando no primeiro, um ponto no Windows morria com o primeiro datagrama
/// grande ou com um ICMP qualquer (a revisão de 08/10/2026; não medido no
/// Windows). O 10040 é conferido em todo sistema: nos outros, os números de
/// erro são pequenos, e ele não colide com nenhum.
fn erro_de_um_datagrama(erro: &io::Error) -> bool {
    /// `WSAEMSGSIZE`: o datagrama não coube no balde.
    const WSAEMSGSIZE: i32 = 10040;
    erro.kind() == io::ErrorKind::ConnectionReset || erro.raw_os_error() == Some(WSAEMSGSIZE)
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::expect_used,
        clippy::unwrap_used,
        reason = "num teste, o pânico é o relatório"
    )]

    use super::*;

    #[test]
    fn as_duas_familias_cabem_na_mesma_porta() {
        // O defeito que deixou uma VPS de verdade servindo só IPv4.
        //
        // Este processo abre uma escuta por família. Sem marcar o socket IPv6
        // como exclusivo, o Linux decide por conta própria e o faz de pilha
        // dupla — ele tenta cobrir IPv4 também, colide com o IPv4 que já subiu,
        // e falha com `Address already in use`.
        //
        // O que torna isso caro é que o serviço **continua de pé**: sobra só
        // IPv4, `systemctl status` diz `active (running)`, e quem hospeda por
        // IPv6 nunca é apresentado a ninguém. O log dizia exatamente o que
        // aconteceu, e ninguém lê log de serviço que está «rodando».
        //
        // A porta é sorteada pelo sistema para o teste não brigar com o que
        // estiver na máquina — e é por isso que o IPv4 sobe primeiro e o IPv6
        // reusa a porta dele: essa é a ordem em que o defeito acontece.
        let quatro = ligar("0.0.0.0:0".parse().unwrap()).expect("IPv4 tem de subir");
        let porta = quatro.local_addr().unwrap().port();

        let seis = ligar(format!("[::]:{porta}").parse().unwrap());

        assert!(
            seis.is_ok(),
            "o IPv6 não subiu na mesma porta do IPv4: {:?}\n\
             É o socket IPv6 virando pilha dupla por conta do sistema, que é \
             exatamente o que `set_only_v6(true)` existe para impedir",
            seis.err()
        );

        // E o inverso, porque a ordem não pode ser o que segura a propriedade:
        // um dia alguém troca a ordem do laço, e o teste tem de continuar sendo
        // sobre a exclusividade e não sobre quem chegou antes.
        drop(quatro);
        drop(seis);

        let seis = ligar("[::]:0".parse().unwrap()).expect("IPv6 tem de subir");
        let porta = seis.local_addr().unwrap().port();
        assert!(
            ligar(format!("0.0.0.0:{porta}").parse().unwrap()).is_ok(),
            "o IPv4 não subiu na mesma porta do IPv6, então o IPv6 tomou as duas"
        );
    }
}

#[cfg(test)]
mod um_datagrama_so {
    use super::*;

    #[test]
    fn o_erro_de_um_datagrama_nao_para_o_servico() {
        // No Windows, um datagrama maior que o balde dá erro na leitura
        // (`WSAEMSGSIZE`, 10040), e o «porta fechada» de um envio anterior
        // também (`WSAECONNRESET`, que vira `ConnectionReset`). Os dois são de
        // um datagrama só. Com o `servir` parando na primeira leitura que
        // falhava, um ponto no Windows morria com o primeiro `QUEM2` de 384
        // bytes que chegasse a um balde menor, ou com um ICMP qualquer.
        assert!(erro_de_um_datagrama(&io::Error::from(
            io::ErrorKind::ConnectionReset
        )));
        assert!(erro_de_um_datagrama(&io::Error::from_raw_os_error(10040)));
        // E o resto continua parando: um socket que deixou de existir não
        // volta, e girar em volta dele seria um laço quente.
        assert!(!erro_de_um_datagrama(&io::Error::from(
            io::ErrorKind::NotConnected
        )));
        assert!(!erro_de_um_datagrama(&io::Error::from(
            io::ErrorKind::PermissionDenied
        )));
    }
}

#[cfg(test)]
mod o_quarto {
    #![allow(
        clippy::expect_used,
        clippy::unwrap_used,
        reason = "num teste, o pânico é o relatório"
    )]

    use super::*;
    use seele_proto::encontro::TAMANHO;

    fn em(porta: u16) -> SocketAddr {
        SocketAddr::from(([203, 0, 113, 7], porta))
    }

    #[test]
    fn quem_mora_muda_de_porta_e_continua_sendo_encontrado() {
        // **É a razão inteira de o quarto existir.** O mapeamento de NAT do
        // anfitrião nasce quando um pacote sai, e o roteador dá outro na
        // abertura seguinte. Sem isto o endereço guardado na lista de servidores
        // conhecidos morre no fechar, e a lista fica inútil para quem está atrás
        // de NAT — que foi exatamente o relato.
        let quarto = Quarto::novo();
        quarto.morar("abc123", em(40000));
        assert_eq!(quarto.onde_mora("abc123"), Some(em(40000)));

        // O mesmo anfitrião, outra porta. Ele é reconhecido pelo IP, e não pelo
        // socket inteiro: comparar a porta faria todo remapeamento parecer um
        // impostor, que é o oposto do que se quer.
        quarto.morar("abc123", em(51515));
        assert_eq!(
            quarto.onde_mora("abc123"),
            Some(em(51515)),
            "o anfitrião mudou de porta e o quarto ficou com a antiga — é o \
             defeito que ele existe para não ter"
        );
    }

    #[test]
    fn quem_escreveu_primeiro_fica_enquanto_estiver_no_ar() {
        // Qualquer um manda `MORO` com a marca de outro. Isto não é
        // autenticação — este serviço não tem chave nenhuma para conferir — e
        // não precisa ser: quem chega confere a impressão digital de qualquer
        // jeito (ADR 0003), então um endereço errado falha no aperto de mão.
        //
        // O que esta regra compra é que o impostor não consiga sequer isso
        // enquanto o dono estiver no ar.
        let quarto = Quarto::novo();
        quarto.morar("abc123", em(40000));

        let impostor = SocketAddr::from(([198, 51, 100, 66], 40000));
        quarto.morar("abc123", impostor);

        assert_eq!(
            quarto.onde_mora("abc123"),
            Some(em(40000)),
            "outro endereço tomou o lugar de quem estava no ar"
        );
    }

    #[test]
    fn uma_marca_que_ninguem_registrou_nao_tem_endereco() {
        // Calar, e nunca responder «não»: é a regra deste módulo inteiro, e
        // aqui ela também é correção — um endereço inventado mandaria quem
        // perguntou para o lugar errado.
        let quarto = Quarto::novo();
        assert_eq!(quarto.onde_mora("naovive"), None);
    }

    #[test]
    fn o_quarto_tem_teto_porque_escrever_nele_e_de_graca() {
        // Qualquer um manda `MORO` com a marca que inventar, e sem teto isso é
        // um jeito de encher a RAM de quem opera o serviço, 96 bytes por vez.
        let quarto = Quarto::novo();
        for i in 0..(MARCAS_NO_QUARTO + 500) {
            quarto.morar(&format!("m{i}"), em(40000));
        }
        assert!(
            quarto.quantos() <= MARCAS_NO_QUARTO,
            "o quarto passou do teto: {} marcas",
            quarto.quantos()
        );

        // E quem entrou primeiro continua lá: derrubar quem está no ar para
        // caber quem acabou de chegar é a troca errada.
        assert_eq!(
            quarto.onde_mora("m0"),
            Some(em(40000)),
            "encher o quarto expulsou quem já estava dentro"
        );
    }

    #[test]
    fn o_ponto_responde_quem_com_o_endereco_que_moro_registrou() {
        // As duas pontas do protocolo, pelo socket de verdade: um `MORO` de um
        // lado e um `QUEM` do outro, com o quarto dividido entre eles — que é
        // como as duas famílias funcionam.
        let ponto = Ponto::abrir(
            SocketAddr::from(([127, 0, 0, 1], 0)),
            Vizinhanca::TambemAqui,
        )
        .expect("a escuta tem que abrir");
        let onde = ponto.endereco().expect("o socket sabe onde ligou");

        let marca = seele_proto::encontro::Marca::nova("abc123").expect("é uma marca");

        let anfitriao = UdpSocket::bind(SocketAddr::from(([127, 0, 0, 1], 0))).unwrap();
        anfitriao
            .send_to(&seele_proto::encontro::moro(&marca), onde)
            .unwrap();
        ponto.atender().expect("o MORO tem que ser atendido");
        // O `MORO` responde como um `ONDE`: quem registra também aprende onde
        // está, e é isso que faz ele caber no pacote de reavivamento.
        let mut balde = [0_u8; TAMANHO];
        anfitriao
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        anfitriao.recv_from(&mut balde).expect("o MORO responde");

        let quem_procura = UdpSocket::bind(SocketAddr::from(([127, 0, 0, 1], 0))).unwrap();
        quem_procura
            .send_to(&seele_proto::encontro::quem(&marca), onde)
            .unwrap();
        ponto.atender().expect("o QUEM tem que ser atendido");

        let mut resposta = [0_u8; TAMANHO];
        quem_procura
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        quem_procura
            .recv_from(&mut resposta)
            .expect("quem pergunta por uma marca que mora aqui tem que ser respondido");

        let texto = String::from_utf8_lossy(&resposta);
        let esperado = anfitriao.local_addr().unwrap().to_string();
        assert!(
            texto.contains(&esperado),
            "a resposta tinha que trazer o endereço de quem registrou: {texto}"
        );
    }
}
