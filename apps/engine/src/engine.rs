use common::consts::{BASE_CURRENCY, DB_PROCESSOR_QUEUE};
use common::db_messages::{DbMessage, OrderUpdateData, TradeAddedData};
use common::engine_messages::{
    BalanceEntry, BalancesPayload, DepthLevel, DepthPayload, EngineRequest, FillPayload, MessageFromEngine,
    MessageToEngine, OpenOrderPayload, OrderCancelledPayload, OrderPlacedPayload,
};
use common::num::{js_parse, js_to_string, serde_js};
use common::orderbook::{Fill, Order, Side};
use common::ws_messages::{TradeAddedWsData, WsMessage};
use indexmap::IndexMap;
use rand::Rng;
use serde::{Deserialize, Serialize};

use crate::orderbook::{Depth, Orderbook, OrderbookSnapshot};

pub trait EngineSink {
    fn send_to_api(&self, client_id: &str, message: &MessageFromEngine);
    fn push_db(&self, message: &DbMessage);
    fn publish_ws(&self, channel: &str, message: &WsMessage);
}

impl EngineSink for queue::Outbox {
    fn send_to_api(&self, client_id: &str, message: &MessageFromEngine) {
        self.publish(client_id, message);
    }
    fn push_db(&self, message: &DbMessage) {
        self.push(DB_PROCESSOR_QUEUE, message);
    }
    fn publish_ws(&self, channel: &str, message: &WsMessage) {
        self.publish(channel, message);
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct Balance {
    #[serde(with = "serde_js")]
    pub available: f64,
    #[serde(with = "serde_js")]
    pub locked: f64,
}

pub type UserBalance = IndexMap<String, Balance>;

#[derive(Debug, Serialize, Deserialize)]
pub struct Snapshot {
    pub orderbooks: Vec<OrderbookSnapshot>,
    pub balances: Vec<(String, UserBalance)>,
}

const TEST_USERS: [&str; 3] = ["1", "2", "5"];
const TEST_ASSETS: [&str; 6] = ["SOL", "BTC", "ETH", "BNB", "XRP", "DOGE"];
const TEST_BALANCE: f64 = 100_000_000.0;

#[derive(Debug, PartialEq)]
pub struct EngineError(pub String);

impl std::fmt::Display for EngineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

fn err<T>(msg: &str) -> Result<T, EngineError> {
    Err(EngineError(msg.to_string()))
}

pub struct Engine<S: EngineSink> {
    orderbooks: IndexMap<String, Orderbook>,
    balances: IndexMap<String, UserBalance>,
    sink: S,
}

impl<S: EngineSink> Engine<S> {
    pub fn new(markets: &[String], sink: S) -> Self {
        let mut engine = Self {
            orderbooks: markets
                .iter()
                .map(|m| (m.clone(), Orderbook::new(m, vec![], vec![], 0, 0.0)))
                .collect(),
            balances: IndexMap::new(),
            sink,
        };
        engine.set_base_balances();
        engine
    }

    pub fn from_snapshot(snapshot: Snapshot, sink: S) -> Self {
        Self {
            orderbooks: snapshot
                .orderbooks
                .into_iter()
                .map(|o| (o.market.clone(), Orderbook::from_snapshot(o)))
                .collect(),
            balances: snapshot.balances.into_iter().collect(),
            sink,
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            orderbooks: self.orderbooks.values().map(Orderbook::snapshot).collect(),
            balances: self
                .balances
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
        }
    }

    pub fn market_count(&self) -> usize {
        self.orderbooks.len()
    }

    pub fn process(&mut self, request: EngineRequest) {
        let EngineRequest { client_id, message } = request;
        match message {
            MessageToEngine::CreateOrder(d) => {
                let reply = match self.create_order(&d.market, &d.price, &d.quantity, d.side, &d.user_id) {
                    Ok((order_id, executed_qty, fills)) => {
                        MessageFromEngine::OrderPlaced(OrderPlacedPayload {
                            order_id,
                            executed_qty,
                            fills: fills
                                .into_iter()
                                .map(|f| FillPayload {
                                    price: f.price,
                                    qty: f.qty,
                                    trade_id: f.trade_id,
                                })
                                .collect(),
                        })
                    }
                    Err(e) => {
                        tracing::info!("order rejected: {e}");
                        MessageFromEngine::OrderCancelled(OrderCancelledPayload {
                            order_id: String::new(),
                            executed_qty: 0.0,
                            remaining_qty: 0.0,
                            error: Some(e.0),
                        })
                    }
                };
                self.sink.send_to_api(&client_id, &reply);
            }

            MessageToEngine::CancelOrder(d) => {
                let reply = match self.cancel_order(&d.order_id, &d.market) {
                    Ok(()) => OrderCancelledPayload {
                        order_id: d.order_id,
                        executed_qty: 0.0,
                        remaining_qty: 0.0,
                        error: None,
                    },
                    Err(e) => {
                        tracing::info!("error while cancelling order: {e}");
                        OrderCancelledPayload {
                            order_id: d.order_id,
                            executed_qty: 0.0,
                            remaining_qty: 0.0,
                            error: Some(e.0),
                        }
                    }
                };
                self.sink
                    .send_to_api(&client_id, &MessageFromEngine::OrderCancelled(reply));
            }

            MessageToEngine::GetOpenOrders(d) => {
                let open = self
                    .orderbooks
                    .get(&d.market)
                    .map(|ob| {
                        ob.open_orders(&d.user_id)
                            .into_iter()
                            .map(|o| OpenOrderPayload {
                                order_id: o.order_id.clone(),
                                executed_qty: o.filled,
                                price: js_to_string(o.price),
                                quantity: js_to_string(o.quantity),
                                side: o.side,
                                user_id: o.user_id.clone(),
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                self.sink
                    .send_to_api(&client_id, &MessageFromEngine::OpenOrders(open));
            }

            MessageToEngine::OnRamp(d) => {
                if let Err(e) = self.claim_balance(&d.user_id, BASE_CURRENCY, js_parse(&d.amount)) {
                    tracing::info!("on-ramp rejected: {e}");
                }
                let payload = self.balances_payload(&d.user_id);
                self.sink
                    .send_to_api(&client_id, &MessageFromEngine::Balances(payload));
            }

            MessageToEngine::GetBalances(d) => {
                let payload = self.balances_payload(&d.user_id);
                self.sink
                    .send_to_api(&client_id, &MessageFromEngine::Balances(payload));
            }

            MessageToEngine::ClaimBalance(d) => {
                let payload = match self.claim_balance(&d.user_id, &d.asset, js_parse(&d.amount)) {
                    Ok(()) => self.balances_payload(&d.user_id),
                    Err(e) => {
                        tracing::info!("claim rejected: {e}");
                        BalancesPayload::default()
                    }
                };
                self.sink
                    .send_to_api(&client_id, &MessageFromEngine::Balances(payload));
            }

            MessageToEngine::GetDepth(d) => {
                let (bids, asks) = match self.orderbooks.get(&d.market) {
                    Some(ob) => {
                        let depth = ob.depth();
                        (
                            depth.bids.iter().map(Depth::level_json).collect(),
                            depth.asks.iter().map(Depth::level_json).collect(),
                        )
                    }
                    None => (vec![], vec![]),
                };
                self.sink.send_to_api(
                    &client_id,
                    &MessageFromEngine::Depth(DepthPayload {
                        market: d.market,
                        bids,
                        asks,
                    }),
                );
            }
        }
    }

    fn cancel_order(&mut self, order_id: &str, market: &str) -> Result<(), EngineError> {
        let Some(ob) = self.orderbooks.get_mut(market) else {
            return err("No orderbook found");
        };
        let Some(order) = ob.find_order(order_id).cloned() else {
            return err("No order found");
        };
        let quote_asset = ob.quote_asset.clone();
        let base_asset = ob.base_asset.clone();

        let (price, asset, left) = match order.side {
            Side::Buy => {
                let price = ob.cancel_bid(order_id);
                (price, quote_asset, (order.quantity - order.filled) * order.price)
            }
            Side::Sell => {
                let price = ob.cancel_ask(order_id);
                (price, base_asset, order.quantity - order.filled)
            }
        };

        let balance = self.ensure_balance(&order.user_id, &asset);
        balance.available += left;
        balance.locked -= left;

        if let Some(price) = price.filter(|p| *p != 0.0) {
            self.send_updated_depth_at(&js_to_string(price), market);
        }
        Ok(())
    }

    pub fn create_order(
        &mut self,
        market: &str,
        price: &str,
        quantity: &str,
        side: Side,
        user_id: &str,
    ) -> Result<(String, f64, Vec<Fill>), EngineError> {
        let Some(ob) = self.orderbooks.get(market) else {
            tracing::info!("[createOrder] no orderbook for market={market}");
            return err("No orderbook found");
        };
        let base_asset = ob.base_asset.clone();
        let quote_asset = ob.quote_asset.clone();

        let price_num = js_parse(price);
        let quantity_num = js_parse(quantity);
        if !price_num.is_finite() || !quantity_num.is_finite() || price_num <= 0.0 || quantity_num <= 0.0 {
            return err("Invalid price or quantity");
        }

        self.check_and_lock_funds(&base_asset, &quote_asset, side, user_id, price_num, quantity_num)?;

        let mut order = Order {
            price: price_num,
            quantity: quantity_num,
            order_id: new_order_id(),
            filled: 0.0,
            side,
            user_id: user_id.to_string(),
        };

        let ob = self.orderbooks.get_mut(market).expect("checked above");
        let (executed_qty, fills) = ob.add_order(&mut order);

        self.update_balance(user_id, &base_asset, &quote_asset, side, &fills);
        self.create_db_trades(&fills, market, user_id);
        self.update_db_orders(&order, executed_qty, &fills, market);
        self.publish_ws_depth_updates(&fills, price, side, market);
        self.publish_ws_trades(&fills, user_id, market);
        Ok((order.order_id, executed_qty, fills))
    }

    fn update_db_orders(&self, order: &Order, executed_qty: f64, fills: &[Fill], market: &str) {
        self.sink.push_db(&DbMessage::OrderUpdate(OrderUpdateData {
            order_id: order.order_id.clone(),
            executed_qty,
            market: Some(market.to_string()),
            price: Some(js_to_string(order.price)),
            quantity: Some(js_to_string(order.quantity)),
            side: Some(order.side),
        }));
        for fill in fills {
            self.sink.push_db(&DbMessage::OrderUpdate(OrderUpdateData {
                order_id: fill.maker_order_id.clone(),
                executed_qty: fill.qty,
                market: None,
                price: None,
                quantity: None,
                side: None,
            }));
        }
    }

    fn create_db_trades(&self, fills: &[Fill], market: &str, user_id: &str) {
        for fill in fills {
            self.sink.push_db(&DbMessage::TradeAdded(TradeAddedData {
                market: market.to_string(),
                id: fill.trade_id.to_string(),
                is_buyer_maker: fill.other_user_id == user_id,
                price: fill.price.clone(),
                quantity: js_to_string(fill.qty),
                quote_quantity: js_to_string(fill.qty * js_parse(&fill.price)),
                timestamp: chrono::Utc::now().timestamp_millis(),
            }));
        }
    }

    fn publish_ws_trades(&self, fills: &[Fill], user_id: &str, market: &str) {
        let channel = format!("trade@{market}");
        for fill in fills {
            self.sink.publish_ws(
                &channel,
                &WsMessage::trade(
                    market,
                    TradeAddedWsData {
                        e: "trade".into(),
                        t: fill.trade_id,
                        m: fill.other_user_id == user_id,
                        p: fill.price.clone(),
                        q: js_to_string(fill.qty),
                        s: market.to_string(),
                    },
                ),
            );
        }
    }

    fn send_updated_depth_at(&self, price: &str, market: &str) {
        let Some(ob) = self.orderbooks.get(market) else {
            return;
        };
        let depth = ob.depth();
        let pick = |levels: &[(String, f64)]| -> Vec<DepthLevel> {
            let found: Vec<DepthLevel> = levels
                .iter()
                .filter(|l| l.0 == price)
                .map(Depth::level_json)
                .collect();
            if found.is_empty() {
                vec![(price.to_string(), serde_json::Value::from("0"))]
            } else {
                found
            }
        };
        let msg = WsMessage::depth(market, pick(&depth.bids), pick(&depth.asks));
        self.sink.publish_ws(&format!("depth@{market}"), &msg);
    }

    fn publish_ws_depth_updates(&self, fills: &[Fill], price: &str, side: Side, market: &str) {
        let Some(ob) = self.orderbooks.get(market) else {
            return;
        };
        let depth = ob.depth();
        let filled_at = |levels: &[(String, f64)]| -> Vec<DepthLevel> {
            levels
                .iter()
                .filter(|l| fills.iter().any(|f| f.price == l.0))
                .map(Depth::level_json)
                .collect()
        };
        let at_price = |levels: &[(String, f64)]| -> Vec<DepthLevel> {
            levels
                .iter()
                .find(|l| l.0 == price)
                .map(Depth::level_json)
                .into_iter()
                .collect()
        };
        let msg = match side {
            Side::Buy => WsMessage::depth(market, at_price(&depth.bids), filled_at(&depth.asks)),
            Side::Sell => WsMessage::depth(market, filled_at(&depth.bids), at_price(&depth.asks)),
        };
        self.sink.publish_ws(&format!("depth@{market}"), &msg);
    }

    fn ensure_balance(&mut self, user_id: &str, currency: &str) -> &mut Balance {
        self.balances
            .entry(user_id.to_string())
            .or_default()
            .entry(currency.to_string())
            .or_insert_with(|| Balance {
                available: if TEST_USERS.contains(&user_id) {
                    TEST_BALANCE
                } else {
                    0.0
                },
                locked: 0.0,
            })
    }

    fn update_balance(&mut self, user_id: &str, base: &str, quote: &str, side: Side, fills: &[Fill]) {
        for fill in fills {
            let fill_price = js_parse(&fill.price);
            let notional = fill.qty * fill_price;
            let other = fill.other_user_id.as_str();
            self.ensure_balance(other, quote);
            self.ensure_balance(other, base);
            match side {
                Side::Buy => {
                    self.ensure_balance(other, quote).available += notional;
                    self.ensure_balance(user_id, quote).locked -= notional;
                    self.ensure_balance(other, base).locked -= fill.qty;
                    self.ensure_balance(user_id, base).available += fill.qty;
                }
                Side::Sell => {
                    self.ensure_balance(other, quote).locked -= notional;
                    self.ensure_balance(user_id, quote).available += notional;
                    self.ensure_balance(other, base).available += fill.qty;
                    self.ensure_balance(user_id, base).locked -= fill.qty;
                }
            }
        }
    }

    fn check_and_lock_funds(
        &mut self,
        base: &str,
        quote: &str,
        side: Side,
        user_id: &str,
        price: f64,
        quantity: f64,
    ) -> Result<(), EngineError> {
        self.ensure_balance(user_id, quote);
        self.ensure_balance(user_id, base);
        let (asset, required) = match side {
            Side::Buy => (quote, quantity * price),
            Side::Sell => (base, quantity),
        };
        let balance = self.ensure_balance(user_id, asset);
        if balance.available < required {
            return err("Insufficient funds");
        }
        balance.available -= required;
        balance.locked += required;
        Ok(())
    }

    pub fn balances_payload(&self, user_id: &str) -> BalancesPayload {
        let balances = self
            .balances
            .get(user_id)
            .map(|ub| {
                ub.iter()
                    .map(|(asset, b)| BalanceEntry {
                        asset: asset.clone(),
                        available: js_to_string(b.available),
                        locked: js_to_string(b.locked),
                    })
                    .collect()
            })
            .unwrap_or_default();
        BalancesPayload { balances }
    }

    pub fn claim_balance(&mut self, user_id: &str, asset: &str, amount: f64) -> Result<(), EngineError> {
        if !amount.is_finite() || amount <= 0.0 {
            return err("Amount must be positive");
        }
        self.ensure_balance(user_id, asset).available += amount;
        Ok(())
    }

    fn set_base_balances(&mut self) {
        for user in TEST_USERS {
            let mut balance = UserBalance::new();
            balance.insert(
                BASE_CURRENCY.to_string(),
                Balance {
                    available: TEST_BALANCE,
                    locked: 0.0,
                },
            );
            for asset in TEST_ASSETS {
                balance.insert(
                    asset.to_string(),
                    Balance {
                        available: TEST_BALANCE,
                        locked: 0.0,
                    },
                );
            }
            self.balances.insert(user.to_string(), balance);
        }
    }
}

fn new_order_id() -> String {
    const ALPHABET: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut rng = rand::thread_rng();
    (0..22)
        .map(|_| ALPHABET[rng.gen_range(0..ALPHABET.len())] as char)
        .collect()
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use common::engine_messages::*;

    use super::*;

    #[derive(Default, Clone)]
    struct Recorder {
        api: Rc<RefCell<Vec<(String, serde_json::Value)>>>,
        db: Rc<RefCell<Vec<serde_json::Value>>>,
        ws: Rc<RefCell<Vec<(String, serde_json::Value)>>>,
    }

    impl EngineSink for Recorder {
        fn send_to_api(&self, client_id: &str, m: &MessageFromEngine) {
            self.api
                .borrow_mut()
                .push((client_id.into(), serde_json::to_value(m).unwrap()));
        }
        fn push_db(&self, m: &DbMessage) {
            self.db.borrow_mut().push(serde_json::to_value(m).unwrap());
        }
        fn publish_ws(&self, c: &str, m: &WsMessage) {
            self.ws
                .borrow_mut()
                .push((c.into(), serde_json::to_value(m).unwrap()));
        }
    }

    fn req(message: MessageToEngine) -> EngineRequest {
        EngineRequest {
            client_id: "c1".into(),
            message,
        }
    }

    fn create(user: &str, side: Side, price: &str, qty: &str) -> EngineRequest {
        req(MessageToEngine::CreateOrder(CreateOrderData {
            market: "SOL_USDC".into(),
            price: price.into(),
            quantity: qty.into(),
            side,
            user_id: user.into(),
        }))
    }

    fn engine() -> (Engine<Recorder>, Recorder) {
        let rec = Recorder::default();
        (Engine::new(&["SOL_USDC".to_string()], rec.clone()), rec)
    }

    #[test]
    fn insufficient_funds_is_rejected() {
        let (mut e, rec) = engine();
        e.process(create("alice", Side::Buy, "10", "1"));
        let reply = &rec.api.borrow()[0].1;
        assert_eq!(reply["type"], "ORDER_CANCELLED");
        assert_eq!(reply["payload"]["error"], "Insufficient funds");
    }

    #[test]
    fn trade_moves_balances_and_emits_events() {
        let (mut e, rec) = engine();
        e.claim_balance("alice", "USDC", 1000.0).unwrap();
        e.process(create("5", Side::Sell, "10", "2"));
        e.process(create("alice", Side::Buy, "10", "1.5"));

        let reply = &rec.api.borrow()[1].1;
        assert_eq!(reply["type"], "ORDER_PLACED");
        assert_eq!(reply["payload"]["executedQty"], 1.5);
        assert_eq!(reply["payload"]["fills"][0]["price"], "10");

        let b = e.balances_payload("alice");
        let usdc = b.balances.iter().find(|x| x.asset == "USDC").unwrap();
        let sol = b.balances.iter().find(|x| x.asset == "SOL").unwrap();
        assert_eq!(usdc.available, "985");
        assert_eq!(usdc.locked, "0");
        assert_eq!(sol.available, "1.5");

        let db = rec.db.borrow();
        assert!(db
            .iter()
            .any(|m| m["type"] == "TRADE_ADDED" && m["data"]["quoteQuantity"] == "15"));
        let ws = rec.ws.borrow();
        assert!(ws
            .iter()
            .any(|(c, m)| c == "trade@SOL_USDC" && m["data"]["q"] == "1.5"));
        assert!(ws.iter().any(|(c, _)| c == "depth@SOL_USDC"));
    }

    #[test]
    fn cancel_unlocks_funds_and_reports_missing_orders() {
        let (mut e, rec) = engine();
        e.claim_balance("bob", "USDC", 100.0).unwrap();
        e.process(create("bob", Side::Buy, "10", "5"));
        let order_id = rec.api.borrow()[0].1["payload"]["orderId"]
            .as_str()
            .unwrap()
            .to_string();

        e.process(req(MessageToEngine::CancelOrder(CancelOrderData {
            order_id: order_id.clone(),
            market: "SOL_USDC".into(),
        })));
        let usdc = &e.balances_payload("bob").balances[0];
        assert_eq!((usdc.available.as_str(), usdc.locked.as_str()), ("100", "0"));

        e.process(req(MessageToEngine::CancelOrder(CancelOrderData {
            order_id,
            market: "SOL_USDC".into(),
        })));
        assert_eq!(rec.api.borrow()[2].1["payload"]["error"], "No order found");
    }

    #[test]
    fn depth_reply_uses_numbers_for_quantities() {
        let (mut e, rec) = engine();
        e.process(create("5", Side::Sell, "10.5", "2"));
        e.process(req(MessageToEngine::GetDepth(MarketData {
            market: "SOL_USDC".into(),
        })));
        let reply = &rec.api.borrow()[1].1;
        assert_eq!(reply["payload"]["asks"], serde_json::json!([["10.5", 2]]));
    }

    #[test]
    fn snapshot_round_trips() {
        let (mut e, _rec) = engine();
        e.process(create("5", Side::Sell, "10", "2"));
        let json = serde_json::to_string(&e.snapshot()).unwrap();
        let restored: Snapshot = serde_json::from_str(&json).unwrap();
        let e2 = Engine::from_snapshot(restored, Recorder::default());
        assert_eq!(e2.orderbooks["SOL_USDC"].asks.len(), 1);
        assert_eq!(e2.balances_payload("5").balances.len(), 7);
    }
}
