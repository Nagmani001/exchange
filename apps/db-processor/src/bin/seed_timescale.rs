#[tokio::main]
async fn main() -> anyhow::Result<()> {
    common::env::bootstrap();

    let pg = database::connect_from_env(1).await?;
    let markets = database::markets::active_symbols(&pg).await?;
    println!("Found {} active markets:", markets.len());
    for m in &markets {
        println!("  - {m}");
    }

    let ts = database::timescale::connect_from_env(1).await?;
    database::timescale::initialize_schema(&ts).await?;

    ts.close().await;
    pg.close().await;
    println!("TimescaleDB initialized — {} markets supported", markets.len());
    Ok(())
}
