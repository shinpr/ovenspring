import { expect, type Locator, test } from '@playwright/test'
import { settings } from '../src/fixtures/settings.ts'
import { serve, whilePending } from './support.ts'

test('golden state 7: the lead moved to Codex', async ({ page }) => {
  const sent = await serve(page, { saves: [{ section: 'role-edits' }] })
  await page.goto('/settings')

  const lead = page.getByRole('form', { name: 'Lead role' })
  await expect(
    page.getByRole('navigation', { name: 'Settings' }).getByRole('link', { name: /^Agent roles/ })
  ).toHaveAttribute('aria-current', 'page')
  await expect(
    page.getByRole('navigation', { name: 'Roles' }).getByRole('link', { name: /^Lead/ })
  ).toHaveAttribute('aria-current', 'page')
  await expect(lead.getByRole('radio', { name: 'Claude Code' })).toBeChecked()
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
    saves: [{ section: 'connections', errors: { tracker: 'Linear has no team ACMX.' } }],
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
  const sent = await serve(page, {
    saves: [
      { section: 'limits', config: { limits: { issues_at_once: 3, escalation: 3 } } },
      {
        section: 'limits',
        config: { limits: { issues_at_once: 3, escalation: 3, review_rounds: 4 } },
      },
    ],
  })
  await page.goto('/settings/safety')
  const form = page.getByRole('form', { name: 'Pace and limits' })
  const escalation = form.getByRole('textbox', { name: 'Send-backs before the lead asks you' })
  const status = page.getByText(/^(Saving|Saved|Unsaved edits discarded) ·/)

  await escalation.fill('3')
  await whilePending(page, '/settings/limits', async (arrived) => {
    await form.getByRole('button', { name: 'Save changes' }).click()
    await arrived
    await expect(form.getByRole('textbox', { name: 'Review rounds' })).toBeDisabled()
    await expect(escalation).toBeDisabled()
    await page.getByRole('link', { name: 'Agent roles' }).click()
    await expect(status).toHaveText('Saving · Pace and limits')
    await page.getByRole('link', { name: 'Pace and limits' }).click()
    await expect(escalation).toBeDisabled()
  })
  await expect(status).toHaveText('Saved · Pace and limits')
  await expect(form.getByRole('button', { name: 'Save changes' })).toBeDisabled()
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
  const sent = await serve(page, {
    saves: [
      {
        section: 'storage',
        config: { agreements: { ...settings.config.agreements, in_repository: false } },
      },
    ],
  })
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
  const sent = await serve(page, {
    settings: { ...settings, config },
    saves: [{ section: 'merging' }],
  })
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

/** Whether the field shows all its text, without scrolling inside it either way. */
async function showsAll(field: Locator): Promise<boolean> {
  return field.evaluate((e) => e.scrollWidth <= e.clientWidth && e.scrollHeight <= e.clientHeight)
}

test('long saved values read in full in their fields before any is focused', async ({ page }) => {
  const command = (start: string): string =>
    `${start} --filter ${Array.from({ length: 12 }, (_, i) => `packages/area-${i}`).join(' ')} --last-argument`
  const name = 'Payments, refunds and the invoices customers download from their account page'
  const config = {
    ...settings.config,
    person_reviews: { [name]: 'How customers are charged or refunded' },
    app: { setup: command('pnpm install'), start: command('pnpm dev --port $PORT') },
    tracker: { ...settings.config.tracker, filter: command('./scripts/admit-issue') },
    roles: {
      ...settings.config.roles,
      lead: {
        ...settings.config.roles.lead,
        append: Array.from({ length: 8 }, (_, i) => `Instruction line ${i + 1}.`).join('\n'),
      },
    },
    guard: { deny: Array.from({ length: 7 }, (_, i) => `terraform apply ${i} *`) },
    slack: {
      place: 'channel' as const,
      channel: 'C0123456789',
      owners: Array.from({ length: 6 }, (_, i) => `U012345678${i}`),
    },
  }
  await serve(page, { settings: { ...settings, config } })
  // Each field with the whole saved text it must hold; list entries read one per line.
  const fields: Array<[string, string, string, string]> = [
    ['/settings/merging', 'Merge and review', 'Name', name],
    ['/settings/product', 'Product and previews', 'Prepare', config.app.setup],
    ['/settings/product', 'Product and previews', 'Start', config.app.start],
    ['/settings/connections', 'GitHub and issue tracker', 'Filter command', config.tracker.filter],
    [
      '/settings/agents?role=lead',
      'Lead role',
      'Append to each lead prompt',
      config.roles.lead.append,
    ],
    [
      '/settings/access',
      'Access for all roles',
      'Additional patterns, one per line',
      config.guard.deny.join('\n'),
    ],
    [
      '/settings/communication',
      'Communication',
      'Owner member IDs, one per line',
      config.slack.owners.join('\n'),
    ],
  ]

  const shown: Record<string, boolean> = {}
  for (const [path, form, label, saved] of fields) {
    await page.goto(path)
    const field = page.getByRole('form', { name: form }).getByRole('textbox', { name: label })
    await expect(field).toHaveValue(saved)
    shown[label] = await showsAll(field)
  }

  expect(shown).toEqual(Object.fromEntries(fields.map(([, , label]) => [label, true])))
})

test('a command field keeps to one line: a pasted line break becomes a space and Enter saves', async ({
  page,
}) => {
  const sent = await serve(page, {
    saves: [
      {
        section: 'connections',
        config: {
          tracker: { ...settings.config.tracker, filter: './scripts/admit-issue --label ready' },
        },
      },
    ],
  })
  await page.goto('/settings/connections')
  const filter = page
    .getByRole('form', { name: 'GitHub and issue tracker' })
    .getByRole('textbox', { name: 'Filter command' })

  await filter.fill('./scripts/admit-issue\n--label ready')
  await filter.press('Enter')

  await expect(filter).toHaveValue('./scripts/admit-issue --label ready')
  await expect
    .poll(() => sent.filter((r) => r.method === 'PUT').map((r) => ({ path: r.path, body: r.body })))
    .toEqual([
      {
        path: '/settings/connections',
        body: expect.objectContaining({
          tracker: expect.objectContaining({ filter: './scripts/admit-issue --label ready' }),
        }),
      },
    ])
})

test('dragging a command field by its bottom corner leaves the whole command shown', async ({
  page,
}) => {
  const setup = `pnpm install --filter ${Array.from({ length: 12 }, (_, i) => `packages/area-${i}`).join(' ')} --last-argument`
  await serve(page, {
    settings: {
      ...settings,
      config: { ...settings.config, app: { ...settings.config.app, setup } },
    },
  })
  await page.goto('/settings/product')
  const prepare = page
    .getByRole('form', { name: 'Product and previews' })
    .getByRole('textbox', { name: 'Prepare' })
  await expect(prepare).toHaveValue(setup)
  const box = await prepare.boundingBox()
  if (!box) {
    throw new Error('The Prepare field is not laid out')
  }

  // Where a browser draws a textarea's resize handle.
  await page.mouse.move(box.x + box.width - 3, box.y + box.height - 3)
  await page.mouse.down()
  await page.mouse.move(box.x + box.width - 3, box.y + 10, { steps: 5 })
  await page.mouse.up()

  expect(await showsAll(prepare)).toBe(true)
})

async function boxOf(locator: Locator, name: string) {
  const box = await locator.boundingBox()
  if (!box) {
    throw new Error(`${name} is not laid out`)
  }
  return box
}

async function hintLayout(hint: Locator, name: string) {
  const box = await boxOf(hint, name)
  const metrics = await hint.evaluate((element) => {
    const lineHeight = Number.parseFloat(getComputedStyle(element).lineHeight)
    const fits =
      element.scrollWidth <= element.clientWidth + 1 &&
      element.scrollHeight <= element.clientHeight + 1
    return { fits, lines: Math.round(element.getBoundingClientRect().height / lineHeight) }
  })
  return { box, ...metrics }
}

interface PairedControls {
  label: string
  modelHint: Locator
  model: Locator
  effortHint: Locator
  effort: Locator
}

async function expectAlignedPair(pair: PairedControls) {
  const [modelHint, effortHint, modelBox, effortBox] = await Promise.all([
    hintLayout(pair.modelHint, `${pair.label} Model hint`),
    hintLayout(pair.effortHint, `${pair.label} Effort hint`),
    boxOf(pair.model, `${pair.label} Model`),
    boxOf(pair.effort, `${pair.label} Effort`),
  ])
  expect(modelHint.fits).toBe(true)
  expect(effortHint.fits).toBe(true)
  expect(modelHint.box.y + modelHint.box.height).toBeLessThanOrEqual(modelBox.y)
  expect(effortHint.box.y + effortHint.box.height).toBeLessThanOrEqual(effortBox.y)
  expect(effortBox.x).toBeGreaterThan(modelBox.x)
  expect(effortBox.y).toBe(modelBox.y)
  return { modelHint, effortHint }
}

test('Model and Effort controls align despite unequal descriptions', async ({ page }) => {
  await serve(page)
  await page.goto('/settings')
  const lead = page.getByRole('form', { name: 'Lead role' })
  const model = lead.getByRole('textbox', { name: 'Model' })
  const effortSelect = lead.getByRole('combobox', { name: 'Effort' })
  await expect(model).toBeVisible()
  await expect(effortSelect).toBeVisible()
  await page.evaluate(async () => {
    await document.fonts.ready
  })

  const claude = await expectAlignedPair({
    label: 'Claude',
    modelHint: lead.getByText(/As Claude Code names it/),
    model,
    effortHint: lead.getByText(/The levels Claude Code's/),
    effort: effortSelect,
  })
  expect(claude.modelHint.box.height).toBeGreaterThan(claude.effortHint.box.height)

  // Narrowest side-by-side width: the sidebar stays beside the form, forcing both hints to wrap.
  await page.setViewportSize({ width: 960, height: 800 })
  await lead.getByRole('radio', { name: 'Codex' }).check()
  const codexEffortHint = lead.getByText(/The levels every Codex model offers/)
  await expect(codexEffortHint).toBeVisible()
  const codex = await expectAlignedPair({
    label: 'Codex',
    modelHint: lead.getByText(/As Codex names it/),
    model,
    effortHint: codexEffortHint,
    effort: effortSelect,
  })
  expect(codex.modelHint.lines).toBeGreaterThan(1)
  expect(codex.effortHint.lines).toBeGreaterThan(1)

  await lead.getByRole('radio', { name: 'OpenCode' }).check()
  const effortInput = lead.getByRole('textbox', { name: 'Effort' })
  await expect(effortInput).toBeVisible()
  const openCode = await expectAlignedPair({
    label: 'OpenCode',
    modelHint: lead.getByText(/the way OpenCode names it/),
    model,
    effortHint: lead.getByText(/The provider's variant/),
    effort: effortInput,
  })
  expect(openCode.modelHint.lines).toBeGreaterThan(1)
  expect(openCode.effortHint.lines).toBeGreaterThan(1)

  await page.setViewportSize({ width: 759, height: 800 })
  const stackedModelBox = await boxOf(model, 'Stacked Model')
  const stackedEffortBox = await boxOf(effortInput, 'Stacked Effort')
  expect(stackedEffortBox.x).toBe(stackedModelBox.x)
  expect(stackedEffortBox.y).toBeGreaterThan(stackedModelBox.y)
})

test('a refused port count stays in its field with the reason, and a corrected one is kept after reload', async ({
  page,
}) => {
  const reason = 'Enter a whole number from 1 to 12768.'
  const { app } = settings.config
  const sent = await serve(page, {
    saves: [
      { section: 'app', errors: { 'app.port_count': reason } },
      { section: 'app', config: { app: { ...app, port_count: 3 } } },
    ],
  })
  await page.goto('/settings/product')
  const form = page.getByRole('form', { name: 'Product and previews' })
  const ports = form.getByRole('textbox', { name: 'Ports per issue' })
  await expect(ports).toHaveValue('1')

  await ports.fill('12769')
  await whilePending(page, '/settings/app', async (arrived) => {
    await form.getByRole('button', { name: 'Save changes' }).click()
    await arrived
    await expect(form.getByRole('button', { name: 'Saving…' })).toBeDisabled()
    await expect(form.getByRole('status')).toHaveText('Saving…')
  })
  await expect(ports).toHaveAccessibleDescription(new RegExp(reason))
  await expect(ports).toBeFocused()
  await expect(ports).toHaveValue('12769')

  await ports.fill('3')
  await form.getByRole('button', { name: 'Save changes' }).click()
  await expect(form.getByRole('status')).toHaveText('Saved.')
  await page.reload()
  await expect(ports).toHaveValue('3')

  const commands = {
    runs: 'commands',
    setup: app.setup ?? null,
    start: app.start,
    ready: app.ready ?? null,
  }
  expect(sent.filter((r) => r.method === 'PUT').map((r) => r.body)).toEqual([
    { ...commands, port_count: 12769 },
    { ...commands, port_count: 3 },
  ])
})
