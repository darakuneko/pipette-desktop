// SPDX-License-Identifier: GPL-2.0-or-later
//! The Any keycode expression evaluator, such as `LT(1, KC_A)` or
//! `MOD_LCTL | MOD_LSFT`.
//!
//! Arithmetic follows JavaScript: values are doubles, the bit operators work
//! on their low 32 bits.

use crate::protocol::{Numbers, numbers};
use crate::table::KeycodeTable;

/// Parentheses and signs can be nested this deep; deeper input is refused
/// instead of overflowing the stack.
const MAX_DEPTH: u32 = 256;

const MOD_NAMES: [&str; 10] = [
    "MOD_LCTL", "MOD_LSFT", "MOD_LALT", "MOD_LGUI", "MOD_RCTL", "MOD_RSFT", "MOD_RALT", "MOD_RGUI",
    "MOD_MEH", "MOD_HYPR",
];

enum Function {
    /// The modifier bits of the named constants around a keycode.
    Wrap(&'static [&'static str]),
    /// Mod-tap with the named modifiers.
    ModTap(&'static [&'static str]),
    /// The named base with its argument in the low byte.
    Byte(&'static str),
    /// `LT(layer, kc)`.
    LayerTap,
    /// `LT0(kc)` to `LT15(kc)`.
    LayerTapOf(i32),
    /// `LM(layer, mod)`.
    LayerMod,
    /// `LM0(mod)` to `LM15(mod)`.
    LayerModOf(i32),
    To,
    /// `MT(mod, kc)`.
    ModTapOf,
}

/// The layer of `LT0` to `LT15` and `LM0` to `LM15`.
fn layer_suffix(name: &str, prefix: &str) -> Option<i32> {
    let digits = name.strip_prefix(prefix)?;
    (0..16).find(|x| x.to_string() == digits)
}

fn function(name: &str) -> Option<Function> {
    use Function::{Byte, LayerMod, LayerTap, ModTap, ModTapOf, To, Wrap};
    Some(match name {
        "LCTL" | "C" => Wrap(&["QK_LCTL"]),
        "LSFT" | "S" => Wrap(&["QK_LSFT"]),
        "LALT" | "LOPT" | "A" => Wrap(&["QK_LALT"]),
        "LGUI" | "LCMD" | "LWIN" | "G" => Wrap(&["QK_LGUI"]),
        "RCTL" => Wrap(&["QK_RCTL"]),
        "RSFT" => Wrap(&["QK_RSFT"]),
        "RALT" | "ALGR" | "ROPT" => Wrap(&["QK_RALT"]),
        "RGUI" | "RCMD" | "RWIN" => Wrap(&["QK_RGUI"]),
        "C_S" => Wrap(&["QK_LCTL", "QK_LSFT"]),
        "HYPR" => Wrap(&["QK_LCTL", "QK_LSFT", "QK_LALT", "QK_LGUI"]),
        "MEH" => Wrap(&["QK_LCTL", "QK_LSFT", "QK_LALT"]),
        "LCAG" => Wrap(&["QK_LCTL", "QK_LALT", "QK_LGUI"]),
        "SGUI" | "SCMD" | "SWIN" | "LSG" => Wrap(&["QK_LGUI", "QK_LSFT"]),
        "LCA" => Wrap(&["QK_LCTL", "QK_LALT"]),
        "LSA" => Wrap(&["QK_LSFT", "QK_LALT"]),
        "LAG" => Wrap(&["QK_LALT", "QK_LGUI"]),
        "LCSG" => Wrap(&["QK_LCTL", "QK_LSFT", "QK_LGUI"]),
        "LSAG" => Wrap(&["QK_LSFT", "QK_LALT", "QK_LGUI"]),
        "RSA" | "SAGR" => Wrap(&["QK_RSFT", "QK_RALT"]),
        "RCS" => Wrap(&["QK_RCTL", "QK_RSFT"]),
        "RCA" => Wrap(&["QK_RCTL", "QK_RALT"]),
        "LCG" => Wrap(&["QK_LCTL", "QK_LGUI"]),
        "RCG" => Wrap(&["QK_RCTL", "QK_RGUI"]),
        "RSG" => Wrap(&["QK_RSFT", "QK_RGUI"]),
        "RAG" => Wrap(&["QK_RALT", "QK_RGUI"]),
        "RMEH" => Wrap(&["QK_RCTL", "QK_RSFT", "QK_RALT"]),
        "RCSG" => Wrap(&["QK_RCTL", "QK_RSFT", "QK_RGUI"]),
        "RCAG" => Wrap(&["QK_RCTL", "QK_RALT", "QK_RGUI"]),
        "RSAG" => Wrap(&["QK_RSFT", "QK_RALT", "QK_RGUI"]),
        "RHYPR" => Wrap(&["QK_RCTL", "QK_RSFT", "QK_RALT", "QK_RGUI"]),
        "LT" => LayerTap,
        "TO" => To,
        "MO" => Byte("QK_MOMENTARY"),
        "DF" => Byte("QK_DEF_LAYER"),
        "TG" => Byte("QK_TOGGLE_LAYER"),
        "OSL" => Byte("QK_ONE_SHOT_LAYER"),
        "LM" => LayerMod,
        "OSM" => Byte("QK_ONE_SHOT_MOD"),
        "TT" => Byte("QK_LAYER_TAP_TOGGLE"),
        "MT" => ModTapOf,
        "TD" => Byte("QK_TAP_DANCE"),
        "SH_T" => Byte("SH_T(kc)"),
        "LCTL_T" | "CTL_T" => ModTap(&["MOD_LCTL"]),
        "RCTL_T" => ModTap(&["MOD_RCTL"]),
        "LSFT_T" | "SFT_T" => ModTap(&["MOD_LSFT"]),
        "RSFT_T" => ModTap(&["MOD_RSFT"]),
        "LALT_T" | "LOPT_T" | "ALT_T" | "OPT_T" => ModTap(&["MOD_LALT"]),
        "RALT_T" | "ROPT_T" | "ALGR_T" => ModTap(&["MOD_RALT"]),
        "LGUI_T" | "LCMD_T" | "LWIN_T" | "GUI_T" | "CMD_T" | "WIN_T" => ModTap(&["MOD_LGUI"]),
        "RGUI_T" | "RCMD_T" | "RWIN_T" => ModTap(&["MOD_RGUI"]),
        "C_S_T" => ModTap(&["MOD_LCTL", "MOD_LSFT"]),
        "MEH_T" => ModTap(&["MOD_LCTL", "MOD_LSFT", "MOD_LALT"]),
        "LCAG_T" => ModTap(&["MOD_LCTL", "MOD_LALT", "MOD_LGUI"]),
        "RCAG_T" => ModTap(&["MOD_RCTL", "MOD_RALT", "MOD_RGUI"]),
        "HYPR_T" | "ALL_T" => ModTap(&["MOD_LCTL", "MOD_LSFT", "MOD_LALT", "MOD_LGUI"]),
        "SGUI_T" | "SCMD_T" | "SWIN_T" | "LSG_T" => ModTap(&["MOD_LGUI", "MOD_LSFT"]),
        "LCA_T" => ModTap(&["MOD_LCTL", "MOD_LALT"]),
        "LSA_T" => ModTap(&["MOD_LSFT", "MOD_LALT"]),
        "LAG_T" => ModTap(&["MOD_LALT", "MOD_LGUI"]),
        "RSA_T" | "SAGR_T" => ModTap(&["MOD_RSFT", "MOD_RALT"]),
        "RCS_T" => ModTap(&["MOD_RCTL", "MOD_RSFT"]),
        "LCG_T" => ModTap(&["MOD_LCTL", "MOD_LGUI"]),
        "LCSG_T" => ModTap(&["MOD_LCTL", "MOD_LSFT", "MOD_LGUI"]),
        "LSAG_T" => ModTap(&["MOD_LSFT", "MOD_LALT", "MOD_LGUI"]),
        "RCA_T" => ModTap(&["MOD_RCTL", "MOD_RALT"]),
        "RCG_T" => ModTap(&["MOD_RCTL", "MOD_RGUI"]),
        "RSG_T" => ModTap(&["MOD_RSFT", "MOD_RGUI"]),
        "RAG_T" => ModTap(&["MOD_RALT", "MOD_RGUI"]),
        "RCSG_T" => ModTap(&["MOD_RCTL", "MOD_RSFT", "MOD_RGUI"]),
        "RSAG_T" => ModTap(&["MOD_RSFT", "MOD_RALT", "MOD_RGUI"]),
        "RMEH_T" => ModTap(&["MOD_RCTL", "MOD_RSFT", "MOD_RALT"]),
        "RALL_T" => ModTap(&["MOD_RCTL", "MOD_RSFT", "MOD_RALT", "MOD_RGUI"]),
        _ => {
            return layer_suffix(name, "LT")
                .map(Function::LayerTapOf)
                .or_else(|| layer_suffix(name, "LM").map(Function::LayerModOf));
        }
    })
}

/// JavaScript's ToInt32.
fn to_int32(value: f64) -> i32 {
    if !value.is_finite() {
        return 0;
    }
    value.trunc().rem_euclid(4_294_967_296.0) as u32 as i32
}

impl Function {
    /// `b` is 0 for a two-argument function called with one.
    fn call(&self, numbers: &Numbers, protocol: i32, a: f64, b: f64) -> i32 {
        let code = |name: &str| numbers.code(name) as i32;
        let any = |names: &[&str]| names.iter().fold(0, |bits, name| bits | code(name));
        let (a, b) = (to_int32(a), to_int32(b));
        let layer_tap = |layer: i32, kc: i32| code("QK_LAYER_TAP") | ((layer & 0x0f) << 8) | (kc & 0xff);
        let layer_mod = |layer: i32, mods: i32| {
            code("QK_LAYER_MOD") | ((layer & 0x0f) << numbers.lm_shift) | (mods & numbers.lm_mask as i32)
        };
        let mod_tap = |mods: i32, kc: i32| code("QK_MOD_TAP") | ((mods & 0x1f) << 8) | (kc & 0xff);
        match self {
            Function::Wrap(names) => any(names) | a,
            Function::ModTap(names) => mod_tap(any(names), a),
            Function::Byte(base) => code(base) | (a & 0xff),
            Function::LayerTap => layer_tap(a, b),
            Function::LayerTapOf(layer) => layer_tap(*layer, a),
            Function::LayerMod => layer_mod(a, b),
            Function::LayerModOf(layer) => layer_mod(*layer, a),
            // Protocol 5 firmware keeps an "on press" bit above the layer.
            Function::To if protocol == 6 => code("QK_TO") | (a & 0x1f),
            Function::To => code("QK_TO") | (code("ON_PRESS") << 4) | (a & 0xff),
            Function::ModTapOf => mod_tap(a, b),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Token<'a> {
    /// A name followed by `(`.
    Call(&'a str),
    Number(&'a str),
    Name(&'a str),
    Operator(&'a str),
}

/// The characters JavaScript counts as white space.
fn is_space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}'
    )
}

/// Byte length of the leading characters that pass `test`.
fn leading(text: &str, test: impl Fn(char) -> bool) -> usize {
    text.find(|c| !test(c)).unwrap_or(text.len())
}

/// `None` when the text has a character that starts no token.
fn tokenize(text: &str) -> Option<Vec<Token<'_>>> {
    let mut tokens = Vec::new();
    let mut rest = text.trim_start_matches(is_space);
    while let Some(first) = rest.chars().next() {
        let (token, length) = if first.is_ascii_alphabetic() || first == '_' {
            let name = leading(rest, |c| c.is_ascii_alphanumeric() || c == '_');
            let (name, after) = rest.split_at(name);
            let spaces = leading(after, is_space);
            if after[spaces..].starts_with('(') {
                (Token::Call(name), name.len() + spaces + 1)
            } else {
                (Token::Name(name), name.len())
            }
        } else if first.is_ascii_digit() {
            let hex_digits = rest
                .strip_prefix("0x")
                .or_else(|| rest.strip_prefix("0X"))
                .map_or(0, |digits| leading(digits, |c| c.is_ascii_hexdigit()));
            let length = if hex_digits > 0 { 2 + hex_digits } else { leading(rest, |c| c.is_ascii_digit()) };
            (Token::Number(&rest[..length]), length)
        } else if rest.starts_with("<<") || rest.starts_with(">>") {
            (Token::Operator(&rest[..2]), 2)
        } else if ",|&^+-()".contains(first) {
            (Token::Operator(&rest[..1]), 1)
        } else {
            return None;
        };
        tokens.push(token);
        rest = rest[length..].trim_start_matches(is_space);
    }
    Some(tokens)
}

fn number(text: &str) -> f64 {
    match text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        Some(digits) => digits
            .chars()
            .filter_map(|c| c.to_digit(16))
            .fold(0.0, |value, digit| value * 16.0 + f64::from(digit)),
        None => text.parse().unwrap_or(f64::NAN),
    }
}

/// Recursive descent over the tokens; `None` is a syntax error or an unknown
/// name.
struct Parser<'a> {
    table: &'a KeycodeTable,
    tokens: Vec<Token<'a>>,
    pos: usize,
    depth: u32,
}

impl Parser<'_> {
    fn eat(&mut self, operator: &str) -> bool {
        let found = self.tokens.get(self.pos) == Some(&Token::Operator(operator));
        if found {
            self.pos += 1;
        }
        found
    }

    fn expression(&mut self) -> Option<f64> {
        let mut left = self.xor()?;
        while self.eat("|") {
            left = f64::from(to_int32(left) | to_int32(self.xor()?));
        }
        Some(left)
    }

    fn xor(&mut self) -> Option<f64> {
        let mut left = self.and()?;
        while self.eat("^") {
            left = f64::from(to_int32(left) ^ to_int32(self.and()?));
        }
        Some(left)
    }

    fn and(&mut self) -> Option<f64> {
        let mut left = self.shift()?;
        while self.eat("&") {
            left = f64::from(to_int32(left) & to_int32(self.shift()?));
        }
        Some(left)
    }

    fn shift(&mut self) -> Option<f64> {
        let mut left = self.sum()?;
        loop {
            if self.eat("<<") {
                let by = to_int32(self.sum()?) as u32;
                left = f64::from(to_int32(left).wrapping_shl(by));
            } else if self.eat(">>") {
                let by = to_int32(self.sum()?) as u32;
                left = f64::from((to_int32(left) as u32).wrapping_shr(by));
            } else {
                return Some(left);
            }
        }
    }

    fn sum(&mut self) -> Option<f64> {
        let mut left = self.unary()?;
        loop {
            if self.eat("+") {
                left += self.unary()?;
            } else if self.eat("-") {
                left -= self.unary()?;
            } else {
                return Some(left);
            }
        }
    }

    fn unary(&mut self) -> Option<f64> {
        if self.depth >= MAX_DEPTH {
            return None;
        }
        self.depth += 1;
        let value = if self.eat("-") {
            self.unary().map(|v| -v)
        } else if self.eat("+") {
            self.unary()
        } else {
            self.primary()
        };
        self.depth -= 1;
        value
    }

    fn primary(&mut self) -> Option<f64> {
        let token = *self.tokens.get(self.pos)?;
        self.pos += 1;
        match token {
            Token::Operator("(") => {
                let value = self.expression()?;
                self.eat(")").then_some(value)
            }
            Token::Operator(_) => None,
            Token::Call(name) => self.call(name),
            Token::Number(text) => Some(number(text)),
            Token::Name(name) => self.name(name),
        }
    }

    fn call(&mut self, name: &str) -> Option<f64> {
        let function = function(name)?;
        let mut args = Vec::new();
        if !self.eat(")") {
            args.push(self.expression()?);
            while self.eat(",") {
                args.push(self.expression()?);
            }
            if !self.eat(")") {
                return None;
            }
        }
        let (a, b) = match args[..] {
            [a] => (a, 0.0),
            [a, b] => (a, b),
            _ => return None,
        };
        let protocol = self.table.protocol;
        Some(f64::from(function.call(numbers(protocol), protocol, a, b)))
    }

    fn name(&self, name: &str) -> Option<f64> {
        let qmk_id =
            if MOD_NAMES.contains(&name) { name } else { self.table.core.expression_names.get(name)? };
        Some(numbers(self.table.protocol).code(qmk_id) as f64)
    }
}

impl KeycodeTable {
    /// The value of an Any keycode expression; 0 when it is not one.
    pub fn decode_any_keycode(&self, text: &str) -> i64 {
        self.evaluate(text).unwrap_or(0)
    }

    /// The value of an Any keycode expression.
    pub(crate) fn evaluate(&self, text: &str) -> Option<i64> {
        let mut parser = Parser { table: self, tokens: tokenize(text)?, pos: 0, depth: 0 };
        let value = parser.expression()?;
        (parser.pos == parser.tokens.len()).then_some(value as i64)
    }
}
