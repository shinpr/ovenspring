import type { ReactNode } from 'react'
import { Link } from 'react-router'
import type {
  AnsweredDecision,
  FindingLine,
  IssueDetail,
  LaunchRow,
  PhaseSpan,
  Request,
  Spend,
  Way,
} from '../../api/types.gen.ts'
import { CancelPanel } from '../../components/CancelPanel/CancelPanel.tsx'
import { ExternalLink } from '../../components/ExternalLink/ExternalLink.tsx'
import { RecordDownload } from '../../components/RecordDownload/RecordDownload.tsx'
import { RequestContext } from '../../components/RequestContext/RequestContext.tsx'
import { RunLine } from '../../components/RunLine/RunLine.tsx'
import { settingsPath } from '../../lib/settings.ts'
import { clock, day, dayAndClock } from '../../lib/time.ts'
import { nextInPhase, PHASE, STEP_NAME } from '../../lib/vocabulary.ts'
import { LIMITS_WORDS, spendWords, sprintPath, standing } from '../../lib/work.ts'
import appStyles from '../App.module.css'
import styles from './Issue.module.css'

interface Props {
  issue: IssueDetail
  /**
   * What waits on the owner in this run of the issue, from the live overview; `undefined` before
   * it is read, when the issue's own answer says it.
   */
  requests?: readonly Request[] | undefined
  /** The ways the owner chose to talk with the factory; `null` while they are unknown. */
  ways: readonly Way[] | null
  previewEnabled: boolean
  /** The runs of the issue's occurrence shown. */
  runs: readonly LaunchRow[]
  now: Date
  onDownload: () => Promise<void>
  onCancel: (words: string) => Promise<void>
}

/** Every attempt by when it started, the latest first; retries keep their own lines. */
function newestFirst(runs: readonly LaunchRow[]): LaunchRow[] {
  return [...runs].sort((a, b) => Date.parse(b.startedAt) - Date.parse(a.startedAt))
}

/** What the runs cost, as Now's issue cost counts it: a run under way is pending. */
function spendOf(runs: readonly LaunchRow[]): Spend {
  const ended = runs.filter((r) => r.result !== 'running')
  return {
    launches: runs.length,
    costUsd: ended.reduce((sum, r) => sum + (r.costUsd ?? 0), 0),
    pending: runs.length - ended.length,
    uncosted: ended.filter((r) => r.costUsd === null).length,
  }
}

const TRACKERS: ReadonlyArray<readonly [domain: string, name: string]> = [
  ['linear.app', 'Linear'],
  ['github.com', 'GitHub'],
]

/** Where the issue lives, as the owner calls it. */
function trackerName(url: string | null) {
  const host = url === null ? '' : new URL(url).hostname
  return TRACKERS.find(([domain]) => host.endsWith(domain))?.[1] ?? 'the tracker'
}

/**
 * Whether the owner can cancel the run shown. Only the working record's work can be stopped: one
 * that ended held still has some, any other end has none, and a past run's page is not the work
 * under way.
 */
function canStop(issue: IssueDetail): boolean {
  return issue.live && (issue.now.ended === null || issue.now.ended === 'held')
}

/** When a reached phase ran: "Nov 21, 09:10 – 09:22", open while it runs. */
function spanWords(span: PhaseSpan): string {
  if (span.startedAt === null) {
    return ''
  }
  const from = dayAndClock(span.startedAt)
  if (span.endedAt === null) {
    return span.state === 'now' ? `${from} – now` : from
  }
  const to =
    day(span.endedAt) === day(span.startedAt) ? clock(span.endedAt) : dayAndClock(span.endedAt)
  return `${from} – ${to}`
}

/** How the owner answered, as the record of the decision says it. */
const ANSWERED: Record<AnsweredDecision['kind'], string> = {
  approve: 'Approved',
  hold: 'Held',
  reply: 'Replied',
  resolved: 'Resolved',
  cancel: 'Canceled',
}

const VIA: Record<AnsweredDecision['via'], string> = {
  slack: 'in Slack',
  mcp: 'in your coding agent session',
}

function Disclosure({ title, children }: { title: string; children: ReactNode }) {
  return (
    <details className={styles['disclosure']}>
      <summary>{title}</summary>
      <div className={styles['in']}>{children}</div>
    </details>
  )
}

function Answers({ answers }: { answers: readonly AnsweredDecision[] }) {
  return (
    <Disclosure title="Answered decisions">
      <ul className={styles['entries']}>
        {answers.map((a) => (
          <li key={`${a.at}${a.question}`}>
            <span className={styles['muted']}>{dayAndClock(a.at)} · </span>
            {a.question}{' '}
            <b>
              {ANSWERED[a.kind]} {VIA[a.via]}
            </b>
            {a.text !== null && <p className={styles['quote']}>{a.text}</p>}
          </li>
        ))}
      </ul>
    </Disclosure>
  )
}

function findingSource(f: FindingLine): string {
  return f.source.kind === 'review'
    ? `Round ${f.source.round} · ${STEP_NAME[f.source.review]}`
    : `${f.source.author} on the pull request`
}

const DISPOSITION = { apply: 'Applied', decline: 'Declined' } as const

function Findings({ findings }: { findings: readonly FindingLine[] }) {
  return (
    <Disclosure title={`Review findings · ${findings.length}`}>
      <ul className={styles['entries']}>
        {findings.map((f) => (
          <li key={`${findingSource(f)}:${f.text}`}>
            <span className={styles['muted']}>{findingSource(f)} · </span>
            {f.text}{' '}
            <b className={f.disposition === null ? styles['accent'] : undefined}>
              {f.disposition === null ? 'Still unanswered' : DISPOSITION[f.disposition]}
            </b>
            {f.answer !== null && <p className={styles['quote']}>{f.answer}</p>}
          </li>
        ))}
      </ul>
    </Disclosure>
  )
}

function Runs({ runs, now }: { runs: readonly LaunchRow[]; now: Date }) {
  const spend = spendWords(spendOf(runs))
  return (
    <section aria-labelledby="issue-runs">
      <h2 className={styles['rule']} id="issue-runs">
        Runs{' '}
        <small>
          {spend.amount}
          {spend.unpriced !== null && ` ${spend.unpriced}`}
        </small>
      </h2>
      <ol className={styles['runs']} aria-label="Runs, newest first">
        {newestFirst(runs).map((r) => (
          <RunLine key={r.id} run={r} now={now} />
        ))}
      </ol>
    </section>
  )
}

/** The phases the run reached, each with when it ran. */
function PhaseHistory({ path }: { path: readonly PhaseSpan[] }) {
  const reached = path.filter((p) => p.startedAt !== null)
  if (reached.length === 0) {
    return null
  }
  return (
    <section aria-labelledby="issue-phases">
      <h2 className={styles['rule']} id="issue-phases">
        Phase history
      </h2>
      <ol className={styles['phases']}>
        {reached.map((p) => (
          <li key={p.phase} className={styles['phase']}>
            <span>{PHASE[p.phase]}</span>
            <span className={styles['muted']}>{spanWords(p)}</span>
          </li>
        ))}
      </ol>
    </section>
  )
}

/** Where the issue's record lives: its key, when this run began, its sprint, tracker and PR. */
function Meta({ issue }: { issue: IssueDetail }) {
  return (
    <p className={styles['meta']}>
      <code>{issue.key}</code>
      <span>Begun {dayAndClock(issue.begunAt)}</span>
      {issue.sprint !== null && <Link to={sprintPath(issue.sprint)}>Sprint record</Link>}
      {issue.tracker !== null && (
        <ExternalLink href={issue.tracker}>{`${trackerName(issue.tracker)} issue`}</ExternalLink>
      )}
      {issue.pullRequest !== null && (
        <ExternalLink href={issue.pullRequest}>
          {`Pull request #${issue.pullRequest.split('/').pop() ?? ''}`}
        </ExternalLink>
      )}
    </p>
  )
}

/** Where the run stands or how it ended, and what comes next in its phase. */
function Position({ issue, now }: { issue: IssueDetail; now: Date }) {
  const said = standing({ ...issue, repetition: [] }, false, now)
  const next = issue.now.ended === null ? nextInPhase(issue.now) : undefined
  return (
    <>
      <p className={styles['now']}>
        <b className={said.yours ? styles['accent'] : undefined}>{said.head}</b>
        {said.detail !== '' && ' · '}
        {said.detail !== '' && (
          <span className={said.problem ? styles['problem'] : undefined}>
            {said.detail}
            {said.limits && (
              <>
                : <Link to={settingsPath('limits')}>{LIMITS_WORDS}</Link>
              </>
            )}
          </span>
        )}
      </p>
      {next !== undefined && <p className={styles['muted']}>Next: {next}</p>}
    </>
  )
}

/** What the record holds beyond the runs, each on demand. */
function Evidence({ issue }: { issue: IssueDetail }) {
  return (
    <>
      {issue.answers.length > 0 && <Answers answers={issue.answers} />}
      {issue.documents.length > 0 && (
        <Disclosure title="Documents">
          <ul className={styles['entries']}>
            {issue.documents.map((d) => (
              <li key={d}>
                <code>{d}</code>
              </li>
            ))}
          </ul>
        </Disclosure>
      )}
      {issue.findings.length > 0 && <Findings findings={issue.findings} />}
    </>
  )
}

/**
 * One run of an issue, as its record holds it: what it is for and what it leaves out, where it
 * stands or how it ended and what waits on the owner, then its runs, answers, documents, findings
 * and phases. A key worked again in another sprint is another page.
 */
export function IssueView({
  issue,
  requests,
  ways,
  previewEnabled,
  runs,
  now,
  onDownload,
  onCancel,
}: Props) {
  // Only the work under way waits on the owner; a past run's request was answered or dropped.
  const fallback = issue.decision === null ? [] : [issue.decision]
  const waiting = issue.live ? (requests ?? fallback) : []
  return (
    <>
      <div className={styles['intro']}>
        <Meta issue={issue} />
        <h1 className={appStyles['title']}>{issue.outcome ?? issue.title}</h1>
        {issue.outcome !== null && <p className={styles['muted']}>{issue.title}</p>}
        {issue.nonGoals.length > 0 && (
          <p className={styles['muted']}>Outside scope · {issue.nonGoals.join(' · ')}</p>
        )}
        {waiting.length === 0 && <Position issue={issue} now={now} />}
        {waiting.map((r) => (
          <div key={`${r.ask}${r.link ?? ''}`} className={styles['request']}>
            <RequestContext
              request={r}
              ways={ways}
              previewEnabled={previewEnabled}
              phase={issue.now.phase}
            />
          </div>
        ))}
      </div>
      {issue.historyIncomplete && (
        <p className={styles['incomplete']}>
          Part of this issue's history could not be read. What could be read is shown.
        </p>
      )}
      <div className={styles['split']}>
        <div>
          {runs.length > 0 && <Runs runs={runs} now={now} />}
          <Evidence issue={issue} />
        </div>
        <aside>
          <PhaseHistory path={issue.path} />
        </aside>
      </div>
      <div className={styles['actions']}>
        <RecordDownload name={issue.key} onDownload={onDownload} />
        {canStop(issue) && (
          // A run of the key in another sprint starts with its own empty form, so words written
          // about one run never cancel another.
          <CancelPanel
            key={issue.begunAt}
            issueKey={issue.key}
            tracker={trackerName(issue.tracker)}
            onCancel={onCancel}
          />
        )}
      </div>
    </>
  )
}
