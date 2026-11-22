use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::num::{js_number_from_json, js_parse};
use futures_util::future::join_all;
use indexmap::IndexMap;
use rand::Rng;
use serde::Deserialize;

const REAL_PRICE_REFRESH: Duration = Duration::from_secs(15);
const RAMP_WINDOW_MS: f64 = 60_000.0;
const LADDER_SPREAD_BPS: f64 = 25.0;
const STALE_BPS: f64 = 60.0;
const TAKER_MAX_QTY: f64 = 0.5;
const TAKER_MIN_QTY: f64 = 0.05;
const MAKER_QTY: f64 = 1.0;
const DEFAULT_PRICE: f64 = 100.0;

fn observed_cadence_ms(market: &str) -> Option<u64> {
    Some(match market {
        "BTC_USDC" => 391,
        "ETH_USDC" => 335,
        "SOL_USDC" => 367,
        "XRP_USDC" => 401,
        "BNB_USDC" => 740,
        "DOGE_USDC" => 514,
        "LINK_USDC" => 1749,
        "ADA_USDC" | "AVAX_USDC" | "TON_USDC" => 500,
        _ => return None,
    })
}

struct Config {
    base_url: String,
    user_id: String,
    tick_ms: u64,
    ladder_levels: u32,
    ladder_per_level_max_bps: f64,
    random_cancel_probability: f64,
    price_tick_size: f64,
    tick_overrides: HashMap<String, u64>,
}

impl Config {
    fn from_env() -> Self {
        let num = |k: &str, d: f64| common::env::var(k).map(|v| js_parse(&v)).unwrap_or(d);
        Self {
            base_url: common::env::var_or("BASE_URL", "http://localhost:3001"),
            user_id: common::env::var_or("MARKET_MAKER_USER_ID", "5"),
            tick_ms: num("TICK_MS", 450.0) as u64,
            ladder_levels: num("LADDER_LEVELS", 10.0) as u32,
            ladder_per_level_max_bps: num("LADDER_PER_LEVEL_MAX_BPS", 0.1),
            random_cancel_probability: num("RANDOM_CANCEL_PROBABILITY", 0.05),
            price_tick_size: num("PRICE_TICK_SIZE", 0.01),
            tick_overrides: parse_tick_overrides(common::env::var("MARKET_TICK_OVERRIDES").as_deref()),
        }
    }

    fn market_tick_ms(&self, market: &str) -> u64 {
        self.tick_overrides
            .get(market)
            .copied()
            .or_else(|| observed_cadence_ms(market))
            .unwrap_or(self.tick_ms)
    }
}

fn parse_tick_overrides(raw: Option<&str>) -> HashMap<String, u64> {
    let Some(raw) = raw else {
        return HashMap::new();
    };
    let Ok(parsed) = serde_json::from_str::<HashMap<String, serde_json::Value>>(raw) else {
        return HashMap::new();
    };
    parsed
        .into_iter()
        .filter_map(|(market, v)| {
            let ms = js_number_from_json(&v);
            (ms.is_finite() && ms > 0.0).then_some((market, ms as u64))
        })
        .collect()
}

#[derive(Clone, Copy)]
struct RampSnapshot {
    from: f64,
    to: f64,
    started_at: Instant,
}

impl RampSnapshot {
    fn price_at(&self, now: Instant) -> f64 {
        let elapsed = now.saturating_duration_since(self.started_at).as_secs_f64() * 1000.0;
        let t = (elapsed / RAMP_WINDOW_MS).min(1.0);
        self.from + (self.to - self.from) * t
    }
}

#[derive(Default)]
struct Prices {
    real: IndexMap<String, f64>,
    targets: HashMap<String, RampSnapshot>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Ticker {
    symbol: String,
    #[serde(default)]
    last_price: Option<serde_json::Value>,
}

#[derive(Deserialize, Default)]
struct Depth {
    #[serde(default)]
    bids: Vec<Vec<serde_json::Value>>,
    #[serde(default)]
    asks: Vec<Vec<serde_json::Value>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OpenOrder {
    order_id: String,
    side: String,
    price: serde_json::Value,
}

struct Bot {
    cfg: Config,
    http: reqwest::Client,
    prices: Mutex<Prices>,
}

fn counterpart(sym: &str) -> String {
    match sym.strip_suffix("_PERP") {
        Some(base) => base.to_string(),
        None => format!("{sym}_PERP"),
    }
}

impl Bot {
    async fn fetch_tickers(&self) -> reqwest::Result<Vec<Ticker>> {
        self.http
            .get(format!("{}/api/v1/tickers", self.cfg.base_url))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await
    }

    async fn refresh_real_prices(&self) {
        let tickers = match self.fetch_tickers().await {
            Ok(t) => t,
            Err(e) => {
                tracing::error!("refreshRealPrices error: {e}");
                return;
            }
        };
        let price_map: HashMap<&str, f64> = tickers
            .iter()
            .filter_map(|t| {
                let v = t.last_price.as_ref().map(js_number_from_json).unwrap_or(0.0);
                (v.is_finite() && v > 0.0).then_some((t.symbol.as_str(), v))
            })
            .collect();

        let now = Instant::now();
        let mut prices = self.prices.lock().expect("prices poisoned");
        for t in &tickers {
            let real = price_map
                .get(t.symbol.as_str())
                .or_else(|| price_map.get(counterpart(&t.symbol).as_str()))
                .copied()
                .unwrap_or(DEFAULT_PRICE);
            let prev = prices.real.insert(t.symbol.clone(), real);
            let snapshot = match prev {
                None => RampSnapshot {
                    from: real,
                    to: real,
                    started_at: now,
                },
                Some(prev) => {
                    let from = prices
                        .targets
                        .get(&t.symbol)
                        .map(|s| s.price_at(now))
                        .unwrap_or(prev);
                    RampSnapshot {
                        from,
                        to: real,
                        started_at: now,
                    }
                }
            };
            prices.targets.insert(t.symbol.clone(), snapshot);
        }
    }

    fn target_for(&self, market: &str) -> Option<f64> {
        let prices = self.prices.lock().expect("prices poisoned");
        prices.targets.get(market).map(|s| s.price_at(Instant::now()))
    }

    async fn get_depth(&self, market: &str) -> Option<Depth> {
        let res = self
            .http
            .get(format!("{}/api/v1/depth", self.cfg.base_url))
            .query(&[("symbol", market)])
            .send()
            .await
            .ok()?;
        res.error_for_status().ok()?.json().await.ok()
    }

    async fn get_open_orders(&self, market: &str) -> Vec<OpenOrder> {
        let res = self
            .http
            .get(format!("{}/api/v1/order/open", self.cfg.base_url))
            .query(&[("userId", self.cfg.user_id.as_str()), ("market", market)])
            .send()
            .await;
        match res {
            Ok(r) => match r.error_for_status() {
                Ok(r) => r.json().await.unwrap_or_default(),
                Err(_) => vec![],
            },
            Err(_) => vec![],
        }
    }

    fn quantize_to_tick(&self, price: f64) -> f64 {
        (price / self.cfg.price_tick_size).round() * self.cfg.price_tick_size
    }

    async fn place_order(&self, market: &str, side: &str, price: f64, quantity: f64) {
        let _ = self
            .http
            .post(format!("{}/api/v1/order", self.cfg.base_url))
            .json(&serde_json::json!({
                "market": market,
                "price": format!("{price:.2}"),
                "quantity": format!("{quantity:.3}"),
                "side": side,
                "userId": self.cfg.user_id,
            }))
            .send()
            .await;
    }

    async fn cancel_order(&self, market: &str, order_id: &str) {
        let _ = self
            .http
            .delete(format!("{}/api/v1/order", self.cfg.base_url))
            .json(&serde_json::json!({ "orderId": order_id, "market": market }))
            .send()
            .await;
    }

    async fn tick_market(&self, market: &str) {
        let Some(target) = self.target_for(market).filter(|t| *t > 0.0) else {
            return;
        };

        let (depth, open_orders) = tokio::join!(self.get_depth(market), self.get_open_orders(market));
        let (bid, ask) = best_bid_ask(depth.as_ref());

        let local_mid = match (bid, ask) {
            (Some(b), Some(a)) => (b + a) / 2.0,
            _ => bid.or(ask).unwrap_or(target),
        };
        let ladder_center = if bid.is_some() && ask.is_some() {
            local_mid
        } else {
            local_mid * 0.7 + target * 0.3
        };

        let mut cancels: Vec<String> = Vec::new();
        let mut places: Vec<(&'static str, f64, f64)> = Vec::new();
        {
            let mut rng = rand::thread_rng();
            let stale_abs = target * STALE_BPS / 10_000.0;
            for o in &open_orders {
                let p = js_number_from_json(&o.price);
                let too_far = (p - target).abs() > stale_abs;
                let wrong_side = (o.side == "buy" && p >= target) || (o.side == "sell" && p <= target);
                if too_far || wrong_side || rng.gen::<f64>() < self.cfg.random_cancel_probability {
                    cancels.push(o.order_id.clone());
                }
            }

            let diff = target - local_mid;
            let drift_bps = diff.abs() / target * 10_000.0;
            if let (Some(b), Some(a)) = (bid, ask) {
                if drift_bps > 2.0 {
                    let qty = TAKER_MIN_QTY + rng.gen::<f64>() * (TAKER_MAX_QTY - TAKER_MIN_QTY);
                    if diff > 0.0 {
                        places.push(("buy", a * 1.0005, qty));
                    } else {
                        places.push(("sell", b * 0.9995, qty));
                    }
                } else if rng.gen::<f64>() < 0.5 {
                    let qty = TAKER_MIN_QTY + rng.gen::<f64>() * 0.15;
                    if rng.gen::<f64>() < 0.5 {
                        places.push(("buy", a, qty));
                    } else {
                        places.push(("sell", b, qty));
                    }
                }
            }

            let tick = self.cfg.price_tick_size;
            let levels = self.cfg.ladder_levels;
            let spread = target * LADDER_SPREAD_BPS / 10_000.0;
            let raw_step = spread / f64::from(levels);
            let max_per_level_step = ladder_center * self.cfg.ladder_per_level_max_bps / 10_000.0;
            let step = tick.max(raw_step.min(max_per_level_step.max(tick)));
            for i in 1..=levels {
                let jitter = 1.0 + (rng.gen::<f64>() - 0.5) * 0.08;
                let offset = step * f64::from(i) * jitter;
                let bid_price = self.quantize_to_tick(ladder_center - offset);
                let ask_price = self.quantize_to_tick(ladder_center + offset);
                if bid_price <= 0.0 || ask_price <= 0.0 || bid_price >= ask_price {
                    continue;
                }
                let qty = MAKER_QTY * (0.5 + rng.gen::<f64>());
                places.push(("buy", bid_price, qty));
                places.push(("sell", ask_price, qty));
            }
        }

        let cancel_futs = cancels.iter().map(|id| self.cancel_order(market, id));
        let place_futs = places
            .iter()
            .map(|(side, price, qty)| self.place_order(market, side, *price, *qty));
        tokio::join!(join_all(cancel_futs), join_all(place_futs));
    }
}

fn best_bid_ask(depth: Option<&Depth>) -> (Option<f64>, Option<f64>) {
    let Some(depth) = depth else {
        return (None, None);
    };
    let price = |level: &Vec<serde_json::Value>| level.first().map(js_number_from_json);
    let bid = depth
        .bids
        .iter()
        .filter_map(price)
        .fold(None, |best: Option<f64>, v| {
            Some(best.map_or(v, |b| if v > b { v } else { b }))
        });
    let ask = depth
        .asks
        .iter()
        .filter_map(price)
        .fold(None, |best: Option<f64>, v| {
            Some(best.map_or(v, |b| if v < b { v } else { b }))
        });
    (bid, ask)
}

fn start_market_loop(bot: Arc<Bot>, market: String, base_tick_ms: u64, initial_delay_ms: u64) {
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(initial_delay_ms)).await;
        loop {
            bot.tick_market(&market).await;
            let jitter = (base_tick_ms as f64 * 0.12 * rand::random::<f64>()).floor() as u64;
            tokio::time::sleep(Duration::from_millis(base_tick_ms + jitter)).await;
        }
    });
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    common::env::bootstrap();
    let bot = Arc::new(Bot {
        cfg: Config::from_env(),
        http: reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .build()?,
        prices: Mutex::default(),
    });

    tokio::time::sleep(Duration::from_secs(5)).await;
    let markets: Vec<String> = loop {
        bot.refresh_real_prices().await;
        let markets: Vec<String> = bot
            .prices
            .lock()
            .expect("prices poisoned")
            .real
            .keys()
            .cloned()
            .collect();
        if !markets.is_empty() {
            break markets;
        }
        tracing::warn!("no markets yet, retrying in 5s");
        tokio::time::sleep(Duration::from_secs(5)).await;
    };

    let refresher = bot.clone();
    tokio::spawn(async move {
        let mut tick = tokio::time::interval_at(
            tokio::time::Instant::now() + REAL_PRICE_REFRESH,
            REAL_PRICE_REFRESH,
        );
        loop {
            tick.tick().await;
            refresher.refresh_real_prices().await;
        }
    });

    tracing::info!("market-maker starting on {} markets", markets.len());
    for (i, market) in markets.into_iter().enumerate() {
        let tick_ms = bot.cfg.market_tick_ms(&market);
        tracing::info!("loop {market} every ~{tick_ms}ms");
        start_market_loop(bot.clone(), market, tick_ms, i as u64 * 40);
    }

    tokio::signal::ctrl_c().await?;
    Ok(())
}
