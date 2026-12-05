// SPDX-License-Identifier: GPL-2.0-or-later
// The approval of an MCP write (approval-store.ts): what the client asks
// to change, before and after, and the backup note. Approve writes;
// Reject, the close button, Escape and the backdrop reject. AppModals
// mounts it with the connected view, so a disconnect unmounts it and the
// waiting request is rejected.

import { useEffect } from 'react'
import { useTranslation } from 'react-i18next'
import { useEscapeClose } from '../hooks/useEscapeClose'
import { ModalCloseButton } from '../components/editors/ModalCloseButton'
import { BTN_PRIMARY, BTN_SECONDARY } from '../constants/ui-tokens'
import {
  approveMcpRequest,
  rejectMcpRequest,
  usePendingMcpApproval,
  type McpApprovalRequest,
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

function ApprovalDialog({ request }: { request: McpApprovalRequest }) {
  const { t } = useTranslation()
  useEscapeClose(rejectMcpRequest)
  const keyRows: McpValueChange[] = (request.keys ?? []).map((k) => ({
    label: t('mcp.approval.key', { layer: k.layer, row: k.row, col: k.col }),
    before: k.before,
    after: k.after,
  }))
  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/50"
      data-testid="mcp-approval-backdrop"
      onClick={rejectMcpRequest}
    >
      <div
        className="w-modal-md max-w-modal-vw max-h-modal-80vh overflow-y-auto rounded-lg bg-surface-alt p-6 shadow-xl"
        onClick={(e) => e.stopPropagation()}
        role="dialog"
        aria-modal="true"
        data-testid="mcp-approval-modal"
      >
        <div className="mb-2 flex items-center justify-between">
          <h3 className="text-lg font-semibold">{t('mcp.approval.title')}</h3>
          <ModalCloseButton testid="mcp-approval-close" onClick={rejectMcpRequest} />
        </div>
        <p className="text-sm text-content-secondary">{t('mcp.approval.description', { tool: request.tool })}</p>
        {keyRows.length > 0 && <ChangeTable title={t('mcp.approval.section.keys')} rows={keyRows} />}
        {(request.sections ?? []).map((section) => (
          <ChangeTable key={section.title} title={t(`mcp.approval.section.${section.title}`)} rows={section.changes} />
        ))}
        {request.backup && (
          <p className="mt-4 rounded-md border border-warning/40 bg-warning/10 px-3 py-2 text-xs text-content-secondary" data-testid="mcp-approval-backup-note">
            {t('settings.mcpBackupNote')}
          </p>
        )}
        <div className="mt-6 flex justify-end gap-2">
          <button type="button" className={BTN_SECONDARY} onClick={rejectMcpRequest} data-testid="mcp-approval-reject">
            {t('mcp.approval.reject')}
          </button>
          <button type="button" className={BTN_PRIMARY} onClick={approveMcpRequest} data-testid="mcp-approval-approve">
            {t('mcp.approval.approve')}
          </button>
        </div>
      </div>
    </div>
  )
}

export function McpApprovalModal() {
  const request = usePendingMcpApproval()
  useEffect(() => rejectMcpRequest, [])
  return request ? <ApprovalDialog request={request} /> : null
}
