// SPDX-License-Identifier: GPL-2.0-or-later

import { useState, useCallback, useEffect, useRef } from 'react'
import type { RefObject } from 'react'
import { useTypingTest } from '../../typing-test/useTypingTest'
import type { TypingTestConfig } from '../../typing-test/types'
import type { LineSnapshot } from '../../typing-test/TypingTestView'
import { DEFAULT_CONFIG, DEFAULT_LANGUAGE } from '../../typing-test/types'
import { createMistakeProfileCache } from '../../typing-test/weak-spot-profile'
import type { MistakeProfile, WeakSpotInputMethod } from '../../typing-test/weak-spot-profile'
import type { WeakSpotDetectionSettings } from '../../typing-test/weak-spot-settings'
import { useWeakSpotRunLogs } from './use-weak-spot-run-logs'
import { useAmbientMatrixFeed } from './use-ambient-matrix-feed'
import { useMatrixTester } from './use-matrix-tester'
import { useTypingAnalyticsSink } from './use-typing-analytics-sink'
import { computeRecordingTags } from './compute-recording-tags'
import { useTypingTestResultSave } from './use-typing-test-result-save'
import type { TypingTestResult, TypingTestMemory } from '../../../shared/types/pipette-settings'
import type { TypingAnalyticsKeyboard } from '../../../shared/types/typing-analytics'
import type { RunKeystrokeLog } from '../../../shared/types/typing-run-log'
import { PROCESS_CODE_TO_KEY } from './keymap-editor-types'

export interface UseInputModesOptions {
  rows?: number
  cols?: number
  getMatrixState?: () => Promise<number[]>
  unlocked?: boolean
  onUnlock?: (options?: { macroWarning?: boolean }) => void
  onMatrixModeChange?: (matrixMode: boolean, hasMatrixTester: boolean) => void
  keymap: Map<string, number>
  typingTestMode?: boolean
  onTypingTestModeChange?: (enabled: boolean) => void
  savedTypingTestConfig?: TypingTestConfig
  savedTypingTestLanguage?: string
  onTypingTestConfigChange?: (config: TypingTestConfig) => void
  onTypingTestLanguageChange?: (lang: string) => void
  onSaveTypingTestResult?: (result: TypingTestResult) => void
  /** Label the latest saved result by its ISO date — used to name a finished
   *  result when save-unnamed is on (the result is already in History). */
  onRenameTypingTestResult?: (date: string, name: string) => void
  /** When true (default), a finished result is auto-saved immediately, even
   *  without a name. When false, the result is held unsaved until the user
   *  names it (via `nameFinishedResult`); leaving it unnamed discards it. */
  saveUnnamed?: boolean
  /** Persisted paused-test snapshot for the active keyboard (memory mode). */
  savedTypingTestMemory?: TypingTestMemory
  /** Persist or clear the paused-test snapshot. */
  onTypingTestMemoryChange?: (memory: TypingTestMemory | undefined) => void
  typingTestHistory?: TypingTestResult[]
  typingTestViewOnly?: boolean
  typingRecordEnabled?: boolean
  typingRecordKeyboard?: TypingAnalyticsKeyboard
  /** Called once per matrix keystroke recorded while REC (Typing View
   *  record toggle) is active — i.e. the same untagged events dispatched
   *  to typingAnalyticsEvent, not the tagged editor-typing-test events.
   *  Feeds the tray's session keystroke count (see useRecKeystrokeCounter
   *  in App.tsx); this hook does no counting of its own. */
  onRecKeystroke?: () => void
  /** TAPPING_TERM (ms) forwarded to useTypingTest for masked-key
   * tap/hold classification. Defaults to QMK's 200 ms when the
   * keyboard hasn't reported one. */
  tappingTermMs?: number
  /** `AppConfig.typingRecordingConsentAccepted` — gates the per-run raw
   * keystroke log (see run-log-recorder.ts), independently of and
   * stricter than `typingRecordEnabled`'s per-minute analytics gate. */
  recordingConsentAccepted?: boolean
  /** Owned by the caller (KeymapEditor) — the lowest common ancestor of
   *  this hook and the TypingTestView it drives. Forwarded to
   *  useTypingTestResultSave; see LineSnapshot's own doc comment. */
  lineSnapshotRef?: RefObject<LineSnapshot | null>
}

export interface UseInputModesReturn {
  matrixMode: boolean
  pressedKeys: Set<string>
  everPressedKeys: Set<string>
  hasMatrixTester: boolean
  handleMatrixToggle: () => void
  handleTypingTestToggle: () => void
  typingTest: ReturnType<typeof useTypingTest>
  handleTypingTestConfigChange: (config: TypingTestConfig) => void
  handleTypingTestLanguageChange: (lang: string) => Promise<void>
  /** The just-finished result — the held unsaved one when save-unnamed is off,
   *  else the saved latest; null until a test finishes. For result-name chips. */
  finishedResult: TypingTestResult | null
  /** Name the just-finished result: persists a held unsaved result under the
   *  name (save-unnamed off; blank → discarded) or renames the saved latest. */
  nameFinishedResult: (name: string) => void
  /** The just-finished run's in-memory raw keystroke log (null when
   *  recording consent was off, view-only, or nothing saveable) — see
   *  `useTypingTestResultSave`'s own doc comment on its own
   *  `lastFinishedLog`, which this is a direct passthrough of. */
  lastFinishedLog: RunKeystrokeLog | null
  /** Memory mode (imported fileImport text). */
  savedTypingTestMemory?: TypingTestMemory
  pauseTypingTest: () => void
  resumeTypingTest: () => void
  restartTypingTestFromStart: () => void
}

export function useInputModes({
  rows,
  cols,
  getMatrixState,
  unlocked,
  onUnlock,
  onMatrixModeChange,
  keymap,
  typingTestMode,
  onTypingTestModeChange,
  savedTypingTestConfig,
  savedTypingTestLanguage,
  onTypingTestConfigChange,
  onTypingTestLanguageChange,
  onSaveTypingTestResult,
  onRenameTypingTestResult,
  saveUnnamed = true,
  savedTypingTestMemory,
  onTypingTestMemoryChange,
  typingTestHistory,
  typingTestViewOnly,
  typingRecordEnabled,
  typingRecordKeyboard,
  onRecKeystroke,
  tappingTermMs,
  recordingConsentAccepted = false,
  lineSnapshotRef,
}: UseInputModesOptions): UseInputModesReturn {
  // Effective recording condition: the REC toggle alone (REC lives in the
  // keymap-editor footer, not the Typing View popover, so it isn't
  // scoped to view-only). REC being on authorizes ambient per-minute
  // analytics wherever matrix frames flow EXCEPT Key Tester: Typing View
  // and the editor Typing Test screen (state-driven effect further down,
  // gated on typingTestMode), and now the plain keymap editor too (via
  // onAmbientFrame below, gated on neither typingTestMode nor matrixMode).
  // Key Tester alone stays excluded — matrixMode is true there, and
  // onAmbientFrame already refuses to fire while it is — so an armed REC
  // toggle has nothing wired to feed it on that one screen. Computed here,
  // at the top, since useMatrixTester's ambient polling gate below needs
  // it before the state-driven effect (further down) exists.
  const recordingActive = typingRecordEnabled ?? false

  // Ambient frame plumbing (use-ambient-matrix-feed.ts) — built before
  // useMatrixTester so its onAmbientFrame option gets a stable identity;
  // processMatrixFrameRef is filled in below, once useTypingTest exists to
  // read from.
  const { onAmbientFrame, processMatrixFrameRef } = useAmbientMatrixFeed(typingTestMode, keymap)

  // --- Matrix tester ---
  const {
    matrixMode,
    pressedKeys,
    everPressedKeys,
    hasMatrixTester,
    handleMatrixToggle,
    enterMatrixMode,
    resetMatrixState,
  } = useMatrixTester({
    rows, cols, getMatrixState, unlocked, onUnlock, onMatrixModeChange,
    recordingActive, onAmbientFrame,
  })

  // --- Analytics sink (must be called before useTypingTest so its refs
  // exist for useTypingTest to capture the stable callbacks below). ---
  const {
    keyboardRef,
    recordingActiveRef,
    testLabelRef,
    testRunIdRef,
    runLogLabelRef,
    kanaInputRef,
    prepareAnalyticsEvent,
    emitAnalyticsEvent,
    flushAfterPendingEmits,
    runLog,
  } = useTypingAnalyticsSink({ typingRecordKeyboard, onRecKeystroke, recordingConsentAccepted })

  // Ref bridge to reach resetMatrixPressTracking (defined only once
  // useTypingTest is called, further down) from the unmount drain effect
  // immediately below — same idiom as processMatrixFrameRef
  // (use-ambient-matrix-feed.ts). Filled in render-phase right after the
  // useTypingTest() call, alongside processMatrixFrameRef.current.
  const resetMatrixPressTrackingRef = useRef<(() => Promise<void>) | null>(null)

  // Drain-then-flush on unmount: mirrors the REC-off effect further down
  // in this hook for the case where this hook unmounts (e.g. the keyboard
  // disconnects — see App.tsx's early-return disconnected view, which
  // unmounts KeymapEditor with it) while recording was still active. A
  // fresh resetMatrixPressTracking() call here — not pendingDrainRef.current,
  // which may reflect a long-since-resolved earlier drain — finalizes any
  // masked key still unresolved in the queue plus any open per-cell
  // duration sample, then flushAfterPendingEmits closes the session out in
  // main. Reads recordingActiveRef/keyboardRef (kept current every render
  // by the sink/props above) INSIDE the cleanup, not by closing over
  // recordingActive/typingRecordKeyboard directly: this effect runs once
  // (mount, empty deps) and its cleanup once (unmount), so the refs are
  // the only way to see values as of the actual unmount. If the REC-off
  // effect further down already flushed this session (recordingActiveRef
  // reads false here), this is a no-op — no double flush.
  //
  // MUST be declared here, BEFORE the useTypingTest() call below, not
  // merely somewhere in this hook's body: React runs a component's own
  // unmount cleanups in the order their effects were registered during
  // render, and useTypingTest's own matrix engine (useTypingTestMatrix,
  // called from inside useTypingTest) registers its own unmount cleanup
  // that calls matrixQueueRef.current.dispose() — which empties the queue
  // WITHOUT emitting anything (see MatrixAnalyticsQueue.dispose's own doc
  // comment). If that cleanup ran first, this effect's own
  // resetMatrixPressTracking() → drainAll() would find an already-emptied
  // queue and silently lose a still-pending masked (LT/MT) key's press —
  // the exact regression this ordering exists to prevent. Reaching
  // resetMatrixPressTracking through a ref (rather than destructuring it
  // directly, which isn't possible yet — useTypingTest hasn't been called
  // at this point in the function body) is what lets this effect register
  // early while still calling the real, current function once it exists.
  //
  // Dev-only StrictMode note: StrictMode's mount→unmount→remount replay
  // can run this cleanup once against a session that never actually
  // recorded anything (the replay happens before any real HID poll frame
  // lands). That is harmless, not merely low-impact: flushAfterPendingEmits
  // ends up closing the uid's sessions in the backend
  // (src-tauri/crates/pipette-typing-analytics/src/pipeline/mod.rs), which
  // returns immediately when the
  // session detector has no open session for that uid — no state is
  // touched and no IPC-visible side effect occurs, so a redundant call
  // from the replay is a genuine no-op rather than merely a safe one. This
  // is why no separate "session dirty" ref is introduced here — it would
  // add tracking complexity to skip a call that already costs nothing.
  useEffect(() => {
    return () => {
      if (!recordingActiveRef.current) return
      const uid = keyboardRef.current?.uid
      if (!uid) return
      const drained = resetMatrixPressTrackingRef.current?.() ?? Promise.resolve()
      flushAfterPendingEmits(drained, uid)
    }
  }, [])

  // --- Typing test ---
  // Weak Spot Training's timing signals (slowness/stall) source their raw
  // per-token intervals from the same saved run logs the History Analysis
  // tab's mistake ranking already fetches (see useAggregatedMissedDetails)
  // — but fetched independently here, gated only on `typingRecordKeyboard`'s
  // uid, so the feature works whether or not History is ever opened. When
  // no uid is available (recording never configured this session) this
  // simply returns an empty map — weak-spot-profile.ts's aggregation
  // already treats that the same as "no log for this run," degrading to
  // mistakes-only weakness.
  const weakSpotRunLogs = useWeakSpotRunLogs(typingRecordKeyboard?.uid, typingTestHistory ?? [])

  // Weak Spot Training's mistake-profile lookup: one memoized cache
  // instance per useInputModes mount (see weak-spot-profile.ts's
  // MistakeProfileCache — keyed by the typingTestHistory/weakSpotRunLogs
  // references + a language|inputMethod scope key), shared by both
  // useTypingTest's per-run sampling snapshot and its live weakSpotGate.
  // undefined (not the empty-array default) means "history hasn't loaded
  // yet" — distinguished from a loaded-but-empty history, which produces a
  // real zero-weak-token profile — so the Option section's hint never
  // claims "no weak spots" before there's real data to compute one from.
  // Lazy-initialized (not `useRef(createMistakeProfileCache())`, which
  // would allocate a fresh cache object + Map on every render just to
  // discard it — useInputModes re-renders on every keystroke via
  // useTypingTest's own state, so that argument expression is evaluated
  // far more often than the single time its result is actually used).
  const mistakeProfileCacheRef = useRef<ReturnType<typeof createMistakeProfileCache> | null>(null)
  mistakeProfileCacheRef.current ??= createMistakeProfileCache()
  const getMistakeProfile = useCallback((
    language: string, inputMethod: WeakSpotInputMethod, settings: WeakSpotDetectionSettings,
  ): MistakeProfile | undefined => {
    if (typingTestHistory === undefined) return undefined
    return mistakeProfileCacheRef.current!.get(typingTestHistory, weakSpotRunLogs, language, inputMethod, settings)
  }, [typingTestHistory, weakSpotRunLogs])

  const typingTest = useTypingTest(savedTypingTestConfig, savedTypingTestLanguage, {
    onPrepareAnalyticsEvent: prepareAnalyticsEvent,
    onEmitAnalyticsEvent: emitAnalyticsEvent,
    // A direct passthrough — runLog.noteRegistration re-checks the label/
    // consent gate itself (same privacy-critical gate `record` uses
    // above, fed runLogLabelRef — see the GATE SPLIT note in
    // compute-recording-tags.ts (computeRecordingTags) — NOT
    // testLabelRef), so ambient REC frames (runLogLabelRef null) never
    // touch the recorder buffer at all, not even to register. The call
    // site itself (useTypingTestMatrix's `prepared == null continue`) is
    // also gated on the union of both tags — see prepareAnalyticsEvent's
    // `perMinuteAuthorized` split for why that's still safe for the
    // per-minute pipeline.
    onNoteKeystrokeRegistration: runLog.noteRegistration,
    onNoteCharContext: runLog.noteCharContext,
    tappingTermMs,
    getMistakeProfile,
  })
  const {
    restart: restartTypingTest,
    restartWithCountdown,
    processMatrixFrame,
    resetMatrixPressTracking,
    processKeyEvent,
    setWindowFocused,
  } = typingTest
  // Fills in use-ambient-matrix-feed.ts's ref — see its own doc comment.
  processMatrixFrameRef.current = processMatrixFrame
  // Fills in resetMatrixPressTrackingRef, declared above (before this
  // useTypingTest() call) so the unmount drain effect registers — and
  // therefore its cleanup runs — before useTypingTestMatrix's own queue-
  // dispose cleanup. See that effect's own doc comment for why.
  resetMatrixPressTrackingRef.current = resetMatrixPressTracking

  // The runId useTypingTest minted for its own untouched initial mount —
  // `useRef`'s initializer runs once, so this never changes afterward,
  // regardless of how many real sessions this useInputModes instance goes
  // on to run. Every genuine "arm a session" entry point that can produce
  // a 'waiting' status — restart, restartWithCountdown, setConfig,
  // setLanguage (both its success and its error-fallback path), and
  // setBaseLayer — goes through `freshState()`/`createInitialState()`,
  // which mints a brand-new `crypto.randomUUID()` runId unconditionally
  // (run-state.ts), so `runId !== pristineRunIdRef.current` is a reliable
  // "this waiting state actually came from an explicit start action"
  // signal — see runLogLabelRef's own gating comment in
  // compute-recording-tags.ts (computeRecordingTags) for why this
  // distinction matters. `restoreState` (pause/resume) is NOT in this
  // list: `buildRestoredState` only ever produces 'running' or 'paused'
  // (typing-test-memory.ts), never 'waiting', so it can't affect this
  // check either way — and it deliberately REUSES the paused run's own
  // `memory.runId` rather than minting a fresh one, since a resumed run
  // is the same logical run continuing, not a new one starting.
  const pristineRunIdRef = useRef(typingTest.state.runId)

  const savedMemoryRef = useRef(savedTypingTestMemory)
  savedMemoryRef.current = savedTypingTestMemory
  const savedConfigRef = useRef(savedTypingTestConfig)
  savedConfigRef.current = savedTypingTestConfig
  const onMemoryChangeRef = useRef(onTypingTestMemoryChange)
  onMemoryChangeRef.current = onTypingTestMemoryChange
  // Tracks the config JSON last pushed into useTypingTest so the config-sync
  // effect below doesn't re-apply (and overwrite a restored snapshot).
  const lastSyncedConfigRef = useRef('')

  /** Enter the typing test. When a paused snapshot is saved for the active
   *  fileImport text, restore it frozen ('paused') so the user must choose
   *  resume / restart before typing; otherwise start a fresh test. */
  const beginTypingTest = useCallback((withCountdown: boolean) => {
    enterMatrixMode()
    const mem = savedMemoryRef.current
    const cfg = savedConfigRef.current
    if (mem && cfg?.mode === 'fileImport' && cfg.textId === mem.textId) {
      // Pre-mark the config as synced so the config-sync effect doesn't
      // clobber the restored snapshot with a fresh test.
      lastSyncedConfigRef.current = JSON.stringify(cfg)
      void typingTest.restoreState(mem, false, cfg)
    } else if (withCountdown) {
      restartWithCountdown()
    } else {
      restartTypingTest()
    }
    onTypingTestModeChange?.(true)
  }, [enterMatrixMode, typingTest, restartWithCountdown, restartTypingTest, onTypingTestModeChange])

  const [pendingTypingTest, setPendingTypingTest] = useState(false)

  useEffect(() => {
    if (pendingTypingTest && unlocked) {
      setPendingTypingTest(false)
      beginTypingTest(true)
    }
  }, [pendingTypingTest, unlocked, beginTypingTest])

  // Exit typing test when the keyboard is locked
  useEffect(() => {
    if (!unlocked && typingTestMode) {
      resetMatrixState()
      onTypingTestModeChange?.(false)
    }
  }, [unlocked, typingTestMode, resetMatrixState, onTypingTestModeChange])

  const handleTypingTestToggle = useCallback(() => {
    if (typingTestMode) {
      resetMatrixState()
      onTypingTestModeChange?.(false)
    } else if (unlocked) {
      beginTypingTest(false)
    } else {
      setPendingTypingTest(true)
      onUnlock?.()
    }
  }, [typingTestMode, unlocked, resetMatrixState, beginTypingTest, onTypingTestModeChange, onUnlock])

  // Feed matrix frames to typing test — the state-driven half of the
  // frame-supply split with onAmbientFrame (use-ambient-matrix-feed.ts).
  // This path owns Typing View and the editor Typing Test screen (both
  // route pressedKeys/everPressedKeys through matrixMode — see
  // beginTypingTest's enterMatrixMode call); onAmbientFrame owns
  // everything else REC can reach. The two never fire for the same frame
  // (see onAmbientFrame's own exclusivity guard) and share the same
  // processMatrixFrame instance rather than each holding a separate one —
  // see that shared instance's own doc comment (use-ambient-matrix-feed.ts)
  // for exactly how that, plus useMatrixTester's own ambient-frame seeding,
  // buys full continuity across a switch (no phantom release+press pair).
  useEffect(() => {
    if (!typingTestMode) return
    processMatrixFrame(pressedKeys, keymap)
  }, [pressedKeys, typingTestMode, processMatrixFrame, keymap])

  // Render-phase: writes recordingActiveRef/testLabelRef/testRunIdRef/
  // runLogLabelRef/kanaInputRef for use-typing-analytics-sink's
  // prepareAnalyticsEvent — see compute-recording-tags.ts
  // (computeRecordingTags) for the full GATE SPLIT / pristine-runId
  // reasoning behind each tag. MUST stay render-phase, never move into a
  // useEffect: a matrix frame can reach prepareAnalyticsEvent synchronously
  // within this same render (via useTypingTest's own state update), before
  // any effect registered this render would get a chance to run.
  computeRecordingTags({
    typingTest,
    typingTestMode,
    typingTestViewOnly,
    recordingActive,
    pristineRunId: pristineRunIdRef.current,
    refs: { recordingActiveRef, testLabelRef, testRunIdRef, runLogLabelRef, kanaInputRef },
  })

  // Reset matrix press-edge tracking when keymap changes or recording toggles
  // so the next frame doesn't emit stale press events against an old state.
  // The drain's completion promise is captured so the record-off effect
  // below can await the *same* drain instead of triggering (and racing) a
  // second one — see pendingDrainRef's use there.
  const pendingDrainRef = useRef<Promise<void>>(Promise.resolve())
  useEffect(() => {
    pendingDrainRef.current = resetMatrixPressTracking()
  }, [keymap, recordingActive, resetMatrixPressTracking])

  // When recording transitions off (the footer's Record toggle flips —
  // leaving a view doesn't deactivate it), finalize the open session
  // in main and flush its data for the active keyboard. Must wait for the drain the effect
  // above just kicked off (same recordingActive dependency, so it always
  // runs first in this commit) — see flushAfterPendingEmits for why.
  const prevRecordingActiveRef = useRef(recordingActive)
  useEffect(() => {
    const wasOn = prevRecordingActiveRef.current
    prevRecordingActiveRef.current = recordingActive
    if (wasOn && !recordingActive) {
      const uid = typingRecordKeyboard?.uid
      if (uid) flushAfterPendingEmits(pendingDrainRef.current, uid)
    }
  }, [recordingActive, typingRecordKeyboard, flushAfterPendingEmits])

  // Capture-phase keydown listener for typing test
  useEffect(() => {
    if (!typingTestMode || typingTestViewOnly) return
    function handler(e: KeyboardEvent) {
      if (document.querySelector('[role="dialog"]')) return
      // Inline edit fields (e.g. naming a finished result) opt out of typing
      // capture so their keystrokes reach the input instead of the test.
      if (e.target instanceof HTMLElement && e.target.dataset.ttPassthrough != null) return
      if (e.isComposing) return
      let key = e.key
      if (key === 'Process') {
        const resolved = PROCESS_CODE_TO_KEY.get(e.code)
        if (!resolved) return
        key = resolved
      }
      if (e.metaKey) return
      if (e.ctrlKey && !e.altKey) return
      e.preventDefault()
      e.stopPropagation()
      // code/shiftKey are used only by kana mode's stroke resolution
      // (kana-input.ts) — see processKeyEvent's own doc comment.
      processKeyEvent(key, e.ctrlKey, e.altKey, e.metaKey, e.code, e.shiftKey, e.repeat)
    }
    document.addEventListener('keydown', handler, true)
    return () => document.removeEventListener('keydown', handler, true)
  }, [typingTestMode, typingTestViewOnly, processKeyEvent])

  // The log of a run that had a gap taken out is discarded, as on pause.
  // Declared before the result save, which finishes the log.
  useEffect(() => {
    if (typingTest.state.gapped) runLog.discardRun(typingTest.state.runId)
  }, [typingTest.state.gapped, typingTest.state.runId, runLog.discardRun])

  const { finishedResult, nameFinishedResult, lastFinishedLog } = useTypingTestResultSave({
    typingTest,
    typingTestViewOnly,
    onSaveTypingTestResult,
    saveUnnamed,
    typingTestHistory,
    onRenameTypingTestResult,
    savedMemoryRef,
    onMemoryChangeRef,
    keyboardRef,
    flushAfterPendingEmits,
    runLog,
    lineSnapshotRef,
  })

  // Sync saved config/language from device prefs into useTypingTest
  useEffect(() => {
    const target = savedTypingTestConfig
    const json = target ? JSON.stringify(target) : ''
    if (json === lastSyncedConfigRef.current) return
    lastSyncedConfigRef.current = json
    typingTest.setConfig(target ?? DEFAULT_CONFIG)
  }, [savedTypingTestConfig, typingTest.setConfig])

  const lastSyncedLanguageRef = useRef('')
  useEffect(() => {
    const target = savedTypingTestLanguage
    if ((target ?? '') === lastSyncedLanguageRef.current) return
    lastSyncedLanguageRef.current = target ?? ''
    typingTest.setLanguage(target ?? DEFAULT_LANGUAGE)
  }, [savedTypingTestLanguage, typingTest.setLanguage])

  // Wrapped setters that persist user-initiated changes to device prefs
  const handleTypingTestConfigChange = useCallback((newConfig: TypingTestConfig) => {
    // Starting a different imported text discards the saved snapshot.
    const mem = savedMemoryRef.current
    if (mem && newConfig.mode === 'fileImport' && newConfig.textId !== mem.textId) {
      onMemoryChangeRef.current?.(undefined)
    }
    typingTest.setConfig(newConfig)
    lastSyncedConfigRef.current = JSON.stringify(newConfig)
    onTypingTestConfigChange?.(newConfig)
  }, [typingTest.setConfig, onTypingTestConfigChange])

  const handleTypingTestLanguageChange = useCallback(async (newLanguage: string) => {
    const resolved = await typingTest.setLanguage(newLanguage)
    lastSyncedLanguageRef.current = resolved
    onTypingTestLanguageChange?.(resolved)
  }, [typingTest.setLanguage, onTypingTestLanguageChange])

  // --- Memory mode handlers ---
  const pauseTypingTest = useCallback(() => {
    const mem = typingTest.captureMemory()
    if (!mem) return
    onMemoryChangeRef.current?.(mem)
    typingTest.pause()
    // Discard (never save) the run-log buffer for THIS run on pause, and
    // block it from being re-buffered once typing resumes under the same
    // runId (see run-log-recorder.ts's `discardRun()`): resume rebases
    // the run's start to now less the time typed, so this run's raw timeline
    // is already broken by the pause gap — the summary result above still
    // saves/resumes normally, just not this run's raw log.
    runLog.discardRun(typingTest.state.runId)
  }, [typingTest, runLog.discardRun])

  const resumeTypingTest = useCallback(() => {
    const mem = savedMemoryRef.current
    if (!mem) return
    void typingTest.restoreState(mem, true).then((ok) => {
      if (!ok) {
        onMemoryChangeRef.current?.(undefined)
        restartTypingTest()
      }
    })
  }, [typingTest, restartTypingTest])

  const restartTypingTestFromStart = useCallback(() => {
    onMemoryChangeRef.current?.(undefined)
    restartTypingTest()
  }, [restartTypingTest])

  // Window focus/blur listeners
  useEffect(() => {
    if (!typingTestMode || typingTestViewOnly) return
    setWindowFocused(document.hasFocus() && document.visibilityState === 'visible')
    function onBlur() { setWindowFocused(false) }
    function onFocus() { setWindowFocused(true) }
    function onVisibility() { setWindowFocused(document.visibilityState === 'visible') }
    window.addEventListener('blur', onBlur)
    window.addEventListener('focus', onFocus)
    document.addEventListener('visibilitychange', onVisibility)
    return () => {
      window.removeEventListener('blur', onBlur)
      window.removeEventListener('focus', onFocus)
      document.removeEventListener('visibilitychange', onVisibility)
    }
  }, [typingTestMode, typingTestViewOnly, setWindowFocused])

  return {
    matrixMode,
    pressedKeys,
    everPressedKeys,
    hasMatrixTester,
    handleMatrixToggle,
    handleTypingTestToggle,
    typingTest,
    handleTypingTestConfigChange,
    handleTypingTestLanguageChange,
    finishedResult,
    nameFinishedResult,
    lastFinishedLog,
    savedTypingTestMemory,
    pauseTypingTest,
    resumeTypingTest,
    restartTypingTestFromStart,
  }
}
