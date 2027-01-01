// SPDX-License-Identifier: GPL-2.0-or-later
//! The icon against a watcher of its own on a private bus: what a host reads
//! from it, the clicks on its menu, and when it counts as shown.
//!
//! The icon runs in a child of the test binary, since it takes the bus from
//! the environment; the test serves the watcher and plays the host.

use std::collections::HashMap;
use std::io::{BufRead as _, BufReader, Write as _};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use tokio::sync::mpsc::unbounded_channel;
use zbus::Connection;
use zbus::connection::Builder;
use zbus::{OwnedVariant, Structure, Variant};

use super::super::super::test_bus::TestBus;
use super::*;

const WAIT: Duration = Duration::from_secs(20);
/// Set in the environment of the child that runs the icon.
const CHILD: &str = "PIPETTE_TRAY_TEST_CHILD";

#[test]
fn the_icon_is_argb_in_every_size() {
    let icons = icons();
    assert_eq!(icons.iter().map(|i| i.width).collect::<Vec<_>>(), [22, 24, 32, 48, 64]);
    for icon in &icons {
        let side = usize::try_from(icon.width).unwrap();
        assert_eq!(icon.data.len(), side * side * 4);
        // The middle of the app icon is opaque: alpha comes first.
        let middle = (side / 2 * side + side / 2) * 4;
        assert_eq!(icon.data[middle], 0xff);
    }
}

#[test]
fn an_underscore_of_a_name_is_not_an_access_key() {
    assert_eq!(literal("my_keyboard"), "my__keyboard");
}

#[test]
fn a_loss_is_never_followed_by_an_older_shown() {
    for _ in 0..2000 {
        let (sender, mut received) = unbounded_channel();
        let presence = Arc::new(Presence::new(1, sender));
        let service = Arc::clone(&presence);
        let lost = std::thread::spawn(move || service.lost("no host".to_owned()));
        presence.announce();
        lost.join().unwrap();
        let mut last = None;
        while let Ok(message) = received.try_recv() {
            last = Some(message);
        }
        assert!(matches!(last, Some(Inbound::Tray(TrayEvent::Unavailable { generation: 1, .. }))));
    }
}

#[test]
fn only_a_service_that_ends_by_itself_leaves_a_reason() {
    let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
    let (status, mut receiver) = watch::channel(TrayStatus::default());
    let (_stop, mut stopped) = oneshot::channel();
    status.send_replace(TrayStatus::default());
    let ended = runtime.block_on(follow(&mut receiver, &mut stopped, |_| std::future::ready(false)));
    assert_eq!(ended, Some("the tray service ended"));

    let (stop, mut stopped) = oneshot::channel::<()>();
    drop(stop);
    let ended = runtime.block_on(follow(&mut receiver, &mut stopped, |_| std::future::ready(true)));
    assert_eq!(ended, None);
    // Dropping the owner drops both ends.
    drop(status);
    let (_stop, mut stopped) = oneshot::channel();
    let ended = runtime.block_on(follow(&mut receiver, &mut stopped, |_| std::future::ready(true)));
    assert_eq!(ended, None);
}

#[derive(Clone, Default)]
struct Watcher {
    host: Arc<AtomicBool>,
    items: Arc<Mutex<Vec<String>>>,
}

#[zbus::interface(name = "org.kde.StatusNotifierWatcher")]
impl Watcher {
    fn register_status_notifier_item(&mut self, service: String) {
        self.items.lock().unwrap_or_else(PoisonError::into_inner).push(service);
    }

    #[zbus(property)]
    fn is_status_notifier_host_registered(&self) -> bool {
        self.host.load(Ordering::SeqCst)
    }

    #[zbus(property)]
    fn protocol_version(&self) -> i32 {
        0
    }

    #[zbus(signal)]
    async fn status_notifier_host_registered(
        emitter: &zbus::object_server::SignalEmitter<'_>,
    ) -> zbus::Result<()>;
}

async fn serve(bus: &TestBus, watcher: Watcher) -> Connection {
    Builder::address(bus.address.as_str())
        .name("org.kde.StatusNotifierWatcher")
        .serve_at("/StatusNotifierWatcher", watcher)
        .build()
        .await
        .unwrap()
}

/// The child running the icon, and what it says.
struct Icon {
    child: Child,
    stdin: ChildStdin,
    lines: Receiver<String>,
}

impl Icon {
    fn start(bus: &TestBus) -> Self {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "state::tray::linux::tests::icon_child", "--ignored", "--nocapture"])
            .env("DBUS_SESSION_BUS_ADDRESS", &bus.address)
            .env(CHILD, "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdout = child.stdout.take().unwrap();
        let (sender, lines) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if let Some((_, said)) = line.split_once("child: ") {
                    let _ = sender.send(said.to_owned());
                }
            }
        });
        let stdin = child.stdin.take().unwrap();
        Self { child, stdin, lines }
    }

    fn says(&self, expected: &str) {
        let said = self.lines.recv_timeout(WAIT).expect("the child says something");
        assert_eq!(said, expected);
    }

    fn tell(&mut self, command: &str) {
        writeln!(self.stdin, "{command}").unwrap();
    }
}

impl Drop for Icon {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// What the child runs: the icon as the app uses it, told what to do on its
/// standard input. It does nothing outside the tests above it.
#[test]
#[ignore = "run by the tray tests, on their bus"]
fn icon_child() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
    let (inbound, mut received) = unbounded_channel();
    let mut tray = LinuxTray::new(inbound, runtime.handle().clone());
    tray.show(7, &TrayStatus::default());
    runtime.spawn(async move {
        while let Some(message) = received.recv().await {
            let Inbound::Tray(event) = message else { continue };
            match event {
                TrayEvent::Shown { generation } => println!("child: shown {generation}"),
                TrayEvent::Unavailable { generation, .. } => println!("child: unavailable {generation}"),
                TrayEvent::Show => println!("child: show"),
                TrayEvent::Quit => println!("child: quit"),
            }
        }
    });
    for line in std::io::stdin().lines().map_while(Result::ok) {
        match line.as_str() {
            "record" => {
                tray.update(&TrayStatus {
                    keyboard_name: Some("my_keyboard".to_owned()),
                    recording: true,
                    count: 1234.0,
                    kpm: 56.0,
                });
                println!("child: updated");
            }
            "remove" => {
                tray.remove();
                println!("child: removed");
            }
            _ => break,
        }
    }
}

/// The item's service name, once it has registered.
fn item_of(watcher: &Watcher) -> String {
    let until = Instant::now() + WAIT;
    loop {
        if let Some(item) = watcher.items.lock().unwrap_or_else(PoisonError::into_inner).last() {
            return item.clone();
        }
        assert!(Instant::now() < until, "no item registered");
        std::thread::sleep(Duration::from_millis(10));
    }
}

async fn property(host: &Connection, item: &str, name: &str) -> OwnedVariant {
    host.call_method(
        Some(item),
        "/StatusNotifierItem",
        Some("org.freedesktop.DBus.Properties"),
        "Get",
        &("org.kde.StatusNotifierItem", name),
    )
    .await
    .unwrap()
    .body()
    .deserialize()
    .unwrap()
}

/// A dbusmenu layout node: its id, properties and children.
type Layout = (i32, HashMap<String, OwnedVariant>, Vec<OwnedVariant>);

/// One row of the menu: its id, label (empty for a separator) and whether it
/// can be clicked.
async fn menu(host: &Connection, item: &str) -> Vec<(i32, String, bool)> {
    let reply = host
        .call_method(
            Some(item),
            "/MenuBar",
            Some("com.canonical.dbusmenu"),
            "GetLayout",
            &(0i32, -1i32, Vec::<String>::new()),
        )
        .await
        .unwrap();
    let (_, root): (u32, Layout) = reply.body().deserialize().unwrap();
    root.2
        .into_iter()
        .map(|child| {
            let row = Structure::try_from(child).unwrap();
            let [id, properties, _] = row.fields() else { panic!("not a menu row") };
            let Variant::I32(id) = id else { panic!("no id") };
            let properties: HashMap<String, OwnedVariant> =
                HashMap::<String, OwnedVariant>::try_from(properties.try_to_owned().unwrap()).unwrap();
            let text =
                |name: &str| properties.get(name).and_then(|v| String::try_from(v.try_clone().unwrap()).ok());
            let enabled = properties.get("enabled").and_then(|v| bool::try_from(v.try_clone().unwrap()).ok());
            (*id, text("label").unwrap_or_default(), enabled.unwrap_or(true))
        })
        .collect()
}

async fn click(host: &Connection, item: &str, id: i32) {
    host.call_method(
        Some(item),
        "/MenuBar",
        Some("com.canonical.dbusmenu"),
        "Event",
        &(id, "clicked", Variant::from(0i32), 0u32),
    )
    .await
    .unwrap();
}

fn labels(rows: &[(i32, String, bool)]) -> Vec<&str> {
    rows.iter().map(|row| row.1.as_str()).collect()
}

#[test]
fn a_host_reads_the_icon_and_clicks_its_menu() {
    let bus = TestBus::start();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let watcher = Watcher::default();
    watcher.host.store(true, Ordering::SeqCst);
    let _serving = runtime.block_on(serve(&bus, watcher.clone()));
    let mut icon = Icon::start(&bus);
    icon.says("shown 7");
    let item = item_of(&watcher);
    let host = runtime.block_on(Builder::address(bus.address.as_str()).build()).unwrap();

    runtime.block_on(async {
        let title = String::try_from(property(&host, &item, "Title").await).unwrap();
        assert_eq!(title, "Pipette");
        let is_menu = bool::try_from(property(&host, &item, "ItemIsMenu").await).unwrap();
        assert!(is_menu);
        let pixmaps =
            Vec::<(i32, i32, Vec<u8>)>::try_from(property(&host, &item, "IconPixmap").await).unwrap();
        assert_eq!(pixmaps.len(), 5);
        assert_eq!(labels(&menu(&host, &item).await), ["Show", "", "Quit"]);
    });

    icon.tell("record");
    icon.says("updated");
    let until = Instant::now() + WAIT;
    let rows = loop {
        let rows = runtime.block_on(menu(&host, &item));
        if rows.len() > 3 || Instant::now() > until {
            break rows;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(labels(&rows), ["Show", "", "my__keyboard", "Recording", "Cnt: 1,234", "KPM: 56", "", "Quit"]);
    assert_eq!(rows.iter().map(|r| r.2).collect::<Vec<_>>()[2..6], [false, false, false, false]);
    runtime.block_on(async {
        let tooltip = Structure::try_from(property(&host, &item, "ToolTip").await).unwrap();
        let Variant::Str(title) = &tooltip.fields()[2] else { panic!("no tooltip title") };
        assert_eq!(title.as_str(), "Pipette — my_keyboard — Cnt: 1,234 · KPM: 56");
        click(&host, &item, rows[0].0).await;
    });
    icon.says("show");
    runtime.block_on(click(&host, &item, rows[rows.len() - 1].0));
    icon.says("quit");

    // Taken away, the item leaves the bus.
    icon.tell("remove");
    icon.says("removed");
    let until = Instant::now() + WAIT;
    while runtime
        .block_on(host.call_method(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            Some("org.freedesktop.DBus"),
            "NameHasOwner",
            &(item.as_str(),),
        ))
        .unwrap()
        .body()
        .deserialize::<bool>()
        .unwrap()
    {
        assert!(Instant::now() < until, "the item stayed");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn without_a_watcher_the_icon_is_not_shown() {
    let bus = TestBus::start();
    let icon = Icon::start(&bus);
    icon.says("unavailable 7");
}

#[test]
fn the_icon_is_shown_once_a_host_appears_and_not_after_the_watcher_goes() {
    let bus = TestBus::start();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let watcher = Watcher::default();
    let serving = runtime.block_on(serve(&bus, watcher.clone()));
    let icon = Icon::start(&bus);
    icon.says("unavailable 7");
    item_of(&watcher);

    watcher.host.store(true, Ordering::SeqCst);
    runtime.block_on(async {
        let interface =
            serving.object_server().interface::<_, Watcher>("/StatusNotifierWatcher").await.unwrap();
        Watcher::status_notifier_host_registered(interface.signal_emitter()).await.unwrap();
    });
    icon.says("shown 7");

    runtime.block_on(serving.release_name("org.kde.StatusNotifierWatcher")).unwrap();
    icon.says("unavailable 7");
}
