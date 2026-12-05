// The rows of each Settings section. Every row saves the configuration section it belongs to,
// built from the settings as saved with this row's change.

import { Fragment, type ReactNode, useState } from 'react'
import { Link } from 'react-router'
import type { SettingsBodies } from '../../api/client.ts'
import type {
  Approval,
  Config,
  Credential,
  GeneralSection,
  Limits,
  Settings,
  SettingsSection,
  Skills,
  SlackConfig,
  SlackManifests,
  SlackPlace,
  SlackSection,
  Way,
  WaysSection,
} from '../../api/types.gen.ts'
import { AgentsSettings } from '../../components/AgentsSettings/AgentsSettings.tsx'
import { RadioGroup } from '../../components/Choices/Choices.tsx'
import { controlClass, Field, monoControlClass } from '../../components/Field/Field.tsx'
import { RoleEditor } from '../../components/RoleEditor/RoleEditor.tsx'
import {
  RunChoice,
  type RunDraft,
  runDraft,
  runRequest,
} from '../../components/RunChoice/RunChoice.tsx'
import { type Reasons, SettingRow } from '../../components/SettingRow/SettingRow.tsx'
import { NONE_CHOSEN, WaysChoice } from '../../components/WaysChoice/WaysChoice.tsx'
import { count, WHOLE_NUMBER } from '../../lib/count.ts'
import { SUB_ISSUE_DEPTH_HINT } from '../../lib/vocabulary.ts'
import { sessionChosen, WAYS } from '../../lib/ways.ts'
import {
  type CheckSetup,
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
import { LinesSetting } from './LinesSetting.tsx'
import { PersonReviewsRow } from './PersonReviewsRow.tsx'
import { SecretSetting } from './SecretSetting.tsx'
import styles from './Settings.module.css'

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

export interface SectionProps {
  settings: Settings
  skills: Skills
  save: Save
  /** The version that runs, for the guide's link; undefined while it is unknown. */
  version: string | undefined
  slackApp: SlackApp
}

/** The `general` section as saved, with `change` applied. */
function general(config: Config, change: Partial<GeneralSection>): GeneralSection {
  return {
    baseBranch: config.repo.base_branch,
    mergeBy: config.merge.by,
    held: Object.fromEntries(Object.entries(config.held).map(([c, h]) => [c, h?.paths ?? []])),
    personReviews: config.person_reviews,
    agreementsPath: config.agreements.path,
    knowledgePath: config.knowledge.path,
    agreementsInRepository: config.agreements.in_repository,
    githubToken: null,
    ...change,
  }
}

function savedEnding(settings: Settings, credential: Credential): string | undefined {
  return settings.held.find((h) => h.credential === credential)?.ending
}

function Connected() {
  return <div className={styles['connected']}>Connected when last saved</div>
}

function GitHubRow({ settings, save }: SectionProps) {
  const [token, setToken] = useState('')
  const saved = savedEnding(settings, 'github-token')
  return (
    <SettingRow
      name="GitHub"
      checks
      applies="Checked before saving."
      what="Where the factory pushes, opens pull requests and merges."
      summary={
        <>
          {settings.repository !== null && (
            <div className={styles['line']}>
              Repository <b>{settings.repository}</b> (this folder's <code>origin</code>)
            </div>
          )}
          <div className={styles['line']}>
            {settings.githubAccount === null ? (
              'Acting '
            ) : (
              <>
                Acting as <b>{settings.githubAccount.login}</b>,{' '}
              </>
            )}
            {saved === undefined ? 'with the signed-in gh' : 'with the token you entered'}
          </div>
          <Connected />
        </>
      }
      onOpen={() => setToken('')}
      onSave={() =>
        save('general', general(settings.config, { githubToken: token === '' ? null : token }))
      }
    >
      {() => (
        <SecretSetting
          label="Token"
          help="Pull requests are opened as this token's account. If your branch rules need an approval from someone other than the author, use another account's token."
          saved={saved}
          value={token}
          onChange={setToken}
        />
      )}
    </SettingRow>
  )
}

function TrackerRow({ settings, save }: SectionProps) {
  const saved = settings.config.tracker
  const [kind, setKind] = useState(saved.kind)
  const [team, setTeam] = useState(saved.team ?? '')
  const [key, setKey] = useState('')
  const [filter, setFilter] = useState(saved.filter ?? '')
  const [depth, setDepth] = useState(String(saved.depth))
  return (
    <SettingRow
      name="Issue tracker"
      checks
      applies="Checked before saving."
      what="Where the issues come from, and where the factory marks them started and done."
      summary={
        <>
          {saved.kind === 'linear' ? (
            <>
              <div className={styles['line']}>
                Linear, team <b>{saved.team ?? ''}</b>
              </div>
              <div className={styles['line']}>
                {savedEnding(settings, 'linear-api-key') === undefined
                  ? 'No API key saved'
                  : 'API key set'}
              </div>
            </>
          ) : (
            <div className={styles['line']}>GitHub Issues of this repository</div>
          )}
          <div className={styles['line']}>
            {saved.depth === 1
              ? 'Top issues only; their sub-issues are left alone'
              : `Sub-issues taken down to level ${saved.depth}`}
          </div>
          <div className={styles['line']}>
            {saved.filter == null ? (
              'No filter command'
            ) : (
              <>
                Issues filtered by <code>{saved.filter}</code>
              </>
            )}
          </div>
          <Connected />
        </>
      }
      onOpen={() => {
        setKind(saved.kind)
        setTeam(saved.team ?? '')
        setKey('')
        setFilter(saved.filter ?? '')
        setDepth(String(saved.depth))
      }}
      onSave={async () => {
        const levels = count(depth, false)
        return levels === 'invalid' || levels === null
          ? { 'tracker.depth': WHOLE_NUMBER }
          : save('tracker', {
              kind,
              team: kind === 'linear' ? team : null,
              filter,
              depth: levels,
              apiKey: key === '' ? null : key,
            })
      }}
      fields={['tracker.team', 'api_key', 'tracker.depth']}
    >
      {(reasons) => (
        <>
          <RadioGroup
            legend="Tracker"
            value={kind}
            options={[
              { value: 'linear', label: 'Linear', hint: 'Todo and In Progress issues are read.' },
              {
                value: 'github',
                label: 'GitHub Issues',
                hint: "This repository's issues. Nothing to enter.",
              },
            ]}
            onChange={setKind}
          />
          {kind === 'linear' && (
            <>
              <Field
                label="Team key"
                hint="The letters before an issue's number, such as ACME in ACME-141."
                error={reasons['tracker.team']}
              >
                {(control) => (
                  <input
                    {...control}
                    className={controlClass}
                    value={team}
                    onChange={(e) => setTeam(e.target.value)}
                  />
                )}
              </Field>
              <SecretSetting
                label="API key"
                help="Create one in Linear: Settings → Security & access → Personal API keys."
                saved={savedEnding(settings, 'linear-api-key')}
                value={key}
                onChange={setKey}
                error={reasons['api_key']}
              />
            </>
          )}
          <Field
            label="Filter command"
            hint="Issues this command rejects never reach the agents. Leave empty for no filter. To write one, see Tracker issue filter in the guide."
          >
            {(control) => (
              <input
                {...control}
                className={monoControlClass}
                value={filter}
                onChange={(e) => setFilter(e.target.value)}
              />
            )}
          </Field>
          <Field
            label="Sub-issue depth"
            hint={SUB_ISSUE_DEPTH_HINT}
            error={reasons['tracker.depth']}
          >
            {(control) => (
              <input
                {...control}
                className={`${controlClass} ${styles['number']}`}
                inputMode="numeric"
                value={depth}
                onChange={(e) => setDepth(e.target.value)}
              />
            )}
          </Field>
        </>
      )}
    </SettingRow>
  )
}

/** Slack's details, while Slack is chosen. */
function chosenSlack(config: Config): SlackConfig | undefined {
  return config.owner.ways.includes('slack') ? (config.slack ?? undefined) : undefined
}

const ENTER_CHANNEL = 'Enter the channel ID.'
const ENTER_MEMBER = 'Enter a Slack member ID.'

/** A saved connection's place, member and tokens as Slack's part of a form edits them. */
interface SlackDraft {
  place: SlackPlace
  channel: string
  /** The one member, with a direct message. */
  member: string
  bot: string
  app: string
}

/** The saved connection as a draft: the member only when exactly one is saved. */
function slackDraft(slack: SlackConfig): SlackDraft {
  return {
    place: slack.place,
    channel: slack.channel ?? '',
    member: slack.owners.length === 1 ? (slack.owners[0] ?? '') : '',
    bot: '',
    app: '',
  }
}

/**
 * The `slack` section a draft saves, with `owners` for a channel, or why it cannot be sent. The
 * saved channel goes back unchanged while a direct message is drafted, for a later switch back.
 */
function slackSection(
  saved: SlackConfig,
  draft: SlackDraft,
  owners: string[],
  memberField: string
): { body: SlackSection } | { refused: Reasons } {
  const direct = draft.place === 'direct-message'
  if (direct && draft.member.trim() === '') {
    return { refused: { [memberField]: ENTER_MEMBER } }
  }
  if (!direct && draft.channel.trim() === '') {
    return { refused: { 'slack.channel': ENTER_CHANNEL } }
  }
  return {
    body: {
      place: draft.place,
      channel: direct ? (saved.channel ?? null) : draft.channel.trim(),
      owners: direct ? [draft.member.trim()] : owners,
      botToken: draft.bot === '' ? null : draft.bot,
      appToken: draft.app === '' ? null : draft.app,
    },
  }
}

/** The one Slack member the factory talks with in a direct message. */
function OneMemberField({
  value,
  onChange,
  hint,
  error,
}: {
  value: string
  onChange: (value: string) => void
  hint: ReactNode
  error: string | undefined
}) {
  return (
    <Field label="Slack member ID" hint={hint} error={error}>
      {(control) => (
        <input
          {...control}
          className={monoControlClass}
          spellCheck={false}
          value={value}
          onChange={(e) => onChange(e.target.value)}
        />
      )}
    </Field>
  )
}

/** Who the factory talks with in the direct message, taken with the tokens being saved. */
function DmPerson({
  owners,
  value,
  onChange,
  error,
}: {
  /** The members Who the factory answers holds now. */
  owners: readonly string[]
  value: string
  onChange: (value: string) => void
  error: string | undefined
}) {
  return (
    <OneMemberField
      value={value}
      onChange={onChange}
      error={error}
      hint={
        <>
          The one person the factory talks with in the direct message (starts with U). Only this
          member is answered in Slack and can approve there.
          {owners.length > 1 && (
            <>
              {' '}
              Who the factory answers now holds{' '}
              {owners.map((o, i) => (
                <Fragment key={o}>
                  {i > 0 && ', '}
                  <code>{o}</code>
                </Fragment>
              ))}
              ; saving keeps only this one.
            </>
          )}
        </>
      }
    />
  )
}

interface SlackFieldsProps {
  settings: Settings
  /** The connection as saved. */
  saved: SlackConfig
  manifests: SlackManifests
  draft: SlackDraft
  change: (change: Partial<SlackDraft>) => void
  reasons: Reasons
  /** Where the members are edited with a channel, when this form edits them. */
  members?: ReactNode
}

/**
 * Slack's place, then what moving to another place asks for, the channel or the one member, and
 * the tokens; a saved token is replaced on request, and the bot token is asked for while the app is
 * updated for another place.
 */
function SlackFields({
  settings,
  saved,
  manifests,
  draft,
  change,
  reasons,
  members,
}: SlackFieldsProps) {
  const moves = draft.place !== saved.place
  return (
    <>
      <SlackPlaceChoice place={draft.place} onChange={(place) => change({ place })} />
      {moves && <SlackUpdate manifests={manifests} place={draft.place} />}
      {draft.place === 'channel' ? (
        <Field
          label="Channel ID"
          hint="At the bottom of the channel's details (starts with C). Invite the app to the channel first."
          error={reasons['slack.channel']}
        >
          {(control) => (
            <input
              {...control}
              className={controlClass}
              value={draft.channel}
              onChange={(e) => change({ channel: e.target.value })}
            />
          )}
        </Field>
      ) : (
        <DmPerson
          owners={saved.owners}
          value={draft.member}
          onChange={(member) => change({ member })}
          error={reasons['slack.owners']}
        />
      )}
      <SecretSetting
        label="Bot token"
        help={
          <>
            Slack app → OAuth &amp; Permissions → Bot User OAuth Token (<code>xoxb-</code>).
          </>
        }
        saved={savedEnding(settings, 'slack-bot-token')}
        value={draft.bot}
        onChange={(bot) => change({ bot })}
        error={reasons['bot_token']}
        asked={moves}
      />
      <SecretSetting
        label="App-level token"
        help={
          <>
            Slack app → Basic Information → App-Level Tokens, with <code>connections:write</code> (
            <code>xapp-</code>).
          </>
        }
        saved={savedEnding(settings, 'slack-app-token')}
        value={draft.app}
        onChange={(app) => change({ app })}
        error={reasons['app_token']}
      />
      {draft.place === 'channel' && members}
    </>
  )
}

/** The Slack members the factory answers, one per line. */
function MembersField({
  text,
  onChange,
  error,
}: {
  text: string
  onChange: (text: string) => void
  error: string | undefined
}) {
  return (
    <Field
      label="Slack member IDs, one per line"
      hint="In Slack, open a person's profile → ⋯ → Copy member ID (starts with U). If you remove yourself, the factory stops answering you and your approvals stop counting."
      error={error}
    >
      {(control) => (
        <textarea
          {...control}
          className={monoControlClass}
          rows={3}
          value={text}
          onChange={(e) => onChange(e.target.value)}
        />
      )}
    </Field>
  )
}

const lines = (text: string): string[] => text.split('\n').filter((l) => l.trim() !== '')

/** The fields of Slack's part a refusal is shown under, by the place drafted. */
function slackFieldKeys(place: SlackPlace): string[] {
  return place === 'channel'
    ? ['slack.channel', 'bot_token', 'app_token']
    : ['slack.owners', 'bot_token', 'app_token']
}

function SlackRow({ settings, save, slack, slackApp }: SectionProps & { slack: SlackConfig }) {
  const [draft, setDraft] = useState(() => slackDraft(slack))
  return (
    <SettingRow
      name="Slack"
      checks
      applies={`Checked before saving. Applies at once.${moving(slack.place, draft.place)}`}
      what="Where decisions reach you in Slack, and where you talk with the lead."
      summary={
        <>
          <div className={styles['line']}>
            {slack.place === 'channel' ? (
              <>
                Channel <code>{slack.channel}</code>
              </>
            ) : (
              <>
                Direct message with <code>{slack.owners[0]}</code>
              </>
            )}
          </div>
          <div className={styles['line']}>
            {savedEnding(settings, 'slack-bot-token') !== undefined &&
            savedEnding(settings, 'slack-app-token') !== undefined
              ? 'Bot token and app-level token set'
              : 'A token is missing'}
          </div>
          <Connected />
        </>
      }
      onOpen={() => setDraft(slackDraft(slack))}
      onSave={async () => {
        const sent = slackSection(slack, draft, slack.owners, 'slack.owners')
        return 'body' in sent ? save('slack', sent.body) : sent.refused
      }}
      fields={slackFieldKeys(draft.place)}
    >
      {(reasons) => (
        <SlackFields
          settings={settings}
          saved={slack}
          manifests={slackApp.manifests}
          draft={draft}
          change={(change) => setDraft((d) => ({ ...d, ...change }))}
          reasons={reasons}
        />
      )}
    </SettingRow>
  )
}

/** Who may answer in the coding agent session, which cannot tell one person from another. */
const SESSION_ANSWERS =
  "In your coding agent session: whoever answers through Oven Spring's MCP server in this repository. It cannot tell who that is, so an approval there is recorded as given through MCP."

/** Who the factory answers in Slack, by the place. */
const OWNERS_WHAT: Record<SlackPlace, string> = {
  channel: 'Only these Slack members can approve, answer and pause in Slack.',
  'direct-message': 'The one Slack member who can approve, answer and pause in Slack.',
}

function OwnersRow({ settings, save, slack }: SectionProps & { slack: SlackConfig | undefined }) {
  const [text, setText] = useState('')
  const session = sessionChosen(settings.config.owner.ways)
  const direct = slack?.place === 'direct-message'
  const summary = (
    <>
      {slack !== undefined && (
        <div className={styles['line']}>
          In Slack:{' '}
          {slack.owners.map((o, i) => (
            <Fragment key={o}>
              {i > 0 && ', '}
              <code>{o}</code>
            </Fragment>
          ))}
          {direct && ', in a direct message'}
        </div>
      )}
      {session && <div className={styles['line']}>{SESSION_ANSWERS}</div>}
    </>
  )
  // The session has no one to set, so the row changes only Slack's members.
  return slack === undefined ? (
    <SettingRow
      name="Who the factory answers"
      what="Who can answer and approve for you."
      summary={summary}
    />
  ) : (
    <SettingRow
      name="Who the factory answers"
      applies="Applies at once."
      what={OWNERS_WHAT[slack.place]}
      summary={summary}
      onOpen={() => setText(slack.owners.join('\n'))}
      onSave={async () => {
        if (direct && text.trim() === '') {
          return { 'slack.owners': ENTER_MEMBER }
        }
        return save('slack', {
          place: slack.place,
          channel: slack.channel ?? null,
          owners: direct ? [text.trim()] : lines(text),
          botToken: null,
          appToken: null,
        })
      }}
      fields={['slack.owners']}
    >
      {(reasons) =>
        direct ? (
          <OneMemberField
            value={text}
            onChange={setText}
            error={reasons['slack.owners']}
            hint="The one person the factory talks with in the direct message (starts with U). To let several people answer, choose a channel in the Slack row."
          />
        ) : (
          <MembersField text={text} onChange={setText} error={reasons['slack.owners']} />
        )
      }
    </SettingRow>
  )
}

/** What error notices do in each way, Slack's first; a choice of both joins its sentences. */
const NOTICES: Record<Way, { what: string; on: string; off: string }> = {
  slack: {
    what: 'A message in Slack when an error starts and when it clears.',
    on: 'One message when an error starts and one when it clears, however often it repeats in between.',
    off: 'No messages about errors.',
  },
  session: {
    what: 'Your coding agent session shows each error while it lasts.',
    on: 'Your coding agent session shows each error while it lasts.',
    off: 'Your coding agent session shows no errors.',
  },
}

function ErrorNoticesRow({ settings, save }: SectionProps) {
  const saved = settings.config.notices.errors
  const [errors, setErrors] = useState(saved)
  const chosen = WAYS.filter((way) => settings.config.owner.ways.includes(way))
  const text = (which: 'what' | 'on' | 'off'): string =>
    chosen.map((way) => NOTICES[way][which]).join(' ')
  return (
    <SettingRow
      name="Error notices"
      applies="Applies at once."
      what={text('what')}
      summary={
        saved ? (
          <b>On</b>
        ) : (
          <>
            <b>Off</b>. Errors still show on <Link to="/events">Events</Link>.
          </>
        )
      }
      onOpen={() => setErrors(saved)}
      onSave={() => save('notices', { errors })}
    >
      {() => (
        <RadioGroup
          legend="Error notices"
          value={errors ? 'on' : 'off'}
          options={[
            {
              value: 'on',
              label: (
                <>
                  <b>On</b> (default)
                </>
              ),
              hint: text('on'),
            },
            {
              value: 'off',
              label: <b>Off</b>,
              hint: `${text('off')} The Events page still shows every error.`,
            },
          ]}
          onChange={(value) => setErrors(value === 'on')}
        />
      )}
    </SettingRow>
  )
}

/** The `ways` section's field keys a refusal names, by Slack's value. */
const WAYS_FIELD: Record<SlackField, string> = {
  botToken: 'bot_token',
  appToken: 'app_token',
  channel: 'slack.channel',
  owner: 'slack.owners',
}

/** The ways being chosen, and Slack's details when they add it. */
interface WaysDraft {
  ways: Way[]
  /** Slack's place and values, when it is added with no saved connection. */
  entered: SlackValues
  /** The saved connection's place, channel, member and tokens, when it is added back. */
  kept: SlackDraft | undefined
  /** The saved members, edited with a channel. */
  members: string
}

function waysDraft(config: Config): WaysDraft {
  return {
    ways: [...config.owner.ways],
    entered: NO_SLACK,
    kept:
      config.slack === undefined || config.slack === null ? undefined : slackDraft(config.slack),
    members: config.slack?.owners.join('\n') ?? '',
  }
}

/**
 * What adding Slack asks for: nothing while Slack stays as saved. Slack chosen in a file with no
 * Slack details is added as one with no saved connection, so its details are entered here.
 */
type Adding =
  | { kind: 'no' }
  | { kind: 'kept'; saved: SlackConfig; draft: SlackDraft }
  | { kind: 'new' }

function addingOf(config: Config, draft: WaysDraft): Adding {
  if (!draft.ways.includes('slack') || chosenSlack(config) !== undefined) {
    return { kind: 'no' }
  }
  return config.slack === undefined || config.slack === null || draft.kept === undefined
    ? { kind: 'new' }
    : { kind: 'kept', saved: config.slack, draft: draft.kept }
}

/** The `ways` section the draft saves, or why it cannot be sent. */
function waysBody(config: Config, draft: WaysDraft): { body: WaysSection } | { refused: Reasons } {
  if (draft.ways.length === 0) {
    return { refused: { 'owner.ways': NONE_CHOSEN } }
  }
  const adding = addingOf(config, draft)
  switch (adding.kind) {
    case 'no':
      return { body: { ways: draft.ways, slack: null } }
    case 'kept': {
      const sent = slackSection(adding.saved, adding.draft, lines(draft.members), 'slack.owners')
      return 'body' in sent ? { body: { ways: draft.ways, slack: sent.body } } : sent
    }
    case 'new': {
      const empty = slackNeeded(draft.entered.place).filter(([f]) => draft.entered[f].trim() === '')
      if (empty.length > 0) {
        return { refused: Object.fromEntries(empty.map(([f, why]) => [WAYS_FIELD[f], why])) }
      }
      const slack = slackOf(draft.entered)
      return {
        body: {
          ways: draft.ways,
          slack: {
            place: slack.place,
            channel: slack.channel,
            owners: [slack.owner],
            botToken: slack.botToken,
            appToken: slack.appToken,
          },
        },
      }
    }
  }
}

interface WaysEditorProps {
  settings: Settings
  version: string | undefined
  slackApp: SlackApp
  draft: WaysDraft
  change: (change: Partial<WaysDraft>) => void
  reasons: Reasons
}

/** WaysChoice with what adding Slack asks for beneath Slack. */
function WaysEditor({ settings, version, slackApp, draft, change, reasons }: WaysEditorProps) {
  const adding = addingOf(settings.config, draft)
  const checks = useChecks(
    { slack: adding.kind === 'new' ? slackCheck(draft.entered) : null },
    slackApp.check
  )
  let slack: ReactNode = null
  if (adding.kind === 'kept') {
    slack = (
      <>
        <p className={styles['kept']}>
          The Slack connection you used before is kept, with its members. It is checked again when
          you save.
        </p>
        <SlackFields
          settings={settings}
          saved={adding.saved}
          manifests={slackApp.manifests}
          draft={adding.draft}
          change={(kept) => change({ kept: { ...adding.draft, ...kept } })}
          reasons={reasons}
          members={
            <MembersField
              text={draft.members}
              onChange={(members) => change({ members })}
              error={reasons['slack.owners']}
            />
          }
        />
      </>
    )
  } else if (adding.kind === 'new') {
    slack = (
      <SlackPart
        manifests={slackApp.manifests}
        values={draft.entered}
        onChange={(entered) => change({ entered })}
        errors={Object.fromEntries(
          slackNeeded(draft.entered.place).flatMap(([f]) => {
            const why = reasons[WAYS_FIELD[f]]
            return why === undefined ? [] : [[f, why]]
          })
        )}
        onLeave={() => checks.settle('slack')}
        result={checks.current('slack')}
        refused={undefined}
        onAgain={() => checks.again('slack')}
      />
    )
  }
  return (
    <WaysChoice
      ways={draft.ways}
      onChange={(ways) => change({ ways })}
      error={reasons['owner.ways']}
      version={version}
      slack={slack}
    />
  )
}

function WaysRow({ settings, save, version, slackApp }: SectionProps) {
  const saved = settings.config.owner.ways
  const [draft, setDraft] = useState(() => waysDraft(settings.config))
  const adding = addingOf(settings.config, draft)
  const checks = adding.kind !== 'no'
  const note = checks ? 'Checked before saving. Applies at once.' : 'Applies at once.'
  return (
    <SettingRow
      name="How you talk with the factory"
      what="Every decision that is yours reaches you in each way you choose."
      summary={
        <>
          {saved.includes('slack') && (
            <div className={styles['line']}>
              <b>Slack</b>
            </div>
          )}
          {saved.includes('session') && (
            <div className={styles['line']}>
              <b>Your coding agent session</b>
            </div>
          )}
        </>
      }
      checks={checks}
      applies={
        adding.kind === 'kept' ? `${note}${moving(adding.saved.place, adding.draft.place)}` : note
      }
      onOpen={() => setDraft(waysDraft(settings.config))}
      onSave={async () => {
        const sent = waysBody(settings.config, draft)
        return 'body' in sent ? save('ways', sent.body) : sent.refused
      }}
      fields={['owner.ways', ...Object.values(WAYS_FIELD)]}
    >
      {(reasons) => (
        <WaysEditor
          settings={settings}
          version={version}
          slackApp={slackApp}
          draft={draft}
          change={(change) => setDraft((d) => ({ ...d, ...change }))}
          reasons={reasons}
        />
      )}
    </SettingRow>
  )
}

export function Connections(props: SectionProps) {
  const slack = chosenSlack(props.settings.config)
  return (
    <>
      <GitHubRow {...props} />
      <TrackerRow {...props} />
      <WaysRow {...props} />
      {slack !== undefined && <SlackRow {...props} slack={slack} />}
      <ErrorNoticesRow {...props} />
      <OwnersRow {...props} slack={slack} />
    </>
  )
}

export function Agents({ settings, skills, save }: SectionProps) {
  return (
    <>
      <li className={styles['subgroup']}>
        <h3 className={styles['subgroupTitle']}>Roles</h3>
        <p className={styles['subgroupText']}>Each role runs on its own agent.</p>
      </li>
      {(['lead', 'executor', 'reviewer', 'analyzer'] as const).map((role) => (
        <RoleEditor
          key={role}
          role={role}
          config={settings.config.roles[role]}
          skills={skills}
          onSave={(section) => save('roles', section)}
        />
      ))}
      <AgentsSettings
        agents={settings.config.agents}
        available={settings.mcp}
        onSave={(agents) => save('agents', agents)}
      />
      <KeptRow settings={settings} save={save} />
      {settings.config.agreements.in_repository && (
        <>
          <FolderRow
            settings={settings}
            save={save}
            name="Working agreements folder"
            what="Where the factory keeps what it learned about its own work."
            saved={settings.config.agreements.path}
            field="agreements.path"
            change={(path) => ({ agreementsPath: path })}
            example="docs/factory/agreements"
          />
          <FolderRow
            settings={settings}
            save={save}
            name="Knowledge folder"
            what="Where the factory keeps what it learns about this product."
            saved={settings.config.knowledge.path}
            field="knowledge.path"
            change={(path) => ({ knowledgePath: path })}
            example="docs/knowledge"
          />
        </>
      )}
    </>
  )
}

type Kept = 'repository' | 'machine'

const KEPT_LABEL: Record<Kept, string> = {
  repository: 'In the repository',
  machine: 'Only on this machine',
}

/** Where the working agreements and knowledge are kept; the folder rows apply only in the repository. */
function KeptRow({ settings, save }: Pick<SectionProps, 'settings' | 'save'>) {
  const saved: Kept = settings.config.agreements.in_repository ? 'repository' : 'machine'
  const [kept, setKept] = useState(saved)
  return (
    <SettingRow
      name="Where the working agreements and knowledge are kept"
      summary={<b>{KEPT_LABEL[saved]}</b>}
      onOpen={() => setKept(saved)}
      onSave={() =>
        save('general', general(settings.config, { agreementsInRepository: kept === 'repository' }))
      }
    >
      {() => (
        <RadioGroup
          legend="Where the working agreements and knowledge are kept"
          legendHidden
          value={kept}
          options={[
            {
              value: 'repository',
              label: (
                <>
                  <b>{KEPT_LABEL.repository}</b> (default)
                </>
              ),
              hint: 'Changes reach the base branch in a pull request when you close a sprint.',
            },
            {
              value: 'machine',
              label: <b>{KEPT_LABEL.machine}</b>,
              hint: "Kept with the factory's state on this computer. Nothing is written to the repository.",
            },
          ]}
          onChange={setKept}
        />
      )}
    </SettingRow>
  )
}

function FolderRow({
  settings,
  save,
  name,
  what,
  saved,
  field,
  change,
  example,
}: Pick<SectionProps, 'settings' | 'save'> & {
  name: string
  what: string
  saved: string
  field: string
  change: (path: string) => Partial<GeneralSection>
  example: string
}) {
  const [path, setPath] = useState(saved)
  return (
    <SettingRow
      name={name}
      what={what}
      summary={<code>{saved}</code>}
      onOpen={() => setPath(saved)}
      onSave={() => save('general', general(settings.config, change(path)))}
      fields={[field]}
    >
      {(reasons) => (
        <Field
          label="Folder in the repository"
          hint={`A folder git tracks, such as ${example}.`}
          error={reasons[field]}
        >
          {(control) => (
            <input
              {...control}
              className={monoControlClass}
              value={path}
              onChange={(e) => setPath(e.target.value)}
            />
          )}
        </Field>
      )}
    </SettingRow>
  )
}

/** The categories held by path, with what each holds. */
const CATEGORIES: ReadonlyArray<{
  category: Approval
  name: string
  what: string
  example: string
}> = [
  {
    category: 'schema',
    name: 'Schema changes',
    what: 'Database migrations and schema files.',
    example: 'db/migrations/**',
  },
  {
    category: 'external-connection',
    name: 'External connections',
    what: 'A new service the product calls or is called by.',
    example: 'src/clients/**',
  },
  {
    category: 'infrastructure',
    name: 'Infrastructure',
    what: 'Deployment and hosting files.',
    example: 'terraform/**',
  },
  {
    category: 'ci',
    name: 'CI changes',
    what: 'The checks that guard merging.',
    example: '.github/workflows/**',
  },
  {
    category: 'external-contract',
    name: 'External contracts',
    what: 'Interfaces others depend on.',
    example: 'openapi/**',
  },
]

function HeldRow({
  settings,
  save,
  category,
  name,
  what,
  example,
}: SectionProps & (typeof CATEGORIES)[number]) {
  const saved = settings.config.held[category]?.paths ?? []
  const key = `held.${category}.paths`
  return (
    <LinesSetting
      name={name}
      what={what}
      none="No paths: held only when a design declares it"
      label="Path patterns, one per line"
      hint={
        <>
          <code>*</code> within a folder name, <code>**</code> across folders, such as{' '}
          <code>{example}</code>.
        </>
      }
      field={key}
      values={saved}
      onSave={(paths) => {
        const held = general(settings.config, {}).held
        return save('general', general(settings.config, { held: { ...held, [category]: paths } }))
      }}
    />
  )
}

export function Merging(props: SectionProps) {
  const { settings, save } = props
  const config = settings.config
  const [branch, setBranch] = useState(config.repo.base_branch)
  const [mergeBy, setMergeBy] = useState(config.merge.by)
  return (
    <>
      <SettingRow
        name="Base branch"
        checks
        applies="Checked on GitHub before saving."
        what="Issue branches start from it and merge into it."
        summary={<code>{config.repo.base_branch}</code>}
        onOpen={() => setBranch(config.repo.base_branch)}
        onSave={() => save('general', general(config, { baseBranch: branch }))}
        fields={['repo.base_branch']}
      >
        {(reasons) => (
          <Field label="Branch" error={reasons['repo.base_branch']}>
            {(control) => (
              <input
                {...control}
                className={controlClass}
                value={branch}
                onChange={(e) => setBranch(e.target.value)}
              />
            )}
          </Field>
        )}
      </SettingRow>
      <SettingRow
        name="Who merges"
        what="When every condition holds, who presses merge."
        summary={
          config.merge.by === 'factory' ? (
            <>
              <b>The factory</b>, once checks and every approval are in.
            </>
          ) : (
            <>
              <b>You</b>. The factory tells you when a pull request is ready.
            </>
          )
        }
        onOpen={() => setMergeBy(config.merge.by)}
        onSave={() => save('general', general(config, { mergeBy }))}
      >
        {() => (
          <RadioGroup
            legend="Who merges"
            legendHidden
            value={mergeBy}
            options={[
              {
                value: 'factory',
                label: <b>The factory</b>,
                hint: 'It merges the exact commit that passed.',
              },
              {
                value: 'owner',
                label: <b>You</b>,
                hint: 'The factory tells you when a pull request is ready.',
              },
            ]}
            onChange={setMergeBy}
          />
        )}
      </SettingRow>
      <SettingRow
        name="Always held for you"
        what="Whatever you set below, these wait for your approval before the factory merges."
        summary={
          <>
            <div className={styles['line']}>
              Changes to <code>.ovenspring/</code>, the working agreements, the knowledge,{' '}
              <code>AGENTS.md</code> or <code>CLAUDE.md</code>
            </div>
            <div className={styles['line']}>
              Anything a design said it adds: schema, external connections, infrastructure, CI or
              external contracts
            </div>
          </>
        }
      />
      <PersonReviews {...props} />
      <ReviewBots {...props} />
      <li className={styles['subgroup']}>
        <h3 className={styles['subgroupTitle']}>
          Also held when a pull request changes these files
        </h3>
        <p className={styles['subgroupText']}>Even if no design said so.</p>
        <ul className={styles['rows']}>
          {CATEGORIES.map((c) => (
            <HeldRow key={c.category} {...props} {...c} />
          ))}
        </ul>
      </li>
      {config.merge.by === 'owner' && (
        <li className={styles['subgroupText']}>
          You merge every pull request yourself, so nothing is held separately.
        </li>
      )}
    </>
  )
}

function PersonReviews({ settings, save }: SectionProps) {
  const config = settings.config
  return (
    <PersonReviewsRow
      what={
        config.merge.by === 'factory'
          ? 'Each waits for your approval before the factory merges it.'
          : 'The ready-to-merge message names each, so you know where to look.'
      }
      saved={config.person_reviews}
      onSave={(personReviews) => save('general', general(config, { personReviews }))}
    />
  )
}

function ReviewBots({ settings, save }: SectionProps) {
  const saved = settings.config.review.bots
  return (
    <LinesSetting
      name="Review bots"
      what="Agents answer comments only from these bots and accounts with write access."
      none="None: only accounts with write access are answered"
      label="Bot accounts, one per line"
      hint={
        <>
          As GitHub shows the author, such as <code>ai-reviewer[bot]</code>.
        </>
      }
      field="review.bots"
      values={saved}
      onSave={(bots) => save('review', { bots })}
    />
  )
}

function Denied({ settings, save }: SectionProps) {
  const saved = settings.config.guard.deny
  return (
    <LinesSetting
      name="Denied commands"
      what="Agents are stopped when they try to run these."
      before={
        <div className={styles['always']}>
          Always denied:{' '}
          {settings.alwaysDenied.map((d, i) => (
            <Fragment key={d.text}>
              {i > 0 && (i === settings.alwaysDenied.length - 1 ? ', and ' : ', ')}
              {d.kind === 'command' ? <code>{d.text}</code> : d.text}
            </Fragment>
          ))}
          .
        </div>
      }
      none="None of your own"
      label="Your denied commands, one pattern per line"
      hint={
        <>
          <code>*</code> matches any text. Each command of a chained line is checked on its own.
          This catches mistakes. To keep agents out of production, keep production credentials off
          this computer.
        </>
      }
      field="guard.deny"
      values={saved}
      onSave={(deny) => save('guard', { deny })}
    />
  )
}

export function Safety(props: SectionProps) {
  const { settings, save } = props
  const limits = settings.config.limits
  const [atOnce, setAtOnce] = useState(String(limits.issues_at_once))
  const [review, setReview] = useState(String(limits.review_rounds ?? ''))
  const [fix, setFix] = useState(String(limits.fix_ci_rounds ?? ''))
  const [escalation, setEscalation] = useState(String(limits.escalation ?? ''))
  const rounds = (v: number | null | undefined) =>
    v == null ? <span className={styles['muted']}>no limit</span> : v
  const saveLimits = (change: Partial<Limits>): Promise<Reasons> =>
    save('limits', { ...limits, ...change })
  return (
    <>
      <Denied {...props} />
      <SettingRow
        name="Issues at once"
        what="How many issues are under way at the same time; the others wait to start."
        summary={<b>{limits.issues_at_once}</b>}
        onOpen={() => setAtOnce(String(limits.issues_at_once))}
        onSave={async () => {
          const n = count(atOnce, false)
          return n === 'invalid' || n === null
            ? { 'limits.issues_at_once': 'Enter a whole number.' }
            : saveLimits({ issues_at_once: n })
        }}
        fields={['limits.issues_at_once']}
      >
        {(reasons) => (
          <Field
            label="Issues at once"
            hint="1 or more. More finishes sooner and uses your agents' plans faster."
            error={reasons['limits.issues_at_once']}
          >
            {(control) => (
              <input
                {...control}
                className={`${controlClass} ${styles['number']}`}
                inputMode="numeric"
                value={atOnce}
                onChange={(e) => setAtOnce(e.target.value)}
              />
            )}
          </Field>
        )}
      </SettingRow>
      <SettingRow
        name="Round limits"
        what="The lead steps in after this many review rounds or CI fixes."
        summary={
          <>
            <div className={styles['line']}>Review rounds: {rounds(limits.review_rounds)}</div>
            <div className={styles['line']}>CI fixes: {rounds(limits.fix_ci_rounds)}</div>
          </>
        }
        onOpen={() => {
          setReview(String(limits.review_rounds ?? ''))
          setFix(String(limits.fix_ci_rounds ?? ''))
        }}
        onSave={async () => {
          const r = count(review, true)
          const f = count(fix, true)
          if (r === 'invalid' || f === 'invalid') {
            return { request: 'Enter a whole number, or leave it empty for no limit.' }
          }
          return saveLimits({ review_rounds: r, fix_ci_rounds: f })
        }}
      >
        {() => (
          <>
            <Field label="Review rounds" hint="Empty for no limit.">
              {(control) => (
                <input
                  {...control}
                  className={`${controlClass} ${styles['number']}`}
                  inputMode="numeric"
                  value={review}
                  onChange={(e) => setReview(e.target.value)}
                />
              )}
            </Field>
            <Field label="CI fixes" hint="Empty for no limit.">
              {(control) => (
                <input
                  {...control}
                  className={`${controlClass} ${styles['number']}`}
                  inputMode="numeric"
                  value={fix}
                  onChange={(e) => setFix(e.target.value)}
                />
              )}
            </Field>
          </>
        )}
      </SettingRow>
      <SettingRow
        name="Escalation"
        what="The lead asks you when the same work is sent back this many times."
        summary={limits.escalation ?? <span className={styles['muted']}>off</span>}
        onOpen={() => setEscalation(String(limits.escalation ?? ''))}
        onSave={async () => {
          const n = count(escalation, true)
          return n === 'invalid'
            ? { 'limits.escalation': 'Enter a whole number, or leave it empty to turn it off.' }
            : saveLimits({ escalation: n })
        }}
        fields={['limits.escalation']}
      >
        {(reasons) => (
          <Field
            label="Escalation"
            hint="1 or more. Empty to turn it off."
            error={reasons['limits.escalation']}
          >
            {(control) => (
              <input
                {...control}
                className={`${controlClass} ${styles['number']}`}
                inputMode="numeric"
                value={escalation}
                onChange={(e) => setEscalation(e.target.value)}
              />
            )}
          </Field>
        )}
      </SettingRow>
    </>
  )
}

const RUN_LABELS = [
  ['Prepare', 'setup'],
  ['Start', 'start'],
  ['Ready when this answers', 'ready'],
] as const

/** How the product runs: the commands each issue's copy starts with, or nothing to run. */
export function Product({ settings, save }: SectionProps) {
  const app = settings.config.app
  const [draft, setDraft] = useState<RunDraft>(() => runDraft(app, app.nothing_to_run === true))
  return (
    <SettingRow
      name="Commands"
      checks
      applies="Starts the product once to check. Applies from the next start."
      what="Checked by starting the product once."
      summary={
        app.nothing_to_run === true ? (
          <>
            <b>Nothing to run.</b>{' '}
            <span className={styles['muted']}>
              Agents check their changes with the tests only, and there is no preview.
            </span>
          </>
        ) : (
          RUN_LABELS.flatMap(([label, key]) => {
            const command = app[key]
            return command == null
              ? []
              : [
                  <div key={key} className={styles['line']}>
                    {label}: <code>{command}</code>
                  </div>,
                ]
          })
        )
      }
      onOpen={() => setDraft(runDraft(app, app.nothing_to_run === true))}
      onSave={() => save('app', runRequest(draft))}
      fields={['start', 'check']}
    >
      {(reasons) => (
        <RunChoice
          draft={draft}
          onChange={setDraft}
          startError={reasons['start']}
          status={
            reasons['check'] === undefined ? undefined : (
              <>
                <p className={styles['refused']} role="alert">
                  Did not start. What it printed last:
                </p>
                <pre className={styles['out']}>{reasons['check']}</pre>
              </>
            )
          }
        />
      )}
    </SettingRow>
  )
}
