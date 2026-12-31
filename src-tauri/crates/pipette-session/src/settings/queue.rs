// SPDX-License-Identifier: GPL-2.0-or-later
//! One queue per keyboard uid for everything that writes its files: settings
//! patches and snapshot writes share it, so they run one at a time and in the
//! order they were submitted (`src/tauri-shim/key-queue.ts`).

use std::collections::{HashMap, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;

use crate::ticket::{Ticket, ticket};

type Job = Box<dyn FnOnce() + Send>;

#[derive(Default)]
struct Inner {
    /// A key is present while a thread is running its jobs.
    queues: Mutex<HashMap<String, VecDeque<Job>>>,
    idle: Condvar,
}

impl Inner {
    fn lock(&self) -> MutexGuard<'_, HashMap<String, VecDeque<Job>>> {
        self.queues.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn drain(&self, key: &str) {
        loop {
            let job = {
                let mut queues = self.lock();
                let Some(queue) = queues.get_mut(key) else { return };
                let Some(job) = queue.pop_front() else {
                    queues.remove(key);
                    self.idle.notify_all();
                    return;
                };
                job
            };
            // A job that panics drops its reply, which tells the caller; the
            // jobs behind it still run.
            if catch_unwind(AssertUnwindSafe(job)).is_err() {
                log::error!("A queued write of {key} panicked");
            }
        }
    }
}

/// Cheap to clone; the clones share the queues. A job must not wait for
/// another job of its own key.
#[derive(Clone, Default)]
pub struct KeyQueue(Arc<Inner>);

impl KeyQueue {
    /// Puts `task` behind every task submitted under `key` before, without
    /// waiting.
    pub fn submit<T: Send + 'static>(
        &self,
        key: &str,
        task: impl FnOnce() -> T + Send + 'static,
    ) -> Ticket<T> {
        let (reply, result) = ticket();
        let job: Job = Box::new(move || reply.send(task()));
        let mut queues = self.0.lock();
        if let Some(queue) = queues.get_mut(key) {
            queue.push_back(job);
            return result;
        }
        queues.insert(key.to_owned(), VecDeque::from([job]));
        drop(queues);

        let (inner, owned) = (Arc::clone(&self.0), key.to_owned());
        let spawned = thread::Builder::new().name("key-queue".into()).spawn(move || inner.drain(&owned));
        if let Err(err) = spawned {
            log::error!("Failed to start a key queue thread: {err}");
            self.0.drain(key);
        }
        result
    }

    /// Blocks until nothing is queued or running.
    pub fn wait_idle(&self) {
        let mut queues = self.0.lock();
        while !queues.is_empty() {
            queues = self.0.idle.wait(queues).unwrap_or_else(PoisonError::into_inner);
        }
    }
}
