import { Link } from 'react-router'
import type { EndedSprint, State } from '../../api/types.gen.ts'
import { metWords, sprintCost, sprintStatus } from '../../lib/sprints.ts'
import { day } from '../../lib/time.ts'
import { written } from '../../lib/typed.tsx'
import { sprintPath } from '../../lib/work.ts'
import { RecordsHeading } from './RecordsHeading.tsx'
import styles from './Sprints.module.css'

interface Props {
  /** The current sprint once it started, then the sprints that ended, newest first. */
  sprints: readonly EndedSprint[]
  /** The factory's state, when the overview describes the current sprint listed. */
  current: { id: string; state: State } | null
}

/** Records' sprints: the current one, then those that ended, each leading to its record. */
export function SprintsView({ sprints, current }: Props) {
  return (
    <>
      <RecordsHeading view="sprints" />
      {sprints.length === 0 ? (
        <p className={styles['muted']}>
          No sprint is recorded yet. Events and runs lists what the factory has done so far.
        </p>
      ) : (
        <ul className={styles['index']}>
          {sprints.map((s) => {
            const state = current?.id === s.id ? current.state : null
            return (
              <li key={s.id} className={styles['entry']}>
                <p className={styles['meta']}>
                  {[
                    s.startedAt === null ? null : day(s.startedAt),
                    sprintStatus(s, state),
                    metWords(s),
                    sprintCost(s),
                  ]
                    .filter((part) => part !== null)
                    .join(' · ')}
                </p>
                <h2 className={styles['purpose']}>
                  <Link to={sprintPath(s.id)}>
                    {s.purpose === '' ? `Sprint ${s.id}` : written(s.purpose)}
                  </Link>
                </h2>
              </li>
            )
          })}
        </ul>
      )}
    </>
  )
}
