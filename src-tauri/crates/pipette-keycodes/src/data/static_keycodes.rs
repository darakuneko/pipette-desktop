// SPDX-License-Identifier: GPL-2.0-or-later
// Generated from the TypeScript keycode modules; do not edit. Regenerate with
// `npx tsx scripts/port-goldens/pipette-keycodes.ts`.

use crate::keycode::{Category, DEF, Def, TooltipValue as P};

/// Every keycode that does not depend on a keyboard. The order of those with a
/// printable character decides which key a character is found on.
pub(crate) static STATIC_KEYCODES: &[Def] = &[
    Def { qmk_id: "KC_NO", label: "", ..DEF },
    Def { qmk_id: "KC_TRNS", label: "\u{25bd}", alias: &["KC_TRANSPARENT"], ..DEF },
    Def { qmk_id: "KC_A", label: "A", printable: Some("a"), recorder_alias: &["a"], ..DEF },
    Def { qmk_id: "KC_B", label: "B", printable: Some("b"), recorder_alias: &["b"], ..DEF },
    Def { qmk_id: "KC_C", label: "C", printable: Some("c"), recorder_alias: &["c"], ..DEF },
    Def { qmk_id: "KC_D", label: "D", printable: Some("d"), recorder_alias: &["d"], ..DEF },
    Def { qmk_id: "KC_E", label: "E", printable: Some("e"), recorder_alias: &["e"], ..DEF },
    Def { qmk_id: "KC_F", label: "F", printable: Some("f"), recorder_alias: &["f"], ..DEF },
    Def { qmk_id: "KC_G", label: "G", printable: Some("g"), recorder_alias: &["g"], ..DEF },
    Def { qmk_id: "KC_H", label: "H", printable: Some("h"), recorder_alias: &["h"], ..DEF },
    Def { qmk_id: "KC_I", label: "I", printable: Some("i"), recorder_alias: &["i"], ..DEF },
    Def { qmk_id: "KC_J", label: "J", printable: Some("j"), recorder_alias: &["j"], ..DEF },
    Def { qmk_id: "KC_K", label: "K", printable: Some("k"), recorder_alias: &["k"], ..DEF },
    Def { qmk_id: "KC_L", label: "L", printable: Some("l"), recorder_alias: &["l"], ..DEF },
    Def { qmk_id: "KC_M", label: "M", printable: Some("m"), recorder_alias: &["m"], ..DEF },
    Def { qmk_id: "KC_N", label: "N", printable: Some("n"), recorder_alias: &["n"], ..DEF },
    Def { qmk_id: "KC_O", label: "O", printable: Some("o"), recorder_alias: &["o"], ..DEF },
    Def { qmk_id: "KC_P", label: "P", printable: Some("p"), recorder_alias: &["p"], ..DEF },
    Def { qmk_id: "KC_Q", label: "Q", printable: Some("q"), recorder_alias: &["q"], ..DEF },
    Def { qmk_id: "KC_R", label: "R", printable: Some("r"), recorder_alias: &["r"], ..DEF },
    Def { qmk_id: "KC_S", label: "S", printable: Some("s"), recorder_alias: &["s"], ..DEF },
    Def { qmk_id: "KC_T", label: "T", printable: Some("t"), recorder_alias: &["t"], ..DEF },
    Def { qmk_id: "KC_U", label: "U", printable: Some("u"), recorder_alias: &["u"], ..DEF },
    Def { qmk_id: "KC_V", label: "V", printable: Some("v"), recorder_alias: &["v"], ..DEF },
    Def { qmk_id: "KC_W", label: "W", printable: Some("w"), recorder_alias: &["w"], ..DEF },
    Def { qmk_id: "KC_X", label: "X", printable: Some("x"), recorder_alias: &["x"], ..DEF },
    Def { qmk_id: "KC_Y", label: "Y", printable: Some("y"), recorder_alias: &["y"], ..DEF },
    Def { qmk_id: "KC_Z", label: "Z", printable: Some("z"), recorder_alias: &["z"], ..DEF },
    Def { qmk_id: "KC_1", label: "!\n1", printable: Some("1"), recorder_alias: &["1"], ..DEF },
    Def { qmk_id: "KC_2", label: "@\n2", printable: Some("2"), recorder_alias: &["2"], ..DEF },
    Def { qmk_id: "KC_3", label: "#\n3", printable: Some("3"), recorder_alias: &["3"], ..DEF },
    Def { qmk_id: "KC_4", label: "$\n4", printable: Some("4"), recorder_alias: &["4"], ..DEF },
    Def { qmk_id: "KC_5", label: "%\n5", printable: Some("5"), recorder_alias: &["5"], ..DEF },
    Def { qmk_id: "KC_6", label: "^\n6", printable: Some("6"), recorder_alias: &["6"], ..DEF },
    Def { qmk_id: "KC_7", label: "&\n7", printable: Some("7"), recorder_alias: &["7"], ..DEF },
    Def { qmk_id: "KC_8", label: "*\n8", printable: Some("8"), recorder_alias: &["8"], ..DEF },
    Def { qmk_id: "KC_9", label: "(\n9", printable: Some("9"), recorder_alias: &["9"], ..DEF },
    Def { qmk_id: "KC_0", label: ")\n0", printable: Some("0"), recorder_alias: &["0"], ..DEF },
    Def {
        qmk_id: "KC_MINUS",
        label: "_\n-",
        c_export_id: Some("KC_MINS"),
        printable: Some("-"),
        alias: &["KC_MINS"],
        recorder_alias: &["-"],
        ..DEF
    },
    Def {
        qmk_id: "KC_EQUAL",
        label: "+\n=",
        c_export_id: Some("KC_EQL"),
        printable: Some("="),
        alias: &["KC_EQL"],
        recorder_alias: &["="],
        ..DEF
    },
    Def {
        qmk_id: "KC_LBRACKET",
        label: "{\n[",
        c_export_id: Some("KC_LBRC"),
        printable: Some("["),
        alias: &["KC_LBRC"],
        recorder_alias: &["["],
        ..DEF
    },
    Def {
        qmk_id: "KC_RBRACKET",
        label: "}\n]",
        c_export_id: Some("KC_RBRC"),
        printable: Some("]"),
        alias: &["KC_RBRC"],
        recorder_alias: &["]"],
        ..DEF
    },
    Def {
        qmk_id: "KC_BSLASH",
        label: "|\n\\",
        c_export_id: Some("KC_BSLS"),
        printable: Some("\\"),
        alias: &["KC_BSLS"],
        recorder_alias: &["\\"],
        ..DEF
    },
    Def {
        qmk_id: "KC_SCOLON",
        label: ":\n;",
        c_export_id: Some("KC_SCLN"),
        printable: Some(";"),
        alias: &["KC_SCLN"],
        recorder_alias: &[";"],
        ..DEF
    },
    Def {
        qmk_id: "KC_QUOTE",
        label: "\"\n'",
        c_export_id: Some("KC_QUOT"),
        printable: Some("'"),
        alias: &["KC_QUOT"],
        recorder_alias: &["'"],
        ..DEF
    },
    Def {
        qmk_id: "KC_GRAVE",
        label: "~\n`",
        c_export_id: Some("KC_GRV"),
        printable: Some("`"),
        alias: &["KC_GRV", "KC_ZKHK"],
        recorder_alias: &["`"],
        ..DEF
    },
    Def {
        qmk_id: "KC_COMMA",
        label: "<\n,",
        c_export_id: Some("KC_COMM"),
        printable: Some(","),
        alias: &["KC_COMM"],
        recorder_alias: &[","],
        ..DEF
    },
    Def { qmk_id: "KC_DOT", label: ">\n.", printable: Some("."), recorder_alias: &["."], ..DEF },
    Def {
        qmk_id: "KC_SLASH",
        label: "?\n/",
        c_export_id: Some("KC_SLSH"),
        printable: Some("/"),
        alias: &["KC_SLSH"],
        recorder_alias: &["/"],
        ..DEF
    },
    Def {
        qmk_id: "KC_ENTER",
        label: "Enter",
        c_export_id: Some("KC_ENT"),
        alias: &["KC_ENT"],
        recorder_alias: &["enter"],
        ..DEF
    },
    Def {
        qmk_id: "KC_SPACE",
        label: "Space",
        c_export_id: Some("KC_SPC"),
        alias: &["KC_SPC"],
        recorder_alias: &["space"],
        ..DEF
    },
    Def { qmk_id: "KC_TAB", label: "Tab", recorder_alias: &["tab"], ..DEF },
    Def {
        qmk_id: "KC_BSPACE",
        label: "Bksp",
        c_export_id: Some("KC_BSPC"),
        alias: &["KC_BSPC"],
        recorder_alias: &["backspace"],
        ..DEF
    },
    Def {
        qmk_id: "KC_ESCAPE",
        label: "Esc",
        c_export_id: Some("KC_ESC"),
        alias: &["KC_ESC"],
        recorder_alias: &["esc"],
        ..DEF
    },
    Def {
        qmk_id: "KC_LSHIFT",
        label: "LShift",
        c_export_id: Some("KC_LSFT"),
        alias: &["KC_LSFT"],
        recorder_alias: &["left shift", "shift"],
        ..DEF
    },
    Def {
        qmk_id: "KC_RSHIFT",
        label: "RShift",
        c_export_id: Some("KC_RSFT"),
        alias: &["KC_RSFT"],
        recorder_alias: &["right shift"],
        ..DEF
    },
    Def {
        qmk_id: "KC_LCTRL",
        label: "LCtrl",
        c_export_id: Some("KC_LCTL"),
        alias: &["KC_LCTL"],
        recorder_alias: &["left ctrl", "ctrl"],
        ..DEF
    },
    Def {
        qmk_id: "KC_RCTRL",
        label: "RCtrl",
        c_export_id: Some("KC_RCTL"),
        alias: &["KC_RCTL"],
        recorder_alias: &["right ctrl"],
        ..DEF
    },
    Def { qmk_id: "KC_LALT", label: "LAlt", alias: &["KC_LOPT"], recorder_alias: &["alt"], ..DEF },
    Def { qmk_id: "KC_RALT", label: "RAlt", alias: &["KC_ALGR", "KC_ROPT"], ..DEF },
    Def {
        qmk_id: "KC_LGUI",
        label: "LGui",
        alias: &["KC_LCMD", "KC_LWIN"],
        recorder_alias: &["left windows", "windows"],
        ..DEF
    },
    Def {
        qmk_id: "KC_RGUI",
        label: "RGui",
        alias: &["KC_RCMD", "KC_RWIN"],
        recorder_alias: &["right windows"],
        ..DEF
    },
    Def {
        qmk_id: "KC_APPLICATION",
        label: "Menu",
        c_export_id: Some("KC_APP"),
        alias: &["KC_APP"],
        recorder_alias: &["menu", "left menu", "right menu"],
        ..DEF
    },
    Def { qmk_id: "KC_UP", label: "Up", recorder_alias: &["up"], ..DEF },
    Def { qmk_id: "KC_DOWN", label: "Down", recorder_alias: &["down"], ..DEF },
    Def { qmk_id: "KC_LEFT", label: "Left", recorder_alias: &["left"], ..DEF },
    Def {
        qmk_id: "KC_RIGHT",
        label: "Right",
        c_export_id: Some("KC_RGHT"),
        alias: &["KC_RGHT"],
        recorder_alias: &["right"],
        ..DEF
    },
    Def { qmk_id: "KC_HOME", label: "Home", recorder_alias: &["home"], ..DEF },
    Def { qmk_id: "KC_END", label: "End", recorder_alias: &["end"], ..DEF },
    Def { qmk_id: "KC_PGUP", label: "Page\nUp", recorder_alias: &["page up"], ..DEF },
    Def {
        qmk_id: "KC_PGDOWN",
        label: "Page\nDown",
        c_export_id: Some("KC_PGDN"),
        alias: &["KC_PGDN"],
        recorder_alias: &["page down"],
        ..DEF
    },
    Def {
        qmk_id: "KC_INSERT",
        label: "Insert",
        c_export_id: Some("KC_INS"),
        alias: &["KC_INS"],
        recorder_alias: &["insert"],
        ..DEF
    },
    Def {
        qmk_id: "KC_DELETE",
        label: "Del",
        c_export_id: Some("KC_DEL"),
        alias: &["KC_DEL"],
        recorder_alias: &["delete"],
        ..DEF
    },
    Def { qmk_id: "KC_F1", label: "F1", recorder_alias: &["f1"], ..DEF },
    Def { qmk_id: "KC_F2", label: "F2", recorder_alias: &["f2"], ..DEF },
    Def { qmk_id: "KC_F3", label: "F3", recorder_alias: &["f3"], ..DEF },
    Def { qmk_id: "KC_F4", label: "F4", recorder_alias: &["f4"], ..DEF },
    Def { qmk_id: "KC_F5", label: "F5", recorder_alias: &["f5"], ..DEF },
    Def { qmk_id: "KC_F6", label: "F6", recorder_alias: &["f6"], ..DEF },
    Def { qmk_id: "KC_F7", label: "F7", recorder_alias: &["f7"], ..DEF },
    Def { qmk_id: "KC_F8", label: "F8", recorder_alias: &["f8"], ..DEF },
    Def { qmk_id: "KC_F9", label: "F9", recorder_alias: &["f9"], ..DEF },
    Def { qmk_id: "KC_F10", label: "F10", recorder_alias: &["f10"], ..DEF },
    Def { qmk_id: "KC_F11", label: "F11", recorder_alias: &["f11"], ..DEF },
    Def { qmk_id: "KC_F12", label: "F12", recorder_alias: &["f12"], ..DEF },
    Def {
        qmk_id: "KC_CAPSLOCK",
        label: "Caps\nLock",
        c_export_id: Some("KC_CAPS"),
        alias: &["KC_CLCK", "KC_CAPS"],
        recorder_alias: &["caps lock"],
        ..DEF
    },
    Def {
        qmk_id: "KC_NUMLOCK",
        label: "Num\nLock",
        c_export_id: Some("KC_NUM"),
        alias: &["KC_NLCK"],
        recorder_alias: &["num lock"],
        ..DEF
    },
    Def {
        qmk_id: "KC_SCROLLLOCK",
        label: "Scroll\nLock",
        c_export_id: Some("KC_SCRL"),
        alias: &["KC_SLCK", "KC_BRMD"],
        recorder_alias: &["scroll lock"],
        ..DEF
    },
    Def { qmk_id: "KC_KP_1", label: "1", c_export_id: Some("KC_P1"), alias: &["KC_P1"], ..DEF },
    Def { qmk_id: "KC_KP_2", label: "2", c_export_id: Some("KC_P2"), alias: &["KC_P2"], ..DEF },
    Def { qmk_id: "KC_KP_3", label: "3", c_export_id: Some("KC_P3"), alias: &["KC_P3"], ..DEF },
    Def { qmk_id: "KC_KP_4", label: "4", c_export_id: Some("KC_P4"), alias: &["KC_P4"], ..DEF },
    Def { qmk_id: "KC_KP_5", label: "5", c_export_id: Some("KC_P5"), alias: &["KC_P5"], ..DEF },
    Def { qmk_id: "KC_KP_6", label: "6", c_export_id: Some("KC_P6"), alias: &["KC_P6"], ..DEF },
    Def { qmk_id: "KC_KP_7", label: "7", c_export_id: Some("KC_P7"), alias: &["KC_P7"], ..DEF },
    Def { qmk_id: "KC_KP_8", label: "8", c_export_id: Some("KC_P8"), alias: &["KC_P8"], ..DEF },
    Def { qmk_id: "KC_KP_9", label: "9", c_export_id: Some("KC_P9"), alias: &["KC_P9"], ..DEF },
    Def { qmk_id: "KC_KP_0", label: "0", c_export_id: Some("KC_P0"), alias: &["KC_P0"], ..DEF },
    Def { qmk_id: "KC_KP_DOT", label: ".", c_export_id: Some("KC_PDOT"), alias: &["KC_PDOT"], ..DEF },
    Def { qmk_id: "KC_KP_PLUS", label: "+", c_export_id: Some("KC_PPLS"), alias: &["KC_PPLS"], ..DEF },
    Def { qmk_id: "KC_KP_MINUS", label: "-", c_export_id: Some("KC_PMNS"), alias: &["KC_PMNS"], ..DEF },
    Def { qmk_id: "KC_KP_ASTERISK", label: "*", c_export_id: Some("KC_PAST"), alias: &["KC_PAST"], ..DEF },
    Def { qmk_id: "KC_KP_SLASH", label: "/", c_export_id: Some("KC_PSLS"), alias: &["KC_PSLS"], ..DEF },
    Def { qmk_id: "KC_KP_EQUAL", label: "=", c_export_id: Some("KC_PEQL"), alias: &["KC_PEQL"], ..DEF },
    Def { qmk_id: "KC_KP_COMMA", label: ",", c_export_id: Some("KC_PCMM"), alias: &["KC_PCMM"], ..DEF },
    Def {
        qmk_id: "KC_KP_ENTER",
        label: "Num\nEnter",
        c_export_id: Some("KC_PENT"),
        alias: &["KC_PENT"],
        ..DEF
    },
    Def {
        qmk_id: "KC_PSCREEN",
        label: "Print\nScreen",
        c_export_id: Some("KC_PSCR"),
        alias: &["KC_PSCR"],
        ..DEF
    },
    Def {
        qmk_id: "KC_PAUSE",
        label: "Pause",
        c_export_id: Some("KC_PAUS"),
        alias: &["KC_PAUS", "KC_BRK", "KC_BRMU"],
        recorder_alias: &["pause", "break"],
        ..DEF
    },
    Def { qmk_id: "KC_TILD", label: "~", ..DEF },
    Def { qmk_id: "KC_EXLM", label: "!", ..DEF },
    Def { qmk_id: "KC_AT", label: "@", ..DEF },
    Def { qmk_id: "KC_HASH", label: "#", ..DEF },
    Def { qmk_id: "KC_DLR", label: "$", ..DEF },
    Def { qmk_id: "KC_PERC", label: "%", ..DEF },
    Def { qmk_id: "KC_CIRC", label: "^", ..DEF },
    Def { qmk_id: "KC_AMPR", label: "&", ..DEF },
    Def { qmk_id: "KC_ASTR", label: "*", ..DEF },
    Def { qmk_id: "KC_LPRN", label: "(", ..DEF },
    Def { qmk_id: "KC_RPRN", label: ")", ..DEF },
    Def { qmk_id: "KC_UNDS", label: "_", ..DEF },
    Def { qmk_id: "KC_PLUS", label: "+", ..DEF },
    Def { qmk_id: "KC_LCBR", label: "{", ..DEF },
    Def { qmk_id: "KC_RCBR", label: "}", ..DEF },
    Def { qmk_id: "KC_LT", label: "<", ..DEF },
    Def { qmk_id: "KC_GT", label: ">", ..DEF },
    Def { qmk_id: "KC_COLN", label: ":", ..DEF },
    Def { qmk_id: "KC_PIPE", label: "|", ..DEF },
    Def { qmk_id: "KC_QUES", label: "?", ..DEF },
    Def { qmk_id: "KC_DQUO", label: "\"", ..DEF },
    Def {
        qmk_id: "KC_NONUS_HASH",
        label: "~\n#",
        c_export_id: Some("KC_NUHS"),
        tooltip: Some("Non-US # and ~"),
        tooltip_key: Some("keycodeTooltip.KC_NONUS_HASH"),
        alias: &["KC_NUHS"],
        ..DEF
    },
    Def {
        qmk_id: "KC_NONUS_BSLASH",
        label: "|\n\\",
        c_export_id: Some("KC_NUBS"),
        tooltip: Some("Non-US \\ and |"),
        tooltip_key: Some("keycodeTooltip.KC_NONUS_BSLASH"),
        alias: &["KC_NUBS"],
        ..DEF
    },
    Def {
        qmk_id: "KC_RO",
        label: "_\n\\",
        c_export_id: Some("KC_INT1"),
        tooltip: Some("JIS \\ and _"),
        tooltip_key: Some("keycodeTooltip.KC_RO"),
        alias: &["KC_INT1"],
        ..DEF
    },
    Def {
        qmk_id: "KC_KANA",
        label: "\u{30ab}\u{30bf}\u{30ab}\u{30ca}\n\u{3072}\u{3089}\u{304c}\u{306a}",
        c_export_id: Some("KC_INT2"),
        tooltip: Some("JIS Katakana/Hiragana"),
        tooltip_key: Some("keycodeTooltip.KC_KANA"),
        alias: &["KC_INT2"],
        ..DEF
    },
    Def { qmk_id: "KC_JYEN", label: "|\n\u{a5}", c_export_id: Some("KC_INT3"), alias: &["KC_INT3"], ..DEF },
    Def {
        qmk_id: "KC_HENK",
        label: "\u{5909}\u{63db}",
        c_export_id: Some("KC_INT4"),
        tooltip: Some("JIS Henkan"),
        tooltip_key: Some("keycodeTooltip.KC_HENK"),
        alias: &["KC_INT4"],
        ..DEF
    },
    Def {
        qmk_id: "KC_MHEN",
        label: "\u{7121}\u{5909}\u{63db}",
        c_export_id: Some("KC_INT5"),
        tooltip: Some("JIS Muhenkan"),
        tooltip_key: Some("keycodeTooltip.KC_MHEN"),
        alias: &["KC_INT5"],
        ..DEF
    },
    Def {
        qmk_id: "KC_INT1",
        label: "INT1",
        tooltip: Some("International 1"),
        tooltip_key: Some("keycodeTooltip.KC_INT1"),
        ..DEF
    },
    Def {
        qmk_id: "KC_INT2",
        label: "INT2",
        tooltip: Some("International 2"),
        tooltip_key: Some("keycodeTooltip.KC_INT2"),
        ..DEF
    },
    Def {
        qmk_id: "KC_INT3",
        label: "INT3",
        tooltip: Some("International 3"),
        tooltip_key: Some("keycodeTooltip.KC_INT3"),
        ..DEF
    },
    Def {
        qmk_id: "KC_INT4",
        label: "INT4",
        tooltip: Some("International 4"),
        tooltip_key: Some("keycodeTooltip.KC_INT4"),
        ..DEF
    },
    Def {
        qmk_id: "KC_INT5",
        label: "INT5",
        tooltip: Some("International 5"),
        tooltip_key: Some("keycodeTooltip.KC_INT5"),
        ..DEF
    },
    Def {
        qmk_id: "KC_LANG1",
        label: "LANG1",
        c_export_id: Some("KC_LNG1"),
        tooltip: Some("Language 1"),
        tooltip_key: Some("keycodeTooltip.KC_LANG1"),
        alias: &["KC_LNG1", "KC_HAEN"],
        ..DEF
    },
    Def {
        qmk_id: "KC_LANG2",
        label: "LANG2",
        c_export_id: Some("KC_LNG2"),
        tooltip: Some("Language 2"),
        tooltip_key: Some("keycodeTooltip.KC_LANG2"),
        alias: &["KC_LNG2", "KC_HANJ"],
        ..DEF
    },
    Def {
        qmk_id: "KC_LANG3",
        label: "LANG3",
        c_export_id: Some("KC_LNG3"),
        tooltip: Some("Language 3"),
        tooltip_key: Some("keycodeTooltip.KC_LANG3"),
        alias: &["KC_LNG3"],
        ..DEF
    },
    Def {
        qmk_id: "KC_LANG4",
        label: "LANG4",
        c_export_id: Some("KC_LNG4"),
        tooltip: Some("Language 4"),
        tooltip_key: Some("keycodeTooltip.KC_LANG4"),
        alias: &["KC_LNG4"],
        ..DEF
    },
    Def {
        qmk_id: "KC_LANG5",
        label: "LANG5",
        c_export_id: Some("KC_LNG5"),
        tooltip: Some("Language 5"),
        tooltip_key: Some("keycodeTooltip.KC_LANG5"),
        alias: &["KC_LNG5"],
        ..DEF
    },
    Def {
        qmk_id: "QK_BOOT",
        label: "Boot-\nloader",
        tooltip: Some("Put the keyboard into bootloader mode for flashing"),
        tooltip_key: Some("keycodeTooltip.QK_BOOT"),
        alias: &["RESET"],
        ..DEF
    },
    Def {
        qmk_id: "QK_REBOOT",
        label: "Reboot",
        c_export_id: Some("QK_RBT"),
        tooltip: Some("Reboots the keyboard. Does not load the bootloader"),
        tooltip_key: Some("keycodeTooltip.QK_REBOOT"),
        ..DEF
    },
    Def {
        qmk_id: "QK_CLEAR_EEPROM",
        label: "Clear\nEEPROM",
        tooltip: Some("Reinitializes the keyboard's EEPROM (persistent memory)"),
        tooltip_key: Some("keycodeTooltip.QK_CLEAR_EEPROM"),
        alias: &["EE_CLR"],
        ..DEF
    },
    Def {
        qmk_id: "OSM(MOD_LSFT)",
        label: "OSM\nLSft",
        tooltip: Some("Enable Left Shift for one keypress"),
        tooltip_key: Some("keycodeTooltip.OSM_MOD_LSFT"),
        ..DEF
    },
    Def {
        qmk_id: "OSM(MOD_LCTL)",
        label: "OSM\nLCtl",
        tooltip: Some("Enable Left Control for one keypress"),
        tooltip_key: Some("keycodeTooltip.OSM_MOD_LCTL"),
        ..DEF
    },
    Def {
        qmk_id: "OSM(MOD_LALT)",
        label: "OSM\nLAlt",
        tooltip: Some("Enable Left Alt for one keypress"),
        tooltip_key: Some("keycodeTooltip.OSM_MOD_LALT"),
        ..DEF
    },
    Def {
        qmk_id: "OSM(MOD_LGUI)",
        label: "OSM\nLGUI",
        tooltip: Some("Enable Left GUI for one keypress"),
        tooltip_key: Some("keycodeTooltip.OSM_MOD_LGUI"),
        ..DEF
    },
    Def {
        qmk_id: "OSM(MOD_LCTL|MOD_LSFT)",
        label: "OSM\nLCS",
        tooltip: Some("Enable Left Control and Shift for one keypress"),
        tooltip_key: Some("keycodeTooltip.OSM_MOD_LCTL_MOD_LSFT"),
        ..DEF
    },
    Def {
        qmk_id: "OSM(MOD_LCTL|MOD_LALT)",
        label: "OSM\nLCA",
        tooltip: Some("Enable Left Control and Alt for one keypress"),
        tooltip_key: Some("keycodeTooltip.OSM_MOD_LCTL_MOD_LALT"),
        ..DEF
    },
    Def {
        qmk_id: "OSM(MOD_LCTL|MOD_LGUI)",
        label: "OSM\nLCG",
        tooltip: Some("Enable Left Control and GUI for one keypress"),
        tooltip_key: Some("keycodeTooltip.OSM_MOD_LCTL_MOD_LGUI"),
        ..DEF
    },
    Def {
        qmk_id: "OSM(MOD_LSFT|MOD_LALT)",
        label: "OSM\nLSA",
        tooltip: Some("Enable Left Shift and Alt for one keypress"),
        tooltip_key: Some("keycodeTooltip.OSM_MOD_LSFT_MOD_LALT"),
        ..DEF
    },
    Def {
        qmk_id: "OSM(MOD_LALT|MOD_LGUI)",
        label: "OSM\nLAG",
        tooltip: Some("Enable Left Alt and GUI for one keypress"),
        tooltip_key: Some("keycodeTooltip.OSM_MOD_LALT_MOD_LGUI"),
        ..DEF
    },
    Def {
        qmk_id: "OSM(MOD_LSFT|MOD_LGUI)",
        label: "OSM\nLSG",
        tooltip: Some("Enable Left Shift and GUI for one keypress"),
        tooltip_key: Some("keycodeTooltip.OSM_MOD_LSFT_MOD_LGUI"),
        ..DEF
    },
    Def {
        qmk_id: "OSM(MOD_MEH)",
        label: "OSM\nMeh",
        tooltip: Some("Enable Left Control, Shift, and Alt for one keypress"),
        tooltip_key: Some("keycodeTooltip.OSM_MOD_MEH"),
        ..DEF
    },
    Def {
        qmk_id: "OSM(MOD_LCTL|MOD_LSFT|MOD_LGUI)",
        label: "OSM\nLCSG",
        tooltip: Some("Enable Left Control, Shift, and GUI for one keypress"),
        tooltip_key: Some("keycodeTooltip.OSM_MOD_LCTL_MOD_LSFT_MOD_LGUI"),
        ..DEF
    },
    Def {
        qmk_id: "OSM(MOD_LCTL|MOD_LALT|MOD_LGUI)",
        label: "OSM\nLCAG",
        tooltip: Some("Enable Left Control, Alt, and GUI for one keypress"),
        tooltip_key: Some("keycodeTooltip.OSM_MOD_LCTL_MOD_LALT_MOD_LGUI"),
        ..DEF
    },
    Def {
        qmk_id: "OSM(MOD_LSFT|MOD_LALT|MOD_LGUI)",
        label: "OSM\nLSAG",
        tooltip: Some("Enable Left Shift, Alt, and GUI for one keypress"),
        tooltip_key: Some("keycodeTooltip.OSM_MOD_LSFT_MOD_LALT_MOD_LGUI"),
        ..DEF
    },
    Def {
        qmk_id: "OSM(MOD_HYPR)",
        label: "OSM\nHyper",
        tooltip: Some("Enable Left Control, Shift, Alt, and GUI for one keypress"),
        tooltip_key: Some("keycodeTooltip.OSM_MOD_HYPR"),
        ..DEF
    },
    Def {
        qmk_id: "OSM(MOD_RSFT)",
        label: "OSM\nRSft",
        tooltip: Some("Enable Right Shift for one keypress"),
        tooltip_key: Some("keycodeTooltip.OSM_MOD_RSFT"),
        ..DEF
    },
    Def {
        qmk_id: "OSM(MOD_RCTL)",
        label: "OSM\nRCtl",
        tooltip: Some("Enable Right Control for one keypress"),
        tooltip_key: Some("keycodeTooltip.OSM_MOD_RCTL"),
        ..DEF
    },
    Def {
        qmk_id: "OSM(MOD_RALT)",
        label: "OSM\nRAlt",
        tooltip: Some("Enable Right Alt for one keypress"),
        tooltip_key: Some("keycodeTooltip.OSM_MOD_RALT"),
        ..DEF
    },
    Def {
        qmk_id: "OSM(MOD_RGUI)",
        label: "OSM\nRGUI",
        tooltip: Some("Enable Right GUI for one keypress"),
        tooltip_key: Some("keycodeTooltip.OSM_MOD_RGUI"),
        ..DEF
    },
    Def {
        qmk_id: "OSM(MOD_RCTL|MOD_RSFT)",
        label: "OSM\nRCS",
        tooltip: Some("Enable Right Control and Shift for one keypress"),
        tooltip_key: Some("keycodeTooltip.OSM_MOD_RCTL_MOD_RSFT"),
        ..DEF
    },
    Def {
        qmk_id: "OSM(MOD_RCTL|MOD_RALT)",
        label: "OSM\nRCA",
        tooltip: Some("Enable Right Control and Alt for one keypress"),
        tooltip_key: Some("keycodeTooltip.OSM_MOD_RCTL_MOD_RALT"),
        ..DEF
    },
    Def {
        qmk_id: "OSM(MOD_RCTL|MOD_RGUI)",
        label: "OSM\nRCG",
        tooltip: Some("Enable Right Control and GUI for one keypress"),
        tooltip_key: Some("keycodeTooltip.OSM_MOD_RCTL_MOD_RGUI"),
        ..DEF
    },
    Def {
        qmk_id: "OSM(MOD_RSFT|MOD_RALT)",
        label: "OSM\nRSA",
        tooltip: Some("Enable Right Shift and Alt for one keypress"),
        tooltip_key: Some("keycodeTooltip.OSM_MOD_RSFT_MOD_RALT"),
        ..DEF
    },
    Def {
        qmk_id: "OSM(MOD_RALT|MOD_RGUI)",
        label: "OSM\nRAG",
        tooltip: Some("Enable Right Alt and GUI for one keypress"),
        tooltip_key: Some("keycodeTooltip.OSM_MOD_RALT_MOD_RGUI"),
        ..DEF
    },
    Def {
        qmk_id: "OSM(MOD_RSFT|MOD_RGUI)",
        label: "OSM\nRSG",
        tooltip: Some("Enable Right Shift and GUI for one keypress"),
        tooltip_key: Some("keycodeTooltip.OSM_MOD_RSFT_MOD_RGUI"),
        ..DEF
    },
    Def {
        qmk_id: "OSM(MOD_RCTL|MOD_RSFT|MOD_RALT)",
        label: "OSM\nRMeh",
        tooltip: Some("Enable Right Control, Shift, and Alt for one keypress"),
        tooltip_key: Some("keycodeTooltip.OSM_MOD_RCTL_MOD_RSFT_MOD_RALT"),
        ..DEF
    },
    Def {
        qmk_id: "OSM(MOD_RCTL|MOD_RSFT|MOD_RGUI)",
        label: "OSM\nRCSG",
        tooltip: Some("Enable Right Control, Shift, and GUI for one keypress"),
        tooltip_key: Some("keycodeTooltip.OSM_MOD_RCTL_MOD_RSFT_MOD_RGUI"),
        ..DEF
    },
    Def {
        qmk_id: "OSM(MOD_RCTL|MOD_RALT|MOD_RGUI)",
        label: "OSM\nRCAG",
        tooltip: Some("Enable Right Control, Alt, and GUI for one keypress"),
        tooltip_key: Some("keycodeTooltip.OSM_MOD_RCTL_MOD_RALT_MOD_RGUI"),
        ..DEF
    },
    Def {
        qmk_id: "OSM(MOD_RSFT|MOD_RALT|MOD_RGUI)",
        label: "OSM\nRSAG",
        tooltip: Some("Enable Right Shift, Alt, and GUI for one keypress"),
        tooltip_key: Some("keycodeTooltip.OSM_MOD_RSFT_MOD_RALT_MOD_RGUI"),
        ..DEF
    },
    Def {
        qmk_id: "OSM(MOD_RCTL|MOD_RSFT|MOD_RALT|MOD_RGUI)",
        label: "OSM\nRHyper",
        tooltip: Some("Enable Right Control, Shift, Alt, and GUI for one keypress"),
        tooltip_key: Some("keycodeTooltip.OSM_MOD_RCTL_MOD_RSFT_MOD_RALT_MOD_RGUI"),
        ..DEF
    },
    Def {
        qmk_id: "QK_ONE_SHOT_ON",
        label: "OS\nOn",
        c_export_id: Some("OS_ON"),
        tooltip: Some("Turn on one-shot keys"),
        tooltip_key: Some("keycodeTooltip.QK_ONE_SHOT_ON"),
        alias: &["OS_ON"],
        ..DEF
    },
    Def {
        qmk_id: "QK_ONE_SHOT_OFF",
        label: "OS\nOff",
        c_export_id: Some("OS_OFF"),
        tooltip: Some("Turn off one-shot keys"),
        tooltip_key: Some("keycodeTooltip.QK_ONE_SHOT_OFF"),
        alias: &["OS_OFF"],
        ..DEF
    },
    Def {
        qmk_id: "QK_ONE_SHOT_TOGGLE",
        label: "OS\nToggle",
        c_export_id: Some("OS_TOGG"),
        tooltip: Some("Toggle one-shot keys on or off"),
        tooltip_key: Some("keycodeTooltip.QK_ONE_SHOT_TOGGLE"),
        alias: &["OS_TOGG"],
        ..DEF
    },
    Def { qmk_id: "LSFT(kc)", label: "LSft\n(kc)", masked: true, ..DEF },
    Def { qmk_id: "LCTL(kc)", label: "LCtl\n(kc)", masked: true, ..DEF },
    Def { qmk_id: "LALT(kc)", label: "LAlt\n(kc)", masked: true, ..DEF },
    Def { qmk_id: "LGUI(kc)", label: "LGui\n(kc)", masked: true, ..DEF },
    Def {
        qmk_id: "C_S(kc)",
        label: "LCS\n(kc)",
        tooltip: Some("LCTL + LSFT"),
        tooltip_key: Some("keycodeTooltip.C_S_kc"),
        masked: true,
        alias: &["LCS(kc)"],
        ..DEF
    },
    Def {
        qmk_id: "LCA(kc)",
        label: "LCA\n(kc)",
        tooltip: Some("LCTL + LALT"),
        tooltip_key: Some("keycodeTooltip.LCA_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "LCG(kc)",
        label: "LCG\n(kc)",
        tooltip: Some("LCTL + LGUI"),
        tooltip_key: Some("keycodeTooltip.LCG_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "LSA(kc)",
        label: "LSA\n(kc)",
        tooltip: Some("LSFT + LALT"),
        tooltip_key: Some("keycodeTooltip.LSA_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "LAG(kc)",
        label: "LAG\n(kc)",
        tooltip: Some("LALT + LGUI"),
        tooltip_key: Some("keycodeTooltip.LAG_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "SGUI(kc)",
        label: "LSG\n(kc)",
        tooltip: Some("LGUI + LSFT"),
        tooltip_key: Some("keycodeTooltip.SGUI_kc"),
        masked: true,
        alias: &["LSG(kc)"],
        ..DEF
    },
    Def {
        qmk_id: "MEH(kc)",
        label: "Meh\n(kc)",
        tooltip: Some("LCTL + LSFT + LALT"),
        tooltip_key: Some("keycodeTooltip.MEH_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "LCSG(kc)",
        label: "LCSG\n(kc)",
        tooltip: Some("LCTL + LSFT + LGUI"),
        tooltip_key: Some("keycodeTooltip.LCSG_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "LCAG(kc)",
        label: "LCAG\n(kc)",
        tooltip: Some("LCTL + LALT + LGUI"),
        tooltip_key: Some("keycodeTooltip.LCAG_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "LSAG(kc)",
        label: "LSAG\n(kc)",
        tooltip: Some("LSFT + LALT + LGUI"),
        tooltip_key: Some("keycodeTooltip.LSAG_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "HYPR(kc)",
        label: "Hyper\n(kc)",
        tooltip: Some("LCTL + LSFT + LALT + LGUI"),
        tooltip_key: Some("keycodeTooltip.HYPR_kc"),
        masked: true,
        ..DEF
    },
    Def { qmk_id: "RSFT(kc)", label: "RSft\n(kc)", masked: true, ..DEF },
    Def { qmk_id: "RCTL(kc)", label: "RCtl\n(kc)", masked: true, ..DEF },
    Def { qmk_id: "RALT(kc)", label: "RAlt\n(kc)", masked: true, ..DEF },
    Def { qmk_id: "RGUI(kc)", label: "RGui\n(kc)", masked: true, ..DEF },
    Def {
        qmk_id: "RCS(kc)",
        label: "RCS\n(kc)",
        tooltip: Some("RCTL + RSFT"),
        tooltip_key: Some("keycodeTooltip.RCS_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "RCA(kc)",
        label: "RCA\n(kc)",
        tooltip: Some("RCTL + RALT"),
        tooltip_key: Some("keycodeTooltip.RCA_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "RSA(kc)",
        label: "RSA\n(kc)",
        tooltip: Some("RSFT + RALT"),
        tooltip_key: Some("keycodeTooltip.RSA_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "RCG(kc)",
        label: "RCG\n(kc)",
        tooltip: Some("RCTL + RGUI"),
        tooltip_key: Some("keycodeTooltip.RCG_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "RSG(kc)",
        label: "RSG\n(kc)",
        tooltip: Some("RSFT + RGUI"),
        tooltip_key: Some("keycodeTooltip.RSG_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "RAG(kc)",
        label: "RAG\n(kc)",
        tooltip: Some("RALT + RGUI"),
        tooltip_key: Some("keycodeTooltip.RAG_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "RMEH(kc)",
        label: "RMeh\n(kc)",
        tooltip: Some("RCTL + RSFT + RALT"),
        tooltip_key: Some("keycodeTooltip.RMEH_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "RCSG(kc)",
        label: "RCSG\n(kc)",
        tooltip: Some("RCTL + RSFT + RGUI"),
        tooltip_key: Some("keycodeTooltip.RCSG_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "RCAG(kc)",
        label: "RCAG\n(kc)",
        tooltip: Some("RCTL + RALT + RGUI"),
        tooltip_key: Some("keycodeTooltip.RCAG_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "RSAG(kc)",
        label: "RSAG\n(kc)",
        tooltip: Some("RSFT + RALT + RGUI"),
        tooltip_key: Some("keycodeTooltip.RSAG_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "RHYPR(kc)",
        label: "RHyper\n(kc)",
        tooltip: Some("RCTL + RSFT + RALT + RGUI"),
        tooltip_key: Some("keycodeTooltip.RHYPR_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "LSFT_T(kc)",
        label: "LSft_T\n(kc)",
        tooltip: Some("Left Shift when held, kc when tapped"),
        tooltip_key: Some("keycodeTooltip.LSFT_T_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "LCTL_T(kc)",
        label: "LCtl_T\n(kc)",
        tooltip: Some("Left Control when held, kc when tapped"),
        tooltip_key: Some("keycodeTooltip.LCTL_T_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "LALT_T(kc)",
        label: "LAlt_T\n(kc)",
        tooltip: Some("Left Alt when held, kc when tapped"),
        tooltip_key: Some("keycodeTooltip.LALT_T_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "LGUI_T(kc)",
        label: "LGui_T\n(kc)",
        tooltip: Some("Left GUI when held, kc when tapped"),
        tooltip_key: Some("keycodeTooltip.LGUI_T_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "C_S_T(kc)",
        label: "LCS_T\n(kc)",
        tooltip: Some("Left Control + Left Shift when held, kc when tapped"),
        tooltip_key: Some("keycodeTooltip.C_S_T_kc"),
        masked: true,
        alias: &["LCS_T(kc)"],
        ..DEF
    },
    Def {
        qmk_id: "LCA_T(kc)",
        label: "LCA_T\n(kc)",
        tooltip: Some("LCTL + LALT when held, kc when tapped"),
        tooltip_key: Some("keycodeTooltip.LCA_T_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "LCG_T(kc)",
        label: "LCG_T\n(kc)",
        tooltip: Some("LCTL + LGUI when held, kc when tapped"),
        tooltip_key: Some("keycodeTooltip.LCG_T_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "LSA_T(kc)",
        label: "LSA_T\n(kc)",
        tooltip: Some("LSFT + LALT when held, kc when tapped"),
        tooltip_key: Some("keycodeTooltip.LSA_T_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "LAG_T(kc)",
        label: "LAG_T\n(kc)",
        tooltip: Some("LALT + LGUI when held, kc when tapped"),
        tooltip_key: Some("keycodeTooltip.LAG_T_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "SGUI_T(kc)",
        label: "LSG_T\n(kc)",
        tooltip: Some("LGUI + LSFT when held, kc when tapped"),
        tooltip_key: Some("keycodeTooltip.SGUI_T_kc"),
        masked: true,
        alias: &["LSG_T(kc)"],
        ..DEF
    },
    Def {
        qmk_id: "MEH_T(kc)",
        label: "Meh_T\n(kc)",
        tooltip: Some("LCTL + LSFT + LALT when held, kc when tapped"),
        tooltip_key: Some("keycodeTooltip.MEH_T_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "LCSG_T(kc)",
        label: "LCSG_T\n(kc)",
        tooltip: Some("LCTL + LSFT + LGUI when held, kc when tapped"),
        tooltip_key: Some("keycodeTooltip.LCSG_T_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "LCAG_T(kc)",
        label: "LCAG_T\n(kc)",
        tooltip: Some("LCTL + LALT + LGUI when held, kc when tapped"),
        tooltip_key: Some("keycodeTooltip.LCAG_T_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "LSAG_T(kc)",
        label: "LSAG_T\n(kc)",
        tooltip: Some("LSFT + LALT + LGUI when held, kc when tapped"),
        tooltip_key: Some("keycodeTooltip.LSAG_T_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "ALL_T(kc)",
        label: "ALL_T\n(kc)",
        tooltip: Some("LCTL + LSFT + LALT + LGUI when held, kc when tapped"),
        tooltip_key: Some("keycodeTooltip.ALL_T_kc"),
        masked: true,
        alias: &["HYPR_T(kc)"],
        ..DEF
    },
    Def {
        qmk_id: "RSFT_T(kc)",
        label: "RSft_T\n(kc)",
        tooltip: Some("Right Shift when held, kc when tapped"),
        tooltip_key: Some("keycodeTooltip.RSFT_T_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "RCTL_T(kc)",
        label: "RCtl_T\n(kc)",
        tooltip: Some("Right Control when held, kc when tapped"),
        tooltip_key: Some("keycodeTooltip.RCTL_T_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "RALT_T(kc)",
        label: "RAlt_T\n(kc)",
        tooltip: Some("Right Alt when held, kc when tapped"),
        tooltip_key: Some("keycodeTooltip.RALT_T_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "RGUI_T(kc)",
        label: "RGui_T\n(kc)",
        tooltip: Some("Right GUI when held, kc when tapped"),
        tooltip_key: Some("keycodeTooltip.RGUI_T_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "RCS_T(kc)",
        label: "RCS_T\n(kc)",
        tooltip: Some("RCTL + RSFT when held, kc when tapped"),
        tooltip_key: Some("keycodeTooltip.RCS_T_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "RCA_T(kc)",
        label: "RCA_T\n(kc)",
        tooltip: Some("RCTL + RALT when held, kc when tapped"),
        tooltip_key: Some("keycodeTooltip.RCA_T_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "RCG_T(kc)",
        label: "RCG_T\n(kc)",
        tooltip: Some("RCTL + RGUI when held, kc when tapped"),
        tooltip_key: Some("keycodeTooltip.RCG_T_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "RSA_T(kc)",
        label: "RSA_T\n(kc)",
        tooltip: Some("RSFT + RALT when held, kc when tapped"),
        tooltip_key: Some("keycodeTooltip.RSA_T_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "RAG_T(kc)",
        label: "RAG_T\n(kc)",
        tooltip: Some("RALT + RGUI when held, kc when tapped"),
        tooltip_key: Some("keycodeTooltip.RAG_T_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "RSG_T(kc)",
        label: "RSG_T\n(kc)",
        tooltip: Some("RSFT + RGUI when held, kc when tapped"),
        tooltip_key: Some("keycodeTooltip.RSG_T_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "RCSG_T(kc)",
        label: "RCSG_T\n(kc)",
        tooltip: Some("RCTL + RSFT + RGUI when held, kc when tapped"),
        tooltip_key: Some("keycodeTooltip.RCSG_T_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "RCAG_T(kc)",
        label: "RCAG_T\n(kc)",
        tooltip: Some("RCTL + RALT + RGUI when held, kc when tapped"),
        tooltip_key: Some("keycodeTooltip.RCAG_T_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "RSAG_T(kc)",
        label: "RSAG_T\n(kc)",
        tooltip: Some("RSFT + RALT + RGUI when held, kc when tapped"),
        tooltip_key: Some("keycodeTooltip.RSAG_T_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "RMEH_T(kc)",
        label: "RMeh_T\n(kc)",
        tooltip: Some("RCTL + RSFT + RALT when held, kc when tapped"),
        tooltip_key: Some("keycodeTooltip.RMEH_T_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "RALL_T(kc)",
        label: "RALL_T\n(kc)",
        tooltip: Some("RCTL + RSFT + RALT + RGUI when held, kc when tapped"),
        tooltip_key: Some("keycodeTooltip.RALL_T_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "KC_GESC",
        label: "~\nEsc",
        c_export_id: Some("QK_GESC"),
        tooltip: Some("Esc normally, but ~ when Shift or GUI is pressed"),
        tooltip_key: Some("keycodeTooltip.KC_GESC"),
        ..DEF
    },
    Def {
        qmk_id: "KC_LSPO",
        label: "LS\n(",
        c_export_id: Some("SC_LSPO"),
        tooltip: Some("Left Shift when held, ( when tapped"),
        tooltip_key: Some("keycodeTooltip.KC_LSPO"),
        ..DEF
    },
    Def {
        qmk_id: "KC_RSPC",
        label: "RS\n)",
        c_export_id: Some("SC_RSPC"),
        tooltip: Some("Right Shift when held, ) when tapped"),
        tooltip_key: Some("keycodeTooltip.KC_RSPC"),
        ..DEF
    },
    Def {
        qmk_id: "KC_LCPO",
        label: "LC\n(",
        c_export_id: Some("SC_LCPO"),
        tooltip: Some("Left Control when held, ( when tapped"),
        tooltip_key: Some("keycodeTooltip.KC_LCPO"),
        ..DEF
    },
    Def {
        qmk_id: "KC_RCPC",
        label: "RC\n)",
        c_export_id: Some("SC_RCPC"),
        tooltip: Some("Right Control when held, ) when tapped"),
        tooltip_key: Some("keycodeTooltip.KC_RCPC"),
        ..DEF
    },
    Def {
        qmk_id: "KC_LAPO",
        label: "LA\n(",
        c_export_id: Some("SC_LAPO"),
        tooltip: Some("Left Alt when held, ( when tapped"),
        tooltip_key: Some("keycodeTooltip.KC_LAPO"),
        ..DEF
    },
    Def {
        qmk_id: "KC_RAPC",
        label: "RA\n)",
        c_export_id: Some("SC_RAPC"),
        tooltip: Some("Right Alt when held, ) when tapped"),
        tooltip_key: Some("keycodeTooltip.KC_RAPC"),
        ..DEF
    },
    Def {
        qmk_id: "KC_SFTENT",
        label: "RS\nEnter",
        c_export_id: Some("SC_SENT"),
        tooltip: Some("Right Shift when held, Enter when tapped"),
        tooltip_key: Some("keycodeTooltip.KC_SFTENT"),
        ..DEF
    },
    Def {
        qmk_id: "MOD_LCTL",
        label: "LCtl",
        tooltip: Some("Left Control"),
        tooltip_key: Some("keycodeTooltip.MOD_LCTL"),
        ..DEF
    },
    Def {
        qmk_id: "MOD_LSFT",
        label: "LSft",
        tooltip: Some("Left Shift"),
        tooltip_key: Some("keycodeTooltip.MOD_LSFT"),
        ..DEF
    },
    Def {
        qmk_id: "MOD_LALT",
        label: "LAlt",
        tooltip: Some("Left Alt"),
        tooltip_key: Some("keycodeTooltip.MOD_LALT"),
        ..DEF
    },
    Def {
        qmk_id: "MOD_LGUI",
        label: "LGui",
        tooltip: Some("Left GUI"),
        tooltip_key: Some("keycodeTooltip.MOD_LGUI"),
        ..DEF
    },
    Def {
        qmk_id: "MOD_RCTL",
        label: "RCtl",
        tooltip: Some("Right Control"),
        tooltip_key: Some("keycodeTooltip.MOD_RCTL"),
        ..DEF
    },
    Def {
        qmk_id: "MOD_RSFT",
        label: "RSft",
        tooltip: Some("Right Shift"),
        tooltip_key: Some("keycodeTooltip.MOD_RSFT"),
        ..DEF
    },
    Def {
        qmk_id: "MOD_RALT",
        label: "RAlt",
        tooltip: Some("Right Alt"),
        tooltip_key: Some("keycodeTooltip.MOD_RALT"),
        ..DEF
    },
    Def {
        qmk_id: "MOD_RGUI",
        label: "RGui",
        tooltip: Some("Right GUI"),
        tooltip_key: Some("keycodeTooltip.MOD_RGUI"),
        ..DEF
    },
    Def {
        qmk_id: "MOD_MEH",
        label: "Meh",
        tooltip: Some("Meh (LCTL+LSFT+LALT)"),
        tooltip_key: Some("keycodeTooltip.MOD_MEH"),
        ..DEF
    },
    Def {
        qmk_id: "MOD_HYPR",
        label: "Hypr",
        tooltip: Some("Hyper (LCTL+LSFT+LALT+LGUI)"),
        tooltip_key: Some("keycodeTooltip.MOD_HYPR"),
        ..DEF
    },
    Def {
        qmk_id: "MAGIC_SWAP_CONTROL_CAPSLOCK",
        label: "Swap\nCtrl\nCaps",
        c_export_id: Some("CL_SWAP"),
        tooltip: Some("Swap Caps Lock and Left Control"),
        tooltip_key: Some("keycodeTooltip.MAGIC_SWAP_CONTROL_CAPSLOCK"),
        alias: &["CL_SWAP"],
        ..DEF
    },
    Def {
        qmk_id: "MAGIC_UNSWAP_CONTROL_CAPSLOCK",
        label: "Unswap\nCtrl\nCaps",
        c_export_id: Some("CL_NORM"),
        tooltip: Some("Unswap Caps Lock and Left Control"),
        tooltip_key: Some("keycodeTooltip.MAGIC_UNSWAP_CONTROL_CAPSLOCK"),
        alias: &["CL_NORM"],
        ..DEF
    },
    Def {
        qmk_id: "MAGIC_CAPSLOCK_TO_CONTROL",
        label: "Caps\nto\nCtrl",
        c_export_id: Some("CL_CTRL"),
        tooltip: Some("Treat Caps Lock as Control"),
        tooltip_key: Some("keycodeTooltip.MAGIC_CAPSLOCK_TO_CONTROL"),
        alias: &["CL_CTRL"],
        ..DEF
    },
    Def {
        qmk_id: "MAGIC_UNCAPSLOCK_TO_CONTROL",
        label: "Caps\nnot to\nCtrl",
        c_export_id: Some("CL_CAPS"),
        tooltip: Some("Stop treating Caps Lock as Control"),
        tooltip_key: Some("keycodeTooltip.MAGIC_UNCAPSLOCK_TO_CONTROL"),
        alias: &["CL_CAPS"],
        ..DEF
    },
    Def {
        qmk_id: "MAGIC_SWAP_LCTL_LGUI",
        label: "Swap\nLCtl\nLGui",
        c_export_id: Some("CG_LSWP"),
        tooltip: Some("Swap Left Control and GUI"),
        tooltip_key: Some("keycodeTooltip.MAGIC_SWAP_LCTL_LGUI"),
        alias: &["LCG_SWP"],
        ..DEF
    },
    Def {
        qmk_id: "MAGIC_UNSWAP_LCTL_LGUI",
        label: "Unswap\nLCtl\nLGui",
        c_export_id: Some("CG_LNRM"),
        tooltip: Some("Unswap Left Control and GUI"),
        tooltip_key: Some("keycodeTooltip.MAGIC_UNSWAP_LCTL_LGUI"),
        alias: &["LCG_NRM"],
        ..DEF
    },
    Def {
        qmk_id: "MAGIC_SWAP_RCTL_RGUI",
        label: "Swap\nRCtl\nRGui",
        c_export_id: Some("CG_RSWP"),
        tooltip: Some("Swap Right Control and GUI"),
        tooltip_key: Some("keycodeTooltip.MAGIC_SWAP_RCTL_RGUI"),
        alias: &["RCG_SWP"],
        ..DEF
    },
    Def {
        qmk_id: "MAGIC_UNSWAP_RCTL_RGUI",
        label: "Unswap\nRCtl\nRGui",
        c_export_id: Some("CG_RNRM"),
        tooltip: Some("Unswap Right Control and GUI"),
        tooltip_key: Some("keycodeTooltip.MAGIC_UNSWAP_RCTL_RGUI"),
        alias: &["RCG_NRM"],
        ..DEF
    },
    Def {
        qmk_id: "MAGIC_SWAP_CTL_GUI",
        label: "Swap\nCtl\nGui",
        c_export_id: Some("CG_SWAP"),
        tooltip: Some("Swap Control and GUI on both sides"),
        tooltip_key: Some("keycodeTooltip.MAGIC_SWAP_CTL_GUI"),
        alias: &["CG_SWAP"],
        ..DEF
    },
    Def {
        qmk_id: "MAGIC_UNSWAP_CTL_GUI",
        label: "Unswap\nCtl\nGui",
        c_export_id: Some("CG_NORM"),
        tooltip: Some("Unswap Control and GUI on both sides"),
        tooltip_key: Some("keycodeTooltip.MAGIC_UNSWAP_CTL_GUI"),
        alias: &["CG_NORM"],
        ..DEF
    },
    Def {
        qmk_id: "MAGIC_TOGGLE_CTL_GUI",
        label: "Toggle\nCtl\nGui",
        c_export_id: Some("CG_TOGG"),
        tooltip: Some("Toggle Control and GUI swap on both sides"),
        tooltip_key: Some("keycodeTooltip.MAGIC_TOGGLE_CTL_GUI"),
        alias: &["CG_TOGG"],
        ..DEF
    },
    Def {
        qmk_id: "MAGIC_SWAP_LALT_LGUI",
        label: "Swap\nLAlt\nLGui",
        c_export_id: Some("AG_LSWP"),
        tooltip: Some("Swap Left Alt and GUI"),
        tooltip_key: Some("keycodeTooltip.MAGIC_SWAP_LALT_LGUI"),
        alias: &["LAG_SWP"],
        ..DEF
    },
    Def {
        qmk_id: "MAGIC_UNSWAP_LALT_LGUI",
        label: "Unswap\nLAlt\nLGui",
        c_export_id: Some("AG_LNRM"),
        tooltip: Some("Unswap Left Alt and GUI"),
        tooltip_key: Some("keycodeTooltip.MAGIC_UNSWAP_LALT_LGUI"),
        alias: &["LAG_NRM"],
        ..DEF
    },
    Def {
        qmk_id: "MAGIC_SWAP_RALT_RGUI",
        label: "Swap\nRAlt\nRGui",
        c_export_id: Some("AG_RSWP"),
        tooltip: Some("Swap Right Alt and GUI"),
        tooltip_key: Some("keycodeTooltip.MAGIC_SWAP_RALT_RGUI"),
        alias: &["RAG_SWP"],
        ..DEF
    },
    Def {
        qmk_id: "MAGIC_UNSWAP_RALT_RGUI",
        label: "Unswap\nRAlt\nRGui",
        c_export_id: Some("AG_RNRM"),
        tooltip: Some("Unswap Right Alt and GUI"),
        tooltip_key: Some("keycodeTooltip.MAGIC_UNSWAP_RALT_RGUI"),
        alias: &["RAG_NRM"],
        ..DEF
    },
    Def {
        qmk_id: "MAGIC_SWAP_ALT_GUI",
        label: "Swap\nAlt\nGui",
        c_export_id: Some("AG_SWAP"),
        tooltip: Some("Swap Alt and GUI on both sides"),
        tooltip_key: Some("keycodeTooltip.MAGIC_SWAP_ALT_GUI"),
        alias: &["AG_SWAP"],
        ..DEF
    },
    Def {
        qmk_id: "MAGIC_UNSWAP_ALT_GUI",
        label: "Unswap\nAlt\nGui",
        c_export_id: Some("AG_NORM"),
        tooltip: Some("Unswap Alt and GUI on both sides"),
        tooltip_key: Some("keycodeTooltip.MAGIC_UNSWAP_ALT_GUI"),
        alias: &["AG_NORM"],
        ..DEF
    },
    Def {
        qmk_id: "MAGIC_TOGGLE_ALT_GUI",
        label: "Toggle\nAlt\nGui",
        c_export_id: Some("AG_TOGG"),
        tooltip: Some("Toggle Alt and GUI swap on both sides"),
        tooltip_key: Some("keycodeTooltip.MAGIC_TOGGLE_ALT_GUI"),
        alias: &["AG_TOGG"],
        ..DEF
    },
    Def {
        qmk_id: "MAGIC_NO_GUI",
        label: "GUI\nOff",
        c_export_id: Some("GU_OFF"),
        tooltip: Some("Disable the GUI keys"),
        tooltip_key: Some("keycodeTooltip.MAGIC_NO_GUI"),
        alias: &["GUI_OFF"],
        ..DEF
    },
    Def {
        qmk_id: "MAGIC_UNNO_GUI",
        label: "GUI\nOn",
        c_export_id: Some("GU_ON"),
        tooltip: Some("Enable the GUI keys"),
        tooltip_key: Some("keycodeTooltip.MAGIC_UNNO_GUI"),
        alias: &["GUI_ON"],
        ..DEF
    },
    Def {
        qmk_id: "MAGIC_TOGGLE_GUI",
        label: "GUI\nToggle",
        c_export_id: Some("GU_TOGG"),
        tooltip: Some("Toggle the GUI keys on and off"),
        tooltip_key: Some("keycodeTooltip.MAGIC_TOGGLE_GUI"),
        alias: &["GUI_TOGG"],
        ..DEF
    },
    Def {
        qmk_id: "MAGIC_SWAP_GRAVE_ESC",
        label: "Swap\n`\nEsc",
        c_export_id: Some("GE_SWAP"),
        tooltip: Some("Swap ` and Escape"),
        tooltip_key: Some("keycodeTooltip.MAGIC_SWAP_GRAVE_ESC"),
        alias: &["GE_SWAP"],
        ..DEF
    },
    Def {
        qmk_id: "MAGIC_UNSWAP_GRAVE_ESC",
        label: "Unswap\n`\nEsc",
        c_export_id: Some("GE_NORM"),
        tooltip: Some("Unswap ` and Escape"),
        tooltip_key: Some("keycodeTooltip.MAGIC_UNSWAP_GRAVE_ESC"),
        alias: &["GE_NORM"],
        ..DEF
    },
    Def {
        qmk_id: "MAGIC_SWAP_BACKSLASH_BACKSPACE",
        label: "Swap\n\\\nBS",
        c_export_id: Some("BS_SWAP"),
        tooltip: Some("Swap \\ and Backspace"),
        tooltip_key: Some("keycodeTooltip.MAGIC_SWAP_BACKSLASH_BACKSPACE"),
        alias: &["BS_SWAP"],
        ..DEF
    },
    Def {
        qmk_id: "MAGIC_UNSWAP_BACKSLASH_BACKSPACE",
        label: "Unswap\n\\\nBS",
        c_export_id: Some("BS_NORM"),
        tooltip: Some("Unswap \\ and Backspace"),
        tooltip_key: Some("keycodeTooltip.MAGIC_UNSWAP_BACKSLASH_BACKSPACE"),
        alias: &["BS_NORM"],
        ..DEF
    },
    Def {
        qmk_id: "MAGIC_HOST_NKRO",
        label: "NKRO\nOn",
        c_export_id: Some("NK_ON"),
        tooltip: Some("Enable N-key rollover"),
        tooltip_key: Some("keycodeTooltip.MAGIC_HOST_NKRO"),
        alias: &["NK_ON"],
        ..DEF
    },
    Def {
        qmk_id: "MAGIC_UNHOST_NKRO",
        label: "NKRO\nOff",
        c_export_id: Some("NK_OFF"),
        tooltip: Some("Disable N-key rollover"),
        tooltip_key: Some("keycodeTooltip.MAGIC_UNHOST_NKRO"),
        alias: &["NK_OFF"],
        ..DEF
    },
    Def {
        qmk_id: "MAGIC_TOGGLE_NKRO",
        label: "NKRO\nToggle",
        c_export_id: Some("NK_TOGG"),
        tooltip: Some("Toggle N-key rollover"),
        tooltip_key: Some("keycodeTooltip.MAGIC_TOGGLE_NKRO"),
        alias: &["NK_TOGG"],
        ..DEF
    },
    Def {
        qmk_id: "MAGIC_EE_HANDS_LEFT",
        label: "EEH\nLeft",
        c_export_id: Some("EH_LEFT"),
        tooltip: Some("Set the master half of a split keyboard as the left hand (for EE_HANDS)"),
        tooltip_key: Some("keycodeTooltip.MAGIC_EE_HANDS_LEFT"),
        alias: &["EH_LEFT"],
        ..DEF
    },
    Def {
        qmk_id: "MAGIC_EE_HANDS_RIGHT",
        label: "EEH\nRight",
        c_export_id: Some("EH_RGHT"),
        tooltip: Some("Set the master half of a split keyboard as the right hand (for EE_HANDS)"),
        tooltip_key: Some("keycodeTooltip.MAGIC_EE_HANDS_RIGHT"),
        alias: &["EH_RGHT"],
        ..DEF
    },
    Def {
        qmk_id: "AU_ON",
        label: "Audio\nON",
        tooltip: Some("Audio mode on"),
        tooltip_key: Some("keycodeTooltip.AU_ON"),
        ..DEF
    },
    Def {
        qmk_id: "AU_OFF",
        label: "Audio\nOFF",
        tooltip: Some("Audio mode off"),
        tooltip_key: Some("keycodeTooltip.AU_OFF"),
        ..DEF
    },
    Def {
        qmk_id: "AU_TOG",
        label: "Audio\nToggle",
        c_export_id: Some("AU_TOGG"),
        tooltip: Some("Toggles Audio mode"),
        tooltip_key: Some("keycodeTooltip.AU_TOG"),
        ..DEF
    },
    Def {
        qmk_id: "CLICKY_TOGGLE",
        label: "Clicky\nToggle",
        c_export_id: Some("CK_TOGG"),
        tooltip: Some("Toggles Audio clicky mode"),
        tooltip_key: Some("keycodeTooltip.CLICKY_TOGGLE"),
        alias: &["CK_TOGG"],
        ..DEF
    },
    Def {
        qmk_id: "CLICKY_UP",
        label: "Clicky\nUp",
        c_export_id: Some("CK_UP"),
        tooltip: Some("Increases frequency of the clicks"),
        tooltip_key: Some("keycodeTooltip.CLICKY_UP"),
        alias: &["CK_UP"],
        ..DEF
    },
    Def {
        qmk_id: "CLICKY_DOWN",
        label: "Clicky\nDown",
        c_export_id: Some("CK_DOWN"),
        tooltip: Some("Decreases frequency of the clicks"),
        tooltip_key: Some("keycodeTooltip.CLICKY_DOWN"),
        alias: &["CK_DOWN"],
        ..DEF
    },
    Def {
        qmk_id: "CLICKY_RESET",
        label: "Clicky\nReset",
        c_export_id: Some("CK_RST"),
        tooltip: Some("Resets frequency to default"),
        tooltip_key: Some("keycodeTooltip.CLICKY_RESET"),
        alias: &["CK_RST"],
        ..DEF
    },
    Def {
        qmk_id: "MU_ON",
        label: "Music\nOn",
        tooltip: Some("Turns on Music Mode"),
        tooltip_key: Some("keycodeTooltip.MU_ON"),
        ..DEF
    },
    Def {
        qmk_id: "MU_OFF",
        label: "Music\nOff",
        tooltip: Some("Turns off Music Mode"),
        tooltip_key: Some("keycodeTooltip.MU_OFF"),
        ..DEF
    },
    Def {
        qmk_id: "MU_TOG",
        label: "Music\nToggle",
        c_export_id: Some("MU_TOGG"),
        tooltip: Some("Toggles Music Mode"),
        tooltip_key: Some("keycodeTooltip.MU_TOG"),
        ..DEF
    },
    Def {
        qmk_id: "MU_MOD",
        label: "Music\nCycle",
        c_export_id: Some("MU_NEXT"),
        tooltip: Some("Cycles through the music modes"),
        tooltip_key: Some("keycodeTooltip.MU_MOD"),
        ..DEF
    },
    Def {
        qmk_id: "HPT_ON",
        label: "Haptic\nOn",
        c_export_id: Some("HF_ON"),
        tooltip: Some("Turn haptic feedback on"),
        tooltip_key: Some("keycodeTooltip.HPT_ON"),
        ..DEF
    },
    Def {
        qmk_id: "HPT_OFF",
        label: "Haptic\nOff",
        c_export_id: Some("HF_OFF"),
        tooltip: Some("Turn haptic feedback off"),
        tooltip_key: Some("keycodeTooltip.HPT_OFF"),
        ..DEF
    },
    Def {
        qmk_id: "HPT_TOG",
        label: "Haptic\nToggle",
        c_export_id: Some("HF_TOGG"),
        tooltip: Some("Toggle haptic feedback on/off"),
        tooltip_key: Some("keycodeTooltip.HPT_TOG"),
        ..DEF
    },
    Def {
        qmk_id: "HPT_RST",
        label: "Haptic\nReset",
        c_export_id: Some("HF_RST"),
        tooltip: Some("Reset haptic feedback config to default"),
        tooltip_key: Some("keycodeTooltip.HPT_RST"),
        ..DEF
    },
    Def {
        qmk_id: "HPT_FBK",
        label: "Haptic\nFeed\nback",
        c_export_id: Some("HF_FDBK"),
        tooltip: Some("Toggle feedback to occur on keypress, release or both"),
        tooltip_key: Some("keycodeTooltip.HPT_FBK"),
        ..DEF
    },
    Def {
        qmk_id: "HPT_BUZ",
        label: "Haptic\nBuzz",
        c_export_id: Some("HF_BUZZ"),
        tooltip: Some("Toggle solenoid buzz on/off"),
        tooltip_key: Some("keycodeTooltip.HPT_BUZ"),
        ..DEF
    },
    Def {
        qmk_id: "HPT_MODI",
        label: "Haptic\nNext",
        c_export_id: Some("HF_NEXT"),
        tooltip: Some("Go to next DRV2605L waveform"),
        tooltip_key: Some("keycodeTooltip.HPT_MODI"),
        ..DEF
    },
    Def {
        qmk_id: "HPT_MODD",
        label: "Haptic\nPrev",
        c_export_id: Some("HF_PREV"),
        tooltip: Some("Go to previous DRV2605L waveform"),
        tooltip_key: Some("keycodeTooltip.HPT_MODD"),
        ..DEF
    },
    Def {
        qmk_id: "HPT_CONT",
        label: "Haptic\nCont.",
        c_export_id: Some("HF_CONT"),
        tooltip: Some("Toggle continuous haptic mode on/off"),
        tooltip_key: Some("keycodeTooltip.HPT_CONT"),
        ..DEF
    },
    Def {
        qmk_id: "HPT_CONI",
        label: "Haptic\n+",
        c_export_id: Some("HF_CONU"),
        tooltip: Some("Increase DRV2605L continous haptic strength"),
        tooltip_key: Some("keycodeTooltip.HPT_CONI"),
        ..DEF
    },
    Def {
        qmk_id: "HPT_COND",
        label: "Haptic\n-",
        c_export_id: Some("HF_COND"),
        tooltip: Some("Decrease DRV2605L continous haptic strength"),
        tooltip_key: Some("keycodeTooltip.HPT_COND"),
        ..DEF
    },
    Def {
        qmk_id: "HPT_DWLI",
        label: "Haptic\nDwell+",
        c_export_id: Some("HF_DWLU"),
        tooltip: Some("Increase Solenoid dwell time"),
        tooltip_key: Some("keycodeTooltip.HPT_DWLI"),
        ..DEF
    },
    Def {
        qmk_id: "HPT_DWLD",
        label: "Haptic\nDwell-",
        c_export_id: Some("HF_DWLD"),
        tooltip: Some("Decrease Solenoid dwell time"),
        tooltip_key: Some("keycodeTooltip.HPT_DWLD"),
        ..DEF
    },
    Def {
        qmk_id: "KC_ASDN",
        label: "Auto-\nshift\nDown",
        c_export_id: Some("AS_DOWN"),
        tooltip: Some("Lower the Auto Shift timeout variable (down)"),
        tooltip_key: Some("keycodeTooltip.KC_ASDN"),
        ..DEF
    },
    Def {
        qmk_id: "KC_ASUP",
        label: "Auto-\nshift\nUp",
        c_export_id: Some("AS_UP"),
        tooltip: Some("Raise the Auto Shift timeout variable (up)"),
        tooltip_key: Some("keycodeTooltip.KC_ASUP"),
        ..DEF
    },
    Def {
        qmk_id: "KC_ASRP",
        label: "Auto-\nshift\nReport",
        c_export_id: Some("AS_RPT"),
        tooltip: Some("Report your current Auto Shift timeout value"),
        tooltip_key: Some("keycodeTooltip.KC_ASRP"),
        ..DEF
    },
    Def {
        qmk_id: "KC_ASON",
        label: "Auto-\nshift\nOn",
        c_export_id: Some("AS_ON"),
        tooltip: Some("Turns on the Auto Shift Function"),
        tooltip_key: Some("keycodeTooltip.KC_ASON"),
        ..DEF
    },
    Def {
        qmk_id: "KC_ASOFF",
        label: "Auto-\nshift\nOff",
        c_export_id: Some("AS_OFF"),
        tooltip: Some("Turns off the Auto Shift Function"),
        tooltip_key: Some("keycodeTooltip.KC_ASOFF"),
        ..DEF
    },
    Def {
        qmk_id: "KC_ASTG",
        label: "Auto-\nshift\nToggle",
        c_export_id: Some("AS_TOGG"),
        tooltip: Some("Toggles the state of the Auto Shift feature"),
        tooltip_key: Some("keycodeTooltip.KC_ASTG"),
        ..DEF
    },
    Def {
        qmk_id: "CMB_ON",
        label: "Combo\nOn",
        c_export_id: Some("CM_ON"),
        tooltip: Some("Turns on Combo feature"),
        tooltip_key: Some("keycodeTooltip.CMB_ON"),
        ..DEF
    },
    Def {
        qmk_id: "CMB_OFF",
        label: "Combo\nOff",
        c_export_id: Some("CM_OFF"),
        tooltip: Some("Turns off Combo feature"),
        tooltip_key: Some("keycodeTooltip.CMB_OFF"),
        ..DEF
    },
    Def {
        qmk_id: "CMB_TOG",
        label: "Combo\nToggle",
        c_export_id: Some("CM_TOGG"),
        tooltip: Some("Toggles Combo feature on and off"),
        tooltip_key: Some("keycodeTooltip.CMB_TOG"),
        ..DEF
    },
    Def {
        qmk_id: "QK_KEY_OVERRIDE_TOGGLE",
        label: "Key\nOverride\nToggle",
        c_export_id: Some("KO_TOGG"),
        tooltip: Some("Toggle key overrides"),
        tooltip_key: Some("keycodeTooltip.QK_KEY_OVERRIDE_TOGGLE"),
        alias: &["KO_TOGG"],
        ..DEF
    },
    Def {
        qmk_id: "QK_KEY_OVERRIDE_ON",
        label: "Key\nOverride\nOn",
        c_export_id: Some("KO_ON"),
        tooltip: Some("Turn on key overrides"),
        tooltip_key: Some("keycodeTooltip.QK_KEY_OVERRIDE_ON"),
        alias: &["KO_ON"],
        ..DEF
    },
    Def {
        qmk_id: "QK_KEY_OVERRIDE_OFF",
        label: "Key\nOverride\nOff",
        c_export_id: Some("KO_OFF"),
        tooltip: Some("Turn off key overrides"),
        tooltip_key: Some("keycodeTooltip.QK_KEY_OVERRIDE_OFF"),
        alias: &["KO_OFF"],
        ..DEF
    },
    Def {
        qmk_id: "QK_REPEAT_KEY",
        label: "Repeat",
        c_export_id: Some("QK_REP"),
        tooltip: Some("Repeats the last pressed key"),
        tooltip_key: Some("keycodeTooltip.QK_REPEAT_KEY"),
        alias: &["QK_REP"],
        requires_feature: Some("repeat_key"),
        ..DEF
    },
    Def {
        qmk_id: "QK_ALT_REPEAT_KEY",
        label: "Alt\nRepeat",
        c_export_id: Some("QK_AREP"),
        tooltip: Some("Alt repeats the last pressed key"),
        tooltip_key: Some("keycodeTooltip.QK_ALT_REPEAT_KEY"),
        alias: &["QK_AREP"],
        requires_feature: Some("repeat_key"),
        ..DEF
    },
    Def {
        qmk_id: "QK_CAPS_WORD_TOGGLE",
        label: "Caps\nWord\nToggle",
        c_export_id: Some("CW_TOGG"),
        tooltip: Some("Capitalizes until end of current word"),
        tooltip_key: Some("keycodeTooltip.QK_CAPS_WORD_TOGGLE"),
        alias: &["CW_TOGG"],
        requires_feature: Some("caps_word"),
        ..DEF
    },
    Def {
        qmk_id: "QK_DYNAMIC_TAPPING_TERM_PRINT",
        label: "DT\nPrint",
        c_export_id: Some("DT_PRNT"),
        tooltip: Some("Print the current tapping term"),
        tooltip_key: Some("keycodeTooltip.QK_DYNAMIC_TAPPING_TERM_PRINT"),
        alias: &["DT_PRNT"],
        ..DEF
    },
    Def {
        qmk_id: "QK_DYNAMIC_TAPPING_TERM_UP",
        label: "DT\nUp",
        c_export_id: Some("DT_UP"),
        tooltip: Some("Increase the tapping term"),
        tooltip_key: Some("keycodeTooltip.QK_DYNAMIC_TAPPING_TERM_UP"),
        alias: &["DT_UP"],
        ..DEF
    },
    Def {
        qmk_id: "QK_DYNAMIC_TAPPING_TERM_DOWN",
        label: "DT\nDown",
        c_export_id: Some("DT_DOWN"),
        tooltip: Some("Decrease the tapping term"),
        tooltip_key: Some("keycodeTooltip.QK_DYNAMIC_TAPPING_TERM_DOWN"),
        alias: &["DT_DOWN"],
        ..DEF
    },
    Def {
        qmk_id: "QK_AUTOCORRECT_ON",
        label: "AC\nOn",
        c_export_id: Some("AC_ON"),
        tooltip: Some("Turn on autocorrect"),
        tooltip_key: Some("keycodeTooltip.QK_AUTOCORRECT_ON"),
        alias: &["AC_ON"],
        ..DEF
    },
    Def {
        qmk_id: "QK_AUTOCORRECT_OFF",
        label: "AC\nOff",
        c_export_id: Some("AC_OFF"),
        tooltip: Some("Turn off autocorrect"),
        tooltip_key: Some("keycodeTooltip.QK_AUTOCORRECT_OFF"),
        alias: &["AC_OFF"],
        ..DEF
    },
    Def {
        qmk_id: "QK_AUTOCORRECT_TOGGLE",
        label: "AC\nToggle",
        c_export_id: Some("AC_TOGG"),
        tooltip: Some("Toggle autocorrect on or off"),
        tooltip_key: Some("keycodeTooltip.QK_AUTOCORRECT_TOGGLE"),
        alias: &["AC_TOGG"],
        ..DEF
    },
    Def {
        qmk_id: "QK_LEADER",
        label: "Leader",
        c_export_id: Some("QK_LEAD"),
        tooltip: Some("Begins a leader sequence"),
        tooltip_key: Some("keycodeTooltip.QK_LEADER"),
        alias: &["QK_LEAD"],
        ..DEF
    },
    Def {
        qmk_id: "SH_TOGG",
        label: "SH\nToggle",
        tooltip: Some("Toggle swap hands"),
        tooltip_key: Some("keycodeTooltip.SH_TOGG"),
        ..DEF
    },
    Def {
        qmk_id: "SH_TT",
        label: "SH\nTT",
        tooltip: Some("Momentary swap when held, toggle when tapped"),
        tooltip_key: Some("keycodeTooltip.SH_TT"),
        ..DEF
    },
    Def {
        qmk_id: "SH_MON",
        label: "SH\nMOn",
        tooltip: Some("Momentary swap hands on"),
        tooltip_key: Some("keycodeTooltip.SH_MON"),
        ..DEF
    },
    Def {
        qmk_id: "SH_MOFF",
        label: "SH\nMOff",
        tooltip: Some("Momentary swap hands off"),
        tooltip_key: Some("keycodeTooltip.SH_MOFF"),
        ..DEF
    },
    Def {
        qmk_id: "SH_OFF",
        label: "SH\nOff",
        tooltip: Some("Turn off swap hands"),
        tooltip_key: Some("keycodeTooltip.SH_OFF"),
        ..DEF
    },
    Def {
        qmk_id: "SH_ON",
        label: "SH\nOn",
        tooltip: Some("Turn on swap hands"),
        tooltip_key: Some("keycodeTooltip.SH_ON"),
        ..DEF
    },
    Def {
        qmk_id: "SH_OS",
        label: "SH\nOS",
        tooltip: Some("One-shot swap hands"),
        tooltip_key: Some("keycodeTooltip.SH_OS"),
        ..DEF
    },
    Def {
        qmk_id: "SH_T(kc)",
        label: "SH_T\n(kc)",
        tooltip: Some("Swap hands when held, kc when tapped"),
        tooltip_key: Some("keycodeTooltip.SH_T_kc"),
        masked: true,
        ..DEF
    },
    Def {
        qmk_id: "BL_TOGG",
        label: "BL\nToggle",
        tooltip: Some("Turn the backlight on or off"),
        tooltip_key: Some("keycodeTooltip.BL_TOGG"),
        ..DEF
    },
    Def {
        qmk_id: "BL_STEP",
        label: "BL\nCycle",
        tooltip: Some("Cycle through backlight levels"),
        tooltip_key: Some("keycodeTooltip.BL_STEP"),
        ..DEF
    },
    Def {
        qmk_id: "BL_BRTG",
        label: "BL\nBreath",
        tooltip: Some("Toggle backlight breathing"),
        tooltip_key: Some("keycodeTooltip.BL_BRTG"),
        ..DEF
    },
    Def {
        qmk_id: "BL_ON",
        label: "BL On",
        tooltip: Some("Set the backlight to max brightness"),
        tooltip_key: Some("keycodeTooltip.BL_ON"),
        ..DEF
    },
    Def {
        qmk_id: "BL_OFF",
        label: "BL Off",
        tooltip: Some("Turn the backlight off"),
        tooltip_key: Some("keycodeTooltip.BL_OFF"),
        ..DEF
    },
    Def {
        qmk_id: "BL_INC",
        label: "BL +",
        c_export_id: Some("BL_UP"),
        tooltip: Some("Increase the backlight level"),
        tooltip_key: Some("keycodeTooltip.BL_INC"),
        ..DEF
    },
    Def {
        qmk_id: "BL_DEC",
        label: "BL - ",
        c_export_id: Some("BL_DOWN"),
        tooltip: Some("Decrease the backlight level"),
        tooltip_key: Some("keycodeTooltip.BL_DEC"),
        ..DEF
    },
    Def {
        qmk_id: "RGB_TOG",
        label: "RGB\nToggle",
        tooltip: Some("Toggle RGB lighting on or off"),
        tooltip_key: Some("keycodeTooltip.RGB_TOG"),
        ..DEF
    },
    Def {
        qmk_id: "RGB_MOD",
        label: "RGB\nMode +",
        tooltip: Some("Next RGB mode"),
        tooltip_key: Some("keycodeTooltip.RGB_MOD"),
        ..DEF
    },
    Def {
        qmk_id: "RGB_RMOD",
        label: "RGB\nMode -",
        tooltip: Some("Previous RGB mode"),
        tooltip_key: Some("keycodeTooltip.RGB_RMOD"),
        ..DEF
    },
    Def {
        qmk_id: "RGB_HUI",
        label: "Hue +",
        tooltip: Some("Increase hue"),
        tooltip_key: Some("keycodeTooltip.RGB_HUI"),
        ..DEF
    },
    Def {
        qmk_id: "RGB_HUD",
        label: "Hue -",
        tooltip: Some("Decrease hue"),
        tooltip_key: Some("keycodeTooltip.RGB_HUD"),
        ..DEF
    },
    Def {
        qmk_id: "RGB_SAI",
        label: "Sat +",
        tooltip: Some("Increase saturation"),
        tooltip_key: Some("keycodeTooltip.RGB_SAI"),
        ..DEF
    },
    Def {
        qmk_id: "RGB_SAD",
        label: "Sat -",
        tooltip: Some("Decrease saturation"),
        tooltip_key: Some("keycodeTooltip.RGB_SAD"),
        ..DEF
    },
    Def {
        qmk_id: "RGB_VAI",
        label: "Bright +",
        tooltip: Some("Increase value"),
        tooltip_key: Some("keycodeTooltip.RGB_VAI"),
        ..DEF
    },
    Def {
        qmk_id: "RGB_VAD",
        label: "Bright -",
        tooltip: Some("Decrease value"),
        tooltip_key: Some("keycodeTooltip.RGB_VAD"),
        ..DEF
    },
    Def {
        qmk_id: "RGB_SPI",
        label: "Effect +",
        tooltip: Some("Increase RGB effect speed"),
        tooltip_key: Some("keycodeTooltip.RGB_SPI"),
        ..DEF
    },
    Def {
        qmk_id: "RGB_SPD",
        label: "Effect -",
        tooltip: Some("Decrease RGB effect speed"),
        tooltip_key: Some("keycodeTooltip.RGB_SPD"),
        ..DEF
    },
    Def {
        qmk_id: "RGB_M_P",
        label: "RGB\nMode P",
        tooltip: Some("RGB Mode: Plain"),
        tooltip_key: Some("keycodeTooltip.RGB_M_P"),
        ..DEF
    },
    Def {
        qmk_id: "RGB_M_B",
        label: "RGB\nMode B",
        tooltip: Some("RGB Mode: Breathe"),
        tooltip_key: Some("keycodeTooltip.RGB_M_B"),
        ..DEF
    },
    Def {
        qmk_id: "RGB_M_R",
        label: "RGB\nMode R",
        tooltip: Some("RGB Mode: Rainbow"),
        tooltip_key: Some("keycodeTooltip.RGB_M_R"),
        ..DEF
    },
    Def {
        qmk_id: "RGB_M_SW",
        label: "RGB\nMode SW",
        tooltip: Some("RGB Mode: Swirl"),
        tooltip_key: Some("keycodeTooltip.RGB_M_SW"),
        ..DEF
    },
    Def {
        qmk_id: "RGB_M_SN",
        label: "RGB\nMode SN",
        tooltip: Some("RGB Mode: Snake"),
        tooltip_key: Some("keycodeTooltip.RGB_M_SN"),
        ..DEF
    },
    Def {
        qmk_id: "RGB_M_K",
        label: "RGB\nMode K",
        tooltip: Some("RGB Mode: Knight Rider"),
        tooltip_key: Some("keycodeTooltip.RGB_M_K"),
        ..DEF
    },
    Def {
        qmk_id: "RGB_M_X",
        label: "RGB\nMode X",
        tooltip: Some("RGB Mode: Christmas"),
        tooltip_key: Some("keycodeTooltip.RGB_M_X"),
        ..DEF
    },
    Def {
        qmk_id: "RGB_M_G",
        label: "RGB\nMode G",
        tooltip: Some("RGB Mode: Gradient"),
        tooltip_key: Some("keycodeTooltip.RGB_M_G"),
        ..DEF
    },
    Def {
        qmk_id: "RGB_M_T",
        label: "RGB\nMode T",
        tooltip: Some("RGB Mode: Test"),
        tooltip_key: Some("keycodeTooltip.RGB_M_T"),
        ..DEF
    },
    Def {
        qmk_id: "QK_VELOCIKEY_TOGGLE",
        label: "Veloci\nkey",
        c_export_id: Some("VK_TOGG"),
        tooltip: Some("Toggle Velocikey (typing-speed-reactive lighting)"),
        tooltip_key: Some("keycodeTooltip.QK_VELOCIKEY_TOGGLE"),
        alias: &["VK_TOGG"],
        ..DEF
    },
    Def {
        qmk_id: "RM_ON",
        label: "RGBM\nOn",
        tooltip: Some("Turn on RGB Matrix"),
        tooltip_key: Some("keycodeTooltip.RM_ON"),
        ..DEF
    },
    Def {
        qmk_id: "RM_OFF",
        label: "RGBM\nOff",
        tooltip: Some("Turn off RGB Matrix"),
        tooltip_key: Some("keycodeTooltip.RM_OFF"),
        ..DEF
    },
    Def {
        qmk_id: "RM_TOGG",
        label: "RGBM\nTogg",
        tooltip: Some("Toggle RGB Matrix on or off"),
        tooltip_key: Some("keycodeTooltip.RM_TOGG"),
        ..DEF
    },
    Def {
        qmk_id: "RM_NEXT",
        label: "RGBM\nNext",
        tooltip: Some("Cycle through animations"),
        tooltip_key: Some("keycodeTooltip.RM_NEXT"),
        ..DEF
    },
    Def {
        qmk_id: "RM_PREV",
        label: "RGBM\nPrev",
        tooltip: Some("Cycle through animations in reverse"),
        tooltip_key: Some("keycodeTooltip.RM_PREV"),
        ..DEF
    },
    Def {
        qmk_id: "RM_HUEU",
        label: "RGBM\nHue +",
        tooltip: Some("Cycle through hue"),
        tooltip_key: Some("keycodeTooltip.RM_HUEU"),
        ..DEF
    },
    Def {
        qmk_id: "RM_HUED",
        label: "RGBM\nHue -",
        tooltip: Some("Cycle through hue in reverse"),
        tooltip_key: Some("keycodeTooltip.RM_HUED"),
        ..DEF
    },
    Def {
        qmk_id: "RM_SATU",
        label: "RGBM\nSat +",
        tooltip: Some("Increase the saturation"),
        tooltip_key: Some("keycodeTooltip.RM_SATU"),
        ..DEF
    },
    Def {
        qmk_id: "RM_SATD",
        label: "RGBM\nSat -",
        tooltip: Some("Decrease the saturation"),
        tooltip_key: Some("keycodeTooltip.RM_SATD"),
        ..DEF
    },
    Def {
        qmk_id: "RM_VALU",
        label: "RGBM\nBright +",
        tooltip: Some("Increase the brightness level"),
        tooltip_key: Some("keycodeTooltip.RM_VALU"),
        ..DEF
    },
    Def {
        qmk_id: "RM_VALD",
        label: "RGBM\nBright -",
        tooltip: Some("Decrease the brightness level"),
        tooltip_key: Some("keycodeTooltip.RM_VALD"),
        ..DEF
    },
    Def {
        qmk_id: "RM_SPDU",
        label: "RGBM\nSpeed +",
        tooltip: Some("Increase the animation speed"),
        tooltip_key: Some("keycodeTooltip.RM_SPDU"),
        ..DEF
    },
    Def {
        qmk_id: "RM_SPDD",
        label: "RGBM\nSpeed -",
        tooltip: Some("Decrease the animation speed"),
        tooltip_key: Some("keycodeTooltip.RM_SPDD"),
        ..DEF
    },
    Def {
        qmk_id: "LM_ON",
        label: "LED\nOn",
        tooltip: Some("Turn on LED Matrix"),
        tooltip_key: Some("keycodeTooltip.LM_ON"),
        ..DEF
    },
    Def {
        qmk_id: "LM_OFF",
        label: "LED\nOff",
        tooltip: Some("Turn off LED Matrix"),
        tooltip_key: Some("keycodeTooltip.LM_OFF"),
        ..DEF
    },
    Def {
        qmk_id: "LM_TOGG",
        label: "LED\nTogg",
        tooltip: Some("Toggle LED Matrix on or off"),
        tooltip_key: Some("keycodeTooltip.LM_TOGG"),
        ..DEF
    },
    Def {
        qmk_id: "LM_NEXT",
        label: "LED\nNext",
        tooltip: Some("Cycle through LED Matrix animations"),
        tooltip_key: Some("keycodeTooltip.LM_NEXT"),
        ..DEF
    },
    Def {
        qmk_id: "LM_PREV",
        label: "LED\nPrev",
        tooltip: Some("Cycle through LED Matrix animations in reverse"),
        tooltip_key: Some("keycodeTooltip.LM_PREV"),
        ..DEF
    },
    Def {
        qmk_id: "LM_BRIU",
        label: "LED\nBright +",
        tooltip: Some("Increase LED Matrix brightness"),
        tooltip_key: Some("keycodeTooltip.LM_BRIU"),
        ..DEF
    },
    Def {
        qmk_id: "LM_BRID",
        label: "LED\nBright -",
        tooltip: Some("Decrease LED Matrix brightness"),
        tooltip_key: Some("keycodeTooltip.LM_BRID"),
        ..DEF
    },
    Def {
        qmk_id: "LM_SPDU",
        label: "LED\nSpeed +",
        tooltip: Some("Increase LED Matrix animation speed"),
        tooltip_key: Some("keycodeTooltip.LM_SPDU"),
        ..DEF
    },
    Def {
        qmk_id: "LM_SPDD",
        label: "LED\nSpeed -",
        tooltip: Some("Decrease LED Matrix animation speed"),
        tooltip_key: Some("keycodeTooltip.LM_SPDD"),
        ..DEF
    },
    Def { qmk_id: "KC_F13", label: "F13", ..DEF },
    Def { qmk_id: "KC_F14", label: "F14", ..DEF },
    Def { qmk_id: "KC_F15", label: "F15", ..DEF },
    Def { qmk_id: "KC_F16", label: "F16", ..DEF },
    Def { qmk_id: "KC_F17", label: "F17", ..DEF },
    Def { qmk_id: "KC_F18", label: "F18", ..DEF },
    Def { qmk_id: "KC_F19", label: "F19", ..DEF },
    Def { qmk_id: "KC_F20", label: "F20", ..DEF },
    Def { qmk_id: "KC_F21", label: "F21", ..DEF },
    Def { qmk_id: "KC_F22", label: "F22", ..DEF },
    Def { qmk_id: "KC_F23", label: "F23", ..DEF },
    Def { qmk_id: "KC_F24", label: "F24", ..DEF },
    Def {
        qmk_id: "KC_PWR",
        label: "Power",
        tooltip: Some("System Power Down"),
        tooltip_key: Some("keycodeTooltip.KC_PWR"),
        alias: &["KC_SYSTEM_POWER"],
        ..DEF
    },
    Def {
        qmk_id: "KC_SLEP",
        label: "Sleep",
        tooltip: Some("System Sleep"),
        tooltip_key: Some("keycodeTooltip.KC_SLEP"),
        alias: &["KC_SYSTEM_SLEEP"],
        ..DEF
    },
    Def {
        qmk_id: "KC_WAKE",
        label: "Wake",
        tooltip: Some("System Wake"),
        tooltip_key: Some("keycodeTooltip.KC_WAKE"),
        alias: &["KC_SYSTEM_WAKE"],
        ..DEF
    },
    Def {
        qmk_id: "KC_EXEC",
        label: "Exec",
        tooltip: Some("Execute"),
        tooltip_key: Some("keycodeTooltip.KC_EXEC"),
        alias: &["KC_EXECUTE"],
        ..DEF
    },
    Def { qmk_id: "KC_HELP", label: "Help", ..DEF },
    Def { qmk_id: "KC_SLCT", label: "Select", alias: &["KC_SELECT"], ..DEF },
    Def { qmk_id: "KC_STOP", label: "Stop", ..DEF },
    Def { qmk_id: "KC_AGIN", label: "Again", alias: &["KC_AGAIN"], ..DEF },
    Def { qmk_id: "KC_UNDO", label: "Undo", ..DEF },
    Def { qmk_id: "KC_CUT", label: "Cut", ..DEF },
    Def { qmk_id: "KC_COPY", label: "Copy", ..DEF },
    Def { qmk_id: "KC_PSTE", label: "Paste", alias: &["KC_PASTE"], ..DEF },
    Def { qmk_id: "KC_FIND", label: "Find", ..DEF },
    Def {
        qmk_id: "KC_CALC",
        label: "Calc",
        tooltip: Some("Launch Calculator (Windows)"),
        tooltip_key: Some("keycodeTooltip.KC_CALC"),
        alias: &["KC_CALCULATOR"],
        ..DEF
    },
    Def {
        qmk_id: "KC_MAIL",
        label: "Mail",
        tooltip: Some("Launch Mail (Windows)"),
        tooltip_key: Some("keycodeTooltip.KC_MAIL"),
        ..DEF
    },
    Def {
        qmk_id: "KC_MSEL",
        label: "Media\nPlayer",
        tooltip: Some("Launch Media Player (Windows)"),
        tooltip_key: Some("keycodeTooltip.KC_MSEL"),
        alias: &["KC_MEDIA_SELECT"],
        ..DEF
    },
    Def {
        qmk_id: "KC_MYCM",
        label: "My\nPC",
        tooltip: Some("Launch My Computer (Windows)"),
        tooltip_key: Some("keycodeTooltip.KC_MYCM"),
        alias: &["KC_MY_COMPUTER"],
        ..DEF
    },
    Def {
        qmk_id: "KC_BRIU",
        label: "Bright.\nUp",
        tooltip: Some("Increase the brightness of screen (Laptop)"),
        tooltip_key: Some("keycodeTooltip.KC_BRIU"),
        alias: &["KC_BRIGHTNESS_UP"],
        ..DEF
    },
    Def {
        qmk_id: "KC_BRID",
        label: "Bright.\nDown",
        tooltip: Some("Decrease the brightness of screen (Laptop)"),
        tooltip_key: Some("keycodeTooltip.KC_BRID"),
        alias: &["KC_BRIGHTNESS_DOWN"],
        ..DEF
    },
    Def {
        qmk_id: "KC_WSCH",
        label: "Browser\nSearch",
        tooltip: Some("Browser Search (Windows)"),
        tooltip_key: Some("keycodeTooltip.KC_WSCH"),
        alias: &["KC_WWW_SEARCH"],
        ..DEF
    },
    Def {
        qmk_id: "KC_WHOM",
        label: "Browser\nHome",
        tooltip: Some("Browser Home (Windows)"),
        tooltip_key: Some("keycodeTooltip.KC_WHOM"),
        alias: &["KC_WWW_HOME"],
        ..DEF
    },
    Def {
        qmk_id: "KC_WBAK",
        label: "Browser\nBack",
        tooltip: Some("Browser Back (Windows)"),
        tooltip_key: Some("keycodeTooltip.KC_WBAK"),
        alias: &["KC_WWW_BACK"],
        ..DEF
    },
    Def {
        qmk_id: "KC_WFWD",
        label: "Browser\nForward",
        tooltip: Some("Browser Forward (Windows)"),
        tooltip_key: Some("keycodeTooltip.KC_WFWD"),
        alias: &["KC_WWW_FORWARD"],
        ..DEF
    },
    Def {
        qmk_id: "KC_WSTP",
        label: "Browser\nStop",
        tooltip: Some("Browser Stop (Windows)"),
        tooltip_key: Some("keycodeTooltip.KC_WSTP"),
        alias: &["KC_WWW_STOP"],
        ..DEF
    },
    Def {
        qmk_id: "KC_WREF",
        label: "Browser\nRefresh",
        tooltip: Some("Browser Refresh (Windows)"),
        tooltip_key: Some("keycodeTooltip.KC_WREF"),
        alias: &["KC_WWW_REFRESH"],
        ..DEF
    },
    Def {
        qmk_id: "KC_WFAV",
        label: "Browser\nFav.",
        tooltip: Some("Browser Favorites (Windows)"),
        tooltip_key: Some("keycodeTooltip.KC_WFAV"),
        alias: &["KC_WWW_FAVORITES"],
        ..DEF
    },
    Def {
        qmk_id: "KC_MPRV",
        label: "Media\nPrev",
        tooltip: Some("Previous Track"),
        tooltip_key: Some("keycodeTooltip.KC_MPRV"),
        alias: &["KC_MEDIA_PREV_TRACK"],
        ..DEF
    },
    Def {
        qmk_id: "KC_MNXT",
        label: "Media\nNext",
        tooltip: Some("Next Track"),
        tooltip_key: Some("keycodeTooltip.KC_MNXT"),
        alias: &["KC_MEDIA_NEXT_TRACK"],
        ..DEF
    },
    Def {
        qmk_id: "KC_MUTE",
        label: "Mute",
        tooltip: Some("Mute Audio"),
        tooltip_key: Some("keycodeTooltip.KC_MUTE"),
        alias: &["KC_AUDIO_MUTE"],
        ..DEF
    },
    Def {
        qmk_id: "KC_VOLD",
        label: "Vol -",
        tooltip: Some("Volume Down"),
        tooltip_key: Some("keycodeTooltip.KC_VOLD"),
        alias: &["KC_AUDIO_VOL_DOWN"],
        ..DEF
    },
    Def {
        qmk_id: "KC_VOLU",
        label: "Vol +",
        tooltip: Some("Volume Up"),
        tooltip_key: Some("keycodeTooltip.KC_VOLU"),
        alias: &["KC_AUDIO_VOL_UP"],
        ..DEF
    },
    Def {
        qmk_id: "KC__VOLDOWN",
        label: "Vol -\nAlt",
        c_export_id: Some("KC_KB_VOLUME_DOWN"),
        tooltip: Some("Volume Down Alternate"),
        tooltip_key: Some("keycodeTooltip.KC__VOLDOWN"),
        ..DEF
    },
    Def {
        qmk_id: "KC__VOLUP",
        label: "Vol +\nAlt",
        c_export_id: Some("KC_KB_VOLUME_UP"),
        tooltip: Some("Volume Up Alternate"),
        tooltip_key: Some("keycodeTooltip.KC__VOLUP"),
        ..DEF
    },
    Def { qmk_id: "KC_MSTP", label: "Media\nStop", alias: &["KC_MEDIA_STOP"], ..DEF },
    Def {
        qmk_id: "KC_MPLY",
        label: "Media\nPlay",
        tooltip: Some("Play/Pause"),
        tooltip_key: Some("keycodeTooltip.KC_MPLY"),
        alias: &["KC_MEDIA_PLAY_PAUSE"],
        ..DEF
    },
    Def {
        qmk_id: "KC_MRWD",
        label: "Prev\nTrack\n(macOS)",
        tooltip: Some("Previous Track / Rewind (macOS)"),
        tooltip_key: Some("keycodeTooltip.KC_MRWD"),
        alias: &["KC_MEDIA_REWIND"],
        ..DEF
    },
    Def {
        qmk_id: "KC_MFFD",
        label: "Next\nTrack\n(macOS)",
        tooltip: Some("Next Track / Fast Forward (macOS)"),
        tooltip_key: Some("keycodeTooltip.KC_MFFD"),
        alias: &["KC_MEDIA_FAST_FORWARD"],
        ..DEF
    },
    Def {
        qmk_id: "KC_EJCT",
        label: "Eject",
        tooltip: Some("Eject (macOS)"),
        tooltip_key: Some("keycodeTooltip.KC_EJCT"),
        alias: &["KC_MEDIA_EJECT"],
        ..DEF
    },
    Def {
        qmk_id: "KC_MS_U",
        label: "Mouse\nUp",
        tooltip: Some("Mouse Cursor Up"),
        tooltip_key: Some("keycodeTooltip.KC_MS_U"),
        alias: &["KC_MS_UP"],
        ..DEF
    },
    Def {
        qmk_id: "KC_MS_D",
        label: "Mouse\nDown",
        tooltip: Some("Mouse Cursor Down"),
        tooltip_key: Some("keycodeTooltip.KC_MS_D"),
        alias: &["KC_MS_DOWN"],
        ..DEF
    },
    Def {
        qmk_id: "KC_MS_L",
        label: "Mouse\nLeft",
        tooltip: Some("Mouse Cursor Left"),
        tooltip_key: Some("keycodeTooltip.KC_MS_L"),
        alias: &["KC_MS_LEFT"],
        ..DEF
    },
    Def {
        qmk_id: "KC_MS_R",
        label: "Mouse\nRight",
        tooltip: Some("Mouse Cursor Right"),
        tooltip_key: Some("keycodeTooltip.KC_MS_R"),
        alias: &["KC_MS_RIGHT"],
        ..DEF
    },
    Def {
        qmk_id: "KC_BTN1",
        label: "Mouse\n1",
        tooltip: Some("Mouse Button 1"),
        tooltip_key: Some("keycodeTooltip.KC_BTN1"),
        alias: &["KC_MS_BTN1"],
        ..DEF
    },
    Def {
        qmk_id: "KC_BTN2",
        label: "Mouse\n2",
        tooltip: Some("Mouse Button 2"),
        tooltip_key: Some("keycodeTooltip.KC_BTN2"),
        alias: &["KC_MS_BTN2"],
        ..DEF
    },
    Def {
        qmk_id: "KC_BTN3",
        label: "Mouse\n3",
        tooltip: Some("Mouse Button 3"),
        tooltip_key: Some("keycodeTooltip.KC_BTN3"),
        alias: &["KC_MS_BTN3"],
        ..DEF
    },
    Def {
        qmk_id: "KC_BTN4",
        label: "Mouse\n4",
        tooltip: Some("Mouse Button 4"),
        tooltip_key: Some("keycodeTooltip.KC_BTN4"),
        alias: &["KC_MS_BTN4"],
        ..DEF
    },
    Def {
        qmk_id: "KC_BTN5",
        label: "Mouse\n5",
        tooltip: Some("Mouse Button 5"),
        tooltip_key: Some("keycodeTooltip.KC_BTN5"),
        alias: &["KC_MS_BTN5"],
        ..DEF
    },
    Def { qmk_id: "KC_WH_U", label: "Mouse\nWheel\nUp", alias: &["KC_MS_WH_UP"], ..DEF },
    Def { qmk_id: "KC_WH_D", label: "Mouse\nWheel\nDown", alias: &["KC_MS_WH_DOWN"], ..DEF },
    Def { qmk_id: "KC_WH_L", label: "Mouse\nWheel\nLeft", alias: &["KC_MS_WH_LEFT"], ..DEF },
    Def { qmk_id: "KC_WH_R", label: "Mouse\nWheel\nRight", alias: &["KC_MS_WH_RIGHT"], ..DEF },
    Def {
        qmk_id: "KC_ACL0",
        label: "Mouse\nAccel\n0",
        tooltip: Some("Set mouse acceleration to 0"),
        tooltip_key: Some("keycodeTooltip.KC_ACL0"),
        alias: &["KC_MS_ACCEL0"],
        ..DEF
    },
    Def {
        qmk_id: "KC_ACL1",
        label: "Mouse\nAccel\n1",
        tooltip: Some("Set mouse acceleration to 1"),
        tooltip_key: Some("keycodeTooltip.KC_ACL1"),
        alias: &["KC_MS_ACCEL1"],
        ..DEF
    },
    Def {
        qmk_id: "KC_ACL2",
        label: "Mouse\nAccel\n2",
        tooltip: Some("Set mouse acceleration to 2"),
        tooltip_key: Some("keycodeTooltip.KC_ACL2"),
        alias: &["KC_MS_ACCEL2"],
        ..DEF
    },
    Def {
        qmk_id: "KC_LCAP",
        label: "Locking\nCaps",
        tooltip: Some("Locking Caps Lock"),
        tooltip_key: Some("keycodeTooltip.KC_LCAP"),
        alias: &["KC_LOCKING_CAPS"],
        ..DEF
    },
    Def {
        qmk_id: "KC_LNUM",
        label: "Locking\nNum",
        tooltip: Some("Locking Num Lock"),
        tooltip_key: Some("keycodeTooltip.KC_LNUM"),
        alias: &["KC_LOCKING_NUM"],
        ..DEF
    },
    Def {
        qmk_id: "KC_LSCR",
        label: "Locking\nScroll",
        tooltip: Some("Locking Scroll Lock"),
        tooltip_key: Some("keycodeTooltip.KC_LSCR"),
        alias: &["KC_LOCKING_SCROLL"],
        ..DEF
    },
    Def {
        qmk_id: "QK_LOCK",
        label: "Lock",
        tooltip: Some("Hold down the next key pressed until the key is pressed again"),
        tooltip_key: Some("keycodeTooltip.QK_LOCK"),
        ..DEF
    },
    Def {
        qmk_id: "JS_0",
        label: "JS\n0",
        tooltip: Some("Joystick button 0"),
        tooltip_key: Some("keycodeTooltip.joystick"),
        tooltip_params: &[("n", P::Int(0))],
        ..DEF
    },
    Def {
        qmk_id: "JS_1",
        label: "JS\n1",
        tooltip: Some("Joystick button 1"),
        tooltip_key: Some("keycodeTooltip.joystick"),
        tooltip_params: &[("n", P::Int(1))],
        ..DEF
    },
    Def {
        qmk_id: "JS_2",
        label: "JS\n2",
        tooltip: Some("Joystick button 2"),
        tooltip_key: Some("keycodeTooltip.joystick"),
        tooltip_params: &[("n", P::Int(2))],
        ..DEF
    },
    Def {
        qmk_id: "JS_3",
        label: "JS\n3",
        tooltip: Some("Joystick button 3"),
        tooltip_key: Some("keycodeTooltip.joystick"),
        tooltip_params: &[("n", P::Int(3))],
        ..DEF
    },
    Def {
        qmk_id: "JS_4",
        label: "JS\n4",
        tooltip: Some("Joystick button 4"),
        tooltip_key: Some("keycodeTooltip.joystick"),
        tooltip_params: &[("n", P::Int(4))],
        ..DEF
    },
    Def {
        qmk_id: "JS_5",
        label: "JS\n5",
        tooltip: Some("Joystick button 5"),
        tooltip_key: Some("keycodeTooltip.joystick"),
        tooltip_params: &[("n", P::Int(5))],
        ..DEF
    },
    Def {
        qmk_id: "JS_6",
        label: "JS\n6",
        tooltip: Some("Joystick button 6"),
        tooltip_key: Some("keycodeTooltip.joystick"),
        tooltip_params: &[("n", P::Int(6))],
        ..DEF
    },
    Def {
        qmk_id: "JS_7",
        label: "JS\n7",
        tooltip: Some("Joystick button 7"),
        tooltip_key: Some("keycodeTooltip.joystick"),
        tooltip_params: &[("n", P::Int(7))],
        ..DEF
    },
    Def {
        qmk_id: "JS_8",
        label: "JS\n8",
        tooltip: Some("Joystick button 8"),
        tooltip_key: Some("keycodeTooltip.joystick"),
        tooltip_params: &[("n", P::Int(8))],
        ..DEF
    },
    Def {
        qmk_id: "JS_9",
        label: "JS\n9",
        tooltip: Some("Joystick button 9"),
        tooltip_key: Some("keycodeTooltip.joystick"),
        tooltip_params: &[("n", P::Int(9))],
        ..DEF
    },
    Def {
        qmk_id: "JS_10",
        label: "JS\n10",
        tooltip: Some("Joystick button 10"),
        tooltip_key: Some("keycodeTooltip.joystick"),
        tooltip_params: &[("n", P::Int(10))],
        ..DEF
    },
    Def {
        qmk_id: "JS_11",
        label: "JS\n11",
        tooltip: Some("Joystick button 11"),
        tooltip_key: Some("keycodeTooltip.joystick"),
        tooltip_params: &[("n", P::Int(11))],
        ..DEF
    },
    Def {
        qmk_id: "JS_12",
        label: "JS\n12",
        tooltip: Some("Joystick button 12"),
        tooltip_key: Some("keycodeTooltip.joystick"),
        tooltip_params: &[("n", P::Int(12))],
        ..DEF
    },
    Def {
        qmk_id: "JS_13",
        label: "JS\n13",
        tooltip: Some("Joystick button 13"),
        tooltip_key: Some("keycodeTooltip.joystick"),
        tooltip_params: &[("n", P::Int(13))],
        ..DEF
    },
    Def {
        qmk_id: "JS_14",
        label: "JS\n14",
        tooltip: Some("Joystick button 14"),
        tooltip_key: Some("keycodeTooltip.joystick"),
        tooltip_params: &[("n", P::Int(14))],
        ..DEF
    },
    Def {
        qmk_id: "JS_15",
        label: "JS\n15",
        tooltip: Some("Joystick button 15"),
        tooltip_key: Some("keycodeTooltip.joystick"),
        tooltip_params: &[("n", P::Int(15))],
        ..DEF
    },
    Def {
        qmk_id: "JS_16",
        label: "JS\n16",
        tooltip: Some("Joystick button 16"),
        tooltip_key: Some("keycodeTooltip.joystick"),
        tooltip_params: &[("n", P::Int(16))],
        ..DEF
    },
    Def {
        qmk_id: "JS_17",
        label: "JS\n17",
        tooltip: Some("Joystick button 17"),
        tooltip_key: Some("keycodeTooltip.joystick"),
        tooltip_params: &[("n", P::Int(17))],
        ..DEF
    },
    Def {
        qmk_id: "JS_18",
        label: "JS\n18",
        tooltip: Some("Joystick button 18"),
        tooltip_key: Some("keycodeTooltip.joystick"),
        tooltip_params: &[("n", P::Int(18))],
        ..DEF
    },
    Def {
        qmk_id: "JS_19",
        label: "JS\n19",
        tooltip: Some("Joystick button 19"),
        tooltip_key: Some("keycodeTooltip.joystick"),
        tooltip_params: &[("n", P::Int(19))],
        ..DEF
    },
    Def {
        qmk_id: "JS_20",
        label: "JS\n20",
        tooltip: Some("Joystick button 20"),
        tooltip_key: Some("keycodeTooltip.joystick"),
        tooltip_params: &[("n", P::Int(20))],
        ..DEF
    },
    Def {
        qmk_id: "JS_21",
        label: "JS\n21",
        tooltip: Some("Joystick button 21"),
        tooltip_key: Some("keycodeTooltip.joystick"),
        tooltip_params: &[("n", P::Int(21))],
        ..DEF
    },
    Def {
        qmk_id: "JS_22",
        label: "JS\n22",
        tooltip: Some("Joystick button 22"),
        tooltip_key: Some("keycodeTooltip.joystick"),
        tooltip_params: &[("n", P::Int(22))],
        ..DEF
    },
    Def {
        qmk_id: "JS_23",
        label: "JS\n23",
        tooltip: Some("Joystick button 23"),
        tooltip_key: Some("keycodeTooltip.joystick"),
        tooltip_params: &[("n", P::Int(23))],
        ..DEF
    },
    Def {
        qmk_id: "JS_24",
        label: "JS\n24",
        tooltip: Some("Joystick button 24"),
        tooltip_key: Some("keycodeTooltip.joystick"),
        tooltip_params: &[("n", P::Int(24))],
        ..DEF
    },
    Def {
        qmk_id: "JS_25",
        label: "JS\n25",
        tooltip: Some("Joystick button 25"),
        tooltip_key: Some("keycodeTooltip.joystick"),
        tooltip_params: &[("n", P::Int(25))],
        ..DEF
    },
    Def {
        qmk_id: "JS_26",
        label: "JS\n26",
        tooltip: Some("Joystick button 26"),
        tooltip_key: Some("keycodeTooltip.joystick"),
        tooltip_params: &[("n", P::Int(26))],
        ..DEF
    },
    Def {
        qmk_id: "JS_27",
        label: "JS\n27",
        tooltip: Some("Joystick button 27"),
        tooltip_key: Some("keycodeTooltip.joystick"),
        tooltip_params: &[("n", P::Int(27))],
        ..DEF
    },
    Def {
        qmk_id: "JS_28",
        label: "JS\n28",
        tooltip: Some("Joystick button 28"),
        tooltip_key: Some("keycodeTooltip.joystick"),
        tooltip_params: &[("n", P::Int(28))],
        ..DEF
    },
    Def {
        qmk_id: "JS_29",
        label: "JS\n29",
        tooltip: Some("Joystick button 29"),
        tooltip_key: Some("keycodeTooltip.joystick"),
        tooltip_params: &[("n", P::Int(29))],
        ..DEF
    },
    Def {
        qmk_id: "JS_30",
        label: "JS\n30",
        tooltip: Some("Joystick button 30"),
        tooltip_key: Some("keycodeTooltip.joystick"),
        tooltip_params: &[("n", P::Int(30))],
        ..DEF
    },
    Def {
        qmk_id: "JS_31",
        label: "JS\n31",
        tooltip: Some("Joystick button 31"),
        tooltip_key: Some("keycodeTooltip.joystick"),
        tooltip_params: &[("n", P::Int(31))],
        ..DEF
    },
    Def {
        qmk_id: "DYN_REC_START1",
        label: "DM1\nRec",
        c_export_id: Some("DM_REC1"),
        tooltip: Some("Dynamic Macro 1 Rec Start"),
        tooltip_key: Some("keycodeTooltip.DYN_REC_START1"),
        alias: &["DM_REC1"],
        ..DEF
    },
    Def {
        qmk_id: "DYN_REC_START2",
        label: "DM2\nRec",
        c_export_id: Some("DM_REC2"),
        tooltip: Some("Dynamic Macro 2 Rec Start"),
        tooltip_key: Some("keycodeTooltip.DYN_REC_START2"),
        alias: &["DM_REC2"],
        ..DEF
    },
    Def {
        qmk_id: "DYN_REC_STOP",
        label: "DM Rec\nStop",
        c_export_id: Some("DM_RSTP"),
        tooltip: Some("Dynamic Macro Rec Stop"),
        tooltip_key: Some("keycodeTooltip.DYN_REC_STOP"),
        alias: &["DM_RSTP"],
        ..DEF
    },
    Def {
        qmk_id: "DYN_MACRO_PLAY1",
        label: "DM1\nPlay",
        c_export_id: Some("DM_PLY1"),
        tooltip: Some("Dynamic Macro 1 Play"),
        tooltip_key: Some("keycodeTooltip.DYN_MACRO_PLAY1"),
        alias: &["DM_PLY1"],
        ..DEF
    },
    Def {
        qmk_id: "DYN_MACRO_PLAY2",
        label: "DM2\nPlay",
        c_export_id: Some("DM_PLY2"),
        tooltip: Some("Dynamic Macro 2 Play"),
        tooltip_key: Some("keycodeTooltip.DYN_MACRO_PLAY2"),
        alias: &["DM_PLY2"],
        ..DEF
    },
    Def {
        qmk_id: "MI_C",
        label: "MI\nC",
        tooltip: Some("Midi send note C"),
        tooltip_key: Some("keycodeTooltip.MI_C"),
        ..DEF
    },
    Def {
        qmk_id: "MI_Cs",
        label: "MI\nC#/Db",
        tooltip: Some("Midi send note C#/Db"),
        tooltip_key: Some("keycodeTooltip.MI_Cs"),
        alias: &["MI_Db"],
        ..DEF
    },
    Def {
        qmk_id: "MI_D",
        label: "MI\nD",
        tooltip: Some("Midi send note D"),
        tooltip_key: Some("keycodeTooltip.MI_D"),
        ..DEF
    },
    Def {
        qmk_id: "MI_Ds",
        label: "MI\nD#/Eb",
        tooltip: Some("Midi send note D#/Eb"),
        tooltip_key: Some("keycodeTooltip.MI_Ds"),
        alias: &["MI_Eb"],
        ..DEF
    },
    Def {
        qmk_id: "MI_E",
        label: "MI\nE",
        tooltip: Some("Midi send note E"),
        tooltip_key: Some("keycodeTooltip.MI_E"),
        ..DEF
    },
    Def {
        qmk_id: "MI_F",
        label: "MI\nF",
        tooltip: Some("Midi send note F"),
        tooltip_key: Some("keycodeTooltip.MI_F"),
        ..DEF
    },
    Def {
        qmk_id: "MI_Fs",
        label: "MI\nF#/Gb",
        tooltip: Some("Midi send note F#/Gb"),
        tooltip_key: Some("keycodeTooltip.MI_Fs"),
        alias: &["MI_Gb"],
        ..DEF
    },
    Def {
        qmk_id: "MI_G",
        label: "MI\nG",
        tooltip: Some("Midi send note G"),
        tooltip_key: Some("keycodeTooltip.MI_G"),
        ..DEF
    },
    Def {
        qmk_id: "MI_Gs",
        label: "MI\nG#/Ab",
        tooltip: Some("Midi send note G#/Ab"),
        tooltip_key: Some("keycodeTooltip.MI_Gs"),
        alias: &["MI_Ab"],
        ..DEF
    },
    Def {
        qmk_id: "MI_A",
        label: "MI\nA",
        tooltip: Some("Midi send note A"),
        tooltip_key: Some("keycodeTooltip.MI_A"),
        ..DEF
    },
    Def {
        qmk_id: "MI_As",
        label: "MI\nA#/Bb",
        tooltip: Some("Midi send note A#/Bb"),
        tooltip_key: Some("keycodeTooltip.MI_As"),
        alias: &["MI_Bb"],
        ..DEF
    },
    Def {
        qmk_id: "MI_B",
        label: "MI\nB",
        tooltip: Some("Midi send note B"),
        tooltip_key: Some("keycodeTooltip.MI_B"),
        ..DEF
    },
    Def {
        qmk_id: "MI_C_1",
        label: "MI\nC1",
        c_export_id: Some("MI_C1"),
        tooltip: Some("Midi send note C1"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("C")), ("octave", P::Int(1))],
        ..DEF
    },
    Def {
        qmk_id: "MI_Cs_1",
        label: "MI\nCs1",
        c_export_id: Some("MI_Cs1"),
        tooltip: Some("Midi send note Cs1"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("Cs")), ("octave", P::Int(1))],
        ..DEF
    },
    Def {
        qmk_id: "MI_D_1",
        label: "MI\nD1",
        c_export_id: Some("MI_D1"),
        tooltip: Some("Midi send note D1"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("D")), ("octave", P::Int(1))],
        ..DEF
    },
    Def {
        qmk_id: "MI_Ds_1",
        label: "MI\nDs1",
        c_export_id: Some("MI_Ds1"),
        tooltip: Some("Midi send note Ds1"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("Ds")), ("octave", P::Int(1))],
        ..DEF
    },
    Def {
        qmk_id: "MI_E_1",
        label: "MI\nE1",
        c_export_id: Some("MI_E1"),
        tooltip: Some("Midi send note E1"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("E")), ("octave", P::Int(1))],
        ..DEF
    },
    Def {
        qmk_id: "MI_F_1",
        label: "MI\nF1",
        c_export_id: Some("MI_F1"),
        tooltip: Some("Midi send note F1"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("F")), ("octave", P::Int(1))],
        ..DEF
    },
    Def {
        qmk_id: "MI_Fs_1",
        label: "MI\nFs1",
        c_export_id: Some("MI_Fs1"),
        tooltip: Some("Midi send note Fs1"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("Fs")), ("octave", P::Int(1))],
        ..DEF
    },
    Def {
        qmk_id: "MI_G_1",
        label: "MI\nG1",
        c_export_id: Some("MI_G1"),
        tooltip: Some("Midi send note G1"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("G")), ("octave", P::Int(1))],
        ..DEF
    },
    Def {
        qmk_id: "MI_Gs_1",
        label: "MI\nGs1",
        c_export_id: Some("MI_Gs1"),
        tooltip: Some("Midi send note Gs1"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("Gs")), ("octave", P::Int(1))],
        ..DEF
    },
    Def {
        qmk_id: "MI_A_1",
        label: "MI\nA1",
        c_export_id: Some("MI_A1"),
        tooltip: Some("Midi send note A1"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("A")), ("octave", P::Int(1))],
        ..DEF
    },
    Def {
        qmk_id: "MI_As_1",
        label: "MI\nAs1",
        c_export_id: Some("MI_As1"),
        tooltip: Some("Midi send note As1"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("As")), ("octave", P::Int(1))],
        ..DEF
    },
    Def {
        qmk_id: "MI_B_1",
        label: "MI\nB1",
        c_export_id: Some("MI_B1"),
        tooltip: Some("Midi send note B1"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("B")), ("octave", P::Int(1))],
        ..DEF
    },
    Def {
        qmk_id: "MI_C_2",
        label: "MI\nC2",
        c_export_id: Some("MI_C2"),
        tooltip: Some("Midi send note C2"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("C")), ("octave", P::Int(2))],
        ..DEF
    },
    Def {
        qmk_id: "MI_Cs_2",
        label: "MI\nCs2",
        c_export_id: Some("MI_Cs2"),
        tooltip: Some("Midi send note Cs2"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("Cs")), ("octave", P::Int(2))],
        ..DEF
    },
    Def {
        qmk_id: "MI_D_2",
        label: "MI\nD2",
        c_export_id: Some("MI_D2"),
        tooltip: Some("Midi send note D2"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("D")), ("octave", P::Int(2))],
        ..DEF
    },
    Def {
        qmk_id: "MI_Ds_2",
        label: "MI\nDs2",
        c_export_id: Some("MI_Ds2"),
        tooltip: Some("Midi send note Ds2"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("Ds")), ("octave", P::Int(2))],
        ..DEF
    },
    Def {
        qmk_id: "MI_E_2",
        label: "MI\nE2",
        c_export_id: Some("MI_E2"),
        tooltip: Some("Midi send note E2"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("E")), ("octave", P::Int(2))],
        ..DEF
    },
    Def {
        qmk_id: "MI_F_2",
        label: "MI\nF2",
        c_export_id: Some("MI_F2"),
        tooltip: Some("Midi send note F2"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("F")), ("octave", P::Int(2))],
        ..DEF
    },
    Def {
        qmk_id: "MI_Fs_2",
        label: "MI\nFs2",
        c_export_id: Some("MI_Fs2"),
        tooltip: Some("Midi send note Fs2"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("Fs")), ("octave", P::Int(2))],
        ..DEF
    },
    Def {
        qmk_id: "MI_G_2",
        label: "MI\nG2",
        c_export_id: Some("MI_G2"),
        tooltip: Some("Midi send note G2"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("G")), ("octave", P::Int(2))],
        ..DEF
    },
    Def {
        qmk_id: "MI_Gs_2",
        label: "MI\nGs2",
        c_export_id: Some("MI_Gs2"),
        tooltip: Some("Midi send note Gs2"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("Gs")), ("octave", P::Int(2))],
        ..DEF
    },
    Def {
        qmk_id: "MI_A_2",
        label: "MI\nA2",
        c_export_id: Some("MI_A2"),
        tooltip: Some("Midi send note A2"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("A")), ("octave", P::Int(2))],
        ..DEF
    },
    Def {
        qmk_id: "MI_As_2",
        label: "MI\nAs2",
        c_export_id: Some("MI_As2"),
        tooltip: Some("Midi send note As2"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("As")), ("octave", P::Int(2))],
        ..DEF
    },
    Def {
        qmk_id: "MI_B_2",
        label: "MI\nB2",
        c_export_id: Some("MI_B2"),
        tooltip: Some("Midi send note B2"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("B")), ("octave", P::Int(2))],
        ..DEF
    },
    Def {
        qmk_id: "MI_C_3",
        label: "MI\nC3",
        c_export_id: Some("MI_C3"),
        tooltip: Some("Midi send note C3"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("C")), ("octave", P::Int(3))],
        ..DEF
    },
    Def {
        qmk_id: "MI_Cs_3",
        label: "MI\nCs3",
        c_export_id: Some("MI_Cs3"),
        tooltip: Some("Midi send note Cs3"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("Cs")), ("octave", P::Int(3))],
        ..DEF
    },
    Def {
        qmk_id: "MI_D_3",
        label: "MI\nD3",
        c_export_id: Some("MI_D3"),
        tooltip: Some("Midi send note D3"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("D")), ("octave", P::Int(3))],
        ..DEF
    },
    Def {
        qmk_id: "MI_Ds_3",
        label: "MI\nDs3",
        c_export_id: Some("MI_Ds3"),
        tooltip: Some("Midi send note Ds3"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("Ds")), ("octave", P::Int(3))],
        ..DEF
    },
    Def {
        qmk_id: "MI_E_3",
        label: "MI\nE3",
        c_export_id: Some("MI_E3"),
        tooltip: Some("Midi send note E3"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("E")), ("octave", P::Int(3))],
        ..DEF
    },
    Def {
        qmk_id: "MI_F_3",
        label: "MI\nF3",
        c_export_id: Some("MI_F3"),
        tooltip: Some("Midi send note F3"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("F")), ("octave", P::Int(3))],
        ..DEF
    },
    Def {
        qmk_id: "MI_Fs_3",
        label: "MI\nFs3",
        c_export_id: Some("MI_Fs3"),
        tooltip: Some("Midi send note Fs3"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("Fs")), ("octave", P::Int(3))],
        ..DEF
    },
    Def {
        qmk_id: "MI_G_3",
        label: "MI\nG3",
        c_export_id: Some("MI_G3"),
        tooltip: Some("Midi send note G3"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("G")), ("octave", P::Int(3))],
        ..DEF
    },
    Def {
        qmk_id: "MI_Gs_3",
        label: "MI\nGs3",
        c_export_id: Some("MI_Gs3"),
        tooltip: Some("Midi send note Gs3"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("Gs")), ("octave", P::Int(3))],
        ..DEF
    },
    Def {
        qmk_id: "MI_A_3",
        label: "MI\nA3",
        c_export_id: Some("MI_A3"),
        tooltip: Some("Midi send note A3"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("A")), ("octave", P::Int(3))],
        ..DEF
    },
    Def {
        qmk_id: "MI_As_3",
        label: "MI\nAs3",
        c_export_id: Some("MI_As3"),
        tooltip: Some("Midi send note As3"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("As")), ("octave", P::Int(3))],
        ..DEF
    },
    Def {
        qmk_id: "MI_B_3",
        label: "MI\nB3",
        c_export_id: Some("MI_B3"),
        tooltip: Some("Midi send note B3"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("B")), ("octave", P::Int(3))],
        ..DEF
    },
    Def {
        qmk_id: "MI_C_4",
        label: "MI\nC4",
        c_export_id: Some("MI_C4"),
        tooltip: Some("Midi send note C4"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("C")), ("octave", P::Int(4))],
        ..DEF
    },
    Def {
        qmk_id: "MI_Cs_4",
        label: "MI\nCs4",
        c_export_id: Some("MI_Cs4"),
        tooltip: Some("Midi send note Cs4"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("Cs")), ("octave", P::Int(4))],
        ..DEF
    },
    Def {
        qmk_id: "MI_D_4",
        label: "MI\nD4",
        c_export_id: Some("MI_D4"),
        tooltip: Some("Midi send note D4"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("D")), ("octave", P::Int(4))],
        ..DEF
    },
    Def {
        qmk_id: "MI_Ds_4",
        label: "MI\nDs4",
        c_export_id: Some("MI_Ds4"),
        tooltip: Some("Midi send note Ds4"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("Ds")), ("octave", P::Int(4))],
        ..DEF
    },
    Def {
        qmk_id: "MI_E_4",
        label: "MI\nE4",
        c_export_id: Some("MI_E4"),
        tooltip: Some("Midi send note E4"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("E")), ("octave", P::Int(4))],
        ..DEF
    },
    Def {
        qmk_id: "MI_F_4",
        label: "MI\nF4",
        c_export_id: Some("MI_F4"),
        tooltip: Some("Midi send note F4"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("F")), ("octave", P::Int(4))],
        ..DEF
    },
    Def {
        qmk_id: "MI_Fs_4",
        label: "MI\nFs4",
        c_export_id: Some("MI_Fs4"),
        tooltip: Some("Midi send note Fs4"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("Fs")), ("octave", P::Int(4))],
        ..DEF
    },
    Def {
        qmk_id: "MI_G_4",
        label: "MI\nG4",
        c_export_id: Some("MI_G4"),
        tooltip: Some("Midi send note G4"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("G")), ("octave", P::Int(4))],
        ..DEF
    },
    Def {
        qmk_id: "MI_Gs_4",
        label: "MI\nGs4",
        c_export_id: Some("MI_Gs4"),
        tooltip: Some("Midi send note Gs4"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("Gs")), ("octave", P::Int(4))],
        ..DEF
    },
    Def {
        qmk_id: "MI_A_4",
        label: "MI\nA4",
        c_export_id: Some("MI_A4"),
        tooltip: Some("Midi send note A4"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("A")), ("octave", P::Int(4))],
        ..DEF
    },
    Def {
        qmk_id: "MI_As_4",
        label: "MI\nAs4",
        c_export_id: Some("MI_As4"),
        tooltip: Some("Midi send note As4"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("As")), ("octave", P::Int(4))],
        ..DEF
    },
    Def {
        qmk_id: "MI_B_4",
        label: "MI\nB4",
        c_export_id: Some("MI_B4"),
        tooltip: Some("Midi send note B4"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("B")), ("octave", P::Int(4))],
        ..DEF
    },
    Def {
        qmk_id: "MI_C_5",
        label: "MI\nC5",
        c_export_id: Some("MI_C5"),
        tooltip: Some("Midi send note C5"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("C")), ("octave", P::Int(5))],
        ..DEF
    },
    Def {
        qmk_id: "MI_Cs_5",
        label: "MI\nCs5",
        c_export_id: Some("MI_Cs5"),
        tooltip: Some("Midi send note Cs5"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("Cs")), ("octave", P::Int(5))],
        ..DEF
    },
    Def {
        qmk_id: "MI_D_5",
        label: "MI\nD5",
        c_export_id: Some("MI_D5"),
        tooltip: Some("Midi send note D5"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("D")), ("octave", P::Int(5))],
        ..DEF
    },
    Def {
        qmk_id: "MI_Ds_5",
        label: "MI\nDs5",
        c_export_id: Some("MI_Ds5"),
        tooltip: Some("Midi send note Ds5"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("Ds")), ("octave", P::Int(5))],
        ..DEF
    },
    Def {
        qmk_id: "MI_E_5",
        label: "MI\nE5",
        c_export_id: Some("MI_E5"),
        tooltip: Some("Midi send note E5"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("E")), ("octave", P::Int(5))],
        ..DEF
    },
    Def {
        qmk_id: "MI_F_5",
        label: "MI\nF5",
        c_export_id: Some("MI_F5"),
        tooltip: Some("Midi send note F5"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("F")), ("octave", P::Int(5))],
        ..DEF
    },
    Def {
        qmk_id: "MI_Fs_5",
        label: "MI\nFs5",
        c_export_id: Some("MI_Fs5"),
        tooltip: Some("Midi send note Fs5"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("Fs")), ("octave", P::Int(5))],
        ..DEF
    },
    Def {
        qmk_id: "MI_G_5",
        label: "MI\nG5",
        c_export_id: Some("MI_G5"),
        tooltip: Some("Midi send note G5"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("G")), ("octave", P::Int(5))],
        ..DEF
    },
    Def {
        qmk_id: "MI_Gs_5",
        label: "MI\nGs5",
        c_export_id: Some("MI_Gs5"),
        tooltip: Some("Midi send note Gs5"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("Gs")), ("octave", P::Int(5))],
        ..DEF
    },
    Def {
        qmk_id: "MI_A_5",
        label: "MI\nA5",
        c_export_id: Some("MI_A5"),
        tooltip: Some("Midi send note A5"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("A")), ("octave", P::Int(5))],
        ..DEF
    },
    Def {
        qmk_id: "MI_As_5",
        label: "MI\nAs5",
        c_export_id: Some("MI_As5"),
        tooltip: Some("Midi send note As5"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("As")), ("octave", P::Int(5))],
        ..DEF
    },
    Def {
        qmk_id: "MI_B_5",
        label: "MI\nB5",
        c_export_id: Some("MI_B5"),
        tooltip: Some("Midi send note B5"),
        tooltip_key: Some("keycodeTooltip.midiNote"),
        tooltip_params: &[("note", P::Text("B")), ("octave", P::Int(5))],
        ..DEF
    },
    Def {
        qmk_id: "MI_ALLOFF",
        label: "MI\nNotesOff",
        c_export_id: Some("MI_AOFF"),
        tooltip: Some("Midi send all notes OFF"),
        tooltip_key: Some("keycodeTooltip.MI_ALLOFF"),
        ..DEF
    },
    Def {
        qmk_id: "MI_OCT_N2",
        label: "MI\nOct-2",
        c_export_id: Some("MI_OCN2"),
        tooltip: Some("Midi set octave to -2"),
        tooltip_key: Some("keycodeTooltip.MI_OCT_N2"),
        ..DEF
    },
    Def {
        qmk_id: "MI_OCT_N1",
        label: "MI\nOct-1",
        c_export_id: Some("MI_OCN1"),
        tooltip: Some("Midi set octave to -1"),
        tooltip_key: Some("keycodeTooltip.MI_OCT_N1"),
        ..DEF
    },
    Def {
        qmk_id: "MI_OCT_0",
        label: "MI\nOct0",
        c_export_id: Some("MI_OC0"),
        tooltip: Some("Midi set octave to 0"),
        tooltip_key: Some("keycodeTooltip.MI_OCT_0"),
        ..DEF
    },
    Def {
        qmk_id: "MI_OCT_1",
        label: "MI\nOct+1",
        c_export_id: Some("MI_OC1"),
        tooltip: Some("Midi set octave to 1"),
        tooltip_key: Some("keycodeTooltip.MI_OCT_1"),
        ..DEF
    },
    Def {
        qmk_id: "MI_OCT_2",
        label: "MI\nOct+2",
        c_export_id: Some("MI_OC2"),
        tooltip: Some("Midi set octave to 2"),
        tooltip_key: Some("keycodeTooltip.MI_OCT_2"),
        ..DEF
    },
    Def {
        qmk_id: "MI_OCT_3",
        label: "MI\nOct+3",
        c_export_id: Some("MI_OC3"),
        tooltip: Some("Midi set octave to 3"),
        tooltip_key: Some("keycodeTooltip.MI_OCT_3"),
        ..DEF
    },
    Def {
        qmk_id: "MI_OCT_4",
        label: "MI\nOct+4",
        c_export_id: Some("MI_OC4"),
        tooltip: Some("Midi set octave to 4"),
        tooltip_key: Some("keycodeTooltip.MI_OCT_4"),
        ..DEF
    },
    Def {
        qmk_id: "MI_OCT_5",
        label: "MI\nOct+5",
        c_export_id: Some("MI_OC5"),
        tooltip: Some("Midi set octave to 5"),
        tooltip_key: Some("keycodeTooltip.MI_OCT_5"),
        ..DEF
    },
    Def {
        qmk_id: "MI_OCT_6",
        label: "MI\nOct+6",
        c_export_id: Some("MI_OC6"),
        tooltip: Some("Midi set octave to 6"),
        tooltip_key: Some("keycodeTooltip.MI_OCT_6"),
        ..DEF
    },
    Def {
        qmk_id: "MI_OCT_7",
        label: "MI\nOct+7",
        c_export_id: Some("MI_OC7"),
        tooltip: Some("Midi set octave to 7"),
        tooltip_key: Some("keycodeTooltip.MI_OCT_7"),
        ..DEF
    },
    Def {
        qmk_id: "MI_OCTD",
        label: "MI\nOctDN",
        tooltip: Some("Midi move down an octave"),
        tooltip_key: Some("keycodeTooltip.MI_OCTD"),
        ..DEF
    },
    Def {
        qmk_id: "MI_OCTU",
        label: "MI\nOctUP",
        tooltip: Some("Midi move up an octave"),
        tooltip_key: Some("keycodeTooltip.MI_OCTU"),
        ..DEF
    },
    Def {
        qmk_id: "MI_TRNS_N6",
        label: "MI\nTrans-6",
        c_export_id: Some("MI_TRN6"),
        tooltip: Some("Midi set transposition to -6 semitones"),
        tooltip_key: Some("keycodeTooltip.midiTranspose"),
        tooltip_params: &[("n", P::Int(-6))],
        ..DEF
    },
    Def {
        qmk_id: "MI_TRNS_N5",
        label: "MI\nTrans-5",
        c_export_id: Some("MI_TRN5"),
        tooltip: Some("Midi set transposition to -5 semitones"),
        tooltip_key: Some("keycodeTooltip.midiTranspose"),
        tooltip_params: &[("n", P::Int(-5))],
        ..DEF
    },
    Def {
        qmk_id: "MI_TRNS_N4",
        label: "MI\nTrans-4",
        c_export_id: Some("MI_TRN4"),
        tooltip: Some("Midi set transposition to -4 semitones"),
        tooltip_key: Some("keycodeTooltip.midiTranspose"),
        tooltip_params: &[("n", P::Int(-4))],
        ..DEF
    },
    Def {
        qmk_id: "MI_TRNS_N3",
        label: "MI\nTrans-3",
        c_export_id: Some("MI_TRN3"),
        tooltip: Some("Midi set transposition to -3 semitones"),
        tooltip_key: Some("keycodeTooltip.midiTranspose"),
        tooltip_params: &[("n", P::Int(-3))],
        ..DEF
    },
    Def {
        qmk_id: "MI_TRNS_N2",
        label: "MI\nTrans-2",
        c_export_id: Some("MI_TRN2"),
        tooltip: Some("Midi set transposition to -2 semitones"),
        tooltip_key: Some("keycodeTooltip.midiTranspose"),
        tooltip_params: &[("n", P::Int(-2))],
        ..DEF
    },
    Def {
        qmk_id: "MI_TRNS_N1",
        label: "MI\nTrans-1",
        c_export_id: Some("MI_TRN1"),
        tooltip: Some("Midi set transposition to -1 semitones"),
        tooltip_key: Some("keycodeTooltip.midiTranspose"),
        tooltip_params: &[("n", P::Int(-1))],
        ..DEF
    },
    Def {
        qmk_id: "MI_TRNS_0",
        label: "MI\nTrans0",
        c_export_id: Some("MI_TR0"),
        tooltip: Some("Midi set transposition to 0 semitones"),
        tooltip_key: Some("keycodeTooltip.midiTranspose"),
        tooltip_params: &[("n", P::Int(0))],
        ..DEF
    },
    Def {
        qmk_id: "MI_TRNS_1",
        label: "MI\nTrans+1",
        c_export_id: Some("MI_TR1"),
        tooltip: Some("Midi set transposition to 1 semitones"),
        tooltip_key: Some("keycodeTooltip.midiTranspose"),
        tooltip_params: &[("n", P::Int(1))],
        ..DEF
    },
    Def {
        qmk_id: "MI_TRNS_2",
        label: "MI\nTrans+2",
        c_export_id: Some("MI_TR2"),
        tooltip: Some("Midi set transposition to 2 semitones"),
        tooltip_key: Some("keycodeTooltip.midiTranspose"),
        tooltip_params: &[("n", P::Int(2))],
        ..DEF
    },
    Def {
        qmk_id: "MI_TRNS_3",
        label: "MI\nTrans+3",
        c_export_id: Some("MI_TR3"),
        tooltip: Some("Midi set transposition to 3 semitones"),
        tooltip_key: Some("keycodeTooltip.midiTranspose"),
        tooltip_params: &[("n", P::Int(3))],
        ..DEF
    },
    Def {
        qmk_id: "MI_TRNS_4",
        label: "MI\nTrans+4",
        c_export_id: Some("MI_TR4"),
        tooltip: Some("Midi set transposition to 4 semitones"),
        tooltip_key: Some("keycodeTooltip.midiTranspose"),
        tooltip_params: &[("n", P::Int(4))],
        ..DEF
    },
    Def {
        qmk_id: "MI_TRNS_5",
        label: "MI\nTrans+5",
        c_export_id: Some("MI_TR5"),
        tooltip: Some("Midi set transposition to 5 semitones"),
        tooltip_key: Some("keycodeTooltip.midiTranspose"),
        tooltip_params: &[("n", P::Int(5))],
        ..DEF
    },
    Def {
        qmk_id: "MI_TRNS_6",
        label: "MI\nTrans+6",
        c_export_id: Some("MI_TR6"),
        tooltip: Some("Midi set transposition to 6 semitones"),
        tooltip_key: Some("keycodeTooltip.midiTranspose"),
        tooltip_params: &[("n", P::Int(6))],
        ..DEF
    },
    Def {
        qmk_id: "MI_TRNSD",
        label: "MI\nTransDN",
        c_export_id: Some("MI_TRSD"),
        tooltip: Some("Midi decrease transposition"),
        tooltip_key: Some("keycodeTooltip.MI_TRNSD"),
        ..DEF
    },
    Def {
        qmk_id: "MI_TRNSU",
        label: "MI\nTransUP",
        c_export_id: Some("MI_TRSU"),
        tooltip: Some("Midi increase transposition"),
        tooltip_key: Some("keycodeTooltip.MI_TRNSU"),
        ..DEF
    },
    Def {
        qmk_id: "MI_VEL_1",
        label: "MI\nVel1",
        c_export_id: Some("MI_VL1"),
        tooltip: Some("Midi set velocity to 1"),
        tooltip_key: Some("keycodeTooltip.midiVelocity"),
        tooltip_params: &[("n", P::Int(1))],
        ..DEF
    },
    Def {
        qmk_id: "MI_VEL_2",
        label: "MI\nVel2",
        c_export_id: Some("MI_VL2"),
        tooltip: Some("Midi set velocity to 2"),
        tooltip_key: Some("keycodeTooltip.midiVelocity"),
        tooltip_params: &[("n", P::Int(2))],
        ..DEF
    },
    Def {
        qmk_id: "MI_VEL_3",
        label: "MI\nVel3",
        c_export_id: Some("MI_VL3"),
        tooltip: Some("Midi set velocity to 3"),
        tooltip_key: Some("keycodeTooltip.midiVelocity"),
        tooltip_params: &[("n", P::Int(3))],
        ..DEF
    },
    Def {
        qmk_id: "MI_VEL_4",
        label: "MI\nVel4",
        c_export_id: Some("MI_VL4"),
        tooltip: Some("Midi set velocity to 4"),
        tooltip_key: Some("keycodeTooltip.midiVelocity"),
        tooltip_params: &[("n", P::Int(4))],
        ..DEF
    },
    Def {
        qmk_id: "MI_VEL_5",
        label: "MI\nVel5",
        c_export_id: Some("MI_VL5"),
        tooltip: Some("Midi set velocity to 5"),
        tooltip_key: Some("keycodeTooltip.midiVelocity"),
        tooltip_params: &[("n", P::Int(5))],
        ..DEF
    },
    Def {
        qmk_id: "MI_VEL_6",
        label: "MI\nVel6",
        c_export_id: Some("MI_VL6"),
        tooltip: Some("Midi set velocity to 6"),
        tooltip_key: Some("keycodeTooltip.midiVelocity"),
        tooltip_params: &[("n", P::Int(6))],
        ..DEF
    },
    Def {
        qmk_id: "MI_VEL_7",
        label: "MI\nVel7",
        c_export_id: Some("MI_VL7"),
        tooltip: Some("Midi set velocity to 7"),
        tooltip_key: Some("keycodeTooltip.midiVelocity"),
        tooltip_params: &[("n", P::Int(7))],
        ..DEF
    },
    Def {
        qmk_id: "MI_VEL_8",
        label: "MI\nVel8",
        c_export_id: Some("MI_VL8"),
        tooltip: Some("Midi set velocity to 8"),
        tooltip_key: Some("keycodeTooltip.midiVelocity"),
        tooltip_params: &[("n", P::Int(8))],
        ..DEF
    },
    Def {
        qmk_id: "MI_VEL_9",
        label: "MI\nVel9",
        c_export_id: Some("MI_VL9"),
        tooltip: Some("Midi set velocity to 9"),
        tooltip_key: Some("keycodeTooltip.midiVelocity"),
        tooltip_params: &[("n", P::Int(9))],
        ..DEF
    },
    Def {
        qmk_id: "MI_VEL_10",
        label: "MI\nVel10",
        c_export_id: Some("MI_VL10"),
        tooltip: Some("Midi set velocity to 10"),
        tooltip_key: Some("keycodeTooltip.midiVelocity"),
        tooltip_params: &[("n", P::Int(10))],
        ..DEF
    },
    Def {
        qmk_id: "MI_VELD",
        label: "MI\nVelDN",
        tooltip: Some("Midi decrease velocity"),
        tooltip_key: Some("keycodeTooltip.MI_VELD"),
        ..DEF
    },
    Def {
        qmk_id: "MI_VELU",
        label: "MI\nVelUP",
        tooltip: Some("Midi increase velocity"),
        tooltip_key: Some("keycodeTooltip.MI_VELU"),
        ..DEF
    },
    Def {
        qmk_id: "MI_CH1",
        label: "MI\nCH1",
        tooltip: Some("Midi set channel to 1"),
        tooltip_key: Some("keycodeTooltip.midiChannel"),
        tooltip_params: &[("n", P::Int(1))],
        ..DEF
    },
    Def {
        qmk_id: "MI_CH2",
        label: "MI\nCH2",
        tooltip: Some("Midi set channel to 2"),
        tooltip_key: Some("keycodeTooltip.midiChannel"),
        tooltip_params: &[("n", P::Int(2))],
        ..DEF
    },
    Def {
        qmk_id: "MI_CH3",
        label: "MI\nCH3",
        tooltip: Some("Midi set channel to 3"),
        tooltip_key: Some("keycodeTooltip.midiChannel"),
        tooltip_params: &[("n", P::Int(3))],
        ..DEF
    },
    Def {
        qmk_id: "MI_CH4",
        label: "MI\nCH4",
        tooltip: Some("Midi set channel to 4"),
        tooltip_key: Some("keycodeTooltip.midiChannel"),
        tooltip_params: &[("n", P::Int(4))],
        ..DEF
    },
    Def {
        qmk_id: "MI_CH5",
        label: "MI\nCH5",
        tooltip: Some("Midi set channel to 5"),
        tooltip_key: Some("keycodeTooltip.midiChannel"),
        tooltip_params: &[("n", P::Int(5))],
        ..DEF
    },
    Def {
        qmk_id: "MI_CH6",
        label: "MI\nCH6",
        tooltip: Some("Midi set channel to 6"),
        tooltip_key: Some("keycodeTooltip.midiChannel"),
        tooltip_params: &[("n", P::Int(6))],
        ..DEF
    },
    Def {
        qmk_id: "MI_CH7",
        label: "MI\nCH7",
        tooltip: Some("Midi set channel to 7"),
        tooltip_key: Some("keycodeTooltip.midiChannel"),
        tooltip_params: &[("n", P::Int(7))],
        ..DEF
    },
    Def {
        qmk_id: "MI_CH8",
        label: "MI\nCH8",
        tooltip: Some("Midi set channel to 8"),
        tooltip_key: Some("keycodeTooltip.midiChannel"),
        tooltip_params: &[("n", P::Int(8))],
        ..DEF
    },
    Def {
        qmk_id: "MI_CH9",
        label: "MI\nCH9",
        tooltip: Some("Midi set channel to 9"),
        tooltip_key: Some("keycodeTooltip.midiChannel"),
        tooltip_params: &[("n", P::Int(9))],
        ..DEF
    },
    Def {
        qmk_id: "MI_CH10",
        label: "MI\nCH10",
        tooltip: Some("Midi set channel to 10"),
        tooltip_key: Some("keycodeTooltip.midiChannel"),
        tooltip_params: &[("n", P::Int(10))],
        ..DEF
    },
    Def {
        qmk_id: "MI_CH11",
        label: "MI\nCH11",
        tooltip: Some("Midi set channel to 11"),
        tooltip_key: Some("keycodeTooltip.midiChannel"),
        tooltip_params: &[("n", P::Int(11))],
        ..DEF
    },
    Def {
        qmk_id: "MI_CH12",
        label: "MI\nCH12",
        tooltip: Some("Midi set channel to 12"),
        tooltip_key: Some("keycodeTooltip.midiChannel"),
        tooltip_params: &[("n", P::Int(12))],
        ..DEF
    },
    Def {
        qmk_id: "MI_CH13",
        label: "MI\nCH13",
        tooltip: Some("Midi set channel to 13"),
        tooltip_key: Some("keycodeTooltip.midiChannel"),
        tooltip_params: &[("n", P::Int(13))],
        ..DEF
    },
    Def {
        qmk_id: "MI_CH14",
        label: "MI\nCH14",
        tooltip: Some("Midi set channel to 14"),
        tooltip_key: Some("keycodeTooltip.midiChannel"),
        tooltip_params: &[("n", P::Int(14))],
        ..DEF
    },
    Def {
        qmk_id: "MI_CH15",
        label: "MI\nCH15",
        tooltip: Some("Midi set channel to 15"),
        tooltip_key: Some("keycodeTooltip.midiChannel"),
        tooltip_params: &[("n", P::Int(15))],
        ..DEF
    },
    Def {
        qmk_id: "MI_CH16",
        label: "MI\nCH16",
        tooltip: Some("Midi set channel to 16"),
        tooltip_key: Some("keycodeTooltip.midiChannel"),
        tooltip_params: &[("n", P::Int(16))],
        ..DEF
    },
    Def {
        qmk_id: "MI_CHD",
        label: "MI\nCHDN",
        c_export_id: Some("MI_CHND"),
        tooltip: Some("Midi decrease channel"),
        tooltip_key: Some("keycodeTooltip.MI_CHD"),
        ..DEF
    },
    Def {
        qmk_id: "MI_CHU",
        label: "MI\nCHUP",
        c_export_id: Some("MI_CHNU"),
        tooltip: Some("Midi increase channel"),
        tooltip_key: Some("keycodeTooltip.MI_CHU"),
        ..DEF
    },
    Def {
        qmk_id: "MI_SUS",
        label: "MI\nSust",
        c_export_id: Some("MI_SUST"),
        tooltip: Some("Midi Sustain"),
        tooltip_key: Some("keycodeTooltip.MI_SUS"),
        ..DEF
    },
    Def {
        qmk_id: "MI_PORT",
        label: "MI\nPort",
        tooltip: Some("Midi Portmento"),
        tooltip_key: Some("keycodeTooltip.MI_PORT"),
        ..DEF
    },
    Def {
        qmk_id: "MI_SOST",
        label: "MI\nSost",
        tooltip: Some("Midi Sostenuto"),
        tooltip_key: Some("keycodeTooltip.MI_SOST"),
        ..DEF
    },
    Def {
        qmk_id: "MI_SOFT",
        label: "MI\nSPedal",
        tooltip: Some("Midi Soft Pedal"),
        tooltip_key: Some("keycodeTooltip.MI_SOFT"),
        ..DEF
    },
    Def {
        qmk_id: "MI_LEG",
        label: "MI\nLegat",
        tooltip: Some("Midi Legato"),
        tooltip_key: Some("keycodeTooltip.MI_LEG"),
        ..DEF
    },
    Def {
        qmk_id: "MI_MOD",
        label: "MI\nModul",
        tooltip: Some("Midi Modulation"),
        tooltip_key: Some("keycodeTooltip.MI_MOD"),
        ..DEF
    },
    Def {
        qmk_id: "MI_MODSD",
        label: "MI\nModulDN",
        c_export_id: Some("MI_MODD"),
        tooltip: Some("Midi decrease modulation speed"),
        tooltip_key: Some("keycodeTooltip.MI_MODSD"),
        ..DEF
    },
    Def {
        qmk_id: "MI_MODSU",
        label: "MI\nModulUP",
        c_export_id: Some("MI_MODU"),
        tooltip: Some("Midi increase modulation speed"),
        tooltip_key: Some("keycodeTooltip.MI_MODSU"),
        ..DEF
    },
    Def {
        qmk_id: "MI_BENDD",
        label: "MI\nBendDN",
        c_export_id: Some("MI_BNDD"),
        tooltip: Some("Midi bend pitch down"),
        tooltip_key: Some("keycodeTooltip.MI_BENDD"),
        ..DEF
    },
    Def {
        qmk_id: "MI_BENDU",
        label: "MI\nBendUP",
        c_export_id: Some("MI_BNDU"),
        tooltip: Some("Midi bend pitch up"),
        tooltip_key: Some("keycodeTooltip.MI_BENDU"),
        ..DEF
    },
    Def {
        qmk_id: "SQ_ON",
        label: "SQ\nOn",
        tooltip: Some("Sequencer on"),
        tooltip_key: Some("keycodeTooltip.SQ_ON"),
        ..DEF
    },
    Def {
        qmk_id: "SQ_OFF",
        label: "SQ\nOff",
        tooltip: Some("Sequencer off"),
        tooltip_key: Some("keycodeTooltip.SQ_OFF"),
        ..DEF
    },
    Def {
        qmk_id: "SQ_TOGG",
        label: "SQ\nToggle",
        tooltip: Some("Toggle sequencer"),
        tooltip_key: Some("keycodeTooltip.SQ_TOGG"),
        ..DEF
    },
    Def {
        qmk_id: "SQ_TMPD",
        label: "SQ\nTempo-",
        tooltip: Some("Decrease sequencer tempo"),
        tooltip_key: Some("keycodeTooltip.SQ_TMPD"),
        ..DEF
    },
    Def {
        qmk_id: "SQ_TMPU",
        label: "SQ\nTempo+",
        tooltip: Some("Increase sequencer tempo"),
        tooltip_key: Some("keycodeTooltip.SQ_TMPU"),
        ..DEF
    },
    Def {
        qmk_id: "SQ_RESD",
        label: "SQ\nRes-",
        tooltip: Some("Decrease sequencer resolution"),
        tooltip_key: Some("keycodeTooltip.SQ_RESD"),
        ..DEF
    },
    Def {
        qmk_id: "SQ_RESU",
        label: "SQ\nRes+",
        tooltip: Some("Increase sequencer resolution"),
        tooltip_key: Some("keycodeTooltip.SQ_RESU"),
        ..DEF
    },
    Def {
        qmk_id: "SQ_SALL",
        label: "SQ\nAll",
        tooltip: Some("Select all sequencer steps"),
        tooltip_key: Some("keycodeTooltip.SQ_SALL"),
        ..DEF
    },
    Def {
        qmk_id: "SQ_SCLR",
        label: "SQ\nClear",
        tooltip: Some("Clear all sequencer steps"),
        tooltip_key: Some("keycodeTooltip.SQ_SCLR"),
        ..DEF
    },
    Def { qmk_id: "TD(0)", label: "TD(0)", ..DEF },
    Def { qmk_id: "TD(1)", label: "TD(1)", ..DEF },
    Def { qmk_id: "TD(2)", label: "TD(2)", ..DEF },
    Def { qmk_id: "TD(3)", label: "TD(3)", ..DEF },
    Def { qmk_id: "TD(4)", label: "TD(4)", ..DEF },
    Def { qmk_id: "TD(5)", label: "TD(5)", ..DEF },
    Def { qmk_id: "TD(6)", label: "TD(6)", ..DEF },
    Def { qmk_id: "TD(7)", label: "TD(7)", ..DEF },
    Def { qmk_id: "TD(8)", label: "TD(8)", ..DEF },
    Def { qmk_id: "TD(9)", label: "TD(9)", ..DEF },
    Def { qmk_id: "TD(10)", label: "TD(10)", ..DEF },
    Def { qmk_id: "TD(11)", label: "TD(11)", ..DEF },
    Def { qmk_id: "TD(12)", label: "TD(12)", ..DEF },
    Def { qmk_id: "TD(13)", label: "TD(13)", ..DEF },
    Def { qmk_id: "TD(14)", label: "TD(14)", ..DEF },
    Def { qmk_id: "TD(15)", label: "TD(15)", ..DEF },
    Def { qmk_id: "TD(16)", label: "TD(16)", ..DEF },
    Def { qmk_id: "TD(17)", label: "TD(17)", ..DEF },
    Def { qmk_id: "TD(18)", label: "TD(18)", ..DEF },
    Def { qmk_id: "TD(19)", label: "TD(19)", ..DEF },
    Def { qmk_id: "TD(20)", label: "TD(20)", ..DEF },
    Def { qmk_id: "TD(21)", label: "TD(21)", ..DEF },
    Def { qmk_id: "TD(22)", label: "TD(22)", ..DEF },
    Def { qmk_id: "TD(23)", label: "TD(23)", ..DEF },
    Def { qmk_id: "TD(24)", label: "TD(24)", ..DEF },
    Def { qmk_id: "TD(25)", label: "TD(25)", ..DEF },
    Def { qmk_id: "TD(26)", label: "TD(26)", ..DEF },
    Def { qmk_id: "TD(27)", label: "TD(27)", ..DEF },
    Def { qmk_id: "TD(28)", label: "TD(28)", ..DEF },
    Def { qmk_id: "TD(29)", label: "TD(29)", ..DEF },
    Def { qmk_id: "TD(30)", label: "TD(30)", ..DEF },
    Def { qmk_id: "TD(31)", label: "TD(31)", ..DEF },
    Def { qmk_id: "TD(32)", label: "TD(32)", ..DEF },
    Def { qmk_id: "TD(33)", label: "TD(33)", ..DEF },
    Def { qmk_id: "TD(34)", label: "TD(34)", ..DEF },
    Def { qmk_id: "TD(35)", label: "TD(35)", ..DEF },
    Def { qmk_id: "TD(36)", label: "TD(36)", ..DEF },
    Def { qmk_id: "TD(37)", label: "TD(37)", ..DEF },
    Def { qmk_id: "TD(38)", label: "TD(38)", ..DEF },
    Def { qmk_id: "TD(39)", label: "TD(39)", ..DEF },
    Def { qmk_id: "TD(40)", label: "TD(40)", ..DEF },
    Def { qmk_id: "TD(41)", label: "TD(41)", ..DEF },
    Def { qmk_id: "TD(42)", label: "TD(42)", ..DEF },
    Def { qmk_id: "TD(43)", label: "TD(43)", ..DEF },
    Def { qmk_id: "TD(44)", label: "TD(44)", ..DEF },
    Def { qmk_id: "TD(45)", label: "TD(45)", ..DEF },
    Def { qmk_id: "TD(46)", label: "TD(46)", ..DEF },
    Def { qmk_id: "TD(47)", label: "TD(47)", ..DEF },
    Def { qmk_id: "TD(48)", label: "TD(48)", ..DEF },
    Def { qmk_id: "TD(49)", label: "TD(49)", ..DEF },
    Def { qmk_id: "TD(50)", label: "TD(50)", ..DEF },
    Def { qmk_id: "TD(51)", label: "TD(51)", ..DEF },
    Def { qmk_id: "TD(52)", label: "TD(52)", ..DEF },
    Def { qmk_id: "TD(53)", label: "TD(53)", ..DEF },
    Def { qmk_id: "TD(54)", label: "TD(54)", ..DEF },
    Def { qmk_id: "TD(55)", label: "TD(55)", ..DEF },
    Def { qmk_id: "TD(56)", label: "TD(56)", ..DEF },
    Def { qmk_id: "TD(57)", label: "TD(57)", ..DEF },
    Def { qmk_id: "TD(58)", label: "TD(58)", ..DEF },
    Def { qmk_id: "TD(59)", label: "TD(59)", ..DEF },
    Def { qmk_id: "TD(60)", label: "TD(60)", ..DEF },
    Def { qmk_id: "TD(61)", label: "TD(61)", ..DEF },
    Def { qmk_id: "TD(62)", label: "TD(62)", ..DEF },
    Def { qmk_id: "TD(63)", label: "TD(63)", ..DEF },
    Def { qmk_id: "TD(64)", label: "TD(64)", ..DEF },
    Def { qmk_id: "TD(65)", label: "TD(65)", ..DEF },
    Def { qmk_id: "TD(66)", label: "TD(66)", ..DEF },
    Def { qmk_id: "TD(67)", label: "TD(67)", ..DEF },
    Def { qmk_id: "TD(68)", label: "TD(68)", ..DEF },
    Def { qmk_id: "TD(69)", label: "TD(69)", ..DEF },
    Def { qmk_id: "TD(70)", label: "TD(70)", ..DEF },
    Def { qmk_id: "TD(71)", label: "TD(71)", ..DEF },
    Def { qmk_id: "TD(72)", label: "TD(72)", ..DEF },
    Def { qmk_id: "TD(73)", label: "TD(73)", ..DEF },
    Def { qmk_id: "TD(74)", label: "TD(74)", ..DEF },
    Def { qmk_id: "TD(75)", label: "TD(75)", ..DEF },
    Def { qmk_id: "TD(76)", label: "TD(76)", ..DEF },
    Def { qmk_id: "TD(77)", label: "TD(77)", ..DEF },
    Def { qmk_id: "TD(78)", label: "TD(78)", ..DEF },
    Def { qmk_id: "TD(79)", label: "TD(79)", ..DEF },
    Def { qmk_id: "TD(80)", label: "TD(80)", ..DEF },
    Def { qmk_id: "TD(81)", label: "TD(81)", ..DEF },
    Def { qmk_id: "TD(82)", label: "TD(82)", ..DEF },
    Def { qmk_id: "TD(83)", label: "TD(83)", ..DEF },
    Def { qmk_id: "TD(84)", label: "TD(84)", ..DEF },
    Def { qmk_id: "TD(85)", label: "TD(85)", ..DEF },
    Def { qmk_id: "TD(86)", label: "TD(86)", ..DEF },
    Def { qmk_id: "TD(87)", label: "TD(87)", ..DEF },
    Def { qmk_id: "TD(88)", label: "TD(88)", ..DEF },
    Def { qmk_id: "TD(89)", label: "TD(89)", ..DEF },
    Def { qmk_id: "TD(90)", label: "TD(90)", ..DEF },
    Def { qmk_id: "TD(91)", label: "TD(91)", ..DEF },
    Def { qmk_id: "TD(92)", label: "TD(92)", ..DEF },
    Def { qmk_id: "TD(93)", label: "TD(93)", ..DEF },
    Def { qmk_id: "TD(94)", label: "TD(94)", ..DEF },
    Def { qmk_id: "TD(95)", label: "TD(95)", ..DEF },
    Def { qmk_id: "TD(96)", label: "TD(96)", ..DEF },
    Def { qmk_id: "TD(97)", label: "TD(97)", ..DEF },
    Def { qmk_id: "TD(98)", label: "TD(98)", ..DEF },
    Def { qmk_id: "TD(99)", label: "TD(99)", ..DEF },
    Def { qmk_id: "TD(100)", label: "TD(100)", ..DEF },
    Def { qmk_id: "TD(101)", label: "TD(101)", ..DEF },
    Def { qmk_id: "TD(102)", label: "TD(102)", ..DEF },
    Def { qmk_id: "TD(103)", label: "TD(103)", ..DEF },
    Def { qmk_id: "TD(104)", label: "TD(104)", ..DEF },
    Def { qmk_id: "TD(105)", label: "TD(105)", ..DEF },
    Def { qmk_id: "TD(106)", label: "TD(106)", ..DEF },
    Def { qmk_id: "TD(107)", label: "TD(107)", ..DEF },
    Def { qmk_id: "TD(108)", label: "TD(108)", ..DEF },
    Def { qmk_id: "TD(109)", label: "TD(109)", ..DEF },
    Def { qmk_id: "TD(110)", label: "TD(110)", ..DEF },
    Def { qmk_id: "TD(111)", label: "TD(111)", ..DEF },
    Def { qmk_id: "TD(112)", label: "TD(112)", ..DEF },
    Def { qmk_id: "TD(113)", label: "TD(113)", ..DEF },
    Def { qmk_id: "TD(114)", label: "TD(114)", ..DEF },
    Def { qmk_id: "TD(115)", label: "TD(115)", ..DEF },
    Def { qmk_id: "TD(116)", label: "TD(116)", ..DEF },
    Def { qmk_id: "TD(117)", label: "TD(117)", ..DEF },
    Def { qmk_id: "TD(118)", label: "TD(118)", ..DEF },
    Def { qmk_id: "TD(119)", label: "TD(119)", ..DEF },
    Def { qmk_id: "TD(120)", label: "TD(120)", ..DEF },
    Def { qmk_id: "TD(121)", label: "TD(121)", ..DEF },
    Def { qmk_id: "TD(122)", label: "TD(122)", ..DEF },
    Def { qmk_id: "TD(123)", label: "TD(123)", ..DEF },
    Def { qmk_id: "TD(124)", label: "TD(124)", ..DEF },
    Def { qmk_id: "TD(125)", label: "TD(125)", ..DEF },
    Def { qmk_id: "TD(126)", label: "TD(126)", ..DEF },
    Def { qmk_id: "TD(127)", label: "TD(127)", ..DEF },
    Def { qmk_id: "TD(128)", label: "TD(128)", ..DEF },
    Def { qmk_id: "TD(129)", label: "TD(129)", ..DEF },
    Def { qmk_id: "TD(130)", label: "TD(130)", ..DEF },
    Def { qmk_id: "TD(131)", label: "TD(131)", ..DEF },
    Def { qmk_id: "TD(132)", label: "TD(132)", ..DEF },
    Def { qmk_id: "TD(133)", label: "TD(133)", ..DEF },
    Def { qmk_id: "TD(134)", label: "TD(134)", ..DEF },
    Def { qmk_id: "TD(135)", label: "TD(135)", ..DEF },
    Def { qmk_id: "TD(136)", label: "TD(136)", ..DEF },
    Def { qmk_id: "TD(137)", label: "TD(137)", ..DEF },
    Def { qmk_id: "TD(138)", label: "TD(138)", ..DEF },
    Def { qmk_id: "TD(139)", label: "TD(139)", ..DEF },
    Def { qmk_id: "TD(140)", label: "TD(140)", ..DEF },
    Def { qmk_id: "TD(141)", label: "TD(141)", ..DEF },
    Def { qmk_id: "TD(142)", label: "TD(142)", ..DEF },
    Def { qmk_id: "TD(143)", label: "TD(143)", ..DEF },
    Def { qmk_id: "TD(144)", label: "TD(144)", ..DEF },
    Def { qmk_id: "TD(145)", label: "TD(145)", ..DEF },
    Def { qmk_id: "TD(146)", label: "TD(146)", ..DEF },
    Def { qmk_id: "TD(147)", label: "TD(147)", ..DEF },
    Def { qmk_id: "TD(148)", label: "TD(148)", ..DEF },
    Def { qmk_id: "TD(149)", label: "TD(149)", ..DEF },
    Def { qmk_id: "TD(150)", label: "TD(150)", ..DEF },
    Def { qmk_id: "TD(151)", label: "TD(151)", ..DEF },
    Def { qmk_id: "TD(152)", label: "TD(152)", ..DEF },
    Def { qmk_id: "TD(153)", label: "TD(153)", ..DEF },
    Def { qmk_id: "TD(154)", label: "TD(154)", ..DEF },
    Def { qmk_id: "TD(155)", label: "TD(155)", ..DEF },
    Def { qmk_id: "TD(156)", label: "TD(156)", ..DEF },
    Def { qmk_id: "TD(157)", label: "TD(157)", ..DEF },
    Def { qmk_id: "TD(158)", label: "TD(158)", ..DEF },
    Def { qmk_id: "TD(159)", label: "TD(159)", ..DEF },
    Def { qmk_id: "TD(160)", label: "TD(160)", ..DEF },
    Def { qmk_id: "TD(161)", label: "TD(161)", ..DEF },
    Def { qmk_id: "TD(162)", label: "TD(162)", ..DEF },
    Def { qmk_id: "TD(163)", label: "TD(163)", ..DEF },
    Def { qmk_id: "TD(164)", label: "TD(164)", ..DEF },
    Def { qmk_id: "TD(165)", label: "TD(165)", ..DEF },
    Def { qmk_id: "TD(166)", label: "TD(166)", ..DEF },
    Def { qmk_id: "TD(167)", label: "TD(167)", ..DEF },
    Def { qmk_id: "TD(168)", label: "TD(168)", ..DEF },
    Def { qmk_id: "TD(169)", label: "TD(169)", ..DEF },
    Def { qmk_id: "TD(170)", label: "TD(170)", ..DEF },
    Def { qmk_id: "TD(171)", label: "TD(171)", ..DEF },
    Def { qmk_id: "TD(172)", label: "TD(172)", ..DEF },
    Def { qmk_id: "TD(173)", label: "TD(173)", ..DEF },
    Def { qmk_id: "TD(174)", label: "TD(174)", ..DEF },
    Def { qmk_id: "TD(175)", label: "TD(175)", ..DEF },
    Def { qmk_id: "TD(176)", label: "TD(176)", ..DEF },
    Def { qmk_id: "TD(177)", label: "TD(177)", ..DEF },
    Def { qmk_id: "TD(178)", label: "TD(178)", ..DEF },
    Def { qmk_id: "TD(179)", label: "TD(179)", ..DEF },
    Def { qmk_id: "TD(180)", label: "TD(180)", ..DEF },
    Def { qmk_id: "TD(181)", label: "TD(181)", ..DEF },
    Def { qmk_id: "TD(182)", label: "TD(182)", ..DEF },
    Def { qmk_id: "TD(183)", label: "TD(183)", ..DEF },
    Def { qmk_id: "TD(184)", label: "TD(184)", ..DEF },
    Def { qmk_id: "TD(185)", label: "TD(185)", ..DEF },
    Def { qmk_id: "TD(186)", label: "TD(186)", ..DEF },
    Def { qmk_id: "TD(187)", label: "TD(187)", ..DEF },
    Def { qmk_id: "TD(188)", label: "TD(188)", ..DEF },
    Def { qmk_id: "TD(189)", label: "TD(189)", ..DEF },
    Def { qmk_id: "TD(190)", label: "TD(190)", ..DEF },
    Def { qmk_id: "TD(191)", label: "TD(191)", ..DEF },
    Def { qmk_id: "TD(192)", label: "TD(192)", ..DEF },
    Def { qmk_id: "TD(193)", label: "TD(193)", ..DEF },
    Def { qmk_id: "TD(194)", label: "TD(194)", ..DEF },
    Def { qmk_id: "TD(195)", label: "TD(195)", ..DEF },
    Def { qmk_id: "TD(196)", label: "TD(196)", ..DEF },
    Def { qmk_id: "TD(197)", label: "TD(197)", ..DEF },
    Def { qmk_id: "TD(198)", label: "TD(198)", ..DEF },
    Def { qmk_id: "TD(199)", label: "TD(199)", ..DEF },
    Def { qmk_id: "TD(200)", label: "TD(200)", ..DEF },
    Def { qmk_id: "TD(201)", label: "TD(201)", ..DEF },
    Def { qmk_id: "TD(202)", label: "TD(202)", ..DEF },
    Def { qmk_id: "TD(203)", label: "TD(203)", ..DEF },
    Def { qmk_id: "TD(204)", label: "TD(204)", ..DEF },
    Def { qmk_id: "TD(205)", label: "TD(205)", ..DEF },
    Def { qmk_id: "TD(206)", label: "TD(206)", ..DEF },
    Def { qmk_id: "TD(207)", label: "TD(207)", ..DEF },
    Def { qmk_id: "TD(208)", label: "TD(208)", ..DEF },
    Def { qmk_id: "TD(209)", label: "TD(209)", ..DEF },
    Def { qmk_id: "TD(210)", label: "TD(210)", ..DEF },
    Def { qmk_id: "TD(211)", label: "TD(211)", ..DEF },
    Def { qmk_id: "TD(212)", label: "TD(212)", ..DEF },
    Def { qmk_id: "TD(213)", label: "TD(213)", ..DEF },
    Def { qmk_id: "TD(214)", label: "TD(214)", ..DEF },
    Def { qmk_id: "TD(215)", label: "TD(215)", ..DEF },
    Def { qmk_id: "TD(216)", label: "TD(216)", ..DEF },
    Def { qmk_id: "TD(217)", label: "TD(217)", ..DEF },
    Def { qmk_id: "TD(218)", label: "TD(218)", ..DEF },
    Def { qmk_id: "TD(219)", label: "TD(219)", ..DEF },
    Def { qmk_id: "TD(220)", label: "TD(220)", ..DEF },
    Def { qmk_id: "TD(221)", label: "TD(221)", ..DEF },
    Def { qmk_id: "TD(222)", label: "TD(222)", ..DEF },
    Def { qmk_id: "TD(223)", label: "TD(223)", ..DEF },
    Def { qmk_id: "TD(224)", label: "TD(224)", ..DEF },
    Def { qmk_id: "TD(225)", label: "TD(225)", ..DEF },
    Def { qmk_id: "TD(226)", label: "TD(226)", ..DEF },
    Def { qmk_id: "TD(227)", label: "TD(227)", ..DEF },
    Def { qmk_id: "TD(228)", label: "TD(228)", ..DEF },
    Def { qmk_id: "TD(229)", label: "TD(229)", ..DEF },
    Def { qmk_id: "TD(230)", label: "TD(230)", ..DEF },
    Def { qmk_id: "TD(231)", label: "TD(231)", ..DEF },
    Def { qmk_id: "TD(232)", label: "TD(232)", ..DEF },
    Def { qmk_id: "TD(233)", label: "TD(233)", ..DEF },
    Def { qmk_id: "TD(234)", label: "TD(234)", ..DEF },
    Def { qmk_id: "TD(235)", label: "TD(235)", ..DEF },
    Def { qmk_id: "TD(236)", label: "TD(236)", ..DEF },
    Def { qmk_id: "TD(237)", label: "TD(237)", ..DEF },
    Def { qmk_id: "TD(238)", label: "TD(238)", ..DEF },
    Def { qmk_id: "TD(239)", label: "TD(239)", ..DEF },
    Def { qmk_id: "TD(240)", label: "TD(240)", ..DEF },
    Def { qmk_id: "TD(241)", label: "TD(241)", ..DEF },
    Def { qmk_id: "TD(242)", label: "TD(242)", ..DEF },
    Def { qmk_id: "TD(243)", label: "TD(243)", ..DEF },
    Def { qmk_id: "TD(244)", label: "TD(244)", ..DEF },
    Def { qmk_id: "TD(245)", label: "TD(245)", ..DEF },
    Def { qmk_id: "TD(246)", label: "TD(246)", ..DEF },
    Def { qmk_id: "TD(247)", label: "TD(247)", ..DEF },
    Def { qmk_id: "TD(248)", label: "TD(248)", ..DEF },
    Def { qmk_id: "TD(249)", label: "TD(249)", ..DEF },
    Def { qmk_id: "TD(250)", label: "TD(250)", ..DEF },
    Def { qmk_id: "TD(251)", label: "TD(251)", ..DEF },
    Def { qmk_id: "TD(252)", label: "TD(252)", ..DEF },
    Def { qmk_id: "TD(253)", label: "TD(253)", ..DEF },
    Def { qmk_id: "TD(254)", label: "TD(254)", ..DEF },
    Def { qmk_id: "TD(255)", label: "TD(255)", ..DEF },
];

/// The lists that do not depend on a keyboard, as positions in
/// `STATIC_KEYCODES`.
pub(crate) static STATIC_CATEGORIES: &[(Category, &[u16])] = &[
    (
        Category::Basic,
        &[
            2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27,
            28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51,
            52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 65, 66, 67, 68, 69, 70, 71, 72, 73, 74, 75,
            76, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, 90, 91, 92, 93, 94, 95, 96, 97, 98, 99,
            100, 101, 102, 103, 104, 105, 106, 107,
        ],
    ),
    (
        Category::BasicCharacters,
        &[
            2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27,
            28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48,
        ],
    ),
    (Category::BasicEditing, &[49, 50, 51, 52, 53]),
    (Category::BasicFunction, &[73, 74, 75, 76, 77, 78, 79, 80, 81, 82, 83, 84]),
    (
        Category::BasicLetters,
        &[2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27],
    ),
    (Category::BasicLock, &[85, 86, 87]),
    (Category::BasicMods, &[54, 55, 56, 57, 58, 59, 60, 61, 62]),
    (Category::BasicNav, &[63, 64, 65, 66, 67, 68, 69, 70, 71, 72]),
    (Category::BasicNumbers, &[28, 29, 30, 31, 32, 33, 34, 35, 36, 37]),
    (Category::BasicNumpad, &[88, 89, 90, 91, 92, 93, 94, 95, 96, 97, 98, 99, 100, 101, 102, 103, 104, 105]),
    (Category::BasicSymbols, &[38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48]),
    (Category::BasicSystem, &[106, 107]),
    (
        Category::Behavior,
        &[
            260, 261, 262, 263, 264, 265, 266, 267, 268, 269, 270, 271, 272, 273, 274, 275, 276, 277, 278,
            279, 280, 281, 282, 283, 284, 285, 286, 287, 288, 289, 290, 291, 292, 293, 294, 295, 296, 297,
            298, 299, 300, 301, 302, 303, 304, 305, 306, 307, 308, 309, 310, 311, 312, 313, 314, 315, 316,
            317, 318, 319, 320, 321, 322, 323, 324, 325, 328, 329, 330, 331, 332, 333, 334, 335, 326, 327,
            336, 337, 338, 339, 340, 341, 342, 343,
        ],
    ),
    (Category::BehaviorAudio, &[290, 291, 292, 293, 294, 295, 296, 297, 298, 299, 300]),
    (Category::BehaviorAutocorrect, &[332, 333, 334]),
    (Category::BehaviorAutoshift, &[314, 315, 316, 317, 318, 319]),
    (Category::BehaviorCapsWord, &[328]),
    (Category::BehaviorCombo, &[320, 321, 322]),
    (Category::BehaviorHaptic, &[301, 302, 303, 304, 305, 306, 307, 308, 309, 310, 311, 312, 313]),
    (Category::BehaviorKeyOverride, &[323, 324, 325]),
    (Category::BehaviorLeader, &[335]),
    (
        Category::BehaviorMagic,
        &[
            260, 261, 262, 263, 264, 265, 266, 267, 268, 269, 270, 271, 272, 273, 274, 275, 276, 277, 278,
            279, 280, 281, 282, 283, 284,
        ],
    ),
    (Category::BehaviorMode, &[285, 286, 287, 288, 289]),
    (Category::BehaviorRepeat, &[326, 327]),
    (Category::BehaviorSwapHands, &[336, 337, 338, 339, 340, 341, 342]),
    (Category::BehaviorSwapHandsTap, &[343]),
    (Category::BehaviorTappingTerm, &[329, 330, 331]),
    (Category::Boot, &[146, 147, 148]),
    (
        Category::Hidden,
        &[
            650, 651, 652, 653, 654, 655, 656, 657, 658, 659, 660, 661, 662, 663, 664, 665, 666, 667, 668,
            669, 670, 671, 672, 673, 674, 675, 676, 677, 678, 679, 680, 681, 682, 683, 684, 685, 686, 687,
            688, 689, 690, 691, 692, 693, 694, 695, 696, 697, 698, 699, 700, 701, 702, 703, 704, 705, 706,
            707, 708, 709, 710, 711, 712, 713, 714, 715, 716, 717, 718, 719, 720, 721, 722, 723, 724, 725,
            726, 727, 728, 729, 730, 731, 732, 733, 734, 735, 736, 737, 738, 739, 740, 741, 742, 743, 744,
            745, 746, 747, 748, 749, 750, 751, 752, 753, 754, 755, 756, 757, 758, 759, 760, 761, 762, 763,
            764, 765, 766, 767, 768, 769, 770, 771, 772, 773, 774, 775, 776, 777, 778, 779, 780, 781, 782,
            783, 784, 785, 786, 787, 788, 789, 790, 791, 792, 793, 794, 795, 796, 797, 798, 799, 800, 801,
            802, 803, 804, 805, 806, 807, 808, 809, 810, 811, 812, 813, 814, 815, 816, 817, 818, 819, 820,
            821, 822, 823, 824, 825, 826, 827, 828, 829, 830, 831, 832, 833, 834, 835, 836, 837, 838, 839,
            840, 841, 842, 843, 844, 845, 846, 847, 848, 849, 850, 851, 852, 853, 854, 855, 856, 857, 858,
            859, 860, 861, 862, 863, 864, 865, 866, 867, 868, 869, 870, 871, 872, 873, 874, 875, 876, 877,
            878, 879, 880, 881, 882, 883, 884, 885, 886, 887, 888, 889, 890, 891, 892, 893, 894, 895, 896,
            897, 898, 899, 900, 901, 902, 903, 904, 905,
        ],
    ),
    (Category::International, &[136, 137, 138, 139, 140]),
    (Category::Iso, &[129, 130]),
    (Category::Jis, &[131, 132, 133, 134, 135]),
    (Category::Language, &[141, 142, 143, 144, 145]),
    (
        Category::Lighting,
        &[
            344, 345, 346, 347, 348, 349, 350, 351, 352, 353, 354, 355, 356, 357, 358, 359, 360, 361, 362,
            363, 364, 365, 366, 367, 368, 369, 370, 371, 372, 373, 374, 375, 376, 377, 378, 379, 380, 381,
            382, 383, 384, 385, 386, 387, 388, 389, 390, 391, 392, 393,
        ],
    ),
    (Category::LightingBl, &[344, 345, 346, 347, 348, 349, 350]),
    (Category::LightingLedMatrix, &[385, 386, 387, 388, 389, 390, 391, 392, 393]),
    (Category::LightingMatrix, &[372, 373, 374, 375, 376, 377, 378, 379, 380, 381, 382, 383, 384]),
    (
        Category::LightingRgb,
        &[
            351, 352, 353, 354, 355, 356, 357, 358, 359, 360, 361, 362, 363, 364, 365, 366, 367, 368, 369,
            370, 371,
        ],
    ),
    (Category::LmMods, &[250, 251, 252, 253, 254, 255, 256, 257, 258, 259]),
    (Category::MacroBase, &[496, 497, 498, 499, 500]),
    (
        Category::MidiAdvanced,
        &[
            574, 575, 576, 577, 578, 579, 580, 581, 582, 583, 584, 585, 586, 587, 588, 589, 590, 591, 592,
            593, 594, 595, 596, 597, 598, 599, 600, 601, 602, 603, 604, 605, 606, 607, 608, 609, 610, 611,
            612, 613, 614, 615, 616, 617, 618, 619, 620, 621, 622, 623, 624, 625, 626, 627, 628, 629, 630,
            631, 632, 633, 634, 635, 636, 637, 638, 639, 640, 641, 642, 643, 644, 645, 646, 647, 648, 649,
        ],
    ),
    (
        Category::MidiBasic,
        &[
            501, 502, 503, 504, 505, 506, 507, 508, 509, 510, 511, 512, 513, 514, 515, 516, 517, 518, 519,
            520, 521, 522, 523, 524, 525, 526, 527, 528, 529, 530, 531, 532, 533, 534, 535, 536, 537, 538,
            539, 540, 541, 542, 543, 544, 545, 546, 547, 548, 549, 550, 551, 552, 553, 554, 555, 556, 557,
            558, 559, 560, 561, 562, 563, 564, 565, 566, 567, 568, 569, 570, 571, 572, 573,
        ],
    ),
    (
        Category::MidiChannel,
        &[613, 614, 615, 616, 617, 618, 619, 620, 621, 622, 623, 624, 625, 626, 627, 628, 629, 630],
    ),
    (Category::MidiControl, &[631, 632, 633, 634, 635, 636, 637, 638, 639, 640]),
    (Category::MidiOctave, &[574, 575, 576, 577, 578, 579, 580, 581, 582, 583, 584, 585]),
    (Category::MidiSequencer, &[641, 642, 643, 644, 645, 646, 647, 648, 649]),
    (Category::MidiTranspose, &[586, 587, 588, 589, 590, 591, 592, 593, 594, 595, 596, 597, 598, 599, 600]),
    (Category::MidiVelocity, &[601, 602, 603, 604, 605, 606, 607, 608, 609, 610, 611, 612]),
    (
        Category::ModMask,
        &[
            182, 183, 184, 185, 186, 187, 188, 189, 190, 191, 192, 193, 194, 195, 196, 197, 198, 199, 200,
            201, 202, 203, 204, 205, 206, 207, 208, 209, 210, 211,
        ],
    ),
    (Category::ModOneshotCtrl, &[179, 180, 181]),
    (
        Category::ModOsm,
        &[
            149, 150, 151, 152, 153, 154, 155, 156, 157, 158, 159, 160, 161, 162, 163, 164, 165, 166, 167,
            168, 169, 170, 171, 172, 173, 174, 175, 176, 177, 178,
        ],
    ),
    (Category::ModSpecial, &[242, 243, 244, 245, 246, 247, 248, 249]),
    (
        Category::ModTap,
        &[
            212, 213, 214, 215, 216, 217, 218, 219, 220, 221, 222, 223, 224, 225, 226, 227, 228, 229, 230,
            231, 232, 233, 234, 235, 236, 237, 238, 239, 240, 241,
        ],
    ),
    (
        Category::Modifiers,
        &[
            149, 150, 151, 152, 153, 154, 155, 156, 157, 158, 159, 160, 161, 162, 163, 164, 165, 166, 167,
            168, 169, 170, 171, 172, 173, 174, 175, 176, 177, 178, 179, 180, 181, 182, 183, 184, 185, 186,
            187, 188, 189, 190, 191, 192, 193, 194, 195, 196, 197, 198, 199, 200, 201, 202, 203, 204, 205,
            206, 207, 208, 209, 210, 211, 212, 213, 214, 215, 216, 217, 218, 219, 220, 221, 222, 223, 224,
            225, 226, 227, 228, 229, 230, 231, 232, 233, 234, 235, 236, 237, 238, 239, 240, 241, 242, 243,
            244, 245, 246, 247, 248, 249,
        ],
    ),
    (
        Category::Shifted,
        &[
            108, 109, 110, 111, 112, 113, 114, 115, 116, 117, 118, 119, 120, 121, 122, 123, 124, 125, 126,
            127, 128,
        ],
    ),
    (Category::Special, &[0, 1]),
    (
        Category::System,
        &[
            394, 395, 396, 397, 398, 399, 400, 401, 402, 403, 404, 405, 406, 407, 408, 409, 410, 411, 412,
            413, 414, 415, 416, 417, 418, 419, 420, 421, 422, 423, 424, 425, 426, 427, 428, 429, 430, 431,
            432, 433, 434, 435, 436, 437, 438, 439, 440, 441, 442, 443, 444, 445, 446, 447, 448, 449, 450,
            451, 452, 453, 454, 455, 456, 457, 458, 459, 460, 461, 462, 463, 464, 465, 466, 467, 468, 469,
            470, 471, 472, 473, 474, 475, 476, 477, 478, 479, 480, 481, 482, 483, 484, 485, 486, 487, 488,
            489, 490, 491, 492, 493, 494, 495,
        ],
    ),
    (Category::SystemApp, &[419, 420, 421, 422, 423, 424]),
    (Category::SystemBrowser, &[425, 426, 427, 428, 429, 430, 431]),
    (Category::SystemControl, &[406, 407, 408, 409, 410, 411, 412, 413, 414, 415, 416, 417, 418]),
    (Category::SystemFkeys, &[394, 395, 396, 397, 398, 399, 400, 401, 402, 403, 404, 405]),
    (
        Category::SystemJoystick,
        &[
            464, 465, 466, 467, 468, 469, 470, 471, 472, 473, 474, 475, 476, 477, 478, 479, 480, 481, 482,
            483, 484, 485, 486, 487, 488, 489, 490, 491, 492, 493, 494, 495,
        ],
    ),
    (Category::SystemLock, &[460, 461, 462, 463]),
    (
        Category::SystemMouse,
        &[444, 445, 446, 447, 448, 449, 450, 451, 452, 453, 454, 455, 456, 457, 458, 459],
    ),
    (Category::SystemPlayback, &[432, 433, 434, 435, 436, 437, 438, 439, 440, 441, 442, 443]),
];
