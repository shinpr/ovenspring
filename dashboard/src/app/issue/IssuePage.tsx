import { useParams, useSearchParams } from 'react-router'
import { api } from '../../api/client.ts'
import { usePoll } from '../../api/usePoll.ts'
import { Contact } from '../../components/Contact/Contact.tsx'
import { saveFile } from '../../lib/download.ts'
import { concerns } from '../../lib/work.ts'
import { useShell } from '../Shell.tsx'
import { IssueView } from './IssueView.tsx'

export function IssuePage() {
  const { key = '' } = useParams()
  const { overview } = useShell()
  const [params] = useSearchParams()
  const sprint = params.get('sprint') ?? undefined
  const { data, answeredAt, failed } = usePoll(`issue:${key}:${sprint ?? ''}`, async () => {
    const issue = await api.issue(key, sprint)
    // The runs of the run shown, which the answer names, not of every run of the key.
    return { issue, runs: await api.launches({ issue: key, sprint: issue.sprint ?? undefined }) }
  })
  const contact = <Contact what="This issue" answeredAt={answeredAt} failed={failed} />
  if (data === undefined) {
    return contact
  }
  const { issue } = data
  return (
    <>
      {contact}
      <IssueView
        issue={issue}
        // A failed overview read keeps its last decisions; the issue's own answer is current.
        requests={
          overview.failed
            ? undefined
            : overview.data?.decisions.filter((r) => concerns(r, key, issue.sprint))
        }
        ways={overview.data?.ways ?? null}
        previewEnabled={overview.data?.previewEnabled ?? false}
        runs={data.runs}
        now={new Date()}
        onDownload={() => saveFile(`issue:${key}`)}
        onCancel={(words) => api.cancelIssue(key, words, issue.begunAt)}
      />
    </>
  )
}
