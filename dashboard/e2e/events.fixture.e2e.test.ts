import { expect, type Locator, type Page, test } from '@playwright/test'
import type { EndedSprint, EventLine } from '../src/api/types.gen.ts'
import { EVENTS, EVENTS_NOW, type EventsFixture } from '../src/fixtures/events.ts'
import { ended, inReview } from '../src/fixtures/issue.ts'
import { working } from '../src/fixtures/overview.ts'
import { serve, whilePending } from './support.ts'

/** A copy of a situation's lines a test can change. */
const copy = (fixture: EventsFixture): EventsFixture => structuredClone(fixture)

/** The fixture's lines renumbered after a test added some: the oldest is 0. */
function renumber(fixture: EventsFixture): void {
  fixture.lines = fixture.lines.map((l, i) => ({ ...l, seq: fixture.lines.length - 1 - i }))
}

const lines = (page: Page): Locator =>
  page.getByRole('region', { name: 'Events and runs' }).getByRole('listitem')

const eventRequests = (sent: ReadonlyArray<{ path: string }>): string[] =>
  sent.map((r) => r.path).filter((p) => p.startsWith('/events'))

test('Records lists the newest events, the drops and the filter failures, from the header link', async ({
  page,
}) => {
  const fixture = copy(EVENTS.open)
  const drop = fixture.lines.find((l) => l.issue?.key === 'ACME-150')
  if (drop === undefined) {
    throw new Error('the fixture holds no drop of ACME-150')
  }
  drop.fields['url'] = 'https://github.com/acme/acme-shop/issues/150'
  const sent = await serve(page, { events: fixture, launches: [], now: EVENTS_NOW })
  await page.goto('/')

  await page.getByRole('banner').getByRole('link', { name: 'Records' }).click()
  await page
    .getByRole('navigation', { name: 'Records' })
    .getByRole('link', { name: 'Events and runs' })
    .click()

  await expect(page).toHaveURL('/events')
  const nav = page.getByRole('navigation', { name: 'Main' })
  await expect(nav.getByRole('link', { name: 'Records' })).toHaveAttribute('aria-current', 'page')
  await expect(nav.locator('[aria-current]')).toHaveCount(1)
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Records')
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
  // Every line is read at once, so a filter never misses an older match.
  expect(new Set(eventRequests(sent))).toEqual(new Set(['/events?from=0']))
})

test.describe('filters narrow the list from the URL and say when nothing matches', () => {
  test("the issue filter's lines of one issue, chosen from the focused selects", async ({
    page,
  }) => {
    const sent = await serve(page, { events: EVENTS.open, launches: [], now: EVENTS_NOW })
    await page.goto('/events')
    await expect(lines(page)).toHaveCount(15)

    const show = page.getByRole('combobox', { name: 'Show' })
    await show.focus()
    await show.selectOption({ label: "The issue filter's drops and failures" })
    const issue = page.getByRole('combobox', { name: 'Issue' })
    await issue.focus()
    await issue.selectOption('ACME-153')

    await expect(page).toHaveURL('/events?issue=ACME-153&show=filter')
    await expect(lines(page)).toHaveCount(1)
    await expect(lines(page)).toContainText('The issue filter could not judge ACME-153')
    await expect(issue).toBeFocused()
    expect(eventRequests(sent)).toContain('/events?from=0&show=filter')
  })

  test('lines are recorded and none matches', async ({ page }) => {
    await serve(page, { events: EVENTS.open, launches: [], now: EVENTS_NOW })
    await page.goto('/events?show=filter&issue=ACME-144')

    await expect(page.getByText('No records match these filters.')).toBeVisible()
  })

  test('on separate rows the Sprint, Issue and Show dropdowns start at one left edge', async ({
    page,
  }) => {
    await page.setViewportSize({ width: 320, height: 800 })
    await serve(page, { events: EVENTS.open, launches: [], now: EVENTS_NOW })
    await page.goto('/events')
    await expect(lines(page)).toHaveCount(15)

    const boxes = await Promise.all(
      ['Sprint', 'Issue', 'Show'].map((name) => page.getByRole('combobox', { name }).boundingBox())
    )

    const tops = boxes.map((box) => box?.y)
    expect(new Set(tops).size).toBe(3)
    const lefts = boxes.map((box) => box?.x)
    expect(lefts[1]).toBe(lefts[0])
    expect(lefts[2]).toBe(lefts[0])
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
    await serve(page, { events: EVENTS.open, launches: [], now: EVENTS_NOW })
    await page.goto('/events')

    await lines(page).getByRole('link', { name: inReview.key }).first().click()

    await expect(page).toHaveURL(`/issues/${inReview.key}`)
  })

  test("an ended sprint opens that sprint's record once the delayed answer arrives", async ({
    page,
  }) => {
    await serve(page, {
      events: withSprint(true),
      launches: [],
      now: EVENTS_NOW,
    })
    await page.goto('/events')
    const link = page.getByRole('link', { name: 'Sprint Nov 17' })
    await expect(link).toBeVisible()
    await whilePending(page, '/sprints?current=true', async (arrived) => {
      await link.click()
      await arrived
      await expect(page).toHaveURL(`/sprints#sprint-${ended[0]?.id ?? ''}`)
    })
    await expect(page.getByRole('heading', { level: 1 })).toHaveText(ended[0]?.purpose ?? '')
  })

  test('the current sprint opened directly shows its work once the overview answers', async ({
    page,
  }) => {
    const sprint = working.sprint
    const [base] = ended
    if (sprint === null || base === undefined) {
      throw new Error('the fixtures have a running sprint and an ended one')
    }
    const current: EndedSprint = {
      ...base,
      id: sprint.id,
      purpose: sprint.purpose,
      startedAt: sprint.startedAt,
      endedAt: null,
      reviewed: false,
      keyResults: [],
      agreementState: 'unknown',
    }
    await serve(page, {
      records: [current, ...ended],
      now: EVENTS_NOW,
    })
    await whilePending(page, '/overview', async (arrived) => {
      await page.goto(`/sprints#sprint-${sprint.id}`)
      await arrived
      await expect(page.getByRole('heading', { level: 1 })).toHaveText(sprint.purpose)
    })
    await expect(page.getByRole('region', { name: 'Sprint work' })).toBeVisible()
  })

  test('a fragment naming no sprint record says so, and another fragment opens Records', async ({
    page,
  }) => {
    const errors: Error[] = []
    page.on('pageerror', (e) => errors.push(e))
    await serve(page, { now: EVENTS_NOW })
    await page.goto('/sprints#%E0%A4')

    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Records')

    await page.goto('/sprints#sprint-%E0%A4')

    await expect(page.getByText('This address names no sprint record.')).toBeVisible()
    expect(errors).toEqual([])

    await page.goto('/sprints#sprint-20200101-0000')

    await expect(
      page.getByText('The factory keeps no record of sprint 20200101-0000.')
    ).toBeVisible()
    await page.getByRole('link', { name: 'See every sprint record' }).click()
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Records')
  })

  test('a sprint Records does not list is named in plain text', async ({ page }) => {
    await serve(page, { events: withSprint(false), launches: [], now: EVENTS_NOW })
    await page.goto('/events')

    const name = 'Sprint Nov 17'
    await expect(lines(page).first().getByText(name)).toBeVisible()
    await expect(page.getByRole('link', { name })).toHaveCount(0)
  })
})

test.describe('error notices are turned off from Settings and a refused save keeps the reason in view', () => {
  test('the owner turns them off with the keyboard and they stay off after reload', async ({
    page,
  }) => {
    const sent = await serve(page, {
      saves: [{ section: 'communication', config: { notices: { errors: false } } }],
    })
    await page.goto('/settings/communication')
    const form = page.getByRole('form', { name: 'Communication' })
    const notices = form.getByRole('checkbox', { name: /Send error notices/ })
    await expect(notices).toBeChecked()
    await expect(notices).toHaveAccessibleDescription(
      'Slack reports when an error starts and when it clears, once each. Errors always appear in Records. Turned off, a pause the factory makes itself is still told.'
    )
    await expect(page.getByText('Applies immediately')).toBeVisible()

    await notices.focus()
    await page.keyboard.press('Space')
    await expect(notices).not.toBeChecked()
    await page.keyboard.press('Tab')
    await expect(form.getByRole('button', { name: 'Save changes' })).toBeFocused()
    await page.keyboard.press('Enter')

    await expect(form.getByRole('status')).toHaveText('Saved.')
    expect(sent.filter((r) => r.method === 'PUT')).toEqual([
      {
        method: 'PUT',
        path: '/settings/communication',
        body: { ways: ['slack'], slack: null, notices: { errors: false } },
      },
    ])
    await page.reload()
    await expect(notices).not.toBeChecked()
  })

  test('a refused save shows the reason and keeps the choice', async ({ page }) => {
    await serve(page, {
      saves: [
        {
          section: 'communication',
          errors: { request: 'The settings file could not be written.' },
        },
      ],
    })
    await page.goto('/settings/communication')
    const form = page.getByRole('form', { name: 'Communication' })

    await form.getByRole('checkbox', { name: /Send error notices/ }).uncheck()
    await form.getByRole('button', { name: 'Save changes' }).click()

    await expect(form.getByRole('alert')).toHaveText(
      'Nothing was saved. The settings file could not be written.'
    )
    await expect(form.getByRole('checkbox', { name: /Send error notices/ })).not.toBeChecked()
  })
})
