import { expect, test } from '@playwright/test'
import type { LaunchRow } from '../src/api/types.gen.ts'
import { inReview, NO_DETAIL, runs } from '../src/fixtures/issue.ts'
import { working } from '../src/fixtures/overview.ts'
import { serve } from './support.ts'

test("an issue's runs are listed in Activity, failures included", async ({ page }) => {
  const sent = await serve(page)
  await page.goto(`/issues/${inReview.key}`)

  await page.getByRole('link', { name: 'See them in Activity' }).click()

  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Activity')
  await expect(page.getByRole('combobox', { name: 'Issue' })).toHaveValue(inReview.key)
  await expect(page.getByText('→ failed')).toBeVisible()
  await expect(page.getByRole('region', { name: 'Under way' })).toContainText(
    'Executor is judging the 4 findings'
  )
  expect(sent.map((r) => r.path)).toContain(
    `/launches?sprint=${working.sprint?.id ?? ''}&issue=${inReview.key}`
  )
})

test('a step that prepared reads once on its issue and twice in Activity', async ({ page }) => {
  const [base] = runs
  if (base === undefined) {
    throw new Error('the fixture has no runs')
  }
  const analysis = (id: string, change: Partial<LaunchRow>): LaunchRow => ({
    ...base,
    id,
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
    launches: [
      ...runs,
      analysis('20261121-101000-codebase-analysis-ACME-141.1', {}),
      analysis('20261121-100000-codebase-analysis-ACME-141.1', {
        endedAt: '2026-11-21T10:05:00Z',
        preparation: 'asked',
      }),
    ],
  })
  await page.goto(`/issues/${inReview.key}`)
  const design = page
    .getByRole('region', { name: 'Path' })
    .getByRole('listitem')
    .filter({ has: page.getByRole('heading', { name: 'Design' }) })

  await design.getByText('1 run').click()

  await expect(design.getByText(/read the code/)).toHaveCount(1)
  await expect(design.getByText(/asked you a question/)).toHaveCount(0)

  await page.getByRole('link', { name: 'See them in Activity' }).click()

  const earlier = page.getByRole('region', { name: 'Earlier' })
  await expect(earlier.getByText(/read the code/)).toHaveCount(1)
  await expect(earlier.getByText('asked you a question before reading the code')).toHaveCount(1)
})

test("an ended sprint's runs narrow to one of its issues", async ({ page }) => {
  const [base] = runs
  if (base === undefined) {
    throw new Error('the fixture has no runs')
  }
  const sprint = '20261117-0900'
  const late = (id: string, issue: string, step: LaunchRow['step']): LaunchRow => ({
    ...base,
    id,
    issue,
    endedAt: '2026-11-18T10:30:00Z',
    step,
    result: 'done',
    detail: NO_DETAIL,
  })
  const sent = await serve(page, {
    launches: [
      late('20261118-100000-implement-ACME-120', 'ACME-120', 'implement'),
      late('20261118-110000-codebase-analysis-ACME-121', 'ACME-121', 'codebase-analysis'),
    ],
    launchSprints: {
      '20261118-100000-implement-ACME-120': sprint,
      '20261118-110000-codebase-analysis-ACME-121': sprint,
    },
  })
  await page.goto('/activity')

  await page.getByRole('combobox', { name: 'Sprint' }).selectOption(sprint)

  await expect(page).toHaveURL(`/activity?sprint=${sprint}`)
  const issueFilter = page.getByRole('combobox', { name: 'Issue' })
  await expect(issueFilter.getByRole('option')).toHaveText([
    'All issues',
    'ACME-120 Show why an order is late',
    'ACME-121 Name the carrier of a late order',
    'ACME-125 Email the shopper when an order is late',
  ])
  const earlier = page.getByRole('region', { name: 'Earlier' })
  await expect(earlier.getByRole('link', { name: 'ACME-120' })).toHaveCount(1)
  await expect(earlier.getByRole('link', { name: 'ACME-121' })).toHaveCount(1)

  await issueFilter.selectOption('ACME-121')

  await expect(page).toHaveURL(`/activity?sprint=${sprint}&issue=ACME-121`)
  await expect(earlier.getByRole('link', { name: 'ACME-121' })).toHaveCount(1)
  await expect(earlier.getByRole('link', { name: 'ACME-120' })).toHaveCount(0)
  expect(sent.map((r) => r.path)).toContain(`/launches?sprint=${sprint}&issue=ACME-121`)
})
