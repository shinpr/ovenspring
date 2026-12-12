import { type ReactNode, useEffect, useRef, useState } from 'react'
import type { SettingsBodies } from '../../api/client.ts'
import type { SettingsSection, SlackManifests } from '../../api/types.gen.ts'
import { Button } from '../../components/Button/Button.tsx'
import type { CheckSetup } from '../setup/SlackPart.tsx'
import styles from './TaskForm.module.css'

/** Why a save was refused, by the server's field key, or by section or `request`. */
export type Reasons = Readonly<Partial<Record<string, string>>>

/**
 * Saves one section; resolves to why it was refused, empty when it was saved. `uncertain` names a
 * save whose outcome is not known, after which the saved settings were read again.
 */
export type Save = <S extends SettingsSection>(
  section: S,
  body: SettingsBodies[S]
) => Promise<Reasons>

/** What adding Slack with no saved connection asks for, as Setup's Connect does. */
export interface SlackApp {
  /** The Slack app manifests, one per place, as the owner pastes them. */
  manifests: SlackManifests
  check: CheckSetup
}

/** What the last save or cancel of a task came to, said beside its actions. */
export interface Outcome {
  text: string
  failed: boolean
  /** False when something else takes the focus instead of the outcome. */
  focus: boolean
  /** The first refused field of the form takes the focus. */
  field?: true
}

/** A settings task's draft, as its form edits, saves and cancels it. */
export interface Task<D> {
  /** The draft, or the saved values while there is none. */
  draft: D
  /** Whether the draft saves something other than what is saved. */
  edited: boolean
  errors: Reasons
  outcome: Outcome | undefined
  saving: boolean
  change: (draft: D) => void
  cancel: () => void
  /**
   * Sends what `send` builds, or refuses what it finds wrong first. A refusal whose key `owns`
   * matches is shown at its field, which takes the focus; any other is said beside the actions.
   */
  submit: (send: () => Promise<Reasons>, owns: (key: string) => boolean, done?: string) => void
}

interface TaskOptions<D> {
  saved: D
  /** Whether two drafts save the same. */
  same: (a: D, b: D) => boolean
  /** Told whether the draft differs from the saved values, so leaving can say it was discarded. */
  onEdited: (edited: boolean) => void
}

export function useTask<D>({ saved, same, onEdited }: TaskOptions<D>): Task<D> {
  // Undefined while the saved values are shown as they are.
  const [draft, setDraft] = useState<D | undefined>()
  const [errors, setErrors] = useState<Reasons>({})
  const [outcome, setOutcome] = useState<Outcome | undefined>()
  const [saving, setSaving] = useState(false)
  const shown = draft ?? saved
  const edited = draft !== undefined && !same(draft, saved)
  useEffect(() => onEdited(edited), [edited, onEdited])
  const run = async (
    send: () => Promise<Reasons>,
    owns: (key: string) => boolean,
    done: string
  ): Promise<void> => {
    setSaving(true)
    setOutcome(undefined)
    try {
      const reasons = await send()
      const keys = Object.keys(reasons)
      if (keys.length === 0) {
        setDraft(undefined)
        setErrors({})
        setOutcome({ text: done, failed: false, focus: true })
        return
      }
      setErrors(reasons)
      const uncertain = reasons['uncertain']
      if (uncertain !== undefined) {
        setOutcome({ text: uncertain, failed: true, focus: true })
        return
      }
      const atField = keys.some(owns)
      const elsewhere = keys.filter((key) => !owns(key)).map((key) => reasons[key])
      setOutcome({
        text: [
          'Nothing was saved.',
          ...(atField ? ['Correct the marked field and try again.'] : []),
          ...elsewhere,
        ].join(' '),
        failed: true,
        focus: !atField,
        ...(atField ? { field: true } : {}),
      })
    } finally {
      setSaving(false)
    }
  }
  return {
    draft: shown,
    edited,
    errors,
    outcome,
    saving,
    change: (next) => {
      setDraft(next)
      setOutcome(undefined)
    },
    cancel: () => {
      setDraft(undefined)
      setErrors({})
      setOutcome({ text: 'Changes discarded.', failed: false, focus: true })
    },
    submit: (send, owns, done = 'Saved.') => {
      run(send, owns, done).catch(() => undefined)
    },
  }
}

/** What the status line says while no outcome is shown. */
function progress(saving: boolean, edited: boolean, savingLabel: string): string {
  if (saving) {
    return savingLabel
  }
  return edited ? 'Unsaved changes' : ''
}

/** A refused control, or the refusal of a part with no control of its own, such as a failed start. */
const REFUSED = '[aria-invalid="true"], [data-refused]'

interface Props {
  /** The form's accessible name. */
  name: string
  /** Whether the draft differs from the saved values. */
  edited: boolean
  saving: boolean
  saveLabel: string
  /** What the save button says while the save is under way. */
  savingLabel?: string
  cancelLabel: string
  outcome: Outcome | undefined
  onSave: () => void
  onCancel: () => void
  children: ReactNode
}

/**
 * A settings task's form: its controls, then actions that stay in view while there are unsaved
 * changes. Save and Cancel act on this task alone; the controls take no edit while a save is under
 * way, so what is saved is what was sent. The outcome, or the first refused field, takes the focus
 * once it is said.
 */
export function TaskForm({
  name,
  edited,
  saving,
  saveLabel,
  savingLabel = 'Saving…',
  cancelLabel,
  outcome,
  onSave,
  onCancel,
  children,
}: Props) {
  const form = useRef<HTMLFormElement>(null)
  const said = useRef<HTMLParagraphElement>(null)
  useEffect(() => {
    if (outcome?.field === true) {
      const refused = form.current?.querySelector<HTMLElement>(REFUSED)
      refused?.focus({ preventScroll: true })
      refused?.scrollIntoView({ block: 'nearest' })
    } else if (outcome?.focus === true) {
      said.current?.focus({ preventScroll: true })
    }
  }, [outcome])
  const sticky = edited || outcome !== undefined
  return (
    <form
      ref={form}
      className={styles['form']}
      aria-label={name}
      noValidate
      onSubmit={(e) => {
        e.preventDefault()
        onSave()
      }}
    >
      <fieldset className={styles['controls']} disabled={saving}>
        {children}
      </fieldset>
      <div className={`${styles['commit']} ${sticky ? styles['sticky'] : ''}`}>
        <Button variant="primary" type="submit" disabled={!edited || saving}>
          {saving ? savingLabel : saveLabel}
        </Button>
        <Button onClick={onCancel} disabled={!edited || saving}>
          {cancelLabel}
        </Button>
        {outcome?.failed === true ? (
          <p ref={said} className={styles['failed']} role="alert" tabIndex={-1}>
            {outcome.text}
          </p>
        ) : (
          <p ref={said} className={styles['status']} role="status" tabIndex={-1}>
            {outcome?.text ?? progress(saving, edited, savingLabel)}
          </p>
        )}
      </div>
    </form>
  )
}
