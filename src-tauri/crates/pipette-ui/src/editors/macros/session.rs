// SPDX-License-Identifier: GPL-2.0-or-later
//! What the user does in the macro editor (MacroEditor.tsx,
//! useMacroKeycodeSelection.ts): the macro worked on, the keycode being
//! picked, what reverting that pick puts back, and Save.

use std::sync::Arc;

use pipette_keyboard_data::MacroAction;
use pipette_keyboard_data::macros::MAX_MACRO_DELAY_MS;
use pipette_keycodes::{Keycode, KeycodeTable, is_macro_keycode_number};

use super::draft::{MacroSet, MacroWrite};
use crate::components::ConfirmAction;
use crate::picker::masked::{MaskPart, MaskedSelection};

/// An action the editor adds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionKind {
    Text,
    Tap,
    Down,
    Up,
    Delay,
}

impl ActionKind {
    pub const ALL: [ActionKind; 5] = [Self::Text, Self::Tap, Self::Down, Self::Up, Self::Delay];

    /// The name of the kind in macro JSON.
    pub const fn id(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Tap => "tap",
            Self::Down => "down",
            Self::Up => "up",
            Self::Delay => "delay",
        }
    }

    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Text => "editor.macro.text",
            Self::Tap => "editor.macro.tap",
            Self::Down => "editor.macro.down",
            Self::Up => "editor.macro.up",
            Self::Delay => "editor.macro.delay",
        }
    }

    pub fn of(action: &MacroAction) -> Self {
        match action {
            MacroAction::Text(_) => Self::Text,
            MacroAction::Tap(_) => Self::Tap,
            MacroAction::Down(_) => Self::Down,
            MacroAction::Up(_) => Self::Up,
            MacroAction::Delay(_) => Self::Delay,
        }
    }

    /// A new action of the kind.
    fn action(self) -> MacroAction {
        match self {
            Self::Text => MacroAction::Text("".into()),
            Self::Tap => MacroAction::Tap(Vec::new()),
            Self::Down => MacroAction::Down(Vec::new()),
            Self::Up => MacroAction::Up(Vec::new()),
            Self::Delay => MacroAction::Delay(100.),
        }
    }
}

/// `action` with the keycodes `keycodes`.
fn with_keycodes(action: &MacroAction, keycodes: Vec<i64>) -> MacroAction {
    match action {
        MacroAction::Tap(_) => MacroAction::Tap(keycodes),
        MacroAction::Down(_) => MacroAction::Down(keycodes),
        MacroAction::Up(_) => MacroAction::Up(keycodes),
        other => other.clone(),
    }
}

/// The delay a typed text stands for, read as `parseInt` reads it: the
/// leading digits, 0 without any, kept in the offered range.
pub fn read_delay(text: &str) -> f64 {
    let text = text.trim_start();
    let (sign, rest) = match text.strip_prefix('-') {
        Some(rest) => (-1., rest),
        None => (1., text.strip_prefix('+').unwrap_or(text)),
    };
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    let number: f64 = digits.parse().unwrap_or(0.);
    (sign * number).clamp(0., f64::from(MAX_MACRO_DELAY_MS)) + 0.
}

/// The keycode place being picked: a place after the last one adds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub action: usize,
    pub key: usize,
}

/// What Save asks for.
#[derive(Clone, Debug, PartialEq)]
pub enum MacroSaveStep {
    /// Write the macros, and close the dialog once they are written.
    Write(MacroWrite),
    /// Macros are written to an unlocked keyboard only;
    /// [`MacroSession::unlocked`] gives them then.
    Unlock,
}

#[derive(Clone)]
pub struct MacroSession {
    table: Arc<KeycodeTable>,
    protocol: i32,
    macros: MacroSet,
    active: usize,
    selected: Option<Place>,
    /// The actions as they were before the pick.
    snapshot: Option<Vec<MacroAction>>,
    mask: MaskedSelection,
    popover: Option<Place>,
    /// Something was changed since the keyboard's macros were taken.
    dirty: bool,
    pending: bool,
    /// The last pick was a keycode a macro of this keyboard cannot hold.
    refused: bool,
    pub clear: ConfirmAction,
    pub revert: ConfirmAction,
    pub edit_revert: ConfirmAction,
}

impl MacroSession {
    pub fn new(table: Arc<KeycodeTable>, macros: MacroSet, protocol: i32, active: usize) -> Self {
        Self {
            table,
            protocol,
            macros,
            active,
            selected: None,
            snapshot: None,
            mask: MaskedSelection::default(),
            popover: None,
            dirty: false,
            pending: false,
            refused: false,
            clear: ConfirmAction::default(),
            revert: ConfirmAction::default(),
            edit_revert: ConfirmAction::default(),
        }
    }

    pub fn set_table(&mut self, table: Arc<KeycodeTable>) {
        self.table = table;
    }

    pub fn macros(&self) -> &MacroSet {
        &self.macros
    }

    pub fn active(&self) -> usize {
        self.active
    }

    pub fn actions(&self) -> &[MacroAction] {
        self.macros.actions(self.active)
    }

    /// The macro holds something that cannot be shown: it can only be
    /// cleared.
    pub fn locked(&self) -> bool {
        self.macros.is_locked(self.active)
    }

    /// Works on another macro.
    pub fn set_active(&mut self, index: usize) {
        if index != self.active && index < self.macros.count() {
            self.active = index;
            self.deselect();
            self.clear.reset();
            self.revert.reset();
            self.edit_revert.reset();
        }
    }

    pub fn selected(&self) -> Option<Place> {
        self.selected
    }

    pub fn popover(&self) -> Option<Place> {
        self.popover
    }

    pub fn mask(&self) -> &MaskedSelection {
        &self.mask
    }

    pub fn dirty(&self) -> bool {
        self.dirty
    }

    pub fn refused(&self) -> bool {
        self.refused
    }

    /// The pick changed something.
    pub fn has_pending_edit(&self) -> bool {
        self.selected.is_some() && self.snapshot.as_deref().is_some_and(|before| before != self.actions())
    }

    /// The pick changes an action that was there, which Revert puts back.
    pub fn is_existing_edit(&self) -> bool {
        self.selected.is_some()
            && self.snapshot.as_ref().is_some_and(|before| before.len() == self.actions().len())
    }

    /// The keycode at `place`, 0 for a place after the last one.
    pub fn code_at(&self, place: Place) -> i64 {
        let keycodes = self.actions().get(place.action).and_then(MacroAction::keycodes);
        keycodes.and_then(|k| k.get(place.key)).copied().unwrap_or(0)
    }

    fn deselect(&mut self) {
        self.selected = None;
        self.snapshot = None;
        self.popover = None;
        self.mask.clear();
        self.refused = false;
    }

    fn select(&mut self, place: Place) {
        self.selected = Some(place);
        self.mask = MaskedSelection::for_field(&self.table, Some(self.code_at(place)));
        self.refused = false;
    }

    /// Takes new actions for the macro, ending any pick. A Save that waits is
    /// given up.
    pub fn update(&mut self, actions: Vec<MacroAction>) -> bool {
        if !self.macros.set(self.active, actions) {
            return false;
        }
        self.changed();
        self.deselect();
        true
    }

    fn changed(&mut self) {
        self.pending = false;
        self.dirty = true;
    }

    /// Changes the keycodes of one action and keeps the pick.
    fn set_keycodes(&mut self, action: usize, keycodes: Vec<i64>) -> bool {
        let mut actions = self.actions().to_vec();
        let Some(slot) = actions.get_mut(action) else { return false };
        *slot = with_keycodes(slot, keycodes);
        if !self.macros.set(self.active, actions) {
            return false;
        }
        self.changed();
        true
    }

    fn keycodes_of(&self, action: usize) -> Option<Vec<i64>> {
        self.actions().get(action).and_then(MacroAction::keycodes).map(<[i64]>::to_vec)
    }

    fn begin(&mut self, place: Place) {
        if !self.locked() && self.keycodes_of(place.action).is_some() {
            self.snapshot = Some(self.actions().to_vec());
            self.select(place);
        }
    }

    /// A press on a keycode, or on the place that adds one.
    pub fn press_key(&mut self, place: Place) {
        self.begin(place);
    }

    /// A press on one part of a masked keycode.
    pub fn press_part(&mut self, place: Place, part: MaskPart) {
        let code = self.code_at(place);
        self.begin(place);
        if self.selected == Some(place) {
            self.mask = MaskedSelection::editing(code, part);
        }
    }

    pub fn delete_key(&mut self, place: Place) {
        let Some(mut keycodes) = self.keycodes_of(place.action) else { return };
        if place.key >= keycodes.len() {
            return;
        }
        keycodes.remove(place.key);
        let last = keycodes.len().saturating_sub(1);
        if !self.set_keycodes(place.action, keycodes) {
            return;
        }
        if let Some(selected) = self.selected.filter(|selected| selected.action == place.action) {
            let key = if place.key < selected.key { selected.key - 1 } else { selected.key.min(last) };
            self.select(Place { action: place.action, key });
        }
    }

    /// Puts `code` at `place`. A keycode the keyboard's macros cannot hold is
    /// not taken.
    fn put(&mut self, place: Place, code: i64) -> bool {
        self.refused = !is_macro_keycode_number(code, self.protocol);
        if self.refused {
            return false;
        }
        let Some(mut keycodes) = self.keycodes_of(place.action) else { return false };
        match keycodes.get_mut(place.key) {
            Some(slot) => *slot = code,
            None => keycodes.push(code),
        }
        self.set_keycodes(place.action, keycodes)
    }

    /// A keycode picked in the picker. With `advance` the next place is picked
    /// into afterwards.
    pub fn pick(&mut self, keycode: &Keycode, quick_select: bool, double: bool, advance: bool) {
        let Some(place) = self.selected else { return };
        let table = self.table.clone();
        let mut mask = self.mask;
        let update = if double {
            mask.double_click(&table, keycode)
        } else {
            mask.click(&table, keycode, quick_select)
        };
        if !self.put(place, update.code) {
            return;
        }
        self.mask = mask;
        if advance {
            self.select(Place { action: place.action, key: place.key + 1 });
        }
    }

    /// Opens the popover on the selected place.
    pub fn open_popover(&mut self, place: Place) {
        if self.selected.is_some() {
            self.popover = Some(place);
        }
    }

    /// A keycode applied in the popover.
    pub fn apply(&mut self, code: i64) {
        if let Some(place) = self.popover {
            self.put(place, code);
        }
    }

    /// The popover closes; `done` when its pick is confirmed.
    pub fn close_popover(&mut self, done: bool) {
        self.popover = None;
        if done {
            self.mask.clear();
        }
    }

    /// Adds an action; an action of keycodes is picked into at once.
    pub fn add(&mut self, kind: ActionKind) {
        if self.locked() {
            return;
        }
        let before = self.actions().to_vec();
        let mut actions = before.clone();
        actions.push(kind.action());
        let place = Place { action: before.len(), key: 0 };
        if !self.update(actions) {
            return;
        }
        if matches!(kind, ActionKind::Tap | ActionKind::Down | ActionKind::Up) {
            self.snapshot = Some(before);
            self.select(place);
        }
    }

    pub fn set_text(&mut self, action: usize, text: &str) {
        let mut actions = self.actions().to_vec();
        if let Some(slot @ MacroAction::Text(_)) = actions.get_mut(action) {
            *slot = MacroAction::Text(text.into());
            self.update(actions);
        }
    }

    pub fn set_delay(&mut self, action: usize, delay: f64) {
        let mut actions = self.actions().to_vec();
        if let Some(slot @ MacroAction::Delay(_)) = actions.get_mut(action) {
            *slot = MacroAction::Delay(delay);
            self.update(actions);
        }
    }

    pub fn delete_action(&mut self, action: usize) {
        let mut actions = self.actions().to_vec();
        if action < actions.len() {
            actions.remove(action);
            self.update(actions);
        }
    }

    /// Moves the action `from` to the place of the action `to`.
    pub fn move_action(&mut self, from: usize, to: usize) {
        let mut actions = self.actions().to_vec();
        if from != to && from < actions.len() && to < actions.len() {
            let moved = actions.remove(from);
            actions.insert(to, moved);
            self.update(actions);
        }
    }

    /// Adds what was recorded.
    pub fn append(&mut self, recorded: Vec<MacroAction>) {
        if !recorded.is_empty() {
            let mut actions = self.actions().to_vec();
            actions.extend(recorded);
            self.update(actions);
        }
    }

    pub fn press_clear(&mut self) {
        self.revert.reset();
        if self.clear.trigger() && self.macros.clear(self.active) {
            self.changed();
            self.deselect();
        }
    }

    pub fn press_revert(&mut self) {
        self.clear.reset();
        if self.revert.trigger() {
            self.macros.revert();
            self.pending = false;
            self.dirty = false;
            self.deselect();
        }
    }

    /// Puts the actions back as they were before the pick, and ends it.
    pub fn revert_edit(&mut self) {
        if self.selected.is_some()
            && let Some(before) = self.snapshot.take()
        {
            self.pending = false;
            self.macros.set(self.active, before);
        }
        self.deselect();
    }

    /// Ends the pick and keeps what it did.
    pub fn commit_edit(&mut self) {
        self.deselect();
    }

    pub fn press_edit_revert(&mut self) {
        if self.edit_revert.trigger() {
            self.revert_edit();
        }
    }

    /// The keyboard now holds `buffer`; unsaved actions stay.
    pub fn follow(&mut self, buffer: &[f64]) {
        let replaced = self.macros.follow(buffer);
        if replaced.contains(&self.active) {
            self.deselect();
        }
    }

    /// Whether the macros may be written now.
    pub fn can_save(&self) -> bool {
        self.dirty && self.macros.fits() && self.macros.invalid_texts().is_empty()
    }

    pub fn save(&mut self, unlocked: bool) -> Option<MacroSaveStep> {
        if !self.can_save() {
            return None;
        }
        if !unlocked {
            self.pending = true;
            return Some(MacroSaveStep::Unlock);
        }
        self.pending = false;
        self.macros.write().map(MacroSaveStep::Write)
    }

    /// The keyboard was unlocked: the macros a Save waited to write.
    pub fn unlocked(&mut self) -> Option<MacroWrite> {
        if !std::mem::take(&mut self.pending) {
            return None;
        }
        self.macros.write()
    }

    /// The dialog closes: a Save that waits is given up.
    pub fn give_up(&mut self) {
        self.pending = false;
    }
}
