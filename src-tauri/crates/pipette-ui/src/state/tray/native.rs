// SPDX-License-Identifier: GPL-2.0-or-later
//! The tray icon on Windows (the notification area) and macOS (the menu
//! bar), as the Tauri app makes it: the menu opens on a click on macOS; on
//! Windows a left click shows the window and a right click opens the menu.

use tokio::sync::mpsc::UnboundedSender;
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use super::status::{self, RowKind, TrayStatus};
use crate::state::backend::Inbound;
use crate::state::os::{TrayEvent, TrayPort};

/// The icon: the app icon on Windows, on macOS the black template that the
/// menu bar tints.
#[cfg(target_os = "windows")]
const ICON: &[u8] = include_bytes!("../../../../../../build/icon.png");
#[cfg(target_os = "macos")]
const ICON: &[u8] = include_bytes!("../../../../../icons/tray-template.png");

/// The size the Windows icon is scaled to.
#[cfg(target_os = "windows")]
const ICON_SIZE: u32 = 32;

/// The longest tooltip a Windows icon takes, in UTF-16 units.
const WINDOWS_TOOLTIP_UNITS: usize = 127;

pub(crate) struct NativeTray {
    inbound: UnboundedSender<Inbound>,
    icon: Option<TrayIcon>,
}

fn event_of(id: &str) -> Option<TrayEvent> {
    match id {
        status::SHOW => Some(TrayEvent::Show),
        status::QUIT => Some(TrayEvent::Quit),
        _ => None,
    }
}

impl NativeTray {
    pub(crate) fn new(inbound: UnboundedSender<Inbound>) -> Self {
        let clicks = inbound.clone();
        MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
            if let Some(event) = event_of(event.id().as_ref()) {
                let _ = clicks.send(Inbound::Tray(event));
            }
        }));
        let clicks = inbound.clone();
        TrayIconEvent::set_event_handler(Some(move |event| {
            if cfg!(target_os = "windows")
                && let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
            {
                let _ = clicks.send(Inbound::Tray(TrayEvent::Show));
            }
        }));
        Self { inbound, icon: None }
    }

    fn build(status: &TrayStatus) -> Result<TrayIcon, String> {
        let builder = TrayIconBuilder::new()
            .with_menu(Box::new(menu(status)?))
            .with_tooltip(tooltip(status))
            .with_menu_on_left_click(cfg!(target_os = "macos"))
            .with_icon(icon()?)
            .with_icon_as_template(cfg!(target_os = "macos"));
        builder.build().map_err(|err| err.to_string())
    }
}

impl TrayPort for NativeTray {
    fn show(&mut self, generation: u64, status: &TrayStatus) {
        let event = match Self::build(status) {
            Ok(icon) => {
                self.icon = Some(icon);
                TrayEvent::Shown { generation }
            }
            Err(reason) => TrayEvent::Unavailable { generation, reason },
        };
        let _ = self.inbound.send(Inbound::Tray(event));
    }

    fn update(&mut self, status: &TrayStatus) {
        let Some(icon) = &self.icon else { return };
        if let Err(err) = icon.set_tooltip(Some(tooltip(status))) {
            log::warn!("The tray tooltip could not be set: {err}");
        }
        match menu(status) {
            Ok(menu) => icon.set_menu(Some(Box::new(menu))),
            Err(err) => log::warn!("The tray menu could not be made: {err}"),
        }
    }

    fn remove(&mut self) {
        self.icon = None;
    }
}

fn tooltip(status: &TrayStatus) -> String {
    let tooltip = status.tooltip();
    if cfg!(target_os = "windows") {
        status::truncate_utf16(&tooltip, WINDOWS_TOOLTIP_UNITS).to_owned()
    } else {
        tooltip
    }
}

fn menu(status: &TrayStatus) -> Result<Menu, String> {
    let menu = Menu::new();
    for row in status.menu_rows() {
        let added = if row.kind == RowKind::Separator {
            menu.append(&PredefinedMenuItem::separator())
        } else {
            menu.append(&MenuItem::with_id(row.id, row.label, row.enabled, None))
        };
        added.map_err(|err| err.to_string())?;
    }
    Ok(menu)
}

fn icon() -> Result<Icon, String> {
    let image = image::load_from_memory_with_format(ICON, image::ImageFormat::Png)
        .map_err(|err| err.to_string())?
        .to_rgba8();
    #[cfg(target_os = "windows")]
    let image = image::imageops::resize(&image, ICON_SIZE, ICON_SIZE, image::imageops::FilterType::Triangle);
    let (width, height) = image.dimensions();
    Icon::from_rgba(image.into_raw(), width, height).map_err(|err| err.to_string())
}
