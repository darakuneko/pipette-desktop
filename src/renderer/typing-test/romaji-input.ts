// SPDX-License-Identifier: GPL-2.0-or-later

/** Romaji-mode key semantics: the guard for whether romaji judging is
 *  active for the current config/language, matcher construction/replay,
 *  and the key-event handler that dispatches into it. */

import { createRomajiMatcher, canonicalRomaji, type RomajiMatcher, type RomajiMatcherOptions } from './romaji-engine'
import type { TypingTestConfig, RomajiDetailSettings, RomajiGuide } from './types'
import { ROMAJI_INPUT_LANGUAGES, isTimeBoundedRun } from './types'
import { type TypingTestState, isSubmitKey, advanceAfterWord, runStart } from './run-state'

/** True when the romaji-keystroke matcher can operate at all for the given
 *  config, independent of whether the user has actually opted in via
 *  `romajiInput`. Per mode:
 *  - words/time: the active word-language pack is a kana pack (see
 *    `ROMAJI_INPUT_LANGUAGES`).
 *  - tatoeba: the selected pack's `language` id is a kana pack — same set,
 *    since Tatoeba kana packs reuse the monkeytype language ids.
 *  - fileImport: the loaded text's content is pure kana. This can't be
 *    derived from `config` alone (a `textId` says nothing about its
 *    content), so the caller passes in `textRomajiCapable` — sourced from
 *    the typing-test-texts store's computed `romajiCapable` meta field for
 *    the text currently loaded into the run (see `TypingTestState.romajiCapable`
 *    in run-state.ts).
 *  - quote: never capable — quotes are plain-language prose, not kana.
 *  Used both to gate the SettingsBar's Romaji button and, via
 *  `isRomajiInputActive`, to decide whether the (default-on) `romajiInput`
 *  choice is actually honored. */
export function isRomajiCapable(config: TypingTestConfig, language: string, textRomajiCapable: boolean | undefined): boolean {
  switch (config.mode) {
    case 'words':
    case 'time':
      return ROMAJI_INPUT_LANGUAGES.has(language)
    case 'tatoeba':
      return ROMAJI_INPUT_LANGUAGES.has(config.language)
    case 'fileImport':
      return textRomajiCapable === true
    case 'quote':
      return false
  }
}

/** True when the config has opted into sequential romaji-keystroke judging,
 *  independent of whether the mode/content combination is actually capable
 *  of it (see `isRomajiCapable`) — the pure "user opted in" predicate, not
 *  capability-gated. Defaults ON: `romajiInput === undefined` is treated as
 *  opted-in, and only an explicit `false` opts out — mirroring how the
 *  Romaji Settings modal's master toggle writes `false` rather than
 *  deleting the field when the user turns it off (see `RomajiSettingsModal`).
 *  `romajiInput` is persisted as-is regardless of capability — same as
 *  `punctuation`/`numbers` on words/time — so this stays true across any
 *  config/language/text sync order (e.g. a persisted config landing before
 *  the persisted language on mount); capability gating happens separately
 *  in `isRomajiInputActive`. `quote` never carries the field and is always
 *  off. */
export function isRomajiInputEnabled(config: TypingTestConfig): boolean {
  return config.mode === 'quote' ? false : config.romajiInput !== false
}

/** True when the config's Japanese input method choice
 *  (`RomajiDetailSettings.inputMethod`, see kana-input.ts) is explicitly
 *  'kana'. Default is 'romaji' — undefined (never opted into kana) reads
 *  false here, same "undefined = default" convention as every other
 *  RomajiDetailSettings field. Used by `isRomajiInputActive` below (kana
 *  selection excludes the romaji engine) and by kana-input.ts's own
 *  `isKanaInputActive` (kana selection is required for the kana engine) —
 *  the two are mutually exclusive by construction since both read this
 *  same predicate. */
export function isKanaInputSelected(config: TypingTestConfig): boolean {
  return romajiDetail(config)?.inputMethod === 'kana'
}

/** The three keystroke-judging methods a Japanese-capable config can be
 *  set to: 'direct' (plain verbatim typing, both engines off —
 *  `romajiInput: false`), 'romaji', or 'kana'. The settings modal's single
 *  3-way selector's representation (RomajiSettingsModal.tsx reads and
 *  writes it) — persisted as `romajiInput` + `romaji.inputMethod`, the
 *  same two fields `isRomajiInputActive`/`isKanaInputActive`
 *  (kana-input.ts) read; see `resolveJapaneseInputMethod`. */
export type JapaneseInputMethod = 'direct' | 'romaji' | 'kana'

/** Derives the unified 3-way selection from the config's existing
 *  `romajiInput`/`romaji.inputMethod` fields — deterministic for any
 *  stored value (a bare `romajiInput: true`/unset config with no
 *  `inputMethod` at all resolves to 'romaji', its long-standing default;
 *  `romajiInput: false` resolves to 'direct' regardless of whatever
 *  `inputMethod` happens to still be sitting in `romaji`, since that field
 *  was always inert while the master flag was off). This exactly mirrors the
 *  precedence `isRomajiInputEnabled` + `isKanaInputSelected` already
 *  apply inside `isRomajiInputActive`/`isKanaInputActive` — this function
 *  only exists so the settings UI has one read to build its selector
 *  from instead of re-deriving the same two-step check itself. */
export function resolveJapaneseInputMethod(config: TypingTestConfig): JapaneseInputMethod {
  if (!isRomajiInputEnabled(config)) return 'direct'
  return isKanaInputSelected(config) ? 'kana' : 'romaji'
}

/** True when the config opts into sequential romaji-keystroke judging
 *  (`isRomajiInputEnabled`) AND the mode/content combination is actually
 *  capable of it (`isRomajiCapable`) AND kana has not been selected as the
 *  input method instead (`isKanaInputSelected`, see kana-input.ts) — this
 *  is what actually gates whether keystrokes are judged romaji-style. The
 *  flag itself is never stripped while incapable (see
 *  `isRomajiInputEnabled`), and comes back into effect automatically once
 *  a capable language/text is selected again, without the user needing to
 *  re-toggle it. Romaji and kana are mutually exclusive engines sharing
 *  the same master enable flag and capability domain, so exactly one of
 *  `isRomajiInputActive`/`isKanaInputActive` (kana-input.ts) can ever be
 *  true for a given config/language/text combination. */
export function isRomajiInputActive(config: TypingTestConfig, language: string, textRomajiCapable: boolean | undefined): boolean {
  return isRomajiInputEnabled(config) && isRomajiCapable(config, language, textRomajiCapable) && !isKanaInputSelected(config)
}

/** Carries a config's `romajiInput`/`romaji` choice into a freshly built
 *  config of a different mode — used when switching tatoeba language or
 *  importing a new file (`TypingTestPane`'s language selector), which each
 *  build a brand-new config object from scratch rather than spreading the
 *  previous one (unlike the Pattern row's mode switch, which already
 *  carries these fields via `TypingTestSettingsBar`'s `togglesRef`).
 *  Without this, the user's explicit opt-out (`romajiInput: false`) or
 *  detail settings would silently reset to the default on every such
 *  switch. Returns `{}` for `quote` (which has no romaji fields at all) or
 *  when the source config never set them. */
export function carryRomajiFields(config: TypingTestConfig): { romajiInput?: boolean; romaji?: RomajiDetailSettings } {
  if (config.mode === 'quote') return {}
  const fields: { romajiInput?: boolean; romaji?: RomajiDetailSettings } = {}
  if (typeof config.romajiInput === 'boolean') fields.romajiInput = config.romajiInput
  const romaji = romajiDetail(config)
  if (romaji) fields.romaji = romaji
  return fields
}

/** Rebuilds a matcher for `word` by replaying every keystroke accepted so
 *  far for it. Called fresh on each read/write instead of keeping a live
 *  `RomajiMatcher` instance in React state, so state transitions (and the
 *  read-only `romajiGuide` selector) stay pure \u2014 mutation is local to this
 *  call and never escapes it, even under StrictMode's double-invoked
 *  updater functions. Word lengths are short (a handful of kana), so the
 *  replay cost is negligible. */
export function buildRomajiMatcher(word: string, keystrokes: string, opts?: RomajiMatcherOptions): RomajiMatcher {
  const matcher = createRomajiMatcher(word, opts)
  for (const key of keystrokes) matcher.acceptChar(key)
  return matcher
}

/** Keystrokes that never confirm a waiting ん by starting the next word:
 *  after a single "n", a vowel or "y" reads as な/にゃ-row kana, and "n" is
 *  ん's own second keystroke. */
const NEVER_CONFIRMS_N = /^[aiueony]/

/** True when the word at `index` ends a line and only Enter may commit it. */
function holdsForEnter(state: TypingTestState, index: number, config: TypingTestConfig): boolean {
  return state.lineBreaks.has(index) && isLineEndEnterRequired(config)
}

/** True when `char` confirms the current word's waiting final ん (see
 *  `RomajiMatcher.isPendingFinalN`) as the next word's first keystroke. A
 *  keystroke the current word accepts ("n", "n'") is always ん's own. */
function confirmsPendingN(state: TypingTestState, char: string, config: TypingTestConfig): boolean {
  const word = state.words[state.currentWordIndex]
  const next = state.words[state.currentWordIndex + 1]
  if (word === undefined || next === undefined || NEVER_CONFIRMS_N.test(char)) return false
  if (holdsForEnter(state, state.currentWordIndex, config)) return false
  const detail = romajiDetail(config)
  const matcher = buildRomajiMatcher(word, state.romajiKeystrokes, detail)
  if (!matcher.isPendingFinalN() || matcher.acceptChar(char) !== 'reject') return false
  return buildRomajiMatcher(next, '', detail).acceptChar(char) !== 'reject'
}

/** The state a keystroke is judged in: already on the next word when `char`
 *  confirms a waiting ん (that keystroke belongs to the next word), otherwise
 *  `state` itself. */
export function romajiStateForKey(state: TypingTestState, char: string, config: TypingTestConfig): TypingTestState {
  if (!confirmsPendingN(state, char, config)) return state
  return { ...state, currentWordIndex: state.currentWordIndex + 1, romajiKeystrokes: '' }
}

/** Matcher options for displaying the word at `index`: the config's detail
 *  settings, plus `doubleFinalN` when the next word's guide starts with a
 *  keystroke that cannot confirm a single "n". A line end held for Enter
 *  needs no such keystroke. */
function romajiMatcherOptions(state: TypingTestState, index: number, config: TypingTestConfig): RomajiMatcherOptions | undefined {
  const detail = romajiDetail(config)
  const next = state.words[index + 1]
  if (next === undefined || holdsForEnter(state, index, config)) return detail
  const head = buildRomajiMatcher(next, '', detail).nextGuideChar()
  return head !== undefined && NEVER_CONFIRMS_N.test(head) ? { ...detail, doubleFinalN: true } : detail
}

/** The single next character romaji judging expects for the current word —
 *  `nextGuideChar()`, which (unlike reading `remainingGuide()[0]`) never
 *  builds the guide for the rest of the word just to read one character off
 *  it. While a final ん waits on its single "n", that is the next word's
 *  first guide character, and a `key` that is ん's own second keystroke is
 *  what was expected. Used by expected-char.ts's `deriveExpectedChar`. */
export function romajiNextExpectedChar(state: TypingTestState, config: TypingTestConfig, key?: string): string | undefined {
  const index = state.currentWordIndex
  const word = state.words[index]
  const matcher = buildRomajiMatcher(word, state.romajiKeystrokes, romajiMatcherOptions(state, index, config))
  // While an ん waits on its single "n", the guide can ask for its second
  // one, as before another ん, although what follows it is taken too.
  if (key !== undefined && matcher.isPendingN()
    && buildRomajiMatcher(word, state.romajiKeystrokes, romajiDetail(config)).acceptChar(key) !== 'reject') {
    return key
  }
  if (!matcher.isPendingFinalN()) return matcher.nextGuideChar()
  const own = matcher.nextGuideChar()
  const next = state.words[index + 1]
  if (own !== undefined || next === undefined || holdsForEnter(state, index, config)) return own
  return buildRomajiMatcher(next, '', romajiMatcherOptions(state, index + 1, config)).nextGuideChar()
}

/** True when the current word's final ん waits and the next word's first key
 *  can confirm it: that word's first kana is what is expected, so a rejected
 *  keystroke is its mistake rather than ん's. `matcher` is the current
 *  word's. */
function isNextWordExpected(state: TypingTestState, matcher: RomajiMatcher, config: TypingTestConfig): boolean {
  const index = state.currentWordIndex
  return matcher.isPendingFinalN() && state.words[index + 1] !== undefined && !holdsForEnter(state, index, config)
    && !romajiMatcherOptions(state, index, config)?.doubleFinalN
}

/** The mistake-map key for a keystroke REJECTED now: the canonical spelling
 *  of the kana segment whose character is expected, on the current word or,
 *  per `isNextWordExpected`, on the next one. Used by expected-char.ts's
 *  `deriveMistakeKey` for the romaji branch; see
 *  `RomajiMatcher.currentSegmentCanonicalKey` for the best-effort caveat. */
export function currentRomajiMistakeKey(state: TypingTestState, config: TypingTestConfig): string | undefined {
  const index = state.currentWordIndex
  const detail = romajiDetail(config)
  const matcher = buildRomajiMatcher(state.words[index], state.romajiKeystrokes, detail)
  if (!isNextWordExpected(state, matcher, config)) return matcher.currentSegmentCanonicalKey()
  return buildRomajiMatcher(state.words[index + 1], '', detail).currentSegmentCanonicalKey()
}

/** Romaji Settings modal detail fields (disabledStyles / guideStyles /
 *  caseStyle), read only while `romajiInput` is honored (see
 *  `isRomajiInputActive`) — the config shape guarantees `romaji` only
 *  exists on words/time/tatoeba/fileImport configs, so this is undefined
 *  for quote. Passed straight through as `buildRomajiMatcher`'s opts: its
 *  disabledStyles/guideStyles fields structurally satisfy
 *  `RomajiMatcherOptions`, and `createRomajiMatcher` itself already
 *  normalizes an empty disabledStyles/guideStyles array, so there's
 *  nothing left to prune here. */
export function romajiDetail(config: TypingTestConfig): RomajiDetailSettings | undefined {
  return config.mode === 'quote' ? undefined : config.romaji
}

/** True when a LINE-END word must hold until Enter commits it rather than
 *  auto-advancing on completion like every other word. Reads
 *  `RomajiDetailSettings.lineEndEnter` via `romajiDetail` — default ON:
 *  undefined counts as required, and only an explicit `false` (the Romaji
 *  Settings modal's toggle) opts out.
 *  The single gate both `handleRomajiChar`'s complete-branch hold and
 *  `processRomajiKeyEvent`'s Enter-at-line-end branch check, so the two stay
 *  in sync by construction rather than by convention.
 *
 *  Exported so kana-input.ts's processKanaKeyEvent/handleKanaStroke can
 *  share this exact gate — `lineEndEnter` lives on the same
 *  `RomajiDetailSettings` object both input methods read, so there is only
 *  ever one "require Enter at line ends" setting regardless of which
 *  engine is active. */
export function isLineEndEnterRequired(config: TypingTestConfig): boolean {
  return romajiDetail(config)?.lineEndEnter !== false
}

/** Romaji-mode key semantics, dispatched once from `processKeyEvent`'s
 *  updater instead of checking `isRomajiInputActive` separately at each key
 *  kind. Space and Backspace are always no-ops in this mode — rejected
 *  keystrokes never entered the buffer, so there is nothing to undo, and
 *  romaji mode never uses Space to submit (see `handleRomajiChar`). Enter is
 *  a no-op everywhere EXCEPT to commit a LINE-END word (`state.lineBreaks`)
 *  whose romaji has reached `isComplete()` — such a word holds instead of
 *  auto-advancing on completion (see `handleRomajiChar`), matching the
 *  non-romaji Enter-at-line-end convention. Both the hold and this commit
 *  are additionally gated on `isLineEndEnterRequired` (the Romaji Settings
 *  modal's "Enter at line ends" toggle, default on): when the user has
 *  turned it off, a line-end word never holds in the first place (see
 *  `handleRomajiChar`), so `currentWordIndex` has already moved past it by
 *  the time Enter is pressed — the explicit check below is
 *  belt-and-suspenders documentation of that invariant, not a second
 *  independent gate. A printable character starts the run from 'waiting'
 *  before being fed to the matcher; Enter never starts the run from
 *  'waiting' (mirrors the romaji policy of only a printable char doing
 *  so). Every other key (multi-char names like Shift/Control) passes
 *  through untouched, matching the non-romaji fallback. IME composition
 *  input is gated separately in `processCompositionEnd`, not here. */
export function processRomajiKeyEvent(state: TypingTestState, key: string, config: TypingTestConfig, language: string): TypingTestState {
  if (isSubmitKey(key)) return state
  if (key === 'Enter') {
    if (state.status !== 'running') return state
    if (state.currentWordIndex >= state.words.length) return state
    const word = state.words[state.currentWordIndex]
    const matcher = buildRomajiMatcher(word, state.romajiKeystrokes, romajiDetail(config))
    if (matcher.isComplete() && state.lineBreaks.has(state.currentWordIndex) && isLineEndEnterRequired(config)) {
      // A final ん still waiting on its single "n" completes its segment here.
      const held = matcher.isPendingFinalN() ? completeSegment(state, word.slice(matcher.completedKanaCount())) : state
      return commitRomajiWord(held, matcher, config, language)
    }
    return state
  }
  if (key === 'Backspace') return state
  if (key.length === 1) {
    const current = state.status === 'waiting' ? { ...state, status: 'running' as const, ...runStart() } : state
    return handleRomajiChar(current, key, config, language)
  }
  return state
}

/** Atomic word-advance commit shared by `handleRomajiChar`'s auto-advance
 *  path and `processRomajiKeyEvent`'s Enter-at-line-end path: pushes the
 *  finished word into `wordResults` (typed spelling read from `matcher`),
 *  resets the word-scoped fields (`currentInput`/`romajiKeystrokes`/
 *  `missedPositions`), advances `currentWordIndex`, and replaces
 *  `romajiSegmentErred` with `romajiNextSegmentErred`, the next word's own —
 *  a printable keystroke rejected AFTER completion while a line-end word is
 *  held (see `handleRomajiChar`) sets the former, and it must not leak into
 *  the next word's mistake attribution. Delegates the actual run-continuation/refill/finish
 *  decision to `advanceAfterWord`, same as the non-romaji Space/Enter path. */
function commitRomajiWord(state: TypingTestState, matcher: RomajiMatcher, config: TypingTestConfig, language: string): TypingTestState {
  const word = state.words[state.currentWordIndex]
  const base: TypingTestState = {
    ...state,
    wordResults: [...state.wordResults, { word, typed: matcher.typedRomaji(), correct: true }],
    currentInput: '',
    romajiKeystrokes: '',
    missedPositions: [],
    currentWordIndex: state.currentWordIndex + 1,
    romajiSegmentErred: state.romajiNextSegmentErred,
    romajiNextSegmentErred: false,
  }
  return advanceAfterWord(base, config, language)
}

/** Tallies one mistake for a just-completed kana segment if any keystroke
 *  in it was rejected, keyed by the segment's canonical romaji spelling. */
function completeSegment(state: TypingTestState, kana: string): TypingTestState {
  if (!state.romajiSegmentErred) return state
  const key = canonicalRomaji(kana)
  return { ...state, mistakes: { ...state.mistakes, [key]: (state.mistakes[key] ?? 0) + 1 }, romajiSegmentErred: false }
}

/** Sequential romaji-keystroke judging (romajiInput mode). Unlike
 *  `handleChar`, correctness is counted per keystroke rather than per word:
 *  an accepted keystroke (including the one that completes a kana segment)
 *  is a correct char, a rejected one is an incorrect char and leaves the
 *  matcher's position untouched (nothing is appended to currentInput or
 *  the keystroke buffer). Completing the whole word auto-advances via
 *  `commitRomajiWord` — UNLESS the current word is a LINE-END word
 *  (`state.lineBreaks`, real lines from tatoeba/fileImport) AND
 *  `isLineEndEnterRequired(config)` (the Romaji Settings modal's "Enter at
 *  line ends" toggle, default on): such a word instead holds (keystrokes
 *  still accumulate, so a printable char typed while held keeps flowing
 *  through the matcher normally — see below) until `processRomajiKeyEvent`'s
 *  Enter handler commits it, matching the non-romaji Enter-at-line-end
 *  convention. With the toggle off, a line-end word commits immediately on
 *  completion exactly like any other word, and Enter goes back to being a
 *  no-op everywhere (see
 *  `processRomajiKeyEvent`'s doc comment). Space is blocked in this mode
 *  regardless (see `processRomajiKeyEvent`), so there is no separate
 *  Space-triggered finalize path to keep in sync for non-line-end words.
 *
 *  A word-final ん typed as a single "n" waits (a second "n" may follow).
 *  The next word's first keystroke commits it and counts on that word (see
 *  `confirmsPendingN`); on the run's final word, which nothing follows, the
 *  single "n" commits at once.
 *
 *  Mistake tracking (romaji mode): a rejected keystroke marks the kana
 *  segment whose character is expected as erred, without touching `mistakes`
 *  itself. That is `romajiSegmentErred`, the segment in progress, except
 *  while a final ん waits for a next word that can confirm it, where it is
 *  `romajiNextSegmentErred` (see `isNextWordExpected`), which stays on that
 *  word even if ん then gets its second "n". A segment is tallied by
 *  `completeSegment` when `completedKanaCount()` advances across a
 *  keystroke, or when a waiting ん is committed by the next word's first
 *  keystroke or as the run's final word: one mistake per erred segment,
 *  keyed by the canonical romaji spelling of its kana, however many
 *  keystrokes were rejected. Enter at a line end does the same for a still
 *  waiting ん; a keystroke rejected after a complete word held for Enter is
 *  no segment's mistake. */
function handleRomajiChar(state: TypingTestState, char: string, config: TypingTestConfig, language: string): TypingTestState {
  if (state.currentWordIndex >= state.words.length) return state

  const word = state.words[state.currentWordIndex]
  const matcher = buildRomajiMatcher(word, state.romajiKeystrokes, romajiDetail(config))
  const kanaBefore = matcher.completedKanaCount()
  const result = matcher.acceptChar(char)

  if (result === 'reject') {
    if (confirmsPendingN(state, char, config)) {
      const committed = commitRomajiWord(completeSegment(state, word.slice(kanaBefore)), matcher, config, language)
      return handleRomajiChar(committed, char, config, language)
    }
    const rejected = { ...state, incorrectChars: state.incorrectChars + 1 }
    return isNextWordExpected(state, matcher, config)
      ? { ...rejected, romajiNextSegmentErred: true }
      : { ...rejected, romajiSegmentErred: true }
  }

  let held: TypingTestState = {
    ...state,
    romajiKeystrokes: state.romajiKeystrokes + char,
    // One accepted keystroke confirms exactly one character in this mode
    // (see `TypingTestState.confirmedChars`) — rejects don't advance it.
    correctChars: state.correctChars + 1,
    confirmedChars: state.confirmedChars + 1,
  }
  const kanaAfter = matcher.completedKanaCount()
  if (kanaAfter > kanaBefore) held = completeSegment(held, word.slice(kanaBefore, kanaAfter))

  if (!matcher.isComplete() || holdsForEnter(state, state.currentWordIndex, config)) return held
  if (result === 'complete') return commitRomajiWord(held, matcher, config, language)
  // Still extendable: a waiting final ん, which only a following word can
  // confirm.
  if (!matcher.isPendingFinalN() || isTimeBoundedRun(config) || state.currentWordIndex < state.words.length - 1) return held
  return commitRomajiWord(completeSegment(held, word.slice(kanaAfter)), matcher, config, language)
}

/** Full-run per-word canonical romaji table (romajiInput mode only),
 *  unbounded and index-aligned with `state.words` — the source `words`
 *  field of the guide `TypingTestView` line-synchronizes against the
 *  reading window's own line structure (see `RomajiGuide`'s doc comment).
 *  Deliberately separate from `buildRomajiGuideProgress` below: building
 *  this table runs a full `RomajiMatcher` over every word in the run
 *  (O(n) in word count), so it must only rebuild when the run's word list
 *  itself changes (fresh run / time-mode refill) — never on every
 *  keystroke. `useTypingTest` memoizes this separately from the
 *  keystroke-reactive half for exactly that reason (dependency set is
 *  `[state.words, ...]`, deliberately NOT `state.romajiKeystrokes`).
 *  Returns null once romaji judging isn't active for this config/language. */
export function buildRomajiWordsTable(config: TypingTestConfig, language: string, state: TypingTestState): string[] | null {
  if (!isRomajiInputActive(config, language, state.romajiCapable)) return null
  return state.words.map((w, i) => buildRomajiMatcher(w, '', romajiMatcherOptions(state, i, config)).remainingGuide())
}

/** Current word's romaji progress (romajiInput mode only), re-derived from
 *  the accepted keystroke history on every call rather than stored on
 *  state directly — see `buildRomajiMatcher`. `lineCount` is the total
 *  number of guide lines to show (`RomajiDetailSettings.guideLineCount`,
 *  default 1); `showRow` is false only at count 0 — kanaCompleted (for
 *  WordDisplay's coloring) is always computed regardless, since it must
 *  keep working even when the row itself is hidden. Returns null once
 *  romaji judging isn't active for this config/language, or the run has no
 *  current word left. Pure, and deliberately excludes the `words` table
 *  (see `buildRomajiWordsTable`) — the caller (`useTypingTest`) composes
 *  the two into a full `RomajiGuide` and applies `applyRomajiCaseStyle`
 *  once over the merged object. */
export function buildRomajiGuideProgress(config: TypingTestConfig, language: string, state: TypingTestState): Omit<RomajiGuide, 'words'> | null {
  if (!isRomajiInputActive(config, language, state.romajiCapable)) return null
  if (state.currentWordIndex >= state.words.length) return null
  const word = state.words[state.currentWordIndex]
  const detail = romajiDetail(config)
  const matcher = buildRomajiMatcher(word, state.romajiKeystrokes, romajiMatcherOptions(state, state.currentWordIndex, config))
  const lineCount = detail?.guideLineCount ?? 1
  const remaining = matcher.remainingGuide()
  // Nothing left to type on this word: the next keystroke is the next word's
  // first.
  const nextWordDue = remaining === '' && isNextWordExpected(state, matcher, config)
  return {
    ...(nextWordDue ? { nextWordDue } : {}),
    typed: matcher.typedRomaji(),
    remaining,
    kanaCompleted: matcher.completedKanaCount(),
    lineCount,
    showRow: lineCount > 0,
  }
}
