// SPDX-License-Identifier: GPL-2.0-or-later
//! What the entry dialogs decide (useKeycodeEntryModal.ts and the adapters of
//! TapDanceModal, ComboPanelModal, KeyOverridePanelModal and
//! AltRepeatKeyPanelModal): when an entry counts as set, when it may be
//! enabled, what Clear, Revert and Save do, and what a change of the entry
//! from outside does to unsaved input.

use pipette_vial::{AltRepeatKeyEntry, ComboEntry, KeyOverrideEntry, TapDanceEntry};

use crate::components::ConfirmAction;
use crate::picker::entries::EntryKind;

/// The longest tapping term the Tap Dance field takes, in milliseconds.
const MAX_TAPPING_TERM: u16 = 10_000;

/// One dynamic entry of the keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    TapDance(TapDanceEntry),
    Combo(ComboEntry),
    KeyOverride(KeyOverrideEntry),
    AltRepeatKey(AltRepeatKeyEntry),
}

/// The label of a keycode field: its text key and, for the numbered fields of
/// a combo, the number.
pub type FieldName = (&'static str, Option<u8>);

impl Entry {
    pub fn kind(&self) -> EntryKind {
        match self {
            Self::TapDance(_) => EntryKind::TapDance,
            Self::Combo(_) => EntryKind::Combo,
            Self::KeyOverride(_) => EntryKind::KeyOverride,
            Self::AltRepeatKey(_) => EntryKind::AltRepeatKey,
        }
    }

    /// The keycode fields, in the order of [`Entry::codes`].
    pub fn field_names(&self) -> &'static [FieldName] {
        match self {
            Self::TapDance(_) => &[
                ("editor.tapDance.onTap", None),
                ("editor.tapDance.onHold", None),
                ("editor.tapDance.onDoubleTap", None),
                ("editor.tapDance.onTapHold", None),
            ],
            Self::Combo(_) => &[
                ("editor.combo.key", Some(1)),
                ("editor.combo.key", Some(2)),
                ("editor.combo.key", Some(3)),
                ("editor.combo.key", Some(4)),
                ("editor.combo.output", None),
            ],
            Self::KeyOverride(_) => {
                &[("editor.keyOverride.triggerKey", None), ("editor.keyOverride.replacementKey", None)]
            }
            Self::AltRepeatKey(_) => {
                &[("editor.altRepeatKey.lastKey", None), ("editor.altRepeatKey.altKey", None)]
            }
        }
    }

    /// The keycodes of the fields. Saving one that resets the keyboard needs
    /// an unlocked keyboard.
    pub fn codes(&self) -> Vec<u16> {
        match self {
            Self::TapDance(e) => vec![e.on_tap, e.on_hold, e.on_double_tap, e.on_tap_hold],
            Self::Combo(e) => vec![e.key1, e.key2, e.key3, e.key4, e.output],
            Self::KeyOverride(e) => vec![e.trigger_key, e.replacement_key],
            Self::AltRepeatKey(e) => vec![e.last_key, e.alt_key],
        }
    }

    /// Puts `code` into the field `field` of [`Entry::codes`].
    pub fn set_code(&mut self, field: usize, code: u16) {
        let slot = match self {
            Self::TapDance(e) => [&mut e.on_tap, &mut e.on_hold, &mut e.on_double_tap, &mut e.on_tap_hold]
                .into_iter()
                .nth(field),
            Self::Combo(e) => {
                [&mut e.key1, &mut e.key2, &mut e.key3, &mut e.key4, &mut e.output].into_iter().nth(field)
            }
            Self::KeyOverride(e) => [&mut e.trigger_key, &mut e.replacement_key].into_iter().nth(field),
            Self::AltRepeatKey(e) => [&mut e.last_key, &mut e.alt_key].into_iter().nth(field),
        };
        if let Some(slot) = slot {
            *slot = code;
            self.normalize();
        }
    }

    /// The entry Clear gives.
    pub fn cleared(&self) -> Self {
        match self {
            Self::TapDance(_) => Self::TapDance(TapDanceEntry::default()),
            Self::Combo(_) => Self::Combo(ComboEntry::default()),
            Self::KeyOverride(_) => {
                Self::KeyOverride(KeyOverrideEntry { layers: 0xffff, ..KeyOverrideEntry::default() })
            }
            Self::AltRepeatKey(_) => Self::AltRepeatKey(AltRepeatKeyEntry::default()),
        }
    }

    /// The entry does something, so it may be kept as a favorite.
    pub fn is_configured(&self) -> bool {
        match self {
            Self::TapDance(e) => {
                e.on_tap != 0 || e.on_hold != 0 || e.on_double_tap != 0 || e.on_tap_hold != 0
            }
            Self::Combo(e) => e.key1 != 0 || e.key2 != 0,
            Self::KeyOverride(e) => e.trigger_key != 0 || e.trigger_mods != 0,
            Self::AltRepeatKey(e) => e.last_key != 0,
        }
    }

    /// Whether the entry is switched on, for the kinds that have a switch.
    pub fn enabled(&self) -> Option<bool> {
        match self {
            Self::KeyOverride(e) => Some(e.enabled),
            Self::AltRepeatKey(e) => Some(e.enabled),
            Self::TapDance(_) | Self::Combo(_) => None,
        }
    }

    /// An entry that does nothing is not left switched on.
    fn normalize(&mut self) {
        if self.is_configured() {
            return;
        }
        match self {
            Self::KeyOverride(e) => e.enabled = false,
            Self::AltRepeatKey(e) => e.enabled = false,
            Self::TapDance(_) | Self::Combo(_) => {}
        }
    }
}

/// What the typed tapping term stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Term {
    pub value: u16,
    /// The text is out of range and gives way to the value.
    pub rewrite: bool,
}

/// The number in the tapping term field: nothing is 0, what is out of range is
/// brought into it, a fraction is cut off, and what is no number is nothing.
pub fn read_term(text: &str) -> Option<Term> {
    let text = text.trim();
    if text.is_empty() {
        return Some(Term { value: 0, rewrite: false });
    }
    let number: f64 = text.parse().ok().filter(|number: &f64| number.is_finite())?;
    let max = f64::from(MAX_TAPPING_TERM);
    let value = number.clamp(0., max) as u16;
    Some(Term { value, rewrite: !(0. ..=max).contains(&number) })
}

/// What Save asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveStep {
    /// Write the entry, and close the dialog once it is written.
    Write(Entry),
    /// The keyboard has to be unlocked first; [`Draft::unlocked`] gives the
    /// entry then.
    Unlock,
}

/// The entry as the keyboard holds it and as it is being edited.
#[derive(Clone, Debug)]
pub struct Draft {
    saved: Entry,
    edited: Entry,
    pub clear: ConfirmAction,
    pub revert: ConfirmAction,
    /// The entry a Save waits to write.
    pending: Option<Entry>,
    /// The entry a Save asked the owner to write.
    written: Option<Entry>,
}

impl Draft {
    pub fn new(entry: Entry) -> Self {
        Self {
            saved: entry,
            edited: entry,
            clear: ConfirmAction::default(),
            revert: ConfirmAction::default(),
            pending: None,
            written: None,
        }
    }

    pub fn entry(&self) -> Entry {
        self.edited
    }

    pub fn has_changes(&self) -> bool {
        self.edited != self.saved
    }

    /// The switch may be turned: only a configured entry can be on.
    pub fn can_enable(&self) -> bool {
        self.edited.is_configured()
    }

    /// The keyboard now holds `saved`. It replaces the edited entry, unsaved
    /// input and a waiting Save included, as in the React editors: a later
    /// Save would undo the change otherwise. The entry this dialog saved
    /// itself does not, so what was typed while it was written stays. Answers
    /// whether the edited entry was replaced.
    pub fn follow(&mut self, saved: Entry) -> bool {
        if saved == self.saved {
            return false;
        }
        self.saved = saved;
        self.clear.reset();
        self.revert.reset();
        if self.written.take() == Some(saved) {
            return false;
        }
        self.pending = None;
        let replaced = self.edited != saved;
        self.edited = saved;
        replaced
    }

    pub fn set_code(&mut self, field: usize, code: u16) {
        self.edited.set_code(field, code);
    }

    /// Takes a whole entry of the same kind, as loading a favorite does.
    pub fn replace(&mut self, entry: Entry) -> bool {
        let fits = entry.kind() == self.edited.kind();
        if fits {
            self.edited = entry;
        }
        fits
    }

    pub fn toggle_enabled(&mut self) {
        if !self.can_enable() {
            return;
        }
        match &mut self.edited {
            Entry::KeyOverride(e) => e.enabled = !e.enabled,
            Entry::AltRepeatKey(e) => e.enabled = !e.enabled,
            Entry::TapDance(_) | Entry::Combo(_) => {}
        }
    }

    pub fn toggle_option(&mut self, flag: u8) {
        match &mut self.edited {
            Entry::KeyOverride(e) => e.options ^= flag,
            Entry::AltRepeatKey(e) => e.options ^= flag,
            Entry::TapDance(_) | Entry::Combo(_) => {}
        }
    }

    /// The layers a key override works on.
    pub fn set_layers(&mut self, layers: u16) {
        if let Entry::KeyOverride(e) = &mut self.edited {
            e.layers = layers;
            self.edited.normalize();
        }
    }

    /// The modifier mask named by the text key `name`.
    pub fn set_mods(&mut self, name: &str, mask: u8) {
        let slot = match (&mut self.edited, name) {
            (Entry::KeyOverride(e), "editor.keyOverride.triggerMods") => &mut e.trigger_mods,
            (Entry::KeyOverride(e), "editor.keyOverride.negativeMods") => &mut e.negative_mods,
            (Entry::KeyOverride(e), "editor.keyOverride.suppressedMods") => &mut e.suppressed_mods,
            (Entry::AltRepeatKey(e), "editor.altRepeatKey.allowedMods") => &mut e.allowed_mods,
            _ => return,
        };
        *slot = mask;
        self.edited.normalize();
    }

    pub fn set_tapping_term(&mut self, term: u16) {
        if let Entry::TapDance(e) = &mut self.edited {
            e.tapping_term = term;
        }
    }

    /// A press of Clear. Answers whether the entry was cleared.
    pub fn press_clear(&mut self) -> bool {
        self.revert.reset();
        let run = self.clear.trigger();
        if run {
            self.edited = self.edited.cleared();
        }
        run
    }

    /// A press of Revert. Answers whether the entry was put back, which also
    /// gives up a Save that waits.
    pub fn press_revert(&mut self) -> bool {
        self.clear.reset();
        let run = self.revert.trigger();
        if run {
            self.pending = None;
            self.edited = self.saved;
        }
        run
    }

    /// Save: nothing without a change. `resets` says whether a keycode resets
    /// the keyboard.
    pub fn save(&mut self, resets: impl Fn(u16) -> bool, unlocked: bool) -> Option<SaveStep> {
        if !self.has_changes() {
            return None;
        }
        if !unlocked && self.edited.codes().into_iter().any(resets) {
            self.pending = Some(self.edited);
            return Some(SaveStep::Unlock);
        }
        self.pending = None;
        self.written = Some(self.edited);
        Some(SaveStep::Write(self.edited))
    }

    /// The dialog closes: a Save that waits is given up.
    pub fn give_up(&mut self) {
        self.pending = None;
    }

    /// The keyboard was unlocked: the entry a Save waited to write.
    pub fn unlocked(&mut self) -> Option<Entry> {
        let entry = self.pending.take();
        self.written = entry.or(self.written);
        entry
    }
}
