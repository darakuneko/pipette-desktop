// SPDX-License-Identifier: GPL-2.0-or-later
// Records the goldens of the pipette-ui macro editor: what the macro dialog
// shows and saves after each step, and what the recorder makes of key presses,
// rendered in jsdom from the renderer's components.
// Run from the repository root:
//   npx tsx scripts/port-goldens/pipette-ui-macros.ts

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

type Step = [string, ...(string | number)[]]

interface Case {
  name: string
  protocol: number
  /** The bytes of each macro on the keyboard. */
  macros: number[][]
  index: number
  unlocked?: boolean
  autoAdvance?: boolean
  steps: Step[]
}

const text = (s: string): number[] => Array.from(new TextEncoder().encode(s))
const tap = (...codes: number[]): number[] => codes.flatMap((c) => [1, 1, c])

const save: Step = ['save']

const CASES: Case[] = [
  { name: 'add a tap and save', protocol: 6, macros: [[], [], []], index: 1, steps: [
    ['add', 'tap'], ['pick', 'A'], ['slot'], ['pick', 'B'], ['commit'], save,
  ] },
  { name: 'auto advance', protocol: 6, macros: [[], []], index: 0, autoAdvance: true, steps: [
    ['add', 'down'], ['pick', 'A'], ['pick', 'B'], ['pick', 'C'], ['deleteKey', 0], ['commit'], save,
  ] },
  { name: 'revert an edit', protocol: 6, macros: [tap(4, 5), text('hi')], index: 0, steps: [
    ['field', 0, 1], ['pick', 'C'], ['closeEdit'], ['field', 0, 0], ['pick', 'D'], ['editRevert'], ['editRevert'],
    ['field', 0, 0], ['deleteKey', 1], ['editRevert'], ['editRevert'],
  ] },
  { name: 'a new action is removed with its edit', protocol: 6, macros: [text('a'), []], index: 0, steps: [
    ['add', 'up'], ['pick', 'A'], ['closeEdit'], ['add', 'delay'], ['add', 'text'],
  ] },
  { name: 'text delay clear revert', protocol: 6, macros: [text('hello'), tap(4), []], index: 0, steps: [
    ['text', 0, 'hallo'], ['add', 'delay'], ['delay', 1, '250'], ['delay', 1, '99999'], ['delay', 1, ''],
    ['delay', 1, '12.9'], ['delay', 1, '-4'], ['clear'], ['revert'], ['revert'], ['clear'], ['clear'], save,
  ] },
  { name: 'invalid text blocks saving', protocol: 6, macros: [text('ok'), []], index: 0, steps: [
    ['text', 0, 'café'], ['text', 0, 'cafe'], save,
  ] },
  { name: 'delete actions', protocol: 6, macros: [[...text('a'), ...tap(4), 1, 4, 11, 1, ...text('b')]], index: 0, steps: [
    ['deleteAction', 1], ['deleteAction', 1], save,
  ] },
  { name: 'locked keyboard', protocol: 6, macros: [[], []], index: 0, unlocked: false, steps: [
    ['add', 'text'], ['text', 0, 'x'], save, ['unlock'],
  ] },
  { name: 'an edit gives up a waiting save', protocol: 6, macros: [[], []], index: 0, unlocked: false, steps: [
    ['add', 'text'], ['text', 0, 'x'], save, ['text', 0, 'xy'], ['unlock'],
  ] },
  { name: 'empty key actions are not saved', protocol: 6, macros: [[], []], index: 1, steps: [
    ['add', 'tap'], ['closeEdit'], ['add', 'tap'], ['commit'], ['add', 'text'], save,
  ] },
  { name: 'version 1', protocol: 1, macros: [[1, 4, ...text('z')], []], index: 0, steps: [
    ['add', 'delay'], ['add', 'tap'], ['pick', 'A'], ['commit'], save,
  ] },
  { name: 'text editor', protocol: 6, macros: [text('a'), text('b')], index: 1, steps: [
    ['textEditor', '[["text","q"],["tap","KC_A","KC_B"],["delay",5]]'], save,
  ] },
]

const RECORDINGS: { name: string; events: [string, string, number][] }[] = [
  { name: 'letters merge into text', events: [['down', 'a', 0], ['up', 'a', 50], ['down', 'b', 10], ['up', 'b', 50]] },
  { name: 'a long press', events: [['down', 'a', 0], ['up', 'a', 201]] },
  { name: 'the threshold is a tap', events: [['down', 'a', 0], ['up', 'a', 200]] },
  { name: 'shifted letter', events: [
    ['down', 'Shift', 0], ['down', 'A', 10], ['up', 'A', 30], ['up', 'Shift', 20],
  ] },
  { name: 'keys without a name', events: [
    ['down', ' ', 0], ['up', ' ', 10], ['down', 'Escape', 0], ['up', 'Escape', 10], ['down', 'Control', 0],
    ['up', 'Control', 10], ['down', 'ArrowUp', 0], ['up', 'ArrowUp', 10], ['down', '!', 0], ['up', '!', 10],
  ] },
  { name: 'named keys', events: [
    ['down', 'Enter', 0], ['up', 'Enter', 10], ['down', 'Tab', 0], ['up', 'Tab', 10], ['down', 'Backspace', 0],
    ['up', 'Backspace', 300], ['down', 'F5', 0], ['up', 'F5', 10], ['down', '-', 0], ['up', '-', 10],
    ['down', 'Home', 0], ['up', 'Home', 10], ['down', 'Delete', 0], ['up', 'Delete', 10],
    ['down', 'Alt', 0], ['up', 'Alt', 10], ['down', 'Meta', 0], ['up', 'Meta', 10],
  ] },
  { name: 'a repeat does not restart the press', events: [['down', 'a', 0], ['down', 'a', 150], ['up', 'a', 100]] },
  { name: 'held at the stop', events: [['down', 'a', 0], ['down', 'b', 10]] },
  { name: 'nothing', events: [] },
]

async function main(): Promise<void> {
  installDom()
  const K = await import('../../src/shared/keycodes/keycodes')
  const M = await import('../../src/shared/macro')
  const context = (protocol: number): void => {
    K.setProtocol(protocol)
    K.recreateKeyboardKeycodes({
      vialProtocol: protocol, layers: 4, macroCount: 16, tapDanceCount: 32, customKeycodes: null, midi: '',
      supportedFeatures: new Set(['caps_word', 'layer_lock', 'persistent_default_layer', 'repeat_key']),
    } as never)
  }
  context(6)

  const { render, fireEvent, cleanup, act, within } = await import('@testing-library/react')
  await import('../../src/renderer/i18n')
  const { AppConfigProvider } = await import('../../src/renderer/hooks/useAppConfig')
  const { MacroModal } = await import('../../src/renderer/components/editors/MacroModal')
  const { MacroRecorder } = await import('../../src/renderer/components/editors/MacroRecorder')
  const i18n = (await import('i18next')).default

  async function record(spec: Case): Promise<unknown> {
    context(spec.protocol)
    const saves: unknown[] = []
    let closes = 0
    let unlocks = 0
    let unlocked = spec.unlocked ?? true
    const buffer = spec.macros.flatMap((m) => [...m, 0])
    const Modal = MacroModal as unknown as FunctionComponent<Record<string, unknown>>
    const element = () => createElement(AppConfigProvider, null, createElement(Modal, {
      index: spec.index, macroCount: spec.macros.length, macroBufferSize: 900, macroBuffer: buffer,
      vialProtocol: spec.protocol, unlocked, quickSelect: false, autoAdvance: spec.autoAdvance ?? false,
      onSaveMacros: async (saved: number[]) => { saves.push(saved) },
      onClose: () => { closes += 1 },
      onUnlock: () => { unlocks += 1 },
    }))
    const result = render(element())
    await act(async () => {})

    const root = () => result.getByTestId('macro-modal')
    const list = () => result.getByTestId('macro-action-list')
    const rows = (): HTMLElement[] => Array.from(list().children) as HTMLElement[]
    const picker = () => within(root()).getByTestId('tabbed-keycodes-root')
    const click = (el: Element): void => { fireEvent.click(el) }

    async function step([name, ...args]: Step): Promise<void> {
      if (name === 'add') {
        fireEvent.change(result.getByTestId('macro-add-action'), { target: { value: args[0] } })
      } else if (name === 'pick') {
        const tile = Array.from(picker().querySelectorAll('button')).find((el) => el.textContent === args[0])
        if (!tile) throw new Error(`${spec.name}: no tile ${args[0]}`)
        click(tile)
      } else if (name === 'slot') {
        click(result.getByTestId('macro-add-keycode'))
      } else if (name === 'field') {
        click(within(rows()[Number(args[0])]).getAllByTestId('keycode-field')[Number(args[1])])
      } else if (name === 'deleteKey') {
        click(within(list()).getAllByTestId('keycode-delete')[Number(args[0])])
      } else if (name === 'deleteAction') {
        click(within(rows()[Number(args[0])]).getByLabelText(i18n.t('common.delete')))
      } else if (name === 'commit' || name === 'save') {
        const button = result.getByTestId('macro-save') as HTMLButtonElement
        if (!button.disabled) click(button)
      } else if (name === 'closeEdit') {
        click(result.getByTestId('macro-close-edit'))
      } else if (name === 'editRevert') {
        const button = result.getByTestId('macro-edit-revert') as HTMLButtonElement
        if (!button.disabled) click(button)
      } else if (name === 'clear' || name === 'revert') {
        click(result.getByTestId(`macro-${name}`))
      } else if (name === 'text') {
        fireEvent.change(rows()[Number(args[0])].querySelector('input[type=text]')!, { target: { value: args[1] } })
      } else if (name === 'delay') {
        fireEvent.change(rows()[Number(args[0])].querySelector('input[type=number]')!, { target: { value: args[1] } })
      } else if (name === 'textEditor') {
        click(result.getByTestId('macro-text-editor-btn'))
        await act(async () => {})
        fireEvent.change(result.getByTestId('macro-text-editor-textarea'), { target: { value: args[0] } })
        click(result.getByTestId('macro-text-editor-apply'))
      } else if (name === 'unlock') {
        unlocked = true
        result.rerender(element())
      } else {
        throw new Error(name)
      }
      await act(async () => {})
    }

    function read(): Record<string, unknown> {
      const button = result.queryByTestId('macro-save') as HTMLButtonElement | null
      const editing = result.queryByTestId('macro-close-edit') !== null
      const revert = result.queryByTestId('macro-edit-revert') as HTMLButtonElement | null
      const confirming = (id: string, key: string): boolean =>
        result.queryByTestId(id)?.textContent === i18n.t(key)
      return {
        memory: result.queryByTestId('macro-memory')?.textContent ?? null,
        saveDisabled: button ? button.disabled : null,
        editing,
        editRevert: revert ? { disabled: revert.disabled } : null,
        clear: confirming('macro-clear', 'common.confirmClear'),
        revert: confirming('macro-revert', 'common.confirmRevert'),
        rows: rows().map((row) => ({
          fields: within(row).queryAllByTestId('keycode-field').length,
          selected: within(row).queryAllByTestId('keycode-field').findIndex((f) => f.getAttribute('aria-pressed') === 'true'),
          input: row.querySelector('input')?.value ?? null,
        })),
        saves: saves.splice(0),
        closes,
        unlocks,
      }
    }

    const steps: unknown[] = [{ step: null, ...read() }]
    for (const [name, ...args] of spec.steps) {
      await step([name, ...args])
      steps.push({ step: [name, ...args], ...read() })
    }
    cleanup()
    return {
      name: spec.name, protocol: spec.protocol, macros: spec.macros, index: spec.index,
      unlocked: spec.unlocked ?? true, autoAdvance: spec.autoAdvance ?? false, steps,
    }
  }

  const cases: unknown[] = []
  for (const spec of CASES) cases.push(await record(spec))

  // The recorder, with a clock the script moves.
  context(6)
  let now = 0
  const realNow = Date.now
  Date.now = () => now
  const recordings: unknown[] = []
  for (const spec of RECORDINGS) {
    let actions: unknown = null
    const result = render(createElement(MacroRecorder, { onRecordComplete: (done) => { actions = done } }))
    const button = () => result.container.querySelector('button')!
    act(() => { fireEvent.click(button()) })
    for (const [kind, key, wait] of spec.events) {
      now += wait
      act(() => {
        if (kind === 'down') fireEvent.keyDown(document.body, { key })
        else fireEvent.keyUp(document.body, { key })
      })
    }
    act(() => { fireEvent.click(button()) })
    cleanup()
    recordings.push({ name: spec.name, events: spec.events, actions: JSON.parse(M.macroActionsToJson(actions as never)) })
  }
  Date.now = realNow

  writeFileSync(join(FIXTURES, 'editors-macros.json'), `${JSON.stringify({ cases, recordings })}\n`)
}

await main()
