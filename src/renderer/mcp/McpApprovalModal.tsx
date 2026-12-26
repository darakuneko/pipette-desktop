// SPDX-License-Identifier: GPL-2.0-or-later
// The approval of an MCP write (approval-store.ts): what the client asks
// to change, before and after, and the backup note. Approve writes;
// Reject, the close button and Escape reject. A click outside it does
// nothing, so a stray click cannot reject a write. After Approve
// it stays open as "applying", its buttons disabled, until the write ends,
// so the window cannot be used meanwhile. AppModals mounts it with the
// connected view, so a disconnect unmounts it and a waiting request ends
// as disconnected.
//
// The auto-approve button approves and turns `mcpAutoApprove` on; the
// checkbox under it (`mcpHideAutoApproveButton`) takes both out of later
// requests. An auto-approved request only shows what is being applied,
// with nothing to answer.
//
// It renders into document.body, after every other modal: it sits above
// them (z-60) and, while waiting, takes Escape in the capture phase, so
// another open modal does not close with it. While applying it drops below
// the unlock dialog (z-40 under its z-50) whenever that is open: the write
// may wait for the unlock.

import { useEffect, useState } from 'react'
import { createPortal } from 'react-dom'
import { useTranslation } from 'react-i18next'
import { useAppConfig } from '../hooks/useAppConfig'
import { useLatestRef } from '../hooks/use-latest-ref'
import { useEscapeCloseCapture } from '../hooks/useEscapeClose'
import { ModalCloseButton } from '../components/editors/ModalCloseButton'
import { BTN_PRIMARY, BTN_SECONDARY } from '../constants/ui-tokens'
import { showMcpWindow } from './show-window'
import {
  approveMcpRequest,
  dropMcpRequest,
  rejectMcpRequest,
  usePendingMcpApproval,
  type McpApprovalView,
  type McpValueChange,
} from './approval-store'

/** Rows listed per section; the rest are counted. */
export const MAX_ROWS = 200

function ChangeTable({ title, rows }: { title: string; rows: McpValueChange[] }) {
  const { t } = useTranslation()
  const shown = rows.slice(0, MAX_ROWS)
  const value = (text: string) => text === '' ? t('mcp.approval.none') : text
  return (
    <section className="mt-4" data-testid="mcp-approval-section">
      <h4 className="mb-1 text-sm font-semibold text-content">{title}</h4>
      <table className="w-full text-xs">
        <thead>
          <tr className="text-left text-content-secondary">
            <th className="py-1 pr-2 font-medium" />
            <th className="py-1 pr-2 font-medium">{t('mcp.approval.before')}</th>
            <th className="py-1 font-medium">{t('mcp.approval.after')}</th>
          </tr>
        </thead>
        <tbody>
          {shown.map((row, i) => (
            <tr key={i} className="border-t border-edge-subtle align-top">
              <td className="py-1 pr-2 text-content-secondary">{row.label}</td>
              <td className="break-all py-1 pr-2 font-mono text-content-secondary">{value(row.before)}</td>
              <td className="break-all py-1 font-mono text-content">{value(row.after)}</td>
            </tr>
          ))}
        </tbody>
      </table>
      {rows.length > shown.length && (
        <p className="mt-1 text-xs text-content-muted">{t('mcp.approval.more', { count: rows.length - shown.length })}</p>
      )}
    </section>
  )
}

function ApprovalDialog({ view: { request, applying, auto }, unlockDialogOpen }: { view: McpApprovalView; unlockDialogOpen: boolean }) {
  const { t } = useTranslation()
  const { config, set } = useAppConfig()
  // Taken when the request opens: checking the box keeps the button and the
  // box in this modal, so it can be unchecked.
  const [offerAuto] = useState(() => !auto && config.mcpHideAutoApproveButton !== true)
  const approveAlways = () => {
    set('mcpAutoApprove', true)
    approveMcpRequest()
  }
  useEscapeCloseCapture(rejectMcpRequest, !applying)
  const waitsForUnlock = applying && unlockDialogOpen
  // The dialog needs the user, and an auto-approved write leaves the window
  // where it was. Here rather than where the runner asks for the unlock: the
  // keyboard may lock itself later, and the write then opens the dialog.
  useEffect(() => {
    if (waitsForUnlock) void showMcpWindow()
  }, [waitsForUnlock])
  const keyRows: McpValueChange[] = (request.keys ?? []).map((k) => ({
    label: t('mcp.approval.key', { layer: k.layer, row: k.row, col: k.col }),
    before: k.before,
    after: k.after,
  }))
  return (
    <div
      className={`fixed inset-0 ${waitsForUnlock ? 'z-40' : 'z-60'} flex items-center justify-center bg-black/50`}
      data-testid="mcp-approval-backdrop"
      // Clicks in or around the modal must not reach click-outside handlers
      // of the page underneath (such as the macro editor's window listener).
      onClick={(e) => e.stopPropagation()}
    >
      <div
        className="w-modal-md max-w-modal-vw max-h-modal-80vh overflow-y-auto rounded-2xl border border-edge bg-surface-alt p-6 shadow-xl"
        role="dialog"
        aria-modal="true"
        data-testid="mcp-approval-modal"
      >
        <div className="mb-2 flex items-center justify-between">
          <h3 className="text-lg font-semibold">{t(auto ? 'mcp.approval.autoTitle' : 'mcp.approval.title')}</h3>
          {!applying && <ModalCloseButton testid="mcp-approval-close" onClick={rejectMcpRequest} />}
        </div>
        <p className="text-sm text-content-secondary">
          {t(auto ? 'mcp.approval.autoDescription' : 'mcp.approval.description', { tool: request.tool })}
        </p>
        {keyRows.length > 0 && <ChangeTable title={t('mcp.approval.section.keys')} rows={keyRows} />}
        {(request.sections ?? []).map((section) => (
          <ChangeTable key={section.title} title={t(`mcp.approval.section.${section.title}`)} rows={section.changes} />
        ))}
        {request.caution && (
          <p className="mt-4 rounded-md border border-warning/30 bg-warning/10 px-3 py-2 text-xs text-content-secondary" data-testid="mcp-approval-caution">
            {t(`mcp.approval.caution.${request.caution}`)}
          </p>
        )}
        {request.backup && (
          <p className="mt-4 rounded-md border border-warning/30 bg-warning/10 px-3 py-2 text-xs text-content-secondary" data-testid="mcp-approval-backup-note">
            {t('settings.mcpBackupNote')}
          </p>
        )}
        <div className="mt-6 flex items-center justify-end gap-2">
          {applying && (
            <span className="mr-auto text-sm text-content-secondary" role="status" data-testid="mcp-approval-applying">
              {t('mcp.approval.applying')}
            </span>
          )}
          {!auto && (
            <>
              <button type="button" className={BTN_SECONDARY} onClick={rejectMcpRequest} disabled={applying} data-testid="mcp-approval-reject">
                {t('mcp.approval.reject')}
              </button>
              {offerAuto && (
                <button type="button" className={BTN_SECONDARY} onClick={approveAlways} disabled={applying} data-testid="mcp-approval-auto">
                  {t('mcp.approval.alwaysApprove')}
                </button>
              )}
              <button type="button" className={BTN_PRIMARY} onClick={approveMcpRequest} disabled={applying} data-testid="mcp-approval-approve">
                {t('mcp.approval.approve')}
              </button>
            </>
          )}
        </div>
        {offerAuto && (
          <label className="mt-3 flex items-center justify-end gap-1.5 text-sm text-content-secondary">
            <input
              type="checkbox"
              className="h-4 w-4"
              checked={config.mcpHideAutoApproveButton === true}
              onChange={(e) => set('mcpHideAutoApproveButton', e.target.checked)}
              disabled={applying}
              data-testid="mcp-approval-hide-auto"
            />
            {t('mcp.approval.hideAuto')}
          </label>
        )}
      </div>
    </div>
  )
}

export function McpApprovalModal({ unlockDialogOpen }: { unlockDialogOpen: boolean }) {
  const view = usePendingMcpApproval()
  useEffect(() => dropMcpRequest, [])
  // No key press reaches the page while a write is applied: an auto-approved
  // one can appear while the user types there, and the field keeps the focus.
  // Listening from the mount on puts this ahead of the capture listeners the
  // page adds later (the key popover's Enter).
  const applyingRef = useLatestRef(view?.applying ?? false)
  useEffect(() => {
    const block = (e: KeyboardEvent) => {
      if (!applyingRef.current) return
      e.preventDefault()
      e.stopImmediatePropagation()
    }
    window.addEventListener('keydown', block, true)
    return () => window.removeEventListener('keydown', block, true)
  }, [applyingRef])
  // Keyed by the request, so one that replaces another starts afresh.
  return view ? createPortal(<ApprovalDialog key={view.id} view={view} unlockDialogOpen={unlockDialogOpen} />, document.body) : null
}
