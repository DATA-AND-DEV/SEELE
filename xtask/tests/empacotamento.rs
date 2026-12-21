//! Os scripts de empacotamento não podem ler texto sem dizer o encoding.
//!
//! Isto existe porque não valia. `empacotar/windows.ps1` lia o
//! `tauri.conf.json` com `Get-Content -Raw` e sem `-Encoding`, e o Windows
//! PowerShell 5.1 decodifica assim na página ANSI do sistema — cp1252 numa
//! máquina brasileira. O arquivo é UTF-8 **sem BOM**, e sem BOM não há o que
//! detectar: ele supõe ANSI.
//!
//! O caso que produziu este teste: o título da janela era
//! `SEELE · Entry Plug`, e o `·` é `C2 B7` em UTF-8. Lido como cp1252 vira `Â`
//! seguido de `·`; a escrita, que sempre esteve correta, grava esse par como
//! UTF-8 de verdade, e o arquivo passa a conter `SEELE Â· Entry Plug` — como o
//! script restaura ao sair a mesma string que leu, a corrupção fica **gravada
//! no repositório de quem empacotou**.
//!
//! **O título é só `SEELE` desde o ADR 0035** e não tem mais nenhum byte fora
//! do ASCII, então o caminho exato acima não se reproduz. O defeito não é do
//! `·`: é do `pwsh` supondo ANSI num arquivo sem BOM, e o próximo caractere
//! acentuado que entrar no `tauri.conf.json` o traz de volta. O teste fica, e
//! esta nota existe para que ninguém o apague achando que era sobre o título.
//!
//! Nada disso aparece na máquina de quem escreveu o script: em macOS e Linux o
//! `pwsh` lê UTF-8 por padrão, e o defeito só existe onde o pacote é produzido.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "num teste, o pânico é o relatório"
)]

use std::path::PathBuf;

fn raiz() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask/ sempre tem pai")
        .to_owned()
}

/// O script sem comentário nem linha em branco.
///
/// Necessário, e não zelo: o comentário que explica este defeito **cita** o
/// `Get-Content -Raw` sem `-Encoding` para dizer o que estava errado. Uma busca
/// no arquivo inteiro seria satisfeita pela própria explicação, que é a forma de
/// guarda que não pode falhar — e já aconteceu três vezes neste repositório num
/// dia só.
fn sem_comentario(texto: &str) -> String {
    texto
        .lines()
        .map(|linha| match linha.find('#') {
            Some(em) => &linha[..em],
            None => linha,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn nenhum_script_le_texto_sem_dizer_o_encoding() {
    // Os dois arquivos que mandam PowerShell para um Windows: o que roda lá, e o
    // orquestrador daqui, que embute trechos de PowerShell para mandar por SSH.
    // O defeito é do PowerShell 5.1, e não do arquivo — ele viaja com o texto.
    for nome in ["empacotar/windows.ps1", "empacotar/publicar.sh"] {
        let corpo =
            std::fs::read_to_string(raiz().join(nome)).expect("o script tem que ser legível");

        for (numero, linha) in sem_comentario(&corpo).lines().enumerate() {
            if !linha.contains("Get-Content") {
                continue;
            }
            assert!(
                linha.contains("-Encoding") || linha.contains("-Encoding UTF8"),
                "{}:{} lê com Get-Content e não diz o encoding.\n\
                 No PowerShell 5.1 isso decodifica na página ANSI do sistema, e um \
                 arquivo UTF-8 sem BOM volta corrompido:\n  {}",
                nome,
                numero + 1,
                linha.trim()
            );
        }
    }
}

#[test]
fn o_titulo_da_janela_atravessou_inteiro() {
    // A outra ponta do mesmo defeito, e a que pega o estrago já gravado.
    //
    // Se alguém empacotar num Windows com o script quebrado e commitar o que
    // sobrou, é aqui que aparece — o `Â` perdido é a assinatura exata de UTF-8
    // que passou por uma leitura em Latin-1.
    let config = raiz().join("apps/seele-app/tauri.conf.json");
    let corpo = std::fs::read_to_string(&config).expect("o tauri.conf.json tem que ser legível");

    assert!(
        corpo.contains("SEELE"),
        "o título da janela não está inteiro no tauri.conf.json"
    );
    assert!(
        !corpo.contains('\u{00C2}'),
        "há um `Â` no tauri.conf.json, que é o rastro de UTF-8 lido como Latin-1 \
         em algum passo do empacotamento"
    );
}

#[test]
fn o_script_do_windows_mantem_o_bom_que_ele_proprio_precisa() {
    // O par do teste acima, e a razão de ele não poder ser «tudo sem BOM».
    //
    // As duas exigências são opostas e verdadeiras ao mesmo tempo: o `.ps1`
    // **precisa** de BOM, senão o 5.1 lê os acentos do próprio script como ANSI
    // e imprime «compilaÃ§Ã£o» na tela; o `.json` **não pode** ter, senão o
    // parser do Tauri tropeça no primeiro byte e diz «expected value at line 1
    // column 1», que não parece ter nada a ver com BOM nenhum.
    //
    // Os dois já quebraram de verdade, um de cada vez.
    let ps1 = std::fs::read(raiz().join("empacotar/windows.ps1")).expect("legível");
    assert_eq!(
        ps1.get(..3),
        Some(&[0xEF, 0xBB, 0xBF][..]),
        "empacotar/windows.ps1 perdeu o BOM, e sem ele o PowerShell 5.1 lê os \
         acentos do script como ANSI"
    );

    let json = std::fs::read(raiz().join("apps/seele-app/tauri.conf.json")).expect("legível");
    assert_ne!(
        json.get(..3),
        Some(&[0xEF, 0xBB, 0xBF][..]),
        "o tauri.conf.json ganhou um BOM, e o Tauri recusa o arquivo assim"
    );
}

#[test]
fn a_soma_da_entrega_do_windows_so_lista_arquivos() {
    // A 0.15.2 parou duas vezes no fim do `windows.ps1`, com os três pacotes
    // prontos: havia duas **pastas** em `entrega\`, restos de um teste manual, e
    // o `Get-FileHash` de uma pasta devolve nulo — o `.Hash.ToLower()` quebrava
    // com «não é possível chamar um método em uma expressão de valor nulo», e o
    // `publicar.sh` dava o Windows como falho.
    //
    // Todo `Get-FileHash` do script vem de um laço sobre um `Get-ChildItem`; o
    // `Get-ChildItem` que alimenta esse laço tem que pedir `-File`. Lido sem
    // comentário, porque o comentário do conserto cita a linha errada.
    let corpo = std::fs::read_to_string(raiz().join("empacotar/windows.ps1")).expect("legível");
    let linhas: Vec<String> = sem_comentario(&corpo).lines().map(str::to_owned).collect();

    let mut somas = 0;
    for (numero, linha) in linhas.iter().enumerate() {
        if !linha.contains("Get-FileHash") {
            continue;
        }
        somas += 1;
        let origem = linhas
            .get(..=numero)
            .unwrap_or(&[])
            .iter()
            .enumerate()
            .rev()
            .take(6)
            .find(|(_, anterior)| anterior.contains("Get-ChildItem"));
        if let Some((de, anterior)) = origem {
            assert!(
                anterior.contains("-File"),
                "empacotar/windows.ps1:{} soma o que o Get-ChildItem da linha {} \
                 lista, e ele não pede -File: uma pasta em entrega\\ faz o \
                 Get-FileHash devolver nulo e a listagem quebrar.\n  {}",
                numero + 1,
                de + 1,
                anterior.trim()
            );
        }
    }
    assert!(
        somas > 0,
        "não achei nenhum Get-FileHash em empacotar/windows.ps1; se a listagem \
         mudou de forma, este teste tem que mudar junto"
    );
}

#[test]
fn a_chave_publica_do_atualizador_decodifica_no_que_ela_diz_ser() {
    // Vazia é estado legítimo — é o que diz «este build não atualiza ninguém», e
    // o app tem frase própria para isso. O que não pode é ser **quase** uma
    // chave.
    //
    // Isto existe porque aconteceu. A chave foi colada com um `%` no fim: o
    // marcador que o zsh imprime quando a saída não termina em nova linha, e que
    // vem junto numa cópia feita do terminal. Com ele o valor não é base64
    // válido, e a chave pública é **compilada dentro de cada executável** — o
    // erro viajaria para o computador de cada pessoa antes de alguém notar.
    //
    // Uma linha a mais de descuido, e o conserto seria pedir a todo mundo que
    // reinstalasse à mão: exatamente o problema que o atualizador existe para
    // acabar.
    let config = raiz().join("apps/seele-app/tauri.conf.json");
    let corpo = std::fs::read_to_string(&config).expect("o tauri.conf.json tem que ser legível");

    let Some(depois) = corpo.split("\"pubkey\": \"").nth(1) else {
        panic!("o tauri.conf.json não tem campo `pubkey`");
    };
    let chave = depois.split('"').next().unwrap_or_default();

    if chave.is_empty() {
        return; // sem chave, e isso é dito na tela
    }

    let bytes = base64_decodificar(chave).unwrap_or_else(|erro| {
        panic!(
            "a `pubkey` não é base64 válido ({erro}).\n\
             O suspeito de sempre é um caractere a mais colado do terminal — o \
             `%` do zsh, um espaço, uma quebra de linha.\n\
             valor: {chave}"
        )
    });
    let texto = String::from_utf8(bytes).expect("uma chave minisign é texto");

    assert!(
        texto.starts_with("untrusted comment:"),
        "a `pubkey` decodifica, mas não no que uma chave minisign é:\n{texto}"
    );
    assert_eq!(
        texto.lines().count(),
        2,
        "uma chave minisign tem duas linhas — o comentário e a chave:\n{texto}"
    );
}

/// Base64 padrão, sem dependência.
///
/// Trinta linhas contra uma crate nova num `xtask` que hoje não tem nenhuma: a
/// conta é a mesma que o resto do repositório faz, e aqui ela dá para este lado.
fn base64_decodificar(entrada: &str) -> Result<Vec<u8>, String> {
    const ALFABETO: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

    let mut acumulado: u32 = 0;
    let mut bits = 0_u32;
    let mut saida = Vec::new();

    for (posicao, byte) in entrada.bytes().enumerate() {
        if byte == b'=' {
            break;
        }
        let valor = ALFABETO
            .iter()
            .position(|candidato| *candidato == byte)
            .ok_or_else(|| format!("caractere `{}` na posição {posicao}", byte as char))?;
        acumulado = (acumulado << 6) | u32::try_from(valor).map_err(|erro| erro.to_string())?;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            let oitava = u8::try_from((acumulado >> bits) & 0xFF).map_err(|e| e.to_string())?;
            saida.push(oitava);
        }
    }

    Ok(saida)
}

// =========================================================================
// `empacotar/publicar.sh` — o orquestrador dos três sistemas.
//
// Ele leva de uma a duas horas para rodar de verdade, e um orquestrador que só
// se prova rodando por noventa minutos não se prova nunca. O que estes testes
// medem é a **decisão**, que é onde os defeitos moram: o que ele confere antes
// de compilar, em que ordem, e o que faz quando um sistema falha e os outros
// dois deram certo. Nada aqui compila nada.
//
// A bancada monta um repositório de mentira — com os empacotadores, o `docker`,
// o `ssh` e o `curl` trocados por dublês que anotam o que foi chamado — e roda o
// script de verdade dentro dele. É a única forma de perguntar «ele parou antes
// de gastar a hora e meia?» e receber uma resposta que não seja opinião.
// =========================================================================

use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

/// O interpretador que roda o `publicar.sh`, achado e não suposto.
///
/// **O Windows não traz um `sh` no PATH, e os testes daqui morriam nele** —
/// «program not found», dez de uma vez, na primeira vez que a bateria daquela
/// máquina chegou a rodar. A saída fácil seria desligá-los ali; seria a errada.
/// É no Windows que os defeitos de fim de linha aparecem, e foi lá que dois
/// guardas deste arquivo já reprovaram por comparar texto com `\n` num
/// repositório que faz checkout com CRLF. Um teste desligado justamente onde ele
/// pega coisa não é um teste.
///
/// O `sh.exe` do Git para Windows roda o script inteiro — medido naquela máquina,
/// com `--decidir`, antes de este caminho existir. Ele só não está no PATH.
fn interpretador() -> PathBuf {
    if !cfg!(windows) {
        return PathBuf::from("sh");
    }
    for caminho in [
        r"C:\Program Files\Git\bin\sh.exe",
        r"C:\Program Files\Git\usr\bin\sh.exe",
        r"C:\Program Files (x86)\Git\bin\sh.exe",
    ] {
        let caminho = PathBuf::from(caminho);
        if caminho.is_file() {
            return caminho;
        }
    }
    // Sem interpretador o teste não roda, e não rodar tem de doer: devolver
    // «sh» aqui deixa o erro ser o mesmo «program not found» de antes, agora com
    // esta função no caminho para quem for procurar o porquê.
    PathBuf::from("sh")
}

fn publicar() -> PathBuf {
    raiz().join("empacotar/publicar.sh")
}

#[test]
fn o_orquestrador_e_shell_posix_valido() {
    // `sh -n` analisa e não executa. É o mesmo portão dos irmãos, e o único que
    // pega um `fi` faltando antes de a pessoa descobrir com o Docker no ar.
    let saida = Command::new(interpretador())
        .arg("-n")
        .arg(publicar())
        .output()
        .expect("o sh tem que executar");

    assert!(
        saida.status.success(),
        "empacotar/publicar.sh não é shell POSIX válido:\n{}",
        String::from_utf8_lossy(&saida.stderr)
    );
}

#[test]
fn o_orquestrador_nao_pode_ganhar_bom() {
    // O oposto exato do `.ps1` irmão, e pela mesma família de motivo: um BOM
    // antes do `#!` faz o núcleo não reconhecer a linha de execução, e a
    // mensagem que sai não sugere nunca que a causa sejam três bytes invisíveis.
    let bruto = std::fs::read(publicar()).expect("legível");
    assert_ne!(
        bruto.get(..3),
        Some(&[0xEF, 0xBB, 0xBF][..]),
        "empacotar/publicar.sh ganhou um BOM, e com ele o shebang deixa de valer"
    );
}

/// O que há de errado no `mktemp` desta linha, se houver.
///
/// Duas formas reprovam, e são as duas que só o `mktemp` do BSD aceita:
///
/// - **`-t`**: no BSD é «prefixo, dentro de `$TMPDIR`»; no GNU é «molde, dentro de
///   `$TMPDIR`», e molde sem `XXXXXX` sai com «too few X's in template»;
/// - **molde sem `XXXXXX`**: o BSD cria a pasta com o nome literal, o GNU recusa.
///
/// Passam o `mktemp` sem molde nenhum (`mktemp -d`) e o molde inteiro com os
/// seis `X` (`mktemp -d "${TMPDIR:-/tmp}/nome.XXXXXX"`), que os dois entendem
/// igual.
fn defeito_do_mktemp(linha: &str) -> Option<&'static str> {
    let mut palavras = linha.split_whitespace();
    // `$(mktemp`, `"$(mktemp`, `mktemp`: a palavra termina no nome do comando.
    palavras.find(|palavra| palavra.ends_with("mktemp"))?;
    for palavra in palavras {
        // O comando acabou: o que vem depois é de outro.
        if matches!(palavra, "||" | "&&" | "|" | ";") {
            break;
        }
        let argumento = palavra.trim_end_matches(')').trim_end_matches(';');
        if argumento == "-t" {
            return Some("usa «-t», que no mktemp do GNU pede um molde com XXXXXX");
        }
        if argumento.starts_with('-') || argumento.starts_with("2>") {
            continue;
        }
        if !argumento.contains("XXXXXX") {
            return Some("dá um molde sem «XXXXXX», que o mktemp do GNU recusa");
        }
        if palavra.ends_with(')') {
            break;
        }
    }
    None
}

#[test]
fn nenhum_script_usa_o_mktemp_que_so_o_bsd_entende() {
    // `mktemp -d -t seele-sinal` criava a pasta no macOS e, no Linux e no `sh.exe`
    // do Git no Windows, saía com «mktemp: too few X's in template» — e com ele
    // 64 dos testes deste arquivo, que rodam o `publicar.sh` de verdade, em
    // 12/11/2026. No Mac de quem publica nada acusava: os 147 passavam.
    //
    // Primeiro a régua contra as duas formas de verdade, a que quebrou e a que
    // entrou no lugar: uma régua que não reprova a linha de 12/11 não guarda nada.
    for (linha, passa) in [
        (
            r#"csp_dir=$(mktemp -d -t seele-sinal) || morrer "x""#,
            false,
        ),
        (
            r#"pda_dir=$(mktemp -d -t seele-preflight) || morrer "x""#,
            false,
        ),
        ("x=$(mktemp -t seele.XXXXXX)", false),
        ("x=$(mktemp -d /tmp/seele-sinal)", false),
        (
            r#"csp_dir=$(mktemp -d "${TMPDIR:-/tmp}/seele-sinal.XXXXXX") || morrer "x""#,
            true,
        ),
        (
            r#"TEMPORARIO=$(mktemp -d "${TMPDIR:-/tmp}/seele-publicar.XXXXXX" 2>/dev/null)"#,
            true,
        ),
        ("TRABALHO=$(mktemp -d)", true),
        ("printf 'sem o comando nesta linha'", true),
    ] {
        assert_eq!(
            defeito_do_mktemp(linha).is_none(),
            passa,
            "a régua do mktemp errou nesta linha ({:?}):\n  {linha}",
            defeito_do_mktemp(linha)
        );
    }

    // Todo `.sh` de `empacotar/`, achado e não listado, e o instalador que o
    // usuário de Linux roda. Um script novo entra na conferência por existir.
    let mut scripts = vec![raiz().join("install.sh")];
    for entrada in std::fs::read_dir(raiz().join("empacotar")).expect("empacotar/ é legível") {
        let caminho = entrada.expect("entrada legível").path();
        if caminho.extension().is_some_and(|e| e == "sh") {
            scripts.push(caminho);
        }
    }
    scripts.sort();

    let mut vistos = 0;
    for caminho in &scripts {
        let corpo = std::fs::read_to_string(caminho).expect("o script tem que ser legível");
        for (numero, linha) in sem_comentario(&corpo).lines().enumerate() {
            if !linha.contains("mktemp") {
                continue;
            }
            vistos += 1;
            if let Some(defeito) = defeito_do_mktemp(linha) {
                panic!(
                    "{}:{} {defeito}.\n\
                     No macOS passa; no Linux e no sh.exe do Git no Windows o script morre ali.\n\
                     Escreva o molde inteiro: mktemp -d \"${{TMPDIR:-/tmp}}/seele-nome.XXXXXX\"\n  {}",
                    caminho.display(),
                    numero + 1,
                    linha.trim()
                );
            }
        }
    }
    // O `publicar.sh` tem três e o `install.sh` tem um. Se a conta cair a zero,
    // foi a busca que parou de achar, e não os scripts que pararam de usar.
    assert!(
        vistos >= 4,
        "só {vistos} linha(s) com mktemp em {scripts:?}: a busca deixou de ver os scripts"
    );
}

#[test]
fn nenhum_segredo_atravessa_por_argumento() {
    // A chave privada vai para o Windows pela **entrada padrão** do SSH, e é
    // essa a razão de ela poder ficar só no Mac. Se algum dia ela escorregar
    // para a linha de comando, o canal continua cifrado e a propriedade morre do
    // outro lado: no Windows a linha de comando de um processo é legível por
    // outros processos, e o `sshd` com `LogLevel VERBOSE` a escreve no log de
    // eventos.
    //
    // O mesmo vale para o token do GitHub: `-H "Authorization: …"` põe o segredo
    // num `argv` que qualquer `ps` desta máquina lê. Ele entra por `--config -`.
    let corpo = std::fs::read_to_string(publicar()).expect("legível");

    for (numero, linha) in sem_comentario(&corpo).lines().enumerate() {
        // `ssh_windows` é o `ssh` com as opções de sempre; a linha que o chama
        // não tem «ssh » e escaparia sem o nome dele aqui.
        let invoca_ssh =
            linha.contains("ssh ") || linha.contains("ssh_windows") || linha.contains("scp ");
        assert!(
            !(invoca_ssh && linha.contains("TAURI_SIGNING_PRIVATE_KEY")),
            "empacotar/publicar.sh:{} manda a chave do projeto na linha de comando do \
             ssh.\nEla tem que ir pela entrada padrão:\n  {}",
            numero + 1,
            linha.trim()
        );
        assert!(
            !(linha.contains("-H") && linha.contains("Authorization")),
            "empacotar/publicar.sh:{} põe o token num argumento do curl, e argumento é \
             público para qualquer `ps`.\nEle entra por `--config -`:\n  {}",
            numero + 1,
            linha.trim()
        );
    }
}

// --------------------------------------------------------------- a decisão

/// A regra de publicação, sozinha: sem repositório, sem rede e sem compilar.
fn decidir(pedidos: &str, falhas: &str, parcial: bool) -> (i32, String) {
    let mut comando = Command::new(interpretador());
    comando
        .arg(publicar())
        .arg("--decidir")
        .arg(pedidos)
        .arg(falhas);
    if parcial {
        comando.arg("--parcial");
    }
    let saida = comando.output().expect("o orquestrador tem que executar");
    (
        saida.status.code().unwrap_or(-1),
        format!(
            "{}{}",
            String::from_utf8_lossy(&saida.stdout),
            String::from_utf8_lossy(&saida.stderr)
        ),
    )
}

#[test]
fn os_tres_prontos_viram_rascunho() {
    let (estado, texto) = decidir("macos windows linux", "", false);
    assert_eq!(
        estado, 0,
        "com os três prontos não há por que não publicar:\n{texto}"
    );
    assert!(
        texto.starts_with("publicar\n"),
        "a decisão tem que vir na primeira linha:\n{texto}"
    );
}

#[test]
fn um_sistema_faltando_nao_vira_rascunho_calado() {
    // O caso que este script existe para acertar: dois sistemas custaram uma
    // hora e meia e deram certo, o terceiro caiu. Publicar assim mesmo, sem
    // dizer, é o que faz quem usa o sistema que faltou parar de receber
    // atualização sem nunca saber por quê.
    let (estado, texto) = decidir("macos windows linux", "windows", false);
    assert_eq!(
        estado, 1,
        "faltando um sistema, o rascunho não sai sozinho:\n{texto}"
    );
    assert!(
        texto.starts_with("abortar\n"),
        "a decisão tem que vir na primeira linha:\n{texto}"
    );
    assert!(
        texto.contains("continua em entrega/"),
        "quem falhou precisa saber que o que deu certo não foi jogado fora:\n{texto}"
    );
    // E a frase de retomada tem de pular **os que deram certo**: refazer o Linux
    // emulado por causa do Windows é a hora e meia que este script existe para
    // não perder.
    assert!(
        texto.contains("--pular macos,linux"),
        "a retomada tem que dizer quais sistemas pular, e são os que já saíram:\n{texto}"
    );
}

#[test]
fn a_publicacao_parcial_diz_quem_fica_para_tras() {
    let (estado, texto) = decidir("macos windows linux", "windows", true);
    assert_eq!(
        estado, 0,
        "--parcial existe justamente para publicar assim:\n{texto}"
    );
    assert!(
        texto.starts_with("publicar-parcial\n"),
        "a decisão tem que vir na primeira linha:\n{texto}"
    );
    assert!(
        texto.contains("latest.json"),
        "o custo de --parcial é o manifesto sair sem o sistema que faltou, e isso \
         precisa estar dito:\n{texto}"
    );
}

#[test]
fn nada_pronto_nao_publica_nem_com_parcial() {
    // `--parcial` é «publique faltando um», e não «publique nada». Um release
    // vazio é pior que release nenhum: ele existe, tem número, e não entrega.
    let (estado, texto) = decidir("macos windows linux", "macos windows linux", true);
    assert_eq!(estado, 1, "sem nenhum pacote não há release:\n{texto}");
    assert!(
        texto.starts_with("abortar\n"),
        "a decisão tem que vir na primeira linha:\n{texto}"
    );
}

#[test]
fn sem_sistema_pedido_a_publicacao_sozinha_e_legitima() {
    // Retomar só a publicação, depois de a rede cair no meio do envio, não pode
    // exigir refazer duas horas de compilação.
    let (estado, texto) = decidir("", "", false);
    assert_eq!(
        estado, 0,
        "publicar o que já está em entrega/ é caso de uso:\n{texto}"
    );
    assert!(texto.starts_with("publicar\n"), "{texto}");
}

// ----------------------------------------------------- as conferências prévias

/// Um repositório de mentira com dublês no lugar das ferramentas caras.
///
/// O `docker`, o `ssh` e o `curl` viram scripts que anotam a chamada num diário
/// e respondem o que o teste mandar; os empacotadores viram scripts que anotam
/// «empacotei» e nada mais. Assim dá para perguntar a coisa que importa — «ele
/// parou **antes** de começar a compilar?» — sem compilar.
struct Bancada {
    base: PathBuf,
    repo: PathBuf,
    diario: PathBuf,
    corpos: PathBuf,
    commit: String,
}

struct Saida {
    estado: i32,
    texto: String,
    diario: String,
    /// O que o script mandou ao GitHub — o corpo do release, entre outras coisas.
    corpos: String,
}

impl Saida {
    /// Nenhum empacotador foi chamado.
    ///
    /// É a asserção central destes testes. O pior resultado possível do script é
    /// noventa minutos de Linux emulado terminando em «não alcancei o Windows»,
    /// e ela é a única forma de provar que isso não acontece.
    fn nada_foi_empacotado(&self) -> bool {
        !self.diario.contains("empacotei")
    }
}

static CONTADOR: AtomicUsize = AtomicUsize::new(0);

fn escrever(caminho: &PathBuf, conteudo: &str, executavel: bool) {
    if let Some(pai) = caminho.parent() {
        std::fs::create_dir_all(pai).expect("a pasta tem que ser criável");
    }
    std::fs::write(caminho, conteudo).expect("o arquivo tem que ser gravável");
    marcar_executavel(caminho, executavel);
}

/// Marca o arquivo como executável, onde isso quer dizer alguma coisa.
///
/// **Só no Unix, e a razão é do sistema.** No Windows não há bit de execução:
/// quem decide se um arquivo roda é a extensão, e `Permissions` nem tem
/// `from_mode`. Sem esta separação a compilação do `xtask` morria lá com
/// `cannot find `unix` in `os`` — um erro que nenhuma máquina Unix vê, e que só
/// apareceu quando o workspace foi compilado num Windows de verdade.
#[cfg(unix)]
fn marcar_executavel(caminho: &PathBuf, executavel: bool) {
    if executavel {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(caminho, std::fs::Permissions::from_mode(0o755))
            .expect("a permissão tem que colar");
    }
}

/// No Windows não há o que marcar, e fingir que há seria pior que não fazer.
#[cfg(not(unix))]
fn marcar_executavel(_caminho: &PathBuf, _executavel: bool) {}

/// O que falta a esta máquina para rodar o `publicar.sh`, se faltar algo.
///
/// # Por que isto existe
///
/// O script é a ferramenta de quem publica, e quem publica é um Mac. Estes
/// testes o executam de verdade, e para isso precisam do que ele precisa. Na
/// máquina Windows onde a bateria também roda não há Python: o `python3` que
/// aparece no PATH é o **atalho da Microsoft Store** — um executável que existe,
/// responde ao `command -v`, e ao ser chamado imprime uma propaganda da loja e
/// sai. Dez testes reprovavam por isso, cada um dizendo que a conferência que
/// eles guardam tinha falhado.
///
/// **Existir e funcionar não são a mesma coisa**, e é a terceira vez nesta
/// sessão que a diferença custa uma corrida inteira. Por isso a verificação é
/// executar, e não procurar.
///
/// O que se perde ao pular aqui é a execução do script naquela máquina; o que
/// **não** se perde são os guardas de texto deste arquivo, que leem o script
/// como texto e continuam rodando lá — e são eles que pegam fim de linha, que é
/// o defeito que só o Windows mostra.
fn falta_ao_banco() -> Option<String> {
    // **No Windows o script não é executado, e isto é dito a cada teste.** No
    // runner do GitHub há `sh` (o do Git) e há Python de verdade, então a
    // verificação de baixo passava e 64 testes reprovavam (rodada 43341701057):
    // a bancada monta caminhos do Windows, o `sh` do Git os vê como `/tmp/…`, e
    // os dois lados não acham os arquivos um do outro. Quem publica é um Mac;
    // portar a bancada para o MSYS seria testar o MSYS.
    if cfg!(windows) {
        return Some(
            "o publicar.sh é a ferramenta de um Mac, e a bancada dele não roda sob o sh do Git no Windows"
                .to_owned(),
        );
    }
    let interpretador = interpretador();
    if Command::new(&interpretador)
        .arg("-c")
        .arg(":")
        .output()
        .is_err()
    {
        return Some(format!(
            "não há um «sh» executável aqui ({}), e estes testes rodam o publicar.sh",
            interpretador.display()
        ));
    }
    match Command::new("python3").arg("-c").arg("print(1)").output() {
        Err(erro) => Some(format!("o python3 não executa aqui: {erro}")),
        Ok(saida) if !saida.status.success() => Some(format!(
            "o python3 do PATH não é um Python: saiu {} dizendo «{}»",
            saida.status,
            String::from_utf8_lossy(&saida.stdout)
                .lines()
                .chain(String::from_utf8_lossy(&saida.stderr).lines())
                .find(|linha| !linha.trim().is_empty())
                .unwrap_or("nada")
                .trim()
        )),
        Ok(_) => None,
    }
}

impl Bancada {
    /// `None` quando esta máquina não tem com que rodar o script — ver
    /// [`falta_ao_banco`]. Quem chama volta calado do teste **depois** de a
    /// razão ter sido dita na saída de erro.
    fn nova() -> Option<Bancada> {
        if let Some(falta) = falta_ao_banco() {
            eprintln!("PARCIAL: {falta}");
            return None;
        }
        Some(Self::montar())
    }

    fn montar() -> Bancada {
        let base = std::env::temp_dir().join(format!(
            "seele-publicar-{}-{}",
            std::process::id(),
            CONTADOR.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&base);
        let repo = base.join("repo");
        let diario = base.join("diario.txt");
        let corpos = base.join("corpos.txt");
        std::fs::create_dir_all(&repo).expect("a bancada tem que ser criável");
        escrever(&diario, "", false);
        escrever(&corpos, "", false);

        // O script de verdade, no lugar de sempre — `RAIZ` sai do caminho dele.
        let corpo = std::fs::read_to_string(publicar()).expect("legível");
        escrever(&repo.join("empacotar/publicar.sh"), &corpo, true);
        // O ajudante da assinatura do macOS, de verdade também: o `publicar.sh` o
        // carrega para dizer, antes de compilar, com que identidade o `.app`
        // vai sair. Ele só lê o chaveiro (`security find-identity`) e, sem o
        // certificado, avisa e segue.
        let ajudante = std::fs::read_to_string(publicar().with_file_name("assinatura-do-mac.sh"))
            .expect("legível");
        escrever(
            &repo.join("empacotar/assinatura-do-mac.sh"),
            &ajudante,
            false,
        );
        // E o do destino do Docker, de verdade: só lê o ambiente e o
        // `docker context inspect`, que o dublê responde.
        let docker_local =
            std::fs::read_to_string(publicar().with_file_name("docker-local.sh")).expect("legível");
        escrever(
            &repo.join("empacotar/docker-local.sh"),
            &docker_local,
            false,
        );
        // E o da conferência do `.apk` do Android, de verdade: as ferramentas
        // do SDK que ele chama (`apksigner` e `aapt2`) são dublês, abaixo.
        let apk_do_android =
            std::fs::read_to_string(publicar().with_file_name("apk-do-android.sh"))
                .expect("legível");
        escrever(
            &repo.join("empacotar/apk-do-android.sh"),
            &apk_do_android,
            false,
        );

        // Os empacotadores, que aqui anotam a chamada e deixam em `entrega/` um
        // arquivo com o nome que os de verdade deixariam.
        escrever(
            &repo.join("empacotar/macos.sh"),
            r#"#!/bin/sh
printf 'empacotei macos %s\n' "$1" >> "$SEELE_TESTE_DIARIO"
raiz=$(dirname "$0")/..
# O empacotador de verdade grava a versão aqui e a devolve ao sair. Este morre
# antes de devolver, que é o que acontece quando alguém aperta Ctrl-C.
[ -z "${FALSO_MACOS_SUJA:-}" ] || echo '{"versao gravada": true}' > "$raiz/apps/seele-app/tauri.conf.json"
[ "${FALSO_MACOS:-0}" = 0 ] || exit "${FALSO_MACOS}"
mkdir -p "$raiz/entrega"
# `FALSO_MACOS_ARQUIVOS` troca o que sai (nomes com `%s` no lugar da versão):
# a matriz da escolha do Mac compila um formato de cada vez.
if [ -n "${FALSO_MACOS_ARQUIVOS:-}" ]; then
    for molde in $FALSO_MACOS_ARQUIVOS; do
        # O `.sig` em base64, como o do Tauri, para chegar ao `minisign`.
        case "$molde" in
            *.sig) conteudo='YXNzaW5hdHVyYSBkZSBtZW50aXJhCg==' ;;
            *) conteudo="$molde" ;;
        esac
        # shellcheck disable=SC2059
        echo "$conteudo" > "$raiz/entrega/$(printf "$molde" "$1")"
    done
    exit 0
fi
echo dmg > "$raiz/entrega/SEELE_$1_aarch64.dmg"
# O par do atualizador, quando o teste pede: o `.sig` é base64, como o do
# Tauri, para que a conferência chegue ao `minisign` (o dublê decide).
if [ -n "${FALSO_MACOS_TAR:-}" ]; then
    echo tar > "$raiz/entrega/SEELE_$1_aarch64-apple-darwin.app.tar.gz"
    echo 'YXNzaW5hdHVyYSBkZSBtZW50aXJhCg==' > "$raiz/entrega/SEELE_$1_aarch64-apple-darwin.app.tar.gz.sig"
fi
"#,
            true,
        );
        escrever(
            &repo.join("empacotar/linux.sh"),
            r#"#!/bin/sh
printf 'empacotei linux %s\n' "$1" >> "$SEELE_TESTE_DIARIO"
[ "${FALSO_LINUX:-0}" = 0 ] || exit "${FALSO_LINUX}"
raiz=$(dirname "$0")/..
mkdir -p "$raiz/entrega"
echo deb > "$raiz/entrega/seele_$1_amd64.deb"
# `FALSO_LINUX_ARQUIVOS` acrescenta arquivos (nomes com `%s` no lugar da
# versão): o `.sig` do `.deb` e a CLI, no controle dos anexos do release.
for molde in ${FALSO_LINUX_ARQUIVOS:-}; do
    # O `.sig` em base64, como o do Tauri, para chegar ao `minisign`.
    case "$molde" in
        *.sig) conteudo='YXNzaW5hdHVyYSBkZSBtZW50aXJhCg==' ;;
        *) conteudo="$molde" ;;
    esac
    # shellcheck disable=SC2059
    echo "$conteudo" > "$raiz/entrega/$(printf "$molde" "$1")"
done
"#,
            true,
        );
        // O dublê do manifesto **escreve** um latest.json com a casa que lhe
        // pediram. O de verdade põe ali as URLs de download, e é isso que muda de
        // uma casa para a outra; um dublê que só imprimisse deixaria essa troca
        // sem ninguém olhando — e ela é a única coisa que distingue as duas
        // publicações de uma execução.
        escrever(
            &repo.join("empacotar/manifesto.py"),
            r#"#!/usr/bin/env python3
import os, pathlib, sys

entrega, tag = sys.argv[1], sys.argv[2]
repo = sys.argv[sys.argv.index("--repo") + 1]
with open(os.environ["SEELE_TESTE_DIARIO"], "a", encoding="utf-8") as diario:
    diario.write("manifesto " + repo + "\n")
    diario.write("manifesto-argumentos " + " ".join(sys.argv[3:]) + "\n")
# Como o de verdade, só escreve o latest.json com ao menos um `.sig` que tenha
# o seu pacote ao lado; sem nenhum, a rodada não traz manifesto.
if any(pathlib.Path(str(sig)[: -len(".sig")]).exists() for sig in pathlib.Path(entrega).glob("*.sig")):
    pathlib.Path(entrega, "latest.json").write_text(
        '{"url": "https://github.com/' + repo + '/releases/download/' + tag + '/SEELE.dmg"}',
        encoding="utf-8",
    )
else:
    print("sem nenhum .sig em " + entrega + ": este release não traz manifesto.")
# `FALSO_MANIFESTO_SEM_LATEST`: na casa dada, o manifesto sai sem deixar o
# latest.json (quarta validação do Snake: previsto e ausente).
if os.environ.get("FALSO_MANIFESTO_SEM_LATEST") == repo:
    pathlib.Path(entrega, "latest.json").unlink(missing_ok=True)
# `FALSO_MANIFESTO_SINAL`: o publicador recebe um sinal (`INT` ou `TERM`) no
# meio do manifesto, com a cópia aprovada de pé.
sinal = os.environ.get("FALSO_MANIFESTO_SINAL")
if sinal:
    import signal
    os.kill(os.getppid(), getattr(signal, "SIG" + sinal))
# `FALSO_MANIFESTO_EXTRA`: um arquivo a mais que o manifesto deixa em entrega/,
# depois das conferências (a reprodução da segunda validação do Snake).
extra = os.environ.get("FALSO_MANIFESTO_EXTRA")
if extra:
    pathlib.Path(entrega, extra).write_text("escrito pelo manifesto\n", encoding="utf-8")
"#,
            true,
        );

        // O dublê da carga da casca, que a bateria chama com a lista dos
        // roteiros (`roteiros_da_casca`). O de verdade abre um navegador para
        // cada roteiro; este anota a chamada e, com `FALSO_ROTEIROS`, reprova
        // como o de verdade reprova: o fim da saída diz o roteiro e a frase.
        // Com `FALSO_ROTEIROS=pendura`, ele diz dois roteiros antes de rodá-los,
        // como o de verdade, e trava no segundo até o prazo da etapa vencer.
        escrever(
            &repo.join("tools/carga-da-casca.py"),
            r#"#!/usr/bin/env python3
import os, sys, time

with open(os.environ["SEELE_TESTE_DIARIO"], "a", encoding="utf-8") as diario:
    diario.write("carga " + " ".join(sys.argv[1:]) + "\n")
if os.environ.get("FALSO_ROTEIROS", "ok") == "pendura":
    print("roteiro: rodando tools/roteiros/aceite-de-mods.js", flush=True)
    print("carga limpa: nenhum script estourou.", flush=True)
    print("roteiro: rodando tools/roteiros/toque.js", flush=True)
    time.sleep(30)
    sys.exit(0)
if os.environ.get("FALSO_ROTEIROS", "ok") != "ok":
    print("roteiros: 1 de 2 reprovaram:")
    print("  tools/roteiros/aceite-de-mods.js: REPROVADO: o ACEITAR não gravou o sim")
    sys.exit(1)
print("roteiros: os 2 passaram.")
"#,
            true,
        );

        // Os dublês das bancadas de navegador (`todas_as_bancadas_de_navegador`,
        // D-api-8). As de verdade abrem um Chromium cada uma; aqui um `node` de
        // mentira à frente do PATH anota cada bancada, reprova a que
        // `FALSO_BANCADA_VERMELHA` nomeia e trava na que `FALSO_BANCADA_PENDURA`
        // nomeia, e repassa qualquer outra chamada ao `node` de verdade, se
        // houver. A do celular é um script no lugar dela, que reprova com
        // `FALSO_BANCADA_DO_CELULAR`.
        let node_de_verdade = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
            .map(|pasta| pasta.join("node"))
            .find(|node| node.is_file())
            .map_or_else(String::new, |node| node.display().to_string());
        escrever(
            &base.join("ferramentas/node"),
            &format!(
                r#"#!/bin/sh
case "${{1:-}}" in
    apps/seele-app/bancada/*)
        printf 'bancada %s\n' "$1" >> "$SEELE_TESTE_DIARIO"
        nome=$(basename "$1")
        if [ "$nome" = "${{FALSO_BANCADA_VERMELHA:-}}" ]; then
            echo "REPROVADO: a bancada de mentira $nome reprovou"
            exit 1
        fi
        if [ "$nome" = "${{FALSO_BANCADA_PENDURA:-}}" ]; then
            sleep 30
        fi
        exit 0
        ;;
esac
[ -n "{node}" ] || {{ echo "não há node de verdade nesta máquina" >&2; exit 127; }}
exec "{node}" "$@"
"#,
                node = node_de_verdade
            ),
            true,
        );
        escrever(
            &repo.join("tools/bancada-do-celular.py"),
            r#"#!/usr/bin/env python3
import os, sys

with open(os.environ["SEELE_TESTE_DIARIO"], "a", encoding="utf-8") as diario:
    diario.write("bancada tools/bancada-do-celular.py " + " ".join(sys.argv[1:]) + "\n")
if os.environ.get("FALSO_BANCADA_DO_CELULAR", "ok") != "ok":
    print("REPROVADO: o MUDO tem 38 de alvo a 360 x 800")
    sys.exit(1)
print("bancada do celular: tudo passou")
"#,
            true,
        );
        // A da página num servidor cego (ADR 0076) sobe um `seeled --cego` e o
        // Chromium de verdade: aqui, só o diário.
        escrever(
            &repo.join("tools/bancada-cega.py"),
            r#"#!/usr/bin/env python3
import os, sys

with open(os.environ["SEELE_TESTE_DIARIO"], "a", encoding="utf-8") as diario:
    diario.write("bancada tools/bancada-cega.py " + " ".join(sys.argv[1:]) + "\n")
print("bancada cega: tudo passou")
"#,
            true,
        );
        // A do convite cego da VPS (2.0.6) sobe o `seeled`, o ponto e a
        // página de verdade: aqui, só o diário.
        escrever(
            &repo.join("tools/bancada-convite-cego-da-vps.py"),
            r#"#!/usr/bin/env python3
import os, sys

with open(os.environ["SEELE_TESTE_DIARIO"], "a", encoding="utf-8") as diario:
    diario.write("bancada tools/bancada-convite-cego-da-vps.py " + " ".join(sys.argv[1:]) + "\n")
print("bancada do convite cego da VPS: tudo passou")
"#,
            true,
        );

        // O que o preflight de ativação lê do produto: a origem do web app
        // (o mesmo texto que o `xtask/web/links.mjs` lê) e a chave do catálogo.
        escrever(
            &repo.join("crates/seele-proto/src/uri.rs"),
            &format!("pub const ORIGEM_DO_NAVEGADOR: &str = \"{ORIGEM_DE_MENTIRA}\";\n"),
            false,
        );
        escrever(
            &repo.join("apps/seele-app/chaves/mods.pub"),
            "untrusted comment: chave de mentira\n",
            false,
        );

        // O fonte da `portaria-da-bancada`, no caminho e com o nome de verdade:
        // a bateria o monta fora do workspace, e a falta dele é vermelho.
        escrever(
            &repo.join("apps/seele-app/bancada/medidas/portaria-2026-10-24/portaria-da-bancada.main.rs.txt"),
            "fn main() {}\n",
            false,
        );

        // O `tauri.conf.json` como o script espera achá-lo: sem BOM, com o
        // título inteiro e com a metade pública da chave.
        escrever(
            &repo.join("apps/seele-app/tauri.conf.json"),
            "{\n  \"productName\": \"SEELE\",\n  \"app\": { \"windows\": [ { \"title\": \
             \"SEELE\" } ] },\n  \"plugins\": { \"updater\": { \"pubkey\": \
             \"Y2hhdmUgcHVibGljYSBkZSBtZW50aXJhCg==\" } }\n}\n",
            false,
        );
        escrever(
            &repo.join(".github/NOTAS-DE-RELEASE.md"),
            "## notas\n",
            false,
        );
        escrever(&repo.join(".gitignore"), "/entrega/\n/target/\n", false);

        // Os dublês das ferramentas caras, fora do repositório para não sujarem
        // a árvore que o próprio script confere.
        // O `docker context inspect` responde o destino do contexto em uso
        // (`FALSO_DOCKER_CONTEXTO`, um socket local por padrão; `falha` faz o
        // comando falhar), como o de verdade, sem falar com daemon nenhum. No
        // diário ele não leva a palavra «docker»: os testes que procuram
        // «docker» procuram pergunta ao daemon, e esta leitura é só da
        // configuração desta máquina.
        escrever(
            &base.join("ferramentas/docker"),
            r#"#!/bin/sh
if [ "$1 $2" = "context inspect" ]; then
    printf 'contexto local inspecionado\n' >> "$SEELE_TESTE_DIARIO"
    [ "${FALSO_DOCKER_CONTEXTO:-}" = falha ] && { echo 'context "x": context not found' >&2; exit 1; }
    printf '%s\n' "${FALSO_DOCKER_CONTEXTO:-unix:///var/run/docker.sock}"
    exit 0
fi
printf 'docker %s\n' "$1" >> "$SEELE_TESTE_DIARIO"
[ "${FALSO_DOCKER:-ok}" = ok ] || exit 1
exit 0
"#,
            true,
        );
        // O `apksigner` e o `aapt2` do Android SDK, com as respostas que os de
        // verdade dão a um `.apk` (`FALSO_APK_DN`, `FALSO_APK_SIGNATARIOS`,
        // `FALSO_APKSIGNER=falha`; `FALSO_APK_PACOTE`, `FALSO_APK_VERSAO`,
        // `FALSO_APK_CODIGO`). Por padrão, o de produção da 1.2.3.
        escrever(
            &base.join("ferramentas/apksigner"),
            r#"#!/bin/sh
printf 'apksigner %s\n' "$*" >> "$SEELE_TESTE_DIARIO"
if [ "${FALSO_APKSIGNER:-ok}" = falha ]; then
    echo 'DOES NOT VERIFY' >&2
    echo 'ERROR: APK Signature Scheme v2 signer #1: APK integrity check failed' >&2
    exit 1
fi
n=1
while [ "$n" -le "${FALSO_APK_SIGNATARIOS:-1}" ]; do
    printf 'Signer #%s certificate DN: %s\n' "$n" "${FALSO_APK_DN:-CN=SEELE, O=DataDev, C=BR}"
    printf 'Signer #%s certificate SHA-256 digest: %s\n' "$n" "${FALSO_APK_CERTIFICADO:-0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef}"
    n=$((n + 1))
done
"#,
            true,
        );
        escrever(
            &base.join("ferramentas/aapt2"),
            r#"#!/bin/sh
printf 'aapt2 %s\n' "$*" >> "$SEELE_TESTE_DIARIO"
printf "package: name='%s' versionCode='%s' versionName='%s' platformBuildVersionName='16' platformBuildVersionCode='36'\n" \
    "${FALSO_APK_PACOTE:-tech.datadev.seele}" "${FALSO_APK_CODIGO:-1002003}" "${FALSO_APK_VERSAO:-1.2.3}"
echo "minSdkVersion:'26'"
"#,
            true,
        );
        // O `minisign`: a prova do par da chave (`provar_par_da_chave`) e a
        // conferência dos `.sig` de entrega/ usam a pública dos clientes. O de
        // verdade, se houver um no PATH, recusaria a assinatura de mentira;
        // este aceita. `FALSO_MINISIGN_PROVA=recusa` faz o papel da chave de
        // outro par, e `FALSO_MINISIGN=recusa`, o de um `.sig` de pacote que
        // não confere.
        escrever(
            &base.join("ferramentas/minisign"),
            "#!/bin/sh\nprintf 'minisign %s\\n' \"$*\" >> \"$SEELE_TESTE_DIARIO\"\n\
             case \"$*\" in *prova.txt*) m=\"${FALSO_MINISIGN_PROVA:-ok}\" ;; *) m=\"${FALSO_MINISIGN:-ok}\" ;; esac\n\
             [ \"$m\" = ok ] || { echo 'Signature verification failed' >&2; exit 1; }\nexit 0\n",
            true,
        );
        // **O dublê do `cargo`, que existe por causa de um defeito.**
        //
        // O `publicar.sh` assina o nosso instalador com `cargo tauri signer
        // sign`, e esse trecho nunca tinha rodado aqui: o dublê do `ssh`
        // devolvia um zip com `-setup.exe` dentro, o laço procurava
        // `*-instalador.exe` e não achava nada. Um passo inteiro passava
        // verde sem ser executado — e quando o nome foi corrigido, ele
        // apareceu de uma vez, com a chave de mentira na mão.
        //
        // `FALSO_ASSINATURA` guarda o outro lado: sem ele, o caminho de «não
        // consegui assinar» voltaria a ser código que ninguém executa.
        escrever(
            &base.join("ferramentas/cargo"),
            r#"#!/bin/sh
printf 'cargo %s\n' "$*" >> "$SEELE_TESTE_DIARIO"
case "$*" in
    *'xtask check-runtime'*)
        # A lista das bancadas de MOD. Ao reprovar, a de verdade diz qual
        # bancada caiu, e é essa linha que quem publica tem de ler.
        if [ "${FALSO_CHECK_RUNTIME:-ok}" != ok ]; then
            echo 'check-runtime: envio-de-imagens.cjs reprovou (exit status: 1)' >&2
            exit 1
        fi
        exit 0
        ;;
    # Os crates do celular dentro do `.wasm`. Ao reprovar, o de verdade diz o
    # passo que caiu e o porquê, inclusive numa máquina sem o hash do wasi-sdk.
    *'xtask web'*)
        if [ "${FALSO_XTASK_WEB:-ok}" != ok ]; then
            echo 'web: FALHOU antes de começar: esta máquina (x86_64-macos) não tem SHA-256 fixado do wasi-sdk' >&2
            exit 1
        fi
        exit 0
        ;;
    # As três conferências de regra que o `validar` do `release.yml` roda. Ao
    # reprovar, cada uma diz o que quebrou, e é essa linha que quem publica
    # tem de ler.
    *'xtask check-api'*)
        if [ "${FALSO_CHECK_API:-ok}" != ok ]; then
            echo 'check-api: api/v6.json — `moments` promete `ChannelCreated`, e `momento_de` não o despacha' >&2
            exit 1
        fi
        exit 0
        ;;
    *'xtask check-versao'*)
        if [ "${FALSO_CHECK_VERSAO:-ok}" != ok ]; then
            echo 'check-versao: empacotar/macos.sh não passa SEELE_VERSAO ao build do app' >&2
            exit 1
        fi
        exit 0
        ;;
    *'xtask check-vetores'*)
        if [ "${FALSO_CHECK_VETORES:-ok}" != ok ]; then
            echo 'check-vetores: apps/seele-app/testes/som.wav não está versionado' >&2
            exit 1
        fi
        exit 0
        ;;
    # A `portaria-da-bancada`, montada fora do workspace. O de verdade
    # compila; este deixa em `target/debug/` um binário que anota quem o
    # executar, e reprova com `FALSO_PORTARIA_BUILD`.
    *'portaria-da-bancada/Cargo.toml'*)
        if [ "${FALSO_PORTARIA_BUILD:-ok}" != ok ]; then
            echo 'error: could not compile `portaria-da-bancada`' >&2
            exit 1
        fi
        mkdir -p target/debug
        printf '#!/bin/sh\necho "portaria recem-montada" >> "$SEELE_TESTE_DIARIO"\n' > target/debug/portaria-da-bancada
        chmod +x target/debug/portaria-da-bancada
        exit 0
        ;;
    # O corpo e a conferência do sinal do navegador: o de verdade usa os
    # tipos do protocolo; este aceita só a linha NINGUEM.
    *'--example sondar -- --corpo-do-sinal'*)
        echo 'SEELE-SINAL/1 CHAMA marcadeteste escutadeteste 0123456789abcdef0123456789abcdef -'
        exit 0
        ;;
    *'--example sondar -- --resposta-do-sinal'*)
        if [ "$(cat)" = 'SEELE-SINAL/1 NINGUEM' ]; then
            echo 'o sinal respondeu SEELE-SINAL/1 NINGUEM a uma marca que ninguém registrou'
            exit 0
        fi
        echo 'o sinal NÃO respondeu o que o protocolo promete: o corpo não é uma linha SEELE-SINAL/1'
        exit 1
        ;;
    # O sondar do portão do ponto (D-enc-2, e o ENC/3 e o STUN da 0.17). O de
    # verdade fala com o ponto de produção, e nenhum teste fala com ele: este
    # diz o que o de verdade diz. `so-enc2` é um ponto da 0.16.
    *'--example sondar'*)
        echo '  IPv4  203.0.113.7:8384  respondeu'
        if [ "${FALSO_SONDAR:-fala}" = mudo ]; then
            echo '          o ENC/2: mudo — é um ponto anterior ao ENC/2, e quem liga pelo código não acha ninguém nele'
            exit 1
        fi
        echo '          o ENC/2: fala — MORO2, QUEM2 e NINGUEM responderam, e o relógio do ponto difere do daqui em 0 s'
        if [ "${FALSO_SONDAR:-fala}" = so-enc2 ]; then
            echo '          o ENC/3: mudo — é um ponto anterior à 0.17, e uma sala da 0.17 não se registra nele'
            echo '          o STUN: mudo — o Binding Request não teve resposta em três tentativas'
            # Como o de verdade: um ponto da 0.16 só reprova quem PEDE o ENC/3. Sem a bandeira, o portão do ENC/2 passa com ele.
            case "$*" in *--exige-enc3*) exit 1 ;; esac
            exit 0
        fi
        echo '          o ENC/3: fala — MORO3 morou, QUEM3 achou, e o CHAMA foi atendido pela escuta'
        echo '          o STUN: responde — o Binding devolveu 198.51.100.4:50000 (XOR-MAPPED-ADDRESS)'
        exit 0
        ;;
    # O catálogo de mods.seele.sh, conferido pela assinatura com o código do app.
    *'--example conferir_catalogo'*)
        if [ "${FALSO_CATALOGO:-ok}" = recusa ]; then
            echo 'catalogo.json: AssinaturaDoCatalogoRecusada' >&2
            exit 1
        fi
        # O catálogo de hoje: assinado, e sem as versões da API 7.
        if [ "${FALSO_CATALOGO:-ok}" = sem-api7 ]; then
            echo 'o catálogo é assinado e íntegro, mas NÃO tem as versões exigidas: seele/mesa 5.0.0 não está no catálogo' >&2
            exit 1
        fi
        echo 'catálogo assinado: esquema 1, 3 MODs; revogações assinadas: 0 retiradas'
        exit 0
        ;;
    *'tauri signer sign'*)
        alvo=
        for argumento in "$@"; do alvo="$argumento"; done
        # A prova do par da chave (`provar_par_da_chave`) tem o seu dublê,
        # FALSO_ASSINATURA_PROVA, para que FALSO_ASSINATURA continue testando
        # a assinatura dos pacotes, lá no fim.
        case "$alvo" in
            *prova.txt) modo="${FALSO_ASSINATURA_PROVA:-ok}" ;;
            *) modo="${FALSO_ASSINATURA:-ok}" ;;
        esac
        # Um signatário que «dá certo» sem deixar o .sig.
        if [ "$modo" = sem-sig ]; then
            echo 'Your signature was generated successfully'
            exit 0
        fi
        if [ "$modo" != ok ]; then
            echo 'Error failed to decode base64 secret key' >&2
            exit 1
        fi
        # Em base64, como o do Tauri, para chegar ao `minisign`.
        printf 'YXNzaW5hdHVyYSBkZSBtZW50aXJhCg==\n' > "$alvo.sig"
        echo 'Your signature was generated successfully'
        exit 0
        ;;
esac
exit 0
"#,
            true,
        );
        // O dublê do `ssh` decodifica o `-EncodedCommand` para saber qual das
        // três conversas é esta. Sem isso não dá para testar o caminho do
        // Windows inteiro — e é justamente o que não roda na máquina de quem
        // escreve o script.
        escrever(
            &base.join("ferramentas/ssh"),
            r#"#!/bin/sh
printf 'ssh\n' >> "$SEELE_TESTE_DIARIO"
case " $* " in
    *' ServerAliveInterval='*) ;;
    *) printf 'ssh sem sinal de vida\n' >> "$SEELE_TESTE_DIARIO" ;;
esac
if [ "${FALSO_SSH:-ok}" = recusa ]; then
    echo 'ssh: connect to host port 22: Operation timed out' >&2
    exit 255
fi

codificado=
for argumento in "$@"; do codificado="$argumento"; done
comando=$(printf '%s' "$codificado" | python3 -c 'import base64, sys
sys.stdout.write(base64.b64decode(sys.stdin.read()).decode("utf-16-le"))' 2>/dev/null)

case "$comando" in
    *'fetch --all'*)
        # A troca de commit. Casa por `fetch --all`, e não por `checkout`, porque
        # a sonda também restaura um arquivo com `git checkout --` — casar pelo
        # verbo faria a sonda inteira cair aqui e devolver meia resposta.
        # Devolve a cabeça que a máquina teria DEPOIS de buscar; por padrão a
        # mesma de antes, para o caminho de «não consegui levar» continuar
        # exercitável.
        printf 'head=%s\r\n' "${FALSO_SSH_HEAD_DEPOIS:-${FALSO_SSH_HEAD:-nenhum}}"
        exit 0
        ;;
    *'stash push'*)
        # O guardado. A bancada devolve uma árvore que ficou limpa e uma pilha
        # com um stash — que é o caso bom. `sobrou` diferente de zero é o
        # caminho de «não consegui guardar», e o teste dele encena por aqui.
        printf 'sobrou=%s\r\n' "${FALSO_SSH_SOBROU:-0}"
        printf 'pilha=%s\r\n' "${FALSO_SSH_PILHA:-1}"
        exit 0
        ;;
    *-Versao*)
        cat > /dev/null
        printf 'empacotei windows\n' >> "$SEELE_TESTE_DIARIO"
        exit "${FALSO_WINDOWS:-0}"
        ;;
    *Compress-Archive*)
        # `FALSO_WINDOWS_TARDIO`: uma transferência que ainda escreve em
        # entrega/ depois das conferências. O processo de fundo espera o sinal
        # do dublê do `curl` (a busca do latest.json, já no envio) e só então
        # escreve o arquivo.
        if [ -n "${FALSO_WINDOWS_TARDIO:-}" ]; then
            base_tardia=$(dirname "$0")/..
            (
                espera=0
                while [ ! -f "$base_tardia/windows-tardio.sinal" ] && [ "$espera" -lt 600 ]; do
                    sleep 0.1
                    espera=$((espera + 1))
                done
                echo tardio > "$base_tardia/repo/entrega/$FALSO_WINDOWS_TARDIO"
                : > "$base_tardia/windows-tardio.feito"
            ) < /dev/null > /dev/null 2>&1 &
        fi
        python3 -c 'import base64, io, sys, zipfile
memoria = io.BytesIO()
with zipfile.ZipFile(memoria, "w") as pacote:
    pacote.writestr("SEELE_%s_x64-instalador.exe" % sys.argv[1], "instalador de mentira")
    if sys.argv[2] != "1":
        pacote.writestr("SEELE_%s_x64-portatil.tar.gz" % sys.argv[1], "portatil de mentira")
    # `FALSO_WINDOWS_ARQUIVOS`: o que mais o Windows devolve (nomes com `%s`
    # no lugar da versão), como o zip da CLI ou um arquivo esquecido lá.
    for molde in sys.argv[3].split():
        pacote.writestr(molde % sys.argv[1], "de mentira")
sys.stdout.write(base64.b64encode(memoria.getvalue()).decode())' "${FALSO_VERSAO:-1.2.3}" "${FALSO_SEM_PORTATIL:-0}" "${FALSO_WINDOWS_ARQUIVOS:-}"
        exit 0
        ;;
esac

printf 'repositorio=%s\r\n' "${FALSO_SSH_REPO:-presente}"
printf 'script=presente\r\n'
printf 'git=presente\r\n'
printf 'cargo=%s\r\n' "${FALSO_SSH_CARGO:-presente}"
printf 'head=%s\r\n' "${FALSO_SSH_HEAD:-nenhum}"
printf 'sujo=%s\r\n' "${FALSO_SSH_SUJO:-nao}"
printf 'restos=%s\r\n' "${FALSO_SSH_RESTOS:-0}"
"#,
            true,
        );
        // O dublê do `caffeinate` anota o pedido e sai. Ele existe em todo
        // sistema, e não só no Mac, para que a pergunta «o script pede para a
        // máquina não dormir?» tenha a mesma resposta no Windows e no Linux — e
        // para que nenhum teste segure o sono do Mac de verdade.
        escrever(
            &base.join("ferramentas/caffeinate"),
            r#"#!/bin/sh
printf 'caffeinate %s\n' "$*" >> "$SEELE_TESTE_DIARIO"
"#,
            true,
        );
        // O dublê do `curl` guarda o corpo de cada envio: é assim que se lê o
        // que o script diria a quem baixar, sem publicar nada.
        escrever(
            &base.join("ferramentas/curl"),
            &r#"#!/bin/sh
cat > /dev/null 2>&1
url=
saida=
cabecalhos=
origem=
escrever_url=nao
anterior=
for argumento in "$@"; do
    case "$anterior" in
        --output) saida="$argumento" ;;
        --dump-header) cabecalhos="$argumento" ;;
        -H) case "$argumento" in Origin:*) origem="${argumento#Origin: }" ;; esac ;;
        --write-out) escrever_url=sim ;;
    esac
    case "$argumento" in
        https://*|http://127.0.0.1*) url="$argumento" ;;
        # O corpo é lido uma vez só: no envio ele chega por um tubo
        # (`@/dev/fd/N`, quarta validação do Snake), que não se relê.
        @*) corpo_lido="$(dirname "$0")/../corpo-lido.$$"
            cat "${argumento#@}" > "$corpo_lido"
            cat "$corpo_lido" >> "$SEELE_TESTE_CORPOS" ;;
    esac
    anterior="$argumento"
done
printf 'curl %s\n' "$url" >> "$SEELE_TESTE_DIARIO"

# Uma escrita em entrega/ no intervalo entre a última conferência e o envio
# (a busca do latest.json publicado é o primeiro passo desse intervalo).
# `FALSO_ESCRITA_TARDIA` é outro processo escrevendo ali agora;
# `FALSO_WINDOWS_TARDIO` libera a transferência atrasada do Windows (ver o
# dublê do `ssh`) e espera que ela termine.
# `FALSO_TROCA_EM` (terceira validação do Snake): num intervalo do envio, o
# aprovado `FALSO_TROCA_ALVO` muda em `FALSO_TROCA_ONDE` (`entrega`, ou a cópia
# privada do publicador, que exige `TMPDIR` dentro da bancada) do jeito
# `FALSO_TROCA_COMO` (`bytes`, `remove`, `ilegivel` ou `link`). Os intervalos:
# `antes-das-somas` (a busca do latest.json da primeira casa),
# `depois-das-somas` (a criação do primeiro rascunho), `entre-casas` (a busca
# do latest.json da segunda casa) e `depois-das-somas-2` (a criação do segundo
# rascunho). `vazio` esvazia o arquivo (quarta validação).
base_troca=$(dirname "$0")/..
case "$url" in
    */releases/latest/download/latest.json) momento_troca=latest ;;
    */releases) momento_troca=criacao ;;
    *) momento_troca= ;;
esac
if [ -n "${FALSO_TROCA_EM:-}" ] && [ -n "$momento_troca" ]; then
    echo x >> "$base_troca/troca.$momento_troca"
    vez=$(wc -l < "$base_troca/troca.$momento_troca" | tr -d ' ')
    case "$FALSO_TROCA_EM $momento_troca $vez" in
        "antes-das-somas latest 1" | "depois-das-somas criacao 1" | "entre-casas latest 2" | "depois-das-somas-2 criacao 2")
            if [ "${FALSO_TROCA_ONDE:-entrega}" = copia ]; then
                alvo_troca=$(ls -d "$base_troca"/tmp/seele-publicar.*/aprovados 2>/dev/null | head -n 1)/$FALSO_TROCA_ALVO
            else
                alvo_troca="$base_troca/repo/entrega/$FALSO_TROCA_ALVO"
            fi
            chmod u+w "$alvo_troca" 2>/dev/null
            case "${FALSO_TROCA_COMO:-bytes}" in
                bytes) printf 'bytes trocados depois da conferência\n' > "$alvo_troca" ;;
                remove) rm -f "$alvo_troca" ;;
                vazio) : > "$alvo_troca" ;;
                ilegivel) chmod 000 "$alvo_troca" ;;
                link) mkdir -p "$base_troca/de-fora"; echo de-fora > "$base_troca/de-fora/alvo"
                    rm -f "$alvo_troca"; ln -s "$base_troca/de-fora/alvo" "$alvo_troca" ;;
            esac
            echo "$alvo_troca" >> "$base_troca/troca.feita"
            ;;
    esac
fi
# Os bytes que cada anexo levou, por casa, em `recebidos/<dono>_<repo>/<nome>`.
case "$url" in
    */assets\?name=*)
        casa_recebida=$(printf '%s' "$url" | sed -n 's|.*/repos/\([^/]*\)/\([^/]*\)/releases/.*|\1_\2|p')
        nome_recebido=${url##*name=}
        mkdir -p "$base_troca/recebidos/$casa_recebida"
        [ -z "${corpo_lido:-}" ] || cp "$corpo_lido" "$base_troca/recebidos/$casa_recebida/$nome_recebido"
        ;;
esac
case "$url" in
    */releases/latest/download/latest.json)
        base_tardia=$(dirname "$0")/..
        [ -z "${FALSO_ESCRITA_TARDIA:-}" ] || echo tardio > "$base_tardia/repo/entrega/$FALSO_ESCRITA_TARDIA"
        if [ -n "${FALSO_WINDOWS_TARDIO:-}" ]; then
            : > "$base_tardia/windows-tardio.sinal"
            espera=0
            while [ ! -f "$base_tardia/windows-tardio.feito" ] && [ "$espera" -lt 100 ]; do
                sleep 0.1
                espera=$((espera + 1))
            done
        fi
        ;;
esac

# O domínio novo (o preflight de ativação e o sinal do ponto). Cada nome
# responde o que ele é, e o `FALSO_ATIVACAO`/`FALSO_SINAL` trocam por outra
# coisa com 200, que é o defeito que um código de status não vê.
pagina=
case "$url" in
    https://@ORIGEM@/) pagina='<main id="tela-boot"></main>'
        [ "${FALSO_ATIVACAO:-ok}" = spa ] && pagina='<title>SEELE · Voz, tela e mensagens em grupo</title>' ;;
    https://get.seele.sh/) pagina='<title>SEELE · Voz, tela e mensagens em grupo</title>' ;;
    https://docs.seele.sh/) pagina='<title>Começar · Documentação do SEELE</title>' ;;
    https://mods.seele.sh/) pagina='<title>SEELE MODS: o catálogo de mods da comunidade</title>' ;;
    https://mods.seele.sh/*) pagina='bytes de mentira' ;;
    */sinal/1)
        corpo='SEELE-SINAL/1 NINGUEM'
        [ "${FALSO_SINAL:-ok}" = spa ] && corpo='<!doctype html><title>SEELE</title>'
        permitida=
        if [ "$origem" = https://@ORIGEM@ ] || [ "${FALSO_SINAL:-ok}" = cors-aberto ]; then permitida="$origem"; fi
        [ "${FALSO_SINAL:-ok}" = sem-cors ] && permitida=
        codigo=200
        [ "${FALSO_SINAL:-ok}" = redireciona ] && codigo=301
        [ "$escrever_url" = sim ] && printf '%s' "$codigo"
        { printf 'HTTP/1.1 %s X\r\n' "$codigo"; [ -n "$permitida" ] && printf 'Access-Control-Allow-Origin: %s\r\n' "$permitida"; printf '\r\n'; } > "$cabecalhos"
        printf '%s' "$corpo" > "$saida"
        exit 0
        ;;
esac
if [ -n "$pagina" ]; then
    printf '%s\n' "$pagina" > "$saida"
    [ "$escrever_url" = sim ] && printf '200 %s' "$url"
    exit 0
fi

if [ "${FALSO_TOKEN:-bom}" != bom ]; then
    printf '{"message":"Bad credentials"}\n401'
    exit 0
fi

case "$url" in
    */user) printf '{"login":"quem-testa"}\n200' ;;
    */assets*) printf '{"state":"uploaded"}\n201' ;;
    */releases) printf '{"id":42,"html_url":"https://exemplo/releases/untagged"}\n201' ;;
    */releases\?*) printf '%s\n200' "${FALSO_RELEASES:-[]}" ;;
    */commits/*) printf '{}\n%s' "${FALSO_COMMIT:-200}" ;;
    *) printf '{"permissions":{"push":%s}}\n200' "${FALSO_PUSH:-true}" ;;
esac
"#.replace("@ORIGEM@", ORIGEM_DE_MENTIRA),
            true,
        );

        // Um commit, para que a árvore esteja limpa e haja HEAD a apontar.
        let git = |argumentos: &[&str]| {
            let saida = Command::new("git")
                .arg("-C")
                .arg(&repo)
                .args(argumentos)
                .output()
                .expect("o git tem que executar");
            assert!(
                saida.status.success(),
                "git {argumentos:?} falhou:\n{}",
                String::from_utf8_lossy(&saida.stderr)
            );
            String::from_utf8_lossy(&saida.stdout).trim().to_owned()
        };
        git(&["init", "-q"]);
        git(&["add", "-A"]);
        git(&[
            "-c",
            "user.email=bancada@seele",
            "-c",
            "user.name=bancada",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-q",
            "-m",
            "a bancada",
        ]);
        // Um remoto de verdade, num diretório nu ao lado: sem ele o script não
        // tem como conferir se o commit já saiu daqui, e o caminho do empurrão
        // automático ficaria sem bancada.
        let origem = base.join("origem.git");
        let nu = Command::new("git")
            .args(["init", "--bare", "-q"])
            .arg(&origem)
            .output()
            .expect("o git tem que executar");
        assert!(
            nu.status.success(),
            "o remoto de mentira tem que ser criável"
        );
        git(&["remote", "add", "origin", &origem.display().to_string()]);
        git(&["push", "-q", "origin", "HEAD"]);

        let commit = git(&["rev-parse", "HEAD"]);

        Bancada {
            base,
            repo,
            diario,
            corpos,
            commit,
        }
    }

    /// Um comando de `git` no repositório da bancada, com a identidade que o
    /// `commit` pede e sem assinatura. Devolve a saída padrão sem a quebra do fim.
    fn git(&self, argumentos: &[&str]) -> String {
        let saida = Command::new("git")
            .arg("-C")
            .arg(&self.repo)
            .args([
                "-c",
                "user.email=bancada@seele",
                "-c",
                "user.name=bancada",
                "-c",
                "commit.gpgsign=false",
                "-c",
                "tag.gpgsign=false",
            ])
            .args(argumentos)
            .output()
            .expect("o git tem que executar");
        assert!(
            saida.status.success(),
            "git {argumentos:?} falhou:\n{}",
            String::from_utf8_lossy(&saida.stderr)
        );
        String::from_utf8_lossy(&saida.stdout).trim().to_owned()
    }

    /// Põe na frente do `PATH` do script um `git` que repassa tudo ao de
    /// verdade, menos as chamadas que levam o argumento `falha`: a partir da
    /// `(deixa_passar + 1)`-ésima, elas saem com 128 e uma frase no erro, como
    /// um repositório que o git não consegue ler.
    ///
    /// A configuração mora em arquivos ao lado do dublê, e não no ambiente, para
    /// que `rodar` continue com a mesma assinatura. O argumento é casado inteiro:
    /// `--list` só pega o `git tag --list`, e `--format=%s` só pega o `git log`
    /// que classifica os assuntos, e não o que lista os commits.
    fn git_que_falha(&self, falha: &str, deixa_passar: usize) {
        // Com o sufixo do sistema: no Windows o arquivo é `git.exe`, e procurar
        // `git` não achava nada num `PATH` que tinha o git — quatro testes
        // morriam aqui, antes de rodar o que vieram provar (CI de 12/11/2026).
        let nome = format!("git{}", std::env::consts::EXE_SUFFIX);
        let caminho = std::env::var_os("PATH").unwrap_or_default();
        let de_verdade = std::env::split_paths(&caminho)
            .map(|pasta| pasta.join(&nome))
            .find(|git| git.is_file())
            .unwrap_or_else(|| {
                panic!(
                    "o git de verdade tem que estar no PATH: procurei «{nome}» em {}",
                    caminho.to_string_lossy()
                )
            });
        let ferramentas = self.base.join("ferramentas");
        escrever(&ferramentas.join("git.falha"), falha, false);
        escrever(
            &ferramentas.join("git.deixa"),
            &deixa_passar.to_string(),
            false,
        );
        escrever(&ferramentas.join("git.contador"), "", false);
        escrever(
            &ferramentas.join("git"),
            &format!(
                r#"#!/bin/sh
aqui=$(dirname "$0")
falha=$(cat "$aqui/git.falha")
case " $* " in
    *" $falha "*)
        echo x >> "$aqui/git.contador"
        vezes=$(wc -l < "$aqui/git.contador" | tr -d ' ')
        if [ "$vezes" -gt "$(cat "$aqui/git.deixa")" ]; then
            echo "fatal: o git de mentira falhou em $falha" >&2
            exit 128
        fi
        ;;
esac
exec "{}" "$@"
"#,
                de_verdade.display()
            ),
            true,
        );
    }

    fn rodar(&self, argumentos: &[&str], ambiente: &[(&str, &str)]) -> Saida {
        let caminho_antigo = std::env::var("PATH").unwrap_or_default();
        let mut comando = Command::new(interpretador());
        comando
            .arg(self.repo.join("empacotar/publicar.sh"))
            .args(argumentos)
            .current_dir(&self.base)
            .env(
                "PATH",
                format!(
                    "{}:{caminho_antigo}",
                    self.base.join("ferramentas").display()
                ),
            )
            .env("SEELE_TESTE_DIARIO", &self.diario)
            .env("SEELE_TESTE_CORPOS", &self.corpos)
            .env("SEELE_GITHUB_TOKEN", "token-de-mentira")
            .env("SEELE_WINDOWS_SSH", "empacotador@windows")
            .env("SEELE_WINDOWS_REPO", "C:\\SEELE")
            .env("TAURI_SIGNING_PRIVATE_KEY", "uma-chave-de-mentira")
            .env("FALSO_SSH_HEAD", &self.commit)
            .env_remove("GITHUB_TOKEN")
            .env_remove("GH_TOKEN")
            .env_remove("TAURI_SIGNING_PRIVATE_KEY_PASSWORD")
            // O destino do Docker de quem roda os testes não decide nada aqui:
            // o dublê responde o contexto, e cada teste que quer outro o pede.
            .env_remove("DOCKER_HOST")
            .env_remove("DOCKER_CONTEXT")
            // O certificado fixado do Android, idem.
            .env_remove("SEELE_ANDROID_CERTIFICADO_SHA256")
            // Quem publica pode tê-la exportada (o publicar-2.0.0.zsh exporta), e
            // ela muda a linha da bateria: cada teste que a quer, a pede.
            .env_remove("SEELE_BATERIA_SEM_WINDOWS")
            // O mesmo com a assinatura do Mac (o publicar-2.0.7-assinatura-oficial.zsh
            // as exporta). Publicar o macOS exige a escolha explícita
            // (`exigir_escolha_do_mac`); a bancada escolhe `local`, como faria
            // quem publica um Mac não oficial de propósito. Os testes da
            // escolha a tiram (valor vazio) ou a trocam.
            .env("SEELE_MAC_ASSINATURA", "local")
            .env_remove("APPLE_SIGNING_IDENTITY")
            .env_remove("SEELE_MAC_TIME")
            .env_remove("SEELE_MAC_PERFIL_NOTARIZACAO");
        for (chave, valor) in ambiente {
            if valor.is_empty() {
                comando.env_remove(chave);
            } else if *valor == VARIAVEL_VAZIA {
                comando.env(chave, "");
            } else {
                comando.env(chave, valor);
            }
        }
        let saida = comando.output().expect("o orquestrador tem que executar");
        Saida {
            estado: saida.status.code().unwrap_or(-1),
            texto: format!(
                "{}{}",
                String::from_utf8_lossy(&saida.stdout),
                String::from_utf8_lossy(&saida.stderr)
            ),
            diario: std::fs::read_to_string(&self.diario).unwrap_or_default(),
            corpos: std::fs::read_to_string(&self.corpos).unwrap_or_default(),
        }
    }
}

impl Drop for Bancada {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

#[test]
fn com_tudo_no_lugar_as_conferencias_passam_sem_compilar_nada() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(&["1.2.3", "--conferir"], &[]);

    assert_eq!(
        saida.estado, 0,
        "com tudo no lugar as conferências têm que passar:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("tudo conferido"),
        "faltou o veredito das conferências:\n{}",
        saida.texto
    );
    assert!(
        saida.nada_foi_empacotado(),
        "--conferir compilou alguma coisa:\n{}",
        saida.diario
    );
    // As três respostas caras foram consultadas, e é isso que dá direito a
    // dizer «pode ir». Uma conferência que não pergunta não confere.
    assert!(saida.diario.contains("docker"), "não perguntou ao Docker");
    assert!(saida.diario.contains("ssh"), "não perguntou ao Windows");
    assert!(saida.diario.contains("curl"), "não perguntou ao GitHub");
}

/// O aviso dos assuntos que o resumo não classifica sai nas conferências.
///
/// Ele morava só dentro de `notas_das_mudancas`, chamada depois da bateria, dos
/// três builds e do «--- publicando ---»: quem publica lia o aviso horas depois
/// de começar, e o `--conferir`, que existe para dizer em segundos se vale a
/// pena, saía sem nunca classificar. E o conselho do aviso («conte em
/// `empacotar/notas/<versão>.md`») não se segue depois de começar sem abortar,
/// porque `conferir_arvore` exige `empacotar/` limpo.
///
/// A ordem não se prova pela posição no texto, porque `Saida.texto` é a saída
/// padrão seguida do erro. A prova é o aviso aparecer num `--conferir`, que
/// nunca chega à bateria — e o diário sem nenhum `cargo test` diz que não chegou.
#[test]
fn o_conferir_avisa_dos_assuntos_sem_classe_sem_chegar_a_bateria() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    // A bancada faz um commit só, sem tag: a faixa seria vazia. Uma tag na
    // versão de antes e dois commits depois dela fazem a faixa de `1.2.3`.
    //
    // O assunto do commit **não** repete a frase que a asserção procura: um
    // assunto que dissesse «não diz pelo prefixo» a faria casar com o próprio
    // dado de entrada, se o script o ecoasse, e o teste passaria sem o aviso.
    bancada.git(&["tag", "v1.2.2"]);
    bancada.git(&[
        "commit",
        "-q",
        "--allow-empty",
        "-m",
        "arruma a fila do servidor",
    ]);
    bancada.git(&[
        "commit",
        "-q",
        "--allow-empty",
        "-m",
        "feat(telepatia): o servidor adivinha",
    ]);
    // O Windows de mentira responde com a cabeça que lhe mandarem; ela mudou.
    let cabeca = bancada.git(&["rev-parse", "HEAD"]);
    let saida = bancada.rodar(&["1.2.3", "--conferir"], &[("FALSO_SSH_HEAD", &cabeca)]);

    assert_eq!(
        saida.estado, 0,
        "com tudo no lugar as conferências têm que passar, avisos à parte:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("tudo conferido"),
        "faltou o veredito das conferências:\n{}",
        saida.texto
    );
    assert!(
        !saida.diario.contains("cargo test"),
        "o --conferir chegou à bateria, e a prova abaixo não prova mais nada:\n{}",
        saida.diario
    );
    assert!(
        saida
            .texto
            .contains("1 assunto desta faixa não diz pelo prefixo se muda o produto"),
        "o --conferir não avisou do assunto sem prefixo da faixa: quem publica só ficaria \
         sabendo depois da bateria e dos builds, quando o conselho do aviso (contar em \
         `empacotar/notas/`) já não se segue sem abortar:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("«telepatia» é um escopo que a tabela"),
        "o --conferir não avisou do escopo que a tabela não conhece:\n{}",
        saida.texto
    );
}

/// Põe `empacotar/notas/<versão>.md` na bancada, com commit, e devolve a cabeça
/// nova, que o Windows de mentira precisa conhecer.
fn com_notas(bancada: &Bancada, versao: &str, texto: &str) -> String {
    escrever(
        &bancada.repo.join(format!("empacotar/notas/{versao}.md")),
        texto,
        false,
    );
    bancada.git(&["add", "empacotar/notas"]);
    bancada.git(&["commit", "-q", "-m", "docs: as notas da versão"]);
    bancada.git(&["rev-parse", "HEAD"])
}

/// Uma nota que espera uma condição não sai antes dela.
///
/// O comentário HTML some na página do GitHub, e quem publica sem abrir o
/// arquivo não o vê: um aviso que não impede é o «existir não é funcionar». Foi
/// o caso das notas da 0.15.2, que afirmam uma impressão digital que só o passo
/// 4 da medida de ponta a ponta prova.
///
/// A recusa vem antes de qualquer pergunta com efeito: o `limpar_entrega`
/// apaga, e o `conferir_windows` leva o Windows a outro commit. O diário sem
/// `ssh`, `docker` nem `curl` é a prova.
#[test]
fn uma_nota_com_condicao_pendente_para_a_publicacao_antes_de_qualquer_pergunta() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let cabeca = com_notas(
        &bancada,
        "1.2.3",
        "> ### O que muda\n>\n<!-- CONDIÇÃO: o passo 4 da medida passa -->\n\
         > A impressão digital é a mesma.\n",
    );
    let saida = bancada.rodar(&["1.2.3", "--conferir"], &[("FALSO_SSH_HEAD", &cabeca)]);

    assert_ne!(
        saida.estado, 0,
        "as notas esperam uma condição e as conferências passaram:\n{}",
        saida.texto
    );
    assert!(
        !saida.texto.contains("tudo conferido"),
        "com uma condição pendente, as conferências deram o veredito:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("empacotar/notas/1.2.3.md")
            && saida.texto.contains("linha 3: o passo 4 da medida passa"),
        "a recusa não diz qual condição falta e onde ela está no arquivo:\n{}",
        saida.texto
    );
    for pergunta in ["ssh", "docker", "curl"] {
        assert!(
            !saida.diario.contains(pergunta),
            "a recusa veio depois de perguntar ao «{pergunta}», que é uma conferência \
             com efeito ou cara:\n{}",
            saida.diario
        );
    }
}

/// O marcador vale também partido em linhas, e em minúsculas.
///
/// Foi como o primeiro comentário de condição deste repositório nasceu: o `<!--`
/// sozinho numa linha e a palavra na seguinte. Um marcador que só valesse na
/// forma exata deixaria passar calado justamente esse.
#[test]
fn a_condicao_partida_em_linhas_tambem_para_a_publicacao() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let cabeca = com_notas(
        &bancada,
        "1.2.3",
        "> ### O que muda\n\n<!--\n  condição: a medida no Windows\n  termina\n-->\n\
         > Texto.\n",
    );
    let saida = bancada.rodar(&["1.2.3", "--conferir"], &[("FALSO_SSH_HEAD", &cabeca)]);

    assert_ne!(
        saida.estado, 0,
        "a condição partida em linhas passou pelas conferências:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("linha 4: a medida no Windows termina"),
        "a recusa não diz a condição partida em linhas, nem a linha onde ela está:\n{}",
        saida.texto
    );
}

/// Um comentário qualquer, e a palavra no texto, não param nada.
///
/// O marcador é o comentário que **começa** pela condição, e não a palavra: «A
/// CONDIÇÃO: DO SERVIDOR» num título, ou um lembrete em comentário, são texto.
#[test]
fn um_comentario_qualquer_e_a_palavra_no_texto_nao_param_a_publicacao() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let cabeca = com_notas(
        &bancada,
        "1.2.3",
        "<!-- um lembrete para quem edita -->\n> ### A CONDIÇÃO: DO SERVIDOR\n>\n\
         > A condição: a sala abre.\n",
    );
    let saida = bancada.rodar(&["1.2.3", "--conferir"], &[("FALSO_SSH_HEAD", &cabeca)]);

    assert_eq!(
        saida.estado, 0,
        "notas sem condição pendente foram recusadas:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("tudo conferido"),
        "faltou o veredito das conferências:\n{}",
        saida.texto
    );
}

/// O git que falha não vira «primeira versão publicada».
///
/// `faixa_da_versao` lia as tags numa substituição de comando dentro de um
/// pipe, e o status do `git tag` se perdia: sem tags, o `--conferir` dizia que
/// esta é a primeira versão e que não havia o que classificar. Uma falha que o
/// script não conta volta como pergunta de quem publica, dias depois.
#[test]
fn o_conferir_para_dizendo_quando_o_git_nao_lista_as_tags() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    bancada.git(&["tag", "v1.2.2"]);
    bancada.git_que_falha("--list", 0);

    let saida = bancada.rodar(&["1.2.3", "--conferir"], &[]);

    assert_ne!(
        saida.estado, 0,
        "o git não listou as tags e o --conferir passou: quem publica ficaria sem saber que a \
         faixa da versão não foi lida:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("não consegui listar as tags"),
        "o --conferir parou sem dizer que o git não listou as tags:\n{}",
        saida.texto
    );
    assert!(
        !saida.texto.contains("primeira versão publicada")
            && !saida.texto.contains("tudo conferido"),
        "o git não listou as tags e o --conferir disse que esta é a primeira versão, ou que \
         está tudo conferido:\n{}",
        saida.texto
    );
}

/// O mesmo, para o `git log` da faixa: o status do `git` se perdia no pipe, o
/// status do pipe era o do `notas_das_mudancas`, e o passo dizia
/// «classificadas» sem ter lido um commit.
#[test]
fn o_conferir_para_dizendo_quando_o_git_nao_le_os_commits_da_faixa() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    bancada.git(&["tag", "v1.2.2"]);
    bancada.git(&[
        "commit",
        "-q",
        "--allow-empty",
        "-m",
        "arruma a fila do servidor",
    ]);
    let cabeca = bancada.git(&["rev-parse", "HEAD"]);
    bancada.git_que_falha("--format=%s", 0);

    let saida = bancada.rodar(&["1.2.3", "--conferir"], &[("FALSO_SSH_HEAD", &cabeca)]);

    assert_ne!(
        saida.estado, 0,
        "o git não leu os commits da faixa e o --conferir passou:\n{}",
        saida.texto
    );
    assert!(
        saida
            .texto
            .contains("não consegui ler os commits de v1.2.2..HEAD"),
        "o --conferir parou sem dizer que o git não leu os commits da faixa:\n{}",
        saida.texto
    );
    assert!(
        !saida.texto.contains("classificadas") && !saida.texto.contains("tudo conferido"),
        "o git não leu os commits e o --conferir disse que os classificou, ou que está tudo \
         conferido:\n{}",
        saida.texto
    );
}

/// No fim, onde o corpo do release é montado, a falha do git é dita, e a
/// publicação segue: as conferências já leram as tags e os commits uma vez, e
/// um segundo erro no mesmo script é raro demais para abortar horas de build.
/// O que não pode é o corpo sair afirmando uma coisa que o script não leu.
#[test]
fn o_corpo_do_release_avisa_quando_o_git_nao_lista_as_tags_na_hora_de_montar() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    bancada.git(&["tag", "v1.2.2"]);
    // A primeira chamada, a das conferências, passa; a do corpo falha.
    bancada.git_que_falha("--list", 1);

    let saida = bancada.rodar(&["1.2.3", "--sem-bateria"], &[]);

    assert!(
        saida
            .texto
            .contains("não consegui listar as tags de novo ao montar o corpo do release"),
        "o git não listou as tags ao montar o corpo do release, e o script não disse: o corpo \
         sairia afirmando que esta é a primeira versão sem que nada avisasse quem publica:\n{}",
        saida.texto
    );
}

#[test]
fn o_corpo_do_release_avisa_quando_o_git_nao_le_os_commits_na_hora_de_montar() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    bancada.git(&["tag", "v1.2.2"]);
    bancada.git(&[
        "commit",
        "-q",
        "--allow-empty",
        "-m",
        "arruma a fila do servidor",
    ]);
    let cabeca = bancada.git(&["rev-parse", "HEAD"]);
    // A primeira chamada, a das conferências, passa; a do corpo falha.
    bancada.git_que_falha("--format=%s", 1);

    let saida = bancada.rodar(&["1.2.3", "--sem-bateria"], &[("FALSO_SSH_HEAD", &cabeca)]);

    assert!(
        saida
            .texto
            .contains("não consegui ler os commits de v1.2.2..HEAD ao montar o corpo do release"),
        "o git não leu os commits ao montar o corpo do release, e o script não disse: a seção \
         de mudanças sairia dizendo que não há nenhuma:\n{}",
        saida.texto
    );
    // O corpo vai ao GitHub em JSON, e `json.dump` escapa o que não é ASCII:
    // por isso os pedaços abaixo são os ASCII das frases («As mudan…», «nenhuma
    // mudan…»). O primeiro prova que o corpo chegou até aqui e está sendo lido;
    // o segundo, que ele não afirma o que o script não leu.
    assert!(
        saida.corpos.contains("As mudan"),
        "o corpo do release não chegou ao dublê do GitHub, e a asserção abaixo não prova \
         nada:\n{}\n{}",
        saida.corpos,
        saida.texto
    );
    assert!(
        !saida.corpos.contains("nenhuma mudan"),
        "o git não leu os commits e o corpo do release afirmou que a versão não traz nenhuma \
         mudança de produto:\n{}",
        saida.corpos
    );
}

#[test]
fn a_versao_invalida_morre_antes_de_qualquer_pergunta_cara() {
    // A conferência mais barata é a primeira. `0.1.2-rc1` compila duas horas e
    // é recusado pelo empacotador no último passo — este script o recusa no
    // primeiro.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(&["0.1.2-rc1"], &[]);

    assert_eq!(
        saida.estado, 1,
        "versão inválida tem que reprovar:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("não serve para o instalador"),
        "a mensagem tem que dizer o que há de errado com a versão:\n{}",
        saida.texto
    );
    assert!(
        saida.diario.is_empty(),
        "com a versão errada não se pergunta nada a ninguém:\n{}",
        saida.diario
    );
}

#[test]
fn a_arvore_suja_impede_o_empacotamento() {
    // Os empacotadores gravam a versão no `tauri.conf.json` e a devolvem ao
    // sair. Começar sujo é perder a única forma de distinguir resto do script de
    // trabalho de quem estava editando — e foi assim que a versão de um release
    // vazou para um commit.
    // Duas metades, e a segunda é a que a primeira versão deste guarda não tinha.
    //
    // Sujeira **fora** desses caminhos não confunde ninguém, e barrá-la parou o
    // dono na primeira execução por causa de um documento que vive editado — com
    // o script sugerindo `git stash` num arquivo dele. O escopo certo é o que a
    // própria mensagem sempre disse: o que estes scripts reescrevem.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    escrever(
        &bancada.repo.join("um-rascunho.txt"),
        "meu trabalho\n",
        false,
    );
    // `--conferir` porque a pergunta aqui é só «isto barra?». Deixar a execução
    // seguir empacotaria na bancada e sujaria a segunda metade do teste.
    let livre = bancada.rodar(&["1.2.3", "--conferir"], &[]);
    assert!(
        !livre.texto.contains("não commitado"),
        "sujeira fora do que o empacotamento escreve barrou o empacotamento:\n{}",
        livre.texto
    );

    // E agora onde importa.
    escrever(
        &bancada.repo.join("empacotar/rascunho.sh"),
        "# meio de um conserto\n",
        false,
    );
    let saida = bancada.rodar(&["1.2.3", "--sem-bateria"], &[]);

    assert_eq!(
        saida.estado, 1,
        "sujeira no que o empacotamento escreve tem que reprovar:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("não commitado"),
        "a mensagem tem que dizer o que está sujo:\n{}",
        saida.texto
    );
    assert!(saida.nada_foi_empacotado(), "compilou com a árvore suja");
    // E o trabalho de quem estava editando continua lá: o script não desfaz
    // nada antes de ter mexido em alguma coisa.
    assert!(
        bancada.repo.join("um-rascunho.txt").exists(),
        "o script apagou trabalho que não era dele"
    );
}

#[test]
fn o_docker_fora_do_ar_reprova_antes_da_primeira_compilacao() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(&["1.2.3", "--sem-bateria"], &[("FALSO_DOCKER", "caido")]);

    assert_eq!(
        saida.estado, 1,
        "Docker caído tem que reprovar:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("não responde"),
        "a mensagem tem que dizer que o daemon não está no ar:\n{}",
        saida.texto
    );
    assert!(saida.nada_foi_empacotado(), "compilou com o Docker caído");
}

#[test]
fn o_windows_inalcancavel_reprova_antes_do_linux_emulado() {
    // O teste que dá razão a este script existir. Sem ele, a descoberta de que
    // o Windows não atende chega depois de noventa minutos de Linux emulado.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(&["1.2.3", "--sem-bateria"], &[("FALSO_SSH", "recusa")]);

    assert_eq!(
        saida.estado, 1,
        "Windows fora do ar tem que reprovar:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("OpenSSH Server"),
        "a mensagem tem que apontar o recurso que costuma estar desligado:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("administrators_authorized_keys"),
        "a pegadinha da chave de administrador precisa estar na mensagem:\n{}",
        saida.texto
    );
    assert!(
        saida.nada_foi_empacotado(),
        "gastou compilação para descobrir que o Windows não atende:\n{}",
        saida.diario
    );
}

#[test]
fn o_windows_noutro_commit_e_levado_ao_commit_certo() {
    // Antes disto o script parava e mandava rodar `fetch` e `checkout` à mão na
    // outra máquina. Era o passo manual mais caro dos quatro, porque acontecia
    // depois de o SSH já estar de pé — quem publicava descobria que precisava
    // ir até lá tendo tudo pronto para não ir.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(
        &["1.2.3", "--sem-bateria"],
        &[
            ("FALSO_SSH_HEAD", "0000000000000000000000000000000000000000"),
            ("FALSO_SSH_HEAD_DEPOIS", &bancada.commit.clone()),
        ],
    );

    assert!(
        saida.texto.contains("levando") || saida.texto.contains("commit"),
        "o script tem que dizer que está levando a outra máquina ao commit:\n{}",
        saida.texto
    );
    assert!(
        !saida.texto.contains("noutro commit"),
        "divergência que o próprio script resolve não é motivo de parada:\n{}",
        saida.texto
    );
}

#[test]
fn o_windows_que_nao_chega_ao_commit_nao_compila_nada() {
    // O outro lado da mesma moeda: se a troca não pegar — remoto fora do ar,
    // `checkout` recusado, disco cheio —, o script tem de parar. Três pacotes de
    // códigos diferentes são três releases com o mesmo número, e isso não
    // deixou de valer só porque agora a reconciliação é automática.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(
        &["1.2.3", "--sem-bateria"],
        &[("FALSO_SSH_HEAD", "0000000000000000000000000000000000000000")],
    );

    assert_eq!(
        saida.estado, 1,
        "commit que não convergiu tem que reprovar:\n{}",
        saida.texto
    );
    assert!(
        saida.nada_foi_empacotado(),
        "compilou com os lados divergentes"
    );
}

#[test]
fn a_chave_pela_metade_reprova_e_sem_assinatura_libera() {
    // Sem a chave não há `latest.json`, e um release sem manifesto deixa todo
    // mundo sem atualização até o seguinte — sem que quem o montou saiba. Ou se
    // tem a chave, ou se diz por escrito que não se quer o botão de atualizar.
    let Some(bancada) = Bancada::nova() else {
        return;
    };

    let saida = bancada.rodar(
        &["1.2.3", "--sem-bateria"],
        &[("TAURI_SIGNING_PRIVATE_KEY", "")],
    );
    assert_eq!(
        saida.estado, 1,
        "meia chave tem que reprovar:\n{}",
        saida.texto
    );
    assert!(
        saida
            .texto
            .contains("chave **privada** não está no ambiente"),
        "a mensagem tem que dizer **qual** metade falta:\n{}",
        saida.texto
    );
    assert!(saida.nada_foi_empacotado(), "compilou sem poder assinar");

    let saida = bancada.rodar(
        &["1.2.3", "--conferir", "--sem-assinatura"],
        &[("TAURI_SIGNING_PRIVATE_KEY", "")],
    );
    assert_eq!(
        saida.estado, 0,
        "--sem-assinatura é a saída escrita para quem aceita o custo:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("ninguém atualiza a partir dele"),
        "o custo de seguir sem assinar tem que estar dito na tela:\n{}",
        saida.texto
    );
}

#[test]
fn o_token_recusado_reprova_antes_de_compilar() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(&["1.2.3", "--sem-bateria"], &[("FALSO_TOKEN", "vencido")]);

    assert_eq!(
        saida.estado, 1,
        "token recusado tem que reprovar:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("não aceitou o token"),
        "a mensagem tem que dizer que a autenticação falhou:\n{}",
        saida.texto
    );
    assert!(
        saida.nada_foi_empacotado(),
        "compilou duas horas para descobrir no fim que não pode publicar"
    );
}

#[test]
fn um_token_sem_escrita_reprova() {
    // Ler o repositório e criar release são permissões diferentes, e a segunda é
    // a que só se descobre na hora de publicar.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(&["1.2.3", "--sem-bateria"], &[("FALSO_PUSH", "false")]);

    assert_eq!(
        saida.estado, 1,
        "token sem escrita tem que reprovar:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("não pode escrever"),
        "a mensagem tem que separar «enxerga» de «pode escrever»:\n{}",
        saida.texto
    );
}

#[test]
fn um_release_ja_publicado_nao_e_substituido() {
    // A mesma regra do release.yml: rascunho se substitui sem cerimônia,
    // publicado é decisão que uma pessoa tomou.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(
        &["1.2.3", "--sem-bateria"],
        &[(
            "FALSO_RELEASES",
            "[{\"id\":7,\"tag_name\":\"v1.2.3\",\"draft\":false,\"html_url\":\"https://exemplo\"}]",
        )],
    );

    assert_eq!(
        saida.estado, 1,
        "release publicado tem que reprovar:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("**publicado**"),
        "a mensagem tem que dizer que o que existe já foi publicado:\n{}",
        saida.texto
    );
    assert!(
        saida.nada_foi_empacotado(),
        "compilou para não poder publicar"
    );
}

#[test]
fn restos_de_outra_versao_sao_apagados_e_nomeados() {
    // `entrega/` acumula, e tudo o que estiver lá vai para o release: o `.dmg`
    // de 0.9.9 dentro do release de 1.2.3 é uma página que oferece duas versões
    // com o mesmo nome.
    //
    // **Esta decisão foi revertida em 2026-08-20, a pedido de quem publica.**
    // Antes o script parava e mandava mover os arquivos à mão, com o argumento
    // de que «quem apaga entrega passada apaga a entrega que ainda não foi
    // publicada». O argumento continua verdadeiro e o preço foi aceito: parar é
    // um passo manual em toda publicação, e o que se perde é reconstruível a
    // partir do commit que o gerou.
    //
    // O que **não** foi aceito é apagar calado. Cada arquivo removido é
    // nomeado na saída, para quem estiver olhando ver o que sumiu.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    escrever(
        &bancada.repo.join("entrega/SEELE_0.9.9_aarch64.dmg"),
        "de outra vez\n",
        false,
    );
    let saida = bancada.rodar(&["1.2.3", "--sem-bateria"], &[]);

    assert!(
        !bancada
            .repo
            .join("entrega/SEELE_0.9.9_aarch64.dmg")
            .exists(),
        "a entrega de outra versão tinha que ter sido apagada:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("SEELE_0.9.9_aarch64.dmg"),
        "o arquivo apagado tem que ser nomeado; apagar calado é pior que parar:\n{}",
        saida.texto
    );
}

#[test]
fn a_entrega_da_versao_corrente_sobrevive_a_limpeza() {
    // Retomar um sistema que falhou é o caso normal deste script, e nele os
    // pacotes dos que deram certo têm de continuar ali — uma limpeza que os
    // levasse junto faria toda retomada recompilar as duas horas que já tinham
    // dado certo.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    escrever(
        &bancada.repo.join("entrega/SEELE_1.2.3_aarch64.dmg"),
        "desta vez\n",
        false,
    );
    escrever(
        &bancada.repo.join("entrega/SEELE_0.9.9_aarch64.dmg"),
        "de outra vez\n",
        false,
    );
    let saida = bancada.rodar(&["1.2.3", "--sem-bateria"], &[]);

    assert!(
        bancada
            .repo
            .join("entrega/SEELE_1.2.3_aarch64.dmg")
            .exists(),
        "a limpeza levou junto a entrega desta versão:\n{}",
        saida.texto
    );
    assert!(
        !bancada
            .repo
            .join("entrega/SEELE_0.9.9_aarch64.dmg")
            .exists(),
        "a de outra versão tinha que sair:\n{}",
        saida.texto
    );
}

#[test]
fn o_arquivo_que_o_finder_escreve_nao_e_entrega_de_ninguem() {
    // O `.DS_Store` volta sozinho toda vez que alguém abre a pasta. Nomeá-lo
    // como «apagado» a cada publicação treinaria quem lê a ignorar a lista, que
    // é o que faz a lista deixar de servir para o dia em que ela importar.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    escrever(&bancada.repo.join("entrega/.DS_Store"), "finder\n", false);
    let saida = bancada.rodar(&["1.2.3", "--sem-bateria"], &[]);

    assert!(
        !saida.texto.contains(".DS_Store"),
        "o .DS_Store não é entrega de ninguém e não entra na lista:\n{}",
        saida.texto
    );
}

#[test]
fn a_limpeza_do_windows_restaura_so_o_arquivo_conhecido() {
    // A sujeira do Windows é quase sempre um arquivo só: o `windows.ps1` grava
    // a versão no `tauri.release.conf.json` e a devolve ao sair, então uma
    // rodada que morreu no meio deixa ele editado. Restaurar **esse** arquivo é
    // desfazer o que nós fizemos.
    //
    // `reset --hard` e `stash` foram recusados de propósito, e por motivos
    // diferentes: o primeiro apaga trabalho de quem estava naquela máquina, sem
    // aviso e sem volta; o segundo não apaga nada, mas deixa uma entrada de
    // stash por rodada interrompida, e um sedimento que ninguém limpa é o que o
    // ADR 0022 recusou nos mapeamentos de porta permanentes.
    let corpo = std::fs::read_to_string(publicar()).expect("legível");
    let limpo = sem_comentario(&corpo);

    // Só as linhas de PowerShell. Sem este recorte o teste passaria vazio: o
    // `git checkout --` do lado do Mac já existia antes desta mudança (é o
    // mesmo conserto, na máquina de cá), e encontrá-lo não prova nada sobre o
    // que se manda para o Windows.
    let bloco_do_windows: String = limpo
        .lines()
        .filter(|linha| {
            linha.contains("Set-Location")
                || linha.contains("Write-Output")
                || linha.contains("Remove-Item")
                || linha.contains("git ")
                    && (linha.contains("\\$") || linha.contains("REPO_WINDOWS"))
        })
        .collect::<Vec<_>>()
        .join("\n");

    assert!(
        bloco_do_windows.contains("git checkout -- '$CONFIG_TAURI'"),
        "o Windows tem que restaurar o arquivo conhecido, e não outra coisa:\n\
         {bloco_do_windows}"
    );
    // Estes dois continuam proibidos, e pelo motivo original: eles **apagam**
    // trabalho de quem está naquela máquina, sem aviso e sem volta.
    for proibido in ["reset --hard", "clean -fd"] {
        assert!(
            !limpo.contains(proibido),
            "«{proibido}» apaga trabalho de quem está naquela máquina"
        );
    }

    // O `git stash` estava nesta lista e saiu. A recusa dele era por sedimento
    // — «uma entrada de stash por rodada interrompida, e um sedimento que
    // ninguém limpa» —, e o preço de mantê-la apareceu no uso: o release
    // parava no meio, e quem publica tinha de ir até a outra máquina limpar à
    // mão **depois** de tudo estar pronto para não ir. A árvore de lá chega
    // suja quase sempre, porque o próprio empacotamento regenera arquivos nela.
    //
    // E havia um motivo que a recusa não via: uma árvore suja no commit certo
    // compila **diferente do commit**, e um release que não sai do código que a
    // tag aponta é pior que sedimento.
    //
    // O sedimento passou a ser tratado em vez de evitado, e é isso que estas
    // duas asserções cobram: a contagem da pilha vai para a tela, e o stash não
    // arrasta arquivo não rastreado — que nunca bloqueou nada e nem muda o que
    // compila.
    assert!(
        limpo.contains("git stash list | Measure-Object"),
        "o stash voltou a crescer calado: sem a contagem da pilha na tela, o \
         sedimento que motivou a recusa original volta inteiro"
    );
    let empurra = limpo
        .lines()
        .find(|linha| linha.contains("git stash push"))
        .unwrap_or_default();
    assert!(
        !empurra.contains(" -u") && !empurra.contains("--include-untracked"),
        "o `git stash push` do Windows leva arquivo não rastreado junto:\n{empurra}"
    );
}

#[test]
fn o_commit_vai_para_o_remoto_antes_de_o_windows_buscar() {
    // O Windows tem que estar no **mesmo commit**, não na ponta do ramo: um
    // release cujos três pacotes vêm de códigos diferentes é três releases com
    // o mesmo número. E um `git pull` lá não alcança um commit que ainda não
    // saiu daqui — por isso o empurrão é deste lado, e antes.
    let corpo = std::fs::read_to_string(publicar()).expect("legível");
    let limpo = sem_comentario(&corpo);

    assert!(
        limpo.contains("ls-remote"),
        "é preciso perguntar se o commit já está no remoto antes de empurrar"
    );
    assert!(
        limpo.contains("git -C \"$RAIZ\" push"),
        "sem o empurrão, o checkout do outro lado busca um commit que não existe lá"
    );
    assert!(
        limpo.contains("checkout") && limpo.contains("fetch"),
        "no Windows é fetch mais checkout do commit, e não pull do ramo"
    );
}

#[test]
fn pular_um_sistema_dispensa_a_ferramenta_dele() {
    // Retomar sem o Docker no ar é o caso de quem já tem o `.deb` da rodada
    // anterior e só precisa refazer o Mac.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(
        &["1.2.3", "--conferir", "--pular", "linux,windows"],
        &[("FALSO_DOCKER", "caido"), ("FALSO_SSH", "recusa")],
    );

    assert_eq!(
        saida.estado, 0,
        "o que foi pulado não pode ser conferido:\n{}",
        saida.texto
    );
    assert!(
        !saida.diario.contains("docker"),
        "perguntou ao Docker mesmo com --pular linux:\n{}",
        saida.diario
    );
    assert!(
        !saida.diario.contains("ssh"),
        "foi ao Windows mesmo com --pular windows:\n{}",
        saida.diario
    );
}

#[test]
fn os_tres_correm_do_mais_barato_para_o_mais_caro() {
    // A ordem não é alfabética nem gosto: o Linux emulado custa uma ordem de
    // grandeza a mais que os outros dois, e o que mais quebra é o código, que
    // quebra igual nos três. O build nativo do Mac primeiro é o que transforma
    // noventa minutos perdidos em cinco.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(&["1.2.3", "--sem-bateria"], &[]);

    assert_eq!(
        saida.estado, 0,
        "a rodada inteira tinha que passar:\n{}",
        saida.texto
    );
    let macos = saida.diario.find("empacotei macos");
    let windows = saida.diario.find("empacotei windows");
    let linux = saida.diario.find("empacotei linux");
    assert!(
        macos < windows && windows < linux,
        "a ordem tem que ser macOS, Windows, Linux — o caro por último:\n{}",
        saida.diario
    );
    assert!(
        saida.texto.contains("ainda não está publicado"),
        "o fim tem que dizer que ninguém enxerga isto ainda:\n{}",
        saida.texto
    );
}

#[test]
fn a_rodada_longa_nao_se_perde_no_sono_do_mac() {
    // A terceira rodada da 0.16 (24/10) esperou duas horas por um veredito que
    // já tinha se perdido: o Mac, na bateria, dormiu no meio da bateria do
    // Windows; o Windows terminou, não conseguiu entregar a resposta e encerrou
    // a sessão; e o `ssh` daqui, sem sinal de vida, nunca soube que a conexão
    // tinha morrido. São duas defesas, e este teste segura as duas: o Mac não
    // dorme enquanto o script trabalha, e toda conversa com o Windows pergunta
    // de tempos em tempos se o outro lado ainda está lá.
    //
    // Uma rodada inteira, para passar pelas três conversas — a sonda, o build e
    // a volta do zip —, cada uma com o seu caminho até o `ssh`.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(&["1.2.3", "--sem-bateria"], &[]);

    assert_eq!(
        saida.estado, 0,
        "a rodada inteira tinha que passar:\n{}",
        saida.texto
    );
    assert!(
        saida.diario.contains("empacotei windows") && saida.diario.contains("ssh"),
        "a rodada não passou pelo Windows, e o teste não prova nada:\n{}",
        saida.diario
    );
    assert!(
        !saida.diario.contains("ssh sem sinal de vida"),
        "uma conversa com o Windows saiu sem ServerAliveInterval; com o Mac \
         dormindo no meio dela, ela espera para sempre:\n{}",
        saida.diario
    );
    assert!(
        saida.diario.contains("caffeinate -i -w "),
        "o script não pediu para o Mac ficar acordado durante a rodada:\n{}",
        saida.diario
    );
}

/// Um arquivo novo na bancada, com commit, e a cabeça nova, que o Windows de
/// mentira precisa conhecer.
fn com_arquivo(bancada: &Bancada, caminho: &str, texto: &str) -> String {
    escrever(&bancada.repo.join(caminho), texto, false);
    bancada.git(&["add", caminho]);
    bancada.git(&["commit", "-q", "-m", &format!("muda {caminho}")]);
    bancada.git(&["rev-parse", "HEAD"])
}

#[test]
fn o_validado_pula_a_bateria_e_o_corpo_diz_onde_ela_passou() {
    // A terceira rodada da 0.16 (24/10) perdeu a bateria inteira no fim por um
    // defeito do script, com o código já provado nas duas máquinas. O
    // `--validado` não roda de novo o que já passou — e, ao contrário do
    // `--sem-bateria`, a página diz que a versão foi testada, **e em que
    // commit**, para que a afirmação seja conferível.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let validado = bancada.commit.clone();
    let cabeca = com_arquivo(&bancada, "docs/leia.md", "uma nota\n");
    let saida = bancada.rodar(
        &["1.2.3", "--validado", &validado],
        &[("FALSO_SSH_HEAD", &cabeca)],
    );

    assert_eq!(
        saida.estado, 0,
        "a rodada validada tinha que passar:\n{}",
        saida.texto
    );
    for etapa in ["cargo fmt", "cargo clippy", "cargo test"] {
        assert!(
            !saida.diario.contains(etapa),
            "o --validado rodou a bateria mesmo assim («{etapa}»):\n{}",
            saida.diario
        );
    }
    assert!(
        saida
            .corpos
            .contains(&format!("sobre o commit `{validado}`"))
            && saida.corpos.contains("`docs/leia.md`"),
        "o corpo do release não diz em que commit a bateria passou, nem o que mudou \
         desde então:\n{}",
        saida.corpos
    );
    assert!(
        !saida.corpos.contains("saiu com --sem-bateria"),
        "uma versão validada saiu dizendo que não foi testada:\n{}",
        saida.corpos
    );
}

#[test]
fn o_validado_recusa_quando_o_produto_mudou_depois_da_bateria() {
    // Uma linha do produto depois da bateria, e a validação não vale mais. A
    // recusa vem antes de qualquer pergunta com efeito: o diário sem `ssh` é a
    // prova de que o Windows não foi levado a outro commit.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let validado = bancada.commit.clone();
    let cabeca = com_arquivo(&bancada, "apps/seele-app/src/novo.rs", "fn novo() {}\n");
    let saida = bancada.rodar(
        &["1.2.3", "--validado", &validado],
        &[("FALSO_SSH_HEAD", &cabeca)],
    );

    assert_ne!(
        saida.estado, 0,
        "o produto mudou depois da bateria e a validação passou:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("apps/seele-app/src/novo.rs"),
        "a recusa não diz qual arquivo a bateria não cobre:\n{}",
        saida.texto
    );
    assert!(
        !saida.diario.contains("ssh") && saida.nada_foi_empacotado(),
        "a recusa veio depois de uma pergunta com efeito:\n{}",
        saida.diario
    );
}

#[test]
fn o_validado_roda_de_novo_os_testes_do_xtask_que_mudaram() {
    // O `publicar.sh` e os testes do `xtask` não entram nos pacotes, mas teste
    // que não rodou não é teste: se mudaram, rodam aqui — e só eles.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let validado = bancada.commit.clone();
    let cabeca = com_arquivo(&bancada, "xtask/tests/novo.rs", "#[test]\nfn novo() {}\n");
    let saida = bancada.rodar(
        &["1.2.3", "--validado", &validado],
        &[("FALSO_SSH_HEAD", &cabeca)],
    );

    assert_eq!(
        saida.estado, 0,
        "a rodada validada tinha que passar:\n{}",
        saida.texto
    );
    assert!(
        saida.diario.contains("cargo test -p xtask"),
        "os testes do xtask mudaram depois da bateria e não rodaram de novo:\n{}",
        saida.diario
    );
    assert!(
        !saida.diario.contains("cargo test --workspace"),
        "o --validado rodou a bateria inteira:\n{}",
        saida.diario
    );
    assert!(
        saida.corpos.contains("rodaram de novo aqui"),
        "o corpo não diz que os testes do xtask rodaram de novo:\n{}",
        saida.corpos
    );
}

#[test]
fn o_validado_recusa_um_commit_fora_da_historia() {
    // A bateria de um commit que não está na história do que sai não diz nada
    // sobre ele.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    com_arquivo(&bancada, "docs/solto.md", "um ramo que não ficou\n");
    let solto = bancada.git(&["rev-parse", "HEAD"]);
    bancada.git(&["reset", "-q", "--hard", "HEAD~1"]);
    let saida = bancada.rodar(&["1.2.3", "--conferir", "--validado", &solto], &[]);

    assert_ne!(
        saida.estado, 0,
        "um commit fora da história validou a publicação:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("não está na história"),
        "a recusa não diz por quê:\n{}",
        saida.texto
    );
}

#[test]
fn o_validado_diz_o_windows_mesmo_quando_so_refaz_a_publicacao() {
    // A rodada que só refaz a publicação pula os três sistemas, e nenhum é
    // pedido. A linha da bateria tirava o Windows pelos pedidos, e uma versão
    // validada nas duas máquinas sairia dizendo que a bateria de lá não rodou.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let validado = bancada.commit.clone();
    escrever(
        &bancada.repo.join("entrega/SEELE_1.2.3_aarch64.dmg"),
        "dmg de mentira\n",
        false,
    );
    let saida = bancada.rodar(
        &[
            "1.2.3",
            "--pular",
            "macos,windows,linux",
            "--validado",
            &validado,
        ],
        &[],
    );

    assert_eq!(
        saida.estado, 0,
        "a rodada que só publica tinha que passar:\n{}",
        saida.texto
    );
    assert!(
        saida.corpos.contains("e no Windows (testes) sobre ")
            && saida.corpos.contains(&format!("`{validado}`")),
        "a versão validada nas duas máquinas saiu sem dizer o Windows:\n{}",
        saida.corpos
    );
}

#[test]
fn sem_os_testes_do_windows_a_linha_da_bateria_nao_afirma_o_windows() {
    // A 2.0.0 saiu validada só no Mac, por decisão do dono: os testes do
    // workspace no Windows não couberam no disco de lá. Com
    // SEELE_BATERIA_SEM_WINDOWS=sim a página não pode dizer que rodaram, e diz
    // que não rodaram.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let validado = bancada.commit.clone();
    escrever(
        &bancada.repo.join("entrega/SEELE_1.2.3_aarch64.dmg"),
        "dmg de mentira\n",
        false,
    );
    let saida = bancada.rodar(
        &[
            "1.2.3",
            "--pular",
            "macos,windows,linux",
            "--validado",
            &validado,
        ],
        &[("SEELE_BATERIA_SEM_WINDOWS", "sim")],
    );

    assert_eq!(
        saida.estado, 0,
        "a rodada que só publica tinha que passar:\n{}",
        saida.texto
    );
    assert!(
        !saida.corpos.contains("e no Windows (testes)")
            // Os corpos vêm em JSON, com os acentos escapados: confere-se o
            // trecho sem acento.
            && saida.corpos.contains("Os testes do workspace no Windows n")
            && saida.corpos.contains(&format!("`{validado}`")),
        "a linha da bateria afirmou o Windows, ou calou que ele não rodou:\n{}",
        saida.corpos
    );
}

/// A bancada com uma tag `v1.2.2` e `quantos` commits depois dela, de assuntos
/// longos e numerados — `docs:`, para não entrarem no resumo curado e só
/// aparecerem na lista de todos os commits. Devolve a cabeça nova.
fn com_faixa_longa(bancada: &Bancada, quantos: usize) -> String {
    bancada.git(&["tag", "v1.2.2"]);
    for numero in 1..=quantos {
        bancada.git(&[
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            &format!("docs: commit numero {numero:02} {}", "x".repeat(150)),
        ]);
    }
    bancada.git(&["rev-parse", "HEAD"])
}

#[test]
fn a_lista_de_commits_que_nao_cabe_sai_cortada_e_diz_onde_esta_o_resto() {
    // A 0.16 tinha 1684 commits na faixa, e só a lista deles dava 285 785
    // caracteres; o GitHub recusa o corpo acima de 125 000, e respondeu 422
    // depois de duas horas de build. A lista sai com os mais recentes que
    // couberem, e a última linha diz onde está o resto.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let cabeca = com_faixa_longa(&bancada, 40);
    let saida = bancada.rodar(
        &["1.2.3", "--sem-bateria"],
        &[
            ("FALSO_SSH_HEAD", &cabeca),
            ("SEELE_LIMITE_DO_CORPO", "9000"),
        ],
    );

    assert_eq!(
        saida.estado, 0,
        "a rodada tinha que passar com a lista cortada:\n{}",
        saida.texto
    );
    assert!(
        saida
            .diario
            .lines()
            .any(|linha| linha.ends_with("/releases")),
        "o release não chegou a ser criado, e as asserções abaixo não provam nada:\n{}",
        saida.diario
    );
    assert!(
        saida.texto.contains("não coube na página do release"),
        "a lista foi cortada calada:\n{}",
        saida.texto
    );
    assert!(
        saida.corpos.contains("commit numero 40") && !saida.corpos.contains("commit numero 01"),
        "a lista cortada tem que guardar os mais recentes e deixar os mais antigos:\n{}",
        saida.corpos
    );
    assert!(
        saida.corpos.contains(" e mais ")
            && saida.corpos.contains(&format!(
                "https://github.com/DATA-AND-DEV/SEELE/commits/{cabeca}"
            )),
        "a lista cortada não diz quantos ficaram de fora nem onde está o resto:\n{}",
        saida.corpos
    );
}

#[test]
fn um_corpo_que_nao_cabe_nem_sem_a_lista_para_antes_do_github() {
    // Quando nem o resto cabe — as notas da versão grandes demais —, cortar a
    // lista não resolve, e o 422 viria depois de tudo montado. O script para
    // antes de criar o release, dizendo o que encurtar.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let cabeca = com_faixa_longa(&bancada, 5);
    let saida = bancada.rodar(
        &["1.2.3", "--sem-bateria"],
        &[
            ("FALSO_SSH_HEAD", &cabeca),
            ("SEELE_LIMITE_DO_CORPO", "500"),
        ],
    );

    assert_ne!(
        saida.estado, 0,
        "o corpo não cabe nem sem a lista e a publicação seguiu:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("mesmo sem a lista de commits"),
        "a recusa não diz por quê:\n{}",
        saida.texto
    );
    assert!(
        !saida
            .diario
            .lines()
            .any(|linha| linha.ends_with("/releases")),
        "o release foi pedido ao GitHub com um corpo que ele recusa:\n{}",
        saida.diario
    );
}

#[test]
fn o_validado_e_o_sem_bateria_nao_andam_juntos() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let validado = bancada.commit.clone();
    let saida = bancada.rodar(
        &[
            "1.2.3",
            "--conferir",
            "--sem-bateria",
            "--validado",
            &validado,
        ],
        &[],
    );

    assert_ne!(
        saida.estado, 0,
        "o --validado e o --sem-bateria passaram juntos, e o corpo diria uma das duas \
         coisas sem razão:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("dizem o oposto"),
        "a recusa não diz por quê:\n{}",
        saida.texto
    );
}

#[test]
fn o_release_sai_rascunho_e_confessa_a_falta_de_procedencia() {
    // As duas coisas que este release **não** é, ditas onde quem baixa vai ler.
    //
    // O rascunho é o que mantém a decisão de lançar com uma pessoa: o endereço
    // gravado dentro de cada app é `releases/latest`, e `latest` só conta
    // release publicado. E as NOTAS-DE-RELEASE ensinam a conferir a procedência
    // com `gh attestation verify` — que aqui **não acha atestado**, porque não
    // houve workflow. Sem esta confissão no corpo, o comando falha e quem o rodou
    // conclui adulteração onde só houve ausência de CI.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(&["1.2.3", "--sem-bateria"], &[]);

    assert_eq!(
        saida.estado, 0,
        "a rodada inteira tinha que passar:\n{}",
        saida.texto
    );
    assert!(
        saida.corpos.contains("\"draft\": true"),
        "o release tem que nascer rascunho:\n{}",
        saida.corpos
    );
    assert!(
        saida.corpos.contains("gh attestation verify"),
        "o corpo do release tem que falar do comando que vai falhar:\n{}",
        saida.corpos
    );
    assert!(
        saida.corpos.contains("SHA256SUMS"),
        "e do que continua respondendo «o arquivo chegou inteiro»:\n{}",
        saida.corpos
    );
}

#[test]
fn um_sistema_que_falha_nao_leva_os_outros_junto() {
    // Duas horas de compilação não podem ser jogadas fora porque a primeira
    // delas falhou. O que falha vira uma linha no fim; o que dá certo continua.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(&["1.2.3", "--sem-bateria"], &[("FALSO_MACOS", "1")]);

    assert_eq!(
        saida.estado, 1,
        "faltando um sistema, o rascunho não sai sem alguém pedir:\n{}",
        saida.texto
    );
    assert!(
        saida.diario.contains("empacotei linux"),
        "parou no primeiro tropeço em vez de seguir com os outros dois:\n{}",
        saida.diario
    );
    assert!(
        saida.texto.contains("Falharam: macos"),
        "o fim tem que nomear quem faltou:\n{}",
        saida.texto
    );
    assert!(
        !saida.diario.contains("SEELE-RELEASES/releases\n"),
        "criou o release mesmo faltando sistema:\n{}",
        saida.diario
    );
}

#[test]
fn com_parcial_o_release_sai_dizendo_quem_faltou() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(
        &["1.2.3", "--parcial", "--sem-bateria"],
        &[("FALSO_MACOS", "1")],
    );

    assert_eq!(
        saida.estado, 0,
        "--parcial existe para isto:\n{}",
        saida.texto
    );
    assert!(
        saida.diario.contains("SEELE-RELEASES/releases\n"),
        "com --parcial o rascunho tem que sair:\n{}",
        saida.diario
    );
    assert!(
        saida.texto.contains("faltam sistemas neste release: macos"),
        "publicar faltando um sistema não pode ser silencioso:\n{}",
        saida.texto
    );
}

#[test]
fn a_versao_gravada_nao_fica_no_repositorio() {
    // O empacotador grava a versão no `tauri.conf.json` e a devolve ao sair —
    // com o `trap` dele. Quando ele morre sem chegar lá, alguém tem de devolver,
    // ou o número de um release fica gravado no repositório e entra no próximo
    // commit distraído. Já aconteceu: é a razão de existir o teste
    // `o_titulo_da_janela_atravessou_inteiro`.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let antes = std::fs::read_to_string(bancada.repo.join("apps/seele-app/tauri.conf.json"))
        .expect("legível");

    let saida = bancada.rodar(
        &["1.2.3", "--sem-bateria"],
        &[("FALSO_MACOS", "1"), ("FALSO_MACOS_SUJA", "1")],
    );

    let depois = std::fs::read_to_string(bancada.repo.join("apps/seele-app/tauri.conf.json"))
        .expect("legível");
    assert_eq!(
        antes, depois,
        "o tauri.conf.json ficou com o resto do empacotamento:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("devolvido ao que era"),
        "desfazer calado é quase tão ruim quanto não desfazer:\n{}",
        saida.texto
    );
}

#[test]
fn um_sistema_que_nao_existe_e_recusado() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(&["1.2.3", "--conferir", "--pular", "bsd"], &[]);

    assert_eq!(saida.estado, 1, "«bsd» não é um dos três:\n{}", saida.texto);
    assert!(
        saida.texto.contains("não conheço o sistema"),
        "um --pular com erro de digitação pularia um sistema em silêncio:\n{}",
        saida.texto
    );
}

// ------------------------------------------------- as notas de uma versão

/// O texto das mudanças, sozinho: sem repositório, sem rede, sem git.
///
/// `notas_das_mudancas` lê assuntos de commit da entrada padrão e escreve
/// markdown na saída. Quem chama o `git log` é uma linha à parte, de propósito:
/// uma função de texto puro se prova alimentando texto, e a página de um release
/// é exatamente o lugar onde ninguém percebe um defeito até ele estar publicado.
fn notas(assuntos: &str) -> String {
    use std::io::Write;
    use std::process::Stdio;

    let mut filho = Command::new(interpretador())
        .arg(publicar())
        .arg("--notas")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("o orquestrador tem que executar");
    if let Some(entrada) = filho.stdin.as_mut() {
        entrada
            .write_all(assuntos.as_bytes())
            .expect("a entrada padrão aceita bytes");
    }
    let saida = filho.wait_with_output().expect("o filho termina");
    String::from_utf8_lossy(&saida.stdout).into_owned()
}

#[test]
fn as_mudancas_separam_o_que_a_pessoa_sente_do_que_e_ferramenta() {
    // A página de um release existe para quem baixa. O conserto do `hdiutil` é
    // verdade e não é notícia para essa pessoa; enterrá-lo seria mentir por
    // omissão, e misturá-lo afoga o que ela veio ler. Duas seções resolvem as
    // duas coisas ao mesmo tempo.
    let texto = notas(
        "feat(ui): a tela para de falar com quem construiu\n\
         fix(empacotar): o rascunho do hdiutil não é pacote\n\
         fix(alcance): as recusas dizem o que houve, e param\n",
    );

    let (em_cima, embaixo) = texto
        .split_once("## Por baixo")
        .unwrap_or_else(|| panic!("as duas seções têm que existir:\n{texto}"));

    assert!(
        em_cima.contains("A tela para de falar com quem construiu.")
            && em_cima.contains("As recusas dizem o que houve, e param."),
        "o que a pessoa sente lidera:\n{texto}"
    );
    assert!(
        embaixo.contains("O rascunho do hdiutil não é pacote."),
        "o conserto da ferramenta continua na página, embaixo:\n{texto}"
    );
    assert!(
        !em_cima.contains("hdiutil"),
        "ferramenta não sobe para a primeira seção:\n{texto}"
    );
}

#[test]
fn um_escopo_desconhecido_aparece_em_vez_de_sumir() {
    // O padrão é o lado visível, e a escolha não é arbitrária: deixar um
    // conserto de empacotamento à vista custa uma linha feia; enterrar uma
    // mudança que a pessoa sente custa ela não saber que existe. O erro barato
    // é o que fica sendo o padrão.
    let texto = notas("feat(telepatia): o servidor adivinha o que você ia dizer\n");

    let em_cima = texto
        .split("## Por baixo")
        .next()
        .unwrap_or_default()
        .to_owned();
    assert!(
        em_cima.contains("adivinha o que você ia dizer"),
        "escopo que ninguém classificou ainda tem que aparecer, e aparecer em \
         cima:\n{texto}"
    );
}

#[test]
fn um_escopo_desconhecido_pede_para_ser_classificado() {
    // E o padrão avisa em vez de decidir calado: quem publica vê o nome do
    // escopo novo e classifica. Sem isto, a tabela envelhece sem ninguém
    // perceber, que é como uma decisão de curadoria vira acidente.
    let mut filho = Command::new(interpretador())
        .arg(publicar())
        .arg("--notas")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("o orquestrador tem que executar");
    if let Some(entrada) = filho.stdin.as_mut() {
        use std::io::Write;
        let _ = entrada.write_all(b"feat(telepatia): o servidor adivinha\n");
    }
    let saida = filho.wait_with_output().expect("o filho termina");
    let erro = String::from_utf8_lossy(&saida.stderr);

    assert!(
        erro.contains("telepatia"),
        "o escopo novo tem que ser nomeado no aviso, ou ninguém sabe o que \
         classificar:\n{erro}"
    );
}

#[test]
fn docs_test_e_chore_nao_entram() {
    // Eles são verdade sobre o commit e não são mudança do produto. Quem quiser
    // a verdade completa tem o histórico do git, que continua sendo ela.
    let texto = notas(
        "docs(windows): o icacls usa identificadores\n\
         test(empacotar): a decisão se prova sem compilar nada\n\
         chore: a folha da marca sai do repositório\n\
         refactor(core): o laço fica legível\n",
    );

    for fora in [
        "icacls",
        "se prova sem compilar",
        "folha da marca",
        "laço fica legível",
    ] {
        assert!(
            !texto.contains(fora),
            "«{fora}» não é mudança do produto e não entra na página:\n{texto}"
        );
    }
}

#[test]
fn sem_feat_nem_fix_na_faixa_nao_se_inventa_secao() {
    // Uma versão só de documentação e teste existe, e a página dela tem que
    // dizer isso — não uma seção «O que mudou» vazia, que parece defeito de
    // script para quem lê.
    let texto = notas("docs: só papel\nchore: só arrumação\n");

    assert!(
        !texto.contains("## O que mudou"),
        "seção vazia é pior que seção nenhuma:\n{texto}"
    );
    assert!(
        !texto.contains("## Por baixo"),
        "e a de baixo também não:\n{texto}"
    );
    assert!(
        texto.contains("nenhuma mudança de produto"),
        "o silêncio tem que ser dito, ou parece que o script quebrou:\n{texto}"
    );
}

/// O texto das mudanças e o que o script disse a quem publica, separados.
///
/// [`notas`] devolve só a saída padrão, que é o que vai para a página. Os
/// avisos vão para a de erro, e é nela que quem publica lê o que o resumo não
/// soube classificar.
fn notas_e_avisos(assuntos: &str) -> (String, String) {
    use std::io::Write;
    use std::process::Stdio;

    let mut filho = Command::new(interpretador())
        .arg(publicar())
        .arg("--notas")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("o orquestrador tem que executar");
    if let Some(entrada) = filho.stdin.as_mut() {
        entrada
            .write_all(assuntos.as_bytes())
            .expect("a entrada padrão aceita bytes");
    }
    let saida = filho.wait_with_output().expect("o filho termina");
    (
        String::from_utf8_lossy(&saida.stdout).into_owned(),
        String::from_utf8_lossy(&saida.stderr).into_owned(),
    )
}

#[test]
fn um_assunto_sem_prefixo_nao_vira_nenhuma_mudanca_de_produto() {
    // **A frase falsa da página da v0.15.0.** A faixa dela tinha quatro
    // assuntos, nenhum com prefixo — é como este repositório escreve a maior
    // parte dos commits, uma frase em português que diz o que mudou —, e um
    // deles mexia em 85 arquivos (`14d9c30`). O resumo só entendia `feat`,
    // `fix` e `perf`, descartava o resto calado, e com as duas seções vazias
    // afirmava «nenhuma mudança de produto». A faixa seguinte, medida em
    // 04/10/2026, dava o mesmo: 169 assuntos, 23 `docs:` e 146 sem prefixo.
    //
    // Um assunto sem prefixo não diz se muda o produto, e o resumo não tem
    // como saber. O que ele pode é parar de afirmar o que não sabe.
    let texto = notas(
        "O guarda do vetor deixa o console de fora\n\
         docs: papel\n",
    );

    assert!(
        !texto.contains("nenhuma mudança de produto"),
        "um assunto sem prefixo pode ser mudança de produto, e a página afirmou \
         que não há nenhuma:\n{texto}"
    );
    assert!(
        texto.contains("não dizem pelo prefixo"),
        "a página tem que dizer que os commits não se classificam pelo prefixo, \
         em vez de calar:\n{texto}"
    );
}

#[test]
fn um_prefixo_desconhecido_tambem_nao_vira_nenhuma_mudanca_de_produto() {
    // `wip:` não é `feat` nem `fix`, e também não é papel: o resumo não sabe o
    // que ele é. Antes caía no mesmo descarte calado do assunto sem prefixo, e
    // a página afirmava o mesmo «nenhuma mudança de produto» (medido).
    let texto = notas("wip: algo\n");

    assert!(
        !texto.contains("nenhuma mudança de produto"),
        "um prefixo que o resumo não conhece virou «nenhuma mudança de produto»:\n{texto}"
    );
    assert!(
        texto.contains("não dizem pelo prefixo"),
        "um prefixo desconhecido tem que ser dito como desconhecido:\n{texto}"
    );
}

#[test]
fn os_prefixos_de_papel_sao_todos_reconhecidos_com_e_sem_escopo() {
    // «Nenhuma mudança de produto» continua existindo, e só para quando **todo**
    // assunto da faixa tem um prefixo de papel. A lista é escrita à mão no
    // `case` do publicar.sh; um prefixo que saísse dela passaria a ser contado
    // como desconhecido, e uma versão só de papel deixaria de dizer isso.
    let mut assuntos = String::new();
    for prefixo in ["docs", "test", "chore", "refactor", "ci", "build", "style"] {
        assuntos.push_str(&format!("{prefixo}: sem escopo\n"));
        assuntos.push_str(&format!("{prefixo}(algo): com escopo\n"));
    }
    let (texto, avisos) = notas_e_avisos(&assuntos);

    assert!(
        texto.contains("nenhuma mudança de produto"),
        "com todo assunto de papel, a versão é só de papel e a página tem que \
         dizer isso:\n{texto}"
    );
    assert!(
        !texto.contains("não dizem pelo prefixo"),
        "um prefixo de papel foi contado como desconhecido:\n{texto}"
    );
    assert!(
        !avisos.contains("não diz") && !avisos.contains("não dizem"),
        "quem publica foi avisado de assunto sem classificação numa faixa só de \
         papel:\n{avisos}"
    );
}

#[test]
fn quem_publica_fica_sabendo_quantos_assuntos_o_resumo_nao_classificou() {
    // A página diz que não adivinha; quem publica precisa de mais: quantos são,
    // e onde contar o que o resumo não contou. O arquivo de notas da versão é o
    // lugar, porque ele sai no topo da página.
    let (_, avisos) = notas_e_avisos(
        "O guarda do vetor deixa o console de fora\n\
         wip: algo\n\
         docs: papel\n\
         fix(ui): a tela para de falar com quem construiu\n",
    );

    assert!(
        avisos.contains("2 assuntos"),
        "o aviso não diz quantos assuntos ficaram sem classificar:\n{avisos}"
    );
    assert!(
        avisos.contains("empacotar/notas/"),
        "o aviso não diz onde contar o que o resumo não contou:\n{avisos}"
    );
}

#[test]
fn com_secoes_cheias_o_que_ficou_sem_classificar_tambem_e_dito() {
    // Um `fix` de produto e cem assuntos sem prefixo dão uma seção «O que
    // mudou» de uma linha só. Ela não mente sobre a linha que tem, e cala sobre
    // as outras cem — e quem lê toma o resumo pela versão inteira.
    let texto = notas(
        "O guarda do vetor deixa o console de fora\n\
         fix(ui): a tela para de falar com quem construiu\n",
    );

    assert!(
        texto.contains("## O que mudou") && texto.contains("A tela para de falar"),
        "o `fix` de produto continua na seção dele:\n{texto}"
    );
    assert!(
        texto.contains("1 commit desta faixa não diz pelo prefixo"),
        "a página resumiu a versão pelo único assunto que se classificou, e calou \
         sobre o que não se classificou:\n{texto}"
    );
}

#[test]
fn um_aviso_de_varias_linhas_chega_inteiro_a_quem_publica() {
    // `aviso` imprimia só o primeiro argumento. As chamadas que mandavam o
    // conserto na segunda linha — «Classifique-o em ESCOPOS_DE_PRODUTO…», «git
    // push origin v…» — chegavam a quem publica sem ele: o script sabia o
    // comando seguinte e não contava.
    let (_, avisos) = notas_e_avisos("feat(telepatia): o servidor adivinha\n");

    assert!(
        avisos.contains("Classifique-o em ESCOPOS_DE_PRODUTO ou ESCOPOS_DE_FERRAMENTA"),
        "a segunda linha do aviso do escopo desconhecido não chegou:\n{avisos}"
    );
}

#[test]
fn o_assunto_atravessa_byte_a_byte() {
    // O caminho é shell, e shell come `$`, barra invertida e crase quando quem
    // escreve não toma cuidado. Um assunto que chega torto à página é o tipo de
    // defeito que só aparece depois de publicado — e as aspas angulares deste
    // projeto e o `»` do empacotador já moraram num commit real.
    let torto = "fix(empacotar): o `»` não entra no $NOME, e a \\ fica";
    let texto = notas(&format!("{torto}\n"));

    assert!(
        texto.contains("O `»` não entra no $NOME, e a \\ fica."),
        "o assunto tem que atravessar sem ser mastigado:\n{texto}"
    );
}

#[test]
fn a_ordem_dentro_de_uma_secao_e_a_que_entrou() {
    // O `git log` vem do mais novo para o mais velho, e a página herda isso sem
    // reordenar: quem acompanha o projeto lê de cima e para quando reconhece.
    let texto = notas(
        "fix(alcance): terceiro\n\
         fix(ui): segundo\n\
         feat(core): primeiro\n",
    );

    let terceiro = texto.find("Terceiro.");
    let segundo = texto.find("Segundo.");
    let primeiro = texto.find("Primeiro.");
    assert!(
        terceiro < segundo && segundo < primeiro,
        "a ordem do histórico tem que sobreviver:\n{texto}"
    );
}

#[test]
fn um_feat_sem_escopo_nao_e_descartado() {
    // `feat: x` sem parênteses é forma legítima de conventional commit, e um
    // script que a ignorasse perderia mudança sem dizer nada.
    let texto = notas("feat: o SEELE passa a caber num disquete\n");

    assert!(
        texto.contains("caber num disquete"),
        "commit sem escopo é commit:\n{texto}"
    );
}

/// A faixa do release, sozinha: recebe a lista de tags na entrada padrão.
fn anterior(tags: &str, versao: &str) -> String {
    use std::io::Write;
    use std::process::Stdio;

    let mut filho = Command::new(interpretador())
        .arg(publicar())
        .arg("--tag-anterior")
        .arg(versao)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("o orquestrador tem que executar");
    if let Some(entrada) = filho.stdin.as_mut() {
        entrada.write_all(tags.as_bytes()).expect("aceita bytes");
    }
    let saida = filho.wait_with_output().expect("o filho termina");
    String::from_utf8_lossy(&saida.stdout).into_owned()
}

#[test]
fn a_faixa_comeca_na_versao_publicada_antes_desta() {
    assert_eq!(anterior("v0.6.0\nv0.6.1\n0.2.0\n", "0.6.2"), "v0.6.1");
}

#[test]
fn a_versao_sendo_publicada_nao_e_a_faixa_dela_mesma() {
    // `publicar.sh` cria **rascunho**, e rascunho não cria tag — então em uso
    // normal `v$VERSAO` não existe ainda. Mas uma segunda tentativa depois de
    // publicar existe, e aí a tag está lá: sem esta linha a faixa seria
    // `v0.6.2..HEAD`, que é vazia, e a página sairia dizendo que nada mudou.
    assert_eq!(anterior("v0.6.1\nv0.6.2\n", "0.6.2"), "v0.6.1");
}

#[test]
fn a_decima_versao_nao_perde_para_a_nona() {
    // Ordenação de texto poria `v0.9.0` acima de `v0.10.0`, e a faixa do
    // release sairia errada justamente quando o projeto passasse de nove — com
    // o sintoma de a página listar mudanças de versões já publicadas.
    assert_eq!(anterior("v0.9.0\nv0.10.0\nv0.8.3\n", "0.11.0"), "v0.10.0");
}

#[test]
fn sem_tag_anterior_a_faixa_e_vazia_e_isso_nao_e_erro() {
    // A primeira publicação. Devolver vazio deixa quem chama dizer isso na
    // página, em vez de listar o histórico inteiro fingindo que é novidade.
    assert_eq!(anterior("", "0.1.0"), "");
    assert_eq!(anterior("0.2.0\n", "0.1.0"), "", "tag sem «v» não conta");
}

#[test]
fn o_windows_instala_para_a_maquina_e_nao_para_o_usuario() {
    // `currentUser` põe o SEELE em `%LOCALAPPDATA%`, e isso custou caro num
    // teste de campo: ninguém achava o app nem o `connection`, porque as duas coisas
    // que uma pessoa procura primeiro são `Program Files` e o `PATH`, e a
    // instalação por usuário não está em nenhum dos dois.
    //
    // E cobra um segundo preço, que só apareceu depois: sem elevação o
    // instalador não pode criar a regra de firewall de entrada, e no Windows
    // sem essa regra ninguém alcança quem hospeda. `perMachine` pede o UAC uma
    // vez, na instalação, e resolve os dois.
    //
    // O troco é real e está aceito: quem só quer entrar num servidor de outra
    // pessoa também paga o aviso do UAC. Entre pedir uma confirmação e o app
    // não ser encontrável, a confirmação é a mais barata das duas.
    let conf = std::fs::read_to_string(raiz().join("apps/seele-app/tauri.conf.json"))
        .expect("o tauri.conf.json é legível");
    let limpo = sem_comentario(&conf);

    assert!(
        limpo.contains("\"installMode\": \"perMachine\""),
        "o instalador do Windows voltou a ser por usuário, e com ele o app sai \
         de `Program Files` — onde quem procura, procura:\n{limpo}"
    );
}

#[test]
fn o_instalador_do_windows_remove_a_instalacao_por_usuario_de_antes() {
    // A troca para `perMachine` deixou uma ponta solta que só apareceu em campo:
    // o instalador procura a instalação anterior no `HKLM` e a antiga mora no
    // `HKCU`, então ele não a vê. Ficavam duas cópias — `Program Files` e
    // `%LOCALAPPDATA%` — e os atalhos antigos continuavam abrindo a segunda.
    //
    // O relato foi «o aplicativo fica voltando versão»: o atualizador atualiza
    // uma cópia e o atalho abre a outra.
    let conf = std::fs::read_to_string(raiz().join("apps/seele-app/tauri.conf.json"))
        .expect("o tauri.conf.json é legível");
    let limpo = sem_comentario(&conf);
    assert!(
        limpo.contains("\"installerHooks\": \"instalador.nsh\""),
        "o instalador do Windows voltou a não ter gancho, e com ele volta a \
         conviver com a instalação por usuário que ele não enxerga:\n{limpo}"
    );

    let gancho = std::fs::read_to_string(raiz().join("apps/seele-app/instalador.nsh"))
        .expect("o gancho do instalador é legível");
    let corpo: String = gancho
        .lines()
        .filter(|linha| !linha.trim_start().starts_with(';'))
        .collect::<Vec<_>>()
        .join("\n");

    assert!(
        corpo.contains("ReadRegStr $R7 HKCU"),
        "o gancho parou de procurar no `HKCU`, que é o único lugar onde a \
         instalação por usuário está:\n{corpo}"
    );
    assert!(
        corpo.contains("/S _?="),
        "a remoção da instalação antiga deixou de ser silenciosa e no lugar; \
         sem `_?=` o `ExecWait` não espera, e a instalação nova corre junto \
         com a remoção da velha:\n{corpo}"
    );
    // As duas coisas que o `/UPDATE` estragaria, e a segunda é o motivo de tudo:
    // ele preserva os atalhos, que são exatamente o que precisa sair.
    assert!(
        !corpo.contains("/UPDATE"),
        "o desinstalador passou a ser chamado com `/UPDATE`, que faz ele \
         **manter** os atalhos — que são o que fazia a versão voltar:\n{corpo}"
    );
    // E a que não pode acontecer de jeito nenhum.
    assert!(
        !corpo.contains("$APPDATA") && !corpo.contains("RMDir /r"),
        "o gancho passou a apagar dados: o PERSISTENCE, a identidade e os pinos do \
         ADR 0003 moram aí, e uma migração de instalador não é lugar de \
         perdê-los:\n{corpo}"
    );
}

#[test]
fn o_trabalho_solto_no_windows_e_guardado_e_nao_apagado() {
    // O último passo manual que sobrou dos quatro. `git checkout` recusa uma
    // árvore com alteração no que ele reescreve, e a do Windows chega suja
    // quase sempre — o próprio empacotamento regenera arquivos lá. O release
    // parava no meio, com quem publica tendo de ir até a outra máquina limpar
    // à mão, depois de já ter tudo pronto para não ir.
    //
    // Guardado, e nunca descartado: um `reset --hard` resolveria o mesmo e
    // apagaria trabalho de quem estivesse mexendo naquela máquina.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(
        &["1.2.3", "--sem-bateria"],
        &[
            ("FALSO_SSH_HEAD", &bancada.commit.clone()),
            ("FALSO_SSH_SUJO", "sim"),
        ],
    );

    assert!(
        saida.texto.contains("stash"),
        "o script guardou trabalho da outra máquina e não disse; guardar em \
         silêncio é o mesmo que perder:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("git stash list"),
        "disse que guardou e não disse como recuperar — a pessoa está na \
         máquina errada para descobrir sozinha:\n{}",
        saida.texto
    );

    // E o script que faz isso guarda só o rastreado. Sem `--untracked-files=no`
    // ele relataria «guardei» sobre uma árvore onde só há arquivo novo — que
    // `git stash` sem `-u` não leva, e que nunca bloqueou `checkout` nenhum.
    let script = std::fs::read_to_string(raiz().join("empacotar/publicar.sh"))
        .expect("o publicar.sh é legível");
    // A propriedade é a **ausência** de `-u`, e não a presença de uma bandeira.
    //
    // Havia aqui um `--untracked-files=no`, e ele não existe em `git stash
    // push` — é bandeira de `git status`. O git respondia com o texto de uso, o
    // stash não acontecia, e este teste guardava a coisa quebrada por exigir
    // justamente a bandeira inventada. Encontrado rodando o script contra a
    // máquina Windows de verdade.
    //
    // Sem `-u`, `git stash push` já deixa o não rastreado onde está, que é o
    // que se quer: ele não bloqueia `checkout` nem muda o que compila.
    let empurra = script
        .lines()
        .find(|linha| linha.contains("git stash push"))
        .unwrap_or_default();
    for arrasta in [" -u", "--include-untracked", " -a", "--all"] {
        assert!(
            !empurra.contains(arrasta),
            "o `git stash push` passou a levar arquivo não rastreado junto \
             («{arrasta}»): arrastá-lo tira da outra máquina arquivo que \
             ninguém pediu para guardar:\n{empurra}"
        );
    }
    // Olhando código, e não comentário: os comentários deste bloco discutem o
    // `reset --hard` justamente para dizer por que ele não está lá, e uma busca
    // crua casaria com a explicação e chamaria de defeito.
    let codigo: String = script
        .lines()
        .filter(|linha| !linha.trim_start().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        !codigo.contains("reset --hard"),
        "apareceu um `reset --hard` no caminho do Windows: isso apaga trabalho \
         de quem estiver naquela máquina, e o stash existe para não apagar"
    );
}

#[test]
fn quem_publica_e_quem_atualiza_apontam_para_o_mesmo_repositorio() {
    // Eles se separaram do repositório do código quando ele foi fechado: em
    // repositório privado os anexos de release deixam de ser públicos, e o
    // atualizador faz um GET simples, sem credencial — ele pararia de funcionar
    // em silêncio para todo mundo.
    //
    // Separar é seguro: o pacote é assinado com minisign e a chave pública mora
    // dentro do app, então quem hospeda não precisa ser confiável. O que **não**
    // é seguro é os dois discordarem — o script publicando num lugar e o app
    // procurando noutro. Ninguém percebe até uma versão sair e ninguém receber.
    let script = std::fs::read_to_string(raiz().join("empacotar/publicar.sh"))
        .expect("empacotar/publicar.sh é legível");
    let config = std::fs::read_to_string(raiz().join("apps/seele-app/tauri.conf.json"))
        .expect("tauri.conf.json é legível");

    let destinos = script
        .split("REPOS=\"${SEELE_REPO:-")
        .nth(1)
        .and_then(|resto| resto.split('}').next())
        .expect("o publicar.sh deixou de declarar os repositórios das versões");

    // **Todos, e não só o primeiro.** Enquanto a migração durar são dois, e uma
    // casa que recebe a versão sem constar do `endpoints` é trabalho que ninguém
    // recebe: o release fica lá, completo e assinado, e nenhum app olha para ele.
    for destino in destinos.split_whitespace() {
        assert!(
            config.contains(&format!("github.com/{destino}/releases/")),
            "o script publica em «{destino}» e o `endpoints` do tauri.conf.json \
             não aponta para lá.\n\
             A versão sairia inteira nesse repositório e nenhum app a receberia."
        );
    }
}

// ------------------------------------------------ os instaladores de uma linha

/// O valor de `NOME="…"` ou `$nome = '…'` numa linha de código, e não de
/// comentário: o comentário que explica a troca de repositório cita o nome
/// antigo, e um guarda que o lesse casaria com a própria explicação.
fn valor_atribuido(texto: &str, nome: &str) -> Option<String> {
    sem_comentario(texto).lines().find_map(|linha| {
        let resto = linha
            .trim()
            .strip_prefix(nome)?
            .trim_start()
            .strip_prefix('=')?
            .trim();
        let aspas = resto.chars().next().filter(|c| *c == '"' || *c == '\'')?;
        resto.get(1..)?.split(aspas).next().map(str::to_owned)
    })
}

#[test]
fn os_instaladores_de_uma_linha_baixam_de_onde_o_publicar_publica() {
    // **O `install.sh` e o `install.ps1` baixavam do repositório do código.**
    // As versões saem do `publicar.sh` para `DATA-AND-DEV/SEELE-RELEASES` desde
    // a 0.10.1, e no do código a última publicada é a v0.10.0 (medido em
    // 04/10/2026): a linha do README instalava, sem avisar, um servidor que
    // nenhum cliente 0.15 alcança. Nem `SEELE_VERSION=v0.15.0` salvava, porque
    // o endereço do download era montado no repositório errado.
    //
    // O mesmo recorte de `quem_publica_e_quem_atualiza_apontam_para_o_mesmo_repositorio`,
    // e comparação exata: `DATA-AND-DEV/SEELE` é prefixo de
    // `DATA-AND-DEV/SEELE-RELEASES`, e um `contains` aprovaria a volta.
    let publicar = std::fs::read_to_string(publicar()).expect("o orquestrador é legível");
    let destinos: Vec<&str> = publicar
        .split("REPOS=\"${SEELE_REPO:-")
        .nth(1)
        .and_then(|resto| resto.split('}').next())
        .expect("o publicar.sh deixou de declarar os repositórios das versões")
        .split_whitespace()
        .collect();

    for (arquivo, nome) in [
        ("install.sh", "REPO_DAS_VERSOES"),
        ("install.ps1", "$repoDasVersoes"),
    ] {
        let texto = std::fs::read_to_string(raiz().join(arquivo))
            .unwrap_or_else(|erro| panic!("{arquivo} tem que ser legível: {erro}"));
        let valor = valor_atribuido(&texto, nome).unwrap_or_else(|| {
            panic!("{arquivo} deixou de declarar {nome}, e este guarda não sabe de onde ele baixa")
        });
        assert!(
            destinos.contains(&valor.as_str()),
            "{arquivo} baixa de «{valor}», e o publicar.sh publica em {destinos:?}: a linha \
             do README instalaria uma versão que ninguém mais publica"
        );

        // E é ela que monta o endereço da API e o do download: declarar a casa
        // certa e montar a URL com outra seria o mesmo defeito, escondido.
        let codigo = sem_comentario(&texto);
        let enderecos: Vec<&str> = codigo
            .lines()
            .filter(|linha| {
                linha.contains("api.github.com/repos/") || linha.contains("/releases/download/")
            })
            .collect();
        assert!(
            enderecos.len() >= 2,
            "{arquivo} deixou de montar o endereço da API e o do download, e este guarda \
             não tem o que conferir: {enderecos:?}"
        );
        for linha in enderecos {
            assert!(
                linha.contains(nome),
                "{arquivo} monta um endereço de versão sem {nome}:\n  {}",
                linha.trim()
            );
        }
    }
}

/// Um `install.sh` de verdade rodando contra uma versão de mentira, servida
/// por `file://` de um diretório temporário: sem rede, e sem tocar no `PATH`
/// de quem roda o teste, a não ser pelos dublês que ele pedir.
#[cfg(unix)]
struct Instalador {
    base: PathBuf,
}

#[cfg(unix)]
impl Instalador {
    fn novo() -> Instalador {
        let base = std::env::temp_dir().join(format!(
            "seele-install-{}-{}",
            std::process::id(),
            CONTADOR.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("versao")).expect("a bancada tem que ser criável");
        Instalador { base }
    }

    fn versao(&self) -> PathBuf {
        self.base.join("versao")
    }

    fn instalado(&self) -> PathBuf {
        self.base.join("bin/seeled")
    }

    /// Publica na versão de mentira o pacote de um sistema, com um `seeled`
    /// de mentira dentro, e devolve os bytes dele.
    fn publicar_pacote(&self, sistema: &str) -> Vec<u8> {
        let conteudo = self.base.join("conteudo");
        let seeled = b"#!/bin/sh\necho 'seeled de mentira'\n".to_vec();
        std::fs::create_dir_all(&conteudo).expect("a pasta do conteúdo é criável");
        std::fs::write(conteudo.join("seeled"), &seeled).expect("o seeled é gravável");
        let pacote = self
            .versao()
            .join(format!("seele-cli-9.9.9-{sistema}.tar.gz"));
        let tar = Command::new("tar")
            .arg("-czf")
            .arg(&pacote)
            .arg("-C")
            .arg(&conteudo)
            .arg("seeled")
            .output()
            .expect("o tar tem que executar");
        assert!(
            tar.status.success(),
            "não consegui montar o pacote de mentira:\n{}",
            String::from_utf8_lossy(&tar.stderr)
        );
        seeled
    }

    /// A soma SHA-256 de um arquivo da versão, por quem a máquina tiver.
    fn soma(&self, nome: &str) -> String {
        let arquivo = self.versao().join(nome);
        let saida = Command::new("shasum")
            .arg("-a")
            .arg("256")
            .arg(&arquivo)
            .output()
            .or_else(|_| Command::new("sha256sum").arg(&arquivo).output())
            .expect("esta máquina tem que ter shasum ou sha256sum");
        String::from_utf8_lossy(&saida.stdout)
            .split_whitespace()
            .next()
            .expect("o somador devolve a soma")
            .to_owned()
    }

    fn somas(&self, linhas: &str) {
        std::fs::write(self.versao().join("SHA256SUMS"), linhas).expect("o SHA256SUMS é gravável");
    }

    /// Roda o `install.sh`. Com `maquina`, o `uname` e o `sysctl` viram dublês
    /// que respondem o sistema, a arquitetura e o `hw.optional.arm64` pedidos.
    fn rodar(&self, maquina: Option<(&str, &str, &str)>) -> (i32, String) {
        self.rodar_contra(&format!("file://{}", self.versao().display()), maquina)
    }

    /// O mesmo, baixando de outra base: a de uma rede que não responde, por
    /// exemplo.
    fn rodar_contra(&self, base: &str, maquina: Option<(&str, &str, &str)>) -> (i32, String) {
        let mut comando = Command::new("sh");
        comando
            .arg(raiz().join("install.sh"))
            .env("SEELE_VERSION", "v9.9.9")
            .env("SEELE_BASE", base)
            .env("SEELE_BIN", self.base.join("bin"));
        if let Some((sistema, arquitetura, arm64)) = maquina {
            let ferramentas = self.base.join("ferramentas");
            escrever(
                &ferramentas.join("uname"),
                &format!(
                    "#!/bin/sh\ncase \"${{1:-}}\" in\n    -m) echo '{arquitetura}' ;;\n    \
                     *) echo '{sistema}' ;;\nesac\n"
                ),
                true,
            );
            escrever(
                &ferramentas.join("sysctl"),
                &format!("#!/bin/sh\nprintf '%s\\n' '{arm64}'\n"),
                true,
            );
            let caminho = std::env::var("PATH").unwrap_or_default();
            comando.env("PATH", format!("{}:{caminho}", ferramentas.display()));
        }
        Self::executar(comando)
    }

    /// Roda o comando e devolve o código de saída e as duas saídas, a padrão
    /// seguida do erro.
    fn executar(mut comando: Command) -> (i32, String) {
        let saida = comando.output().expect("o sh tem que executar");
        (
            saida.status.code().unwrap_or(-1),
            format!(
                "{}{}",
                String::from_utf8_lossy(&saida.stdout),
                String::from_utf8_lossy(&saida.stderr)
            ),
        )
    }

    /// Roda o `install.sh` como num Mac Apple Silicon cujo `PATH` não tem o
    /// `sysctl`: só o dublê do `uname` (Darwin, arm64) e os dois diretórios
    /// onde o macOS guarda o que o script usa. O `sysctl` de verdade mora em
    /// `/usr/sbin`, que não está aqui, e é o script que tem de achá-lo.
    ///
    /// Sem dublê de `sysctl` de propósito: quem responde é o da máquina, e é
    /// isso que o teste que usa isto quer provar.
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    fn rodar_num_mac_sem_o_sysctl_no_caminho(&self) -> (i32, String) {
        let ferramentas = self.base.join("ferramentas");
        escrever(
            &ferramentas.join("uname"),
            "#!/bin/sh\ncase \"${1:-}\" in\n    -m) echo 'arm64' ;;\n    *) echo 'Darwin' ;;\nesac\n",
            true,
        );
        let mut comando = Command::new("sh");
        comando
            .arg(raiz().join("install.sh"))
            .env("SEELE_VERSION", "v9.9.9")
            .env("SEELE_BASE", format!("file://{}", self.versao().display()))
            .env("SEELE_BIN", self.base.join("bin"))
            .env("PATH", format!("{}:/usr/bin:/bin", ferramentas.display()));
        Self::executar(comando)
    }
}

#[cfg(unix)]
impl Drop for Instalador {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

#[cfg(unix)]
#[test]
fn o_instalador_de_uma_linha_confere_a_lista_de_somas_antes_de_baixar_o_pacote() {
    // **A v0.15.0 não publica pacote do Linux** (medido em 04/10/2026), e o
    // `install.sh` descobria isso baixando o pacote primeiro: a falha dizia «não
    // consegui baixar», que não diz se foi a rede, o nome ou a versão. A lista de somas
    // sai em todo release e diz o que ele publica — lida antes, ela responde a
    // pergunta certa, com a saída certa: compilar do código.
    let instalador = Instalador::novo();
    instalador.somas(
        "0000000000000000000000000000000000000000000000000000000000000000  \
         seele-cli-9.9.9-windows-x86_64.zip\n",
    );

    let (estado, texto) = instalador.rodar(None);

    assert_ne!(
        estado, 0,
        "o install.sh instalou de uma versão que não publica pacote para este sistema:\n{texto}"
    );
    assert!(
        texto.contains("não publica o servidor para"),
        "o install.sh não disse que a versão não publica o servidor para este sistema — a \
         lista de somas não foi lida antes do pacote:\n{texto}"
    );
    assert!(
        !instalador.instalado().exists(),
        "a recusa deixou um seeled instalado:\n{texto}"
    );
}

#[cfg(unix)]
#[test]
fn sem_rede_o_instalador_nao_diz_que_a_versao_nao_publica_somas_nem_manda_baixar_sem_conferir() {
    // A lista de somas é o primeiro download, e por isso é ela que topa com a
    // rede fora. Uma frase só para «não achei» e «não falei com ninguém» dizia
    // «este release não publica SHA256SUMS» a quem estava sem rede, e mandava
    // baixar manualmente sem conferir. A porta 9 de 127.0.0.1 recusa a conexão
    // sem sair desta máquina.
    let instalador = Instalador::novo();

    let (estado, texto) = instalador.rodar_contra("http://127.0.0.1:9/v9.9.9", None);

    assert_ne!(
        estado, 0,
        "sem rede, o install.sh não pode terminar bem:\n{texto}"
    );
    assert!(
        texto.contains("não consegui falar com"),
        "sem rede, o install.sh não disse que não conseguiu falar com quem publica:\n{texto}"
    );
    assert!(
        !texto.contains("Baixe manualmente") && !texto.contains("não publica"),
        "sem rede, o install.sh culpou a versão e mandou baixar sem conferir:\n{texto}"
    );

    // E a versão que não existe continua dita como tal, com o caminho de baixar
    // à mão só para ela.
    let (estado, texto) = instalador.rodar(None);

    assert_ne!(
        estado, 0,
        "uma versão sem lista de somas não pode instalar:\n{texto}"
    );
    assert!(
        texto.contains("não existe ali, ou não publica a lista de somas"),
        "a versão sem SHA256SUMS não foi dita como uma versão que não existe ali:\n{texto}"
    );
}

#[cfg(unix)]
#[test]
fn o_instalador_de_uma_linha_instala_quando_a_soma_confere() {
    // A ordem nova — a lista de somas antes do pacote — não pode custar o
    // caminho que funciona. Num Mac Apple Silicon de mentira, com o pacote
    // publicado e a soma certa, ele instala.
    //
    // E também sob Rosetta: ali o `uname -m` diz x86_64 num Mac Apple Silicon,
    // e quem decide é o `hw.optional.arm64`. Uma conferência pelo `uname -m`
    // recusaria a máquina certa.
    for (arquitetura, como) in [("arm64", "nativo"), ("x86_64", "sob Rosetta")] {
        let instalador = Instalador::novo();
        let seeled = instalador.publicar_pacote("macos");
        let soma = instalador.soma("seele-cli-9.9.9-macos.tar.gz");
        instalador.somas(&format!("{soma}  seele-cli-9.9.9-macos.tar.gz\n"));

        let (estado, texto) = instalador.rodar(Some(("Darwin", arquitetura, "1")));

        assert_eq!(
            estado, 0,
            "num Mac Apple Silicon {como}, com o pacote publicado e a soma certa, o \
             install.sh não instalou:\n{texto}"
        );
        assert_eq!(
            std::fs::read(instalador.instalado()).ok(),
            Some(seeled),
            "num Mac Apple Silicon {como}, o seeled instalado não é o que estava no \
             pacote:\n{texto}"
        );
    }
}

#[cfg(unix)]
#[test]
fn uma_maquina_sem_pacote_da_arquitetura_dela_recebe_a_frase_de_compilar() {
    // O tar do macOS sai da arquitetura de quem compila (`empacotar/macos.sh`
    // empacota o `seeled` do alvo daquela máquina), e quem publica compila
    // num Mac Apple Silicon. Num Mac Intel ele não roda, e o install.sh o
    // instalava assim mesmo.
    //
    // A conferência é pelo `hw.optional.arm64`, e não pelo `uname -m`: num
    // terminal sob Rosetta, o `uname -m` de um Mac Apple Silicon diz x86_64, e
    // recusaria a máquina certa. Num Mac Intel, o `sysctl -in` devolve vazio.
    for (sistema, arquitetura, arm64, pacote) in [
        ("Darwin", "x86_64", "", "macos"),
        ("Linux", "aarch64", "", "linux"),
    ] {
        let instalador = Instalador::novo();
        instalador.publicar_pacote(pacote);
        let nome = format!("seele-cli-9.9.9-{pacote}.tar.gz");
        let soma = instalador.soma(&nome);
        instalador.somas(&format!("{soma}  {nome}\n"));

        let (estado, texto) = instalador.rodar(Some((sistema, arquitetura, arm64)));

        assert_ne!(
            estado, 0,
            "{sistema} {arquitetura}: o install.sh instalou um pacote de outra arquitetura:\n{texto}"
        );
        assert!(
            texto.contains("Compile do código-fonte")
                && texto.contains("git clone https://github.com/DATA-AND-DEV/SEELE "),
            "{sistema} {arquitetura}: a recusa não diz como compilar do código:\n{texto}"
        );
        assert!(
            !instalador.instalado().exists(),
            "{sistema} {arquitetura}: a recusa deixou um seeled instalado:\n{texto}"
        );
    }
}

/// **O `sysctl` mora em `/usr/sbin`, e um `curl | sh` nem sempre o tem no `PATH`.**
///
/// Com um `PATH` sem ele — o de um `sh -c` mínimo, o de um contêiner, o de um
/// `env -i` —, o comando não era achado, o `2>/dev/null || true` engolia o erro
/// e devolvia vazio, e o vazio é a resposta de um Mac Intel: um Mac Apple
/// Silicon recebia «este Mac é Intel» e a frase de compilar, sem que nada dissesse
/// que o `sysctl` nem tinha rodado.
///
/// Este roda o script de verdade: o `uname` é dublê (Darwin arm64) e o `PATH`
/// não tem o `sysctl`, que é o da máquina. **Só roda num Mac Apple Silicon**,
/// porque é lá que o `sysctl` de `/usr/sbin` responde `1`; nas outras máquinas
/// quem guarda é o teste de texto logo abaixo.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn um_mac_apple_silicon_sem_o_sysctl_no_caminho_ainda_e_apple_silicon() {
    for onde in ["/usr/bin/sysctl", "/bin/sysctl"] {
        assert!(
            !std::path::Path::new(onde).exists(),
            "o `sysctl` apareceu em {onde}, dentro do `PATH` que este teste monta sem ele: \
             o teste não prova mais nada"
        );
    }
    assert!(
        std::path::Path::new("/usr/sbin/sysctl").exists(),
        "esta máquina não tem o `sysctl` em /usr/sbin, e o script não tem onde achá-lo"
    );
    let instalador = Instalador::novo();
    let seeled = instalador.publicar_pacote("macos");
    let soma = instalador.soma("seele-cli-9.9.9-macos.tar.gz");
    instalador.somas(&format!("{soma}  seele-cli-9.9.9-macos.tar.gz\n"));

    let (estado, texto) = instalador.rodar_num_mac_sem_o_sysctl_no_caminho();

    assert!(
        !texto.contains("este Mac é Intel"),
        "o install.sh chamou de Intel um Mac Apple Silicon cujo PATH não tem o `sysctl`: o \
         comando não foi achado, o erro foi engolido e o vazio virou a resposta de um Intel:\n{texto}"
    );
    assert_eq!(
        estado, 0,
        "num Mac Apple Silicon sem o `sysctl` no PATH, com o pacote publicado e a soma certa, o \
         install.sh não instalou:\n{texto}"
    );
    assert_eq!(
        std::fs::read(instalador.instalado()).ok(),
        Some(seeled),
        "o seeled instalado não é o que estava no pacote:\n{texto}"
    );
}

/// O mesmo defeito, para toda máquina: a chamada do `sysctl` no `install.sh`
/// acrescenta `/usr/sbin` ao `PATH` **depois** do que a pessoa já tem, e não
/// chama `/usr/sbin/sysctl` por caminho absoluto.
///
/// O fim do `PATH`, e não o começo nem o caminho absoluto, porque o dublê que
/// `Instalador::rodar_contra` põe na frente tem de continuar interceptando: um
/// `sysctl` chamado por caminho absoluto responderia a máquina de quem roda o
/// teste, e os testes de Rosetta e de Intel deixariam de provar o que dizem.
#[test]
fn a_chamada_do_sysctl_no_instalador_alcanca_o_usr_sbin_depois_do_path_da_pessoa() {
    let texto = std::fs::read_to_string(raiz().join("install.sh"))
        .expect("o install.sh tem que ser legível");
    let codigo = sem_comentario(&texto);
    let chamadas: Vec<&str> = codigo
        .lines()
        .filter(|linha| linha.contains("sysctl"))
        .collect();
    assert!(
        !chamadas.is_empty(),
        "o install.sh deixou de chamar o `sysctl`, e este guarda não tem o que conferir: a \
         arquitetura do Mac passou a ser decidida de outro jeito"
    );
    for linha in chamadas {
        let linha = linha.trim();
        assert!(
            linha.contains("/usr/sbin"),
            "a chamada do `sysctl` não alcança /usr/sbin, onde ele mora no macOS: com um PATH \
             que não o tem, o comando não é achado, o `|| true` engole o erro e um Mac Apple \
             Silicon recebe «este Mac é Intel»:\n  {linha}"
        );
        assert!(
            !linha.contains("/usr/sbin/sysctl"),
            "a chamada do `sysctl` usa o caminho absoluto, e o dublê dos testes deixa de \
             interceptá-la:\n  {linha}"
        );
        let path = linha.find("$PATH");
        let usr_sbin = linha.find("/usr/sbin");
        assert!(
            path.zip(usr_sbin)
                .is_some_and(|(path, usr_sbin)| path < usr_sbin),
            "o /usr/sbin vem antes do `$PATH` da pessoa, e não depois dele: o `sysctl` de lá \
             passaria na frente do dublê dos testes, e de qualquer outro que ela tenha posto \
             de propósito:\n  {linha}"
        );
    }
}

#[test]
fn a_versao_sai_em_todas_as_casas_listadas_numa_execucao_so() {
    // **Compilar uma vez, publicar quantas casas houver.**
    //
    // Rodar o script uma vez por casa daria o mesmo resultado e custaria outra
    // hora e meia de Linux — e, pior, os pacotes da segunda volta seriam outros
    // arquivos, com outras somas, para o mesmo número de versão.
    //
    // As casas são de mentira de propósito. Este teste prova o **mecanismo**, e
    // o mecanismo tem que sobreviver à decisão de quantas casas existem hoje;
    // qual é a lista padrão é assunto de `a_casa_padrao_e_so_a_das_versoes`, e
    // essa lista já mudou uma vez.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(
        &["1.2.3", "--sem-bateria"],
        &[("SEELE_REPO", "casa/nova casa/velha")],
    );

    assert_eq!(
        saida.estado, 0,
        "a publicação tinha que ir até o fim:\n{}",
        saida.texto
    );
    for casa in ["casa/nova", "casa/velha"] {
        assert!(
            saida.diario.contains(&format!("repos/{casa}/releases\n")),
            "não criou o release em {casa}; uma casa listada e não servida é \
             pior que casa nenhuma — o app procura lá:\n{}",
            saida.diario
        );
    }
}

#[test]
fn cada_casa_recebe_o_manifesto_que_aponta_para_ela_mesma() {
    // O `latest.json` carrega as URLs de download dentro dele. Servir da casa
    // antiga um manifesto que aponta para a nova manda o app buscar o pacote num
    // lugar onde ele ainda não pode chegar — e o app não diz o que houve: um
    // download que falha e uma versão que não existe são a mesma tela.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(
        &["1.2.3", "--sem-bateria"],
        &[("SEELE_REPO", "casa/nova casa/velha")],
    );

    for casa in ["casa/nova", "casa/velha"] {
        assert!(
            saida.corpos.contains(&format!(
                "https://github.com/{casa}/releases/download/v1.2.3/"
            )),
            "nenhum manifesto subiu apontando para {casa}: alguma casa recebeu o \
             latest.json da outra, e quem atualizar por ela baixa de um lugar \
             onde o arquivo não está."
        );
    }
}

#[test]
fn o_manifesto_anterior_pedido_chega_ao_manifesto_py() {
    // **Acumulado** (spec 0.16, §1). A 0.16.0 recebe o manifesto da 0.15.2,
    // que nunca foi `latest`, por `SEELE_MANIFESTO_ANTERIOR`. Um script que
    // baixasse e aceitasse a variável sem repassá-la ao `manifesto.py`
    // publicaria um manifesto sem a linha legada, e nada avisaria.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let anterior = bancada.base.join("anterior-da-0.15.2.json");
    escrever(&anterior, "{}", false);
    let anterior_texto = anterior.display().to_string();
    let saida = bancada.rodar(
        &["1.2.3", "--sem-bateria"],
        &[("SEELE_MANIFESTO_ANTERIOR", anterior_texto.as_str())],
    );
    assert!(
        saida
            .diario
            .contains(&format!("--anterior {anterior_texto}")),
        "o manifesto anterior pedido não chegou ao manifesto.py:\n{}\n{}",
        saida.diario,
        saida.texto
    );
}

#[test]
fn um_manifesto_anterior_que_nao_existe_para_o_release() {
    // Um nome errado em `SEELE_MANIFESTO_ANTERIOR` sairia como um manifesto
    // sem a linha legada. Melhor parar dizendo qual arquivo faltou.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(
        &["1.2.3", "--sem-bateria"],
        &[("SEELE_MANIFESTO_ANTERIOR", "/caminho/que/nao/existe.json")],
    );
    assert_ne!(saida.estado, 0, "seguiu com um anterior que não existe");
    assert!(
        saida.texto.contains("/caminho/que/nao/existe.json"),
        "a recusa não diz qual arquivo faltou:\n{}",
        saida.texto
    );
    assert!(
        !saida.diario.contains("manifesto-argumentos"),
        "o manifesto.py rodou assim mesmo:\n{}",
        saida.diario
    );
}

/// **Um conserto da linha legada nunca vira o `latest` do GitHub** (spec 0.16,
/// D-linha-1). Como `latest`, quem está na 0.15.1 o receberia pelo
/// atualizador, e o launcher leria o manifesto do release errado. O rascunho
/// sai com `make_latest: false`, e o fim do script lembra de desmarcar a caixa
/// ao publicar, porque a tela do GitHub pode marcá-la de novo.
#[test]
fn a_linha_legada_sai_sem_virar_a_mais_nova() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(&["1.2.3", "--sem-bateria", "--linha-legada"], &[]);
    assert_eq!(
        saida.estado, 0,
        "a rodada inteira tinha que passar:\n{}",
        saida.texto
    );
    assert!(
        saida.corpos.contains("\"make_latest\": \"false\""),
        "o rascunho da linha legada saiu podendo virar o latest:\n{}",
        saida.corpos
    );
    assert!(
        saida.texto.contains("Set as the latest release"),
        "o fim não lembra de desmarcar a caixa ao publicar:\n{}",
        saida.texto
    );
}

/// E o contrário: sem a opção, o pedido não leva `make_latest`, e o GitHub faz
/// o de sempre — a publicação mais nova vira a `latest`.
#[test]
fn sem_a_opcao_o_rascunho_e_o_de_sempre() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(&["1.2.3", "--sem-bateria"], &[]);
    assert_eq!(saida.estado, 0, "{}", saida.texto);
    assert!(
        !saida.corpos.contains("make_latest"),
        "o rascunho comum levou make_latest:\n{}",
        saida.corpos
    );
}

#[test]
fn o_atualizador_procura_so_na_casa_que_publica() {
    // **O guarda com prazo foi apagado por decisão, como ele mesmo pedia.**
    // Ele exigia `DATA-AND-DEV/SEELE` na lista do atualizador «enquanto a
    // migração durar», e dizia de si: «este teste deve ser apagado, e por
    // decisão e não por esquecimento». A decisão é a do spec da 0.16, §1, «O
    // que muda no papel»: aquele repositório parou na 0.10.0, e a 0.10.0 — a
    // ponte de quem estava na 0.9.x — continua publicada lá, com a lista de
    // dois endereços dentro dela. Quem ainda está antes disso atravessa pela
    // 0.10.0; a 0.16 não precisa mais procurar lá.
    //
    // E procurar lá tinha custo: um atualizador que acha a 0.10.0 numa casa e
    // a versão nova na outra depende da ordem da lista para não oferecer a
    // velha.
    let config: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(raiz().join("apps/seele-app/tauri.conf.json"))
            .expect("tauri.conf.json é legível"),
    )
    .expect("tauri.conf.json é JSON");
    let enderecos: Vec<&str> = config
        .pointer("/plugins/updater/endpoints")
        .and_then(serde_json::Value::as_array)
        .expect("o atualizador declara endereços")
        .iter()
        .filter_map(serde_json::Value::as_str)
        .collect();
    assert_eq!(
        enderecos,
        vec!["https://github.com/DATA-AND-DEV/SEELE-RELEASES/releases/latest/download/latest.json"],
        "o atualizador procura numa casa que não publica mais, ou não procura na que publica"
    );
}

#[test]
fn o_que_vem_do_windows_e_lido_byte_a_byte() {
    // O PowerShell manda bytes que não formam texto válido na locale desta
    // máquina, e o `sed` do BSD **aborta** ao topar com um deles: escreve «RE
    // error: illegal byte sequence» na saída de erro e não imprime mais nada,
    // enquanto o script segue como se tivesse lido.
    //
    // Onde isso alimenta uma decisão, o estrago é silencioso: o `head=` diz se o
    // Windows está no commit deste release, e um valor vazio por sed abortado é
    // indistinguível de um Windows no commit errado. Sob `LC_ALL=C` não existe
    // sequência ilegal — byte é byte, e é tudo o que se precisa para achar um
    // prefixo ASCII.
    //
    // Este guarda é de texto, e por isso limitado: ele prende o `LC_ALL=C` no
    // lugar, não prova que a leitura funciona. Provar pediria uma máquina Windows
    // de verdade mandando bytes de verdade, e ela não cabe num teste.
    let script = std::fs::read_to_string(raiz().join("empacotar/publicar.sh"))
        .expect("empacotar/publicar.sh é legível");

    for linha in script.lines() {
        if !linha.contains("$cw_") {
            continue;
        }
        for ferramenta in ["| sed", "| tr"] {
            if linha.contains(ferramenta)
                && !linha.contains(&format!("| LC_ALL=C {}", &ferramenta[2..]))
            {
                panic!(
                    "esta linha lê a saída do Windows sem LC_ALL=C:\n  {}\n\
                     Um byte que não é UTF-8 aborta a leitura sem que o script \
                     perceba, e o que ele decide depois vem de um valor vazio.",
                    linha.trim()
                );
            }
        }
    }
}

#[test]
fn a_bateria_formata_o_workspace_inteiro_e_nao_a_raiz_vazia() {
    // A raiz é um workspace virtual: não tem alvo nenhum para formatar. Sem
    // `--all`, `cargo fmt --manifest-path <raiz>` responde «Failed to find
    // targets» e **sai com erro** — que o script lia como «o código não está
    // formatado», mandando quem publica rodar um `cargo fmt` que não tinha nada
    // para fazer.
    //
    // Custou uma execução inteira, com o Windows já levado ao commit, para
    // descobrir que a queixa não tinha relação com o motivo.
    let script = std::fs::read_to_string(raiz().join("empacotar/publicar.sh"))
        .expect("empacotar/publicar.sh é legível");
    let linha = script
        .lines()
        .find(|linha| linha.contains("cargo fmt") && linha.contains("--check"))
        .expect("a bateria deixou de conferir a formatação");
    assert!(
        linha.contains("--all"),
        "o `cargo fmt` da bateria perdeu o `--all`.\n  {}\n\
         Na raiz de um workspace virtual ele não acha alvo nenhum, sai com erro, \
         e o script culpa a formatação por algo que nunca foi conferido.",
        linha.trim()
    );
}

#[test]
fn a_linha_da_mudanca_e_uma_frase_e_nao_uma_tabela() {
    // Antes, cada linha saía como `- **sessao** — o canal ganha por onde ser
    // renomeado`, e um guarda chamado `o_escopo_aparece_ao_lado_do_assunto`
    // exigia esse negrito — este teste é a revogação dele, não um descuido.
    //
    // `sessao` é jargão desta casa: quem baixa o SEELE não sabe o
    // que é, e uma coluna de rótulos antes de cada frase atrapalha justamente
    // quem a página existe para atender. O escopo continua decidindo a seção,
    // que é para o que ele serve.
    let texto = notas("feat(sessao): o canal ganha por onde ser renomeado\n");

    assert!(
        texto.contains("- O canal ganha por onde ser renomeado."),
        "a linha tem que ler como frase: maiúscula no começo, ponto no fim:\n{texto}"
    );
    assert!(
        !texto.contains("**sessao**") && !texto.contains("sessao"),
        "o nome do escopo é jargão de quem escreve, não de quem lê:\n{texto}"
    );
}

#[test]
fn quem_ja_terminava_em_pontuacao_nao_ganha_outro_ponto() {
    // Um assunto que já é frase inteira não vira `frase?.`, que é o tipo de
    // detalhe que denuncia que a página foi montada por um script descuidado.
    let texto = notas("fix(app): e agora, quem paga a conta?\n");

    assert!(
        texto.contains("E agora, quem paga a conta?\n"),
        "não se empilha ponto em cima de pontuação:\n{texto}"
    );
    assert!(
        !texto.contains("?."),
        "e muito menos os dois juntos:\n{texto}"
    );
}

#[test]
fn um_escopo_de_varias_palavras_acha_o_que_conhece_dentro() {
    // `fix(som da tela)` e `fix(supply-chain, testes)` são commits reais deste
    // repositório. A tabela não vai listar frases — seriam infinitas —, e antes
    // disto essas linhas produziam um aviso por palavra: `som`, `da`, `tela`.
    // Dois desses nomes estão na tabela desde sempre, e o aviso os acusava de
    // não estarem.
    let mut filho = Command::new(interpretador())
        .arg(publicar())
        .arg("--notas")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("o orquestrador tem que executar");
    if let Some(entrada) = filho.stdin.as_mut() {
        use std::io::Write;
        let _ = entrada.write_all(
            b"fix(som da tela): o loopback pergunta o formato ao lado certo\n\
              fix(supply-chain, testes): o cargo deny volta ao verde\n",
        );
    }
    let saida = filho.wait_with_output().expect("o filho termina");
    let texto = String::from_utf8_lossy(&saida.stdout);
    let erro = String::from_utf8_lossy(&saida.stderr);

    for palavra in ["«som»", "«da»", "«tela»", "«testes»"] {
        assert!(
            !erro.contains(palavra),
            "{palavra} saiu da quebra de um escopo de várias palavras, e a \
             tabela conhece o que importa dentro dele:\n{erro}"
        );
    }

    let (em_cima, embaixo) = texto
        .split_once("## Por baixo")
        .unwrap_or_else(|| panic!("as duas seções têm que existir:\n{texto}"));
    assert!(
        em_cima.contains("pergunta o formato ao lado certo"),
        "«som da tela» é `tela`, e `tela` é produto:\n{texto}"
    );
    assert!(
        embaixo.contains("cargo deny volta ao verde"),
        "«supply-chain, testes» é `testes`, e `testes` é ferramenta:\n{texto}"
    );
}

#[test]
fn o_corpo_do_release_lista_os_commits_da_mesma_faixa_que_resume() {
    // O resumo curado escolhe: só `feat` e `fix`, agrupados. É o que quase todo
    // mundo quer ler, e é exatamente o que não serve para quem foi mandado
    // investigar alguma coisa — essa pessoa precisa da lista inteira.
    //
    // As duas têm que sair da **mesma** faixa. Se uma resume `$FAIXA` e a outra
    // lista outra coisa, a página fica dizendo duas verdades diferentes sobre a
    // mesma versão, e ninguém percebe até já estar publicada.
    let texto = std::fs::read_to_string(publicar()).expect("o orquestrador tem que ser legível");

    assert!(
        texto.contains("changelog_dos_commits \"$FAIXA\""),
        "o corpo do release tem que listar os commits da faixa que ele resume"
    );
    // O resumo lê os assuntos da faixa em dois lugares — a conferência, que só
    // avisa, e o corpo, que monta — e lê num `$(…)`, e não num pipe, para que o
    // status do git possa ser testado. As duas leituras são da mesma faixa, e
    // cada uma entrega o que leu ao `resumir_assuntos`.
    let codigo = sem_comentario(&texto);
    let leitura = "log --no-merges --format='%s' \"$FAIXA\")";
    assert_eq!(
        codigo.matches(leitura).count(),
        2,
        "o resumo tem que sair da mesma faixa nas duas leituras (conferência e corpo), cada uma \
         lida num `$(…)` com o status testado"
    );
    for variavel in ["cn_assuntos", "assuntos"] {
        assert!(
            codigo.contains(&format!("{variavel}=$(git -C \"$RAIZ\" {leitura}"))
                && codigo.contains(&format!("resumir_assuntos \"${variavel}\"")),
            "o resumo lê os assuntos da faixa em `{variavel}` e não os entrega ao \
             `resumir_assuntos`: a página resumiria outra coisa que não a faixa que lista"
        );
    }
}

#[test]
fn a_casa_padrao_e_so_a_das_versoes_e_a_ponte_fica_registrada() {
    // **A migração terminou do lado de quem publica.**
    //
    // Até a 0.10.0 este script subia cada versão nas duas casas, porque o
    // endereço de atualização é gravado dentro do app instalado e quem tinha o
    // SEELE de antes só conhecia a antiga. A 0.10.0 é a versão que carrega a
    // lista com os dois endereços, e ela saiu nas duas: quem está em 0.9.x acha
    // a 0.10.0 na casa antiga, instala, e a partir dali procura na casa nova.
    //
    // Isso deixa uma condição pendurada num release, que é o pior lugar para
    // guardar uma condição — ninguém a lê antes de arrumar a casa. Ela fica
    // escrita aqui: **apagar a 0.10.0 de `DATA-AND-DEV/SEELE` corta a ponte**, e
    // quem estiver em 0.9.x para de receber atualização sem nunca saber, porque
    // um atualizador que não acha nada não distingue «não há versão nova» de
    // «olhei no lugar errado».
    let texto = std::fs::read_to_string(publicar()).expect("o orquestrador tem que ser legível");

    let linha = texto
        .lines()
        .find(|l| l.starts_with("REPOS="))
        .unwrap_or_else(|| panic!("o orquestrador tem que dizer onde publica"));
    assert!(
        linha.contains("DATA-AND-DEV/SEELE-RELEASES"),
        "a casa das versões é para onde o app aponta desde a 0.10.0: {linha}"
    );
    assert!(
        !linha.contains("DATA-AND-DEV/SEELE "),
        "publicar de novo na casa do código republicaria a versão num lugar que \
         só existe para a ponte da 0.10.0: {linha}"
    );

    assert!(
        texto.contains("0.10.0 tem que continuar publicada em `DATA-AND-DEV/SEELE`"),
        "a condição que segura a ponte tem que estar escrita ao lado da decisão \
         que depende dela, e não só no release que ela protege"
    );
}

#[test]
fn um_ganho_de_desempenho_e_mudanca_que_a_pessoa_sente() {
    // `perf` ficava de fora, e a 0.10.1 mostrou o custo: «a carga passa a ser
    // comprimida com brotli» é um instalador 4,3 MB menor, baixado de novo a
    // cada atualização por todo mundo. Isso é exatamente o que a página existe
    // para contar — não é arrumação interna, é o plano de dados de quem instala.
    let texto = notas("perf(instalador): a carga passa a ser comprimida com brotli\n");

    let em_cima = texto.split("## Por baixo").next().unwrap_or_default();
    assert!(
        em_cima.contains("A carga passa a ser comprimida com brotli."),
        "um `perf` de produto lidera, como um `feat`:\n{texto}"
    );
}

#[test]
fn uma_entrega_com_so_o_lixo_do_finder_para_antes_de_publicar() {
    // **Isto aconteceu, e o guarda que devia pegá-lo estava lá.**
    //
    // Ele contava arquivos com `find -type f`, e um `.DS_Store` é um arquivo.
    // Uma `entrega/` sem nenhum pacote passava inteira por ele, e a publicação
    // morria três passos adiante em «`shasum: *: No such file or directory`» —
    // o `*` que não casou com nada, porque glob de shell não pega ponto-arquivo.
    // Duas contagens diferentes da mesma pasta: quem lia o erro ficava sabendo
    // do glob antes de saber da pasta vazia.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    std::fs::create_dir_all(bancada.repo.join("entrega")).expect("entrega/ tem que existir");
    escrever(&bancada.repo.join("entrega/.DS_Store"), "lixo\n", false);

    let saida = bancada.rodar(
        &["1.2.3", "--sem-bateria", "--pular", "macos,windows,linux"],
        &[],
    );

    assert_ne!(
        saida.estado, 0,
        "um release sem pacote nenhum não pode ser criado:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("não há nenhum pacote em entrega/"),
        "a recusa tem que falar da pasta, que é o problema:\n{}",
        saida.texto
    );
    assert!(
        !saida.texto.contains("shasum"),
        "o nome da ferramenta que tropeçou não é o assunto, e falar dele primeiro \
         manda quem lê investigar a ferramenta errada:\n{}",
        saida.texto
    );
    assert!(
        saida.diario.is_empty() || !saida.diario.contains("/releases\n"),
        "e nada pode ter ido ao GitHub antes da recusa:\n{}",
        saida.diario
    );
}

#[test]
fn a_versao_publicada_deixa_marca_no_repositorio_do_codigo() {
    // **Sem a tag, o changelog da versão seguinte repete esta.**
    //
    // O release nasce rascunho em `DATA-AND-DEV/SEELE-RELEASES`, e um rascunho
    // do GitHub não cria tag. Publicá-lo cria a tag **lá**, apontando para o
    // `main` daquele repositório — que não é o histórico do código e não serve
    // como ponta de faixa.
    //
    // O efeito medido em 03/09/2026: a única tag `v0.10*` que existia era a
    // `v0.10.0`, e `tag_anterior` para uma 0.10.3 respondia `v0.10.0`. A página
    // sairia com 55 commits, repetindo tudo que a 0.10.1 e a 0.10.2 já tinham
    // contado. Relatado assim: «você tem errado muito as versões, toma cuidado
    // em escrever changelog errado» — e não era descuido de quem escreve: saía
    // sozinho.
    let texto = std::fs::read_to_string(publicar()).expect("o orquestrador tem que ser legível");

    assert!(
        texto.contains("git -C \"$RAIZ\" tag -a \"v$VERSAO\" \"$COMMIT\""),
        "a publicação deixou de marcar o commit que virou esta versão, e a \
         faixa do changelog seguinte volta a começar na versão errada"
    );
    assert!(
        texto.contains("push -q origin \"v$VERSAO\""),
        "a marca fica só na máquina de quem publicou, e a próxima publicação de \
         outra máquina não a encontra"
    );

    // E ela é criada **depois** do release. Uma tag empurrada antes afirmaria
    // uma versão que talvez não suba.
    let cria_release = texto
        .find("criando o rascunho de v$VERSAO")
        .unwrap_or(usize::MAX);
    let marca = texto
        .find("marcando v$VERSAO no repositório do código")
        .unwrap_or(usize::MAX);
    assert!(
        cria_release < marca,
        "a tag é criada antes de a página existir, e passa a afirmar uma versão \
         que talvez não suba"
    );

    // Repetir a publicação é normal; repeti-la de outro commit não é. Uma tag
    // que muda de commit apaga a resposta a «de onde saiu aquela versão».
    assert!(
        texto.contains("já está marcada aqui, em $TAG_ATUAL"),
        "publicar a mesma versão de outro commit deixou de ser recusado"
    );
}

#[test]
fn a_bateria_confere_aviso_de_seguranca_e_nao_so_licenca() {
    // **A conferência existia e ninguém a rodava.**
    //
    // O `deny.toml` tem a seção de advisories desde sempre, com a disciplina
    // escrita nela — «no vulnerability is ignored» — e a `specs/08-seguranca.md`
    // citada no cabeçalho: «cargo deny and cargo audit in CI, failing the build
    // on a known vulnerability». A bateria rodava só `check licenses`.
    //
    // O custo apareceu quando alguém perguntou se o SEELE é seguro: `rtrb 0.3.4`
    // estava na árvore com uma dupla liberação publicada (RUSTSEC-2026-0274) e
    // não notada. Não era alcançável — o anel só carrega `f32` —, mas ninguém
    // sabia, porque ninguém tinha olhado.
    let texto = std::fs::read_to_string(publicar()).expect("o orquestrador tem que ser legível");

    assert!(
        texto.contains("cargo deny check advisories"),
        "a bateria voltou a conferir só licenças, e um aviso de segurança novo \
         passa a chegar pela pergunta de alguém em vez de pela publicação"
    );

    // Depois das licenças: uma licença nova é decisão de quem publica, um aviso
    // de segurança é notícia do mundo, e a notícia é a que merece ser lida por
    // último.
    let licencas = texto
        .find("cargo deny check licenses")
        .unwrap_or(usize::MAX);
    let avisos = texto
        .find("cargo deny check advisories")
        .unwrap_or(usize::MAX);
    assert!(
        licencas < avisos,
        "a ordem inverteu: o aviso de segurança deixou de ser a última coisa lida"
    );
}

/// Os comandos de `run:` de uma linha do `ci.yml`, sem comentário.
///
/// Um passo de várias linhas (`run: |`) não entra, e os que este arquivo
/// guarda são todos de uma linha só: é o que deixa o guarda ler o comando, e
/// não a prosa que o explica.
fn comandos_do_ci() -> Vec<String> {
    comandos_do_workflow(".github/workflows/ci.yml")
}

/// Como [`comandos_do_ci`], para qualquer workflow.
fn comandos_do_workflow(arquivo: &str) -> Vec<String> {
    let ci = std::fs::read_to_string(raiz().join(arquivo))
        .unwrap_or_else(|erro| panic!("{arquivo} é legível: {erro}"));
    sem_comentario(&ci)
        .lines()
        .filter_map(|linha| {
            let linha = linha.trim();
            let linha = linha.strip_prefix("- ").unwrap_or(linha).trim_start();
            linha
                .strip_prefix("run:")
                .map(|comando| comando.trim().to_owned())
        })
        .filter(|comando| !comando.is_empty() && comando != "|")
        .collect()
}

/// Os nomes dos `[[bin]]` de `fuzz/Cargo.toml`: os alvos de fuzz.
fn alvos_do_fuzz() -> Vec<String> {
    let manifesto = std::fs::read_to_string(raiz().join("fuzz/Cargo.toml"))
        .expect("o fuzz/Cargo.toml é legível");
    let mut alvos = Vec::new();
    let mut num_bin = false;
    for linha in manifesto.lines().map(str::trim) {
        if linha.starts_with('[') {
            num_bin = linha == "[[bin]]";
            continue;
        }
        if !num_bin {
            continue;
        }
        if let Some(valor) = linha
            .strip_prefix("name")
            .map(str::trim_start)
            .and_then(|resto| resto.strip_prefix('='))
        {
            alvos.push(valor.trim().trim_matches('"').to_owned());
        }
    }
    alvos
}

/// Os passos de um job do `ci.yml`, cada um como as linhas dele — sem comentário
/// e sem o recuo, com o `- ` do primeiro passo já tirado.
///
/// Existe ao lado de [`comandos_do_ci`] porque ela só lê o `run:` de uma linha, e
/// um passo `uses:` com `if:` e `with:` — o do `upload-artifact` — não é um
/// comando. O job vai da linha `  <job>:` até a próxima linha com o recuo de um
/// job, e cada passo, da linha `      - ` que o abre até a próxima igual.
fn passos_do_job_do_ci(job: &str) -> Vec<Vec<String>> {
    let ci = std::fs::read_to_string(raiz().join(".github/workflows/ci.yml"))
        .expect("o ci.yml é legível");
    let ci = sem_comentario(&ci);
    let cabecalho = format!("  {job}:");
    let mut passos: Vec<Vec<String>> = Vec::new();
    let mut dentro = false;
    for linha in ci.lines().map(str::trim_end) {
        if linha.trim().is_empty() {
            continue;
        }
        if linha == cabecalho {
            dentro = true;
            continue;
        }
        if !dentro {
            continue;
        }
        // Dois espaços ou menos: o próximo job, ou outra seção de topo.
        if !linha.starts_with("   ") {
            break;
        }
        if let Some(abre) = linha.strip_prefix("      - ") {
            passos.push(vec![abre.trim().to_owned()]);
        } else if let Some(passo) = passos.last_mut() {
            passo.push(linha.trim().to_owned());
        }
    }
    passos
}

/// O comando do `run:` de um passo de [`passos_do_job_do_ci`], se ele tem um.
fn comando_do_passo(passo: &[String]) -> Option<&str> {
    passo
        .iter()
        .find_map(|linha| linha.strip_prefix("run:").map(str::trim))
}

/// A condição do `if:` de um passo de [`passos_do_job_do_ci`], sem o `${{ }}`
/// que pode envolvê-la — `if: failure()` e `if: ${{ failure() }}` são a mesma
/// condição —, ou `None` se o passo não tem `if:`.
fn condicao_do_passo(passo: &[String]) -> Option<String> {
    let se = passo
        .iter()
        .find_map(|linha| linha.strip_prefix("if:"))?
        .trim();
    let se = se
        .strip_prefix("${{")
        .and_then(|resto| resto.strip_suffix("}}"))
        .unwrap_or(se);
    Some(se.trim().to_owned())
}

/// Os nomes que a seção `[dependencies]` de um `Cargo.toml` declara — não os de
/// `[dev-dependencies]` nem os de `[build-dependencies]`, que o `Cargo.lock` de
/// um pacote de fora do workspace não lista. Entende uma dependência por linha,
/// como os manifestos deste repositório as escrevem: uma tabela de várias linhas
/// faria `version` e `features` virarem nomes, e o guarda que usa isto diria
/// que sobram no lock, o que denuncia o limite em vez de escondê-lo.
fn dependencias_declaradas(manifesto: &str) -> std::collections::BTreeSet<String> {
    let mut nomes = std::collections::BTreeSet::new();
    let mut na_secao = false;
    for linha in manifesto.lines().map(str::trim) {
        if linha.starts_with('[') {
            // As de um alvo (`[target.'cfg(...)'.dependencies]`) também vão
            // ao lock: o `getrandom` da cifra de mídia só fora do wasm, por exemplo.
            na_secao = linha == "[dependencies]"
                || (linha.starts_with("[target.") && linha.ends_with(".dependencies]"));
            continue;
        }
        // Uma opcional (`optional = true`) só vai ao lock do fuzz se um alvo dele
        // ligar a feature: o `cargo metadata` tira as que ninguém liga (as do SFU
        // de teste do `seele-enlace`, por exemplo).
        if !na_secao || linha.starts_with('#') || linha.contains("optional = true") {
            continue;
        }
        let nome: String = linha
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        if !nome.is_empty() {
            nomes.insert(nome);
        }
    }
    nomes
}

/// Os nomes que o `Cargo.lock` lista como dependências de `pacote`, ou `None`
/// quando o pacote nem está no lock. Um nome que o lock desambigua com a versão
/// (`"sha2 0.11.0"`) entra só pelo nome.
fn dependencias_no_lock(lock: &str, pacote: &str) -> Option<std::collections::BTreeSet<String>> {
    let bloco = lock.split("[[package]]").find(|bloco| {
        bloco
            .lines()
            .find_map(|linha| linha.trim().strip_prefix("name = "))
            .is_some_and(|nome| nome.trim_matches('"') == pacote)
    })?;
    let mut nomes = std::collections::BTreeSet::new();
    let mut dentro = false;
    for linha in bloco.lines().map(str::trim) {
        if linha.starts_with("dependencies = [") {
            dentro = true;
            continue;
        }
        if !dentro {
            continue;
        }
        if linha == "]" {
            break;
        }
        let item = linha.trim_matches(|c| c == '"' || c == ',');
        if let Some(nome) = item.split_whitespace().next() {
            nomes.insert(nome.to_owned());
        }
    }
    Some(nomes)
}

/// Os crates deste repositório de que o `fuzz/` depende por caminho, lidos do
/// `fuzz/Cargo.toml` — e não uma lista escrita aqui: o guarda de baixo lia só o
/// `seele-proto` quando o `seele-enlace` entrou no manifesto, e foi por ele que
/// o lock ficou atrás.
fn crates_da_casa_no_fuzz() -> Vec<String> {
    let manifesto = std::fs::read_to_string(raiz().join("fuzz/Cargo.toml"))
        .expect("o fuzz/Cargo.toml é legível");
    manifesto
        .lines()
        .map(str::trim)
        .filter(|linha| !linha.starts_with('#'))
        .filter_map(|linha| {
            let caminho = linha.split("path = \"../crates/").nth(1)?;
            Some(caminho.split('"').next()?.to_owned())
        })
        .collect()
}

/// O conserto de um `fuzz/Cargo.lock` atrasado, dito pelos dois guardas de
/// baixo. A cópia vem antes porque o `cargo metadata` sozinho resolve o que
/// falta na versão mais nova que achar (em 12/11/2026 ele pôs o `aws-lc-sys`
/// 0.47.0, e o produto sai com o 0.46.0): partindo do lock do workspace, o
/// cargo mantém as versões do produto e só tira o que o fuzz não usa.
const CONSERTO_DO_LOCK_DO_FUZZ: &str =
    "Atualize sem rede, no próprio repositório: `cp Cargo.lock fuzz/Cargo.lock` e \
     `cargo metadata --offline --manifest-path fuzz/Cargo.toml --format-version 1 > /dev/null` \
     (o cargo tira o que o fuzz não usa e mantém as versões do workspace), e comite o lock";

/// Os pacotes de um `Cargo.lock`: de `(nome, versão)` para os nomes das
/// dependências. Como em [`dependencias_no_lock`], um nome que o lock
/// desambigua com a versão (`"sha2 0.11.0"`) entra só pelo nome.
fn pacotes_do_lock(
    lock: &str,
) -> std::collections::BTreeMap<(String, String), std::collections::BTreeSet<String>> {
    let mut pacotes = std::collections::BTreeMap::new();
    for bloco in lock.split("[[package]]").skip(1) {
        let campo = |nome: &str| {
            bloco
                .lines()
                .find_map(|linha| linha.trim().strip_prefix(nome))
                .map(|valor| valor.trim().trim_matches('"').to_owned())
        };
        let (Some(nome), Some(versao)) = (campo("name = "), campo("version = ")) else {
            continue;
        };
        let mut dependencias = std::collections::BTreeSet::new();
        let mut dentro = false;
        for linha in bloco.lines().map(str::trim) {
            if linha.starts_with("dependencies = [") {
                dentro = true;
                continue;
            }
            if !dentro {
                continue;
            }
            if linha == "]" {
                break;
            }
            let item = linha.trim_matches(|c| c == '"' || c == ',');
            if let Some(dependencia) = item.split_whitespace().next() {
                dependencias.insert(dependencia.to_owned());
            }
        }
        pacotes.insert((nome, versao), dependencias);
    }
    pacotes
}

#[test]
fn o_lock_do_fuzz_lista_o_que_os_crates_da_casa_declaram() {
    // **O lock do fuzz ficou atrás do `seele-proto`, e o job não tinha como dizer.**
    //
    // O que o histórico mostra: o `serde_json` entrou no
    // `crates/seele-proto/Cargo.toml` em `f4e3183` (05/09), e o
    // `fuzz/Cargo.lock`, que não é do workspace, ficou como estava desde
    // `8df5da6` (09/08) até o `1277d85` (08/10). O job `fuzz curto` nasceu em
    // `62e3f7e` (05/10) sem `--locked` e já dizendo que o lock estava atrás: sem
    // a flag, o cargo reescreve o lock no runner, onde ninguém o comita. Não se
    // mediu se o job rodou, nem com que resultado, entre 05/10 e 08/10. Agora o
    // job confere o lock com `--locked`, e este teste diz o mesmo sem rede e sem
    // o nightly, na máquina de quem mexeu no manifesto.
    //
    // Para todo crate da casa que o `fuzz/Cargo.toml` nomeia, e não só o
    // `seele-proto`: o fuzz depende também do `seele-enlace`.
    let lock = std::fs::read_to_string(raiz().join("fuzz/Cargo.lock"))
        .expect("o fuzz/Cargo.lock é legível");
    let da_casa = crates_da_casa_no_fuzz();
    for esperado in ["seele-proto", "seele-enlace"] {
        assert!(
            da_casa.iter().any(|nome| nome == esperado),
            "o teste não achou o `{esperado}` entre os crates de que o fuzz depende por caminho \
             — leu {da_casa:?} do fuzz/Cargo.toml —, e sem ele a comparação abaixo deixaria de \
             conferi-lo"
        );
    }

    for nome in &da_casa {
        let manifesto = std::fs::read_to_string(raiz().join(format!("crates/{nome}/Cargo.toml")))
            .unwrap_or_else(|erro| panic!("o manifesto do `{nome}` é legível: {erro}"));
        let declaradas = dependencias_declaradas(&manifesto);
        assert!(
            !declaradas.is_empty(),
            "o teste não leu as dependências do `{nome}`, e sem elas a comparação abaixo passaria \
             sem conferir nada"
        );
        let Some(no_lock) = dependencias_no_lock(&lock, nome) else {
            panic!(
                "o fuzz/Cargo.lock não tem o pacote `{nome}`: o fuzz compila contra ele, e o \
                 lock não sabe disso"
            );
        };

        let faltam: Vec<&String> = declaradas.difference(&no_lock).collect();
        let sobram: Vec<&String> = no_lock.difference(&declaradas).collect();
        assert!(
            faltam.is_empty() && sobram.is_empty(),
            "o fuzz/Cargo.lock está atrasado em relação ao `{nome}`: faltam {faltam:?} e \
             sobram {sobram:?}. O job `fuzz curto` roda `cargo metadata --locked` e reprovaria \
             antes do primeiro alvo. {CONSERTO_DO_LOCK_DO_FUZZ}"
        );
    }
}

#[test]
fn o_lock_do_fuzz_resolve_como_o_do_workspace() {
    // **O lock do fuzz ficou atrás de novo, e o guarda de cima não viu.**
    //
    // O `seele-enlace` passou a ligar o `dimpl` com `features = ["aws-lc-rs"]`
    // (ADR 0063, emenda do RUSTSEC-2026-0387). A lista de dependências do
    // `seele-enlace` não mudou — o `dimpl` continuou nela —, e o que mudou foi
    // o que o `dimpl` arrasta: o `fuzz/Cargo.lock` ficou com o `dimpl` sobre o
    // RustCrypto (`aes-gcm`, `p256`, `x25519-dalek`…) e sem `aws-lc-rs`,
    // `aws-lc-sys`, `cmake`, `dunce`, `fs_extra` e `pkg-config`. O
    // `cargo metadata --locked` do job `fuzz curto` reprovou em 12/11/2026
    // (execução 43264412497), na primeira vez em que alguém o disparou.
    //
    // O que este guarda confere, só com os dois arquivos:
    //
    // 1. todo pacote do lock do fuzz que o lock do workspace também nomeia
    //    está **numa versão que o workspace tem** — o fuzz exercita o que o
    //    produto leva, e não uma versão ao lado;
    // 2. nessa versão, o pacote **não depende de nada a mais** do que no
    //    workspace. O fuzz liga os crates da casa sem pedir recurso nenhum, e
    //    o workspace os liga com tudo o que os outros membros pedem: o que o
    //    lock do fuzz lista é sempre um pedaço do que o do workspace lista. Um
    //    pacote com dependência a mais é um lock resolvido para um manifesto
    //    que já mudou.
    //
    // **O que ele não vê**, dito para ninguém ler mais do que há: um recurso
    // novo que só **acrescenta** uma dependência a um pacote. Do lado do
    // workspace, «a mais» é também o que os outros membros ligam (o `tokio`
    // tem `parking_lot` lá e não aqui), e os dois arquivos não distinguem um
    // caso do outro. Quem pega esse é o `cargo metadata --locked` do job.
    let fuzz = pacotes_do_lock(
        &std::fs::read_to_string(raiz().join("fuzz/Cargo.lock"))
            .expect("o fuzz/Cargo.lock é legível"),
    );
    let casa = pacotes_do_lock(
        &std::fs::read_to_string(raiz().join("Cargo.lock"))
            .expect("o Cargo.lock do workspace é legível"),
    );
    let nomes_da_casa: std::collections::BTreeSet<&str> =
        casa.keys().map(|(nome, _)| nome.as_str()).collect();

    let mut comparados = 0_usize;
    let mut outra_versao = Vec::new();
    let mut a_mais = Vec::new();
    for ((nome, versao), dependencias) in &fuzz {
        // O `seele-fuzz`, o `libfuzzer-sys` e o `arbitrary`: só o fuzz os tem.
        if !nomes_da_casa.contains(nome.as_str()) {
            continue;
        }
        let Some(na_casa) = casa.get(&(nome.clone(), versao.clone())) else {
            let da_casa: Vec<&str> = casa
                .keys()
                .filter(|(outro, _)| outro == nome)
                .map(|(_, versao)| versao.as_str())
                .collect();
            outra_versao.push(format!(
                "{nome} {versao} (o workspace tem {})",
                da_casa.join(", ")
            ));
            continue;
        };
        comparados += 1;
        let sobram: Vec<&str> = dependencias
            .difference(na_casa)
            .map(String::as_str)
            .collect();
        if !sobram.is_empty() {
            a_mais.push(format!("{nome} {versao}: {}", sobram.join(", ")));
        }
    }

    assert!(
        comparados > crates_da_casa_no_fuzz().len(),
        "o teste comparou {comparados} pacotes entre o fuzz/Cargo.lock e o Cargo.lock, e isso \
         não é aprovação: ele não leu os arquivos como esperava"
    );
    assert!(
        outra_versao.is_empty() && a_mais.is_empty(),
        "o fuzz/Cargo.lock não resolve como o Cargo.lock do workspace.\n\
         Numa versão que o workspace não tem: {outra_versao:#?}\n\
         Com dependência que o workspace não lista para o mesmo pacote: {a_mais:#?}\n\
         O job `fuzz curto` roda `cargo metadata --locked` e reprova antes do primeiro alvo \
         quando o lock precisa mudar. {CONSERTO_DO_LOCK_DO_FUZZ}"
    );
}

#[test]
fn o_ci_roda_deny_e_fuzz() {
    // **O deny e o fuzz tinham saído do `ci.yml`, e o fuzz nunca tinha
    // entrado.** O `ci.yml` inteiro saiu em `1974d07`, com o `cargo deny`
    // dentro, e voltou sem ele. O deny passou a rodar só na bateria do
    // `publicar.sh`, que o `--sem-bateria` pula. Os alvos de `fuzz/` existem
    // desde o primeiro commit (`f174394`), e nenhum workflow os rodou nunca
    // (`git log -S 'cargo fuzz'` em `.github/` volta vazio): a
    // `specs/08-seguranca.md` pede fuzz dos analisadores que recebem bytes da
    // rede, e quem o fazia era quem lembrasse.
    let comandos = comandos_do_ci();

    let deny = comandos.iter().find(|comando| {
        let partes: Vec<&str> = comando.split_whitespace().collect();
        partes.starts_with(&["cargo", "deny"]) && partes.contains(&"check")
    });
    let Some(deny) = deny else {
        panic!(
            "o ci.yml não roda `cargo deny check`, e um aviso de segurança novo numa \
             dependência só aparece na bateria de quem publica — que o --sem-bateria pula"
        );
    };
    // As quatro conferências do `deny.toml`, ou o `check` sem nome, que é as
    // quatro.
    let partes: Vec<&str> = deny.split_whitespace().collect();
    let depois_do_check: Vec<&str> = partes
        .iter()
        .skip_while(|parte| **parte != "check")
        .skip(1)
        .copied()
        .collect();
    for conferencia in ["advisories", "licenses", "bans", "sources"] {
        assert!(
            depois_do_check.is_empty() || depois_do_check.contains(&conferencia),
            "o `cargo deny` do ci.yml deixou de conferir `{conferencia}`: {deny}"
        );
    }

    let alvos = alvos_do_fuzz();
    assert!(
        !alvos.is_empty(),
        "não achei nenhum `[[bin]]` em fuzz/Cargo.toml, e isso não é aprovação"
    );
    for alvo in &alvos {
        let sementes = format!("fuzz/sementes/{alvo}");
        let roda = comandos.iter().any(|comando| {
            let partes: Vec<&str> = comando.split_whitespace().collect();
            partes.first() == Some(&"cargo")
                && partes
                    .windows(3)
                    .any(|tres| tres == ["fuzz", "run", alvo.as_str()])
                && partes.contains(&sementes.as_str())
        });
        assert!(
            roda,
            "o ci.yml não roda o alvo de fuzz «{alvo}» a partir de {sementes}: o \
             `[[bin]]` existe em fuzz/Cargo.toml e nada o executa"
        );
        // A primeira pasta é onde o libFuzzer grava o que acha, e a das
        // sementes é versionada e conferida byte a byte: ela não pode ser a
        // primeira.
        let primeira_pasta = comandos.iter().find_map(|comando| {
            let partes: Vec<&str> = comando.split_whitespace().collect();
            let posicao = partes
                .windows(3)
                .position(|tres| tres == ["fuzz", "run", alvo.as_str()])?;
            partes.get(posicao + 3).copied().map(str::to_owned)
        });
        assert_ne!(
            primeira_pasta.as_deref(),
            Some(sementes.as_str()),
            "o fuzz de «{alvo}» grava o que acha em {sementes}, que é versionada e \
             conferida byte a byte pelo seele-proto: a pasta de corpus vem antes"
        );
    }

    // **O lock do fuzz é conferido, e o `cargo fuzz run` não aceita `--locked`.**
    // O passo é `cargo +nightly metadata --locked` sobre o manifesto do fuzz, **no
    // job `fuzz-curto`** — um passo igual noutro job não confere o lock que o fuzz
    // vai usar — e vem antes do primeiro alvo: sem ele, o cargo reescreve um lock
    // atrasado no runner, onde ninguém o comita, e o job passa com o lock errado.
    let passos = passos_do_job_do_ci("fuzz-curto");
    let posicao_do_lock = passos.iter().position(|passo| {
        comando_do_passo(passo).is_some_and(|comando| {
            let partes: Vec<&str> = comando.split_whitespace().collect();
            partes.starts_with(&["cargo", "+nightly", "metadata"])
                && partes.contains(&"--locked")
                && partes
                    .windows(2)
                    .any(|dois| dois == ["--manifest-path", "fuzz/Cargo.toml"])
        })
    });
    let Some(posicao_do_lock) = posicao_do_lock else {
        panic!(
            "o job `fuzz-curto` do ci.yml não confere o `fuzz/Cargo.lock` com `cargo +nightly \
             metadata --locked --manifest-path fuzz/Cargo.toml`: um lock atrasado em relação ao \
             `seele-proto` seria reescrito no runner e o job passaria. Os passos: {passos:?}"
        );
    };
    let primeiro_alvo = passos.iter().position(|passo| {
        comando_do_passo(passo).is_some_and(|comando| comando.contains("fuzz run"))
    });
    assert!(
        primeiro_alvo.is_some_and(|primeiro| posicao_do_lock < primeiro),
        "o job `fuzz-curto` do ci.yml confere o lock do fuzz depois de rodar o primeiro alvo, e \
         o `cargo fuzz run` já o teria reescrito: o passo do `--locked` vem antes"
    );

    // **O crash que o fuzz acha tem de sobreviver ao runner.** O libFuzzer grava
    // o `crash-*` em `fuzz/artifacts/`, e o runner some no fim do job: sem o
    // upload, quem vê o vermelho fica com o nome do alvo e sem a entrada que o
    // derrubou. É `uses:` com `if:` e `with:`, e por isso não passa por
    // `comandos_do_ci`.
    let achado = passos.iter().enumerate().find(|(_, passo)| {
        passo
            .iter()
            .any(|linha| linha == "uses: actions/upload-artifact@v4")
    });
    let Some((posicao_do_upload, upload)) = achado else {
        panic!(
            "o job `fuzz-curto` do ci.yml não guarda o que o fuzz acha com \
             `actions/upload-artifact@v4`: o `crash-*` ficaria no runner, que some no fim do job"
        );
    };
    // A condição inteira, e não um pedaço dela: `${{ !failure() }}` e
    // `failure() && false` contêm «failure()» e dizem o contrário do que o passo
    // precisa. `${{ failure() }}` é a mesma coisa que `failure()`, e passa.
    assert_eq!(
        condicao_do_passo(upload).as_deref(),
        Some("failure()"),
        "o upload do fuzz não tem exatamente `if: failure()`: ou roda sempre, subindo uma \
         pasta vazia a cada job verde, ou não roda no vermelho, que é o único caso em que há \
         um crash a guardar. O passo: {upload:?}"
    );
    assert!(
        upload.iter().any(|linha| linha
            .strip_prefix("path:")
            .is_some_and(|caminho| caminho.trim().trim_end_matches('/') == "fuzz/artifacts")),
        "o upload do fuzz não guarda `fuzz/artifacts/`, que é onde o libFuzzer grava o \
         `crash-*`. O passo: {upload:?}"
    );
    // `warn`, e não `ignore`: um caminho errado no `path:` (ou um libFuzzer que
    // passou a gravar noutra pasta) faria o upload não achar nada, e `ignore`
    // calaria justamente esse sinal. Com `warn`, um vermelho que não é crash
    // ganha uma anotação de «nenhum arquivo achado», que é verdade e não custa nada.
    assert!(
        upload
            .iter()
            .any(|linha| linha == "if-no-files-found: warn"),
        "o upload do fuzz não tem `if-no-files-found: warn`: com `ignore` (ou `error`) um \
         `path:` errado não deixaria sinal nenhum, ou reprovaria o job por causa do upload. \
         O passo: {upload:?}"
    );
    let ultimo_alvo = passos.iter().rposition(|passo| {
        passo
            .iter()
            .any(|linha| linha.starts_with("run:") && linha.contains("fuzz run"))
    });
    assert!(
        ultimo_alvo.is_some_and(|ultimo| posicao_do_upload > ultimo),
        "o upload do fuzz vem antes do último alvo: um crash dele não seria guardado, porque \
         `failure()` só vale para o que já rodou"
    );
}

#[test]
fn a_bateria_tem_prazo_e_nao_espera_para_sempre() {
    // **Uma bateria travada não termina nunca, e quem publica desiste.**
    //
    // Medido em 04/09/2026: `cargo test --workspace` travou duas vezes no
    // `seele_video`, com onze minutos de CPU no mesmo binário e nenhum
    // progresso. Os testes de captura chamam `start_capture` e `stop_capture` do
    // ScreenCaptureKit — bloqueantes, por XPC com um serviço do sistema — e sob
    // carga esse caminho estola. Não há como cancelá-lo de dentro do processo.
    //
    // O custo de não ter prazo não é técnico, é humano: foi assim que a 0.10.1-1
    // e a 0.10.3 saíram com `--sem-bateria`, e cada uma voltou como relato de
    // campo. «Gerei sem bateria por que demora muito.»
    //
    // O prazo não é para reprovar máquina lenta. Com tudo compilado a bateria
    // leva 5min22s neste Mac — 284 segundos de teste em 66 alvos —, e o padrão
    // é sete vezes isso.
    let texto = std::fs::read_to_string(publicar()).expect("o orquestrador tem que ser legível");

    assert!(
        texto.contains("PRAZO_DA_ETAPA_S"),
        "a bateria voltou a esperar para sempre, e uma que trava vira uma que \
         se pula"
    );
    assert!(
        texto.contains("SEELE_PRAZO_DA_ETAPA_S"),
        "o prazo deixou de poder ser afrouxado pelo ambiente, e uma máquina \
         lenta de verdade passa a ser reprovada sem ter como discordar"
    );

    // **Sem `timeout`.** O coreutils não está no macOS por padrão, e uma etapa
    // que depende dele reprova a máquina de quem publica em vez do código.
    let etapa = texto
        .split("etapa_da_bateria() {")
        .nth(1)
        .and_then(|resto| resto.split("\n}\n").next())
        .unwrap_or_default()
        .to_owned();
    assert!(
        !etapa.contains("timeout "),
        "a espera passou a depender do `timeout` do coreutils, que o macOS não \
         tem:\n{etapa}"
    );
    assert!(
        etapa.contains("kill -9"),
        "o prazo vence e nada interrompe o que travou:\n{etapa}"
    );
}

/// O módulo de vídeo de mentira que a bateria exige achar antes de começar.
///
/// A bateria de verdade morre sem ele (`SEELE_EXIGE_CODEC`), e aqui o que se
/// quer medir vem depois disso.
fn codec_de_mentira(bancada: &Bancada) -> String {
    let codec = bancada.base.join("libopenh264.dylib");
    escrever(&codec, "módulo de mentira\n", false);
    codec.display().to_string()
}

#[test]
fn uma_bancada_de_mod_vermelha_para_a_publicacao_antes_de_empacotar() {
    // **As versões saem por este script, e a bateria dele não rodava bancada
    // nenhuma.**
    //
    // Entre outras coisas, as bancadas de MOD de Node puro guardam que as
    // recusas de mídia, de cartões, de contribuição e do avatar chegam ao
    // seele.log: o `cargo test` confere a porta do registro, mas não enxerga
    // quem a chama. O lote CI do plano 1C as pôs no `validar` do
    // `release.yml`, e a revisão dele mediu que as versões publicadas tinham
    // saído por aqui, por fora daquele portão. Uma bancada vermelha passava
    // calada até a máquina de quem instalou.
    //
    // A lista é uma só, a de `cargo xtask check-runtime`: este teste não repete
    // os nomes, ele exige a chamada.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let codec = codec_de_mentira(&bancada);

    // Sem o Windows, de propósito: a bateria de lá, contra o dublê do `ssh`,
    // não devolve veredito e reprova sozinha. Com ele, o código de saída
    // diferente de zero viria de lá, e a asserção sobre ele passaria por sorte
    // com a reprovação da bancada engolida.
    let saida = bancada.rodar(
        &["1.2.3", "--pular", "windows"],
        &[
            ("SEELE_OPENH264", codec.as_str()),
            ("FALSO_CHECK_RUNTIME", "reprova"),
        ],
    );

    assert!(
        saida.diario.contains("cargo xtask check-runtime"),
        "a bateria de quem publica não chamou a lista das bancadas de MOD, e uma \
         bancada vermelha volta a sair publicada:\n{}",
        saida.diario
    );
    assert_ne!(
        saida.estado, 0,
        "uma bancada de MOD reprovou e a publicação seguiu:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("Rode «cargo xtask check-runtime»"),
        "a queixa não diz como rodar a lista à mão, e quem publica fica sem o \
         comando seguinte:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("envio-de-imagens.cjs reprovou"),
        "o nome da bancada que caiu não chegou a quem publica — a lista sabe e \
         o script não conta:\n{}",
        saida.texto
    );
    assert!(
        saida.nada_foi_empacotado(),
        "a bancada reprovou e mesmo assim algo foi empacotado:\n{}",
        saida.diario
    );
}

#[test]
fn um_roteiro_da_casca_vermelho_para_a_publicacao_antes_de_empacotar() {
    // **Os roteiros da casca só rodavam na bateria da orquestradora** (lote RT
    // da F5), e as versões saem por este script: um roteiro vermelho saía
    // publicado sem ninguém ver. A etapa chama a carga com a lista inteira, e
    // quem confere que a lista é a pasta inteira é o
    // `todo_roteiro_da_pasta_roda_no_ci_e_no_publicar`, no `xtask`: este teste
    // não repete os nomes, ele exige a chamada, a parada e a frase.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let codec = codec_de_mentira(&bancada);
    // Sem o Windows, pela mesma razão do teste das bancadas de MOD.
    let saida = bancada.rodar(
        &["1.2.3", "--pular", "windows"],
        &[
            ("SEELE_OPENH264", codec.as_str()),
            ("FALSO_ROTEIROS", "reprova"),
        ],
    );

    assert!(
        saida.diario.contains("carga --roteiro tools/roteiros/"),
        "a bateria de quem publica não rodou os roteiros da casca, e um roteiro vermelho \
         volta a sair publicado:\n{}",
        saida.diario
    );
    assert_ne!(
        saida.estado, 0,
        "um roteiro da casca reprovou e a publicação seguiu:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("um roteiro da casca reprovou"),
        "a queixa da etapa não chegou a quem publica:\n{}",
        saida.texto
    );
    assert!(
        saida
            .texto
            .contains("tools/roteiros/aceite-de-mods.js: REPROVADO: o ACEITAR não gravou o sim"),
        "o roteiro que caiu e a frase dele não chegaram a quem publica — a carga sabe e o \
         script não conta:\n{}",
        saida.texto
    );
    assert!(
        !saida.diario.contains("cargo xtask web"),
        "a bateria seguiu para a etapa seguinte depois de um roteiro vermelho:\n{}",
        saida.diario
    );
    assert!(
        saida.nada_foi_empacotado(),
        "um roteiro reprovou e mesmo assim algo foi empacotado:\n{}",
        saida.diario
    );
}

#[test]
fn um_roteiro_que_trava_e_nomeado_quando_o_prazo_da_etapa_vence() {
    // **A frase de sempre do prazo vencido fala do `seele-video`**, que é o
    // caso conhecido da etapa dos testes. Um roteiro que trava não tem nada
    // com isso, e quem publica leria o conserto de outro defeito. A etapa dos
    // roteiros passa `--prazo prazo_dos_roteiros`, que nomeia o último roteiro
    // que a carga disse que rodava.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let codec = codec_de_mentira(&bancada);
    let saida = bancada.rodar(
        &["1.2.3", "--pular", "windows"],
        &[
            ("SEELE_OPENH264", codec.as_str()),
            ("FALSO_ROTEIROS", "pendura"),
            ("SEELE_PRAZO_DA_ETAPA_S", "5"),
        ],
    );

    assert_ne!(
        saida.estado, 0,
        "um roteiro travou até o prazo e a publicação seguiu:\n{}",
        saida.texto
    );
    assert!(
        saida
            .texto
            .contains("O roteiro que travou: tools/roteiros/toque.js."),
        "o prazo dos roteiros venceu e a frase não diz qual travou:\n{}",
        saida.texto
    );
    assert!(
        !saida.texto.contains("seele-video"),
        "o prazo dos roteiros venceu e a frase fala do `seele-video`, que é o caso da etapa \
         dos testes:\n{}",
        saida.texto
    );
    assert!(
        saida.nada_foi_empacotado(),
        "um roteiro travou e mesmo assim algo foi empacotado:\n{}",
        saida.diario
    );
}

#[test]
fn o_sem_bateria_pula_tambem_os_roteiros_da_casca() {
    // A saída de emergência pula a bateria inteira, e os roteiros não podem
    // virar uma etapa que roda mesmo assim. O grito é o mesmo da bateria
    // (`o_sem_bateria_pula_tambem_as_bancadas_de_mod_e_grita`), e o corpo do
    // release diz que a versão não foi testada
    // (`a_linha_da_bateria_diz_o_que_rodou_e_onde`).
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(
        &["1.2.3", "--sem-bateria"],
        &[("FALSO_ROTEIROS", "reprova")],
    );
    assert!(
        !saida.diario.contains("carga "),
        "o --sem-bateria deixou de pular os roteiros da casca:\n{}",
        saida.diario
    );
    assert!(
        saida.texto.contains("bateria pulada por --sem-bateria"),
        "a bateria foi pulada calada:\n{}",
        saida.texto
    );
}

#[test]
fn os_crates_do_celular_vermelhos_no_wasm_param_a_publicacao_antes_de_empacotar() {
    // **O que só o `.wasm` prova** (os bytes-ouro pela fronteira do `seele-web`,
    // o teto de memória e as importações do `seele-motor-web`) roda no
    // `cargo xtask web`, e esta bateria é por onde as versões saem. Um passo
    // que só o CI despachado à mão rodasse seria um guarda que ninguém vê
    // reprovar (ADR 0057, emenda de 08/10/2026).
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let codec = codec_de_mentira(&bancada);
    let saida = bancada.rodar(
        &["1.2.3", "--pular", "windows"],
        &[
            ("SEELE_OPENH264", codec.as_str()),
            ("FALSO_XTASK_WEB", "reprova"),
        ],
    );

    assert!(
        saida.diario.contains("cargo xtask web"),
        "a bateria de quem publica não rodou os crates do celular no .wasm:\n{}",
        saida.diario
    );
    assert_ne!(
        saida.estado, 0,
        "os crates do celular reprovaram no .wasm e a publicação seguiu:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("Rode «cargo xtask web»"),
        "a queixa não diz como rodar à mão:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("não tem SHA-256 fixado do wasi-sdk"),
        "o porquê da recusa não chegou a quem publica:\n{}",
        saida.texto
    );
    assert!(
        saida.nada_foi_empacotado(),
        "os crates do celular reprovaram e mesmo assim algo foi empacotado:\n{}",
        saida.diario
    );
}

#[test]
fn uma_bancada_de_navegador_vermelha_para_a_publicacao_e_as_seguintes_rodam() {
    // **As bancadas de navegador são o portão também** (D-api-8): muitas
    // promessas da API 6 só têm prova nelas, e o `ci.yml` só roda quando
    // alguém o dispara. Uma vermelha para a publicação antes de empacotar, e
    // as seguintes rodam mesmo assim, como os passos do job: o fim diz todas
    // as que reprovaram, e não só a primeira.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let codec = codec_de_mentira(&bancada);
    let saida = bancada.rodar(
        &["1.2.3", "--pular", "windows"],
        &[
            ("SEELE_OPENH264", codec.as_str()),
            ("FALSO_BANCADA_VERMELHA", "capa.cjs"),
        ],
    );

    assert_ne!(
        saida.estado, 0,
        "uma bancada de navegador reprovou e a publicação seguiu:\n{}",
        saida.texto
    );
    assert!(
        saida
            .texto
            .contains("bancadas que reprovaram: apps/seele-app/bancada/capa.cjs"),
        "o fim da etapa não diz qual bancada reprovou:\n{}",
        saida.texto
    );
    assert!(
        saida
            .diario
            .contains("bancada apps/seele-app/bancada/um-redesenho-por-quadro.cjs")
            && saida.diario.contains("bancada tools/bancada-do-celular.py"),
        "a vermelha parou as bancadas que vinham depois dela:\n{}",
        saida.diario
    );
    assert!(
        saida.nada_foi_empacotado(),
        "uma bancada de navegador reprovou e mesmo assim algo foi empacotado:\n{}",
        saida.diario
    );
}

#[test]
fn a_bancada_do_celular_vermelha_tambem_para_a_publicacao() {
    // A bancada do celular (`tools/bancada-do-celular.py`, da F8) não rodava em
    // lugar nenhum. Aqui ela é o portão como as outras.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let codec = codec_de_mentira(&bancada);
    let saida = bancada.rodar(
        &["1.2.3", "--pular", "windows"],
        &[
            ("SEELE_OPENH264", codec.as_str()),
            ("FALSO_BANCADA_DO_CELULAR", "reprova"),
        ],
    );
    assert_ne!(
        saida.estado, 0,
        "a bancada do celular reprovou e a publicação seguiu:\n{}",
        saida.texto
    );
    assert!(
        saida
            .texto
            .contains("bancadas que reprovaram: tools/bancada-do-celular.py"),
        "o fim da etapa não diz que foi a do celular:\n{}",
        saida.texto
    );
    assert!(
        saida.nada_foi_empacotado(),
        "a bancada do celular reprovou e mesmo assim algo foi empacotado:\n{}",
        saida.diario
    );
}

#[test]
fn sem_o_fonte_da_portaria_um_binario_antigo_nao_vale_e_a_bateria_reprova() {
    // A `portaria-da-bancada` é montada fora do workspace. Sem o fonte, um
    // `target/debug/portaria-da-bancada` de outra rodada ainda estaria lá, e a
    // bancada que o usa passaria com ele: a ausência do fonte tem de ser
    // vermelha, e o binário antigo não pode ser executado.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let codec = codec_de_mentira(&bancada);
    std::fs::remove_file(bancada.repo.join(
        "apps/seele-app/bancada/medidas/portaria-2026-10-24/portaria-da-bancada.main.rs.txt",
    ))
    .expect("o fonte da portaria é do repositório de mentira");
    let antigo = bancada.repo.join("target/debug/portaria-da-bancada");
    escrever(
        &antigo,
        "#!/bin/sh\necho 'portaria ANTIGA executada' >> \"$SEELE_TESTE_DIARIO\"\n",
        true,
    );
    let saida = bancada.rodar(
        &["1.2.3", "--pular", "windows"],
        &[("SEELE_OPENH264", codec.as_str())],
    );
    assert_ne!(
        saida.estado, 0,
        "o fonte da portaria sumiu, havia um binário antigo e a publicação seguiu:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("bancadas que reprovaram:")
            && saida.texto.contains("portaria-da-bancada"),
        "o fim da etapa não nomeia a portaria:\n{}",
        saida.texto
    );
    assert!(
        !antigo.exists() && !saida.diario.contains("portaria ANTIGA executada"),
        "o binário antigo da portaria sobreviveu à etapa ou foi executado:\n{}",
        saida.diario
    );
    assert!(
        saida.nada_foi_empacotado(),
        "a portaria reprovou e mesmo assim algo foi empacotado:\n{}",
        saida.diario
    );
}

#[test]
fn o_build_falho_da_portaria_reprova_a_bateria_nomeando_a_portaria() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let codec = codec_de_mentira(&bancada);
    let saida = bancada.rodar(
        &["1.2.3", "--pular", "windows"],
        &[
            ("SEELE_OPENH264", codec.as_str()),
            ("FALSO_PORTARIA_BUILD", "falha"),
        ],
    );
    assert_ne!(
        saida.estado, 0,
        "o build da portaria falhou e a publicação seguiu:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("portaria-da-bancada"),
        "o fim da etapa não nomeia a portaria:\n{}",
        saida.texto
    );
}

/// O `printf '<formato>' "<raiz>" > "<destino>"` que escreve o `Cargo.toml`
/// da `portaria-da-bancada`: o formato e a variável da raiz, da primeira linha
/// de `linhas` que termina escrevendo em `destino`.
fn printf_do_manifesto_da_portaria<'a>(
    linhas: impl IntoIterator<Item = &'a str>,
    destino: &str,
) -> Option<(String, String)> {
    let linha = linhas.into_iter().map(str::trim).find(|linha| {
        linha
            .trim_end_matches("&&")
            .trim_end()
            .ends_with(&format!("> \"{destino}\""))
    })?;
    let resto = linha.strip_prefix("printf '")?;
    let (formato, resto) = resto.split_once('\'')?;
    let raiz = resto.trim().strip_prefix('"')?.split('"').next()?;
    Some((formato.to_owned(), raiz.to_owned()))
}

#[test]
fn o_ci_e_o_publicar_escrevem_o_mesmo_manifesto_da_portaria() {
    // **O passo do `ci.yml` escrevia a palavra `PLACEHOLDER` no `Cargo.toml`**
    // da `portaria-da-bancada` (desde `fec5e0c4`), e ninguém viu até o workflow
    // rodar, em 12/11/2026 (execução 43264412497): o cargo recusou o manifesto
    // e a `portaria-no-navegador.cjs` ficou sem binário. O manifesto de verdade
    // estava no `empacotar/publicar.sh`, que monta a mesma ferramenta do mesmo
    // fonte. Os dois escrevem o mesmo arquivo, cada um com a raiz dele.
    let passos = passos_do_job_do_ci("bancadas-de-mod");
    let Some(passo) = passos
        .iter()
        .find(|passo| passo.first().map(String::as_str) == Some("name: a portaria-da-bancada"))
    else {
        panic!(
            "o job `bancadas-de-mod` do ci.yml não tem mais o passo `a portaria-da-bancada`, \
             e a `portaria-no-navegador.cjs` roda sem a ferramenta que decide por ela"
        );
    };
    let Some((do_ci, raiz_do_ci)) =
        printf_do_manifesto_da_portaria(passo.iter().map(String::as_str), "$pasta/Cargo.toml")
    else {
        panic!(
            "não achei, no passo `a portaria-da-bancada` do ci.yml, o `printf` que escreve o \
             `$pasta/Cargo.toml`: {passo:#?}"
        );
    };

    let publicar = std::fs::read_to_string(raiz().join("empacotar/publicar.sh"))
        .expect("o publicar.sh é legível");
    let Some((do_publicar, raiz_do_publicar)) =
        printf_do_manifesto_da_portaria(publicar.lines(), "$pasta_portaria/Cargo.toml")
    else {
        panic!(
            "não achei, no empacotar/publicar.sh, o `printf` que escreve o \
             `$pasta_portaria/Cargo.toml`"
        );
    };

    // O que o manifesto tem de ter para ser o desta ferramenta: sem isto, dois
    // formatos iguais e vazios passariam pela comparação.
    for trecho in [
        "name = \"portaria-da-bancada\"",
        "[workspace]",
        "seele-server = { path = \"%s/crates/seele-server\" }",
    ] {
        assert!(
            do_publicar.contains(trecho),
            "o manifesto da portaria no publicar.sh não tem `{trecho}`: {do_publicar}"
        );
    }
    assert_eq!(
        do_ci, do_publicar,
        "o ci.yml e o publicar.sh escrevem manifestos diferentes para a `portaria-da-bancada` \
         (à esquerda o do ci.yml, à direita o do publicar.sh): os dois compilam o mesmo fonte, \
         e o que um monta o outro tem de montar"
    );
    assert_eq!(
        (raiz_do_ci.as_str(), raiz_do_publicar.as_str()),
        ("$GITHUB_WORKSPACE", "$RAIZ"),
        "o `%s` do manifesto da portaria é a raiz do repositório: `$GITHUB_WORKSPACE` no \
         ci.yml e `$RAIZ` no publicar.sh"
    );
}

#[test]
fn a_bancada_do_celular_vermelha_sobe_as_fotos() {
    // **A bancada do celular grava as fotos na temporária do runner, que some
    // no fim do job.** Em 12/11/2026 (execução 43264412497) o G3 disse «o
    // desktop mudou em (1308, 8, 1399, 15)», e as duas fotos que ele comparou
    // não existiam mais: só o `target/area-util` subia como artefato.
    let passos = passos_do_job_do_ci("bancadas");
    let achada = passos.iter().enumerate().find(|(_, passo)| {
        comando_do_passo(passo)
            .is_some_and(|comando| comando.starts_with("python3 tools/bancada-do-celular.py "))
    });
    let Some((posicao_da_bancada, bancada)) = achada else {
        panic!("o job `bancadas` do ci.yml não roda mais a `tools/bancada-do-celular.py`");
    };
    let comando = comando_do_passo(bancada).unwrap_or_default();
    // A pasta das fotos, como o passo a escreve: `"$RUNNER_TEMP/<pasta>"`.
    let Some(pasta) = comando
        .split_whitespace()
        .nth(2)
        .map(|argumento| argumento.trim_matches('"'))
        .and_then(|argumento| argumento.strip_prefix("$RUNNER_TEMP/"))
    else {
        panic!(
            "a bancada do celular não grava mais numa pasta de `$RUNNER_TEMP` — `{comando}` —, e \
             este guarda não sabe que pasta o artefato tem de levar"
        );
    };
    let Some(id) = bancada
        .iter()
        .find_map(|linha| linha.strip_prefix("id:").map(str::trim))
    else {
        panic!(
            "o passo da bancada do celular não tem `id:`, e o passo do artefato não tem como \
             perguntar se ela reprovou: {bancada:?}"
        );
    };

    let caminho = format!("path: ${{{{ runner.temp }}}}/{pasta}");
    let achado = passos.iter().enumerate().find(|(_, passo)| {
        passo
            .iter()
            .any(|linha| linha == "uses: actions/upload-artifact@v4")
            && passo.contains(&caminho)
    });
    let Some((posicao_do_upload, upload)) = achado else {
        panic!(
            "o job `bancadas` do ci.yml não sobe a pasta das fotos da bancada do celular com \
             `actions/upload-artifact@v4` e `{caminho}` (o `path` de uma ação não expande \
             `$RUNNER_TEMP`): uma bancada vermelha fica sem as fotos que a explicam"
        );
    };
    assert!(
        posicao_do_upload > posicao_da_bancada,
        "o artefato da bancada do celular sobe antes de ela rodar, e leva uma pasta vazia"
    );
    let condicao = condicao_do_passo(upload).unwrap_or_default();
    assert!(
        condicao.contains(&format!("steps.{id}.outcome == 'failure'"))
            && condicao.contains("!cancelled()"),
        "o artefato da bancada do celular tem de subir quando **ela** reprova, mesmo com outro \
         passo vermelho antes: `if: ${{{{ !cancelled() && steps.{id}.outcome == 'failure' }}}}`, \
         e a condição é `{condicao}`. Sem `if:`, um passo vermelho de antes pula o artefato"
    );
}

#[test]
fn os_testes_do_workspace_nao_param_no_primeiro_binario_vermelho() {
    // **O `cargo test --workspace` para no primeiro binário de teste que
    // reprova**, e os que viriam depois não ficam nem verdes nem vermelhos. Na
    // primeira execução do `ci.yml` em meses (43264412497, 12/11/2026) o Linux
    // parou no `seele-audio` e o Windows no `reserva` do `seele-conformance`:
    // de tudo o que vinha depois, nos dois, não se soube nada, e cada conserto
    // custaria uma execução inteira para mostrar o vermelho seguinte.
    let mut conferidos = 0_usize;
    for arquivo in [".github/workflows/ci.yml", ".github/workflows/release.yml"] {
        for comando in comandos_do_workflow(arquivo) {
            let partes: Vec<&str> = comando.split_whitespace().collect();
            if !partes.starts_with(&["cargo", "test", "--workspace"]) {
                continue;
            }
            conferidos += 1;
            // Antes do `--`: depois dele o argumento é do binário de teste, e
            // não do cargo.
            let do_cargo: Vec<&str> = partes
                .iter()
                .copied()
                .take_while(|parte| *parte != "--")
                .collect();
            assert!(
                do_cargo.contains(&"--no-fail-fast"),
                "{arquivo}: `{comando}` para no primeiro binário de teste vermelho e esconde \
                 os seguintes; falta o `--no-fail-fast`, antes do `--`"
            );
        }
    }
    assert_eq!(
        conferidos, 2,
        "esperava um `cargo test --workspace` no ci.yml e um no release.yml, e achei \
         {conferidos}: o guarda não leu os passos que devia"
    );
}

#[test]
fn uma_bancada_que_trava_e_nomeada_quando_o_prazo_da_etapa_vence() {
    // Como a dos roteiros: a frase de sempre do prazo fala do `seele-video`, e
    // a das bancadas diz a última que a etapa disse que rodava.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let codec = codec_de_mentira(&bancada);
    let saida = bancada.rodar(
        &["1.2.3", "--pular", "windows"],
        &[
            ("SEELE_OPENH264", codec.as_str()),
            ("FALSO_BANCADA_PENDURA", "nucleo.cjs"),
            ("SEELE_PRAZO_DA_ETAPA_S", "5"),
        ],
    );
    assert_ne!(
        saida.estado, 0,
        "uma bancada travou até o prazo e a publicação seguiu:\n{}",
        saida.texto
    );
    assert!(
        saida
            .texto
            .contains("A que travou: node apps/seele-app/bancada/nucleo.cjs."),
        "o prazo das bancadas venceu e a frase não diz qual travou:\n{}",
        saida.texto
    );
    assert!(
        !saida.texto.contains("seele-video"),
        "o prazo das bancadas venceu e a frase fala do `seele-video`:\n{}",
        saida.texto
    );
}

#[test]
fn o_sem_bateria_pula_tambem_as_bancadas_de_navegador() {
    // A saída de emergência pula a bateria inteira, e as bancadas de navegador
    // não podem virar uma etapa que roda mesmo assim.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(
        &["1.2.3", "--sem-bateria"],
        &[("FALSO_BANCADA_VERMELHA", "capa.cjs")],
    );
    assert!(
        !saida.diario.contains("bancada "),
        "o --sem-bateria deixou de pular as bancadas de navegador:\n{}",
        saida.diario
    );
}

#[test]
fn o_sem_bateria_pula_tambem_os_crates_do_celular() {
    // A saída de emergência pula a bateria inteira, e os crates do celular não
    // podem virar uma etapa que roda mesmo assim.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(
        &["1.2.3", "--sem-bateria"],
        &[("FALSO_XTASK_WEB", "reprova")],
    );
    assert!(
        !saida.diario.contains("xtask web"),
        "o --sem-bateria deixou de pular os crates do celular:\n{}",
        saida.diario
    );
}

#[test]
fn o_sem_bateria_pula_tambem_as_bancadas_de_mod_e_grita() {
    // `--sem-bateria` é a saída de emergência, e ela pula **tudo** — inclusive
    // a lista das bancadas, que não pode virar uma etapa à parte que roda
    // mesmo assim. E pular tem de ser dito: um atalho calado vira o caminho
    // normal em duas semanas.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(
        &["1.2.3", "--sem-bateria"],
        &[("FALSO_CHECK_RUNTIME", "reprova")],
    );

    assert!(
        !saida.diario.contains("xtask check-runtime"),
        "o --sem-bateria deixou de pular as bancadas de MOD:\n{}",
        saida.diario
    );
    assert!(
        saida.texto.contains("bateria pulada por --sem-bateria"),
        "a bateria foi pulada calada:\n{}",
        saida.texto
    );
}

/// A linha do corpo do release que diz o que a bateria fez, sozinha: sem
/// repositório, sem rede e sem compilar, como o `--notas`.
fn linha_da_bateria(pedidos: &str, sem_bateria: bool) -> (i32, String) {
    let mut comando = Command::new(interpretador());
    comando
        .arg(publicar())
        .arg("--linha-da-bateria")
        .arg(pedidos);
    if sem_bateria {
        comando.arg("--sem-bateria");
    }
    let saida = comando.output().expect("o orquestrador tem que executar");
    (
        saida.status.code().unwrap_or(-1),
        format!(
            "{}{}",
            String::from_utf8_lossy(&saida.stdout),
            String::from_utf8_lossy(&saida.stderr)
        ),
    )
}

#[test]
fn a_linha_da_bateria_diz_o_que_rodou_e_onde() {
    // **O corpo do release não dizia se a bateria tinha rodado.** O
    // `--sem-bateria` grita no terminal de quem publica, e quem baixa não vê
    // esse terminal: a página da v0.15.0 não tem a palavra «bateria» (medido
    // em 04/10/2026). A linha diz o que rodou, e o Windows só quando ele foi
    // pedido — a bateria de lá só roda quando há pacote de lá.
    //
    // E os roteiros da casca, desde o lote RT da F5: a etapa existir e a
    // página da versão não dizer é o produto saber e não contar.
    let (estado, aqui) = linha_da_bateria("macos linux", false);
    assert_eq!(estado, 0, "a linha da bateria não saiu:\n{aqui}");
    assert!(
        aqui.contains("Bateria: rodou aqui (fmt, clippy, testes, cargo deny, roteiros da casca)"),
        "a linha não diz que a bateria rodou, nem o que ela rodou:\n{aqui}"
    );
    assert!(
        !aqui.contains("Windows"),
        "sem o Windows pedido, a bateria de lá não roda, e a linha disse que \
         rodou:\n{aqui}"
    );

    let (_, com_windows) = linha_da_bateria("macos windows linux", false);
    assert!(
        com_windows
            .contains("Bateria: rodou aqui (fmt, clippy, testes, cargo deny, roteiros da casca)")
            && com_windows.contains("e no Windows"),
        "com o Windows pedido, a bateria roda lá também, e a linha não diz:\n{com_windows}"
    );

    let (_, sem) = linha_da_bateria("macos windows linux", true);
    assert!(
        sem.contains("**Esta versão saiu com --sem-bateria: não foi testada antes de publicar.**"),
        "uma versão que saiu sem bateria não diz isso na página:\n{sem}"
    );
    assert!(
        !sem.contains("Bateria: rodou"),
        "uma versão que saiu sem bateria diz que a bateria rodou:\n{sem}"
    );
}

#[test]
fn o_corpo_de_uma_versao_sem_bateria_diz_que_ela_nao_foi_testada() {
    // A função existir não basta: é o corpo do release que quem baixa lê.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(&["1.2.3", "--sem-bateria"], &[]);

    assert_eq!(
        saida.estado, 0,
        "a rodada inteira tinha que passar:\n{}",
        saida.texto
    );
    assert!(
        saida.corpos.contains("saiu com --sem-bateria"),
        "o corpo do release de uma versão sem bateria não diz que ela não foi \
         testada:\n{}",
        saida.corpos
    );
}

/// **Uma conferência de regra vermelha para a publicação antes de empacotar.**
///
/// O `check-api` não rodava no caminho que publica (m3 da revisão final do
/// Plano 1). Ele roda no job `regras` do `ci.yml`, que é manual, e no `validar`
/// do `release.yml`, e nenhum dos dois publica no SEELE-RELEASES: as versões
/// saem por este script. Uma `api/v6.json` que promete um momento que ninguém
/// despacha, com a linha dela na lista das congeladas, faz o `check-api` sair
/// com 1, e o `cargo test` inteiro sai com 0 (medido): só ele pega. O
/// `check-versao` e o `check-vetores`, que o `validar` também roda, faltavam
/// aqui pelo mesmo caminho.
///
/// Cada uma num teste e numa bancada só dela: a primeira reprovação para a
/// bateria, e com as três reprovando juntas só a primeira seria medida. Em
/// testes separados elas também correm juntas, e cada rodada do script espera
/// a bateria pelo relógio dela, de cinco em cinco segundos.
fn uma_conferencia_de_regra_vermelha_para_a_publicacao(
    conferencia: &str,
    falso: &str,
    o_que_ela_diz: &str,
) {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let codec = codec_de_mentira(&bancada);
    // Sem o Windows, pela mesma razão do teste das bancadas de MOD: a bateria
    // de lá, contra o dublê do `ssh`, reprova sozinha, e a asserção sobre o
    // código de saída passaria por sorte.
    let saida = bancada.rodar(
        &["1.2.3", "--pular", "windows"],
        &[("SEELE_OPENH264", codec.as_str()), (falso, "reprova")],
    );
    assert!(
        saida.diario.contains(&format!("cargo xtask {conferencia}")),
        "a bateria de quem publica não chamou `cargo xtask {conferencia}`, e o que só ela \
         pega volta a sair publicado:\n{}",
        saida.diario
    );
    assert_ne!(
        saida.estado, 0,
        "`cargo xtask {conferencia}` reprovou e a publicação seguiu:\n{}",
        saida.texto
    );
    assert!(
        saida
            .texto
            .contains(&format!("Rode «cargo xtask {conferencia}»")),
        "a queixa de `{conferencia}` não diz como rodá-la à mão, e quem publica fica sem o \
         comando seguinte:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains(o_que_ela_diz),
        "o que `{conferencia}` disse ao reprovar não chegou a quem publica — ela sabe e o \
         script não conta:\n{}",
        saida.texto
    );
    assert!(
        saida.nada_foi_empacotado(),
        "`{conferencia}` reprovou e mesmo assim algo foi empacotado:\n{}",
        saida.diario
    );
}

#[test]
fn um_check_api_vermelho_para_a_publicacao_antes_de_empacotar() {
    uma_conferencia_de_regra_vermelha_para_a_publicacao(
        "check-api",
        "FALSO_CHECK_API",
        "`moments` promete `ChannelCreated`",
    );
}

#[test]
fn um_check_versao_vermelho_para_a_publicacao_antes_de_empacotar() {
    uma_conferencia_de_regra_vermelha_para_a_publicacao(
        "check-versao",
        "FALSO_CHECK_VERSAO",
        "não passa SEELE_VERSAO ao build do app",
    );
}

#[test]
fn um_check_vetores_vermelho_para_a_publicacao_antes_de_empacotar() {
    uma_conferencia_de_regra_vermelha_para_a_publicacao(
        "check-vetores",
        "FALSO_CHECK_VETORES",
        "som.wav não está versionado",
    );
}

/// **O nome do instalador do Windows está escrito em dois arquivos, e nada os
/// amarrava.**
///
/// O `windows.ps1` escreve `SEELE_<versão>_x64-instalador.exe`. O
/// `publicar.sh` conferia a chegada procurando `*-setup.exe` — o do NSIS, que o
/// ADR 0043 tirou da entrega. O build de lá terminava certo, o arquivo chegava,
/// e o orquestrador respondia «veio arquivo do Windows, mas nenhum instalador».
/// A pior forma de errar: acusar a máquina que fez o trabalho.
///
/// Encontrado publicando a v0.11.0, numa execução de verdade. A bancada não
/// pegou porque o dublê do `ssh` fabricava um zip com `-setup.exe` dentro — o
/// vetor concordava com o defeito, e os dois estavam errados juntos.
///
/// Este guarda não tem vetor nenhum: ele lê os dois arquivos e pergunta se o
/// nome que um escreve casa com o padrão que o outro procura. Renomear de um
/// lado só volta a reprovar aqui, em qualquer máquina.
#[test]
fn o_nome_que_o_windows_escreve_e_o_que_o_orquestrador_procura() {
    let ps = std::fs::read_to_string(raiz().join("empacotar/windows.ps1"))
        .expect("o empacotador do Windows");
    let sh = std::fs::read_to_string(raiz().join("empacotar/publicar.sh")).expect("o orquestrador");

    let nome = ps
        .lines()
        .map(str::trim)
        .find_map(|linha| linha.strip_prefix("$NomeProprio = \""))
        .and_then(|resto| resto.split('"').next())
        .expect("o `windows.ps1` tem de continuar declarando `$NomeProprio`")
        .replace("${Versao}", "9.9.9")
        .replace("$Versao", "9.9.9");

    // A linha que decide se o Windows entrou. `-type f -name` e não
    // `-type f ! -name`: a outra varre restos de versão antiga.
    let padrao = sh
        .lines()
        .find(|linha| linha.contains("/entrega\" -type f -name \""))
        .and_then(|linha| linha.split("-name \"").nth(1))
        .and_then(|resto| resto.split('"').next())
        .expect("o `publicar.sh` tem de continuar conferindo a chegada do instalador")
        .replace("${VERSAO}", "9.9.9")
        .replace("$VERSAO", "9.9.9");

    assert!(
        casa_com_glob(&padrao, &nome),
        "o `publicar.sh` procura `{padrao}` e o `windows.ps1` escreve `{nome}`: \
         o build do Windows vai terminar certo e ser declarado ausente"
    );

    // E o terceiro lugar onde o nome está escrito: a tabela «o que baixar»,
    // que sai no corpo de **toda** página de release. Ela mandava procurar o
    // `-setup.exe` — um arquivo que não está lá, para quem acabou de clicar
    // num link de download e só quer instalar.
    let notas = std::fs::read_to_string(raiz().join(".github/NOTAS-DE-RELEASE.md"))
        .expect("o texto que sai em toda página");
    let linha = notas
        .lines()
        .find(|linha| linha.contains("**Windows**"))
        .expect("a tabela tem de continuar tendo uma linha de Windows");
    let anunciado = linha
        .split('`')
        .nth(1)
        .expect("o nome do arquivo vem entre crases")
        .replace("<versão>", "9.9.9");
    assert_eq!(
        anunciado, nome,
        "a página de release manda baixar `{anunciado}` e o `windows.ps1` \
         escreve `{nome}`: quem chega para instalar procura um arquivo que não \
         está na página"
    );
}

/// Um `fnmatch` do tamanho do que esta conferência precisa: só `*`.
fn casa_com_glob(padrao: &str, texto: &str) -> bool {
    let mut restos = padrao.split('*');
    let Some(comeco) = restos.next() else {
        return false;
    };
    let Some(mut resto) = texto.strip_prefix(comeco) else {
        return false;
    };
    let pedacos: Vec<&str> = restos.collect();
    let Some((ultimo, meio)) = pedacos.split_last() else {
        // Sem `*` nenhum: tem de ser igual.
        return resto.is_empty();
    };
    for pedaco in meio {
        match resto.find(pedaco) {
            Some(onde) => resto = &resto[onde + pedaco.len()..],
            None => return false,
        }
    }
    resto.len() >= ultimo.len() && resto.ends_with(ultimo)
}

/// **O passo que passou verde sem nunca ter rodado.**
///
/// O `publicar.sh` assina o nosso instalador com `cargo tauri signer sign`
/// porque a chave do projeto mora no Mac e não vai para a máquina do Windows.
/// Até a v0.11.0 esse laço procurava `*-instalador.exe` numa `entrega/` que o
/// dublê enchia de `-setup.exe`: ele não achava nada, não fazia nada, e a
/// bancada seguia verde. Quando o nome foi corrigido, o passo apareceu de uma
/// vez — e não havia um teste sequer a respeito dele.
///
/// Estes dois cobrem os dois lados: o `.sig` que tem de ficar ao lado, e a
/// recusa quando a assinatura não sai.
#[test]
fn o_instalador_do_windows_sai_assinado() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(&["1.2.3", "--sem-bateria"], &[]);
    assert_eq!(
        saida.estado, 0,
        "a rodada inteira tinha que passar:\n{}",
        saida.texto
    );
    assert!(
        bancada
            .repo
            .join("entrega/SEELE_1.2.3_x64-instalador.exe.sig")
            .is_file(),
        "o instalador subiu sem `.sig`. O `manifesto.py` só monta entrada para \
         arquivo assinado: sem ele a página sai sem Windows no `latest.json`, e \
         quem usa Windows deixa de receber atualização sem ser avisado.\n{}",
        saida.texto
    );
}

/// O portátil sai assinado como o instalador. Sem o `.sig`, o `manifesto.py`
/// o deixa fora do `versions[]`, e a linha deixa de existir no Windows para o
/// launcher (spec 0.16, §1).
#[test]
fn o_portatil_do_windows_sai_assinado() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(&["1.2.3", "--sem-bateria"], &[]);
    assert_eq!(
        saida.estado, 0,
        "a rodada inteira tinha que passar:\n{}",
        saida.texto
    );
    assert!(
        bancada
            .repo
            .join("entrega/SEELE_1.2.3_x64-portatil.tar.gz.sig")
            .is_file(),
        "o portátil subiu sem `.sig`, e o launcher não o veria no Windows:\n{}",
        saida.texto
    );
}

/// Um Windows que devolve o instalador e não o portátil não entrou inteiro: a
/// versão sairia sem linha no launcher do Windows, sem ninguém saber.
#[test]
fn sem_o_portatil_o_windows_nao_entrou() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(&["1.2.3", "--sem-bateria"], &[("FALSO_SEM_PORTATIL", "1")]);
    assert_ne!(
        saida.estado, 0,
        "sem o portátil, a publicação seguiu como se o Windows estivesse inteiro:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("portátil"),
        "a recusa tem de dizer o que faltou:\n{}",
        saida.texto
    );
}

/// **O nome do portátil está escrito em dois arquivos**, como o do instalador
/// (ver `o_nome_que_o_windows_escreve_e_o_que_o_orquestrador_procura`), e o
/// guarda é o mesmo: ler os dois e perguntar se casam.
///
/// É um guarda de texto, e por isso limitado: ele prende o nome, o formato e a
/// assinatura, e não prova que o PowerShell monta o arquivo. Quem prova é a
/// medida de ponta a ponta no Windows (tarefa 17 do plano da F6).
#[test]
fn o_portatil_que_o_windows_escreve_e_o_que_o_orquestrador_procura_e_assina() {
    let ps = std::fs::read_to_string(raiz().join("empacotar/windows.ps1"))
        .expect("o empacotador do Windows");
    let sh = std::fs::read_to_string(raiz().join("empacotar/publicar.sh")).expect("o orquestrador");

    let nome = ps
        .lines()
        .map(str::trim)
        .find_map(|linha| linha.strip_prefix("$NomePortatil = \""))
        .and_then(|resto| resto.split('"').next())
        .expect("o `windows.ps1` tem de declarar `$NomePortatil`")
        .replace("${Versao}", "9.9.9")
        .replace("$Versao", "9.9.9");
    assert!(
        nome.ends_with("-portatil.tar.gz"),
        "o portátil tem de ser um tar.gz, que o `DesempacotarTarGz` do launcher abre: `{nome}`"
    );
    assert!(
        sem_comentario(&ps).contains("tar -czf"),
        "o `windows.ps1` não comprime o portátil com `tar -czf`"
    );

    let padrao = sh
        .lines()
        .filter(|linha| linha.contains("/entrega\" -type f -name \""))
        .filter_map(|linha| linha.split("-name \"").nth(1))
        .filter_map(|resto| resto.split('"').next())
        .find(|padrao| padrao.contains("portatil"))
        .expect("o `publicar.sh` tem de conferir a chegada do portátil")
        .replace("${VERSAO}", "9.9.9")
        .replace("$VERSAO", "9.9.9");
    assert!(
        casa_com_glob(&padrao, &nome),
        "o `publicar.sh` procura `{padrao}` e o `windows.ps1` escreve `{nome}`"
    );
    assert!(
        sh.contains("\"$RAIZ\"/entrega/*-portatil.tar.gz"),
        "o laço de assinatura do `publicar.sh` não cobre o portátil"
    );
}

#[test]
fn uma_assinatura_que_nao_sai_para_a_publicacao_em_vez_de_seguir() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(&["1.2.3", "--sem-bateria"], &[("FALSO_ASSINATURA", "nao")]);
    assert_ne!(
        saida.estado, 0,
        "uma assinatura que falhou não pode virar release:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("não consegui assinar"),
        "a recusa tem de nomear o que falhou:\n{}",
        saida.texto
    );
    assert!(
        saida.corpos.is_empty(),
        "nada podia ter sido enviado ao GitHub depois de a assinatura falhar:\n{}",
        saida.corpos
    );
}

// ---------------------------------------------------------------------------
// O portão do ENC/2 (D-enc-2, decidido pelo dono em 08/10/2026; ADR 0062)
// ---------------------------------------------------------------------------

/// A origem do web app do repositório DE MENTIRA (a `ORIGEM_DO_NAVEGADOR` que a bancada escreve no `uri.rs` dele). Não é a do
/// produto, de propósito: a do produto mora num lugar só (`crates/seele-proto/src/uri.rs`, o guarda de `tests/web.rs`), e o
/// `publicar.sh` a LÊ de lá; com outro nome aqui, a bancada prova que ele lê, e não que alguém copiou.
const ORIGEM_DE_MENTIRA: &str = "origem.exemplo.test";

/// A chamada do sondar que o portão faz, como o dublê do `cargo` a anota.
const SONDAR_DO_PORTAO: &str = "--example sondar -- --exige-enc2 --exige-enc3 rendzvous.seele.sh";

/// **Um ponto sem o ENC/2 para a publicação, antes de qualquer conferência com
/// efeito.** O ADR 0047 foram dez dias de recurso morto por um binário velho na
/// VPS: o app pergunta, e ninguém do outro lado entende. Na 0.16 isso deixa
/// todo código do mundo sem achar ninguém, e o portão existe para essa
/// publicação não sair.
#[test]
fn um_ponto_sem_o_enc2_para_a_publicacao_antes_de_qualquer_pergunta_com_efeito() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(&["1.2.3", "--conferir"], &[("FALSO_SONDAR", "mudo")]);

    assert_ne!(
        saida.estado, 0,
        "o ponto em produção não fala o ENC/2 e as conferências passaram:\n{}",
        saida.texto
    );
    assert!(
        !saida.texto.contains("tudo conferido"),
        "com o ponto sem o ENC/2, as conferências deram o veredito:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("não fala o ENC/2") && saida.texto.contains("o ENC/2: mudo"),
        "a recusa não diz o que falta, nem o que o sondar viu:\n{}",
        saida.texto
    );
    assert!(
        saida.diario.contains(SONDAR_DO_PORTAO),
        "o portão não perguntou ao ponto padrão pelo sondar com --exige-enc2:\n{}",
        saida.diario
    );
    for pergunta in ["ssh", "docker", "curl"] {
        assert!(
            !saida.diario.contains(pergunta),
            "a recusa veio depois de perguntar ao «{pergunta}», que é uma conferência \
             com efeito ou cara:\n{}",
            saida.diario
        );
    }
}

#[test]
fn o_ponto_que_fala_o_enc2_deixa_a_publicacao_seguir_e_diz_o_que_o_sondar_viu() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(&["1.2.3", "--conferir"], &[]);

    assert_eq!(
        saida.estado, 0,
        "com o ponto falando o ENC/2, as conferências reprovaram:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("tudo conferido"),
        "faltou o veredito das conferências:\n{}",
        saida.texto
    );
    assert!(
        saida.diario.contains(SONDAR_DO_PORTAO),
        "as conferências passaram sem perguntar ao ponto:\n{}",
        saida.diario
    );
    assert!(
        saida.texto.contains("relógio do ponto difere do daqui"),
        "o portão passou e não mostrou o que o sondar viu, o relógio inclusive:\n{}",
        saida.texto
    );
}

/// **Um ponto da 0.16 para a 0.17** (o achado P1 da ativação). Ele fala o
/// ENC/2 e passava no portão; a 0.17 registra a sala pelo ENC/3, e o navegador
/// precisa do STUN e do sinal desse ponto. O portão pede os dois, antes de
/// qualquer pergunta à rede.
#[test]
fn um_ponto_da_016_que_so_fala_o_enc2_para_a_publicacao_da_017() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(&["1.2.3", "--conferir"], &[("FALSO_SONDAR", "so-enc2")]);
    assert_ne!(
        saida.estado, 0,
        "um ponto da 0.16 passou no portão da 0.17:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("o ENC/3: mudo") && saida.texto.contains("o STUN: mudo"),
        "a recusa não mostra o que o sondar viu:\n{}",
        saida.texto
    );
    for pergunta in ["ssh", "docker", "curl"] {
        assert!(
            !saida.diario.contains(pergunta),
            "a recusa veio depois de perguntar ao «{pergunta}»:\n{}",
            saida.diario
        );
    }
}

/// **O sinal é conferido pelo protocolo, e não pelo status.** Um 200 da SPA,
/// um sinal sem o CORS do web app e um que deixa qualquer origem ler a
/// resposta reprovam, cada um dizendo o quê.
#[test]
fn o_sinal_do_navegador_reprova_sem_o_protocolo_ou_com_o_cors_errado() {
    for (falso, esperado) in [
        ("spa", "não é o sinal do ponto"),
        (
            "sem-cors",
            "sem Access-Control-Allow-Origin: https://origem.exemplo.test",
        ),
        ("cors-aberto", "deixa outra origem"),
        ("redireciona", "respondeu HTTP 301"),
    ] {
        // Uma bancada por caso: o diário acumula entre rodadas.
        let Some(bancada) = Bancada::nova() else {
            return;
        };
        let saida = bancada.rodar(&["1.2.3", "--conferir"], &[("FALSO_SINAL", falso)]);
        assert_ne!(
            saida.estado, 0,
            "o sinal «{falso}» passou:\n{}",
            saida.texto
        );
        assert!(
            saida.texto.contains(esperado),
            "o sinal «{falso}» reprovou sem dizer «{esperado}»:\n{}",
            saida.texto
        );
        assert!(
            saida
                .diario
                .contains("curl https://rendzvous.seele.sh/sinal/1"),
            "o sinal não foi perguntado no nome do ponto:\n{}",
            saida.diario
        );
        assert!(
            !saida.texto.contains("tudo conferido"),
            "deu o veredito:\n{}",
            saida.texto
        );
    }
}

#[test]
fn o_sinal_certo_passa_e_o_corpo_do_release_diz_o_que_foi_conferido() {
    let (estado, linha) = linha_do_ponto(&[]);
    assert_eq!(estado, 0, "{linha}");
    assert!(
        linha.contains("ENC/3")
            && linha.contains("STUN")
            && linha.contains("https://rendzvous.seele.sh/sinal/1"),
        "a linha do release não diz que o ENC/3, o STUN e o sinal foram conferidos:\n{linha}"
    );
    let (_, ensaio) = linha_do_ponto_com(
        &[],
        &[("SEELE_SINAL_DO_PORTAO", "http://127.0.0.1:8385/sinal/1")],
    );
    assert!(
        ensaio.contains("**")
            && ensaio.contains("127.0.0.1:8385")
            && ensaio.contains("não o de produção"),
        "um sinal conferido fora da produção não é dito em negrito:\n{ensaio}"
    );
}

/// **O preflight não confia num 200.** O Pages devolve a SPA com 200 para
/// qualquer caminho: o web app tem de ser o web app, e o catálogo tem de
/// conferir com a chave do app, as revogações e as duas assinaturas.
#[test]
fn o_preflight_de_ativacao_confere_o_conteudo_e_a_assinatura() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let certo = bancada.rodar(&["1.2.3", "--conferir"], &[]);
    assert_eq!(certo.estado, 0, "{}", certo.texto);
    for arquivo in [
        "catalogo.json",
        "catalogo.json.minisig",
        "revogacoes.json",
        "revogacoes.json.minisig",
    ] {
        assert!(
            certo
                .diario
                .contains(&format!("curl https://mods.seele.sh/{arquivo}")),
            "o preflight não baixou {arquivo}:\n{}",
            certo.diario
        );
    }
    assert!(
        certo.diario.contains("--example conferir_catalogo"),
        "o catálogo não foi conferido pela assinatura:\n{}",
        certo.diario
    );

    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let spa = bancada.rodar(&["1.2.3", "--conferir"], &[("FALSO_ATIVACAO", "spa")]);
    assert_ne!(
        spa.estado, 0,
        "outra página com 200 na origem do web app passou:\n{}",
        spa.texto
    );
    assert!(spa.texto.contains("NÃO é o web app"), "{}", spa.texto);

    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let assinatura = bancada.rodar(&["1.2.3", "--conferir"], &[("FALSO_CATALOGO", "recusa")]);
    assert_ne!(
        assinatura.estado, 0,
        "um catálogo que não confere passou:\n{}",
        assinatura.texto
    );
    assert!(
        assinatura.texto.contains("NÃO serve a esta versão"),
        "{}",
        assinatura.texto
    );

    // O catálogo assinado de hoje, sem as variantes da API 7 dos três oficiais, também para.
    for exigida in [
        "seele/estilo@5.0.0@7",
        "seele/mesa@5.0.0@7",
        "seele/perfis@5.0.0@7",
        "seele/mesa@4.0.1@6",
    ] {
        assert!(
            certo.diario.contains(&format!("--exige {exigida}")),
            "o preflight não exigiu {exigida} no catálogo:\n{}",
            certo.diario
        );
    }
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let antigo = bancada.rodar(&["1.2.3", "--conferir"], &[("FALSO_CATALOGO", "sem-api7")]);
    assert_ne!(
        antigo.estado, 0,
        "o catálogo sem a API 7 passou:\n{}",
        antigo.texto
    );
    assert!(
        antigo.texto.contains("NÃO tem as versões exigidas"),
        "{}",
        antigo.texto
    );
}

/// **O `--conferir` só lê.** Ele chegava ao `limpar_entrega` e apagava a
/// entrega de outra versão, pronta e ainda não publicada (a revisão de 26/10).
#[test]
fn o_conferir_nao_apaga_a_entrega_de_outra_versao() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let pronta = bancada.repo.join("entrega/SEELE_0.9.9_aarch64.dmg");
    escrever(&pronta, "dmg pronto de outra versão", false);
    let saida = bancada.rodar(&["1.2.3", "--conferir"], &[]);
    assert_eq!(saida.estado, 0, "{}", saida.texto);
    assert!(
        pronta.exists(),
        "o --conferir apagou uma entrega pronta:\n{}",
        saida.texto
    );
    assert!(
        saida
            .texto
            .contains("seria apagado: entrega/SEELE_0.9.9_aarch64.dmg"),
        "o --conferir não disse o que a publicação apagaria:\n{}",
        saida.texto
    );
}

/// **O `--so-ativacao` só pergunta ao ponto e aos nomes**: nada de ssh,
/// docker, git push, entrega nem GitHub.
#[test]
fn a_checagem_isolada_da_ativacao_nao_toca_em_nada_alem_do_ponto_e_dos_nomes() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let pronta = bancada.repo.join("entrega/SEELE_0.9.9_aarch64.dmg");
    escrever(&pronta, "dmg pronto de outra versão", false);
    let saida = bancada.rodar(&["--so-ativacao"], &[]);
    assert_eq!(saida.estado, 0, "{}", saida.texto);
    assert!(
        saida.texto.contains("ativação conferida"),
        "{}",
        saida.texto
    );
    assert!(saida.diario.contains(SONDAR_DO_PORTAO), "{}", saida.diario);
    assert!(
        saida
            .diario
            .contains("curl https://rendzvous.seele.sh/sinal/1"),
        "{}",
        saida.diario
    );
    assert!(pronta.exists(), "a checagem isolada mexeu na entrega");
    for pergunta in ["ssh ", "docker", "api.github.com", "empacotei"] {
        assert!(
            !saida.diario.contains(pergunta),
            "a checagem isolada chamou «{pergunta}»:\n{}",
            saida.diario
        );
    }
    let reprova = bancada.rodar(&["--so-ativacao"], &[("FALSO_SONDAR", "so-enc2")]);
    assert_ne!(
        reprova.estado, 0,
        "um ponto da 0.16 passou na checagem isolada:\n{}",
        reprova.texto
    );
}

/// O `--sem-ponto` existe para a emergência que não depende do ponto, e ele
/// **diz**: no terminal e no corpo do release, como o `--sem-bateria`. Quem
/// baixa não vê o terminal de quem publica.
#[test]
fn o_sem_ponto_nao_pergunta_e_o_corpo_do_release_diz() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(
        &["1.2.3", "--sem-bateria", "--sem-ponto"],
        &[("FALSO_SONDAR", "mudo")],
    );

    assert_eq!(
        saida.estado, 0,
        "a rodada inteira tinha que passar com --sem-ponto:\n{}",
        saida.texto
    );
    assert!(
        !saida.diario.contains("--example sondar"),
        "o --sem-ponto perguntou ao ponto assim mesmo:\n{}",
        saida.diario
    );
    assert!(
        saida.texto.contains("NÃO conferido"),
        "o --sem-ponto não gritou no terminal de quem publica:\n{}",
        saida.texto
    );
    assert!(
        saida.corpos.contains("saiu com --sem-ponto"),
        "o corpo do release de uma versão que não conferiu o ponto não diz isso:\n{}",
        saida.corpos
    );
}

#[test]
fn o_corpo_de_uma_versao_com_o_ponto_conferido_diz_isso() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(&["1.2.3", "--sem-bateria"], &[]);

    assert_eq!(
        saida.estado, 0,
        "a rodada inteira tinha que passar:\n{}",
        saida.texto
    );
    assert!(
        saida
            .corpos
            .contains("Ponto de encontro: conferido antes de publicar"),
        "o corpo do release não diz que o ponto foi conferido:\n{}",
        saida.corpos
    );
}

/// A linha do corpo, sozinha, sem disco nem rede, como a da bateria.
fn linha_do_ponto(argumentos: &[&str]) -> (i32, String) {
    linha_do_ponto_com(argumentos, &[])
}

/// O mesmo, com variáveis de ambiente.
fn linha_do_ponto_com(argumentos: &[&str], ambiente: &[(&str, &str)]) -> (i32, String) {
    let mut comando = Command::new(interpretador());
    comando
        .arg(publicar())
        .arg("--linha-do-ponto")
        .args(argumentos);
    comando.env_remove("SEELE_ENCONTRO_DO_PORTAO");
    for (nome, valor) in ambiente {
        comando.env(nome, valor);
    }
    let saida = comando.output().expect("o orquestrador tem que executar");
    (
        saida.status.code().unwrap_or(-1),
        format!(
            "{}{}",
            String::from_utf8_lossy(&saida.stdout),
            String::from_utf8_lossy(&saida.stderr)
        ),
    )
}

#[test]
fn a_linha_do_ponto_diz_se_ele_foi_conferido() {
    let (estado, conferido) = linha_do_ponto(&[]);
    assert_eq!(estado, 0, "a linha do ponto não saiu:\n{conferido}");
    assert!(
        conferido.contains("Ponto de encontro: conferido antes de publicar"),
        "a linha não diz que o ponto foi conferido:\n{conferido}"
    );
    let (_, pulado) = linha_do_ponto(&["--sem-ponto"]);
    assert!(
        pulado.contains("**Esta versão saiu com --sem-ponto:"),
        "uma versão que não conferiu o ponto não diz isso na página:\n{pulado}"
    );
    assert!(
        !pulado.contains("conferido antes de publicar"),
        "uma versão que não conferiu o ponto diz que conferiu:\n{pulado}"
    );
    let (_, legada) = linha_do_ponto(&["--linha-legada"]);
    assert!(
        legada.trim().is_empty(),
        "a linha legada não fala o ENC/2, e a página dela falou do ponto:\n{legada}"
    );
}

/// A linha legada (um conserto do Servidor 0.15) não fala o ENC/2: o ponto sem
/// ele não a impede de sair, e ela nem pergunta.
#[test]
fn a_linha_legada_nao_confere_o_enc2() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(
        &["1.2.3", "--conferir", "--linha-legada"],
        &[("FALSO_SONDAR", "mudo")],
    );

    assert_eq!(
        saida.estado, 0,
        "a linha legada foi barrada pelo portão do ENC/2, que não é dela:\n{}",
        saida.texto
    );
    assert!(
        !saida.diario.contains("--example sondar"),
        "a linha legada perguntou ao ponto pelo ENC/2:\n{}",
        saida.diario
    );
}

/// **A página diz qual ponto foi conferido.** O `SEELE_ENCONTRO_DO_PORTAO`
/// existe para conferir uma VPS nova antes de o nome apontar para ela. Nesse
/// caso o portão passa, e a página dizia «o de produção fala o ENC/2» com o
/// nome ainda apontando o binário velho: a armadilha do ADR 0047, dita como
/// conferida (a revisão de 08/10/2026).
#[test]
fn a_linha_do_ponto_diz_qual_ponto_foi_conferido() {
    let (_, padrao) = linha_do_ponto(&[]);
    assert!(
        padrao.contains("rendzvous.seele.sh"),
        "a linha não diz qual ponto foi conferido:\n{padrao}"
    );

    let (estado, outro) =
        linha_do_ponto_com(&[], &[("SEELE_ENCONTRO_DO_PORTAO", "203.0.113.7:8384")]);
    assert_eq!(estado, 0, "a linha do ponto não saiu:\n{outro}");
    assert!(
        outro.contains("**") && outro.contains("203.0.113.7:8384"),
        "um ponto conferido fora do padrão não é dito em negrito, com o nome:\n{outro}"
    );
    assert!(
        outro.contains("rendzvous.seele.sh") && outro.contains("não foi conferido"),
        "a linha não diz que o ponto padrão, o que o app usa, não foi conferido:\n{outro}"
    );
    assert!(
        !outro.contains("o de produção fala"),
        "com outro ponto conferido, a linha diz que o de produção fala o ENC/2:\n{outro}"
    );
}

#[test]
fn o_corpo_de_uma_versao_conferida_em_outro_ponto_diz_qual() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(
        &["1.2.3", "--sem-bateria"],
        &[("SEELE_ENCONTRO_DO_PORTAO", "203.0.113.7:8384")],
    );

    assert_eq!(
        saida.estado, 0,
        "a rodada inteira tinha que passar:\n{}",
        saida.texto
    );
    assert!(
        saida
            .diario
            .contains("--exige-enc2 --exige-enc3 203.0.113.7:8384"),
        "o portão não conferiu o ponto que a variável pediu:\n{}",
        saida.diario
    );
    // Um ponto escrito como IP não tem sinal (a página não o chama, rtc-web.js): o portão não pergunta por ele, e diz.
    assert!(
        !saida.diario.contains("curl https://203.0.113.7"),
        "o portão perguntou um sinal num IP:\n{}",
        saida.diario
    );
    assert!(
        saida.texto.contains("o sinal NÃO foi conferido"),
        "o sinal pulado num IP não foi dito:\n{}",
        saida.texto
    );
    assert!(
        // O corpo vai em JSON, com os acentos escapados: o trecho é o da mesma
        // frase que só tem ASCII.
        saida.corpos.contains("203.0.113.7:8384") && saida.corpos.contains("o que o app usa"),
        "o corpo do release não diz que conferiu outro ponto, e não o padrão:\n{}",
        saida.corpos
    );
}

/// Cada `$nome` sem chaves seguido de um byte não-ASCII, fora de aspas simples
/// e de comentário, nos scripts de shell que rodam na máquina de alguém.
fn variaveis_coladas_em_texto_nao_ascii(corpo: &str) -> Vec<(usize, String)> {
    let e_do_nome = |b: &u8| b.is_ascii_alphanumeric() || *b == b'_';
    let mut achadas = Vec::new();
    for (numero, linha) in sem_comentario(corpo).lines().enumerate() {
        let mut bytes = linha.bytes().peekable();
        let mut dentro_de_aspas_simples = false;
        while let Some(byte) = bytes.next() {
            match byte {
                b'\\' if !dentro_de_aspas_simples => {
                    bytes.next();
                }
                b'\'' => dentro_de_aspas_simples = !dentro_de_aspas_simples,
                b'$' if !dentro_de_aspas_simples
                    && bytes
                        .peek()
                        .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_') =>
                {
                    while bytes.next_if(e_do_nome).is_some() {}
                    if bytes.peek().is_some_and(|b| *b >= 0x80) {
                        achadas.push((numero + 1, linha.trim().to_owned()));
                    }
                }
                _ => {}
            }
        }
    }
    achadas
}

/// **Um `$nome` colado num caractere não-ASCII troca de nome no bash do Mac.**
///
/// O `/bin/bash` do macOS é o 3.2. Num locale UTF-8, que é o do terminal de
/// quem publica, ele lê o primeiro byte de `»` ou de `é` como parte do nome:
/// `"«$ma_extra»"` vira a variável `ma_extra\xc2`, e com `set -u` o script
/// morre com «unbound variable» no lugar da frase que devia dizer. No locale
/// `C` o mesmo texto funciona, e por isso o defeito passou numa bateria e
/// reprovou na seguinte (09/10/2026, `publicar.sh` e o `SEELE_MANIFESTO_ANTERIOR`).
/// A forma certa é `${nome}`. O guarda lê o texto, e não depende do locale de
/// quem roda os testes.
#[test]
fn nenhum_script_cola_uma_variavel_num_caractere_nao_ascii() {
    let mut scripts = vec![raiz().join("install.sh")];
    for pasta in ["empacotar", "tools"] {
        for entrada in std::fs::read_dir(raiz().join(pasta)).expect("a pasta existe") {
            let caminho = entrada.expect("legível").path();
            if caminho.extension().is_some_and(|e| e == "sh") {
                scripts.push(caminho);
            }
        }
    }
    assert!(
        scripts.iter().any(|s| s.ends_with("empacotar/publicar.sh")),
        "o guarda não achou o publicar.sh: ele leria nada e passaria"
    );

    let mut defeitos = Vec::new();
    for script in &scripts {
        let corpo = std::fs::read_to_string(script).expect("o script tem que ser legível");
        for (numero, linha) in variaveis_coladas_em_texto_nao_ascii(&corpo) {
            defeitos.push(format!("{}:{numero}: {linha}", script.display()));
        }
    }
    assert!(
        defeitos.is_empty(),
        "variável colada num caractere não-ASCII; no bash 3.2 do Mac, num locale UTF-8, \
         o byte entra no nome. Use ${{nome}}:\n{}",
        defeitos.join("\n")
    );
}

#[test]
fn o_guarda_das_variaveis_coladas_ve_o_defeito_e_respeita_aspas_simples() {
    assert_eq!(
        variaveis_coladas_em_texto_nao_ascii("morrer \"aponta para «$ma_extra», que não existe\"")
            .len(),
        1
    );
    assert!(
        variaveis_coladas_em_texto_nao_ascii("morrer \"aponta para «${ma_extra}»\"").is_empty()
    );
    assert!(variaveis_coladas_em_texto_nao_ascii("echo '«$literal»'").is_empty());
    assert!(variaveis_coladas_em_texto_nao_ascii("echo \"\\$preço\"").is_empty());
    assert!(variaveis_coladas_em_texto_nao_ascii("# «$so_no_comentario»").is_empty());
}

// ---------------------------------------------------------------------------
// A assinatura oficial do macOS (2.0.7): falha fechado, antes de compilar, e o
// par tar/.sig conferido antes do manifesto
// ---------------------------------------------------------------------------

/// O time de mentira das identidades destes testes.
const TIME_DE_MENTIRA: &str = "ABCDE12345";
/// O SHA-1 de mentira da identidade Developer ID destes testes.
const SHA1_DE_MENTIRA: &str = "0123456789ABCDEF0123456789ABCDEF01234567";

/// Os dublês do chaveiro, do `xcrun` e do `minisign`, fora do repositório.
///
/// `identidade` é o nome que o `security find-identity -v` lista (ou nada).
/// O certificado é de verdade — um autoassinado feito agora pelo `openssl`,
/// com o OU do time — porque é o `openssl` de verdade que o script usa para
/// ler o OU e a validade; só o chaveiro é de mentira. O `xcrun` anota cada
/// chamada e responde ao `notarytool history` conforme `FALSO_NOTARIZACAO`;
/// qualquer outro subcomando do `notarytool` reprova, porque nas conferências
/// nada pode ir à Apple. Devolve `false` quando falta o `openssl` aqui.
fn com_chaveiro_do_mac(bancada: &Bancada, identidade: Option<&str>, ou: &str) -> bool {
    let pasta = bancada.base.join("certificado");
    std::fs::create_dir_all(&pasta).expect("a pasta do certificado");
    let assunto = format!("/CN={}/OU={ou}/O=Teste", identidade.unwrap_or("ninguem"));
    let feito = Command::new("openssl")
        .args([
            "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "30", "-subj",
        ])
        .arg(&assunto)
        .arg("-keyout")
        .arg(pasta.join("chave.pem"))
        .arg("-out")
        .arg(pasta.join("certificado.pem"))
        .output();
    if !feito.is_ok_and(|saida| saida.status.success()) {
        eprintln!("PULADO: sem openssl para fazer o certificado de mentira.");
        return false;
    }
    let lista = match identidade {
        Some(nome) => format!("  1) {SHA1_DE_MENTIRA} \"{nome}\"\n     1 valid identities found\n"),
        None => "  1) FEDCBA9876543210FEDCBA9876543210FEDCBA98 \"Apple Development: alguem (QWERTY1234)\"\n     1 valid identities found\n".to_owned(),
    };
    escrever(&pasta.join("lista.txt"), &lista, false);
    escrever(
        &bancada.base.join("ferramentas/security"),
        &format!(
            r#"#!/bin/sh
printf 'security %s\n' "$*" >> "$SEELE_TESTE_DIARIO"
case "$1" in
    find-identity) cat '{lista}' ;;
    find-certificate) printf 'SHA-1 hash: {SHA1_DE_MENTIRA}\n'; cat '{pem}' ;;
esac
exit 0
"#,
            lista = pasta.join("lista.txt").display(),
            pem = pasta.join("certificado.pem").display(),
        ),
        true,
    );
    escrever(
        &bancada.base.join("ferramentas/xcrun"),
        r#"#!/bin/sh
printf 'xcrun %s\n' "$*" >> "$SEELE_TESTE_DIARIO"
case "$1 $2" in
    "--find "*) echo "/dublê/$2"; exit 0 ;;
    "notarytool history")
        if [ "${FALSO_NOTARIZACAO:-ok}" = ok ]; then echo '{"history": []}'; exit 0; fi
        echo 'Error: No Keychain password item found for profile: perfil-de-mentira' >&2
        exit 1
        ;;
esac
echo "xcrun $*: não devia ser chamado nas conferências" >&2
exit 1
"#,
        true,
    );
    escrever(
        &bancada.base.join("ferramentas/minisign"),
        "#!/bin/sh\nprintf 'minisign %s\\n' \"$*\" >> \"$SEELE_TESTE_DIARIO\"\n\
         # `FALSO_MINISIGN_ESCREVE`: na chamada número `FALSO_MINISIGN_ESCREVE_NA`, um\n\
         # arquivo aparece em entrega/ (outro processo escrevendo durante a conferência).\n\
         # A prova do par da chave, no começo, não conta: só as conferências do que sobe.\n\
         if [ -n \"${FALSO_MINISIGN_ESCREVE:-}\" ] && case \"$*\" in *prova.txt*) false ;; *) true ;; esac; then\n\
             contador=\"$(dirname \"$0\")/../minisign.chamadas\"\n\
             echo x >> \"$contador\"\n\
             if [ \"$(wc -l < \"$contador\" | tr -d ' ')\" = \"${FALSO_MINISIGN_ESCREVE_NA:-1}\" ]; then\n\
                 echo tardio > \"$(dirname \"$0\")/../repo/entrega/$FALSO_MINISIGN_ESCREVE\"\n\
             fi\n\
         fi\n\
         case \"$*\" in *prova.txt*) m=\"${FALSO_MINISIGN_PROVA:-ok}\" ;; *) m=\"${FALSO_MINISIGN:-ok}\" ;; esac\n\
         [ \"$m\" = ok ] || { echo 'Signature verification failed' >&2; exit 1; }\nexit 0\n",
        true,
    );
    true
}

/// O ambiente do fluxo oficial, com a identidade de mentira.
fn ambiente_oficial(identidade: &'static str) -> Vec<(&'static str, &'static str)> {
    vec![
        ("SEELE_MAC_ASSINATURA", "oficial"),
        ("APPLE_SIGNING_IDENTITY", identidade),
        ("SEELE_MAC_TIME", TIME_DE_MENTIRA),
        ("SEELE_MAC_PERFIL_NOTARIZACAO", "perfil-de-mentira"),
    ]
}

const DEVELOPER_ID_DE_MENTIRA: &str = "Developer ID Application: Teste (ABCDE12345)";

#[test]
fn o_mac_oficial_sem_as_variaveis_diz_todas_as_que_faltam_antes_de_compilar() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(
        &["1.2.3", "--conferir"],
        &[("SEELE_MAC_ASSINATURA", "oficial")],
    );
    assert_ne!(
        saida.estado, 0,
        "o oficial sem nada tem de parar:\n{}",
        saida.texto
    );
    for variavel in [
        "APPLE_SIGNING_IDENTITY",
        "SEELE_MAC_TIME",
        "SEELE_MAC_PERFIL_NOTARIZACAO",
    ] {
        assert!(
            saida.texto.contains(variavel),
            "a recusa não disse que falta {variavel}:\n{}",
            saida.texto
        );
    }
    assert!(
        saida.nada_foi_empacotado(),
        "compilou sem identidade:\n{}",
        saida.diario
    );
    assert!(
        saida.corpos.is_empty(),
        "foi ao GitHub sem identidade:\n{}",
        saida.corpos
    );
}

#[test]
fn o_mac_oficial_sem_developer_id_para_antes_de_compilar() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    if !com_chaveiro_do_mac(&bancada, None, TIME_DE_MENTIRA) {
        return;
    }
    let saida = bancada.rodar(
        &["1.2.3", "--conferir"],
        &ambiente_oficial(DEVELOPER_ID_DE_MENTIRA),
    );
    assert_ne!(
        saida.estado, 0,
        "o oficial sem Developer ID tem de parar:\n{}",
        saida.texto
    );
    assert!(
        saida
            .texto
            .contains("Nenhuma Developer ID Application válida"),
        "a recusa não disse o que falta nem como obter:\n{}",
        saida.texto
    );
    assert!(
        !saida.diario.contains("notarytool"),
        "sem identidade, nem se pergunta pela notarização:\n{}",
        saida.diario
    );
    assert!(
        saida.nada_foi_empacotado(),
        "compilou sem identidade:\n{}",
        saida.diario
    );
}

#[test]
fn o_mac_oficial_com_developer_id_de_outro_time_para() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let outro = "Developer ID Application: Outra (ZZZZZ99999)";
    if !com_chaveiro_do_mac(&bancada, Some(outro), "ZZZZZ99999") {
        return;
    }
    let saida = bancada.rodar(&["1.2.3", "--conferir"], &ambiente_oficial(outro));
    assert_ne!(
        saida.estado, 0,
        "Developer ID de outro time tem de parar:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("outro time"),
        "a recusa não disse o time:\n{}",
        saida.texto
    );
    assert!(
        saida.nada_foi_empacotado(),
        "compilou com o time errado:\n{}",
        saida.diario
    );
}

#[test]
fn o_mac_oficial_confere_o_ou_do_certificado_e_nao_so_o_nome() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    // O nome diz o time certo; o certificado, outro OU.
    if !com_chaveiro_do_mac(&bancada, Some(DEVELOPER_ID_DE_MENTIRA), "ZZZZZ99999") {
        return;
    }
    let saida = bancada.rodar(
        &["1.2.3", "--conferir"],
        &ambiente_oficial(DEVELOPER_ID_DE_MENTIRA),
    );
    assert_ne!(
        saida.estado, 0,
        "um OU que não é o time tem de parar:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("OU=ABCDE12345"),
        "a recusa não disse o OU esperado:\n{}",
        saida.texto
    );
}

#[test]
fn o_mac_oficial_sem_credencial_de_notarizacao_para_antes_de_compilar() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    if !com_chaveiro_do_mac(&bancada, Some(DEVELOPER_ID_DE_MENTIRA), TIME_DE_MENTIRA) {
        return;
    }
    let mut ambiente = ambiente_oficial(DEVELOPER_ID_DE_MENTIRA);
    ambiente.push(("FALSO_NOTARIZACAO", "recusa"));
    let saida = bancada.rodar(&["1.2.3", "--conferir"], &ambiente);
    assert_ne!(
        saida.estado, 0,
        "sem credencial de notarização tem de parar:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("credencial de notarização")
            && saida.texto.contains("store-credentials"),
        "a recusa não disse o que falta nem como guardar a credencial:\n{}",
        saida.texto
    );
    assert!(
        saida.diario.contains("notarytool history") && !saida.diario.contains("submit"),
        "a credencial se prova com o histórico, sem enviar nada:\n{}",
        saida.diario
    );
    assert!(
        saida.nada_foi_empacotado(),
        "compilou sem credencial:\n{}",
        saida.diario
    );
}

#[test]
fn o_mac_oficial_com_tudo_no_lugar_passa_as_conferencias_sem_enviar_nada() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    if !com_chaveiro_do_mac(&bancada, Some(DEVELOPER_ID_DE_MENTIRA), TIME_DE_MENTIRA) {
        return;
    }
    let saida = bancada.rodar(
        &["1.2.3", "--conferir"],
        &ambiente_oficial(DEVELOPER_ID_DE_MENTIRA),
    );
    assert_eq!(
        saida.estado, 0,
        "com tudo no lugar o oficial passa:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("macOS OFICIAL") && saida.texto.contains(TIME_DE_MENTIRA),
        "faltou dizer com que identidade e time o Mac sai:\n{}",
        saida.texto
    );
    assert!(
        !saida.diario.contains("submit"),
        "--conferir enviou à Apple:\n{}",
        saida.diario
    );
    assert!(
        saida.nada_foi_empacotado(),
        "--conferir compilou:\n{}",
        saida.diario
    );
}

#[test]
fn o_mac_oficial_pelo_sha1_tambem_serve() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    if !com_chaveiro_do_mac(&bancada, Some(DEVELOPER_ID_DE_MENTIRA), TIME_DE_MENTIRA) {
        return;
    }
    let saida = bancada.rodar(&["1.2.3", "--conferir"], &ambiente_oficial(SHA1_DE_MENTIRA));
    assert_eq!(
        saida.estado, 0,
        "o SHA-1 da identidade tem de servir:\n{}",
        saida.texto
    );
}

#[test]
fn o_mac_oficial_nao_anda_com_sem_assinatura() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    if !com_chaveiro_do_mac(&bancada, Some(DEVELOPER_ID_DE_MENTIRA), TIME_DE_MENTIRA) {
        return;
    }
    let saida = bancada.rodar(
        &["1.2.3", "--conferir", "--sem-assinatura"],
        &ambiente_oficial(DEVELOPER_ID_DE_MENTIRA),
    );
    assert_ne!(
        saida.estado, 0,
        "oficial sem a chave do atualizador:\n{}",
        saida.texto
    );
    assert!(saida.texto.contains("--sem-assinatura"), "{}", saida.texto);
}

#[test]
fn o_ensaio_do_mac_nao_publica() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(
        &["1.2.3", "--conferir"],
        &[("SEELE_MAC_ASSINATURA", "ensaio")],
    );
    assert_ne!(
        saida.estado, 0,
        "o ensaio não pode virar release:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("ensaio não publica"),
        "{}",
        saida.texto
    );
    assert!(saida.nada_foi_empacotado(), "{}", saida.diario);
}

#[test]
fn um_modo_de_assinatura_que_nao_existe_e_recusado() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(
        &["1.2.3", "--conferir"],
        &[("SEELE_MAC_ASSINATURA", "ofical")],
    );
    assert_ne!(
        saida.estado, 0,
        "um erro de digitação não pode cair no local:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("não é modo de assinatura"),
        "{}",
        saida.texto
    );
}

#[test]
fn o_local_diz_que_nao_e_oficial() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(&["1.2.3", "--conferir"], &[]);
    assert_eq!(saida.estado, 0, "{}", saida.texto);
    assert!(
        saida.texto.contains("NÃO OFICIAL"),
        "o caminho local tem de dizer que não é a distribuição:\n{}",
        saida.texto
    );
}

#[test]
fn um_sig_do_mac_que_nao_confere_nao_vira_rascunho() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    if !com_chaveiro_do_mac(&bancada, None, TIME_DE_MENTIRA) {
        return;
    }
    let saida = bancada.rodar(
        &["1.2.3", "--sem-bateria"],
        &[("FALSO_MACOS_TAR", "1"), ("FALSO_MINISIGN", "recusa")],
    );
    assert_ne!(
        saida.estado, 0,
        "um .sig que não confere não pode virar release:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("não confere com a chave pública"),
        "a recusa tem de dizer que a chave dos clientes recusaria:\n{}",
        saida.texto
    );
    assert!(
        !saida.diario.contains("manifesto "),
        "o manifesto saiu antes de o par ser conferido:\n{}",
        saida.diario
    );
    assert!(
        saida.corpos.is_empty(),
        "foi ao GitHub com o .sig errado:\n{}",
        saida.corpos
    );
}

#[test]
fn o_par_do_mac_e_conferido_antes_do_manifesto_e_das_somas() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    if !com_chaveiro_do_mac(&bancada, None, TIME_DE_MENTIRA) {
        return;
    }
    let saida = bancada.rodar(&["1.2.3", "--sem-bateria"], &[("FALSO_MACOS_TAR", "1")]);
    assert_eq!(
        saida.estado, 0,
        "com o par certo a publicação segue:\n{}",
        saida.texto
    );
    let conferido = saida
        .diario
        .find("minisign -V")
        .expect("o .sig do Mac não foi conferido com o minisign");
    let manifesto = saida
        .diario
        .find("manifesto ")
        .expect("o manifesto não saiu");
    assert!(
        conferido < manifesto,
        "o manifesto saiu antes da conferência do par:\n{}",
        saida.diario
    );
}

// ---------------------------------------------------------------------------
// Falhar fechado antes de qualquer efeito (verificação do Snake, 06/12/2026):
// a chave e a identidade do Mac vêm antes do ponto de encontro, do preflight
// (rede) e da limpeza de entrega/ (apaga arquivos), e não só antes do build.
// ---------------------------------------------------------------------------

/// Um resto de outra versão em `entrega/`: se ele some, a limpeza rodou.
const RESTO_DE_OUTRA_VERSAO: &str = "entrega/SEELE_0.9.9_aarch64.dmg";

fn com_resto(bancada: &Bancada) {
    escrever(
        &bancada.repo.join(RESTO_DE_OUTRA_VERSAO),
        "de outra vez\n",
        false,
    );
}

/// O diário não tem nenhuma conversa com a rede das conferências: nem o
/// sondar do ponto de encontro, nem o `curl` do preflight.
fn sem_rede_das_conferencias(saida: &Saida) -> bool {
    !saida.diario.contains("--example sondar")
        && !saida.diario.lines().any(|l| l.starts_with("curl"))
}

#[test]
fn o_mac_oficial_sem_identidade_para_antes_da_rede_e_da_limpeza() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    if !com_chaveiro_do_mac(&bancada, None, TIME_DE_MENTIRA) {
        return;
    }
    com_resto(&bancada);
    let saida = bancada.rodar(
        &["1.2.3", "--conferir"],
        &ambiente_oficial(DEVELOPER_ID_DE_MENTIRA),
    );
    assert_ne!(
        saida.estado, 0,
        "o oficial sem Developer ID tem de parar:\n{}",
        saida.texto
    );
    assert!(
        bancada.repo.join(RESTO_DE_OUTRA_VERSAO).exists(),
        "a limpeza de entrega/ rodou antes da identidade:\n{}",
        saida.texto
    );
    assert!(
        sem_rede_das_conferencias(&saida),
        "o ponto de encontro ou o preflight falaram com a rede antes da identidade:\n{}",
        saida.diario
    );
    assert!(
        !saida.diario.contains("notarytool"),
        "foi à Apple sem identidade:\n{}",
        saida.diario
    );
    assert!(
        !saida.diario.contains("ssh"),
        "tocou o Windows sem identidade:\n{}",
        saida.diario
    );
}

#[test]
fn o_mac_oficial_pergunta_a_apple_so_depois_das_checagens_locais() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    if !com_chaveiro_do_mac(&bancada, Some(DEVELOPER_ID_DE_MENTIRA), TIME_DE_MENTIRA) {
        return;
    }
    com_resto(&bancada);
    let mut ambiente = ambiente_oficial(DEVELOPER_ID_DE_MENTIRA);
    ambiente.push(("FALSO_NOTARIZACAO", "recusa"));
    let saida = bancada.rodar(&["1.2.3", "--conferir"], &ambiente);
    assert_ne!(
        saida.estado, 0,
        "sem credencial tem de parar:\n{}",
        saida.texto
    );
    let identidade = saida
        .diario
        .find("security find-identity")
        .expect("a identidade foi conferida");
    let certificado = saida
        .diario
        .find("security find-certificate")
        .expect("o OU foi conferido");
    let ferramentas = saida
        .diario
        .find("xcrun --find")
        .expect("as ferramentas foram conferidas");
    let apple = saida
        .diario
        .find("notarytool history")
        .expect("a credencial foi provada");
    assert!(
        identidade < apple && certificado < apple && ferramentas < apple,
        "a Apple foi consultada antes das checagens locais:\n{}",
        saida.diario
    );
    assert!(
        bancada.repo.join(RESTO_DE_OUTRA_VERSAO).exists() && sem_rede_das_conferencias(&saida),
        "depois da credencial recusada, nada mais pode ter rodado:\n{}",
        saida.diario
    );
}

// ---------------------------------------------------------------------------
// A escolha explícita do Mac (decisão do Alexandre, 06/12/2026, opção B):
// publicar o macOS pede SEELE_MAC_ASSINATURA=oficial ou =local, e sem ela o
// publicar.sh para antes de qualquer efeito.
// ---------------------------------------------------------------------------

/// No `ambiente` de `Bancada::rodar`, define a variável como texto vazio (o
/// valor `""` a tira do ambiente).
const VARIAVEL_VAZIA: &str = "<vazia>";

/// Nada de rede, limpeza, SSH, push, Apple, GitHub ou build.
fn nenhum_efeito(bancada: &Bancada, saida: &Saida) -> Result<(), String> {
    if !bancada.repo.join(RESTO_DE_OUTRA_VERSAO).exists() {
        return Err("a limpeza de entrega/ rodou".into());
    }
    if !sem_rede_das_conferencias(saida) {
        return Err("o ponto de encontro ou o preflight falaram com a rede".into());
    }
    for marca in ["ssh", "push", "notarytool", "docker", "security"] {
        if saida.diario.contains(marca) {
            return Err(format!("o diário tem «{marca}»"));
        }
    }
    if !saida.nada_foi_empacotado() {
        return Err("compilou".into());
    }
    if !saida.corpos.is_empty() {
        return Err("foi ao GitHub".into());
    }
    Ok(())
}

fn diz_as_duas_escolhas(texto: &str) -> bool {
    texto.contains("SEELE_MAC_ASSINATURA=oficial")
        && texto.contains("SEELE_MAC_ASSINATURA=local")
        && texto.contains("a distribuição")
        && texto.contains("NÃO OFICIAL")
}

#[test]
fn sem_a_escolha_do_mac_a_publicacao_para_antes_de_qualquer_efeito() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    com_resto(&bancada);
    // A publicação de verdade (sem --conferir) e o --conferir.
    for argumentos in [
        &["1.2.3", "--sem-bateria"][..],
        &["1.2.3", "--conferir"][..],
    ] {
        let saida = bancada.rodar(argumentos, &[("SEELE_MAC_ASSINATURA", "")]);
        assert_ne!(
            saida.estado, 0,
            "{argumentos:?} sem a escolha do Mac seguiu:\n{}",
            saida.texto
        );
        assert!(
            saida
                .texto
                .contains("SEELE_MAC_ASSINATURA não está definida")
                && diz_as_duas_escolhas(&saida.texto),
            "a recusa tem de dizer as duas escolhas e o que cada uma é:\n{}",
            saida.texto
        );
        if let Err(efeito) = nenhum_efeito(&bancada, &saida) {
            panic!(
                "{argumentos:?} sem a escolha: {efeito}\n{}\n{}",
                saida.texto, saida.diario
            );
        }
    }
}

#[test]
fn uma_escolha_do_mac_invalida_para_como_a_ausente() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    com_resto(&bancada);
    // Sem normalizar: maiúsculas e espaços não são escolha.
    for valor in [
        VARIAVEL_VAZIA,
        "Oficial",
        "LOCAL",
        " oficial",
        "oficial ",
        "of",
        "sim",
        "local,oficial",
    ] {
        let saida = bancada.rodar(
            &["1.2.3", "--sem-bateria"],
            &[("SEELE_MAC_ASSINATURA", valor)],
        );
        assert_ne!(
            saida.estado, 0,
            "SEELE_MAC_ASSINATURA=«{valor}» seguiu:\n{}",
            saida.texto
        );
        assert!(
            saida
                .texto
                .contains("que não é modo de assinatura para publicar")
                && diz_as_duas_escolhas(&saida.texto),
            "«{valor}»: a recusa tem de dizer as duas escolhas:\n{}",
            saida.texto
        );
        if let Err(efeito) = nenhum_efeito(&bancada, &saida) {
            panic!("«{valor}»: {efeito}\n{}\n{}", saida.texto, saida.diario);
        }
    }
}

#[test]
fn o_ensaio_continua_sem_publicar_e_para_antes_de_qualquer_efeito() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    com_resto(&bancada);
    let saida = bancada.rodar(
        &["1.2.3", "--sem-bateria"],
        &[("SEELE_MAC_ASSINATURA", "ensaio")],
    );
    assert_ne!(saida.estado, 0, "o ensaio publicou:\n{}", saida.texto);
    assert!(
        saida.texto.contains("ensaio não publica"),
        "{}",
        saida.texto
    );
    if let Err(efeito) = nenhum_efeito(&bancada, &saida) {
        panic!("ensaio: {efeito}\n{}\n{}", saida.texto, saida.diario);
    }
}

#[test]
fn com_local_explicito_segue_como_publicacao_nao_oficial() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    // O contraste: a mesma bancada, sem a escolha, para. É a variável que decide.
    let sem = bancada.rodar(&["1.2.3", "--conferir"], &[("SEELE_MAC_ASSINATURA", "")]);
    assert!(
        sem.estado != 0 && sem.texto.contains("escolha explícita"),
        "sem a escolha a bancada tinha de parar:\n{}",
        sem.texto
    );
    let saida = bancada.rodar(
        &["1.2.3", "--conferir"],
        &[("SEELE_MAC_ASSINATURA", "local")],
    );
    assert_eq!(
        saida.estado, 0,
        "local explícito tem de seguir:\n{}",
        saida.texto
    );
    assert!(
        saida
            .texto
            .contains("macOS NÃO OFICIAL (SEELE_MAC_ASSINATURA=local)"),
        "o local segue com o aviso de não oficial:\n{}",
        saida.texto
    );
    assert!(saida.texto.contains("tudo conferido"), "{}", saida.texto);
}

#[test]
fn com_oficial_explicito_segue_para_identidade_e_notarizacao() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    // O contraste: a mesma bancada, sem a escolha, para. É a variável que decide.
    let sem = bancada.rodar(&["1.2.3", "--conferir"], &[("SEELE_MAC_ASSINATURA", "")]);
    assert!(
        sem.estado != 0 && sem.texto.contains("escolha explícita"),
        "sem a escolha a bancada tinha de parar:\n{}",
        sem.texto
    );
    // Sem nenhuma das variáveis do oficial: passa da escolha e para nas
    // conferências de identidade, dizendo o que falta.
    let saida = bancada.rodar(
        &["1.2.3", "--conferir"],
        &[("SEELE_MAC_ASSINATURA", "oficial")],
    );
    assert_ne!(saida.estado, 0, "{}", saida.texto);
    assert!(
        !saida.texto.contains("escolha explícita")
            && saida.texto.contains("APPLE_SIGNING_IDENTITY"),
        "o oficial tem de chegar às conferências de identidade:\n{}",
        saida.texto
    );
    // Com a identidade e sem a credencial: chega à notarização e falha fechado.
    if !com_chaveiro_do_mac(&bancada, Some(DEVELOPER_ID_DE_MENTIRA), TIME_DE_MENTIRA) {
        return;
    }
    let mut ambiente = ambiente_oficial(DEVELOPER_ID_DE_MENTIRA);
    ambiente.push(("FALSO_NOTARIZACAO", "recusa"));
    let saida = bancada.rodar(&["1.2.3", "--conferir"], &ambiente);
    assert_ne!(
        saida.estado, 0,
        "sem credencial o oficial tem de parar:\n{}",
        saida.texto
    );
    assert!(
        saida.diario.contains("notarytool history") && !saida.diario.contains("submit"),
        "o oficial tem de chegar à prova da credencial, sem enviar nada:\n{}",
        saida.diario
    );
    assert!(
        saida.texto.contains("credencial de notarização"),
        "{}",
        saida.texto
    );
}

#[test]
fn sem_o_macos_na_publicacao_a_escolha_nao_e_exigida() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(
        &["1.2.3", "--conferir", "--pular", "macos"],
        &[("SEELE_MAC_ASSINATURA", "")],
    );
    assert_eq!(
        saida.estado, 0,
        "sem o macOS, a escolha do Mac não pode ser exigida:\n{}",
        saida.texto
    );
    assert!(
        !saida.texto.contains("escolha explícita"),
        "{}",
        saida.texto
    );
    // O contraste: com o macOS, a mesma falta para.
    let com_mac = bancada.rodar(&["1.2.3", "--conferir"], &[("SEELE_MAC_ASSINATURA", "")]);
    assert!(
        com_mac.estado != 0 && com_mac.texto.contains("escolha explícita"),
        "com o macOS, a falta da escolha tinha de parar:\n{}",
        com_mac.texto
    );
}

#[test]
fn a_escolha_do_mac_vem_logo_depois_da_versao() {
    let publicar =
        std::fs::read_to_string(raiz().join("empacotar/publicar.sh")).expect("o publicar.sh");
    let inicio = publicar
        .find("printf -- '--- conferindo antes de compilar ---")
        .expect("o começo das conferências");
    let sequencia = &publicar[inicio..];
    let posicao = |chamada: &str| {
        sequencia
            .lines()
            .position(|linha| linha.trim() == chamada)
            .unwrap_or_else(|| panic!("a sequência não chama {chamada}"))
    };
    let escolha = posicao("exigir_escolha_do_mac");
    assert!(posicao("conferir_versao") < escolha);
    for depois in [
        "conferir_ferramentas",
        "conferir_chave",
        "conferir_identidade_do_mac",
        "conferir_ponto_de_encontro",
        "preflight_de_ativacao",
        "limpar_entrega",
        "conferir_windows",
        "conferir_github",
    ] {
        assert!(
            escolha < posicao(depois),
            "a escolha do Mac tem de vir antes de {depois}"
        );
    }
}

// ---------------------------------------------------------------------------
// A escolha do Mac vale para todo artefato de Mac que vá ao release: DMG, tar
// do atualizador, `.sig`, ZIP do app e `seeled` da CLI, compilados agora ou
// reaproveitados de `entrega/`, com ou sem `--pular macos` (revisões 3 e 4 do
// Snake, a parte do Mac). A lista é uma só (`e_artefato_do_mac`), na decisão
// e antes do envio.
// ---------------------------------------------------------------------------

/// O DMG de brinquedo desta versão, deixado em `entrega/` por uma rodada
/// anterior: com `--pular macos`, ele subiria sem o Mac ser compilado.
const DMG_REAPROVEITADO: &str = "entrega/SEELE_1.2.3_aarch64.dmg";

/// O ZIP do app no formato que a equipe já entregou para conferência.
const ZIP_DO_APP: &str = "entrega/SEELE_1.2.3_aarch64.app.zip";

/// Nenhuma conversa com o daemon do Docker.
fn sem_docker(saida: &Saida) -> bool {
    !saida
        .diario
        .lines()
        .any(|linha| linha.starts_with("docker"))
}

/// Algum anexo subiu (o `curl` do envio leva `assets?name=`).
fn subiu(saida: &Saida, nome: &str) -> bool {
    saida.diario.contains(&format!("assets?name={nome}"))
}

#[test]
fn um_mac_reaproveitado_sem_a_escolha_nao_sobe() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    com_resto(&bancada);
    escrever(
        &bancada.repo.join(DMG_REAPROVEITADO),
        "dmg de uma rodada anterior\n",
        false,
    );
    // A simulação do Snake: a retomada de verdade e o --conferir, sem a variável.
    for argumentos in [
        &["1.2.3", "--sem-bateria", "--pular", "macos"][..],
        &["1.2.3", "--conferir", "--pular", "macos"][..],
    ] {
        let saida = bancada.rodar(argumentos, &[("SEELE_MAC_ASSINATURA", "")]);
        assert_ne!(
            saida.estado, 0,
            "{argumentos:?}: o DMG reaproveitado seguiu sem a escolha:\n{}",
            saida.texto
        );
        assert!(
            saida
                .texto
                .contains("SEELE_MAC_ASSINATURA não está definida")
                && saida.texto.contains("pacote reaproveitado")
                && saida.texto.contains(DMG_REAPROVEITADO)
                && diz_as_duas_escolhas(&saida.texto),
            "{argumentos:?}: a recusa tem de nomear o pacote reaproveitado e as duas escolhas:\n{}",
            saida.texto
        );
        if let Err(efeito) = nenhum_efeito(&bancada, &saida) {
            panic!(
                "{argumentos:?}: {efeito}\n{}\n{}",
                saida.texto, saida.diario
            );
        }
        assert!(
            !subiu(&saida, "SEELE_1.2.3_aarch64.dmg"),
            "o DMG subiu:\n{}",
            saida.diario
        );
        assert!(
            bancada.repo.join(DMG_REAPROVEITADO).exists(),
            "o DMG reaproveitado sumiu"
        );
    }
    // O controle: uma entrega de fato sem Mac continua dispensada, e publica.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(
        &["1.2.3", "--sem-bateria", "--pular", "macos"],
        &[("SEELE_MAC_ASSINATURA", "")],
    );
    assert_eq!(
        saida.estado, 0,
        "sem Mac nenhum, a escolha não pode ser exigida:\n{}",
        saida.texto
    );
    assert!(
        !saida.texto.contains("escolha explícita"),
        "{}",
        saida.texto
    );
    assert!(
        subiu(&saida, "seele_1.2.3_amd64.deb"),
        "a publicação sem Mac não subiu:\n{}",
        saida.diario
    );
}

#[test]
fn um_mac_reaproveitado_com_local_sobe_com_o_aviso_de_nao_oficial() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    escrever(
        &bancada.repo.join(DMG_REAPROVEITADO),
        "dmg de uma rodada anterior\n",
        false,
    );
    let saida = bancada.rodar(
        &["1.2.3", "--sem-bateria", "--pular", "macos"],
        &[("SEELE_MAC_ASSINATURA", "local")],
    );
    assert_eq!(
        saida.estado, 0,
        "local explícito com o DMG reaproveitado segue:\n{}",
        saida.texto
    );
    assert!(
        saida
            .texto
            .contains("macOS NÃO OFICIAL (SEELE_MAC_ASSINATURA=local)")
            && saida
                .texto
                .contains("macOS reaproveitado de entrega/, sem compilar, e NÃO OFICIAL"),
        "o local reaproveitado tem de dizer que não é oficial e que não compilou:\n{}",
        saida.texto
    );
    assert!(
        !saida.diario.contains("empacotei macos"),
        "o Mac foi compilado:\n{}",
        saida.diario
    );
    assert!(
        subiu(&saida, "SEELE_1.2.3_aarch64.dmg"),
        "o DMG reaproveitado não subiu:\n{}",
        saida.diario
    );
}

#[test]
fn um_mac_reaproveitado_com_oficial_passa_pela_conferencia_oficial_antes_de_qualquer_efeito() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    if !com_chaveiro_do_mac(&bancada, Some(DEVELOPER_ID_DE_MENTIRA), TIME_DE_MENTIRA) {
        return;
    }
    com_resto(&bancada);
    // O conjunto inteiro, de brinquedo: tar com .sig, DMG e CLI. Nenhum é
    // Developer ID nem grampeado, e a conferência oficial tem de recusar.
    escrever(
        &bancada.repo.join(DMG_REAPROVEITADO),
        "dmg de uma rodada anterior\n",
        false,
    );
    let tar = "entrega/SEELE_1.2.3_aarch64-apple-darwin.app.tar.gz";
    escrever(&bancada.repo.join(tar), "tar de mentira\n", false);
    escrever(
        &bancada.repo.join(format!("{tar}.sig")),
        "YXNzaW5hdHVyYSBkZSBtZW50aXJhCg==\n",
        false,
    );
    escrever(
        &bancada.repo.join("entrega/seele-cli-1.2.3-macos.tar.gz"),
        "cli de mentira\n",
        false,
    );
    let saida = bancada.rodar(
        &["1.2.3", "--sem-bateria", "--pular", "macos"],
        &ambiente_oficial(DEVELOPER_ID_DE_MENTIRA),
    );
    assert_ne!(
        saida.estado, 0,
        "o pacote reaproveitado passou sem a conferência oficial:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("macOS OFICIAL reaproveitado")
            && saida.texto.contains("não passou na conferência oficial"),
        "a recusa tem de vir da conferência oficial do pacote reaproveitado:\n{}",
        saida.texto
    );
    assert!(
        saida.diario.contains("security find-identity"),
        "a identidade e o time não foram conferidos:\n{}",
        saida.diario
    );
    assert!(
        bancada.repo.join(RESTO_DE_OUTRA_VERSAO).exists(),
        "a limpeza rodou:\n{}",
        saida.texto
    );
    assert!(
        sem_rede_das_conferencias(&saida),
        "falou com a rede antes:\n{}",
        saida.diario
    );
    assert!(
        !saida.diario.contains("ssh") && sem_docker(&saida),
        "tocou o Windows ou o Docker:\n{}",
        saida.diario
    );
    assert!(
        !saida.diario.contains("notarytool history") && !saida.diario.contains("notarytool submit"),
        "foi à Apple numa retomada sem envio:\n{}",
        saida.diario
    );
    assert!(
        !subiu(&saida, "SEELE_1.2.3_aarch64.dmg") && saida.corpos.is_empty(),
        "foi ao GitHub:\n{}",
        saida.diario
    );
    // Só o DMG, sem o tar: o conjunto oficial incompleto também para.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    if !com_chaveiro_do_mac(&bancada, Some(DEVELOPER_ID_DE_MENTIRA), TIME_DE_MENTIRA) {
        return;
    }
    escrever(
        &bancada.repo.join(DMG_REAPROVEITADO),
        "dmg de uma rodada anterior\n",
        false,
    );
    let saida = bancada.rodar(
        &["1.2.3", "--conferir", "--pular", "macos"],
        &ambiente_oficial(DEVELOPER_ID_DE_MENTIRA),
    );
    assert_ne!(saida.estado, 0, "{}", saida.texto);
    assert!(
        saida.texto.contains("exatamente um tar do atualizador"),
        "{}",
        saida.texto
    );
    assert!(!saida.diario.contains("ssh"), "{}", saida.diario);
}

#[test]
fn um_zip_do_app_do_mac_sem_a_escolha_nao_sobe() {
    // A simulação do Snake: só o ZIP do app em entrega/, o Mac pulado e a
    // escolha ausente. Antes ele chegava ao upload e o publicador saía com 0.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    com_resto(&bancada);
    escrever(
        &bancada.repo.join(ZIP_DO_APP),
        "zip do app de uma conferência\n",
        false,
    );
    let saida = bancada.rodar(
        &["1.2.3", "--sem-bateria", "--pular", "macos"],
        &[("SEELE_MAC_ASSINATURA", "")],
    );
    assert_ne!(
        saida.estado, 0,
        "o ZIP do app subiu sem a escolha:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("pacote reaproveitado") && saida.texto.contains(ZIP_DO_APP),
        "a recusa tem de nomear o ZIP:\n{}",
        saida.texto
    );
    if let Err(efeito) = nenhum_efeito(&bancada, &saida) {
        panic!("{efeito}\n{}\n{}", saida.texto, saida.diario);
    }
    // O controle: com `local`, ele sobe, com o aviso de não oficial.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    escrever(
        &bancada.repo.join(ZIP_DO_APP),
        "zip do app de uma conferência\n",
        false,
    );
    let saida = bancada.rodar(&["1.2.3", "--sem-bateria", "--pular", "macos"], &[]);
    assert_eq!(saida.estado, 0, "{}", saida.texto);
    assert!(
        saida.texto.contains("NÃO OFICIAL") && subiu(&saida, "SEELE_1.2.3_aarch64.app.zip"),
        "{}",
        saida.texto
    );
    // A lista é uma só: a procura não tem padrão próprio, e o laço de envio
    // pergunta à mesma função.
    let publicar = std::fs::read_to_string(publicar()).expect("legível");
    let procura = publicar
        .split("pacotes_do_mac_em_entrega() {")
        .nth(1)
        .and_then(|resto| resto.split("\n}\n").next())
        .expect("a procura dos pacotes do Mac");
    assert!(
        procura.contains("e_artefato_do_mac") && !procura.contains("*.dmg"),
        "{procura}"
    );
    let antes_do_envio = publicar
        .split("\nconferir_par_do_atualizador_do_mac\n")
        .nth(1)
        .and_then(|resto| resto.split("for pub_repo in $REPOS").next())
        .expect("o trecho entre a conferência do Mac e o laço de envio");
    assert!(
        antes_do_envio.contains("e_artefato_do_mac")
            && antes_do_envio.contains("\"$RAIZ\"/entrega/*")
    );
}

#[test]
fn um_zip_do_app_ao_lado_do_mac_oficial_reaproveitado_para_antes_de_qualquer_efeito() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    if !com_chaveiro_do_mac(&bancada, Some(DEVELOPER_ID_DE_MENTIRA), TIME_DE_MENTIRA) {
        return;
    }
    com_resto(&bancada);
    escrever(
        &bancada.repo.join(ZIP_DO_APP),
        "zip do app de uma conferência\n",
        false,
    );
    let saida = bancada.rodar(
        &["1.2.3", "--sem-bateria", "--pular", "macos"],
        &ambiente_oficial(DEVELOPER_ID_DE_MENTIRA),
    );
    assert_ne!(
        saida.estado, 0,
        "o ZIP subiria ao lado do oficial sem conferência:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("entrega/ tem outro arquivo do Mac")
            && saida.texto.contains(ZIP_DO_APP),
        "{}",
        saida.texto
    );
    assert!(
        bancada.repo.join(RESTO_DE_OUTRA_VERSAO).exists(),
        "a limpeza rodou:\n{}",
        saida.texto
    );
    assert!(
        sem_rede_das_conferencias(&saida) && !saida.diario.contains("ssh"),
        "{}",
        saida.diario
    );
    assert!(saida.corpos.is_empty(), "foi ao GitHub:\n{}", saida.diario);
}

/// Os cinco formatos de Mac que podem ir ao release, com `%s` no lugar da versão.
const FORMATOS_DO_MAC: [(&str, &str); 5] = [
    ("DMG", "SEELE_%s_aarch64.dmg"),
    (
        "tar do atualizador",
        "SEELE_%s_aarch64-apple-darwin.app.tar.gz",
    ),
    (
        ".sig do tar",
        "SEELE_%s_aarch64-apple-darwin.app.tar.gz.sig",
    ),
    ("ZIP do app", "SEELE_%s_aarch64.app.zip"),
    ("seeled da CLI", "seele-cli-%s-macos.tar.gz"),
];

/// Os valores de `SEELE_MAC_ASSINATURA` que não publicam: ausente, vazia,
/// inválida (sem normalizar maiúsculas) e `ensaio`.
const VALORES_QUE_NAO_PUBLICAM: [&str; 4] = ["", VARIAVEL_VAZIA, "Oficial", "ensaio"];

#[derive(Clone, Copy, Debug)]
enum ComoChega {
    /// O `macos.sh` desta rodada o produz.
    Compilado,
    /// Já estava em `entrega/`, e o Mac foi pulado.
    ReaproveitadoPulandoMac,
    /// Já estava em `entrega/`, e o Mac foi pedido também.
    ReaproveitadoComMac,
}

fn rodar_formato(
    bancada: &Bancada,
    molde: &str,
    como: ComoChega,
    ambiente: &[(&str, &str)],
) -> Saida {
    let nome = molde.replace("%s", "1.2.3");
    let mut ambiente = ambiente.to_vec();
    let mut argumentos = vec!["1.2.3", "--sem-bateria"];
    match como {
        ComoChega::Compilado => ambiente.push(("FALSO_MACOS_ARQUIVOS", molde)),
        ComoChega::ReaproveitadoPulandoMac => {
            escrever(
                &bancada.repo.join("entrega").join(&nome),
                "de uma rodada anterior\n",
                false,
            );
            argumentos.extend(["--pular", "macos"]);
        }
        ComoChega::ReaproveitadoComMac => {
            escrever(
                &bancada.repo.join("entrega").join(&nome),
                "de uma rodada anterior\n",
                false,
            );
        }
    }
    bancada.rodar(&argumentos, &ambiente)
}

/// A matriz de um jeito de chegar: cada formato, cada valor.
fn matriz_da_escolha(como: ComoChega) {
    for (formato, molde) in FORMATOS_DO_MAC {
        let nome = molde.replace("%s", "1.2.3");
        // Os que não publicam: param antes de qualquer efeito, e nada sobe.
        for valor in VALORES_QUE_NAO_PUBLICAM {
            let Some(bancada) = Bancada::nova() else {
                return;
            };
            com_resto(&bancada);
            let saida = rodar_formato(&bancada, molde, como, &[("SEELE_MAC_ASSINATURA", valor)]);
            let caso = format!("{formato} {como:?} com SEELE_MAC_ASSINATURA={valor:?}");
            assert_ne!(saida.estado, 0, "{caso}: seguiu:\n{}", saida.texto);
            assert!(
                saida.texto.contains("SEELE_MAC_ASSINATURA"),
                "{caso}: a recusa não nomeia a variável:\n{}",
                saida.texto
            );
            if let Err(efeito) = nenhum_efeito(&bancada, &saida) {
                panic!("{caso}: {efeito}\n{}\n{}", saida.texto, saida.diario);
            }
            assert!(!subiu(&saida, &nome), "{caso}: subiu");
        }
        // `local`: sobe, não oficial de propósito.
        let Some(bancada) = Bancada::nova() else {
            return;
        };
        let saida = rodar_formato(&bancada, molde, como, &[("SEELE_MAC_ASSINATURA", "local")]);
        let caso = format!("{formato} {como:?} com local");
        assert_eq!(saida.estado, 0, "{caso}:\n{}", saida.texto);
        assert!(
            saida.texto.contains("NÃO OFICIAL"),
            "{caso}: sem o aviso de não oficial:\n{}",
            saida.texto
        );
        assert!(subiu(&saida, &nome), "{caso}: não subiu:\n{}", saida.diario);
        // `oficial`: um formato sozinho, de brinquedo, nunca passa na
        // conferência oficial, e nada vai ao GitHub. Reaproveitado com o Mac
        // pulado, a recusa vem antes de qualquer efeito.
        let Some(bancada) = Bancada::nova() else {
            return;
        };
        if !com_chaveiro_do_mac(&bancada, Some(DEVELOPER_ID_DE_MENTIRA), TIME_DE_MENTIRA) {
            return;
        }
        com_resto(&bancada);
        let saida = rodar_formato(
            &bancada,
            molde,
            como,
            &ambiente_oficial(DEVELOPER_ID_DE_MENTIRA),
        );
        let caso = format!("{formato} {como:?} com oficial");
        assert_ne!(
            saida.estado, 0,
            "{caso}: um formato de brinquedo passou no oficial:\n{}",
            saida.texto
        );
        assert!(
            saida.corpos.is_empty() && !subiu(&saida, &nome),
            "{caso}: foi ao GitHub:\n{}",
            saida.diario
        );
        if matches!(como, ComoChega::ReaproveitadoPulandoMac) {
            assert!(
                saida.texto.contains("macOS OFICIAL reaproveitado"),
                "{caso}:\n{}",
                saida.texto
            );
            assert!(
                bancada.repo.join(RESTO_DE_OUTRA_VERSAO).exists(),
                "{caso}: a limpeza rodou"
            );
            assert!(
                sem_rede_das_conferencias(&saida) && !saida.diario.contains("ssh"),
                "{caso}:\n{}",
                saida.diario
            );
            assert!(saida.nada_foi_empacotado(), "{caso}: compilou");
        }
    }
}

#[test]
fn a_escolha_do_mac_vale_para_cada_formato_compilado() {
    matriz_da_escolha(ComoChega::Compilado);
}

#[test]
fn a_escolha_do_mac_vale_para_cada_formato_reaproveitado_com_o_mac_pulado() {
    matriz_da_escolha(ComoChega::ReaproveitadoPulandoMac);
}

#[test]
fn a_escolha_do_mac_vale_para_cada_formato_reaproveitado_com_o_mac_pedido() {
    matriz_da_escolha(ComoChega::ReaproveitadoComMac);
}

#[test]
fn uma_entrega_sem_nenhum_artefato_de_mac_dispensa_a_escolha() {
    for valor in ["", VARIAVEL_VAZIA, "Oficial", "ensaio"] {
        let Some(bancada) = Bancada::nova() else {
            return;
        };
        // Um resto de outra versão não conta: a limpeza o apaga.
        com_resto(&bancada);
        let saida = bancada.rodar(
            &["1.2.3", "--sem-bateria", "--pular", "macos"],
            &[("SEELE_MAC_ASSINATURA", valor)],
        );
        assert_eq!(
            saida.estado, 0,
            "SEELE_MAC_ASSINATURA={valor:?}:\n{}",
            saida.texto
        );
        assert!(subiu(&saida, "seele_1.2.3_amd64.deb"), "{}", saida.diario);
        assert!(
            !saida.diario.contains("assets?name=SEELE_1.2.3_aarch64"),
            "{}",
            saida.diario
        );
    }
}

// ---------------------------------------------------------------------------
// Validação do Snake do candidato mínimo: a classificação dos artefatos do
// Mac. O release leva só anexos conhecidos (`anexos_conhecidos`), o Mac é
// reconhecido sem distinguir maiúsculas, todo `.sig` do Mac no oficial casa
// com um tar presente, e o que já está em entrega/ é decidido antes de
// qualquer efeito, também com o Mac pedido.
// ---------------------------------------------------------------------------

/// Os anexos que subiram, em ordem, sem repetir (duas casas sobem o mesmo).
fn anexos_que_subiram(saida: &Saida) -> std::collections::BTreeSet<String> {
    saida
        .diario
        .split("assets?name=")
        .skip(1)
        .filter_map(|resto| {
            resto
                .split(|c: char| c.is_whitespace() || c == '"' || c == '\'')
                .next()
        })
        .map(str::to_owned)
        .collect()
}

/// Os modos do item 1 do Snake: ausente, `local` e `oficial` (com a
/// identidade de mentira). Devolve `None` quando falta o `openssl`.
fn modos_da_classificacao(
    bancada: &Bancada,
    modo: &str,
) -> Option<Vec<(&'static str, &'static str)>> {
    match modo {
        "ausente" => Some(vec![("SEELE_MAC_ASSINATURA", "")]),
        "local" => Some(vec![("SEELE_MAC_ASSINATURA", "local")]),
        _ => com_chaveiro_do_mac(bancada, Some(DEVELOPER_ID_DE_MENTIRA), TIME_DE_MENTIRA)
            .then(|| ambiente_oficial(DEVELOPER_ID_DE_MENTIRA)),
    }
}

/// Nomes do Mac que nenhum empacotador daqui produz: a caixa trocada, o
/// `universal`, o `x86_64` sem o alvo inteiro, o `.pkg` e um nome inventado.
const NOMES_DO_MAC_FORA_DA_LISTA: [&str; 11] = [
    "SEELE_1.2.3_aarch64.DMG",
    "SEELE_1.2.3_aarch64.Dmg",
    "SEELE_1.2.3_aarch64-apple-darwin.APP.TAR.GZ",
    "SEELE_1.2.3_aarch64.app.ZIP",
    "SEELE_1.2.3_aarch64.APP.zip",
    "seele-cli-1.2.3-MacOS.tar.gz",
    "SEELE_1.2.3_universal.dmg",
    "SEELE_1.2.3_universal.app.zip",
    "SEELE_1.2.3_x86_64.app.tar.gz",
    "SEELE_1.2.3_aarch64.pkg",
    "SEELE_1.2.3_mac-arm64.zip",
];

#[test]
fn um_nome_do_mac_fora_da_lista_nao_sobe_em_modo_nenhum() {
    // A simulação do Snake: um DMG `.DMG` em entrega/, o Mac pulado, chegava ao
    // upload com retorno 0, sem a escolha e também no `oficial`.
    for nome in NOMES_DO_MAC_FORA_DA_LISTA {
        for modo in ["ausente", "local", "oficial"] {
            for pular in [true, false] {
                let Some(bancada) = Bancada::nova() else {
                    return;
                };
                let Some(ambiente) = modos_da_classificacao(&bancada, modo) else {
                    return;
                };
                com_resto(&bancada);
                escrever(
                    &bancada.repo.join("entrega").join(nome),
                    "de uma rodada anterior\n",
                    false,
                );
                let mut argumentos = vec!["1.2.3", "--sem-bateria"];
                if pular {
                    argumentos.extend(["--pular", "macos"]);
                }
                let saida = bancada.rodar(&argumentos, &ambiente);
                let caso = format!(
                    "{nome} em {modo}, Mac {}",
                    if pular { "pulado" } else { "pedido" }
                );
                assert_ne!(saida.estado, 0, "{caso}: seguiu:\n{}", saida.texto);
                assert!(
                    saida.texto.contains("não é anexo conhecido") && saida.texto.contains(nome),
                    "{caso}: a recusa não nomeia o arquivo:\n{}",
                    saida.texto
                );
                assert!(
                    saida.texto.contains("(parece do Mac)"),
                    "{caso}: não o reconheceu como do Mac:\n{}",
                    saida.texto
                );
                if let Err(efeito) = nenhum_efeito(&bancada, &saida) {
                    panic!("{caso}: {efeito}\n{}\n{}", saida.texto, saida.diario);
                }
                assert!(!subiu(&saida, nome), "{caso}: subiu");
            }
        }
    }
}

#[test]
fn o_mac_e_reconhecido_sem_distinguir_maiusculas() {
    // A função de classificação sozinha, de verdade, com os nomes da lista
    // de cima e os canônicos.
    let publicar = std::fs::read_to_string(publicar()).expect("legível");
    let funcao = publicar
        .split("\ne_artefato_do_mac() {")
        .nth(1)
        .and_then(|resto| resto.split("\n}\n").next())
        .expect("a função de classificação");
    let mut nomes: Vec<&str> = NOMES_DO_MAC_FORA_DA_LISTA.to_vec();
    nomes.extend(FORMATOS_DO_MAC.iter().map(|(_, molde)| *molde));
    nomes.extend([
        "SEELE_1.2.3_x86_64.dmg",
        "SEELE_1.2.3_X86_64-Apple-Darwin.app.tar.gz.SIG",
        "SEELE.APP",
    ]);
    for nome in nomes {
        let nome = nome.replace("%s", "1.2.3");
        let script = format!("e_artefato_do_mac() {{{funcao}\n}}\ne_artefato_do_mac \"$1\"");
        let status = Command::new("sh")
            .args(["-c", &script, "sh", &nome])
            .status()
            .expect("sh");
        assert!(status.success(), "«{nome}» não foi reconhecido como do Mac");
    }
    for nome in [
        "seele_1.2.3_amd64.deb",
        "SEELE_1.2.3_x64-instalador.exe",
        "seele-cli-1.2.3-windows-x86_64.zip",
        "latest.json",
    ] {
        let script = format!("e_artefato_do_mac() {{{funcao}\n}}\ne_artefato_do_mac \"$1\"");
        let status = Command::new("sh")
            .args(["-c", &script, "sh", nome])
            .status()
            .expect("sh");
        assert!(!status.success(), "«{nome}» foi tomado por do Mac");
    }
}

#[test]
fn um_mac_x86_64_com_o_nome_do_empacotador_segue_a_escolha_do_mac() {
    // O `macos.sh` num Mac Intel escreve `x86_64`: é anexo conhecido, e a regra
    // da escolha vale para ele como para o `aarch64`.
    for nome in [
        "SEELE_1.2.3_x86_64.dmg",
        "SEELE_1.2.3_x86_64-apple-darwin.app.tar.gz",
    ] {
        for modo in ["ausente", "local", "oficial"] {
            let Some(bancada) = Bancada::nova() else {
                return;
            };
            let Some(ambiente) = modos_da_classificacao(&bancada, modo) else {
                return;
            };
            com_resto(&bancada);
            escrever(
                &bancada.repo.join("entrega").join(nome),
                "de uma rodada anterior\n",
                false,
            );
            let saida = bancada.rodar(&["1.2.3", "--sem-bateria", "--pular", "macos"], &ambiente);
            let caso = format!("{nome} em {modo}");
            match modo {
                "ausente" => {
                    assert_ne!(saida.estado, 0, "{caso}:\n{}", saida.texto);
                    assert!(
                        saida.texto.contains("SEELE_MAC_ASSINATURA") && saida.texto.contains(nome),
                        "{caso}:\n{}",
                        saida.texto
                    );
                    if let Err(efeito) = nenhum_efeito(&bancada, &saida) {
                        panic!("{caso}: {efeito}\n{}\n{}", saida.texto, saida.diario);
                    }
                }
                "local" => {
                    assert_eq!(saida.estado, 0, "{caso}:\n{}", saida.texto);
                    assert!(
                        saida.texto.contains("NÃO OFICIAL") && subiu(&saida, nome),
                        "{caso}:\n{}",
                        saida.texto
                    );
                }
                _ => {
                    assert_ne!(
                        saida.estado, 0,
                        "{caso}: um formato de brinquedo passou no oficial:\n{}",
                        saida.texto
                    );
                    assert!(
                        saida.texto.contains("macOS OFICIAL reaproveitado"),
                        "{caso}:\n{}",
                        saida.texto
                    );
                    assert!(
                        bancada.repo.join(RESTO_DE_OUTRA_VERSAO).exists(),
                        "{caso}: a limpeza rodou"
                    );
                    assert!(
                        sem_rede_das_conferencias(&saida) && !saida.diario.contains("ssh"),
                        "{caso}:\n{}",
                        saida.diario
                    );
                    assert!(saida.corpos.is_empty(), "{caso}: foi ao GitHub");
                }
            }
        }
    }
}

#[test]
fn um_arquivo_desconhecido_em_entrega_nao_sobe() {
    // Sem nada do Mac: um arquivo qualquer com a versão no nome, que a limpeza
    // guarda, subia ao release.
    for nome in [
        "notas-1.2.3.txt",
        "SEELE_1.2.3_x64-instalador.msi",
        "SEELE_1.2.30_amd64.deb",
    ] {
        let Some(bancada) = Bancada::nova() else {
            return;
        };
        com_resto(&bancada);
        escrever(
            &bancada.repo.join("entrega").join(nome),
            "esquecido\n",
            false,
        );
        let saida = bancada.rodar(
            &["1.2.3", "--sem-bateria", "--pular", "macos"],
            &[("SEELE_MAC_ASSINATURA", "")],
        );
        assert_ne!(saida.estado, 0, "{nome}: subiu:\n{}", saida.texto);
        assert!(
            saida.texto.contains("não é anexo conhecido") && saida.texto.contains(nome),
            "{nome}:\n{}",
            saida.texto
        );
        assert!(
            !saida.texto.contains("(parece do Mac)"),
            "{nome}: tomado por do Mac:\n{}",
            saida.texto
        );
        if let Err(efeito) = nenhum_efeito(&bancada, &saida) {
            panic!("{nome}: {efeito}\n{}\n{}", saida.texto, saida.diario);
        }
    }
}

#[test]
fn um_arquivo_desconhecido_que_chega_do_windows_nao_vai_ao_github() {
    // O que chega depois da barreira do começo (a transferência do Windows)
    // passa pela mesma lista antes do envio: nem o DMG com a caixa trocada nem
    // um nome qualquer sobem.
    for molde in ["SEELE_%s_aarch64.DMG", "SEELE_%s_x64-instalador.msi"] {
        let nome = molde.replace("%s", "1.2.3");
        let Some(bancada) = Bancada::nova() else {
            return;
        };
        let saida = bancada.rodar(
            &["1.2.3", "--sem-bateria", "--pular", "macos"],
            &[
                ("SEELE_MAC_ASSINATURA", ""),
                ("FALSO_WINDOWS_ARQUIVOS", molde),
            ],
        );
        assert_ne!(saida.estado, 0, "{nome}: subiu:\n{}", saida.texto);
        assert!(
            saida.texto.contains("não é anexo conhecido") && saida.texto.contains(&nome),
            "{nome}:\n{}",
            saida.texto
        );
        assert!(
            saida.corpos.is_empty() && anexos_que_subiram(&saida).is_empty(),
            "{nome}: foi ao GitHub:\n{}",
            saida.diario
        );
    }
}

#[test]
fn com_local_e_pares_validos_o_release_leva_os_mesmos_14_anexos() {
    // O controle do Snake: base e candidato, em `local`, com os três
    // empacotadores e o minisign que aprova, anexam os mesmos 14 arquivos.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    if !com_chaveiro_do_mac(&bancada, None, TIME_DE_MENTIRA) {
        return;
    }
    let saida = bancada.rodar(
        &["1.2.3", "--sem-bateria"],
        &[
            ("SEELE_MAC_ASSINATURA", "local"),
            (
                "FALSO_MACOS_ARQUIVOS",
                "SEELE_%s_aarch64.dmg SEELE_%s_aarch64-apple-darwin.app.tar.gz \
                 SEELE_%s_aarch64-apple-darwin.app.tar.gz.sig seele-cli-%s-macos.tar.gz",
            ),
            (
                "FALSO_LINUX_ARQUIVOS",
                "seele_%s_amd64.deb.sig seele-cli-%s-linux.tar.gz",
            ),
            ("FALSO_WINDOWS_ARQUIVOS", "seele-cli-%s-windows-x86_64.zip"),
        ],
    );
    assert_eq!(saida.estado, 0, "{}", saida.texto);
    let esperados: std::collections::BTreeSet<String> = [
        "SEELE_1.2.3_aarch64.dmg",
        "SEELE_1.2.3_aarch64-apple-darwin.app.tar.gz",
        "SEELE_1.2.3_aarch64-apple-darwin.app.tar.gz.sig",
        "seele-cli-1.2.3-macos.tar.gz",
        "seele-cli-1.2.3-linux.tar.gz",
        "seele-cli-1.2.3-windows-x86_64.zip",
        "SEELE_1.2.3_x64-instalador.exe",
        "SEELE_1.2.3_x64-instalador.exe.sig",
        "SEELE_1.2.3_x64-portatil.tar.gz",
        "SEELE_1.2.3_x64-portatil.tar.gz.sig",
        "seele_1.2.3_amd64.deb",
        "seele_1.2.3_amd64.deb.sig",
        "latest.json",
        "SHA256SUMS",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    assert_eq!(anexos_que_subiram(&saida), esperados, "{}", saida.diario);
}

/// As provas criptográficas do Mac oficial como dublês que aprovam, na cópia
/// do ajudante da bancada: a conferência do tar e do DMG e a do código da CLI.
/// O resto (o inventário, o `.sig` pelo dublê do `minisign`, a identidade, o
/// tar da CLI) é o de verdade. É o que o Snake fez para chegar ao retorno 0.
fn com_conferencia_oficial_que_aprova(bancada: &Bancada) {
    let caminho = bancada.repo.join("empacotar/assinatura-do-mac.sh");
    let mut ajudante = std::fs::read_to_string(&caminho).expect("legível");
    ajudante.push_str(
        "\n# Dublês que aprovam (só na bancada).\n\
         conferir_entrega_final_do_mac() { printf 'conferência final %s %s\\n' \"$1\" \"$2\" >> \"$SEELE_TESTE_DIARIO\"; return 0; }\n\
         conferir_codigo_oficial_do_mac() { printf 'conferência do código %s\\n' \"$1\" >> \"$SEELE_TESTE_DIARIO\"; return 0; }\n\
         # O verificador instrumentado (quarta validação do Snake), quando o teste o pede.\n\
         [ ! -f \"$RAIZ/../instrumento.sh\" ] || . \"$RAIZ/../instrumento.sh\"\n",
    );
    escrever(&caminho, &ajudante, false);
    // A conferência da árvore pede o que o empacotamento escreve limpo: o
    // dublê fica fora dela, e o commit da bancada continua o mesmo.
    let feito = Command::new("git")
        .arg("-C")
        .arg(&bancada.repo)
        .args([
            "update-index",
            "--assume-unchanged",
            "empacotar/assinatura-do-mac.sh",
        ])
        .status()
        .expect("git");
    assert!(feito.success(), "o git da bancada");
}

/// O conjunto oficial reaproveitado inteiro: DMG, tar com `.sig` e a CLI (um
/// tar de verdade com um `seeled` só).
fn com_mac_oficial_reaproveitado(bancada: &Bancada) {
    escrever(
        &bancada.repo.join(DMG_REAPROVEITADO),
        "dmg de uma rodada anterior\n",
        false,
    );
    let tar = "entrega/SEELE_1.2.3_aarch64-apple-darwin.app.tar.gz";
    escrever(&bancada.repo.join(tar), "tar de mentira\n", false);
    escrever(
        &bancada.repo.join(format!("{tar}.sig")),
        "YXNzaW5hdHVyYSBkZSBtZW50aXJhCg==\n",
        false,
    );
    let cli = bancada.base.join("cli");
    escrever(&cli.join("seeled"), "#!/bin/sh\n", true);
    let feito = Command::new("tar")
        .arg("-czf")
        .arg(bancada.repo.join("entrega/seele-cli-1.2.3-macos.tar.gz"))
        .arg("-C")
        .arg(&cli)
        .arg("seeled")
        .status()
        .expect("tar");
    assert!(feito.success(), "o tar da CLI de mentira");
}

#[test]
fn um_sig_do_mac_sem_o_tar_dele_para_o_oficial() {
    // A simulação do Snake: ao conjunto oficial que passa, um segundo `.sig`,
    // de outra arquitetura e sem tar. O inventário só olhava a assinatura
    // irmã do tar presente, e a publicação seguia com o `.sig` sobrando.
    //
    // O controle primeiro: o mesmo conjunto, sem a sobra, passa e sobe — é o
    // que faz a recusa de baixo valer.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    if !com_chaveiro_do_mac(&bancada, Some(DEVELOPER_ID_DE_MENTIRA), TIME_DE_MENTIRA) {
        return;
    }
    com_conferencia_oficial_que_aprova(&bancada);
    com_mac_oficial_reaproveitado(&bancada);
    let saida = bancada.rodar(
        &["1.2.3", "--sem-bateria", "--pular", "macos"],
        &ambiente_oficial(DEVELOPER_ID_DE_MENTIRA),
    );
    assert_eq!(
        saida.estado, 0,
        "o controle oficial não passou:\n{}",
        saida.texto
    );
    assert!(
        subiu(&saida, "SEELE_1.2.3_aarch64-apple-darwin.app.tar.gz.sig"),
        "{}",
        saida.diario
    );

    let orfao = "SEELE_1.2.3_x86_64-apple-darwin.app.tar.gz.sig";
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    if !com_chaveiro_do_mac(&bancada, Some(DEVELOPER_ID_DE_MENTIRA), TIME_DE_MENTIRA) {
        return;
    }
    com_conferencia_oficial_que_aprova(&bancada);
    com_mac_oficial_reaproveitado(&bancada);
    com_resto(&bancada);
    escrever(
        &bancada.repo.join("entrega").join(orfao),
        "YXNzaW5hdHVyYSBkZSBtZW50aXJhCg==\n",
        false,
    );
    let saida = bancada.rodar(
        &["1.2.3", "--sem-bateria", "--pular", "macos"],
        &ambiente_oficial(DEVELOPER_ID_DE_MENTIRA),
    );
    assert_ne!(
        saida.estado, 0,
        "o .sig órfão passou no oficial:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains(".sig sem tar") && saida.texto.contains(orfao),
        "{}",
        saida.texto
    );
    assert!(
        bancada.repo.join(RESTO_DE_OUTRA_VERSAO).exists(),
        "a limpeza rodou:\n{}",
        saida.texto
    );
    assert!(
        sem_rede_das_conferencias(&saida) && !saida.diario.contains("ssh"),
        "{}",
        saida.diario
    );
    assert!(
        saida.corpos.is_empty() && !subiu(&saida, orfao),
        "foi ao GitHub:\n{}",
        saida.diario
    );
}

/// A outra arquitetura do Mac, que o build desta máquina não substitui.
fn outra_arquitetura() -> &'static str {
    if std::env::consts::ARCH == "aarch64" {
        "x86_64"
    } else {
        "aarch64"
    }
}

#[test]
fn com_o_mac_oficial_pedido_o_que_ja_esta_em_entrega_e_decidido_antes_de_qualquer_efeito() {
    // A simulação do Snake: o Mac pedido, o `oficial`, e um ZIP do app já em
    // entrega/. Ele só era recusado depois da limpeza, do SSH e do build.
    let outra = outra_arquitetura();
    let nomes = [
        "SEELE_1.2.3_aarch64.app.zip".to_owned(),
        format!("SEELE_1.2.3_{outra}.dmg"),
        format!("SEELE_1.2.3_{outra}-apple-darwin.app.tar.gz.sig"),
    ];
    for nome in &nomes {
        let Some(bancada) = Bancada::nova() else {
            return;
        };
        if !com_chaveiro_do_mac(&bancada, Some(DEVELOPER_ID_DE_MENTIRA), TIME_DE_MENTIRA) {
            return;
        }
        com_resto(&bancada);
        escrever(
            &bancada.repo.join("entrega").join(nome),
            "de uma rodada anterior\n",
            false,
        );
        let saida = bancada.rodar(
            &["1.2.3", "--sem-bateria"],
            &ambiente_oficial(DEVELOPER_ID_DE_MENTIRA),
        );
        assert_ne!(saida.estado, 0, "{nome}: seguiu:\n{}", saida.texto);
        assert!(
            saida.texto.contains("o build não substitui") && saida.texto.contains(nome.as_str()),
            "{nome}: a recusa não veio da decisão do começo:\n{}",
            saida.texto
        );
        assert!(
            bancada.repo.join(RESTO_DE_OUTRA_VERSAO).exists(),
            "{nome}: a limpeza rodou:\n{}",
            saida.texto
        );
        assert!(
            sem_rede_das_conferencias(&saida),
            "{nome}: falou com a rede:\n{}",
            saida.diario
        );
        assert!(
            !saida.diario.contains("ssh") && !saida.diario.contains("notarytool"),
            "{nome}:\n{}",
            saida.diario
        );
        assert!(saida.nada_foi_empacotado(), "{nome}: compilou");
        assert!(saida.corpos.is_empty(), "{nome}: foi ao GitHub");
    }
    // O controle: o DMG desta arquitetura, que o build substitui, não para
    // aqui (a recusa, se houver, é a da conferência depois do build).
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    if !com_chaveiro_do_mac(&bancada, Some(DEVELOPER_ID_DE_MENTIRA), TIME_DE_MENTIRA) {
        return;
    }
    let desta = if outra == "x86_64" {
        "aarch64"
    } else {
        "x86_64"
    };
    escrever(
        &bancada
            .repo
            .join(format!("entrega/SEELE_1.2.3_{desta}.dmg")),
        "de uma rodada anterior\n",
        false,
    );
    let saida = bancada.rodar(
        &["1.2.3", "--sem-bateria"],
        &ambiente_oficial(DEVELOPER_ID_DE_MENTIRA),
    );
    assert!(
        !saida.texto.contains("o build não substitui"),
        "{}",
        saida.texto
    );
    assert!(
        !saida.nada_foi_empacotado(),
        "o build desta arquitetura não rodou:\n{}",
        saida.texto
    );
}

// ---------------------------------------------------------------------------
// Segunda validação do Snake do candidato mínimo: o que é conferido e o que é
// enviado são o mesmo conjunto. As somas e o envio consomem o inventário
// aprovado; em entrega/ só vale arquivo regular.
// ---------------------------------------------------------------------------

#[test]
fn um_arquivo_criado_depois_da_conferencia_nao_vai_ao_github() {
    // A simulação do Snake: o dublê do manifesto deixou, além do latest.json,
    // um arquivo com a versão. Ele entrava nas somas, subia, e a publicação
    // saía com 0. Aqui também pela transferência do Windows que ainda escreve
    // e por outro processo escrevendo no intervalo, com um nome desconhecido
    // e com o nome canônico de um DMG que não estava na entrega aprovada.
    for produtor in [
        "FALSO_MANIFESTO_EXTRA",
        "FALSO_WINDOWS_TARDIO",
        "FALSO_ESCRITA_TARDIA",
    ] {
        for nome in ["notas-1.2.3.txt", "SEELE_1.2.3_aarch64.dmg"] {
            let Some(bancada) = Bancada::nova() else {
                return;
            };
            let saida = bancada.rodar(
                &["1.2.3", "--sem-bateria", "--pular", "macos"],
                &[("SEELE_MAC_ASSINATURA", ""), (produtor, nome)],
            );
            let caso = format!("{nome} por {produtor}");
            assert_ne!(saida.estado, 0, "{caso}: seguiu:\n{}", saida.texto);
            assert!(
                saida.texto.contains("mudou depois da última conferência")
                    && saida.texto.contains(nome),
                "{caso}: a recusa não nomeia o arquivo:\n{}",
                saida.texto
            );
            if produtor == "FALSO_MANIFESTO_EXTRA" {
                // Desde a terceira validação o manifesto lê e escreve na cópia
                // aprovada do publicador, fora de entrega/, e é lá que a sobra
                // aparece (a faxina apaga a cópia).
                assert!(
                    saida.texto.contains("Na cópia aprovada do publicador"),
                    "{caso}:\n{}",
                    saida.texto
                );
            } else {
                assert!(
                    bancada.repo.join("entrega").join(nome).exists(),
                    "{caso}: o arquivo não foi escrito"
                );
            }
            assert!(
                saida.corpos.is_empty() && anexos_que_subiram(&saida).is_empty(),
                "{caso}: foi ao GitHub:\n{}",
                saida.diario
            );
            let somas = std::fs::read_to_string(bancada.repo.join("entrega/SHA256SUMS"))
                .unwrap_or_default();
            assert!(!somas.contains(nome), "{caso}: entrou nas somas:\n{somas}");
        }
    }
}

#[test]
fn as_somas_e_o_envio_usam_o_inventario_aprovado_e_nao_a_pasta() {
    // Guarda de texto: a fonte dos nomes das somas e do laço de envio é o
    // conjunto do envio, e não o `*` da pasta.
    let publicar = std::fs::read_to_string(publicar()).expect("legível");
    let envio = publicar
        .split("passo \"somando os arquivos\"")
        .nth(1)
        .expect("as somas");
    let somas = envio
        .split("conferir_entrega_igual_ao_envio")
        .next()
        .expect("o trecho das somas");
    assert!(
        somas.contains("$(envio_do_release)") && !somas.contains("$(somador) *"),
        "{somas}"
    );
    // O conjunto esperado é fixado uma vez (quarta validação do Snake), e o
    // laço e a comparação final usam ele.
    assert!(
        publicar.contains("ENVIO_ESPERADO=$(envio_do_release com-somas)"),
        "o conjunto esperado não é fixado"
    );
    assert!(
        envio.contains("for nome_do_envio in $ENVIO_ESPERADO"),
        "o laço de envio relê a pasta"
    );
    assert!(
        !envio.contains("for arquivo in \"$RAIZ\"/entrega/*"),
        "o laço de envio relê a pasta"
    );
}

// Só no Unix: o link é feito com `std::os::unix::fs::symlink`, e no Windows
// link simbólico é outra API e pede privilégio. Sem isto o `xtask` nem
// compila lá.
#[cfg(unix)]
#[test]
fn um_link_ou_uma_pasta_com_nome_de_anexo_para_antes_de_qualquer_efeito() {
    // A simulação do Snake: um link simbólico com o nome canônico do DMG,
    // apontando para um arquivo de fora, o Mac pulado e a escolha ausente. A
    // leitura do começo não o via, e só a barreira final o recusava, depois
    // do SSH e do build. Aqui com os nomes do DMG, do tar, do ZIP e da CLI,
    // nos três modos, com o Mac pulado e pedido, e uma pasta com nome de
    // anexo.
    let nomes = [
        "SEELE_1.2.3_aarch64.dmg",
        "SEELE_1.2.3_aarch64-apple-darwin.app.tar.gz",
        "SEELE_1.2.3_aarch64.app.zip",
        "seele-cli-1.2.3-macos.tar.gz",
    ];
    for nome in nomes {
        for modo in ["ausente", "local", "oficial"] {
            for pular in [true, false] {
                let Some(bancada) = Bancada::nova() else {
                    return;
                };
                let Some(ambiente) = modos_da_classificacao(&bancada, modo) else {
                    return;
                };
                com_resto(&bancada);
                let alvo = bancada.base.join("de-fora").join(nome);
                escrever(&alvo, "um arquivo de fora de entrega/\n", false);
                std::fs::create_dir_all(bancada.repo.join("entrega")).expect("entrega/");
                std::os::unix::fs::symlink(&alvo, bancada.repo.join("entrega").join(nome))
                    .expect("o link");
                let mut argumentos = vec!["1.2.3", "--sem-bateria"];
                if pular {
                    argumentos.extend(["--pular", "macos"]);
                }
                let saida = bancada.rodar(&argumentos, &ambiente);
                let caso = format!(
                    "link {nome} em {modo}, Mac {}",
                    if pular { "pulado" } else { "pedido" }
                );
                assert_ne!(saida.estado, 0, "{caso}: seguiu:\n{}", saida.texto);
                assert!(
                    saida.texto.contains("só aceita arquivo regular")
                        && saida.texto.contains(nome)
                        && saida.texto.contains("(link simbólico)"),
                    "{caso}: a recusa não veio da leitura do começo:\n{}",
                    saida.texto
                );
                if let Err(efeito) = nenhum_efeito(&bancada, &saida) {
                    panic!("{caso}: {efeito}\n{}\n{}", saida.texto, saida.diario);
                }
                assert!(!subiu(&saida, nome), "{caso}: subiu");
            }
        }
    }
    // Uma pasta com o nome do DMG.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    com_resto(&bancada);
    escrever(
        &bancada
            .repo
            .join("entrega/SEELE_1.2.3_aarch64.dmg/dentro.txt"),
        "numa pasta\n",
        false,
    );
    let saida = bancada.rodar(
        &["1.2.3", "--sem-bateria", "--pular", "macos"],
        &[("SEELE_MAC_ASSINATURA", "")],
    );
    assert_ne!(saida.estado, 0, "{}", saida.texto);
    assert!(
        saida.texto.contains("(não é arquivo regular)"),
        "{}",
        saida.texto
    );
    if let Err(efeito) = nenhum_efeito(&bancada, &saida) {
        panic!("pasta: {efeito}\n{}\n{}", saida.texto, saida.diario);
    }
    // Uma pasta de teste sem a versão continua ignorada, como sempre.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    escrever(
        &bancada.repo.join("entrega/portatil/dentro.txt"),
        "teste manual\n",
        false,
    );
    let saida = bancada.rodar(
        &["1.2.3", "--sem-bateria", "--pular", "macos"],
        &[("SEELE_MAC_ASSINATURA", "")],
    );
    assert_eq!(
        saida.estado, 0,
        "uma pasta sem a versão parou a publicação:\n{}",
        saida.texto
    );
}

#[test]
fn um_arquivo_criado_durante_a_conferencia_do_mac_nao_entra_no_envio() {
    // O mesmo defeito na conferência do Mac: a marca de aprovação é uma só para
    // a pasta. Um ZIP do app que aparecesse durante a conferência oficial,
    // depois de a lista dos arquivos do Mac ter sido lida, subia ao lado do
    // conjunto oficial. O dublê do `minisign` o escreve na segunda chamada (a
    // primeira é a conferência do reaproveitado, no começo).
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    if !com_chaveiro_do_mac(&bancada, Some(DEVELOPER_ID_DE_MENTIRA), TIME_DE_MENTIRA) {
        return;
    }
    com_conferencia_oficial_que_aprova(&bancada);
    com_mac_oficial_reaproveitado(&bancada);
    let mut ambiente = ambiente_oficial(DEVELOPER_ID_DE_MENTIRA);
    ambiente.push(("FALSO_MINISIGN_ESCREVE", "SEELE_1.2.3_aarch64.app.zip"));
    ambiente.push(("FALSO_MINISIGN_ESCREVE_NA", "2"));
    let saida = bancada.rodar(&["1.2.3", "--sem-bateria", "--pular", "macos"], &ambiente);
    assert!(
        bancada.repo.join(ZIP_DO_APP).exists(),
        "o dublê não escreveu o ZIP:\n{}",
        saida.diario
    );
    assert_ne!(
        saida.estado, 0,
        "o ZIP subiu ao lado do oficial sem conferência:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("mudou durante as conferências"),
        "{}",
        saida.texto
    );
    assert!(
        saida.corpos.is_empty() && anexos_que_subiram(&saida).is_empty(),
        "foi ao GitHub:\n{}",
        saida.diario
    );
}

#[test]
fn o_tar_universal_do_ci_fica_fora_da_lista_e_para_antes_de_qualquer_efeito() {
    // A ressalva do Snake, registrada como limitação: o conjunto universal do
    // CI numa retomada daqui para antes de qualquer efeito, dizendo o nome.
    for nome in [
        "SEELE_1.2.3_universal.app.tar.gz",
        "SEELE_1.2.3_universal.app.tar.gz.sig",
    ] {
        let Some(bancada) = Bancada::nova() else {
            return;
        };
        com_resto(&bancada);
        escrever(&bancada.repo.join("entrega").join(nome), "do CI\n", false);
        let saida = bancada.rodar(
            &["1.2.3", "--sem-bateria", "--pular", "macos"],
            &[("SEELE_MAC_ASSINATURA", "local")],
        );
        assert_ne!(saida.estado, 0, "{nome}: subiu:\n{}", saida.texto);
        assert!(
            saida.texto.contains("não é anexo conhecido") && saida.texto.contains(nome),
            "{nome}:\n{}",
            saida.texto
        );
        if let Err(efeito) = nenhum_efeito(&bancada, &saida) {
            panic!("{nome}: {efeito}\n{}\n{}", saida.texto, saida.diario);
        }
    }
}

// ---------------------------------------------------------------------------
// Terceira validação do Snake do candidato mínimo: os bytes enviados são os
// aprovados, e o sucesso exige o conjunto inteiro. O publicador copia o
// inventário aprovado para uma pasta privada (fora de entrega/), fixa as
// somas, e o manifesto, o SHA256SUMS e o envio usam a cópia.
// ---------------------------------------------------------------------------

/// O aprovado que os testes trocam: o `.deb` do dublê do Linux, presente em
/// toda publicação da bancada.
const ALVO_DA_TROCA: &str = "seele_1.2.3_amd64.deb";

/// Roda com `TMPDIR` dentro da bancada, para achar (e não achar) a cópia
/// privada do publicador.
fn rodar_com_tmp(
    bancada: &Bancada,
    argumentos: &[&str],
    ambiente: &[(&'static str, &'static str)],
) -> Saida {
    let tmp = bancada.base.join("tmp");
    std::fs::create_dir_all(&tmp).expect("o tmp da bancada");
    let tmp: &'static str = Box::leak(tmp.display().to_string().into_boxed_str());
    let mut ambiente = ambiente.to_vec();
    ambiente.push(("TMPDIR", tmp));
    bancada.rodar(argumentos, &ambiente)
}

/// Sobrou a pasta temporária do publicador (e com ela a cópia aprovada)?
fn sobrou_a_copia(bancada: &Bancada) -> bool {
    std::fs::read_dir(bancada.base.join("tmp"))
        .map(|entradas| {
            entradas.flatten().any(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("seele-publicar")
            })
        })
        .unwrap_or(false)
}

/// Os anexos que uma casa recebeu (o dublê do `curl` guarda os bytes).
fn recebidos(bancada: &Bancada, casa: &str) -> std::collections::BTreeMap<String, Vec<u8>> {
    let pasta = bancada.base.join("recebidos").join(casa.replace('/', "_"));
    std::fs::read_dir(pasta)
        .map(|entradas| {
            entradas
                .flatten()
                .map(|e| {
                    (
                        e.file_name().to_string_lossy().into_owned(),
                        std::fs::read(e.path()).expect("legível"),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

fn sha256(bytes: &[u8]) -> String {
    use std::io::Write;
    let mut filho = Command::new("shasum")
        .args(["-a", "256"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("shasum");
    filho
        .stdin
        .take()
        .expect("entrada")
        .write_all(bytes)
        .expect("escrita");
    let saida = filho.wait_with_output().expect("shasum");
    String::from_utf8_lossy(&saida.stdout)
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_owned()
}

/// O `SHA256SUMS` recebido descreve exatamente os outros anexos recebidos, com
/// as somas dos bytes que chegaram.
fn somas_batem_com_o_recebido(
    recebido: &std::collections::BTreeMap<String, Vec<u8>>,
) -> Result<(), String> {
    let somas =
        String::from_utf8_lossy(recebido.get("SHA256SUMS").ok_or("sem SHA256SUMS")?).into_owned();
    let mut listados = std::collections::BTreeSet::new();
    for linha in somas.lines().filter(|l| !l.trim().is_empty()) {
        let mut partes = linha.split_whitespace();
        let (soma, nome) = (
            partes.next().unwrap_or_default(),
            partes.next().unwrap_or_default(),
        );
        let bytes = recebido
            .get(nome)
            .ok_or(format!("{nome} está no SHA256SUMS e não chegou"))?;
        if sha256(bytes) != soma {
            return Err(format!(
                "{nome}: a soma do SHA256SUMS não é a dos bytes recebidos"
            ));
        }
        listados.insert(nome.to_owned());
    }
    for nome in recebido.keys().filter(|n| n.as_str() != "SHA256SUMS") {
        if !listados.contains(nome) {
            return Err(format!("{nome} chegou e não está no SHA256SUMS"));
        }
    }
    Ok(())
}

/// Os 14 anexos da base, em `local` ou no `oficial` reaproveitado.
fn os_14_anexos() -> std::collections::BTreeSet<String> {
    [
        "SEELE_1.2.3_aarch64.dmg",
        "SEELE_1.2.3_aarch64-apple-darwin.app.tar.gz",
        "SEELE_1.2.3_aarch64-apple-darwin.app.tar.gz.sig",
        "seele-cli-1.2.3-macos.tar.gz",
        "seele-cli-1.2.3-linux.tar.gz",
        "seele-cli-1.2.3-windows-x86_64.zip",
        "SEELE_1.2.3_x64-instalador.exe",
        "SEELE_1.2.3_x64-instalador.exe.sig",
        "SEELE_1.2.3_x64-portatil.tar.gz",
        "SEELE_1.2.3_x64-portatil.tar.gz.sig",
        "seele_1.2.3_amd64.deb",
        "seele_1.2.3_amd64.deb.sig",
        "latest.json",
        "SHA256SUMS",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect()
}

/// Uma publicação completa de brinquedo em `local` (os três empacotadores) ou
/// no `oficial` (o Mac reaproveitado, com a conferência criptográfica como
/// dublê que aprova). Devolve `None` sem o `openssl`.
fn publicacao_completa(
    bancada: &Bancada,
    modo: &str,
    casas: &'static str,
    extra: &[(&'static str, &'static str)],
) -> Option<Saida> {
    let mut ambiente: Vec<(&'static str, &'static str)> = vec![
        ("SEELE_REPO", casas),
        (
            "FALSO_LINUX_ARQUIVOS",
            "seele_%s_amd64.deb.sig seele-cli-%s-linux.tar.gz",
        ),
        ("FALSO_WINDOWS_ARQUIVOS", "seele-cli-%s-windows-x86_64.zip"),
    ];
    let mut argumentos = vec!["1.2.3", "--sem-bateria"];
    if modo == "oficial" {
        if !com_chaveiro_do_mac(bancada, Some(DEVELOPER_ID_DE_MENTIRA), TIME_DE_MENTIRA) {
            return None;
        }
        com_conferencia_oficial_que_aprova(bancada);
        com_mac_oficial_reaproveitado(bancada);
        ambiente.extend(ambiente_oficial(DEVELOPER_ID_DE_MENTIRA));
        argumentos.extend(["--pular", "macos"]);
    } else {
        if !com_chaveiro_do_mac(bancada, None, TIME_DE_MENTIRA) {
            return None;
        }
        ambiente.push(("SEELE_MAC_ASSINATURA", "local"));
        ambiente.push((
            "FALSO_MACOS_ARQUIVOS",
            "SEELE_%s_aarch64.dmg SEELE_%s_aarch64-apple-darwin.app.tar.gz \
             SEELE_%s_aarch64-apple-darwin.app.tar.gz.sig seele-cli-%s-macos.tar.gz",
        ));
    }
    ambiente.extend_from_slice(extra);
    Some(rodar_com_tmp(bancada, &argumentos, &ambiente))
}

#[test]
fn a_publicacao_completa_sobe_o_conjunto_aprovado_com_as_somas_dos_bytes_recebidos() {
    // O caminho normal: `local` e `oficial`, uma e duas casas. Sai com 0, cada
    // casa recebe exatamente os 14 anexos, o SHA256SUMS recebido bate com os
    // bytes recebidos, e a cópia privada não sobra.
    for modo in ["local", "oficial"] {
        for casas in ["casa/nova", "casa/nova casa/velha"] {
            let Some(bancada) = Bancada::nova() else {
                return;
            };
            let Some(saida) = publicacao_completa(&bancada, modo, casas, &[]) else {
                return;
            };
            let caso = format!("{modo} em {casas}");
            assert_eq!(saida.estado, 0, "{caso}:\n{}", saida.texto);
            for casa in casas.split(' ') {
                let recebido = recebidos(&bancada, casa);
                let nomes: std::collections::BTreeSet<String> = recebido.keys().cloned().collect();
                assert_eq!(
                    nomes,
                    os_14_anexos(),
                    "{caso}: {casa} não recebeu o conjunto exato"
                );
                if let Err(erro) = somas_batem_com_o_recebido(&recebido) {
                    panic!("{caso}: {casa}: {erro}");
                }
            }
            assert!(!sobrou_a_copia(&bancada), "{caso}: a cópia privada sobrou");
            assert!(
                !bancada.repo.join("entrega/aprovados").exists(),
                "{caso}: a cópia foi parar em entrega/"
            );
        }
    }
}

#[test]
fn um_pacote_trocado_com_o_mesmo_nome_nao_sobe_com_os_bytes_novos() {
    // A simulação do Snake: o conteúdo de um pacote aprovado é trocado, com o
    // mesmo nome, depois da conferência. O upload recebia os bytes novos e o
    // processo saía com 0.
    let original = b"deb\n".to_vec();
    // Antes das somas, em entrega/: para antes do GitHub.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let Some(saida) = publicacao_completa(
        &bancada,
        "local",
        "casa/nova",
        &[
            ("FALSO_TROCA_EM", "antes-das-somas"),
            ("FALSO_TROCA_ALVO", ALVO_DA_TROCA),
        ],
    ) else {
        return;
    };
    assert_ne!(saida.estado, 0, "antes das somas: seguiu:\n{}", saida.texto);
    assert!(
        saida.texto.contains("Bytes diferentes dos aprovados")
            && saida.texto.contains(ALVO_DA_TROCA),
        "{}",
        saida.texto
    );
    assert!(
        recebidos(&bancada, "casa/nova").is_empty() && saida.corpos.is_empty(),
        "antes das somas: foi ao GitHub"
    );
    assert!(!sobrou_a_copia(&bancada), "antes das somas: a cópia sobrou");
    // Depois das somas, em entrega/: sobe a cópia aprovada, com os bytes
    // aprovados, e o SHA256SUMS bate.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let Some(saida) = publicacao_completa(
        &bancada,
        "local",
        "casa/nova",
        &[
            ("FALSO_TROCA_EM", "depois-das-somas"),
            ("FALSO_TROCA_ALVO", ALVO_DA_TROCA),
        ],
    ) else {
        return;
    };
    assert!(
        bancada.base.join("troca.feita").exists(),
        "depois das somas: a troca não aconteceu"
    );
    assert_eq!(saida.estado, 0, "depois das somas:\n{}", saida.texto);
    let recebido = recebidos(&bancada, "casa/nova");
    assert_eq!(
        recebido.get(ALVO_DA_TROCA),
        Some(&original),
        "depois das somas: subiram os bytes trocados"
    );
    somas_batem_com_o_recebido(&recebido).expect("depois das somas: o SHA256SUMS");
    assert!(
        !sobrou_a_copia(&bancada),
        "depois das somas: a cópia sobrou"
    );
    // Depois das somas, na cópia privada: interrompe, e o trocado não sobe.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let Some(saida) = publicacao_completa(
        &bancada,
        "local",
        "casa/nova",
        &[
            ("FALSO_TROCA_EM", "depois-das-somas"),
            ("FALSO_TROCA_ALVO", ALVO_DA_TROCA),
            ("FALSO_TROCA_ONDE", "copia"),
        ],
    ) else {
        return;
    };
    assert_ne!(saida.estado, 0, "na cópia: seguiu:\n{}", saida.texto);
    assert!(
        saida.texto.contains("com os bytes aprovados") && saida.texto.contains(ALVO_DA_TROCA),
        "{}",
        saida.texto
    );
    assert!(
        !recebidos(&bancada, "casa/nova").contains_key(ALVO_DA_TROCA),
        "na cópia: o trocado subiu"
    );
    assert!(!sobrou_a_copia(&bancada), "na cópia: a cópia sobrou");
    // Entre as casas: a segunda para antes do GitHub; a primeira recebeu o
    // conjunto aprovado.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let Some(saida) = publicacao_completa(
        &bancada,
        "local",
        "casa/nova casa/velha",
        &[
            ("FALSO_TROCA_EM", "entre-casas"),
            ("FALSO_TROCA_ALVO", ALVO_DA_TROCA),
        ],
    ) else {
        return;
    };
    assert_ne!(saida.estado, 0, "entre as casas: seguiu:\n{}", saida.texto);
    assert!(
        saida.texto.contains("Bytes diferentes dos aprovados")
            && saida.texto.contains(ALVO_DA_TROCA),
        "{}",
        saida.texto
    );
    let primeira = recebidos(&bancada, "casa/nova");
    assert_eq!(
        primeira.get(ALVO_DA_TROCA),
        Some(&original),
        "entre as casas: a primeira recebeu outros bytes"
    );
    somas_batem_com_o_recebido(&primeira).expect("entre as casas: o SHA256SUMS da primeira");
    assert!(
        recebidos(&bancada, "casa/velha").is_empty(),
        "entre as casas: a segunda recebeu anexos"
    );
    assert!(!sobrou_a_copia(&bancada), "entre as casas: a cópia sobrou");
}

#[test]
fn um_aprovado_ausente_ilegivel_ou_link_nao_termina_com_sucesso() {
    // A simulação do Snake: um aprovado indisponível depois das somas ficava
    // listado no SHA256SUMS, faltava no upload, e o processo saía com 0.
    for como in ["remove", "ilegivel", "link"] {
        // Em entrega/, antes das somas e entre as casas: interrompe antes do
        // GitHub daquela casa, nomeando o arquivo.
        for (momento, casas) in [
            ("antes-das-somas", "casa/nova"),
            ("entre-casas", "casa/nova casa/velha"),
        ] {
            let Some(bancada) = Bancada::nova() else {
                return;
            };
            let Some(saida) = publicacao_completa(
                &bancada,
                "local",
                casas,
                &[
                    ("FALSO_TROCA_EM", momento),
                    ("FALSO_TROCA_ALVO", ALVO_DA_TROCA),
                    ("FALSO_TROCA_COMO", como),
                ],
            ) else {
                return;
            };
            let caso = format!("{como} em entrega/, {momento}");
            assert_ne!(saida.estado, 0, "{caso}: seguiu:\n{}", saida.texto);
            assert!(
                saida.texto.contains(ALVO_DA_TROCA)
                    && saida.texto.contains("mudou depois da última conferência"),
                "{caso}:\n{}",
                saida.texto
            );
            let ultima = casas.split(' ').next_back().expect("uma casa");
            assert!(
                recebidos(&bancada, ultima).is_empty(),
                "{caso}: {ultima} recebeu anexos"
            );
            assert!(!sobrou_a_copia(&bancada), "{caso}: a cópia sobrou");
        }
        // Na cópia privada, depois das somas: interrompe no envio, nomeando o
        // arquivo, e a casa não fica com sucesso.
        let Some(bancada) = Bancada::nova() else {
            return;
        };
        let Some(saida) = publicacao_completa(
            &bancada,
            "local",
            "casa/nova",
            &[
                ("FALSO_TROCA_EM", "depois-das-somas"),
                ("FALSO_TROCA_ALVO", ALVO_DA_TROCA),
                ("FALSO_TROCA_COMO", como),
                ("FALSO_TROCA_ONDE", "copia"),
            ],
        ) else {
            return;
        };
        let caso = format!("{como} na cópia, depois das somas");
        assert_ne!(saida.estado, 0, "{caso}: seguiu:\n{}", saida.texto);
        assert!(
            saida.texto.contains(ALVO_DA_TROCA) && saida.texto.contains("não subiu a casa/nova"),
            "{caso}:\n{}",
            saida.texto
        );
        assert!(
            !recebidos(&bancada, "casa/nova").contains_key(ALVO_DA_TROCA),
            "{caso}: subiu"
        );
        assert!(!sobrou_a_copia(&bancada), "{caso}: a cópia sobrou");
        // O controle: em entrega/, depois das somas, a cópia aprovada sobe
        // inteira, com os bytes aprovados.
        let Some(bancada) = Bancada::nova() else {
            return;
        };
        let Some(saida) = publicacao_completa(
            &bancada,
            "local",
            "casa/nova",
            &[
                ("FALSO_TROCA_EM", "depois-das-somas"),
                ("FALSO_TROCA_ALVO", ALVO_DA_TROCA),
                ("FALSO_TROCA_COMO", como),
            ],
        ) else {
            return;
        };
        let caso = format!("{como} em entrega/, depois das somas");
        assert_eq!(saida.estado, 0, "{caso}:\n{}", saida.texto);
        let recebido = recebidos(&bancada, "casa/nova");
        let nomes: std::collections::BTreeSet<String> = recebido.keys().cloned().collect();
        assert_eq!(nomes, os_14_anexos(), "{caso}: o conjunto não veio inteiro");
        somas_batem_com_o_recebido(&recebido).expect("o SHA256SUMS");
    }
}

// Só no Unix: o link é feito com `std::os::unix::fs::symlink`, e no Windows
// link simbólico é outra API e pede privilégio. Sem isto o `xtask` nem
// compila lá.
#[cfg(unix)]
#[test]
fn um_link_oculto_em_entrega_tambem_para_antes_de_qualquer_efeito() {
    // A baixa da terceira validação do Snake: um link de nome iniciado por
    // ponto não interrompia a publicação.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    com_resto(&bancada);
    let alvo = bancada.base.join("de-fora/alvo");
    escrever(&alvo, "de fora\n", false);
    std::fs::create_dir_all(bancada.repo.join("entrega")).expect("entrega/");
    std::os::unix::fs::symlink(&alvo, bancada.repo.join("entrega/.SEELE_1.2.3_aarch64.dmg"))
        .expect("o link");
    let saida = bancada.rodar(
        &["1.2.3", "--sem-bateria", "--pular", "macos"],
        &[("SEELE_MAC_ASSINATURA", "")],
    );
    assert_ne!(saida.estado, 0, "o link oculto passou:\n{}", saida.texto);
    assert!(
        saida.texto.contains(".SEELE_1.2.3_aarch64.dmg")
            && saida.texto.contains("(link simbólico)"),
        "{}",
        saida.texto
    );
    if let Err(efeito) = nenhum_efeito(&bancada, &saida) {
        panic!("{efeito}\n{}\n{}", saida.texto, saida.diario);
    }
    // O `.DS_Store` do Finder continua não contando.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    escrever(&bancada.repo.join("entrega/.DS_Store"), "finder\n", false);
    let saida = bancada.rodar(
        &["1.2.3", "--sem-bateria", "--pular", "macos"],
        &[("SEELE_MAC_ASSINATURA", "")],
    );
    assert_eq!(
        saida.estado, 0,
        "o .DS_Store parou a publicação:\n{}",
        saida.texto
    );
}

// ---------------------------------------------------------------------------
// Quarta validação do Snake do candidato mínimo: a conferência do Mac lê a
// cópia aprovada que sobe, os bytes são conferidos na mesma leitura que os
// entrega ao `curl`, e o conjunto esperado (com o `latest.json` previsto) é
// fixo para a rodada.
// ---------------------------------------------------------------------------

/// O verificador instrumentado: as provas criptográficas do Mac oficial anotam
/// os caminhos que recebem, se a cópia aprovada já existe, e a soma do que
/// leram. Com `FALSO_TROCA_NA_CONFERENCIA`, o tar, o DMG e a CLI de entrega/
/// são trocados no começo da conferência que roda com a cópia de pé e
/// devolvidos no fim dela (`cp -p`, os mesmos bytes e a mesma data). Com
/// `FALSO_TROCA_NA_COPIA=<nome>`, é a cópia aprovada que é reescrita ali.
fn com_verificador_instrumentado(bancada: &Bancada) {
    let trocada = bancada.base.join("cli-trocada");
    escrever(&trocada.join("seeled"), "#!/bin/sh\necho trocado\n", true);
    let feito = Command::new("tar")
        .arg("-czf")
        .arg(bancada.base.join("cli-trocada.tar.gz"))
        .arg("-C")
        .arg(&trocada)
        .arg("seeled")
        .status()
        .expect("tar");
    assert!(feito.success(), "o tar da CLI trocada");
    escrever(
        &bancada.base.join("instrumento.sh"),
        r#"
conferir_entrega_final_do_mac() {
    ins_copia=nao
    for ins_d in "${TMPDIR:-/tmp}"/seele-publicar.*/aprovados; do [ -d "$ins_d" ] && ins_copia=sim; done
    printf 'instrumento final %s %s copia=%s\n' "$1" "$2" "$ins_copia" >> "$SEELE_TESTE_DIARIO"
    if [ "$ins_copia" = sim ] && [ -n "${FALSO_TROCA_NA_CONFERENCIA:-}" ]; then
        mkdir -p "$RAIZ/../guardados"
        for ins_n in SEELE_1.2.3_aarch64-apple-darwin.app.tar.gz SEELE_1.2.3_aarch64.dmg seele-cli-1.2.3-macos.tar.gz; do
            cp -p "$RAIZ/entrega/$ins_n" "$RAIZ/../guardados/$ins_n"
        done
        echo 'tar trocado durante a conferência' > "$RAIZ/entrega/SEELE_1.2.3_aarch64-apple-darwin.app.tar.gz"
        echo 'dmg trocado durante a conferência' > "$RAIZ/entrega/SEELE_1.2.3_aarch64.dmg"
        cp "$RAIZ/../cli-trocada.tar.gz" "$RAIZ/entrega/seele-cli-1.2.3-macos.tar.gz"
        echo feita >> "$RAIZ/../troca-na-conferencia"
    fi
    if [ "$ins_copia" = sim ] && [ -n "${FALSO_TROCA_NA_COPIA:-}" ]; then
        for ins_d in "${TMPDIR:-/tmp}"/seele-publicar.*/aprovados; do
            chmod u+w "$ins_d/$FALSO_TROCA_NA_COPIA"
            echo 'cópia reescrita durante a conferência' > "$ins_d/$FALSO_TROCA_NA_COPIA"
        done
    fi
    printf 'leu tar %s\nleu dmg %s\n' "$(shasum -a 256 < "$1" | cut -d' ' -f1)" "$(shasum -a 256 < "$2" | cut -d' ' -f1)" >> "$SEELE_TESTE_DIARIO"
    return 0
}
conferir_codigo_oficial_do_mac() {
    printf 'leu seeled %s\n' "$(shasum -a 256 < "$1" | cut -d' ' -f1)" >> "$SEELE_TESTE_DIARIO"
    if [ -d "$RAIZ/../guardados" ]; then
        cp -p "$RAIZ/../guardados"/* "$RAIZ/entrega/"
        rm -rf "$RAIZ/../guardados"
    fi
    return 0
}
"#,
        false,
    );
}

/// As somas que o verificador instrumentado anotou para `o_que` (`tar`, `dmg`
/// ou `seeled`).
fn lido_pelo_verificador(saida: &Saida, o_que: &str) -> Vec<String> {
    let prefixo = format!("leu {o_que} ");
    saida
        .diario
        .lines()
        .filter_map(|l| l.strip_prefix(prefixo.as_str()).map(str::to_owned))
        .collect()
}

#[test]
fn a_conferencia_do_mac_le_a_copia_aprovada_que_sobe() {
    // No `oficial`, a conferência que roda com a cópia aprovada de pé recebe
    // os caminhos da cópia, e nunca os de entrega/. A de antes de qualquer
    // efeito (o Mac reaproveitado) roda antes de a cópia existir.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    com_verificador_instrumentado(&bancada);
    let Some(saida) = publicacao_completa(&bancada, "oficial", "casa/nova", &[]) else {
        return;
    };
    assert_eq!(saida.estado, 0, "{}", saida.texto);
    let chamadas: Vec<&str> = saida
        .diario
        .lines()
        .filter(|l| l.starts_with("instrumento final "))
        .collect();
    assert!(
        !chamadas
            .iter()
            .any(|l| l.contains("/entrega/") && l.ends_with("copia=sim")),
        "com a cópia de pé, a conferência leu entrega/:\n{}",
        chamadas.join("\n")
    );
    assert!(
        chamadas.iter().any(|l| l
            .contains("/aprovados/SEELE_1.2.3_aarch64-apple-darwin.app.tar.gz")
            && l.contains("/aprovados/SEELE_1.2.3_aarch64.dmg")
            && l.ends_with("copia=sim")),
        "nenhuma conferência leu a cópia aprovada:\n{}",
        chamadas.join("\n")
    );
    // No `local`, a mesma regra para o `.sig` do atualizador (o `minisign`).
    // A prova do par da chave, no começo, confere um arquivo de nada numa
    // pasta temporária, e não é conferência do que sobe.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let Some(saida) = publicacao_completa(&bancada, "local", "casa/nova", &[]) else {
        return;
    };
    assert_eq!(saida.estado, 0, "{}", saida.texto);
    let conferencias: Vec<&str> = saida
        .diario
        .lines()
        .filter(|l| l.starts_with("minisign ") && l.contains(" -m ") && !l.contains("prova.txt"))
        .collect();
    assert!(
        !conferencias.is_empty(),
        "o local não conferiu o .sig:\n{}",
        saida.diario
    );
    for linha in &conferencias {
        assert!(
            linha.contains("/aprovados/") && !linha.contains("/entrega/"),
            "o local conferiu outro arquivo: {linha}"
        );
    }
}

#[test]
fn um_pacote_trocado_e_devolvido_durante_a_conferencia_nao_muda_o_conferido_nem_o_enviado() {
    // A janela que o Snake apontou: trocar e devolver um arquivo de entrega/
    // no meio da conferência fazia ela conferir bytes que não sobem.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    com_verificador_instrumentado(&bancada);
    let Some(saida) = publicacao_completa(
        &bancada,
        "oficial",
        "casa/nova",
        &[("FALSO_TROCA_NA_CONFERENCIA", "1")],
    ) else {
        return;
    };
    assert!(
        bancada.base.join("troca-na-conferencia").exists(),
        "a troca não aconteceu:\n{}",
        saida.diario
    );
    assert_eq!(saida.estado, 0, "{}", saida.texto);
    for (o_que, original) in [
        ("tar", "tar de mentira\n"),
        ("dmg", "dmg de uma rodada anterior\n"),
        ("seeled", "#!/bin/sh\n"),
    ] {
        let lidos = lido_pelo_verificador(&saida, o_que);
        assert!(!lidos.is_empty(), "o verificador não leu o {o_que}");
        assert!(
            lidos.iter().all(|l| *l == sha256(original.as_bytes())),
            "o verificador leu outro {o_que}: {lidos:?}"
        );
    }
    let recebido = recebidos(&bancada, "casa/nova");
    assert_eq!(
        recebido.get("SEELE_1.2.3_aarch64-apple-darwin.app.tar.gz"),
        Some(&b"tar de mentira\n".to_vec())
    );
    assert_eq!(
        recebido.get("SEELE_1.2.3_aarch64.dmg"),
        Some(&b"dmg de uma rodada anterior\n".to_vec())
    );
    assert_eq!(
        recebido.get("seele-cli-1.2.3-macos.tar.gz"),
        std::fs::read(bancada.repo.join("entrega/seele-cli-1.2.3-macos.tar.gz"))
            .ok()
            .as_ref(),
        "a CLI que subiu não é a aprovada"
    );
    somas_batem_com_o_recebido(&recebido).expect("o SHA256SUMS");
    assert!(!sobrou_a_copia(&bancada), "a cópia sobrou");
    // A cópia reescrita durante a conferência (um processo do mesmo usuário
    // na pasta 700): para depois dela, antes do GitHub.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    com_verificador_instrumentado(&bancada);
    let Some(saida) = publicacao_completa(
        &bancada,
        "oficial",
        "casa/nova",
        &[(
            "FALSO_TROCA_NA_COPIA",
            "SEELE_1.2.3_aarch64-apple-darwin.app.tar.gz",
        )],
    ) else {
        return;
    };
    assert_ne!(
        saida.estado, 0,
        "a cópia reescrita seguiu:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains(
            "a cópia aprovada do publicador (fora de entrega/) mudou durante as conferências"
        ),
        "{}",
        saida.texto
    );
    assert!(
        recebidos(&bancada, "casa/nova").is_empty() && saida.corpos.is_empty(),
        "foi ao GitHub"
    );
    assert!(!sobrou_a_copia(&bancada), "a cópia sobrou");
}

#[test]
fn o_latest_json_previsto_e_parte_do_conjunto_fixo_de_cada_casa() {
    // A alta residual do Snake: a presença do latest.json na hora decidia o
    // laço e a lista esperada, e um latest.json que sumisse encolhia a lista.
    // Na cópia, depois das somas, antes do laço: removido, esvaziado ou
    // alterado interrompe, e ele não sobe.
    for como in ["remove", "vazio", "bytes"] {
        let Some(bancada) = Bancada::nova() else {
            return;
        };
        let Some(saida) = publicacao_completa(
            &bancada,
            "local",
            "casa/nova",
            &[
                ("FALSO_TROCA_EM", "depois-das-somas"),
                ("FALSO_TROCA_ALVO", "latest.json"),
                ("FALSO_TROCA_COMO", como),
                ("FALSO_TROCA_ONDE", "copia"),
            ],
        ) else {
            return;
        };
        let caso = format!("latest.json {como}, antes do laço");
        assert!(
            bancada.base.join("troca.feita").exists(),
            "{caso}: a troca não aconteceu"
        );
        assert_ne!(saida.estado, 0, "{caso}: seguiu:\n{}", saida.texto);
        assert!(
            saida.texto.contains("«latest.json»") && saida.texto.contains("não subiu a casa/nova"),
            "{caso}:\n{}",
            saida.texto
        );
        let recebido = recebidos(&bancada, "casa/nova");
        assert!(
            !recebido.contains_key("latest.json") && !recebido.contains_key("SHA256SUMS"),
            "{caso}: subiu"
        );
        assert!(!sobrou_a_copia(&bancada), "{caso}: a cópia sobrou");
    }
    // Entre as casas (depois das somas da segunda): a primeira fica inteira,
    // a segunda para sem o latest.json.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let Some(saida) = publicacao_completa(
        &bancada,
        "local",
        "casa/nova casa/velha",
        &[
            ("FALSO_TROCA_EM", "depois-das-somas-2"),
            ("FALSO_TROCA_ALVO", "latest.json"),
            ("FALSO_TROCA_COMO", "remove"),
            ("FALSO_TROCA_ONDE", "copia"),
        ],
    ) else {
        return;
    };
    assert!(
        bancada.base.join("troca.feita").exists(),
        "entre as casas: a troca não aconteceu"
    );
    assert_ne!(saida.estado, 0, "entre as casas: seguiu:\n{}", saida.texto);
    assert!(
        saida.texto.contains("«latest.json»") && saida.texto.contains("não subiu a casa/velha"),
        "{}",
        saida.texto
    );
    let nomes: std::collections::BTreeSet<String> =
        recebidos(&bancada, "casa/nova").keys().cloned().collect();
    assert_eq!(
        nomes,
        os_14_anexos(),
        "entre as casas: a primeira não ficou inteira"
    );
    assert!(
        !recebidos(&bancada, "casa/velha").contains_key("latest.json"),
        "entre as casas: a segunda recebeu o latest.json"
    );
    assert!(!sobrou_a_copia(&bancada), "entre as casas: a cópia sobrou");
    // Previsto e não gerado pelo manifesto, na primeira e na segunda casa:
    // interrompe antes do GitHub daquela casa.
    for (casas, sem, inteira) in [
        ("casa/nova", "casa/nova", None),
        ("casa/nova casa/velha", "casa/velha", Some("casa/nova")),
    ] {
        let Some(bancada) = Bancada::nova() else {
            return;
        };
        let Some(saida) = publicacao_completa(
            &bancada,
            "local",
            casas,
            &[("FALSO_MANIFESTO_SEM_LATEST", sem)],
        ) else {
            return;
        };
        let caso = format!("manifesto sem latest.json em {sem}");
        assert_ne!(saida.estado, 0, "{caso}: seguiu:\n{}", saida.texto);
        assert!(
            saida.texto.contains("a rodada prevê o latest.json"),
            "{caso}:\n{}",
            saida.texto
        );
        assert!(
            recebidos(&bancada, sem).is_empty(),
            "{caso}: {sem} recebeu anexos"
        );
        if let Some(casa) = inteira {
            let nomes: std::collections::BTreeSet<String> =
                recebidos(&bancada, casa).keys().cloned().collect();
            assert_eq!(nomes, os_14_anexos(), "{caso}: {casa} não ficou inteira");
        }
        assert!(!sobrou_a_copia(&bancada), "{caso}: a cópia sobrou");
    }
}

#[test]
fn uma_rodada_sem_manifesto_sobe_como_na_base() {
    // Sem nenhum `.sig` (--sem-assinatura), a rodada não prevê o latest.json:
    // sobe o inventário e o SHA256SUMS, e sai com 0, como na base.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    if !com_chaveiro_do_mac(&bancada, None, TIME_DE_MENTIRA) {
        return;
    }
    let saida = rodar_com_tmp(
        &bancada,
        &["1.2.3", "--sem-bateria", "--sem-assinatura"],
        &[
            ("SEELE_REPO", "casa/nova"),
            ("TAURI_SIGNING_PRIVATE_KEY", ""),
            ("SEELE_MAC_ASSINATURA", "local"),
            (
                "FALSO_MACOS_ARQUIVOS",
                "SEELE_%s_aarch64.dmg seele-cli-%s-macos.tar.gz",
            ),
            ("FALSO_LINUX_ARQUIVOS", "seele-cli-%s-linux.tar.gz"),
            ("FALSO_WINDOWS_ARQUIVOS", "seele-cli-%s-windows-x86_64.zip"),
        ],
    );
    assert_eq!(saida.estado, 0, "{}", saida.texto);
    let recebido = recebidos(&bancada, "casa/nova");
    let nomes: std::collections::BTreeSet<String> = recebido.keys().cloned().collect();
    let esperados: std::collections::BTreeSet<String> = [
        "SEELE_1.2.3_aarch64.dmg",
        "seele-cli-1.2.3-macos.tar.gz",
        "seele-cli-1.2.3-linux.tar.gz",
        "seele-cli-1.2.3-windows-x86_64.zip",
        "SEELE_1.2.3_x64-instalador.exe",
        "SEELE_1.2.3_x64-portatil.tar.gz",
        "seele_1.2.3_amd64.deb",
        "SHA256SUMS",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    assert_eq!(nomes, esperados, "{}", saida.diario);
    somas_batem_com_o_recebido(&recebido).expect("o SHA256SUMS");
    assert!(!sobrou_a_copia(&bancada), "a cópia sobrou");
}

#[test]
fn a_copia_aprovada_some_tambem_com_sinal() {
    // A limpeza da cópia num Ctrl-C e num TERM, com ela de pé (no meio do
    // manifesto). Sucesso e erro estão nos outros testes desta seção.
    for (sinal, estado) in [("INT", 130), ("TERM", 143)] {
        let Some(bancada) = Bancada::nova() else {
            return;
        };
        let Some(saida) = publicacao_completa(
            &bancada,
            "local",
            "casa/nova",
            &[("FALSO_MANIFESTO_SINAL", sinal)],
        ) else {
            return;
        };
        assert_eq!(saida.estado, estado, "{sinal}:\n{}", saida.texto);
        assert!(!sobrou_a_copia(&bancada), "{sinal}: a cópia sobrou");
        assert!(
            recebidos(&bancada, "casa/nova").is_empty(),
            "{sinal}: foi ao GitHub"
        );
    }
}

// Só no Unix: o link é feito com `std::os::unix::fs::symlink`, e no Windows
// link simbólico é outra API e pede privilégio. Sem isto o `xtask` nem
// compila lá.
#[cfg(unix)]
#[test]
fn um_link_de_nome_com_dois_pontos_tambem_para_antes_de_qualquer_efeito() {
    // A baixa da quarta validação do Snake: `..nome` escapava do `.[!.]*`.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    com_resto(&bancada);
    let alvo = bancada.base.join("de-fora/alvo");
    escrever(&alvo, "de fora\n", false);
    std::fs::create_dir_all(bancada.repo.join("entrega")).expect("entrega/");
    std::os::unix::fs::symlink(
        &alvo,
        bancada.repo.join("entrega/..SEELE_1.2.3_aarch64.dmg"),
    )
    .expect("o link");
    let saida = bancada.rodar(
        &["1.2.3", "--sem-bateria", "--pular", "macos"],
        &[("SEELE_MAC_ASSINATURA", "")],
    );
    assert_ne!(
        saida.estado, 0,
        "o link de dois pontos passou:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("..SEELE_1.2.3_aarch64.dmg")
            && saida.texto.contains("(link simbólico)"),
        "{}",
        saida.texto
    );
    if let Err(efeito) = nenhum_efeito(&bancada, &saida) {
        panic!("{efeito}\n{}\n{}", saida.texto, saida.diario);
    }
}

// =========================================================================
// A chave do atualizador e o destino do Docker, antes de qualquer efeito.
// =========================================================================

#[test]
fn a_chave_privada_tem_de_provar_que_e_o_par_da_publica_antes_da_rede() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    for (variavel, valor, recusa) in [
        ("FALSO_ASSINATURA_PROVA", "nao", "não assinou"),
        (
            "FALSO_ASSINATURA_PROVA",
            "sem-sig",
            "sem deixar o .sig da prova",
        ),
        (
            "FALSO_MINISIGN_PROVA",
            "recusa",
            "NÃO é o par da pública dos clientes",
        ),
    ] {
        com_resto(&bancada);
        let saida = bancada.rodar(&["1.2.3", "--sem-bateria"], &[(variavel, valor)]);
        assert_ne!(
            saida.estado, 0,
            "{variavel}={valor}: a chave passou sem provar o par:\n{}",
            saida.texto
        );
        assert!(
            saida.texto.contains(recusa),
            "{variavel}={valor}:\n{}",
            saida.texto
        );
        if let Err(efeito) = nenhum_efeito(&bancada, &saida) {
            panic!(
                "{variavel}={valor}: {efeito}\n{}\n{}",
                saida.texto, saida.diario
            );
        }
    }
    // O controle, numa bancada nova (o diário acumula): a prova roda, com a
    // pública dos clientes, e passa.
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(&["1.2.3", "--conferir"], &[]);
    assert_eq!(saida.estado, 0, "{}", saida.texto);
    assert!(
        saida.diario.contains("tauri signer sign") && saida.diario.contains("minisign -V"),
        "a prova do par não rodou:\n{}",
        saida.diario
    );
    assert!(
        saida.texto.contains("confere com a pública dos clientes"),
        "{}",
        saida.texto
    );
}

#[test]
fn sem_assinatura_a_chave_do_ambiente_nao_assina_nada() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(
        &["1.2.3", "--sem-bateria", "--sem-assinatura"],
        &[("TAURI_SIGNING_PRIVATE_KEY_PASSWORD", "uma-senha-de-mentira")],
    );
    assert_eq!(saida.estado, 0, "{}", saida.texto);
    assert!(
        saida.texto.contains("--sem-assinatura a tirou dele"),
        "o aviso tem de dizer que a chave saiu do ambiente:\n{}",
        saida.texto
    );
    assert!(
        !saida.diario.contains("tauri signer sign") && !saida.diario.contains("minisign"),
        "--sem-assinatura usou a chave:\n{}",
        saida.diario
    );
    assert!(
        !bancada
            .repo
            .join("entrega/SEELE_1.2.3_x64-instalador.exe.sig")
            .exists(),
        "o instalador do Windows saiu assinado sob --sem-assinatura"
    );
}

#[test]
fn a_chave_nao_vai_a_um_docker_de_outra_maquina() {
    // Um destino herdado de outra máquina e a chave no ambiente: o
    // publicar.sh para antes de qualquer efeito.
    for (variavel, valor) in [
        ("DOCKER_HOST", "tcp://192.0.2.10:2376"),
        ("DOCKER_HOST", "ssh://empacotador@192.0.2.10"),
        ("FALSO_DOCKER_CONTEXTO", "ssh://empacotador@192.0.2.10"),
        ("FALSO_DOCKER_CONTEXTO", "tcp://127.0.0.1:2375"),
        ("FALSO_DOCKER_CONTEXTO", "falha"),
    ] {
        let Some(bancada) = Bancada::nova() else {
            return;
        };
        com_resto(&bancada);
        let saida = bancada.rodar(
            &["1.2.3", "--sem-bateria"],
            &[
                (variavel, valor),
                ("TAURI_SIGNING_PRIVATE_KEY_PASSWORD", "uma-senha-de-mentira"),
            ],
        );
        assert_ne!(
            saida.estado, 0,
            "{variavel}={valor}: a chave seguiu para outro Docker:\n{}",
            saida.texto
        );
        assert!(
            saida
                .texto
                .contains("o Docker deste ambiente não é desta máquina"),
            "{variavel}={valor}: a recusa tem de dizer o destino:\n{}",
            saida.texto
        );
        if let Err(efeito) = nenhum_efeito(&bancada, &saida) {
            panic!(
                "{variavel}={valor}: {efeito}\n{}\n{}",
                saida.texto, saida.diario
            );
        }
    }
    // Os controles: um socket local passa; sem o Linux, ou sem a chave
    // (--sem-assinatura), nenhum segredo vai, e nada é exigido.
    for (argumentos, ambiente) in [
        (
            &["1.2.3", "--conferir"][..],
            &[("DOCKER_HOST", "unix:///var/run/docker.sock")][..],
        ),
        (
            &["1.2.3", "--conferir", "--pular", "linux"][..],
            &[("DOCKER_HOST", "tcp://192.0.2.10:2376")][..],
        ),
        (
            &["1.2.3", "--conferir", "--sem-assinatura"][..],
            &[("DOCKER_HOST", "tcp://192.0.2.10:2376")][..],
        ),
    ] {
        let Some(bancada) = Bancada::nova() else {
            return;
        };
        let saida = bancada.rodar(argumentos, ambiente);
        assert_eq!(
            saida.estado, 0,
            "{argumentos:?} {ambiente:?}:\n{}",
            saida.texto
        );
    }
}

/// O `linux.sh` de verdade, com um `docker` de mentira que anota os
/// argumentos e se a chave chegou ao ambiente dele.
fn rodar_linux_sh(ambiente: &[(&str, &str)]) -> Option<(i32, String, String)> {
    if falta_ao_banco().is_some() {
        return None;
    }
    let base = std::env::temp_dir().join(format!(
        "seele-linux-sh-{}-{}",
        std::process::id(),
        CONTADOR.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&base);
    for nome in ["linux.sh", "docker-local.sh"] {
        let corpo = std::fs::read_to_string(publicar().with_file_name(nome)).expect("legível");
        escrever(
            &base.join("repo/empacotar").join(nome),
            &corpo,
            nome == "linux.sh",
        );
    }
    let diario = base.join("diario.txt");
    escrever(
        &base.join("ferramentas/docker"),
        r#"#!/bin/sh
if [ "$1 $2" = "context inspect" ]; then
    printf '%s\n' "${FALSO_DOCKER_CONTEXTO:-unix:///var/run/docker.sock}"
    exit 0
fi
cat > /dev/null
printf 'docker %s\n' "$*" >> "$DIARIO"
[ -z "${TAURI_SIGNING_PRIVATE_KEY:-}" ] || printf 'o docker tem a chave no ambiente\n' >> "$DIARIO"
[ -z "${TAURI_SIGNING_PRIVATE_KEY_PASSWORD:-}" ] || printf 'o docker tem a senha no ambiente\n' >> "$DIARIO"
exit 0
"#,
        true,
    );
    let mut comando = Command::new(interpretador());
    comando
        .arg(base.join("repo/empacotar/linux.sh"))
        .arg("1.2.3")
        .env(
            "PATH",
            format!(
                "{}:{}",
                base.join("ferramentas").display(),
                std::env::var("PATH").unwrap_or_default()
            ),
        )
        .env("DIARIO", &diario)
        .env_remove("DOCKER_HOST")
        .env_remove("DOCKER_CONTEXT")
        .env_remove("TAURI_SIGNING_PRIVATE_KEY")
        .env_remove("TAURI_SIGNING_PRIVATE_KEY_PASSWORD");
    for (chave, valor) in ambiente {
        comando.env(chave, valor);
    }
    let saida = comando.output().expect("o linux.sh tem de rodar");
    let resultado = (
        saida.status.code().unwrap_or(-1),
        format!(
            "{}{}",
            String::from_utf8_lossy(&saida.stdout),
            String::from_utf8_lossy(&saida.stderr)
        ),
        std::fs::read_to_string(&diario).unwrap_or_default(),
    );
    let _ = std::fs::remove_dir_all(&base);
    Some(resultado)
}

#[test]
fn o_linux_sh_nao_entrega_a_chave_a_um_docker_de_outra_maquina_nem_a_poe_no_argv() {
    let chave = "SENTINELA-DA-CHAVE";
    let senha = "SENTINELA-DA-SENHA";
    for (variavel, valor) in [
        ("DOCKER_HOST", "tcp://192.0.2.10:2376"),
        ("FALSO_DOCKER_CONTEXTO", "ssh://empacotador@192.0.2.10"),
    ] {
        let Some((estado, texto, diario)) = rodar_linux_sh(&[
            (variavel, valor),
            ("TAURI_SIGNING_PRIVATE_KEY", chave),
            ("TAURI_SIGNING_PRIVATE_KEY_PASSWORD", senha),
        ]) else {
            return;
        };
        assert_ne!(estado, 0, "{variavel}={valor}: o linux.sh seguiu:\n{texto}");
        assert!(texto.contains("não é desta máquina"), "{texto}");
        assert!(
            !diario.contains("docker run"),
            "{variavel}={valor}: o contêiner foi criado:\n{diario}"
        );
    }
    // Local: o contêiner nasce, a chave e a senha chegam pelo ambiente do
    // docker, e nenhuma das duas aparece nos argumentos.
    let Some((estado, texto, diario)) = rodar_linux_sh(&[
        ("TAURI_SIGNING_PRIVATE_KEY", chave),
        ("TAURI_SIGNING_PRIVATE_KEY_PASSWORD", senha),
    ]) else {
        return;
    };
    assert_eq!(estado, 0, "{texto}");
    assert!(diario.contains("docker run"), "{diario}");
    assert!(
        !diario.contains(chave) && !diario.contains(senha),
        "o segredo foi na linha de comando do docker:\n{diario}"
    );
    assert!(
        diario.contains("-e TAURI_SIGNING_PRIVATE_KEY ")
            && diario.contains("o docker tem a chave no ambiente")
            && diario.contains("o docker tem a senha no ambiente"),
        "a chave e a senha têm de ir pelo nome, do ambiente:\n{diario}"
    );
    // Sem segredo nenhum, o destino fica com quem o escolheu.
    let Some((estado, texto, diario)) = rodar_linux_sh(&[("DOCKER_HOST", "tcp://192.0.2.10:2376")])
    else {
        return;
    };
    assert_eq!(estado, 0, "{texto}");
    assert!(
        diario.contains("docker run") && !diario.contains("tem a chave"),
        "{diario}"
    );
}

// =========================================================================
// Todo .sig do que sobe confere com a pública dos clientes.
// =========================================================================

#[test]
fn o_sig_velho_do_windows_e_refeito_e_nao_reaproveitado() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    // O `.sig` de uma rodada anterior, ao lado de um instalador que esta
    // rodada refaz: antes, ele era aceito sem conferência.
    escrever(
        &bancada
            .repo
            .join("entrega/SEELE_1.2.3_x64-instalador.exe.sig"),
        "assinatura de outra rodada\n",
        false,
    );
    let saida = bancada.rodar(&["1.2.3", "--sem-bateria"], &[]);
    assert_eq!(saida.estado, 0, "{}", saida.texto);
    assert!(
        saida
            .diario
            .lines()
            .any(|l| l.contains("tauri signer sign")
                && l.ends_with("SEELE_1.2.3_x64-instalador.exe")),
        "o instalador não foi assinado de novo:\n{}",
        saida.diario
    );
    let sig = std::fs::read_to_string(
        bancada
            .repo
            .join("entrega/SEELE_1.2.3_x64-instalador.exe.sig"),
    )
    .expect("o .sig novo");
    assert!(!sig.contains("outra rodada"), "o .sig velho ficou: {sig}");
    assert!(
        saida.texto.contains("todos os .sig do que sobe conferem"),
        "{}",
        saida.texto
    );
}

#[test]
fn um_sig_que_nao_confere_nao_vai_ao_latest_json() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    // O `.sig` do `.deb` de outra chave (o dublê do minisign recusa todo
    // `.sig` de pacote; a prova do par, no começo, passa).
    let saida = bancada.rodar(
        &["1.2.3", "--sem-bateria"],
        &[
            ("FALSO_LINUX_ARQUIVOS", "seele_%s_amd64.deb.sig"),
            ("FALSO_MINISIGN", "recusa"),
        ],
    );
    assert_ne!(
        saida.estado, 0,
        "um .sig que não confere subiu:\n{}",
        saida.texto
    );
    assert!(
        saida
            .texto
            .contains("não confere com a chave pública dos clientes"),
        "{}",
        saida.texto
    );
    assert!(
        !saida.diario.contains("manifesto "),
        "o manifesto rodou antes da recusa:\n{}",
        saida.diario
    );
    assert!(saida.corpos.is_empty(), "foi ao GitHub:\n{}", saida.corpos);
}

#[test]
fn sem_assinatura_nenhum_sig_sobe() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(
        &["1.2.3", "--sem-bateria", "--sem-assinatura"],
        &[("FALSO_LINUX_ARQUIVOS", "seele_%s_amd64.deb.sig")],
    );
    assert_ne!(
        saida.estado, 0,
        "um .sig subiu sob --sem-assinatura:\n{}",
        saida.texto
    );
    assert!(
        saida
            .texto
            .contains("--sem-assinatura, e entrega/ tem .sig"),
        "{}",
        saida.texto
    );
    assert!(saida.corpos.is_empty(), "foi ao GitHub:\n{}", saida.corpos);
}

// =========================================================================
// O `.apk` do Android: só o de produção sobe, e fora do latest.json.
// =========================================================================

const APK_DE_PRODUCAO: &str = "entrega/SEELE_1.2.3_arm64.apk";
const CERTIFICADO_DO_APK: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

#[test]
fn o_apk_de_producao_sobe_no_sha256sums_e_no_corpo_e_fica_fora_do_latest_json() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    escrever(
        &bancada.repo.join(APK_DE_PRODUCAO),
        "apk de mentira\n",
        false,
    );
    let saida = bancada.rodar(&["1.2.3", "--sem-bateria"], &[]);
    assert_eq!(saida.estado, 0, "{}", saida.texto);
    assert!(
        subiu(&saida, "SEELE_1.2.3_arm64.apk"),
        "o .apk não subiu:\n{}",
        saida.diario
    );
    // Conferido no começo, antes do corpo e na cópia aprovada.
    assert!(
        saida
            .diario
            .lines()
            .filter(|l| l.starts_with("apksigner verify --print-certs"))
            .count()
            >= 3,
        "o .apk não foi conferido nas três vezes:\n{}",
        saida.diario
    );
    let casa = recebidos(&bancada, "DATA-AND-DEV/SEELE-RELEASES");
    let somas =
        String::from_utf8_lossy(casa.get("SHA256SUMS").expect("o SHA256SUMS subiu")).into_owned();
    assert!(
        somas.contains(&format!(
            "{}  SEELE_1.2.3_arm64.apk",
            sha256(b"apk de mentira\n")
        )),
        "o .apk não está no SHA256SUMS com a soma dele:\n{somas}"
    );
    if let Some(latest) = casa.get("latest.json") {
        assert!(
            !String::from_utf8_lossy(latest).contains(".apk"),
            "o .apk foi ao latest.json"
        );
    }
    assert!(
        saida.corpos.contains("## Android")
            && saida.corpos.contains("SEELE_1.2.3_arm64.apk")
            && saida.corpos.contains(CERTIFICADO_DO_APK),
        "o corpo do release não fala do Android com o certificado:\n{}",
        saida.corpos
    );
}

#[test]
fn sem_apk_nada_do_android_e_exigido_nem_dito() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    let saida = bancada.rodar(&["1.2.3", "--sem-bateria"], &[]);
    assert_eq!(saida.estado, 0, "{}", saida.texto);
    assert!(!saida.diario.contains("apksigner"), "{}", saida.diario);
    assert!(!saida.corpos.contains("## Android"), "{}", saida.corpos);
}

#[test]
fn o_apk_assinado_pela_chave_de_teste_e_recusado_antes_de_qualquer_efeito() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    for dn in [
        "CN=SEELE teste, O=DataDev, C=BR",
        "C=US, O=Android, CN=Android Debug",
    ] {
        com_resto(&bancada);
        escrever(
            &bancada.repo.join(APK_DE_PRODUCAO),
            "apk de mentira\n",
            false,
        );
        let saida = bancada.rodar(&["1.2.3", "--sem-bateria"], &[("FALSO_APK_DN", dn)]);
        assert_ne!(
            saida.estado, 0,
            "{dn}: o .apk de teste passou:\n{}",
            saida.texto
        );
        assert!(
            saida.texto.contains("chave de TESTE ou de depuração"),
            "{dn}: a recusa tem de dizer a chave:\n{}",
            saida.texto
        );
        if let Err(efeito) = nenhum_efeito(&bancada, &saida) {
            panic!("{dn}: {efeito}\n{}\n{}", saida.texto, saida.diario);
        }
    }
}

#[test]
fn o_apk_de_outra_chave_outro_pacote_ou_outra_versao_e_recusado_antes_de_qualquer_efeito() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    for (variavel, valor, recusa) in [
        (
            "FALSO_APKSIGNER",
            "falha",
            "o apksigner não aceitou a assinatura",
        ),
        ("FALSO_APK_SIGNATARIOS", "2", "tem 2 signatários"),
        (
            "FALSO_APK_DN",
            "CN=Outra Pessoa, O=Outra, C=BR",
            "e a chave definitiva é",
        ),
        (
            "SEELE_ANDROID_CERTIFICADO_SHA256",
            "ff:ee",
            "não é o fixado em SEELE_ANDROID_CERTIFICADO_SHA256",
        ),
        (
            "FALSO_APK_PACOTE",
            "tech.datadev.outro",
            "não é o SEELE 1.2.3 para Android",
        ),
        (
            "FALSO_APK_VERSAO",
            "1.2.2",
            "não é o SEELE 1.2.3 para Android",
        ),
        (
            "FALSO_APK_CODIGO",
            "1002002",
            "não é o SEELE 1.2.3 para Android",
        ),
    ] {
        com_resto(&bancada);
        escrever(
            &bancada.repo.join(APK_DE_PRODUCAO),
            "apk de mentira\n",
            false,
        );
        let saida = bancada.rodar(&["1.2.3", "--sem-bateria"], &[(variavel, valor)]);
        assert_ne!(
            saida.estado, 0,
            "{variavel}={valor}: o .apk passou:\n{}",
            saida.texto
        );
        assert!(
            saida.texto.contains(recusa),
            "{variavel}={valor}:\n{}",
            saida.texto
        );
        if let Err(efeito) = nenhum_efeito(&bancada, &saida) {
            panic!(
                "{variavel}={valor}: {efeito}\n{}\n{}",
                saida.texto, saida.diario
            );
        }
    }
    // O controle: o certificado fixado igual ao do `.apk` passa (outra
    // bancada, sem o resto de outra versão).
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    escrever(
        &bancada.repo.join(APK_DE_PRODUCAO),
        "apk de mentira\n",
        false,
    );
    let saida = bancada.rodar(
        &["1.2.3", "--conferir"],
        &[(
            "SEELE_ANDROID_CERTIFICADO_SHA256",
            &CERTIFICADO_DO_APK.to_uppercase(),
        )],
    );
    assert_eq!(saida.estado, 0, "{}", saida.texto);
}

#[test]
fn um_apk_com_outro_nome_para_antes_de_tudo() {
    let Some(bancada) = Bancada::nova() else {
        return;
    };
    com_resto(&bancada);
    escrever(
        &bancada.repo.join("entrega/SEELE_1.2.3_arm64-v8a_teste.apk"),
        "apk de mentira\n",
        false,
    );
    let saida = bancada.rodar(&["1.2.3", "--sem-bateria"], &[]);
    assert_ne!(
        saida.estado, 0,
        "um .apk de nome desconhecido passou:\n{}",
        saida.texto
    );
    assert!(
        saida.texto.contains("SEELE_1.2.3_arm64-v8a_teste.apk"),
        "{}",
        saida.texto
    );
    if let Err(efeito) = nenhum_efeito(&bancada, &saida) {
        panic!("{efeito}\n{}\n{}", saida.texto, saida.diario);
    }
}
