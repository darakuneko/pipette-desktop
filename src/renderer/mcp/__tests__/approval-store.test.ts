// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom

import { afterEach, describe, expect, it } from 'vitest'
import { act, renderHook } from '@testing-library/react'
import {
  endMcpApproval,
  rejectMcpRequest,
  requestMcpApproval,
  usePendingMcpApproval,
  type McpApprovalRequest,
} from '../approval-store'

const REQUEST: McpApprovalRequest = { tool: 'set_keys', keys: [], backup: true }

afterEach(() => {
  act(() => {
    rejectMcpRequest()
    endMcpApproval()
  })
})

const view = () => renderHook(() => usePendingMcpApproval()).result

describe('requestMcpApproval', () => {
  it('waits for the user unless auto-approve is on', () => {
    const shown = view()
    act(() => { void requestMcpApproval(REQUEST) })
    expect(shown.current).toMatchObject({ applying: false, auto: false })
  })

  it('shows an auto-approved request as applying from the start', async () => {
    const shown = view()
    let answer!: Promise<string>
    act(() => { answer = requestMcpApproval(REQUEST, undefined, true) })
    expect(shown.current).toMatchObject({ request: REQUEST, applying: true, auto: true })
    await expect(answer).resolves.toBe('approved')
    act(() => endMcpApproval())
    expect(shown.current).toBeNull()
  })

  it('does not auto-approve a request already aborted', async () => {
    const shown = view()
    const controller = new AbortController()
    controller.abort()
    await expect(requestMcpApproval(REQUEST, controller.signal, true)).resolves.toBe('cancelled')
    expect(shown.current).toBeNull()
  })

  it('supersedes a waiting request with an auto-approved one', async () => {
    let first!: Promise<string>
    let second!: Promise<string>
    act(() => {
      first = requestMcpApproval(REQUEST)
      second = requestMcpApproval(REQUEST, undefined, true)
    })
    await expect(first).resolves.toBe('superseded')
    await expect(second).resolves.toBe('approved')
  })

  it('gives each request shown an id of its own', () => {
    const shown = view()
    act(() => { void requestMcpApproval(REQUEST) })
    const first = shown.current?.id
    act(() => { void requestMcpApproval(REQUEST) })
    expect(shown.current?.id).not.toBe(first)
  })
})
