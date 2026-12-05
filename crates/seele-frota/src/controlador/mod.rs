//! **O controlador da frota** (`seele-frota`): roda na VPS do SEELE, ao lado
//! do serviço de contas.
//!
//! # O pedido
//!
//! Quem tem a `CredencialPremium` (emitida pelas contas, conferida aqui com a
//! chave pública do serviço) pede um servidor ([`Controlador::pedir`]). Com a
//! frota **desligada** (o padrão), a resposta é `403 frota_desligada`. Ligada:
//!
//! 1. a credencial tem de valer e ter `servidores_na_vps > 0`, e a conta tem de
//!    estar abaixo da cota (os servidores dela que não estão apagados);
//! 2. o servidor nasce no host de menor carga com folga ([`escolha`]: tráfego,
//!    servidores e **disco pelo pior caso**), com o teto de anexos do plano
//!    ([`planos`]), que o agente grava com `seeled anexos` antes da primeira
//!    subida; o convite de dono volta **só** na resposta a quem pediu;
//! 3. sem folga, o controlador pede um host novo à Vultr (um de cada vez, e
//!    nunca além de [`ConfigDoControlador::hosts_no_maximo`]) e responde
//!    `criando`; o [`Controlador::passo`] coloca o servidor quando o host
//!    registrar, e quem pediu busca o convite em
//!    [`Controlador::consultar`]. No máximo de hosts, o servidor espera na
//!    fila (`criando`) até abrir lugar. E se ele não coube nem num host
//!    **vazio**, um host novo do mesmo plano também não caberia: o
//!    controlador diz isso no registro e não pede host.
//!
//! O pedido leva também a **linha** de servidor (só a do pacote,
//! [`ConfigDoControlador::linha_do_pacote`], é aceita: um host roda um
//! `seeled` só) e **quem pode entrar** ([`PortaDoServidor`]: o portão, o
//! padrão, ou a senha, que chega já como hash Argon2id calculado no app). O
//! agente aplica o modo no banco do servidor antes da primeira subida; o hash
//! fica no banco do controlador só até o servidor nascer.
//!
//! O convite fica no banco do controlador só até ser entregue, ou por 24 h,
//! o que vier antes. O SEELE não guarda a chave do grupo: o servidor é cego.
//!
//! # O passo
//!
//! A cada [`INTERVALO_DO_PASSO`], [`Controlador::passo`]:
//!
//! - registra os hosts que nasceram (a prova da ficha, [`crate::tls`]) e
//!   devolve à Vultr os que não registraram em
//!   [`ConfigDoControlador::prazo_do_registro`];
//! - lê a carga dos hosts e devolve à Vultr o host vazio há mais de
//!   [`ConfigDoControlador::dias_para_devolver`] dias;
//! - coloca os servidores que esperam host;
//! - aplica a **carência** pelo que as contas dizem: sem ninguém bancando há
//!   [`ConfigDoControlador::carencia_dias`], o servidor **dorme** (os dados
//!   ficam, e o grupo pode levar a cópia cifrada para casa); depois de outra
//!   carência dormindo, é **apagado**. Se alguém volta a bancar, ele acorda;
//! - entrega ao agente a aparência que o dono assinou no painel, depois de
//!   conferir que a assinatura é do titular do servidor ([`crate::aparencia`]);
//! - aplica o **uso justo de tráfego**: o servidor que passou da franquia do
//!   mês do plano dele (`trafego_por_servidor_bytes`, gravada no pedido)
//!   ganha o teto da tela, 720p a 30 ([`crate::ordens::Ordem::TetoDaTela`]),
//!   a não ser que o titular seja beta tester (`titular_beta`, das contas); e
//!   o perde quando o mês vira (o agente zera o tráfego), quando o titular
//!   vira beta ou quando a franquia deixa de ser passada. Sem resposta das
//!   contas, nada muda naquele passo;
//! - leva às contas a **aparência real** de cada servidor (o nome e as
//!   imagens que o agente leu do `seeled`, 2.0.5), quando ela muda: é o que o
//!   painel mostra, e o que diz se a ordem do painel foi aplicada;
//! - grava nas contas o que mudou e ainda não foi gravado.

pub mod adocao;
pub mod api;
pub mod banco;
pub mod escolha;
pub mod planos;

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::ops::RangeInclusive;
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use seele_proto::credencial_premium::CredencialPremium;
use serde::Serialize;
use sha2::{Digest as _, Sha256};

use crate::cliente_do_agente::{ClienteDoAgente, ErroDoAgente};
use crate::cloud_init::{self, ParaOCloudInit};
use crate::contas::{BancadoPor, ClienteDasContas, EstadoNaConta, Gravacao};
use crate::ordens::{IdDoServidor, Ordem, PortaDoServidor, RespostaDoAgente};
use crate::tls::{self, Alfinete, Identidade};
use crate::vultr::{ClienteDaVultr, PedidoDeInstancia, ETIQUETA_DA_FROTA};
use banco::{Banco, EstadoDoHost, Servidor};
use escolha::{Candidato, Tetos};
use planos::PlanosDaFrota;

/// De quanto em quanto tempo o [`Controlador::passo`] roda.
pub const INTERVALO_DO_PASSO: Duration = Duration::from_secs(30);

/// Por quanto tempo o convite de dono fica guardado esperando quem pediu.
pub const GUARDA_DO_CONVITE: u64 = 24 * 60 * 60;

/// O intervalo mínimo entre dois pedidos da mesma conta.
pub const INTERVALO_ENTRE_PEDIDOS: u64 = 30;

const DIA: u64 = 24 * 60 * 60;

/// Como o controlador sobe.
#[derive(Debug, Clone)]
pub struct ConfigDoControlador {
    /// A chave geral. Desligada (o padrão), o controlador sobe, responde ao
    /// estado e recusa criar.
    pub frota_ligada: bool,
    /// A chave pública do serviço de contas, que assina as credenciais.
    pub chave_do_servico: [u8; 32],
    /// Os tetos por host.
    pub tetos: Tetos,
    /// O teto de anexos de cada servidor, pelo plano (`--planos`).
    pub planos: PlanosDaFrota,
    /// O que se reserva por servidor além dos anexos, no pior caso: o banco,
    /// os perfis e os mods (que não têm teto total, ADR 0048).
    pub reserva_por_servidor: u64,
    /// Depois de quantos dias vazio um host é devolvido.
    pub dias_para_devolver: u64,
    /// A carência, em dias: sem ninguém bancando, dorme depois disso; e é
    /// apagado depois de outro tanto dormindo.
    pub carencia_dias: u64,
    /// O maior número de hosts da frota (a trava de custo).
    pub hosts_no_maximo: u32,
    /// Quanto tempo um host pedido tem para nascer e registrar, em segundos.
    pub prazo_do_registro: u64,
    /// A região da Vultr.
    pub regiao: String,
    /// O plano da Vultr.
    pub plano: String,
    /// O sistema (`os_id`) da Vultr.
    pub os_id: u32,
    /// A porta TCP do agente nos hosts.
    pub porta_do_agente: u16,
    /// A faixa UDP dos servidores nos hosts.
    pub portas: RangeInclusive<u16>,
    /// O IP de onde o controlador fala com os agentes (o firewall dos hosts).
    pub ip_do_controlador: Option<IpAddr>,
    /// O pacote com `seeled` e `seele-frota-agente`.
    pub url_do_pacote: String,
    /// O SHA-256 do pacote.
    pub sha256_do_pacote: String,
    /// A linha de servidor do `seeled` do pacote (`--pacote-linha`), a única
    /// que a frota hospeda hoje: um host roda um `seeled` só. O padrão é a
    /// linha do servidor com que este controlador foi compilado.
    pub linha_do_pacote: String,
}

/// A linha de servidor desta compilação (`2.0` → `2`, `0.15` → `0.15`), o
/// padrão de [`ConfigDoControlador::linha_do_pacote`].
#[must_use]
pub fn linha_desta_compilacao() -> String {
    let versao = seele_proto::version::VERSAO_DO_SERVIDOR;
    match versao.split_once('.') {
        Some(("0", menor)) => format!("0.{}", menor.split('.').next().unwrap_or(menor)),
        Some((maior, _)) => maior.to_owned(),
        None => versao.to_owned(),
    }
}

impl ConfigDoControlador {
    /// Os padrões, desligada: São Paulo, `vhp-1c-2gb` (High Performance,
    /// 1 vCPU, 2 GB, 50 GB NVMe), Debian 12, 20 servidores e 1,5 TB por host,
    /// 8 GiB de folga no disco, 1,5 GiB de reserva por servidor além dos
    /// anexos (o teto de anexos sem `--planos` é o do Premium, 5 GiB),
    /// devolver depois de 3 dias vazio, carência de 7 dias, no máximo 5
    /// hosts. Num host de 50 GB o disco limita antes dos 20 servidores: ver
    /// a conta no desenho.
    #[must_use]
    pub fn nova(chave_do_servico: [u8; 32]) -> Self {
        Self {
            frota_ligada: false,
            chave_do_servico,
            tetos: Tetos {
                servidores_por_host: 20,
                banda_do_mes_por_host: 1_500_000_000_000,
                folga_do_disco: 8 << 30,
            },
            planos: PlanosDaFrota::default(),
            reserva_por_servidor: 3 << 29,
            dias_para_devolver: 3,
            carencia_dias: 7,
            hosts_no_maximo: 5,
            prazo_do_registro: 30 * 60,
            regiao: "sao".into(),
            plano: "vhp-1c-2gb".into(),
            os_id: 2136,
            porta_do_agente: crate::agente::PORTA_DO_AGENTE,
            portas: crate::agente::FAIXA_PADRAO,
            ip_do_controlador: None,
            url_do_pacote: String::new(),
            sha256_do_pacote: String::new(),
            linha_do_pacote: linha_desta_compilacao(),
        }
    }
}

/// Uma recusa a quem pediu: o status e o código do `{"erro"}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recusa {
    /// O status HTTP.
    pub status: u16,
    /// O código.
    pub codigo: &'static str,
}

impl Recusa {
    const fn nova(status: u16, codigo: &'static str) -> Self {
        Self { status, codigo }
    }
}

const DESLIGADA: Recusa = Recusa::nova(403, "frota_desligada");
const CREDENCIAL_INVALIDA: Recusa = Recusa::nova(401, "credencial_invalida");
const SEM_DIREITO: Recusa = Recusa::nova(403, "sem_direito");
const SEM_COTA: Recusa = Recusa::nova(403, "sem_cota");
const DEVAGAR: Recusa = Recusa::nova(429, "devagar");
const NAO_EXISTE: Recusa = Recusa::nova(404, "servidor_nao_existe");
const INTERNO: Recusa = Recusa::nova(500, "interno");
/// A linha pedida não é a que a frota hospeda (nem forma de linha).
const LINHA_INDISPONIVEL: Recusa = Recusa::nova(422, "linha_indisponivel");
/// O modo de entrar pedido não existe, ou o hash da senha não serve.
const PORTA_INVALIDA: Recusa = Recusa::nova(422, "porta_invalida");

/// Um servidor, como quem pediu o vê.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VistaDoServidor {
    /// O identificador.
    pub id: IdDoServidor,
    /// O nome que a pessoa deu.
    pub nome: String,
    /// `criando`, `no_ar`, `dormindo`, `apagado`.
    pub estado: EstadoNaConta,
    /// O código do servidor (ADR 0069).
    pub codigo: Option<String>,
    /// O convite de dono: vem **uma vez**, e some do controlador.
    pub convite_de_dono: Option<String>,
}

/// O que o passo fez (para o registro e para os testes).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Relatorio {
    /// Uma linha por ação, sem segredo nenhum.
    pub acoes: Vec<String>,
}

/// O relógio, em segundos UNIX. Trocável nos testes da carência.
pub type Relogio = Arc<dyn Fn() -> u64 + Send + Sync>;

fn relogio_do_sistema() -> Relogio {
    Arc::new(|| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or_default()
    })
}

/// O controlador.
pub struct Controlador {
    config: ConfigDoControlador,
    banco: Mutex<Banco>,
    identidade: Identidade,
    vultr: Option<ClienteDaVultr>,
    contas: Option<ClienteDasContas>,
    colocacao: tokio::sync::Mutex<()>,
    ultimo_pedido: Mutex<HashMap<String, u64>>,
    porta_do_agente: AtomicU16,
    relogio: Relogio,
}

impl std::fmt::Debug for Controlador {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Controlador")
            .field("frota_ligada", &self.config.frota_ligada)
            .field("identidade", &self.identidade)
            .field("vultr", &self.vultr)
            .finish_non_exhaustive()
    }
}

fn falhou<E: std::fmt::Display>(onde: &str) -> impl FnOnce(E) -> Recusa + '_ {
    move |erro| {
        eprintln!("seele-frota: {onde}: {erro}");
        INTERNO
    }
}

impl Controlador {
    /// O controlador. Sem a Vultr (`None`), ele não pede host novo; sem as
    /// contas, não grava nem aplica a carência.
    #[must_use]
    pub fn novo(
        config: ConfigDoControlador,
        banco: Banco,
        identidade: Identidade,
        vultr: Option<ClienteDaVultr>,
        contas: Option<ClienteDasContas>,
    ) -> Self {
        Self {
            porta_do_agente: AtomicU16::new(config.porta_do_agente),
            config,
            banco: Mutex::new(banco),
            identidade,
            vultr,
            contas,
            colocacao: tokio::sync::Mutex::new(()),
            ultimo_pedido: Mutex::new(HashMap::new()),
            relogio: relogio_do_sistema(),
        }
    }

    /// O mesmo controlador com outro relógio (os testes da carência).
    #[must_use]
    pub fn com_relogio(mut self, relogio: Relogio) -> Self {
        self.relogio = relogio;
        self
    }

    /// A porta do agente que vai no cloud-init dos próximos hosts.
    pub fn usar_porta_do_agente(&self, porta: u16) {
        self.porta_do_agente.store(porta, Ordering::Relaxed);
    }

    /// Adota um host que já existe ([`adocao`]), no banco deste controlador.
    ///
    /// # Errors
    ///
    /// A frase da [`adocao::adotar`].
    pub fn adotar(&self, a: &adocao::Adocao) -> Result<adocao::Adotado, String> {
        adocao::adotar(&self.banco(), self.alfinete(), a, self.agora())
    }

    /// O alfinete do certificado do controlador.
    #[must_use]
    pub fn alfinete(&self) -> Alfinete {
        self.identidade.alfinete()
    }

    fn agora(&self) -> u64 {
        (self.relogio)()
    }

    fn banco(&self) -> MutexGuard<'_, Banco> {
        self.banco.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// O servidor como está no banco do controlador, para os testes de
    /// ponta a ponta conferirem o que ficou guardado (o hash da senha).
    #[cfg(any(test, feature = "de-mentira"))]
    #[must_use]
    pub fn servidor_no_banco(&self, id: &IdDoServidor) -> Option<Servidor> {
        self.banco().servidor(id).ok().flatten()
    }

    fn conferir(&self, credencial: &str) -> Result<CredencialPremium, Recusa> {
        CredencialPremium::conferir(
            credencial.trim(),
            &self.config.chave_do_servico,
            self.agora(),
        )
        .map_err(|_| CREDENCIAL_INVALIDA)
    }

    /// O estado público: a chave geral e os números da frota, sem conta
    /// nenhuma.
    ///
    /// # Errors
    ///
    /// O banco não respondeu.
    pub fn estado(&self) -> Result<serde_json::Value, Recusa> {
        let b = self.banco();
        let hosts = b.hosts().map_err(falhou("estado"))?;
        let servidores = b.servidores(None).map_err(falhou("estado"))?;
        Ok(serde_json::json!({
            "frota_ligada": self.config.frota_ligada,
            "hosts": hosts.iter().filter(|h| h.estado == EstadoDoHost::NoAr).count(),
            "hosts_pedidos": hosts.iter().filter(|h| h.estado == EstadoDoHost::Pedido).count(),
            "servidores": servidores.iter().filter(|s| s.estado != EstadoNaConta::Apagado).count(),
        }))
    }

    /// As linhas de servidor que a frota hospeda agora (`GET /v1/linhas`):
    /// hoje, só a do pacote.
    #[must_use]
    pub fn linhas(&self) -> Vec<String> {
        vec![self.config.linha_do_pacote.clone()]
    }

    /// Pede um servidor na linha do pacote, no portão: [`Self::pedir_com`]
    /// sem os campos novos, como pede um app de antes deles.
    ///
    /// # Errors
    ///
    /// As de [`Self::pedir_com`].
    pub async fn pedir(&self, credencial: &str, nome: &str) -> Result<VistaDoServidor, Recusa> {
        self.pedir_com(credencial, nome, None, &PortaDoServidor::Portao)
            .await
    }

    /// Pede um servidor. Ver o módulo.
    ///
    /// `linha` `None` é a do pacote; `porta` é quem pode entrar (o hash da
    /// senha, já conferido na forma, fica no banco só até ele nascer).
    ///
    /// # Errors
    ///
    /// A [`Recusa`]: `frota_desligada`, `credencial_invalida`, `sem_direito`,
    /// `linha_indisponivel`, `sem_cota`, `devagar`.
    pub async fn pedir_com(
        &self,
        credencial: &str,
        nome: &str,
        linha: Option<&str>,
        porta: &PortaDoServidor,
    ) -> Result<VistaDoServidor, Recusa> {
        if !self.config.frota_ligada {
            return Err(DESLIGADA);
        }
        let c = self.conferir(credencial)?;
        if c.direitos.servidores_na_vps == 0 {
            return Err(SEM_DIREITO);
        }
        // Antes do «devagar»: um pedido que não pode ser atendido não gasta a
        // vez de quem pediu.
        let linha = linha.unwrap_or(&self.config.linha_do_pacote);
        if linha != self.config.linha_do_pacote {
            return Err(LINHA_INDISPONIVEL);
        }
        let conta = tls::hex(&c.conta);
        let agora = self.agora();
        {
            let mut ultimos = self.ultimo_pedido.lock().unwrap_or_else(|e| e.into_inner());
            if ultimos
                .get(&conta)
                .is_some_and(|t| agora < t.saturating_add(INTERVALO_ENTRE_PEDIDOS))
            {
                return Err(DEVAGAR);
            }
            ultimos.retain(|_, t| agora < t.saturating_add(INTERVALO_ENTRE_PEDIDOS));
            ultimos.insert(conta.clone(), agora);
        }
        let nome = nome_limpo(nome);
        let (anexos, do_plano) = self.config.planos.anexos_de(&c.direitos);
        let trafego = self.config.planos.trafego_de(&c.direitos);
        if !do_plano {
            eprintln!(
                "seele-frota: os direitos da credencial não casam com plano nenhum do --planos; \
                 o servidor nasce com o teto de anexos padrão"
            );
        }
        let id = IdDoServidor::sortear().map_err(falhou("sortear o id"))?;
        {
            // A cota e a anotação de uma vez só, com o banco na mão: dois
            // pedidos juntos não passam os dois.
            let b = self.banco();
            if b.na_cota(&conta).map_err(falhou("cota"))? >= u32::from(c.direitos.servidores_na_vps)
            {
                return Err(SEM_COTA);
            }
            b.novo_servidor(
                &id,
                &conta,
                &nome,
                anexos,
                trafego,
                agora,
                Some(linha),
                porta,
            )
            .map_err(falhou("anotar o servidor"))?;
        }
        self.gravar_nas_contas(&id).await;
        let mut relatorio = Relatorio::default();
        self.colocar(&id, &mut relatorio).await;
        for acao in &relatorio.acoes {
            eprintln!("seele-frota: {acao}");
        }
        self.entregar(&id)
    }

    /// Um servidor de quem pede, com o convite de dono se ele ainda está
    /// guardado (e então ele some).
    ///
    /// # Errors
    ///
    /// `credencial_invalida`, ou `servidor_nao_existe` (que é também a
    /// resposta para o servidor de outra conta).
    pub fn consultar(&self, credencial: &str, id: &str) -> Result<VistaDoServidor, Recusa> {
        let c = self.conferir(credencial)?;
        let id = IdDoServidor::novo(id).ok_or(NAO_EXISTE)?;
        let servidor = self.banco().servidor(&id).map_err(falhou("consultar"))?;
        match servidor {
            Some(s) if s.conta == tls::hex(&c.conta) => self.entregar(&id),
            _ => Err(NAO_EXISTE),
        }
    }

    /// Os servidores de quem pede, sem os convites.
    ///
    /// # Errors
    ///
    /// `credencial_invalida`.
    pub fn listar(&self, credencial: &str) -> Result<Vec<VistaDoServidor>, Recusa> {
        let c = self.conferir(credencial)?;
        let lista = self
            .banco()
            .servidores(Some(&tls::hex(&c.conta)))
            .map_err(falhou("listar"))?;
        Ok(lista
            .into_iter()
            .map(|s| VistaDoServidor {
                id: s.id,
                nome: s.nome,
                estado: s.estado,
                codigo: s.codigo,
                convite_de_dono: None,
            })
            .collect())
    }

    fn entregar(&self, id: &IdDoServidor) -> Result<VistaDoServidor, Recusa> {
        let b = self.banco();
        let s = b
            .servidor(id)
            .map_err(falhou("entregar"))?
            .ok_or(NAO_EXISTE)?;
        let convite = s
            .convite
            .clone()
            .filter(|_| s.convite_ate.is_some_and(|ate| self.agora() < ate));
        if s.convite.is_some() {
            b.tirar_convite(id).map_err(falhou("tirar o convite"))?;
        }
        Ok(VistaDoServidor {
            id: s.id,
            nome: s.nome,
            estado: s.estado,
            codigo: s.codigo,
            convite_de_dono: convite,
        })
    }

    fn agente(&self, host: &banco::Host) -> Option<ClienteDoAgente> {
        let ip: IpAddr = host.ip.as_deref()?.parse().ok()?;
        let alfinete = Alfinete::do_hex(host.alfinete.as_deref()?)?;
        ClienteDoAgente::fixado(
            &self.identidade,
            SocketAddr::new(ip, host.porta_do_agente),
            alfinete,
        )
        .ok()
    }

    fn agente_do_servidor(&self, s: &Servidor) -> Option<ClienteDoAgente> {
        let host = self.banco().host(s.host.as_deref()?).ok()??;
        self.agente(&host)
    }

    /// O teto de anexos de um servidor (o padrão, para um anotado sem teto).
    fn anexos_de(&self, s: &Servidor) -> u64 {
        if s.anexos_teto > 0 {
            s.anexos_teto
        } else {
            planos::ANEXOS_PADRAO
        }
    }

    /// O pior caso de disco de um servidor: o teto de anexos mais a reserva.
    fn pior_caso(&self, s: &Servidor) -> u64 {
        self.anexos_de(s)
            .saturating_add(self.config.reserva_por_servidor)
    }

    /// Põe o servidor num host, se algum tem folga; senão, pede um host novo.
    async fn colocar(&self, id: &IdDoServidor, relatorio: &mut Relatorio) {
        let _vez = self.colocacao.lock().await;
        let (servidor, escolhido) = {
            let b = self.banco();
            let Ok(Some(servidor)) = b.servidor(id) else {
                return;
            };
            if servidor.estado != EstadoNaConta::Criando || servidor.host.is_some() {
                return;
            }
            let hosts = b.hosts().unwrap_or_default();
            let candidatos: Vec<Candidato> = hosts
                .iter()
                .filter(|h| h.estado == EstadoDoHost::NoAr)
                .map(|h| Candidato {
                    id: h.id.clone(),
                    servidores: b
                        .ocupacao(&h.id)
                        .unwrap_or(u32::MAX)
                        .max(h.servidores_no_agente),
                    banda_do_mes: h.banda_do_mes,
                    cpu_por_mil: h.cpu_por_mil,
                    disco: h.disco,
                    comprometido: b
                        .comprometido(
                            &h.id,
                            planos::ANEXOS_PADRAO,
                            self.config.reserva_por_servidor,
                        )
                        .unwrap_or(u64::MAX),
                })
                .collect();
            let pior_caso = self.pior_caso(&servidor);
            let escolhido = escolha::escolher(&candidatos, &self.config.tetos, pior_caso)
                .and_then(|c| hosts.iter().find(|h| h.id == c.id).cloned());
            if escolhido.is_none() {
                // Um host vazio, medido, onde ele não coube: um host novo do
                // mesmo plano seria igual. Pedir só gastaria dinheiro (e o
                // vazio volta para a Vultr em `dias_para_devolver`).
                if let Some(vazio) = candidatos
                    .iter()
                    .find(|c| c.comprometido == 0 && c.disco.total > 0)
                {
                    relatorio.acoes.push(format!(
                        "servidor {id}: o pior caso ({} MiB) não cabe nem no host vazio {} \
                         ({} MiB livres, {} MiB de folga); nenhum host novo do mesmo plano",
                        pior_caso >> 20,
                        vazio.id,
                        vazio.disco.livre >> 20,
                        self.config.tetos.folga_do_disco >> 20,
                    ));
                    return;
                }
            }
            (servidor, escolhido)
        };
        let Some(host) = escolhido else {
            self.talvez_pedir_host(relatorio).await;
            return;
        };
        let (Some(agente), Some(ip)) = (
            self.agente(&host),
            host.ip.as_deref().and_then(|i| i.parse::<IpAddr>().ok()),
        ) else {
            return;
        };
        let porta = servidor.porta_de_entrar().unwrap_or_else(|| {
            relatorio.acoes.push(format!(
                "servidor {id}: pedido com senha, mas o hash não está no banco; nasce no portão"
            ));
            PortaDoServidor::Portao
        });
        let pedida = porta.modo();
        let ordem = Ordem::Criar {
            id: id.clone(),
            dono: servidor.conta.clone(),
            ip_publico: ip,
            rotulo: servidor.nome.clone(),
            anexos_teto: self.anexos_de(&servidor),
            linha: servidor.linha.clone(),
            porta,
        };
        match agente.ordem(&ordem).await {
            Ok(RespostaDoAgente::Criado {
                porta,
                convite_de_dono,
                codigo,
                porta_aplicada,
            }) => {
                if porta_aplicada.as_deref() != Some(pedida) {
                    // Um agente de antes dos campos novos: o servidor nasceu
                    // sem senha e com a portaria nunca decidida (só entra
                    // quem tem convite). Fechado, mas não o que se pediu.
                    relatorio.acoes.push(format!(
                        "servidor {id}: o agente do host {} não aplicou o modo «{pedida}» \
                         (aplicou {:?}); atualize o pacote do host",
                        host.id, porta_aplicada
                    ));
                }
                let agora = self.agora();
                let b = self.banco();
                let _ = b.servidor_no_ar(
                    id,
                    &host.id,
                    porta,
                    codigo.as_deref(),
                    &convite_de_dono,
                    agora + GUARDA_DO_CONVITE,
                );
                let _ = b.vazio_desde(&host.id, None);
                relatorio.acoes.push(format!(
                    "servidor {id} no ar no host {} (porta {porta})",
                    host.id
                ));
            }
            Ok(RespostaDoAgente::Feito) => {}
            Err(ErroDoAgente::Recusou { status: 409, .. }) => {
                // Criado numa tentativa cuja resposta se perdeu: o convite
                // sumiu junto. Apaga e cria de novo no próximo passo.
                let _ = agente.ordem(&Ordem::Apagar { id: id.clone() }).await;
                relatorio.acoes.push(format!(
                    "servidor {id}: sobra de tentativa apagada no host {}",
                    host.id
                ));
            }
            Err(erro) => {
                relatorio.acoes.push(format!(
                    "servidor {id}: o host {} não criou ({erro})",
                    host.id
                ));
            }
        }
        drop(_vez);
        self.gravar_nas_contas(id).await;
    }

    async fn talvez_pedir_host(&self, relatorio: &mut Relatorio) {
        if !self.config.frota_ligada {
            return;
        }
        let Some(vultr) = &self.vultr else {
            relatorio
                .acoes
                .push("sem folga e sem a Vultr configurada: nenhum host novo".into());
            return;
        };
        let hosts = self.banco().hosts().unwrap_or_default();
        if hosts.iter().any(|h| h.estado == EstadoDoHost::Pedido) {
            return;
        }
        if hosts.len() >= self.config.hosts_no_maximo as usize {
            relatorio.acoes.push(format!(
                "sem folga, e a frota já tem {} hosts (o máximo): nenhum host novo",
                hosts.len()
            ));
            return;
        }
        let mut ficha = [0u8; 32];
        if getrandom::fill(&mut ficha).is_err() {
            return;
        }
        let porta = self.porta_do_agente.load(Ordering::Relaxed);
        let texto = match cloud_init::gerar(&ParaOCloudInit {
            controlador: self.alfinete(),
            ficha,
            ip_do_controlador: self.config.ip_do_controlador,
            porta_do_agente: porta,
            portas: self.config.portas.clone(),
            url_do_pacote: self.config.url_do_pacote.clone(),
            sha256_do_pacote: self.config.sha256_do_pacote.clone(),
        }) {
            Ok(t) => t,
            Err(erro) => {
                relatorio
                    .acoes
                    .push(format!("o cloud-init não saiu: {erro}"));
                return;
            }
        };
        let agora = self.agora();
        let pedido = PedidoDeInstancia {
            regiao: self.config.regiao.clone(),
            plano: self.config.plano.clone(),
            os_id: self.config.os_id,
            rotulo: format!("seele-frota-{agora}"),
            etiquetas: vec![ETIQUETA_DA_FROTA.into()],
            cloud_init: texto,
        };
        match vultr.criar_instancia(&pedido).await {
            Ok(instancia) => {
                let _ = self
                    .banco()
                    .novo_host(&instancia.id, porta, &tls::hex(&ficha), agora);
                relatorio
                    .acoes
                    .push(format!("host novo pedido à Vultr: {}", instancia.id));
            }
            Err(erro) => relatorio
                .acoes
                .push(format!("a Vultr não criou o host: {erro}")),
        }
    }

    async fn gravar_nas_contas(&self, id: &IdDoServidor) {
        let Some(contas) = &self.contas else {
            return;
        };
        let Ok(Some(s)) = self.banco().servidor(id) else {
            return;
        };
        let gravacao = Gravacao {
            conta_titular: s.conta.clone(),
            codigo_do_servidor: s.codigo.clone(),
            host_da_frota: s.host.clone(),
            estado: s.estado,
            bancado_por: BancadoPor::Assinatura {
                assinatura_de: s.conta.clone(),
            },
        };
        if contas.gravar(id, &gravacao).await.is_ok() {
            let _ = self.banco().contas_em_dia(id);
        }
    }

    /// Uma rodada da manutenção. Ver o módulo.
    pub async fn passo(&self) -> Relatorio {
        let mut r = Relatorio::default();
        let agora = self.agora();
        if let Ok(n) = self.banco().tirar_convites_vencidos(agora) {
            if n > 0 {
                r.acoes.push(format!(
                    "{n} convite(s) de dono vencido(s) apagado(s) sem entrega"
                ));
            }
        }
        self.cuidar_dos_hosts(agora, &mut r).await;
        let esperando: Vec<IdDoServidor> = self
            .banco()
            .servidores(None)
            .unwrap_or_default()
            .into_iter()
            .filter(|s| s.estado == EstadoNaConta::Criando && s.host.is_none())
            .map(|s| s.id)
            .collect();
        if self.config.frota_ligada {
            for id in esperando {
                self.colocar(&id, &mut r).await;
            }
        }
        if let Some(lista) = self.aplicar_o_que_as_contas_dizem(agora, &mut r).await {
            self.aplicar_o_uso_justo(&lista, &mut r).await;
        }
        let atrasados: Vec<IdDoServidor> = self
            .banco()
            .servidores(None)
            .unwrap_or_default()
            .into_iter()
            .filter(|s| !s.contas_em_dia)
            .map(|s| s.id)
            .collect();
        for id in atrasados {
            self.gravar_nas_contas(&id).await;
        }
        r
    }

    async fn cuidar_dos_hosts(&self, agora: u64, r: &mut Relatorio) {
        let hosts = self.banco().hosts().unwrap_or_default();
        for host in hosts {
            match host.estado {
                EstadoDoHost::Pedido => self.registrar(&host, agora, r).await,
                EstadoDoHost::NoAr => {
                    if let Some(agente) = self.agente(&host) {
                        match agente.carga().await {
                            Ok(carga) => {
                                let _ = self.banco().carga(&host.id, &carga, agora);
                            }
                            Err(erro) => r
                                .acoes
                                .push(format!("host {}: carga não veio ({erro})", host.id)),
                        }
                    }
                    if host.do_dono {
                        // O host do dono não volta para a Vultr: o vazio
                        // dele não conta.
                        continue;
                    }
                    let ocupacao = self.banco().ocupacao(&host.id).unwrap_or(u32::MAX);
                    if ocupacao > 0 {
                        if host.vazio_desde.is_some() {
                            let _ = self.banco().vazio_desde(&host.id, None);
                        }
                        continue;
                    }
                    let Some(desde) = host.vazio_desde else {
                        let _ = self.banco().vazio_desde(&host.id, Some(agora));
                        continue;
                    };
                    if agora >= desde.saturating_add(self.config.dias_para_devolver * DIA) {
                        self.devolver(&host.id, "vazio", r).await;
                    }
                }
            }
        }
    }

    async fn registrar(&self, host: &banco::Host, agora: u64, r: &mut Relatorio) {
        let Some(ficha) = host.ficha.as_deref().and_then(tls::de_hex::<32>) else {
            return;
        };
        let ip = if host.do_dono {
            // Adotado: o IP é o anotado, e não há prazo (o dono roda o
            // script quando puder; até lá, o agente não responde).
            let Some(ip) = host.ip.as_deref().and_then(|i| i.parse::<IpAddr>().ok()) else {
                return;
            };
            ip
        } else {
            if agora >= host.criado_em.saturating_add(self.config.prazo_do_registro) {
                self.devolver(&host.id, "não registrou a tempo", r).await;
                return;
            }
            let Some(vultr) = &self.vultr else {
                return;
            };
            let instancia = match vultr.instancia(&host.id).await {
                Ok(i) => i,
                Err(erro) => {
                    r.acoes.push(format!(
                        "host {}: a Vultr não disse como ele está ({erro})",
                        host.id
                    ));
                    return;
                }
            };
            let (Some(ip), true) = (instancia.ip(), instancia.no_ar()) else {
                return;
            };
            ip
        };
        let endereco = SocketAddr::new(ip, host.porta_do_agente);
        match ClienteDoAgente::registrar(&self.identidade, endereco, &ficha).await {
            Ok(alfinete) => {
                let _ = self
                    .banco()
                    .host_registrado(&host.id, &ip.to_string(), &alfinete.em_hex());
                r.acoes.push(format!("host {} registrado ({ip})", host.id));
                // A primeira carga já: sem o disco medido, o host não recebe
                // servidor, e o mesmo passo pediria outro host à toa.
                let registrado = self.banco().host(&host.id).ok().flatten();
                if let Some(agente) = registrado.as_ref().and_then(|h| self.agente(h)) {
                    if let Ok(carga) = agente.carga().await {
                        let _ = self.banco().carga(&host.id, &carga, agora);
                    }
                }
            }
            Err(ErroDoAgente::ProvaErrada) => {
                r.acoes.push(format!(
                    "host {}: a prova de registro não bateu; alguém no meio? {}",
                    host.id,
                    if host.do_dono {
                        "Adote de novo e rode o script novo"
                    } else {
                        "Ele será devolvido no prazo"
                    }
                ));
            }
            // O agente ainda está subindo: tenta no próximo passo.
            Err(_) => {}
        }
    }

    async fn devolver(&self, host: &str, motivo: &str, r: &mut Relatorio) {
        let Some(vultr) = &self.vultr else {
            return;
        };
        // A trava: um host do dono nunca é apagado na Vultr pelo controlador,
        // por caminho nenhum.
        if self
            .banco()
            .host(host)
            .ok()
            .flatten()
            .is_none_or(|h| h.do_dono)
        {
            return;
        }
        match vultr.apagar_instancia(host).await {
            Ok(()) => {
                let _ = self.banco().esquecer_host(host);
                r.acoes
                    .push(format!("host {host} devolvido à Vultr ({motivo})"));
            }
            Err(erro) => r
                .acoes
                .push(format!("host {host}: a Vultr não apagou ({erro})")),
        }
    }

    /// A carência e a aparência pelo que as contas dizem. Devolve a lista das
    /// contas, para o uso justo do mesmo passo; `None` sem contas, ou se elas
    /// não responderam.
    async fn aplicar_o_que_as_contas_dizem(
        &self,
        agora: u64,
        r: &mut Relatorio,
    ) -> Option<Vec<crate::contas::NaConta>> {
        let contas = self.contas.as_ref()?;
        let lista = match contas.listar().await {
            Ok(l) => l,
            Err(erro) => {
                r.acoes.push(format!(
                    "as contas não listaram ({erro}); a carência fica para o próximo passo"
                ));
                return None;
            }
        };
        let carencia = self.config.carencia_dias * DIA;
        for na_conta in lista.iter().cloned() {
            let Ok(Some(s)) = self.banco().servidor(&na_conta.id) else {
                continue;
            };
            let ordem_e_estado = match (s.estado, na_conta.bancado, na_conta.sem_bancar_desde) {
                (EstadoNaConta::NoAr, false, Some(desde))
                    if agora >= desde.saturating_add(carencia) =>
                {
                    Some((Ordem::Dormir { id: s.id.clone() }, EstadoNaConta::Dormindo))
                }
                (EstadoNaConta::Dormindo, false, Some(desde))
                    if agora >= desde.saturating_add(carencia.saturating_mul(2)) =>
                {
                    Some((Ordem::Apagar { id: s.id.clone() }, EstadoNaConta::Apagado))
                }
                (EstadoNaConta::Dormindo, true, _) => {
                    Some((Ordem::Acordar { id: s.id.clone() }, EstadoNaConta::NoAr))
                }
                _ => None,
            };
            if let Some((ordem, novo)) = ordem_e_estado {
                let Some(agente) = self.agente_do_servidor(&s) else {
                    continue;
                };
                match agente.ordem(&ordem).await {
                    Ok(_) => {
                        let _ = self.banco().mudar_estado(&s.id, novo);
                        r.acoes
                            .push(format!("servidor {}: {}", s.id, novo.como_texto()));
                    }
                    Err(erro) => r
                        .acoes
                        .push(format!("servidor {}: a ordem não foi ({erro})", s.id)),
                }
                continue;
            }
            if let (Some(ordem), EstadoNaConta::NoAr) = (&na_conta.mods_pendente, s.estado) {
                self.entregar_os_mods(ordem, &s, r).await;
            }
            if let (Some(aparencia), EstadoNaConta::NoAr) = (&na_conta.aparencia_pendente, s.estado)
            {
                let texto = aparencia.to_string();
                let resumo = tls::hex(&Sha256::digest(texto.as_bytes()));
                if s.aparencia_aplicada.as_deref() == Some(resumo.as_str()) {
                    continue;
                }
                // A prova de dono: a chave da ordem é a do titular e a
                // assinatura bate (`crate::aparencia`). Recusada, fica
                // anotada para não ser tentada a cada passo.
                let dono = tls::de_hex::<32>(&s.conta).unwrap_or_default();
                if let Err(motivo) = crate::aparencia::conferir(aparencia, &s.id, &dono) {
                    let _ = self.banco().aparencia_aplicada(&s.id, &resumo);
                    r.acoes
                        .push(format!("servidor {}: aparência recusada ({motivo})", s.id));
                    continue;
                }
                let Some(agente) = self.agente_do_servidor(&s) else {
                    continue;
                };
                let ordem = Ordem::AplicarAparencia {
                    id: s.id.clone(),
                    ordem_do_dono: texto,
                };
                if agente.ordem(&ordem).await.is_ok() {
                    let _ = self.banco().aparencia_aplicada(&s.id, &resumo);
                    r.acoes
                        .push(format!("servidor {}: aparência entregue ao host", s.id));
                }
            }
        }
        Some(lista)
    }

    /// **O uso justo de tráfego** (ver o módulo): para cada servidor no ar
    /// dos hosts no ar, o tráfego do mês que o agente mediu contra a franquia
    /// do plano, e a marca beta do titular pela `lista` das contas. Manda
    /// [`Ordem::TetoDaTela`] só quando o que deve ser difere do que o agente
    /// diz que é: a ordem é idempotente, mas não precisa ir a cada passo.
    async fn aplicar_o_uso_justo(&self, lista: &[crate::contas::NaConta], r: &mut Relatorio) {
        let hosts = self.banco().hosts().unwrap_or_default();
        for host in hosts.iter().filter(|h| h.estado == EstadoDoHost::NoAr) {
            let Some(agente) = self.agente(host) else {
                continue;
            };
            let no_host = match agente.servidores().await {
                Ok(s) => s,
                Err(erro) => {
                    r.acoes.push(format!(
                        "host {}: os servidores não vieram ({erro}); o uso justo fica para o \
                         próximo passo",
                        host.id
                    ));
                    continue;
                }
            };
            for sn in &no_host {
                let Ok(Some(s)) = self.banco().servidor(&sn.id) else {
                    continue;
                };
                // A aparência real vai às contas em qualquer estado (o painel
                // mostra a última vista de quem dorme); o uso justo, só no ar.
                self.levar_a_aparencia(&agente, sn, &s, r).await;
                self.levar_os_mods(sn, &s, r).await;
                if sn.estado != crate::ordens::EstadoNoHost::NoAr {
                    continue;
                }
                let beta = lista.iter().any(|n| n.id == sn.id && n.titular_beta);
                let quer = deve_ter_teto(sn.trafego_do_mes, s.trafego_franquia, beta);
                if quer == sn.teto_da_tela {
                    continue;
                }
                let ordem = Ordem::TetoDaTela {
                    id: sn.id.clone(),
                    teto: quer,
                };
                match agente.ordem(&ordem).await {
                    Ok(_) => r.acoes.push(if quer {
                        format!(
                            "servidor {}: uso justo, a tela vai em 720p30 até o mês virar \
                             ({} de {} bytes no mês)",
                            sn.id,
                            sn.trafego_do_mes,
                            s.trafego_franquia.unwrap_or_default()
                        )
                    } else {
                        format!("servidor {}: a tela voltou ao livre", sn.id)
                    }),
                    Err(erro) => r.acoes.push(format!(
                        "servidor {}: o teto da tela não foi ({erro})",
                        sn.id
                    )),
                }
            }
        }
    }
}

impl Controlador {
    /// **A ordem de MODs do painel ao host** (2.0.6): a pendente das contas,
    /// conferida (a chave é a do titular e a assinatura bate,
    /// [`crate::mods_do_dono`]), vai como [`Ordem::InstalarMod`]. Entregue ou
    /// recusada aqui, o resumo dela fica anotado e ela não vai de novo; se o
    /// agente não respondeu, vai no próximo passo. O `seeled` confere de novo
    /// e aplica; o desfecho volta pelo `seeled mods` ([`Self::levar_os_mods`]).
    async fn entregar_os_mods(&self, ordem: &serde_json::Value, s: &Servidor, r: &mut Relatorio) {
        let texto = ordem.to_string();
        let resumo = tls::hex(&Sha256::digest(texto.as_bytes()));
        if s.mods_aplicados.as_deref() == Some(resumo.as_str()) {
            return;
        }
        let dono = tls::de_hex::<32>(&s.conta).unwrap_or_default();
        if let Err(motivo) = crate::mods_do_dono::conferir(ordem, &s.id, &dono) {
            let _ = self.banco().mods_aplicados(&s.id, &resumo);
            r.acoes.push(format!(
                "servidor {}: ordem de MODs recusada ({motivo})",
                s.id
            ));
            return;
        }
        let Some(agente) = self.agente_do_servidor(s) else {
            return;
        };
        let ordem = Ordem::InstalarMod {
            id: s.id.clone(),
            ordem_do_dono: texto,
        };
        match agente.ordem(&ordem).await {
            Ok(_) => {
                let _ = self.banco().mods_aplicados(&s.id, &resumo);
                r.acoes
                    .push(format!("servidor {}: ordem de MODs entregue ao host", s.id));
            }
            Err(erro) => r.acoes.push(format!(
                "servidor {}: a ordem de MODs não foi ({erro}); fica para o próximo passo",
                s.id
            )),
        }
    }

    /// **O conjunto de MODs real às contas** (2.0.6): quando o resumo que o
    /// agente leu do `seeled mods` muda, grava nas contas. Sem contas, sem
    /// resumo ou com o mesmo de antes, nada; contas de antes (404), de novo no
    /// próximo passo.
    async fn levar_os_mods(
        &self,
        sn: &crate::ordens::ServidorNoHost,
        s: &Servidor,
        r: &mut Relatorio,
    ) {
        let (Some(contas), Some(resumo)) = (self.contas.as_ref(), sn.mods.as_ref()) else {
            return;
        };
        let Ok(texto) = serde_json::to_string(resumo) else {
            return;
        };
        let marca = tls::hex(&Sha256::digest(texto.as_bytes()));
        if s.mods_atuais_enviados.as_deref() == Some(marca.as_str()) {
            return;
        }
        match contas.gravar_mods_atuais(&s.id, resumo).await {
            Ok(()) => {
                let _ = self.banco().mods_atuais_enviados(&s.id, &marca);
                r.acoes.push(format!(
                    "servidor {}: MODs atuais gravados nas contas",
                    s.id
                ));
            }
            Err(erro) => r.acoes.push(format!(
                "servidor {}: os MODs atuais não foram às contas ({erro}); fica para o próximo \
                 passo",
                s.id
            )),
        }
    }

    /// **A aparência real às contas** (2.0.5): quando o resumo que o agente
    /// leu do `seeled` muda (a marca, o SHA-256 do JSON dele, difere da
    /// gravada), grava nas contas; se elas pedem imagens que não têm, busca
    /// cada uma no agente, manda, e grava de novo. Sem contas, sem resumo
    /// ou com o mesmo de antes, nada.
    async fn levar_a_aparencia(
        &self,
        agente: &ClienteDoAgente,
        sn: &crate::ordens::ServidorNoHost,
        s: &Servidor,
        r: &mut Relatorio,
    ) {
        let (Some(contas), Some(resumo)) = (self.contas.as_ref(), sn.aparencia.as_ref()) else {
            return;
        };
        let Ok(texto) = serde_json::to_string(resumo) else {
            return;
        };
        let marca = tls::hex(&Sha256::digest(texto.as_bytes()));
        if s.aparencia_atual_enviada.as_deref() == Some(marca.as_str()) {
            return;
        }
        let gravada = match contas.gravar_aparencia_atual(&s.id, resumo).await {
            Err(crate::contas::ErroDasContas::FaltamImagens(faltam)) => {
                for sha256 in &faltam {
                    // Só as que o resumo diz: as contas não fazem a frota
                    // buscar outra coisa no host.
                    if !resumo.imagens().any(|(_, i)| &i.sha256 == sha256) {
                        continue;
                    }
                    match agente.imagem(&s.id, sha256).await {
                        Ok((_, bytes)) => {
                            if let Err(erro) = contas.gravar_imagem(sha256, bytes).await {
                                r.acoes.push(format!(
                                    "servidor {}: a imagem {sha256} não foi às contas ({erro})",
                                    s.id
                                ));
                            }
                        }
                        Err(erro) => r.acoes.push(format!(
                            "servidor {}: a imagem {sha256} não veio do host ({erro})",
                            s.id
                        )),
                    }
                }
                contas.gravar_aparencia_atual(&s.id, resumo).await
            }
            outro => outro,
        };
        match gravada {
            Ok(()) => {
                let _ = self.banco().aparencia_atual_enviada(&s.id, &marca);
                r.acoes.push(format!(
                    "servidor {}: aparência atual gravada nas contas",
                    s.id
                ));
            }
            Err(erro) => r.acoes.push(format!(
                "servidor {}: a aparência atual não foi às contas ({erro}); fica para o próximo \
                 passo",
                s.id
            )),
        }
    }
}

/// Se um servidor deve ter o teto da tela do uso justo: passou da franquia do
/// mês (quando há franquia) e o titular não é beta tester.
#[must_use]
pub fn deve_ter_teto(trafego_do_mes: u64, franquia: Option<u64>, titular_beta: bool) -> bool {
    !titular_beta && franquia.is_some_and(|f| trafego_do_mes >= f)
}

/// O nome que a pessoa deu, sem controle, até 64 caracteres; vazio vira
/// «Servidor».
fn nome_limpo(nome: &str) -> String {
    let limpo: String = nome
        .chars()
        .filter(|c| !c.is_control())
        .take(crate::ordens::TETO_DO_ROTULO)
        .collect();
    let limpo = limpo.trim();
    if limpo.is_empty() {
        "Servidor".into()
    } else {
        limpo.into()
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_teto_so_para_quem_passou_da_franquia_e_nao_e_beta() {
        assert!(!deve_ter_teto(299, Some(300), false));
        assert!(deve_ter_teto(300, Some(300), false));
        assert!(deve_ter_teto(301, Some(300), false));
        // O beta tester nunca.
        assert!(!deve_ter_teto(u64::MAX, Some(300), true));
        // Sem franquia (plano sem o campo, ou servidor de antes dela), nunca.
        assert!(!deve_ter_teto(u64::MAX, None, false));
    }

    #[test]
    fn o_nome() {
        assert_eq!(nome_limpo("  Casa\n da Ana "), "Casa da Ana");
        assert_eq!(nome_limpo(""), "Servidor");
        assert_eq!(nome_limpo(&"é".repeat(100)).chars().count(), 64);
    }
}
