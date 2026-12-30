// SPDX-License-Identifier: GPL-2.0-or-later
//! [`KeycodeTable`]: the keycodes of one protocol and keyboard.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::{Arc, OnceLock};

use crate::data::static_keycodes::{STATIC_CATEGORIES, STATIC_KEYCODES};
use crate::keycode::{Category, Keycode, TooltipValue};
use crate::protocol::numbers;
use crate::tooltip_key::KEYCODE_TOOLTIP_NS;

/// Protocol 5 firmware reads the layer of `TO` from 4 bits, so `TO(16)` and
/// above have the numbers of `TO(0)` to `TO(15)` there.
const V5_TO_LAYER_LIMIT: usize = 16;

/// The protocol of a table built without one: that of current firmware.
const DEFAULT_PROTOCOL: i32 = 6;

/// A keycode of the keyboard definition.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CustomKeycode {
    pub name: Option<String>,
    pub title: Option<String>,
    pub short_name: Option<String>,
}

/// What a connected keyboard decides about the keycodes. The default is a
/// keyboard of the default protocol with nothing on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyboardContext {
    pub vial_protocol: i32,
    pub layers: u32,
    pub macro_count: u32,
    pub tap_dance_count: u32,
    pub custom_keycodes: Option<Vec<CustomKeycode>>,
    /// `"basic"` or `"advanced"` offer MIDI keycodes.
    pub midi: String,
    pub supported_features: HashSet<String>,
}

impl Default for KeyboardContext {
    fn default() -> Self {
        KeyboardContext {
            vial_protocol: DEFAULT_PROTOCOL,
            layers: 0,
            macro_count: 0,
            tap_dance_count: 0,
            custom_keycodes: None,
            midi: String::new(),
            supported_features: HashSet::new(),
        }
    }
}

/// The keyboard asks for a keycode that the protocol tables do not have
/// (a layer above 31, a macro or tap dance above 255, a custom keycode above
/// 63).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownKeycode(pub String);

impl fmt::Display for UnknownKeycode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unable to resolve qmk_id={}", self.0)
    }
}

impl std::error::Error for UnknownKeycode {}

/// Keycode by number.
pub(crate) type RawCodes = HashMap<i64, Arc<Keycode>>;

/// What the tables of the two protocol numberings share.
pub(crate) struct Core {
    lists: HashMap<Category, Vec<Arc<Keycode>>>,
    /// Every keycode by name, the last made of a name winning.
    pub registry: HashMap<String, Arc<Keycode>>,
    pub recorder: HashMap<&'static str, Arc<Keycode>>,
    /// Outer names of the masked keycodes.
    pub masked: HashSet<String>,
    /// The listed keycodes by name, without `(kc)`.
    pub by_id: HashMap<String, Arc<Keycode>>,
    pub by_label: HashMap<String, Arc<Keycode>>,
    /// Names an Any keycode expression can use, to the name of the keycode.
    pub expression_names: HashMap<String, String>,
    raw_v5: OnceLock<Arc<RawCodes>>,
    raw_v6: OnceLock<Arc<RawCodes>>,
}

impl Core {
    pub(crate) fn list(&self, category: Category) -> &[Arc<Keycode>] {
        self.lists.get(&category).map_or(&[], Vec::as_slice)
    }

    fn raw(&self, protocol: i32) -> Arc<RawCodes> {
        let cell = if protocol == 6 { &self.raw_v6 } else { &self.raw_v5 };
        Arc::clone(cell.get_or_init(|| Arc::new(self.build_raw(protocol))))
    }

    fn build_raw(&self, protocol: i32) -> RawCodes {
        let numbers = numbers(protocol);
        // A table built for protocol 6 can list TO(16..31); under another
        // protocol they must not take the numbers of TO(0..15).
        let aliased: &[Arc<Keycode>] = if protocol == 6 {
            &[]
        } else {
            self.list(Category::LayersTo).get(V5_TO_LAYER_LIMIT..).unwrap_or(&[])
        };
        self.list(Category::All)
            .iter()
            .filter(|kc| !aliased.iter().any(|a| Arc::ptr_eq(a, kc)))
            .map(|kc| (numbers.code(&kc.qmk_id), Arc::clone(kc)))
            .collect()
    }
}

/// The keycodes of one protocol and keyboard. Cloning is cheap.
#[derive(Clone)]
pub struct KeycodeTable {
    /// Protocol that names and numbers are translated with.
    pub(crate) protocol: i32,
    /// Numbers to keycodes, numbered as `protocol`.
    pub(crate) raw: Arc<RawCodes>,
    pub(crate) core: Arc<Core>,
}

impl fmt::Debug for KeycodeTable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("KeycodeTable")
            .field("protocol", &self.protocol)
            .field("keycodes", &self.keycodes(Category::All).len())
            .finish()
    }
}

impl Default for KeycodeTable {
    fn default() -> Self {
        Self::new(DEFAULT_PROTOCOL)
    }
}

impl KeycodeTable {
    /// The keycodes of `protocol` without a keyboard.
    pub fn new(protocol: i32) -> Self {
        Self::finish(protocol, Builder::new(None))
    }

    /// The keycodes of a connected keyboard.
    pub fn for_keyboard(keyboard: &KeyboardContext) -> Result<Self, UnknownKeycode> {
        let mut builder = Builder::new(Some(keyboard));
        builder.add_keyboard(keyboard);
        // Both numberings have the same names, so one check covers both.
        let numbers = numbers(keyboard.vial_protocol);
        let unknown =
            builder.all().iter().find(|kc| numbers.get(&kc.qmk_id).is_none()).map(|kc| kc.qmk_id.to_string());
        match unknown {
            Some(name) => Err(UnknownKeycode(name)),
            None => Ok(Self::finish(keyboard.vial_protocol, builder)),
        }
    }

    fn finish(protocol: i32, builder: Builder) -> Self {
        let core = Arc::new(builder.into_core());
        KeycodeTable { protocol, raw: core.raw(protocol), core }
    }

    pub fn protocol(&self) -> i32 {
        self.protocol
    }

    /// The same keyboard with names and numbers of `protocol`, both ways.
    /// `None` keeps the table as it is.
    pub fn with_protocol(&self, protocol: Option<i32>) -> Self {
        match protocol {
            None => self.clone(),
            Some(protocol) => {
                KeycodeTable { protocol, raw: self.core.raw(protocol), core: Arc::clone(&self.core) }
            }
        }
    }

    /// The keycodes of a list, in the order they are offered.
    pub fn keycodes(&self, category: Category) -> &[Arc<Keycode>] {
        self.core.list(category)
    }

    /// The listed keycode of a number.
    pub fn find_by_code(&self, code: impl Into<i64>) -> Option<&Arc<Keycode>> {
        self.raw.get(&code.into())
    }

    /// `code` as the value a keyboard takes: `None` outside 16 bits, and for
    /// the numbers that stand for keys the protocol lacks.
    pub fn keyboard_code(&self, code: impl Into<i64>) -> Option<u16> {
        let code = code.into();
        let value = u16::try_from(code).ok()?;
        (!numbers(self.protocol).is_stand_in(code)).then_some(value)
    }

    /// The number of a protocol constant or keycode name.
    pub fn resolve(&self, name: &str) -> Option<i64> {
        numbers(self.protocol).get(name)
    }
}

/// Collects the keycodes of a table.
struct Builder<'a> {
    keyboard: Option<&'a KeyboardContext>,
    lists: HashMap<Category, Vec<Arc<Keycode>>>,
    registry: HashMap<String, Arc<Keycode>>,
    recorder: HashMap<&'static str, Arc<Keycode>>,
    masked: HashSet<String>,
}

impl<'a> Builder<'a> {
    /// Starts with the static keycodes.
    fn new(keyboard: Option<&'a KeyboardContext>) -> Self {
        let mut builder = Builder {
            keyboard,
            lists: HashMap::new(),
            registry: HashMap::new(),
            recorder: HashMap::new(),
            masked: HashSet::new(),
        };
        let statics: Vec<_> = STATIC_KEYCODES.iter().map(|def| builder.register(def.keycode())).collect();
        for &(category, positions) in STATIC_CATEGORIES {
            let list = positions.iter().filter_map(|&i| statics.get(usize::from(i)).cloned()).collect();
            builder.lists.insert(category, list);
        }
        builder
    }

    fn register(&mut self, mut keycode: Keycode) -> Arc<Keycode> {
        if let Some(keyboard) = self.keyboard {
            keycode.hidden = !keycode.is_supported_by(&keyboard.supported_features);
        }
        let keycode = Arc::new(keycode);
        for &alias in keycode.recorder_alias {
            self.recorder.insert(alias, Arc::clone(&keycode));
        }
        self.registry.insert(keycode.qmk_id.to_string(), Arc::clone(&keycode));
        if keycode.masked {
            let outer = keycode.qmk_id.replacen("(kc)", "", 1);
            self.masked.insert(outer);
        }
        keycode
    }

    fn add(&mut self, category: Category, keycodes: Vec<Keycode>) {
        let list = keycodes.into_iter().map(|kc| self.register(kc)).collect();
        self.lists.insert(category, list);
    }

    fn concat(&self, categories: &[Category]) -> Vec<Arc<Keycode>> {
        categories
            .iter()
            .flat_map(|category| self.lists.get(category).into_iter().flatten())
            .cloned()
            .collect()
    }

    fn add_concat(&mut self, category: Category, parts: &[Category]) {
        let list = self.concat(parts);
        self.lists.insert(category, list);
    }

    fn add_keyboard(&mut self, keyboard: &KeyboardContext) {
        self.add_layers(keyboard);
        // Macros and tap dances above 255 have no number; one of them is
        // enough to make the keyboard fail.
        let macros =
            (0..keyboard.macro_count.min(257)).map(|x| plain(format!("M{x}"), format!("M{x}"))).collect();
        self.add(Category::MacroM, macros);
        self.add_concat(Category::Macro, &[Category::MacroM, Category::MacroBase]);
        let tap_dance = (0..keyboard.tap_dance_count.min(257))
            .map(|x| {
                let mut kc = plain(format!("TD({x})"), format!("TD({x})"));
                set_tooltip(&mut kc, "Tap dance keycode".into(), "tapDance", Vec::new());
                kc
            })
            .collect();
        self.add(Category::TapDance, tap_dance);
        let user = match &keyboard.custom_keycodes {
            Some(custom) if !custom.is_empty() => custom_user_keycodes(custom),
            _ => user_keycodes(),
        };
        self.add(Category::User, user);
        let midi: &[Category] = match keyboard.midi.as_str() {
            "basic" => &[Category::MidiBasic],
            "advanced" => &[Category::MidiBasic, Category::MidiAdvanced],
            _ => &[],
        };
        self.add_concat(Category::Midi, midi);
    }

    fn add_layers(&mut self, keyboard: &KeyboardContext) {
        let layers = keyboard.layers;

        let mut lock = plain("QK_LAYER_LOCK".into(), "Layer\nLock".into());
        set_tooltip(&mut lock, "Locks the current layer".into(), "layerLock", Vec::new());
        lock.alias.push("QK_LLCK".into());
        lock.requires_feature = Some("layer_lock");
        let mut special = vec![lock];
        if layers >= 4 {
            special.push(plain("FN_MO13".into(), "Fn1\n(Fn3)".into()));
            special.push(plain("FN_MO23".into(), "Fn2\n(Fn3)".into()));
        }
        self.add(Category::LayersSpecial, special);

        const TYPES: [(&str, &str, Category, Option<&str>); 7] = [
            (
                "MO",
                "Momentarily turn on layer when pressed (requires KC_TRNS on destination layer)",
                Category::LayersMo,
                None,
            ),
            ("DF", "Set the base (default) layer", Category::LayersDf, None),
            (
                "PDF",
                "Persistently set the base (default) layer",
                Category::LayersPdf,
                Some("persistent_default_layer"),
            ),
            ("TG", "Toggle layer on or off", Category::LayersTg, None),
            (
                "TT",
                "Normally acts like MO unless it's tapped multiple times, which toggles layer on",
                Category::LayersTt,
                None,
            ),
            ("OSL", "Momentarily activates layer until a key is pressed", Category::LayersOsl, None),
            (
                "TO",
                "Turns on layer and turns off all other layers, except the default layer",
                Category::LayersTo,
                None,
            ),
        ];
        for (name, description, category, feature) in TYPES {
            let count = if name == "TO" && keyboard.vial_protocol != 6 {
                layers.min(V5_TO_LAYER_LIMIT as u32)
            } else {
                layers
            };
            // Layers above 31 have no number; one of them is enough to make
            // the keyboard fail.
            let keycodes = (0..count.min(33))
                .map(|layer| {
                    let id = format!("{name}({layer})");
                    let mut kc = plain(id.clone(), id);
                    let key = format!("layer.{name}");
                    set_tooltip(&mut kc, description.into(), &key, Vec::new());
                    kc.requires_feature = feature;
                    kc
                })
                .collect();
            self.add(category, keycodes);
        }

        let tap = (0..layers.min(16))
            .map(|x| masked_layer(x, "LT", format!("kc on tap, switch to layer {x} while held")))
            .collect();
        self.add(Category::LayersLt, tap);
        let modded = (0..layers.min(16))
            .map(|x| masked_layer(x, "LM", format!("Momentarily activates layer {x} with modifier")))
            .collect();
        self.add(Category::LayersLm, modded);

        self.add_concat(
            Category::Layers,
            &[
                Category::LayersSpecial,
                Category::LayersMo,
                Category::LayersDf,
                Category::LayersPdf,
                Category::LayersTg,
                Category::LayersTt,
                Category::LayersOsl,
                Category::LayersTo,
                Category::LayersLt,
                Category::LayersLm,
            ],
        );
    }

    /// Every listed keycode, in the order that decides which of two with one
    /// number or label wins (the later).
    fn all(&self) -> Vec<Arc<Keycode>> {
        self.concat(&[
            Category::Special,
            Category::Basic,
            Category::Shifted,
            Category::Iso,
            Category::International,
            Category::Language,
            Category::Jis,
            Category::Layers,
            Category::Boot,
            Category::Modifiers,
            Category::Behavior,
            Category::Lighting,
            Category::System,
            Category::TapDance,
            Category::Macro,
            Category::User,
            Category::Hidden,
            Category::Midi,
        ])
    }

    fn into_core(mut self) -> Core {
        let all = self.all();
        let mut by_id: HashMap<_, _> =
            all.iter().map(|kc| (kc.qmk_id.replacen("(kc)", "", 1), Arc::clone(kc))).collect();
        let by_label = all.iter().map(|kc| (kc.label.to_string(), Arc::clone(kc))).collect();
        self.lists.insert(Category::All, all);
        // The MOD_ names have the numbers of basic keys, so they are found by
        // name only.
        for kc in self.lists.get(&Category::LmMods).into_iter().flatten() {
            by_id.insert(kc.qmk_id.to_string(), Arc::clone(kc));
        }
        let expression_names = self
            .concat(&[
                Category::Special,
                Category::Basic,
                Category::Shifted,
                Category::Iso,
                Category::International,
                Category::Language,
                Category::Jis,
                Category::Lighting,
                Category::System,
                Category::User,
            ])
            .iter()
            .flat_map(|kc| kc.alias.iter().map(|alias| (alias.to_string(), kc.qmk_id.to_string())))
            .collect();
        Core {
            lists: self.lists,
            registry: self.registry,
            recorder: self.recorder,
            masked: self.masked,
            by_id,
            by_label,
            expression_names,
            raw_v5: OnceLock::new(),
            raw_v6: OnceLock::new(),
        }
    }
}

fn plain(qmk_id: String, label: String) -> Keycode {
    Keycode {
        alias: vec![Cow::Owned(qmk_id.clone())],
        qmk_id: qmk_id.into(),
        label: label.into(),
        c_export_id: None,
        tooltip: None,
        tooltip_key: None,
        tooltip_params: Vec::new(),
        masked: false,
        printable: None,
        recorder_alias: &[],
        requires_feature: None,
        hidden: false,
    }
}

fn set_tooltip(
    keycode: &mut Keycode,
    tooltip: Cow<'static, str>,
    key: &str,
    params: Vec<(&'static str, TooltipValue)>,
) {
    keycode.tooltip = Some(tooltip);
    keycode.tooltip_key = Some(format!("{KEYCODE_TOOLTIP_NS}.{key}").into());
    keycode.tooltip_params = params;
}

/// `LT<layer>(kc)` or `LM<layer>(kc)`.
fn masked_layer(layer: u32, name: &str, tooltip: String) -> Keycode {
    let mut kc = plain(format!("{name}{layer}(kc)"), format!("{name} {layer}\n(kc)"));
    let params = vec![("layer", TooltipValue::Int(i64::from(layer)))];
    set_tooltip(&mut kc, tooltip.into(), &format!("layer.{name}"), params);
    kc.masked = true;
    kc
}

fn user_keycodes() -> Vec<Keycode> {
    (0..16)
        .map(|x| {
            let mut kc = plain(format!("USER{x:02}"), format!("User {x}"));
            let params = vec![("index", TooltipValue::Int(x))];
            set_tooltip(&mut kc, format!("User keycode {x}").into(), "user", params);
            kc
        })
        .collect()
}

fn custom_user_keycodes(custom: &[CustomKeycode]) -> Vec<Keycode> {
    custom
        .iter()
        // USER64 and above have no number; one of them is enough to make the
        // keyboard fail.
        .take(65)
        .enumerate()
        .map(|(x, c)| {
            let id = format!("USER{x:02}");
            let label = c.short_name.clone().unwrap_or_else(|| id.clone());
            let mut kc = plain(id.clone(), label);
            kc.tooltip = Some(c.title.clone().unwrap_or_else(|| id.clone()).into());
            kc.alias.push(c.name.clone().unwrap_or_else(|| id.clone()).into());
            kc.c_export_id = c.name.clone().map(Cow::Owned);
            kc
        })
        .collect()
}
