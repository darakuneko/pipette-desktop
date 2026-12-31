// SPDX-License-Identifier: GPL-2.0-or-later
//! One keycode and the lists keycodes are offered in.

use std::borrow::Cow;
use std::collections::HashSet;

/// A value put into a translated tooltip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TooltipValue {
    Int(i64),
    Text(&'static str),
}

/// One keycode as the pickers and key caps show it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keycode {
    pub qmk_id: Cow<'static, str>,
    pub label: Cow<'static, str>,
    /// Name for keymap.c export where it differs from `qmk_id`.
    pub c_export_id: Option<Cow<'static, str>>,
    /// English tooltip, the fallback of `tooltip_key`.
    pub tooltip: Option<Cow<'static, str>>,
    /// i18n key of `tooltip`. Unset for text the app does not own.
    pub tooltip_key: Option<Cow<'static, str>>,
    pub tooltip_params: Vec<(&'static str, TooltipValue)>,
    /// Whether the keycode wraps another one (`LSFT(kc)`).
    pub masked: bool,
    /// Character the key types, lowercase.
    pub printable: Option<&'static str>,
    /// `qmk_id` followed by the other names of the keycode.
    pub alias: Vec<Cow<'static, str>>,
    /// Key names the macro recorder reports for this keycode.
    pub recorder_alias: &'static [&'static str],
    pub requires_feature: Option<&'static str>,
    /// Whether the keyboard of the table lacks `requires_feature`.
    pub hidden: bool,
}

impl Keycode {
    /// Whether a keyboard with `supported_features` has this keycode.
    pub fn is_supported_by(&self, supported_features: &HashSet<String>) -> bool {
        self.requires_feature.is_none_or(|feature| supported_features.contains(feature))
    }
}

/// A static keycode in the generated data.
pub(crate) struct Def {
    pub qmk_id: &'static str,
    pub label: &'static str,
    pub c_export_id: Option<&'static str>,
    pub tooltip: Option<&'static str>,
    pub tooltip_key: Option<&'static str>,
    pub tooltip_params: &'static [(&'static str, TooltipValue)],
    pub masked: bool,
    pub printable: Option<&'static str>,
    /// The names besides `qmk_id`.
    pub alias: &'static [&'static str],
    pub recorder_alias: &'static [&'static str],
    pub requires_feature: Option<&'static str>,
}

/// The fields a generated entry leaves out.
pub(crate) const DEF: Def = Def {
    qmk_id: "",
    label: "",
    c_export_id: None,
    tooltip: None,
    tooltip_key: None,
    tooltip_params: &[],
    masked: false,
    printable: None,
    alias: &[],
    recorder_alias: &[],
    requires_feature: None,
};

impl Def {
    pub(crate) fn keycode(&self) -> Keycode {
        Keycode {
            qmk_id: Cow::Borrowed(self.qmk_id),
            label: Cow::Borrowed(self.label),
            c_export_id: self.c_export_id.map(Cow::Borrowed),
            tooltip: self.tooltip.map(Cow::Borrowed),
            tooltip_key: self.tooltip_key.map(Cow::Borrowed),
            tooltip_params: self.tooltip_params.to_vec(),
            masked: self.masked,
            printable: self.printable,
            alias: std::iter::once(self.qmk_id)
                .chain(self.alias.iter().copied())
                .map(Cow::Borrowed)
                .collect(),
            recorder_alias: self.recorder_alias,
            requires_feature: self.requires_feature,
            hidden: false,
        }
    }
}

macro_rules! categories {
    ($($variant:ident => $name:literal,)*) => {
        /// The keycode lists. A list that depends on the keyboard is empty in
        /// a table without one.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Category {
            $($variant,)*
        }

        impl Category {
            pub const ALL_CATEGORIES: &'static [Category] = &[$(Category::$variant,)*];

            /// Name of the list in the keycode reference.
            pub fn name(self) -> &'static str {
                match self {
                    $(Category::$variant => $name,)*
                }
            }
        }
    };
}

categories! {
    All => "KEYCODES",
    Special => "KEYCODES_SPECIAL",
    BasicLetters => "KEYCODES_BASIC_LETTERS",
    BasicNumbers => "KEYCODES_BASIC_NUMBERS",
    BasicSymbols => "KEYCODES_BASIC_SYMBOLS",
    BasicCharacters => "KEYCODES_BASIC_CHARACTERS",
    BasicEditing => "KEYCODES_BASIC_EDITING",
    BasicMods => "KEYCODES_BASIC_MODS",
    BasicNav => "KEYCODES_BASIC_NAV",
    BasicFunction => "KEYCODES_BASIC_FUNCTION",
    BasicLock => "KEYCODES_BASIC_LOCK",
    BasicNumpad => "KEYCODES_BASIC_NUMPAD",
    BasicSystem => "KEYCODES_BASIC_SYSTEM",
    Basic => "KEYCODES_BASIC",
    Shifted => "KEYCODES_SHIFTED",
    Iso => "KEYCODES_ISO",
    Jis => "KEYCODES_JIS",
    International => "KEYCODES_INTERNATIONAL",
    Language => "KEYCODES_LANGUAGE",
    Layers => "KEYCODES_LAYERS",
    LayersSpecial => "KEYCODES_LAYERS_SPECIAL",
    LayersMo => "KEYCODES_LAYERS_MO",
    LayersDf => "KEYCODES_LAYERS_DF",
    LayersPdf => "KEYCODES_LAYERS_PDF",
    LayersTg => "KEYCODES_LAYERS_TG",
    LayersTt => "KEYCODES_LAYERS_TT",
    LayersOsl => "KEYCODES_LAYERS_OSL",
    LayersTo => "KEYCODES_LAYERS_TO",
    LayersLt => "KEYCODES_LAYERS_LT",
    LayersLm => "KEYCODES_LAYERS_LM",
    Boot => "KEYCODES_BOOT",
    ModOsm => "KEYCODES_MOD_OSM",
    ModOneshotCtrl => "KEYCODES_MOD_ONESHOT_CTRL",
    ModMask => "KEYCODES_MOD_MASK",
    ModTap => "KEYCODES_MOD_TAP",
    ModSpecial => "KEYCODES_MOD_SPECIAL",
    Modifiers => "KEYCODES_MODIFIERS",
    LmMods => "KEYCODES_LM_MODS",
    BehaviorMagic => "KEYCODES_BEHAVIOR_MAGIC",
    BehaviorMode => "KEYCODES_BEHAVIOR_MODE",
    BehaviorAudio => "KEYCODES_BEHAVIOR_AUDIO",
    BehaviorHaptic => "KEYCODES_BEHAVIOR_HAPTIC",
    BehaviorAutoshift => "KEYCODES_BEHAVIOR_AUTOSHIFT",
    BehaviorCombo => "KEYCODES_BEHAVIOR_COMBO",
    BehaviorKeyOverride => "KEYCODES_BEHAVIOR_KEY_OVERRIDE",
    BehaviorRepeat => "KEYCODES_BEHAVIOR_REPEAT",
    BehaviorCapsWord => "KEYCODES_BEHAVIOR_CAPS_WORD",
    BehaviorTappingTerm => "KEYCODES_BEHAVIOR_TAPPING_TERM",
    BehaviorAutocorrect => "KEYCODES_BEHAVIOR_AUTOCORRECT",
    BehaviorLeader => "KEYCODES_BEHAVIOR_LEADER",
    BehaviorSwapHands => "KEYCODES_BEHAVIOR_SWAP_HANDS",
    BehaviorSwapHandsTap => "KEYCODES_BEHAVIOR_SWAP_HANDS_TAP",
    Behavior => "KEYCODES_BEHAVIOR",
    LightingBl => "KEYCODES_LIGHTING_BL",
    LightingRgb => "KEYCODES_LIGHTING_RGB",
    LightingMatrix => "KEYCODES_LIGHTING_MATRIX",
    LightingLedMatrix => "KEYCODES_LIGHTING_LED_MATRIX",
    Lighting => "KEYCODES_LIGHTING",
    SystemFkeys => "KEYCODES_SYSTEM_FKEYS",
    SystemControl => "KEYCODES_SYSTEM_CONTROL",
    SystemApp => "KEYCODES_SYSTEM_APP",
    SystemBrowser => "KEYCODES_SYSTEM_BROWSER",
    SystemPlayback => "KEYCODES_SYSTEM_PLAYBACK",
    SystemMouse => "KEYCODES_SYSTEM_MOUSE",
    SystemLock => "KEYCODES_SYSTEM_LOCK",
    SystemJoystick => "KEYCODES_SYSTEM_JOYSTICK",
    System => "KEYCODES_SYSTEM",
    TapDance => "KEYCODES_TAP_DANCE",
    User => "KEYCODES_USER",
    Macro => "KEYCODES_MACRO",
    MacroM => "KEYCODES_MACRO_M",
    MacroBase => "KEYCODES_MACRO_BASE",
    MidiBasic => "KEYCODES_MIDI_BASIC",
    MidiOctave => "KEYCODES_MIDI_OCTAVE",
    MidiTranspose => "KEYCODES_MIDI_TRANSPOSE",
    MidiVelocity => "KEYCODES_MIDI_VELOCITY",
    MidiChannel => "KEYCODES_MIDI_CHANNEL",
    MidiControl => "KEYCODES_MIDI_CONTROL",
    MidiSequencer => "KEYCODES_MIDI_SEQUENCER",
    MidiAdvanced => "KEYCODES_MIDI_ADVANCED",
    Midi => "KEYCODES_MIDI",
    Hidden => "KEYCODES_HIDDEN",
}
