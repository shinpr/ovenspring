// The words the dashboard shows for each code the API returns. The glance layer (Now) uses short
// fixed words; the read layer (Issue, Activity, Events) uses sentences that name who acts.

import type {
  Activity,
  Ask,
  Cause,
  Cli,
  DocumentKind,
  Ending,
  ErrorKey,
  ErrorNow,
  EventLine,
  JsonValue,
  LaunchRow,
  Phase,
  Position,
  Preparation,
  Role,
  RunResult,
  Scale,
  Step,
  TrackerKind,
  Upcoming,
} from '../api/types.gen.ts'
import { duration, span } from './time.ts'

export const PHASE: Record<Phase, string> = {
  requirements: 'Requirements',
  design: 'Design',
  build: 'Build',
  review: 'Review',
  merge: 'Merge',
}

const ACTIVITY: Record<Activity, string> = {
  'reading-the-issue': 'Reading the issue',
  'writing-the-prd': 'Writing the PRD',
  'reviewing-the-prd': 'Reviewing the PRD',
  'reading-the-code': 'Reading the code',
  'choosing-documents': 'Choosing documents',
  'making-a-prototype': 'Making a prototype',
  'reading-the-screens': 'Reading the screens',
  'writing-the-ui-spec': 'Writing the UI Spec',
  'reviewing-the-ui-spec': 'Reviewing the UI Spec',
  'recording-decisions': 'Recording decisions',
  'reviewing-decisions': 'Reviewing decisions',
  'writing-the-design': 'Writing the design',
  'reviewing-the-design': 'Reviewing the design',
  'comparing-designs': 'Comparing designs',
  'writing-test-plans': 'Writing test plans',
  planning: 'Planning',
  'reviewing-the-plan': 'Reviewing the plan',
  'splitting-tasks': 'Splitting tasks',
  implementing: 'Implementing',
  'reviewing-tests': 'Reviewing tests',
  'quality-checks': 'Quality checks',
  committing: 'Committing',
  'reviews-running': 'Reviews running',
  'applying-findings': 'Judging findings',
  rechecking: 'Rechecking',
  pushing: 'Pushing',
  'waiting-for-ci': 'Waiting for CI',
  'fixing-ci': 'Fixing CI',
  'resolving-a-conflict': 'Resolving a conflict',
  'waiting-for-bots': 'Waiting for bots',
  'waiting-for-approval': 'Waiting for a GitHub review',
  'checking-merge': 'Checking merge',
  'blocked-on-git-hub': 'Blocked by GitHub',
}

/** A cause the lead is finding a way past because something could not go on. */
export type Failure = Exclude<Cause, { cause: 'unsettled' }>

/**
 * What the lead is finding a way past as a failure, or null. Reviews whose findings remain are
 * the lead's ordinary work, not a failure.
 */
export function failure(now: Position): Failure | null {
  return now.problem === null || now.problem.cause === 'unsettled' ? null : now.problem
}

/** A step's name as it reads in running text: "design review", "PRD review". */
function inText(step: Step): string {
  const name = STEP_NAME[step]
  return /^(PRD|UI) /.test(name) ? name : `${name.charAt(0).toLowerCase()}${name.slice(1)}`
}

/** The reviews as one phrase: "design review", "code and security review". */
function reviewNames(steps: readonly Step[]): string {
  const names = steps.map(inText)
  const last = names.pop() ?? ''
  return [...names.map((n) => n.replace(/ review$/, '')), last].join(' and ')
}

/** What an issue in progress is doing, in three words or fewer. */
export function activityWords(now: Position): string {
  if (now.task !== null) {
    return `Task ${now.task.number} of ${now.task.of}`
  }
  if (now.problem?.cause === 'unsettled') {
    return `Addressing ${reviewNames(now.feedback)} feedback`
  }
  return now.activity === null ? '' : ACTIVITY[now.activity]
}

export const ASK: Record<Ask, string> = {
  'answer-question': 'Answer a question',
  'approve-prd': 'Approve PRD',
  'approve-prototype': 'The prototype shows the layout and wording we plan to implement.',
  'approve-design': 'Approve design',
  'approve-merge': 'Approve merge',
  'merge-on-github': 'Merge on GitHub',
  'approve-on-github': 'Approve on GitHub',
  'approve-recovery': 'Approve recovery',
  'resolve-stop': 'Resolve a stop',
  'approve-sprint-proposal': 'Approve sprint proposal',
  'close-sprint': 'Close the sprint',
}

/** What the lead is finding a way past, after "Problem: ". */
export function problemWords(cause: Failure): string {
  switch (cause.cause) {
    case 'step':
      return `${STEP_NAME[cause.step]} stopped`
    case 'sent-back':
      return 'Escalation reached'
    case 'dependency-lost':
      return 'dependency dropped'
    case 'pull-closed':
      return 'PR closed'
    case 'push':
      return 'push refused'
    case 'operation':
      return `${cause.operation} failing`
  }
}

export const ENDING: Record<Ending, string> = {
  merged: 'Merged',
  closed: 'Closed: already done',
  dropped: 'Dropped',
  canceled: 'Canceled by you',
  held: 'Held for the review',
}

export const ROLE: Record<Role, string> = {
  lead: 'Lead',
  executor: 'Executor',
  reviewer: 'Reviewer',
  analyzer: 'Analyzer',
}

export const CLI: Record<Cli, string> = {
  claude: 'Claude Code',
  codex: 'Codex',
  opencode: 'OpenCode',
  agy: 'Antigravity',
}

/** What an Antigravity run loads beyond the factory's choices, shown wherever agy is chosen. */
export const AGY_LOADS =
  'Runs also use your own Antigravity hooks, skills, MCP servers and plugins, and its built-in skills.'

const SCALE: Record<Scale, string> = {
  small: 'Small',
  medium: 'Medium',
  large: 'Large',
  unresolved: 'Not decided yet',
}

/** Each step as the noun a problem names. */
export const STEP_NAME: Record<Step, string> = {
  requirements: 'Requirements',
  prd: 'PRD',
  'prd-review': 'PRD review',
  'codebase-analysis': 'Code reading',
  'scope-check': 'Scope check',
  prototype: 'Prototype',
  'ui-analysis': 'Screen reading',
  'ui-spec': 'UI Spec',
  'ui-spec-review': 'UI Spec review',
  adr: 'Decision record',
  'adr-review': 'Decision review',
  design: 'Design',
  'design-review': 'Design review',
  'design-sync': 'Design comparison',
  'test-design': 'Test plans',
  'work-plan': 'Plan',
  'plan-review': 'Plan review',
  decompose: 'Task split',
  implement: 'Implementation',
  'test-review': 'Test review',
  quality: 'Quality checks',
  'code-review': 'Code review',
  'security-review': 'Security review',
  'scope-review': 'Scope review',
  'rerun-check': 'Recheck',
  'review-response': 'Judging findings',
  'fix-ci': 'CI fix',
  'merge-base': 'Conflict resolution',
  exception: 'Problem handling',
  'sprint-plan': 'Sprint proposal',
  facts: 'Sprint facts',
  'sprint-review': 'Sprint review',
  'agreements-check': 'Agreements check',
  conversation: 'Conversation',
  'run-commands': 'Finding how the product runs',
}

/** What a run of each step did, after the role's name: "Reviewer reviewed the design". */
const STEP_DID: Record<Step, string> = {
  requirements: 'read the issue',
  prd: 'wrote the PRD',
  'prd-review': 'reviewed the PRD',
  'codebase-analysis': 'read the code',
  'scope-check': 'decided which documents it needs',
  prototype: 'made the prototype',
  'ui-analysis': 'read the screens',
  'ui-spec': 'wrote the UI Spec',
  'ui-spec-review': 'reviewed the UI Spec',
  adr: 'recorded the decisions',
  'adr-review': 'reviewed the decisions',
  design: 'wrote the design',
  'design-review': 'reviewed the design',
  'design-sync': 'compared it with the other designs',
  'test-design': 'wrote the test skeletons',
  'work-plan': 'wrote the work plan',
  'plan-review': 'reviewed the work plan',
  decompose: 'split the plan into tasks',
  implement: 'implemented the change',
  'test-review': 'checked the tests',
  quality: 'ran the quality checks',
  'code-review': 'reviewed the code',
  'security-review': 'reviewed security',
  'scope-review': 'reviewed scope',
  'rerun-check': 'chose what to recheck',
  'review-response': 'judged the findings',
  'fix-ci': 'fixed CI',
  'merge-base': 'resolved a conflict',
  exception: 'looked into a problem',
  'sprint-plan': 'proposed the sprint',
  facts: "gathered the sprint's facts",
  'sprint-review': 'wrote the sprint review',
  'agreements-check': 'checked the working agreements',
  conversation: 'answered you',
  'run-commands': 'found how the product runs',
}

/** What a run of each step is doing while it runs, after "is": "Reviewer is reviewing the design". */
const STEP_DOING: Record<Step, string> = {
  requirements: 'reading the issue',
  prd: 'writing the PRD',
  'prd-review': 'reviewing the PRD',
  'codebase-analysis': 'reading the code',
  'scope-check': 'deciding which documents it needs',
  prototype: 'making the prototype',
  'ui-analysis': 'reading the screens',
  'ui-spec': 'writing the UI Spec',
  'ui-spec-review': 'reviewing the UI Spec',
  adr: 'recording the decisions',
  'adr-review': 'reviewing the decisions',
  design: 'writing the design',
  'design-review': 'reviewing the design',
  'design-sync': 'comparing it with the other designs',
  'test-design': 'writing the test skeletons',
  'work-plan': 'writing the work plan',
  'plan-review': 'reviewing the work plan',
  decompose: 'splitting the plan into tasks',
  implement: 'implementing the change',
  'test-review': 'checking the tests',
  quality: 'running the quality checks',
  'code-review': 'reviewing the code',
  'security-review': 'reviewing security',
  'scope-review': 'reviewing scope',
  'rerun-check': 'choosing what to recheck',
  'review-response': 'judging the findings',
  'fix-ci': 'fixing CI',
  'merge-base': 'resolving a conflict',
  exception: 'looking into a problem',
  'sprint-plan': 'proposing the sprint',
  facts: "gathering the sprint's facts",
  'sprint-review': 'writing the sprint review',
  'agreements-check': 'checking the working agreements',
  conversation: 'answering you',
  'run-commands': 'finding how the product runs',
}

const plural = (n: number, one: string): string => `${n} ${one}${n === 1 ? '' : 's'}`

type Detail = LaunchRow['detail']

/**
 * What a run that answered review findings did or is doing: "judged the 3 findings". Its detail
 * carries the findings whichever step answered them: the executor's review response, or the lead
 * rewriting a document it wrote.
 */
function judged(d: Detail): string | undefined {
  if (d.judging !== null) {
    return `is judging the ${plural(d.judging, 'finding')}`
  }
  return d.applied === null || d.declined === null
    ? undefined
    : `judged the ${plural(d.applied + d.declined, 'finding')}`
}

/** How a judgment of review findings came out: "2 applied · 1 declined". */
function judgment(d: Detail): string | undefined {
  if (d.applied === null || d.declined === null) {
    return undefined
  }
  const parts = [
    d.applied > 0 ? `${d.applied} applied` : '',
    d.declined > 0 ? `${d.declined} declined` : '',
  ].filter(Boolean)
  return parts.length === 0 ? undefined : parts.join(' · ')
}

/** What a run did or is doing, by step, where its output names more than its step does. */
const NAMED: Partial<Record<Step, (run: LaunchRow) => string | undefined>> = {
  implement: (run) => {
    const d = run.detail
    if (d.task === null) {
      return undefined
    }
    const { number, of, name } = d.task
    const task = `task ${number} of ${of}${name === null ? '' : `: ${name}`}`
    return stepWords(run, `implementing ${task}`, `implemented ${task}`)
  },
  decompose: ({ detail: d }) =>
    d.tasks === null ? undefined : `split the plan into ${plural(d.tasks, 'task')}`,
  requirements: ({ detail: d }) => {
    if (d.closed) {
      return 'read the issue and found it needs no change'
    }
    return d.scale === null ? undefined : `read the issue and judged it ${SCALE[d.scale]}`
  },
}

const DOCUMENT_NAME: Record<DocumentKind, string> = {
  prototype: 'prototype',
  'ui-spec': 'UI Spec',
  adr: 'ADR',
  'design-doc': 'Design Doc',
}

/** The documents a scope check chose: "prototype, UI Spec, Design Doc", "Design Doc only". */
function documents(chosen: readonly DocumentKind[]): string {
  if (chosen.length === 0) {
    return 'none: a small change goes straight to building'
  }
  const names = chosen.map((d) => DOCUMENT_NAME[d])
  return names.length === 1 ? `${names[0] ?? ''} only` : names.join(', ')
}

/** What a preparation turn did, before the step it prepares: "found nothing to ask you". */
const PREPARED: Record<Preparation, string> = {
  unsettled: 'checked whether to ask you anything',
  'nothing-to-ask': 'found nothing to ask you',
  told: 'told you something',
  asked: 'asked you a question',
}

/** What a preparation turn did or is doing: "asked you a question before reading the code". */
function prepared(run: LaunchRow, preparation: Preparation, running: boolean): string {
  const what = running ? 'is checking whether to ask you anything' : PREPARED[preparation]
  return `${what} before ${STEP_DOING[run.step]}`
}

/**
 * What the run's step did, is doing, or was doing when the attempt stopped: an attempt that
 * was blocked, failed or ran again did not finish its step, so it does not say it did.
 */
function stepWords(
  run: LaunchRow,
  doing = STEP_DOING[run.step],
  completed = STEP_DID[run.step]
): string {
  switch (run.result) {
    case 'running':
      return `is ${doing}`
    case 'blocked':
    case 'failed':
    case 'retried':
      return `was ${doing}`
    case 'done':
    case 'pass':
    case 'findings':
      return completed
  }
}

/** What the run did or is doing, after the role's name. */
function did(run: LaunchRow, running: boolean): string {
  if (run.preparation !== null) {
    return prepared(run, run.preparation, running)
  }
  const base = judged(run.detail) ?? NAMED[run.step]?.(run) ?? stepWords(run)
  return run.detail.round === null ? base : `${base} again (round ${run.detail.round})`
}

/** What a check's pass is called where "pass" says less. */
const PASSED: Partial<Record<Step, string>> = {
  'design-sync': 'no conflicts',
}

/** How a run that just did its work came out, by step, where its output says. */
const DONE: Partial<Record<Step, (d: Detail) => string | undefined>> = {
  decompose: (d) => (d.tasks === null ? undefined : plural(d.tasks, 'task')),
  'scope-check': (d) => (d.documents === null ? undefined : documents(d.documents)),
}

/**
 * How a blocked review came out: that it was blocked, why, then any findings. No findings goes
 * unsaid, since beside a block it could read as a pass.
 */
function blocked({ blockedReason, found }: Detail): string {
  const reason = blockedReason?.trim() ? blockedReason : 'reason unavailable'
  const parts = ['blocked', reason]
  if (found !== null && found > 0) {
    parts.push(plural(found, 'finding'))
  }
  return parts.join(' · ')
}

/** How a run came out, as its line ends: "3 findings", "pass", "1 applied · 1 declined". */
function outcome(run: LaunchRow): string | undefined {
  switch (run.result) {
    case 'running':
      return undefined
    case 'findings':
      return run.detail.found === null ? 'findings' : plural(run.detail.found, 'finding')
    case 'blocked':
      return blocked(run.detail)
    case 'pass':
      return PASSED[run.step] ?? 'pass'
    case 'failed':
      return 'failed'
    case 'retried':
      return 'stopped: provider overloaded'
    case 'done':
      return judgment(run.detail) ?? DONE[run.step]?.(run.detail)
  }
}

/** A run as one sentence and how it came out: "Reviewer reviewed the code" → "3 findings". */
export function runSentence(run: LaunchRow): { who: string; what: string; result?: string } {
  const result = outcome(run)
  return {
    who: ROLE[run.role],
    what: did(run, run.result === 'running'),
    ...(result === undefined ? {} : { result }),
  }
}

/** What a run cost: its reported price, pending while it runs, or not reported once it ended. */
export function runCost(run: LaunchRow): string {
  if (run.costUsd !== null) {
    return `$${run.costUsd.toFixed(2)}`
  }
  return run.endedAt === null ? 'Cost pending' : 'Cost not reported'
}

/** How long a run took, or has run so far: "9 min", "12 min, running". */
export function runTime(run: LaunchRow, now: Date): string {
  return run.endedAt === null
    ? `${duration(run.startedAt, now)}, running`
    : span(new Date(run.startedAt), new Date(run.endedAt))
}

/** The tone a result is shown in. */
export function resultTone(result: RunResult): 'ok' | 'fail' | 'muted' {
  switch (result) {
    case 'pass':
      return 'ok'
    case 'blocked':
    case 'failed':
      return 'fail'
    case 'running':
    case 'done':
    case 'findings':
    case 'retried':
      return 'muted'
  }
}

/** What comes after the activity under way, within its phase. */
const NEXT: Partial<Record<Activity, string>> = {
  'reading-the-issue': 'the design, or building straight away for a small change.',
  'writing-the-prd': 'its review, then your approval of the PRD.',
  'reviewing-the-prd': 'your approval of the PRD.',
  'reading-the-code': 'the lead decides which documents it needs.',
  'choosing-documents': 'each document it chose and its review, then the work plan and its tasks.',
  'making-a-prototype': 'your approval of the prototype, then the rest of the design.',
  'writing-the-design': 'the design review and checks, then the work plan and its tasks.',
  'reviewing-the-design': 'the design comparison, then the test plan, the work plan and its tasks.',
  planning: 'its review, then the tasks.',
  'reviewing-the-plan': 'the plan split into tasks.',
  'reviews-running': 'the executor judges what the reviews find.',
  rechecking: 'the executor judges what the rechecks find, or the issue goes on to merge.',
  pushing: 'CI, the review bots and required approvals, then the merge.',
  'waiting-for-ci': 'the review bots, then the merge.',
  'fixing-ci': 'CI runs again.',
  'resolving-a-conflict': 'the push and CI again.',
  'waiting-for-bots': 'required approvals, then the merge.',
  'waiting-for-approval': 'the merge.',
}

/** What follows the running step, when the issue's state decides it. */
const UPCOMING: Record<Upcoming, string> = {
  'remaining-tasks': 'the remaining tasks, then the quality checks',
  'quality-checks': 'the quality checks',
  reviews: 'the reviews',
  'quality-then-rechecks': 'the quality checks, then the reviews check again',
  rechecks: 'the reviews check again',
  'design-then-rechecks': 'the corrected design and its checks, then the reviews check again',
  'quality-then-push': 'the quality checks, then the push and the replies to the comments',
  'correction-then-replies':
    'any correction is finished, checked and pushed, then the comments get replies',
  'push-and-replies': 'the push and the replies to the comments',
  'test-recheck': 'the test review checks the correction',
  push: 'the push',
  'commit-again': 'the commit again',
  'push-again': 'the push again',
}

/**
 * What comes after the activity under way, as the line under its phase reads it: what the issue's
 * state says follows, both ways when it depends on whether a correction is applied, or else what
 * follows the activity itself.
 */
export function nextInPhase(position: Position): string | undefined {
  const { next, activity } = position
  if (next !== null) {
    return next.ifApplied === null
      ? `${UPCOMING[next.follows]}.`
      : `${UPCOMING[next.ifApplied]}, if a correction is applied; otherwise ${UPCOMING[next.follows]}.`
  }
  return activity === null ? undefined : NEXT[activity]
}

/** `text` ending in a period, unless it already ends a sentence. */
export function asSentence(text: string): string {
  return /[.!?]$/.test(text) ? text : `${text}.`
}

// ---- Events (S-08)

/**
 * A sentence as the read layer shows it: words, and the parts drawn apart from them: a command or
 * what it printed (`code`), someone's own words (`quote`), and the link to Settings > Connections.
 */
export type Part = string | { code: string } | { quote: string } | { settings: string }

/** The words of `parts` as one string, as a screen reader or a test reads them. */
export function plain(parts: readonly Part[]): string {
  return parts
    .map((p) => {
      if (typeof p === 'string') {
        return p
      }
      if ('code' in p) {
        return p.code
      }
      return 'quote' in p ? `“${p.quote}”` : p.settings
    })
    .join('')
}

type Fields = EventLine['fields']

function field(fields: Fields, name: string): string | undefined {
  const v = fields[name]
  return typeof v === 'string' ? v : undefined
}

function numberField(fields: Fields, name: string): number | undefined {
  const v = fields[name]
  return typeof v === 'number' ? v : undefined
}

/** Each tracker by its own name: GitHub Issues apart from GitHub, the repository's service. */
export const TRACKER: Record<TrackerKind, string> = { linear: 'Linear', github: 'GitHub Issues' }

/** The sub-issue depth's hint, in Setup's Connect and in Settings alike. */
export const SUB_ISSUE_DEPTH_HINT =
  '1 takes each top issue as one piece of work. A larger number takes the sub-issues your team split it into, down to that level; anything split deeper is taken at that level. 1 or more.'

function trackerOf(fields: Fields): string | undefined {
  const kind = field(fields, 'tracker')
  return kind === 'linear' || kind === 'github' ? TRACKER[kind] : undefined
}

function cliOf(key: ErrorKey | undefined, fields: Fields): string | undefined {
  const named = field(fields, 'cli') ?? key?.replace(/^cli-/, '')
  return named === 'claude' || named === 'codex' || named === 'opencode' || named === 'agy'
    ? CLI[named]
    : undefined
}

/** The error a line belongs to: from the server's reading of it, or its own `failure`. */
function errorKey(line: EventLine): ErrorKey | undefined {
  if (line.error !== null) {
    return line.error.key
  }
  const recorded = line.fields['failure']
  const key =
    typeof recorded === 'object' && recorded !== null && !Array.isArray(recorded)
      ? recorded['key']
      : undefined
  return ERROR_KEYS.find((k) => k === key)
}

const ERROR_KEYS: readonly ErrorKey[] = [
  'github-unreachable',
  'tracker-unreachable',
  'tracker-refused',
  'cli-claude',
  'cli-codex',
  'cli-opencode',
  'cli-agy',
  'filter',
]

/** The issue a line concerns, by key. */
function issueOf(line: EventLine): string {
  return line.issue?.key ?? field(line.fields, 'issue') ?? 'the issue'
}

/** The cause the server read for an error's line, or the error the line records. */
function causeOf(line: EventLine): string {
  return line.error !== null && line.error.role !== 'cleared'
    ? line.error.cause
    : (field(line.fields, 'error') ?? 'no answer')
}

/** How often the factory tries a service again, after "tries again". */
function interval(key: ErrorKey | undefined): ' every minute' | '' {
  return key === 'tracker-unreachable' ? ' every minute' : ''
}

function unreachable(line: EventLine): Part[] {
  const key = errorKey(line)
  const service =
    key === 'tracker-unreachable' ? (trackerOf(line.fields) ?? 'the tracker') : 'GitHub'
  const cause = causeOf(line)
  const operation = field(line.fields, 'operation')
  const doing = operation === undefined ? '' : ` while ${operation}`
  return [`Could not reach ${service}${doing}: ${cause}. The factory tries again${interval(key)}.`]
}

function filterFailed(line: EventLine): Part[] {
  const issue = issueOf(line)
  const error = field(line.fields, 'error') ?? 'failed'
  const command = field(line.fields, 'command')
  const output = field(line.fields, 'output')
  return [
    `The issue filter could not judge ${issue}: `,
    ...(command === undefined ? [] : [{ code: command }, ' ']),
    error,
    ...(output === undefined || output === '' ? [] : [' (', { code: output }, ')']),
    '. The issue goes on as without a filter.',
  ]
}

function cleared(line: EventLine): string {
  const key = errorKey(line)
  const tracker = trackerOf(line.fields) ?? 'The tracker'
  switch (key) {
    case 'github-unreachable':
      return 'GitHub answers again.'
    case 'tracker-unreachable':
      return `${tracker} answers again.`
    case 'tracker-refused':
      return `${tracker} accepts the connection again.`
    case 'cli-claude':
    case 'cli-codex':
    case 'cli-opencode':
    case 'cli-agy':
      return `${cliOf(key, line.fields) ?? 'The agent CLI'} starts again.`
    case 'filter':
      return line.fields['removed'] === true
        ? 'The issue filter was removed.'
        : 'The issue filter works again.'
    case undefined:
      return 'An error cleared.'
  }
}

const DECISION: Record<string, string> = {
  sprint: 'Proposed the sprint in Slack.',
  spec: 'Asked you a question in Slack.',
  design: 'Asked you in Slack to approve its design.',
  prototype: 'Asked you in Slack to approve its prototype.',
  prd: 'Asked you in Slack to approve its PRD.',
  merge: 'Asked you in Slack to approve its merge.',
  review: 'Sent you the sprint review in Slack.',
  recovery: 'Asked you in Slack to approve a way to recover.',
  stopped: 'Asked you in Slack to resolve a stop.',
}

/** An issue's state change, by the fact that moved it. */
const FACT: Record<string, string> = {
  DependenciesMerged: 'Every issue it depends on is merged.',
  DependencyLost: 'An issue it depends on was held or dropped.',
  Planned: 'The plan is split into tasks.',
  Stubs: 'The quality checks found unfinished work.',
  OwnerAnswered: 'You answered.',
  OwnerReplied: 'You replied instead of approving.',
  OwnerHeld: 'You held its merge for the sprint review.',
  OwnerRevised: 'Your words in Slack sent it back to earlier work.',
  TakenUp: 'The sprint takes it up again.',
  Pushed: 'Its branch is pushed.',
  ChecksPassed: 'CI passed.',
  ChecksFailed: 'CI failed.',
  BotWaitEnded: 'The wait for review bots ended.',
  CommentsArrived: 'New comments arrived on its pull request.',
  MergedOnGitHub: 'Its pull request was merged on GitHub.',
  Committed: 'Its work is committed.',
  CommitFailed: 'Its work could not be committed.',
  PushRefused: 'The push was refused.',
  PushConflict: 'The push met a conflict.',
  PullClosed: 'Its pull request was closed.',
  Stopped: 'It stopped: an operation kept failing.',
  Resume: 'It goes on where it stopped.',
  RecoveryFailed: 'The recovery failed.',
  Canceled: 'It was canceled.',
}

/** The step a line names, as a noun: "PRD review". */
function stepNamed(fields: Fields): string {
  const step = field(fields, 'step')
  return Object.entries(STEP_NAME).find(([s]) => s === step)?.[1] ?? 'a step'
}

/** A code in CamelCase as words: "DependenciesMerged" -> "Dependencies merged". */
function camelWords(code: string): string {
  return code
    .replace(/(?<=[a-z])(?=[A-Z])/g, ' ')
    .replace(/ ([A-Z])/g, (_, c: string) => ` ${c.toLowerCase()}`)
}

function issueFact(fields: Fields): string {
  const fact = field(fields, 'fact') ?? ''
  const worded = FACT[fact]
  if (worded !== undefined) {
    return worded
  }
  const from = fields['from']
  const step =
    typeof from === 'object' && from !== null && !Array.isArray(from)
      ? stepNamed({ step: from['step'] ?? null })
      : 'a step'
  switch (fact) {
    case 'Done':
      return `${step} finished.`
    case 'Stuck':
      return `${step} could not finish.`
    case 'Prepared':
      return `${step} is prepared.`
    default:
      return fallbackSentence(camelWords(fact) || 'fact')
  }
}

/** A sprint's state change, by the fact that moved it. */
function sprintFact(fields: Fields): string | undefined {
  const fact = field(fields, 'fact')
  const from = fields['from']
  const stage = typeof from === 'object' && from !== null && !Array.isArray(from) ? from : {}
  switch (fact) {
    case 'Approved':
      return stage['stage'] === 'awaiting-review-approval'
        ? 'You closed the sprint.'
        : 'You approved the sprint proposal. The sprint started.'
    case 'PlanDone':
      return 'The lead wrote the sprint proposal.'
    case 'Replied':
      return 'You replied to the sprint.'
    case 'IssuesSettled':
      return 'Every issue of the sprint has ended.'
    case 'FactsDone':
      return "The sprint's facts are gathered."
    case 'ReviewDone':
      return 'The lead wrote the sprint review.'
    case 'CheckDone':
      return 'The working agreements were checked.'
    case 'AgreementsMerged':
      return 'The working agreements and knowledge took effect.'
    case 'AgreementsDropped':
      return 'The working agreements and knowledge changes were not applied: where they are kept changed after the review.'
    case 'Stuck':
      return 'A step of the sprint could not finish.'
    case 'IssueOpened':
      return 'A new issue opened on the tracker.'
    case 'Stopped':
      return 'The sprint stopped: an operation kept failing.'
    case 'ExceptionDone':
      return 'The lead looked into what stopped the sprint.'
    case 'Resume':
      return 'The sprint goes on where it stopped.'
    default:
      return undefined
  }
}

/** A list of names as one phrase: "a, b and c". */
function listed(value: JsonValue | undefined): string | undefined {
  if (!Array.isArray(value) || value.length === 0) {
    return undefined
  }
  const names = value.map(String)
  return names.length === 1
    ? names[0]
    : `${names.slice(0, -1).join(', ')} and ${names.at(-1) ?? ''}`
}

/** The Settings row each setting is changed in, by its path; a table names all its keys. */
const SETTING: Record<string, string> = {
  'limits.issues_at_once': 'Issues at once',
  'limits.review_rounds': 'Review rounds',
  'limits.fix_ci_rounds': 'CI fixes',
  'limits.escalation': 'Escalation',
  'repo.base_branch': 'Base branch',
  'merge.by': 'Who merges',
  'tracker.filter': 'The issue filter command',
  tracker: 'Issue tracker',
  'slack.owners': 'Who the factory answers',
  slack: 'Slack',
  'agreements.path': 'Working agreements folder',
  'knowledge.path': 'Knowledge folder',
  held: 'Always held for you',
  person_reviews: 'Changes a person reviews',
  'review.bots': 'Review bots',
  'owner.ways': 'How you talk with the factory',
  // Recorded before the choice of ways replaced this switch.
  'owner_session.mcp': 'Coding agent session',
  'guard.deny': 'Denied commands',
  app: 'Commands',
  agents: 'Agents',
  roles: 'Agents',
}

function settingLabel(path: string): string {
  const table = path.split('.')[0] ?? path
  return SETTING[path] ?? SETTING[table] ?? path
}

/** One recorded change of a setting, as `config-reloaded.changes` holds it. */
function settingChanged(change: JsonValue): string {
  if (typeof change !== 'object' || change === null || Array.isArray(change)) {
    return ''
  }
  const path = typeof change['setting'] === 'string' ? change['setting'] : ''
  const value = change['value']
  if (path === 'notices.errors') {
    return typeof value === 'boolean'
      ? `Error notices are now ${value ? 'on' : 'off'}.`
      : 'Error notices were changed.'
  }
  const label = settingLabel(path)
  if (typeof value === 'boolean') {
    return `${label} is now ${value ? 'on' : 'off'}.`
  }
  return typeof value === 'number' ? `${label} is now ${value}.` : `${label} was changed.`
}

function settingsChanged(fields: Fields): string {
  const changes = fields['changes']
  const each = Array.isArray(changes) ? changes.map(settingChanged).filter(Boolean) : []
  return each.length === 0 ? 'Settings changed.' : `Settings changed: ${each.join(' ')}`
}

/** A kind with no sentence of its own: its code with spaces, as a sentence ("Replay reset."). */
function fallbackSentence(kind: string): string {
  const words = kind.replace(/-/g, ' ').trim()
  return asSentence(`${words.charAt(0).toUpperCase()}${words.slice(1)}`)
}

/** What a line of one kind says, from its fields. */
type Sentence = (f: Fields, line: EventLine) => Part[]

function said(sentence: string): Sentence {
  return (): Part[] => [sentence]
}

function failedWith(before: string, after = '.'): Sentence {
  return (f): Part[] => [`${before}${field(f, 'error') ?? ''}${after}`]
}

/** The sentence of each kind the factory records; a kind not here reads as its code. */
const SENTENCE: Record<string, Sentence> = {
  'service-unreachable': (_, line) => unreachable(line),
  'tracker-error': (f, line) =>
    errorKey(line) === 'tracker-refused' || field(f, 'issue') === undefined
      ? [
          `${trackerOf(f) ?? 'The tracker'} refused the connection (${causeOf(line)}). No new issue or change is read from it until it is fixed.`,
        ]
      : [
          `${trackerOf(f) ?? 'The tracker'} refused a change to the issue: ${field(f, 'error') ?? ''}.`,
        ],
  'launch-error': (f, line) => [
    `${cliOf(errorKey(line), f) ?? 'The agent'} could not start a run: `,
    { code: field(f, 'error') ?? '' },
    '.',
  ],
  'filter-failed': (_, line) => filterFailed(line),
  'error-cleared': (_, line) => [cleared(line)],
  'filter-dropped': (f, line) => [
    `The issue filter dropped ${issueOf(line)}: `,
    { quote: field(f, 'reason') ?? '' },
  ],
  pushed: (f) => {
    const pr = numberField(f, 'pr')
    return [
      pr === undefined
        ? 'Pushed its branch.'
        : `Pushed its branch and updated pull request #${pr}.`,
    ]
  },
  merged: (f, line) => merged(f, line),
  'review-round-ended': (f) => [reviewRoundEnded(f)],
  'merge-refused': (f) => [`GitHub refused the merge: ${field(f, 'reason') ?? ''}.`],
  'closed-on-tracker': (f) => [closedOnTracker(f)],
  'close-on-tracker': said('Not closed on the tracker: no tracker is set.'),
  'started-on-tracker': said('Marked started on the tracker.'),
  'issue-begun': said('Started: the lead is reading the issue.'),
  decision: (f) => decision(f),
  'decision-answered': said('You answered.'),
  'decision-action': said('You answered in Slack.'),
  'decision-reply': said('You answered in Slack.'),
  'decision-superseded': said('A question in Slack no longer needs your answer.'),
  'item-replaced': said('Stopped its agent work for a run with your words from Slack.'),
  told: said('Told you in Slack what to know or prepare.'),
  reminded: (f) => [
    `Reminded you in Slack of ${numberField(f, 'waiting') ?? 'the'} decisions still waiting.`,
  ],
  paused: (f) => paused(f),
  resumed: (f, line) => resumed(f, line),
  command: (f) => ['You sent ', { code: `!${field(f, 'command') ?? ''}` }, ' in Slack.'],
  'ignored-action': ignored,
  'ignored-reply': ignored,
  'ignored-command': ignored,
  'ignored-message': ignored,
  preview: said('Started the preview you asked for.'),
  'preview-refused': (f) => [`Could not start the preview: ${field(f, 'why') ?? ''}.`],
  'channel-error': failedWith('Slack did not accept a message: '),
  'config-reloaded': (f) => [settingsChanged(f)],
  'config-refused': failedWith('Settings not applied: '),
  'goal-set': said('You changed the product goal.'),
  prerequisites: (f) => {
    const missing = listed(f['missing'])
    return [missing === undefined ? 'Nothing is missing to work.' : `Missing to work: ${missing}.`]
  },
  'tracker-issues': said('The open issues on the tracker changed.'),
  'operation-failed': (f) => [
    `Could not finish ${field(f, 'operation') ?? 'an operation'}: ${field(f, 'error') ?? ''}.`,
  ],
  stopped: (f) => [
    `Stopped: ${field(f, 'operation') ?? 'an operation'} kept failing: ${field(f, 'error') ?? ''}.`,
  ],
  filed: (f) => [`Filed ${stepNamed(f)} for an agent.`],
  reconciled: (f) => [`Filed ${stepNamed(f)} again: it was missing.`],
  'relaunch-after-restart': said('Started an agent again after a restart.'),
  retry: (f) => [
    `An agent run failed for a moment and is tried again: ${field(f, 'reason') ?? ''}.`,
  ],
  'resume-failed': said('An agent could not go on where it was and starts over.'),
  failed: said('An agent ended without finishing its work.'),
  'unreadable-output': failedWith("An agent's output could not be read: "),
  'task-files-unreadable': failedWith("The plan's task files could not be read: "),
  'nothing-to-commit': said('Nothing to commit.'),
  'design-unscoped': said('A document could not be found to commit, so it is written again.'),
  committed: said('Committed its work.'),
  'commit-refused': failedWith('The repository refused the commit: '),
  'push-refused': failedWith('The push was refused: '),
  'push-conflict': said('The push met a conflict with the base branch.'),
  'push-failed': failedWith('Could not push: ', '. It is tried again.'),
  'review-requested': (f) => [
    `Asked ${listed(f['reviewers']) ?? 'its reviewers'} to review its pull request again.`,
  ],
  'head-conflict': said('Took in commits someone else pushed to its branch.'),
  'head-taken': said('Took in commits someone else pushed to its branch.'),
  'checks-failed': (f) => [`CI failed: ${listed(f['failed']) ?? 'a check'}.`],
  'comments-accepted': said('Took in new comments on its pull request.'),
  replied: said('Replied to a comment on its pull request.'),
  'reply-failed': failedWith('Could not reply to a comment on its pull request: '),
  gate: said('What its merge waits on changed.'),
  'agreements-gate': said('What its merge waits on changed.'),
  'pull-closed': (f) => {
    const pr = numberField(f, 'pr')
    return [pr === undefined ? 'Closed its pull request.' : `Closed pull request #${pr}.`]
  },
  'branch-deleted': said('Deleted its merged branch.'),
  'github-error': failedWith('GitHub refused a request: '),
  canceled: said('You canceled it.'),
  'app-stop-error': failedWith('Could not stop its app: '),
  'cleanup-error': failedWith('Could not remove what it used on your disk: '),
  'item-ended-with-issue': said('Stopped its agent work: the issue ended.'),
  'recovery-started': said('Started the recovery you approved.'),
  'recovery-ended': (f) => [
    f['succeeded'] === true
      ? 'The recovery you approved finished.'
      : 'The recovery you approved failed.',
  ],
  'sprint-begun': said('Began a sprint.'),
  'sprint-item-ended': said("A sprint step's work ended."),
  'sprint-fact': (f, line) => [
    sprintFact(f) ?? fallbackSentence(camelWords(field(f, 'fact') ?? line.kind)),
  ],
  fact: (f) => [issueFact(f)],
  'agreements-pr': (f) => {
    const pr = numberField(f, 'pr')
    return [
      pr === undefined
        ? "Opened the working agreements' pull request."
        : `Opened the working agreements' pull request #${pr}.`,
    ]
  },
  'agreements-dropped': (f) => {
    const pr = numberField(f, 'pr')
    const unapplied =
      "Left the review's working agreements and knowledge changes unapplied, since where they are kept changed."
    return [
      pr === undefined
        ? unapplied
        : `${unapplied} Pull request #${pr} was left as it is on GitHub.`,
    ]
  },
  'agreements-error': failedWith(
    'Applying the working agreements failed: ',
    '. It is tried again.'
  ),
  'github-account-unread': failedWith(
    'Could not read which GitHub account the token belongs to: ',
    '. Steps wait to start until it is read; it is tried again at the next GitHub check.'
  ),
  'run-commands': said('The lead found how the product runs.'),
}

/** How many of a thing, in words: "1 finding", "3 findings", "0 findings". */
function counted(n: number, one: string, many: string): string {
  return `${n} ${n === 1 ? one : many}`
}

/** A merge, with the pull request's number and base when the line records them. */
function merged(f: Fields, line: EventLine): Part[] {
  const pr = numberField(f, 'pr')
  const base = field(f, 'base')
  if (pr === undefined) {
    return [
      line.issue === null && line.sprint !== null
        ? "Merged the working agreements' pull request."
        : 'Merged its pull request.',
    ]
  }
  return base === undefined
    ? [`Merged pull request #${pr}.`]
    : [`Merged pull request #${pr} into `, { code: base }, '.']
}

function reviewRoundEnded(f: Fields): string {
  const round = numberField(f, 'round')
  const findings = counted(numberField(f, 'findings') ?? 0, 'finding', 'findings')
  return round === undefined
    ? `A review round ended with ${findings}.`
    : `Review round ${round} ended with ${findings}.`
}

/** The proposal's summary a posted sprint decision records: `{issues, purpose}`. */
function proposalOf(f: Fields): { issues: number; purpose: string } | undefined {
  const p = f['proposal']
  if (typeof p !== 'object' || p === null || Array.isArray(p)) {
    return undefined
  }
  const { issues, purpose } = p
  return typeof issues === 'number' && typeof purpose === 'string' ? { issues, purpose } : undefined
}

/**
 * A decision Slack accepted (`posted`), with a sprint proposal's summary when it records one. A
 * line without `posted` was written when the decision was made, before it was sent.
 */
function decision(f: Fields): Part[] {
  const kind = field(f, 'kind') ?? ''
  if (f['posted'] !== true) {
    return [kind === 'sprint' ? 'Prepared a sprint proposal.' : 'Prepared a decision for you.']
  }
  const proposal = kind === 'sprint' ? proposalOf(f) : undefined
  return proposal === undefined
    ? [DECISION[kind] ?? 'Asked you in Slack to decide.']
    : [
        `Proposed the sprint in Slack: ${counted(proposal.issues, 'issue', 'issues')} toward `,
        { quote: proposal.purpose },
      ]
}

/** The reason an owner's `!pause` without words records. */
export const OWNER_PAUSE = 'paused by the owner'

/** Whether the owner did it from their coding agent session, which records `via: "mcp"`. */
function fromSession(f: Fields): boolean {
  return field(f, 'via') === 'mcp'
}

/**
 * A pause: the owner's, from their coding agent session (`via`) or by `!pause` in Slack (`user`),
 * with their words; else the factory's own, by its reason.
 */
function paused(f: Fields): Part[] {
  const reason = field(f, 'reason')
  const byDefault = reason === undefined || reason === OWNER_PAUSE
  const words: Part[] = byDefault ? ['.'] : [': ', { quote: reason }, '.']
  if (fromSession(f)) {
    return ['Paused from your coding agent session', ...words]
  }
  return byDefault || field(f, 'user') !== undefined
    ? ['Paused. You sent ', { code: '!pause' }, ' in Slack', ...words]
    : ['Paused', ...words]
}

/** A resume: the owner's, from their coding agent session or by `!resume` in Slack; else the
 * factory going on by itself once what stopped an issue or sprint was resolved. */
function resumed(f: Fields, line: EventLine): Part[] {
  if (fromSession(f)) {
    return ['Resumed from your coding agent session.']
  }
  return line.issue === null && line.sprint === null
    ? ['Resumed. You sent ', { code: '!resume' }, ' in Slack.']
    : ['Goes on: what stopped it was resolved.']
}

function ignored(f: Fields): Part[] {
  return [`Ignored a Slack message from ${field(f, 'user') ?? 'someone'}, who is not an owner.`]
}

function closedOnTracker(f: Fields): string {
  const tracker = trackerOf(f)
  const state = field(f, 'state')
  if (tracker !== undefined && state === 'done') {
    return `Marked done on ${tracker}.`
  }
  return tracker !== undefined && state === 'canceled'
    ? `Canceled on ${tracker}.`
    : 'Closed on the tracker.'
}

/** What a recorded line says happened, as one sentence; its Error or Cleared word comes apart. */
export function eventSentence(line: EventLine): Part[] {
  return SENTENCE[line.kind]?.(line.fields, line) ?? [fallbackSentence(line.kind)]
}

/** An error going on, by its name: "Can't reach GitHub", "The issue filter fails". */
export function errorName(e: ErrorNow): string {
  const tracker = e.tracker === null ? 'the tracker' : TRACKER[e.tracker]
  switch (e.key) {
    case 'github-unreachable':
      return "Can't reach GitHub"
    case 'tracker-unreachable':
      return `Can't reach ${tracker}`
    case 'tracker-refused':
      return `${e.tracker === null ? 'The tracker' : tracker} refuses the connection`
    case 'cli-claude':
    case 'cli-codex':
    case 'cli-opencode':
    case 'cli-agy':
      return `${cliOf(e.key, e.cli === null ? {} : { cli: e.cli }) ?? 'The agent CLI'} cannot start a run`
    case 'filter':
      return 'The issue filter fails'
  }
}

/** What the owner does while an error lasts. */
export function errorFix(e: ErrorNow): Part[] {
  switch (e.key) {
    case 'github-unreachable':
    case 'tracker-unreachable':
      return [`Nothing to do unless it lasts. The factory tries again${interval(e.key)}.`]
    case 'tracker-refused':
      return ["Check the tracker's key or token in ", { settings: 'Settings' }, '.']
    case 'cli-claude':
    case 'cli-codex':
    case 'cli-opencode':
    case 'cli-agy':
      return ['Fix it in a terminal on this computer, as the error says.']
    case 'filter':
      return [
        'Issues go on as without a filter until it works. Fix ',
        ...(e.command === null ? ['the filter command'] : [{ code: e.command }]),
        ' or change it in ',
        { settings: 'Settings' },
        '.',
      ]
  }
}

/** What a drop's link opens, named after its address: "Linear issue". */
export function trackerLinkName(url: string): 'Linear issue' | 'GitHub issue' | 'Tracker issue' {
  const host = URL.canParse(url) ? new URL(url).hostname : ''
  if (host === 'linear.app' || host.endsWith('.linear.app')) {
    return 'Linear issue'
  }
  return host === 'github.com' ? 'GitHub issue' : 'Tracker issue'
}
