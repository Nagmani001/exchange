pub mod templates;

use lettre::message::header::ContentType;
use lettre::transport::smtp::authentication::Credentials;
use lettre::transport::smtp::client::{Tls, TlsParameters};
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};

const RESEND_URL: &str = "https://api.resend.com/emails";
const DEFAULT_RESEND_FROM: &str = "Nagmani <nagmani@email.nagmaniupadhyay.com.np>";
const DEFAULT_SMTP_FROM: &str = "noreply@example.com";

#[derive(Debug, Clone)]
pub struct SmtpConfig {
    pub host: String,
    pub port: u16,
    pub user: Option<String>,
    pub password: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct EmailConfig {
    pub resend_api_key: Option<String>,
    pub smtp: Option<SmtpConfig>,
    pub from: Option<String>,
}

impl EmailConfig {
    pub fn from_env() -> Self {
        let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
        let smtp = match (env("SMTP_HOST"), env("SMTP_PORT").and_then(|p| p.parse().ok())) {
            (Some(host), Some(port)) => Some(SmtpConfig {
                host,
                port,
                user: env("SMTP_USER"),
                password: env("SMTP_PASSWORD"),
            }),
            _ => None,
        };
        Self {
            resend_api_key: env("RESEND_API_KEY"),
            smtp,
            from: env("EMAIL_FROM"),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum EmailError {
    #[error("invalid email address or message: {0}")]
    Message(String),
    #[error("smtp error: {0}")]
    Smtp(#[from] lettre::transport::smtp::Error),
    #[error("resend request failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("resend rejected the email ({status}): {body}")]
    Resend { status: u16, body: String },
}

enum Backend {
    Resend {
        client: reqwest::Client,
        api_key: String,
    },
    Smtp(AsyncSmtpTransport<Tokio1Executor>),
    None,
}

pub struct Mailer {
    backend: Backend,
    from: String,
}

impl Mailer {
    pub fn new(config: EmailConfig) -> Result<Self, EmailError> {
        if let Some(api_key) = config.resend_api_key {
            return Ok(Self {
                backend: Backend::Resend {
                    client: reqwest::Client::new(),
                    api_key,
                },
                from: config.from.unwrap_or_else(|| DEFAULT_RESEND_FROM.into()),
            });
        }

        if let Some(smtp) = config.smtp {
            let tls = TlsParameters::builder(smtp.host.clone())
                .dangerous_accept_invalid_certs(true)
                .build()
                .map_err(EmailError::Smtp)?;
            let mut builder = AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(&smtp.host)
                .port(smtp.port)
                .tls(Tls::Opportunistic(tls));
            if let Some(user) = smtp.user {
                builder = builder.credentials(Credentials::new(user, smtp.password.unwrap_or_default()));
            }
            return Ok(Self {
                backend: Backend::Smtp(builder.build()),
                from: config.from.unwrap_or_else(|| DEFAULT_SMTP_FROM.into()),
            });
        }

        Ok(Self {
            backend: Backend::None,
            from: config.from.unwrap_or_else(|| DEFAULT_SMTP_FROM.into()),
        })
    }

    pub fn is_configured(&self) -> bool {
        !matches!(self.backend, Backend::None)
    }

    pub async fn send(&self, to: &str, subject: &str, html: &str) -> Result<(), EmailError> {
        match &self.backend {
            Backend::Resend { client, api_key } => {
                let res = client
                    .post(RESEND_URL)
                    .bearer_auth(api_key)
                    .json(&serde_json::json!({
                        "from": self.from,
                        "to": to,
                        "subject": subject,
                        "html": html,
                    }))
                    .send()
                    .await?;
                if !res.status().is_success() {
                    let status = res.status().as_u16();
                    let body = res.text().await.unwrap_or_default();
                    return Err(EmailError::Resend { status, body });
                }
                Ok(())
            }
            Backend::Smtp(transport) => {
                let message = Message::builder()
                    .from(
                        self.from
                            .parse()
                            .map_err(|e| EmailError::Message(format!("{e}")))?,
                    )
                    .to(to.parse().map_err(|e| EmailError::Message(format!("{e}")))?)
                    .subject(subject)
                    .header(ContentType::TEXT_HTML)
                    .body(html.to_string())
                    .map_err(|e| EmailError::Message(e.to_string()))?;
                transport.send(message).await?;
                Ok(())
            }
            Backend::None => {
                tracing::error!("error sending email, neither smtp nor resend is configured");
                Ok(())
            }
        }
    }
}
