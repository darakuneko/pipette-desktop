// SPDX-License-Identifier: GPL-2.0-or-later
// Records the goldens of the pipette-ui JSON editors: the text they open with,
// and what they make of typed text, rendered in jsdom from the renderer's
// components.
// Run from the repository root:
//   npx tsx scripts/port-goldens/pipette-ui-json.ts

import { writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import * as React from 'react'
import { createElement, type FunctionComponent } from 'react'
// @ts-expect-error jsdom ships no type declarations.
import { JSDOM } from 'jsdom'

// The renderer's .tsx files are compiled for the classic JSX runtime here.
Object.assign(globalThis, { React })

const SCRIPT = fileURLToPath(import.meta.url)
const ROOT = resolve(SCRIPT, '../../..')
const FIXTURES = join(ROOT, 'src-tauri/crates/pipette-ui/tests/fixtures')

function installDom(): void {
  const dom = new JSDOM('<!doctype html><html><body></body></html>', { pretendToBeVisual: true, url: 'http://localhost/' })
  const window = dom.window as unknown as Record<string, unknown>
  for (const name of [
    'window', 'document', 'navigator', 'Node', 'Element', 'HTMLElement', 'HTMLTextAreaElement', 'HTMLButtonElement',
    'MutationObserver', 'DOMRect', 'Event', 'KeyboardEvent', 'MouseEvent', 'getComputedStyle',
    'requestAnimationFrame', 'cancelAnimationFrame',
  ]) {
    Object.defineProperty(globalThis, name, { value: name === 'window' ? dom.window : window[name], configurable: true, writable: true })
  }
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
}

type Kind = 'tapDance' | 'combo' | 'keyOverride' | 'altRepeatKey' | 'macro'

async function main(): Promise<void> {
  installDom()
  const K = await import('../../src/shared/keycodes/keycodes')
  K.setProtocol(6)
  K.recreateKeyboardKeycodes({
    vialProtocol: 6, layers: 4, macroCount: 16, tapDanceCount: 32, customKeycodes: null, midi: '',
    supportedFeatures: new Set(['caps_word', 'layer_lock', 'persistent_default_layer', 'repeat_key']),
  } as never)

  const { render, fireEvent, cleanup, act } = await import('@testing-library/react')
  await import('../../src/renderer/i18n')
  const i18n = (await import('i18next')).default
  const { TapDanceJsonEditor } = await import('../../src/renderer/components/editors/TapDanceJsonEditor')
  const { JsonEditorModal } = await import('../../src/renderer/components/editors/JsonEditorModal')
  const S = await import('../../src/renderer/components/editors/json-entry-serializers')
  const t = i18n.t.bind(i18n) as (key: string, opts?: Record<string, unknown>) => string

  const A = 0x04
  const BOOT = 0x7c00
  const entries: Record<Kind, unknown[]> = {
    tapDance: [
      { onTap: A, onHold: 0x2104, onDoubleTap: 0, onTapHold: BOOT, tappingTerm: 200 },
      { onTap: 0, onHold: 0, onDoubleTap: 0, onTapHold: 0, tappingTerm: 0 },
    ],
    combo: [{ key1: A, key2: 5, key3: 0, key4: 0, output: 0x29 }, { key1: 0, key2: 0, key3: 0, key4: 0, output: 0 }],
    keyOverride: [{
      triggerKey: 0x2a, replacementKey: 0x4c, layers: 65535, triggerMods: 2, negativeMods: 0, suppressedMods: 2,
      options: 7, enabled: true,
    }],
    altRepeatKey: [{ lastKey: A, altKey: 5, allowedMods: 0, options: 1, enabled: false }],
    macro: [[{ type: 'text', text: 'hi' }, { type: 'tap', keycodes: [A, 5] }, { type: 'delay', delay: 10 }], []],
  }

  const td = (rest: unknown[]): unknown => [rest, ['KC_NO', 'KC_NO', 'KC_NO', 'KC_NO', 0]]
  const typed: Record<Kind, unknown[]> = {
    tapDance: [
      'x', '{}', [], td(['KC_B', 'KC_NO', 'KC_NO', 'KC_NO', 100]), td(['KC_B', 'KC_NO', 'KC_NO', 'KC_NO', 10001]),
      td(['KC_B', 'KC_NO', 'KC_NO', 'KC_NO', -1]), td(['KC_B', 'KC_NO', 'KC_NO', 'KC_NO', '5']),
      td(['KC_B', 'KC_NO', 'KC_NO', 'KC_NO', 12.5]), td(['KC_NOPE', 'KC_NO', 'KC_NO', 'KC_NO', 1]),
      td(['', 'KC_NO', 'KC_NO', 'KC_NO', 1]), td(['0x7C00', 'LT2(KC_A)', 'KC_NO', 'KC_NO', 1]),
      td([1, 'KC_NO', 'KC_NO', 'KC_NO', 1]), td(['KC_B', 'KC_NO', 'KC_NO', 'KC_NO']),
    ],
    combo: [
      'x', [], [['KC_B', 'KC_NO', 'KC_NO', 'KC_NO', 'KC_C'], ['KC_NO', 'KC_NO', 'KC_NO', 'KC_NO', 'KC_NO']],
      [['KC_B'], []], [['KC_NOPE', 'KC_NO', 'KC_NO', 'KC_NO', 'KC_C'], ['KC_NO', 'KC_NO', 'KC_NO', 'KC_NO', 'KC_NO']],
      [[1, 'KC_NO', 'KC_NO', 'KC_NO', 'KC_C'], ['KC_NO', 'KC_NO', 'KC_NO', 'KC_NO', 'KC_NO']],
    ],
    keyOverride: [
      'x', [1], [{ triggerKey: 'KC_A', replacementKey: 'KC_B', layers: 1, triggerMods: 0, negativeMods: 0, suppressedMods: 0, options: 127, enabled: false }],
      [{ triggerKey: 'KC_A', replacementKey: 'KC_B', layers: 65536, triggerMods: 0, negativeMods: 0, suppressedMods: 0, options: 0, enabled: false }],
      [{ triggerKey: 'KC_A', replacementKey: 'KC_B', layers: 1, triggerMods: 256, negativeMods: 0, suppressedMods: 0, options: 0, enabled: false }],
      [{ triggerKey: 'KC_A', replacementKey: 'KC_B', layers: 1, triggerMods: 0, negativeMods: 0, suppressedMods: 0, options: 128, enabled: false }],
      [{ triggerKey: 'KC_A', replacementKey: 'KC_B', layers: 1.5, triggerMods: 0, negativeMods: 0, suppressedMods: 0, options: 0, enabled: false }],
      [{ triggerKey: 'KC_A', replacementKey: 'KC_B', layers: 1, triggerMods: 0, negativeMods: 0, suppressedMods: 0, options: 0, enabled: 1 }],
      [{ triggerKey: 'KC_A', replacementKey: 'KC_NOPE', layers: 1, triggerMods: 0, negativeMods: 0, suppressedMods: 0, options: 0, enabled: true }],
    ],
    altRepeatKey: [
      'x', [[]], [{ lastKey: 'KC_C', altKey: 'KC_D', allowedMods: 255, options: 7, enabled: true }],
      [{ lastKey: 'KC_C', altKey: 'KC_D', allowedMods: 0, options: 8, enabled: true }],
      [{ lastKey: 'KC_NOPE', altKey: 'KC_D', allowedMods: 0, options: 0, enabled: true }],
      [{ lastKey: 'KC_C', altKey: 'KC_D', allowedMods: 0, options: 0 }],
    ],
    macro: [
      'x', [], [[['text', 'yo']], []], [[['text', 'café']], []], [[['tap', 'KC_A']], 5], [[['jump']], []],
      [[['delay', -1]], []], [[['delay', 1.5]], []], [[['text', 'a', 'b']], []],
    ],
  }

  const serialize: Record<Kind, (value: unknown[]) => string | null> = {
    tapDance: () => null,
    combo: (v) => S.comboToJson(v as never),
    keyOverride: (v) => S.keyOverrideToJson(v as never),
    altRepeatKey: (v) => S.altRepeatKeyToJson(v as never),
    macro: (v) => S.macroToJson(v as never),
  }
  const parsers: Record<Exclude<Kind, 'tapDance'>, (text: string) => { error: string | null }> = {
    combo: (text) => S.parseCombo(text, entries.combo.length, t),
    keyOverride: (text) => S.parseKeyOverride(text, entries.keyOverride.length, t),
    altRepeatKey: (text) => S.parseAltRepeatKey(text, entries.altRepeatKey.length, t),
    macro: (text) => S.parseMacro(text, entries.macro.length, t, 6),
  }

  const fixtures: unknown[] = []
  for (const kind of Object.keys(entries) as Kind[]) {
    const applied: unknown[] = []
    const onApply = (value: unknown) => { applied.push(value) }
    const element = kind === 'tapDance'
      ? createElement(TapDanceJsonEditor, { entries: entries[kind] as never, onApply, onClose: () => {} })
      : createElement(JsonEditorModal as unknown as FunctionComponent<Record<string, unknown>>, {
        title: '', initialText: serialize[kind](entries[kind]), parse: parsers[kind], onApply, onClose: () => {},
        testIdPrefix: 'json',
      })
    const prefix = kind === 'tapDance' ? 'tap-dance-json-editor' : 'json'
    const result = render(element)
    const area = result.getByTestId(`${prefix}-textarea`) as HTMLTextAreaElement
    const initial = area.value
    const inputs: unknown[] = []
    for (const value of typed[kind]) {
      const text = typeof value === 'string' ? value : JSON.stringify(value)
      fireEvent.change(area, { target: { value: text } })
      const error = result.queryByTestId(`${prefix}-error`)?.textContent ?? null
      const button = result.getByTestId(`${prefix}-apply`) as HTMLButtonElement
      let value_: unknown = null
      if (!button.disabled) {
        await act(async () => { fireEvent.click(button) })
        value_ = applied.pop() ?? null
      }
      inputs.push({ text, error, value: value_ })
    }
    cleanup()
    fixtures.push({ kind, entries: entries[kind], initial, inputs })
  }
  writeFileSync(join(FIXTURES, 'editors-json.json'), `${JSON.stringify(fixtures)}\n`)
}

await main()
