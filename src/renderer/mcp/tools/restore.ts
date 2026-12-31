// SPDX-License-Identifier: GPL-2.0-or-later
// MCP tools that save and restore whole keyboards: save_snapshot (into the
// user's synced snapshot store, without approval: the client asked for a
// named save), list_backups (the backups MCP writes saved, see
// src-tauri/src/mcp_bridge/backups.rs) and restore_snapshot (a snapshot or
// a backup written back through applyVilFile, with approval).

import { isVilFile, isVilFileV1, migrateVilFileToV2 } from '../../../shared/vil-file'
import { vilForKeyboard } from '../../../shared/vil-protocol'
import type { VilFile } from '../../../shared/types/protocol'
import { limitVilToKeyboard } from '../../hooks/limit-vil-to-keyboard'
import { runApprovedWrite } from '../run-approved-write'
import { buildRestoreRequest, deviceFingerprint, requestHasChanges } from '../restore-diff'
import { asArgs, optionalString, resolveUid } from './args'
import { requireWriter, type McpToolContext } from './context'

export const MAX_SNAPSHOT_LABEL = 200
const MAX_ENTRIES = 'max entries reached'

export async function saveSnapshot(args: unknown, context: McpToolContext): Promise<unknown> {
  const { keyboard, actions } = requireWriter(context)
  const label = optionalString(asArgs(args), 'label')
  if (!label || label.length > MAX_SNAPSHOT_LABEL) throw new Error(`label must be 1 to ${MAX_SNAPSHOT_LABEL} characters`)
  const vil = actions.serialize()
  const saved = await window.vialAPI.snapshotStoreSave(keyboard.state.uid, JSON.stringify(vil, null, 2), keyboard.deviceName, label, vil.version)
  if (!saved.success) {
    throw new Error(saved.error === MAX_ENTRIES
      ? 'this keyboard already has the most snapshots Pipette keeps; ask the user to delete one in Pipette first'
      : `the snapshot could not be saved (${saved.error ?? 'unknown error'})`)
  }
  return { saved: true, id: saved.entry?.id ?? null, label }
}

export async function listBackups(args: unknown, context: McpToolContext): Promise<unknown> {
  const uid = resolveUid(asArgs(args), context)
  const result = await window.vialAPI.mcpBackupList(uid)
  if (!result.success) throw new Error(result.error ?? 'the backups could not be read')
  return {
    uid,
    note: 'Backups are stored only on this computer, are not synced, and only the latest 10 are kept.',
    backups: result.entries ?? [],
  }
}

async function loadTarget(uid: string, id: string, source: 'snapshot' | 'backup'): Promise<VilFile> {
  const loaded = source === 'backup'
    ? await window.vialAPI.mcpBackupLoad(uid, id)
    : await window.vialAPI.snapshotStoreLoad(uid, id)
  if (!loaded.success || !loaded.data) throw new Error(loaded.error ?? `${source} ${id} was not found for this keyboard`)
  const parsed: unknown = JSON.parse(loaded.data)
  if (!isVilFile(parsed)) throw new Error(`${source} ${id} is not a keyboard file Pipette can restore`)
  return parsed
}

function macrosTooLarge(source: 'snapshot' | 'backup', bufferSize: number): string {
  return `the macros of the ${source} do not fit in the ${bufferSize} bytes this keyboard has for them; nothing was written`
}

export async function restoreSnapshot(args: unknown, context: McpToolContext): Promise<unknown> {
  const { keyboard, writer, actions } = requireWriter(context)
  const parsed = asArgs(args)
  const id = optionalString(parsed, 'id')
  if (!id) throw new Error('id is required (see list_snapshots or list_backups)')
  const source = parsed.source ?? 'snapshot'
  if (source !== 'snapshot' && source !== 'backup') throw new Error('source must be snapshot or backup')
  const { state } = keyboard
  let target = await loadTarget(state.uid, id, source)
  const current = actions.serialize()
  if (isVilFileV1(target) && state.definition) {
    target = migrateVilFileToV2(target, {
      definition: state.definition,
      viaProtocol: current.viaProtocol,
      vialProtocol: current.vialProtocol,
      featureFlags: current.featureFlags,
    })
  }
  // As applyVilFile writes them, so that the request shows what is written.
  target = vilForKeyboard(target, state.vialProtocol)
  const written = limitVilToKeyboard(target, state)
  if (!written) throw new Error(macrosTooLarge(source, state.macroBufferSize))
  // Limited too, so that the same macros in a shorter buffer are no change.
  const request = buildRestoreRequest(limitVilToKeyboard(current, state) ?? current, written)
  return runApprovedWrite({
    context, writer, actions,
    uid: state.uid,
    request,
    hasChanges: requestHasChanges(request),
    before: deviceFingerprint(current),
    readBefore: () => deviceFingerprint(actions.serialize()),
    needsUnlock: () => context.keyboard()?.state.unlockStatus.unlocked === false,
    // applyVilFile bumps keymapRestoreSeq, on which App clears the keymap
    // editor's history; a failed restore it could not roll back bumps it too.
    write: async (proceed) => {
      // applyVilFile cannot stop part way: the keyboard is checked once more
      // right before it.
      if (!proceed()) throw new Error('the keyboard shown in Pipette changed; nothing was written')
      const result = await actions.applyVilFile(target)
      if (!result.ok) {
        if ('reason' in result) throw new Error(macrosTooLarge(source, state.macroBufferSize))
        throw new Error(result.rolledBack
          ? 'the restore failed and the keyboard was put back as it was'
          : 'the restore failed part way; the keyboard may be partly changed (see list_backups)')
      }
    },
    summary: { id, source, keys: request.keys?.length ?? 0, sections: request.sections?.map((s) => s.title) ?? [] },
  })
}
