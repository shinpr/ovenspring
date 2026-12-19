// The fixture API the e2e suites run the production bundle against, and how they compare it with a
// prototype. The fixtures are typed by the server's generated types, so they are sent as they are.

import type { Page, Route } from '@playwright/test'
import type { SettingsBodies } from '../src/api/client.ts'
import type {
  Config,
  EndedSprint,
  IssueDetail,
  LaunchDetail,
  LaunchRow,
  Overview,
  Settings,
  SetupState,
  SetupStep,
  SlackPlace,
  VersionState,
  Way,
} from '../src/api/types.gen.ts'
import { EVENTS, type EventsFixture, eventsPage } from '../src/fixtures/events.ts'
import { ended, inReview, running, runs } from '../src/fixtures/issue.ts'
import { NOW, working } from '../src/fixtures/overview.ts'
import { settings, skills } from '../src/fixtures/settings.ts'
import { started } from '../src/fixtures/setup.ts'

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
  /** Expected settings PUTs in order, with the changes subsequent reads need to see. */
  saves: readonly {
    section: keyof SettingsBodies
    errors?: Record<string, string>
    config?: Partial<Config>
    held?: Settings['held']
  }[]
  /** The setup step the repository is at; each step's save moves it to the next. */
  step: SetupStep
  /** Why the configuration cannot be used, as setup and the overview both report it. */
  configError: string | null
  /** The version running, and a newer one to move to. */
  version: VersionState
  /** Every recorded line, read again at each request, so a test can add lines as it runs. */
  events: EventsFixture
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

// Hold one request until the intermediate UI has been observed, even if the test runs slowly.
export async function whilePending(
  page: Page,
  path: string,
  exercise: (arrived: Promise<void>) => Promise<void>,
  answer?: Fulfilled
): Promise<void> {
  let notify = (): void => {}
  let release = (): void => {}
  const arrived = new Promise<void>((resolve) => {
    notify = resolve
  })
  const gate = new Promise<void>((resolve) => {
    release = resolve
  })
  await page.route(
    `**/api/v1${path}`,
    async (route) => {
      notify()
      await gate
      if (answer === undefined) {
        await route.fallback()
      } else {
        await route.fulfill(answer)
      }
    },
    { times: 1 }
  )
  try {
    await exercise(arrived)
  } finally {
    release()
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
 * Answers `/api/v1/**` from fixtures and records every request the app sends. Saved goals and
 * settings persist across navigation and reloads.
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
    saves: [],
    step: 'done',
    configError: null,
    version: { running: '0.1.0', update: null },
    events: EVENTS.open,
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
  const saves = [...f.saves]
  const saveSettings = (path: string): Fulfilled => {
    const next = saves[0]
    if (!next || path !== `/settings/${next.section}`) {
      return { status: 404, json: { errors: { request: `Unexpected PUT ${path}` } } }
    }
    saves.shift()
    if (next.errors) {
      return { status: 400, json: { errors: next.errors } }
    }
    f.settings = {
      ...f.settings,
      config: { ...f.settings.config, ...next.config },
      held: next.held ?? f.settings.held,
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
    await route.fulfill(saveSettings(path))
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
    if (request.method() === 'PUT') {
      await write(route, path, body)
    } else {
      await route.fulfill(read(path, url.searchParams, body))
    }
  })
  return sent
}
