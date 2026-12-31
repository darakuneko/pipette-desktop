// SPDX-License-Identifier: GPL-2.0-or-later

import { execFileSync } from 'node:child_process'
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { describe, expect, it } from 'vitest'

import { importedDlls, refused } from './imports'

/** A PE32+ file with one section, at address 0x1000 and file offset 0x400,
 *  holding an import table and a delay-load table. */
function program(imports: string[], delayed: string[] = []): Buffer {
  const data = Buffer.alloc(0x2000)
  data.write('MZ')
  data.writeUInt32LE(0x80, 0x3c)
  data.write('PE\0\0', 0x80, 'latin1')
  data.writeUInt16LE(1, 0x86) // sections
  data.writeUInt16LE(240, 0x94) // optional header size
  const optional = 0x98
  data.writeUInt16LE(0x20b, optional)
  data.writeUInt32LE(16, optional + 108) // data directories
  const section = optional + 240
  data.writeUInt32LE(0x1000, section + 8)
  data.writeUInt32LE(0x1000, section + 12)
  data.writeUInt32LE(0x1000, section + 16)
  data.writeUInt32LE(0x400, section + 20)

  let rva = 0x1000
  const at = (address: number): number => address - 0x1000 + 0x400
  const reserve = (size: number): number => {
    const start = rva
    rva += size
    return start
  }
  const name = (text: string): number => {
    const start = reserve(text.length + 1)
    data.write(text, at(start), 'latin1')
    return start
  }
  const importTable = reserve((imports.length + 1) * 20)
  const delayTable = reserve((delayed.length + 1) * 32)
  imports.forEach((dll, i) => data.writeUInt32LE(name(dll), at(importTable) + i * 20 + 12))
  delayed.forEach((dll, i) => {
    data.writeUInt32LE(1, at(delayTable) + i * 32)
    data.writeUInt32LE(name(dll), at(delayTable) + i * 32 + 4)
  })
  data.writeUInt32LE(importTable, optional + 112 + 8)
  data.writeUInt32LE(delayTable, optional + 112 + 13 * 8)
  return data
}

describe('the DLLs a Windows program needs', () => {
  it('reads the import and the delay-load tables', () => {
    expect(importedDlls(program(['KERNEL32.dll', 'VCRUNTIME140.dll'], ['d3d11.dll']))).toEqual({
      imports: ['KERNEL32.dll', 'VCRUNTIME140.dll'],
      delayed: ['d3d11.dll'],
    })
    expect(importedDlls(program([]))).toEqual({ imports: [], delayed: [] })
  })

  it('refuses what is not part of Windows and the C runtime', () => {
    const bad = [
      'VCRUNTIME140.dll',
      'vcruntime140_1.dll',
      'MSVCP140.dll',
      'msvcr120.dll',
      'api-ms-win-crt-heap-l1-1-0.dll',
      'ucrtbase.dll',
      'ucrtbased.dll',
      'dxcompiler.dll',
      'd3dcompiler_43.dll',
      'libstdc++-6.dll',
    ]
    expect(bad.filter(refused)).toEqual(bad)
    const good = [
      'KERNEL32.dll',
      'msvcrt.dll',
      'ntdll.dll',
      'api-ms-win-core-synch-l1-2-0.dll',
      'd3d11.dll',
      'D3DCOMPILER_47.dll',
      'dxgi.dll',
      'dwrite.dll',
    ]
    expect(good.filter(refused)).toEqual([])
  })

  it('rejects a file that is no Windows program', () => {
    expect(() => importedDlls(Buffer.from('\x7fELF'))).toThrow('not a Windows program')
  })

  it('fails the check for a program that needs the Visual C++ runtime', () => {
    const dir = mkdtempSync(join(tmpdir(), 'pe-imports-'))
    try {
      const run = (dlls: string[]): number => {
        const path = join(dir, 'program.exe')
        writeFileSync(path, program(dlls))
        const cli = resolve(__dirname, 'cli.ts')
        try {
          execFileSync('npx', ['tsx', cli, path], { stdio: 'pipe' })
          return 0
        } catch (error) {
          return (error as { status: number }).status
        }
      }
      expect(run(['KERNEL32.dll'])).toBe(0)
      expect(run(['KERNEL32.dll', 'VCRUNTIME140.dll'])).toBe(1)
    } finally {
      rmSync(dir, { recursive: true, force: true })
    }
  }, 60_000)
})
