use std::sync::Arc;

use database::PgPool;
use email::Mailer;
use queue::EngineClient;

use crate::config::AuthConfig;

pub struct AppState {
    pub db: PgPool,
    pub timescale: PgPool,
    pub engine: EngineClient,
    pub http: reqwest::Client,
    pub mailer: Arc<Mailer>,
    pub auth: AuthConfig,
}
