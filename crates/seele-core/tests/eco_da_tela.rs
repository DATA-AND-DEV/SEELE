//! **A voz recebida não entra no som de uma tela inteira compartilhada.**
//!
//! # O relato
//!
//! «Fui compartilhar a tela com um amigo e ele estava escutando a própria voz.
//! Já pedi antes: quando compartilhar a tela inteira, NÃO pode vir o áudio de
//! entrada do SEELE.» — o dono, no app 2.0.4 do Mac, compartilhando o monitor;
//! o amigo, no navegador.
//!
//! # O que este teste faz
//!
//! Toca um tom de 1000 Hz pela **mesma via por onde a voz recebida toca**
//! (`seele_audio::device::open`, o `to_device` que o mixer da voz enche, no
//! mesmo processo que captura) e um tom de 1700 Hz por **outro programa**
//! (`afplay`). Captura o monitor inteiro com som, pela mesma função que a
//! transmissão usa, e mede cada frequência no que chegou.
//!
//! - o tom da voz **não** pode estar lá: é o eco do relato;
//! - o tom do outro programa **tem** de estar: é o controle. Sem ele, um
//!   silêncio qualquer — permissão, caixa de som, `afplay` que não chega —
//!   passaria por exclusão. «Pior que não excluir é dizer que excluiu.»
//!
//! # Quando ele pula, e quando ele não pode pular
//!
//! Precisa de Gravação de Tela concedida ao processo responsável (o terminal)
//! e de uma saída de som. Sem isso ele pula com `PULADO`, **e foi assim que o
//! eco voltou**: a bateria do `publicar.sh` roda de um terminal sem Gravação de
//! Tela, e todo teste de captura com som saía verde sem ouvir nada. Com
//! `SEELE_EXIGE_TELA=1` — que o `publicar.sh` liga no Mac — pular vira
//! reprovação, com a instrução de como conceder.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "num teste, o pânico é o relatório"
)]

/// A fração da energia de `amostras` que está em `freq` (Goertzel).
///
/// 1,0 quando o sinal inteiro é aquele seno; perto de zero quando ele não está
/// lá. Normalizada pela energia total, então não depende do volume.
fn fracao_em(amostras: &[f32], freq: f64, taxa: f64) -> f64 {
    if amostras.is_empty() {
        return 0.0;
    }
    let n = amostras.len() as f64;
    let w = 2.0 * std::f64::consts::PI * freq / taxa;
    let coef = 2.0 * w.cos();
    let (mut s1, mut s2) = (0.0_f64, 0.0_f64);
    for &x in amostras {
        let s0 = f64::from(x) + coef * s1 - s2;
        s2 = s1;
        s1 = s0;
    }
    let potencia = s1 * s1 + s2 * s2 - coef * s1 * s2;
    let total: f64 = amostras.iter().map(|&x| f64::from(x).powi(2)).sum();
    if total == 0.0 {
        return 0.0;
    }
    potencia / (n * total / 2.0)
}

fn seno(freq: f64, taxa: f64, n: usize, amplitude: f64) -> Vec<f32> {
    (0..n)
        .map(|i| ((2.0 * std::f64::consts::PI * freq * i as f64 / taxa).sin() * amplitude) as f32)
        .collect()
}

/// A régua, antes de medir com ela: um seno puro dá perto de 1, a mistura de
/// dois dá metade para cada um, e a frequência ausente dá perto de zero.
#[test]
fn a_regua_distingue_os_dois_tons() {
    let taxa = 48_000.0;
    let voz = seno(1000.0, taxa, 48_000, 0.2);
    let outro = seno(1700.0, taxa, 48_000, 0.2);
    let mistura: Vec<f32> = voz.iter().zip(&outro).map(|(a, b)| a + b).collect();

    assert!(fracao_em(&voz, 1000.0, taxa) > 0.9);
    assert!(fracao_em(&voz, 1700.0, taxa) < 0.01);
    assert!((fracao_em(&mistura, 1000.0, taxa) - 0.5).abs() < 0.05);
    assert!((fracao_em(&mistura, 1700.0, taxa) - 0.5).abs() < 0.05);
    // A voz a um vigésimo do volume do outro programa ainda aparece acima do
    // limiar do teste: o eco não se esconde atrás de um jogo alto.
    let fraca: Vec<f32> = seno(1000.0, taxa, 48_000, 0.01)
        .iter()
        .zip(&outro)
        .map(|(a, b)| a + b)
        .collect();
    assert!(fracao_em(&fraca, 1000.0, taxa) > LIMIAR_DO_ECO);
    assert_eq!(fracao_em(&[0.0; 480], 1000.0, taxa), 0.0);
}

/// Acima disto, o tom está no som capturado.
///
/// A voz a um vigésimo da amplitude de um outro som dá ~0,0025 de fração — ver
/// [`a_regua_distingue_os_dois_tons`]. O ruído de fundo de uma captura sem o
/// tom fica abaixo de 0,0005 (medido neste Mac).
const LIMIAR_DO_ECO: f64 = 0.001;

/// **A guarda que roda em qualquer máquina**, inclusive na bateria do Windows,
/// que vai pelo ssh e não tem saída de som (lá a medição acústica pula).
///
/// O eco do Windows era uma linha: o som da tela inteira abria o loopback da
/// saída inteira. Se alguém voltar a abri-lo em `video.rs`, ou tirar a
/// exclusão do SEELE, ou tirar o pedido de exclusão do macOS, isto reprova no
/// Mac e no Windows, sem precisar de caixa de som nem de permissão.
#[test]
fn o_som_da_tela_nunca_volta_a_ser_a_saida_inteira() {
    let raiz = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let video = std::fs::read_to_string(raiz.join("src/video.rs")).expect("ler video.rs");
    // Só o código: os comentários contam a história, e podem nomear o antigo.
    let codigo: String = video
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        !codigo.contains("CapturaDaSaida::abrir"),
        "seele-core/src/video.rs voltou a abrir o loopback da saída inteira \
         (`CapturaDaSaida::abrir`). Ele leva a voz que o SEELE toca, e quem assiste \
         a uma tela compartilhada ouve a própria voz de volta — o relato da 2.0.4."
    );
    assert!(
        codigo.contains("SomDoPrograma::abrir_tudo_menos(este)")
            && codigo.contains("let este = std::process::id();"),
        "o som da tela inteira do Windows deixou de tirar a árvore deste processo \
         (`SomDoPrograma::abrir_tudo_menos(std::process::id())`)."
    );

    let macos = std::fs::read_to_string(raiz.join("../seele-video/src/captura/macos.rs"))
        .expect("ler a captura do macOS");
    assert!(
        macos.contains(".with_excludes_current_process_audio(true)"),
        "a captura do macOS deixou de pedir `excludesCurrentProcessAudio`."
    );
}

#[cfg(target_os = "macos")]
mod no_mac {
    use super::{fracao_em, LIMIAR_DO_ECO};
    use seele_audio::device::{self, AudioIo, Wanted};
    use seele_video::captura::macos::{fontes, permissao, CapturaDaTela, Fonte};
    use seele_video::codec::{Cadencia, Resolucao};
    use std::time::{Duration, Instant};

    const TAXA: f64 = 48_000.0;
    const DA_VOZ: f64 = 1000.0;
    const DO_OUTRO: f64 = 1700.0;

    /// Pula, ou reprova se a bateria exige a tela.
    fn pular(motivo: &str) {
        assert!(
            std::env::var_os("SEELE_EXIGE_TELA").is_none(),
            "SEELE_EXIGE_TELA está ligado e este teste não pôde medir: {motivo}\n\
             Sem esta medição, o eco da tela inteira volta sem ninguém ver — foi \
             assim na 2.0.4. Conceda Gravação de Tela ao terminal que roda a \
             bateria (Ajustes do Sistema > Privacidade e Segurança > Gravação de \
             Tela e Áudio do Sistema), abra-o de novo e rode outra vez."
        );
        eprintln!("PULADO: {motivo}");
    }

    fn wav_do_tom(caminho: &std::path::Path, freq: f64, segundos: f64) {
        let n = (TAXA * segundos) as u32;
        let mut b = Vec::with_capacity(44 + n as usize * 2);
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + n * 2).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes()); // PCM
        b.extend_from_slice(&1u16.to_le_bytes()); // mono
        b.extend_from_slice(&48_000u32.to_le_bytes());
        b.extend_from_slice(&96_000u32.to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(n * 2).to_le_bytes());
        for i in 0..n {
            let v = (2.0 * std::f64::consts::PI * freq * f64::from(i) / TAXA).sin() * 0.2;
            b.extend_from_slice(&((v * 32767.0) as i16).to_le_bytes());
        }
        std::fs::write(caminho, b).expect("escrever o tom do outro programa");
    }

    /// Enche a saída da voz com o tom, como o mixer da voz a enche com quem fala.
    struct VozRecebida {
        io: AudioIo,
        fase: f64,
    }

    impl VozRecebida {
        fn encher(&mut self) {
            let passo = DA_VOZ / f64::from(self.io.playback_rate_hz);
            while self.io.to_device.slots() > 0 {
                let v = (self.fase * 2.0 * std::f64::consts::PI).sin() * 0.2;
                self.fase = (self.fase + passo).fract();
                let _ = self.io.to_device.push(v as f32);
            }
            while self.io.captured.pop().is_ok() {}
        }
    }

    /// Ouve a captura por `duracao`, mantendo a voz tocando.
    fn ouvir(captura: &CapturaDaTela, voz: &mut VozRecebida, duracao: Duration) -> Vec<f32> {
        let som = captura.som();
        let mut ouvido = Vec::new();
        let comeco = Instant::now();
        while comeco.elapsed() < duracao {
            voz.encher();
            ouvido.extend(som.tomar(1_000_000));
            std::thread::sleep(Duration::from_millis(5));
        }
        // O primeiro meio segundo é a subida do som (do `afplay`, ou da saída).
        ouvido
            .get(24_000..)
            .map(<[f32]>::to_vec)
            .unwrap_or_default()
    }

    #[test]
    fn a_voz_recebida_nao_volta_pela_tela_inteira() {
        if std::env::var_os("CI").is_some() {
            eprintln!("PULADO: o CI não tem caixa de som.");
            return;
        }
        if !permissao().concedida() {
            pular("o TCC não concedeu Gravação de Tela a este processo.");
            return;
        }
        let lista = match fontes() {
            Ok(l) => l,
            Err(erro) => {
                pular(&format!("não listei as fontes: {erro}"));
                return;
            }
        };
        let Some(monitor) = lista.iter().find(|f| matches!(f, Fonte::Monitor { .. })) else {
            pular("nenhum monitor na lista.");
            return;
        };

        let io = match device::open(Wanted::default(), 200) {
            Ok(io) => io,
            Err(erro) => {
                pular(&format!("não abri a saída de som da voz: {erro}"));
                return;
            }
        };
        let saida = io.playback.as_ref().map(|p| p.name.clone());
        let mut voz = VozRecebida { io, fase: 0.0 };

        // A captura primeiro, o som depois — ver `o_som_do_sistema_chega_junto_
        // com_a_imagem`, em `seele-video`: o `SCStream` demora a subir.
        let captura = CapturaDaTela::iniciar(monitor, Resolucao::P720, Cadencia::Q30)
            .expect("a captura começa");
        std::thread::sleep(Duration::from_millis(800));
        let _ = captura.som().tomar(1_000_000);

        let so_a_voz = ouvir(&captura, &mut voz, Duration::from_secs(3));

        let wav =
            std::env::temp_dir().join(format!("seele-eco-da-tela-{}.wav", std::process::id()));
        wav_do_tom(&wav, DO_OUTRO, 6.0);
        let Ok(mut outro) = std::process::Command::new("afplay").arg(&wav).spawn() else {
            captura.parar().expect("a captura para");
            let _ = std::fs::remove_file(&wav);
            pular("esta máquina não tem `afplay` para o controle.");
            return;
        };
        let com_outro = ouvir(&captura, &mut voz, Duration::from_secs(4));
        let _ = outro.kill();
        let _ = outro.wait();
        let _ = std::fs::remove_file(&wav);
        captura.parar().expect("a captura para");
        drop(voz);

        let voz_sozinha = fracao_em(&so_a_voz, DA_VOZ, TAXA);
        let pico_sozinha = so_a_voz.iter().fold(0.0_f32, |m, x| m.max(x.abs()));
        let voz_com_outro = fracao_em(&com_outro, DA_VOZ, TAXA);
        let do_outro = fracao_em(&com_outro, DO_OUTRO, TAXA);
        eprintln!(
            "saída da voz: {saida:?}\n\
             só a voz:   {} amostras, pico {pico_sozinha:.4}, fração da voz {voz_sozinha:.4}\n\
             voz+outro:  {} amostras, voz {voz_com_outro:.4}, outro {do_outro:.4}",
            so_a_voz.len(),
            com_outro.len(),
        );

        if do_outro <= LIMIAR_DO_ECO {
            pular(&format!(
                "o controle não chegou: o tom do `afplay` não está na captura \
                 (fração {do_outro:.4}). Sem ele, silêncio passaria por exclusão."
            ));
            return;
        }
        let vazou_sozinha = pico_sozinha > 0.001 && voz_sozinha > LIMIAR_DO_ECO;
        assert!(
            !vazou_sozinha && voz_com_outro <= LIMIAR_DO_ECO,
            "a voz recebida voltou pela tela inteira: o tom tocado pela saída da \
             voz está no som capturado (sozinha {voz_sozinha:.4}, com outro \
             programa {voz_com_outro:.4}; limiar {LIMIAR_DO_ECO}). Quem assiste \
             ouve a própria voz de volta — o relato da 2.0.4."
        );
    }
}

/// O mesmo relato, no Windows: o som de um monitor compartilhado.
///
/// Lá a imagem e o som são capturas separadas, e o som da tela inteira vinha do
/// *loopback* da saída inteira (`laco::CapturaDaSaida`) — que leva a voz que o
/// SEELE toca. Este teste mede as duas vias com os mesmos dois tons: a antiga
/// tem de **ouvir** a voz (é o que prova que a medição enxerga o eco), e a do
/// produto, `SomDoPrograma::abrir_tudo_menos` com o PID deste processo, não.
///
/// O outro programa nasce **fora** da árvore deste processo, pelo WMI: um filho
/// direto estaria dentro da árvore excluída, e o controle sumiria junto.
#[cfg(target_os = "windows")]
mod no_windows {
    use super::{fracao_em, LIMIAR_DO_ECO};
    use seele_audio::device::{self, AudioIo, Tocador, Wanted};
    use seele_audio::laco::CapturaDaSaida;
    use seele_audio::laco_por_processo::SomDoPrograma;
    use std::time::{Duration, Instant};

    const TAXA: f64 = 48_000.0;
    const DA_VOZ: f64 = 1000.0;
    const DO_OUTRO: f64 = 1700.0;

    fn pular(motivo: &str) {
        assert!(
            std::env::var_os("SEELE_EXIGE_TELA").is_none(),
            "SEELE_EXIGE_TELA está ligado e este teste não pôde medir: {motivo}"
        );
        eprintln!("PULADO: {motivo}");
    }

    /// O que toca pela saída de som deste processo.
    ///
    /// A via da voz recebida é `device::open`, que abre a saída **e** o
    /// microfone. Numa máquina sem microfone padrão ela não abre — medido no
    /// Windows de prova —, e então a saída é a do [`Tocador`]: o mesmo fluxo de
    /// saída do `cpal`, no mesmo processo, só que sem o microfone. O que ele
    /// toca é o toque da sala, e a frequência medida passa a ser a da nota
    /// baixa dele.
    enum VozRecebida {
        PelaVoz { io: Box<AudioIo>, fase: f64 },
        PeloToque(#[allow(dead_code, reason = "segura a saída aberta")] Tocador),
    }

    impl VozRecebida {
        fn abrir() -> Result<(Self, f64), String> {
            match device::open(Wanted::default(), 200) {
                Ok(io) => Ok((
                    Self::PelaVoz {
                        io: Box::new(io),
                        fase: 0.0,
                    },
                    DA_VOZ,
                )),
                Err(da_voz) => match Tocador::tocar(None, 0.5) {
                    Ok(tocador) => {
                        eprintln!(
                            "a via da voz não abriu ({da_voz}); a saída é a do toque, \
                             no mesmo processo"
                        );
                        Ok((
                            Self::PeloToque(tocador),
                            f64::from(seele_audio::toque::NOTA_BAIXA_HZ),
                        ))
                    }
                    Err(do_toque) => Err(format!("voz: {da_voz}; toque: {do_toque}")),
                },
            }
        }

        fn encher(&mut self) {
            let Self::PelaVoz { io, fase } = self else {
                return;
            };
            let passo = DA_VOZ / f64::from(io.playback_rate_hz);
            while io.to_device.slots() > 0 {
                let v = (*fase * 2.0 * std::f64::consts::PI).sin() * 0.2;
                *fase = (*fase + passo).fract();
                let _ = io.to_device.push(v as f32);
            }
            while io.captured.pop().is_ok() {}
        }
    }

    fn wav_do_tom(caminho: &std::path::Path, freq: f64, segundos: f64) {
        let n = (TAXA * segundos) as u32;
        let mut b = Vec::with_capacity(44 + n as usize * 2);
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + n * 2).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&48_000u32.to_le_bytes());
        b.extend_from_slice(&96_000u32.to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(n * 2).to_le_bytes());
        for i in 0..n {
            let v = (2.0 * std::f64::consts::PI * freq * f64::from(i) / TAXA).sin() * 0.2;
            b.extend_from_slice(&((v * 32767.0) as i16).to_le_bytes());
        }
        std::fs::write(caminho, b).expect("escrever o tom do outro programa");
    }

    /// Toca o `wav` num processo que **não** é desta árvore.
    fn tocar_fora_da_arvore(wav: &std::path::Path) -> bool {
        let linha = format!(
            "powershell -NoProfile -Command (New-Object Media.SoundPlayer '{}').PlaySync()",
            wav.display()
        );
        let pedido = format!(
            "Invoke-CimMethod -ClassName Win32_Process -MethodName Create \
             -Arguments @{{CommandLine=\"{linha}\"}} | Out-Null"
        );
        std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", &pedido])
            .status()
            .is_ok_and(|s| s.success())
    }

    /// Ouve uma via por `duracao`, mantendo a voz tocando.
    fn ouvir(tomar: &dyn Fn() -> Vec<f32>, voz: &mut VozRecebida, duracao: Duration) -> Vec<f32> {
        let mut ouvido = Vec::new();
        let comeco = Instant::now();
        while comeco.elapsed() < duracao {
            voz.encher();
            ouvido.extend(tomar());
            std::thread::sleep(Duration::from_millis(5));
        }
        ouvido
            .get(24_000..)
            .map(<[f32]>::to_vec)
            .unwrap_or_default()
    }

    #[test]
    fn a_voz_recebida_nao_volta_pela_tela_inteira() {
        if std::env::var_os("CI").is_some() {
            eprintln!("PULADO: o CI não tem caixa de som.");
            return;
        }
        let (mut voz, da_voz) = match VozRecebida::abrir() {
            Ok(par) => par,
            Err(erro) => {
                pular(&format!("não abri a saída de som deste processo: {erro}"));
                return;
            }
        };
        let antiga = match CapturaDaSaida::abrir(None) {
            Ok(c) => c,
            Err(erro) => {
                pular(&format!("o loopback da saída não abriu: {erro}"));
                return;
            }
        };
        let produto = match SomDoPrograma::abrir_tudo_menos(std::process::id()) {
            Ok(c) => c,
            Err(erro) => {
                pular(&format!("a captura sem o SEELE não abriu: {erro}"));
                return;
            }
        };

        let wav =
            std::env::temp_dir().join(format!("seele-eco-da-tela-{}.wav", std::process::id()));
        wav_do_tom(&wav, DO_OUTRO, 5.0);
        if !tocar_fora_da_arvore(&wav) {
            pular("não consegui tocar o controle fora da árvore deste processo.");
            return;
        }
        std::thread::sleep(Duration::from_millis(600));
        let _ = antiga.tomar(1_000_000);
        let _ = produto.tomar(1_000_000);
        let ouvido_antiga = std::cell::RefCell::new(Vec::new());
        let ouvido_produto = ouvir(
            &|| {
                ouvido_antiga.borrow_mut().extend(antiga.tomar(1_000_000));
                produto.tomar(1_000_000)
            },
            &mut voz,
            Duration::from_secs(3),
        );
        let ouvido_antiga = ouvido_antiga.into_inner();
        drop(voz);
        std::thread::sleep(Duration::from_secs(2));
        let _ = std::fs::remove_file(&wav);

        let medir = |v: &[f32]| (fracao_em(v, da_voz, TAXA), fracao_em(v, DO_OUTRO, TAXA));
        let (voz_antiga, outro_antiga) = medir(&ouvido_antiga);
        let (voz_produto, outro_produto) = medir(&ouvido_produto);
        eprintln!(
            "loopback inteiro (antigo): {} amostras, voz {voz_antiga:.4}, outro {outro_antiga:.4}\n\
             tudo menos o SEELE:        {} amostras, voz {voz_produto:.4}, outro {outro_produto:.4}",
            ouvido_antiga.len(),
            ouvido_produto.len(),
        );

        if outro_produto <= LIMIAR_DO_ECO || voz_antiga <= LIMIAR_DO_ECO {
            pular(&format!(
                "a medição não enxerga: o controle na via do produto {outro_produto:.4}, \
                 a voz na via antiga {voz_antiga:.4}. Sem os dois, silêncio passaria \
                 por exclusão."
            ));
            return;
        }
        assert!(
            voz_produto <= LIMIAR_DO_ECO,
            "a voz recebida voltou pelo som da tela inteira do Windows: {voz_produto:.4} \
             (limiar {LIMIAR_DO_ECO}). A via antiga dava {voz_antiga:.4}."
        );
    }
}
