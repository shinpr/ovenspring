// GH-192 dashboard owner journey: fixture-e2e journeys. Comments marked TEST are skeletons the
// tasks that change their pages complete in place.
//
// Governing sources: docs/design/dashboard-owner-journey-design.md (§ Field Propagation Map,
// § Client State Design, § Test Boundaries, § Verification Strategy) and
// docs/ui-spec/dashboard-owner-journey-ui-spec.md (§ Transition Conditions, § Golden States,
// § Accessibility Requirements); acceptance criteria in docs/prd/dashboard-owner-journey-prd.md.
//
// Boundary for every test below: the production bundle served by `vite preview` in Chromium
// (playwright.config.ts), the real router, route components, usePoll and SettingsPage state
// ownership. Only `/api/v1` is answered, through `serve()` in ./support.ts with fixtures typed by
// src/api/types.gen.ts; extend `Fixtures` and its handlers for the new responses
// (`/sprints?current=true`, enriched Overview/IssueDetail/LaunchRow, the new settings task
// sections) rather than adding page.route calls per test. Assert outgoing request bodies through
// the `Sent` list `serve()` returns; file persistence of those bodies is proved in
// crates/cli/tests/dashboard_int.rs (GH-192 block). Query elements by role and accessible name.
//
// The existing header, now, issue-runs, activity, events, ways, slack-place, settings and
// text-width files keep their own obligations and are migrated to the replacement contracts by
// the tasks that change those features (design § Integration Verification Points bullet 4). The
// tests below are only the journeys no existing file proves.

import { expect, type Locator, type Page, type Route, test } from '@playwright/test'
import type { EventLine, IssueDetail, LaunchDetail, LaunchRow } from '../src/api/types.gen.ts'
import { EVENTS, type EventsFixture } from '../src/fixtures/events.ts'
import { inReview, NO_DETAIL, running, runs } from '../src/fixtures/issue.ts'
import {
  catchUp,
  EARLIER_RECORD,
  EARLIER_SPRINT,
  GH204_QUESTION,
  GH208_EARLIER,
  GH208_LIVE,
  JOURNEY_AT_REVIEW,
  JOURNEY_KEY_RESULTS,
  JOURNEY_NOW,
  JOURNEY_RECORD,
  JOURNEY_SPRINT,
  journeyAtReview,
  journeyPaused,
  PULL_57,
  QUESTION_MESSAGE,
  requests,
} from '../src/fixtures/journey.ts'
import { missing, NOW, request, working } from '../src/fixtures/overview.ts'
import { settings } from '../src/fixtures/settings.ts'
import { type Sent, serve, whilePending } from './support.ts'

/** GH-208, worked in the running sprint. */
const GH208: IssueDetail = {
  ...inReview,
  key: 'GH-208',
  title: 'Invoices keep the default rate when a customer has none',
}

/** The reviewer's finished code review of GH-208 the owner came from. */
const R301: LaunchDetail = {
  ...running,
  id: 'r-301',
  role: 'reviewer',
  step: 'code-review',
  issue: GH208.key,
  issueTitle: GH208.title,
  startedAt: '2026-11-21T14:17:00Z',
  endedAt: '2026-11-21T14:26:00Z',
  result: 'findings',
  costUsd: 0.8,
  detail: { ...NO_DETAIL, found: 1 },
  messages: [
    'I checked the January 1 reset against the invoice dates.',
    'The test misses the UTC year boundary.',
  ],
}

/** The executor's implementation of GH-208, still running. */
const R288: LaunchDetail = {
  ...running,
  id: 'r-288',
  role: 'executor',
  step: 'implement',
  phase: 'build',
  issue: GH208.key,
  issueTitle: GH208.title,
  startedAt: '2026-11-21T14:10:00Z',
  detail: NO_DETAIL,
  messages: ['Changed the numbering to restart on January 1.'],
}

/** GH-204, waiting on the owner's answer to its question. */
const GH204: IssueDetail = {
  ...GH208_LIVE,
  key: 'GH-204',
  title: 'Remind customers of overdue invoices',
  outcome: null,
  pullRequest: null,
  now: { ...inReview.now, section: 'you', phase: 'design', activity: null, next: null },
  decision: GH204_QUESTION,
}

const PROTOTYPE_MESSAGE = 'https://acme.slack.test/archives/C0F4/p1765500200'
/** Where a prototype's uncancelled form would take its frame. */
const PROTOTYPE_DESTINATION = '/prototype-destination'

/**
 * A prototype copy that names which run kept it, with `Try it` first to enter by keyboard. As a
 * prototype simulates its actions, `Try it` opens a settings dialog
 * whose Save only takes effect through the form's submit handler, and a second form posts to a URL
 * uncancelled, so form navigation stays observable.
 */
const copy = (run: string): string => `<!doctype html><html lang="en"><title>Reminders</title><body>
<h1>Copy ${run}</h1>
<button type="button" id="try">Try it</button>
<p>Reminders: <output id="saved">Off</output></p>
<dialog aria-label="Reminder settings"><form id="settings">
<label><input type="checkbox" name="send"> Send reminders</label>
<button>Save</button>
</form></dialog>
<form action="${PROTOTYPE_DESTINATION}"><button>Leave</button></form>
<script>
const dialog = document.querySelector('dialog')
const settings = document.getElementById('settings')
document.getElementById('try').addEventListener('click', () => dialog.showModal())
settings.addEventListener('submit', (event) => {
  event.preventDefault()
  document.getElementById('saved').textContent = settings.elements.send.checked ? 'On' : 'Off'
  dialog.close()
})
</script>
</body></html>`

/** A finished launch of GH-208 at `startedAt`, costing `costUsd`. */
function launchOf(id: string, startedAt: string, costUsd: number): LaunchRow {
  const [base] = runs
  if (base === undefined) {
    throw new Error('the fixture has no runs')
  }
  const ended = new Date(Date.parse(startedAt) + 20 * 60_000).toISOString()
  return { ...base, id, issue: 'GH-208', startedAt, endedAt: ended, result: 'done', costUsd }
}

/** How far the page scrolls sideways: none when it reflows. */
const overflow = (page: Page): Promise<number> =>
  page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)

/** The row of an issue in the sprint's work on Now, by its key. */
function workRow(page: Page, key: string) {
  return page
    .getByRole('region', { name: 'Sprint work' })
    .getByRole('listitem', { name: new RegExp(`^${key} `) })
}

const EXCLUDED =
  "payments-domain is excluded by the repository's .agents/skills.json, so Codex does not load it. Uncheck it, or remove it from that file's exclude."

const puts = (sent: readonly Sent[]): Sent[] => sent.filter((r) => r.method === 'PUT')

function roleTab(page: Page, name: string) {
  return page
    .getByRole('navigation', { name: 'Roles' })
    .getByRole('link', { name: new RegExp(`^${name}`) })
}

function settingsLink(page: Page, name: RegExp) {
  return page.getByRole('navigation', { name: 'Settings' }).getByRole('link', { name })
}

// AC-112; UI Spec § Transition Conditions rows 2 and 10; design § Field Propagation Map
// (timeline, task rows).
test('after setup every page carries the goal and three destinations, with the one for its area current', async ({
  page,
}) => {
  await serve(page, {
    overview: catchUp,
    issue: GH208,
    launches: [R288, R301],
    launch: R301,
    records: [JOURNEY_RECORD, EARLIER_RECORD],
    now: JOURNEY_NOW,
  })
  const entries: ReadonlyArray<[string, string | null, string]> = [
    ['/', 'Now', catchUp.sprint?.purpose ?? ''],
    ['/issues/GH-208', null, GH208.outcome ?? GH208.title],
    ['/runs/r-301', null, 'Reviewer reviewed the code'],
    ['/sprints', 'Records', 'Records'],
    [`/events?sprint=${JOURNEY_SPRINT}&issue=GH-204`, 'Records', 'Records'],
    ['/activity?issue=GH-208', 'Records', 'Records'],
    ['/settings', 'Settings', 'Agent roles'],
  ]
  const nav = page.getByRole('navigation', { name: 'Main' })
  for (const [entry, current, title] of entries) {
    await page.goto(entry)

    await expect(page.getByRole('heading', { level: 1 })).toHaveText(title)
    await expect(nav.getByRole('link')).toHaveText(['Now', 'Records', 'Settings'])
    await expect(nav.locator('[aria-current="page"]')).toHaveText(current === null ? [] : [current])
    await expect(
      page.getByRole('region', { name: 'Product goal' }).getByRole('link', { name: catchUp.goal })
    ).toHaveAttribute('href', '/goal')
    await expect(page).toHaveTitle(`${title} · Oven Spring`)
  }
  await expect(page.getByRole('combobox', { name: 'Sprint' })).toHaveCount(0)
  await page.goto('/activity?issue=GH-208')
  await expect(page.getByRole('combobox', { name: 'Issue' })).toHaveValue('GH-208')
  await expect(page.getByRole('main').getByRole('link', { name: /^Reviewer/ })).toBeVisible()

  await nav.getByRole('link', { name: 'Now' }).click()

  await expect(page).toHaveURL('/')
  await expect(page.getByRole('main')).toBeFocused()
})

// AC-056, AC-112; UI Spec Golden State 3 (second half); design § Field Propagation Map (origin).
test('rewriting the goal from filtered Records returns to Records with the same filters, after save and after cancel', async ({
  page,
}) => {
  const sent = await serve(page, {
    overview: catchUp,
    records: [JOURNEY_RECORD, EARLIER_RECORD],
    now: JOURNEY_NOW,
  })
  const filtered = `/events?sprint=${JOURNEY_SPRINT}&issue=GH-204`
  const goal = page.getByRole('region', { name: 'Product goal' })
  const filtersKept = async (): Promise<void> => {
    await expect(page).toHaveURL(filtered)
    await expect(page.getByRole('combobox', { name: 'Sprint' })).toHaveValue(JOURNEY_SPRINT)
    await expect(page.getByRole('combobox', { name: 'Issue' })).toHaveValue('GH-204')
  }
  await page.goto(filtered)

  await goal.getByRole('link', { name: 'Rewrite' }).click()
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Rewrite the product goal')
  await expect(page.getByText(/sprint under way keeps its purpose/)).toBeVisible()
  await page.getByRole('textbox', { name: 'New goal' }).fill('  Small firms get paid on time.  ')
  await page.getByRole('button', { name: 'Save goal' }).click()

  await filtersKept()
  await expect(goal).toContainText('Small firms get paid on time.')
  expect(puts(sent).map((r) => [r.path, r.body])).toEqual([
    ['/goal', { text: 'Small firms get paid on time.' }],
  ])

  await goal.getByRole('link', { name: 'Small firms get paid on time.' }).click()
  await page.getByRole('textbox', { name: 'New goal' }).fill('Something else')
  await page.getByRole('button', { name: 'Cancel' }).click()

  await filtersKept()
  await expect(goal).toContainText('Small firms get paid on time.')
  expect(puts(sent)).toHaveLength(1)

  await page.goto('/goal')
  await page.getByRole('button', { name: 'Cancel' }).click()

  await expect(page).toHaveURL('/')
})

// AC-114, AC-116, AC-126; UI Spec Golden State 1.
test("Now lets the owner compare each issue's repetition, phase time and reported cost at a glance", async ({
  page,
}) => {
  await serve(page, { overview: catchUp, issue: GH208_LIVE, now: JOURNEY_NOW })

  await page.goto('/')

  const work = page.getByRole('region', { name: 'Sprint work' })
  await expect(work.getByRole('listitem')).toHaveCount(catchUp.issues.length)
  for (const issue of catchUp.issues) {
    await expect(workRow(page, issue.key)).toHaveCount(1)
  }
  const gh208 = workRow(page, 'GH-208')
  await expect(gh208).toContainText('Round 3 after two corrections')
  await expect(gh208).toContainText('In phase 2 h 6 min')
  await expect(gh208).toContainText('Run · 6 min')
  await expect(gh208).toContainText('Issue cost $1.85 + pending + unreported')
  const gh205 = workRow(page, 'GH-205')
  await expect(gh205).toContainText(
    'Test review from an earlier plan: round 2 after one correction'
  )
  await expect(gh205).toContainText('Test review of task 2: round 2 after one correction')
  await expect(gh205).not.toContainText('task unknown')
  await expect(gh205).toContainText('Issue cost $1.20 + pending')
  await expect(workRow(page, 'GH-204')).toContainText('Issue cost Unreported')
  await expect(workRow(page, 'GH-206')).toContainText('Issue cost —')
  await expect(workRow(page, 'GH-202')).toContainText('Merged')
  await expect(workRow(page, 'GH-203')).toContainText(
    /Closed: already done.* · The importer already reads every rate\./
  )
  await expect(page.getByText('Factory working · Nothing needs you')).toBeVisible()
  await expect(page.getByRole('region', { name: 'Waiting for you' })).toHaveCount(0)
  await expect(page.getByRole('alert')).toHaveCount(0)
  await expect(page.getByText(/waiting for you|score|forecast|health/i)).toHaveCount(0)

  await gh208.getByRole('link', { name: /^GH-208/ }).click()

  await expect(page).toHaveURL(`/issues/GH-208?sprint=${JOURNEY_SPRINT}`)
  await expect(page.getByRole('heading', { level: 1 })).toHaveText(GH208_LIVE.outcome ?? '')
})

// AC-117, AC-118, AC-127; UI Spec Golden State 2 (first half).
test('a waiting question names the work it holds, directly and indirectly, and leads to where to answer it', async ({
  page,
}) => {
  await serve(page, { overview: requests, issue: GH204, now: JOURNEY_NOW })

  await page.goto('/')

  const gh204 = workRow(page, 'GH-204')
  await expect(gh204).toContainText(
    'Should the reminder go to the billing contact or to the account owner? Design waits. Also waiting: GH-206 directly, GH-207 through them.'
  )
  await expect(gh204.getByRole('link', { name: /Answer in Slack/ })).toHaveAttribute(
    'href',
    QUESTION_MESSAGE
  )
  await expect(gh204).not.toContainText('late fee')
  await expect(workRow(page, 'GH-206')).toHaveCount(1)
  await expect(workRow(page, 'GH-207')).toHaveCount(1)
  await expect(
    workRow(page, 'GH-208').getByRole('link', { name: /Merge #57 on GitHub/ })
  ).toHaveAttribute('href', PULL_57)
  const apart = page.getByRole('region', { name: 'Waiting for you' })
  // GH-204's question from its earlier run waits beside the sprint and leads to that run.
  await expect(apart).toContainText('Should a reminder add a late fee?')
  await expect(apart.getByRole('link', { name: /^GH-204/ })).toHaveAttribute(
    'href',
    `/issues/GH-204?sprint=${EARLIER_SPRINT}`
  )
  await expect(apart).toContainText(
    'Approval starts this sprint: GH-210 Pay an invoice from its email, GH-211.'
  )
  await expect(workRow(page, 'GH-210')).toHaveCount(0)
  await expect(apart).toContainText(
    'Closing this sprint and proposing the next one wait for your answer.'
  )
  await expect(apart.getByRole('link', { name: 'Key results and evidence' })).toHaveAttribute(
    'href',
    `/sprints#sprint-${JOURNEY_SPRINT}`
  )

  await gh204.getByRole('link', { name: /^GH-204/ }).click()

  await expect(page).toHaveURL(`/issues/GH-204?sprint=${JOURNEY_SPRINT}`)
  await expect(page.getByRole('heading', { level: 1 })).toHaveText(GH204.title)
  const main = page.getByRole('main')
  await expect(main).toContainText(
    'Should the reminder go to the billing contact or to the account owner? Design waits. Also waiting: GH-206 directly, GH-207 through them.'
  )
  await expect(main.getByRole('link', { name: /Answer in Slack/ })).toHaveAttribute(
    'href',
    QUESTION_MESSAGE
  )
  await expect(main).not.toContainText('late fee')
})

// AC-114, AC-043; UI Spec Golden State 2 (pause). The overview names no time or Settings task
// for a pause, so the stop is proved by its cause and the ways to resume.
test('when the factory pauses the same work stays in place and the stop shows why and how to resume', async ({
  page,
}) => {
  await page.clock.install()
  await serve(page, { overview: catchUp, now: JOURNEY_NOW })
  await page.goto('/')
  const keys = page.getByRole('region', { name: 'Sprint work' }).getByRole('listitem')
  await expect(workRow(page, 'GH-208')).toContainText('Run · 6 min')
  const before = await keys.evaluateAll((rows) =>
    rows.map((r) => r.getAttribute('aria-labelledby'))
  )
  expect(before).toHaveLength(catchUp.issues.length)

  // The next poll answers the same sprint, paused.
  await page.route('**/api/v1/overview', (route) => route.fulfill({ json: journeyPaused }))

  await page.clock.fastForward(5000)
  await expect(page.getByText('Paused', { exact: true })).toBeVisible()
  expect(
    await keys.evaluateAll((rows) => rows.map((r) => r.getAttribute('aria-labelledby')))
  ).toEqual(before)
  const gh208 = workRow(page, 'GH-208')
  await expect(gh208).toContainText('Review · On hold')
  await expect(gh208).toContainText('In phase 2 h 6 min')
  await expect(gh208).not.toContainText('Run ·')
  await expect(
    page.getByText(
      /^Claude Code needs you to sign in: run .* Nothing new starts until you resume\.$/
    )
  ).toBeVisible()
  await expect(page.getByText(/^Resume with/)).toHaveText(
    `Resume with @${catchUp.mention} !resume in Slack once its cause is fixed.`
  )
})

// AC-119; UI Spec Golden State 3 (first half), § Transition Conditions (Notice → P2).
test("an earlier prototype notice opens that occurrence's material and the ways to answer, with no answering control", async ({
  page,
}) => {
  const approval = request('approve-prototype', GH208_LIVE.title, {
    issue: 'GH-208',
    sprint: JOURNEY_SPRINT,
    askedBy: 'prototype',
    link: PROTOTYPE_MESSAGE,
    delivered: true,
  })
  await serve(page, {
    overview: { ...catchUp, decisions: [GH204_QUESTION, approval] },
    issue: { ...GH208_LIVE, prototype: true },
    issueRuns: { [EARLIER_SPRINT]: { ...GH208_EARLIER, prototype: true } },
    prototypes: { [JOURNEY_SPRINT]: copy('B'), [EARLIER_SPRINT]: copy('A') },
    now: JOURNEY_NOW,
  })
  await page.goto('/issues/GH-208')
  await expect(page.getByRole('heading', { level: 1 })).toHaveText(GH208_LIVE.outcome ?? '')
  await expect(page.getByRole('link', { name: /prototype/i })).toHaveCount(0)

  await page.goto('/issues/GH-208/prototype')

  const main = page.getByRole('main')
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Approve this prototype?')
  await expect(main.getByRole('link', { name: /^GH-208/ })).toHaveAttribute(
    'href',
    `/issues/GH-208?sprint=${JOURNEY_SPRINT}`
  )
  await expect(main).toContainText(
    'The prototype shows the layout and wording we plan to implement.'
  )
  await expect(main).toContainText('Prototype waits.')
  const answer = main.getByRole('link', { name: /Answer in Slack/ })
  await expect(answer).toHaveAttribute('href', PROTOTYPE_MESSAGE)
  await expect(main.getByRole('button')).toHaveCount(0)
  await expect(main).not.toContainText('billing contact')
  const frame = page.frameLocator('iframe[title="Prototype of GH-208"]')
  await expect(frame.getByRole('heading', { name: 'Copy B' })).toBeVisible()
  await answer.focus()
  await page.keyboard.press('Tab')
  await expect(frame.getByRole('button', { name: 'Try it' })).toBeFocused()
  await page.keyboard.press('Shift+Tab')
  await expect(answer).toBeFocused()

  await page.goto(`/issues/GH-208/prototype?sprint=${EARLIER_SPRINT}`)

  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Prototype')
  await expect(frame.getByRole('heading', { name: 'Copy A' })).toBeVisible()
  await expect(main.getByRole('link', { name: /^GH-208/ })).toHaveAttribute(
    'href',
    `/issues/GH-208?sprint=${EARLIER_SPRINT}`
  )
  await expect(main.getByRole('link', { name: /Answer in Slack/ })).toHaveCount(0)
  await expect(main).not.toContainText('Prototype waits.')
})

// GH-217; design § Acceptance Criteria (Save in the selected prototype), § State Transitions and
// Invariants. The output changes only through the submit handler, so the checkbox's draft state
// alone cannot pass, and either the frame's or the response's sandbox without `allow-forms` keeps
// submit from being dispatched.
test('turning on a setting and clicking Save in the prototype preview closes its dialog and shows the setting on', async ({
  page,
}) => {
  await serve(page, {
    overview: catchUp,
    issue: { ...GH208_LIVE, prototype: true },
    prototypes: { [JOURNEY_SPRINT]: copy('B') },
    now: JOURNEY_NOW,
  })
  await page.goto('/issues/GH-208/prototype')
  const frame = page.frameLocator('iframe[title="Prototype of GH-208"]')
  await expect(frame.getByRole('status')).toHaveText('Off')
  await frame.getByRole('button', { name: 'Try it' }).click()
  const dialog = frame.getByRole('dialog', { name: 'Reminder settings' })
  await dialog.getByLabel('Send reminders').check()

  await dialog.getByRole('button', { name: 'Save' }).click()

  await expect(dialog).toBeHidden()
  await expect(frame.getByRole('status')).toHaveText('On')
})

// GH-217; design § Acceptance Criteria (isolation), § Security Considerations; AC-113, AC-119.
// The frame's own sandbox is checked as well, since the response's sandbox alone would keep the
// origin opaque even if the frame lost its restrictions.
test('a prototype in the preview runs in an opaque origin and its forms cannot navigate to a URL', async ({
  page,
}) => {
  await serve(page, {
    overview: catchUp,
    issue: { ...GH208_LIVE, prototype: true },
    prototypes: { [JOURNEY_SPRINT]: copy('B') },
    now: JOURNEY_NOW,
  })
  const requested: string[] = []
  page.on('request', (sent) => requested.push(new URL(sent.url()).pathname))
  await page.goto('/issues/GH-208/prototype')
  const iframe = page.locator('iframe[title="Prototype of GH-208"]')
  await expect(iframe).toHaveAttribute('sandbox', 'allow-scripts allow-forms')
  const frame = page.frameLocator('iframe[title="Prototype of GH-208"]')
  const body = frame.locator('body')
  await expect(frame.getByRole('heading', { name: 'Copy B' })).toBeVisible()
  await body.evaluate((element) => {
    const seen: string[] = []
    document.addEventListener('securitypolicyviolation', (event) => {
      seen.push(`${event.effectiveDirective} ${event.disposition}`)
      element.dataset['violations'] = seen.join(', ')
    })
  })

  await frame.getByRole('button', { name: 'Leave' }).click()

  await expect(body).toHaveAttribute('data-violations', 'form-action enforce')
  expect(await body.evaluate(() => self.origin)).toBe('null')
  await expect(frame.getByRole('heading', { name: 'Copy B' })).toBeVisible()
  expect(new URL(page.url()).pathname).toBe('/issues/GH-208/prototype')
  expect(requested).not.toContain(PROTOTYPE_DESTINATION)
})

// AC-117; design § State Transitions and Invariants (obsolete messages).
test('an answered prototype approval is not asked again while the overview cannot be read', async ({
  page,
}) => {
  const approval = request('approve-prototype', GH208_LIVE.title, {
    issue: 'GH-208',
    sprint: JOURNEY_SPRINT,
    askedBy: 'prototype',
    link: PROTOTYPE_MESSAGE,
    delivered: true,
  })
  await page.clock.install()
  await serve(page, {
    overview: { ...catchUp, decisions: [approval] },
    // The issue already answers with the approval given: it waits on nothing.
    issue: { ...GH208_LIVE, prototype: true, decision: null },
    prototypes: { [JOURNEY_SPRINT]: copy('B') },
    now: JOURNEY_NOW,
  })
  await page.goto('/issues/GH-208/prototype')
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Approve this prototype?')

  await page.route('**/api/v1/overview', (route) =>
    route.fulfill({ status: 500, json: { errors: { request: 'down' } } })
  )

  await page.clock.fastForward(5000)
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Prototype')
  await expect(page.getByRole('main').getByRole('link', { name: /Answer in Slack/ })).toHaveCount(0)
})

// AC-122, AC-079; UI Spec Golden State 4 (first part).
test("a reopened issue's page in each sprint shows only that occurrence's evidence and runs", async ({
  page,
}) => {
  const inA: LaunchRow = {
    ...launchOf('20261201-100000-implement-GH-208.1', '2026-12-01T10:00:00Z', 0.4),
    sprint: EARLIER_SPRINT,
  }
  const inB: LaunchRow = {
    ...launchOf('20261212-090000-implement-GH-208.1', '2026-12-12T09:00:00Z', 1.1),
    sprint: JOURNEY_SPRINT,
  }
  await serve(page, {
    overview: catchUp,
    issue: GH208_LIVE,
    issueRuns: { [EARLIER_SPRINT]: GH208_EARLIER },
    launches: [inB, inA],
    now: JOURNEY_NOW,
  })

  await page.goto(`/issues/GH-208?sprint=${EARLIER_SPRINT}`)

  const main = page.getByRole('main')
  await expect(page.getByRole('heading', { level: 1 })).toHaveText(GH208_EARLIER.outcome ?? '')
  await expect(main).toContainText('The rates belong to the importer, which GH-203 replaces.')
  await expect(main.getByText('Dropped', { exact: true })).toBeVisible()
  await main.getByText('Answered decisions').click()
  await expect(main).toContainText('Drop this issue?')
  await expect(main).not.toContainText('Approve the requirements?')
  await main.getByText('Documents').click()
  await expect(main.getByText('docs/prd/customer-rates-prd.md')).toBeVisible()
  await expect(main.getByText('docs/design/default-rate-design.md')).toHaveCount(0)
  await expect(main.getByText(/^Review findings/)).toHaveCount(0)
  const phases = page.getByRole('region', { name: 'Phase history' }).getByRole('listitem')
  await expect(phases).toHaveText([
    /^Requirements\s*Dec 1, 09:05 – 09:40$/,
    /^Build\s*Dec 1, 10:00 – Dec 2, 15:30$/,
  ])
  const runsOfA = page.getByRole('list', { name: 'Runs, newest first' }).getByRole('listitem')
  await expect(runsOfA).toHaveCount(1)
  await expect(runsOfA).toContainText('$0.40')
  await expect(main.getByText('Cancel this issue…')).toHaveCount(0)

  await page.goto('/')
  await workRow(page, 'GH-208')
    .getByRole('link', { name: /^GH-208/ })
    .click()

  await expect(page.getByRole('heading', { level: 1 })).toHaveText(GH208_LIVE.outcome ?? '')
  await expect(main).toContainText(
    'Outside scope · Changing the default rate · Rates per invoice line'
  )
  await main.getByText('Answered decisions').click()
  await expect(main).toContainText('Approve the requirements?')
  await expect(main).not.toContainText('Drop this issue?')
  await main.getByText('Documents').click()
  await expect(main.getByText('docs/design/default-rate-design.md')).toBeVisible()
  await expect(main.getByText('docs/prd/customer-rates-prd.md')).toHaveCount(0)
  await main.getByText('Review findings · 2').click()
  await expect(
    main.getByRole('listitem').filter({ hasText: 'Zero rates also used the default.' })
  ).toHaveText(
    /^Round 2 · Code review · Zero rates also used the default\. Applied\s*Limited the fallback to missing values and added a test\.$/
  )
  await expect(phases).toHaveText([
    /^Requirements\s*Dec 12, 08:05 – 08:20$/,
    /^Design\s*Dec 12, 08:20 – 08:55$/,
    /^Build\s*Dec 12, 08:55 – 09:58$/,
    /^Review\s*Dec 12, 10:00 – now$/,
  ])
  const runsOfB = page.getByRole('list', { name: 'Runs, newest first' }).getByRole('listitem')
  await expect(runsOfB).toHaveCount(1)
  await expect(runsOfB).toContainText('$1.10')
  await expect(main.getByText('Cancel this issue…')).toBeVisible()
})

// AC-120, AC-121; UI Spec Golden State 4 (r-301 / r-288), § Transition Conditions (P5 ↔ P8);
// design § Field Propagation Map (attempt, role and source rows).
test('a run opened from its issue shows what was asked and done and leads to its role and back', async ({
  page,
}) => {
  const sent = await serve(page, {
    issue: GH208,
    launches: [R288, R301],
    launch: R301,
    saves: [
      {
        section: 'role-edits',
        config: {
          roles: {
            ...settings.config.roles,
            reviewer: { ...settings.config.roles.reviewer, model: 'gpt-5.5-codex' },
          },
        },
      },
    ],
  })
  await page.goto(`/issues/${GH208.key}`)

  await page
    .getByRole('list', { name: 'Runs, newest first' })
    .getByRole('link', { name: 'Reviewer reviewed the code' })
    .click()

  await expect(page).toHaveURL('/runs/r-301')
  await expect(page.getByRole('link', { name: `GH-208 ${GH208.title}` })).toHaveAttribute(
    'href',
    `/issues/GH-208?sprint=${R301.sprint ?? ''}`
  )
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Reviewer reviewed the code')
  await expect(page.getByText('1 finding', { exact: true })).toBeVisible()
  const session = page.getByRole('region', { name: 'Session' })
  await expect(session.getByRole('listitem')).toHaveText(R301.messages)
  await expect(page.getByRole('link', { name: /^Full log/ })).toHaveAttribute(
    'href',
    '/api/v1/launches/r-301/log'
  )
  const thisRun = page.getByRole('region', { name: 'Reviewer · This run' })
  await expect(thisRun.getByRole('definition')).toHaveText([
    'Claude Code',
    'claude-opus-5-5',
    'high',
  ])
  await expect(thisRun).toContainText('Nov 21, 14:17 · 9 min · $0.80')
  const future = page.getByRole('region', { name: 'Reviewer · Future runs' })
  await expect(future).toContainText('CLI is now Codex. Model is now gpt-5.5. Effort is now high.')

  await future.getByRole('link', { name: 'Edit reviewer settings' }).click()

  await expect(page).toHaveURL('/settings/agents?role=reviewer&run=r-301')
  await expect(roleTab(page, 'Reviewer')).toHaveAttribute('aria-current', 'page')
  const reviewer = page.getByRole('form', { name: 'Reviewer role' })
  await reviewer.getByRole('textbox', { name: 'Model' }).fill('gpt-5.5-codex')
  await reviewer.getByRole('button', { name: 'Save 1 role' }).click()
  await expect(reviewer.getByRole('status')).toHaveText('Role changes saved.')
  await roleTab(page, 'Executor').click()
  await settingsLink(page, /^Access for all roles/).click()
  await expect(page).toHaveURL('/settings/access?role=executor&run=r-301')
  await settingsLink(page, /^Agent roles/).click()
  await page.getByRole('link', { name: /Back to the run: Code review · GH-208/ }).click()

  await expect(page).toHaveURL('/runs/r-301')
  await expect(thisRun.getByRole('definition')).toHaveText([
    'Claude Code',
    'claude-opus-5-5',
    'high',
  ])
  await expect(future).toContainText('Model is now gpt-5.5-codex.')
  expect(puts(sent)).toMatchObject([
    {
      path: '/settings/role-edits',
      body: { roles: [{ role: 'reviewer', model: 'gpt-5.5-codex' }] },
    },
  ])
})

/** Where an element's text is drawn, line by line, and the right edge of the box holding it. */
const drawn = (text: Locator): Promise<{ right: number; within: number }> =>
  text.evaluate((e) => {
    const lines = document.createRange()
    lines.selectNodeContents(e)
    return {
      right: Math.max(...[...lines.getClientRects()].map((r) => r.right)),
      within: e.parentElement?.getBoundingClientRect().right ?? 0,
    }
  })

const leftOf = (locator: Locator): Promise<number> =>
  locator.evaluate((e) => e.getBoundingClientRect().left)

// AC-120, AC-123. The reason holds a path with nowhere to break, which would run over what is
// beside it without widening the page, so each result is measured against its neighbor.
test('a blocked review says so and why on its issue, in Records and on its run page', async ({
  page,
}) => {
  const reason = `Diff unavailable: /work/${'a'.repeat(240)}/rates.diff`
  const blocked: LaunchDetail = {
    ...R301,
    result: 'blocked',
    failure: 'Process exited 1',
    detail: { ...NO_DETAIL, round: 2, found: 0, blockedReason: reason },
  }
  const words = 'Reviewer was reviewing the code again (round 2)'
  await serve(page, {
    issue: GH208,
    events: EVENTS.new,
    launches: [blocked],
    launch: blocked,
  })
  const expectRunPage = async () => {
    await expect(page).toHaveURL('/runs/r-301')
    await expect(page.getByRole('heading', { level: 1 })).toHaveText(words)
    const result = page.getByText(`Blocked · ${reason}`, { exact: true })
    await expect(result).toBeVisible()
    await expect(page.getByText('CLI error: Process exited 1', { exact: true })).toBeVisible()
    await expect(page.getByText('Why:')).toHaveCount(0)
    await expect(page.getByRole('region', { name: 'Session' }).getByRole('listitem')).toHaveText(
      R301.messages
    )
    await expect(page.getByRole('region', { name: 'Reviewer · This run' })).toContainText(
      'Nov 21, 14:17 · 9 min · $0.80'
    )
    const { right, within } = await drawn(result)
    expect(right).toBeLessThanOrEqual(within)
    expect(await overflow(page)).toBe(0)
  }

  await page.goto(`/issues/${GH208.key}`)
  const listed = page
    .getByRole('list', { name: 'Runs, newest first' })
    .getByRole('listitem')
    .filter({ has: page.getByRole('link', { name: words, exact: true }) })
  await expect(listed).toContainText(`${words} → blocked · ${reason}`)
  await expect(listed).toContainText('9 min · $0.80')
  await expect(listed).not.toContainText('0 findings')
  const onIssue = await drawn(listed.getByText('→ blocked'))
  expect(onIssue.right).toBeLessThanOrEqual(onIssue.within)
  expect(onIssue.right).toBeLessThanOrEqual(await leftOf(listed.getByText('9 min · $0.80')))
  expect(await overflow(page)).toBe(0)
  await listed.getByRole('link', { name: words }).click()
  await expectRunPage()

  await page.goto('/events')
  const row = timelineRows(page).filter({
    has: page.getByRole('link', { name: words, exact: true }),
  })
  await expect(row).toContainText(`${words} → blocked · ${reason} · 9 min · $0.80`)
  await expect(row).not.toContainText('0 findings')
  const inRecords = await drawn(row.getByText('→ blocked'))
  expect(inRecords.right).toBeLessThanOrEqual(inRecords.within)
  expect(inRecords.right).toBeLessThanOrEqual(
    await leftOf(row.getByText('Sprint Nov 21', { exact: true }))
  )
  expect(await overflow(page)).toBe(0)
  await row.getByRole('link', { name: words }).click()
  await expectRunPage()
})

// The same journey's executor case, entered from Records' events and runs.
test('a running run opened from Records lands on the executor and returns to it', async ({
  page,
}) => {
  await serve(page, { issue: GH208, events: EVENTS.new, launches: [R288, R301], launch: R288 })
  await page.goto('/events')

  await timelineRows(page)
    .getByRole('link', { name: /^Executor/ })
    .click()

  await expect(page).toHaveURL('/runs/r-288')
  await expect(page.getByRole('heading', { level: 1 })).toHaveText(
    'Executor is implementing the change'
  )
  await expect(page.getByText('Running', { exact: true })).toBeVisible()
  await expect(page.getByRole('region', { name: 'Session' }).getByRole('listitem')).toHaveText(
    R288.messages
  )
  await expect(page.getByRole('region', { name: 'Executor · This run' })).toContainText(
    '10 min, running · Cost pending'
  )
  await page.getByRole('link', { name: 'Edit executor settings' }).click()
  await expect(page).toHaveURL('/settings/agents?role=executor&run=r-288')
  await expect(roleTab(page, 'Executor')).toHaveAttribute('aria-current', 'page')
  await page.getByRole('link', { name: /Back to the run: Implementation · GH-208/ }).click()
  await expect(page).toHaveURL('/runs/r-288')
})

// Design § Field Propagation Map (attempt row: direct entry and Back use the same identity).
test('a run entered by its address reads that attempt, and an address naming no run says so', async ({
  page,
}) => {
  await serve(page, { issue: GH208, launch: R301 })
  await page.goto('/issues/GH-208')
  await page.goto('/runs/r-301')

  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Reviewer reviewed the code')
  await page.goBack()
  await expect(page).toHaveURL('/issues/GH-208')
  await page.goForward()
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Reviewer reviewed the code')

  await page.goto('/runs/r-999')
  await expect(page.getByRole('alert')).toHaveText('No run is recorded at this address.')
})

// AC-120, AC-113; design § UI Action - API Contract Mapping (Inspect run: comparison failure
// independent).
test("a run page whose settings read fails keeps the run's own facts", async ({ page }) => {
  await serve(page, { launch: R301, unreadable: ['/settings'] })

  await page.goto('/runs/r-301')

  await expect(page.getByRole('region', { name: 'Session' }).getByRole('listitem')).toHaveText(
    R301.messages
  )
  await expect(page.getByText('1 finding', { exact: true })).toBeVisible()
  await expect(
    page.getByRole('region', { name: 'Reviewer · This run' }).getByRole('definition')
  ).toHaveText(['Claude Code', 'claude-opus-5-5', 'high'])
  const future = page.getByRole('region', { name: 'Reviewer · Future runs' })
  await expect(future).toContainText(
    'The comparison with the current settings is unavailable: they could not be read.'
  )
  await expect(future.getByRole('link', { name: 'Edit reviewer settings' })).toBeVisible()
})

/** What a recorded line concerns: its issue, the sprint it was recorded in, its other fields. */
interface About {
  issue?: string
  sprint?: string
  fields?: EventLine['fields']
}

/** A recorded line of `kind` at `at`, numbered later by `history`. */
function line(at: string, kind: string, about: About = {}): Omit<EventLine, 'seq'> {
  const { issue, sprint, fields = {} } = about
  return {
    at,
    kind,
    fields: { ...(issue === undefined ? {} : { issue }), ...fields },
    issue: issue === undefined ? null : { key: issue, known: true },
    sprint: sprint === undefined ? null : { id: sprint, purpose: null, listed: true },
    error: null,
  }
}

/** Every line the events answer, newest first and numbered as the file holds them. */
function history(lines: ReadonlyArray<Omit<EventLine, 'seq'>>, more: Partial<EventsFixture> = {}) {
  return {
    lines: lines.map((l, i) => ({ seq: lines.length - 1 - i, ...l })),
    errorsNow: EVENTS.open.errorsNow,
    notices: true,
    unreadable: false,
    attributionIncomplete: false,
    issues: [{ key: 'GH-204', title: 'Remind customers of overdue invoices' }],
    ...more,
  } satisfies EventsFixture
}

/** A run of GH-204 in `sprint`, started at `startedAt` and ended 20 minutes later. */
function runOf(id: string, startedAt: string, sprint: string): LaunchRow {
  return {
    ...launchOf(id, startedAt, 0.4),
    issue: 'GH-204',
    sprint,
    issueTitle: 'Remind customers of overdue invoices',
  }
}

/** GH-204 worked in the earlier sprint and reopened in this one; a run of this sprint started
 * before its newer line and ended after it; a line about no issue. */
const REOPENED = history([
  line('2026-12-12T11:00:00Z', 'daemon-started'),
  line('2026-12-12T10:00:00Z', 'committed', {
    issue: 'GH-204',
    sprint: JOURNEY_SPRINT,
    fields: { sha: 'b2b2b2b' },
  }),
  line('2026-12-01T13:00:00Z', 'committed', {
    issue: 'GH-204',
    sprint: EARLIER_SPRINT,
    fields: { sha: 'a1a1a1a' },
  }),
])
const REOPENED_RUNS = [
  runOf('implement-gh204-b.1', '2026-12-12T09:50:00Z', JOURNEY_SPRINT),
  runOf('implement-gh204-a.1', '2026-12-01T12:30:00Z', EARLIER_SPRINT),
]

/** The timeline's entries in their order. */
const timelineRows = (page: Page) =>
  page.getByRole('region', { name: 'Events and runs' }).getByRole('listitem')

// AC-123; design § Records timeline (ordering, filters), § Output Comparison (two-sprint row).
test('Records lists events and runs together newest first across all sprints and narrows by sprint and issue together', async ({
  page,
}) => {
  await serve(page, {
    overview: catchUp,
    events: REOPENED,
    launches: REOPENED_RUNS,
    records: [JOURNEY_RECORD, EARLIER_RECORD],
    now: JOURNEY_NOW,
  })
  await whilePending(page, '/launches', async (arrived) => {
    await page.goto('/events')
    await arrived
    await expect(timelineRows(page)).toHaveCount(3)
  })

  const sprint = page.getByRole('combobox', { name: 'Sprint' })
  const issue = page.getByRole('combobox', { name: 'Issue' })
  await expect(sprint).toHaveValue('')
  await expect(timelineRows(page)).toHaveText([
    '11:00EventDaemon started.',
    /^10:00EventGH-204Committed its work\.Sprint Dec 12$/,
    /^09:50RunGH-204Executor .* · 20 min · \$0\.40Sprint Dec 12$/,
    /^13:00EventGH-204Committed its work\.Sprint Dec 1$/,
    /^12:30RunGH-204Executor .* · 20 min · \$0\.40Sprint Dec 1$/,
  ])
  await expect(page.getByRole('heading', { level: 2 })).toContainText([
    'Errors now',
    'Today, Dec 12',
    'Dec 1',
  ])

  // Two separate Playwright actions can let the first navigation render between changes.
  await sprint.or(issue).evaluateAll(
    (fields, values) => {
      const selects = fields.filter((field) => field instanceof HTMLSelectElement)
      for (const value of values) {
        const select = selects.find((s) => Array.from(s.options).some((o) => o.value === value))
        if (!select) {
          throw new Error(`No filter offers ${value}`)
        }
        select.focus()
        select.value = value
        select.dispatchEvent(new Event('change', { bubbles: true }))
      }
    },
    [EARLIER_SPRINT, 'GH-204']
  )

  await expect(page).toHaveURL(`/events?sprint=${EARLIER_SPRINT}&issue=GH-204`)
  await expect(timelineRows(page)).toHaveText([/^13:00Event/, /^12:30Run/])
  await expect(issue).toBeFocused()
  await expect(page.getByRole('status').filter({ hasText: 'records match' })).toHaveText(
    '2 records match.'
  )
  await expect(page.getByRole('region', { name: 'Errors now' })).toContainText("Can't reach GitHub")
  await expect(timelineRows(page).first().getByRole('link', { name: 'GH-204' })).toHaveAttribute(
    'href',
    `/issues/GH-204?sprint=${EARLIER_SPRINT}`
  )

  await timelineRows(page)
    .nth(1)
    .getByRole('link', { name: /^Executor/ })
    .click()

  await expect(page).toHaveURL('/runs/implement-gh204-a.1')
  await page.goBack()
  await expect(sprint).toHaveValue(EARLIER_SPRINT)
  await expect(timelineRows(page)).toHaveCount(2)
})

/** `count` commits, one a minute, the newest at 11:59 on Dec 12. */
const commits = (count: number) =>
  Array.from({ length: count }, (_, i) =>
    line(new Date(Date.UTC(2026, 11, 12, 11, 59 - i)).toISOString(), 'committed', {
      issue: 'GH-204',
    })
  )

// AC-123, AC-113; design § Records timeline (window).
test('older Records rows stay shown when new lines arrive and focus follows Show older', async ({
  page,
}) => {
  const events = history(commits(70))
  await page.clock.install()
  await serve(page, { overview: catchUp, events, launches: [], now: JOURNEY_NOW })
  await page.goto('/events')
  await expect(timelineRows(page)).toHaveCount(15)
  const older = page.getByRole('button', { name: 'Show older records' })

  await older.focus()
  await older.press('Enter')

  await expect(timelineRows(page)).toHaveCount(65)
  await expect(older).toBeFocused()
  const revealed = await timelineRows(page).allInnerTexts()

  Object.assign(
    events,
    history([line('2026-12-12T12:00:00Z', 'merged', { issue: 'GH-204' }), ...commits(70)])
  )

  await page.clock.fastForward(5000)
  await expect(timelineRows(page)).toHaveCount(66)
  expect((await timelineRows(page).allInnerTexts()).slice(1)).toEqual(revealed)

  await older.press('Enter')

  await expect(timelineRows(page)).toHaveCount(71)
  await expect(older).toHaveCount(0)
  await expect(timelineRows(page).nth(66)).toBeFocused()
})

/** `count` commits about `issue` in `sprint`, one a minute, the newest at `newest` on Dec 12. */
const sprintCommits = (count: number, newest: number, issue: string, sprint: string) =>
  Array.from({ length: count }, (_, i) =>
    line(new Date(Date.UTC(2026, 11, 12, 11, newest - i)).toISOString(), 'committed', {
      issue,
      sprint,
    })
  )

// AC-123, AC-113; design § Records timeline (window, filters), § Output Comparison (two-sprint
// row); GH-192-task-06 Verification Focus.
test('Show older under the sprint and issue filters reveals an older match and keeps it through a newer arrival', async ({
  page,
}) => {
  // Newest first: another issue in the same sprint, then GH-204's newest matches, then its older
  // match behind more of the other issue, then GH-204's work in the earlier sprint.
  const lines = [
    ...sprintCommits(20, 59, 'GH-205', JOURNEY_SPRINT),
    ...sprintCommits(15, 39, 'GH-204', JOURNEY_SPRINT),
    ...sprintCommits(5, 10, 'GH-205', JOURNEY_SPRINT),
    line('2026-12-12T08:30:00Z', 'committed', { issue: 'GH-204', sprint: JOURNEY_SPRINT }),
    ...REOPENED.lines.slice(2),
  ]
  const more = {
    issues: [
      { key: 'GH-204', title: 'Remind customers of overdue invoices' },
      { key: 'GH-205', title: 'Export invoices as CSV' },
    ],
  }
  const events = history(lines, more)
  await page.clock.install()
  await serve(page, {
    overview: catchUp,
    events,
    launches: [],
    records: [JOURNEY_RECORD, EARLIER_RECORD],
    now: JOURNEY_NOW,
  })
  await page.goto('/events')
  await expect(timelineRows(page)).toHaveCount(15)

  await page.getByRole('combobox', { name: 'Sprint' }).selectOption(JOURNEY_SPRINT)
  await page.getByRole('combobox', { name: 'Issue' }).selectOption('GH-204')

  await expect(page).toHaveURL(`/events?sprint=${JOURNEY_SPRINT}&issue=GH-204`)
  await expect(timelineRows(page)).toHaveCount(15)
  await expect(timelineRows(page).first()).toHaveText(/^11:39EventGH-204/)
  await expect(timelineRows(page).last()).toHaveText(/^11:25EventGH-204/)
  const older = page.getByRole('button', { name: 'Show older records' })

  await older.focus()
  await older.press('Enter')

  await expect(timelineRows(page)).toHaveCount(16)
  await expect(older).toHaveCount(0)
  await expect(timelineRows(page).nth(15)).toHaveText(/^08:30EventGH-204/)
  await expect(timelineRows(page).nth(15)).toBeFocused()
  const revealed = await timelineRows(page).allInnerTexts()

  Object.assign(
    events,
    history(
      [
        line('2026-12-12T12:00:00Z', 'committed', { issue: 'GH-204', sprint: JOURNEY_SPRINT }),
        ...lines,
      ],
      more
    )
  )

  await page.clock.fastForward(5000)
  await expect(timelineRows(page)).toHaveCount(17)
  await expect(timelineRows(page).first()).toHaveText(/^12:00EventGH-204/)
  expect((await timelineRows(page).allInnerTexts()).slice(1)).toEqual(revealed)
  await expect(timelineRows(page).nth(16)).toBeFocused()
})

// AC-123, AC-113; design § Records timeline (unreadable paragraphs), § Integration Verification
// Points.
test.describe('Records names a missing source and keeps what it can read', () => {
  test('unreadable events on entry leave the runs listed and Errors now unknown', async ({
    page,
  }) => {
    await serve(page, {
      overview: catchUp,
      events: { ...REOPENED, unreadable: true },
      launches: REOPENED_RUNS,
      records: [JOURNEY_RECORD, EARLIER_RECORD],
      launch: { ...R288, id: 'implement-gh204-a.1', issue: 'GH-204' },
      now: JOURNEY_NOW,
    })
    await page.goto('/events')

    await expect(page.getByRole('alert')).toHaveText(
      'The events could not be read, so only runs are listed and whether something is wrong now is not known. The dashboard tries again in a few seconds.'
    )
    await expect(page.getByRole('region', { name: 'Errors now' })).toContainText(
      'Not known while the events cannot be read.'
    )
    await expect(timelineRows(page)).toHaveText([/^09:50Run/, /^12:30Run/])

    await page.getByRole('combobox', { name: 'Issue' }).selectOption('GH-204')
    await page.getByRole('combobox', { name: 'Sprint' }).selectOption(EARLIER_SPRINT)
    await expect(page).toHaveURL(`/events?sprint=${EARLIER_SPRINT}&issue=GH-204`)
    await expect(timelineRows(page)).toHaveText([/^12:30Run/])
    await timelineRows(page)
      .getByRole('link', { name: /^Executor/ })
      .click()

    await expect(page).toHaveURL('/runs/implement-gh204-a.1')
    await expect(page.getByRole('heading', { level: 1 })).toHaveText(
      'Executor is implementing the change'
    )
  })

  test('unreadable launch records name the incomplete attribution and keep the events', async ({
    page,
  }) => {
    await serve(page, {
      overview: catchUp,
      events: history(
        [
          line('2026-12-12T10:05:00Z', 'step-done', { fields: { item: 'implement-7' } }),
          ...REOPENED.lines,
        ],
        { attributionIncomplete: true }
      ),
      unreadable: ['/launches'],
      records: [JOURNEY_RECORD, EARLIER_RECORD],
      now: JOURNEY_NOW,
    })
    await page.goto('/events')

    await expect(page.getByRole('alert')).toHaveText(
      'The runs could not be read, so only events are listed. The dashboard tries again in a few seconds.'
    )
    await expect(
      page.getByText(
        "The runs' records could not be read, so an event that names only its run shows no issue or sprint, and choosing either leaves it out."
      )
    ).toBeVisible()
    await expect(timelineRows(page)).toHaveCount(4)
    await expect(timelineRows(page).nth(1)).toHaveText(/^10:05Event/)
    await expect(timelineRows(page).nth(1).getByRole('link')).toHaveCount(0)
  })
})

// AC-123; UI Spec P7 Filtered and Empty / failed.
test('Show errors with only successful runs says nothing matches and keeps run-only issues to choose', async ({
  page,
}) => {
  await serve(page, {
    overview: catchUp,
    events: history([line('2026-12-12T11:00:00Z', 'daemon-started')], {
      errorsNow: [],
      issues: [],
    }),
    launches: REOPENED_RUNS,
    records: [JOURNEY_RECORD, EARLIER_RECORD],
    now: JOURNEY_NOW,
  })

  await page.goto('/events?show=errors')

  await expect(page.getByText('No records match these filters.')).toBeVisible()
  await expect(page.getByText('Nothing has been recorded yet.')).toHaveCount(0)
  await expect(
    page.getByRole('combobox', { name: 'Issue' }).getByRole('option', { name: /^GH-204/ })
  ).toHaveCount(1)
})

// UI Spec P7 Errors now; design § UI Error State Design (unreadable events make Errors now unknown).
test('events that stop being readable make Errors now unknown while their lines stay listed', async ({
  page,
}) => {
  await page.clock.install()
  await serve(page, {
    overview: catchUp,
    events: history(REOPENED.lines, { errorsNow: [] }),
    launches: REOPENED_RUNS,
    records: [JOURNEY_RECORD, EARLIER_RECORD],
    now: JOURNEY_NOW,
  })
  await page.goto('/events')
  await expect(timelineRows(page)).toHaveCount(5)
  await expect(page.getByRole('heading', { name: 'Errors now' })).toHaveCount(0)

  await page.route('**/api/v1/events*', (route) =>
    route.fulfill({ status: 500, json: { errors: { request: 'down' } } })
  )

  await page.clock.fastForward(5000)
  await expect(page.getByText('Not known while the events cannot be read.')).toBeVisible()
  await expect(timelineRows(page)).toHaveCount(5)
})

// UI Spec § Transition Conditions (a capacity wait leads to Pace and limits).
test('an issue waiting for a free place leads to the limit in Pace and limits', async ({
  page,
}) => {
  await serve(page, { overview: working, now: NOW })
  await page.goto('/')

  const row = workRow(page, 'ACME-147')
  await expect(row).toContainText(
    'Starts when ACME-141 or ACME-144 ends: Settings limits how many run at once'
  )
  await row.getByRole('link', { name: 'Settings limits how many run at once' }).click()

  await expect(page).toHaveURL('/settings/safety')
  await expect(page.getByRole('form', { name: 'Pace and limits' })).toBeVisible()
})

// AC-123, AC-046, AC-076; design § UI Action - API Contract Mapping (Download).
test('the Records download names the selected scope', async ({ page }) => {
  const sent = await serve(page, {
    overview: catchUp,
    events: REOPENED,
    launches: REOPENED_RUNS,
    records: [JOURNEY_RECORD, EARLIER_RECORD],
    now: JOURNEY_NOW,
  })
  let failures = 1
  await page.route('**/api/v1/export*', async (route) => {
    if (failures > 0) {
      failures -= 1
      await route.fulfill({ status: 500, json: { errors: { request: 'down' } } })
    } else {
      await route.fallback()
    }
  })
  const scope = `/export?scope=${encodeURIComponent('issue:GH-204')}`
  await page.goto('/events?issue=GH-204')

  await page.getByRole('button', { name: 'Download GH-204 (.jsonl)' }).click()

  await expect(page.getByRole('status').filter({ hasText: 'download' })).toHaveText(
    'The download failed. Try again.'
  )

  const retried = page.waitForEvent('download')
  await page.getByRole('button', { name: 'Download GH-204 (.jsonl)' }).click()

  expect((await retried).suggestedFilename()).toBe('ovenspring-GH-204.jsonl')

  await page.getByRole('combobox', { name: 'Sprint' }).selectOption(EARLIER_SPRINT)
  const both = page.waitForEvent('download')
  await page.getByRole('button', { name: 'Download GH-204 across all sprints (.jsonl)' }).click()

  expect((await both).suggestedFilename()).toBe('ovenspring-GH-204.jsonl')
  // The refused first request is answered before the fixture API records it.
  expect(
    sent.filter((r) => r.path.startsWith('/export')).map((r) => `${r.method} ${r.path}`)
  ).toEqual([`GET ${scope}`, `GET ${scope}`])
})

// AC-115, AC-124, AC-126; UI Spec Golden State 2 (review), § SprintRecord, § Records (Sprints).
test.describe("the sprint record shows key results as written while running and the review's judgments with evidence at owner review", () => {
  const keyResults = (page: Page) =>
    page.getByRole('region', { name: 'Key results' }).getByRole('listitem')

  test('while the sprint runs its record shows the key results as written and its work as on Now', async ({
    page,
  }) => {
    await serve(page, {
      overview: catchUp,
      records: [JOURNEY_RECORD, EARLIER_RECORD],
      now: JOURNEY_NOW,
    })
    await page.goto('/')

    await page.getByRole('link', { name: 'Sprint record' }).click()

    await expect(page).toHaveURL(`/sprints#sprint-${JOURNEY_SPRINT}`)
    await expect(page.getByRole('heading', { level: 1 })).toHaveText(JOURNEY_RECORD.purpose)
    const main = page.getByRole('main')
    await expect(main).toContainText('Running · Begun Dec 12 · Cost $5.48 + pending + unreported')
    await expect(keyResults(page)).toHaveText(
      JOURNEY_KEY_RESULTS.map((text, i) => `${i + 1}.${text}`)
    )
    await expect(main).not.toContainText(/\b(Met|Not met|Not judged)\b|score|forecast|health/i)
    await expect(workRow(page, 'GH-208')).toContainText('Round 3 after two corrections')
    await expect(workRow(page, 'GH-208')).toContainText('In phase 2 h 6 min')
    await expect(workRow(page, 'GH-202')).toContainText('Merged')
  })

  // UI Spec P6 Active; design § UI Error State Design (P2–P6 partial).
  test('a running sprint whose overview cannot be read says its work is unknown rather than ended', async ({
    page,
  }) => {
    await serve(page, {
      overview: null,
      records: [JOURNEY_RECORD, EARLIER_RECORD],
      now: JOURNEY_NOW,
    })

    await page.goto(`/sprints#sprint-${JOURNEY_SPRINT}`)

    const main = page.getByRole('main')
    await expect(page.getByRole('heading', { level: 1 })).toHaveText(JOURNEY_RECORD.purpose)
    await expect(main).toContainText("This sprint's current work could not be read")
    await expect(main.getByText('ended without merging')).toHaveCount(0)
    await expect(page.getByRole('region', { name: 'Sprint work' })).toHaveCount(0)
  })

  test('a running sprint keeps its last read work marked as of that read when the overview fails', async ({
    page,
  }) => {
    await page.clock.install()
    await serve(page, {
      overview: catchUp,
      records: [JOURNEY_RECORD, EARLIER_RECORD],
      now: JOURNEY_NOW,
    })
    await page.goto(`/sprints#sprint-${JOURNEY_SPRINT}`)
    await expect(workRow(page, 'GH-208')).toBeVisible()

    await page.route('**/api/v1/overview', (route) =>
      route.fulfill({ status: 500, json: { errors: { request: 'down' } } })
    )

    await page.clock.fastForward(5000)
    await expect(page.getByText(/The dashboard lost contact with the factory/)).toBeVisible()
    await expect(workRow(page, 'GH-208')).toContainText('In phase 2 h 6 min')
  })

  test('at owner review each judgment opens its evidence and a target the review did not judge stays apart', async ({
    page,
  }) => {
    await serve(page, {
      overview: journeyAtReview,
      records: [JOURNEY_AT_REVIEW, EARLIER_RECORD],
      now: JOURNEY_NOW,
    })
    await page.goto('/')

    await page.getByRole('link', { name: 'Key results and evidence' }).first().click()

    await expect(page).toHaveURL(`/sprints#sprint-${JOURNEY_SPRINT}`)
    await expect(page.getByRole('main')).toContainText('Review waiting for you')
    const [rate, numbers, reminder] = [0, 1, 2].map((i) => keyResults(page).nth(i))
    if (rate === undefined || numbers === undefined || reminder === undefined) {
      throw new Error('three key results')
    }
    await expect(rate).toContainText(`Met${JOURNEY_KEY_RESULTS[0] ?? ''}`)
    const evidence = 'In the GH-208 tests a customer without a rate was billed at the default rate.'
    await expect(rate.getByText(evidence)).toBeHidden()
    await rate.getByText(/^Evidence/).click()
    await expect(rate.getByText(evidence)).toBeVisible()
    await expect(numbers).toContainText(`Not met${JOURNEY_KEY_RESULTS[1] ?? ''}`)
    const numbersEvidence = 'GH-202 merged, but the January 1 test still runs in local time.'
    await expect(numbers.getByText(numbersEvidence)).toBeHidden()
    await numbers.getByText(/^Evidence/).click()
    await expect(numbers.getByText(numbersEvidence)).toBeVisible()
    await expect(numbers).not.toContainText(evidence)
    // The third written key result has no judgment: it borrows none by position.
    await expect(reminder).toContainText(
      `Not judged${JOURNEY_KEY_RESULTS[2] ?? ''}The review recorded no judgment or evidence for this key result.`
    )
    await expect(reminder.getByText(/^Evidence/)).toHaveCount(0)

    await page.getByText('Issues and endings').click()
    await expect(workRow(page, 'GH-205')).toContainText('Held for the review')
    await page.getByText('Working agreements').click()
    await expect(page.getByText('Proposed, not yet applied: common.md.')).toBeVisible()
  })

  test("an ended sprint's record in Records shows its dates, cost, endings and agreement changes, and downloads", async ({
    page,
  }) => {
    const sent = await serve(page, {
      overview: catchUp,
      records: [JOURNEY_RECORD, EARLIER_RECORD],
      now: JOURNEY_NOW,
    })
    await page.goto('/sprints')

    const records = page.getByRole('navigation', { name: 'Records' })
    await expect(records.getByRole('link', { name: 'Sprints' })).toHaveAttribute(
      'aria-current',
      'page'
    )
    const entries = page.getByRole('main').getByRole('listitem')
    await expect(entries).toHaveCount(2)
    await expect(entries.first()).toContainText(
      'Dec 12 · Running · Cost $5.48 + pending + unreported'
    )
    await expect(entries.first()).not.toContainText('key results met')
    await expect(entries.nth(1)).toContainText(
      'Dec 1 · Reviewed · 1 of 2 key results met · Cost $22.10 + unreported'
    )

    await page.getByRole('link', { name: EARLIER_RECORD.purpose }).click()

    await expect(page).toHaveURL(`/sprints#sprint-${EARLIER_SPRINT}`)
    await expect(page.getByRole('heading', { level: 1 })).toHaveText(EARLIER_RECORD.purpose)
    const main = page.getByRole('main')
    await expect(main).toContainText('Reviewed · Dec 1 – Dec 8 · Cost $22.10 + unreported')
    await page.getByText('Issues and endings').click()
    const gh208 = page.getByRole('link', { name: /^GH-208/ })
    await expect(main.getByRole('listitem').filter({ has: gh208 })).toContainText('Dropped')
    await expect(main.getByRole('link', { name: /^GH-208/ })).toHaveAttribute(
      'href',
      `/issues/GH-208?sprint=${EARLIER_SPRINT}`
    )
    await page.getByText('Working agreements').click()
    await expect(page.getByText('Changed: executor.md.')).toBeVisible()

    const saved = page.waitForEvent('download')
    await page.getByRole('button', { name: `Download sprint ${EARLIER_SPRINT} (.jsonl)` }).click()

    expect((await saved).suggestedFilename()).toBe(`ovenspring-sprint-${EARLIER_SPRINT}.jsonl`)
    expect(sent.map((r) => r.path)).toContain(
      `/export?scope=${encodeURIComponent(`sprint:${EARLIER_SPRINT}`)}`
    )
  })
})

// Golden State 5; design § Early Verification Point (browser half).
test('two role drafts survive Access and a refusal on the inactive tab, then save together', async ({
  page,
}) => {
  const sent = await serve(page, {
    launch: R301,
    settings: {
      ...settings,
      config: { ...settings.config, agents: { permissions: 'auto', mcp: ['context7', 'docs'] } },
    },
    saves: [
      {
        section: 'access',
        config: { agents: { permissions: 'bypass', mcp: ['context7', 'docs'] } },
      },
      { section: 'role-edits', errors: { 'roles.executor.skills': EXCLUDED } },
      { section: 'role-edits' },
    ],
  })
  await page.goto('/settings/agents?role=reviewer&run=r-301')
  const source = page.getByRole('link', { name: /Back to the run: Code review · GH-208/ })
  await expect(source).toHaveAttribute('href', '/runs/r-301')
  await expect(roleTab(page, 'Reviewer')).toHaveAttribute('aria-current', 'page')

  const reviewer = page.getByRole('form', { name: 'Reviewer role' })
  await reviewer.getByRole('checkbox', { name: /payments-domain/ }).uncheck()
  await reviewer
    .getByRole('textbox', { name: 'Append to each reviewer prompt' })
    .fill('Quote the line.')
  await roleTab(page, 'Executor').click()
  const executor = page.getByRole('form', { name: 'Executor role' })
  await executor.getByRole('radio', { name: 'Codex' }).check()
  await executor.getByRole('textbox', { name: 'Model' }).fill('gpt-5.5')
  await executor.getByRole('checkbox', { name: /payments-domain/ }).check()
  await roleTab(page, 'Reviewer').click()
  await expect(roleTab(page, 'Reviewer')).toBeFocused()

  await settingsLink(page, /^Access for all roles/).click()
  await expect(page).toHaveURL('/settings/access?role=reviewer&run=r-301')
  await expect(settingsLink(page, /^Agent roles · Edited/)).toBeVisible()
  const access = page.getByRole('form', { name: 'Access for all roles' })
  await expect(access.getByRole('checkbox', { name: /docs no longer defined/ })).toBeChecked()
  await access.getByRole('radio', { name: 'Bypass' }).check()
  await access.getByRole('button', { name: 'Save changes' }).click()
  await expect(access.getByRole('status')).toHaveText('Saved.')
  expect(puts(sent)).toEqual([
    {
      method: 'PUT',
      path: '/settings/access',
      body: {
        agents: { permissions: 'bypass', mcp: ['context7', 'docs'] },
        guard: { deny: ['terraform apply *'] },
      },
    },
  ])

  await settingsLink(page, /^Agent roles/).click()
  await expect(page).toHaveURL('/settings/agents?role=reviewer&run=r-301')
  await expect(roleTab(page, 'Reviewer')).toHaveAttribute('aria-current', 'page')
  await expect(roleTab(page, 'Reviewer · Edited')).toBeVisible()
  await expect(roleTab(page, 'Executor · Edited')).toBeVisible()
  await expect(source).toBeVisible()
  await expect(page.getByText(/^Access for all roles · Bypass/)).toBeVisible()
  await expect(
    reviewer.getByRole('textbox', { name: 'Append to each reviewer prompt' })
  ).toHaveValue('Quote the line.')

  await reviewer.getByRole('button', { name: 'Save 2 roles' }).click()
  await expect(page.getByRole('alert')).toHaveText(
    'Nothing was saved. Correct Executor and save the roles again.'
  )
  await expect(roleTab(page, 'Executor · Edited')).toHaveAttribute('aria-current', 'page')
  const skill = executor.getByRole('checkbox', { name: /payments-domain/ })
  await expect(skill).toBeFocused()
  await expect(executor.getByRole('group', { name: 'Repository skills' })).toContainText(EXCLUDED)
  await expect(executor.getByRole('textbox', { name: 'Model' })).toHaveValue('gpt-5.5')

  await skill.uncheck()
  await executor.getByRole('button', { name: 'Save 2 roles' }).click()
  await expect(executor.getByRole('status')).toHaveText('Role changes saved.')
  await expect(executor.getByRole('status')).toBeFocused()
  await expect(page.getByText('· Edited')).toHaveCount(0)
  await expect(source).toBeVisible()
  const roleEdits = {
    method: 'PUT',
    path: '/settings/role-edits',
    body: {
      roles: [
        { role: 'executor', cli: 'codex', model: 'gpt-5.5', effort: null, skills: [], append: '' },
        {
          role: 'reviewer',
          cli: 'codex',
          model: 'gpt-5.5',
          effort: 'high',
          skills: [],
          append: 'Quote the line.',
        },
      ],
    },
  }
  expect(puts(sent).slice(1)).toEqual([
    {
      ...roleEdits,
      body: {
        roles: [
          { ...roleEdits.body.roles[0], skills: ['payments-domain'] },
          roleEdits.body.roles[1],
        ],
      },
    },
    roleEdits,
  ])
})

// Golden State 5 ("Repeat with Cancel all").
test('Cancel in Access affects only Access and Cancel all restores every role', async ({
  page,
}) => {
  const sent = await serve(page)
  await page.goto('/settings')
  const lead = page.getByRole('form', { name: 'Lead role' })
  await lead.getByRole('textbox', { name: 'Append to each lead prompt' }).fill('Plan small.')
  await roleTab(page, 'Analyzer').click()
  const analyzer = page.getByRole('form', { name: 'Analyzer role' })
  await analyzer.getByRole('textbox', { name: 'Model' }).fill('claude-haiku-5-5')

  await page
    .getByText(/^Access for all roles · Auto/)
    .getByRole('link')
    .click()
  const access = page.getByRole('form', { name: 'Access for all roles' })
  await access.getByRole('checkbox', { name: /github/ }).check()
  await access.getByRole('button', { name: 'Cancel' }).click()
  await expect(access.getByRole('status')).toHaveText('Changes discarded.')
  await expect(access.getByRole('status')).toBeFocused()
  await expect(access.getByRole('checkbox', { name: /github/ })).not.toBeChecked()

  await settingsLink(page, /^Agent roles · Edited/).click()
  await expect(roleTab(page, 'Analyzer · Edited')).toHaveAttribute('aria-current', 'page')
  await expect(roleTab(page, 'Lead · Edited')).toBeVisible()
  await expect(analyzer.getByRole('textbox', { name: 'Model' })).toHaveValue('claude-haiku-5-5')
  await analyzer.getByRole('button', { name: 'Cancel all' }).click()
  await expect(analyzer.getByRole('status')).toHaveText('All role changes discarded.')
  await expect(analyzer.getByRole('textbox', { name: 'Model' })).toHaveValue('')
  await expect(
    analyzer.getByRole('textbox', { name: 'Append to each analyzer prompt' })
  ).toHaveValue('Count merged pull requests by week.')
  await roleTab(page, 'Lead').click()
  await expect(lead.getByRole('textbox', { name: 'Append to each lead prompt' })).toHaveValue('')
  await expect(page.getByText('· Edited')).toHaveCount(0)
  expect(puts(sent)).toEqual([])
})

// Design § Settings tasks (CLI switch paragraph).
test("switching a role's CLI clears model and effort and names the skills it removes", async ({
  page,
}) => {
  await serve(page)
  await page.goto('/settings/agents?role=reviewer')
  const reviewer = page.getByRole('form', { name: 'Reviewer role' })
  const instructions = reviewer.getByRole('textbox', { name: 'Append to each reviewer prompt' })
  await instructions.fill('Quote the line.')
  await expect(reviewer.getByRole('textbox', { name: 'Model' })).toHaveValue('gpt-5.5')
  await expect(reviewer.getByRole('checkbox', { name: /payments-domain/ })).toBeChecked()

  await reviewer.getByRole('radio', { name: 'Claude Code' }).check()

  await expect(reviewer.getByRole('textbox', { name: 'Model' })).toHaveValue('')
  const effort = reviewer.getByRole('combobox', { name: 'Effort' })
  await expect(effort).toHaveValue('')
  await expect(effort.getByRole('option', { selected: true })).toHaveText("Claude Code's default")
  await expect(reviewer.getByText(/Removed from this role/)).toHaveText(
    'Note: Removed from this role: payments-domain. Claude Code loads skills from .claude/skills only.'
  )
  await expect(reviewer.getByRole('checkbox', { name: /payments-domain/ })).toHaveCount(0)
  await expect(instructions).toHaveValue('Quote the line.')
  await expect(reviewer.getByText(/your own Antigravity hooks/)).toHaveCount(0)

  await reviewer.getByRole('radio', { name: 'Antigravity' }).check()
  await expect(reviewer.getByText(/your own Antigravity hooks/)).toBeVisible()
  await expect(effort.getByRole('option', { name: /^max/ })).toHaveCount(0)
  await expect(roleTab(page, 'Reviewer · Edited')).toContainText('Antigravity · Default effort')
})

// AC-125, AC-083; UI Spec Golden State 6 (first clause).
test('pace and limits keep round limits and escalation separate in one save', async ({ page }) => {
  const sent = await serve(page, {
    saves: [
      { section: 'limits', config: { limits: { issues_at_once: 3, escalation: 3 } } },
      { section: 'limits', config: { limits: settings.config.limits } },
    ],
  })
  await page.goto('/settings/safety')
  const form = page.getByRole('form', { name: 'Pace and limits' })
  const reviews = form.getByRole('textbox', { name: 'Review rounds' })
  const escalation = form.getByRole('textbox', { name: 'Send-backs before the lead asks you' })
  await expect(reviews).toHaveValue('')
  await expect(reviews).toHaveAttribute('placeholder', 'No limit')
  await expect(form.getByText(/The lead steps in when either limit is reached\./)).toBeVisible()
  await expect(escalation).toHaveAccessibleDescription(/the lead asks you before sending/)

  await escalation.fill('3')
  await form.getByRole('button', { name: 'Save changes' }).click()
  await expect(form.getByRole('status')).toHaveText('Saved.')
  await expect(escalation).toHaveValue('3')

  await escalation.fill('')
  await form.getByRole('button', { name: 'Save changes' }).click()
  await expect(form.getByRole('status')).toHaveText('Saved.')
  await expect(escalation).toHaveValue('')
  await expect(escalation).toHaveAttribute('placeholder', 'Off')
  expect(puts(sent)).toEqual([
    {
      method: 'PUT',
      path: '/settings/limits',
      body: { issues_at_once: 3, review_rounds: null, fix_ci_rounds: null, escalation: 3 },
    },
    {
      method: 'PUT',
      path: '/settings/limits',
      body: { issues_at_once: 3, review_rounds: null, fix_ci_rounds: null, escalation: null },
    },
  ])
})

// Design § State Transitions and Invariants (conflicting actions), § Error Handling (write
// uncertainty).
test('an uncertain save whose settings cannot be read again sends nothing more until they are read', async ({
  page,
}) => {
  await serve(page)
  await page.goto('/settings/safety')
  const form = page.getByRole('form', { name: 'Pace and limits' })
  const escalation = form.getByRole('textbox', { name: 'Send-backs before the lead asks you' })
  await expect(escalation).toHaveValue('')
  const writes: string[] = []
  await page.route('**/api/v1/settings/limits', (route) => {
    writes.push(route.request().method())
    return route.fulfill({ status: 500, json: { errors: { request: 'lost' } } })
  })
  const unreadable = (route: Route) =>
    route.fulfill({ status: 500, json: { errors: { request: 'down' } } })
  await page.route('**/api/v1/settings', unreadable)

  await escalation.fill('3')
  await form.getByRole('button', { name: 'Save changes' }).click()
  await expect(form.getByRole('alert')).toContainText('could not be read again')
  await form.getByRole('button', { name: 'Save changes' }).click()
  await expect(form.getByRole('alert')).toContainText('could not be read again')
  expect(writes).toEqual(['PUT'])
  await expect(escalation).toHaveValue('3')

  await page.unroute('**/api/v1/settings', unreadable)
  await form.getByRole('button', { name: 'Save changes' }).click()
  await expect(form.getByRole('alert')).toContainText('The settings were read again')
  expect(writes).toEqual(['PUT'])
  await expect(escalation).toHaveValue('3')
})

// AC-125, AC-128; design § Settings tasks (Connections paragraph), § Integration Verification
// Points bullet 3.
test('a Connections form sends only the edited groups and a recheck sends the saved values', async ({
  page,
}) => {
  const sent = await serve(page, {
    saves: [
      { section: 'connections' },
      { section: 'connections', held: [{ credential: 'github-token', ending: 'irst' }] },
      {
        section: 'connections',
        config: { tracker: settings.config.tracker },
        held: [
          { credential: 'github-token', ending: 'irst' },
          { credential: 'linear-api-key', ending: 'irst' },
        ],
      },
      { section: 'connections' },
    ],
    settings: {
      ...settings,
      config: { ...settings.config, tracker: { kind: 'github', depth: 1 } },
      held: settings.held.filter((h) => h.credential !== 'linear-api-key'),
    },
  })
  await page.goto('/settings/connections')
  const form = page.getByRole('form', { name: 'GitHub and issue tracker' })
  const save = form.getByRole('button', { name: 'Check and save' })
  await expect(form.getByRole('textbox', { name: 'Team key' })).toHaveCount(0)

  await form.getByRole('button', { name: 'Check GitHub again' }).click()
  await expect(form.getByRole('status')).toHaveText('GitHub checked.')

  await form.getByText('Use a GitHub token').click()
  await form.getByRole('textbox', { name: 'GitHub token' }).fill('ghp_first')
  await save.click()
  await expect(form.getByRole('status')).toHaveText('Saved.')

  await form.getByRole('radio', { name: /Linear/ }).check()
  await form.getByRole('textbox', { name: 'Team key' }).fill('ACME')
  await form.getByRole('textbox', { name: 'API key' }).fill('lin_api_first')
  await save.click()
  await expect(form.getByRole('status')).toHaveText('Saved.')

  await expect(form.getByText(/Saved, ending in irst\./)).toHaveCount(2)
  await form.getByRole('button', { name: 'Replace GitHub token' }).click()
  await form.getByRole('textbox', { name: 'GitHub token' }).fill('ghp_second')
  await form.getByRole('textbox', { name: 'Sub-issue depth' }).fill('2')
  await save.click()
  await expect(form.getByRole('status')).toHaveText('Saved.')

  const linear = { kind: 'linear', team: 'ACME', filter: null, apiKey: 'lin_api_first' }
  expect(puts(sent).map(({ path, body }) => ({ path, body }))).toEqual([
    { path: '/settings/connections', body: { github: { githubToken: null }, tracker: null } },
    {
      path: '/settings/connections',
      body: { github: { githubToken: 'ghp_first' }, tracker: null },
    },
    { path: '/settings/connections', body: { github: null, tracker: { ...linear, depth: 1 } } },
    {
      path: '/settings/connections',
      body: {
        github: { githubToken: 'ghp_second' },
        tracker: { kind: 'linear', team: 'ACME', filter: null, depth: 2, apiKey: null },
      },
    },
  ])
  for (const token of ['ghp_first', 'ghp_second', 'lin_api_first']) {
    expect(sent.some((r) => r.path.includes(token))).toBe(false)
    expect(page.url()).not.toContain(token)
  }
})

// Design § Settings tasks (Connections: an unavailable Linear service cannot block token repair).
test('a GitHub token is replaced while Linear has no key held', async ({ page }) => {
  const sent = await serve(page, {
    saves: [{ section: 'connections' }],
    settings: {
      ...settings,
      config: { ...settings.config, tracker: { kind: 'linear', team: 'ACME', depth: 1 } },
      held: settings.held.filter((h) => h.credential !== 'linear-api-key'),
    },
  })
  await page.goto('/settings/connections')
  const form = page.getByRole('form', { name: 'GitHub and issue tracker' })

  await form.getByText('Use a GitHub token').click()
  await form.getByRole('textbox', { name: 'GitHub token' }).fill('ghp_repaired')
  await form.getByRole('button', { name: 'Check and save' }).click()

  await expect(form.getByRole('status')).toHaveText('Saved.')
  expect(puts(sent).map(({ path, body }) => ({ path, body }))).toEqual([
    {
      path: '/settings/connections',
      body: { github: { githubToken: 'ghp_repaired' }, tracker: null },
    },
  ])
})

// AC-113, AC-048, AC-069; UI Spec § Layout Constraints and MergeReview.
test('Merge and review reflows at 320 CSS px with each Remove in its kind and a refused field in view', async ({
  page,
}) => {
  const long = 'Changes to when we charge a customer, retry a failed payment or issue a refund '
  await serve(page, {
    settings: {
      ...settings,
      config: {
        ...settings.config,
        person_reviews: { payments: long.repeat(4), pricing: 'Plans and prices customers see.' },
      },
    },
  })
  await page.setViewportSize({ width: 320, height: 640 })
  await page.goto('/settings/merging')
  const form = page.getByRole('form', { name: 'Merge and review' })

  for (const n of [1, 2]) {
    const kind = form.getByRole('group', { name: `Review kind ${n}` })
    await expect(kind.getByRole('button', { name: `Remove kind ${n}` })).toBeVisible()
  }
  const description = form
    .getByRole('group', { name: 'Review kind 1' })
    .getByRole('textbox', { name: 'Changes covered' })
  const box = await description.boundingBox()
  expect(box?.height ?? 0).toBeGreaterThan(60)

  const name = form
    .getByRole('group', { name: 'Review kind 2' })
    .getByRole('textbox', { name: 'Name' })
  await name.fill('payments')
  await form.getByRole('button', { name: 'Save changes' }).click()
  await expect(name).toBeFocused()
  await expect(name).toHaveAccessibleDescription('Use a different name for each kind.')
  const field = await name.boundingBox()
  const actions = await form.getByRole('button', { name: 'Cancel' }).boundingBox()
  expect((field?.y ?? 0) + (field?.height ?? 0)).toBeLessThanOrEqual(actions?.y ?? 0)
  expect(await overflow(page)).toBe(0)
})

// Recovery AC-036–037; UI Spec Golden State 6 (remedies lead to the owning control).
test('each Settings remedy opens the task holding the control that fixes it', async ({ page }) => {
  await serve(page, { overview: missing, events: EVENTS.off })

  await page.goto('/')
  await page.getByRole('link', { name: 'Change the Slack tokens in Settings' }).click()
  await expect(page).toHaveURL('/settings/communication')
  await expect(page.getByRole('button', { name: 'Replace Bot token' })).toBeVisible()

  await page.goto('/')
  await page.getByRole('link', { name: 'Change the Linear key in Settings' }).click()
  await expect(page).toHaveURL('/settings/connections')
  await expect(page.getByRole('button', { name: 'Replace API key' })).toBeVisible()

  await page.goto('/events')
  await page.getByRole('link', { name: 'Turn them on in Settings' }).click()
  await expect(page).toHaveURL('/settings/communication')
  await expect(page.getByRole('checkbox', { name: /Send error notices/ })).toBeVisible()
})

// Design § Security Considerations (agent Markdown: safe links, no automatic external loading).
test('a run message loads no image from outside and links only to web pages', async ({ page }) => {
  const outside: string[] = []
  await page.route('https://images.example.test/**', (route) => {
    outside.push(route.request().url())
    return route.abort()
  })
  await serve(page, {
    launch: {
      ...R301,
      messages: [
        '![build badge](https://images.example.test/badge.svg)',
        'See [the pull request](https://github.com/acme/storefront/pull/57) or [mail](mailto:owner@example.test).',
      ],
    },
  })

  await page.goto('/runs/r-301')

  const session = page.getByRole('region', { name: 'Session' })
  await expect(session).toContainText('[image: build badge]')
  await expect(session.locator('img')).toHaveCount(0)
  await expect(session.getByRole('link', { name: /the pull request/ })).toHaveAttribute(
    'href',
    'https://github.com/acme/storefront/pull/57'
  )
  await expect(session.getByRole('link', { name: /mail/ })).toHaveCount(0)
  await expect(session).toContainText('or mail.')
  expect(outside).toEqual([])
})

// AC-113, AC-048; UI Spec § Layout Constraints, § Accessibility Requirements (reflow).
test('owner journey pages reflow at 320 CSS px with each action beside its row', async ({
  page,
}) => {
  const long = 'x'.repeat(240)
  await serve(page, {
    launch: {
      ...R301,
      model: `claude-opus-5-5-with-a-long-${long}`,
      messages: [`A path: \`src/${long}.ts\``, `\`\`\`\n${long}\n\`\`\``],
    },
  })
  await page.setViewportSize({ width: 320, height: 800 })

  await page.goto('/runs/r-301')

  await expect(page.getByRole('link', { name: 'Edit reviewer settings' })).toBeVisible()
  expect(await overflow(page)).toBe(0)
})

test('Now and an issue page reflow at 320 CSS px with each request beside its issue', async ({
  page,
}) => {
  const long = 'x'.repeat(240)
  await serve(page, {
    overview: {
      ...requests,
      issues: requests.issues.map((i) =>
        i.key === 'GH-204' ? { ...i, title: `Remind customers ${long}` } : i
      ),
    },
    issue: { ...GH208_LIVE, documents: [`docs/design/${long}.md`] },
    now: JOURNEY_NOW,
  })
  await page.setViewportSize({ width: 320, height: 800 })

  await page.goto('/')

  const gh208 = workRow(page, 'GH-208')
  await expect(gh208.getByRole('link', { name: /Merge #57 on GitHub/ })).toBeVisible()
  await expect(gh208).toContainText('In phase 2 h 6 min')
  await expect(gh208).toContainText('Issue cost $1.85')
  await expect(workRow(page, 'GH-204').getByRole('link', { name: /Answer in Slack/ })).toBeVisible()
  expect(await overflow(page)).toBe(0)

  await page.goto('/issues/GH-208')

  await page.getByText('Documents').click()
  await expect(page.getByText(`docs/design/${long}.md`)).toBeVisible()
  await expect(page.getByText('Cancel this issue…')).toBeVisible()
  expect(await overflow(page)).toBe(0)
})

// AC-113, AC-123; UI Spec § Layout Constraints, § Accessibility Requirements (reflow).
test('Records with both filters and the goal editor reflow at 320 CSS px', async ({ page }) => {
  const long = 'x'.repeat(240)
  await serve(page, {
    overview: { ...catchUp, goal: `Small firms get paid on time ${long}` },
    events: {
      ...REOPENED,
      issues: [{ key: 'GH-204', title: `Remind customers of overdue invoices ${long}` }],
    },
    launches: REOPENED_RUNS,
    records: [JOURNEY_RECORD, EARLIER_RECORD],
    now: JOURNEY_NOW,
  })
  await page.setViewportSize({ width: 320, height: 800 })

  await page.goto(`/events?sprint=${EARLIER_SPRINT}&issue=GH-204`)

  await expect(timelineRows(page)).toHaveCount(2)
  await expect(
    page.getByRole('button', { name: 'Download GH-204 across all sprints (.jsonl)' })
  ).toBeVisible()
  expect(await overflow(page)).toBe(0)

  await page
    .getByRole('region', { name: 'Product goal' })
    .getByRole('link', { name: 'Rewrite' })
    .click()

  await expect(page.getByRole('button', { name: 'Save goal' })).toBeVisible()
  expect(await overflow(page)).toBe(0)
})
