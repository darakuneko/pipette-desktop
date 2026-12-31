// SPDX-License-Identifier: GPL-2.0-or-later
//! The request table between the socket and the user interface: each request
//! gets an id of its own (clients' ids may collide across connections), waits
//! in the pending table for the interface's answer, and ends with that
//! answer, a timeout, or the bridge stopping. Writes run one at a time so
//! approval dialogs never overlap; reads run side by side. A request enters
//! the table only while the hub is open, the interface ready and the request's
//! connection from the current opening (its generation), all checked under
//! the table's lock, so closing it (or the page reloading) ends every
//! request it will ever hand to the page, and a connection of an earlier
//! opening (authenticated with an older token) never gets a request in.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

use serde::Serialize;
use serde_json::Value;
use tokio::sync::oneshot;

use super::protocol::{
    BridgeError, ClientRequest, ErrorCode, Outcome, ToolKind, reply_line, token_matches, tool_kind,
};

/// A request handed to the user interface; serialized, the payload of the
/// Tauri app's `mcp:request` event.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Forwarded {
    pub id: u64,
    pub tool: String,
    pub args: Value,
    #[serde(skip)]
    pub kind: ToolKind,
}

type Forward = Box<dyn Fn(&Forwarded) + Send + Sync>;
type Cancel = Box<dyn Fn(u64) + Send + Sync>;

/// The requests waiting for their answer, and whether new ones may enter.
#[derive(Default)]
struct Pending {
    open: bool,
    /// Bumped by each [`Hub::open`]; a connection carries the one it was
    /// accepted under.
    generation: u64,
    waiting: HashMap<u64, oneshot::Sender<Outcome>>,
}

pub struct Hub {
    next_id: AtomicU64,
    pending: Mutex<Pending>,
    ready: AtomicBool,
    writes: tokio::sync::Mutex<()>,
    clients: AtomicUsize,
    forward: Forward,
    cancel: Cancel,
}

impl Hub {
    /// `forward` hands a request to the page; it runs under the pending
    /// table's lock, so it must not block (nor wait on the main thread, which
    /// takes this lock in `close` and `set_ready`) nor call back into the
    /// hub. The hub
    /// starts closed: every request is refused `Stopped` until [`open`](Self::open).
    #[cfg(test)]
    pub fn new(forward: impl Fn(&Forwarded) + Send + Sync + 'static) -> Self {
        Self::with_cancel(forward, |_| {})
    }

    /// As [`new`](Self::new), with `cancel` told the id of each forwarded
    /// request that ends without the page's answer (timed out, its client
    /// gone, the bridge stopped), so the page stops working on it. It runs
    /// outside the table's lock.
    pub fn with_cancel(
        forward: impl Fn(&Forwarded) + Send + Sync + 'static,
        cancel: impl Fn(u64) + Send + Sync + 'static,
    ) -> Self {
        Self {
            next_id: AtomicU64::new(1),
            pending: Mutex::new(Pending::default()),
            ready: AtomicBool::new(false),
            writes: tokio::sync::Mutex::new(()),
            clients: AtomicUsize::new(0),
            forward: Box::new(forward),
            cancel: Box::new(cancel),
        }
    }

    fn pending(&self) -> std::sync::MutexGuard<'_, Pending> {
        self.pending.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Lets requests in (the bridge was turned on) and returns the new
    /// generation: only connections serving it may send requests.
    pub fn open(&self) -> u64 {
        let mut pending = self.pending();
        pending.open = true;
        pending.generation += 1;
        pending.generation
    }

    /// Whether request `id` still waits for the page's answer.
    pub fn is_waiting(&self, id: u64) -> bool {
        self.pending().waiting.contains_key(&id)
    }

    /// Refuses new requests and ends the waiting ones `Stopped` (the bridge
    /// was turned off).
    pub fn close(&self, message: &str) {
        let ended: Vec<u64> = {
            let mut pending = self.pending();
            pending.open = false;
            pending
                .waiting
                .drain()
                .map(|(id, sender)| {
                    let _ = sender.send(Err(BridgeError::new(ErrorCode::Stopped, message)));
                    id
                })
                .collect()
        };
        for id in ended {
            (self.cancel)(id);
        }
    }

    /// The page subscribed to the requests (true), or its page is loading
    /// again (false: the requests it had will never be answered, so they
    /// end now).
    pub fn set_ready(&self, ready: bool) {
        self.ready.store(ready, Ordering::SeqCst);
        if !ready {
            self.fail_all(ErrorCode::NotReady, "the page was reloaded");
        }
    }

    pub fn is_ready(&self) -> bool {
        self.ready.load(Ordering::SeqCst)
    }

    /// Ends every waiting request with `code`.
    fn fail_all(&self, code: ErrorCode, message: &str) {
        for (_, sender) in self.pending().waiting.drain() {
            let _ = sender.send(Err(BridgeError::new(code, message)));
        }
    }

    /// The page's answer to request `id`. False when no request waits for
    /// it (it timed out, or the id is unknown).
    pub fn respond(&self, id: u64, outcome: Outcome) -> bool {
        match self.pending().waiting.remove(&id) {
            Some(sender) => sender.send(outcome).is_ok(),
            None => false,
        }
    }

    pub fn clients(&self) -> usize {
        self.clients.load(Ordering::SeqCst)
    }

    /// Counts a connection until the returned guard drops.
    pub fn connect(&self) -> ClientGuard<'_> {
        self.clients.fetch_add(1, Ordering::SeqCst);
        ClientGuard(self)
    }

    /// Answers one line from a client of the opening `generation` with the
    /// line to send back.
    pub async fn handle_line(&self, line: &str, token: &str, generation: u64) -> String {
        let request: ClientRequest = match serde_json::from_str(line) {
            Ok(request) => request,
            Err(err) => {
                return reply_line(
                    &Value::Null,
                    &Err(BridgeError::new(ErrorCode::BadRequest, err.to_string())),
                );
            }
        };
        let outcome = self.handle(&request, token, generation).await;
        reply_line(&request.id, &outcome)
    }

    async fn handle(&self, request: &ClientRequest, token: &str, generation: u64) -> Outcome {
        if !token_matches(&request.token, token) {
            return Err(BridgeError::new(ErrorCode::Unauthorized, "the token does not match"));
        }
        let Some(kind) = tool_kind(&request.tool) else {
            return Err(BridgeError::new(ErrorCode::UnknownTool, format!("unknown tool {}", request.tool)));
        };
        if !self.is_ready() {
            return Err(not_ready());
        }
        // A write waits for the one before it (bounded by that one's own
        // timeout); its own time starts once it holds the lock.
        let _write = if kind.is_serialized() { Some(self.writes.lock().await) } else { None };
        match tokio::time::timeout(kind.timeout(), self.call(&request.tool, &request.args, kind, generation))
            .await
        {
            Ok(outcome) => outcome,
            Err(_) => Err(BridgeError::new(ErrorCode::Timeout, "Pipette did not answer in time")),
        }
    }

    /// Hands the request to the page and waits for its answer, unless the
    /// hub is closed, reopened since the connection was accepted, or the page
    /// not ready (checked under the table's lock,
    /// which `close` and `set_ready(false)` drain under). Dropped (on a
    /// timeout), it takes its entry out of the pending table.
    async fn call(&self, tool: &str, args: &Value, kind: ToolKind, generation: u64) -> Outcome {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let (sender, receiver) = oneshot::channel();
        {
            let mut pending = self.pending();
            if !pending.open || pending.generation != generation {
                return Err(BridgeError::new(ErrorCode::Stopped, "MCP integration is turned off"));
            }
            if !self.is_ready() {
                return Err(not_ready());
            }
            pending.waiting.insert(id, sender);
            // Under the lock, so a request `close` ended is never handed on.
            (self.forward)(&Forwarded { id, tool: tool.to_owned(), args: args.clone(), kind });
        }
        let _entry = PendingEntry { hub: self, id };
        receiver
            .await
            .unwrap_or_else(|_| Err(BridgeError::new(ErrorCode::Stopped, "the request was dropped")))
    }

    #[cfg(test)]
    pub fn pending_count(&self) -> usize {
        self.pending().waiting.len()
    }
}

fn not_ready() -> BridgeError {
    BridgeError::new(ErrorCode::NotReady, "Pipette's window is not ready yet")
}

/// Removes a request's entry when its wait ends, however it ends.
struct PendingEntry<'a> {
    hub: &'a Hub,
    id: u64,
}

impl Drop for PendingEntry<'_> {
    fn drop(&mut self) {
        let unanswered = self.hub.pending().waiting.remove(&self.id).is_some();
        if unanswered {
            (self.hub.cancel)(self.id);
        }
    }
}

pub struct ClientGuard<'a>(&'a Hub);

impl Drop for ClientGuard<'_> {
    fn drop(&mut self) {
        self.0.clients.fetch_sub(1, Ordering::SeqCst);
    }
}
