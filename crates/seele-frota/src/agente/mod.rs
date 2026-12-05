//! **O agente do host** (`seele-frota-agente`): recebe as ordens do
//! controlador por HTTPS com TLS mútuo Ed25519 ([`crate::tls`]), roda os
//! servidores cegos ([`executor`]) e informa a carga ([`carga`]).
//!
//! O fio é o de [`crate::ordens`]. O estado (os servidores deste host, o
//! contador da banda do mês e o do tráfego de cada servidor, para o uso justo)
//! mora em `<pasta>/estado.json`; a identidade TLS,
//! em `<pasta>/identidade/`. A configuração chega pelo arquivo de ambiente que
//! o cloud-init escreve ([`ConfigDoAgente::do_ambiente`]).
//!
//! As portas dos servidores saem de uma faixa ([`ConfigDoAgente::portas`],
//! padrão 9000–9499, a mesma que o cloud-init abre no firewall): a menor livre.

pub mod carga;
pub mod executor;

use std::collections::BTreeMap;
use std::io;
use std::net::SocketAddr;
use std::ops::RangeInclusive;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::net::TcpListener;

use crate::http::{corpo_json, Pedido, Resposta};
use crate::ordens::{
    BytesDaImagem, Carga, EstadoNoHost, IdDoServidor, Ordem, Registro, RespostaDoAgente,
    ResumoDaAparencia, ResumoDosMods, ServidorNoHost, TETO_DA_ORDEM_DO_DONO, TETO_DO_ROTULO,
};
use crate::tls::{self, Alfinete, Identidade};
use executor::{Criacao, Executor};

/// A porta padrão do agente (TCP, HTTPS).
pub const PORTA_DO_AGENTE: u16 = 8443;

/// A faixa padrão das portas dos servidores (UDP).
pub const FAIXA_PADRAO: RangeInclusive<u16> = 9000..=9499;

/// O maior corpo que o agente lê (uma ordem do dono com imagem, e folga).
const TETO_DO_CORPO: usize = TETO_DA_ORDEM_DO_DONO + 16 * 1024;

/// A ficha de registro: 32 bytes que só o controlador e este host conhecem.
#[derive(Clone)]
pub struct Ficha(pub [u8; 32]);

impl std::fmt::Debug for Ficha {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Ficha(oculta)")
    }
}

/// Como o agente sobe.
#[derive(Debug, Clone)]
pub struct ConfigDoAgente {
    /// Onde o HTTPS escuta, padrão `[::]:8443`.
    pub escuta: SocketAddr,
    /// O alfinete do certificado do controlador.
    pub controlador: Alfinete,
    /// A ficha de registro.
    pub ficha: Ficha,
    /// A faixa das portas dos servidores.
    pub portas: RangeInclusive<u16>,
    /// A pasta do estado e da identidade.
    pub pasta: PathBuf,
}

impl ConfigDoAgente {
    /// Lê das variáveis `SEELE_FROTA_*` (o arquivo de ambiente do cloud-init):
    /// `SEELE_FROTA_CONTROLADOR` (alfinete, hex) e `SEELE_FROTA_FICHA` (hex)
    /// obrigatórias; `SEELE_FROTA_ESCUTA`, `SEELE_FROTA_PORTAS` (`9000-9499`)
    /// e `SEELE_FROTA_PASTA` (`/var/lib/seele-frota/agente`) opcionais.
    ///
    /// # Errors
    ///
    /// Falta uma obrigatória, ou alguma veio torta. A frase diz qual, nunca o
    /// valor.
    pub fn do_ambiente() -> Result<Self, String> {
        let var = |nome: &str| std::env::var(nome).ok().filter(|v| !v.trim().is_empty());
        let controlador = var("SEELE_FROTA_CONTROLADOR")
            .and_then(|v| Alfinete::do_hex(&v))
            .ok_or("SEELE_FROTA_CONTROLADOR falta ou não é um alfinete (64 hex)")?;
        let ficha = var("SEELE_FROTA_FICHA")
            .and_then(|v| tls::de_hex::<32>(&v))
            .map(Ficha)
            .ok_or("SEELE_FROTA_FICHA falta ou não tem 64 hex")?;
        let escuta = match var("SEELE_FROTA_ESCUTA") {
            Some(v) => v
                .parse()
                .map_err(|_| "SEELE_FROTA_ESCUTA não é um endereço")?,
            None => SocketAddr::from((std::net::Ipv6Addr::UNSPECIFIED, PORTA_DO_AGENTE)),
        };
        let portas = match var("SEELE_FROTA_PORTAS") {
            Some(v) => ler_faixa(&v).ok_or("SEELE_FROTA_PORTAS não é uma faixa como 9000-9499")?,
            None => FAIXA_PADRAO,
        };
        let pasta = var("SEELE_FROTA_PASTA").map_or_else(
            || PathBuf::from("/var/lib/seele-frota/agente"),
            PathBuf::from,
        );
        Ok(Self {
            escuta,
            controlador,
            ficha,
            portas,
            pasta,
        })
    }
}

/// `9000-9499`.
#[must_use]
pub fn ler_faixa(texto: &str) -> Option<RangeInclusive<u16>> {
    let (a, b) = texto.trim().split_once('-')?;
    let (a, b): (u16, u16) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
    (a > 0 && a <= b).then_some(a..=b)
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Estado {
    servidores: BTreeMap<IdDoServidor, ServidorNoHost>,
    #[serde(default)]
    banda: carga::ContadorDoMes,
    /// O tráfego do mês de cada servidor (o uso justo), sobre o contador da
    /// contabilidade de IP do systemd, que volta a zero quando a unidade
    /// reinicia.
    #[serde(default)]
    trafego: BTreeMap<IdDoServidor, carga::ContadorDoMes>,
}

/// O agente.
pub struct Agente<E: Executor> {
    config: ConfigDoAgente,
    identidade: Identidade,
    executor: Arc<E>,
    estado: Mutex<Estado>,
    /// O relógio da banda e do tráfego do mês: o do sistema, ou um de teste
    /// ([`Agente::usar_relogio`]).
    relogio: Mutex<Option<crate::controlador::Relogio>>,
    /// A aparência e os MODs lidos de cada servidor e o carimbo do banco de
    /// quando foram lidos: o `seeled aparencia` e o `seeled mods` só rodam de
    /// novo quando o banco muda.
    aparencias: Mutex<std::collections::HashMap<IdDoServidor, AparenciaLida>>,
}

/// A aparência e os MODs de um servidor, como foram lidos da última vez.
#[derive(Debug, Clone)]
struct AparenciaLida {
    carimbo: Option<std::time::SystemTime>,
    resumo: Option<ResumoDaAparencia>,
    mods: Option<ResumoDosMods>,
}

impl<E: Executor> std::fmt::Debug for Agente<E> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Agente")
            .field("config", &self.config)
            .field("identidade", &self.identidade)
            .finish_non_exhaustive()
    }
}

fn agora() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

/// O rótulo vai como argumento do `seeled convite`: só o que não vira opção
/// nem quebra linha (letras, algarismos, espaço e `_.'`), sem `-` na frente.
fn rotulo_limpo(rotulo: &str) -> String {
    let limpo: String = rotulo
        .chars()
        .filter(|c| c.is_alphanumeric() || " _.'-".contains(*c))
        .take(TETO_DO_ROTULO)
        .collect();
    let limpo = limpo.trim_start_matches(['-', ' ']).trim_end().to_owned();
    if limpo.is_empty() {
        "dono".to_owned()
    } else {
        limpo
    }
}

impl<E: Executor> Agente<E> {
    /// Sobe o agente: lê (ou cria) a identidade e o estado da pasta.
    ///
    /// # Errors
    ///
    /// A pasta não abre, ou o estado gravado está torto.
    pub fn novo(config: ConfigDoAgente, executor: Arc<E>) -> io::Result<Arc<Self>> {
        std::fs::create_dir_all(&config.pasta)?;
        let identidade =
            Identidade::carregar_ou_criar(&config.pasta.join("identidade"), "seele-frota-agente")?;
        let arquivo = config.pasta.join("estado.json");
        let estado = if arquivo.exists() {
            serde_json::from_slice(&std::fs::read(&arquivo)?).map_err(io::Error::other)?
        } else {
            Estado::default()
        };
        Ok(Arc::new(Self {
            config,
            identidade,
            executor,
            estado: Mutex::new(estado),
            relogio: Mutex::new(None),
            aparencias: Mutex::new(std::collections::HashMap::new()),
        }))
    }

    /// Troca o relógio do mês (os testes andam até a virada sem esperar).
    pub fn usar_relogio(&self, relogio: crate::controlador::Relogio) {
        *self.relogio.lock().unwrap_or_else(|e| e.into_inner()) = Some(relogio);
    }

    fn agora(&self) -> u64 {
        self.relogio
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map_or_else(agora, |r| r())
    }

    /// O alfinete do certificado deste agente.
    #[must_use]
    pub fn alfinete(&self) -> Alfinete {
        self.identidade.alfinete()
    }

    fn estado(&self) -> MutexGuard<'_, Estado> {
        self.estado.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn gravar(&self, estado: &Estado) -> io::Result<()> {
        let bytes = serde_json::to_vec_pretty(estado).map_err(io::Error::other)?;
        crate::arquivo::gravar_privado(&self.config.pasta.join("estado.json"), &bytes)
    }

    /// A resposta de `GET /v1/registro`.
    #[must_use]
    pub fn registro(&self) -> Registro {
        let alfinete = self.alfinete();
        Registro {
            alfinete: alfinete.em_hex(),
            prova: tls::hex(&tls::prova_de_registro(&self.config.ficha.0, &alfinete)),
        }
    }

    /// A carga agora.
    pub fn carga(&self) -> Carga {
        // O disco antes de pegar o estado: o `du` não segura as ordens.
        let disco = self.executor.disco().unwrap_or_else(|erro| {
            eprintln!("seele-frota-agente: o disco não foi medido: {erro}");
            crate::ordens::Disco::default()
        });
        let mut e = self.estado();
        let servidores = e
            .servidores
            .values()
            .filter(|s| s.estado != EstadoNoHost::Dormindo)
            .count();
        let banda_do_mes = match carga::ler_rede() {
            Some(lido) => {
                let total = e.banda.somar(lido, self.agora());
                let _ = self.gravar(&e);
                total
            }
            None => e.banda.acumulado,
        };
        Carga {
            servidores: u32::try_from(servidores).unwrap_or(u32::MAX),
            banda_do_mes,
            cpu_por_mil: carga::ler_cpu().unwrap_or(0),
            disco,
        }
    }

    /// Os servidores deste host, com o tráfego do mês de cada um (o uso
    /// justo). Bloqueia (o executor roda o `systemctl show`): chame fora do
    /// executor assíncrono.
    pub fn servidores(&self) -> Vec<ServidorNoHost> {
        let ids: Vec<IdDoServidor> = self.estado().servidores.keys().cloned().collect();
        // A medida antes de pegar o estado: o `systemctl` não segura as
        // ordens.
        let lidos: Vec<(IdDoServidor, Option<u64>)> = ids
            .into_iter()
            .map(|id| {
                let lido = self.executor.trafego(&id).unwrap_or_else(|erro| {
                    eprintln!("seele-frota-agente: o tráfego de {id} não foi medido: {erro}");
                    None
                });
                (id, lido)
            })
            .collect();
        let agora = self.agora();
        let mes = carga::mes_de(agora);
        let mut e = self.estado();
        for (id, lido) in lidos {
            if !e.servidores.contains_key(&id) {
                continue;
            }
            let contador = e.trafego.entry(id.clone()).or_default();
            let do_mes = match lido {
                Some(lido) => contador.somar(lido, agora),
                // Sem leitura (a unidade parada): o acumulado, e zero se ele
                // é de outro mês.
                None if contador.mes == mes => contador.acumulado,
                None => 0,
            };
            if let Some(s) = e.servidores.get_mut(&id) {
                s.trafego_do_mes = do_mes;
            }
        }
        let mut lista: Vec<ServidorNoHost> = e.servidores.values().cloned().collect();
        if let Err(erro) = self.gravar(&e) {
            eprintln!("seele-frota-agente: o estado não foi gravado: {erro}");
        }
        drop(e);
        // A aparência e os MODs depois de soltar o estado: o `seeled` não
        // segura as ordens.
        for s in &mut lista {
            let (aparencia, mods) = self.aparencia_de(&s.id);
            s.aparencia = aparencia;
            s.mods = mods;
        }
        lista
    }

    /// A aparência e os MODs de um servidor: os lidos da última vez, se o
    /// banco não mudou desde então; senão, o `seeled aparencia --json` e o
    /// `seeled mods --json` de novo. Se uma leitura falha, fica a anterior
    /// dela, e o carimbo não é guardado (relê no próximo passo).
    fn aparencia_de(
        &self,
        id: &IdDoServidor,
    ) -> (Option<ResumoDaAparencia>, Option<ResumoDosMods>) {
        let carimbo = self.executor.carimbo_do_banco(id);
        let anterior = self
            .aparencias
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(id)
            .cloned();
        if let Some(lida) = &anterior {
            if carimbo.is_some() && lida.carimbo == carimbo {
                return (lida.resumo.clone(), lida.mods.clone());
            }
        }
        let mut leu = true;
        let resumo = self.executor.aparencia(id).unwrap_or_else(|erro| {
            eprintln!("seele-frota-agente: a aparência de {id} não se leu: {erro}");
            leu = false;
            anterior.as_ref().and_then(|lida| lida.resumo.clone())
        });
        let mods = self.executor.mods(id).unwrap_or_else(|erro| {
            eprintln!("seele-frota-agente: os MODs de {id} não se leram: {erro}");
            leu = false;
            anterior.as_ref().and_then(|lida| lida.mods.clone())
        });
        self.aparencias
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(
                id.clone(),
                AparenciaLida {
                    carimbo: if leu { carimbo } else { None },
                    resumo: resumo.clone(),
                    mods: mods.clone(),
                },
            );
        (resumo, mods)
    }

    /// Os bytes de uma imagem atual da aparência de `id`. Bloqueia (roda o
    /// `seeled`): chame fora do executor assíncrono.
    ///
    /// # Errors
    ///
    /// A recusa, já como resposta HTTP: 404 `servidor_nao_existe` ou
    /// `imagem_nao_encontrada`.
    pub fn imagem(&self, id: &IdDoServidor, sha256: &str) -> Result<BytesDaImagem, Resposta> {
        if !self.estado().servidores.contains_key(id) {
            return Err(Resposta::erro(404, "servidor_nao_existe"));
        }
        if !crate::ordens::e_sha256(sha256) {
            return Err(Resposta::erro(404, "imagem_nao_encontrada"));
        }
        match self.executor.imagem_da_aparencia(id, sha256) {
            Ok(Some(imagem)) => Ok(imagem),
            Ok(None) => Err(Resposta::erro(404, "imagem_nao_encontrada")),
            Err(erro) => {
                eprintln!("seele-frota-agente: a imagem {sha256} de {id} não se leu: {erro}");
                Err(Resposta::erro(404, "imagem_nao_encontrada"))
            }
        }
    }

    /// Cumpre uma ordem. Bloqueia (o executor roda programas): chame fora do
    /// executor assíncrono.
    ///
    /// # Errors
    ///
    /// A recusa, já como resposta HTTP.
    pub fn cumprir(&self, ordem: Ordem) -> Result<RespostaDoAgente, Resposta> {
        // As ordens são em fila: o estado fica na mão do começo ao fim.
        let mut e = self.estado();
        let id = ordem.id().clone();
        let existe = e.servidores.contains_key(&id);
        if !existe && !matches!(ordem, Ordem::Criar { .. } | Ordem::Apagar { .. }) {
            return Err(Resposta::erro(404, "servidor_nao_existe"));
        }
        let falhou = |erro: io::Error| {
            eprintln!("seele-frota-agente: a ordem para {id} falhou: {erro}");
            Resposta::erro(500, "executor_falhou")
        };
        let resposta = match ordem {
            Ordem::Criar {
                dono,
                ip_publico,
                rotulo,
                anexos_teto,
                linha,
                porta: porta_de_entrar,
                ..
            } => {
                if existe {
                    return Err(Resposta::erro(409, "servidor_ja_existe"));
                }
                if anexos_teto == 0 {
                    return Err(Resposta::erro(400, "anexos_teto_invalido"));
                }
                if linha
                    .as_deref()
                    .is_some_and(|l| !crate::ordens::linha_que_serve(l))
                {
                    return Err(Resposta::erro(400, "linha_invalida"));
                }
                let chave =
                    tls::de_hex::<32>(&dono).ok_or_else(|| Resposta::erro(400, "dono_invalido"))?;
                let usadas: Vec<u16> = e.servidores.values().map(|s| s.porta).collect();
                let porta = self
                    .config
                    .portas
                    .clone()
                    .find(|p| !usadas.contains(p))
                    .ok_or_else(|| Resposta::erro(507, "sem_porta_livre"))?;
                let criacao = Criacao {
                    id: id.clone(),
                    porta,
                    proprietario: seele_proto::transport::key_fingerprint(&chave),
                    ip_publico,
                    rotulo: rotulo_limpo(&rotulo),
                    anexos_teto,
                    linha,
                    porta_de_entrar,
                };
                let saida = self.executor.criar(&criacao).map_err(falhou)?;
                let Some(convite) = executor::convite_da_saida(&saida) else {
                    let _ = self.executor.apagar(&id);
                    return Err(Resposta::erro(500, "convite_nao_saiu"));
                };
                let codigo = executor::codigo_do_convite(&convite);
                e.servidores.insert(
                    id.clone(),
                    ServidorNoHost {
                        id: id.clone(),
                        porta,
                        estado: EstadoNoHost::NoAr,
                        trafego_do_mes: 0,
                        teto_da_tela: false,
                        aparencia: None,
                        mods: None,
                    },
                );
                RespostaDoAgente::Criado {
                    porta,
                    convite_de_dono: convite,
                    codigo,
                    porta_aplicada: Some(criacao.porta_de_entrar.modo().to_owned()),
                }
            }
            Ordem::Parar { .. } => {
                self.executor.parar(&id).map_err(falhou)?;
                Self::mudar(&mut e, &id, EstadoNoHost::Parado);
                RespostaDoAgente::Feito
            }
            Ordem::Dormir { .. } => {
                self.executor.dormir(&id).map_err(falhou)?;
                Self::mudar(&mut e, &id, EstadoNoHost::Dormindo);
                RespostaDoAgente::Feito
            }
            Ordem::Acordar { .. } => {
                self.executor.acordar(&id).map_err(falhou)?;
                Self::mudar(&mut e, &id, EstadoNoHost::NoAr);
                RespostaDoAgente::Feito
            }
            Ordem::Apagar { .. } => {
                // Apagar o que não existe é o mesmo fim: o controlador repete
                // sem medo depois de uma queda no meio.
                self.executor.apagar(&id).map_err(falhou)?;
                e.servidores.remove(&id);
                e.trafego.remove(&id);
                RespostaDoAgente::Feito
            }
            Ordem::AplicarAparencia { ordem_do_dono, .. }
            | Ordem::InstalarMod { ordem_do_dono, .. }
                if ordem_do_dono.len() > TETO_DA_ORDEM_DO_DONO || ordem_do_dono.is_empty() =>
            {
                return Err(Resposta::erro(400, "ordem_do_dono_invalida"));
            }
            Ordem::AplicarAparencia { ordem_do_dono, .. } => {
                self.executor
                    .entregar_ordem_do_dono(&id, "aparencia", &ordem_do_dono)
                    .map_err(falhou)?;
                RespostaDoAgente::Feito
            }
            Ordem::InstalarMod { ordem_do_dono, .. } => {
                self.executor
                    .entregar_ordem_do_dono(&id, "mod", &ordem_do_dono)
                    .map_err(falhou)?;
                RespostaDoAgente::Feito
            }
            Ordem::TetoDaTela { teto, .. } => {
                self.executor.teto_da_tela(&id, teto).map_err(falhou)?;
                if let Some(s) = e.servidores.get_mut(&id) {
                    s.teto_da_tela = teto;
                }
                RespostaDoAgente::Feito
            }
        };
        if let Err(erro) = self.gravar(&e) {
            eprintln!("seele-frota-agente: o estado não foi gravado: {erro}");
        }
        Ok(resposta)
    }

    fn mudar(e: &mut Estado, id: &IdDoServidor, estado: EstadoNoHost) {
        if let Some(s) = e.servidores.get_mut(id) {
            s.estado = estado;
        }
    }

    async fn tratar(self: Arc<Self>, pedido: Pedido) -> Resposta {
        match (pedido.metodo.as_str(), pedido.caminho.as_str()) {
            ("GET", "/v1/registro") => Resposta::json(200, json!(self.registro())),
            ("GET", "/v1/carga") => {
                let agente = Arc::clone(&self);
                match tokio::task::spawn_blocking(move || agente.carga()).await {
                    Ok(c) => Resposta::json(200, json!(c)),
                    Err(_) => Resposta::erro(500, "interno"),
                }
            }
            ("GET", "/v1/servidores") => {
                let agente = Arc::clone(&self);
                match tokio::task::spawn_blocking(move || agente.servidores()).await {
                    Ok(s) => Resposta::json(200, json!(s)),
                    Err(_) => Resposta::erro(500, "interno"),
                }
            }
            ("POST", "/v1/ordem") => {
                let ordem: Ordem = match corpo_json(&pedido) {
                    Ok(o) => o,
                    Err(r) => return r,
                };
                let agente = Arc::clone(&self);
                match tokio::task::spawn_blocking(move || agente.cumprir(ordem)).await {
                    Ok(Ok(r)) => Resposta::json(200, json!(r)),
                    Ok(Err(r)) => r,
                    Err(_) => Resposta::erro(500, "interno"),
                }
            }
            ("GET", caminho) if caminho.starts_with("/v1/servidores/") => {
                // `/v1/servidores/{id}/imagem/{sha256}`.
                let partes: Vec<&str> = caminho
                    .trim_start_matches("/v1/servidores/")
                    .split('/')
                    .collect();
                let [id, "imagem", sha256] = partes.as_slice() else {
                    return Resposta::erro(404, "rota_desconhecida");
                };
                let Some(id) = IdDoServidor::novo(id) else {
                    return Resposta::erro(404, "servidor_nao_existe");
                };
                let sha256 = (*sha256).to_owned();
                let agente = Arc::clone(&self);
                match tokio::task::spawn_blocking(move || agente.imagem(&id, &sha256)).await {
                    Ok(Ok(imagem)) => Resposta::json(200, json!(imagem)),
                    Ok(Err(r)) => r,
                    Err(_) => Resposta::erro(500, "interno"),
                }
            }
            _ => Resposta::erro(404, "rota_desconhecida"),
        }
    }

    /// Serve o HTTPS mútuo no `ouvinte` até o processo acabar.
    ///
    /// # Errors
    ///
    /// O TLS não montou com a identidade.
    pub async fn servir(self: Arc<Self>, ouvinte: TcpListener) -> io::Result<()> {
        let tls = tls::config_do_agente(&self.identidade, self.config.controlador)?;
        let aceitador = tokio_rustls::TlsAcceptor::from(Arc::new(tls));
        let tratar = {
            let agente = Arc::clone(&self);
            Arc::new(move |pedido: Pedido| Arc::clone(&agente).tratar(pedido))
        };
        loop {
            let (tcp, de) = match ouvinte.accept().await {
                Ok(c) => c,
                Err(_) => {
                    // Sem descritor livre, por exemplo: espera e segue.
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    continue;
                }
            };
            let aceitador = aceitador.clone();
            let tratar = Arc::clone(&tratar);
            tokio::spawn(async move {
                let Ok(Ok(conexao)) =
                    tokio::time::timeout(Duration::from_secs(10), aceitador.accept(tcp)).await
                else {
                    return;
                };
                crate::http::servir_conexao(conexao, de, TETO_DO_CORPO, tratar).await;
            });
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_rotulo_nao_vira_opcao() {
        assert_eq!(rotulo_limpo("--endereco 1.2.3.4"), "endereco 1.2.3.4");
        assert_eq!(rotulo_limpo("Casa da Ana"), "Casa da Ana");
        assert_eq!(rotulo_limpo("a\nb;rm -rf /"), "abrm -rf");
        assert_eq!(rotulo_limpo("---"), "dono");
        assert_eq!(rotulo_limpo(&"x".repeat(200)).len(), TETO_DO_ROTULO);
    }

    #[test]
    fn a_faixa() {
        assert_eq!(ler_faixa("8400-8999"), Some(8400..=8999));
        assert_eq!(ler_faixa(" 10 - 10 "), Some(10..=10));
        assert_eq!(ler_faixa("9-8"), None);
        assert_eq!(ler_faixa("0-8"), None);
        assert_eq!(ler_faixa("x"), None);
    }
}
