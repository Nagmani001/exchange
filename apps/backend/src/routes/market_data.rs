use std::collections::{HashMap, HashSet};

use actix_web::{web, HttpResponse};
use chrono::{DateTime, SecondsFormat, Utc};
use common::engine_messages::{MarketData, MessageToEngine};
use common::num::{js_parse, js_to_string};
use serde_json::{json, Map, Value};

use crate::error::{ApiError, ApiResult};
use crate::state::AppState;

const BACKPACK_TICKERS_URL: &str = "https://api.backpack.exchange/api/v1/tickers";
const BACKPACK_OI_URL: &str = "https://api.backpack.exchange/api/v1/openInterest";
const BACKPACK_KLINES_URL: &str = "https://api.backpack.exchange/wapi/v1/marketDataKlines";

pub async fn depth(
    state: web::Data<AppState>,
    query: web::Query<HashMap<String, String>>,
) -> ApiResult<HttpResponse> {
    let market = query.get("symbol").cloned().unwrap_or_default();
    let response = state
        .engine
        .send_and_await(MessageToEngine::GetDepth(MarketData { market }))
        .await?;
    Ok(HttpResponse::Ok().json(response.payload_json()))
}

pub async fn trades() -> HttpResponse {
    HttpResponse::Ok().json(json!({}))
}

const INTERVAL_BUCKETS: [(&str, &str); 9] = [
    ("1m", "1 minute"),
    ("5m", "5 minutes"),
    ("15m", "15 minutes"),
    ("1h", "1 hour"),
    ("4h", "4 hours"),
    ("1d", "1 day"),
    ("1D", "1 day"),
    ("1w", "1 week"),
    ("1W", "1 week"),
];

fn iso(t: DateTime<Utc>) -> String {
    t.to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn unix_seconds(raw: Option<&String>) -> Option<DateTime<Utc>> {
    let secs = js_parse(raw.map(String::as_str).unwrap_or("NaN"));
    if !secs.is_finite() {
        return None;
    }
    DateTime::<Utc>::from_timestamp_millis((secs * 1000.0) as i64)
}

pub async fn klines(
    state: web::Data<AppState>,
    query: web::Query<HashMap<String, String>>,
) -> ApiResult<HttpResponse> {
    let Some(symbol) = query.get("symbol").filter(|s| !s.is_empty()) else {
        return Err(ApiError::bad_request("symbol is required"));
    };
    let interval = query.get("interval").map(String::as_str).unwrap_or("undefined");
    let Some((_, bucket)) = INTERVAL_BUCKETS.iter().find(|(k, _)| *k == interval) else {
        return Ok(HttpResponse::BadRequest().json(json!({
            "message": "invalid interval",
            "supported": INTERVAL_BUCKETS.iter().map(|(k, _)| *k).collect::<Vec<_>>(),
        })));
    };

    let fail = || {
        ApiError::new(
            actix_web::http::StatusCode::INTERNAL_SERVER_ERROR,
            "error fetching kline data",
        )
    };
    let (Some(start), Some(end)) = (
        unix_seconds(query.get("startTime")),
        unix_seconds(query.get("endTime")),
    ) else {
        tracing::error!("klines: invalid startTime/endTime");
        return Err(fail());
    };

    let rows = database::timescale::klines(&state.timescale, bucket, symbol, start, end)
        .await
        .map_err(|e| {
            tracing::error!("klines query failed: {e}");
            fail()
        })?;

    let out: Vec<Value> = rows
        .into_iter()
        .map(|r| {
            json!({
                "close": js_to_string(r.close),
                "end": iso(r.bucket),
                "high": js_to_string(r.high),
                "low": js_to_string(r.low),
                "open": js_to_string(r.open),
                "quoteVolume": js_to_string(r.quote_volume),
                "start": iso(r.bucket),
                "trades": r.trades,
                "volume": js_to_string(r.volume),
            })
        })
        .collect();
    Ok(HttpResponse::Ok().json(out))
}

fn upstream_error(what: &str, e: impl std::fmt::Display) -> ApiError {
    tracing::error!("failed to fetch {what} from backpack: {e}");
    ApiError::new(actix_web::http::StatusCode::BAD_GATEWAY, "upstream error")
}

async fn fetch_backpack(state: &AppState, url: &str, params: &[(&str, &str)]) -> reqwest::Result<Vec<Value>> {
    state
        .http
        .get(url)
        .header("accept", "application/json")
        .query(params)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await
}

async fn filtered_by_markets(
    state: &AppState,
    what: &str,
    url: &str,
    params: &[(&str, &str)],
) -> ApiResult<Vec<Value>> {
    let (data, allowed) = tokio::join!(
        fetch_backpack(state, url, params),
        database::markets::all_symbols(&state.db)
    );
    let data = data.map_err(|e| upstream_error(what, e))?;
    let allowed: HashSet<String> = allowed
        .map_err(|e| upstream_error(what, e))?
        .into_iter()
        .collect();
    Ok(data
        .into_iter()
        .filter(|d| {
            d.get("symbol")
                .and_then(Value::as_str)
                .is_some_and(|s| allowed.contains(s))
        })
        .collect())
}

pub async fn open_interest(state: web::Data<AppState>) -> ApiResult<HttpResponse> {
    let data = filtered_by_markets(&state, "open interest", BACKPACK_OI_URL, &[]).await?;
    Ok(HttpResponse::Ok().json(data))
}

pub async fn market_data_klines(
    state: web::Data<AppState>,
    query: web::Query<HashMap<String, String>>,
) -> ApiResult<HttpResponse> {
    let params: Vec<(&str, &str)> = ["interval", "startTime", "endTime", "symbol"]
        .into_iter()
        .filter_map(|k| {
            query
                .get(k)
                .filter(|v| k != "symbol" || !v.is_empty())
                .map(|v| (k, v.as_str()))
        })
        .collect();
    let data = filtered_by_markets(&state, "klines", BACKPACK_KLINES_URL, &params).await?;
    Ok(HttpResponse::Ok().json(data))
}

fn counterpart(sym: &str) -> String {
    match sym.strip_suffix("_PERP") {
        Some(base) => base.to_string(),
        None => format!("{sym}_PERP"),
    }
}

fn enrich_ticker(mut t: Map<String, Value>) -> Value {
    let symbol = t.get("symbol").and_then(Value::as_str).unwrap_or("").to_string();
    let parts: Vec<&str> = symbol.split('_').collect();
    let is_perp = parts.last() == Some(&"PERP");
    let base = parts.first().copied().unwrap_or("").to_string();
    let quote = parts.get(1).copied().unwrap_or("").to_string();
    let (category, name) = if is_perp {
        ("FUTURES", format!("{base} Perpetual"))
    } else {
        ("SPOT", format!("{base}/{quote}"))
    };
    t.insert("baseCurrency".into(), base.into());
    t.insert("quoteCurrency".into(), quote.into());
    t.insert("category".into(), category.into());
    t.insert("name".into(), name.into());
    Value::Object(t)
}

pub async fn tickers(state: web::Data<AppState>) -> ApiResult<HttpResponse> {
    let (data, allowed) = tokio::join!(
        fetch_backpack(&state, BACKPACK_TICKERS_URL, &[]),
        database::markets::all_symbols(&state.db)
    );
    let data = data.map_err(|e| upstream_error("tickers", e))?;
    let allowed = allowed.map_err(|e| upstream_error("tickers", e))?;

    let upstream: HashMap<String, Map<String, Value>> = data
        .into_iter()
        .filter_map(|t| match t {
            Value::Object(m) => {
                let sym = m.get("symbol")?.as_str()?.to_string();
                Some((sym, m))
            }
            _ => None,
        })
        .collect();

    let result: Vec<Value> = allowed
        .into_iter()
        .map(|symbol| {
            if let Some(direct) = upstream.get(&symbol) {
                return enrich_ticker(direct.clone());
            }
            let base = match upstream.get(&counterpart(&symbol)) {
                Some(fallback) => {
                    let mut m = fallback.clone();
                    m.insert("symbol".into(), symbol.into());
                    m
                }
                None => {
                    let mut m = Map::new();
                    m.insert("symbol".into(), symbol.into());
                    m.insert("lastPrice".into(), "".into());
                    m
                }
            };
            enrich_ticker(base)
        })
        .collect();
    Ok(HttpResponse::Ok().json(result))
}
