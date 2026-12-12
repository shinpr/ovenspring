import { useEffect, useRef } from 'react'
import { Link, useLocation } from 'react-router'
import { api } from '../../api/client.ts'
import type { EndedSprint, Overview } from '../../api/types.gen.ts'
import { type Polled, usePoll } from '../../api/usePoll.ts'
import { Contact } from '../../components/Contact/Contact.tsx'
import { saveFile } from '../../lib/download.ts'
import appStyles from '../App.module.css'
import { useShell } from '../Shell.tsx'
import { SprintRecord } from './SprintRecord.tsx'
import styles from './Sprints.module.css'
import { SprintsView } from './SprintsView.tsx'

const RECORD = '#sprint-'

/**
 * The sprint record a fragment names: `undefined` for the Records index, `null` for a fragment
 * that names no sprint because it cannot be decoded.
 */
function named(hash: string): string | null | undefined {
  if (!hash.startsWith(RECORD)) {
    return undefined
  }
  try {
    return decodeURIComponent(hash.slice(RECORD.length))
  } catch {
    return null
  }
}

function Unknown({ id }: { id: string | null }) {
  return (
    <>
      <h1 className={appStyles['title']}>Sprint record</h1>
      <p className={styles['missing']}>
        {id === null
          ? 'This address names no sprint record.'
          : `The factory keeps no record of sprint ${id}.`}{' '}
        <Link to="/sprints">See every sprint record</Link>
      </p>
    </>
  )
}

/** Records' sprints at `/sprints`, and one sprint's record at `/sprints#sprint-<id>`. */
/**
 * The overview's live work for `sprint`: the overview when it describes this sprint, `null` once
 * the sprint is not the current one, and `undefined` while a current sprint's work is not known,
 * so a sprint under way is never shown as a finished record.
 */
function liveOf(sprint: EndedSprint, overview: Polled<Overview>): Overview | null | undefined {
  if (sprint.endedAt !== null) {
    return null
  }
  const live = overview.data
  if (live?.sprint?.id === sprint.id) {
    return live
  }
  return live !== undefined && !overview.failed ? null : undefined
}

export function SprintsPage() {
  const { overview } = useShell()
  const { hash } = useLocation()
  const id = named(hash)
  const { data, answeredAt, failed } = usePoll(`sprints:${id ?? ''}`, async () => ({
    sprints: await api.sprintRecords(),
    runs: typeof id === 'string' ? await api.launches({ sprint: id }) : [],
  }))
  // A record is a page of its own: it opens at its top, wherever the list was scrolled.
  const opened = useRef(hash)
  useEffect(() => {
    if (opened.current !== hash) {
      opened.current = hash
      window.scrollTo({ top: 0 })
    }
  })
  const contact = (
    <Contact
      what={id === undefined ? 'The sprint records' : 'This sprint record'}
      answeredAt={answeredAt}
      failed={failed}
    />
  )
  if (data === undefined) {
    return contact
  }
  const live = overview.data
  if (id === undefined) {
    const current =
      live?.sprint === null || live === undefined
        ? null
        : { id: live.sprint.id, state: live.status.state }
    return (
      <>
        {contact}
        <SprintsView sprints={data.sprints} current={current} />
      </>
    )
  }
  const sprint = data.sprints.find((s) => s.id === id)
  if (sprint === undefined) {
    return (
      <>
        {contact}
        <Unknown id={id} />
      </>
    )
  }
  return (
    <>
      {contact}
      <SprintRecord
        sprint={sprint}
        live={liveOf(sprint, overview)}
        liveRead={{ failed: overview.failed, answeredAt: overview.answeredAt }}
        runs={data.runs}
        now={new Date()}
        onDownload={() => saveFile(`sprint:${sprint.id}`)}
      />
    </>
  )
}
