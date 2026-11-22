#[tokio::main]
async fn main() -> anyhow::Result<()> {
    common::env::bootstrap();
    let pool = database::connect_from_env(2).await?;
    database::migrate(&pool).await?;
    tracing::info!("migrations applied");
    Ok(())
}
