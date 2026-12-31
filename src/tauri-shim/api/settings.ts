// SPDX-License-Identifier: GPL-2.0-or-later
// The VialAPI pipette settings members for the Tauri build
// (src-tauri/src/store_commands/settings.rs). The backend only stores the
// text of a keyboard's settings file; the content rules
// (src/shared/pipette-settings-normalize.ts) are applied here.
//
// A patch reads the file with its etag, validates, merges and serializes
// here, and writes the text back naming that etag. The backend writes it
// only while the file still has that etag, so a change made in between
// (a sync merge) is never overwritten: the write answers `conflict` and the
// patch starts over from a new read. The patches of a keyboard are queued
// under its uid, the key its snapshot writes share, from the read to the
// write, so the renderer's own patches never conflict with each other and
// apply in the order it made them. A queued patch applies the object as it
// was at the call.

import type { AppConfig } from '../../shared/types/app-config'
import type { PipetteSettings, PipetteSettingsPatch, PooledTypingTestResult } from '../../shared/types/pipette-settings'
import type { TypingKeyboardSummary } from '../../shared/types/typing-analytics'
import type { VialAPI } from '../../shared/types/vial-api'
import {
  isUnmerged,
  isValidPatch,
  needsDefaults,
  newSettingsBase,
  normalizePipetteSettings,
  parseSettingsObject,
  patchedSettings,
} from '../../shared/pipette-settings-normalize'
import { addPatchLists } from '../../shared/pipette-settings-lists'
import { isSafePathSegment } from '../../shared/utils/safe-filename'
import { call } from '../ipc'
import { readAppConfigAfterSets } from './app-config'
import { enqueue } from '../key-queue'

/** A settings file as read: `content` is null when there is none. The read
 *  fails for one that is there but cannot be read. */
export interface SettingsFile {
  content: string | null
  etag: string
}

/** A stored keyboard's settings file and display name. */
export interface KeyboardSettingsFile {
  uid: string
  /** null when neither the keyboard names nor a snapshot name it. */
  name: string | null
  content: string
}

/** Writes made before a patch gives up on a file that keeps changing. */
export const MAX_PATCH_ATTEMPTS = 8

type Result = { success: boolean; error?: string }

export const readSettingsFile = (uid: string): Promise<SettingsFile> => call<SettingsFile>('pipette_settings_read', { uid })

export const writeSettingsFile = (uid: string, content: string, etag: string): Promise<'written' | 'conflict'> =>
  call<'written' | 'conflict'>('pipette_settings_write', { uid, content, etag })

/** Uid → product name of the keyboards with typing data; none when the
 *  analytics cannot answer. */
async function readAnalyticsNames(): Promise<Map<string, string>> {
  try {
    const keyboards = await call<TypingKeyboardSummary[]>('typing_analytics_list_keyboards')
    return new Map(keyboards.map((k) => [k.uid, k.productName]))
  } catch {
    return new Map()
  }
}

export async function ensureSettingsDir(uid: string): Promise<void> {
  await call<null>('pipette_settings_ensure_dir', { uid })
}

export const readAllSettingsFiles = (): Promise<KeyboardSettingsFile[]> =>
  call<KeyboardSettingsFile[]>('pipette_settings_read_all')

async function patchSettings(uid: string, partial: PipetteSettingsPatch): Promise<Result> {
  try {
    if (!isSafePathSegment(uid)) throw new Error('Invalid uid')
    if (typeof partial !== 'object' || partial === null || Array.isArray(partial)) {
      throw new Error('Invalid patch')
    }
    // Read only for a file without a required field (a missing one has
    // none), and once: the defaults as they are after the sets made before
    // this patch.
    let config: AppConfig | undefined
    // Set once an attempt read a file without the stored settings, a damaged
    // or an unmerged one: the lists of this patch were made without them.
    let withoutStored = false
    for (let attempt = 1; attempt <= MAX_PATCH_ATTEMPTS; attempt++) {
      const { content, etag } = await readSettingsFile(uid)
      if (!isValidPatch(partial)) throw new Error('Invalid prefs')
      const stored = content === null ? null : parseSettingsObject(content)
      const defaults = stored && !needsDefaults(stored)
        ? undefined
        : newSettingsBase((config ??= await readAppConfigAfterSets()))
      // There is a file, and it holds no settings.
      const damaged = content !== null && stored === null
      const unmerged = damaged || (stored !== null && isUnmerged(stored))
      // The merge has landed since: the lists are added to what it brought
      // that can be read; patchedSettings keeps the entries that cannot.
      const change = withoutStored && stored && !unmerged
        ? addPatchLists(normalizePipetteSettings(stored), partial)
        : partial
      withoutStored ||= unmerged
      const next = patchedSettings(stored, change, defaults, damaged)
      if ((await writeSettingsFile(uid, JSON.stringify(next), etag)) === 'written') {
        return { success: true }
      }
    }
    // The renderer's own patches of a keyboard never conflict (they are
    // queued); the only other writer is a sync merge of the file, so this
    // means one kept landing between a read and its write.
    console.error(`[vialAPI shim] pipette settings of ${uid} changed during each of ${MAX_PATCH_ATTEMPTS} writes`)
    throw new Error('Settings changed while being written')
  } catch (err) {
    return { success: false, error: String(err) }
  }
}

export const settingsApi = {
  // Null without settings to read. Rejects when the file cannot be read, so
  // that a caller does not save what it holds over it.
  pipetteSettingsGet: async (uid): Promise<PipetteSettings | null> => {
    if (!isSafePathSegment(uid)) return null
    const { content } = await readSettingsFile(uid)
    const stored = content === null ? null : parseSettingsObject(content)
    if (!stored) return null
    const defaults = needsDefaults(stored) ? newSettingsBase(await readAppConfigAfterSets()) : undefined
    return normalizePipetteSettings(stored, defaults)
  },
  pipetteSettingsPatch: async (uid, partial) => {
    const sent = structuredClone(partial)
    return enqueue(uid, () => patchSettings(uid, sent))
  },
  pipetteSettingsEnsureDir: async (uid) => {
    try {
      await ensureSettingsDir(uid)
      return { success: true }
    } catch (err) {
      return { success: false, error: String(err) }
    }
  },
  pipetteSettingsListAllTypingResults: async () => {
    const all: PooledTypingTestResult[] = []
    let analyticsNames: Promise<Map<string, string>> | undefined
    for (const file of await readAllSettingsFiles()) {
      const stored = parseSettingsObject(file.content)
      const results = stored && normalizePipetteSettings(stored).typingTestResults
      if (!results?.length) continue
      // The backend names a keyboard by its meta name, else its snapshots;
      // failing both, the product name the typing analytics recorded, else
      // the uid, as resolveKeyboardDisplayName (keyboard-meta.ts) does.
      let keyboardName = file.name
      if (keyboardName === null) {
        analyticsNames ??= readAnalyticsNames()
        keyboardName = (await analyticsNames).get(file.uid) || file.uid
      }
      for (const r of results) all.push({ ...r, keyboardName })
    }
    return all
  },
} satisfies Partial<VialAPI>
