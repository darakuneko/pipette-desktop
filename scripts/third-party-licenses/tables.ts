// SPDX-License-Identifier: GPL-2.0-or-later
// What the generator of the third-party licence list is told by hand.

import { type Component, type Tables } from './generate'

/** The list, relative to the repository root. The packaging steps read it
 *  there. */
export const OUTPUT = 'dist/THIRD-PARTY-LICENSES.txt'

/** What the release workflow (.github/workflows/release.yml) builds: these
 *  packages, with their default features, for these targets. */
export const RELEASE = {
  packages: ['pipette-ui', 'pipette-mcp'],
  targets: {
    linux: 'x86_64-unknown-linux-gnu',
    win: 'x86_64-pc-windows-msvc',
    mac: 'aarch64-apple-darwin',
  },
}

const TEXTS = 'scripts/third-party-licenses/texts'

export const TABLES: Tables = {
  // A crate that ships no licence file makes the generator fail until it is
  // listed here. Where the expression offers a choice, MIT is taken.
  withoutLicenseFile: {
    accesskit: { use: 'MIT' },
    accesskit_atspi_common: { use: 'MIT' },
    accesskit_consumer: { use: 'MIT' },
    accesskit_macos: { use: 'MIT' },
    accesskit_unix: { use: 'MIT' },
    accesskit_windows: { use: 'MIT' },
    block2: { use: 'MIT' },
    dispatch2: { use: 'MIT' },
    'gpui-kit': { use: 'Apache-2.0' },
    harfrust: { use: 'MIT' },
    lyon_geom: { use: 'MIT' },
    lyon_path: { use: 'MIT' },
    mac: { use: 'MIT' },
    'objc-sys': { use: 'MIT' },
    objc2: { use: 'MIT' },
    'objc2-app-kit': { use: 'MIT' },
    'objc2-cloud-kit': { use: 'MIT' },
    'objc2-core-data': { use: 'MIT' },
    'objc2-core-foundation': { use: 'MIT' },
    'objc2-core-graphics': { use: 'MIT' },
    'objc2-core-image': { use: 'MIT' },
    'objc2-core-services': { use: 'MIT' },
    'objc2-core-text': { use: 'MIT' },
    'objc2-core-video': { use: 'MIT' },
    'objc2-encode': { use: 'MIT' },
    'objc2-foundation': { use: 'MIT' },
    'objc2-metal': { use: 'MIT' },
    'objc2-quartz-core': { use: 'MIT' },
    'objc2-security': { use: 'MIT' },
    'objc2-service-management': { use: 'MIT' },
    'objc2-uniform-type-identifiers': { use: 'MIT' },
    'objc2-user-notifications': { use: 'MIT' },
    pathfinder_geometry: { use: 'MIT' },
    pathfinder_simd: { use: 'MIT' },
    profiling: { use: 'MIT' },
    'rust-i18n-support': { use: 'MIT' },
    seahash: { use: 'MIT' },
    spirv: { use: 'Apache-2.0' },
    svg_fmt: { use: 'MIT' },
    taffy: { use: 'MIT' },
    'zed-xim-ctext': { use: 'MIT' },
    'zed-xim-parser': { use: 'MIT' },
    'zune-core': { use: 'MIT' },
    'zune-inflate': { use: 'MIT' },
    'zune-jpeg': { use: 'MIT' },
  },
  skippedDirs: {
    // The amalgamation the crate builds is SQLite's, not SQLCipher's.
    'libsqlite3-sys': ['sqlcipher'],
    // No program calls FreeType, so none of this copy is linked into one.
    'freetype-sys': ['freetype2'],
    // The system's D-Bus library is linked, not this copy.
    'libdbus-sys': ['vendor'],
    // Fonts of the crate's demos; no program embeds them.
    'cosmic-text': ['fonts'],
  },
  standardTexts: {
    MIT: `${TEXTS}/MIT.txt`,
    'Apache-2.0': `${TEXTS}/Apache-2.0.txt`,
  },
}

const EVERY = 'all packages'
const APPIMAGE = 'the Linux AppImage'
const WINDOWS = 'the Windows installer'

/** The software, fonts and data in the packages that are no crates. */
export const COMPONENTS: Component[] = [
  {
    name: 'Rust standard library',
    license: 'MIT OR Apache-2.0',
    source: 'https://github.com/rust-lang/rust',
    packages: EVERY,
    files: [
      `${TEXTS}/rust-standard-library.txt`,
      `${TEXTS}/MIT.txt`,
      `${TEXTS}/Apache-2.0.txt`,
      `${TEXTS}/Unicode-3.0.txt`,
      `${TEXTS}/LLVM-exception.txt`,
    ],
  },
  {
    name: 'SQLite',
    license: 'Public domain',
    source: 'https://sqlite.org',
    packages: EVERY,
    files: [`${TEXTS}/sqlite.txt`],
  },
  {
    name: 'Liberation Sans (Regular and Bold)',
    license: 'OFL-1.1',
    source: 'https://github.com/liberationfonts/liberation-fonts',
    packages: EVERY,
    files: [`${TEXTS}/liberation-sans.txt`],
  },
  {
    name: 'Lucide icons',
    license: 'ISC AND MIT',
    source: 'https://lucide.dev',
    packages: EVERY,
    files: ['crates/pipette-ui/assets/icons/LICENSE'],
  },
  {
    name: 'Word lists, keyboard graphs and password rating of zxcvbn-ts',
    license: 'MIT (the data of one word list: ODC-By-1.0)',
    source: 'https://github.com/zxcvbn-ts/zxcvbn',
    packages: EVERY,
    files: ['crates/pipette-password-strength/data/NOTICE'],
  },
  {
    name: 'Typing Test word list and quotes of Monkeytype',
    license: 'GPL-3.0-or-later',
    source: 'https://github.com/monkeytypegame/monkeytype',
    packages: EVERY,
    files: ['crates/pipette-typing-test/data/NOTICE'],
  },
  {
    name: 'Romaji table of mozc',
    license: 'BSD-3-Clause',
    source: 'https://github.com/google/mozc',
    packages: EVERY,
    files: [`${TEXTS}/mozc.txt`],
  },
  {
    name: 'libxkbcommon',
    license: 'MIT AND others, as its notices say',
    source: 'https://github.com/xkbcommon/libxkbcommon',
    packages: APPIMAGE,
    files: [`${TEXTS}/libxkbcommon.txt`],
  },
  {
    name: 'libxcb (XKB extension)',
    license: 'X11',
    source: 'https://gitlab.freedesktop.org/xorg/lib/libxcb',
    packages: APPIMAGE,
    files: [`${TEXTS}/libxcb.txt`],
  },
  {
    name: 'AppImage type2 runtime',
    license: 'MIT',
    source: 'https://github.com/AppImage/type2-runtime',
    packages: APPIMAGE,
    files: [`${TEXTS}/appimage-runtime.txt`],
  },
  {
    name: 'musl libc (in the AppImage runtime)',
    license: 'MIT',
    source: 'https://musl.libc.org',
    packages: APPIMAGE,
    files: [`${TEXTS}/musl.txt`],
  },
  {
    name: 'libfuse (in the AppImage runtime)',
    license: 'LGPL-2.1',
    source: 'https://github.com/libfuse/libfuse',
    packages: APPIMAGE,
    files: [`${TEXTS}/libfuse.txt`],
  },
  {
    name: 'squashfuse (in the AppImage runtime)',
    license: 'BSD-2-Clause',
    source: 'https://github.com/vasi/squashfuse',
    packages: APPIMAGE,
    files: [`${TEXTS}/squashfuse.txt`],
  },
  {
    name: 'Zstandard (in the AppImage runtime)',
    license: 'BSD-3-Clause',
    source: 'https://github.com/facebook/zstd',
    packages: APPIMAGE,
    files: [`${TEXTS}/zstd.txt`],
  },
  {
    name: 'zlib (in the AppImage runtime)',
    license: 'Zlib',
    source: 'https://zlib.net',
    packages: APPIMAGE,
    files: [`${TEXTS}/zlib.txt`],
  },
  {
    name: 'mimalloc (in the AppImage runtime)',
    license: 'MIT',
    source: 'https://github.com/microsoft/mimalloc',
    packages: APPIMAGE,
    files: [`${TEXTS}/mimalloc.txt`],
  },
  {
    name: 'NSIS',
    license: 'Zlib, bzip2 and CPL-1.0 with an exception',
    source: 'https://nsis.sourceforge.io',
    packages: WINDOWS,
    files: [`${TEXTS}/nsis.txt`],
  },
  {
    name: 'NSIS installer script of tauri-bundler (the base of the installer\'s own)',
    license: 'MIT OR Apache-2.0',
    source: 'https://github.com/tauri-apps/tauri',
    packages: WINDOWS,
    files: [`${TEXTS}/tauri-bundler-nsis.txt`, `${TEXTS}/Apache-2.0.txt`],
  },
]
