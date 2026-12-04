//! **O Premium visto do aparelho** (desenho de hospedagem, nomes e Premium,
//! `docs/superpowers/specs/2026-12-03-hospedagem-nomes-e-premium-design.md`,
//! pedaços B, D e F): a chave geral, a credencial e o que ela dá.
//!
//! - **A chave geral** é o `premium_ligado` do `GET /v1/plano`. Desligada, nada
//!   que é Premium aparece como disponível: a VPS do SEELE fica «em breve» e o
//!   degrau do retransmissor do SEELE nem existe. **A exceção é a concessão
//!   do administrador** (`atual.origem: "concessao"`, o `seele-contas
//!   conceder`): ela vale como a chave ligada **para aquela conta**, porque é
//!   assim que o dono testa o Premium de verdade com ele fechado ao público
//!   (`docs/implantar-contas.md`, «A concessão manual»). O serviço já emite a
//!   credencial a quem tem direito com a chave desligada; quem confere os
//!   direitos continua sendo a assinatura dela.
//! - **A credencial** (`seele_proto::credencial_premium`) é pedida com a
//!   sessão da conta (`POST /v1/credencial`), conferida contra a chave pública
//!   do serviço ([`chave_do_servico`]) e **guardada só na memória**, nunca no
//!   disco. Ela vale uma hora; é pedida de novo quando falta menos de
//!   [`RENOVAR_ANTES`] para vencer, e esquecida quando a sessão muda (sair,
//!   trocar de pessoa, outro aparelho).
//! - **O selo do perfil** (`seele_proto::selo_do_perfil`) é pedido do mesmo
//!   jeito (`POST /v1/selo`), conferido contra a mesma chave e contra a
//!   identidade deste aparelho, e guardado só na memória. Ele vale sete dias;
//!   é pedido de novo quando falta menos de [`RENOVAR_O_SELO_ANTES`], e quem
//!   não tem direito a ele (`403 sem_selo`) só é perguntado de novo depois de
//!   [`PERGUNTAR_DE_NOVO_SEM_SELO`]. Quem o publica nos servidores é a casca.
//! - **Sem conta, sem serviço ou sem chave do serviço**, o Premium é dito
//!   desligado, e nada mais muda: ligar, hospedar e entrar seguem como sempre.

use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use seele_proto::credencial_premium::{self, CredencialPremium, Direitos};
use seele_proto::selo_do_perfil::{SeloDoPerfil, TipoDoSelo};

use super::{Conta, ErroDaConta};

/// **A chave pública do serviço de contas oficial**, em base64url sem `=`
/// (como o `planos.toml` a publica). Vazia até o serviço ter a dele: sem ela,
/// e sem [`VARIAVEL_DA_CHAVE`], nenhuma credencial e nenhum nome é aceito.
pub const CHAVE_DO_SERVICO_OFICIAL: Option<&str> = None;

/// A variável que dá a chave pública do serviço, para quem sobe o próprio
/// serviço de contas (ou testa contra um local): base64url sem `=`, ou os 64
/// caracteres hexadecimais da chave.
pub const VARIAVEL_DA_CHAVE: &str = "SEELE_CHAVE_DO_SERVICO";

/// Quanto antes de vencer a credencial é pedida de novo.
pub const RENOVAR_ANTES: u64 = 10 * 60;

/// Quanto antes de vencer o selo do perfil é pedido de novo: um dia, para um
/// aparelho que fica fechado umas horas não chegar com o selo vencido.
pub const RENOVAR_O_SELO_ANTES: u64 = 24 * 60 * 60;

/// Quanto esperar para perguntar de novo pelo selo quando o serviço disse que
/// não há (sem assinatura própria) ou não respondeu.
pub const PERGUNTAR_DE_NOVO_SEM_SELO: u64 = 30 * 60;

/// A resposta do `POST /v1/selo`.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct RespostaDoSelo {
    /// O transporte `base64url(bytes).base64url(assinatura)`.
    pub selo: String,
}

/// O selo do perfil em vigor: o transporte que vai ao servidor e o que ele
/// diz, já conferido.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeloEmVigor {
    /// O transporte, como o serviço o emitiu: é o que se publica.
    pub transporte: String,
    /// Qual selo.
    pub tipo: TipoDoSelo,
    /// Até quando vale, em segundos Unix.
    pub valido_ate: u64,
}

/// A resposta do `POST /v1/credencial`.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct RespostaDaCredencial {
    /// O transporte `base64url(bytes).base64url(assinatura)`.
    pub credencial: String,
}

/// O que o app lê da resposta do `GET /v1/plano`.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct RespostaDoPlano {
    /// A chave geral. Ausente vale desligada.
    #[serde(default)]
    pub premium_ligado: bool,
    /// O plano atual da conta; só a origem interessa aqui.
    #[serde(default)]
    pub atual: Option<PlanoAtual>,
}

/// O `atual` do `GET /v1/plano`.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct PlanoAtual {
    /// `"cobranca"`, `"concessao"` ou nada (grátis).
    #[serde(default)]
    pub origem: Option<String>,
}

impl RespostaDoPlano {
    /// Se o Premium vale para esta conta: a chave geral ligada, ou a
    /// concessão do administrador (ver o módulo).
    pub(crate) fn vale_para_a_conta(&self) -> bool {
        self.premium_ligado
            || self
                .atual
                .as_ref()
                .and_then(|a| a.origem.as_deref())
                .is_some_and(|origem| origem == "concessao")
    }
}

/// A chave pública do serviço que este aparelho conhece: a da variável, se
/// dada e válida, ou a oficial.
#[must_use]
pub fn chave_do_servico() -> Option<[u8; 32]> {
    std::env::var(VARIAVEL_DA_CHAVE)
        .ok()
        .and_then(|texto| chave_de_texto(&texto))
        .or_else(|| CHAVE_DO_SERVICO_OFICIAL.and_then(chave_de_texto))
}

/// Uma chave pública escrita em base64url sem `=` ou em hexadecimal.
pub(crate) fn chave_de_texto(texto: &str) -> Option<[u8; 32]> {
    let texto = texto.trim();
    if let Ok(chave) = credencial_premium::chave_publica_do_texto(texto) {
        return Some(chave);
    }
    if texto.len() != 64 {
        return None;
    }
    let mut chave = [0_u8; 32];
    for (indice, par) in texto.as_bytes().chunks(2).enumerate() {
        let alto = char::from(*par.first()?).to_digit(16)?;
        let baixo = char::from(*par.get(1)?).to_digit(16)?;
        *chave.get_mut(indice)? = u8::try_from(alto * 16 + baixo).ok()?;
    }
    // A mesma régua da base64url: só uma chave Ed25519 de verdade.
    ed25519_dalek::VerifyingKey::from_bytes(&chave).ok()?;
    Some(chave)
}

/// **O que a tela sabe do Premium**: a chave geral e os direitos da
/// credencial em vigor. Sem credencial, os direitos são zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct EstadoDoPremium {
    /// A chave geral do serviço.
    pub premium_ligado: bool,
    /// Se há uma conta com sessão neste aparelho.
    pub com_conta: bool,
    /// Os direitos da credencial que vale agora.
    pub direitos: Direitos,
}

impl EstadoDoPremium {
    /// Se a VPS do SEELE pode ser pedida: a chave ligada **e** cota.
    #[must_use]
    pub fn pode_hospedar_na_vps(&self) -> bool {
        self.premium_ligado && self.direitos.servidores_na_vps > 0
    }

    /// Se o degrau do retransmissor do SEELE entra na escada das chamadas.
    #[must_use]
    pub fn pode_chamar_pela_vps(&self) -> bool {
        self.premium_ligado && self.direitos.chamadas_pela_vps
    }
}

/// A credencial em vigor, com o que ela dá, pronta para ir num cabeçalho
/// `Authorization: SEELE-Premium <transporte>`.
#[derive(Clone)]
pub struct CredencialEmVigor {
    /// O transporte, como o serviço o emitiu.
    pub transporte: String,
    /// O que ele diz, já conferido.
    pub credencial: CredencialPremium,
}

impl std::fmt::Debug for CredencialEmVigor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // O transporte é uma credencial: não vai a registro nenhum.
        f.debug_struct("CredencialEmVigor")
            .field("direitos", &self.credencial.direitos)
            .field("vale_ate", &self.credencial.vale_ate)
            .finish_non_exhaustive()
    }
}

/// O que fica na memória entre um pedido e outro.
struct Guardado {
    /// A sessão com que foi pedido: outra sessão, outra conta, e tudo some.
    sessao: String,
    premium_ligado: bool,
    credencial: Option<CredencialEmVigor>,
    /// Quando perguntar de novo ao serviço (segundos Unix).
    perguntar_em: u64,
}

/// A memória do Premium de uma [`Conta`]. **Nada daqui vai ao disco.**
#[derive(Default)]
pub(crate) struct NaMemoria {
    guardado: Mutex<Option<Guardado>>,
    /// Um pedido de cada vez: duas telas que perguntam juntas não pedem duas
    /// credenciais.
    vez: tokio::sync::Mutex<()>,
    /// O selo do perfil, com a mesma regra da credencial.
    selo: Mutex<Option<SeloGuardado>>,
    /// Um pedido de selo de cada vez.
    vez_do_selo: tokio::sync::Mutex<()>,
}

/// O selo que fica na memória entre um pedido e outro.
struct SeloGuardado {
    /// A sessão com que foi pedido.
    sessao: String,
    selo: Option<SeloEmVigor>,
    /// Quando perguntar de novo ao serviço (segundos Unix).
    perguntar_em: u64,
}

/// Quanto esperar para perguntar de novo quando não há credencial (sem
/// direito, chave desligada ou serviço fora do ar).
const PERGUNTAR_DE_NOVO_SEM_CREDENCIAL: u64 = 5 * 60;

/// Agora, em segundos Unix.
fn agora() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl Conta {
    /// **O Premium desta conta, agora**: da memória, ou perguntado ao serviço
    /// (o plano e, com a chave ligada, a credencial) quando a memória é de
    /// outra sessão, quando a credencial está para vencer, ou quando já passou
    /// a hora de perguntar de novo.
    ///
    /// Nunca falha: sem conta, sem rede ou sem chave do serviço, o Premium é
    /// desligado.
    pub async fn premium(&self) -> EstadoDoPremium {
        self.premium_com(chave_do_servico(), agora()).await
    }

    /// A credencial em vigor, **só com a chave geral ligada**: o que os
    /// clientes da frota e do retransmissor apresentam.
    pub async fn credencial_premium(&self) -> Option<CredencialEmVigor> {
        let estado = self.premium().await;
        if !estado.premium_ligado {
            return None;
        }
        let guardado = self.premium.guardado.lock().ok()?;
        guardado.as_ref()?.credencial.clone()
    }

    /// [`Self::premium`] com a chave e o relógio dados (os testes).
    pub(crate) async fn premium_com(&self, chave: Option<[u8; 32]>, agora: u64) -> EstadoDoPremium {
        let Ok(sessao) = self.sessao() else {
            self.esquecer_premium();
            return EstadoDoPremium::default();
        };
        let _vez = self.premium.vez.lock().await;
        if let Some(estado) = self.premium_guardado(&sessao, agora) {
            return estado;
        }
        let guardado = self.perguntar_o_premium(&sessao, chave, agora).await;
        let estado = EstadoDoPremium {
            premium_ligado: guardado.premium_ligado,
            com_conta: true,
            direitos: guardado
                .credencial
                .as_ref()
                .map(|c| c.credencial.direitos)
                .unwrap_or_default(),
        };
        if let Ok(mut memoria) = self.premium.guardado.lock() {
            *memoria = Some(guardado);
        }
        estado
    }

    /// O guardado, se é desta sessão e ainda não é hora de perguntar.
    fn premium_guardado(&self, sessao: &str, agora: u64) -> Option<EstadoDoPremium> {
        let memoria = self.premium.guardado.lock().ok()?;
        let guardado = memoria.as_ref()?;
        if guardado.sessao != sessao || agora >= guardado.perguntar_em {
            return None;
        }
        let direitos = guardado
            .credencial
            .as_ref()
            .filter(|c| agora < c.credencial.vale_ate)
            .map(|c| c.credencial.direitos)
            .unwrap_or_default();
        Some(EstadoDoPremium {
            premium_ligado: guardado.premium_ligado,
            com_conta: true,
            direitos,
        })
    }

    /// Pergunta ao serviço: o plano, e a credencial com a chave ligada.
    async fn perguntar_o_premium(
        &self,
        sessao: &str,
        chave: Option<[u8; 32]>,
        agora: u64,
    ) -> Guardado {
        let desligado = Guardado {
            sessao: sessao.to_owned(),
            premium_ligado: false,
            credencial: None,
            perguntar_em: agora.saturating_add(PERGUNTAR_DE_NOVO_SEM_CREDENCIAL),
        };
        let Ok(cliente) = self.cliente() else {
            return desligado;
        };
        let premium_ligado = match cliente.plano(sessao).await {
            Ok(plano) => plano.vale_para_a_conta(),
            Err(erro) => {
                tracing::info!(%erro, "o plano da conta não veio");
                return desligado;
            }
        };
        if !premium_ligado {
            return Guardado {
                premium_ligado,
                ..desligado
            };
        }
        let credencial = match self
            .pedir_a_credencial(&cliente, sessao, chave, agora)
            .await
        {
            Ok(credencial) => Some(credencial),
            Err(erro) => {
                tracing::info!(%erro, "a credencial Premium não veio");
                None
            }
        };
        let perguntar_em = credencial.as_ref().map_or(
            agora.saturating_add(PERGUNTAR_DE_NOVO_SEM_CREDENCIAL),
            |c| {
                c.credencial
                    .vale_ate
                    .saturating_sub(RENOVAR_ANTES)
                    .max(agora.saturating_add(60))
            },
        );
        Guardado {
            sessao: sessao.to_owned(),
            premium_ligado,
            credencial,
            perguntar_em,
        }
    }

    /// `POST /v1/credencial`, conferida: a assinatura do serviço, o relógio e
    /// que ela é **desta** identidade.
    async fn pedir_a_credencial(
        &self,
        cliente: &super::Cliente,
        sessao: &str,
        chave: Option<[u8; 32]>,
        agora: u64,
    ) -> Result<CredencialEmVigor, ErroDaConta> {
        let chave = chave.ok_or_else(|| ErroDaConta::Servico("sem_chave_do_servico".to_owned()))?;
        let resposta = cliente.credencial(sessao).await?;
        let credencial = CredencialPremium::conferir(&resposta.credencial, &chave, agora)
            .map_err(|_| ErroDaConta::Servico("credencial_invalida".to_owned()))?;
        let minha = ed25519_dalek::SigningKey::from_bytes(&self.identidade()?)
            .verifying_key()
            .to_bytes();
        if credencial.conta != minha {
            return Err(ErroDaConta::OutraConta);
        }
        Ok(CredencialEmVigor {
            transporte: resposta.credencial,
            credencial,
        })
    }

    /// Esquece o Premium da memória, o selo junto.
    pub fn esquecer_premium(&self) {
        if let Ok(mut memoria) = self.premium.guardado.lock() {
            *memoria = None;
        }
        if let Ok(mut selo) = self.premium.selo.lock() {
            *selo = None;
        }
    }

    /// **O selo do perfil desta conta, agora**: da memória, ou pedido ao
    /// serviço quando a memória é de outra sessão, quando o selo está para
    /// vencer, ou quando já passou a hora de perguntar de novo.
    ///
    /// Nunca falha: sem conta, sem assinatura própria, sem rede ou sem chave
    /// do serviço, não há selo. Quem decide se ele vai ao perfil (a escolha
    /// «Mostrar o selo no perfil») é a casca.
    pub async fn selo_do_perfil(&self) -> Option<SeloEmVigor> {
        self.selo_do_perfil_com(chave_do_servico(), agora()).await
    }

    /// [`Self::selo_do_perfil`] com a chave e o relógio dados (os testes).
    pub(crate) async fn selo_do_perfil_com(
        &self,
        chave: Option<[u8; 32]>,
        agora: u64,
    ) -> Option<SeloEmVigor> {
        let Ok(sessao) = self.sessao() else {
            self.esquecer_premium();
            return None;
        };
        let _vez = self.premium.vez_do_selo.lock().await;
        let anterior = {
            let memoria = self.premium.selo.lock().ok()?;
            match memoria.as_ref() {
                Some(guardado) if guardado.sessao == sessao => {
                    if agora < guardado.perguntar_em {
                        return guardado.selo.clone().filter(|s| agora < s.valido_ate);
                    }
                    guardado.selo.clone()
                }
                _ => None,
            }
        };
        let guardado = match self.pedir_o_selo(&sessao, chave, agora).await {
            Ok(selo) => SeloGuardado {
                perguntar_em: selo
                    .valido_ate
                    .saturating_sub(RENOVAR_O_SELO_ANTES)
                    .max(agora.saturating_add(60)),
                selo: Some(selo),
                sessao,
            },
            Err(erro) => {
                // «Não há selo» é resposta e apaga o que havia; uma queda do
                // serviço não: o selo que ainda vale continua até vencer.
                let nao_ha = matches!(&erro, ErroDaConta::Servico(codigo) if codigo == "sem_selo");
                tracing::info!(%erro, "o selo do perfil não veio");
                SeloGuardado {
                    selo: if nao_ha {
                        None
                    } else {
                        anterior.filter(|s| agora < s.valido_ate)
                    },
                    perguntar_em: agora.saturating_add(PERGUNTAR_DE_NOVO_SEM_SELO),
                    sessao,
                }
            }
        };
        let selo = guardado.selo.clone();
        if let Ok(mut memoria) = self.premium.selo.lock() {
            *memoria = Some(guardado);
        }
        selo
    }

    /// `POST /v1/selo`, conferido: a assinatura do serviço, o relógio e que
    /// ele é **desta** identidade.
    async fn pedir_o_selo(
        &self,
        sessao: &str,
        chave: Option<[u8; 32]>,
        agora: u64,
    ) -> Result<SeloEmVigor, ErroDaConta> {
        let chave = chave.ok_or_else(|| ErroDaConta::Servico("sem_chave_do_servico".to_owned()))?;
        let resposta = self.cliente()?.selo(sessao).await?;
        let minha = ed25519_dalek::SigningKey::from_bytes(&self.identidade()?)
            .verifying_key()
            .to_bytes();
        let selo =
            SeloDoPerfil::conferir_de(&resposta.selo, &chave, &minha, agora).map_err(|erro| {
                match erro {
                    seele_proto::selo_do_perfil::SeloInvalido::OutraIdentidade => {
                        ErroDaConta::OutraConta
                    }
                    _ => ErroDaConta::Servico("selo_invalido".to_owned()),
                }
            })?;
        Ok(SeloEmVigor {
            transporte: resposta.selo,
            tipo: selo.tipo,
            valido_ate: selo.valido_ate,
        })
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_chave_e_lida_em_base64url_ou_em_hexadecimal() {
        let chave = ed25519_dalek::SigningKey::from_bytes(&[7_u8; 32])
            .verifying_key()
            .to_bytes();
        let texto = credencial_premium::chave_publica_em_texto(&chave);
        let hex: String = chave.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(chave_de_texto(&texto), Some(chave));
        assert_eq!(chave_de_texto(&hex), Some(chave));
        assert_eq!(chave_de_texto(&hex.to_uppercase()), Some(chave));
        assert_eq!(chave_de_texto(&format!("  {texto}\n")), Some(chave));
        assert_eq!(chave_de_texto("curta"), None);
        assert_eq!(chave_de_texto(&"zz".repeat(32)), None);
        assert_eq!(chave_de_texto(""), None);
    }

    #[test]
    fn sem_chave_ou_sem_cota_nada_e_premium() {
        let mut estado = EstadoDoPremium {
            premium_ligado: false,
            com_conta: true,
            direitos: Direitos {
                servidores_na_vps: 2,
                chamadas_pela_vps: true,
                nomes: 2,
            },
        };
        assert!(
            !estado.pode_hospedar_na_vps(),
            "a chave geral desligada manda"
        );
        assert!(
            !estado.pode_chamar_pela_vps(),
            "a chave geral desligada manda"
        );
        estado.premium_ligado = true;
        assert!(estado.pode_hospedar_na_vps());
        assert!(estado.pode_chamar_pela_vps());
        estado.direitos = Direitos::default();
        assert!(!estado.pode_hospedar_na_vps());
        assert!(!estado.pode_chamar_pela_vps());
    }

    /// **A credencial pelo HTTP**, contra um serviço de contas de mentira.
    mod pelo_servico {
        use super::*;
        use crate::conta::servidor_falso::ServidorFalso;
        use crate::conta::{ConfigDaConta, PARAMETROS};
        use ed25519_dalek::SigningKey;

        const AGORA: u64 = 1_800_000_000;

        fn do_servico() -> SigningKey {
            SigningKey::from_bytes(&[5; 32])
        }

        /// Uma conta com sessão, apontando para `url`.
        fn conta(url: &str, sessao: Option<&str>) -> (Conta, tempfile::TempDir) {
            let pasta = tempfile::tempdir().unwrap();
            let estado = serde_json::json!({ "url": url, "sessao": sessao });
            std::fs::write(pasta.path().join(crate::conta::ARQUIVO), estado.to_string()).unwrap();
            let conta = Conta::abrir(ConfigDaConta {
                home: pasta.path().to_owned(),
                pasta_da_identidade: pasta.path().to_owned(),
                url: url.to_owned(),
                aparelho: "teste".to_owned(),
                parametros: PARAMETROS,
            })
            .unwrap();
            (conta, pasta)
        }

        fn minha_chave(conta: &Conta) -> [u8; 32] {
            SigningKey::from_bytes(&conta.identidade().unwrap())
                .verifying_key()
                .to_bytes()
        }

        fn direitos() -> Direitos {
            Direitos {
                servidores_na_vps: 2,
                chamadas_pela_vps: true,
                nomes: 2,
            }
        }

        fn credencial(de: [u8; 32], emitida: u64) -> String {
            let corpo = CredencialPremium::nova(de, direitos(), emitida).emitir(&do_servico());
            serde_json::json!({ "credencial": corpo }).to_string()
        }

        fn quantos(servico: &ServidorFalso, caminho: &str) -> usize {
            servico
                .pedidos()
                .iter()
                .filter(|p| p.caminho == caminho)
                .count()
        }

        #[tokio::test]
        async fn com_a_chave_desligada_nada_e_premium_e_nem_se_pede_a_credencial() {
            let servico = ServidorFalso::subir().await;
            servico.responder(
                "/v1/plano",
                200,
                r#"{"premium_ligado":false,"plano":"gratis"}"#,
            );
            let (conta, _pasta) = conta(&servico.url, Some("s1"));
            servico.responder(
                "/v1/credencial",
                200,
                &credencial(minha_chave(&conta), AGORA),
            );
            let chave = Some(do_servico().verifying_key().to_bytes());
            let estado = conta.premium_com(chave, AGORA).await;
            assert_eq!(
                estado,
                EstadoDoPremium {
                    premium_ligado: false,
                    com_conta: true,
                    direitos: Direitos::default()
                }
            );
            assert_eq!(quantos(&servico, "/v1/credencial"), 0);
            assert!(servico.pedidos().iter().all(|p| p.com_sessao));
        }

        #[tokio::test]
        async fn com_a_chave_desligada_a_concessao_vale_como_ligada_para_a_conta() {
            let servico = ServidorFalso::subir().await;
            servico.responder(
                "/v1/plano",
                200,
                r#"{"premium_ligado":false,"atual":{"plano":"premium","estado":"ativa","origem":"concessao","pela_familia":false}}"#,
            );
            let (conta, _pasta) = conta(&servico.url, Some("s1"));
            servico.responder(
                "/v1/credencial",
                200,
                &credencial(minha_chave(&conta), AGORA),
            );
            let chave = Some(do_servico().verifying_key().to_bytes());
            let estado = conta.premium_com(chave, AGORA).await;
            assert!(estado.premium_ligado);
            assert_eq!(estado.direitos, direitos());
            assert!(estado.pode_hospedar_na_vps() && estado.pode_chamar_pela_vps());
            assert_eq!(quantos(&servico, "/v1/credencial"), 1);
            assert!(conta.credencial_premium().await.is_some());

            // A assinatura paga com a chave desligada (não deveria existir)
            // e o grátis não valem: só a concessão.
            for atual in [
                r#"{"plano":"premium","estado":"ativa","origem":"cobranca"}"#,
                r#"{"plano":"gratis","estado":null,"origem":null}"#,
            ] {
                conta.esquecer_premium();
                servico.responder(
                    "/v1/plano",
                    200,
                    &format!(r#"{{"premium_ligado":false,"atual":{atual}}}"#),
                );
                let estado = conta.premium_com(chave, AGORA).await;
                assert!(!estado.premium_ligado, "{atual}");
                assert_eq!(quantos(&servico, "/v1/credencial"), 1, "{atual}");
            }
        }

        #[tokio::test]
        async fn ligada_a_credencial_fica_na_memoria_e_e_renovada_antes_de_vencer() {
            let servico = ServidorFalso::subir().await;
            servico.responder("/v1/plano", 200, r#"{"premium_ligado":true}"#);
            let (conta, pasta) = conta(&servico.url, Some("s1"));
            servico.responder(
                "/v1/credencial",
                200,
                &credencial(minha_chave(&conta), AGORA),
            );
            let chave = Some(do_servico().verifying_key().to_bytes());

            let estado = conta.premium_com(chave, AGORA).await;
            assert!(estado.premium_ligado);
            assert_eq!(estado.direitos, direitos());
            assert!(estado.pode_hospedar_na_vps() && estado.pode_chamar_pela_vps());
            assert_eq!(quantos(&servico, "/v1/credencial"), 1);

            // Meia hora depois: da memória, sem perguntar.
            assert_eq!(conta.premium_com(chave, AGORA + 1800).await, estado);
            assert_eq!(quantos(&servico, "/v1/credencial"), 1);

            // Faltando menos de RENOVAR_ANTES: pede de novo.
            let perto = AGORA + credencial_premium::VALIDADE - RENOVAR_ANTES + 1;
            servico.responder(
                "/v1/credencial",
                200,
                &credencial(minha_chave(&conta), perto),
            );
            assert_eq!(conta.premium_com(chave, perto).await.direitos, direitos());
            assert_eq!(quantos(&servico, "/v1/credencial"), 2);

            // Nada foi ao disco: o arquivo da conta não tem a credencial.
            let no_disco =
                std::fs::read_to_string(pasta.path().join(crate::conta::ARQUIVO)).unwrap();
            assert!(!no_disco.contains("credencial"), "{no_disco}");
        }

        #[tokio::test]
        async fn a_credencial_que_nao_confere_nao_da_direito() {
            let servico = ServidorFalso::subir().await;
            servico.responder("/v1/plano", 200, r#"{"premium_ligado":true}"#);
            let (conta, _pasta) = conta(&servico.url, Some("s1"));
            let chave = do_servico().verifying_key().to_bytes();
            // De outra conta.
            servico.responder("/v1/credencial", 200, &credencial([1; 32], AGORA));
            let estado = conta.premium_com(Some(chave), AGORA).await;
            assert!(estado.premium_ligado);
            assert_eq!(estado.direitos, Direitos::default());
            // Assinada por outra chave.
            conta.esquecer_premium();
            let outra = SigningKey::from_bytes(&[6; 32]).verifying_key().to_bytes();
            servico.responder(
                "/v1/credencial",
                200,
                &credencial(minha_chave(&conta), AGORA),
            );
            assert_eq!(
                conta.premium_com(Some(outra), AGORA).await.direitos,
                Direitos::default()
            );
            // Vencida.
            conta.esquecer_premium();
            servico.responder(
                "/v1/credencial",
                200,
                &credencial(
                    minha_chave(&conta),
                    AGORA - 2 * credencial_premium::VALIDADE,
                ),
            );
            assert_eq!(
                conta.premium_com(Some(chave), AGORA).await.direitos,
                Direitos::default()
            );
            // Sem direito (403).
            conta.esquecer_premium();
            servico.responder("/v1/credencial", 403, r#"{"erro":"sem_direito"}"#);
            assert_eq!(
                conta.premium_com(Some(chave), AGORA).await.direitos,
                Direitos::default()
            );
            // Sem a chave do serviço, nem se pede.
            conta.esquecer_premium();
            let antes = quantos(&servico, "/v1/credencial");
            assert_eq!(
                conta.premium_com(None, AGORA).await.direitos,
                Direitos::default()
            );
            assert_eq!(quantos(&servico, "/v1/credencial"), antes);
        }

        #[tokio::test]
        async fn sem_sessao_ou_sem_servico_o_premium_e_desligado() {
            let servico = ServidorFalso::subir().await;
            let (sem_sessao, _p1) = conta(&servico.url, None);
            assert_eq!(
                sem_sessao.premium_com(None, AGORA).await,
                EstadoDoPremium::default()
            );
            assert!(servico.pedidos().is_empty());
            let ouvinte = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let fechado = format!("http://{}", ouvinte.local_addr().unwrap());
            drop(ouvinte);
            let (fora, _p2) = conta(&fechado, Some("s1"));
            let estado = fora.premium_com(None, AGORA).await;
            assert!(!estado.premium_ligado);
            assert!(estado.com_conta);
        }

        #[tokio::test]
        async fn outra_sessao_esquece_o_que_havia() {
            let servico = ServidorFalso::subir().await;
            servico.responder("/v1/plano", 200, r#"{"premium_ligado":true}"#);
            let (conta, _pasta) = conta(&servico.url, Some("s1"));
            servico.responder(
                "/v1/credencial",
                200,
                &credencial(minha_chave(&conta), AGORA),
            );
            let chave = Some(do_servico().verifying_key().to_bytes());
            conta.premium_com(chave, AGORA).await;
            conta
                .mudar(|disco| disco.sessao = Some("s2".to_owned()))
                .unwrap();
            conta.premium_com(chave, AGORA + 10).await;
            assert_eq!(
                quantos(&servico, "/v1/credencial"),
                2,
                "outra sessão pergunta de novo"
            );
            conta.mudar(|disco| disco.sessao = None).unwrap();
            assert_eq!(
                conta.premium_com(chave, AGORA + 20).await,
                EstadoDoPremium::default()
            );
            assert!(conta.premium.guardado.lock().unwrap().is_none());
        }

        fn selo(de: &[u8; 32], tipo: TipoDoSelo, emitido: u64) -> String {
            let corpo = SeloDoPerfil::novo(de, tipo, emitido).emitir(&do_servico());
            serde_json::json!({ "selo": corpo }).to_string()
        }

        #[tokio::test]
        async fn o_selo_e_pedido_conferido_guardado_e_renovado_antes_de_vencer() {
            let servico = ServidorFalso::subir().await;
            let (conta, _pasta) = conta(&servico.url, Some("s1"));
            let minha = minha_chave(&conta);
            servico.responder("/v1/selo", 200, &selo(&minha, TipoDoSelo::Premium, AGORA));
            let chave = Some(do_servico().verifying_key().to_bytes());

            let em_vigor = conta.selo_do_perfil_com(chave, AGORA).await.unwrap();
            assert_eq!(em_vigor.tipo, TipoDoSelo::Premium);
            assert_eq!(
                em_vigor.valido_ate,
                AGORA + seele_proto::selo_do_perfil::VALIDADE
            );
            // Da memória: nada vai à rede.
            let depois = AGORA + 3600;
            assert_eq!(
                conta.selo_do_perfil_com(chave, depois).await,
                Some(em_vigor.clone())
            );
            assert_eq!(quantos(&servico, "/v1/selo"), 1);
            assert!(servico.pedidos().iter().all(|p| p.com_sessao));

            // Faltando menos de um dia: pede de novo, e a marca beta chegou.
            let perto = em_vigor.valido_ate - RENOVAR_O_SELO_ANTES + 1;
            servico.responder(
                "/v1/selo",
                200,
                &selo(&minha, TipoDoSelo::PremiumBeta, perto),
            );
            let novo = conta.selo_do_perfil_com(chave, perto).await.unwrap();
            assert_eq!(novo.tipo, TipoDoSelo::PremiumBeta);
            assert_ne!(novo.transporte, em_vigor.transporte);
            assert_eq!(quantos(&servico, "/v1/selo"), 2);
        }

        #[tokio::test]
        async fn sem_assinatura_nao_ha_selo_e_so_se_pergunta_de_novo_depois() {
            let servico = ServidorFalso::subir().await;
            servico.responder("/v1/selo", 403, r#"{"erro":"sem_selo"}"#);
            let (conta, _pasta) = conta(&servico.url, Some("s1"));
            let chave = Some(do_servico().verifying_key().to_bytes());
            assert_eq!(conta.selo_do_perfil_com(chave, AGORA).await, None);
            assert_eq!(conta.selo_do_perfil_com(chave, AGORA + 60).await, None);
            assert_eq!(quantos(&servico, "/v1/selo"), 1);

            // Assinou: na próxima pergunta, o selo vem.
            let minha = minha_chave(&conta);
            let mais_tarde = AGORA + PERGUNTAR_DE_NOVO_SEM_SELO;
            servico.responder(
                "/v1/selo",
                200,
                &selo(&minha, TipoDoSelo::Premium, mais_tarde),
            );
            assert!(conta.selo_do_perfil_com(chave, mais_tarde).await.is_some());

            // Cancelou: o «não há» apaga o selo que havia.
            let renovar = mais_tarde + seele_proto::selo_do_perfil::VALIDADE - RENOVAR_O_SELO_ANTES;
            servico.responder("/v1/selo", 403, r#"{"erro":"sem_selo"}"#);
            assert_eq!(conta.selo_do_perfil_com(chave, renovar).await, None);
        }

        #[tokio::test]
        async fn um_selo_de_outra_identidade_ou_de_outra_chave_e_recusado() {
            let servico = ServidorFalso::subir().await;
            let (conta, _pasta) = conta(&servico.url, Some("s1"));
            let chave = Some(do_servico().verifying_key().to_bytes());
            let outra = SigningKey::from_bytes(&[42; 32]).verifying_key().to_bytes();
            servico.responder("/v1/selo", 200, &selo(&outra, TipoDoSelo::Premium, AGORA));
            assert_eq!(conta.selo_do_perfil_com(chave, AGORA).await, None);

            conta.esquecer_premium();
            let falso = SeloDoPerfil::novo(&minha_chave(&conta), TipoDoSelo::Premium, AGORA)
                .emitir(&SigningKey::from_bytes(&[43; 32]));
            servico.responder(
                "/v1/selo",
                200,
                &serde_json::json!({ "selo": falso }).to_string(),
            );
            assert_eq!(conta.selo_do_perfil_com(chave, AGORA).await, None);

            // Sem a chave do serviço, nem se pergunta.
            conta.esquecer_premium();
            assert_eq!(conta.selo_do_perfil_com(None, AGORA).await, None);
            assert_eq!(quantos(&servico, "/v1/selo"), 2);
        }

        #[tokio::test]
        async fn uma_queda_do_servico_mantem_o_selo_que_ainda_vale_e_sem_sessao_nao_ha() {
            let servico = ServidorFalso::subir().await;
            let (sem_sessao, _outra) = conta(&servico.url, None);
            let (conta, _pasta) = conta(&servico.url, Some("s1"));
            let minha = minha_chave(&conta);
            servico.responder("/v1/selo", 200, &selo(&minha, TipoDoSelo::Premium, AGORA));
            let chave = Some(do_servico().verifying_key().to_bytes());
            let em_vigor = conta.selo_do_perfil_com(chave, AGORA).await.unwrap();

            let perto = em_vigor.valido_ate - RENOVAR_O_SELO_ANTES;
            servico.responder("/v1/selo", 500, r#"{"erro":"interno"}"#);
            assert_eq!(
                conta.selo_do_perfil_com(chave, perto).await,
                Some(em_vigor.clone())
            );
            // Vencido, some.
            assert_eq!(
                conta.selo_do_perfil_com(chave, em_vigor.valido_ate).await,
                None
            );

            assert_eq!(sem_sessao.selo_do_perfil_com(chave, AGORA).await, None);
        }
    }
}
