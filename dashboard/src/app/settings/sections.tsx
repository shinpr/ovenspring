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
  NO_SLACK,
  ResultLine,
  SLACK_NEEDED,
  type SlackField,
  SlackPart,
  type SlackValues,
  slackCheck,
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
  /** The Slack app manifest, as the owner pastes it. */
  manifest: string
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

interface SlackFieldsProps {
  settings: Settings
  channel: string
  onChannel: (value: string) => void
  bot: string
  onBot: (value: string) => void
  app: string
  onApp: (value: string) => void
  reasons: Reasons
}

/** Slack's channel and tokens, as the Slack row edits them; a saved token is replaced on request. */
function SlackFields({
  settings,
  channel,
  onChannel,
  bot,
  onBot,
  app,
  onApp,
  reasons,
}: SlackFieldsProps) {
  return (
    <>
      <Field
        label="Channel ID"
        hint="At the bottom of the channel's details (starts with C). Invite the app to the channel first."
        error={reasons['slack.channel']}
      >
        {(control) => (
          <input
            {...control}
            className={controlClass}
            value={channel}
            onChange={(e) => onChannel(e.target.value)}
          />
        )}
      </Field>
      <SecretSetting
        label="Bot token"
        help={
          <>
            Slack app → OAuth &amp; Permissions → Bot User OAuth Token (<code>xoxb-</code>).
          </>
        }
        saved={savedEnding(settings, 'slack-bot-token')}
        value={bot}
        onChange={onBot}
        error={reasons['bot_token']}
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
        value={app}
        onChange={onApp}
        error={reasons['app_token']}
      />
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

function SlackRow({ settings, save, slack }: SectionProps & { slack: SlackConfig }) {
  const [channel, setChannel] = useState(slack.channel)
  const [bot, setBot] = useState('')
  const [app, setApp] = useState('')
  return (
    <SettingRow
      name="Slack"
      checks
      applies="Checked before saving."
      what="Where decisions reach you in Slack, and where you talk with the lead."
      summary={
        <>
          <div className={styles['line']}>
            Channel <code>{slack.channel}</code>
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
      onOpen={() => {
        setChannel(slack.channel)
        setBot('')
        setApp('')
      }}
      onSave={() =>
        save('slack', {
          channel,
          owners: slack.owners,
          botToken: bot === '' ? null : bot,
          appToken: app === '' ? null : app,
        })
      }
      fields={['slack.channel']}
    >
      {(reasons) => (
        <SlackFields
          settings={settings}
          channel={channel}
          onChannel={setChannel}
          bot={bot}
          onBot={setBot}
          app={app}
          onApp={setApp}
          reasons={reasons}
        />
      )}
    </SettingRow>
  )
}

/** Who may answer in the coding agent session, which cannot tell one person from another. */
const SESSION_ANSWERS =
  "In your coding agent session: whoever answers through Oven Spring's MCP server in this repository. It cannot tell who that is, so an approval there is recorded as given through MCP."

function OwnersRow({ settings, save, slack }: SectionProps & { slack: SlackConfig | undefined }) {
  const [text, setText] = useState('')
  const session = sessionChosen(settings.config.owner.ways)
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
      what="Only these Slack members can approve, answer and pause in Slack."
      summary={summary}
      onOpen={() => setText(slack.owners.join('\n'))}
      onSave={() =>
        save('slack', {
          channel: slack.channel,
          owners: lines(text),
          botToken: null,
          appToken: null,
        })
      }
      fields={['slack.owners']}
    >
      {(reasons) => <MembersField text={text} onChange={setText} error={reasons['slack.owners']} />}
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
  /** Slack's four values, when it is added with no saved connection. */
  entered: SlackValues
  /** The saved connection's channel, tokens and members, when it is added back. */
  channel: string
  bot: string
  app: string
  members: string
}

function waysDraft(config: Config): WaysDraft {
  return {
    ways: [...config.owner.ways],
    entered: NO_SLACK,
    channel: config.slack?.channel ?? '',
    bot: '',
    app: '',
    members: config.slack?.owners.join('\n') ?? '',
  }
}

/**
 * What adding Slack asks for: nothing while Slack stays as saved. Slack chosen in a file with no
 * Slack details is added as one with no saved connection, so its details are entered here.
 */
type Adding = 'no' | 'kept' | 'new'

function addingOf(config: Config, draft: WaysDraft): Adding {
  if (!draft.ways.includes('slack') || chosenSlack(config) !== undefined) {
    return 'no'
  }
  return config.slack === undefined || config.slack === null ? 'new' : 'kept'
}

/** The `ways` section the draft saves, or why it cannot be sent. */
function waysBody(config: Config, draft: WaysDraft): { body: WaysSection } | { refused: Reasons } {
  if (draft.ways.length === 0) {
    return { refused: { 'owner.ways': NONE_CHOSEN } }
  }
  switch (addingOf(config, draft)) {
    case 'no':
      return { body: { ways: draft.ways, slack: null } }
    case 'kept':
      return {
        body: {
          ways: draft.ways,
          slack: {
            channel: draft.channel.trim(),
            owners: lines(draft.members),
            botToken: draft.bot === '' ? null : draft.bot,
            appToken: draft.app === '' ? null : draft.app,
          },
        },
      }
    case 'new': {
      const empty = SLACK_NEEDED.filter(([f]) => draft.entered[f].trim() === '')
      if (empty.length > 0) {
        return { refused: Object.fromEntries(empty.map(([f, why]) => [WAYS_FIELD[f], why])) }
      }
      const slack = slackOf(draft.entered)
      return {
        body: {
          ways: draft.ways,
          slack: {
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
    { slack: adding === 'new' ? slackCheck(draft.entered) : null },
    slackApp.check
  )
  let slack: ReactNode = null
  if (adding === 'kept') {
    slack = (
      <>
        <p className={styles['kept']}>
          The Slack connection you used before is kept, with its members. It is checked again when
          you save.
        </p>
        <SlackFields
          settings={settings}
          channel={draft.channel}
          onChannel={(channel) => change({ channel })}
          bot={draft.bot}
          onBot={(bot) => change({ bot })}
          app={draft.app}
          onApp={(app) => change({ app })}
          reasons={reasons}
        />
        <MembersField
          text={draft.members}
          onChange={(members) => change({ members })}
          error={reasons['slack.owners']}
        />
      </>
    )
  } else if (adding === 'new') {
    slack = (
      <SlackPart
        manifest={slackApp.manifest}
        values={draft.entered}
        onChange={(name, value) => change({ entered: { ...draft.entered, [name]: value } })}
        errors={Object.fromEntries(
          SLACK_NEEDED.flatMap(([f]) => {
            const why = reasons[WAYS_FIELD[f]]
            return why === undefined ? [] : [[f, why]]
          })
        )}
        onLeave={() => checks.settle('slack')}
        result={
          <ResultLine
            result={checks.current('slack')}
            refused={undefined}
            onAgain={() => checks.again('slack')}
          />
        }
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
  const checks = addingOf(settings.config, draft) !== 'no'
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
      applies={checks ? 'Checked before saving. Applies at once.' : 'Applies at once.'}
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
