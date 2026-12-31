// SPDX-License-Identifier: GPL-2.0-or-later
// A panic caught in the owner: the connection is dropped, everything that
// waits is answered, and the session goes on or finishes its quit.

#![allow(clippy::unwrap_used)]

mod common;

use std::sync::atomic::Ordering;

use common::*;
use pipette_session::*;

const LAYER_COUNT: u8 = 0x11;
const SET_KEYCODE: u8 = 0x05;

fn key(row: u8, col: u8) -> Slot {
    Slot::Key { row, col }
}

/// Panics on the first request of `command`.
fn panic_once(h: &Harness, command: u8) {
    let mut left = 1;
    h.rig.on_request(move |request| {
        if request[0] == command && left > 0 {
            left -= 1;
            panic!("a bug under the device");
        }
    });
}

fn assert_dropped(h: &Harness) {
    let snap = h.snap();
    assert_eq!(snap.connection, Connection::Disconnected);
    assert!(snap.keyboard.is_none() && snap.settings.is_none() && snap.unlock.is_none());
}

#[test]
fn a_panic_in_a_write_released_by_an_unlock_answers_the_rest_of_the_queue() {
    let mut h = Harness::connected();
    let boot = h.on().set_keycode(1, key(0, 0), QK_BOOT_V6, None);
    let mut behind = h.on().set_keycode(1, key(0, 1), KC_D, None);
    let mut lighting = h.on().set_lighting(LightingChange::VialRgbMode(1));
    h.run();
    panic_once(&h, SET_KEYCODE);
    h.hold_unlock_keys();
    h.advance(1_000);
    let mut boot = boot;
    assert_eq!(boot.try_take(), Some(Err(Closed)));
    assert_eq!(behind.try_take(), Some(Ok(Err(EditError::UnlockCancelled))));
    assert_eq!(lighting.try_take(), Some(Ok(Err(EditError::UnlockCancelled))));
    assert_dropped(&h);
    h.connect();
    assert_eq!(h.set_key(1, 0, 1, KC_D), Ok(()));
}

#[test]
fn a_panic_during_a_load_answers_the_connect() {
    let mut h = Harness::new();
    panic_once(&h, LAYER_COUNT);
    let device = h.rig.virtual_keyboard();
    let ticket = h.session.connect(device);
    assert_eq!(h.answer(ticket), Err(ConnectionError::DeviceLoadFailed));
    assert_dropped(&h);
    assert_eq!(h.snap().error, Some(ConnectionError::DeviceLoadFailed));
    h.connect();
}

#[test]
fn a_panic_during_a_load_after_an_unlock_answers_the_connect() {
    let mut h = Harness::connected();
    h.on().request_unlock(false);
    h.run();
    h.disconnect();
    let device = h.rig.virtual_keyboard();
    let mut ticket = h.session.connect(device);
    h.run();
    panic_once(&h, LAYER_COUNT);
    h.hold_unlock_keys();
    h.advance(1_000);
    assert_eq!(ticket.try_take(), Some(Ok(Err(ConnectionError::DeviceLoadFailed))));
    assert_dropped(&h);
    h.connect();
}

fn recording() -> Harness {
    let mut h = Harness::connected();
    h.unlock();
    h.record(true);
    h
}

#[test]
fn a_panic_in_a_teardown_step_does_not_stop_the_quit() {
    for broken in ["flush", "close"] {
        let mut h = recording();
        match broken {
            "flush" => h.recorder.panic_on_flush.store(true, Ordering::SeqCst),
            _ => h.rig.panic_on_close.store(true, Ordering::SeqCst),
        }
        let quit = h.session.shutdown();
        h.answer(quit);
        // Every other step was done, and nothing runs afterwards.
        assert!(!h.rig.controller().get_state().open, "{broken}");
        assert_dropped(&h);
        let mut late = h.session.flushed();
        h.run();
        assert_eq!(late.try_take(), Some(Err(Closed)), "{broken}");
    }
}

#[test]
fn a_panic_in_a_teardown_step_leaves_a_session_that_connects_again() {
    for broken in ["flush", "close"] {
        let mut h = recording();
        match broken {
            "flush" => h.recorder.panic_on_flush.store(true, Ordering::SeqCst),
            _ => h.rig.panic_on_close.store(true, Ordering::SeqCst),
        }
        let ticket = h.on().disconnect();
        assert_eq!(h.answer(ticket), Ok(()), "{broken}");
        assert_dropped(&h);
        h.recorder.panic_on_flush.store(false, Ordering::SeqCst);
        h.rig.panic_on_close.store(false, Ordering::SeqCst);
        h.connect();
    }
}
