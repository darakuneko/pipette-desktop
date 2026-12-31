// SPDX-License-Identifier: GPL-2.0-or-later
//! The key popover's state (KeyPopover.tsx, PopoverTabKey.tsx): the tab, the
//! wrapper mode and the search box. The view draws it and hands the effects to
//! its owner, which writes the keycode and gives the new one back.

use std::sync::Arc;

use pipette_keycodes::{Keycode, KeycodeTable};

use super::popover_rules::{Effect, Mode, Workflow, initial_query, toggle_modifier};
use super::search::strip_prefix;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PopoverTab {
    #[default]
    Key,
    Code,
}

/// What the owner decided about the popover.
#[derive(Clone, Copy, Debug)]
pub struct PopoverSettings {
    /// The inner part of a masked key is edited.
    pub mask_only: bool,
    /// The search starts empty: there is no keycode to show.
    pub empty_initial: bool,
    /// A pick applies at once; else Enter applies it.
    pub quick_select: bool,
    /// An applied pick closes the popover.
    pub close_on_select: bool,
    /// The owner applies the modifiers of a mod mask itself.
    pub takes_mod_mask: bool,
    /// The owner would drop a write now: nothing is changed.
    pub writes_blocked: bool,
}

impl Default for PopoverSettings {
    fn default() -> Self {
        Self {
            mask_only: false,
            empty_initial: false,
            quick_select: true,
            close_on_select: true,
            takes_mod_mask: false,
            writes_blocked: false,
        }
    }
}

/// The search box.
#[derive(Clone, Debug, Default, PartialEq)]
struct Search {
    query: String,
    /// A result was picked: the list gives way to a note.
    suppressed: bool,
    /// Tells one box from the one before it.
    id: u32,
}

#[derive(Clone, Debug)]
pub struct PopoverModel {
    pub settings: PopoverSettings,
    tab: PopoverTab,
    workflow: Workflow,
    current: i64,
    /// The search box while it is on screen.
    search: Option<Search>,
    /// How many boxes there were.
    searches: u32,
}

impl PopoverModel {
    pub fn new(table: &KeycodeTable, current: i64, settings: PopoverSettings) -> Self {
        let workflow = Workflow::new(table, current, settings.mask_only);
        let tab = PopoverTab::Key;
        let mut model = Self { settings, tab, workflow, current, search: None, searches: 0 };
        model.sync_search(table);
        model
    }

    pub fn tab(&self) -> PopoverTab {
        self.tab
    }

    pub fn current(&self) -> i64 {
        self.current
    }

    pub fn mode(&self) -> Mode {
        self.workflow.mode
    }

    pub fn layer(&self) -> i64 {
        self.workflow.layer
    }

    pub fn mod_mask(&self, table: &KeycodeTable) -> i64 {
        self.workflow.mod_mask(table, self.current)
    }

    pub fn has_pending(&self) -> bool {
        self.workflow.has_pending()
    }

    /// The mode buttons are offered.
    pub fn mode_buttons(&self) -> bool {
        !self.settings.mask_only
    }

    /// The search box is on screen: not on the Code tab, and not while the
    /// modifiers of an `LM` key are picked with the strip.
    pub fn shows_search(&self) -> bool {
        self.tab == PopoverTab::Key && self.workflow.mode != Mode::LayerMod
    }

    /// The box's text, and whether a pick replaced the results.
    pub fn query(&self) -> Option<(&str, bool)> {
        self.search.as_ref().map(|search| (search.query.as_str(), search.suppressed))
    }

    /// Changes each time the box comes on screen again or is emptied to start
    /// over, which is when it takes the focus.
    pub fn search_id(&self) -> Option<u32> {
        self.search.as_ref().map(|search| search.id)
    }

    /// The keycode the search describes: an `LM` value left over from the
    /// mode just turned off counts as none.
    fn searched_code(&self, table: &KeycodeTable) -> i64 {
        if table.is_lm_keycode(self.current) { 0 } else { self.current }
    }

    /// Only basic keycodes are searched.
    pub fn basic_only(&self, table: &KeycodeTable) -> bool {
        self.settings.mask_only
            || self.mod_mask(table) > 0
            || matches!(self.workflow.mode, Mode::LayerTap | Mode::ShiftTap)
    }

    /// The modifiers of an `LM` key are searched.
    pub fn searches_lm_mods(&self, table: &KeycodeTable) -> bool {
        self.settings.mask_only && table.is_lm_keycode(self.searched_code(table))
    }

    /// Fills the search box when it comes on screen. Call it after the state
    /// or the keycode changed.
    pub fn sync_search(&mut self, table: &KeycodeTable) {
        if !self.shows_search() {
            self.search = None;
        } else if self.search.is_none() {
            let code = self.searched_code(table);
            let query = if self.settings.empty_initial {
                String::new()
            } else {
                let basic_key_only = matches!(self.workflow.mode, Mode::LayerTap | Mode::ShiftTap);
                let mods = self.mod_mask(table);
                initial_query(table, code, self.settings.mask_only, mods, basic_key_only)
            };
            self.searches += 1;
            self.search = Some(Search { query, suppressed: false, id: self.searches });
        }
    }

    pub fn set_tab(&mut self, table: &KeycodeTable, tab: PopoverTab) {
        self.tab = tab;
        self.sync_search(table);
    }

    /// The keycode under edit is now `code`.
    pub fn set_current(&mut self, table: &KeycodeTable, code: i64) {
        self.current = code;
        self.sync_search(table);
    }

    /// The layer sidebar shows another layer, whose keycode is `code`.
    pub fn show_layer(&mut self, table: &KeycodeTable, code: i64) {
        self.current = code;
        let effects = self.workflow.show_layer(table, code, self.settings.mask_only);
        self.take(effects);
        self.sync_search(table);
    }

    pub fn type_query(&mut self, query: &str) {
        if let Some(search) = &mut self.search {
            query.clone_into(&mut search.query);
            search.suppressed = false;
        }
    }

    /// Carries out the popover's own part of the effects.
    fn take(&mut self, effects: Vec<Effect>) -> Vec<Effect> {
        let (own, owner): (Vec<_>, Vec<_>) =
            effects.into_iter().partition(|effect| *effect == Effect::ResetSearch);
        if !own.is_empty() {
            self.search = None;
        }
        owner
    }

    pub fn press_mode(&mut self, table: &KeycodeTable, mode: Mode) -> Vec<Effect> {
        if self.settings.writes_blocked {
            return Vec::new();
        }
        let effects = self.workflow.set_mode(table, self.current, mode);
        self.take(effects)
    }

    /// The modifier `bit` of one hand in the strip.
    pub fn press_modifier(&mut self, table: &KeycodeTable, bit: usize, right: bool) -> Vec<Effect> {
        if self.settings.writes_blocked {
            return Vec::new();
        }
        let mask = toggle_modifier(self.mod_mask(table), bit, right);
        let effects = self.workflow.set_modifiers(table, self.current, mask, self.settings.takes_mod_mask);
        self.take(effects)
    }

    pub fn press_layer(&mut self, table: &KeycodeTable, layer: i64) -> Vec<Effect> {
        if self.settings.writes_blocked {
            return Vec::new();
        }
        let effects = self.workflow.set_layer(table, self.current, layer);
        self.take(effects)
    }

    /// A search result was clicked.
    pub fn pick(&mut self, table: &KeycodeTable, keycode: &Arc<Keycode>) -> Vec<Effect> {
        let PopoverSettings { quick_select, close_on_select, writes_blocked, .. } = self.settings;
        let effects =
            self.workflow.pick(table, self.current, keycode, quick_select, close_on_select, writes_blocked);
        if let Some(search) = &mut self.search {
            search.suppressed = true;
            search.query = if keycode.label.is_empty() {
                strip_prefix(&keycode.qmk_id).to_owned()
            } else {
                keycode.label.to_string()
            };
        }
        self.take(effects)
    }

    /// Enter, or the close hint.
    pub fn confirm(&mut self) -> Vec<Effect> {
        let effects = self.workflow.confirm(self.settings.close_on_select, self.settings.writes_blocked);
        self.take(effects)
    }
}
