use serde::{Deserialize, Serialize};

use crate::num::serde_js;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Buy,
    Sell,
}

impl Side {
    pub fn as_str(self) -> &'static str {
        match self {
            Side::Buy => "buy",
            Side::Sell => "sell",
        }
    }

    pub fn parse(s: &str) -> Option<Side> {
        match s {
            "buy" => Some(Side::Buy),
            "sell" => Some(Side::Sell),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Order {
    #[serde(with = "serde_js")]
    pub price: f64,
    #[serde(with = "serde_js")]
    pub quantity: f64,
    pub order_id: String,
    #[serde(with = "serde_js")]
    pub filled: f64,
    pub side: Side,
    pub user_id: String,
}

#[derive(Debug, Clone)]
pub struct Fill {
    pub price: String,
    pub qty: f64,
    pub trade_id: u64,
    pub other_user_id: String,
    pub maker_order_id: String,
}
