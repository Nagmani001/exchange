#[derive(Debug, thiserror::Error)]
pub enum QueueError {
    #[error("redis error: {0}")]
    Redis(#[from] redis::RedisError),
    #[error("invalid json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("timed out waiting for the engine")]
    Timeout,
    #[error("engine response channel closed")]
    Closed,
}
