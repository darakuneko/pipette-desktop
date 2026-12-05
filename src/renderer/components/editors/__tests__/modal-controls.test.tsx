// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom

import { describe, it, expect } from 'vitest'
import { render, screen } from '@testing-library/react'
import { SettingsToggleRow } from '../modal-controls'

describe('SettingsToggleRow', () => {
  it.each([undefined, false])('keeps the switch from shrinking beside a long detail (disabled=%s)', (disabled) => {
    render(
      <SettingsToggleRow
        rowTestId="row"
        toggleTestId="toggle"
        label="Label"
        description="Description"
        detail={'/a/very/long/path/'.repeat(20)}
        on
        onToggle={() => {}}
        disabled={disabled}
      />,
    )
    expect(screen.getByTestId('toggle').className.split(' ')).toContain('shrink-0')
  })
})
