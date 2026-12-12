import { useCallback, useEffect, useRef, useState } from 'react'
import { Navigate, useParams, useSearchParams } from 'react-router'
import { ApiError, api } from '../../api/client.ts'
import type { LaunchRow, Settings, Skills } from '../../api/types.gen.ts'
import { FIRST_TASK, settingsTask } from '../../lib/settings.ts'
import { useShell } from '../Shell.tsx'
import { SettingsView } from './SettingsView.tsx'

/** A save that may have written part of what it was sent, after the settings are read again. */
const UNCERTAIN = {
  uncertain:
    'The save did not finish, so some of it may be written. The settings were read again; check them before saving again.',
}

/**
 * A save that may have written part of what it was sent, when the settings could not be read
 * again: what is shown may no longer be saved, so no save is sent until they are read.
 */
const UNREAD = {
  uncertain:
    'The save did not finish, so some of it may be written, and the settings could not be read again. Your changes are kept; save again once the settings can be read, and check them first.',
}

/** The run a link from it names, read for its step, issue and start; undefined until read. */
function useSourceRun(id: string | undefined): LaunchRow | undefined {
  const [run, setRun] = useState<LaunchRow | undefined>()
  useEffect(() => {
    setRun(undefined)
    if (id === undefined) {
      return undefined
    }
    let current = true
    api
      .launch(id)
      .then((read) => {
        if (current) {
          setRun(read)
        }
      })
      // A run that cannot be read leaves no link back: the address alone does not say what it was.
      .catch(() => undefined)
    return (): void => {
      current = false
    }
  }, [id])
  return run
}

export function SettingsPage() {
  const { overview, setup, version } = useShell()
  const { section } = useParams()
  const [search] = useSearchParams()
  const source = useSourceRun(search.get('run') ?? undefined)
  const [loaded, setLoaded] = useState<{ settings: Settings; skills: Skills } | undefined>()
  const [failed, setFailed] = useState<string | undefined>()
  // Set while an uncertain save could not be followed by a read: the shown values may be stale.
  const stale = useRef<boolean>(false)
  /** Reads the settings; resolves to whether they were read. */
  const load = useCallback(async (): Promise<boolean> => {
    try {
      const [settings, skills] = await Promise.all([api.settings(), api.skills()])
      setLoaded({ settings, skills })
      setFailed(undefined)
      return true
    } catch (e) {
      setFailed(
        e instanceof ApiError && e.status === 409
          ? `The configuration file cannot be read: ${e.errors['request'] ?? 'it is not set up'}. Fix it in .ovenspring/config.toml.`
          : 'The settings could not be read.'
      )
      return false
    }
  }, [])
  useEffect(() => {
    load().catch(() => undefined)
  }, [load])
  const task = section === undefined ? FIRST_TASK : settingsTask(section)
  if (task === undefined) {
    return <Navigate to="/settings" replace />
  }
  if (loaded === undefined) {
    return failed === undefined ? null : <p role="alert">{failed}</p>
  }
  return (
    <SettingsView
      section={task}
      settings={loaded.settings}
      skills={loaded.skills}
      version={version}
      source={source}
      slackApp={{ manifests: setup.slackManifests, check: api.checkSetup }}
      save={async (part, body) => {
        if (stale.current) {
          if (!(await load())) {
            return UNREAD
          }
          stale.current = false
          return UNCERTAIN
        }
        try {
          const settings = await api.saveSettings(part, body)
          setLoaded((l) => (l === undefined ? l : { ...l, settings }))
          overview.refresh()
          return {}
        } catch (e) {
          // A refusal writes nothing; any other failure can come after a write.
          if (e instanceof ApiError && e.status === 400 && Object.keys(e.errors).length > 0) {
            return e.errors
          }
          const read = await load()
          stale.current = !read
          overview.refresh()
          return read ? UNCERTAIN : UNREAD
        }
      }}
    />
  )
}
