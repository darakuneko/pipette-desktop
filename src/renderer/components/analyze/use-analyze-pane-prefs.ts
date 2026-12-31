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

/** A keyboard whose settings could not be read, and the changes made to
 *  them that are not saved yet. */
interface Unread {
  uid: string
  changes: PaneChanges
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

  // Set while the shown keyboard's settings could not be read: what is shown
  // is not what is stored, so the file is read again before a save.
  const unreadRef = useRef<Unread | null>(null)
  const selectedUidRef = useLatestRef(selectedUid)

  const show = useCallback((prefs: PipetteSettings | null) => {
    const nextFingers = prefs?.analyze?.fingerAssignments ?? {}
    const nextResults = (prefs?.typingTestResults ?? []).filter(isValidTypingTestResult).map(sanitizeTypingTestResult)
    setFingerAssignments((prev) => keepIfSame(prev, nextFingers))
    setShowBenchmark(prefs?.analyze?.showBenchmark ?? true)
    setTypingTestResults((prev) => keepIfSame(prev, nextResults))
  }, [])

  // Shows the stored settings with the changes made meanwhile on top of
  // them, and answers those changes as they are to be saved.
  const takeStored = useCallback((uid: string, prefs: PipetteSettings | null, unread: Unread): PaneChanges => {
    const changes = { ...unread.changes }
    if (changes.fingerAssignments) {
      changes.fingerAssignments = { ...prefs?.analyze?.fingerAssignments, ...changes.fingerAssignments }
    }
    if (selectedUidRef.current !== uid) return changes
    if (unreadRef.current === unread) unreadRef.current = null
    show(prefs)
    if (changes.fingerAssignments) setFingerAssignments(changes.fingerAssignments)
    if (changes.showBenchmark !== undefined) setShowBenchmark(changes.showBenchmark)
    return changes
  }, [selectedUidRef, show])

  // Re-read when a sync merge rewrote this keyboard's settings;
  // `fingersLoading` covers only the first read for a uid.
  const { trackWrite } = useKeyboardSettingsReader(selectedUid, (prefs, failed) => {
    setFingersLoading(false)
    const unread = unreadRef.current
    if (selectedUid && prefs && unread?.uid === selectedUid) {
      const changes = takeStored(selectedUid, prefs, unread)
      if (Object.keys(changes).length > 0) {
        void trackWrite(window.vialAPI.pipetteSettingsPatch(selectedUid, { analyze: changes })).catch(() => {})
      }
      return
    }
    unreadRef.current = selectedUid && failed ? { uid: selectedUid, changes: {} } : null
    show(prefs)
  })

  // PATCH only the changed sub-fields; the main-side deep merge on `analyze`
  // preserves filters/goal and the fields owned by other writers.
  const save = useCallback(
    async (change: PaneChanges) => {
      if (!selectedUid) return
      const unread = unreadRef.current?.uid === selectedUid ? unreadRef.current : null
      if (unread) Object.assign(unread.changes, change)
      const write = async (): Promise<void> => {
        // Fails the save while the file still cannot be read.
        const analyze = unread
          ? takeStored(selectedUid, await window.vialAPI.pipetteSettingsGet(selectedUid), unread)
          : change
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
