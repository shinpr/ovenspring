// The fixture API the e2e suites run the production bundle against, and how they compare it with a
// prototype. The fixtures are typed by the server's generated types, so they are sent as they are.

import { expect, type Locator, type Page, type Route } from '@playwright/test'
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

export interface Fixtures {
  /** The overview, or `null` for a factory that does not answer. */
  overview: Overview | null
  /** The issue as `/issues/<key>` answers it, without a sprint. */
  issue: IssueDetail
  /** Runs of the same key, by the sprint `/issues/<key>?sprint=<id>` names. */
  issueRuns: Record<string, IssueDetail>
  launches: LaunchRow[]
  /** The sprint of each launch, by id; a launch left out is the running sprint's. */
  launchSprints: Record<string, string>
  ended: EndedSprint[]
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
  /** The browser's clock, fixed. */
  now: Date
}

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

/** The Slack connection a `slack` save, or the `slack` part of a `ways` save, sends. */
function slackOf(body: unknown, path: string): SlackConfig | undefined {
  const sent: unknown =
    path === '/settings/ways' && typeof body === 'object' && body !== null && 'slack' in body
      ? body.slack
      : body
  if (typeof sent !== 'object' || sent === null || !('place' in sent) || !('owners' in sent)) {
    return undefined
  }
  const channel = 'channel' in sent && typeof sent.channel === 'string' ? sent.channel : null
  return {
    place: sent.place === 'direct-message' ? 'direct-message' : 'channel',
    channel,
    owners: Array.isArray(sent.owners) ? sent.owners.map(String) : [],
  }
}

/**
 * The configuration after a settings save, with a saved Error notices choice, saved ways, a saved
 * Slack connection and where the agreements are kept, so the settings answered from then on carry them.
 */
function savedConfig(config: Config, path: string, body: unknown): Config {
  const sent = typeof body === 'object' && body !== null ? body : {}
  let saved = config
  if (path === '/settings/notices') {
    saved = { ...saved, notices: { errors: 'errors' in sent && sent.errors === true } }
  }
  if (path === '/settings/general') {
    const in_repository = 'agreementsInRepository' in sent && sent.agreementsInRepository === true
    saved = { ...saved, agreements: { ...saved.agreements, in_repository } }
  }
  if (path === '/settings/ways') {
    saved = { ...saved, owner: { ways: waysOf(body) } }
  }
  const slack =
    path === '/settings/slack' || path === '/settings/ways' ? slackOf(body, path) : undefined
  return slack === undefined ? saved : { ...saved, slack }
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

/**
 * Answers `/api/v1/**` from fixtures and records every request the app sends. A saved goal and a
 * saved Error notices choice are served back from then on, as the server would.
 */
export async function serve(page: Page, given: Partial<Fixtures> = {}): Promise<Sent[]> {
  const f: Fixtures = {
    overview: working,
    issue: inReview,
    issueRuns: {},
    launches: runs,
    launchSprints: {},
    ended,
    launch: running,
    settings,
    refuse: {},
    step: 'done',
    configError: null,
    version: { running: '0.1.0', update: null },
    events: EVENTS.open,
    delay: {},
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
      return sprint === null ? f.issue : f.issueRuns[sprint]
    },
    // The server accepts a cancel with no answer of its own; the request is what the tests read.
    [`/issues/${f.issue.key}/cancel`]: () => ({}),
    '/sprints': () => f.ended,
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
  const saveSettings = (path: string, body: unknown): Parameters<Route['fulfill']>[0] => {
    const section = path.replace('/settings/', '')
    const refusal = f.refuse[section]
    if (refusal !== undefined && !refused.has(section)) {
      refused.add(section)
      return { status: 400, json: { errors: refusal } }
    }
    f.settings = { ...f.settings, config: savedConfig(f.settings.config, path, body) }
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
    } else if (path === '/overview') {
      await route.fulfill(
        f.overview === null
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
      )
    } else {
      const answer = answers[path]?.(url.searchParams, body)
      await route.fulfill(
        answer === undefined
          ? { status: 404, json: { errors: { request: 'No such fixture.' } } }
          : { json: answer }
      )
    }
  })
  return sent
}

const HANKEN = new URL(
  '../node_modules/@fontsource-variable/hanken-grotesk/files/hanken-grotesk-latin-wght-normal.woff2',
  import.meta.url
).href

/**
 * Loads the product's font into a prototype, which names it without loading it; opened from its
 * file, it would measure its words in a fallback font.
 */
export async function loadFont(prototype: Page): Promise<void> {
  await prototype.addStyleTag({
    content: `@font-face { font-family: "Hanken Grotesk Variable"; font-weight: 100 900; src: url("${HANKEN}") format("woff2"); }`,
  })
}

/** The words a locator shows, as the owner sees them: hidden notes left out, spaces normalized. */
export const words = async (shown: Locator): Promise<string> =>
  (await shown.allInnerTexts()).join(' ').replace(/\s+/g, ' ').trim()

export type Box = { x: number; width: number; y: number; height: number }

type Measured = Record<string, { text: string; box: Box }>

/** Each part's words, and its box from the row's top left. A part not shown fails. */
export async function measure(
  row: Locator,
  parts: Readonly<Record<string, Locator>>,
  where: string
): Promise<Measured> {
  await row.page().evaluate(() => document.fonts.ready)
  const boxOf = async (shown: Locator, name: string): Promise<Box> => {
    await expect(shown, `${where}: ${name} shown`).toBeVisible()
    const box = await shown.boundingBox()
    if (box === null) {
      throw new Error(`${where}: ${name} has no box`)
    }
    return box
  }
  const origin = await boxOf(row, 'the row')
  const measured: Measured = {}
  for (const [name, shown] of Object.entries(parts)) {
    const box = await boxOf(shown, name)
    measured[name] = {
      text: await words(shown),
      box: { ...box, x: box.x - origin.x, y: box.y - origin.y },
    }
  }
  return measured
}

export function expectSameBox(ours: Box, theirs: Box, name: string): void {
  for (const side of ['x', 'y', 'width', 'height'] as const) {
    expect(
      Math.abs(ours[side] - theirs[side]),
      `${name} ${side}: ours ${ours[side]}, prototype ${theirs[side]}`
    ).toBeLessThanOrEqual(1)
  }
}

/** The same parts, each with the same words and box. */
export function expectSameParts(ours: Measured, theirs: Measured, where: string): void {
  expect(Object.keys(ours), `${where}: parts`).toEqual(Object.keys(theirs))
  for (const [name, { text, box }] of Object.entries(theirs)) {
    expect(ours[name]?.text, `${where}: ${name} words`).toBe(text)
    expectSameBox(ours[name]?.box ?? box, box, `${where}: ${name}`)
  }
}
