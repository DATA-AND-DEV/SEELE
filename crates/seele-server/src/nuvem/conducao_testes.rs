//! Os testes da condução: uma banca faz o papel do SFU (responde cada
//! chamada como a Cloudflare responderia) e, quando pedido, dos membros
//! (responde cada `NuvemAssinar`).

use std::collections::VecDeque;

use super::*;

const SALA: VoiceRoomId = VoiceRoomId(1);
const OUTRA_SALA: VoiceRoomId = VoiceRoomId(2);

struct Banca {
    conducao: Conducao,
    agora: Instant,
    /// O que cada conexão recebeu, em ordem.
    caixas: BTreeMap<SessionId, Vec<ServerMessage>>,
    /// As chamadas que a banca respondeu, em ordem.
    chamadas: Vec<Chamada>,
    /// Chamadas ainda sem resposta (quando a banca não responde sozinha).
    em_aberto: VecDeque<(u64, Chamada)>,
    /// A banca responde as chamadas sozinha.
    sfu_responde: bool,
    /// Os membros respondem `NuvemAssinar` sozinhos.
    membros_respondem: bool,
    /// O próximo `mid` que o SFU dá numa assinatura.
    proximo_mid: u32,
    /// O erro que a próxima assinatura recebe.
    erro_na_assinatura: Option<ErroDoSfu>,
    /// Os nomes das faixas que ainda não mandaram pacotes (a sonda recusa).
    sem_pacotes: BTreeSet<String>,
    /// O erro que a próxima sonda ou teste recebe.
    erro_na_api: Option<ErroDoSfu>,
    /// As publicações que cada membro quer fazer e ainda não fez: pediu a vez
    /// (`NuvemQueroPublicar`) e manda o `NuvemPublicar` quando a recebe, como
    /// o app e a página (N11).
    querem: BTreeMap<SessionId, VecDeque<Evento>>,
}

impl Banca {
    fn nova() -> Self {
        let agora = Instant::now();
        let mut banca = Self {
            conducao: Conducao::nova(Chaveiro::novo(agora).unwrap()),
            agora,
            caixas: BTreeMap::new(),
            chamadas: Vec::new(),
            em_aberto: VecDeque::new(),
            sfu_responde: true,
            membros_respondem: true,
            proximo_mid: 100,
            erro_na_assinatura: None,
            sem_pacotes: BTreeSet::new(),
            erro_na_api: None,
            querem: BTreeMap::new(),
        };
        banca.tratar(Evento::Valer { motivo: None });
        banca
    }

    fn tratar(&mut self, evento: Evento) {
        let mut fila = VecDeque::from([evento]);
        while let Some(evento) = fila.pop_front() {
            for efeito in self.conducao.tratar(evento, self.agora) {
                match efeito {
                    Efeito::Mandar { sessao, mensagem } => {
                        if mensagem == ServerMessage::NuvemSuaVez {
                            if let Some(publicar) =
                                self.querem.get_mut(&sessao).and_then(VecDeque::pop_front)
                            {
                                fila.push_back(publicar);
                            }
                        }
                        if self.membros_respondem
                            && matches!(mensagem, ServerMessage::NuvemAssinar { .. })
                        {
                            fila.push_back(Evento::Resposta {
                                sessao,
                                resposta: format!("resposta de {sessao}"),
                            });
                        }
                        self.caixas.entry(sessao).or_default().push(mensagem);
                    }
                    Efeito::Chamar { pedido, chamada } => {
                        if self.sfu_responde {
                            let resultado = self.responder(&chamada);
                            self.chamadas.push(chamada);
                            fila.push_back(Evento::Respondeu { pedido, resultado });
                        } else {
                            self.em_aberto.push_back((pedido, chamada));
                        }
                    }
                }
            }
        }
    }

    /// Responde a mais antiga chamada em aberto.
    fn responder_uma(&mut self) {
        let (pedido, chamada) = self.em_aberto.pop_front().expect("uma chamada em aberto");
        let resultado = self.responder(&chamada);
        self.chamadas.push(chamada);
        self.tratar(Evento::Respondeu { pedido, resultado });
    }

    fn responder(&mut self, chamada: &Chamada) -> Result<Resposta, ErroDoSfu> {
        Ok(match chamada {
            Chamada::Abrir { oferta } => Resposta::Aberta {
                sfu: IdDeSessao::novo(format!("sfu-{}", oferta.replace(' ', "-"))).unwrap(),
                sdp: format!("resposta a {oferta}"),
            },
            Chamada::Publicar { oferta, .. } => Resposta::Publicada {
                sdp: format!("resposta a {oferta}"),
            },
            Chamada::Assinar { de, .. } => {
                if let Some(erro) = self.erro_na_assinatura.take() {
                    return Err(erro);
                }
                let mids = de
                    .iter()
                    .map(|_| {
                        self.proximo_mid += 1;
                        self.proximo_mid.to_string()
                    })
                    .collect();
                Resposta::Assinada(Assinatura {
                    oferta: Some("oferta do sfu".into()),
                    mids,
                })
            }
            Chamada::Sondar { de } => {
                if let Some(erro) = self.erro_na_api.take() {
                    return Err(erro);
                }
                Resposta::Sondada {
                    pronta: !self.sem_pacotes.contains(&de.1),
                }
            }
            Chamada::Testar => {
                if let Some(erro) = self.erro_na_api.take() {
                    return Err(erro);
                }
                Resposta::Feito
            }
            Chamada::Renegociar { .. } | Chamada::Fechar { .. } => Resposta::Feito,
        })
    }

    fn caixa(&self, sessao: u64) -> &[ServerMessage] {
        self.caixas
            .get(&SessionId(sessao))
            .map_or(&[], Vec::as_slice)
    }

    fn esvaziar(&mut self) {
        self.caixas.clear();
        self.chamadas.clear();
    }

    /// Uma conexão 15 que entra, diz que pode e abre a sessão no SFU.
    fn membro(&mut self, sessao: u64, pessoa: u64) {
        self.entrar(sessao, pessoa, 15);
        self.tratar(Evento::Possivel {
            sessao: SessionId(sessao),
        });
        self.tratar(Evento::Abrir {
            sessao: SessionId(sessao),
            oferta: format!("oferta {sessao}"),
        });
    }

    fn entrar(&mut self, sessao: u64, pessoa: u64, versao: u8) {
        self.tratar(Evento::Entrou {
            sessao: SessionId(sessao),
            pessoa: PersonId(pessoa),
            versao,
            fala: true,
        });
    }

    /// Publica como o membro de verdade: pede a vez e manda o `NuvemPublicar`
    /// quando ela chega (N11).
    fn publicar(&mut self, sessao: u64, faixas: &[(&str, TipoDeFaixa)]) {
        let publicar = Self::evento_publicar(sessao, faixas);
        self.querem
            .entry(SessionId(sessao))
            .or_default()
            .push_back(publicar);
        self.tratar(Evento::QueroPublicar {
            sessao: SessionId(sessao),
        });
    }

    /// O `NuvemPublicar` mandado direto, sem pedir a vez.
    fn publicar_sem_vez(&mut self, sessao: u64, faixas: &[(&str, TipoDeFaixa)]) {
        self.tratar(Self::evento_publicar(sessao, faixas));
    }

    fn evento_publicar(sessao: u64, faixas: &[(&str, TipoDeFaixa)]) -> Evento {
        Evento::Publicar {
            sessao: SessionId(sessao),
            oferta: format!("publicar {sessao}"),
            faixas: faixas
                .iter()
                .map(|(mid, tipo)| FaixaPublicada {
                    mid: (*mid).to_owned(),
                    tipo: *tipo,
                })
                .collect(),
        }
    }

    /// Quantas vezes esta conexão recebeu a vez.
    fn vezes(&self, sessao: u64) -> usize {
        self.caixa(sessao)
            .iter()
            .filter(|m| **m == ServerMessage::NuvemSuaVez)
            .count()
    }

    /// As chamadas de publicação que saíram.
    fn publicacoes(&self) -> usize {
        self.chamadas
            .iter()
            .filter(|c| matches!(c, Chamada::Publicar { .. }))
            .count()
    }

    fn sala(&mut self, sessao: u64, sala: Option<VoiceRoomId>) {
        self.tratar(Evento::Sala {
            sessao: SessionId(sessao),
            sala,
        });
    }

    /// Um membro com a voz publicada, na sala.
    fn falante(&mut self, sessao: u64, pessoa: u64) {
        self.membro(sessao, pessoa);
        self.publicar(sessao, &[("0", TipoDeFaixa::Voz)]);
        self.sala(sessao, Some(SALA));
    }

    /// As `FaixaAssinada` que a conexão recebeu, de todas as `NuvemAssinar`.
    fn assinadas(&self, sessao: u64) -> Vec<FaixaAssinada> {
        self.caixa(sessao)
            .iter()
            .filter_map(|m| match m {
                ServerMessage::NuvemAssinar { faixas, .. } => Some(faixas.clone()),
                _ => None,
            })
            .flatten()
            .collect()
    }

    fn fechadas(&self, sessao: u64) -> Vec<String> {
        self.caixa(sessao)
            .iter()
            .filter_map(|m| match m {
                ServerMessage::NuvemFechou { mids } => Some(mids.clone()),
                _ => None,
            })
            .flatten()
            .collect()
    }

    fn remetentes(&self, sessao: u64) -> Vec<u32> {
        self.caixa(sessao)
            .iter()
            .filter_map(|m| match m {
                ServerMessage::NuvemPublicada { remetentes, .. } => Some(remetentes.clone()),
                _ => None,
            })
            .flatten()
            .map(|r| r.remetente)
            .collect()
    }
}

fn epoca_de(mensagem: &ServerMessage) -> Option<u32> {
    match mensagem {
        ServerMessage::ChaveDoGrupo { epoca, .. } => Some(*epoca),
        _ => None,
    }
}

#[test]
fn quem_pode_recebe_a_chave_e_depois_a_nuvem_ligada() {
    let mut banca = Banca::nova();
    banca.entrar(1, 10, 15);
    banca.tratar(Evento::Possivel {
        sessao: SessionId(1),
    });
    let caixa = banca.caixa(1);
    assert_eq!(caixa.len(), 2, "{caixa:?}");
    assert_eq!(epoca_de(&caixa[0]), Some(0));
    assert_eq!(caixa[1], ServerMessage::NuvemLigada);
}

#[test]
fn um_par_14_nunca_recebe_nada_da_nuvem() {
    let mut banca = Banca::nova();
    banca.entrar(1, 10, 14);
    banca.tratar(Evento::Possivel {
        sessao: SessionId(1),
    });
    banca.falante(2, 20);
    banca.sala(1, Some(SALA));
    assert!(banca.caixa(1).is_empty(), "{:?}", banca.caixa(1));
}

#[test]
fn com_a_nuvem_desligada_ninguem_e_ligado_ate_ela_valer() {
    let mut banca = Banca::nova();
    banca.tratar(Evento::Valer {
        motivo: Some(MotivoDaNuvem::Cota),
    });
    banca.entrar(1, 10, 15);
    banca.tratar(Evento::Possivel {
        sessao: SessionId(1),
    });
    assert!(banca.caixa(1).is_empty());
    banca.tratar(Evento::Valer { motivo: None });
    assert_eq!(banca.caixa(1).last(), Some(&ServerMessage::NuvemLigada));
}

#[test]
fn abrir_leva_a_oferta_a_api_e_devolve_a_resposta() {
    let mut banca = Banca::nova();
    banca.membro(1, 10);
    assert_eq!(
        banca.chamadas,
        vec![Chamada::Abrir {
            oferta: "oferta 1".into()
        }]
    );
    assert_eq!(
        banca.caixa(1).last(),
        Some(&ServerMessage::NuvemAberta {
            resposta: "resposta a oferta 1".into()
        })
    );
}

#[test]
fn publicar_da_nomes_aleatorios_e_remetentes_que_nunca_se_repetem() {
    let mut banca = Banca::nova();
    banca.membro(1, 10);
    banca.membro(2, 20);
    banca.publicar(1, &[("0", TipoDeFaixa::Voz), ("1", TipoDeFaixa::Tela)]);
    banca.publicar(2, &[("0", TipoDeFaixa::Voz)]);
    let nomes: Vec<String> = banca
        .chamadas
        .iter()
        .filter_map(|c| match c {
            Chamada::Publicar { faixas, .. } => Some(faixas.clone()),
            _ => None,
        })
        .flatten()
        .map(|(_, nome)| nome)
        .collect();
    assert_eq!(nomes.len(), 3);
    for nome in &nomes {
        assert_eq!(nome.len(), 32, "o nome é o aleatório da API: {nome}");
    }
    let mut remetentes = banca.remetentes(1);
    remetentes.extend(banca.remetentes(2));
    let unicos: BTreeSet<u32> = remetentes.iter().copied().collect();
    assert_eq!(unicos.len(), 3, "{remetentes:?}");
}

#[test]
fn quem_esta_na_mesma_sala_assina_a_voz_do_outro() {
    let mut banca = Banca::nova();
    banca.falante(1, 10);
    banca.falante(2, 20);
    let de_1 = banca.assinadas(1);
    let de_2 = banca.assinadas(2);
    assert_eq!(de_1.len(), 1, "{de_1:?}");
    assert_eq!(de_1[0].pessoa, PersonId(20));
    assert_eq!(de_1[0].tipo, TipoDeFaixa::Voz);
    assert_eq!(de_1[0].remetente, banca.remetentes(2)[0]);
    assert_eq!(de_2.len(), 1);
    assert_eq!(de_2[0].pessoa, PersonId(10));
    // A resposta de cada membro foi levada à API.
    assert_eq!(
        banca
            .chamadas
            .iter()
            .filter(|c| matches!(c, Chamada::Renegociar { .. }))
            .count(),
        2
    );
}

#[test]
fn salas_diferentes_nao_se_ouvem_e_mudar_de_sala_fecha_e_assina() {
    let mut banca = Banca::nova();
    banca.falante(1, 10);
    banca.falante(2, 20);
    banca.membro(3, 30);
    banca.publicar(3, &[("0", TipoDeFaixa::Voz)]);
    banca.sala(3, Some(OUTRA_SALA));
    assert!(banca.assinadas(3).is_empty());

    banca.esvaziar();
    banca.sala(2, Some(OUTRA_SALA));
    // 1 perde a voz de 2; 2 perde a de 1 e ganha a de 3; 3 ganha a de 2.
    assert_eq!(banca.fechadas(1).len(), 1);
    assert_eq!(banca.fechadas(2).len(), 1);
    assert_eq!(banca.assinadas(2)[0].pessoa, PersonId(30));
    assert_eq!(banca.assinadas(3)[0].pessoa, PersonId(20));
}

#[test]
fn quem_perde_a_permissao_de_falar_sai_dos_ouvidos_e_volta_quando_ganha() {
    let mut banca = Banca::nova();
    banca.falante(1, 10);
    banca.falante(2, 20);
    banca.esvaziar();
    banca.tratar(Evento::Fala {
        pessoa: PersonId(20),
        fala: false,
    });
    assert_eq!(banca.fechadas(1).len(), 1);
    assert!(banca.fechadas(2).is_empty(), "2 continua ouvindo 1");
    banca.esvaziar();
    banca.tratar(Evento::Fala {
        pessoa: PersonId(20),
        fala: true,
    });
    assert_eq!(banca.assinadas(1)[0].pessoa, PersonId(20));
}

#[test]
fn assistir_assina_as_faixas_da_tela_e_o_fim_da_tela_fecha() {
    let mut banca = Banca::nova();
    banca.membro(1, 10);
    banca.membro(2, 20);
    banca.tratar(Evento::TelaComecou {
        screen: ScreenId(7),
        dono: PersonId(10),
    });
    banca.publicar(
        1,
        &[("1", TipoDeFaixa::Tela), ("2", TipoDeFaixa::SomDaTela)],
    );
    assert!(banca.assinadas(2).is_empty(), "assistir é pedido");
    assert!(banca
        .conducao
        .assiste_pela_nuvem(SessionId(2), PersonId(10)));
    banca.tratar(Evento::Assistir {
        sessao: SessionId(2),
        screen: ScreenId(7),
        dono: PersonId(10),
        sim: true,
    });
    let tipos: BTreeSet<_> = banca
        .assinadas(2)
        .iter()
        .map(|f| format!("{:?}", f.tipo))
        .collect();
    assert_eq!(tipos, BTreeSet::from(["SomDaTela".into(), "Tela".into()]));
    banca.esvaziar();
    banca.tratar(Evento::TelaAcabou {
        screen: ScreenId(7),
    });
    assert_eq!(banca.fechadas(2).len(), 2);
}

#[test]
fn quem_nao_esta_na_nuvem_assiste_pelo_caminho_de_hoje() {
    let mut banca = Banca::nova();
    banca.membro(1, 10);
    banca.entrar(2, 20, 14);
    assert!(!banca
        .conducao
        .assiste_pela_nuvem(SessionId(2), PersonId(10)));
    assert!(!banca
        .conducao
        .assiste_pela_nuvem(SessionId(1), PersonId(20)));
}

#[test]
fn uma_assinatura_de_cada_vez_e_o_resto_sai_junto_na_seguinte() {
    let mut banca = Banca::nova();
    banca.membros_respondem = false;
    banca.falante(1, 10);
    banca.falante(2, 20);
    banca.falante(3, 30);
    banca.falante(4, 40);
    // 1 recebeu a voz de 2 e espera; 3 e 4 publicaram depois.
    let mensagens = |banca: &Banca| {
        banca
            .caixa(1)
            .iter()
            .filter(|m| matches!(m, ServerMessage::NuvemAssinar { .. }))
            .count()
    };
    assert_eq!(mensagens(&banca), 1);
    banca.tratar(Evento::Resposta {
        sessao: SessionId(1),
        resposta: "r".into(),
    });
    assert_eq!(mensagens(&banca), 2);
    let ultima = banca.caixa(1).iter().rev().find_map(|m| match m {
        ServerMessage::NuvemAssinar { faixas, .. } => Some(faixas.len()),
        _ => None,
    });
    assert_eq!(ultima, Some(2), "a voz de 3 e a de 4 numa assinatura só");
}

/// **A vez** (N11): quem pede a vez sem nada em aberto a recebe na hora,
/// e só então oferece.
#[test]
fn pedir_a_vez_sem_nada_em_aberto_recebe_a_vez_na_hora() {
    let mut banca = Banca::nova();
    banca.membro(1, 10);
    banca.esvaziar();
    banca.tratar(Evento::QueroPublicar {
        sessao: SessionId(1),
    });
    assert_eq!(banca.caixa(1), [ServerMessage::NuvemSuaVez]);
    assert_eq!(banca.publicacoes(), 0, "a oferta vem depois da vez");
    // Pedir de novo com a vez na mão não dá outra.
    banca.tratar(Evento::QueroPublicar {
        sessao: SessionId(1),
    });
    assert_eq!(banca.vezes(1), 1);
}

#[test]
fn um_publicar_sem_vez_e_recusado() {
    let mut banca = Banca::nova();
    banca.membro(1, 10);
    banca.esvaziar();
    banca.publicar_sem_vez(1, &[("0", TipoDeFaixa::Voz)]);
    assert_eq!(banca.publicacoes(), 0, "{:?}", banca.chamadas);
    assert!(banca.caixa(1).is_empty(), "{:?}", banca.caixa(1));
}

/// **O pedido de vez com uma assinatura em andamento espera**: quem tem um
/// `NuvemAssinar` sem resposta recebe a vez só depois da resposta levada à
/// API. Era aqui que as duas ofertas cruzavam.
#[test]
fn pedir_a_vez_com_um_assinar_esperando_resposta_espera_a_resposta() {
    let mut banca = Banca::nova();
    banca.membros_respondem = false;
    banca.falante(1, 10);
    banca.falante(2, 20);
    assert!(
        !banca.assinadas(1).is_empty(),
        "1 tem um NuvemAssinar em aberto"
    );
    banca.esvaziar();
    banca.publicar(1, &[("1", TipoDeFaixa::Tela)]);
    assert_eq!(banca.vezes(1), 0, "{:?}", banca.caixa(1));
    assert_eq!(banca.publicacoes(), 0);
    banca.tratar(Evento::Resposta {
        sessao: SessionId(1),
        resposta: "r".into(),
    });
    assert_eq!(banca.vezes(1), 1, "{:?}", banca.caixa(1));
    assert_eq!(banca.publicacoes(), 1);
    let ordem: Vec<bool> = banca
        .chamadas
        .iter()
        .filter_map(|c| match c {
            Chamada::Renegociar { .. } => Some(false),
            Chamada::Publicar { .. } => Some(true),
            _ => None,
        })
        .collect();
    assert_eq!(ordem, [false, true], "o renegotiate antes da publicação");
}

/// **A assinatura com a vez dada espera**: nenhum `NuvemAssinar` sai a quem
/// tem a vez até a `NuvemPublicada`.
#[test]
fn com_a_vez_dada_nenhum_assinar_sai_ate_a_publicada() {
    let mut banca = Banca::nova();
    banca.membro(1, 10);
    banca.publicar(1, &[("0", TipoDeFaixa::Voz)]);
    banca.sala(1, Some(SALA));
    // 1 pede a vez de novo (a tela), e a recebe; a oferta ainda não chegou.
    banca.tratar(Evento::QueroPublicar {
        sessao: SessionId(1),
    });
    assert_eq!(banca.vezes(1), 2);
    // Chega quem fala: 1 deveria assinar a voz de 2, mas está com a vez.
    banca.falante(2, 20);
    assert!(banca.assinadas(1).is_empty(), "{:?}", banca.caixa(1));
    assert!(!banca.assinadas(2).is_empty(), "2 assina a voz de 1");
    banca.publicar_sem_vez(1, &[("1", TipoDeFaixa::Tela)]);
    assert_eq!(banca.remetentes(1).len(), 2, "a tela publicada");
    let caixa = banca.caixa(1);
    let publicada = caixa
        .iter()
        .rposition(|m| matches!(m, ServerMessage::NuvemPublicada { .. }))
        .unwrap();
    let assinar = caixa
        .iter()
        .position(|m| matches!(m, ServerMessage::NuvemAssinar { .. }))
        .expect("a voz de 2, depois da publicação");
    assert!(publicada < assinar, "{caixa:?}");
}

/// **O prazo da vez**: um membro que recebeu a vez e sumiu não trava as
/// assinaturas dele para sempre; o `NuvemPublicar` que chega depois do prazo
/// não tem vez e é recusado.
#[test]
fn a_vez_vence_no_prazo_e_as_assinaturas_seguem() {
    let mut banca = Banca::nova();
    banca.membro(1, 10);
    banca.publicar(1, &[("0", TipoDeFaixa::Voz)]);
    banca.sala(1, Some(SALA));
    banca.tratar(Evento::QueroPublicar {
        sessao: SessionId(1),
    });
    banca.falante(2, 20);
    assert!(banca.assinadas(1).is_empty());
    banca.agora += PRAZO_DA_VEZ - Duration::from_millis(1);
    banca.tratar(Evento::Tique);
    assert!(banca.assinadas(1).is_empty(), "ainda dentro do prazo");
    banca.agora += Duration::from_millis(1);
    banca.tratar(Evento::Tique);
    assert!(!banca.assinadas(1).is_empty(), "o prazo venceu: assina");
    let antes = banca.publicacoes();
    banca.tratar(Evento::Resposta {
        sessao: SessionId(1),
        resposta: "r".into(),
    });
    banca.publicar_sem_vez(1, &[("1", TipoDeFaixa::Tela)]);
    assert_eq!(banca.publicacoes(), antes, "sem vez, recusado");
}

#[test]
fn um_publicar_no_meio_de_uma_chamada_espera_a_vez() {
    let mut banca = Banca::nova();
    banca.membro(1, 10);
    banca.sfu_responde = false;
    banca.publicar(1, &[("0", TipoDeFaixa::Voz)]);
    banca.publicar(1, &[("1", TipoDeFaixa::Tela)]);
    assert_eq!(banca.em_aberto.len(), 1, "uma chamada por vez");
    banca.responder_uma();
    assert_eq!(
        banca.em_aberto.len(),
        1,
        "a segunda saiu depois da primeira"
    );
    banca.responder_uma();
    assert_eq!(banca.remetentes(1).len(), 2);
}

#[test]
fn quem_sai_troca_a_epoca_para_quem_fica_e_e_fechado_de_todos() {
    let mut banca = Banca::nova();
    banca.falante(1, 10);
    banca.falante(2, 20);
    banca.falante(3, 30);
    banca.esvaziar();
    banca.tratar(Evento::Saiu {
        sessao: SessionId(3),
    });
    for quem in [1, 2] {
        let epocas: Vec<u32> = banca.caixa(quem).iter().filter_map(epoca_de).collect();
        assert_eq!(epocas, vec![1], "a época nova para {quem}");
        assert_eq!(banca.fechadas(quem).len(), 1, "a voz de 3 sai de {quem}");
    }
    assert!(
        banca.caixa(3).is_empty(),
        "quem saiu não recebe a chave nova"
    );
    // E o que 3 publicava e assinava é fechado na sessão dele.
    assert!(banca.chamadas.iter().any(|c| matches!(
        c,
        Chamada::Fechar { sfu, mids } if sfu.como_texto() == "sfu-oferta-3" && mids.len() == 3
    )));
}

#[test]
fn quem_nunca_teve_a_chave_sai_sem_trocar_a_epoca() {
    let mut banca = Banca::nova();
    banca.membro(1, 10);
    banca.entrar(2, 20, 14);
    banca.esvaziar();
    banca.tratar(Evento::Saiu {
        sessao: SessionId(2),
    });
    assert!(banca.caixa(1).iter().all(|m| epoca_de(m).is_none()));
    assert_eq!(banca.conducao.epoca(), 0);
}

#[test]
fn a_epoca_troca_de_hora_em_hora() {
    let mut banca = Banca::nova();
    banca.membro(1, 10);
    banca.esvaziar();
    banca.agora += Duration::from_secs(59 * 60);
    banca.tratar(Evento::Tique);
    assert!(banca.caixa(1).is_empty());
    banca.agora += Duration::from_secs(60);
    banca.tratar(Evento::Tique);
    assert_eq!(
        banca
            .caixa(1)
            .iter()
            .filter_map(epoca_de)
            .collect::<Vec<_>>(),
        vec![1]
    );
}

#[test]
fn a_api_falhando_desliga_todos_e_religa_so_depois_da_espera() {
    let mut banca = Banca::nova();
    banca.falante(1, 10);
    banca.membro(2, 20);
    banca.erro_na_assinatura = Some(ErroDoSfu::ForaDoAr(503));
    banca.sala(2, Some(SALA));
    for quem in [1, 2] {
        assert_eq!(
            banca.caixa(quem).last(),
            Some(&ServerMessage::NuvemDesligada {
                motivo: MotivoDaNuvem::Falha
            })
        );
    }
    assert!(!banca.conducao.ligada());
    banca.esvaziar();
    banca.agora += Duration::from_secs(60);
    banca.tratar(Evento::Valer { motivo: None });
    assert!(banca.caixa(1).is_empty(), "ainda na espera");
    banca.agora += ESPERA_DEPOIS_DA_FALHA;
    banca.tratar(Evento::Valer { motivo: None });
    assert_eq!(banca.caixa(1).last(), Some(&ServerMessage::NuvemLigada));
}

#[test]
fn a_cota_desliga_todos_e_fecha_o_que_estava_aberto() {
    let mut banca = Banca::nova();
    banca.falante(1, 10);
    banca.falante(2, 20);
    banca.esvaziar();
    banca.tratar(Evento::Valer {
        motivo: Some(MotivoDaNuvem::Cota),
    });
    for quem in [1, 2] {
        assert_eq!(
            banca.caixa(quem),
            &[ServerMessage::NuvemDesligada {
                motivo: MotivoDaNuvem::Cota
            }]
        );
    }
    let fechadas = banca
        .chamadas
        .iter()
        .filter(|c| matches!(c, Chamada::Fechar { .. }))
        .count();
    assert_eq!(
        fechadas, 2,
        "as duas sessões fechadas: {:?}",
        banca.chamadas
    );
    // Desligada, a conta não pede nada.
    banca.esvaziar();
    banca.sala(1, Some(OUTRA_SALA));
    assert!(banca.chamadas.is_empty());
}

#[test]
fn o_uso_estimado_conta_as_faixas_assinadas_e_o_relatado_zera() {
    let mut banca = Banca::nova();
    banca.falante(1, 10);
    banca.falante(2, 20);
    banca.tratar(Evento::Recebido {
        sessao: SessionId(1),
        bytes: 1_000,
    });
    banca.tratar(Evento::Recebido {
        sessao: SessionId(2),
        bytes: 500,
    });
    let (estimado, relatado) = banca.conducao.tomar_uso(Duration::from_secs(30));
    assert_eq!(estimado, 2 * bytes_por_segundo(TipoDeFaixa::Voz) * 30);
    assert_eq!(relatado, 1_500);
    assert_eq!(banca.conducao.tomar_uso(Duration::ZERO), (0, 0));
}

#[test]
fn abrir_de_novo_troca_a_sessao_e_refaz_as_assinaturas() {
    let mut banca = Banca::nova();
    banca.falante(1, 10);
    banca.falante(2, 20);
    banca.esvaziar();
    banca.tratar(Evento::Abrir {
        sessao: SessionId(2),
        oferta: "outra oferta".into(),
    });
    // A sessão velha de 2 é limpa; 1 perde a voz de 2 (que não existe mais).
    assert!(banca.chamadas.iter().any(|c| matches!(
        c,
        Chamada::Fechar { sfu, .. } if sfu.como_texto() == "sfu-oferta-2"
    )));
    assert_eq!(banca.fechadas(1).len(), 1);
    // 2 publica de novo na sessão nova, e 1 volta a ouvir, com remetente novo.
    let velho = banca.assinadas(1);
    assert!(velho.is_empty());
    banca.publicar(2, &[("0", TipoDeFaixa::Voz)]);
    let novo = banca.assinadas(1);
    assert_eq!(novo.len(), 1);
    // E 2 assina a voz de 1 na sessão nova.
    assert_eq!(banca.assinadas(2)[0].pessoa, PersonId(10));
}

#[test]
fn a_resposta_de_quem_ja_saiu_e_esquecida() {
    let mut banca = Banca::nova();
    banca.entrar(1, 10, 15);
    banca.tratar(Evento::Possivel {
        sessao: SessionId(1),
    });
    banca.sfu_responde = false;
    banca.tratar(Evento::Abrir {
        sessao: SessionId(1),
        oferta: "o".into(),
    });
    banca.tratar(Evento::Saiu {
        sessao: SessionId(1),
    });
    banca.sfu_responde = true;
    banca.responder_uma();
    assert!(banca
        .caixa(1)
        .iter()
        .all(|m| !matches!(m, ServerMessage::NuvemAberta { .. })));
    assert!(banca.em_aberto.is_empty(), "nada mais a chamar");
}

/// O nome que a API deu a uma faixa publicada por `sessao` com `mid`.
fn nome_publicado(banca: &Banca, oferta: &str, mid: &str) -> String {
    banca
        .chamadas
        .iter()
        .find_map(|c| match c {
            Chamada::Publicar {
                oferta: o, faixas, ..
            } if o == oferta => faixas
                .iter()
                .find(|(m, _)| m == mid)
                .map(|(_, nome)| nome.clone()),
            _ => None,
        })
        .expect("a faixa foi publicada")
}

/// O ponto do coordenador: a Cloudflare prende a sessão inteira de quem
/// assina uma faixa sem pacotes. Quem pede para assistir cedo demais não
/// recebe assinatura nenhuma (e não perde a voz); a tela chega quando a sonda
/// acha os pacotes.
#[test]
fn quem_pede_para_assistir_cedo_demais_nao_perde_a_voz() {
    let mut banca = Banca::nova();
    banca.falante(1, 10);
    banca.falante(2, 20);
    assert_eq!(banca.assinadas(2).len(), 1, "2 ouve 1");
    banca.tratar(Evento::TelaComecou {
        screen: ScreenId(7),
        dono: PersonId(10),
    });
    // A tela de 1 é publicada, mas ainda não manda pacotes.
    banca.sfu_responde = false;
    banca.publicar(1, &[("1", TipoDeFaixa::Tela)]);
    banca.responder_uma();
    banca.sfu_responde = true;
    let nome = nome_publicado(&banca, "publicar 1", "1");
    banca.sem_pacotes.insert(nome.clone());
    banca.esvaziar();
    banca.tratar(Evento::Assistir {
        sessao: SessionId(2),
        screen: ScreenId(7),
        dono: PersonId(10),
        sim: true,
    });
    assert!(
        banca
            .chamadas
            .iter()
            .any(|c| matches!(c, Chamada::Sondar { .. })),
        "a faixa é sondada"
    );
    assert!(
        !banca
            .chamadas
            .iter()
            .any(|c| matches!(c, Chamada::Assinar { .. })),
        "nada se assina na sessão de 2: {:?}",
        banca.chamadas
    );
    assert!(banca.fechadas(2).is_empty(), "a voz de 1 continua");
    assert!(banca.conducao.ligada());
    // Sem pacotes ainda, o tique sonda de novo, e só de novo: a cada
    // segundo, embora o tique seja de 200 ms.
    banca.esvaziar();
    banca.agora += INTERVALO_DA_RESSONDA;
    banca.tratar(Evento::Tique);
    assert_eq!(
        banca
            .chamadas
            .iter()
            .filter(|c| matches!(c, Chamada::Sondar { .. }))
            .count(),
        1
    );
    assert!(banca.assinadas(2).is_empty());
    banca.esvaziar();
    banca.agora += Duration::from_millis(200);
    banca.tratar(Evento::Tique);
    assert!(
        !banca
            .chamadas
            .iter()
            .any(|c| matches!(c, Chamada::Sondar { .. })),
        "dentro do segundo, nenhuma sonda a mais"
    );
    // A tela começou a mandar: na ressonda seguinte, 2 assina.
    banca.sem_pacotes.clear();
    banca.esvaziar();
    banca.agora += INTERVALO_DA_RESSONDA;
    banca.tratar(Evento::Tique);
    let assinadas = banca.assinadas(2);
    assert_eq!(assinadas.len(), 1, "{:?}", banca.caixa(2));
    assert_eq!(assinadas[0].tipo, TipoDeFaixa::Tela);
}

#[test]
fn a_sonda_que_falha_por_causa_da_api_desliga_a_nuvem() {
    let mut banca = Banca::nova();
    banca.falante(1, 10);
    banca.membro(2, 20);
    banca.erro_na_api = Some(ErroDoSfu::ForaDoAr(503));
    banca.sala(2, Some(SALA));
    assert_eq!(
        banca.caixa(1).last(),
        Some(&ServerMessage::NuvemDesligada {
            motivo: MotivoDaNuvem::Falha
        })
    );
}

#[test]
fn a_api_e_testada_a_cada_trinta_segundos_e_o_erro_desliga() {
    let mut banca = Banca::nova();
    banca.membro(1, 10);
    banca.esvaziar();
    banca.agora += INTERVALO_DO_TESTE - Duration::from_secs(1);
    banca.tratar(Evento::Tique);
    assert!(banca.chamadas.is_empty());
    banca.agora += Duration::from_secs(1);
    banca.tratar(Evento::Tique);
    assert_eq!(banca.chamadas, vec![Chamada::Testar]);
    banca.erro_na_api = Some(ErroDoSfu::SemConexao("caiu".into()));
    banca.agora += INTERVALO_DO_TESTE;
    banca.tratar(Evento::Tique);
    assert_eq!(
        banca.caixa(1).last(),
        Some(&ServerMessage::NuvemDesligada {
            motivo: MotivoDaNuvem::Falha
        })
    );
}

fn aberturas(banca: &Banca, sessao: u64) -> Vec<[u8; 11]> {
    banca
        .caixa(sessao)
        .iter()
        .filter_map(|m| match m {
            ServerMessage::TelaPorMidia { faixa: 0, abertura } => Some(*abertura),
            _ => None,
        })
        .collect()
}

/// A abertura da tela (os 11 bytes do `ScreenHeader`) chega a quem assiste
/// pela nuvem logo depois do `NuvemAssinar` da faixa da tela, e de novo a
/// cada geração; nunca a quem não assina a tela.
#[test]
fn a_abertura_da_tela_segue_a_assinatura_e_cada_geracao() {
    let mut banca = Banca::nova();
    banca.membro(1, 10);
    banca.membro(2, 20);
    banca.membro(3, 30);
    banca.tratar(Evento::TelaComecou {
        screen: ScreenId(7),
        dono: PersonId(10),
    });
    banca.tratar(Evento::Abertura {
        sessao: SessionId(1),
        abertura: [1; 11],
    });
    banca.publicar(1, &[("1", TipoDeFaixa::Tela)]);
    banca.tratar(Evento::Assistir {
        sessao: SessionId(2),
        screen: ScreenId(7),
        dono: PersonId(10),
        sim: true,
    });
    let caixa = banca.caixa(2);
    let assinar = caixa
        .iter()
        .position(|m| matches!(m, ServerMessage::NuvemAssinar { .. }))
        .expect("2 assinou");
    assert_eq!(
        caixa.get(assinar + 1),
        Some(&ServerMessage::TelaPorMidia {
            faixa: 0,
            abertura: [1; 11]
        }),
        "a abertura logo depois do NuvemAssinar: {caixa:?}"
    );
    // A geração nova chega a quem assiste, e não a quem não assiste.
    banca.esvaziar();
    banca.tratar(Evento::Abertura {
        sessao: SessionId(1),
        abertura: [2; 11],
    });
    assert_eq!(aberturas(&banca, 2), vec![[2; 11]]);
    assert!(aberturas(&banca, 3).is_empty());
    // Quem passa a assistir depois recebe a geração de agora.
    banca.tratar(Evento::Assistir {
        sessao: SessionId(3),
        screen: ScreenId(7),
        dono: PersonId(10),
        sim: true,
    });
    assert_eq!(aberturas(&banca, 3), vec![[2; 11]]);
    assert!(banca.conducao.na_nuvem(SessionId(1)));
}

/// Quem transmite logo que a nuvem liga, antes de a sessão do SFU abrir.
fn transmite_antes_de_abrir(banca: &mut Banca) {
    banca.entrar(1, 10, 15);
    banca.tratar(Evento::TelaComecou {
        screen: ScreenId(7),
        dono: PersonId(10),
    });
    banca.tratar(Evento::Possivel {
        sessao: SessionId(1),
    });
    assert!(
        banca.conducao.na_nuvem(SessionId(1)),
        "ligado, a tela dele já é da nuvem (a sessão ainda vai abrir)"
    );
    banca.sfu_responde = false;
    banca.tratar(Evento::Abrir {
        sessao: SessionId(1),
        oferta: "oferta 1".into(),
    });
    banca.tratar(Evento::Abertura {
        sessao: SessionId(1),
        abertura: [1; 11],
    });
}

/// **A abertura que chega antes da sessão** (achado B da medida na
/// Cloudflare real): o app que transmite logo que a nuvem liga manda o
/// `TelaPorMidia` com a sessão do SFU ainda abrindo. Ela fica guardada e vale
/// quando a sessão abre: quem assina a tela recebe a abertura.
#[test]
fn a_abertura_que_chega_antes_da_sessao_vale_quando_ela_abre() {
    let mut banca = Banca::nova();
    transmite_antes_de_abrir(&mut banca);
    banca.responder_uma();
    banca.sfu_responde = true;
    banca.membro(2, 20);
    banca.publicar(1, &[("1", TipoDeFaixa::Tela)]);
    banca.tratar(Evento::Assistir {
        sessao: SessionId(2),
        screen: ScreenId(7),
        dono: PersonId(10),
        sim: true,
    });
    assert_eq!(aberturas(&banca, 2), vec![[1; 11]], "{:?}", banca.caixa(2));
}

/// A guardada de quem parou de transmitir antes de a sessão abrir é
/// descartada: não vale para a tela seguinte.
#[test]
fn a_abertura_guardada_de_quem_parou_de_transmitir_e_descartada() {
    let mut banca = Banca::nova();
    transmite_antes_de_abrir(&mut banca);
    banca.tratar(Evento::TelaAcabou {
        screen: ScreenId(7),
    });
    banca.responder_uma();
    banca.sfu_responde = true;
    banca.tratar(Evento::TelaComecou {
        screen: ScreenId(8),
        dono: PersonId(10),
    });
    banca.membro(2, 20);
    banca.publicar(1, &[("1", TipoDeFaixa::Tela)]);
    banca.tratar(Evento::Assistir {
        sessao: SessionId(2),
        screen: ScreenId(8),
        dono: PersonId(10),
        sim: true,
    });
    assert!(aberturas(&banca, 2).is_empty(), "{:?}", banca.caixa(2));
}

#[test]
fn a_voz_sozinha_nao_leva_abertura_e_a_tela_que_acaba_esquece_a_dela() {
    let mut banca = Banca::nova();
    banca.falante(1, 10);
    banca.falante(2, 20);
    banca.tratar(Evento::Abertura {
        sessao: SessionId(1),
        abertura: [1; 11],
    });
    assert!(aberturas(&banca, 2).is_empty(), "a voz não é tela");
    banca.tratar(Evento::TelaComecou {
        screen: ScreenId(7),
        dono: PersonId(10),
    });
    banca.tratar(Evento::TelaAcabou {
        screen: ScreenId(7),
    });
    banca.tratar(Evento::TelaComecou {
        screen: ScreenId(8),
        dono: PersonId(10),
    });
    banca.publicar(1, &[("1", TipoDeFaixa::Tela)]);
    banca.tratar(Evento::Assistir {
        sessao: SessionId(2),
        screen: ScreenId(8),
        dono: PersonId(10),
        sim: true,
    });
    assert!(
        aberturas(&banca, 2).is_empty(),
        "a abertura da tela que acabou não vale para a nova"
    );
}

#[test]
fn a_ponte_assina_para_os_antigos_e_sai_sem_trocar_a_epoca() {
    let mut banca = Banca::nova();
    banca.falante(1, 10);
    assert!(!banca.conducao.precisa_da_ponte(), "ninguém antigo");
    banca.entrar(2, 20, 14);
    assert!(
        !banca.conducao.precisa_da_ponte(),
        "o antigo fora das salas"
    );
    banca.sala(2, Some(SALA));
    assert!(banca.conducao.precisa_da_ponte());
    assert_eq!(
        banca.conducao.ouvintes_da_ponte().get(&PersonId(10)),
        Some(&(SALA, vec![PersonId(20)]))
    );

    banca.tratar(Evento::Ponte { sim: true });
    banca.tratar(Evento::Abrir {
        sessao: PONTE,
        oferta: "oferta da ponte".to_owned(),
    });
    assert!(banca.caixa(PONTE.0).iter().any(|m| epoca_de(m).is_some()));
    let da_ponte = banca.assinadas(PONTE.0);
    assert_eq!(da_ponte.len(), 1, "{da_ponte:?}");
    assert_eq!(da_ponte[0].pessoa, PersonId(10));
    assert_eq!(da_ponte[0].tipo, TipoDeFaixa::Voz);
    // A ponte não é ninguém: nenhum membro assina nada dela.
    assert!(banca.assinadas(1).is_empty());

    banca.esvaziar();
    banca.tratar(Evento::Ponte { sim: false });
    assert_eq!(banca.conducao.epoca(), 0, "a ponte sai sem trocar a época");
    assert!(banca.caixa(1).iter().all(|m| epoca_de(m).is_none()));
    banca.sala(2, None);
    assert!(!banca.conducao.precisa_da_ponte());
}

#[test]
fn a_ponte_assina_a_tela_que_o_antigo_assiste() {
    let mut banca = Banca::nova();
    banca.membro(1, 10);
    banca.publicar(1, &[("0", TipoDeFaixa::Tela)]);
    banca.entrar(2, 20, 14);
    banca.tratar(Evento::TelaComecou {
        screen: ScreenId(5),
        dono: PersonId(10),
    });
    banca.tratar(Evento::Assistir {
        sessao: SessionId(2),
        screen: ScreenId(5),
        dono: PersonId(10),
        sim: true,
    });
    assert!(banca.conducao.precisa_da_ponte());
    banca.tratar(Evento::Ponte { sim: true });
    banca.tratar(Evento::Abrir {
        sessao: PONTE,
        oferta: "oferta da ponte".to_owned(),
    });
    let da_ponte = banca.assinadas(PONTE.0);
    assert_eq!(da_ponte.len(), 1, "{da_ponte:?}");
    assert_eq!(da_ponte[0].tipo, TipoDeFaixa::Tela);
}

fn desligadas(banca: &Banca, sessao: u64) -> usize {
    banca
        .caixa(sessao)
        .iter()
        .filter(|m| matches!(m, ServerMessage::NuvemDesligada { .. }))
        .count()
}

#[test]
fn quem_cai_passa_para_a_ponte_sem_derrubar_os_outros() {
    let mut banca = Banca::nova();
    for (sessao, pessoa) in [(1, 10), (2, 20), (3, 30)] {
        banca.falante(sessao, pessoa);
    }
    let sfu_de_3 = "sfu-oferta-3";
    banca.esvaziar();
    banca.tratar(Evento::Caiu {
        sessao: SessionId(3),
    });
    assert!(banca.conducao.ligada(), "um só não derruba a nuvem");
    for quem in [1, 2, 3] {
        assert_eq!(desligadas(&banca, quem), 0);
    }
    // A voz de 3 sai dos ouvidos dos outros (ele fala pelo caminho de hoje).
    for quem in [1, 2] {
        assert_eq!(banca.fechadas(quem).len(), 1, "a voz de 3 sai de {quem}");
    }
    // O que 3 tinha na nuvem é fechado, e a época não troca: ele segue membro.
    assert!(banca.chamadas.iter().any(|c| matches!(
        c,
        Chamada::Fechar { sfu, .. } if sfu.como_texto() == sfu_de_3
    )));
    assert_eq!(banca.conducao.epoca(), 0);
    // E ele vira um antigo: a ponte assina por ele.
    assert!(!banca.conducao.na_nuvem(SessionId(3)));
    assert!(banca.conducao.precisa_da_ponte());
    let ouvintes = banca.conducao.ouvintes_da_ponte();
    assert_eq!(
        ouvintes.get(&PersonId(10)),
        Some(&(SALA, vec![PersonId(30)]))
    );
    assert_eq!(
        ouvintes.get(&PersonId(20)),
        Some(&(SALA, vec![PersonId(30)]))
    );
}

#[test]
fn metade_da_sala_caindo_em_cinco_segundos_desliga_a_nuvem_de_todos() {
    let mut banca = Banca::nova();
    for (sessao, pessoa) in [(1, 10), (2, 20), (3, 30), (4, 40)] {
        banca.falante(sessao, pessoa);
    }
    banca.esvaziar();
    banca.tratar(Evento::Caiu {
        sessao: SessionId(3),
    });
    banca.agora += Duration::from_secs(4);
    banca.tratar(Evento::Caiu {
        sessao: SessionId(4),
    });
    assert!(!banca.conducao.ligada());
    for quem in [1, 2] {
        assert_eq!(
            banca.caixa(quem).last(),
            Some(&ServerMessage::NuvemDesligada {
                motivo: MotivoDaNuvem::Falha
            })
        );
    }
}

#[test]
fn quedas_espalhadas_nao_desligam_a_nuvem() {
    let mut banca = Banca::nova();
    for (sessao, pessoa) in [(1, 10), (2, 20), (3, 30), (4, 40)] {
        banca.falante(sessao, pessoa);
    }
    banca.tratar(Evento::Caiu {
        sessao: SessionId(3),
    });
    banca.agora += Duration::from_secs(6);
    banca.tratar(Evento::Caiu {
        sessao: SessionId(4),
    });
    assert!(banca.conducao.ligada(), "uma de cada vez, fora da janela");
}

#[test]
fn quem_caiu_pode_voltar_dizendo_nuvem_possivel() {
    let mut banca = Banca::nova();
    banca.falante(1, 10);
    banca.falante(2, 20);
    banca.falante(3, 30);
    banca.tratar(Evento::Caiu {
        sessao: SessionId(3),
    });
    banca.esvaziar();
    banca.tratar(Evento::Possivel {
        sessao: SessionId(3),
    });
    assert_eq!(banca.caixa(3).last(), Some(&ServerMessage::NuvemLigada));
}

#[test]
fn um_membro_sozinho_nunca_tira_a_nuvem_dos_outros() {
    // Dois na sala: um que cai é metade, e mesmo assim só ele vai para a
    // ponte (decisão do coordenador: a pausa da voz do WebKit ao renegociar
    // parece queda, e um só não pode derrubar ninguém).
    let mut banca = Banca::nova();
    banca.falante(1, 10);
    banca.falante(2, 20);
    banca.esvaziar();
    banca.tratar(Evento::Caiu {
        sessao: SessionId(2),
    });
    assert!(banca.conducao.ligada());
    assert_eq!(desligadas(&banca, 1), 0);
    assert!(banca.conducao.na_nuvem(SessionId(1)), "1 segue na nuvem");
    assert!(!banca.conducao.na_nuvem(SessionId(2)));
    assert!(banca.conducao.precisa_da_ponte(), "2 vai para a ponte");
    assert_eq!(
        banca.conducao.ouvintes_da_ponte().get(&PersonId(10)),
        Some(&(SALA, vec![PersonId(20)]))
    );
    // O mesmo membro caindo de novo (depois de voltar) ainda é um só.
    banca.tratar(Evento::Possivel {
        sessao: SessionId(2),
    });
    banca.tratar(Evento::Abrir {
        sessao: SessionId(2),
        oferta: "oferta 2 de novo".to_owned(),
    });
    banca.agora += Duration::from_secs(1);
    banca.tratar(Evento::Caiu {
        sessao: SessionId(2),
    });
    assert!(banca.conducao.ligada(), "o mesmo membro duas vezes é um só");
}

#[test]
fn dois_membros_distintos_que_sao_a_metade_desligam() {
    let mut banca = Banca::nova();
    for (sessao, pessoa) in [(1, 10), (2, 20), (3, 30)] {
        banca.falante(sessao, pessoa);
    }
    banca.tratar(Evento::Caiu {
        sessao: SessionId(2),
    });
    assert!(banca.conducao.ligada(), "um de três");
    banca.agora += Duration::from_secs(2);
    banca.tratar(Evento::Caiu {
        sessao: SessionId(3),
    });
    assert!(!banca.conducao.ligada(), "dois de três, em 5 s");
}

/// **O pedido de vez com a assinatura em voo** (a ordem que a N10 tratava
/// com o par educado): o pedido chega enquanto a chamada que assina para o
/// membro ainda voa; quando ela volta, sai o `NuvemAssinar` e não a vez; a
/// vez sai depois da resposta, e a publicação é uma só.
#[test]
fn pedir_a_vez_durante_a_assinatura_em_voo_espera_ela_terminar() {
    let mut banca = Banca::nova();
    banca.membros_respondem = false;
    banca.falante(1, 10);
    banca.membro(2, 20);
    banca.publicar(2, &[("0", TipoDeFaixa::Voz)]);
    banca.sfu_responde = false;
    banca.esvaziar();
    banca.sala(2, Some(SALA));
    // A sonda passa; a assinatura de 1 (a voz de 2) fica em voo.
    let sfu_de_1 = IdDeSessao::novo("sfu-oferta-1").unwrap();
    while !matches!(
        banca.em_aberto.front(),
        Some((_, Chamada::Assinar { sfu, .. })) if *sfu == sfu_de_1
    ) {
        banca.responder_uma();
    }
    banca.publicar(1, &[("1", TipoDeFaixa::Tela)]);
    banca.responder_uma();
    assert!(
        banca
            .caixa(1)
            .iter()
            .any(|m| matches!(m, ServerMessage::NuvemAssinar { .. })),
        "{:?}",
        banca.caixa(1)
    );
    assert_eq!(
        banca.vezes(1),
        0,
        "nada de vez com a assinatura sem resposta"
    );
    banca.tratar(Evento::Resposta {
        sessao: SessionId(1),
        resposta: "r".into(),
    });
    assert_eq!(banca.vezes(1), 0, "o renegotiate ainda voa");
    while !banca.em_aberto.is_empty() {
        banca.responder_uma();
    }
    assert_eq!(banca.vezes(1), 1);
    let publicacoes: Vec<&String> = banca
        .chamadas
        .iter()
        .filter_map(|c| match c {
            Chamada::Publicar { sfu, oferta, .. } if *sfu == sfu_de_1 => Some(oferta),
            _ => None,
        })
        .collect();
    assert_eq!(publicacoes, ["publicar 1"], "uma vez só");
    assert_eq!(banca.remetentes(1).len(), 1);
}
