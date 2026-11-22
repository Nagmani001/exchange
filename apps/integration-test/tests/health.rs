use serde_json::{json, Value};

fn backend_url() -> String {
    common::env::load_env();
    std::env::var("BACKEND_URL").unwrap_or_else(|_| "http://localhost:3001".into())
}

async fn get(path: &str) -> (u16, Value) {
    let res = reqwest::get(format!("{}{path}", backend_url()))
        .await
        .expect("backend reachable");
    let status = res.status().as_u16();
    (status, res.json().await.expect("json body"))
}

#[tokio::test]
async fn health_endpoint_returns_healthy() {
    let (status, body) = get("/health").await;
    assert_eq!(status, 200);
    assert_eq!(body, json!({ "message": "healthy" }));
}

#[tokio::test]
async fn error_endpoint_returns_400() {
    let (status, body) = get("/error").await;
    assert_eq!(status, 400);
    assert_eq!(body, json!({ "message": "error" }));
}

#[tokio::test]
async fn session_is_null_without_cookie() {
    let (status, body) = get("/api/auth/get-session").await;
    assert_eq!(status, 200);
    assert_eq!(body, Value::Null);
}

#[tokio::test]
async fn balances_require_auth() {
    let (status, body) = get("/api/v1/balances").await;
    assert_eq!(status, 403);
    assert_eq!(body, json!({ "message": "unauthrized" }));
}

#[tokio::test]
async fn klines_validate_input() {
    let (status, body) = get("/api/v1/klines").await;
    assert_eq!(status, 400);
    assert_eq!(body["message"], "symbol is required");

    let (status, body) = get("/api/v1/klines?symbol=SOL_USDC&interval=7m").await;
    assert_eq!(status, 400);
    assert_eq!(body["message"], "invalid interval");
}
