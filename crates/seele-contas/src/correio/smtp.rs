//! O envio por SMTP (a fazer).

/// Como o SMTP fala TLS.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModoTls {
    /// TLS desde o primeiro byte (porta 465).
    Implicito,
}

/// Um servidor SMTP.
#[derive(Debug, Clone)]
pub struct Smtp;
