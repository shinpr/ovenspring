import type { Meta, StoryObj } from '@storybook/react-vite'
import { expect, fn, userEvent, within } from 'storybook/test'
import type { LaunchRow } from '../../api/types.gen.ts'
import { inReview, NO_DETAIL, runs } from '../../fixtures/issue.ts'
import {
  GH204_QUESTION,
  GH208_EARLIER,
  GH208_LIVE,
  JOURNEY_NOW,
  PULL_57,
} from '../../fixtures/journey.ts'
import { NOW, request } from '../../fixtures/overview.ts'
import { IssueView } from './IssueView.tsx'

const meta = {
  component: IssueView,
  args: {
    issue: inReview,
    ways: ['slack'],
    previewEnabled: false,
    runs,
    now: NOW,
    onDownload: fn(async () => undefined),
    onCancel: fn(async () => undefined),
  },
} satisfies Meta<typeof IssueView>

export default meta
type Story = StoryObj<typeof meta>

const runPage = (run: LaunchRow | undefined): string => `/runs/${encodeURIComponent(run?.id ?? '')}`

/** What a sighted owner reads in an element: the new-tab notes for screen readers left out. */
function shown(element: HTMLElement | null): string {
  return (element?.textContent ?? '').replace(/ (in Slack |on GitHub )?\(opens in a new tab\)/g, '')
}

/**
 * Golden state 4: an issue in Review leads with its outcome and what it leaves out, then where it
 * stands; its runs newest first with their total, the phases it reached, and its findings on demand.
 */
export const InReview: Story = {
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByRole('heading', { level: 1 })).toHaveTextContent(
      inReview.outcome ?? ''
    )
    await expect(canvas.getByText(inReview.title)).toBeVisible()
    await expect(canvas.getByText('Outside scope · Ranking by popularity')).toBeVisible()
    await expect(canvas.getByText('Review', { selector: 'b' }).closest('p')).toHaveTextContent(
      'Review · Judging findings'
    )
    await expect(canvas.getByRole('link', { name: 'Sprint record' })).toHaveAttribute(
      'href',
      '/sprints#sprint-20261121-0905'
    )
    await expect(canvas.getByRole('heading', { name: /^Runs/ })).toHaveTextContent(
      'Runs $1.31 + pending + unreported'
    )
    const list = within(canvas.getByRole('list', { name: 'Runs, newest first' }))
    const lines = list.getAllByRole('listitem')
    await expect(lines.map((l) => within(l).getByRole('link').getAttribute('href'))).toEqual(
      [runs[0], runs[1], runs[2], runs[3], runs[4]].map(runPage)
    )
    await expect(lines[0]).toHaveTextContent(/3 min, running · Cost pending$/)
    const phases = canvas.getByRole('region', { name: 'Phase history' })
    await expect(within(phases).getAllByRole('listitem')).toHaveLength(4)
    await expect(within(phases).getByText(/– now$/)).toBeVisible()
    await userEvent.click(canvas.getByText('Review findings · 3'))
    await expect(
      canvas.getByText(/The attribute name is put into the SQL text/).closest('li')
    ).toHaveTextContent(/^Round 1 · Security review · .* Still unanswered$/)
  },
}

/** A live issue's request from the overview sits where its position would, with where to act. */
export const WaitingForYourMerge: Story = {
  args: {
    issue: GH208_LIVE,
    now: JOURNEY_NOW,
    requests: [
      request('merge-on-github', GH208_LIVE.title, {
        issue: 'GH-208',
        sprint: GH208_LIVE.sprint,
        link: PULL_57,
        delivered: true,
      }),
    ],
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByRole('link', { name: /Merge #57 on GitHub/ })).toHaveAttribute(
      'href',
      PULL_57
    )
    await expect(canvas.queryByText('Review', { selector: 'b' })).toBeNull()
  },
}

/** Before the overview is read, the issue's own answer says what waits on the owner. */
export const WaitingFromTheIssueAlone: Story = {
  args: {
    issue: {
      ...inReview,
      key: 'GH-204',
      sprint: GH204_QUESTION.sprint,
      now: { ...inReview.now, section: 'you', phase: 'design', activity: null, next: null },
      decision: GH204_QUESTION,
    },
  },
  play: async ({ canvasElement }) => {
    await expect(
      within(canvasElement).getByText(/^Should the reminder go to the billing contact/)
    ).toBeVisible()
  },
}

/**
 * A key worked again: its earlier run's page shows that run's ending and why, its own answers and
 * documents, and offers no cancel, whatever waits on the run under way.
 */
export const EarlierRunOfAReopenedKey: Story = {
  args: { issue: GH208_EARLIER, now: JOURNEY_NOW, runs: [], requests: [] },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByText('Dropped', { selector: 'b' }).closest('p')).toHaveTextContent(
      /^Dropped · .* · The rates belong to the importer, which GH-203 replaces\.$/
    )
    await userEvent.click(canvas.getByText('Answered decisions'))
    await expect(canvas.getByText('Drop this issue?').closest('li')).toHaveTextContent(
      /Drop this issue\? Replied in your coding agent sessionYes, the importer covers it\.$/
    )
    await userEvent.click(canvas.getByText('Documents'))
    await expect(canvas.getByText('docs/prd/customer-rates-prd.md')).toBeVisible()
    await expect(canvas.queryByText('Cancel this issue…')).toBeNull()
    await expect(canvas.queryByRole('heading', { name: /^Runs/ })).toBeNull()
  },
}

/** Part of the record could not be read: the page says so and keeps what it could read. */
export const HistoryIncomplete: Story = {
  args: { issue: { ...GH208_LIVE, historyIncomplete: true, answers: [], documents: [] } },
  globals: { theme: 'dark' },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByText(/^Part of this issue's history could not be read/)).toBeVisible()
    await expect(canvas.getByText('Review findings · 2')).toBeVisible()
  },
}

/** A cancel sent stays sent when the disclosure is closed and opened again. */
export const CancelSentThenReopened: Story = {
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    const opener = canvas.getByText('Cancel this issue…')
    await userEvent.click(opener)
    await expect(canvas.getByText(/Linear records the cancellation/)).toBeVisible()
    await userEvent.click(canvas.getByRole('button', { name: 'Cancel ACME-141' }))
    await expect(args.onCancel).toHaveBeenCalledTimes(1)
    await userEvent.click(opener)
    await userEvent.click(opener)
    await expect(canvas.getByRole('button', { name: 'Cancel ACME-141' })).toBeDisabled()
  },
}

/** Waiting to start while as many issues as Settings allows are in progress. */
export const WaitingForAnIssueToEnd: Story = {
  args: {
    runs: [],
    issue: {
      ...inReview,
      pullRequest: null,
      outcome: null,
      nonGoals: [],
      path: inReview.path.map((p) => ({
        ...p,
        state: 'ahead' as const,
        startedAt: null,
        endedAt: null,
      })),
      findings: [],
      now: {
        ...inReview.now,
        section: 'waiting-to-start',
        phase: null,
        activity: null,
        next: null,
        since: null,
        wait: { reason: 'place', heldBy: ['ACME-142', 'ACME-144'] },
      },
    },
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByRole('heading', { level: 1 })).toHaveTextContent(inReview.title)
    await expect(shown(canvas.getByText('Waiting to start', { selector: 'b' }).closest('p'))).toBe(
      'Waiting to start · Starts when ACME-142 or ACME-144 ends: Settings limits how many run at once'
    )
    await expect(canvas.queryByRole('heading', { name: /^Runs/ })).toBeNull()
    await expect(canvas.queryByRole('region', { name: 'Phase history' })).toBeNull()
  },
}

/** The owner canceled with words: the ending says them. */
export const CanceledWithWords: Story = {
  args: {
    issue: {
      ...inReview,
      canceled: 'Billing takes this over.',
      endingReason: 'Billing takes this over.',
      now: { ...inReview.now, section: 'done', ended: 'canceled', endedAt: '2026-11-21T12:00:00Z' },
    },
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(
      canvas.getByText('Canceled by you', { selector: 'b' }).closest('p')
    ).toHaveTextContent(/· Billing takes this over\.$/)
    await expect(canvas.queryByText('Cancel this issue…')).toBeNull()
  },
}

const lead = (id: string, step: LaunchRow['step'], change: Partial<LaunchRow> = {}): LaunchRow => {
  const [base] = runs
  if (base === undefined) {
    throw new Error('the fixture has no runs')
  }
  return {
    ...base,
    id,
    endedAt: '2026-11-21T09:30:00Z',
    role: 'lead',
    step,
    phase: 'design',
    cli: 'claude',
    result: 'done',
    detail: NO_DETAIL,
    ...change,
  }
}

/** Each design-phase step ran a preparation turn and its work; each reads as what it was. */
export const PreparationTurns: Story = {
  args: {
    issue: {
      ...inReview,
      now: { ...inReview.now, phase: 'design', activity: 'writing-the-design', next: null },
      path: inReview.path.map((p) => {
        switch (p.phase) {
          case 'requirements':
            return p
          case 'design':
            return { ...p, state: 'now', endedAt: null }
          default:
            return { ...p, state: 'ahead', startedAt: null, endedAt: null }
        }
      }),
    },
    runs: [
      lead('design-2.1', 'design', {
        endedAt: null,
        result: 'running',
        preparation: 'unsettled',
      }),
      lead('design-1.1', 'design', { result: 'failed', preparation: 'unsettled' }),
      lead('scope-work.1', 'scope-check'),
      lead('scope-prepare.1', 'scope-check', { preparation: 'told' }),
      lead('analysis-work.1', 'codebase-analysis'),
      lead('analysis-prepare.1', 'codebase-analysis', { preparation: 'asked' }),
      lead('requirements-work.1', 'requirements', { phase: 'requirements' }),
      lead('requirements-prepare.1', 'requirements', {
        phase: 'requirements',
        preparation: 'nothing-to-ask',
      }),
    ],
  },
  play: async ({ canvasElement }) => {
    const list = within(within(canvasElement).getByRole('list', { name: 'Runs, newest first' }))
    const names = list.getAllByRole('link').map((l) => l.textContent)
    await expect(names).toEqual([
      'Lead is checking whether to ask you anything before writing the design',
      'Lead checked whether to ask you anything before writing the design',
      'Lead decided which documents it needs',
      'Lead told you something before deciding which documents it needs',
      'Lead read the code',
      'Lead asked you a question before reading the code',
      'Lead read the issue',
      'Lead found nothing to ask you before reading the issue',
    ])
    await expect(list.getAllByRole('listitem')[1]).toHaveTextContent('→ failed')
  },
}

/** The lead rewrote the design on a review's findings; its line in the design phase says how it judged them. */
export const LeadJudgedDesignFindings: Story = {
  args: {
    runs: [
      ...runs,
      lead('design-2.1', 'design', { detail: { ...NO_DETAIL, applied: 2, declined: 1 } }),
      lead('design-review.1', 'design-review', {
        role: 'reviewer',
        result: 'findings',
        detail: { ...NO_DETAIL, found: 3 },
      }),
      lead('design-1.1', 'design'),
    ],
  },
  play: async ({ canvasElement }) => {
    const line = within(canvasElement)
      .getByText(/judged the 3 findings/)
      .closest('li')
    await expect(line).toHaveTextContent(/Lead judged the 3 findings → 2 applied · 1 declined/)
  },
}
