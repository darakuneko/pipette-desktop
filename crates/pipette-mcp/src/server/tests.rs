// SPDX-License-Identifier: GPL-2.0-or-later

#[cfg(unix)]
use serde_json::{Value, json};

use super::PipetteServer;
use crate::client::NOT_RUNNING;

fn text(result: &rmcp::model::CallToolResult) -> String {
    serde_json::to_value(&result.content[0]).expect("content")["text"].as_str().expect("text").to_owned()
}

#[tokio::test]
async fn without_the_app_a_call_says_to_start_it() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let server = PipetteServer::new(dir.path().to_path_buf());
    let result = server.call("ping", None).await.expect("a tool result");
    assert_eq!(result.is_error, Some(true));
    assert_eq!(text(&result), NOT_RUNNING);
}

#[tokio::test]
async fn an_undeclared_tool_is_a_protocol_error() {
    let dir = tempfile::tempdir().expect("a temp dir");
    assert!(PipetteServer::new(dir.path().to_path_buf()).call("format_disk", None).await.is_err());
}

/// A fake bridge on the socket that answers each request line with
/// `answer(request)` and records the requests.
#[cfg(unix)]
async fn fake_bridge(
    user_data: &std::path::Path,
    answer: fn(&Value) -> Value,
) -> std::sync::Arc<std::sync::Mutex<Vec<Value>>> {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    std::fs::create_dir_all(pipette_mcp_wire::mcp_dir(user_data)).expect("the mcp dir");
    std::fs::write(pipette_mcp_wire::token_path(user_data), "secret\n").expect("the token");
    let listener = tokio::net::UnixListener::bind(pipette_mcp_wire::socket_path(user_data)).expect("bind");
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let record = std::sync::Arc::clone(&seen);
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let record = std::sync::Arc::clone(&record);
            tokio::spawn(async move {
                let (read, mut write) = stream.into_split();
                let mut lines = BufReader::new(read).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let request: Value = serde_json::from_str(&line).expect("a request");
                    record.lock().expect("lock").push(request.clone());
                    let mut reply = answer(&request).to_string();
                    reply.push('\n');
                    write.write_all(reply.as_bytes()).await.expect("write");
                }
            });
        }
    });
    seen
}

#[cfg(unix)]
#[tokio::test]
async fn a_call_is_forwarded_with_the_token_and_its_result_returned() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let seen = fake_bridge(
        dir.path(),
        |request| json!({ "id": request["id"], "ok": true, "result": { "pong": true } }),
    )
    .await;
    let server = PipetteServer::new(dir.path().to_path_buf());
    for _ in 0..2 {
        let result = server.call("ping", None).await.expect("a tool result");
        assert_eq!(result.is_error, Some(false));
        assert_eq!(serde_json::from_str::<Value>(&text(&result)).expect("json"), json!({ "pong": true }));
    }
    let seen = seen.lock().expect("lock").clone();
    assert_eq!(seen.len(), 2);
    assert_eq!(
        (seen[0]["token"].clone(), seen[0]["tool"].clone(), seen[0]["args"].clone()),
        (json!("secret"), json!("ping"), json!({}))
    );
    assert_ne!(seen[0]["id"], seen[1]["id"]);
}

#[cfg(unix)]
#[tokio::test]
async fn the_bridges_error_becomes_a_tool_error() {
    let dir = tempfile::tempdir().expect("a temp dir");
    fake_bridge(dir.path(), |request| {
        json!({ "id": request["id"], "ok": false, "error": { "code": "notReady", "message": "Pipette is still loading." } })
    })
    .await;
    let result =
        PipetteServer::new(dir.path().to_path_buf()).call("ping", None).await.expect("a tool result");
    assert_eq!(result.is_error, Some(true));
    assert_eq!(text(&result), "Pipette is still loading.");
}

#[cfg(unix)]
#[tokio::test]
async fn a_closed_connection_is_opened_again_on_the_next_call() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let server = PipetteServer::new(dir.path().to_path_buf());
    assert_eq!(text(&server.call("ping", None).await.expect("a result")), NOT_RUNNING);
    fake_bridge(dir.path(), |request| json!({ "id": request["id"], "ok": true, "result": 1 })).await;
    let result = server.call("ping", None).await.expect("a result");
    assert_eq!(result.is_error, Some(false));
}
