use serde::{Deserialize, Serialize};

use crate::num::serde_js;
use crate::orderbook::Side;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BalanceEntry {
    pub asset: String,
    pub available: String,
    pub locked: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BalancesPayload {
    pub balances: Vec<BalanceEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateOrderData {
    pub market: String,
    pub price: String,
    pub quantity: String,
    pub side: Side,
    pub user_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CancelOrderData {
    pub order_id: String,
    pub market: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OnRampData {
    pub amount: String,
    pub user_id: String,
    pub txn_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketData {
    pub market: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenOrdersData {
    pub user_id: String,
    pub market: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserData {
    pub user_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClaimBalanceData {
    pub user_id: String,
    pub asset: String,
    pub amount: String,
    pub txn_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "data")]
pub enum MessageToEngine {
    #[serde(rename = "CREATE_ORDER")]
    CreateOrder(CreateOrderData),
    #[serde(rename = "CANCEL_ORDER")]
    CancelOrder(CancelOrderData),
    #[serde(rename = "ON_RAMP")]
    OnRamp(OnRampData),
    #[serde(rename = "GET_DEPTH")]
    GetDepth(MarketData),
    #[serde(rename = "GET_OPEN_ORDERS")]
    GetOpenOrders(OpenOrdersData),
    #[serde(rename = "GET_BALANCES")]
    GetBalances(UserData),
    #[serde(rename = "CLAIM_BALANCE")]
    ClaimBalance(ClaimBalanceData),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineRequest {
    pub client_id: String,
    pub message: MessageToEngine,
}

pub type DepthLevel = (String, serde_json::Value);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DepthPayload {
    pub market: String,
    pub bids: Vec<DepthLevel>,
    pub asks: Vec<DepthLevel>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FillPayload {
    pub price: String,
    #[serde(with = "serde_js")]
    pub qty: f64,
    pub trade_id: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrderPlacedPayload {
    pub order_id: String,
    #[serde(with = "serde_js")]
    pub executed_qty: f64,
    pub fills: Vec<FillPayload>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrderCancelledPayload {
    pub order_id: String,
    #[serde(with = "serde_js")]
    pub executed_qty: f64,
    #[serde(with = "serde_js")]
    pub remaining_qty: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenOrderPayload {
    pub order_id: String,
    #[serde(with = "serde_js")]
    pub executed_qty: f64,
    pub price: String,
    pub quantity: String,
    pub side: Side,
    pub user_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload")]
pub enum MessageFromEngine {
    #[serde(rename = "DEPTH")]
    Depth(DepthPayload),
    #[serde(rename = "ORDER_PLACED")]
    OrderPlaced(OrderPlacedPayload),
    #[serde(rename = "ORDER_CANCELLED")]
    OrderCancelled(OrderCancelledPayload),
    #[serde(rename = "OPEN_ORDERS")]
    OpenOrders(Vec<OpenOrderPayload>),
    #[serde(rename = "BALANCES")]
    Balances(BalancesPayload),
}

impl MessageFromEngine {
    pub fn payload_json(&self) -> serde_json::Value {
        let mut v = serde_json::to_value(self).unwrap_or(serde_json::Value::Null);
        v.get_mut("payload")
            .map(serde_json::Value::take)
            .unwrap_or(serde_json::Value::Null)
    }
}
