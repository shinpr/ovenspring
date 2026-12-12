import { Link } from 'react-router'
import type { LaunchRow } from '../../api/types.gen.ts'
import { dayAndClock } from '../../lib/time.ts'
import { resultTone, runCost, runSentence, runTime } from '../../lib/vocabulary.ts'
import styles from './RunLine.module.css'

/** The page of the run `id`, the same address however it is reached. */
export function runPath(id: string): string {
  return `/runs/${encodeURIComponent(id)}`
}

interface Props {
  run: LaunchRow
  now: Date
}

/** One of an issue's runs as a line: when it started, who did what and how it ended, leading to
 * the run's page, then how long it took and what it cost. */
export function RunLine({ run, now }: Props) {
  const { who, what, result } = runSentence(run)
  const tone = resultTone(run.result)
  return (
    <li className={styles['issue']}>
      <span className={styles['time']}>{dayAndClock(run.startedAt)}</span>
      <span className={styles['text']}>
        <Link to={runPath(run.id)}>
          <span className={styles['who']}>{who}</span> {what}
        </Link>
        {result !== undefined && <span className={styles[tone]}> → {result}</span>}
      </span>
      <span className={styles['spent']}>
        {runTime(run, now)} · {runCost(run)}
      </span>
    </li>
  )
}
