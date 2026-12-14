import type { Meta, StoryObj } from '@storybook/react-vite'
import { expect, within } from 'storybook/test'
import { catchUp, JOURNEY_NOW, journeyPaused, PULL_57, requests } from '../../fixtures/journey.ts'
import { missing, NOW, paused, problem, request, working } from '../../fixtures/overview.ts'
import { clock } from '../../lib/time.ts'
import { NowView } from './NowView.tsx'

const meta = {
  component: NowView,
  args: { overview: working, now: NOW },
} satisfies Meta<typeof NowView>

export default meta
type Story = StoryObj<typeof meta>

/** The factory's state line above the sprint, as a sighted owner reads it. */
function state(canvasElement: HTMLElement) {
  return within(canvasElement).getAllByRole('status')[0]
}

/** The row of an issue in the sprint's work, by its key. */
function workRow(canvasElement: HTMLElement, key: string): HTMLElement {
  const work = within(canvasElement).getByRole('region', { name: 'Sprint work' })
  return within(work).getByRole('listitem', { name: new RegExp(`^${key} `) })
}

/** What a sighted owner reads in an element: the new-tab notes for screen readers left out. */
function shown(element: HTMLElement): string {
  return (element.textContent ?? '').replace(/ (in Slack |on GitHub )?\(opens in a new tab\)/g, '')
}

/**
 * Golden state 1: the sprint at work. Each issue has one row in a stable list, with its repetition,
 * its time in phase and in its run, and what it cost; nothing waits on the owner.
 */
export const CatchUp: Story = {
  args: { overview: catchUp, now: JOURNEY_NOW },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(state(canvasElement)).toHaveTextContent('Factory working · Nothing needs you')
    await expect(canvas.getByRole('heading', { level: 1 })).toHaveTextContent(
      'Customers get invoices they can trust without asking support.'
    )
    await expect(canvas.getByText(/^Sprint begun/)).toHaveTextContent(
      /^Sprint begun Dec 12 · Cost \$5\.48 \+ pending \+ unreported Sprint record$/
    )
    const gh208 = workRow(canvasElement, 'GH-208')
    await expect(shown(gh208)).toBe(
      'GH-208 Invoices keep the default rate when a customer has noneReview #57 on GitHub ↗ReviewReviews running · Round 3 after two correctionsIn phase 2 h 6 min, Run · 6 minIssue cost $1.85 + pending + unreported'
    )
    await expect(shown(workRow(canvasElement, 'GH-202'))).toMatch(/Merged.*Issue cost \$2\.31$/)
    await expect(shown(workRow(canvasElement, 'GH-203'))).toMatch(
      /Closed: already done.* · The importer already reads every rate\./
    )
    await expect(shown(workRow(canvasElement, 'GH-205'))).toMatch(/Issue cost \$1\.20 \+ pending$/)
    await expect(shown(workRow(canvasElement, 'GH-206'))).toMatch(/Issue cost —$/)
    await expect(canvas.queryByRole('region', { name: 'Waiting for you' })).toBeNull()
    await expect(within(gh208).getByRole('link', { name: /^GH-208/ })).toHaveAttribute(
      'href',
      '/issues/GH-208?sprint=20261212-0800'
    )
  },
}

/**
 * Golden state 2: requests wait on the owner. GH-204's question sits on its row and names the
 * issues it holds; GH-208's merge leads to its pull request; the requests of no row of this sprint
 * stay beside it.
 */
export const Requests: Story = {
  args: { overview: requests, now: JOURNEY_NOW },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByText(/waiting for you$/)).toHaveTextContent('2 waiting for you')
    await expect(shown(workRow(canvasElement, 'GH-204'))).toMatch(
      /Waiting for youDesign.*Should the reminder go to the billing contact or to the account owner\? Design waits\. Also waiting: GH-206 directly, GH-207 through them\.Answer in Slack ↗$/
    )
    await expect(
      within(workRow(canvasElement, 'GH-208')).getByRole('link', { name: /Merge #57 on GitHub/ })
    ).toHaveAttribute('href', PULL_57)
    const apart = canvas.getByRole('region', { name: 'Waiting for you' })
    await expect(within(apart).getAllByRole('listitem')).toHaveLength(3)
    await expect(within(apart).getByText(/Should a reminder add a late fee\?/)).toBeVisible()
  },
}

/** Golden state 2, the pause: the same rows in place, on hold, and the cause and how to resume. */
export const Paused: Story = {
  args: { overview: journeyPaused, now: JOURNEY_NOW },
  globals: { theme: 'dark' },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(state(canvasElement)).toHaveTextContent('Paused')
    await expect(
      canvas.getByText(
        /^Claude Code needs you to sign in: .* Nothing new starts until you resume\.$/
      )
    ).toBeVisible()
    await expect(shown(workRow(canvasElement, 'GH-208'))).toMatch(
      /Review · On holdRound 3 after two correctionsIn phase 2 h 6 minIssue cost/
    )
  },
}

/** The lead has a problem with one issue; the rest is unchanged. */
export const Problem: Story = {
  args: { overview: problem },
  play: async ({ canvasElement }) => {
    await expect(shown(workRow(canvasElement, 'ACME-144'))).toMatch(/Problem: CI fix stopped/)
  },
}

/** Golden state 4: two prerequisites missing, each with its fix and where. */
export const PrerequisitesMissing: Story = {
  args: { overview: missing },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(state(canvasElement)).toHaveTextContent('Partly on hold')
    await expect(
      canvas.getByRole('link', { name: 'Change the Slack tokens in Settings' })
    ).toHaveAttribute('href', '/settings/communication')
    await expect(
      canvas.getByRole('link', { name: 'Change the Linear key in Settings' })
    ).toHaveAttribute('href', '/settings/connections')
  },
}

/** The dashboard lost contact: the last data stays, and the title says so. */
export const LostContact: Story = {
  args: { lostAt: new Date('2026-11-21T14:18:00Z') },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(state(canvasElement)).toHaveTextContent(
      'The dashboard lost contact with the factory'
    )
    await expect(
      canvas.getByText(`Last contact ${clock('2026-11-21T14:18:00Z')}.`, { exact: false })
    ).toBeVisible()
    await expect(canvas.getByRole('region', { name: 'Sprint work' })).toBeVisible()
  },
}

/** Between sprints: the lead proposes from the open issues it names, and the last sprint's end. */
export const Proposing: Story = {
  args: {
    overview: {
      ...working,
      sprint: null,
      decisions: [],
      issues: [],
      status: { ...working.status, state: 'proposing' },
    },
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByRole('heading', { level: 1 })).toHaveTextContent(
      'Proposing the next sprint'
    )
    await expect(
      canvas.getByText(/the goal and the 9 open issues on Linear\. The proposal will reach you/)
    ).toBeVisible()
    await expect(
      canvas.getByText(/^No sprint running\. The last sprint ended Nov 2\d, \d{2}:\d{2}\.$/)
    ).toBeVisible()
  },
}

/** GitHub out of reach: since when, what waits on it, and where its own status is. */
export const Unreachable: Story = {
  args: {
    overview: {
      ...working,
      status: {
        ...working.status,
        state: 'unreachable',
        unreachable: { service: 'github', since: '2026-11-21T14:02:00Z', why: 'server-error' },
      },
    },
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(state(canvasElement)).toHaveTextContent("Can't reach GitHub")
    await expect(
      canvas.getByText(/every call to GitHub fails \(errors on its side\)/)
    ).toHaveTextContent(/Steps that need GitHub \(pushing, CI, merging\) wait/)
    await expect(canvas.getByRole('link', { name: /githubstatus\.com/ })).toHaveAttribute(
      'href',
      'https://www.githubstatus.com'
    )
  },
}

/** No open issue serves the goal: the lead's message in Slack is a link away. */
export const WaitingForIssues: Story = {
  args: {
    overview: {
      ...working,
      sprint: null,
      decisions: [],
      issues: [],
      status: { ...working.status, state: 'waiting-for-issues' },
      toldWaiting: {
        at: '2026-11-21T15:44:00Z',
        link: 'https://acme.slack.test/archives/C01/p9',
      },
    },
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(
      canvas.getByRole('link', { name: /the lead told you in Slack what is missing/ })
    ).toHaveAttribute('href', 'https://acme.slack.test/archives/C01/p9')
    await expect(canvas.getByText(/None of the 9 open issues on Linear/)).toBeVisible()
  },
}

/** The lead found nothing to propose because no issue is open at all. */
export const WaitingWithNoOpenIssue: Story = {
  args: {
    overview: {
      ...working,
      sprint: null,
      decisions: [],
      issues: [],
      openIssues: 0,
      status: { ...working.status, state: 'waiting-for-issues' },
      toldWaiting: null,
    },
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(
      canvas.getByText(/^No issue is open on Linear; the lead told you in Slack what is missing\.$/)
    ).toBeVisible()
  },
}

const ended = working.issues.filter((i) => i.now.section === 'done')
const applying = {
  ...working,
  sprint: working.sprint && { ...working.sprint, done: ended.length, total: ended.length },
  decisions: [],
  issues: ended,
  status: { ...working.status, state: 'applying-agreements' as const },
  agreements: 'https://github.com/acme/storefront/pull/212',
}

/** A sprint over two days: an issue that ended on an earlier day shows its date with the time. */
export const DoneOnAnEarlierDay: Story = {
  args: {
    overview: {
      ...working,
      sprint: working.sprint && { ...working.sprint, startedAt: '2026-11-20T09:05:00Z' },
      issues: working.issues.map((i) =>
        i.now.section === 'done' && i.key === 'ACME-146'
          ? { ...i, now: { ...i.now, endedAt: '2026-11-20T12:00:00Z' } }
          : i
      ),
    },
  },
  play: async ({ canvasElement }) => {
    await expect(shown(workRow(canvasElement, 'ACME-146'))).toMatch(
      /Closed: already doneNov 2[01], \d{2}:\d{2}/
    )
  },
}

/** Every issue ended; the factory merges the working agreements once GitHub allows it. */
export const MergingTheAgreements: Story = {
  args: { overview: applying },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(state(canvasElement)).toHaveTextContent('Merging the working agreements')
    await expect(canvas.getByRole('link', { name: /See the pull request/ })).toHaveAttribute(
      'href',
      'https://github.com/acme/storefront/pull/212'
    )
  },
}

/** No pull request to show, as when they are kept only on this machine: nothing names a merge. */
export const ApplyingTheAgreements: Story = {
  args: { overview: { ...applying, agreements: null } },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(state(canvasElement)).toHaveTextContent('Applying the working agreements')
    await expect(
      canvas.getByText(
        'The next sprint is proposed once they are in place. Nothing is needed from you.'
      )
    ).toBeVisible()
    await expect(canvas.queryByRole('link', { name: /See the pull request/ })).toBeNull()
  },
}

/** `merge.by = owner`: the working agreements wait for the owner to merge them. */
export const AgreementsWithTheOwner: Story = {
  args: {
    overview: {
      ...applying,
      decisions: [
        request('merge-on-github', 'Working agreements and knowledge', {
          link: 'https://github.com/acme/storefront/pull/212',
          delivered: true,
        }),
      ],
    },
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(state(canvasElement)).toHaveTextContent('Waiting for you')
    await expect(canvas.getByRole('link', { name: /Merge #212 on GitHub/ })).toHaveAttribute(
      'href',
      'https://github.com/acme/storefront/pull/212'
    )
  },
}

/** The factory merges, but GitHub requires the owner's approving review first. */
export const AgreementsAwaitingApproval: Story = {
  args: {
    overview: {
      ...applying,
      decisions: [
        request('approve-on-github', 'Working agreements and knowledge', {
          link: 'https://github.com/acme/storefront/pull/212',
          delivered: true,
        }),
      ],
    },
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(
      canvas.getByText(/^Approve the working agreements and knowledge on GitHub\./)
    ).toBeVisible()
    await expect(canvas.getByRole('link', { name: /Approve #212 on GitHub/ })).toHaveAttribute(
      'href',
      'https://github.com/acme/storefront/pull/212'
    )
  },
}

/** The lead writes the sprint's purpose in Markdown; its inline code reads as code. */
export const PurposeWithInlineCode: Story = {
  args: {
    overview: {
      ...working,
      sprint: working.sprint && {
        ...working.sprint,
        purpose: 'Every built-in profile can be chosen through the `profile` input',
      },
    },
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    const code = canvas.getByText('profile', { selector: 'code' })
    await expect(code).toBeVisible()
    await expect(canvas.queryByText(/`profile`/)).toBeNull()
  },
}

/** A pull request GitHub still blocks for a rule the factory cannot read waits in Merge. */
export const BlockedByGitHub: Story = {
  args: {
    overview: {
      ...working,
      issues: working.issues.map((i) =>
        i.key === 'ACME-144' ? { ...i, now: { ...i.now, activity: 'blocked-on-git-hub' } } : i
      ),
    },
  },
  play: async ({ canvasElement }) => {
    await expect(shown(workRow(canvasElement, 'ACME-144'))).toMatch(/MergeBlocked by GitHub/)
  },
}

const sessionOnly = { ...working, ways: ['session' as const] }
const between = { sprint: null, decisions: [], issues: [] }

/** Golden state 22: proposing, with only the session chosen. */
export const ProposingWithTheSessionOnly: Story = {
  args: {
    overview: { ...sessionOnly, ...between, status: { ...working.status, state: 'proposing' } },
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(
      canvas.getByText(/The proposal will reach you in your coding agent session\.$/)
    ).toBeVisible()
    await expect(canvas.queryByText(/Slack/)).toBeNull()
  },
}

/** Golden state 22: the proposal waits, with only the session chosen. */
export const ProposalWaitsWithTheSessionOnly: Story = {
  args: {
    overview: {
      ...sessionOnly,
      ...between,
      status: { ...working.status, state: 'proposal-with-owner' },
    },
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByRole('heading', { level: 1 })).toHaveTextContent('Waiting for you')
    await expect(
      canvas.getByText('No sprint runs until you answer the proposal in your coding agent session.')
    ).toBeVisible()
  },
}

/** Golden state 22: waiting for an issue, with only the session chosen: no word of Slack. */
export const WaitingForIssuesWithTheSessionOnly: Story = {
  args: {
    overview: {
      ...sessionOnly,
      ...between,
      status: { ...working.status, state: 'waiting-for-issues' },
      toldWaiting: { at: '2026-11-21T15:44:00Z', link: 'https://acme.slack.test/archives/C01/p9' },
    },
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(
      canvas.getByText(/^None of the 9 open issues on Linear moves the product toward the goal\.$/)
    ).toBeVisible()
    await expect(canvas.queryByText(/Slack/)).toBeNull()
  },
}

/** Paused with only the session chosen: resuming is the session's, and nothing names Slack. */
export const PausedWithTheSessionOnly: Story = {
  args: { overview: { ...paused, ways: ['session'] } },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(
      canvas.getByText(/stopped with an error: .* Nothing new starts until you resume\.$/)
    ).toBeVisible()
    await expect(
      canvas.getByText('Resume it from your coding agent session once its cause is fixed.')
    ).toBeVisible()
    await expect(canvas.queryByText(/!resume/)).toBeNull()
  },
}

/** Paused with only Slack chosen: resuming is Slack's, and the session is not named. */
export const PausedWithSlackOnly: Story = {
  args: { overview: { ...paused, ways: ['slack'] } },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByText(/^Resume with/)).toHaveTextContent(
      `Resume with @${paused.mention} !resume in Slack once its cause is fixed.`
    )
    await expect(canvas.queryByText(/coding agent session/)).toBeNull()
  },
}

/**
 * Paused with Slack chosen in a direct message: the command needs no mention there, and names the
 * direct message with the bot.
 */
export const PausedInADirectMessage: Story = {
  args: { overview: { ...paused, ways: ['slack'], slackPlace: 'direct-message' } },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByText(/^Resume with/)).toHaveTextContent(
      `Resume with !resume in your direct message with ${paused.mention} once its cause is fixed.`
    )
    await expect(canvas.queryByText(new RegExp(`@${paused.mention}`))).toBeNull()
  },
}

/** Paused with both ways chosen: each way's resume line. */
export const PausedWithBoth: Story = {
  args: { overview: { ...paused, ways: ['slack', 'session'] } },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByText(/^Resume with/)).toHaveTextContent(
      `Resume with @${paused.mention} !resume in Slack once its cause is fixed.`
    )
    await expect(
      canvas.getByText('Resume it from your coding agent session once its cause is fixed.')
    ).toBeVisible()
  },
}

/** Paused by the owner's plain `!pause`: nothing to fix, so every resume line leaves it to them. */
export const PausedByTheOwner: Story = {
  args: {
    overview: {
      ...paused,
      ways: ['slack', 'session'],
      status: { ...paused.status, reason: 'paused by the owner' },
    },
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(
      canvas.getByText('Paused by the owner. Nothing new starts until you resume.')
    ).toBeVisible()
    await expect(canvas.getByText(/^Resume with/)).toHaveTextContent(
      `Resume with @${paused.mention} !resume in Slack when you're ready.`
    )
    await expect(
      canvas.getByText("Resume it from your coding agent session when you're ready.")
    ).toBeVisible()
    await expect(canvas.queryByText(/fixed/)).toBeNull()
  },
}
