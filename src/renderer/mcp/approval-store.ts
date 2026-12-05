// SPDX-License-Identifier: GPL-2.0-or-later
// The MCP write waiting for the user's approval. run-approved-write.ts asks
// with requestMcpApproval; McpApprovalModal.tsx shows the request and
// settles it. The bridge sends writes one at a time, so at most one request
// waits; a new one settles the previous as rejected.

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
}

/** The i18n keys of the section titles under `mcp.approval.section`. */
export type McpSectionTitle =
  | 'layerNames' | 'fingers' | 'encoders' | 'tapDance' | 'combo' | 'keyOverride'
  | 'altRepeatKey' | 'macros' | 'qmkSettings' | 'layoutOptions'

interface Pending {
  request: McpApprovalRequest
  settle: (approved: boolean) => void
}

let pending: Pending | null = null
const listeners = new Set<() => void>()

function emit(): void {
  for (const listener of listeners) listener()
}

function settle(approved: boolean): void {
  const current = pending
  if (!current) return
  pending = null
  emit()
  current.settle(approved)
}

/** Resolves true when the user approves, false when they reject, close the
 *  modal, or the modal goes away (the keyboard disconnected). */
export function requestMcpApproval(request: McpApprovalRequest): Promise<boolean> {
  settle(false)
  return new Promise<boolean>((resolve) => {
    pending = { request, settle: resolve }
    emit()
  })
}

export function approveMcpRequest(): void {
  settle(true)
}

export function rejectMcpRequest(): void {
  settle(false)
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener)
  return () => listeners.delete(listener)
}

function snapshot(): McpApprovalRequest | null {
  return pending?.request ?? null
}

/** The request waiting for approval, or null. */
export function usePendingMcpApproval(): McpApprovalRequest | null {
  return useSyncExternalStore(subscribe, snapshot)
}
