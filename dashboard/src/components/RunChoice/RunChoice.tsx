import type { ReactNode } from 'react'
import type { AppConfig, RunRequest } from '../../api/types.gen.ts'
import { count } from '../../lib/count.ts'
import { RadioGroup } from '../Choices/Choices.tsx'
import { controlClass, Field, LineInput } from '../Field/Field.tsx'
import styles from './RunChoice.module.css'

export interface RunDraft {
  runs: 'commands' | 'nothing'
  setup: string
  start: string
  ready: string
  /** As typed; it is kept whichever way the product runs. */
  portCount: string
}

/** The key a refused port count is reported under, here and by the server. */
export const PORT_COUNT = 'app.port_count'

/** The draft for what `[app]` holds, or for commands found elsewhere. */
export function runDraft(
  app: Partial<Pick<AppConfig, 'setup' | 'start' | 'ready' | 'port_count'>>,
  nothing: boolean
): RunDraft {
  return {
    runs: nothing ? 'nothing' : 'commands',
    setup: app.setup ?? '',
    start: app.start ?? '',
    ready: app.ready ?? '',
    portCount: String(app.port_count ?? 1),
  }
}

/** The save a draft sends, or why its port count cannot be sent. */
export function runRequest(draft: RunDraft): { body: RunRequest } | { refused: string } {
  const ports = count(draft.portCount, false)
  if (typeof ports !== 'number' || ports === 0) {
    return { refused: 'Enter a whole number, 1 or more.' }
  }
  if (draft.runs === 'nothing') {
    return { body: { runs: 'nothing', port_count: ports } }
  }
  const entered = (v: string): string | null => (v.trim() === '' ? null : v.trim())
  return {
    body: {
      runs: 'commands',
      setup: entered(draft.setup),
      start: draft.start.trim(),
      ready: entered(draft.ready),
      port_count: ports,
    },
  }
}

/** Whether both drafts run the product the same way, whatever their port counts. */
export function sameCommands(a: RunDraft, b: RunDraft): boolean {
  return (
    a.runs === b.runs &&
    (a.runs === 'nothing' || FIELDS.every(({ key }) => a[key].trim() === b[key].trim()))
  )
}

const FIELDS = [
  {
    key: 'setup',
    label: 'Prepare',
    optional: true,
    hint: 'Runs before each start of a copy, such as installing its dependencies.',
  },
  {
    key: 'start',
    label: 'Start',
    hint: (
      <>
        Starts the product on <code>$PORT</code>.
      </>
    ),
  },
  {
    key: 'ready',
    label: 'Ready when this answers',
    hint: (
      <>
        A URL that answers once the product is up, with the port as <code>$PORT</code>.
      </>
    ),
  },
] as const

interface Props {
  draft: RunDraft
  onChange: (draft: RunDraft) => void
  startError?: string | undefined
  /** What is known of the commands: whether they started, and how they failed. */
  status?: ReactNode
  /** Why there is nothing to run, as the lead read it. */
  nothingReason?: string | undefined
  portCountError?: string | undefined
  /** When a changed port count applies, where issues may have started already. */
  portCountApplies?: string
}

/**
 * Commands that start the product for each issue, or that there is nothing to run; and, either way,
 * how many ports each issue gets.
 */
export function RunChoice({
  draft,
  onChange,
  startError,
  status,
  nothingReason,
  portCountError,
  portCountApplies,
}: Props) {
  const set = (part: Partial<RunDraft>): void => onChange({ ...draft, ...part })
  return (
    <div className={styles['choice']}>
      <RadioGroup
        legend="How the product runs"
        legendHidden
        value={draft.runs}
        onChange={(runs) => set({ runs })}
        options={[
          {
            value: 'commands',
            label: <b>It runs with these commands</b>,
            more: (
              <>
                {status !== undefined && <div aria-live="polite">{status}</div>}
                {FIELDS.map((f) => (
                  <Field
                    key={f.key}
                    label={f.label}
                    optional={'optional' in f}
                    hint={f.hint}
                    error={f.key === 'start' ? startError : undefined}
                  >
                    {(control) =>
                      f.key === 'ready' ? (
                        <input
                          {...control}
                          className={controlClass}
                          spellCheck={false}
                          value={draft.ready}
                          onChange={(e) => set({ ready: e.target.value })}
                        />
                      ) : (
                        // A command's last arguments stay in view however long it is.
                        <LineInput
                          {...control}
                          className={controlClass}
                          spellCheck={false}
                          value={draft[f.key]}
                          onChange={(command) => set({ [f.key]: command })}
                        />
                      )
                    }
                  </Field>
                ))}
              </>
            ),
          },
          {
            value: 'nothing',
            label: <b>There is nothing to run</b>,
            hint: (
              <>
                {nothingReason !== undefined && (
                  <>
                    The lead's reading: <q>{nothingReason}</q>{' '}
                  </>
                )}
                Agents check their changes with the tests only, and Slack offers no preview.
              </>
            ),
          },
        ]}
      />
      <Field
        label="Ports per issue"
        hint={
          <>
            One for each server that the product and its tests run at the same time. Commands and
            tests get them all in <code>$OVENSPRING_PORTS</code>, separated by commas;{' '}
            <code>$PORT</code> is the first.
            {portCountApplies !== undefined && ` ${portCountApplies}`}
          </>
        }
        error={portCountError}
      >
        {(control) => (
          <input
            {...control}
            className={`${controlClass} ${styles['number']}`}
            inputMode="numeric"
            value={draft.portCount}
            onChange={(e) => set({ portCount: e.target.value })}
          />
        )}
      </Field>
    </div>
  )
}
