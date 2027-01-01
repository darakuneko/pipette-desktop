// SPDX-License-Identifier: GPL-2.0-or-later
//
// `pnpm test`: the tests of the scripts and of the guide's
// capture that need no server. The fake
// servers and the release scripts have configs of their own
// (scripts/script-vitest-config.ts).

import { defineConfig } from 'vitest/config'

export default defineConfig({
  test: {
    include: [
      'e2e-gpui/doc-capture/__tests__/**/*.test.ts',
      'scripts/takeover-rehearsal/__tests__/**/*.test.ts',
      'scripts/pe-imports/**/*.test.ts',
      'scripts/package-windows/**/*.test.ts',
    ],
    // The rehearsal's tests start processes, which can be slow on a loaded
    // machine.
    retry: 3,
  },
})
