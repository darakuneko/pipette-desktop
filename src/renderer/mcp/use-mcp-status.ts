// SPDX-License-Identifier: GPL-2.0-or-later
// The MCP bridge's status for Settings, polled while the integration is on
// so the connected client count stays current. Off, there is nothing to
// show.

import { useEffect, useState } from 'react'
import type { McpStatus } from '../../shared/types/mcp'

const POLL_MS = 2000

export function useMcpStatus(enabled: boolean): McpStatus | null {
  const [status, setStatus] = useState<McpStatus | null>(null)
  useEffect(() => {
    if (!enabled) {
      setStatus(null)
      return
    }
    let cancelled = false
    const refresh = () => {
      window.vialAPI.mcpStatus().then(
        (next) => { if (!cancelled) setStatus((prev) => (sameStatus(prev, next) ? prev : next)) },
        () => { if (!cancelled) setStatus(null) },
      )
    }
    refresh()
    const timer = setInterval(refresh, POLL_MS)
    return () => {
      cancelled = true
      clearInterval(timer)
    }
  }, [enabled])
  return status
}

function sameStatus(a: McpStatus | null, b: McpStatus): boolean {
  return a !== null
    && a.listening === b.listening
    && a.clients === b.clients
    && a.endpoint === b.endpoint
    && a.userData === b.userData
    && a.error === b.error
    && a.sidecarPath === b.sidecarPath
    && a.canInstallSidecar === b.canInstallSidecar
    && a.sidecarOutdated === b.sidecarOutdated
}
