//! Quem pode entrar num servidor.
//!
//! Fecha o **[EM ABERTO — escolher em M2]** de `specs/08-seguranca.md`, que
//! recomendava: "chave pública como mecanismo primário, com convite por token
//! de uso único para entrada em um servidor. Senha como fallback opcional
//! configurável pelo operador."
//!
//! Até M5 não havia porteiro nenhum: quem alcançasse a porta UDP completava o
//! handshake e ganhava uma conta. Para uma rede local entre duas máquinas isso
//! é o comportamento certo, e é por isso que passou tanto tempo despercebido.
//! No dia em que alguém abre a porta no roteador, deixa de ser.
//!
//! # Os dois mecanismos, e por que os dois
//!
//! **Convite de uso único** é o primário. O operador gera um, manda para uma
//! pessoa, e ele morre ao ser usado. É o que torna uma URL compartilhável
//! segura: um token já gasto que vaze depois não vale nada — coisa que jamais
//! se pode dizer de uma senha.
//!
//! **Senha do servidor** é a alternativa, para quem prefere um segredo só para o
//! grupo todo. Argon2id, como `specs/08` exige. Mais frágil por natureza: um
//! segredo compartilhado vaza pelo membro mais descuidado e não dá para
//! revogar sem trocar para todo mundo.
//!
//! Um servidor sem nenhum dos dois configurados é **aberto**, e continua sendo o
//! padrão: é o que faz o teste em rede local funcionar sem cerimônia. O
//! `seeled` avisa em voz alta ao subir assim escutando fora do loopback.

use anyhow::{Context, Result};
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use rusqlite::{params, Connection, OptionalExtension};

use seele_proto::ids::VoiceRoomId;

use crate::persistence::{now_seconds, Persistence};

/// Quanto tempo um convite vale, em segundos. Sete dias.
///
/// Um convite eterno é uma senha com nome diferente. O prazo é o que faz dele
/// um convite.
pub const VALIDADE_CONVITE_S: i64 = 7 * 24 * 60 * 60;

/// Por que a entrada foi recusada.
///
/// Não atravessa a rede: `specs/08-seguranca.md` exige que falhas de entrada
/// sejam **uniformes** para quem está do lado de fora, senão o próprio erro
/// vira um oráculo — "senha errada" e "convite já usado" contam coisas
/// diferentes a quem está tentando adivinhar. O servidor responde sempre
/// `CredentialRejected`; esta enumeração existe para o log do operador, que
/// tem direito de saber o que houve na máquina dele.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recusa {
    /// O servidor exige segredo e nenhum foi apresentado.
    SegredoAusente,
    /// Não é a senha nem um convite conhecido.
    SegredoInvalido,
    /// Era um convite, e já foi usado.
    ConviteGasto,
    /// Era um convite, e passou do prazo.
    ConviteExpirado,
    /// Era um convite, e quem hospeda o revogou (ADR 0071).
    ConviteRevogado,
}

/// Como o servidor decide quem entra.
#[derive(Debug, Clone, Default)]
pub struct Politica {
    /// Hash Argon2id da senha do servidor, se o operador configurou uma.
    senha_hash: Option<String>,
    /// Se convites são aceitos. Ligado sempre que existe pelo menos um.
    aceita_convites: bool,
}

impl Politica {
    /// Um servidor sem porteiro.
    #[must_use]
    pub fn aberta() -> Self {
        Self::default()
    }

    /// Lê a política que está no banco.
    ///
    /// **Uma falha ao ler fecha a porta.** A leitura da senha terminava em
    /// `.ok()` e a contagem dos convites em `.unwrap_or(0)`: um banco travado,
    /// uma tabela ausente ou uma coluna de tipo errado viravam «sem senha e
    /// sem convites» — um servidor aberto, e entrava qualquer um. Só a falta
    /// da linha da senha quer dizer «sem senha»; o resto é erro, e quem chama
    /// já falha fechado com ele: `CredentialRejected` no handshake, `false`
    /// no aviso de porta aberta do `seeled`, e `BancoNaoRespondeu` na tela de
    /// quem hospeda, em vez de «aberto».
    ///
    /// # Errors
    ///
    /// Falha se o banco não responder.
    pub fn carregar(persistence: &Persistence) -> Result<Self> {
        let conexao = persistence.connection();
        let senha_hash: Option<String> = conexao
            .query_row(
                "SELECT valor FROM configuracao WHERE chave = 'senha_server'",
                [],
                |linha| linha.get(0),
            )
            .optional()?;
        let convites: i64 =
            conexao.query_row("SELECT COUNT(*) FROM convites", [], |linha| linha.get(0))?;

        Ok(Self {
            senha_hash,
            aceita_convites: convites > 0,
        })
    }

    /// Se este servidor deixa qualquer um entrar.
    #[must_use]
    pub fn aberto(&self) -> bool {
        self.senha_hash.is_none() && !self.aceita_convites
    }

    /// Se há senha do servidor configurada.
    ///
    /// Para a tela de quem hospeda dizer **qual** camada está de pé, e não só se
    /// a porta está aberta: «sem senha e sem convites» e «com senha» pedem
    /// coisas diferentes de quem está olhando. O hash em si não sai daqui.
    #[must_use]
    pub fn tem_senha(&self) -> bool {
        self.senha_hash.is_some()
    }

    /// Se existe pelo menos um convite emitido.
    #[must_use]
    pub fn aceita_convites(&self) -> bool {
        self.aceita_convites
    }

    /// Confere um segredo **sem gastar nada**.
    ///
    /// A metade que só olha. Devolve o [`Passe`] com o que ainda falta gastar
    /// para a entrada valer — um convite, ou nada, quando foi a senha.
    ///
    /// # Errors
    ///
    /// Falha se o banco não responder. Recusa é `Ok(Err(_))`, não erro.
    ///
    /// `quem` é a impressão da chave que **diz** estar batendo, ainda sem
    /// prova: serve só para um convite de vários usos reconhecer quem já
    /// entrou com ele (o uso é por pessoa, ADR 0071). Não dá entrada a
    /// ninguém: quem afirma ser outra pessoa passa daqui e cai na assinatura,
    /// e o uso só é gravado, em [`gastar`], com a chave provada.
    pub fn avaliar(
        &self,
        persistence: &Persistence,
        segredo: Option<&str>,
        quem: Option<&str>,
    ) -> Result<Result<Passe, Recusa>> {
        self.avaliar_com_a_senha_conferida(persistence, segredo, quem, self.senha_confere(segredo))
    }

    /// Se `segredo` é a senha deste servidor.
    ///
    /// **Pesada quando há senha** (Argon2id), e é a única parte de
    /// [`Self::avaliar`] que é: não toca o banco, para que quem chama de dentro
    /// de uma tarefa assíncrona a ponha em `spawn_blocking` **sem** o banco na
    /// mão, e entregue a resposta a [`Self::avaliar_com_a_senha_conferida`].
    /// Sem senha configurada, ou sem segredo, responde `false` sem calcular.
    #[must_use]
    pub fn senha_confere(&self, segredo: Option<&str>) -> bool {
        match (&self.senha_hash, segredo.filter(|s| !s.is_empty())) {
            (Some(hash), Some(segredo)) => verificar_senha(segredo, hash),
            _ => false,
        }
    }

    /// [`Self::avaliar`] com a senha já conferida por [`Self::senha_confere`]:
    /// a metade que precisa do banco, e que não calcula Argon2 nenhum.
    ///
    /// `senha_confere` tem de ser a resposta de [`Self::senha_confere`] para
    /// **este** segredo e **esta** política.
    ///
    /// # Errors
    ///
    /// Falha se o banco não responder. Recusa é `Ok(Err(_))`, não erro.
    pub fn avaliar_com_a_senha_conferida(
        &self,
        persistence: &Persistence,
        segredo: Option<&str>,
        quem: Option<&str>,
        senha_confere: bool,
    ) -> Result<Result<Passe, Recusa>> {
        if self.aberto() {
            return Ok(Ok(Passe::livre()));
        }

        let Some(segredo) = segredo.filter(|s| !s.is_empty()) else {
            return Ok(Err(Recusa::SegredoAusente));
        };

        if self.senha_hash.is_some() && senha_confere {
            return Ok(Ok(Passe::livre()));
        }

        if self.aceita_convites {
            return Ok(
                conferir_convite(persistence.connection(), segredo, quem)?.map(|convite| Passe {
                    convite: Some(convite),
                }),
            );
        }

        Ok(Err(Recusa::SegredoInvalido))
    }

    /// Decide se um segredo apresentado abre a porta, e gasta o que houver.
    ///
    /// As duas metades numa chamada só, para quem não tem nada a fazer entre
    /// elas.
    ///
    /// # Errors
    ///
    /// Falha se o banco não responder. Recusa é `Ok(Err(_))`, não erro.
    ///
    /// `impressao` é a de quem entra, como em [`gastar`].
    pub fn admitir(
        &self,
        persistence: &mut Persistence,
        segredo: Option<&str>,
        impressao: &str,
    ) -> Result<Result<(), Recusa>> {
        match self.avaliar(persistence, segredo, Some(impressao))? {
            Ok(passe) => gastar(persistence, &passe, impressao, ""),
            Err(recusa) => Ok(Err(recusa)),
        }
    }
}

/// O que uma entrada aprovada ainda deve, e só se completar.
///
/// Existe por causa da portaria do ADR 0030, e conserta um defeito que já
/// estava aqui antes dela.
///
/// **O convite passava a ser gasto por quem *bate*, não por quem *entra*.** Um
/// handshake que morresse depois desta camada — assinatura ruim, pessoa banida,
/// a rede caindo entre um quadro e outro — queimava o convite de alguém que
/// nunca chegou a entrar, e essa pessoa não tinha como voltar. Era raro. Com a
/// portaria deixa de ser: uma batida pendente é o caso **normal**, a pessoa é
/// mandada tentar de novo, e o convite que ela tinha já não vale nada. Aprovada
/// ou não, ela ficava para fora para sempre.
///
/// Separar em duas metades não desfaz a proteção contra dois clientes com o
/// mesmo convite no mesmo instante: ela nunca esteve na conferência, e sim no
/// `UPDATE` condicionado de [`gastar`], que continua sendo uma operação só. Os
/// dois passam por [`Politica::avaliar`]; só um vê linha alterada.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Passe {
    /// O convite a gastar, quando foi por um que a porta abriu.
    convite: Option<ConviteDoPasse>,
}

/// O convite que abriu a porta, com o que a portaria precisa saber dele.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ConviteDoPasse {
    token: String,
    entra_direto: bool,
    observacao: String,
}

impl Passe {
    /// Uma entrada que não deve nada: servidor aberto, ou senha.
    #[must_use]
    fn livre() -> Self {
        Self::default()
    }

    /// Se a porta abriu por um convite que **entra direto** (o VIP do ADR
    /// 0071): quem hospeda disse, ao criá-lo, que quem o trouxer não espera a
    /// portaria.
    #[must_use]
    pub fn entra_direto(&self) -> bool {
        self.convite
            .as_ref()
            .is_some_and(|convite| convite.entra_direto)
    }

    /// O token do convite que abriu a porta, quando foi por um.
    #[must_use]
    pub fn token(&self) -> Option<&str> {
        self.convite.as_ref().map(|convite| convite.token.as_str())
    }

    /// A observação do convite que abriu a porta, quando foi por um.
    #[must_use]
    pub fn observacao(&self) -> Option<&str> {
        self.convite
            .as_ref()
            .map(|convite| convite.observacao.as_str())
    }
}

/// O que quem cria um convite escolhe (ADR 0071).
///
/// O [`Default`] é o da tela: um uso, sete dias, **entra direto**. O de
/// [`criar_convite`] é o do convite de antes — um uso, sete dias, passa pelo
/// porteiro —, que é como os convites que já estavam no banco migraram.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TermosDoConvite {
    /// Para quem quem hospeda mandou. Só para ele se lembrar.
    pub observacao: String,
    /// Quantas pessoas entram com ele. Zero vira um: um convite que não deixa
    /// ninguém entrar não é convite.
    pub usos_maximos: u32,
    /// Por quanto tempo vale, em segundos. `None` é sem prazo.
    pub validade_s: Option<i64>,
    /// Se quem o trouxer entra sem esperar a portaria.
    pub entra_direto: bool,
}

impl Default for TermosDoConvite {
    fn default() -> Self {
        Self {
            observacao: String::new(),
            usos_maximos: 1,
            validade_s: Some(VALIDADE_CONVITE_S),
            entra_direto: true,
        }
    }
}

/// Gasta o que o passe deve, em nome de quem entra. Idempotente para um passe
/// livre, e para quem já entrou com o mesmo convite.
///
/// **O uso é por pessoa** (ADR 0071): `impressao` é a da chave que entra, já
/// provada pela assinatura, e quem já tem linha em `convite_usos` para este
/// convite não gasta outro. É o que deixa a pessoa recusar os MODs, ou cair
/// no meio do aperto, e voltar com o mesmo link — e o que deixa o convite
/// entrar direto ser gasto na portaria sem que a volta dela custe de novo.
///
/// A corrida pelo último uso é decidida pelo `UPDATE` condicionado a
/// `usos_gastos < usos_maximos`, que conta e confere numa operação só: duas
/// pessoas no último uso passam as duas por [`Politica::avaliar`], e só uma vê
/// linha alterada. A outra recebe a mesma recusa de sempre.
///
/// `apelido` é o que a pessoa pediu, para a lista de quem entrou.
///
/// # Errors
///
/// Falha se o banco não responder. Perder a corrida por um convite é
/// `Ok(Err(Recusa::ConviteGasto))`, não erro.
pub fn gastar(
    persistence: &mut Persistence,
    passe: &Passe,
    impressao: &str,
    apelido: &str,
) -> Result<Result<(), Recusa>> {
    let Some(convite) = &passe.convite else {
        return Ok(Ok(()));
    };
    let token = convite.token.as_str();
    let agora = now_seconds();

    let transacao = persistence.connection_mut().transaction()?;
    let ja_entrou: Option<i64> = transacao
        .query_row(
            "SELECT 1 FROM convite_usos WHERE token = ?1 AND impressao = ?2",
            params![token, impressao],
            |linha| linha.get(0),
        )
        .optional()?;
    if ja_entrou.is_some() {
        return Ok(Ok(()));
    }

    // Prazo e revogação de novo aqui, e não só na conferência: entre as duas
    // cabe o aperto de mão inteiro, e um REVOGAR apertado nesse meio vale.
    let alteradas = transacao.execute(
        "UPDATE convites
            SET usos_gastos = usos_gastos + 1, usado_em = COALESCE(usado_em, ?2)
          WHERE token = ?1
            AND usos_gastos < usos_maximos
            AND revogado_em IS NULL
            AND (tem_prazo = 0 OR expira_em >= ?2)",
        params![token, agora],
    )?;
    if alteradas != 1 {
        drop(transacao);
        // O motivo, para o log de quem hospeda. Quem está de fora recebe a
        // mesma recusa dos três jeitos.
        let motivo = match conferir_convite(persistence.connection(), token, None)? {
            Err(recusa) => recusa,
            Ok(_) => Recusa::ConviteGasto,
        };
        return Ok(Err(motivo));
    }
    transacao.execute(
        "INSERT INTO convite_usos (token, impressao, apelido, usado_em) VALUES (?1, ?2, ?3, ?4)",
        params![token, impressao, apelido, agora],
    )?;
    transacao.commit()?;
    Ok(Ok(()))
}

/// Grava a senha do servidor, ou a remove.
///
/// # Errors
///
/// Falha se o hash não puder ser calculado ou o banco não responder.
pub fn definir_senha(persistence: &mut Persistence, senha: Option<&str>) -> Result<()> {
    let conexao = persistence.connection();
    match senha {
        None => {
            conexao.execute("DELETE FROM configuracao WHERE chave = 'senha_server'", [])?;
        }
        Some(senha) => {
            let hash = calcular_hash(senha)?;
            conexao.execute(
                "INSERT INTO configuracao (chave, valor) VALUES ('senha_server', ?1)
                 ON CONFLICT(chave) DO UPDATE SET valor = excluded.valor",
                params![hash],
            )?;
        }
    }
    Ok(())
}

/// **O hash da senha do servidor**, na forma PHC: o mesmo Argon2id que
/// [`definir_senha`] grava. Público para quem pede um servidor à frota do
/// SEELE: o app calcula o hash e só ele vai ao pedido, e o servidor o grava
/// com [`definir_senha_phc`]. A senha em texto claro não sai do app.
///
/// # Errors
///
/// O sal não saiu, ou o Argon2 recusou.
pub fn hash_da_senha(senha: &str) -> Result<String> {
    calcular_hash(senha)
}

/// Os tetos de custo de um PHC que [`definir_senha_phc`] aceita: a memória
/// em KiB, as passagens e as faixas. O padrão do crate (19 MiB, 2, 1) cabe
/// com folga; um hash de 4 GiB, que travaria a máquina a cada senha
/// conferida, não. A frota confere os mesmos (`seele_frota::ordens`).
pub const TETOS_DO_PHC: (u32, u32, u32) = (64 * 1024, 8, 4);

/// Se `phc` é um hash que este servidor aceita gravar: Argon2id, versão 19,
/// custo dentro de [`TETOS_DO_PHC`], com sal e hash.
#[must_use]
pub fn phc_que_serve(phc: &str) -> bool {
    let Ok(analisado) = PasswordHash::new(phc) else {
        return false;
    };
    let Ok(parametros) = argon2::Params::try_from(&analisado) else {
        return false;
    };
    let (memoria, passagens, faixas) = TETOS_DO_PHC;
    analisado.algorithm == argon2::Algorithm::Argon2id.ident()
        && analisado.version == Some(0x13)
        && analisado.salt.is_some()
        && analisado.hash.is_some()
        && parametros.m_cost() <= memoria
        && parametros.t_cost() <= passagens
        && parametros.p_cost() <= faixas
}

/// Grava a senha do servidor a partir do hash já calculado
/// ([`hash_da_senha`], no app de quem pediu o servidor à frota). É o
/// `seeled senha --phc-stdin`.
///
/// # Errors
///
/// O hash não serve ([`phc_que_serve`]; a frase não o repete), ou o banco não
/// respondeu.
pub fn definir_senha_phc(persistence: &mut Persistence, phc: &str) -> Result<()> {
    if !phc_que_serve(phc) {
        anyhow::bail!("o hash da senha não é um Argon2id que este servidor aceite");
    }
    persistence.connection().execute(
        "INSERT INTO configuracao (chave, valor) VALUES ('senha_server', ?1)
         ON CONFLICT(chave) DO UPDATE SET valor = excluded.valor",
        params![phc],
    )?;
    Ok(())
}

/// Cria um convite como os de antes do ADR 0071 e devolve o token: um uso,
/// sete dias, **passa pelo porteiro**.
///
/// É o convite do `seeled` e dos testes que já existiam, e é exatamente como
/// os convites que estavam no banco migraram. A tela cria pelos
/// [`TermosDoConvite`], com [`criar_convite_com`].
///
/// # Errors
///
/// Falha se o banco não responder.
pub fn criar_convite(persistence: &mut Persistence, observacao: &str) -> Result<String> {
    criar_convite_com(
        persistence,
        &TermosDoConvite {
            observacao: observacao.to_owned(),
            entra_direto: false,
            ..TermosDoConvite::default()
        },
    )
}

/// Cria um convite com os termos que quem hospeda escolheu e devolve o token.
///
/// O token é aleatório de 160 bits em base32 sem caracteres ambíguos — dá para
/// ditar por telefone sem confundir zero com O.
///
/// # Errors
///
/// Falha se o banco não responder.
pub fn criar_convite_com(
    persistence: &mut Persistence,
    termos: &TermosDoConvite,
) -> Result<String> {
    let token = gerar_token();
    let agora = now_seconds();
    let (expira_em, tem_prazo) = match termos.validade_s {
        Some(validade) => (agora.saturating_add(validade.max(0)), true),
        None => (agora, false),
    };
    persistence.connection().execute(
        "INSERT INTO convites
             (token, criado_em, expira_em, observacao, usos_maximos, entra_direto, tem_prazo)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            token,
            agora,
            expira_em,
            termos.observacao,
            i64::from(termos.usos_maximos.max(1)),
            termos.entra_direto,
            tem_prazo,
        ],
    )?;
    Ok(token)
}

/// A chave da `config` que guarda o token do convite do dono.
const CHAVE_DO_CONVITE_DO_DONO: &str = "convite_do_dono";

/// Por que o convite do dono não sai.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SemConviteDoDono {
    /// O servidor já tem dono declarado: um convite de dono não declararia
    /// ninguém.
    #[error(
        "este servidor já tem dono declarado, e um convite do dono não faria ninguém dono. \
         Para chamar mais alguém, crie um convite comum: seeled convite \"nome da pessoa\""
    )]
    JaTemDono,
}

/// **O convite do dono** (ADR 0076, `seeled convite --dono`): um convite de
/// uso único, que entra direto e não vence, e que, gasto num servidor sem
/// dono declarado, declara dono quem o gastou. É o que o `install.sh
/// --servidor` imprime: numa VPS, quem instala não tem a impressão da própria
/// chave à mão para o `--proprietario`. Um segundo convite do dono substitui o
/// primeiro (só o último vale).
///
/// # Errors
///
/// [`SemConviteDoDono::JaTemDono`] num servidor com dono, ou o banco.
pub fn criar_convite_do_dono(persistence: &mut Persistence, observacao: &str) -> Result<String> {
    if crate::persistence::cargos::impressao_do_proprietario(persistence.connection())?.is_some() {
        return Err(SemConviteDoDono::JaTemDono.into());
    }
    let token = criar_convite_com(
        persistence,
        &TermosDoConvite {
            observacao: observacao.to_owned(),
            usos_maximos: 1,
            validade_s: None,
            entra_direto: true,
        },
    )?;
    persistence.connection().execute(
        "INSERT INTO config (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![CHAVE_DO_CONVITE_DO_DONO, token],
    )?;
    Ok(token)
}

/// Se `token` é o convite do dono e o servidor ainda não tem dono, declara
/// dono a impressão de quem o gastou (já provada) e devolve `true`. O
/// `--proprietario` da linha de comando continua acima: ele é regravado a
/// cada arranque.
///
/// # Errors
///
/// O banco.
pub fn cumprir_convite_do_dono(
    persistence: &Persistence,
    token: &str,
    impressao: &str,
) -> Result<bool> {
    let conexao = persistence.connection();
    let do_dono: Option<String> = conexao
        .query_row(
            "SELECT value FROM config WHERE key = ?1",
            [CHAVE_DO_CONVITE_DO_DONO],
            |linha| linha.get(0),
        )
        .optional()?;
    if do_dono.as_deref() != Some(token) {
        return Ok(false);
    }
    conexao.execute(
        "DELETE FROM config WHERE key = ?1",
        [CHAVE_DO_CONVITE_DO_DONO],
    )?;
    if crate::persistence::cargos::impressao_do_proprietario(conexao)?.is_some() {
        return Ok(false);
    }
    crate::cargos::declarar_proprietario(persistence, impressao)?;
    Ok(true)
}

/// Um convite, como quem hospeda o vê (ADR 0071).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Convite {
    /// O token, para o REVOGAR e para montar o link de novo.
    pub token: String,
    /// Para quem quem hospeda mandou.
    pub observacao: String,
    /// Se quem o trouxer entra sem esperar a portaria.
    pub entra_direto: bool,
    /// Quantas pessoas já entraram com ele.
    pub usos_gastos: i64,
    /// Quantas pessoas ele deixa entrar.
    pub usos_maximos: i64,
    /// Quando foi criado.
    pub criado_em: i64,
    /// Até quando vale. `None` é sem prazo.
    pub expira_em: Option<i64>,
    /// Quando foi revogado. `None` enquanto vale.
    pub revogado_em: Option<i64>,
    /// Quem entrou com ele, na ordem em que entrou.
    pub quem_entrou: Vec<QuemEntrou>,
}

/// Uma pessoa que entrou com um convite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuemEntrou {
    /// SHA-256 da chave, provada quando o uso foi gravado.
    pub impressao: String,
    /// O apelido que a pessoa pediu ao entrar.
    pub apelido: String,
    /// Quando entrou.
    pub usado_em: i64,
}

/// Os convites deste servidor, o mais novo primeiro, com quem entrou com cada.
///
/// Todos, e não só os que valem: um convite revogado ou esgotado ainda diz
/// quem entrou com ele, que é a pergunta que se faz depois de um link vazar.
///
/// # Errors
///
/// Falha se o banco não responder.
pub fn listar_convites(persistence: &Persistence) -> Result<Vec<Convite>> {
    let conexao = persistence.connection();
    let mut consulta = conexao.prepare(
        "SELECT token, observacao, entra_direto, usos_gastos, usos_maximos, criado_em,
                CASE WHEN tem_prazo = 1 THEN expira_em END, revogado_em
           FROM convites
          ORDER BY criado_em DESC, rowid DESC",
    )?;
    let linhas = consulta.query_map([], |linha| {
        Ok(Convite {
            token: linha.get(0)?,
            observacao: linha.get(1)?,
            entra_direto: linha.get(2)?,
            usos_gastos: linha.get(3)?,
            usos_maximos: linha.get(4)?,
            criado_em: linha.get(5)?,
            expira_em: linha.get(6)?,
            revogado_em: linha.get(7)?,
            quem_entrou: Vec::new(),
        })
    })?;
    let mut convites = Vec::new();
    for linha in linhas {
        convites.push(linha?);
    }

    let mut consulta = conexao.prepare(
        "SELECT impressao, apelido, usado_em FROM convite_usos
          WHERE token = ?1 ORDER BY usado_em, rowid",
    )?;
    for convite in &mut convites {
        let linhas = consulta.query_map(params![convite.token], |linha| {
            Ok(QuemEntrou {
                impressao: linha.get(0)?,
                apelido: linha.get(1)?,
                usado_em: linha.get(2)?,
            })
        })?;
        for linha in linhas {
            convite.quem_entrou.push(linha?);
        }
    }
    Ok(convites)
}

/// Revoga um convite: dali em diante ele não abre a porta para ninguém, nem
/// para quem já entrou com ele e volta com o link.
///
/// **Não tira ninguém de dentro**, pela razão do revogar da portaria: quem já
/// entrou continua membro, e quem foi admitido pelo convite continua admitido.
/// Para tirar alguém há expulsar e banir; para perguntar de novo, o revogar
/// da portaria.
///
/// Responde se havia um convite valendo com este token.
///
/// # Errors
///
/// Falha se o banco não responder.
pub fn revogar_convite(persistence: &mut Persistence, token: &str) -> Result<bool> {
    let alteradas = persistence.connection().execute(
        "UPDATE convites SET revogado_em = ?2 WHERE token = ?1 AND revogado_em IS NULL",
        params![token, now_seconds()],
    )?;
    Ok(alteradas == 1)
}

/// Se uma sala de voz aceita esta entrada.
///
/// A senha da sala de voz é coisa diferente da admissão no servidor: aquela decide quem
/// entra na casa, esta decide quem entra num cômodo. Uma sala de voz sem senha aceita
/// qualquer membro do servidor, que é o caso normal.
///
/// Lê o banco **e** verifica a senha, de uma vez: serve a quem já tem a
/// persistência na mão e não está num laço de rede (os testes, o app). A sessão
/// não a usa — separa [`fechadura_da_sala`] de [`senha_abre`] para não segurar o
/// banco durante o Argon2. A recusa por banco que não responde está lá.
#[must_use]
pub fn voice_room_liberado(
    persistence: &Persistence,
    voice_room: VoiceRoomId,
    senha: Option<&str>,
) -> bool {
    senha_abre(&fechadura_da_sala(persistence, voice_room), senha)
}

/// O que a porta de uma sala de voz exige, lido do banco.
///
/// Separado de [`senha_abre`] para que **quem chama não segure o banco enquanto
/// o Argon2 roda**: ler a linha é microssegundos, e verificar a senha é dezenas
/// de milissegundos de CPU. Com as duas coisas numa função só, o `Mutex` da
/// persistência — um só, e de todas as sessões — ficava fechado durante a
/// conta, e quem errasse senhas em laço parava o servidor inteiro.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fechadura {
    /// A sala não existe, ou o banco não respondeu: nada abre.
    Inexistente,
    /// Sem senha: qualquer membro entra.
    Aberta,
    /// O hash Argon2id guardado.
    ComSenha(String),
}

/// Lê a [`Fechadura`] da sala. Rápida: só o banco, nenhuma conta.
///
/// Recusa quando o banco não responde. É a única resposta segura: uma consulta
/// que falha não é prova de que a porta pode abrir.
///
/// Mas «não responde» tinha um só disfarce para dois defeitos diferentes:
/// `.ok()` jogava fora o `Err`, e um banco ocupado (`SQLITE_BUSY`) virava
/// exatamente a mesma coisa que uma sala inexistente — recusa correta, causa
/// invisível. Quem opera não tem como saber se a porta certa não existe ou se
/// o banco travou, e as duas pedem ações bem diferentes. Por isso o erro real
/// vai para o log antes de virar a mesma recusa seguras de sempre.
#[must_use]
pub fn fechadura_da_sala(persistence: &Persistence, voice_room: VoiceRoomId) -> Fechadura {
    match persistence.connection().query_row(
        "SELECT password_hash FROM voice_rooms WHERE id = ?1",
        params![i64::from(voice_room.get())],
        |linha| linha.get::<_, Option<String>>(0),
    ) {
        Ok(None) => Fechadura::Aberta,
        Ok(Some(hash)) => Fechadura::ComSenha(hash),
        // sala de voz inexistente. Recusar aqui evita que um erro de digitação
        // vire uma entrada silenciosa em lugar nenhum. Não é erro de
        // infraestrutura, então não vai para o log como um.
        Err(rusqlite::Error::QueryReturnedNoRows) => Fechadura::Inexistente,
        Err(erro) => {
            tracing::error!(
                %erro,
                ?voice_room,
                "não consegui checar a sala de voz no banco; recusando por segurança"
            );
            Fechadura::Inexistente
        }
    }
}

/// Se esta `senha` abre esta [`Fechadura`].
///
/// **Pesada quando há senha** (Argon2id): quem chama de dentro de uma tarefa
/// assíncrona a põe em `spawn_blocking`, e a recebe já sem o banco na mão.
#[must_use]
pub fn senha_abre(fechadura: &Fechadura, senha: Option<&str>) -> bool {
    match fechadura {
        Fechadura::Inexistente => false,
        Fechadura::Aberta => true,
        Fechadura::ComSenha(hash) => senha.is_some_and(|senha| verificar_senha(senha, hash)),
    }
}

/// Quantos Argon2 de conferência de senha rodam ao mesmo tempo, no processo.
///
/// Cada um pede uns 19 MiB e uma thread do pool de bloqueio. A senha do
/// servidor é conferida **antes** de qualquer autenticação: sem teto, quem tem
/// muitos endereços (um `/48` são 65 mil baldes da [`crate::taxa::Portaria`])
/// punha centenas deles em pé de uma vez, e trocava o banco parado de antes
/// por memória esgotada. Com o teto, o excesso espera na fila, e o
/// `HANDSHAKE_TIMEOUT` de quem chamou é o que o manda embora.
pub const ARGON2_SIMULTANEOS: usize = 4;

static VAGAS_DE_ARGON2: tokio::sync::Semaphore =
    tokio::sync::Semaphore::const_new(ARGON2_SIMULTANEOS);

/// Roda uma conferência de senha fora do executor, sob o teto de
/// [`ARGON2_SIMULTANEOS`]. É por aqui que toda conferência feita de dentro de
/// uma tarefa assíncrona passa: a do aperto de mão e a da sala de voz.
///
/// A vaga vai **com a conta**, e não com quem espera por ela: se quem chamou
/// desistir (o aperto de mão estourou o prazo), o Argon2 que já começou segue
/// ocupando a vaga até acabar, que é quando a memória dele volta.
///
/// Uma tarefa que morre é uma senha que não conferiu: falha fechada.
pub async fn conferir_fora_do_executor<F>(conta: F) -> bool
where
    F: FnOnce() -> bool + Send + 'static,
{
    // O semáforo nunca é fechado; se um dia for, é senha que não conferiu.
    let Ok(vaga) = VAGAS_DE_ARGON2.acquire().await else {
        return false;
    };
    tokio::task::spawn_blocking(move || {
        let _vaga = vaga;
        conta()
    })
    .await
    .unwrap_or(false)
}

/// Grava a senha de uma sala de voz, ou a remove.
///
/// # Errors
///
/// Falha se o hash não puder ser calculado ou o banco não responder.
pub fn definir_senha_voice_room(
    persistence: &mut Persistence,
    voice_room: VoiceRoomId,
    senha: Option<&str>,
) -> Result<()> {
    let hash = senha.map(calcular_hash).transpose()?;
    persistence.connection().execute(
        "UPDATE voice_rooms SET password_hash = ?1 WHERE id = ?2",
        params![hash, i64::from(voice_room.get())],
    )?;
    Ok(())
}

/// Uma linha de `convites`, como a conferência a lê: `expira_em`, `tem_prazo`,
/// `usos_gastos`, `usos_maximos`, `entra_direto`, `revogado_em`, `observacao`.
type LinhaDoConvite = (i64, bool, i64, i64, bool, Option<i64>, String);

/// Confere um convite, sem gastá-lo.
///
/// Só a falta da linha é «segredo inválido». Um banco que não responde volta
/// como erro: a porta fica fechada dos dois jeitos, mas a linha que quem
/// opera lê passa a dizer o erro do banco (`could not evaluate admission: …`,
/// em `session.rs`) em vez de `SegredoInvalido`.
///
/// Um convite sem uso sobrando ainda abre para `quem` já entrou com ele: o
/// uso é por pessoa. `quem` aqui não está provado (ver [`Politica::avaliar`]).
fn conferir_convite(
    conexao: &Connection,
    token: &str,
    quem: Option<&str>,
) -> Result<Result<ConviteDoPasse, Recusa>> {
    let encontrado: Option<LinhaDoConvite> = conexao
        .query_row(
            "SELECT expira_em, tem_prazo, usos_gastos, usos_maximos, entra_direto, revogado_em,
                    observacao
               FROM convites WHERE token = ?1",
            params![token],
            |linha| {
                Ok((
                    linha.get(0)?,
                    linha.get(1)?,
                    linha.get(2)?,
                    linha.get(3)?,
                    linha.get(4)?,
                    linha.get(5)?,
                    linha.get(6)?,
                ))
            },
        )
        .optional()?;

    let Some((expira_em, tem_prazo, gastos, maximos, entra_direto, revogado_em, observacao)) =
        encontrado
    else {
        return Ok(Err(Recusa::SegredoInvalido));
    };
    if revogado_em.is_some() {
        return Ok(Err(Recusa::ConviteRevogado));
    }
    if tem_prazo && now_seconds() > expira_em {
        return Ok(Err(Recusa::ConviteExpirado));
    }
    if gastos >= maximos {
        let ja_entrou = match quem {
            Some(quem) => conexao
                .query_row(
                    "SELECT 1 FROM convite_usos WHERE token = ?1 AND impressao = ?2",
                    params![token, quem],
                    |linha| linha.get::<_, i64>(0),
                )
                .optional()?
                .is_some(),
            None => false,
        };
        if !ja_entrou {
            return Ok(Err(Recusa::ConviteGasto));
        }
    }

    Ok(Ok(ConviteDoPasse {
        token: token.to_owned(),
        entra_direto,
        observacao,
    }))
}

/// Argon2id com os parâmetros padrão do crate, que são os recomendados atuais.
///
/// `specs/08-seguranca.md` pede Argon2id nominalmente.
fn calcular_hash(senha: &str) -> Result<String> {
    // Salt do nosso próprio gerador em vez do `OsRng` do crate: a feature que
    // o expõe não está ligada, e o `rand` já é dependência daqui. Dezesseis
    // bytes é o recomendado pelo Argon2.
    let bruto: [u8; 16] = rand::random();
    let salt = SaltString::encode_b64(&bruto)
        .map_err(|erro| anyhow::anyhow!("não consegui gerar o salt: {erro}"))?;
    Argon2::default()
        .hash_password(senha.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|erro| anyhow::anyhow!("não consegui calcular o hash: {erro}"))
        .context("Argon2id")
}

/// Compara em tempo constante. A comparação vem do próprio Argon2.
fn verificar_senha(senha: &str, hash: &str) -> bool {
    let Ok(analisado) = PasswordHash::new(hash) else {
        // Hash corrompido no banco. Recusar é a única resposta segura: aceitar
        // seria transformar corrupção em porta aberta.
        tracing::error!("o hash da senha do servidor está corrompido; ninguém entra por senha");
        return false;
    };
    Argon2::default()
        .verify_password(senha.as_bytes(), &analisado)
        .is_ok()
}

/// 160 bits de aleatoriedade do sistema, em base32 legível.
///
/// Sem `0`, `1`, `I`, `O` e `L`: o alfabeto de Crockford, porque este token vai
/// ser lido em voz alta e digitado à mão pelo menos uma vez.
fn gerar_token() -> String {
    const ALFABETO: &[u8] = b"23456789ABCDEFGHJKMNPQRSTVWXYZ";
    let bruto: [u8; 20] = rand::random();
    bruto
        .iter()
        .filter_map(|byte| {
            ALFABETO
                .get(usize::from(*byte) % ALFABETO.len())
                .map(|c| char::from(*c))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::persistence::Location;

    /// Duas impressões de mentira: a admissão só as guarda e compara.
    const MARCELA: &str = "aaaa1111";
    const PIRES: &str = "bbbb2222";

    fn persistence() -> Persistence {
        let persistence = Persistence::open(&Location::Memory).expect("banco em memória");
        // O servidor real semeia a sala de voz padrão ao subir; um banco recém-migrado
        // está vazio, e um teste de fechadura precisa de uma porta.
        persistence
            .connection()
            .execute(
                "INSERT INTO voice_rooms (id, name, member_limit, position) VALUES (1, 'SALA-01', 20, 0)",
                [],
            )
            .expect("semear a sala de voz");
        persistence
    }

    #[test]
    fn um_server_sem_configuracao_deixa_qualquer_um_entrar() {
        // É o padrão de propósito: é o que faz o teste em rede local funcionar
        // sem cerimônia. O aviso ao subir é que impede isso de ser esquecido.
        let mut persistence = persistence();
        let politica = Politica::carregar(&persistence).expect("política");

        assert!(politica.aberto());
        assert_eq!(
            politica
                .admitir(&mut persistence, None, MARCELA)
                .expect("admitir"),
            Ok(())
        );
    }

    #[test]
    fn com_senha_configurada_a_porta_fecha() {
        let mut persistence = persistence();
        definir_senha(&mut persistence, Some("terceiro impacto")).expect("definir");
        let politica = Politica::carregar(&persistence).expect("política");

        assert!(!politica.aberto());
        assert_eq!(
            politica
                .admitir(&mut persistence, None, MARCELA)
                .expect("admitir"),
            Err(Recusa::SegredoAusente)
        );
        assert_eq!(
            politica
                .admitir(&mut persistence, Some("errada"), MARCELA)
                .expect("admitir"),
            Err(Recusa::SegredoInvalido)
        );
        assert_eq!(
            politica
                .admitir(&mut persistence, Some("terceiro impacto"), MARCELA)
                .expect("admitir"),
            Ok(())
        );
    }

    #[test]
    fn a_senha_nao_fica_em_texto_puro_no_banco() {
        // O operador tem o arquivo de qualquer jeito; o que se protege é o dia
        // em que o banco vaza por outro caminho — backup, disco, engano.
        let mut persistence = persistence();
        definir_senha(&mut persistence, Some("terceiro impacto")).expect("definir");

        let guardado: String = persistence
            .connection()
            .query_row(
                "SELECT valor FROM configuracao WHERE chave = 'senha_server'",
                [],
                |linha| linha.get(0),
            )
            .expect("ler");

        assert!(!guardado.contains("terceiro impacto"));
        assert!(guardado.starts_with("$argon2id$"), "{guardado}");
    }

    #[test]
    fn um_convite_vale_uma_vez_e_so() {
        // A propriedade que torna seguro pôr um convite numa URL: depois de
        // usado, vazar não vale nada. Para **outra pessoa**: o uso é por
        // pessoa desde o ADR 0071, e quem o gastou volta com ele.
        let mut persistence = persistence();
        let token = criar_convite(&mut persistence, "marcela").expect("criar");
        let politica = Politica::carregar(&persistence).expect("política");

        assert_eq!(
            politica
                .admitir(&mut persistence, Some(&token), MARCELA)
                .expect("admitir"),
            Ok(())
        );
        assert_eq!(
            politica
                .admitir(&mut persistence, Some(&token), PIRES)
                .expect("admitir"),
            Err(Recusa::ConviteGasto)
        );
    }

    // ------------------------------------------------ o convite VIP, ADR 0071

    /// Os termos de um convite de teste: `usos` usos, sete dias, entra direto.
    fn termos(usos: u32) -> TermosDoConvite {
        TermosDoConvite {
            observacao: "para o grupo".into(),
            usos_maximos: usos,
            ..TermosDoConvite::default()
        }
    }

    #[test]
    fn um_convite_de_tres_usos_deixa_entrar_tres_pessoas_e_nao_a_quarta() {
        let mut banco = persistence();
        let token = criar_convite_com(&mut banco, &termos(3)).expect("criar");
        let politica = Politica::carregar(&banco).expect("política");

        for quem in ["p1", "p2", "p3"] {
            assert_eq!(
                politica
                    .admitir(&mut banco, Some(&token), quem)
                    .expect("admitir"),
                Ok(()),
                "{quem} devia entrar"
            );
        }
        assert_eq!(
            politica
                .admitir(&mut banco, Some(&token), "p4")
                .expect("admitir"),
            Err(Recusa::ConviteGasto)
        );

        let lista = listar_convites(&banco).expect("listar");
        assert_eq!(lista.len(), 1);
        assert_eq!((lista[0].usos_gastos, lista[0].usos_maximos), (3, 3));
        let quem: Vec<&str> = lista[0]
            .quem_entrou
            .iter()
            .map(|q| q.impressao.as_str())
            .collect();
        assert_eq!(quem, ["p1", "p2", "p3"]);
    }

    #[test]
    fn quem_ja_entrou_com_o_convite_volta_sem_gastar_outro_uso() {
        // O uso é contado por pessoa, e não por conexão: quem cai, recusa os
        // MODs ou volta amanhã com o mesmo link não gasta o uso de um amigo.
        let mut banco = persistence();
        let token = criar_convite_com(&mut banco, &termos(2)).expect("criar");
        let politica = Politica::carregar(&banco).expect("política");

        for _ in 0..4 {
            assert_eq!(
                politica
                    .admitir(&mut banco, Some(&token), MARCELA)
                    .expect("admitir"),
                Ok(())
            );
        }
        let lista = listar_convites(&banco).expect("listar");
        assert_eq!(
            lista[0].usos_gastos, 1,
            "quatro voltas da mesma pessoa gastaram mais de um uso"
        );

        // E o uso que sobrou é de outra pessoa.
        assert_eq!(
            politica
                .admitir(&mut banco, Some(&token), PIRES)
                .expect("admitir"),
            Ok(())
        );
        // Esgotado, e quem já entrou continua voltando — a conferência sabe
        // quem é, sem ainda ter prova (a prova é a do `gastar`).
        assert_eq!(
            politica
                .admitir(&mut banco, Some(&token), MARCELA)
                .expect("admitir"),
            Ok(())
        );
        assert_eq!(
            politica
                .admitir(&mut banco, Some(&token), "p3")
                .expect("admitir"),
            Err(Recusa::ConviteGasto)
        );
    }

    #[test]
    fn duas_pessoas_no_ultimo_uso_so_uma_entra() {
        // A corrida que o `UPDATE` condicionado decide: as duas conferem com
        // sucesso, e é o gasto que escolhe.
        let mut banco = persistence();
        let token = criar_convite_com(&mut banco, &termos(2)).expect("criar");
        let politica = Politica::carregar(&banco).expect("política");
        assert_eq!(
            politica
                .admitir(&mut banco, Some(&token), "p1")
                .expect("admitir"),
            Ok(())
        );

        let da_marcela = politica
            .avaliar(&banco, Some(&token), Some(MARCELA))
            .expect("avaliar")
            .expect("aceito");
        let do_pires = politica
            .avaliar(&banco, Some(&token), Some(PIRES))
            .expect("avaliar")
            .expect("aceito");

        assert_eq!(
            gastar(&mut banco, &da_marcela, MARCELA, "marcela").expect("gastar"),
            Ok(())
        );
        assert_eq!(
            gastar(&mut banco, &do_pires, PIRES, "pires").expect("gastar"),
            Err(Recusa::ConviteGasto)
        );
        let lista = listar_convites(&banco).expect("listar");
        assert_eq!(
            lista[0].usos_gastos, 2,
            "o perdedor da corrida gastou um uso"
        );
        assert_eq!(lista[0].quem_entrou.len(), 2);
    }

    #[test]
    fn um_convite_com_prazo_vence_e_um_sem_prazo_nao() {
        let mut banco = persistence();
        let com_prazo = criar_convite_com(
            &mut banco,
            &TermosDoConvite {
                validade_s: Some(24 * 60 * 60),
                ..termos(5)
            },
        )
        .expect("criar");
        let sem_prazo = criar_convite_com(
            &mut banco,
            &TermosDoConvite {
                validade_s: None,
                ..termos(5)
            },
        )
        .expect("criar");
        // Os dois «criados» há um ano.
        banco
            .connection()
            .execute(
                "UPDATE convites SET criado_em = criado_em - 31536000, expira_em = expira_em - 31536000",
                [],
            )
            .expect("envelhecer");
        let politica = Politica::carregar(&banco).expect("política");

        assert_eq!(
            politica
                .admitir(&mut banco, Some(&com_prazo), MARCELA)
                .expect("admitir"),
            Err(Recusa::ConviteExpirado)
        );
        assert_eq!(
            politica
                .admitir(&mut banco, Some(&sem_prazo), MARCELA)
                .expect("admitir"),
            Ok(())
        );

        let lista = listar_convites(&banco).expect("listar");
        let sem = lista
            .iter()
            .find(|c| c.token == sem_prazo)
            .expect("o sem prazo");
        assert_eq!(sem.expira_em, None);
        let com = lista
            .iter()
            .find(|c| c.token == com_prazo)
            .expect("o com prazo");
        assert!(com.expira_em.is_some());
    }

    #[test]
    fn um_convite_revogado_nao_abre_nem_para_quem_ja_entrou() {
        let mut banco = persistence();
        let token = criar_convite_com(&mut banco, &termos(5)).expect("criar");
        let politica = Politica::carregar(&banco).expect("política");
        assert_eq!(
            politica
                .admitir(&mut banco, Some(&token), MARCELA)
                .expect("admitir"),
            Ok(())
        );

        assert!(revogar_convite(&mut banco, &token).expect("revogar"));
        assert!(
            !revogar_convite(&mut banco, &token).expect("de novo"),
            "revogar duas vezes disse que havia o que revogar"
        );

        for quem in [MARCELA, PIRES] {
            assert_eq!(
                politica
                    .admitir(&mut banco, Some(&token), quem)
                    .expect("admitir"),
                Err(Recusa::ConviteRevogado),
                "{quem}"
            );
        }
        // A lista continua dizendo quem entrou com ele.
        let lista = listar_convites(&banco).expect("listar");
        assert!(lista[0].revogado_em.is_some());
        assert_eq!(lista[0].quem_entrou.len(), 1);
    }

    #[test]
    fn revogar_no_meio_do_aperto_vale_para_o_gasto() {
        // Entre conferir e gastar cabe o aperto de mão inteiro.
        let mut banco = persistence();
        let token = criar_convite_com(&mut banco, &termos(5)).expect("criar");
        let politica = Politica::carregar(&banco).expect("política");
        let passe = politica
            .avaliar(&banco, Some(&token), Some(MARCELA))
            .expect("avaliar")
            .expect("aceito");

        revogar_convite(&mut banco, &token).expect("revogar");
        assert_eq!(
            gastar(&mut banco, &passe, MARCELA, "marcela").expect("gastar"),
            Err(Recusa::ConviteRevogado)
        );
    }

    #[test]
    fn o_passe_diz_se_o_convite_entra_direto() {
        let mut banco = persistence();
        let vip = criar_convite_com(&mut banco, &termos(1)).expect("criar");
        let comum = criar_convite(&mut banco, "pelo porteiro").expect("criar");
        let politica = Politica::carregar(&banco).expect("política");

        let passe = |token: &str| {
            politica
                .avaliar(&banco, Some(token), None)
                .expect("avaliar")
                .expect("aceito")
        };
        assert!(passe(&vip).entra_direto());
        assert_eq!(passe(&vip).observacao(), Some("para o grupo"));
        assert!(!passe(&comum).entra_direto());
        assert_eq!(passe(&comum).observacao(), Some("pelo porteiro"));
        assert!(!Passe::livre().entra_direto());
    }

    #[test]
    fn os_convites_de_antes_migram_como_se_comportavam() {
        // Um banco parado na 21, com um convite gasto e um que ainda vale. A
        // 22 os deixa como eram: um uso, passa pelo porteiro, o prazo de
        // sempre.
        let pasta = tempfile::tempdir().expect("pasta");
        let arquivo = pasta.path().join("antes.db");
        let agora = now_seconds();
        {
            let conexao = Connection::open(&arquivo).expect("abrir");
            conexao
                .execute_batch(
                    "CREATE TABLE schema_version (
                         version    INTEGER PRIMARY KEY,
                         applied_at INTEGER NOT NULL
                     ) STRICT;",
                )
                .expect("versões");
            for migracao in crate::persistence::schema::MIGRATIONS
                .iter()
                .take_while(|m| m.version <= 21)
            {
                conexao
                    .execute_batch(migracao.sql)
                    .expect("migrar até a 21");
                conexao
                    .execute(
                        "INSERT INTO schema_version (version, applied_at) VALUES (?1, 0)",
                        params![migracao.version],
                    )
                    .expect("anotar");
            }
            conexao
                .execute(
                    "INSERT INTO convites (token, criado_em, expira_em, usado_em, observacao)
                     VALUES ('GASTO', ?1, ?2, ?1, 'velho gasto'),
                            ('VALE', ?1, ?2, NULL, 'velho valendo')",
                    params![agora, agora + 100],
                )
                .expect("convites de antes");
        }

        let mut banco = Persistence::open(&Location::File(arquivo)).expect("migrar");
        let lista = listar_convites(&banco).expect("listar");
        let gasto = lista.iter().find(|c| c.token == "GASTO").expect("o gasto");
        let vale = lista
            .iter()
            .find(|c| c.token == "VALE")
            .expect("o que vale");
        for convite in [gasto, vale] {
            assert_eq!(convite.usos_maximos, 1, "{}", convite.token);
            assert!(
                !convite.entra_direto,
                "{} passou a entrar direto",
                convite.token
            );
            assert_eq!(convite.expira_em, Some(agora + 100), "{}", convite.token);
            assert_eq!(convite.revogado_em, None);
        }
        assert_eq!(gasto.usos_gastos, 1);
        assert_eq!(vale.usos_gastos, 0);

        let politica = Politica::carregar(&banco).expect("política");
        assert_eq!(
            politica
                .admitir(&mut banco, Some("GASTO"), MARCELA)
                .expect("admitir"),
            Err(Recusa::ConviteGasto)
        );
        assert_eq!(
            politica
                .admitir(&mut banco, Some("VALE"), MARCELA)
                .expect("admitir"),
            Ok(())
        );
        assert_eq!(
            politica
                .admitir(&mut banco, Some("VALE"), PIRES)
                .expect("admitir"),
            Err(Recusa::ConviteGasto),
            "o convite de uso único virou de dois"
        );
    }

    #[test]
    fn zero_usos_vira_um() {
        let mut banco = persistence();
        criar_convite_com(&mut banco, &termos(0)).expect("criar");
        assert_eq!(listar_convites(&banco).expect("listar")[0].usos_maximos, 1);
    }

    #[test]
    fn conferir_um_convite_nao_o_gasta() {
        // O defeito que a portaria do ADR 0030 tornou constante: quem bate e é
        // mandado esperar não pode ter o convite queimado pela batida, ou volta
        // aprovado e sem credencial nenhuma.
        let mut persistence = persistence();
        let token = criar_convite(&mut persistence, "marcela").expect("criar");
        let politica = Politica::carregar(&persistence).expect("política");

        let passe = politica
            .avaliar(&persistence, Some(&token), None)
            .expect("avaliar")
            .expect("aceito");

        // Conferido três vezes e ainda de pé.
        for _ in 0..3 {
            assert!(politica
                .avaliar(&persistence, Some(&token), None)
                .expect("avaliar")
                .is_ok());
        }

        assert_eq!(
            gastar(&mut persistence, &passe, MARCELA, "marcela").expect("gastar"),
            Ok(())
        );
        // E depois de gasto, gasto.
        assert_eq!(
            politica
                .avaliar(&persistence, Some(&token), None)
                .expect("avaliar")
                .unwrap_err(),
            Recusa::ConviteGasto
        );
    }

    #[test]
    fn dois_passes_do_mesmo_convite_nao_entram_os_dois() {
        // A corrida que o `UPDATE ... WHERE usado_em IS NULL` existe para
        // perder. Separar conferir de gastar não pode tê-la reaberto: os dois
        // conferem com sucesso, e é o gasto que decide.
        let mut persistence = persistence();
        let token = criar_convite(&mut persistence, "").expect("criar");
        let politica = Politica::carregar(&persistence).expect("política");

        let primeiro = politica
            .avaliar(&persistence, Some(&token), None)
            .expect("avaliar")
            .expect("aceito");
        let segundo = politica
            .avaliar(&persistence, Some(&token), None)
            .expect("avaliar")
            .expect("aceito");

        assert_eq!(
            gastar(&mut persistence, &primeiro, MARCELA, "marcela").expect("gastar"),
            Ok(())
        );
        assert_eq!(
            gastar(&mut persistence, &segundo, PIRES, "pires").expect("gastar"),
            Err(Recusa::ConviteGasto)
        );
    }

    #[test]
    fn um_passe_de_senha_nao_deve_nada() {
        // Gastar tem que ser inócuo quando não houve convite, ou o caminho da
        // senha passaria por um `UPDATE` sem alvo e leria zero linhas alteradas
        // como recusa.
        let mut persistence = persistence();
        definir_senha(&mut persistence, Some("terceiro impacto")).expect("definir");
        let politica = Politica::carregar(&persistence).expect("política");

        let passe = politica
            .avaliar(&persistence, Some("terceiro impacto"), None)
            .expect("avaliar")
            .expect("aceito");
        assert_eq!(
            gastar(&mut persistence, &passe, MARCELA, "marcela").expect("gastar"),
            Ok(())
        );
        assert_eq!(
            gastar(&mut persistence, &passe, MARCELA, "marcela").expect("de novo"),
            Ok(())
        );
    }

    #[test]
    fn um_convite_vencido_nao_abre() {
        let mut persistence = persistence();
        let token = criar_convite(&mut persistence, "atrasado").expect("criar");
        persistence
            .connection()
            .execute(
                "UPDATE convites SET expira_em = ?1 WHERE token = ?2",
                params![now_seconds() - 1, token],
            )
            .expect("envelhecer");

        let politica = Politica::carregar(&persistence).expect("política");
        assert_eq!(
            politica
                .admitir(&mut persistence, Some(&token), MARCELA)
                .expect("admitir"),
            Err(Recusa::ConviteExpirado)
        );
    }

    #[test]
    fn senha_e_convite_convivem() {
        // O operador pode ter uma senha para o grupo fixo e convites para
        // visitas, sem escolher entre os dois.
        let mut persistence = persistence();
        definir_senha(&mut persistence, Some("terceiro impacto")).expect("definir");
        let token = criar_convite(&mut persistence, "visita").expect("criar");
        let politica = Politica::carregar(&persistence).expect("política");

        assert_eq!(
            politica
                .admitir(&mut persistence, Some("terceiro impacto"), MARCELA)
                .expect("admitir"),
            Ok(())
        );
        assert_eq!(
            politica
                .admitir(&mut persistence, Some(&token), MARCELA)
                .expect("admitir"),
            Ok(())
        );
    }

    /// **Uma falha ao ler a política fecha a porta em vez de abri-la.**
    ///
    /// A leitura da senha terminava em `.ok()` e a contagem dos convites em
    /// `.unwrap_or(0)`: um banco que não respondia virava «sem senha e sem
    /// convites», isto é, um servidor aberto, e entrava qualquer um. As
    /// tabelas nascem na migração 2, então um banco sem elas é falha de
    /// verdade, e não versão velha.
    #[test]
    fn uma_falha_ao_ler_a_politica_fecha_a_porta_em_vez_de_abrir() {
        // (1) Com senha, e a tabela da senha some debaixo da leitura.
        let mut com_senha = persistence();
        definir_senha(&mut com_senha, Some("x")).expect("definir");
        com_senha
            .connection()
            .execute("DROP TABLE configuracao", [])
            .expect("derrubar a tabela da senha para simular a falha");
        let lida = Politica::carregar(&com_senha);
        assert!(
            lida.is_err(),
            "o banco não respondeu ao ler a senha, e a política saiu como lida — aberta, se \
             não houver convite: {lida:?}"
        );

        // (2) Só com convites, e a tabela dos convites some.
        let mut com_convites = persistence();
        criar_convite(&mut com_convites, "marcela").expect("criar");
        com_convites
            .connection()
            .execute("DROP TABLE convites", [])
            .expect("derrubar a tabela dos convites para simular a falha");
        let lida = Politica::carregar(&com_convites);
        assert!(
            lida.is_err(),
            "o banco não respondeu ao contar os convites, e a política saiu como lida — \
             aberta, se não houver senha: {lida:?}"
        );
    }

    /// Uma falha ao conferir um convite é erro de banco, e não «segredo
    /// inválido».
    ///
    /// A porta já ficava fechada; o que se perdia era o motivo. Quem chega
    /// recebe `CredentialRejected` dos dois jeitos, mas o log de quem opera
    /// dizia «admissão recusada: SegredoInvalido» para um banco que não
    /// respondeu — e as duas coisas pedem ações bem diferentes dele.
    #[test]
    fn uma_falha_ao_conferir_o_convite_e_erro_e_nao_segredo_invalido() {
        let mut banco = persistence();
        let token = criar_convite(&mut banco, "marcela").expect("criar");
        let politica = Politica::carregar(&banco).expect("política");
        banco
            .connection()
            .execute("DROP TABLE convites", [])
            .expect("derrubar a tabela dos convites para simular a falha");

        let avaliado = politica.avaliar(&banco, Some(&token), None);
        assert!(
            avaliado.is_err(),
            "o banco não respondeu ao conferir o convite, e a resposta foi uma recusa comum, \
             que vai ao log como segredo inválido: {avaliado:?}"
        );
    }

    #[test]
    fn tirar_a_senha_reabre_o_server_se_nao_houver_convites() {
        let mut persistence = persistence();
        definir_senha(&mut persistence, Some("temporária")).expect("definir");
        assert!(!Politica::carregar(&persistence).expect("política").aberto());

        definir_senha(&mut persistence, None).expect("remover");
        assert!(Politica::carregar(&persistence).expect("política").aberto());
    }

    #[test]
    fn dois_tokens_nunca_saem_iguais() {
        let mut persistence = persistence();
        let tokens: std::collections::HashSet<String> = (0..200)
            .map(|_| criar_convite(&mut persistence, "").expect("criar"))
            .collect();
        assert_eq!(tokens.len(), 200);
    }

    #[test]
    fn o_token_da_para_ditar_por_telefone() {
        // Sem 0, 1, I, O e L. Alguém vai ler isto em voz alta.
        let mut persistence = persistence();
        let token = criar_convite(&mut persistence, "").expect("criar");

        assert_eq!(token.len(), 20);
        for confuso in ['0', '1', 'I', 'O', 'L'] {
            assert!(!token.contains(confuso), "{token} contém {confuso}");
        }
    }

    #[test]
    fn um_voice_room_sem_senha_aceita_qualquer_membro() {
        let persistence = persistence();
        assert!(voice_room_liberado(&persistence, VoiceRoomId(1), None));
    }

    #[test]
    fn um_voice_room_com_senha_recusa_quem_nao_a_tem() {
        // A fechadura que existia no protocolo, era anunciada ao cliente em
        // `password_required` e nunca era conferida.
        let mut persistence = persistence();
        definir_senha_voice_room(&mut persistence, VoiceRoomId(1), Some("geofront"))
            .expect("definir");

        assert!(!voice_room_liberado(&persistence, VoiceRoomId(1), None));
        assert!(!voice_room_liberado(
            &persistence,
            VoiceRoomId(1),
            Some("errada")
        ));
        assert!(voice_room_liberado(
            &persistence,
            VoiceRoomId(1),
            Some("geofront")
        ));
    }

    #[test]
    fn um_voice_room_que_nao_existe_nao_libera() {
        // Um erro de digitação não deve virar entrada silenciosa em lugar
        // nenhum.
        let persistence = persistence();
        assert!(!voice_room_liberado(&persistence, VoiceRoomId(9999), None));
    }

    #[test]
    fn erro_de_infraestrutura_no_banco_fica_distinguivel_de_sala_inexistente() {
        // `.ok()` fazia um SQLITE_BUSY passar pelo mesmo caminho de «essa sala
        // não existe» — a mesma recusa seja qual for o motivo, e nenhum jeito
        // de saber depois qual dos dois aconteceu. A recusa continua igual
        // (é a resposta segura dos dois lados), mas o motivo tem que ficar no
        // log: quem opera precisa saber se digitou o número errado ou se o
        // banco travou.
        use std::io::Write;
        use std::sync::{Arc, Mutex};

        #[derive(Clone, Default)]
        struct Buffer(Arc<Mutex<Vec<u8>>>);
        impl Write for Buffer {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                self.0.lock().expect("lock").extend_from_slice(buf);
                Ok(buf.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }

        let persistence = persistence();
        // Uma falha de infraestrutura de verdade, e não uma sala que nunca
        // existiu: a tabela sai debaixo da consulta.
        persistence
            .connection()
            .execute("DROP TABLE voice_rooms", [])
            .expect("derrubar a tabela para simular a falha");

        let buffer = Buffer::default();
        let capturado = buffer.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(move || capturado.clone())
            .without_time()
            .finish();

        // Sem ele, a linha pode sumir quando a bateria roda em paralelo
        // (pendência 56): ver `rastro_de_teste::segundo_despachante`.
        crate::rastro_de_teste::segundo_despachante();
        let liberado = tracing::subscriber::with_default(subscriber, || {
            voice_room_liberado(&persistence, VoiceRoomId(1), None)
        });

        assert!(
            !liberado,
            "erro de banco continua recusando — é a resposta segura"
        );
        let log = String::from_utf8(buffer.0.lock().expect("lock").clone()).expect("utf8");
        assert!(
            log.contains("não consegui checar a sala de voz"),
            "o erro de infraestrutura tinha que aparecer no log, distinto de uma \
             sala que não existe: {log:?}"
        );
    }

    #[test]
    fn a_senha_do_voice_room_tambem_e_hasheada() {
        let mut persistence = persistence();
        definir_senha_voice_room(&mut persistence, VoiceRoomId(1), Some("geofront"))
            .expect("definir");

        let guardado: String = persistence
            .connection()
            .query_row(
                "SELECT password_hash FROM voice_rooms WHERE id = 1",
                [],
                |l| l.get(0),
            )
            .expect("ler");
        assert!(guardado.starts_with("$argon2id$"), "{guardado}");
    }

    #[test]
    fn um_hash_corrompido_recusa_em_vez_de_aceitar() {
        // A falha tem de cair para o lado fechado.
        let mut persistence = persistence();
        persistence
            .connection()
            .execute(
                "INSERT INTO configuracao (chave, valor) VALUES ('senha_server', 'lixo')",
                [],
            )
            .expect("gravar lixo");

        let politica = Politica::carregar(&persistence).expect("política");
        assert_eq!(
            politica
                .admitir(&mut persistence, Some("lixo"), MARCELA)
                .expect("admitir"),
            Err(Recusa::SegredoInvalido)
        );
    }

    /// O teto de Argon2 simultâneos vale de verdade: dezesseis conferências
    /// pedidas juntas nunca põem mais que [`ARGON2_SIMULTANEOS`] em pé. Sem
    /// ele, um aperto de mão por endereço punha um Argon2 de 19 MiB em pé
    /// cada, antes de qualquer autenticação.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn as_conferencias_de_senha_tem_teto_de_simultaneas() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;
        let em_pe = Arc::new(AtomicUsize::new(0));
        let maior = Arc::new(AtomicUsize::new(0));
        let pedidas: Vec<_> = (0..16)
            .map(|_| {
                let (em_pe, maior) = (Arc::clone(&em_pe), Arc::clone(&maior));
                tokio::spawn(conferir_fora_do_executor(move || {
                    let agora = em_pe.fetch_add(1, Ordering::SeqCst) + 1;
                    maior.fetch_max(agora, Ordering::SeqCst);
                    std::thread::sleep(std::time::Duration::from_millis(30));
                    em_pe.fetch_sub(1, Ordering::SeqCst);
                    true
                }))
            })
            .collect();
        for pedida in pedidas {
            assert!(pedida.await.unwrap(), "a conferência perdeu a resposta");
        }
        let maior = maior.load(Ordering::SeqCst);
        assert!(
            (1..=ARGON2_SIMULTANEOS).contains(&maior),
            "{maior} conferências em pé ao mesmo tempo; o teto é {ARGON2_SIMULTANEOS}"
        );
    }
}
