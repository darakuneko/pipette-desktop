// SPDX-License-Identifier: GPL-2.0-or-later
// MCP analytics tools over typing volume and speed: the summary, the WPM
// trend, the weekly report, the streak goal, the typing profile and the
// rollover rate. Aggregates only: sessions come out as a count and
// durations, never one by one.

import { DEFAULT_GOAL_DAYS, DEFAULT_GOAL_KEYSTROKES } from '../../../shared/types/pipette-settings'
import type { TypingDailySummary } from '../../../shared/types/typing-analytics'
import {
  fetchBigramAggregateForRange,
  fetchRolloverMinutesForRange,
  getPeakRecordsForScope,
  listBksMinuteForScope,
  listDailyForScope,
  listMinuteStatsForScope,
  listSessionsForScope,
} from '../../components/analyze/analyze-fetch'
import { ALL_PAIRS_LIMIT } from '../../components/analyze/analyze-constants'
import { computeWpm } from '../../components/analyze/analyze-wpm'
import { buildSessionHistogram } from '../../components/analyze/analyze-sessions'
import { buildBksRateBuckets } from '../../components/analyze/analyze-error-proxy'
import { pickBucketMs, snapBucketStartLocal, WEEK_MS } from '../../components/analyze/analyze-bucket'
import { overallRolloverRatio } from '../../components/analyze/analyze-rollover'
import { computeWeeklyReport } from '../../components/analyze/analyze-weekly-report'
import {
  byDate,
  calcGoalCycleProgress,
  calcLongestStreak,
  detectGoalAchievements,
  filterDailyWindow,
  parseLocalDate,
  toLocalDate,
} from '../../components/analyze/analyze-streak-goal'
import {
  classifyFatigue,
  classifyHandBalanceFromPairs,
  classifySfbFromPairs,
  classifySpeed,
  PROFILE_WINDOW_DAYS,
  profileWindow,
} from '../../components/analyze/analyze-typing-profile'
import { aggregateFingerPairs, buildKeycodeFingerMap } from '../../components/analyze/analyze-bigram-finger'
import { asArgs, parseDeviceScope, resolveUid, round } from './args'
import type { McpToolContext } from './context'
import {
  analyticsQuery,
  describeQuery,
  fetchSnapshot,
  fingerOverrides,
  NO_FILTERS,
  snapshotKeys,
  type AnalyticsQuery,
} from './analytics-inputs'

/** The daily rows whose local date falls in the range. */
async function dailyInRange(query: AnalyticsQuery): Promise<TypingDailySummary[]> {
  const daily = await listDailyForScope(query.uid, query.scope, ...NO_FILTERS)
  return filterDailyWindow(daily, toLocalDate(query.range.fromMs), toLocalDate(query.range.toMs - 1))
}

function totals(daily: readonly TypingDailySummary[]): { keystrokes: number; activeMs: number; activeDays: number } {
  let keystrokes = 0
  let activeMs = 0
  let activeDays = 0
  for (const d of daily) {
    keystrokes += d.keystrokes
    activeMs += d.activeMs
    if (d.keystrokes > 0) activeDays += 1
  }
  return { keystrokes, activeMs, activeDays }
}

export async function getTypingSummary(args: unknown, context: McpToolContext): Promise<unknown> {
  const query = analyticsQuery(args, context)
  const { uid, scope, range } = query
  const [daily, peaks, sessions, bksRows, minuteRows] = await Promise.all([
    dailyInRange(query),
    getPeakRecordsForScope(uid, scope, range.fromMs, range.toMs, ...NO_FILTERS),
    listSessionsForScope(uid, scope, range.fromMs, range.toMs),
    listBksMinuteForScope(uid, scope, range.fromMs, range.toMs, ...NO_FILTERS),
    listMinuteStatsForScope(uid, scope, range.fromMs, range.toMs, ...NO_FILTERS),
  ])
  const sum = totals(daily)
  const sessionSummary = buildSessionHistogram(sessions).summary
  const bks = buildBksRateBuckets({ bksRows, minuteRows, range, bucketMs: pickBucketMs(range) }).summary
  return {
    ...describeQuery(query),
    keystrokes: sum.keystrokes,
    activeMinutes: round(sum.activeMs / 60_000, 1),
    activeDays: sum.activeDays,
    wpm: round(computeWpm(sum.keystrokes, sum.activeMs), 1),
    backspacePercent: round(bks.overallBksPercent, 2),
    sessions: {
      count: sessionSummary.sessionCount,
      totalMinutes: round(sessionSummary.totalDurationMs / 60_000, 1),
      averageMinutes: round(
        sessionSummary.meanDurationMs === null ? null : sessionSummary.meanDurationMs / 60_000, 1,
      ),
    },
    peaks: {
      peakWpm: round(peaks.peakWpm?.value, 1),
      peakKeystrokesPerMinute: peaks.peakKeystrokesPerMin?.value ?? null,
      peakKeystrokesPerDay: peaks.peakKeystrokesPerDay
        ? { keystrokes: peaks.peakKeystrokesPerDay.value, date: peaks.peakKeystrokesPerDay.day }
        : null,
      longestSessionMinutes: round(
        peaks.longestSession ? peaks.longestSession.durationMs / 60_000 : null, 1,
      ),
    },
  }
}

/** At most this many points; a longer daily trend asks for weeks. */
export const WPM_TREND_MAX_POINTS = 120

/** The Monday on or before `date`, as the Analyze charts' weekly buckets
 *  start. */
function weekStart(date: string): string {
  const start = parseLocalDate(date)
  return start ? toLocalDate(snapBucketStartLocal(start.getTime(), WEEK_MS)) : date
}

export async function getWpmTrend(args: unknown, context: McpToolContext): Promise<unknown> {
  const query = analyticsQuery(args, context, { defaultRange: '90d' })
  const granularity = query.args.granularity ?? 'day'
  if (granularity !== 'day' && granularity !== 'week') throw new Error('granularity must be day or week')
  const daily = await dailyInRange(query)
  const buckets = new Map<string, TypingDailySummary[]>()
  for (const d of daily) {
    const key = granularity === 'week' ? weekStart(d.date) : d.date
    const rows = buckets.get(key)
    if (rows) rows.push(d)
    else buckets.set(key, [d])
  }
  const points = [...buckets.entries()]
    .sort(([a], [b]) => a.localeCompare(b))
    .map(([start, rows]) => {
      const sum = totals(rows)
      return { start, keystrokes: sum.keystrokes, wpm: round(computeWpm(sum.keystrokes, sum.activeMs), 1) }
    })
    .filter((p) => p.keystrokes > 0)
  return {
    ...describeQuery(query),
    granularity,
    truncated: points.length > WPM_TREND_MAX_POINTS,
    points: points.slice(-WPM_TREND_MAX_POINTS),
  }
}

/** The keyboard and device scope of the tools that read their own window
 *  (the weekly report, the streak goal, the typing profile). */
function uidAndScope(rawArgs: unknown, context: McpToolContext) {
  const args = asArgs(rawArgs)
  return { uid: resolveUid(args, context), scope: parseDeviceScope(args) }
}

export async function getWeeklyReport(args: unknown, context: McpToolContext): Promise<unknown> {
  const query = uidAndScope(args, context)
  const daily = await listDailyForScope(query.uid, query.scope, ...NO_FILTERS)
  const report = computeWeeklyReport(daily, toLocalDate(context.now()))
  const delta = (d: { changePct: number | null; trend: string }) => ({ changePct: round(d.changePct, 1), trend: d.trend })
  return {
    uid: query.uid,
    deviceScope: query.scope,
    current: { ...report.current, wpm: round(report.currentWpm, 1) },
    previous: { ...report.previous, wpm: round(report.previousWpm, 1) },
    keystrokes: delta(report.keystrokesDelta),
    wpm: delta(report.wpmDelta),
    activeDays: delta(report.activeDaysDelta),
  }
}

/** The most recent achievements listed. */
export const STREAK_ACHIEVEMENTS_SHOWN = 5

export async function getStreakGoal(args: unknown, context: McpToolContext): Promise<unknown> {
  const query = uidAndScope(args, context)
  const [daily, settings] = await Promise.all([
    listDailyForScope(query.uid, query.scope, ...NO_FILTERS),
    window.vialAPI.pipetteSettingsGet(query.uid),
  ])
  const analyze = settings?.analyze
  const goal = {
    days: analyze?.goalDays ?? DEFAULT_GOAL_DAYS,
    keystrokes: analyze?.goalKeystrokes ?? DEFAULT_GOAL_KEYSTROKES,
  }
  const history = analyze?.goalHistory ?? []
  const map = byDate(daily)
  const achievements = detectGoalAchievements(map, history, goal)
  return {
    uid: query.uid,
    deviceScope: query.scope,
    goal,
    currentCycle: calcGoalCycleProgress(map, history, goal, toLocalDate(context.now())),
    longestStreakDays: calcLongestStreak(map, history, goal),
    achievementCount: achievements.length,
    recentAchievements: achievements.slice(-STREAK_ACHIEVEMENTS_SHOWN),
  }
}

export async function getTypingProfile(args: unknown, context: McpToolContext): Promise<unknown> {
  const { uid, scope } = uidAndScope(args, context)
  const today = toLocalDate(context.now())
  const { fromDate, range } = profileWindow(today)
  const [daily, bigrams, minuteStats, snapshot, overrides] = await Promise.all([
    listDailyForScope(uid, scope, ...NO_FILTERS),
    fetchBigramAggregateForRange(uid, scope, range.fromMs, range.toMs, 'top', { limit: ALL_PAIRS_LIMIT }, ...NO_FILTERS),
    listMinuteStatsForScope(uid, scope, range.fromMs, range.toMs, ...NO_FILTERS),
    fetchSnapshot(uid, range),
    fingerOverrides(uid),
  ])
  const fingers = snapshot
    ? buildKeycodeFingerMap(snapshot, snapshotKeys(snapshot), overrides, snapshot.vialProtocol)
    : new Map()
  const pairs = aggregateFingerPairs(bigrams.view === 'top' ? bigrams.entries : [], fingers)
  const speed = classifySpeed(filterDailyWindow(daily, fromDate, today))
  const hand = fingers.size > 0 ? classifyHandBalanceFromPairs(pairs) : null
  const sfb = fingers.size > 0 ? classifySfbFromPairs(pairs) : null
  const fatigue = classifyFatigue(minuteStats, range)
  return {
    uid,
    deviceScope: scope,
    windowDays: PROFILE_WINDOW_DAYS,
    speed: { label: speed.label, wpm: round(speed.wpm, 1) },
    handBalance: hand ? { label: hand.label, leftRatio: round(hand.leftRatio) } : { label: 'unknown', leftRatio: null },
    sameFingerBigrams: sfb ? { label: sfb.label, rate: round(sfb.rate) } : { label: 'unknown', rate: null },
    fatigue: { label: fatigue.label, dropPercent: round(fatigue.dropPct, 1) },
  }
}

export async function getRollover(args: unknown, context: McpToolContext): Promise<unknown> {
  const query = analyticsQuery(args, context)
  const rows = await fetchRolloverMinutesForRange(query.uid, query.scope, query.range.fromMs, query.range.toMs, ...NO_FILTERS)
  return {
    ...describeQuery(query),
    // The share of measured key-to-key transitions where the next key
    // went down before the previous one came up; null when none was
    // measured.
    rolloverRatio: round(overallRolloverRatio(rows)),
    measuredMinutes: rows.length,
  }
}
