import type { Settings } from '../../api/types.gen.ts'
import {
  AgentsSettings,
  accessDraft,
  accessSection,
  sameAccess,
} from '../../components/AgentsSettings/AgentsSettings.tsx'
import { type Save, TaskForm, useTask } from './TaskForm.tsx'

/** Keys of the fields this task shows a refusal at. */
const FIELDS = ['agents.permissions', 'agents.mcp', 'guard.deny']

interface Props {
  settings: Settings
  save: Save
  /** Told whether the draft differs from the saved values, so leaving can say it was discarded. */
  onEdited: (edited: boolean) => void
}

/** Access for all roles: saved or canceled on its own, whatever the roles' drafts hold. */
export function AccessTask({ settings, save, onEdited }: Props) {
  const task = useTask({
    saved: accessDraft(settings.config.agents, settings.config.guard.deny),
    same: sameAccess,
    onEdited,
  })
  return (
    <TaskForm
      name="Access for all roles"
      edited={task.edited}
      saving={task.saving}
      saveLabel="Save changes"
      cancelLabel="Cancel"
      outcome={task.outcome}
      onSave={() =>
        task.submit(
          () => save('access', accessSection(task.draft)),
          (key) => FIELDS.includes(key)
        )
      }
      onCancel={task.cancel}
    >
      <AgentsSettings
        draft={task.draft}
        available={settings.mcp}
        alwaysDenied={settings.alwaysDenied}
        errors={task.errors}
        onChange={task.change}
      />
    </TaskForm>
  )
}
