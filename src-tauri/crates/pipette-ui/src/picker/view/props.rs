// SPDX-License-Identifier: GPL-2.0-or-later
//! What the picker is given and what it reports.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::{AnyElement, AnyView, App, Window};
use pipette_keycodes::{Keycode, KeycodeTable};

use super::super::bubbles::EntrySource;
use super::super::categories::ViewType;
use super::super::content::ContentOptions;
use super::super::entries::{Entries, EntryKind};
use super::super::labels::KeyLabels;

/// What a footer of a tab draws.
pub type Footer = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

/// Everything the picker shows.
#[derive(Clone)]
pub struct PickerProps {
    /// The keycodes of the connected keyboard.
    pub table: Arc<KeycodeTable>,
    /// Only basic keycodes: the inner part of a masked key is being picked.
    pub mask_only: bool,
    /// The modifiers of an `LM` key are being picked.
    pub lm_mode: bool,
    /// Keys and their shifted keycodes share a tile.
    pub split: bool,
    /// The view of the Basic tab.
    pub view: ViewType,
    /// The view can be chosen under the Basic tab.
    pub view_selectable: bool,
    /// Shows how multi-selection works.
    pub show_hint: bool,
    /// Shows the close button.
    pub closable: bool,
    /// Ctrl and Shift clicks select several tiles.
    pub multi_select: bool,
    /// Tiles are selected: a plain click selects too.
    pub selecting: bool,
    /// The selected places of the current tab.
    pub selected: Arc<BTreeSet<usize>>,
    /// Keycodes marked by name.
    pub highlighted: Arc<HashSet<String>>,
    /// The legends of the active Key Label pack.
    pub labels: Option<Arc<KeyLabels>>,
    /// The keyboard's macros and dynamic entries.
    pub entries: Entries,
    /// The keyboard's "Fav Hover Details" setting.
    pub entry_hover: bool,
    /// The saved order of the tabs.
    pub tab_order: Option<Arc<Vec<String>>>,
    /// The tabs can be reordered.
    pub reorderable: bool,
    /// The content of the "Keyboard" tab, which is offered with it.
    pub keyboard_tab: Option<AnyView>,
    /// Content below a tab, by tab id.
    pub footers: Rc<HashMap<&'static str, Footer>>,
}

impl PickerProps {
    pub fn new(table: Arc<KeycodeTable>) -> Self {
        Self {
            table,
            mask_only: false,
            lm_mode: false,
            split: true,
            view: ViewType::default(),
            view_selectable: false,
            show_hint: false,
            closable: false,
            multi_select: false,
            selecting: false,
            selected: Arc::default(),
            highlighted: Arc::default(),
            labels: None,
            entries: Entries::default(),
            entry_hover: false,
            tab_order: None,
            reorderable: false,
            keyboard_tab: None,
            footers: Rc::default(),
        }
    }

    pub(super) fn content_options(&self) -> ContentOptions<'_> {
        ContentOptions {
            table: &self.table,
            mask_only: self.mask_only,
            lm_mode: self.lm_mode,
            split: self.split,
            view: self.view,
            labels: self.labels.as_deref(),
        }
    }

    pub(super) fn entry_source(&self) -> EntrySource {
        EntrySource { table: self.table.clone(), entries: self.entries.clone(), enabled: self.entry_hover }
    }

    pub(super) fn has_keyboard_tab(&self) -> bool {
        self.keyboard_tab.is_some() && !self.mask_only
    }
}

/// What the user did in the picker.
#[derive(Clone, Debug, PartialEq)]
pub enum PickerEvent {
    /// A keycode was picked.
    Picked(Arc<Keycode>),
    /// Follows the second `Picked` of a double click.
    DoublePicked(Arc<Keycode>),
    /// Enter: the current choice is done.
    Confirm,
    /// A tile was selected among several. `numbers` are the keycodes of the
    /// tab in the order `index` counts in.
    MultiSelect {
        index: usize,
        code: i64,
        ctrl: bool,
        shift: bool,
        numbers: Arc<[i64]>,
    },
    /// A click beside every control.
    Background,
    /// The user chose a tab.
    TabChanged,
    /// The "Keyboard" tab came on screen or left it. A released picker sends
    /// no events: see [`super::Picker::report_release`].
    KeyboardTabShown(bool),
    /// The reorder mode of the tabs opened or ended. Its end on release is
    /// given by [`super::Picker::report_release`] as well.
    ReorderModeChanged(bool),
    Close,
    ViewChanged(ViewType),
    /// A combo, key override or alt repeat key tile was clicked.
    OpenEntry {
        kind: EntryKind,
        index: usize,
    },
    /// The tabs were reordered; `None` restores the default order.
    TabOrderChanged(Option<Vec<String>>),
}
