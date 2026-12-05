// SPDX-License-Identifier: GPL-2.0-or-later
// MCP write tools on the connected keyboard's keymap and its per-keyboard
// settings: set_keys, set_layer_name and set_finger_assignment. Each goes
// through runApprovedWrite (run-approved-write.ts).

import { deserialize, isResetKeycode, serialize } from '../../../shared/keycodes/keycodes'
import { withDeserializeProtocol, withSerializeProtocol } from '../../../shared/keycodes/with-protocol'
import { FINGER_LIST, type FingerType } from '../../../shared/kle/kle-ergonomics'
import { posKey } from '../../../shared/kle/pos-key'
import { BulkKeyWriteError, type BulkKeyEntry, type KeyboardState } from '../../hooks/keyboard-types'
import { dispatchSyncUnitApplied } from '../../hooks/use-sync-unit-applied'
import { runApprovedWrite } from '../run-approved-write'
import { asArgs, optionalInt, type Args } from './args'
import { requireWriter, type McpToolContext } from './context'

export const MAX_KEY_CHANGES = 1024
export const MAX_LAYER_NAME = 64
const NO_KEY_IDS = new Set(['KC_NO', 'XXXXXXX'])

/** The keycode of QMK id `id` under the keyboard's protocol. An id the
 *  keycode tables cannot read is refused (the any-keycode parser would
 *  read it as KC_NO). */
export function parseKeycode(id: unknown, protocol: number, what: string): number {
  if (typeof id !== 'string' || id.trim() === '') throw new Error(`${what} must be a QMK id such as KC_A`)
  const code = withDeserializeProtocol(protocol, () => deserialize(id.trim()))
  const valid = Number.isInteger(code) && code >= 0 && code <= 0xffff && (code !== 0 || NO_KEY_IDS.has(id.trim()))
  if (!valid) throw new Error(`${what}: ${id} is not a keycode Pipette knows`)
  return code
}

function qmkId(code: number, protocol: number): string {
  return withSerializeProtocol(protocol, () => serialize(code))
}

function requiredInt(args: Args, name: string, max: number, what = name): number {
  const value = optionalInt(args, name, 0, max - 1)
  if (value === undefined) throw new Error(`${what} is required`)
  return value
}

function parseKeyChanges(raw: unknown, state: KeyboardState): BulkKeyEntry[] {
  if (!Array.isArray(raw) || raw.length === 0 || raw.length > MAX_KEY_CHANGES) {
    throw new Error(`changes must be a list of 1 to ${MAX_KEY_CHANGES} {layer, row, col, keycode}`)
  }
  const seen = new Set<string>()
  return raw.map((entry: unknown, i) => {
    const at = `changes[${i}]`
    if (typeof entry !== 'object' || entry === null || Array.isArray(entry)) throw new Error(`${at} must be {layer, row, col, keycode}`)
    const fields = Object.fromEntries(Object.entries(entry).map(([k, v]) => [`${at}.${k}`, v]))
    const position = {
      layer: requiredInt(fields, `${at}.layer`, state.layers),
      row: requiredInt(fields, `${at}.row`, state.rows),
      col: requiredInt(fields, `${at}.col`, state.cols),
    }
    const keycode = fields[`${at}.keycode`]
    const key = `${position.layer},${position.row},${position.col}`
    if (!state.keymap.has(key)) throw new Error(`${at}: the keyboard has no key at layer ${position.layer}, row ${position.row}, col ${position.col}`)
    if (seen.has(key)) throw new Error(`${at}: the same key is listed twice`)
    seen.add(key)
    return { ...position, keycode: parseKeycode(keycode, state.vialProtocol, `${at}.keycode`) }
  })
}

function keyAt(state: KeyboardState | undefined, { layer, row, col }: BulkKeyEntry): number | undefined {
  return state?.keymap.get(`${layer},${row},${col}`)
}

export async function setKeys(args: unknown, context: McpToolContext): Promise<unknown> {
  const { keyboard, writer, actions } = requireWriter(context)
  const { state } = keyboard
  const entries = parseKeyChanges(asArgs(args).changes, state).filter((e) => keyAt(state, e) !== e.keycode)
  const protocol = state.vialProtocol
  const keys = entries.map((e) => ({
    layer: e.layer, row: e.row, col: e.col,
    before: qmkId(keyAt(state, e) ?? 0, protocol),
    after: qmkId(e.keycode, protocol),
  }))
  return runApprovedWrite({
    context, writer, actions,
    uid: state.uid,
    request: { tool: 'set_keys', keys, backup: true },
    hasChanges: entries.length > 0,
    readBefore: () => JSON.stringify(entries.map((e) => keyAt(context.keyboard()?.state, e) ?? null)),
    needsUnlock: () =>
      context.keyboard()?.state.unlockStatus.unlocked === false && entries.some((e) => isResetKeycode(e.keycode)),
    write: async (proceed) => {
      try {
        await actions.setKeysBulk(entries, { shouldContinue: proceed })
      } catch (err) {
        if (!(err instanceof BulkKeyWriteError)) throw err
        const reason = err.cause instanceof Error ? err.cause.message : String(err.cause)
        throw new Error(`only ${err.appliedCount} of ${entries.length} keys were written (${reason}); see list_backups`)
      } finally {
        // A failed bulk write still commits the keys it wrote.
        writer.clearKeymapHistory()
      }
    },
    summary: { keys },
  })
}

export async function setLayerName(args: unknown, context: McpToolContext): Promise<unknown> {
  const { keyboard, writer, actions } = requireWriter(context)
  const { state } = keyboard
  const parsed = asArgs(args)
  const layer = requiredInt(parsed, 'layer', state.layers)
  const name = parsed.name
  if (typeof name !== 'string' || name.length > MAX_LAYER_NAME) {
    throw new Error(`name must be a string of at most ${MAX_LAYER_NAME} characters`)
  }
  const current = () => context.keyboard()?.state.layerNames[layer] ?? ''
  const before = current()
  return runApprovedWrite({
    context, writer, actions,
    uid: state.uid,
    request: { tool: 'set_layer_name', sections: [{ title: 'layerNames', changes: [{ label: String(layer), before, after: name }] }], backup: false },
    hasChanges: before !== name,
    readBefore: current,
    needsUnlock: () => false,
    write: async () => {
      actions.setLayerName(layer, name)
      await confirmLayerNameSaved(state.uid, layer, name)
    },
    summary: { layer, name },
  })
}

/** How long set_layer_name waits for the name to reach the settings file
 *  (useKeyboard's setLayerName saves it without waiting). */
export const LAYER_NAME_SAVE_TIMEOUT_MS = 5000
const LAYER_NAME_POLL_MS = 100

async function confirmLayerNameSaved(uid: string, layer: number, name: string): Promise<void> {
  const until = Date.now() + LAYER_NAME_SAVE_TIMEOUT_MS
  for (;;) {
    const saved = await window.vialAPI.pipetteSettingsGet(uid).catch(() => null)
    if ((saved?.layerNames?.[layer] ?? '') === name) return
    if (Date.now() >= until) throw new Error('the layer name is shown in Pipette but could not be confirmed saved')
    await new Promise((resolve) => setTimeout(resolve, LAYER_NAME_POLL_MS))
  }
}

const POS_KEY = /^(\d+),(\d+)$/

function parseAssignments(raw: unknown, state: KeyboardState): Map<string, FingerType | null> {
  if (typeof raw !== 'object' || raw === null || Array.isArray(raw) || Object.keys(raw).length === 0) {
    throw new Error('assignments must be an object of "row,col": finger or null')
  }
  const positions = new Set((state.layout?.keys ?? []).filter((k) => k.encoderIdx < 0).map((k) => posKey(k.row, k.col)))
  const parsed = new Map<string, FingerType | null>()
  for (const [key, finger] of Object.entries(raw)) {
    const match = POS_KEY.exec(key)
    if (!match || !positions.has(posKey(Number(match[1]), Number(match[2])))) {
      throw new Error(`assignments: ${key} is not the "row,col" of a key of this keyboard`)
    }
    if (finger !== null && !FINGER_LIST.includes(finger as FingerType)) {
      throw new Error(`assignments["${key}"] must be one of ${FINGER_LIST.join(', ')} or null`)
    }
    parsed.set(posKey(Number(match[1]), Number(match[2])), finger as FingerType | null)
  }
  return parsed
}

async function readFingerAssignments(uid: string): Promise<Record<string, FingerType>> {
  const settings = await window.vialAPI.pipetteSettingsGet(uid)
  return settings?.analyze?.fingerAssignments ?? {}
}

export async function setFingerAssignment(args: unknown, context: McpToolContext): Promise<unknown> {
  const { keyboard, writer, actions } = requireWriter(context)
  const { uid } = keyboard.state
  const wanted = parseAssignments(asArgs(args).assignments, keyboard.state)
  const current = await readFingerAssignments(uid)
  const baseline = JSON.stringify(current)
  const next: Record<string, FingerType> = { ...current }
  const changes = []
  for (const [key, finger] of wanted) {
    const before = current[key] ?? null
    if (before === finger) continue
    if (finger === null) delete next[key]
    else next[key] = finger
    changes.push({ label: key, before: before ?? '', after: finger ?? '' })
  }
  return runApprovedWrite({
    context, writer, actions, uid,
    request: { tool: 'set_finger_assignment', sections: [{ title: 'fingers', changes }], backup: false },
    hasChanges: changes.length > 0,
    // The read `next` was built from is the one later reads compare with.
    before: baseline,
    readBefore: async () => JSON.stringify(await readFingerAssignments(uid)),
    needsUnlock: () => false,
    write: async () => {
      const saved = await window.vialAPI.pipetteSettingsPatch(uid, { analyze: { fingerAssignments: next } })
      if (!saved.success) throw new Error(`the finger assignments could not be saved (${saved.error ?? 'unknown error'})`)
      // The settings readers (useKeyboardSettingsReader) re-read on this, as
      // after a sync merge, so an open Analyze page shows the new fingers and
      // its next edit does not write the old ones back.
      dispatchSyncUnitApplied(`keyboards/${uid}/settings`)
    },
    summary: { fingerAssignments: next },
  })
}
