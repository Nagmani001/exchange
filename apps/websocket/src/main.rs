mod subscriptions;

use std::time::Duration;

use anyhow::Context;
use common::ws_messages::{IncomingMessage, SUBSCRIBE, UNSUBSCRIBE};
use futures_util::{SinkExt, StreamExt};
use queue::{PubSubSink, PubSubStream};
use subscriptions::{RedisCmd, Subscriptions};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    common::env::bootstrap();
    let redis_url = common::env::require("REDIS_URL");
    let port: u16 = common::env::var_or("WS_PORT", "3002")
        .parse()
        .context("WS_PORT must be a number")?;

    let (sink, stream) = queue::connect_pubsub(&redis_url)
        .await
        .context("connecting to redis")?;
    let (redis_tx, redis_rx) = mpsc::unbounded_channel();
    let subs = Subscriptions::new(redis_tx);
    tokio::spawn(redis_task(redis_url, sink, stream, redis_rx, subs.clone()));

    let listener = TcpListener::bind(("0.0.0.0", port)).await?;
    tracing::info!("websocket server listening on port {port}");

    loop {
        tokio::select! {
            accepted = listener.accept() => match accepted {
                Ok((stream, _)) => { tokio::spawn(handle_connection(stream, subs.clone())); }
                Err(e) => tracing::warn!("accept failed: {e}"),
            },
            _ = tokio::signal::ctrl_c() => {
                tracing::info!("shutting down");
                return Ok(());
            }
        }
    }
}

async fn handle_connection(stream: TcpStream, subs: Subscriptions) {
    let ws = match tokio_tungstenite::accept_async(stream).await {
        Ok(ws) => ws,
        Err(e) => {
            tracing::debug!("websocket handshake failed: {e}");
            return;
        }
    };
    let id = uuid::Uuid::new_v4().to_string();
    let (mut write, mut read) = ws.split();
    let (tx, mut rx) = mpsc::unbounded_channel::<Message>();
    subs.add_user(&id, tx);

    let writer = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            if write.send(msg).await.is_err() {
                break;
            }
        }
    });

    while let Some(frame) = read.next().await {
        let text = match frame {
            Ok(Message::Text(t)) => t.to_string(),
            Ok(Message::Binary(b)) => String::from_utf8_lossy(&b).into_owned(),
            Ok(Message::Close(_)) | Err(_) => break,
            Ok(_) => continue,
        };
        let Ok(msg) = serde_json::from_str::<IncomingMessage>(&text) else {
            tracing::debug!("ignoring malformed message from {id}");
            continue;
        };
        if msg.method == SUBSCRIBE {
            for channel in &msg.params {
                subs.subscribe(&id, channel);
            }
        } else if msg.method == UNSUBSCRIBE {
            for channel in &msg.params {
                subs.unsubscribe(&id, channel);
            }
        }
    }

    subs.user_left(&id);
    writer.abort();
}

async fn redis_task(
    url: String,
    mut sink: PubSubSink,
    mut stream: PubSubStream,
    mut cmds: mpsc::UnboundedReceiver<RedisCmd>,
    subs: Subscriptions,
) {
    loop {
        tokio::select! {
            cmd = cmds.recv() => {
                let Some(cmd) = cmd else { return };
                let res = match &cmd {
                    RedisCmd::Subscribe(c) => sink.subscribe(c).await,
                    RedisCmd::Unsubscribe(c) => sink.unsubscribe(c).await,
                };
                if let Err(e) = res {
                    tracing::warn!("redis {cmd:?} failed: {e}");
                }
            }
            msg = stream.next() => match msg {
                Some(msg) => {
                    let channel = msg.get_channel_name().to_string();
                    match msg.get_payload::<String>() {
                        Ok(payload) => subs.dispatch(&channel, &payload),
                        Err(e) => tracing::warn!("non-text payload on {channel}: {e}"),
                    }
                }
                None => {
                    tracing::warn!("redis pub/sub connection lost, reconnecting");
                    (sink, stream) = reconnect(&url, &subs).await;
                }
            }
        }
    }
}

async fn reconnect(url: &str, subs: &Subscriptions) -> (PubSubSink, PubSubStream) {
    loop {
        tokio::time::sleep(Duration::from_secs(1)).await;
        let Ok((mut sink, stream)) = queue::connect_pubsub(url).await else {
            continue;
        };
        let mut ok = true;
        for channel in subs.active_channels() {
            if sink.subscribe(&channel).await.is_err() {
                ok = false;
                break;
            }
        }
        if ok {
            tracing::info!("redis pub/sub restored");
            return (sink, stream);
        }
    }
}
