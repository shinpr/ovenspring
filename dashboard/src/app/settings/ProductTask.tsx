// Product and previews: how each issue's copy of the product runs. Changed commands are tried by
// starting one copy before they are saved.

import type { Settings } from '../../api/types.gen.ts'
import { Part } from '../../components/Part/Part.tsx'
import {
  PORT_COUNT,
  RunChoice,
  type RunDraft,
  runDraft,
  runRequest,
  sameCommands,
} from '../../components/RunChoice/RunChoice.tsx'
import { Warning } from '../../components/Warning/Warning.tsx'
import styles from './Settings.module.css'
import { type Save, TaskForm, useTask } from './TaskForm.tsx'

const sameRun = (a: RunDraft, b: RunDraft): boolean =>
  sameCommands(a, b) && a.portCount.trim() === b.portCount.trim()

const FIELDS = ['start', 'check', 'app.nothing_to_run', PORT_COUNT]

interface Props {
  settings: Settings
  save: Save
  onEdited: (edited: boolean) => void
}

export function ProductTask({ settings, save, onEdited }: Props) {
  const app = settings.config.app
  const saved = runDraft(app, app.nothing_to_run === true)
  const task = useTask({
    saved,
    same: sameRun,
    onEdited,
  })
  const { draft, errors } = task
  const commands = draft.runs === 'commands'
  const stopsCopies = !commands && saved.start !== ''
  const checks = commands && !sameCommands(draft, saved)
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
          async () => {
            const sent = runRequest(draft)
            return 'body' in sent ? save('app', sent.body) : { [PORT_COUNT]: sent.refused }
          },
          (key) => FIELDS.includes(key)
        )
      }
      onCancel={task.cancel}
    >
      <Part title="How each issue’s copy runs">
        <p className={styles['explain']}>
          Each issue runs its own copy of the product, for agents to check their changes and for the
          preview you can start before approving a merge. Each issue gets its own ports and data
          folder.
        </p>
        <RunChoice
          draft={draft}
          onChange={task.change}
          startError={errors['start']}
          portCountError={errors[PORT_COUNT]}
          portCountApplies="A changed number applies to issues that start after it is saved."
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
        {commands && (
          <p className={styles['explain']}>
            Changed commands are checked by starting one copy before they are saved. They apply from
            the next start.
          </p>
        )}
        {stopsCopies && (
          <Warning>
            Saving stops running copies of the product across all active issues. This can interrupt
            checks and previews even if the save later fails.
          </Warning>
        )}
      </Part>
    </TaskForm>
  )
}
