import type { Meta, StoryObj } from '@storybook/react-vite'
import { expect, fn, userEvent, within } from 'storybook/test'
import type { LaunchRow } from '../../api/types.gen.ts'
import { inReview, NO_DETAIL, runs } from '../../fixtures/issue.ts'
import { NOW } from '../../fixtures/overview.ts'
import { IssueView } from './IssueView.tsx'

const meta = {
  component: IssueView,
  args: {
    issue: inReview,
    ways: ['slack'],
    runs,
    now: NOW,
    onOpenRun: fn(),
    onDownload: fn(async () => undefined),
    onCancel: fn(async () => undefined),
  },
} satisfies Meta<typeof IssueView>

export default meta
type Story = StoryObj<typeof meta>

/** Golden state 5: an issue in Review, its current phase open with its runs. */
export const InReview: Story = {
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByRole('heading', { level: 1 })).toHaveTextContent(inReview.title)
    await expect(canvas.getByText(/is judging findings/)).toHaveTextContent(
      'Executor is judging findings · for 3 min follow'
    )
    // The line's own "follow" comes before the path's.
    const follows = canvas.getAllByRole('button', { name: 'follow' })
    await expect(follows).toHaveLength(2)
    await expect(canvas.getAllByText(/Code review, round 1/)).not.toHaveLength(0)
    await expect(canvas.queryByText(/code-review round/)).toBeNull()
    const path = canvas.getByRole('region', { name: 'Path' })
    await expect(within(path).getByText(/^now/)).toBeVisible()
    await userEvent.click(within(path).getByRole('button', { name: 'follow' }))
    await expect(args.onOpenRun).toHaveBeenCalledWith(runs[0]?.id)
    await expect(
      within(path).getByText(
        'Next: the quality checks, then the reviews check again, if a correction is applied; otherwise the push.'
      )
    ).toBeVisible()
    await expect(canvas.getByText('Medium')).toBeVisible()
    await expect(canvas.getByText('3 findings: 2 applied, 1 being judged.')).toBeVisible()
    await expect(
      canvas.getByText('5 runs, 1 running. $1.31 so far; 2 have no known cost.')
    ).toBeVisible()
    const opener = canvas.getByRole('button', { name: 'Cancel issue…' })
    await expect(canvas.queryByRole('region', { name: 'Cancel this issue' })).toBeNull()
    await userEvent.click(opener)
    await expect(opener).toHaveAttribute('aria-expanded', 'true')
    await expect(canvas.getByText(/marks it canceled on Linear/)).toBeVisible()
  },
}

/** A cancel already sent stays sent when its panel is closed and opened again before the page shows the issue ended. */
export const CancelSentThenReopened: Story = {
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    const opener = canvas.getByRole('button', { name: 'Cancel issue…' })
    await userEvent.click(opener)
    await userEvent.click(canvas.getByRole('button', { name: 'Cancel the issue' }))
    await expect(args.onCancel).toHaveBeenCalledTimes(1)
    await userEvent.click(opener)
    await userEvent.click(opener)
    await expect(canvas.getByRole('button', { name: 'Cancel the issue' })).toBeDisabled()
    await expect(canvas.getByText('Canceled. The work stops within seconds.')).toBeVisible()
  },
}

/** Waiting for the owner: the action and where to take it. */
export const WaitingForYou: Story = {
  args: {
    issue: {
      ...inReview,
      now: { ...inReview.now, section: 'you', activity: null, next: null, since: null },
      decision: {
        issue: inReview.key,
        ask: 'approve-merge',
        title: inReview.title,
        link: 'https://acme.slack.test/archives/C01/p2',
        delivered: true,
      },
    },
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByText('Waiting for you: Approve merge')).toBeVisible()
    await expect(canvas.getByRole('link', { name: /Answer in Slack/ })).toBeVisible()
  },
}

const waitingIssue = (link: string | null, delivered: boolean) => ({
  ...inReview,
  now: { ...inReview.now, section: 'you' as const, activity: null, next: null, since: null },
  decision: {
    issue: inReview.key,
    ask: 'approve-merge' as const,
    title: inReview.title,
    link,
    delivered,
  },
})
const MESSAGE = 'https://acme.slack.test/archives/C01/p2'

/** The Now line as a sighted owner reads it. */
function nowLine(canvasElement: HTMLElement) {
  const line = within(canvasElement)
    .getByText(/^Waiting for you:/)
    .closest('p')
  return (line?.textContent ?? '').replace(/ \(opens in a new tab\)/g, '')
}

/** Both ways chosen, the message linked: answer in Slack, or in the session. */
export const WaitingForYouWithBoth: Story = {
  args: { issue: waitingIssue(MESSAGE, true), ways: ['slack', 'session'] },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByRole('link', { name: /Answer in Slack/ })).toHaveAttribute(
      'href',
      MESSAGE
    )
    await expect(nowLine(canvasElement)).toBe(
      'Waiting for you: Approve merge Answer in Slack ↗ · or in your coding agent session'
    )
  },
}

/** Slack only, the message delivered without a link: answer in Slack, with nothing to open. */
export const WaitingForYouDeliveredWithoutALink: Story = {
  args: { issue: waitingIssue(null, true) },
  play: async ({ canvasElement }) => {
    await expect(nowLine(canvasElement)).toBe('Waiting for you: Approve merge Answer in Slack.')
  },
}

/** Both ways chosen, nothing delivered to Slack yet: the session is where it is answered. */
export const WaitingForYouUndeliveredWithBoth: Story = {
  args: { issue: waitingIssue(null, false), ways: ['slack', 'session'] },
  play: async ({ canvasElement }) => {
    await expect(nowLine(canvasElement)).toBe(
      'Waiting for you: Approve merge Answer in your coding agent session.'
    )
  },
}

/** Only the session chosen: answered there, with the message asked in Slack before still linked. */
export const WaitingForYouWithTheSessionOnly: Story = {
  args: { issue: waitingIssue(MESSAGE, true), ways: ['session'] },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(nowLine(canvasElement)).toBe(
      'Waiting for you: Approve merge Answer in your coding agent session. · Slack message ↗'
    )
    await expect(canvas.getByRole('link', { name: /Slack message/ })).toHaveAttribute(
      'href',
      MESSAGE
    )
    await expect(canvas.queryByText(/Answer in Slack/)).toBeNull()
  },
}

/** The ways are unknown: no way is named, and the recorded message keeps its link. */
export const WaitingForYouWhileTheWaysAreUnknown: Story = {
  args: { issue: waitingIssue(MESSAGE, true), ways: null },
  play: async ({ canvasElement }) => {
    await expect(nowLine(canvasElement)).toBe('Waiting for you: Approve merge Slack message ↗')
  },
}

/** Waiting to start while as many issues as Settings allows are in progress. */
export const WaitingForAnIssueToEnd: Story = {
  args: {
    runs: [],
    issue: {
      ...inReview,
      pullRequest: null,
      scale: null,
      scaleEvidence: [],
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
    await expect(canvas.getAllByText(/^Starts when one of ACME-142, ACME-144 ends/)).toHaveLength(1)
    await expect(canvas.getByText('No runs yet.')).toBeVisible()
    await expect(canvas.queryByText('See them in Activity')).toBeNull()
    await expect(canvas.getByRole('link', { name: 'Settings' })).toHaveAttribute(
      'href',
      '/settings/safety'
    )
  },
}

/** An issue closed as already done: the phases it never reached say why, not what they hold. */
export const ClosedFirst: Story = {
  args: {
    issue: {
      ...inReview,
      scale: null,
      now: { ...inReview.now, section: 'done', ended: 'closed', endedAt: '2026-11-21T12:00:00Z' },
      path: inReview.path.map((p) =>
        p.phase === 'requirements' ? p : { ...p, state: 'skipped', startedAt: null, endedAt: null }
      ),
    },
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getAllByText('Not needed: the issue was closed.')).toHaveLength(4)
    await expect(canvas.queryByText(/The executor implements each task/)).toBeNull()
    await expect(canvas.queryByRole('button', { name: 'Cancel issue…' })).toBeNull()
    await expect(canvas.getByText('Not judged: the issue ended first.')).toBeVisible()
  },
}

/**
 * A held run's page in the sprint it was carried out of: past work, so it offers no cancel, and
 * its prototype is that sprint's copy.
 */
export const HeldInAnEarlierSprint: Story = {
  args: {
    issue: {
      ...inReview,
      sprint: '20261117-0900',
      live: false,
      prototype: true,
      now: { ...inReview.now, section: 'done', ended: 'held', endedAt: '2026-11-20T17:00:00Z' },
    },
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.queryByRole('button', { name: 'Cancel issue…' })).toBeNull()
    await expect(canvas.getByRole('link', { name: 'Prototype' })).toHaveAttribute(
      'href',
      '/issues/ACME-141/prototype?sprint=20261117-0900'
    )
  },
}

/** The owner canceled with words that already end a sentence: the line keeps one period. */
export const CanceledWithWords: Story = {
  args: {
    issue: {
      ...inReview,
      canceled: 'Billing takes this over.',
      now: { ...inReview.now, section: 'done', ended: 'canceled', endedAt: '2026-11-21T12:00:00Z' },
    },
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(
      canvas.getByText(/^Canceled by you at .*: Billing takes this over\.$/)
    ).toBeVisible()
  },
}

/** Waiting to start after one dependency merges. */
export const WaitingForADependency: Story = {
  args: {
    runs: [],
    issue: {
      ...inReview,
      now: {
        ...inReview.now,
        section: 'waiting-to-start',
        phase: null,
        activity: null,
        next: null,
        since: null,
        wait: { reason: 'after', keys: ['ACME-142'] },
      },
    },
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByText('Starts after ACME-142 merges.')).toBeVisible()
  },
}

/** A small change: Design is skipped and says why. */
export const SmallChange: Story = {
  args: {
    issue: {
      ...inReview,
      scale: 'small',
      path: inReview.path.map((p) =>
        p.phase === 'design' ? { ...p, state: 'skipped', startedAt: null, endedAt: null } : p
      ),
    },
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByText('A small change goes straight to building.')).toBeVisible()
  },
}

/** The last task's test review with no task to redo: the quality checks follow, not the remaining tasks. */
export const LastTaskTestReview: Story = {
  args: {
    issue: {
      ...inReview,
      now: {
        ...inReview.now,
        phase: 'build',
        activity: 'reviewing-tests',
        next: { follows: 'quality-checks', ifApplied: null },
      },
      path: inReview.path.map((p) => {
        switch (p.phase) {
          case 'build':
            return { ...p, state: 'now', endedAt: null }
          case 'review':
          case 'merge':
            return { ...p, state: 'ahead', startedAt: null, endedAt: null }
          default:
            return p
        }
      }),
    },
  },
  play: async ({ canvasElement }) => {
    const path = within(canvasElement).getByRole('region', { name: 'Path' })
    await expect(within(path).getByText('Next: the quality checks.')).toBeVisible()
    await expect(within(path).queryByText(/the remaining tasks/)).toBeNull()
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

/** Each design-phase step ran a preparation turn and its work; the path lists the step once. */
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
    const path = within(within(canvasElement).getByRole('region', { name: 'Path' }))
    await expect(path.getByText('1 run')).toBeInTheDocument()
    await expect(path.getAllByText(/read the issue/)).toHaveLength(1)
    await expect(path.getAllByText(/read the code/)).toHaveLength(1)
    await expect(path.getAllByText(/decided which documents it needs/)).toHaveLength(1)
    await expect(path.queryByText(/found nothing to ask you|asked you|told you/)).toBeNull()
    await expect(
      path.getByText(/checked whether to ask you anything before writing the design/)
    ).toHaveTextContent('→ failed')
    await expect(
      path.getByText(/is checking whether to ask you anything before writing the design/)
    ).toBeVisible()
    await expect(path.getByRole('button', { name: 'follow' })).toBeVisible()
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
    const path = within(within(canvasElement).getByRole('region', { name: 'Path' }))
    await userEvent.click(path.getByText('3 runs'))
    await expect(path.getByText(/judged the 3 findings/)).toHaveTextContent(
      'Lead judged the 3 findings → 2 applied · 1 declined'
    )
  },
}
