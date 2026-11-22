use actix_web::http::StatusCode;
use actix_web::{web, HttpRequest, HttpResponse};
use common::assets::SIGNUP_BONUS_USDC;
use common::engine_messages::{ClaimBalanceData, MessageToEngine};
use common::num::js_to_string;
use database::auth::{self as db, Account, User};
use serde_json::{json, Value};

use super::password::{self, MAX_PASSWORD_LENGTH, MIN_PASSWORD_LENGTH};
use super::session::{create_session, user_json};
use super::{check_origin, generate_id, is_trusted_url, is_valid_email};
use crate::body::JsonBody;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;

pub const CREDENTIAL_PROVIDER: &str = "credential";

pub fn validation_error(message: impl Into<String>) -> ApiError {
    ApiError::with_code(StatusCode::BAD_REQUEST, "VALIDATION_ERROR", message)
}

pub fn invalid_email() -> ApiError {
    ApiError::with_code(StatusCode::BAD_REQUEST, "INVALID_EMAIL", "Invalid email")
}

pub fn check_password_length(password: &str) -> Result<(), ApiError> {
    let len = password.chars().count();
    if len < MIN_PASSWORD_LENGTH {
        return Err(ApiError::with_code(
            StatusCode::BAD_REQUEST,
            "PASSWORD_TOO_SHORT",
            "Password too short",
        ));
    }
    if len > MAX_PASSWORD_LENGTH {
        return Err(ApiError::with_code(
            StatusCode::BAD_REQUEST,
            "PASSWORD_TOO_LONG",
            "Password too long",
        ));
    }
    Ok(())
}

fn required_str<'a>(body: &'a JsonBody, key: &str) -> Result<&'a str, ApiError> {
    body.str(key)
        .ok_or_else(|| validation_error(format!("[body.{key}] Invalid input: expected string")))
}

fn check_callback(state: &AppState, body: &JsonBody) -> Result<Option<String>, ApiError> {
    match body.str("callbackURL").filter(|s| !s.is_empty()) {
        Some(cb) if !is_trusted_url(state, cb) => Err(ApiError::with_code(
            StatusCode::FORBIDDEN,
            "INVALID_CALLBACKURL",
            "Invalid callbackURL",
        )),
        other => Ok(other.map(str::to_string)),
    }
}

pub async fn grant_signup_balance(state: &AppState, user_id: &str) {
    let res = state
        .engine
        .send_and_await(MessageToEngine::ClaimBalance(ClaimBalanceData {
            user_id: user_id.to_string(),
            asset: "USDC".into(),
            amount: js_to_string(SIGNUP_BONUS_USDC),
            txn_id: format!("signup-{user_id}"),
        }))
        .await;
    if let Err(e) = res {
        tracing::error!("Failed to grant signup balance for {user_id}: {e}");
    }
}

pub async fn sign_up(
    state: web::Data<AppState>,
    req: HttpRequest,
    body: JsonBody,
) -> ApiResult<HttpResponse> {
    check_origin(&state, &req)?;
    let name = required_str(&body, "name")?.to_string();
    let email = required_str(&body, "email")?.to_lowercase();
    let password = required_str(&body, "password")?.to_string();
    let image = body.str("image").map(str::to_string);
    check_callback(&state, &body)?;

    if !is_valid_email(&email) {
        return Err(invalid_email());
    }
    check_password_length(&password)?;

    if let Some(existing) = db::find_user_by_email(&state.db, &email).await? {
        if existing.email_verified {
            return Err(ApiError::with_code(
                StatusCode::UNPROCESSABLE_ENTITY,
                "USER_ALREADY_EXISTS",
                "User already exists. Use another email.",
            ));
        }
        db::delete_user_cascade(&state.db, &existing.id).await?;
    }

    let now = database::now();
    let user = User {
        id: generate_id(),
        name,
        email,
        email_verified: false,
        image,
        created_at: now,
        updated_at: now,
    };
    let account = Account {
        id: generate_id(),
        account_id: user.id.clone(),
        provider_id: CREDENTIAL_PROVIDER.into(),
        user_id: user.id.clone(),
        access_token: None,
        refresh_token: None,
        id_token: None,
        access_token_expires_at: None,
        refresh_token_expires_at: None,
        scope: None,
        password: Some(password::hash(password).await),
        created_at: now,
        updated_at: now,
    };

    let mut tx = state.db.begin().await?;
    if let Err(e) = db::create_user(&mut *tx, &user).await {
        if e.as_database_error().is_some_and(|d| d.is_unique_violation()) {
            return Err(ApiError::with_code(
                StatusCode::UNPROCESSABLE_ENTITY,
                "USER_ALREADY_EXISTS",
                "User already exists. Use another email.",
            ));
        }
        return Err(e.into());
    }
    db::create_account(&mut *tx, &account).await?;
    tx.commit().await?;

    grant_signup_balance(&state, &user.id).await;

    Ok(HttpResponse::Ok().json(json!({ "token": Value::Null, "user": user_json(&user) })))
}

pub async fn sign_in(
    state: web::Data<AppState>,
    req: HttpRequest,
    body: JsonBody,
) -> ApiResult<HttpResponse> {
    check_origin(&state, &req)?;
    let email = required_str(&body, "email")?.to_lowercase();
    let password = required_str(&body, "password")?.to_string();
    let remember = body.get("rememberMe").and_then(Value::as_bool).unwrap_or(true);
    let callback = check_callback(&state, &body)?;

    if !is_valid_email(&email) {
        return Err(invalid_email());
    }

    let invalid = || {
        ApiError::with_code(
            StatusCode::UNAUTHORIZED,
            "INVALID_EMAIL_OR_PASSWORD",
            "Invalid email or password",
        )
    };

    let Some(user) = db::find_user_by_email(&state.db, &email).await? else {
        let _ = password::hash(password).await;
        return Err(invalid());
    };
    let hash = db::find_account(&state.db, &user.id, CREDENTIAL_PROVIDER)
        .await?
        .and_then(|a| a.password);
    let Some(hash) = hash else {
        let _ = password::hash(password).await;
        return Err(invalid());
    };
    if !password::verify(hash, password).await {
        return Err(invalid());
    }
    if !user.email_verified {
        return Err(ApiError::with_code(
            StatusCode::FORBIDDEN,
            "EMAIL_NOT_VERIFIED",
            "Email not verified",
        ));
    }

    let (session, set_cookies) = create_session(&state, &req, &user.id, remember).await?;
    let mut res = HttpResponse::Ok();
    for c in set_cookies {
        res.append_header(("set-cookie", c));
    }
    let mut out = json!({
        "redirect": callback.is_some(),
        "token": session.token,
        "user": user_json(&user),
    });
    if let Some(url) = callback {
        out["url"] = url.into();
    }
    Ok(res.json(out))
}
