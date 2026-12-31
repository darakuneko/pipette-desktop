// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom

import { describe, it, expect, vi, beforeEach } from 'vitest'
import { createRef } from 'react'
import { render, screen, fireEvent, act, within } from '@testing-library/react'

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string, opts?: Record<string, unknown>) => {
      const map: Record<string, string> = {
        'common.loading': 'Loading...',
        'common.save': 'Save',
        'common.cancel': 'Cancel',
        'common.confirmReset': 'Reset?',
        'common.reset': 'Reset',
        'editor.keymap.selectKey': 'Click a key to edit',
        'editor.viewMatrix.label': 'View Matrix',
        'common.edit': 'Edit',
        'editor.viewMatrix.wires': 'View Wires',
        'common.close': 'Close',
        'editor.viewMatrix.rowLabel': 'Row',
        'editor.viewMatrix.colLabel': 'Col',
        'editor.viewMatrix.blankOption': '—',
        'editor.viewMatrix.notice': 'The View Matrix lives only in Pipette and changes nothing on the keyboard.',
        'editor.keymap.pickerHint': 'Ctrl+click: multi-select / Shift+click: range select → click a key to paste',
      }
      if (key === 'editor.keymap.layer' && opts) return `Layer ${opts.number ?? ''}`
      if (key === 'editor.keymap.layerN' && opts) return `Layer ${opts.n ?? ''}`
      return map[key] ?? key
    },
  }),
}))

vi.mock('../../../hooks/useAppConfig', () => ({
  useAppConfig: () => ({ config: { maxKeymapHistory: 100 }, loading: false, set: () => {} }),
}))

type CapturedKey = { row: number; col: number; decal?: boolean; encoderIdx?: number }
type CapturedEvent = { ctrlKey: boolean; shiftKey: boolean }

type WidgetProps = {
  onKeyClick?: (key: CapturedKey, maskClicked?: boolean, event?: CapturedEvent) => void
  multiSelectedKeys?: Set<string>
  keyColors?: Map<string, string>
  labelOverrides?: Map<string, unknown>
  matrixWires?: ReadonlyMap<string, unknown>
  onKeyAuxClick?: (pos: { row: number; col: number }) => void
}

// The editor's keymap and the modal's keymap are both KeyboardWidgets; the
// modal's is the one with R/C legends (`labelOverrides`).
let editorWidget: WidgetProps | undefined
let modalWidget: WidgetProps | undefined
let editorRenders = 0

vi.mock('../../keyboard/KeyboardWidget', () => ({
  KeyboardWidget: (props: WidgetProps) => {
    if (props.labelOverrides) modalWidget = props
    else { editorWidget = props; editorRenders++ }
    return (
      <div data-testid="keyboard-widget">
        {props.matrixWires && <div data-testid="matrix-wires" />}
      </div>
    )
  },
}))

// A picker stub with one tile; the overlay panel (View Matrix card)
// renders beside the picker (`KeymapPickerRegion.tsx`).
vi.mock('../../keycodes/TabbedKeycodes', () => ({
  TabbedKeycodes: (props: { onKeycodeSelect?: (kc: { qmkId: string }) => void }) => (
    <div data-testid="tabbed-keycodes">
      <button data-testid="kc-a" onClick={() => props.onKeycodeSelect?.({ qmkId: 'KC_A' })}>A</button>
    </div>
  ),
}))

vi.mock('../../keycodes/KeyPopover', () => ({
  KeyPopover: () => <div data-testid="key-popover" />,
}))

vi.mock('../../../../shared/keycodes/keycodes', () => ({
  serialize: (code: number) => `KC_${code}`,
  deserialize: (val: string) => (val === 'KC_A' ? 4 : 0),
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

vi.mock('../../keycodes/ModifierCheckboxStrip', () => ({
  ModifierCheckboxStrip: () => null,
}))

vi.mock('../../../../shared/macro', () => ({
  deserializeAllMacros: () => [],
}))

vi.mock('../TapDanceModal', () => ({ TapDanceModal: () => null }))
vi.mock('../MacroModal', () => ({ MacroModal: () => null }))
vi.mock('../KeymapTypingTestPane', () => ({ KeymapTypingTestPane: () => null }))

import type { KeymapEditorHandle } from '../KeymapEditor'
import { KeymapEditor } from './keymap-editor-harness'
import { McpApprovalModal } from '../../../mcp/McpApprovalModal'
import { rejectMcpRequest, requestMcpApproval } from '../../../mcp/approval-store'
import { KEY_DUPLICATE_COLOR } from '../../keyboard/constants'
import type { KleKey } from '../../../../shared/kle/types'

/** Opens the View Matrix modal the way a user does: the overlay panel's
 *  button, then the View Matrix card's Edit. */
function openFromCard(): HTMLElement {
  fireEvent.click(screen.getByRole('button', { name: 'editorSettings.title' }))
  fireEvent.click(screen.getByTestId('overlay-view-matrix-edit'))
  return screen.getByRole('dialog')
}

const modal = () => within(screen.getByTestId('view-matrix-modal'))
type Axis = 'row' | 'col'
const axisTrigger = (axis: Axis) => modal().getByTestId(`view-matrix-${axis}-select`)
/** What the Row/Col trigger shows: the value, or the blank placeholder. */
const shown = (axis: Axis) => axisTrigger(axis).textContent
const axisListbox = (axis: Axis) => screen.getByTestId(`view-matrix-${axis}-select-listbox`)
/** Opens the axis's upward list and returns its option labels. */
function axisOptions(axis: Axis): string[] {
  fireEvent.click(axisTrigger(axis))
  return within(axisListbox(axis)).getAllByRole('option').map((o) => o.textContent ?? '')
}
/** Picks `value` from the axis's list the way a user does. */
function pickAxis(axis: Axis, value: string): void {
  fireEvent.click(axisTrigger(axis))
  fireEvent.mouseDown(within(axisListbox(axis)).getByRole('option', { name: value }))
}
const clickModalKey = (col: number, event?: CapturedEvent, extra: Partial<CapturedKey> = {}) =>
  act(() => modalWidget?.onKeyClick?.({ row: 0, col, decal: false, encoderIdx: -1, ...extra }, false, event))

const KEY_DEFAULTS: KleKey = {
  x: 0, y: 0, width: 1, height: 1, row: 0, col: 0,
  encoderIdx: -1, encoderDir: -1, layoutIndex: -1, layoutOption: -1,
  decal: false, labels: [], x2: 0, y2: 0, width2: 1, height2: 1,
  rotation: 0, rotationX: 0, rotationY: 0, color: '',
  textColor: [], textSize: [], nub: false, stepped: false, ghost: false,
}

const makeKey = (x: number, col: number): KleKey => ({ ...KEY_DEFAULTS, x, col })

const makeLayout = () => ({
  keys: [makeKey(0, 0), makeKey(1, 1), makeKey(2, 2)],
})

describe('KeymapEditor — View Matrix modal', () => {
  const onSetKey = vi.fn().mockResolvedValue(undefined)
  const onSetEncoder = vi.fn().mockResolvedValue(undefined)
  const onLayerChange = vi.fn()
  const onViewMatrixChange = vi.fn()

  const defaultProps = {
    layout: makeLayout(),
    layers: 2,
    currentLayer: 0,
    onLayerChange,
    keymap: new Map([
      ['0,0,0', 4],
      ['0,0,1', 5],
      ['0,0,2', 6],
    ]),
    encoderLayout: new Map<string, number>(),
    encoderCount: 0,
    layoutOptions: new Map<number, number>(),
    onSetKey,
    onSetKeysBulk: vi.fn().mockResolvedValue(undefined),
    onSetEncoder,
    onViewMatrixChange,
    // Matrix dimensions independent of the 3-key layout above, so the
    // select-option-range test can tell them apart from key count.
    rows: 3,
    cols: 5,
  }

  beforeEach(() => {
    vi.clearAllMocks()
    editorWidget = undefined
    modalWidget = undefined
  })

  function open(props: Partial<typeof defaultProps> & Record<string, unknown> = {}) {
    const view = render(<KeymapEditor {...defaultProps} {...props} />)
    openFromCard()
    return view
  }

  it('starts with normal editing: no modal, View Matrix card present', () => {
    render(<KeymapEditor {...defaultProps} />)
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
    expect(screen.getByTestId('overlay-view-matrix-edit')).toHaveTextContent('Edit')
  })

  it('opens a modal dialog from the card\'s Edit and closes the overlay panel', () => {
    render(<KeymapEditor {...defaultProps} />)
    const dialog = openFromCard()

    expect(dialog).toHaveAttribute('aria-modal', 'true')
    expect(dialog).toHaveAccessibleName('View Matrix')
    expect(screen.getByRole('button', { name: 'editorSettings.title' })).toHaveAttribute('aria-expanded', 'false')
    expect(onViewMatrixChange).not.toHaveBeenCalled()
  })

  it('keeps the editor underneath in its normal layout', () => {
    open()
    expect(screen.getByTestId('tabbed-keycodes')).toBeInTheDocument()
    expect(screen.getByTestId('layer-list-panel')).toBeInTheDocument()
    expect(screen.getByTestId('undo-button')).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'editorSettings.title' })).toBeInTheDocument()
    expect(screen.getByTestId('layer-label')).toHaveTextContent('Layer 0')
    expect(editorWidget?.onKeyAuxClick).toBeInstanceOf(Function)
  })

  it('gives the modal\'s keymap no middle-click undo; the inert editor\'s keymap keeps its own', () => {
    open()
    expect(modalWidget).toBeDefined()
    expect(modalWidget?.onKeyAuxClick).toBeUndefined()
    expect(editorWidget?.onKeyAuxClick).toBeInstanceOf(Function)
  })

  it('shows R/C legends and the notice in the modal, without the picker\'s paste hint', () => {
    open()
    expect(modalWidget?.labelOverrides?.get('0,1')).toEqual({ outer: 'R 0\nC 1', inner: '', masked: false })
    expect(modal().getByTestId('view-matrix-notice')).toBeInTheDocument()
    expect(modal().queryByText('Ctrl+click: multi-select / Shift+click: range select → click a key to paste')).not.toBeInTheDocument()
  })

  it('zooms the editor\'s shared scale from the modal', () => {
    const onScaleChange = vi.fn()
    open({ scale: 1, onScaleChange })
    fireEvent.click(modal().getByTestId('zoom-in-button'))
    expect(onScaleChange).toHaveBeenCalledWith(0.1)
  })

  it('has no Done; the footer holds View Wires, Row, Col and Reset', () => {
    open()
    const footer = modal().getByTestId('view-matrix-panel')
    expect(within(footer).getByRole('button', { name: 'View Wires' })).toBeInTheDocument()
    expect(within(footer).getByTestId('view-matrix-row-select')).toBeInTheDocument()
    expect(within(footer).getByTestId('view-matrix-col-select')).toBeInTheDocument()
    expect(within(footer).getByTestId('view-matrix-reset-button')).toBeInTheDocument()
    expect(screen.queryByText('Done')).not.toBeInTheDocument()
  })

  it('closes with ×', () => {
    open()
    fireEvent.click(screen.getByTestId('view-matrix-close'))
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
    expect(screen.getByTestId('overlay-view-matrix-edit')).toBeInTheDocument()
  })

  it('closes with Escape, before the editor\'s own Escape handlers see it', () => {
    open()
    const seen = vi.fn()
    window.addEventListener('keydown', seen)
    fireEvent.keyDown(document.body, { key: 'Escape' })
    window.removeEventListener('keydown', seen)
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
    expect(seen).not.toHaveBeenCalled()
  })

  it('closes on Escape while a closed Row/Col select has focus (every change is already saved)', () => {
    open()
    clickModalKey(0)
    const select = axisTrigger('row')
    select.focus()
    fireEvent.keyDown(select, { key: 'Escape' })
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
  })

  it('Escape with a Row/Col list open closes only the list; the next Escape closes the modal', () => {
    open()
    clickModalKey(0)
    fireEvent.click(axisTrigger('row'))
    expect(axisListbox('row')).toBeInTheDocument()
    const seen = vi.fn()
    window.addEventListener('keydown', seen)
    fireEvent.keyDown(axisTrigger('row'), { key: 'Escape' })
    window.removeEventListener('keydown', seen)
    expect(screen.queryByTestId('view-matrix-row-select-listbox')).not.toBeInTheDocument()
    expect(screen.getByRole('dialog')).toBeInTheDocument()
    expect(seen).not.toHaveBeenCalled()
    expect(modalWidget?.multiSelectedKeys).toEqual(new Set(['0,0']))

    fireEvent.keyDown(document.body, { key: 'Escape' })
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
  })

  it('a mouse click that opens a Row/Col list focuses its trigger, so Escape closes only the list', () => {
    open()
    clickModalKey(0)
    // WebKit on macOS does not focus a clicked button: the focus stays on ×.
    screen.getByTestId('view-matrix-close').focus()
    fireEvent.click(axisTrigger('row'))
    expect(document.activeElement).toBe(axisTrigger('row'))
    fireEvent.keyDown(document.activeElement as Element, { key: 'Escape' })
    expect(screen.queryByTestId('view-matrix-row-select-listbox')).not.toBeInTheDocument()
    expect(screen.getByRole('dialog')).toBeInTheDocument()
  })

  it('Escape in the zoom percentage input cancels the draft and keeps the modal open', () => {
    const onScaleChange = vi.fn()
    open({ scale: 1, onScaleChange })
    fireEvent.click(modal().getByTestId('scale-display'))
    const input = modal().getByTestId('scale-input')
    input.focus()
    fireEvent.change(input, { target: { value: '150' } })
    fireEvent.keyDown(input, { key: 'Escape' })
    expect(screen.getByRole('dialog')).toBeInTheDocument()
    expect(modal().queryByTestId('scale-input')).not.toBeInTheDocument()
    expect(modal().getByTestId('scale-display')).toHaveTextContent('100')
    expect(onScaleChange).not.toHaveBeenCalled()

    fireEvent.keyDown(document.body, { key: 'Escape' })
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
  })

  it.each([
    ['the View Wires button', () => modal().getByRole('button', { name: 'View Wires' })],
    ['the Col trigger', () => axisTrigger('col')],
  ])('closes on Escape from %s', (_name, target) => {
    open()
    clickModalKey(0)
    const el = target()
    el.focus()
    fireEvent.keyDown(el, { key: 'Escape' })
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
  })

  it('the Row/Col list opens above the modal, outside the inert sweep', () => {
    open()
    clickModalKey(0)
    fireEvent.click(axisTrigger('row'))
    const list = axisListbox('row')
    const backdrop = screen.getByTestId('view-matrix-modal').parentElement as HTMLElement
    expect(list.closest('[inert]')).toBeNull()
    // Same z-50 layer as the backdrop, later in the body: drawn above it.
    expect(list.className).toContain('z-50')
    expect(list.parentElement).toBe(document.body)
    expect(backdrop.compareDocumentPosition(list) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy()
  })

  it('picking a value keeps the modal open and the key selected', () => {
    open()
    clickModalKey(0)
    pickAxis('row', '2')
    expect(screen.getByRole('dialog')).toBeInTheDocument()
    expect(modalWidget?.multiSelectedKeys).toEqual(new Set(['0,0']))
    expect(screen.queryByTestId('view-matrix-row-select-listbox')).not.toBeInTheDocument()
  })

  it('makes everything behind the modal inert and moves focus into it', () => {
    open()
    const dialog = screen.getByRole('dialog')
    expect(screen.getByTestId('undo-button').closest('[inert]')).not.toBeNull()
    expect(dialog.closest('[inert]')).toBeNull()
    expect(dialog.contains(document.activeElement)).toBe(true)

    fireEvent.click(screen.getByTestId('view-matrix-close'))
    expect(screen.getByTestId('undo-button').closest('[inert]')).toBeNull()
  })

  it('a key click in the modal re-renders only the modal, not the editor', () => {
    open()
    const before = editorRenders
    clickModalKey(1)
    expect(modalWidget?.multiSelectedKeys).toEqual(new Set(['0,1']))
    expect(editorRenders).toBe(before)
  })

  it('tints remapped keys the simulated colour when a simulated Key Label pack is active', () => {
    open({ remapKind: 'simulated' })
    expect(screen.getByTestId('view-matrix-modal').querySelector('.remap-simulated')).not.toBeNull()
  })

  it('does not tint when the Key Label pack is not simulated', () => {
    open()
    expect(screen.getByTestId('view-matrix-modal').querySelector('.remap-simulated')).toBeNull()
  })

  it('clears the selection when the modal is closed and opened again', () => {
    open()
    clickModalKey(1)
    fireEvent.click(screen.getByTestId('view-matrix-close'))
    openFromCard()
    expect(modalWidget?.multiSelectedKeys).toEqual(new Set())
  })

  it('closes when the keyboard switches or the keymap empties', () => {
    const { rerender } = render(<KeymapEditor {...defaultProps} keyboardUid="a" />)
    openFromCard()
    rerender(<KeymapEditor {...defaultProps} keyboardUid="b" />)
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()

    openFromCard()
    rerender(<KeymapEditor {...defaultProps} keyboardUid="b" keymap={new Map()} />)
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
  })

  it('closes when the Key Tester turns on', () => {
    const ref = createRef<KeymapEditorHandle>()
    render(<KeymapEditor ref={ref} {...defaultProps} unlocked getMatrixState={vi.fn().mockResolvedValue([])} />)
    openFromCard()
    act(() => ref.current?.toggleMatrix())
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
  })

  it('closes when the unlock dialog shows, so the dialog is visible and usable', () => {
    const ref = createRef<KeymapEditorHandle>()
    const onUnlock = vi.fn()
    const { rerender } = render(<KeymapEditor ref={ref} {...defaultProps} unlocked={false} onUnlock={onUnlock} />)
    openFromCard()
    act(() => ref.current?.toggleMatrix())
    expect(onUnlock).toHaveBeenCalled()
    rerender(<KeymapEditor ref={ref} {...defaultProps} unlocked={false} onUnlock={onUnlock} unlockDialogOpen />)
    expect(screen.queryByTestId('view-matrix-modal')).not.toBeInTheDocument()
    expect(screen.getByTestId('undo-button').closest('[inert]')).toBeNull()
  })

  it('closes when an MCP write asks for approval; Escape then rejects only the request', async () => {
    render(<><KeymapEditor {...defaultProps} /><McpApprovalModal unlockDialogOpen={false} /></>)
    openFromCard()
    let outcome: Promise<string> | undefined
    act(() => { outcome = requestMcpApproval({ tool: 'set_keys', backup: false }) })
    expect(screen.queryByTestId('view-matrix-modal')).not.toBeInTheDocument()
    expect(screen.getByTestId('mcp-approval-modal').closest('[inert]')).toBeNull()
    expect(screen.getByTestId('undo-button').closest('[inert]')).toBeNull()

    fireEvent.keyDown(document.body, { key: 'Escape' })
    await expect(outcome).resolves.toBe('rejected')
  })

  it('closes at once when opened while an MCP approval is pending', () => {
    render(<KeymapEditor {...defaultProps} />)
    let outcome: Promise<string> | undefined
    act(() => { outcome = requestMcpApproval({ tool: 'set_keys', backup: false }) })
    fireEvent.click(screen.getByRole('button', { name: 'editorSettings.title' }))
    fireEvent.click(screen.getByTestId('overlay-view-matrix-edit'))
    expect(screen.queryByTestId('view-matrix-modal')).not.toBeInTheDocument()
    act(() => rejectMcpRequest())
    return outcome
  })

  const menuButton = () => screen.getByRole('button', { name: 'editorSettings.title' })
  const openTooltips = () => document.querySelectorAll('[role="tooltip"].opacity-100')

  // A keyboard-activated click carries `detail` 0; a mouse click counts its
  // presses, so it carries 1 or more.
  it.each([
    ['Escape', () => fireEvent.keyDown(document.body, { key: 'Escape' })],
    ['× activated from the keyboard', () => fireEvent.click(screen.getByTestId('view-matrix-close'), { detail: 0 })],
  ])('returns focus to the overlay menu button when closed with %s', (_name, close) => {
    open()
    close()
    expect(screen.queryByTestId('view-matrix-modal')).not.toBeInTheDocument()
    expect(document.activeElement).toBe(menuButton())
  })

  it('leaves the overlay menu button unfocused, with no tooltip, when × is clicked with the mouse', () => {
    open()
    fireEvent.click(screen.getByTestId('view-matrix-close'), { detail: 1 })
    expect(screen.queryByTestId('view-matrix-modal')).not.toBeInTheDocument()
    expect(document.activeElement).not.toBe(menuButton())
    expect(openTooltips()).toHaveLength(0)
  })

  it('does not focus the overlay menu button behind an MCP approval that closed the modal', () => {
    render(<><KeymapEditor {...defaultProps} /><McpApprovalModal unlockDialogOpen={false} /></>)
    openFromCard()
    act(() => { void requestMcpApproval({ tool: 'set_keys', backup: false }) })
    expect(screen.queryByTestId('view-matrix-modal')).not.toBeInTheDocument()
    expect(document.activeElement).not.toBe(menuButton())
    expect(openTooltips()).toHaveLength(0)
    act(() => rejectMcpRequest())
  })

  it('does not focus the overlay menu button behind the unlock dialog that closed the modal', () => {
    const { rerender } = render(<KeymapEditor {...defaultProps} unlocked={false} onUnlock={vi.fn()} />)
    openFromCard()
    rerender(<KeymapEditor {...defaultProps} unlocked={false} onUnlock={vi.fn()} unlockDialogOpen />)
    expect(screen.queryByTestId('view-matrix-modal')).not.toBeInTheDocument()
    expect(document.activeElement).not.toBe(menuButton())
  })

  it('closes when the typing test turns on', () => {
    const { rerender } = render(<KeymapEditor {...defaultProps} />)
    openFromCard()
    rerender(<KeymapEditor {...defaultProps} typingTestMode />)
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
  })

  it('selects are disabled with a blank value when no key is selected', () => {
    open()
    expect(modal().getByTestId('view-matrix-row-select')).toBeDisabled()
    expect(modal().getByTestId('view-matrix-col-select')).toBeDisabled()
    expect(shown('row')).toBe('—')
    expect(shown('col')).toBe('—')
  })

  it('the Row/Col select options both span the larger of the definition matrix dimensions (view positions are logical, not physical)', () => {
    open()
    clickModalKey(0)
    const rowOptions = axisOptions('row')
    const colOptions = axisOptions('col')
    // rows=3, cols=5 in defaultProps — both selects offer max(3, 5) = 5
    // options, independent of the 3-key layout.
    expect(rowOptions).toEqual(['0', '1', '2', '3', '4'])
    expect(colOptions).toEqual(['0', '1', '2', '3', '4'])
  })

  it('direct-pin keyboards with a degenerate physical matrix (rows=1) still get a full 2D option range on both axes', () => {
    open({ rows: 1, cols: 6 })
    clickModalKey(0)
    const rowOptions = axisOptions('row')
    const colOptions = axisOptions('col')
    expect(rowOptions).toEqual(['0', '1', '2', '3', '4', '5'])
    expect(colOptions).toEqual(['0', '1', '2', '3', '4', '5'])
  })

  it('key click in the modal selects it — the key gets the selected highlight and selects show its effective position', () => {
    open()
    clickModalKey(1)
    expect(modalWidget?.multiSelectedKeys).toEqual(new Set(['0,1']))
    expect(modal().getByTestId('view-matrix-row-select')).not.toBeDisabled()
    expect(shown('row')).toBe('0')
    expect(shown('col')).toBe('1')
    // The editor's own selection is untouched.
    expect(screen.queryByText('[0,1]')).not.toBeInTheDocument()
  })

  it('changing the Row select saves immediately through the sparse-override semantics', () => {
    open()
    clickModalKey(0)
    pickAxis('row', '2')
    expect(onViewMatrixChange).toHaveBeenCalledWith({ '0,0': { row: 2, col: 0 } })
  })

  it('reflects the override value, not the physical position, when a key with a saved override is selected', () => {
    open({ viewMatrix: { '0,0': { row: 2, col: 4 } } })
    clickModalKey(0)
    expect(shown('row')).toBe('2')
    expect(shown('col')).toBe('4')
  })

  it('picking the value equal to the physical position removes the override (no Save button)', () => {
    // Col already matches the key's physical col — only Row carries an
    // override, so setting Row back to its physical value drops it.
    open({ viewMatrix: { '0,0': { row: 2, col: 0 } } })
    clickModalKey(0)
    pickAxis('row', '0')
    expect(onViewMatrixChange).toHaveBeenCalledWith(undefined)
  })

  it('reset requires a 2-step confirm before calling onViewMatrixChange(undefined)', () => {
    open()
    fireEvent.click(modal().getByTestId('view-matrix-reset-button'))
    expect(onViewMatrixChange).not.toHaveBeenCalled()
    fireEvent.click(modal().getByTestId('view-matrix-reset-confirm-button'))
    // Told apart from an entry taken back, which leaves the same empty map.
    expect(onViewMatrixChange).toHaveBeenCalledWith(undefined, true)
    expect(screen.getByRole('dialog')).toBeInTheDocument()
  })

  it('a key click on the editor after closing selects it for normal editing', () => {
    open()
    fireEvent.click(screen.getByTestId('view-matrix-close'))
    act(() => editorWidget?.onKeyClick?.({ row: 0, col: 0, decal: false, encoderIdx: -1 }))
    expect(screen.getByText('[0,0]')).toBeInTheDocument()
  })

  it('does not select a decal or encoder position', () => {
    open()
    clickModalKey(0, undefined, { decal: true })
    expect(modalWidget?.multiSelectedKeys).toEqual(new Set())
    clickModalKey(0, undefined, { encoderIdx: 0 })
    expect(modalWidget?.multiSelectedKeys).toEqual(new Set())
  })

  it('Ctrl-click adds a second key to the selection and both selects go blank', () => {
    open()
    clickModalKey(0)
    clickModalKey(1, { ctrlKey: true, shiftKey: false })
    expect(modalWidget?.multiSelectedKeys).toEqual(new Set(['0,0', '0,1']))
    expect(shown('row')).toBe('—')
    expect(shown('col')).toBe('—')
    // Blank while multi-selected, but still interactive (not disabled).
    expect(modal().getByTestId('view-matrix-row-select')).not.toBeDisabled()
  })

  it('Shift-click extends a contiguous range across the visible key order', () => {
    open()
    clickModalKey(0)
    clickModalKey(2, { ctrlKey: false, shiftKey: true })
    expect(modalWidget?.multiSelectedKeys).toEqual(new Set(['0,0', '0,1', '0,2']))
  })

  it('choosing a Row value bulk-applies it to every selected key in one save, each keeping its own col', () => {
    open()
    clickModalKey(0)
    clickModalKey(1, { ctrlKey: true, shiftKey: false })
    pickAxis('row', '2')
    expect(onViewMatrixChange).toHaveBeenCalledTimes(1)
    expect(onViewMatrixChange).toHaveBeenCalledWith({
      '0,0': { row: 2, col: 0 },
      '0,1': { row: 2, col: 1 },
    })
  })

  it('choosing a Col value bulk-applies it to every selected key, each keeping its own row', () => {
    open()
    clickModalKey(0)
    clickModalKey(1, { ctrlKey: true, shiftKey: false })
    pickAxis('col', '4')
    expect(onViewMatrixChange).toHaveBeenCalledWith({
      '0,0': { row: 0, col: 4 },
      '0,1': { row: 0, col: 4 },
    })
  })

  it('does not pass a key fill when no keys collide', () => {
    open()
    expect(modalWidget?.keyColors).toBeUndefined()
  })

  it('flags both colliding physical keys with the duplicate fill, leaving the rest untouched', () => {
    // (0,1)'s override collides with (0,0)'s physical position; (0,2) is
    // unaffected.
    open({ viewMatrix: { '0,1': { row: 0, col: 0 } } })
    expect(modalWidget?.keyColors?.get('0,0')).toBe(KEY_DUPLICATE_COLOR)
    expect(modalWidget?.keyColors?.get('0,1')).toBe(KEY_DUPLICATE_COLOR)
    expect(modalWidget?.keyColors?.has('0,2')).toBe(false)
    expect(editorWidget?.keyColors).toBeUndefined()
  })

  it('clears the duplicate fill once the collision is resolved', () => {
    const { rerender } = open({ viewMatrix: { '0,1': { row: 0, col: 0 } } })
    expect(modalWidget?.keyColors?.size).toBe(2)
    rerender(<KeymapEditor {...defaultProps} viewMatrix={undefined} />)
    expect(modalWidget?.keyColors).toBeUndefined()
  })

  it('does not flag two layout-option alternates sharing a physical position as colliding', () => {
    // Only one of a pair of layout-option alternates is ever visible at a
    // time, but `effectiveCells` is built from the full `layout.keys` list
    // (not the filtered/visible set) and keyed by physical "row,col" — so
    // two alternates occupying the same physical position collapse into a
    // single map entry instead of tripping the duplicate-fill warning.
    const layout = {
      keys: [
        { ...KEY_DEFAULTS, x: 0, row: 0, col: 0, layoutIndex: 0, layoutOption: 0 },
        { ...KEY_DEFAULTS, x: 0, row: 0, col: 0, layoutIndex: 0, layoutOption: 1 },
        makeKey(2, 2),
      ],
    }
    open({ layout })
    expect(modalWidget?.keyColors).toBeUndefined()
  })

  it('View Wires turned on in the modal shows the wires in the modal and, after closing, on the editor', () => {
    const onViewMatrixWiresChange = vi.fn()
    const { rerender } = open({ viewMatrixWires: false, onViewMatrixWiresChange })
    expect(screen.queryByTestId('matrix-wires')).not.toBeInTheDocument()

    fireEvent.click(modal().getByRole('button', { name: 'View Wires' }))
    expect(onViewMatrixWiresChange).toHaveBeenLastCalledWith(true)
    rerender(<KeymapEditor {...defaultProps} viewMatrixWires onViewMatrixWiresChange={onViewMatrixWiresChange} />)
    expect(modal().getByTestId('matrix-wires')).toBeInTheDocument()
    expect(modal().getByRole('button', { name: 'View Wires' })).toHaveAttribute('aria-pressed', 'true')

    fireEvent.click(screen.getByTestId('view-matrix-close'))
    expect(screen.getAllByTestId('matrix-wires')).toHaveLength(1)
    expect(editorWidget?.matrixWires).toBeDefined()
    expect(screen.getByTestId('overlay-view-matrix-status')).toHaveTextContent('common.on')
  })
})
