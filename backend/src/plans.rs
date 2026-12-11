//! Short-lived storage for previews ("plans") that the user must confirm.
//!
//! Every destructive or modifying operation is two-step: a plan is computed
//! and shown, then executed by id. Plans expire after 30 minutes and can only
//! be executed once.

use std::any::Any;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const TTL: Duration = Duration::from_secs(30 * 60);

#[derive(Default)]
pub struct PlanStore {
    inner: Mutex<HashMap<String, (Instant, Box<dyn Any + Send + Sync>)>>,
}

impl PlanStore {
    pub fn put<T: Any + Send + Sync>(&self, value: T) -> String {
        let id = uuid::Uuid::new_v4().to_string();
        self.put_with_id(id.clone(), value);
        id
    }

    pub fn put_with_id<T: Any + Send + Sync>(&self, id: String, value: T) {
        let mut map = self.inner.lock().expect("plan store poisoned");
        map.retain(|_, (t, _)| t.elapsed() < TTL);
        map.insert(id, (Instant::now(), Box::new(value)));
    }

    /// Removes and returns the plan (single use).
    pub fn take<T: Any + Send + Sync>(&self, id: &str) -> Option<T> {
        let mut map = self.inner.lock().expect("plan store poisoned");
        let (created, boxed) = map.remove(id)?;
        if created.elapsed() >= TTL {
            return None;
        }
        match boxed.downcast::<T>() {
            Ok(v) => Some(*v),
            Err(other) => {
                map.insert(id.to_string(), (created, other));
                None
            }
        }
    }

    /// Returns a clone without consuming it.
    pub fn get<T: Any + Send + Sync + Clone>(&self, id: &str) -> Option<T> {
        let map = self.inner.lock().expect("plan store poisoned");
        let (created, boxed) = map.get(id)?;
        if created.elapsed() >= TTL {
            return None;
        }
        boxed.downcast_ref::<T>().cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plans_are_single_use_and_typed() {
        let store = PlanStore::default();
        let id = store.put(42u32);
        assert_eq!(store.get::<u32>(&id), Some(42));
        assert_eq!(store.take::<String>(&id), None, "wrong type does not consume");
        assert_eq!(store.take::<u32>(&id), Some(42));
        assert_eq!(store.take::<u32>(&id), None);
    }
}
