import { type ReactNode, useEffect, useRef, useState } from 'react'
import { ApiError } from '../../api/client.ts'
import type { Cli, SetupCheck, SetupRequest, SlackManifests, Way } from '../../api/types.gen.ts'
import { Button } from '../../components/Button/Button.tsx'
import { RadioGroup } from '../../components/Choices/Choices.tsx'
import { controlClass, Field } from '../../components/Field/Field.tsx'
import { Warning } from '../../components/Warning/Warning.tsx'
import { NONE_CHOSEN, WaysChoice } from '../../components/WaysChoice/WaysChoice.tsx'
import { count, WHOLE_NUMBER } from '../../lib/count.ts'
import { AGY_LOADS, CLI, SUB_ISSUE_DEPTH_HINT } from '../../lib/vocabulary.ts'
import { MERGERS } from '../merging.ts'
import styles from './Setup.module.css'
import {
  type CheckSetup,
  NO_SLACK,
  type Result,
  ResultLine,
  SetupField,
  type SlackField,
  SlackPart,
  type SlackValues,
  slackCheck,
  slackMissing,
  slackNeeded,
  slackOf,
  useChecks,
} from './SlackPart.tsx'

interface Props {
  /** The Slack app manifests, one per place, as the owner pastes them. */
  manifests: SlackManifests
  /** This folder's `origin` on GitHub, as `owner/name`. */
  origin: string | null
  /** Checks one block by connecting with its values; a refusal carries the reason under the block's name. */
  onCheck: CheckSetup
  /** Saves the connections and the agent; a refusal carries the reasons by block or field. */
  onSave: (request: SetupRequest) => Promise<void>
  /** The version that runs, for the guide's link; undefined while it is unknown. */
  version: string | undefined
}

interface Values {
  baseBranch: string
  mergeBy: 'factory' | 'owner'
  githubToken: string
  tracker: 'github' | 'linear'
  team: string
  apiKey: string
  depth: string
  ways: Way[]
  slack: SlackValues
  cli: Cli | undefined
}

const START: Values = {
  baseBranch: 'main',
  mergeBy: 'factory',
  githubToken: '',
  tracker: 'github',
  team: '',
  apiKey: '',
  depth: '1',
  ways: [],
  slack: NO_SLACK,
  cli: undefined,
}

type Block = 'github' | 'tracker' | 'slack'
type Text = 'baseBranch' | 'team' | 'apiKey'

const BLOCKS: Record<Block, string> = { github: 'GitHub', tracker: 'Issues', slack: 'Slack' }
const BLOCK_LIST: readonly Block[] = ['github', 'tracker', 'slack']
const CLIS = ['claude', 'codex', 'opencode', 'agy'] as const

/**
 * The fields a block needs before it can be checked: each one's name, its value, and what to say
 * when it is empty.
 */
function needed(block: Block, v: Values): Array<[string, string, string]> {
  switch (block) {
    case 'github':
      return [['baseBranch', v.baseBranch, 'Enter the base branch.']]
    case 'tracker':
      return v.tracker === 'linear'
        ? [
            ['team', v.team, 'Enter the Linear team key.'],
            ['apiKey', v.apiKey, 'Enter the Linear API key.'],
          ]
        : []
    case 'slack':
      return v.ways.includes('slack')
        ? slackNeeded(v.slack.place).map(([field, why]) => [field, v.slack[field], why])
        : []
  }
}

const entered = (v: string): string | null => (v.trim() === '' ? null : v.trim())

function trackerOf(v: Values): SetupRequest['tracker'] {
  return v.tracker === 'linear'
    ? { kind: 'linear', team: v.team.trim(), apiKey: v.apiKey.trim() }
    : { kind: 'github' }
}

/** A block's check, or null while a value it needs is empty, or Slack is not chosen. */
function checkOf(block: Block, v: Values): SetupCheck | null {
  if (needed(block, v).some(([, value]) => value.trim() === '')) {
    return null
  }
  switch (block) {
    case 'github':
      return { section: 'github', token: entered(v.githubToken), baseBranch: v.baseBranch.trim() }
    case 'tracker':
      return { section: 'tracker', tracker: trackerOf(v), githubToken: entered(v.githubToken) }
    case 'slack':
      return v.ways.includes('slack') ? slackCheck(v.slack) : null
  }
}

interface Blocker {
  why: string
  /** Its check is still to answer; Continue waits for it. */
  pending: boolean
}

/** What keeps a block from passing, for the list above Continue. */
function blocking(
  block: Block,
  v: Values,
  result: Result | undefined,
  refused: string | undefined
): Blocker[] {
  const empty = needed(block, v).filter(([, value]) => value.trim() === '')
  if (empty.length > 0) {
    return empty.map(([, , why]) => ({ why, pending: false }))
  }
  if (refused !== undefined) {
    return [{ why: refused, pending: false }]
  }
  if (result === undefined || result.state === 'checking') {
    return [{ why: 'being checked now.', pending: true }]
  }
  return result.state === 'fail' ? [{ why: 'the check failed.', pending: false }] : []
}

/**
 * What a save refused about a block as a whole. Slack's bot token refusal also keeps Slack from
 * passing, though it shows under that field.
 */
function refusedOf(refused: Partial<Record<string, string>>, block: Block): string | undefined {
  return block === 'slack' ? (refused['slack'] ?? refused['bot_token']) : refused[block]
}

/** Slack's empty fields once Continue was pressed, and the bot token a save refused. */
function slackErrors(
  slack: SlackValues,
  attempted: boolean,
  refused: Partial<Record<string, string>>
): Partial<Record<SlackField, string>> {
  const bot = refused['bot_token']
  return {
    ...(attempted ? slackMissing(slack) : {}),
    ...(bot === undefined ? {} : { botToken: bot }),
  }
}

/** The refusals shown where they belong rather than as the list's own lines. */
const SHOWN_IN_PLACE: ReadonlySet<string> = new Set([...BLOCK_LIST, 'tracker.depth', 'bot_token'])

/** Focuses the first empty text field of a block, or the block's first control. */
function focusIn(id: string): void {
  const controls = Array.from(
    document.getElementById(id)?.querySelectorAll<HTMLInputElement>('input') ?? []
  )
  const empty = controls.find(
    (c) => c.type !== 'radio' && c.type !== 'checkbox' && c.value.trim() === ''
  )
  ;(empty ?? controls[0])?.focus()
}

function BlockSection({
  block,
  title,
  children,
}: {
  block: 'github' | 'tracker' | 'ways' | 'agents'
  title: string
  children: ReactNode
}) {
  return (
    <section
      className={styles['block']}
      id={`setup-${block}`}
      aria-labelledby={`setup-${block}-title`}
    >
      <h3 className={styles['blockTitle']} id={`setup-${block}-title`}>
        {title}
      </h3>
      {children}
    </section>
  )
}

/**
 * Connect: GitHub, the issue tracker, how the owner talks with the factory and the agent, each
 * connection checked as it is entered.
 */
export function ConnectView({ manifests, origin, onCheck, onSave, version }: Props) {
  const [values, setValues] = useState<Values>(START)
  const [attempted, setAttempted] = useState(false)
  /** The last Continue found no way chosen; it says so until the next one. */
  const [noWay, setNoWay] = useState(false)
  // Partial: a key is present only for what the last save refused.
  const [refused, setRefused] = useState<Partial<Record<string, string>>>({})
  const [saving, setSaving] = useState(false)
  /** Continue was pressed while checks were still answering: it goes on once they pass. */
  const [waiting, setWaiting] = useState(false)
  const missingRef = useRef<HTMLDivElement>(null)
  // The list renders with the press that shows it, so it takes focus after that render.
  const [focusMissing, setFocusMissing] = useState(0)
  useEffect(() => {
    if (focusMissing > 0) {
      missingRef.current?.focus()
    }
  }, [focusMissing])
  const checks = useChecks(
    {
      github: checkOf('github', values),
      tracker: checkOf('tracker', values),
      slack: checkOf('slack', values),
    },
    onCheck
  )
  const slackChosen = values.ways.includes('slack')
  const depth = count(values.depth, false)
  // A whole number the server refuses (0) comes back under its configuration key.
  const depthWhy = depth === 'invalid' ? WHOLE_NUMBER : refused['tracker.depth']

  const set =
    <K extends keyof Values>(key: K) =>
    (value: Values[K]): void => {
      setValues((v) => ({ ...v, [key]: value }))
      setRefused({})
    }
  /** A field a block needs: empty after Continue says so; leaving it checks the block. */
  const field = (
    block: Block,
    f: { name: Text; label: string; hint: ReactNode; narrow?: boolean; secret?: boolean }
  ) => (
    <SetupField
      label={f.label}
      hint={f.hint}
      error={
        attempted && values[f.name].trim() === ''
          ? needed(block, values).find(([n]) => n === f.name)?.[2]
          : undefined
      }
      value={values[f.name]}
      onChange={set(f.name)}
      onBlur={() => checks.settle(block)}
      narrow={f.narrow ?? false}
      secret={f.secret ?? false}
    />
  )
  const result = (block: Block) => (
    <ResultLine
      result={checks.current(block)}
      refused={refused[block]}
      onAgain={() => checks.again(block)}
    />
  )

  // Slack is asked for, checked and listed only while it is chosen.
  const asked = BLOCK_LIST.filter((block) => block !== 'slack' || slackChosen)
  const all = asked.flatMap((block) =>
    blocking(block, values, checks.current(block), refusedOf(refused, block)).map((b) => ({
      ...b,
      target: block === 'slack' ? 'setup-ways' : `setup-${block}`,
      why: `${BLOCKS[block]}: ${b.why}`,
    }))
  )
  if (values.ways.length === 0) {
    all.unshift({
      target: 'setup-ways',
      why: 'How you talk with the factory: choose Slack, your coding agent session, or both.',
      pending: false,
    })
  }
  if (depthWhy !== undefined) {
    all.push({
      target: 'setup-depth',
      why: `${BLOCKS.tracker}: Sub-issue depth: ${depthWhy}`,
      pending: false,
    })
  }
  if (values.cli === undefined) {
    all.push({ target: 'setup-agents', why: 'Agents: choose the agent.', pending: false })
  }
  // The ways come after GitHub and Issues, as their block does.
  const order = ['setup-github', 'setup-tracker', 'setup-depth', 'setup-ways', 'setup-agents']
  all.sort((x, y) => order.indexOf(x.target) - order.indexOf(y.target))
  const missing = all.filter((b) => !b.pending)
  const pending = all.length - missing.length
  const others = Object.entries(refused).filter(([k]) => !SHOWN_IN_PLACE.has(k))

  const submit = async (agent: Cli, levels: number): Promise<void> => {
    setSaving(true)
    try {
      await onSave({
        cli: agent,
        tracker: trackerOf(values),
        depth: levels,
        ways: values.ways,
        slack: slackChosen ? slackOf(values.slack) : null,
        repo: { baseBranch: values.baseBranch.trim(), mergeBy: values.mergeBy },
        github: { token: entered(values.githubToken) },
      })
    } catch (e) {
      setRefused(
        e instanceof ApiError && Object.keys(e.errors).length > 0
          ? { ...e.errors }
          : { request: 'Nothing was saved. Try again.' }
      )
      setFocusMissing((n) => n + 1)
    } finally {
      setSaving(false)
    }
  }
  const latestSubmit = useRef(submit)
  latestSubmit.current = submit

  const press = (): void => {
    setAttempted(true)
    setNoWay(values.ways.length === 0)
    for (const block of BLOCK_LIST) {
      checks.settle(block)
    }
    if (missing.length > 0 || values.cli === undefined || typeof depth !== 'number') {
      setFocusMissing((n) => n + 1)
    } else if (pending > 0) {
      setWaiting(true)
    } else {
      submit(values.cli, depth).catch(() => undefined)
    }
  }
  // Once the checks Continue waited for have answered: on when they all passed, else the list.
  const chosen = values.cli
  useEffect(() => {
    if (!waiting || pending > 0) {
      return
    }
    setWaiting(false)
    if (missing.length === 0 && chosen !== undefined && typeof depth === 'number') {
      latestSubmit.current(chosen, depth).catch(() => undefined)
    } else {
      setFocusMissing((n) => n + 1)
    }
  }, [waiting, pending, missing.length, chosen, depth])
  let label = 'Continue'
  if (waiting) {
    label = 'Checking…'
  } else if (saving) {
    label = 'Saving…'
  }

  return (
    <>
      <div className={styles['intro']}>
        <h2 className={styles['stepTitle']}>Connect</h2>
        <p className={styles['text']}>
          Each connection is checked once its values are in, and nothing is saved until all pass.
          Only <code>.ovenspring/config.toml</code> goes into the repository. Tokens stay outside
          it.
        </p>
      </div>

      <BlockSection block="github" title="GitHub">
        {origin !== null && (
          <p className={styles['small']}>
            This folder's <code>origin</code>: <b>github.com/{origin}</b>
          </p>
        )}
        {field('github', {
          name: 'baseBranch',
          label: 'Base branch',
          hint: 'Issue branches start from it and merge into it.',
          narrow: true,
        })}
        <RadioGroup
          legend="Who merges"
          value={values.mergeBy}
          options={MERGERS.map((m) => ({ ...m, label: <b>{m.label}</b> }))}
          onChange={set('mergeBy')}
        />
        <SetupField
          label="GitHub token"
          optional
          hint="Leave empty to use the signed-in gh. Pull requests are opened as the token's account."
          error={undefined}
          value={values.githubToken}
          onChange={set('githubToken')}
          onBlur={() => {
            checks.settle('github')
            checks.settle('tracker')
          }}
          secret
        />
        {result('github')}
      </BlockSection>

      <BlockSection block="tracker" title="Issues">
        <p className={styles['small']}>Where the factory takes its work from.</p>
        <RadioGroup
          legend="Issue tracker"
          legendHidden
          value={values.tracker}
          options={[
            {
              value: 'github',
              label: <b>GitHub Issues</b>,
              hint: "This repository's issues. Nothing more to enter.",
            },
            {
              value: 'linear',
              label: <b>Linear</b>,
              hint: "A Linear team's Todo and In Progress issues, read with an API key.",
              more: (
                <>
                  {field('tracker', {
                    name: 'team',
                    label: 'Team key',
                    hint: "The letters before an issue's number, such as ACME in ACME-141.",
                    narrow: true,
                  })}
                  {field('tracker', {
                    name: 'apiKey',
                    label: 'API key',
                    hint: 'Linear: Settings → Security & access → Personal API keys.',
                    secret: true,
                  })}
                </>
              ),
            },
          ]}
          onChange={set('tracker')}
        />
        <div id="setup-depth">
          <Field
            label="Sub-issue depth"
            hint={SUB_ISSUE_DEPTH_HINT}
            error={attempted ? depthWhy : undefined}
          >
            {(control) => (
              <input
                {...control}
                className={`${controlClass} ${styles['narrow']}`}
                inputMode="numeric"
                value={values.depth}
                onChange={(e) => set('depth')(e.target.value)}
              />
            )}
          </Field>
        </div>
        {result('tracker')}
      </BlockSection>

      <BlockSection block="ways" title="How you talk with the factory">
        <WaysChoice
          legendHidden
          ways={values.ways}
          onChange={set('ways')}
          error={noWay ? NONE_CHOSEN : undefined}
          version={version}
          slack={
            <SlackPart
              manifests={manifests}
              values={values.slack}
              onChange={set('slack')}
              errors={slackErrors(values.slack, attempted, refused)}
              onLeave={() => checks.settle('slack')}
              result={checks.current('slack')}
              refused={refused['slack']}
              onAgain={() => checks.again('slack')}
            />
          }
        />
      </BlockSection>

      <BlockSection block="agents" title="Agents">
        <p className={styles['small']}>
          The agent every role runs on, as set up on this computer. You can change it for each role
          in Settings later.
        </p>
        <RadioGroup
          legend="Agent"
          legendHidden
          value={values.cli}
          options={CLIS.map((c) => ({ value: c, label: <b>{CLI[c]}</b> }))}
          onChange={set('cli')}
          after={
            <>
              {attempted && values.cli === undefined && (
                <p className={`${styles['small']} ${styles['fail']}`}>Choose the agent.</p>
              )}
              {values.cli === 'agy' && <Warning kind="Note">{AGY_LOADS}</Warning>}
            </>
          }
        />
      </BlockSection>

      {attempted && !waiting && (missing.length > 0 || others.length > 0) && (
        <div className={styles['missing']} ref={missingRef} tabIndex={-1} role="alert">
          <p className={styles['blockTitle']}>Before you continue</p>
          <ul>
            {missing.map(({ target, why }) => (
              <li key={why}>
                <a
                  href={`#${target}`}
                  onClick={(e) => {
                    e.preventDefault()
                    focusIn(target)
                  }}
                >
                  {why}
                </a>
              </li>
            ))}
            {others.map(([key, why]) => (
              <li key={key}>{why}</li>
            ))}
          </ul>
        </div>
      )}
      <div className={styles['actions']}>
        <Button variant="primary" disabled={saving || waiting} onClick={press}>
          {label}
        </Button>
      </div>
    </>
  )
}
