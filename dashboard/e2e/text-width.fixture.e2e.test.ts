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

test("on a wide screen, the goal and an issue's outcome wrap only at the page's width", async ({
  page,
}) => {
  const goal =
    'Shoppers find the product they want in one search, whatever words they use, and buy it with confidence.'
  // As long as the page's title fits on one line at its width, and no narrower measure holds.
  const outcome = 'Shoppers find a product by any attribute, not only by its name.'
  await page.setViewportSize({ width: 1920, height: 1080 })
  await serve(page, {
    overview: { ...working, goal },
    issue: { ...inReview, outcome },
  })

  await page.goto(`/issues/${inReview.key}`)

  expect(await lines(page.getByText(goal, { exact: true }))).toBe(1)
  expect(await lines(page.getByRole('heading', { level: 1, name: outcome }))).toBe(1)
})
