// What Connect asks of a connection while it is entered: each field, the check that connects with
// the values once they are complete, and its result. Settings' WaysRow asks for Slack the same way
// when Slack is added with no saved connection.

import { type ReactNode, useCallback, useEffect, useRef, useState } from 'react'
import { ApiError } from '../../api/client.ts'
import type { SetupCheck, SlackManifests, SlackPlace, SlackSetup } from '../../api/types.gen.ts'
import { Button } from '../../components/Button/Button.tsx'
import { RadioGroup } from '../../components/Choices/Choices.tsx'
import { ExternalLink } from '../../components/ExternalLink/ExternalLink.tsx'
import { controlClass, Field, SecretInput } from '../../components/Field/Field.tsx'
import styles from './Setup.module.css'

/** Checks one connection by connecting with its values; a refusal carries the reason under its section. */
export type CheckSetup = (check: SetupCheck) => Promise<string>

export interface Result {
  key: string
  state: 'checking' | 'ok' | 'fail'
  text: string
  /** The field a refusal names, when it names one rather than the whole connection. */
  field?: 'bot_token'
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
      const answer = (result: Omit<Result, 'key'>): void => {
        if (attempts.current[block] === attempt) {
          setResults((r) => ({ ...r, [block]: { key, ...result } }))
        }
      }
      onCheck(check).then(
        (found) => answer({ state: 'ok', text: found }),
        (e: unknown) => {
          const errors = e instanceof ApiError ? e.errors : {}
          const whole = errors[check.section]
          const bot = errors['bot_token']
          answer(
            whole === undefined && bot !== undefined
              ? { state: 'fail', text: bot, field: 'bot_token' }
              : { state: 'fail', text: whole ?? 'The check could not run.' }
          )
        }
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
      if (key === asked.current[block]) {
        continue
      }
      if (key === null) {
        run(block, null)
      } else {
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

/** Slack's place and fields as the owner chooses and types them, before they are trimmed into a request. */
export interface SlackValues {
  place: SlackPlace
  botToken: string
  appToken: string
  channel: string
  owner: string
}
export type SlackField = Exclude<keyof SlackValues, 'place'>

export const NO_SLACK: SlackValues = {
  place: 'channel',
  botToken: '',
  appToken: '',
  channel: '',
  owner: '',
}

/**
 * Slack's fields the place asks for, in the order they are asked for, with what to say when one is
 * empty. A direct message has no channel.
 */
export function slackNeeded(place: SlackPlace): ReadonlyArray<[SlackField, string]> {
  return SLACK_NEEDED.filter(([field]) => field !== 'channel' || place === 'channel')
}

const SLACK_NEEDED: ReadonlyArray<[SlackField, string]> = [
  ['botToken', 'Enter the bot token.'],
  ['appToken', 'Enter the app-level token.'],
  ['channel', 'Enter the channel ID.'],
  ['owner', 'Enter your Slack member ID.'],
]

/** The empty fields the place asks for, by field, with what to say about each. */
export function slackMissing(v: SlackValues): Partial<Record<SlackField, string>> {
  return Object.fromEntries(slackNeeded(v.place).filter(([f]) => v[f].trim() === ''))
}

/** What Slack's values are saved as, trimmed; a direct message sends no channel. */
export function slackOf(v: SlackValues): SlackSetup {
  return {
    botToken: v.botToken.trim(),
    appToken: v.appToken.trim(),
    place: v.place,
    channel: v.place === 'channel' ? v.channel.trim() : null,
    owner: v.owner.trim(),
  }
}

/** Slack's check, or null while a value the place needs is empty. */
export function slackCheck(v: SlackValues): SetupCheck | null {
  return Object.keys(slackMissing(v)).length > 0 ? null : { section: 'slack', ...slackOf(v) }
}

/** How a place is named in a sentence: "a channel", "a direct message". */
const PLACE_AS: Record<SlackPlace, string> = {
  channel: 'a channel',
  'direct-message': 'a direct message',
}

/** Where in Slack the factory talks with the owner; the notes are the owner's own words. */
export function SlackPlaceChoice({
  place,
  onChange,
}: {
  place: SlackPlace
  onChange: (place: SlackPlace) => void
}) {
  return (
    <RadioGroup
      legend="Where in Slack the factory talks with you"
      hint="The Slack app asks only for the permissions this choice needs."
      value={place}
      options={[
        {
          value: 'channel',
          label: <b>In a channel</b>,
          hint: 'Others in the channel can read along.',
        },
        {
          value: 'direct-message',
          label: <b>In a direct message with the app</b>,
          hint: 'Only you and the app see it. The factory talks with one Slack member there.',
        },
      ]}
      onChange={onChange}
    />
  )
}

/** Copies the place's manifest, saying so beside the link once it is copied. */
function CopyManifest({ manifest }: { manifest: string }) {
  const [copied, setCopied] = useState(false)
  return (
    <>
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
    </>
  )
}

function SlackHowTo({ manifests, place }: { manifests: SlackManifests; place: SlackPlace }) {
  return (
    <>
      <p className={styles['small']}>Create the app once:</p>
      <ol className={styles['how']}>
        <li>
          <ExternalLink href="https://api.slack.com/apps?new_app=1">
            Create a Slack app
          </ExternalLink>{' '}
          “From a manifest”, and paste this app's manifest for {PLACE_AS[place]}:{' '}
          <CopyManifest key={place} manifest={manifestOf(manifests, place)} />
        </li>
        <li>
          Install it to your workspace, then copy the <b>Bot User OAuth Token</b> (OAuth &amp;
          Permissions).
        </li>
        <li>
          Under Basic Information → App-Level Tokens, create one with <code>connections:write</code>
          .
        </li>
        {place === 'channel' && <li>Invite the app to the channel the factory will use.</li>}
      </ol>
    </>
  )
}

/** The manifest the owner pastes for the place. */
function manifestOf(manifests: SlackManifests, place: SlackPlace): string {
  return place === 'channel' ? manifests.channel : manifests.directMessage
}

/**
 * What to do in Slack before saving another place: the app's permissions follow its manifest, and
 * Slack keeps those it gave until the app is removed, so the app is installed again.
 */
export function SlackUpdate({
  manifests,
  place,
}: {
  manifests: SlackManifests
  place: SlackPlace
}) {
  return (
    <div className={styles['update']}>
      <p className={styles['small']}>
        <b>Update the Slack app first.</b> It needs the permissions for {PLACE_AS[place]}:
      </p>
      <ol className={styles['how']}>
        <li>
          Copy this app's manifest for {PLACE_AS[place]}:{' '}
          <CopyManifest key={place} manifest={manifestOf(manifests, place)} />
        </li>
        <li>
          In your Slack app's settings, open App Manifest, paste it over the old one and save.
        </li>
        <li>
          Remove the app from your workspace, then install it again. Slack keeps the permissions it
          gave the app until it is removed.
        </li>
        <li>Enter the new bot token below. The app-level token stays the same.</li>
      </ol>
    </div>
  )
}

/** "the channel", "the direct message", as the moving sentence names a place. */
const PLACE_NAMED: Record<SlackPlace, string> = {
  channel: 'the channel',
  'direct-message': 'the direct message',
}

/** What saving another place does to what waits, after the note on when a save applies. */
export function moving(saved: SlackPlace, drafted: SlackPlace): string {
  return saved === drafted
    ? ''
    : ` What waits for you moves to ${PLACE_NAMED[drafted]}, and nothing more is posted in ${PLACE_NAMED[saved]}.`
}

/** The member field's hint in Setup, by the place. */
const OWNER_HINT: Record<SlackPlace, string> = {
  channel:
    'Your profile → ⋯ → Copy member ID (starts with U). Only you can approve in Slack until you add others in Settings.',
  'direct-message':
    'Your profile → ⋯ → Copy member ID (starts with U). The factory talks with you in a direct message with the app.',
}

interface SlackPartProps {
  /** The Slack app manifests, one per place, as the owner pastes them. */
  manifests: SlackManifests
  values: SlackValues
  onChange: (values: SlackValues) => void
  /** Why each field is refused: empty after a submit, or the bot token refused by a save. */
  errors: Partial<Record<SlackField, string>>
  /** Leaving a field checks the values at once. */
  onLeave: () => void
  /** The check's result for the values as they are now. */
  result: Result | undefined
  /** Why a save refused the whole connection, on the result line. */
  refused: string | undefined
  onAgain: () => void
}

/**
 * Where in Slack, then the place's how-to and fields, then the check's result. A check refusing
 * the bot token shows under that field; any other refusal on the result line.
 */
export function SlackPart({
  manifests,
  values,
  onChange,
  errors,
  onLeave,
  result,
  refused,
  onAgain,
}: SlackPartProps) {
  const botRefused = result?.state === 'fail' && result.field === 'bot_token'
  // The check answers the values as they are now, so its refusal outranks an earlier one.
  const shownErrors: Partial<Record<SlackField, string>> = botRefused
    ? { ...errors, botToken: result.text }
    : errors
  const field = (
    name: SlackField,
    f: Pick<FieldProps, 'label' | 'hint' | 'narrow' | 'secret'>
  ): ReactNode => (
    <SetupField
      {...f}
      error={shownErrors[name]}
      value={values[name]}
      onChange={(value) => onChange({ ...values, [name]: value })}
      onBlur={onLeave}
    />
  )
  return (
    <>
      <SlackPlaceChoice place={values.place} onChange={(place) => onChange({ ...values, place })} />
      <SlackHowTo manifests={manifests} place={values.place} />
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
      {values.place === 'channel' &&
        field('channel', {
          label: 'Channel ID',
          hint: 'Channel details, at the bottom (starts with C).',
          narrow: true,
        })}
      {field('owner', {
        label: 'Your Slack member ID',
        hint: OWNER_HINT[values.place],
        narrow: true,
      })}
      <ResultLine result={botRefused ? undefined : result} refused={refused} onAgain={onAgain} />
    </>
  )
}
