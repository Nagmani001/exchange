use actix_web::{web, HttpResponse};
use serde_json::json;

use crate::auth::AuthUser;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;

pub async fn health() -> HttpResponse {
    HttpResponse::Ok().json(json!({ "message": "healthy" }))
}

pub async fn error() -> HttpResponse {
    HttpResponse::BadRequest().json(json!({ "message": "error" }))
}

pub async fn todos(_user: AuthUser, state: web::Data<AppState>) -> ApiResult<HttpResponse> {
    let todos: serde_json::Value = state
        .http
        .get("https://dummyjson.com/todos")
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(ApiError::internal)?
        .json()
        .await
        .map_err(ApiError::internal)?;
    Ok(HttpResponse::Ok().json(json!({ "todo": todos, "message": "failed" })))
}
