import type { ReactNode } from 'react'
import { Link } from 'react-router'
import type { EventIssue, EventLine as Line, NoticeState } from '../../api/types.gen.ts'
import { ExternalLink } from '../../components/ExternalLink/ExternalLink.tsx'
import { clock, clockOn } from '../../lib/time.ts'
import { eventSentence, type Part, trackerLinkName } from '../../lib/vocabulary.ts'
import styles from './Events.module.css'

/** A sentence's parts as the page shows them: commands in the mono face, words in quotes. */
export function Words({ parts }: { parts: readonly Part[] }) {
  const [first, ...rest] = parts
  return first === undefined ? null : (
    <>
      <Shown part={first} />
      <Words parts={rest} />
    </>
  )
}

function Shown({ part }: { part: Part }): ReactNode {
  if (typeof part === 'string') {
    return part
  }
  if ('code' in part) {
    return <code>{part.code}</code>
  }
  if ('quote' in part) {
    return <q>{part.quote}</q>
  }
  return <Link to="/settings/connections">{part.settings}</Link>
}

/** An issue key: a link to its page when the factory has a record of it, plain text otherwise. */
export function IssueKey({ issue }: { issue: EventIssue }) {
  return issue.known ? <Link to={`/issues/${issue.key}`}>{issue.key}</Link> : issue.key
}

/**
 * Whether the owner heard of this start or clear; nothing when no notice was due, because Slack was
 * not chosen.
 */
function toldWords(told: NoticeState, at: string): string[] {
  switch (told.state) {
    case 'told': {
      const when = clockOn(told.at, at)
      return [when === clock(at) ? 'You were told in Slack.' : `You were told in Slack at ${when}.`]
    }
    case 'waiting':
      return ['Not told yet.']
    case 'failed':
      return ['Not told: Slack did not confirm the message.']
    case 'off':
      return ['Not told: error notices are off.']
    case 'notDue':
      return []
  }
}

/** What the line's second line says: how often its error happened, and who was told. */
function after(line: Line): string[] {
  const e = line.error
  if (e === null) {
    return []
  }
  switch (e.role) {
    case 'started':
      return [
        ...(e.times > 1
          ? [
              `Happened ${e.times} times${e.open ? ' so far' : ''}, last at ${clockOn(e.last, line.at)}.`,
            ]
          : []),
        ...toldWords(e.told, line.at),
      ]
    case 'repeat':
      return [
        ...(e.times > 1 ? [`Happened ${e.times} times, last at ${clockOn(e.last, line.at)}.`] : []),
        `Same error as at ${clockOn(e.startedAt, line.at)}, so no new message.`,
      ]
    case 'cleared':
      return toldWords(e.told, line.at)
  }
}

/** What a recorded line says happened: its error's word, its sentence, then who was told. */
export function EventMessage({ line }: { line: Line }) {
  const role = line.error?.role
  const url = line.kind === 'filter-dropped' ? line.fields['url'] : undefined
  const second = after(line)
  return (
    <>
      {role === 'started' || role === 'repeat' ? (
        <span className={`${styles['word']} ${styles['fail']}`}>Error</span>
      ) : null}
      {role === 'cleared' ? (
        <span className={`${styles['word']} ${styles['ok']}`}>Cleared</span>
      ) : null}
      {role === undefined ? null : ' '}
      <Words parts={eventSentence(line)} />
      {(second.length > 0 || typeof url === 'string') && (
        <span className={styles['after']}>
          {second.join(' ')}
          {typeof url === 'string' && (
            <>
              {second.length > 0 && ' '}
              <ExternalLink href={url}>{trackerLinkName(url)}</ExternalLink>
            </>
          )}
        </span>
      )}
    </>
  )
}
