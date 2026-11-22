#[tokio::main]
async fn main() -> anyhow::Result<()> {
    common::env::bootstrap();
    let pool = database::timescale::connect_from_env(2).await?;
    db_processor::cron::start(pool);
    tokio::signal::ctrl_c().await?;
    Ok(())
}
