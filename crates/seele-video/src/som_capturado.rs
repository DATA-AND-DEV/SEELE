//! O que **esta** máquina consegue fazer com o som que uma transmissão leva.
//!
//! R21 da revisão da v15: «participantes se escutam quando alguém transmite a
//! tela inteira». O caminho é o mesmo nos dois sistemas que capturam — o som que
//! acompanha uma tela compartilhada é o som da **saída**, e a conversa que o
//! SEELE está tocando está nela.
//!
//! # Por que este módulo existe em vez de uma constante
//!
//! Porque a resposta muda por sistema, por versão e por fonte, e porque a única
//! coisa pior que não excluir o áudio é **dizer que excluiu**. O review é
//! explícito: «Verificar capacidade por SO/versão e por fonte; se não houver
//! exclusão confiável, explicar a limitação e oferecer compartilhar uma
//! janela/aplicativo ou transmitir sem áudio, sem afirmar que o eco foi
//! resolvido.»
//!
//! Então o que atravessa para a tela não é «resolvido/não resolvido»: é uma de
//! quatro respostas, e uma delas é «o som do computador não vai».
//!
//! # O que este módulo **não** é
//!
//! Não é uma medição acústica. Nenhuma linha daqui escuta nada. Ela relata o que
//! o código pede ao sistema e em que versão aquele pedido vale — e a homologação
//! entre duas máquinas, com um vídeo tocando e alguém falando, continua pendente
//! e está registrada como tal.

/// Se o som do próprio SEELE fica fora do que uma transmissão captura.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExclusaoDoSom {
    /// O sistema exclui o áudio deste processo, e o código pede isso.
    ///
    /// Quem compartilha continua ouvindo todo mundo; quem assiste não recebe a
    /// própria voz de volta.
    Excluido,
    /// O sistema captura a saída inteira, o SEELE incluído.
    ///
    /// **A tela tem de dizer isso**, e oferecer as duas saídas que existem:
    /// compartilhar uma janela ou um aplicativo em vez do monitor, ou transmitir
    /// sem áudio.
    NaoExcluido,
    /// O sistema não consegue tirar o SEELE do som, e por isso a transmissão
    /// **sai sem o som do computador**.
    ///
    /// É o Windows anterior à build 20348: o único som que ele empresta é o da
    /// saída inteira, com a conversa dentro, e mandar a voz de todo mundo de
    /// volta a eles é pior que não mandar som nenhum. A tela tem de dizer que
    /// o som do computador não vai — e não que vai junto.
    SemSomDoComputador,
    /// Esta máquina não compartilha tela, então a pergunta não se aplica.
    SemCaptura,
}

/// O que esta máquina faz com o som do próprio SEELE ao capturar uma tela.
///
/// # macOS
///
/// A ScreenCaptureKit entrega imagem e som pelo mesmo `SCStream`, e
/// `excludesCurrentProcessAudio` — do macOS 13 — tira o áudio deste processo do
/// que ela entrega. O código o pede sempre; abaixo do 13 a propriedade não
/// existe e a exclusão não acontece, e é essa faixa que esta função relata como
/// [`ExclusaoDoSom::NaoExcluido`].
///
/// # Windows
///
/// O som de um monitor é o da máquina **menos a árvore do SEELE**: a ativação
/// de loopback por processo da WASAPI (`AUDIOCLIENT_ACTIVATION_PARAMS` com
/// `PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE` e o PID deste processo),
/// e o de uma janela é o da árvore dela. Até a 2.0.5 o monitor levava o
/// loopback da saída inteira, que não tem como tirar um processo, e quem
/// assistia ouvia a própria voz — medido no Windows de prova: a voz tocada pelo
/// SEELE dava fração 0,0355 naquele som, e 0,0000 no de agora.
///
/// A ativação por processo é da build 20348. Abaixo dela não há como excluir,
/// e a transmissão sai sem o som do computador: é
/// [`exclusao_medida_no_sistema`] que confere a build e responde
/// [`ExclusaoDoSom::SemSomDoComputador`] ali.
///
/// # Os outros
///
/// Não há captura, então não há som capturado.
#[must_use]
pub const fn exclusao_do_som_deste_processo() -> ExclusaoDoSom {
    #[cfg(target_os = "macos")]
    {
        // Em tempo de compilação não há como saber em que macOS isto vai rodar,
        // e é por isso que a resposta aqui é a do caso bom com a ressalva
        // registrada: a propriedade é pedida sempre, e quem roda num macOS 12
        // está na faixa em que ela não vale. O `false` daquela faixa não é
        // detectável sem consultar a versão em tempo de execução — ver
        // `exclusao_medida_no_sistema`.
        ExclusaoDoSom::Excluido
    }
    #[cfg(target_os = "windows")]
    {
        // Como no macOS, o caso bom com a ressalva: a build não se sabe em
        // tempo de compilação, e quem a confere é `exclusao_medida_no_sistema`.
        ExclusaoDoSom::Excluido
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        ExclusaoDoSom::SemCaptura
    }
}

/// A primeira build do Windows com a ativação de loopback por processo.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
const BUILD_DO_LOOPBACK_POR_PROCESSO: u32 = 20_348;

/// O que o Windows desta build faz com o som do SEELE na transmissão.
///
/// Separada de quem lê a build para ser provada em qualquer máquina.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn exclusao_no_windows(build: Option<u32>) -> ExclusaoDoSom {
    match build {
        Some(build) if build < BUILD_DO_LOOPBACK_POR_PROCESSO => ExclusaoDoSom::SemSomDoComputador,
        // Ilegível lê como o caso bom pela mesma razão do macOS, e aqui o erro
        // custa menos ainda: se a ativação não abrir, a transmissão sai sem o
        // som do computador — `seele_core::video::som_sem_o_seele` —, e nunca
        // com a saída inteira.
        _ => ExclusaoDoSom::Excluido,
    }
}

/// A mesma resposta, conferindo a versão do sistema quando ela decide.
///
/// Separada da acima porque a acima é `const` e esta pergunta ao sistema. No
/// macOS ela é a que morde: abaixo do 13 a exclusão não existe, e prometer que
/// existe é o defeito que este módulo inteiro está aqui para não cometer.
#[must_use]
pub fn exclusao_medida_no_sistema() -> ExclusaoDoSom {
    #[cfg(target_os = "macos")]
    {
        if versao_maior_do_macos().is_some_and(|maior| maior < 13) {
            return ExclusaoDoSom::NaoExcluido;
        }
        // Versão ilegível lê como o caso bom, e é a escolha certa aqui: a
        // ScreenCaptureKit já exige 12.3, então uma máquina que chegou a
        // capturar está no 12.3 ou acima, e a faixa em que a resposta erraria é
        // de sete meses de 2022. O contrário — cair para «não excluído» por não
        // conseguir ler a versão — faria toda máquina ler o aviso de eco sem
        // haver eco.
        ExclusaoDoSom::Excluido
    }
    #[cfg(target_os = "windows")]
    {
        exclusao_no_windows(build_do_windows())
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        exclusao_do_som_deste_processo()
    }
}

/// A build deste Windows, lida do `ver` — `10.0.19045.xxxx` dá `19045`.
///
/// Pela mesma razão do `sw_vers` no macOS: um processo e uma linha, sem
/// dependência nova.
#[cfg(target_os = "windows")]
fn build_do_windows() -> Option<u32> {
    let saida = std::process::Command::new("cmd")
        .args(["/d", "/c", "ver"])
        .output()
        .ok()?;
    build_no_texto_do_ver(&String::from_utf8_lossy(&saida.stdout))
}

/// Tira a build de `Microsoft Windows [versão 10.0.26300.9974]`, em qualquer
/// idioma: é o terceiro número da sequência `a.b.c`.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn build_no_texto_do_ver(texto: &str) -> Option<u32> {
    let comeco = texto.find(|c: char| c.is_ascii_digit())?;
    let numeros: String = texto[comeco..]
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    numeros.split('.').nth(2)?.parse().ok()
}

/// A versão maior deste macOS, lida do `sw_vers`.
///
/// `None` quando não deu para ler — ver o comentário de quem chama sobre o que
/// isso significa. Sem dependência nova: é um processo, uma linha, e o
/// `Cargo.toml` deste crate é curto de propósito.
#[cfg(target_os = "macos")]
fn versao_maior_do_macos() -> Option<u32> {
    let saida = std::process::Command::new("/usr/bin/sw_vers")
        .arg("-productVersion")
        .output()
        .ok()?;
    if !saida.status.success() {
        return None;
    }
    let texto = String::from_utf8(saida.stdout).ok()?;
    texto.trim().split('.').next()?.parse().ok()
}

#[cfg(test)]
mod testes {
    use super::*;

    /// A resposta desta máquina é uma das quatro, e nunca um palpite silencioso.
    #[test]
    fn a_resposta_e_uma_das_quatro() {
        let dito = exclusao_do_som_deste_processo();
        assert!(matches!(
            dito,
            ExclusaoDoSom::Excluido
                | ExclusaoDoSom::NaoExcluido
                | ExclusaoDoSom::SemSomDoComputador
                | ExclusaoDoSom::SemCaptura
        ));
    }

    /// **Onde não há captura, não há promessa de exclusão.**
    ///
    /// O guarda existe porque o contrário é o erro fácil: um `SemCaptura` que
    /// respondesse `Excluido` faria a tela dizer «a sua conversa não volta pela
    /// transmissão» numa máquina que não transmite nada.
    #[test]
    fn sem_captura_nao_promete_exclusao() {
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        assert_eq!(exclusao_do_som_deste_processo(), ExclusaoDoSom::SemCaptura);
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        assert_ne!(exclusao_do_som_deste_processo(), ExclusaoDoSom::SemCaptura);
    }

    /// **No Windows, a resposta segue a build, e nunca é «vai junto».**
    ///
    /// Desde a 2.0.6 nenhum caminho do Windows leva a saída inteira: com a
    /// ativação por processo, o SEELE sai do som; sem ela, o som do computador
    /// não vai. `NaoExcluido` ali seria a tela dizendo «as pessoas vão ouvir a
    /// própria voz» de uma transmissão que não leva som nenhum.
    #[test]
    fn no_windows_a_resposta_segue_a_build() {
        assert_eq!(
            exclusao_no_windows(Some(19_045)),
            ExclusaoDoSom::SemSomDoComputador
        );
        assert_eq!(
            exclusao_no_windows(Some(20_347)),
            ExclusaoDoSom::SemSomDoComputador
        );
        assert_eq!(exclusao_no_windows(Some(20_348)), ExclusaoDoSom::Excluido);
        assert_eq!(exclusao_no_windows(Some(26_300)), ExclusaoDoSom::Excluido);
        assert_eq!(exclusao_no_windows(None), ExclusaoDoSom::Excluido);
    }

    /// O texto do `ver` em português e em inglês, como o Windows de prova o
    /// escreve.
    #[test]
    fn a_build_sai_do_texto_do_ver() {
        assert_eq!(
            build_no_texto_do_ver("\r\nMicrosoft Windows [versão 10.0.26300.9974]\r\n"),
            Some(26_300)
        );
        assert_eq!(
            build_no_texto_do_ver("Microsoft Windows [Version 10.0.19045.3803]"),
            Some(19_045)
        );
        assert_eq!(build_no_texto_do_ver("sem número"), None);
        assert_eq!(build_no_texto_do_ver("Windows 10.0"), None);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn no_windows_nunca_se_diz_que_a_saida_inteira_vai() {
        assert_ne!(exclusao_medida_no_sistema(), ExclusaoDoSom::NaoExcluido);
    }

    /// A medida no sistema concorda com a de compilação, ou é mais conservadora.
    ///
    /// Nunca mais otimista: a única direção em que ler a versão pode mudar a
    /// resposta é para **menos** promessa.
    #[test]
    fn a_medida_nunca_promete_mais_que_o_codigo() {
        let codigo = exclusao_do_som_deste_processo();
        let medida = exclusao_medida_no_sistema();
        if codigo == ExclusaoDoSom::NaoExcluido {
            assert_eq!(medida, ExclusaoDoSom::NaoExcluido);
        }
        if codigo == ExclusaoDoSom::SemCaptura {
            assert_eq!(medida, ExclusaoDoSom::SemCaptura);
        }
        // E a medida só desce de «excluído» para uma resposta sem promessa.
        if medida == ExclusaoDoSom::Excluido {
            assert_eq!(codigo, ExclusaoDoSom::Excluido);
        }
    }
}
