// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom

// Drag to swap at the editor level: the editable keymap's widget gets
// `keySwap` only while editing is possible, a swap writes both slots, clears
// the selection, flashes both, and one Undo restores both.

import { describe, it, expect, vi, beforeEach } from 'vitest'
import { createRef } from 'react'
import { render, screen, fireEvent, act } from '@testing-library/react'
import type { KeyDragSwapHandlers } from '../../keyboard/use-key-drag-swap'
import type { KeyFlashState } from '../../keyboard/key-flash'

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string, opts?: Record<string, unknown>) =>
      key === 'editor.keymap.layerN' ? `Layer ${String(opts?.n ?? '')}` : key,
  }),
}))

vi.mock('../../../hooks/useAppConfig', () => ({
  useAppConfig: () => ({ config: { maxKeymapHistory: 100 }, loading: false, set: () => {} }),
}))

type WidgetProps = {
  keySwap?: KeyDragSwapHandlers
  selectedKey?: { row: number; col: number } | null
  flash?: KeyFlashState
  onKeyClick?: (key: unknown, maskClicked: boolean) => void
  onKeyDoubleClick?: (key: unknown, rect: DOMRect, maskClicked: boolean) => void
}

let editorWidget: WidgetProps | undefined

vi.mock('../../keyboard/KeyboardWidget', () => ({
  KeyboardWidget: (props: WidgetProps) => {
    editorWidget = props
    return <div data-testid="keyboard-widget" />
  },
}))

let pickerProps: Record<string, unknown> = {}

vi.mock('../../keycodes/TabbedKeycodes', () => ({
  TabbedKeycodes: (props: Record<string, unknown>) => {
    pickerProps = props
    return <div data-testid="tabbed-keycodes" />
  },
}))

let popoverProps: { writesBlocked?: () => boolean } | undefined

vi.mock('../../keycodes/KeyPopover', () => ({
  KeyPopover: (props: { writesBlocked?: () => boolean }) => {
    popoverProps = props
    return <div data-testid="key-popover" />
  },
}))

vi.mock('../../../../shared/keycodes/keycodes', () => ({
  serialize: (code: number) => `KC_${code}`,
  deserialize: (qmkId: string) => Number(qmkId.replace(/^KC_/, '')) || 0,
  isMask: () => false,
  isLMKeycode: () => false,
  resolve: () => 0,
  isTapDanceKeycode: () => false,
  getTapDanceIndex: () => -1,
  isMacroKeycode: () => false,
  getMacroIndex: () => -1,
  keycodeLabel: (qmkId: string) => qmkId,
  keycodeTooltip: (qmkId: string) => qmkId,
  isResetKeycode: () => false,
  isModifiableKeycode: () => false,
  extractModMask: () => 0,
  extractBasicKey: (code: number) => code & 0xff,
  buildModMaskKeycode: (mask: number, key: number) => (mask << 8) | key,
  findKeycode: (qmkId: string) => ({ qmkId, label: qmkId }),
}))

vi.mock('../../keycodes/ModifierCheckboxStrip', () => ({ ModifierCheckboxStrip: () => null }))
vi.mock('../../../../shared/macro', () => ({ deserializeAllMacros: () => [] }))
vi.mock('../TapDanceModal', () => ({ TapDanceModal: () => null }))
vi.mock('../MacroModal', () => ({ MacroModal: () => null }))
vi.mock('../KeymapTypingTestPane', () => ({ KeymapTypingTestPane: () => null }))

import type { KeymapEditorHandle } from '../KeymapEditor'
import { KeymapEditor } from './keymap-editor-harness'
import type { KleKey } from '../../../../shared/kle/types'

function makeKey(x: number, col: number): KleKey {
  return {
    x, y: 0, width: 1, height: 1, row: 0, col,
    encoderIdx: -1, encoderDir: -1, layoutIndex: -1, layoutOption: -1,
    decal: false, labels: [], x2: 0, y2: 0, width2: 1, height2: 1,
    rotation: 0, rotationX: 0, rotationY: 0, color: '',
    textColor: [], textSize: [], nub: false, stepped: false, ghost: false,
  }
}

const RECT = { top: 0, left: 0, bottom: 0, right: 0, width: 0, height: 0, x: 0, y: 0, toJSON: () => ({}) } as DOMRect
const KEY_A = { kind: 'key', row: 0, col: 0 } as const
const KEY_B = { kind: 'key', row: 0, col: 1 } as const

describe('KeymapEditor — drag to swap', () => {
  const onSetKeysBulk = vi.fn().mockResolvedValue(undefined)
  const defaultProps = {
    layout: { keys: [makeKey(0, 0), makeKey(1, 1)] },
    layers: 2,
    currentLayer: 0,
    keymap: new Map([['0,0,0', 4], ['0,0,1', 5]]),
    encoderLayout: new Map<string, number>(),
    encoderCount: 0,
    layoutOptions: new Map<number, number>(),
    onSetKey: vi.fn().mockResolvedValue(undefined),
    onSetKeysBulk,
    onSetEncoder: vi.fn().mockResolvedValue(undefined),
  }

  beforeEach(() => {
    vi.clearAllMocks()
    editorWidget = undefined
    pickerProps = {}
    popoverProps = undefined
  })

  it('swaps two keys, clears the selection, flashes both, and one undo restores both', async () => {
    render(<KeymapEditor {...defaultProps} />)
    act(() => { editorWidget?.onKeyClick?.(makeKey(0, 0), false) })
    expect(editorWidget?.selectedKey).toEqual({ row: 0, col: 0 })

    const keySwap = editorWidget?.keySwap
    expect(keySwap).toBeDefined()
    act(() => { keySwap?.onPress() })
    await act(async () => { await keySwap?.onSwap(KEY_A, KEY_B) })

    expect(onSetKeysBulk).toHaveBeenCalledWith([
      { layer: 0, row: 0, col: 0, keycode: 5 },
      { layer: 0, row: 0, col: 1, keycode: 4 },
    ])
    expect(editorWidget?.selectedKey).toBeNull()
    expect(editorWidget?.flash?.keys).toEqual(new Set(['0,0', '0,1']))

    onSetKeysBulk.mockClear()
    await act(async () => { fireEvent.click(screen.getByTestId('undo-button')) })
    expect(onSetKeysBulk).toHaveBeenCalledTimes(1)
    expect(onSetKeysBulk).toHaveBeenCalledWith([
      { layer: 0, row: 0, col: 1, keycode: 5 },
      { layer: 0, row: 0, col: 0, keycode: 4 },
    ])
  })

  // An undo and a swap must not interleave: a swap that pushed its entry
  // while an undo was still writing would make that undo commit (pop) the
  // swap's entry instead of its own.
  async function swapOnce(): Promise<void> {
    act(() => { editorWidget?.keySwap?.onPress() })
    await act(async () => { await editorWidget?.keySwap?.onSwap(KEY_A, KEY_B) })
  }

  it('ignores a swap while an undo is still writing', async () => {
    render(<KeymapEditor {...defaultProps} />)
    await swapOnce()
    let resolveUndo: () => void = () => {}
    onSetKeysBulk.mockClear()
    onSetKeysBulk.mockImplementationOnce(() => new Promise<void>((r) => { resolveUndo = r }))
    act(() => { fireEvent.click(screen.getByTestId('undo-button')) })
    await swapOnce()
    expect(onSetKeysBulk).toHaveBeenCalledTimes(1)
    await act(async () => { resolveUndo() })
    expect(screen.getByTestId('undo-button')).toBeDisabled()
    expect(screen.getByTestId('redo-button')).toBeEnabled()
  })

  // A swap or paste rejected because an undo is still writing changes
  // nothing at all — not the key selection, not the picker selection.
  async function startPendingUndo(): Promise<() => void> {
    await swapOnce()
    let resolveUndo: () => void = () => {}
    onSetKeysBulk.mockClear()
    onSetKeysBulk.mockImplementationOnce(() => new Promise<void>((r) => { resolveUndo = r }))
    act(() => { fireEvent.click(screen.getByTestId('undo-button')) })
    return () => resolveUndo()
  }

  it('keeps the key selection when a swap is ignored during a pending undo', async () => {
    render(<KeymapEditor {...defaultProps} />)
    const resolveUndo = await startPendingUndo()
    act(() => { editorWidget?.onKeyClick?.(makeKey(0, 0), false) })
    expect(editorWidget?.selectedKey).toEqual({ row: 0, col: 0 })
    await swapOnce()
    expect(onSetKeysBulk).toHaveBeenCalledTimes(1)
    expect(editorWidget?.selectedKey).toEqual({ row: 0, col: 0 })
    await act(async () => { resolveUndo() })
  })

  it('keeps the picker selection when a paste is ignored during a pending undo', async () => {
    render(<KeymapEditor {...defaultProps} />)
    const resolveUndo = await startPendingUndo()
    const multiSelect = pickerProps.onKeycodeMultiSelect as
      (index: number, keycode: number, event: { ctrlKey: boolean; shiftKey: boolean }, tabKeycodeNumbers: number[]) => void
    act(() => { multiSelect(0, 7, { ctrlKey: true, shiftKey: false }, [7, 8]) })
    expect((pickerProps.pickerSelectedIndices as Set<number>).size).toBe(1)
    await act(async () => { editorWidget?.onKeyClick?.(makeKey(0, 0), false) })
    expect(onSetKeysBulk).toHaveBeenCalledTimes(1)
    expect((pickerProps.pickerSelectedIndices as Set<number>).size).toBe(1)
    await act(async () => { resolveUndo() })
  })

  it('ignores an undo while a swap is still writing', async () => {
    render(<KeymapEditor {...defaultProps} />)
    await swapOnce()
    let resolveSwap: () => void = () => {}
    onSetKeysBulk.mockClear()
    onSetKeysBulk.mockImplementationOnce(() => new Promise<void>((r) => { resolveSwap = r }))
    act(() => { editorWidget?.keySwap?.onPress() })
    act(() => { editorWidget?.keySwap?.onSwap(KEY_A, KEY_B) })
    await act(async () => { fireEvent.click(screen.getByTestId('undo-button')) })
    expect(onSetKeysBulk).toHaveBeenCalledTimes(1)
    await act(async () => { resolveSwap() })
    // Both swaps are on the stack: two undos, then nothing left.
    await act(async () => { fireEvent.click(screen.getByTestId('undo-button')) })
    await act(async () => { fireEvent.click(screen.getByTestId('undo-button')) })
    expect(onSetKeysBulk).toHaveBeenCalledTimes(3)
    expect(screen.getByTestId('undo-button')).toBeDisabled()
  })

  // A swap reads the keycodes it writes, so it must not start while a
  // single-key write is still landing — and a single-key write must not
  // start while a swap, paste or undo is writing.
  it('ignores a swap while a picked keycode is still writing; a later swap uses the new keycode', async () => {
    let resolvePick: () => void = () => {}
    const onSetKey = vi.fn(() => new Promise<void>((r) => { resolvePick = r }))
    const { rerender } = render(<KeymapEditor {...defaultProps} autoAdvance={false} onSetKey={onSetKey} />)
    act(() => { editorWidget?.onKeyClick?.(makeKey(0, 0), false) })
    const pick = pickerProps.onKeycodeSelect as (kc: { qmkId: string }) => Promise<void>
    act(() => { void pick({ qmkId: 'KC_42' }) })
    expect(onSetKey).toHaveBeenCalledWith(0, 0, 0, 42)

    await swapOnce()
    expect(onSetKeysBulk).not.toHaveBeenCalled()
    expect(editorWidget?.selectedKey).toEqual({ row: 0, col: 0 })

    await act(async () => { resolvePick() })
    rerender(<KeymapEditor {...defaultProps} autoAdvance={false} onSetKey={onSetKey} keymap={new Map([['0,0,0', 42], ['0,0,1', 5]])} />)
    await swapOnce()
    expect(onSetKeysBulk).toHaveBeenCalledWith([
      { layer: 0, row: 0, col: 0, keycode: 5 },
      { layer: 0, row: 0, col: 1, keycode: 42 },
    ])
  })

  // `readKeymap` holds a write as soon as it resolves; the `keymap` prop
  // here never catches up, standing in for a drop that comes before React
  // renders the picked keycode.
  it('a swap right after a pick resolves reads the picked keycode, and its undo restores it', async () => {
    const live = { keymap: new Map([['0,0,0', 4], ['0,0,1', 5]]), encoderLayout: new Map<string, number>() }
    const onSetKey = vi.fn(async (layer: number, row: number, col: number, code: number) => {
      live.keymap.set(`${layer},${row},${col}`, code)
    })
    render(<KeymapEditor {...defaultProps} autoAdvance={false} onSetKey={onSetKey} readKeymap={() => live} />)
    act(() => { editorWidget?.onKeyClick?.(makeKey(0, 0), false) })
    const pick = pickerProps.onKeycodeSelect as (kc: { qmkId: string }) => Promise<void>
    await act(async () => { await pick({ qmkId: 'KC_7' }) })

    await swapOnce()
    expect(onSetKeysBulk).toHaveBeenCalledWith([
      { layer: 0, row: 0, col: 0, keycode: 5 },
      { layer: 0, row: 0, col: 1, keycode: 7 },
    ])

    onSetKeysBulk.mockClear()
    await act(async () => { fireEvent.click(screen.getByTestId('undo-button')) })
    expect(onSetKeysBulk).toHaveBeenCalledWith([
      { layer: 0, row: 0, col: 1, keycode: 5 },
      { layer: 0, row: 0, col: 0, keycode: 7 },
    ])
  })

  it('ignores a picked keycode while an undo is still writing: no write, no history, the selection stays', async () => {
    render(<KeymapEditor {...defaultProps} />)
    const resolveUndo = await startPendingUndo()
    act(() => { editorWidget?.onKeyClick?.(makeKey(0, 0), false) })
    const pick = pickerProps.onKeycodeSelect as (kc: { qmkId: string }) => Promise<void>
    await act(async () => { await pick({ qmkId: 'KC_42' }) })

    expect(defaultProps.onSetKey).not.toHaveBeenCalled()
    expect(editorWidget?.selectedKey).toEqual({ row: 0, col: 0 })
    await act(async () => { resolveUndo() })
    expect(screen.getByTestId('undo-button')).toBeDisabled()
    expect(screen.getByTestId('redo-button')).toBeEnabled()
  })

  // The popover learns up front that a write would be dropped, so a mode
  // or layer switch changes nothing in it while an undo is writing.
  it('tells the popover its writes are blocked while an undo is writing', async () => {
    render(<KeymapEditor {...defaultProps} />)
    act(() => { editorWidget?.onKeyDoubleClick?.(makeKey(0, 0), RECT, false) })
    expect(popoverProps?.writesBlocked?.()).toBe(false)
    const resolveUndo = await startPendingUndo()
    expect(popoverProps?.writesBlocked?.()).toBe(true)
    await act(async () => { resolveUndo() })
    expect(popoverProps?.writesBlocked?.()).toBe(false)
  })

  // A selection made while the swap was writing is newer than the drop, so
  // the swap's own deselect leaves it alone.
  it('keeps a key selected and its popover open after the drop while the swap was writing', async () => {
    render(<KeymapEditor {...defaultProps} layout={{ keys: [makeKey(0, 0), makeKey(1, 1), makeKey(2, 2)] }} />)
    let resolveSwap: () => void = () => {}
    onSetKeysBulk.mockImplementationOnce(() => new Promise<void>((r) => { resolveSwap = r }))
    act(() => { editorWidget?.keySwap?.onPress() })
    let swapping: void | Promise<void>
    await act(async () => { swapping = editorWidget?.keySwap?.onSwap(KEY_A, KEY_B) })
    act(() => { editorWidget?.onKeyDoubleClick?.(makeKey(2, 2), RECT, false) })

    await act(async () => { resolveSwap(); await swapping })

    expect(onSetKeysBulk).toHaveBeenCalledTimes(1)
    expect(editorWidget?.selectedKey).toEqual({ row: 0, col: 2 })
    expect(screen.getByTestId('key-popover')).toBeInTheDocument()
  })

  // A popover opened on a swapped slot while the swap was writing still
  // holds the keycode from before the swap, so a confirm in it would write
  // that keycode back: the landed swap closes it.
  it('closes a popover opened on a swapped key while the swap was writing', async () => {
    render(<KeymapEditor {...defaultProps} />)
    let resolveSwap: () => void = () => {}
    onSetKeysBulk.mockImplementationOnce(() => new Promise<void>((r) => { resolveSwap = r }))
    act(() => { editorWidget?.keySwap?.onPress() })
    let swapping: void | Promise<void>
    await act(async () => { swapping = editorWidget?.keySwap?.onSwap(KEY_A, KEY_B) })
    act(() => { editorWidget?.onKeyDoubleClick?.(makeKey(0, 0), RECT, false) })
    expect(screen.getByTestId('key-popover')).toBeInTheDocument()

    await act(async () => { resolveSwap(); await swapping })

    expect(onSetKeysBulk).toHaveBeenCalledTimes(1)
    expect(screen.queryByTestId('key-popover')).toBeNull()
  })

  it('withholds keySwap while the Key Tester is on', () => {
    const ref = createRef<KeymapEditorHandle>()
    render(<KeymapEditor ref={ref} {...defaultProps} unlocked getMatrixState={vi.fn().mockResolvedValue([])} />)
    expect(editorWidget?.keySwap).toBeDefined()
    act(() => ref.current?.toggleMatrix())
    expect(editorWidget?.keySwap).toBeUndefined()
  })

  it('withholds keySwap while the picker holds a multi-selection', () => {
    render(<KeymapEditor {...defaultProps} />)
    expect(editorWidget?.keySwap).toBeDefined()
    const multiSelect = pickerProps.onKeycodeMultiSelect as
      (index: number, keycode: number, event: { ctrlKey: boolean; shiftKey: boolean }, tabKeycodeNumbers: number[]) => void
    act(() => { multiSelect(0, 4, { ctrlKey: true, shiftKey: false }, [4, 5]) })
    expect(editorWidget?.keySwap).toBeUndefined()
  })
})
