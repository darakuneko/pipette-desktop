// SPDX-License-Identifier: GPL-2.0-or-later
//! What the key popover does with a keycode: the wrapper modes (mod mask,
//! mod-tap, LT, SH_T, LM) and when a pick is applied
//! (use-popover-keycode-workflow.ts), the Code tab's hex input
//! (PopoverTabCode.tsx) and the search box's first text (PopoverTabKey.tsx).

use std::sync::Arc;

use pipette_keycodes::{
    Keycode, KeycodeTable, build_mod_mask_keycode, extract_basic_key, extract_lt_layer, extract_mod_mask,
    is_mod_mask_keycode,
};

use super::search::strip_prefix;

/// How a modifier and a basic key are combined.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    None,
    ModMask,
    ModTap,
    LayerTap,
    ShiftTap,
    LayerMod,
}

impl Mode {
    /// The modes with a button, in their order.
    pub const BUTTONS: [(Mode, &'static str, &'static str); 5] = [
        (Mode::ModMask, "mod-mask", "editor.keymap.keyPopover.modMask"),
        (Mode::ModTap, "mod-tap", "editor.keymap.keyPopover.modTap"),
        (Mode::LayerTap, "lt", "editor.keymap.keyPopover.lt"),
        (Mode::ShiftTap, "sh-t", "editor.keymap.keyPopover.shT"),
        (Mode::LayerMod, "lm", "editor.keymap.keyPopover.lm"),
    ];

    pub fn detect(table: &KeycodeTable, code: i64, mask_only: bool) -> Mode {
        if mask_only {
            Mode::None
        } else if table.is_lt_keycode(code) {
            Mode::LayerTap
        } else if table.is_sht_keycode(code) {
            Mode::ShiftTap
        } else if table.is_lm_keycode(code) {
            Mode::LayerMod
        } else if table.is_mod_tap_keycode(code) {
            Mode::ModTap
        } else if is_mod_mask_keycode(code) {
            Mode::ModMask
        } else {
            Mode::None
        }
    }

    pub fn has_modifiers(self) -> bool {
        matches!(self, Mode::ModMask | Mode::ModTap | Mode::LayerMod)
    }

    pub fn has_layer(self) -> bool {
        matches!(self, Mode::LayerTap | Mode::LayerMod)
    }
}

/// The modifier strip's bits: the four modifiers and the right-hand flag.
pub const MOD_NAMES: [&str; 4] = ["Ctl", "Sft", "Alt", "Gui"];
pub const RIGHT_BIT: i64 = 1 << 4;

/// The mask after the modifier `bit` of one hand is toggled.
pub fn toggle_modifier(mask: i64, bit: usize, right: bool) -> i64 {
    let toggled = mask ^ (1 << bit);
    let side = if right && toggled & 0x0f != 0 { toggled | RIGHT_BIT } else { toggled & !RIGHT_BIT };
    side & 0x1f
}

/// What the user picked while quick select is off.
#[derive(Clone, Debug, PartialEq)]
enum Pending {
    Keycode(Arc<Keycode>),
    Raw(i64),
}

/// What the popover asks its owner for.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// A plain keycode was chosen.
    Select(Arc<Keycode>),
    /// A keycode number: `advance` for a choice, not set while the wrapper
    /// alone is being set up.
    Raw { code: i64, advance: bool },
    /// The modifiers of a mod mask changed, for an owner that takes them.
    ModMask(i64),
    /// The search box starts over.
    ResetSearch,
    /// The popover is done.
    Confirm,
}

/// The wrapper mode, the layer of LT and LM, and the buffered pick.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Workflow {
    pub mode: Mode,
    pub layer: i64,
    pending: Option<Pending>,
}

fn layer_of(table: &KeycodeTable, code: i64) -> i64 {
    if table.is_lt_keycode(code) {
        extract_lt_layer(code)
    } else if table.is_lm_keycode(code) {
        table.extract_lm_layer(code)
    } else {
        0
    }
}

impl Workflow {
    pub fn new(table: &KeycodeTable, code: i64, mask_only: bool) -> Self {
        Self { mode: Mode::detect(table, code, mask_only), layer: layer_of(table, code), pending: None }
    }

    pub fn has_pending(&self) -> bool {
        self.pending.is_some()
    }

    /// The modifiers of the current mode.
    pub fn mod_mask(&self, table: &KeycodeTable, code: i64) -> i64 {
        match self.mode {
            Mode::LayerMod => table.extract_lm_mod(code),
            Mode::ModMask | Mode::ModTap => extract_mod_mask(code),
            _ => 0,
        }
    }

    /// The layer sidebar shows another layer's keycode.
    pub fn show_layer(&mut self, table: &KeycodeTable, code: i64, mask_only: bool) -> Vec<Effect> {
        *self = Self::new(table, code, mask_only);
        vec![Effect::ResetSearch]
    }

    /// The modifier strip changed. `takes_mod_mask`: the owner applies a mod
    /// mask itself.
    pub fn set_modifiers(
        &mut self,
        table: &KeycodeTable,
        code: i64,
        mask: i64,
        takes_mod_mask: bool,
    ) -> Vec<Effect> {
        let basic = extract_basic_key(code);
        let raw = |code| Effect::Raw { code, advance: false };
        vec![match self.mode {
            Mode::LayerMod => raw(table.build_lm_keycode(self.layer, mask)),
            Mode::ModTap => raw(table.build_mod_tap_keycode(mask, basic)),
            _ if takes_mod_mask => Effect::ModMask(mask),
            _ => raw(build_mod_mask_keycode(mask, basic)),
        }]
    }

    fn wrap(&self, table: &KeycodeTable, code: i64, keycode: &Arc<Keycode>) -> Pending {
        let picked = table.deserialize(&keycode.qmk_id);
        match self.mode {
            Mode::LayerTap => Pending::Raw(table.build_lt_keycode(self.layer, picked)),
            Mode::ShiftTap => Pending::Raw(table.build_sht_keycode(picked)),
            Mode::LayerMod => Pending::Raw(table.build_lm_keycode(self.layer, picked)),
            Mode::ModTap => Pending::Raw(table.build_mod_tap_keycode(self.mod_mask(table, code), picked)),
            Mode::ModMask => Pending::Raw(build_mod_mask_keycode(self.mod_mask(table, code), picked)),
            Mode::None => Pending::Keycode(Arc::clone(keycode)),
        }
    }

    fn apply(action: Pending) -> Effect {
        match action {
            Pending::Keycode(keycode) => Effect::Select(keycode),
            Pending::Raw(code) => Effect::Raw { code, advance: true },
        }
    }

    /// A search result was picked. Without quick select it waits for Enter;
    /// `close` closes the popover once it is applied.
    pub fn pick(
        &mut self,
        table: &KeycodeTable,
        code: i64,
        keycode: &Arc<Keycode>,
        quick_select: bool,
        close: bool,
        blocked: bool,
    ) -> Vec<Effect> {
        let action = self.wrap(table, code, keycode);
        if !quick_select {
            self.pending = Some(action);
            return Vec::new();
        }
        if blocked {
            return Vec::new();
        }
        let mut effects = vec![Self::apply(action)];
        effects.extend(close.then_some(Effect::Confirm));
        effects
    }

    /// Enter, or the close hint: applies a waiting pick.
    pub fn confirm(&mut self, close: bool, blocked: bool) -> Vec<Effect> {
        let mut effects = Vec::new();
        if let Some(action) = &self.pending {
            if blocked {
                return effects;
            }
            effects.push(Self::apply(action.clone()));
        }
        effects.extend(close.then_some(Effect::Confirm));
        effects
    }

    /// The layer of LT or LM changed.
    pub fn set_layer(&mut self, table: &KeycodeTable, code: i64, layer: i64) -> Vec<Effect> {
        let mods = self.mod_mask(table, code);
        self.layer = layer;
        let raw = |code| vec![Effect::Raw { code, advance: false }];
        match self.mode {
            Mode::LayerTap => raw(table.build_lt_keycode(layer, extract_basic_key(code))),
            Mode::LayerMod => raw(table.build_lm_keycode(layer, mods)),
            _ => Vec::new(),
        }
    }

    /// A mode button was pressed; pressing the active one turns it off.
    pub fn set_mode(&mut self, table: &KeycodeTable, code: i64, mode: Mode) -> Vec<Effect> {
        let target = if mode == self.mode { Mode::None } else { mode };
        // An LM key holds modifiers where the basic key is.
        let basic = if self.mode == Mode::LayerMod { 0 } else { extract_basic_key(code) };
        let kept = if matches!(self.mode, Mode::ModMask | Mode::ModTap) { extract_mod_mask(code) } else { 0 };
        let rebuilt = match target {
            Mode::None => (basic != code).then_some(basic),
            Mode::LayerTap => Some(table.build_lt_keycode(self.layer, basic)),
            Mode::ShiftTap => Some(table.build_sht_keycode(basic)),
            Mode::LayerMod => Some(table.build_lm_keycode(self.layer, 0)),
            Mode::ModTap => Some(table.build_mod_tap_keycode(kept, basic)),
            Mode::ModMask => Some(build_mod_mask_keycode(kept, basic)),
        };
        let mut effects: Vec<Effect> =
            rebuilt.map(|code| Effect::Raw { code, advance: false }).into_iter().collect();
        if self.mode == Mode::LayerMod && target != Mode::LayerMod {
            effects.push(Effect::ResetSearch);
        }
        self.mode = target;
        effects
    }
}

/// The search box's text when the popover opens on `code`.
pub fn initial_query(
    table: &KeycodeTable,
    code: i64,
    mask_only: bool,
    mod_mask: i64,
    basic_key_only: bool,
) -> String {
    if mod_mask > 0 || basic_key_only {
        return match extract_basic_key(code) {
            0 => String::new(),
            basic => strip_prefix(&table.serialize(basic)).to_owned(),
        };
    }
    let name = table.serialize(code);
    let inner = || table.find_inner_keycode(&name).map(|kc| strip_prefix(&kc.qmk_id).to_owned());
    // An LM key without modifiers has no inner keycode to show.
    if mask_only && table.is_lm_keycode(code) {
        return inner().unwrap_or_default();
    }
    if table.is_mask(&name) {
        if mask_only {
            return inner().unwrap_or_else(|| strip_prefix(&name).to_owned());
        }
        return name[..name.find('(').unwrap_or(name.len())].to_owned();
    }
    strip_prefix(&name).to_owned()
}

/// The part of a keycode the Code tab edits.
#[derive(Clone, Copy, Debug)]
pub struct CodeField {
    current: i64,
    /// The bits of `current` the input holds.
    mask: i64,
    pub digits: usize,
}

/// What the Code tab shows for its input.
#[derive(Clone, Debug, PartialEq)]
pub struct CodeState {
    /// The keycode the input stands for.
    pub code: Option<i64>,
    /// Its name, unless no keycode names it.
    pub name: Option<String>,
    /// The owner cannot hold this value.
    pub refused: bool,
    /// The value is new and no keycode names it.
    pub unnamed: bool,
    pub can_apply: bool,
}

fn hex(code: i64, digits: usize) -> String {
    let sign = if code < 0 { "-" } else { "" };
    format!("{sign}{:0>digits$X}", code.unsigned_abs())
}

impl CodeField {
    pub fn new(table: &KeycodeTable, current: i64, mask_only: bool) -> Self {
        let mask = if mask_only && table.is_lm_keycode(current) {
            table.resolve("QMK_LM_MASK").unwrap_or(0x1f)
        } else if mask_only {
            0x00ff
        } else {
            0xffff
        };
        Self { current, mask, digits: if mask_only { 2 } else { 4 } }
    }

    /// The input's text for the current keycode.
    pub fn initial(&self) -> String {
        let shown = if self.mask == 0xffff { self.current } else { self.current & self.mask };
        hex(shown, self.digits)
    }

    pub fn max(&self) -> i64 {
        self.mask
    }

    /// `0x00–0xFF`.
    pub fn range(&self) -> String {
        format!("0x{}\u{2013}0x{}", hex(0, self.digits), hex(self.max(), self.digits))
    }

    fn parse(&self, input: &str) -> Option<i64> {
        let input = input.trim();
        let hex_digits = !input.is_empty() && input.bytes().all(|b| b.is_ascii_hexdigit());
        (hex_digits && input.len() <= self.digits).then(|| i64::from_str_radix(input, 16).ok())?
    }

    pub fn state(
        &self,
        table: &KeycodeTable,
        input: &str,
        allowed: Option<&dyn Fn(i64) -> bool>,
    ) -> CodeState {
        let code = self.parse(input).filter(|value| *value <= self.max()).map(|value| match self.mask {
            0xffff => value,
            0x00ff => (self.current & 0xff00) | value,
            bits => (self.current & !bits) | (value & bits),
        });
        let serialized = code.map(|code| table.serialize(code));
        let refused = code.is_some_and(|code| allowed.is_some_and(|allowed| !allowed(code)));
        // `serialize` writes a value no keycode names in hexadecimal.
        let unnamed_value = serialized.as_deref().is_some_and(|name| name.starts_with("0x"));
        let changed = code.is_some_and(|code| code != self.current);
        CodeState {
            code,
            name: serialized.filter(|_| !unnamed_value),
            refused,
            unnamed: unnamed_value && changed,
            can_apply: changed && !refused,
        }
    }
}
