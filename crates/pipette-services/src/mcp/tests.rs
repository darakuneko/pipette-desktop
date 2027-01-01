// SPDX-License-Identifier: GPL-2.0-or-later

use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use super::hub::{Forwarded, Hub};
use super::protocol::{BridgeError, ErrorCode, ToolKind};
use super::server::{MAX_IN_FLIGHT, pipe_name, serve_connection};
#[cfg(unix)]
use super::{McpBridge, McpUi};

const TOKEN: &str = "secret";
/// The generation of [`hub`]'s one opening.
const GENERATION: u64 = 1;

/// A ready hub that records what it forwards.
fn hub() -> (Arc<Hub>, Arc<Mutex<Vec<Forwarded>>>) {
    let forwarded = Arc::new(Mutex::new(Vec::new()));
    let record = Arc::clone(&forwarded);
    let hub = Arc::new(Hub::new(move |request| record.lock().unwrap().push(request.clone())));
    hub.open();
    hub.set_ready(true);
    (hub, forwarded)
}

fn line(id: Value, token: &str, tool: &str) -> String {
    json!({ "id": id, "token": token, "tool": tool, "args": { "a": 1 } }).to_string()
}

fn parse(reply: &str) -> Value {
    serde_json::from_str(reply).unwrap()
}

fn error_code(reply: &Value) -> Value {
    reply["error"]["code"].clone()
}

/// Waits (yielding) until `count` requests were forwarded.
async fn forwarded_ids(forwarded: &Mutex<Vec<Forwarded>>, count: usize) -> Vec<u64> {
    for _ in 0..1000 {
        let ids: Vec<u64> = forwarded.lock().unwrap().iter().map(|request| request.id).collect();
        if ids.len() >= count {
            return ids;
        }
        tokio::task::yield_now().await;
    }
    panic!("not forwarded");
}

#[tokio::test]
async fn a_wrong_token_is_refused_without_reaching_the_interface() {
    let (hub, forwarded) = hub();
    for token in ["", "secreT", "secret2"] {
        let reply = parse(&hub.handle_line(&line(json!(1), token, "ping"), TOKEN, GENERATION).await);
        assert_eq!(reply["ok"], json!(false));
        assert_eq!(error_code(&reply), json!("unauthorized"));
    }
    assert!(forwarded.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_unknown_tool_and_a_bad_line_are_refused() {
    let (hub, forwarded) = hub();
    let reply = parse(&hub.handle_line(&line(json!(1), TOKEN, "format_disk"), TOKEN, GENERATION).await);
    assert_eq!(error_code(&reply), json!("unknownTool"));
    let reply = parse(&hub.handle_line("not json", TOKEN, GENERATION).await);
    assert_eq!((reply["id"].clone(), error_code(&reply)), (Value::Null, json!("badRequest")));
    assert!(forwarded.lock().unwrap().is_empty());
}

#[tokio::test]
async fn before_the_interface_is_ready_requests_are_answered_not_ready() {
    let (hub, forwarded) = hub();
    hub.set_ready(false);
    let reply = parse(&hub.handle_line(&line(json!(7), TOKEN, "ping"), TOKEN, GENERATION).await);
    assert_eq!((reply["id"].clone(), error_code(&reply)), (json!(7), json!("notReady")));
    assert!(forwarded.lock().unwrap().is_empty());
}

#[tokio::test]
async fn colliding_client_ids_get_their_own_answers() {
    let (hub, forwarded) = hub();
    let first = tokio::spawn({
        let hub = Arc::clone(&hub);
        async move { hub.handle_line(&line(json!("x"), TOKEN, "ping"), TOKEN, GENERATION).await }
    });
    let second = tokio::spawn({
        let hub = Arc::clone(&hub);
        async move { hub.handle_line(&line(json!("x"), TOKEN, "ping"), TOKEN, GENERATION).await }
    });
    let ids = forwarded_ids(&forwarded, 2).await;
    assert_ne!(ids[0], ids[1]);
    assert_eq!(forwarded.lock().unwrap()[0].args, json!({ "a": 1 }));
    assert!(hub.respond(ids[0], Ok(json!("one"))));
    assert!(hub.respond(ids[1], Err(BridgeError::new(ErrorCode::ToolFailed, "boom"))));
    let mut replies = [parse(&first.await.unwrap()), parse(&second.await.unwrap())];
    replies.sort_by_key(|reply| reply["ok"].as_bool());
    assert_eq!(replies[0]["error"], json!({ "code": "toolFailed", "message": "boom" }));
    assert_eq!(replies[1], json!({ "id": "x", "ok": true, "result": "one" }));
    assert_eq!(hub.pending_count(), 0);
    // A second answer to the same id has nobody to go to.
    assert!(!hub.respond(ids[0], Ok(Value::Null)));
}

#[tokio::test(start_paused = true)]
async fn a_read_the_interface_never_answers_times_out() {
    let (hub, forwarded) = hub();
    let request = tokio::spawn({
        let hub = Arc::clone(&hub);
        async move { hub.handle_line(&line(json!(1), TOKEN, "ping"), TOKEN, GENERATION).await }
    });
    let ids = forwarded_ids(&forwarded, 1).await;
    tokio::time::sleep(Duration::from_secs(31)).await;
    let reply = parse(&request.await.unwrap());
    assert_eq!(error_code(&reply), json!("timeout"));
    assert_eq!(hub.pending_count(), 0);
    assert!(!hub.respond(ids[0], Ok(Value::Null)));
}

#[tokio::test(start_paused = true)]
async fn a_write_that_times_out_or_is_closed_is_cancelled_on_the_interface_and_an_answer_is_not() {
    let forwarded = Arc::new(Mutex::new(Vec::new()));
    let cancelled = Arc::new(Mutex::new(Vec::new()));
    let (record, record_cancel) = (Arc::clone(&forwarded), Arc::clone(&cancelled));
    let hub = Arc::new(Hub::with_cancel(
        move |request: &Forwarded| record.lock().unwrap().push(request.clone()),
        move |id| record_cancel.lock().unwrap().push(id),
    ));
    hub.open();
    hub.set_ready(true);
    let request = tokio::spawn({
        let hub = Arc::clone(&hub);
        async move { hub.handle_line(&line(json!(1), TOKEN, "test_write"), TOKEN, GENERATION).await }
    });
    let ids = forwarded_ids(&forwarded, 1).await;
    tokio::time::sleep(Duration::from_secs(5 * 60 + 1)).await;
    assert_eq!(error_code(&parse(&request.await.unwrap())), json!("timeout"));
    assert_eq!(*cancelled.lock().unwrap(), vec![ids[0]]);

    let answered = tokio::spawn({
        let hub = Arc::clone(&hub);
        async move { hub.handle_line(&line(json!(2), TOKEN, "ping"), TOKEN, GENERATION).await }
    });
    let ids = forwarded_ids(&forwarded, 2).await;
    assert!(hub.respond(ids[1], Ok(Value::Null)));
    answered.await.unwrap();
    assert_eq!(cancelled.lock().unwrap().len(), 1);

    let closed = tokio::spawn({
        let hub = Arc::clone(&hub);
        async move { hub.handle_line(&line(json!(3), TOKEN, "ping"), TOKEN, GENERATION).await }
    });
    let ids = forwarded_ids(&forwarded, 3).await;
    hub.close("off");
    closed.await.unwrap();
    assert_eq!(cancelled.lock().unwrap()[1], ids[2]);
}

#[tokio::test]
async fn an_interface_that_stops_taking_requests_ends_the_waiting_ones() {
    let (hub, forwarded) = hub();
    let request = tokio::spawn({
        let hub = Arc::clone(&hub);
        async move { hub.handle_line(&line(json!(1), TOKEN, "ping"), TOKEN, GENERATION).await }
    });
    forwarded_ids(&forwarded, 1).await;
    hub.set_ready(false);
    assert_eq!(error_code(&parse(&request.await.unwrap())), json!("notReady"));
}

#[tokio::test]
async fn a_connection_answers_each_line_and_counts_as_a_client() {
    let (hub, forwarded) = hub();
    let (client, server) = tokio::io::duplex(4096);
    let served = tokio::spawn(serve_connection(server, Arc::clone(&hub), Arc::from(TOKEN), GENERATION));
    let (read, mut write) = tokio::io::split(client);
    let mut lines = BufReader::new(read).lines();
    write
        .write_all(
            format!("{}\n\n{}\n", line(json!(1), "bad", "ping"), line(json!(2), TOKEN, "ping")).as_bytes(),
        )
        .await
        .unwrap();
    let refused = parse(&lines.next_line().await.unwrap().unwrap());
    assert_eq!((refused["id"].clone(), error_code(&refused)), (json!(1), json!("unauthorized")));
    let ids = forwarded_ids(&forwarded, 1).await;
    assert_eq!(hub.clients(), 1);
    hub.respond(ids[0], Ok(json!({ "pong": true })));
    let answered = parse(&lines.next_line().await.unwrap().unwrap());
    assert_eq!(answered, json!({ "id": 2, "ok": true, "result": { "pong": true } }));
    write.shutdown().await.unwrap();
    served.await.unwrap().unwrap();
    assert_eq!(hub.clients(), 0);
}

#[tokio::test]
async fn a_closed_hub_ends_the_waiting_requests_and_refuses_new_ones() {
    let (hub, forwarded) = hub();
    let request = tokio::spawn({
        let hub = Arc::clone(&hub);
        async move { hub.handle_line(&line(json!(1), TOKEN, "ping"), TOKEN, GENERATION).await }
    });
    forwarded_ids(&forwarded, 1).await;
    hub.close("off");
    assert_eq!(error_code(&parse(&request.await.unwrap())), json!("stopped"));
    let reply = parse(&hub.handle_line(&line(json!(2), TOKEN, "ping"), TOKEN, GENERATION).await);
    assert_eq!(error_code(&reply), json!("stopped"));
    assert_eq!(forwarded.lock().unwrap().len(), 1);
    assert_eq!(hub.pending_count(), 0);
}

#[tokio::test(start_paused = true)]
async fn a_write_times_out_from_when_it_holds_the_lock_and_checks_readiness_there() {
    let (hub, forwarded) = hub();
    let spawn_write = |id: i64| {
        let hub = Arc::clone(&hub);
        tokio::spawn(async move {
            hub.handle_line(&line(json!(id), TOKEN, "test_write"), TOKEN, GENERATION).await
        })
    };
    let first = spawn_write(1);
    let ids = forwarded_ids(&forwarded, 1).await;
    let second = spawn_write(2);
    tokio::time::sleep(Duration::from_secs(4 * 60)).await;
    assert!(hub.respond(ids[0], Ok(json!("one"))));
    assert_eq!(parse(&first.await.unwrap())["ok"], json!(true));
    // The second has waited 4 minutes for the lock; its own 5 start now.
    let ids = forwarded_ids(&forwarded, 2).await;
    tokio::time::sleep(Duration::from_secs(4 * 60)).await;
    assert!(hub.respond(ids[1], Ok(json!("two"))));
    assert_eq!(parse(&second.await.unwrap())["ok"], json!(true));

    // A write that gets the lock after the interface stopped taking requests is
    // not handed on.
    let third = spawn_write(3);
    forwarded_ids(&forwarded, 3).await;
    let fourth = spawn_write(4);
    tokio::task::yield_now().await;
    hub.set_ready(false);
    assert_eq!(error_code(&parse(&third.await.unwrap())), json!("notReady"));
    assert_eq!(error_code(&parse(&fourth.await.unwrap())), json!("notReady"));
    assert_eq!(forwarded.lock().unwrap().len(), 3);
}

#[tokio::test]
async fn a_dropped_connection_ends_its_requests_and_closes_the_stream() {
    let (hub, forwarded) = hub();
    let (client, server) = tokio::io::duplex(4096);
    let served = tokio::spawn(serve_connection(server, Arc::clone(&hub), Arc::from(TOKEN), GENERATION));
    let (read, mut write) = tokio::io::split(client);
    write.write_all(format!("{}\n", line(json!(1), TOKEN, "ping")).as_bytes()).await.unwrap();
    forwarded_ids(&forwarded, 1).await;
    assert_eq!(hub.pending_count(), 1);
    served.abort();
    let _ = served.await;
    let mut lines = BufReader::new(read).lines();
    let closed = tokio::time::timeout(Duration::from_secs(5), lines.next_line()).await.unwrap();
    assert!(matches!(closed, Ok(None) | Err(_)), "{closed:?}");
    for _ in 0..1000 {
        if hub.pending_count() == 0 {
            break;
        }
        tokio::task::yield_now().await;
    }
    assert_eq!(hub.pending_count(), 0);
    assert_eq!(hub.clients(), 0);
}

#[tokio::test]
async fn a_client_that_hangs_up_has_its_waiting_write_cancelled_on_the_interface() {
    let forwarded = Arc::new(Mutex::new(Vec::new()));
    let cancelled = Arc::new(Mutex::new(Vec::new()));
    let (record, record_cancel) = (Arc::clone(&forwarded), Arc::clone(&cancelled));
    let hub = Arc::new(Hub::with_cancel(
        move |request: &Forwarded| record.lock().unwrap().push(request.clone()),
        move |id| record_cancel.lock().unwrap().push(id),
    ));
    hub.open();
    hub.set_ready(true);
    let (client, server) = tokio::io::duplex(4096);
    let served = tokio::spawn(serve_connection(server, Arc::clone(&hub), Arc::from(TOKEN), GENERATION));
    let (_read, mut write) = tokio::io::split(client);
    write.write_all(format!("{}\n", line(json!(1), TOKEN, "test_write")).as_bytes()).await.unwrap();
    let ids = forwarded_ids(&forwarded, 1).await;
    write.shutdown().await.unwrap();
    tokio::time::timeout(Duration::from_secs(5), served)
        .await
        .expect("the connection ends")
        .unwrap()
        .unwrap();
    assert_eq!(*cancelled.lock().unwrap(), vec![ids[0]]);
    assert_eq!(hub.pending_count(), 0);
    assert!(!hub.respond(ids[0], Ok(Value::Null)));
}

#[tokio::test]
async fn a_cancel_line_cancels_its_waiting_write_on_the_interface_and_the_connection_goes_on() {
    let forwarded = Arc::new(Mutex::new(Vec::new()));
    let cancelled = Arc::new(Mutex::new(Vec::new()));
    let (record, record_cancel) = (Arc::clone(&forwarded), Arc::clone(&cancelled));
    let hub = Arc::new(Hub::with_cancel(
        move |request: &Forwarded| record.lock().unwrap().push(request.clone()),
        move |id| record_cancel.lock().unwrap().push(id),
    ));
    hub.open();
    hub.set_ready(true);
    let (client, server) = tokio::io::duplex(4096);
    let _served = tokio::spawn(serve_connection(server, Arc::clone(&hub), Arc::from(TOKEN), GENERATION));
    let (read, mut write) = tokio::io::split(client);
    let mut replies = BufReader::new(read).lines();
    write.write_all(format!("{}\n", line(json!(1), TOKEN, "test_write")).as_bytes()).await.unwrap();
    let ids = forwarded_ids(&forwarded, 1).await;
    // A wrong token and an unknown id change nothing.
    let cancels = [json!({ "cancel": 1, "token": "wrong" }), json!({ "cancel": 9, "token": TOKEN })];
    for cancel in cancels {
        write.write_all(format!("{cancel}\n").as_bytes()).await.unwrap();
    }
    write.write_all(format!("{}\n", json!({ "cancel": 1, "token": TOKEN })).as_bytes()).await.unwrap();
    for _ in 0..1000 {
        if !cancelled.lock().unwrap().is_empty() {
            break;
        }
        tokio::task::yield_now().await;
    }
    assert_eq!(*cancelled.lock().unwrap(), vec![ids[0]]);
    assert_eq!(hub.pending_count(), 0);
    assert!(!hub.respond(ids[0], Ok(Value::Null)));
    // The next request is answered; the cancelled one never is.
    write.write_all(format!("{}\n", line(json!(2), TOKEN, "ping")).as_bytes()).await.unwrap();
    let ids = forwarded_ids(&forwarded, 2).await;
    assert!(hub.respond(ids[1], Ok(json!("pong"))));
    let reply = parse(&replies.next_line().await.unwrap().unwrap());
    assert_eq!(reply["id"], json!(2));
}

#[tokio::test]
async fn a_hang_up_with_every_slot_busy_cancels_every_waiting_request() {
    let forwarded = Arc::new(Mutex::new(Vec::new()));
    let cancelled = Arc::new(Mutex::new(Vec::new()));
    let (record, record_cancel) = (Arc::clone(&forwarded), Arc::clone(&cancelled));
    let hub = Arc::new(Hub::with_cancel(
        move |request: &Forwarded| record.lock().unwrap().push(request.clone()),
        move |id| record_cancel.lock().unwrap().push(id),
    ));
    hub.open();
    hub.set_ready(true);
    let (client, server) = tokio::io::duplex(1 << 16);
    let served = tokio::spawn(serve_connection(server, Arc::clone(&hub), Arc::from(TOKEN), GENERATION));
    let (_read, mut write) = tokio::io::split(client);
    let many: String = (0..MAX_IN_FLIGHT).map(|id| format!("{}\n", line(json!(id), TOKEN, "ping"))).collect();
    write.write_all(many.as_bytes()).await.unwrap();
    write.write_all(format!("{}\n", line(json!(99), TOKEN, "test_write")).as_bytes()).await.unwrap();
    forwarded_ids(&forwarded, MAX_IN_FLIGHT).await;
    write.shutdown().await.unwrap();
    tokio::time::timeout(Duration::from_secs(5), served)
        .await
        .expect("the connection ends")
        .unwrap()
        .unwrap();
    assert_eq!(cancelled.lock().unwrap().len(), MAX_IN_FLIGHT);
    assert_eq!(hub.pending_count(), 0);
}

#[tokio::test]
async fn a_connection_answers_at_most_a_bounded_number_of_lines_at_once() {
    let (hub, forwarded) = hub();
    let (client, server) = tokio::io::duplex(1 << 16);
    let _served = tokio::spawn(serve_connection(server, Arc::clone(&hub), Arc::from(TOKEN), GENERATION));
    let (read, mut write) = tokio::io::split(client);
    let many: String =
        (0..MAX_IN_FLIGHT + 4).map(|id| format!("{}\n", line(json!(id), TOKEN, "ping"))).collect();
    write.write_all(many.as_bytes()).await.unwrap();
    let ids = forwarded_ids(&forwarded, MAX_IN_FLIGHT).await;
    for _ in 0..100 {
        tokio::task::yield_now().await;
    }
    assert_eq!(forwarded.lock().unwrap().len(), MAX_IN_FLIGHT);
    hub.respond(ids[0], Ok(Value::Null));
    forwarded_ids(&forwarded, MAX_IN_FLIGHT + 1).await;
    drop(read);
}

#[tokio::test(start_paused = true)]
async fn a_client_that_does_not_read_its_replies_is_dropped() {
    let (hub, forwarded) = hub();
    // Room for a few replies only.
    let (client, server) = tokio::io::duplex(256);
    let served = tokio::spawn(serve_connection(server, Arc::clone(&hub), Arc::from(TOKEN), GENERATION));
    let (_read, mut write) = tokio::io::split(client);
    let many: String = (0..8).map(|id| format!("{}\n", line(json!(id), TOKEN, "ping"))).collect();
    write.write_all(many.as_bytes()).await.unwrap();
    for id in forwarded_ids(&forwarded, 8).await {
        hub.respond(id, Ok(json!("x".repeat(100))));
    }
    let result = tokio::time::timeout(Duration::from_secs(60), served).await.unwrap().unwrap();
    assert_eq!(result.unwrap_err().kind(), std::io::ErrorKind::TimedOut);
    assert_eq!(hub.clients(), 0);
}

#[test]
fn the_pipe_name_depends_on_the_user_data_directory_only() {
    let a = pipe_name(std::path::Path::new(r"C:\Users\a\AppData\Roaming\pipette-desktop"));
    assert!(a.starts_with(r"\\.\pipe\pipette-mcp-") && a.len() == r"\\.\pipe\pipette-mcp-".len() + 16, "{a}");
    assert_eq!(a, pipe_name(std::path::Path::new(r"C:\Users\a\AppData\Roaming\pipette-desktop")));
    assert_ne!(a, pipe_name(std::path::Path::new(r"C:\Users\b\AppData\Roaming\pipette-desktop")));
}

/// A user interface that answers nothing.
#[cfg(unix)]
struct NoUi;

#[cfg(unix)]
impl McpUi for NoUi {
    fn forward(&self, _: &Forwarded) {}
    fn cancel(&self, _: u64) {}
}

#[cfg(unix)]
fn bridge(user_data: &std::path::Path) -> McpBridge {
    McpBridge::new(user_data, tokio::runtime::Handle::current(), Arc::new(NoUi))
}

#[cfg(unix)]
#[tokio::test]
async fn the_socket_and_token_exist_only_while_enabled() {
    use std::os::unix::fs::PermissionsExt;

    use super::server::{socket_path, token_path};

    let user_data = tempfile::TempDir::new().unwrap();
    let bridge = bridge(user_data.path());
    let socket = socket_path(user_data.path());
    let mode = |path: &std::path::Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;

    assert!(!bridge.status().listening);
    assert!(!socket.exists() && !token_path(user_data.path()).exists());

    bridge.set_enabled(true);
    for _ in 0..200 {
        if bridge.status().listening {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(bridge.status().listening);
    assert_eq!(mode(&socket), 0o600);
    assert_eq!(mode(&token_path(user_data.path())), 0o600);
    assert_eq!(mode(&user_data.path().join("mcp")), 0o700);
    assert_eq!(std::fs::read_to_string(token_path(user_data.path())).unwrap().len(), 64);
    let stream = tokio::net::UnixStream::connect(&socket).await.unwrap();
    drop(stream);

    bridge.set_enabled(false);
    assert!(!bridge.status().listening);
    assert!(!socket.exists() && !token_path(user_data.path()).exists());
    assert!(tokio::net::UnixStream::connect(&socket).await.is_err());
}

#[cfg(unix)]
async fn wait_until(mut done: impl FnMut() -> bool) -> bool {
    for _ in 0..300 {
        if done() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    false
}

#[cfg(unix)]
#[tokio::test]
async fn turning_off_and_on_quickly_leaves_one_working_socket() {
    use super::server::socket_path;

    let user_data = tempfile::TempDir::new().unwrap();
    let bridge = bridge(user_data.path());
    let socket = socket_path(user_data.path());

    // On then off before the listener ran: no socket is left behind.
    bridge.set_enabled(true);
    bridge.set_enabled(false);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(!socket.exists());

    // On, off, on: the old listener does not remove the new socket.
    bridge.set_enabled(true);
    assert!(wait_until(|| bridge.status().listening).await);
    bridge.set_enabled(false);
    bridge.set_enabled(true);
    assert!(wait_until(|| bridge.status().listening).await);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(socket.exists());
    assert!(tokio::net::UnixStream::connect(&socket).await.is_ok());
    assert_eq!(bridge.status().error, None);
    bridge.set_enabled(false);
}

#[cfg(unix)]
#[tokio::test]
async fn a_socket_that_cannot_be_bound_shows_its_error() {
    use super::server::socket_path;

    let user_data = tempfile::TempDir::new().unwrap();
    // A directory where the socket goes cannot be removed nor bound over.
    std::fs::create_dir_all(socket_path(user_data.path())).unwrap();
    let bridge = bridge(user_data.path());
    bridge.set_enabled(true);
    assert!(wait_until(|| bridge.status().error.is_some()).await);
    assert!(!bridge.status().listening);
    bridge.set_enabled(false);
    assert_eq!(bridge.status().error, None);
}

#[tokio::test]
async fn a_connection_of_an_earlier_opening_gets_no_request_in() {
    let (hub, forwarded) = hub();
    hub.close("off");
    let current = hub.open();
    assert_eq!(current, GENERATION + 1);

    // A request of the earlier opening that was still queued.
    let reply = parse(&hub.handle_line(&line(json!(1), TOKEN, "ping"), TOKEN, GENERATION).await);
    assert_eq!(error_code(&reply), json!(ErrorCode::Stopped));
    assert!(forwarded.lock().unwrap().is_empty());

    let answered = tokio::spawn({
        let hub = Arc::clone(&hub);
        async move { hub.handle_line(&line(json!(2), TOKEN, "ping"), TOKEN, current).await }
    });
    let ids = forwarded_ids(&forwarded, 1).await;
    assert!(hub.is_waiting(ids[0]));
    hub.respond(ids[0], Ok(json!("pong")));
    assert_eq!(parse(&answered.await.unwrap())["result"], json!("pong"));
}

/// The forward runs under the pending lock, so a forward that waits for a
/// thread taking that lock (the main thread in `set_ready(false)` or
/// `close`) would never return. A user interface's forward only queues its
/// work ([`McpUi::forward`](super::McpUi)); this one hands the request to
/// another thread the same way.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_forward_that_queues_its_work_lets_set_ready_run_meanwhile() {
    let (queue, queued) = std::sync::mpsc::channel::<Forwarded>();
    let hub = Arc::new(Hub::new(move |request| queue.send(request.clone()).unwrap()));
    hub.open();
    hub.set_ready(true);
    let waiting = tokio::spawn({
        let hub = Arc::clone(&hub);
        async move { hub.handle_line(&line(json!(1), TOKEN, "test_write"), TOKEN, GENERATION).await }
    });
    let request = tokio::task::spawn_blocking(move || queued.recv_timeout(Duration::from_secs(5)).unwrap())
        .await
        .unwrap();
    // `set_ready(false)` from another thread, bounded.
    let unready = tokio::task::spawn_blocking({
        let hub = Arc::clone(&hub);
        move || hub.set_ready(false)
    });
    tokio::time::timeout(Duration::from_secs(5), unready).await.unwrap().unwrap();
    assert_eq!(error_code(&parse(&waiting.await.unwrap())), json!(ErrorCode::NotReady));
    // The queued work sees the request ended and drops it.
    assert!(!hub.is_waiting(request.id));
}

#[test]
fn only_a_stored_true_is_auto_approve() {
    use pipette_app_config::AppConfigStore;

    let user_data = tempfile::TempDir::new().unwrap();
    let store = AppConfigStore::open(user_data.path());
    assert!(!super::auto_approves(&store));
    for (value, expected) in
        [("true", true), ("false", false), (r#""true""#, false), ("1", false), ("null", false)]
    {
        store.set_settable_json("mcpAutoApprove", Some(value)).unwrap();
        assert_eq!(super::auto_approves(&store), expected, "{value}");
    }
    // A config that cannot be read shows the window.
    store.set_settable_json("mcpAutoApprove", Some("true")).unwrap();
    std::fs::write(store.path(), "not json").unwrap();
    assert!(!super::auto_approves(&store));
}

/// Records what the bridge asks of the user interface.
#[cfg(unix)]
#[derive(Default)]
struct RecordingUi {
    forwarded: Mutex<Vec<Forwarded>>,
    cancelled: Mutex<Vec<u64>>,
}

#[cfg(unix)]
impl McpUi for RecordingUi {
    fn forward(&self, request: &Forwarded) {
        self.forwarded.lock().unwrap().push(request.clone());
    }

    fn cancel(&self, id: u64) {
        self.cancelled.lock().unwrap().push(id);
    }
}

#[cfg(unix)]
#[tokio::test]
async fn the_bridge_hands_requests_to_its_interface_and_sends_back_its_answers() {
    let user_data = tempfile::TempDir::new().unwrap();
    let ui = Arc::new(RecordingUi::default());
    let bridge = McpBridge::new(user_data.path(), tokio::runtime::Handle::current(), ui.clone());
    bridge.set_enabled(true);
    assert!(wait_until(|| bridge.status().listening).await);
    let token = std::fs::read_to_string(super::server::token_path(user_data.path())).unwrap();
    let stream = tokio::net::UnixStream::connect(super::server::socket_path(user_data.path())).await.unwrap();
    let (read, mut write) = tokio::io::split(stream);
    let mut replies = BufReader::new(read).lines();
    let send = |id: i64| format!("{}\n", line(json!(id), &token, "ping"));

    write.write_all(send(1).as_bytes()).await.unwrap();
    let reply = parse(&replies.next_line().await.unwrap().unwrap());
    assert_eq!(error_code(&reply), json!("notReady"));

    bridge.set_ready(true);
    write.write_all(send(2).as_bytes()).await.unwrap();
    let id = forwarded_ids(&ui.forwarded, 1).await[0];
    assert!(bridge.is_waiting(id));
    bridge.respond(id, Some(json!("pong")), None);
    let reply = parse(&replies.next_line().await.unwrap().unwrap());
    assert_eq!(reply, json!({ "id": 2, "ok": true, "result": "pong" }));
    assert!(!bridge.is_waiting(id));

    write.write_all(send(3).as_bytes()).await.unwrap();
    let id = forwarded_ids(&ui.forwarded, 2).await[1];
    bridge.respond(id, Some(json!("ignored")), Some("boom".into()));
    let reply = parse(&replies.next_line().await.unwrap().unwrap());
    assert_eq!(reply["error"], json!({ "code": "toolFailed", "message": "boom" }));
    assert!(ui.cancelled.lock().unwrap().is_empty());

    write.write_all(send(4).as_bytes()).await.unwrap();
    let id = forwarded_ids(&ui.forwarded, 3).await[2];
    bridge.set_enabled(false);
    assert_eq!(*ui.cancelled.lock().unwrap(), [id]);
}

#[test]
fn only_a_write_without_auto_approve_shows_the_window() {
    use pipette_app_config::AppConfigStore;

    let user_data = tempfile::TempDir::new().unwrap();
    let config = AppConfigStore::open(user_data.path());
    let request = |kind| Forwarded { id: 1, tool: "tool".into(), args: Value::Null, kind };
    assert!(super::shows_window(&request(ToolKind::Write), &config));
    assert!(!super::shows_window(&request(ToolKind::Read), &config));
    config.set_settable_json("mcpAutoApprove", Some("true")).unwrap();
    assert!(!super::shows_window(&request(ToolKind::Write), &config));
}
