import { useEffect, useState } from 'react'
import { useParams } from 'react-router'
import { ApiError, api } from '../../api/client.ts'
import type { LaunchDetail, Settings } from '../../api/types.gen.ts'
import { usePoll } from '../../api/usePoll.ts'
import { Contact } from '../../components/Contact/Contact.tsx'
import { RunPanel } from '../../components/RunPanel/RunPanel.tsx'

/** The run, or `null` when the records name no run by that id. */
async function readRun(id: string): Promise<LaunchDetail | null> {
  try {
    return await api.launch(id)
  } catch (e) {
    if (e instanceof ApiError && e.status === 404) {
      return null
    }
    throw e
  }
}

/** The saved settings, read once for the comparison; `null` when they cannot be read. */
function useSavedSettings(): Settings | null | undefined {
  const [settings, setSettings] = useState<Settings | null | undefined>()
  useEffect(() => {
    let current = true
    api.settings().then(
      (read) => {
        if (current) {
          setSettings(read)
        }
      },
      () => {
        if (current) {
          setSettings(null)
        }
      }
    )
    return (): void => {
      current = false
    }
  }, [])
  return settings
}

/** One run by its id, read again while open so a running run keeps talking. */
export function RunPage() {
  const { id = '' } = useParams()
  const { data, answeredAt, failed } = usePoll(`launch:${id}`, () => readRun(id))
  const settings = useSavedSettings()
  const contact = <Contact what="This run" answeredAt={answeredAt} failed={failed} />
  if (data === undefined && failed) {
    return contact
  }
  return (
    <>
      {contact}
      <RunPanel run={data} now={new Date()} logUrl={api.logUrl(id)} settings={settings} />
    </>
  )
}
