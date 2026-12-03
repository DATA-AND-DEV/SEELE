//! What a MOD declares about itself, and what the product refuses.
//!
//! ADR 0045. A MOD is a directory with a `mod.json`, an optional client half
//! and an optional server half. This module is the manifest and nothing else:
//! reading disk belongs to `seele-core`, storing state belongs to
//! `seele-server`.
//!
//! # Why it lives here and not in `seele-core`
//!
//! `xtask/src/check_deps.rs` forbids `seele-server` from depending on
//! `seele-core`, and both ends need the same type. `seele-proto` is the only
//! crate both are allowed to reach, and it already holds two non-wire parsers
//! for the same reason — `uri` and `attachment`.

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;

/// Version of the `mod.json` format this build reads.
///
/// An integer and not semver, for the reason ADR 0029 gave and 0045 keeps:
/// semver invites an argument about what is compatible, and here there is none
/// — the schema only grows.
pub const MANIFEST_SCHEMA: u32 = 1;

/// Version of the MOD API this build offers.
///
/// Separate from [`MANIFEST_SCHEMA`] because they move for different reasons:
/// the schema changes when the *manifest* gains a field, the API when what a
/// MOD can *call* changes. ADR 0045 freezes each API version in its own file,
/// never edited once shipped.
/// **3 desde 18/09/2026, e é uma ruptura** — ADR 0049.
///
/// Um MOD deixa de rodar na janela do produto: a lógica vai para um `Worker`
/// sem DOM, e o desenho passa a ser declarado por uma API de regiões e tema. O
/// que a API 2 permitia — alcançar `document`, o global do Tauri e tudo o mais
/// que a página tem — deixa de existir, e não há caminho de compatibilidade: um
/// MOD de API 2 não roda aqui.
///
/// A decisão de não ter caminho de compatibilidade está no ADR: enquanto
/// houvesse um MOD antigo carregado, a promessa «o que um MOD faz some quando
/// você sai do servidor» continuaria falsa, e o produto prometeria duas coisas
/// diferentes ao mesmo tempo.
///
/// **6 desde o corte da 0.16, e é outra ruptura** (rascunho da API 6, §2;
/// tarefa 13 do plano da F3). `regiao` e `cartoes` saem (decisão do dono de
/// 08/10): o MOD desenha nos pontos de contribuição e nas superfícies, lê o
/// retrato projetado no lugar do `snapshot` inteiro, e ouve a tela e a metade
/// de servidor por eventos. As APIs 3, 4 e 5 continuam rodando na linha do
/// Servidor 0.15, pelo launcher — não aqui.
///
/// **7 desde a 0.17, e é um alargamento** (E8 da 0.17; `api/v7.json`). A
/// API 6 está publicada e congelada, e o que a 0.17 acrescenta para os
/// cargos entra como versão nova: o manifesto declara as permissões do MOD
/// (`permissoes`, [`Manifest::permissoes`]) e o MOD pede ações autorizadas pelo
/// servidor (`ClientMessage::AcaoDeMod`). A 7 não tira nada da 6: um MOD da 6
/// continua rodando aqui, sem permissões.
///
/// **8 desde a 0.19, e é outro alargamento** (API 8, multiplayer): o manifesto
/// declara em que plataformas o MOD roda (`plataformas`,
/// [`Manifest::plataformas`]), porque o MOD de servidor de jogo só faz sentido
/// onde há um servidor para hospedá-lo. A 8 não tira nada da 7: um MOD da 7 ou
/// da 6 continua rodando, nas duas plataformas.
///
/// **9 desde a 2.0, e é outro alargamento** (ADR 0077, o importador): o poder
/// `importar` e a chave `origens` do manifesto ([`Manifest::origens`]). A 9 não
/// tira nada da 8: um MOD da 8, da 7 ou da 6 continua rodando ([`APIS_ACEITAS`]
/// é `[9, 8, 7, 6]`).
pub const MOD_API_VERSION: u32 = 9;

/// A primeira API em que um manifesto pode declarar `permissoes`.
///
/// Uma lista declarada num manifesto de API menor é recusada
/// ([`Refused::PermissoesPedemApiNova`]), e não ignorada: um MOD que conta com
/// a permissão e declara a 6 rodaria numa build que não a confere, e a
/// pessoa só descobriria pela ação que passa sem cargo nenhum.
pub const PRIMEIRA_API_COM_PERMISSOES: u32 = 7;

/// A primeira API em que um manifesto pode declarar `plataformas`.
///
/// Recusado em API menor ([`Refused::PlataformasPedemApiNova`]), e não
/// ignorado, pelo mesmo motivo das permissões: um MOD que conta em ficar fora
/// do navegador e declara a 7 rodaria lá assim mesmo numa build que não
/// confere a lista.
pub const PRIMEIRA_API_COM_PLATAFORMAS: u32 = 8;

/// A primeira API em que um manifesto pode declarar `poderes` e `maquina`.
///
/// Recusado em API menor ([`Refused::PoderesPedemApiNova`]), e não ignorado,
/// pela razão de [`PRIMEIRA_API_COM_PLATAFORMAS`]: um MOD que conta com o poder
/// e roda sem ele faz o produto saber e não contar.
pub const PRIMEIRA_API_COM_PODERES: u32 = 8;

/// A primeira API em que um manifesto pode declarar o poder `importar` e a
/// chave `origens` (ADR 0077).
///
/// Recusado em API menor ([`Refused::ImportarPedeApiNova`]), e não ignorado,
/// pela razão de [`PRIMEIRA_API_COM_PODERES`].
pub const PRIMEIRA_API_COM_IMPORTAR: u32 = 9;

/// **Quantas origens um manifesto pode declarar.** Oito: o importador do
/// Discord usa três (a API, o CDN e o de mídia), e uma lista maior que isto já
/// não é «de onde eu leio», e sim a internet.
pub const MAX_ORIGENS: usize = 8;

/// O teto de uma origem, em bytes: o de um nome de host (RFC 1035).
pub const MAX_ORIGEM_LEN: usize = 253;

/// **As versões que este build executa**, da mais nova para a mais velha.
///
/// # Por que um conjunto, e não um número
///
/// Até a API 3 a conferência era igualdade: `manifest.api == MOD_API_VERSION`,
/// com `ApiTooOld` para tudo abaixo. Isso era correto *naquela* ruptura — a
/// API 3 **tirou** capacidades, e «serve uma API mais velha» tinha deixado de
/// ser verdade.
///
/// A API 4 não tira nada. Ela acrescenta superfícies, contribuições,
/// composição e estilos sobre o mesmo executor, a mesma ponte e o mesmo
/// renderer. Um pacote de API 3 continua sendo exatamente o que ele era: uma
/// região, um tema e cartões.
///
/// Manter a igualdade aqui significaria que subir a constante para 4
/// **quebraria todo pacote publicado no mesmo instante** — e o §13 do plano
/// aponta essa armadilha pelo nome. Um conjunto é o que permite publicar o
/// aplicativo compatível antes de publicar os pacotes novos, que é a única
/// ordem em que ninguém fica sem MOD.
///
/// # O que um conjunto **não** concede
///
/// Aceitar a 3 não é dar à 3 o que a 4 tem. As capacidades são por versão, e
/// quem as aplica é o prelúdio do executor: um pacote que declara `api: 3`
/// recebe `SeeleUI` sem `superficies` e sem `contribuicoes`, e chamar o que
/// não está lá falha no MOD, onde quem o escreveu consegue ver.
///
/// A API 2 não volta. Ela executava na janela, e o ADR 0049 explica por que
/// não há caminho de volta disso.
///
/// # A 6 tira, e o conjunto encolhe
///
/// Até a 0.16 o conjunto era `[5, 4, 3]`, porque a 4 e a 5 só acrescentavam.
/// A 6 tira `regiao` e `cartoes`, e «serve uma API mais velha» deixa de ser
/// verdade outra vez, como na 3: o conjunto passa a `[6]`. A ordem de
/// publicação que o conjunto protegia continua valendo, e agora pelo outro
/// lado: o app da 0.16 só sai depois dos três MODs oficiais na 4.0.0 (API 6),
/// e a linha 3.x deles continua no Servidor 0.15 (spec-mestre, §4).
///
/// **Sai de [`APIS_POR_LINHA`]**, a linha deste build, e não é escrita aqui
/// também: duas cópias do mesmo conjunto discordam no dia em que só uma muda.
pub const APIS_ACEITAS: &[u32] = APIS_POR_LINHA[0].1;

/// **As APIs de MOD de cada linha de servidor** (o corte da API 6; tarefa 13
/// do plano da F3, Step 5; decisão da orquestradora, 15/10).
///
/// A linha é o texto canônico do launcher (`seele_lancador::Linha`): `1` para o
/// Servidor 1.0, que este build é, e `0.15` para a linha legada, que o launcher
/// roda ao lado. **A primeira é a deste build** ([`LINHA_DESTE_BUILD`]), e
/// [`APIS_ACEITAS`] sai dela. A união de todas ([`apis_de_toda_linha`]) é o
/// que o indexador aceita: os MODs da 6 são da linha 1, e os legados das 3, 4 e
/// 5 continuam publicáveis para quem hospeda pelo Servidor 0.15 — e saem
/// **depois** dos da 6 (spec-mestre, §4).
///
/// **Desde a 0.17, a primeira é a `2`** (ADR 0063), que roda a 7 e a 6: a 7
/// acrescenta as permissões de MOD dos cargos, e um MOD da 6 continua
/// rodando.
///
/// **Desde a 0.19, a `2` roda também a 8** (`plataformas`): a linha 2 roda a 8,
/// a 7 e a 6, e nenhuma delas deixou de rodar. A `1` fica com a 6 só, porque o
/// launcher a roda ao lado como ela saiu, e a `0.15` com as dela.
///
/// **Desde a 2.0, a `2` roda também a 9** (ADR 0077, `importar`): o fio 16 é
/// da mesma linha, e a 9 só acrescenta.
pub const APIS_POR_LINHA: [(&str, &[u32]); 3] =
    [("2", &[9, 8, 7, 6]), ("1", &[6]), ("0.15", &[5, 4, 3])];

/// A linha de servidor deste build, pela tabela congelada do fio (D-fio-1): o
/// nome que [`crate::version::linha_do_protocolo`] dá ao `PROTOCOL_VERSION`.
pub const LINHA_DESTE_BUILD: &str =
    match crate::version::linha_do_protocolo(crate::version::PROTOCOL_VERSION) {
        Some(linha) => linha,
        None => panic!("o PROTOCOL_VERSION deste build não tem linha na tabela congelada"),
    };

/// **As APIs de toda linha**, da mais nova para a mais velha e sem repetir: o
/// conjunto que o indexador aceita (o guarda
/// `o_indexador_aceita_as_apis_de_toda_linha_e_so_elas`, em
/// `crates/seele-conformance`).
#[must_use]
pub fn apis_de_toda_linha() -> Vec<u32> {
    let mut todas: Vec<u32> = APIS_POR_LINHA
        .iter()
        .flat_map(|(_, apis)| apis.iter().copied())
        .collect();
    todas.sort_unstable_by(|a, b| b.cmp(a));
    todas.dedup();
    todas
}

/// A API mais velha que este build ainda executa.
pub const MOD_API_MINIMA: u32 = 6;

/// O que um pacote de cada versão pode chamar.
///
/// Devolvido ao carregar, e é o que o prelúdio usa para montar `SeeleUI`. Uma
/// capacidade que não está aqui **não existe** para aquele pacote: não é um
/// erro em tempo de execução escondido, é um método ausente.
#[must_use]
pub fn capacidades_da_api(api: u32) -> &'static [&'static str] {
    match api {
        // **Uma ruptura, e não um alargamento** (rascunho da API 6, §2):
        // `regiao` e `cartoes` saem (decisão do dono de 08/10), e entram o
        // retrato projetado (no lugar do `snapshot` inteiro), os eventos da tela
        // e o aviso da metade de servidor. Os braços da 3, da 4 e da 5 saíram
        // no corte (tarefa 13 do plano da F3): este build não as executa.
        6 => &[
            "superficies",
            "contribuicoes",
            "estilos",
            "classes",
            "volume",
            "arquivo",
            "tema",
            "retrato",
            "eventos-da-tela",
            "aviso-do-servidor",
        ],
        // **A 7 é a 6 inteira, mais as ações autorizadas** (E8 da 0.17): um
        // alargamento, como a 4 e a 5 foram da 3. A ordem é a da 6, com a nova
        // no fim, para o espelho da casca (`CAPACIDADES_POR_API`, em
        // `ui/base.js`) a conferir do mesmo jeito.
        7 => &[
            "superficies",
            "contribuicoes",
            "estilos",
            "classes",
            "volume",
            "arquivo",
            "tema",
            "retrato",
            "eventos-da-tela",
            "aviso-do-servidor",
            "acoes",
        ],
        // **A 8 tem as capacidades da 7, iguais e na mesma ordem**: o que ela
        // acrescenta é do manifesto (`plataformas`), e não algo que o MOD chame. Escrita
        // por inteiro, como a 7, para o espelho da casca a conferir do mesmo jeito.
        8 => &[
            "superficies",
            "contribuicoes",
            "estilos",
            "classes",
            "volume",
            "arquivo",
            "tema",
            "retrato",
            "eventos-da-tela",
            "aviso-do-servidor",
            "acoes",
        ],
        // **A 9 tem as capacidades da 8, iguais e na mesma ordem** (ADR 0077):
        // o que ela acrescenta é do manifesto (o poder `importar` e as
        // `origens`), e a capacidade `importar` vem do poder, como `tunel` vem
        // da `porta` ([`capacidades_de`]).
        9 => &[
            "superficies",
            "contribuicoes",
            "estilos",
            "classes",
            "volume",
            "arquivo",
            "tema",
            "retrato",
            "eventos-da-tela",
            "aviso-do-servidor",
            "acoes",
        ],
        _ => &[],
    }
}

/// **O que este manifesto pode chamar**: as capacidades da API dele, mais as
/// que os poderes dão.
///
/// A lista por API **não muda** com o poder (`tunel` não está em
/// [`capacidades_da_api`]): o túnel é do poder `porta`, e não da versão, então
/// dois MODs da 8 têm listas diferentes. É por aqui que o prelúdio monta o
/// `SeeleUI` de um MOD que declara poderes.
#[must_use]
pub fn capacidades_do_manifesto(manifest: &Manifest) -> Vec<&'static str> {
    capacidades_de(manifest.api, &manifest.poderes)
}

/// O mesmo de [`capacidades_do_manifesto`], para quem já tem a API e os
/// poderes lidos (a lista de MODs instalados guarda os dois, e não o manifesto
/// inteiro). **Uma regra só**: as duas entradas passam por aqui, e uma terceira
/// cópia da soma `tunel` ⇐ `porta` seria uma regra que pode discordar.
#[must_use]
pub fn capacidades_de(api: u32, poderes: &[Poder]) -> Vec<&'static str> {
    let mut capacidades = capacidades_da_api(api).to_vec();
    if poderes.contains(&Poder::Porta) {
        capacidades.push("tunel");
        // `SeeleUI.salvar` (API 8 parte 6, spec §6): quem joga recebe o pack
        // pelo diálogo de salvar do sistema. Do mesmo poder que o túnel, como
        // a spec diz dos dois.
        capacidades.push("salvar");
    }
    // `SeeleUI.importar` (API 9, ADR 0077): ler de outro lugar pelas
    // `origens` e criar cargos, canais, pessoas e histórico neste servidor. Do
    // poder, e não da versão: dois MODs da 9 têm listas diferentes.
    if poderes.contains(&Poder::Importar) {
        capacidades.push("importar");
    }
    capacidades
}

/// **O que a metade de máquina deste manifesto pode chamar.** Lista própria, e
/// não uma extensão de [`capacidades_de`]: a metade de máquina não tem tela,
/// então nenhuma capacidade de [`capacidades_da_api`] entra aqui, e somar as
/// duas listas daria a ela um `SeeleUI` que ela não tem. `Programa` dá
/// `maquina.programa` (API 8 parte 4): baixar com hash, escrever, desempacotar
/// e rodar o comando aceito, só na pasta daquele servidor de jogo.
#[must_use]
pub fn capacidades_da_maquina(manifest: &Manifest) -> Vec<&'static str> {
    let mut capacidades = vec!["maquina"];
    if manifest.poderes.contains(&Poder::Porta) {
        capacidades.push("maquina.porta");
    }
    if manifest.poderes.contains(&Poder::Programa) {
        capacidades.push("maquina.programa");
    }
    capacidades
}

/// A forma do valor de uma chave do tema (rascunho da API 6, §9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormaDoValorDoTema {
    /// `#rrggbb`, em maiúsculas ou minúsculas.
    Cor,
    /// Um inteiro de `minimo` a `maximo`, os dois inclusive, e sem unidade: a
    /// unidade é do produto.
    Inteiro {
        /// O menor aceito.
        minimo: i64,
        /// O maior aceito.
        maximo: i64,
    },
    /// `true` ou `false`, e nunca o texto de um deles.
    Bandeira,
    /// Um destes nomes, e o produto fornece o que cada um vale.
    Escolha(&'static [&'static str]),
    /// **Os tokens por região** (tarefa 17i, item 3): um objeto cujas chaves
    /// são nomes de [`REGIOES_DO_TEMA`] e cujos valores são objetos de
    /// [`CORES_DA_REGIAO`], cada uma `#rrggbb`. Ver [`recusa_das_regioes`].
    Regioes,
}

impl FormaDoValorDoTema {
    /// O valor tem esta forma?
    #[must_use]
    pub fn aceita(self, valor: &serde_json::Value) -> bool {
        match self {
            Self::Cor => valor.as_str().is_some_and(|texto| {
                texto
                    .strip_prefix('#')
                    .is_some_and(|hex| hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
            }),
            Self::Inteiro { minimo, maximo } => valor
                .as_i64()
                .is_some_and(|n| (minimo..=maximo).contains(&n)),
            Self::Bandeira => valor.is_boolean(),
            Self::Escolha(nomes) => valor.as_str().is_some_and(|nome| nomes.contains(&nome)),
            Self::Regioes => recusa_das_regioes(valor).is_none(),
        }
    }
}

/// **As regiões que o tema alcança** (rascunho da API 6, §3 e §9; tarefa 17i,
/// item 3): as oito regiões da API 6, e nenhuma camada. Cada uma é pintada no
/// contêiner dela, na casca.
pub const REGIOES_DO_TEMA: &[&str] = &[
    "canal.cabecalho",
    "compositor",
    "conversa.mensagem",
    "operador.barra",
    "pessoas.lista",
    "redes",
    "servidor.navegacao",
    "status.barra",
];

/// **As cores que uma região redefine**: as do contrato, menos o `painel` —
/// uma região é um painel, e o `fundo` dela é o dele.
pub const CORES_DA_REGIAO: &[&str] = &["acento", "apagado", "borda", "fundo", "texto"];

/// **Por que as `regioes` de um tema não passam**, ou `None` (tarefa 17i,
/// item 3). Na ordem alfabética das regiões e, dentro de cada uma, das cores
/// — a do `BTreeMap`, como a das chaves de fora:
///
/// - `regiao-desconhecida`, com a chave `regioes` e a região: o nome não está
///   em [`REGIOES_DO_TEMA`];
/// - `chave-desconhecida`, com a cor e a região: o nome não está em
///   [`CORES_DA_REGIAO`];
/// - `valor-invalido`, com a cor e a região: não é `#rrggbb`; ou com a chave
///   `regioes` (e a região, quando é dela) quando o valor não é um objeto.
#[must_use]
pub fn recusa_das_regioes(valor: &serde_json::Value) -> Option<RecusaDasChavesDoTema> {
    let recusa = |erro: &'static str, chave: &str, regiao: Option<&str>| RecusaDasChavesDoTema {
        erro,
        chave: chave.to_owned(),
        regiao: regiao.map(str::to_owned),
    };
    let Some(regioes) = valor.as_object() else {
        return Some(recusa("valor-invalido", "regioes", None));
    };
    for (regiao, cores) in regioes {
        if !REGIOES_DO_TEMA.contains(&regiao.as_str()) {
            return Some(recusa("regiao-desconhecida", "regioes", Some(regiao)));
        }
        let Some(cores) = cores.as_object() else {
            return Some(recusa("valor-invalido", "regioes", Some(regiao)));
        };
        for (chave, cor) in cores {
            if !CORES_DA_REGIAO.contains(&chave.as_str()) {
                return Some(recusa("chave-desconhecida", chave, Some(regiao)));
            }
            if !FormaDoValorDoTema::Cor.aceita(cor) {
                return Some(recusa("valor-invalido", chave, Some(regiao)));
            }
        }
    }
    None
}

/// **As chaves do tema: uma lista fechada** (rascunho da API 6, §9; tarefa
/// 17j). O MOD escreve nomes do contrato, e nunca nomes de CSS; o produto
/// traduz cada um para o token que ele redefine.
///
/// Espelho das tabelas da casca (`TEMA_DA_API`, `NUMEROS_DA_API`,
/// `BANDEIRAS_DA_API` e `MEDIDAS_DA_API`, em `apps/seele-app/ui/base.js`),
/// conferido nos dois sentidos por `as_chaves_do_tema_sao_as_mesmas_na_casca_e_no_servidor`
/// em `apps/seele-app/tests/frontend.rs`, e caso a caso pelo vetor
/// `tests/vetores/chaves-do-tema.json`, que os dois lados leem.
pub const CHAVES_DO_TEMA: &[(&str, FormaDoValorDoTema)] = &[
    ("fundo", FormaDoValorDoTema::Cor),
    ("texto", FormaDoValorDoTema::Cor),
    ("acento", FormaDoValorDoTema::Cor),
    ("borda", FormaDoValorDoTema::Cor),
    ("painel", FormaDoValorDoTema::Cor),
    ("apagado", FormaDoValorDoTema::Cor),
    (
        "arredondamento",
        FormaDoValorDoTema::Inteiro {
            minimo: 0,
            maximo: 24,
        },
    ),
    ("brilho", FormaDoValorDoTema::Bandeira),
    (
        "densidade",
        FormaDoValorDoTema::Escolha(&["compacta", "confortavel"]),
    ),
    ("fonte", FormaDoValorDoTema::Escolha(&["mono", "sans"])),
    // **O modo** (tarefa 17i, item 2): o `color-scheme` da sessão, que tem de
    // concordar com o fundo — ver [`modo_do_fundo`].
    ("modo", FormaDoValorDoTema::Escolha(&["claro", "escuro"])),
    // **Os tokens por região** (tarefa 17i, item 3).
    ("regioes", FormaDoValorDoTema::Regioes),
];

/// **A luminância a partir da qual um fundo é claro** (rascunho da API 6, §9;
/// tarefa 17i): a relativa da WCAG 2.1, a mesma conta de `contrasteEntre` na
/// casca. Num fundo de 0,18 para cima, o texto escuro tem mais contraste que o
/// claro.
pub const LUMINANCIA_DO_FUNDO_CLARO: f64 = 0.18;

/// **O modo que um fundo `#rrggbb` pede**: `"claro"` de
/// [`LUMINANCIA_DO_FUNDO_CLARO`] para cima, `"escuro"` abaixo. Sem fundo no
/// tema, o fundo é o do produto, que é escuro.
///
/// `None` para o que não é uma cor: quem confere a forma do fundo é a tabela,
/// e ele vem antes do modo na ordem alfabética.
#[must_use]
pub fn modo_do_fundo(fundo: Option<&str>) -> Option<&'static str> {
    let Some(fundo) = fundo else {
        return Some("escuro");
    };
    let hex = fundo.strip_prefix('#').filter(|hex| hex.len() == 6)?;
    let canal = |i: usize| -> Option<f64> {
        let c = f64::from(u8::from_str_radix(hex.get(i..i + 2)?, 16).ok()?) / 255.0;
        Some(if c <= 0.039_28 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        })
    };
    let luz = 0.2126 * canal(0)? + 0.7152 * canal(2)? + 0.0722 * canal(4)?;
    Some(if luz >= LUMINANCIA_DO_FUNDO_CLARO {
        "claro"
    } else {
        "escuro"
    })
}

/// Uma recusa da tabela das chaves do tema: o nome, de lista fechada, a chave,
/// e a região quando a chave é de uma (`regioes`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecusaDasChavesDoTema {
    /// `chave-desconhecida`, `valor-invalido` ou `regiao-desconhecida`.
    pub erro: &'static str,
    /// A chave que causou a recusa (`regioes`, numa região que não existe).
    pub chave: String,
    /// A região, quando a chave é de dentro de uma.
    pub regiao: Option<String>,
}

/// **Por que um tema não passa pela tabela**, com a chave, ou `None`.
///
/// `chave-desconhecida`: o nome não está em `CHAVES_DO_TEMA`.
/// `valor-invalido`: está, e o valor não tem a forma dele — ou é o `modo`, e
/// discorda do fundo ([`modo_do_fundo`]). Com mais de uma
/// chave errada, vale a primeira **em ordem alfabética** (a dos bytes UTF-8,
/// que é a dos pontos de código), e não a primeira que o MOD escreveu: o
/// `serde_json` deste workspace guarda o objeto num `BTreeMap`. A casca ordena
/// do mesmo jeito antes de conferir, e as duas nomeiam a mesma chave.
#[must_use]
pub fn recusa_das_chaves_do_tema(
    tema: &serde_json::Map<String, serde_json::Value>,
) -> Option<RecusaDasChavesDoTema> {
    let recusa = |erro: &'static str, chave: &str| RecusaDasChavesDoTema {
        erro,
        chave: chave.to_owned(),
        regiao: None,
    };
    for (chave, valor) in tema {
        match CHAVES_DO_TEMA.iter().find(|(nome, _)| nome == chave) {
            None => return Some(recusa("chave-desconhecida", chave)),
            // As regiões dizem qual, e qual cor dentro dela.
            Some((_, FormaDoValorDoTema::Regioes)) => {
                if let Some(da_regiao) = recusa_das_regioes(valor) {
                    return Some(da_regiao);
                }
            }
            Some((_, forma)) if !forma.aceita(valor) => {
                return Some(recusa("valor-invalido", chave));
            }
            // O modo que discorda do fundo, na vez dele: o fundo, se errado,
            // já foi recusado, porque vem antes na ordem alfabética.
            Some(_)
                if chave == "modo"
                    && valor.as_str()
                        != modo_do_fundo(tema.get("fundo").and_then(serde_json::Value::as_str)) =>
            {
                return Some(recusa("valor-invalido", chave));
            }
            Some(_) => {}
        }
    }
    None
}

/// What a MOD declares about itself.
///
/// `deny_unknown_fields` is the decision, not the default: a misspelled key
/// installs a MOD missing the thing its author thought was there, and the
/// author never finds out.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// Manifest format this file is written against.
    pub schema: u32,
    /// `author/name`. The identity a server announces; the hash is what it
    /// proves.
    pub id: String,
    /// The author's own version string. Never parsed by us.
    pub version: String,
    /// MOD API version this MOD was written against.
    pub api: u32,
    /// The public repository. Required — ADR 0045 makes it a condition of
    /// publication, and this is where it is stated.
    pub repo: String,
    /// What this MOD asks to reach, for the acceptance screen to show before
    /// anything is downloaded.
    ///
    /// **Read and validated, and nothing consumes it yet.** The acceptance
    /// screen is a later plan, and the runtime that would enforce it is later
    /// still. It is in schema 1 anyway for the reason ADR 0029 gave about
    /// `ansi256`: a manifest written today has to still parse on the day the
    /// consumer arrives, and `deny_unknown_fields` would refuse it otherwise.
    #[serde(default)]
    pub reach: Vec<String>,
    /// Version of this MOD's own data schema, for its own migrations.
    ///
    /// Read and not consumed, for the same reason as [`Self::reach`].
    #[serde(default)]
    pub state: Option<u32>,
    /// Path, relative to the MOD directory, of the script the window loads.
    #[serde(default)]
    pub client: Option<String>,
    /// Path, relative to the MOD directory, of the script the server runs.
    /// Read but not executed until the runtime lands.
    #[serde(default)]
    pub server: Option<String>,
    /// Os arquivos que este MOD traz para mostrar ou tocar, relativos à pasta.
    ///
    /// **Declarados, e não descobertos.** A regra de `serve` é «só o que o
    /// manifesto declara», e a mídia entra por ela em vez de abrir a pasta: um
    /// arquivo que ninguém nomeou não é lido, e o que o MOD é fica escrito num
    /// lugar que quem revisa o pacote lê antes de instalar.
    ///
    /// O **tipo** de cada um vem dos bytes, nunca desta lista nem da extensão:
    /// ver `midia_de_mod::sniff`.
    #[serde(default)]
    pub arquivos: Vec<String>,
    /// **A porta do tema** (rascunho da API 6, §9): só a metade de servidor de
    /// um MOD que declara `"tema": true` pode chamar `mundo.tema` e pintar a
    /// aparência do servidor inteiro.
    ///
    /// Falsa sem a chave, e é de propósito: um MOD de perfil ou de mesa não
    /// alcança a aparência de ninguém sem que o autor o diga aqui, onde quem
    /// revisa o pacote lê, e a tela de aceite mostra numa linha própria.
    ///
    /// Uma build da linha 0.15 recusa a chave (`deny_unknown_fields`), e é o
    /// certo: lá o tema não é dado do servidor, e um MOD que conta com isso
    /// não tem onde rodar.
    #[serde(default)]
    pub tema: bool,
    /// **As permissões que este MOD declara** (API 7, E8 da 0.17): as ações
    /// que ele pede ao servidor por `ClientMessage::AcaoDeMod`, cada uma com o
    /// nome que a tela de cargos mostra.
    ///
    /// Vazia sem a chave, e é o caso de todo MOD da API 6, que continua
    /// rodando sem permissão nenhuma. Declarar uma exige a API 7
    /// ([`PRIMEIRA_API_COM_PERMISSOES`]).
    ///
    /// **Uma build da linha 1 (a 0.16) recusa o manifesto inteiro** com a
    /// chave, como `Malformed`, por `deny_unknown_fields`, e antes de olhar a
    /// API. É o que o teste `tests/manifesto_da_0_16.rs` prende contra o
    /// parser congelado dela. Por isso o catálogo não pode oferecer a uma 0.16
    /// uma versão da 7: quem filtra é a `api` de cada versão do catálogo.
    #[serde(default)]
    pub permissoes: Vec<crate::cargos::PermissaoDeclarada>,
    /// **Em que plataformas este MOD roda** (API 8): `app` é o aplicativo de
    /// desktop e `navegador` é o navegador, que inclui o celular.
    ///
    /// Vazia sem a chave, e quer dizer «nas duas» ([`plataformas_efetivas`]):
    /// é o caso de todo MOD da API 7 e da 6. **Escrita, não pode ser vazia**:
    /// `"plataformas": []` é recusada ([`Refused::PlataformasVazias`]), e por
    /// isso `read_manifest` olha a chave no texto, e não só esta lista, que
    /// não distingue a ausente da vazia. Declarar uma exige a API 8
    /// ([`PRIMEIRA_API_COM_PLATAFORMAS`]).
    ///
    /// Uma build anterior à 0.19 recusa o manifesto inteiro com a chave, como
    /// `Malformed`, por `deny_unknown_fields`.
    #[serde(default)]
    pub plataformas: Vec<Plataforma>,
    /// **O que este MOD pode fazer além de pintar e responder** (API 8): hoje,
    /// só `porta`, o túnel de quem joga até o servidor de jogo de outra pessoa.
    ///
    /// Vazia sem a chave. **Escrita, não pode ser vazia**
    /// ([`Refused::PoderesVazios`]), e por isso `read_manifest` olha a chave
    /// no texto, como em `plataformas`. Declarar um poder exige a API 8
    /// ([`PRIMEIRA_API_COM_PODERES`]) e `"plataformas": ["app"]`: o túnel abre
    /// socket na máquina, e o navegador não tem como.
    ///
    /// Uma build anterior à 0.19 recusa o manifesto inteiro com a chave, como
    /// `Malformed`, por `deny_unknown_fields`.
    #[serde(default)]
    pub poderes: Vec<Poder>,
    /// **A metade de máquina do MOD** (API 8): o script que roda na máquina de
    /// quem hospeda o jogo, dentro do pacote. Só vale com `poderes`
    /// ([`Refused::MaquinaSemPoderes`]) e com caminho de dentro do pacote
    /// ([`Refused::MaquinaForaDoPacote`]).
    #[serde(default)]
    pub maquina: Option<String>,
    /// **De onde o MOD importa** (API 9, ADR 0077): os hosts a que o produto
    /// faz pedidos em nome do poder `importar` — `["discord.com",
    /// "cdn.discordapp.com", "media.discordapp.net"]` —, só o nome, minúsculo,
    /// sem esquema, porta nem caminho, até [`MAX_ORIGENS`].
    ///
    /// **Exigida com `importar`, e só com ele** ([`Refused::ImportarSemOrigens`],
    /// [`Refused::OrigensSemImportar`]): é o que a tela de aceite mostra como
    /// «ele vai ler destes endereços», e o que o produto confere a cada pedido
    /// (`importar_buscar`), com o redirecionamento também preso a ela.
    #[serde(default)]
    pub origens: Vec<String>,
}

/// O que um MOD pode pedir além do que a API dá a todos (API 8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Poder {
    /// A porta de quem joga: o túnel até o servidor de jogo, que escuta só em
    /// `127.0.0.1`. Exige a permissão `entrar-no-jogo`
    /// ([`Refused::PortaSemEntrarNoJogo`]).
    Porta,
    /// Baixar artefatos e rodar o servidor do jogo na máquina que aceitou
    /// (parte 4): dá `maquina.programa` à metade de máquina
    /// ([`capacidades_da_maquina`]), preso ao que o aceite mostrou.
    Programa,
    /// **Importar de outro lugar** (API 9, ADR 0077): o app do proprietário lê
    /// as [`Manifest::origens`] com uma chave guardada só na máquina e cria
    /// cargos, canais, pessoas e histórico no servidor. Dá a capacidade
    /// `importar` à metade de cliente ([`capacidades_de`]); **não** pede a
    /// metade de máquina, porque quem faz a rede é o produto, e não o MOD.
    Importar,
}

impl Poder {
    /// Se o poder é exercido pela metade de máquina (a `porta` e o
    /// `programa`). O `importar` não é: quem o exerce é o app, pela metade de
    /// cliente.
    #[must_use]
    pub const fn e_da_maquina(self) -> bool {
        matches!(self, Self::Porta | Self::Programa)
    }
}

/// Onde um MOD roda (API 8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Plataforma {
    /// O aplicativo de desktop.
    App,
    /// O navegador, e o celular com ele.
    Navegador,
}

/// **As plataformas em que o MOD roda de fato**: a lista declarada, ou as duas
/// quando o manifesto não declara nenhuma. É por aqui que o resto do produto
/// lê, e nunca por `Manifest::plataformas` direto, para a regra «sem a chave,
/// nas duas» ficar escrita num lugar só.
#[must_use]
pub fn plataformas_efetivas(manifest: &Manifest) -> Vec<Plataforma> {
    if manifest.plataformas.is_empty() {
        vec![Plataforma::App, Plataforma::Navegador]
    } else {
        manifest.plataformas.clone()
    }
}

/// Só a chave `plataformas`, para distinguir a ausente da lista vazia escrita.
#[derive(Deserialize)]
struct SoPlataformas {
    plataformas: Option<Vec<Plataforma>>,
}

/// Só a chave `poderes`, pela mesma razão: ausente e `[]` são coisas diferentes.
#[derive(Deserialize)]
struct SoPoderes {
    poderes: Option<Vec<Poder>>,
}

/// Só a chave `origens`, pela mesma razão.
#[derive(Deserialize)]
struct SoOrigens {
    origens: Option<Vec<String>>,
}

/// **Uma origem tem a forma de um host**: só o nome, minúsculo, com ao menos
/// um ponto, rótulos de `[a-z0-9-]` (1 a 63, sem `-` nas pontas), até
/// [`MAX_ORIGEM_LEN`]. Sem esquema, porta, caminho, `*` nem endereço IP: o que
/// a tela de aceite mostra é exatamente o que o produto confere.
#[must_use]
pub fn origem_bem_formada(origem: &str) -> bool {
    if origem.is_empty() || origem.len() > MAX_ORIGEM_LEN || !origem.contains('.') {
        return false;
    }
    let rotulos_bons = origem.split('.').all(|rotulo| {
        !rotulo.is_empty()
            && rotulo.len() <= 63
            && !rotulo.starts_with('-')
            && !rotulo.ends_with('-')
            && rotulo
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    });
    // O último rótulo não é só número: `127.0.0.1` não é um host com nome.
    let tld_com_letra = origem
        .rsplit('.')
        .next()
        .is_some_and(|tld| tld.bytes().any(|b| b.is_ascii_lowercase()));
    rotulos_bons && tld_com_letra
}

/// Why a manifest was refused.
///
/// One variant per refusal, with the numbers inside. `specs/02-protocolo.md`:
/// "no free-form string reaches the interface — the shell decides how to
/// present each variant". The `Display` text is for `tracing`.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum Refused {
    /// Not JSON, or a key this build does not know.
    ///
    /// Carries the position rather than `serde_json`'s message, so no
    /// free-form string crosses into a shell.
    #[error("manifest is malformed at line {line}, column {column}")]
    Malformed {
        /// 1-based line where parsing stopped.
        line: usize,
        /// 1-based column where parsing stopped.
        column: usize,
    },

    /// The manifest is written against a newer format than this build reads.
    #[error("manifest schema {found}, this build reads {ours}")]
    SchemaTooNew {
        /// Schema the file declares.
        found: u32,
        /// Schema this build reads.
        ours: u32,
    },

    /// The MOD targets a newer API than this build offers.
    #[error("mod targets API {wanted}, this build offers {ours}")]
    ApiTooNew {
        /// API the MOD asks for.
        wanted: u32,
        /// API this build offers.
        ours: u32,
    },

    /// The MOD targets an API this build no longer offers.
    ///
    /// **Existe porque o ADR 0049 é uma ruptura, e não um alargamento.** Antes
    /// dele, uma API mais velha era o caso normal de todo MOD antigo: o que a
    /// API 1 oferecia a API 2 continuava oferecendo. A API 3 tirou coisa —
    /// `document`, o global do Tauri, a página inteira —, e um MOD escrito
    /// contra a 2 não é um MOD que pede menos: é um MOD que pede o que não
    /// existe mais.
    ///
    /// Carregá-lo assim mesmo o faria falhar na primeira linha, e a pessoa que
    /// o instalou leria «não carregou» sem saber que o motivo era a versão.
    #[error("mod targets API {wanted}, this build offers {ours} and no older")]
    ApiTooOld {
        /// API the MOD asks for.
        wanted: u32,
        /// API this build offers, and the only one it offers.
        ours: u32,
    },

    /// The identifier is not `author/name`.
    #[error("mod id is not `author/name`")]
    MalformedId,

    /// Neither half is declared, so the MOD does nothing.
    #[error("mod declares neither a client nor a server half")]
    Empty,

    /// **A porta do tema sem quem a abra** (achado da 17a; tarefa 13 do plano
    /// da F3, Step 6b): `"tema": true` sem `server`. Quem pinta a aparência é a
    /// metade de servidor, por `mundo.tema`, e sem ela o tema nunca aparecia —
    /// calado, para quem escreveu o MOD e para quem o instalou.
    #[error("mod declares the theme door (`\"tema\": true`) without a server half to open it")]
    TemaSemMetadeDeServidor,

    /// Um arquivo declarado não é um caminho dentro do pacote.
    ///
    /// **Recusado no manifesto, e não na leitura.** Um `..` que só fosse
    /// recusado na hora de ler seria um pacote instalado que pede, a cada
    /// sessão, um arquivo de fora — e a recusa apareceria como mídia que não
    /// toca, em vez de como um MOD que não devia ter sido instalado.
    #[error("mod declares file {posicao}, which is not a path inside the package")]
    ArquivoInvalido {
        /// Qual da lista, contando do zero.
        posicao: usize,
    },

    /// A lista de arquivos passa do que o produto carrega.
    #[error("mod declares {quantos} files, the ceiling is {teto}")]
    ArquivosDemais {
        /// Quantos o manifesto traz.
        quantos: usize,
        /// Quantos cabem.
        teto: usize,
    },

    /// **Permissões declaradas num manifesto de API anterior à 7.**
    ///
    /// Recusado, e não ignorado: o autor que escreveu `permissoes` conta com
    /// elas, e uma build que as ignorasse deixaria a ação passar sem cargo.
    /// Quem quer permissão declara a API 7.
    #[error("mod declares `permissoes` with API {api}; permissions need API {exige}")]
    PermissoesPedemApiNova {
        /// A API que o manifesto declara.
        api: u32,
        /// A primeira que aceita permissões.
        exige: u32,
    },

    /// **`plataformas` num manifesto de API anterior à 8.** Recusado, e não
    /// ignorado: ver [`PRIMEIRA_API_COM_PLATAFORMAS`].
    #[error("mod declares `plataformas` with API {api}; platforms need API {exige}")]
    PlataformasPedemApiNova {
        /// A API que o manifesto declara.
        api: u32,
        /// A primeira que aceita plataformas.
        exige: u32,
    },

    /// **`"plataformas": []`.** Um MOD que não roda em lugar nenhum é um erro
    /// do autor; quem quer as duas plataformas omite a chave.
    #[error("mod declares an empty `plataformas`; omit the key to run on both")]
    PlataformasVazias,

    /// A mesma plataforma duas vezes em `plataformas`.
    #[error("mod repeats a platform at position {posicao} of `plataformas`")]
    PlataformaRepetida {
        /// A posição da segunda ocorrência, a partir de 0.
        posicao: usize,
    },

    /// **`poderes` ou `maquina` num manifesto de API anterior à 8.** Recusado, e
    /// não ignorado: ver [`PRIMEIRA_API_COM_PODERES`].
    #[error("mod declares `poderes` or `maquina` with API {api}; powers need API {exige}")]
    PoderesPedemApiNova {
        /// A API que o manifesto declara.
        api: u32,
        /// A primeira que aceita poderes.
        exige: u32,
    },

    /// **`"poderes": []`.** Quem não quer poder omite a chave.
    #[error("mod declares an empty `poderes`; omit the key to declare none")]
    PoderesVazios,

    /// O mesmo poder duas vezes em `poderes`.
    #[error("mod repeats a power at position {posicao} of `poderes`")]
    PoderRepetido {
        /// A posição da segunda ocorrência, a partir de 0.
        posicao: usize,
    },

    /// **Poder num MOD que não é só do app.** O túnel abre socket na máquina
    /// de quem joga; um MOD que também roda no navegador (e `plataformas`
    /// ausente quer dizer as duas) declararia um poder que lá não existe.
    #[error("mod declares `poderes` but does not run on the app alone")]
    PoderesExigemSoOApp,

    /// `maquina` aponta para fora do pacote (`inner_path`).
    #[error("mod declares a `maquina` path outside the package")]
    MaquinaForaDoPacote,

    /// **`maquina` sem `poderes`.** Uma metade de máquina sem poder não faz
    /// nada que as outras duas não façam.
    #[error("mod declares `maquina` without `poderes`")]
    MaquinaSemPoderes,

    /// **`porta` sem a permissão `entrar-no-jogo`.** Um túnel que ninguém pode
    /// abrir é o produto sabendo e não contando: recusado na instalação, com o
    /// nome.
    #[error("mod declares the `porta` power without the `entrar-no-jogo` permission")]
    PortaSemEntrarNoJogo,

    /// **Poder sem a metade de máquina.** Um poder é o que a máquina faz (o
    /// túnel abre socket nela); sem `maquina` ninguém o exerce, e o pacote
    /// instalaria prometendo uma porta que nunca abre.
    #[error("mod declares `poderes` without a `maquina` half")]
    PoderesSemMaquina,

    /// **O poder `importar` ou a chave `origens` num manifesto de API anterior
    /// à 9.** Recusado, e não ignorado: ver [`PRIMEIRA_API_COM_IMPORTAR`].
    #[error("mod declares `importar` or `origens` with API {api}; importing needs API {exige}")]
    ImportarPedeApiNova {
        /// A API que o manifesto declara.
        api: u32,
        /// A primeira que aceita o poder.
        exige: u32,
    },

    /// **`importar` sem `origens`** (ou com a lista vazia): um importador que
    /// não diz de onde lê pediria a internet inteira, e a tela de aceite não
    /// teria o que mostrar.
    #[error("mod declares the `importar` power without `origens`")]
    ImportarSemOrigens,

    /// **`origens` sem o poder `importar`**: quem não importa não faz pedido
    /// pelo produto, e uma lista que nada usa é o autor achando que pediu algo.
    #[error("mod declares `origens` without the `importar` power")]
    OrigensSemImportar,

    /// **Mais origens do que [`MAX_ORIGENS`].**
    #[error("mod declares {quantas} origins, the ceiling is {teto}")]
    OrigensDemais {
        /// Quantas o manifesto traz.
        quantas: usize,
        /// Quantas cabem.
        teto: usize,
    },

    /// **Uma origem que não é um host** ([`origem_bem_formada`]): com esquema,
    /// porta, caminho, maiúscula, `*` ou um endereço IP.
    #[error("mod origin {posicao} is not a bare lowercase host name")]
    OrigemInvalida {
        /// Qual da lista, contando do zero.
        posicao: usize,
    },

    /// A mesma origem duas vezes.
    #[error("mod repeats an origin at position {posicao} of `origens`")]
    OrigemRepetida {
        /// A posição da segunda ocorrência, a partir de 0.
        posicao: usize,
    },

    /// **`importar` sem a metade de cliente.** Quem conduz a importação é o
    /// MOD na janela do proprietário (`SeeleUI.importar`); sem `client` o
    /// poder não tem quem o use.
    #[error("mod declares the `importar` power without a client half")]
    ImportarSemCliente,

    /// **`maquina` sem a metade de servidor.** Quem põe o jogo na máquina é o
    /// servidor que liga o MOD; sem `server` não há quem o ligue nem quem
    /// receba o aceite da pessoa dona da máquina.
    #[error("mod declares `maquina` without a `server` half")]
    MaquinaSemServidor,

    /// A lista de permissões declaradas não passa (`cargos::validar_declaradas`).
    #[error("mod declares invalid permissions: {0}")]
    PermissoesInvalidas(crate::cargos::RecusaDaDeclaracao),

    /// **O `reach` tem mais itens do que o anúncio leva**
    /// ([`crate::control::MAX_REACH_ITENS`]). Recusado na instalação, e não só
    /// no anúncio: instalado, ele era um MOD que nenhum servidor consegue
    /// anunciar.
    #[error("mod declares {quantos} reach items, the ceiling is {teto}")]
    AlcancesDemais {
        /// Quantos o manifesto traz.
        quantos: usize,
        /// Quantos cabem.
        teto: usize,
    },

    /// **Um item do `reach` passa do teto do anúncio**, em bytes UTF-8
    /// ([`crate::control::MAX_REACH_LEN`]).
    #[error("mod reach item {posicao} is {tamanho} bytes, the ceiling is {teto}")]
    AlcanceGrandeDemais {
        /// Qual da lista, contando do zero.
        posicao: usize,
        /// Quantos bytes ele tem.
        tamanho: usize,
        /// Quantos cabem.
        teto: usize,
    },
}

/// **Quantos arquivos um MOD pode declarar.**
///
/// Dezesseis. A mídia de um MOD é ilustração e efeito, e uma lista maior que
/// isto é um acervo — que é outra coisa, com outro custo, e que pediria
/// carregamento por demanda em vez de declaração no manifesto.
pub const TETO_DE_ARQUIVOS: usize = 16;

/// O que um manifesto **diz de si**, mesmo quando ele é recusado.
///
/// # Por que isto existe
///
/// U10 da auditoria de 20/09/2026: «MODs antigos aparecem como hashes
/// compridos, `api-too-old`, versão vazia e 0 B. O usuário perde a identidade
/// do pacote justamente quando precisa atualizá-lo.»
///
/// A recusa era total: um manifesto que não passava não devolvia nada, e a tela
/// ficava com o nome da pasta — um hash de 64 caracteres — e um código de erro.
/// Quem precisava decidir se apagava ou atualizava aquele pacote não tinha o
/// nome dele nem a versão.
///
/// A recusa continua total **para executar**: nada aqui faz um pacote de API 2
/// rodar. O que ela deixa de ser é total para **descrever**, e são duas
/// perguntas diferentes.
///
/// Só os três campos que uma pessoa usa para reconhecer um pacote, e nenhum que
/// o produto vá obedecer: nem `client`, nem `arquivos`, nem `reach`. Um
/// manifesto recusado não autoriza nada, e ler dele um caminho de arquivo seria
/// justamente autorizar.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct ComoEleSeChama {
    /// `autor/nome`, como o manifesto o escreve.
    #[serde(default)]
    pub id: String,
    /// A versão que o autor declara.
    #[serde(default)]
    pub version: String,
    /// A API que ele pede. Zero quando o campo falta ou não é número.
    #[serde(default)]
    pub api: u32,
    /// Se ele declara a porta do tema (`"tema": true`). Falso quando a chave
    /// falta, como no [`Manifest`].
    #[serde(default)]
    pub tema: bool,
}

/// Lê só o que um manifesto diz de si, sem validar nada.
///
/// **Nunca falha**: um JSON quebrado devolve os campos vazios, que é a mesma
/// resposta honesta de antes — só que sem levar junto o que dava para ler.
#[must_use]
pub fn como_ele_se_chama(text: &str) -> ComoEleSeChama {
    serde_json::from_str(text).unwrap_or_default()
}

/// Reads a `mod.json`.
///
/// # Errors
///
/// Returns [`Refused`] for malformed JSON, an unknown key, a schema or API
/// this build cannot serve, a malformed identifier, or a MOD with no halves.
pub fn read_manifest(text: &str) -> Result<Manifest, Refused> {
    let manifest: Manifest = serde_json::from_str(text).map_err(|error| Refused::Malformed {
        line: error.line(),
        column: error.column(),
    })?;

    if manifest.schema > MANIFEST_SCHEMA {
        return Err(Refused::SchemaTooNew {
            found: manifest.schema,
            ours: MANIFEST_SCHEMA,
        });
    }
    // **Um conjunto, e não uma igualdade** — ver [`APIS_ACEITAS`]. Depois do
    // corte o conjunto é só a 6: as 3, 4 e 5 são da linha do Servidor 0.15.
    if manifest.api > MOD_API_VERSION {
        return Err(Refused::ApiTooNew {
            wanted: manifest.api,
            ours: MOD_API_VERSION,
        });
    }
    if !APIS_ACEITAS.contains(&manifest.api) {
        return Err(Refused::ApiTooOld {
            wanted: manifest.api,
            ours: MOD_API_MINIMA,
        });
    }
    if !is_well_formed_id(&manifest.id) {
        return Err(Refused::MalformedId);
    }
    if manifest.client.is_none() && manifest.server.is_none() {
        return Err(Refused::Empty);
    }
    if manifest.tema && manifest.server.is_none() {
        return Err(Refused::TemaSemMetadeDeServidor);
    }
    if !manifest.permissoes.is_empty() && manifest.api < PRIMEIRA_API_COM_PERMISSOES {
        return Err(Refused::PermissoesPedemApiNova {
            api: manifest.api,
            exige: PRIMEIRA_API_COM_PERMISSOES,
        });
    }
    crate::cargos::validar_declaradas(&manifest.permissoes)
        .map_err(Refused::PermissoesInvalidas)?;
    // A ordem é a API, depois a vazia, depois a repetida. A chave é lida do
    // texto de novo porque `Manifest::plataformas` não distingue a ausente da
    // `[]`; o texto já passou pelo parser acima, então este não falha.
    let escrita = serde_json::from_str::<SoPlataformas>(text)
        .ok()
        .and_then(|s| s.plataformas);
    if escrita.is_some() && manifest.api < PRIMEIRA_API_COM_PLATAFORMAS {
        return Err(Refused::PlataformasPedemApiNova {
            api: manifest.api,
            exige: PRIMEIRA_API_COM_PLATAFORMAS,
        });
    }
    if escrita.as_ref().is_some_and(Vec::is_empty) {
        return Err(Refused::PlataformasVazias);
    }
    let mut vistas: Vec<Plataforma> = Vec::new();
    for (posicao, plataforma) in manifest.plataformas.iter().enumerate() {
        if vistas.contains(plataforma) {
            return Err(Refused::PlataformaRepetida { posicao });
        }
        vistas.push(*plataforma);
    }
    // Os poderes vêm depois das plataformas, e a ordem é a API, a vazia, a
    // repetida, o lugar (só o app), o caminho da máquina, a máquina sem poder e
    // a porta sem a permissão. A chave é lida do texto pela razão de acima.
    let poderes_escritos = serde_json::from_str::<SoPoderes>(text)
        .ok()
        .and_then(|s| s.poderes);
    // O `importar` e as `origens` pedem a 9, e são conferidos antes da regra
    // geral dos poderes: um `importar` numa 7 ouve «pede a 9», e não «pede a 8».
    let origens_escritas = serde_json::from_str::<SoOrigens>(text)
        .ok()
        .and_then(|s| s.origens);
    let importa = manifest.poderes.contains(&Poder::Importar);
    if (importa || origens_escritas.is_some()) && manifest.api < PRIMEIRA_API_COM_IMPORTAR {
        return Err(Refused::ImportarPedeApiNova {
            api: manifest.api,
            exige: PRIMEIRA_API_COM_IMPORTAR,
        });
    }
    if (poderes_escritos.is_some() || manifest.maquina.is_some())
        && manifest.api < PRIMEIRA_API_COM_PODERES
    {
        return Err(Refused::PoderesPedemApiNova {
            api: manifest.api,
            exige: PRIMEIRA_API_COM_PODERES,
        });
    }
    if poderes_escritos.as_ref().is_some_and(Vec::is_empty) {
        return Err(Refused::PoderesVazios);
    }
    let mut poderes_vistos: Vec<Poder> = Vec::new();
    for (posicao, poder) in manifest.poderes.iter().enumerate() {
        if poderes_vistos.contains(poder) {
            return Err(Refused::PoderRepetido { posicao });
        }
        poderes_vistos.push(*poder);
    }
    if !manifest.poderes.is_empty() && plataformas_efetivas(&manifest) != [Plataforma::App] {
        return Err(Refused::PoderesExigemSoOApp);
    }
    if let Some(maquina) = &manifest.maquina {
        if inner_path(&maquina.split('/').collect::<Vec<_>>()).is_none() {
            return Err(Refused::MaquinaForaDoPacote);
        }
        // Só a `porta` e o `programa` são da máquina: uma metade de máquina
        // ao lado de um `importar` sozinho não teria o que fazer.
        if !manifest.poderes.iter().any(|p| p.e_da_maquina()) {
            return Err(Refused::MaquinaSemPoderes);
        }
    }
    if manifest.poderes.contains(&Poder::Porta)
        && !manifest
            .permissoes
            .iter()
            .any(|p| p.acao == crate::tunel::ACAO_ENTRAR_NO_JOGO)
    {
        return Err(Refused::PortaSemEntrarNoJogo);
    }
    // Depois da porta, para o autor ouvir primeiro a permissão que falta e só
    // então a metade: as duas dizem «falta algo», e a ordem é a do guia.
    // O `importar` não pede a metade de máquina (ADR 0077): quem faz a rede é
    // o app, e não o MOD. Os outros poderes, sim.
    if manifest.poderes.iter().any(|p| p.e_da_maquina()) && manifest.maquina.is_none() {
        return Err(Refused::PoderesSemMaquina);
    }
    // As origens: exigidas com `importar` e só com ele, depois a forma.
    if importa && manifest.origens.is_empty() {
        return Err(Refused::ImportarSemOrigens);
    }
    if !importa && origens_escritas.is_some() {
        return Err(Refused::OrigensSemImportar);
    }
    if manifest.origens.len() > MAX_ORIGENS {
        return Err(Refused::OrigensDemais {
            quantas: manifest.origens.len(),
            teto: MAX_ORIGENS,
        });
    }
    for (posicao, origem) in manifest.origens.iter().enumerate() {
        if !origem_bem_formada(origem) {
            return Err(Refused::OrigemInvalida { posicao });
        }
        if manifest
            .origens
            .iter()
            .take(posicao)
            .any(|antes| antes == origem)
        {
            return Err(Refused::OrigemRepetida { posicao });
        }
    }
    if importa && manifest.client.is_none() {
        return Err(Refused::ImportarSemCliente);
    }
    if manifest.maquina.is_some() && manifest.server.is_none() {
        return Err(Refused::MaquinaSemServidor);
    }
    if manifest.arquivos.len() > TETO_DE_ARQUIVOS {
        return Err(Refused::ArquivosDemais {
            quantos: manifest.arquivos.len(),
            teto: TETO_DE_ARQUIVOS,
        });
    }
    for (posicao, arquivo) in manifest.arquivos.iter().enumerate() {
        // O mesmo caminho que a leitura usa, e conferido aqui: uma lista que
        // passasse por esta porta e fosse recusada lá seria um pacote válido
        // com mídia que nunca toca.
        if inner_path(&arquivo.split('/').collect::<Vec<_>>()).is_none() {
            return Err(Refused::ArquivoInvalido { posicao });
        }
    }
    // **Os tetos do anúncio, aqui também** (`control::check_anuncio`): um
    // `reach` que o fio recusaria instalava calado, e o servidor que ligasse o
    // MOD não conseguia anunciá-lo a ninguém.
    if manifest.reach.len() > crate::control::MAX_REACH_ITENS {
        return Err(Refused::AlcancesDemais {
            quantos: manifest.reach.len(),
            teto: crate::control::MAX_REACH_ITENS,
        });
    }
    if let Some((posicao, item)) = manifest
        .reach
        .iter()
        .enumerate()
        .find(|(_, item)| item.len() > crate::control::MAX_REACH_LEN)
    {
        return Err(Refused::AlcanceGrandeDemais {
            posicao,
            tamanho: item.len(),
            teto: crate::control::MAX_REACH_LEN,
        });
    }
    Ok(manifest)
}

#[cfg(test)]
mod testes_de_arquivos {
    use super::*;

    fn manifesto(arquivos: &str) -> String {
        format!(
            r#"{{"schema":1,"id":"a/b","version":"1","api":{MOD_API_VERSION},
                "repo":"https://example.invalid/x","client":"c.js","arquivos":{arquivos}}}"#
        )
    }

    #[test]
    fn um_arquivo_que_sobe_de_pasta_e_recusado_no_manifesto() {
        // Recusado aqui, e não na leitura: um pacote instalado que pede um
        // arquivo de fora a cada sessão é um pacote que não devia ter entrado.
        for fora in [r#"["../fora.wav"]"#, r#"["/etc/senha"]"#, r#"[""]"#] {
            assert_eq!(
                read_manifest(&manifesto(fora)),
                Err(Refused::ArquivoInvalido { posicao: 0 }),
                "aceitou «{fora}»"
            );
        }
        // E diz **qual**: com quinze arquivos na lista, «um deles» não ajuda
        // quem está consertando o pacote.
        assert_eq!(
            read_manifest(&manifesto(r#"["som/a.wav","../fora.wav"]"#)),
            Err(Refused::ArquivoInvalido { posicao: 1 })
        );
    }

    #[test]
    fn a_lista_tem_teto_e_o_teto_diz_os_dois_numeros() {
        let demais = format!(
            "[{}]",
            (0..=TETO_DE_ARQUIVOS)
                .map(|n| format!("\"a{n}.wav\""))
                .collect::<Vec<_>>()
                .join(",")
        );
        assert_eq!(
            read_manifest(&manifesto(&demais)),
            Err(Refused::ArquivosDemais {
                quantos: TETO_DE_ARQUIVOS + 1,
                teto: TETO_DE_ARQUIVOS,
            })
        );
    }

    #[test]
    fn um_manifesto_sem_a_lista_continua_valendo() {
        // O campo nasceu com `default`: um MOD publicado antes dele não
        // declara arquivo nenhum, e não pode passar a ser recusado por isso.
        let antigo = format!(
            r#"{{"schema":1,"id":"a/b","version":"1","api":{MOD_API_VERSION},
                "repo":"https://example.invalid/x","client":"c.js"}}"#
        );
        assert_eq!(read_manifest(&antigo).map(|m| m.arquivos), Ok(Vec::new()));
    }
}

/// `author/name`, both halves non-empty, and nothing that could climb out of a
/// directory.
fn is_well_formed_id(id: &str) -> bool {
    let mut halves = id.split('/');
    let (Some(author), Some(name), None) = (halves.next(), halves.next(), halves.next()) else {
        return false;
    };
    [author, name].iter().all(|half| {
        !half.is_empty()
            && half
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    })
}

/// The identity of a MOD's bytes.
///
/// A server announces `author/name` and a version; this is what proves the
/// bytes are the ones that were reviewed. ADR 0026, alternative 5, is the
/// reason it exists at all: "TLS says which server the file came from, not who
/// produced it".
///
/// Deterministic across machines, which is the whole requirement:
///
/// - **paths are sorted**, because directory order is not a promise any
///   filesystem makes;
/// - **every length is fed in before its bytes**, so `("ab", "c")` and
///   `("a", "bc")` cannot collide;
/// - lengths go in as fixed 8-byte big-endian, so a length is never itself
///   ambiguous.
///
/// Takes `&mut` so the sort happens in place and no caller has to remember to
/// sort first — a caller that forgot would produce a hash that is right on one
/// machine and wrong on the next.
#[must_use]
pub fn content_hash(files: &mut [(String, Vec<u8>)]) -> [u8; 32] {
    files.sort_by(|left, right| left.0.cmp(&right.0));

    let mut hasher = Sha256::new();
    hasher.update((files.len() as u64).to_be_bytes());
    for (path, bytes) in files.iter() {
        hasher.update((path.len() as u64).to_be_bytes());
        hasher.update(path.as_bytes());
        hasher.update((bytes.len() as u64).to_be_bytes());
        hasher.update(bytes);
    }
    hasher.finalize().into()
}

/// The path inside a MOD's own directory, rebuilt from components, or nothing.
///
/// Two callers need exactly this rule and it must not drift between them:
///
/// - the desktop shell, serving a MOD's files under `mod://`;
/// - the server, scoping a MOD's own folder under `mods/<author>/<name>/dados/`.
///
/// A second copy would be two places to fix and one to forget, so it lives in
/// the one crate both are allowed to reach.
///
/// # Why refusing beats resolving
///
/// A `..` anywhere is refused rather than resolved, and so is an absolute
/// component, a root, or an empty piece. Resolving is where a path that looks
/// contained stops being contained.
///
/// This has its own tests because of what proving it taught: while the rule
/// lived inside the `mod://` handler, the traversal test passed with the whole
/// rebuilding deleted — another check was catching those paths for another
/// reason, and the guard agreed with its own comment without doing anything.
/// `CLAUDE.md`: "existir não é funcionar".
#[must_use]
pub fn inner_path(parts: &[&str]) -> Option<std::path::PathBuf> {
    use std::path::{Component, Path, PathBuf};

    let mut relative = PathBuf::new();
    for part in parts {
        let mut components = Path::new(part).components();
        match (components.next(), components.next()) {
            (Some(Component::Normal(piece)), None) => relative.push(piece),
            _ => return None,
        }
    }
    Some(relative)
}

// ---------------------------------------------------------------- o anúncio
//
// ADR 0045, «o que quem entra vê, e o que ele pode recusar». O servidor diz o
// que exige **antes** de a pessoa entrar, e quem não aceita não entra.
//
// Estes tipos moram aqui, e não em `control.rs`, pela razão do cabeçalho deste
// módulo: o manifesto é lido nas duas pontas, e `seele-proto` é o único crate
// que `seele-core` e `seele-server` alcançam os dois.

/// Versão do protocolo em que o anúncio de MODs viaja.
///
/// # Por que ela é uma constante separada, e não `PROTOCOL_VERSION`
///
/// Um par que não conhece uma variante **não a ignora**: o postcard indexa
/// variante por posição, e um quadro desconhecido desloca a leitura do fluxo
/// para sempre. Quem manda uma variante nova tem de perguntar antes a versão do
/// par — é o que `session.rs` já faz com o `UplinkLoss` e com as duas mensagens
/// da v4.
///
/// **Este número nasceu em 5 enquanto `PROTOCOL_VERSION` ainda era 4, e isso
/// era deliberado.** Esta entrega e a da malha acrescentavam variantes ao mesmo
/// par de listas ao mesmo tempo; se cada uma subisse a versão global por conta
/// própria, as duas chamariam «5» a vocabulários diferentes — que é exatamente
/// o defeito que o guarda dos ordinais em `control.rs` existe para pegar, e que
/// já custou uma tela preta sem mensagem nenhuma. Enquanto isso o portão ficava
/// **dormente**, porque não teria a quem proteger: nenhuma conexão negocia acima
/// da versão global, então não existia par capaz de aceitar, e recusar quem não
/// alcança seria recusar todo mundo.
///
/// **O contrato está cumprido desde 14/09/2026.** As duas entregas se juntaram,
/// as variantes das duas convivem numa ordem única,
/// [`crate::version::PROTOCOL_VERSION`] subiu para 5 **uma vez só**, e esta
/// constante continuou em 5 — como estava escrito que aconteceria, e nada além
/// disso. Nenhuma linha de código precisou mudar aqui nem no portão: o teste
/// abaixo e `o_anuncio_alcanca_alguem` comparam as duas, e a comparação virou
/// verdadeira sozinha.
///
/// **O que mudou para quem usa:** habilitar um MOD num servidor passou a valer
/// no fio. Quem entra recebe a lista antes de entrar e pode recusar; quem recusa
/// não entra. Antes, ligar o interruptor gravava a exigência e não trancava
/// ninguém — e a casca **tinha como** dizer isso, por
/// `seele_server::mods::anuncio::exigencia_vale_na_rede`, que chega a ela junto
/// com a lista de MODs instalados. O campo já viaja até a casca — `ModNaTela`
/// em `apps/seele-app/src/main.rs` o carrega em toda resposta de
/// `mods_instalados` —, mas o frontend ainda não o desenha:
/// `apps/seele-app/ui/base.js` lê dessa lista só `enabled` e `client`, para
/// carregar os scripts. Então quem hospeda continua sem ver o efeito do
/// interruptor, não por falta do dado e sim por falta da tela. A pendência #39,
/// que esperava esta subida, fechou em 14/09/2026; a tela que falta ganhou
/// endereço próprio na pendência #44, e a tela de aceite — do outro lado do fio
/// — segue no fim da #39.
///
/// **Ela continua sendo uma constante separada** e não vira um alias de
/// `PROTOCOL_VERSION`: é ela que diz *a partir de qual versão* o anúncio viaja,
/// e na próxima subida global as duas voltam a divergir — 5 aqui, 6 lá — sem que
/// o anúncio precise de nada. Ver
/// `seele_server::mods::anuncio::o_anuncio_alcanca_alguem` e
/// `docs/superpowers/specs/2026-09-10-anuncio-e-aceite-de-mods.md`.
pub const VERSAO_DO_ANUNCIO: u8 = 5;

/// Quantos dígitos tem um hash de conteúdo escrito em hexadecimal.
pub const HASH_EM_HEX_LEN: usize = 64;

/// Um MOD que este servidor exige, como ele atravessa o fio.
///
/// # O que cada campo está aqui para responder
///
/// Os três primeiros são **identidade**: quem é, qual versão, e quais bytes. O
/// hash é o que prova; o nome é conveniência (ADR 0026, alternativa 5).
///
/// Os três últimos existem para a **tela de aceite**, e não para o servidor:
/// ADR 0045 exige que a pessoa leia «nome, autor, versão, repositório, e o
/// `reach` declarado» *antes* de qualquer byte ser baixado. Sem eles no
/// anúncio, a única forma de a tela saber o que o MOD alcança seria baixá-lo
/// primeiro — o que é decidir antes de perguntar.
///
/// **Nada aqui pode divergir do hash sem que o hash mude**, e é a propriedade
/// que faz o anúncio valer alguma coisa: `repo`, `reach` e a metade de servidor
/// saem do `mod.json`, e o `mod.json` está dentro de [`content_hash`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModAnunciado {
    /// `autor/nome`.
    pub id: String,
    /// A versão que o autor declara.
    pub version: String,
    /// O hash do conteúdo, em hexadecimal minúsculo.
    pub hash: String,
    /// O repositório público. ADR 0045 o torna condição de publicação.
    pub repo: String,
    /// O que este MOD declara alcançar, como o manifesto o escreve.
    pub reach: Vec<String>,
    /// Se este MOD roda na máquina de quem hospeda.
    ///
    /// **É o campo que a tela de aceite não pode omitir.** Um MOD com metade de
    /// servidor alcança o bloco `world` do `api/v1.json` — rede de saída,
    /// relógio e log — a partir da máquina de quem hospeda, e o plano do runtime
    /// nomeia isso como «a parte que a tela de aceite tem de dizer em voz alta».
    ///
    /// Um MOD só de aparência não tem nada disso, e a diferença entre os dois é
    /// a diferença entre repintar uma janela e abrir conexões da casa de
    /// alguém.
    pub no_servidor: bool,
    /// A API de MOD que este MOD pede, como o manifesto dele declara (D-fio-7).
    ///
    /// Com ela, quem entra sabe antes de aceitar se este build roda o MOD, e
    /// um servidor sabe quem recusar antes do convite. **Zero é «não
    /// preenchida»**: no Servidor 1.0 a tabela de MODs habilitados ainda não
    /// guarda a API, e quem a preenche é o lado do servidor, depois. Ela fica
    /// fora de [`identidade_do_conjunto`] porque já está dentro do hash: o
    /// `mod.json` faz parte do conteúdo.
    pub api: u32,
    /// Se o manifesto declara `"tema": true`: a metade de servidor pode pintar
    /// a aparência do servidor inteiro (rascunho da API 6, §9; D-api-8).
    ///
    /// **É para a tela de aceite**, como o [`Self::no_servidor`]: quem aceita um
    /// MOD que muda a aparência de todo mundo tem de saber disso antes de
    /// aceitar. Falso sem a chave. Fica fora de [`identidade_do_conjunto`] pelo
    /// motivo da API: já está dentro do hash, porque o `mod.json` faz parte do
    /// conteúdo.
    pub tema: bool,
}

/// As plataformas efetivas de um MOD do anúncio, antes de a pessoa entrar
/// (protocolo 12).
///
/// Mensagem à parte e não campo de [`ModAnunciado`]: campo novo em mensagem que
/// existe é proibido (ADR 0058), e o anúncio da parte 1 não pôde levá-lo (commit
/// `cf9ac7b6`). O `hash` é o do MOD no anúncio; a lista nunca é vazia.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlataformasDoMod {
    /// O hash do conteúdo do MOD, o mesmo de [`ModAnunciado::hash`].
    pub hash: String,
    /// Onde ele roda, já com a regra «sem a chave, nas duas» aplicada.
    pub plataformas: Vec<Plataforma>,
}

/// Um hash de conteúdo em hexadecimal minúsculo, e nada mais.
///
/// **Tamanho exato e caixa fixa, e não um teto.** O mesmo argumento de
/// `control::check_impressao`, mais um que é só daqui: a identidade do conjunto
/// é calculada sobre este texto, então `ABC…` e `abc…` dariam **duas
/// identidades para os mesmos bytes** — e um aceite guardado deixaria de valer
/// por causa de uma letra maiúscula.
#[must_use]
pub fn e_hash_de_conteudo(texto: &str) -> bool {
    texto.len() == HASH_EM_HEX_LEN
        && texto
            .chars()
            .all(|c| c.is_ascii_digit() || c.is_ascii_lowercase() && c.is_ascii_hexdigit())
}

/// Um hash de 32 bytes em hexadecimal minúsculo.
///
/// Uma implementação só para os dois lados: `seele-core` a reexporta em vez de
/// escrever a segunda, porque duas seriam dois lugares para a formatação
/// derivar — e derivar aqui lê-se como um MOD que mudou.
#[must_use]
pub fn hex(hash: &[u8; 32]) -> String {
    use std::fmt::Write as _;
    hash.iter().fold(String::new(), |mut texto, byte| {
        let _ = write!(texto, "{byte:02x}");
        texto
    })
}

/// A identidade do conjunto que um servidor exige.
///
/// # Por que o conjunto tem identidade própria
///
/// O aceite de quem entra vale para **o conjunto que ele leu**, e não para cada
/// MOD solto. ADR 0045: «um servidor que troca de MOD pergunta de novo». Sem um
/// número que resuma o conjunto inteiro, «trocou» não teria como ser percebido:
/// acrescentar um MOD deixaria os aceites dos outros de pé e a pessoa entraria
/// sem nunca ter lido o novo.
///
/// Deterministica pelas mesmas três regras de [`content_hash`], e pelo mesmo
/// motivo — duas máquinas têm de chegar ao mesmo número:
///
/// - **a lista é ordenada**, porque a ordem do banco não é promessa de ninguém;
/// - **todo tamanho entra antes dos bytes dele**, então `("ab","c")` e
///   `("a","bc")` não colidem;
/// - tamanhos entram como oito bytes big-endian, então um tamanho nunca é ele
///   mesmo ambíguo.
///
/// **Só identidade entra na conta** — `id`, `version` e `hash`. `repo`, `reach`
/// e a metade de servidor saem do `mod.json`, que está dentro do `hash`: incluí-los
/// seria contar a mesma coisa duas vezes, e deixá-los de fora não abre folga
/// nenhuma.
#[must_use]
pub fn identidade_do_conjunto(mods: &mut [ModAnunciado]) -> [u8; 32] {
    mods.sort_by(|esquerda, direita| esquerda.id.cmp(&direita.id));

    let mut hasher = Sha256::new();
    hasher.update((mods.len() as u64).to_be_bytes());
    for anunciado in mods.iter() {
        for campo in [&anunciado.id, &anunciado.version, &anunciado.hash] {
            hasher.update((campo.len() as u64).to_be_bytes());
            hasher.update(campo.as_bytes());
        }
    }
    hasher.finalize().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nenhum_caminho_com_dois_pontos_vira_caminho_interno() {
        for parte in [
            vec!["..", "etc", "passwd"],
            vec!["cliente", "..", "..", "mod.json"],
            vec!["cliente", "../main.js"],
            vec!["/etc", "passwd"],
            vec![""],
            vec!["."],
        ] {
            assert_eq!(
                inner_path(&parte),
                None,
                "`{parte:?}` virou caminho interno"
            );
        }
    }

    #[test]
    fn um_caminho_comum_vira_caminho_interno() {
        assert_eq!(
            inner_path(&["cliente", "main.js"]),
            Some(std::path::PathBuf::from("cliente").join("main.js"))
        );
    }

    fn manifesto_minimo() -> String {
        format!(
            r#"{{
                "schema": {MANIFEST_SCHEMA},
                "id": "seele/exemplo",
                "version": "1.0.0",
                "api": {MOD_API_VERSION},
                "repo": "https://github.com/seele/exemplo",
                "reach": ["dom"],
                "state": 1,
                "client": "cliente/main.js"
            }}"#
        )
    }

    #[test]
    fn um_manifesto_completo_e_lido() {
        let lido = read_manifest(&manifesto_minimo()).expect("manifesto válido recusado");
        assert_eq!(lido.id, "seele/exemplo");
        assert_eq!(lido.client.as_deref(), Some("cliente/main.js"));
        assert_eq!(lido.server, None);
    }

    /// Chave desconhecida é recusada, e o motivo é do ADR 0029 e sobrevive no 0045.
    ///
    /// `vesion` com um `s` a menos instalaria calado um MOD sem versão, e o
    /// autor nunca ficaria sabendo. Recusar é a única forma de retorno que um
    /// autor de MOD tem.
    #[test]
    fn uma_chave_desconhecida_e_recusada() {
        let texto = manifesto_minimo().replace("\"version\"", "\"vesion\"");
        assert!(matches!(
            read_manifest(&texto),
            Err(Refused::Malformed { .. })
        ));
    }

    #[test]
    fn um_esquema_do_futuro_e_recusado_com_os_dois_numeros() {
        let texto = manifesto_minimo().replace(
            &format!("\"schema\": {MANIFEST_SCHEMA}"),
            &format!("\"schema\": {}", MANIFEST_SCHEMA + 1),
        );
        assert_eq!(
            read_manifest(&texto),
            Err(Refused::SchemaTooNew {
                found: MANIFEST_SCHEMA + 1,
                ours: MANIFEST_SCHEMA,
            })
        );
    }

    /// ADR 0045: «o MOD não carrega, e diz» — nomeando os dois números.
    #[test]
    fn uma_api_do_futuro_e_recusada_com_os_dois_numeros() {
        let texto = manifesto_minimo().replace(
            &format!("\"api\": {MOD_API_VERSION}"),
            &format!("\"api\": {}", MOD_API_VERSION + 1),
        );
        assert_eq!(
            read_manifest(&texto),
            Err(Refused::ApiTooNew {
                wanted: MOD_API_VERSION + 1,
                ours: MOD_API_VERSION,
            })
        );
    }

    /// **As APIs 3, 4 e 5 são recusadas com `ApiTooOld`** — o corte da API 6
    /// (tarefa 13 do plano da F3; rascunho, §2).
    ///
    /// A 6 é uma ruptura: `regiao` e `cartoes` saíram (decisão do dono de
    /// 08/10), e um pacote da 5 não tem o que chamar aqui. Quem roda as APIs
    /// 3, 4 e 5 é a linha do Servidor 0.15, pelo launcher. A recusa é pelo
    /// nome, com a API que o pacote pede e a mais velha que este build roda,
    /// para a gestão dizer «este MOD é de uma API que este app não roda mais».
    ///
    /// A conferência continua sendo por conjunto (`APIS_ACEITAS`), e não por
    /// igualdade: uma API 7 que só acrescente entra no conjunto sem tirar a 6.
    #[test]
    fn as_apis_3_4_e_5_sao_recusadas_com_api_too_old() {
        for velha in [3, 4, 5] {
            let texto = manifesto_minimo().replace(
                &format!("\"api\": {MOD_API_VERSION}"),
                &format!("\"api\": {velha}"),
            );
            assert_eq!(
                read_manifest(&texto),
                Err(Refused::ApiTooOld {
                    wanted: velha,
                    ours: 6
                }),
                "a API {velha} devia ser recusada pelo nome depois do corte"
            );
        }
    }

    /// E a API 2 não volta: ela executava na janela, e o ADR 0049 diz por que
    /// não há caminho de volta disso.
    #[test]
    fn a_api_que_rodava_na_janela_nao_volta() {
        let texto =
            manifesto_minimo().replace(&format!("\"api\": {MOD_API_VERSION}"), "\"api\": 2");
        assert_eq!(
            read_manifest(&texto),
            Err(Refused::ApiTooOld {
                wanted: 2,
                ours: MOD_API_MINIMA,
            })
        );
    }

    /// **Só a API 6 tem capacidades neste build** (o corte; tarefa 13 do plano
    /// da F3). Um braço da 3, da 4 ou da 5 que voltasse daria a um pacote velho
    /// o que este build não executa mais.
    #[test]
    fn cada_versao_tem_as_capacidades_dela() {
        for velha in [2, 3, 4, 5] {
            assert!(
                capacidades_da_api(velha).is_empty(),
                "a API {velha} voltou a ter capacidades depois do corte"
            );
        }
        assert!(!capacidades_da_api(6).is_empty());
        assert!(!capacidades_da_api(7).is_empty());
        assert!(!capacidades_da_api(9).is_empty());
        assert!(capacidades_da_api(10).is_empty());
    }

    /// **O conjunto desta linha é um só** (Step 5 do corte): `APIS_ACEITAS`,
    /// `MOD_API_VERSION` e `MOD_API_MINIMA` batem com a entrada da linha deste
    /// build em `APIS_POR_LINHA`, procurada pelo **nome**, e não pela posição.
    /// Um deles escrito à mão de novo, e diferente, reprova aqui.
    #[test]
    fn o_conjunto_desta_linha_e_o_da_tabela_das_linhas() {
        assert_eq!(
            APIS_POR_LINHA[0].0, LINHA_DESTE_BUILD,
            "a primeira entrada é a linha deste build, e APIS_ACEITAS sai dela"
        );
        for (linha, _) in &APIS_POR_LINHA {
            assert!(
                (1..=u8::MAX).any(|n| crate::version::linha_do_protocolo(n) == Some(*linha)),
                "«{linha}» não é nome de linha na tabela congelada do fio"
            );
        }
        let desta: Vec<_> = APIS_POR_LINHA
            .iter()
            .filter(|(linha, _)| *linha == LINHA_DESTE_BUILD)
            .collect();
        assert_eq!(
            desta.len(),
            1,
            "a linha deste build aparece {} vezes na tabela",
            desta.len()
        );
        let apis = desta[0].1;
        assert_eq!(
            APIS_ACEITAS, apis,
            "APIS_ACEITAS divergiu da tabela das linhas"
        );
        assert_eq!(
            Some(&MOD_API_VERSION),
            apis.iter().max(),
            "MOD_API_VERSION não é a mais nova da linha"
        );
        assert_eq!(
            Some(&MOD_API_MINIMA),
            apis.iter().min(),
            "MOD_API_MINIMA não é a mais velha da linha"
        );
        // E a tabela tem forma: cada linha uma vez, cada uma com alguma API.
        for (i, (linha, apis)) in APIS_POR_LINHA.iter().enumerate() {
            assert!(!apis.is_empty(), "a linha {linha} não tem API nenhuma");
            assert!(
                APIS_POR_LINHA
                    .iter()
                    .skip(i + 1)
                    .all(|(outra, _)| outra != linha),
                "a linha {linha} aparece duas vezes"
            );
        }
        assert_eq!(apis_de_toda_linha(), vec![9, 8, 7, 6, 5, 4, 3]);
    }

    /// **A API 6 continua como saiu** (o corte; tarefa 13 do plano da F3), e a
    /// 0.17 a roda ao lado da 7. A 6 foi uma ruptura: `regiao` e `cartoes`
    /// saíram (decisão do dono de 08/10), e o MOD que os usava reescreveu para
    /// as regiões e os pontos de contribuição. A lista dela é a de sempre, e
    /// não ganha a capacidade da 7.
    #[test]
    fn a_api_6_continua_como_saiu() {
        assert_eq!(MOD_API_MINIMA, 6);
        assert!(APIS_ACEITAS.contains(&6), "a 0.17 deixou de rodar a API 6");
        let seis = capacidades_da_api(6);
        for nome in [
            "superficies",
            "contribuicoes",
            "estilos",
            "classes",
            "volume",
            "arquivo",
            "tema",
            "retrato",
            "eventos-da-tela",
            "aviso-do-servidor",
        ] {
            assert!(seis.contains(&nome), "a API 6 sem «{nome}»");
        }
        for nome in ["regiao", "cartoes"] {
            assert!(
                !seis.contains(&nome),
                "«{nome}» saiu da API 6 (decisão do dono de 08/10)"
            );
        }
        assert_eq!(
            seis.len(),
            10,
            "a API 6 tem uma capacidade que o rascunho não lista"
        );
        assert!(!seis.contains(&"acoes"), "a API 6 ganhou a capacidade da 7");
    }

    /// **A 7 alarga a 6** (E8 da 0.17): a 6 inteira, na mesma ordem, mais
    /// `acoes` no fim, e a 8 deste build ainda a roda.
    #[test]
    fn a_api_7_alarga_a_6() {
        assert_eq!(MOD_API_VERSION, 9);
        assert_eq!(APIS_ACEITAS, &[9, 8, 7, 6]);
        assert_eq!(PRIMEIRA_API_COM_PERMISSOES, 7);
        let sete = capacidades_da_api(7);
        assert_eq!(&sete[..sete.len() - 1], capacidades_da_api(6));
        assert_eq!(sete.last(), Some(&"acoes"));
    }

    fn com_api(api: u32, extra: &str) -> String {
        manifesto_minimo().replace(
            &format!("\"api\": {MOD_API_VERSION},"),
            &format!("\"api\": {api},{extra}"),
        )
    }

    const PERMISSOES: &str =
        r#" "permissoes": [{"acao": "fechar-mesa", "nome": "Fechar a mesa"}],"#;

    /// **Um MOD da API 6 continua rodando na 0.17, sem permissões**, e um da 7
    /// lê as que declara.
    #[test]
    fn a_api_6_roda_sem_permissoes_e_a_7_as_le() {
        let seis = read_manifest(&com_api(6, "")).expect("um MOD da API 6 foi recusado na 0.17");
        assert!(seis.permissoes.is_empty());
        let sete = read_manifest(&com_api(7, PERMISSOES)).expect("um MOD da API 7 foi recusado");
        assert_eq!(sete.permissoes.len(), 1);
        assert_eq!(sete.permissoes[0].acao, "fechar-mesa");
        assert!(!sete.permissoes[0].todos);
        let sete_sem = read_manifest(&com_api(7, "")).expect("a 7 sem permissões foi recusada");
        assert!(sete_sem.permissoes.is_empty());
    }

    /// **A API 8 lê `plataformas` e a 7 continua rodando** (E1 da API 8): sem a
    /// chave o MOD roda nas duas, e é o caso de todo MOD que já existe.
    #[test]
    fn a_api_8_le_plataformas_e_a_7_continua_rodando() {
        let oito = read_manifest(&com_api(8, r#" "plataformas": ["app"],"#)).expect("8");
        assert_eq!(oito.plataformas, vec![Plataforma::App]);
        assert_eq!(plataformas_efetivas(&oito), vec![Plataforma::App]);
        let sem = read_manifest(&com_api(8, "")).expect("8 sem a chave");
        assert_eq!(
            plataformas_efetivas(&sem),
            vec![Plataforma::App, Plataforma::Navegador]
        );
        assert!(read_manifest(&com_api(7, "")).is_ok());
        assert_eq!(APIS_ACEITAS, &[9, 8, 7, 6]);
        assert_eq!(capacidades_da_api(8), capacidades_da_api(7));
    }

    const PORTA_COMPLETA: &str = r#" "plataformas": ["app"], "poderes": ["porta"], "maquina": "maquina/main.js",
        "server": "servidor.js",
        "permissoes": [{"acao": "entrar-no-jogo", "nome": "Entrar no jogo", "todos": true}],"#;

    /// **A API 8 lê `poderes` e `maquina`**, e o `tunel` é do poder, e não da
    /// versão: a lista da 8 não muda, e quem a amplia é o manifesto.
    #[test]
    fn a_api_8_le_poderes_e_maquina() {
        let m = read_manifest(&com_api(8, PORTA_COMPLETA)).expect("8");
        assert_eq!(m.poderes, vec![Poder::Porta]);
        assert_eq!(m.maquina.as_deref(), Some("maquina/main.js"));
        assert!(capacidades_do_manifesto(&m).contains(&"tunel"));
        assert!(!capacidades_da_api(8).contains(&"tunel"));
        // Sem poder nenhum, a lista é a da API, palavra por palavra.
        let sem = read_manifest(&com_api(8, "")).expect("8 sem poderes");
        assert!(sem.poderes.is_empty());
        assert_eq!(capacidades_do_manifesto(&sem), capacidades_da_api(8));
    }

    /// **Cada regra dos poderes recusa com o nome dela**, na ordem em que
    /// `read_manifest` as confere.
    #[test]
    fn poderes_fora_das_regras_sao_recusados_com_o_nome() {
        let permissao =
            r#" "permissoes": [{"acao": "entrar-no-jogo", "nome": "Entrar", "todos": true}],"#;
        let recusa = |api: u32, extra: &str| read_manifest(&com_api(api, extra));
        // API 7 com `poderes`, e com `maquina` sozinha: a chave pede a 8.
        assert_eq!(
            recusa(7, r#" "poderes": ["porta"],"#),
            Err(Refused::PoderesPedemApiNova { api: 7, exige: 8 })
        );
        assert_eq!(
            recusa(7, r#" "maquina": "maquina/main.js","#),
            Err(Refused::PoderesPedemApiNova { api: 7, exige: 8 })
        );
        assert_eq!(
            recusa(8, r#" "plataformas": ["app"], "poderes": [],"#),
            Err(Refused::PoderesVazios)
        );
        assert_eq!(
            recusa(
                8,
                r#" "plataformas": ["app"], "poderes": ["porta", "porta"],"#
            ),
            Err(Refused::PoderRepetido { posicao: 1 })
        );
        assert!(matches!(
            recusa(8, r#" "plataformas": ["app"], "poderes": ["voar"],"#),
            Err(Refused::Malformed { .. })
        ));
        // Sem `plataformas` o MOD roda nas duas, e o túnel é do app.
        let sem_plataformas = format!(r#" "poderes": ["porta"], {permissao}"#);
        assert_eq!(
            recusa(8, &sem_plataformas),
            Err(Refused::PoderesExigemSoOApp)
        );
        let as_duas =
            format!(r#" "plataformas": ["app", "navegador"], "poderes": ["porta"], {permissao}"#);
        assert_eq!(recusa(8, &as_duas), Err(Refused::PoderesExigemSoOApp));
        let fora = format!(
            r#" "plataformas": ["app"], "poderes": ["porta"], "maquina": "../x.js", {permissao}"#
        );
        assert_eq!(recusa(8, &fora), Err(Refused::MaquinaForaDoPacote));
        assert_eq!(
            recusa(8, r#" "maquina": "maquina/main.js","#),
            Err(Refused::MaquinaSemPoderes)
        );
        assert_eq!(
            recusa(8, r#" "plataformas": ["app"], "poderes": ["porta"],"#),
            Err(Refused::PortaSemEntrarNoJogo)
        );
        // Outra ação declarada não basta: tem de ser `entrar-no-jogo`.
        assert_eq!(
            recusa(
                8,
                r#" "plataformas": ["app"], "poderes": ["porta"],
                   "permissoes": [{"acao": "fechar-mesa", "nome": "Fechar"}],"#
            ),
            Err(Refused::PortaSemEntrarNoJogo)
        );
    }

    /// **Poder pede a metade de máquina, e ela pede a de servidor.** Sem a
    /// segunda, o pacote instalaria com uma porta que nenhuma máquina serve.
    #[test]
    fn poderes_pedem_metade_de_maquina_e_ela_pede_a_de_servidor() {
        let permissao =
            r#" "permissoes": [{"acao": "entrar-no-jogo", "nome": "Entrar", "todos": true}],"#;
        let recusa = |extra: &str| read_manifest(&com_api(8, extra));
        let sem_maquina = format!(r#" "plataformas": ["app"], "poderes": ["porta"], {permissao}"#);
        assert_eq!(recusa(&sem_maquina), Err(Refused::PoderesSemMaquina));
        let sem_servidor = format!(
            r#" "plataformas": ["app"], "poderes": ["porta"], "maquina": "maquina/main.js", {permissao}"#
        );
        assert_eq!(recusa(&sem_servidor), Err(Refused::MaquinaSemServidor));
        assert!(read_manifest(&com_api(8, PORTA_COMPLETA)).is_ok());
    }

    const IMPORTAR_COMPLETO: &str = r#" "plataformas": ["app"], "poderes": ["importar"],
        "origens": ["discord.com", "cdn.discordapp.com", "media.discordapp.net"],"#;

    /// **A API 9 lê o `importar` e as `origens`** (ADR 0077), sem pedir a
    /// metade de máquina nem a de servidor, e a capacidade `importar` é do
    /// poder, e não da versão.
    #[test]
    fn a_api_9_le_importar_e_origens() {
        let m = read_manifest(&com_api(9, IMPORTAR_COMPLETO)).expect("9 com importar");
        assert_eq!(m.poderes, vec![Poder::Importar]);
        assert_eq!(m.origens.len(), 3);
        assert!(m.maquina.is_none() && m.server.is_none());
        assert!(capacidades_do_manifesto(&m).contains(&"importar"));
        assert!(!capacidades_da_api(9).contains(&"importar"));
        assert_eq!(capacidades_da_api(9), capacidades_da_api(8));
        // A metade de máquina não ganha nada do `importar`.
        assert_eq!(capacidades_da_maquina(&m), vec!["maquina"]);
        // Um MOD da 8 continua lendo.
        assert!(read_manifest(&com_api(8, "")).is_ok());
    }

    /// **Cada regra do `importar` recusa com o nome dela.**
    #[test]
    fn importar_fora_das_regras_e_recusado_com_o_nome() {
        let recusa = |api: u32, extra: &str| read_manifest(&com_api(api, extra));
        assert_eq!(
            recusa(8, IMPORTAR_COMPLETO),
            Err(Refused::ImportarPedeApiNova { api: 8, exige: 9 })
        );
        assert_eq!(
            recusa(7, r#" "origens": ["discord.com"],"#),
            Err(Refused::ImportarPedeApiNova { api: 7, exige: 9 })
        );
        assert_eq!(
            recusa(
                9,
                r#" "poderes": ["importar"], "origens": ["discord.com"],"#
            ),
            Err(Refused::PoderesExigemSoOApp)
        );
        assert_eq!(
            recusa(9, r#" "plataformas": ["app"], "poderes": ["importar"],"#),
            Err(Refused::ImportarSemOrigens)
        );
        assert_eq!(
            recusa(
                9,
                r#" "plataformas": ["app"], "poderes": ["importar"], "origens": [],"#
            ),
            Err(Refused::ImportarSemOrigens)
        );
        assert_eq!(
            recusa(9, r#" "origens": ["discord.com"],"#),
            Err(Refused::OrigensSemImportar)
        );
        let nove: Vec<String> = (0..9).map(|i| format!("\"h{i}.com\"")).collect();
        assert_eq!(
            recusa(
                9,
                &format!(
                    r#" "plataformas": ["app"], "poderes": ["importar"], "origens": [{}],"#,
                    nove.join(",")
                )
            ),
            Err(Refused::OrigensDemais {
                quantas: 9,
                teto: MAX_ORIGENS
            })
        );
        for ruim in [
            "https://discord.com",
            "discord.com:443",
            "discord.com/api",
            "Discord.com",
            "*.discord.com",
            "localhost",
            "127.0.0.1",
            "-x.com",
            "a..com",
        ] {
            assert_eq!(
                recusa(
                    9,
                    &format!(
                        r#" "plataformas": ["app"], "poderes": ["importar"], "origens": ["discord.com", "{ruim}"],"#
                    )
                ),
                Err(Refused::OrigemInvalida { posicao: 1 }),
                "{ruim} passou"
            );
        }
        assert_eq!(
            recusa(
                9,
                r#" "plataformas": ["app"], "poderes": ["importar"], "origens": ["discord.com", "discord.com"],"#
            ),
            Err(Refused::OrigemRepetida { posicao: 1 })
        );
        // Sem a metade de cliente: só servidor.
        let so_servidor = manifesto_minimo()
            .replace(
                r#""client": "cliente/main.js""#,
                r#""server": "servidor.js""#,
            )
            .replace(
                &format!("\"api\": {MOD_API_VERSION},"),
                &format!("\"api\": 9,{IMPORTAR_COMPLETO}"),
            );
        assert_eq!(
            read_manifest(&so_servidor),
            Err(Refused::ImportarSemCliente)
        );
        // A metade de máquina ao lado de um `importar` sozinho não tem poder.
        assert_eq!(
            recusa(
                9,
                &format!(r#"{IMPORTAR_COMPLETO} "maquina": "maquina/main.js", "server": "s.js","#)
            ),
            Err(Refused::MaquinaSemPoderes)
        );
    }

    /// **A metade de máquina não ganha capacidade de tela**: ela não tem
    /// `SeeleUI`, e uma capacidade da API que vazasse para cá prometeria um
    /// chamado que nunca teria onde cair.
    #[test]
    fn a_metade_de_maquina_nao_ganha_capacidade_de_tela() {
        let m = read_manifest(&com_api(8, PORTA_COMPLETA)).expect("8");
        assert_eq!(capacidades_da_maquina(&m), vec!["maquina", "maquina.porta"]);
        for c in capacidades_da_api(8) {
            assert!(!capacidades_da_maquina(&m).contains(c), "{c} vazou");
        }
    }

    /// **O poder `programa` dá `maquina.programa`, e só à metade de máquina**
    /// (API 8 parte 4): o manifesto do MOD de multiplayer, com os dois poderes,
    /// ganha as duas capacidades, e nenhuma metade com tela ganha o programa.
    #[test]
    fn o_poder_programa_da_o_programa_a_metade_de_maquina() {
        let completo = PORTA_COMPLETA.replace(r#"["porta"]"#, r#"["porta", "programa"]"#);
        let m = read_manifest(&com_api(8, &completo)).expect("os dois poderes leem");
        assert_eq!(
            capacidades_da_maquina(&m),
            vec!["maquina", "maquina.porta", "maquina.programa"]
        );
        assert!(!capacidades_do_manifesto(&m)
            .iter()
            .any(|c| c.contains("programa")));
        let so_programa = PORTA_COMPLETA.replace(r#"["porta"]"#, r#"["programa"]"#);
        let m = read_manifest(&com_api(8, &so_programa)).expect("só programa lê");
        assert_eq!(
            capacidades_da_maquina(&m),
            vec!["maquina", "maquina.programa"]
        );
    }

    /// **`plataformas` num manifesto de API anterior à 8 é recusado**, pelo nome
    /// e com os dois números, e não ignorado.
    #[test]
    fn plataformas_sem_a_api_8_sao_recusadas() {
        assert_eq!(
            read_manifest(&com_api(7, r#" "plataformas": ["app"],"#)),
            Err(Refused::PlataformasPedemApiNova { api: 7, exige: 8 })
        );
    }

    /// A lista vazia numa API 7 é recusada pela API, e não pela lista: a 7 não
    /// conhece a chave, e o guia documenta que ela diz isso primeiro.
    #[test]
    fn plataformas_vazias_na_api_7_pedem_a_api_8() {
        assert_eq!(
            read_manifest(&com_api(7, r#" "plataformas": [],"#)),
            Err(Refused::PlataformasPedemApiNova { api: 7, exige: 8 })
        );
    }

    /// **Vazia, repetida ou desconhecida é recusada.** A lista vazia escrita
    /// não é a chave ausente: a ausente quer dizer «roda nas duas», e a vazia
    /// diria «não roda em lugar nenhum», que é um erro do autor.
    #[test]
    fn plataformas_vazias_repetidas_ou_desconhecidas_sao_recusadas() {
        assert_eq!(
            read_manifest(&com_api(8, r#" "plataformas": [],"#)),
            Err(Refused::PlataformasVazias)
        );
        assert_eq!(
            read_manifest(&com_api(8, r#" "plataformas": ["app", "app"],"#)),
            Err(Refused::PlataformaRepetida { posicao: 1 })
        );
        assert!(matches!(
            read_manifest(&com_api(8, r#" "plataformas": ["celular"],"#)),
            Err(Refused::Malformed { .. })
        ));
    }

    /// **Permissões num manifesto que não declara a API 7 são recusadas**, pelo
    /// nome e com os dois números, e não ignoradas.
    ///
    /// Reverter: sem a conferência em `read_manifest`, o `com_api(6, …)` abaixo
    /// é lido com a permissão, e este teste reprova.
    #[test]
    fn permissoes_sem_a_api_7_declarada_sao_recusadas() {
        assert_eq!(
            read_manifest(&com_api(6, PERMISSOES)),
            Err(Refused::PermissoesPedemApiNova { api: 6, exige: 7 })
        );
        // Sem `api` nenhuma, o manifesto inteiro é recusado: a API não se
        // presume.
        let sem_api = com_api(7, PERMISSOES).replace("\"api\": 7,", "");
        assert!(matches!(
            read_manifest(&sem_api),
            Err(Refused::Malformed { .. })
        ));
    }

    /// Uma lista de permissões que não passa na regra dos cargos é recusada
    /// aqui, ao ler o pacote, e não só no servidor.
    #[test]
    fn permissoes_invalidas_sao_recusadas_ao_ler_o_pacote() {
        let repetida =
            r#" "permissoes": [{"acao": "a", "nome": "A"}, {"acao": "a", "nome": "B"}],"#;
        assert!(matches!(
            read_manifest(&com_api(7, repetida)),
            Err(Refused::PermissoesInvalidas(_))
        ));
        let torta = r#" "permissoes": [{"acao": "Fechar Mesa", "nome": "A"}],"#;
        assert!(matches!(
            read_manifest(&com_api(7, torta)),
            Err(Refused::PermissoesInvalidas(_))
        ));
        let chave_a_mais = r#" "permissoes": [{"acao": "a", "nome": "A", "admin": true}],"#;
        assert!(matches!(
            read_manifest(&com_api(7, chave_a_mais)),
            Err(Refused::Malformed { .. })
        ));
    }

    #[test]
    fn um_identificador_sem_autor_e_recusado() {
        let texto = manifesto_minimo().replace("\"seele/exemplo\"", "\"exemplo\"");
        assert!(matches!(read_manifest(&texto), Err(Refused::MalformedId)));
    }

    /// Um MOD que não declara nenhuma das duas metades não faz nada, e um MOD
    /// que não faz nada instalado em silêncio é a instalação parcial silenciosa
    /// que o ADR 0029 nomeia e o 0045 herda.
    #[test]
    fn um_mod_sem_nenhuma_das_duas_metades_e_recusado() {
        let texto = format!(
            r#"{{"schema":{MANIFEST_SCHEMA},"id":"seele/exemplo","version":"1.0.0",
                "api":{MOD_API_VERSION},"repo":"https://example.invalid/x"}}"#
        );
        assert_eq!(read_manifest(&texto), Err(Refused::Empty));
    }

    /// `reach` e `state` são lidos e ainda não valem nada, e é de propósito.
    ///
    /// ADR 0029, sobre `ansi256` e `ansi16`: «o arquivo que alguém escrever
    /// hoje já está completo no dia em que o produto os ler». Sem eles no
    /// esquema 1, `deny_unknown_fields` recusaria amanhã os manifestos escritos
    /// corretamente hoje — e o esquema só cresce, então não há conserto barato.
    #[test]
    fn reach_e_state_sao_lidos_mesmo_sem_consumidor() {
        let lido = read_manifest(&manifesto_minimo()).expect("manifesto válido recusado");
        assert_eq!(lido.reach, vec!["dom".to_owned()]);
        assert_eq!(lido.state, Some(1));
    }

    /// Um MOD que não pede alcance nenhum é legítimo — um MOD de cor não
    /// alcança nada além do que a janela já lhe dá.
    #[test]
    fn um_manifesto_sem_reach_nem_state_e_lido() {
        let texto = format!(
            r#"{{"schema":{MANIFEST_SCHEMA},"id":"seele/exemplo","version":"1.0.0",
                "api":{MOD_API_VERSION},"repo":"https://example.invalid/x",
                "client":"cliente/main.js"}}"#
        );
        let lido = read_manifest(&texto).expect("manifesto sem os opcionais recusado");
        assert!(lido.reach.is_empty());
        assert_eq!(lido.state, None);
    }

    /// **A porta do tema é o manifesto** (rascunho da API 6, §9): só um MOD que
    /// declara `"tema": true` pode chamar `mundo.tema`. Sem a chave, a porta
    /// fica fechada, e é isso que mantém um MOD de perfil longe da aparência
    /// do servidor sem que ninguém precise lembrar de fechá-la.
    #[test]
    fn a_porta_do_tema_e_lida_do_manifesto_e_fechada_sem_a_chave() {
        let com_a_porta = manifesto_minimo().replace(
            "\"client\": \"cliente/main.js\"",
            "\"client\": \"cliente/main.js\", \"server\": \"servidor/main.js\", \"tema\": true",
        );
        let lido = read_manifest(&com_a_porta).expect("manifesto com a porta do tema recusado");
        assert!(lido.tema, "o manifesto declara a porta e ela não foi lida");

        let sem = read_manifest(&manifesto_minimo()).expect("manifesto válido recusado");
        assert!(
            !sem.tema,
            "sem a chave, a porta do tema tem de ficar fechada"
        );
    }

    /// **A porta do tema sem metade de servidor é recusada pelo nome** (achado
    /// da 17a; tarefa 13 do plano da F3, Step 6b). Quem abre a porta é a
    /// metade de servidor, por `mundo.tema`: um manifesto com `"tema": true` e
    /// sem `server` tinha uma porta que ninguém abre — o tema nunca aparecia,
    /// e quem escreveu o MOD não ficava sabendo.
    #[test]
    fn um_tema_sem_metade_de_servidor_e_recusado() {
        let sem_servidor = manifesto_minimo().replace(
            "\"client\": \"cliente/main.js\"",
            "\"client\": \"cliente/main.js\", \"tema\": true",
        );
        assert_eq!(
            read_manifest(&sem_servidor),
            Err(Refused::TemaSemMetadeDeServidor)
        );
    }

    fn arquivos() -> Vec<(String, Vec<u8>)> {
        vec![
            ("mod.json".to_owned(), b"{}".to_vec()),
            ("cliente/main.js".to_owned(), b"console.log(1)".to_vec()),
        ]
    }

    #[test]
    fn o_mesmo_conteudo_da_o_mesmo_hash() {
        let mut a = arquivos();
        let mut b = arquivos();
        assert_eq!(content_hash(&mut a), content_hash(&mut b));
    }

    /// A ordem em que o disco devolve os arquivos não pode mudar a identidade
    /// de um MOD: um mesmo diretório em duas máquinas tem de dar o mesmo
    /// número, ou a conferência do `mod://` recusa o MOD certo.
    #[test]
    fn a_ordem_dos_arquivos_nao_muda_o_hash() {
        let mut direta = arquivos();
        let mut invertida = arquivos();
        invertida.reverse();
        assert_eq!(content_hash(&mut direta), content_hash(&mut invertida));
    }

    #[test]
    fn um_byte_diferente_da_um_hash_diferente() {
        let mut original = arquivos();
        let mut mexido = arquivos();
        mexido[1].1 = b"console.log(2)".to_vec();
        assert_ne!(content_hash(&mut original), content_hash(&mut mexido));
    }

    /// Sem separador contado, `a/bc` + `d` e `a/b` + `cd` colidiriam, e dois
    /// MODs diferentes teriam a mesma identidade.
    #[test]
    fn mover_bytes_do_nome_para_o_conteudo_muda_o_hash() {
        let mut um = vec![("ab".to_owned(), b"c".to_vec())];
        let mut outro = vec![("a".to_owned(), b"bc".to_vec())];
        assert_ne!(content_hash(&mut um), content_hash(&mut outro));
    }

    /// A primeira coisa que toca texto de terceiro. Totalidade é o ponto —
    /// mesma disciplina de `version::negotiate`.
    #[test]
    fn nenhuma_entrada_causa_panico() {
        for texto in ["", "{", "null", "[]", "{\"schema\":}", "\u{0}"] {
            let _ = read_manifest(texto);
        }
    }
    // ------------------------------------------------- o conjunto anunciado

    fn anunciado(id: &str, version: &str, hash: &str) -> ModAnunciado {
        ModAnunciado {
            id: id.to_owned(),
            version: version.to_owned(),
            hash: hash.to_owned(),
            repo: "https://github.com/seele/exemplo".to_owned(),
            reach: vec!["dom".to_owned()],
            no_servidor: false,
            api: 0,
            tema: false,
        }
    }

    fn conjunto() -> Vec<ModAnunciado> {
        vec![
            anunciado("seele/cor", "1.0.0", &"a1".repeat(32)),
            anunciado("seele/placar", "2.1.0", &"b2".repeat(32)),
        ]
    }

    #[test]
    fn o_mesmo_conjunto_da_a_mesma_identidade() {
        assert_eq!(
            identidade_do_conjunto(&mut conjunto()),
            identidade_do_conjunto(&mut conjunto())
        );
    }

    /// A ordem em que o banco devolve as linhas não pode mudar a identidade: o
    /// aceite que uma pessoa guardou tem de continuar valendo na reconexão
    /// seguinte, e `ORDER BY` não é promessa que atravesse versão de SQLite.
    #[test]
    fn a_ordem_das_linhas_nao_muda_a_identidade() {
        let mut invertido = conjunto();
        invertido.reverse();
        assert_eq!(
            identidade_do_conjunto(&mut conjunto()),
            identidade_do_conjunto(&mut invertido)
        );
    }

    /// ADR 0045: «um servidor que troca de MOD pergunta de novo». Sem isto,
    /// quem já tinha aceito entraria sem nunca ter lido o MOD novo.
    #[test]
    fn acrescentar_um_mod_muda_a_identidade() {
        let mut com_mais_um = conjunto();
        com_mais_um.push(anunciado("seele/tunel", "1.0.0", &"c3".repeat(32)));
        assert_ne!(
            identidade_do_conjunto(&mut conjunto()),
            identidade_do_conjunto(&mut com_mais_um)
        );
    }

    #[test]
    fn tirar_um_mod_muda_a_identidade() {
        let mut com_um_so = vec![conjunto().swap_remove(0)];
        assert_ne!(
            identidade_do_conjunto(&mut conjunto()),
            identidade_do_conjunto(&mut com_um_so)
        );
    }

    /// Subir a versão de um MOD é trocar o MOD, e o aceite anterior não vale.
    #[test]
    fn subir_a_versao_de_um_mod_muda_a_identidade() {
        let mut outra_versao = conjunto();
        outra_versao[0].version = "1.0.1".to_owned();
        assert_ne!(
            identidade_do_conjunto(&mut conjunto()),
            identidade_do_conjunto(&mut outra_versao)
        );
    }

    /// Os mesmos nome e versão com outros bytes é outro MOD, e é o caso que o
    /// nome sozinho não pega — o motivo de o hash existir (ADR 0026,
    /// alternativa 5).
    #[test]
    fn outros_bytes_sob_o_mesmo_nome_mudam_a_identidade() {
        let mut remendado = conjunto();
        remendado[0].hash = "f0".repeat(32);
        assert_ne!(
            identidade_do_conjunto(&mut conjunto()),
            identidade_do_conjunto(&mut remendado)
        );
    }

    /// Sem tamanho contado antes de cada campo, `("ab","c")` e `("a","bc")`
    /// colidiriam — e dois conjuntos diferentes teriam a mesma identidade.
    #[test]
    fn mover_bytes_de_um_campo_para_o_outro_muda_a_identidade() {
        let mut um = vec![anunciado("a/b", "10", "0")];
        let mut outro = vec![anunciado("a/b", "1", "00")];
        assert_ne!(
            identidade_do_conjunto(&mut um),
            identidade_do_conjunto(&mut outro)
        );
    }

    /// `repo` e `reach` saem do `mod.json`, e o `mod.json` está dentro do hash:
    /// contá-los de novo seria contar a mesma coisa duas vezes. Este teste
    /// prende a decisão para que ela não vire acidente.
    #[test]
    fn o_que_o_hash_ja_cobre_nao_entra_na_identidade() {
        let mut outro_repo = conjunto();
        outro_repo[0].repo = "https://example.invalid/outro".to_owned();
        outro_repo[0].reach = vec!["ler".to_owned()];
        outro_repo[0].no_servidor = true;
        assert_eq!(
            identidade_do_conjunto(&mut conjunto()),
            identidade_do_conjunto(&mut outro_repo)
        );
    }

    #[test]
    fn o_hash_de_um_conteudo_e_um_hash_de_conteudo() {
        let mut arquivos = arquivos();
        assert!(e_hash_de_conteudo(&hex(&content_hash(&mut arquivos))));
    }

    /// Caixa fixa, e o motivo não é purismo: a identidade do conjunto é
    /// calculada sobre este texto, então maiúscula e minúscula dariam duas
    /// identidades para os mesmos bytes, e um aceite guardado deixaria de valer
    /// por causa de uma letra.
    #[test]
    fn um_hash_que_nao_e_hexadecimal_minusculo_de_64_e_recusado() {
        for ruim in [
            String::new(),
            "a".repeat(63),
            "a".repeat(65),
            "A1".repeat(32),
            "g1".repeat(32),
            " ".repeat(64),
        ] {
            assert!(!e_hash_de_conteudo(&ruim), "`{ruim}` passou por hash");
        }
    }

    /// O anúncio não saía enquanto a versão global não o alcançasse, e a linha
    /// que decidia isso era uma só. Este teste ficou preso aqui para que a
    /// integração conjunta com a malha fosse uma decisão e não um descuido — e
    /// agora diz a outra metade: a versão global alcançou, e o anúncio vale.
    ///
    /// **A igualdade das duas é o que o guarda protege**, e não o número 5 em
    /// si. Um anúncio acima da global volta a ser dormente; um anúncio abaixo
    /// dela sairia para pares que não sabem lê-lo, e o postcard não ignora uma
    /// variante desconhecida — ele desloca a leitura do fluxo para sempre.
    #[test]
    fn o_anuncio_pede_uma_versao_que_a_global_alcanca() {
        // O anúncio continua pedindo 5 e a global passou a 7: ele pede um
        // **limiar**, e o que o guarda protege é que a global o alcance — não
        // que os dois números sejam iguais. A subida para 7 não mexeu no
        // anúncio, e não devia: nenhuma variante dele mudou.
        assert_eq!(VERSAO_DO_ANUNCIO, 5);
        // `const` e não `assert!` de execução: os dois lados são constantes, e
        // o clippy recusa a afirmação de valor fixo — com razão. O que se quer
        // é que **o compilador** a verifique, e ele verifica: a desigualdade
        // deixa de compilar no dia em que o anúncio pedir mais do que a global
        // entrega, que é exatamente quando ela tem de morder.
        const { assert!(crate::version::PROTOCOL_VERSION >= VERSAO_DO_ANUNCIO) };
        // A desigualdade que importa — `VERSAO_DO_ANUNCIO <= PROTOCOL_VERSION`,
        // sem a qual o portão volta a ser dormente — já está dita pelas duas
        // igualdades acima, e escrevê-la de novo seria uma asserção de valor
        // constante que o clippy recusa com razão. Quem a cobra como relação, e
        // não como par de números, é
        // `version::tests::a_versao_subiu_uma_vez_so_para_a_malha_e_para_os_mods`.
    }
}
