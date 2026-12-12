import type { Meta, StoryObj } from '@storybook/react-vite'
import { expect, fn, userEvent, within } from 'storybook/test'
import type { EndedSprint, EventLine } from '../../api/types.gen.ts'
import { RecordDownload } from '../../components/RecordDownload/RecordDownload.tsx'
import { EVENTS, EVENTS_NOW, type EventsFixture } from '../../fixtures/events.ts'
import { ended, runs } from '../../fixtures/issue.ts'
import { issueOptions, matching, shown, sprintOptions, timeline } from '../../lib/timeline.ts'
import { EventsView } from './EventsView.tsx'

/** The sprint the events fixture's lines were recorded in, as Records lists it. */
const RECORDS: EndedSprint[] = ended.map((s, i) =>
  i === 0
    ? {
        ...s,
        id: '20261127-0902',
        purpose: 'Shoppers can find a product by what it does, not only by its name.',
        startedAt: '2026-11-27T09:02:00Z',
        endedAt: null,
      }
    : s
)

/** What the page shows first for a fixture's lines and the runs, with `sprint` and `issue` chosen. */
function first(fixture: EventsFixture, sprint = '', issue = '') {
  const all = timeline(fixture.lines, runs, 'all')
  const matches = matching(all, { show: 'all', sprint, issue })
  const rows = shown(matches, undefined)
  return {
    sprint,
    issue,
    sprints: sprintOptions(RECORDS, all, sprint),
    issues: issueOptions(all, fixture.issues, issue),
    rows,
    more: rows.length < matches.length,
    empty: matches.length === 0 ? ('no-match' as const) : null,
    errors: fixture.unreadable ? null : fixture.errorsNow,
    notices: fixture.notices,
  }
}

const meta = {
  component: EventsView,
  args: {
    show: 'all',
    ...first(EVENTS.open),
    onFilter: fn(),
    onOlder: fn(),
    events: { failed: false, answeredAt: EVENTS_NOW },
    runs: { failed: false, answeredAt: EVENTS_NOW },
    attributionIncomplete: false,
    slack: true,
    records: RECORDS,
    download: null,
    announcement: '',
    now: EVENTS_NOW,
  },
} satisfies Meta<typeof EventsView>

export default meta
type Story = StoryObj<typeof meta>

const list = (canvas: ReturnType<typeof within>) =>
  canvas.getByRole('region', { name: 'Events and runs' })

/** Two errors going on above the filters; events and runs in one list, newest first. */
export const TwoErrorsGoingOn: Story = {
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByRole('heading', { level: 1 })).toHaveTextContent('Records')
    await expect(canvas.getByRole('link', { name: 'Events and runs' })).toHaveAttribute(
      'aria-current',
      'page'
    )
    const now = canvas.getByRole('region', { name: 'Errors now' })
    await expect(now).toHaveTextContent("Can't reach GitHub")
    await expect(now).toHaveTextContent('The issue filter fails')
    const entries = list(canvas)
    await expect(entries).toHaveTextContent(
      'The issue filter could not judge ACME-153: ./.ovenspring/filter-issue.sh exited with 127 (jq: command not found). The issue goes on as without a filter.'
    )
    await expect(entries).toHaveTextContent('Happened 23 times so far, last at')
    const sprints = within(entries).getAllByRole('link', { name: 'Sprint Nov 27' })
    for (const link of sprints) {
      await expect(link).toHaveAttribute('href', '/sprints#sprint-20261127-0902')
    }
    await expect(within(entries).getAllByRole('listitem')).toHaveLength(15)
    await userEvent.click(canvas.getByRole('button', { name: 'Show older records' }))
    await expect(args.onOlder).toHaveBeenCalled()
  },
}

/** Both errors cleared: Errors now gives way to the list, which keeps each Cleared line. */
export const NothingWrongNow: Story = {
  args: first(EVENTS.clear),
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.queryByRole('region', { name: 'Errors now' })).toBeNull()
    await expect(canvas.getByText('GitHub answers again.')).toBeVisible()
    await expect(canvas.getAllByText('Cleared').length).toBeGreaterThanOrEqual(2)
  },
}

/** Notices off with Slack chosen: Errors now leads to where they are turned on. */
export const NoticesOff: Story = {
  args: first(EVENTS.off),
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(
      canvas.getByText(/Error notices are off, so Slack tells you nothing about these\./)
    ).toBeVisible()
    await expect(canvas.getByRole('link', { name: 'Turn them on in Settings' })).toHaveAttribute(
      'href',
      '/settings/communication'
    )
    await expect(canvas.getAllByText(/Not told: error notices are off\./)).toHaveLength(2)
  },
}

/** Without Slack, error notices reach no one, so Errors now has no note about turning them on. */
export const NoticesOffWithoutSlack: Story = {
  args: { ...first(EVENTS.off), slack: false },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByRole('heading', { name: 'Errors now' })).toBeVisible()
    await expect(canvas.queryByText(/Error notices are off/)).toBeNull()
  },
}

/** Nothing recorded yet, and nothing wrong. */
export const NothingRecorded: Story = {
  args: { ...first(EVENTS.new), rows: [], empty: 'nothing-recorded' },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByText('Nothing has been recorded yet.')).toBeVisible()
    await expect(canvas.queryByRole('region', { name: 'Errors now' })).toBeNull()
  },
}

/** The events could not be read on entry: the runs still list, and Errors now is not known. */
export const EventsUnreadable: Story = {
  args: {
    ...first(EVENTS.unreadable),
    errors: null,
    events: { failed: true, answeredAt: undefined },
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByRole('alert')).toHaveTextContent(
      'The events could not be read, so only runs are listed and whether something is wrong now is not known.'
    )
    await expect(canvas.getByText('Not known while the events cannot be read.')).toBeVisible()
    await expect(
      within(list(canvas)).getByRole('link', { name: 'Executor is judging the 4 findings' })
    ).toHaveAttribute('href', '/runs/20261121-141700-review-response-ACME-141.1')
  },
}

/** The runs' records could not be read: events that name only their run are not placed. */
export const AttributionIncomplete: Story = {
  args: { attributionIncomplete: true, runs: { failed: true, answeredAt: EVENTS_NOW } },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(
      canvas.getByText(/an event that names only its run shows no issue or sprint/)
    ).toBeVisible()
    await expect(canvas.getByText(/The runs could not be read since \d{2}:\d{2}\./)).toBeVisible()
  },
}

/** An issue chosen: its entries alone, and the download of its whole record. */
export const OneIssue: Story = {
  args: {
    ...first(EVENTS.open, '', 'ACME-153'),
    download: <RecordDownload name="ACME-153" onDownload={fn(async () => undefined)} />,
    announcement: '2 records match.',
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByRole('combobox', { name: 'Issue' })).toHaveValue('ACME-153')
    await expect(canvas.getByRole('button', { name: 'Download ACME-153 (.jsonl)' })).toBeVisible()
    for (const item of within(list(canvas)).getAllByRole('listitem')) {
      await expect(item).toHaveTextContent('ACME-153')
    }
  },
}

/** Filters no entry matches. */
export const NoMatch: Story = {
  args: first(EVENTS.open, '20200101-0000', 'ACME-144'),
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByText('No records match these filters.')).toBeVisible()
  },
}

const open: readonly EventLine[] = EVENTS.open.lines
const [newest, ...rest] = open

/** A repeat on another issue, a notice not attempted yet, one whose attempt failed, and a sprint
 * Records does not list. */
export const RepeatWaitingFailedAndUnlistedSprint: Story = {
  args: first({
    ...EVENTS.open,
    lines: [
      ...(newest === undefined
        ? []
        : [
            {
              ...newest,
              kind: 'filter-failed',
              fields: {
                issue: 'ACME-144',
                error: 'exited with 2',
                command: './.ovenspring/filter-issue.sh',
              },
              issue: { key: 'ACME-144', known: true },
              error: {
                role: 'repeat' as const,
                key: 'filter' as const,
                cause: 'exited with 2',
                times: 1,
                last: newest.at,
                startedAt: '2026-11-27T14:05:00Z',
              },
            },
          ]),
      {
        seq: 900,
        at: '2026-11-27T12:00:00Z',
        kind: 'sprint-begun',
        fields: { sprint: '20261128-0900' },
        issue: null,
        sprint: { id: '20261128-0900', purpose: null, listed: false },
        error: null,
      },
      {
        seq: 899,
        at: '2026-11-27T11:00:00Z',
        kind: 'error-cleared',
        fields: { failure: { key: 'filter', since: '2026-11-27T10:00:00Z' }, removed: true },
        issue: null,
        sprint: null,
        error: {
          role: 'cleared',
          key: 'filter',
          startedAt: '2026-11-27T10:00:00Z',
          times: 2,
          removed: true,
          told: { state: 'waiting' },
        },
      },
      {
        seq: 898,
        at: '2026-11-27T10:50:00Z',
        kind: 'error-cleared',
        fields: { failure: { key: 'filter', since: '2026-11-27T09:00:00Z' } },
        issue: null,
        sprint: null,
        error: {
          role: 'cleared',
          key: 'filter',
          startedAt: '2026-11-27T09:00:00Z',
          times: 1,
          removed: false,
          told: { state: 'failed' },
        },
      },
      ...rest.slice(0, 3),
    ],
  }),
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByText(/Same error as at .+, so no new message\./)).toBeVisible()
    await expect(canvas.getByText('Sprint Nov 28')).toBeVisible()
    await expect(canvas.queryByRole('link', { name: 'Sprint Nov 28' })).toBeNull()
    await expect(canvas.getByText('The issue filter was removed.')).toBeVisible()
    const line = (seq: number): HTMLElement => {
      const found = canvasElement.querySelector<HTMLElement>(`#event-${seq}`)
      if (found === null) {
        throw new Error(`event ${seq} is not on the page`)
      }
      return found
    }
    await expect(within(line(899)).getByText('Not told yet.')).toBeVisible()
    await expect(
      within(line(898)).getByText('Not told: Slack did not confirm the message.')
    ).toBeVisible()
  },
}

/** Slack not chosen: a start and a clear recorded with no notice due show no line about being
 * told. */
export const NoNoticeDue: Story = {
  args: first({
    ...EVENTS.open,
    lines: open.map((l) =>
      l.error === null || l.error.role === 'repeat'
        ? l
        : { ...l, error: { ...l.error, told: { state: 'notDue' as const } } }
    ),
  }),
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    const entries = list(canvas)
    await expect(entries).toHaveTextContent('Happened 23 times so far, last at')
    await expect(entries).not.toHaveTextContent(/Not told|You were told/)
  },
}
