// SPDX-License-Identifier: GPL-2.0-or-later
//
// The data the screenshots show besides the typing analytics
// (seed-analytics.ts): favorites, saved layouts of two keyboards, and a Key
// Label that can rewrite the keymap. Written into the userData directory
// while the app is stopped.

import { join } from 'node:path'
import { writeJson } from '../helpers/files'
import { seedFilterStore, seedTypingAnalytics } from './seed-analytics'

export interface Favorite {
  id: string
  label: string
  savedAt: string
  updatedAt?: string
  /** The favorite's post on the Hub. */
  hubPostId?: string
}

const TAP_DANCE: Favorite[] = [
  { id: 'doc-td-1', label: 'Ctrl/Esc', savedAt: '2026-02-20T10:00:00.000Z', updatedAt: '2026-02-25T12:30:00.000Z' },
  { id: 'doc-td-2', label: 'Shift/CapsWord', savedAt: '2026-02-21T08:15:00.000Z', updatedAt: '2026-02-24T09:00:00.000Z' },
  { id: 'doc-td-3', label: 'Layer Toggle', savedAt: '2026-02-22T14:30:00.000Z' },
]

const MACRO: Favorite[] = [
  { id: 'doc-mc-1', label: 'Email Signature', savedAt: '2026-02-19T09:00:00.000Z', updatedAt: '2026-02-25T10:00:00.000Z' },
  { id: 'doc-mc-2', label: 'Git Commit', savedAt: '2026-02-22T16:00:00.000Z' },
]

/** Writes the Tap Dance and macro favorites; `hubPostIds` gives the posts of
 *  those already on the Hub, by favorite id. */
export function seedFavorites(userData: string, hubPostIds: Record<string, string> = {}): void {
  // The other types have an empty list, so that their editors show none.
  const favorites = { tapDance: TAP_DANCE, macro: MACRO, combo: [], keyOverride: [], altRepeatKey: [] }
  for (const [type, list] of Object.entries(favorites)) {
    const dir = join(userData, 'sync', 'favorites', type)
    const entries = list.map((entry: Favorite) => ({
      ...entry,
      filename: `${entry.id}.json`,
      hubPostId: hubPostIds[entry.id],
    }))
    writeJson(join(dir, 'index.json'), { type, entries })
    for (const entry of entries) writeJson(join(dir, entry.filename), {})
  }
}

const SNAPSHOTS = [
  {
    uid: 'doc-dummy-uid-1',
    name: 'Corne',
    entries: [
      { id: 'doc-snap-1', label: 'Default', savedAt: '2026-03-10T12:00:00.000Z', updatedAt: '2026-03-15T09:30:00.000Z' },
      { id: 'doc-snap-2', label: 'Gaming', savedAt: '2026-03-12T14:30:00.000Z' },
    ],
  },
  {
    uid: 'doc-dummy-uid-2',
    name: 'Sofle',
    entries: [{ id: 'doc-snap-3', label: 'Work', savedAt: '2026-03-08T09:00:00.000Z' }],
  },
]

/** Writes the saved layouts of the File tab's and the Data window's
 *  keyboards. */
function seedSnapshots(userData: string): void {
  for (const { uid, name, entries } of SNAPSHOTS) {
    writeJson(join(userData, 'sync', 'keyboards', uid, 'snapshots', 'index.json'), {
      uid,
      entries: entries.map((entry) => ({
        ...entry,
        filename: `${name}_${entry.savedAt.slice(0, 19).replace(/:/g, '-')}.pipette`,
        vilVersion: 2,
      })),
    })
  }
}

export const COLEMAK_NAME = 'Colemak (doc-capture)'
export const COLEMAK_ID = 'doc-capture-colemak'
// The Colemak permutation of the QWERTY keys.
const COLEMAK_MAP: Record<string, string> = {
  KC_E: 'F', KC_R: 'P', KC_T: 'G', KC_Y: 'J', KC_U: 'L', KC_I: 'U', KC_O: 'Y',
  KC_P: ';', KC_S: 'R', KC_D: 'S', KC_F: 'T', KC_G: 'D', KC_J: 'N', KC_K: 'E',
  KC_L: 'I', KC_SCOLON: 'O', KC_N: 'K',
}

/** Writes a Colemak Key Label that may rewrite the keymap, so the editor
 *  offers that without a Hub download. */
function seedKeyLabel(userData: string): void {
  const dir = join(userData, 'sync', 'key-labels')
  const filename = `${COLEMAK_ID}.json`
  const now = new Date().toISOString()
  writeJson(join(dir, 'index.json'), {
    entries: [{ id: COLEMAK_ID, name: COLEMAK_NAME, uploaderName: 'pipette', filename, savedAt: now, updatedAt: now }],
  })
  writeJson(join(dir, filename), { name: COLEMAK_NAME, map: COLEMAK_MAP, keymapApplicable: true })
}

/** Everything the main capture shows. The app must have run once with this
 *  directory (seed-analytics.ts). */
export function seedMainCapture(userData: string): void {
  seedFavorites(userData)
  seedSnapshots(userData)
  seedTypingAnalytics(userData, Date.now())
  seedFilterStore(userData)
  seedKeyLabel(userData)
}
