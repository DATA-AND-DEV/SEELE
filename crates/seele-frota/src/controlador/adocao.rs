//! **Adotar um host que já existe** (`seele-frota adotar-host`): a VPS do
//! dono entra na frota sem a Vultr.
//!
//! O pedido à Vultr faz duas coisas: anota o host no banco com uma ficha de
//! registro sorteada e manda o cloud-init com essa ficha. A adoção faz as
//! mesmas duas, por outro caminho:
//!
//! 1. anota o host com o IP já sabido, a ficha e a marca **do dono**
//!    ([`super::banco::Host::do_dono`]);
//! 2. devolve o mesmo provisionamento do cloud-init como um script de shell
//!    ([`crate::cloud_init::gerar_script`]), que o operador leva ao host e
//!    roda como root.
//!
//! Daí em diante o host segue o caminho de qualquer outro: o
//! [`super::Controlador::passo`] registra pela prova da ficha (pelo IP
//! anotado, sem perguntar à Vultr), fixa o alfinete do agente e lê a carga. A
//! diferença é que o controlador **nunca o devolve**: nem vazio, nem sem
//! registrar.
//!
//! Adotar de novo um host que ainda não registrou sorteia outra ficha e
//! escreve outro script (o de antes deixa de valer). Um host já registrado
//! não é adotado de novo: ele já está na frota.

use std::net::IpAddr;
use std::ops::RangeInclusive;

use super::banco::{Banco, EstadoDoHost};
use crate::cloud_init::{self, ParaOCloudInit};
use crate::tls::{self, Alfinete};

/// O que a adoção precisa saber.
#[derive(Debug, Clone)]
pub struct Adocao {
    /// O IP por onde o controlador fala com o agente (o IPv4 público do
    /// host, de preferência: é ele que entra no convite dos servidores).
    pub ip: IpAddr,
    /// A porta TCP do agente.
    pub porta_do_agente: u16,
    /// A faixa UDP dos servidores.
    pub portas: RangeInclusive<u16>,
    /// O IP de onde o controlador fala, para o firewall do host.
    pub ip_do_controlador: Option<IpAddr>,
    /// O pacote: uma URL HTTPS, ou o caminho absoluto no host do `.tar.gz`
    /// copiado antes.
    pub pacote: String,
    /// O SHA-256 do pacote, 64 hex.
    pub sha256_do_pacote: String,
}

/// O host anotado, e o script que o provisiona.
pub struct Adotado {
    /// O id do host no banco (`dono-<ip>`).
    pub id: String,
    /// Se o host já estava anotado (e a ficha foi trocada).
    pub de_novo: bool,
    /// O script. **Tem a ficha**: só para um arquivo `0600`.
    pub script: String,
}

impl std::fmt::Debug for Adotado {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Adotado")
            .field("id", &self.id)
            .field("de_novo", &self.de_novo)
            .finish_non_exhaustive()
    }
}

/// O id de um host adotado: `dono-` e o IP com `-` no lugar de `.` e `:`.
#[must_use]
pub fn id_do_adotado(ip: IpAddr) -> String {
    format!("dono-{}", ip.to_string().replace(['.', ':'], "-"))
}

/// Anota o host e escreve o script. Ver o módulo.
///
/// # Errors
///
/// A frase, sem segredo: o pacote ou o SHA-256 não serve, o host já está
/// registrado, o IP já é de um host da Vultr, ou o banco recusou.
pub fn adotar(
    banco: &Banco,
    controlador: Alfinete,
    a: &Adocao,
    agora: u64,
) -> Result<Adotado, String> {
    let mut ficha = [0u8; 32];
    getrandom::fill(&mut ficha).map_err(|e| format!("sortear a ficha: {e}"))?;
    let script = cloud_init::gerar_script(&ParaOCloudInit {
        controlador,
        ficha,
        ip_do_controlador: a.ip_do_controlador,
        porta_do_agente: a.porta_do_agente,
        portas: a.portas.clone(),
        url_do_pacote: a.pacote.clone(),
        sha256_do_pacote: a.sha256_do_pacote.clone(),
    })
    .map_err(|e| e.to_string())?;
    let id = id_do_adotado(a.ip);
    let ip = a.ip.to_string();
    let hosts = banco.hosts().map_err(|e| format!("o banco: {e}"))?;
    if let Some(outro) = hosts
        .iter()
        .find(|h| h.id != id && h.ip.as_deref() == Some(ip.as_str()))
    {
        return Err(format!(
            "o IP {ip} já é do host {} da frota; nada foi anotado",
            outro.id
        ));
    }
    let de_novo = match hosts.iter().find(|h| h.id == id) {
        None => {
            banco
                .adotar_host(&id, &ip, a.porta_do_agente, &tls::hex(&ficha), agora)
                .map_err(|e| format!("o banco: {e}"))?;
            false
        }
        Some(h) if h.estado == EstadoDoHost::NoAr => {
            return Err(format!(
                "o host {id} já está registrado na frota; não há o que adotar"
            ));
        }
        Some(_) => {
            let trocou = banco
                .nova_ficha_do_adotado(&id, &tls::hex(&ficha))
                .map_err(|e| format!("o banco: {e}"))?;
            if !trocou {
                return Err(format!("o host {id} existe e não é do dono"));
            }
            true
        }
    };
    Ok(Adotado {
        id,
        de_novo,
        script,
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    fn adocao() -> Adocao {
        Adocao {
            ip: "203.0.113.11".parse().unwrap(),
            porta_do_agente: 8443,
            portas: 9000..=9499,
            ip_do_controlador: Some("198.51.100.4".parse().unwrap()),
            pacote: "/root/seele-frota-linux-x86_64.tar.gz".into(),
            sha256_do_pacote: "ab".repeat(32),
        }
    }

    fn ficha_do(script: &str) -> String {
        script
            .lines()
            .find_map(|l| l.strip_prefix("SEELE_FROTA_FICHA="))
            .unwrap()
            .to_owned()
    }

    #[test]
    fn anota_o_host_do_dono_com_a_ficha_do_script() {
        let b = Banco::em_memoria().unwrap();
        let a = adotar(&b, Alfinete([7; 32]), &adocao(), 100).unwrap();
        assert_eq!(a.id, "dono-203-0-113-11");
        assert!(!a.de_novo);
        let h = b.host(&a.id).unwrap().unwrap();
        assert!(h.do_dono);
        assert_eq!(h.estado, EstadoDoHost::Pedido);
        assert_eq!(h.ip.as_deref(), Some("203.0.113.11"));
        assert_eq!(h.porta_do_agente, 8443);
        assert_eq!(h.ficha.as_deref(), Some(ficha_do(&a.script).as_str()));
        assert!(a
            .script
            .contains(&format!("SEELE_FROTA_CONTROLADOR={}", "07".repeat(32))));
        // O Debug não mostra o script (nem a ficha dentro dele).
        assert!(!format!("{a:?}").contains(&ficha_do(&a.script)));
    }

    #[test]
    fn adotar_de_novo_troca_a_ficha_e_registrado_nao_se_adota() {
        let b = Banco::em_memoria().unwrap();
        let primeira = adotar(&b, Alfinete([7; 32]), &adocao(), 100).unwrap();
        let segunda = adotar(&b, Alfinete([7; 32]), &adocao(), 200).unwrap();
        assert!(segunda.de_novo);
        assert_ne!(ficha_do(&primeira.script), ficha_do(&segunda.script));
        let h = b.host(&segunda.id).unwrap().unwrap();
        assert_eq!(h.ficha.as_deref(), Some(ficha_do(&segunda.script).as_str()));
        assert_eq!(b.hosts().unwrap().len(), 1);

        b.host_registrado(&segunda.id, "203.0.113.11", &"cd".repeat(32))
            .unwrap();
        let erro = adotar(&b, Alfinete([7; 32]), &adocao(), 300).unwrap_err();
        assert!(erro.contains("já está registrado"), "{erro}");
    }

    #[test]
    fn recusa_o_ip_de_um_host_da_vultr_e_o_pacote_torto() {
        let b = Banco::em_memoria().unwrap();
        b.novo_host("vultr-1", 8443, &"11".repeat(32), 1).unwrap();
        b.host_registrado("vultr-1", "203.0.113.11", &"cd".repeat(32))
            .unwrap();
        let erro = adotar(&b, Alfinete([7; 32]), &adocao(), 100).unwrap_err();
        assert!(erro.contains("vultr-1"), "{erro}");

        let b = Banco::em_memoria().unwrap();
        let mut a = adocao();
        a.pacote = "pacote.tar.gz".into();
        assert!(adotar(&b, Alfinete([7; 32]), &a, 100).is_err());
        assert!(b.hosts().unwrap().is_empty(), "nada anotado");
    }

    #[test]
    fn o_id_do_ipv6() {
        assert_eq!(
            id_do_adotado("2001:db8::1".parse().unwrap()),
            "dono-2001-db8--1"
        );
    }
}
