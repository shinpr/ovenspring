import { expect, type Page, test } from '@playwright/test'
import {
  addressing,
  addressingRun,
  addressingRuns,
  detailOf,
  inReview,
  notStartedRuns,
  reviewFailed,
  reviewing,
  reviewingRuns,
  runs,
} from '../src/fixtures/issue.ts'
import { addressingFeedback, GOAL } from '../src/fixtures/overview.ts'
import tokens from '../tokens/tokens.json' with { type: 'json' }
import { serve } from './support.ts'

test('golden states 1, 5 and 6: from Now to an issue and the run under way', async ({ page }) => {
  await serve(page)
  await page.goto('/')

  await expect(page.getByRole('region', { name: 'Product goal' })).toContainText(GOAL)
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Working')
  await expect(page.getByText('2 of 7 ended')).toBeVisible()
  await page.getByRole('link', { name: inReview.title }).click()

  await expect(page.getByRole('heading', { level: 1 })).toHaveText(inReview.title)
  await expect(page.getByRole('region', { name: 'Product goal' })).toContainText(GOAL)
  const path = page.getByRole('region', { name: 'Path' })
  await path.getByRole('button', { name: 'follow' }).click()
  const run = page.getByRole('dialog')
  await expect(run.getByRole('heading', { level: 2 })).toHaveText(
    'Executor is judging the 4 findings'
  )
  await expect(run.getByText(/checking whether the SQL is built/)).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(run).toBeHidden()
})

test('the goal is rewritten from the band on its own page', async ({ page }) => {
  const sent = await serve(page)
  await page.goto('/activity')

  await page.getByRole('link', { name: 'Rewrite…' }).click()
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Rewrite the product goal')
  await expect(page.getByText(/sprint under way keeps its purpose/)).toBeVisible()
  const field = page.getByRole('textbox', { name: 'New goal' })
  await field.fill('Shoppers return a product without contacting support.')
  await page.getByRole('button', { name: 'Save the new goal' }).click()

  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Working')
  await expect(page.getByRole('region', { name: 'Product goal' })).toContainText(
    'Shoppers return a product without contacting support.'
  )
  expect(sent.filter((r) => r.method === 'PUT')).toEqual([
    {
      method: 'PUT',
      path: '/goal',
      body: { text: 'Shoppers return a product without contacting support.' },
    },
  ])
})

test('a factory that does not answer is said to be out of contact', async ({ page }) => {
  await serve(page, { overview: null })
  await page.goto('/')

  await expect(page.getByRole('alert')).toContainText('ovenspring start')
})

test('contact lost after an answer keeps the page and names the time of the last answer', async ({
  page,
}) => {
  await serve(page)
  await page.goto('/')
  await expect(page.getByText('Results page for attribute search')).toBeVisible()

  await page.route('**/api/v1/overview', (route) =>
    route.fulfill({ status: 500, json: { errors: { request: 'down' } } })
  )
  await expect(page.getByText('The dashboard lost contact with the factory')).toBeVisible({
    timeout: 10_000,
  })
  // The page's clock is fixed: the time named is the last answer's, in the browser's zone.
  await expect(page.getByText(/Last contact \d{1,2}:\d{2}\./)).toBeVisible()
  await expect(page.getByText('Results page for attribute search')).toBeVisible()
})

test('a configuration the factory cannot use is said once, by the status', async ({ page }) => {
  await serve(page, { configError: 'roles.lead.skills: payments-domain is not in the repository' })
  await page.goto('/')

  await expect(page.getByRole('heading', { name: 'Settings not applied', level: 1 })).toBeVisible()
  await expect(page.getByText(/The configuration cannot be used, so no work starts/)).toBeHidden()
})

// The review-feedback cases serve the production bundle with only the API as a fixture. Wording
// rules for every review name are the vocabulary unit tests'; these keep one representative name.

declare global {
  interface Window {
    /** The URLs of the answers the page has parsed, each recorded after the parse's continuations. */
    parsed?: string[]
  }
}

/** The issue page's status line, by how it starts. */
const statusLine = (page: Page, starts: RegExp) => page.locator('p').filter({ hasText: starts })

const failureColor = `rgb(${tokens.color.light.fail.$value.components.map((c) => Math.round(c * 255)).join(', ')})`

test('an unsettled review reads as the lead addressing its feedback, and follows the lead', async ({
  page,
}) => {
  const sent = await serve(page, {
    overview: addressingFeedback,
    issue: addressing,
    launches: [...runs, ...addressingRuns],
    launch: detailOf(addressingRun),
  })
  await page.goto('/')

  await page.getByRole('button', { name: 'Addressing design review feedback' }).click()
  const run = page.getByRole('dialog')
  await expect(run.getByRole('heading', { level: 2 })).toHaveText('Lead is looking into a problem')
  expect(sent.map((r) => r.path)).toContain(`/launches/${addressingRun.id}`)
  await expect(page.getByText(/Problem:/)).toHaveCount(0)
  await page.keyboard.press('Escape')
  await expect(run).toBeHidden()

  await page.getByRole('link', { name: addressing.title }).click()
  const line = statusLine(page, /^Lead is addressing design review feedback · for /)
  await expect(line).toBeVisible()
  await expect(line.getByRole('button', { name: 'follow' })).toBeVisible()
  const colors = await line.evaluate((p) =>
    [p, ...p.querySelectorAll('*')].map((part) => getComputedStyle(part).color)
  )
  expect(colors).not.toContain(failureColor)
})

test("before the lead's run starts, an unsettled review follows no run and names no one", async ({
  page,
}) => {
  const sent = await serve(page, {
    overview: addressingFeedback,
    issue: addressing,
    launches: [...runs, ...notStartedRuns],
    delay: { '/launches?issue=ACME-148': 1000 },
  })
  // No network event marks when the follow has acted on its answer, which is parsed in the page:
  // record each parsed answer's URL from a timer, which runs after the parse's continuations.
  await page.addInitScript(() => {
    const parsed: string[] = []
    window.parsed = parsed
    const json = Response.prototype.json
    Response.prototype.json = async function (this: Response): Promise<unknown> {
      const body: unknown = await json.call(this)
      setTimeout(() => parsed.push(this.url), 0)
      return body
    }
  })
  await page.goto('/')

  await page.getByRole('button', { name: 'Addressing design review feedback' }).click()
  await page.getByRole('button', { name: 'Judging findings' }).click()
  const run = page.getByRole('dialog')
  const heading = run.getByRole('heading', { level: 2 })
  await expect(heading).toHaveText('Executor is judging the 4 findings')
  await page.waitForFunction(() =>
    window.parsed?.some((url) => url.endsWith('/launches?issue=ACME-148'))
  )
  await expect(heading).toHaveText('Executor is judging the 4 findings')
  const opened = sent.map((r) => r.path)
  for (const row of notStartedRuns) {
    expect(opened).not.toContain(`/launches/${row.id}`)
  }
  await page.keyboard.press('Escape')
  await expect(run).toBeHidden()

  await page.getByRole('link', { name: addressing.title }).click()
  const line = statusLine(page, /^Addressing design review feedback · for /)
  await expect(line).toBeVisible()
  await expect(line).not.toContainText('Reviewer')
  await expect(line.getByRole('button', { name: 'follow' })).toHaveCount(0)
})

test('once the next review starts, the issue page names the review under way', async ({ page }) => {
  const next = reviewingRuns[0] ?? addressingRun
  await serve(page, {
    issue: reviewing,
    launches: reviewingRuns,
    launch: detailOf(next),
  })
  await page.goto(`/issues/${reviewing.key}`)

  const line = statusLine(page, /^Reviewer is reviewing the design/)
  await expect(line).toBeVisible()
  await expect(line.getByText('Reviewer', { exact: true })).not.toHaveCSS('color', failureColor)
  await line.getByRole('button', { name: 'follow' }).click()
  await expect(page.getByRole('dialog').getByRole('heading', { level: 2 })).toHaveText(
    'Reviewer is reviewing the design'
  )
})

test('a review that could not run still reads as a problem on the issue page', async ({ page }) => {
  await serve(page, { issue: reviewFailed, launches: [] })
  await page.goto(`/issues/${reviewFailed.key}`)

  await expect(page.getByText('The lead is handling a problem: Design review stopped')).toHaveCSS(
    'color',
    failureColor
  )
})
