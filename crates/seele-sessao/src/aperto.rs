//! **O aperto de mão de quem entra**, como os dois clientes o decidem, num lugar
//! só.
//!
//! Depois do `Hello`, o servidor responde quadro a quadro: o desafio, e depois
//! dele a sessão, o anúncio de MODs (com as plataformas antes, no 12), uma
//! despedida, ou, numa sala pessoal, `Tocando`. O que cada quadro quer dizer
//! naquele ponto do aperto estava escrito duas vezes: no
//! `seele_core::client` (o `handshake` e o `concluir`), e no
//! `seele_web::ligacao`, que copiava a ordem do desktop. Agora as duas cascas
//! empurram cada quadro em [`Aperto::chegou`], e fazem o [`Passo`] que volta.
//!
//! # O que não mora aqui
//!
//! O transporte, os relógios e a chave. Quem lê e escreve quadros, quem conta
//! o prazo do aperto (e o do toque, que o [`Passo::Tocando`] solta), quem
//! espera a recusa dos MODs chegar e quem assina o desafio é cada casca: o
//! desktop com o `tokio` e o Ed25519 dele, a página com a WebTransport, o
//! `setTimeout` e a WebCrypto. A conferência de quem atende uma ligação pelo
//! código (`confere_codigo`) vem **antes** do `Hello`, e também não é daqui.
//!
//! O `Hello` também fica em cada casca: os campos dele são os mesmos nos dois,
//! mas o do desktop é preso pelo texto num teste do `client.rs` (o carimbo da
//! mínima), e cada um se apresenta com o nome dele.
//!
//! # As duas diferenças que ficaram
//!
//! Duas regras ainda são diferentes entre o app e a página, e esperam decisão
//! do dono; até lá, cada casca diz qual é ([`Casca`]), e o comportamento de
//! cada uma é o de antes da unificação. Estão em [`Casca`].

use seele_proto::control::{decode, ClientMessage, DisconnectReason, ServerMessage, NONCE_LEN};
use seele_proto::mods::{ModAnunciado, PlataformasDoMod};
use seele_proto::version::{confere_o_carimbo, VERSAO_MINIMA};

use crate::recusa::Recusa;
use crate::SessionInfo;

/// O prazo mais longo que uma sala pessoal pode anunciar no `Tocando`, em
/// segundos. Um prazo fora de `1..=PRAZO_MAXIMO_DO_TOQUE` é recusado: um
/// servidor que diz «espere 18 horas» não prende quem liga.
pub const PRAZO_MAXIMO_DO_TOQUE: u16 = 45;

/// Quem conduz o aperto: o app (`seele-core`) ou a página (`seele-web`).
///
/// Só existe pelas duas regras que ainda divergem, e que **não** foram
/// igualadas na unificação (pacote 4): cada casca segue a dela, como antes.
///
/// 1. **O quadro ilegível logo depois do `Tocando`.** A página o lê como
///    violação de protocolo (`Refused { Incompatible }`); o app, como qualquer
///    leitura que falhou no aperto (`Unreachable`).
/// 2. **O `Tocando` depois de os MODs serem aceitos.** A página o aceita (numa
///    ligação pelo código, com o prazo certo); o app só o aceita como a
///    primeira resposta depois da prova, e ali ele é violação.
///
/// Os comandos da sessão (`crate::comandos`, pacote 5) usam o mesmo tipo, para
/// as diferenças deles: cada uma está descrita na função que a recebe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Casca {
    /// O desktop: `seele_core::client`.
    App,
    /// O navegador: `seele_web::ligacao`.
    Pagina,
}

/// O que se sabe antes do `Hello`, e que o aperto lê.
#[derive(Debug, Clone)]
pub struct Pedido {
    /// Quem conduz: as duas regras que ainda divergem ([`Casca`]).
    pub casca: Casca,
    /// Se quem atende **provou** ser uma sala pessoal, com a apresentação dela
    /// conferida antes do `Hello` (ADR 0068): só então o `Tocando` é uma
    /// resposta legítima.
    ///
    /// Na página, é a ligação pelo código, e só ela. No app, é também a sala
    /// que atendeu um **endereço** e se apresentou (a decisão de 16/10, que a
    /// conformidade `ligar_pela_ponte.rs` prende): a página não tem esse
    /// caminho.
    pub sala_pessoal: bool,
    /// A impressão do servidor que esta conexão conferiu: o certificado, ou,
    /// numa ligação pelo código, a chave da sala. A prova amarra esta.
    pub impressao: [u8; 32],
    /// A impressão do certificado DTLS **desta** ponta, que a prova D5 leva.
    pub impressao_dtls_local: [u8; 32],
    /// O conjunto de MODs que esta máquina já aceitou neste servidor.
    pub aceito: Option<String>,
}

/// O anúncio de MODs que esta máquina não aceitou, com o que a tela de aceite
/// mostra.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModsPedidos {
    /// O que o servidor exige, como anunciou.
    pub mods: Vec<ModAnunciado>,
    /// A identidade do conjunto: o que se guarda ao aceitar.
    pub conjunto: String,
    /// Onde cada MOD roda, como o servidor 12 disse **logo antes** do anúncio.
    /// `None` com um servidor 11, que não manda o quadro.
    pub plataformas: Option<Vec<PlataformasDoMod>>,
}

/// **Por que o aperto acabou sem sessão**, na parte que só depende do que o
/// servidor disse (ou não disse).
///
/// Mais rico que a [`Recusa`], de propósito: o desktop guarda a razão inteira
/// da despedida e o anúncio com a `api` (o `seele_core::ConnectError`), e a
/// página serializa a [`Recusa`] ([`FalhaDoAperto::recusa`]), que é o que a FFI
/// também faz com o `ConnectError`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FalhaDoAperto {
    /// O fluxo acabou, um quadro não saiu, ou o que chegou não deu para ler.
    Inalcancavel,
    /// O servidor disse algo que não cabe neste ponto do aperto.
    Violacao,
    /// O servidor se despediu, e disse por quê.
    Despedida(DisconnectReason),
    /// A primeira resposta veio carimbada com um número que esta build não
    /// fala (ADR 0058).
    OutraLinha(u8),
    /// O servidor exige MODs que esta máquina não aceitou. ADR 0045.
    ModsNaoAceitos(ModsPedidos),
}

impl FalhaDoAperto {
    /// A recusa que a casca lê, pelas funções de [`Recusa`].
    #[must_use]
    pub fn recusa(&self) -> Recusa {
        match self {
            Self::Inalcancavel => Recusa::Unreachable,
            Self::Violacao => Recusa::violacao(),
            Self::Despedida(razao) => Recusa::do_servidor(*razao),
            Self::OutraLinha(numero) => Recusa::outra_linha(*numero),
            Self::ModsNaoAceitos(pedidos) => Recusa::mods_nao_aceitos(
                &pedidos.mods,
                &pedidos.conjunto,
                pedidos.plataformas.as_deref(),
            ),
        }
    }
}

/// O que a casca faz agora.
#[derive(Debug, Clone, PartialEq)]
pub enum Passo {
    /// Ler o próximo quadro, dentro do prazo que estiver valendo.
    Esperar,
    /// Assinar estes bytes com a chave da identidade, e devolver a assinatura
    /// em [`Aperto::assinado`]. São a mensagem que o `seele-proto` monta, e
    /// nunca bytes vindos do fio (S2, adendo de 08/10/2026, §9).
    Assinar(Vec<u8>),
    /// Escrever esta mensagem, com o [`Aperto::carimbo`], e seguir com o passo
    /// de [`Aperto::enviado`] (esperar, ou mais um quadro). Se ela não sair,
    /// [`Aperto::caiu`].
    Enviar(ClientMessage),
    /// A sala pessoal está chamando quem recebe (tarefa 16 da F7): daqui em
    /// diante o prazo é `prazo_s` mais a folga
    /// (`crate::prazos::FOLGA_DO_TOQUE`), contado de agora. E esperar.
    Tocando {
        /// O prazo que a sala anunciou, em `1..=`[`PRAZO_MAXIMO_DO_TOQUE`].
        prazo_s: u16,
    },
    /// O servidor exige MODs que esta máquina não aceitou: escrever
    /// `ClientMessage::RecusarMods` (a recusa explícita, e não sumir), esperar
    /// a recusa chegar (`crate::prazos::ESPERA_DA_RECUSA`), e devolver a
    /// pergunta à casca, que mostra a tela de aceite
    /// ([`FalhaDoAperto::ModsNaoAceitos`]). O aperto acabou.
    PedirAceite(ModsPedidos),
    /// A sessão abriu.
    Concluido(SessionInfo),
    /// A entrada não aconteceu. O aperto acabou.
    Recusado(FalhaDoAperto),
}

/// Em que ponto do aperto se está.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Etapa {
    /// O `Hello` saiu; a primeira resposta é o desafio, lida bruta.
    Desafio,
    /// O desafio chegou; a casca está assinando.
    Assinando,
    /// A prova saiu: vem a sessão, o anúncio, uma despedida ou o `Tocando`.
    Resposta,
    /// As plataformas dos MODs chegaram (protocolo 12): só o anúncio pode vir.
    Anuncio,
    /// Acabou: concluído ou recusado.
    Fim,
}

/// **O aperto de mão de uma conexão**, sem rede, sem relógio e sem chave.
///
/// Nasce quando o `Hello` sai ([`Aperto::novo`]): a casca o escreve com o
/// [`Aperto::carimbo`] (a mínima desta build), e daí em diante empurra cada
/// quadro que chega em [`Aperto::chegou`].
#[derive(Debug, Clone)]
pub struct Aperto {
    pedido: Pedido,
    etapa: Etapa,
    /// A mínima até a primeira resposta, e o carimbo dela depois.
    carimbo: u8,
    plataformas: Option<Vec<PlataformasDoMod>>,
    /// O `Tocando` já veio: um segundo é violação.
    tocou: bool,
    /// O próximo quadro é o primeiro depois do `Tocando` ([`Casca`], regra 1).
    logo_depois_do_toque: bool,
    /// O anúncio desta conexão já foi aceito: um segundo anúncio, ou
    /// plataformas agora, são violação.
    aceitou: bool,
    /// O nome do amigo cuja ponte esta conexão usa, se usa
    /// ([`Aperto::pela_ponte`]).
    pela_ponte: Option<String>,
    /// A prova, guardada enquanto a declaração da ponte sai antes dela
    /// ([`Aperto::enviado`]).
    prova_na_fila: Option<Vec<u8>>,
}

impl Aperto {
    /// O aperto de uma conexão cujo `Hello` está saindo agora.
    #[must_use]
    pub const fn novo(pedido: Pedido) -> Self {
        Self {
            pedido,
            etapa: Etapa::Desafio,
            carimbo: VERSAO_MINIMA,
            plataformas: None,
            tocou: false,
            logo_depois_do_toque: false,
            aceitou: false,
            pela_ponte: None,
            prova_na_fila: None,
        }
    }

    /// **Esta conexão anda pela ponte de um amigo** (protocolo 14, ADR 0074):
    /// a entrada a declara, com o nome dele, entre o desafio e a prova
    /// ([`ClientMessage::EntroPelaPonte`]), e só a um servidor que carimbou o
    /// desafio com o 14 ou mais. Um servidor 13 não conhece a declaração, e
    /// recebe a entrada como antes. `None` (o caminho direto, ou o relay da
    /// Cloudflare) não declara nada.
    #[must_use]
    pub fn pela_ponte(mut self, ponte: Option<String>) -> Self {
        self.pela_ponte = ponte;
        self
    }

    /// A casca escreveu o [`Passo::Enviar`] que tinha. Volta o próximo quadro
    /// a escrever, quando há um (a prova, depois da declaração da ponte), ou
    /// [`Passo::Esperar`].
    pub fn enviado(&mut self) -> Passo {
        match self.prova_na_fila.take() {
            Some(proof) => Passo::Enviar(ClientMessage::Response { proof }),
            None => Passo::Esperar,
        }
    }

    /// O número que toda escrita leva: a mínima desta build até a primeira
    /// resposta (adendo de 08/10/2026, §4), e o carimbo dela depois.
    #[must_use]
    pub const fn carimbo(&self) -> u8 {
        self.carimbo
    }

    /// Se o aperto acabou (concluído ou recusado).
    #[must_use]
    pub fn acabou(&self) -> bool {
        self.etapa == Etapa::Fim
    }

    /// O fluxo acabou, ou um quadro não saiu: no aperto, é `Unreachable`.
    pub fn caiu(&mut self) -> Passo {
        self.recusar(FalhaDoAperto::Inalcancavel)
    }

    /// A assinatura da casca sobre os bytes do [`Passo::Assinar`]. Fora da
    /// hora (sem desafio pendente), [`Passo::Esperar`], e nada sai: não se
    /// manda prova que ninguém pediu.
    pub fn assinado(&mut self, assinatura: Vec<u8>) -> Passo {
        if self.etapa != Etapa::Assinando {
            return Passo::Esperar;
        }
        self.etapa = Etapa::Resposta;
        let declara = ClientMessage::EntroPelaPonte {
            ponte: self.pela_ponte.clone().unwrap_or_default(),
        };
        if self.pela_ponte.is_some()
            && self.carimbo >= seele_proto::vocabulario::desde_do_cliente(&declara)
        {
            self.prova_na_fila = Some(assinatura);
            return Passo::Enviar(declara);
        }
        Passo::Enviar(ClientMessage::Response { proof: assinatura })
    }

    /// Um quadro inteiro do fluxo de controle, com o carimbo no byte 0.
    pub fn chegou(&mut self, quadro: &[u8]) -> Passo {
        let logo_depois_do_toque = std::mem::take(&mut self.logo_depois_do_toque);
        match self.etapa {
            Etapa::Desafio => self.desafio(quadro),
            // O servidor não fala antes da prova.
            Etapa::Assinando => self.recusar(FalhaDoAperto::Violacao),
            Etapa::Resposta => match decode::<ServerMessage>(quadro) {
                Ok(resposta) => self.resposta(resposta),
                Err(_) if logo_depois_do_toque && self.pedido.casca == Casca::Pagina => {
                    self.recusar(FalhaDoAperto::Violacao)
                }
                Err(_) => self.recusar(FalhaDoAperto::Inalcancavel),
            },
            // Depois das plataformas só o anúncio: a sessão sem ele, ou uma
            // segunda lista, é violação, e não um silêncio que escolheria uma.
            Etapa::Anuncio => match decode::<ServerMessage>(quadro) {
                Ok(ServerMessage::ModsExigidos { mods, conjunto }) => self.anuncio(mods, conjunto),
                Ok(_) => self.recusar(FalhaDoAperto::Violacao),
                Err(_) => self.recusar(FalhaDoAperto::Inalcancavel),
            },
            Etapa::Fim => Passo::Esperar,
        }
    }

    /// A primeira resposta: o carimbo **antes** do `decode` (ADR 0058), que
    /// recusaria um número de fora sem dizer qual veio; e o desafio.
    fn desafio(&mut self, quadro: &[u8]) -> Passo {
        // As duas cascas recusam o quadro vazio no enquadramento, antes daqui.
        let Some(&numero) = quadro.first() else {
            return self.recusar(FalhaDoAperto::Inalcancavel);
        };
        match confere_o_carimbo(numero) {
            Ok(carimbo) => self.carimbo = carimbo,
            Err(_) => return self.recusar(FalhaDoAperto::OutraLinha(numero)),
        }
        match decode::<ServerMessage>(quadro) {
            Ok(ServerMessage::Challenge { nonce }) => {
                // O nonce tem exatamente 32 bytes, ou o cliente não assina.
                let Ok(nonce) = <[u8; NONCE_LEN]>::try_from(nonce.as_slice()) else {
                    return self.recusar(FalhaDoAperto::Violacao);
                };
                self.etapa = Etapa::Assinando;
                // A prova D5: presa à impressão que esta conexão conferiu e à
                // do certificado DTLS desta ponta, que o servidor confere com o
                // que viu. Quem repassa o desafio por outra conexão não tem o
                // certificado desta.
                Passo::Assinar(seele_proto::assinatura::prova_de_cliente_2(
                    &self.pedido.impressao,
                    &self.pedido.impressao_dtls_local,
                    &nonce,
                ))
            }
            Ok(ServerMessage::Disconnecting { reason }) => {
                self.recusar(FalhaDoAperto::Despedida(reason))
            }
            Ok(_) => self.recusar(FalhaDoAperto::Violacao),
            Err(_) => self.recusar(FalhaDoAperto::Inalcancavel),
        }
    }

    /// Depois da prova: a sessão, o anúncio, a despedida ou o `Tocando`.
    fn resposta(&mut self, resposta: ServerMessage) -> Passo {
        match resposta {
            ServerMessage::Tocando { prazo_s } if self.o_toque_vale(prazo_s) => {
                self.tocou = true;
                self.logo_depois_do_toque = true;
                Passo::Tocando { prazo_s }
            }
            ServerMessage::PlataformasDosMods { mods } if !self.aceitou => {
                self.plataformas = Some(mods);
                self.etapa = Etapa::Anuncio;
                Passo::Esperar
            }
            ServerMessage::ModsExigidos { mods, conjunto } => self.anuncio(mods, conjunto),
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
                self.etapa = Etapa::Fim;
                Passo::Concluido(SessionInfo {
                    id,
                    person,
                    ssrc,
                    server,
                    voice_rooms,
                    channels,
                    permissions,
                })
            }
            ServerMessage::Disconnecting { reason } => {
                self.recusar(FalhaDoAperto::Despedida(reason))
            }
            _ => self.recusar(FalhaDoAperto::Violacao),
        }
    }

    /// **O `Tocando` só vale de uma sala pessoal provada, uma vez, com o prazo
    /// em `1..=45` s** (decisão do dono no pacote 4: a regra da página, que o
    /// app passou a seguir; ver [`Pedido::sala_pessoal`]). E, no app, só antes
    /// de os MODs serem aceitos ([`Casca`], regra 2).
    fn o_toque_vale(&self, prazo_s: u16) -> bool {
        self.pedido.sala_pessoal
            && !self.tocou
            && (1..=PRAZO_MAXIMO_DO_TOQUE).contains(&prazo_s)
            && (!self.aceitou || self.pedido.casca == Casca::Pagina)
    }

    /// O anúncio de MODs, comparado com o que **já foi** aceito. ADR 0045.
    ///
    /// Aceitar é de uma pessoa, e o aperto não tem como perguntar a ninguém:
    /// ele corre num prazo, sem tela. Ele compara com o que está guardado e,
    /// quando não bate, devolve a pergunta ([`Passo::PedirAceite`]), como o
    /// TOFU dos pins (ADR 0003). Vale também depois do `Tocando`: quem atendeu
    /// e tem MODs vê a tela de aceite (decisão do dono no pacote 4).
    fn anuncio(&mut self, mods: Vec<ModAnunciado>, conjunto: String) -> Passo {
        if self.aceitou {
            // **Um segundo anúncio depois do aceite é violação**, e não uma
            // pergunta nova (decisão do dono no pacote 4: o que o app dizia).
            return self.recusar(FalhaDoAperto::Violacao);
        }
        if self.pedido.aceito.as_deref() == Some(conjunto.as_str()) {
            self.aceitou = true;
            self.etapa = Etapa::Resposta;
            return Passo::Enviar(ClientMessage::AceitarMods { conjunto });
        }
        self.etapa = Etapa::Fim;
        Passo::PedirAceite(ModsPedidos {
            mods,
            conjunto,
            plataformas: self.plataformas.take(),
        })
    }

    fn recusar(&mut self, falha: FalhaDoAperto) -> Passo {
        self.etapa = Etapa::Fim;
        Passo::Recusado(falha)
    }
}

#[cfg(test)]
mod testes {
    //! Cada quadro em cada ponto do aperto, com os passos escritos à mão. As
    //! três decisões do dono no pacote 4 têm um teste com o nome delas, e as
    //! duas regras que ainda divergem ([`Casca`]) também.

    use super::*;
    use seele_proto::control::{encode_em, Permission};
    use seele_proto::ids::{PersonId, SessionId, Ssrc};
    use seele_proto::version::PROTOCOL_VERSION;

    const IMPRESSAO: [u8; 32] = [7; 32];
    const DTLS: [u8; 32] = [8; 32];
    const NONCE: [u8; 32] = [3; 32];

    fn pedido(casca: Casca, sala_pessoal: bool, aceito: Option<&str>) -> Pedido {
        Pedido {
            casca,
            sala_pessoal,
            impressao: IMPRESSAO,
            impressao_dtls_local: DTLS,
            aceito: aceito.map(str::to_owned),
        }
    }

    fn quadro(mensagem: &ServerMessage) -> Vec<u8> {
        encode_em(PROTOCOL_VERSION, mensagem).unwrap()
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

    fn anunciado(hash: char) -> ModAnunciado {
        ModAnunciado {
            id: "seele/enquete".into(),
            version: "1.2.0".into(),
            hash: hash.to_string().repeat(64),
            repo: "https://example.invalid/seele/enquete".into(),
            reach: vec!["chat".into()],
            no_servidor: false,
            api: 6,
            tema: false,
        }
    }

    /// A identidade do conjunto de um MOD só, como o `seele-proto` valida.
    fn conj(hash: char) -> String {
        seele_proto::mods::hex(&seele_proto::mods::identidade_do_conjunto(&mut [
            anunciado(hash),
        ]))
    }

    /// O anúncio de um MOD só, com o conjunto dele.
    fn anuncio(hash: char) -> ServerMessage {
        ServerMessage::ModsExigidos {
            mods: vec![anunciado(hash)],
            conjunto: conj(hash),
        }
    }

    /// Um aperto que mandou a prova, e espera o que vem depois dela.
    fn depois_da_prova(pedido: Pedido) -> Aperto {
        let mut aperto = Aperto::novo(pedido);
        assert_eq!(aperto.carimbo(), VERSAO_MINIMA);
        let passo = aperto.chegou(&quadro(&ServerMessage::Challenge {
            nonce: NONCE.to_vec(),
        }));
        assert_eq!(
            passo,
            Passo::Assinar(seele_proto::assinatura::prova_de_cliente_2(
                &IMPRESSAO, &DTLS, &NONCE
            ))
        );
        assert_eq!(aperto.carimbo(), PROTOCOL_VERSION);
        assert_eq!(
            aperto.assinado(vec![9; 64]),
            Passo::Enviar(ClientMessage::Response { proof: vec![9; 64] })
        );
        aperto
    }

    /// **A declaração da ponte** (protocolo 14, ADR 0074): com o desafio
    /// carimbado no 14, a assinatura sai depois do `EntroPelaPonte`; a casca
    /// manda um, diz [`Aperto::enviado`] e manda a prova.
    #[test]
    fn quem_entra_pela_ponte_declara_antes_da_prova_a_um_servidor_14() {
        let mut aperto =
            Aperto::novo(pedido(Casca::App, false, None)).pela_ponte(Some("Maria".into()));
        assert!(matches!(
            aperto.chegou(&quadro(&ServerMessage::Challenge {
                nonce: NONCE.to_vec(),
            })),
            Passo::Assinar(_)
        ));
        assert_eq!(
            aperto.assinado(vec![9; 64]),
            Passo::Enviar(ClientMessage::EntroPelaPonte {
                ponte: "Maria".into()
            })
        );
        assert_eq!(
            aperto.enviado(),
            Passo::Enviar(ClientMessage::Response { proof: vec![9; 64] })
        );
        assert_eq!(aperto.enviado(), Passo::Esperar);
        assert!(matches!(
            aperto.chegou(&quadro(&sessao())),
            Passo::Concluido(_)
        ));
    }

    /// Um servidor 13 não conhece a declaração: ela não sai, e a entrada é a
    /// de sempre.
    #[test]
    fn a_um_servidor_13_a_declaracao_nao_sai() {
        let mut aperto =
            Aperto::novo(pedido(Casca::App, false, None)).pela_ponte(Some("Maria".into()));
        let desafio = encode_em(
            13,
            &ServerMessage::Challenge {
                nonce: NONCE.to_vec(),
            },
        )
        .unwrap();
        assert!(matches!(aperto.chegou(&desafio), Passo::Assinar(_)));
        assert_eq!(aperto.carimbo(), 13);
        assert_eq!(
            aperto.assinado(vec![9; 64]),
            Passo::Enviar(ClientMessage::Response { proof: vec![9; 64] })
        );
        assert_eq!(aperto.enviado(), Passo::Esperar);
    }

    /// Sem ponte, nada muda: a prova sai sozinha, e `enviado` só espera.
    #[test]
    fn sem_ponte_a_prova_sai_sozinha() {
        let mut aperto = depois_da_prova(pedido(Casca::App, false, None));
        assert_eq!(aperto.enviado(), Passo::Esperar);
        assert!(matches!(
            aperto.chegou(&quadro(&sessao())),
            Passo::Concluido(_)
        ));
    }

    /// A recusa de quem hospeda com a opção desligada chega como despedida,
    /// com o nome dela.
    #[test]
    fn a_recusa_da_ponte_e_uma_despedida_com_nome() {
        let mut aperto =
            Aperto::novo(pedido(Casca::App, false, None)).pela_ponte(Some("Maria".into()));
        let _ = aperto.chegou(&quadro(&ServerMessage::Challenge {
            nonce: NONCE.to_vec(),
        }));
        let _ = aperto.assinado(vec![9; 64]);
        let _ = aperto.enviado();
        assert_eq!(
            aperto.chegou(&quadro(&ServerMessage::Disconnecting {
                reason: DisconnectReason::PonteRecusada
            })),
            Passo::Recusado(FalhaDoAperto::Despedida(DisconnectReason::PonteRecusada))
        );
    }

    fn os_dois() -> [Casca; 2] {
        [Casca::App, Casca::Pagina]
    }

    #[test]
    fn o_caminho_comum_e_desafio_prova_e_sessao() {
        for casca in os_dois() {
            let mut aperto = depois_da_prova(pedido(casca, false, None));
            let Passo::Concluido(info) = aperto.chegou(&quadro(&sessao())) else {
                panic!("a sessão não concluiu");
            };
            assert_eq!(info.id, SessionId(41));
            assert_eq!(info.person, PersonId(7));
            assert_eq!(info.permissions, vec![Permission::Speak]);
            assert!(aperto.acabou());
            assert_eq!(aperto.chegou(&quadro(&sessao())), Passo::Esperar);
        }
    }

    #[test]
    fn o_carimbo_de_outra_linha_e_conferido_antes_do_decode() {
        let mut aperto = Aperto::novo(pedido(Casca::App, false, None));
        assert_eq!(
            aperto.chegou(&[255, 0, 0]),
            Passo::Recusado(FalhaDoAperto::OutraLinha(255))
        );
        let mut aperto = Aperto::novo(pedido(Casca::App, false, None));
        assert_eq!(
            aperto.chegou(&[]),
            Passo::Recusado(FalhaDoAperto::Inalcancavel)
        );
        // Um número que esta build fala, e um corpo que não se lê.
        let mut aperto = Aperto::novo(pedido(Casca::Pagina, false, None));
        assert_eq!(
            aperto.chegou(&[PROTOCOL_VERSION, 0xff, 0xff, 0xff]),
            Passo::Recusado(FalhaDoAperto::Inalcancavel)
        );
    }

    #[test]
    fn no_lugar_do_desafio_a_despedida_e_a_razao_e_o_resto_e_violacao() {
        let mut aperto = Aperto::novo(pedido(Casca::App, false, None));
        assert_eq!(
            aperto.chegou(&quadro(&ServerMessage::Disconnecting {
                reason: DisconnectReason::Banned
            })),
            Passo::Recusado(FalhaDoAperto::Despedida(DisconnectReason::Banned))
        );
        let mut aperto = Aperto::novo(pedido(Casca::App, false, None));
        assert_eq!(
            aperto.chegou(&quadro(&sessao())),
            Passo::Recusado(FalhaDoAperto::Violacao)
        );
        // Um nonce que não tem 32 bytes nem passa no `decode` (a validação do
        // `seele-proto`): é ilegível antes de ser torto.
    }

    #[test]
    fn o_servidor_nao_fala_antes_da_prova_e_a_prova_fora_de_hora_nao_sai() {
        let mut aperto = Aperto::novo(pedido(Casca::Pagina, false, None));
        assert_eq!(aperto.assinado(vec![1]), Passo::Esperar);
        let _ = aperto.chegou(&quadro(&ServerMessage::Challenge {
            nonce: NONCE.to_vec(),
        }));
        assert_eq!(
            aperto.chegou(&quadro(&sessao())),
            Passo::Recusado(FalhaDoAperto::Violacao)
        );
    }

    #[test]
    fn depois_da_prova_a_despedida_e_a_razao_e_o_ilegivel_e_inalcancavel() {
        for casca in os_dois() {
            let mut aperto = depois_da_prova(pedido(casca, false, None));
            assert_eq!(
                aperto.chegou(&quadro(&ServerMessage::Disconnecting {
                    reason: DisconnectReason::NicknameTaken
                })),
                Passo::Recusado(FalhaDoAperto::Despedida(DisconnectReason::NicknameTaken))
            );
            let mut aperto = depois_da_prova(pedido(casca, false, None));
            assert_eq!(
                aperto.chegou(&[PROTOCOL_VERSION, 0xff, 0xff, 0xff]),
                Passo::Recusado(FalhaDoAperto::Inalcancavel)
            );
            let mut aperto = depois_da_prova(pedido(casca, false, None));
            assert_eq!(
                aperto.chegou(&quadro(&ServerMessage::ServerRenamed { name: "x".into() })),
                Passo::Recusado(FalhaDoAperto::Violacao)
            );
            let mut aperto = depois_da_prova(pedido(casca, false, None));
            assert_eq!(aperto.caiu(), Passo::Recusado(FalhaDoAperto::Inalcancavel));
        }
    }

    #[test]
    fn os_mods_aceitos_seguem_e_os_outros_viram_a_pergunta_com_as_plataformas() {
        for casca in os_dois() {
            let mut aperto = depois_da_prova(pedido(casca, false, Some(&conj('1'))));
            assert_eq!(
                aperto.chegou(&quadro(&anuncio('1'))),
                Passo::Enviar(ClientMessage::AceitarMods {
                    conjunto: conj('1')
                })
            );
            assert!(matches!(
                aperto.chegou(&quadro(&sessao())),
                Passo::Concluido(_)
            ));

            let ditas = vec![PlataformasDoMod {
                hash: "1".repeat(64),
                plataformas: vec![seele_proto::mods::Plataforma::App],
            }];
            let mut aperto = depois_da_prova(pedido(casca, false, Some(&conj('0'))));
            assert_eq!(
                aperto.chegou(&quadro(&ServerMessage::PlataformasDosMods {
                    mods: ditas.clone()
                })),
                Passo::Esperar
            );
            assert_eq!(
                aperto.chegou(&quadro(&anuncio('1'))),
                Passo::PedirAceite(ModsPedidos {
                    mods: vec![anunciado('1')],
                    conjunto: conj('1'),
                    plataformas: Some(ditas),
                })
            );
            assert!(aperto.acabou());

            // Sem o quadro (servidor 11): sem plataformas.
            let mut aperto = depois_da_prova(pedido(casca, false, None));
            assert_eq!(
                aperto.chegou(&quadro(&anuncio('1'))),
                Passo::PedirAceite(ModsPedidos {
                    mods: vec![anunciado('1')],
                    conjunto: conj('1'),
                    plataformas: None,
                })
            );
        }
    }

    #[test]
    fn as_plataformas_repetidas_tardias_ou_sem_anuncio_sao_violacao() {
        let dita = ServerMessage::PlataformasDosMods { mods: Vec::new() };
        for casca in os_dois() {
            let mut aperto = depois_da_prova(pedido(casca, false, None));
            let _ = aperto.chegou(&quadro(&dita));
            assert_eq!(
                aperto.chegou(&quadro(&dita)),
                Passo::Recusado(FalhaDoAperto::Violacao)
            );

            let mut aperto = depois_da_prova(pedido(casca, false, None));
            let _ = aperto.chegou(&quadro(&dita));
            assert_eq!(
                aperto.chegou(&quadro(&sessao())),
                Passo::Recusado(FalhaDoAperto::Violacao)
            );

            let mut aperto = depois_da_prova(pedido(casca, false, Some(&conj('1'))));
            let _ = aperto.chegou(&quadro(&anuncio('1')));
            assert_eq!(
                aperto.chegou(&quadro(&dita)),
                Passo::Recusado(FalhaDoAperto::Violacao)
            );
        }
    }

    #[test]
    fn a_campainha_atende_recusa_e_nao_toca_duas_vezes() {
        for casca in os_dois() {
            let mut aperto = depois_da_prova(pedido(casca, true, None));
            assert_eq!(
                aperto.chegou(&quadro(&ServerMessage::Tocando { prazo_s: 45 })),
                Passo::Tocando { prazo_s: 45 }
            );
            assert!(matches!(
                aperto.chegou(&quadro(&sessao())),
                Passo::Concluido(_)
            ));

            let mut aperto = depois_da_prova(pedido(casca, true, None));
            let _ = aperto.chegou(&quadro(&ServerMessage::Tocando { prazo_s: 1 }));
            assert_eq!(
                aperto.chegou(&quadro(&ServerMessage::Disconnecting {
                    reason: DisconnectReason::NinguemAtendeu
                })),
                Passo::Recusado(FalhaDoAperto::Despedida(DisconnectReason::NinguemAtendeu))
            );

            let mut aperto = depois_da_prova(pedido(casca, true, None));
            let _ = aperto.chegou(&quadro(&ServerMessage::Tocando { prazo_s: 30 }));
            assert_eq!(
                aperto.chegou(&quadro(&ServerMessage::Tocando { prazo_s: 30 })),
                Passo::Recusado(FalhaDoAperto::Violacao)
            );
        }
    }

    /// **Decisão 1 do dono (pacote 4)**: `Tocando` de quem não provou ser uma
    /// sala pessoal (fora de uma ligação pelo código, na página), ou com o
    /// prazo fora de `1..=45` s, é recusado, nos dois. Era a regra da página; o
    /// app aceitava qualquer `Tocando`.
    #[test]
    fn decisao_1_tocando_fora_da_sala_provada_ou_do_prazo_e_recusado() {
        for casca in os_dois() {
            for (sala_pessoal, prazo_s) in [(false, 45), (false, 1), (true, 0), (true, 46)] {
                let mut aperto = depois_da_prova(pedido(casca, sala_pessoal, None));
                assert_eq!(
                    aperto.chegou(&quadro(&ServerMessage::Tocando { prazo_s })),
                    Passo::Recusado(FalhaDoAperto::Violacao),
                    "{casca:?}, sala pessoal: {sala_pessoal}, prazo {prazo_s}"
                );
            }
            let mut aperto = depois_da_prova(pedido(casca, true, None));
            assert_eq!(
                aperto.chegou(&quadro(&ServerMessage::Tocando { prazo_s: u16::MAX })),
                Passo::Recusado(FalhaDoAperto::Violacao)
            );
        }
    }

    /// **Decisão 2 do dono (pacote 4)**: o anúncio de MODs depois do toque é
    /// o anúncio de sempre: com as plataformas antes, a pergunta à tela de
    /// aceite, ou o aceite e a sessão. Era o que o app fazia; a página
    /// respondia violação («incompatível»).
    #[test]
    fn decisao_2_o_anuncio_depois_do_toque_pede_o_aceite() {
        for casca in os_dois() {
            let mut aperto = depois_da_prova(pedido(casca, true, None));
            let _ = aperto.chegou(&quadro(&ServerMessage::Tocando { prazo_s: 45 }));
            assert_eq!(
                aperto.chegou(&quadro(&ServerMessage::PlataformasDosMods {
                    mods: Vec::new()
                })),
                Passo::Esperar
            );
            assert_eq!(
                aperto.chegou(&quadro(&anuncio('1'))),
                Passo::PedirAceite(ModsPedidos {
                    mods: vec![anunciado('1')],
                    conjunto: conj('1'),
                    plataformas: Some(Vec::new()),
                }),
                "{casca:?}"
            );

            let mut aperto = depois_da_prova(pedido(casca, true, Some(&conj('1'))));
            let _ = aperto.chegou(&quadro(&ServerMessage::Tocando { prazo_s: 45 }));
            assert_eq!(
                aperto.chegou(&quadro(&anuncio('1'))),
                Passo::Enviar(ClientMessage::AceitarMods {
                    conjunto: conj('1')
                })
            );
            assert!(matches!(
                aperto.chegou(&quadro(&sessao())),
                Passo::Concluido(_)
            ));
        }
    }

    /// **Decisão 3 do dono (pacote 4)**: um segundo anúncio depois do aceite é
    /// violação (`Refused { Incompatible }`), e não uma pergunta nova. Era o
    /// que o app dizia; a página recusava os MODs e dizia `ModsNaoAceitos`.
    #[test]
    fn decisao_3_um_segundo_anuncio_depois_do_aceite_e_violacao() {
        for casca in os_dois() {
            let mut aperto = depois_da_prova(pedido(casca, false, Some(&conj('1'))));
            let _ = aperto.chegou(&quadro(&anuncio('1')));
            let segundo = aperto.chegou(&quadro(&anuncio('2')));
            assert_eq!(
                segundo,
                Passo::Recusado(FalhaDoAperto::Violacao),
                "{casca:?}"
            );
            let Passo::Recusado(falha) = segundo else {
                unreachable!()
            };
            assert_eq!(falha.recusa(), Recusa::violacao());
            // Nem o mesmo conjunto de novo.
            let mut aperto = depois_da_prova(pedido(casca, false, Some(&conj('1'))));
            let _ = aperto.chegou(&quadro(&anuncio('1')));
            assert_eq!(
                aperto.chegou(&quadro(&anuncio('1'))),
                Passo::Recusado(FalhaDoAperto::Violacao)
            );
        }
    }

    /// **A regra 1 que ainda diverge** ([`Casca`]): o quadro ilegível logo
    /// depois do `Tocando`.
    #[test]
    fn divergencia_o_ilegivel_logo_depois_do_toque() {
        for (casca, falha) in [
            (Casca::App, FalhaDoAperto::Inalcancavel),
            (Casca::Pagina, FalhaDoAperto::Violacao),
        ] {
            let mut aperto = depois_da_prova(pedido(casca, true, None));
            let _ = aperto.chegou(&quadro(&ServerMessage::Tocando { prazo_s: 45 }));
            assert_eq!(
                aperto.chegou(&[PROTOCOL_VERSION, 0xff, 0xff, 0xff]),
                Passo::Recusado(falha)
            );
        }
    }

    /// **A regra 2 que ainda diverge** ([`Casca`]): o `Tocando` depois de os
    /// MODs serem aceitos.
    #[test]
    fn divergencia_o_toque_depois_do_aceite() {
        let mut aperto = depois_da_prova(pedido(Casca::App, true, Some(&conj('1'))));
        let _ = aperto.chegou(&quadro(&anuncio('1')));
        assert_eq!(
            aperto.chegou(&quadro(&ServerMessage::Tocando { prazo_s: 45 })),
            Passo::Recusado(FalhaDoAperto::Violacao)
        );
        let mut aperto = depois_da_prova(pedido(Casca::Pagina, true, Some(&conj('1'))));
        let _ = aperto.chegou(&quadro(&anuncio('1')));
        assert_eq!(
            aperto.chegou(&quadro(&ServerMessage::Tocando { prazo_s: 45 })),
            Passo::Tocando { prazo_s: 45 }
        );
    }

    /// A recusa de cada falha é a das funções de [`Recusa`].
    #[test]
    fn a_recusa_de_cada_falha() {
        assert_eq!(FalhaDoAperto::Inalcancavel.recusa(), Recusa::Unreachable);
        assert_eq!(FalhaDoAperto::Violacao.recusa(), Recusa::violacao());
        assert_eq!(
            FalhaDoAperto::Despedida(DisconnectReason::Banned).recusa(),
            Recusa::do_servidor(DisconnectReason::Banned)
        );
        assert_eq!(
            FalhaDoAperto::OutraLinha(8).recusa(),
            Recusa::outra_linha(8)
        );
        assert_eq!(
            FalhaDoAperto::ModsNaoAceitos(ModsPedidos {
                mods: vec![anunciado('1')],
                conjunto: conj('1'),
                plataformas: None,
            })
            .recusa(),
            Recusa::mods_nao_aceitos(&[anunciado('1')], &conj('1'), None)
        );
    }
}
