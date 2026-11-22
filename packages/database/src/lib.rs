pub mod auth;
pub mod markets;
pub mod timescale;

use std::time::Duration;

use chrono::{NaiveDateTime, Utc};
use sqlx::postgres::PgPoolOptions;
pub use sqlx::PgPool;

pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

pub async fn connect(database_url: &str, max_connections: u32) -> sqlx::Result<PgPool> {
    PgPoolOptions::new()
        .max_connections(max_connections)
        .acquire_timeout(Duration::from_secs(10))
        .connect(database_url)
        .await
}

pub async fn connect_from_env(max_connections: u32) -> anyhow::Result<PgPool> {
    let url = std::env::var("DATABASE_URL").map_err(|_| anyhow::anyhow!("DATABASE_URL is not set"))?;
    Ok(connect(&url, max_connections).await?)
}

pub async fn migrate(pool: &PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    MIGRATOR.run(pool).await
}

pub async fn ping(pool: &PgPool) -> sqlx::Result<()> {
    sqlx::query("SELECT 1").execute(pool).await.map(|_| ())
}

pub fn now() -> NaiveDateTime {
    let now = Utc::now().naive_utc();
    now - Duration::from_nanos(u64::from(now.and_utc().timestamp_subsec_nanos() % 1_000_000))
}
