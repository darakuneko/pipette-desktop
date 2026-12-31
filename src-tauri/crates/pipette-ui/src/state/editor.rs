// SPDX-License-Identifier: GPL-2.0-or-later
//! The keymap editor's state: the layer shown, the selection, the keycodes
//! picked to paste, and every edit it asks of the session. It keeps all of it
//! while no window is open.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::Arc;

use gpui_kit::{App, AppContext as _, Context, Entity, Subscription, Task};
use pipette_js_json::{Object, Value};
use pipette_layout::{LayoutOptionValues, MatrixPos, pack_layout_options};
use pipette_session::{
    AfterPick, AppSettings, BatchResult, KeyWrite, Keyboard, KeyboardSettings, MaskPart, Mode,
    SetKeysOptions, SettingsChange, Slot, Snapshot, after_pick, app_defaults, paste_targets, resolve_keycode,
};

use super::app_state;
use super::keymap_view::{drawn_slot, layout_options, layout_values, walk};
use super::labels::QWERTY_LAYOUT;
use super::session::SessionModel;
use crate::keyboard::{ClickModifiers, Flash};

mod pack;
mod popover;

pub use popover::{HistoryStep, PopoverTarget};

/// The selected key or encoder direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selected {
    pub slot: Slot,
    /// The inner rectangle of a tap/hold key.
    pub mask_part: bool,
}

/// The app's values the settings defaults are read from.
struct Values(Object);

impl AppSettings for Values {
    fn get(&self, key: &str) -> Option<Value> {
        self.0.get(key).cloned()
    }

    fn set(&self, _: &str, _: Value) -> Result<(), String> {
        Err("These values are only read".to_owned())
    }
}

fn default_values(cx: &App) -> Values {
    let config = app_state(cx).config.read(cx);
    let keys = [
        "defaultKeyboardLayout",
        "defaultAutoAdvance",
        "defaultLayerPanelOpen",
        "defaultBasicViewType",
        "defaultSplitKeyMode",
        "defaultQuickSelect",
    ];
    let mut values = Object::new();
    for key in keys {
        if let Some(value) = config.value(key) {
            values.insert(key, value.clone());
        }
    }
    Values(values)
}

/// The settings a keyboard without stored ones starts with.
fn session_settings(cx: &App) -> Option<Arc<KeyboardSettings>> {
    let (defaults, new_file) = app_defaults(&default_values(cx));
    KeyboardSettings::new("", None, &defaults, &new_file).map(Arc::new)
}

struct PendingLayout {
    values: LayoutOptionValues,
    writes: usize,
}

pub struct EditorModel {
    session: Entity<SessionModel>,
    /// The connection the state below belongs to.
    generation: u64,
    layer: u8,
    selected: Option<Selected>,
    /// Keys selected with Ctrl or Shift on the keymap.
    multi: BTreeSet<(u32, u32)>,
    anchor: Option<MatrixPos>,
    /// Keycodes picked to paste, by their place in the source's order.
    picked: BTreeMap<usize, u16>,
    picked_anchor: Option<usize>,
    /// Bumped by every change of the selection; a write that lands after
    /// another selection was made leaves it alone.
    epoch: u64,
    flash: Option<Flash>,
    popover: Option<PopoverTarget>,
    /// How many popovers were opened.
    popovers: u64,
    /// The layer panel, keymap scale and layout of a keyboard without
    /// settings.
    local_scale: f64,
    local_panel_open: bool,
    local_layout: String,
    /// Writes that have not been answered yet.
    pending: usize,
    /// A write of several keys (a paste, a swap, undo or redo) is under way.
    /// No other keymap write starts meanwhile, and none of these starts while
    /// a single key is being written (`use-keymap-write-guard.ts`).
    copying: bool,
    single_writes: usize,
    /// The layout options asked for that the keyboard has not all answered.
    layout_pending: Option<PendingLayout>,
    /// The lock waits for the user to confirm that the recording stops.
    lock_confirm: bool,
    keymap_pack: pack::PackKeymap,
    /// The settings of a keyboard without stored ones (a dummy, a file without
    /// an id), for as long as it is open. Nothing of them is written.
    local_settings: Option<Arc<KeyboardSettings>>,
    _observe: Subscription,
}

impl EditorModel {
    pub fn new(session: Entity<SessionModel>, cx: &mut App) -> Entity<Self> {
        cx.new(|cx| {
            let observe = cx.observe(&session, |this: &mut Self, _, cx| this.follow(cx));
            let generation = session.read(cx).snapshot().generation;
            Self {
                session,
                generation,
                layer: 0,
                selected: None,
                multi: BTreeSet::new(),
                anchor: None,
                picked: BTreeMap::new(),
                picked_anchor: None,
                epoch: 0,
                flash: None,
                popover: None,
                popovers: 0,
                local_scale: 1.,
                local_panel_open: true,
                local_layout: QWERTY_LAYOUT.to_owned(),
                pending: 0,
                copying: false,
                single_writes: 0,
                layout_pending: None,
                lock_confirm: false,
                keymap_pack: pack::PackKeymap::default(),
                local_settings: None,
                _observe: observe,
            }
        })
    }

    /// Drops what belonged to another connection. What the views show of the
    /// session they take from the session: the editor changes only here.
    fn follow(&mut self, cx: &mut Context<Self>) {
        let snapshot = Arc::clone(self.session.read(cx).snapshot());
        let gone = snapshot.keyboard.is_none();
        let changed = snapshot.generation != self.generation
            || (gone && (self.selected.is_some() || self.has_picked() || self.layer != 0))
            || snapshot.keyboard.as_ref().is_some_and(|k| u32::from(self.layer) >= k.layers().max(1));
        if snapshot.generation != self.generation || gone {
            self.generation = snapshot.generation;
            self.layer = 0;
            self.clear_selections();
            self.flash = None;
            self.local_scale = 1.;
            self.local_panel_open = true;
            self.local_layout = QWERTY_LAYOUT.to_owned();
            self.layout_pending = None;
            self.lock_confirm = false;
            self.keymap_pack.reset();
            self.local_settings = None;
        }
        // A connected keyboard has its settings before it is shown.
        if self.local_settings.is_none()
            && snapshot.settings.is_none()
            && matches!(snapshot.connection.mode(), Some(Mode::Dummy | Mode::PipetteFile))
        {
            self.local_settings = session_settings(cx);
            cx.notify();
        }
        if let Some(keyboard) = &snapshot.keyboard
            && u32::from(self.layer) >= keyboard.layers().max(1)
        {
            self.layer = 0;
        }
        if changed {
            cx.notify();
        }
    }

    /// Takes the hold a write of several keys needs; `false` while any
    /// keymap write is under way, and the write is then not made.
    fn start_copy(&mut self, cx: &mut Context<Self>) -> bool {
        let free = !self.copying && self.single_writes == 0;
        if free {
            self.copying = true;
            cx.notify();
        }
        free
    }

    pub fn layer(&self) -> u8 {
        self.layer
    }

    pub fn selected(&self) -> Option<Selected> {
        self.selected
    }

    pub fn multi(&self) -> impl Iterator<Item = MatrixPos> {
        self.multi.iter().map(|&(row, col)| MatrixPos::new(row, col))
    }

    /// The places of the source's order picked to paste.
    pub fn picked(&self) -> impl Iterator<Item = usize> {
        self.picked.keys().copied()
    }

    pub fn has_picked(&self) -> bool {
        !self.picked.is_empty()
    }

    pub fn flash(&self) -> Option<&Flash> {
        self.flash.as_ref()
    }

    /// Whether every write asked for has been answered.
    pub fn settled(&self) -> bool {
        self.pending == 0
    }

    fn snapshot(&self, cx: &App) -> Arc<Snapshot> {
        Arc::clone(self.session.read(cx).snapshot())
    }

    fn keyboard(&self, cx: &App) -> Option<Arc<Keyboard>> {
        self.session.read(cx).snapshot().keyboard.clone()
    }

    fn walk(&self, cx: &App) -> Vec<MatrixPos> {
        let snapshot = self.snapshot(cx);
        let view_matrix = self.settings(cx).and_then(|s| s.prefs.view_matrix.clone());
        snapshot.keyboard.as_ref().map_or_else(Vec::new, |k| walk(k, view_matrix.as_ref()))
    }

    /// The open keyboard's settings: the stored ones, else those kept while it
    /// is open.
    pub fn settings(&self, cx: &App) -> Option<Arc<KeyboardSettings>> {
        self.session.read(cx).snapshot().settings.clone().or_else(|| self.local_settings.clone())
    }

    pub fn keymap_scale(&self, cx: &App) -> f64 {
        self.session.read(cx).snapshot().settings.as_ref().map_or(self.local_scale, |s| s.prefs.keymap_scale)
    }

    pub fn layer_panel_open(&self, cx: &App) -> bool {
        let settings = self.session.read(cx).snapshot().settings.clone();
        settings.map_or(self.local_panel_open, |s| s.prefs.layer_panel_open)
    }

    /// The Key Label layout of a keyboard without settings.
    pub fn local_layout(&self) -> &str {
        &self.local_layout
    }

    pub fn set_keyboard_layout(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.patch("keyboardLayout", Value::from(id), cx) {
            self.local_layout = id.to_owned();
            cx.notify();
        }
    }

    pub fn auto_advance(&self, cx: &App) -> bool {
        self.session.read(cx).snapshot().settings.as_ref().is_none_or(|s| s.prefs.auto_advance)
    }

    fn clear_selections(&mut self) {
        self.select(None);
        self.clear_multi();
        self.clear_picked_now();
    }

    fn select(&mut self, selected: Option<Selected>) {
        self.epoch += 1;
        self.selected = selected;
        self.popover = None;
    }

    fn clear_multi(&mut self) {
        self.multi.clear();
        self.anchor = None;
    }

    fn clear_picked_now(&mut self) {
        self.picked.clear();
        self.picked_anchor = None;
    }

    /// Drops every selection: a click beside the keys, and Escape.
    pub fn deselect(&mut self, cx: &mut Context<Self>) {
        self.clear_selections();
        cx.notify();
    }

    /// Drops the keycodes picked to paste.
    pub fn clear_picked(&mut self, cx: &mut Context<Self>) {
        self.clear_picked_now();
        cx.notify();
    }

    pub fn set_layer(&mut self, layer: u8, cx: &mut Context<Self>) {
        if layer == self.layer {
            return;
        }
        self.layer = layer;
        self.clear_multi();
        self.clear_picked_now();
        cx.notify();
    }

    /// A click on a key of the keymap.
    pub fn click_key(
        &mut self,
        pos: MatrixPos,
        inner: bool,
        modifiers: ClickModifiers,
        cx: &mut Context<Self>,
    ) {
        let ClickModifiers { ctrl, shift } = modifiers;
        self.drop_popover();
        if self.has_picked() && !ctrl && !shift {
            self.paste(pos, cx);
            return;
        }
        let single = self.selected.is_some_and(|s| matches!(s.slot, Slot::Key { .. }));
        if ctrl && !single {
            self.clear_picked_now();
            if !self.multi.remove(&(pos.row, pos.col)) {
                self.multi.insert((pos.row, pos.col));
            }
            self.anchor = Some(pos);
        } else if shift && !single && self.anchor.is_some() {
            self.clear_picked_now();
            let walk = self.walk(cx);
            let index = |key| walk.iter().position(|&k| k == key);
            if let (Some(a), Some(b)) = (self.anchor.and_then(index), index(pos)) {
                for key in &walk[a.min(b)..=a.max(b)] {
                    self.multi.insert((key.row, key.col));
                }
            }
        } else {
            self.multi.clear();
            self.anchor = Some(pos);
            let (Ok(row), Ok(col)) = (u8::try_from(pos.row), u8::try_from(pos.col)) else { return };
            self.select(Some(Selected { slot: Slot::Key { row, col }, mask_part: inner }));
        }
        cx.notify();
    }

    /// A click on an encoder direction.
    pub fn click_encoder(&mut self, slot: Slot, inner: bool, cx: &mut Context<Self>) {
        self.select(Some(Selected { slot, mask_part: inner }));
        cx.notify();
    }

    /// Writes a picked keycode onto the selected key or encoder direction;
    /// with its inner rectangle selected, onto the inner part only.
    pub fn assign(&mut self, picked: u16, cx: &mut Context<Self>) {
        let (Some(keyboard), Some(selected)) = (self.keyboard(cx), self.selected) else { return };
        if self.copying {
            return;
        }
        self.clear_picked_now();
        let layer = self.layer;
        let table = &keyboard.table;
        let current = keyboard.keycode_of(layer, selected.slot).unwrap_or(0);
        // The inner part is only selected on a tap/hold key.
        let inner = selected.mask_part && table.is_mask(&table.serialize(current));
        let code = resolve_keycode(table, current, i64::from(picked), inner);
        let Ok(code) = u16::try_from(code) else { return };
        let takes_inner = table.is_mask(&table.serialize(i64::from(picked)));
        let auto_advance = self.auto_advance(cx);
        let walk = self.walk(cx);
        let mask_part = inner.then_some(MaskPart::Inner);
        self.single_writes += 1;
        let ticket = self.session.read(cx).commands().set_keycode(layer, selected.slot, code, mask_part);
        let epoch = self.epoch;
        self.run(ticket, cx, move |this, result, cx| {
            this.single_writes -= 1;
            if let Ok(Err(err)) = &result {
                log::error!("The keycode could not be written: {err}");
                return;
            }
            let Slot::Key { row, col } = selected.slot else { return };
            if this.epoch != epoch {
                return;
            }
            let at = MatrixPos::new(row.into(), col.into());
            match after_pick(&walk, at, auto_advance, inner, takes_inner) {
                AfterPick::SelectInnerPart => this.select(Some(Selected { mask_part: true, ..selected })),
                AfterPick::MoveTo(next) => {
                    let (Ok(row), Ok(col)) = (u8::try_from(next.row), u8::try_from(next.col)) else { return };
                    this.select(Some(Selected { slot: Slot::Key { row, col }, mask_part: false }));
                }
                AfterPick::Stay => {}
            }
            cx.notify();
        });
        cx.notify();
    }

    /// A click on a keycode of a source list (the picker, or the keyboard
    /// shown as a source): `index` is its place in the source's order and
    /// `order` the keycodes of that order.
    pub fn picked_click(
        &mut self,
        index: usize,
        order: &[u16],
        modifiers: ClickModifiers,
        cx: &mut Context<Self>,
    ) {
        let ClickModifiers { ctrl, shift } = modifiers;
        let Some(&code) = order.get(index) else { return };
        self.clear_multi();
        if ctrl {
            if self.picked.remove(&index).is_none() {
                self.picked.insert(index, code);
            }
            self.picked_anchor = Some(index);
        } else if shift {
            match self.picked_anchor {
                None => {
                    self.picked = BTreeMap::from([(index, code)]);
                    self.picked_anchor = Some(index);
                }
                Some(anchor) => {
                    let (start, end) = (anchor.min(index), anchor.max(index));
                    self.picked = (start..=end).filter_map(|i| order.get(i).map(|&code| (i, code))).collect();
                }
            }
        } else {
            self.picked = BTreeMap::from([(index, code)]);
            self.picked_anchor = Some(index);
        }
        cx.notify();
    }

    /// Writes the picked keycodes onto the keys from `target` on, in the
    /// walk order, as one undo step.
    pub fn paste(&mut self, target: MatrixPos, cx: &mut Context<Self>) {
        let targets = paste_targets(&self.walk(cx), target, self.picked.len());
        let layer = self.layer;
        let writes: Vec<KeyWrite> = targets
            .iter()
            .zip(self.picked.values())
            .filter_map(|(pos, &keycode)| {
                let (row, col) = (u8::try_from(pos.row).ok()?, u8::try_from(pos.col).ok()?);
                Some(KeyWrite { layer, row, col, keycode })
            })
            .collect();
        if writes.is_empty() || !self.start_copy(cx) {
            return;
        }
        let ticket = self.session.read(cx).commands().set_keys(writes, SetKeysOptions::default());
        self.run(ticket, cx, |this, result, cx| {
            this.copying = false;
            match result {
                Ok(Ok(())) => {
                    this.clear_picked_now();
                    this.select(None);
                }
                Ok(Err(err)) => log::error!("The paste failed: {err}"),
                Err(err) => log::error!("The paste failed: {err}"),
            }
            cx.notify();
        });
    }

    /// Flashes the changes of `layer` that are on the layer shown.
    fn flash_changes(&mut self, result: &BatchResult, cx: &mut Context<Self>) {
        let slots: HashSet<_> = result
            .landed
            .iter()
            .filter(|change| change.layer == self.layer)
            .map(|change| drawn_slot(change.slot))
            .collect();
        if !slots.is_empty() {
            let started_at = cx.background_executor().now();
            self.flash = Some(Flash { slots: Arc::new(slots), started_at });
            cx.notify();
        }
    }

    fn log_batch(what: &str, result: &BatchResult) {
        if let Some(err) = &result.error {
            log::error!("The {what} failed: {err}");
        }
    }

    /// Exchanges the keycodes of two places of `layer`.
    pub fn swap(&mut self, layer: u8, from: Slot, to: Slot, cx: &mut Context<Self>) {
        if from == to || !self.start_copy(cx) {
            return;
        }
        let ticket = self.session.read(cx).commands().swap_keys(layer, from, to);
        let epoch = self.epoch;
        self.run(ticket, cx, move |this, result, cx| {
            this.copying = false;
            let Ok(result) = result else { return };
            Self::log_batch("swap", &result);
            if !result.landed.is_empty() && this.epoch == epoch {
                this.clear_selections();
            }
            this.flash_changes(&result, cx);
            cx.notify();
        });
    }

    pub fn undo(&mut self, expected: Option<u64>, cx: &mut Context<Self>) {
        if !self.start_copy(cx) {
            return;
        }
        let ticket = self.session.read(cx).commands().undo(expected);
        self.history_step("undo", ticket, None, cx);
    }

    pub fn redo(&mut self, cx: &mut Context<Self>) {
        if !self.start_copy(cx) {
            return;
        }
        let ticket = self.session.read(cx).commands().redo(None);
        self.history_step("redo", ticket, None, cx);
    }

    /// With `popover_epoch` the popover closes once the step is done, unless
    /// the selection changed meanwhile.
    fn history_step(
        &mut self,
        what: &'static str,
        ticket: pipette_session::Ticket<BatchResult>,
        popover_epoch: Option<u64>,
        cx: &mut Context<Self>,
    ) {
        self.run(ticket, cx, move |this, result, cx| {
            this.copying = false;
            cx.notify();
            let Ok(result) = result else { return };
            Self::log_batch(what, &result);
            let done = result.error.is_none() && !result.landed.is_empty();
            if done && popover_epoch == Some(this.epoch) {
                this.drop_popover();
            }
            this.flash_changes(&result, cx);
        });
    }

    /// A middle click on the selected key or encoder undoes the newest step,
    /// when that step changed it alone.
    pub fn undo_at(&mut self, slot: Slot, cx: &mut Context<Self>) {
        if self.selected.map(|s| s.slot) != Some(slot) {
            return;
        }
        let snapshot = self.snapshot(cx);
        let Some(entry) = &snapshot.history.undo else { return };
        let pipette_session::Step::Single(change) = &entry.step else { return };
        if change.layer == self.layer && change.slot == slot {
            self.undo(Some(entry.id), cx);
        }
    }

    pub fn set_layer_name(&mut self, layer: usize, name: String, cx: &mut Context<Self>) {
        let ticket = self.session.read(cx).commands().set_layer_name(layer, name);
        self.run(ticket, cx, |_, result, _| {
            if let Ok(Err(err)) = result {
                log::error!("The layer name could not be saved: {err}");
            }
        });
    }

    /// The layout options as chosen: what was asked for while it is being
    /// written, else what the keyboard holds.
    pub fn layout_values(&self, keyboard: &Keyboard) -> LayoutOptionValues {
        self.layout_pending.as_ref().map_or_else(|| layout_values(keyboard), |p| p.values.clone())
    }

    pub fn set_layout_option(&mut self, index: u32, value: u32, cx: &mut Context<Self>) {
        let Some(keyboard) = self.keyboard(cx) else { return };
        let options = layout_options(&keyboard);
        let mut values = self.layout_values(&keyboard);
        values.insert(index, value);
        let packed = pack_layout_options(&values, &options);
        let writes = self.layout_pending.as_ref().map_or(0, |p| p.writes) + 1;
        self.layout_pending = Some(PendingLayout { values, writes });
        let ticket = self.session.read(cx).commands().set_layout_options(packed.cast_unsigned());
        self.run(ticket, cx, |this, result, cx| {
            let failed = match result {
                Ok(Ok(())) => false,
                Ok(Err(err)) => {
                    log::error!("The layout option could not be written: {err}");
                    true
                }
                Err(_) => true,
            };
            let Some(pending) = &mut this.layout_pending else { return };
            pending.writes -= 1;
            if failed || pending.writes == 0 {
                // What the keyboard holds now, before it is shown again.
                this.session.update(cx, |session, cx| session.catch_up(cx));
                this.layout_pending = None;
            }
            cx.notify();
        });
        cx.notify();
    }

    /// Takes a change into the settings that are only kept while the keyboard
    /// is open.
    fn patch_local(&mut self, patch: Object, cx: &mut Context<Self>) {
        let Some(held) = &self.local_settings else { return };
        let mut changed = KeyboardSettings::clone(held);
        let (defaults, _) = app_defaults(&default_values(cx));
        if changed.apply(&SettingsChange::Fields(patch), &defaults).is_some() {
            self.local_settings = Some(Arc::new(changed));
            cx.notify();
        }
    }

    fn patch(&mut self, key: &str, value: Value, cx: &mut Context<Self>) -> bool {
        let mut patch = Object::new();
        patch.insert(key, value);
        let Some(uid) = self.session.read(cx).snapshot().settings.as_ref().map(|s| s.uid.clone()) else {
            self.patch_local(patch, cx);
            return false;
        };
        let ticket = self.session.read(cx).handle().patch_settings(&uid, patch);
        self.run(ticket, cx, |_, result, _| {
            if let Ok(Err(err)) = result {
                log::error!("The keyboard's settings could not be saved: {err}");
            }
        });
        true
    }

    /// Saves a per-keyboard choice. A keyboard without settings keeps none.
    pub fn save_setting(&mut self, key: &str, value: Value, cx: &mut Context<Self>) {
        self.patch(key, value, cx);
    }

    /// The keymap scale, 1 = 100%, kept within 30% to 200%.
    pub fn set_keymap_scale(&mut self, scale: f64, cx: &mut Context<Self>) {
        let scale = (scale.clamp(MIN_SCALE, MAX_SCALE) * 10. + 0.5).floor() / 10.;
        if !self.patch("keymapScale", Value::Number(scale), cx) {
            self.local_scale = scale;
            cx.notify();
        }
    }

    pub fn set_layer_panel_open(&mut self, open: bool, cx: &mut Context<Self>) {
        if !self.patch("layerPanelOpen", Value::Bool(open), cx) {
            self.local_panel_open = open;
            cx.notify();
        }
    }

    pub fn set_auto_advance(&mut self, on: bool, cx: &mut Context<Self>) {
        self.patch("autoAdvance", Value::Bool(on), cx);
    }

    /// The keyboard's own UI zoom, in percent.
    pub fn set_key_editor_zoom(&mut self, percent: u32, cx: &mut Context<Self>) {
        self.patch("keyEditorZoom", Value::Number(percent.into()), cx);
    }

    pub fn request_unlock(&mut self, cx: &mut Context<Self>) {
        self.session.read(cx).commands().request_unlock(false);
    }

    /// Locks the keyboard. With recording on the user is asked first
    /// ([`Self::lock_confirm`]), as the gate would ask for the unlock again at
    /// once.
    pub fn lock(&mut self, cx: &mut Context<Self>) {
        let snapshot = self.snapshot(cx);
        if snapshot.settings.as_ref().is_some_and(|s| s.prefs.typing_record_enabled) {
            self.lock_confirm = true;
            cx.notify();
            return;
        }
        self.send_lock(false, cx);
    }

    /// Whether the user is being asked to confirm a lock.
    pub fn lock_confirm(&self) -> bool {
        self.lock_confirm
    }

    /// Stops the recording and locks.
    pub fn confirm_lock(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.lock_confirm) {
            self.send_lock(true, cx);
            cx.notify();
        }
    }

    pub fn cancel_lock(&mut self, cx: &mut Context<Self>) {
        self.lock_confirm = false;
        cx.notify();
    }

    fn send_lock(&mut self, stop_recording: bool, cx: &mut Context<Self>) {
        let ticket = self.session.read(cx).commands().lock(stop_recording);
        self.run(ticket, cx, |_, result, _| {
            if let Ok(Err(err)) = result {
                log::warn!("The keyboard could not be locked: {err}");
            }
        });
    }

    pub fn disconnect(&mut self, cx: &mut Context<Self>) {
        let ticket = self.session.read(cx).commands().disconnect();
        self.run(ticket, cx, |_, _, _| {});
    }

    /// Waits for a command's answer without holding the main thread.
    fn run<T: Send + 'static>(
        &mut self,
        ticket: pipette_session::Ticket<T>,
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut Self, Result<T, pipette_session::Closed>, &mut Context<Self>) + 'static,
    ) {
        self.pending += 1;
        let task: Task<()> = cx.spawn(async move |this, cx| {
            let result = ticket.await;
            let _ = this.update(cx, |this, cx| {
                this.pending = this.pending.saturating_sub(1);
                done(this, result, cx);
            });
        });
        task.detach();
    }
}

/// The keymap scale's range.
pub const MIN_SCALE: f64 = 0.3;
pub const MAX_SCALE: f64 = 2.;
