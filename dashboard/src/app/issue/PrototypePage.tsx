import { Link, useParams, useSearchParams } from 'react-router'
import { api } from '../../api/client.ts'
import type { IssueDetail, Request } from '../../api/types.gen.ts'
import { usePoll } from '../../api/usePoll.ts'
import { Contact } from '../../components/Contact/Contact.tsx'
import { RequestContext } from '../../components/RequestContext/RequestContext.tsx'
import { concerns, issuePath } from '../../lib/work.ts'
import appStyles from '../App.module.css'
import { useShell } from '../Shell.tsx'
import styles from './Prototype.module.css'

/**
 * The prototype approval waiting on this run of the issue: from the live overview while its last
 * read succeeded, else the issue's own answer, so an approval answered meanwhile is not asked again. A past run's copy waits on nothing, and no other request belongs
 * here, whatever else waits first.
 */
function approval(issue: IssueDetail, decisions: readonly Request[] | undefined): Request | null {
  if (!issue.live) {
    return null
  }
  const waiting = decisions?.filter((r) => concerns(r, issue.key, issue.sprint)) ?? [issue.decision]
  return waiting.find((r) => r?.ask === 'approve-prototype') ?? null
}

/**
 * The prototype a notice links to, in the run of the issue the notice named, and where the owner
 * answers it. An agent wrote its page, so it runs in a sandbox without the dashboard's origin: its
 * scripts run, but cannot reach the dashboard or its cookie. The answer is given in the
 * conversation, never here.
 */
export function PrototypePage() {
  const { key = '' } = useParams()
  const { overview } = useShell()
  const [params] = useSearchParams()
  const sprint = params.get('sprint')
  const { data, answeredAt, failed } = usePoll(`issue:${key}:${sprint ?? ''}`, () =>
    api.issue(key, sprint ?? undefined)
  )
  const contact = <Contact what="This prototype's issue" answeredAt={answeredAt} failed={failed} />
  if (data === undefined) {
    return contact
  }
  const request = approval(data, overview.failed ? undefined : overview.data?.decisions)
  // The copy of the run the issue answer resolved, so the frame and the issue link name the same run.
  const run = data.sprint === null ? '' : `?${new URLSearchParams({ sprint: data.sprint })}`
  return (
    <>
      {contact}
      <div className={styles['head']}>
        <p className={styles['issue']}>
          <Link to={issuePath(data.key, data.sprint)}>
            <code>{data.key}</code> {data.title}
          </Link>
        </p>
        <h1 className={appStyles['title']}>
          {request === null ? 'Prototype' : 'Approve this prototype?'}
        </h1>
        {request !== null && (
          <RequestContext
            request={request}
            ways={overview.data?.ways ?? null}
            previewEnabled={false}
            phase={data.now.phase}
            prominent
          />
        )}
      </div>
      {data.prototype ? (
        <iframe
          className={styles['frame']}
          title={`Prototype of ${data.key}`}
          sandbox="allow-scripts allow-forms"
          src={`/api/v1/issues/${encodeURIComponent(data.key)}/prototype${run}`}
        />
      ) : (
        <p className={styles['missing']}>
          No prototype is kept for this run of {data.key}. The issue page shows what it holds.
        </p>
      )}
    </>
  )
}
