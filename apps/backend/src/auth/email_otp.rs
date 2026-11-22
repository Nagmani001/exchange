use actix_web::http::StatusCode;
use actix_web::{web, HttpRequest, HttpResponse};
use chrono::Duration;
use database::auth::{self as db, Account};
use rand::Rng;
use serde_json::{json, Value};

use super::cookies::constant_time_eq;
use super::email_password::{check_password_length, invalid_email, validation_error, CREDENTIAL_PROVIDER};
use super::password;
use super::session::user_json;
use super::{check_origin, generate_id, is_valid_email};
use crate::body::JsonBody;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;

const OTP_LENGTH: usize = 6;
const OTP_EXPIRES_IN: Duration = Duration::seconds(300);
const ALLOWED_ATTEMPTS: u32 = 3;
const OTP_TYPES: [&str; 3] = ["email-verification", "sign-in", "forget-password"];

fn identifier(kind: &str, email: &str) -> String {
    format!("{kind}-otp-{email}")
}

fn generate_otp() -> String {
    let mut rng = rand::thread_rng();
    (0..OTP_LENGTH)
        .map(|_| char::from(b'0' + rng.gen_range(0..10u8)))
        .collect()
}

fn email_from(body: &JsonBody) -> Result<String, ApiError> {
    let email = body
        .str("email")
        .ok_or_else(|| validation_error("[body.email] Invalid input: expected string"))?
        .to_lowercase();
    if !is_valid_email(&email) {
        return Err(invalid_email());
    }
    Ok(email)
}

fn otp_error(status: StatusCode, code: &'static str, message: &str) -> ApiError {
    ApiError::with_code(status, code, message)
}

async fn verify_otp(state: &AppState, kind: &str, email: &str, otp: &str) -> Result<(), ApiError> {
    let id = identifier(kind, email);
    let Some(v) = db::find_verification(&state.db, &id).await? else {
        return Err(otp_error(StatusCode::BAD_REQUEST, "INVALID_OTP", "Invalid OTP"));
    };
    if v.expires_at < database::now() {
        db::delete_verification(&state.db, &id).await?;
        return Err(otp_error(StatusCode::BAD_REQUEST, "OTP_EXPIRED", "OTP expired"));
    }
    let (stored, attempts) = v.value.split_once(':').unwrap_or((v.value.as_str(), "0"));
    let attempts: u32 = attempts.parse().unwrap_or(0);
    if attempts >= ALLOWED_ATTEMPTS {
        db::delete_verification(&state.db, &id).await?;
        return Err(otp_error(
            StatusCode::FORBIDDEN,
            "TOO_MANY_ATTEMPTS",
            "Too many attempts",
        ));
    }
    if !constant_time_eq(stored.as_bytes(), otp.as_bytes()) {
        db::update_verification_value(&state.db, &id, &format!("{stored}:{}", attempts + 1)).await?;
        return Err(otp_error(StatusCode::BAD_REQUEST, "INVALID_OTP", "Invalid OTP"));
    }
    db::delete_verification(&state.db, &id).await?;
    Ok(())
}

pub async fn send_verification_otp(
    state: web::Data<AppState>,
    req: HttpRequest,
    body: JsonBody,
) -> ApiResult<HttpResponse> {
    check_origin(&state, &req)?;
    let email = email_from(&body)?;
    let kind = body.str("type").unwrap_or_default();
    if !OTP_TYPES.contains(&kind) {
        return Err(validation_error("[body.type] Invalid option"));
    }

    if db::find_user_by_email(&state.db, &email).await?.is_none() {
        return Ok(HttpResponse::Ok().json(json!({ "success": true })));
    }

    let otp = generate_otp();
    db::upsert_verification(
        &state.db,
        &generate_id(),
        &identifier(kind, &email),
        &format!("{otp}:0"),
        database::now() + OTP_EXPIRES_IN,
    )
    .await?;

    if kind == "email-verification" || kind == "forget-password" {
        if let Err(e) = state
            .mailer
            .send(&email, "otp vefirication", &email::templates::otp(&otp))
            .await
        {
            tracing::error!("failed to send otp email to {email}: {e}");
            return Err(ApiError::with_code(
                StatusCode::INTERNAL_SERVER_ERROR,
                "FAILED_TO_SEND_OTP",
                "Failed to send verification code",
            ));
        }
    }
    Ok(HttpResponse::Ok().json(json!({ "success": true })))
}

pub async fn verify_email(
    state: web::Data<AppState>,
    req: HttpRequest,
    body: JsonBody,
) -> ApiResult<HttpResponse> {
    check_origin(&state, &req)?;
    let email = email_from(&body)?;
    let otp = body.str("otp").unwrap_or_default();
    verify_otp(&state, "email-verification", &email, otp).await?;

    let Some(user) = db::find_user_by_email(&state.db, &email).await? else {
        return Err(ApiError::with_code(
            StatusCode::BAD_REQUEST,
            "USER_NOT_FOUND",
            "User not found",
        ));
    };
    let user = db::set_email_verified(&state.db, &user.id, true)
        .await?
        .unwrap_or(user);
    Ok(HttpResponse::Ok().json(json!({ "status": true, "token": Value::Null, "user": user_json(&user) })))
}

pub async fn reset_password(
    state: web::Data<AppState>,
    req: HttpRequest,
    body: JsonBody,
) -> ApiResult<HttpResponse> {
    check_origin(&state, &req)?;
    let email = email_from(&body)?;
    let otp = body.str("otp").unwrap_or_default();
    let new_password = body
        .str("password")
        .ok_or_else(|| validation_error("[body.password] Invalid input: expected string"))?
        .to_string();

    verify_otp(&state, "forget-password", &email, otp).await?;

    let Some(user) = db::find_user_by_email(&state.db, &email).await? else {
        return Err(ApiError::with_code(
            StatusCode::BAD_REQUEST,
            "USER_NOT_FOUND",
            "User not found",
        ));
    };
    check_password_length(&new_password)?;
    let hash = password::hash(new_password).await;

    match db::find_account(&state.db, &user.id, CREDENTIAL_PROVIDER).await? {
        Some(account) => db::update_account_password(&state.db, &account.id, &hash).await?,
        None => {
            let now = database::now();
            db::create_account(
                &state.db,
                &Account {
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
                    password: Some(hash),
                    created_at: now,
                    updated_at: now,
                },
            )
            .await?
        }
    }
    if !user.email_verified {
        db::set_email_verified(&state.db, &user.id, true).await?;
    }
    Ok(HttpResponse::Ok().json(json!({ "success": true })))
}
