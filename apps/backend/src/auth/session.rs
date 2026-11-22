use actix_web::{web, HttpRequest, HttpResponse};
use chrono::{Duration, NaiveDateTime, SecondsFormat};
use database::auth::{self as db, Session, User};
use serde_json::{json, Value};

use super::cookies::{self, DONT_REMEMBER, SESSION_TOKEN};
use super::{check_origin, generate_id};
use crate::error::ApiResult;
use crate::state::AppState;

const EXPIRES_IN: Duration = Duration::days(7);
const UPDATE_AGE: Duration = Duration::days(1);
const DONT_REMEMBER_EXPIRES_IN: Duration = Duration::days(1);

pub fn iso(t: NaiveDateTime) -> String {
    t.and_utc().to_rfc3339_opts(SecondsFormat::Millis, true)
}

pub fn user_json(u: &User) -> Value {
    json!({
        "id": u.id,
        "name": u.name,
        "email": u.email,
        "emailVerified": u.email_verified,
        "image": u.image,
        "createdAt": iso(u.created_at),
        "updatedAt": iso(u.updated_at),
    })
}

pub fn session_json(s: &Session) -> Value {
    json!({
        "id": s.id,
        "expiresAt": iso(s.expires_at),
        "token": s.token,
        "createdAt": iso(s.created_at),
        "updatedAt": iso(s.updated_at),
        "ipAddress": s.ip_address,
        "userAgent": s.user_agent,
        "userId": s.user_id,
    })
}

fn client_ip(req: &HttpRequest) -> Option<String> {
    req.headers()
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(',').next())
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .or_else(|| req.peer_addr().map(|a| a.ip().to_string()))
}

pub async fn create_session(
    state: &AppState,
    req: &HttpRequest,
    user_id: &str,
    remember: bool,
) -> sqlx::Result<(Session, Vec<String>)> {
    let now = database::now();
    let session = Session {
        id: generate_id(),
        expires_at: now
            + if remember {
                EXPIRES_IN
            } else {
                DONT_REMEMBER_EXPIRES_IN
            },
        token: generate_id(),
        created_at: now,
        updated_at: now,
        ip_address: client_ip(req),
        user_agent: req
            .headers()
            .get("user-agent")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string),
        user_id: user_id.to_string(),
    };
    db::create_session(&state.db, &session).await?;

    let mut set = vec![cookies::set_cookie(
        &state.auth,
        SESSION_TOKEN,
        &session.token,
        remember.then(|| EXPIRES_IN.num_seconds()),
        true,
    )];
    if !remember {
        set.push(cookies::set_cookie(
            &state.auth,
            DONT_REMEMBER,
            "true",
            None,
            true,
        ));
    }
    Ok((session, set))
}

pub async fn current_session(state: &AppState, req: &HttpRequest) -> ApiResult<Option<(Session, User)>> {
    let Some(token) = cookies::signed_cookie(req, &state.auth, SESSION_TOKEN) else {
        return Ok(None);
    };
    let Some((session, user)) = db::find_session_with_user(&state.db, &token).await? else {
        return Ok(None);
    };
    if session.expires_at <= database::now() {
        db::delete_session_by_token(&state.db, &token).await?;
        return Ok(None);
    }
    Ok(Some((session, user)))
}

fn clear_session_cookies(state: &AppState) -> [String; 2] {
    [
        cookies::delete_cookie(&state.auth, SESSION_TOKEN),
        cookies::delete_cookie(&state.auth, DONT_REMEMBER),
    ]
}

pub async fn get_session(state: web::Data<AppState>, req: HttpRequest) -> ApiResult<HttpResponse> {
    let Some((mut session, user)) = current_session(&state, &req).await? else {
        let mut res = HttpResponse::Ok();
        if cookies::has_cookie(&req, &state.auth, SESSION_TOKEN) {
            for c in clear_session_cookies(&state) {
                res.append_header(("set-cookie", c));
            }
        }
        return Ok(res.json(Value::Null));
    };

    let mut res = HttpResponse::Ok();
    let remembered = !cookies::has_cookie(&req, &state.auth, DONT_REMEMBER);
    let now = database::now();
    if remembered && session.expires_at - EXPIRES_IN + UPDATE_AGE <= now {
        session.expires_at = now + EXPIRES_IN;
        session.updated_at = now;
        db::extend_session(&state.db, &session.id, session.expires_at).await?;
        res.append_header((
            "set-cookie",
            cookies::set_cookie(
                &state.auth,
                SESSION_TOKEN,
                &session.token,
                Some(EXPIRES_IN.num_seconds()),
                true,
            ),
        ));
    }
    Ok(res.json(json!({ "session": session_json(&session), "user": user_json(&user) })))
}

pub async fn sign_out(state: web::Data<AppState>, req: HttpRequest) -> ApiResult<HttpResponse> {
    check_origin(&state, &req)?;
    if let Some(token) = cookies::signed_cookie(&req, &state.auth, SESSION_TOKEN) {
        db::delete_session_by_token(&state.db, &token).await?;
    }
    let mut res = HttpResponse::Ok();
    for c in clear_session_cookies(&state) {
        res.append_header(("set-cookie", c));
    }
    Ok(res.json(json!({ "success": true })))
}
