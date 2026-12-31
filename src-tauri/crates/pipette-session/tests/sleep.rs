// SPDX-License-Identifier: GPL-2.0-or-later
// The computer sleeping for hours: the monotonic clock has jumped when the
// session runs next.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use pipette_js_json::{Value, stringify};
use pipette_session::*;

const HOURS: u64 = 8 * 60 * 60 * 1000;
const MATRIX: &[u8] = &[0x02, 0x03];
const LOCK: &[u8] = &[0xfe, 0x08];
const POLL: &[u8] = &[0xfe, 0x07];

fn wake(h: &mut Harness) {
    h.clock.advance(HOURS);
    h.run();
}

fn assert_connected(h: &Harness) {
    assert_eq!(h.snap().connection.mode(), Some(Mode::Device));
}

#[test]
fn waking_runs_each_poll_once_and_keeps_the_keyboard() {
    type Watch = fn(&mut Harness);
    let watches: [(&str, Watch); 3] =
        [("idle", |_| ()), ("tester", |h| h.on().set_matrix_tester(true)), ("recording", |h| h.record(true))];
    for (name, watch) in watches {
        let mut h = Harness::connected();
        h.unlock();
        watch(&mut h);
        h.advance(2_000);
        h.rig.clear_log();
        wake(&mut h);
        assert_connected(&h);
        // One poll of the matrix or one status ping, and the auto lock where
        // nothing holds it off.
        let sent = h.rig.log().len();
        assert!(sent <= 2, "{name}: {sent}");
        assert!(h.rig.sent(MATRIX).len() <= 1, "{name}");
        h.advance(5_000);
        assert_connected(&h);
    }
}

#[test]
fn a_keyboard_left_unlocked_is_locked_once_on_waking() {
    let mut h = Harness::connected();
    h.unlock();
    h.rig.clear_log();
    wake(&mut h);
    h.advance(60_000);
    assert_eq!(h.rig.sent(LOCK).len(), 1);
    assert!(!h.keyboard().unlocked());
    assert_connected(&h);
}

#[test]
fn an_unlock_prompt_goes_on_after_a_sleep() {
    let mut h = Harness::connected();
    h.on().request_unlock(false);
    h.run();
    h.rig.clear_log();
    wake(&mut h);
    assert_eq!(h.rig.sent(POLL).len(), 1);
    assert!(h.snap().unlock.is_some());
    h.finish_unlock();
    assert_connected(&h);
}

#[test]
fn the_last_keyboard_is_still_looked_for_after_a_sleep_at_launch() {
    let setup = Setup::default();
    let last = stringify(&LastDevice::of(&setup.rig.virtual_keyboard(), None).to_value());
    setup.app.put("restoreLastSession", Value::Bool(true));
    setup.app.put("lastDevice", pipette_js_json::parse(&last).unwrap());
    setup.rig.unplug();
    let mut h = setup.start();
    h.advance(3_000);
    wake(&mut h);
    h.advance(2_000);
    h.rig.plug();
    h.advance(1_000);
    assert_connected(&h);
}
