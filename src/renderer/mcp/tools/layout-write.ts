// SPDX-License-Identifier: GPL-2.0-or-later
// MCP write tools on the layout of the keyboard whose keymap Pipette is
// showing: set_encoder (the keycode an encoder sends on a layer) and set_layout_options (one layout
// option's value). A layout option decides which physical keys exist, so its
// approval also lists the keys that appear or go away, with their layer 0
// keycode on the side where they exist.

import { isResetKeycode } from '../../../shared/keycodes/keycodes'
import { filterVisibleKeys, repositionLayoutKeys } from '../../../shared/kle/filter-keys'
import { posKey } from '../../../shared/kle/pos-key'
import { packLayoutOptions, parseLayoutLabels, unpackLayoutOptions, type LayoutOption } from '../../../shared/layout-options'
import type { KeyboardState } from '../../hooks/keyboard-types'
import type { McpSectionTitle, McpValueChange } from '../approval-store'
import { runApprovedWrite } from '../run-approved-write'
import { asArgs, requiredInt } from './args'
import { requireWriter, type McpToolContext } from './context'
import { parseKeycode, qmkId } from './keycode-ids'

const DIRECTIONS: Readonly<Record<string, number>> = { cw: 0, ccw: 1 }

export async function setEncoder(args: unknown, context: McpToolContext): Promise<unknown> {
  const { keyboard, writer, actions } = requireWriter(context)
  const { state } = keyboard
  if (state.encoderCount === 0) throw new Error('this keyboard has no encoders')
  const parsed = asArgs(args)
  const layer = requiredInt(parsed, 'layer', state.layers)
  const index = requiredInt(parsed, 'index', state.encoderCount)
  const direction = typeof parsed.direction === 'string' && Object.hasOwn(DIRECTIONS, parsed.direction)
    ? DIRECTIONS[parsed.direction]
    : undefined
  if (direction === undefined) throw new Error('direction must be cw or ccw')
  const protocol = state.vialProtocol
  const keycode = parseKeycode(parsed.keycode, protocol, 'keycode')
  const at = `${layer},${index},${direction}`
  const current = (s: KeyboardState | undefined) => s?.encoderLayout.get(at)
  const before = current(state) ?? 0
  return runApprovedWrite({
    context, writer, actions,
    uid: state.uid,
    request: {
      tool: 'set_encoder',
      sections: [{ title: 'encoders', changes: [{ label: `${layer},${index},${parsed.direction}`, before: qmkId(before, protocol), after: qmkId(keycode, protocol) }] }],
      backup: true,
    },
    hasChanges: before !== keycode,
    before: String(current(state) ?? null),
    readBefore: () => String(current(context.keyboard()?.state) ?? null),
    needsUnlock: () => context.keyboard()?.state.unlockStatus.unlocked === false && isResetKeycode(keycode),
    write: () => actions.setEncoder(layer, index, direction, keycode),
    summary: { layer, index, direction: parsed.direction, keycode: qmkId(keycode, protocol) },
    clearsKeymapHistory: true,
  })
}

/** The option's name; a definition may give an option no label at all. */
function optionName(option: LayoutOption): string {
  return option.labels[0] ?? `option ${option.index}`
}

function findOption(raw: unknown, options: LayoutOption[]): LayoutOption {
  const option = typeof raw === 'number'
    ? options.find((o) => o.index === raw)
    : typeof raw === 'string' ? options.find((o) => optionName(o).toLowerCase() === raw.trim().toLowerCase()) : undefined
  if (!option) throw new Error('option must be the index or the name of one of the layout options (see get_layout_options)')
  return option
}

/** The value `raw` asks for: true / false for an on/off option, a choice's
 *  index for the others. */
function optionValue(raw: unknown, option: LayoutOption): number {
  if (option.labels.length <= 1) {
    if (typeof raw !== 'boolean') throw new Error(`${optionName(option)} takes true or false`)
    return Number(raw)
  }
  const choices = option.labels.length - 1
  if (typeof raw !== 'number' || !Number.isInteger(raw) || raw < 0 || raw >= choices) {
    throw new Error(`${optionName(option)} takes a choice index from 0 to ${choices - 1}`)
  }
  return raw
}

function optionText(option: LayoutOption, value: number): string {
  return option.labels.length <= 1 ? String(value === 1) : option.labels[value + 1] ?? String(value)
}

/** The matrix positions the keymap shows under `values`. */
function visibleKeys(state: KeyboardState, values: Map<number, number>): Set<string> {
  const keys = filterVisibleKeys(repositionLayoutKeys(state.layout?.keys ?? [], values), values)
  return new Set(keys.filter((k) => k.encoderIdx < 0).map((k) => posKey(k.row, k.col)))
}

/** The layer 0 keycode at `key` ("row,col"). */
function layer0Keycode(state: KeyboardState | undefined, key: string): number | undefined {
  return state?.keymap.get(`0,${key}`)
}

/** The keys shown on one side only, by row and col. */
export function layoutKeyChanges(state: KeyboardState, before: Map<number, number>, after: Map<number, number>): McpValueChange[] {
  const then = visibleKeys(state, before)
  const now = visibleKeys(state, after)
  const id = (key: string) => qmkId(layer0Keycode(state, key) ?? 0, state.vialProtocol)
  return [...new Set([...then, ...now])]
    .filter((key) => then.has(key) !== now.has(key))
    .sort((a, b) => a.localeCompare(b, undefined, { numeric: true }))
    .map((key) => ({ label: key, before: then.has(key) ? id(key) : '', after: now.has(key) ? id(key) : '' }))
}

export async function setLayoutOptions(args: unknown, context: McpToolContext): Promise<unknown> {
  const { keyboard, writer, actions } = requireWriter(context)
  const { state } = keyboard
  const options = parseLayoutLabels(state.definition?.layouts?.labels)
  if (options.length === 0) throw new Error('this keyboard has no layout options')
  if (state.layoutOptions < 0) throw new Error('the layout options have not been read from the keyboard yet')
  const parsed = asArgs(args)
  const option = findOption(parsed.option, options)
  const value = optionValue(parsed.value, option)
  const current = unpackLayoutOptions(state.layoutOptions, options)
  const next = new Map(current).set(option.index, value)
  const packed = packLayoutOptions(next, options)
  const previous = current.get(option.index) ?? 0
  const keyChanges = layoutKeyChanges(state, current, next)
  const sections: { title: McpSectionTitle; changes: McpValueChange[] }[] = [
    { title: 'layoutOptions', changes: [{ label: optionName(option), before: optionText(option, previous), after: optionText(option, value) }] },
    { title: 'layoutKeys', changes: keyChanges },
  ]
  // The request shows the listed keys' layer 0 keycodes, so they are
  // compared with the options; which keys are listed follows from the options.
  const read = (s: KeyboardState | undefined) =>
    JSON.stringify([s?.layoutOptions ?? null, keyChanges.map((k) => layer0Keycode(s, k.label) ?? null)])
  return runApprovedWrite({
    context, writer, actions,
    uid: state.uid,
    request: {
      tool: 'set_layout_options',
      sections: sections.filter((section) => section.changes.length > 0),
      backup: true,
    },
    hasChanges: packed !== state.layoutOptions,
    before: read(state),
    readBefore: () => read(context.keyboard()?.state),
    needsUnlock: () => false,
    write: () => actions.setLayoutOptions(packed),
    summary: { option: optionName(option), value: optionText(option, value), layoutOptions: packed },
  })
}
