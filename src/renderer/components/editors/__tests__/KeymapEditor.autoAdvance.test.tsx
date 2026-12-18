// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom

import { useState } from 'react'
import { describe, it, expect, vi, beforeEach } from 'vitest'
import { render, screen, fireEvent, act } from '@testing-library/react'

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string, opts?: Record<string, unknown>) => {
      const map: Record<string, string> = {
        'common.loading': 'Loading...',
        'editor.keymap.layer': `Layer ${opts?.number ?? ''}`,
        'editor.keymap.selectKey': 'Click a key to edit',
      }
      return map[key] ?? key
    },
  }),
}))

vi.mock('../../../hooks/useAppConfig', () => ({
  useAppConfig: () => ({ config: { maxKeymapHistory: 100 }, loading: false, set: () => {} }),
}))

let capturedOnKeyClick: ((key: { row: number; col: number }, maskClicked?: boolean) => void) | undefined
let capturedOnKeyDoubleClick: ((key: { row: number; col: number }, rect: DOMRect, maskClicked?: boolean) => void) | undefined

vi.mock('../../keyboard/KeyboardWidget', () => ({
  KeyboardWidget: (props: {
    onKeyClick?: (key: { row: number; col: number }, maskClicked?: boolean) => void
    onKeyDoubleClick?: (key: { row: number; col: number }, rect: DOMRect, maskClicked?: boolean) => void
  }) => {
    capturedOnKeyClick = props.onKeyClick
    capturedOnKeyDoubleClick = props.onKeyDoubleClick
    return <div data-testid="keyboard-widget">KeyboardWidget</div>
  },
}))

vi.mock('../../keycodes/TabbedKeycodes', () => ({
  TabbedKeycodes: (props: {
    onKeycodeSelect?: (kc: { qmkId: string }) => void
    maskOnly?: boolean
  }) => (
    <div data-testid="tabbed-keycodes" data-mask-only={props.maskOnly ? 'true' : 'false'}>
      <button
        data-testid="kc-a"
        onClick={() => props.onKeycodeSelect?.({ qmkId: 'KC_A' })}
      >
        A
      </button>
      <button
        data-testid="kc-lt"
        onClick={() => props.onKeycodeSelect?.({ qmkId: 'LT(kc)' })}
      >
        LT
      </button>
    </div>
  ),
}))

vi.mock('../../keycodes/KeyPopover', () => ({
  KeyPopover: (props: {
    onKeycodeSelect?: (kc: { qmkId: string }) => void
    onRawKeycodeSelect?: (code: number, advance: boolean) => void
    onClose?: () => void
  }) => {
    return (
      <div data-testid="key-popover">
        <button
          data-testid="popover-kc-a"
          onClick={() => props.onKeycodeSelect?.({ qmkId: 'KC_A' })}
        >
          Popover A
        </button>
        <button
          data-testid="popover-raw-5"
          // `advance: true` mirrors a genuine confirm (Code tab Apply, or
          // a wrapped inner-key pick) — see `KeyPopover`'s `onRawKeycodeSelect`
          // prop doc.
          onClick={() => props.onRawKeycodeSelect?.(5, true)}
        >
          Popover Raw 5
        </button>
      </div>
    )
  },
}))

vi.mock('../../../../shared/keycodes/keycodes', () => ({
  serialize: (code: number) => {
    if (code === 0x4200) return 'LT(2,KC_NO)'
    return `KC_${code}`
  },
  deserialize: (val: string) => {
    if (val === 'KC_A') return 4
    if (val === 'LT(kc)') return 0x4200
    return 0
  },
  isMask: (qmkId: string) => qmkId.startsWith('LT('),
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
  findInnerKeycode: () => undefined,
}))

vi.mock('../../keycodes/ModifierCheckboxStrip', () => ({
  ModifierCheckboxStrip: () => null,
}))

vi.mock('../../../../shared/macro', () => ({
  deserializeAllMacros: () => [],
}))

vi.mock('../TapDanceModal', () => ({ TapDanceModal: () => null }))
vi.mock('../MacroModal', () => ({ MacroModal: () => null }))

import { KeymapEditor } from './keymap-editor-harness'
import type { KleKey } from '../../../../shared/kle/types'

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

// A layout option at layoutIndex 0 with two choices (0/1), each providing a
// distinct key at col 1 — only one of the pair is ever visible at a time,
// mirroring an ISO/ANSI-style split key. Col 0/2 keys have no layoutIndex
// and are always shown.
const makeVariantKey = (col: number, layoutOption: number): KleKey => ({
  ...KEY_DEFAULTS, x: col, col, layoutIndex: 0, layoutOption,
})

const makeLayoutWithVariant = () => ({
  keys: [makeKey(0, 0), makeVariantKey(1, 0), makeVariantKey(2, 1), makeKey(3, 3)],
})

const LAYOUT_LABELS = [['Split', 'Regular', 'Split']]

// Column order a(0,0) < b(0,1) < c(0,2). Overriding c to logical (0,0) ties
// it with a; the physical (row, col) tiebreak in sortKeysByViewMatrix then
// keeps a first, pulling c ahead of the untouched b — see
// view-matrix.test.ts's identical scenario for the ordering rationale.
const REORDERING_VIEW_MATRIX = { '0,2': { row: 0, col: 0 } }

describe('KeymapEditor — auto advance', () => {
  const onSetKey = vi.fn().mockResolvedValue(undefined)
  const onSetEncoder = vi.fn().mockResolvedValue(undefined)

  const mockRect = {
    top: 100, left: 200, bottom: 140, right: 260,
    width: 60, height: 40, x: 200, y: 100, toJSON: () => ({}),
  } as DOMRect

  const defaultProps = {
    layout: makeLayout(),
    layers: 1,
    currentLayer: 0,
    onLayerChange: vi.fn(),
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
  }

  beforeEach(() => {
    vi.clearAllMocks()
    capturedOnKeyClick = undefined
    capturedOnKeyDoubleClick = undefined
  })

  it('advances to next key after keycode selection when autoAdvance is true', async () => {
    render(<KeymapEditor {...defaultProps} autoAdvance={true} />)

    // Select first key
    act(() => capturedOnKeyClick?.({ row: 0, col: 0 }))
    expect(screen.getByText('[0,0]')).toBeInTheDocument()

    // Assign a keycode
    await act(async () => {
      fireEvent.click(screen.getByTestId('kc-a'))
    })

    // Should advance to next key [0,1]
    expect(screen.getByText('[0,1]')).toBeInTheDocument()
  })

  it('does NOT advance to next key when autoAdvance is false', async () => {
    render(<KeymapEditor {...defaultProps} autoAdvance={false} />)

    // Select first key
    act(() => capturedOnKeyClick?.({ row: 0, col: 0 }))
    expect(screen.getByText('[0,0]')).toBeInTheDocument()

    // Assign a keycode
    await act(async () => {
      fireEvent.click(screen.getByTestId('kc-a'))
    })

    // Should stay on the same key [0,0]
    expect(screen.getByText('[0,0]')).toBeInTheDocument()
    expect(screen.queryByText('[0,1]')).not.toBeInTheDocument()
  })

  it('advances by default when autoAdvance prop is omitted', async () => {
    render(<KeymapEditor {...defaultProps} />)

    act(() => capturedOnKeyClick?.({ row: 0, col: 0 }))
    expect(screen.getByText('[0,0]')).toBeInTheDocument()

    await act(async () => {
      fireEvent.click(screen.getByTestId('kc-a'))
    })

    // Default behavior should advance
    expect(screen.getByText('[0,1]')).toBeInTheDocument()
  })

  it('closes the popover instead of advancing past a key with no on-screen element (onKeycodeSelect)', async () => {
    // `KeyboardWidget` is mocked out above (a plain placeholder div), so no
    // real `data-key-pos` element ever exists under `keyboardContentRef` in
    // this file — the popover follow-along's next-key rect lookup always
    // comes up empty here, which is exactly the "next key has no on-screen
    // element" case: a genuine confirm that can't advance closes the
    // popover instead of leaving it stranded open. `selectedKey` itself is
    // untouched by that close. See
    // `useKeymapSelectionHandlers.popoverAdvance.test.ts` for the real
    // advance-with-a-live-DOM behavior.
    render(<KeymapEditor {...defaultProps} autoAdvance={true} />)

    // Double-click to open popover
    act(() => capturedOnKeyDoubleClick?.({ row: 0, col: 0 }, mockRect))
    expect(screen.getByText('[0,0]')).toBeInTheDocument()
    expect(screen.getByTestId('key-popover')).toBeInTheDocument()

    // Select keycode via popover
    await act(async () => {
      fireEvent.click(screen.getByTestId('popover-kc-a'))
    })

    // selectedKey never moves off [0,0] — there's no next-key element to
    // measure a rect from — and the popover closes rather than staying open.
    expect(screen.getByText('[0,0]')).toBeInTheDocument()
    expect(screen.queryByTestId('key-popover')).not.toBeInTheDocument()
  })

  it('closes the popover instead of advancing past a key with no on-screen element (onRawKeycodeSelect)', async () => {
    // Same DOM-less setup as the onKeycodeSelect case above — a raw confirm
    // (advance=true) also closes instead of advancing when the next key
    // has no element to anchor to.
    render(<KeymapEditor {...defaultProps} autoAdvance={true} />)

    // Double-click to open popover
    act(() => capturedOnKeyDoubleClick?.({ row: 0, col: 0 }, mockRect))
    expect(screen.getByText('[0,0]')).toBeInTheDocument()

    // Select raw keycode via popover
    await act(async () => {
      fireEvent.click(screen.getByTestId('popover-raw-5'))
    })

    // Should NOT advance, and the popover should close.
    expect(screen.getByText('[0,0]')).toBeInTheDocument()
    expect(screen.queryByTestId('key-popover')).not.toBeInTheDocument()
  })

  it('does NOT advance to next key when masked keycode is assigned with autoAdvance', async () => {
    render(<KeymapEditor {...defaultProps} autoAdvance={true} />)

    // Select first key
    act(() => capturedOnKeyClick?.({ row: 0, col: 0 }))
    expect(screen.getByText('[0,0]')).toBeInTheDocument()

    // Assign a masked keycode (LT)
    await act(async () => {
      fireEvent.click(screen.getByTestId('kc-lt'))
    })

    // Should stay on the same key [0,0] (not advance to [0,1])
    expect(screen.getByText('[0,0]')).toBeInTheDocument()
    expect(screen.queryByText('[0,1]')).not.toBeInTheDocument()
  })

  it('switches to mask mode after masked keycode is assigned with autoAdvance', async () => {
    // Use a stateful wrapper so keymap updates on setKey
    const Wrapper = () => {
      const [km, setKm] = useState(new Map(defaultProps.keymap))
      return (
        <KeymapEditor
          {...defaultProps}
          keymap={km}
          onSetKey={async (l, r, c, code) => setKm((prev) => new Map(prev).set(`${l},${r},${c}`, code))}
          autoAdvance={true}
        />
      )
    }
    render(<Wrapper />)

    // Select first key
    act(() => capturedOnKeyClick?.({ row: 0, col: 0 }))
    expect(screen.getByText('[0,0]')).toBeInTheDocument()

    // Assign a masked keycode (LT)
    await act(async () => {
      fireEvent.click(screen.getByTestId('kc-lt'))
    })

    // Should stay on [0,0] and switch to mask editing mode
    expect(screen.getByText('[0,0]')).toBeInTheDocument()
    expect(screen.getByTestId('tabbed-keycodes').dataset.maskOnly).toBe('true')
  })

  it('advances to next key after setting inner byte of masked keycode', async () => {
    render(
      <KeymapEditor
        {...defaultProps}
        keymap={new Map([
          ['0,0,0', 0x4200], // LT(2,KC_NO) — a masked keycode
          ['0,0,1', 5],
          ['0,0,2', 6],
        ])}
        autoAdvance={true}
      />,
    )

    // Select first key
    act(() => capturedOnKeyClick?.({ row: 0, col: 0 }, true))
    expect(screen.getByText('[0,0]')).toBeInTheDocument()

    // Assign a basic keycode to the inner byte
    await act(async () => {
      fireEvent.click(screen.getByTestId('kc-a'))
    })

    // Should advance to next key [0,1]
    expect(screen.getByText('[0,1]')).toBeInTheDocument()
  })

  it('calls onSetKey when raw keycode is applied via popover Code tab', async () => {
    render(<KeymapEditor {...defaultProps} autoAdvance={true} />)

    // Double-click to open popover
    act(() => capturedOnKeyDoubleClick?.({ row: 0, col: 0 }, mockRect))

    // Apply raw keycode via popover
    await act(async () => {
      fireEvent.click(screen.getByTestId('popover-raw-5'))
    })

    expect(onSetKey).toHaveBeenCalledWith(0, 0, 0, 5)
  })

  it('advances following the view matrix order when a viewMatrix override is set', async () => {
    render(<KeymapEditor {...defaultProps} autoAdvance={true} viewMatrix={REORDERING_VIEW_MATRIX} />)

    // Select first key (0,0) — its effective position is unaffected by the
    // override (only (0,2) is overridden), so the walk still starts here.
    act(() => capturedOnKeyClick?.({ row: 0, col: 0 }))
    expect(screen.getByText('[0,0]')).toBeInTheDocument()

    await act(async () => {
      fireEvent.click(screen.getByTestId('kc-a'))
    })

    // Physical order would advance to (0,1); the view matrix override pulls
    // (0,2) ahead of it, so the walk lands there instead.
    expect(screen.getByText('[0,2]')).toBeInTheDocument()
  })

  it('skips a layout-option variant hidden by the current selection', async () => {
    render(
      <KeymapEditor
        {...defaultProps}
        layout={makeLayoutWithVariant()}
        layoutLabels={LAYOUT_LABELS}
        packedLayoutOptions={1}
        autoAdvance={true}
      />,
    )

    // Select the always-visible key at (0,0)
    act(() => capturedOnKeyClick?.({ row: 0, col: 0 }))
    expect(screen.getByText('[0,0]')).toBeInTheDocument()

    await act(async () => {
      fireEvent.click(screen.getByTestId('kc-a'))
    })

    // Option 1 is selected, so the variant at col 1 (option 0) is not
    // rendered; Auto Move must skip it and land on the variant at col 2
    // (option 1) instead.
    expect(screen.getByText('[0,2]')).toBeInTheDocument()
    expect(screen.queryByText('[0,1]')).not.toBeInTheDocument()
  })

  it('includes the currently visible layout-option variant in the walk', async () => {
    render(
      <KeymapEditor
        {...defaultProps}
        layout={makeLayoutWithVariant()}
        layoutLabels={LAYOUT_LABELS}
        packedLayoutOptions={0}
        autoAdvance={true}
      />,
    )

    // Select the always-visible key at (0,0)
    act(() => capturedOnKeyClick?.({ row: 0, col: 0 }))
    expect(screen.getByText('[0,0]')).toBeInTheDocument()

    await act(async () => {
      fireEvent.click(screen.getByTestId('kc-a'))
    })

    // Option 0 is selected, so the variant at col 1 is the visible one and
    // is the very next key in the walk.
    expect(screen.getByText('[0,1]')).toBeInTheDocument()
  })

  it('keeps decal and encoder keys excluded from the walk', async () => {
    const layout = {
      keys: [
        makeKey(0, 0),
        { ...KEY_DEFAULTS, x: 1, col: 1, decal: true },
        { ...KEY_DEFAULTS, x: 2, col: 2, encoderIdx: 0 },
        makeKey(3, 3),
      ],
    }

    render(<KeymapEditor {...defaultProps} layout={layout} autoAdvance={true} />)

    act(() => capturedOnKeyClick?.({ row: 0, col: 0 }))
    expect(screen.getByText('[0,0]')).toBeInTheDocument()

    await act(async () => {
      fireEvent.click(screen.getByTestId('kc-a'))
    })

    // The decal (col 1) and encoder (col 2) keys are never selectable — the
    // walk jumps straight to the next real key at col 3.
    expect(screen.getByText('[0,3]')).toBeInTheDocument()
  })
})
