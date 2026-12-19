import { useEffect } from 'react'
import { Navigate } from 'react-router'
import { ApiError, api } from '../../api/client.ts'
import { usePoll } from '../../api/usePoll.ts'
import { useShell } from '../Shell.tsx'
import { ConnectView } from './ConnectView.tsx'
import { GoalStepView } from './GoalStepView.tsx'
import { RunView } from './RunView.tsx'
import { SetupFrame } from './SetupFrame.tsx'

/** Setup opens on its first step not done, as the server reads it from what is saved. */
export function SetupPage() {
  const { setup, setSetup, overview, version } = useShell()
  switch (setup.step) {
    case 'done':
      return <Navigate to="/" replace />
    case 'connect':
      return (
        <SetupFrame repository={setup.repository} step={1}>
          <ConnectView
            manifests={setup.slackManifests}
            origin={setup.origin}
            version={version}
            onCheck={api.checkSetup}
            onSave={(request) => api.saveSetup(request).then(setSetup)}
          />
        </SetupFrame>
      )
    case 'run':
      return <RunStep />
    case 'goal':
      return (
        <SetupFrame repository={setup.repository} step={3}>
          <GoalStepView
            ways={setup.ways}
            onStart={async (text) => {
              try {
                await api.saveGoal(text)
              } catch (e) {
                return e instanceof ApiError
                  ? (e.errors['text'] ?? 'The goal could not be saved.')
                  : 'The goal could not be saved.'
              }
              setSetup(undefined)
              overview.refresh()
              return undefined
            }}
          />
        </SetupFrame>
      )
  }
}

/** Run the product, asking again while the lead reads and the factory starts the product. */
function RunStep() {
  const { setup, setSetup } = useShell()
  const { data } = usePoll('setup', api.setupState)
  // The run can also be settled in Settings or the configuration file.
  useEffect(() => {
    if (data !== undefined && data.step !== 'run') {
      setSetup(data)
    }
  }, [data, setSetup])
  const current = data ?? setup
  return (
    <SetupFrame repository={current.repository} step={2}>
      {current.run !== null && (
        <RunView
          run={current.run}
          ways={current.ways}
          slackPlace={current.slackPlace}
          onSave={(request) => api.saveRun(request).then(setSetup)}
        />
      )}
    </SetupFrame>
  )
}
