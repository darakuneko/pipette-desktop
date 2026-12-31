// SPDX-License-Identifier: GPL-2.0-or-later
//! What the keycode picker and its Keyboard tab are given, from the keyboard,
//! its settings and the editor's selection (`KeymapPickerRegion.tsx`,
//! `useLayoutPicker.tsx`, `use-layer-keycodes.ts`).

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use pipette_session::{Keyboard, KeyboardSettings, Mode, Slot as SessionSlot};

use crate::keyboard::Slot;
use crate::picker::categories::ViewType;
use crate::picker::entries::{Entries, tap_dance_configured};
use crate::picker::{DeviceRow, KeyboardTabProps, KeymapPreview, PickerProps, Probe};
use crate::state::{LabelPack, Selected, drawn_keys, session_slot, walk_keys};

/// What both are built from.
pub(super) struct Source<'a> {
    pub(super) keyboard: &'a Keyboard,
    pub(super) mode: Mode,
    pub(super) settings: Option<&'a KeyboardSettings>,
    pub(super) selected: Option<Selected>,
    pub(super) picked: &'a BTreeSet<usize>,
    pub(super) labels: Option<&'a LabelPack>,
    pub(super) scale: f64,
    /// The app's defaults, for a keyboard without settings.
    pub(super) default_view: &'a str,
    pub(super) default_split: &'a str,
}

impl Source<'_> {
    fn entries(&self) -> Entries {
        let keyboard = self.keyboard;
        let capabilities = keyboard.capabilities(self.mode);
        let counts = keyboard.dynamic_counts;
        let range = |count: u8| 0..usize::from(count);
        Entries {
            macros: keyboard.data.macros().filter(|_| capabilities.macros).map(Arc::from),
            tap_dance: capabilities
                .tap_dance
                .then(|| range(counts.tap_dance).map(|i| keyboard.tap_dance(i)).collect::<Option<Vec<_>>>())
                .flatten()
                .map(Arc::from),
            combo: capabilities
                .combo
                .then(|| range(counts.combo).map(|i| keyboard.combo(i)).collect::<Option<Vec<_>>>())
                .flatten()
                .map(Arc::from),
            key_override: capabilities
                .key_override
                .then(|| {
                    range(counts.key_override).map(|i| keyboard.key_override(i)).collect::<Option<Vec<_>>>()
                })
                .flatten()
                .map(Arc::from),
            alt_repeat_key: capabilities
                .alt_repeat_key
                .then(|| {
                    range(counts.alt_repeat_key)
                        .map(|i| keyboard.alt_repeat_key(i))
                        .collect::<Option<Vec<_>>>()
                })
                .flatten()
                .map(Arc::from),
        }
    }

    /// The keycode of the selected key when its inner part is selected and it
    /// is a masked key.
    fn masked(&self, layer: u8) -> Option<i64> {
        let selected = self.selected.filter(|s| s.mask_part)?;
        let code = self.keyboard.keycode_of(layer, selected.slot)?;
        let table = &self.keyboard.table;
        table.is_mask(&table.serialize(code)).then_some(code)
    }

    pub(super) fn picker(&self, layer: u8) -> PickerProps {
        let table = Arc::new(self.keyboard.table.clone());
        let entries = self.entries();
        let mut highlighted = HashSet::new();
        for (i, entry) in entries.tap_dance.iter().flat_map(|list| list.iter()).enumerate() {
            if tap_dance_configured(entry) {
                highlighted.insert(format!("TD({i})"));
            }
        }
        for (i, actions) in entries.macros.iter().flat_map(|list| list.iter()).enumerate() {
            if !actions.is_empty() {
                highlighted.insert(format!("M{i}"));
            }
        }
        let masked = self.masked(layer);
        let prefs = self.settings.map(|s| &s.prefs);
        let view = prefs.map_or(self.default_view, |p| p.basic_view_type.as_str());
        let split = prefs.map_or(self.default_split, |p| p.split_key_mode.as_str());
        let mut props = PickerProps::new(table);
        props.mask_only = masked.is_some();
        props.lm_mode = masked.is_some_and(|code| self.keyboard.table.is_lm_keycode(code));
        props.split = masked.is_none() && split == "split";
        props.view = ViewType::from_id(view).unwrap_or_default();
        props.view_selectable = self.settings.is_some();
        props.show_hint = masked.is_none();
        props.multi_select = self.selected.is_none();
        props.selecting = !self.picked.is_empty();
        props.selected = Arc::new(self.picked.clone());
        props.highlighted = Arc::new(highlighted);
        props.labels = self.labels.map(|pack| Arc::new(pack.labels.clone()));
        props.entries = entries;
        props.entry_hover = prefs.is_some_and(|p| p.entry_hover_preview);
        props.tab_order = prefs
            .and_then(|p| p.keycode_tab_order.as_ref())
            .map(|order| Arc::new(order.iter().map(|id| id.to_string_lossy().into_owned()).collect()));
        props.reorderable = self.settings.is_some();
        props
    }

    /// The Keyboard tab: the connected keyboard. Other keyboards and saved
    /// files are not read yet, so their lists are empty.
    pub(super) fn keyboard_tab(&self, device: Option<DeviceRow>) -> KeyboardTabProps {
        let keyboard = self.keyboard;
        let keys: Arc<[_]> = drawn_keys(keyboard).into();
        let layers = keyboard.layers();
        let mut codes = HashMap::new();
        for layer in 0..u8::try_from(layers).unwrap_or(u8::MAX) {
            for slot in keys.iter().filter_map(Slot::of) {
                let place: Option<SessionSlot> = session_slot(slot);
                let code = place.and_then(|place| keyboard.keycode_of(layer, place)).unwrap_or(0);
                codes.insert((u32::from(layer), slot), code);
            }
        }
        let view_matrix = self.settings.and_then(|s| s.prefs.view_matrix.as_ref());
        KeyboardTabProps {
            table: Arc::new(keyboard.table.clone()),
            devices: Arc::new(device.into_iter().collect()),
            probe: Probe::Idle,
            stored: Arc::default(),
            entries: Arc::default(),
            load_error: None,
            current: KeymapPreview {
                keys,
                codes: Arc::new(codes),
                layers,
                layer_names: Arc::new(keyboard.layer_names()),
                name: None,
                order: walk_keys(keyboard, view_matrix).into(),
            },
            loaded: None,
            scale: self.scale,
            loaded_scale: None,
            selected: Arc::new(self.picked.clone()),
            labels: self.labels.map(|pack| Arc::new(pack.labels.clone())),
        }
    }
}
