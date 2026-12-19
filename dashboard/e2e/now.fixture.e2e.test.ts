import { expect, type Page, test } from '@playwright/test'
import {
  addressing,
  addressingRun,
  detailOf,
  inReview,
  reviewFailed,
  reviewing,
  reviewingRuns,
  runs,
} from '../src/fixtures/issue.ts'
import { addressingFeedback, GOAL, working } from '../src/fixtures/overview.ts'
import tokens from '../tokens/tokens.json' with { type: 'json' }
import { serve, whilePending } from './support.ts'

test('golden states 1, 5 and 6: from Now to an issue and the run under way', async ({ page }) => {
  await serve(page)
  await page.goto('/')

  await expect(page.getByRole('region', { name: 'Product goal' })).toContainText(GOAL)
  await expect(page.getByText('Factory working', { exact: true })).toBeVisible()
  await expect(page.getByRole('heading', { level: 1 })).toHaveText(
    'Shoppers can find a product by what it does, not only by its name.'
  )
  await page.getByRole('link', { name: new RegExp(inReview.title) }).click()

  await expect(page).toHaveURL(`/issues/${inReview.key}?sprint=${inReview.sprint}`)
  await expect(page.getByRole('heading', { level: 1 })).toHaveText(inReview.outcome ?? '')
  await expect(page.getByRole('region', { name: 'Product goal' })).toContainText(GOAL)
  await page.getByRole('list', { name: 'Runs, newest first' }).getByRole('link').first().click()
  await expect(page).toHaveURL(`/runs/${encodeURIComponent(runs[0]?.id ?? '')}`)
  await expect(page.getByRole('heading', { level: 1 })).toHaveText(
    'Executor is judging the 4 findings'
  )
  await expect(page.getByText(/checking whether the SQL is built/)).toBeVisible()
  await page.goBack()
  await expect(page.getByRole('heading', { level: 1 })).toHaveText(inReview.outcome ?? '')
})

test('a factory that does not answer is said to be out of contact', async ({ page }) => {
  await serve(page, { overview: null })
  await page.goto('/')

  await expect(page.getByRole('alert')).toContainText('ovenspring start')
})

const firstAnswer = new Date('2026-11-21T14:18:00Z')

for (const trigger of ['return', 'save']) {
  test(`a ${trigger} refreshes even with the first overview pending and ignores its late answer`, async ({
    page,
  }) => {
    await page.clock.install()
    await serve(page, { saves: trigger === 'save' ? [{ section: 'limits' }] : [] })
    const first = page.waitForRequest('**/api/v1/overview')
    const goal = page.getByRole('region', { name: 'Product goal' })
    await whilePending(
      page,
      '/overview',
      async (arrived) => {
        await page.goto(trigger === 'save' ? '/settings/safety' : '/')
        await arrived
        if (trigger === 'save') {
          await page.getByRole('textbox', { name: 'Review rounds' }).fill('4')
          await page.getByRole('button', { name: 'Save changes' }).click()
          await expect(
            page.getByRole('form', { name: 'Pace and limits' }).getByRole('status')
          ).toHaveText('Saved.')
        } else {
          await page.evaluate(() => document.dispatchEvent(new Event('visibilitychange')))
        }
        await expect(goal).toContainText(GOAL)
      },
      { json: { ...working, goal: 'Obsolete goal' } }
    )
    const response = await (await first).response()
    if (!response) {
      throw new Error('The first overview did not return')
    }
    await response.finished()
    await page.evaluate(
      () => new Promise<void>((resolve) => requestAnimationFrame(() => resolve()))
    )
    await expect(goal).toContainText(GOAL)
  })
}

test('setup recovers after consecutive failures and stops retrying', async ({ page }) => {
  await page.clock.install()
  await serve(page)
  let requests = 0
  await page.route('**/api/v1/setup', async (route) => {
    requests += 1
    if (requests <= 2) {
      await route.fulfill({ status: 500, json: {} })
    } else {
      await route.fallback()
    }
  })
  await page.goto('/')
  const warning = page.getByRole('alert')
  await expect(warning).toContainText('ovenspring start')
  await expect
    .poll(async () => {
      await page.clock.fastForward(5000)
      return requests
    })
    .toBe(3)
  await expect(page.getByText('Factory working', { exact: true })).toBeVisible()
  await expect(warning).toBeHidden()
  await page.clock.fastForward(5000)
  expect(requests).toBe(3)
})

test('contact lost after a slow first answer keeps the page and names the time of the last answer', async ({
  page,
}) => {
  await page.clock.install()
  // Only the first read succeeds. A poll that overtakes it would lose the work on screen.
  await serve(page, { now: firstAnswer, overview: null })
  await whilePending(
    page,
    '/overview',
    async (arrived) => {
      await page.goto('/')
      await arrived
      await page.clock.fastForward(5000)
    },
    { json: working }
  )
  await expect(page.getByText('Results page for attribute search')).toBeVisible()

  await page.clock.setFixedTime(new Date('2026-11-21T14:20:00Z'))
  await page.clock.fastForward(5000)
  await expect(page.getByText('The dashboard lost contact with the factory')).toBeVisible()
  await expect(page.getByText('Last contact 14:18.', { exact: false })).toBeVisible()
  await expect(page.getByText('Results page for attribute search')).toBeVisible()
})

test('a configuration the factory cannot use is said once, by the status', async ({ page }) => {
  await serve(page, { configError: 'roles.lead.skills: payments-domain is not in the repository' })
  await page.goto('/')

  await expect(page.getByText('Settings not applied', { exact: true })).toBeVisible()
  await expect(page.getByText(/The configuration cannot be used, so no work starts/)).toBeHidden()
})

// The review-feedback cases serve the production bundle with only the API as a fixture. Wording
// rules for every review name are the vocabulary unit tests'; these keep one representative name.

/** The issue page's position line, by how it starts. */
const statusLine = (page: Page, starts: RegExp) => page.locator('p').filter({ hasText: starts })

const failureColor = `rgb(${tokens.color.light.fail.$value.components.map((c) => Math.round(c * 255)).join(', ')})`

test('an unsettled review reads as the lead addressing its feedback, not as a problem', async ({
  page,
}) => {
  await serve(page, { overview: addressingFeedback, issue: addressing, launches: [] })
  await page.goto('/')

  const row = page.getByRole('listitem', { name: new RegExp(`^${addressing.key} `) })
  await expect(row.getByText('Addressing design review feedback')).not.toHaveCSS(
    'color',
    failureColor
  )
  await expect(page.getByText(/Problem:/)).toHaveCount(0)

  await row.getByRole('link', { name: new RegExp(addressing.title) }).click()
  const line = statusLine(page, /^Design · Addressing design review feedback$/)
  await expect(line).toBeVisible()
  const colors = await line.evaluate((p) =>
    [p, ...p.querySelectorAll('*')].map((part) => getComputedStyle(part).color)
  )
  expect(colors).not.toContain(failureColor)
})

test('once the next review starts, the issue page says so and its run is the newest', async ({
  page,
}) => {
  const next = reviewingRuns[0] ?? addressingRun
  await serve(page, { issue: reviewing, launches: reviewingRuns, launch: detailOf(next) })
  await page.goto(`/issues/${reviewing.key}`)

  await expect(statusLine(page, /^Design · Reviewing the design$/)).toBeVisible()
  await page.getByRole('list', { name: 'Runs, newest first' }).getByRole('link').first().click()
  await expect(page.getByRole('heading', { level: 1 })).toHaveText(
    'Reviewer is reviewing the design'
  )
})

test('a review that could not run still reads as a problem on the issue page', async ({ page }) => {
  await serve(page, { issue: reviewFailed, launches: [] })
  await page.goto(`/issues/${reviewFailed.key}`)

  await expect(page.getByText('Problem: Design review stopped')).toHaveCSS('color', failureColor)
})
