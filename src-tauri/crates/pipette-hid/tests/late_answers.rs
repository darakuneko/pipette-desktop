// SPDX-License-Identifier: GPL-2.0-or-later
// A keyboard that answers late: what it says to one request must never be
// taken for the answer to another.

#![allow(clippy::unwrap_used)]

use std::collections::VecDeque;
use std::ffi::CString;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use pipette_hid::{
    HidBackend, HidError, HidHandle, HidService, RawDeviceInfo, Report, Timing, VirtualDeviceMode,
};

/// Requests the endpoint holds while the keyboard does not read them.
const CAPACITY: usize = 4;
/// How long a write waits for room before it fails.
const WRITE_WAIT_MS: u64 = 5_000;

#[derive(Default)]
struct State {
    /// Written and not worked off yet.
    queued: VecDeque<Report>,
    /// Answers that have arrived and have not been read.
    input: VecDeque<Report>,
    /// Busy (as with a macro) until this many more reads that waited.
    busy_for: usize,
    /// Gives the version with nothing behind it.
    no_echo: bool,
    /// Loses this many requests: they are taken and never answered.
    lose: usize,
    /// V-USB takes a report in packets of 8 bytes. While busy it takes one
    /// of the next report, and keeps it.
    vusb: bool,
    packet: Vec<u8>,
    unplugged: bool,
    written: Vec<Report>,
}

/// Works one request off for every read that waits, unless busy.
#[derive(Default)]
struct Keyboard {
    state: Mutex<State>,
    clock: Arc<AtomicU64>,
}

impl Keyboard {
    fn busy(&self, reads: usize) {
        self.state.lock().unwrap().busy_for = reads;
    }

    /// Free again: everything it kept is answered into the input.
    fn free(&self) {
        let mut state = self.state.lock().unwrap();
        state.busy_for = 0;
        let no_echo = state.no_echo;
        let answers: Vec<_> = state.queued.drain(..).map(|request| answer(request, no_echo)).collect();
        state.input.extend(answers);
    }

    fn lose(&self, requests: usize) {
        self.state.lock().unwrap().lose = requests;
    }

    fn written(&self) -> Vec<Report> {
        self.state.lock().unwrap().written.clone()
    }
}

/// As the firmware: the buffer comes back with the answer written into it.
/// With `no_echo` the version comes with nothing behind it.
fn answer(mut report: Report, no_echo: bool) -> Report {
    match report[0] {
        0x01 if no_echo => {
            report[1..].fill(0);
            report[2] = 9;
        }
        0x01 => report[1..3].copy_from_slice(&[0, 9]),
        // Keymap buffer: the data names the offset asked for.
        0x12 => {
            let at = report[2];
            report[4..].fill(at);
        }
        _ => {}
    }
    report
}

struct Handle(Arc<Keyboard>);

impl HidHandle for Handle {
    fn write(&self, data: &[u8]) -> Result<usize, HidError> {
        let mut state = self.0.state.lock().unwrap();
        if state.vusb {
            if state.busy_for > 0 {
                if state.packet.is_empty() {
                    state.packet.extend_from_slice(&data[1..9]);
                }
                self.0.clock.fetch_add(WRITE_WAIT_MS, Ordering::SeqCst);
                return Err(HidError::Backend("Connection timed out".into()));
            }
            let mut report = Report::default();
            report.copy_from_slice(&data[1..]);
            state.written.push(report);
            // What it was left with comes before what is written now.
            let mut bytes = std::mem::take(&mut state.packet);
            bytes.extend_from_slice(&data[1..]);
            let mut whole = Report::default();
            whole.copy_from_slice(&bytes[..32]);
            state.packet = bytes[32..].to_vec();
            if state.lose > 0 {
                state.lose -= 1;
            } else {
                state.queued.push_back(whole);
            }
            return Ok(data.len());
        }
        if state.busy_for > 0 && state.queued.len() >= CAPACITY {
            self.0.clock.fetch_add(WRITE_WAIT_MS, Ordering::SeqCst);
            return Err(HidError::Backend("Connection timed out".into()));
        }
        let mut report = Report::default();
        report.copy_from_slice(&data[1..]);
        state.written.push(report);
        if state.lose > 0 {
            state.lose -= 1;
        } else {
            state.queued.push_back(report);
        }
        Ok(data.len())
    }

    fn read_timeout(&self, buf: &mut [u8], timeout_ms: i32) -> Result<usize, HidError> {
        let mut state = self.0.state.lock().unwrap();
        let no_echo = state.no_echo;
        let next = if timeout_ms == 0 {
            state.input.pop_front()
        } else if state.busy_for > 0 {
            state.busy_for -= 1;
            None
        } else {
            let worked = state.queued.pop_front().map(|request| answer(request, no_echo));
            state.input.pop_front().or(worked)
        };
        let Some(report) = next else {
            self.0.clock.fetch_add(u64::try_from(timeout_ms).unwrap(), Ordering::SeqCst);
            return Ok(0);
        };
        buf[..report.len()].copy_from_slice(&report);
        Ok(report.len())
    }
}

/// The keyboard, and a second one of another model.
struct Backend(Arc<Keyboard>, Arc<Keyboard>);

fn listed(at: u16) -> RawDeviceInfo {
    RawDeviceInfo {
        path: CString::new(format!("/dev/hidraw{at}")).unwrap(),
        vendor_id: 1,
        product_id: 2 + at,
        serial_number: None,
        product: None,
    }
}

impl HidBackend for Backend {
    fn enumerate(&self) -> Result<Vec<RawDeviceInfo>, HidError> {
        let plugged = [(0, &self.0), (1, &self.1)];
        let plugged = plugged.into_iter().filter(|(_, k)| !k.state.lock().unwrap().unplugged);
        Ok(plugged.map(|(at, _)| listed(at)).collect())
    }

    fn open_path(&self, path: &CString) -> Result<Arc<dyn HidHandle>, HidError> {
        let keyboard = if *path == listed(0).path { &self.0 } else { &self.1 };
        Ok(Arc::new(Handle(keyboard.clone())))
    }
}

fn open() -> (HidService, Arc<Keyboard>) {
    let keyboard = Arc::new(Keyboard::default());
    let clock = keyboard.clock.clone();
    let slept = keyboard.clock.clone();
    let timing = Timing::new(
        move || clock.load(Ordering::SeqCst),
        move |d| {
            slept.fetch_add(u64::try_from(d.as_millis()).unwrap(), Ordering::SeqCst);
        },
    );
    let backend = Backend(keyboard.clone(), Arc::new(Keyboard::default()));
    let service = HidService::with_backend(Box::new(backend), VirtualDeviceMode::Off, timing);
    assert!(service.open_device(1, 2).unwrap());
    (service, keyboard)
}

/// The request for the part `at` of the keymap; its answer carries `at`.
fn part(at: u8) -> [u8; 4] {
    [0x12, 0, at, 28]
}

/// Sends the request for `at` once, without retries.
fn once(service: &HidService, at: u8) -> Result<Report, HidError> {
    service.send_receive_while(&part(at), &mut |_| false)
}

#[track_caller]
fn assert_answers(result: Result<Report, HidError>, at: u8) {
    let report = result.unwrap();
    assert_eq!(report[..3], [0x12, 0, at], "the answer of another request");
    assert!(report[4..].iter().all(|&b| b == at), "{report:?}");
}

#[test]
fn a_healthy_keyboard_gets_each_request_once() {
    let (service, keyboard) = open();
    for at in 1..=3 {
        assert_answers(once(&service, at), at);
    }
    let written = keyboard.written();
    assert_eq!(written.len(), 3);
    assert!(written.iter().all(|r| r[0] == 0x12));
    assert_eq!(keyboard.clock.load(Ordering::SeqCst), 0);
}

#[test]
fn a_late_answer_does_not_meet_the_next_request() {
    for late in 1..=3 {
        let (service, keyboard) = open();
        keyboard.busy(late);
        for at in 0..late {
            assert!(matches!(once(&service, at as u8 + 1), Err(HidError::ReadTimeout)));
        }
        assert_answers(once(&service, 9), 9);
        assert_answers(once(&service, 10), 10);
    }
}

#[test]
fn the_extra_answer_of_a_retried_request_is_read_away() {
    let (service, keyboard) = open();
    keyboard.busy(1);
    assert_answers(service.send_receive(&part(1)), 1);
    assert_answers(once(&service, 2), 2);
}

#[test]
fn nothing_but_the_question_whether_it_answers_goes_to_a_silent_keyboard() {
    let (service, keyboard) = open();
    keyboard.busy(2);
    assert!(once(&service, 1).is_err());
    assert!(once(&service, 2).is_err());
    let asked = keyboard.written();
    assert_eq!(asked.len(), 2);
    assert_eq!(asked[1][0], 0x01, "{:?}", asked[1]);
    assert_answers(once(&service, 3), 3);
}

/// With the endpoint full the write times out: the keyboard is busy, not
/// gone.
#[test]
fn a_write_that_times_out_is_no_answer_and_ends_the_request() {
    let (service, keyboard) = open();
    keyboard.busy(usize::MAX);
    for at in 0..CAPACITY {
        assert!(once(&service, at as u8).is_err());
    }
    let before = keyboard.clock.load(Ordering::SeqCst);
    let result = service.send_receive(&part(9));
    assert!(matches!(result, Err(HidError::ReadTimeout)), "{result:?}");
    assert_eq!(keyboard.clock.load(Ordering::SeqCst) - before, WRITE_WAIT_MS);
    keyboard.busy(0);
    assert_answers(once(&service, 7), 7);
}

#[test]
fn a_report_that_lies_in_the_input_is_read_away() {
    let (service, keyboard) = open();
    keyboard.state.lock().unwrap().input.push_back(answer([0x12; 32], false));
    assert_answers(once(&service, 4), 4);
}

/// The answer to a report sent without waiting for one is still to come.
#[test]
fn the_answer_of_a_report_sent_without_waiting_is_read_away() {
    let (service, _keyboard) = open();
    service.send(&part(1)).unwrap();
    assert_answers(once(&service, 2), 2);
}

/// A probe asks a keyboard of its own, which may answer late too.
#[test]
fn a_late_answer_does_not_meet_the_next_probe() {
    let (service, keyboard) = open();
    service.close_device();
    let probe = service.probe_open(1, 2, None).unwrap();
    keyboard.busy(1);
    assert!(matches!(service.probe_send_receive(probe, &part(1)), Err(HidError::ProbeReadTimeout)));
    assert_answers(service.probe_send_receive(probe, &part(2)), 2);
}

/// What another keyboard answers says nothing about the one that is late.
#[test]
fn a_probe_of_another_keyboard_does_not_bring_the_open_one_into_step() {
    let (service, keyboard) = open();
    keyboard.busy(1);
    assert!(once(&service, 1).is_err());
    let probe = service.probe_open(1, 3, None).unwrap();
    assert_answers(service.probe_send_receive(probe, &part(5)), 5);
    assert_answers(once(&service, 2), 2);
}

/// Not every firmware sends back the bytes behind the version: once as many
/// answers have come as were asked for, and then nothing, it has caught up.
#[test]
fn a_keyboard_that_does_not_echo_catches_up_too() {
    let (service, keyboard) = open();
    keyboard.state.lock().unwrap().no_echo = true;
    keyboard.busy(2);
    assert!(once(&service, 1).is_err());
    assert!(once(&service, 2).is_err());
    assert_answers(once(&service, 3), 3);
    assert_answers(once(&service, 4), 4);
}

/// Answers that never come to the number asked for end the request, and hold
/// up no other keyboard.
#[test]
fn a_keyboard_that_owes_answers_holds_up_no_other() {
    let (service, keyboard) = open();
    {
        let mut state = keyboard.state.lock().unwrap();
        state.no_echo = true;
        state.lose = 1;
    }
    assert!(once(&service, 1).is_err());
    assert!(matches!(once(&service, 2), Err(HidError::ReadTimeout)));
    service.close_device();
    assert!(service.open_device(1, 3).unwrap());
    assert_answers(once(&service, 5), 5);
    assert_eq!(keyboard.written().len(), 2, "nothing but the question went to the first one");
}

/// The answer to the open question can be looked for without sending or
/// waiting.
#[test]
fn a_keyboard_is_seen_to_have_caught_up_without_being_asked_again() {
    let (service, keyboard) = open();
    keyboard.busy(usize::MAX);
    assert!(once(&service, 1).is_err());
    assert!(once(&service, 2).is_err());
    assert!(!service.caught_up());
    let (written, time) = (keyboard.written().len(), keyboard.clock.load(Ordering::SeqCst));
    keyboard.free();
    assert!(service.caught_up());
    assert_eq!(keyboard.written().len(), written);
    assert_eq!(keyboard.clock.load(Ordering::SeqCst), time);
    assert_answers(once(&service, 3), 3);
    assert_eq!(keyboard.written().len(), written + 1);
}

/// A V-USB keyboard keeps the first packet of a write that timed out, and
/// takes every report after it shifted by those bytes: nothing more is sent to
/// it until it has been plugged in again.
#[test]
fn a_keyboard_left_with_part_of_a_report_gets_nothing_more() {
    // The write that times out is a request, or the question whether it has
    // caught up, which then comes back looking like an answer to one.
    for asked_first in [false, true] {
        let (service, keyboard) = open();
        keyboard.state.lock().unwrap().vusb = true;
        assert_answers(once(&service, 1), 1);
        if asked_first {
            keyboard.lose(1);
            assert!(once(&service, 2).is_err());
        }
        keyboard.busy(usize::MAX);
        assert!(once(&service, 3).is_err());
        keyboard.busy(0);
        assert!(once(&service, 4).is_err(), "asked_first={asked_first}");
        let written = keyboard.written().len();
        for at in 5..10 {
            assert!(matches!(once(&service, at), Err(HidError::ReadTimeout)));
        }
        service.send(&part(10)).ok();
        assert_eq!(keyboard.written().len(), written, "asked_first={asked_first}");

        keyboard.state.lock().unwrap().unplugged = true;
        service.list_interfaces().unwrap();
        {
            let mut state = keyboard.state.lock().unwrap();
            state.unplugged = false;
            state.packet.clear();
            state.queued.clear();
            state.input.clear();
        }
        assert!(service.open_device(1, 2).unwrap());
        assert_answers(once(&service, 11), 11);
    }
}

/// With nothing behind the version an answer that was lost keeps the count
/// wrong: three questions each answered and followed by quiet settle it.
#[test]
fn a_lost_answer_does_not_keep_a_keyboard_without_echo_out_for_ever() {
    let (service, keyboard) = open();
    {
        let mut state = keyboard.state.lock().unwrap();
        state.no_echo = true;
        state.lose = 1;
    }
    assert!(once(&service, 1).is_err());
    assert!(once(&service, 2).is_err());
    assert!(once(&service, 3).is_err());
    assert_answers(once(&service, 4), 4);
    assert_answers(once(&service, 5), 5);
}
