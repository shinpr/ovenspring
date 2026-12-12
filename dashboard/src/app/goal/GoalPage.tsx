import { useLocation, useNavigate } from 'react-router'
import { ApiError, api } from '../../api/client.ts'
import { Contact } from '../../components/Contact/Contact.tsx'
import { goalOrigin } from '../../lib/origin.ts'
import { useShell } from '../Shell.tsx'
import { GoalView } from './GoalView.tsx'

export function GoalPage() {
  const { overview } = useShell()
  const navigate = useNavigate()
  const { state } = useLocation()
  if (overview.data === undefined) {
    return <Contact what="The goal" answeredAt={undefined} failed={overview.failed} />
  }
  // The editor gives way to the page it was opened from, so Back leads to the page before that.
  const back = (): Promise<void> | void => navigate(goalOrigin(state), { replace: true })
  return (
    <GoalView
      goal={overview.data.goal}
      onCancel={() => {
        Promise.resolve(back()).catch(() => undefined)
      }}
      onSave={async (text) => {
        try {
          await api.saveGoal(text)
          overview.refresh()
          await back()
          return undefined
        } catch (e) {
          return e instanceof ApiError && e.errors['text'] !== undefined
            ? e.errors['text']
            : 'The goal could not be saved. Try again.'
        }
      }}
    />
  )
}
