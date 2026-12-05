// SPDX-License-Identifier: GPL-2.0-or-later
// MCP read tools over the keymap snapshots the user saved (the snapshot
// store): their list, and the keymap difference between one of them and
// the keyboard whose keymap Pipette is showing.

import { serialize } from '../../../shared/keycodes/keycodes'
import { withSerializeProtocol } from '../../../shared/keycodes/with-protocol'
import { isRecord } from '../../../shared/vil-file'
import { buildKeymapSnapshot } from '../../components/analyze/keymap-snapshot-builder'
import { asArgs, optionalString, resolveUid } from './args'
import { requireKeyboard, type McpToolContext } from './context'

export async function listSnapshots(args: unknown, context: McpToolContext): Promise<unknown> {
  const uid = resolveUid(asArgs(args), context)
  const result = await window.vialAPI.snapshotStoreList(uid)
  if (!result.success) throw new Error(result.error ?? 'the snapshots could not be read')
  return {
    uid,
    snapshots: (result.entries ?? [])
      .filter((e) => !e.deletedAt)
      .map((e) => ({ id: e.id, label: e.label, savedAt: e.savedAt })),
  }
}

/** Differences listed at most; the total is always given. */
export const MAX_DIFFERENCES = 300

export async function diffSnapshot(args: unknown, context: McpToolContext): Promise<unknown> {
  const id = optionalString(asArgs(args), 'id')
  if (!id) throw new Error('id is required (see list_snapshots)')
  const keyboard = requireKeyboard(context)
  const current = buildKeymapSnapshot(keyboard.state)
  if (!current) throw new Error('The keyboard has no keymap loaded yet.')
  const loaded = await window.vialAPI.snapshotStoreLoad(keyboard.state.uid, id)
  if (!loaded.success || !loaded.data) throw new Error(loaded.error ?? `snapshot ${id} was not found for this keyboard`)
  const parsed: unknown = JSON.parse(loaded.data)
  if (!isRecord(parsed) || !isRecord(parsed.keymap)) throw new Error(`snapshot ${id} has no keymap`)
  const stored = parsed.keymap
  const protocol = typeof parsed.vialProtocol === 'number' ? parsed.vialProtocol : undefined
  // Stored keycodes are numbers under the protocol they were saved with.
  const storedIds = withSerializeProtocol(protocol, () => {
    const ids = new Map<string, string>()
    for (const [key, code] of Object.entries(stored)) {
      if (typeof code === 'number') ids.set(key, serialize(code))
    }
    return ids
  })
  const differences: { layer: number; row: number; col: number; snapshot: string; current: string }[] = []
  let total = 0
  current.keymap.forEach((rows, layer) => rows.forEach((cols, row) => cols.forEach((now, col) => {
    const then = storedIds.get(`${layer},${row},${col}`)
    if (then === undefined || then === now) return
    total += 1
    if (differences.length < MAX_DIFFERENCES) differences.push({ layer, row, col, snapshot: then, current: now })
  })))
  const storedLayers = new Set([...storedIds.keys()].map((key) => Number(key.split(',')[0]))).size
  return {
    uid: keyboard.state.uid,
    id,
    layers: { snapshot: storedLayers, current: current.layers },
    differenceCount: total,
    truncated: total > differences.length,
    differences,
  }
}
