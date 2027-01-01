// SPDX-License-Identifier: GPL-2.0-or-later
//! The local socket the MCP sidecar connects to, and the token it must
//! send. Unix: a socket at `<userData>/mcp/pipette.sock`, in a directory
//! only the user may enter (0700), the socket itself 0600. Windows: the
//! named pipe [`pipe_name`], whose DACL admits only the current user. The
//! token file `<userData>/mcp/token` is 0600 on Unix; on Windows it takes
//! the user-only ACL of the profile directory userData lives in.
//!
//! The threat model is other users and other machines: a process of the
//! same user can read the token. Every write still needs the user's approval
//! in the user interface unless the user turned auto-approve on
//! (the app config's `mcpAutoApprove`), which lets such a process write without
//! being asked; what needs the keyboard unlocked still asks for the unlock.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::{Semaphore, mpsc, watch};
use tokio::task::AbortHandle;

use super::hub::Hub;
use super::protocol::{BridgeError, ClientCancel, ErrorCode, reply_line, token_matches};

/// The longest request line read; a longer one ends the connection.
const MAX_LINE: usize = 1 << 20;

/// The most requests of one connection answered at once.
pub const MAX_IN_FLIGHT: usize = 16;
/// The requests one connection may have read and not yet answered.
pub const MAX_QUEUED: usize = 4 * MAX_IN_FLIGHT;

/// How long a reply may wait for the client to take it.
pub const WRITE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

#[cfg_attr(not(windows), allow(unused_imports))]
pub use pipette_mcp_wire::pipe_name;
#[cfg(unix)]
pub use pipette_mcp_wire::socket_path;
pub use pipette_mcp_wire::{endpoint, mcp_dir, token_path};

/// A new random token, 64 hex digits.
pub fn new_token() -> io::Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|err| io::Error::other(err.to_string()))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Creates `<userData>/mcp/` (0700 on Unix) and writes `token` to the token
/// file (0600 on Unix) through a temp file, so a reader never sees half of
/// it.
pub fn write_token(user_data: &Path, token: &str) -> io::Result<()> {
    let dir = mcp_dir(user_data);
    std::fs::create_dir_all(&dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
    }
    pipette_fs::write_file_atomic_private(&token_path(user_data), token.as_bytes())
}

/// Removes the token file and, on Unix, the socket file. Missing files are
/// fine.
pub fn remove_files(user_data: &Path) {
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut paths = vec![token_path(user_data)];
    #[cfg(unix)]
    paths.push(socket_path(user_data));
    for path in paths {
        if let Err(err) = std::fs::remove_file(&path)
            && err.kind() != io::ErrorKind::NotFound
        {
            log::warn!("[mcp] failed to remove {}: {err}", path.display());
        }
    }
}

/// Accepts connections until `stop` turns true, with `listening` set once
/// the socket is bound. Nothing is bound when `stop` is already true. On
/// stop every connection is ended and awaited before this returns, and the
/// socket file this call bound is removed, so the next call may bind again.
#[cfg(unix)]
pub async fn listen(
    user_data: PathBuf,
    hub: Arc<Hub>,
    token: Arc<str>,
    generation: u64,
    mut stop: watch::Receiver<bool>,
    listening: &AtomicBool,
) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    if *stop.borrow() {
        return Ok(());
    }
    let path = socket_path(&user_data);
    // A socket file left by a process that ended without removing it.
    let _ = std::fs::remove_file(&path);
    let listener = tokio::net::UnixListener::bind(&path)?;
    let _bound = RemoveOnDrop(path.clone());
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    listening.store(true, Ordering::SeqCst);
    let mut connections = tokio::task::JoinSet::new();
    loop {
        tokio::select! {
            _ = stop.wait_for(|stopped| *stopped) => break,
            Some(_) = connections.join_next(), if !connections.is_empty() => {}
            accepted = listener.accept() => match accepted {
                Ok((stream, _)) => spawn_connection(&mut connections, stream, &hub, &token, generation),
                Err(err) => log::warn!("[mcp] failed to accept a connection: {err}"),
            },
        }
    }
    connections.shutdown().await;
    Ok(())
}

/// Removes the socket file it names when dropped.
#[cfg(unix)]
struct RemoveOnDrop(PathBuf);

#[cfg(unix)]
impl Drop for RemoveOnDrop {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[cfg(windows)]
pub async fn listen(
    user_data: PathBuf,
    hub: Arc<Hub>,
    token: Arc<str>,
    generation: u64,
    mut stop: watch::Receiver<bool>,
    listening: &AtomicBool,
) -> io::Result<()> {
    use tokio::net::windows::named_pipe::ServerOptions;
    if *stop.borrow() {
        return Ok(());
    }
    let name = pipe_name(&user_data);
    let create = |first: bool| {
        let mut options = ServerOptions::new();
        options.first_pipe_instance(first).reject_remote_clients(true);
        pipette_native::create_user_only_pipe(&options, &name)
    };
    let mut server = create(true)?;
    listening.store(true, Ordering::SeqCst);
    let mut connections = tokio::task::JoinSet::new();
    let result = loop {
        tokio::select! {
            _ = stop.wait_for(|stopped| *stopped) => break Ok(()),
            Some(_) = connections.join_next(), if !connections.is_empty() => {}
            connected = server.connect() => {
                if let Err(err) = connected {
                    break Err(err);
                }
                match create(false) {
                    Ok(next) => {
                        spawn_connection(&mut connections, std::mem::replace(&mut server, next), &hub, &token, generation);
                    }
                    Err(err) => break Err(err),
                }
            }
        }
    };
    // Every instance closes before this returns, so the next call's first
    // instance can be created.
    drop(server);
    connections.shutdown().await;
    result
}

fn spawn_connection<S>(
    connections: &mut tokio::task::JoinSet<()>,
    stream: S,
    hub: &Arc<Hub>,
    token: &Arc<str>,
    generation: u64,
) where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    let (hub, token) = (Arc::clone(hub), Arc::clone(token));
    connections.spawn(async move {
        if let Err(err) = serve_connection(stream, hub, token, generation).await {
            log::debug!("[mcp] connection ended: {err}");
        }
    });
}

/// Serves one connection of the hub's opening `generation`: each line is answered by a task of its own, so a
/// slow request does not hold up the next; the answers are written as they
/// end, in any order (the client matches them by id). At most
/// [`MAX_IN_FLIGHT`] lines are answered at once (the next line is read once
/// one ends), and a reply the client does not take within [`WRITE_TIMEOUT`]
/// ends the connection. Dropped, it ends its tasks and closes the stream.
pub async fn serve_connection<S>(stream: S, hub: Arc<Hub>, token: Arc<str>, generation: u64) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    let _client = hub.connect();
    let (read, mut write) = tokio::io::split(stream);
    let (replies, mut outgoing) = mpsc::channel::<String>(MAX_IN_FLIGHT);
    let writer = async move {
        while let Some(mut line) = outgoing.recv().await {
            line.push('\n');
            tokio::time::timeout(WRITE_TIMEOUT, write.write_all(line.as_bytes())).await.map_err(|_| {
                io::Error::new(io::ErrorKind::TimedOut, "the client does not read its replies")
            })??;
        }
        write.shutdown().await
    };
    tokio::pin!(writer);
    let mut tasks = tokio::task::JoinSet::new();
    let reading = read_lines(read, &hub, &token, generation, replies, &mut tasks);
    tokio::select! {
        read = reading => read?,
        written = &mut writer => return written,
    }
    // The client is gone: its requests still in flight are dropped, which
    // drops their pending entries and cancels them on the user interface
    // so nothing is approved or written for a client no longer listening.
    tasks.abort_all();
    while tasks.join_next().await.is_some() {}
    writer.await
}

/// Reads the lines and spawns a task for each into `tasks`; returns at the
/// end of the stream or after a line too long. A cancel line (with the
/// token) aborts the request in flight with that client id, the way a
/// hang-up aborts them all; it takes no slot and gets no reply.
async fn read_lines<R>(
    read: R,
    hub: &Arc<Hub>,
    token: &Arc<str>,
    generation: u64,
    replies: mpsc::Sender<String>,
    tasks: &mut tokio::task::JoinSet<()>,
) -> io::Result<()>
where
    R: AsyncRead + Unpin,
{
    let permits = Arc::new(Semaphore::new(MAX_IN_FLIGHT));
    let mut reader = BufReader::new(read);
    let mut buffer = Vec::new();
    // The tasks still running, by their client id as JSON text.
    let mut in_flight: HashMap<String, AbortHandle> = HashMap::new();
    // The reader never waits for a free slot, so a hang-up is seen however
    // many requests are in flight; the slots bound the requests handled at
    // once, and a line past MAX_QUEUED waiting ones is refused as busy.
    loop {
        while tasks.try_join_next().is_some() {}
        in_flight.retain(|_, task| !task.is_finished());
        buffer.clear();
        let read = (&mut reader).take(MAX_LINE as u64 + 1).read_until(b'\n', &mut buffer).await?;
        if read == 0 {
            return Ok(());
        }
        if buffer.len() > MAX_LINE {
            let error = BridgeError::new(ErrorCode::BadRequest, "the request is too long");
            let _ = replies.send(reply_line(&serde_json::Value::Null, &Err(error))).await;
            return Ok(());
        }
        let line = String::from_utf8_lossy(&buffer).trim().to_owned();
        if line.is_empty() {
            continue;
        }
        if let Ok(cancel) = serde_json::from_str::<ClientCancel>(&line) {
            if token_matches(&cancel.token, token)
                && let Some(task) = in_flight.remove(&cancel.cancel.to_string())
            {
                task.abort();
            }
            continue;
        }
        if tasks.len() >= MAX_QUEUED {
            let error =
                BridgeError::new(ErrorCode::BadRequest, "too many requests are waiting on this connection");
            let id = serde_json::from_str::<serde_json::Value>(&line).ok().and_then(|v| v.get("id").cloned());
            let _ = replies.send(reply_line(&id.unwrap_or(serde_json::Value::Null), &Err(error))).await;
            continue;
        }
        let (hub, token, replies, permits) =
            (Arc::clone(hub), Arc::clone(token), replies.clone(), Arc::clone(&permits));
        let id = serde_json::from_str::<serde_json::Value>(&line).ok().and_then(|v| v.get("id").cloned());
        let task = tasks.spawn(async move {
            let Ok(permit) = permits.acquire_owned().await else { return };
            let reply = hub.handle_line(&line, &token, generation).await;
            let _ = replies.send(reply).await;
            drop(permit);
        });
        if let Some(id) = id.filter(|id| !id.is_null()) {
            in_flight.insert(id.to_string(), task);
        }
    }
}
