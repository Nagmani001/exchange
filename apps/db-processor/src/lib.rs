pub mod cron {
    use std::time::Duration;

    use database::timescale::refresh_view;
    use database::PgPool;

    async fn refresh(pool: &PgPool, name: &str) {
        if let Err(e) = refresh_view(pool, name).await {
            tracing::error!("failed to refresh klines_{name}: {e}");
        }
    }

    fn every(pool: PgPool, name: &'static str, period: Duration) {
        tokio::spawn(async move {
            let mut tick = tokio::time::interval_at(tokio::time::Instant::now() + period, period);
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                tick.tick().await;
                refresh(&pool, name).await;
            }
        });
    }

    pub fn start(pool: PgPool) {
        let initial = pool.clone();
        tokio::spawn(async move {
            for name in ["1m", "1h", "1w"] {
                refresh(&initial, name).await;
            }
            tracing::info!("Materialized views refreshed");
        });
        every(pool.clone(), "1m", Duration::from_secs(10));
        every(pool.clone(), "1h", Duration::from_secs(60));
        every(pool, "1w", Duration::from_secs(60 * 60));
        tracing::info!("cron started");
    }
}
