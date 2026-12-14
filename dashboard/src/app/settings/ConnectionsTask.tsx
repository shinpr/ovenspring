// GitHub and issue tracker: each connection is checked before it is saved. Only the groups the
// owner changed are sent, so a tracker that is out of reach cannot block a GitHub token repair, and
// each connection can be checked again with its saved values.

import type {
  ConnectionsSection,
  Credential,
  Settings,
  TrackerKind,
  TrackerSection,
} from '../../api/types.gen.ts'
import { Button } from '../../components/Button/Button.tsx'
import { RadioGroup } from '../../components/Choices/Choices.tsx'
import { controlClass, Field, LineInput, monoControlClass } from '../../components/Field/Field.tsx'
import { Pair, Part } from '../../components/Part/Part.tsx'
import { count, WHOLE_NUMBER } from '../../lib/count.ts'
import { SUB_ISSUE_DEPTH_HINT } from '../../lib/vocabulary.ts'
import { SecretSetting } from './SecretSetting.tsx'
import styles from './Settings.module.css'
import { type Reasons, type Save, TaskForm, useTask } from './TaskForm.tsx'

interface ConnectionsDraft {
  /** A replacement GitHub token; empty keeps the saved one, or the signed-in `gh`. */
  token: string
  kind: TrackerKind
  team: string
  /** A replacement Linear key; empty keeps the saved one. */
  key: string
  filter: string
  depth: string
}

function connectionsDraft(settings: Settings): ConnectionsDraft {
  const tracker = settings.config.tracker
  return {
    token: '',
    kind: tracker.kind,
    team: tracker.team ?? '',
    key: '',
    filter: tracker.filter ?? '',
    depth: String(tracker.depth),
  }
}

/** The tracker's part of a draft as it saves; Linear's team and key only with Linear chosen. */
function trackerOf(draft: ConnectionsDraft): Omit<TrackerSection, 'depth'> & { depth: string } {
  const linear = draft.kind === 'linear'
  return {
    kind: draft.kind,
    team: linear ? draft.team.trim() : null,
    filter: draft.filter.trim() === '' ? null : draft.filter.trim(),
    depth: draft.depth.trim(),
    apiKey: linear && draft.key.trim() !== '' ? draft.key.trim() : null,
  }
}

const trackerEdited = (draft: ConnectionsDraft, saved: ConnectionsDraft): boolean =>
  JSON.stringify(trackerOf(draft)) !== JSON.stringify(trackerOf(saved))

const sameConnections = (a: ConnectionsDraft, b: ConnectionsDraft): boolean =>
  a.token.trim() === b.token.trim() && !trackerEdited(a, b)

const ENTER_KEY = 'Enter the Linear API key.'

/**
 * The groups a draft sends, GitHub's and the tracker's only when changed, or why it cannot. Only a
 * changed tracker is checked here, so a GitHub token is repaired whatever the tracker lacks.
 */
function connectionsOf(
  draft: ConnectionsDraft,
  saved: ConnectionsDraft,
  keyHeld: boolean
): { body: ConnectionsSection } | { refused: Reasons } {
  const token = draft.token.trim()
  const github = token === '' ? null : { githubToken: token }
  if (!trackerEdited(draft, saved)) {
    return { body: { github, tracker: null } }
  }
  const tracker = trackerOf(draft)
  const depth = count(tracker.depth, false)
  const refused: Record<string, string> = {}
  if (depth === 'invalid' || depth === null || depth === 0) {
    refused['tracker.depth'] = WHOLE_NUMBER
  }
  if (draft.kind === 'linear' && tracker.apiKey === null && !keyHeld) {
    refused['api_key'] = ENTER_KEY
  }
  if (Object.keys(refused).length > 0) {
    return { refused }
  }
  return { body: { github, tracker: { ...tracker, depth: Number(depth) } } }
}

const held = (settings: Settings, credential: Credential): string | undefined =>
  settings.held.find((h) => h.credential === credential)?.ending

/** Keys of the fields this task shows a refusal at; a check's own refusal is said beside the
 * actions, unless it refused a value the owner just entered. */
const FIELDS = ['tracker.team', 'tracker.depth', 'api_key']

interface Props {
  settings: Settings
  save: Save
  onEdited: (edited: boolean) => void
}

export function ConnectionsTask({ settings, save, onEdited }: Props) {
  const saved = connectionsDraft(settings)
  const task = useTask({ saved, same: sameConnections, onEdited })
  const { draft, errors } = task
  const set = (change: Partial<ConnectionsDraft>): void => task.change({ ...draft, ...change })
  const tokenHeld = held(settings, 'github-token')
  const keyHeld = held(settings, 'linear-api-key')
  const account = settings.githubAccount
  const repository = settings.repository ?? "This folder's origin"
  const linear = draft.kind === 'linear'
  // A check refusing a value just entered shows at that value's field.
  const tokenError = draft.token.trim() === '' ? undefined : errors['general']
  const keyError = errors['api_key'] ?? (draft.key.trim() === '' ? undefined : errors['tracker'])
  const owns = (key: string): boolean =>
    FIELDS.includes(key) ||
    (key === 'general' && draft.token.trim() !== '') ||
    (key === 'tracker' && linear && draft.key.trim() !== '')
  const recheck = (body: ConnectionsSection, done: string) => (): void =>
    task.submit(
      () => save('connections', body),
      () => false,
      done
    )
  const tokenField = (
    <SecretSetting
      label="GitHub token"
      help="Pull requests are opened as this token’s account. Use another account if the author can’t approve."
      saved={tokenHeld}
      value={draft.token}
      onChange={(token) => set({ token })}
      error={tokenError}
    />
  )
  return (
    <TaskForm
      name="GitHub and issue tracker"
      edited={task.edited}
      saving={task.saving}
      saveLabel="Check and save"
      savingLabel="Checking…"
      cancelLabel="Cancel"
      outcome={task.outcome}
      onSave={() =>
        task.submit(async () => {
          const sent = connectionsOf(draft, saved, keyHeld !== undefined)
          return 'body' in sent ? save('connections', sent.body) : sent.refused
        }, owns)
      }
      onCancel={task.cancel}
    >
      <Part title="GitHub">
        <p>
          <b>{repository}</b>
          {account !== null && (
            <>
              {' '}
              · {account.login} via{' '}
              {tokenHeld === undefined ? 'the signed-in gh' : 'the saved token'}
            </>
          )}
          <span className={styles['hintLine']}>
            Connected when last saved. The factory pushes, opens pull requests and merges as this
            account.
          </span>
        </p>
        {tokenHeld === undefined ? (
          <details className={styles['disclosure']} open={tokenError !== undefined || undefined}>
            <summary>Use a GitHub token</summary>
            <div className={styles['disclosed']}>{tokenField}</div>
          </details>
        ) : (
          tokenField
        )}
        {!task.edited && (
          <Button
            className={styles['startAction']}
            disabled={task.saving}
            onClick={recheck({ github: { githubToken: null }, tracker: null }, 'GitHub checked.')}
          >
            Check GitHub again
          </Button>
        )}
      </Part>
      <Part title="Issue tracker">
        <p className={styles['explain']}>The factory marks issues started and done here.</p>
        <RadioGroup
          legend="Issue tracker"
          legendHidden
          value={draft.kind}
          options={[
            { value: 'github', label: 'GitHub Issues', hint: `Issues in ${repository}.` },
            {
              value: 'linear',
              label: 'Linear',
              hint: 'Unstarted and started issues for one team, such as Todo and In Progress.',
            },
          ]}
          onChange={(kind) => set({ kind })}
        />
        {linear && (
          <Pair>
            <Field
              label="Team key"
              hint="The prefix in ACME-141 is ACME."
              error={errors['tracker.team']}
            >
              {(control) => (
                <input
                  {...control}
                  className={controlClass}
                  value={draft.team}
                  onChange={(e) => set({ team: e.target.value })}
                />
              )}
            </Field>
            <SecretSetting
              label="API key"
              help="Linear → Settings → Security & access → Personal API keys."
              saved={keyHeld}
              value={draft.key}
              onChange={(key) => set({ key })}
              error={keyError}
            />
          </Pair>
        )}
        {!task.edited && (
          <Button
            className={styles['startAction']}
            disabled={task.saving}
            onClick={recheck(
              {
                github: null,
                tracker: { ...trackerOf(saved), depth: settings.config.tracker.depth },
              },
              'Issue tracker checked.'
            )}
          >
            Check the issue tracker again
          </Button>
        )}
      </Part>
      <Part title="Which issues reach agents">
        <Field label="Filter command" hint="Rejected issues never reach agents.">
          {(control) => (
            <LineInput
              {...control}
              className={monoControlClass}
              spellCheck={false}
              placeholder="Admit all candidates"
              value={draft.filter}
              onChange={(filter) => set({ filter })}
            />
          )}
        </Field>
        <Field
          label="Sub-issue depth"
          hint={`${SUB_ISSUE_DEPTH_HINT} Applies on the next tracker read.`}
          error={errors['tracker.depth']}
        >
          {(control) => (
            <input
              {...control}
              className={`${controlClass} ${styles['number']}`}
              inputMode="numeric"
              value={draft.depth}
              onChange={(e) => set({ depth: e.target.value })}
            />
          )}
        </Field>
      </Part>
    </TaskForm>
  )
}
