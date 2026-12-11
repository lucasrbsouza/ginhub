//! In-process event bus feeding the SSE stream (`/api/events`).

use serde::Serialize;
use serde_json::Value;
use tokio::sync::broadcast;

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HubEvent {
    /// A notification was created or re-occurred.
    Notification { notification: Value, new: bool },
    /// Read/archive state changed; clients should refresh counters.
    NotificationsChanged,
    /// Progress of an operation (install, update, remove, toggle, rollback).
    Operation { operation: Value },
    /// A batch finished.
    BatchFinished { batch_id: String, summary: Value },
    /// The inventory changed after a scan.
    InventoryChanged { summary: Value },
    /// Tool versions or update information changed.
    ToolsChanged,
    /// A background job started or finished.
    Job { job_id: String, status: String },
}

#[derive(Clone)]
pub struct EventBus {
    tx: broadcast::Sender<HubEvent>,
}

impl Default for EventBus {
    fn default() -> Self {
        let (tx, _) = broadcast::channel(512);
        EventBus { tx }
    }
}

impl EventBus {
    pub fn publish(&self, event: HubEvent) {
        // No subscribers is fine: the frontend may be closed.
        let _ = self.tx.send(event);
    }

    pub fn subscribe(&self) -> broadcast::Receiver<HubEvent> {
        self.tx.subscribe()
    }

    pub fn subscriber_count(&self) -> usize {
        self.tx.receiver_count()
    }
}
