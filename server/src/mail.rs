//! Outgoing mail over SMTP (`SMTP_*`), used for password reset codes and the settings page's test
//! mail. Without SMTP settings the app runs without mail and hides what needs it.

use std::sync::Mutex;

use lettre::{
    AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor,
    message::{Mailbox, header::ContentType},
    transport::smtp::authentication::Credentials,
};

#[derive(Clone, Debug)]
pub struct SmtpConfig {
    pub host: String,
    pub port: u16,
    pub username: Option<String>,
    pub password: Option<String>,
    /// Sender, e.g. `rusteck <noreply@example.com>`.
    pub from: String,
    /// `starttls` (default, port 587), `tls` (port 465) or `none` (local relays only).
    pub security: String,
}

/// A sent message, as kept by [`Mailer::memory`].
#[derive(Clone, Debug)]
pub struct Sent {
    pub to: String,
    pub subject: String,
    pub body: String,
}

pub struct Mailer {
    from: Mailbox,
    host: String,
    transport: Transport,
}

impl std::fmt::Debug for Mailer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Mailer").field("host", &self.host).field("from", &self.from.to_string()).finish()
    }
}

enum Transport {
    Smtp(AsyncSmtpTransport<Tokio1Executor>),
    /// Keeps messages instead of sending them, for tests.
    Memory(Mutex<Vec<Sent>>),
}

impl Mailer {
    pub fn smtp(c: &SmtpConfig) -> anyhow::Result<Self> {
        let builder = match c.security.as_str() {
            "tls" => AsyncSmtpTransport::<Tokio1Executor>::relay(&c.host)?,
            "none" => AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(&c.host),
            "starttls" | "" => AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&c.host)?,
            other => anyhow::bail!("SMTP_SECURITY must be starttls, tls or none, not {other}"),
        };
        let mut builder = builder.port(c.port);
        if let (Some(user), Some(pass)) = (&c.username, &c.password) {
            builder = builder.credentials(Credentials::new(user.clone(), pass.clone()));
        }
        Ok(Self {
            from: c.from.parse()?,
            host: format!("{}:{}", c.host, c.port),
            transport: Transport::Smtp(builder.build()),
        })
    }

    pub fn memory(from: &str) -> Self {
        Self {
            from: from.parse().expect("valid sender"),
            host: "memory".into(),
            transport: Transport::Memory(Mutex::default()),
        }
    }

    /// Where mail goes, for the settings page.
    pub fn host(&self) -> &str {
        &self.host
    }

    pub fn from(&self) -> String {
        self.from.to_string()
    }

    pub async fn send(&self, to: &str, subject: &str, body: String) -> anyhow::Result<()> {
        match &self.transport {
            Transport::Smtp(smtp) => {
                let message = Message::builder()
                    .from(self.from.clone())
                    .to(to.parse()?)
                    .subject(subject)
                    .header(ContentType::TEXT_PLAIN)
                    .body(body)?;
                smtp.send(message).await?;
            }
            Transport::Memory(outbox) => {
                to.parse::<Mailbox>()?;
                outbox.lock().expect("outbox").push(Sent { to: to.into(), subject: subject.into(), body });
            }
        }
        Ok(())
    }

    /// Messages kept by a memory mailer.
    pub fn outbox(&self) -> Vec<Sent> {
        match &self.transport {
            Transport::Memory(outbox) => outbox.lock().expect("outbox").clone(),
            Transport::Smtp(_) => Vec::new(),
        }
    }
}
