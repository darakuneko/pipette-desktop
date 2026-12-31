// SPDX-License-Identifier: GPL-2.0-or-later

/** In-memory buffer + join logic for the per-run raw keystroke log. Owned by
 *  `useInputModes` (one instance per editor session) and fed from three
 *  seams already wired for the existing per-minute analytics pipeline:
 *
 *  - `noteRegistration` — called from `useTypingTest.processMatrixFrame`
 *    at matrix-press REGISTRATION time (before the press may sit in the
 *    tap-hold ordering queue for up to TAPPING_TERM). Snapshots the word
 *    this press should confirm, keyed by the exact (row, col, ts) triple
 *    the eventual 'matrix' analytics event will carry — so a press that
 *    resolves late still joins back to the word it was actually typed
 *    against, not whatever word is current by the time it resolves.
 *  - `noteCharContext` — called from `useTypingTest.processKeyEvent`
 *    immediately BEFORE this same key's own char analytics emit, which is
 *    itself the FIRST place this run's state gets touched for this key
 *    (unlike a matrix press, whose registration always runs before its
 *    own possibly-deferred emit but AFTER this handler already advanced
 *    state for the same physical press — see the CHAR CORRELATION note
 *    below). Stashes the pre-advance word/expectedChar in a single slot
 *    (`pendingCharAnnotation`) for `record`'s 'char' branch, called
 *    synchronously right after, to consume.
 *  - `record` — called from `useInputModes`'s `emitAnalyticsEvent` sink,
 *    the same place every per-minute analytics event ships from. Builds
 *    keystrokes from 'matrix'/'matrix-release' events and best-effort
 *    confirms them against 'char' events (see the char-correlation note
 *    below).
 *
 *  PRIVACY: `record` only ever touches the buffer while
 *  `context.typingTestLabel` is set (an editor Typing Test run, not
 *  ambient REC input) AND `context.consentAccepted` is true AND
 *  `context.windowFocused` is true AND the event's runId matches the
 *  buffer's own — see the module doc comment on
 *  `../../shared/types/typing-run-log.ts` for the full privacy
 *  rationale. The window-focus check is checked independently here (not
 *  only trusted from the caller) as defense in depth on top of
 *  useTypingTest's own primary gate (it never even calls
 *  `noteRegistration`/`noteCharContext` while unfocused): HID matrix
 *  polling keeps running regardless of window focus — that's deliberate
 *  for the per-minute analytics pipeline — so without this gate a
 *  keystroke typed into an entirely different, unfocused application on
 *  the same keyboard would otherwise be captured verbatim. A run's buffer
 *  is memory-only until `finish()`; nothing is written to disk while a
 *  run is in progress.
 *
 *  CHAR CORRELATION (best-effort, not exact): a 'char' DOM keydown event
 *  carries no row/col, so it can't be joined to its matrix keystroke by
 *  position — only by relative arrival order. The REAL, usual ordering
 *  is char-before-matrix: a DOM keydown fires synchronously, while the
 *  matching 'matrix' analytics event arrives via ~20ms HID polling (and
 *  can be deferred further still, up to TAPPING_TERM, for a masked
 *  tap-hold key awaiting its tap/hold classification) — so a char
 *  USUALLY arrives before its own matrix press, not after. Pairing is
 *  therefore symmetric: two small bounded FIFOs, not one.
 *   - `awaitingChar` — char-producing presses that registered before
 *     their own char event arrived (the less common ordering, e.g. a
 *     tap-hold key deferred past its own char).
 *   - `pendingChars` — char events that arrived before their own press
 *     had registered (the usual ordering). `recordMatrixPress` checks
 *     this queue first and applies the verdict immediately; only when
 *     empty does the press fall back to waiting in `awaitingChar`.
 *  A matrix poll can miss a press, and some presses type nothing the window
 *  sees, so what waits longer than `PAIRING_WINDOW_MS` is dropped instead of
 *  being paired with a later keystroke. A key held for its character (Auto
 *  Shift sends it at the release) still waits while it is down, and a key
 *  repeat never takes part. Typing faster than the window can keep a shift
 *  going until the next short pause.
 *  Two more mitigations keep both queues bounded rather than exhaustive:
 *   1. Only keystrokes classified as char-producing (`producesChar`,
 *      and never a masked key resolved as `hold`) ever touch either
 *      queue — a bare modifier or a hold action would otherwise jam
 *      `awaitingChar` forever waiting for a 'char' event that will
 *      never come.
 *   2. Each queue is capped at a handful of pending entries (oldest
 *      evicted first), so one stretch of uncorrelatable input (e.g. IME
 *      composition — see `charCorrelationUnavailable`) can only desync a
 *      few keystrokes immediately following it before both queues
 *      self-heal, not the rest of the run.
 *  Backspace produces a 'char' event but confirms nothing — its
 *  keystroke is still consumed from whichever queue it lands in (so the
 *  alignment stays correct for what follows) without ever setting a
 *  correctness verdict; symmetric in both directions, see
 *  `recordChar`/`recordMatrixPress`.
 *
 *  ASYMMETRIC STALENESS (why `record` may let a 'char' payload mint/
 *  advance the buffer but never a 'matrix' one): a matrix analytics event
 *  can physically arrive up to TAPPING_TERM after the press that produced
 *  it (queued behind an unresolved tap-hold classification — see
 *  matrix-analytics-queue.ts's header and use-typing-test-matrix.ts's own
 *  comment on the tap-hold wait), so letting it
 *  advance the buffer here would risk resurrecting an already-abandoned
 *  run with a stale, unrelated press. A 'char' DOM event has no such
 *  ordering queue — it is dispatched synchronously at keydown and reaches
 *  `record` immediately, so it can never be stale in that sense. With a
 *  symmetric rule (neither kind allowed to mint the buffer), a fresh
 *  run's very first keystroke would be lost outright whenever its char
 *  arrives (the usual ordering) before ANY buffer exists: `record` would
 *  refuse to touch an absent buffer, and `noteRegistration` (matrix-only)
 *  would not have run yet either, so the char would have nowhere to go —
 *  the following press would then wait in `awaitingChar` for a char that
 *  never comes, misaligning the confirmations that follow.
 *  Only `noteRegistration` and a live 'char' payload may mint/advance the
 *  buffer; `record`'s 'matrix'/'matrix-release' branches drop on
 *  absent/mismatch instead. */

import type { TypingAnalyticsEventPayload } from '../../shared/types/typing-analytics'
import type { RunKeystroke, RunKeystrokeLog, RunWord } from '../../shared/types/typing-run-log'
import { MAX_RUN_LOG_BYTES, MAX_RUN_LOG_EVENTS } from '../../shared/types/typing-run-log'
import { producesChar } from './keycode-char-map'
import { isKanaPhysicalPositionKeycode } from './kana-input'
import type { WordResult } from './run-state'
import { qualifyingHoldMs } from './keystroke-hold'
import { MAX_TAP_HOLD_DEFER_MS } from '../../shared/qmk-settings-tapping-term'
import {
  approxByteSize,
  MAX_PARKED_RELEASES,
  MAX_PENDING_CHAR_CONFIRMATIONS,
  PAIRING_WINDOW_MS,
  RELEASE_SLACK_MS,
  pressKey,
  registrationKey,
} from './run-log-recorder-model'
import type {
  BufferedKeystroke,
  RegistrationAnnotation,
  RunLogBuffer,
  RunLogFinishMeta,
  RunLogRecordContext,
} from './run-log-recorder-model'
export type { RunLogFinishMeta, RunLogRecordContext } from './run-log-recorder-model'

export class RunLogRecorder {
  private buffer: RunLogBuffer | null = null
  /** Set by `discardRun()` (the pause path) to the paused run's own id —
   *  blocks `noteRegistration`/`noteCharContext`/`record` from
   *  re-buffering THAT SPECIFIC run again, even though it keeps the same
   *  runId across resume (see `discardRun`'s own doc comment). A plain
   *  `discard()` (consent revoked, keyboard switch, unmount) does not set
   *  this: those cases have no notion of "the same run continuing under a
   *  still-valid runId" the way pause/resume does. */
  private poisonedRunId: string | null = null
  /** Single-slot pre-advance annotation captured by `noteCharContext` for
   *  the NEXT 'char' payload `record` sees — see `noteCharContext`'s own
   *  doc comment for why one slot (not a queue) suffices. Cleared
   *  whenever the buffer is replaced by `noteRegistration` or discarded,
   *  so a leftover annotation from a superseded run can never leak onto
   *  an unrelated keystroke; NOT cleared by `record`'s own char-mint
   *  path (see its doc comment), since that path's very next statement
   *  is what consumes it for this same keystroke. */
  private pendingCharAnnotation: RegistrationAnnotation | null = null

  private newBuffer(runId: string): RunLogBuffer {
    return {
      runId,
      registrations: new Map(),
      openPresses: new Map(),
      parkedReleases: [],
      awaitingChar: [],
      pendingChars: [],
      keystrokes: [],
      eventCount: 0,
      byteEstimate: 0,
      exceeded: false,
    }
  }

  /** Snapshot a matrix press's word attribution at REGISTRATION time
   *  (see the module doc comment). `context` mirrors {@link
   *  RunLogRecordContext}'s own gate — checked here too (not only
   *  trusted from the caller, i.e. `useInputModes`'s wrapper) so this
   *  privacy-critical module can never buffer anything on its own,
   *  regardless of call-site discipline. `getExpectedChar` is a thunk
   *  rather than an already-computed value so a caller gated off (no
   *  label, no consent, or a stale `runId`) never pays for deriving
   *  it — the gate below runs BEFORE the thunk is ever invoked.
   *
   *  Unconditionally switches to a fresh buffer when `context.runId`
   *  differs from whatever is currently buffered — this is what actually
   *  advances the recorder to a new run (restart / setConfig /
   *  setLanguage). Safe to do unconditionally here specifically because
   *  a matrix press is registered synchronously at press time, never
   *  delayed — unlike `record`'s 'matrix'/'matrix-release' branches,
   *  which can see a masked key's event land up to TAPPING_TERM after the
   *  press that produced it and must not let a stale one un-discard an
   *  abandoned run this way (see the module doc comment's ASYMMETRIC
   *  STALENESS note; a 'char' payload is the one other exception). */
  noteRegistration(
    context: RunLogRecordContext, row: number, col: number, ts: number, wordIndex: number,
    getExpectedChar: () => string | undefined,
    getMistakeKey?: () => string | undefined,
  ): void {
    if (!context.typingTestLabel) return
    if (!context.consentAccepted) return
    if (!context.windowFocused) return
    if (!context.runId) return
    if (context.runId === this.poisonedRunId) return
    const runId = context.runId
    if (!this.buffer || this.buffer.runId !== runId) {
      this.buffer = this.newBuffer(runId)
      // A leftover annotation from whatever run was buffered before this
      // must never leak onto an unrelated keystroke in the new one — see
      // this field's own doc comment.
      this.pendingCharAnnotation = null
    }
    this.buffer.registrations.set(
      registrationKey(row, col, ts),
      // correctOverride is always undefined here — a matrix registration
      // has no notion of kana-mode DOM code/shift to judge with; only
      // noteCharContext (below) ever sets it.
      { wordIndex, expectedChar: getExpectedChar(), mistakeKey: getMistakeKey?.(), correctOverride: undefined },
    )
  }

  /** Snapshot a char-producing keystroke's word attribution immediately
   *  BEFORE this same key's own run-state update (see
   *  `useTypingTest.processKeyEvent`'s call site) — the DOM 'char' event
   *  is synchronous and never deferred (see the module doc comment's
   *  ASYMMETRIC STALENESS note), so unlike `noteRegistration` (which runs
   *  at HID-poll time, always AFTER this handler already advanced state
   *  for the same physical press) this is the FIRST place this run's
   *  state is read for this key at all — the resulting annotation is
   *  therefore the more accurate of the two when both exist for the same
   *  keystroke. `context` mirrors {@link RunLogRecordContext}'s own gate,
   *  checked here too for the same reason as `noteRegistration`.
   *
   *  Stores the result in {@link pendingCharAnnotation} for `record`'s
   *  'char' branch — called synchronously right after, in the same call
   *  stack (see `processKeyEvent`) — to consume; nothing else can run in
   *  between to observe or clobber it. Never mints/advances the buffer
   *  itself (that happens in `record`, see its own doc comment) — this
   *  method only ever writes the slot. */
  noteCharContext(
    context: RunLogRecordContext, wordIndex: number, expectedChar: string | undefined,
    mistakeKey?: string | undefined, correctOverride?: boolean | undefined,
  ): void {
    if (!context.typingTestLabel) return
    if (!context.consentAccepted) return
    if (!context.windowFocused) return
    if (!context.runId) return
    if (context.runId === this.poisonedRunId) return
    this.pendingCharAnnotation = { wordIndex, expectedChar, mistakeKey, correctOverride }
  }

  /** Record one analytics event already destined for the per-minute
   *  pipeline — this module's own gate (see {@link RunLogRecordContext})
   *  decides independently whether it also belongs in a run log. `sentMs` is
   *  when the event is shipped, later than its `ts` for a matrix press held
   *  back behind a tap-hold key. */
  record(context: RunLogRecordContext, payload: TypingAnalyticsEventPayload, sentMs = payload.ts): void {
    if (!context.typingTestLabel) return
    if (!context.consentAccepted) return
    if (!context.windowFocused) return
    if (!context.runId) return
    if (context.runId === this.poisonedRunId) return
    if (!this.buffer || this.buffer.runId !== context.runId) {
      // A 'char' payload may mint/advance the buffer here — see the
      // module doc comment's ASYMMETRIC STALENESS note for why this is
      // safe for 'char' specifically (never stale, unlike 'matrix'/
      // 'matrix-release', which drop on absent/mismatch below): only
      // `noteRegistration` or a live 'char' payload may advance the
      // buffer to a new run.
      if (payload.kind !== 'char') return
      this.buffer = this.newBuffer(context.runId)
    }
    const buf = this.buffer
    if (buf.exceeded) return
    switch (payload.kind) {
      case 'matrix':
        this.recordMatrixPress(buf, payload, context, sentMs)
        break
      case 'matrix-release':
        this.recordMatrixRelease(buf, payload)
        break
      case 'char':
        this.recordChar(buf, payload)
        break
    }
  }

  private pushKeystroke(buf: RunLogBuffer, keystroke: BufferedKeystroke): void {
    buf.eventCount++
    buf.byteEstimate += approxByteSize(keystroke)
    if (buf.eventCount > MAX_RUN_LOG_EVENTS || buf.byteEstimate > MAX_RUN_LOG_BYTES) {
      buf.exceeded = true
      return
    }
    buf.keystrokes.push(keystroke)
  }

  private recordMatrixPress(
    buf: RunLogBuffer, payload: Extract<TypingAnalyticsEventPayload, { kind: 'matrix' }>, context: RunLogRecordContext,
    sentMs: number,
  ): void {
    const key = registrationKey(payload.row, payload.col, payload.ts)
    const reg = buf.registrations.get(key)
    buf.registrations.delete(key)
    // No annotation captured for this press (e.g. it registered before
    // gating turned on) — nothing to attribute it to, so drop it rather
    // than guess a word index.
    if (!reg) return

    const keystroke: BufferedKeystroke = {
      pressMs: payload.ts,
      keycode: payload.keycode,
      row: payload.row,
      col: payload.col,
      wordIndex: reg.wordIndex,
      expectedChar: reg.expectedChar,
      mistakeKeyCandidate: reg.mistakeKey,
      overlapped: payload.overlap,
    }
    this.pushKeystroke(buf, keystroke)
    if (buf.exceeded) return

    // A release for THIS key may have already arrived and parked (see
    // `recordMatrixRelease`) — 'matrix-release' bypasses the tap-hold
    // ordering queue and ships immediately, while this 'matrix' press
    // event can be the one still deferred. Claim the OLDEST parked
    // release for this exact key (FIFO — see `parkedReleases`'s own doc
    // comment for why a same-key re-press must not steal a different
    // press's parked duration) and resolve immediately instead of
    // waiting in `openPresses` for a release that already happened.
    const pk = pressKey(payload.row, payload.col, payload.keycode)
    const parkedIndex = buf.parkedReleases.findIndex(
      (p) => p.row === payload.row && p.col === payload.col && p.keycode === payload.keycode,
    )
    if (parkedIndex !== -1) {
      const [parked] = buf.parkedReleases.splice(parkedIndex, 1)
      keystroke.releaseMs = keystroke.pressMs + parked.durationMs
    } else {
      buf.openPresses.set(pk, keystroke)
    }

    // A masked key resolved as `hold` never commits a character (it's a
    // layer switch), so it must never enter char confirmation at all —
    // see the module doc comment's char-correlation note, mitigation 1.
    // `producesChar` itself stays mode-agnostic; `context.kanaInput` ORs
    // in `isKanaPhysicalPositionKeycode` (kana-input.ts) so a JIS-position
    // keycode (KC_RO, KC_JYEN, ...) with no `printable` legend of its own
    // is ALSO recognized as char-producing while kana mode is typing
    // through it — see that function's own doc comment.
    const mayProduceChar = payload.action !== 'hold'
      && (producesChar(payload.keycode) || (context.kanaInput === true && isKanaPhysicalPositionKeycode(payload.keycode)))
    if (mayProduceChar) {
      // Check `pendingChars` FIRST — the real, usual ordering (see the
      // module doc comment) is char-before-matrix, so the char this
      // press should confirm has very likely already arrived and is
      // waiting here, not the other way around.
      // Since the press itself: the character of a press held back behind a
      // tap-hold key can have been sent long before the press is shipped.
      while (buf.pendingChars.length > 0 && payload.ts - buf.pendingChars[0].ts > PAIRING_WINDOW_MS) {
        buf.pendingChars.shift()
      }
      const pendingChar = buf.pendingChars.shift()
      if (pendingChar) {
        // Override the registration-time snapshot with the char's own
        // pre-advance annotation, when one was captured for it (see
        // `noteCharContext`) — it reflects this press's word more
        // accurately than the registration snapshot does (registration
        // runs AFTER this same press's char handler already advanced
        // state for it). `wordIndex: null` means no annotation was ever
        // captured (a caller that emits 'char' without `noteCharContext`
        // first) — keep the registration snapshot already on `keystroke`
        // rather than overriding with nothing.
        if (pendingChar.wordIndex !== null) {
          keystroke.wordIndex = pendingChar.wordIndex
          keystroke.expectedChar = pendingChar.expectedChar
          keystroke.mistakeKeyCandidate = pendingChar.mistakeKey
        }
        this.applyCharVerdict(keystroke, pendingChar.key, pendingChar.correctOverride)
      } else {
        buf.awaitingChar.push({ keystroke, sentMs })
        // The single push above can grow the queue past the cap by at
        // most one, so a single shift (not a loop) suffices to restore it.
        if (buf.awaitingChar.length > MAX_PENDING_CHAR_CONFIRMATIONS) buf.awaitingChar.shift()
      }
    }
  }

  /** `recordMatrixRelease` bypasses the tap-hold ordering queue (see
   *  use-typing-test-matrix.ts's own comment on why release events ship
   *  straight through `emit`), while the matching 'matrix' PRESS event for a
   *  masked key can still be sitting in that queue awaiting its tap/hold
   *  classification — so a release can physically arrive here before
   *  `recordMatrixPress` has ever run for its own press. Parking it
   *  (rather than dropping it) lets `recordMatrixPress` claim it once the
   *  press finally registers, instead of the keystroke permanently
   *  reading as "still open" (no `releaseMs`) despite having actually
   *  been released. */
  private recordMatrixRelease(buf: RunLogBuffer, payload: Extract<TypingAnalyticsEventPayload, { kind: 'matrix-release' }>): void {
    const key = pressKey(payload.row, payload.col, payload.keycode)
    const press = buf.openPresses.get(key)
    if (press) {
      buf.openPresses.delete(key)
      press.releaseMs = press.pressMs + payload.durationMs
      return
    }
    buf.parkedReleases.push({ row: payload.row, col: payload.col, keycode: payload.keycode, durationMs: payload.durationMs })
    if (buf.parkedReleases.length > MAX_PARKED_RELEASES) buf.parkedReleases.shift()
  }

  /** Shared correctness-verdict logic between the two pairing directions
   *  (a char confirming an already-registered press in `recordChar`, or a
   *  press claiming an already-arrived char in `recordMatrixPress`) — see
   *  the module doc comment's char-correlation note. Backspace produces a
   *  'char' event (see the DOM gate in useTypingTest.processKeyEvent) but
   *  confirms nothing, in either direction — the keystroke it lands on is
   *  still consumed (to keep the surrounding queue aligned) just without
   *  a misleading correctness verdict. */
  /** Also decides whether `typedChar`/`mistakeKey` land on this keystroke
   *  at all — both start UNSET (see `mistakeKeyCandidate`'s own doc
   *  comment: the candidate lives in a separate field until promoted
   *  here), and are only ever written when the verdict actually lands on
   *  `correct === false` (see `RunKeystroke.typedChar`/`mistakeKey`'s own
   *  doc comments: set ONLY on an incorrect keystroke, never on a
   *  correct OR unjudged one — a keystroke this method is never called
   *  for at all, e.g. a bare modifier press, therefore correctly never
   *  gets either field either). */
  private applyCharVerdict(keystroke: BufferedKeystroke, key: string, correctOverride?: boolean): void {
    if (key === 'Backspace') return
    if (correctOverride !== undefined) {
      // Kana mode only (see RegistrationAnnotation.correctOverride's own
      // doc comment) — `key` there is whatever ASCII/symbol the OS
      // layout reports for the physical position, structurally unrelated
      // to the かな glyph in `expectedChar`, so the default string
      // comparison below would be wrong almost always rather than merely
      // approximate. Bypasses that comparison entirely with the
      // authoritative verdict `kanaStrokeCorrect` already computed.
      keystroke.correct = correctOverride
    } else if (keystroke.expectedChar !== undefined) {
      // expectedChar (deriveExpectedChar / romajiNextExpectedChar) is
      // always the canonical, unstyled character — romaji's own
      // remainingGuide()/nextGuideChar() are never case-styled
      // (applyRomajiCaseStyle only transforms the display-only guide
      // built in useTypingTest's romajiGuide memo, not the matcher
      // itself). `key` is the raw DOM key as physically typed, so a case
      // difference from Shift can make a physically-correct press
      // compare false here — a known, accepted limitation, not fixed by
      // this comparison.
      keystroke.correct = key === keystroke.expectedChar
    }
    if (keystroke.correct === false) {
      // `key` here is the actual DOM char produced by this press — the
      // same value just compared against expectedChar above, never a
      // keycode reverse-mapping (see `typedChar`'s own doc comment).
      keystroke.typedChar = key
      keystroke.mistakeKey = keystroke.mistakeKeyCandidate
    }
  }

  /** Whether the key of a waiting press can still send a char at `ts`. */
  private mayStillType({ keystroke, sentMs }: RunLogBuffer['awaitingChar'][number], ts: number): boolean {
    if (ts - sentMs <= PAIRING_WINDOW_MS) return true
    const { pressMs, releaseMs } = keystroke
    return ts - pressMs <= MAX_TAP_HOLD_DEFER_MS && (releaseMs === undefined || ts - releaseMs <= RELEASE_SLACK_MS)
  }

  private recordChar(buf: RunLogBuffer, payload: Extract<TypingAnalyticsEventPayload, { kind: 'char' }>): void {
    // Consume the pre-advance annotation `noteCharContext` stashed for
    // THIS exact char, called synchronously right before this same
    // `record` call (see its own doc comment) — null when no such call
    // preceded this one.
    const annotation = this.pendingCharAnnotation
    this.pendingCharAnnotation = null
    if (payload.repeat) return

    while (buf.awaitingChar.length > 0 && !this.mayStillType(buf.awaitingChar[0], payload.ts)) {
      buf.awaitingChar.shift()
    }
    const keystroke = buf.awaitingChar.shift()?.keystroke
    if (!keystroke) {
      // No press waiting to confirm — this is the REAL, usual ordering
      // (see the module doc comment): the char arrived first. Queue it
      // for the matching press to claim once IT registers, rather than
      // dropping it (which is what caused the permanent off-by-one this
      // queue exists to fix — pairing this char to whatever unrelated
      // press happens to come next).
      buf.pendingChars.push({
        ts: payload.ts, key: payload.key, wordIndex: annotation?.wordIndex ?? null,
        expectedChar: annotation?.expectedChar, mistakeKey: annotation?.mistakeKey,
        correctOverride: annotation?.correctOverride,
      })
      if (buf.pendingChars.length > MAX_PENDING_CHAR_CONFIRMATIONS) buf.pendingChars.shift()
      return
    }
    // Override the registration-time snapshot with the pre-advance
    // annotation, when one was captured — see `noteCharContext`'s doc
    // comment for why it is the more accurate of the two.
    if (annotation) {
      keystroke.wordIndex = annotation.wordIndex
      keystroke.expectedChar = annotation.expectedChar
      keystroke.mistakeKeyCandidate = annotation.mistakeKey
    }
    this.applyCharVerdict(keystroke, payload.key, annotation?.correctOverride)
  }

  /** Discard the current run's buffer without saving anything. Call on
   *  consent revocation mid-run, unmount, or a keyboard switch/disconnect
   *  — cases where either recording is stopping for good or the
   *  identity of "what's being typed" is changing, so there's no
   *  expectation that more keystrokes for the SAME runId should still be
   *  recordable afterward. For the pause case specifically, see
   *  `discardRun()` instead. */
  discard(): void {
    this.buffer = null
    this.pendingCharAnnotation = null
  }

  /** Discard `runId`'s buffer AND block it from ever being re-buffered —
   *  unlike `discard()`, this survives across further `noteRegistration`/
   *  `noteCharContext`/`record` calls carrying the SAME runId, because
   *  that's exactly what a pause/resume does (the run keeps its id across
   *  the pause). Call when a gap is taken out of the run's time, and on
   *  pause: resuming rebases the run's start to now less the time typed, so
   *  this run's raw timeline is already broken by the pause gap even once
   *  typing resumes — the summary result still saves normally, just not
   *  this run's raw log, for either its pre- or post-pause portion. A
   *  later, genuinely NEW runId (restart) is unaffected — it will never
   *  equal the poisoned id, so recording resumes normally for it without
   *  any further action here. */
  discardRun(runId: string): void {
    this.buffer = null
    this.poisonedRunId = runId
    this.pendingCharAnnotation = null
  }

  /** Converts one word's buffered keystrokes to the persisted,
   *  run-relative shape, dropping the buffer-only `wordIndex` field. A
   *  keystroke whose absolute `pressMs` precedes `startedAtMs` is
   *  DROPPED rather than clamped to 0 — belt-and-braces alongside the
   *  pause-time `discardRun()` callers do (see that method's own doc
   *  comment): clamping would misrepresent a keystroke as having
   *  happened at the exact instant the run started, silently corrupting
   *  the timeline instead of just omitting the one data point that can't
   *  be placed on it. `releaseMs` still gets a defensive `Math.max(0,
   *  ...)` even though it's normally >= the (now-guaranteed-non-negative)
   *  `pressMs` by construction. */
  private convertKeystrokes(keystrokes: readonly BufferedKeystroke[], startedAtMs: number): RunKeystroke[] {
    return keystrokes
      .filter((k) => k.pressMs - startedAtMs >= 0)
      .map((k) => ({
        pressMs: k.pressMs - startedAtMs,
        releaseMs: k.releaseMs !== undefined ? Math.max(0, k.releaseMs - startedAtMs) : undefined,
        keycode: k.keycode,
        row: k.row,
        col: k.col,
        expectedChar: k.expectedChar,
        correct: k.correct,
        overlapped: k.overlapped,
        typedChar: k.typedChar,
        mistakeKey: k.mistakeKey,
      }))
  }

  /** Read-only snapshot of `runId`'s currently-buffered average-key-hold
   *  raw pair — sums `releaseMs - pressMs` (still in absolute-epoch `Date.now()`
   *  form at this point; the difference is unaffected by the eventual
   *  run-relative conversion `finish()` performs) over every buffered
   *  keystroke with an observed, positive-duration release. Unlike
   *  `finish()`, does NOT clear the buffer: `useTypingTestResultSave`
   *  calls this BEFORE `finish()` because `buildTypingTestResult` (which
   *  needs this pair) runs first, and the run log is only finalized
   *  afterward — see that hook's own ordering note. Returns a zeroed pair
   *  (never null) for an unknown/mismatched runId — the natural "nothing
   *  was recorded" case (no buffer yet, consent off, view-only, or a
   *  fresh run already replaced the buffer), the same both-or-neither-
   *  friendly shape `buildTypingTestResult` already expects (zero
   *  `holdSamples` drops the pair, see its own doc comment).
   *
   *  Two rules mirror `finish()`/`convertKeystrokes` exactly, so this
   *  snapshot never disagrees with the log `finish()` goes on to save
   *  (the History value and the timeline it links to must agree):
   *   - `startedAtMs` (the same value the caller is about to pass as
   *     `RunLogFinishMeta.startedAtMs`) drops any keystroke pressed
   *     before the run's own start (e.g. a key held during armed-
   *     waiting) — same `pressMs - startedAtMs >= 0` bound
   *     `convertKeystrokes` applies.
   *   - A buffer already past {@link MAX_RUN_LOG_EVENTS}/{@link
   *     MAX_RUN_LOG_BYTES} (`exceeded`) returns a zeroed pair rather
   *     than partial pre-cap data — `finish()` refuses to save a
   *     silently-truncated log outright (see its own doc comment); a
   *     hold mean derived from that same truncated prefix must be
   *     refused the same way, not leak into the persisted result. */
  currentRunHoldStats(runId: string, startedAtMs: number): { holdSumMs: number; holdSamples: number } {
    if (!this.buffer || this.buffer.runId !== runId) return { holdSumMs: 0, holdSamples: 0 }
    if (this.buffer.exceeded) return { holdSumMs: 0, holdSamples: 0 }
    let holdSumMs = 0
    let holdSamples = 0
    for (const k of this.buffer.keystrokes) {
      if (k.pressMs - startedAtMs < 0) continue
      const holdMs = qualifyingHoldMs(k.pressMs, k.releaseMs)
      if (holdMs !== undefined) {
        holdSumMs += holdMs
        holdSamples++
      }
    }
    return { holdSumMs, holdSamples }
  }

  /** Finalize the current run's buffer into a saveable log, joining each
   *  buffered word's keystrokes against `wordResults` (display/typed/
   *  correct) and converting every timestamp to run-relative ms. Returns
   *  null (clearing the buffer either way) when there is nothing at all
   *  to save (no submitted words AND no in-flight word — see
   *  `meta.inFlightWord`), `meta.runId` doesn't match the buffer's own
   *  runId (a stale buffer left over from an abandoned run, never
   *  advanced past by `noteRegistration`/a 'char' payload before this
   *  call — see `RunLogFinishMeta.runId`'s own doc comment), or a cap was
   *  exceeded during recording — a silently-truncated log is never
   *  saved. */
  finish(wordResults: readonly WordResult[], meta: RunLogFinishMeta): RunKeystrokeLog | null {
    const buf = this.buffer
    this.buffer = null
    if (!buf) return null
    if (buf.runId !== meta.runId) return null
    if (buf.exceeded) return null
    if (wordResults.length === 0 && !meta.inFlightWord) return null

    // Group the flat, arrival-ordered buffer back into per-word lists
    // once here (rather than keeping a live per-word map throughout the
    // run) — see `BufferedKeystroke.wordIndex`'s own doc comment for why
    // attribution is a field write during recording, not a list move.
    // Grouping preserves each word's own arrival order since `keystrokes`
    // itself is append-only in registration/arrival order.
    const byWord = new Map<number, BufferedKeystroke[]>()
    for (const k of buf.keystrokes) {
      const list = byWord.get(k.wordIndex)
      if (list) list.push(k)
      else byWord.set(k.wordIndex, [k])
    }

    const words: RunWord[] = wordResults.map((wr, index) => ({
      index,
      display: wr.word,
      typed: wr.typed,
      correct: wr.correct,
      keystrokes: this.convertKeystrokes(byWord.get(index) ?? [], meta.startedAtMs),
    }))

    // The word the run ended on without submitting (e.g. a timed run
    // expiring mid-word) — its keystrokes were buffered under this same
    // index (see `noteRegistration`/`noteCharContext`) but would
    // otherwise never be attached to any RunWord, since `wordResults`
    // only ever contains SUBMITTED words. See `RunWord.partial`.
    if (meta.inFlightWord) {
      words.push({
        index: wordResults.length,
        display: meta.inFlightWord.display,
        typed: meta.inFlightWord.typed,
        correct: false,
        partial: true,
        keystrokes: this.convertKeystrokes(byWord.get(wordResults.length) ?? [], meta.startedAtMs),
      })
    }

    return {
      runId: buf.runId,
      uid: meta.uid,
      startedAt: new Date(meta.startedAtMs).toISOString(),
      durationMs: meta.durationMs,
      mode: meta.mode,
      language: meta.language,
      charCorrelationUnavailable: meta.charCorrelationUnavailable || undefined,
      romajiInput: meta.romajiInput || undefined,
      lineBreaks: meta.lineBreaks,
      words,
    }
  }
}
