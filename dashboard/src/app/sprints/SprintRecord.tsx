import { Link } from 'react-router'
import type { EndedSprint, LaunchRow, Overview, Role } from '../../api/types.gen.ts'
import { RecordDownload } from '../../components/RecordDownload/RecordDownload.tsx'
import { SprintWork } from '../../components/SprintWork/SprintWork.tsx'
import {
  agreementWords,
  type KeyResultLine,
  keyResultLines,
  sprintCost,
  sprintStatus,
} from '../../lib/sprints.ts'
import { day, days } from '../../lib/time.ts'
import { written } from '../../lib/typed.tsx'
import { CLI, ENDING, ROLE } from '../../lib/vocabulary.ts'
import { issuePath } from '../../lib/work.ts'
import appStyles from '../App.module.css'
import styles from './Sprints.module.css'

interface Props {
  sprint: EndedSprint
  /** The overview, when it describes this sprint: its live rows, requests and state. */
  live: Overview | null
  /** The sprint's runs, its issues' and its own. */
  runs: readonly LaunchRow[]
  now: Date
  onDownload: () => Promise<void>
}

const ROLES: readonly Role[] = ['lead', 'executor', 'reviewer', 'analyzer']

/** When the sprint ran: from its start while current, its days once it ended. */
function dates(sprint: EndedSprint): string | null {
  if (sprint.startedAt === null) {
    return null
  }
  return sprint.endedAt === null
    ? `Begun ${day(sprint.startedAt)}`
    : days(sprint.startedAt, sprint.endedAt)
}

function Result({
  line,
  number,
  reviewed,
}: {
  line: KeyResultLine
  number: number
  reviewed: boolean
}) {
  const { judgment } = line
  if (!reviewed) {
    return (
      <li className={styles['result']}>
        <b aria-hidden="true">{number}.</b>
        <div>{written(line.text)}</div>
      </li>
    )
  }
  if (judgment === null) {
    return (
      <li className={styles['result']}>
        <b className={styles['muted']}>Not judged</b>
        <div>
          {written(line.text)}
          <p className={styles['evidence']}>
            The review recorded no judgment or evidence for this key result.
          </p>
        </div>
      </li>
    )
  }
  return (
    <li className={styles['result']}>
      <b>{judgment.met ? 'Met' : 'Not met'}</b>
      <div>
        {written(line.text)}
        <details className={styles['evidence']}>
          <summary>
            Evidence<span className={styles['sr']}> for this key result</span>
          </summary>
          <p>{written(judgment.evidence)}</p>
        </details>
      </div>
    </li>
  )
}

/** The issues whose run in the sprint ended, each linking to that run, with their endings counted. */
function Issues({ sprint }: { sprint: EndedSprint }) {
  if (sprint.issues.length === 0) {
    return <p className={styles['muted']}>No issue of this sprint has ended.</p>
  }
  const count = (merged: boolean) =>
    sprint.issues.filter((i) => (i.ending === 'merged') === merged).length
  return (
    <>
      <ul className={styles['issues']}>
        {sprint.issues.map((i) => (
          <li key={i.key}>
            <Link to={issuePath(i.key, sprint.id)}>
              <code>{i.key}</code> {written(i.title)}
            </Link>{' '}
            <span className={styles['muted']}>· {ENDING[i.ending]}</span>
          </li>
        ))}
      </ul>
      <p className={styles['facts']}>
        <span>{count(true)} merged</span>
        <span>{count(false)} ended without merging</span>
      </p>
    </>
  )
}

function RoleCost({ role, runs }: { role: Role; runs: readonly LaunchRow[] }) {
  const clis = [...new Set(runs.map((r) => CLI[r.cli]))].join(' and ')
  const costed = runs.filter((r) => r.costUsd !== null)
  const spent = costed.reduce((sum, r) => sum + (r.costUsd ?? 0), 0)
  return (
    <>
      <dt>{ROLE[role]}</dt>
      <dd>
        {runs.length} {runs.length === 1 ? 'run' : 'runs'} on {clis} ·{' '}
        {costed.length === 0 ? (
          <span className={styles['muted']}>no reported cost</span>
        ) : (
          `$${spent.toFixed(2)}`
        )}
      </dd>
    </>
  )
}

function CostByRole({ runs }: { runs: readonly LaunchRow[] }) {
  return (
    <details className={styles['disclosure']}>
      <summary>Cost by role</summary>
      <div className={styles['in']}>
        {runs.length === 0 ? (
          <p className={styles['muted']}>No agent has run in this sprint.</p>
        ) : (
          <dl className={styles['costs']}>
            {ROLES.filter((role) => runs.some((r) => r.role === role)).map((role) => (
              <RoleCost key={role} role={role} runs={runs.filter((r) => r.role === role)} />
            ))}
          </dl>
        )}
        <p className={styles['muted']}>
          Costs are at API prices, from the tokens each run used, whatever plan you pay for the CLIs
          on.
        </p>
      </div>
    </details>
  )
}

/**
 * One sprint's record: its purpose and key results as written; while it runs, its work as on Now;
 * once its review is with the owner or done, each result's judgment with its evidence one step
 * away, its issues' endings and its working-agreement changes.
 */
export function SprintRecord({ sprint, live, runs, now, onDownload }: Props) {
  const lines = keyResultLines(sprint.planned, sprint.keyResults)
  const work =
    live === null ? (
      <Issues sprint={sprint} />
    ) : (
      <SprintWork
        issues={live.issues}
        sprint={sprint.id}
        requests={live.decisions}
        ways={live.ways}
        previewEnabled={live.previewEnabled}
        now={now}
      />
    )
  return (
    <>
      <div className={styles['intro']}>
        <p className={styles['meta']}>
          {[sprintStatus(sprint, live?.status.state ?? null), dates(sprint), sprintCost(sprint)]
            .filter((part) => part !== null)
            .join(' · ')}
        </p>
        <h1 className={appStyles['title']}>{written(sprint.purpose)}</h1>
      </div>
      <section className={styles['section']} aria-labelledby="key-results">
        <h2 className={styles['rule']} id="key-results">
          Key results
        </h2>
        {lines.length === 0 ? (
          <p className={styles['muted']}>No key results were written for this sprint.</p>
        ) : (
          <ol className={styles['results']}>
            {lines.map((line, i) => (
              <Result
                key={`${line.judgment === null ? 'written' : 'judged'}:${line.text}`}
                line={line}
                number={i + 1}
                reviewed={sprint.reviewed}
              />
            ))}
          </ol>
        )}
      </section>
      {sprint.reviewed ? (
        <div className={styles['section']}>
          <details className={styles['disclosure']}>
            <summary>Issues and endings</summary>
            <div className={styles['in']}>{work}</div>
          </details>
          <details className={styles['disclosure']}>
            <summary>Working agreements</summary>
            <p className={styles['in']}>{agreementWords(sprint)}</p>
          </details>
        </div>
      ) : (
        <div className={styles['section']}>{work}</div>
      )}
      <div className={styles['section']}>
        <CostByRole runs={runs} />
        <RecordDownload name={`sprint ${sprint.id}`} onDownload={onDownload} />
      </div>
    </>
  )
}
