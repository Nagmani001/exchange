use chrono::NaiveDateTime;
use sqlx::{Executor, Postgres};

use crate::PgPool;

#[derive(Debug, Clone, sqlx::FromRow)]
#[sqlx(rename_all = "camelCase")]
pub struct User {
    pub id: String,
    pub name: String,
    pub email: String,
    pub email_verified: bool,
    pub image: Option<String>,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
}

#[derive(Debug, Clone, sqlx::FromRow)]
#[sqlx(rename_all = "camelCase")]
pub struct Session {
    pub id: String,
    pub expires_at: NaiveDateTime,
    pub token: String,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
    pub user_id: String,
}

#[derive(Debug, Clone, sqlx::FromRow)]
#[sqlx(rename_all = "camelCase")]
pub struct Account {
    pub id: String,
    pub account_id: String,
    pub provider_id: String,
    pub user_id: String,
    pub access_token: Option<String>,
    pub refresh_token: Option<String>,
    pub id_token: Option<String>,
    pub access_token_expires_at: Option<NaiveDateTime>,
    pub refresh_token_expires_at: Option<NaiveDateTime>,
    pub scope: Option<String>,
    pub password: Option<String>,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
}

#[derive(Debug, Clone, sqlx::FromRow)]
#[sqlx(rename_all = "camelCase")]
pub struct Verification {
    pub id: String,
    pub identifier: String,
    pub value: String,
    pub expires_at: NaiveDateTime,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
}

const USER_COLS: &str = r#""id", "name", "email", "emailVerified", "image", "createdAt", "updatedAt""#;
const SESSION_COLS: &str =
    r#""id", "expiresAt", "token", "createdAt", "updatedAt", "ipAddress", "userAgent", "userId""#;
const ACCOUNT_COLS: &str = r#""id", "accountId", "providerId", "userId", "accessToken", "refreshToken", "idToken", "accessTokenExpiresAt", "refreshTokenExpiresAt", "scope", "password", "createdAt", "updatedAt""#;
const VERIFICATION_COLS: &str = r#""id", "identifier", "value", "expiresAt", "createdAt", "updatedAt""#;

pub async fn find_user_by_email(pool: &PgPool, email: &str) -> sqlx::Result<Option<User>> {
    sqlx::query_as(&format!(r#"SELECT {USER_COLS} FROM "user" WHERE "email" = $1"#))
        .bind(email)
        .fetch_optional(pool)
        .await
}

pub async fn find_user_by_id(pool: &PgPool, id: &str) -> sqlx::Result<Option<User>> {
    sqlx::query_as(&format!(r#"SELECT {USER_COLS} FROM "user" WHERE "id" = $1"#))
        .bind(id)
        .fetch_optional(pool)
        .await
}

pub async fn create_user<'e, E: Executor<'e, Database = Postgres>>(
    executor: E,
    user: &User,
) -> sqlx::Result<()> {
    sqlx::query(
        r#"INSERT INTO "user" ("id", "name", "email", "emailVerified", "image", "createdAt", "updatedAt")
           VALUES ($1, $2, $3, $4, $5, $6, $7)"#,
    )
    .bind(&user.id)
    .bind(&user.name)
    .bind(&user.email)
    .bind(user.email_verified)
    .bind(&user.image)
    .bind(user.created_at)
    .bind(user.updated_at)
    .execute(executor)
    .await
    .map(|_| ())
}

pub async fn set_email_verified(pool: &PgPool, user_id: &str, verified: bool) -> sqlx::Result<Option<User>> {
    sqlx::query_as(&format!(
        r#"UPDATE "user" SET "emailVerified" = $2, "updatedAt" = $3 WHERE "id" = $1 RETURNING {USER_COLS}"#
    ))
    .bind(user_id)
    .bind(verified)
    .bind(crate::now())
    .fetch_optional(pool)
    .await
}

pub async fn delete_user_cascade(pool: &PgPool, user_id: &str) -> sqlx::Result<()> {
    let mut tx = pool.begin().await?;
    sqlx::query(r#"DELETE FROM "account" WHERE "userId" = $1"#)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query(r#"DELETE FROM "session" WHERE "userId" = $1"#)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query(r#"DELETE FROM "user" WHERE "id" = $1"#)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await
}

pub async fn create_account<'e, E: Executor<'e, Database = Postgres>>(
    executor: E,
    account: &Account,
) -> sqlx::Result<()> {
    sqlx::query(
        r#"INSERT INTO "account" ("id", "accountId", "providerId", "userId", "accessToken", "refreshToken",
             "idToken", "accessTokenExpiresAt", "refreshTokenExpiresAt", "scope", "password", "createdAt", "updatedAt")
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)"#,
    )
    .bind(&account.id)
    .bind(&account.account_id)
    .bind(&account.provider_id)
    .bind(&account.user_id)
    .bind(&account.access_token)
    .bind(&account.refresh_token)
    .bind(&account.id_token)
    .bind(account.access_token_expires_at)
    .bind(account.refresh_token_expires_at)
    .bind(&account.scope)
    .bind(&account.password)
    .bind(account.created_at)
    .bind(account.updated_at)
    .execute(executor)
    .await
    .map(|_| ())
}

pub async fn find_account(pool: &PgPool, user_id: &str, provider_id: &str) -> sqlx::Result<Option<Account>> {
    sqlx::query_as(&format!(
        r#"SELECT {ACCOUNT_COLS} FROM "account" WHERE "userId" = $1 AND "providerId" = $2 LIMIT 1"#
    ))
    .bind(user_id)
    .bind(provider_id)
    .fetch_optional(pool)
    .await
}

pub async fn find_account_by_provider(
    pool: &PgPool,
    provider_id: &str,
    account_id: &str,
) -> sqlx::Result<Option<Account>> {
    sqlx::query_as(&format!(
        r#"SELECT {ACCOUNT_COLS} FROM "account" WHERE "providerId" = $1 AND "accountId" = $2 LIMIT 1"#
    ))
    .bind(provider_id)
    .bind(account_id)
    .fetch_optional(pool)
    .await
}

pub async fn update_account_password(
    pool: &PgPool,
    account_id: &str,
    password_hash: &str,
) -> sqlx::Result<()> {
    sqlx::query(r#"UPDATE "account" SET "password" = $2, "updatedAt" = $3 WHERE "id" = $1"#)
        .bind(account_id)
        .bind(password_hash)
        .bind(crate::now())
        .execute(pool)
        .await
        .map(|_| ())
}

pub async fn update_account_tokens(
    pool: &PgPool,
    account_id: &str,
    access_token: Option<&str>,
    refresh_token: Option<&str>,
    id_token: Option<&str>,
    access_token_expires_at: Option<NaiveDateTime>,
    scope: Option<&str>,
) -> sqlx::Result<()> {
    sqlx::query(
        r#"UPDATE "account" SET
             "accessToken" = COALESCE($2, "accessToken"),
             "refreshToken" = COALESCE($3, "refreshToken"),
             "idToken" = COALESCE($4, "idToken"),
             "accessTokenExpiresAt" = COALESCE($5, "accessTokenExpiresAt"),
             "scope" = COALESCE($6, "scope"),
             "updatedAt" = $7
           WHERE "id" = $1"#,
    )
    .bind(account_id)
    .bind(access_token)
    .bind(refresh_token)
    .bind(id_token)
    .bind(access_token_expires_at)
    .bind(scope)
    .bind(crate::now())
    .execute(pool)
    .await
    .map(|_| ())
}

pub async fn create_session(pool: &PgPool, session: &Session) -> sqlx::Result<()> {
    sqlx::query(
        r#"INSERT INTO "session" ("id", "expiresAt", "token", "createdAt", "updatedAt", "ipAddress", "userAgent", "userId")
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8)"#,
    )
    .bind(&session.id)
    .bind(session.expires_at)
    .bind(&session.token)
    .bind(session.created_at)
    .bind(session.updated_at)
    .bind(&session.ip_address)
    .bind(&session.user_agent)
    .bind(&session.user_id)
    .execute(pool)
    .await
    .map(|_| ())
}

pub async fn find_session_with_user(pool: &PgPool, token: &str) -> sqlx::Result<Option<(Session, User)>> {
    let session: Option<Session> = sqlx::query_as(&format!(
        r#"SELECT {SESSION_COLS} FROM "session" WHERE "token" = $1"#
    ))
    .bind(token)
    .fetch_optional(pool)
    .await?;
    let Some(session) = session else {
        return Ok(None);
    };
    let user = find_user_by_id(pool, &session.user_id).await?;
    Ok(user.map(|u| (session, u)))
}

pub async fn extend_session(pool: &PgPool, session_id: &str, expires_at: NaiveDateTime) -> sqlx::Result<()> {
    sqlx::query(r#"UPDATE "session" SET "expiresAt" = $2, "updatedAt" = $3 WHERE "id" = $1"#)
        .bind(session_id)
        .bind(expires_at)
        .bind(crate::now())
        .execute(pool)
        .await
        .map(|_| ())
}

pub async fn delete_session_by_token(pool: &PgPool, token: &str) -> sqlx::Result<()> {
    sqlx::query(r#"DELETE FROM "session" WHERE "token" = $1"#)
        .bind(token)
        .execute(pool)
        .await
        .map(|_| ())
}

pub async fn upsert_verification(
    pool: &PgPool,
    id: &str,
    identifier: &str,
    value: &str,
    expires_at: NaiveDateTime,
) -> sqlx::Result<()> {
    let now = crate::now();
    sqlx::query(
        r#"INSERT INTO "verification" ("id", "identifier", "value", "expiresAt", "createdAt", "updatedAt")
           VALUES ($1, $2, $3, $4, $5, $5)
           ON CONFLICT ("identifier") DO UPDATE
             SET "value" = EXCLUDED."value", "expiresAt" = EXCLUDED."expiresAt", "updatedAt" = EXCLUDED."updatedAt""#,
    )
    .bind(id)
    .bind(identifier)
    .bind(value)
    .bind(expires_at)
    .bind(now)
    .execute(pool)
    .await
    .map(|_| ())
}

pub async fn find_verification(pool: &PgPool, identifier: &str) -> sqlx::Result<Option<Verification>> {
    sqlx::query_as(&format!(
        r#"SELECT {VERIFICATION_COLS} FROM "verification" WHERE "identifier" = $1"#
    ))
    .bind(identifier)
    .fetch_optional(pool)
    .await
}

pub async fn update_verification_value(pool: &PgPool, identifier: &str, value: &str) -> sqlx::Result<()> {
    sqlx::query(r#"UPDATE "verification" SET "value" = $2, "updatedAt" = $3 WHERE "identifier" = $1"#)
        .bind(identifier)
        .bind(value)
        .bind(crate::now())
        .execute(pool)
        .await
        .map(|_| ())
}

pub async fn delete_verification(pool: &PgPool, identifier: &str) -> sqlx::Result<()> {
    sqlx::query(r#"DELETE FROM "verification" WHERE "identifier" = $1"#)
        .bind(identifier)
        .execute(pool)
        .await
        .map(|_| ())
}
