//! **O servidor cego no app nativo** (ADR 0076): o que só o desktop faz.
//!
//! O chaveiro e a mensagem trancada moram no `seele-sessao` (o `Room`
//! armado, [`crate::sala_cega`]); aqui fica o que encosta na identidade, no
//! disco e no acaso do sistema:
//!
//! - o **material** do `Hello` ([`material_do_hello`]): a X25519 derivada da
//!   Ed25519 da `identity.key` (nada novo a guardar), assinada por ela;
//! - a **chave de envelope** que arma o `Room` ([`chave_de_envelope`]);
//! - o **acaso** do sistema ([`acaso`]);
//! - a **cifra do anexo** que sobe ([`CifraDoAnexo`]) e a **decifra** do que
//!   desce ([`ChavesDoAnexo`]), bloco a bloco, sem o arquivo inteiro na memória
//!   na subida;
//! - os **servidores que este app sabe cegos**, pela impressão do certificado
//!   ([`ServidoresCegos`]): num deles, nada sai em claro antes do `CegoEstado`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use ed25519_dalek::{Signer as _, SigningKey};
use seele_proto::cego::{
    self, ChaveDeEnvelope, ChaveDoGrupo, CifradorDeAnexo, ErroCego, BLOCO_DO_ANEXO,
};
/// O segredo do `cego=` do link, de ida e de volta, e o teto do texto cego:
/// a FFI não vê o `seele-proto` (ADR 0002).
pub use seele_proto::cego::{segredo_do_link, segredo_para_o_link, MAX_TEXTO};

/// O material de chave que vai no `Hello` (`material_e2ee`): a X25519
/// derivada da identidade, assinada por ela. Vai sempre: um servidor comum
/// o ignora, e um cego o repassa a quem sela a chave do grupo.
#[must_use]
pub fn material_do_hello(identidade: &SigningKey) -> Vec<u8> {
    let publica = chave_de_envelope(identidade).publica();
    let assinatura = identidade.sign(&cego::o_que_se_assina(&publica)).to_bytes();
    cego::material(&publica, &assinatura)
}

/// A chave de envelope da pessoa, derivada da semente da identidade.
#[must_use]
pub fn chave_de_envelope(identidade: &SigningKey) -> ChaveDeEnvelope {
    ChaveDeEnvelope::da_semente(&identidade.to_bytes())
}

/// **Quem registra o que este app sela** (a lista de quem tem a chave, o
/// 17): a identidade, o material do `Hello` e quem assina com a
/// `identity.key`. Vai ao `Room::assinar_registros_cegos`.
#[must_use]
pub fn quem_registra(
    identidade: &SigningKey,
) -> (Vec<u8>, Vec<u8>, seele_sessao::sala_cega::Assinador) {
    let chave = identidade.clone();
    (
        identidade.verifying_key().to_bytes().to_vec(),
        material_do_hello(identidade),
        seele_sessao::sala_cega::Assinador(std::sync::Arc::new(move |bytes: &[u8]| {
            chave.sign(bytes).to_bytes()
        })),
    )
}

/// Enche `buf` com bytes do sistema. Um sistema sem acaso é um sistema
/// quebrado; aqui ele não derruba a sessão, e o que sair com zeros é
/// recusado adiante (uma época de zeros não sela).
pub fn acaso(buf: &mut [u8]) {
    for pedaco in buf.chunks_mut(32) {
        if let Ok(sorteado) = cego::acaso::<32>() {
            let n = pedaco.len();
            pedaco.copy_from_slice(sorteado.get(..n).unwrap_or_default());
        }
    }
}

/// O que cifra um arquivo que sobe: a chave da época atual e o sal (um por
/// arquivo). Dois cifradores com os mesmos dois dão os mesmos bytes, e é
/// isso que deixa a subida fazer as duas passadas de sempre (o hash, depois
/// os bytes) sem guardar o arquivo cifrado.
#[derive(Clone)]
pub struct CifraDoAnexo {
    chave: ChaveDoGrupo,
    sal: [u8; 32],
}

impl std::fmt::Debug for CifraDoAnexo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CifraDoAnexo")
            .field("epoca", &self.chave.epoca)
            .finish_non_exhaustive()
    }
}

impl CifraDoAnexo {
    /// Com a chave da época atual e um sal sorteado.
    #[must_use]
    pub fn nova(chave: ChaveDoGrupo) -> Self {
        let mut sal = [0_u8; 32];
        acaso(&mut sal);
        Self { chave, sal }
    }

    /// O tamanho do arquivo cifrado de um arquivo de `claro` bytes.
    #[must_use]
    pub const fn tamanho(claro: u64) -> u64 {
        cego::tamanho_do_anexo_cifrado(claro)
    }

    /// Um leitor que entrega o arquivo **cifrado**, pedaço a pedaço.
    #[must_use]
    pub fn leitor(&self, tamanho_claro: u64) -> LeitorCifrado {
        LeitorCifrado {
            cifrador: CifradorDeAnexo::novo(&self.chave, self.sal),
            restante: tamanho_claro,
            comecou: false,
            acabou: false,
        }
    }
}

/// Cifra um arquivo que se lê aos pedaços: o cabeçalho, depois um bloco
/// cifrado por [`BLOCO_DO_ANEXO`] bytes de claro.
#[derive(Debug)]
pub struct LeitorCifrado {
    cifrador: CifradorDeAnexo,
    restante: u64,
    comecou: bool,
    acabou: bool,
}

impl LeitorCifrado {
    /// O próximo pedaço cifrado, lendo de `arquivo` o claro que ele precisa.
    /// `None` no fim.
    ///
    /// # Errors
    ///
    /// Uma leitura que falha, um arquivo que encolheu no meio (o hash não
    /// fecharia), ou a cifra recusando a forma.
    pub async fn proximo<R: tokio::io::AsyncRead + Unpin>(
        &mut self,
        arquivo: &mut R,
    ) -> anyhow::Result<Option<Vec<u8>>> {
        use tokio::io::AsyncReadExt as _;
        if !self.comecou {
            self.comecou = true;
            return Ok(Some(self.cifrador.cabecalho().to_vec()));
        }
        if self.acabou {
            return Ok(None);
        }
        let tamanho = usize::try_from(self.restante.min(BLOCO_DO_ANEXO as u64)).unwrap_or(0);
        let mut claro = vec![0_u8; tamanho];
        arquivo.read_exact(&mut claro).await?;
        self.restante -= tamanho as u64;
        let ultimo = self.restante == 0;
        self.acabou = ultimo;
        Ok(Some(self.cifrador.bloco(&claro, ultimo).map_err(|e| {
            anyhow::anyhow!("a cifra do anexo recusou: {e}")
        })?))
    }
}

/// As chaves que este app tem, para decifrar um anexo que desceu.
#[derive(Clone, Default)]
pub struct ChavesDoAnexo(Vec<ChaveDoGrupo>);

impl std::fmt::Debug for ChavesDoAnexo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let epocas: Vec<u32> = self.0.iter().map(|c| c.epoca).collect();
        f.debug_tuple("ChavesDoAnexo").field(&epocas).finish()
    }
}

impl ChavesDoAnexo {
    /// As chaves de todas as épocas do chaveiro.
    #[must_use]
    pub fn do_chaveiro(chaveiro: &crate::chaveiro_cego::Chaveiro) -> Self {
        Self(
            chaveiro
                .epocas()
                .filter_map(|e| chaveiro.chave(e).cloned())
                .collect(),
        )
    }

    /// Decifra um arquivo inteiro que está na memória.
    ///
    /// # Errors
    ///
    /// Os de [`cego::decifrar_anexo`].
    pub fn decifrar(&self, cifrado: &[u8]) -> Result<Vec<u8>, ErroCego> {
        cego::decifrar_anexo(|e| self.0.iter().find(|c| c.epoca == e), cifrado)
    }

    /// Decifra no lugar o arquivo salvo em `caminho`: o claro vai a um
    /// arquivo ao lado e toma o nome dele. O cifrado nunca fica com o nome
    /// de verdade se não abrir: ele é apagado.
    ///
    /// # Errors
    ///
    /// A leitura, a decifra ou a gravação.
    pub fn decifrar_no_lugar(&self, caminho: &Path) -> anyhow::Result<()> {
        let cifrado = std::fs::read(caminho)?;
        let claro = match self.decifrar(&cifrado) {
            Ok(claro) => claro,
            Err(erro) => {
                let _ = std::fs::remove_file(caminho);
                anyhow::bail!("o anexo cego não abriu: {erro}");
            }
        };
        let mut ao_lado = caminho.as_os_str().to_owned();
        ao_lado.push(".seele-claro");
        let ao_lado = PathBuf::from(ao_lado);
        std::fs::write(&ao_lado, claro)?;
        std::fs::rename(&ao_lado, caminho)?;
        Ok(())
    }
}

/// Por que um texto ou um arquivo não sai num servidor cego.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NaoSai {
    /// Ainda sem a chave da época atual (ou o servidor ainda não disse que
    /// é cego, quando se sabe que é): nada sai em claro.
    AindaSemAChave,
    /// O texto cifrado não cabe ([`cego::MAX_TEXTO`]).
    Longo,
}

impl NaoSai {
    fn de(erro: ErroCego) -> Self {
        if erro == ErroCego::Longo {
            Self::Longo
        } else {
            Self::AindaSemAChave
        }
    }

    /// A recusa da pendente que não saiu, no vocabulário da conversa.
    #[must_use]
    pub fn recusa(self) -> seele_proto::control::MessageRefusal {
        match self {
            Self::AindaSemAChave => seele_proto::control::MessageRefusal::ServidorCego,
            Self::Longo => seele_proto::control::MessageRefusal::TooLong {
                limit: u32::try_from(cego::MAX_TEXTO).unwrap_or(u32::MAX),
            },
        }
    }
}

/// **O corpo que vai ao fio** para um texto: o mesmo texto num servidor
/// comum, e o corpo cego (`cego1:…`) num servidor cego — ou que se sabe
/// cego e ainda não disse. Nunca o texto em claro a um servidor cego.
///
/// # Errors
///
/// [`NaoSai`].
pub fn corpo_para_o_fio(
    room: &crate::state::Room,
    canal: seele_proto::ids::ChannelId,
    texto: &str,
) -> Result<String, NaoSai> {
    if room.pode_mandar_em_claro() {
        return Ok(texto.to_owned());
    }
    room.cifrar_corpo(canal, &cego::Conteudo::texto(texto))
        .map_err(NaoSai::de)
}

/// O canal de uma mensagem que o `Room` conhece, para cifrar a edição dela
/// (o canal vai nos dados associados).
#[must_use]
pub fn canal_da_mensagem(
    room: &crate::state::Room,
    mensagem: seele_proto::ids::MessageId,
) -> Option<seele_proto::ids::ChannelId> {
    room.mensagens
        .iter()
        .find(|(_, lista)| lista.iter().any(|m| m.id == mensagem))
        .map(|(canal, _)| *canal)
}

/// **A voz, a tela e a câmera podem sair?** Num servidor comum, sempre. Num
/// cego, só com a chave de mídia do grupo: sem ela a cifra larga tudo, e uma
/// transmissão de tela começada assim descartava todo quadro calada (campo,
/// 21/12/2026: a tela não saiu, nem no espelho de quem compartilhava).
///
/// # Errors
///
/// [`NaoSai::AindaSemAChave`].
pub fn midia_pode_sair(room: &crate::state::Room) -> Result<(), NaoSai> {
    if room.pode_mandar_em_claro()
        || room
            .chaveiro()
            .is_some_and(|chaveiro| !chaveiro.chaves_de_midia().is_empty())
    {
        Ok(())
    } else {
        Err(NaoSai::AindaSemAChave)
    }
}

/// **O anexo que sobe num servidor cego**: o nome e o tipo neutros
/// ([`cego::NOME_NEUTRO`], [`cego::TIPO_NEUTRO`]), o corpo cifrado com o texto
/// e o nome, o tipo e o tamanho de verdade dentro, e a cifra dos bytes. Num
/// servidor comum, o anexo como veio.
///
/// # Errors
///
/// [`NaoSai`].
pub fn anexo_para_o_fio(
    room: &crate::state::Room,
    mut anexo: crate::enlace::Anexo,
    tamanho: u64,
) -> Result<crate::enlace::Anexo, NaoSai> {
    if room.pode_mandar_em_claro() {
        return Ok(anexo);
    }
    let chave = room
        .chaveiro()
        .and_then(crate::chaveiro_cego::Chaveiro::chave_atual)
        .cloned()
        .ok_or(NaoSai::AindaSemAChave)?;
    let conteudo = cego::Conteudo {
        texto: anexo.corpo.clone(),
        anexo: Some(cego::AnexoCego {
            nome: anexo.nome.clone(),
            tipo: anexo.tipo.clone(),
            tamanho,
        }),
    };
    anexo.corpo = room
        .cifrar_corpo(anexo.linha, &conteudo)
        .map_err(NaoSai::de)?;
    anexo.nome = cego::NOME_NEUTRO.to_owned();
    anexo.tipo = cego::TIPO_NEUTRO.to_owned();
    anexo.cego = Some(CifraDoAnexo::nova(chave));
    Ok(anexo)
}

/// As chaves para decifrar um anexo que desce, num servidor cego. `None`
/// num comum (o anexo desce como está).
#[must_use]
pub fn chaves_para_baixar(room: &crate::state::Room) -> Option<ChavesDoAnexo> {
    if !room.e_cego() {
        return None;
    }
    Some(
        room.chaveiro()
            .map(ChavesDoAnexo::do_chaveiro)
            .unwrap_or_default(),
    )
}

/// **Os servidores que este app sabe cegos**, pela impressão do certificado:
/// uma por linha, num arquivo da casa. Num deles, o `Room` espera o
/// `CegoEstado` antes de deixar qualquer coisa sair (`Room::esperar_cego`).
#[derive(Debug, Clone)]
pub struct ServidoresCegos {
    arquivo: PathBuf,
}

impl ServidoresCegos {
    /// O nome do arquivo, na casa do app.
    pub const ARQUIVO: &'static str = "servidores-cegos.txt";

    /// Na casa `home`.
    #[must_use]
    pub fn na_casa(home: &Path) -> Self {
        Self {
            arquivo: home.join(Self::ARQUIVO),
        }
    }

    fn lidas(&self) -> BTreeSet<String> {
        std::fs::read_to_string(&self.arquivo)
            .unwrap_or_default()
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_ascii_lowercase)
            .collect()
    }

    /// Se a impressão é de um servidor que já disse que é cego.
    #[must_use]
    pub fn e_cego(&self, impressao: &str) -> bool {
        !impressao.is_empty() && self.lidas().contains(&impressao.to_ascii_lowercase())
    }

    /// Lembra a impressão de um servidor que disse que é cego.
    ///
    /// # Errors
    ///
    /// A gravação.
    pub fn lembrar(&self, impressao: &str) -> std::io::Result<()> {
        if impressao.is_empty() {
            return Ok(());
        }
        let mut todas = self.lidas();
        if !todas.insert(impressao.to_ascii_lowercase()) {
            return Ok(());
        }
        let texto: String = todas.into_iter().map(|l| l + "\n").collect();
        std::fs::write(&self.arquivo, texto)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_material_do_hello_confere_com_a_identidade() {
        let identidade = SigningKey::from_bytes(&[4; 32]);
        let material = material_do_hello(&identidade);
        assert_eq!(material.len(), cego::BYTES_DO_MATERIAL);
        let publica = cego::conferir_material(identidade.verifying_key().as_bytes(), &material)
            .expect("confere");
        assert_eq!(publica, chave_de_envelope(&identidade).publica());
    }

    #[tokio::test]
    async fn o_leitor_cifrado_da_os_mesmos_bytes_que_a_cifra_inteira() {
        let chave = ChaveDoGrupo {
            epoca: 3,
            chave: [9; 32],
        };
        for tamanho in [
            0_usize,
            1,
            BLOCO_DO_ANEXO,
            BLOCO_DO_ANEXO + 7,
            3 * BLOCO_DO_ANEXO,
        ] {
            let claro: Vec<u8> = (0..tamanho).map(|i| (i % 251) as u8).collect();
            let cifra = CifraDoAnexo {
                chave: chave.clone(),
                sal: [5; 32],
            };
            let mut leitor = cifra.leitor(tamanho as u64);
            let mut fonte = claro.as_slice();
            let mut saida = Vec::new();
            while let Some(pedaco) = leitor.proximo(&mut fonte).await.unwrap() {
                saida.extend(pedaco);
            }
            assert_eq!(saida, cego::cifrar_anexo(&chave, [5; 32], &claro).unwrap());
            assert_eq!(saida.len() as u64, CifraDoAnexo::tamanho(tamanho as u64));
            let chaves = ChavesDoAnexo(vec![chave.clone()]);
            assert_eq!(chaves.decifrar(&saida).unwrap(), claro);
        }
    }

    #[test]
    fn decifrar_no_lugar_troca_o_cifrado_pelo_claro_e_apaga_o_que_nao_abre() {
        let pasta = tempfile::tempdir().unwrap();
        let chave = ChaveDoGrupo {
            epoca: 1,
            chave: [2; 32],
        };
        let caminho = pasta.path().join("nota.txt");
        std::fs::write(
            &caminho,
            cego::cifrar_anexo(&chave, [1; 32], b"oi").unwrap(),
        )
        .unwrap();
        ChavesDoAnexo(vec![chave.clone()])
            .decifrar_no_lugar(&caminho)
            .unwrap();
        assert_eq!(std::fs::read(&caminho).unwrap(), b"oi");
        let torto = pasta.path().join("torto.txt");
        std::fs::write(&torto, b"SCA1nada").unwrap();
        assert!(ChavesDoAnexo(vec![chave])
            .decifrar_no_lugar(&torto)
            .is_err());
        assert!(!torto.exists());
    }

    /// Um `Room` armado, dono da época 1, com a chave dela.
    fn sala_cega_com_a_chave() -> crate::state::Room {
        use seele_proto::cego::{ChaveDeMembro, Grupo};
        use seele_proto::control::{ClientMessage, ServerMessage};
        use seele_proto::ids::{PersonId, SessionId, Ssrc};
        let identidade = SigningKey::from_bytes(&[4; 32]);
        let mut room = crate::state::Room::new();
        room.adopt(
            &crate::SessionInfo {
                id: SessionId(1),
                person: PersonId(1),
                ssrc: Ssrc(1),
                server: "Cego".into(),
                voice_rooms: Vec::new(),
                channels: Vec::new(),
                permissions: Vec::new(),
            },
            "dono",
        );
        room.armar_cego(chave_de_envelope(&identidade), None, acaso);
        room.apply(&ServerMessage::CegoEstado {
            grupo: Grupo([3; 16]),
            epoca: 0,
        });
        room.apply(&ServerMessage::CegoGire {
            epoca: 1,
            membros: vec![ChaveDeMembro {
                pessoa: PersonId(1),
                identidade: identidade.verifying_key().as_bytes().to_vec(),
                material: material_do_hello(&identidade),
            }],
        });
        let mandar = room.cego_a_mandar();
        let [ClientMessage::CegoNovaEpoca { envelopes, .. }] = &mandar[..] else {
            panic!("{mandar:?}");
        };
        room.apply(&ServerMessage::CegoChaves {
            envelopes: envelopes.clone(),
        });
        assert!(room.chaveiro().unwrap().tem_a_chave());
        room
    }

    fn anexo(corpo: &str) -> crate::enlace::Anexo {
        crate::enlace::Anexo {
            linha: seele_proto::ids::ChannelId(2),
            id: seele_proto::ids::ClientMessageId(9),
            corpo: corpo.into(),
            responde_a: None,
            caminho: PathBuf::from("/tmp/ferias.jpg"),
            nome: "ferias.jpg".into(),
            tipo: "image/jpeg".into(),
            cego: None,
        }
    }

    #[test]
    fn o_anexo_cego_sobe_com_nome_e_tipo_neutros_e_o_de_verdade_vai_cifrado() {
        let room = sala_cega_com_a_chave();
        let subindo = anexo_para_o_fio(&room, anexo("olha"), 1234).unwrap();
        assert_eq!(subindo.nome, cego::NOME_NEUTRO);
        assert_eq!(subindo.tipo, cego::TIPO_NEUTRO);
        assert!(subindo.cego.is_some());
        assert!(cego::e_corpo_cego(&subindo.corpo));
        assert!(!subindo.corpo.contains("ferias") && !subindo.corpo.contains("olha"));
        let aberto = room
            .chaveiro()
            .unwrap()
            .abrir_corpo(subindo.linha, seele_proto::ids::PersonId(1), &subindo.corpo)
            .unwrap();
        assert_eq!(aberto.texto, "olha");
        let real = aberto.anexo.unwrap();
        assert_eq!(
            (real.nome.as_str(), real.tipo.as_str(), real.tamanho),
            ("ferias.jpg", "image/jpeg", 1234)
        );
    }

    #[test]
    fn num_servidor_comum_o_texto_e_o_anexo_saem_como_vieram() {
        let room = crate::state::Room::new();
        assert_eq!(
            corpo_para_o_fio(&room, seele_proto::ids::ChannelId(1), "oi").unwrap(),
            "oi"
        );
        let saindo = anexo_para_o_fio(&room, anexo("x"), 1).unwrap();
        assert_eq!(saindo.nome, "ferias.jpg");
        assert!(saindo.cego.is_none());
        assert!(chaves_para_baixar(&room).is_none());
    }

    #[test]
    fn sabido_cego_sem_a_chave_nada_sai_em_claro() {
        let mut room = crate::state::Room::new();
        room.esperar_cego();
        assert_eq!(midia_pode_sair(&room), Err(NaoSai::AindaSemAChave));
        assert_eq!(
            corpo_para_o_fio(&room, seele_proto::ids::ChannelId(1), "segredo"),
            Err(NaoSai::AindaSemAChave)
        );
        assert_eq!(
            anexo_para_o_fio(&room, anexo("x"), 1).map(|a| a.nome),
            Err(NaoSai::AindaSemAChave)
        );
        assert_eq!(
            NaoSai::AindaSemAChave.recusa(),
            seele_proto::control::MessageRefusal::ServidorCego
        );
    }

    #[test]
    fn com_a_chave_o_texto_sai_cifrado_e_o_longo_nao_sai() {
        let room = sala_cega_com_a_chave();
        let corpo = corpo_para_o_fio(&room, seele_proto::ids::ChannelId(1), "bom dia").unwrap();
        assert!(cego::e_corpo_cego(&corpo) && !corpo.contains("bom dia"));
        let longo = "a".repeat(cego::MAX_TEXTO + 1);
        assert_eq!(
            corpo_para_o_fio(&room, seele_proto::ids::ChannelId(1), &longo),
            Err(NaoSai::Longo)
        );
        assert!(chaves_para_baixar(&room).is_some());
    }

    #[test]
    fn os_servidores_cegos_sao_lembrados_pela_impressao() {
        let pasta = tempfile::tempdir().unwrap();
        let cegos = ServidoresCegos::na_casa(pasta.path());
        assert!(!cegos.e_cego("ABCD"));
        cegos.lembrar("ABCD").unwrap();
        cegos.lembrar("abcd").unwrap();
        assert!(cegos.e_cego("abcd"));
        assert!(!cegos.e_cego(""));
        assert_eq!(
            std::fs::read_to_string(pasta.path().join(ServidoresCegos::ARQUIVO)).unwrap(),
            "abcd\n"
        );
    }
}
