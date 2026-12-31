// SPDX-License-Identifier: GPL-2.0-or-later
// Records the goldens of the pipette-ui entry editors: what the Tap Dance,
// Combo, Key Override and Alt Repeat Key dialogs show and save after each
// step, rendered in jsdom from the renderer's components.
// Run from the repository root:
//   npx tsx scripts/port-goldens/pipette-ui-editors.ts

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
    'window', 'document', 'navigator', 'Node', 'Element', 'HTMLElement', 'HTMLInputElement', 'HTMLButtonElement',
    'MutationObserver', 'DOMRect', 'Event', 'KeyboardEvent', 'MouseEvent', 'getComputedStyle',
    'requestAnimationFrame', 'cancelAnimationFrame',
  ]) {
    Object.defineProperty(globalThis, name, { value: name === 'window' ? dom.window : window[name], configurable: true, writable: true })
  }
  class Observer {
    observe(): void {}
    disconnect(): void {}
    unobserve(): void {}
  }
  Object.assign(globalThis, { ResizeObserver: Observer, IS_REACT_ACT_ENVIRONMENT: true })
  const answer = async (): Promise<unknown> => ({ success: true, entries: [] })
  Object.assign(dom.window as object, {
    ResizeObserver: Observer,
    vialAPI: new Proxy({ appConfigGetAll: async () => ({}), appConfigSet: async () => {} } as Record<string, unknown>, {
      get: (target, name: string) => target[name] ?? answer,
    }),
  })
}

type Kind = 'tapDance' | 'combo' | 'keyOverride' | 'altRepeatKey'
type Entry = Record<string, number | boolean>
type Step = [string, ...(string | number)[]]

interface Case {
  name: string
  kind: Kind
  entry: Entry
  unlocked?: boolean
  steps: Step[]
}

const BOOT = 0x7c00
const A = 0x04

const td = (rest: Entry = {}): Entry => ({ onTap: 0, onHold: 0, onDoubleTap: 0, onTapHold: 0, tappingTerm: 200, ...rest })
const combo = (rest: Entry = {}): Entry => ({ key1: 0, key2: 0, key3: 0, key4: 0, output: 0, ...rest })
const ko = (rest: Entry = {}): Entry => ({
  triggerKey: 0, replacementKey: 0, layers: 0xffff, triggerMods: 0, negativeMods: 0, suppressedMods: 0, options: 7,
  enabled: false, ...rest,
})
const ar = (rest: Entry = {}): Entry => ({ lastKey: 0, altKey: 0, allowedMods: 0, options: 0, enabled: false, ...rest })

const save: Step = ['save']
const clear: Step = ['clear']
const revert: Step = ['revert']

const CASES: Case[] = [
  { name: 'td terms', kind: 'tapDance', entry: td({ onTap: A }), steps: [
    ['term', '250'], ['term', '200'], ['term', ''], ['term', '20000'], ['term', '-5'], ['term', '12.5'], save,
  ] },
  { name: 'td pick clear revert', kind: 'tapDance', entry: td({ onTap: A }), steps: [
    ['pick', 1, 'B'], clear, revert, revert, ['pick', 0, 'C'], clear, clear, save, ['close'],
  ] },
  { name: 'combo save', kind: 'combo', entry: combo(), steps: [['pick', 0, 'A'], ['pick', 4, 'B'], save] },
  { name: 'combo boot locked', kind: 'combo', entry: combo({ key1: A }), unlocked: false, steps: [
    ['pick', 1, 'B'], ['unlock'],
  ] },
  { name: 'combo boot guarded', kind: 'combo', entry: combo({ key1: BOOT }), unlocked: false, steps: [
    ['pick', 1, 'B'], save, ['unlock'],
  ] },
  { name: 'combo boot revert', kind: 'combo', entry: combo({ key1: BOOT }), unlocked: false, steps: [
    ['pick', 1, 'B'], save, revert, revert, ['unlock'],
  ] },
  { name: 'ko enable', kind: 'keyOverride', entry: ko(), steps: [
    ['enabled'], ['mods', 'triggerMods', 1], ['enabled'], ['option', 'OneShot'], ['option', 'ActivationRequired'],
    ['layer', 3], ['layersNone'], ['layersAll'], ['mods', 'negativeMods', 4], ['mods', 'suppressedMods', 7], save,
  ] },
  { name: 'ko normalize', kind: 'keyOverride', entry: ko({ triggerMods: 2, enabled: true }), steps: [
    ['mods', 'triggerMods', 1], ['mods', 'triggerMods', 1], ['enabled'], save,
  ] },
  { name: 'ko unconfigured stays enabled until touched', kind: 'keyOverride', entry: ko({ enabled: true }), steps: [
    ['option', 'OneShot'], ['layer', 0], save,
  ] },
  { name: 'ko clear', kind: 'keyOverride', entry: ko({ triggerKey: A, replacementKey: BOOT, enabled: true, layers: 5 }),
    unlocked: false, steps: [clear, clear, save, revert, revert, save] },
  { name: 'ko boot replacement', kind: 'keyOverride', entry: ko({ triggerKey: A, replacementKey: BOOT }), unlocked: false,
    steps: [['enabled'], save, ['unlock']] },
  { name: 'ar enable', kind: 'altRepeatKey', entry: ar(), steps: [
    ['enabled'], ['pick', 0, 'A'], ['enabled'], ['mods', 'allowedMods', 0], ['option', 'DefaultToThisAltKey'], save,
  ] },
  { name: 'ar boot', kind: 'altRepeatKey', entry: ar({ lastKey: A, altKey: BOOT }), unlocked: true, steps: [
    ['enabled'], save,
  ] },
  { name: 'ar unchanged', kind: 'altRepeatKey', entry: ar({ lastKey: A }), steps: [['enabled'], ['enabled']] },
]

const PREFIX: Record<Kind, string> = { tapDance: 'td', combo: 'combo', keyOverride: 'ko', altRepeatKey: 'ar' }

async function main(): Promise<void> {
  installDom()
  const K = await import('../../src/shared/keycodes/keycodes')
  K.setProtocol(6)
  K.recreateKeyboardKeycodes({
    vialProtocol: 6, layers: 4, macroCount: 16, tapDanceCount: 32, customKeycodes: null, midi: '',
    supportedFeatures: new Set(['caps_word', 'layer_lock', 'persistent_default_layer', 'repeat_key']),
  } as never)

  const { render, fireEvent, cleanup, act, within } = await import('@testing-library/react')
  await import('../../src/renderer/i18n')
  const { AppConfigProvider } = await import('../../src/renderer/hooks/useAppConfig')
  const { TapDanceModal } = await import('../../src/renderer/components/editors/TapDanceModal')
  const { ComboPanelModal } = await import('../../src/renderer/components/editors/ComboPanelModal')
  const { KeyOverridePanelModal } = await import('../../src/renderer/components/editors/KeyOverridePanelModal')
  const { AltRepeatKeyPanelModal } = await import('../../src/renderer/components/editors/AltRepeatKeyPanelModal')
  const i18n = (await import('i18next')).default

  async function record(spec: Case): Promise<unknown> {
    const saves: unknown[] = []
    let closes = 0
    let unlocks = 0
    let unlocked = spec.unlocked ?? true
    const entry = spec.entry
    const entries = [entry]
    const props = (): Record<string, unknown> => ({
      index: 0, initialIndex: 0, entry, entries, unlocked, quickSelect: true, vialProtocol: 6,
      onSave: async (_: number, saved: unknown) => { saves.push(saved) },
      onSetEntry: async (_: number, saved: unknown) => { saves.push(saved) },
      onClose: () => { closes += 1 },
      onUnlock: () => { unlocks += 1 },
    })
    const Modal = {
      tapDance: TapDanceModal, combo: ComboPanelModal, keyOverride: KeyOverridePanelModal,
      altRepeatKey: AltRepeatKeyPanelModal,
    }[spec.kind] as unknown as FunctionComponent<Record<string, unknown>>
    const element = () => createElement(AppConfigProvider, null, createElement(Modal, props()))
    const result = render(element())
    await act(async () => {})

    const prefix = PREFIX[spec.kind]
    const root = () => result.getByTestId(`${prefix}-modal`)
    const button = (name: string) => result.queryByTestId(`${prefix}-modal-${name}`) as HTMLButtonElement | null
    // The row of a picker or option list, found by its label.
    const group = (key: string): HTMLElement => {
      const label = i18n.t(key)
      const found = Array.from(root().querySelectorAll('label, span')).find((el) => el.textContent === label)
      if (!found) throw new Error(`${spec.name}: no group ${label}`)
      return found.parentElement!
    }
    const boxes = (el: HTMLElement) => Array.from(el.querySelectorAll<HTMLInputElement>('input[type=checkbox]'))
    const editor = prefix === 'ko' ? 'keyOverride' : 'altRepeatKey'

    async function step([name, ...args]: Step): Promise<void> {
      if (name === 'save' || name === 'clear' || name === 'revert' || name === 'close') {
        fireEvent.click(button(name)!)
      } else if (name === 'enabled') {
        const box = result.getByTestId(`${prefix}-enabled`) as HTMLInputElement
        if (!box.disabled) fireEvent.click(box)
      } else if (name === 'term') {
        fireEvent.change(root().querySelector('input[type=number]')!, { target: { value: args[0] } })
      } else if (name === 'option') {
        fireEvent.click(within(group(`editor.${editor}.options`)).getByText(String(args[0])))
      } else if (name === 'layer') {
        fireEvent.click(boxes(group('editor.keyOverride.layers'))[Number(args[0])])
      } else if (name === 'layersAll' || name === 'layersNone') {
        const key = name === 'layersAll' ? 'editor.keyOverride.enableAll' : 'editor.keyOverride.disableAll'
        fireEvent.click(within(group('editor.keyOverride.layers')).getByText(i18n.t(key)))
      } else if (name === 'mods') {
        fireEvent.click(boxes(group(`editor.${editor}.${args[0]}`))[Number(args[1])])
      } else if (name === 'pick') {
        fireEvent.click(within(root()).getAllByTestId('keycode-field')[Number(args[0])])
        await act(async () => {})
        const picker = within(root()).getByTestId('tabbed-keycodes-root')
        const tile = Array.from(picker.querySelectorAll('button')).find((el) => el.textContent === args[1])
        if (!tile) throw new Error(`${spec.name}: no tile ${args[1]}`)
        fireEvent.click(tile)
      } else if (name === 'unlock') {
        unlocked = true
        result.rerender(element())
      }
      await act(async () => {})
    }

    function read(): Record<string, unknown> {
      const box = result.queryByTestId(`${prefix}-enabled`) as HTMLInputElement | null
      const term = root().querySelector<HTMLInputElement>('input[type=number]')
      const save = button('save')
      return {
        dirty: save ? !save.disabled : null,
        enabled: box ? { checked: box.checked, disabled: box.disabled } : null,
        term: term ? term.value : null,
        clear: button('clear')?.textContent === i18n.t('common.confirmClear'),
        revert: button('revert')?.textContent === i18n.t('common.confirmRevert'),
        saves: saves.splice(0),
        closes,
        unlocks,
      }
    }

    const steps: unknown[] = [{ step: null, ...read() }]
    for (const [name, ...args] of spec.steps) {
      await step([name, ...args])
      // What the dialog saved and shows, after its owner would have closed it.
      steps.push({ step: [name, ...args], ...read() })
    }
    cleanup()
    return { name: spec.name, kind: spec.kind, entry: spec.entry, unlocked: spec.unlocked ?? true, steps }
  }

  const cases: unknown[] = []
  for (const spec of CASES) cases.push(await record(spec))
  writeFileSync(join(FIXTURES, 'editors-entries.json'), `${JSON.stringify(cases)}\n`)
}

await main()
