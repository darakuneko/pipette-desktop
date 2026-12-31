// SPDX-License-Identifier: GPL-2.0-or-later
// Per-keyboard Analyze preferences that live outside the filter store:
// finger-assignment overrides, the population-benchmark toggle, and
// the saved Typing Test History used by SummaryView. Read together per
// uid (same `pipetteSettingsGet` payload), and again after a sync merge
// of that keyboard's settings, so TypingProfileCard doesn't issue its own
// duplicate IPC.

import { useCallback, useEffect, useState, useRef } from 'react'
import { keepIfSame, useKeyboardSettingsReader } from '../../hooks/use-keyboard-settings-reader'
import { useLatestRef } from '../../hooks/use-latest-ref'
import type { FingerType } from '../../../shared/kle/kle-ergonomics'
import type { PipetteSettings, TypingTestResult } from '../../../shared/types/pipette-settings'
import { isValidTypingTestResult } from '../../../shared/types/pipette-settings'
import { sanitizeTypingTestResult } from '../../typing-test/typing-test-result-sanitize'
import { addEntries } from '../../../shared/pipette-settings-lists'

export interface UseAnalyzePanePrefsReturn {
  fingerAssignments: Record<string, FingerType>
  fingersLoading: boolean
  typingTestResults: TypingTestResult[]
  showBenchmark: boolean
  handleFingerAssignmentsSave: (next: Record<string, FingerType>) => Promise<void>
  handleShowBenchmarkChange: (next: boolean) => Promise<void>
}

interface PaneChanges {
  fingerAssignments?: Record<string, FingerType>
  showBenchmark?: boolean
}

export function useAnalyzePanePrefs(selectedUid: string | null): UseAnalyzePanePrefsReturn {
  const [fingerAssignments, setFingerAssignments] = useState<Record<string, FingerType>>({})
  const [fingersLoading, setFingersLoading] = useState(false)
  // Saved Typing Test History, sanitized the same way useDevicePrefs reads
  // it — fetched here (alongside fingerAssignments/showBenchmark, same
  // pipetteSettingsGet payload) rather than TypingProfileCard issuing its
  // own duplicate IPC, and passed down through SummaryView.
  const [typingTestResults, setTypingTestResults] = useState<TypingTestResult[]>([])
  // Population-benchmark reference line toggle (WPM / Interval time-series
  // charts). Absent settings mean "on" — see AnalyzeSettings.showBenchmark.
  const [showBenchmark, setShowBenchmark] = useState(true)

  useEffect(() => {
    if (selectedUid) setFingersLoading(true)
  }, [selectedUid])

  // By uid, the changes not saved of a keyboard whose settings could not be
  // read. What is shown for one is not what is stored, so the file is read
  // again before a save. An entry stays until a read of that uid takes it.
  const unreadRef = useRef(new Map<string, PaneChanges>())
  const selectedUidRef = useLatestRef(selectedUid)

  const show = useCallback((prefs: PipetteSettings | null) => {
    const nextFingers = prefs?.analyze?.fingerAssignments ?? {}
    const nextResults = (prefs?.typingTestResults ?? []).filter(isValidTypingTestResult).map(sanitizeTypingTestResult)
    setFingerAssignments((prev) => keepIfSame(prev, nextFingers))
    setShowBenchmark(prefs?.analyze?.showBenchmark ?? true)
    setTypingTestResults((prev) => keepIfSame(prev, nextResults))
  }, [])

  const showChanges = useCallback((changes: PaneChanges) => {
    if (changes.fingerAssignments) setFingerAssignments(changes.fingerAssignments)
    if (changes.showBenchmark !== undefined) setShowBenchmark(changes.showBenchmark)
  }, [])

  // Takes what waits for `uid`, now that its settings are read, and answers
  // it as it is to be saved. The pane shows it on the stored settings when it
  // shows that keyboard.
  const takeStored = useCallback((uid: string, prefs: PipetteSettings | null): PaneChanges => {
    const waiting = unreadRef.current.get(uid)
    if (!waiting) return {}
    unreadRef.current.delete(uid)
    const changes = { ...waiting }
    if (changes.fingerAssignments) {
      changes.fingerAssignments = addEntries(prefs?.analyze?.fingerAssignments, changes.fingerAssignments)
    }
    if (selectedUidRef.current === uid) {
      show(prefs)
      showChanges(changes)
    }
    return changes
  }, [selectedUidRef, show, showChanges])

  // Re-read when a sync merge rewrote this keyboard's settings;
  // `fingersLoading` covers only the first read for a uid.
  const { trackWrite } = useKeyboardSettingsReader(selectedUid, (prefs, failed) => {
    setFingersLoading(false)
    if (selectedUid && failed) {
      const waiting = unreadRef.current.get(selectedUid) ?? {}
      unreadRef.current.set(selectedUid, waiting)
      show(prefs)
      showChanges(waiting)
      return
    }
    if (!selectedUid || !unreadRef.current.has(selectedUid)) {
      show(prefs)
      return
    }
    const changes = takeStored(selectedUid, prefs)
    if (Object.keys(changes).length === 0) {
      show(prefs)
      return
    }
    void trackWrite(window.vialAPI.pipetteSettingsPatch(selectedUid, { analyze: changes })).catch(() => {})
  })

  // PATCH only the changed sub-fields; the main-side deep merge on `analyze`
  // preserves filters/goal and the fields owned by other writers.
  const save = useCallback(
    async (change: PaneChanges) => {
      if (!selectedUid) return
      const waiting = unreadRef.current.get(selectedUid)
      if (waiting) Object.assign(waiting, change)
      const write = async (): Promise<void> => {
        let analyze = change
        if (waiting) {
          // Fails the save while the file still cannot be read.
          analyze = takeStored(selectedUid, await window.vialAPI.pipetteSettingsGet(selectedUid))
          // Another read took them meanwhile and saves them.
          if (Object.keys(analyze).length === 0) return
        }
        await window.vialAPI.pipetteSettingsPatch(selectedUid, { analyze })
      }
      try {
        await trackWrite(write())
      } catch {
        // best-effort save
      }
    },
    [selectedUid, takeStored, trackWrite],
  )

  // An empty map clears all overrides (each absent key falls back to the
  // geometry estimate).
  const handleFingerAssignmentsSave = useCallback(
    async (next: Record<string, FingerType>) => {
      setFingerAssignments(next)
      await save({ fingerAssignments: next })
    },
    [save],
  )

  const handleShowBenchmarkChange = useCallback(
    async (next: boolean) => {
      setShowBenchmark(next)
      await save({ showBenchmark: next })
    },
    [save],
  )

  return {
    fingerAssignments,
    fingersLoading,
    typingTestResults,
    showBenchmark,
    handleFingerAssignmentsSave,
    handleShowBenchmarkChange,
  }
}
