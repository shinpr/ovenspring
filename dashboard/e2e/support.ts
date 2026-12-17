// The fixture API the e2e suites run the production bundle against, and how they compare it with a
// prototype. The fixtures are typed by the server's generated types, so they are sent as they are.

import type { Page, Route } from '@playwright/test'
import type {
  Cli,
  Config,
  Credential,
  EndedSprint,
  HeldCredential,
  IssueDetail,
  LaunchDetail,
  LaunchRow,
  Overview,
  RoleConfig,
  Roles,
  Settings,
  SetupState,
  SetupStep,
  SlackConfig,
  SlackPlace,
  VersionState,
  Way,
} from '../src/api/types.gen.ts'
import { EVENTS, type EventsFixture, eventsPage } from '../src/fixtures/events.ts'
import { ended, inReview, running, runs } from '../src/fixtures/issue.ts'
import { NOW, working } from '../src/fixtures/overview.ts'
import { settings, skills } from '../src/fixtures/settings.ts'
import { started } from '../src/fixtures/setup.ts'
import { ROLES } from '../src/lib/settings.ts'

export interface Fixtures {
  /** The overview, or `null` for a factory that does not answer. */
  overview: Overview | null
  /** The issue as `/issues/<key>` answers it, without a sprint. */
  issue: IssueDetail
  /** Runs of the same key, by the sprint `/issues/<key>?sprint=<id>` names. */
  issueRuns: Record<string, IssueDetail>
  /** The kept prototype pages of the issue, by the sprint of the run that made them. */
  prototypes: Record<string, string>
  launches: LaunchRow[]
  /** The sprint of each launch, by id; a launch left out is the running sprint's. */
  launchSprints: Record<string, string>
  ended: EndedSprint[]
  /** What `/sprints?current=true` answers: the current sprint first, then the ended ones. */
  records: EndedSprint[]
  launch: LaunchDetail
  settings: Settings
  /** What the first save of a settings section answers; a section left out, or saved again, saves. */
  refuse: Record<string, Record<string, string>>
  /** The setup step the repository is at; each step's save moves it to the next. */
  step: SetupStep
  /** Why the configuration cannot be used, as setup and the overview both report it. */
  configError: string | null
  /** The version running, and a newer one to move to. */
  version: VersionState
  /** Every recorded line, read again at each request, so a test can add lines as it runs. */
  events: EventsFixture
  /** How long an answer waits, by path with its query, or by path alone, in milliseconds. */
  delay: Record<string, number>
  /** Paths a read fails on, as a server that cannot read them answers. */
  unreadable: string[]
  /** The browser's clock, fixed. */
  now: Date
}

type Fulfilled = Parameters<Route['fulfill']>[0]

export interface Sent {
  method: string
  /** Path and query under `/api/v1`. */
  path: string
  body: unknown
}

/** The ways a save sends, as the server reads them. */
function waysOf(body: unknown): Way[] {
  const sent = typeof body === 'object' && body !== null && 'ways' in body ? body.ways : []
  return Array.isArray(sent) ? sent.filter((w): w is Way => w === 'slack' || w === 'session') : []
}

/** The Slack connection a `slack` part sends; undefined when it sends none. */
function slackOf(sent: unknown): SlackConfig | undefined {
  const place = field(sent, 'place')
  const owners = field(sent, 'owners')
  if (place === undefined || !Array.isArray(owners)) {
    return undefined
  }
  return {
    place: place === 'direct-message' ? 'direct-message' : 'channel',
    channel: textOf(field(sent, 'channel')),
    owners: owners.map(String),
  }
}

const countOf = (value: unknown): number | null => (typeof value === 'number' ? value : null)

/**
 * The configuration after a settings save, as the server writes each task's section, so the
 * settings answered from then on carry it.
 */
function savedConfig(config: Config, path: string, body: unknown): Config {
  switch (path) {
    case '/settings/role-edits':
      return { ...config, roles: { ...config.roles, ...rolesOf(body) } }
    case '/settings/access':
      return { ...config, ...accessOf(body) }
    case '/settings/limits':
      return {
        ...config,
        limits: {
          issues_at_once: countOf(field(body, 'issues_at_once')) ?? config.limits.issues_at_once,
          review_rounds: countOf(field(body, 'review_rounds')),
          fix_ci_rounds: countOf(field(body, 'fix_ci_rounds')),
          escalation: countOf(field(body, 'escalation')),
        },
      }
    case '/settings/merging':
      return { ...config, ...mergingOf(body) }
    case '/settings/storage': {
      const inRepository = field(body, 'agreementsInRepository') === true
      return {
        ...config,
        agreements: {
          in_repository: inRepository,
          path: textOf(field(body, 'agreementsPath')) ?? config.agreements.path,
        },
        knowledge: { path: textOf(field(body, 'knowledgePath')) ?? config.knowledge.path },
      }
    }
    case '/settings/app':
      return {
        ...config,
        app:
          field(body, 'runs') === 'nothing'
            ? { nothing_to_run: true }
            : {
                setup: textOf(field(body, 'setup')),
                start: textOf(field(body, 'start')),
                ready: textOf(field(body, 'ready')),
              },
      }
    case '/settings/connections': {
      const tracker = field(body, 'tracker')
      if (tracker === null || tracker === undefined) {
        return config
      }
      const linear = field(tracker, 'kind') === 'linear'
      return {
        ...config,
        tracker: {
          kind: linear ? 'linear' : 'github',
          team: linear ? textOf(field(tracker, 'team')) : null,
          filter: textOf(field(tracker, 'filter')),
          depth: countOf(field(tracker, 'depth')) ?? config.tracker.depth,
        },
      }
    }
    case '/settings/communication':
      return {
        ...config,
        owner: { ways: waysOf(body) },
        notices: { errors: field(field(body, 'notices'), 'errors') === true },
        slack: slackOf(field(body, 'slack')) ?? config.slack ?? null,
      }
    default:
      return config
  }
}

/** Who merges, the base branch, held paths, the kinds a person reviews and the review bots a
 * `merging` save sends. */
function mergingOf(
  body: unknown
): Pick<Config, 'repo' | 'merge' | 'held' | 'person_reviews' | 'review'> {
  const held = field(body, 'held')
  const kinds = field(body, 'personReviews')
  return {
    repo: { base_branch: textOf(field(body, 'baseBranch')) ?? '' },
    merge: { by: field(body, 'mergeBy') === 'owner' ? 'owner' : 'factory' },
    held: Object.fromEntries(
      Object.entries(typeof held === 'object' && held !== null ? held : {}).flatMap(
        ([category, sent]) => {
          const paths = texts(sent)
          return paths.length === 0 ? [] : [[category, { paths }]]
        }
      )
    ),
    person_reviews: Object.fromEntries(
      typeof kinds === 'object' && kinds !== null
        ? Object.entries(kinds).map(([name, what]) => [name, String(what)])
        : []
    ),
    review: { bots: texts(field(body, 'bots')) },
  }
}

/** Where each token a save can send is found in its body, by the credential it replaces. */
const TOKENS: ReadonlyArray<[Credential, string, string]> = [
  ['github-token', 'github', 'githubToken'],
  ['linear-api-key', 'tracker', 'apiKey'],
  ['slack-bot-token', 'slack', 'botToken'],
  ['slack-app-token', 'slack', 'appToken'],
]

/** The credentials held after a save, named by how each token sent ends, as the server names them. */
function heldAfter(held: readonly HeldCredential[], body: unknown): HeldCredential[] {
  return TOKENS.reduce<HeldCredential[]>(
    (now, [credential, group, key]) => {
      const token = field(field(body, group), key)
      return typeof token === 'string'
        ? [
            ...now.filter((h) => h.credential !== credential),
            { credential, ending: token.slice(-4) },
          ]
        : now
    },
    [...held]
  )
}

/** A field of a sent body; undefined when the body has none. */
const field = (body: unknown, key: string): unknown =>
  typeof body === 'object' && body !== null ? Reflect.get(body, key) : undefined

const texts = (value: unknown): string[] => (Array.isArray(value) ? value.map(String) : [])

const textOf = (value: unknown): string | null => (typeof value === 'string' ? value : null)

const CLIS: readonly Cli[] = ['claude', 'codex', 'opencode', 'agy']

/** The roles a `role-edits` save sends, as the configuration keeps them. */
function rolesOf(body: unknown): Partial<Roles> {
  const sent = field(body, 'roles')
  return Object.fromEntries(
    (Array.isArray(sent) ? sent : []).flatMap((entry: unknown) => {
      const role = ROLES.find((r) => r === field(entry, 'role'))
      const cli = CLIS.find((c) => c === field(entry, 'cli'))
      if (role === undefined || cli === undefined) {
        return []
      }
      const config: RoleConfig = {
        cli,
        model: textOf(field(entry, 'model')),
        effort: textOf(field(entry, 'effort')),
        skills: texts(field(entry, 'skills')),
        append: textOf(field(entry, 'append')) ?? '',
      }
      return [[role, config]]
    })
  )
}

/** The shared agent settings and denied commands an `access` save sends. */
function accessOf(body: unknown): Pick<Config, 'agents' | 'guard'> {
  const agents = field(body, 'agents')
  return {
    agents: {
      permissions: field(agents, 'permissions') === 'bypass' ? 'bypass' : 'auto',
      mcp: texts(field(agents, 'mcp')),
    },
    guard: { deny: texts(field(field(body, 'guard'), 'deny')) },
  }
}

/** Slack's check, as the server answers it for each place; the member's name is Slack's. */
const SLACK_FOUND: Record<SlackPlace, string> = {
  channel: 'Connected.',
  'direct-message': 'Connected as Oven Spring. It talks with Mia Lindqvist in a direct message.',
}

function slackFound(body: unknown): string {
  const direct =
    typeof body === 'object' && body !== null && 'place' in body && body.place === 'direct-message'
  return SLACK_FOUND[direct ? 'direct-message' : 'channel']
}

/** Waits as long as `delay` holds the request back, by its path with its query or by its path. */
async function delayed(delay: Fixtures['delay'], path: string, search: string): Promise<void> {
  const wait = delay[`${path}${search}`] ?? delay[path] ?? 0
  if (wait > 0) {
    await new Promise((resolve) => setTimeout(resolve, wait))
  }
}

/** A kept prototype page, as the server selects and serves the copy: the working run's, or only
 * the one the sprint names. */
function prototypeOf(f: Fixtures, sprint: string | null): Fulfilled {
  const html = f.prototypes[sprint ?? f.issue.sprint ?? '']
  return html === undefined
    ? { status: 404, contentType: 'text/plain', body: 'No prototype.' }
    : {
        headers: {
          'content-security-policy': "sandbox allow-scripts allow-forms; form-action 'none'",
          'x-content-type-options': 'nosniff',
        },
        contentType: 'text/html; charset=utf-8',
        body: html,
      }
}

/** The masked records of `scope` as the server names their file: one line, enough to save. */
function exportOf(scope: string): Fulfilled {
  const [kind, id] = scope.split(':')
  if (id === undefined || (kind !== 'sprint' && kind !== 'issue')) {
    return { status: 400, json: { errors: { scope: 'Ask for `sprint:<id>` or `issue:<key>`.' } } }
  }
  const name = kind === 'sprint' ? `sprint-${id}` : id
  return {
    headers: { 'content-disposition': `attachment; filename="ovenspring-${name}.jsonl"` },
    contentType: 'application/x-ndjson',
    body: `${JSON.stringify({ type: 'event', scope })}\n`,
  }
}

/**
 * Answers `/api/v1/**` from fixtures and records every request the app sends. A saved goal and a
 * saved Error notices choice are served back from then on, as the server would.
 */
export async function serve(page: Page, given: Partial<Fixtures> = {}): Promise<Sent[]> {
  const f: Fixtures = {
    overview: working,
    issue: inReview,
    issueRuns: {},
    prototypes: {},
    launches: runs,
    launchSprints: {},
    ended,
    records: given.ended ?? ended,
    launch: running,
    settings,
    refuse: {},
    step: 'done',
    configError: null,
    version: { running: '0.1.0', update: null },
    events: EVENTS.open,
    delay: {},
    unreadable: [],
    now: NOW,
    ...given,
  }
  let goal = f.overview?.goal ?? ''
  let step = f.step
  // As the server reads them once Connect has saved a configuration.
  let ways: Way[] | null = step === 'connect' ? null : [...f.settings.config.owner.ways]
  const setup = (): SetupState => ({
    step,
    repository: 'storefront',
    origin: 'acme/storefront',
    error: f.configError,
    slackManifests: { channel: '{}', directMessage: '{}' },
    slackPlace: ways?.includes('slack') ? (f.settings.config.slack?.place ?? null) : null,
    ways,
    run: step === 'run' ? started : null,
  })
  const NEXT: Record<string, SetupStep> = { '/setup': 'run', '/setup/run': 'goal', '/goal': 'done' }
  const sent: Sent[] = []
  const answers: Record<string, (query: URLSearchParams, body: unknown) => unknown> = {
    '/setup': setup,
    '/setup/check': (_query, body) => ({ found: slackFound(body) }),
    [`/issues/${f.issue.key}`]: (query) => {
      const sprint = query.get('sprint')
      // As the server selects a run: the working one, or the one the sprint names.
      return sprint === null || sprint === f.issue.sprint ? f.issue : f.issueRuns[sprint]
    },
    // The server accepts a cancel with no answer of its own; the request is what the tests read.
    [`/issues/${f.issue.key}/cancel`]: () => ({}),
    '/sprints': (query) => (query.get('current') === 'true' ? f.records : f.ended),
    '/launches': (query) => {
      const issue = query.get('issue')
      const sprint = query.get('sprint')
      const sprintOf = (r: LaunchRow) => f.launchSprints[r.id] ?? f.overview?.sprint?.id
      return f.launches.filter(
        (r) => (issue === null || r.issue === issue) && (sprint === null || sprintOf(r) === sprint)
      )
    },
    [`/launches/${f.launch.id}`]: () => f.launch,
    '/settings': () => f.settings,
    '/skills': () => skills,
    '/version': () => f.version,
    '/events': (query) => eventsPage(f.events, query),
  }
  const refused = new Set<string>()
  /** A settings save: its section's first save refused as `refuse` says, else the saved settings. */
  const saveSettings = (path: string, body: unknown): Fulfilled => {
    const section = path.replace('/settings/', '')
    const refusal = f.refuse[section]
    if (refusal !== undefined && !refused.has(section)) {
      refused.add(section)
      return { status: 400, json: { errors: refusal } }
    }
    f.settings = {
      ...f.settings,
      config: savedConfig(f.settings.config, path, body),
      held: heldAfter(f.settings.held, body),
    }
    return { json: f.settings }
  }
  const write = async (route: Route, path: string, body: unknown): Promise<void> => {
    const next = NEXT[path]
    if (next !== undefined && step !== 'done') {
      step = next
    }
    if (path === '/setup') {
      ways = waysOf(body)
    }
    if (path === '/setup' || path === '/setup/run') {
      await route.fulfill({ json: setup() })
      return
    }
    if (path === '/goal') {
      goal = typeof body === 'object' && body !== null && 'text' in body ? String(body.text) : ''
      await route.fulfill({ json: { goal } })
      return
    }
    await route.fulfill(saveSettings(path, body))
  }
  /** Reads answered with a body of their own rather than JSON: a kept prototype, an export. */
  const files: Record<string, (query: URLSearchParams) => Fulfilled> = {
    [`/issues/${f.issue.key}/prototype`]: (query) => prototypeOf(f, query.get('sprint')),
    '/export': (query) => exportOf(query.get('scope') ?? ''),
  }
  /** What a read answers: its fixture, or 500 for a path it cannot read, 404 for one it lacks. */
  const read = (path: string, query: URLSearchParams, body: unknown): Fulfilled => {
    if (f.unreadable.includes(path)) {
      return {
        status: 500,
        json: { errors: { request: 'The factory could not read its records.' } },
      }
    }
    if (path === '/overview') {
      return f.overview === null
        ? { status: 500, json: { errors: { request: 'down' } } }
        : {
            json: {
              ...f.overview,
              goal,
              // As the server does: an unusable configuration is the factory's state.
              status:
                f.configError === null
                  ? f.overview.status
                  : {
                      ...f.overview.status,
                      state: 'settings-not-applied',
                      configError: f.configError,
                    },
            },
          }
    }
    const file = files[path]
    if (file !== undefined) {
      return file(query)
    }
    const answer = answers[path]?.(query, body)
    return answer === undefined
      ? { status: 404, json: { errors: { request: 'No such fixture.' } } }
      : { json: answer }
  }
  await page.clock.setFixedTime(f.now)
  await page.route('**/api/v1/**', async (route: Route) => {
    const request = route.request()
    const url = new URL(request.url())
    const path = url.pathname.replace('/api/v1', '')
    const body: unknown = request.postDataJSON()
    sent.push({ method: request.method(), path: `${path}${url.search}`, body })
    await delayed(f.delay, path, url.search)
    if (request.method() === 'PUT') {
      await write(route, path, body)
    } else {
      await route.fulfill(read(path, url.searchParams, body))
    }
  })
  return sent
}
