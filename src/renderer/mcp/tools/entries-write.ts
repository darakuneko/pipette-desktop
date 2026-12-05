// SPDX-License-Identifier: GPL-2.0-or-later
// MCP write tools on the dynamic entries of the keyboard whose keymap
// Pipette is showing: set_combo, set_tap_dance, set_key_override and set_alt_repeat_key. Each replaces one
// entry through useKeyboard's setter, after the approval of
// runApprovedWrite (run-approved-write.ts) showing the entry before and
// after as get_dynamic_entries shows it. A reset keycode (QK_BOOT) in the
// new entry needs the keyboard unlocked first.

import { isResetKeycode } from '../../../shared/keycodes/keycodes'
import type {
  AltRepeatKeyEntry,
  ComboEntry,
  KeyOverrideEntry,
  TapDanceEntry,
} from '../../../shared/types/protocol'
import type { KeyboardState } from '../../hooks/keyboard-types'
import type { McpSectionTitle } from '../approval-store'
import { runApprovedWrite } from '../run-approved-write'
import { asArgs, requiredBool, requiredInt, requiredIntIn, type Args } from './args'
import { requireWriter, type McpKeyboardActions, type McpToolContext } from './context'
import { altRepeatKeyView, comboView, keyOverrideView, tapDanceView } from './entry-views'
import { parseKeycode } from './keycode-ids'

export const MAX_TAPPING_TERM = 10000
const MAX_COMBO_KEYS = 4

interface EntryWrite<E> {
  tool: string
  title: McpSectionTitle
  /** The entry kind in error messages. */
  name: string
  /** The entries of this kind on the keyboard. */
  entries: (state: KeyboardState) => readonly E[]
  /** How many the firmware has. */
  count: (state: KeyboardState) => number
  view: (entry: E, protocol: number) => object
  keycodes: (entry: E) => number[]
  write: (actions: McpKeyboardActions, index: number, entry: E) => Promise<void>
}

async function writeEntry<E>(
  spec: EntryWrite<E>,
  args: Args,
  context: McpToolContext,
  parse: (args: Args, protocol: number) => E,
): Promise<unknown> {
  const { keyboard, writer, actions } = requireWriter(context)
  const { state } = keyboard
  const available = Math.min(spec.count(state), spec.entries(state).length)
  if (available === 0) throw new Error(`this keyboard has no ${spec.name} entries`)
  const index = requiredInt(args, 'index', available)
  const protocol = state.vialProtocol
  const next = parse(args, protocol)
  const current = spec.entries(state)[index]
  const read = (s: KeyboardState | undefined) => JSON.stringify(s ? spec.entries(s)[index] ?? null : null)
  const before = JSON.stringify(spec.view(current, protocol))
  const after = JSON.stringify(spec.view(next, protocol))
  return runApprovedWrite({
    context, writer, actions,
    uid: state.uid,
    request: { tool: spec.tool, sections: [{ title: spec.title, changes: [{ label: String(index), before, after }] }], backup: true },
    hasChanges: before !== after,
    before: read(state),
    readBefore: () => read(context.keyboard()?.state),
    needsUnlock: () =>
      context.keyboard()?.state.unlockStatus.unlocked === false && spec.keycodes(next).some(isResetKeycode),
    write: () => spec.write(actions, index, next),
    summary: { index, entry: spec.view(next, protocol) },
  })
}

function parseCombo(args: Args, protocol: number): ComboEntry {
  const keys = args.keys
  if (!Array.isArray(keys) || keys.length > MAX_COMBO_KEYS) throw new Error(`keys must be a list of at most ${MAX_COMBO_KEYS} QMK ids`)
  const codes = keys.map((id: unknown, i) => parseKeycode(id, protocol, `keys[${i}]`))
  // The firmware reads KC_NO as an unused slot.
  if (codes.includes(0)) throw new Error('keys cannot hold KC_NO; list only the keys of the combo')
  const [key1 = 0, key2 = 0, key3 = 0, key4 = 0] = codes
  return { key1, key2, key3, key4, output: parseKeycode(args.output, protocol, 'output') }
}

export function setCombo(args: unknown, context: McpToolContext): Promise<unknown> {
  return writeEntry<ComboEntry>({
    tool: 'set_combo',
    title: 'combo',
    name: 'combo',
    entries: (s) => s.comboEntries,
    count: (s) => s.dynamicCounts.combo,
    view: comboView,
    keycodes: (e) => [e.key1, e.key2, e.key3, e.key4, e.output],
    write: (actions, index, entry) => actions.setComboEntry(index, entry),
  }, asArgs(args), context, parseCombo)
}

export function setTapDance(args: unknown, context: McpToolContext): Promise<unknown> {
  return writeEntry<TapDanceEntry>({
    tool: 'set_tap_dance',
    title: 'tapDance',
    name: 'tap dance',
    entries: (s) => s.tapDanceEntries,
    count: (s) => s.dynamicCounts.tapDance,
    view: tapDanceView,
    keycodes: (e) => [e.onTap, e.onHold, e.onDoubleTap, e.onTapHold],
    write: (actions, index, entry) => actions.setTapDanceEntry(index, entry),
  }, asArgs(args), context, (a, protocol) => ({
    onTap: parseKeycode(a.on_tap, protocol, 'on_tap'),
    onHold: parseKeycode(a.on_hold, protocol, 'on_hold'),
    onDoubleTap: parseKeycode(a.on_double_tap, protocol, 'on_double_tap'),
    onTapHold: parseKeycode(a.on_tap_hold, protocol, 'on_tap_hold'),
    tappingTerm: requiredIntIn(a, 'tapping_term', 0, MAX_TAPPING_TERM),
  }))
}

export function setKeyOverride(args: unknown, context: McpToolContext): Promise<unknown> {
  return writeEntry<KeyOverrideEntry>({
    tool: 'set_key_override',
    title: 'keyOverride',
    name: 'key override',
    entries: (s) => s.keyOverrideEntries,
    count: (s) => s.dynamicCounts.keyOverride,
    view: keyOverrideView,
    keycodes: (e) => [e.triggerKey, e.replacementKey],
    write: (actions, index, entry) => actions.setKeyOverrideEntry(index, entry),
  }, asArgs(args), context, (a, protocol) => ({
    triggerKey: parseKeycode(a.trigger_key, protocol, 'trigger_key'),
    replacementKey: parseKeycode(a.replacement_key, protocol, 'replacement_key'),
    layers: requiredIntIn(a, 'layers', 0, 0xffff),
    triggerMods: requiredIntIn(a, 'trigger_mods', 0, 0xff),
    negativeMods: requiredIntIn(a, 'negative_mods', 0, 0xff),
    suppressedMods: requiredIntIn(a, 'suppressed_mods', 0, 0xff),
    // The firmware keeps six option bits (KeyOverrideOptions).
    options: requiredIntIn(a, 'options', 0, 0x3f),
    enabled: requiredBool(a, 'enabled'),
  }))
}

export function setAltRepeatKey(args: unknown, context: McpToolContext): Promise<unknown> {
  return writeEntry<AltRepeatKeyEntry>({
    tool: 'set_alt_repeat_key',
    title: 'altRepeatKey',
    name: 'alt repeat key',
    entries: (s) => s.altRepeatKeyEntries,
    count: (s) => s.dynamicCounts.altRepeatKey,
    view: altRepeatKeyView,
    keycodes: (e) => [e.lastKey, e.altKey],
    write: (actions, index, entry) => actions.setAltRepeatKeyEntry(index, entry),
  }, asArgs(args), context, (a, protocol) => ({
    lastKey: parseKeycode(a.last_key, protocol, 'last_key'),
    altKey: parseKeycode(a.alt_key, protocol, 'alt_key'),
    allowedMods: requiredIntIn(a, 'allowed_mods', 0, 0xff),
    // The firmware keeps three option bits (AltRepeatKeyOptions).
    options: requiredIntIn(a, 'options', 0, 0x07),
    enabled: requiredBool(a, 'enabled'),
  }))
}
