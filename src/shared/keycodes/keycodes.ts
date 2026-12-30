// SPDX-License-Identifier: GPL-2.0-or-later
// Ported from vial-gui keycodes/keycodes.py and any_keycode.py

import type { KeycodeOptions } from './keycodes-types'
import { KEYCODE_TOOLTIP_NS, keycodeTooltipKey } from './keycodes-tooltip-key'

// --- Keycode class ---

export class Keycode {
  readonly qmkId: string
  readonly cExportId: string | undefined
  readonly label: string
  readonly tooltip: string | undefined
  readonly tooltipKey: string | undefined
  readonly tooltipParams: Record<string, string | number> | undefined
  readonly masked: boolean
  readonly printable: string | undefined
  readonly alias: string[]
  readonly requiresFeature: string | undefined
  hidden = false

  constructor(opts: KeycodeOptions) {
    this.qmkId = opts.qmkId
    this.cExportId = opts.cExportId
    this.label = opts.label
    this.tooltip = opts.tooltip
    this.tooltipKey = opts.tooltipKey
    this.tooltipParams = opts.tooltipParams
    this.masked = opts.masked ?? false
    this.printable = opts.printable
    this.alias = [this.qmkId, ...(opts.alias ?? [])]
    this.requiresFeature = opts.requiresFeature

    if (opts.recorderAlias) {
      for (const a of opts.recorderAlias) {
        if (recorderAliasToKeycode.has(a)) {
          throw new Error(
            `Misconfigured: two keycodes claim the same alias ${a}`,
          )
        }
        recorderAliasToKeycode.set(a, this)
      }
    }

    qmkIdToKeycode.set(this.qmkId, this)

    if (this.masked) {
      maskedKeycodes.add(this.qmkId.replace('(kc)', ''))
    }
  }

  isSupportedBy(supportedFeatures: Set<string>): boolean {
    if (this.requiresFeature === undefined) return true
    return supportedFeatures.has(this.requiresFeature)
  }
}

// --- Module state ---

// Default to vial protocol 6 — current firmware uses v6 and the
// Analyze surfaces resolve recorded keycodes before
// recreateKeyboardKeycodes has had a chance to set the device's
// protocol. v5 is still used when the connected keyboard reports it.
let protocol = 6
export const maskedKeycodes = new Set<string>()
export const recorderAliasToKeycode = new Map<string, Keycode>()
export const qmkIdToKeycode = new Map<string, Keycode>()

export function getProtocolValue(): number {
  return protocol
}

export function setProtocolValue(p: number): void {
  protocol = p
}

// --- Helper to create Keycode concisely ---

function K(
  qmkId: string,
  label: string,
  tooltipOrOpts?:
    | string
    | {
        tooltip?: string
        tooltipKey?: string
        tooltipParams?: Record<string, string | number>
        masked?: boolean
        printable?: string
        recorderAlias?: string[]
        alias?: string[]
        requiresFeature?: string
        cExportId?: string
      },
  opts?: {
    tooltipKey?: string
    tooltipParams?: Record<string, string | number>
    masked?: boolean
    printable?: string
    recorderAlias?: string[]
    alias?: string[]
    requiresFeature?: string
    cExportId?: string
  },
): Keycode {
  const o = typeof tooltipOrOpts === 'string' ? { tooltip: tooltipOrOpts, ...opts } : tooltipOrOpts
  return new Keycode({ qmkId, label, tooltipKey: o?.tooltip ? keycodeTooltipKey(qmkId) : undefined, ...o })
}

// --- Keycode category arrays ---

export const KEYCODES_SPECIAL: Keycode[] = [
  K('KC_NO', ''),
  K('KC_TRNS', '\u25BD', { alias: ['KC_TRANSPARENT'] }),
]

export const KEYCODES_BASIC_LETTERS: Keycode[] = [
  K('KC_A', 'A', { printable: 'a', recorderAlias: ['a'] }),
  K('KC_B', 'B', { printable: 'b', recorderAlias: ['b'] }),
  K('KC_C', 'C', { printable: 'c', recorderAlias: ['c'] }),
  K('KC_D', 'D', { printable: 'd', recorderAlias: ['d'] }),
  K('KC_E', 'E', { printable: 'e', recorderAlias: ['e'] }),
  K('KC_F', 'F', { printable: 'f', recorderAlias: ['f'] }),
  K('KC_G', 'G', { printable: 'g', recorderAlias: ['g'] }),
  K('KC_H', 'H', { printable: 'h', recorderAlias: ['h'] }),
  K('KC_I', 'I', { printable: 'i', recorderAlias: ['i'] }),
  K('KC_J', 'J', { printable: 'j', recorderAlias: ['j'] }),
  K('KC_K', 'K', { printable: 'k', recorderAlias: ['k'] }),
  K('KC_L', 'L', { printable: 'l', recorderAlias: ['l'] }),
  K('KC_M', 'M', { printable: 'm', recorderAlias: ['m'] }),
  K('KC_N', 'N', { printable: 'n', recorderAlias: ['n'] }),
  K('KC_O', 'O', { printable: 'o', recorderAlias: ['o'] }),
  K('KC_P', 'P', { printable: 'p', recorderAlias: ['p'] }),
  K('KC_Q', 'Q', { printable: 'q', recorderAlias: ['q'] }),
  K('KC_R', 'R', { printable: 'r', recorderAlias: ['r'] }),
  K('KC_S', 'S', { printable: 's', recorderAlias: ['s'] }),
  K('KC_T', 'T', { printable: 't', recorderAlias: ['t'] }),
  K('KC_U', 'U', { printable: 'u', recorderAlias: ['u'] }),
  K('KC_V', 'V', { printable: 'v', recorderAlias: ['v'] }),
  K('KC_W', 'W', { printable: 'w', recorderAlias: ['w'] }),
  K('KC_X', 'X', { printable: 'x', recorderAlias: ['x'] }),
  K('KC_Y', 'Y', { printable: 'y', recorderAlias: ['y'] }),
  K('KC_Z', 'Z', { printable: 'z', recorderAlias: ['z'] }),
]

export const KEYCODES_BASIC_NUMBERS: Keycode[] = [
  K('KC_1', '!\n1', { printable: '1', recorderAlias: ['1'] }),
  K('KC_2', '@\n2', { printable: '2', recorderAlias: ['2'] }),
  K('KC_3', '#\n3', { printable: '3', recorderAlias: ['3'] }),
  K('KC_4', '$\n4', { printable: '4', recorderAlias: ['4'] }),
  K('KC_5', '%\n5', { printable: '5', recorderAlias: ['5'] }),
  K('KC_6', '^\n6', { printable: '6', recorderAlias: ['6'] }),
  K('KC_7', '&\n7', { printable: '7', recorderAlias: ['7'] }),
  K('KC_8', '*\n8', { printable: '8', recorderAlias: ['8'] }),
  K('KC_9', '(\n9', { printable: '9', recorderAlias: ['9'] }),
  K('KC_0', ')\n0', { printable: '0', recorderAlias: ['0'] }),
]

export const KEYCODES_BASIC_SYMBOLS: Keycode[] = [
  K('KC_MINUS', '_\n-', { printable: '-', recorderAlias: ['-'], alias: ['KC_MINS'], cExportId: 'KC_MINS' }),
  K('KC_EQUAL', '+\n=', { printable: '=', recorderAlias: ['='], alias: ['KC_EQL'], cExportId: 'KC_EQL' }),
  K('KC_LBRACKET', '{\n[', { printable: '[', recorderAlias: ['['], alias: ['KC_LBRC'], cExportId: 'KC_LBRC' }),
  K('KC_RBRACKET', '}\n]', { printable: ']', recorderAlias: [']'], alias: ['KC_RBRC'], cExportId: 'KC_RBRC' }),
  K('KC_BSLASH', '|\n\\', { printable: '\\', recorderAlias: ['\\'], alias: ['KC_BSLS'], cExportId: 'KC_BSLS' }),
  K('KC_SCOLON', ':\n;', { printable: ';', recorderAlias: [';'], alias: ['KC_SCLN'], cExportId: 'KC_SCLN' }),
  K('KC_QUOTE', '"\n\'', { printable: "'", recorderAlias: ["'"], alias: ['KC_QUOT'], cExportId: 'KC_QUOT' }),
  K('KC_GRAVE', '~\n`', {
    printable: '`',
    recorderAlias: ['`'],
    alias: ['KC_GRV', 'KC_ZKHK'],
    cExportId: 'KC_GRV',
  }),
  K('KC_COMMA', '<\n,', { printable: ',', recorderAlias: [','], alias: ['KC_COMM'], cExportId: 'KC_COMM' }),
  K('KC_DOT', '>\n.', { printable: '.', recorderAlias: ['.'] }),
  K('KC_SLASH', '?\n/', { printable: '/', recorderAlias: ['/'], alias: ['KC_SLSH'], cExportId: 'KC_SLSH' }),
]

export const KEYCODES_BASIC_CHARACTERS: Keycode[] = [
  ...KEYCODES_BASIC_LETTERS,
  ...KEYCODES_BASIC_NUMBERS,
  ...KEYCODES_BASIC_SYMBOLS,
]

export const KEYCODES_BASIC_EDITING: Keycode[] = [
  K('KC_ENTER', 'Enter', { recorderAlias: ['enter'], alias: ['KC_ENT'], cExportId: 'KC_ENT' }),
  K('KC_SPACE', 'Space', { recorderAlias: ['space'], alias: ['KC_SPC'], cExportId: 'KC_SPC' }),
  K('KC_TAB', 'Tab', { recorderAlias: ['tab'] }),
  K('KC_BSPACE', 'Bksp', { recorderAlias: ['backspace'], alias: ['KC_BSPC'], cExportId: 'KC_BSPC' }),
  K('KC_ESCAPE', 'Esc', { recorderAlias: ['esc'], alias: ['KC_ESC'], cExportId: 'KC_ESC' }),
]

export const KEYCODES_BASIC_MODS: Keycode[] = [
  K('KC_LSHIFT', 'LShift', {
    recorderAlias: ['left shift', 'shift'],
    alias: ['KC_LSFT'],
    cExportId: 'KC_LSFT',
  }),
  K('KC_RSHIFT', 'RShift', { recorderAlias: ['right shift'], alias: ['KC_RSFT'], cExportId: 'KC_RSFT' }),
  K('KC_LCTRL', 'LCtrl', { recorderAlias: ['left ctrl', 'ctrl'], alias: ['KC_LCTL'], cExportId: 'KC_LCTL' }),
  K('KC_RCTRL', 'RCtrl', { recorderAlias: ['right ctrl'], alias: ['KC_RCTL'], cExportId: 'KC_RCTL' }),
  K('KC_LALT', 'LAlt', { recorderAlias: ['alt'], alias: ['KC_LOPT'] }),
  K('KC_RALT', 'RAlt', { alias: ['KC_ALGR', 'KC_ROPT'] }),
  K('KC_LGUI', 'LGui', {
    recorderAlias: ['left windows', 'windows'],
    alias: ['KC_LCMD', 'KC_LWIN'],
  }),
  K('KC_RGUI', 'RGui', {
    recorderAlias: ['right windows'],
    alias: ['KC_RCMD', 'KC_RWIN'],
  }),
  K('KC_APPLICATION', 'Menu', {
    recorderAlias: ['menu', 'left menu', 'right menu'],
    alias: ['KC_APP'],
    cExportId: 'KC_APP',
  }),
]

export const KEYCODES_BASIC_NAV: Keycode[] = [
  K('KC_UP', 'Up', { recorderAlias: ['up'] }),
  K('KC_DOWN', 'Down', { recorderAlias: ['down'] }),
  K('KC_LEFT', 'Left', { recorderAlias: ['left'] }),
  K('KC_RIGHT', 'Right', { recorderAlias: ['right'], alias: ['KC_RGHT'], cExportId: 'KC_RGHT' }),
  K('KC_HOME', 'Home', { recorderAlias: ['home'] }),
  K('KC_END', 'End', { recorderAlias: ['end'] }),
  K('KC_PGUP', 'Page\nUp', { recorderAlias: ['page up'] }),
  K('KC_PGDOWN', 'Page\nDown', { recorderAlias: ['page down'], alias: ['KC_PGDN'], cExportId: 'KC_PGDN' }),
  K('KC_INSERT', 'Insert', { recorderAlias: ['insert'], alias: ['KC_INS'], cExportId: 'KC_INS' }),
  K('KC_DELETE', 'Del', { recorderAlias: ['delete'], alias: ['KC_DEL'], cExportId: 'KC_DEL' }),
]

export const KEYCODES_BASIC_FUNCTION: Keycode[] = [
  K('KC_F1', 'F1', { recorderAlias: ['f1'] }),
  K('KC_F2', 'F2', { recorderAlias: ['f2'] }),
  K('KC_F3', 'F3', { recorderAlias: ['f3'] }),
  K('KC_F4', 'F4', { recorderAlias: ['f4'] }),
  K('KC_F5', 'F5', { recorderAlias: ['f5'] }),
  K('KC_F6', 'F6', { recorderAlias: ['f6'] }),
  K('KC_F7', 'F7', { recorderAlias: ['f7'] }),
  K('KC_F8', 'F8', { recorderAlias: ['f8'] }),
  K('KC_F9', 'F9', { recorderAlias: ['f9'] }),
  K('KC_F10', 'F10', { recorderAlias: ['f10'] }),
  K('KC_F11', 'F11', { recorderAlias: ['f11'] }),
  K('KC_F12', 'F12', { recorderAlias: ['f12'] }),
]

export const KEYCODES_BASIC_LOCK: Keycode[] = [
  K('KC_CAPSLOCK', 'Caps\nLock', {
    recorderAlias: ['caps lock'],
    alias: ['KC_CLCK', 'KC_CAPS'],
    cExportId: 'KC_CAPS',
  }),
  K('KC_NUMLOCK', 'Num\nLock', { recorderAlias: ['num lock'], alias: ['KC_NLCK'], cExportId: 'KC_NUM' }),
  K('KC_SCROLLLOCK', 'Scroll\nLock', {
    recorderAlias: ['scroll lock'],
    alias: ['KC_SLCK', 'KC_BRMD'],
    cExportId: 'KC_SCRL',
  }),
]

export const KEYCODES_BASIC_NUMPAD: Keycode[] = [
  K('KC_KP_1', '1', { alias: ['KC_P1'], cExportId: 'KC_P1' }),
  K('KC_KP_2', '2', { alias: ['KC_P2'], cExportId: 'KC_P2' }),
  K('KC_KP_3', '3', { alias: ['KC_P3'], cExportId: 'KC_P3' }),
  K('KC_KP_4', '4', { alias: ['KC_P4'], cExportId: 'KC_P4' }),
  K('KC_KP_5', '5', { alias: ['KC_P5'], cExportId: 'KC_P5' }),
  K('KC_KP_6', '6', { alias: ['KC_P6'], cExportId: 'KC_P6' }),
  K('KC_KP_7', '7', { alias: ['KC_P7'], cExportId: 'KC_P7' }),
  K('KC_KP_8', '8', { alias: ['KC_P8'], cExportId: 'KC_P8' }),
  K('KC_KP_9', '9', { alias: ['KC_P9'], cExportId: 'KC_P9' }),
  K('KC_KP_0', '0', { alias: ['KC_P0'], cExportId: 'KC_P0' }),
  K('KC_KP_DOT', '.', { alias: ['KC_PDOT'], cExportId: 'KC_PDOT' }),
  K('KC_KP_PLUS', '+', { alias: ['KC_PPLS'], cExportId: 'KC_PPLS' }),
  K('KC_KP_MINUS', '-', { alias: ['KC_PMNS'], cExportId: 'KC_PMNS' }),
  K('KC_KP_ASTERISK', '*', { alias: ['KC_PAST'], cExportId: 'KC_PAST' }),
  K('KC_KP_SLASH', '/', { alias: ['KC_PSLS'], cExportId: 'KC_PSLS' }),
  K('KC_KP_EQUAL', '=', { alias: ['KC_PEQL'], cExportId: 'KC_PEQL' }),
  K('KC_KP_COMMA', ',', { alias: ['KC_PCMM'], cExportId: 'KC_PCMM' }),
  K('KC_KP_ENTER', 'Num\nEnter', { alias: ['KC_PENT'], cExportId: 'KC_PENT' }),
]

export const KEYCODES_BASIC_SYSTEM: Keycode[] = [
  K('KC_PSCREEN', 'Print\nScreen', { alias: ['KC_PSCR'], cExportId: 'KC_PSCR' }),
  K('KC_PAUSE', 'Pause', {
    recorderAlias: ['pause', 'break'],
    alias: ['KC_PAUS', 'KC_BRK', 'KC_BRMU'],
    cExportId: 'KC_PAUS',
  }),
]

export const KEYCODES_BASIC: Keycode[] = [
  ...KEYCODES_BASIC_CHARACTERS,
  ...KEYCODES_BASIC_EDITING,
  ...KEYCODES_BASIC_MODS,
  ...KEYCODES_BASIC_NAV,
  ...KEYCODES_BASIC_FUNCTION,
  ...KEYCODES_BASIC_LOCK,
  ...KEYCODES_BASIC_NUMPAD,
  ...KEYCODES_BASIC_SYSTEM,
]

export const KEYCODES_SHIFTED: Keycode[] = [
  K('KC_TILD', '~'),
  K('KC_EXLM', '!'),
  K('KC_AT', '@'),
  K('KC_HASH', '#'),
  K('KC_DLR', '$'),
  K('KC_PERC', '%'),
  K('KC_CIRC', '^'),
  K('KC_AMPR', '&'),
  K('KC_ASTR', '*'),
  K('KC_LPRN', '('),
  K('KC_RPRN', ')'),
  K('KC_UNDS', '_'),
  K('KC_PLUS', '+'),
  K('KC_LCBR', '{'),
  K('KC_RCBR', '}'),
  K('KC_LT', '<'),
  K('KC_GT', '>'),
  K('KC_COLN', ':'),
  K('KC_PIPE', '|'),
  K('KC_QUES', '?'),
  K('KC_DQUO', '"'),
]

export const KEYCODES_ISO: Keycode[] = [
  K('KC_NONUS_HASH', '~\n#', 'Non-US # and ~', { alias: ['KC_NUHS'], cExportId: 'KC_NUHS' }),
  K('KC_NONUS_BSLASH', '|\n\\', 'Non-US \\ and |', { alias: ['KC_NUBS'], cExportId: 'KC_NUBS' }),
]

export const KEYCODES_JIS: Keycode[] = [
  K('KC_RO', '_\n\\', 'JIS \\ and _', { alias: ['KC_INT1'], cExportId: 'KC_INT1' }),
  K('KC_KANA', '\u30AB\u30BF\u30AB\u30CA\n\u3072\u3089\u304C\u306A', 'JIS Katakana/Hiragana', {
    alias: ['KC_INT2'],
    cExportId: 'KC_INT2',
  }),
  K('KC_JYEN', '|\n\u00A5', { alias: ['KC_INT3'], cExportId: 'KC_INT3' }),
  K('KC_HENK', '\u5909\u63DB', 'JIS Henkan', { alias: ['KC_INT4'], cExportId: 'KC_INT4' }),
  K('KC_MHEN', '\u7121\u5909\u63DB', 'JIS Muhenkan', { alias: ['KC_INT5'], cExportId: 'KC_INT5' }),
]

export const KEYCODES_INTERNATIONAL: Keycode[] = [
  K('KC_INT1', 'INT1', 'International 1'),
  K('KC_INT2', 'INT2', 'International 2'),
  K('KC_INT3', 'INT3', 'International 3'),
  K('KC_INT4', 'INT4', 'International 4'),
  K('KC_INT5', 'INT5', 'International 5'),
]

export const KEYCODES_LANGUAGE: Keycode[] = [
  K('KC_LANG1', 'LANG1', 'Language 1', { alias: ['KC_LNG1', 'KC_HAEN'], cExportId: 'KC_LNG1' }),
  K('KC_LANG2', 'LANG2', 'Language 2', { alias: ['KC_LNG2', 'KC_HANJ'], cExportId: 'KC_LNG2' }),
  K('KC_LANG3', 'LANG3', 'Language 3', { alias: ['KC_LNG3'], cExportId: 'KC_LNG3' }),
  K('KC_LANG4', 'LANG4', 'Language 4', { alias: ['KC_LNG4'], cExportId: 'KC_LNG4' }),
  K('KC_LANG5', 'LANG5', 'Language 5', { alias: ['KC_LNG5'], cExportId: 'KC_LNG5' }),
]

export let KEYCODES_LAYERS: Keycode[] = []
export let KEYCODES_LAYERS_SPECIAL: Keycode[] = []
export let KEYCODES_LAYERS_MO: Keycode[] = []
export let KEYCODES_LAYERS_DF: Keycode[] = []
export let KEYCODES_LAYERS_PDF: Keycode[] = []
export let KEYCODES_LAYERS_TG: Keycode[] = []
export let KEYCODES_LAYERS_TT: Keycode[] = []
export let KEYCODES_LAYERS_OSL: Keycode[] = []
export let KEYCODES_LAYERS_TO: Keycode[] = []
export let KEYCODES_LAYERS_LT: Keycode[] = []
export let KEYCODES_LAYERS_LM: Keycode[] = []

export const RESET_KEYCODE = 'QK_BOOT'

export const KEYCODES_BOOT: Keycode[] = [
  K('QK_BOOT', 'Boot-\nloader', 'Put the keyboard into bootloader mode for flashing', {
    alias: ['RESET'],
  }),
  K('QK_REBOOT', 'Reboot', 'Reboots the keyboard. Does not load the bootloader', { cExportId: 'QK_RBT' }),
  K(
    'QK_CLEAR_EEPROM',
    'Clear\nEEPROM',
    "Reinitializes the keyboard's EEPROM (persistent memory)",
    { alias: ['EE_CLR'] },
  ),
]

const KEYCODES_MOD_OSM_LEFT: Keycode[] = [
  K('OSM(MOD_LSFT)', 'OSM\nLSft', 'Enable Left Shift for one keypress'),
  K('OSM(MOD_LCTL)', 'OSM\nLCtl', 'Enable Left Control for one keypress'),
  K('OSM(MOD_LALT)', 'OSM\nLAlt', 'Enable Left Alt for one keypress'),
  K('OSM(MOD_LGUI)', 'OSM\nLGUI', 'Enable Left GUI for one keypress'),
  K('OSM(MOD_LCTL|MOD_LSFT)', 'OSM\nLCS', 'Enable Left Control and Shift for one keypress'),
  K('OSM(MOD_LCTL|MOD_LALT)', 'OSM\nLCA', 'Enable Left Control and Alt for one keypress'),
  K('OSM(MOD_LCTL|MOD_LGUI)', 'OSM\nLCG', 'Enable Left Control and GUI for one keypress'),
  K('OSM(MOD_LSFT|MOD_LALT)', 'OSM\nLSA', 'Enable Left Shift and Alt for one keypress'),
  K('OSM(MOD_LALT|MOD_LGUI)', 'OSM\nLAG', 'Enable Left Alt and GUI for one keypress'),
  K('OSM(MOD_LSFT|MOD_LGUI)', 'OSM\nLSG', 'Enable Left Shift and GUI for one keypress'),
  K('OSM(MOD_MEH)', 'OSM\nMeh', 'Enable Left Control, Shift, and Alt for one keypress'),
  K(
    'OSM(MOD_LCTL|MOD_LSFT|MOD_LGUI)',
    'OSM\nLCSG',
    'Enable Left Control, Shift, and GUI for one keypress',
  ),
  K(
    'OSM(MOD_LCTL|MOD_LALT|MOD_LGUI)',
    'OSM\nLCAG',
    'Enable Left Control, Alt, and GUI for one keypress',
  ),
  K(
    'OSM(MOD_LSFT|MOD_LALT|MOD_LGUI)',
    'OSM\nLSAG',
    'Enable Left Shift, Alt, and GUI for one keypress',
  ),
  K(
    'OSM(MOD_HYPR)',
    'OSM\nHyper',
    'Enable Left Control, Shift, Alt, and GUI for one keypress',
  ),
]

const KEYCODES_MOD_OSM_RIGHT: Keycode[] = [
  K('OSM(MOD_RSFT)', 'OSM\nRSft', 'Enable Right Shift for one keypress'),
  K('OSM(MOD_RCTL)', 'OSM\nRCtl', 'Enable Right Control for one keypress'),
  K('OSM(MOD_RALT)', 'OSM\nRAlt', 'Enable Right Alt for one keypress'),
  K('OSM(MOD_RGUI)', 'OSM\nRGUI', 'Enable Right GUI for one keypress'),
  K(
    'OSM(MOD_RCTL|MOD_RSFT)',
    'OSM\nRCS',
    'Enable Right Control and Shift for one keypress',
  ),
  K('OSM(MOD_RCTL|MOD_RALT)', 'OSM\nRCA', 'Enable Right Control and Alt for one keypress'),
  K('OSM(MOD_RCTL|MOD_RGUI)', 'OSM\nRCG', 'Enable Right Control and GUI for one keypress'),
  K('OSM(MOD_RSFT|MOD_RALT)', 'OSM\nRSA', 'Enable Right Shift and Alt for one keypress'),
  K('OSM(MOD_RALT|MOD_RGUI)', 'OSM\nRAG', 'Enable Right Alt and GUI for one keypress'),
  K('OSM(MOD_RSFT|MOD_RGUI)', 'OSM\nRSG', 'Enable Right Shift and GUI for one keypress'),
  K(
    'OSM(MOD_RCTL|MOD_RSFT|MOD_RALT)',
    'OSM\nRMeh',
    'Enable Right Control, Shift, and Alt for one keypress',
  ),
  K(
    'OSM(MOD_RCTL|MOD_RSFT|MOD_RGUI)',
    'OSM\nRCSG',
    'Enable Right Control, Shift, and GUI for one keypress',
  ),
  K(
    'OSM(MOD_RCTL|MOD_RALT|MOD_RGUI)',
    'OSM\nRCAG',
    'Enable Right Control, Alt, and GUI for one keypress',
  ),
  K(
    'OSM(MOD_RSFT|MOD_RALT|MOD_RGUI)',
    'OSM\nRSAG',
    'Enable Right Shift, Alt, and GUI for one keypress',
  ),
  K(
    'OSM(MOD_RCTL|MOD_RSFT|MOD_RALT|MOD_RGUI)',
    'OSM\nRHyper',
    'Enable Right Control, Shift, Alt, and GUI for one keypress',
  ),
]

export const KEYCODES_MOD_OSM: Keycode[] = [
  ...KEYCODES_MOD_OSM_LEFT,
  ...KEYCODES_MOD_OSM_RIGHT,
]

// One-Shot master switches — enable/disable the one-shot feature itself
// (distinct from OSM/OSL which *trigger* a one-shot mod/layer).
export const KEYCODES_MOD_ONESHOT_CTRL: Keycode[] = [
  K('QK_ONE_SHOT_ON', 'OS\nOn', 'Turn on one-shot keys', { alias: ['OS_ON'], cExportId: 'OS_ON' }),
  K('QK_ONE_SHOT_OFF', 'OS\nOff', 'Turn off one-shot keys', { alias: ['OS_OFF'], cExportId: 'OS_OFF' }),
  K('QK_ONE_SHOT_TOGGLE', 'OS\nToggle', 'Toggle one-shot keys on or off', { alias: ['OS_TOGG'], cExportId: 'OS_TOGG' }),
]

const KEYCODES_MOD_MASK_LEFT: Keycode[] = [
  K('LSFT(kc)', 'LSft\n(kc)', { masked: true }),
  K('LCTL(kc)', 'LCtl\n(kc)', { masked: true }),
  K('LALT(kc)', 'LAlt\n(kc)', { masked: true }),
  K('LGUI(kc)', 'LGui\n(kc)', { masked: true }),
  K('C_S(kc)', 'LCS\n(kc)', 'LCTL + LSFT', { masked: true, alias: ['LCS(kc)'] }),
  K('LCA(kc)', 'LCA\n(kc)', 'LCTL + LALT', { masked: true }),
  K('LCG(kc)', 'LCG\n(kc)', 'LCTL + LGUI', { masked: true }),
  K('LSA(kc)', 'LSA\n(kc)', 'LSFT + LALT', { masked: true }),
  K('LAG(kc)', 'LAG\n(kc)', 'LALT + LGUI', { masked: true }),
  K('SGUI(kc)', 'LSG\n(kc)', 'LGUI + LSFT', { masked: true, alias: ['LSG(kc)'] }),
  K('MEH(kc)', 'Meh\n(kc)', 'LCTL + LSFT + LALT', { masked: true }),
  K('LCSG(kc)', 'LCSG\n(kc)', 'LCTL + LSFT + LGUI', { masked: true }),
  K('LCAG(kc)', 'LCAG\n(kc)', 'LCTL + LALT + LGUI', { masked: true }),
  K('LSAG(kc)', 'LSAG\n(kc)', 'LSFT + LALT + LGUI', { masked: true }),
  K('HYPR(kc)', 'Hyper\n(kc)', 'LCTL + LSFT + LALT + LGUI', { masked: true }),
]

const KEYCODES_MOD_MASK_RIGHT: Keycode[] = [
  K('RSFT(kc)', 'RSft\n(kc)', { masked: true }),
  K('RCTL(kc)', 'RCtl\n(kc)', { masked: true }),
  K('RALT(kc)', 'RAlt\n(kc)', { masked: true }),
  K('RGUI(kc)', 'RGui\n(kc)', { masked: true }),
  K('RCS(kc)', 'RCS\n(kc)', 'RCTL + RSFT', { masked: true }),
  K('RCA(kc)', 'RCA\n(kc)', 'RCTL + RALT', { masked: true }),
  K('RSA(kc)', 'RSA\n(kc)', 'RSFT + RALT', { masked: true }),
  K('RCG(kc)', 'RCG\n(kc)', 'RCTL + RGUI', { masked: true }),
  K('RSG(kc)', 'RSG\n(kc)', 'RSFT + RGUI', { masked: true }),
  K('RAG(kc)', 'RAG\n(kc)', 'RALT + RGUI', { masked: true }),
  K('RMEH(kc)', 'RMeh\n(kc)', 'RCTL + RSFT + RALT', { masked: true }),
  K('RCSG(kc)', 'RCSG\n(kc)', 'RCTL + RSFT + RGUI', { masked: true }),
  K('RCAG(kc)', 'RCAG\n(kc)', 'RCTL + RALT + RGUI', { masked: true }),
  K('RSAG(kc)', 'RSAG\n(kc)', 'RSFT + RALT + RGUI', { masked: true }),
  K('RHYPR(kc)', 'RHyper\n(kc)', 'RCTL + RSFT + RALT + RGUI', { masked: true }),
]

export const KEYCODES_MOD_MASK: Keycode[] = [
  ...KEYCODES_MOD_MASK_LEFT,
  ...KEYCODES_MOD_MASK_RIGHT,
]

const KEYCODES_MOD_TAP_LEFT: Keycode[] = [
  K('LSFT_T(kc)', 'LSft_T\n(kc)', 'Left Shift when held, kc when tapped', { masked: true }),
  K('LCTL_T(kc)', 'LCtl_T\n(kc)', 'Left Control when held, kc when tapped', {
    masked: true,
  }),
  K('LALT_T(kc)', 'LAlt_T\n(kc)', 'Left Alt when held, kc when tapped', { masked: true }),
  K('LGUI_T(kc)', 'LGui_T\n(kc)', 'Left GUI when held, kc when tapped', { masked: true }),
  K('C_S_T(kc)', 'LCS_T\n(kc)', 'Left Control + Left Shift when held, kc when tapped', {
    masked: true,
    alias: ['LCS_T(kc)'],
  }),
  K('LCA_T(kc)', 'LCA_T\n(kc)', 'LCTL + LALT when held, kc when tapped', { masked: true }),
  K('LCG_T(kc)', 'LCG_T\n(kc)', 'LCTL + LGUI when held, kc when tapped', { masked: true }),
  K('LSA_T(kc)', 'LSA_T\n(kc)', 'LSFT + LALT when held, kc when tapped', { masked: true }),
  K('LAG_T(kc)', 'LAG_T\n(kc)', 'LALT + LGUI when held, kc when tapped', { masked: true }),
  K('SGUI_T(kc)', 'LSG_T\n(kc)', 'LGUI + LSFT when held, kc when tapped', {
    masked: true,
    alias: ['LSG_T(kc)'],
  }),
  K('MEH_T(kc)', 'Meh_T\n(kc)', 'LCTL + LSFT + LALT when held, kc when tapped', {
    masked: true,
  }),
  K('LCSG_T(kc)', 'LCSG_T\n(kc)', 'LCTL + LSFT + LGUI when held, kc when tapped', {
    masked: true,
  }),
  K('LCAG_T(kc)', 'LCAG_T\n(kc)', 'LCTL + LALT + LGUI when held, kc when tapped', {
    masked: true,
  }),
  K('LSAG_T(kc)', 'LSAG_T\n(kc)', 'LSFT + LALT + LGUI when held, kc when tapped', {
    masked: true,
  }),
  K('ALL_T(kc)', 'ALL_T\n(kc)', 'LCTL + LSFT + LALT + LGUI when held, kc when tapped', {
    masked: true,
    alias: ['HYPR_T(kc)'],
  }),
]

const KEYCODES_MOD_TAP_RIGHT: Keycode[] = [
  K('RSFT_T(kc)', 'RSft_T\n(kc)', 'Right Shift when held, kc when tapped', { masked: true }),
  K('RCTL_T(kc)', 'RCtl_T\n(kc)', 'Right Control when held, kc when tapped', {
    masked: true,
  }),
  K('RALT_T(kc)', 'RAlt_T\n(kc)', 'Right Alt when held, kc when tapped', { masked: true }),
  K('RGUI_T(kc)', 'RGui_T\n(kc)', 'Right GUI when held, kc when tapped', { masked: true }),
  K('RCS_T(kc)', 'RCS_T\n(kc)', 'RCTL + RSFT when held, kc when tapped', { masked: true }),
  K('RCA_T(kc)', 'RCA_T\n(kc)', 'RCTL + RALT when held, kc when tapped', { masked: true }),
  K('RCG_T(kc)', 'RCG_T\n(kc)', 'RCTL + RGUI when held, kc when tapped', { masked: true }),
  K('RSA_T(kc)', 'RSA_T\n(kc)', 'RSFT + RALT when held, kc when tapped', { masked: true }),
  K('RAG_T(kc)', 'RAG_T\n(kc)', 'RALT + RGUI when held, kc when tapped', { masked: true }),
  K('RSG_T(kc)', 'RSG_T\n(kc)', 'RSFT + RGUI when held, kc when tapped', { masked: true }),
  K('RCSG_T(kc)', 'RCSG_T\n(kc)', 'RCTL + RSFT + RGUI when held, kc when tapped', {
    masked: true,
  }),
  K('RCAG_T(kc)', 'RCAG_T\n(kc)', 'RCTL + RALT + RGUI when held, kc when tapped', {
    masked: true,
  }),
  K('RSAG_T(kc)', 'RSAG_T\n(kc)', 'RSFT + RALT + RGUI when held, kc when tapped', {
    masked: true,
  }),
  K('RMEH_T(kc)', 'RMeh_T\n(kc)', 'RCTL + RSFT + RALT when held, kc when tapped', {
    masked: true,
  }),
  K('RALL_T(kc)', 'RALL_T\n(kc)', 'RCTL + RSFT + RALT + RGUI when held, kc when tapped', {
    masked: true,
  }),
]

export const KEYCODES_MOD_TAP: Keycode[] = [
  ...KEYCODES_MOD_TAP_LEFT,
  ...KEYCODES_MOD_TAP_RIGHT,
]

export const KEYCODES_MOD_SPECIAL: Keycode[] = [
  K('KC_GESC', '~\nEsc', 'Esc normally, but ~ when Shift or GUI is pressed', { cExportId: 'QK_GESC' }),
  K('KC_LSPO', 'LS\n(', 'Left Shift when held, ( when tapped', { cExportId: 'SC_LSPO' }),
  K('KC_RSPC', 'RS\n)', 'Right Shift when held, ) when tapped', { cExportId: 'SC_RSPC' }),
  K('KC_LCPO', 'LC\n(', 'Left Control when held, ( when tapped', { cExportId: 'SC_LCPO' }),
  K('KC_RCPC', 'RC\n)', 'Right Control when held, ) when tapped', { cExportId: 'SC_RCPC' }),
  K('KC_LAPO', 'LA\n(', 'Left Alt when held, ( when tapped', { cExportId: 'SC_LAPO' }),
  K('KC_RAPC', 'RA\n)', 'Right Alt when held, ) when tapped', { cExportId: 'SC_RAPC' }),
  K('KC_SFTENT', 'RS\nEnter', 'Right Shift when held, Enter when tapped', { cExportId: 'SC_SENT' }),
]

export const KEYCODES_MODIFIERS: Keycode[] = [
  ...KEYCODES_MOD_OSM,
  ...KEYCODES_MOD_ONESHOT_CTRL,
  ...KEYCODES_MOD_MASK,
  ...KEYCODES_MOD_TAP,
  ...KEYCODES_MOD_SPECIAL,
]

// MOD_* Keycode entries for LM inner display — NOT added to RAWCODES_MAP
// to avoid conflicting with basic keycodes at the same numeric values.
export const KEYCODES_LM_MODS: Keycode[] = [
  K('MOD_LCTL', 'LCtl', 'Left Control'),
  K('MOD_LSFT', 'LSft', 'Left Shift'),
  K('MOD_LALT', 'LAlt', 'Left Alt'),
  K('MOD_LGUI', 'LGui', 'Left GUI'),
  K('MOD_RCTL', 'RCtl', 'Right Control'),
  K('MOD_RSFT', 'RSft', 'Right Shift'),
  K('MOD_RALT', 'RAlt', 'Right Alt'),
  K('MOD_RGUI', 'RGui', 'Right GUI'),
  K('MOD_MEH', 'Meh', 'Meh (LCTL+LSFT+LALT)'),
  K('MOD_HYPR', 'Hypr', 'Hyper (LCTL+LSFT+LALT+LGUI)'),
]

export const KEYCODES_BEHAVIOR_MAGIC: Keycode[] = [
  K('MAGIC_SWAP_CONTROL_CAPSLOCK', 'Swap\nCtrl\nCaps', 'Swap Caps Lock and Left Control', {
    alias: ['CL_SWAP'], cExportId: 'CL_SWAP',
  }),
  K(
    'MAGIC_UNSWAP_CONTROL_CAPSLOCK',
    'Unswap\nCtrl\nCaps',
    'Unswap Caps Lock and Left Control',
    { alias: ['CL_NORM'], cExportId: 'CL_NORM' },
  ),
  K('MAGIC_CAPSLOCK_TO_CONTROL', 'Caps\nto\nCtrl', 'Treat Caps Lock as Control', {
    alias: ['CL_CTRL'], cExportId: 'CL_CTRL',
  }),
  K(
    'MAGIC_UNCAPSLOCK_TO_CONTROL',
    'Caps\nnot to\nCtrl',
    'Stop treating Caps Lock as Control',
    { alias: ['CL_CAPS'], cExportId: 'CL_CAPS' },
  ),
  K('MAGIC_SWAP_LCTL_LGUI', 'Swap\nLCtl\nLGui', 'Swap Left Control and GUI', {
    alias: ['LCG_SWP'], cExportId: 'CG_LSWP',
  }),
  K('MAGIC_UNSWAP_LCTL_LGUI', 'Unswap\nLCtl\nLGui', 'Unswap Left Control and GUI', {
    alias: ['LCG_NRM'], cExportId: 'CG_LNRM',
  }),
  K('MAGIC_SWAP_RCTL_RGUI', 'Swap\nRCtl\nRGui', 'Swap Right Control and GUI', {
    alias: ['RCG_SWP'], cExportId: 'CG_RSWP',
  }),
  K('MAGIC_UNSWAP_RCTL_RGUI', 'Unswap\nRCtl\nRGui', 'Unswap Right Control and GUI', {
    alias: ['RCG_NRM'], cExportId: 'CG_RNRM',
  }),
  K('MAGIC_SWAP_CTL_GUI', 'Swap\nCtl\nGui', 'Swap Control and GUI on both sides', {
    alias: ['CG_SWAP'], cExportId: 'CG_SWAP',
  }),
  K('MAGIC_UNSWAP_CTL_GUI', 'Unswap\nCtl\nGui', 'Unswap Control and GUI on both sides', {
    alias: ['CG_NORM'], cExportId: 'CG_NORM',
  }),
  K(
    'MAGIC_TOGGLE_CTL_GUI',
    'Toggle\nCtl\nGui',
    'Toggle Control and GUI swap on both sides',
    { alias: ['CG_TOGG'], cExportId: 'CG_TOGG' },
  ),
  K('MAGIC_SWAP_LALT_LGUI', 'Swap\nLAlt\nLGui', 'Swap Left Alt and GUI', {
    alias: ['LAG_SWP'], cExportId: 'AG_LSWP',
  }),
  K('MAGIC_UNSWAP_LALT_LGUI', 'Unswap\nLAlt\nLGui', 'Unswap Left Alt and GUI', {
    alias: ['LAG_NRM'], cExportId: 'AG_LNRM',
  }),
  K('MAGIC_SWAP_RALT_RGUI', 'Swap\nRAlt\nRGui', 'Swap Right Alt and GUI', {
    alias: ['RAG_SWP'], cExportId: 'AG_RSWP',
  }),
  K('MAGIC_UNSWAP_RALT_RGUI', 'Unswap\nRAlt\nRGui', 'Unswap Right Alt and GUI', {
    alias: ['RAG_NRM'], cExportId: 'AG_RNRM',
  }),
  K('MAGIC_SWAP_ALT_GUI', 'Swap\nAlt\nGui', 'Swap Alt and GUI on both sides', {
    alias: ['AG_SWAP'], cExportId: 'AG_SWAP',
  }),
  K('MAGIC_UNSWAP_ALT_GUI', 'Unswap\nAlt\nGui', 'Unswap Alt and GUI on both sides', {
    alias: ['AG_NORM'], cExportId: 'AG_NORM',
  }),
  K('MAGIC_TOGGLE_ALT_GUI', 'Toggle\nAlt\nGui', 'Toggle Alt and GUI swap on both sides', {
    alias: ['AG_TOGG'], cExportId: 'AG_TOGG',
  }),
  K('MAGIC_NO_GUI', 'GUI\nOff', 'Disable the GUI keys', { alias: ['GUI_OFF'], cExportId: 'GU_OFF' }),
  K('MAGIC_UNNO_GUI', 'GUI\nOn', 'Enable the GUI keys', { alias: ['GUI_ON'], cExportId: 'GU_ON' }),
  K('MAGIC_TOGGLE_GUI', 'GUI\nToggle', 'Toggle the GUI keys on and off', {
    alias: ['GUI_TOGG'], cExportId: 'GU_TOGG',
  }),
  K('MAGIC_SWAP_GRAVE_ESC', 'Swap\n`\nEsc', 'Swap ` and Escape', { alias: ['GE_SWAP'], cExportId: 'GE_SWAP' }),
  K('MAGIC_UNSWAP_GRAVE_ESC', 'Unswap\n`\nEsc', 'Unswap ` and Escape', {
    alias: ['GE_NORM'], cExportId: 'GE_NORM',
  }),
  K('MAGIC_SWAP_BACKSLASH_BACKSPACE', 'Swap\n\\\nBS', 'Swap \\ and Backspace', {
    alias: ['BS_SWAP'], cExportId: 'BS_SWAP',
  }),
  K('MAGIC_UNSWAP_BACKSLASH_BACKSPACE', 'Unswap\n\\\nBS', 'Unswap \\ and Backspace', {
    alias: ['BS_NORM'], cExportId: 'BS_NORM',
  }),
]

export const KEYCODES_BEHAVIOR_MODE: Keycode[] = [
  K('MAGIC_HOST_NKRO', 'NKRO\nOn', 'Enable N-key rollover', { alias: ['NK_ON'], cExportId: 'NK_ON' }),
  K('MAGIC_UNHOST_NKRO', 'NKRO\nOff', 'Disable N-key rollover', { alias: ['NK_OFF'], cExportId: 'NK_OFF' }),
  K('MAGIC_TOGGLE_NKRO', 'NKRO\nToggle', 'Toggle N-key rollover', { alias: ['NK_TOGG'], cExportId: 'NK_TOGG' }),
  K(
    'MAGIC_EE_HANDS_LEFT',
    'EEH\nLeft',
    'Set the master half of a split keyboard as the left hand (for EE_HANDS)',
    { alias: ['EH_LEFT'], cExportId: 'EH_LEFT' },
  ),
  K(
    'MAGIC_EE_HANDS_RIGHT',
    'EEH\nRight',
    'Set the master half of a split keyboard as the right hand (for EE_HANDS)',
    { alias: ['EH_RGHT'], cExportId: 'EH_RGHT' },
  ),
]

export const KEYCODES_BEHAVIOR_AUDIO: Keycode[] = [
  K('AU_ON', 'Audio\nON', 'Audio mode on'),
  K('AU_OFF', 'Audio\nOFF', 'Audio mode off'),
  K('AU_TOG', 'Audio\nToggle', 'Toggles Audio mode', { cExportId: 'AU_TOGG' }),
  K('CLICKY_TOGGLE', 'Clicky\nToggle', 'Toggles Audio clicky mode', { alias: ['CK_TOGG'], cExportId: 'CK_TOGG' }),
  K('CLICKY_UP', 'Clicky\nUp', 'Increases frequency of the clicks', { alias: ['CK_UP'], cExportId: 'CK_UP' }),
  K('CLICKY_DOWN', 'Clicky\nDown', 'Decreases frequency of the clicks', {
    alias: ['CK_DOWN'], cExportId: 'CK_DOWN',
  }),
  K('CLICKY_RESET', 'Clicky\nReset', 'Resets frequency to default', { alias: ['CK_RST'], cExportId: 'CK_RST' }),
  K('MU_ON', 'Music\nOn', 'Turns on Music Mode'),
  K('MU_OFF', 'Music\nOff', 'Turns off Music Mode'),
  K('MU_TOG', 'Music\nToggle', 'Toggles Music Mode', { cExportId: 'MU_TOGG' }),
  K('MU_MOD', 'Music\nCycle', 'Cycles through the music modes', { cExportId: 'MU_NEXT' }),
]

export const KEYCODES_BEHAVIOR_HAPTIC: Keycode[] = [
  K('HPT_ON', 'Haptic\nOn', 'Turn haptic feedback on', { cExportId: 'HF_ON' }),
  K('HPT_OFF', 'Haptic\nOff', 'Turn haptic feedback off', { cExportId: 'HF_OFF' }),
  K('HPT_TOG', 'Haptic\nToggle', 'Toggle haptic feedback on/off', { cExportId: 'HF_TOGG' }),
  K('HPT_RST', 'Haptic\nReset', 'Reset haptic feedback config to default', { cExportId: 'HF_RST' }),
  K(
    'HPT_FBK',
    'Haptic\nFeed\nback',
    'Toggle feedback to occur on keypress, release or both',
    { cExportId: 'HF_FDBK' },
  ),
  K('HPT_BUZ', 'Haptic\nBuzz', 'Toggle solenoid buzz on/off', { cExportId: 'HF_BUZZ' }),
  K('HPT_MODI', 'Haptic\nNext', 'Go to next DRV2605L waveform', { cExportId: 'HF_NEXT' }),
  K('HPT_MODD', 'Haptic\nPrev', 'Go to previous DRV2605L waveform', { cExportId: 'HF_PREV' }),
  K('HPT_CONT', 'Haptic\nCont.', 'Toggle continuous haptic mode on/off', { cExportId: 'HF_CONT' }),
  K('HPT_CONI', 'Haptic\n+', 'Increase DRV2605L continous haptic strength', { cExportId: 'HF_CONU' }),
  K('HPT_COND', 'Haptic\n-', 'Decrease DRV2605L continous haptic strength', { cExportId: 'HF_COND' }),
  K('HPT_DWLI', 'Haptic\nDwell+', 'Increase Solenoid dwell time', { cExportId: 'HF_DWLU' }),
  K('HPT_DWLD', 'Haptic\nDwell-', 'Decrease Solenoid dwell time', { cExportId: 'HF_DWLD' }),
]

export const KEYCODES_BEHAVIOR_AUTOSHIFT: Keycode[] = [
  K('KC_ASDN', 'Auto-\nshift\nDown', 'Lower the Auto Shift timeout variable (down)', { cExportId: 'AS_DOWN' }),
  K('KC_ASUP', 'Auto-\nshift\nUp', 'Raise the Auto Shift timeout variable (up)', { cExportId: 'AS_UP' }),
  K('KC_ASRP', 'Auto-\nshift\nReport', 'Report your current Auto Shift timeout value', { cExportId: 'AS_RPT' }),
  K('KC_ASON', 'Auto-\nshift\nOn', 'Turns on the Auto Shift Function', { cExportId: 'AS_ON' }),
  K('KC_ASOFF', 'Auto-\nshift\nOff', 'Turns off the Auto Shift Function', { cExportId: 'AS_OFF' }),
  K('KC_ASTG', 'Auto-\nshift\nToggle', 'Toggles the state of the Auto Shift feature', { cExportId: 'AS_TOGG' }),
]

export const KEYCODES_BEHAVIOR_COMBO: Keycode[] = [
  K('CMB_ON', 'Combo\nOn', 'Turns on Combo feature', { cExportId: 'CM_ON' }),
  K('CMB_OFF', 'Combo\nOff', 'Turns off Combo feature', { cExportId: 'CM_OFF' }),
  K('CMB_TOG', 'Combo\nToggle', 'Toggles Combo feature on and off', { cExportId: 'CM_TOGG' }),
]

export const KEYCODES_BEHAVIOR_KEY_OVERRIDE: Keycode[] = [
  K('QK_KEY_OVERRIDE_TOGGLE', 'Key\nOverride\nToggle', 'Toggle key overrides', {
    alias: ['KO_TOGG'], cExportId: 'KO_TOGG',
  }),
  K('QK_KEY_OVERRIDE_ON', 'Key\nOverride\nOn', 'Turn on key overrides', {
    alias: ['KO_ON'], cExportId: 'KO_ON',
  }),
  K('QK_KEY_OVERRIDE_OFF', 'Key\nOverride\nOff', 'Turn off key overrides', {
    alias: ['KO_OFF'], cExportId: 'KO_OFF',
  }),
]

export const KEYCODES_BEHAVIOR_REPEAT: Keycode[] = [
  K('QK_REPEAT_KEY', 'Repeat', 'Repeats the last pressed key', {
    alias: ['QK_REP'], cExportId: 'QK_REP',
    requiresFeature: 'repeat_key',
  }),
  K('QK_ALT_REPEAT_KEY', 'Alt\nRepeat', 'Alt repeats the last pressed key', {
    alias: ['QK_AREP'], cExportId: 'QK_AREP',
    requiresFeature: 'repeat_key',
  }),
]

export const KEYCODES_BEHAVIOR_CAPS_WORD: Keycode[] = [
  K('QK_CAPS_WORD_TOGGLE', 'Caps\nWord\nToggle', 'Capitalizes until end of current word', {
    alias: ['CW_TOGG'], cExportId: 'CW_TOGG',
    requiresFeature: 'caps_word',
  }),
]

export const KEYCODES_BEHAVIOR_TAPPING_TERM: Keycode[] = [
  K('QK_DYNAMIC_TAPPING_TERM_PRINT', 'DT\nPrint', 'Print the current tapping term', {
    alias: ['DT_PRNT'], cExportId: 'DT_PRNT',
  }),
  K('QK_DYNAMIC_TAPPING_TERM_UP', 'DT\nUp', 'Increase the tapping term', {
    alias: ['DT_UP'], cExportId: 'DT_UP',
  }),
  K('QK_DYNAMIC_TAPPING_TERM_DOWN', 'DT\nDown', 'Decrease the tapping term', {
    alias: ['DT_DOWN'], cExportId: 'DT_DOWN',
  }),
]

export const KEYCODES_BEHAVIOR_AUTOCORRECT: Keycode[] = [
  K('QK_AUTOCORRECT_ON', 'AC\nOn', 'Turn on autocorrect', { alias: ['AC_ON'], cExportId: 'AC_ON' }),
  K('QK_AUTOCORRECT_OFF', 'AC\nOff', 'Turn off autocorrect', { alias: ['AC_OFF'], cExportId: 'AC_OFF' }),
  K('QK_AUTOCORRECT_TOGGLE', 'AC\nToggle', 'Toggle autocorrect on or off', {
    alias: ['AC_TOGG'], cExportId: 'AC_TOGG',
  }),
]

export const KEYCODES_BEHAVIOR_LEADER: Keycode[] = [
  K('QK_LEADER', 'Leader', 'Begins a leader sequence', { alias: ['QK_LEAD'], cExportId: 'QK_LEAD' }),
]

export const KEYCODES_BEHAVIOR_SWAP_HANDS: Keycode[] = [
  K('SH_TOGG', 'SH\nToggle', 'Toggle swap hands'),
  K('SH_TT', 'SH\nTT', 'Momentary swap when held, toggle when tapped'),
  K('SH_MON', 'SH\nMOn', 'Momentary swap hands on'),
  K('SH_MOFF', 'SH\nMOff', 'Momentary swap hands off'),
  K('SH_OFF', 'SH\nOff', 'Turn off swap hands'),
  K('SH_ON', 'SH\nOn', 'Turn on swap hands'),
  K('SH_OS', 'SH\nOS', 'One-shot swap hands'),
]

export const KEYCODES_BEHAVIOR_SWAP_HANDS_TAP: Keycode[] = [
  K('SH_T(kc)', 'SH_T\n(kc)', 'Swap hands when held, kc when tapped', { masked: true }),
]

export const KEYCODES_BEHAVIOR: Keycode[] = [
  ...KEYCODES_BEHAVIOR_MAGIC,
  ...KEYCODES_BEHAVIOR_MODE,
  ...KEYCODES_BEHAVIOR_AUDIO,
  ...KEYCODES_BEHAVIOR_HAPTIC,
  ...KEYCODES_BEHAVIOR_AUTOSHIFT,
  ...KEYCODES_BEHAVIOR_COMBO,
  ...KEYCODES_BEHAVIOR_KEY_OVERRIDE,
  ...KEYCODES_BEHAVIOR_CAPS_WORD,
  ...KEYCODES_BEHAVIOR_TAPPING_TERM,
  ...KEYCODES_BEHAVIOR_AUTOCORRECT,
  ...KEYCODES_BEHAVIOR_LEADER,
  ...KEYCODES_BEHAVIOR_REPEAT,
  ...KEYCODES_BEHAVIOR_SWAP_HANDS,
  ...KEYCODES_BEHAVIOR_SWAP_HANDS_TAP,
]

export const KEYCODES_LIGHTING_BL: Keycode[] = [
  K('BL_TOGG', 'BL\nToggle', 'Turn the backlight on or off'),
  K('BL_STEP', 'BL\nCycle', 'Cycle through backlight levels'),
  K('BL_BRTG', 'BL\nBreath', 'Toggle backlight breathing'),
  K('BL_ON', 'BL On', 'Set the backlight to max brightness'),
  K('BL_OFF', 'BL Off', 'Turn the backlight off'),
  K('BL_INC', 'BL +', 'Increase the backlight level', { cExportId: 'BL_UP' }),
  K('BL_DEC', 'BL - ', 'Decrease the backlight level', { cExportId: 'BL_DOWN' }),
]

export const KEYCODES_LIGHTING_RGB: Keycode[] = [
  K('RGB_TOG', 'RGB\nToggle', 'Toggle RGB lighting on or off'),
  K('RGB_MOD', 'RGB\nMode +', 'Next RGB mode'),
  K('RGB_RMOD', 'RGB\nMode -', 'Previous RGB mode'),
  K('RGB_HUI', 'Hue +', 'Increase hue'),
  K('RGB_HUD', 'Hue -', 'Decrease hue'),
  K('RGB_SAI', 'Sat +', 'Increase saturation'),
  K('RGB_SAD', 'Sat -', 'Decrease saturation'),
  K('RGB_VAI', 'Bright +', 'Increase value'),
  K('RGB_VAD', 'Bright -', 'Decrease value'),
  K('RGB_SPI', 'Effect +', 'Increase RGB effect speed'),
  K('RGB_SPD', 'Effect -', 'Decrease RGB effect speed'),
  K('RGB_M_P', 'RGB\nMode P', 'RGB Mode: Plain'),
  K('RGB_M_B', 'RGB\nMode B', 'RGB Mode: Breathe'),
  K('RGB_M_R', 'RGB\nMode R', 'RGB Mode: Rainbow'),
  K('RGB_M_SW', 'RGB\nMode SW', 'RGB Mode: Swirl'),
  K('RGB_M_SN', 'RGB\nMode SN', 'RGB Mode: Snake'),
  K('RGB_M_K', 'RGB\nMode K', 'RGB Mode: Knight Rider'),
  K('RGB_M_X', 'RGB\nMode X', 'RGB Mode: Christmas'),
  K('RGB_M_G', 'RGB\nMode G', 'RGB Mode: Gradient'),
  K('RGB_M_T', 'RGB\nMode T', 'RGB Mode: Test'),
  K('QK_VELOCIKEY_TOGGLE', 'Veloci\nkey', 'Toggle Velocikey (typing-speed-reactive lighting)', {
    alias: ['VK_TOGG'], cExportId: 'VK_TOGG',
  }),
]

export const KEYCODES_LIGHTING_MATRIX: Keycode[] = [
  K('RM_ON', 'RGBM\nOn', 'Turn on RGB Matrix'),
  K('RM_OFF', 'RGBM\nOff', 'Turn off RGB Matrix'),
  K('RM_TOGG', 'RGBM\nTogg', 'Toggle RGB Matrix on or off'),
  K('RM_NEXT', 'RGBM\nNext', 'Cycle through animations'),
  K('RM_PREV', 'RGBM\nPrev', 'Cycle through animations in reverse'),
  K('RM_HUEU', 'RGBM\nHue +', 'Cycle through hue'),
  K('RM_HUED', 'RGBM\nHue -', 'Cycle through hue in reverse'),
  K('RM_SATU', 'RGBM\nSat +', 'Increase the saturation'),
  K('RM_SATD', 'RGBM\nSat -', 'Decrease the saturation'),
  K('RM_VALU', 'RGBM\nBright +', 'Increase the brightness level'),
  K('RM_VALD', 'RGBM\nBright -', 'Decrease the brightness level'),
  K('RM_SPDU', 'RGBM\nSpeed +', 'Increase the animation speed'),
  K('RM_SPDD', 'RGBM\nSpeed -', 'Decrease the animation speed'),
]

export const KEYCODES_LIGHTING_LED_MATRIX: Keycode[] = [
  K('LM_ON', 'LED\nOn', 'Turn on LED Matrix'),
  K('LM_OFF', 'LED\nOff', 'Turn off LED Matrix'),
  K('LM_TOGG', 'LED\nTogg', 'Toggle LED Matrix on or off'),
  K('LM_NEXT', 'LED\nNext', 'Cycle through LED Matrix animations'),
  K('LM_PREV', 'LED\nPrev', 'Cycle through LED Matrix animations in reverse'),
  K('LM_BRIU', 'LED\nBright +', 'Increase LED Matrix brightness'),
  K('LM_BRID', 'LED\nBright -', 'Decrease LED Matrix brightness'),
  K('LM_SPDU', 'LED\nSpeed +', 'Increase LED Matrix animation speed'),
  K('LM_SPDD', 'LED\nSpeed -', 'Decrease LED Matrix animation speed'),
]

export const KEYCODES_LIGHTING: Keycode[] = [
  ...KEYCODES_LIGHTING_BL,
  ...KEYCODES_LIGHTING_RGB,
  ...KEYCODES_LIGHTING_MATRIX,
  ...KEYCODES_LIGHTING_LED_MATRIX,
]

export const KEYCODES_SYSTEM_FKEYS: Keycode[] = [
  K('KC_F13', 'F13'),
  K('KC_F14', 'F14'),
  K('KC_F15', 'F15'),
  K('KC_F16', 'F16'),
  K('KC_F17', 'F17'),
  K('KC_F18', 'F18'),
  K('KC_F19', 'F19'),
  K('KC_F20', 'F20'),
  K('KC_F21', 'F21'),
  K('KC_F22', 'F22'),
  K('KC_F23', 'F23'),
  K('KC_F24', 'F24'),
]

export const KEYCODES_SYSTEM_CONTROL: Keycode[] = [
  K('KC_PWR', 'Power', 'System Power Down', { alias: ['KC_SYSTEM_POWER'] }),
  K('KC_SLEP', 'Sleep', 'System Sleep', { alias: ['KC_SYSTEM_SLEEP'] }),
  K('KC_WAKE', 'Wake', 'System Wake', { alias: ['KC_SYSTEM_WAKE'] }),
  K('KC_EXEC', 'Exec', 'Execute', { alias: ['KC_EXECUTE'] }),
  K('KC_HELP', 'Help'),
  K('KC_SLCT', 'Select', { alias: ['KC_SELECT'] }),
  K('KC_STOP', 'Stop'),
  K('KC_AGIN', 'Again', { alias: ['KC_AGAIN'] }),
  K('KC_UNDO', 'Undo'),
  K('KC_CUT', 'Cut'),
  K('KC_COPY', 'Copy'),
  K('KC_PSTE', 'Paste', { alias: ['KC_PASTE'] }),
  K('KC_FIND', 'Find'),
]

export const KEYCODES_SYSTEM_APP: Keycode[] = [
  K('KC_CALC', 'Calc', 'Launch Calculator (Windows)', { alias: ['KC_CALCULATOR'] }),
  K('KC_MAIL', 'Mail', 'Launch Mail (Windows)'),
  K('KC_MSEL', 'Media\nPlayer', 'Launch Media Player (Windows)', {
    alias: ['KC_MEDIA_SELECT'],
  }),
  K('KC_MYCM', 'My\nPC', 'Launch My Computer (Windows)', { alias: ['KC_MY_COMPUTER'] }),
  K('KC_BRIU', 'Bright.\nUp', 'Increase the brightness of screen (Laptop)', {
    alias: ['KC_BRIGHTNESS_UP'],
  }),
  K('KC_BRID', 'Bright.\nDown', 'Decrease the brightness of screen (Laptop)', {
    alias: ['KC_BRIGHTNESS_DOWN'],
  }),
]

export const KEYCODES_SYSTEM_BROWSER: Keycode[] = [
  K('KC_WSCH', 'Browser\nSearch', 'Browser Search (Windows)', { alias: ['KC_WWW_SEARCH'] }),
  K('KC_WHOM', 'Browser\nHome', 'Browser Home (Windows)', { alias: ['KC_WWW_HOME'] }),
  K('KC_WBAK', 'Browser\nBack', 'Browser Back (Windows)', { alias: ['KC_WWW_BACK'] }),
  K('KC_WFWD', 'Browser\nForward', 'Browser Forward (Windows)', {
    alias: ['KC_WWW_FORWARD'],
  }),
  K('KC_WSTP', 'Browser\nStop', 'Browser Stop (Windows)', { alias: ['KC_WWW_STOP'] }),
  K('KC_WREF', 'Browser\nRefresh', 'Browser Refresh (Windows)', {
    alias: ['KC_WWW_REFRESH'],
  }),
  K('KC_WFAV', 'Browser\nFav.', 'Browser Favorites (Windows)', {
    alias: ['KC_WWW_FAVORITES'],
  }),
]

export const KEYCODES_SYSTEM_PLAYBACK: Keycode[] = [
  K('KC_MPRV', 'Media\nPrev', 'Previous Track', { alias: ['KC_MEDIA_PREV_TRACK'] }),
  K('KC_MNXT', 'Media\nNext', 'Next Track', { alias: ['KC_MEDIA_NEXT_TRACK'] }),
  K('KC_MUTE', 'Mute', 'Mute Audio', { alias: ['KC_AUDIO_MUTE'] }),
  K('KC_VOLD', 'Vol -', 'Volume Down', { alias: ['KC_AUDIO_VOL_DOWN'] }),
  K('KC_VOLU', 'Vol +', 'Volume Up', { alias: ['KC_AUDIO_VOL_UP'] }),
  K('KC__VOLDOWN', 'Vol -\nAlt', 'Volume Down Alternate', { cExportId: 'KC_KB_VOLUME_DOWN' }),
  K('KC__VOLUP', 'Vol +\nAlt', 'Volume Up Alternate', { cExportId: 'KC_KB_VOLUME_UP' }),
  K('KC_MSTP', 'Media\nStop', { alias: ['KC_MEDIA_STOP'] }),
  K('KC_MPLY', 'Media\nPlay', 'Play/Pause', { alias: ['KC_MEDIA_PLAY_PAUSE'] }),
  K('KC_MRWD', 'Prev\nTrack\n(macOS)', 'Previous Track / Rewind (macOS)', {
    alias: ['KC_MEDIA_REWIND'],
  }),
  K('KC_MFFD', 'Next\nTrack\n(macOS)', 'Next Track / Fast Forward (macOS)', {
    alias: ['KC_MEDIA_FAST_FORWARD'],
  }),
  K('KC_EJCT', 'Eject', 'Eject (macOS)', { alias: ['KC_MEDIA_EJECT'] }),
]

export const KEYCODES_SYSTEM_MOUSE: Keycode[] = [
  K('KC_MS_U', 'Mouse\nUp', 'Mouse Cursor Up', { alias: ['KC_MS_UP'] }),
  K('KC_MS_D', 'Mouse\nDown', 'Mouse Cursor Down', { alias: ['KC_MS_DOWN'] }),
  K('KC_MS_L', 'Mouse\nLeft', 'Mouse Cursor Left', { alias: ['KC_MS_LEFT'] }),
  K('KC_MS_R', 'Mouse\nRight', 'Mouse Cursor Right', { alias: ['KC_MS_RIGHT'] }),
  K('KC_BTN1', 'Mouse\n1', 'Mouse Button 1', { alias: ['KC_MS_BTN1'] }),
  K('KC_BTN2', 'Mouse\n2', 'Mouse Button 2', { alias: ['KC_MS_BTN2'] }),
  K('KC_BTN3', 'Mouse\n3', 'Mouse Button 3', { alias: ['KC_MS_BTN3'] }),
  K('KC_BTN4', 'Mouse\n4', 'Mouse Button 4', { alias: ['KC_MS_BTN4'] }),
  K('KC_BTN5', 'Mouse\n5', 'Mouse Button 5', { alias: ['KC_MS_BTN5'] }),
  K('KC_WH_U', 'Mouse\nWheel\nUp', { alias: ['KC_MS_WH_UP'] }),
  K('KC_WH_D', 'Mouse\nWheel\nDown', { alias: ['KC_MS_WH_DOWN'] }),
  K('KC_WH_L', 'Mouse\nWheel\nLeft', { alias: ['KC_MS_WH_LEFT'] }),
  K('KC_WH_R', 'Mouse\nWheel\nRight', { alias: ['KC_MS_WH_RIGHT'] }),
  K('KC_ACL0', 'Mouse\nAccel\n0', 'Set mouse acceleration to 0', {
    alias: ['KC_MS_ACCEL0'],
  }),
  K('KC_ACL1', 'Mouse\nAccel\n1', 'Set mouse acceleration to 1', {
    alias: ['KC_MS_ACCEL1'],
  }),
  K('KC_ACL2', 'Mouse\nAccel\n2', 'Set mouse acceleration to 2', {
    alias: ['KC_MS_ACCEL2'],
  }),
]

export const KEYCODES_SYSTEM_LOCK: Keycode[] = [
  K('KC_LCAP', 'Locking\nCaps', 'Locking Caps Lock', { alias: ['KC_LOCKING_CAPS'] }),
  K('KC_LNUM', 'Locking\nNum', 'Locking Num Lock', { alias: ['KC_LOCKING_NUM'] }),
  K('KC_LSCR', 'Locking\nScroll', 'Locking Scroll Lock', { alias: ['KC_LOCKING_SCROLL'] }),
  K('QK_LOCK', 'Lock', 'Hold down the next key pressed until the key is pressed again'),
]

export const KEYCODES_SYSTEM_JOYSTICK: Keycode[] = Array.from({ length: 32 }, (_, i) =>
  K(`JS_${i}`, `JS\n${i}`, `Joystick button ${i}`, {
    tooltipKey: `${KEYCODE_TOOLTIP_NS}.joystick`, tooltipParams: { n: i },
  }),
)

export const KEYCODES_SYSTEM: Keycode[] = [
  ...KEYCODES_SYSTEM_FKEYS,
  ...KEYCODES_SYSTEM_CONTROL,
  ...KEYCODES_SYSTEM_APP,
  ...KEYCODES_SYSTEM_BROWSER,
  ...KEYCODES_SYSTEM_PLAYBACK,
  ...KEYCODES_SYSTEM_MOUSE,
  ...KEYCODES_SYSTEM_LOCK,
  ...KEYCODES_SYSTEM_JOYSTICK,
]

export let KEYCODES_TAP_DANCE: Keycode[] = []
export let KEYCODES_USER: Keycode[] = []
export let KEYCODES_MACRO: Keycode[] = []
export let KEYCODES_MACRO_M: Keycode[] = []

export const KEYCODES_MACRO_BASE: Keycode[] = [
  K('DYN_REC_START1', 'DM1\nRec', 'Dynamic Macro 1 Rec Start', { alias: ['DM_REC1'], cExportId: 'DM_REC1' }),
  K('DYN_REC_START2', 'DM2\nRec', 'Dynamic Macro 2 Rec Start', { alias: ['DM_REC2'], cExportId: 'DM_REC2' }),
  K('DYN_REC_STOP', 'DM Rec\nStop', 'Dynamic Macro Rec Stop', { alias: ['DM_RSTP'], cExportId: 'DM_RSTP' }),
  K('DYN_MACRO_PLAY1', 'DM1\nPlay', 'Dynamic Macro 1 Play', { alias: ['DM_PLY1'], cExportId: 'DM_PLY1' }),
  K('DYN_MACRO_PLAY2', 'DM2\nPlay', 'Dynamic Macro 2 Play', { alias: ['DM_PLY2'], cExportId: 'DM_PLY2' }),
]

export const KEYCODES_MIDI_BASIC: Keycode[] = [
  K('MI_C', 'MI\nC', 'Midi send note C'),
  K('MI_Cs', 'MI\nC#/Db', 'Midi send note C#/Db', { alias: ['MI_Db'] }),
  K('MI_D', 'MI\nD', 'Midi send note D'),
  K('MI_Ds', 'MI\nD#/Eb', 'Midi send note D#/Eb', { alias: ['MI_Eb'] }),
  K('MI_E', 'MI\nE', 'Midi send note E'),
  K('MI_F', 'MI\nF', 'Midi send note F'),
  K('MI_Fs', 'MI\nF#/Gb', 'Midi send note F#/Gb', { alias: ['MI_Gb'] }),
  K('MI_G', 'MI\nG', 'Midi send note G'),
  K('MI_Gs', 'MI\nG#/Ab', 'Midi send note G#/Ab', { alias: ['MI_Ab'] }),
  K('MI_A', 'MI\nA', 'Midi send note A'),
  K('MI_As', 'MI\nA#/Bb', 'Midi send note A#/Bb', { alias: ['MI_Bb'] }),
  K('MI_B', 'MI\nB', 'Midi send note B'),
  ...Array.from({ length: 5 }, (_, oct) =>
    ['C', 'Cs', 'D', 'Ds', 'E', 'F', 'Fs', 'G', 'Gs', 'A', 'As', 'B'].map((note) =>
      K(`MI_${note}_${oct + 1}`, `MI\n${note}${oct + 1}`, `Midi send note ${note}${oct + 1}`, {
        cExportId: `MI_${note}${oct + 1}`,
        tooltipKey: `${KEYCODE_TOOLTIP_NS}.midiNote`, tooltipParams: { note, octave: oct + 1 },
      }),
    ),
  ).flat(),
  K('MI_ALLOFF', 'MI\nNotesOff', 'Midi send all notes OFF', { cExportId: 'MI_AOFF' }),
]

export const KEYCODES_MIDI_OCTAVE: Keycode[] = [
  K('MI_OCT_N2', 'MI\nOct-2', 'Midi set octave to -2', { cExportId: 'MI_OCN2' }),
  K('MI_OCT_N1', 'MI\nOct-1', 'Midi set octave to -1', { cExportId: 'MI_OCN1' }),
  K('MI_OCT_0', 'MI\nOct0', 'Midi set octave to 0', { cExportId: 'MI_OC0' }),
  K('MI_OCT_1', 'MI\nOct+1', 'Midi set octave to 1', { cExportId: 'MI_OC1' }),
  K('MI_OCT_2', 'MI\nOct+2', 'Midi set octave to 2', { cExportId: 'MI_OC2' }),
  K('MI_OCT_3', 'MI\nOct+3', 'Midi set octave to 3', { cExportId: 'MI_OC3' }),
  K('MI_OCT_4', 'MI\nOct+4', 'Midi set octave to 4', { cExportId: 'MI_OC4' }),
  K('MI_OCT_5', 'MI\nOct+5', 'Midi set octave to 5', { cExportId: 'MI_OC5' }),
  K('MI_OCT_6', 'MI\nOct+6', 'Midi set octave to 6', { cExportId: 'MI_OC6' }),
  K('MI_OCT_7', 'MI\nOct+7', 'Midi set octave to 7', { cExportId: 'MI_OC7' }),
  K('MI_OCTD', 'MI\nOctDN', 'Midi move down an octave'),
  K('MI_OCTU', 'MI\nOctUP', 'Midi move up an octave'),
]

export const KEYCODES_MIDI_TRANSPOSE: Keycode[] = [
  ...Array.from({ length: 13 }, (_, i) => {
    const n = i - 6
    const sign = n < 0 ? '' : n > 0 ? '+' : ''
    const cExportId = n < 0 ? `MI_TRN${Math.abs(n)}` : `MI_TR${n}`
    return K(
      `MI_TRNS_${n < 0 ? 'N' + Math.abs(n) : String(n)}`,
      `MI\nTrans${sign}${n}`,
      `Midi set transposition to ${n} semitones`,
      { cExportId, tooltipKey: `${KEYCODE_TOOLTIP_NS}.midiTranspose`, tooltipParams: { n } },
    )
  }),
  K('MI_TRNSD', 'MI\nTransDN', 'Midi decrease transposition', { cExportId: 'MI_TRSD' }),
  K('MI_TRNSU', 'MI\nTransUP', 'Midi increase transposition', { cExportId: 'MI_TRSU' }),
]

export const KEYCODES_MIDI_VELOCITY: Keycode[] = [
  ...Array.from({ length: 10 }, (_, i) =>
    K(`MI_VEL_${i + 1}`, `MI\nVel${i + 1}`, `Midi set velocity to ${i + 1}`, {
      cExportId: `MI_VL${i + 1}`,
      tooltipKey: `${KEYCODE_TOOLTIP_NS}.midiVelocity`, tooltipParams: { n: i + 1 },
    }),
  ),
  K('MI_VELD', 'MI\nVelDN', 'Midi decrease velocity'),
  K('MI_VELU', 'MI\nVelUP', 'Midi increase velocity'),
]

export const KEYCODES_MIDI_CHANNEL: Keycode[] = [
  ...Array.from({ length: 16 }, (_, i) =>
    K(`MI_CH${i + 1}`, `MI\nCH${i + 1}`, `Midi set channel to ${i + 1}`, {
      tooltipKey: `${KEYCODE_TOOLTIP_NS}.midiChannel`, tooltipParams: { n: i + 1 },
    }),
  ),
  K('MI_CHD', 'MI\nCHDN', 'Midi decrease channel', { cExportId: 'MI_CHND' }),
  K('MI_CHU', 'MI\nCHUP', 'Midi increase channel', { cExportId: 'MI_CHNU' }),
]

export const KEYCODES_MIDI_CONTROL: Keycode[] = [
  K('MI_SUS', 'MI\nSust', 'Midi Sustain', { cExportId: 'MI_SUST' }),
  K('MI_PORT', 'MI\nPort', 'Midi Portmento'),
  K('MI_SOST', 'MI\nSost', 'Midi Sostenuto'),
  K('MI_SOFT', 'MI\nSPedal', 'Midi Soft Pedal'),
  K('MI_LEG', 'MI\nLegat', 'Midi Legato'),
  K('MI_MOD', 'MI\nModul', 'Midi Modulation'),
  K('MI_MODSD', 'MI\nModulDN', 'Midi decrease modulation speed', { cExportId: 'MI_MODD' }),
  K('MI_MODSU', 'MI\nModulUP', 'Midi increase modulation speed', { cExportId: 'MI_MODU' }),
  K('MI_BENDD', 'MI\nBendDN', 'Midi bend pitch down', { cExportId: 'MI_BNDD' }),
  K('MI_BENDU', 'MI\nBendUP', 'Midi bend pitch up', { cExportId: 'MI_BNDU' }),
]

export const KEYCODES_MIDI_SEQUENCER: Keycode[] = [
  K('SQ_ON', 'SQ\nOn', 'Sequencer on'),
  K('SQ_OFF', 'SQ\nOff', 'Sequencer off'),
  K('SQ_TOGG', 'SQ\nToggle', 'Toggle sequencer'),
  K('SQ_TMPD', 'SQ\nTempo-', 'Decrease sequencer tempo'),
  K('SQ_TMPU', 'SQ\nTempo+', 'Increase sequencer tempo'),
  K('SQ_RESD', 'SQ\nRes-', 'Decrease sequencer resolution'),
  K('SQ_RESU', 'SQ\nRes+', 'Increase sequencer resolution'),
  K('SQ_SALL', 'SQ\nAll', 'Select all sequencer steps'),
  K('SQ_SCLR', 'SQ\nClear', 'Clear all sequencer steps'),
]

export const KEYCODES_MIDI_ADVANCED: Keycode[] = [
  ...KEYCODES_MIDI_OCTAVE,
  ...KEYCODES_MIDI_TRANSPOSE,
  ...KEYCODES_MIDI_VELOCITY,
  ...KEYCODES_MIDI_CHANNEL,
  ...KEYCODES_MIDI_CONTROL,
  ...KEYCODES_MIDI_SEQUENCER,
]

export let KEYCODES_MIDI: Keycode[] = []

// Hidden keycodes: TD(0)-TD(255)
export const KEYCODES_HIDDEN: Keycode[] = Array.from({ length: 256 }, (_, x) =>
  K(`TD(${x})`, `TD(${x})`),
)

// --- Global keycode maps ---

export let KEYCODES: Keycode[] = []
export let KEYCODES_MAP: Map<string, Keycode> = new Map()
export let RAWCODES_MAP: Map<number, Keycode> = new Map()

// --- Setters for mutable arrays (used by keycodes-utils.ts) ---

export function setKeycodeLayersSpecial(arr: Keycode[]): void { KEYCODES_LAYERS_SPECIAL = arr }
export function setKeycodeLayersMO(arr: Keycode[]): void { KEYCODES_LAYERS_MO = arr }
export function setKeycodeLayersDF(arr: Keycode[]): void { KEYCODES_LAYERS_DF = arr }
export function setKeycodeLayersPDF(arr: Keycode[]): void { KEYCODES_LAYERS_PDF = arr }
export function setKeycodeLayersTG(arr: Keycode[]): void { KEYCODES_LAYERS_TG = arr }
export function setKeycodeLayersTT(arr: Keycode[]): void { KEYCODES_LAYERS_TT = arr }
export function setKeycodeLayersOSL(arr: Keycode[]): void { KEYCODES_LAYERS_OSL = arr }
export function setKeycodeLayersTO(arr: Keycode[]): void { KEYCODES_LAYERS_TO = arr }
export function setKeycodeLayersLT(arr: Keycode[]): void { KEYCODES_LAYERS_LT = arr }
export function setKeycodeLayersLM(arr: Keycode[]): void { KEYCODES_LAYERS_LM = arr }
export function setKeycodeLayers(arr: Keycode[]): void { KEYCODES_LAYERS = arr }
export function setKeycodeMacroM(arr: Keycode[]): void { KEYCODES_MACRO_M = arr }
export function setKeycodeMacro(arr: Keycode[]): void { KEYCODES_MACRO = arr }
export function setKeycodeTapDance(arr: Keycode[]): void { KEYCODES_TAP_DANCE = arr }
export function setKeycodeUser(arr: Keycode[]): void { KEYCODES_USER = arr }
export function setKeycodeMidi(arr: Keycode[]): void { KEYCODES_MIDI = arr }

// --- Re-export types and utils for backward compatibility ---

export type { KeycodeOptions, CustomKeycodeDefinition, KeyboardKeycodeContext } from './keycodes-types'
export type { KeycodeGroup } from './keycodes-utils'
export {
  resolve,
  isLMKeycode,
  getAvailableLMMods,
  serialize,
  serializeForCExport,
  deserialize,
  normalize,
  isMask,
  isBasic,
  isModMaskKeycode,
  isModifiableKeycode,
  extractModMask,
  extractBasicKey,
  buildModMaskKeycode,
  isModTapKeycode,
  buildModTapKeycode,
  isLTKeycode,
  extractLTLayer,
  buildLTKeycode,
  isSHTKeycode,
  buildSHTKeycode,
  extractLMLayer,
  extractLMMod,
  buildLMKeycode,
  isTapDanceKeycode,
  getTapDanceIndex,
  isResetKeycode,
  isMacroKeycode,
  getMacroIndex,
  findKeycode,
  findKeycodeByLabel,
  findOuterKeycode,
  findInnerKeycode,
  findByRecorderAlias,
  findByQmkId,
  keycodeLabel,
  codeToLabel,
  keycodeTooltip,
  resolveSnapshotLabel,
  keycodeGroup,
  getLayerOpTarget,
  getKeycodeRevision,
  getRawcodesProtocol,
  recreateKeycodes,
  createUserKeycodes,
  createCustomUserKeycodes,
  createMidiKeycodes,
  recreateKeyboardKeycodes,
  getProtocol,
  setProtocol,
} from './keycodes-utils'

// --- Initialize ---
// Import recreateKeycodes to trigger initial setup
import { recreateKeycodes as _initRecreateKeycodes } from './keycodes-utils'
_initRecreateKeycodes()
