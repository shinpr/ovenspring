// Product and previews: how each issue's copy of the product runs. Changed commands are tried by
// starting one copy before they are saved.

import type { Settings } from '../../api/types.gen.ts'
import { Part } from '../../components/Part/Part.tsx'
import {
  RunChoice,
  type RunDraft,
  runDraft,
  runRequest,
} from '../../components/RunChoice/RunChoice.tsx'
import styles from './Settings.module.css'
import { type Save, TaskForm, useTask } from './TaskForm.tsx'

const sameRun = (a: RunDraft, b: RunDraft): boolean =>
  JSON.stringify(runRequest(a)) === JSON.stringify(runRequest(b))

const FIELDS = ['start', 'check', 'app.nothing_to_run']

interface Props {
  settings: Settings
  save: Save
  onEdited: (edited: boolean) => void
}

export function ProductTask({ settings, save, onEdited }: Props) {
  const app = settings.config.app
  const task = useTask({
    saved: runDraft(app, app.nothing_to_run === true),
    same: sameRun,
    onEdited,
  })
  const { draft, errors } = task
  const checks = draft.runs === 'commands'
  const printed = errors['check']
  return (
    <TaskForm
      name="Product and previews"
      edited={task.edited}
      saving={task.saving}
      saveLabel={checks ? 'Check and save' : 'Save changes'}
      savingLabel={checks ? 'Checking…' : 'Saving…'}
      cancelLabel="Cancel"
      outcome={task.outcome}
      onSave={() =>
        task.submit(
          () => save('app', runRequest(draft)),
          (key) => FIELDS.includes(key)
        )
      }
      onCancel={task.cancel}
    >
      <Part title="How each issue’s copy runs">
        <p className={styles['explain']}>
          Each issue runs its own copy of the product, for agents to check their changes and for the
          preview you can start before approving a merge. Each copy gets its own port (
          <code>$PORT</code>) and data folder.
        </p>
        <RunChoice
          draft={draft}
          onChange={task.change}
          startError={errors['start']}
          status={
            printed === undefined ? undefined : (
              <>
                <p className={styles['refused']} data-refused tabIndex={-1}>
                  Did not start. The saved commands are unchanged. What it printed last:
                </p>
                <pre className={styles['out']}>{printed}</pre>
              </>
            )
          }
        />
        {checks && (
          <p className={styles['explain']}>
            Saving starts one copy to check changed commands. They apply from the next start.
          </p>
        )}
      </Part>
    </TaskForm>
  )
}
