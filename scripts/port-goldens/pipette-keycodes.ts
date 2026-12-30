// SPDX-License-Identifier: GPL-2.0-or-later
// Records what the TypeScript keycode modules return into the fixtures of
// src-tauri/crates/pipette-keycodes, and generates the static data of that
// crate (src/data/*.rs) from the same modules.
//
//   npx tsx scripts/port-goldens/pipette-keycodes.ts
//
// The TypeScript modules keep their state in module variables, so every
// keyboard context is recorded in a process of its own.

import { execFileSync } from 'node:child_process'
import { mkdirSync, writeFileSync } from 'node:fs'
import { dirname, resolve as resolvePath } from 'node:path'
import { fileURLToPath } from 'node:url'
import * as K from '../../src/shared/keycodes/keycodes'
import { decodeAnyKeycode } from '../../src/shared/keycodes/keycodes-any-keycode'
import { keycodesV5 } from '../../src/shared/keycodes/keycodes-v5'
import { keycodesV6 } from '../../src/shared/keycodes/keycodes-v6'
import { withDeserializeProtocol, withSerializeProtocol } from '../../src/shared/keycodes/with-protocol'
import { keycodeTooltipKey, sanitizeQmkIdForKey } from '../../src/shared/keycodes/keycodes-tooltip-key'
import { isKeycodeValue, isMacroKeycodeValue } from '../../src/shared/keycodes/keycode-range'
import { convertKeycode, isKnownVialProtocol, keycodesDiffer } from '../../src/shared/keycodes/convert-keycode'
import { buildKeymapRewriteTable, rewriteNumericKeycode } from '../../src/shared/keymap/keymap-apply'
import { firstCodePoint, getForwardMap, getReverseMap, parseLayoutEntry } from '../../src/shared/keymap/layout-parse'

const SCRIPT = fileURLToPath(import.meta.url)
const CRATE = resolvePath(dirname(SCRIPT), '../../src-tauri/crates/pipette-keycodes')
const FIXTURES = `${CRATE}/tests/fixtures`
const DATA = `${CRATE}/src/data`

// --- Contexts ---

interface ContextSpec {
  vialProtocol: number
  layers: number
  macroCount: number
  tapDanceCount: number
  customKeycodes: K.CustomKeycodeDefinition[] | null
  midi: string
  supportedFeatures: string[]
}

const ALL_FEATURES = ['caps_word', 'layer_lock', 'persistent_default_layer', 'repeat_key']

const CUSTOM: K.CustomKeycodeDefinition[] = [
  { name: 'CUSTOM_1', title: 'Custom One', shortName: 'C1' },
  {},
  { name: 'ONLY_NAME' },
  { title: 'Only Title' },
  { shortName: 'S' },
  // A custom name that is also a keycode name.
  { name: 'KC_B', title: 'Shadow', shortName: 'SB' },
  { name: '', title: '', shortName: '' },
]

function keyboard(vialProtocol: number, rest: Partial<ContextSpec>): ContextSpec {
  return {
    vialProtocol, layers: 4, macroCount: 16, tapDanceCount: 32,
    customKeycodes: null, midi: '', supportedFeatures: [], ...rest,
  }
}

const BIG: Partial<ContextSpec> = {
  layers: 32, macroCount: 256, tapDanceCount: 256, midi: 'advanced', supportedFeatures: ALL_FEATURES,
}
const CUSTOM_BOARD: Partial<ContextSpec> = {
  layers: 2, macroCount: 0, tapDanceCount: 0, customKeycodes: CUSTOM, midi: 'basic',
  supportedFeatures: ['caps_word', 'repeat_key'],
}

/** A context without `keyboard` is the state before a keyboard connects.
 *  `scopes` are further protocols to record the context under. */
const CONTEXTS: Record<string, { protocol: number; keyboard?: ContextSpec; scopes?: number[] }> = {
  none6: { protocol: 6 },
  none5: { protocol: 5 },
  vk6: { protocol: 6, keyboard: keyboard(6, {}) },
  vk5: { protocol: 5, keyboard: keyboard(5, {}) },
  big6: { protocol: 6, keyboard: keyboard(6, BIG), scopes: [9] },
  big5: { protocol: 5, keyboard: keyboard(5, BIG) },
  custom6: { protocol: 6, keyboard: keyboard(6, CUSTOM_BOARD) },
  custom5: { protocol: 5, keyboard: keyboard(5, CUSTOM_BOARD) },
  odd9: {
    protocol: 9,
    keyboard: keyboard(9, {
      layers: 3, macroCount: 1, tapDanceCount: 1, customKeycodes: [], midi: 'advanced',
      supportedFeatures: ['layer_lock', 'persistent_default_layer'],
    }),
  },
  // Neither 5 nor 6, with more layers than protocol 5 has `TO` numbers for.
  wide9: { protocol: 9, keyboard: keyboard(9, { layers: 32, midi: 'basic' }) },
  mid6: {
    protocol: 6,
    keyboard: keyboard(6, { layers: 16, macroCount: 128, tapDanceCount: 0, midi: 'none' }),
  },
}

function apply(name: string): void {
  const spec = CONTEXTS[name]
  if (spec.keyboard) {
    K.recreateKeyboardKeycodes({
      ...spec.keyboard,
      supportedFeatures: new Set(spec.keyboard.supportedFeatures),
    })
  } else {
    K.setProtocol(spec.protocol)
    K.recreateKeycodes()
  }
}

// --- Helpers ---

function fnv(lines: string[]): number {
  let hash = 0x811c9dc5
  for (const line of lines) {
    for (const byte of Buffer.from(`${line}\n`, 'utf8')) {
      hash = Math.imul(hash ^ byte, 0x01000193) >>> 0
    }
  }
  return hash
}

const WIDE_CODES = [
  -0x1fff, -257, -256, -1, 0x10000, 0x10004, 0x10204, 0x15700, 0x17c00, 0x99900, 0x999c3,
  0x999d0, 0x999d4, 0x99a0f, 0x99aff, 0x99b00, 0x100000004, 2 ** 40 + 0x204, 0x80000000,
  0xffffffff,
]

/** Codes recorded one by one, so that a failure shows what differs; the block
 *  hashes cover the rest. */
function sampleCodes(lows: number[] = [0x04, 0xf0]): number[] {
  const codes = new Set<number>()
  for (let hi = 0; hi < 256; hi++) {
    for (const lo of lows) codes.add((hi << 8) | lo)
  }
  for (const v of [0x01, 0x28, 0x87, 0xff, 0x56f6, 0x5604, 0x6011, 0x7c01, 0x7c79]) codes.add(v)
  for (const v of Object.values(keycodesV5.kc)) codes.add(v)
  for (const v of WIDE_CODES) codes.add(v)
  return [...codes]
}

const bit = (b: boolean): string => (b ? '1' : '0')

/** Everything derived from one numeric code, as one line. */
function codeLine(code: number): string {
  const predicates = [
    K.isLMKeycode(code), K.isModMaskKeycode(code), K.isModifiableKeycode(code),
    K.isModTapKeycode(code), K.isLTKeycode(code), K.isSHTKeycode(code),
    K.isTapDanceKeycode(code), K.isResetKeycode(code), K.isMacroKeycode(code),
  ].map(bit).join('')
  const numbers = [
    K.getMacroIndex(code), K.getTapDanceIndex(code), K.extractModMask(code),
    K.extractBasicKey(code), K.extractLTLayer(code), K.extractLMLayer(code),
    K.extractLMMod(code),
  ].join(',')
  return [K.serialize(code), K.serializeForCExport(code), K.codeToLabel(code), predicates, numbers].join('|')
}

/** All idents, aliases and table names that can be looked up. */
function knownIds(): string[] {
  const ids = new Set<string>(Object.keys(keycodesV6.kc))
  for (const kc of K.KEYCODES) {
    ids.add(kc.qmkId)
    ids.add(kc.qmkId.replace('(kc)', ''))
    for (const a of kc.alias) ids.add(a)
    if (kc.cExportId !== undefined) ids.add(kc.cExportId)
  }
  for (const kc of K.qmkIdToKeycode.values()) for (const a of kc.alias) ids.add(a)
  for (const a of K.recorderAliasToKeycode.keys()) ids.add(a)
  for (const id of EDGE_IDS) ids.add(id)
  return [...ids]
}

const EDGE_IDS = [
  '', 'kc', 'KC_TRANS', 'NONEXISTENT_KEY', 'LSFT(KC_A)', 'LSFT(KC_AB', 'LSFT(', 'LSFT()',
  'LSFT(kc)', 'LSFT(KC_A))', 'C_S(KC_A)', 'LCS(KC_A)', 'LT0(KC_A)', 'LT1(KC_SPACE)', 'LT3(KC_A)',
  'LT5(KC_A)', 'LT12(KC_SPC)', 'LT31(KC_A)', 'LT0', 'LT1(', 'LT1()', 'LM0(MOD_LCTL)',
  'LM3(MOD_LSFT)', 'LM15(MOD_HYPR)', 'LM1(0x3)', 'LM1(MOD_LCTL|MOD_LSFT)', 'MO(1)', 'MO(5)',
  'MO(31)', 'MO(-1)', 'MO(abc)', 'MO', 'TG(2)', 'TO(3)', 'TO(16)', 'DF(0)', 'PDF(4)', 'OSL(5)',
  'TT(6)', 'M0', 'M3', 'M20', 'M255', 'M300', 'TD(0)', 'TD(5)', 'TD(200)', 'USER00', 'USER05',
  'USER63', 'CUSTOM_1', 'ONLY_NAME', 'MT(MOD_LSFT, KC_A)', 'LT(2, KC_A)', 'LSFT_T(KC_E)',
  'SH_T(KC_A)', 'OSM(MOD_LSFT)', 'QK_BOOT', 'RESET', 'FN_MO13', 'QK_LAYER_LOCK', 'MI_C_1',
  'JS_0', 'KC_JPN', 'KC_MENU', 'KC_DN', 'KC_PAGEUP', 'RALT(KC_A)', 'XYZ(KC_A)', 'XYZ(QQ)',
  '(KC_A)', 'KC_(', '0x04', '0xffff', '42', 'LT99999999999999999999(KC_A)', 'MO(007)',
  'LT1(KC_A)\n', 'LT1(a\nb)', 'LT1(a\u2028b)', 'ÅBC(ä)', 'LSFT(é)', 'LSFT(KC_😀',
]

/** The protocol scopes that everything is recorded under. */
function views(name: string): Record<string, <T>(body: () => T) => T> {
  const { protocol, scopes = [] } = CONTEXTS[name]
  const other = protocol === 6 ? 5 : 6
  const all: Record<string, <T>(body: () => T) => T> = {
    self: (body) => body(),
    ser: (body) => withSerializeProtocol(other, body),
  }
  for (const p of scopes) all[`ser${p}`] = (body) => withSerializeProtocol(p, body)
  return all
}

/** What reading names gives, which is all a deserialize scope is for. */
function readings(ids: string[], exprs: string[]): Pick<ViewRecord, 'ids' | 'exprs'> {
  return {
    ids: ids.map((id) => [id, K.deserialize(id)]),
    exprs: exprs.map((e) => [e, decodeAnyKeycode(e), K.deserialize(e)]),
  }
}

// --- Any keycode expressions ---

const ANY_FUNCTIONS = [
  'LCTL', 'LSFT', 'LALT', 'LGUI', 'RCTL', 'RSFT', 'RALT', 'RGUI', 'LOPT', 'LCMD', 'LWIN', 'ALGR',
  'ROPT', 'RCMD', 'RWIN', 'C', 'S', 'A', 'G', 'C_S', 'HYPR', 'MEH', 'LCAG', 'SGUI', 'SCMD', 'SWIN',
  'LSG', 'LCA', 'LSA', 'LAG', 'LCSG', 'LSAG', 'RSA', 'RCS', 'RCA', 'SAGR', 'LCG', 'RCG', 'RSG',
  'RAG', 'RMEH', 'RCSG', 'RCAG', 'RSAG', 'RHYPR', 'LT', 'TO', 'MO', 'DF', 'TG', 'OSL', 'LM',
  'OSM', 'TT', 'MT', 'TD', 'SH_T', 'LCTL_T', 'RCTL_T', 'CTL_T', 'LSFT_T', 'RSFT_T', 'SFT_T',
  'LALT_T', 'RALT_T', 'LOPT_T', 'ROPT_T', 'ALGR_T', 'ALT_T', 'OPT_T', 'LGUI_T', 'RGUI_T',
  'LCMD_T', 'LWIN_T', 'RCMD_T', 'RWIN_T', 'GUI_T', 'CMD_T', 'WIN_T', 'C_S_T', 'MEH_T', 'LCAG_T',
  'RCAG_T', 'HYPR_T', 'ALL_T', 'SGUI_T', 'SCMD_T', 'SWIN_T', 'LSG_T', 'LCA_T', 'LSA_T', 'LAG_T',
  'RSA_T', 'RCS_T', 'SAGR_T', 'LCG_T', 'LCSG_T', 'LSAG_T', 'RCA_T', 'RCG_T', 'RSG_T', 'RAG_T',
  'RCSG_T', 'RSAG_T', 'RMEH_T', 'RALL_T', 'LT0', 'LT7', 'LT15', 'LT16', 'LT00', 'LM0', 'LM7',
  'LM15', 'LM16', 'NOPE', 'PDF',
]

function expressions(): string[] {
  const out = new Set<string>([
    '', ' ', '  KC_A  ', 'KC_A', 'KC_A KC_B', 'KC_A#', 'TOTALLY_INVALID_THING', '0x04', '0XFF',
    '0x', '0xg', '1abc', '12AB(1)', '42', '007', '0xFF & 0x0F', '0xFF ^ 0x0F', '0x03 | 0xFF & 0xF0',
    '(MOD_LCTL | MOD_LSFT)', 'MOD_LCTL | MOD_LSFT', '0x100 + 1', '10 - 3', '1 << 8', '0xFF00 >> 8',
    '-1 + 2', '-1', '- 1', '+5', '--3', '-+-3', '0 - 1', '-0', '1 < 2', '1 << 33', '1 << 31',
    '1 << -1', '-1 >> 0', '-1 >> 28', '0x80000000 | 0', '0xFFFFFFFF + 5', '0x100000001 & 3',
    '99999999999999999999', '999999999999999999999999999999', '0xFFFFFFFFFFFFFFFFFFFF & 0xFF',
    '-99999999999999999999', '18446744073709551615 | 1', '9007199254740993 + 0', '1 +', '+', '(',
    ')', '()', '(1', '1)', '((1))', 'LSFT(KC_A', 'LSFT KC_A)', 'LSFT()', 'LSFT(,)', 'LSFT(1,)',
    'KC_A,KC_B', 'LT(1,KC_E)', 'LT (1, KC_E)', 'LT\n(1,KC_E)', 'LT\u00a0(1,KC_E)', '\ufeffKC_A',
    'KC_A\u0085', 'KC_A\u3000', 'KC_A;', 'é', 'KC_é', '１２', 'LSFT(LCTL(KC_A))',
    'LT(MOD_LCTL, LSFT(KC_A))', 'CUSTOM_1', 'LSFT(CUSTOM_1)', 'LSFT(KC_B)', 'ONLY_NAME', 'USER00',
    'USER05', 'M0', 'LSFT(M0)', 'LSFT(M1) | 0', 'kc', 'LSFT(kc)', 'MO(1,2)', 'MT(5)', 'LT(5)',
    'LM(3)', 'MT(MOD_MEH, KC_A)', 'LM(1, MOD_RCTL)', 'OSM(MOD_LSFT)', 'TD(300)', 'TO(31)',
    `${'('.repeat(100)}1${')'.repeat(100)}`, `${'-'.repeat(101)}1`,
  ])
  for (const f of ANY_FUNCTIONS) {
    for (const args of ['KC_A', '1', '3, KC_B', '', '1, 2, 3', 'MOD_RSFT', '0x1ff, 0x1ff', '-1']) {
      out.add(`${f}(${args})`)
    }
  }
  const vocabulary = [
    'KC_A', 'KC_1', 'MOD_LSFT', 'LSFT(', 'LT(', 'MT(', 'MO(', 'TO(', 'S(', '(', ')', ',', '|', '&',
    '^', '+', '-', '<<', '>>', ' ', '1', '7', '0x10', '0xffff', '!', 'USER01', 'QK_BOOT',
  ]
  let seed = 12345
  const random = (n: number): number => {
    seed = (Math.imul(seed, 1103515245) + 12345) >>> 0
    return (seed >>> 8) % n
  }
  for (let i = 0; i < 700; i++) {
    let s = ''
    for (let n = 1 + random(7); n > 0; n--) s += vocabulary[random(vocabulary.length)]
    out.add(s)
  }
  // Well formed expressions, so that most of them have a value.
  const atom = ['KC_A', 'KC_TAB', 'MOD_LCTL', 'MOD_RGUI', '3', '0x2f', '0xffff', 'KC_EXLM']
  const build = (depth: number): string => {
    const pick = depth > 2 ? 0 : random(5)
    if (pick === 0) return atom[random(atom.length)]
    if (pick === 1) return `${ANY_FUNCTIONS[random(ANY_FUNCTIONS.length)]}(${build(depth + 1)})`
    if (pick === 2) {
      return `${['LT', 'MT', 'LM'][random(3)]}(${build(depth + 1)}, ${build(depth + 1)})`
    }
    const op = ['|', '&', '^', '+', '-', '<<', '>>'][random(7)]
    if (pick === 3) return `${build(depth + 1)} ${op} ${build(depth + 1)}`
    return `-(${build(depth + 1)})`
  }
  for (let i = 0; i < 500; i++) out.add(build(0))
  return [...out]
}

// --- Per context recording ---

function recordContext(name: string): void {
  apply(name)
  const spec = CONTEXTS[name]
  const protocol = spec.protocol

  const table: unknown[] = []
  const indices = new Map<K.Keycode, number>()
  const index = (kc: K.Keycode): number => {
    let i = indices.get(kc)
    if (i === undefined) {
      i = table.length
      indices.set(kc, i)
      table.push({
        qmkId: kc.qmkId, cExportId: kc.cExportId ?? null, label: kc.label,
        tooltip: kc.tooltip ?? null, tooltipKey: kc.tooltipKey ?? null,
        tooltipParams: kc.tooltipParams ?? null, masked: kc.masked,
        printable: kc.printable ?? null, alias: kc.alias,
        requiresFeature: kc.requiresFeature ?? null, hidden: kc.hidden,
      })
    }
    return i
  }
  const optional = (kc: K.Keycode | undefined): number | null => (kc ? index(kc) : null)

  const categories: Record<string, number[]> = {}
  for (const [exportName, value] of Object.entries(K)) {
    if (exportName.startsWith('KEYCODES') && Array.isArray(value)) {
      categories[exportName] = (value as K.Keycode[]).map(index)
    }
  }
  const keycodesMap = [...K.KEYCODES_MAP].map(([key, kc]) => [key, index(kc)])
  const recorderAliases = [...K.recorderAliasToKeycode].map(([a, kc]) => [a, kc.qmkId])

  const ids = knownIds()
  const exprs = expressions()
  const lookups: LookupRow[] = ids.map((id) => [
    id,
    optional(K.findKeycode(id)),
    optional(K.findByQmkId(id)),
    optional(K.findOuterKeycode(id)),
    optional(K.findInnerKeycode(id)),
    optional(K.findByRecorderAlias(id)),
    K.isMask(id),
    K.keycodeLabel(id),
    K.keycodeTooltip(id) ?? null,
    K.keycodeTooltip(id, (kc) => kc.tooltipKey) ?? null,
    K.resolveSnapshotLabel(id),
  ])
  const labels = new Set<string>(['', 'nope'])
  for (const kc of K.KEYCODES) labels.add(kc.label)
  const byLabel = [...labels].map((l) => [l, optional(K.findKeycodeByLabel(l))])

  const recorded: Record<string, ViewRecord> = {}
  const samples = sampleCodes()
  for (const [viewName, run] of Object.entries(views(name))) {
    recorded[viewName] = run(() => {
      const blocks: number[] = []
      for (let hi = 0; hi < 256; hi++) {
        const lines: string[] = []
        for (let lo = 0; lo < 256; lo++) lines.push(codeLine((hi << 8) | lo))
        blocks.push(fnv(lines))
      }
      const builds: number[][] = []
      for (const a of [0, 1, 2, 3, 15, 16, 17, 31, 32, 0xff, 0x1ff, -1]) {
        for (const b of [0, 4, 0x2c, 0xff, 0x104, -1]) {
          builds.push([
            a, b,
            K.buildModMaskKeycode(a, b), K.buildModTapKeycode(a, b), K.buildLTKeycode(a, b),
            K.buildSHTKeycode(b), K.buildLMKeycode(a, b),
          ])
        }
      }
      return {
        blocks,
        samples: samples.map((code) => `${code}|${codeLine(code)}`),
        // Which of two keycodes with one number won.
        rawcodes: [...K.RAWCODES_MAP].map(([code, kc]) => [code, index(kc)]),
        lmMods: K.getAvailableLMMods().map((kc) => kc.qmkId),
        ...readings(ids, exprs),
        normalized: ids.map((id) => [id, K.normalize(id), K.isBasic(id)]),
        builds,
      }
    })
  }
  const read = withDeserializeProtocol(protocol === 6 ? 5 : 6, () => readings(ids, exprs))

  const record: ContextRecord = {
    protocol,
    keyboard: spec.keyboard ?? null,
    keycodes: table,
    categories,
    keycodesMap,
    recorderAliases,
    lookups,
    byLabel,
    views: recorded,
    read,
  }
  process.stdout.write(JSON.stringify(record))
}

// --- Pooling of the contexts ---

type LookupRow = [
  string, number | null, number | null, number | null, number | null, number | null,
  boolean, string, string | null, string | null, unknown,
]

interface ViewRecord {
  blocks: number[]
  samples: string[]
  rawcodes: number[][]
  lmMods: string[]
  ids: unknown[]
  exprs: unknown[]
  normalized: unknown[]
  builds: number[][]
}

interface ContextRecord {
  protocol: number
  keyboard: ContextSpec | null
  keycodes: unknown[]
  categories: Record<string, number[]>
  keycodesMap: (string | number)[][]
  recorderAliases: string[][]
  lookups: LookupRow[]
  byLabel: (string | number | null)[][]
  views: Record<string, ViewRecord>
  read: Pick<ViewRecord, 'ids' | 'exprs'>
}

/** Values that many contexts share, stored once. */
class Pool {
  readonly values: unknown[] = []
  private readonly positions = new Map<string, number>()

  add(value: unknown): number {
    const key = JSON.stringify(value)
    let position = this.positions.get(key)
    if (position === undefined) {
      position = this.values.length
      this.values.push(value)
      this.positions.set(key, position)
    }
    return position
  }
}

/** Positions as `[start, length, start, length, ...]`. */
function runs(positions: number[]): number[] {
  const out: number[] = []
  for (const p of positions) {
    const last = out.length - 2
    if (last >= 0 && out[last] + out[last + 1] === p) out[last + 1]++
    else out.push(p, 1)
  }
  return out
}

function recordContexts(): void {
  const keycodes = new Pool()
  const rows = new Pool()
  const contexts: Record<string, unknown> = {}
  const pooled = (values: unknown[]): number[] => runs(values.map((v) => rows.add(v)))
  for (const name of Object.keys(CONTEXTS)) {
    const output = execFileSync(process.execPath, [...process.execArgv, SCRIPT, 'context', name], {
      maxBuffer: 1 << 28,
    })
    const record = JSON.parse(output.toString('utf8')) as ContextRecord
    const global = record.keycodes.map((kc) => keycodes.add(kc))
    const at = (i: number | null): number | null => (i === null ? null : global[i])
    const categories = Object.fromEntries(
      Object.entries(record.categories).map(([k, v]) => [k, runs(v.map((i) => global[i]))]),
    )
    const views = Object.fromEntries(
      Object.entries(record.views).map(([view, v]) => [view, {
        blocks: v.blocks,
        samples: pooled(v.samples),
        rawcodes: pooled(v.rawcodes.map(([code, i]) => [code, global[i]])),
        lmMods: v.lmMods,
        ids: pooled(v.ids),
        exprs: pooled(v.exprs),
        normalized: pooled(v.normalized),
        builds: pooled(v.builds),
      }]),
    )
    contexts[name] = {
      protocol: record.protocol,
      keyboard: record.keyboard,
      categories,
      keycodesMap: pooled(record.keycodesMap.map(([key, i]) => [key, global[i as number]])),
      recorderAliases: pooled(record.recorderAliases),
      lookups: pooled(record.lookups.map(([id, a, b, c, d, e, ...rest]) =>
        [id, at(a), at(b), at(c), at(d), at(e), ...rest])),
      byLabel: pooled(record.byLabel.map(([label, i]) => [label, at(i as number | null)])),
      views,
      read: { ids: pooled(record.read.ids), exprs: pooled(record.read.exprs) },
    }
  }
  writeJson('contexts.json', { keycodes: keycodes.values, rows: rows.values, contexts })
}

function writeJson(file: string, value: unknown): void {
  writeFileSync(`${FIXTURES}/${file}`, `${JSON.stringify(value)}\n`)
}

// --- Fixtures that need no keyboard context ---

const COLEMAK: Record<string, string> = {
  KC_E: 'F', KC_R: 'P', KC_T: 'G', KC_Y: 'J', KC_U: 'L', KC_I: 'U', KC_O: 'Y', KC_P: ';',
  KC_S: 'R', KC_D: 'S', KC_F: 'T', KC_G: 'D', KC_J: 'N', KC_K: 'E', KC_L: 'I', KC_SCOLON: 'O',
  KC_N: 'K',
}

const DVORAK_HUB: Record<string, string> = {
  KC_Q: "'", KC_W: ',', KC_E: '.', KC_R: 'P', KC_T: 'Y', KC_Y: 'F', KC_U: 'G', KC_I: 'C',
  KC_O: 'R', KC_P: 'L', KC_LBRACKET: '/', KC_RBRACKET: '=', KC_A: 'A', KC_S: 'O', KC_D: 'E',
  KC_F: 'U', KC_G: 'I', KC_H: 'D', KC_J: 'H', KC_K: 'T', KC_L: 'N', KC_SCOLON: 'S',
  KC_QUOTE: '-', KC_Z: ';', KC_X: 'Q', KC_C: 'J', KC_V: 'K', KC_B: 'X', KC_N: 'B', KC_M: 'M',
  KC_COMMA: 'W', KC_DOT: 'V', KC_SLASH: 'Z',
}

const KEY_LABEL_MAPS: Record<string, string>[] = [
  COLEMAK,
  DVORAK_HUB,
  { ...DVORAK_HUB, KC_MINUS: '[', KC_EQUAL: ']' },
  { KC_LBRACKET: '`\n@', KC_RBRACKET: '{\n[', KC_2: '"\n2', KC_6: '&\n6', KC_MINUS: '=\n-', KC_GRAVE: 'E/J' },
  { KC_A: 'b' },
  { KC_A: 'b', KC_B: 'a' },
  { KC_GRAVE: 'KC_LALT' },
  { KC_A: 'kc' },
  { NOT_A_REAL_KEYCODE: 'F' },
  { KC_E: 'F', KC_R: 'F' },
  { KC_E: 'あ' },
  { KC_E: '😀' },
  { KC_E: '' },
  { KC_E: 'ab' },
  { KC_E: 'E    x' },
  {},
  { 'OSM(MOD_LSFT)': 'F' },
  { 'TD(0)': 'F' },
  { 'LSFT(KC_E)': 'F' },
  { kc: 'a' },
  { KC_EXLM: 'a' },
  { KC_TRNS: 'a', KC_A: 'a' },
  { KC_NO: 'n', KC_N: 'n' },
  { LSFT: 'a' },
  { M0: 'a' },
  { KC_ENTER: 'a', KC_A: 'b' },
  { KC_1: '2', KC_2: '1' },
  { KC_A: 'B', KC_B: 'A', KC_C: 'D', KC_D: 'C' },
  { KC_MINS: 'a' },
]

const LAYOUT_STRINGS = [
  '', 'F', '?\n6', 'Ç    ~', '\\\n/    |', 'AB    C', 'Ç', 'a\nb\nc', '\n', 'x\n', '\ny',
  '    ', '    a', 'a    ', 'a     b', 'a    b    c', '😀', '😀x', 'q    w\ne    r', 'İ', 'Σ',
]

const LAYOUTS: Record<string, string>[] = [
  {},
  COLEMAK,
  { KC_GRAVE: '\\\n/    |', KC_RBRACKET: 'Ç    ~', KC_6: '?\n6' },
  { KC_A: '', KC_B: 'İ', KC_C: 'Σ', KC_D: '😀', KC_EXTRA: 'A', KC_E: 'b', NOPE: 'β' },
]

function mapCodes(run: (code: number) => number): { blocks: number[]; samples: [number, number][] } {
  const blocks: number[] = []
  for (let hi = 0; hi < 256; hi++) {
    const lines: string[] = []
    for (let lo = 0; lo < 256; lo++) lines.push(String(run((hi << 8) | lo)))
    blocks.push(fnv(lines))
  }
  const changed = sampleCodes([0x04]).map((code) => [code, run(code)] as [number, number])
  return { blocks, samples: changed.filter(([code, out]) => code !== out) }
}

function errorOf(body: () => void): string | null {
  try {
    body()
    return null
  } catch (e) {
    return (e as Error).message
  }
}

function recordMisc(): void {
  const tables = {
    v5: { kc: Object.entries(keycodesV5.kc), masked: [...keycodesV5.masked], templates: [...keycodesV5.maskedTemplates] },
    v6: { kc: Object.entries(keycodesV6.kc), masked: [...keycodesV6.masked], templates: [...keycodesV6.maskedTemplates] },
  }

  const protocolPairs = [[5, 6], [6, 5], [4, 5], [0, 6], [6, 0], [6, 6], [5, 5], [-1, 6], [9, 6], [5, -1], [5, 9]]
  const convert = protocolPairs.map(([from, to]) => ({
    from, to, differ: keycodesDiffer(from, to), ...mapCodes((code) => convertKeycode(code, from, to)),
  }))
  const known = [-1, 0, 1, 5, 6, 7, 9].map((p) => [p, isKnownVialProtocol(p)])

  const rangeValues = [
    -1, -0, 0, 1, 0xff, 0x100, 0xff00, 0xff01, 0xffff, 0x10000, 0x12345, 0x17c00, 0x998ff, 0x99900,
    0x99aff, 0x99b00, 1.5, 0x99900 + 0.5, NaN, Infinity, -Infinity, 1e300,
  ]
  const range = rangeValues.map((v) => [
    Number.isNaN(v) ? 'NaN' : String(v),
    isKeycodeValue(v),
    [0, 1, 2, 5, 6].map((p) => isMacroKeycodeValue(v, p)),
  ])

  apply('big6')
  const groupIds = new Set<string>(knownIds())
  for (const code of sampleCodes()) groupIds.add(K.serialize(code))
  const classify = [...groupIds].map((id) => [id, K.keycodeGroup(id), K.getLayerOpTarget(id)])

  const tooltipKeys = [...K.qmkIdToKeycode.keys(), ...EDGE_IDS, 'a__b__', '___', '(())', 'a b', 'é1é']
    .map((id) => [id, sanitizeQmkIdForKey(id), keycodeTooltipKey(id)])

  const limits: Partial<ContextSpec>[] = [
    { layers: 33 }, { macroCount: 257 }, { tapDanceCount: 257 },
    { customKeycodes: Array.from({ length: 65 }, () => ({})) },
    { layers: 32 }, { customKeycodes: Array.from({ length: 64 }, () => ({})) },
  ]
  const errors = limits.map((rest) => {
    const spec = keyboard(6, rest)
    return [spec, errorOf(() => K.recreateKeyboardKeycodes({ ...spec, supportedFeatures: new Set() }))]
  })

  writeJson('misc.json', { tables, convert, known, range, classify, tooltipKeys, errors })
}

function recordKeymap(): void {
  const entries = (m: Map<string, unknown>): unknown[] => [...m]
  const layoutParse = {
    entries: LAYOUT_STRINGS.map((s) => [s, parseLayoutEntry(s), firstCodePoint(s) ?? null]),
    layouts: LAYOUTS.map((map) => ({
      map: Object.entries(map),
      forward: entries(getForwardMap({ map })),
      reverse: entries(getReverseMap({ map })),
    })),
  }

  // Later contexts list a superset of what the earlier ones registered, so one
  // process can record them in this order.
  const keymap = ['none6', 'none5', 'vk6', 'big5'].map((name) => {
    apply(name)
    return {
      context: name,
      protocol: CONTEXTS[name].protocol,
      keyboard: CONTEXTS[name].keyboard ?? null,
      maps: KEY_LABEL_MAPS.map((map) => {
        const result = buildKeymapRewriteTable(map)
        return {
          map: Object.entries(map),
          ...(result.ok
            ? { table: [...result.table], rewrite: mapCodes((c) => rewriteNumericKeycode(c, result.table)) }
            : { error: result.error }),
        }
      }),
      // Tables that the builder would not make.
      hand: [
        [['OSM(MOD_LSFT)', 'KC_A']],
        [['KC_A', 'KC_B']],
        [['KC_A', 'LSFT(KC_B)'], ['KC_B', 'MO(1)'], ['KC_C', 'NONSENSE']],
      ].map((pairs) => ({
        table: pairs,
        rewrite: mapCodes((c) => rewriteNumericKeycode(c, new Map(pairs as [string, string][]))),
      })),
    }
  })

  writeJson('keymap.json', { layoutParse, keymap })
}

// --- Data generation ---

function rustString(s: string): string {
  let out = ''
  for (const ch of s) {
    const c = ch.codePointAt(0) as number
    if (ch === '\\') out += '\\\\'
    else if (ch === '"') out += '\\"'
    else if (ch === '\n') out += '\\n'
    else if (c >= 0x20 && c < 0x7f) out += ch
    else out += `\\u{${c.toString(16)}}`
  }
  return `"${out}"`
}

const HEADER = `// SPDX-License-Identifier: GPL-2.0-or-later
// Generated from the TypeScript keycode modules; do not edit. Regenerate with
// \`npx tsx scripts/port-goldens/pipette-keycodes.ts\`.
`

function variant(exportName: string): string {
  if (exportName === 'KEYCODES') return 'All'
  return exportName
    .slice('KEYCODES_'.length)
    .split('_')
    .map((w) => w[0] + w.slice(1).toLowerCase())
    .join('')
}

function staticData(): string {
  // In a process that has recorded nothing yet, the registry holds exactly the
  // static keycodes, in the order they are made.
  const all = [...K.qmkIdToKeycode.values()]
  const position = new Map(all.map((kc, i) => [kc, i]))
  const recorder = new Map<K.Keycode, string[]>()
  for (const [alias, kc] of K.recorderAliasToKeycode) {
    recorder.set(kc, [...(recorder.get(kc) ?? []), alias])
  }

  const strings = (list: string[]): string => `&[${list.map(rustString).join(', ')}]`
  const defs = all.map((kc) => {
    const fields = [`qmk_id: ${rustString(kc.qmkId)}`, `label: ${rustString(kc.label)}`]
    const some = (key: string, v: string | undefined): void => {
      if (v !== undefined) fields.push(`${key}: Some(${rustString(v)})`)
    }
    some('c_export_id', kc.cExportId)
    some('tooltip', kc.tooltip)
    some('tooltip_key', kc.tooltipKey)
    if (kc.tooltipParams) {
      const params = Object.entries(kc.tooltipParams).map(([k, v]) =>
        `(${rustString(k)}, ${typeof v === 'number' ? `P::Int(${v})` : `P::Text(${rustString(v)})`})`)
      fields.push(`tooltip_params: &[${params.join(', ')}]`)
    }
    if (kc.masked) fields.push('masked: true')
    some('printable', kc.printable)
    const aliases = kc.alias.slice(1)
    if (aliases.length > 0) fields.push(`alias: ${strings(aliases)}`)
    const recorded = recorder.get(kc)
    if (recorded) fields.push(`recorder_alias: ${strings(recorded)}`)
    some('requires_feature', kc.requiresFeature)
    return `    Def { ${fields.join(', ')}, ..DEF },`
  })

  // The lists that depend on the keyboard are empty here and are not listed.
  const categories = Object.entries(K)
    .filter(([name, value]) => name.startsWith('KEYCODES') && name !== 'KEYCODES' && Array.isArray(value))
    .filter(([, value]) => (value as K.Keycode[]).length > 0)
    .map(([name, value]) => {
      const items = (value as K.Keycode[]).map((kc) => {
        const i = position.get(kc)
        if (i === undefined) throw new Error(`${name}: ${kc.qmkId} is not registered`)
        return i
      })
      return `    (Category::${variant(name)}, &[${items.join(', ')}]),`
    })
    .sort()

  return `${HEADER}
use crate::keycode::{Category, DEF, Def, TooltipValue as P};

/// Every keycode that does not depend on a keyboard. The order of those with a
/// printable character decides which key a character is found on.
pub(crate) static STATIC_KEYCODES: &[Def] = &[
${defs.join('\n')}
];

/// The lists that do not depend on a keyboard, as positions in
/// \`STATIC_KEYCODES\`.
pub(crate) static STATIC_CATEGORIES: &[(Category, &[u16])] = &[
${categories.join('\n')}
];
`
}

function protocolData(version: number, kc: Record<string, number>): string {
  const rows = Object.entries(kc).map(([name, v]) => `    (${rustString(name)}, 0x${v.toString(16)}),`)
  return `${HEADER}
/// The names and numbers of Vial protocol ${version}. Their order decides which
/// name a number shared by two keys gets.
pub(crate) static KC: &[(&str, u32)] = &[
${rows.join('\n')}
];
`
}

function generate(): void {
  mkdirSync(DATA, { recursive: true })
  const files = {
    'static_keycodes.rs': staticData(),
    'v5.rs': protocolData(5, keycodesV5.kc),
    'v6.rs': protocolData(6, keycodesV6.kc),
  }
  for (const [file, text] of Object.entries(files)) writeFileSync(`${DATA}/${file}`, text)
  execFileSync('rustfmt', ['--edition', '2024', ...Object.keys(files).map((f) => `${DATA}/${f}`)], {
    cwd: resolvePath(CRATE, '../..'),
  })
}

// --- Entry ---

const [mode, arg] = process.argv.slice(2)
if (mode === 'context') {
  recordContext(arg)
} else {
  mkdirSync(FIXTURES, { recursive: true })
  generate()
  recordContexts()
  recordKeymap()
  recordMisc()
}
