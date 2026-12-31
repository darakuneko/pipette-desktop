// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom

import { describe, it, expect, vi, beforeEach } from 'vitest'
import { render, screen, fireEvent } from '@testing-library/react'

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string, opts?: Record<string, unknown>) => {
      const map: Record<string, string> = {
        'editor.macro.editTitle': `M${opts?.index ?? ''}`,
        'editor.macro.memoryUsage': `Memory: ${opts?.used} / ${opts?.total} bytes`,
        'editor.macro.addAction': 'Add Action',
        'editor.macro.text': 'Text',
        'editor.macro.record': 'Record',
        'common.save': 'Save',
        'common.close': 'Close',
        'common.revert': 'Revert',
      }
      return map[key] ?? key
    },
  }),
}))

// Mock MacroEditor to verify props are passed through and let tests toggle
// recording/editing state from within the editor subtree.
let capturedInitialMacro: number | undefined
let capturedSizeKnown: boolean | undefined
vi.mock('../MacroEditor', () => ({
  MacroEditor: (props: {
    initialMacro?: number
    macroSizeKnown?: boolean
    onRecordingChange?: (recording: boolean) => void
    onEditingChange?: (editing: boolean) => void
  }) => {
    capturedInitialMacro = props.initialMacro
    capturedSizeKnown = props.macroSizeKnown
    return (
      <div data-testid="editor-macro">
        <button
          type="button"
          data-testid="mock-record-toggle"
          onClick={() => props.onRecordingChange?.(true)}
        >
          start recording
        </button>
        <button
          type="button"
          data-testid="mock-edit-toggle"
          onClick={() => props.onEditingChange?.(true)}
        >
          start editing
        </button>
      </div>
    )
  },
}))

import { MacroModal } from '../MacroModal'

describe('MacroModal', () => {
  const defaultProps = {
    index: 3,
    macroCount: 16,
    macroBufferSize: 512,
    macroBuffer: [0],
    vialProtocol: 9,
    onSaveMacros: vi.fn().mockResolvedValue(undefined),
    onClose: vi.fn(),
  }

  beforeEach(() => {
    vi.clearAllMocks()
    capturedInitialMacro = undefined
  })

  it('renders with correct title', () => {
    render(<MacroModal {...defaultProps} />)
    expect(screen.getByText('M3')).toBeInTheDocument()
  })

  it('renders MacroEditor with initialMacro', () => {
    render(<MacroModal {...defaultProps} />)
    expect(screen.getByTestId('editor-macro')).toBeInTheDocument()
    expect(capturedInitialMacro).toBe(3)
  })

  it('passes on whether the macro size is that of a keyboard', () => {
    render(<MacroModal {...defaultProps} macroSizeKnown={false} />)
    expect(capturedSizeKnown).toBe(false)
  })

  it('calls onClose when clicking backdrop', () => {
    render(<MacroModal {...defaultProps} />)
    fireEvent.click(screen.getByTestId('macro-modal-backdrop'))
    expect(defaultProps.onClose).toHaveBeenCalledOnce()
  })

  it('does NOT close when clicking inside the modal', () => {
    render(<MacroModal {...defaultProps} />)
    fireEvent.click(screen.getByTestId('macro-modal'))
    expect(defaultProps.onClose).not.toHaveBeenCalled()
  })

  it('closes modal on Escape key', () => {
    render(<MacroModal {...defaultProps} />)
    fireEvent.keyDown(window, { key: 'Escape' })
    expect(defaultProps.onClose).toHaveBeenCalled()
  })

  it('calls onClose when clicking Close button', () => {
    render(<MacroModal {...defaultProps} />)
    fireEvent.click(screen.getByTestId('macro-modal-close'))
    expect(defaultProps.onClose).toHaveBeenCalledOnce()
  })

  it('hides Close button while recording', () => {
    render(<MacroModal {...defaultProps} />)
    expect(screen.getByTestId('macro-modal-close')).toBeInTheDocument()
    fireEvent.click(screen.getByTestId('mock-record-toggle'))
    expect(screen.queryByTestId('macro-modal-close')).not.toBeInTheDocument()
  })

  it('does not close on backdrop click while recording', () => {
    render(<MacroModal {...defaultProps} />)
    fireEvent.click(screen.getByTestId('mock-record-toggle'))
    fireEvent.click(screen.getByTestId('macro-modal-backdrop'))
    expect(defaultProps.onClose).not.toHaveBeenCalled()
  })

  it('does not close on Escape while recording', () => {
    render(<MacroModal {...defaultProps} />)
    fireEvent.click(screen.getByTestId('mock-record-toggle'))
    fireEvent.keyDown(window, { key: 'Escape' })
    expect(defaultProps.onClose).not.toHaveBeenCalled()
  })

  it('does not close on Escape while MacroEditor is in edit mode', () => {
    render(<MacroModal {...defaultProps} />)
    fireEvent.click(screen.getByTestId('mock-edit-toggle'))
    fireEvent.keyDown(window, { key: 'Escape' })
    expect(defaultProps.onClose).not.toHaveBeenCalled()
  })
})
