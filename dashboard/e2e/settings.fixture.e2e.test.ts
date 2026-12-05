import { expect, type Locator, type Page, test } from '@playwright/test'
import { settings } from '../src/fixtures/settings.ts'
import { expectSameParts, loadFont, measure, serve } from './support.ts'

test('golden state 7: the lead moved to Codex', async ({ page }) => {
  const sent = await serve(page)
  await page.goto('/settings')
  await page.getByRole('link', { name: 'Agents' }).click()

  await page.getByRole('button', { name: 'Change Lead' }).click()
  const lead = page.getByRole('form', { name: 'Lead' })
  await lead.getByRole('radio', { name: 'Codex' }).check()
  await expect(lead.getByText(/do not apply to Codex, so they are cleared/)).toBeVisible()
  await lead.getByRole('combobox', { name: 'Effort' }).selectOption('xhigh')
  await lead.getByRole('button', { name: 'Save' }).click()
  await expect(lead).toBeHidden()

  expect(sent.filter((r) => r.method === 'PUT')).toEqual([
    {
      method: 'PUT',
      path: '/settings/roles',
      body: {
        role: 'lead',
        cli: 'codex',
        model: null,
        effort: 'xhigh',
        skills: [],
        append: '',
      },
    },
  ])
})

test('a connection the tracker refuses keeps the form open with the reason', async ({ page }) => {
  await serve(page, { refuse: { tracker: { tracker: 'Linear has no team ACMX.' } } })
  await page.goto('/settings/connections')

  await page.getByRole('button', { name: 'Change Issue tracker' }).click()
  const form = page.getByRole('form', { name: 'Issue tracker' })
  await form.getByRole('textbox', { name: 'Team key' }).fill('ACMX')
  await form.getByRole('button', { name: 'Save' }).click()

  await expect(form.getByRole('alert')).toHaveText('Linear has no team ACMX.')
})

test('leaving a section says a change was discarded only when one was typed', async ({ page }) => {
  await serve(page)
  await page.goto('/settings/merging')

  await page.getByRole('button', { name: 'Change Base branch' }).click()
  await page.getByRole('link', { name: 'Agents' }).click()
  await expect(page.getByRole('heading', { name: 'Agents', level: 2 })).toBeVisible()
  await expect(page.getByText(/was not saved/)).toBeHidden()

  await page.getByRole('link', { name: 'Merging' }).click()
  await page.getByRole('button', { name: 'Change Base branch' }).click()
  await page.getByRole('textbox', { name: 'Branch' }).fill('trunk')
  await page.getByRole('link', { name: 'Agents' }).click()
  await expect(page.getByRole('status')).toHaveText(
    'Your unsaved change to Base branch was not saved.'
  )
})

test('leaving after removing a kind says the change was discarded, unless the kind was blank', async ({
  page,
}) => {
  await serve(page)
  await page.goto('/settings/merging')
  const form = page.getByRole('form', { name: 'Changes a person reviews' })

  await page.getByRole('button', { name: 'Change Changes a person reviews' }).click()
  await form.getByRole('button', { name: 'Add a kind of change' }).click()
  await form.getByRole('button', { name: 'Remove kind 2' }).click()
  await expect(form.getByRole('group')).toHaveCount(1)
  await page.getByRole('link', { name: 'Agents' }).click()
  await expect(page.getByRole('heading', { name: 'Agents', level: 2 })).toBeVisible()
  await expect(page.getByText(/was not saved/)).toBeHidden()

  await page.getByRole('link', { name: 'Merging' }).click()
  await page.getByRole('button', { name: 'Change Changes a person reviews' }).click()
  await form.getByRole('button', { name: 'Remove kind 1' }).click()
  await page.getByRole('link', { name: 'Agents' }).click()
  await expect(page.getByRole('status')).toHaveText(
    'Your unsaved change to Changes a person reviews was not saved.'
  )
})

const PROTOTYPE = new URL(
  '../../docs/ui-spec/assets/person-reviews/prototype.html',
  import.meta.url
).href
const ROW = 'Changes a person reviews'

interface Kind {
  name: string
  description: string
}

const button = (row: Locator, name: string): Locator =>
  row.getByRole('button', { name, exact: true })

// The parts are found the same way in the product and the prototype. How many there are comes from
// the kinds, not from either page, so a part missing from both still fails.

/** What the row shows open or closed: its name, the line under it and its summary. */
function headParts(row: Locator, saved: readonly Kind[]): Record<string, Locator> {
  const name = row.getByText(ROW, { exact: true })
  const summary = name.locator('xpath=../following-sibling::*[1]')
  const parts: Record<string, Locator> = {
    row,
    name,
    'line under the name': name.locator('xpath=following-sibling::*[1]'),
  }
  // With none saved, the one line is "None".
  for (let line = 1; line <= Math.max(saved.length, 1); line++) {
    parts[`summary line ${line}`] = summary.locator(`xpath=*[${line}]`)
  }
  return parts
}

const closedParts = (row: Locator, saved: readonly Kind[]): Record<string, Locator> => ({
  ...headParts(row, saved),
  Change: button(row, `Change ${ROW}`),
})

function openParts(
  row: Locator,
  saved: readonly Kind[],
  kinds: readonly Kind[]
): Record<string, Locator> {
  const parts = headParts(row, saved)
  for (const [index, kind] of kinds.entries()) {
    const title = `Kind ${index + 1}`
    const group = row.getByRole('group', { name: title, exact: true })
    parts[title] = group
    parts[`${title} title`] = group.getByText(title, { exact: true })
    parts[`${title} Remove`] = button(row, `Remove kind ${index + 1}`)
    for (const [label, value] of [
      ['Name', kind.name],
      ['Description', kind.description],
    ] as const) {
      const control = group.getByRole('textbox', { name: label, exact: true })
      parts[`${title} ${label} label`] = group.getByText(label, { exact: true })
      parts[`${title} ${label} hint`] = control.locator('xpath=preceding-sibling::*[1]')
      parts[`${title} ${label} control`] = control
      // In the compared states, a field is blank only where its save was refused.
      if (value === '') {
        parts[`${title} ${label} error`] = control.locator('xpath=following-sibling::*[1]')
      }
    }
  }
  return {
    ...parts,
    Add: button(row, 'Add a kind of change'),
    Save: button(row, 'Save'),
    Cancel: button(row, 'Cancel'),
    applies: row.getByText('Applies from the next run.', { exact: true }),
  }
}

const fieldValues = async (row: Locator): Promise<string[]> =>
  Promise.all((await row.getByRole('textbox').all()).map((control) => control.inputValue()))

type Merger = 'factory' | 'owner'

/** The kinds the prototype's own script holds. */
interface Held {
  /** Its saved kinds. */
  sample: Kind[]
  /** What its refused form with a part missing from each kind was given. */
  refused: Kind[]
}

async function openPrototype(page: Page, show: string, merger: Merger): Promise<Held> {
  await page.goto(PROTOTYPE)
  await loadFont(page)
  await page.locator('#show').selectOption({ label: show })
  await page.locator('#merger').selectOption(merger)
  return {
    sample: await page.evaluate<Kind[]>('SAMPLE'),
    refused: await page.evaluate<Kind[]>(
      'REFUSED.missing.map(([name, description]) => ({ name, description }))'
    ),
  }
}

async function openProduct(page: Page, saved: readonly Kind[], merger: Merger): Promise<void> {
  const config = {
    ...settings.config,
    merge: { ...settings.config.merge, by: merger },
    person_reviews: Object.fromEntries(saved.map((k) => [k.name, k.description])),
  }
  await serve(page, { settings: { ...settings, config } })
  await page.goto('/settings/merging')
}

const openForm = (page: Page): Promise<void> =>
  page.getByRole('button', { name: `Change ${ROW}` }).click()

/** Opens the form with none saved, enters the kinds and saves. */
async function enterKinds(page: Page, kinds: readonly Kind[]): Promise<void> {
  await openForm(page)
  for (const [index, kind] of kinds.entries()) {
    if (index > 0) {
      await page.getByRole('button', { name: 'Add a kind of change' }).click()
    }
    const group = page.getByRole('group', { name: `Kind ${index + 1}` })
    await group.getByRole('textbox', { name: 'Name' }).fill(kind.name)
    await group.getByRole('textbox', { name: 'Description' }).fill(kind.description)
  }
  await page.getByRole('button', { name: 'Save' }).click()
}

const rowOf = (page: Page): Locator =>
  page.getByRole('listitem').filter({ has: page.getByText(ROW, { exact: true }) })

/** Compares the row, and every part its kinds and state call for, with the prototype's. */
async function expectSameRow(
  page: Page,
  reference: Page,
  partsOf: (row: Locator) => Record<string, Locator>,
  state: string
): Promise<void> {
  const ours = rowOf(page)
  const theirs = rowOf(reference)
  // The prototype first: a locator that finds nothing there fails before anything is compared.
  const approved = await measure(theirs, partsOf(theirs), `${state}: prototype`)
  const built = await measure(ours, partsOf(ours), `${state}: product`)
  expectSameParts(built, approved, state)
  expect(await fieldValues(ours), `${state}: field values`).toEqual(await fieldValues(theirs))
}

interface Case {
  state: string
  /** The prototype's Show. */
  show: string
  merger: Merger
  saved: (held: Held) => Kind[]
  /** Brings the product's row from closed to the state. */
  reach: (page: Page, held: Held) => Promise<void>
  parts: (row: Locator, held: Held) => Record<string, Locator>
  viewport: { width: number; height: number }
  colorScheme: 'light' | 'dark'
}

const CLOSED = {
  reach: async () => undefined,
  viewport: { width: 1280, height: 800 },
  colorScheme: 'light',
} as const

const CASES: readonly Case[] = [
  {
    ...CLOSED,
    state: 'closed, kinds saved',
    show: 'Two kinds saved',
    merger: 'factory',
    saved: ({ sample }) => sample,
    parts: (row, { sample }) => closedParts(row, sample),
  },
  {
    ...CLOSED,
    state: 'closed, the owner merges',
    show: 'Two kinds saved',
    merger: 'owner',
    saved: ({ sample }) => sample,
    parts: (row, { sample }) => closedParts(row, sample),
  },
  {
    ...CLOSED,
    state: 'closed, none saved',
    show: 'No kinds saved',
    merger: 'factory',
    saved: () => [],
    parts: (row) => closedParts(row, []),
  },
  {
    state: 'golden state 16',
    show: 'Changing the saved kinds',
    merger: 'factory',
    saved: ({ sample }) => sample,
    reach: openForm,
    parts: (row, { sample }) => openParts(row, sample, sample),
    viewport: { width: 1280, height: 800 },
    colorScheme: 'light',
  },
  {
    state: 'golden state 17',
    show: 'A name missing, and a description missing',
    merger: 'factory',
    saved: () => [],
    reach: (page, { refused }) => enterKinds(page, refused),
    parts: (row, { refused }) => openParts(row, [], refused),
    viewport: { width: 320, height: 800 },
    colorScheme: 'dark',
  },
]

test.describe('Changes a person reviews matches the binding prototype, with no sideways scroll', () => {
  for (const { state, show, merger, saved, reach, parts, viewport, colorScheme } of CASES) {
    test(`${state}, ${viewport.width}px, ${colorScheme}`, async ({ page, context }) => {
      const reference = await context.newPage()
      for (const each of [page, reference]) {
        await each.setViewportSize(viewport)
        await each.emulateMedia({ colorScheme })
      }
      const held = await openPrototype(reference, show, merger)
      await openProduct(page, saved(held), merger)
      await reach(page, held)

      await expectSameRow(page, reference, (row) => parts(row, held), state)
      const { scrollWidth, clientWidth } = await page.evaluate(() => ({
        scrollWidth: document.documentElement.scrollWidth,
        clientWidth: document.documentElement.clientWidth,
      }))
      expect(scrollWidth, `${state}: page width`).toBeLessThanOrEqual(clientWidth)
    })
  }
})

// Where the working agreements and knowledge are kept. The production bundle runs
// against `serve`; the server's handling is proven in `crates/cli/tests/dashboard_int.rs`.

test('keeping the working agreements and knowledge only on this machine saves that choice with the folders unchanged', async ({
  page,
}) => {
  const KEPT = 'Where the working agreements and knowledge are kept'
  const rowNamed = (name: string): Locator =>
    page.getByRole('listitem').filter({ has: page.getByText(name, { exact: true }) })
  const folders = ['Working agreements folder', 'Knowledge folder'].map(rowNamed)
  const sent = await serve(page)
  await page.goto('/settings')
  await page.getByRole('link', { name: 'Agents' }).click()
  for (const folder of folders) {
    await expect(folder).toBeVisible()
  }

  await page.getByRole('button', { name: `Change ${KEPT}` }).click()
  const form = page.getByRole('form', { name: KEPT })
  await expect(form.getByRole('radio', { name: /In the repository/ })).toBeChecked()
  await form.getByRole('radio', { name: /Only on this machine/ }).check()
  await form.getByRole('button', { name: 'Save' }).click()

  await expect(form).toBeHidden()
  await expect(rowNamed(KEPT).getByText('Only on this machine', { exact: true })).toBeVisible()
  for (const folder of folders) {
    await expect(folder).toHaveCount(0)
  }
  const puts = sent.filter((r) => r.method === 'PUT')
  expect(puts).toHaveLength(1)
  expect(puts[0]).toMatchObject({
    path: '/settings/general',
    body: {
      agreementsInRepository: false,
      agreementsPath: '.ovenspring/agreements',
      knowledgePath: '.ovenspring/knowledge',
    },
  })
})

test('a save from another general row keeps the files only on this machine', async ({ page }) => {
  const config = {
    ...settings.config,
    agreements: { ...settings.config.agreements, in_repository: false },
  }
  const sent = await serve(page, { settings: { ...settings, config } })
  await page.goto('/settings/merging')

  await page.getByRole('button', { name: 'Change Base branch' }).click()
  await page.getByRole('textbox', { name: 'Branch' }).fill('trunk')
  await page.getByRole('button', { name: 'Save' }).click()
  await expect(page.getByRole('textbox', { name: 'Branch' })).toBeHidden()

  const puts = sent.filter((r) => r.method === 'PUT')
  expect(puts).toHaveLength(1)
  expect(puts[0]).toMatchObject({
    path: '/settings/general',
    body: { baseBranch: 'trunk', agreementsInRepository: false },
  })
})
