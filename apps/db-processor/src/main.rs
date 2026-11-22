use anyhow::Context;
use chrono::{DateTime, Utc};
use common::consts::DB_PROCESSOR_QUEUE;
use common::db_messages::DbMessage;
use common::num::js_parse;
use database::timescale::{self, Trade};
use queue::{QueueConsumer, QueueError};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    common::env::bootstrap();
    let redis_url = common::env::require("REDIS_URL");

    let pool = timescale::connect_from_env(5)
        .await
        .context("connecting to timescale")?;
    tracing::info!("connected to timescale");

    let mut consumer = QueueConsumer::connect(&redis_url, DB_PROCESSOR_QUEUE)
        .await
        .context("connecting to redis")?;
    tracing::info!("connected to redis");

    db_processor::cron::start(pool.clone());

    loop {
        tokio::select! {
            next = consumer.next::<DbMessage>(1.0) => match next {
                Ok(Some(DbMessage::TradeAdded(t))) => {
                    let time = DateTime::<Utc>::from_timestamp_millis(t.timestamp).unwrap_or_else(Utc::now);
                    let trade = Trade {
                        time,
                        market: &t.market,
                        price: js_parse(&t.price),
                        quantity: js_parse(&t.quantity),
                        quote_quantity: js_parse(&t.quote_quantity),
                    };
                    if let Err(e) = timescale::insert_trade(&pool, &trade).await {
                        tracing::error!("failed to insert trade {}: {e}", t.id);
                    }
                }
                Ok(Some(DbMessage::OrderUpdate(_))) | Ok(None) => {}
                Err(QueueError::Json(e)) => tracing::warn!("skipping malformed db message: {e}"),
                Err(e) => {
                    tracing::error!("queue error: {e}");
                    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                }
            },
            _ = tokio::signal::ctrl_c() => {
                tracing::info!("shutting down");
                return Ok(());
            }
        }
    }
}
