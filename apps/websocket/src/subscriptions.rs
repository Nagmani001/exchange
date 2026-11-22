use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;

#[derive(Debug)]
pub enum RedisCmd {
    Subscribe(String),
    Unsubscribe(String),
}

#[derive(Default)]
struct State {
    users: HashMap<String, mpsc::UnboundedSender<Message>>,
    subscriptions: HashMap<String, Vec<String>>,
    reverse: HashMap<String, Vec<String>>,
}

#[derive(Clone)]
pub struct Subscriptions {
    state: Arc<Mutex<State>>,
    redis: mpsc::UnboundedSender<RedisCmd>,
}

impl Subscriptions {
    pub fn new(redis: mpsc::UnboundedSender<RedisCmd>) -> Self {
        Self {
            state: Arc::default(),
            redis,
        }
    }

    pub fn add_user(&self, id: &str, tx: mpsc::UnboundedSender<Message>) {
        self.lock().users.insert(id.to_string(), tx);
    }

    pub fn subscribe(&self, user_id: &str, channel: &str) {
        let mut st = self.lock();
        let subs = st.subscriptions.entry(user_id.to_string()).or_default();
        if subs.iter().any(|s| s == channel) {
            return;
        }
        subs.push(channel.to_string());
        let users = st.reverse.entry(channel.to_string()).or_default();
        users.push(user_id.to_string());
        if users.len() == 1 {
            let _ = self.redis.send(RedisCmd::Subscribe(channel.to_string()));
        }
    }

    pub fn unsubscribe(&self, user_id: &str, channel: &str) {
        let mut st = self.lock();
        Self::unsubscribe_locked(&mut st, &self.redis, user_id, channel);
    }

    fn unsubscribe_locked(
        st: &mut State,
        redis: &mpsc::UnboundedSender<RedisCmd>,
        user_id: &str,
        channel: &str,
    ) {
        if let Some(subs) = st.subscriptions.get_mut(user_id) {
            subs.retain(|s| s != channel);
        }
        if let Some(users) = st.reverse.get_mut(channel) {
            users.retain(|u| u != user_id);
            if users.is_empty() {
                st.reverse.remove(channel);
                let _ = redis.send(RedisCmd::Unsubscribe(channel.to_string()));
            }
        }
    }

    pub fn user_left(&self, user_id: &str) {
        tracing::info!("user left {user_id}");
        let mut st = self.lock();
        st.users.remove(user_id);
        let channels = st.subscriptions.remove(user_id).unwrap_or_default();
        for channel in channels {
            Self::unsubscribe_locked(&mut st, &self.redis, user_id, &channel);
        }
    }

    pub fn dispatch(&self, channel: &str, payload: &str) {
        let st = self.lock();
        let Some(users) = st.reverse.get(channel) else {
            return;
        };
        for user in users {
            if let Some(tx) = st.users.get(user) {
                let _ = tx.send(Message::text(payload.to_string()));
            }
        }
    }

    pub fn active_channels(&self) -> HashSet<String> {
        self.lock().reverse.keys().cloned().collect()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().expect("subscription state poisoned")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redis_subscription_follows_first_and_last_subscriber() {
        let (rtx, mut rrx) = mpsc::unbounded_channel();
        let subs = Subscriptions::new(rtx);
        let (a, mut arx) = mpsc::unbounded_channel();
        let (b, mut brx) = mpsc::unbounded_channel();
        subs.add_user("a", a);
        subs.add_user("b", b);

        subs.subscribe("a", "depth@SOL_USDC");
        subs.subscribe("b", "depth@SOL_USDC");
        subs.subscribe("b", "depth@SOL_USDC");
        assert!(matches!(rrx.try_recv(), Ok(RedisCmd::Subscribe(c)) if c == "depth@SOL_USDC"));
        assert!(rrx.try_recv().is_err());

        subs.dispatch("depth@SOL_USDC", "{}");
        assert!(arx.try_recv().is_ok());
        assert!(brx.try_recv().is_ok());

        subs.unsubscribe("a", "depth@SOL_USDC");
        assert!(rrx.try_recv().is_err());
        subs.user_left("b");
        assert!(matches!(rrx.try_recv(), Ok(RedisCmd::Unsubscribe(_))));
        assert!(subs.active_channels().is_empty());
    }
}
