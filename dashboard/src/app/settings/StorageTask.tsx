// Agreements and knowledge: where what the factory learns is kept. The repository's folders are
// kept in the draft while hidden, so returning to the repository shows them as they were.

import type { Settings, StorageSection } from '../../api/types.gen.ts'
import { RadioGroup } from '../../components/Choices/Choices.tsx'
import { Field, monoControlClass } from '../../components/Field/Field.tsx'
import { Pair, Part } from '../../components/Part/Part.tsx'
import styles from './Settings.module.css'
import { type Save, TaskForm, useTask } from './TaskForm.tsx'

type Kept = 'repository' | 'machine'

interface StorageDraft {
  kept: Kept
  agreements: string
  knowledge: string
}

/** The `storage` save a draft sends: the folders only with the repository chosen. */
function storageSection(draft: StorageDraft): StorageSection {
  return draft.kept === 'repository'
    ? {
        agreementsInRepository: true,
        agreementsPath: draft.agreements.trim(),
        knowledgePath: draft.knowledge.trim(),
      }
    : { agreementsInRepository: false }
}

const sameStorage = (a: StorageDraft, b: StorageDraft): boolean =>
  JSON.stringify(storageSection(a)) === JSON.stringify(storageSection(b))

const FOLDERS = [
  ['agreements', 'Working agreements folder', 'How the factory works.', 'agreements.path'],
  ['knowledge', 'Knowledge folder', 'What the factory learns about the product.', 'knowledge.path'],
] as const

interface Props {
  settings: Settings
  save: Save
  onEdited: (edited: boolean) => void
}

export function StorageTask({ settings, save, onEdited }: Props) {
  const config = settings.config
  const task = useTask<StorageDraft>({
    saved: {
      kept: config.agreements.in_repository ? 'repository' : 'machine',
      agreements: config.agreements.path,
      knowledge: config.knowledge.path,
    },
    same: sameStorage,
    onEdited,
  })
  const { draft, errors } = task
  return (
    <TaskForm
      name="Agreements and knowledge"
      edited={task.edited}
      saving={task.saving}
      saveLabel="Save changes"
      cancelLabel="Cancel"
      outcome={task.outcome}
      onSave={() =>
        task.submit(
          () => save('storage', storageSection(draft)),
          (key) => FOLDERS.some(([, , , field]) => field === key)
        )
      }
      onCancel={task.cancel}
    >
      <Part title="Where to keep what the factory learns">
        <RadioGroup
          legend="Where to keep what the factory learns"
          legendHidden
          value={draft.kept}
          options={[
            {
              value: 'repository',
              label: 'In the repository (default)',
              hint: 'Review changes in a pull request when you close a sprint.',
            },
            {
              value: 'machine',
              label: 'Only on this machine',
              hint: 'The factory picks a local folder. Changes stay on this machine.',
            },
          ]}
          onChange={(kept) => task.change({ ...draft, kept })}
        />
        <p className={styles['explain']}>Switching leaves existing files where they are.</p>
        {draft.kept === 'repository' && (
          <>
            <Pair>
              {FOLDERS.map(([part, label, hint, field]) => (
                <Field key={part} label={label} hint={hint} error={errors[field]}>
                  {(control) => (
                    <input
                      {...control}
                      className={monoControlClass}
                      spellCheck={false}
                      value={draft[part]}
                      onChange={(e) => task.change({ ...draft, [part]: e.target.value })}
                    />
                  )}
                </Field>
              ))}
            </Pair>
            <p className={styles['explain']}>Choose folders tracked by Git.</p>
          </>
        )}
      </Part>
    </TaskForm>
  )
}
