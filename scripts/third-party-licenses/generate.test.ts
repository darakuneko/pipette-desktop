// SPDX-License-Identifier: GPL-2.0-or-later

import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'

import { REPO_ROOT } from '../script-vitest-config'
import {
  type Component,
  type Crate,
  crateKey,
  generate,
  isLicenseFile,
  normalizeText,
  parseTree,
  spdxIds,
  type Tables,
} from './generate'
import { COMPONENTS, RELEASE, TABLES } from './tables'

function crate(name: string, extra: Partial<Crate> = {}): Crate {
  return {
    name,
    version: '1.0.0',
    license: 'MIT',
    licenseFile: null,
    repository: `https://example.com/${name}`,
    authors: [`${name} author`],
    dir: `/crates/${name}`,
    modified: false,
    ...extra,
  }
}

/** A file system of `path: text`. */
function disk(files: Record<string, string>) {
  return {
    list: (dir: string): string[] =>
      Object.keys(files)
        .filter((path) => path.startsWith(`${dir}/`))
        .map((path) => path.slice(dir.length + 1))
        // A directory's order differs between systems.
        .reverse(),
    read: (path: string): string => {
      const text = files[path]
      if (text === undefined) throw new Error(`no such file: ${path}`)
      return text
    },
  }
}

const NO_TABLES: Tables = { withoutLicenseFile: {}, skippedDirs: {}, standardTexts: {} }

function run(crates: Crate[], files: Record<string, string>, tables: Tables = NO_TABLES, components: Component[] = []): string {
  return generate({ crates, components, tables, files: disk(files), root: '/repo' })
}

/** How many times `part` stands in `text`. */
function count(text: string, part: string): number {
  return text.split(part).length - 1
}

describe('parseTree', () => {
  it('reads each crate once, whatever follows its version', () => {
    const tree = [
      'pipette-ui v0.0.0 (/src/crates/pipette-ui)',
      'base64 v0.22.1',
      'ring v0.17.14 (*)',
      'spirv v0.4.0+sdk-1.4.341.0',
      'base64 v0.22.1 (*)',
      '',
    ].join('\r\n')
    expect([...parseTree(tree)].sort()).toEqual([
      'base64@0.22.1',
      'pipette-ui@0.0.0',
      'ring@0.17.14',
      'spirv@0.4.0+sdk-1.4.341.0',
    ])
    expect(crateKey({ name: 'base64', version: '0.22.1' })).toBe('base64@0.22.1')
  })

  it('fails on a line it cannot read', () => {
    expect(() => parseTree('[build-dependencies]\n')).toThrow('[build-dependencies]')
  })
})

describe('isLicenseFile', () => {
  it.each([
    'LICENSE',
    'LICENCE',
    'license-mit',
    'LICENSE.APACHE',
    'LICENSE-APACHE.md',
    'LICENSE-Apache-2.0_WITH_LLVM-exception',
    'COPYING',
    'COPYRIGHT',
    'NOTICE',
    'PATENTS',
    'UNLICENSE',
    'fonts/Inter-LICENSE',
    'etc/hidapi/LICENSE-bsd.txt',
    'plasma-wayland-protocols/COPYING.LIB',
    'protocols/LICENSES/MIT-CMU.txt',
  ])('takes %s', (path) => {
    expect(isLicenseFile(path)).toBe(true)
  })

  it.each([
    'README.md',
    'src/copying.rs',
    'assets/icons/copyright.svg',
    'LICENSE.spdx',
    'tests/fonts/LICENSE.txt',
    'html5lib-tests/LICENSE',
    'examples/image/color.svg.LICENSE',
    'benches/COPYING',
    'licenser.txt',
  ])('leaves %s', (path) => {
    expect(isLicenseFile(path)).toBe(false)
  })
})

describe('spdxIds', () => {
  it('names the licences of an expression', () => {
    expect(spdxIds('(MIT OR Apache-2.0) AND Unicode-3.0')).toEqual(['MIT', 'Apache-2.0', 'Unicode-3.0'])
    expect(spdxIds('MIT/Apache-2.0')).toEqual(['MIT', 'Apache-2.0'])
    expect(spdxIds('Apache-2.0 WITH LLVM-exception')).toEqual(['Apache-2.0', 'LLVM-exception'])
  })
})

describe('normalizeText', () => {
  it('evens line ends and trailing blanks and keeps the words', () => {
    expect(normalizeText('﻿\r\n  Title  \r\n\r\nbody\t\r\n\r\n')).toBe('  Title\n\nbody')
  })
})

describe('generate', () => {
  it('lists each crate with its licence, source and texts', () => {
    const out = run([crate('alpha', { license: 'MIT OR Apache-2.0' })], {
      '/crates/alpha/LICENSE-MIT': 'mit of alpha',
      '/crates/alpha/LICENSE-APACHE': 'apache',
      '/crates/alpha/src/lib.rs': 'code',
    })
    expect(out).toContain('alpha 1.0.0')
    expect(out).toContain('MIT OR Apache-2.0')
    expect(out).toContain('https://example.com/alpha')
    expect(out).toContain('mit of alpha')
    expect(out).toContain('apache')
    expect(out).not.toContain('code')
  })

  it('prints an equal text once, with the crates that share it', () => {
    const out = run([crate('beta'), crate('alpha')], {
      '/crates/alpha/LICENSE': 'one and the\nsame text\n',
      '/crates/beta/LICENSE': 'one  and the\r\nsame text',
    })
    expect(count(out, 'same text')).toBe(1)
    expect(out).toMatch(/alpha 1\.0\.0 \(LICENSE\)\n.*beta 1\.0\.0 \(LICENSE\)/)
  })

  it('gives the same bytes whatever the order of the input and the line ends', () => {
    const files = { '/crates/a/LICENSE': 'A\n', '/crates/a/NOTICE': 'N\n', '/crates/b/LICENSE': 'B\n' }
    const windows = Object.fromEntries(Object.entries(files).map(([path, text]) => [path, text.replaceAll('\n', '\r\n')]))
    expect(run([crate('b'), crate('a')], windows)).toBe(run([crate('a'), crate('b')], files))
  })

  it('takes the file the manifest names', () => {
    const out = run([crate('alpha', { licenseFile: 'docs/terms.txt', license: null })], {
      '/crates/alpha/docs/terms.txt': 'the terms',
    })
    expect(out).toContain('the terms')
  })

  it('marks a modified crate', () => {
    const out = run([crate('alpha', { modified: true })], { '/crates/alpha/LICENSE': 'x' })
    expect(out).toContain('alpha 1.0.0 (modified)')
  })

  it("leaves out a crate's skipped folders", () => {
    const tables: Tables = { ...NO_TABLES, skippedDirs: { alpha: ['unused'] } }
    const out = run(
      [crate('alpha')],
      { '/crates/alpha/LICENSE': 'own', '/crates/alpha/unused/LICENSE': 'of the unused code' },
      tables,
    )
    expect(out).not.toContain('of the unused code')
  })

  describe('a crate without a licence file', () => {
    const tables: Tables = {
      ...NO_TABLES,
      withoutLicenseFile: { alpha: { use: 'MIT' }, beta: { use: 'MIT' } },
      standardTexts: { MIT: 'texts/MIT.txt' },
    }
    const files = { '/repo/texts/MIT.txt': 'standard words', '/crates/alpha/README.md': 'readme' }

    it('gets the standard text, with the authors as the manifest gives them', () => {
      const out = run([crate('alpha', { authors: ['A One <a@example.com>', 'B Two'] })], files, tables)
      expect(out).toContain('standard words')
      expect(out).toContain('Authors:   A One <a@example.com>, B Two\n')
      expect(out).not.toContain('Copyright (c)')
    })

    it('says so where the manifest names no author, and names no holder itself', () => {
      const out = run([crate('beta', { authors: [] })], files, tables)
      expect(out).toContain('beta 1.0.0')
      expect(out).toContain('https://example.com/beta')
      expect(out).toContain('Authors:   the crate names no copyright holder\n')
      expect(out).not.toContain('Copyright (c)')
    })

    it('fails when the table does not list it', () => {
      expect(() => run([crate('gamma')], files, tables)).toThrow(/gamma 1\.0\.0.*no licence file/s)
    })

    it('fails when all it ships is a NOTICE', () => {
      expect(() => run([crate('gamma')], { '/crates/gamma/NOTICE': 'n' }, tables)).toThrow('gamma')
    })

    it('fails when its expression no longer offers the licence of the table', () => {
      expect(() => run([crate('alpha', { license: 'Apache-2.0' })], files, tables)).toThrow('alpha')
    })

    it('fails when one standard text does not cover its expression', () => {
      expect(() => run([crate('alpha', { license: 'MIT AND ISC' })], files, tables)).toThrow('alpha')
    })
  })

  it('lists the components that are no crates, with their texts and their packages', () => {
    const component: Component = {
      name: 'Some Font',
      license: 'OFL-1.1',
      source: 'https://example.com/font',
      packages: 'Linux AppImage',
      files: ['LICENSES/font.txt'],
    }
    const out = run([crate('alpha')], { '/crates/alpha/LICENSE': 'x', '/repo/LICENSES/font.txt': 'font words' }, NO_TABLES, [
      component,
    ])
    expect(out).toContain('Some Font')
    expect(out).toContain('Linux AppImage')
    expect(out).toContain('font words')
  })
})

describe('the tables', () => {
  it('name files that are in the repository', () => {
    const named = [...Object.values(TABLES.standardTexts), ...COMPONENTS.flatMap((component) => component.files)]
    for (const path of named) expect(() => readFileSync(join(REPO_ROOT, path)), path).not.toThrow()
  })

  it('has a standard text for every licence it chooses', () => {
    for (const [name, entry] of Object.entries(TABLES.withoutLicenseFile)) {
      expect(TABLES.standardTexts[entry.use], name).toBeDefined()
    }
  })

  it('walks the graph from a released program on each released system', () => {
    const workflow = readFileSync(join(REPO_ROOT, '.github/workflows/release.yml'), 'utf8')
    const build = workflow.slice(workflow.indexOf('\n  build:\n'), workflow.indexOf('\n  build-tauri:\n'))
    const platforms = [...build.matchAll(/platform: (\w+)/g)].map((match) => match[1])
    expect(platforms.sort()).toEqual(Object.keys(RELEASE.targets).sort())
    // The released build turns no feature on.
    expect(build).toMatch(/^ *(run: )?cargo build --release -p pipette-ui$/m)
    expect(RELEASE.packages).toEqual(['pipette-ui', 'pipette-mcp'])
  })
})
