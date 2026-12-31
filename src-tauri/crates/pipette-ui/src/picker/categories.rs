// SPDX-License-Identifier: GPL-2.0-or-later
//! The picker's tabs, their groups and the order of both
//! (src/renderer/components/keycodes/categories.ts).

use std::sync::Arc;

use pipette_keycodes::{Category as C, Keycode, KeycodeTable};

/// Which physical layout the Basic tab draws.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ViewType {
    #[default]
    Ansi,
    Iso,
    Jis,
    /// Groups of tiles without a keyboard.
    List,
}

impl ViewType {
    pub const ALL: [ViewType; 4] = [ViewType::Ansi, ViewType::Iso, ViewType::Jis, ViewType::List];

    /// The id stored in the app's settings.
    pub const fn id(self) -> &'static str {
        match self {
            Self::Ansi => "ansi",
            Self::Iso => "iso",
            Self::Jis => "jis",
            Self::List => "list",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|view| view.id() == id)
    }

    /// The name in the view type select.
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Ansi => "settings.basicViewTypeAnsi",
            Self::Iso => "settings.basicViewTypeIso",
            Self::Jis => "settings.basicViewTypeJis",
            Self::List => "settings.basicViewTypeList",
        }
    }
}

/// The keycodes of a group: lists of the keycode table, one after the other,
/// or a part of one.
#[derive(Clone, Copy, Debug)]
pub enum Source {
    Lists(&'static [C]),
    /// The first `n` keycodes of a list.
    Take(C, usize),
    /// A list without its first `n` keycodes.
    Skip(C, usize),
}

impl Source {
    pub fn keycodes(self, table: &KeycodeTable) -> Vec<&Arc<Keycode>> {
        match self {
            Self::Lists(lists) => lists.iter().flat_map(|list| table.keycodes(*list)).collect(),
            Self::Take(list, n) => table.keycodes(list).iter().take(n).collect(),
            Self::Skip(list, n) => table.keycodes(list).iter().skip(n).collect(),
        }
    }
}

#[derive(Debug)]
pub struct Group {
    /// The i18n key of the heading.
    pub label_key: &'static str,
    pub keycodes: Source,
    /// Parts drawn with a line break between them, in place of `keycodes`.
    pub sections: &'static [Source],
    /// Neighbouring groups with one layout row are side by side.
    pub layout_row: Option<u8>,
}

#[derive(Debug)]
pub struct Tab {
    pub id: &'static str,
    pub label_key: &'static str,
    /// The keycodes that decide whether the tab is offered.
    pub all: &'static [C],
    /// Empty for a tab showing `all` as one grid.
    pub groups: &'static [Group],
}

const fn group(label_key: &'static str, list: &'static [C]) -> Group {
    Group { label_key, keycodes: Source::Lists(list), sections: &[], layout_row: None }
}

const fn row(label_key: &'static str, list: &'static [C], layout_row: u8) -> Group {
    Group { label_key, keycodes: Source::Lists(list), sections: &[], layout_row: Some(layout_row) }
}

const CHARACTER_SECTIONS: &[Source] =
    &[Source::Lists(&[C::BasicNumbers, C::BasicSymbols]), Source::Lists(&[C::BasicLetters])];

const fn characters(layout_row: Option<u8>) -> Group {
    Group {
        label_key: "keycodes.group.characters",
        keycodes: Source::Lists(&[C::BasicCharacters]),
        sections: CHARACTER_SECTIONS,
        layout_row,
    }
}

const FUNCTION: &[C] = &[C::BasicFunction, C::SystemFkeys];

/// The Basic tab's groups in the list view.
const BASIC_LIST: &[Group] = &[
    characters(None),
    group("keycodes.group.function", FUNCTION),
    group("keycodes.group.shifted", &[C::Shifted]),
    row("keycodes.group.editing", &[C::BasicEditing], 1),
    row("keycodes.group.modifiers", &[C::BasicMods], 1),
    row("keycodes.group.navigation", &[C::BasicNav], 1),
    group("keycodes.group.numpad", &[C::BasicNumpad]),
    row("keycodes.group.internal", &[C::Special], 3),
    row("keycodes.iso", &[C::Iso], 3),
    row("keycodes.jis", &[C::Jis], 3),
    row("keycodes.international", &[C::International], 3),
    row("keycodes.language", &[C::Language], 3),
    row("keycodes.group.lock", &[C::BasicLock], 3),
    row("keycodes.group.system", &[C::BasicSystem], 3),
];

/// The groups below the ANSI keyboard.
const BASIC_ANSI: &[Group] = &[
    group("keycodes.group.numpad", &[C::BasicNumpad]),
    group("keycodes.group.navigation", &[C::BasicNav]),
    characters(Some(1)),
    row("keycodes.group.editing", &[C::BasicEditing], 1),
    row("keycodes.group.modifiers", &[C::BasicMods], 1),
    group("keycodes.group.function", FUNCTION),
    group("keycodes.group.shifted", &[C::Shifted]),
    row("keycodes.group.internal", &[C::Special], 2),
    row("keycodes.iso", &[C::Iso], 2),
    row("keycodes.jis", &[C::Jis], 2),
    row("keycodes.international", &[C::International], 2),
    row("keycodes.language", &[C::Language], 2),
    row("keycodes.group.lock", &[C::BasicLock], 2),
    row("keycodes.group.system", &[C::BasicSystem], 2),
];

/// The groups below the ISO and JIS keyboards.
const BASIC_ISO: &[Group] = &[
    group("keycodes.group.numpad", &[C::BasicNumpad]),
    group("keycodes.group.navigation", &[C::BasicNav]),
    characters(Some(1)),
    row("keycodes.group.function", FUNCTION, 1),
    group("keycodes.group.shifted", &[C::Shifted]),
    row("keycodes.group.internal", &[C::Special], 2),
    row("keycodes.iso", &[C::Iso], 2),
    row("keycodes.jis", &[C::Jis], 2),
    row("keycodes.international", &[C::International], 2),
    row("keycodes.language", &[C::Language], 2),
    row("keycodes.group.lock", &[C::BasicLock], 3),
    row("keycodes.group.system", &[C::BasicSystem], 3),
    row("keycodes.group.editing", &[C::BasicEditing], 4),
    row("keycodes.group.modifiers", &[C::BasicMods], 4),
];

/// The groups of the Basic tab for a view.
pub const fn basic_groups(view: ViewType) -> &'static [Group] {
    match view {
        ViewType::Ansi => BASIC_ANSI,
        ViewType::Iso | ViewType::Jis => BASIC_ISO,
        ViewType::List => BASIC_LIST,
    }
}

pub const BASIC_TAB: &str = "basic";
/// The only tab while the inner part of an `LM` key is picked.
pub const LM_TAB: &str = "lm-mods";

const fn tab(id: &'static str, label_key: &'static str, all: &'static [C], groups: &'static [Group]) -> Tab {
    Tab { id, label_key, all, groups }
}

/// The tabs in their default order. The Basic tab's groups depend on the view
/// ([`basic_groups`]).
pub const TABS: &[Tab] = &[
    tab(
        BASIC_TAB,
        "keycodes.basic",
        &[C::Special, C::Basic, C::Shifted, C::Iso, C::Jis, C::International, C::Language, C::SystemFkeys],
        BASIC_LIST,
    ),
    tab(
        "layers",
        "keycodes.layers",
        &[C::Layers],
        &[
            row("keycodes.group.layerLT", &[C::LayersLt], 1),
            row("keycodes.group.layerLM", &[C::LayersLm], 1),
            row("keycodes.group.layerMO", &[C::LayersMo], 2),
            row("keycodes.group.layerDF", &[C::LayersDf], 2),
            row("keycodes.group.layerPDF", &[C::LayersPdf], 3),
            row("keycodes.group.layerTG", &[C::LayersTg], 3),
            row("keycodes.group.layerTT", &[C::LayersTt], 4),
            row("keycodes.group.layerOSL", &[C::LayersOsl], 4),
            row("keycodes.group.layerTO", &[C::LayersTo], 5),
            row("keycodes.group.layerSpecial", &[C::LayersSpecial], 5),
        ],
    ),
    tab(
        "modifiers",
        "keycodes.modifiers",
        &[C::Modifiers],
        &[
            Group {
                label_key: "keycodes.group.osm",
                keycodes: Source::Lists(&[C::ModOsm]),
                sections: &[Source::Take(C::ModOsm, 15), Source::Skip(C::ModOsm, 15)],
                layout_row: Some(1),
            },
            row("keycodes.group.oneShotControl", &[C::ModOneshotCtrl], 1),
            Group {
                label_key: "keycodes.group.modMask",
                keycodes: Source::Lists(&[C::ModMask]),
                sections: &[Source::Take(C::ModMask, 15), Source::Skip(C::ModMask, 15)],
                layout_row: Some(2),
            },
            row("keycodes.group.modSpecial", &[C::ModSpecial], 2),
            Group {
                label_key: "keycodes.group.modTap",
                keycodes: Source::Lists(&[C::ModTap]),
                sections: &[Source::Take(C::ModTap, 15), Source::Skip(C::ModTap, 15)],
                layout_row: None,
            },
        ],
    ),
    tab(
        "system",
        "keycodes.system",
        &[C::System, C::BehaviorAudio, C::BehaviorHaptic, C::Boot],
        &[
            row("keycodes.group.mouse", &[C::SystemMouse], 0),
            row("keycodes.group.boot", &[C::Boot], 0),
            group("keycodes.group.joystick", &[C::SystemJoystick]),
            row("keycodes.group.audio", &[C::BehaviorAudio], 1),
            row("keycodes.group.haptic", &[C::BehaviorHaptic], 1),
            row("keycodes.group.mediaPlayback", &[C::SystemPlayback], 2),
            row("keycodes.group.browser", &[C::SystemBrowser], 2),
            row("keycodes.group.systemControl", &[C::SystemControl], 3),
            row("keycodes.group.lockingKeys", &[C::SystemLock], 3),
            row("keycodes.group.app", &[C::SystemApp], 3),
        ],
    ),
    tab(
        "midi",
        "keycodes.midi",
        &[C::Midi],
        &[
            group("keycodes.group.midiNotes", &[C::MidiBasic]),
            row("keycodes.group.midiOctave", &[C::MidiOctave], 1),
            row("keycodes.group.midiTranspose", &[C::MidiTranspose], 1),
            row("keycodes.group.midiVelocity", &[C::MidiVelocity], 2),
            row("keycodes.group.midiChannel", &[C::MidiChannel], 2),
            row("keycodes.group.midiControl", &[C::MidiControl], 3),
            row("keycodes.group.sequencer", &[C::MidiSequencer], 3),
        ],
    ),
    tab(
        "lighting",
        "keycodes.lighting",
        &[C::Lighting],
        &[
            group("keycodes.group.rgbMatrix", &[C::LightingMatrix]),
            group("keycodes.group.rgbLighting", &[C::LightingRgb]),
            group("keycodes.group.backlight", &[C::LightingBl]),
            group("keycodes.group.ledMatrix", &[C::LightingLedMatrix]),
        ],
    ),
    tab("tapDance", "keycodes.tapDance", &[C::TapDance], &[]),
    tab("macro", "keycodes.macro", &[C::Macro], &[group("keycodes.group.macroDM", &[C::MacroBase])]),
    tab(
        "combo",
        "keycodes.combo",
        &[C::BehaviorCombo],
        &[group("keycodes.group.comboKeys", &[C::BehaviorCombo])],
    ),
    tab(
        "keyOverride",
        "keycodes.keyOverride",
        &[C::BehaviorKeyOverride],
        &[group("keycodes.group.keyOverrideKeys", &[C::BehaviorKeyOverride])],
    ),
    tab(
        "altRepeatKey",
        "keycodes.altRepeatKey",
        &[C::BehaviorRepeat],
        &[group("keycodes.group.altRepeatKeyKeys", &[C::BehaviorRepeat])],
    ),
    tab(
        "behavior",
        "keycodes.behavior",
        &[
            C::BehaviorMagic,
            C::BehaviorMode,
            C::BehaviorAutoshift,
            C::BehaviorSwapHands,
            C::BehaviorSwapHandsTap,
            C::BehaviorCapsWord,
            C::BehaviorTappingTerm,
            C::BehaviorAutocorrect,
            C::BehaviorLeader,
        ],
        &[
            group("keycodes.group.magic", &[C::BehaviorMagic]),
            group("keycodes.group.mode", &[C::BehaviorMode]),
            row("keycodes.group.autoShift", &[C::BehaviorAutoshift], 3),
            row("keycodes.group.autocorrect", &[C::BehaviorAutocorrect], 3),
            row("keycodes.group.leader", &[C::BehaviorLeader], 3),
            row("keycodes.group.swapHands", &[C::BehaviorSwapHands, C::BehaviorSwapHandsTap], 4),
            row("keycodes.group.capsWord", &[C::BehaviorCapsWord], 4),
            row("keycodes.group.tappingTerm", &[C::BehaviorTappingTerm], 4),
        ],
    ),
    tab("user", "keycodes.user", &[C::User], &[]),
];

impl Tab {
    /// The keycodes that decide whether the tab is offered.
    pub fn keycodes<'a>(&self, table: &'a KeycodeTable) -> Vec<&'a Arc<Keycode>> {
        let mut keycodes = Source::Lists(self.all).keycodes(table);
        // The function keys of the system list belong to the Basic tab.
        if self.id == "system" {
            let function_keys = table.keycodes(C::SystemFkeys);
            keycodes.retain(|kc| !function_keys.iter().any(|f| Arc::ptr_eq(f, kc)));
        }
        keycodes
    }
}

/// The tab `id` of [`TABS`].
pub fn tab_by_id(id: &str) -> Option<&'static Tab> {
    TABS.iter().find(|tab| tab.id == id)
}

/// Cuts `items` into the rows the groups are drawn in: neighbours with one
/// layout row share a row.
pub fn group_by_layout_row<T>(items: Vec<T>, layout_row: impl Fn(&T) -> Option<u8>) -> Vec<Vec<T>> {
    let mut rows: Vec<Vec<T>> = Vec::new();
    for item in items {
        let wanted = layout_row(&item);
        match rows.last_mut() {
            Some(row) if wanted.is_some() && row.first().is_some_and(|first| layout_row(first) == wanted) => {
                row.push(item);
            }
            _ => rows.push(vec![item]),
        }
    }
    rows
}
