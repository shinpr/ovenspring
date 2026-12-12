// Pace and limits: how much runs at once, and when repeated work brings in the lead or the owner.

import type { Limits, Settings } from '../../api/types.gen.ts'
import { controlClass, Field } from '../../components/Field/Field.tsx'
import { Pair, Part } from '../../components/Part/Part.tsx'
import { count, WHOLE_NUMBER } from '../../lib/count.ts'
import styles from './Settings.module.css'
import { type Reasons, type Save, TaskForm, useTask } from './TaskForm.tsx'

/** The four counts as typed; the optional ones are blank while unset. */
interface PaceDraft {
  issuesAtOnce: string
  reviewRounds: string
  fixCiRounds: string
  escalation: string
}

const KEY: Record<keyof PaceDraft, keyof Limits> = {
  issuesAtOnce: 'issues_at_once',
  reviewRounds: 'review_rounds',
  fixCiRounds: 'fix_ci_rounds',
  escalation: 'escalation',
}

function paceDraft(limits: Limits): PaceDraft {
  const typed = (n: number | null | undefined): string => (n == null ? '' : String(n))
  return {
    issuesAtOnce: String(limits.issues_at_once),
    reviewRounds: typed(limits.review_rounds),
    fixCiRounds: typed(limits.fix_ci_rounds),
    escalation: typed(limits.escalation),
  }
}

const FIELDS: ReadonlyArray<keyof PaceDraft> = [
  'issuesAtOnce',
  'reviewRounds',
  'fixCiRounds',
  'escalation',
]

const samePace = (a: PaceDraft, b: PaceDraft): boolean =>
  FIELDS.every((k) => a[k].trim() === b[k].trim())

const BLANK_OFF = `${WHOLE_NUMBER} Leave it blank to turn it off.`

/** The `limits` save a draft sends, or why a count cannot be sent, by its field. */
function limitsOf(draft: PaceDraft): { body: Limits } | { refused: Reasons } {
  const refused: Record<string, string> = {}
  const counted = (field: keyof PaceDraft, optional: boolean): number | null => {
    const n = count(draft[field], optional)
    if (n === 'invalid' || n === 0 || (n === null && !optional)) {
      refused[`limits.${KEY[field]}`] = optional ? BLANK_OFF : WHOLE_NUMBER
      return null
    }
    return n
  }
  const body = {
    issues_at_once: counted('issuesAtOnce', false) ?? 0,
    review_rounds: counted('reviewRounds', true),
    fix_ci_rounds: counted('fixCiRounds', true),
    escalation: counted('escalation', true),
  }
  return Object.keys(refused).length > 0 ? { refused } : { body }
}

interface Props {
  settings: Settings
  save: Save
  onEdited: (edited: boolean) => void
}

/** Parallel work, round limits and escalation, each with what it does beside it. */
export function PaceTask({ settings, save, onEdited }: Props) {
  const task = useTask({ saved: paceDraft(settings.config.limits), same: samePace, onEdited })
  const { draft, errors } = task
  const number = (field: keyof PaceDraft, label: string, hint: string, blank?: string) => (
    <Field label={label} hint={hint} error={errors[`limits.${KEY[field]}`]}>
      {(control) => (
        <input
          {...control}
          className={`${controlClass} ${styles['number']}`}
          inputMode="numeric"
          placeholder={blank}
          value={draft[field]}
          onChange={(e) => task.change({ ...draft, [field]: e.target.value })}
        />
      )}
    </Field>
  )
  return (
    <TaskForm
      name="Pace and limits"
      edited={task.edited}
      saving={task.saving}
      saveLabel="Save changes"
      cancelLabel="Cancel"
      outcome={task.outcome}
      onSave={() =>
        task.submit(
          async () => {
            const sent = limitsOf(draft)
            return 'body' in sent ? save('limits', sent.body) : sent.refused
          },
          (key) => key.startsWith('limits.')
        )
      }
      onCancel={task.cancel}
    >
      <Part title="Parallel work">
        {number(
          'issuesAtOnce',
          'Issues at once',
          'Other issues wait. The next time the factory starts waiting issues, it uses the new number; work under way goes on and counts toward it. More parallel work uses your agents’ plans faster.'
        )}
      </Part>
      <Part title="Round limits">
        <p className={styles['explain']}>
          The lead steps in when either limit is reached. Blank means no limit (default). Applies
          from the next review or CI fix.
        </p>
        <Pair>
          {number(
            'reviewRounds',
            'Review rounds',
            'Counted for each document, task and finished change.',
            'No limit'
          )}
          {number('fixCiRounds', 'CI fixes', 'Counted for each finished change.', 'No limit')}
        </Pair>
      </Part>
      <Part title="Escalation">
        {number(
          'escalation',
          'Send-backs before the lead asks you',
          'Each document, task and finished change has its own count; corrections you ask for don’t count. At this number the lead asks you before sending the same work back, even when a round limit is reached at the same time. Your answer starts the issue’s counts again. Leave blank for off (default).',
          'Off'
        )}
      </Part>
    </TaskForm>
  )
}
