use std::time::Duration;

use chrono::{DateTime, Utc};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};

use crate::PgPool;

pub async fn connect_from_env(max_connections: u32) -> sqlx::Result<PgPool> {
    let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let mut opts = PgConnectOptions::new()
        .host(&env("TIMESCALE_HOST").unwrap_or_else(|| "localhost".into()))
        .port(env("TIMESCALE_PORT").and_then(|p| p.parse().ok()).unwrap_or(5433));
    if let Some(user) = env("TIMESCALE_USER") {
        opts = opts.username(&user);
    }
    if let Some(password) = env("TIMESCALE_PASSWORD") {
        opts = opts.password(&password);
    }
    if let Some(db) = env("TIMESCALE_DATABASE") {
        opts = opts.database(&db);
    }
    PgPoolOptions::new()
        .max_connections(max_connections)
        .acquire_timeout(Duration::from_secs(10))
        .connect_with(opts)
        .await
}

pub struct Trade<'a> {
    pub time: DateTime<Utc>,
    pub market: &'a str,
    pub price: f64,
    pub quantity: f64,
    pub quote_quantity: f64,
}

pub async fn insert_trade(pool: &PgPool, t: &Trade<'_>) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO trades (time, market, price, quantity, quote_quantity) VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(t.time)
    .bind(t.market)
    .bind(t.price)
    .bind(t.quantity)
    .bind(t.quote_quantity)
    .execute(pool)
    .await
    .map(|_| ())
}

#[derive(Debug, sqlx::FromRow)]
pub struct KlineRow {
    pub bucket: DateTime<Utc>,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: f64,
    pub quote_volume: f64,
    pub trades: i64,
}

pub async fn klines(
    pool: &PgPool,
    bucket: &str,
    market: &str,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
) -> sqlx::Result<Vec<KlineRow>> {
    sqlx::query_as(
        r#"
        SELECT
          time_bucket($1::interval, time) AS bucket,
          first(price, time)  AS open,
          max(price)          AS high,
          min(price)          AS low,
          last(price, time)   AS close,
          sum(quantity)       AS volume,
          sum(quote_quantity) AS quote_volume,
          count(*)            AS trades
        FROM trades
        WHERE market = $2 AND time >= $3 AND time <= $4
        GROUP BY bucket
        ORDER BY bucket ASC
        "#,
    )
    .bind(bucket)
    .bind(market)
    .bind(start)
    .bind(end)
    .fetch_all(pool)
    .await
}

pub const KLINE_VIEWS: [(&str, &str); 3] = [("1m", "1 minute"), ("1h", "1 hour"), ("1w", "1 week")];

pub async fn refresh_view(pool: &PgPool, name: &str) -> sqlx::Result<()> {
    sqlx::query(&format!("REFRESH MATERIALIZED VIEW klines_{name}"))
        .execute(pool)
        .await
        .map(|_| ())
}

pub async fn initialize_schema(pool: &PgPool) -> sqlx::Result<()> {
    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS trades (
          time           TIMESTAMPTZ      NOT NULL,
          market         VARCHAR(50)      NOT NULL,
          price          DOUBLE PRECISION NOT NULL,
          quantity       DOUBLE PRECISION NOT NULL,
          quote_quantity DOUBLE PRECISION NOT NULL
        )
        "#,
    )
    .execute(pool)
    .await?;

    sqlx::query("SELECT create_hypertable('trades', 'time', if_not_exists => TRUE)")
        .execute(pool)
        .await?;

    sqlx::query("CREATE INDEX IF NOT EXISTS idx_trades_market_time ON trades (market, time DESC)")
        .execute(pool)
        .await?;
    tracing::info!("Created trades hypertable");

    for (name, bucket) in KLINE_VIEWS {
        sqlx::query(&format!(
            r#"
            CREATE MATERIALIZED VIEW IF NOT EXISTS klines_{name} AS
            SELECT
              time_bucket('{bucket}', time) AS bucket,
              market,
              first(price, time)  AS open,
              max(price)          AS high,
              min(price)          AS low,
              last(price, time)   AS close,
              sum(quantity)       AS volume,
              sum(quote_quantity) AS quote_volume,
              count(*)            AS trades
            FROM trades
            GROUP BY bucket, market
            WITH NO DATA
            "#
        ))
        .execute(pool)
        .await?;
        tracing::info!("Created materialized view: klines_{name}");
    }
    Ok(())
}
