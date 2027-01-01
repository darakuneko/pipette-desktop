// SPDX-License-Identifier: GPL-2.0-or-later
//! What the picker shows: which tabs there are and, for a tab, its headings
//! and tiles with their labels and their places in the multi-selection order
//! (TabbedKeycodes.tsx, BasicKeyboardView.tsx, KeycodeGrid.tsx). The view
//! draws exactly this.

use std::collections::HashSet;
use std::sync::Arc;

use pipette_keycodes::{Category, Keycode, KeycodeTable};

use super::categories::{BASIC_TAB, Group, LM_TAB, TABS, Tab, ViewType, basic_groups, group_by_layout_row};
use super::labels::{KeyLabels, split_display};
use super::layouts::{DisplayLayout, key_id, layout_for_width, layouts};
use super::split::{Order, is_shifted, shifted_keycode};

/// The settings that decide what the tiles are.
#[derive(Clone, Copy, Debug)]
pub struct ContentOptions<'a> {
    pub table: &'a KeycodeTable,
    /// Only basic keycodes: the inner part of a masked key is being picked.
    pub mask_only: bool,
    /// The modifiers of an `LM` key are being picked.
    pub lm_mode: bool,
    /// Keys and their shifted keycodes share a tile.
    pub split: bool,
    /// The view of the Basic tab.
    pub view: ViewType,
    pub labels: Option<&'a KeyLabels>,
}

impl ContentOptions<'_> {
    pub fn is_visible(&self, keycode: &Keycode) -> bool {
        if keycode.hidden {
            return false;
        }
        if self.mask_only && !self.lm_mode && !self.table.is_basic(&keycode.qmk_id) {
            return false;
        }
        !(self.split && is_shifted(&keycode.qmk_id))
    }

    /// Whether split tiles are drawn.
    fn split_tiles(&self) -> bool {
        self.split && !self.mask_only
    }

    fn draws_keyboard(&self, tab: &str) -> bool {
        tab == BASIC_TAB && self.view != ViewType::List && !self.lm_mode
    }
}

/// A tab of the bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TabEntry {
    pub id: &'static str,
    pub label_key: &'static str,
}

/// The tabs that have a keycode to show, in their default order.
pub fn visible_tabs(options: &ContentOptions) -> Vec<TabEntry> {
    if options.lm_mode {
        return vec![TabEntry { id: LM_TAB, label_key: "keycodes.modifiers" }];
    }
    TABS.iter()
        .filter(|tab| tab.keycodes(options.table).into_iter().any(|kc| options.is_visible(kc)))
        .map(|tab| TabEntry { id: tab.id, label_key: tab.label_key })
        .collect()
}

/// A keycode of a tile with its legend.
#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    pub keycode: Arc<Keycode>,
    pub label: String,
    /// The legend is the Key Label pack's.
    pub remapped: bool,
    /// The keycode the bubble describes, which a remapped half of a split
    /// tile takes from its legend.
    pub described: Arc<Keycode>,
    /// The place in the multi-selection order.
    pub index: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Tile {
    One(Face),
    Split { base: Face, shifted: Face },
}

impl Tile {
    /// The keycode of the tile, or of its lower half.
    pub fn base(&self) -> &Face {
        match self {
            Self::One(face) | Self::Split { base: face, .. } => face,
        }
    }

    pub fn faces(&self) -> impl Iterator<Item = &Face> {
        match self {
            Self::One(face) => [Some(face), None],
            Self::Split { base, shifted } => [Some(shifted), Some(base)],
        }
        .into_iter()
        .flatten()
    }
}

/// A heading with its tiles; a line break between the sections.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub label_key: &'static str,
    pub sections: Vec<Vec<Tile>>,
}

/// A key of the drawn keyboard. A key without a tile is not offered and is
/// drawn as a blank.
#[derive(Debug)]
pub struct Cell {
    /// The key in [`DisplayLayout::keys`].
    pub key: usize,
    pub tile: Option<Tile>,
}

/// The keyboard of the Basic tab. A key whose keycode the table lacks has no
/// cell.
#[derive(Debug)]
pub struct Keyboard {
    pub layout: &'static DisplayLayout,
    pub cells: Vec<Cell>,
}

#[derive(Debug, Default)]
pub struct TabContent {
    pub keyboard: Option<Keyboard>,
    /// Blocks side by side, row by row.
    pub rows: Vec<Vec<Block>>,
    /// A grid without a heading, for a tab without groups.
    pub flat: Vec<Tile>,
    /// The keycode numbers of the tab in multi-selection order.
    pub numbers: Vec<i64>,
}

impl TabContent {
    /// Every tile, in the order drawn.
    pub fn tiles(&self) -> impl Iterator<Item = &Tile> {
        let keyboard = self
            .keyboard
            .iter()
            .flat_map(|keyboard| keyboard.cells.iter().filter_map(|cell| cell.tile.as_ref()));
        let rows = self.rows.iter().flatten().flat_map(|block| block.sections.iter().flatten());
        keyboard.chain(rows).chain(&self.flat)
    }
}

fn layout_keycodes<'a>(
    options: &ContentOptions<'a>,
    layout: &DisplayLayout,
) -> (Vec<&'a Arc<Keycode>>, HashSet<String>) {
    let mut keycodes = Vec::new();
    let mut ids = HashSet::new();
    for key in &layout.kle {
        let Some(id) = key_id(key) else { continue };
        if let Some(keycode) = options.table.find_keycode(id)
            && options.is_visible(keycode)
        {
            keycodes.push(keycode);
            ids.insert(id.to_owned());
        }
    }
    (keycodes, ids)
}

fn visible<'a>(options: &ContentOptions, keycodes: Vec<&'a Arc<Keycode>>) -> Vec<&'a Arc<Keycode>> {
    keycodes.into_iter().filter(|kc| options.is_visible(kc)).collect()
}

/// The groups of a tab that have a keycode to show.
fn visible_groups(options: &ContentOptions, groups: &'static [Group]) -> Vec<&'static Group> {
    groups
        .iter()
        .filter(|group| group.keycodes.keycodes(options.table).into_iter().any(|kc| options.is_visible(kc)))
        .collect()
}

/// The keycodes of a group, section by section, as far as they are shown.
fn group_sections<'a>(options: &ContentOptions<'a>, group: &Group) -> Vec<Vec<&'a Arc<Keycode>>> {
    let sources =
        if group.sections.is_empty() { std::slice::from_ref(&group.keycodes) } else { group.sections };
    sources
        .iter()
        .map(|source| visible(options, source.keycodes(options.table)))
        .filter(|section| !section.is_empty())
        .collect()
}

/// The multi-selection order of a tab.
fn order(options: &ContentOptions, tab: &Tab, lm: &[Arc<Keycode>]) -> Order {
    let table = options.table;
    let mut order = Order::default();
    if options.draws_keyboard(tab.id) {
        let Some(layout) = layouts(options.view).first() else { return order };
        let (on_layout, ids) = layout_keycodes(options, layout);
        let remaining: Vec<Vec<&Arc<Keycode>>> = visible_groups(options, basic_groups(options.view))
            .into_iter()
            .map(|group| {
                let keycodes = group.keycodes.keycodes(table);
                keycodes
                    .into_iter()
                    .filter(|kc| !ids.contains(kc.qmk_id.as_ref()) && options.is_visible(kc))
                    .collect::<Vec<_>>()
            })
            .filter(|keycodes| !keycodes.is_empty())
            .collect();
        if options.split_tiles() {
            order.push_rows(table, &on_layout, layout);
            for group in remaining {
                order.push_group(table, &group);
            }
        } else {
            order.push_flat(&on_layout);
            for group in remaining {
                order.push_flat(&group);
            }
        }
        return order;
    }
    if options.lm_mode {
        let all: Vec<_> = lm.iter().filter(|kc| options.is_visible(kc)).collect();
        if options.split_tiles() {
            order.push_group(table, &all)
        } else {
            order.push_flat(&all)
        }
        return order;
    }
    if tab.groups.is_empty() {
        let all = visible(options, tab.keycodes(table));
        if options.split_tiles() {
            order.push_group(table, &all)
        } else {
            order.push_flat(&all)
        }
        return order;
    }
    for group in visible_groups(options, tab.groups) {
        let keycodes: Vec<_> = group_sections(options, group).into_iter().flatten().collect();
        if options.split_tiles() {
            order.push_group(table, &keycodes);
        } else {
            order.push_flat(&keycodes);
        }
    }
    order
}

/// Turns keycodes into tiles, placed by the tab's order.
struct Tiles<'a> {
    options: ContentOptions<'a>,
    order: Order,
}

impl Tiles<'_> {
    fn face(&self, keycode: &Arc<Keycode>, label: Option<String>, index: usize) -> Face {
        let remapped = label.is_some();
        // A remapped legend that is another keycode's label is described as
        // that keycode.
        let described = label
            .as_deref()
            .and_then(|label| self.options.table.find_keycode_by_label(label))
            .unwrap_or(keycode);
        Face {
            keycode: Arc::clone(keycode),
            label: label.unwrap_or_else(|| keycode.label.to_string()),
            remapped,
            described: Arc::clone(described),
            index,
        }
    }

    fn display(&self, qmk_id: &str) -> Option<String> {
        self.options.labels.and_then(|labels| labels.display(self.options.table, qmk_id))
    }

    /// `fallback` is the index of a key the order does not have.
    fn tile(&self, keycode: &Arc<Keycode>, fallback: usize) -> Tile {
        let entry = self.order.index.get(keycode.qmk_id.as_ref());
        let index = entry.map_or(fallback, |entry| entry.base);
        let shifted = if self.options.split_tiles() {
            shifted_keycode(self.options.table, &keycode.qmk_id).zip(entry.and_then(|entry| entry.shifted))
        } else {
            None
        };
        let display = self.display(&keycode.qmk_id);
        let Some((shifted, shifted_index)) = shifted else {
            let mut face = self.face(keycode, display, index);
            face.described = Arc::clone(keycode);
            return Tile::One(face);
        };
        let (base_display, shifted_display) = match display {
            Some(display) => {
                let (base, shifted) = split_display(&display);
                (Some(base), shifted)
            }
            None => (None, None),
        };
        let mut base = self.face(keycode, base_display, index);
        if !base.remapped {
            // The second line of a two-line label is the key's own legend.
            if let Some(second) = keycode.label.split('\n').nth(1) {
                base.label = second.to_owned();
            }
        }
        Tile::Split { base, shifted: self.face(shifted, shifted_display, shifted_index) }
    }

    fn grid(&self, keycodes: &[&Arc<Keycode>]) -> Vec<Tile> {
        keycodes.iter().enumerate().map(|(i, keycode)| self.tile(keycode, i)).collect()
    }
}

/// The content of the tab `tab` in a pane `width` design pixels wide.
pub fn tab_content(options: &ContentOptions, tab: &str, width: f64) -> TabContent {
    let table = options.table;
    let lm: Vec<Arc<Keycode>> = if options.lm_mode { table.available_lm_mods() } else { Vec::new() };
    let lm_tab = Tab { id: LM_TAB, label_key: "keycodes.modifiers", all: &[Category::LmMods], groups: &[] };
    let tab = if tab == LM_TAB && options.lm_mode {
        &lm_tab
    } else {
        match TABS.iter().find(|candidate| candidate.id == tab) {
            Some(tab) if !options.lm_mode => tab,
            _ => return TabContent::default(),
        }
    };
    let tiles = Tiles { options: *options, order: order(options, tab, &lm) };
    let numbers = tiles.order.keycodes.iter().map(|kc| table.deserialize(&kc.qmk_id)).collect();
    let mut content = TabContent { numbers, ..TabContent::default() };

    if options.draws_keyboard(tab.id) {
        let Some(layout) = layout_for_width(options.view, width) else {
            let lists = [
                Category::Special,
                Category::Basic,
                Category::Iso,
                Category::Jis,
                Category::International,
                Category::Language,
            ];
            let all = lists.iter().flat_map(|list| table.keycodes(*list)).collect();
            content.flat = tiles.grid(&visible(options, all));
            return content;
        };
        let mut fallback = 0;
        let cells = layout
            .keys
            .iter()
            .enumerate()
            .filter_map(|(i, key)| {
                let keycode = table.find_keycode(&key.qmk_id)?;
                let at = match tiles.order.index.get(keycode.qmk_id.as_ref()) {
                    Some(entry) => entry.base,
                    None => {
                        fallback += 1;
                        fallback - 1
                    }
                };
                let tile = options.is_visible(keycode).then(|| tiles.tile(keycode, at));
                Some(Cell { key: i, tile })
            })
            .collect();
        content.keyboard = Some(Keyboard { layout, cells });
        let shown: HashSet<&str> = layout
            .keys
            .iter()
            .filter(|key| table.find_keycode(&key.qmk_id).is_some())
            .map(|key| key.qmk_id.as_str())
            .collect();
        let remaining: Vec<(&Group, Vec<&Arc<Keycode>>)> = basic_groups(options.view)
            .iter()
            .map(|group| {
                let keycodes = group.keycodes.keycodes(table).into_iter();
                let rest = keycodes
                    .filter(|kc| !shown.contains(kc.qmk_id.as_ref()) && options.is_visible(kc))
                    .collect::<Vec<_>>();
                (group, rest)
            })
            .filter(|(_, rest)| !rest.is_empty())
            .collect();
        content.rows = group_by_layout_row(remaining, |(group, _)| group.layout_row)
            .into_iter()
            .map(|row| {
                row.into_iter()
                    .map(|(group, rest)| Block {
                        label_key: group.label_key,
                        sections: vec![tiles.grid(&rest)],
                    })
                    .collect()
            })
            .collect();
        return content;
    }

    let groups = visible_groups(options, tab.groups);
    if groups.is_empty() {
        let all = if options.lm_mode { lm.iter().collect() } else { tab.keycodes(table) };
        content.flat = tiles.grid(&visible(options, all));
        return content;
    }
    content.rows = group_by_layout_row(groups, |group| group.layout_row)
        .into_iter()
        .map(|row| {
            row.into_iter()
                .map(|group| Block {
                    label_key: group.label_key,
                    sections: group_sections(options, group).iter().map(|s| tiles.grid(s)).collect(),
                })
                .collect()
        })
        .collect();
    content
}

/// The tab shown: the chosen one, or the first while the chosen one is not
/// offered.
pub fn effective_tab<'a>(chosen: &'a str, tabs: &[TabEntry], keyboard_tab: bool) -> &'a str {
    let offered = if chosen == super::tab_order::KEYBOARD_TAB {
        keyboard_tab
    } else {
        tabs.iter().any(|tab| tab.id == chosen)
    };
    if offered { chosen } else { tabs.first().map_or(chosen, |tab| tab.id) }
}
