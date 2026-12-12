import { Link } from 'react-router'
import type { IssueRow, Request, Way } from '../../api/types.gen.ts'
import { settingsPath } from '../../lib/settings.ts'
import { duration } from '../../lib/time.ts'
import { concerns, issuePath, LIMITS_WORDS, spendWords, standing } from '../../lib/work.ts'
import { ExternalLink } from '../ExternalLink/ExternalLink.tsx'
import { RequestContext } from '../RequestContext/RequestContext.tsx'
import styles from './SprintWork.module.css'

interface Props {
  /** The sprint's issues, in the stable order the factory lists them. */
  issues: readonly IssueRow[]
  /** The sprint the rows belong to: a request of another sprint's run of a key is not theirs. */
  sprint: string
  requests: readonly Request[]
  ways: readonly Way[] | null
  previewEnabled: boolean
  now: Date
}

function Row({
  row,
  sprint,
  requests,
  ways,
  previewEnabled,
  now,
}: Omit<Props, 'issues'> & { row: IssueRow }) {
  const { head, yours, detail, problem, limits } = standing(row, requests.length > 0, now)
  const spend = spendWords(row.spend)
  const ownsPull = requests.some(
    (r) => r.ask === 'merge-on-github' || r.ask === 'approve-on-github'
  )
  const id = `work-${row.key}`
  return (
    <li className={styles['row']} aria-labelledby={id}>
      <div className={styles['issue']}>
        <Link className={styles['issueLink']} to={issuePath(row.key, sprint)} id={id}>
          <code>{row.key}</code> <span>{row.title}</span>
        </Link>
        {row.pullRequest !== null && row.now.ended === null && !ownsPull && (
          <p className={styles['pull']}>
            <ExternalLink href={row.pullRequest} place="on GitHub">
              {`Review #${row.pullRequest.split('/').pop() ?? ''} on GitHub`}
            </ExternalLink>
          </p>
        )}
      </div>
      <div>
        <b className={yours ? styles['yours'] : undefined}>{head}</b>
        {detail !== '' && (
          <p className={problem ? `${styles['detail']} ${styles['problem']}` : styles['detail']}>
            {detail}
            {limits && (
              <>
                : <Link to={settingsPath('limits')}>{LIMITS_WORDS}</Link>
              </>
            )}
          </p>
        )}
      </div>
      <p className={styles['amount']}>
        <span className={styles['label']}>In phase </span>
        {row.phaseStartedAt === null ? '—' : duration(row.phaseStartedAt, now)}
        {row.runningSince !== null && (
          <small>
            <span className={styles['sr']}>, </span>Run · {duration(row.runningSince, now)}
          </small>
        )}
      </p>
      <p className={styles['amount']}>
        <span className={styles['label']}>Issue cost </span>
        {spend.amount}
        {spend.unpriced !== null && <small> {spend.unpriced}</small>}
      </p>
      {requests.map((r) => (
        <div key={`${r.ask}${r.link ?? ''}`} className={styles['request']}>
          <RequestContext
            request={r}
            ways={ways}
            previewEnabled={previewEnabled}
            phase={row.now.phase}
          />
        </div>
      ))}
    </li>
  )
}

/**
 * The sprint's issues, one row each in a stable order: what each is doing or how it ended, how
 * long its phase has run, what it cost, and every request on it, so the owner compares the work
 * without the rows moving.
 */
export function SprintWork({ issues, sprint, requests, ways, previewEnabled, now }: Props) {
  return (
    <section className={styles['work']} aria-label="Sprint work">
      <p className={styles['head']} aria-hidden="true">
        <span>Issue</span>
        <span>Current work or ending</span>
        <span>In phase</span>
        <span>Issue cost</span>
      </p>
      <ul className={styles['rows']}>
        {issues.map((row) => (
          <Row
            key={row.key}
            row={row}
            sprint={sprint}
            requests={requests.filter((r) => concerns(r, row.key, sprint))}
            ways={ways}
            previewEnabled={previewEnabled}
            now={now}
          />
        ))}
      </ul>
    </section>
  )
}
