// SPDX-License-Identifier: GPL-2.0-or-later
// Records the goldens of the pipette-ui keycode pickers: what the picker, the
// key popover and their helpers show and report, rendered in jsdom from the
// renderer's components, and the display keyboard data the crate embeds
// (src/picker/display-keyboards.json).
// Run from the repository root:
//   npx tsx scripts/port-goldens/pipette-ui-picker.ts

import { execFileSync } from 'node:child_process'
import { writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import * as React from 'react'
import { createElement, type ReactElement } from 'react'
// @ts-expect-error jsdom ships no type declarations.
import { JSDOM } from 'jsdom'

// The renderer's .tsx files are compiled for the classic JSX runtime here.
Object.assign(globalThis, { React })

const SCRIPT = fileURLToPath(import.meta.url)
const ROOT = resolve(SCRIPT, '../../..')
const CRATE = join(ROOT, 'src-tauri/crates/pipette-ui')
const FIXTURES = join(CRATE, 'tests/fixtures')

function write(path: string, data: unknown): void {
  writeFileSync(path, `${JSON.stringify(data)}\n`)
}

// ---------- A browser ----------

/** The width the observed elements report. */
let paneWidth = 1222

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
    constructor(private readonly callback: (entries: unknown[]) => void) {}
    observe(): void { this.callback([{ contentRect: { width: paneWidth } }]) }
    disconnect(): void {}
    unobserve(): void {}
  }
  Object.assign(globalThis, { ResizeObserver: Observer, IS_REACT_ACT_ENVIRONMENT: true })
  Object.assign(dom.window as object, {
    ResizeObserver: Observer,
    vialAPI: { appConfigGetAll: async () => ({}), appConfigSet: async () => {} },
  })
}

// ---------- Keyboards ----------

interface ContextSpec {
  vialProtocol: number
  layers: number
  macroCount: number
  tapDanceCount: number
  customKeycodes: { name?: string; title?: string; shortName?: string }[] | null
  midi: string
  supportedFeatures: string[]
}

const ALL_FEATURES = ['caps_word', 'layer_lock', 'persistent_default_layer', 'repeat_key']
const CUSTOM = [{ name: 'CUSTOM_1', title: 'Custom One', shortName: 'C1' }, {}, { shortName: 'S' }]

function board(vialProtocol: number, rest: Partial<ContextSpec> = {}): ContextSpec {
  return {
    vialProtocol, layers: 4, macroCount: 16, tapDanceCount: 32, customKeycodes: null, midi: '',
    supportedFeatures: ALL_FEATURES, ...rest,
  }
}

const CONTEXTS: Record<string, ContextSpec> = {
  v6: board(6),
  v5: board(5),
  big6: board(6, { layers: 16, macroCount: 40, tapDanceCount: 40, midi: 'advanced' }),
  custom5: board(5, {
    layers: 2, macroCount: 0, tapDanceCount: 0, customKeycodes: CUSTOM, midi: 'basic', supportedFeatures: ['caps_word'],
  }),
}

const LABELS = {
  map: {
    KC_Q: '"', KC_8: '(\n8', KC_GRAVE: 'KC_LALT', KC_A: 'あ', KC_1: 'KC_9', KC_NONUS_HASH: ']\n}', KC_SPACE: 'Spc',
    KC_F1: 'Help', KC_SCOLON: '+\n;', MO1: 'x',
  } as Record<string, string>,
  composite: { 'LALT(KC_L)': 'Cmd L', 'LSFT(KC_1)': '!!' } as Record<string, string>,
}
const remapLabel = (qmkId: string): string => LABELS.composite[qmkId] ?? LABELS.map[qmkId] ?? qmkId

// ---------- Recording one keyboard ----------

async function recordContext(name: string): Promise<unknown> {
  installDom()
  const K = await import('../../src/shared/keycodes/keycodes')
  const spec = CONTEXTS[name]
  K.setProtocol(spec.vialProtocol)
  K.recreateKeyboardKeycodes({ ...spec, supportedFeatures: new Set(spec.supportedFeatures) } as never)

  const { render, fireEvent, cleanup, act, renderHook } = await import('@testing-library/react')
  await import('../../src/renderer/i18n')
  const { AppConfigProvider } = await import('../../src/renderer/hooks/useAppConfig')
  const { TabbedKeycodes } = await import('../../src/renderer/components/keycodes/TabbedKeycodes')
  const { KeyPopover } = await import('../../src/renderer/components/keycodes/KeyPopover')
  const { PopoverTabKey } = await import('../../src/renderer/components/keycodes/PopoverTabKey')
  const { PopoverTabCode } = await import('../../src/renderer/components/keycodes/PopoverTabCode')
  const { MacroTileGrid, TdTileGrid, ComboTileGrid, KeyOverrideTileGrid, AltRepeatKeyTileGrid } =
    await import('../../src/renderer/components/keycodes/TileGrids')
  const { buildHoverContent } = await import('../../src/renderer/components/keycodes/hover-entry-content')
  const { resolveHoverEntry } = await import('../../src/renderer/components/keycodes/hover-entry')
  const { useMaskedKeycodeSelection } = await import('../../src/renderer/hooks/useMaskedKeycodeSelection')
  const i18n = (await import('i18next')).default

  const wrap = (element: ReactElement): ReactElement => createElement(AppConfigProvider, null, element)

  // ---------- Tiles ----------

  const lines = (el: Element): string => Array.from(el.children).map((c) => c.textContent ?? '').join('\n')
  const isRemap = (el: Element): boolean => el.classList.contains('text-key-label-remap')

  function readTile(el: Element): unknown {
    if (el.tagName === 'BUTTON') return { label: lines(el), remap: isRemap(el) }
    const buttons = el.querySelectorAll(':scope > button')
    if (buttons.length === 2) {
      return {
        shifted: buttons[0].textContent, base: buttons[1].textContent,
        shiftedRemap: isRemap(buttons[0]), baseRemap: isRemap(buttons[1]),
      }
    }
    if (el.children.length === 1) return readTile(el.children[0])
    throw new Error(`not a tile: ${el.outerHTML.slice(0, 200)}`)
  }

  const readGrid = (el: Element): unknown[] => Array.from(el.children).map(readTile)

  function readGroup(el: Element): unknown {
    const heading = el.querySelector(':scope > h4')?.textContent
    const body = el.children[1]
    const sections = body.classList.contains('space-y-1')
      ? Array.from(body.children).map((s) => readGrid(s.children[0]))
      : [readGrid(body)]
    return { heading, sections }
  }

  const readRows = (rows: Element[]): unknown[] => rows.map((row) => Array.from(row.children).map(readGroup))

  function readCell(el: HTMLElement): unknown {
    const [row, rowSpan] = el.style.gridRow.split(' / span ').map(Number)
    const [col, colSpan] = el.style.gridColumn.split(' / span ').map(Number)
    let body = el.children[0] as HTMLElement
    let clip: string | null = null
    if (body.style.clipPath) {
      clip = body.style.clipPath
      body = body.children[0] as HTMLElement
    }
    const blank = body.tagName === 'DIV' && body.classList.contains('bg-surface-dim')
    return { row, rowSpan, col, colSpan, clip, tile: blank ? null : readTile(body) }
  }

  function readTab(pane: Element): unknown {
    const out: { keyboard: unknown[] | null; rows: unknown[]; flat: unknown[] } = { keyboard: null, rows: [], flat: [] }
    const keyboard = pane.querySelector('.inline-grid.gap-1[style*="grid-template-columns"]')
    if (keyboard) {
      out.keyboard = Array.from(keyboard.children).map((c) => readCell(c as HTMLElement))
      const rest = keyboard.parentElement!.querySelector(':scope > .mt-1')
      if (rest) out.rows = readRows(Array.from(rest.children))
      return out
    }
    const children = Array.from(pane.children)
    // The keyboard view without a layout wraps its flat grid.
    const only = children.length === 1 && !children[0].classList.contains('flex') ? children[0] : null
    for (const child of only ? Array.from(only.children) : children) {
      if (child.classList.contains('flex-wrap')) out.flat = readGrid(child)
      else out.rows.push(...readRows([child]))
    }
    return out
  }

  // ---------- The picker ----------

  interface Options {
    view: string; split: string; maskOnly: boolean; lmMode: boolean; labels: boolean; width: number; order: boolean
  }

  function recordPicker(options: Options): unknown {
    paneWidth = options.width
    const seen: { numbers: number[] | null; indices: number[] } = { numbers: null, indices: [] }
    const result = render(wrap(createElement(TabbedKeycodes, {
      basicViewType: options.view as never,
      splitKeyMode: options.split as never,
      maskOnly: options.maskOnly,
      lmMode: options.lmMode,
      remapLabel: options.labels ? remapLabel : undefined,
      pickerMultiSelectEnabled: true,
      onKeycodeMultiSelect: (index: number, _code: number, _event: unknown, numbers: number[]) => {
        seen.indices.push(index)
        seen.numbers = numbers
      },
    })))
    const root = result.container.querySelector('[data-testid="tabbed-keycodes-root"]')!
    const tabButtons = (): HTMLElement[] => Array.from(root.querySelectorAll<HTMLElement>('[data-keycode-tab]'))
    const tabs = tabButtons().map((b) => ({ id: b.dataset.keycodeTab!, name: b.textContent }))
    const grid = root.querySelector('.grid.grid-rows-1')!
    const contents = tabs.map((tab, i) => {
      const pane = grid.children[i]
      const content = readTab(pane) as Record<string, unknown>
      if (options.order) {
        act(() => { fireEvent.click(tabButtons()[i]) })
        seen.indices = []
        seen.numbers = null
        for (const button of Array.from(grid.children[i].querySelectorAll('button'))) fireEvent.click(button)
        content.order = { numbers: seen.numbers, indices: seen.indices }
      }
      return shared({ id: tab.id, ...content })
    })
    cleanup()
    return { options, tabs, contents }
  }

  // Equal tabs are recorded once and referred to by their place.
  const tabTable: string[] = []
  const shared = (value: unknown): number => {
    const text = JSON.stringify(value)
    const at = tabTable.indexOf(text)
    return at >= 0 ? at : tabTable.push(text) - 1
  }

  const base: Options = {
    view: 'ansi', split: 'split', maskOnly: false, lmMode: false, labels: false, width: 1222, order: true,
  }
  const variants: Partial<Options>[] = []
  for (const view of ['list', 'ansi', 'iso', 'jis']) {
    for (const split of ['split', 'flat']) variants.push({ view, split })
  }
  variants.push({ maskOnly: true }, { maskOnly: true, view: 'list' }, { lmMode: true, maskOnly: false })
  variants.push({ labels: true }, { labels: true, view: 'list', split: 'flat' }, { labels: true, view: 'jis' })
  for (const view of ['ansi', 'iso']) {
    for (const width of [800, 700, 500]) variants.push({ view, width, order: false })
  }
  const pickers = variants
    .filter((v) => name === 'v6' || (name === 'v5' && !v.labels) || (!v.labels && !v.width && !v.maskOnly && !v.lmMode && (v.view === 'ansi' || v.view === 'list')))
    .map((v) => recordPicker({ ...base, ...v }))

  // ---------- The search ----------

  const code = (qmkId: string): number => K.deserialize(qmkId)
  const queries = [
    'a', 'A', '1', 'esc', ' escape ', '(', '8', 'mo', 'layer', 'f1', 'shift', 'user', 'm0', 'td', 'rgb', 'kc_', '_', 'ctl',
    'help', 'spc', 'あ', 'cmd', 'midi', 'c1', 'custom', 'enter', 'zzz', ' ', '', 'lt 1', 'one shot',
  ]
  const lm = code('LM0(MOD_LSFT)')
  const searchCases: Record<string, unknown>[] = []
  const scopes: Record<string, unknown>[] = [
    { currentKeycode: code('KC_A') },
    { currentKeycode: code('KC_A'), labels: true },
    { currentKeycode: code('LSFT(KC_B)'), maskOnly: true },
    { currentKeycode: code('LSFT(KC_B)'), modMask: 2 },
    { currentKeycode: code('LT1(KC_ESCAPE)'), basicKeyOnly: true },
    { currentKeycode: lm, maskOnly: true },
  ]
  for (const scope of scopes) {
    const { labels, ...props } = scope
    const result = render(createElement(PopoverTabKey, {
      ...(props as { currentKeycode: number }),
      remapLabel: labels ? remapLabel : undefined,
      onKeycodeSelect: () => {},
    }))
    const input = result.getByTestId('popover-search-input') as HTMLInputElement
    const read = (): unknown[] => Array.from(result.container.querySelectorAll('[data-testid^="popover-result-"]')).map((row) => ({
      id: (row as HTMLElement).dataset.testid!.slice('popover-result-'.length),
      label: row.children[0].textContent,
      remap: row.children[0].classList.contains('text-key-label-remap'),
      detail: row.children[1].textContent,
    }))
    searchCases.push({ scope, queries: (name === 'v6' || name === 'custom5' ? queries : queries.slice(0, 8)).map((q) => {
      fireEvent.change(input, { target: { value: q } })
      return { query: q, results: read() }
    }) })
    cleanup()
  }

  // ---------- The first search text ----------

  const startCodes = [
    'KC_NO', 'KC_TRNS', 'KC_A', 'KC_ESCAPE', 'KC_KP_SLASH', 'KC_EXLM', 'LSFT(KC_A)', 'RCTL(KC_NO)', 'LCTL_T(KC_B)', 'LT0(KC_A)',
    'LT1(KC_SPACE)', 'SH_T(KC_ESCAPE)', 'LM0(MOD_LSFT)', 'LM1(MOD_LCTL|MOD_LALT)', 'MO(1)', 'TD(1)', 'M0', 'QK_BOOT', 'USER00',
    'RGB_TOG', 'MAGIC_SWAP_GRAVE_ESC', 'OSM(MOD_LSFT)', '0x1234', '0x0f00', 'LM0(0x0)',
  ].map(code)
  const queryCases: unknown[] = []
  for (const currentKeycode of startCodes) {
    for (const flags of [{}, { maskOnly: true }, { modMask: 1 }, { basicKeyOnly: true }, { emptyInitial: true }]) {
      const result = render(createElement(PopoverTabKey, { currentKeycode, ...flags, onKeycodeSelect: () => {} }))
      const input = result.getByTestId('popover-search-input') as HTMLInputElement
      queryCases.push({ code: currentKeycode, ...flags, query: input.value })
      cleanup()
    }
  }

  // ---------- The popover's wrapper modes ----------

  type Call = [string, ...unknown[]]
  function recordFlow(start: number, settings: Record<string, unknown>, steps: unknown[][]): unknown {
    const calls: Call[] = []
    let current = start
    let layer = 0
    const layerCodes = [start, code('LT1(KC_B)'), code('KC_C')]
    const blocked = { on: false }
    const props = () => ({
      anchorRect: new DOMRect(100, 100, 40, 40),
      currentKeycode: current,
      layers: 4,
      currentLayer: settings.sidebar ? layer : undefined,
      onLayerChange: settings.sidebar ? (next: number) => { layer = next; current = layerCodes[next] ?? 0 } : undefined,
      maskOnly: settings.maskOnly as boolean,
      quickSelect: settings.quickSelect as boolean,
      closeOnSelect: settings.closeOnSelect as boolean,
      writesBlocked: () => blocked.on,
      onModMaskChange: settings.takesModMask ? (mask: number) => { calls.push(['modMask', mask]) } : undefined,
      onKeycodeSelect: (kc: { qmkId: string }) => { calls.push(['select', kc.qmkId]) },
      onRawKeycodeSelect: (next: number, advance: boolean) => { calls.push(['raw', next, advance]); current = next },
      onClose: () => { calls.push(['close']) },
      onConfirm: settings.confirm ? () => { calls.push(['confirm']) } : undefined,
    })
    const result = render(createElement(KeyPopover, props()))
    const state = (): unknown => {
      const root = result.getByTestId('key-popover')
      const active = (el: Element): boolean => el.classList.contains('bg-accent')
      const mode = ['mod-mask', 'mod-tap', 'lt', 'sh-t', 'lm'].find((m) => {
        const button = root.querySelector(`[data-testid="popover-mode-${m}"]`)
        return button !== null && active(button)
      }) ?? null
      const mods = Array.from(root.querySelectorAll('[aria-pressed="true"]')).map((b) => (b as HTMLElement).dataset.testid!.slice(4))
      const disabled = Array.from(root.querySelectorAll('button:disabled')).map((b) => (b as HTMLElement).dataset.testid!.slice(4))
      const layerButton = Array.from(root.querySelectorAll('[data-testid^="layer-btn-"]')).find(active)
      const input = root.querySelector<HTMLInputElement>('[data-testid="popover-search-input"]')
      return {
        mode, mods, disabled,
        layer: layerButton ? Number(layerButton.textContent) : null,
        query: input?.value ?? null,
        results: Array.from(root.querySelectorAll('[data-testid^="popover-result-"]')).length,
        hint: root.querySelector('[data-testid="popover-close-hint"]') !== null,
        modeButtons: root.querySelector('[data-testid="popover-mode-lt"]') !== null,
        current,
      }
    }
    const rerender = (): void => { result.rerender(createElement(KeyPopover, props())) }
    const out = [{ step: null as unknown[] | null, calls: [] as Call[], state: state() }]
    for (const step of steps) {
      calls.length = 0
      const [kind, arg] = step as [string, string | number]
      const click = (testId: string): boolean => {
        const el = result.queryByTestId(testId) as HTMLButtonElement | null
        if (!el) return false
        act(() => { fireEvent.click(el) })
        return true
      }
      if (kind === 'mode') click(`popover-mode-${arg}`)
      else if (kind === 'mod') click(`mod-${arg}`)
      else if (kind === 'layer') click(`layer-btn-${arg}`)
      else if (kind === 'side') click(`popover-layer-${arg}`)
      else if (kind === 'hint') click('popover-close-hint')
      else if (kind === 'block') blocked.on = Boolean(arg)
      else if (kind === 'query') {
        const input = result.queryByTestId('popover-search-input')
        if (input) act(() => { fireEvent.change(input, { target: { value: arg } }) })
      } else if (kind === 'pick') click(`popover-result-${arg}`)
      else if (kind === 'enter') act(() => { fireEvent.keyDown(window, { key: 'Enter' }) })
      rerender()
      out.push({ step, calls: [...calls], state: state() })
    }
    cleanup()
    return { start, settings, steps: out }
  }

  const tourSteps: unknown[][] = [
    ['mode', 'lt'], ['layer', 2], ['query', 'b'], ['pick', 'KC_B'], ['enter'], ['mode', 'sh-t'], ['query', 'c'], ['pick', 'KC_C'],
    ['mode', 'mod-tap'], ['mod', 'LSft'], ['mod', 'LCtl'], ['mod', 'RGui'], ['query', 'd'], ['pick', 'KC_D'], ['mode', 'mod-mask'],
    ['mod', 'LSft'], ['mod', 'LCtl'], ['mod', 'RAlt'], ['mod', 'RCtl'], ['mode', 'lm'], ['layer', 3], ['mod', 'LAlt'], ['mode', 'lm'],
    ['query', 'e'], ['pick', 'KC_E'], ['mode', 'lt'], ['mode', 'lt'], ['enter'],
  ]
  const bufferedSteps: unknown[][] = [
    ['query', 'b'], ['pick', 'KC_B'], ['hint'], ['mode', 'lt'], ['layer', 1], ['query', 'f'], ['pick', 'KC_F'], ['enter'], ['enter'],
  ]
  const blockedSteps: unknown[][] = [
    ['block', 1], ['mode', 'lt'], ['query', 'b'], ['pick', 'KC_B'], ['block', 0], ['mode', 'lt'], ['block', 1], ['layer', 2],
    ['mode', 'mod-tap'], ['mod', 'LSft'],
  ]
  const sideSteps: unknown[][] = [['mode', 'mod-tap'], ['side', 1], ['side', 2], ['query', 'x'], ['side', 0]]
  const starts = ['KC_A', 'LT2(KC_B)', 'SH_T(KC_ESCAPE)', 'LM2(MOD_LSFT)', 'LCTL_T(KC_B)', 'RSFT(KC_C)', 'KC_NO', 'MO(1)'].map(code)
  const defaults = { quickSelect: true, closeOnSelect: true, sidebar: false, maskOnly: false, takesModMask: false, confirm: false }
  const flows: unknown[] = []
  if (name === 'v6' || name === 'v5') {
    for (const start of starts) flows.push(recordFlow(start, defaults, tourSteps))
    flows.push(recordFlow(code('KC_A'), { ...defaults, quickSelect: false, confirm: true }, bufferedSteps))
    flows.push(recordFlow(code('KC_A'), { ...defaults, closeOnSelect: false }, bufferedSteps))
    flows.push(recordFlow(code('KC_A'), { ...defaults, quickSelect: false, closeOnSelect: false }, bufferedSteps))
    flows.push(recordFlow(code('KC_A'), defaults, blockedSteps))
    flows.push(recordFlow(code('LSFT(KC_A)'), { ...defaults, takesModMask: true }, [['mod', 'LCtl'], ['mode', 'mod-mask']]))
    flows.push(recordFlow(code('LSFT(KC_A)'), { ...defaults, maskOnly: true }, [['query', 'b'], ['pick', 'KC_B']]))
    flows.push(recordFlow(code('KC_A'), { ...defaults, sidebar: true, quickSelect: false }, sideSteps))
  }

  // ---------- The Code tab ----------

  const codeCases: unknown[] = []
  const inputs = ['', '0', '4', '05', 'ff', 'FF', '100', '29', '1f', '20', 'ffff', '2029', '5700', 'zz', ' 6 ', '12345', '-1', '0x1', '00e8', 'f000']
  for (const current of ['KC_A', 'LSFT(KC_A)', 'LM1(MOD_LSFT)', 'LT1(KC_A)', '0xf123', 'KC_NO'].map(code)) {
    for (const maskOnly of [false, true]) {
      for (const limited of [false, true]) {
        const applied: number[] = []
        const result = render(createElement(PopoverTabCode, {
          currentKeycode: current, maskOnly,
          isRawCodeAllowed: limited ? (value: number) => value < 0x100 : undefined,
          onRawKeycodeSelect: (value: number) => { applied.push(value) },
        }))
        const input = result.getByTestId('popover-hex-input') as HTMLInputElement
        const read = (): unknown => {
          const apply = result.getByTestId('popover-code-apply') as HTMLButtonElement
          applied.length = 0
          fireEvent.click(apply)
          const texts = Array.from(result.container.querySelectorAll('.text-xs')).map((e) => e.textContent)
          return { texts, canApply: !apply.disabled, applied: applied[0] ?? null }
        }
        const initial = input.value
        const tried = inputs.map((text) => {
          fireEvent.change(input, { target: { value: text } })
          return { text, ...(read() as object) }
        })
        codeCases.push({ current, maskOnly, limited, initial, tried })
        cleanup()
      }
    }
  }

  // ---------- Masked fields ----------

  const masked: unknown[] = []
  const picks = ['KC_A', 'LSFT(kc)', 'LCTL_T(kc)', 'LT1(kc)', 'LM2(kc)', 'MOD_LCTL', 'KC_B', 'KC_EXLM', 'MO(2)', 'QK_BOOT']
  let seed = 11
  const next = (n: number): number => { seed = (seed * 48271) % 2147483647; return seed % n }
  for (let run = 0; run < 60; run++) {
    const quickSelect = run % 2 === 0
    const initialValue = [undefined, 0, code('KC_C'), code('LSFT(KC_C)'), code('LT1(KC_A)'), code('LM1(MOD_LSFT)')][next(6)]
    const updates: number[] = []
    let commits = 0
    const hook = renderHook(() => useMaskedKeycodeSelection({
      onUpdate: (value) => { updates.push(value) }, onCommit: () => { commits++ }, resetKey: 'field', initialValue, quickSelect,
    }))
    const steps: unknown[] = []
    for (let i = 0; i < 6; i++) {
      const pick = picks[next(picks.length)]
      const double = !quickSelect && next(3) === 0
      const kc = K.findKeycode(pick) ?? K.getAvailableLMMods().find((k) => k.qmkId === pick)
      if (!kc) continue
      updates.length = 0
      commits = 0
      act(() => { (double ? hook.result.current.pickerDoubleClick! : hook.result.current.pickerSelect)(kc) })
      steps.push({
        pick, double, update: updates[0] ?? null, commit: commits > 0,
        maskOnly: hook.result.current.maskOnly, lmMode: hook.result.current.lmMode, part: hook.result.current.editingPart,
      })
    }
    masked.push({ quickSelect, initialValue: initialValue ?? null, steps })
    hook.unmount()
  }

  // ---------- Entries ----------

  const some = ['KC_NO', 'KC_A', 'KC_ENTER', 'LSFT(KC_1)', 'MO(1)', 'LT1(KC_B)', 'TD(0)', 'M0', 'QK_BOOT'].map(code)
  const pickCode = (): number => (next(3) === 0 ? 0 : some[next(some.length)])
  const macroAction = (): unknown => [
    { type: 'text', text: ['Hello', 'a b\nc', 'x'.repeat(60), ''][next(4)] },
    { type: 'tap', keycodes: [some[1 + next(4)], some[1 + next(4)]] },
    { type: 'down', keycodes: [some[2]] },
    { type: 'up', keycodes: [] },
    { type: 'delay', delay: [0, 5, 100, 64000, 1.5][next(5)] },
  ][next(5)]
  const many = <T>(n: number, make: (i: number) => T): T[] => Array.from({ length: n }, (_, i) => make(i))
  const entries = {
    macro: many(14, (i) => many(i === 0 ? 0 : next(10), macroAction)),
    tapDance: many(14, (i) => i % 4 === 0
      ? { onTap: 0, onHold: 0, onDoubleTap: 0, onTapHold: 0, tappingTerm: 200 }
      : { onTap: pickCode(), onHold: pickCode(), onDoubleTap: pickCode(), onTapHold: pickCode(), tappingTerm: next(500) }),
    combo: many(14, (i) => ({ key1: i % 3 === 0 ? 0 : pickCode(), key2: i % 3 === 0 ? 0 : pickCode(), key3: pickCode(), key4: pickCode(), output: pickCode() })),
    keyOverride: many(14, (i) => ({
      enabled: i % 3 === 1, triggerKey: i % 4 === 0 ? 0 : pickCode(), replacementKey: i % 4 === 0 ? 0 : pickCode(),
      layers: next(65536), triggerMods: next(256), negativeMods: next(256), suppressedMods: i % 2 ? 0 : next(256), options: next(64),
    })),
    altRepeatKey: many(14, (i) => ({
      enabled: i % 3 === 1, lastKey: i % 4 === 0 ? 0 : pickCode(), altKey: i % 4 === 0 ? 0 : pickCode(), allowedMods: next(256), options: next(8),
    })),
  }
  const grids: Record<string, ReactElement> = {
    macro: createElement(MacroTileGrid, { macros: entries.macro as never, onSelect: () => {} }),
    tapDance: createElement(TdTileGrid, { entries: entries.tapDance as never, onSelect: () => {} }),
    combo: createElement(ComboTileGrid, { entries: entries.combo as never, onOpen: () => {} }),
    keyOverride: createElement(KeyOverrideTileGrid, { entries: entries.keyOverride as never, onOpen: () => {} }),
    altRepeatKey: createElement(AltRepeatKeyTileGrid, { entries: entries.altRepeatKey as never, onOpen: () => {} }),
  }
  const tiles: unknown[] = []
  for (const [kind, element] of Object.entries(grids)) {
    for (const width of kind === 'macro' ? [1222, 900, 700, 500, 300] : [1222]) {
      paneWidth = width
      const result = render(element)
      const buttons = Array.from(result.container.querySelectorAll('button'))
      tiles.push({
        kind, width,
        tiles: buttons.map((button) => {
          const content = button.children[1]
          const spans = Array.from(content.children).map((c) => c.textContent ?? '')
          const configured = button.dataset.configured === 'true'
          const moreSpan = content.querySelector(':scope > .col-span-2')
          if (moreSpan) spans.pop()
          return {
            name: button.children[0].textContent,
            configured,
            enabled: !button.className.includes('border-accent/50'),
            lines: configured ? spans.reduce<string[][]>((acc, text, i) => { if (i % 2 === 0) acc.push([text]); else acc[acc.length - 1].push(text); return acc }, []) : [],
            more: moreSpan ? moreSpan.textContent : null,
          }
        }),
      })
      cleanup()
    }
  }
  const hover: unknown[] = []
  for (const kind of ['macro', 'tapDance', 'combo', 'keyOverride', 'altRepeatKey'] as const) {
    for (let i = 0; i <= 14; i++) {
      const entry = resolveHoverEntry(entries as never, kind, i)
      hover.push({ kind, index: i, content: entry ? buildHoverContent(entry, i, i18n.t) : null })
    }
  }

  return {
    keyboard: spec,
    labels: LABELS,
    pickers,
    tabContents: tabTable.map((text) => JSON.parse(text) as unknown),
    search: searchCases,
    initialQueries: queryCases,
    flows,
    codes: codeCases,
    masked,
    entries,
    tiles,
    hover,
  }
}

// ---------- Pure helpers ----------

async function recordPure(): Promise<void> {
  installDom()
  const layouts = await import('../../src/renderer/components/keycodes/display-keyboard-defs')
  write(join(CRATE, 'src/picker/display-keyboards.json'), {
    ansi: layouts.ANSI_LAYOUTS, iso: layouts.ISO_LAYOUTS, jis: layouts.JIS_LAYOUTS,
  })
  const placement = await import('../../src/renderer/components/keycodes/entry-bubble-placement')
  const bubble = await import('../../src/renderer/components/keycodes/EntryHoverBubble')
  const order = await import('../../src/renderer/components/keycodes/keycode-tab-order')

  let seed = 5
  const next = (n: number): number => { seed = (seed * 48271) % 2147483647; return seed % n }
  const rect = (x: number, y: number, width: number, height: number): DOMRect =>
    ({ x, y, left: x, top: y, width, height, right: x + width, bottom: y + height }) as DOMRect

  const places: unknown[] = []
  const steps: unknown[] = []
  for (let i = 0; i < 600; i++) {
    const viewport = { width: 400 + next(1200), height: 300 + next(800) }
    const anchor = rect(next(viewport.width), next(viewport.height), 20 + next(80), 20 + next(80))
    const size = { width: 40 + next(700), height: 30 + next(700) }
    places.push({
      anchor: [anchor.left, anchor.top, anchor.width, anchor.height], size: [size.width, size.height],
      viewport: [viewport.width, viewport.height],
      placed: placement.placeBesideAnchor(anchor, size, viewport, 8, 8),
    })
    // A whole layout: a list whose height shrinks with the columns.
    const rows = 1 + next(60)
    const rowHeight = 16 + next(8)
    const columnWidth = 80 + next(200)
    const table = next(2) === 0
    const chrome = 28
    let layout = bubble.INITIAL_ENTRY_BUBBLE_LAYOUT
    for (let n = 0; n < 40; n++) {
      const listHeight = Math.ceil(rows / layout.columns) * rowHeight
      const bubbleRect = rect(0, 0, columnWidth * layout.columns, Math.min(listHeight + chrome, viewport.height - 16))
      const following = bubble.stepEntryBubbleLayout(layout, {
        anchor, bubbleRect, listHeight, chrome, viewport, tableRows: table ? rows : null,
      })
      layout = following
      if (layout.stage === 'done') break
    }
    steps.push({
      anchor: [anchor.left, anchor.top, anchor.width, anchor.height], viewport: [viewport.width, viewport.height],
      rows, rowHeight, columnWidth, table, chrome, columns: layout.columns, pos: layout.pos,
    })
  }

  const ids = [...order.defaultTabOrder(), 'future', 'lm-mods']
  const subset = (): string[] => ids.filter(() => next(3) !== 0).sort(() => next(3) - 1)
  const orders: unknown[] = []
  for (let i = 0; i < 300; i++) {
    const saved = i % 7 === 0 ? undefined : [...subset(), ...(i % 5 === 0 ? ['macro', 'macro'] : [])]
    const visible = subset()
    const full = order.resolveFullOrder(saved)
    const projected = order.projectVisible(visible, full)
    const from = projected[next(projected.length + 1)] ?? 'nothing'
    const to = next(projected.length + 2) - 1
    orders.push({ saved: saved ?? null, visible, full, projected, from, to, moved: order.moveVisible(full, projected, from, to) })
  }
  write(join(FIXTURES, 'picker-pure.json'), { places, steps, orders })
}

// ---------- Run ----------

const [mode] = process.argv.slice(2)
if (mode === undefined) {
  const run = (arg: string): string =>
    execFileSync(process.execPath, [...process.execArgv, SCRIPT, arg], { encoding: 'utf8', maxBuffer: 256 * 1024 * 1024 })
  run('pure')
  for (const name of Object.keys(CONTEXTS)) {
    writeFileSync(join(FIXTURES, `picker-${name}.json`), run(name))
  }
} else if (mode === 'pure') {
  await recordPure()
} else {
  const data = await recordContext(mode)
  process.stdout.write(`${JSON.stringify(data)}\n`)
}
