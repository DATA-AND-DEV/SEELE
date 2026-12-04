//! **As imagens do perfil público pelo fluxo bidirecional** (SEELE 0.19,
//! protocolo 12, `docs/0.19/perfis-oficiais.md` §5.1): o pedido de enviar a
//! foto ou a capa, o de ler a de outra pessoa, a conferência antes de subir e
//! o ícone nativo que os clientes 0.18 enxergam.
//!
//! O fluxo é o de [`crate::volume`] — a página abre um fluxo bidirecional por
//! pedido, escreve o pedido enquadrado (e, num envio, os bytes logo atrás) e
//! lê a [`crate::volume::Resposta`] —, com dois pedidos a mais. **O navegador
//! também envia imagem**: quem escolhe o arquivo é a página, e o que vale a
//! regra (tamanho, tipo pelos bytes, HEIC nomeado) é daqui, a mesma do
//! desktop (`seele_sessao::perfil`).
//!
//! # O portão de versão
//!
//! Cada pedido recebe o número que a **conexão negociou** (`Ligacao::carimbo`):
//! num servidor 11 o pedido não é escrito, e volta
//! [`ErroDoPerfil::ServidorAntigo`], tipado. O carimbo do fluxo de imagem é o
//! desta build (ver [`crate::volume`]); o que decide se o servidor o entende
//! é o número negociado.
//!
//! # O cache
//!
//! O hash é o endereço e a imagem vale para sempre: a página guarda o que
//! baixou por hash (um `Map`), e [`conferir_resposta`] é o que impede um
//! servidor de colocar sob um hash bytes que não são dele.

use seele_proto::control::encode_em;
use seele_proto::ids::PersonId;
use seele_proto::perfil::{LadoDoPerfil, TipoDaImagem};
use seele_proto::quadro::enquadrar;
use seele_proto::volume::PedidoDeImagem;
use seele_sessao::perfil::{
    conferir_imagem, erro_do_servidor, hash_da_imagem, portao_do_pedido_de_imagem, ErroDoPerfil,
};

/// Carimbado com `negociado`, e não com o número desta build: um servidor 1.2
/// negocia o 13 e recusa o pedido carimbado 16.
fn enquadrado(pedido: &PedidoDeImagem, negociado: u8) -> Result<Vec<u8>, ErroDoPerfil> {
    portao_do_pedido_de_imagem(pedido, negociado)?;
    let quadro = encode_em(negociado, pedido).map_err(|_| ErroDoPerfil::TipoRecusado)?;
    enquadrar(&quadro).map_err(|_| ErroDoPerfil::TipoRecusado)
}

/// **O pedido de enviar** `bytes` como a foto ou a capa de quem pede. Os bytes
/// seguem o pedido no mesmo fluxo.
///
/// Confere antes de montar: tamanho, tipo pelos bytes, HEIC nomeado. A página
/// passa os bytes inteiros porque precisa deles para a conferência; o que ela
/// escreve no fluxo é o pedido devolvido e depois os mesmos bytes.
///
/// # Errors
///
/// Os de [`conferir_imagem`] e [`ErroDoPerfil::ServidorAntigo`].
pub fn pedido_de_enviar(
    lado: LadoDoPerfil,
    bytes: &[u8],
    negociado: u8,
) -> Result<Vec<u8>, ErroDoPerfil> {
    conferir_imagem(bytes)?;
    enquadrado(
        &PedidoDeImagem::EnviarAoPerfil {
            lado,
            bytes: bytes.len() as u64,
        },
        negociado,
    )
}

/// **O pedido de ler** a imagem `lado` de `pessoa`, com o hash que o perfil
/// dela traz.
///
/// # Errors
///
/// [`ErroDoPerfil::ServidorAntigo`].
pub fn pedido_de_ler(
    pessoa: u64,
    lado: LadoDoPerfil,
    hash: [u8; 32],
    negociado: u8,
) -> Result<Vec<u8>, ErroDoPerfil> {
    enquadrado(
        &PedidoDeImagem::LerDoPerfil {
            pessoa: PersonId(pessoa),
            lado,
            hash,
        },
        negociado,
    )
}

/// **O que a resposta acabada quer dizer**: o nome da recusa do servidor vira
/// o erro tipado, e os bytes de uma leitura são conferidos contra o hash
/// pedido (`hash` vazio, num envio, não confere nada).
///
/// # Errors
///
/// O erro tipado do nome que o servidor mandou; [`ErroDoPerfil::Incompleto`]
/// quando os bytes não têm o hash pedido.
pub fn conferir_resposta(
    acabada: Result<Vec<u8>, String>,
    hash: Option<[u8; 32]>,
) -> Result<Vec<u8>, ErroDoPerfil> {
    let bytes = acabada.map_err(|nome| erro_do_servidor(&nome))?;
    match hash {
        Some(esperado) if hash_da_imagem(&bytes) != esperado => Err(ErroDoPerfil::Incompleto),
        _ => Ok(bytes),
    }
}

/// O tipo que os bytes dizem ser, para a página saber o que foi aceito.
///
/// # Errors
///
/// Os de [`conferir_imagem`].
pub fn tipo_dos_bytes(bytes: &[u8]) -> Result<TipoDaImagem, ErroDoPerfil> {
    conferir_imagem(bytes)
}

/// **O ícone nativo** que acompanha uma foto nova (§9 Q1): PNG de até 256 px e
/// 8 KiB, do primeiro quadro, para os clientes 0.18 verem o mesmo rosto pelo
/// `SetPersonIcon`. A mesma escada do desktop (`reducao::icone_do_perfil`).
/// `None` quando os bytes não são uma imagem que se decodifica.
#[must_use]
pub fn icone_nativo(bytes: &[u8]) -> Option<Vec<u8>> {
    seele_sessao::reducao::icone_do_perfil(bytes)
}

/// **A prévia do passo de recorte** de uma imagem escolhida, conferida antes
/// (tamanho, tipo pelos bytes, HEIC nomeado), como ela atravessa a fronteira:
/// a largura e a altura da imagem inteira (`u32`, little-endian), um byte que
/// diz se é animação, e os bytes da prévia
/// (`seele_sessao::reducao::previa_do_recorte`, a mesma do desktop).
///
/// # Errors
///
/// Os de [`conferir_imagem`]; [`ErroDoPerfil::TipoRecusado`] para o que não
/// decodifica ou tem pixels demais.
pub fn previa_do_recorte(bytes: &[u8]) -> Result<Vec<u8>, ErroDoPerfil> {
    conferir_imagem(bytes)?;
    let previa =
        seele_sessao::reducao::previa_do_recorte(bytes).map_err(|_| ErroDoPerfil::TipoRecusado)?;
    let mut saida = Vec::with_capacity(previa.bytes.len() + 9);
    saida.extend_from_slice(&previa.largura.to_le_bytes());
    saida.extend_from_slice(&previa.altura.to_le_bytes());
    saida.push(u8::from(previa.animada));
    saida.extend_from_slice(&previa.bytes);
    Ok(saida)
}

/// **A imagem escolhida, recortada e dentro do teto do lado**, pelo mesmo
/// código do desktop (`seele_sessao::reducao::imagem_do_perfil_recortada`): é o
/// que sobe e o que fica guardado.
///
/// # Errors
///
/// [`ErroDoPerfil::Mudou`] para um recorte sem pixel nenhum dentro da imagem (a
/// tela mediu outra imagem), e [`ErroDoPerfil::TipoRecusado`] para o que não
/// decodifica ou tem pixels demais.
pub fn recortada(
    bytes: &[u8],
    capa: bool,
    recorte: seele_sessao::reducao::Recorte,
) -> Result<Vec<u8>, ErroDoPerfil> {
    seele_sessao::reducao::imagem_do_perfil_recortada(bytes, capa, recorte).map_err(|motivo| {
        if motivo == seele_sessao::reducao::RECORTE_VAZIO {
            ErroDoPerfil::Mudou
        } else {
            ErroDoPerfil::TipoRecusado
        }
    })
}

/// **O pedido de enviar o banner do servidor** (protocolo 18, SEELE 2.0.2),
/// pelo mesmo fluxo e com a mesma conferência da capa. Quem pode é o servidor
/// que diz (`AdministerServer`); a recusa volta como `SemPermissao`.
///
/// # Errors
///
/// Os de [`conferir_imagem`] e [`ErroDoPerfil::ServidorAntigo`] num servidor
/// 17.
pub fn pedido_de_enviar_o_banner(bytes: &[u8], negociado: u8) -> Result<Vec<u8>, ErroDoPerfil> {
    conferir_imagem(bytes)?;
    enquadrado(
        &PedidoDeImagem::EnviarAoBanner {
            bytes: bytes.len() as u64,
        },
        negociado,
    )
}

/// **O pedido de ler o banner**, com o hash que o retrato traz.
///
/// # Errors
///
/// [`ErroDoPerfil::ServidorAntigo`] num servidor 17.
pub fn pedido_de_ler_o_banner(hash: [u8; 32], negociado: u8) -> Result<Vec<u8>, ErroDoPerfil> {
    enquadrado(&PedidoDeImagem::LerDoBanner { hash }, negociado)
}

/// **O banner escolhido, recortado em 3:1 e reduzido** pelo primeiro degrau
/// que cabe no teto da capa (`seele_sessao::reducao::banner_do_servidor_recortado`,
/// o mesmo código do desktop).
///
/// # Errors
///
/// [`ErroDoPerfil::Mudou`] para um recorte sem pixel nenhum dentro da imagem,
/// [`ErroDoPerfil::ImagemGrandeDemais`] quando nem o menor degrau cabe, e
/// [`ErroDoPerfil::TipoRecusado`] para o que não decodifica.
pub fn banner_recortado(
    bytes: &[u8],
    recorte: seele_sessao::reducao::Recorte,
) -> Result<Vec<u8>, ErroDoPerfil> {
    use seele_sessao::reducao::{banner_do_servidor_recortado, GRANDE_DEMAIS, RECORTE_VAZIO};
    banner_do_servidor_recortado(bytes, recorte).map_err(|motivo| {
        if motivo == RECORTE_VAZIO {
            ErroDoPerfil::Mudou
        } else if motivo == GRANDE_DEMAIS {
            ErroDoPerfil::ImagemGrandeDemais {
                limite_bytes: seele_proto::perfil::TETO_DA_IMAGEM as u64,
            }
        } else {
            ErroDoPerfil::TipoRecusado
        }
    })
}

/// **O banner como ele vai à página**: reduzido ao maior degrau
/// (`seele_sessao::reducao::DEGRAUS_DO_BANNER`), como no desktop. Os bytes
/// intactos quando já cabem.
///
/// # Errors
///
/// [`ErroDoPerfil::TipoRecusado`] para o que não decodifica.
pub fn banner_para_a_janela(bytes: &[u8]) -> Result<Vec<u8>, ErroDoPerfil> {
    use seele_sessao::reducao::{reduzir, DEGRAUS_DO_BANNER};
    reduzir(bytes, &DEGRAUS_DO_BANNER[0])
        .map(|reduzida| reduzida.bytes)
        .map_err(|_| ErroDoPerfil::TipoRecusado)
}

/// **O pedido de enviar a versão animada do ícone do servidor** (protocolo 18,
/// pedido do dono de 04/12, «GIF se mexe em todo lugar»), pelo fluxo e com a
/// conferência da capa. `png` são os bytes do ícone PNG que ela anima (o do
/// `SetServerIcon`): o pedido leva o SHA-256 deles, e o servidor só anuncia a
/// animação enquanto o PNG guardado for esse. A recusa de quem não administra
/// volta como `SemPermissao`.
///
/// # Errors
///
/// Os de [`conferir_imagem`] e [`ErroDoPerfil::ServidorAntigo`] num servidor
/// 17.
pub fn pedido_de_enviar_o_icone_animado(
    png: &[u8],
    bytes: &[u8],
    negociado: u8,
) -> Result<Vec<u8>, ErroDoPerfil> {
    conferir_imagem(bytes)?;
    enquadrado(
        &PedidoDeImagem::EnviarAoIcone {
            png: hash_da_imagem(png),
            bytes: bytes.len() as u64,
        },
        negociado,
    )
}

/// **O pedido de ler a versão animada do ícone**, com o hash que o retrato
/// traz (`icone_animado_do_servidor.hash`).
///
/// # Errors
///
/// [`ErroDoPerfil::ServidorAntigo`] num servidor 17.
pub fn pedido_de_ler_o_icone_animado(
    hash: [u8; 32],
    negociado: u8,
) -> Result<Vec<u8>, ErroDoPerfil> {
    enquadrado(&PedidoDeImagem::LerDoIcone { hash }, negociado)
}

/// **A versão animada do ícone, recortada** no pedaço quadrado e reduzida a
/// 256 px, em GIF (`seele_sessao::reducao::icone_animado_recortado`, o mesmo
/// código do desktop). `None` para a imagem parada: o PNG basta.
///
/// # Errors
///
/// [`ErroDoPerfil::Mudou`] para um recorte sem pixel nenhum dentro da imagem,
/// [`ErroDoPerfil::ImagemGrandeDemais`] para a animação que não coube, e
/// [`ErroDoPerfil::TipoRecusado`] para o que não decodifica.
pub fn icone_animado_recortado(
    bytes: &[u8],
    recorte: seele_sessao::reducao::Recorte,
) -> Result<Option<Vec<u8>>, ErroDoPerfil> {
    use seele_sessao::reducao::{GRANDE_DEMAIS, RECORTE_VAZIO};
    seele_sessao::reducao::icone_animado_recortado(bytes, recorte).map_err(|motivo| {
        if motivo == RECORTE_VAZIO {
            ErroDoPerfil::Mudou
        } else if motivo == GRANDE_DEMAIS {
            ErroDoPerfil::ImagemGrandeDemais {
                limite_bytes: seele_proto::perfil::TETO_DA_IMAGEM as u64,
            }
        } else {
            ErroDoPerfil::TipoRecusado
        }
    })
}

/// **O ícone animado como ele vai à página**: reduzido ao teto do ícone
/// animado (`seele_sessao::reducao::TETO_DO_ICONE_ANIMADO`, 256 px), como no
/// desktop.
///
/// # Errors
///
/// [`ErroDoPerfil::TipoRecusado`] para o que não decodifica.
pub fn icone_animado_para_a_janela(bytes: &[u8]) -> Result<Vec<u8>, ErroDoPerfil> {
    use seele_sessao::reducao::{reduzir, TETO_DO_ICONE_ANIMADO};
    reduzir(bytes, &TETO_DO_ICONE_ANIMADO)
        .map(|reduzida| reduzida.bytes)
        .map_err(|_| ErroDoPerfil::TipoRecusado)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]

    use super::*;
    use seele_proto::control::decode;
    use seele_proto::perfil::TETO_DA_IMAGEM;
    use seele_proto::quadro::{comprimento, PREFIXO_LEN};

    const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0];

    fn pedido_lido(quadro: &[u8]) -> PedidoDeImagem {
        let tamanho = comprimento(quadro[..PREFIXO_LEN].try_into().unwrap()).unwrap();
        assert_eq!(quadro.len(), PREFIXO_LEN + tamanho);
        decode(&quadro[PREFIXO_LEN..]).unwrap()
    }

    /// O pedido sai enquadrado, com o lado e o tamanho dos bytes; e **nenhum
    /// sai para um servidor 11**. Voltar o portão de `enquadrado` reprova.
    #[test]
    fn os_dois_pedidos_saem_no_doze_e_nao_no_onze() {
        let enviar = pedido_de_enviar(LadoDoPerfil::Capa, PNG, 12).unwrap();
        assert!(
            matches!(
                pedido_lido(&enviar),
                PedidoDeImagem::EnviarAoPerfil { lado: LadoDoPerfil::Capa, bytes }
                    if bytes == PNG.len() as u64
            ),
            "{:?}",
            pedido_lido(&enviar)
        );
        let ler = pedido_de_ler(4, LadoDoPerfil::Foto, [7; 32], 12).unwrap();
        assert!(
            matches!(
                pedido_lido(&ler),
                PedidoDeImagem::LerDoPerfil { pessoa: PersonId(4), lado: LadoDoPerfil::Foto, hash }
                    if hash == [7; 32]
            ),
            "{:?}",
            pedido_lido(&ler)
        );
        let antigo = ErroDoPerfil::ServidorAntigo {
            negociado: 11,
            exige: 12,
        };
        assert_eq!(
            pedido_de_enviar(LadoDoPerfil::Capa, PNG, 11),
            Err(antigo.clone())
        );
        assert_eq!(
            pedido_de_ler(4, LadoDoPerfil::Foto, [7; 32], 11),
            Err(antigo)
        );
    }

    /// O banner (protocolo 18) sai pelo fluxo de imagem, conferido como a
    /// capa, e **nenhum pedido dele sai para um servidor 17**.
    #[test]
    fn os_pedidos_do_banner_saem_no_18_e_nao_no_17() {
        let enviar = pedido_de_enviar_o_banner(PNG, 18).unwrap();
        assert!(
            matches!(
                pedido_lido(&enviar),
                PedidoDeImagem::EnviarAoBanner { bytes } if bytes == PNG.len() as u64
            ),
            "{:?}",
            pedido_lido(&enviar)
        );
        let ler = pedido_de_ler_o_banner([9; 32], 18).unwrap();
        assert!(matches!(
            pedido_lido(&ler),
            PedidoDeImagem::LerDoBanner { hash } if hash == [9; 32]
        ));
        let antigo = ErroDoPerfil::ServidorAntigo {
            negociado: 17,
            exige: 18,
        };
        assert_eq!(pedido_de_enviar_o_banner(PNG, 17), Err(antigo.clone()));
        assert_eq!(pedido_de_ler_o_banner([9; 32], 17), Err(antigo));
        assert_eq!(
            pedido_de_enviar_o_banner(b"%PDF-1.7 ....", 18),
            Err(ErroDoPerfil::TipoRecusado)
        );
    }

    /// O ícone animado (protocolo 18) sai pelo fluxo de imagem com o SHA-256
    /// do PNG que ele anima, e **nenhum pedido dele sai para um servidor 17**;
    /// a imagem parada não tem versão animada.
    #[test]
    fn os_pedidos_do_icone_animado_saem_no_18_com_o_hash_do_png() {
        let enviar = pedido_de_enviar_o_icone_animado(PNG_4X4, PNG, 18).unwrap();
        assert!(
            matches!(
                pedido_lido(&enviar),
                PedidoDeImagem::EnviarAoIcone { png, bytes }
                    if png == hash_da_imagem(PNG_4X4) && bytes == PNG.len() as u64
            ),
            "{:?}",
            pedido_lido(&enviar)
        );
        let ler = pedido_de_ler_o_icone_animado([7; 32], 18).unwrap();
        assert!(matches!(
            pedido_lido(&ler),
            PedidoDeImagem::LerDoIcone { hash } if hash == [7; 32]
        ));
        let antigo = ErroDoPerfil::ServidorAntigo {
            negociado: 17,
            exige: 18,
        };
        assert_eq!(
            pedido_de_enviar_o_icone_animado(PNG_4X4, PNG, 17),
            Err(antigo.clone())
        );
        assert_eq!(pedido_de_ler_o_icone_animado([7; 32], 17), Err(antigo));
        assert_eq!(
            pedido_de_enviar_o_icone_animado(PNG_4X4, b"%PDF-1.7 ....", 18),
            Err(ErroDoPerfil::TipoRecusado)
        );
        let todo = seele_sessao::reducao::Recorte {
            x: 0,
            y: 0,
            largura: 4,
            altura: 4,
        };
        assert_eq!(icone_animado_recortado(PNG_4X4, todo), Ok(None));
        assert_eq!(icone_animado_para_a_janela(PNG_4X4).unwrap(), PNG_4X4);
        assert_eq!(
            icone_animado_para_a_janela(b"isto nao e imagem"),
            Err(ErroDoPerfil::TipoRecusado)
        );
    }

    /// O recorte do banner é o do desktop: 3:1 dentro do degrau, e o recorte
    /// vazio é `Mudou`.
    #[test]
    fn o_banner_e_recortado_pelo_codigo_do_desktop() {
        use seele_sessao::reducao::Recorte;
        let pedaco = banner_recortado(
            PNG_4X4,
            Recorte {
                x: 0,
                y: 0,
                largura: 3,
                altura: 1,
            },
        )
        .unwrap();
        assert_eq!(pedaco[16..24], [0, 0, 0, 3, 0, 0, 0, 1]);
        assert_eq!(
            banner_recortado(
                PNG_4X4,
                Recorte {
                    x: 9,
                    y: 9,
                    largura: 3,
                    altura: 1
                }
            ),
            Err(ErroDoPerfil::Mudou)
        );
        assert_eq!(banner_para_a_janela(PNG_4X4).unwrap(), PNG_4X4);
        assert_eq!(
            banner_para_a_janela(b"isto nao e imagem"),
            Err(ErroDoPerfil::TipoRecusado)
        );
    }

    /// **O carimbo é o negociado**, e não o desta build: um servidor 1.2
    /// negocia o 13 e recusa o pedido carimbado com um número que não fala.
    #[test]
    fn os_pedidos_saem_no_numero_negociado() {
        for negociado in [12, 13, seele_proto::PROTOCOL_VERSION] {
            let enviar = pedido_de_enviar(LadoDoPerfil::Foto, PNG, negociado).unwrap();
            let ler = pedido_de_ler(4, LadoDoPerfil::Foto, [7; 32], negociado).unwrap();
            assert_eq!(enviar[PREFIXO_LEN], negociado);
            assert_eq!(ler[PREFIXO_LEN], negociado);
        }
    }

    /// O navegador também recusa antes de subir: tamanho, tipo pelos bytes e
    /// HEIC. Nenhum pedido é montado.
    #[test]
    fn o_envio_do_navegador_confere_tamanho_e_tipo() {
        let mut grande = PNG.to_vec();
        grande.resize(TETO_DA_IMAGEM + 1, 0);
        assert!(matches!(
            pedido_de_enviar(LadoDoPerfil::Foto, &grande, 12),
            Err(ErroDoPerfil::ImagemGrandeDemais { .. })
        ));
        assert_eq!(
            pedido_de_enviar(LadoDoPerfil::Foto, b"%PDF-1.7 ....", 12),
            Err(ErroDoPerfil::TipoRecusado)
        );
        assert_eq!(
            pedido_de_enviar(LadoDoPerfil::Foto, &[], 12),
            Err(ErroDoPerfil::ImagemVazia)
        );
        let heic = include_bytes!("../../seele-proto/tests/vetores/heic-8x8.heic");
        assert_eq!(
            pedido_de_enviar(LadoDoPerfil::Foto, heic, 12),
            Err(ErroDoPerfil::Heic)
        );
    }

    #[test]
    fn a_resposta_e_conferida_contra_o_hash_pedido() {
        let hash = hash_da_imagem(PNG);
        assert_eq!(
            conferir_resposta(Ok(PNG.to_vec()), Some(hash)),
            Ok(PNG.to_vec())
        );
        assert_eq!(
            conferir_resposta(Ok(b"outra".to_vec()), Some(hash)),
            Err(ErroDoPerfil::Incompleto)
        );
        // Um envio confirmado (sem corpo) não tem hash a conferir.
        assert_eq!(conferir_resposta(Ok(Vec::new()), None), Ok(Vec::new()));
        assert_eq!(
            conferir_resposta(Err("mudou".into()), Some(hash)),
            Err(ErroDoPerfil::Mudou)
        );
        assert_eq!(
            conferir_resposta(Err("heic".into()), None),
            Err(ErroDoPerfil::Heic)
        );
    }

    /// Um PNG de verdade, 4 × 4, de uma cor: o que o decodificador do `.wasm`
    /// lê. A escada inteira (o pior caso, o primeiro quadro de um GIF) é
    /// provada em `seele_sessao::reducao`; aqui se prova que a fronteira do
    /// navegador chega nela e que o que sai o servidor aceita.
    const PNG_4X4: &[u8] = &[
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0x04, 0x08, 0x06, 0x00, 0x00, 0x00, 0xa9,
        0xf1, 0x9e, 0x7e, 0x00, 0x00, 0x00, 0x12, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0x38,
        0x61, 0x24, 0xf2, 0x1f, 0x19, 0x33, 0x90, 0x2e, 0x00, 0x00, 0x57, 0xe8, 0x20, 0xd1, 0x26,
        0x21, 0x53, 0xc2, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
    ];

    #[test]
    fn o_icone_nativo_cabe_no_que_o_0_18_aceita() {
        let icone = icone_nativo(PNG_4X4).unwrap();
        assert_eq!(
            seele_proto::control::check_server_icon(Some(&icone)),
            Ok(())
        );
        assert!(icone_nativo(b"isto nao e imagem").is_none());
    }

    /// **O recorte do navegador é o do desktop**: a prévia diz as medidas da
    /// imagem inteira à frente dos bytes, e o pedaço pedido sai. O HEIC é
    /// nomeado antes de qualquer decodificação, e o recorte vazio é `Mudou`.
    #[test]
    fn a_previa_e_o_recorte_atravessam_a_fronteira() {
        use seele_sessao::reducao::Recorte;

        let previa = previa_do_recorte(PNG_4X4).unwrap();
        assert_eq!(previa[..4], 4_u32.to_le_bytes());
        assert_eq!(previa[4..8], 4_u32.to_le_bytes());
        assert_eq!(previa[8], 0, "um PNG não é animação");
        assert_eq!(previa[9..13], [0x89, b'P', b'N', b'G']);

        let recorte = |x, y, largura, altura| Recorte {
            x,
            y,
            largura,
            altura,
        };
        let pedaco = recortada(PNG_4X4, false, recorte(1, 1, 2, 2)).unwrap();
        assert_eq!(pedaco[..4], [0x89, b'P', b'N', b'G']);
        // O `IHDR` diz 2 × 2: os bytes 16..24 são a largura e a altura.
        assert_eq!(pedaco[16..24], [0, 0, 0, 2, 0, 0, 0, 2]);

        assert_eq!(
            recortada(PNG_4X4, false, recorte(9, 9, 2, 2)),
            Err(ErroDoPerfil::Mudou)
        );
        assert_eq!(
            recortada(b"isto nao e imagem", true, recorte(0, 0, 1, 1)),
            Err(ErroDoPerfil::TipoRecusado)
        );
        let heic = b"\0\0\0\x18ftypheic\0\0\0\0mif1heic";
        assert_eq!(previa_do_recorte(heic), Err(ErroDoPerfil::Heic));
        assert_eq!(
            previa_do_recorte(b"isto nao e imagem"),
            Err(ErroDoPerfil::TipoRecusado)
        );
    }
}
