use crate::consts::BASE_CURRENCY;

pub const TOP_BASE_ASSETS: [&str; 10] = [
    "BTC", "ETH", "SOL", "XRP", "BNB", "DOGE", "ADA", "AVAX", "LINK", "TON",
];

pub const SUPPORTED_BALANCE_ASSETS: [&str; 11] = [
    BASE_CURRENCY,
    "BTC",
    "ETH",
    "SOL",
    "XRP",
    "BNB",
    "DOGE",
    "ADA",
    "AVAX",
    "LINK",
    "TON",
];

pub const SIGNUP_BONUS_USDC: f64 = 5000.0;

pub fn is_supported_balance_asset(asset: &str) -> bool {
    SUPPORTED_BALANCE_ASSETS.contains(&asset)
}
