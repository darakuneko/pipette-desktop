// SPDX-License-Identifier: GPL-2.0-or-later
// The rules of the stored typing test configs (`typingTestConfig` and
// `typingTestMonkeytypeConfig`). The renderer rebuilds a config from the keys
// it knows (`device-prefs-validate.ts`) and leaves a key out to clear it, so
// these rules tell a cleared key from one it could not read. The renderer's
// validation and settings modals take their option lists from here.

import { field, list, section, type Rule } from './settings-rules'
import { isNonNegativeInt } from './types/analyze-filters'
import type { WeakSpotResolvedSettings } from './types/pipette-settings'

export const ROMAJI_STYLES = [
  'hepburn', 'kunrei',
  'c', 'q', 'digraph', 'xSmall', 'lSmall', 'w', 'v', 'f', 'ye', 'xn', 'nApos',
] as const
export const ROMAJI_CASE_STYLES = ['lower', 'capital', 'upper'] as const

/** The selectable values of each Weak Spot Training field. */
export const WEAK_SPOT_FIELD_OPTIONS = {
  missThreshold: [1, 2, 3, 5, 10],
  slownessRatio: [1.2, 1.5, 2, 2.5, 3],
  stallRate: [0.1, 0.2, 0.3, 0.4, 0.5],
  stallMultiple: [1.5, 2, 2.5, 3, 4],
  minTimingSamples: [5, 10, 15, 25, 50],
  missWindow: [10, 25, 50, 100, 'all'],
  decayHalfLifeDays: ['none', 7, 14, 30],
  biasRatio: [0.2, 0.4, 0.6, 0.8, 1],
} as const satisfies Record<keyof WeakSpotResolvedSettings, readonly (number | string)[]>

const oneOf = (options: readonly unknown[]): Rule => field((v) => options.includes(v))
const anything = field(() => true)
const boolean = field((v) => typeof v === 'boolean')
const styles = list((v) => (ROMAJI_STYLES as readonly unknown[]).includes(v))

/** Every key of any mode's config. An invalid value under `anything` makes
 *  the renderer refuse the whole config, so the next one replaces it. */
export const TYPING_TEST_CONFIG_FIELDS = {
  mode: anything,
  wordCount: anything,
  duration: anything,
  punctuation: anything,
  numbers: anything,
  quoteLength: anything,
  textId: anything,
  language: anything,
  pattern: anything,
  lineCount: anything,
  weakSpotTrainingMode: boolean,
  romajiInput: boolean,
  romaji: section({
    caseStyle: oneOf(ROMAJI_CASE_STYLES),
    guideStyles: styles,
    disabledStyles: styles,
    guideLineCount: field((v) => isNonNegativeInt(v) && v <= 3),
    lineEndEnter: boolean,
    inputMethod: oneOf(['romaji', 'kana']),
    // Names older configs use. The renderer reads the first where
    // `guideLineCount` is missing, so clearing that has to clear it too.
    guideWordCount: anything,
    fontSize: anything,
  }),
  weakSpot: section(Object.fromEntries(
    Object.entries(WEAK_SPOT_FIELD_OPTIONS).map(([name, options]) => [name, oneOf(options)]),
  )),
} as const satisfies Record<string, Rule>

export const TYPING_TEST_CONFIG_RULES: Rule = section(TYPING_TEST_CONFIG_FIELDS)
