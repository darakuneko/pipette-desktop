// SPDX-License-Identifier: GPL-2.0-or-later
// Connecting, disconnecting, losing a keyboard, the other modes, restoring
// the last keyboard and waiting for the cloud
// (useDeviceConnection*.test.ts, useDeviceLifecycle.test.ts,
// useSessionRestore.test.ts, useKeyboardReload.test.ts).

#![allow(clippy::unwrap_used)]

mod common;

use std::sync::{Arc, Mutex};

use common::*;
use pipette_js_json::{Value, parse};
use pipette_session::*;

fn ready() -> SyncReadiness {
    SyncReadiness { loading: false, auto_sync: true, authenticated: true, has_password: true }
}

fn stages(h: &Harness) -> Arc<Mutex<Vec<Connection>>> {
    let seen: Arc<Mutex<Vec<Connection>>> = Arc::default();
    let out = seen.clone();
    h.session.subscribe(move |s| {
        let mut seen = seen.lock().unwrap();
        if seen.last() != Some(&s.connection) {
            seen.push(s.connection.clone());
        }
    });
    out
}

fn settings_text(extra: &str) -> String {
    format!("{{\"_rev\":1,\"keyboardLayout\":\"qwerty\",\"autoAdvance\":true,\"layerNames\":[]{extra}}}")
}

#[test]
fn lists_devices_at_start_and_every_second_while_disconnected() {
    let mut h = Harness::new();
    assert_eq!(h.snap().devices.len(), 1);
    assert_eq!(h.snap().connection, Connection::Disconnected);
    let revision = h.snap().revision;
    let list = h.snap().devices.clone();
    h.advance(3_000);
    // An unchanged list publishes nothing and stays the same object.
    assert_eq!(h.snap().revision, revision);
    assert!(Arc::ptr_eq(&list, &h.snap().devices));
    h.rig.unplug();
    h.advance(999);
    assert_eq!(h.snap().devices.len(), 1);
    h.advance(1);
    assert!(h.snap().devices.is_empty());
}

#[test]
fn lists_devices_while_connected_only_when_the_list_is_shown() {
    let mut h = Harness::connected();
    h.rig.other_keyboard();
    h.advance(3_000);
    assert_eq!(h.snap().devices.len(), 1);
    h.session.set_device_list_active(true);
    h.advance(1_000);
    assert_eq!(h.snap().devices.len(), 2);
}

#[test]
fn a_device_list_that_cannot_be_read_is_reported_at_start_only() {
    let setup = Setup::default();
    setup.rig.fail_lists(1);
    let mut h = setup.start();
    h.run();
    assert_eq!(h.snap().error, Some(ConnectionError::DeviceListFailed));
    h.session.clear_error();
    h.rig.fail_lists(2);
    h.advance(3_000);
    assert_eq!(h.snap().error, None);
    assert_eq!(h.snap().devices.len(), 1);
}

#[test]
fn the_next_connect_clears_the_error() {
    let mut h = Harness::new();
    h.rig.fail(&[0xfe, 0x01], 0, 1);
    let ticket = h.session.connect(h.rig.virtual_keyboard());
    assert!(h.answer(ticket).is_err());
    h.connect();
    assert_eq!(h.snap().error, None);
}

#[test]
fn a_disconnect_is_shown_while_it_runs() {
    let mut h = Harness::connected();
    let seen = stages(&h);
    h.disconnect();
    let seen = seen.lock().unwrap();
    assert!(matches!(seen[0], Connection::Disconnecting { .. }), "{seen:?}");
    assert_eq!(seen.last(), Some(&Connection::Disconnected));
}

#[test]
fn connecting_reports_the_stages_and_reads_the_whole_keyboard() {
    let mut h = Harness::new();
    let seen = stages(&h);
    h.connect();
    let stages: Vec<_> = seen
        .lock()
        .unwrap()
        .iter()
        .filter_map(|c| match c {
            Connection::Connecting { stage, .. } => Some(*stage),
            _ => None,
        })
        .collect();
    use pipette_vial::LoadPhase::*;
    let loading = |p| ConnectStage::Loading(p);
    assert_eq!(
        stages,
        [
            ConnectStage::Opening,
            loading(Protocol),
            loading(Definition),
            loading(Keymap),
            loading(Macros),
            loading(DynamicEntries),
            loading(Settings),
        ]
    );
    let snap = h.snap();
    assert_eq!(snap.connection.mode(), Some(Mode::Device));
    let keyboard = h.keyboard();
    assert_eq!(keyboard.uid(), UID);
    assert_eq!((keyboard.layers(), keyboard.rows(), keyboard.cols()), (4, 5, 14));
    assert!(!keyboard.unlocked());
    assert!(keyboard.unlock_status_known());
    assert_eq!(snap.settings.as_ref().unwrap().uid, UID);
    // Without a file only the directory is made.
    assert!(h.files.has_dir(UID));
    assert!(h.files.writes().is_empty());
    assert!(h.files.name(UID).is_some());
    assert!(h.app.value("lastDevice").is_some());
}

#[test]
fn a_failed_open_is_reported_and_a_refresh_keeps_the_message() {
    let mut h = Harness::new();
    let device = h.rig.virtual_keyboard();
    h.rig.unplug();
    let ticket = h.session.connect(device);
    assert_eq!(h.answer(ticket), Err(ConnectionError::DeviceOpenFailed));
    assert_eq!(h.snap().error, Some(ConnectionError::DeviceOpenFailed));
    h.rig.plug();
    h.session.refresh_devices();
    h.advance(2_000);
    assert_eq!(h.snap().error, Some(ConnectionError::DeviceOpenFailed));
    h.session.clear_error();
    h.run();
    assert_eq!(h.snap().error, None);
}

#[test]
fn a_keyboard_without_a_definition_is_not_vial_compatible_and_stays_remembered() {
    let mut h = Harness::connected();
    h.disconnect();
    h.app.put("lastDevice", parse("{\"vendorId\":1,\"productId\":2}").unwrap());
    // CMD_VIAL_GET_SIZE
    h.rig.fail(&[0xfe, 0x01], 0, 1);
    let device = h.rig.virtual_keyboard();
    let ticket = h.session.connect(device);
    assert_eq!(h.answer(ticket), Err(ConnectionError::NotVialCompatible));
    let snap = h.snap();
    assert_eq!(snap.connection, Connection::Disconnected);
    assert_eq!(snap.error, Some(ConnectionError::NotVialCompatible));
    assert!(snap.keyboard.is_none() && snap.settings.is_none());
    assert_ne!(h.app.value("lastDevice"), Some(Value::Null));
}

#[test]
fn a_failure_after_the_definition_is_a_load_failure() {
    for prefix in [&[0x11u8][..], &[0x0e], &[0x12], &[0xfe, 0x0d]] {
        let mut h = Harness::new();
        h.rig.fail(prefix, 0, usize::MAX);
        let device = h.rig.virtual_keyboard();
        let ticket = h.session.connect(device);
        assert_eq!(h.answer(ticket), Err(ConnectionError::DeviceLoadFailed), "{prefix:?}");
    }
}

#[test]
fn an_unreadable_unlock_status_is_a_warning_and_asks_for_nothing() {
    let mut h = Harness::new();
    // CMD_VIAL_GET_UNLOCK_STATUS, before and at the end of the load.
    h.rig.fail(&[0xfe, 0x05], 0, 2);
    h.files.put(UID, &settings_text(",\"typingRecordEnabled\":true"));
    h.connect();
    let keyboard = h.keyboard();
    assert!(!keyboard.unlock_status_known());
    assert_eq!(keyboard.connection_warning, Some(pipette_vial::ConnectionWarning::PartialLoad));
    assert!(h.snap().unlock.is_none());
}

#[test]
fn unplugging_at_every_step_of_a_load_ends_disconnected() {
    let mut full = Harness::new();
    full.rig.clear_log();
    full.connect();
    let exchanges = full.rig.log().len();
    assert!(exchanges > 100, "{exchanges}");

    let mut partly_loaded = 0;
    for step in 0..exchanges {
        let mut h = Harness::new();
        h.rig.unplug_after(step);
        let device = h.rig.virtual_keyboard();
        let ticket = h.session.connect(device);
        match h.answer(ticket) {
            Err(error) => assert!(
                matches!(error, ConnectionError::NotVialCompatible | ConnectionError::DeviceLoadFailed),
                "step {step}: {error:?}"
            ),
            // The last reads only warn; the connection check finds out.
            Ok(()) => {
                partly_loaded += 1;
                assert!(h.keyboard().connection_warning.is_some(), "step {step}");
            }
        }
        h.advance(1_000);
        let snap = h.snap();
        assert_eq!(snap.connection, Connection::Disconnected, "step {step}");
        assert!(snap.keyboard.is_none() && snap.settings.is_none(), "step {step}");
        assert!(snap.unlock.is_none(), "step {step}");
        // The keyboard loads whole once it is back.
        h.rig.plug();
        h.connect();
        assert_eq!(h.keyboard().layers(), 4);
    }
    assert!(partly_loaded > 0 && partly_loaded < exchanges / 2);
}

#[test]
fn a_disconnect_locks_closes_and_forgets() {
    let mut h = Harness::connected();
    h.unlock();
    h.disconnect();
    assert!(!h.rig.controller().get_state().unlocked);
    assert!(!h.rig.controller().get_state().open);
    let snap = h.snap();
    assert_eq!(snap.connection, Connection::Disconnected);
    assert!(snap.keyboard.is_none());
    assert_eq!(snap.history, HistoryView::default());
    assert_eq!(h.app.value("lastDevice"), Some(Value::Null));
}

#[test]
fn a_lost_keyboard_is_dropped_and_stays_remembered() {
    let mut h = Harness::connected();
    h.rig.unplug();
    h.advance(1_000);
    let snap = h.snap();
    assert_eq!(snap.connection, Connection::Disconnected);
    assert_eq!(snap.error, None);
    assert!(snap.keyboard.is_none());
    assert_ne!(h.app.value("lastDevice"), Some(Value::Null));
}

#[test]
fn reconnecting_the_same_keyboard_and_another_one() {
    let mut h = Harness::connected();
    h.unlock();
    h.set_key(0, 1, 1, KC_B).unwrap();
    h.disconnect();
    h.connect();
    assert_eq!(h.keyboard().uid(), UID);
    assert_eq!(h.key(0, 1, 1), i64::from(KC_B));
    assert_eq!(h.snap().history.undo, None);
    // The same device is saved once per new value.
    h.disconnect();
    h.connect();
    let saved = h.app.sets_of("lastDevice").len();
    h.rig.unplug();
    h.advance(1_000);
    h.rig.plug();
    h.connect();
    assert_eq!(h.app.sets_of("lastDevice").len(), saved);

    h.disconnect();
    h.files.put(OTHER_UID, &settings_text(",\"autoAdvance\":false"));
    let other = h.rig.other_keyboard();
    let ticket = h.session.connect(other);
    assert_eq!(h.answer(ticket), Ok(()));
    assert_eq!(h.keyboard().uid(), OTHER_UID);
    let settings = h.snap().settings.clone().unwrap();
    assert_eq!(settings.uid, OTHER_UID);
    assert!(!settings.prefs.auto_advance);
}

#[test]
fn a_second_connect_is_refused_while_a_keyboard_is_open() {
    let mut h = Harness::connected();
    let device = h.rig.virtual_keyboard();
    let ticket = h.session.connect(device);
    assert_eq!(h.answer(ticket), Err(ConnectionError::Busy));
    let ticket = h.session.open_dummy("{}".into());
    assert_eq!(h.answer(ticket), Err(ConnectionError::Busy));
    assert_eq!(h.snap().connection.mode(), Some(Mode::Device));
}

// --- cloud sync around a connection ---

fn syncing_harness() -> Harness {
    let mut h = Harness::new();
    h.session.set_sync_readiness(ready());
    h.run();
    h
}

#[test]
fn waits_for_the_download_and_the_packs_before_applying_settings() {
    let mut h = syncing_harness();
    let device = h.rig.virtual_keyboard();
    let mut ticket = h.session.connect(device);
    h.run();
    assert_eq!(h.cloud.asked(), [DownloadScope::FavoritesAndKeyboard(UID.into())]);
    assert!(matches!(h.snap().connection, Connection::Connecting { stage: ConnectStage::Syncing, .. }));
    assert!(h.snap().settings.is_none() && ticket.try_take().is_none());
    // The cloud copy lands, then the pass ends.
    h.files.put(UID, &settings_text(",\"layerNames\":[\"Cloud\"]"));
    h.cloud.finish(SyncOutcome::Completed);
    h.run();
    assert!(matches!(h.snap().connection, Connection::Connecting { stage: ConnectStage::PullingPacks, .. }));
    assert_eq!(h.cloud.asked()[1], DownloadScope::Packs);
    h.cloud.finish(SyncOutcome::Completed);
    h.run();
    assert_eq!(ticket.try_take(), Some(Ok(Ok(()))));
    assert_eq!(h.keyboard().layer_names()[0], "Cloud");
    assert_eq!(h.app.value("packsPulledOnce"), Some(Value::Bool(true)));
    // One download per connection.
    h.advance(3_000);
    assert_eq!(h.cloud.asked().len(), 2);
}

#[test]
fn a_failed_download_still_applies_settings_and_a_pack_pull_that_is_not_complete_is_retried() {
    for outcome in [SyncOutcome::Skipped, SyncOutcome::Partial, SyncOutcome::Failed] {
        let mut h = syncing_harness();
        let device = h.rig.virtual_keyboard();
        let mut ticket = h.session.connect(device);
        h.run();
        h.cloud.finish(SyncOutcome::Failed);
        h.run();
        h.cloud.finish(outcome);
        h.run();
        assert_eq!(ticket.try_take(), Some(Ok(Ok(()))), "{outcome:?}");
        assert!(h.snap().settings.is_some());
        assert_ne!(h.app.value("packsPulledOnce"), Some(Value::Bool(true)), "{outcome:?}");
    }
}

#[test]
fn a_dropped_download_counts_as_failed_and_packs_already_pulled_are_not_asked() {
    let mut h = syncing_harness();
    h.app.put("packsPulledOnce", Value::Bool(true));
    let device = h.rig.virtual_keyboard();
    let mut ticket = h.session.connect(device);
    h.run();
    h.cloud.abandon();
    h.run();
    assert_eq!(ticket.try_take(), Some(Ok(Ok(()))));
    assert_eq!(h.cloud.asked().len(), 1);
}

/// A file on Drive that cannot be taken stays so: the files are asked for a
/// few times, and then left to the polling.
#[test]
fn a_download_that_stays_partial_is_not_asked_for_without_end() {
    let mut h = syncing_harness();
    h.app.put("packsPulledOnce", Value::Bool(true));
    let device = h.rig.virtual_keyboard();
    let _ticket = h.session.connect(device);
    h.run();
    let mut finished = 0;
    for _ in 0..1_000 {
        if h.cloud.asked().len() > finished {
            finished += 1;
            h.cloud.finish(SyncOutcome::Partial);
        }
        h.run();
        h.advance(60_000);
    }
    assert_eq!(h.cloud.asked().len(), 3);
}

/// Until one download of the keyboard's files has ended whole, another is
/// asked for, less and less often.
#[test]
fn a_keyboard_download_that_did_not_complete_is_asked_again_later() {
    for outcome in [SyncOutcome::Skipped, SyncOutcome::Partial, SyncOutcome::Failed] {
        let mut h = syncing_harness();
        h.app.put("packsPulledOnce", Value::Bool(true));
        let device = h.rig.virtual_keyboard();
        let _ticket = h.session.connect(device);
        h.run();
        h.cloud.finish(outcome);
        h.run();
        h.advance(4_000);
        assert_eq!(h.cloud.asked().len(), 1, "{outcome:?}");
        h.advance(1_000);
        assert_eq!(h.cloud.asked().len(), 2, "{outcome:?}");
        assert_eq!(h.cloud.asked()[1], DownloadScope::FavoritesAndKeyboard(UID.into()));
        h.cloud.finish(outcome);
        h.run();
        h.advance(9_000);
        assert_eq!(h.cloud.asked().len(), 2, "{outcome:?}");
        h.advance(1_000);
        assert_eq!(h.cloud.asked().len(), 3, "{outcome:?}");
        h.cloud.finish(SyncOutcome::Completed);
        h.run();
        h.advance(600_000);
        assert_eq!(h.cloud.asked().len(), 3, "{outcome:?}");
    }
}

#[test]
fn nothing_is_downloaded_until_sync_is_ready() {
    for readiness in [
        SyncReadiness { auto_sync: false, ..ready() },
        SyncReadiness { authenticated: false, ..ready() },
        SyncReadiness { has_password: false, ..ready() },
        SyncReadiness { loading: true, ..ready() },
    ] {
        let mut h = Harness::new();
        h.session.set_sync_readiness(readiness);
        h.connect();
        assert!(h.cloud.asked().is_empty(), "{readiness:?}");
    }
}

#[test]
fn sync_becoming_ready_while_connected_downloads_once() {
    let mut h = Harness::connected();
    h.session.set_sync_readiness(ready());
    h.run();
    assert_eq!(h.cloud.asked(), [DownloadScope::FavoritesAndKeyboard(UID.into())]);
    assert!(h.snap().syncing);
    h.cloud.finish(SyncOutcome::Completed);
    h.run();
    assert!(!h.snap().syncing);
    h.session.set_sync_readiness(ready());
    h.advance(2_000);
    assert_eq!(h.cloud.asked().len(), 1);
}

#[test]
fn leaving_while_the_cloud_is_waited_for_ends_the_connect() {
    for unplug in [false, true] {
        let mut h = syncing_harness();
        let device = h.rig.virtual_keyboard();
        let mut ticket = h.session.connect(device);
        h.run();
        if unplug {
            h.rig.unplug();
            h.advance(1_000);
        } else {
            h.disconnect();
        }
        assert_eq!(ticket.try_take(), Some(Ok(Err(ConnectionError::Cancelled))), "{unplug}");
        assert_eq!(h.snap().connection, Connection::Disconnected);
        // The late outcome changes nothing.
        h.cloud.finish(SyncOutcome::Completed);
        h.run();
        assert_eq!(h.snap().connection, Connection::Disconnected);
        assert_eq!(h.cloud.asked().len(), 1);
    }
}

#[test]
fn quitting_during_the_cloud_wait_and_during_a_load() {
    let mut h = syncing_harness();
    let device = h.rig.virtual_keyboard();
    let mut ticket = h.session.connect(device.clone());
    h.run();
    let quit = h.session.shutdown();
    h.answer(quit);
    assert_eq!(ticket.try_take(), Some(Ok(Err(ConnectionError::Cancelled))));
    assert!(!h.rig.controller().get_state().open);
    // Nothing runs after a quit.
    let mut late = h.on().disconnect();
    h.run();
    assert_eq!(late.try_take(), Some(Err(Closed)));

    let mut h = Harness::new();
    let session = h.session.clone();
    let quit: Arc<Mutex<Option<Ticket<()>>>> = Arc::default();
    let asked = quit.clone();
    let mut requests = 0;
    h.rig.on_request(move |_| {
        requests += 1;
        if requests == 40 {
            *asked.lock().unwrap() = Some(session.shutdown());
        }
    });
    h.app.put("lastDevice", parse("{\"vendorId\":1,\"productId\":2}").unwrap());
    h.rig.clear_log();
    let mut ticket = h.session.connect(device);
    h.run();
    assert_eq!(ticket.try_take(), Some(Ok(Err(ConnectionError::Cancelled))));
    assert_eq!(quit.lock().unwrap().take().unwrap().try_take(), Some(Ok(())));
    // The read stopped where it was.
    assert!(h.rig.log().len() < 45, "{}", h.rig.log().len());
    assert_eq!(h.snap().error, None);
    assert!(!h.rig.controller().get_state().open);
}

// --- restoring the last keyboard ---

fn restoring(enabled: bool, last: &str) -> Setup {
    let setup = Setup::default();
    setup.app.put("restoreLastSession", Value::Bool(enabled));
    setup.app.put("lastDevice", parse(last).unwrap());
    setup
}

fn last_of(setup: &Setup) -> String {
    let device = setup.rig.virtual_keyboard();
    pipette_js_json::stringify(&LastDevice::of(&device, None).to_value())
}

#[test]
fn restores_the_last_keyboard_once_at_launch() {
    let setup = Setup::default();
    let last = last_of(&setup);
    let mut h = restoring(true, &last).start();
    h.run();
    assert_eq!(h.snap().connection.mode(), Some(Mode::Device));
    h.disconnect();
    h.app.put("lastDevice", parse(&last).unwrap());
    h.advance(3_000);
    assert_eq!(h.snap().connection, Connection::Disconnected);
}

#[test]
fn restoring_gives_up_after_ten_seconds_or_a_manual_open() {
    let setup = Setup::default();
    let last = last_of(&setup);
    let setup = restoring(true, &last);
    setup.rig.unplug();
    let mut h = setup.start();
    h.advance(10_000);
    h.rig.plug();
    h.advance(3_000);
    assert_eq!(h.snap().connection, Connection::Disconnected);

    let setup = restoring(true, &last);
    setup.rig.unplug();
    let mut h = setup.start();
    h.advance(2_000);
    h.rig.plug();
    h.advance(1_000);
    assert_eq!(h.snap().connection.mode(), Some(Mode::Device));

    let setup = restoring(true, &last);
    setup.rig.unplug();
    let mut h = setup.start();
    h.run();
    let ticket = h.session.open_dummy(DUMMY.into());
    assert_eq!(h.answer(ticket), Ok(()));
    h.disconnect();
    h.rig.plug();
    h.advance(2_000);
    assert_eq!(h.snap().connection, Connection::Disconnected);
}

#[test]
fn restoring_needs_the_setting_and_a_remembered_keyboard() {
    let setup = Setup::default();
    let last = last_of(&setup);
    for (enabled, stored) in [(false, last.as_str()), (true, "null")] {
        let mut h = restoring(enabled, stored).start();
        h.run();
        // Turning it on later does nothing for this run.
        h.app.put("restoreLastSession", Value::Bool(true));
        h.app.put("lastDevice", parse(&last).unwrap());
        h.advance(3_000);
        assert_eq!(h.snap().connection, Connection::Disconnected, "{enabled} {stored}");
    }
}

#[test]
fn the_remembered_keyboard_is_matched_by_serial_number_and_path() {
    let setup = Setup::default();
    let device = setup.rig.virtual_keyboard();
    let twin = |serial: &str, path: &str| {
        let mut twin = device.clone();
        twin.info.serial_number = serial.into();
        twin.path = std::ffi::CString::new(path).unwrap();
        twin
    };
    let devices = [twin("a", "1"), twin("b", "2")];
    let none = |_: &Device| None;
    let last = LastDevice::of(&devices[1], None);
    assert_eq!(last.find(&devices, &none), Some(&devices[1]));
    // The only one with the serial number, wherever it is plugged in now.
    assert_eq!(last.find(&[twin("b", "9")], &none), Some(&twin("b", "9")));
    // Of two alike, the one at the path it was at, and none otherwise.
    let alike = [twin("b", "1"), twin("b", "2")];
    assert_eq!(last.find(&alike, &none), Some(&alike[1]));
    assert_eq!(last.find(&[twin("b", "3"), twin("b", "4")], &none), None);
    let unnumbered = LastDevice { serial_number: None, path: None, ..last };
    assert_eq!(unnumbered.find(&devices[..1], &none), Some(&devices[0]));
    assert_eq!(unnumbered.find(&devices, &none), None);
}

#[test]
fn a_stored_serial_number_must_match() {
    let setup = Setup::default();
    let mut device = setup.rig.virtual_keyboard();
    device.info.serial_number = "another".into();
    let stored = pipette_js_json::stringify(&LastDevice::of(&device, None).to_value());
    let mut h = restoring(true, &stored).start();
    h.advance(3_000);
    assert_eq!(h.snap().connection, Connection::Disconnected);
}

// --- the other modes ---

const DUMMY: &str = r#"{"name":"Blank","matrix":{"rows":2,"cols":2},"layouts":{"keymap":[["0,0","0,1"],["1,0","1,1"]]},"lighting":"vialrgb"}"#;

fn pipette_file(uid: &str, version: u32) -> String {
    format!(
        r#"{{"version":{version},"uid":"{uid}","keymap":{{"0,0,0":4,"0,0,1":5,"1,0,0":6}},"encoderLayout":{{}},"macros":[],"layoutOptions":0,"tapDance":[],"combo":[],"keyOverride":[],"altRepeatKey":[],"qmkSettings":{{"7":[200,0]}},"layerNames":["Base","Fn"],"vialProtocol":6,"viaProtocol":9,"definition":{DUMMY}}}"#
    )
}

#[test]
fn a_dummy_keyboard_has_nothing_to_edit_or_send() {
    let mut h = Harness::new();
    let ticket = h.session.open_dummy(DUMMY.into());
    assert_eq!(h.answer(ticket), Ok(()));
    let snap = h.snap();
    assert_eq!(snap.connection.mode(), Some(Mode::Dummy));
    assert_eq!(snap.connection.device().unwrap().info.product_name, "Dummy_Keyboard");
    let keyboard = h.keyboard();
    assert_eq!((keyboard.layers(), keyboard.data.macro_count, keyboard.data.macro_buffer_size), (4, 16, 900));
    assert_eq!(keyboard.data.macro_buffer, vec![0.0; 900]);
    assert_eq!(keyboard.keycode(3, 1, 1), Some(0));
    assert!(keyboard.unlocked());
    let caps = keyboard.capabilities(Mode::Dummy);
    assert_eq!(caps, Capabilities::default());
    assert!(snap.settings.is_none());
    // The setters work on the screen alone.
    h.rig.clear_log();
    h.set_key(0, 0, 0, QK_BOOT_V6).unwrap();
    let ticket = h.on().set_layout_options(3);
    h.answer(ticket).unwrap();
    assert_eq!(h.key(0, 0, 0), i64::from(QK_BOOT_V6));
    assert!(h.rig.log().is_empty());
    // A matrix tester, a lock and an unlock have no keyboard.
    h.on().set_matrix_tester(true);
    h.on().set_typing_mode(Some(TypingMode::Test));
    h.on().request_unlock(false);
    let lock = h.on().lock(false);
    assert_eq!(h.answer(lock), Err(EditError::NotSupported));
    assert!(!h.snap().matrix.tester && h.snap().unlock.is_none());
    assert_eq!(h.snap().matrix.typing, None);
    h.advance(700_000);
    assert!(h.rig.log().is_empty());
    assert_eq!(h.snap().connection.mode(), Some(Mode::Dummy));
    h.disconnect();
    assert!(h.snap().keyboard.is_none());
}

#[test]
fn a_definition_that_is_not_one_is_refused() {
    let mut h = Harness::new();
    let ticket = h.session.open_dummy("{\"name\":\"x\"}".into());
    assert_eq!(h.answer(ticket), Err(ConnectionError::SideloadInvalidDefinition));
    let ticket = h.session.open_dummy("not json".into());
    assert_eq!(h.answer(ticket), Err(ConnectionError::SideloadFailed));
    assert_eq!(h.snap().connection, Connection::Disconnected);
}

#[test]
fn a_pipette_file_shows_its_own_data_and_saves_to_its_own_keyboard() {
    let mut h = Harness::new();
    h.files.put(UID, &settings_text(",\"layerNames\":[\"Stored\"],\"autoAdvance\":false"));
    let ticket = h.session.open_file(pipette_file(UID, 2), "Fallback".into(), "My file".into());
    assert_eq!(h.answer(ticket), Ok(()));
    let snap = h.snap();
    assert_eq!(snap.connection.mode(), Some(Mode::PipetteFile));
    assert_eq!(snap.connection.device().unwrap().info.product_name, "Blank");
    assert_eq!(snap.file.as_ref().map(|f| (f.label.as_str(), f.unsaved)), Some(("My file", false)));
    assert_eq!(h.keyboard().layer_names()[..2], ["Base".to_owned(), "Fn".to_owned()]);
    assert!(!snap.settings.as_ref().unwrap().prefs.auto_advance);
    let caps = h.keyboard().capabilities(Mode::PipetteFile);
    assert!(caps.edit_keymap && caps.typing_test && caps.export && caps.qmk_settings);
    assert!(!caps.lighting && !caps.matrix_tester && !caps.lock && !caps.device_services);

    h.set_key(0, 0, 0, KC_D).unwrap();
    assert!(h.snap().file.as_ref().unwrap().unsaved);
    let text = h.keyboard().data.serialize(&h.keyboard().table).to_json_pretty();
    assert!(text.contains("\"0,0,0\": 7"), "{text}");
    h.on().mark_file_saved();
    h.run();
    assert!(!h.snap().file.as_ref().unwrap().unsaved);

    let ticket = h.on().set_layer_name(1, "Nav".into());
    h.answer(ticket).unwrap();
    assert_eq!(h.keyboard().layer_names()[1], "Nav");
    // The file's names are not the keyboard's.
    let names = h.settings_file(UID).get("layerNames").cloned().unwrap();
    assert!(matches!(names, Value::Array(n) if n.len() == 1));

    // QMK settings live in the file, and a reset returns to how it was opened.
    h.rig.clear_log();
    let ticket = h.on().set_qmk_setting(7, vec![1, 1]);
    h.answer(ticket).unwrap();
    let ticket = h.on().read_qmk_setting(7);
    assert_eq!(h.answer(ticket), Ok(vec![1, 1]));
    let ticket = h.on().reset_qmk_settings();
    h.answer(ticket).unwrap();
    let ticket = h.on().read_qmk_setting(7);
    assert_eq!(h.answer(ticket), Ok(vec![200, 0]));
    assert!(h.rig.log().is_empty());
}

#[test]
fn an_old_or_broken_file_is_refused() {
    let mut h = Harness::new();
    for (content, error) in [
        (pipette_file(UID, 1), ConnectionError::VilV1NotSupported),
        ("{}".to_owned(), ConnectionError::VilV1NotSupported),
        ("nope".to_owned(), ConnectionError::LoadFailed),
    ] {
        let ticket = h.session.open_file(content, "n".into(), "l".into());
        assert_eq!(h.answer(ticket), Err(error));
        assert_eq!(h.snap().connection, Connection::Disconnected);
    }
}

#[test]
fn a_sideloaded_definition_replaces_the_layout_of_a_connected_keyboard() {
    let mut h = Harness::connected();
    let ticket = h.on().sideload_definition(DUMMY.into());
    assert_eq!(h.answer(ticket), Ok(()));
    let keyboard = h.keyboard();
    assert_eq!((keyboard.rows(), keyboard.cols(), keyboard.layout.keys.len()), (2, 2, 4));
    let ticket = h.on().sideload_definition("{}".into());
    assert_eq!(h.answer(ticket), Err(ConnectionError::SideloadInvalidDefinition));
    assert_eq!(h.keyboard().rows(), 2);
}

#[test]
fn a_probe_reads_another_keyboard_between_the_work_on_the_open_one() {
    let mut h = Harness::connected();
    let other = h.rig.other_keyboard();
    let ticket = h.on().probe(other.clone());
    let probed = h.answer(ticket).unwrap();
    assert_eq!((probed.layers, probed.rows, probed.cols), (4, 5, 14));
    assert_eq!(probed.keymap.len(), 280);
    assert!(!h.rig.probe_is_open());
    assert_eq!(h.keyboard().uid(), UID);

    // Enumerating would disturb an unlock countdown: it waits.
    h.on().request_unlock(false);
    let mut ticket = h.on().probe(other);
    h.run();
    assert!(ticket.try_take().is_none());
    h.finish_unlock();
    assert!(ticket.try_take().unwrap().unwrap().is_ok());
}

#[test]
fn a_probe_reads_a_keyboard_while_a_definition_file_is_shown() {
    let mut h = Harness::connected();
    let ticket = h.on().sideload_definition(DUMMY.into());
    assert_eq!(h.answer(ticket), Ok(()));
    let ticket = h.on().probe(h.rig.other_keyboard());
    assert_eq!(h.answer(ticket).unwrap().rows, 5);
}

#[test]
fn a_probe_needs_an_open_keyboard_and_reports_a_missing_target() {
    let mut h = Harness::new();
    let ticket = h.on().probe(h.rig.virtual_keyboard());
    assert_eq!(h.answer(ticket).unwrap_err(), EditError::NotSupported);
    h.connect();
    // The open keyboard is no probe target.
    let ticket = h.on().probe(h.rig.virtual_keyboard());
    assert!(matches!(h.answer(ticket), Err(EditError::Device(_))));
}

#[test]
fn the_session_runs_on_its_own_thread_and_stops_with_its_last_handle() {
    let clock = Arc::new(SystemClock::default());
    let setup = Setup::default();
    let rig = setup.rig.clone();
    let session = spawn(SessionDeps {
        clock,
        device: rig.clone(),
        files: setup.files,
        app: setup.app,
        cloud: setup.cloud,
        recorder: setup.recorder,
        sleep: Arc::new(|_| {}),
        queue: KeyQueue::default(),
    })
    .unwrap();
    let device = rig.virtual_keyboard();
    assert_eq!(session.connect(device).wait(), Ok(Ok(())));
    assert_eq!(session.snapshot().connection.mode(), Some(Mode::Device));
    session.flushed().wait().unwrap();
    drop(session);
    let started = std::time::Instant::now();
    while rig.controller().get_state().open {
        assert!(started.elapsed().as_secs() < 5, "the session did not quit");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}
