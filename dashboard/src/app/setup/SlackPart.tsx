// What Connect asks of a connection while it is entered: each field, the check that connects with
// the values once they are complete, and its result. Settings' WaysRow asks for Slack the same way
// when Slack is added with no saved connection.

import { type ReactNode, useCallback, useEffect, useRef, useState } from 'react'
import { ApiError } from '../../api/client.ts'
import type { SetupCheck, SlackSetup } from '../../api/types.gen.ts'
import { Button } from '../../components/Button/Button.tsx'
import { ExternalLink } from '../../components/ExternalLink/ExternalLink.tsx'
import { controlClass, Field, SecretInput } from '../../components/Field/Field.tsx'
import styles from './Setup.module.css'

/** Checks one connection by connecting with its values; a refusal carries the reason under its section. */
export type CheckSetup = (check: SetupCheck) => Promise<string>

export interface Result {
  key: string
  state: 'checking' | 'ok' | 'fail'
  text: string
}

/** How long typing pauses before a complete connection is checked. */
const SETTLE_MS = 700

const keyOf = (check: SetupCheck | null): string | null =>
  check === null ? null : JSON.stringify(check)

/**
 * Each connection's check, given what it would send, or null while a value it needs is empty or it
 * is not asked for: run after typing pauses, at once on leaving a field, or when asked again. Only
 * the newest check of a connection counts.
 */
export function useChecks(
  checks: Readonly<Record<string, SetupCheck | null>>,
  onCheck: CheckSetup
) {
  const [results, setResults] = useState<Readonly<Record<string, Result | undefined>>>({})
  const asked = useRef<Record<string, string | null>>({})
  // Each run of a check, so only the newest answers even when an earlier one had the same values.
  const attempts = useRef<Record<string, number>>({})
  const timers = useRef<Record<string, number>>({})
  const latest = useRef(checks)
  latest.current = checks

  const run = useCallback(
    (block: string, check: SetupCheck | null): void => {
      window.clearTimeout(timers.current[block])
      const key = keyOf(check)
      asked.current[block] = key
      const attempt = (attempts.current[block] ?? 0) + 1
      attempts.current[block] = attempt
      if (check === null || key === null) {
        setResults((r) => ({ ...r, [block]: undefined }))
        return
      }
      setResults((r) => ({ ...r, [block]: { key, state: 'checking', text: '' } }))
      const answer = (state: Result['state'], text: string): void => {
        if (attempts.current[block] === attempt) {
          setResults((r) => ({ ...r, [block]: { key, state, text } }))
        }
      }
      onCheck(check).then(
        (found) => answer('ok', found),
        (e: unknown) =>
          answer(
            'fail',
            (e instanceof ApiError ? e.errors[check.section] : undefined) ??
              'The check could not run.'
          )
      )
    },
    [onCheck]
  )

  // A connection complete when the page opens is checked at once; one whose values change is
  // checked once typing pauses; the others keep their result.
  const opened = useRef<boolean>(true)
  const keys = JSON.stringify(Object.entries(checks).map(([b, check]) => [b, keyOf(check)]))
  useEffect(() => {
    const now: Array<[string, string | null]> = JSON.parse(keys)
    const wait = opened.current ? 0 : SETTLE_MS
    opened.current = false
    for (const [block, key] of now) {
      if (key !== asked.current[block]) {
        timers.current[block] = window.setTimeout(
          () => run(block, latest.current[block] ?? null),
          wait
        )
      }
    }
    return (): void => {
      for (const [block] of now) {
        window.clearTimeout(timers.current[block])
      }
    }
  }, [keys, run])

  /** The result about the values as they are now; none while they are being typed. */
  const checkOf = (block: string): SetupCheck | null => checks[block] ?? null
  const current = (block: string): Result | undefined => {
    const r = results[block]
    return r !== undefined && r.key === keyOf(checkOf(block)) ? r : undefined
  }
  /** Checks at once when the values changed since the last check. */
  const settle = (block: string): void => {
    if (keyOf(checkOf(block)) !== asked.current[block]) {
      run(block, checkOf(block))
    }
  }
  return { current, settle, again: (block: string): void => run(block, checkOf(block)) }
}

interface FieldProps {
  label: string
  hint: ReactNode
  /** Why it is needed, once a submit found it empty. */
  error: string | undefined
  value: string
  onChange: (value: string) => void
  onBlur: () => void
  narrow?: boolean
  secret?: boolean
  optional?: boolean
}

export function SetupField({
  label,
  optional = false,
  hint,
  error,
  value,
  onChange,
  onBlur,
  narrow = false,
  secret = false,
}: FieldProps) {
  return (
    <Field label={label} optional={optional} hint={hint} error={error}>
      {(control) =>
        secret ? (
          <SecretInput
            name={label}
            value={value}
            onChange={onChange}
            onBlur={onBlur}
            control={control}
          />
        ) : (
          <input
            {...control}
            className={narrow ? `${controlClass} ${styles['narrow']}` : controlClass}
            spellCheck={false}
            value={value}
            onChange={(e) => onChange(e.target.value)}
            onBlur={onBlur}
          />
        )
      }
    </Field>
  )
}

function CheckResult({
  result,
  refused,
  onAgain,
}: {
  result: Result | undefined
  refused: string | undefined
  onAgain: () => void
}) {
  if (result?.state === 'checking') {
    return (
      <p className={styles['small']}>
        <span className={styles['accent']} aria-hidden="true">
          ●
        </span>{' '}
        Checking…
      </p>
    )
  }
  const fail = refused ?? (result?.state === 'fail' ? result.text : undefined)
  if (fail !== undefined) {
    return (
      <p className={styles['small']}>
        <span className={styles['fail']} aria-hidden="true">
          ✗
        </span>{' '}
        {fail}{' '}
        <Button variant="link" onClick={onAgain}>
          Check again
        </Button>
      </p>
    )
  }
  return result === undefined ? null : (
    <p className={styles['small']}>
      <span className={styles['ok']} aria-hidden="true">
        ✓
      </span>{' '}
      {result.text}
    </p>
  )
}

/** A check's result, on a line kept even while there is none, so a check starting moves nothing below. */
export function ResultLine(props: {
  result: Result | undefined
  refused: string | undefined
  onAgain: () => void
}) {
  return (
    <div className={styles['status']} aria-live="polite">
      <CheckResult {...props} />
    </div>
  )
}

export type SlackValues = SlackSetup
export type SlackField = keyof SlackValues

export const NO_SLACK: SlackValues = { botToken: '', appToken: '', channel: '', owner: '' }

/** Slack's fields in the order they are asked for, with what to say when one is empty. */
export const SLACK_NEEDED: ReadonlyArray<[SlackField, string]> = [
  ['botToken', 'Enter the bot token.'],
  ['appToken', 'Enter the app-level token.'],
  ['channel', 'Enter the channel ID.'],
  ['owner', 'Enter your Slack member ID.'],
]

/** What Slack's values are saved as, trimmed. */
export function slackOf(v: SlackValues): SlackSetup {
  return {
    botToken: v.botToken.trim(),
    appToken: v.appToken.trim(),
    channel: v.channel.trim(),
    owner: v.owner.trim(),
  }
}

/** Slack's check, or null while a value it needs is empty. */
export function slackCheck(v: SlackValues): SetupCheck | null {
  return SLACK_NEEDED.some(([f]) => v[f].trim() === '') ? null : { section: 'slack', ...slackOf(v) }
}

function SlackHowTo({ manifest }: { manifest: string }) {
  const [copied, setCopied] = useState(false)
  return (
    <>
      <p className={styles['small']}>Create the app once:</p>
      <ol className={styles['how']}>
        <li>
          <ExternalLink href="https://api.slack.com/apps?new_app=1">
            Create a Slack app
          </ExternalLink>{' '}
          “From a manifest”, and paste this app's manifest:{' '}
          <Button
            variant="link"
            onClick={() => {
              navigator.clipboard.writeText(manifest).then(
                () => setCopied(true),
                () => undefined
              )
            }}
          >
            copy the manifest
          </Button>
          <span aria-live="polite">{copied ? ' Copied.' : ''}</span>
        </li>
        <li>
          Install it to your workspace, then copy the <b>Bot User OAuth Token</b> (OAuth &amp;
          Permissions).
        </li>
        <li>
          Under Basic Information → App-Level Tokens, create one with <code>connections:write</code>
          .
        </li>
        <li>Invite the app to the channel the factory will use.</li>
      </ol>
    </>
  )
}

interface SlackPartProps {
  /** The Slack app manifest, as the owner pastes it. */
  manifest: string
  values: SlackValues
  onChange: (field: SlackField, value: string) => void
  errors: Partial<Record<SlackField, string>>
  /** Leaving a field checks the values at once. */
  onLeave: () => void
  /** The check's result line. */
  result: ReactNode
}

/** Slack's how-to and its four fields, then its check's result. */
export function SlackPart({ manifest, values, onChange, errors, onLeave, result }: SlackPartProps) {
  const field = (
    name: SlackField,
    f: Pick<FieldProps, 'label' | 'hint' | 'narrow' | 'secret'>
  ): ReactNode => (
    <SetupField
      {...f}
      error={errors[name]}
      value={values[name]}
      onChange={(value) => onChange(name, value)}
      onBlur={onLeave}
    />
  )
  return (
    <>
      <SlackHowTo manifest={manifest} />
      {field('botToken', {
        label: 'Bot token',
        hint: (
          <>
            Starts with <code>xoxb-</code>.
          </>
        ),
        secret: true,
      })}
      {field('appToken', {
        label: 'App-level token',
        hint: (
          <>
            Starts with <code>xapp-</code>.
          </>
        ),
        secret: true,
      })}
      {field('channel', {
        label: 'Channel ID',
        hint: 'Channel details, at the bottom (starts with C).',
        narrow: true,
      })}
      {field('owner', {
        label: 'Your Slack member ID',
        hint: 'Your profile → ⋯ → Copy member ID (starts with U). Only you can approve in Slack until you add others in Settings.',
        narrow: true,
      })}
      {result}
    </>
  )
}
