// SPDX-License-Identifier: GPL-2.0-or-later
// Records the pure decisions of the pipette-session crate from the renderer's
// hooks and functions, into
// src-tauri/crates/pipette-session/tests/fixtures/session.json.
// The hooks run under jsdom with a clock moved by hand.
//
// Run: npx tsx scripts/port-goldens/pipette-session.ts

import { mkdirSync, writeFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { dirname, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import type { HistoryEntry, SingleHistoryEntry } from '../../src/renderer/components/editors/useKeymapHistory'
import type { KeymapRewriteTable } from '../../src/shared/keymap/keymap-apply'
import type { DeviceInfo } from '../../src/shared/types/protocol'
import type { LastDeviceInfo } from '../../src/shared/types/app-config'

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '../..')
const OUT = resolve(ROOT, 'src-tauri/crates/pipette-session/tests/fixtures/session.json')

// jsdom comes without type declarations.
const { JSDOM } = createRequire(import.meta.url)('jsdom') as {
  JSDOM: new (html: string) => { window: Window & typeof globalThis }
}
const dom = new JSDOM('<!doctype html><html><body></body></html>')
for (const [name, value] of Object.entries({
  window: dom.window,
  document: dom.window.document,
  HTMLInputElement: dom.window.HTMLInputElement,
  HTMLTextAreaElement: dom.window.HTMLTextAreaElement,
  IS_REACT_ACT_ENVIRONMENT: true,
})) {
  Object.defineProperty(globalThis, name, { value, configurable: true, writable: true })
}

const { act, createElement } = await import('react')
const { createRoot } = await import('react-dom/client')

/** Renders `hook` and keeps what it returned last. */
function renderHook<P, T>(hook: (props: P) => T, initial: P) {
  let value: T | undefined
  function Probe({ props }: { props: P }): null {
    value = hook(props)
    return null
  }
  const root = createRoot(document.createElement('div'))
  const rerender = (props: P): void => {
    act(() => root.render(createElement(Probe, { props })))
  }
  rerender(initial)
  return {
    get: (): T => value as T,
    rerender,
    unmount: (): void => {
      act(() => root.unmount())
    },
  }
}

/** Timers that fire only when the clock is moved on. */
function fakeTimers() {
  let now = 0
  let next = 1
  const timers = new Map<number, { at: number; run: () => void }>()
  const set = (run: () => void, ms = 0): number => {
    timers.set(next, { at: now + ms, run })
    return next++
  }
  const clear = (id: number): void => {
    timers.delete(id)
  }
  const real = { set: globalThis.setTimeout, clear: globalThis.clearTimeout }
  const install = (setter: unknown, clearer: unknown): void => {
    for (const target of [globalThis, dom.window]) {
      Object.defineProperty(target, 'setTimeout', { value: setter, configurable: true, writable: true })
      Object.defineProperty(target, 'clearTimeout', { value: clearer, configurable: true, writable: true })
    }
  }
  install(set, clear)
  return {
    now: (): number => now,
    advance(ms: number): void {
      const end = now + ms
      for (;;) {
        const due = [...timers].filter(([, t]) => t.at <= end).sort((a, b) => a[1].at - b[1].at || a[0] - b[0])[0]
        if (!due) break
        timers.delete(due[0])
        now = due[1].at
        act(() => due[1].run())
      }
      now = end
    },
    restore: (): void => install(real.set, real.clear),
  }
}

const { useKeymapHistory } = await import('../../src/renderer/components/editors/useKeymapHistory')
const { useKeymapHistoryActions } = await import('../../src/renderer/components/editors/use-keymap-history-actions')
const { sortKeysByViewMatrix } = await import('../../src/renderer/components/editors/view-matrix')
const { nextAdvanceKey } = await import('../../src/renderer/components/editors/keymap-auto-advance')
const { filterSelectableKeys } = await import('../../src/renderer/components/editors/selectable-keys')
const { parseKle } = await import('../../src/shared/kle/kle-parser')
const { useKeymapApplyPrompt } = await import('../../src/renderer/hooks/useKeymapApplyPrompt')
const { useSessionRestore } = await import('../../src/renderer/hooks/useSessionRestore')
const { useAutoLock } = await import('../../src/renderer/hooks/useAutoLock')
const { useDevicePrefsDefaults } = await import('../../src/renderer/hooks/use-device-prefs-defaults')
const { DEFAULT_APP_CONFIG, clampZoomFactor } = await import('../../src/shared/types/app-config')
const { clampMs, LAYER_HOVER_PREVIEW_DELAY_MS, LAYER_HOVER_AUTO_SWITCH_MS } = await import(
  '../../src/shared/types/pipette-settings'
)
const { isResetKeycode, resolve: keycodeOf } = await import('../../src/shared/keycodes/keycodes')

// --- history ---

type HistoryOp = { op: 'push' } | { op: 'undo' | 'redo'; tag: number } | { op: 'clear' } | { op: 'max'; max: number }

function history(max: number, ops: HistoryOp[]) {
  const hook = renderHook((limit: number) => useKeymapHistory(limit), max)
  const entries: HistoryEntry[] = []
  const tag = (entry: HistoryEntry | null): number | null => (entry ? entries.indexOf(entry) + 1 : null)
  const steps = ops.map((op) => {
    let moved: boolean | null = null
    if (op.op === 'max') hook.rerender(op.max)
    else
      act(() => {
        const api = hook.get()
        if (op.op === 'push') {
          entries.push({ kind: 'key', layer: 0, row: 0, col: 0, oldKeycode: 1, newKeycode: 2 })
          api.push(entries[entries.length - 1])
        } else if (op.op === 'clear') api.clear()
        else moved = entries[op.tag - 1] ? api[op.op](entries[op.tag - 1]) : false
      })
    return { ...op, moved, undoTop: tag(hook.get().topUndo()), redoTop: tag(hook.get().topRedo()) }
  })
  hook.unmount()
  return { max, steps }
}

const push: HistoryOp = { op: 'push' }
const undo = (n: number): HistoryOp => ({ op: 'undo', tag: n })
const redo = (n: number): HistoryOp => ({ op: 'redo', tag: n })
const histories = [
  history(10, [push, push, undo(2), undo(2), redo(2), undo(1), redo(1), push, redo(2)]),
  history(10, [push, push, push, undo(1), undo(3), redo(1), redo(3), { op: 'clear' }, undo(2), push]),
  history(0, [push, undo(1), push]),
  history(2, [push, push, push, undo(1), undo(3), undo(2), undo(1), redo(2), push, redo(3)]),
  history(3, [push, push, push, { op: 'max', max: 1 }, push, undo(4), undo(3)]),
]

// --- the history's popover keycodes and write order ---

const noop = async (): Promise<void> => {}
const actionOptions = {
  popoverState: null,
  currentLayer: 0,
  onSetKey: noop,
  onSetKeysBulk: noop,
  onSetEncoder: noop,
  getPopoverEpoch: () => 0,
  closePopoverIfEpochMatches: () => {},
  runCopy: async (run: () => Promise<void>) => {
    await run()
    return true
  },
}

function historyOf(entry: HistoryEntry | null) {
  return {
    push: () => {},
    undo: () => true,
    redo: () => true,
    topUndo: () => entry,
    topRedo: () => entry,
    canUndo: !!entry,
    canRedo: !!entry,
    peekUndo: entry,
    peekRedo: entry,
    clear: () => {},
  }
}

const keyEntry = (layer: number, col: number, oldKeycode: number, newKeycode: number): SingleHistoryEntry => ({
  kind: 'key',
  layer,
  row: 0,
  col,
  oldKeycode,
  newKeycode,
})
const encoderEntry = (idx: number, dir: 0 | 1, oldKeycode: number, newKeycode: number): SingleHistoryEntry => ({
  kind: 'encoder',
  layer: 0,
  idx,
  dir,
  oldKeycode,
  newKeycode,
})

const tops: (HistoryEntry | null)[] = [
  null,
  keyEntry(0, 0, 0, 4),
  keyEntry(1, 2, 4, 5),
  encoderEntry(0, 1, 7, 8),
  { kind: 'batch', entries: [keyEntry(0, 0, 1, 2)] },
]
const places = [
  { kind: 'key' as const, row: 0, col: 0 },
  { kind: 'key' as const, row: 0, col: 2 },
  { kind: 'encoder' as const, idx: 0, dir: 0 as const },
  { kind: 'encoder' as const, idx: 0, dir: 1 as const },
]
const popovers = tops.flatMap((top) =>
  [0, 1].flatMap((layer) =>
    places.map((place) => {
      const hook = renderHook(
        () =>
          useKeymapHistoryActions({
            ...actionOptions,
            history: historyOf(top),
            currentLayer: layer,
            popoverState: { ...place, anchorRect: new dom.window.DOMRect() } as never,
          }),
        null,
      )
      const { popoverUndoKeycode: undoCode, popoverRedoKeycode: redoCode } = hook.get()
      hook.unmount()
      return { top, layer, place, undo: undoCode ?? null, redo: redoCode ?? null }
    }),
  ),
)

const BOOT = keycodeOf('QK_BOOT')
const batchEntries: SingleHistoryEntry[][] = [
  [keyEntry(0, 0, 4, 5), keyEntry(0, 1, 5, 4)],
  [keyEntry(0, 0, 4, BOOT), encoderEntry(0, 0, 4, BOOT), encoderEntry(0, 1, 5, 6), keyEntry(0, 1, BOOT, 4)],
  [encoderEntry(0, 0, BOOT, 4), encoderEntry(0, 1, 6, BOOT), encoderEntry(1, 0, 4, 5)],
  [encoderEntry(1, 1, 4, 5), keyEntry(2, 3, 4, 6), encoderEntry(0, 0, 5, 4)],
]

async function batch(entries: SingleHistoryEntry[], isUndo: boolean) {
  const writes: { encoder: boolean; a: number; b: number; layer: number; keycode: number }[] = []
  const hook = renderHook(
    () =>
      useKeymapHistoryActions({
        ...actionOptions,
        history: historyOf({ kind: 'batch', entries }),
        onSetKeysBulk: async (keys) => {
          for (const k of keys) writes.push({ encoder: false, a: k.row, b: k.col, layer: k.layer, keycode: k.keycode })
        },
        onSetEncoder: async (layer, idx, dir, keycode) => {
          writes.push({ encoder: true, a: idx, b: dir, layer, keycode })
        },
      }),
    null,
  )
  await act(async () => {
    await (isUndo ? hook.get().handleUndo() : hook.get().handleRedo())
  })
  hook.unmount()
  return { entries, undo: isUndo, resetCodes: [BOOT].filter(isResetKeycode), writes }
}

const batches: Awaited<ReturnType<typeof batch>>[] = []
for (const entries of batchEntries) {
  for (const isUndo of [true, false]) batches.push(await batch(entries, isUndo))
}

// --- Auto Move ---

const layouts: unknown[][][] = [
  [['0,0', '0,1', '0,2'], ['1,0', '1,1']],
  [['0,0', { d: true }, '0,1', '0,2\n\n\n0,0', '0,3\n\n\n0,1', '0,0\n\n\n\n\n\n\n\n\ne']],
  [
    ['1,0\n\n\n0,0', '0,1\n\n\n1,0', '0,0\n\n\n1,1'],
    ['0,2\n\n\n0,1', '1,1'],
  ],
]
const layoutChoices: [number, number][][] = [[], [[0, 1]], [[0, 0], [1, 1]], [[1, 1]]]
const viewMatrices: (Record<string, { row: number; col: number }> | undefined)[] = [
  undefined,
  { '0,0': { row: 5, col: 0 } },
  { '1,0': { row: 0, col: 1 }, '0,1': { row: 0, col: 1 } },
  { '1,1': { row: -1, col: 3 } },
]

const walks = layouts.flatMap((kle) =>
  layoutChoices.flatMap((choices) =>
    viewMatrices.map((viewMatrix) => {
      const selectable = filterSelectableKeys(parseKle(kle).keys, new Map(choices))
      const sorted = sortKeysByViewMatrix(selectable, viewMatrix)
      const pos = (k: { row: number; col: number }): [number, number] => [k.row, k.col]
      const next = [...sorted.map(pos), [9, 9] as [number, number]].map(([row, col]) => {
        const found = nextAdvanceKey(sorted, { row, col })
        return { from: [row, col], to: found ? pos(found) : null }
      })
      return { kle, choices, viewMatrix: viewMatrix ?? null, selectable: selectable.map(pos), sorted: sorted.map(pos), next }
    }),
  ),
)

// --- the Key Label apply dialog ---

type Maps = Record<string, string>
const TABLES: Record<string, Maps> = {
  colemak: { KC_A: 'b', KC_B: 'a' },
  dvorak: { KC_C: 'd', KC_D: 'c' },
}

type PromptOp =
  | { op: 'observe'; layout: string; table: string | null; restoreSeq: number }
  | { op: 'pick'; layout: string; table: string | null }
  | { op: 'request'; editable: boolean; name: string | null }
  | { op: 'cancel' }
  | { op: 'confirm' }
  | { op: 'finish'; error: string | null }

async function prompt(start: { layout: string; table: string | null }, ops: PromptOp[]) {
  // Each table is one object, as a layout's table is until its data changes.
  const tables = new Map(Object.keys(TABLES).map((name) => [name, { name } as unknown as KeymapRewriteTable]))
  let finish: ((result: { appliedCount: number; error?: string }) => void) | null = null
  let selected: string[] = []
  let applies = 0
  const props = {
    keymapEditable: true,
    keyboardLayout: start.layout,
    activeRewriteTable: start.table ? tables.get(start.table) : undefined,
    activeLayoutName: undefined as string | undefined,
    keymapRestoreSeq: 0,
    onKeyboardLayoutChange: (layout: string) => {
      selected.push(layout)
    },
    onApplyKeymapRewrite: () =>
      new Promise<{ appliedCount: number; error?: string }>((done) => {
        applies++
        finish = done
      }),
  }
  const hook = renderHook((p: typeof props) => useKeymapApplyPrompt(p), { ...props })
  const set = (change: Partial<typeof props>): void => {
    Object.assign(props, change)
    hook.rerender({ ...props })
  }
  const steps: unknown[] = []
  for (const op of ops) {
    selected = []
    const appliesBefore = applies
    if (op.op === 'observe') {
      set({ keyboardLayout: op.layout, activeRewriteTable: op.table ? tables.get(op.table) : undefined, keymapRestoreSeq: op.restoreSeq })
    } else if (op.op === 'pick') {
      act(() => hook.get().handleKeyboardLayoutChange(op.layout))
      selected = []
      set({ keyboardLayout: op.layout, activeRewriteTable: op.table ? tables.get(op.table) : undefined })
    } else if (op.op === 'request') {
      set({ keymapEditable: op.editable, activeLayoutName: op.name ?? undefined })
      act(() => hook.get().requestApply())
    } else if (op.op === 'cancel') act(() => hook.get().handleApplyCancel())
    else if (op.op === 'confirm') act(() => hook.get().handleApplyConfirm())
    else {
      await act(async () => {
        finish?.({ appliedCount: 1, ...(op.error ? { error: op.error } : {}) })
      })
    }
    const state = hook.get()
    steps.push({
      ...op,
      pending: state.pendingApply,
      error: state.applyError,
      applying: state.isApplying,
      started: applies > appliesBefore,
      selectQwerty: selected.includes('qwerty'),
    })
  }
  hook.unmount()
  return { ...start, steps }
}

const request: PromptOp = { op: 'request', editable: true, name: 'Colemak' }
const confirm: PromptOp = { op: 'confirm' }
const done: PromptOp = { op: 'finish', error: null }
const half: PromptOp = { op: 'finish', error: 'half' }
const observe = (layout: string, table: string | null, restoreSeq = 0): PromptOp => ({
  op: 'observe',
  layout,
  table,
  restoreSeq,
})
const colemak = { layout: 'colemak', table: 'colemak' }
const prompts = [
  await prompt(colemak, [request, confirm, confirm, { op: 'cancel' }, done]),
  await prompt(colemak, [request, confirm, half, { op: 'pick', ...colemak }, request, { op: 'cancel' }, confirm]),
  await prompt(colemak, [{ op: 'request', editable: true, name: null }]),
  await prompt(colemak, [{ op: 'request', editable: false, name: 'Colemak' }]),
  await prompt({ layout: 'qwerty', table: 'colemak' }, [request]),
  await prompt({ layout: 'colemak', table: null }, [request]),
]
for (const change of [
  observe('dvorak', 'dvorak'),
  observe('colemak', null),
  observe('colemak', 'dvorak'),
  observe('colemak', 'colemak', 1),
  { op: 'pick', ...colemak } as PromptOp,
]) {
  prompts.push(await prompt(colemak, [request, change, confirm]))
  prompts.push(await prompt(colemak, [request, confirm, change, done]))
  prompts.push(await prompt(colemak, [request, confirm, change, half]))
}

// --- restoring the last keyboard ---

const device = (vendorId: number, serialNumber: string): DeviceInfo => ({
  vendorId,
  productId: 2,
  productName: 'K',
  serialNumber,
  type: 'vial',
})

interface RestoreCase {
  enabled: boolean
  last: LastDeviceInfo | null
  /** The device lists and when each arrives; `open` is a device the user
   *  connects, `connecting` one being opened. */
  lists: { at: number; devices: DeviceInfo[]; open?: boolean; connecting?: boolean }[]
}

function restore(input: RestoreCase) {
  const timers = fakeTimers()
  const connected: { at: number; vendorId: number; serialNumber: string; path?: string }[] = []
  const props = {
    configLoaded: true,
    restoreEnabled: input.enabled,
    devices: [] as DeviceInfo[],
    connectedDevice: null as DeviceInfo | null,
    connecting: false,
    lastDevice: input.last,
    connect: (d: DeviceInfo) => {
      connected.push({ at: timers.now(), vendorId: d.vendorId, serialNumber: d.serialNumber, ...(d.path ? { path: d.path } : {}) })
    },
  }
  const hook = renderHook((p: typeof props) => useSessionRestore(p), { ...props })
  for (const list of input.lists) {
    timers.advance(list.at - timers.now())
    Object.assign(props, {
      devices: list.devices,
      connectedDevice: list.open ? device(99, 'manual') : props.connectedDevice,
      connecting: list.connecting ?? false,
    })
    hook.rerender({ ...props })
  }
  hook.unmount()
  timers.restore()
  return { ...input, connected }
}

const last = (serialNumber?: string): LastDeviceInfo => ({ vendorId: 1, productId: 2, ...(serialNumber ? { serialNumber } : {}) })
// Two keyboards of one model, listed at their paths and places.
const twin = (path: string, place?: string): DeviceInfo => ({
  ...device(1, 'a'),
  path,
  ...(place ? { place } : {}),
})
const left = twin('/dev/hidraw0', 'usb-1/input1')
const right = twin('/dev/hidraw1', 'usb-2/input1')
const twins = (stored: Partial<LastDeviceInfo>, devices: DeviceInfo[] = [left, right]): RestoreCase => ({
  enabled: true,
  last: { ...last('a'), ...stored },
  lists: [{ at: 0, devices }],
})

const restores = [
  restore({ enabled: true, last: last('a'), lists: [{ at: 0, devices: [device(1, 'a')] }, { at: 1000, devices: [device(1, 'a')] }] }),
  restore({ enabled: false, last: last('a'), lists: [{ at: 0, devices: [device(1, 'a')] }] }),
  restore({ enabled: true, last: null, lists: [{ at: 0, devices: [device(1, 'a')] }] }),
  restore({ enabled: true, last: last('a'), lists: [{ at: 0, devices: [device(1, 'b')] }, { at: 5000, devices: [device(1, 'b'), device(1, 'a')] }] }),
  restore({ enabled: true, last: last(), lists: [{ at: 0, devices: [device(3, 'a')] }, { at: 2000, devices: [device(3, 'a'), device(1, 'b')] }] }),
  restore({ enabled: true, last: last('a'), lists: [{ at: 9999, devices: [device(1, 'a')] }] }),
  restore({ enabled: true, last: last('a'), lists: [{ at: 10000, devices: [device(1, 'a')] }] }),
  restore({ enabled: true, last: last('a'), lists: [{ at: 0, devices: [], open: true }, { at: 1000, devices: [device(1, 'a')] }] }),
  restore({ enabled: true, last: last('a'), lists: [{ at: 0, devices: [], connecting: true }, { at: 1000, devices: [device(1, 'a')] }] }),
  // A single one is taken wherever it is.
  restore(twins({ path: '/dev/hidraw9', place: 'usb-9/input1' }, [left])),
  // The remembered place, whatever the path.
  restore(twins({ path: left.path, place: right.place })),
  // No place tells them apart, although one has the remembered path.
  restore(twins({ path: left.path, place: 'usb-3/input1' })),
  restore(twins({ path: left.path, place: left.place }, [left, { ...right, place: left.place }])),
  // Without a place on either side, the path.
  restore(twins({ path: right.path })),
  restore(twins({ path: right.path, place: left.place }, [twin('/dev/hidraw0'), twin('/dev/hidraw1')])),
  restore(twins({})),
  restore(twins({ path: '/dev/hidraw9' })),
]

// --- auto lock ---

interface LockInputs {
  unlocked: boolean
  minutes: number
  activity: number
  suspended: boolean
}

function autoLock(steps: { inputs: LockInputs; advance: number }[]) {
  const timers = fakeTimers()
  const fired: number[] = []
  const onLock = (): void => {
    fired.push(timers.now())
  }
  const use = (i: LockInputs): void =>
    useAutoLock({ unlocked: i.unlocked, autoLockMinutes: i.minutes, activityCounter: i.activity, suspended: i.suspended, onLock })
  const hook = renderHook(use, { unlocked: false, minutes: 10, activity: 0, suspended: false })
  const out = steps.map((step) => {
    hook.rerender(step.inputs)
    timers.advance(step.advance)
    return { ...step, fired: [...fired] }
  })
  hook.unmount()
  timers.restore()
  return out
}

const on: LockInputs = { unlocked: true, minutes: 10, activity: 0, suspended: false }
const MIN = 60_000
const autoLocks = [
  autoLock([
    { inputs: { ...on, unlocked: false }, advance: 20 * MIN },
    { inputs: on, advance: 10 * MIN - 1 },
    { inputs: on, advance: 1 },
    { inputs: on, advance: 30 * MIN },
  ]),
  autoLock([
    { inputs: on, advance: 9 * MIN },
    { inputs: { ...on, activity: 1 }, advance: 9 * MIN },
    { inputs: { ...on, activity: 1, minutes: 30 }, advance: 29 * MIN },
    { inputs: { ...on, activity: 1, minutes: 30 }, advance: MIN },
  ]),
  autoLock([
    { inputs: { ...on, suspended: true }, advance: 60 * MIN },
    { inputs: on, advance: 5 * MIN },
    { inputs: { ...on, suspended: true }, advance: 5 * MIN },
    { inputs: on, advance: 10 * MIN },
  ]),
]

// --- a keyboard's settings ---

const defaultsCases: Record<string, unknown>[] = [
  {},
  { defaultKeyboardLayout: '' },
  { defaultKeyboardLayout: 'dvorak', defaultAutoAdvance: false, defaultLayerPanelOpen: false },
  { defaultBasicViewType: 'list', defaultSplitKeyMode: 'flat', defaultQuickSelect: true },
]
const defaults = defaultsCases.map((config) => {
  const hook = renderHook(() => useDevicePrefsDefaults({ config: { ...DEFAULT_APP_CONFIG, ...config }, set: () => {} }), null)
  const d = hook.get()
  hook.unmount()
  return {
    config,
    keyboardLayout: d.defaultLayout,
    autoAdvance: d.defaultAutoAdvance,
    layerPanelOpen: d.defaultLayerPanelOpen,
    basicViewType: d.defaultBasicViewType,
    splitKeyMode: d.defaultSplitKeyMode,
    quickSelect: d.defaultQuickSelect,
  }
})

const numbers = [-5, 0, 49.4, 49.5, 100.5, 199.5, 201, 299, 300, 1000.4, 1999.6, 2000.5, 5001, 1e9]
const clamps = numbers.map((input) => ({
  input,
  keyEditorZoom: clampZoomFactor(input),
  layerHoverPreviewDelayMs: clampMs(input, LAYER_HOVER_PREVIEW_DELAY_MS),
  layerHoverAutoSwitchMs: clampMs(input, LAYER_HOVER_AUTO_SWITCH_MS),
}))

mkdirSync(dirname(OUT), { recursive: true })
const golden = { tables: TABLES, histories, popovers, batches, walks, prompts, restores, autoLocks, defaults, clamps }
writeFileSync(OUT, `${JSON.stringify(golden)}\n`)
console.log(`Wrote ${OUT}`)
for (const [name, cases] of Object.entries(golden)) console.log(`  ${name}: ${Object.keys(cases).length}`)
dom.window.close()
