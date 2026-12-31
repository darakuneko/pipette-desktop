// SPDX-License-Identifier: GPL-2.0-or-later
//
// An MCP client of the `pipette-mcp` sidecar over its standard streams.

import { spawn, type ChildProcessWithoutNullStreams } from 'node:child_process'
import { createInterface } from 'node:readline'

const CALL_TIMEOUT_MS = 30_000

interface ToolResult {
  isError?: boolean
  content: Array<{ text: string }>
}

export class McpClient {
  private nextId = 1
  private readonly waiting = new Map<number, (message: Record<string, unknown>) => void>()

  private constructor(private readonly child: ChildProcessWithoutNullStreams) {
    createInterface({ input: child.stdout }).on('line', (line) => {
      const message = JSON.parse(line) as Record<string, unknown>
      if (typeof message.id !== 'number') return
      this.waiting.get(message.id)?.(message)
      this.waiting.delete(message.id)
    })
  }

  /** Starts `sidecar` for the app of `userData` and initializes. */
  static async start(sidecar: string, userData: string, env: Record<string, string>): Promise<McpClient> {
    const client = new McpClient(spawn(sidecar, ['--user-data', userData], { env, stdio: 'pipe' }))
    await client.request('initialize', {
      protocolVersion: '2025-06-18',
      capabilities: {},
      clientInfo: { name: 'e2e', version: '0' },
    })
    client.send({ method: 'notifications/initialized' })
    return client
  }

  private send(message: Record<string, unknown>): void {
    this.child.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', ...message })}\n`)
  }

  private request(method: string, params: Record<string, unknown>): Promise<Record<string, unknown>> {
    const id = this.nextId++
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error(`${method} got no answer`)), CALL_TIMEOUT_MS)
      this.waiting.set(id, (message) => {
        clearTimeout(timer)
        resolve(message)
      })
      this.send({ id, method, params })
    })
  }

  /** The tool's JSON answer; a tool error fails. The failure of a call that is
   *  awaited later is not reported as unhandled. */
  call<T>(name: string, args: Record<string, unknown> = {}): Promise<T> {
    const answer = this.request('tools/call', { name, arguments: args }).then((message) => {
      const result = message.result as ToolResult | undefined
      if (!result || result.isError) throw new Error(`${name} failed: ${JSON.stringify(message)}`)
      return JSON.parse(result.content[0].text) as T
    })
    answer.catch(() => undefined)
    return answer
  }

  close(): void {
    this.child.kill('SIGKILL')
  }
}
