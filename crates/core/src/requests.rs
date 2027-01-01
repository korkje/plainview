//! Requests opened with `--wait` or `--detach`, and how they ended.

use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Saved,
    Unchanged,
    Cancelled,
    Pending,
}

impl Status {
    pub fn exit_code(self) -> u8 {
        match self {
            Status::Saved => 0,
            Status::Unchanged => 10,
            Status::Cancelled => 11,
            Status::Pending => 12,
        }
    }
}

/// The JSON that the CLI prints. It must never hold file contents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestResult {
    pub version: u32,
    pub id: String,
    pub status: Status,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changed: Option<Vec<String>>,
}

#[derive(Default)]
pub struct Requests {
    all: Mutex<HashMap<String, RequestResult>>,
    /// Those that ended, until someone hears about it.
    untold: Mutex<HashMap<String, Instant>>,
    finished: Condvar,
}

impl Requests {
    fn lock(&self) -> MutexGuard<'_, HashMap<String, RequestResult>> {
        self.all.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn create(&self) -> RequestResult {
        let mut all = self.lock();
        let id = loop {
            let id = format!("{:08x}", RandomState::new().hash_one(0) as u32);
            if !all.contains_key(&id) {
                break id;
            }
        };
        let result = RequestResult { version: 1, id: id.clone(), status: Status::Pending, changed: None };
        all.insert(id, result.clone());
        result
    }

    pub fn remove(&self, id: &str) {
        self.lock().remove(id);
    }

    pub fn get(&self, id: &str) -> Option<RequestResult> {
        let result = self.lock().get(id).cloned()?;
        Some(self.told(result))
    }

    fn untold(&self) -> MutexGuard<'_, HashMap<String, Instant>> {
        self.untold.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn told(&self, result: RequestResult) -> RequestResult {
        if result.status != Status::Pending {
            self.untold().remove(&result.id);
        }
        result
    }

    /// Call before the app ends. Gives commands a moment to hear how their requests
    /// ended, and longer if one that just ended has not been heard of: its command
    /// may only now be about to ask.
    pub fn farewell(&self) {
        const PATIENCE: Duration = Duration::from_secs(1);
        while self.untold().values().any(|ended| ended.elapsed() < PATIENCE) {
            std::thread::sleep(Duration::from_millis(10));
        }
        std::thread::sleep(Duration::from_millis(200));
    }

    /// Records how a request ended. Returns false if it had already ended.
    pub fn finish(&self, id: &str, status: Status, changed: Option<Vec<String>>) -> bool {
        let mut all = self.lock();
        let Some(request) = all.get_mut(id).filter(|r| r.status == Status::Pending) else {
            return false;
        };
        request.status = status;
        request.changed = changed;
        self.untold().insert(id.into(), Instant::now());
        self.finished.notify_all();
        true
    }

    /// Returns the result, which is still pending if `timeout` runs out.
    pub fn wait(&self, id: &str, timeout: Option<Duration>) -> Option<RequestResult> {
        let deadline = timeout.and_then(|t| Instant::now().checked_add(t));
        let mut all = self.lock();
        loop {
            let request = all.get(id)?;
            if request.status != Status::Pending {
                return Some(self.told(request.clone()));
            }
            all = match deadline.map(|d| d.saturating_duration_since(Instant::now())) {
                Some(Duration::ZERO) => return Some(request.clone()),
                Some(left) => self.finished.wait_timeout(all, left).unwrap_or_else(|e| e.into_inner()).0,
                None => self.finished.wait(all).unwrap_or_else(|e| e.into_inner()),
            };
        }
    }
}
