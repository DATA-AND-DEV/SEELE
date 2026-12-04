//! O repasse de ponta a ponta, com o cliente TURN de teste de `comum`.
//!
//! O que se prova aqui é o que o desenho chama de anti-objetivo: o repasse
//! nunca vira relay aberto. Só repassa entre o par da credencial, recusa
//! terceiro, credencial vencida e destino fora do par, respeita os tetos e não
//! devolve a quem não se provou mais bytes do que recebeu.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod comum;

use std::net::SocketAddr;
use std::thread::sleep;
use std::time::Duration;

use comum::*;
use seele_repasse::{Config, Repasse};

fn config() -> Config {
    Config::nova("127.0.0.1:0".parse().unwrap())
}

/// Um porto com o par (cliente, outro) e a credencial já emitida.
fn par_alocado(alca: &seele_repasse::Alca) -> (Cliente, std::net::UdpSocket, SocketAddr) {
    let a = soquete();
    let b = soquete();
    let cred = alca.emitir(
        [a.local_addr().unwrap(), b.local_addr().unwrap()],
        Duration::from_secs(60),
    );
    let mut cliente = Cliente::novo(a, alca.endereco(), &cred);
    let repassado = cliente.alocar().expect("alocação do par autorizado");
    (cliente, b, repassado)
}

#[test]
fn repassa_entre_o_par_autorizado_pelos_dois_caminhos() {
    let alca = Repasse::subir(config()).unwrap();
    let (mut a, b, repassado) = par_alocado(&alca);
    let b_end = b.local_addr().unwrap();
    assert_eq!(repassado.ip(), alca.endereco().ip());
    assert_ne!(repassado.port(), alca.endereco().port());

    // Send/Data indication.
    a.permitir(b_end).sucesso();
    a.enviar(b_end, b"ola, B");
    let (dados, de) = receber(&b, LONGO).expect("B recebe pelo repasse");
    assert_eq!(dados, b"ola, B");
    assert_eq!(de, repassado);

    b.send_to(b"oi, A", repassado).unwrap();
    assert_eq!(
        a.receber_dados(LONGO),
        Some(Recebido::Dados(b_end, b"oi, A".to_vec()))
    );

    // ChannelBind/ChannelData.
    a.ligar_canal(0x4001, b_end).sucesso();
    a.enviar_canal(0x4001, b"pelo canal");
    let (dados, de) = receber(&b, LONGO).unwrap();
    assert_eq!(dados, b"pelo canal");
    assert_eq!(de, repassado);
    b.send_to(b"volta pelo canal", repassado).unwrap();
    assert_eq!(
        a.receber_dados(LONGO),
        Some(Recebido::Canal(0x4001, b"volta pelo canal".to_vec()))
    );

    assert_eq!(alca.uso().alocacoes, 1);
    alca.encerrar();
}

#[test]
fn qualquer_lado_do_par_pode_alocar() {
    let alca = Repasse::subir(config()).unwrap();
    let a = soquete();
    let b = soquete();
    let a_end = a.local_addr().unwrap();
    let cred = alca.emitir([a_end, b.local_addr().unwrap()], Duration::from_secs(60));
    let mut cliente_b = Cliente::novo(b, alca.endereco(), &cred);
    let repassado = cliente_b.alocar().unwrap();
    cliente_b.permitir(a_end).sucesso();
    a.send_to(b"de A", repassado).unwrap();
    assert_eq!(
        cliente_b.receber_dados(LONGO),
        Some(Recebido::Dados(a_end, b"de A".to_vec()))
    );
}

#[test]
fn porta_zero_no_par_vale_qualquer_porta_daquele_ip() {
    // NAT simétrico: a porta com que o outro lado chega ao repasse não é a que
    // ele anunciou. Quem emite diz «qualquer porta» com zero.
    let alca = Repasse::subir(config()).unwrap();
    let a = soquete();
    let b = soquete();
    let b_end = b.local_addr().unwrap();
    let qualquer: SocketAddr = "127.0.0.1:0".parse().unwrap();
    let cred = alca.emitir([a.local_addr().unwrap(), qualquer], Duration::from_secs(60));
    let mut cliente = Cliente::novo(a, alca.endereco(), &cred);
    let repassado = cliente.alocar().unwrap();
    cliente.permitir(b_end).sucesso();
    b.send_to(b"de outra porta", repassado).unwrap();
    assert_eq!(
        cliente.receber_dados(LONGO),
        Some(Recebido::Dados(b_end, b"de outra porta".to_vec()))
    );
}

#[test]
fn recusa_terceiro_mesmo_com_a_credencial() {
    let alca = Repasse::subir(config()).unwrap();
    let a = soquete();
    let b = soquete();
    let cred = alca.emitir(
        [a.local_addr().unwrap(), b.local_addr().unwrap()],
        Duration::from_secs(60),
    );
    // C tem a credencial (vazou), mas não é nenhum dos dois endereços.
    let mut c = Cliente::novo(soquete(), alca.endereco(), &cred);
    assert!(c.alocar().unwrap_err().nada(), "terceiro não ouve nada");
    // Nem com o REALM e a NONCE que um dos dois recebeu.
    let mut cliente_a = Cliente::novo(a, alca.endereco(), &cred);
    let _ = cliente_a.alocar().unwrap();
    c.realm = cliente_a.realm.clone();
    c.nonce = cliente_a.nonce.clone();
    assert!(c.alocar().unwrap_err().nada());
    assert_eq!(alca.uso().alocacoes, 1);
}

#[test]
fn recusa_dados_de_terceiro_no_endereco_repassado() {
    let alca = Repasse::subir(config()).unwrap();
    let (mut a, b, repassado) = par_alocado(&alca);
    a.permitir(b.local_addr().unwrap()).sucesso();
    let c = soquete();
    c.send_to(b"intruso", repassado).unwrap();
    assert_eq!(a.receber_dados(CURTO), None);
}

#[test]
fn recusa_destino_fora_do_par() {
    let alca = Repasse::subir(config()).unwrap();
    let (mut a, _b, _repassado) = par_alocado(&alca);
    let c = soquete();
    let c_end = c.local_addr().unwrap();
    assert_eq!(a.permitir(c_end).erro(), Some(403));
    assert_eq!(a.ligar_canal(0x4002, c_end).erro(), Some(403));
    a.enviar(c_end, b"para fora");
    assert!(receber(&c, CURTO).is_none(), "nada sai para fora do par");
    a.enviar_canal(0x4002, b"canal que nao existe");
    assert!(receber(&c, CURTO).is_none());
}

#[test]
fn sem_permissao_nao_repassa_nem_para_o_par() {
    let alca = Repasse::subir(config()).unwrap();
    let (a, b, repassado) = par_alocado(&alca);
    a.enviar(b.local_addr().unwrap(), b"sem permissao");
    assert!(receber(&b, CURTO).is_none());
    b.send_to(b"sem permissao", repassado).unwrap();
    assert_eq!(a.receber_dados(CURTO), None);
}

#[test]
fn recusa_credencial_vencida() {
    let alca = Repasse::subir(config()).unwrap();
    let a = soquete();
    let b = soquete();
    let cred = alca.emitir(
        [a.local_addr().unwrap(), b.local_addr().unwrap()],
        Duration::from_millis(50),
    );
    sleep(Duration::from_millis(120));
    let mut cliente = Cliente::novo(a, alca.endereco(), &cred);
    assert!(cliente.alocar().is_err());
    assert_eq!(alca.uso().alocacoes, 0);
}

#[test]
fn recusa_senha_errada() {
    let alca = Repasse::subir(config()).unwrap();
    let a = soquete();
    let b = soquete();
    let (usuario, _) = alca.emitir(
        [a.local_addr().unwrap(), b.local_addr().unwrap()],
        Duration::from_secs(60),
    );
    let mut cliente = Cliente::novo(a, alca.endereco(), &(usuario, "chute".into()));
    assert_eq!(cliente.alocar().unwrap_err().erro(), Some(401));
    assert_eq!(alca.uso().alocacoes, 0);
}

#[test]
fn renovar_com_zero_desfaz_a_alocacao() {
    let alca = Repasse::subir(config()).unwrap();
    let (mut a, b, repassado) = par_alocado(&alca);
    a.permitir(b.local_addr().unwrap()).sucesso();
    let r = a.renovar(600).sucesso();
    assert!(r.attr(LIFETIME).is_some());
    a.renovar(0).sucesso();
    assert_eq!(alca.uso().alocacoes, 0);
    sleep(Duration::from_millis(250));
    b.send_to(b"tarde demais", repassado).unwrap();
    assert_eq!(a.receber_dados(CURTO), None);
}

#[test]
fn uma_alocacao_por_credencial() {
    let alca = Repasse::subir(config()).unwrap();
    let a = soquete();
    let b = soquete();
    let cred = alca.emitir(
        [a.local_addr().unwrap(), b.local_addr().unwrap()],
        Duration::from_secs(60),
    );
    let mut cliente_a = Cliente::novo(a, alca.endereco(), &cred);
    cliente_a.alocar().unwrap();
    let mut cliente_b = Cliente::novo(b, alca.endereco(), &cred);
    assert_eq!(cliente_b.alocar().unwrap_err().erro(), Some(486));
    assert_eq!(alca.uso().alocacoes, 1);
}

#[test]
fn respeita_o_teto_de_alocacoes_simultaneas() {
    let mut c = config();
    c.teto_alocacoes = 1;
    let alca = Repasse::subir(c).unwrap();
    let _primeira = par_alocado(&alca);
    let a = soquete();
    let b = soquete();
    let cred = alca.emitir(
        [a.local_addr().unwrap(), b.local_addr().unwrap()],
        Duration::from_secs(60),
    );
    let mut segundo = Cliente::novo(a, alca.endereco(), &cred);
    assert_eq!(segundo.alocar().unwrap_err().erro(), Some(508));
}

#[test]
fn respeita_o_teto_do_mes_e_conta_o_uso() {
    let mut c = config();
    // Cada pacote conta o que entra (204, com o cabeçalho do ChannelData) e o
    // que sai (200): o teto cabe exatamente cinco.
    c.usado_no_mes = 1_000;
    c.teto_mes = 1_000 + 5 * 404;
    let alca = Repasse::subir(c).unwrap();
    let (mut a, b, _repassado) = par_alocado(&alca);
    let b_end = b.local_addr().unwrap();
    a.ligar_canal(0x4000, b_end).sucesso();
    let carga = [7u8; 200];
    let mut chegaram = 0;
    for _ in 0..20 {
        a.enviar_canal(0x4000, &carga);
        if receber(&b, CURTO).is_some() {
            chegaram += 1;
        }
    }
    assert_eq!(chegaram, 5, "para no teto");
    let uso = alca.uso();
    assert_eq!(uso.usado_no_mes, 1_000 + 5 * 404);
    // No teto, nenhuma alocação nova.
    let x = soquete();
    let y = soquete();
    let cred = alca.emitir(
        [x.local_addr().unwrap(), y.local_addr().unwrap()],
        Duration::from_secs(60),
    );
    assert_eq!(
        Cliente::novo(x, alca.endereco(), &cred)
            .alocar()
            .unwrap_err()
            .erro(),
        Some(508)
    );
    let fim = alca.encerrar();
    assert_eq!(
        fim.usado_no_mes, uso.usado_no_mes,
        "quem embute persiste isto"
    );
}

#[test]
fn respeita_o_teto_por_conta_sem_tocar_nas_outras() {
    const ANA: [u8; 32] = [1; 32];
    const BETO: [u8; 32] = [2; 32];
    let mut c = config();
    c.teto_por_conta = Some(1_000 + 5 * 404);
    c.usado_por_conta.insert(ANA, 1_000);
    let alca = Repasse::subir(c).unwrap();
    let alocado = |conta: [u8; 32]| {
        let a = soquete();
        let b = soquete();
        let cred = alca.emitir_para_conta(
            [a.local_addr().unwrap(), b.local_addr().unwrap()],
            Duration::from_secs(60),
            conta,
        );
        let mut cliente = Cliente::novo(a, alca.endereco(), &cred);
        cliente.alocar().expect("alocação do par autorizado");
        let b_end = b.local_addr().unwrap();
        cliente.ligar_canal(0x4000, b_end).sucesso();
        (cliente, b)
    };
    let mandar = |cliente: &Cliente, b: &std::net::UdpSocket, vezes: usize| {
        let carga = [7u8; 200];
        (0..vezes)
            .filter(|_| {
                cliente.enviar_canal(0x4000, &carga);
                receber(b, CURTO).is_some()
            })
            .count()
    };
    let (ana, b_da_ana) = alocado(ANA);
    assert_eq!(mandar(&ana, &b_da_ana, 20), 5, "a Ana para no teto dela");
    assert!(alca.conta_no_teto(&ANA));
    // O Beto, na mesma hora e no mesmo repasse, passa.
    let (beto, b_do_beto) = alocado(BETO);
    assert_eq!(mandar(&beto, &b_do_beto, 3), 3);
    let uso = alca.uso_por_conta();
    assert_eq!(uso[&ANA], 1_000 + 5 * 404);
    assert_eq!(uso[&BETO], 3 * 404);
    // A Ana no teto não aloca de novo; virado o mês, volta.
    let x = soquete();
    let y = soquete();
    let par = [x.local_addr().unwrap(), y.local_addr().unwrap()];
    let cred = alca.emitir_para_conta(par, Duration::from_secs(60), ANA);
    assert_eq!(
        Cliente::novo(x, alca.endereco(), &cred)
            .alocar()
            .unwrap_err()
            .erro(),
        Some(508)
    );
    alca.zerar_contas();
    assert!(!alca.conta_no_teto(&ANA));
    // A ponte de um amigo (sem conta) não conta em conta nenhuma.
    let (sem_conta, _b, _r) = par_alocado(&alca);
    drop(sem_conta);
    assert!(alca.uso_por_conta().is_empty());
}

#[test]
fn subir_ja_no_teto_do_mes_nao_aloca() {
    let mut c = config();
    c.usado_no_mes = 5_000;
    c.teto_mes = 5_000;
    let alca = Repasse::subir(c).unwrap();
    let a = soquete();
    let b = soquete();
    let cred = alca.emitir(
        [a.local_addr().unwrap(), b.local_addr().unwrap()],
        Duration::from_secs(60),
    );
    let mut cliente = Cliente::novo(a, alca.endereco(), &cred);
    assert_eq!(cliente.alocar().unwrap_err().erro(), Some(508));
}

#[test]
fn respeita_o_teto_de_banda() {
    let mut c = config();
    // Um segundo de rajada: 10 pacotes de 1000 (contando ida e volta, ~2000
    // por pacote, cabem cinco).
    c.teto_banda = 10_000;
    let alca = Repasse::subir(c).unwrap();
    let (mut a, b, _repassado) = par_alocado(&alca);
    let b_end = b.local_addr().unwrap();
    a.ligar_canal(0x4000, b_end).sucesso();
    let carga = [1u8; 996];
    for _ in 0..50 {
        a.enviar_canal(0x4000, &carga);
    }
    let mut chegaram = 0;
    while receber(&b, CURTO).is_some() {
        chegaram += 1;
    }
    assert!(
        (1..=6).contains(&chegaram),
        "a rajada passa do teto: {chegaram}"
    );
}

#[test]
fn nao_responde_a_quem_nao_esta_em_credencial_nenhuma() {
    let alca = Repasse::subir(config()).unwrap();
    let _ = par_alocado(&alca);
    let estranho = soquete();
    let tx = nova_tx();
    // Allocate sem credencial, Binding, e lixo: nenhum byte de volta.
    let allocate = montar(
        ALLOCATE,
        0b00,
        &tx,
        &[atributo(REQUESTED_TRANSPORT, &[17, 0, 0, 0])],
        None,
    );
    let binding = montar(BINDING, 0b00, &nova_tx(), &[], None);
    for m in [
        allocate,
        binding,
        vec![0u8; 20],
        vec![0x40, 0, 0, 4, 1, 2, 3, 4],
    ] {
        estranho.send_to(&m, alca.endereco()).unwrap();
    }
    assert!(receber(&estranho, CURTO).is_none());
}

#[test]
fn o_desafio_sem_credencial_e_limitado() {
    // Até a quem está no par, o 401 (maior que o pedido) é racionado: quem
    // forjasse o endereço de um dos dois não multiplicaria tráfego contra ele.
    let alca = Repasse::subir(config()).unwrap();
    let a = soquete();
    let b = soquete();
    let _ = alca.emitir(
        [a.local_addr().unwrap(), b.local_addr().unwrap()],
        Duration::from_secs(60),
    );
    let mut enviados = 0;
    for _ in 0..100 {
        let m = montar(
            ALLOCATE,
            0b00,
            &nova_tx(),
            &[atributo(REQUESTED_TRANSPORT, &[17, 0, 0, 0])],
            None,
        );
        enviados += m.len();
        a.send_to(&m, alca.endereco()).unwrap();
    }
    let mut recebidos = 0;
    let mut respostas = 0;
    while let Some((m, _)) = receber(&a, CURTO) {
        recebidos += m.len();
        respostas += 1;
    }
    assert!(respostas >= 1, "o par recebe o desafio");
    assert!(respostas <= 10, "{respostas} respostas sem credencial");
    assert!(recebidos < enviados);
}

#[test]
fn repasse_um_para_um_sem_amplificar() {
    let alca = Repasse::subir(config()).unwrap();
    let (mut a, b, repassado) = par_alocado(&alca);
    let b_end = b.local_addr().unwrap();
    a.ligar_canal(0x4000, b_end).sucesso();
    let mut entrou = 0;
    for i in 0..20u8 {
        let carga = vec![i; 100 + usize::from(i)];
        entrou += carga.len();
        a.enviar_canal(0x4000, &carga);
    }
    let mut saiu = 0;
    let mut pacotes = 0;
    while let Some((m, de)) = receber(&b, CURTO) {
        assert_eq!(de, repassado);
        saiu += m.len();
        pacotes += 1;
    }
    assert_eq!(pacotes, 20, "um datagrama sai por datagrama que entra");
    assert_eq!(saiu, entrou, "sai exatamente a carga que entrou");
}

#[test]
fn encerrar_fecha_as_portas() {
    let alca = Repasse::subir(config()).unwrap();
    let escuta = alca.endereco();
    let (_a, _b, repassado) = par_alocado(&alca);
    let uso = alca.encerrar();
    assert_eq!(uso.alocacoes, 0);
    std::net::UdpSocket::bind(escuta).expect("a porta de escuta foi solta");
    std::net::UdpSocket::bind(repassado).expect("a porta repassada foi solta");
}

#[test]
fn subir_sem_ip_para_anunciar_e_erro() {
    let c = Config::nova("0.0.0.0:0".parse().unwrap());
    assert!(Repasse::subir(c).is_err());
    let mut c = Config::nova("0.0.0.0:0".parse().unwrap());
    c.ip_anunciado = Some("127.0.0.1".parse().unwrap());
    let alca = Repasse::subir(c).unwrap();
    let a = soquete();
    let b = soquete();
    let cred = alca.emitir(
        [a.local_addr().unwrap(), b.local_addr().unwrap()],
        Duration::from_secs(60),
    );
    let mut cliente = Cliente::novo(
        a,
        SocketAddr::new("127.0.0.1".parse().unwrap(), alca.endereco().port()),
        &cred,
    );
    let repassado = cliente.alocar().unwrap();
    assert_eq!(
        repassado.ip(),
        "127.0.0.1".parse::<std::net::IpAddr>().unwrap()
    );
}

#[test]
fn faixa_de_portas_para_quem_abre_o_roteador() {
    // Duas portas: a escuta toma uma, e a outra é a única alocação.
    let faixa = faixa_livre(2);
    let mut c = config();
    c.portas = Some(faixa.clone());
    let alca = Repasse::subir(c).unwrap();
    let (_a, _b, repassado) = par_alocado(&alca);
    assert!(faixa.contains(&repassado.port()));
    // Faixa cheia: a próxima alocação não tem porta.
    let x = soquete();
    let y = soquete();
    let cred = alca.emitir(
        [x.local_addr().unwrap(), y.local_addr().unwrap()],
        Duration::from_secs(60),
    );
    assert_eq!(
        Cliente::novo(x, alca.endereco(), &cred)
            .alocar()
            .unwrap_err()
            .erro(),
        Some(508)
    );
}

#[test]
fn a_credencial_de_um_par_nao_serve_a_outro_par() {
    // C está noutra credencial (então recebe desafio e NONCE válidas para o
    // endereço dele), e tenta alocar com a credencial do par A–B.
    let alca = Repasse::subir(config()).unwrap();
    let a = soquete();
    let b = soquete();
    let de_ab = alca.emitir(
        [a.local_addr().unwrap(), b.local_addr().unwrap()],
        Duration::from_secs(60),
    );
    let c = soquete();
    let d = soquete();
    let de_cd = alca.emitir(
        [c.local_addr().unwrap(), d.local_addr().unwrap()],
        Duration::from_secs(60),
    );
    let mut cliente_c = Cliente::novo(c, alca.endereco(), &de_cd);
    // O primeiro pedido traz REALM e NONCE de C; aloca com a credencial dele.
    cliente_c.alocar().unwrap();
    cliente_c.renovar(0).sucesso();
    // Agora, com a NONCE válida de C, a credencial de A–B.
    cliente_c.usuario = de_ab.0.clone();
    cliente_c.senha = de_ab.1.clone();
    assert!(cliente_c.alocar().unwrap_err().nada());
    assert_eq!(alca.uso().alocacoes, 0);
}

/// Uma faixa de `tamanho` portas seguidas livres no laço.
fn faixa_livre(tamanho: u16) -> std::ops::RangeInclusive<u16> {
    for _ in 0..64 {
        let primeira = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let inicio = primeira.local_addr().unwrap().port();
        let Some(fim) = inicio.checked_add(tamanho - 1) else {
            continue;
        };
        drop(primeira);
        if (inicio..=fim).all(|p| std::net::UdpSocket::bind(("127.0.0.1", p)).is_ok()) {
            return inicio..=fim;
        }
    }
    panic!("nenhuma faixa livre no laço");
}

#[test]
fn com_faixa_e_escuta_sem_porta_a_escuta_sobe_dentro_da_faixa() {
    // Quem abre o roteador abre uma faixa só: a porta de escuta e as dos
    // endereços repassados. Com a escuta na porta zero, ela sai da faixa.
    let faixa = faixa_livre(2);
    let mut c = config();
    c.portas = Some(faixa.clone());
    let alca = Repasse::subir(c).unwrap();
    assert!(
        faixa.contains(&alca.endereco().port()),
        "a escuta {} fora da faixa {faixa:?}",
        alca.endereco()
    );
    let (_a, _b, repassado) = par_alocado(&alca);
    assert!(faixa.contains(&repassado.port()), "o repassado na faixa");
    assert_ne!(repassado.port(), alca.endereco().port());
}

#[test]
fn faixa_toda_tomada_nao_sobe() {
    let faixa = faixa_livre(1);
    let _tomada = std::net::UdpSocket::bind(("127.0.0.1", *faixa.start())).unwrap();
    let mut c = config();
    c.portas = Some(faixa);
    assert!(Repasse::subir(c).is_err(), "sem porta na faixa, não sobe");
}
