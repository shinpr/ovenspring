// Communication: where decisions reach the owner, Slack's connection and error notices, saved
// together. Slack's details are sent only when Slack is added, added back or changed, so a change
// of the session or of notices alone never waits on Slack's check.

import { Fragment, type ReactNode } from 'react'
import type {
  CommunicationSection,
  Config,
  Settings,
  SlackConfig,
  SlackPlace,
  SlackSection,
  Way,
} from '../../api/types.gen.ts'
import { Button } from '../../components/Button/Button.tsx'
import { CheckGroup } from '../../components/Choices/Choices.tsx'
import { controlClass, Field, growClass, monoControlClass } from '../../components/Field/Field.tsx'
import { Pair, Part } from '../../components/Part/Part.tsx'
import { NONE_CHOSEN, WaysChoice } from '../../components/WaysChoice/WaysChoice.tsx'
import { WAYS } from '../../lib/ways.ts'
import {
  moving,
  NO_SLACK,
  type SlackField,
  SlackPart,
  SlackPlaceChoice,
  SlackUpdate,
  type SlackValues,
  slackCheck,
  slackNeeded,
  slackOf,
  useChecks,
} from '../setup/SlackPart.tsx'
import { SecretSetting } from './SecretSetting.tsx'
import styles from './Settings.module.css'
import { type Reasons, type Save, type SlackApp, TaskForm, useTask } from './TaskForm.tsx'

const ENTER_CHANNEL = 'Enter the channel ID.'
const ENTER_MEMBER = 'Enter a Slack member ID.'

/** A saved connection's place, members and tokens as the form edits them. */
interface SlackDraft {
  place: SlackPlace
  channel: string
  /** The one member, with a direct message. */
  member: string
  /** The members, one per line, with a channel. */
  members: string
  bot: string
  app: string
}

interface CommunicationDraft {
  ways: readonly Way[]
  /** Slack's values, when it is added with no saved connection. */
  entered: SlackValues
  /** The saved connection as edited; undefined when none is saved. */
  kept: SlackDraft | undefined
  notices: boolean
}

/** The saved connection as a draft: the member only when exactly one is saved. */
function slackDraft(slack: SlackConfig): SlackDraft {
  return {
    place: slack.place,
    channel: slack.channel ?? '',
    member: slack.owners.length === 1 ? (slack.owners[0] ?? '') : '',
    members: slack.owners.join('\n'),
    bot: '',
    app: '',
  }
}

function communicationDraft(config: Config): CommunicationDraft {
  return {
    ways: config.owner.ways,
    entered: NO_SLACK,
    kept: config.slack == null ? undefined : slackDraft(config.slack),
    notices: config.notices.errors,
  }
}

const lines = (text: string): string[] =>
  text
    .split('\n')
    .map((l) => l.trim())
    .filter((l) => l !== '')

/** The refusal keys of the fields new Slack details are entered in. */
const ENTERED_FIELD: Record<SlackField, string> = {
  botToken: 'bot_token',
  appToken: 'app_token',
  channel: 'slack.channel',
  owner: 'slack.owners',
}

/** The keys this task shows a refusal at; a check's refusal of the whole connection is said
 * beside the actions. */
const OWNED = new Set(['owner.ways', ...Object.values(ENTERED_FIELD)])

/** What Slack's part of the form asks for, by whether a connection is saved and in use. */
type SlackState =
  | { kind: 'off' }
  | { kind: 'new' }
  | { kind: 'saved'; saved: SlackConfig; draft: SlackDraft; active: boolean }

function slackState(config: Config, draft: CommunicationDraft): SlackState {
  if (!draft.ways.includes('slack')) {
    return { kind: 'off' }
  }
  if (config.slack == null || draft.kept === undefined) {
    return { kind: 'new' }
  }
  return {
    kind: 'saved',
    saved: config.slack,
    draft: draft.kept,
    active: config.owner.ways.includes('slack'),
  }
}

/**
 * The `slack` part a saved connection's draft sends, or why it cannot be sent. The saved channel
 * goes back unchanged while a direct message is drafted, for a later switch back.
 */
function savedSlackSection(
  saved: SlackConfig,
  draft: SlackDraft
): { body: SlackSection } | { refused: Reasons } {
  const direct = draft.place === 'direct-message'
  if (direct && draft.member.trim() === '') {
    return { refused: { 'slack.owners': ENTER_MEMBER } }
  }
  if (!direct && draft.channel.trim() === '') {
    return { refused: { 'slack.channel': ENTER_CHANNEL } }
  }
  return {
    body: {
      place: draft.place,
      channel: direct ? (saved.channel ?? null) : draft.channel.trim(),
      owners: direct ? [draft.member.trim()] : lines(draft.members),
      botToken: draft.bot.trim() === '' ? null : draft.bot.trim(),
      appToken: draft.app.trim() === '' ? null : draft.app.trim(),
    },
  }
}

/** Whether saving sends Slack's details, so Slack is checked first: when it is added, added back
 * or changed. */
function checksSlack(state: SlackState): boolean {
  switch (state.kind) {
    case 'off':
      return false
    case 'new':
      return true
    case 'saved':
      return (
        !state.active ||
        JSON.stringify(savedSlackSection(state.saved, state.draft)) !==
          JSON.stringify(savedSlackSection(state.saved, slackDraft(state.saved)))
      )
  }
}

/** What a draft sends, or why it cannot be sent, by the field to correct. */
function communicationOf(
  config: Config,
  draft: CommunicationDraft
): { body: CommunicationSection } | { refused: Reasons } {
  if (draft.ways.length === 0) {
    return { refused: { 'owner.ways': NONE_CHOSEN } }
  }
  const body = (details: SlackSection | null): { body: CommunicationSection } => ({
    body: { ways: [...draft.ways], slack: details, notices: { errors: draft.notices } },
  })
  const state = slackState(config, draft)
  if (!checksSlack(state)) {
    return body(null)
  }
  if (state.kind === 'saved') {
    const sent = savedSlackSection(state.saved, state.draft)
    return 'body' in sent ? body(sent.body) : sent
  }
  const empty = slackNeeded(draft.entered.place).filter(([f]) => draft.entered[f].trim() === '')
  if (empty.length > 0) {
    return { refused: Object.fromEntries(empty.map(([f, why]) => [ENTERED_FIELD[f], why])) }
  }
  const slack = slackOf(draft.entered)
  return body({
    place: slack.place,
    channel: slack.channel,
    owners: [slack.owner],
    botToken: slack.botToken,
    appToken: slack.appToken,
  })
}

/** Whether two drafts save the same: Slack's values count only while Slack is chosen. */
function sameCommunication(config: Config) {
  const shape = (d: CommunicationDraft): string => {
    const state = slackState(config, d)
    let slack: unknown = null
    if (state.kind === 'new') {
      slack = d.entered
    } else if (state.kind === 'saved') {
      slack = state.draft
    }
    return JSON.stringify({ ways: d.ways, notices: d.notices, slack })
  }
  return (a: CommunicationDraft, b: CommunicationDraft): boolean => shape(a) === shape(b)
}

/** What error notices do in each way chosen. */
const NOTICES: Record<Way, string> = {
  slack: 'Slack reports when an error starts and when it clears, once each.',
  session: 'Your coding agent session shows each error while it lasts.',
}

const NOTICES_ALWAYS =
  'Errors always appear in Records. Turned off, a pause the factory makes itself is still told.'

const held = (
  settings: Settings,
  credential: 'slack-bot-token' | 'slack-app-token'
): string | undefined => settings.held.find((h) => h.credential === credential)?.ending

interface Props {
  settings: Settings
  save: Save
  /** The version that runs, for the guide's link; undefined while it is unknown. */
  version: string | undefined
  slackApp: SlackApp
  onEdited: (edited: boolean) => void
}

export function CommunicationTask({ settings, save, version, slackApp, onEdited }: Props) {
  const config = settings.config
  const task = useTask({
    saved: communicationDraft(config),
    same: sameCommunication(config),
    onEdited,
  })
  const { draft, errors } = task
  const set = (change: Partial<CommunicationDraft>): void => task.change({ ...draft, ...change })
  const state = slackState(config, draft)
  const checks = useChecks(
    { slack: state.kind === 'new' ? slackCheck(draft.entered) : null },
    slackApp.check
  )
  const checking = checksSlack(state)
  const slack = draft.ways.includes('slack')
  const session = draft.ways.includes('session')
  // The saved connection, sent as it is, so its one check runs and nothing changes.
  const recheck = (saved: SlackConfig) => (): void => {
    const sent = savedSlackSection(saved, slackDraft(saved))
    task.submit(
      async () =>
        'body' in sent
          ? save('communication', {
              ways: [...config.owner.ways],
              slack: sent.body,
              notices: config.notices,
            })
          : sent.refused,
      () => false,
      'Slack checked.'
    )
  }
  let slackPart: ReactNode = null
  if (state.kind === 'new') {
    slackPart = (
      <SlackPart
        manifests={slackApp.manifests}
        values={draft.entered}
        onChange={(entered) => set({ entered })}
        errors={Object.fromEntries(
          slackNeeded(draft.entered.place).flatMap(([f]) => {
            const why = errors[ENTERED_FIELD[f]]
            return why === undefined ? [] : [[f, why]]
          })
        )}
        onLeave={() => checks.settle('slack')}
        result={checks.current('slack')}
        refused={errors['slack']}
        onAgain={() => checks.again('slack')}
      />
    )
  } else if (state.kind === 'saved') {
    slackPart = (
      <SavedSlack
        settings={settings}
        state={state}
        slackApp={slackApp}
        errors={errors}
        change={(change) => set({ kept: { ...state.draft, ...change } })}
        recheck={state.active && !task.edited ? recheck(state.saved) : undefined}
        busy={task.saving}
      />
    )
  }
  return (
    <TaskForm
      name="Communication"
      edited={task.edited}
      saving={task.saving}
      saveLabel={checking ? 'Check and save' : 'Save changes'}
      savingLabel={checking ? 'Checking…' : 'Saving…'}
      cancelLabel="Cancel"
      outcome={task.outcome}
      onSave={() =>
        task.submit(
          async () => {
            const sent = communicationOf(config, draft)
            return 'body' in sent ? save('communication', sent.body) : sent.refused
          },
          (key) => OWNED.has(key)
        )
      }
      onCancel={task.cancel}
    >
      <Part title="Where to send decisions">
        <WaysChoice
          ways={draft.ways}
          onChange={(ways) => set({ ways })}
          slack={null}
          version={version}
          legendHidden
          error={errors['owner.ways']}
        />
        {slack && session && (
          <p className={styles['explain']}>Decisions reach both. Answer in either.</p>
        )}
        {!slack && config.slack != null && (
          <p className={styles['explain']}>Slack is off. The connection and members stay saved.</p>
        )}
        {session && (
          <p className={styles['explain']}>
            Anyone answering through this repository’s MCP server counts as the owner, so an
            approval there is recorded as given through MCP.
          </p>
        )}
      </Part>
      {slackPart !== null && <Part title="Slack">{slackPart}</Part>}
      <Part title="Error notices">
        <CheckGroup
          legend="Error notices"
          legendHidden
          values={draft.notices ? ['on'] : []}
          options={[
            {
              value: 'on',
              label: 'Send error notices (default)',
              hint: [
                ...WAYS.filter((w) => draft.ways.includes(w)).map((w) => NOTICES[w]),
                NOTICES_ALWAYS,
              ].join(' '),
            },
          ]}
          onChange={(values) => set({ notices: values.includes('on') })}
        />
      </Part>
    </TaskForm>
  )
}

interface SavedSlackProps {
  settings: Settings
  state: Extract<SlackState, { kind: 'saved' }>
  slackApp: SlackApp
  errors: Reasons
  change: (change: Partial<SlackDraft>) => void
  /** Checks the saved connection again; undefined while it is not in use or has unsaved changes. */
  recheck: (() => void) | undefined
  busy: boolean
}

/**
 * A saved connection: its place, what moving to another place asks for, the channel and members or
 * the one member, and the tokens; a saved token is replaced on request, and the bot token is asked
 * for while the app is updated for another place.
 */
function SavedSlack({ settings, state, slackApp, errors, change, recheck, busy }: SavedSlackProps) {
  const { saved, draft, active } = state
  const moves = draft.place !== saved.place
  const direct = draft.place === 'direct-message'
  const status = active
    ? 'Connected when last saved.'
    : 'Your saved connection and members will be checked again when you save.'
  return (
    <>
      <SlackPlaceChoice place={draft.place} onChange={(place) => change({ place })} />
      {moves ? (
        <>
          <SlackUpdate manifests={slackApp.manifests} place={draft.place} />
          <p className={styles['explain']}>{moving(saved.place, draft.place).trim()}</p>
        </>
      ) : (
        <p className={styles['explain']}>{status}</p>
      )}
      {direct ? (
        <Field
          label="Owner member ID"
          hint={<DirectHint owners={saved.owners} />}
          error={errors['slack.owners']}
        >
          {(control) => (
            <input
              {...control}
              className={monoControlClass}
              spellCheck={false}
              value={draft.member}
              onChange={(e) => change({ member: e.target.value })}
            />
          )}
        </Field>
      ) : (
        <Pair>
          <Field
            label="Channel ID"
            hint="Invite the app to the channel first. The ID is at the bottom of the channel’s details (starts with C)."
            error={errors['slack.channel']}
          >
            {(control) => (
              <input
                {...control}
                className={controlClass}
                spellCheck={false}
                value={draft.channel}
                onChange={(e) => change({ channel: e.target.value })}
              />
            )}
          </Field>
          <Field
            label="Owner member IDs, one per line"
            hint="Only listed members can answer, approve or pause in Slack. Removing yourself ends your access there."
            error={errors['slack.owners']}
          >
            {(control) => (
              <textarea
                {...control}
                className={`${monoControlClass} ${growClass}`}
                rows={2}
                value={draft.members}
                onChange={(e) => change({ members: e.target.value })}
              />
            )}
          </Field>
        </Pair>
      )}
      <p className={styles['explain']}>
        Find a member ID in Slack under the person’s profile → ⋯ → Copy member ID (starts with U).
      </p>
      <Pair>
        <SecretSetting
          label={moves ? 'New bot token' : 'Bot token'}
          help={
            <>
              Slack app → OAuth &amp; Permissions → Bot User OAuth Token (<code>xoxb-</code>).
            </>
          }
          saved={held(settings, 'slack-bot-token')}
          value={draft.bot}
          onChange={(bot) => change({ bot })}
          error={errors['bot_token']}
          asked={moves}
        />
        <SecretSetting
          label="App-level token"
          help={
            <>
              Slack app → Basic Information → App-Level Tokens, with <code>connections:write</code>{' '}
              (<code>xapp-</code>).
            </>
          }
          saved={held(settings, 'slack-app-token')}
          value={draft.app}
          onChange={(app) => change({ app })}
          error={errors['app_token']}
        />
      </Pair>
      {recheck !== undefined && (
        <Button className={styles['startAction']} disabled={busy} onClick={recheck}>
          Check Slack again
        </Button>
      )}
    </>
  )
}

/** The direct message's one member: with several owners saved, saving keeps only the one entered. */
function DirectHint({ owners }: { owners: readonly string[] }) {
  if (owners.length <= 1) {
    return 'Only this member can answer, approve and pause in Slack.'
  }
  return (
    <>
      Choose one member. Saving removes the other Slack owners (
      {owners.map((o, i) => (
        <Fragment key={o}>
          {i > 0 && ', '}
          <code>{o}</code>
        </Fragment>
      ))}
      ).
    </>
  )
}
