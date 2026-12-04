import { useState } from 'react'
import { useParams, useSearchParams } from 'react-router'
import { api } from '../../api/client.ts'
import { usePoll } from '../../api/usePoll.ts'
import { Contact } from '../../components/Contact/Contact.tsx'
import { saveFile } from '../../lib/download.ts'
import { RunDrawer } from '../RunDrawer.tsx'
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
  const [run, setRun] = useState<string | undefined>()
  const contact = <Contact what="This issue" answeredAt={answeredAt} failed={failed} />
  if (data === undefined) {
    return contact
  }
  return (
    <>
      {contact}
      <IssueView
        issue={data.issue}
        ways={overview.data?.ways ?? null}
        runs={data.runs}
        now={new Date()}
        onOpenRun={setRun}
        onDownload={() => saveFile(`issue:${key}`)}
        onCancel={(words) => api.cancelIssue(key, words, data.issue.begunAt)}
      />
      {run !== undefined && <RunDrawer id={run} onClose={() => setRun(undefined)} />}
    </>
  )
}
