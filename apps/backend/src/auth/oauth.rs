use actix_web::http::StatusCode;
use actix_web::{web, HttpRequest, HttpResponse};
use base64::Engine;
use chrono::Duration;
use database::auth::{self as db, Account, User};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::cookies::{self, STATE};
use super::email_password::grant_signup_balance;
use super::session::create_session;
use super::{check_origin, generate_id, is_trusted_url, random_string};
use crate::body::JsonBody;
use crate::config::OAuthProvider;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;

const STATE_EXPIRES_IN: Duration = Duration::minutes(10);

#[derive(Clone, Copy, PartialEq)]
enum Provider {
    Github,
    Google,
}

impl Provider {
    fn parse(s: &str) -> Option<Self> {
        match s {
            "github" => Some(Self::Github),
            "google" => Some(Self::Google),
            _ => None,
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Github => "github",
            Self::Google => "google",
        }
    }

    fn credentials(self, state: &AppState) -> Option<&OAuthProvider> {
        match self {
            Self::Github => state.auth.github.as_ref(),
            Self::Google => state.auth.google.as_ref(),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StateData {
    callback_url: String,
    code_verifier: String,
    #[serde(default)]
    error_url: Option<String>,
    #[serde(default)]
    new_user_url: Option<String>,
}

fn redirect_uri(state: &AppState, provider: Provider) -> String {
    format!("{}/api/auth/callback/{}", state.auth.base_url, provider.id())
}

fn pkce_challenge(verifier: &str) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

pub async fn sign_in_social(
    state: web::Data<AppState>,
    req: HttpRequest,
    body: JsonBody,
) -> ApiResult<HttpResponse> {
    check_origin(&state, &req)?;
    let provider_name = body.str("provider").unwrap_or_default();
    let not_found = || ApiError::with_code(StatusCode::NOT_FOUND, "PROVIDER_NOT_FOUND", "Provider not found");
    let provider = Provider::parse(provider_name).ok_or_else(not_found)?;
    let creds = provider.credentials(&state).ok_or_else(not_found)?;

    let opt_url = |key: &str| -> Result<Option<String>, ApiError> {
        match body.str(key).filter(|s| !s.is_empty()) {
            Some(u) if !is_trusted_url(&state, u) => Err(ApiError::with_code(
                StatusCode::FORBIDDEN,
                "INVALID_CALLBACKURL",
                "Invalid callbackURL",
            )),
            other => Ok(other.map(str::to_string)),
        }
    };
    let callback_url = opt_url("callbackURL")?.unwrap_or_else(|| "/".into());
    let error_url = opt_url("errorCallbackURL")?;
    let new_user_url = opt_url("newUserCallbackURL")?;

    let oauth_state = random_string(32);
    let code_verifier = random_string(128);
    let data = StateData {
        callback_url,
        code_verifier: code_verifier.clone(),
        error_url,
        new_user_url,
    };
    db::upsert_verification(
        &state.db,
        &generate_id(),
        &oauth_state,
        &serde_json::to_string(&data).map_err(ApiError::internal)?,
        database::now() + STATE_EXPIRES_IN,
    )
    .await?;

    let mut url = match provider {
        Provider::Github => url::Url::parse("https://github.com/login/oauth/authorize"),
        Provider::Google => url::Url::parse("https://accounts.google.com/o/oauth2/v2/auth"),
    }
    .map_err(ApiError::internal)?;
    {
        let mut q = url.query_pairs_mut();
        q.append_pair("client_id", &creds.client_id)
            .append_pair("redirect_uri", &redirect_uri(&state, provider))
            .append_pair("state", &oauth_state)
            .append_pair("response_type", "code");
        match provider {
            Provider::Github => {
                q.append_pair("scope", "read:user user:email");
            }
            Provider::Google => {
                q.append_pair("scope", "email profile openid")
                    .append_pair("code_challenge", &pkce_challenge(&code_verifier))
                    .append_pair("code_challenge_method", "S256")
                    .append_pair("include_granted_scopes", "true");
            }
        }
    }

    Ok(HttpResponse::Ok()
        .append_header((
            "set-cookie",
            cookies::set_cookie(
                &state.auth,
                STATE,
                &oauth_state,
                Some(STATE_EXPIRES_IN.num_seconds()),
                true,
            ),
        ))
        .json(json!({ "url": url.as_str(), "redirect": true })))
}

#[derive(Deserialize)]
pub struct CallbackQuery {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
}

fn redirect(location: &str) -> HttpResponse {
    HttpResponse::Found()
        .append_header(("location", location))
        .finish()
}

fn with_error(base: &str, error: &str) -> String {
    let sep = if base.contains('?') { '&' } else { '?' };
    format!(
        "{base}{sep}error={}",
        url::form_urlencoded::byte_serialize(error.as_bytes()).collect::<String>()
    )
}

struct ProviderUser {
    account_id: String,
    email: String,
    email_verified: bool,
    name: String,
    image: Option<String>,
}

struct Tokens {
    access_token: String,
    refresh_token: Option<String>,
    id_token: Option<String>,
    expires_in: Option<i64>,
    scope: Option<String>,
}

pub async fn callback(
    state: web::Data<AppState>,
    req: HttpRequest,
    path: web::Path<String>,
    query: web::Query<CallbackQuery>,
) -> ApiResult<HttpResponse> {
    let fallback_error = format!("{}/api/auth/error", state.auth.base_url);
    let clear_state = cookies::delete_cookie(&state.auth, STATE);

    let Some(provider) = Provider::parse(&path) else {
        return Ok(redirect(&with_error(&fallback_error, "provider_not_found")));
    };
    let Some(oauth_state) = query.state.clone() else {
        return Ok(redirect(&with_error(&fallback_error, "state_not_found")));
    };
    let Some(v) = db::find_verification(&state.db, &oauth_state).await? else {
        return Ok(redirect(&with_error(
            &fallback_error,
            "please_restart_the_process",
        )));
    };
    db::delete_verification(&state.db, &oauth_state).await?;
    let Ok(data) = serde_json::from_str::<StateData>(&v.value) else {
        return Ok(redirect(&with_error(
            &fallback_error,
            "please_restart_the_process",
        )));
    };
    let error_base = data
        .error_url
        .clone()
        .unwrap_or_else(|| data.callback_url.clone());
    let fail = |code: &str| {
        HttpResponse::Found()
            .append_header(("location", with_error(&error_base, code)))
            .append_header(("set-cookie", clear_state.clone()))
            .finish()
    };

    if v.expires_at < database::now() {
        return Ok(fail("please_restart_the_process"));
    }
    if cookies::signed_cookie(&req, &state.auth, STATE).as_deref() != Some(oauth_state.as_str()) {
        return Ok(fail("state_mismatch"));
    }
    if let Some(err) = &query.error {
        return Ok(fail(err));
    }
    let Some(code) = query.code.as_deref() else {
        return Ok(fail("no_code"));
    };
    let Some(creds) = provider.credentials(&state) else {
        return Ok(fail("provider_not_found"));
    };

    let tokens = match exchange_code(&state, provider, creds, code, &data.code_verifier).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("oauth code exchange with {} failed: {e:#}", provider.id());
            return Ok(fail("invalid_code"));
        }
    };
    let profile = match fetch_profile(&state, provider, &tokens.access_token).await {
        Ok(Some(p)) => p,
        Ok(None) => return Ok(fail("email_not_found")),
        Err(e) => {
            tracing::error!("fetching {} profile failed: {e:#}", provider.id());
            return Ok(fail("unable_to_get_user_info"));
        }
    };

    let (user, is_new) = match link_or_create_user(&state, provider, &profile, &tokens).await? {
        Some(r) => r,
        None => return Ok(fail("account_not_linked")),
    };
    if is_new {
        grant_signup_balance(&state, &user.id).await;
    }

    let (_, set_cookies) = create_session(&state, &req, &user.id, true).await?;
    let target = if is_new {
        data.new_user_url.unwrap_or(data.callback_url)
    } else {
        data.callback_url
    };
    let mut res = HttpResponse::Found();
    res.append_header(("location", target));
    res.append_header(("set-cookie", clear_state));
    for c in set_cookies {
        res.append_header(("set-cookie", c));
    }
    Ok(res.finish())
}

async fn link_or_create_user(
    state: &AppState,
    provider: Provider,
    profile: &ProviderUser,
    tokens: &Tokens,
) -> ApiResult<Option<(User, bool)>> {
    let expires_at = tokens.expires_in.map(|s| database::now() + Duration::seconds(s));

    if let Some(account) = db::find_account_by_provider(&state.db, provider.id(), &profile.account_id).await?
    {
        db::update_account_tokens(
            &state.db,
            &account.id,
            Some(&tokens.access_token),
            tokens.refresh_token.as_deref(),
            tokens.id_token.as_deref(),
            expires_at,
            tokens.scope.as_deref(),
        )
        .await?;
        return Ok(db::find_user_by_id(&state.db, &account.user_id)
            .await?
            .map(|u| (u, false)));
    }

    let now = database::now();
    let new_account = |user_id: &str| Account {
        id: generate_id(),
        account_id: profile.account_id.clone(),
        provider_id: provider.id().into(),
        user_id: user_id.to_string(),
        access_token: Some(tokens.access_token.clone()),
        refresh_token: tokens.refresh_token.clone(),
        id_token: tokens.id_token.clone(),
        access_token_expires_at: expires_at,
        refresh_token_expires_at: None,
        scope: tokens.scope.clone(),
        password: None,
        created_at: now,
        updated_at: now,
    };

    if let Some(mut user) = db::find_user_by_email(&state.db, &profile.email).await? {
        if !profile.email_verified {
            return Ok(None);
        }
        db::create_account(&state.db, &new_account(&user.id)).await?;
        if !user.email_verified {
            user = db::set_email_verified(&state.db, &user.id, true)
                .await?
                .unwrap_or(user);
        }
        return Ok(Some((user, false)));
    }

    let user = User {
        id: generate_id(),
        name: profile.name.clone(),
        email: profile.email.clone(),
        email_verified: profile.email_verified,
        image: profile.image.clone(),
        created_at: now,
        updated_at: now,
    };
    let mut tx = state.db.begin().await?;
    db::create_user(&mut *tx, &user).await?;
    db::create_account(&mut *tx, &new_account(&user.id)).await?;
    tx.commit().await?;
    Ok(Some((user, true)))
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: Option<String>,
    refresh_token: Option<String>,
    id_token: Option<String>,
    expires_in: Option<i64>,
    scope: Option<String>,
    error: Option<String>,
    error_description: Option<String>,
}

async fn exchange_code(
    state: &AppState,
    provider: Provider,
    creds: &OAuthProvider,
    code: &str,
    code_verifier: &str,
) -> anyhow::Result<Tokens> {
    let redirect = redirect_uri(state, provider);
    let mut form = vec![
        ("client_id", creds.client_id.as_str()),
        ("client_secret", creds.client_secret.as_str()),
        ("code", code),
        ("redirect_uri", redirect.as_str()),
        ("grant_type", "authorization_code"),
    ];
    let url = match provider {
        Provider::Github => "https://github.com/login/oauth/access_token",
        Provider::Google => {
            form.push(("code_verifier", code_verifier));
            "https://oauth2.googleapis.com/token"
        }
    };
    let res: TokenResponse = state
        .http
        .post(url)
        .header("accept", "application/json")
        .form(&form)
        .send()
        .await?
        .json()
        .await?;
    match res.access_token {
        Some(access_token) => Ok(Tokens {
            access_token,
            refresh_token: res.refresh_token,
            id_token: res.id_token,
            expires_in: res.expires_in,
            scope: res.scope,
        }),
        None => anyhow::bail!(
            "{}: {}",
            res.error.unwrap_or_else(|| "no access token".into()),
            res.error_description.unwrap_or_default()
        ),
    }
}

async fn fetch_profile(
    state: &AppState,
    provider: Provider,
    token: &str,
) -> anyhow::Result<Option<ProviderUser>> {
    match provider {
        Provider::Google => {
            let p: Value = state
                .http
                .get("https://openidconnect.googleapis.com/v1/userinfo")
                .bearer_auth(token)
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            let Some(email) = p["email"].as_str() else {
                return Ok(None);
            };
            Ok(Some(ProviderUser {
                account_id: p["sub"].as_str().unwrap_or_default().to_string(),
                email: email.to_lowercase(),
                email_verified: p["email_verified"].as_bool().unwrap_or(false),
                name: p["name"].as_str().unwrap_or(email).to_string(),
                image: p["picture"].as_str().map(str::to_string),
            }))
        }
        Provider::Github => {
            let gh = |url: &'static str| {
                state
                    .http
                    .get(url)
                    .bearer_auth(token)
                    .header("user-agent", "exchange-backend")
                    .header("accept", "application/vnd.github+json")
            };
            let p: Value = gh("https://api.github.com/user")
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            let emails: Vec<Value> = gh("https://api.github.com/user/emails")
                .send()
                .await?
                .error_for_status()?
                .json()
                .await
                .unwrap_or_default();
            let primary = emails
                .iter()
                .find(|e| e["primary"].as_bool() == Some(true))
                .or_else(|| emails.first());
            let email = p["email"]
                .as_str()
                .map(str::to_string)
                .or_else(|| primary.and_then(|e| e["email"].as_str()).map(str::to_string));
            let Some(email) = email.map(|e| e.to_lowercase()) else {
                return Ok(None);
            };
            let verified = emails.iter().any(|e| {
                e["email"].as_str().map(str::to_lowercase).as_deref() == Some(&email)
                    && e["verified"].as_bool() == Some(true)
            });
            let id = match &p["id"] {
                Value::Number(n) => n.to_string(),
                Value::String(s) => s.clone(),
                _ => anyhow::bail!("github profile has no id"),
            };
            Ok(Some(ProviderUser {
                account_id: id,
                name: p["name"]
                    .as_str()
                    .or(p["login"].as_str())
                    .unwrap_or(&email)
                    .to_string(),
                email,
                email_verified: verified,
                image: p["avatar_url"].as_str().map(str::to_string),
            }))
        }
    }
}

#[derive(Deserialize)]
pub struct ErrorQuery {
    error: Option<String>,
}

pub async fn error_page(query: web::Query<ErrorQuery>) -> HttpResponse {
    let error = query.error.clone().unwrap_or_else(|| "unknown_error".into());
    HttpResponse::BadRequest()
        .json(json!({ "code": error, "message": "Authentication failed. Please try again." }))
}
