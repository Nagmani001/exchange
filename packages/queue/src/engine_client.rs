use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::consts::ENGINE_QUEUE;
use common::engine_messages::{EngineRequest, MessageFromEngine, MessageToEngine};
use futures_util::StreamExt;
use tokio::sync::oneshot;

use crate::{QueueError, RedisQueue, Result};

type Pending = Arc<Mutex<HashMap<String, oneshot::Sender<String>>>>;

#[derive(Clone)]
pub struct EngineClient {
    queue: RedisQueue,
    pending: Pending,
    prefix: String,
    timeout: Duration,
}

impl EngineClient {
    pub async fn connect(url: &str, timeout: Duration) -> Result<Self> {
        let prefix = format!("api:{}:", uuid::Uuid::new_v4());
        let queue = RedisQueue::connect(url).await?;
        let pending: Pending = Arc::default();

        let client = redis::Client::open(url)?;
        let mut pubsub = client.get_async_pubsub().await?;
        pubsub.psubscribe(format!("{prefix}*")).await?;
        tokio::spawn(listen(client, pubsub, prefix.clone(), pending.clone()));

        Ok(Self {
            queue,
            pending,
            prefix,
            timeout,
        })
    }

    pub async fn send_and_await(&self, message: MessageToEngine) -> Result<MessageFromEngine> {
        let client_id = format!("{}{}", self.prefix, uuid::Uuid::new_v4());
        let (tx, rx) = oneshot::channel();
        self.pending
            .lock()
            .expect("pending map poisoned")
            .insert(client_id.clone(), tx);

        let request = EngineRequest {
            client_id: client_id.clone(),
            message,
        };
        if let Err(e) = self.queue.push(ENGINE_QUEUE, &request).await {
            self.forget(&client_id);
            return Err(e);
        }

        let raw = match tokio::time::timeout(self.timeout, rx).await {
            Ok(Ok(raw)) => raw,
            Ok(Err(_)) => {
                self.forget(&client_id);
                return Err(QueueError::Closed);
            }
            Err(_) => {
                self.forget(&client_id);
                return Err(QueueError::Timeout);
            }
        };
        Ok(serde_json::from_str(&raw)?)
    }

    pub fn queue(&self) -> &RedisQueue {
        &self.queue
    }

    fn forget(&self, client_id: &str) {
        self.pending
            .lock()
            .expect("pending map poisoned")
            .remove(client_id);
    }
}

async fn listen(client: redis::Client, pubsub: redis::aio::PubSub, prefix: String, pending: Pending) {
    let mut stream = pubsub.into_on_message();
    loop {
        while let Some(msg) = stream.next().await {
            let channel = msg.get_channel_name().to_string();
            let payload: String = match msg.get_payload() {
                Ok(p) => p,
                Err(e) => {
                    tracing::warn!("engine reply on {channel} is not a string: {e}");
                    continue;
                }
            };
            let waiter = pending.lock().expect("pending map poisoned").remove(&channel);
            if let Some(tx) = waiter {
                let _ = tx.send(payload);
            }
        }

        tracing::warn!("engine reply subscription lost, reconnecting");
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            match client.get_async_pubsub().await {
                Ok(mut ps) => match ps.psubscribe(format!("{prefix}*")).await {
                    Ok(()) => {
                        stream = ps.into_on_message();
                        tracing::info!("engine reply subscription restored");
                        break;
                    }
                    Err(e) => tracing::warn!("psubscribe failed: {e}"),
                },
                Err(e) => tracing::warn!("redis reconnect failed: {e}"),
            }
        }
    }
}
