// @lane: fixture-e2e
// Area: one sprint's run of an issue: Sprints lists each ended sprint's issues and links to that
// sprint's page of the issue, the issue and prototype pages read the run their URL names, and cancel
// is offered only on the working record's page and names the run it was offered for.
//
// Governing sources: docs/design/issue-record-lifetime-design.md ("Design"), § Acceptance Criteria >
// Past work on the dashboard, § Data Contracts > Dashboard API, § Integration Verification Points;
// docs/prd/dashboard-progress-prd.md AC-079.
//
// Proof contract shared by every test here: the production bundle in Chromium (playwright.config.ts),
// reached through the real router (App.tsx `issues/:key`, `issues/:key/prototype`, `sprints`),
// SprintsPage/SprintsView, IssuePage/IssueView, PrototypePage, `usePoll` and the API client. Only
// `/api/v1/**` is substituted, through `serve` in `e2e/support.ts`. That file answers an issue by
// path and query (`/issues/<key>?sprint=<id>`) once the client sends it, and records each request's
// path, query and body. The server's selection of a run (history entry vs working record, `live`,
// 404 for an unknown sprint) is proved by crates/cli/tests/issue_record_lifetime_int.rs and is not
// re-proved here. Each test proves only what the browser composition adds: the link built from a
// sprint row, the query the page sends, the frame's source, the cancel control's presence and its
// request body. Fixtures come from src/fixtures (typed by the generated `EndedSprint.issues`,
// `IssueDetail.sprint`, `IssueDetail.live`, `IssueDetail.begunAt`).

import { expect, test } from '@playwright/test'
import type { EndedSprint, IssueDetail, LaunchRow } from '../src/api/types.gen.ts'
import { ended, inReview, runs } from '../src/fixtures/issue.ts'
import { serve } from './support.ts'

/** K, the issue, and S, an ended sprint that worked on it before the running sprint. */
const K = inReview.key
const S = '20261117-0900'

/** S's run of K: dropped there, its title as it was then. */
const dropped: IssueDetail = {
  ...inReview,
  sprint: S,
  live: false,
  title: 'Find products by colour',
  pullRequest: null,
  now: {
    ...inReview.now,
    section: 'done',
    ended: 'dropped',
    endedAt: '2026-11-19T16:00:00Z',
  },
}

/** S, ended, with K among its issues. */
function sprintWithK(): EndedSprint {
  const [base] = ended
  if (base === undefined) {
    throw new Error('the fixture has no ended sprint')
  }
  return { ...base, id: S, issues: [{ key: K, title: dropped.title, ending: 'dropped' }] }
}

/** A launch of K, at `id`, run from `startedAt` to `endedAt` and costing `costUsd`. */
function launchOfK(id: string, startedAt: string, endedAt: string, costUsd: number): LaunchRow {
  const [base] = runs
  if (base === undefined) {
    throw new Error('the fixture has no runs')
  }
  return { ...base, id, issue: K, startedAt, endedAt, result: 'done', costUsd }
}

// AC: "When the owner opens Sprints, each ended sprint shall list its issues with key, title and
//     outcome (merged, closed, dropped, canceled, held), each linking to that issue's page for that
//     sprint"; "When the owner opens `/issues/{key}?sprint={id}`, the page shall show that sprint's
//     run of the issue".
// Behavior: Sprints with an ended sprint S whose issues include K (title T, ending dropped), and
//     two launches of K, one of S's run and one of the running sprint's -> the row shows T and the
//     dropped wording -> the owner follows K's link -> URL is `/issues/K?sprint=S`, the app
//     requested `/issues/K?sprint=S` and `/launches?issue=K&sprint=S`, the heading shows T, and the
//     path lists only S's launch (by its times) and the page counts only S's launch and its cost.
// @dependency: dashboard app (router, SprintsPage, IssuePage, API client), fixture API
test("an ended sprint's issue opens that sprint's run of the issue", async ({ page }) => {
  const inS = launchOfK(
    `20261118-100000-review-response-${K}.1`,
    '2026-11-18T10:00:00Z',
    '2026-11-18T10:12:00Z',
    0.25
  )
  const later = launchOfK(
    `20261121-163000-review-response-${K}.1`,
    '2026-11-21T16:30:00Z',
    '2026-11-21T16:45:00Z',
    1
  )
  const sent = await serve(page, {
    ended: [sprintWithK()],
    issueRuns: { [S]: dropped },
    launches: [inS, later],
    launchSprints: { [inS.id]: S },
  })
  await page.goto('/sprints')
  await page.getByText(/key results met/).click()
  const row = page.getByRole('listitem').filter({ hasText: dropped.title })
  await expect(row).toContainText('Dropped')

  await row.getByRole('link', { name: K }).click()

  await expect(page).toHaveURL(`/issues/${K}?sprint=${S}`)
  await expect(page.getByRole('heading', { level: 1 })).toHaveText(dropped.title)
  await expect(page.getByRole('button', { name: 'open run' })).toHaveCount(1)
  await expect(page.getByText('10:00–10:12')).toBeVisible()
  await expect(page.getByText('16:30–16:45')).toHaveCount(0)
  await expect(page.getByText('1 run. $0.25 so far.')).toBeVisible()
  const paths = sent.map((r) => r.path)
  expect(paths).toContain(`/issues/${K}?sprint=${S}`)
  expect(paths).toContain(`/launches?issue=${K}&sprint=${S}`)
})

// AC: "When a page shows a history entry ... the page shall offer no cancel. When the owner submits a
//     cancel from a page loaded for one run of a key ..." (Design › Data Contracts: the cancel body
//     carries the shown run's `begunAt`).
// Behavior (two cases, reported distinctly): (a) `/issues/K?sprint=S` answered with `live: false`
//     and a held run, the copy left in S when a held run moves on to the next sprint (the view
//     already hides cancel for a dropped run) -> no "Cancel issue…" button is present. (b)
//     `/issues/K` answered with `live: true`, a held run, and `begunAt` B -> "Cancel issue…" is
//     present -> the owner opens it, types words W and submits -> one `POST /issues/K/cancel` was
//     sent with body `{ words: W, begunAt: B }`.
// @dependency: dashboard app (IssuePage, IssueView, CancelPanel, API client), fixture API
test('a run that is not the working record offers no cancel', async ({ page }) => {
  // The copy left in S when a held run moved on to the next sprint.
  const heldCopy: IssueDetail = {
    ...dropped,
    now: { ...dropped.now, ended: 'held' },
  }
  await serve(page, { issueRuns: { [S]: heldCopy } })

  await page.goto(`/issues/${K}?sprint=${S}`)

  await expect(page.getByRole('heading', { level: 1 })).toHaveText(heldCopy.title)
  await expect(page.getByRole('button', { name: 'Cancel issue…' })).toHaveCount(0)
})

test('a cancel names the run its page shows', async ({ page }) => {
  const begunAt = '2026-11-22T08:15:00Z'
  const live: IssueDetail = {
    ...inReview,
    begunAt,
    now: { ...inReview.now, section: 'done', ended: 'held', endedAt: '2026-11-24T17:00:00Z' },
  }
  const sent = await serve(page, { issue: live })
  await page.goto(`/issues/${K}`)
  await page.getByRole('button', { name: 'Cancel issue…' }).click()
  await page.getByRole('textbox', { name: /Why/ }).fill('Not needed any more.')

  await page.getByRole('button', { name: 'Cancel the issue' }).click()

  await expect(page.getByText('Canceled. The work stops within seconds.')).toBeVisible()
  expect(sent.filter((r) => r.method === 'POST')).toEqual([
    {
      method: 'POST',
      path: `/issues/${K}/cancel`,
      body: { words: 'Not needed any more.', begunAt },
    },
  ])
})

// Behavior: `/issues/K` answers run A (`begunAt` A, live) -> the owner opens the cancel form and
//     types W -> the next poll answers run B of K (`begunAt` B, live, title T_B) -> the form opened
//     for A is gone, no cancel was sent, and the form the owner opens on B's page is empty; submitting
//     it sends `{ words: W_B, begunAt: B }`, never A's words or a cancel of B from A's form.
// @dependency: dashboard app (IssuePage, usePoll, IssueView, CancelPanel, API client), fixture API
test('a cancel form opened for one run does not cancel the next run of the key', async ({
  page,
}) => {
  const runA: IssueDetail = { ...inReview, begunAt: '2026-11-22T08:15:00Z' }
  const runB: IssueDetail = {
    ...inReview,
    title: 'Find products by colour, again',
    begunAt: '2026-11-26T09:00:00Z',
  }
  const sent = await serve(page, { issue: runA })
  await page.goto(`/issues/${K}`)
  await page.getByRole('button', { name: 'Cancel issue…' }).click()
  await page.getByRole('textbox', { name: /Why/ }).fill('About the first run.')
  // From here the page's polls answer run B, as the server does once B begins.
  await page.route(`**/api/v1/issues/${K}`, (route) => route.fulfill({ json: runB }))

  await expect(page.getByRole('heading', { level: 1 })).toHaveText(runB.title, { timeout: 10_000 })

  await expect(page.getByRole('region', { name: 'Cancel this issue' })).toBeHidden()
  expect(sent.filter((r) => r.method === 'POST')).toEqual([])
  await page.getByRole('button', { name: 'Cancel issue…' }).click()
  await expect(page.getByRole('textbox', { name: /Why/ })).toHaveValue('')
  await page.getByRole('textbox', { name: /Why/ }).fill('About the second run.')
  await page.getByRole('button', { name: 'Cancel the issue' }).click()
  await expect(page.getByText('Canceled. The work stops within seconds.')).toBeVisible()
  expect(sent.filter((r) => r.method === 'POST')).toEqual([
    {
      method: 'POST',
      path: `/issues/${K}/cancel`,
      body: { words: 'About the second run.', begunAt: runB.begunAt },
    },
  ])
})

// AC: "When a run's page advertises a prototype, `/issues/{key}/prototype?sprint={id}` shall serve
//     that run's copy".
// Behavior: `/issues/K?sprint=S` answered with a prototype -> the owner follows "Prototype" -> URL
//     is `/issues/K/prototype?sprint=S`, the app requested `/issues/K?sprint=S` for its heading, the
//     frame titled "Prototype of K" has src `/api/v1/issues/K/prototype?sprint=S`.
// @dependency: dashboard app (IssueView, PrototypePage, router), fixture API
test("a run's prototype page frames that run's copy", async ({ page }) => {
  const sent = await serve(page, {
    issueRuns: { [S]: { ...dropped, prototype: 'reference' } },
  })
  await page.goto(`/issues/${K}?sprint=${S}`)

  await page.getByRole('link', { name: 'Prototype' }).click()

  await expect(page).toHaveURL(`/issues/${K}/prototype?sprint=${S}`)
  await expect(page.getByRole('heading', { level: 1 })).toHaveText(`Prototype: ${dropped.title}`)
  await expect(page.getByTitle(`Prototype of ${K}`)).toHaveAttribute(
    'src',
    `/api/v1/issues/${K}/prototype?sprint=${S}`
  )
  expect(sent.filter((r) => r.path === `/issues/${K}?sprint=${S}`).length).toBeGreaterThan(0)
})
