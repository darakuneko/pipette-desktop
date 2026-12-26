// SPDX-License-Identifier: GPL-2.0-or-later
// The MCP write waiting for the user's approval. run-approved-write.ts asks
// with requestMcpApproval; McpApprovalModal.tsx shows the request and
// settles it. Once approved, the request stays shown as "applying" (the
// modal blocks the window) until the runner calls endMcpApproval. With
// auto-approve on, a request is shown as applying from the start. At most
// one request is shown: a new one supersedes the one still waiting.

import { useSyncExternalStore } from 'react'

export interface McpKeyChange { layer: number; row: number; col: number; before: string; after: string }
export interface McpValueChange { label: string; before: string; after: string }

/** What the modal lists. Every list holds only what changes. */
export interface McpApprovalRequest {
  tool: string
  keys?: McpKeyChange[]
  /** Layer names, finger assignments, entries, macros, QMK settings, …:
   *  one section per group, in order. */
  sections?: { title: McpSectionTitle; changes: McpValueChange[] }[]
  /** A backup is saved before the write: the modal shows where it lives. */
  backup: boolean
  /** A caution the modal shows above the buttons. */
  caution?: McpCaution
}

/** The i18n keys of the cautions under `mcp.approval.caution`. */
export type McpCaution = 'tappingTerm'

/** The i18n keys of the section titles under `mcp.approval.section`. */
export type McpSectionTitle =
  | 'layerNames' | 'fingers' | 'encoders' | 'tapDance' | 'combo' | 'keyOverride'
  | 'altRepeatKey' | 'macros' | 'qmkSettings' | 'layoutOptions' | 'layoutKeys' | 'lighting'

/** How a request ended: approved (by the user or by auto-approve),
 *  rejected by the user, replaced by a newer request, dropped with the
 *  connected view (the keyboard disconnected), or cancelled by the runner
 *  (the client stopped waiting or the time ran out). */
export type McpApprovalOutcome = 'approved' | 'rejected' | 'superseded' | 'disconnected' | 'cancelled'

export interface McpApprovalView {
  /** Distinct for each request shown. */
  id: number
  request: McpApprovalRequest
  /** Approved and being written. */
  applying: boolean
  /** Approved without asking (auto-approve). */
  auto: boolean
}

interface Pending {
  view: McpApprovalView
  /** Null once settled (while applying). */
  settle: ((outcome: McpApprovalOutcome) => void) | null
}

let pending: Pending | null = null
let lastId = 0
const listeners = new Set<() => void>()

function emit(): void {
  for (const listener of listeners) listener()
}

/** Settles the waiting request with `outcome`; `approved` keeps it shown
 *  as applying, anything else removes it. */
function settle(outcome: McpApprovalOutcome): void {
  const current = pending
  if (!current?.settle) return
  const resolve = current.settle
  pending = outcome === 'approved' ? { view: { ...current.view, applying: true }, settle: null } : null
  emit()
  resolve(outcome)
}

/** Shows `request` and resolves with how it ended. An aborted `signal`
 *  ends it as cancelled. With `autoApprove` it is approved at once and shown
 *  as applying. */
export function requestMcpApproval(
  request: McpApprovalRequest,
  signal?: AbortSignal,
  autoApprove = false,
): Promise<McpApprovalOutcome> {
  settle('superseded')
  if (signal?.aborted) return Promise.resolve('cancelled')
  const view: McpApprovalView = { id: ++lastId, request, applying: autoApprove, auto: autoApprove }
  if (autoApprove) {
    pending = { view, settle: null }
    emit()
    return Promise.resolve('approved')
  }
  return new Promise<McpApprovalOutcome>((resolve) => {
    const entry: Pending = { view, settle: resolve }
    pending = entry
    signal?.addEventListener('abort', () => {
      if (pending === entry) settle('cancelled')
    }, { once: true })
    emit()
  })
}

/** The approved request finished (written or failed): the modal closes. */
export function endMcpApproval(): void {
  if (!pending || pending.settle) return
  pending = null
  emit()
}

export function approveMcpRequest(): void {
  settle('approved')
}

export function rejectMcpRequest(): void {
  settle('rejected')
}

/** The connected view went away with the modal. */
export function dropMcpRequest(): void {
  settle('disconnected')
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener)
  return () => listeners.delete(listener)
}

function snapshot(): McpApprovalView | null {
  return pending?.view ?? null
}

/** The request waiting for approval or being applied, or null. */
export function usePendingMcpApproval(): McpApprovalView | null {
  return useSyncExternalStore(subscribe, snapshot)
}
