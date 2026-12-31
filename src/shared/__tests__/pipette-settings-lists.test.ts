// SPDX-License-Identifier: GPL-2.0-or-later
// The list rules shared with the sync merge, over the same cases.

import { describe, it, expect } from 'vitest'
import { addEntries, addLayerNames, addResults } from '../pipette-settings-lists'
import fixture from '../../../src-tauri/crates/pipette-sync/tests/fixtures/settings_lists.json'

const RULES: Record<string, (stored: never, changed: never) => unknown> = {
  typingTestResults: addResults,
  typingTestComparisonBaselines: addEntries,
  viewMatrix: addEntries,
  'analyze.fingerAssignments': addEntries,
  layerNames: addLayerNames,
}

describe('addLayerNames with the changed layers', () => {
  // Only the app knows them: it can tell a name cleared from one never read.
  it('clears a name that was changed to none, and keeps the other layers', () => {
    expect(addLayerNames(['Base', 'Nav'], ['', 'Sym'], new Set([0]))).toEqual(['', 'Nav'])
  })
})

describe('the list rules', () => {
  it.each(fixture.cases)('$name', ({ field, stored, local, merged }) => {
    expect(RULES[field](stored as never, local as never)).toEqual(merged)
  })
})
