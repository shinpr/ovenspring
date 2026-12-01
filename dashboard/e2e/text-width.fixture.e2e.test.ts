// @lane: fixture-e2e
// Area: where the dashboard's text wraps on a wide screen.
import { expect, type Locator, test } from '@playwright/test'
import { inReview } from '../src/fixtures/issue.ts'
import { working } from '../src/fixtures/overview.ts'
import { serve } from './support.ts'

/** How many lines the element's text is laid out on. */
async function lines(text: Locator): Promise<number> {
  return text.evaluate(async (element) => {
    await document.fonts.ready
    const range = document.createRange()
    range.selectNodeContents(element)
    return new Set([...range.getClientRects()].map((r) => Math.round(r.top))).size
  })
}

// AC: GH-6: "When the owner views the dashboard on a wide screen, text wraps too early in places
//     such as the goal and "What it is" on an issue's page."
// Behavior: a wide screen, and a goal and an outcome that each fit on one line of the page's
//     column -> the owner opens the issue -> each is on one line.
// @dependency: dashboard app (Shell, GoalBand, IssueView), fixture API
test('on a wide screen, the goal and "What it is" wrap only at the page\'s width', async ({
  page,
}) => {
  const goal =
    'Shoppers find the product they want in one search, whatever words they use, and buy it with confidence.'
  const outcome =
    'Shoppers find a product by any attribute it has, such as "waterproof" or "blue", not only by its name.'
  await page.setViewportSize({ width: 1920, height: 1080 })
  await serve(page, {
    overview: { ...working, goal },
    issue: { ...inReview, outcome },
  })

  await page.goto(`/issues/${inReview.key}`)

  expect(await lines(page.getByText(goal, { exact: true }))).toBe(1)
  expect(await lines(page.getByText(outcome, { exact: true }))).toBe(1)
})
