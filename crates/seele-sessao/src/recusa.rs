//! **A recusa de uma entrada, como a casca a lê**, num lugar só.
//!
//! A casca diz uma frase por recusa (`frases.js`), lendo o JSON do
//! `ConnectionError` do desktop. Até aqui ele saía de duas cópias: o
//! `classify_connect_failure` da FFI e um JSON montado à mão em
//! `seele_web::ligacao`, que a conformidade (`dois_produtores_de_recusa.rs`)
//! comparava. Agora as duas pontas montam a mesma [`Recusa`], pelas mesmas
//! funções, e serializam o mesmo tipo: a FFI a converte no `ConnectionError`
//! dela (`From<Recusa>`), e o navegador a serializa direto.
//!
//! O que mora aqui é **a parte que depende só do protocolo**: o que o servidor
//! respondeu (a despedida, o carimbo de outra linha, o anúncio de MODs que
//! esta máquina não aceitou, a resposta fora de hora) e a conferência do código
//! de quem atendeu (`confere_codigo`). As falhas de transporte do desktop (o
//! TLS, o enlace, a E/S, o ponto de encontro) ficam na FFI, que é quem as vê.
//!
//! Os nomes das variantes e dos campos são os do `ConnectionError`, e são o
//! contrato com a casca: mudar um deles muda a frase na tela dos dois clientes.
//! Os testes de baixo fixam o JSON de cada uma, escrito à mão.

use seele_proto::control::{DisconnectReason, MAX_NICKNAME_LEN};
use seele_proto::mods::{ModAnunciado, Plataforma, PlataformasDoMod};
use seele_proto::version::{linha_de, linha_do_protocolo, Linha};

use crate::confere_codigo::FalhaDoCodigo;
use crate::retrato::EndReason;

/// Um MOD que um servidor exige, como a tela de aceite o lê. ADR 0045.
///
/// # O que cada campo responde, e por que `no_servidor` não pode faltar
///
/// Os três primeiros são identidade — quem é, qual versão, quais bytes. O
/// `hash` é o que uma pessoa compara a olho com o que o indexador publica, e é
/// o que o cliente confere antes de servir um arquivo sob `mod://`.
///
/// `repo` e `reach` são o que o ADR 0045 manda mostrar **antes** de qualquer
/// byte ser baixado: de onde o código veio, e o que ele declara alcançar.
///
/// `no_servidor` é a linha que a tela não pode omitir. Um MOD com metade de
/// servidor roda na máquina de **quem hospeda**, e alcança o bloco `world` do
/// `api/v1.json`: rede de saída, relógio e log. Em português de tela, é a
/// diferença entre um MOD que repinta uma janela e um que abre conexões a
/// partir da casa de outra pessoa — e o plano do runtime nomeia isso como «a
/// parte que a tela de aceite tem de dizer em voz alta».
///
/// Quem escreve a frase é o `frases.js`, como sempre: aqui só atravessam
/// campos (ADR 0012). Morava no `seele-ffi`, e a página montava o mesmo JSON à
/// mão; a FFI o reexporta (`seele_ffi::types::ModExigido`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ModExigido {
    /// `autor/nome`.
    pub id: String,
    /// A versão que o autor declara.
    pub version: String,
    /// O hash do conteúdo, em hexadecimal minúsculo.
    pub hash: String,
    /// O repositório público.
    pub repo: String,
    /// O que este MOD declara alcançar.
    pub reach: Vec<String>,
    /// Se ele roda na máquina de quem hospeda, com o alcance do bloco `world`.
    pub no_servidor: bool,
    /// Se ele pode pintar a aparência do servidor inteiro (D-api-8): a linha
    /// que a tela de aceite diz, porque quem aceita tem de saber.
    pub tema: bool,
    /// Onde ele roda (`"app"`, `"navegador"`), como o servidor 12 disse antes do
    /// anúncio. **Ausente**, e não vazia, quando o servidor não disse (um 11): a
    /// casca lê ausente como «as duas» e baixa tudo, como sempre.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plataformas: Option<Vec<String>>,
}

impl ModExigido {
    /// Junta o que o servidor disse sobre onde este MOD roda.
    #[must_use]
    pub fn com_plataformas(mut self, dita: Option<&PlataformasDoMod>) -> Self {
        self.plataformas = dita.map(|dita| {
            dita.plataformas
                .iter()
                .map(|p| nome_da_plataforma(*p).to_owned())
                .collect()
        });
        self
    }
}

/// O nome da plataforma como a casca o lê, o mesmo do manifesto.
#[must_use]
pub const fn nome_da_plataforma(plataforma: Plataforma) -> &'static str {
    match plataforma {
        Plataforma::App => "app",
        Plataforma::Navegador => "navegador",
    }
}

impl From<ModAnunciado> for ModExigido {
    /// O anúncio sem a `api`, que a tela de aceite não diz, e sem plataformas.
    fn from(anunciado: ModAnunciado) -> Self {
        Self {
            id: anunciado.id,
            version: anunciado.version,
            hash: anunciado.hash,
            repo: anunciado.repo,
            reach: anunciado.reach,
            no_servidor: anunciado.no_servidor,
            tema: anunciado.tema,
            plataformas: None,
        }
    }
}

/// **Por que uma entrada não aconteceu**, na parte que os dois clientes
/// decidem igual. Cada variante tem o nome e os campos da variante de mesmo
/// nome do `seele_ffi::ConnectionError`, e serializa no mesmo JSON.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub enum Recusa {
    /// O servidor exige MODs que esta máquina ainda não aceitou. ADR 0045.
    ///
    /// **Não é uma falha: é uma pergunta**, com o que a tela de aceite tem de
    /// mostrar antes de qualquer byte ser baixado.
    ModsNaoAceitos {
        /// Os MODs exigidos, como o servidor os anunciou.
        mods: Vec<ModExigido>,
        /// A identidade do conjunto — o que se guarda ao aceitar.
        conjunto: String,
    },
    /// Nada respondeu, ou o que respondeu não deu para ler.
    Unreachable,
    /// Quem atendeu não é a sala do código para o qual se ligou (ADR 0060).
    /// `veio` é o código da chave que quem atendeu apresentou, e `None` quando
    /// nem era a chave de uma pessoa.
    CodigoNaoBate {
        /// O código que quem liga digitou.
        esperado: String,
        /// O código da chave que quem atendeu apresentou.
        veio: Option<String>,
    },
    /// A chave de quem atendeu tem o código certo e não é a que ficou pinada
    /// (ADR 0060, «Força»).
    SePassouPorCodigo {
        /// O código de quem se passou.
        codigo: String,
    },
    /// O apelido passa do teto do fio, em **bytes**: recusado antes de discar.
    ApelidoGrandeDemais {
        /// O teto do apelido, em bytes (`MAX_NICKNAME_LEN`).
        limite_bytes: u64,
    },
    /// O servidor recusou a sessão, e disse por quê.
    Refused {
        /// A razão enumerada.
        reason: EndReason,
    },
    /// O servidor fala um número de protocolo que esta build não fala, e disse
    /// qual no byte 0 da resposta (ADR 0058). Ver [`Recusa::outra_linha`].
    OutraLinha {
        /// O número do byte 0 da resposta.
        numero: u8,
        /// A versão do servidor **só quando é uma que o launcher abre**.
        servidor: Option<String>,
        /// Se o número está acima do desta build (`Linha::Posterior`).
        mais_nova: bool,
    },
}

impl Recusa {
    /// O servidor se despediu no aperto de mão: `Refused`, com a razão dele.
    #[must_use]
    pub fn do_servidor(razao: DisconnectReason) -> Self {
        Self::Refused {
            reason: razao.into(),
        }
    }

    /// **O que não cabe no aperto de mão**: uma mensagem fora de hora, um
    /// desafio torto. A casca a lê como versão incompatível
    /// (`Refused { Incompatible }`), que é o que o desktop sempre disse.
    #[must_use]
    pub const fn violacao() -> Self {
        Self::Refused {
            reason: EndReason::Incompatible,
        }
    }

    /// `OutraLinha`, para o carimbo `numero` que esta build recusou.
    ///
    /// **A relação, e não só o nome.** A versão do servidor só vai quando é
    /// uma que o launcher abre, uma de antes desta build (`Linha::e_anterior`:
    /// na 0.17 a linha 1, o 9, também é anterior); acima dela, a tabela
    /// congelada diria «1» de um servidor que não é uma 1.x (ADR 0058). E
    /// `mais_nova` diz que o remédio é atualizar este app.
    #[must_use]
    pub fn outra_linha(numero: u8) -> Self {
        let linha = linha_de(numero);
        Self::OutraLinha {
            numero,
            servidor: if linha.is_some_and(Linha::e_anterior) {
                linha_do_protocolo(numero).map(str::to_owned)
            } else {
                None
            },
            mais_nova: matches!(linha, Some(Linha::Posterior { .. })),
        }
    }

    /// `ModsNaoAceitos`: o anúncio que esta máquina não aceitou.
    ///
    /// As plataformas vêm do quadro que o servidor 12 manda antes do anúncio,
    /// juntadas pelo hash; sem o quadro (servidor 11), ou sem o hash nele, o
    /// campo fica ausente naquele MOD.
    #[must_use]
    pub fn mods_nao_aceitos(
        mods: &[ModAnunciado],
        conjunto: &str,
        plataformas: Option<&[PlataformasDoMod]>,
    ) -> Self {
        Self::ModsNaoAceitos {
            mods: mods
                .iter()
                .map(|anunciado| {
                    let dita = plataformas
                        .and_then(|lista| lista.iter().find(|dita| dita.hash == anunciado.hash));
                    ModExigido::from(anunciado.clone()).com_plataformas(dita)
                })
                .collect(),
            conjunto: conjunto.to_owned(),
        }
    }

    /// Quem atendeu uma ligação pelo código não é o dono dele (ADR 0068): a
    /// recusa de cada [`FalhaDoCodigo`].
    #[must_use]
    pub fn do_codigo(falha: &FalhaDoCodigo) -> Self {
        match falha {
            FalhaDoCodigo::NaoEhChaveDePessoa { esperado } => Self::CodigoNaoBate {
                esperado: esperado.to_string(),
                veio: None,
            },
            FalhaDoCodigo::CodigoNaoBate { esperado, veio } => Self::CodigoNaoBate {
                esperado: esperado.to_string(),
                veio: Some(veio.to_string()),
            },
            FalhaDoCodigo::SePassouPor { codigo } => Self::SePassouPorCodigo {
                codigo: codigo.to_string(),
            },
        }
    }

    /// O apelido que o fio não leva, com o teto dele.
    #[must_use]
    pub const fn apelido_grande_demais() -> Self {
        Self::ApelidoGrandeDemais {
            limite_bytes: MAX_NICKNAME_LEN as u64,
        }
    }
}

#[cfg(test)]
mod testes {
    //! **O JSON de cada recusa, escrito à mão.** É o que a casca dos dois
    //! clientes lê (`frases.js`, `ponte-web.js`): estes literais são os de
    //! antes da unificação, quando a página os montava com `json!` e a FFI os
    //! tirava do `ConnectionError`. Mudar um deles é mudar a frase na tela, e
    //! tem de ser uma decisão, e não um efeito de mexer no tipo.

    use super::*;
    use seele_proto::codigo::Codigo;
    use serde_json::json;

    fn em_json(recusa: &Recusa) -> serde_json::Value {
        serde_json::to_value(recusa).unwrap()
    }

    #[test]
    fn as_unitarias_e_as_do_servidor() {
        assert_eq!(em_json(&Recusa::Unreachable), json!("Unreachable"));
        assert_eq!(
            em_json(&Recusa::violacao()),
            json!({ "Refused": { "reason": "Incompatible" } })
        );
        assert_eq!(
            em_json(&Recusa::do_servidor(DisconnectReason::NicknameTaken)),
            json!({ "Refused": { "reason": "NicknameTaken" } })
        );
        assert_eq!(
            em_json(&Recusa::do_servidor(DisconnectReason::Banned)),
            json!({ "Refused": { "reason": "Banned" } })
        );
        assert_eq!(
            em_json(&Recusa::apelido_grande_demais()),
            json!({ "ApelidoGrandeDemais": { "limite_bytes": 32 } })
        );
    }

    /// Uma razão com dados, que vira o nome sem eles: a casca lê só o nome.
    #[test]
    fn a_razao_com_dados_vai_pelo_nome() {
        assert_eq!(
            em_json(&Recusa::do_servidor(DisconnectReason::ModsDeOutraApi {
                apis: 1 << 7,
            })),
            json!({ "Refused": { "reason": "ModsDeOutraApi" } })
        );
    }

    /// As formas de `OutraLinha`: as linhas que o launcher abre (com a
    /// versão), uma de antes da 0.15 e o 0 (sem versão), e uma mais nova.
    #[test]
    fn outra_linha_diz_a_versao_so_quando_o_launcher_abre() {
        assert_eq!(
            em_json(&Recusa::outra_linha(8)),
            json!({ "OutraLinha": { "numero": 8, "servidor": "0.15", "mais_nova": false } })
        );
        assert_eq!(
            em_json(&Recusa::outra_linha(9)),
            json!({ "OutraLinha": { "numero": 9, "servidor": "1", "mais_nova": false } })
        );
        assert_eq!(
            em_json(&Recusa::outra_linha(0)),
            json!({ "OutraLinha": { "numero": 0, "servidor": null, "mais_nova": false } })
        );
        assert_eq!(
            em_json(&Recusa::outra_linha(3)),
            json!({ "OutraLinha": { "numero": 3, "servidor": null, "mais_nova": false } })
        );
        assert_eq!(
            em_json(&Recusa::outra_linha(255)),
            json!({ "OutraLinha": { "numero": 255, "servidor": null, "mais_nova": true } })
        );
    }

    fn anunciado(id: &str, hash: char, no_servidor: bool, tema: bool) -> ModAnunciado {
        ModAnunciado {
            id: id.into(),
            version: "1.2.0".into(),
            hash: hash.to_string().repeat(64),
            repo: format!("https://example.invalid/{id}"),
            reach: vec!["chat".into()],
            no_servidor,
            api: 6,
            tema,
        }
    }

    /// Sem a `api`, e com `plataformas` só no MOD que o quadro nomeou.
    #[test]
    fn mods_nao_aceitos_leva_o_anuncio_sem_a_api_e_as_plataformas_ditas() {
        let mods = [
            anunciado("seele/enquete", 'a', true, false),
            anunciado("seele/estilo", 'b', false, true),
        ];
        let ditas = [PlataformasDoMod {
            hash: "a".repeat(64),
            plataformas: vec![Plataforma::App, Plataforma::Navegador],
        }];
        assert_eq!(
            em_json(&Recusa::mods_nao_aceitos(&mods, "c0ffee", Some(&ditas))),
            json!({ "ModsNaoAceitos": {
                "mods": [
                    {
                        "id": "seele/enquete",
                        "version": "1.2.0",
                        "hash": "a".repeat(64),
                        "repo": "https://example.invalid/seele/enquete",
                        "reach": ["chat"],
                        "no_servidor": true,
                        "tema": false,
                        "plataformas": ["app", "navegador"],
                    },
                    {
                        "id": "seele/estilo",
                        "version": "1.2.0",
                        "hash": "b".repeat(64),
                        "repo": "https://example.invalid/seele/estilo",
                        "reach": ["chat"],
                        "no_servidor": false,
                        "tema": true,
                    },
                ],
                "conjunto": "c0ffee",
            } })
        );
        // Um servidor 11 não diz onde os MODs rodam: nenhum leva o campo.
        assert_eq!(
            em_json(&Recusa::mods_nao_aceitos(&[], "c1", None)),
            json!({ "ModsNaoAceitos": { "mods": [], "conjunto": "c1" } })
        );
        let sem = em_json(&Recusa::mods_nao_aceitos(&mods[..1], "c1", None));
        assert!(sem["ModsNaoAceitos"]["mods"][0]
            .get("plataformas")
            .is_none());
    }

    #[test]
    fn a_recusa_do_codigo_leva_os_codigos_em_texto() {
        let esperado = Codigo::da_chave(&[42; 32]);
        let veio = Codigo::da_chave(&[7; 32]);
        assert_eq!(
            em_json(&Recusa::do_codigo(&FalhaDoCodigo::NaoEhChaveDePessoa {
                esperado
            })),
            json!({ "CodigoNaoBate": { "esperado": esperado.to_string(), "veio": null } })
        );
        assert_eq!(
            em_json(&Recusa::do_codigo(&FalhaDoCodigo::CodigoNaoBate {
                esperado,
                veio
            })),
            json!({ "CodigoNaoBate": {
                "esperado": esperado.to_string(),
                "veio": veio.to_string(),
            } })
        );
        assert_eq!(
            em_json(&Recusa::do_codigo(&FalhaDoCodigo::SePassouPor {
                codigo: esperado
            })),
            json!({ "SePassouPorCodigo": { "codigo": esperado.to_string() } })
        );
    }
}
