import { Link } from 'react-router'
import type { IssueRow, Overview, Request } from '../../api/types.gen.ts'
import {
  FactoryStatus,
  factoryStatus,
  StatusLines,
} from '../../components/FactoryStatus/FactoryStatus.tsx'
import { RequestContext } from '../../components/RequestContext/RequestContext.tsx'
import { SprintWork } from '../../components/SprintWork/SprintWork.tsx'
import { day, dayAndClock } from '../../lib/time.ts'
import { written } from '../../lib/typed.tsx'
import { concerns, spendWords, sprintPath } from '../../lib/work.ts'
import appStyles from '../App.module.css'
import styles from './Now.module.css'

interface Props {
  overview: Overview
  now: Date
  /** When the last call to the factory failed, while calls fail. */
  lostAt?: Date | undefined
}

/** The sprint's issues counted by where they are; only the counts that hold anything. */
function counts(issues: readonly IssueRow[], requests: readonly Request[], sprint: string) {
  const yours = (i: IssueRow) =>
    i.now.ended === null &&
    (i.now.section === 'you' || requests.some((r) => concerns(r, i.key, sprint)))
  const working = issues.filter((i) => i.now.section === 'in-progress' && !yours(i))
  const onHold = working.length > 0 && working.every((i) => i.now.onHold)
  return [
    { n: working.length, label: onHold ? 'on hold' : 'in progress', yours: false },
    { n: issues.filter(yours).length, label: 'waiting for you', yours: true },
    {
      n: issues.filter((i) => i.now.section === 'waiting-to-start' && !yours(i)).length,
      label: 'waiting to start',
      yours: false,
    },
    { n: issues.filter((i) => i.now.ended === 'merged').length, label: 'merged', yours: false },
    {
      n: issues.filter((i) => i.now.ended !== null && i.now.ended !== 'merged').length,
      label: 'ended without merging',
      yours: false,
    },
  ].filter((c) => c.n > 0)
}

function Requests({ requests, overview }: { requests: readonly Request[]; overview: Overview }) {
  if (requests.length === 0) {
    return null
  }
  return (
    <section className={styles['requests']} aria-label="Waiting for you">
      <ul className={styles['list']}>
        {requests.map((r) => (
          <li key={`${r.issue ?? ''}${r.sprint ?? ''}${r.ask}${r.link ?? ''}`}>
            <RequestContext
              request={r}
              ways={overview.ways}
              previewEnabled={overview.previewEnabled}
              named
            />
          </li>
        ))}
      </ul>
    </section>
  )
}

/**
 * The factory at a glance: its state, the sprint's purpose, and every issue of the sprint in one
 * stable list with what it does, what it cost and what waits on the owner.
 */
export function NowView({ overview, now, lostAt }: Props) {
  const { sprint, decisions, issues } = overview
  if (sprint === null) {
    return (
      <>
        <FactoryStatus overview={overview} lostAt={lostAt} />
        <Requests requests={decisions} overview={overview} />
        <p className={styles['sprint']}>
          {overview.lastSprintEndedAt === null ? (
            'No sprint has run yet.'
          ) : (
            <>
              No sprint running. The last sprint ended {dayAndClock(overview.lastSprintEndedAt)}.{' '}
              <Link to="/sprints">Sprint records</Link>
            </>
          )}
        </p>
      </>
    )
  }
  const said = factoryStatus(overview, lostAt)
  // A request on no row of this sprint stays beside the sprint: a sprint decision, an earlier
  // run's open question, or the working agreements.
  const apart = decisions.filter((d) => !issues.some((i) => concerns(d, i.key, sprint.id)))
  const spend = spendWords(sprint.spend)
  const review = overview.status.state === 'review-with-owner'
  return (
    <>
      <div className={styles['intro']}>
        <div className={styles['line']}>
          <p role="status" className={`${styles['state']} ${styles[said.tone]}`}>
            {said.title}
          </p>
          <p className={styles['meta']}>
            {sprint.startedAt !== null && `Sprint begun ${day(sprint.startedAt)} · `}
            {spend.amount === '—' ? 'No runs yet' : `Cost ${spend.amount}`}
            {spend.unpriced !== null && ` ${spend.unpriced}`}{' '}
            <Link to={sprintPath(sprint.id)}>
              {review ? 'Key results and evidence' : 'Sprint record'}
            </Link>
          </p>
        </div>
        <h1 className={appStyles['title']}>{written(sprint.purpose)}</h1>
        <p className={styles['counts']}>
          {counts(issues, decisions, sprint.id).map((c) => (
            <span key={c.label} className={c.yours ? styles['yours'] : undefined}>
              {c.n} {c.label}
            </span>
          ))}
        </p>
      </div>
      <div
        className={
          said.tone === 'halt' ? `${styles['details']} ${styles['stop']}` : styles['details']
        }
      >
        <StatusLines lines={said.lines} />
      </div>
      <Requests requests={apart} overview={overview} />
      <SprintWork
        issues={issues}
        sprint={sprint.id}
        requests={decisions}
        ways={overview.ways}
        previewEnabled={overview.previewEnabled}
        now={now}
      />
    </>
  )
}
