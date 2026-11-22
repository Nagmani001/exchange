use serde::{Deserialize, Serialize};

use crate::engine_messages::DepthLevel;

pub const SUBSCRIBE: &str = "SUBSCRIBE";
pub const UNSUBSCRIBE: &str = "UNSUBSCRIBE";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IncomingMessage {
    pub method: String,
    #[serde(default)]
    pub params: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DepthUpdateData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub a: Option<Vec<DepthLevel>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub b: Option<Vec<DepthLevel>>,
    pub e: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradeAddedWsData {
    pub e: String,
    pub t: u64,
    pub m: bool,
    pub p: String,
    pub q: String,
    pub s: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum WsData {
    Depth(DepthUpdateData),
    Trade(TradeAddedWsData),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WsMessage {
    pub stream: String,
    pub data: WsData,
}

impl WsMessage {
    pub fn depth(market: &str, bids: Vec<DepthLevel>, asks: Vec<DepthLevel>) -> Self {
        WsMessage {
            stream: format!("depth@{market}"),
            data: WsData::Depth(DepthUpdateData {
                a: Some(asks),
                b: Some(bids),
                e: "depth".into(),
            }),
        }
    }

    pub fn trade(market: &str, data: TradeAddedWsData) -> Self {
        WsMessage {
            stream: format!("trade@{market}"),
            data: WsData::Trade(data),
        }
    }
}
