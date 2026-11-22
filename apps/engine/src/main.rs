mod engine;
mod orderbook;

use std::path::PathBuf;
use std::time::Duration;

use anyhow::Context;
use common::consts::ENGINE_QUEUE;
use common::engine_messages::EngineRequest;
use engine::{Engine, Snapshot};
use queue::{Outbox, QueueConsumer};
use tokio::sync::mpsc;

const SNAPSHOT_INTERVAL: Duration = Duration::from_secs(3);

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    common::env::bootstrap();
    let redis_url = common::env::require("REDIS_URL");
    let snapshot_dir = PathBuf::from(common::env::var_or("SNAPSHOT_DIR", "."));
    let snapshot_path = snapshot_dir.join("snapshot.json");

    let outbox = Outbox::connect(&redis_url).await.context("connecting to redis")?;
    let mut engine = init_engine(&snapshot_path, outbox).await?;
    tracing::info!("engine ready ({} markets)", engine.market_count());

    let mut consumer = QueueConsumer::connect(&redis_url, ENGINE_QUEUE).await?;
    let (tx, mut rx) = mpsc::channel::<String>(10_000);
    tokio::spawn(async move {
        loop {
            match consumer.next_raw(1.0).await {
                Ok(Some(raw)) => {
                    if tx.send(raw).await.is_err() {
                        break;
                    }
                }
                Ok(None) => {}
                Err(e) => {
                    tracing::error!("failed to read from engine queue: {e}");
                    tokio::time::sleep(Duration::from_secs(1)).await;
                }
            }
        }
    });

    let mut snapshot_tick = tokio::time::interval(SNAPSHOT_INTERVAL);
    snapshot_tick.tick().await;
    let mut shutdown = Box::pin(shutdown_signal());

    loop {
        tokio::select! {
            Some(raw) = rx.recv() => {
                match serde_json::from_str::<EngineRequest>(&raw) {
                    Ok(request) => engine.process(request),
                    Err(e) => tracing::warn!("ignoring malformed engine message: {e}"),
                }
            }
            _ = snapshot_tick.tick() => {
                if let Err(e) = save_snapshot(&engine.snapshot(), &snapshot_dir, &snapshot_path).await {
                    tracing::error!("failed to save snapshot: {e:#}");
                }
            }
            _ = &mut shutdown => {
                tracing::info!("shutting down, writing final snapshot");
                if let Err(e) = save_snapshot(&engine.snapshot(), &snapshot_dir, &snapshot_path).await {
                    tracing::error!("failed to save snapshot: {e:#}");
                }
                return Ok(());
            }
        }
    }
}

async fn init_engine(snapshot_path: &PathBuf, outbox: Outbox) -> anyhow::Result<Engine<Outbox>> {
    if common::env::var("WITH_SNAPSHOT").is_some() {
        match tokio::fs::read(snapshot_path).await {
            Ok(bytes) => {
                let snapshot: Snapshot = serde_json::from_slice(&bytes).context("parsing snapshot")?;
                tracing::info!("restored state from {}", snapshot_path.display());
                return Ok(Engine::from_snapshot(snapshot, outbox));
            }
            Err(_) => tracing::info!("No snapshot found"),
        }
    }

    let pool = database::connect_from_env(1)
        .await
        .context("connecting to postgres")?;
    let markets = database::markets::active_symbols(&pool).await?;
    pool.close().await;
    tracing::info!("Loading {} orderbooks from DB", markets.len());
    Ok(Engine::new(&markets, outbox))
}

async fn save_snapshot(snapshot: &Snapshot, dir: &PathBuf, path: &PathBuf) -> anyhow::Result<()> {
    let json = serde_json::to_vec(snapshot)?;
    tokio::fs::create_dir_all(dir).await?;
    let tmp = path.with_extension("json.tmp");
    tokio::fs::write(&tmp, json).await?;
    tokio::fs::rename(&tmp, path).await?;
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = tokio::signal::ctrl_c();
    #[cfg(unix)]
    {
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("installing SIGTERM handler");
        tokio::select! {
            _ = ctrl_c => {}
            _ = term.recv() => {}
        }
    }
    #[cfg(not(unix))]
    {
        let _ = ctrl_c.await;
    }
}
