use common::env::{var, var_or};

#[derive(Clone)]
pub struct OAuthProvider {
    pub client_id: String,
    pub client_secret: String,
}

#[derive(Clone)]
pub struct Config {
    pub port: u16,
    pub redis_url: String,
    pub database_url: String,
    pub engine_timeout_ms: u64,
    pub allowed_origins: Vec<String>,
    pub auth: AuthConfig,
}

#[derive(Clone)]
pub struct AuthConfig {
    pub secret: String,
    pub base_url: String,
    pub cookie_domain: Option<String>,
    pub trusted_origins: Vec<String>,
    pub github: Option<OAuthProvider>,
    pub google: Option<OAuthProvider>,
}

const DEV_SECRET: &str = "better-auth-secret-123456789";

fn provider(id: &str, secret: &str) -> Option<OAuthProvider> {
    Some(OAuthProvider {
        client_id: var(id)?,
        client_secret: var(secret)?,
    })
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        let mut allowed_origins = vec!["http://localhost:3000".to_string(), "http://web:3000".to_string()];
        if let Some(frontend) = var("FRONTEND_URL_DEPLOYED") {
            allowed_origins.insert(0, frontend.trim_end_matches('/').to_string());
        }

        let port = var_or("PORT", "3001").parse()?;
        let base_url = var_or("BETTER_AUTH_URL", &format!("http://localhost:{port}"))
            .trim_end_matches('/')
            .to_string();

        let mut trusted_origins = allowed_origins.clone();
        if let Ok(u) = url::Url::parse(&base_url) {
            trusted_origins.push(u.origin().ascii_serialization());
        }

        let secret = var("BETTER_AUTH_SECRET").unwrap_or_else(|| {
            tracing::warn!("BETTER_AUTH_SECRET is not set, using an insecure development secret");
            DEV_SECRET.to_string()
        });

        Ok(Self {
            port,
            redis_url: common::env::require("REDIS_URL"),
            database_url: common::env::require("DATABASE_URL"),
            engine_timeout_ms: var_or("ENGINE_TIMEOUT_MS", "10000").parse()?,
            allowed_origins,
            auth: AuthConfig {
                secret,
                base_url,
                cookie_domain: var("AUTH_COOKIE_DOMAIN"),
                trusted_origins,
                github: provider("GITHUB_CLIENT_ID", "GITHUB_CLIENT_SECRET"),
                google: provider("GOOGLE_CLIENT_ID", "GOOGLE_CLIENT_SECRET"),
            },
        })
    }
}
