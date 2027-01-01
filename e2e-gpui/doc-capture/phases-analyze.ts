// SPDX-License-Identifier: GPL-2.0-or-later
//
// The captures of the Analyze page. analyze-fix.capture.ts takes the By App,
// Learning Curve and footer views.

import type { App } from '../helpers/app'
import { chooseControl, openAnalyze, openTab } from './analyze-page'
import { shootElement, shootWindow } from './camera'

async function captureSummary(app: App): Promise<void> {
  await openTab(app, 'summary')
  await app.shown('analyze-stat-analyze.summary.today.keystrokesLabel')
  await shootWindow(app, 'analyze-summary')

  await app.click('analyze-streak-goal-history-open')
  await app.shown('analyze-goal-achievements')
  await shootWindow(app, 'analyze-goal-achievements')
  await app.key('escape')
  await app.gone('analyze-goal-achievements')

  await app.click('analyze-filter-chip')
  await app.click('analyze-filter-app')
  await app.shown('analyze-multi-select')
  await shootWindow(app, 'analyze-app-filter')
  await app.key('escape')
  await app.click('analyze-filter-modal-close')
  await app.gone('analyze-filter-modal-close')

  await app.click('analyze-filter-store-toggle')
  await shootElement(app, 'analyze-filter-store', 'analyze-filter-store-panel')
  await app.click('analyze-filter-store-toggle')
  await app.gone('analyze-filter-store-panel')
}

async function captureHeatmap(app: App): Promise<void> {
  await openTab(app, 'keyHeatmap')
  await app.shown('analyze-keyheatmap-board-0')
  await shootWindow(app, 'analyze-heatmap')
  for (const mode of ['speed', 'duration']) {
    await app.click(`analyze-keyheatmap-mode-${mode}`)
    await shootWindow(app, `analyze-heatmap-${mode}`)
  }
  await app.click('analyze-keyheatmap-mode-count')
}

async function captureWpmAndInterval(app: App): Promise<void> {
  await openTab(app, 'wpm')
  await app.shown('analyze-filter-wpm-view-mode')
  await shootWindow(app, 'analyze-wpm-time-series')
  // Left on Time of day, which the export window below lists.
  await chooseControl(app, 'wpm', 'analyze-filter-wpm-view-mode', 'Time of day')
  await shootWindow(app, 'analyze-wpm-time-of-day')

  await openTab(app, 'interval')
  await app.shown('analyze-filter-interval-view-mode')
  await shootWindow(app, 'analyze-interval-time-series')
  await chooseControl(app, 'interval', 'analyze-filter-interval-view-mode', 'Distribution')
  await shootWindow(app, 'analyze-interval-distribution')
  const section = 'analyze-filter-interval-distribution-section'
  await chooseControl(app, 'interval', section, 'Keypress duration')
  await shootWindow(app, 'analyze-interval-duration')
  await chooseControl(app, 'interval', section, 'Tapping Term diagnosis')
  await shootWindow(app, 'analyze-interval-tapping-term')
  await chooseControl(app, 'interval', section, 'Interval distribution')
}

async function captureActivityAndErgonomics(app: App): Promise<void> {
  await openTab(app, 'activity')
  await app.shown('analyze-filter-activity-view')
  await shootWindow(app, 'analyze-activity-keystrokes')
  await chooseControl(app, 'activity', 'analyze-filter-activity-view', 'Day')
  await app.shown('analyze-activity-ramp')
  await shootWindow(app, 'analyze-activity-calendar')

  await openTab(app, 'ergonomics')
  await app.shown('analyze-ergonomics')
  await shootWindow(app, 'analyze-ergonomics')
  await app.click('analyze-finger-assignment-open')
  await app.shown('finger-assignment-modal')
  await shootWindow(app, 'analyze-finger-assignment-modal')
  await app.click('finger-assignment-close')
  await app.gone('finger-assignment-modal')
}

async function captureBigrams(app: App): Promise<void> {
  await openTab(app, 'bigrams')
  await app.shown('analyze-bigrams-row-0')
  await shootElement(app, 'analyze-bigrams', 'analyze-bigrams-content')
  await app.click('analyze-bigrams-gram-toggle-3')
  await app.gone('analyze-bigrams-classes-table')
  await shootElement(app, 'analyze-bigrams-trigram', 'analyze-bigrams-root')
  await app.click('analyze-bigrams-gram-toggle-2')
}

async function captureLayoutComparison(app: App): Promise<void> {
  await openTab(app, 'layoutComparison')
  await chooseControl(app, 'layoutComparison', 'analyze-layout-comparison-target-select', 'Colemak (doc-capture)')
  await shootElement(app, 'analyze-layout-comparison-heatmap-diff', 'analyze-layout-comparison-heatmap-diff')
  await shootElement(app, 'analyze-layout-comparison-finger-diff', 'analyze-layout-comparison-finger-diff')
  await shootElement(app, 'analyze-layout-comparison-metric', 'analyze-layout-comparison-metric-table')
}

async function captureLayer(app: App): Promise<void> {
  await openTab(app, 'layer')
  await app.shown('analyze-layer-activations-chart')
  await shootWindow(app, 'analyze-layer-keystrokes')
  // The activations half: its heading and its chart, without the empty
  // space under them.
  const column = await app.shown('analyze-layer-activations')
  const chart = await app.shown('analyze-layer-activations-chart')
  const height = chart.bounds.y + chart.bounds.height - column.bounds.y
  await shootElement(app, 'analyze-layer-activations', { ...column, bounds: { ...column.bounds, height } })
}

async function captureExportWindow(app: App): Promise<void> {
  // The charts of By App lie behind the export window.
  await openTab(app, 'byApp')
  await app.click('analyze-filter-store-toggle')
  await app.click('analyze-filter-store-export-current-csv')
  await app.shown('analyze-export-modal')
  await shootWindow(app, 'analyze-export-modal')
  await app.key('escape')
  await app.gone('analyze-export-modal')
  await app.click('analyze-filter-store-toggle')
}

export async function captureAnalyze(app: App): Promise<void> {
  await openAnalyze(app)
  await captureSummary(app)
  await captureHeatmap(app)
  await captureWpmAndInterval(app)
  await captureActivityAndErgonomics(app)
  await captureBigrams(app)
  await captureLayoutComparison(app)
  await captureLayer(app)
  await captureExportWindow(app)
  await app.click('analyze-back')
  await app.shown('device-button-0')
}
