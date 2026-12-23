// SPDX-License-Identifier: GPL-2.0-or-later
//
// buildSnapshotExportParams/buildVilExportContext are the single shared
// implementation behind useEntryOperations.buildEntryParams and
// useSnapshotActions.buildExportBundle — this pins their field-by-field
// contract directly so both call sites can stay thin wrappers. Definition
// precedence (snapshot's own definition vs. the fallback definition) is
// pinned end-to-end by useEntryOperations.test.ts instead of being
// duplicated here.

import { describe, it, expect } from 'vitest'
import { buildSnapshotExportParams, buildVilExportContext } from '../snapshot-export-params'
import type { KeyboardDefinition, VilFile } from '../../../shared/types/protocol'

const SNAPSHOT_DEFINITION: KeyboardDefinition = {
  matrix: { rows: 1, cols: 1 },
  layouts: { keymap: [['0,0']] },
  customKeycodes: [{ name: 'SNAP_KC', title: 'SNAP_KC', shortName: 'SNAP_KC' }],
}

function buildVilData(overrides: Partial<VilFile> = {}): VilFile {
  return {
    uid: 'test-uid',
    keymap: {},
    encoderLayout: {},
    macros: [],
    layoutOptions: 0,
    tapDance: [],
    combo: [],
    keyOverride: [],
    altRepeatKey: [],
    qmkSettings: {},
    ...overrides,
  }
}

describe('buildSnapshotExportParams', () => {
  it('with no definition at all (fallbackDefinition null, snapshot has none), degrades to empty geometry', () => {
    const vilData = buildVilData()

    const params = buildSnapshotExportParams(vilData, {
      fallbackDefinition: null,
      macroCount: 16,
      vialProtocol: 6,
    })

    expect(params.keys).toEqual([])
    expect(params.matrixRows).toBe(0)
    expect(params.matrixCols).toBe(0)
    expect(params.encoderCount).toBe(0)
    expect(params.layoutOptions.size).toBe(0)
    expect(params.customKeycodes).toBeUndefined()
  })

  it('reads keycodes that need a keyboard from the macro buffer', () => {
    const vilData = buildVilData({ macros: [1, 5, 1, 0x77, 0], macroJson: [[['tap', 'M1']]] })
    const params = buildSnapshotExportParams(vilData, { fallbackDefinition: null, macroCount: 1, vialProtocol: 6 })
    expect(params.macros).toEqual([[{ type: 'tap', keycodes: [0x7701] }]])
  })

  it('keeps every macro of the file when its names are read from the macro buffer', () => {
    const rest = Array.from({ length: 19 }, () => [['text', 'C']])
    const vilData = buildVilData({ macros: [1, 5, 1, 0x77, 0, ...rest.flatMap(() => [0x43, 0])], macroJson: [[['tap', 'M1']], ...rest] })
    const params = buildSnapshotExportParams(vilData, { fallbackDefinition: null, macroCount: 16, vialProtocol: 6 })
    expect(params.macros).toHaveLength(20)
  })

  it('prefers macroJson when it holds the same as the macro buffer', () => {
    const vilData = buildVilData({
      definition: SNAPSHOT_DEFINITION,
      macros: [104, 105, 0], // would decode to one text "hi" if the buffer were used
      macroJson: [[['text', 'h'], ['text', 'i']]],
    })

    const params = buildSnapshotExportParams(vilData, {
      fallbackDefinition: null,
      macroCount: 16,
      vialProtocol: 1,
    })

    expect(params.macros).toEqual([[{ type: 'text', text: 'h' }, { type: 'text', text: 'i' }]])
  })

  it('falls back to splitMacroBuffer + deserializeMacro when macroJson is absent', () => {
    const vilData = buildVilData({
      definition: SNAPSHOT_DEFINITION,
      macros: [104, 105, 0], // 'h', 'i', NUL terminator
    })

    const params = buildSnapshotExportParams(vilData, {
      fallbackDefinition: null,
      macroCount: 16,
      vialProtocol: 1, // pre-advanced-macros: plain ASCII decodes to text
    })

    expect(params.macros).toEqual([[{ type: 'text', text: 'hi' }]])
  })
})

describe('buildVilExportContext', () => {
  it('exports the macros of a file with a KC_NO in its bytes with their right numbers', () => {
    const vilData = buildVilData({
      macros: [1, 1, 4, 1, 1, 0, 0, 0x43, 0],
      macroJson: [[['tap', 'KC_A', 'KC_NO']], [['text', 'C']]],
    })
    const params = { matrixRows: 1, matrixCols: 1, layers: 1, encoderCount: 0 }
    const { macroActions } = buildVilExportContext(vilData, params, { macroCount: 2, vialProtocol: 6, viaProtocol: 9 })
    expect(macroActions).toEqual([[['tap', 'KC_A']], [['text', 'C']]])
  })

  it('derives rows/cols/layers/encoderCount from the passed-in params, and re-decodes macroActions', () => {
    const vilData = buildVilData({
      definition: SNAPSHOT_DEFINITION,
      keymap: { '0,0': 4, '1,0': 5 },
      macros: [104, 105, 0],
    })
    const params = buildSnapshotExportParams(vilData, {
      fallbackDefinition: null,
      macroCount: 16,
      vialProtocol: 1,
    })

    const context = buildVilExportContext(vilData, params, {
      vialProtocol: 1,
      viaProtocol: 12,
      macroCount: 16,
    })

    expect(context.rows).toBe(1)
    expect(context.cols).toBe(1)
    expect(context.layers).toBe(2)
    expect(context.encoderCount).toBe(0)
    expect(context.vialProtocol).toBe(1)
    expect(context.viaProtocol).toBe(12)
    expect(context.macroActions).toEqual([[['text', 'hi']]])
  })
})
