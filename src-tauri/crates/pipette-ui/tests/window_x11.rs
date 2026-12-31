// SPDX-License-Identifier: GPL-2.0-or-later
//! The X11 calls of the view-only window on a private Xvfb, with a window
//! manager of its own: frames with a title bar, and `_NET_WM_STATE_ABOVE`.
//! Skipped where Xvfb is not installed.

#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used)]

use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use pipette_ui::state::window_geometry::Hints;
use pipette_ui::state::window_x11::{Place, X11Window};
use x11rb::connection::Connection as _;
use x11rb::properties::{AspectRatio, WmSizeHints};
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ChangeWindowAttributesAux, ConfigureWindowAux, ConnectionExt as _, CreateWindowAux,
    EventMask, MapState, PropMode, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

/// The height of the frames' title bar.
const TITLE: i32 = 30;

struct Server {
    child: Child,
    display: String,
}

impl Server {
    /// A server on the first free display from :90.
    fn start() -> Option<Self> {
        // Held until the server has its lock file, so that the tests do not
        // pick one number.
        static PICKING: Mutex<()> = Mutex::new(());
        let _picking = PICKING.lock().unwrap_or_else(PoisonError::into_inner);
        let number = (90..200).find(|n| {
            !std::path::Path::new(&format!("/tmp/.X11-unix/X{n}")).exists()
                && !std::path::Path::new(&format!("/tmp/.X{n}-lock")).exists()
        })?;
        let display = format!(":{number}");
        // Without -noreset the server starts over when its last connection
        // closes, as the one below does that looks whether it is up, and
        // refuses a connection made meanwhile.
        let child = Command::new("Xvfb")
            .args([&display, "-screen", "0", "1280x800x24", "-nolisten", "tcp", "-noreset"])
            .env_remove("WAYLAND_DISPLAY")
            .env_remove("DISPLAY")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let server = Self { child, display };
        let until = Instant::now() + Duration::from_secs(20);
        while x11rb::connect(Some(&server.display)).is_err() {
            assert!(Instant::now() < until, "Xvfb did not answer");
            std::thread::sleep(Duration::from_millis(50));
        }
        Some(server)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        // SIGTERM, so that the server removes its socket and lock.
        let _ = Command::new("kill").arg(self.child.id().to_string()).status();
        let _ = self.child.wait();
    }
}

fn atom(connection: &RustConnection, name: &str) -> Atom {
    connection.intern_atom(false, name.as_bytes()).unwrap().reply().unwrap().atom
}

/// Frames what is mapped, does what is asked of a window's place and state.
fn manage(connection: RustConnection, root: u32, stop: Arc<AtomicBool>) {
    let state = atom(&connection, "_NET_WM_STATE");
    let extents = atom(&connection, "_NET_FRAME_EXTENTS");
    let mut frames: Vec<(u32, u32)> = Vec::new();
    while !stop.load(Ordering::SeqCst) {
        let Some(event) = connection.poll_for_event().unwrap() else {
            std::thread::sleep(Duration::from_millis(5));
            continue;
        };
        match event {
            Event::MapRequest(e) => {
                let geometry = connection.get_geometry(e.window).unwrap().reply().unwrap();
                let frame = connection.generate_id().unwrap();
                let aux = CreateWindowAux::new()
                    .event_mask(EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY);
                connection
                    .create_window(
                        x11rb::COPY_DEPTH_FROM_PARENT,
                        frame,
                        root,
                        geometry.x,
                        geometry.y,
                        geometry.width,
                        geometry.height + TITLE as u16,
                        0,
                        WindowClass::INPUT_OUTPUT,
                        x11rb::COPY_FROM_PARENT,
                        &aux,
                    )
                    .unwrap();
                connection.reparent_window(e.window, frame, 0, TITLE as i16).unwrap();
                connection
                    .change_property32(
                        PropMode::REPLACE,
                        e.window,
                        extents,
                        AtomEnum::CARDINAL,
                        &[0, 0, TITLE as u32, 0],
                    )
                    .unwrap();
                connection.map_window(frame).unwrap();
                connection.map_window(e.window).unwrap();
                frames.push((e.window, frame));
            }
            // A client says that it withdraws its window (ICCCM): the frame
            // goes, and so does the window's state.
            Event::UnmapNotify(e) if e.event == root && e.response_type & 0x80 != 0 => {
                if let Some(at) = frames.iter().position(|(w, _)| *w == e.window) {
                    let (window, frame) = frames.remove(at);
                    connection.reparent_window(window, root, 0, 0).unwrap();
                    connection.destroy_window(frame).unwrap();
                    connection.delete_property(window, state).unwrap();
                }
            }
            Event::ConfigureRequest(e) => {
                let frame = frames.iter().find(|(w, _)| *w == e.window).map(|(_, f)| *f);
                let size = ConfigureWindowAux::new().width(u32::from(e.width)).height(u32::from(e.height));
                connection.configure_window(e.window, &size).unwrap();
                if let Some(frame) = frame {
                    let outer = ConfigureWindowAux::new()
                        .x(i32::from(e.x))
                        .y(i32::from(e.y))
                        .width(u32::from(e.width))
                        .height(u32::from(e.height) + TITLE as u32);
                    connection.configure_window(frame, &outer).unwrap();
                }
            }
            // _NET_WM_STATE: [action, first state, second state, source].
            Event::ClientMessage(e) if e.type_ == state => {
                let data = e.data.as_data32();
                let mut states: Vec<u32> = connection
                    .get_property(false, e.window, state, AtomEnum::ATOM, 0, 64)
                    .unwrap()
                    .reply()
                    .unwrap()
                    .value32()
                    .map(Iterator::collect)
                    .unwrap_or_default();
                states.retain(|&s| s != data[1]);
                if data[0] == 1 {
                    states.push(data[1]);
                }
                connection
                    .change_property32(PropMode::REPLACE, e.window, state, AtomEnum::ATOM, &states)
                    .unwrap();
            }
            _ => {}
        }
        connection.flush().unwrap();
    }
}

fn wait<T: PartialEq + std::fmt::Debug>(what: &str, expected: T, mut read: impl FnMut() -> T) {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        let found = read();
        if found == expected {
            return;
        }
        assert!(Instant::now() < until, "{what}: {found:?} is not {expected:?}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_framed_window_is_placed_hinted_and_kept_above() {
    let Some(server) = Server::start() else {
        eprintln!("skipped: no Xvfb");
        return;
    };
    let (manager, screen) = x11rb::connect(Some(&server.display)).unwrap();
    let root = manager.setup().roots[screen].root;
    let mask = ChangeWindowAttributesAux::new()
        .event_mask(EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY);
    manager.change_window_attributes(root, &mask).unwrap().check().unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let managing = {
        let stop = Arc::clone(&stop);
        std::thread::spawn(move || manage(manager, root, stop))
    };

    let (client, _) = x11rb::connect(Some(&server.display)).unwrap();
    let window = client.generate_id().unwrap();
    client
        .create_window(
            x11rb::COPY_DEPTH_FROM_PARENT,
            window,
            root,
            10,
            20,
            640,
            480,
            0,
            WindowClass::INPUT_OUTPUT,
            x11rb::COPY_FROM_PARENT,
            &CreateWindowAux::new(),
        )
        .unwrap();
    let mut hints = WmSizeHints::new();
    hints.max_size = Some((4000, 4000));
    hints.set_normal_hints(&client, window).unwrap();
    client.map_window(window).unwrap();
    client.flush().unwrap();

    let port = X11Window::open(Some(&server.display), window).unwrap();
    wait("framed", Place { x: 10, y: 20, width: 640, height: 480 }, || port.place().unwrap());
    let compact = Place { x: 300, y: 200, width: 400, height: 157 };
    port.set_place(compact).unwrap();
    wait("placed", compact, || port.place().unwrap());

    let read = || WmSizeHints::get_normal_hints(&client, window).unwrap().reply().unwrap().unwrap();
    // The minimum size, both ratios and the base size.
    let shaped = || {
        let hints = read();
        let parts = |r: AspectRatio| (r.numerator, r.denominator);
        (hints.min_size, hints.aspect.map(|(min, max)| (parts(min), parts(max))), hints.base_size)
    };
    port.set_hints(Hints { min_size: Some((300, 100)), aspect: Some(2.5) }, 2.0).unwrap();
    let ratio = (25_000, 10_000);
    wait("hinted", (Some((600, 200)), Some((ratio, ratio)), Some((0, 0))), shaped);
    assert_eq!(read().max_size, Some((4000, 4000)), "the other hints stay");
    port.set_hints(Hints { min_size: Some((1280, 1024)), aspect: None }, 1.0).unwrap();
    wait("released", (Some((1280, 1024)), None, None), shaped);

    let state = atom(&client, "_NET_WM_STATE");
    let above = atom(&client, "_NET_WM_STATE_ABOVE");
    let kept = || {
        let reply = client.get_property(false, window, state, AtomEnum::ATOM, 0, 64).unwrap().reply();
        reply.unwrap().value32().is_some_and(|mut states| states.any(|s| s == above))
    };
    port.set_above(true).unwrap();
    wait("above", true, kept);
    port.set_above(false).unwrap();
    wait("not above", false, kept);

    stop.store(true, Ordering::SeqCst);
    managing.join().unwrap();
}

#[test]
fn a_window_taken_off_the_screen_comes_back_where_and_as_it_was() {
    let Some(server) = Server::start() else {
        eprintln!("skipped: no Xvfb");
        return;
    };
    let (manager, screen) = x11rb::connect(Some(&server.display)).unwrap();
    let root = manager.setup().roots[screen].root;
    let mask = ChangeWindowAttributesAux::new()
        .event_mask(EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY);
    manager.change_window_attributes(root, &mask).unwrap().check().unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let managing = {
        let stop = Arc::clone(&stop);
        std::thread::spawn(move || manage(manager, root, stop))
    };

    let (client, _) = x11rb::connect(Some(&server.display)).unwrap();
    let window = client.generate_id().unwrap();
    client
        .create_window(
            x11rb::COPY_DEPTH_FROM_PARENT,
            window,
            root,
            40,
            50,
            640,
            480,
            0,
            WindowClass::INPUT_OUTPUT,
            x11rb::COPY_FROM_PARENT,
            &CreateWindowAux::new(),
        )
        .unwrap();
    client.map_window(window).unwrap();
    client.flush().unwrap();
    let port = X11Window::open(Some(&server.display), window).unwrap();
    let at = Place { x: 40, y: 50, width: 640, height: 480 };
    wait("framed", at, || port.place().unwrap());
    port.set_above(true).unwrap();
    let state = atom(&client, "_NET_WM_STATE");
    let above = atom(&client, "_NET_WM_STATE_ABOVE");
    let kept = || {
        let reply = client.get_property(false, window, state, AtomEnum::ATOM, 0, 64).unwrap().reply();
        reply.unwrap().value32().is_some_and(|mut states| states.any(|s| s == above))
    };
    wait("above", true, kept);
    let mapped = || client.get_window_attributes(window).unwrap().reply().unwrap().map_state;

    let withdrawn = port.withdraw().unwrap();
    wait("off the screen", MapState::UNMAPPED, mapped);
    wait("forgotten", false, kept);
    let display = Some(server.display.as_str());
    X11Window::show_again(display, window, Some(&withdrawn)).unwrap();
    wait("on the screen", MapState::VIEWABLE, mapped);
    wait("back in its place", at, || port.place().unwrap());
    assert!(kept(), "still above");

    // A server that cannot be reached leaves what is known for another try.
    port.withdraw().unwrap();
    wait("off again", MapState::UNMAPPED, mapped);
    assert!(X11Window::show_again(Some(":no-such"), window, Some(&withdrawn)).is_err());
    X11Window::show_again(display, window, None).unwrap();
    wait("shown without its place", MapState::VIEWABLE, mapped);
    assert!(X11Window::show_again(display, window + 999, Some(&withdrawn)).is_err(), "no such window");

    stop.store(true, Ordering::SeqCst);
    managing.join().unwrap();
}

/// A server may drop what it has not read from a connection that closes, so
/// each request has to be through when its call returns.
#[test]
fn a_request_reaches_the_server_although_its_connection_closes_at_once() {
    let Some(server) = Server::start() else {
        eprintln!("skipped: no Xvfb");
        return;
    };
    let (observer, screen) = x11rb::connect(Some(&server.display)).unwrap();
    let root = observer.setup().roots[screen].root;
    // In a window manager's place, to see what is asked of one.
    let mask = ChangeWindowAttributesAux::new()
        .event_mask(EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY);
    observer.change_window_attributes(root, &mask).unwrap().check().unwrap();
    let window = observer.generate_id().unwrap();
    observer
        .create_window(
            x11rb::COPY_DEPTH_FROM_PARENT,
            window,
            root,
            0,
            0,
            100,
            100,
            0,
            WindowClass::INPUT_OUTPUT,
            x11rb::COPY_FROM_PARENT,
            // Not the observer's to redirect, so that a configure applies.
            &CreateWindowAux::new().override_redirect(1),
        )
        .unwrap()
        .check()
        .unwrap();
    let state = atom(&observer, "_NET_WM_STATE");

    let once = || X11Window::open(Some(&server.display), window).unwrap();
    let mut asked = 0;
    for round in 0..100u32 {
        let width = 200 + round;
        once().set_place(Place { x: 0, y: 0, width, height: 100 }).unwrap();
        let geometry = observer.get_geometry(window).unwrap().reply().unwrap();
        assert_eq!(u32::from(geometry.width), width, "place, round {round}");

        let least = 300 + round as i32;
        once().set_hints(Hints { min_size: Some((least, 100)), aspect: None }, 1.0).unwrap();
        let hints = WmSizeHints::get_normal_hints(&observer, window).unwrap().reply().unwrap().unwrap();
        assert_eq!(hints.min_size, Some((least, 100)), "hints, round {round}");

        once().set_above(round % 2 == 0).unwrap();
        observer.get_input_focus().unwrap().reply().unwrap();
        while let Some(event) = observer.poll_for_event().unwrap() {
            if matches!(event, Event::ClientMessage(message) if message.type_ == state) {
                asked += 1;
            }
        }
        assert_eq!(asked, round + 1, "above, round {round}");
    }
}
