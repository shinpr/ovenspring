import { Link } from 'react-router'
import type { EndedSprint, LaunchRow } from '../../api/types.gen.ts'
import { runPath } from '../../components/RunLine/RunLine.tsx'
import { type Row, rowClock, sprintLabel } from '../../lib/timeline.ts'
import { unmarked } from '../../lib/typed.tsx'
import { resultTone, runCost, runSentence, runTime } from '../../lib/vocabulary.ts'
import { issuePath, sprintPath } from '../../lib/work.ts'
import { EventMessage } from './EventLine.tsx'
import styles from './Events.module.css'

interface Props {
  row: Row
  /** The sprints Records lists, current first, to name and link a sprint by. */
  records: readonly EndedSprint[]
  now: Date
}

/** The issue an entry concerns: a link to that occurrence's page when the factory knows it. */
function IssueRef({ row }: { row: Row }) {
  if (row.issue === null) {
    return null
  }
  const known = row.source === 'event' ? (row.line.issue?.known ?? false) : true
  return known ? <Link to={issuePath(row.issue, row.sprint)}>{row.issue}</Link> : row.issue
}

/** The sprint an entry was recorded in, by when it began: a link to its record when Records
 * lists it, its name in text otherwise. */
function SprintRef({ row, records }: { row: Row; records: readonly EndedSprint[] }) {
  if (row.sprint === null) {
    return null
  }
  const record = records.find((s) => s.id === row.sprint)
  const listed = row.source === 'event' ? (row.line.sprint?.listed ?? false) : record !== undefined
  const purpose = record?.purpose ?? (row.source === 'event' ? row.line.sprint?.purpose : null)
  const name = `Sprint ${sprintLabel(row.sprint, records)}`
  const about =
    purpose === null || purpose === undefined || purpose === '' ? undefined : unmarked(purpose)
  return listed ? (
    <Link to={sprintPath(row.sprint)} title={about}>
      {name}
    </Link>
  ) : (
    <span title={about}>{name}</span>
  )
}

/** A run as its entry reads: who did what, leading to the run, then how long and what it cost. */
function RunMessage({ run, now }: { run: LaunchRow; now: Date }) {
  const { who, what, result } = runSentence(run)
  return (
    <>
      <Link to={runPath(run.id)}>
        {who} {what}
      </Link>
      {result !== undefined && <span className={styles[resultTone(run.result)]}> → {result}</span>}
      <span className={styles['spent']}>
        {' '}
        · {runTime(run, now)} · {runCost(run)}
      </span>
    </>
  )
}

/** One entry: clock · Event or Run · issue · what happened · sprint. */
export function TimelineRow({ row, records, now }: Props) {
  return (
    <li className={styles['row']} id={row.id} tabIndex={-1}>
      <span className={styles['clock']}>{rowClock(row)}</span>
      <span className={styles['type']}>{row.source === 'event' ? 'Event' : 'Run'}</span>
      <span className={styles['issue']}>
        <IssueRef row={row} />
      </span>
      <span className={styles['message']}>
        {row.source === 'event' ? (
          <EventMessage line={row.line} />
        ) : (
          <RunMessage run={row.run} now={now} />
        )}
      </span>
      <span className={styles['sprint']}>
        <SprintRef row={row} records={records} />
      </span>
    </li>
  )
}
