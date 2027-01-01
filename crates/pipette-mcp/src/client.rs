// SPDX-License-Identifier: GPL-2.0-or-later
//! The connection to the app's MCP bridge. It is opened at the first call
//! and again after it ends (the app quit, or its integration was turned
//! off), each time with the token read anew. Calls share the connection
//! and are matched to their replies by id, so a write waiting for the
//! user's approval does not hold up a read.

use std::collections::HashMap;
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use pipette_mcp_wire::{
    BridgeError, ClientCancel, ClientRequest, ErrorCode, Outcome, Reply, ToolKind, token_path,
};
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::{mpsc, oneshot};

/// What a call reports when it cannot reach the bridge.
pub const NOT_RUNNING: &str = "Pipette is not running, or its MCP integration is off. \
Start Pipette and turn on the MCP integration in Settings → Tools, then try again.";

/// How much longer than the bridge's own timeout a call waits for its
/// reply, so the bridge's answer (which says why) comes first.
const REPLY_GRACE: Duration = Duration::from_secs(5);

/// The lines a connection may hold unsent, as many as the bridge lets one
/// connection have waiting (MAX_QUEUED of the bridge,
/// pipette-services' src/mcp/server.rs).
const MAX_QUEUED_LINES: usize = 64;

type Pending = Arc<Mutex<HashMap<u64, oneshot::Sender<Outcome>>>>;

trait Stream: AsyncRead + AsyncWrite + Send + 'static {}
impl<S: AsyncRead + AsyncWrite + Send + 'static> Stream for S {}

struct Connection {
    token: String,
    /// Complete lines for the writer task, so a dropped call never leaves
    /// half a line on the stream, and a cancel follows its request.
    lines: mpsc::Sender<String>,
    /// Stops the writer task when the connection ends, so no queued line
    /// reaches the bridge after its caller was told it failed; the task then
    /// shuts the stream down, which the bridge sees as a hang-up.
    stop: Arc<tokio::sync::Notify>,
    /// Only watched (tests check it ends on close); stopping goes through
    /// `stop` so the task can shut the stream down first.
    #[cfg_attr(not(test), allow(dead_code))]
    writer_task: tokio::task::AbortHandle,
    /// Aborted on close, so the read half drops too: a named pipe has no
    /// write-side shutdown, and the bridge sees the hang-up only once both
    /// halves are gone.
    reader_task: Mutex<Option<tokio::task::AbortHandle>>,
    pending: Pending,
    open: Arc<AtomicBool>,
}

impl Connection {
    /// A connection writing to `writer` through a task of its own. A write
    /// that fails marks it closed and ends the calls still waiting.
    fn new<W: AsyncWrite + Send + Unpin + 'static>(
        token: String,
        mut writer: W,
        pending: Pending,
        open: Arc<AtomicBool>,
    ) -> Self {
        let (lines, mut queued) = mpsc::channel::<String>(MAX_QUEUED_LINES);
        let (task_pending, task_open) = (Arc::clone(&pending), Arc::clone(&open));
        let stop = Arc::new(tokio::sync::Notify::new());
        let task_stop = Arc::clone(&stop);
        let writer_task = tokio::spawn(async move {
            loop {
                let line = tokio::select! {
                    biased;
                    () = task_stop.notified() => break,
                    line = queued.recv() => match line {
                        Some(line) => line,
                        None => break,
                    },
                };
                let written = tokio::select! {
                    biased;
                    () = task_stop.notified() => break,
                    written = writer.write_all(line.as_bytes()) => written,
                };
                if written.is_err() {
                    task_open.store(false, Ordering::SeqCst);
                    lock(&task_pending).clear();
                    return;
                }
            }
            let _ = writer.shutdown().await;
        })
        .abort_handle();
        Self { token, lines, stop, writer_task, reader_task: Mutex::new(None), pending, open }
    }

    /// Hands the replies read from `read` to their calls, on a task of its
    /// own that [`close`](Self::close) aborts.
    fn read_replies_from<R: AsyncRead + Send + Unpin + 'static>(self: &Arc<Self>, read: R) {
        let reader = tokio::spawn(read_replies(read, Arc::clone(self))).abort_handle();
        *lock(&self.reader_task) = Some(reader);
    }

    /// Queues `line` and its newline.
    fn send(&self, mut line: String) -> Result<(), CallError> {
        line.push('\n');
        match self.lines.try_send(line) {
            Ok(()) => Ok(()),
            Err(mpsc::error::TrySendError::Full(_)) => Err(CallError::Bridge(BridgeError::new(
                ErrorCode::BadRequest,
                "too many requests are waiting to be sent to Pipette",
            ))),
            Err(mpsc::error::TrySendError::Closed(_)) => Err(CallError::NotRunning),
        }
    }

    /// Ends the connection: no queued line is written after this.
    fn close(&self) {
        self.open.store(false, Ordering::SeqCst);
        // A stored permit, so the task stops even if it is not waiting yet.
        self.stop.notify_one();
        if let Some(reader) = lock(&self.reader_task).take() {
            reader.abort();
        }
        lock(&self.pending).clear();
    }

    /// Waits for the reply to `id`. The reader clears the pending calls after
    /// it marks the connection closed, so a call registered after that
    /// clearing sees the mark here and ends now instead of at its timeout.
    fn register(&self, id: u64) -> Result<oneshot::Receiver<Outcome>, CallError> {
        let (send, receive) = oneshot::channel();
        lock(&self.pending).insert(id, send);
        if !self.open.load(Ordering::SeqCst) {
            lock(&self.pending).remove(&id);
            return Err(CallError::NotRunning);
        }
        Ok(receive)
    }
}

pub struct BridgeClient {
    user_data: PathBuf,
    connection: tokio::sync::Mutex<Option<Arc<Connection>>>,
    next_id: AtomicU64,
}

/// Why a call failed: the bridge could not be reached, or it answered with
/// an error.
#[derive(Debug, PartialEq)]
pub enum CallError {
    NotRunning,
    Bridge(BridgeError),
}

impl CallError {
    /// The text the MCP client shows.
    pub fn message(&self) -> String {
        match self {
            Self::NotRunning => NOT_RUNNING.to_owned(),
            Self::Bridge(error) if error.code == ErrorCode::Unauthorized => format!(
                "{} Turn the MCP integration off and on in Pipette's Settings → Tools.",
                error.message
            ),
            Self::Bridge(error) => error.message.clone(),
        }
    }
}

impl BridgeClient {
    pub fn new(user_data: PathBuf) -> Self {
        Self { user_data, connection: tokio::sync::Mutex::new(None), next_id: AtomicU64::new(1) }
    }

    /// Sends `tool` with `args` and waits for the bridge's answer. Dropped
    /// before the answer (the MCP client cancelled the call), it tells the
    /// bridge to cancel the request.
    pub async fn call(&self, tool: &str, kind: ToolKind, args: Value) -> Result<Value, CallError> {
        let connection = self.connection().await.map_err(|_| CallError::NotRunning)?;
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        call_on(&connection, id, tool, kind, args).await
    }

    /// The open connection, or a new one.
    async fn connection(&self) -> io::Result<Arc<Connection>> {
        let mut slot = self.connection.lock().await;
        if let Some(connection) = slot.as_ref().filter(|c| c.open.load(Ordering::SeqCst)) {
            return Ok(Arc::clone(connection));
        }
        let token = std::fs::read_to_string(token_path(&self.user_data))?.trim().to_owned();
        let stream: Box<dyn Stream + Unpin> = open(&self.user_data).await?;
        let (read, writer) = tokio::io::split(stream);
        let pending: Pending = Arc::default();
        let open = Arc::new(AtomicBool::new(true));
        let connection = Arc::new(Connection::new(token, writer, pending, open));
        connection.read_replies_from(read);
        *slot = Some(Arc::clone(&connection));
        Ok(connection)
    }
}

/// Sends request `id` on `connection` and waits for its reply.
async fn call_on(
    connection: &Arc<Connection>,
    id: u64,
    tool: &str,
    kind: ToolKind,
    args: Value,
) -> Result<Value, CallError> {
    let receive = connection.register(id)?;
    let _unanswered = CancelOnDrop { connection: Arc::clone(connection), id };
    let request =
        ClientRequest { id: Value::from(id), token: connection.token.clone(), tool: tool.to_owned(), args };
    let line = match serde_json::to_string(&request) {
        Ok(line) => line,
        Err(err) => {
            // Taken out first, so no cancel is sent for a request never sent.
            lock(&connection.pending).remove(&id);
            return Err(bridge_error(err.to_string()));
        }
    };
    if let Err(error) = connection.send(line) {
        lock(&connection.pending).remove(&id);
        return Err(error);
    }
    match tokio::time::timeout(kind.timeout() + REPLY_GRACE, receive).await {
        Ok(Ok(outcome)) => outcome.map_err(CallError::Bridge),
        // The connection ended before the reply.
        Ok(Err(_)) => Err(CallError::NotRunning),
        Err(_) => {
            lock(&connection.pending).remove(&id);
            Err(CallError::Bridge(BridgeError::new(ErrorCode::Timeout, "Pipette did not answer in time.")))
        }
    }
}

/// Sends a cancel line for `id` when dropped while its call still waits
/// (its entry still pending). Every way a call ends on its own takes the
/// entry out first, so only an abandoned call sends one.
struct CancelOnDrop {
    connection: Arc<Connection>,
    id: u64,
}

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        if lock(&self.connection.pending).remove(&self.id).is_none() {
            return;
        }
        let cancel = ClientCancel { cancel: Value::from(self.id), token: self.connection.token.clone() };
        // Best effort: a connection that is gone has ended the request already.
        if let Ok(line) = serde_json::to_string(&cancel) {
            // A cancel that cannot be queued ends the connection instead:
            // the bridge cancels every request of a client that hangs up.
            if self.connection.send(line).is_err() {
                self.connection.close();
            }
        }
    }
}

/// Hands each reply to its call until the connection ends, then ends the
/// calls still waiting.
async fn read_replies<R: AsyncRead + Unpin>(read: R, connection: Arc<Connection>) {
    let mut lines = BufReader::new(read).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        let Ok(reply) = serde_json::from_str::<Reply>(&line) else { continue };
        let Some(id) = reply.id.as_u64() else { continue };
        if let Some(waiting) = lock(&connection.pending).remove(&id) {
            let _ = waiting.send(reply.into_outcome());
        }
    }
    // Dropping the senders ends their calls as not running.
    connection.close();
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn bridge_error(message: String) -> CallError {
    CallError::Bridge(BridgeError::new(ErrorCode::BadRequest, message))
}

#[cfg(unix)]
async fn open(user_data: &std::path::Path) -> io::Result<Box<dyn Stream + Unpin>> {
    let stream = tokio::net::UnixStream::connect(pipette_mcp_wire::socket_path(user_data)).await?;
    Ok(Box::new(stream))
}

/// Opens the pipe, waiting a little while every instance is busy.
#[cfg(windows)]
async fn open(user_data: &std::path::Path) -> io::Result<Box<dyn Stream + Unpin>> {
    use tokio::net::windows::named_pipe::ClientOptions;
    /// ERROR_PIPE_BUSY.
    const PIPE_BUSY: i32 = 231;
    let name = pipette_mcp_wire::pipe_name(user_data);
    let mut tries = 0;
    loop {
        match ClientOptions::new().open(&name) {
            Ok(client) => return Ok(Box::new(client)),
            Err(err) if err.raw_os_error() == Some(PIPE_BUSY) && tries < 20 => {
                tries += 1;
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            Err(err) => return Err(err),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn connection(open: bool) -> Connection {
        let (stream, _other) = tokio::io::duplex(64);
        Connection::new(String::new(), stream, Pending::default(), Arc::new(AtomicBool::new(open)))
    }

    #[tokio::test]
    async fn a_dropped_call_sends_a_cancel_line_and_an_answered_one_does_not() {
        let (stream, other) = tokio::io::duplex(4096);
        let connection = Arc::new(Connection::new(
            "t".to_owned(),
            stream,
            Pending::default(),
            Arc::new(AtomicBool::new(true)),
        ));
        let _answered = connection.register(1).unwrap();
        lock(&connection.pending).remove(&1);
        drop(CancelOnDrop { connection: Arc::clone(&connection), id: 1 });
        let _waiting = connection.register(2).unwrap();
        drop(CancelOnDrop { connection: Arc::clone(&connection), id: 2 });
        assert!(lock(&connection.pending).is_empty());
        let mut lines = BufReader::new(other).lines();
        let line = tokio::time::timeout(Duration::from_secs(5), lines.next_line()).await.unwrap().unwrap();
        assert_eq!(line.as_deref(), Some(r#"{"cancel":2,"token":"t"}"#));
    }

    #[tokio::test]
    async fn a_call_dropped_while_its_line_is_blocked_still_sends_whole_lines() {
        // A buffer far smaller than the request, so its write waits for the reader.
        let (stream, other) = tokio::io::duplex(8);
        let connection = Arc::new(Connection::new(
            "t".to_owned(),
            stream,
            Pending::default(),
            Arc::new(AtomicBool::new(true)),
        ));
        let args = serde_json::json!({ "text": "x".repeat(1000) });
        let call = call_on(&connection, 5, "ping", ToolKind::Read, args);
        assert!(tokio::time::timeout(Duration::from_millis(50), call).await.is_err());
        let mut lines = BufReader::new(other).lines();
        let request: Value = serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
        assert_eq!(request["id"], 5);
        assert_eq!(request["tool"], "ping");
        assert_eq!(lines.next_line().await.unwrap().as_deref(), Some(r#"{"cancel":5,"token":"t"}"#));
    }

    #[tokio::test]
    async fn a_closed_connection_writes_none_of_its_queued_lines() {
        let (stream, mut other) = tokio::io::duplex(8);
        let connection = Arc::new(Connection::new(
            "t".to_owned(),
            stream,
            Pending::default(),
            Arc::new(AtomicBool::new(true)),
        ));
        connection.send("x".repeat(100)).unwrap();
        connection.send("queued".to_owned()).unwrap();
        tokio::task::yield_now().await;
        connection.close();
        tokio::task::yield_now().await;
        let mut written = Vec::new();
        use tokio::io::AsyncReadExt;
        let _ = tokio::time::timeout(Duration::from_millis(100), other.read_to_end(&mut written)).await;
        assert!(written.len() <= 8, "wrote {} bytes after closing", written.len());
    }

    #[tokio::test]
    async fn a_full_queue_fails_the_call_at_once() {
        let (stream, _other) = tokio::io::duplex(8);
        let connection = Arc::new(Connection::new(
            "t".to_owned(),
            stream,
            Pending::default(),
            Arc::new(AtomicBool::new(true)),
        ));
        // The writer holds one line blocked on the full stream; the queue fills behind it.
        let mut sent = 0;
        while connection.send("x".repeat(100)).is_ok() {
            sent += 1;
            tokio::task::yield_now().await;
            assert!(sent <= MAX_QUEUED_LINES + 1);
        }
        let outcome = call_on(&connection, 1, "ping", ToolKind::Read, Value::Null).await;
        assert!(matches!(outcome, Err(CallError::Bridge(ref e)) if e.code == ErrorCode::BadRequest));
        assert!(!lock(&connection.pending).contains_key(&1));
    }

    #[tokio::test]
    async fn a_cancel_that_cannot_be_queued_closes_the_connection() {
        let (stream, other) = tokio::io::duplex(8);
        let connection = Arc::new(Connection::new(
            "t".to_owned(),
            stream,
            Pending::default(),
            Arc::new(AtomicBool::new(true)),
        ));
        let _waiting = connection.register(1).unwrap();
        while connection.send("x".repeat(100)).is_ok() {
            tokio::task::yield_now().await;
        }
        drop(CancelOnDrop { connection: Arc::clone(&connection), id: 1 });
        assert!(!connection.open.load(Ordering::SeqCst));
        // The stream is shut down: the bridge reads to its end.
        let mut written = Vec::new();
        use tokio::io::AsyncReadExt;
        let mut other = other;
        tokio::time::timeout(Duration::from_secs(5), other.read_to_end(&mut written)).await.unwrap().unwrap();
        assert!(written.len() <= 8);
    }

    #[tokio::test]
    async fn closing_stops_the_reader_and_the_writer() {
        let (stream, _other) = tokio::io::duplex(8);
        let (read, write) = tokio::io::split(stream);
        let connection = Arc::new(Connection::new(
            "t".to_owned(),
            write,
            Pending::default(),
            Arc::new(AtomicBool::new(true)),
        ));
        connection.read_replies_from(read);
        let reader = lock(&connection.reader_task).clone().unwrap();
        connection.close();
        for _ in 0..100 {
            if reader.is_finished() && connection.writer_task.is_finished() {
                return;
            }
            tokio::task::yield_now().await;
        }
        panic!("a task still runs after close");
    }

    #[tokio::test]
    async fn a_call_on_a_closed_connection_ends_at_once() {
        let closed = connection(false);
        assert_eq!(closed.register(1).err(), Some(CallError::NotRunning));
        assert!(lock(&closed.pending).is_empty());
        let open = connection(true);
        assert!(open.register(2).is_ok());
        assert!(lock(&open.pending).contains_key(&2));
    }
}
