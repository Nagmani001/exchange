use common::assets::TOP_BASE_ASSETS;
use database::markets::{self, NewMarket};

fn display_name(base: &str) -> &str {
    match base {
        "BTC" => "Bitcoin",
        "ETH" => "Ethereum",
        "SOL" => "Solana",
        "XRP" => "XRP",
        "BNB" => "BNB",
        "DOGE" => "Dogecoin",
        "ADA" => "Cardano",
        "AVAX" => "Avalanche",
        "LINK" => "Chainlink",
        "TON" => "Toncoin",
        other => other,
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    common::env::bootstrap();
    let pool = database::connect_from_env(2).await?;

    let symbols: Vec<String> = TOP_BASE_ASSETS.iter().map(|b| format!("{b}_USDC")).collect();
    let new_markets: Vec<NewMarket> = TOP_BASE_ASSETS
        .iter()
        .zip(&symbols)
        .map(|(base, symbol)| NewMarket {
            symbol,
            base_currency: base,
            quote_currency: "USDC",
            name: display_name(base),
        })
        .collect();

    let removed = markets::delete_except(&pool, &symbols).await?;
    markets::insert_spot_markets(&pool, &new_markets).await?;
    println!("Seeded {} markets, removed {} stale", new_markets.len(), removed);
    Ok(())
}
