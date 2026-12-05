//! O cliente do celular, a parte que roda em `wasm` (ADR 0057).
//!
//! **Nenhuma linha do protocolo é escrita em JavaScript**
//! (`specs/06-clientes-gui.md:19`). A casca do celular é a mesma `ui/` do
//! desktop, e ela fala JSON com este crate. O `postcard`, o carimbo de versão e
//! a regra da mensagem desconhecida ficam todos aqui, no mesmo `seele-proto` do
//! desktop compilado para `wasm32` (a medição 2 do ADR, em
//! `spikes/proto-em-wasm/`).
//!
//! # Onde mora o `unsafe`
//!
//! Exportar uma função de um `.wasm` pede `unsafe`, e o workspace o proíbe.
//! Este crate tem a exceção do `seele-video` e do `seele-instalador` (emenda de
//! 08/10/2026 ao ADR 0057): `unsafe_code = "deny"` na folha, e o `allow` só em
//! [`fronteira`]. O resto do crate é o núcleo seguro, provado contra os
//! bytes-ouro da F1 (`tests/pelo_fio_2_0.rs`), e a fronteira é provada dentro do
//! `.wasm` pelo `cargo xtask web`.

pub mod cargos;
pub mod chamada;
pub mod comandos;
#[cfg(feature = "conta")]
pub mod conta;
pub mod fluxos;
pub mod fronteira;
pub mod ligacao;
pub mod mods;
pub mod perfil;
pub mod previa;
pub mod sessao;
pub mod tela;
pub mod volume;
pub mod voz;

use seele_proto::control::{
    decode_da_lista, encode_em, ClientMessage, ControlError, Lido, ServerMessage,
};

/// O que um quadro do servidor trouxe, para a casca.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DoServidor {
    /// Uma mensagem que esta build conhece, em JSON.
    Mensagem(String),
    /// Uma variante de um vocabulário mais novo. A casca pula, conta e registra
    /// a primeira, como o desktop (`seele_proto::control::Desconhecidas`).
    Desconhecida {
        /// O ordinal que veio.
        ordinal: u32,
    },
}

/// Por que a ponte não deu conta de um pedido.
#[derive(Debug)]
pub enum ErroDaPonte {
    /// O JSON da casca não é uma mensagem, ou a mensagem não virou JSON.
    Json(String),
    /// O fio recusou: carimbo de outra versão, quadro torto, campo longo demais.
    Fio(ControlError),
}

/// Uma mensagem do cliente, em JSON, para o quadro que vai ao fio.
///
/// O `carimbo` é a versão negociada no `Hello`, e não a desta build: depois
/// dele, os dois lados carimbam com o número que combinaram (adendo de
/// 08/10/2026, §4).
///
/// # Errors
///
/// [`ErroDaPonte::Json`] se o texto não for uma `ClientMessage`, e
/// [`ErroDaPonte::Fio`] se ela não passar na validação ou no teto do quadro.
pub fn codificar_do_cliente(carimbo: u8, json: &str) -> Result<Vec<u8>, ErroDaPonte> {
    let mensagem: ClientMessage =
        serde_json::from_str(json).map_err(|e| ErroDaPonte::Json(e.to_string()))?;
    encode_em(carimbo, &mensagem).map_err(ErroDaPonte::Fio)
}

/// Um quadro do servidor, para o que a casca lê.
///
/// Uma variante desconhecida chega como [`DoServidor::Desconhecida`], e não
/// como erro: o quadro tem comprimento próprio, e pulá-lo não desalinha o
/// próximo.
///
/// # Errors
///
/// [`ErroDaPonte::Fio`] para o carimbo de outra versão
/// (`ControlError::UnsupportedVersion`, com o `found` que a página usa para
/// dizer «Servidor 0.15»), o quadro torto e o grande demais.
pub fn decodificar_do_servidor(quadro: &[u8]) -> Result<DoServidor, ErroDaPonte> {
    match decode_da_lista::<ServerMessage>(quadro).map_err(ErroDaPonte::Fio)? {
        Lido::Mensagem(mensagem) => serde_json::to_string(&mensagem)
            .map(DoServidor::Mensagem)
            .map_err(|e| ErroDaPonte::Json(e.to_string())),
        Lido::Desconhecida { ordinal } => Ok(DoServidor::Desconhecida { ordinal }),
    }
}

/// Um link do navegador, lido com as regras da página (`analisar_no_navegador`
/// da F1), para a casca: `{"link": …}` ou `{"erro": "<variante>"}`.
///
/// O erro sai pelo nome da variante de `ErroDoNavegador`, que é o vocabulário
/// da página. `"OutraLinha"` é o link de um Servidor de outra linha (a 0.16,
/// ou anterior), com o `versao` do `v=` quando o link o traz: é por ele que a
/// página diz «abra a 0.16» sem discar. Um corpo de convite torto sai como
/// `"Convite"`, com o `ErroDeUri` em `detalhe`.
///
/// O `bilhete` é o do `enc=`: o ponto de encontro (o STUN e o sinal da página,
/// contrato da 0.17, D7 e D8) e a escuta do anfitrião, ou `null`.
#[must_use]
pub fn link_do_navegador(texto: &str, origem: &str) -> serde_json::Value {
    use seele_proto::uri::{analisar_no_navegador, ErroDoNavegador};
    match analisar_no_navegador(texto, origem) {
        Ok(lido) => {
            let convite = lido.convite;
            let bilhete = convite.bilhete.as_ref().map(
                |bilhete| serde_json::json!({ "ponto": bilhete.ponto, "aviso": bilhete.aviso }),
            );
            serde_json::json!({
                "link": {
                    "alvo": convite.alvo,
                    "alternativos": convite.alternativos,
                    "impressao": convite.impressao_digital,
                    "convite": convite.token,
                    "sala": convite.voice_room,
                    "versao": convite.versao,
                    "bilhete": bilhete,
                    // O segredo do convite com a chave (`cego=`, ADR 0076):
                    // a página o leva ao chaveiro, e a nenhum outro lugar.
                    "cego": convite
                        .segredo_cego
                        .map(|segredo| seele_proto::cego::segredo_para_o_link(&segredo.0)),
                }
            })
        }
        Err(ErroDoNavegador::Convite(detalhe)) => {
            serde_json::json!({ "erro": "Convite", "detalhe": format!("{detalhe:?}") })
        }
        Err(ErroDoNavegador::OutraLinha { versao }) => {
            serde_json::json!({ "erro": "OutraLinha", "versao": versao })
        }
        Err(outro) => serde_json::json!({ "erro": format!("{outro:?}") }),
    }
}

/// O que um texto colado é, pela função do desktop
/// (`seele_sessao::entrada::ler_entrada`, a mesma que o `seele-core`
/// reexporta), para a casca: `{"Endereco": "…"}`, `{"Convite": "…"}`,
/// `{"Codigo": "XXXX-XXXX-XXXX-XXXX"}`, `"CodigoComErro"`, e as duas do código
/// de um servidor (ADR 0069):
///
/// - `{"CodigoDoServidor": {"codigo": "XXXXX-XXXXX-XXXXX-XXXXX", "convite":
///   token|null, "cego": segredo|null, "sala": n|null, "versao": v|null, "desta_linha":
///   true|false|null}}`, pelo link curto ou pelo código solto
///   ([`link_curto_json`]);
/// - `{"CodigoDoServidorComErro": {"motivo", "simbolos", "caractere"}}`, com o
///   motivo de `seele_sessao::entrada::MotivoDoCodigoDoServidor`.
///
/// «É o seu código?» e o nome da agenda não são daqui, como no desktop: quem
/// chama compara o código com o desta página.
#[must_use]
pub fn entrada_lida(texto: &str) -> serde_json::Value {
    use seele_sessao::entrada::{ler_entrada, Entrada, MotivoDoCodigoDoServidor};
    match ler_entrada(texto) {
        Entrada::Endereco(endereco) => serde_json::json!({ "Endereco": endereco }),
        Entrada::Convite(convite) => serde_json::json!({ "Convite": convite }),
        Entrada::Codigo(codigo) => serde_json::json!({ "Codigo": codigo.to_string() }),
        Entrada::CodigoComErro => serde_json::json!("CodigoComErro"),
        Entrada::CodigoDoServidor(curto) => {
            serde_json::json!({ "CodigoDoServidor": link_curto_json(&curto) })
        }
        Entrada::CodigoDoServidorComErro(erro) => serde_json::json!({
            "CodigoDoServidorComErro": MotivoDoCodigoDoServidor::de(&erro)
        }),
        Entrada::NomeDoServidor(link) => serde_json::json!({
            "NomeDoServidor": {
                "nome": link.nome.to_string(),
                "convite": link.token,
                "sala": link.voice_room,
                "versao": link.versao,
            }
        }),
    }
}

/// **A conferência de um nome resolvido, na página** (emenda de 03/12/2026 ao
/// ADR 0069): a mesma do app (`seele_core::conta::nomes`), pelo `.wasm`.
///
/// A página busca `GET /v1/resolver/{nome}` e manda aqui
/// `{"link": "seele://nome…", "chave": "<base64url>", "resposta": {nome,
/// codigo, assinatura}}`. Devolve `{"nome", "codigo", "convite_curto"}`, com
/// o convite curto do código e a consulta do link, por onde a página segue
/// como num código de servidor; ou `{"erro"}` com `"NomeInvalido"` (o link não
/// é um nome), `"NomeSemChave"` (sem a chave do serviço) ou `"NomeNaoConfere"`
/// (outro nome, o código que não lê, a assinatura que não é do serviço).
#[must_use]
pub fn nome_conferido(pedido: &str) -> serde_json::Value {
    use seele_proto::codigo_do_servidor::CodigoDoServidor;
    use seele_proto::nome_do_servidor::{conferir_apontamento, NomeDoServidor};
    let erro = |nome: &str| serde_json::json!({ "erro": nome });
    let Ok(pedido) = serde_json::from_str::<serde_json::Value>(pedido) else {
        return erro("NomeInvalido");
    };
    let texto = |valor: &serde_json::Value, campo: &str| {
        valor
            .get(campo)
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let Some(Ok(link)) = seele_proto::uri::convite_por_nome_do_texto(&texto(&pedido, "link"))
    else {
        return erro("NomeInvalido");
    };
    let Ok(chave) =
        seele_proto::credencial_premium::chave_publica_do_texto(&texto(&pedido, "chave"))
    else {
        return erro("NomeSemChave");
    };
    let resposta = pedido.get("resposta").unwrap_or(&serde_json::Value::Null);
    let conferido = NomeDoServidor::ler(&texto(resposta, "nome"))
        .ok()
        .filter(|nome| *nome == link.nome)
        .and_then(|_| CodigoDoServidor::ler(&texto(resposta, "codigo")).ok())
        .filter(|codigo| {
            conferir_apontamento(&chave, &link.nome, codigo, &texto(resposta, "assinatura")).is_ok()
        });
    let Some(codigo) = conferido else {
        return erro("NomeNaoConfere");
    };
    let Ok(convite_curto) = link.com_codigo(codigo).link_do_app() else {
        return erro("NomeInvalido");
    };
    serde_json::json!({
        "nome": link.nome.to_string(),
        "codigo": codigo.to_string(),
        "convite_curto": convite_curto,
    })
}

/// Um link curto lido, para a página: `{"codigo", "convite", "cego", "sala",
/// "versao", "desta_linha"}`.
///
/// `cego` é o segredo do convite com a chave (`cego=`, ADR 0076), em
/// base64url, ou `null`: a página o leva ao chaveiro, como o do link completo
/// ([`link_do_navegador`]). Sem ele, quem entra num servidor cego pelo link
/// curto do navegador entrava sem a chave (relato do dono, 05/12).
///
/// `desta_linha` é [`versao_desta_linha`] sobre o `v=`, e `null` sem ele.
/// **A leitura do link curto não recusa outra linha** (ADR 0069): é a página
/// que confere, antes de discar, como confere a do link completo. Um `false`
/// aqui é o `OutraLinha` do link completo.
#[must_use]
pub fn link_curto_json(curto: &seele_proto::uri::LinkCurto) -> serde_json::Value {
    serde_json::json!({
        "codigo": curto.codigo.to_string(),
        "convite": curto.token,
        "cego": curto
            .segredo_cego
            .as_ref()
            .map(|segredo| seele_proto::cego::segredo_para_o_link(&segredo.0)),
        "sala": curto.voice_room,
        "versao": curto.versao,
        "desta_linha": curto.versao.as_deref().map(seele_proto::uri::versao_e_desta_linha),
    })
}

/// **O link curto do endereço da página** (ADR 0069): o fragmento
/// `#XXXXX-XXXXX-XXXXX-XXXXX?convite=…&room=…&v=…`, lido contra `origem`.
///
/// - `{"link_curto": …}` ([`link_curto_json`]) quando é um link curto que
///   abre;
/// - `{"erro": {"motivo", "simbolos", "caractere"}}` quando é um link curto
///   que não abre (cortado, um símbolo estranho, o verificador, outra origem,
///   a consulta fora do fragmento, um campo torto), com o motivo de
///   `seele_sessao::entrada::MotivoDoCodigoDoServidor`;
/// - `{"nao_e_link_curto": true}` para todo o resto: sem fragmento, um
///   fragmento com `fp=` (o link completo, que [`link_do_navegador`] lê), ou
///   um fragmento que não é candidato a código.
#[must_use]
pub fn link_curto(texto: &str, origem: &str) -> serde_json::Value {
    match seele_proto::uri::link_curto_do_texto(texto, origem) {
        Some(Ok(curto)) => serde_json::json!({ "link_curto": link_curto_json(&curto) }),
        Some(Err(erro)) => serde_json::json!({
            "erro": seele_sessao::entrada::MotivoDoCodigoDoServidor::de(&erro)
        }),
        None => serde_json::json!({ "nao_e_link_curto": true }),
    }
}

/// Se a versão do `v=` é da linha desta página
/// (`seele_proto::uri::versao_e_desta_linha`): `{"desta_linha": bool}`.
///
/// O link completo já diz `OutraLinha` na leitura; o link curto não (ADR
/// 0069), e a página pergunta aqui antes de discar.
#[must_use]
pub fn versao_desta_linha(versao: &str) -> serde_json::Value {
    serde_json::json!({ "desta_linha": seele_proto::uri::versao_e_desta_linha(versao.trim()) })
}

/// Os prazos da sessão que a página conta com o `setTimeout`, em
/// milissegundos: os do desktop (`seele_sessao::prazos`), e não cópias em
/// `sessao-web.js`.
#[must_use]
pub fn prazos_da_sessao() -> serde_json::Value {
    use seele_sessao::prazos;
    let ms = |prazo: std::time::Duration| u64::try_from(prazo.as_millis()).unwrap_or(u64::MAX);
    serde_json::json!({
        "volta_da_medida_ms": ms(prazos::VOLTA_DA_MEDIDA),
        "prazo_do_aperto_ms": ms(prazos::PRAZO_DO_APERTO),
        "espera_da_recusa_ms": ms(prazos::ESPERA_DA_RECUSA),
        "folga_do_toque_ms": ms(prazos::FOLGA_DO_TOQUE),
    })
}

/// O corpo do `POST /sinal/1` que a página manda ao ponto do convite (contrato
/// da 0.17, D7): `SEELE-SINAL/1 CHAMA <servidor> <escuta> <U> <candidatos>`,
/// com as marcas tiradas da impressão (`Marcas::do_servidor`), como o
/// anfitrião as registra. **A página não escreve linha do protocolo**: ela
/// passa `{"impressao": hex64, "credencial": U, "candidatos": ["ip:porta", …]}`.
///
/// **Para a sala pessoal de um código** (ADR 0068), `{"codigo": "XXXX-…"}` no
/// lugar da impressão: as marcas saem do código (`Marcas::da_sala`), como a
/// sala as registra, e nenhum convite é preciso.
///
/// **Para o código de um servidor** (ADR 0069), `{"codigo_do_servidor":
/// "XXXXX-…"}` no lugar da impressão: as marcas saem do código
/// (`CodigoDoServidor::marcas`), as mesmas com que o servidor guardado se
/// registra, e o link curto basta.
///
/// `{"corpo": …}`, ou `{"erro": "impressao" | "codigo" | "codigo_do_servidor" |
/// "credencial" | "candidato" | "json"}`.
/// Um candidato que o fio não leva (porta baixa, «qualquer», multicast, escopo)
/// é recusado aqui, e não mandado.
#[must_use]
pub fn sinal_chama(pedido: &str) -> serde_json::Value {
    use seele_proto::encontro::{
        pedido_do_sinal, serve_de_candidato, Chama, Credencial, Marcas, LIMITE_DE_CANDIDATOS,
    };
    let erro = |qual: &str| serde_json::json!({ "erro": qual });
    let Ok(lido) = serde_json::from_str::<serde_json::Value>(pedido) else {
        return erro("json");
    };
    let marcas = if let Some(codigo) = lido.get("codigo_do_servidor") {
        let Some(codigo) = codigo
            .as_str()
            .and_then(|texto| seele_proto::codigo_do_servidor::CodigoDoServidor::ler(texto).ok())
        else {
            return erro("codigo_do_servidor");
        };
        codigo.marcas()
    } else if let Some(codigo) = lido.get("codigo") {
        let Some(codigo) = codigo
            .as_str()
            .and_then(|texto| seele_proto::codigo::Codigo::ler(texto).ok())
        else {
            return erro("codigo");
        };
        Marcas::da_sala(&codigo)
    } else {
        let Some(marcas) = lido
            .get("impressao")
            .and_then(serde_json::Value::as_str)
            .filter(|impressao| impressao.len() == 64)
            .and_then(Marcas::do_servidor)
        else {
            return erro("impressao");
        };
        marcas
    };
    let Some(credencial) = lido
        .get("credencial")
        .and_then(serde_json::Value::as_str)
        .and_then(Credencial::nova)
    else {
        return erro("credencial");
    };
    let mut candidatos = Vec::new();
    for um in lido
        .get("candidatos")
        .and_then(serde_json::Value::as_array)
        .map_or(&[][..], Vec::as_slice)
    {
        let Some(endereco) = um
            .as_str()
            .and_then(|texto| texto.parse::<std::net::SocketAddr>().ok())
            .filter(|endereco| serve_de_candidato(*endereco))
        else {
            return erro("candidato");
        };
        if !candidatos.contains(&endereco) && candidatos.len() < LIMITE_DE_CANDIDATOS {
            candidatos.push(endereco);
        }
    }
    serde_json::json!({
        "corpo": pedido_do_sinal(&Chama {
            servidor: marcas.servidor().clone(),
            escuta: marcas.escuta().clone(),
            credencial,
            candidatos,
        })
    })
}

/// A resposta do ponto ao `POST /sinal/1`, para a página:
/// `{"aqui": {"endereco", "dicas"}}`, `{"ninguem": true}`,
/// `{"recusa": {"motivo", "agora"}}`, `{"calado": true}`, ou
/// `{"erro": "ilegivel"}` para o que não é uma das quatro linhas.
///
/// O `aqui` traz também `"impressao"` (hex64), o terceiro campo do `AQUI`,
/// quando quem atendeu a disse no `ATENDE`. Desde o ADR 0069 o ponto a
/// repassa **para qualquer marca**, e não só para a de uma sala (ADR 0068): a
/// sala pessoal diz a impressão do DTLS dela, e o servidor guardado diz a do
/// certificado longo (a do `fp=`). Um ponto ou um anfitrião de antes não a
/// dizem, e o `aqui` vem sem ela. **É pista, e não prova**: numa sala, quem a
/// autentica é a apresentação, conferida contra o código em
/// [`ligacao::Ligacao::apresentada`]; num servidor achado pelo código, a
/// página a confere contra o código em [`sinal_resposta_do_servidor`] antes de
/// escrevê-la como o `a=fingerprint`, e o DTLS recusa outro certificado.
#[must_use]
pub fn sinal_resposta(corpo: &str) -> serde_json::Value {
    use seele_proto::encontro::{ler_resposta_do_sinal, RespostaDoSinal};
    match ler_resposta_do_sinal(corpo) {
        Some(RespostaDoSinal::Aqui {
            endereco,
            dicas,
            impressao,
        }) => {
            let mut aqui = serde_json::json!({
                "endereco": endereco.to_string(),
                "dicas": dicas.iter().map(ToString::to_string).collect::<Vec<_>>(),
            });
            if let (Some(impressao), Some(campos)) = (impressao, aqui.as_object_mut()) {
                campos.insert(
                    "impressao".to_owned(),
                    serde_json::Value::String(ligacao::hex_de(&impressao)),
                );
            }
            serde_json::json!({ "aqui": aqui })
        }
        Some(RespostaDoSinal::Ninguem) => serde_json::json!({ "ninguem": true }),
        Some(RespostaDoSinal::Recusa { motivo, agora }) => {
            serde_json::json!({ "recusa": { "motivo": motivo.texto(), "agora": agora } })
        }
        Some(RespostaDoSinal::Calado) => serde_json::json!({ "calado": true }),
        None => serde_json::json!({ "erro": "ilegivel" }),
    }
}

/// **Se o código de um servidor confere uma impressão** (ADR 0069): `pedido` é
/// `{"codigo_do_servidor": "XXXXX-…", "impressao": hex64}`, e a resposta,
/// `{"confere": bool}` (`CodigoDoServidor::confere_impressao_hex`), ou
/// `{"erro": "codigo_do_servidor" | "json"}`.
///
/// É por ela que a página reconhece, pelo código, um servidor que já guardou
/// pela impressão de um link completo: a identidade é a mesma, e a chave
/// também. A conta é a do desktop, e não uma cópia em JavaScript.
#[must_use]
pub fn codigo_do_servidor_confere(pedido: &str) -> serde_json::Value {
    let Ok(lido) = serde_json::from_str::<serde_json::Value>(pedido) else {
        return serde_json::json!({ "erro": "json" });
    };
    let Some(codigo) = lido
        .get("codigo_do_servidor")
        .and_then(serde_json::Value::as_str)
        .and_then(|texto| seele_proto::codigo_do_servidor::CodigoDoServidor::ler(texto).ok())
    else {
        return serde_json::json!({ "erro": "codigo_do_servidor" });
    };
    let impressao = lido
        .get("impressao")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    serde_json::json!({ "confere": codigo.confere_impressao_hex(impressao) })
}

/// **A resposta do ponto a quem chamou pelo código de um servidor** (ADR
/// 0069), conferida contra o código: `pedido` é `{"corpo": <a resposta do
/// POST /sinal/1>, "codigo_do_servidor": "XXXXX-…"}`.
///
/// Três desfechos para o `AQUI`, e cada um é uma coisa diferente:
///
/// - `{"aqui": {"endereco", "dicas", "impressao"}}`: **confere**. A impressão
///   começa pelos 95 bits do código, e a página a escreve como o
///   `a=fingerprint` do anfitrião: o DTLS recusa outro certificado.
/// - `{"sem_impressao": true}`: o `AQUI` veio sem o terceiro campo, que é **um
///   ponto de antes do ADR 0069** (ou um servidor de antes dele). Sem
///   impressão não há contra o que fechar o DTLS: quem só tem o código não
///   entra, e o link completo continua entrando. O endereço não vem, como no
///   `nao_confere`: sem impressão conferida, não há o que discar.
/// - `{"nao_confere": {"impressao"}}`: quem atendeu disse uma impressão que
///   **não** começa pelos bits do código — quem ocupou as marcas do código no
///   ponto. O endereço não vem, de propósito: não há o que discar.
///
/// As outras respostas do ponto saem como em [`sinal_resposta`] (`ninguem`,
/// `recusa`, `calado`, `erro: "ilegivel"`), e `{"erro": "codigo_do_servidor"}`
/// ou `{"erro": "json"}` quando o pedido não se lê.
#[must_use]
pub fn sinal_resposta_do_servidor(pedido: &str) -> serde_json::Value {
    use seele_proto::encontro::{ler_resposta_do_sinal, RespostaDoSinal};
    let Ok(lido) = serde_json::from_str::<serde_json::Value>(pedido) else {
        return serde_json::json!({ "erro": "json" });
    };
    let Some(codigo) = lido
        .get("codigo_do_servidor")
        .and_then(serde_json::Value::as_str)
        .and_then(|texto| seele_proto::codigo_do_servidor::CodigoDoServidor::ler(texto).ok())
    else {
        return serde_json::json!({ "erro": "codigo_do_servidor" });
    };
    let corpo = lido
        .get("corpo")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    match ler_resposta_do_sinal(corpo) {
        Some(RespostaDoSinal::Aqui {
            endereco,
            dicas,
            impressao,
        }) => {
            let endereco = endereco.to_string();
            let dicas: Vec<String> = dicas.iter().map(ToString::to_string).collect();
            match impressao {
                Some(impressao) if codigo.confere_impressao(&impressao) => serde_json::json!({
                    "aqui": {
                        "endereco": endereco,
                        "dicas": dicas,
                        "impressao": ligacao::hex_de(&impressao),
                    }
                }),
                Some(impressao) => serde_json::json!({
                    "nao_confere": { "impressao": ligacao::hex_de(&impressao) }
                }),
                None => serde_json::json!({ "sem_impressao": true }),
            }
        }
        _ => sinal_resposta(corpo),
    }
}

#[cfg(test)]
mod o_sinal {
    #![allow(clippy::indexing_slicing, reason = "num teste, o pânico é o relatório")]
    use super::*;

    #[test]
    fn os_prazos_que_a_pagina_conta_sao_os_do_desktop() {
        assert_eq!(
            prazos_da_sessao(),
            serde_json::json!({
                "volta_da_medida_ms": 250,
                "prazo_do_aperto_ms": 10_000,
                "espera_da_recusa_ms": 1_000,
                "folga_do_toque_ms": 5_000,
            })
        );
    }

    #[test]
    fn o_texto_colado_e_lido_pela_funcao_do_desktop() {
        let fp = "ab".repeat(32);
        let origem = seele_proto::uri::ORIGEM_DO_NAVEGADOR;
        // Um convite do app é convite também aqui: a página diz que não é um
        // link do navegador, e não «endereço sozinho».
        let do_app = format!("seele://192.168.0.7:8383?fp={fp}");
        assert_eq!(
            entrada_lida(&do_app),
            serde_json::json!({ "Convite": do_app })
        );
        assert_eq!(
            entrada_lida(" seele://@CSM7-NBFR-CAYQ-EV4Y "),
            serde_json::json!({ "Codigo": "CSM7-NBFR-CAYQ-EV4Y" })
        );
        assert_eq!(
            entrada_lida("csm7nbfrcayqev4z"),
            serde_json::json!("CodigoComErro")
        );
        assert_eq!(
            entrada_lida("casa.exemplo:8383"),
            serde_json::json!({ "Endereco": "casa.exemplo:8383" })
        );
        // O link da página é endereço para a função do desktop: quem o separa
        // de um endereço é a casca, pelo `analisar_link`.
        let da_pagina = format!("https://{origem}/#host?fp={fp}");
        assert_eq!(
            entrada_lida(&da_pagina),
            serde_json::json!({ "Endereco": da_pagina })
        );
    }

    #[test]
    fn o_erro_de_dominio_aposentado_chega_ao_javascript() {
        let fp = "ab".repeat(32);
        let origem = seele_proto::uri::ORIGEM_DO_NAVEGADOR;
        let antigo = format!("https://web.seele.app.br/#host?fp={fp}");
        assert_eq!(
            link_do_navegador(&antigo, seele_proto::uri::ORIGEM_DO_NAVEGADOR),
            serde_json::json!({"erro": "DominioDescontinuado"})
        );
        let enc =
            format!("https://{origem}/#host?fp={fp}&enc=encontro.seele.app.br/198.51.100.7:41234");
        assert_eq!(
            link_do_navegador(&enc, seele_proto::uri::ORIGEM_DO_NAVEGADOR),
            serde_json::json!({"erro": "Convite", "detalhe": "DominioDescontinuado"})
        );
        let novo = format!("https://{origem}/#host?fp={fp}");
        assert!(
            link_do_navegador(&novo, seele_proto::uri::ORIGEM_DO_NAVEGADOR)
                .get("link")
                .is_some()
        );
    }

    #[test]
    fn a_pagina_monta_o_chama_sem_escrever_linha_e_le_a_resposta() {
        let pedido = serde_json::json!({
            "impressao": "3cbcfb02".repeat(8),
            "credencial": "AbCdEfGhIjKlMnOpQrStUvWxYz012345",
            "candidatos": ["198.51.100.7:51000", "198.51.100.7:51000", "[2001:db8::1]:3478"],
        });
        let feito = sinal_chama(&pedido.to_string());
        assert_eq!(
            feito["corpo"],
            "SEELE-SINAL/1 CHAMA 3cbcfb023cbcfb02s 3cbcfb023cbcfb02e AbCdEfGhIjKlMnOpQrStUvWxYz012345 198.51.100.7:51000,[2001:db8::1]:3478"
        );
        for (campo, valor) in [
            ("impressao", serde_json::json!("curta")),
            ("credencial", serde_json::json!("curta")),
            ("candidatos", serde_json::json!(["198.51.100.7:80"])),
        ] {
            let mut torto = pedido.clone();
            torto[campo] = valor;
            assert!(
                sinal_chama(&torto.to_string()).get("erro").is_some(),
                "{campo}"
            );
        }
        assert_eq!(
            sinal_resposta("SEELE-SINAL/1 AQUI 203.0.113.7:8383 192.168.0.4:8383"),
            serde_json::json!({ "aqui": { "endereco": "203.0.113.7:8383", "dicas": ["192.168.0.4:8383"] } })
        );
        assert_eq!(
            sinal_resposta("SEELE-SINAL/1 CALADO"),
            serde_json::json!({ "calado": true })
        );
        assert_eq!(
            sinal_resposta("SEELE-SINAL/1 RECUSA taxa 9"),
            serde_json::json!({ "recusa": { "motivo": "taxa", "agora": 9 } })
        );
        assert_eq!(
            sinal_resposta("<html>"),
            serde_json::json!({ "erro": "ilegivel" })
        );
    }

    /// **A página chama a sala pessoal de um código** (ADR 0068): as marcas
    /// saem do código, como a sala as registra, e o `AQUI` traz a impressão
    /// DTLS que ela disse.
    #[test]
    fn a_pagina_chama_a_sala_de_um_codigo_e_le_a_impressao_dtls_dela() {
        let codigo = seele_proto::codigo::Codigo::da_chave(&[7; 32]);
        let marcas = seele_proto::encontro::Marcas::da_sala(&codigo);
        let pedido = serde_json::json!({
            "codigo": codigo.to_string(),
            "credencial": "AbCdEfGhIjKlMnOpQrStUvWxYz012345",
            "candidatos": ["198.51.100.7:51000"],
        });
        assert_eq!(
            sinal_chama(&pedido.to_string())["corpo"],
            format!(
                "SEELE-SINAL/1 CHAMA {} {} AbCdEfGhIjKlMnOpQrStUvWxYz012345 198.51.100.7:51000",
                marcas.servidor(),
                marcas.escuta()
            ),
            "as marcas do `CHAMA` não são as que a sala registra"
        );
        // O código como a pessoa o escreve também serve; um torto, não.
        let mut escrito = pedido.clone();
        escrito["codigo"] = serde_json::json!(codigo.to_string().replace('-', "").to_lowercase());
        assert_eq!(
            sinal_chama(&escrito.to_string())["corpo"],
            sinal_chama(&pedido.to_string())["corpo"]
        );
        let mut torto = pedido.clone();
        torto["codigo"] = serde_json::json!("AAAA-AAAA-AAAA-AAAA");
        assert_eq!(
            sinal_chama(&torto.to_string()),
            serde_json::json!({ "erro": "codigo" })
        );

        assert_eq!(
            sinal_resposta(
                "SEELE-SINAL/1 AQUI 203.0.113.7:8385 - WlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlo"
            ),
            serde_json::json!({ "aqui": {
                "endereco": "203.0.113.7:8385",
                "dicas": [],
                "impressao": "5a".repeat(32),
            } })
        );
        // Sem ela (um ponto ou uma sala de antes da 1.0), o `aqui` de sempre.
        assert_eq!(
            sinal_resposta("SEELE-SINAL/1 AQUI 203.0.113.7:8385 -"),
            serde_json::json!({ "aqui": { "endereco": "203.0.113.7:8385", "dicas": [] } })
        );
    }

    /// O código de servidor dos vetores do `seele-proto`, e a impressão dele.
    const DO_SERVIDOR: &str = "7JYFP-0GJV9-SRZ2E-1AVFY";
    const FP: &str = "3cbcfb0212da738f89c156de86eb280adee30fd6b907523b898fedcb2b1de5b9";

    /// **O código de um servidor colado na página** (ADR 0069): a mesma
    /// leitura do desktop, com o que o link curto trouxe e se a versão é desta
    /// linha.
    #[test]
    fn a_pagina_le_o_codigo_de_um_servidor_pela_funcao_do_desktop() {
        let origem = seele_proto::uri::ORIGEM_DO_NAVEGADOR;
        assert_eq!(
            entrada_lida(&format!(
                "https://{origem}/#{DO_SERVIDOR}?convite=7k4m&room=2"
            )),
            serde_json::json!({ "CodigoDoServidor": {
                "codigo": DO_SERVIDOR,
                "convite": "7K4M",
                "cego": null,
                "sala": 2,
                "versao": null,
                "desta_linha": null,
            } })
        );
        // **O convite com a chave de um servidor cego** (relato do dono,
        // 05/12): o `cego=` chega à página, ou quem entra fica sem a chave.
        let segredo = seele_proto::cego::segredo_para_o_link(&[7; 32]);
        assert_eq!(
            entrada_lida(&format!(
                "https://{origem}/#{DO_SERVIDOR}?convite=7k4m&cego={segredo}"
            ))["CodigoDoServidor"]["cego"],
            segredo.as_str()
        );
        assert_eq!(
            entrada_lida("7jyfp0gjv9srz2e1avfy")["CodigoDoServidor"]["codigo"],
            DO_SERVIDOR
        );
        assert_eq!(
            entrada_lida(&format!("https://{origem}/#7JYFP-0GJV9-SRZ2E-1AVF")),
            serde_json::json!({ "CodigoDoServidorComErro": {
                "motivo": "Tamanho", "simbolos": 19, "caractere": null,
            } })
        );
    }

    /// **O fragmento do endereço da página**: o link curto que abre, o que não
    /// abre com o motivo, e o que não é link curto.
    #[test]
    fn a_pagina_le_o_link_curto_do_proprio_endereco() {
        let origem = seele_proto::uri::ORIGEM_DO_NAVEGADOR;
        let desta = seele_proto::version::VERSAO_DO_SERVIDOR;
        let lido = link_curto(
            &format!("https://{origem}/#{DO_SERVIDOR}?v={desta}"),
            origem,
        );
        assert_eq!(lido["link_curto"]["codigo"], DO_SERVIDOR);
        assert_eq!(lido["link_curto"]["desta_linha"], true);
        let outra = link_curto(&format!("https://{origem}/#{DO_SERVIDOR}?v=0.16.2"), origem);
        assert_eq!(
            outra["link_curto"]["desta_linha"], false,
            "o `v=` de outra linha passou como desta: a página discaria para um servidor que \
             não fala com ela"
        );
        assert_eq!(
            link_curto(&format!("https://outra.exemplo/#{DO_SERVIDOR}"), origem),
            serde_json::json!({ "erro": { "motivo": "OutraOrigem", "simbolos": null, "caractere": null } })
        );
        assert_eq!(
            link_curto(
                &format!("https://{origem}/#7JYFP-0GJV9-SRZ2E-1AVFZ"),
                origem
            )["erro"]["motivo"],
            "Verificador"
        );
        for nao in [
            format!("https://{origem}/#host?fp={FP}"),
            format!("https://{origem}/"),
            "seele://casa.exemplo:8383".to_owned(),
        ] {
            assert_eq!(
                link_curto(&nao, origem),
                serde_json::json!({ "nao_e_link_curto": true }),
                "{nao}"
            );
        }
        assert_eq!(
            versao_desta_linha(desta),
            serde_json::json!({ "desta_linha": true })
        );
        assert_eq!(
            versao_desta_linha("0.16.2"),
            serde_json::json!({ "desta_linha": false })
        );
    }

    /// **A página chama o servidor pelo código** (ADR 0069): as marcas do
    /// `CHAMA` são as que o servidor guardado registra, as da impressão
    /// inteira; e o `AQUI` tem três desfechos.
    #[test]
    fn a_pagina_chama_pelo_codigo_do_servidor_e_confere_o_aqui() {
        use seele_proto::encontro::{resposta_do_sinal, Marcas, RespostaDoSinal};
        let Some(marcas) = Marcas::do_servidor(FP) else {
            panic!("a impressão dá marcas");
        };
        let pedido = serde_json::json!({
            "codigo_do_servidor": DO_SERVIDOR.to_lowercase(),
            "credencial": "AbCdEfGhIjKlMnOpQrStUvWxYz012345",
            "candidatos": ["198.51.100.7:51000"],
        });
        assert_eq!(
            sinal_chama(&pedido.to_string())["corpo"],
            format!(
                "SEELE-SINAL/1 CHAMA {} {} AbCdEfGhIjKlMnOpQrStUvWxYz012345 198.51.100.7:51000",
                marcas.servidor(),
                marcas.escuta()
            )
        );
        let mut torto = pedido.clone();
        torto["codigo_do_servidor"] = serde_json::json!("7JYFP-0GJV9-SRZ2E-1AVFZ");
        assert_eq!(
            sinal_chama(&torto.to_string()),
            serde_json::json!({ "erro": "codigo_do_servidor" })
        );

        let endereco = std::net::SocketAddr::from(([203, 0, 113, 7], 8383));
        let aqui = |impressao| {
            resposta_do_sinal(&RespostaDoSinal::Aqui {
                endereco,
                dicas: Vec::new(),
                impressao,
            })
        };
        let conferir = |corpo: String| {
            sinal_resposta_do_servidor(
                &serde_json::json!({ "corpo": corpo, "codigo_do_servidor": DO_SERVIDOR })
                    .to_string(),
            )
        };
        let Some(verdadeira) = seele_proto::codigo_do_servidor::impressao_de_hex(FP) else {
            panic!("o vetor é uma impressão");
        };
        assert_eq!(
            conferir(aqui(Some(verdadeira))),
            serde_json::json!({ "aqui": {
                "endereco": "203.0.113.7:8383", "dicas": [], "impressao": FP,
            } })
        );
        assert_eq!(
            conferir(aqui(None)),
            serde_json::json!({ "sem_impressao": true }),
            "o `AQUI` de um ponto antigo virou outra coisa"
        );
        // Os mesmos 64 bits das marcas, e outro bit entre o 64º e o 95º.
        let mut impostora = verdadeira;
        impostora[10] ^= 0x01;
        assert_eq!(
            conferir(aqui(Some(impostora))),
            serde_json::json!({ "nao_confere": { "impressao": ligacao::hex_de(&impostora) } }),
            "a impressão de quem ocupou as marcas passou na conferência"
        );
        // As outras respostas, como no `sinal_resposta`; e o pedido torto.
        assert_eq!(
            conferir("SEELE-SINAL/1 NINGUEM".into()),
            serde_json::json!({ "ninguem": true })
        );
        assert_eq!(
            conferir("SEELE-SINAL/1 CALADO".into()),
            serde_json::json!({ "calado": true })
        );
        assert_eq!(
            sinal_resposta_do_servidor(
                &serde_json::json!({ "corpo": "SEELE-SINAL/1 CALADO", "codigo_do_servidor": "x" })
                    .to_string()
            ),
            serde_json::json!({ "erro": "codigo_do_servidor" })
        );
        assert_eq!(
            sinal_resposta_do_servidor("não é json"),
            serde_json::json!({ "erro": "json" })
        );
    }

    /// **A página reconhece pelo código um servidor guardado pela impressão**
    /// (revisão do B2): a conta é a do desktop.
    #[test]
    fn a_pagina_confere_o_codigo_contra_uma_impressao_guardada() {
        let pedido = |codigo: &str, impressao: &str| {
            codigo_do_servidor_confere(
                &serde_json::json!({ "codigo_do_servidor": codigo, "impressao": impressao })
                    .to_string(),
            )
        };
        assert_eq!(
            pedido(DO_SERVIDOR, FP),
            serde_json::json!({ "confere": true })
        );
        assert_eq!(
            pedido(&DO_SERVIDOR.to_lowercase(), &FP.to_uppercase()),
            serde_json::json!({ "confere": true })
        );
        assert_eq!(
            pedido(DO_SERVIDOR, &"ab".repeat(32)),
            serde_json::json!({ "confere": false })
        );
        assert_eq!(
            pedido(DO_SERVIDOR, "curta"),
            serde_json::json!({ "confere": false })
        );
        assert_eq!(
            pedido("7JYFP-0GJV9-SRZ2E-1AVFZ", FP),
            serde_json::json!({ "erro": "codigo_do_servidor" })
        );
        assert_eq!(
            codigo_do_servidor_confere("{"),
            serde_json::json!({ "erro": "json" })
        );
    }

    /// **O convite curto `seele://CÓDIGO`** (emenda de 30/11/2026) entra na
    /// página como o link curto, e o convite comum continua convite.
    #[test]
    fn a_pagina_le_o_convite_curto_como_o_link_curto() {
        let origem = seele_proto::uri::ORIGEM_DO_NAVEGADOR;
        let curto = format!("seele://{DO_SERVIDOR}?convite=7k4m&room=2");
        assert_eq!(
            entrada_lida(&curto),
            entrada_lida(&format!(
                "https://{origem}/#{DO_SERVIDOR}?convite=7k4m&room=2"
            ))
        );
        assert_eq!(
            entrada_lida(&curto)["CodigoDoServidor"]["codigo"],
            DO_SERVIDOR
        );
        assert_eq!(link_curto(&curto, origem)["link_curto"]["convite"], "7K4M");
        assert_eq!(
            entrada_lida("seele://7JYFP-0GJV9-SRZ2E-1AVF")["CodigoDoServidorComErro"]["simbolos"],
            19
        );
        // O código válido com um endereço é a mistura que a leitura recusa
        // (revisão do pacote C), e não um convite para uma máquina com esse nome.
        assert_eq!(
            entrada_lida(&format!("seele://{DO_SERVIDOR}?fp={FP}"))["CodigoDoServidorComErro"]
                ["motivo"],
            "MisturaComEndereco"
        );
        let comum = format!("seele://casa.exemplo:8383?fp={FP}");
        assert_eq!(
            entrada_lida(&comum),
            serde_json::json!({ "Convite": comum })
        );
    }

    /// **O convite por nome na página** (emenda de 03/12/2026 ao ADR 0069): a
    /// leitura do desktop, e a conferência da resposta do serviço pelo `.wasm`.
    #[test]
    #[allow(clippy::unwrap_used, reason = "num teste, o pânico é o relatório")]
    fn a_pagina_le_o_nome_e_confere_a_resposta_do_servico() {
        use seele_proto::codigo_do_servidor::CodigoDoServidor;
        use seele_proto::nome_do_servidor::{assinar_apontamento, NomeDoServidor};
        assert_eq!(
            entrada_lida("seele://serginho?convite=7k4m"),
            serde_json::json!({ "NomeDoServidor": {
                "nome": "serginho", "convite": "7K4M", "sala": null, "versao": null,
            } })
        );
        let servico = ed25519_dalek::SigningKey::from_bytes(&[9; 32]);
        let chave = seele_proto::credencial_premium::chave_publica_em_texto(
            &servico.verifying_key().to_bytes(),
        );
        let codigo = CodigoDoServidor::ler(DO_SERVIDOR).unwrap();
        let assinado = |nome: &str| {
            assinar_apontamento(&servico, &NomeDoServidor::ler(nome).unwrap(), &codigo)
        };
        let pedido = |link: &str, chave: &str, nome: &str, assinatura: String| {
            serde_json::json!({
                "link": link,
                "chave": chave,
                "resposta": { "nome": nome, "codigo": DO_SERVIDOR, "assinatura": assinatura },
            })
            .to_string()
        };
        assert_eq!(
            nome_conferido(&pedido(
                "seele://serginho?convite=7k4m",
                &chave,
                "serginho",
                assinado("serginho")
            )),
            serde_json::json!({
                "nome": "serginho",
                "codigo": DO_SERVIDOR,
                "convite_curto": format!("seele://{DO_SERVIDOR}?convite=7K4M"),
            })
        );
        for (link, chave_, nome, assinatura, erro) in [
            (
                "seele://serginho",
                chave.as_str(),
                "outro",
                assinado("outro"),
                "NomeNaoConfere",
            ),
            (
                "seele://serginho",
                chave.as_str(),
                "serginho",
                assinado("outro"),
                "NomeNaoConfere",
            ),
            (
                "seele://serginho",
                "",
                "serginho",
                assinado("serginho"),
                "NomeSemChave",
            ),
            (
                "seele://serginho:8383",
                chave.as_str(),
                "serginho",
                assinado("serginho"),
                "NomeInvalido",
            ),
        ] {
            assert_eq!(
                nome_conferido(&pedido(link, chave_, nome, assinatura))["erro"],
                erro,
                "{link} {nome}"
            );
        }
        assert_eq!(nome_conferido("não é json")["erro"], "NomeInvalido");
    }
}
