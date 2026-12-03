//! A cifra do grupo para a voz, a tela e a câmera que passam pela nuvem
//! (desenho «a voz e a tela pela nuvem», 02/12/2026; plano, parte N3).
//!
//! Com a nuvem ligada, cada quadro sai de quem transmite **cifrado depois de
//! codificado e antes de empacotado**, com a chave do grupo da época atual, e
//! o SFU da Cloudflare repassa sem poder ouvir nem ver. Quem hospeda entrega a
//! chave a cada membro pelo canal de controle (`ServerMessage::ChaveDoGrupo`)
//! e troca de época quando alguém sai ou é expulso, e a cada hora.
//!
//! Puro, sem E/S e sem relógio: compila para o wasm do `seele-web`, que expõe
//! o [`Cifrador`] e o [`Decifrador`] ao worker da `RTCRtpScriptTransform` da
//! página. O acaso da chave nova ([`ChaveDaEpoca::nova`]) só existe fora do
//! wasm: quem sorteia é quem hospeda, e a página nunca hospeda.
//!
//! # O quadro cifrado
//!
//! ```text
//! [ em claro ][ cifrado ][ etiqueta: 16 ][ rodapé: época u8 ‖ contador u64 BE ]
//! ```
//!
//! No espírito do SFrame (RFC 9605), com o cabeçalho **no fim**, para não
//! estragar o começo que o empacotador lê:
//!
//! - **AES-256-GCM**, como o resto do produto. O nonce é o remetente (u32 BE)
//!   seguido do contador (u64 BE): cada remetente tem a própria sequência.
//! - **O rodapé** leva o byte baixo da época (quem recebe guarda só duas, a
//!   atual e a anterior, e duas épocas seguidas nunca têm o mesmo byte) e o
//!   contador inteiro. Nove bytes, a forma da prova (N1).
//! - **O que se confere sem cifrar** (os dados associados): o tipo da carga, o
//!   rodapé e o começo em claro, de modo que um byte mudado em qualquer lugar
//!   recusa o quadro — **menos no SPS**, que o desempacotador do navegador
//!   reescreve na chegada (N12, ADR 0075; ver `claro_conferido`).
//! - **Na voz** nada fica em claro. **No vídeo**, o que [`bytes_em_claro`]
//!   disser (até a prova dizer outra coisa: o começo do quadro até o cabeçalho
//!   da primeira unidade NAL de fatia, inclusive). Depois do claro, a parte
//!   cifrada do vídeo passa pela **prevenção de emulação** do H.264 (um `03`
//!   depois de cada `00 00` seguido de `00`–`03`) e termina num `0x80` (o bit
//!   de parada de uma RBSP), para que o empacotador do `str0m` e o do
//!   navegador nunca achem um código de início de mentira no meio dela, nem um
//!   zero no fim que ele possa jogar fora.
//!
//! # O contrato de quem chama
//!
//! **Um remetente nunca se repete sob a mesma chave.** O [`Cifrador`] conta a
//! partir de zero, e dois cifradores com a mesma chave e o mesmo remetente
//! repetiriam o nonce — o que no GCM entrega a chave de autenticação. Por isso
//! o remetente é **de uma faixa publicada**, e não de uma pessoa: quem hospeda
//! dá um novo a cada faixa de cada `NuvemPublicar` (o
//! [`AtribuidorDeRemetentes`], devolvido em `NuvemPublicada`), e quem recebe
//! o lê em `FaixaAssinada`. Uma faixa republicada (uma reconexão, uma tela
//! reaberta) pede remetente novo e cifrador novo, sem reaproveitar o
//! contador. Numa época nova a chave é outra, e os remetentes recomeçam.
//!
//! A chave do grupo é de todos os membros: ela protege da Cloudflare e de quem
//! saiu, e não diz qual membro escreveu um quadro (quem hospeda diz, pelo
//! `mid`).

use std::collections::BTreeMap;

use aes_gcm::aead::AeadInPlace as _;
use aes_gcm::{Aes256Gcm, KeyInit as _, Nonce, Tag};

/// O tamanho da etiqueta do AES-GCM, no fim do que foi cifrado.
pub const BYTES_DA_ETIQUETA: usize = 16;

/// O tamanho do rodapé: o byte baixo da época e o contador (u64 BE).
pub const BYTES_DO_RODAPE: usize = 9;

/// O tamanho do **rodapé cego** (ADR 0076): o remetente (u32 BE) antes do
/// rodapé de sempre. Quem recebe pelo servidor cego não tem o `FaixaAssinada`
/// da nuvem, então o remetente viaja no quadro, conferido nos dados
/// associados.
pub const BYTES_DO_RODAPE_CEGO: usize = 4 + BYTES_DO_RODAPE;

/// Quantos contadores para trás de cada remetente ainda são aceitos, uma vez
/// cada: o que chega fora de ordem pela rede, sem abrir a porta à repetição.
pub const JANELA_CONTRA_REPETICAO: u64 = 128;

/// O último byte da parte cifrada de um vídeo: o bit de parada de uma RBSP.
/// Ver o doc do módulo.
const PARADA: u8 = 0x80;

/// O byte que a prevenção de emulação do H.264 põe depois de `00 00`.
const EMULACAO: u8 = 0x03;

/// Uma chave do grupo, numa época.
///
/// O `Debug` mostra a época e esconde a chave: ela não vai ao log.
#[derive(Clone, PartialEq, Eq)]
pub struct ChaveDaEpoca {
    /// A época: sobe a cada troca, quando alguém sai ou é expulso, e a cada
    /// hora.
    pub epoca: u32,
    /// Os 32 bytes da chave AES-256.
    pub chave: [u8; 32],
}

impl ChaveDaEpoca {
    /// Uma chave sorteada do sistema para a época `epoca`. Só quem hospeda
    /// sorteia, e por isso só existe fora do wasm.
    ///
    /// # Errors
    ///
    /// [`ErroDeCifra::SemAcaso`] se o sistema não entregar bytes aleatórios.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn nova(epoca: u32) -> Result<Self, ErroDeCifra> {
        let mut chave = [0_u8; 32];
        getrandom::fill(&mut chave).map_err(|_| ErroDeCifra::SemAcaso)?;
        Ok(Self { epoca, chave })
    }

    /// A chave de uma época como chegou do fio (`ServerMessage::ChaveDoGrupo`).
    #[must_use]
    pub const fn de_bytes(epoca: u32, chave: [u8; 32]) -> Self {
        Self { epoca, chave }
    }
}

impl core::fmt::Debug for ChaveDaEpoca {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ChaveDaEpoca")
            .field("epoca", &self.epoca)
            .finish_non_exhaustive()
    }
}

/// Os 32 bytes de uma chave como viajam no fio
/// (`ServerMessage::ChaveDoGrupo`): no postcard, os mesmos 32 bytes de um
/// `[u8; 32]`. Existe para o `Debug` da mensagem esconder a chave.
#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct BytesDaChave(pub [u8; 32]);

impl core::fmt::Debug for BytesDaChave {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("BytesDaChave(..)")
    }
}

impl ChaveDaEpoca {
    /// Como ela vai no fio: a época e os bytes.
    #[must_use]
    pub const fn para_o_fio(&self) -> (u32, BytesDaChave) {
        (self.epoca, BytesDaChave(self.chave))
    }

    /// Como ela chega do fio.
    #[must_use]
    pub const fn do_fio(epoca: u32, chave: BytesDaChave) -> Self {
        Self::de_bytes(epoca, chave.0)
    }
}

/// O que o quadro leva, e portanto o que fica em claro ([`bytes_em_claro`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Carga {
    /// Um pacote Opus: nada em claro.
    Voz,
    /// Um quadro H.264 em Annex B, da tela ou da câmera.
    Video,
}

impl Carga {
    const fn byte(self) -> u8 {
        match self {
            Self::Voz => 1,
            Self::Video => 2,
        }
    }
}

/// Por que um quadro não foi cifrado ou decifrado.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ErroDeCifra {
    /// Menor que a etiqueta e o rodapé: não é um quadro cifrado.
    #[error("o quadro é curto demais para ser cifrado")]
    Curto,
    /// A época do rodapé não é a atual nem a anterior de quem recebe.
    #[error("a época do quadro não é conhecida")]
    EpocaDesconhecida,
    /// O contador já chegou deste remetente nesta época, ou ficou para trás
    /// da janela.
    #[error("o quadro é repetido ou velho demais")]
    Repetido,
    /// A etiqueta não confere: chave errada, remetente errado ou um byte
    /// mudado no caminho.
    #[error("o quadro não confere")]
    Adulterado,
    /// O cifrador contou 2⁶⁴ quadros, ou o quadro passa do que o GCM cifra.
    #[error("o cifrador esgotou")]
    Esgotado,
    /// O sistema não entregou acaso para a chave nova.
    #[error("sem acaso do sistema")]
    SemAcaso,
}

/// Quantos bytes do começo do `quadro` ficam em claro.
///
/// **A única função a trocar** quando a prova (N1) disser o que sobrevive ao
/// empacotador do `str0m`, do navegador e à Cloudflare. Hoje:
///
/// - Na [`Carga::Voz`], nenhum.
/// - Na [`Carga::Video`], tudo até o **cabeçalho da primeira unidade NAL de
///   fatia** (tipos 1 a 5), inclusive, e mais **o começo do cabeçalho da
///   fatia, até o `pic_parameter_set_id`** (`first_mb_in_slice`, `slice_type`
///   e `pic_parameter_set_id`, em Exp-Golomb, 7.3.3): os códigos de início, o
///   SPS, o PPS e o SEI de antes dela ficam como estão, e o empacotador acha a
///   unidade e o tipo dela. Sem fatia (um quadro que não é Annex B), nenhum.
///   Se o último byte desse claro é zero, ele se estende até um que não é.
///
/// **Por que o começo da fatia** (a prova, N1, 02/12/2026,
/// `docs/medidas/2026-12-02-voz-e-tela-pela-nuvem.md`): o desempacotador
/// H.264 do Chromium e do WebKit lê esses três campos **antes** da
/// transformação que decifra; com só o cabeçalho da unidade em claro, metade
/// dos quadros não chegava a quem assiste e quase nada decodificava. Eles não
/// dizem nada da imagem: a primeira fatia começa no macrobloco 0, o tipo é I
/// ou P, e o `pps_id` é quase sempre 0.
///
/// Quem recebe chama a mesma função no quadro cifrado e acha o mesmo número:
/// a leitura só usa bytes que ficam em claro, e depois deles não há código de
/// início. A exceção é um quadro cujo cabeçalho de fatia acaba antes do fim
/// da leitura (H.264 inválido): ele não decifra do outro lado.
#[must_use]
pub fn bytes_em_claro(carga: Carga, quadro: &[u8]) -> usize {
    match carga {
        Carga::Voz => 0,
        Carga::Video => claro_do_video(quadro).0,
    }
}

/// O claro do vídeo, e se o cabeçalho da fatia coube inteiro no quadro (só
/// quando não coube quem recebe pode achar outro número: ver
/// [`bytes_em_claro`]).
fn claro_do_video(quadro: &[u8]) -> (usize, bool) {
    let Some(inicio) = unidades(quadro)
        .map(|(i, _)| i)
        .find(|&i| quadro.get(i).is_some_and(|b| matches!(b & 0x1f, 1..=5)))
    else {
        return (0, true);
    };
    let mut bits = Bits::novo(quadro, inicio + 1);
    // `first_mb_in_slice`, `slice_type`, `pic_parameter_set_id` (7.3.3).
    let lido = (0..3).try_for_each(|_| bits.ue());
    let mut fim = bits.fim();
    // Cortado (H.264 inválido): o outro lado não vai decifrar mesmo, e o
    // claro fica no mínimo, o cabeçalho da unidade.
    if lido == Err(Parou::Acabou) {
        return (inicio + 1, false);
    }
    // O claro nunca termina em zero: a prevenção de emulação da parte cifrada
    // começa contando do zero, e um `00` no fim do claro mais um `00 01` no
    // começo da cifra seriam um código de início.
    while quadro.get(fim.wrapping_sub(1)) == Some(&0) {
        if fim >= quadro.len() {
            return (inicio + 1, false);
        }
        fim += 1;
    }
    (fim, true)
}

/// Por que a leitura do cabeçalho da fatia parou antes do fim.
#[derive(Debug, PartialEq, Eq)]
enum Parou {
    /// O quadro acabou no meio: H.264 inválido.
    Acabou,
    /// Um valor com zeros demais na frente: H.264 inválido, mas quem recebe
    /// lê os mesmos bytes e para no mesmo lugar.
    Invalido,
}

/// Lê os bits de uma unidade NAL, pulando o `03` da prevenção de emulação
/// (o que vem depois de `00 00`), e lembra até que byte leu.
struct Bits<'a> {
    quadro: &'a [u8],
    byte: usize,
    bit: u8,
    zeros: usize,
}

impl<'a> Bits<'a> {
    const fn novo(quadro: &'a [u8], desde: usize) -> Self {
        Self {
            quadro,
            byte: desde,
            bit: 0,
            zeros: 0,
        }
    }

    fn um(&mut self) -> Result<u8, Parou> {
        if self.bit == 0 && self.zeros >= 2 && self.quadro.get(self.byte) == Some(&EMULACAO) {
            self.byte += 1;
            self.zeros = 0;
        }
        let byte = *self.quadro.get(self.byte).ok_or(Parou::Acabou)?;
        let bit = (byte >> (7 - self.bit)) & 1;
        self.bit += 1;
        if self.bit == 8 {
            self.bit = 0;
            self.byte += 1;
            self.zeros = if byte == 0 { self.zeros + 1 } else { 0 };
        }
        Ok(bit)
    }

    /// Um `ue(v)` (9.1): só anda, o valor não importa.
    fn ue(&mut self) -> Result<(), Parou> {
        let mut zeros = 0;
        while self.um()? == 0 {
            zeros += 1;
            if zeros > 31 {
                return Err(Parou::Invalido);
            }
        }
        for _ in 0..zeros {
            self.um()?;
        }
        Ok(())
    }

    /// O primeiro byte depois do último bit lido.
    const fn fim(&self) -> usize {
        if self.bit == 0 {
            self.byte
        } else {
            self.byte + 1
        }
    }
}

/// As unidades NAL de um quadro Annex B: onde cada uma começa (o byte do
/// cabeçalho) e onde termina, sem os zeros do código de início seguinte.
fn unidades(quadro: &[u8]) -> impl Iterator<Item = (usize, usize)> + '_ {
    let inicios: Vec<usize> = (0..quadro.len().saturating_sub(2))
        .filter(|&i| quadro.get(i..i + 3) == Some(&[0, 0, 1][..]))
        .map(|i| i + 3)
        .collect();
    let fins: Vec<usize> = inicios
        .iter()
        .skip(1)
        .map(|&proximo| proximo - 3)
        .chain(core::iter::once(quadro.len()))
        .collect();
    inicios.into_iter().zip(fins).map(move |(inicio, fim)| {
        let mut fim = fim.max(inicio);
        while fim > inicio && quadro.get(fim - 1) == Some(&0) {
            fim -= 1;
        }
        (inicio, fim)
    })
}

/// O tipo de unidade NAL do SPS (7.4.1.2 do H.264).
const TIPO_SPS: u8 = 7;

/// O começo em claro como entra nos dados associados. No vídeo, as unidades
/// sem os códigos de início (cada uma com o tamanho na frente): o
/// desempacotador devolve `00 00 00 01` onde saiu `00 00 01`, e isso não pode
/// recusar o quadro.
///
/// **O SPS fica de fora** (N12, ADR 0075): o desempacotador H.264 do
/// libwebrtc (Chromium 151, WebKit 26.5) **reescreve na chegada** o SPS que
/// não traz VUI com `bitstream_restriction`, antes da transformação que
/// decifra, e o do VideoToolbox não traz VUI nenhum: com o SPS conferido, toda
/// chave dele era recusada na página. O PPS, o SEI e o começo da fatia o
/// navegador entrega como saíram, e seguem conferidos. Quem está no meio pode
/// trocar o SPS sem ser notado (a imagem, não o conteúdo: ver o ADR).
fn claro_conferido(carga: Carga, claro: &[u8]) -> Vec<u8> {
    match carga {
        Carga::Voz => claro.to_vec(),
        Carga::Video => {
            // O que vem antes do primeiro código de início, sem os zeros dele,
            // também é conferido: só os zeros do código podem mudar.
            let primeiro = unidades(claro).next().map_or(claro.len(), |(i, _)| i - 3);
            let mut antes = claro.get(..primeiro).unwrap_or_default();
            while let [resto @ .., 0] = antes {
                antes = resto;
            }
            let mut saida = Vec::with_capacity(claro.len() + 16);
            let pedacos = core::iter::once(antes).chain(
                unidades(claro)
                    .map(|(i, f)| claro.get(i..f).unwrap_or_default())
                    .filter(|unidade| unidade.first().map(|b| b & 0x1f) != Some(TIPO_SPS)),
            );
            for pedaco in pedacos {
                let tamanho = u32::try_from(pedaco.len()).unwrap_or(u32::MAX);
                saida.extend_from_slice(&tamanho.to_be_bytes());
                saida.extend_from_slice(pedaco);
            }
            saida
        }
    }
}

fn dados_associados(carga: Carga, rodape: &[u8], claro: &[u8]) -> Vec<u8> {
    let mut aad = Vec::with_capacity(1 + rodape.len() + claro.len() + 16);
    aad.push(carga.byte());
    aad.extend_from_slice(rodape);
    aad.extend_from_slice(&claro_conferido(carga, claro));
    aad
}

fn nonce(remetente: u32, contador: u64) -> Nonce<aes_gcm::aes::cipher::consts::U12> {
    let mut n = [0_u8; 12];
    n[..4].copy_from_slice(&remetente.to_be_bytes());
    n[4..].copy_from_slice(&contador.to_be_bytes());
    Nonce::from(n)
}

/// Põe um `03` depois de cada `00 00` seguido de `00`–`03`.
fn prevenir_emulacao(dados: &[u8], saida: &mut Vec<u8>) {
    let mut zeros = 0;
    for &b in dados {
        if zeros >= 2 && b <= EMULACAO {
            saida.push(EMULACAO);
            zeros = 0;
        }
        saida.push(b);
        zeros = if b == 0 { zeros + 1 } else { 0 };
    }
}

/// Tira o `03` de depois de cada `00 00`.
fn desfazer_emulacao(dados: &[u8]) -> Vec<u8> {
    let mut saida = Vec::with_capacity(dados.len());
    let mut zeros = 0;
    for &b in dados {
        if zeros >= 2 && b == EMULACAO {
            zeros = 0;
            continue;
        }
        saida.push(b);
        zeros = if b == 0 { zeros + 1 } else { 0 };
    }
    saida
}

/// Cifra os quadros de **um** remetente numa época.
///
/// Uma troca de época é um cifrador novo. Ver o contrato no doc do módulo:
/// um par (chave, remetente) nunca começa duas vezes.
pub struct Cifrador {
    cifra: Aes256Gcm,
    epoca: u32,
    remetente: u32,
    contador: u64,
    /// Com o rodapé cego ([`BYTES_DO_RODAPE_CEGO`]): o remetente no quadro.
    cego: bool,
}

impl core::fmt::Debug for Cifrador {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Cifrador")
            .field("epoca", &self.epoca)
            .field("remetente", &self.remetente)
            .field("contador", &self.contador)
            .finish_non_exhaustive()
    }
}

impl Cifrador {
    /// Um cifrador para `remetente`, com a chave da época.
    #[must_use]
    pub fn novo(chave: &ChaveDaEpoca, remetente: u32) -> Self {
        Self {
            cifra: Aes256Gcm::new(&chave.chave.into()),
            epoca: chave.epoca,
            remetente,
            contador: 0,
            cego: false,
        }
    }

    /// Um cifrador com o **rodapé cego** (ADR 0076): o mesmo quadro, com o
    /// remetente escrito no rodapé, para quem recebe pelo servidor cego
    /// ([`Decifrador::decifrar_cego`]). O contrato do remetente é o mesmo:
    /// quem o dá é o servidor, de um contador gravado no banco.
    #[must_use]
    pub fn novo_cego(chave: &ChaveDaEpoca, remetente: u32) -> Self {
        Self {
            cego: true,
            ..Self::novo(chave, remetente)
        }
    }

    /// O remetente deste cifrador.
    #[must_use]
    pub const fn remetente(&self) -> u32 {
        self.remetente
    }

    /// A época da chave deste cifrador.
    #[must_use]
    pub const fn epoca(&self) -> u32 {
        self.epoca
    }

    /// Cifra um quadro codificado: o que sai vai ao empacotador.
    ///
    /// # Errors
    ///
    /// [`ErroDeCifra::Esgotado`] depois de 2⁶⁴ quadros, ou com um quadro maior
    /// que o GCM cifra (64 GiB). Nenhum dos dois acontece numa transmissão.
    pub fn cifrar(&mut self, carga: Carga, quadro: &[u8]) -> Result<Vec<u8>, ErroDeCifra> {
        let contador = self.contador;
        self.contador = contador.checked_add(1).ok_or(ErroDeCifra::Esgotado)?;

        let claro_len = bytes_em_claro(carga, quadro);
        let (claro, resto) = quadro.split_at(claro_len.min(quadro.len()));
        let mut rodape = Vec::with_capacity(BYTES_DO_RODAPE_CEGO);
        if self.cego {
            rodape.extend_from_slice(&self.remetente.to_be_bytes());
        }
        rodape.push(self.epoca.to_be_bytes()[3]);
        rodape.extend_from_slice(&contador.to_be_bytes());

        let mut corpo =
            Vec::with_capacity(resto.len() + BYTES_DA_ETIQUETA + BYTES_DO_RODAPE_CEGO + 1);
        corpo.extend_from_slice(resto);
        let etiqueta = self
            .cifra
            .encrypt_in_place_detached(
                &nonce(self.remetente, contador),
                &dados_associados(carga, &rodape, claro),
                &mut corpo,
            )
            .map_err(|_| ErroDeCifra::Esgotado)?;
        corpo.extend_from_slice(&etiqueta);
        corpo.extend_from_slice(&rodape);

        let mut saida =
            Vec::with_capacity(quadro.len() + BYTES_DA_ETIQUETA + BYTES_DO_RODAPE_CEGO + 8);
        saida.extend_from_slice(claro);
        match carga {
            Carga::Voz => saida.extend_from_slice(&corpo),
            Carga::Video => {
                corpo.push(PARADA);
                prevenir_emulacao(&corpo, &mut saida);
            }
        }
        Ok(saida)
    }
}

/// Quem hospeda dá os remetentes das faixas publicadas
/// ([`crate::nuvem::RemetenteDaFaixa`]): **um remetente nunca se repete sob a
/// mesma chave**, e só recomeça numa época nova (ver o doc do módulo).
///
/// Puro: quem o guarda é a sala de quem hospeda, um por servidor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AtribuidorDeRemetentes {
    epoca: u32,
    proximo: Option<u32>,
}

impl AtribuidorDeRemetentes {
    /// Um atribuidor para a chave da época `epoca`, a partir do remetente 0.
    #[must_use]
    pub const fn novo(epoca: u32) -> Self {
        Self {
            epoca,
            proximo: Some(0),
        }
    }

    /// A época da chave cujos remetentes este atribuidor dá.
    #[must_use]
    pub const fn epoca(&self) -> u32 {
        self.epoca
    }

    /// Um remetente que nunca saiu sob esta chave. `None` quando os 2³²
    /// acabaram: é hora de trocar de época ([`Self::nova_epoca`]) antes de
    /// publicar mais.
    pub fn atribuir(&mut self) -> Option<u32> {
        let dado = self.proximo?;
        self.proximo = dado.checked_add(1);
        Some(dado)
    }

    /// A chave trocou: os remetentes recomeçam. Uma época que não é mais nova
    /// que a atual não muda nada — recomeçar sob a mesma chave repetiria um
    /// nonce.
    pub fn nova_epoca(&mut self, epoca: u32) {
        if epoca > self.epoca {
            *self = Self::novo(epoca);
        }
    }
}

/// A janela contra repetição de um remetente: o maior contador visto e quais
/// dos [`JANELA_CONTRA_REPETICAO`] de antes dele já chegaram (o bit `i` é o
/// `maior - i`).
#[derive(Clone, Copy, Debug)]
struct Janela {
    maior: u64,
    vistos: u128,
}

impl Janela {
    const fn aceita(janela: Option<&Self>, contador: u64) -> bool {
        let Some(janela) = janela else { return true };
        if contador > janela.maior {
            return true;
        }
        let atras = janela.maior - contador;
        atras < JANELA_CONTRA_REPETICAO && janela.vistos & (1 << atras) == 0
    }

    fn marcar(janela: Option<&mut Self>, contador: u64) -> Option<Self> {
        let Some(janela) = janela else {
            return Some(Self {
                maior: contador,
                vistos: 1,
            });
        };
        if contador > janela.maior {
            let avanco = contador - janela.maior;
            janela.vistos = if avanco >= JANELA_CONTRA_REPETICAO {
                1
            } else {
                (janela.vistos << avanco) | 1
            };
            janela.maior = contador;
        } else {
            janela.vistos |= 1 << (janela.maior - contador);
        }
        None
    }
}

/// Uma época que quem recebe conhece: a cifra e as janelas de cada remetente.
struct Chaveiro {
    epoca: u32,
    cifra: Aes256Gcm,
    janelas: BTreeMap<u32, Janela>,
}

impl Chaveiro {
    fn de(chave: &ChaveDaEpoca) -> Self {
        Self {
            epoca: chave.epoca,
            cifra: Aes256Gcm::new(&chave.chave.into()),
            janelas: BTreeMap::new(),
        }
    }
}

/// Decifra o que chega de todos os remetentes, com a chave da época atual e a
/// da anterior: a troca não corta quem ainda está cifrando com a velha.
#[derive(Default)]
pub struct Decifrador {
    atual: Option<Chaveiro>,
    anterior: Option<Chaveiro>,
}

impl core::fmt::Debug for Decifrador {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Decifrador")
            .field("atual", &self.atual.as_ref().map(|c| c.epoca))
            .field("anterior", &self.anterior.as_ref().map(|c| c.epoca))
            .finish_non_exhaustive()
    }
}

impl Decifrador {
    /// Um decifrador com as duas épocas mais novas de `chaves`, em qualquer
    /// ordem. As mais velhas são descartadas.
    #[must_use]
    pub fn com_chaves(chaves: &[ChaveDaEpoca]) -> Self {
        let mut ordenadas: Vec<&ChaveDaEpoca> = chaves.iter().collect();
        ordenadas.sort_by_key(|c| c.epoca);
        let mut decifrador = Self::default();
        for chave in ordenadas {
            decifrador.trocar_chave(chave);
        }
        decifrador
    }

    /// Chegou a chave de uma época nova: ela vira a atual, e a atual vira a
    /// anterior (a de antes some, com as janelas dela). Uma época que não é
    /// mais nova que a atual não muda nada.
    pub fn trocar_chave(&mut self, nova: &ChaveDaEpoca) {
        if self.atual.as_ref().is_some_and(|a| a.epoca >= nova.epoca) {
            return;
        }
        self.anterior = self.atual.replace(Chaveiro::de(nova));
    }

    /// Decifra um quadro de `remetente`: o que sai vai ao decodificador.
    ///
    /// # Errors
    ///
    /// [`ErroDeCifra::Curto`], [`ErroDeCifra::EpocaDesconhecida`],
    /// [`ErroDeCifra::Repetido`] ou [`ErroDeCifra::Adulterado`]. Um quadro
    /// recusado não muda a janela: um forjado não cala o verdadeiro.
    pub fn decifrar(
        &mut self,
        carga: Carga,
        remetente: u32,
        quadro: &[u8],
    ) -> Result<Vec<u8>, ErroDeCifra> {
        self.decifrar_com(carga, Some(remetente), quadro)
            .map(|(_, saida)| saida)
    }

    /// Decifra um quadro com o **rodapé cego** ([`Cifrador::novo_cego`]): o
    /// remetente vem do próprio quadro, conferido pela etiqueta. Devolve o
    /// remetente e o quadro.
    ///
    /// # Errors
    ///
    /// Os de [`Decifrador::decifrar`].
    pub fn decifrar_cego(
        &mut self,
        carga: Carga,
        quadro: &[u8],
    ) -> Result<(u32, Vec<u8>), ErroDeCifra> {
        self.decifrar_com(carga, None, quadro)
    }

    fn decifrar_com(
        &mut self,
        carga: Carga,
        remetente_de_fora: Option<u32>,
        quadro: &[u8],
    ) -> Result<(u32, Vec<u8>), ErroDeCifra> {
        let claro_len = bytes_em_claro(carga, quadro).min(quadro.len());
        let (claro, resto) = quadro.split_at(claro_len);
        let mut corpo = match carga {
            Carga::Voz => resto.to_vec(),
            Carga::Video => {
                let mut corpo = desfazer_emulacao(resto);
                if corpo.pop() != Some(PARADA) {
                    return Err(ErroDeCifra::Adulterado);
                }
                corpo
            }
        };
        let tamanho_do_rodape = if remetente_de_fora.is_some() {
            BYTES_DO_RODAPE
        } else {
            BYTES_DO_RODAPE_CEGO
        };
        let cifrado_len = corpo
            .len()
            .checked_sub(BYTES_DA_ETIQUETA + tamanho_do_rodape)
            .ok_or(ErroDeCifra::Curto)?;
        let cauda = corpo.split_off(cifrado_len);
        let (etiqueta, rodape) = cauda.split_at(BYTES_DA_ETIQUETA);
        let (remetente, rodape_comum) = match remetente_de_fora {
            Some(remetente) => (remetente, rodape),
            None => {
                let (cabeca, resto) = rodape.split_at(4);
                let remetente =
                    u32::from_be_bytes(cabeca.try_into().map_err(|_| ErroDeCifra::Curto)?);
                (remetente, resto)
            }
        };
        let byte_da_epoca = *rodape_comum.first().ok_or(ErroDeCifra::Curto)?;
        let contador = u64::from_be_bytes(
            rodape_comum
                .get(1..)
                .and_then(|c| c.try_into().ok())
                .ok_or(ErroDeCifra::Curto)?,
        );

        let chaveiro = [self.atual.as_mut(), self.anterior.as_mut()]
            .into_iter()
            .flatten()
            .find(|c| c.epoca.to_be_bytes()[3] == byte_da_epoca)
            .ok_or(ErroDeCifra::EpocaDesconhecida)?;
        if !Janela::aceita(chaveiro.janelas.get(&remetente), contador) {
            return Err(ErroDeCifra::Repetido);
        }
        chaveiro
            .cifra
            .decrypt_in_place_detached(
                &nonce(remetente, contador),
                &dados_associados(carga, rodape, claro),
                &mut corpo,
                Tag::from_slice(etiqueta),
            )
            .map_err(|_| ErroDeCifra::Adulterado)?;
        if let Some(primeira) = Janela::marcar(chaveiro.janelas.get_mut(&remetente), contador) {
            chaveiro.janelas.insert(remetente, primeira);
        }

        let mut saida = Vec::with_capacity(claro.len() + corpo.len());
        saida.extend_from_slice(claro);
        saida.extend_from_slice(&corpo);
        Ok((remetente, saida))
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn chave(epoca: u32, semente: u8) -> ChaveDaEpoca {
        ChaveDaEpoca::de_bytes(epoca, [semente; 32])
    }

    /// Um quadro-chave como o `seele-video` monta (`montar_annex_b`): SPS e
    /// PPS com código de início de 4 bytes, e a fatia IDR.
    fn quadro_chave() -> Vec<u8> {
        let mut q = vec![0, 0, 0, 1, 0x67, 0x42, 0xc0, 0x1f, 0xda, 0x01];
        q.extend_from_slice(&[0, 0, 0, 1, 0x68, 0xce, 0x3c, 0x80]);
        q.extend_from_slice(&[0, 0, 0, 1, 0x65, 0x88, 0x84, 0x00, 0x00, 0x03, 0x01]);
        q.extend((0..200_u16).map(|i| (i % 251) as u8));
        q
    }

    /// Um quadro de fatia comum, com código de início de 3 bytes.
    fn quadro_comum() -> Vec<u8> {
        let mut q = vec![0, 0, 1, 0x41, 0x9a, 0x02];
        q.extend((0..120_u16).map(|i| (i * 7 % 256) as u8));
        q
    }

    fn opus() -> Vec<u8> {
        (0..80_u8).collect()
    }

    /// **O rodapé cego** (ADR 0076): o remetente viaja no quadro, conferido
    /// pela etiqueta; trocá-lo recusa o quadro, e o rodapé comum não abre
    /// como cego.
    #[test]
    fn o_rodape_cego_leva_o_remetente_conferido() {
        let k = chave(4, 3);
        let mut cifrador = Cifrador::novo_cego(&k, 0x0102_0304);
        let mut decifrador = Decifrador::com_chaves(std::slice::from_ref(&k));
        for (carga, quadro) in [
            (Carga::Voz, opus()),
            (Carga::Video, quadro_chave()),
            (Carga::Video, quadro_comum()),
        ] {
            let cifrado = cifrador.cifrar(carga, &quadro).unwrap();
            assert_eq!(
                decifrador.decifrar_cego(carga, &cifrado).unwrap(),
                (0x0102_0304, quadro.clone()),
                "{carga:?}"
            );
        }
        let voz = cifrador.cifrar(Carga::Voz, &opus()).unwrap();
        assert_eq!(
            voz.len(),
            opus().len() + BYTES_DA_ETIQUETA + BYTES_DO_RODAPE_CEGO
        );
        let mut outro = voz.clone();
        let inicio = outro.len() - BYTES_DO_RODAPE_CEGO;
        outro[inicio + 3] ^= 1;
        assert_eq!(
            decifrador.decifrar_cego(Carga::Voz, &outro),
            Err(ErroDeCifra::Adulterado),
            "o remetente trocado passou"
        );
        let comum = Cifrador::novo(&k, 9).cifrar(Carga::Voz, &opus()).unwrap();
        assert!(decifrador.decifrar_cego(Carga::Voz, &comum).is_err());
    }

    #[test]
    fn a_voz_e_o_video_vao_e_voltam() {
        let k = chave(1, 7);
        let mut cifrador = Cifrador::novo(&k, 42);
        let mut decifrador = Decifrador::com_chaves(&[k]);
        for (carga, quadro) in [
            (Carga::Voz, opus()),
            (Carga::Video, quadro_chave()),
            (Carga::Video, quadro_comum()),
            (Carga::Voz, Vec::new()),
        ] {
            let cifrado = cifrador.cifrar(carga, &quadro).unwrap();
            assert_ne!(cifrado, quadro, "{carga:?} saiu em claro");
            assert_eq!(
                decifrador.decifrar(carga, 42, &cifrado).unwrap(),
                quadro,
                "{carga:?} não voltou"
            );
        }
    }

    #[test]
    fn a_voz_sai_inteira_cifrada_e_o_mesmo_quadro_nunca_sai_igual() {
        let k = chave(1, 7);
        let mut cifrador = Cifrador::novo(&k, 42);
        assert_eq!(bytes_em_claro(Carga::Voz, &opus()), 0);
        let a = cifrador.cifrar(Carga::Voz, &opus()).unwrap();
        let b = cifrador.cifrar(Carga::Voz, &opus()).unwrap();
        assert_ne!(a, b, "o contador não andou: o nonce repetiu");
        assert_eq!(
            a.len(),
            opus().len() + BYTES_DA_ETIQUETA + BYTES_DO_RODAPE,
            "a voz não ganha mais que a etiqueta e o rodapé"
        );
        assert!(
            !a.windows(8).any(|j| opus().windows(8).any(|o| o == j)),
            "um pedaço do Opus passou em claro"
        );
    }

    #[test]
    fn no_video_o_que_fica_em_claro_e_igual_ao_original() {
        let k = chave(3, 9);
        let mut cifrador = Cifrador::novo(&k, 1);
        for quadro in [quadro_chave(), quadro_comum()] {
            let claro = bytes_em_claro(Carga::Video, &quadro);
            assert!(claro > 0, "o cabeçalho da unidade NAL foi cifrado");
            let cifrado = cifrador.cifrar(Carga::Video, &quadro).unwrap();
            assert_eq!(cifrado.get(..claro), quadro.get(..claro));
            assert_eq!(
                bytes_em_claro(Carga::Video, &cifrado),
                claro,
                "quem recebe não acha o mesmo começo em claro"
            );
        }
        // SPS e PPS ficam em claro; da fatia, o cabeçalho da unidade e o do
        // começo da fatia até o `pic_parameter_set_id`: na IDR, `0x88` é
        // `first_mb_in_slice` 0 e `slice_type` 7, e o `pps_id` 0 é o primeiro
        // bit de `0x84`; na comum, `0x9a` leva os três (0, 5 e 0).
        assert_eq!(bytes_em_claro(Carga::Video, &quadro_chave()), 25);
        assert_eq!(bytes_em_claro(Carga::Video, &quadro_comum()), 5);
    }

    /// A prova (N1, `docs/medidas/2026-12-02-voz-e-tela-pela-nuvem.md`): o
    /// desempacotador H.264 do navegador (Chromium e WebKit) lê o começo do
    /// cabeçalho da fatia **antes** da transformação que decifra. Com só o
    /// cabeçalho da unidade em claro, metade dos quadros não chegava a quem
    /// assiste e quase nada decodificava.
    #[test]
    fn o_comeco_do_cabecalho_da_fatia_fica_em_claro_ate_o_pps() {
        // `0xc0`: `first_mb_in_slice` 0, `slice_type` 0, e o `pps_id` começa
        // com 6 zeros; `0x40`: o 7º zero, o `1`, e 6 bits; `0x00`: o último
        // bit do `pps_id`. Um claro que terminasse em zero encostaria na cifra
        // e poderia formar um `00 00 01`: ele se estende até um byte que não é
        // zero.
        let mut q = vec![0, 0, 1, 0x41, 0xc0, 0x40, 0x00, 0x00, 0x55];
        q.extend((0..50_u8).map(|i| i | 1));
        assert_eq!(bytes_em_claro(Carga::Video, &q), 9);
        let k = chave(1, 2);
        let cifrado = Cifrador::novo(&k, 3).cifrar(Carga::Video, &q).unwrap();
        assert_eq!(cifrado.get(..9), q.get(..9));
        assert_eq!(bytes_em_claro(Carga::Video, &cifrado), 9);
        assert_eq!(
            Decifrador::com_chaves(&[k])
                .decifrar(Carga::Video, 3, &cifrado)
                .unwrap(),
            q
        );
    }

    #[test]
    fn a_prevencao_de_emulacao_no_cabecalho_da_fatia_e_pulada_na_leitura() {
        // `first_mb_in_slice` com 23 zeros na frente: `00 00 03 01` são 16
        // zeros, o `03` que a prevenção de emulação pôs (não conta), e
        // `0x01` (7 zeros e o `1`). Os 23 bits do valor vêm depois.
        let mut q = vec![0, 0, 1, 0x41, 0x00, 0x00, 0x03, 0x01];
        q.extend_from_slice(&[0xff, 0xff, 0xfe, 0xff]);
        q.extend((0..50_u8).map(|i| i | 1));
        // 23 bits do valor: `ff ff` e 7 de `fe`; o `slice_type` (`011`, 2) é
        // o último bit de `fe` e dois de `ff`; o `pps_id` (`1`, 0), o 3º de
        // `ff`, o 12º byte.
        assert_eq!(bytes_em_claro(Carga::Video, &q), 12);
    }

    #[test]
    fn um_quadro_sem_fatia_sai_inteiro_cifrado() {
        let sem_codigo = vec![0x65, 1, 2, 3];
        assert_eq!(bytes_em_claro(Carga::Video, &sem_codigo), 0);
        assert_eq!(bytes_em_claro(Carga::Video, &[0, 0, 0, 1, 0x67, 1]), 0);
        let k = chave(1, 1);
        let cifrado = Cifrador::novo(&k, 5)
            .cifrar(Carga::Video, &sem_codigo)
            .unwrap();
        assert_eq!(
            Decifrador::com_chaves(&[k])
                .decifrar(Carga::Video, 5, &cifrado)
                .unwrap(),
            sem_codigo
        );
    }

    /// O empacotador H.264 (o do `str0m` e o do navegador) corta o quadro nos
    /// códigos de início. Um `00 00 01` no meio do que foi cifrado viraria uma
    /// unidade NAL de mentira, e o quadro não voltaria igual.
    #[test]
    fn o_video_cifrado_nunca_tem_codigo_de_inicio_depois_do_claro() {
        let k = chave(1, 0);
        let mut cifrador = Cifrador::novo(&k, 0);
        let mut decifrador = Decifrador::com_chaves(&[k]);
        // Muitos zeros cifrados acabam dando `00 00 0x` em algum lugar, e os
        // contadores pequenos do rodapé são quase todos zero.
        for n in 0..300_u32 {
            let mut quadro = vec![0, 0, 0, 1, 0x41, 0x9a];
            quadro.extend(std::iter::repeat_n(0_u8, (n % 40) as usize));
            let cifrado = cifrador.cifrar(Carga::Video, &quadro).unwrap();
            let claro = bytes_em_claro(Carga::Video, &cifrado);
            let resto = cifrado.get(claro..).unwrap();
            assert!(
                !resto
                    .windows(3)
                    .any(|j| j[0] == 0 && j[1] == 0 && j[2] <= 2),
                "um `00 00 0x` no quadro {n}"
            );
            assert_ne!(resto.last(), Some(&0), "o quadro {n} termina em zero");
            assert_eq!(
                decifrador.decifrar(Carga::Video, 0, &cifrado).unwrap(),
                quadro
            );
        }
    }

    /// O desempacotador devolve cada unidade com o código de início de 4
    /// bytes, mesmo a que saiu com o de 3. O começo em claro muda de tamanho,
    /// e a fatia continua decifrando.
    #[test]
    fn o_video_sobrevive_ao_codigo_de_inicio_trocado_pelo_desempacotador() {
        let k = chave(1, 4);
        let quadro = quadro_comum();
        let cifrado = Cifrador::novo(&k, 9).cifrar(Carga::Video, &quadro).unwrap();
        let mut reempacotado = vec![0];
        reempacotado.extend_from_slice(&cifrado);
        let mut esperado = vec![0];
        esperado.extend_from_slice(&quadro);
        assert_eq!(
            Decifrador::com_chaves(&[k])
                .decifrar(Carga::Video, 9, &reempacotado)
                .unwrap(),
            esperado
        );
    }

    #[test]
    fn um_byte_mudado_e_recusado() {
        let k = chave(1, 7);
        // No quadro-chave, o corpo do SPS (os bytes 5 a 9, depois do
        // cabeçalho `0x67`) fica fora do que se confere: ver
        // `o_sps_mudado_no_caminho_decifra_e_o_resto_nao`. O byte 10, o
        // primeiro zero do código de início do PPS, mudado vira o último byte
        // do SPS (o código fica com 3 bytes), e passa pelo mesmo motivo.
        let corpo_do_sps = 5..11;
        for (carga, quadro) in [(Carga::Voz, opus()), (Carga::Video, quadro_chave())] {
            let cifrado = Cifrador::novo(&k, 3).cifrar(carga, &quadro).unwrap();
            for i in 0..cifrado.len() {
                let mut torto = cifrado.clone();
                if let Some(b) = torto.get_mut(i) {
                    *b ^= 0x10;
                }
                let r = Decifrador::com_chaves(std::slice::from_ref(&k)).decifrar(carga, 3, &torto);
                if carga == Carga::Video && corpo_do_sps.contains(&i) {
                    let mut esperado = quadro.clone();
                    *esperado.get_mut(i).unwrap() ^= 0x10;
                    assert_eq!(r, Ok(esperado), "o SPS mudado não decifrou");
                } else {
                    assert!(r.is_err(), "{carga:?}: o byte {i} mudou e passou");
                }
            }
        }
    }

    /// Os quadros de um vetor gravado pelo exemplo `vetor-do-videotoolbox` do
    /// `seele-video`: (chave?, bytes).
    fn vetor(gravado: &[u8]) -> Vec<(bool, Vec<u8>)> {
        let mut quadros = Vec::new();
        let mut resto = gravado;
        while let [chave, a, b, c, d, depois @ ..] = resto {
            let n = u32::from_be_bytes([*a, *b, *c, *d]) as usize;
            quadros.push((*chave == 1, depois.get(..n).unwrap().to_vec()));
            resto = depois.get(n..).unwrap();
        }
        quadros
    }

    /// Quadros reais do VideoToolbox (o codificador do sistema do macOS, que o
    /// app arma): a chave sai `SPS, PPS, SEI(6), IDR`, `profile_idc` 100, e o
    /// SPS **sem VUI**. Uma chave e dois comuns, 960×540.
    const DO_VIDEOTOOLBOX: &[u8] = include_bytes!("../tests/vetores/h264-videotoolbox.bin");

    /// A mesma chave do VideoToolbox **como a transformação de quem assiste a
    /// recebe** no Chromium 151 e no WebKit 26.5 (gravada pela N12, 02/12/2026,
    /// iguais nos dois): o desempacotador do libwebrtc reescreveu o SPS na
    /// chegada, pondo um VUI com `bitstream_restriction` (11 → 16 bytes). O
    /// PPS, o SEI e a fatia chegam como saíram.
    const DO_VIDEOTOOLBOX_NO_NAVEGADOR: &[u8] =
        include_bytes!("../tests/vetores/h264-videotoolbox-chave-no-navegador.bin");

    /// Quadros reais do OpenH264 do produto (CABAC, `profile_idc` 100): o SPS
    /// já traz o VUI, e o navegador o entrega como saiu.
    const DO_OPENH264: &[u8] = include_bytes!("../tests/vetores/h264-openh264.bin");

    /// O que o caminho faz com um quadro cifrado quando o desempacotador troca
    /// o começo em claro `enviado` por `recebido` (o resto chega igual).
    fn pelo_caminho(cifrado: &[u8], enviado: &[u8], recebido: &[u8]) -> Vec<u8> {
        let (n_enviado, n_recebido) = (
            bytes_em_claro(Carga::Video, enviado),
            bytes_em_claro(Carga::Video, recebido),
        );
        assert_eq!(
            enviado.get(n_enviado..),
            recebido.get(n_recebido..),
            "o caminho mexeu depois do claro"
        );
        let mut saida = recebido.get(..n_recebido).unwrap().to_vec();
        saida.extend_from_slice(cifrado.get(n_enviado..).unwrap());
        saida
    }

    /// **O achado A da medida na Cloudflare real** (N12): toda chave do
    /// VideoToolbox falhava ao decifrar na página, no Chromium e no WebKit,
    /// porque o desempacotador reescreve o SPS sem VUI antes da transformação,
    /// e o SPS entrava no que se confere.
    #[test]
    fn a_chave_do_videotoolbox_decifra_com_o_sps_que_o_navegador_reescreve() {
        let quadros = vetor(DO_VIDEOTOOLBOX);
        let (chave_vt, enviada) = quadros.first().unwrap();
        assert!(*chave_vt);
        let k = chave(4, 1);
        let cifrado = Cifrador::novo(&k, 8).cifrar(Carga::Video, enviada).unwrap();
        let chegou = pelo_caminho(&cifrado, enviada, DO_VIDEOTOOLBOX_NO_NAVEGADOR);
        assert_eq!(
            Decifrador::com_chaves(&[k]).decifrar(Carga::Video, 8, &chegou),
            Ok(DO_VIDEOTOOLBOX_NO_NAVEGADOR.to_vec())
        );
    }

    /// Os dois vetores reais, inteiros, vão e voltam: o lado do `str0m` (que
    /// entrega o quadro como saiu) e o da página (o mesmo código, no wasm).
    #[test]
    fn os_vetores_reais_do_videotoolbox_e_do_openh264_vao_e_voltam() {
        let k = chave(2, 5);
        for (nome, gravado) in [("VideoToolbox", DO_VIDEOTOOLBOX), ("OpenH264", DO_OPENH264)] {
            let mut cifrador = Cifrador::novo(&k, 1);
            let mut decifrador = Decifrador::com_chaves(std::slice::from_ref(&k));
            let quadros = vetor(gravado);
            assert_eq!(quadros.len(), 3, "{nome}");
            for (i, (_, quadro)) in quadros.iter().enumerate() {
                let cifrado = cifrador.cifrar(Carga::Video, quadro).unwrap();
                assert_eq!(
                    decifrador.decifrar(Carga::Video, 1, &cifrado).as_ref(),
                    Ok(quadro),
                    "{nome}: o quadro {i}"
                );
            }
        }
    }

    /// **O SPS fica fora do que se confere** (ADR 0075): quem está no meio
    /// pode trocá-lo sem ser notado. O PPS, o SEI e o começo da fatia
    /// continuam conferidos.
    #[test]
    fn o_sps_mudado_no_caminho_decifra_e_o_resto_nao() {
        let (_, enviada) = vetor(DO_VIDEOTOOLBOX).swap_remove(0);
        let k = chave(1, 3);
        let cifrado = Cifrador::novo(&k, 2)
            .cifrar(Carga::Video, &enviada)
            .unwrap();
        let claro = bytes_em_claro(Carga::Video, &enviada);
        let unidades: Vec<(u8, usize, usize)> = unidades(enviada.get(..claro).unwrap())
            .map(|(i, f)| (enviada.get(i).unwrap() & 0x1f, i, f))
            .collect();
        assert_eq!(
            unidades.iter().map(|u| u.0).collect::<Vec<_>>(),
            [7, 8, 6, 5],
            "a chave do VideoToolbox"
        );
        for (tipo, inicio, fim) in unidades {
            // O último byte de cada unidade em claro (na fatia, o último do
            // começo do cabeçalho dela).
            let mut torto = cifrado.clone();
            *torto.get_mut(fim - 1).unwrap() ^= 0x10;
            let r =
                Decifrador::com_chaves(std::slice::from_ref(&k)).decifrar(Carga::Video, 2, &torto);
            if tipo == 7 {
                let mut esperado = enviada.clone();
                *esperado.get_mut(fim - 1).unwrap() ^= 0x10;
                assert_eq!(r, Ok(esperado), "o SPS mudado não decifrou");
            } else {
                assert_eq!(
                    r,
                    Err(ErroDeCifra::Adulterado),
                    "a unidade de tipo {tipo} (byte {inicio}..{fim}) mudou e passou"
                );
            }
        }
    }

    #[test]
    fn o_remetente_e_a_carga_fazem_parte_do_que_se_confere() {
        let k = chave(1, 7);
        let cifrado = Cifrador::novo(&k, 3).cifrar(Carga::Voz, &opus()).unwrap();
        assert_eq!(
            Decifrador::com_chaves(std::slice::from_ref(&k)).decifrar(Carga::Voz, 4, &cifrado),
            Err(ErroDeCifra::Adulterado),
            "o quadro de 3 passou como se fosse de 4"
        );
        assert!(Decifrador::com_chaves(&[k])
            .decifrar(Carga::Video, 3, &cifrado)
            .is_err());
    }

    #[test]
    fn o_repetido_e_recusado_e_o_atrasado_dentro_da_janela_passa() {
        let k = chave(1, 7);
        let mut cifrador = Cifrador::novo(&k, 8);
        let mut decifrador = Decifrador::com_chaves(&[k]);
        let quadros: Vec<Vec<u8>> = (0..200)
            .map(|_| cifrador.cifrar(Carga::Voz, &opus()).unwrap())
            .collect();
        let primeiro = quadros.first().unwrap();
        assert!(decifrador.decifrar(Carga::Voz, 8, primeiro).is_ok());
        assert_eq!(
            decifrador.decifrar(Carga::Voz, 8, primeiro),
            Err(ErroDeCifra::Repetido)
        );
        // Fora de ordem dentro da janela: passa uma vez.
        let q100 = quadros.get(100).unwrap();
        let q50 = quadros.get(50).unwrap();
        assert!(decifrador.decifrar(Carga::Voz, 8, q100).is_ok());
        assert!(decifrador.decifrar(Carga::Voz, 8, q50).is_ok());
        assert_eq!(
            decifrador.decifrar(Carga::Voz, 8, q50),
            Err(ErroDeCifra::Repetido)
        );
        // 199 chega; o 50 e o 60 ficam a 149 e 139 contadores: fora da janela
        // de 128, recusados mesmo sem nunca terem chegado.
        assert!(decifrador
            .decifrar(Carga::Voz, 8, quadros.get(199).unwrap())
            .is_ok());
        assert_eq!(
            decifrador.decifrar(Carga::Voz, 8, quadros.get(60).unwrap()),
            Err(ErroDeCifra::Repetido)
        );
        // O 72 está a 127: ainda dentro.
        assert!(decifrador
            .decifrar(Carga::Voz, 8, quadros.get(72).unwrap())
            .is_ok());
        // A janela é de cada remetente.
        let mut outro = Cifrador::novo(&chave(1, 7), 9);
        assert!(decifrador
            .decifrar(Carga::Voz, 9, &outro.cifrar(Carga::Voz, &opus()).unwrap())
            .is_ok());
    }

    #[test]
    fn um_quadro_adulterado_nao_gasta_o_contador() {
        let k = chave(1, 7);
        let cifrado = Cifrador::novo(&k, 8).cifrar(Carga::Voz, &opus()).unwrap();
        let mut torto = cifrado.clone();
        if let Some(b) = torto.first_mut() {
            *b ^= 1;
        }
        let mut decifrador = Decifrador::com_chaves(&[k]);
        assert_eq!(
            decifrador.decifrar(Carga::Voz, 8, &torto),
            Err(ErroDeCifra::Adulterado)
        );
        assert!(
            decifrador.decifrar(Carga::Voz, 8, &cifrado).is_ok(),
            "um quadro forjado com o mesmo contador calou o verdadeiro"
        );
    }

    #[test]
    fn a_epoca_velha_vale_so_enquanto_e_a_anterior() {
        let (k1, k2, k3) = (chave(1, 1), chave(2, 2), chave(3, 3));
        let de_1 = Cifrador::novo(&k1, 5).cifrar(Carga::Voz, &opus()).unwrap();
        let de_2 = Cifrador::novo(&k2, 5).cifrar(Carga::Voz, &opus()).unwrap();
        let de_3 = Cifrador::novo(&k3, 5).cifrar(Carga::Voz, &opus()).unwrap();

        let mut d = Decifrador::com_chaves(std::slice::from_ref(&k1));
        assert_eq!(
            d.decifrar(Carga::Voz, 5, &de_2),
            Err(ErroDeCifra::EpocaDesconhecida),
            "quem não recebeu a época 2 decifrou a 2"
        );
        d.trocar_chave(&k2);
        assert!(d.decifrar(Carga::Voz, 5, &de_1).is_ok());
        assert!(d.decifrar(Carga::Voz, 5, &de_2).is_ok());
        d.trocar_chave(&k3);
        assert!(d.decifrar(Carga::Voz, 5, &de_3).is_ok());
        assert_eq!(
            d.decifrar(Carga::Voz, 5, &de_1),
            Err(ErroDeCifra::EpocaDesconhecida),
            "a época 1 continuou valendo depois de duas trocas"
        );

        // `com_chaves` guarda as duas mais novas, em qualquer ordem.
        let mut d = Decifrador::com_chaves(&[k3.clone(), k1.clone(), k2.clone()]);
        assert!(d.decifrar(Carga::Voz, 5, &de_3).is_ok());
        assert!(d.decifrar(Carga::Voz, 5, &de_2).is_ok());
        assert_eq!(
            d.decifrar(Carga::Voz, 5, &de_1),
            Err(ErroDeCifra::EpocaDesconhecida)
        );

        // Uma época mais velha que a atual chegando depois não derruba nada.
        d.trocar_chave(&k1);
        let r = d.decifrar(
            Carga::Voz,
            6,
            &Cifrador::novo(&k3, 6).cifrar(Carga::Voz, &opus()).unwrap(),
        );
        assert!(r.is_ok(), "{r:?}");
    }

    /// Quem saiu ficou com a chave da época em que estava. A seguinte, que
    /// não recebeu, não abre nada — nem quando o byte da época no rodapé
    /// coincide (a época 257 tem o mesmo byte da 1).
    #[test]
    fn quem_saiu_nao_decifra_a_epoca_seguinte() {
        let velha = chave(1, 1);
        let nova = chave(257, 2);
        let cifrado = Cifrador::novo(&nova, 5)
            .cifrar(Carga::Voz, &opus())
            .unwrap();
        assert!(Decifrador::com_chaves(&[velha])
            .decifrar(Carga::Voz, 5, &cifrado)
            .is_err());
        let cifrado = Cifrador::novo(&chave(2, 2), 5)
            .cifrar(Carga::Voz, &opus())
            .unwrap();
        assert_eq!(
            Decifrador::com_chaves(&[chave(1, 1)]).decifrar(Carga::Voz, 5, &cifrado),
            Err(ErroDeCifra::EpocaDesconhecida)
        );
    }

    #[test]
    fn quadros_curtos_e_sem_chave_sao_recusados_sem_panico() {
        let k = chave(1, 1);
        let mut d = Decifrador::com_chaves(std::slice::from_ref(&k));
        for n in 0..(BYTES_DA_ETIQUETA + BYTES_DO_RODAPE) {
            assert!(d.decifrar(Carga::Voz, 1, &vec![0; n]).is_err());
            assert!(d.decifrar(Carga::Video, 1, &vec![0; n]).is_err());
        }
        assert!(Decifrador::com_chaves(&[])
            .decifrar(
                Carga::Voz,
                1,
                &Cifrador::novo(&k, 1).cifrar(Carga::Voz, &opus()).unwrap()
            )
            .is_err());
    }

    #[test]
    fn a_chave_nao_aparece_no_debug() {
        let k = chave(4, 0xab);
        let texto = format!(
            "{k:?} {:?} {:?}",
            Cifrador::novo(&k, 1),
            Decifrador::com_chaves(std::slice::from_ref(&k))
        );
        assert!(texto.contains('4'));
        assert!(!texto.contains("171"), "a chave apareceu: {texto}");
    }

    #[test]
    fn o_atribuidor_nunca_repete_um_remetente_sob_a_mesma_chave() {
        let mut a = AtribuidorDeRemetentes::novo(4);
        let dados: Vec<u32> = (0..1000).map(|_| a.atribuir().unwrap()).collect();
        let unicos: std::collections::BTreeSet<u32> = dados.iter().copied().collect();
        assert_eq!(unicos.len(), dados.len(), "um remetente repetiu");
        // Uma época velha, ou a mesma, não faz recomeçar.
        a.nova_epoca(4);
        a.nova_epoca(3);
        assert!(!dados.contains(&a.atribuir().unwrap()));
        // Uma nova faz, e é a única vez que um remetente volta.
        a.nova_epoca(5);
        assert_eq!(a.epoca(), 5);
        assert_eq!(a.atribuir(), Some(0));
    }

    #[test]
    fn o_atribuidor_esgotado_pede_epoca_nova_em_vez_de_dar_a_volta() {
        let mut a = AtribuidorDeRemetentes {
            epoca: 1,
            proximo: Some(u32::MAX),
        };
        assert_eq!(a.atribuir(), Some(u32::MAX));
        assert_eq!(a.atribuir(), None, "deu a volta e repetiu o 0");
        assert_eq!(a.atribuir(), None);
        a.nova_epoca(2);
        assert_eq!(a.atribuir(), Some(0));
    }

    /// Duas faixas da mesma pessoa (a voz e a tela) com remetentes do
    /// atribuidor nunca dão o mesmo quadro cifrado para o mesmo contador.
    #[test]
    fn duas_faixas_com_remetentes_atribuidos_nao_repetem_o_nonce() {
        let k = chave(1, 7);
        let mut a = AtribuidorDeRemetentes::novo(k.epoca);
        let mut voz = Cifrador::novo(&k, a.atribuir().unwrap());
        let mut tela = Cifrador::novo(&k, a.atribuir().unwrap());
        let quadro = opus();
        assert_ne!(
            voz.cifrar(Carga::Voz, &quadro).unwrap(),
            tela.cifrar(Carga::Voz, &quadro).unwrap()
        );
    }

    proptest::proptest! {
        /// Qualquer quadro, com zeros e códigos de início onde caírem, vai e
        /// volta, e depois do claro o vídeo nunca tem código de início.
        #[test]
        fn qualquer_quadro_vai_e_volta(
            quadro in proptest::collection::vec(
                proptest::prop_oneof![proptest::num::u8::ANY, proptest::strategy::Just(0_u8), proptest::strategy::Just(1_u8)],
                0..400,
            ),
            remetente in proptest::num::u32::ANY,
            epoca in proptest::num::u32::ANY,
        ) {
            let k = chave(epoca, 0x5a);
            let mut cifrador = Cifrador::novo(&k, remetente);
            let mut decifrador = Decifrador::com_chaves(&[k]);
            for carga in [Carga::Voz, Carga::Video] {
                // Um cabeçalho de fatia cortado pelo fim do quadro (H.264
                // inválido) é o único caso em que quem recebe não acha o mesmo
                // claro: ele lê cifra onde quem mandou não tinha nada. O
                // quadro não decifra, e isso basta.
                if carga == Carga::Video && !claro_do_video(&quadro).1 {
                    continue;
                }
                let cifrado = cifrador.cifrar(carga, &quadro).unwrap();
                if carga == Carga::Video {
                    let claro = bytes_em_claro(carga, &quadro);
                    proptest::prop_assert_eq!(bytes_em_claro(carga, &cifrado), claro);
                    let resto = cifrado.get(claro..).unwrap();
                    proptest::prop_assert!(!resto.windows(3).any(|j| j[0] == 0 && j[1] == 0 && j[2] <= 2));
                }
                proptest::prop_assert_eq!(decifrador.decifrar(carga, remetente, &cifrado).unwrap(), quadro.clone());
            }
        }

        /// Lixo nunca entra em pânico e nunca decifra.
        #[test]
        fn lixo_e_recusado_sem_panico(lixo in proptest::collection::vec(proptest::num::u8::ANY, 0..200)) {
            let mut d = Decifrador::com_chaves(&[chave(0, 1)]);
            proptest::prop_assert!(d.decifrar(Carga::Voz, 0, &lixo).is_err());
            proptest::prop_assert!(d.decifrar(Carga::Video, 0, &lixo).is_err());
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_chave_nova_e_sorteada() {
        let a = ChaveDaEpoca::nova(9).unwrap();
        let b = ChaveDaEpoca::nova(9).unwrap();
        assert_eq!(a.epoca, 9);
        assert_ne!(a.chave, b.chave);
        assert_ne!(a.chave, [0; 32]);
    }
}
