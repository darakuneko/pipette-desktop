// SPDX-License-Identifier: GPL-2.0-or-later
//! The tray icon on Linux: a StatusNotifierItem on the session bus, without
//! GTK. It counts as shown only while a StatusNotifierHost draws the items.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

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

struct Item {
    status: TrayStatus,
    icons: Vec<ksni::Icon>,
    generation: u64,
    /// Whether a host draws the icon.
    available: Arc<AtomicBool>,
    inbound: UnboundedSender<Inbound>,
}

impl Item {
    fn send(&self, event: TrayEvent) {
        // The receiver is gone only once the app is ending.
        let _ = self.inbound.send(Inbound::Tray(event));
    }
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
                            item.send(event.clone());
                        }
                    }),
                    ..StandardItem::default()
                }
                .into()
            })
            .collect()
    }

    fn tray_unavailable(&self, reason: ksni::Error) -> bool {
        self.available.store(false, Ordering::SeqCst);
        self.send(TrayEvent::Unavailable { generation: self.generation, reason: reason.to_string() });
        // Kept: a desktop's shell may come up, or come back.
        true
    }

    fn tray_available(&self) {
        self.available.store(true, Ordering::SeqCst);
        self.send(TrayEvent::Shown { generation: self.generation });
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

/// Shows the icon until `stopped`, following `status`.
async fn run(
    generation: u64,
    mut status: watch::Receiver<TrayStatus>,
    mut stopped: oneshot::Receiver<()>,
    inbound: UnboundedSender<Inbound>,
) {
    let unavailable = |reason: String| {
        let _ = inbound.send(Inbound::Tray(TrayEvent::Unavailable { generation, reason }));
    };
    let icons = tokio::task::spawn_blocking(icons).await.unwrap_or_default();
    let available = Arc::new(AtomicBool::new(true));
    let item = Item {
        status: status.borrow_and_update().clone(),
        icons,
        generation,
        available: Arc::clone(&available),
        inbound: inbound.clone(),
    };
    // With no host yet the item waits for one, and says it is unavailable.
    let handle = match item.assume_sni_available(true).spawn().await {
        Ok(handle) => handle,
        Err(err) => return unavailable(err.to_string()),
    };
    if available.load(Ordering::SeqCst) {
        let _ = inbound.send(Inbound::Tray(TrayEvent::Shown { generation }));
    }
    loop {
        tokio::select! {
            changed = status.changed() => {
                if changed.is_err() {
                    break;
                }
                let next = status.borrow_and_update().clone();
                if handle.update(|item| item.status = next).await.is_none() {
                    break;
                }
            }
            _ = &mut stopped => break,
        }
    }
    handle.shutdown().await;
}

#[cfg(test)]
#[path = "linux_tests.rs"]
mod tests;
