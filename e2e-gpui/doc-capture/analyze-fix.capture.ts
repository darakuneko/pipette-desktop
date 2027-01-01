// SPDX-License-Identifier: GPL-2.0-or-later
//
// Three Analyze views on the seeded typing analytics: By App, the Learning
// Curve over the older keymap snapshot, and the footer with Split View on.

import { test } from 'vitest'
import { chooseControl, chooseSnapshot, openAnalyze, openTab } from './analyze-page'
import { shootWindow } from './camera'
import { seedTypingAnalytics } from './seed-analytics'
import { captureDesktop, launch, relaunch } from './setup'

test('captures the By App, Learning Curve and footer views', async (context) => {
  const desktop = await captureDesktop(context)
  // The first start writes this machine's hash, which the seed reads.
  const first = await launch(desktop)
  const app = await relaunch(first, () => seedTypingAnalytics(desktop.userData, Date.now()))
  await openAnalyze(app)

  await openTab(app, 'byApp')
  await shootWindow(app, 'analyze-by-app')

  await openTab(app, 'ergonomics')
  const view = 'analyze-filter-ergonomics-view-mode'
  await chooseControl(app, 'ergonomics', view, 'Learning curve')
  // The older snapshot stretches the period over the seeded weeks before the
  // current keymap.
  await chooseSnapshot(app, 1)
  await app.shown('analyze-ergonomics-learning-cards')
  await shootWindow(app, 'analyze-ergonomics-learning')
  await chooseSnapshot(app, 0)
  await chooseControl(app, 'ergonomics', view, 'Snapshot')

  await app.click('analyze-split-toggle')
  await app.shown('analyze-pane-b')
  await shootWindow(app, 'analyze-footer')
})
