import { useState } from 'react'
import { ActionPanel } from '../ActionPanel/ActionPanel.tsx'
import { Button } from '../Button/Button.tsx'
import { controlClass, Field } from '../Field/Field.tsx'
import styles from './CancelPanel.module.css'

interface Props {
  /** The issue canceled, named by the final button. */
  issueKey: string
  /** Where the issue lives, as the owner calls it: "Linear", "GitHub". */
  tracker: string
  /** Asks the factory to cancel the issue, with the owner's reason, which may be empty. */
  onCancel: (words: string) => Promise<void>
}

/**
 * Ends an issue that no longer needs doing, whatever the factory is doing with it: collapsed until
 * asked for, then what it does, the owner's reason, and the button that does it. Closing and
 * opening it again keeps the reason and a request already sent.
 */
export function CancelPanel({ issueKey, tracker, onCancel }: Props) {
  const [words, setWords] = useState('')
  const [state, setState] = useState<'idle' | 'sending' | 'sent' | 'failed'>('idle')
  const cancel = async (): Promise<void> => {
    setState('sending')
    try {
      await onCancel(words.trim())
      setState('sent')
    } catch {
      setState('failed')
    }
  }
  return (
    <ActionPanel
      summary="Cancel this issue…"
      about={`Work stops, the pull request closes and the branch stays. ${tracker} records the cancellation.`}
      status={state === 'sent' ? 'Canceled. The work stops within seconds.' : ''}
      failure={state === 'failed' ? 'Canceling failed. Try again.' : null}
    >
      <Field label={`Reason for ${tracker}`} optional className={styles['why']}>
        {(control) => (
          <textarea
            {...control}
            className={controlClass}
            rows={2}
            value={words}
            onChange={(e) => setWords(e.target.value)}
          />
        )}
      </Field>
      <Button
        variant="danger"
        disabled={state === 'sending' || state === 'sent'}
        onClick={() => {
          cancel().catch(() => undefined)
        }}
      >
        Cancel {issueKey}
      </Button>
    </ActionPanel>
  )
}
