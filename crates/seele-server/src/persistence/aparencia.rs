//! O nome, o ícone e o banner que o servidor diz sobre si mesmo.
//!
//! Duas linhas na tabela `configuracao`, pelo critério que a própria migração 2
//! escreveu ao criá-la — «configuração do servidor que não cabe num arquivo,
//! porque muda em tempo de execução e precisa sobreviver a reinício» — e que o
//! teto de anexos do ADR 0027 já reusou sem emenda. Trocar o nome com o servidor
//! no ar é o caso normal, e não o excepcional.
//!
//! # Por que a ausência é o padrão, e não uma linha escrita no primeiro arranque
//!
//! O mesmo desenho de [`super::attachments::quota`]: linha ausente quer dizer «o
//! padrão», e escolher é o que escreve. Duas consequências, e as duas são
//! desejadas. Um servidor que existia antes disto sobe com o nome que a
//! `ServerConfig` sempre lhe deu, sem migração nenhuma tocar nele. E quem nunca
//! escolheu nome segue o que estiver no arranque — trocar o `--nome` da linha de
//! comando volta a valer, em vez de ser silenciosamente vencido por uma linha
//! que ninguém pediu.
//!
//! # O que aqui **não** se confere
//!
//! Permissão. Este módulo escreve; quem pergunta se pode é [`crate::session`],
//! no instante em que o verbo é usado, pelo PERMISSIONS — a mesma divisão que
//! [`super::channels`] explica no cabeçalho dele, e pelo mesmo motivo: o
//! arranque e os testes também escrevem aqui, e nenhum dos dois tem pessoa para
//! conferir.
//!
//! O **formato** do ícone, esse sim, é conferido — mas não aqui. Ele é conferido
//! onde os bytes entram, em `seele_proto::control`, que os recusa nas duas
//! direções: PNG de verdade, lado declarado até
//! `MAX_SERVER_ICON_SIDE`, e no máximo `MAX_SERVER_ICON_LEN` bytes. Repetir a
//! conferência aqui seria uma segunda regra para ficar para trás da primeira.

use anyhow::Result;
use rusqlite::{params, OptionalExtension};
use seele_proto::perfil::ImagemDoPerfil;

use super::Persistence;

/// Onde o nome escolhido mora na tabela `configuracao`.
pub const CHAVE_NOME: &str = "server_nome";

/// Onde o ícone mora.
///
/// Os bytes ficam no banco, e não em arquivo ao lado dele como os anexos do ADR
/// 0027. A diferença que justifica o tratamento diferente é o tamanho: um anexo
/// é medido em megabytes e um banco que os guardasse cresceria sem devolver
/// espaço ao apagá-los, enquanto o ícone tem teto de 8 KiB e é **um só**. Um
/// arquivo à parte custaria um diretório, uma varredura de órfãos e um caso a
/// mais de «a linha existe e os bytes sumiram» — três coisas que os anexos
/// pagam porque não têm escolha, e que uma linha de 8 KiB não paga.
pub const CHAVE_ICONE: &str = "server_icone";

/// Onde mora a **referência** do banner (protocolo 18, SEELE 2.0.2).
///
/// Os bytes não ficam aqui: o banner segue o caminho da capa do perfil, e o
/// arquivo mora em `perfis/<sha256>` (`crate::perfis::imagens`), endereçado
/// pelo conteúdo e com teto de `perfil::TETO_DA_IMAGEM`. Esta linha guarda só
/// a `ImagemDoPerfil` (hash, tipo e tamanho), em JSON. Por isso nenhuma
/// migração: a tabela `configuracao` existe desde a 2, e uma linha ausente é o
/// «sem banner» de todo servidor que já existia.
pub const CHAVE_BANNER: &str = "server_banner";

/// Onde mora a **referência** do ícone animado (protocolo 18, SEELE 2.0.2).
///
/// Pelo mesmo caminho do banner: os bytes em `perfis/<sha256>`, e aqui só o
/// JSON de um [`IconeAnimado`] — a imagem e o SHA-256 do ícone PNG
/// ([`CHAVE_ICONE`]) que ela anima. Nenhuma migração, pela razão do banner.
pub const CHAVE_ICONE_ANIMADO: &str = "server_icone_animado";

/// Onde mora a **escolha do dono sobre a aparência pública** (ADR 0080): se o
/// servidor mostra o nome e as imagens a quem ainda não entrou. Linha ausente
/// é «pública», o padrão; o dono que esconde grava `"0"`. Nenhuma migração,
/// pela razão do banner.
pub const CHAVE_APARENCIA_PUBLICA: &str = "server_aparencia_publica";

/// **A versão animada do ícone, como está guardada**: a imagem e o PNG que
/// ela acompanha.
///
/// O PNG continua sendo o ícone (o `SetServerIcon` de sempre, que todo app
/// entende). Esta é a versão inteira dele, que não cabe nos 8 KiB do quadro
/// de controle. Ela só **vale** ([`icone_animado`]) enquanto o PNG guardado
/// for o que ela diz acompanhar: um ícone trocado por um app 17, ou tirado, a
/// cala sem ninguém precisar se lembrar de apagá-la; e um envio que chega
/// pelo fluxo antes do `SetServerIcon` dele, pelo controle, passa a valer no
/// instante em que o PNG chega.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct IconeAnimado {
    /// A imagem em `perfis/`.
    pub imagem: ImagemDoPerfil,
    /// O SHA-256 do ícone PNG que ela anima.
    pub png: [u8; 32],
}

/// Como este servidor se chama agora.
///
/// `padrao` é o que a [`crate::ServerConfig`] trouxe, e é o que vale enquanto
/// ninguém tiver escolhido. Ver o cabeçalho do módulo.
///
/// # Errors
///
/// Falha se o banco não responder.
pub fn nome(persistence: &Persistence, padrao: &str) -> Result<String> {
    let escolhido: Option<String> = persistence
        .connection()
        .query_row(
            "SELECT valor FROM configuracao WHERE chave = ?1",
            params![CHAVE_NOME],
            |linha| linha.get(0),
        )
        .optional()?;
    // Um nome em branco no banco é tratado como ausência em vez de ser
    // desenhado: nada aqui pode ter escrito um — `definir_nome` recusa —, mas
    // quem tem o arquivo na mão tem um `sqlite3`, e um cabeçalho vazio é pior
    // que o padrão.
    Ok(escolhido
        .filter(|guardado| !guardado.trim().is_empty())
        .unwrap_or_else(|| padrao.to_owned()))
}

/// Escreve o nome escolhido. Devolve o nome aparado, que é o que ficou gravado.
///
/// Apara antes de gravar, como [`super::channels::Channels::rename_voice_room`] apara
/// o nome de uma sala de voz, e recusa o que sobrar em branco. A recusa é aqui **além**
/// de ser no protocolo porque o arranque e a janela de quem hospeda também
/// chamam por aqui, sem passar por quadro nenhum.
///
/// # Errors
///
/// Falha se o nome for branco, ou se o banco não responder.
pub fn definir_nome(persistence: &Persistence, nome: &str) -> Result<String> {
    let nome = nome.trim();
    anyhow::ensure!(!nome.is_empty(), "o nome do servidor não pode ser branco");
    persistence.connection().execute(
        "INSERT INTO configuracao (chave, valor) VALUES (?1, ?2)
         ON CONFLICT(chave) DO UPDATE SET valor = excluded.valor",
        params![CHAVE_NOME, nome],
    )?;
    Ok(nome.to_owned())
}

/// O ícone deste servidor, se ele tiver um.
///
/// # Errors
///
/// Falha se o banco não responder.
pub fn icone(persistence: &Persistence) -> Result<Option<Vec<u8>>> {
    let guardado: Option<Vec<u8>> = persistence
        .connection()
        .query_row(
            "SELECT valor FROM configuracao WHERE chave = ?1",
            params![CHAVE_ICONE],
            |linha| linha.get(0),
        )
        .optional()?;
    // Zero byte é ausência, e não um ícone de tamanho zero: `definir_icone`
    // apaga a linha em vez de escrever vazio, então isto só acontece com quem
    // mexeu no banco à mão — e um quadrado de nada na trilha é pior que
    // nenhum.
    Ok(guardado.filter(|bytes| !bytes.is_empty()))
}

/// Grava o ícone, ou o tira.
///
/// `None` **apaga a linha** em vez de gravar zero byte. A tabela então volta a
/// dizer exatamente o que dizia antes de alguém ter escolhido uma imagem, e não
/// fica um estado a mais — «existe e está vazio» — para todo leitor ter de
/// distinguir de «não existe».
///
/// # Errors
///
/// Falha se o banco não responder.
pub fn definir_icone(persistence: &Persistence, icone: Option<&[u8]>) -> Result<()> {
    let conexao = persistence.connection();
    match icone {
        Some(bytes) => {
            conexao.execute(
                "INSERT INTO configuracao (chave, valor) VALUES (?1, ?2)
                 ON CONFLICT(chave) DO UPDATE SET valor = excluded.valor",
                params![CHAVE_ICONE, bytes],
            )?;
        }
        None => {
            conexao.execute(
                "DELETE FROM configuracao WHERE chave = ?1",
                params![CHAVE_ICONE],
            )?;
        }
    }
    Ok(())
}

/// O banner deste servidor, se ele tiver um: a referência do arquivo em
/// `perfis/`.
///
/// Uma linha que não se lê como referência (escrita à mão, ou de uma versão
/// que um dia guarde outra coisa) é tratada como ausência, com aviso: uma
/// aparência nunca custa a conexão de ninguém.
///
/// # Errors
///
/// Falha se o banco não responder.
pub fn banner(persistence: &Persistence) -> Result<Option<ImagemDoPerfil>> {
    let guardado: Option<String> = persistence
        .connection()
        .query_row(
            "SELECT valor FROM configuracao WHERE chave = ?1",
            params![CHAVE_BANNER],
            |linha| linha.get(0),
        )
        .optional()?;
    Ok(guardado.and_then(|texto| match serde_json::from_str(&texto) {
        Ok(imagem) => Some(imagem),
        Err(erro) => {
            tracing::warn!(%erro, "a referência do banner no banco não se lê; seguindo sem banner");
            None
        }
    }))
}

/// Grava a referência do banner, ou a tira, e devolve o hash da anterior —
/// para quem chama apagar o arquivo que ficou solto, **depois** desta
/// escrita. `None` apaga a linha, como em [`definir_icone`].
///
/// # Errors
///
/// Falha se o banco não responder.
pub fn definir_banner(
    persistence: &Persistence,
    banner: Option<&ImagemDoPerfil>,
) -> Result<Option<[u8; 32]>> {
    let anterior = self::banner(persistence)?.map(|imagem| imagem.hash);
    let conexao = persistence.connection();
    match banner {
        Some(imagem) => {
            conexao.execute(
                "INSERT INTO configuracao (chave, valor) VALUES (?1, ?2)
                 ON CONFLICT(chave) DO UPDATE SET valor = excluded.valor",
                params![CHAVE_BANNER, serde_json::to_string(imagem)?],
            )?;
        }
        None => {
            conexao.execute(
                "DELETE FROM configuracao WHERE chave = ?1",
                params![CHAVE_BANNER],
            )?;
        }
    }
    Ok(anterior)
}

/// O ícone animado guardado, valendo ou não. Uma linha ilegível é ausência,
/// com aviso, como no [`banner`].
///
/// # Errors
///
/// Falha se o banco não responder.
pub fn icone_animado_guardado(persistence: &Persistence) -> Result<Option<IconeAnimado>> {
    let guardado: Option<String> = persistence
        .connection()
        .query_row(
            "SELECT valor FROM configuracao WHERE chave = ?1",
            params![CHAVE_ICONE_ANIMADO],
            |linha| linha.get(0),
        )
        .optional()?;
    Ok(guardado.and_then(|texto| match serde_json::from_str(&texto) {
        Ok(icone) => Some(icone),
        Err(erro) => {
            tracing::warn!(%erro, "a referência do ícone animado no banco não se lê; seguindo sem ela");
            None
        }
    }))
}

/// **O ícone animado que vale agora**: o guardado, se o PNG guardado é o que
/// ele acompanha; `None` sem ícone, sem versão animada, ou com outro PNG.
///
/// # Errors
///
/// Falha se o banco não responder.
pub fn icone_animado(persistence: &Persistence) -> Result<Option<ImagemDoPerfil>> {
    let Some(guardado) = icone_animado_guardado(persistence)? else {
        return Ok(None);
    };
    let Some(png) = icone(persistence)? else {
        return Ok(None);
    };
    Ok((hash_do_png(&png) == guardado.png).then_some(guardado.imagem))
}

/// O SHA-256 de um ícone PNG, como o envio o declara.
#[must_use]
pub fn hash_do_png(png: &[u8]) -> [u8; 32] {
    use sha2::{Digest as _, Sha256};
    Sha256::digest(png).into()
}

/// Grava o ícone animado, ou o tira, e devolve o hash da imagem anterior —
/// para quem chama apagar o arquivo que ficou solto, depois desta escrita.
///
/// # Errors
///
/// Falha se o banco não responder.
pub fn definir_icone_animado(
    persistence: &Persistence,
    icone: Option<&IconeAnimado>,
) -> Result<Option<[u8; 32]>> {
    let anterior = icone_animado_guardado(persistence)?.map(|guardado| guardado.imagem.hash);
    let conexao = persistence.connection();
    match icone {
        Some(icone) => {
            conexao.execute(
                "INSERT INTO configuracao (chave, valor) VALUES (?1, ?2)
                 ON CONFLICT(chave) DO UPDATE SET valor = excluded.valor",
                params![CHAVE_ICONE_ANIMADO, serde_json::to_string(icone)?],
            )?;
        }
        None => {
            conexao.execute(
                "DELETE FROM configuracao WHERE chave = ?1",
                params![CHAVE_ICONE_ANIMADO],
            )?;
        }
    }
    Ok(anterior)
}

/// Se a aparência deste servidor é pública (ADR 0080). Sem linha, sim: é o
/// padrão. Qualquer valor além de `"0"` também é sim, para uma linha escrita
/// à mão não esconder o servidor por engano de digitação.
///
/// # Errors
///
/// Falha se o banco não responder.
pub fn aparencia_publica(persistence: &Persistence) -> Result<bool> {
    let guardado: Option<String> = persistence
        .connection()
        .query_row(
            "SELECT valor FROM configuracao WHERE chave = ?1",
            params![CHAVE_APARENCIA_PUBLICA],
            |linha| linha.get(0),
        )
        .optional()?;
    Ok(guardado.as_deref() != Some("0"))
}

/// Grava a escolha do dono. Mostrar apaga a linha (volta ao padrão);
/// esconder grava `"0"`.
///
/// # Errors
///
/// Falha se o banco não responder.
pub fn definir_aparencia_publica(persistence: &Persistence, publica: bool) -> Result<()> {
    let conexao = persistence.connection();
    if publica {
        conexao.execute(
            "DELETE FROM configuracao WHERE chave = ?1",
            params![CHAVE_APARENCIA_PUBLICA],
        )?;
    } else {
        conexao.execute(
            "INSERT INTO configuracao (chave, valor) VALUES (?1, '0')
             ON CONFLICT(chave) DO UPDATE SET valor = excluded.valor",
            params![CHAVE_APARENCIA_PUBLICA],
        )?;
    }
    Ok(())
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "um teste que trata o caso impossível deixa de ser uma afirmação sobre o código"
)]
mod testes {
    use super::*;
    use crate::persistence::Location;

    fn memoria() -> Persistence {
        Persistence::open(&Location::Memory).expect("banco em memória")
    }

    #[test]
    fn sem_escolha_vale_o_nome_do_arranque() {
        let persistence = memoria();
        assert_eq!(nome(&persistence, "Casa").unwrap(), "Casa");
    }

    #[test]
    fn o_nome_escolhido_vence_o_do_arranque() {
        let persistence = memoria();
        definir_nome(&persistence, "Casa").unwrap();
        assert_eq!(nome(&persistence, "Casa").unwrap(), "Casa");
    }

    #[test]
    fn o_nome_e_aparado_antes_de_ser_gravado() {
        let persistence = memoria();
        assert_eq!(definir_nome(&persistence, "  Casa \n").unwrap(), "Casa");
        assert_eq!(nome(&persistence, "Casa").unwrap(), "Casa");
    }

    #[test]
    fn um_nome_branco_e_recusado() {
        // Um cabeçalho com nada dentro é uma coisa que ninguém consegue citar em
        // voz alta — a mesma razão que `check_name` dá sobre uma sala de voz.
        let persistence = memoria();
        for branco in ["", "   ", "\t\n"] {
            assert!(
                definir_nome(&persistence, branco).is_err(),
                "aceitou o nome branco {branco:?}"
            );
        }
        assert_eq!(nome(&persistence, "Casa").unwrap(), "Casa");
    }

    #[test]
    fn um_nome_branco_escrito_a_mao_no_banco_nao_chega_a_uma_tela() {
        // `definir_nome` recusa, mas quem tem o arquivo tem um `sqlite3`. O
        // padrão é melhor que um cabeçalho vazio.
        let persistence = memoria();
        persistence
            .connection()
            .execute(
                "INSERT INTO configuracao (chave, valor) VALUES (?1, '   ')",
                params![CHAVE_NOME],
            )
            .unwrap();
        assert_eq!(nome(&persistence, "Casa").unwrap(), "Casa");
    }

    #[test]
    fn um_server_sem_icone_diz_que_nao_tem() {
        let persistence = memoria();
        assert_eq!(icone(&persistence).unwrap(), None);
    }

    #[test]
    fn o_icone_gravado_volta_byte_a_byte() {
        let persistence = memoria();
        let bytes = vec![0x89, b'P', b'N', b'G', 1, 2, 3, 4, 5];
        definir_icone(&persistence, Some(&bytes)).unwrap();
        assert_eq!(icone(&persistence).unwrap(), Some(bytes));
    }

    #[test]
    fn trocar_o_icone_nao_deixa_o_anterior_para_tras() {
        let persistence = memoria();
        definir_icone(&persistence, Some(&[1, 2, 3])).unwrap();
        definir_icone(&persistence, Some(&[9, 9])).unwrap();
        assert_eq!(icone(&persistence).unwrap(), Some(vec![9, 9]));
        let linhas: i64 = persistence
            .connection()
            .query_row(
                "SELECT COUNT(*) FROM configuracao WHERE chave = ?1",
                params![CHAVE_ICONE],
                |linha| linha.get(0),
            )
            .unwrap();
        assert_eq!(linhas, 1);
    }

    #[test]
    fn tirar_o_icone_apaga_a_linha_em_vez_de_esvazia_la() {
        // Senão a tabela ganha um terceiro estado — «existe e está vazio» — que
        // todo leitor teria de distinguir de «não existe».
        let persistence = memoria();
        definir_icone(&persistence, Some(&[1, 2, 3])).unwrap();
        definir_icone(&persistence, None).unwrap();

        assert_eq!(icone(&persistence).unwrap(), None);
        let linhas: i64 = persistence
            .connection()
            .query_row(
                "SELECT COUNT(*) FROM configuracao WHERE chave = ?1",
                params![CHAVE_ICONE],
                |linha| linha.get(0),
            )
            .unwrap();
        assert_eq!(linhas, 0, "sobrou linha de ícone depois de tirá-lo");
    }

    #[test]
    fn o_nome_e_o_icone_sobrevivem_a_um_reinicio() {
        // O critério com que a tabela `configuracao` foi criada, cobrado: fechar
        // o banco e abri-lo de novo é o que um reinício faz.
        let diretorio = tempfile::tempdir().unwrap();
        let arquivo = Location::File(diretorio.path().join("seele.db"));
        let bytes = vec![0x89, b'P', b'N', b'G', 7, 7, 7];

        {
            let persistence = Persistence::open(&arquivo).unwrap();
            definir_nome(&persistence, "Casa").unwrap();
            definir_icone(&persistence, Some(&bytes)).unwrap();
        }

        let persistence = Persistence::open(&arquivo).unwrap();
        assert_eq!(nome(&persistence, "Casa").unwrap(), "Casa");
        assert_eq!(icone(&persistence).unwrap(), Some(bytes));
    }

    #[test]
    fn o_banner_grava_troca_tira_e_sobrevive_a_um_reinicio() {
        use seele_proto::perfil::TipoDaImagem;
        let diretorio = tempfile::tempdir().unwrap();
        let arquivo = Location::File(diretorio.path().join("seele.db"));
        let primeira = ImagemDoPerfil {
            hash: [1; 32],
            tipo: TipoDaImagem::Png,
            bytes: 10,
        };
        let segunda = ImagemDoPerfil {
            hash: [2; 32],
            tipo: TipoDaImagem::Gif,
            bytes: 300_000,
        };
        {
            let persistence = Persistence::open(&arquivo).unwrap();
            assert_eq!(banner(&persistence).unwrap(), None);
            assert_eq!(definir_banner(&persistence, Some(&primeira)).unwrap(), None);
            assert_eq!(
                definir_banner(&persistence, Some(&segunda)).unwrap(),
                Some([1; 32]),
                "a troca devolve o hash da anterior, para o arquivo dela sair"
            );
            // O banner não pisa no ícone: são duas linhas.
            definir_icone(&persistence, Some(&[9])).unwrap();
        }
        let persistence = Persistence::open(&arquivo).unwrap();
        assert_eq!(banner(&persistence).unwrap(), Some(segunda));
        assert_eq!(icone(&persistence).unwrap(), Some(vec![9]));

        assert_eq!(definir_banner(&persistence, None).unwrap(), Some([2; 32]));
        assert_eq!(banner(&persistence).unwrap(), None);
        let linhas: i64 = persistence
            .connection()
            .query_row(
                "SELECT COUNT(*) FROM configuracao WHERE chave = ?1",
                params![CHAVE_BANNER],
                |linha| linha.get(0),
            )
            .unwrap();
        assert_eq!(linhas, 0, "sobrou linha de banner depois de tirá-lo");
        assert_eq!(icone(&persistence).unwrap(), Some(vec![9]));
    }

    #[test]
    fn o_icone_animado_so_vale_com_o_png_que_ele_acompanha() {
        let persistence = memoria();
        let png = b"\x89PNG um".to_vec();
        let gif = IconeAnimado {
            imagem: ImagemDoPerfil {
                hash: [0x1C; 32],
                tipo: seele_proto::perfil::TipoDaImagem::Gif,
                bytes: 220_000,
            },
            png: hash_do_png(&png),
        };
        // Chegou antes do PNG (o fluxo correu mais que o controle): guardado,
        // mas não vale ainda.
        assert_eq!(
            definir_icone_animado(&persistence, Some(&gif)).unwrap(),
            None
        );
        assert_eq!(icone_animado(&persistence).unwrap(), None);
        assert_eq!(icone_animado_guardado(&persistence).unwrap(), Some(gif));
        // O PNG chegou: vale.
        definir_icone(&persistence, Some(&png)).unwrap();
        assert_eq!(icone_animado(&persistence).unwrap(), Some(gif.imagem));
        // Outro PNG (um app 17): cala, sem apagar.
        definir_icone(&persistence, Some(b"\x89PNG dois")).unwrap();
        assert_eq!(icone_animado(&persistence).unwrap(), None);
        definir_icone(&persistence, Some(&png)).unwrap();
        assert_eq!(icone_animado(&persistence).unwrap(), Some(gif.imagem));
        // Sem ícone: cala.
        definir_icone(&persistence, None).unwrap();
        assert_eq!(icone_animado(&persistence).unwrap(), None);
        // Tirar devolve a anterior, para o arquivo ser apagado.
        assert_eq!(
            definir_icone_animado(&persistence, None).unwrap(),
            Some([0x1C; 32])
        );
        assert_eq!(icone_animado_guardado(&persistence).unwrap(), None);
    }

    #[test]
    fn uma_referencia_ilegivel_e_ausencia() {
        let persistence = memoria();
        persistence
            .connection()
            .execute(
                "INSERT INTO configuracao (chave, valor) VALUES (?1, 'lixo')",
                params![CHAVE_BANNER],
            )
            .unwrap();
        assert_eq!(banner(&persistence).unwrap(), None);
    }

    /// A aparência é pública por padrão, o dono a esconde e a mostra de novo,
    /// e a escolha sobrevive a reabrir o banco (ADR 0080).
    #[test]
    fn a_aparencia_publica_e_o_padrao_e_o_dono_a_esconde() {
        let persistence = memoria();
        assert!(aparencia_publica(&persistence).unwrap());
        definir_aparencia_publica(&persistence, false).unwrap();
        assert!(!aparencia_publica(&persistence).unwrap());
        definir_aparencia_publica(&persistence, false).unwrap();
        assert!(!aparencia_publica(&persistence).unwrap());
        definir_aparencia_publica(&persistence, true).unwrap();
        assert!(aparencia_publica(&persistence).unwrap());

        let pasta = tempfile::tempdir().unwrap();
        let arquivo = Location::File(pasta.path().join("seele.db"));
        {
            let persistence = Persistence::open(&arquivo).unwrap();
            definir_aparencia_publica(&persistence, false).unwrap();
        }
        let persistence = Persistence::open(&arquivo).unwrap();
        assert!(!aparencia_publica(&persistence).unwrap());
    }
}
