//! A small Chrome DevTools Protocol client: send a command, await its reply.

use anyhow::{anyhow, bail, Context, Result};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};
use tokio_tungstenite::tungstenite::Message;

type Pending = Arc<Mutex<Option<HashMap<u64, oneshot::Sender<Value>>>>>;

/// Sees every event and may answer with a command to send back.
pub type Handler = Box<dyn Fn(&str, &Value) -> Option<(&'static str, Value)> + Send>;

pub struct Cdp {
    outgoing: mpsc::UnboundedSender<Message>,
    /// `None` once the connection has closed.
    pending: Pending,
    next_id: Arc<AtomicU64>,
}

impl Cdp {
    pub async fn connect(url: &str, handler: Handler) -> Result<Self> {
        let (socket, _) = tokio_tungstenite::connect_async(url)
            .await
            .context("connecting to the browser")?;
        let (mut sink, mut stream) = socket.split();
        let (outgoing, mut queue) = mpsc::unbounded_channel::<Message>();
        let pending: Pending = Arc::new(Mutex::new(Some(HashMap::new())));
        let next_id = Arc::new(AtomicU64::new(1));

        tokio::spawn(async move {
            while let Some(message) = queue.recv().await {
                if sink.send(message).await.is_err() {
                    break;
                }
            }
        });

        let reader_pending = pending.clone();
        let reply = outgoing.clone();
        let reply_ids = next_id.clone();
        tokio::spawn(async move {
            while let Some(Ok(message)) = stream.next().await {
                let Message::Text(text) = message else { continue };
                let Ok(value) = serde_json::from_str::<Value>(text.as_str()) else {
                    continue;
                };
                if let Some(id) = value.get("id").and_then(Value::as_u64) {
                    let waiter = lock(&reader_pending).as_mut().and_then(|m| m.remove(&id));
                    if let Some(waiter) = waiter {
                        let _ = waiter.send(value);
                    }
                } else if let Some(event) = value.get("method").and_then(Value::as_str) {
                    if let Some((method, params)) = handler(event, value.get("params").unwrap_or(&Value::Null)) {
                        let id = reply_ids.fetch_add(1, Ordering::Relaxed);
                        let command = json!({ "id": id, "method": method, "params": params });
                        let _ = reply.send(Message::text(command.to_string()));
                    }
                }
            }
            // Dropping the waiters wakes everyone with an error.
            lock(&reader_pending).take();
        });

        Ok(Self {
            outgoing,
            pending,
            next_id,
        })
    }

    pub fn is_open(&self) -> bool {
        lock(&self.pending).is_some()
    }

    pub async fn call(&self, method: &str, params: Value) -> Result<Value> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        lock(&self.pending)
            .as_mut()
            .context("the browser was closed")?
            .insert(id, tx);
        let command = json!({ "id": id, "method": method, "params": params });
        self.outgoing
            .send(Message::text(command.to_string()))
            .map_err(|_| anyhow!("the browser was closed"))?;
        let reply = match tokio::time::timeout(Duration::from_secs(25), rx).await {
            Ok(reply) => reply.map_err(|_| anyhow!("the browser was closed"))?,
            Err(_) => {
                if let Some(map) = lock(&self.pending).as_mut() {
                    map.remove(&id);
                }
                bail!("the browser did not answer in time ({method})");
            }
        };
        if let Some(error) = reply.get("error") {
            bail!(
                "browser error in {method}: {}",
                error.get("message").and_then(Value::as_str).unwrap_or("unknown")
            );
        }
        Ok(reply.get("result").cloned().unwrap_or(Value::Null))
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
