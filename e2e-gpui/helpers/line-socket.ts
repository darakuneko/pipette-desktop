// SPDX-License-Identifier: GPL-2.0-or-later
//
// A socket that answers one line for each line sent.

import { createConnection, type Socket } from 'node:net'

export class LineSocket {
  private buffer = ''
  private waiting: Array<{ resolve: (line: string) => void; reject: (err: Error) => void }> = []

  private constructor(private readonly socket: Socket) {
    socket.setEncoding('utf8')
    socket.on('data', (chunk: string) => {
      this.buffer += chunk
      for (let at = this.buffer.indexOf('\n'); at >= 0; at = this.buffer.indexOf('\n')) {
        const line = this.buffer.slice(0, at)
        this.buffer = this.buffer.slice(at + 1)
        this.waiting.shift()?.resolve(line)
      }
    })
    const end = (): void => {
      for (const { reject } of this.waiting.splice(0)) reject(new Error('the socket closed'))
    }
    socket.on('error', end)
    socket.on('close', end)
  }

  static connect(path: string): Promise<LineSocket> {
    return new Promise((resolve, reject) => {
      const socket = createConnection(path)
      socket.once('connect', () => resolve(new LineSocket(socket)))
      socket.once('error', reject)
    })
  }

  send(line: string): Promise<string> {
    return new Promise((resolve, reject) => {
      if (this.socket.destroyed) return reject(new Error('the socket closed'))
      this.waiting.push({ resolve, reject })
      this.socket.write(`${line}\n`)
    })
  }

  close(): void {
    this.socket.destroy()
  }
}
