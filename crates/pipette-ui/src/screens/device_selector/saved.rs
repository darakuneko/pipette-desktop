// SPDX-License-Identifier: GPL-2.0-or-later
//! The saved files of the File tab: the stored keyboards, the saved layouts of
//! one of them, and opening a layout as a file (`refreshPipetteFileEntries`
//! and `handleOpenPipetteFileEntry` of `useDeviceLifecycle.ts`).

use std::sync::Arc;

use gpui_kit::base::Button as BaseButton;
use gpui_kit::{
    AnyElement, AppContext as _, Context, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, ScrollHandle, SharedString, Styled as _, TestSupportExt as _, Window, div,
};
use pipette_js_json::Value;
use pipette_keyboard_data::vil_file::VILFILE_CURRENT_VERSION;
use pipette_keyboard_stores::{StoreContext, list_snapshots, list_stored_keyboards, load_snapshot};
use pipette_session::Device;

use super::parts::Detail;
use super::{DeviceSelector, FileKind};
use crate::assets::IconName;
use crate::components::Icon;
use crate::i18n::{Args, Translate as _};
use crate::metrics::{ICON_XS, LINE_SM, TEXT_2XS, TEXT_SM, rem, space};
use crate::screens::tracked::tracked;
use crate::state::app_state;
use crate::state::settings_sync::dates;
use crate::theme::ActivePalette as _;

/// A stored keyboard with layouts to open.
#[derive(Debug)]
struct Keyboard {
    uid: String,
    name: String,
    count: usize,
}

/// A saved layout.
#[derive(Debug)]
struct SavedFile {
    uid: String,
    id: String,
    label: String,
    keyboard: String,
    saved_at: String,
}

#[derive(Debug, Default)]
struct Read {
    keyboards: Vec<Keyboard>,
    /// The newest first.
    files: Vec<SavedFile>,
}

/// Whether an entry is in the format this app opens.
fn current(version: Option<&Value>) -> bool {
    match version {
        None | Some(Value::Null) => true,
        Some(Value::Number(n)) => *n >= f64::from(VILFILE_CURRENT_VERSION),
        Some(_) => false,
    }
}

fn read(stores: &StoreContext) -> Option<Read> {
    let listed = list_stored_keyboards(stores)
        .map_err(|err| log::warn!("The stored keyboards could not be listed: {err}"))
        .ok()?;
    let mut read = Read::default();
    for keyboard in listed {
        let Ok(entries) = list_snapshots(stores, &keyboard.uid) else { continue };
        let name = keyboard.name.as_str().unwrap_or(&keyboard.uid).to_owned();
        let before = read.files.len();
        for entry in entries.iter().filter(|entry| current(entry.get("vilVersion"))) {
            let Some(id) = entry.id() else { continue };
            let text = |key: &str| entry.get(key).and_then(Value::as_str);
            read.files.push(SavedFile {
                uid: keyboard.uid.clone(),
                id: id.to_string_lossy().into_owned(),
                label: text("label").unwrap_or_default().to_owned(),
                keyboard: name.clone(),
                saved_at: text("updatedAt").or_else(|| text("savedAt")).unwrap_or_default().to_owned(),
            });
        }
        let count = read.files.len() - before;
        if count > 0 {
            read.keyboards.push(Keyboard { uid: keyboard.uid, name, count });
        }
    }
    read.files.sort_by(|a, b| b.saved_at.cmp(&a.saved_at));
    Some(read)
}

#[derive(Default)]
pub(super) struct SavedFiles {
    read: Arc<Read>,
    /// The keyboard whose layouts are listed.
    selected: Option<String>,
    /// Counts the reads, so that an older answer is dropped.
    request: u64,
    /// The syncs seen when the list was last read; `None` before the tab was
    /// first opened.
    synced: Option<u64>,
    scroll: ScrollHandle,
}

impl DeviceSelector {
    /// The File tab was chosen: the keyboards, read again.
    pub(super) fn open_saved_files(&mut self, cx: &mut Context<Self>) {
        self.saved.selected = None;
        self.read_saved_files(cx);
    }

    /// Reads the list again after a sync, once it has been read.
    pub(super) fn follow_synced(&mut self, cx: &mut Context<Self>) {
        let synced = app_state(cx).layouts.read(cx).synced();
        if self.saved.synced.is_some_and(|seen| seen != synced) {
            self.read_saved_files(cx);
        }
    }

    fn read_saved_files(&mut self, cx: &mut Context<Self>) {
        self.saved.synced = Some(app_state(cx).layouts.read(cx).synced());
        self.saved.request += 1;
        let request = self.saved.request;
        let stores = app_state(cx).backend().services.stores.clone();
        let task = cx.background_spawn(async move { read(&stores) });
        cx.spawn(async move |this, cx| {
            let Some(read) = task.await else { return };
            let _ = this.update(cx, |this, cx| {
                if this.saved.request == request {
                    this.saved.read = Arc::new(read);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Opens the saved layout `id` of the keyboard `uid` as a file.
    fn open_saved(&mut self, uid: String, id: String, cx: &mut Context<Self>) {
        self.clear_file_error(cx);
        let found = self.saved.read.files.iter().find(|file| file.uid == uid && file.id == id);
        let Some((keyboard, label)) = found.map(|file| (file.keyboard.clone(), file.label.clone())) else {
            return;
        };
        let label = if label.is_empty() { keyboard.clone() } else { label };
        let stores = app_state(cx).backend().services.stores.clone();
        let task = cx.background_spawn(async move { load_snapshot(&stores, &uid, &id) });
        cx.spawn(async move |this, cx| {
            let loaded = task.await;
            let _ = this.update(cx, |this, cx| match loaded {
                Ok(text) => {
                    let session = app_state(cx).session.read(cx).handle();
                    drop(session.open_file(text, keyboard, label));
                }
                Err(err) => {
                    log::warn!("The saved layout could not be read: {err}");
                    this.file_error = Some(FileKind::Layout);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn file_tab(
        &self,
        devices: &[Device],
        connecting: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let selected = self.saved.selected.as_deref();
        let (content, title, list, button_id) = match selected {
            None => (
                "file-tab-content",
                self.section_title(cx.t("app.selectKeyboard"), cx).into_any_element(),
                self.saved_keyboards(devices, window, cx),
                "pipette-file-button",
            ),
            Some(uid) => (
                "file-entries-content",
                self.entries_title(uid, window, cx),
                self.saved_layouts(uid, connecting, window, cx),
                "pipette-file-button-entry",
            ),
        };
        let label = cx.t("app.loadPipetteFile");
        let load = self.load_button(button_id, FileKind::Layout, label, connecting, window, cx);
        div()
            .id(content)
            .test_support()
            .flex()
            .flex_col()
            .child(div().mb(space(5.)).flex().flex_col().child(title).child(list))
            .child(Self::separator(cx))
            .child(load)
            .into_any_element()
    }

    /// The keyboards with saved layouts that are not plugged in.
    fn saved_keyboards(&self, devices: &[Device], window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let read = Arc::clone(&self.saved.read);
        let rows: Vec<AnyElement> = read
            .keyboards
            .iter()
            .filter(|keyboard| !devices.iter().any(|device| device.info.product_name == keyboard.name))
            .enumerate()
            .map(|(index, keyboard)| {
                let count = cx.t_args("app.fileCount", &Args::new().with("count", keyboard.count as f64));
                let label = SharedString::from(format!("{} {count}", keyboard.name));
                let uid = keyboard.uid.clone();
                let name = keyboard.name.clone().into();
                let id = ("pipette-keyboard-entry", index);
                self.entry(id, label, name, Detail::Text(count), window, cx)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.saved.selected = Some(uid.clone());
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();
        let empty = rows.is_empty().then(|| {
            div()
                .id("no-file-message")
                .test_support()
                .py(space(4.))
                .w_full()
                .flex()
                .justify_center()
                .text_size(TEXT_SM)
                .line_height(LINE_SM)
                .text_color(cx.palette().content_muted)
                .child(cx.t("app.noSavedFiles"))
        });
        Self::list_box("pipette-keyboard-list", &self.saved.scroll)
            .children(rows)
            .children(empty)
            .into_any_element()
    }

    /// Back to the keyboards, with the name of the one listed.
    fn entries_title(&self, uid: &str, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let small = |text: &str| tracked(&text.to_uppercase(), rem(1.));
        let name = self.saved.read.keyboards.iter().find(|keyboard| keyboard.uid == uid);
        let name = name.map(|keyboard| small(&keyboard.name));
        let back = cx.t("common.back");
        let button = BaseButton::new("file-back-button")
            .accessibility_label(back.clone())
            .flex()
            .items_center()
            .gap(space(0.5))
            .cursor_pointer()
            .text_color(palette.content_muted)
            .hover(move |style| style.text_color(palette.content_secondary))
            .on_click(cx.listener(|this, _, _, cx| {
                this.saved.selected = None;
                this.clear_file_error(cx);
                cx.notify();
            }))
            .child(Icon::new(IconName::ChevronLeft).size(ICON_XS))
            .child(small(&back));
        div()
            .mb(space(2.5))
            .flex()
            .items_center()
            .justify_between()
            .pl(space(0.5))
            .text_size(TEXT_2XS)
            .line_height(rem(15.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(palette.content_muted)
            .child(Self::ringed_small(button, "file-back-button", window, cx))
            .children(name)
            .into_any_element()
    }

    fn saved_layouts(
        &self,
        uid: &str,
        connecting: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let read = Arc::clone(&self.saved.read);
        let rows: Vec<AnyElement> = read
            .files
            .iter()
            .filter(|file| file.uid == uid)
            .enumerate()
            .map(|(index, file)| {
                let title = if file.label.is_empty() { &file.keyboard } else { &file.label };
                let date = dates::seconds(&file.saved_at);
                let label = SharedString::from(format!("{title} {date}"));
                let (uid, id) = (file.uid.clone(), file.id.clone());
                let title = title.clone().into();
                self.entry(("pipette-file-entry", index), label, title, Detail::Code(date), window, cx)
                    .disabled(connecting)
                    .on_click(cx.listener(move |this, _, _, cx| this.open_saved(uid.clone(), id.clone(), cx)))
                    .into_any_element()
            })
            .collect();
        Self::list_box("pipette-file-list", &self.saved.scroll).children(rows).into_any_element()
    }
}
