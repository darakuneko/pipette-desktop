// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom

import { describe, it, expect, vi } from 'vitest'
import { render, screen, fireEvent } from '@testing-library/react'
import { useState } from 'react'
import { UpwardSelect } from '../UpwardSelect'

const OPTIONS = [
  { id: 'qwerty', name: 'QWERTY' },
  { id: 'eucalyn-id', name: 'Eucalyn' },
]

describe('UpwardSelect', () => {
  it('renders the selected option\'s own name in the trigger', () => {
    render(<UpwardSelect value="eucalyn-id" onChange={vi.fn()} options={OPTIONS} aria-label="Keyboard Layout" />)
    expect(screen.getByRole('combobox', { name: 'Keyboard Layout' })).toHaveTextContent('Eucalyn')
  })

  it('falls back to the raw value when the selected id has no matching option', () => {
    render(<UpwardSelect value="unknown-id" onChange={vi.fn()} options={OPTIONS} aria-label="Keyboard Layout" />)
    expect(screen.getByRole('combobox', { name: 'Keyboard Layout' })).toHaveTextContent('unknown-id')
  })

  it('calls onChange with the picked option id and closes the dropdown', () => {
    const onChange = vi.fn()
    render(<UpwardSelect value="qwerty" onChange={onChange} options={OPTIONS} aria-label="Keyboard Layout" />)
    fireEvent.click(screen.getByRole('combobox', { name: 'Keyboard Layout' }))
    fireEvent.mouseDown(screen.getByRole('option', { name: 'Eucalyn' }))
    expect(onChange).toHaveBeenCalledWith('eucalyn-id')
  })

  it('does not render a tag column when no option carries one (other call sites unaffected)', () => {
    render(<UpwardSelect value="qwerty" onChange={vi.fn()} options={OPTIONS} aria-label="Keyboard Layout" />)
    fireEvent.click(screen.getByRole('combobox', { name: 'Keyboard Layout' }))
    expect(screen.getByRole('listbox').textContent).toBe('QWERTYEucalyn')
  })

  describe('per-option tag', () => {
    const TAGGED_OPTIONS = [
      { id: 'astarte', name: 'Astarte', tag: { label: 'Write', variant: 'accent' as const } },
      { id: 'mac', name: 'mac', tag: { label: 'View', variant: 'secondary' as const } },
      { id: 'plain', name: 'Plain' },
    ]

    it('renders each option\'s own tag next to its name, leaving untagged options bare', () => {
      render(<UpwardSelect value="astarte" onChange={vi.fn()} options={TAGGED_OPTIONS} aria-label="Keyboard Layout" />)
      fireEvent.click(screen.getByRole('combobox', { name: 'Keyboard Layout' }))
      const options = screen.getAllByRole('option')
      expect(options[0]).toHaveTextContent('AstarteWrite')
      expect(options[1]).toHaveTextContent('macView')
      expect(options[2]).toHaveTextContent('Plain')
      expect(options[2]).not.toHaveTextContent('Write')
      expect(options[2]).not.toHaveTextContent('View')
    })

    it('styles an accent-variant tag with the accent token and a secondary-variant tag with the secondary token', () => {
      render(<UpwardSelect value="astarte" onChange={vi.fn()} options={TAGGED_OPTIONS} aria-label="Keyboard Layout" />)
      fireEvent.click(screen.getByRole('combobox', { name: 'Keyboard Layout' }))
      expect(screen.getByText('Write').className).toContain('text-accent')
      expect(screen.getByText('View').className).toContain('text-content-secondary')
    })

    it('keeps the closed trigger showing only the selected name, never its tag', () => {
      render(<UpwardSelect value="astarte" onChange={vi.fn()} options={TAGGED_OPTIONS} aria-label="Keyboard Layout" />)
      const trigger = screen.getByRole('combobox', { name: 'Keyboard Layout' })
      expect(trigger).toHaveTextContent('Astarte')
      expect(trigger).not.toHaveTextContent('Write')
    })
  })

  describe('triggerName override', () => {
    const DEFAULT_SUFFIXED_OPTIONS = [
      { id: 'qwerty', name: 'QWERTY (Default)' },
      { id: 'eucalyn-id', name: 'Eucalyn' },
    ]

    it('shows the override on the closed trigger while the dropdown option keeps its own name', () => {
      render(
        <UpwardSelect
          value="qwerty"
          onChange={vi.fn()}
          options={DEFAULT_SUFFIXED_OPTIONS}
          aria-label="Keyboard Layout"
          triggerName="QWERTY"
        />,
      )
      const trigger = screen.getByRole('combobox', { name: 'Keyboard Layout' })
      expect(trigger).toHaveTextContent('QWERTY')
      expect(trigger).not.toHaveTextContent('QWERTY (Default)')

      fireEvent.click(trigger)
      expect(screen.getByRole('option', { name: 'QWERTY (Default)' })).toBeTruthy()
    })

    it('falls back to the matching option\'s own name when no override is passed', () => {
      render(
        <UpwardSelect
          value="qwerty"
          onChange={vi.fn()}
          options={DEFAULT_SUFFIXED_OPTIONS}
          aria-label="Keyboard Layout"
        />,
      )
      expect(screen.getByRole('combobox', { name: 'Keyboard Layout' })).toHaveTextContent('QWERTY (Default)')
    })
  })

  describe('footer overflow', () => {
    it('truncates the trigger label to one line instead of wrapping when the footer runs out of room', () => {
      render(<UpwardSelect value="eucalyn-id" onChange={vi.fn()} options={OPTIONS} aria-label="Keyboard Layout" />)
      const trigger = screen.getByRole('combobox', { name: 'Keyboard Layout' })
      expect(trigger.className).toContain('min-w-16')
      const label = trigger.querySelector('span')
      expect(label?.className).toContain('truncate')
      expect(label?.className).toContain('min-w-0')
      expect(label?.className).toContain('flex-1')
    })

    it('keeps the chevron icon shrink-0 so truncation never swallows it', () => {
      render(<UpwardSelect value="eucalyn-id" onChange={vi.fn()} options={OPTIONS} aria-label="Keyboard Layout" />)
      const trigger = screen.getByRole('combobox', { name: 'Keyboard Layout' })
      const chevron = trigger.querySelector('svg')
      expect(chevron?.getAttribute('class')).toContain('shrink-0')
    })
  })

  describe('disabled, open state and Escape', () => {
    it('does not open while disabled', () => {
      render(<UpwardSelect value="qwerty" onChange={vi.fn()} options={OPTIONS} aria-label="Row" disabled />)
      const trigger = screen.getByRole('combobox', { name: 'Row' })
      expect(trigger).toBeDisabled()
      fireEvent.click(trigger)
      expect(screen.queryByRole('listbox')).not.toBeInTheDocument()
    })

    it('closes an open list when it becomes disabled', () => {
      const { rerender } = render(<UpwardSelect value="qwerty" onChange={vi.fn()} options={OPTIONS} aria-label="Row" />)
      fireEvent.click(screen.getByRole('combobox', { name: 'Row' }))
      expect(screen.getByRole('listbox')).toBeInTheDocument()
      rerender(<UpwardSelect value="qwerty" onChange={vi.fn()} options={OPTIONS} aria-label="Row" disabled />)
      expect(screen.queryByRole('listbox')).not.toBeInTheDocument()
    })

    it('puts the test id on the trigger and the list', () => {
      render(<UpwardSelect value="qwerty" onChange={vi.fn()} options={OPTIONS} aria-label="Row" testId="axis" />)
      fireEvent.click(screen.getByTestId('axis'))
      expect(screen.getByTestId('axis-listbox')).toHaveAttribute('role', 'listbox')
    })

    it('closes an open list on Escape at the trigger and stops it there', () => {
      render(<UpwardSelect value="qwerty" onChange={vi.fn()} options={OPTIONS} aria-label="Row" />)
      const trigger = screen.getByRole('combobox', { name: 'Row' })
      fireEvent.click(trigger)
      const seen = vi.fn()
      window.addEventListener('keydown', seen)
      fireEvent.keyDown(trigger, { key: 'Escape' })
      window.removeEventListener('keydown', seen)
      expect(screen.queryByRole('listbox')).not.toBeInTheDocument()
      expect(seen).not.toHaveBeenCalled()
    })

    it('leaves Escape on a closed trigger to other handlers', () => {
      render(<UpwardSelect value="qwerty" onChange={vi.fn()} options={OPTIONS} aria-label="Row" />)
      const seen = vi.fn()
      window.addEventListener('keydown', seen)
      fireEvent.keyDown(screen.getByRole('combobox', { name: 'Row' }), { key: 'Escape' })
      window.removeEventListener('keydown', seen)
      expect(seen).toHaveBeenCalled()
      expect(seen.mock.calls[0][0].defaultPrevented).toBe(false)
    })
  })

  describe('keyboard (select-only combobox)', () => {
    const THREE = [
      { id: 'a', name: 'Alpha' },
      { id: 'b', name: 'Bravo' },
      { id: 'c', name: 'Charlie' },
    ]
    const trigger = (name = 'Row') => screen.getByRole('combobox', { name })
    const active = () => {
      const id = trigger().getAttribute('aria-activedescendant')
      return id ? document.getElementById(id) : null
    }

    function Controlled({ initial = 'b', onChange = vi.fn() }: { initial?: string; onChange?: (v: string) => void }) {
      const [value, setValue] = useState(initial)
      return (
        <UpwardSelect
          value={value}
          onChange={(v) => { onChange(v); setValue(v) }}
          options={THREE}
          aria-label="Row"
        />
      )
    }

    it('links the trigger to its list and the active option while open', () => {
      render(<Controlled />)
      expect(trigger()).toHaveAttribute('aria-expanded', 'false')
      expect(trigger()).not.toHaveAttribute('aria-activedescendant')
      fireEvent.keyDown(trigger(), { key: 'ArrowDown' })
      const list = screen.getByRole('listbox')
      expect(trigger()).toHaveAttribute('aria-expanded', 'true')
      expect(trigger()).toHaveAttribute('aria-controls', list.id)
      expect(list.id).not.toBe('')
      expect(active()).toBe(screen.getByRole('option', { name: 'Bravo' }))
      expect(new Set(screen.getAllByRole('option').map((o) => o.id)).size).toBe(3)
    })

    it.each(['ArrowDown', 'ArrowUp', 'Enter', ' '])('opens on %j with the current value active', (key) => {
      render(<Controlled initial="c" />)
      fireEvent.keyDown(trigger(), { key })
      expect(screen.getByRole('listbox')).toBeInTheDocument()
      expect(active()).toHaveTextContent('Charlie')
    })

    it.each([['Home', 'Alpha'], ['End', 'Charlie']])('opens on %j with that end of the list active', (key, name) => {
      render(<Controlled initial="b" />)
      expect(fireEvent.keyDown(trigger(), { key })).toBe(false)
      expect(screen.getByRole('listbox')).toBeInTheDocument()
      expect(active()).toHaveTextContent(name)
    })

    it('falls back to the first option when the value is blank or unknown', () => {
      const { unmount } = render(<UpwardSelect value="" onChange={vi.fn()} options={THREE} aria-label="Row" triggerName="—" />)
      fireEvent.keyDown(trigger(), { key: 'ArrowDown' })
      expect(active()).toHaveTextContent('Alpha')
      unmount()
      render(<UpwardSelect value="zz" onChange={vi.fn()} options={THREE} aria-label="Row" />)
      fireEvent.keyDown(trigger(), { key: 'Enter' })
      expect(active()).toHaveTextContent('Alpha')
    })

    it('moves with the arrows (clamped), jumps with Home/End and highlights the active option', () => {
      render(<Controlled initial="a" />)
      fireEvent.keyDown(trigger(), { key: 'ArrowDown' })
      fireEvent.keyDown(trigger(), { key: 'ArrowDown' })
      expect(active()).toHaveTextContent('Bravo')
      expect(active()?.className).toContain('bg-surface-hover')
      fireEvent.keyDown(trigger(), { key: 'ArrowDown' })
      fireEvent.keyDown(trigger(), { key: 'ArrowDown' })
      expect(active()).toHaveTextContent('Charlie')
      fireEvent.keyDown(trigger(), { key: 'Home' })
      expect(active()).toHaveTextContent('Alpha')
      fireEvent.keyDown(trigger(), { key: 'ArrowUp' })
      expect(active()).toHaveTextContent('Alpha')
      fireEvent.keyDown(trigger(), { key: 'End' })
      expect(active()).toHaveTextContent('Charlie')
    })

    it('scrolls the active option into view on keys, not on hover', () => {
      const scroll = vi.fn()
      const original = Element.prototype.scrollIntoView
      Element.prototype.scrollIntoView = scroll
      try {
        render(<Controlled initial="a" />)
        fireEvent.keyDown(trigger(), { key: 'ArrowDown' })
        fireEvent.keyDown(trigger(), { key: 'End' })
        expect(scroll.mock.contexts.at(-1)).toBe(screen.getByRole('option', { name: 'Charlie' }))
        scroll.mockClear()
        fireEvent.mouseEnter(screen.getByRole('option', { name: 'Bravo' }))
        expect(active()).toHaveTextContent('Bravo')
        expect(scroll).not.toHaveBeenCalled()
      } finally {
        Element.prototype.scrollIntoView = original
      }
    })

    it.each(['Enter', ' '])('%j picks the active option and closes', (key) => {
      const onChange = vi.fn()
      render(<Controlled initial="a" onChange={onChange} />)
      fireEvent.keyDown(trigger(), { key: 'ArrowDown' })
      fireEvent.keyDown(trigger(), { key: 'ArrowDown' })
      fireEvent.keyDown(trigger(), { key })
      expect(onChange).toHaveBeenCalledWith('b')
      expect(screen.queryByRole('listbox')).not.toBeInTheDocument()
      expect(trigger()).toHaveTextContent('Bravo')
    })

    it('cancels the default of Enter/Space so no native click reopens the list after a pick', () => {
      render(<Controlled initial="a" />)
      expect(fireEvent.keyDown(trigger(), { key: 'ArrowDown' })).toBe(false)
      expect(fireEvent.keyDown(trigger(), { key: 'Enter' })).toBe(false)
      expect(screen.queryByRole('listbox')).not.toBeInTheDocument()
      fireEvent.keyDown(trigger(), { key: 'ArrowDown' })
      expect(fireEvent.keyDown(trigger(), { key: ' ' })).toBe(false)
      // A button fires its click on Space's keyup.
      expect(fireEvent.keyUp(trigger(), { key: ' ' })).toBe(false)
      expect(screen.queryByRole('listbox')).not.toBeInTheDocument()
    })

    it.each(['Enter', ' '])('a held %j opens once and never picks, cancelling the repeats', (key) => {
      const onChange = vi.fn()
      render(<Controlled initial="a" onChange={onChange} />)
      const seen = vi.fn((e: KeyboardEvent) => e.defaultPrevented)
      window.addEventListener('keydown', seen)
      fireEvent.keyDown(trigger(), { key })
      expect(fireEvent.keyDown(trigger(), { key, repeat: true })).toBe(false)
      expect(fireEvent.keyDown(trigger(), { key, repeat: true })).toBe(false)
      window.removeEventListener('keydown', seen)
      expect(screen.getByRole('listbox')).toBeInTheDocument()
      expect(onChange).not.toHaveBeenCalled()
      expect(seen.mock.results.map((r) => r.value)).toEqual([true, true, true])
    })

    it.each(['Enter', ' '])('a repeated %j does not open a closed list', (key) => {
      render(<Controlled initial="a" />)
      expect(fireEvent.keyDown(trigger(), { key, repeat: true })).toBe(false)
      expect(screen.queryByRole('listbox')).not.toBeInTheDocument()
    })

    it('a held arrow keeps moving the active option', () => {
      render(<Controlled initial="a" />)
      fireEvent.keyDown(trigger(), { key: 'ArrowDown' })
      fireEvent.keyDown(trigger(), { key: 'ArrowDown', repeat: true })
      fireEvent.keyDown(trigger(), { key: 'ArrowDown', repeat: true })
      expect(active()).toHaveTextContent('Charlie')
    })

    it('Escape closes without picking', () => {
      const onChange = vi.fn()
      render(<Controlled initial="a" onChange={onChange} />)
      fireEvent.keyDown(trigger(), { key: 'ArrowDown' })
      fireEvent.keyDown(trigger(), { key: 'ArrowDown' })
      fireEvent.keyDown(trigger(), { key: 'Escape' })
      expect(screen.queryByRole('listbox')).not.toBeInTheDocument()
      expect(onChange).not.toHaveBeenCalled()
    })

    it('Tab closes the list without picking and keeps its default (focus moves on)', () => {
      const onChange = vi.fn()
      render(<Controlled initial="a" onChange={onChange} />)
      fireEvent.keyDown(trigger(), { key: 'ArrowDown' })
      expect(fireEvent.keyDown(trigger(), { key: 'Tab' })).toBe(true)
      expect(screen.queryByRole('listbox')).not.toBeInTheDocument()
      expect(onChange).not.toHaveBeenCalled()
    })

    it('reaches window listeners with the keys it handles already cancelled, open or closed', () => {
      render(<Controlled />)
      const seen = vi.fn((e: KeyboardEvent) => e.defaultPrevented)
      window.addEventListener('keydown', seen)
      fireEvent.keyDown(trigger(), { key: 'Enter' })
      fireEvent.keyDown(trigger(), { key: 'ArrowDown' })
      fireEvent.keyDown(trigger(), { key: 'Enter' })
      window.removeEventListener('keydown', seen)
      expect(seen.mock.results.map((r) => r.value)).toEqual([true, true, true])
    })
  })

  describe('mouse and focus', () => {
    it('ignores a right or middle press on an option', () => {
      const onChange = vi.fn()
      render(<UpwardSelect value="qwerty" onChange={onChange} options={OPTIONS} aria-label="Row" />)
      fireEvent.click(screen.getByRole('combobox', { name: 'Row' }))
      fireEvent.mouseDown(screen.getByRole('option', { name: 'Eucalyn' }), { button: 2 })
      fireEvent.mouseDown(screen.getByRole('option', { name: 'Eucalyn' }), { button: 1 })
      expect(onChange).not.toHaveBeenCalled()
      expect(screen.getByRole('listbox')).toBeInTheDocument()
    })

    it('closes when the trigger loses focus, so only one list is open at a time', () => {
      render(
        <>
          <UpwardSelect value="qwerty" onChange={vi.fn()} options={OPTIONS} aria-label="Row" />
          <UpwardSelect value="qwerty" onChange={vi.fn()} options={OPTIONS} aria-label="Col" />
        </>,
      )
      const row = screen.getByRole('combobox', { name: 'Row' })
      const col = screen.getByRole('combobox', { name: 'Col' })
      row.focus()
      fireEvent.keyDown(row, { key: 'ArrowDown' })
      expect(screen.getAllByRole('listbox')).toHaveLength(1)
      col.focus()
      fireEvent.keyDown(col, { key: 'ArrowDown' })
      expect(screen.getAllByRole('listbox')).toHaveLength(1)
      expect(row).toHaveAttribute('aria-expanded', 'false')
      expect(col).toHaveAttribute('aria-expanded', 'true')
    })

    it('a click that opens the list focuses the trigger; Escape then closes only the list', () => {
      render(
        <>
          <button type="button">Elsewhere</button>
          <UpwardSelect value="qwerty" onChange={vi.fn()} options={OPTIONS} aria-label="Row" />
        </>,
      )
      const row = screen.getByRole('combobox', { name: 'Row' })
      screen.getByRole('button', { name: 'Elsewhere' }).focus()
      fireEvent.click(row)
      expect(document.activeElement).toBe(row)
      fireEvent.keyDown(document.activeElement as Element, { key: 'Escape' })
      expect(screen.queryByRole('listbox')).not.toBeInTheDocument()
      expect(document.activeElement).toBe(row)
    })

    it('a press on the list keeps the trigger focused', () => {
      render(<UpwardSelect value="qwerty" onChange={vi.fn()} options={OPTIONS} aria-label="Row" />)
      fireEvent.click(screen.getByRole('combobox', { name: 'Row' }))
      expect(fireEvent.mouseDown(screen.getByRole('listbox'))).toBe(false)
    })
  })
})
