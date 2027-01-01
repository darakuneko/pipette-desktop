// SPDX-License-Identifier: GPL-2.0-or-later
//
// The moves on the Analyze page the captures of it share, on the seeded
// keyboard's typing analytics (seed-analytics.ts).

import type { App } from '../helpers/app'
import { until } from '../helpers/until'
import { choose } from './ui'

/** Opens Analyze from the device list and waits for the seeded keyboard,
 *  the only one with typing analytics. */
export async function openAnalyze(app: App): Promise<void> {
  await app.click('tab-analyze')
  await app.shown('analyze-page')
  await until('the seeded keyboard', async () => (await app.find('analyze-filter-chip'))?.label?.includes('GPK60-63R (docs)'))
}

/** Opens a chart tab. */
export async function openTab(app: App, tab: string): Promise<void> {
  await app.click(`analyze-tab-${tab}`)
}

/** Picks an option of a chart control, then gives the focus back to the tab,
 *  so that the control shows no focus ring. */
export async function chooseControl(app: App, tab: string, id: string, label: string): Promise<void> {
  await choose(app, id, label)
  await openTab(app, tab)
}

/** Picks the keymap snapshot of the filter window's list: 0 is the current
 *  keymap, 1 the one before it. */
export async function chooseSnapshot(app: App, index: number): Promise<void> {
  await app.click('analyze-filter-chip')
  await app.click('analyze-snapshot-timeline')
  await app.click(`analyze-snapshot-timeline-option-${index}`)
  await app.click('analyze-filter-modal-apply')
  await app.gone('analyze-filter-modal-apply')
}
