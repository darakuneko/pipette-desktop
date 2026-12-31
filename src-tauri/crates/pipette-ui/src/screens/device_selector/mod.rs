// SPDX-License-Identifier: GPL-2.0-or-later
//! The list of keyboards, shown while nothing is open (DeviceSelector.tsx),
//! with the Data and Settings windows its header opens. Its Analyze tab
//! opens the Analyze page. The saved files of the File tab are not built yet.

mod errors;
mod parts;
mod windows;

use std::path::{Path, PathBuf};

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    PathPromptOptions, Render, ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, TestSupportExt as _, Window, div,
};
use pipette_session::{ConnectStage, Connection, Device};

use errors::{Dismissal, ErrorPlace, place_of};
use windows::Windows;

use crate::components::RemStyled as _;
use crate::i18n::Translate as _;
use crate::metrics::{LINE_SM, LINE_XS, RADIUS_2XL, TEXT_SM, TEXT_XS, rem, space};
use crate::screens::settings_windows::sync_banner;
use crate::state::{AnalyzeOrigin, analyze_model, app_state, settings_sync};
use crate::theme::ActivePalette as _;

/// The height of the device list (`min-h-device-list`).
const LIST_HEIGHT: f32 = 340.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Keyboard,
    File,
    Analyze,
}

/// A file that could not be read before the session saw it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FileKind {
    Definition,
    Layout,
}

pub(super) struct DeviceSelector {
    tab: Tab,
    file_error: Option<FileKind>,
    dismiss_file: Dismissal,
    dismiss_device: Dismissal,
    scroll: ScrollHandle,
    windows: Windows,
    _session: Subscription,
    _sync: Subscription,
}

impl DeviceSelector {
    pub(super) fn new(_: &mut Window, cx: &mut Context<Self>) -> Self {
        let session = app_state(cx).session.clone();
        let session = cx.observe(&session, |this: &mut Self, session, cx| {
            // The windows belong to the list: they go once a keyboard is open.
            let connection = &session.read(cx).snapshot().connection;
            if !matches!(
                connection,
                Connection::Disconnected | Connection::Connecting { stage: ConnectStage::Opening, .. }
            ) {
                this.windows.close(cx);
            }
            cx.notify();
        });
        let sync = settings_sync::model(cx);
        let sync = cx.observe(&sync, |_, _, cx| cx.notify());
        Self {
            tab: Tab::default(),
            file_error: None,
            dismiss_file: Dismissal::default(),
            dismiss_device: Dismissal::default(),
            scroll: ScrollHandle::new(),
            windows: Windows::default(),
            _session: session,
            _sync: sync,
        }
    }

    fn set_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        // The Analyze tab is a page of its own; Back returns to the list's
        // keyboards.
        let tab = if tab == Tab::Analyze {
            analyze_model(cx).update(cx, |analyze, cx| analyze.open(AnalyzeOrigin::DeviceList, cx));
            Tab::Keyboard
        } else {
            tab
        };
        self.tab = tab;
        self.clear_file_error(cx);
        cx.notify();
    }

    fn clear_file_error(&mut self, cx: &mut Context<Self>) {
        self.file_error = None;
        let session = app_state(cx).session.read(cx);
        if session.snapshot().error.and_then(place_of) == Some(ErrorPlace::File) {
            session.handle().clear_error();
        }
    }

    fn connect(device: Device, cx: &mut App) {
        // The answer shows in the snapshot.
        drop(app_state(cx).session.read(cx).handle().connect(device));
    }

    /// Asks for a file and opens it.
    fn open_file(&mut self, kind: FileKind, cx: &mut Context<Self>) {
        self.clear_file_error(cx);
        let prompt = cx.t(match kind {
            FileKind::Definition => "app.loadDummy",
            FileKind::Layout => "app.loadPipetteFile",
        });
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(prompt),
        });
        cx.spawn(async move |this, cx| {
            let path = match chosen_path(chosen.await.map(|answer| answer.map_err(|e| format!("{e:#}")))) {
                Ok(Some(path)) => path,
                Ok(None) => return,
                Err(reason) => {
                    log::error!("The file dialog failed: {reason}");
                    let _ = this.update(cx, |this, cx| this.loaded(kind, None, cx));
                    return;
                }
            };
            let read = cx.background_spawn(async move { read_text(&path) }).await;
            let _ = this.update(cx, |this, cx| this.loaded(kind, read, cx));
        })
        .detach();
    }

    fn loaded(&mut self, kind: FileKind, read: Option<(PathBuf, String)>, cx: &mut Context<Self>) {
        let Some((path, text)) = read else {
            self.file_error = Some(kind);
            cx.notify();
            return;
        };
        let session = app_state(cx).session.read(cx).handle();
        match kind {
            FileKind::Definition => drop(session.open_dummy(text)),
            FileKind::Layout => {
                let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                drop(session.open_file(text, "Keyboard".to_owned(), stem));
            }
        }
    }

    fn keyboard_tab(&self, devices: &[Device], connecting: bool, cx: &mut Context<Self>) -> AnyElement {
        let title = self.section_title(cx.t("app.selectDevices"), cx);
        let rows: Vec<AnyElement> = devices
            .iter()
            .enumerate()
            .map(|(index, device)| {
                let info = &device.info;
                let name = if info.product_name.is_empty() {
                    "Unknown Device".to_owned()
                } else {
                    info.product_name.clone()
                };
                let mut id = format!("{:04x}:{:04x}", info.vendor_id, info.product_id);
                match info.device_type {
                    pipette_hid::DeviceType::Vial => {}
                    pipette_hid::DeviceType::Via => id.push_str(" (via)"),
                    pipette_hid::DeviceType::Bootloader => id.push_str(" (bootloader)"),
                }
                let label = SharedString::from(format!("{name} {id}"));
                let device = device.clone();
                self.entry(("device-button", index), label, name.into(), id, cx)
                    .disabled(connecting)
                    .when(connecting, |this| this.opacity(0.5))
                    .on_click(move |_, _, cx| Self::connect(device.clone(), cx))
                    .into_any_element()
            })
            .collect();
        let palette = cx.palette();
        let empty = devices.is_empty().then(|| {
            div()
                .id("no-device-message")
                .test_support()
                .py(space(4.))
                .w_full()
                .flex()
                .justify_center()
                .text_size(TEXT_SM)
                .line_height(LINE_SM)
                .text_color(palette.content_muted)
                .child(cx.t("app.deviceNotConnected"))
        });
        let list = div()
            .id("device-list")
            .test_support()
            .h(rem(LIST_HEIGHT))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .flex()
            .flex_col()
            .gap(space(2.))
            .pb(space(2.))
            .pr(space(1.))
            .children(rows)
            .children(empty);
        let dummy =
            self.load_button("dummy-button", FileKind::Definition, cx.t("app.loadDummy"), connecting, cx);
        div()
            .flex()
            .flex_col()
            .child(div().mb(space(5.)).flex().flex_col().child(title).child(list))
            .child(Self::separator(cx))
            .child(dummy)
            .into_any_element()
    }

    /// The saved files are not listed yet; a `.pipette` file can be loaded.
    fn file_tab(&self, cx: &mut Context<Self>) -> AnyElement {
        let load =
            self.load_button("pipette-file-button", FileKind::Layout, cx.t("app.loadPipetteFile"), false, cx);
        div()
            .id("file-tab-content")
            .test_support()
            .flex()
            .flex_col()
            .child(div().mb(space(5.)).h(rem(LIST_HEIGHT + 25.)))
            .child(Self::separator(cx))
            .child(load)
            .into_any_element()
    }
}

/// The file chosen in a dialog, `None` when the dialog was closed without
/// one, or why the dialog could not be shown (no file chooser on the system).
fn chosen_path<E>(
    answer: Result<Result<Option<Vec<PathBuf>>, String>, E>,
) -> Result<Option<PathBuf>, String> {
    match answer {
        Ok(Ok(paths)) => Ok(paths.and_then(|paths| paths.into_iter().next())),
        Ok(Err(reason)) => Err(reason),
        // The window that asked is gone.
        Err(_) => Ok(None),
    }
}

/// A file and its text.
fn read_text(path: &Path) -> Option<(PathBuf, String)> {
    match std::fs::read_to_string(path) {
        Ok(text) => Some((path.to_owned(), text)),
        Err(err) => {
            log::warn!("{} could not be read: {err}", path.display());
            None
        }
    }
}

impl Render for DeviceSelector {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let snapshot = app_state(cx).session.read(cx).snapshot().clone();
        let connecting =
            matches!(snapshot.connection, Connection::Connecting { stage: ConnectStage::Opening, .. });
        let error = snapshot.error.and_then(|error| Some((place_of(error)?, error.key()?)));
        let at = |place| error.filter(|(p, _)| *p == place).map(|(_, key)| cx.t(key));
        let file_message = self
            .file_error
            .map(|kind| {
                cx.t(match kind {
                    FileKind::Definition => "error.sideloadFailed",
                    FileKind::Layout => "error.loadFailed",
                })
            })
            .or_else(|| at(ErrorPlace::File));
        let device_message = at(ErrorPlace::Device);
        let warning = at(ErrorPlace::Warning);
        let file_error = self.error_box("file-load-error", ErrorPlace::File, file_message, cx);
        let device_error = self.error_box("device-error", ErrorPlace::Device, device_message, cx);
        let header = self.header(connecting, cx);
        let sync_status = self.sync_status(cx);
        // Over the top edge: the list fills the whole window.
        let banner = sync_banner(cx).map(|banner| div().absolute().top_0().left_0().right_0().child(banner));
        let tabs = self.tabs(cx);
        let content = match self.tab {
            Tab::Keyboard => Some(self.keyboard_tab(&snapshot.devices, connecting, cx)),
            Tab::File => Some(self.file_tab(cx)),
            // Never the list's tab: `set_tab` opens the page instead.
            Tab::Analyze => None,
        };
        let palette = cx.palette();
        let small = |text: SharedString| div().text_size(TEXT_XS).line_height(LINE_XS).child(text);
        let warning = warning.map(|warning| {
            small(warning)
                .id("device-warning")
                .test_support()
                .mt(space(3.))
                .flex()
                .justify_center()
                .text_color(palette.warning)
        });
        let udev = (self.tab == Tab::Keyboard && snapshot.devices.is_empty())
            .then(|| small(cx.t("app.udevHelp")).mt(space(4.)).text_color(palette.content_muted));
        let card = div()
            .id("device-selector")
            .test_support()
            .w(rem(384.))
            .flex()
            .flex_col()
            .rounded(RADIUS_2XL)
            .border_rem(1.)
            .border_color(palette.edge)
            .bg(palette.surface_alt)
            .px(space(8.))
            .pb(space(7.))
            .pt(space(9.))
            .child(header)
            .children(file_error)
            .children(device_error)
            .child(tabs)
            .children(content)
            .children(warning)
            .children(sync_status)
            .children(udev);
        div()
            .relative()
            .flex_1()
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .bg(palette.surface)
            .child(card)
            .children(banner)
            .children(self.windows.elements())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dialog_that_cannot_be_shown_is_not_a_cancel() {
        let path = PathBuf::from("/tmp/a.pipette");
        assert_eq!(chosen_path::<()>(Ok(Ok(Some(vec![path.clone()])))), Ok(Some(path)));
        assert_eq!(chosen_path::<()>(Ok(Ok(None))), Ok(None));
        assert_eq!(chosen_path(Err(())), Ok(None));
        let failed = chosen_path::<()>(Ok(Err("no portal".to_owned())));
        assert_eq!(failed, Err("no portal".to_owned()));
    }
}
