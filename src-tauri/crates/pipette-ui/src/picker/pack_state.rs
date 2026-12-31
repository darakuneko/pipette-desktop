// SPDX-License-Identifier: GPL-2.0-or-later
//! Which keymap tab of a Key Label pack is shown
//! (src/renderer/components/editors/use-keymap-pack-tabs.ts): the keyboard's
//! own keymap, or the pack's simulation of a rewrite.

/// The vertical tabs beside the keymap.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PackTab {
    /// The keyboard's keymap, without the pack's legends.
    #[default]
    Base,
    /// The pack's legends, read only.
    Pack,
}

/// Whether the tabs are shown: the pack asks for a rewrite, there is a keymap,
/// and no typing test runs.
pub fn shows_pack_tabs(pack_simulates: bool, keymap_loaded: bool, typing_test: bool) -> bool {
    pack_simulates && keymap_loaded && !typing_test
}

/// The tab choice. Methods answer whether the owner must drop its key
/// selection, which a read-only tab cannot keep.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PackTabState {
    tab: PackTab,
    /// The Key Label layout last seen.
    layout: String,
    /// The coming layout change is the user's own pick.
    user_change: bool,
}

impl PackTabState {
    pub fn new(layout: impl Into<String>) -> Self {
        Self { layout: layout.into(), ..Self::default() }
    }

    pub fn tab(&self) -> PackTab {
        self.tab
    }

    pub fn read_only(&self, shown: bool) -> bool {
        shown && self.tab == PackTab::Pack
    }

    pub fn select(&mut self, tab: PackTab) -> bool {
        self.tab = tab;
        tab == PackTab::Pack
    }

    /// The keyboard changed or its keymap emptied.
    pub fn reset(&mut self) -> bool {
        self.user_change = false;
        self.tab = PackTab::Base;
        true
    }

    /// The user picked `layout` in the Key Labels select. The same layout
    /// again opens the pack tab at once.
    pub fn user_picked(&mut self, layout: &str, shown: bool) -> bool {
        if layout != self.layout {
            self.user_change = true;
            false
        } else if shown {
            self.select(PackTab::Pack)
        } else {
            false
        }
    }

    /// The layout in effect is now `layout`. Only the user's own pick opens
    /// the pack tab, not restored settings.
    pub fn layout_changed(&mut self, layout: &str) -> bool {
        if layout == self.layout {
            return false;
        }
        layout.clone_into(&mut self.layout);
        std::mem::take(&mut self.user_change) && self.select(PackTab::Pack)
    }
}
