// SPDX-License-Identifier: GPL-2.0-or-later
//
// Reads the DLLs a Windows program names in its import and delay-load tables,
// and fails when one of them is not to be relied on: a PC without developer
// tools lacks the Visual C++ runtime, and a program that imports it does not
// start there. The programs link their C runtime statically, so none of the
// runtime's DLLs may show up, the Universal CRT's included.
//
// Usage: npx tsx scripts/pe-imports/cli.ts <program>...
// Prints every program's imports; exits with 1 when any is refused.

const REFUSED = [
  // The Visual C++ runtime, which Windows does not ship.
  /^vcruntime.*\.dll$/i,
  /^msvcp.*\.dll$/i,
  /^msvcr\d.*\.dll$/i,
  /^concrt.*\.dll$/i,
  /^vcomp.*\.dll$/i,
  /^vcamp.*\.dll$/i,
  // The Universal CRT, linked statically.
  /^api-ms-win-crt-.*\.dll$/i,
  /^ucrtbase.*\.dll$/i,
  // Shader compilers and DirectX helpers that come with developer tools or
  // redistributables only (d3dcompiler_47 is part of Windows).
  /^dxcompiler\.dll$/i,
  /^dxil\.dll$/i,
  /^d3dx\d.*\.dll$/i,
  /^d3dcompiler_(?!47\.)\d+\.dll$/i,
  // The GNU toolchain's runtime.
  /^lib(gcc|stdc\+\+|winpthread).*\.dll$/i,
]

export function refused(name: string): boolean {
  return REFUSED.some((pattern) => pattern.test(name))
}

function fail(what: string): never {
  throw new Error(`not a Windows program: ${what}`)
}

// The DLL names of the PE file in `data`.
export interface Imports {
  /** Loaded as the program starts. */
  imports: string[]
  /** Loaded on their first use. */
  delayed: string[]
}

export function importedDlls(data: Buffer): Imports {
  if (data.length < 0x40 || data.toString('latin1', 0, 2) !== 'MZ') fail('no MZ header')
  const pe = data.readUInt32LE(0x3c)
  if (data.toString('latin1', pe, pe + 4) !== 'PE\0\0') fail('no PE signature')
  const sectionCount = data.readUInt16LE(pe + 6)
  const optionalSize = data.readUInt16LE(pe + 20)
  const optional = pe + 24
  const magic = data.readUInt16LE(optional)
  if (magic !== 0x10b && magic !== 0x20b) fail(`optional header ${magic.toString(16)}`)
  const wide = magic === 0x20b
  const imageBase = wide ? Number(data.readBigUInt64LE(optional + 24)) : data.readUInt32LE(optional + 28)
  const directoryCount = data.readUInt32LE(optional + (wide ? 108 : 92))
  const directories = optional + (wide ? 112 : 96)

  const sections: { address: number; size: number; offset: number }[] = []
  for (let i = 0; i < sectionCount; i++) {
    const at = optional + optionalSize + i * 40
    sections.push({
      address: data.readUInt32LE(at + 12),
      size: Math.max(data.readUInt32LE(at + 8), data.readUInt32LE(at + 16)),
      offset: data.readUInt32LE(at + 20),
    })
  }
  const offsetOf = (rva: number): number => {
    const section = sections.find((s) => rva >= s.address && rva < s.address + s.size)
    if (section === undefined) fail(`address ${rva.toString(16)} is in no section`)
    return rva - section.address + section.offset
  }
  const nameAt = (rva: number): string => {
    const start = offsetOf(rva)
    const end = data.indexOf(0, start)
    if (end < 0) fail('a name without an end')
    return data.toString('latin1', start, end)
  }
  const tableOf = (index: number): number => (index < directoryCount ? data.readUInt32LE(directories + index * 8) : 0)

  const imports: string[] = []
  const importTable = tableOf(1)
  if (importTable !== 0) {
    for (let at = offsetOf(importTable); ; at += 20) {
      const name = data.readUInt32LE(at + 12)
      if (name === 0) break
      imports.push(nameAt(name))
    }
  }
  const delayed: string[] = []
  const delayTable = tableOf(13)
  if (delayTable !== 0) {
    for (let at = offsetOf(delayTable); ; at += 32) {
      const attributes = data.readUInt32LE(at)
      const name = data.readUInt32LE(at + 4)
      if (name === 0) break
      // Without the first attribute the fields are addresses, not offsets
      // from the image's base.
      delayed.push(nameAt(attributes & 1 ? name : name - imageBase))
    }
  }
  return { imports, delayed }
}
