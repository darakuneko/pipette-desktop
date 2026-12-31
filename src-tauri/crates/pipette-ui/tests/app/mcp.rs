// SPDX-License-Identifier: GPL-2.0-or-later
//! The MCP integration in the app, asked by a client on the bridge's socket:
//! the approval window, the unlock a write waits for and what takes a request
//! down.

use std::io::{BufRead as _, BufReader, Write as _};
use std::os::unix::net::UnixStream;
use std::sync::mpsc::{Receiver, channel};

use gpui_kit::TestAppContext;
use pipette_mcp_wire::{socket_path, token_path};
use pipette_ui::state::{app_state, quit_finished, request_quit};
use serde_json::{Value, json};

use crate::rig::{Rig, start};

const ENABLED: &str = r#"{"mcpEnabled": true}"#;
const AUTO: &str = r#"{"mcpEnabled": true, "mcpAutoApprove": true}"#;

/// An MCP client's connection with one request in flight.
pub struct Client {
    stream: UnixStream,
    token: String,
    reply: Receiver<Value>,
}

impl Client {
    /// Sends `tool`; the reply is read on a thread of its own.
    pub fn ask(rig: &Rig, cx: &mut TestAppContext, tool: &str, args: Value) -> Self {
        let socket = socket_path(rig.user_data());
        let mut stream = None;
        rig.wait(cx, "the MCP socket", |_, _| {
            stream = UnixStream::connect(&socket).ok();
            stream.is_some()
        });
        let mut stream = stream.unwrap();
        let token = std::fs::read_to_string(token_path(rig.user_data())).unwrap();
        let line = json!({ "id": 1, "token": token, "tool": tool, "args": args });
        writeln!(stream, "{line}").unwrap();
        let (send, reply) = channel();
        let read = BufReader::new(stream.try_clone().unwrap());
        std::thread::spawn(move || {
            if let Some(Ok(line)) = read.lines().next() {
                let _ = send.send(serde_json::from_str(&line).unwrap());
            }
        });
        Self { stream, token, reply }
    }

    fn cancel(&mut self) {
        writeln!(self.stream, "{}", json!({ "cancel": 1, "token": self.token })).unwrap();
    }

    pub fn reply(&self, rig: &Rig, cx: &mut TestAppContext) -> Value {
        let mut reply = None;
        rig.wait(cx, "the reply", |_, _| {
            reply = self.reply.try_recv().ok();
            reply.is_some()
        });
        reply.unwrap()
    }

    fn error(&self, rig: &Rig, cx: &mut TestAppContext) -> String {
        let reply = self.reply(rig, cx);
        assert_eq!(reply["ok"], false, "{reply}");
        reply["error"]["message"].as_str().unwrap().to_owned()
    }
}

fn set_first_key() -> Value {
    json!({ "changes": [{ "layer": 0, "row": 0, "col": 0, "keycode": "KC_B" }] })
}

fn set_macro() -> Value {
    json!({ "index": 0, "actions": [["text", "from mcp"]] })
}

fn first_key(rig: &Rig, cx: &mut TestAppContext) -> i64 {
    rig.snapshot(cx).keyboard.as_ref().unwrap().keycode(0, 0, 0).unwrap()
}

/// Whether the approval window of request `id` is drawn.
fn asking(rig: &Rig, cx: &mut TestAppContext, id: usize) -> bool {
    rig.exists(cx, ("mcp-approval-modal", id))
}

fn wait_asking(rig: &Rig, cx: &mut TestAppContext) {
    rig.wait(cx, "the approval", |rig, cx| asking(rig, cx, 1));
}

fn gone(rig: &Rig, cx: &mut TestAppContext) {
    rig.wait(cx, "the approval to close", |rig, cx| !asking(rig, cx, 1));
}

#[gpui_kit::test]
fn a_write_shows_the_change_and_is_made_once_approved(cx: &mut TestAppContext) {
    let rig = start(cx, ENABLED);
    rig.connect(cx);
    let before = first_key(&rig, cx);

    let client = Client::ask(&rig, cx, "set_keys", set_first_key());
    wait_asking(&rig, cx);
    assert!(rig.exists(cx, ("mcp-approval-section", 0usize)));
    assert!(rig.exists(cx, "mcp-approval-backup-note"));
    assert!(rig.exists(cx, "mcp-approval-hide-auto"));
    assert_eq!(first_key(&rig, cx), before);
    rig.click(cx, "mcp-approval-approve");

    let reply = client.reply(&rig, cx);
    assert_eq!(reply["ok"], true, "{reply}");
    assert_eq!(reply["result"]["changed"], true);
    assert_eq!(first_key(&rig, cx), 0x0005);
    gone(&rig, cx);
}

#[gpui_kit::test]
fn escape_and_reject_write_nothing(cx: &mut TestAppContext) {
    let rig = start(cx, ENABLED);
    rig.connect(cx);
    let before = first_key(&rig, cx);

    let client = Client::ask(&rig, cx, "set_keys", set_first_key());
    wait_asking(&rig, cx);
    rig.press(cx, "escape");

    assert_eq!(client.error(&rig, cx), "rejected by the user");
    assert_eq!(first_key(&rig, cx), before);
    gone(&rig, cx);
}

#[gpui_kit::test]
fn a_client_that_gives_up_takes_the_request_down(cx: &mut TestAppContext) {
    let rig = start(cx, ENABLED);
    rig.connect(cx);

    let mut client = Client::ask(&rig, cx, "set_keys", set_first_key());
    wait_asking(&rig, cx);
    client.cancel();

    gone(&rig, cx);
}

#[gpui_kit::test]
fn a_lost_keyboard_takes_the_request_down(cx: &mut TestAppContext) {
    let rig = start(cx, ENABLED);
    rig.connect(cx);

    let client = Client::ask(&rig, cx, "set_keys", set_first_key());
    wait_asking(&rig, cx);
    rig.plug.unplug();

    assert_eq!(client.error(&rig, cx), "the keyboard was disconnected before the user answered");
    gone(&rig, cx);
}

#[gpui_kit::test]
fn the_quit_takes_the_request_down_and_tells_the_client(cx: &mut TestAppContext) {
    let rig = start(cx, ENABLED);
    rig.connect(cx);

    let client = Client::ask(&rig, cx, "set_keys", set_first_key());
    wait_asking(&rig, cx);
    cx.update(request_quit);

    assert_eq!(client.error(&rig, cx), "Pipette is quitting; nothing was written");
    rig.wait(cx, "the quit", |_, cx| cx.update(|cx| quit_finished(cx)));
}

#[gpui_kit::test]
fn a_write_the_client_gives_up_on_during_the_unlock_leaves_the_dialog(cx: &mut TestAppContext) {
    let rig = start(cx, ENABLED);
    rig.connect(cx);

    let macros = |rig: &Rig, cx: &mut TestAppContext| {
        rig.snapshot(cx).keyboard.as_ref().unwrap().data.macros().unwrap()
    };
    let before = macros(&rig, cx);

    let mut client = Client::ask(&rig, cx, "set_macro", set_macro());
    wait_asking(&rig, cx);
    rig.click(cx, "mcp-approval-approve");
    rig.wait(cx, "the unlock dialog", |rig, cx| rig.exists(cx, "unlock-dialog"));
    // Applying, under the dialog, which opened after it.
    assert!(asking(&rig, cx, 1));
    client.cancel();

    // The keyboard is still in the unlock sequence: the dialog stays.
    gone(&rig, cx);
    assert!(rig.exists(cx, "unlock-dialog"));
    rig.unlock(cx);
    rig.wait(cx, "the dialog to close", |rig, cx| !rig.exists(cx, "unlock-dialog"));
    rig.settled(cx);
    assert_eq!(macros(&rig, cx), before);
}

#[gpui_kit::test]
fn auto_approval_writes_without_asking_and_shows_what_is_written(cx: &mut TestAppContext) {
    let rig = start(cx, AUTO);
    rig.connect(cx);

    let client = Client::ask(&rig, cx, "set_macro", set_macro());
    rig.wait(cx, "the unlock dialog", |rig, cx| rig.exists(cx, "unlock-dialog"));
    assert!(asking(&rig, cx, 1));
    assert!(rig.exists(cx, "mcp-approval-applying"));
    assert!(!rig.exists(cx, "mcp-approval-approve"));
    assert!(!rig.exists(cx, "mcp-approval-close"));
    rig.unlock(cx);

    let reply = client.reply(&rig, cx);
    assert_eq!(reply["result"]["changed"], true, "{reply}");
    gone(&rig, cx);
}

#[gpui_kit::test]
fn approving_from_now_on_turns_auto_approval_on(cx: &mut TestAppContext) {
    let rig = start(cx, ENABLED);
    rig.connect(cx);

    let client = Client::ask(&rig, cx, "set_keys", set_first_key());
    wait_asking(&rig, cx);
    rig.click(cx, "mcp-approval-auto");

    assert_eq!(client.reply(&rig, cx)["ok"], true);
    let stored = cx.update(|cx| app_state(cx).config.read(cx).value("mcpAutoApprove").cloned());
    assert_eq!(stored, Some(pipette_js_json::Value::Bool(true)));
}

#[gpui_kit::test]
fn the_socket_follows_the_setting(cx: &mut TestAppContext) {
    let rig = start(cx, "");
    let socket = socket_path(rig.user_data());
    rig.connect(cx);
    assert!(!socket.exists());
    let set = |cx: &mut TestAppContext, on: bool| {
        cx.update(|cx| {
            let config = app_state(cx).config.clone();
            config.update(cx, |config, cx| {
                config.set("mcpEnabled", pipette_js_json::Value::Bool(on), cx);
            });
        });
    };

    set(cx, true);
    rig.wait(cx, "the socket", |_, _| socket.exists());
    let client = Client::ask(&rig, cx, "ping", json!({}));
    assert_eq!(client.reply(&rig, cx)["result"]["pong"], true);

    set(cx, false);
    rig.wait(cx, "the socket to go", |_, _| !socket.exists());
    assert!(!token_path(rig.user_data()).exists());
}

#[gpui_kit::test]
fn a_saved_snapshot_shows_in_the_list_and_a_pdf_is_exported(cx: &mut TestAppContext) {
    let rig = start(cx, ENABLED);
    rig.connect(cx);

    let client = Client::ask(&rig, cx, "save_snapshot", json!({ "label": "from mcp" }));
    assert_eq!(client.reply(&rig, cx)["result"]["saved"], true);
    rig.wait(cx, "the list", |_, cx| {
        cx.update(|cx| app_state(cx).layouts.read(cx).entries().iter().any(|entry| entry.label == "from mcp"))
    });

    let path = rig.user_data().join("exported.pdf");
    let client = Client::ask(&rig, cx, "export_keymap", json!({ "format": "pdf" }));
    rig.wait(cx, "the save dialog", |_, cx| cx.did_prompt_for_new_path());
    rig.save_as(cx, path.clone());
    let reply = client.reply(&rig, cx);
    assert_eq!(reply["result"]["saved"], true, "{reply}");
    let written = std::fs::read(path).unwrap();
    assert!(written.starts_with(b"%PDF-") && written.ends_with(b"%%EOF"));
}

#[gpui_kit::test]
fn an_export_is_written_where_the_save_dialog_says(cx: &mut TestAppContext) {
    let rig = start(cx, ENABLED);
    rig.connect(cx);
    let path = rig.user_data().join("exported.vil");

    let client = Client::ask(&rig, cx, "export_keymap", json!({ "format": "vil" }));
    rig.wait(cx, "the save dialog", |_, cx| cx.did_prompt_for_new_path());
    rig.save_as(cx, path.clone());

    let reply = client.reply(&rig, cx);
    assert_eq!(reply["result"]["saved"], true, "{reply}");
    assert!(std::fs::read_to_string(path).unwrap().contains("\"layout\""));
}

// The dialog holds a view drawn from its last frame, and is replayed while the
// approval is up: drawing the view from an older frame brought the app down.
#[gpui_kit::test]
fn a_change_approved_over_an_edited_entry_keeps_the_window_and_the_input(cx: &mut TestAppContext) {
    let rig = start(cx, ENABLED);
    rig.connect(cx);
    rig.click(cx, "picker-tab-tapDance");
    rig.click(cx, "td-tile-0");
    rig.click(cx, "td-tapping-term");
    rig.press(cx, "ctrl-a");
    rig.type_text(cx, "250");

    let entry = json!({ "index": 0, "on_tap": "KC_B", "on_hold": "KC_LCTRL", "on_double_tap": "KC_NO",
        "on_tap_hold": "KC_NO", "tapping_term": 200 });
    let client = Client::ask(&rig, cx, "set_tap_dance", entry);
    wait_asking(&rig, cx);
    rig.click(cx, "mcp-approval-approve");

    let reply = client.reply(&rig, cx);
    assert_eq!(reply["ok"], true, "{reply}");
    gone(&rig, cx);
    assert_eq!(rig.find(cx, "td-tapping-term").value(), Some("250"));
}
