use redis::aio::ConnectionManager;
use redis::AsyncCommands;
use serde::Serialize;
use tokio::sync::mpsc;

enum Op {
    Push { queue: String, payload: String },
    Publish { channel: String, payload: String },
}

#[derive(Clone)]
pub struct Outbox {
    tx: mpsc::UnboundedSender<Op>,
}

impl Outbox {
    pub async fn connect(url: &str) -> crate::Result<Self> {
        let client = redis::Client::open(url)?;
        let conn = client.get_connection_manager().await?;
        let (tx, rx) = mpsc::unbounded_channel();
        tokio::spawn(run(conn, rx));
        Ok(Self { tx })
    }

    pub fn push<T: Serialize>(&self, queue: &str, value: &T) {
        match serde_json::to_string(value) {
            Ok(payload) => self.send(Op::Push {
                queue: queue.to_string(),
                payload,
            }),
            Err(e) => tracing::error!("outbox: failed to serialise message: {e}"),
        }
    }

    pub fn publish<T: Serialize>(&self, channel: &str, value: &T) {
        match serde_json::to_string(value) {
            Ok(payload) => self.send(Op::Publish {
                channel: channel.to_string(),
                payload,
            }),
            Err(e) => tracing::error!("outbox: failed to serialise message: {e}"),
        }
    }

    fn send(&self, op: Op) {
        if self.tx.send(op).is_err() {
            tracing::error!("outbox: writer task is gone, dropping message");
        }
    }
}

async fn run(mut conn: ConnectionManager, mut rx: mpsc::UnboundedReceiver<Op>) {
    while let Some(op) = rx.recv().await {
        let res: redis::RedisResult<i64> = match &op {
            Op::Push { queue, payload } => conn.lpush(queue, payload).await,
            Op::Publish { channel, payload } => conn.publish(channel, payload).await,
        };
        if let Err(e) = res {
            tracing::error!("outbox: redis write failed: {e}");
        }
    }
}
