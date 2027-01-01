// SPDX-License-Identifier: GPL-2.0-or-later
//
// The Typing Test screenshots, on seeded History, word lists and datasets;
// nothing is downloaded.

import { test } from 'vitest'
import {
  captureCompletion,
  captureDataSources,
  captureHistory,
  captureJapaneseInput,
  capturePatterns,
  captureRecording,
  captureWeakSpot,
  enterTypingTest,
  seedTypingTest,
} from './phases-typing-test'
import { captureDesktop, launch } from './setup'

test('captures the Typing Test', async (context) => {
  const desktop = await captureDesktop(context)
  seedTypingTest(desktop.userData)
  const app = await launch(desktop)
  await enterTypingTest(app)

  await captureHistory(app)
  await capturePatterns(app)
  await captureJapaneseInput(app)
  await captureDataSources(app)
  await captureRecording(app)
  await captureCompletion(app)
  await captureWeakSpot(app)
})
