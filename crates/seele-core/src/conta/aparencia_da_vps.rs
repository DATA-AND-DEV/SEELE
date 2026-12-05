//! **A aparência dos servidores da VPS, antes de entrar** (conserto «banner
//! antes», relato do dono de 05/12 no app 2.0.4: «Ele não puxa o banner. Tem
//! que entrar a primeira vez para ele puxar»).
//!
//! O cartão de um servidor na tela inicial desenha o que os `conhecidos`
//! guardam. O nome e o ícone PNG chegam também pela sincronia da conta (o item
//! `Servidor`), mas o banner e o ícone animado só eram gravados quando uma
//! sessão aberta lia os bytes pelo hash do retrato (`guardar_imagem_do_conhecido`,
//! no app): num aparelho que nunca entrou, ou depois de o dono trocar o banner
//! pelo painel, o cartão ficava sem ele até a próxima entrada.
//!
//! Para os servidores **da VPS do SEELE de que esta conta é titular**, o
//! serviço de contas já tem a aparência real (2.0.5, `seele_contas::aparencia_real`):
//! o nome e as imagens que o `seeled` diz, levados pela frota.
//! [`Conta::trazer_aparencias_da_vps`] a lê e grava nos `conhecidos` do servidor
//! do mesmo código — o nome, o ícone PNG, o banner e o ícone animado —, e só
//! baixa a imagem cujo hash mudou: os arquivos dos `conhecidos` são o cache, e
//! o cartão os desenha antes de qualquer rede, sem piscar.
//!
//! # As rotas (servidas pelo `seele-contas` desde a 2.0.5)
//!
//! - `GET /v1/servidores-na-vps`, com a sessão: `{servidores: [{id,
//!   codigo_do_servidor, estado, aparencia_atual?}]}`; `aparencia_atual` é
//!   `{nome, icone, icone_animado, banner}`, cada imagem `{sha256, tipo,
//!   bytes, grande_demais?}` ou `null`.
//! - `GET /v1/servidores-na-vps/{id}/imagem/{sha256}`, com a sessão: os bytes.
//!
//! Um serviço sem `aparencia_atual` (anterior à 2.0.5) não muda nada aqui; uma
//! conta sem servidores na VPS recebe a lista vazia. Nada disso passa pelo fio
//! do servidor: o `seeled` 2.0.4 ou 2.0.5 não percebe diferença.
//!
//! # O servidor cego
//!
//! Os servidores da VPS são cegos (ADR 0076), e o que o cego protege é o
//! **conteúdo**: o texto, os anexos, a voz e a tela. O nome e o ícone do
//! servidor são metadados do servidor («cargos, permissões, convites, nomes de
//! canais e salas e os ícones continuam sendo do servidor»), que a frota já
//! leva ao serviço para o painel do titular. Esta leitura é a mesma do painel,
//! com a mesma sessão: só o titular a faz, e nada novo sai da VPS.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

use super::{Conta, ErroDaConta};
use crate::conhecidos::{Conhecidos, ImagemGrande};

/// Uma imagem citada pela aparência real.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ImagemNaVps {
    /// SHA-256 dos bytes, 64 hexadecimais minúsculos.
    pub sha256: String,
    /// O tipo, pelo que o serviço viu nos bytes.
    pub tipo: String,
    /// O tamanho.
    pub bytes: u64,
    /// Maior que o teto do serviço: ele guardou só a referência, sem bytes.
    #[serde(default)]
    pub grande_demais: bool,
}

/// A aparência real de um servidor na VPS.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct AparenciaNaVps {
    /// O nome.
    pub nome: String,
    /// O ícone (o PNG do protocolo, ou o que o servidor tiver).
    #[serde(default)]
    pub icone: Option<ImagemNaVps>,
    /// A versão animada do ícone.
    #[serde(default)]
    pub icone_animado: Option<ImagemNaVps>,
    /// O banner 3:1.
    #[serde(default)]
    pub banner: Option<ImagemNaVps>,
}

/// Um servidor na VPS de que a conta é titular.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ServidorNaVps {
    /// O id na frota (32 hexadecimais).
    pub id: String,
    /// O código do servidor (ADR 0069), quando a frota já o conhece.
    #[serde(default)]
    pub codigo_do_servidor: Option<String>,
    /// A aparência real, quando a frota já a levou.
    #[serde(default)]
    pub aparencia_atual: Option<AparenciaNaVps>,
}

#[derive(Deserialize)]
struct RespostaDosServidores {
    #[serde(default)]
    servidores: Vec<serde_json::Value>,
}

/// 32 hexadecimais minúsculos: o id de um servidor na frota.
fn id_valido(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// 64 hexadecimais minúsculos.
fn sha256_valido(texto: &str) -> bool {
    texto.len() == 64
        && texto
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// O código na forma de exibição, para comparar os dois lados.
fn codigo_normal(texto: &str) -> Option<String> {
    seele_proto::codigo_do_servidor::CodigoDoServidor::ler(texto)
        .ok()
        .map(|codigo| codigo.to_string())
}

/// O hash dos bytes guardados, para saber se a imagem mudou.
fn hash_de(bytes: &[u8]) -> String {
    seele_conta::imagens::sha256_hex(bytes)
}

/// O que fazer com uma imagem guardada, dado o que a aparência real diz.
enum Destino<'a> {
    /// A aparência não diz (sem bytes no serviço, ou um tipo que este lugar
    /// não guarda): fica o que está.
    Manter,
    /// O servidor não tem esta imagem: sai.
    Tirar,
    /// Esta é a imagem: baixa se o hash guardado for outro.
    Ter(&'a ImagemNaVps),
}

fn destino_da_imagem(imagem: Option<&ImagemNaVps>) -> Destino<'_> {
    match imagem {
        None => Destino::Tirar,
        Some(i) if i.grande_demais || !sha256_valido(&i.sha256) => Destino::Manter,
        Some(i) => Destino::Ter(i),
    }
}

/// O ícone dos `conhecidos` é o PNG do protocolo, até
/// [`seele_proto::control::MAX_SERVER_ICON_LEN`]: um ícone de outro tipo (um
/// GIF escolhido pelo painel) fica com o que estava, e a versão animada vem
/// pelo `icone_animado`.
fn destino_do_icone(imagem: Option<&ImagemNaVps>) -> Destino<'_> {
    match destino_da_imagem(imagem) {
        Destino::Ter(i)
            if i.tipo != "image/png"
                || i.bytes > seele_proto::control::MAX_SERVER_ICON_LEN as u64 =>
        {
            Destino::Manter
        }
        outro => outro,
    }
}

impl Conta {
    /// `GET /v1/servidores-na-vps`, **com a aparência real**: os servidores na
    /// VPS de que esta conta é titular, como o serviço os diz. Uma linha que
    /// não se lê (de um serviço mais novo, com outra forma) fica de fora, e as
    /// outras seguem. A mesma rota que [`Conta::servidores_na_vps`]
    /// (`super::vps`) lê para os cartões da tela inicial; esta leva as
    /// imagens, e aquela só o que entra no cartão.
    ///
    /// # Errors
    ///
    /// [`ErroDaConta`]: sem conta aberta, sem rede, sessão vencida.
    pub async fn aparencias_na_vps(&self) -> Result<Vec<ServidorNaVps>, ErroDaConta> {
        let sessao = self.sessao()?;
        let resposta = self
            .cliente()?
            .pedir_json::<RespostaDosServidores>(
                reqwest::Method::GET,
                "/v1/servidores-na-vps",
                None,
                &sessao,
            )
            .await;
        let resposta = self.vencida(resposta)?;
        Ok(resposta
            .servidores
            .into_iter()
            .filter_map(|linha| serde_json::from_value(linha).ok())
            .collect())
    }

    /// `GET /v1/servidores-na-vps/{id}/imagem/{sha256}`: os bytes de uma
    /// imagem da aparência real, conferidos contra o hash e o tipo pelos
    /// bytes.
    ///
    /// # Errors
    ///
    /// [`ErroDaConta::Servico`] com `pedido_invalido` (id ou hash fora da
    /// forma, nada vai à rede) ou `imagem_invalida` (os bytes não são o hash
    /// pedido, ou não são imagem); os do serviço, como vieram.
    pub async fn imagem_do_servidor_na_vps(
        &self,
        id: &str,
        sha256: &str,
    ) -> Result<Vec<u8>, ErroDaConta> {
        if !id_valido(id) || !sha256_valido(sha256) {
            return Err(ErroDaConta::Servico("pedido_invalido".to_owned()));
        }
        let sessao = self.sessao()?;
        let bytes = self
            .cliente()?
            .pedir_bytes_com_sessao(
                &format!("/v1/servidores-na-vps/{id}/imagem/{sha256}"),
                &sessao,
            )
            .await;
        let bytes = self.vencida(bytes)?;
        if hash_de(&bytes) != sha256 || seele_proto::imagem::sniff(&bytes).is_none() {
            return Err(ErroDaConta::Servico("imagem_invalida".to_owned()));
        }
        Ok(bytes)
    }

    /// **Grava nos `conhecidos` em `caminho` a aparência real dos servidores
    /// da VPS desta conta**: o nome, o ícone PNG, o banner e o ícone animado
    /// de cada servidor da lista cujo código é o de um servidor na VPS.
    /// Baixa só a imagem cujo hash guardado é outro; uma imagem que o
    /// servidor tirou sai. Não cria entrada: um servidor que este aparelho
    /// não tem na lista continua fora dela.
    ///
    /// Devolve os endereços (`alvo`) cujo cartão mudou, para a tela
    /// redesenhar só quando há o que mostrar.
    ///
    /// # Errors
    ///
    /// [`ErroDaConta`]: sem conta aberta, sem rede, sessão vencida, ou o
    /// disco que recusou ler ou gravar a lista. Uma imagem que não veio (não
    /// está no serviço, não confere) fica como estava, e o resto segue.
    pub async fn trazer_aparencias_da_vps(
        &self,
        caminho: &Path,
    ) -> Result<Vec<String>, ErroDaConta> {
        let servidores = self.aparencias_na_vps().await?;
        let disco = |erro: anyhow::Error| {
            tracing::warn!(erro = %format!("{erro:#}"), "os conhecidos não leram ou gravaram");
            ErroDaConta::Disco
        };
        let mut lista = Conhecidos::abrir(caminho.to_owned()).map_err(disco)?;
        let entradas = lista.listar();
        // Os bytes baixados nesta rodada, por hash: o mesmo servidor guardado
        // por dois endereços baixa cada imagem uma vez.
        let mut baixadas: BTreeMap<String, Option<Vec<u8>>> = BTreeMap::new();
        let mut mudaram = Vec::new();
        for servidor in &servidores {
            let (Some(codigo), Some(aparencia)) = (
                servidor
                    .codigo_do_servidor
                    .as_deref()
                    .and_then(codigo_normal),
                servidor.aparencia_atual.as_ref(),
            ) else {
                continue;
            };
            for entrada in entradas
                .iter()
                .filter(|e| e.codigo.as_deref().and_then(codigo_normal).as_deref() == Some(&codigo))
            {
                let alvo = entrada.alvo.as_str();
                let mut mudou = false;

                // O nome e o ícone PNG, juntos (é como a lista os anota).
                let nome = aparencia.nome.trim();
                let nome = (!nome.is_empty()).then_some(nome);
                let icone_guardado = entrada.icone.clone();
                let icone = match destino_do_icone(aparencia.icone.as_ref()) {
                    Destino::Manter => icone_guardado.clone(),
                    Destino::Tirar => None,
                    Destino::Ter(i)
                        if icone_guardado.as_deref().map(hash_de).as_deref()
                            == Some(i.sha256.as_str()) =>
                    {
                        icone_guardado.clone()
                    }
                    Destino::Ter(i) => self
                        .baixar(&servidor.id, i, &mut baixadas)
                        .await?
                        .or_else(|| icone_guardado.clone()),
                };
                let nome_final = nome.map(str::to_owned).or_else(|| entrada.nome.clone());
                if nome_final != entrada.nome || icone != icone_guardado {
                    lista
                        .anotar_aparencia(alvo, nome_final.as_deref(), icone.as_deref())
                        .map_err(disco)?;
                    mudou = true;
                }

                for (qual, imagem) in [
                    (ImagemGrande::Banner, aparencia.banner.as_ref()),
                    (ImagemGrande::IconeAnimado, aparencia.icone_animado.as_ref()),
                ] {
                    let guardada = lista.imagem(alvo, qual);
                    match destino_da_imagem(imagem) {
                        Destino::Manter => {}
                        Destino::Tirar => {
                            if guardada.is_some() {
                                lista.anotar_imagem(alvo, qual, None).map_err(disco)?;
                                mudou = true;
                            }
                        }
                        Destino::Ter(i) => {
                            if guardada.as_deref().map(hash_de).as_deref()
                                == Some(i.sha256.as_str())
                            {
                                continue;
                            }
                            if let Some(bytes) = self.baixar(&servidor.id, i, &mut baixadas).await?
                            {
                                lista
                                    .anotar_imagem(alvo, qual, Some(&bytes))
                                    .map_err(disco)?;
                                mudou = true;
                            }
                        }
                    }
                }
                if mudou {
                    mudaram.push(alvo.to_owned());
                }
            }
        }
        mudaram.sort();
        mudaram.dedup();
        Ok(mudaram)
    }

    /// Uma imagem da aparência real, uma vez por rodada. `None`: ela não veio
    /// (não está no serviço, ou não confere), e quem chamou fica com o que
    /// tinha. Sem rede ou sem sessão, a rodada para.
    async fn baixar(
        &self,
        id: &str,
        imagem: &ImagemNaVps,
        baixadas: &mut BTreeMap<String, Option<Vec<u8>>>,
    ) -> Result<Option<Vec<u8>>, ErroDaConta> {
        if let Some(ja) = baixadas.get(&imagem.sha256) {
            return Ok(ja.clone());
        }
        let bytes = match self.imagem_do_servidor_na_vps(id, &imagem.sha256).await {
            Ok(bytes) => Some(bytes),
            Err(erro @ (ErroDaConta::SemRede | ErroDaConta::SessaoVencida)) => return Err(erro),
            Err(erro) => {
                tracing::info!(%erro, "uma imagem da aparência real não veio");
                None
            }
        };
        baixadas.insert(imagem.sha256.clone(), bytes.clone());
        Ok(bytes)
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::conta::servidor_falso::ServidorFalso;
    use crate::conta::{ConfigDaConta, PARAMETROS};

    const ID: &str = "0123456789abcdef0123456789abcdef";

    fn conta(url: &str, pasta: &Path) -> Conta {
        let estado = serde_json::json!({ "url": url, "sessao": "s1" });
        std::fs::write(pasta.join(crate::conta::ARQUIVO), estado.to_string()).unwrap();
        Conta::abrir(ConfigDaConta {
            home: pasta.to_owned(),
            pasta_da_identidade: pasta.to_owned(),
            url: url.to_owned(),
            aparelho: "teste".to_owned(),
            parametros: PARAMETROS,
        })
        .unwrap()
    }

    /// Um GIF de verdade (1×1, um quadro), com um byte de cor que muda.
    fn gif(cor: u8) -> Vec<u8> {
        let mut g = b"GIF89a\x01\x00\x01\x00\x80\x00\x00".to_vec();
        g.extend_from_slice(&[cor, 0, 0, 0xff, 0xff, 0xff]);
        g.extend_from_slice(b",\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02D\x01\x00;");
        g
    }

    fn png(marca: u8) -> Vec<u8> {
        let mut p = b"\x89PNG\r\n\x1a\n".to_vec();
        p.extend_from_slice(&[0, 0, 0, 13, b'I', b'H', b'D', b'R', marca]);
        p
    }

    fn imagem(bytes: &[u8], tipo: &str) -> serde_json::Value {
        serde_json::json!({ "sha256": hash_de(bytes), "tipo": tipo, "bytes": bytes.len() })
    }

    /// A impressão de um servidor e o código dela.
    fn impressao() -> (String, String) {
        let impressao = "ab".repeat(32);
        let codigo =
            seele_proto::codigo_do_servidor::CodigoDoServidor::da_impressao_hex(&impressao)
                .unwrap()
                .to_string();
        (impressao, codigo)
    }

    /// Os conhecidos com o servidor guardado por `alvo`, com a impressão
    /// (como o app grava depois de entrar por um link, ou como a sincronia da
    /// conta grava agora).
    fn conhecidos_com(pasta: &Path, alvo: &str, impressao: &str) -> std::path::PathBuf {
        let caminho = pasta.join("conhecidos");
        let mut lista = Conhecidos::abrir(caminho.clone()).unwrap();
        lista.registrar(alvo, "", None).unwrap();
        lista
            .anotar_caminhos(alvo, &[], None, Some(impressao))
            .unwrap();
        lista.anotar_aparencia(alvo, Some("Velho"), None).unwrap();
        caminho
    }

    fn servir(servico: &ServidorFalso, codigo: &str, aparencia: serde_json::Value) {
        servico.responder(
            "/v1/servidores-na-vps",
            200,
            &serde_json::json!({ "servidores": [
                { "id": ID, "codigo_do_servidor": codigo, "estado": "no_ar", "aparencia_atual": aparencia },
            ]})
            .to_string(),
        );
    }

    fn rota(sha: &str) -> String {
        format!("/v1/servidores-na-vps/{ID}/imagem/{sha}")
    }

    /// **O defeito, reproduzido**: um servidor na lista que este aparelho
    /// nunca abriu (chegou pela conta) não tem banner guardado, e o cartão
    /// sai sem ele. Com a aparência real das contas, o banner, o ícone
    /// animado, o ícone e o nome chegam antes de qualquer entrada.
    #[tokio::test]
    async fn o_banner_da_vps_chega_antes_da_primeira_entrada() {
        let pasta = tempfile::tempdir().unwrap();
        let servico = ServidorFalso::subir().await;
        let conta = conta(&servico.url, pasta.path());
        let (impressao, codigo) = impressao();
        let alvo = "seele://esquiz0boys";
        let caminho = conhecidos_com(pasta.path(), alvo, &impressao);
        let antes = Conhecidos::abrir(caminho.clone()).unwrap();
        assert!(
            !antes.buscar(alvo).unwrap().tem_banner,
            "o defeito: sem banner antes de entrar"
        );

        let (banner, animado, icone) = (gif(1), gif(2), png(3));
        servir(
            &servico,
            &codigo,
            serde_json::json!({
                "nome": "esquiz0boys",
                "icone": imagem(&icone, "image/png"),
                "icone_animado": imagem(&animado, "image/gif"),
                "banner": imagem(&banner, "image/gif"),
            }),
        );
        for bytes in [&banner, &animado, &icone] {
            servico.responder_bytes(&rota(&hash_de(bytes)), 200, bytes);
        }

        let mudaram = conta.trazer_aparencias_da_vps(&caminho).await.unwrap();
        assert_eq!(mudaram, vec![alvo.to_owned()]);
        let depois = Conhecidos::abrir(caminho.clone()).unwrap();
        let entrada = depois.buscar(alvo).unwrap();
        assert!(entrada.tem_banner && entrada.tem_icone_animado);
        assert_eq!(entrada.nome.as_deref(), Some("esquiz0boys"));
        assert_eq!(entrada.icone.as_deref(), Some(icone.as_slice()));
        assert_eq!(depois.banner(alvo).as_deref(), Some(banner.as_slice()));
        assert_eq!(
            depois.icone_animado(alvo).as_deref(),
            Some(animado.as_slice())
        );
        assert!(servico
            .pedidos()
            .iter()
            .all(|p| p.com_sessao && p.metodo == "GET"));

        // Nada mudou: nenhuma imagem é baixada de novo, e o cartão não pisca.
        let antes_de_novo = servico.pedidos().len();
        assert!(conta
            .trazer_aparencias_da_vps(&caminho)
            .await
            .unwrap()
            .is_empty());
        assert_eq!(servico.pedidos().len(), antes_de_novo + 1, "só a lista");
    }

    /// **A aparência mudou pelo painel**: o banner novo substitui o guardado,
    /// e o servidor que tirou o ícone animado deixa de tê-lo no cartão.
    #[tokio::test]
    async fn o_banner_trocado_pelo_painel_atualiza_e_o_tirado_sai() {
        let pasta = tempfile::tempdir().unwrap();
        let servico = ServidorFalso::subir().await;
        let conta = conta(&servico.url, pasta.path());
        let (impressao, codigo) = impressao();
        let alvo = "216.238.100.11:9000";
        let caminho = conhecidos_com(pasta.path(), alvo, &impressao);
        {
            let mut lista = Conhecidos::abrir(caminho.clone()).unwrap();
            lista
                .anotar_imagem(alvo, ImagemGrande::Banner, Some(&gif(1)))
                .unwrap();
            lista
                .anotar_imagem(alvo, ImagemGrande::IconeAnimado, Some(&gif(2)))
                .unwrap();
        }
        let novo = gif(9);
        servir(
            &servico,
            &codigo,
            serde_json::json!({
                "nome": "Velho", "icone": null, "icone_animado": null,
                "banner": imagem(&novo, "image/gif"),
            }),
        );
        servico.responder_bytes(&rota(&hash_de(&novo)), 200, &novo);
        assert_eq!(
            conta.trazer_aparencias_da_vps(&caminho).await.unwrap(),
            vec![alvo.to_owned()]
        );
        let lista = Conhecidos::abrir(caminho).unwrap();
        assert_eq!(lista.banner(alvo).as_deref(), Some(novo.as_slice()));
        assert!(!lista.buscar(alvo).unwrap().tem_icone_animado);
    }

    /// Uma imagem que não confere com o hash, ou grande demais para o
    /// serviço (sem bytes), deixa o que estava guardado; um serviço anterior
    /// à 2.0.5 (sem `aparencia_atual`) não muda nada; e um servidor de outro
    /// código não toca neste cartão.
    #[tokio::test]
    async fn o_que_nao_confere_ou_nao_veio_nao_apaga_o_guardado() {
        let pasta = tempfile::tempdir().unwrap();
        let servico = ServidorFalso::subir().await;
        let conta = conta(&servico.url, pasta.path());
        let (impressao, codigo) = impressao();
        let alvo = "216.238.100.11:9000";
        let caminho = conhecidos_com(pasta.path(), alvo, &impressao);
        let guardado = gif(1);
        Conhecidos::abrir(caminho.clone())
            .unwrap()
            .anotar_imagem(alvo, ImagemGrande::Banner, Some(&guardado))
            .unwrap();

        // Os bytes servidos não são o hash citado.
        let citado = gif(7);
        servir(
            &servico,
            &codigo,
            serde_json::json!({ "nome": "Velho", "banner": imagem(&citado, "image/gif"),
                "icone_animado": { "sha256": "cd".repeat(32), "tipo": "image/gif", "bytes": 99_000_000, "grande_demais": true } }),
        );
        servico.responder_bytes(&rota(&hash_de(&citado)), 200, &gif(8));
        assert!(conta
            .trazer_aparencias_da_vps(&caminho)
            .await
            .unwrap()
            .is_empty());
        assert_eq!(
            Conhecidos::abrir(caminho.clone())
                .unwrap()
                .banner(alvo)
                .as_deref(),
            Some(guardado.as_slice())
        );
        // A grande demais nem é pedida: o serviço não tem os bytes.
        let grande = rota(&"cd".repeat(32));
        assert!(
            servico.pedidos().iter().all(|p| p.caminho != grande),
            "a imagem grande demais não vai à rede: {:?}",
            servico.pedidos()
        );

        // O serviço de antes: sem `aparencia_atual`.
        servico.responder(
            "/v1/servidores-na-vps",
            200,
            &serde_json::json!({ "servidores": [{ "id": ID, "codigo_do_servidor": codigo, "estado": "no_ar" }] }).to_string(),
        );
        assert!(conta
            .trazer_aparencias_da_vps(&caminho)
            .await
            .unwrap()
            .is_empty());

        // Outro código.
        let outro =
            seele_proto::codigo_do_servidor::CodigoDoServidor::da_impressao_hex(&"cd".repeat(32))
                .unwrap()
                .to_string();
        servir(
            &servico,
            &outro,
            serde_json::json!({ "nome": "Outro", "banner": null }),
        );
        assert!(conta
            .trazer_aparencias_da_vps(&caminho)
            .await
            .unwrap()
            .is_empty());
        let lista = Conhecidos::abrir(caminho).unwrap();
        assert_eq!(lista.banner(alvo).as_deref(), Some(guardado.as_slice()));
        assert_eq!(lista.buscar(alvo).unwrap().nome.as_deref(), Some("Velho"));
    }

    /// Uma conta sem servidores na VPS (ou um serviço sem a rota, 404) não
    /// muda nada e não quebra a tela; a sessão vencida volta como tal.
    #[tokio::test]
    async fn sem_servidores_na_vps_nada_muda() {
        let pasta = tempfile::tempdir().unwrap();
        let servico = ServidorFalso::subir().await;
        let conta = conta(&servico.url, pasta.path());
        let (impressao, _) = impressao();
        let caminho = conhecidos_com(pasta.path(), "a:1", &impressao);
        servico.responder("/v1/servidores-na-vps", 200, r#"{"servidores":[]}"#);
        assert!(conta
            .trazer_aparencias_da_vps(&caminho)
            .await
            .unwrap()
            .is_empty());
        servico.responder(
            "/v1/servidores-na-vps",
            404,
            r#"{"erro":"rota_desconhecida"}"#,
        );
        assert!(conta.trazer_aparencias_da_vps(&caminho).await.is_err());
    }

    /// Nada vai à rede com um id ou um hash fora da forma.
    #[tokio::test]
    async fn id_ou_hash_fora_da_forma_nao_vao_a_rede() {
        let pasta = tempfile::tempdir().unwrap();
        let servico = ServidorFalso::subir().await;
        let conta = conta(&servico.url, pasta.path());
        for (id, sha) in [
            ("../x", "ab".repeat(32)),
            (ID, "AB".repeat(32)),
            (ID, "ab".to_owned()),
        ] {
            assert_eq!(
                conta.imagem_do_servidor_na_vps(id, &sha).await,
                Err(ErroDaConta::Servico("pedido_invalido".to_owned()))
            );
        }
        assert!(servico.pedidos().is_empty());
    }
}
