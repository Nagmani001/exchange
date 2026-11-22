mod engine_client;
mod error;
mod outbox;

use redis::aio::{ConnectionManager, MultiplexedConnection};
use redis::AsyncCommands;
use serde::de::DeserializeOwned;
use serde::Serialize;

pub use engine_client::EngineClient;
pub use error::QueueError;
pub use outbox::Outbox;
pub use redis::aio::{PubSubSink, PubSubStream};
pub use redis::Msg;

pub type Result<T> = std::result::Result<T, QueueError>;

#[derive(Clone)]
pub struct RedisQueue {
    conn: ConnectionManager,
}

impl RedisQueue {
    pub async fn connect(url: &str) -> Result<Self> {
        let client = redis::Client::open(url)?;
        let conn = client.get_connection_manager().await?;
        Ok(Self { conn })
    }

    pub async fn push<T: Serialize>(&self, queue: &str, value: &T) -> Result<()> {
        self.push_raw(queue, &serde_json::to_string(value)?).await
    }

    pub async fn push_raw(&self, queue: &str, payload: &str) -> Result<()> {
        let mut conn = self.conn.clone();
        let _: i64 = conn.lpush(queue, payload).await?;
        Ok(())
    }

    pub async fn publish<T: Serialize>(&self, channel: &str, value: &T) -> Result<()> {
        self.publish_raw(channel, &serde_json::to_string(value)?).await
    }

    pub async fn publish_raw(&self, channel: &str, payload: &str) -> Result<()> {
        let mut conn = self.conn.clone();
        let _: i64 = conn.publish(channel, payload).await?;
        Ok(())
    }

    pub async fn ping(&self) -> Result<()> {
        let mut conn = self.conn.clone();
        let _: String = redis::cmd("PING").query_async(&mut conn).await?;
        Ok(())
    }
}

pub struct QueueConsumer {
    client: redis::Client,
    conn: MultiplexedConnection,
    queue: String,
}

impl QueueConsumer {
    pub async fn connect(url: &str, queue: &str) -> Result<Self> {
        let client = redis::Client::open(url)?;
        let conn = client.get_multiplexed_async_connection().await?;
        Ok(Self {
            client,
            conn,
            queue: queue.to_string(),
        })
    }

    pub async fn next_raw(&mut self, timeout_secs: f64) -> Result<Option<String>> {
        let res: redis::RedisResult<Option<(String, String)>> =
            self.conn.brpop(&self.queue, timeout_secs).await;
        match res {
            Ok(v) => Ok(v.map(|(_, payload)| payload)),
            Err(e) if e.is_io_error() || e.is_connection_dropped() => {
                tracing::warn!("redis consumer connection lost ({e}), reconnecting");
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                self.conn = self.client.get_multiplexed_async_connection().await?;
                Ok(None)
            }
            Err(e) => Err(e.into()),
        }
    }

    pub async fn next<T: DeserializeOwned>(&mut self, timeout_secs: f64) -> Result<Option<T>> {
        match self.next_raw(timeout_secs).await? {
            Some(raw) => Ok(Some(serde_json::from_str(&raw)?)),
            None => Ok(None),
        }
    }
}

pub async fn connect_pubsub(url: &str) -> Result<(PubSubSink, PubSubStream)> {
    let client = redis::Client::open(url)?;
    let pubsub = client.get_async_pubsub().await?;
    Ok(pubsub.split())
}
