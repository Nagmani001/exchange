use std::collections::HashMap;

use common::consts::BASE_CURRENCY;
use common::num::{js_json, js_to_string, serde_js};
use common::orderbook::{Fill, Order, Side};
use serde::{Deserialize, Serialize};

pub struct Depth {
    pub bids: Vec<(String, f64)>,
    pub asks: Vec<(String, f64)>,
}

impl Depth {
    pub fn level_json(level: &(String, f64)) -> (String, serde_json::Value) {
        (level.0.clone(), js_json(level.1))
    }
}

#[derive(Debug, Clone)]
pub struct Orderbook {
    pub bids: Vec<Order>,
    pub asks: Vec<Order>,
    pub market: String,
    pub base_asset: String,
    pub quote_asset: String,
    pub last_trade_id: u64,
    pub current_price: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrderbookSnapshot {
    pub market: String,
    #[serde(default)]
    pub bids: Vec<Order>,
    #[serde(default)]
    pub asks: Vec<Order>,
    #[serde(default)]
    pub last_trade_id: u64,
    #[serde(default, with = "serde_js")]
    pub current_price: f64,
}

impl Orderbook {
    pub fn new(
        market: &str,
        bids: Vec<Order>,
        asks: Vec<Order>,
        last_trade_id: u64,
        current_price: f64,
    ) -> Self {
        let mut parts = market.split('_');
        let base_asset = parts.next().unwrap_or("").to_string();
        let quote_asset = parts.next().unwrap_or(BASE_CURRENCY).to_string();
        Self {
            bids,
            asks,
            market: market.to_string(),
            base_asset,
            quote_asset,
            last_trade_id,
            current_price: if current_price.is_finite() {
                current_price
            } else {
                0.0
            },
        }
    }

    pub fn from_snapshot(s: OrderbookSnapshot) -> Self {
        Self::new(&s.market, s.bids, s.asks, s.last_trade_id, s.current_price)
    }

    pub fn snapshot(&self) -> OrderbookSnapshot {
        OrderbookSnapshot {
            market: self.market.clone(),
            bids: self.bids.clone(),
            asks: self.asks.clone(),
            last_trade_id: self.last_trade_id,
            current_price: self.current_price,
        }
    }

    pub fn add_order(&mut self, order: &mut Order) -> (f64, Vec<Fill>) {
        let (executed_qty, fills) = match order.side {
            Side::Buy => self.match_bid(order),
            Side::Sell => self.match_ask(order),
        };
        order.filled = executed_qty;
        if executed_qty != order.quantity {
            match order.side {
                Side::Buy => self.bids.push(order.clone()),
                Side::Sell => self.asks.push(order.clone()),
            }
        }
        (executed_qty, fills)
    }

    fn match_bid(&mut self, order: &Order) -> (f64, Vec<Fill>) {
        let mut fills = Vec::new();
        let mut executed_qty = 0.0;
        for ask in self.asks.iter_mut() {
            if ask.price <= order.price && executed_qty < order.quantity {
                let filled_qty = (order.quantity - executed_qty).min(ask.quantity);
                executed_qty += filled_qty;
                ask.filled += filled_qty;
                fills.push(Fill {
                    price: js_to_string(ask.price),
                    qty: filled_qty,
                    trade_id: self.last_trade_id,
                    other_user_id: ask.user_id.clone(),
                    maker_order_id: ask.order_id.clone(),
                });
                self.last_trade_id += 1;
            }
        }
        self.asks.retain(|a| a.filled < a.quantity);
        (executed_qty, fills)
    }

    fn match_ask(&mut self, order: &Order) -> (f64, Vec<Fill>) {
        let mut fills = Vec::new();
        let mut executed_qty = 0.0;
        for bid in self.bids.iter_mut() {
            if bid.price >= order.price && executed_qty < order.quantity {
                let amount_remaining = (order.quantity - executed_qty).min(bid.quantity);
                executed_qty += amount_remaining;
                bid.filled += amount_remaining;
                fills.push(Fill {
                    price: js_to_string(bid.price),
                    qty: amount_remaining,
                    trade_id: self.last_trade_id,
                    other_user_id: bid.user_id.clone(),
                    maker_order_id: bid.order_id.clone(),
                });
                self.last_trade_id += 1;
            }
        }
        self.bids.retain(|b| b.filled < b.quantity);
        (executed_qty, fills)
    }

    pub fn depth(&self) -> Depth {
        Depth {
            bids: aggregate(&self.bids),
            asks: aggregate(&self.asks),
        }
    }

    pub fn open_orders(&self, user_id: &str) -> Vec<&Order> {
        self.asks
            .iter()
            .filter(|o| o.user_id == user_id)
            .chain(self.bids.iter().filter(|o| o.user_id == user_id))
            .collect()
    }

    pub fn find_order(&self, order_id: &str) -> Option<&Order> {
        self.asks
            .iter()
            .find(|o| o.order_id == order_id)
            .or_else(|| self.bids.iter().find(|o| o.order_id == order_id))
    }

    pub fn cancel_bid(&mut self, order_id: &str) -> Option<f64> {
        let idx = self.bids.iter().position(|o| o.order_id == order_id)?;
        Some(self.bids.remove(idx).price)
    }

    pub fn cancel_ask(&mut self, order_id: &str) -> Option<f64> {
        let idx = self.asks.iter().position(|o| o.order_id == order_id)?;
        Some(self.asks.remove(idx).price)
    }
}

fn aggregate(orders: &[Order]) -> Vec<(String, f64)> {
    let mut levels: Vec<(String, f64)> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    for o in orders {
        let key = js_to_string(o.price);
        match index.get(&key) {
            Some(&i) => levels[i].1 += o.quantity,
            None => {
                index.insert(key.clone(), levels.len());
                levels.push((key, o.quantity));
            }
        }
    }
    let (mut int_keys, rest): (Vec<_>, Vec<_>) =
        levels.into_iter().partition(|(k, _)| array_index(k).is_some());
    int_keys.sort_by_key(|(k, _)| array_index(k).unwrap_or(u32::MAX));
    int_keys.extend(rest);
    int_keys
}

fn array_index(key: &str) -> Option<u32> {
    if key.is_empty() || (key.len() > 1 && key.starts_with('0')) || !key.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    key.parse::<u32>().ok().filter(|&n| n < u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(id: &str, side: Side, price: f64, qty: f64, user: &str) -> Order {
        Order {
            price,
            quantity: qty,
            order_id: id.into(),
            filled: 0.0,
            side,
            user_id: user.into(),
        }
    }

    #[test]
    fn matches_and_rests_remainder() {
        let mut ob = Orderbook::new("SOL_USDC", vec![], vec![], 0, 0.0);
        let mut ask = order("a1", Side::Sell, 100.0, 2.0, "maker");
        ob.add_order(&mut ask);
        let mut bid = order("b1", Side::Buy, 101.0, 3.0, "taker");
        let (executed, fills) = ob.add_order(&mut bid);
        assert_eq!(executed, 2.0);
        assert_eq!(fills.len(), 1);
        assert_eq!(fills[0].price, "100");
        assert_eq!(fills[0].trade_id, 0);
        assert!(ob.asks.is_empty());
        assert_eq!(ob.bids.len(), 1);
        assert_eq!(ob.bids[0].filled, 2.0);
        assert_eq!(ob.last_trade_id, 1);
    }

    #[test]
    fn depth_uses_js_key_order() {
        let mut ob = Orderbook::new("SOL_USDC", vec![], vec![], 0, 0.0);
        for (i, p) in [100.5, 101.0, 99.0, 100.5].iter().enumerate() {
            let mut o = order(&format!("o{i}"), Side::Buy, *p, 1.0, "u");
            ob.add_order(&mut o);
        }
        let d = ob.depth();
        let keys: Vec<_> = d.bids.iter().map(|l| l.0.as_str()).collect();
        assert_eq!(keys, ["99", "101", "100.5"]);
        assert_eq!(d.bids[2].1, 2.0);
    }

    #[test]
    fn cancel_returns_price() {
        let mut ob = Orderbook::new("SOL_USDC", vec![], vec![], 0, 0.0);
        let mut o = order("x", Side::Sell, 10.0, 1.0, "u");
        ob.add_order(&mut o);
        assert_eq!(ob.cancel_ask("x"), Some(10.0));
        assert_eq!(ob.cancel_ask("x"), None);
    }
}
