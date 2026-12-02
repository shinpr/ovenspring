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

test("a run's prototype page frames that run's copy", async ({ page }) => {
  const sent = await serve(page, {
    issueRuns: { [S]: { ...dropped, prototype: true } },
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
