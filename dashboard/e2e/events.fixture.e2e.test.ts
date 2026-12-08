import { expect, type Locator, type Page, test } from '@playwright/test'
import type { EventLine } from '../src/api/types.gen.ts'
import {
  EVENTS,
  EVENTS_NOW,
  type EventsFixture,
  eventsPage,
  type Situation,
} from '../src/fixtures/events.ts'
import { ended, inReview } from '../src/fixtures/issue.ts'
import { working } from '../src/fixtures/overview.ts'
import {
  type Box,
  expectSameBox,
  expectSameParts,
  loadFont,
  measure,
  serve,
  words,
} from './support.ts'

/** A copy of a situation's lines a test can change while the page polls. */
const copy = (fixture: EventsFixture): EventsFixture => structuredClone(fixture)

/** The fixture's lines renumbered after a test added some: the oldest is 0. */
function renumber(fixture: EventsFixture): void {
  fixture.lines = fixture.lines.map((l, i) => ({ ...l, seq: fixture.lines.length - 1 - i }))
}

const lines = (page: Page): Locator =>
  page.getByRole('region', { name: 'What the factory did' }).getByRole('listitem')

const eventRequests = (sent: ReadonlyArray<{ path: string }>): string[] =>
  sent.map((r) => r.path).filter((p) => p.startsWith('/events'))

/** A line recorded at `at`, as `committed` records it. */
const committed = (at: string, issue = 'ACME-142'): EventLine => ({
  seq: 0,
  at,
  kind: 'committed',
  fields: { issue, after: 'quality', sha: 'abc1234' },
  issue: { key: issue, known: true },
  sprint: null,
  error: null,
})

test('Events lists the newest lines, the drops and the filter failures, from the header link', async ({
  page,
}) => {
  const fixture = copy(EVENTS.open)
  const drop = fixture.lines.find((l) => l.issue?.key === 'ACME-150')
  if (drop === undefined) {
    throw new Error('the fixture holds no drop of ACME-150')
  }
  drop.fields['url'] = 'https://github.com/acme/acme-shop/issues/150'
  const sent = await serve(page, { events: fixture, now: EVENTS_NOW })
  await page.goto('/')

  await page.getByRole('banner').getByRole('link', { name: 'Events' }).click()

  await expect(page).toHaveURL('/events')
  const nav = page.getByRole('navigation', { name: 'Main' })
  await expect(nav.getByRole('link')).toHaveText([
    'Now',
    'Activity',
    'Events',
    'Sprints',
    'Settings',
  ])
  await expect(nav.getByRole('link', { name: 'Events' })).toHaveAttribute('aria-current', 'page')
  await expect(nav.locator('[aria-current]')).toHaveCount(1)
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Events')
  await expect(lines(page)).toHaveCount(15)
  await expect(lines(page).first()).toContainText('Pushed its branch and updated pull request #88.')
  const dropLine = lines(page).filter({ hasText: 'The issue filter dropped ACME-150' })
  await expect(dropLine).toContainText(
    'The issue filter dropped ACME-150: Not about search; the shop does not run banners this quarter.'
  )
  await expect(
    dropLine.getByRole('link', { name: 'GitHub issue (opens in a new tab)' })
  ).toHaveAttribute('href', 'https://github.com/acme/acme-shop/issues/150')
  const failure = lines(page).filter({ hasText: 'The issue filter could not judge ACME-153' })
  await expect(failure).toContainText(
    'Error The issue filter could not judge ACME-153: ./.ovenspring/filter-issue.sh exited with 127 (jq: command not found).'
  )
  await expect(failure.getByRole('link', { name: 'ACME-153' })).toBeVisible()
  const oldestShown = Math.min(
    ...eventsPage(fixture, new URLSearchParams()).lines.map((l) => l.seq)
  )
  await expect.poll(() => eventRequests(sent).length, { timeout: 10_000 }).toBeGreaterThan(1)
  expect(eventRequests(sent).slice(0, 2)).toEqual(['/events', `/events?from=${oldestShown}`])
})

test.describe('filters narrow the list from the URL and say when nothing matches or nothing is recorded', () => {
  test("the issue filter's lines of one issue, chosen from the focused selects", async ({
    page,
  }) => {
    const sent = await serve(page, { events: EVENTS.open, now: EVENTS_NOW })
    await page.goto('/events')
    await expect(lines(page)).toHaveCount(15)

    const show = page.getByRole('combobox', { name: 'Show' })
    await show.focus()
    await show.selectOption({ label: "The issue filter's drops and failures" })
    const issue = page.getByRole('combobox', { name: 'Issue' })
    await issue.focus()
    await issue.selectOption('ACME-153')

    await expect(page).toHaveURL('/events?show=filter&issue=ACME-153')
    await expect(lines(page)).toHaveCount(1)
    await expect(lines(page)).toContainText('The issue filter could not judge ACME-153')
    await expect(issue).toBeFocused()
    expect(eventRequests(sent)).toContain('/events?show=filter&issue=ACME-153')
  })

  test('lines are recorded and none matches', async ({ page }) => {
    await serve(page, { events: EVENTS.open, now: EVENTS_NOW })
    await page.goto('/events?show=filter&issue=ACME-144')

    await expect(page.getByText('No event matches this filter.')).toBeVisible()
  })
})

test('a line recorded while the page is open is added at the top and the shown lines stay', async ({
  page,
}) => {
  const fixture = copy(EVENTS.open)
  await serve(page, { events: fixture, now: EVENTS_NOW })
  await page.goto('/events')
  await expect(lines(page)).toHaveCount(15)
  const before = await lines(page).allInnerTexts()

  fixture.lines.unshift(committed('2026-11-27T14:19:30Z'))
  renumber(fixture)

  await expect(lines(page)).toHaveCount(16, { timeout: 10_000 })
  await expect(lines(page).first()).toContainText('Committed its work.')
  expect((await lines(page).allInnerTexts()).slice(1)).toEqual(before)
})

/** Keep older events pending until the test has observed the page that requested them. */
async function holdOlder(page: Page, older: number | null) {
  const url = `**/api/v1/events?from=${older}`
  let release = () => {}
  const gate = new Promise<void>((resolve) => {
    release = resolve
  })
  await page.route(url, async (route) => {
    await gate
    await route.fallback()
  })
  return {
    requested: page.waitForRequest(url),
    release,
    finished: page.waitForEvent('requestfinished', (request) =>
      request.url().endsWith(`/api/v1/events?from=${older}`)
    ),
  }
}

test.describe('Show older events adds older lines below and keeps the shown ones while they load', () => {
  test('more than 50 older lines: 50 come, and focus stays on the button', async ({ page }) => {
    const fixture = copy(EVENTS.open)
    for (let minute = 0; minute < 60; minute += 1) {
      fixture.lines.push(committed(`2026-11-25T10:${String(59 - minute).padStart(2, '0')}:00Z`))
    }
    renumber(fixture)
    const older = eventsPage(fixture, new URLSearchParams()).older
    await serve(page, {
      events: fixture,
      now: EVENTS_NOW,
    })
    await page.goto('/events')
    await expect(lines(page)).toHaveCount(15)

    const button = page.getByRole('button', { name: 'Show older events' })
    await button.focus()
    const pending = await holdOlder(page, older)
    await button.press('Enter')
    await pending.requested

    await expect(lines(page)).toHaveCount(15)
    pending.release()
    await pending.finished
    await expect(lines(page)).toHaveCount(65, { timeout: 10_000 })
    await expect(button).toBeFocused()
  })

  test('fewer than 50 older lines: the button goes and focus moves to the first new line', async ({
    page,
  }) => {
    const older = eventsPage(EVENTS.open, new URLSearchParams()).older
    await serve(page, {
      events: EVENTS.open,
      now: EVENTS_NOW,
    })
    await page.goto('/events')
    await expect(lines(page)).toHaveCount(15)

    const button = page.getByRole('button', { name: 'Show older events' })
    await button.focus()
    const pending = await holdOlder(page, older)
    await button.press('Enter')
    await pending.requested

    pending.release()
    await pending.finished
    await expect(lines(page)).toHaveCount(EVENTS.open.lines.length, { timeout: 10_000 })
    await expect(button).toHaveCount(0)
    await expect(lines(page).nth(15)).toBeFocused()
  })

  test('a filter changed while older lines load keeps focus on the filter', async ({ page }) => {
    const older = eventsPage(EVENTS.open, new URLSearchParams()).older
    await serve(page, {
      events: EVENTS.open,
      now: EVENTS_NOW,
    })
    await page.goto('/events')
    await expect(lines(page)).toHaveCount(15)

    const button = page.getByRole('button', { name: 'Show older events' })
    await button.focus()
    const pending = await holdOlder(page, older)
    await button.press('Enter')
    await pending.requested
    const show = page.getByRole('combobox', { name: 'Show' })
    await show.focus()
    // Its answer holds lines older than the oldest shown and no older ones.
    await show.selectOption({ label: 'Errors and when they cleared' })

    await expect(page).toHaveURL('/events?show=errors')
    await expect(lines(page)).toHaveCount(6)
    pending.release()
    await pending.finished
    await expect(lines(page)).toHaveCount(6)
    await expect(show).toBeFocused()
  })
})

test.describe('issue and sprint subjects lead to their pages, the sprint scrolled into view once loaded', () => {
  const sprintLine = (listed: boolean): EventLine => ({
    seq: 0,
    at: '2026-11-27T14:19:00Z',
    kind: 'merged',
    fields: { sprint: ended[0]?.id ?? '', sha: 'abc', merge_commit: 'def' },
    issue: null,
    sprint: { id: ended[0]?.id ?? '', purpose: ended[0]?.purpose ?? null, listed },
    error: null,
  })
  const withSprint = (listed: boolean): EventsFixture => {
    const fixture = copy(EVENTS.open)
    fixture.lines.unshift(sprintLine(listed))
    renumber(fixture)
    return fixture
  }

  test('an issue key the factory has a record of opens its page', async ({ page }) => {
    await serve(page, { events: EVENTS.open, now: EVENTS_NOW })
    await page.goto('/events')

    await lines(page).getByRole('link', { name: inReview.key }).first().click()

    await expect(page).toHaveURL(`/issues/${inReview.key}`)
  })

  test('an ended sprint opens Sprints at its row once the delayed answer arrives', async ({
    page,
  }) => {
    await page.setViewportSize({ width: 1280, height: 400 })
    await serve(page, { events: withSprint(true), now: EVENTS_NOW, delay: { '/sprints': 1500 } })
    await page.goto('/events')

    await page.getByRole('link', { name: `Sprint: ${ended[0]?.purpose ?? ''}` }).click()

    await expect(page).toHaveURL(`/sprints#sprint-${ended[0]?.id ?? ''}`)
    await expect(page.locator(`[id="sprint-${ended[0]?.id ?? ''}"]`)).toBeInViewport({
      timeout: 10_000,
    })
  })

  test('the current sprint opened directly scrolls into view once the overview answers', async ({
    page,
  }) => {
    await page.setViewportSize({ width: 1280, height: 200 })
    await serve(page, { now: EVENTS_NOW, delay: { '/overview': 2000 } })
    const id = working.sprint?.id ?? ''
    await page.goto(`/sprints#sprint-${id}`)

    await expect(page.getByRole('heading', { name: 'Ended sprints' })).toBeAttached()
    await expect(page.locator(`[id="sprint-${id}"]`)).toBeInViewport({ timeout: 10_000 })
  })

  test('a malformed fragment leaves the sprint list in place', async ({ page }) => {
    const errors: Error[] = []
    page.on('pageerror', (e) => errors.push(e))
    await serve(page, { now: EVENTS_NOW })
    await page.goto('/sprints#%E0%A4')

    await expect(page.getByRole('heading', { name: 'Ended sprints' })).toBeVisible()
    expect(errors).toEqual([])
  })

  test('a sprint Sprints does not list is named in plain text', async ({ page }) => {
    await serve(page, { events: withSprint(false), now: EVENTS_NOW })
    await page.goto('/events')

    const name = `Sprint: ${ended[0]?.purpose ?? ''}`
    await expect(lines(page).first().getByText(name)).toBeVisible()
    await expect(page.getByRole('link', { name })).toHaveCount(0)
  })
})

test.describe('error notices are turned off from Settings and a refused save keeps the reason in view', () => {
  const row = (page: Page): Locator =>
    page
      .getByRole('listitem')
      .filter({ has: page.getByRole('button', { name: 'Change Error notices' }) })

  test('the owner turns them off with the keyboard and the row reads Off', async ({ page }) => {
    const sent = await serve(page)
    await page.goto('/settings/connections')
    const changes = page.getByRole('button', { name: /^Change / })
    await expect(changes).toHaveCount(6)
    expect(
      await changes.evaluateAll((buttons) => buttons.map((b) => b.getAttribute('aria-label')))
    ).toEqual([
      'Change GitHub',
      'Change Issue tracker',
      'Change How you talk with the factory',
      'Change Slack',
      'Change Error notices',
      'Change Who the factory answers',
    ])
    await expect(row(page).locator('b')).toHaveText('On')

    await page.getByRole('button', { name: 'Change Error notices' }).focus()
    await page.keyboard.press('Enter')
    await expect(page.getByRole('radio', { name: 'On (default)' })).toBeFocused()
    await page.keyboard.press('ArrowDown')
    await expect(page.getByRole('radio', { name: 'Off' })).toBeChecked()
    await expect(page.getByText('Applies at once.')).toBeVisible()
    await page.keyboard.press('Enter')

    await expect(page.getByRole('form', { name: 'Error notices' })).toBeHidden()
    expect(sent.filter((r) => r.method === 'PUT')).toEqual([
      { method: 'PUT', path: '/settings/notices', body: { errors: false } },
    ])
    await expect(row(page)).toContainText('Off. Errors still show on Events.')
    await expect(row(page).getByRole('link', { name: 'Events' })).toHaveAttribute('href', '/events')
  })

  test('a refused save shows the reason and keeps the choice', async ({ page }) => {
    await serve(page, {
      refuse: { notices: { request: 'The settings file could not be written.' } },
    })
    await page.goto('/settings/connections')

    await page.getByRole('button', { name: 'Change Error notices' }).click()
    const form = page.getByRole('form', { name: 'Error notices' })
    await form.getByRole('radio', { name: 'Off' }).check()
    await form.getByRole('button', { name: 'Save' }).click()

    await expect(form.getByRole('alert')).toHaveText('The settings file could not be written.')
    await expect(form.getByRole('radio', { name: 'Off' })).toBeChecked()
  })
})

const PROTOTYPE = new URL('../../docs/ui-spec/assets/events/prototype.html', import.meta.url).href

/** The UI Spec's stated changes to the prototype's words, each with the passage that states it. */
const OVERRIDES: ReadonlyArray<{ passage: string; prototype: string; product: string }> = [
  {
    passage: 'Vocabulary > Errors, <interval>',
    prototype: 'The factory tries again every 30 seconds.',
    product: 'The factory tries again.',
  },
  {
    passage: 'Vocabulary > Errors, tracker refuses',
    prototype: 'No new issue is read and no sprint is proposed until it is fixed.',
    product: 'No new issue or change is read from it until it is fixed.',
  },
]

async function prototype(page: Page, situation: Situation): Promise<void> {
  await page.goto(PROTOTYPE)
  await page.locator('#sit').selectOption(situation)
  if (situation === 'unreadable') {
    // The product's Issue options come from the events it read, and it read none.
    await page.locator('#ev-issue option:not([value="all"])').evaluateAll((options) => {
      for (const option of options) {
        option.remove()
      }
    })
  }
}

async function product(page: Page, situation: Situation): Promise<void> {
  await serve(page, { events: EVENTS[situation], now: EVENTS_NOW })
  await page.goto('/events')
  await expect(page.getByRole('heading', { name: 'What the factory did' })).toBeVisible()
  if (situation === 'lost') {
    await expect(lines(page)).toHaveCount(15)
    await page.route('**/api/v1/events*', (route) =>
      route.fulfill({ status: 500, json: { errors: { request: 'down' } } })
    )
    await expect(page.getByRole('status')).toBeVisible({ timeout: 10_000 })
  }
}

/** The prototype's words with the overrides applied; an override not found fails. */
function overridden(text: string, used: Set<string>): string {
  let result = text
  for (const o of OVERRIDES) {
    if (result.includes(o.prototype)) {
      used.add(o.passage)
      result = result.replaceAll(o.prototype, o.product)
    }
  }
  return result
}

/** Each event line's clock, subject and sentence boxes. */
async function lineBoxes(scope: Locator): Promise<Box[][]> {
  return scope.evaluateAll((items) =>
    items.map((li) =>
      Array.from(li.children, (span) => {
        const r = span.getBoundingClientRect()
        return { x: r.x, width: r.width, y: r.y, height: r.height }
      })
    )
  )
}

function expectSameColumns(ours: Box[][], theirs: Box[][], where: string): void {
  expect(ours.length, `${where}: lines`).toBe(theirs.length)
  ours.forEach((line, i) => {
    line.forEach((box, j) => {
      const other = theirs[i]?.[j]
      const name = `${where}: line ${i + 1}, ${['clock', 'subject', 'sentence'][j]}`
      expect(Math.abs(box.x - (other?.x ?? Number.NaN)), `${name} left`).toBeLessThanOrEqual(1)
      expect(
        Math.abs(box.width - (other?.width ?? Number.NaN)),
        `${name} width`
      ).toBeLessThanOrEqual(1)
    })
  })
}

/** The gap between the Show and Issue controls, on one row. */
async function filterGap(page: Page): Promise<number> {
  const label = (name: string): Locator =>
    page.locator('label', { has: page.getByRole('combobox', { name }) })
  const show = await label('Show').boundingBox()
  const issue = await label('Issue').boundingBox()
  return (issue?.x ?? 0) - ((show?.x ?? 0) + (show?.width ?? 0))
}

/** Each select's label, chosen option and option texts, in order. */
async function controls(page: Page): Promise<string[]> {
  const list = page.getByRole('region', { name: 'What the factory did' })
  return list.locator('label:has(select)').evaluateAll((labels) =>
    labels.map((label) => {
      const select = label.querySelector('select')
      const options = Array.from(select?.options ?? [], (o) => o.text.trim())
      const name = label.firstChild?.textContent?.trim() ?? ''
      return `${name} [${select?.selectedOptions[0]?.text.trim() ?? ''}]: ${options.join(' | ')}`
    })
  )
}

/** A box measured from the page title's top left, so the header above it does not count. */
async function fromTitle(page: Page, shown: Locator): Promise<Box> {
  const title = await page.getByRole('heading', { level: 1, name: 'Events' }).boundingBox()
  const box = await shown.boundingBox()
  expect(box, 'compared box shown').not.toBeNull()
  return {
    x: (box?.x ?? 0) - (title?.x ?? 0),
    y: (box?.y ?? 0) - (title?.y ?? 0),
    width: box?.width ?? 0,
    height: box?.height ?? 0,
  }
}

/** With no event line: the filter row and the empty text. */
async function emptyLayout(page: Page): Promise<Record<'filters' | 'empty', Box>> {
  const list = page.getByRole('region', { name: 'What the factory did' })
  const filters = list.locator('div:has(> label > select)')
  const empty = list.locator('p')
  await expect(empty).toHaveCount(1)
  return { filters: await fromTitle(page, filters), empty: await fromTitle(page, empty) }
}

/**
 * Each event line's words, then the page's, compared with the prototype's after the overrides.
 * The product's side is awaited: its heading and filters show before the polled events arrive.
 */
async function expectSameWords(page: Page, reference: Page, where: Situation) {
  const used = new Set<string>()
  const normal = (t: string): string => t.replace(/\s+/g, ' ').trim()
  const theirs = (await reference.locator('li.ev').allInnerTexts()).map((text) =>
    overridden(normal(text), used)
  )
  await expect(page.locator('li[id^="event-"]'), `${where}: lines`).toHaveText(theirs, {
    useInnerText: true,
  })
  await expect(page.locator('main'), `${where}: the page`).toHaveText(
    overridden(await words(reference.locator('#app')), used),
    { useInnerText: true }
  )
  if (where === 'open') {
    for (const o of OVERRIDES) {
      expect(used, `override not found in the prototype: ${o.passage}`).toContain(o.passage)
    }
  }
}

test.describe('Events match the binding prototype in every golden state', () => {
  for (const situation of ['open', 'clear', 'off', 'new', 'unreadable', 'lost'] as const) {
    test(`${situation}: the words, the controls, the line boxes and the filter layout`, async ({
      page,
      context,
    }) => {
      const reference = await context.newPage()
      await prototype(reference, situation)
      await product(page, situation)

      await expectSameWords(page, reference, situation)
      expect(await controls(page), `${situation}: controls`).toEqual(await controls(reference))
      if (situation === 'new' || situation === 'unreadable') {
        const ours = await emptyLayout(page)
        const theirs = await emptyLayout(reference)
        expectSameBox(ours.filters, theirs.filters, `${situation}: filter row`)
        expectSameBox(ours.empty, theirs.empty, `${situation}: empty text`)
      }
      expectSameColumns(
        await lineBoxes(page.locator('li[id^="event-"]')),
        await lineBoxes(reference.locator('li.ev')),
        situation
      )
      expect(Math.abs((await filterGap(page)) - (await filterGap(reference)))).toBeLessThanOrEqual(
        1
      )
    })
  }

  test('open at 600px: the line boxes, each subject above its sentence', async ({
    page,
    context,
  }) => {
    await page.setViewportSize({ width: 600, height: 800 })
    const reference = await context.newPage()
    await reference.setViewportSize({ width: 600, height: 800 })
    await prototype(reference, 'open')
    await product(page, 'open')

    const expected = await lineBoxes(reference.locator('li.ev'))
    await expect(lines(page)).toHaveCount(expected.length)
    const ours = await lineBoxes(lines(page))
    expectSameColumns(ours, expected, '600px')
    ours.forEach(([, subject, sentence], i) => {
      expect(
        (subject?.y ?? 0) + (subject?.height ?? 0),
        `line ${i + 1}: subject above sentence`
      ).toBeLessThanOrEqual((sentence?.y ?? 0) + 0.5)
    })
  })

  test('15: the open Error notices row, its words and boxes', async ({ page, context }) => {
    const WHAT = 'A message in Slack when an error starts and when it clears.'
    const reference = await context.newPage()
    await reference.goto(`${PROTOTYPE}#/settings/connections`)
    await loadFont(reference)
    const theirs = reference.locator('#row-notices')
    await theirs.getByRole('button', { name: 'Change' }).click()
    await serve(page)
    await page.goto('/settings/connections')
    await page.getByRole('button', { name: 'Change Error notices' }).click()
    const ours = page
      .getByRole('listitem')
      .filter({ has: page.getByRole('form', { name: 'Error notices' }) })

    const parts = (row: Locator): Record<string, Locator> => ({
      // The name with its what-line beneath it: the what-line's parent.
      label: row.getByText(WHAT).locator('..'),
      what: row.getByText(WHAT),
      legend: row.locator('legend'),
      on: row.locator('label', { has: row.page().getByRole('radio', { name: 'On (default)' }) }),
      off: row.locator('label', { has: row.page().getByRole('radio', { name: 'Off' }) }),
      save: row.getByRole('button', { name: 'Save' }),
      cancel: row.getByRole('button', { name: 'Cancel' }),
      applies: row.getByText('Applies at once.'),
    })
    const approved = await measure(theirs, parts(theirs), '15: prototype')
    expectSameParts(await measure(ours, parts(ours), '15: product'), approved, '15')
  })
})
