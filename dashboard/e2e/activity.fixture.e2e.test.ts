import { expect, type Page, test } from '@playwright/test'
import type { LaunchRow } from '../src/api/types.gen.ts'
import { EVENTS } from '../src/fixtures/events.ts'
import { inReview, NO_DETAIL, runs } from '../src/fixtures/issue.ts'
import { serve } from './support.ts'

const entries = (page: Page) =>
  page.getByRole('region', { name: 'Events and runs' }).getByRole('listitem')

test("an Activity address opens Records' runs of its issue, failures included", async ({
  page,
}) => {
  await serve(page, { events: EVENTS.new })
  await page.goto(`/activity?sprint=all&issue=${inReview.key}`)

  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Records')
  await expect(
    page.getByRole('navigation', { name: 'Main' }).getByRole('link', { name: 'Records' })
  ).toHaveAttribute('aria-current', 'page')
  await expect(page.getByRole('combobox', { name: 'Sprint' })).toHaveValue('')
  await expect(page.getByRole('combobox', { name: 'Issue' })).toHaveValue(inReview.key)
  await expect(entries(page)).toHaveCount(runs.length)
  await expect(entries(page).first()).toContainText('Executor is judging the 4 findings')
  await expect(entries(page).filter({ hasText: '→ failed' })).toContainText(
    'Executor was implementing the change'
  )
})

test('a step that prepared reads as its preparation and its work, on its issue and in Records', async ({
  page,
}) => {
  const [base] = runs
  if (base === undefined) {
    throw new Error('the fixture has no runs')
  }
  const analysis = (id: string, change: Partial<LaunchRow>): LaunchRow => ({
    ...base,
    id,
    startedAt: '2026-11-21T10:10:00Z',
    endedAt: '2026-11-21T10:30:00Z',
    role: 'lead',
    step: 'codebase-analysis',
    phase: 'design',
    cli: 'claude',
    result: 'done',
    detail: NO_DETAIL,
    ...change,
  })
  await serve(page, {
    events: EVENTS.new,
    launches: [
      ...runs,
      analysis('20261121-101000-codebase-analysis-ACME-141.1', {}),
      analysis('20261121-100000-codebase-analysis-ACME-141.1', {
        startedAt: '2026-11-21T10:00:00Z',
        endedAt: '2026-11-21T10:05:00Z',
        preparation: 'asked',
      }),
    ],
  })
  await page.goto(`/issues/${inReview.key}`)
  const listed = page.getByRole('list', { name: 'Runs, newest first' }).getByRole('link')

  await expect(listed).toHaveText([
    'Executor is judging the 4 findings',
    'Reviewer reviewed security',
    'Reviewer reviewed the code',
    'Executor ran the quality checks',
    'Executor was implementing the change',
    'Lead read the code',
    'Lead asked you a question before reading the code',
  ])

  await page.goto(`/events?issue=${inReview.key}`)

  await expect(entries(page).getByRole('link', { name: /read the code/ })).toHaveCount(1)
  await expect(
    entries(page).getByRole('link', { name: 'Lead asked you a question before reading the code' })
  ).toHaveCount(1)
})
