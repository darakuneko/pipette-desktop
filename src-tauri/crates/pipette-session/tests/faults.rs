// SPDX-License-Identifier: GPL-2.0-or-later
// A keyboard that is silent, dead, left in an unlock sequence or one of two
// alike, on the wire behind the real HID service.

#![allow(clippy::unwrap_used)]

mod common;

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::wire::Wired;
use common::*;
use pipette_js_json::{Object, Value, parse};
use pipette_session::*;

const START: &[u8] = &[0xfe, 0x06];
const POLL: &[u8] = &[0xfe, 0x07];
const LOCK: &[u8] = &[0xfe, 0x08];
const MATRIX: &[u8] = &[0x02, 0x03];
const SET_KEYCODE: &[u8] = &[0x05];
/// The time one request to a silent keyboard takes with all its retries.
const SILENT_REQUEST_MS: u64 = 19_500;

fn key(row: u8, col: u8) -> Slot {
    Slot::Key { row, col }
}

fn unlocked(count: usize) -> Wired {
    let h = Wired::new(count);
    for plug in &h.plugs {
        plug.set_state(true, false);
    }
    h
}

fn recording() -> Wired {
    let h = unlocked(1);
    h.files.put(
        UID,
        r#"{"_rev":1,"keyboardLayout":"qwerty","autoAdvance":true,"layerNames":[],"typingRecordEnabled":true}"#,
    );
    h
}

fn not_responding(h: &Wired) -> Arc<AtomicBool> {
    let seen = Arc::new(AtomicBool::new(false));
    let out = seen.clone();
    h.session.subscribe(move |s| {
        seen.fetch_or(s.not_responding, Ordering::SeqCst);
    });
    out
}

// --- a silent keyboard ---

#[test]
fn a_silent_keyboard_is_shown_as_not_responding_and_kept() {
    let mut h = unlocked(1);
    h.connect();
    let seen = not_responding(&h);
    h.plugs[0].silent.store(true, Ordering::SeqCst);
    let ticket = h.on().set_keycode(1, key(0, 3), KC_D, None);
    let (result, took) = h.time(ticket);
    assert!(matches!(result, Err(EditError::Device(_))), "{result:?}");
    assert_eq!(took, SILENT_REQUEST_MS);
    assert!(seen.load(Ordering::SeqCst));
    assert!(!h.snap().not_responding);
    h.advance(120_000);
    assert_eq!(h.snap().connection.mode(), Some(Mode::Device));
    h.plugs[0].silent.store(false, Ordering::SeqCst);
    let ticket = h.on().set_keycode(1, key(0, 3), KC_D, None);
    assert_eq!(h.answer(ticket), Ok(()));
}

/// vial-qmk serves no raw HID while it runs a macro with delays.
#[test]
fn a_keyboard_busy_with_a_macro_keeps_recording_and_history() {
    let mut h = recording();
    h.connect();
    let ticket = h.on().set_keycode(1, key(0, 3), KC_D, None);
    assert_eq!(h.answer(ticket), Ok(()));
    h.advance(3_000);
    assert!(h.snap().recording.recording);
    h.plugs[0].silent.store(true, Ordering::SeqCst);
    h.plugs[0].clear_log();
    h.advance(60_000);
    // Asked less and less often while it says nothing.
    let asked = h.plugs[0].log().len();
    assert!(asked <= 60, "{asked}");
    let snap = h.snap();
    assert_eq!(snap.connection.mode(), Some(Mode::Device));
    assert!(snap.recording.recording && snap.history.undo.is_some());

    h.plugs[0].silent.store(false, Ordering::SeqCst);
    h.advance(10_000);
    h.plugs[0].clear_log();
    h.advance(200);
    assert!(h.plugs[0].sent(MATRIX).len() >= 5, "recording goes on");
}

#[test]
fn a_disconnect_cuts_the_retries_and_fails_the_writes_behind() {
    let mut h = unlocked(1);
    h.connect();
    let snapshot = h.snap();
    h.plugs[0].clear_log();
    h.plugs[0].silent.store(true, Ordering::SeqCst);
    // Asked for while the first write is being retried.
    let asked: Arc<Mutex<Option<Ticket<EditResult>>>> = Arc::default();
    let (session, out) = (h.session.clone(), asked.clone());
    let mut reads = 0;
    h.plugs[0].on_timeout(move || {
        reads += 1;
        if reads == 3 {
            *out.lock().unwrap() = Some(session.on(&snapshot).disconnect());
        }
    });
    let writes: Vec<_> = (0..5).map(|col| h.on().set_keycode(1, key(1, col), KC_A, None)).collect();
    let start = h.clock.now_ms();
    h.run();
    let took = h.clock.now_ms() - start;
    assert!(took <= 3_000, "{took}");
    for (i, mut ticket) in writes.into_iter().enumerate() {
        let result = ticket.try_take().unwrap().unwrap();
        assert!(
            matches!((i, &result), (0, Err(EditError::Device(_))) | (_, Err(EditError::NotConnected))),
            "{i} {result:?}"
        );
    }
    let mut disconnect = asked.lock().unwrap().take().unwrap();
    assert_eq!(disconnect.try_take(), Some(Ok(Ok(()))));
    // Only the first write and the lock on the way out reached the keyboard.
    assert_eq!(h.plugs[0].sent(SET_KEYCODE).len(), 3);
    assert_eq!(h.plugs[0].sent(LOCK).len(), 1);
    assert_eq!(h.snap().connection, Connection::Disconnected);
}

#[test]
fn a_quit_does_not_wait_out_a_silent_keyboard() {
    let mut h = unlocked(1);
    h.connect();
    h.plugs[0].silent.store(true, Ordering::SeqCst);
    let writes: Vec<_> = (0..5).map(|col| h.on().set_keycode(1, key(1, col), KC_A, None)).collect();
    let quit = h.session.shutdown();
    let start = h.clock.now_ms();
    h.run();
    assert!(h.clock.now_ms() - start <= 1_000);
    assert_eq!(quit.wait(), Ok(()));
    for ticket in writes {
        assert!(ticket.wait().unwrap().is_err());
    }
}

#[test]
fn a_settings_patch_does_not_wait_for_the_keyboard() {
    let mut h = unlocked(1);
    h.connect();
    h.plugs[0].silent.store(true, Ordering::SeqCst);
    let mut write = h.on().set_keycode(1, key(0, 3), KC_D, None);
    let mut patch = Object::new();
    patch.insert("autoAdvance", Value::Bool(false));
    // Nothing of the owner runs: the patch is shown and written all the same.
    let patched = h.session.patch_settings(UID, patch);
    assert!(!h.snap().settings.as_ref().unwrap().prefs.auto_advance);
    assert_eq!(patched.wait(), Ok(Ok(())));
    assert!(write.try_take().is_none());
}

#[test]
fn a_matrix_poll_is_sent_once() {
    let mut h = recording();
    h.connect();
    h.advance(100);
    h.plugs[0].silent.store(true, Ordering::SeqCst);
    h.plugs[0].clear_log();
    let start = h.clock.now_ms();
    h.advance(20);
    // One wait for the answer, not the retries of a write.
    assert!(h.clock.now_ms() - start <= 520);
    assert_eq!(h.plugs[0].sent(MATRIX).len(), 1);
    h.advance(5_000);
    assert_eq!(h.snap().connection.mode(), Some(Mode::Device));
}

#[test]
fn a_prompt_of_a_silent_keyboard_is_closed_and_the_keyboard_kept() {
    let mut h = Wired::new(1);
    h.connect();
    h.on().request_unlock(false);
    h.run();
    h.plugs[0].silent.store(true, Ordering::SeqCst);
    h.advance(5_000);
    assert!(h.snap().unlock.is_none());
    assert_eq!(h.snap().connection.mode(), Some(Mode::Device));
}

#[test]
fn a_dead_handle_at_the_same_path_is_opened_again() {
    for h in [unlocked(1), recording()] {
        let mut h = h;
        h.connect();
        let ticket = h.on().set_keycode(1, key(0, 3), KC_D, None);
        assert_eq!(h.answer(ticket), Ok(()));
        h.advance(3_000);
        let recorded = h.snap().recording.recording;
        h.plugs[0].dead.store(true, Ordering::SeqCst);
        h.advance(8_000);
        let snap = h.snap();
        assert_eq!(snap.connection.mode(), Some(Mode::Device));
        assert_eq!(snap.recording.recording, recorded);
        assert!(snap.history.undo.is_some());
        let ticket = h.on().set_keycode(1, key(0, 4), KC_D, None);
        assert_eq!(h.answer(ticket), Ok(()));
    }
}

#[test]
fn a_path_that_cannot_be_opened_for_a_while_keeps_the_keyboard() {
    let mut h = recording();
    h.connect();
    h.advance(3_000);
    h.plugs[0].refuses.store(true, Ordering::SeqCst);
    h.plugs[0].dead.store(true, Ordering::SeqCst);
    h.advance(20_000);
    assert_eq!(h.snap().connection.mode(), Some(Mode::Device));
    let ticket = h.on().set_keycode(1, key(0, 3), KC_D, None);
    assert!(h.answer(ticket).is_err());
    h.plugs[0].refuses.store(false, Ordering::SeqCst);
    h.advance(20_000);
    assert!(h.snap().recording.recording);
    let ticket = h.on().set_keycode(1, key(0, 3), KC_D, None);
    assert_eq!(h.answer(ticket), Ok(()));
    // Once it has gone from the list it is left.
    h.plugs[0].listed.store(false, Ordering::SeqCst);
    h.advance(2_000);
    assert_eq!(h.snap().connection, Connection::Disconnected);
}

#[test]
fn another_keyboard_at_the_path_of_a_dead_handle_is_not_taken_for_this_one() {
    let mut h = unlocked(1);
    h.connect();
    h.advance(3_000);
    h.plugs[0].replaced.store(true, Ordering::SeqCst);
    h.plugs[0].dead.store(true, Ordering::SeqCst);
    h.advance(8_000);
    assert_eq!(h.snap().connection, Connection::Disconnected);
}

// --- a keyboard left in an unlock sequence ---

#[test]
fn a_reconnect_finishes_the_sequence_first_and_then_reads() {
    let mut h = Wired::new(1);
    h.connect();
    h.on().request_unlock(false);
    h.run();
    h.disconnect();
    assert_eq!(h.plugs[0].state(), (false, true));

    h.plugs[0].clear_log();
    let device = h.snap().devices[0].clone();
    let mut ticket = h.session.connect(device);
    h.run();
    let snap = h.snap();
    assert!(matches!(snap.connection, Connection::Connecting { stage: ConnectStage::Unlocking, .. }));
    let prompt = snap.unlock.clone().unwrap();
    assert_eq!(prompt.keys, [(0, 0), (0, 1)]);
    assert!(prompt.layout.as_ref().is_some_and(|l| !l.keys.is_empty()));
    assert!(snap.keyboard.is_none() && ticket.try_take().is_none());
    // Nothing the keyboard would ignore was sent, and no new sequence.
    assert!(h.plugs[0].sent(&[0x01]).is_empty() && h.plugs[0].sent(START).is_empty());
    // The prompt of a connect is left by disconnecting only.
    h.on().cancel_unlock();
    h.run();
    assert!(h.snap().unlock.is_some());

    h.finish_unlock(0);
    assert_eq!(ticket.try_take(), Some(Ok(Ok(()))));
    let keyboard = h.keyboard();
    assert!(keyboard.unlocked());
    assert_eq!((keyboard.layers(), keyboard.data.keymap.len()), (4, 280));
    assert!(keyboard.data.macro_count > 0 && keyboard.connection_warning.is_none());
}

#[test]
fn a_disconnect_during_that_prompt_leaves_it_for_the_next_connect() {
    let mut h = Wired::new(1);
    h.plugs[0].set_state(false, true);
    let device = h.snap().devices[0].clone();
    let mut ticket = h.session.connect(device);
    h.run();
    h.disconnect();
    assert_eq!(ticket.try_take(), Some(Ok(Err(ConnectionError::Cancelled))));
    assert!(h.snap().unlock.is_none());
    let device = h.snap().devices[0].clone();
    let mut ticket = h.session.connect(device);
    h.run();
    h.finish_unlock(0);
    assert_eq!(ticket.try_take(), Some(Ok(Ok(()))));
}

#[test]
fn a_quit_in_the_sequence_is_recovered_at_the_next_launch() {
    let mut h = Wired::new(1);
    h.files.put(
        UID,
        r#"{"_rev":1,"keyboardLayout":"qwerty","autoAdvance":true,"layerNames":[],"typingRecordEnabled":true}"#,
    );
    h.app.put("restoreLastSession", Value::Bool(true));
    h.connect();
    assert!(h.snap().unlock.is_some());
    h.relaunch();
    h.advance(1_000);
    assert!(h.snap().unlock.is_some() && h.snap().keyboard.is_none());
    h.finish_unlock(0);
    assert_eq!(h.snap().connection.mode(), Some(Mode::Device));
    assert_eq!(h.keyboard().layers(), 4);
}

#[test]
fn a_poll_ends_the_sequence_only_once_the_keyboard_has_left_it() {
    let mut h = Wired::new(1);
    // Unlocked, but told to start a sequence: it ignores all but a few
    // commands until that is finished.
    h.plugs[0].set_state(true, true);
    let device = h.snap().devices[0].clone();
    let mut ticket = h.session.connect(device);
    h.advance(1_000);
    assert!(!h.plugs[0].sent(POLL).is_empty());
    assert!(h.snap().unlock.is_some() && ticket.try_take().is_none());
    h.finish_unlock(0);
    assert_eq!(ticket.try_take(), Some(Ok(Ok(()))));
    assert_eq!(h.plugs[0].state(), (true, false));
}

// --- two keyboards of one model ---

#[test]
fn the_keyboard_chosen_is_the_one_opened_written_and_restored() {
    let mut h = unlocked(2);
    h.connect_to(1);
    assert_eq!(h.snap().connection.device(), Some(&h.snap().devices[1]));
    let ticket = h.on().set_keycode(1, key(0, 3), KC_D, None);
    assert_eq!(h.answer(ticket), Ok(()));
    assert_eq!((h.plugs[0].key(1, 0, 3) == KC_D, h.plugs[1].key(1, 0, 3)), (false, KC_D));
    assert!(h.plugs[0].log().is_empty());

    h.app.put("restoreLastSession", Value::Bool(true));
    h.relaunch();
    h.advance(1_000);
    assert_eq!(h.snap().connection.device(), Some(&h.snap().devices[1]));

    // With the path gone and two alike left to choose from, none is opened.
    h.app.put("lastDevice", parse(r#"{"vendorId":9,"productId":9,"path":"/dev/hidraw9"}"#).unwrap());
    h.relaunch();
    h.advance(11_000);
    assert_eq!(h.snap().connection, Connection::Disconnected);
}

#[test]
fn of_two_alike_the_one_in_the_remembered_port_is_restored() {
    let mut h = unlocked(2);
    h.plugs[0].set_place("usb-1/input1");
    h.plugs[1].set_place("usb-2/input1");
    h.connect_to(1);
    let stored = h.app.value("lastDevice").unwrap();
    assert_eq!(stored.as_object().unwrap().get("place"), Some(&Value::from("usb-2/input1")));

    // The next start numbers the nodes the other way round.
    h.plugs[0].set_place("usb-2/input1");
    h.plugs[1].set_place("usb-1/input1");
    h.app.put("restoreLastSession", Value::Bool(true));
    h.relaunch();
    h.advance(1_000);
    assert_eq!(h.snap().connection.device(), Some(&h.snap().devices[0]));
}

#[test]
fn a_chosen_keyboard_that_has_gone_is_not_replaced_by_its_twin() {
    let mut h = unlocked(2);
    let second = h.snap().devices[1].clone();
    h.plugs[1].listed.store(false, Ordering::SeqCst);
    let ticket = h.session.connect(second);
    assert_eq!(h.answer(ticket), Err(ConnectionError::DeviceOpenFailed));
    assert!(h.plugs[0].log().is_empty());
}

// --- the session itself ---

#[test]
fn a_panicking_subscriber_or_command_leaves_the_session_running() {
    let h = unlocked(1);
    let clock = Arc::new(SystemClock::default());
    let mut deps = h.deps();
    deps.clock = clock;
    let session = spawn(deps).unwrap();
    session.flushed().wait().unwrap();
    let device = loop {
        if let Some(d) = session.snapshot().devices.first().cloned() {
            break d;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    session.connect(device).wait().unwrap().unwrap();
    session.subscribe(|_| panic!("a bug of the view"));
    let on = session.snapshot();
    let ticket = session.on(&on).set_keycode(1, key(0, 3), KC_D, None);
    assert_eq!(ticket.wait(), Ok(Ok(())));
    assert_eq!(session.flushed().wait(), Ok(()));
    // A task of the file queue that panics closes its ticket.
    let failed = session.store_write::<()>(UID.into(), || panic!("a bug of a write"));
    assert_eq!(failed.wait(), Err(Closed));
    assert_eq!(session.flushed().wait(), Ok(()));
}

#[test]
fn a_quit_does_not_wait_for_a_write_that_waits_for_the_session() {
    let h = unlocked(1);
    let mut deps = h.deps();
    deps.clock = Arc::new(SystemClock::default());
    let session = spawn(deps).unwrap();
    session.flushed().wait().unwrap();
    let writes = Arc::new(AtomicUsize::new(0));
    let (inner, count) = (session.clone(), writes.clone());
    let write = session.store_write(UID.into(), move || {
        std::thread::sleep(Duration::from_millis(100));
        // Sent while the quit waits for this write.
        let answer = inner.flushed().wait();
        count.fetch_add(1, Ordering::SeqCst);
        answer
    });
    let quit = session.shutdown();
    let started = Instant::now();
    assert_eq!(quit.wait(), Ok(()));
    assert!(started.elapsed() < Duration::from_secs(5));
    assert_eq!(write.wait(), Ok(Err(Closed)));
    assert_eq!(writes.load(Ordering::SeqCst), 1);
}
