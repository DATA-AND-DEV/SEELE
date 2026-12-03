//! A regra do aviso de qualidade: os limiares contra séries de sinal medidas,
//! a histerese, e de que lado a frase diz que está o problema em cada
//! topologia.

use std::time::{Duration, Instant};

use super::*;

/// A faixa como o retrato a decide (`SignalBand::of`, em `seele_proto`).
fn faixa(sinal: u8) -> SignalBand {
    match sinal {
        85.. => SignalBand::Nominal,
        60.. => SignalBand::Degraded,
        _ => SignalBand::Critical,
    }
}

fn pessoa(id: u64, sinal: u8, eu: bool) -> Person {
    Person {
        id,
        nickname: format!("p{id}"),
        speaking: false,
        muted: false,
        total_isolation: false,
        signal: sinal,
        sync_band: faixa(sinal),
        is_self: eu,
        pela_ponte: None,
    }
}

/// Passa uma série de sinal, um valor por segundo, com o outro lado parado
/// em 100, e devolve em quais segundos a pessoa ficou instável.
fn acesos(serie: &[u8]) -> Vec<bool> {
    let t0 = Instant::now();
    let mut vigia = VigiaDaQualidade::novo();
    serie
        .iter()
        .enumerate()
        .map(|(segundo, &sinal)| {
            let agora = t0 + Duration::from_secs(segundo as u64);
            let sala = vigia
                .observar(
                    agora,
                    Anfitriao::Ninguem,
                    &[pessoa(1, 100, true), pessoa(2, sinal, false)],
                )
                .unwrap();
            sala.pessoas[1].instavel
        })
        .collect()
}

// Séries de sinal medidas em 01/12: um trace da grade de
// `docs/medidas/2026-12-01-voz-sob-wifi.md` (transporte B, semente 1, fase de
// relógio 7,5 ms) reproduzido no `JitterBuffer` real, com a perda e o jitter
// que a `JanelaDeRecepcao` real relataria e o `Signal` real do servidor, um
// valor por segundo, depois dos seis primeiros (a janela ainda enchendo).

const LIMPO: [u8; 53] = [100; 53];

const WIFI1: [u8; 53] = [
    97, 98, 97, 97, 97, 97, 97, 94, 92, 91, 89, 88, 90, 91, 92, 92, 91, 90, 88, 85, 83, 82, 81, 80,
    82, 82, 81, 81, 81, 81, 80, 79, 78, 78, 78, 78, 80, 82, 83, 84, 85, 86, 87, 89, 89, 90, 89, 89,
    88, 88, 88, 90, 91,
];

const WIFI3: [u8; 53] = [
    83, 81, 79, 77, 75, 74, 73, 73, 73, 74, 76, 78, 79, 80, 80, 80, 80, 81, 80, 79, 78, 77, 76, 76,
    75, 74, 73, 73, 73, 75, 78, 79, 83, 84, 84, 84, 83, 83, 83, 83, 84, 85, 86, 88, 90, 89, 88, 87,
    86, 86, 86, 86, 84,
];

/// O mesmo trace do wifi3, com o FEC in-band modelado (o LBRR do pacote
/// seguinte recupera o último quadro de uma rajada).
const WIFI3_COM_FEC: [u8; 53] = [
    84, 83, 82, 80, 78, 78, 78, 78, 78, 79, 81, 83, 84, 85, 85, 85, 85, 85, 84, 83, 82, 80, 79, 79,
    78, 77, 77, 77, 77, 79, 81, 82, 85, 86, 87, 88, 87, 88, 88, 89, 89, 91, 92, 93, 94, 92, 91, 90,
    89, 89, 90, 90, 88,
];

#[test]
fn a_lan_limpa_nunca_acende() {
    assert!(acesos(&LIMPO).iter().all(|aceso| !aceso));
}

#[test]
fn o_wifi3_acende_e_apaga_quando_melhora() {
    let wifi3 = acesos(&WIFI3);
    let primeiro = wifi3.iter().position(|aceso| *aceso);
    // Abaixo de 80 a partir do segundo 2: acende no 5, três segundos depois.
    assert_eq!(primeiro, Some(5), "{wifi3:?}");
    // Entre 80 e 84 não apaga (o segundo 13 ao 18 da série).
    assert!(wifi3[5..32].iter().all(|aceso| *aceso), "{wifi3:?}");
    // 85 ou mais do segundo 41 em diante: apaga dez segundos depois.
    assert!(wifi3[41..51].iter().all(|aceso| *aceso), "{wifi3:?}");
    assert!(!wifi3[51], "{wifi3:?}");
}

#[test]
fn o_wifi3_com_fec_ainda_acende() {
    // O FEC tira uma parte da perda, mas a rede continua ruim: a frase
    // continua aparecendo nos piores trechos.
    assert!(acesos(&WIFI3_COM_FEC).iter().any(|aceso| *aceso));
}

#[test]
fn o_wifi1_so_acende_no_pior_trecho() {
    let wifi1 = acesos(&WIFI1);
    let quantos = wifi1.iter().filter(|aceso| **aceso).count();
    assert!(quantos > 0 && quantos < wifi1.len() / 2, "{wifi1:?}");
}

#[test]
fn a_ida_e_volta_longa_sem_perda_nao_acende() {
    // 200 ms de ida e volta, sem perda nem jitter, dão sinal 82.
    assert!(acesos(&[82; 120]).iter().all(|aceso| !aceso));
}

#[test]
fn uma_queda_curta_nao_acende() {
    let mut serie = vec![100; 10];
    serie.extend([70, 70]);
    serie.extend([100; 10]);
    assert!(acesos(&serie).iter().all(|aceso| !aceso));
}

#[test]
fn uma_melhora_curta_nao_apaga() {
    // Acende, melhora por nove segundos, volta a cair: não pisca.
    let mut serie = vec![70; 5];
    serie.extend([90; 9]);
    serie.extend([70; 5]);
    let acesos = acesos(&serie);
    assert!(acesos[3..].iter().all(|aceso| *aceso), "{acesos:?}");
}

#[test]
fn o_compasso_dos_retratos_nao_muda_a_espera() {
    // Dez retratos por segundo, em vez de um: acende no mesmo instante.
    let t0 = Instant::now();
    let mut vigia = VigiaDaQualidade::novo();
    let mut acendeu = None;
    for decimo in 0..60u64 {
        let agora = t0 + Duration::from_millis(decimo * 100);
        let sala = vigia
            .observar(
                agora,
                Anfitriao::Ninguem,
                &[pessoa(1, 100, true), pessoa(2, 70, false)],
            )
            .unwrap();
        if sala.pessoas[1].instavel && acendeu.is_none() {
            acendeu = Some(decimo);
        }
    }
    assert_eq!(acendeu, Some(30));
}

/// Leva as pessoas com sinal abaixo de 80 a instáveis (doze segundos de
/// sinal parado) e devolve o aviso.
fn aviso_com(anfitriao: Anfitriao, pessoas: &[Person]) -> Option<Aviso> {
    let t0 = Instant::now();
    let mut vigia = VigiaDaQualidade::novo();
    let mut sala = None;
    for segundo in 0..12 {
        sala = vigia.observar(t0 + Duration::from_secs(segundo), anfitriao, pessoas);
    }
    sala.and_then(|sala| sala.aviso)
}

const fn lado(lado: Lado) -> Option<Aviso> {
    Some(Aviso { lado, pessoa: None })
}

const fn de(id: u64) -> Option<Aviso> {
    Some(Aviso {
        lado: Lado::DeAlguem,
        pessoa: Some(id),
    })
}

#[test]
fn num_servidor_de_fora_cada_um_e_do_proprio_lado() {
    use Anfitriao::Ninguem;
    let (bom, ruim) = (95, 70);
    assert_eq!(
        aviso_com(Ninguem, &[pessoa(1, bom, true), pessoa(2, bom, false)]),
        None
    );
    assert_eq!(
        aviso_com(Ninguem, &[pessoa(1, ruim, true), pessoa(2, bom, false)]),
        lado(Lado::Meu)
    );
    assert_eq!(
        aviso_com(Ninguem, &[pessoa(1, bom, true), pessoa(2, ruim, false)]),
        de(2)
    );
    // Todos ao mesmo tempo: a rede do servidor, ou azar. Não culpa ninguém.
    assert_eq!(
        aviso_com(Ninguem, &[pessoa(1, ruim, true), pessoa(2, ruim, false)]),
        lado(Lado::DaLigacao)
    );
    assert_eq!(
        aviso_com(
            Ninguem,
            &[
                pessoa(1, bom, true),
                pessoa(2, ruim, false),
                pessoa(3, ruim, false)
            ]
        ),
        lado(Lado::DeAlgumas)
    );
    // Eu e mais alguém, com um terceiro bem: o meu lado vem primeiro.
    assert_eq!(
        aviso_com(
            Ninguem,
            &[
                pessoa(1, ruim, true),
                pessoa(2, ruim, false),
                pessoa(3, bom, false)
            ]
        ),
        lado(Lado::Meu)
    );
}

#[test]
fn quem_hospeda_a_dois_nao_culpa_ninguem() {
    // Eu hospedo (loopback, sinal 100); o caminho único até o convidado está
    // ruim. Pode ser o meu Wi-Fi ou o dele.
    assert_eq!(
        aviso_com(Anfitriao::Eu, &[pessoa(1, 100, true), pessoa(2, 70, false)]),
        lado(Lado::DaLigacao)
    );
    assert_eq!(
        aviso_com(Anfitriao::Eu, &[pessoa(1, 100, true), pessoa(2, 95, false)]),
        None
    );
}

#[test]
fn quem_hospeda_com_varios_convidados_separa_os_lados() {
    use Anfitriao::Eu;
    // Todos os caminhos que passam por mim estão ruins: a minha internet.
    assert_eq!(
        aviso_com(
            Eu,
            &[
                pessoa(1, 100, true),
                pessoa(2, 70, false),
                pessoa(3, 72, false)
            ]
        ),
        lado(Lado::Meu)
    );
    // Só um: a dele.
    assert_eq!(
        aviso_com(
            Eu,
            &[
                pessoa(1, 100, true),
                pessoa(2, 70, false),
                pessoa(3, 95, false)
            ]
        ),
        de(2)
    );
    // O meu sinal de loopback não entra, nem quando parece ruim.
    assert_eq!(
        aviso_com(
            Eu,
            &[
                pessoa(1, 70, true),
                pessoa(2, 95, false),
                pessoa(3, 95, false)
            ]
        ),
        None
    );
}

#[test]
fn o_convidado_da_ligacao_pessoal_a_dois_nao_culpa_ninguem() {
    // Disquei o código: quem hospeda é o outro, por loopback, sempre em ~100.
    // O meu sinal ruim é o do caminho único entre nós dois.
    assert_eq!(
        aviso_com(
            Anfitriao::Outro,
            &[pessoa(1, 70, true), pessoa(2, 100, false)]
        ),
        lado(Lado::DaLigacao)
    );
}

#[test]
fn o_convidado_com_mais_gente_so_culpa_com_comparacao() {
    use Anfitriao::Outro;
    // Eu ruim, e um outro convidado bem além de quem hospeda: o meu lado.
    assert_eq!(
        aviso_com(
            Outro,
            &[
                pessoa(1, 70, true),
                pessoa(2, 100, false),
                pessoa(3, 95, false)
            ]
        ),
        lado(Lado::Meu)
    );
    // Eu bem e outro ruim: o caminho até quem hospeda está bom, é o dele.
    assert_eq!(
        aviso_com(
            Outro,
            &[
                pessoa(1, 95, true),
                pessoa(2, 100, false),
                pessoa(3, 70, false)
            ]
        ),
        de(3)
    );
    // Todos menos um ruins: provavelmente quem hospeda, mas não sei quem é.
    assert_eq!(
        aviso_com(
            Outro,
            &[
                pessoa(1, 70, true),
                pessoa(2, 100, false),
                pessoa(3, 70, false)
            ]
        ),
        lado(Lado::DaLigacao)
    );
}

#[test]
fn as_barras_de_quem_hospeda_sao_as_do_melhor_caminho() {
    let t0 = Instant::now();
    let mut vigia = VigiaDaQualidade::novo();
    let sala = vigia
        .observar(
            t0,
            Anfitriao::Eu,
            &[pessoa(1, 100, true), pessoa(2, 70, false)],
        )
        .unwrap();
    assert_eq!(
        sala.pessoas[0].faixa,
        SignalBand::Degraded,
        "o loopback não é a ligação"
    );
    assert_eq!(sala.pessoas[1].faixa, SignalBand::Degraded);

    let sala = vigia
        .observar(
            t0,
            Anfitriao::Eu,
            &[
                pessoa(1, 100, true),
                pessoa(2, 70, false),
                pessoa(3, 90, false),
            ],
        )
        .unwrap();
    assert_eq!(sala.pessoas[0].faixa, SignalBand::Nominal);
}

#[test]
fn as_barras_de_quem_hospeda_a_ligacao_sao_as_minhas() {
    let sala = VigiaDaQualidade::novo()
        .observar(
            Instant::now(),
            Anfitriao::Outro,
            &[pessoa(1, 50, true), pessoa(2, 100, false)],
        )
        .unwrap();
    assert_eq!(sala.pessoas[0].faixa, SignalBand::Critical);
    assert_eq!(sala.pessoas[1].faixa, SignalBand::Critical);
}

#[test]
fn sozinho_nao_ha_aviso_e_quem_sai_e_esquecido() {
    let t0 = Instant::now();
    let mut vigia = VigiaDaQualidade::novo();
    assert_eq!(
        vigia.observar(t0, Anfitriao::Ninguem, &[pessoa(1, 50, true)]),
        None
    );
    for segundo in 0..5 {
        vigia.observar(
            t0 + Duration::from_secs(segundo),
            Anfitriao::Ninguem,
            &[pessoa(1, 100, true), pessoa(2, 50, false)],
        );
    }
    // A pessoa 2 sai e volta com sinal bom: começa estável, sem herdar nada.
    vigia.observar(
        t0 + Duration::from_secs(5),
        Anfitriao::Ninguem,
        &[pessoa(1, 100, true)],
    );
    let sala = vigia
        .observar(
            t0 + Duration::from_secs(6),
            Anfitriao::Ninguem,
            &[pessoa(1, 100, true), pessoa(2, 100, false)],
        )
        .unwrap();
    assert!(!sala.pessoas[1].instavel);
    assert_eq!(sala.aviso, None);
}

#[test]
fn quem_hospeda_sai_do_alvo_discado() {
    use std::net::SocketAddr;
    let endereco = |texto: &str| Some(texto.parse::<SocketAddr>().unwrap());
    let anfitriao = QualidadeDaConexao::anfitriao_do_alvo;
    // O código de alguém: a sala pessoal dele, com ele dentro.
    assert_eq!(anfitriao(true, None), Anfitriao::Outro);
    // A própria sala pessoal e o servidor do HOSPEDAR entram por loopback.
    assert_eq!(anfitriao(false, endereco("127.0.0.1:8383")), Anfitriao::Eu);
    assert_eq!(anfitriao(false, endereco("[::1]:8385")), Anfitriao::Eu);
    // Um endereço de fora, e o código de um servidor (sem endereço).
    assert_eq!(
        anfitriao(false, endereco("203.0.113.7:8383")),
        Anfitriao::Ninguem
    );
    assert_eq!(anfitriao(false, None), Anfitriao::Ninguem);
}
