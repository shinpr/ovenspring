import { expect, test } from '@playwright/test'
import { settings } from '../src/fixtures/settings.ts'
import { serve } from './support.ts'

test('golden state 7: the lead moved to Codex', async ({ page }) => {
  const sent = await serve(page)
  await page.goto('/settings')

  const lead = page.getByRole('form', { name: 'Lead role' })
  await lead.getByRole('radio', { name: 'Codex' }).check()
  await expect(lead.getByRole('textbox', { name: 'Model' })).toHaveValue('')
  await lead.getByRole('combobox', { name: 'Effort' }).selectOption('xhigh')
  await lead.getByRole('button', { name: 'Save 1 role' }).click()
  await expect(lead.getByRole('status')).toHaveText('Role changes saved.')

  expect(sent.filter((r) => r.method === 'PUT')).toEqual([
    {
      method: 'PUT',
      path: '/settings/role-edits',
      body: {
        roles: [
          { role: 'lead', cli: 'codex', model: null, effort: 'xhigh', skills: [], append: '' },
        ],
      },
    },
  ])
})

test('a connection the tracker refuses keeps what was entered with the reason', async ({
  page,
}) => {
  const sent = await serve(page, {
    refuse: { connections: { tracker: 'Linear has no team ACMX.' } },
  })
  await page.goto('/settings/connections')
  const form = page.getByRole('form', { name: 'GitHub and issue tracker' })

  await form.getByRole('textbox', { name: 'Team key' }).fill('ACMX')
  await form.getByRole('button', { name: 'Check and save' }).click()

  const alert = form.getByRole('alert')
  await expect(alert).toHaveText('Nothing was saved. Linear has no team ACMX.')
  await expect(alert).toBeFocused()
  await expect(form.getByRole('textbox', { name: 'Team key' })).toHaveValue('ACMX')
  expect(sent.filter((r) => r.method === 'PUT')).toHaveLength(1)
})

test('leaving a task says its edits were discarded only when it differs from what is saved', async ({
  page,
}) => {
  await serve(page)
  await page.goto('/settings/merging')
  const branch = page.getByRole('textbox', { name: 'Base branch' })

  await branch.fill('trunk')
  await branch.fill('main')
  await page.getByRole('link', { name: 'Pace and limits' }).click()
  await expect(page.getByRole('heading', { name: 'Pace and limits', level: 1 })).toBeVisible()
  await expect(page.getByText(/Unsaved edits discarded/)).toBeHidden()

  await page.getByRole('link', { name: 'Merge and review' }).click()
  await branch.fill('trunk')
  await page.getByRole('link', { name: 'Pace and limits' }).click()
  await expect(page.getByText(/Unsaved edits discarded/)).toHaveText(
    'Unsaved edits discarded · Merge and review'
  )

  await page.getByRole('link', { name: 'Merge and review' }).click()
  await expect(branch).toHaveValue('main')
  await expect(page.getByText(/Unsaved edits discarded/)).toBeHidden()
})

test('a save still under way when the owner leaves and returns is kept, and is not undone by the next edit', async ({
  page,
}) => {
  const sent = await serve(page, { delay: { '/settings/limits': 1500 } })
  await page.goto('/settings/safety')
  const form = page.getByRole('form', { name: 'Pace and limits' })
  const escalation = form.getByRole('textbox', { name: 'Send-backs before the lead asks you' })
  const status = page.getByText(/^(Saving|Saved|Unsaved edits discarded) ·/)

  await escalation.fill('3')
  await form.getByRole('button', { name: 'Save changes' }).click()
  await page.getByRole('link', { name: 'Agent roles' }).click()
  await expect(status).toHaveText('Saving · Pace and limits')
  await page.getByRole('link', { name: 'Pace and limits' }).click()
  await expect(escalation).toBeDisabled()
  await expect(status).toHaveText('Saved · Pace and limits')
  await expect(escalation).toHaveValue('3')
  await form.getByRole('textbox', { name: 'Review rounds' }).fill('4')
  await form.getByRole('button', { name: 'Save changes' }).click()
  await expect(form.getByRole('status')).toHaveText('Saved.')

  expect(sent.filter((r) => r.method === 'PUT').map((r) => r.body)).toEqual([
    { issues_at_once: 3, review_rounds: null, fix_ci_rounds: null, escalation: 3 },
    { issues_at_once: 3, review_rounds: 4, fix_ci_rounds: null, escalation: 3 },
  ])
})

test('leaving after removing a kind says the change was discarded, unless the kind was blank', async ({
  page,
}) => {
  await serve(page)
  await page.goto('/settings/merging')
  const form = page.getByRole('form', { name: 'Merge and review' })

  await form.getByRole('button', { name: 'Add review kind' }).click()
  await form.getByRole('button', { name: 'Remove kind 2' }).click()
  await expect(form.getByRole('group', { name: /^Review kind/ })).toHaveCount(1)
  await page.getByRole('link', { name: 'Pace and limits' }).click()
  await expect(page.getByRole('heading', { name: 'Pace and limits', level: 1 })).toBeVisible()
  await expect(page.getByText(/Unsaved edits discarded/)).toBeHidden()

  await page.getByRole('link', { name: 'Merge and review' }).click()
  await form.getByRole('button', { name: 'Remove kind 1' }).click()
  await page.getByRole('link', { name: 'Pace and limits' }).click()
  await expect(page.getByText(/Unsaved edits discarded/)).toHaveText(
    'Unsaved edits discarded · Merge and review'
  )
})

// Where the working agreements and knowledge are kept. The production bundle runs against
// `serve`; the server's handling is proven in `crates/cli/tests/dashboard_int.rs`.

test('keeping the working agreements and knowledge only on this machine hides the folders and keeps them after reload', async ({
  page,
}) => {
  const sent = await serve(page)
  await page.goto('/settings')
  await page.getByRole('link', { name: 'Agreements and knowledge' }).click()
  const form = page.getByRole('form', { name: 'Agreements and knowledge' })
  const folders = ['Working agreements folder', 'Knowledge folder'].map((name) =>
    form.getByRole('textbox', { name })
  )
  for (const folder of folders) {
    await expect(folder).toBeVisible()
  }

  await form.getByRole('radio', { name: /Only on this machine/ }).check()
  for (const folder of folders) {
    await expect(folder).toHaveCount(0)
  }
  await form.getByRole('button', { name: 'Save changes' }).click()
  await expect(form.getByRole('status')).toHaveText('Saved.')
  await page.reload()
  await expect(form.getByRole('radio', { name: /Only on this machine/ })).toBeChecked()
  for (const folder of folders) {
    await expect(folder).toHaveCount(0)
  }

  await form.getByRole('radio', { name: /In the repository/ }).check()
  await expect(folders[0] ?? form).toHaveValue('.ovenspring/agreements')
  const puts = sent.filter((r) => r.method === 'PUT')
  expect(puts).toEqual([
    { method: 'PUT', path: '/settings/storage', body: { agreementsInRepository: false } },
  ])
})

test('a Merge and review save leaves where the files are kept', async ({ page }) => {
  const config = {
    ...settings.config,
    agreements: { ...settings.config.agreements, in_repository: false },
  }
  const sent = await serve(page, { settings: { ...settings, config } })
  await page.goto('/settings/merging')
  const form = page.getByRole('form', { name: 'Merge and review' })

  await form.getByRole('textbox', { name: 'Base branch' }).fill('trunk')
  await form.getByRole('button', { name: 'Check and save' }).click()
  await expect(form.getByRole('status')).toHaveText('Saved.')

  expect(sent.filter((r) => r.method === 'PUT')).toEqual([
    {
      method: 'PUT',
      path: '/settings/merging',
      body: {
        baseBranch: 'trunk',
        mergeBy: 'factory',
        held: { schema: ['db/migrations/**'] },
        personReviews: { payments: 'How customers are charged or refunded' },
        bots: ['ai-reviewer[bot]'],
      },
    },
  ])
  await page.getByRole('link', { name: 'Agreements and knowledge' }).click()
  await expect(page.getByRole('radio', { name: /Only on this machine/ })).toBeChecked()
})
