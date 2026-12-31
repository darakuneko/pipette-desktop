// SPDX-License-Identifier: GPL-2.0-or-later
//! The dialogs opened from the picker: one dynamic entry, one macro,
//! everything of a kind as JSON, a QMK settings tab, or the lighting. The keymap pane gives
//! each what the keyboard holds now and does what it asks; a write that fails
//! leaves the dialog with what was typed.

use std::sync::Arc;

use gpui_kit::{
    AnyElement, AppContext as _, Context, Entity, IntoElement, SharedString, Subscription, Window,
};
use pipette_keyboard_data::MacroAction;
use pipette_session::{DynamicEntry, EditResult, EntriesResult, Keyboard, Mode, Snapshot, Ticket};

use super::KeymapPane;
use super::lighting::{self, LightingDialog};
use super::picker_props::Source;
use super::qmk_dialog::{self, QmkDialog};
use crate::editors::json::model::{Held, JsonWrite};
use crate::editors::json::{JsonDialog, JsonDialogEvent, JsonDialogProps};
use crate::editors::macros::draft::{MacroSet, MacroWrite};
use crate::editors::macros::{MacroDialog, MacroDialogEvent, MacroDialogProps};
use crate::editors::model::Entry;
use crate::editors::{EntryDialog, EntryDialogEvent, EntryDialogProps};
use crate::i18n::{Args, Translate as _};
use crate::picker::PickerProps;
use crate::picker::entries::EntryKind;
use crate::state::app_state;

/// What the picker asks to open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DialogRequest {
    Entry(EntryKind, usize),
    Json(EntryKind),
    /// The QMK settings tab of this name.
    Settings(&'static str),
    Lighting,
}

enum View {
    Entry(Entity<EntryDialog>),
    Macro(Entity<MacroDialog>),
    Json(Entity<JsonDialog>),
    Qmk(Entity<QmkDialog>),
    Lighting(Entity<LightingDialog>),
}

/// A JSON apply on its way.
enum Writing {
    Entries(Ticket<EntriesResult>),
    Macros(Ticket<EditResult>),
}

pub(super) struct Dialog {
    view: View,
    /// The entries the dialog edits; none for the settings.
    kind: Option<EntryKind>,
    index: usize,
    generation: u64,
    /// The keyboard and unlock state the dialog was last given.
    given: Arc<Keyboard>,
    _subscription: Subscription,
}

impl Dialog {
    pub(super) fn element(&self) -> AnyElement {
        match &self.view {
            View::Entry(view) => view.clone().into_any_element(),
            View::Macro(view) => view.clone().into_any_element(),
            View::Json(view) => view.clone().into_any_element(),
            View::Qmk(view) => view.clone().into_any_element(),
            View::Lighting(view) => view.clone().into_any_element(),
        }
    }
}

/// The entry `index` of `kind` as the keyboard holds it.
fn entry(keyboard: &Keyboard, kind: EntryKind, index: usize) -> Option<Entry> {
    match kind {
        EntryKind::TapDance => keyboard.tap_dance(index).map(Entry::TapDance),
        EntryKind::Combo => keyboard.combo(index).map(Entry::Combo),
        EntryKind::KeyOverride => keyboard.key_override(index).map(Entry::KeyOverride),
        EntryKind::AltRepeatKey => keyboard.alt_repeat_key(index).map(Entry::AltRepeatKey),
        EntryKind::Macro => None,
    }
}

fn entry_count(keyboard: &Keyboard, kind: EntryKind) -> usize {
    let counts = keyboard.dynamic_counts;
    match kind {
        EntryKind::TapDance => usize::from(counts.tap_dance),
        EntryKind::Combo => usize::from(counts.combo),
        EntryKind::KeyOverride => usize::from(counts.key_override),
        EntryKind::AltRepeatKey => usize::from(counts.alt_repeat_key),
        EntryKind::Macro => keyboard.data.macro_count,
    }
}

fn macro_set(keyboard: &Keyboard, mode: Mode) -> MacroSet {
    let data = &keyboard.data;
    let set = MacroSet::new(
        &data.macro_buffer,
        data.macro_count,
        data.macro_buffer_size,
        data.vial_protocol as i32,
    );
    if mode == Mode::Device { set } else { set.of_file() }
}

fn dynamic(entry: Entry) -> DynamicEntry {
    match entry {
        Entry::TapDance(e) => DynamicEntry::TapDance(e),
        Entry::Combo(e) => DynamicEntry::Combo(e),
        Entry::KeyOverride(e) => DynamicEntry::KeyOverride(e),
        Entry::AltRepeatKey(e) => DynamicEntry::AltRepeatKey(e),
    }
}

impl KeymapPane {
    /// The picker of a dialog, from the keyboard alone.
    fn dialog_picker(
        &mut self,
        snapshot: &Snapshot,
        keyboard: &Keyboard,
        mode: Mode,
        cx: &mut Context<Self>,
    ) -> PickerProps {
        let state = app_state(cx);
        let (editor, labels, config) = (state.editor.clone(), state.labels.clone(), state.config.clone());
        let layout = snapshot.settings.as_ref().map_or_else(
            || editor.read(cx).local_layout().to_owned(),
            |s| s.prefs.keyboard_layout.to_string_lossy().into_owned(),
        );
        let pack = labels.update(cx, |labels, _| labels.pack(&layout));
        let config = config.read(cx);
        let picked = Default::default();
        let source = Source {
            keyboard,
            mode,
            settings: snapshot.settings.as_deref(),
            selected: None,
            picked: &picked,
            labels: pack.as_deref(),
            scale: editor.read(cx).keymap_scale(cx),
            default_view: config.text("defaultBasicViewType").unwrap_or("ansi"),
            default_split: config.text("defaultSplitKeyMode").unwrap_or("split"),
        };
        source.picker(editor.read(cx).layer())
    }

    fn quick_select(snapshot: &Snapshot, cx: &Context<Self>) -> bool {
        snapshot.settings.as_ref().map_or_else(
            || app_state(cx).config.read(cx).flag("defaultQuickSelect"),
            |s| s.prefs.quick_select,
        )
    }

    fn entry_props(
        &mut self,
        snapshot: &Snapshot,
        keyboard: &Keyboard,
        mode: Mode,
        kind: EntryKind,
        index: usize,
        cx: &mut Context<Self>,
    ) -> Option<EntryDialogProps> {
        let entry = entry(keyboard, kind, index)?;
        Some(EntryDialogProps {
            session: snapshot.generation,
            index,
            entry,
            picker: self.dialog_picker(snapshot, keyboard, mode, cx),
            quick_select: Self::quick_select(snapshot, cx),
            unlocked: keyboard.unlocked(),
            dummy: mode != Mode::Device,
            favorites: None,
        })
    }

    fn macro_props(
        &mut self,
        snapshot: &Snapshot,
        keyboard: &Keyboard,
        mode: Mode,
        index: usize,
        cx: &mut Context<Self>,
    ) -> Option<MacroDialogProps> {
        let data = &keyboard.data;
        (index < data.macro_count).then_some(())?;
        Some(MacroDialogProps {
            session: snapshot.generation,
            index,
            count: data.macro_count,
            buffer_size: data.macro_buffer_size,
            vial_protocol: data.vial_protocol as i32,
            buffer: data.macro_buffer.clone().into(),
            picker: self.dialog_picker(snapshot, keyboard, mode, cx),
            layers: keyboard.layers(),
            quick_select: Self::quick_select(snapshot, cx),
            auto_advance: app_state(cx).editor.read(cx).auto_advance(cx),
            unlocked: keyboard.unlocked(),
            dummy: mode != Mode::Device,
            favorites: None,
        })
    }

    fn json_props(
        snapshot: &Snapshot,
        keyboard: &Keyboard,
        mode: Mode,
        kind: EntryKind,
    ) -> Option<JsonDialogProps> {
        let count = entry_count(keyboard, kind);
        let held = if kind == EntryKind::Macro {
            Held::Macros(macro_set(keyboard, mode))
        } else {
            Held::Entries((0..count).map(|i| entry(keyboard, kind, i)).collect::<Option<_>>()?)
        };
        (count > 0).then(|| JsonDialogProps {
            session: snapshot.generation,
            kind,
            held,
            table: Arc::new(keyboard.table.clone()),
            vial_protocol: keyboard.data.vial_protocol as i32,
            unlocked: keyboard.unlocked(),
        })
    }

    /// Opens what the picker asked for. A macro is edited only unlocked: a
    /// locked keyboard is asked to unlock instead.
    pub(super) fn open_dialog(
        &mut self,
        request: DialogRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let snapshot = Arc::clone(app_state(cx).session.read(cx).snapshot());
        let (Some(keyboard), Some(mode)) = (snapshot.keyboard.clone(), snapshot.connection.mode()) else {
            return;
        };
        let (kind, index) = match request {
            DialogRequest::Entry(kind, index) => (Some(kind), index),
            DialogRequest::Json(kind) => (Some(kind), 0),
            DialogRequest::Settings(_) | DialogRequest::Lighting => (None, 0),
        };
        if kind == Some(EntryKind::Macro) && !keyboard.unlocked() {
            app_state(cx).session.read(cx).commands().request_unlock(true);
            return;
        }
        let opened = match request {
            DialogRequest::Entry(EntryKind::Macro, index) => {
                let Some(props) = self.macro_props(&snapshot, &keyboard, mode, index, cx) else { return };
                let view = cx.new(|cx| MacroDialog::new(props, window, cx));
                let events = cx.subscribe_in(&view, window, |this, view, event: &MacroDialogEvent, _, cx| {
                    this.macro_event(view, event, cx);
                });
                (View::Macro(view), events)
            }
            DialogRequest::Entry(kind, index) => {
                let Some(props) = self.entry_props(&snapshot, &keyboard, mode, kind, index, cx) else {
                    return;
                };
                let view = cx.new(|cx| EntryDialog::new(props, window, cx));
                let events = cx.subscribe_in(&view, window, |this, view, event: &EntryDialogEvent, _, cx| {
                    this.entry_event(view, *event, cx);
                });
                (View::Entry(view), events)
            }
            DialogRequest::Json(kind) => {
                let Some(props) = Self::json_props(&snapshot, &keyboard, mode, kind) else { return };
                let view = cx.new(|cx| JsonDialog::new(props, window, cx));
                let events = cx.subscribe_in(&view, window, |this, view, event: &JsonDialogEvent, _, cx| {
                    this.json_event(view, event, cx);
                });
                (View::Json(view), events)
            }
            DialogRequest::Settings(name) => {
                let Some(tab) = crate::state::qmk_form::tab(name) else { return };
                let snapshot = Arc::clone(&snapshot);
                let view = cx.new(|cx| QmkDialog::new(tab, snapshot, window, cx));
                let events = cx.subscribe(&view, |this, _, _: &qmk_dialog::Closed, cx| this.close_dialog(cx));
                (View::Qmk(view), events)
            }
            DialogRequest::Lighting => {
                let generation_snapshot = Arc::clone(&snapshot);
                let view = cx.new(|cx| LightingDialog::new(generation_snapshot, &keyboard, window, cx));
                let events = cx.subscribe(&view, |this, _, _: &lighting::Closed, cx| this.close_dialog(cx));
                (View::Lighting(view), events)
            }
        };
        let (view, events) = opened;
        self.dialog = Some(Dialog {
            view,
            kind,
            index,
            generation: snapshot.generation,
            given: keyboard,
            _subscription: events,
        });
        cx.notify();
    }

    /// Gives the open dialog what the keyboard holds now; drops it when the
    /// keyboard or its entry is gone.
    pub(super) fn follow_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = &self.dialog else { return };
        let snapshot = Arc::clone(app_state(cx).session.read(cx).snapshot());
        let same = |keyboard: &Arc<Keyboard>| {
            snapshot.generation == dialog.generation
                && dialog.kind.is_none_or(|kind| dialog.index < entry_count(keyboard, kind))
        };
        let (Some(keyboard), Some(mode)) =
            (snapshot.keyboard.clone().filter(same), snapshot.connection.mode())
        else {
            self.dialog = None;
            cx.notify();
            return;
        };
        if Arc::ptr_eq(&keyboard, &dialog.given) {
            return;
        }
        let (kind, index) = (dialog.kind, dialog.index);
        match &dialog.view {
            View::Entry(view) => {
                let view = view.clone();
                let Some(kind) = kind else { return };
                if let Some(props) = self.entry_props(&snapshot, &keyboard, mode, kind, index, cx) {
                    view.update(cx, |view, cx| view.set_props(props, window, cx));
                }
            }
            View::Macro(view) => {
                let view = view.clone();
                if let Some(props) = self.macro_props(&snapshot, &keyboard, mode, index, cx) {
                    view.update(cx, |view, cx| view.set_props(props, window, cx));
                }
            }
            View::Json(view) => {
                let view = view.clone();
                let Some(kind) = kind else { return };
                if let Some(props) = Self::json_props(&snapshot, &keyboard, mode, kind) {
                    view.update(cx, |view, cx| view.set_props(props, window, cx));
                }
            }
            // It reads its values itself.
            View::Qmk(_) => {}
            View::Lighting(view) => {
                let view = view.clone();
                view.update(cx, |view, cx| view.follow(&keyboard, window, cx));
            }
        }
        if let Some(dialog) = &mut self.dialog {
            dialog.given = keyboard;
        }
    }

    fn close_dialog(&mut self, cx: &mut Context<Self>) {
        self.dialog = None;
        cx.notify();
    }

    fn entry_event(&mut self, view: &Entity<EntryDialog>, event: EntryDialogEvent, cx: &mut Context<Self>) {
        match event {
            EntryDialogEvent::Save { index, entry } => {
                let ticket = app_state(cx).session.read(cx).commands().set_entry(index, dynamic(entry));
                let view = view.downgrade();
                cx.spawn(async move |this, cx| {
                    let written = ticket.await;
                    let _ = this.update(cx, |this, cx| match written {
                        Ok(Ok(())) if this.shows_entry(&view) => this.close_dialog(cx),
                        Ok(Err(err)) => log::error!("The entry could not be written: {err}"),
                        _ => {}
                    });
                })
                .detach();
            }
            EntryDialogEvent::UnlockRequired => {
                app_state(cx).session.read(cx).commands().request_unlock(false);
            }
            EntryDialogEvent::Close => self.close_dialog(cx),
            // The favorites column is not built.
            EntryDialogEvent::Changed => {}
        }
    }

    fn shows_entry(&self, view: &gpui_kit::WeakEntity<EntryDialog>) -> bool {
        matches!(&self.dialog, Some(Dialog { view: View::Entry(open), .. }) if open.downgrade() == *view)
    }

    fn shows_macro(&self, view: &gpui_kit::WeakEntity<MacroDialog>) -> bool {
        matches!(&self.dialog, Some(Dialog { view: View::Macro(open), .. }) if open.downgrade() == *view)
    }

    fn shows_json(&self, view: &gpui_kit::WeakEntity<JsonDialog>) -> bool {
        matches!(&self.dialog, Some(Dialog { view: View::Json(open), .. }) if open.downgrade() == *view)
    }

    fn macro_event(&mut self, view: &Entity<MacroDialog>, event: &MacroDialogEvent, cx: &mut Context<Self>) {
        match event {
            MacroDialogEvent::Save(write) => {
                let MacroWrite { buffer, macros } = write.clone();
                let ticket = app_state(cx).session.read(cx).commands().set_macros(buffer, macros);
                let view = view.downgrade();
                cx.spawn(async move |this, cx| {
                    let written = ticket.await;
                    let _ = this.update(cx, |this, cx| match written {
                        Ok(Ok(())) if this.shows_macro(&view) => this.close_dialog(cx),
                        Ok(Err(err)) => log::error!("The macros could not be written: {err}"),
                        _ => {}
                    });
                })
                .detach();
            }
            MacroDialogEvent::UnlockRequired => {
                app_state(cx).session.read(cx).commands().request_unlock(true);
            }
            MacroDialogEvent::Close => self.close_dialog(cx),
            MacroDialogEvent::Changed => {}
        }
    }

    fn json_event(&mut self, view: &Entity<JsonDialog>, event: &JsonDialogEvent, cx: &mut Context<Self>) {
        match event {
            JsonDialogEvent::Apply(write) => self.apply_json(view, write.clone(), cx),
            JsonDialogEvent::UnlockRequired => {
                let macros = view.read(cx).props().kind == EntryKind::Macro;
                app_state(cx).session.read(cx).commands().request_unlock(macros);
            }
            JsonDialogEvent::Export { name, text } => {
                let layouts = app_state(cx).layouts.clone();
                let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
                let now = now.map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(0));
                let name = format!("{name}-{}.json", pipette_entry_store::ts_for_export_filename(now));
                let text = text.to_string();
                layouts.update(cx, |layouts, cx| layouts.export_json(&name, text, cx));
            }
            JsonDialogEvent::Close => self.close_dialog(cx),
        }
    }

    /// Writes the entries, or the macros; the first failure is shown in the
    /// dialog, which stays.
    fn apply_json(&mut self, view: &Entity<JsonDialog>, write: JsonWrite, cx: &mut Context<Self>) {
        let session = app_state(cx).session.read(cx);
        let commands = session.commands();
        let ticket = match write {
            JsonWrite::Entries(changed) => {
                let entries = changed.into_iter().map(|(index, e)| (index, dynamic(e))).collect();
                Writing::Entries(commands.set_entries(entries))
            }
            JsonWrite::Macros(MacroWrite { buffer, macros }) => {
                let macros: Option<Vec<Vec<MacroAction>>> = macros;
                Writing::Macros(commands.set_macros(buffer, macros))
            }
        };
        let view = view.downgrade();
        cx.spawn(async move |this, cx| {
            // The error, and the entries written before it.
            let failed = match ticket {
                Writing::Entries(ticket) => {
                    ticket.await.ok().and_then(|done| Some((done.error?, done.written)))
                }
                Writing::Macros(ticket) => match ticket.await {
                    Ok(Err(err)) => Some((err, Vec::new())),
                    _ => None,
                },
            };
            let _ = this.update(cx, |this, cx| {
                if !this.shows_json(&view) {
                    return;
                }
                let Some((err, written)) = failed else {
                    this.close_dialog(cx);
                    return;
                };
                log::error!("The JSON could not be written: {err}");
                let mut message = SharedString::from(err.to_string());
                if !written.is_empty() {
                    let written: Vec<String> = written.iter().map(ToString::to_string).collect();
                    let args =
                        Args::new().with("error", message.to_string()).with("entries", written.join(", "));
                    message = cx.t_args("fileIO.jsonPartlyWritten", &args);
                }
                view.update(cx, |view, cx| view.set_error(message.to_string(), cx)).ok();
            });
        })
        .detach();
    }
}
