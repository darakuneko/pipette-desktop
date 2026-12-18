// SPDX-License-Identifier: GPL-2.0-or-later

import { isResetKeycode } from '../../../shared/keycodes/keycodes'
import { BulkKeyWriteError } from '../../hooks/useKeyboard'
import type { BulkKeyEntry } from '../../hooks/useKeyboard'
import type { SingleHistoryEntry } from './useKeymapHistory'

export interface KeymapBatchWriters {
  onSetKeysBulk: (entries: BulkKeyEntry[]) => Promise<void>
  onSetEncoder: (layer: number, idx: number, dir: number, keycode: number) => Promise<void>
}

export interface KeymapBatchResult {
  /** The entries whose write reached the device, in write order. */
  landed: SingleHistoryEntry[]
  /** The error that stopped the batch, or null when every write landed. */
  failure: { error: unknown } | null
}

/** Writes `keycodeOf(entry)` for every entry, in this order: the encoders
 *  that get a reset keycode, the keys as one bulk write, then the other
 *  encoders. Stops at the first failure; the bulk write reports its own
 *  landed prefix through `BulkKeyWriteError.appliedCount`. Never throws.
 *
 *  The order makes a locked keyboard ask for the unlock before anything is
 *  written: the bulk write waits for it before its first key, but each
 *  encoder write waits on its own, so an encoder getting a reset keycode
 *  after another write would let a cancelled unlock leave that write
 *  landed. Every entry is a different slot, so the order does not change
 *  the result. */
export async function applyKeymapBatch(
  entries: readonly SingleHistoryEntry[],
  keycodeOf: (entry: SingleHistoryEntry) => number,
  writers: KeymapBatchWriters,
): Promise<KeymapBatchResult> {
  type EncoderEntry = Extract<SingleHistoryEntry, { kind: 'encoder' }>
  const keyEntries = entries.filter((e) => e.kind === 'key')
  const encoders = entries.filter((e): e is EncoderEntry => e.kind === 'encoder')
  const landed: SingleHistoryEntry[] = []
  const writeEncoders = async (list: EncoderEntry[]): Promise<void> => {
    for (const e of list) {
      await writers.onSetEncoder(e.layer, e.idx, e.dir, keycodeOf(e))
      landed.push(e)
    }
  }
  try {
    await writeEncoders(encoders.filter((e) => isResetKeycode(keycodeOf(e))))
    if (keyEntries.length > 0) {
      try {
        await writers.onSetKeysBulk(keyEntries.map((e) => ({ layer: e.layer, row: e.row, col: e.col, keycode: keycodeOf(e) })))
      } catch (error) {
        if (error instanceof BulkKeyWriteError) landed.push(...keyEntries.slice(0, error.appliedCount))
        throw error
      }
      landed.push(...keyEntries)
    }
    await writeEncoders(encoders.filter((e) => !isResetKeycode(keycodeOf(e))))
  } catch (error) {
    return { landed, failure: { error } }
  }
  return { landed, failure: null }
}
