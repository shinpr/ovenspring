import type { ReactNode } from 'react'
import type { EndedSprint, ErrorNow } from '../../api/types.gen.ts'
import { Button } from '../../components/Button/Button.tsx'
import { clock, dayHeading } from '../../lib/time.ts'
import { byDay, type Filter, type Option, type Row } from '../../lib/timeline.ts'
import { RecordsHeading } from '../sprints/RecordsHeading.tsx'
import { ErrorsNow } from './ErrorsNow.tsx'
import { EventFilters } from './EventFilters.tsx'
import styles from './Events.module.css'
import { TimelineRow } from './TimelineRow.tsx'

/** How one source of the timeline last answered. */
interface Source {
  /** Its latest read failed: what it lists is from `answeredAt`, or nothing could be read. */
  failed: boolean
  answeredAt: Date | undefined
}

/** What the list says when it lists nothing. */
export type Empty = 'nothing-recorded' | 'no-match'

interface Props extends Filter {
  sprints: readonly Option[]
  issues: readonly Option[]
  onFilter: (change: Partial<Filter>) => void
  /** The entries shown, newest first; undefined while neither source has answered. */
  rows: readonly Row[] | undefined
  empty: Empty | null
  /** Older matching entries remain to be shown. */
  more: boolean
  onOlder: () => void
  events: Source
  runs: Source
  /** Some events name only their run, and the runs' records could not be read to place them. */
  attributionIncomplete: boolean
  /** Every error going on; null while the events cannot be read; undefined before they answer. */
  errors: readonly ErrorNow[] | null | undefined
  notices: boolean
  slack: boolean
  /** The sprints Records lists, to name and link a sprint by. */
  records: readonly EndedSprint[]
  /** The scoped download, when a sprint or an issue is chosen. */
  download: ReactNode
  /** Said once the list answers a change of filters: how many entries it holds. */
  announcement: string
  now: Date
}

const RETRY = 'The dashboard tries again in a few seconds.'

type Gap = { text: string; role: 'alert' | 'status' }

/** Why one source's entries may be missing: none listed yet, or listed as last read. */
function gap(source: Source, what: string, rest: string): Gap[] {
  if (!source.failed) {
    return []
  }
  return source.answeredAt === undefined
    ? [{ text: `The ${what} could not be read, so ${rest} ${RETRY}`, role: 'alert' }]
    : [
        {
          text: `The ${what} could not be read since ${clock(source.answeredAt.toISOString())}. Those listed are as they were then. ${RETRY}`,
          role: 'status',
        },
      ]
}

/** Why the list may be missing entries, one sentence per source that could not be read. */
function gaps({ events, runs, attributionIncomplete, show }: Props): Gap[] {
  const placing: Gap = {
    text: "The runs' records could not be read, so an event that names only its run shows no issue or sprint, and choosing either leaves it out.",
    role: 'status',
  }
  return [
    ...gap(
      events,
      'events',
      'only runs are listed and whether something is wrong now is not known.'
    ),
    ...(show === 'all' ? gap(runs, 'runs', 'only events are listed.') : []),
    ...(attributionIncomplete ? [placing] : []),
  ]
}

/** P7 Events and runs: what the factory recorded and ran, newest first, narrowed together. */
export function EventsView(props: Props) {
  const { show, sprint, issue, sprints, issues, onFilter, rows, empty, more, onOlder, now } = props
  const filtered = sprint !== '' || issue !== ''
  return (
    <>
      <RecordsHeading view="events" />
      {props.errors !== undefined && (
        <ErrorsNow errors={props.errors} notices={props.notices} slack={props.slack} now={now} />
      )}
      <section className={styles['group']} aria-label="Events and runs">
        <EventFilters
          show={show}
          sprint={sprint}
          issue={issue}
          sprints={sprints}
          issues={issues}
          onFilter={onFilter}
        >
          {props.download}
        </EventFilters>
        {gaps(props).map(({ text, role }) => (
          <p key={text} className={styles['gap']} role={role}>
            {text}
          </p>
        ))}
        <p className={styles['announcement']} role="status">
          {props.announcement}
        </p>
        <div className={styles['days']}>
          {empty === 'nothing-recorded' && (
            <p className={styles['empty']}>Nothing has been recorded yet.</p>
          )}
          {empty === 'no-match' && (
            <p className={styles['empty']}>No records match these filters.</p>
          )}
          {rows !== undefined &&
            byDay(rows).map(([day, group]) => (
              <section key={day ?? 'undated'} aria-labelledby={`day-${day ?? 'undated'}`}>
                <h2 className={styles['day']} id={`day-${day ?? 'undated'}`}>
                  {day === null ? 'Time unavailable' : dayHeading(group[0]?.at ?? day, now)}
                </h2>
                <ul className={styles['list']}>
                  {group.map((row) => (
                    <TimelineRow key={row.id} row={row} records={props.records} now={now} />
                  ))}
                </ul>
              </section>
            ))}
          {more ? (
            <div className={styles['more']}>
              <Button onClick={onOlder}>Show older records</Button>
            </div>
          ) : (
            rows !== undefined &&
            rows.length > 0 &&
            !filtered &&
            show === 'all' &&
            !props.events.failed &&
            !props.runs.failed && (
              <p className={styles['end']}>That is everything the factory has recorded.</p>
            )
          )}
        </div>
      </section>
    </>
  )
}
