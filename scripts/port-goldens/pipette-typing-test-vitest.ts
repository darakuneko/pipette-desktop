// SPDX-License-Identifier: GPL-2.0-or-later
// Vitest config of pipette-typing-test.ts. With PTT_RECORD_DIR set it runs
// the existing tests of the Typing Test with their modules instrumented;
// otherwise it records the whole runs of pipette-typing-test-runs.ts.

import { dirname, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { defineConfig } from 'vitest/config'
import react from '@vitejs/plugin-react'

const HERE = dirname(fileURLToPath(import.meta.url))
const ROOT = resolve(HERE, '../..')
const RECORD = `${HERE}/pipette-typing-test-record.ts`

/** The exports to record, by module path under src/. */
const FUNCTIONS: Record<string, string[]> = {
  'renderer/typing-test/run-state.ts': ['isSubmitKey', 'handleChar', 'tryFinishLastWord', 'advanceAfterWord', 'handleSpace', 'handleBackspace', 'computeWordCharCounts'],
  'renderer/typing-test/romaji-input.ts': ['isRomajiCapable', 'isRomajiInputEnabled', 'isKanaInputSelected', 'resolveJapaneseInputMethod', 'isRomajiInputActive', 'carryRomajiFields', 'isLineEndEnterRequired', 'processRomajiKeyEvent', 'buildRomajiWordsTable', 'buildRomajiGuideProgress', 'romajiNextExpectedChar', 'currentRomajiMistakeKey'],
  'renderer/typing-test/romaji-engine.ts': ['canonicalRomaji', 'canonicalRomajiSegments'],
  'renderer/typing-test/kana-input.ts': ['strokeMatches', 'strokesForKana', 'kanaStrokes', 'kanaUnitsForWord', 'tryAcceptStroke', 'isKanaInputActive', 'processKanaKeyEvent', 'buildKanaWordsTable', 'buildKanaGuideProgress', 'kanaNextExpectedChar', 'currentKanaMistakeKey', 'kanaStrokeCorrect', 'isKanaPhysicalPositionKeycode'],
  'renderer/typing-test/expected-char.ts': ['deriveExpectedChar', 'deriveMistakeKey', 'deriveKanaCorrectOverride'],
  'renderer/typing-test/result-builder.ts': ['computeRawWpm', 'computeConsistency', 'materialLabel', 'typingTestResultMaterialLabel', 'resultKpm', 'resultKspc', 'resultAvgHoldMs', 'buildResultNameChips', 'configKey', 'isPbForConfig', 'trimResults', 'deriveMode2', 'buildTypingTestResult'],
  'renderer/typing-test/typing-test-result-sanitize.ts': ['sanitizeTypingTestResult'],
  'shared/types/pipette-settings.ts': ['isValidTypingTestResult'],
  'renderer/typing-test/history-period-filter.ts': ['cutoffForPeriod', 'filterResultsByPeriod'],
  'renderer/typing-test/history-stats.ts': ['computeStats', 'getPersonalBests'],
  'renderer/typing-test/comparison.ts': ['resultConditionKey', 'conditionKey', 'matchingResults', 'computeComparison'],
  'renderer/typing-test/condition-label.ts': ['formatConditionLabel'],
  'renderer/typing-test/error-classify.ts': ['classifyErrors', 'classifyWordResults', 'errorClassGroup', 'sumErrorClassGroups'],
  'renderer/typing-test/missed-details.ts': ['buildMissedDetails'],
  'renderer/typing-test/use-mistake-ranking-details.ts': ['mergeMissedDetails'],
  'renderer/typing-test/MistakeRankingSection.tsx': ['aggregateMistakeTotals'],
  'renderer/typing-test/mistake-summary.tsx': ['sortedMistakeEntries'],
  'renderer/typing-test/weak-spot-scoring.ts': ['median', 'shrink', 'computeTokenTimingStats', 'evaluateTokenWeakness'],
  'renderer/typing-test/weak-spot-settings.ts': ['resolveWeakSpotSettings', 'pruneWeakSpotSettings', 'normalizeWeakSpotDetectionSettingsKey'],
  'renderer/typing-test/weak-spot-timing.ts': ['extractTokenIntervals', 'mergeTokenIntervals'],
  'renderer/typing-test/weak-spot-profile.ts': ['effectiveWeakSpotInputMethod'],
  'renderer/typing-test/word-generator/weak-spot-weighting.ts': ['wordWeakSpotScore', 'pickWeightedIndex'],
  'renderer/typing-test/word-generator/word-generator.ts': ['injectPunctuation', 'injectNumbers'],
  'renderer/typing-test/word-generator/quote-generator.ts': ['selectQuote', 'quoteToWords'],
  'renderer/typing-test/word-generator/tatoeba-pack.ts': ['tatoebaRun'],
  'renderer/typing-test/matrix-layers.ts': ['extractSwitchLayer', 'resolveEffectiveCodeWithLayer', 'matrixFrameEdges'],
  'renderer/typing-test/keycode-char-map.ts': ['isShiftKeycode', 'extractMOLayer', 'extractLTLayer', 'extractLMLayer', 'isTapKeycode', 'producesChar', 'resolveCharFromKeycode', 'resolveCharFromMatrix'],
  'renderer/typing-test/keystroke-hold.ts': ['qualifyingHoldMs'],
  'renderer/typing-test/keystroke-timeline-stats.ts': ['buildTimelineStatItems'],
  'renderer/typing-test/word-timeline.ts': ['buildWordTimeline', 'buildWordTimelineSummary', 'buildKeystrokeStream', 'computeScoredWordCharCounts'],
  'renderer/typing-test/line-timeline.ts': ['groupWordsIntoLines', 'buildLineTimeline'],
  'renderer/typing-test/word-timeline-colors.ts': ['fillForKeystroke'],
  'renderer/typing-test/wpm-daily-trend.ts': ['aggregateWpmByDay'],
  'renderer/typing-test/kana-initial.ts': ['normalizeKanaInitial'],
  'renderer/typing-test/ime-insert-text.ts': ['toInsertedText'],
  'renderer/typing-test/useVisualLines.ts': ['groupByOffsetTop'],
  'renderer/typing-test/useLogicalWindowHeight.ts': ['logicalWindowHeight'],
  'renderer/typing-test/typing-test-memory.ts': ['buildMemorySnapshot', 'buildRestoredState'],
  'renderer/typing-test/types.ts': ['isTimeBoundedRun', 'runDurationSeconds', 'isWeakSpotTrainingActive', 'hasWeakSpotFields', 'applyRomajiCaseStyle', 'clampDisplayLines', 'clampFontSize'],
  'renderer/typing-test/typing-test-view-model.ts': ['groupIntoLines', 'rowIndexForWord'],
}

const CLASSES: Record<string, Record<string, string[]>> = {
  'renderer/typing-test/run-log-recorder.ts': {
    RunLogRecorder: ['noteRegistration', 'noteCharContext', 'record', 'discard', 'discardRun', 'currentRunHoldStats', 'finish'],
  },
  'renderer/typing-test/matrix-layer-latch.ts': {
    MatrixLayerLatch: ['latch', 'release', 'clear', 'activeLayers', 'displayLayer'],
  },
  'renderer/typing-test/matrix-press-duration.ts': {
    PressDurationTracker: ['onFrame', 'registerPress', 'resolveRelease', 'reset'],
  },
}

const FACTORIES: Record<string, Record<string, string[]>> = {
  'renderer/typing-test/romaji-engine.ts': {
    createRomajiMatcher: ['acceptChar', 'typedRomaji', 'remainingGuide', 'nextGuideChar', 'isComplete', 'isPendingFinalN', 'completedKanaCount', 'currentSegmentCanonicalKey'],
  },
  'renderer/typing-test/weak-spot-profile.ts': { createMistakeProfileCache: ['get'] },
}

function recorder() {
  return {
    name: 'ptt-recorder',
    enforce: 'pre' as const,
    transform(code: string, id: string) {
      const module = id.split('?')[0].replace(`${ROOT}/src/`, '')
      const lines: string[] = []
      const label = (name: string) => `${JSON.stringify(name)}`
      for (const name of FUNCTIONS[module] ?? []) lines.push(`${name} = __ptt.rec(${label(name)}, ${name});`)
      for (const [name, methods] of Object.entries(CLASSES[module] ?? {})) {
        lines.push(`${name} = __ptt.recClass(${label(name)}, ${name}, ${JSON.stringify(methods)});`)
      }
      for (const [name, methods] of Object.entries(FACTORIES[module] ?? {})) {
        lines.push(`${name} = __ptt.recFactory(${label(name)}, ${name}, ${JSON.stringify(methods)});`)
      }
      if (lines.length === 0) return undefined
      return { code: `${code}\nimport * as __ptt from ${JSON.stringify(RECORD)}\n${lines.join('\n')}\n`, map: null }
    },
  }
}

const recording = process.env.PTT_RECORD_DIR !== undefined

export default defineConfig({
  root: ROOT,
  plugins: [...(recording ? [recorder()] : []), react()],
  define: {
    __APP_VERSION__: JSON.stringify('0.1.0'),
    __BUILD_TIME__: JSON.stringify('1970-01-01T00:00:00.000Z'),
  },
  test: {
    include: recording
      ? [
          'src/renderer/typing-test/__tests__/**/*.test.{ts,tsx}',
          'src/renderer/typing-test/word-generator/__tests__/**/*.test.ts',
          'src/renderer/components/editors/__tests__/use-{run-log-recorder,typing-test-result-save,weak-spot-run-logs}.test.{ts,tsx}',
        ]
      : ['scripts/port-goldens/pipette-typing-test-runs.ts'],
    setupFiles: recording
      ? ['src/renderer/__tests__/setup.ts', 'scripts/port-goldens/pipette-typing-test-record-setup.ts']
      : ['src/renderer/__tests__/setup.ts'],
    testTimeout: 600_000,
    // As the app's own config: some timer tests are sensitive to load.
    retry: recording ? 3 : 0,
  },
})
