// How the dashboard words the work behind a sprint: what it cost, how often a check repeated, and
// which requests belong to which issue's run. Now, the issue page and the sprint record share these
// words so their figures compare.

import type { IssueRow, LaunchRow, Position, Repetition, Request, Spend } from '../api/types.gen.ts'
import { when } from './time.ts'
import { activityWords, ENDING, failure, PHASE, problemWords, STEP_NAME } from './vocabulary.ts'

/**
 * A scope's cost: the sum of reported prices, a real zero included, and what has no price yet
 * (`pending`, still running) or will have none (`unreported`). A scope with no launch costs a
 * dash, and one with no reported price has no amount.
 */
export function spendWords(spend: Spend): { amount: string; unpriced: string | null } {
  if (spend.launches === 0) {
    return { amount: '—', unpriced: null }
  }
  const unpriced = [spend.pending > 0 && 'pending', spend.uncosted > 0 && 'unreported'].filter(
    (w): w is string => w !== false
  )
  const priced = spend.launches - spend.pending - spend.uncosted
  if (priced === 0) {
    const words = unpriced.join(' + ')
    return { amount: words.charAt(0).toUpperCase() + words.slice(1), unpriced: null }
  }
  return {
    amount: `$${spend.costUsd.toFixed(2)}`,
    unpriced: unpriced.length === 0 ? null : `+ ${unpriced.join(' + ')}`,
  }
}

/** The spend of `runs`, counted as the server counts a scope's, so a role's cost reads like a sprint's. */
export function spendOf(runs: readonly LaunchRow[]): Spend {
  return {
    launches: runs.length,
    costUsd: runs.reduce((sum, r) => sum + (r.costUsd ?? 0), 0),
    pending: runs.filter((r) => r.costUsd === null && r.endedAt === null).length,
    uncosted: runs.filter((r) => r.costUsd === null && r.endedAt !== null).length,
  }
}

const NUMBER = ['no', 'one', 'two', 'three', 'four', 'five', 'six', 'seven', 'eight', 'nine']

function times(n: number, what: string): string {
  return `${NUMBER[n] ?? String(n)} ${what}${n === 1 ? '' : 's'}`
}

/** One series as the owner reads it: "Round 3 after two corrections". */
function seriesWords(r: Repetition): string {
  const round = `Round ${r.round ?? 1}`
  return r.corrections === null || r.corrections === 0
    ? round
    : `${round} after ${times(r.corrections, 'correction')}`
}

/**
 * The check a series repeats, as the owner tells it from the work under way: a test review names
 * the task of the current plan it checks, says it checked work of an earlier plan, or says that
 * task is unknown, so a repeated review of other work never reads as the current task's.
 */
function checkWords(r: Repetition): string {
  if (r.step !== 'test-review') {
    return STEP_NAME[r.step]
  }
  if (r.task !== null) {
    return `${STEP_NAME[r.step]} of task ${r.task}`
  }
  return r.earlierPlan
    ? `${STEP_NAME[r.step]} from an earlier plan`
    : `${STEP_NAME[r.step]}, task unknown`
}

/**
 * The repeated checks of an issue's current phase: a check past its first round, or one whose
 * findings were corrected. A lone review of the whole change reads as the issue's own rounds;
 * otherwise each names its check. `null` when nothing repeated.
 */
export function repetitionWords(repetition: readonly Repetition[]): string | null {
  const repeated = repetition.filter((r) => (r.round ?? 1) > 1 || (r.corrections ?? 0) > 0)
  const [only] = repeated
  if (only === undefined) {
    return null
  }
  if (repeated.length === 1 && only.step !== 'test-review') {
    return seriesWords(only)
  }
  return repeated
    .map((r) => {
      const words = seriesWords(r)
      return `${checkWords(r)}: ${words.charAt(0).toLowerCase()}${words.slice(1)}`
    })
    .join(' · ')
}

/** Whether `request` waits on the run of `key` in `sprint`: the same key in another sprint is other work. */
export function concerns(request: Request, key: string, sprint: string | null): boolean {
  return request.issue === key && request.sprint === sprint
}

/** The issue page of one run of `key`, its sprint named so a reopened key never shows another run. */
export function issuePath(key: string, sprint: string | null): string {
  const path = `/issues/${encodeURIComponent(key)}`
  return sprint === null ? path : `${path}?${new URLSearchParams({ sprint }).toString()}`
}

/** The record of sprint `id`, as Records opens it. */
export function sprintPath(id: string): string {
  return `/sprints#sprint-${encodeURIComponent(id)}`
}

/** What links a wait for a free place to the limit that makes it, in Pace and limits. */
export const LIMITS_WORDS = 'Settings limits how many run at once'

/** What a waiting issue waits on before it starts; empty when nothing is recorded. */
function waitWords(position: Position): string {
  const wait = position.wait
  if (wait === null) {
    return ''
  }
  if (wait.reason === 'place') {
    return wait.heldBy.length === 0
      ? 'Starts when an issue ends'
      : `Starts when ${wait.heldBy.join(' or ')} ends`
  }
  if (wait.lost !== null) {
    return `The lead resolves ${wait.lost}, which ended without merging`
  }
  return `After ${wait.keys.join(' and ')} ${wait.keys.length === 1 ? 'merges' : 'merge'}`
}

/** Where an issue's run stands, as Now's row and the issue page both say it. */
export interface Standing {
  /** What it is doing, or how it ended. */
  head: string
  /** The owner holds it. */
  yours: boolean
  /** What says more about it: the activity, the wait, or when and why it ended. */
  detail: string
  /** The detail names a problem the lead is handling. */
  problem: boolean
  /** It waits for a free place: the detail continues with `LIMITS_WORDS`, linked to the limit. */
  limits: boolean
}

/**
 * Where the run of an issue stands: ended, waiting for the owner (`waits`, or a position that
 * says so), waiting to start, or at work in its phase, held while the factory is paused.
 */
export function standing(
  work: Pick<IssueRow, 'now' | 'endingReason' | 'repetition'>,
  waits: boolean,
  now: Date
): Standing {
  const p = work.now
  if (p.ended !== null) {
    const at = p.endedAt === null ? null : when(p.endedAt, now)
    return {
      head: ENDING[p.ended],
      yours: false,
      detail: [at, work.endingReason].filter((w) => w !== null).join(' · '),
      problem: false,
      limits: false,
    }
  }
  if (waits || p.section === 'you') {
    const detail = p.phase === null ? '' : PHASE[p.phase]
    return { head: 'Waiting for you', yours: true, detail, problem: false, limits: false }
  }
  if (p.section === 'waiting-to-start') {
    return {
      head: 'Waiting to start',
      yours: false,
      detail: waitWords(p),
      problem: false,
      limits: p.wait?.reason === 'place',
    }
  }
  const phase = p.phase === null ? 'In progress' : PHASE[p.phase]
  const problem = failure(p)
  const repeated = repetitionWords(work.repetition)
  const task = p.task === null ? null : `Task ${p.task.number} of ${p.task.of}`
  const doing = problem === null ? activityWords(p) : `Problem: ${problemWords(problem)}`
  const detail = p.onHold ? [task, repeated] : [doing, repeated]
  return {
    head: p.onHold ? `${phase} · On hold` : phase,
    yours: false,
    detail: detail.filter((w) => w !== null && w !== '').join(' · '),
    problem: problem !== null && !p.onHold,
    limits: false,
  }
}
