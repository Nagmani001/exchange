use actix_web::{web, HttpResponse};
use common::engine_messages::{
    CancelOrderData, CreateOrderData, MessageFromEngine, MessageToEngine, OpenOrdersData,
};
use common::orderbook::Side;
use serde::Deserialize;
use serde_json::json;

use crate::body::{js_string, truthy, JsonBody};
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;

pub async fn create(state: web::Data<AppState>, body: JsonBody) -> ApiResult<HttpResponse> {
    let required = ["market", "price", "quantity", "side", "userId"];
    if required.iter().any(|k| !truthy(body.get(k))) {
        return Err(ApiError::bad_request(
            "market, price, quantity, side, and userId are required",
        ));
    }
    let Some(side) = body.str("side").and_then(Side::parse) else {
        return Err(ApiError::bad_request("side must be buy or sell"));
    };

    let response = state
        .engine
        .send_and_await(MessageToEngine::CreateOrder(CreateOrderData {
            market: js_string(body.get("market")),
            price: js_string(body.get("price")),
            quantity: js_string(body.get("quantity")),
            side,
            user_id: js_string(body.get("userId")),
        }))
        .await?;

    match response {
        MessageFromEngine::OrderPlaced(payload) => Ok(HttpResponse::Ok().json(payload)),
        MessageFromEngine::OrderCancelled(p) => {
            Err(ApiError::bad_request(p.error.unwrap_or_else(|| {
                "Order rejected. Check your balance and try again.".into()
            })))
        }
        _ => Err(ApiError::bad_request(
            "Order rejected. Check your balance and try again.",
        )),
    }
}

pub async fn cancel(state: web::Data<AppState>, body: JsonBody) -> ApiResult<HttpResponse> {
    let response = state
        .engine
        .send_and_await(MessageToEngine::CancelOrder(CancelOrderData {
            order_id: js_string(body.get("orderId")),
            market: js_string(body.get("market")),
        }))
        .await?;
    if let MessageFromEngine::OrderCancelled(p) = &response {
        if let Some(error) = &p.error {
            return Err(ApiError::bad_request(error.clone()));
        }
    }
    Ok(HttpResponse::Ok().json(response.payload_json()))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenOrdersQuery {
    #[serde(default)]
    user_id: String,
    #[serde(default)]
    market: String,
}

pub async fn open_orders(
    state: web::Data<AppState>,
    query: web::Query<OpenOrdersQuery>,
) -> ApiResult<HttpResponse> {
    let q = query.into_inner();
    let response = state
        .engine
        .send_and_await(MessageToEngine::GetOpenOrders(OpenOrdersData {
            user_id: q.user_id,
            market: q.market,
        }))
        .await?;
    let payload = response.payload_json();
    Ok(HttpResponse::Ok().json(if payload.is_null() { json!([]) } else { payload }))
}
