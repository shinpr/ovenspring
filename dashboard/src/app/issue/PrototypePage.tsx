import type { ReactNode } from 'react'
import { Link, useParams, useSearchParams } from 'react-router'
import { api } from '../../api/client.ts'
import type { Waiting, Way } from '../../api/types.gen.ts'
import { usePoll } from '../../api/usePoll.ts'
import { Breadcrumb } from '../../components/Breadcrumb/Breadcrumb.tsx'
import { Contact } from '../../components/Contact/Contact.tsx'
import { ExternalLink } from '../../components/ExternalLink/ExternalLink.tsx'
import { answer, answeredIn, decisionStatus } from '../../lib/ways.ts'
import appStyles from '../App.module.css'
import { useShell } from '../Shell.tsx'
import styles from './Prototype.module.css'

/** Where the owner approves the prototype, or replies to it. */
function WhereToApprove({ waiting, ways }: { waiting: Waiting; ways: readonly Way[] | null }) {
  const at = decisionStatus(ways, waiting)
  if (at.at === 'github') {
    return null
  }
  let where: ReactNode = null
  if (at.answerAt !== null) {
    where = (
      <>
        <ExternalLink href={at.answerAt}>Approve or reply in Slack</ExternalLink>{' '}
        <span className={styles['muted']}>You approve it{answer(ways)}.</span>
      </>
    )
  } else if (at.inSlack || at.inSession) {
    where = <span className={styles['muted']}>Approve or reply{answer(answeredIn(at))}.</span>
  }
  if (where === null && at.message === null) {
    return null
  }
  return (
    <p className={styles['approve']}>
      {where}
      {at.message !== null && (
        <>
          {where !== null && ' '}
          <ExternalLink className={styles['muted']} href={at.message}>
            Slack message
          </ExternalLink>
        </>
      )}
    </p>
  )
}

/**
 * The issue's prototype, as the lead wrote it. An agent wrote its page, so it runs in a sandbox
 * without the dashboard's origin: its scripts run, but cannot reach the dashboard or its cookie.
 */
export function PrototypePage() {
  const { key = '' } = useParams()
  const { overview } = useShell()
  const issue = encodeURIComponent(key)
  const [params] = useSearchParams()
  const sprint = params.get('sprint')
  // The run the page shows, as its URL names it.
  const run = sprint === null ? '' : `?sprint=${encodeURIComponent(sprint)}`
  const { data, answeredAt, failed } = usePoll(`issue:${key}:${sprint ?? ''}`, () =>
    api.issue(key, sprint ?? undefined)
  )
  return (
    <>
      <Contact what="This prototype's issue" answeredAt={answeredAt} failed={failed} />
      <Breadcrumb>
        <Link to={`/issues/${issue}${run}`}>{key}</Link> / Prototype
      </Breadcrumb>
      <div className={styles['head']}>
        <h1 className={appStyles['title']}>
          Prototype{data === undefined ? '' : `: ${data.title}`}
        </h1>
      </div>
      {data?.decision?.ask === 'approve-prototype' && (
        <WhereToApprove waiting={data.decision} ways={overview.data?.ways ?? null} />
      )}
      <iframe
        className={styles['frame']}
        title={`Prototype of ${key}`}
        sandbox="allow-scripts"
        src={`/api/v1/issues/${issue}/prototype${run}`}
      />
    </>
  )
}
