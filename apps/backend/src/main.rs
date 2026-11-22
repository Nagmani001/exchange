mod auth;
mod body;
mod config;
mod error;
mod routes;
mod state;

use std::sync::Arc;
use std::time::Duration;

use actix_cors::Cors;
use actix_web::{http, middleware, web, App, HttpServer};
use config::Config;
use email::{EmailConfig, Mailer};
use queue::EngineClient;
use state::AppState;

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    common::env::bootstrap();
    let config = match Config::from_env() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("invalid configuration: {e:#}");
            std::process::exit(1);
        }
    };

    let state = match connect(&config).await {
        Ok(s) => {
            tracing::info!("connected to auxiliary services");
            web::Data::new(s)
        }
        Err(e) => {
            eprintln!("failed to connect to auxiliary services: {e:#}");
            std::process::exit(1);
        }
    };

    let origins = config.allowed_origins.clone();
    let port = config.port;
    let log_requests = common::env::var("LOG_REQUESTS").is_some_and(|v| v != "0" && v != "false");
    tracing::info!("server running on port {port}");

    HttpServer::new(move || {
        let mut cors = Cors::default()
            .allowed_methods([
                http::Method::GET,
                http::Method::POST,
                http::Method::PUT,
                http::Method::DELETE,
            ])
            .allow_any_header()
            .supports_credentials();
        for origin in &origins {
            cors = cors.allowed_origin(origin);
        }
        App::new()
            .app_data(state.clone())
            .wrap(middleware::Condition::new(
                log_requests,
                middleware::Logger::new("%r %s %Dms").exclude("/health"),
            ))
            .wrap(cors)
            .configure(auth::configure)
            .configure(routes::configure)
    })
    .bind(("0.0.0.0", port))?
    .shutdown_timeout(5)
    .run()
    .await
}

async fn connect(config: &Config) -> anyhow::Result<AppState> {
    let db = database::connect(&config.database_url, 10).await?;
    database::ping(&db).await?;

    let engine =
        EngineClient::connect(&config.redis_url, Duration::from_millis(config.engine_timeout_ms)).await?;
    engine.queue().ping().await?;

    let timescale = database::timescale::connect_from_env(5).await?;
    database::ping(&timescale).await?;

    let mailer = Mailer::new(EmailConfig::from_env())?;
    if !mailer.is_configured() {
        tracing::warn!("email is not configured (set RESEND_API_KEY or SMTP_HOST/SMTP_PORT)");
    }

    Ok(AppState {
        db,
        timescale,
        engine,
        http: reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            .build()?,
        mailer: Arc::new(mailer),
        auth: config.auth.clone(),
    })
}
