// SPDX-License-Identifier: GPL-2.0-or-later
//! The tray icon on Linux: a StatusNotifierItem on the session bus, without
//! GTK. It counts as shown only while a StatusNotifierHost draws the items.

use std::future::Future;
use std::sync::{Arc, Mutex, PoisonError};

use image::imageops::FilterType;
use ksni::TrayMethods as _;
use ksni::menu::StandardItem;
use tokio::runtime::Handle;
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::{oneshot, watch};

use super::status::{self, RowKind, TrayStatus};
use crate::state::backend::Inbound;
use crate::state::os::{TrayEvent, TrayPort};

/// The app icon, as the Tauri app gives it to its tray.
const APP_ICON: &[u8] = include_bytes!("../../../../../../build/icon.png");
/// The sizes offered to the host.
const ICON_SIZES: [u32; 5] = [22, 24, 32, 48, 64];

pub(crate) struct LinuxTray {
    inbound: UnboundedSender<Inbound>,
    runtime: Handle,
    live: Option<Live>,
}

/// The task that owns one showing of the icon. Dropping this ends it, which
/// takes the icon away.
struct Live {
    status: watch::Sender<TrayStatus>,
    _stop: oneshot::Sender<()>,
}

impl LinuxTray {
    pub(crate) fn new(inbound: UnboundedSender<Inbound>, runtime: Handle) -> Self {
        Self { inbound, runtime, live: None }
    }
}

impl TrayPort for LinuxTray {
    fn show(&mut self, generation: u64, status: &TrayStatus) {
        let (sender, receiver) = watch::channel(status.clone());
        let (stop, stopped) = oneshot::channel();
        self.live = Some(Live { status: sender, _stop: stop });
        self.runtime.spawn(run(generation, receiver, stopped, self.inbound.clone()));
    }

    fn update(&mut self, status: &TrayStatus) {
        if let Some(live) = &self.live {
            live.status.send_replace(status.clone());
        }
    }

    fn remove(&mut self) {
        self.live = None;
    }
}

/// Says whether a host draws one showing of the icon. Each word of it is sent
/// under its lock, so that a loss reported while the icon starts is never
/// followed by an older "shown".
struct Presence {
    drawn: Mutex<bool>,
    generation: u64,
    inbound: UnboundedSender<Inbound>,
}

impl Presence {
    fn new(generation: u64, inbound: UnboundedSender<Inbound>) -> Self {
        Self { drawn: Mutex::new(true), generation, inbound }
    }

    fn send(&self, event: TrayEvent) {
        // The receiver is gone only once the app is ending.
        let _ = self.inbound.send(Inbound::Tray(event));
    }

    fn lost(&self, reason: String) {
        let mut drawn = self.drawn.lock().unwrap_or_else(PoisonError::into_inner);
        *drawn = false;
        self.send(TrayEvent::Unavailable { generation: self.generation, reason });
    }

    fn found(&self) {
        let mut drawn = self.drawn.lock().unwrap_or_else(PoisonError::into_inner);
        *drawn = true;
        self.send(TrayEvent::Shown { generation: self.generation });
    }

    /// Says the icon is shown once it is up, unless it was lost meanwhile.
    fn announce(&self) {
        let drawn = self.drawn.lock().unwrap_or_else(PoisonError::into_inner);
        if *drawn {
            self.send(TrayEvent::Shown { generation: self.generation });
        }
    }
}

struct Item {
    status: TrayStatus,
    icons: Vec<ksni::Icon>,
    presence: Arc<Presence>,
}

/// `label` as a menu takes it, where one underscore marks an access key.
fn literal(label: &str) -> String {
    label.replace('_', "__")
}

impl ksni::Tray for Item {
    /// A click opens the menu, as it does for the Tauri app's icon.
    const MENU_ON_ACTIVATE: bool = true;

    fn id(&self) -> String {
        "pipette".to_owned()
    }

    fn title(&self) -> String {
        "Pipette".to_owned()
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        self.icons.clone()
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip { title: self.status.tooltip(), ..ksni::ToolTip::default() }
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        self.status
            .menu_rows()
            .into_iter()
            .map(|row| {
                if row.kind == RowKind::Separator {
                    return ksni::MenuItem::Separator;
                }
                let event = match row.id.as_str() {
                    status::SHOW => Some(TrayEvent::Show),
                    status::QUIT => Some(TrayEvent::Quit),
                    _ => None,
                };
                StandardItem {
                    label: literal(&row.label),
                    enabled: row.enabled,
                    activate: Box::new(move |item: &mut Self, _| {
                        if let Some(event) = &event {
                            item.presence.send(event.clone());
                        }
                    }),
                    ..StandardItem::default()
                }
                .into()
            })
            .collect()
    }

    fn tray_unavailable(&self, reason: ksni::Error) -> bool {
        self.presence.lost(reason.to_string());
        // Kept: a desktop's shell may come up, or come back.
        true
    }

    fn tray_available(&self) {
        self.presence.found();
    }
}

/// The app icon in each of [`ICON_SIZES`], as ARGB32 in network byte order.
fn icons() -> Vec<ksni::Icon> {
    let image = match image::load_from_memory_with_format(APP_ICON, image::ImageFormat::Png) {
        Ok(image) => image.to_rgba8(),
        Err(err) => {
            log::warn!("The tray icon could not be read: {err}");
            return Vec::new();
        }
    };
    ICON_SIZES
        .iter()
        .filter_map(|&size| {
            let scaled = image::imageops::resize(&image, size, size, FilterType::Triangle);
            let mut data = scaled.into_raw();
            for pixel in data.as_chunks_mut::<4>().0 {
                pixel.rotate_right(1);
            }
            let side = i32::try_from(size).ok()?;
            Some(ksni::Icon { width: side, height: side, data })
        })
        .collect()
}

/// Gives `update` each new status until `stopped`. Returns why it ended when
/// the icon's service went first, which leaves no icon.
async fn follow<F: Future<Output = bool>>(
    status: &mut watch::Receiver<TrayStatus>,
    stopped: &mut oneshot::Receiver<()>,
    mut update: impl FnMut(TrayStatus) -> F,
) -> Option<&'static str> {
    loop {
        tokio::select! {
            changed = status.changed() => {
                // The sender goes only together with `stopped`.
                if changed.is_err() {
                    return None;
                }
                let next = status.borrow_and_update().clone();
                if !update(next).await {
                    return Some("the tray service ended");
                }
            }
            _ = &mut *stopped => return None,
        }
    }
}

/// Shows the icon until `stopped`, following `status`.
async fn run(
    generation: u64,
    mut status: watch::Receiver<TrayStatus>,
    mut stopped: oneshot::Receiver<()>,
    inbound: UnboundedSender<Inbound>,
) {
    let presence = Arc::new(Presence::new(generation, inbound));
    let icons = tokio::task::spawn_blocking(icons).await.unwrap_or_default();
    let item = Item { status: status.borrow_and_update().clone(), icons, presence: Arc::clone(&presence) };
    // With no host yet the item waits for one, and says it is unavailable.
    let handle = match item.assume_sni_available(true).spawn().await {
        Ok(handle) => handle,
        Err(err) => return presence.lost(err.to_string()),
    };
    presence.announce();
    let ended = follow(&mut status, &mut stopped, |next| {
        let handle = handle.clone();
        async move { handle.update(|item| item.status = next).await.is_some() }
    })
    .await;
    handle.shutdown().await;
    if let Some(reason) = ended {
        presence.lost(reason.to_owned());
    }
}

#[cfg(test)]
#[path = "linux_tests.rs"]
mod tests;
