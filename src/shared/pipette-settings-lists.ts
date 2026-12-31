// SPDX-License-Identifier: GPL-2.0-or-later
// How a list or a map of a keyboard's settings, changed without knowing the
// stored one, is added to it: by the app after a failed read, and by the sync
// merge for a file written in place of a damaged one (pipette-sync, which has
// the same rules; its tests/fixtures/settings_lists.json holds both to them).

import type { PipetteSettingsPatch, TypingTestResult } from './types/pipette-settings'

/** The stored results and the changed ones it lacks, newest first. */
export function addResults<T extends { date: string }>(stored: readonly T[], changed: readonly T[]): T[] {
  const added = changed.filter((r) => !stored.some((s) => s.date === r.date))
  return [...added, ...stored].sort((a, b) => (a.date < b.date ? 1 : a.date > b.date ? -1 : 0))
}

/** The stored entries with the changed ones over them. */
export function addEntries<T extends object>(stored: T | undefined, changed: T): T {
  return { ...stored, ...changed }
}

/** A changed name replaces the stored one of its layer; the other layers keep
 *  theirs. `edited` are the changed layers; without it, those with a name. */
export function addLayerNames(stored: readonly string[], names: readonly string[], edited?: ReadonlySet<number>): string[] {
  const length = Math.max(names.length, stored.length)
  return Array.from({ length }, (_, i) => ((edited ? edited.has(i) : names[i]) ? names[i] : stored[i]) ?? '')
}

/** `patch`, made without knowing the stored settings, with its lists and maps
 *  added to those of `stored`. */
export function addPatchLists(stored: Record<string, unknown>, patch: PipetteSettingsPatch): PipetteSettingsPatch {
  const next = { ...patch }
  const entries = <T,>(value: unknown): T | undefined => value as T | undefined
  if (next.typingTestResults && Array.isArray(stored.typingTestResults)) {
    next.typingTestResults = addResults(stored.typingTestResults as TypingTestResult[], next.typingTestResults)
  }
  if (next.layerNames && Array.isArray(stored.layerNames)) {
    next.layerNames = addLayerNames(stored.layerNames as string[], next.layerNames)
  }
  if (next.typingTestComparisonBaselines) {
    next.typingTestComparisonBaselines = addEntries(
      entries(stored.typingTestComparisonBaselines), next.typingTestComparisonBaselines,
    )
  }
  // No entry left means that none was seen, not that the stored ones are gone.
  if (next.viewMatrix === null) delete next.viewMatrix
  else if (next.viewMatrix) next.viewMatrix = addEntries(entries(stored.viewMatrix), next.viewMatrix)
  const fingers = next.analyze?.fingerAssignments
  if (fingers) {
    const before = entries<NonNullable<PipetteSettingsPatch['analyze']>>(stored.analyze)?.fingerAssignments
    next.analyze = { ...next.analyze, fingerAssignments: addEntries(before, fingers) }
  }
  return next
}
