//! Transactional e-mail behind a small port.
//!
//! The rest of the server never knows which provider is in use: development
//! points at Mailpit, production at the SES SMTP endpoint (or any relay).

use async_trait::async_trait;
use lettre::message::{Mailbox, MultiPart};
use lettre::transport::smtp::AsyncSmtpTransport;
use lettre::{AsyncTransport, Message, Tokio1Executor};
use thiserror::Error;

/// Failures raised while building or sending a message.
#[derive(Debug, Error)]
pub enum MailError {
    #[error("invalid SMTP url")]
    Url,
    #[error("invalid sender address")]
    From,
    #[error("invalid recipient address")]
    Address,
    #[error("message could not be built: {0}")]
    Build(String),
    #[error("smtp transport failed: {0}")]
    Transport(String),
}

/// A message with a plain-text body and an optional HTML alternative.
#[derive(Debug, Clone)]
pub struct Email {
    pub to: String,
    pub subject: String,
    pub text: String,
    pub html: Option<String>,
}

/// Delivers one message. Implementations must be safe to share.
#[async_trait]
pub trait Mailer: Send + Sync {
    async fn send(&self, email: Email) -> Result<(), MailError>;
}

/// SMTP adapter: Mailpit locally, any relay in production.
pub struct SmtpMailer {
    transport: AsyncSmtpTransport<Tokio1Executor>,
    from: Mailbox,
}

impl SmtpMailer {
    /// Builds the adapter from an `smtp://` or `smtps://` URL and a `From` header.
    pub fn from_url(url: &str, from: &str) -> Result<Self, MailError> {
        let transport = AsyncSmtpTransport::<Tokio1Executor>::from_url(url)
            .map_err(|_| MailError::Url)?
            .build();
        let from = from.parse().map_err(|_| MailError::From)?;

        Ok(Self { transport, from })
    }
}

#[async_trait]
impl Mailer for SmtpMailer {
    async fn send(&self, email: Email) -> Result<(), MailError> {
        let to: Mailbox = email.to.parse().map_err(|_| MailError::Address)?;
        let builder = Message::builder()
            .from(self.from.clone())
            .to(to)
            .subject(email.subject);

        let message = match email.html {
            Some(html) => builder
                .multipart(MultiPart::alternative_plain_html(email.text, html))
                .map_err(|err| MailError::Build(err.to_string()))?,
            None => builder
                .body(email.text)
                .map_err(|err| MailError::Build(err.to_string()))?,
        };

        self.transport
            .send(message)
            .await
            .map_err(|err| MailError::Transport(err.to_string()))?;

        tracing::info!("mail sent");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::{MailError, SmtpMailer};

    #[test]
    fn rejects_invalid_urls() {
        assert!(matches!(
            SmtpMailer::from_url("not-a-url", "Raskol <no-reply@raskol.dev>"),
            Err(MailError::Url)
        ));
    }

    #[test]
    fn rejects_invalid_sender() {
        assert!(matches!(
            SmtpMailer::from_url("smtp://127.0.0.1:1025", "not an address"),
            Err(MailError::From)
        ));
    }

    #[test]
    fn accepts_a_mailpit_url() {
        assert!(
            SmtpMailer::from_url("smtp://127.0.0.1:1025", "Raskol <no-reply@raskol.dev>").is_ok()
        );
    }
}
