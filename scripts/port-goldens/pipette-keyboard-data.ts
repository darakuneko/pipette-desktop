// SPDX-License-Identifier: GPL-2.0-or-later
// Records what the TypeScript file rules read and write, for the tests of
// src-tauri/crates/pipette-keyboard-data, and writes the QMK settings table of
// that crate. Usage:
//
//   npx tsx scripts/port-goldens/pipette-keyboard-data.ts [source-root]
//
// `source-root` is the checkout the settings file rules are imported from
// (pipette-keyboard-data-settings.ts); the rest is read from this one.
//
// The keycode tables of the TypeScript are module state, so each keyboard
// context runs in a process of its own.

import { execFileSync } from 'node:child_process'
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import settingsDefs from '../../src/shared/qmk-settings-defs.json'
import type { QmkSettingsField } from '../../src/shared/types/protocol'
import { CRATE, FIXTURES, ROOT } from './pipette-keyboard-data-common'

function writeQmkTable(): void {
  const lines = [
    '// SPDX-License-Identifier: GPL-2.0-or-later',
    '// The fields of src/shared/qmk-settings-defs.json. Included by',
    '// src/qmk_settings.rs.',
    '',
    'pub const QMK_SETTINGS_TABS: &[QmkSettingsTab] = &[',
  ]
  const option = (value: number | undefined): string => (value === undefined ? 'None' : `Some(${value})`)
  for (const tab of settingsDefs.tabs as { name: string; fields: QmkSettingsField[] }[]) {
    lines.push('    QmkSettingsTab {', `        name: ${JSON.stringify(tab.name)},`, '        fields: &[')
    for (const f of tab.fields) {
      lines.push(
        '            QmkSettingsField {',
        `                kind: QmkFieldKind::${f.type === 'boolean' ? 'Boolean' : 'Integer'},`,
        `                title: ${JSON.stringify(f.title)},`,
        `                qsid: ${f.qsid},`,
        `                width: ${option(f.width)},`,
        `                bit: ${option(f.bit)},`,
        `                min: ${option(f.min)},`,
        `                max: ${option(f.max)},`,
        '            },',
      )
    }
    lines.push('        ],', '    },')
  }
  lines.push('];')
  writeFileSync(join(CRATE, 'data/qmk_settings_defs.rs'), `${lines.join('\n')}\n`)
}

function run(script: string, ...args: string[]): void {
  execFileSync('npx', ['tsx', join(ROOT, 'scripts/port-goldens', script), ...args], {
    cwd: ROOT,
    stdio: ['ignore', 'ignore', 'inherit'],
  })
}

mkdirSync(FIXTURES, { recursive: true })
writeQmkTable()
run('pipette-keyboard-data-vial-gui.ts')
run('pipette-keyboard-data-pure.ts')
run('pipette-keyboard-data-settings.ts', ...process.argv.slice(2, 3))
// The files of both protocols are made first, then each is opened on both.
for (const protocol of ['5', '6']) run('pipette-keyboard-data-files.ts', 'make', protocol)
for (const protocol of ['5', '6']) run('pipette-keyboard-data-files.ts', 'open', protocol)
