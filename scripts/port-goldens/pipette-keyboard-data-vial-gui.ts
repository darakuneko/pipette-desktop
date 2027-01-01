// SPDX-License-Identifier: GPL-2.0-or-later
// Writes the names Pipette gives every keycode with a few keyboards
// connected, and has vial-gui's Python read them
// (src-tauri/crates/pipette-keyboard-data/scripts/vial_gui_names.py).
// pipette-keyboard-data.ts runs it. vial-gui is taken from ../vial-gui, or
// from VIAL_GUI.

import { execFileSync } from 'node:child_process'
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { recreateKeyboardKeycodes, serialize, type CustomKeycodeDefinition } from '../../src/shared/keycodes/keycodes'
import { CRATE, ROOT } from './pipette-keyboard-data-common'

const definition = JSON.parse(
  readFileSync(join(ROOT, 'src-tauri/crates/pipette-ui/tests/fixtures/definitions/gpk60-63r-definition.json'), 'utf8'),
) as { customKeycodes: CustomKeycodeDefinition[] }

const FEATURES = ['caps_word', 'layer_lock', 'persistent_default_layer', 'repeat_key']

const many = Array.from({ length: 64 }, (_, i) => ({ name: `C${i}`, title: `C ${i}`, shortName: `C${i}` }))

const KEYBOARDS = [
  { layers: 1, macroCount: 0, tapDanceCount: 0, customKeycodes: null, midi: '' },
  { layers: 4, macroCount: 16, tapDanceCount: 32, customKeycodes: definition.customKeycodes, midi: '' },
  { layers: 4, macroCount: 16, tapDanceCount: 32, customKeycodes: null, midi: 'basic' },
  { layers: 16, macroCount: 128, tapDanceCount: 64, customKeycodes: null, midi: '' },
  { layers: 32, macroCount: 256, tapDanceCount: 256, customKeycodes: many, midi: 'advanced' },
]

/** Every number vial-gui can hold. */
const CODES = Array.from({ length: 0x10000 }, (_, i) => i)

const recorded = [5, 6].flatMap((vialProtocol) => KEYBOARDS.map((keyboard) => {
  recreateKeyboardKeycodes({ ...keyboard, vialProtocol, supportedFeatures: new Set(FEATURES) })
  return {
    context: { ...keyboard, vialProtocol, supportedFeatures: FEATURES },
    names: CODES.map((code) => [code, serialize(code)]),
  }
}))

const scratch = mkdtempSync(join(tmpdir(), 'pipette-vial-gui-'))
try {
  const names = join(scratch, 'names.json')
  writeFileSync(names, JSON.stringify(recorded))
  const vialGui = process.env.VIAL_GUI ?? resolve(ROOT, '../vial-gui')
  execFileSync(
    'python3',
    ['-B', join(CRATE, 'scripts/vial_gui_names.py'), names, join(vialGui, 'src/main/python'), CRATE],
    { stdio: ['ignore', 'inherit', 'inherit'] },
  )
} finally {
  rmSync(scratch, { recursive: true, force: true })
}
