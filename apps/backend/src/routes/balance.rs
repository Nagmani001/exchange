use actix_web::{web, HttpResponse};
use common::assets::{is_supported_balance_asset, SUPPORTED_BALANCE_ASSETS};
use common::engine_messages::{ClaimBalanceData, MessageToEngine, UserData};
use common::num::js_to_string;
use serde_json::{json, Value};

use crate::auth::AuthUser;
use crate::body::JsonBody;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;

pub async fn get_balances(user: AuthUser, state: web::Data<AppState>) -> ApiResult<HttpResponse> {
    let response = state
        .engine
        .send_and_await(MessageToEngine::GetBalances(UserData { user_id: user.id }))
        .await?;
    Ok(HttpResponse::Ok().json(response.payload_json()))
}

pub async fn assets(_user: AuthUser) -> HttpResponse {
    HttpResponse::Ok().json(json!({ "assets": SUPPORTED_BALANCE_ASSETS }))
}

pub async fn claim(user: AuthUser, state: web::Data<AppState>, body: JsonBody) -> ApiResult<HttpResponse> {
    let asset = body.str("asset").filter(|a| !a.is_empty());
    let amount = body.get("amount").and_then(Value::as_f64);
    let (Some(asset), Some(amount)) = (asset, amount) else {
        return Err(ApiError::bad_request("asset and positive amount required"));
    };
    if amount <= 0.0 {
        return Err(ApiError::bad_request("asset and positive amount required"));
    }
    if !is_supported_balance_asset(asset) {
        return Err(ApiError::bad_request("Unsupported asset"));
    }

    let response = state
        .engine
        .send_and_await(MessageToEngine::ClaimBalance(ClaimBalanceData {
            user_id: user.id,
            asset: asset.to_string(),
            amount: js_to_string(amount),
            txn_id: uuid::Uuid::new_v4().to_string(),
        }))
        .await?;
    Ok(HttpResponse::Ok().json(response.payload_json()))
}
