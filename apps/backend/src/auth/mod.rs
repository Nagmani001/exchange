mod cookies;
mod email_otp;
mod email_password;
mod oauth;
mod password;
mod session;

use std::future::Future;
use std::pin::Pin;

use actix_web::dev::Payload;
use actix_web::http::StatusCode;
use actix_web::{web, FromRequest, HttpRequest};
use rand::Rng;

use crate::error::ApiError;
use crate::state::AppState;

pub use session::current_session;

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(
        web::scope("/api/auth")
            .route("/get-session", web::get().to(session::get_session))
            .route("/sign-out", web::post().to(session::sign_out))
            .route("/sign-up/email", web::post().to(email_password::sign_up))
            .route("/sign-in/email", web::post().to(email_password::sign_in))
            .route("/sign-in/social", web::post().to(oauth::sign_in_social))
            .route("/callback/{provider}", web::get().to(oauth::callback))
            .route("/error", web::get().to(oauth::error_page))
            .route(
                "/email-otp/send-verification-otp",
                web::post().to(email_otp::send_verification_otp),
            )
            .route("/email-otp/verify-email", web::post().to(email_otp::verify_email))
            .route(
                "/email-otp/reset-password",
                web::post().to(email_otp::reset_password),
            )
            .route(
                "/ok",
                web::get().to(|| async { web::Json(serde_json::json!({ "ok": true })) }),
            ),
    );
}

pub struct AuthUser {
    pub id: String,
}

impl FromRequest for AuthUser {
    type Error = ApiError;
    type Future = Pin<Box<dyn Future<Output = Result<Self, Self::Error>>>>;

    fn from_request(req: &HttpRequest, _: &mut Payload) -> Self::Future {
        let req = req.clone();
        Box::pin(async move {
            let state = req
                .app_data::<web::Data<AppState>>()
                .ok_or_else(|| ApiError::internal("app state missing"))?;
            match current_session(state, &req).await? {
                Some((_, user)) => Ok(AuthUser { id: user.id }),
                None => Err(ApiError::new(StatusCode::FORBIDDEN, "unauthrized")),
            }
        })
    }
}

pub(crate) fn generate_id() -> String {
    random_string(32)
}

pub(crate) fn random_string(len: usize) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut rng = rand::thread_rng();
    (0..len)
        .map(|_| ALPHABET[rng.gen_range(0..ALPHABET.len())] as char)
        .collect()
}

pub(crate) fn is_valid_email(email: &str) -> bool {
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    !local.is_empty()
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && !email.chars().any(char::is_whitespace)
        && !domain.contains('@')
}

pub(crate) fn check_origin(state: &AppState, req: &HttpRequest) -> Result<(), ApiError> {
    let Some(origin) = req.headers().get("origin").and_then(|v| v.to_str().ok()) else {
        return Ok(());
    };
    let has_cookies = req.headers().contains_key("cookie");
    if has_cookies && origin != "null" && !is_trusted_origin(state, origin) {
        return Err(ApiError::with_code(
            StatusCode::FORBIDDEN,
            "INVALID_ORIGIN",
            "Invalid origin",
        ));
    }
    Ok(())
}

pub(crate) fn is_trusted_origin(state: &AppState, origin: &str) -> bool {
    let origin = origin.trim_end_matches('/');
    state.auth.trusted_origins.iter().any(|t| t == origin)
}

pub(crate) fn is_trusted_url(state: &AppState, target: &str) -> bool {
    if target.starts_with('/') && !target.starts_with("//") {
        return true;
    }
    match url::Url::parse(target) {
        Ok(u) => is_trusted_origin(state, &u.origin().ascii_serialization()),
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn email_validation() {
        assert!(super::is_valid_email("a@b.co"));
        assert!(!super::is_valid_email("a@b"));
        assert!(!super::is_valid_email("a b@c.de"));
        assert!(!super::is_valid_email("@c.de"));
    }
}
