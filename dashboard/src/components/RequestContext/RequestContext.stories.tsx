import type { Meta, StoryObj } from '@storybook/react-vite'
import { expect, within } from 'storybook/test'
import { GH204_QUESTION, PULL_57, QUESTION_MESSAGE, READY_MESSAGE } from '../../fixtures/journey.ts'
import { request } from '../../fixtures/overview.ts'
import { RequestContext } from './RequestContext.tsx'

const meta = {
  component: RequestContext,
  args: { request: GH204_QUESTION, ways: ['slack'], previewEnabled: false },
} satisfies Meta<typeof RequestContext>

export default meta
type Story = StoryObj<typeof meta>

/** What a sighted owner reads: the new-tab notes for screen readers left out. */
function shown(canvasElement: HTMLElement): string {
  return (canvasElement.textContent ?? '').replace(
    / (in Slack |on GitHub )?\(opens in a new tab\)/g,
    ''
  )
}

/** A question: its own words, the step it holds, the issues waiting on it, and its message. */
export const Question: Story = {
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(shown(canvasElement)).toBe(
      'Should the reminder go to the billing contact or to the account owner? Design waits. Also waiting: GH-206 directly, GH-207 through them.Answer in Slack ↗'
    )
    await expect(canvas.getByRole('link', { name: 'GH-206' })).toHaveAttribute(
      'href',
      '/issues/GH-206?sprint=20261212-0800'
    )
    await expect(canvas.getByRole('link', { name: /Answer in Slack/ })).toHaveAttribute(
      'href',
      QUESTION_MESSAGE
    )
  },
}

/** Both ways chosen, the message linked: answer in Slack, or in the session. */
export const BothWays: Story = {
  args: { ways: ['slack', 'session'] },
  play: async ({ canvasElement }) => {
    await expect(shown(canvasElement)).toMatch(/Answer in Slack ↗or in your coding agent session$/)
  },
}

/** Slack only, delivered without a link: answered in Slack, with nothing to open. */
export const DeliveredWithoutALink: Story = {
  args: { request: { ...GH204_QUESTION, link: null } },
  play: async ({ canvasElement }) => {
    await expect(shown(canvasElement)).toMatch(/through them\.Answer in Slack$/)
    await expect(within(canvasElement).queryByRole('link', { name: /Answer/ })).toBeNull()
  },
}

/** Slack only, not delivered yet: the request says so instead of inventing a link. */
export const NotInSlackYet: Story = {
  args: { request: { ...GH204_QUESTION, link: null, delivered: false } },
  play: async ({ canvasElement }) => {
    await expect(shown(canvasElement)).toMatch(/through them\.Not in Slack yet$/)
  },
}

/** Only the session chosen: answered there, with the message asked in Slack before still linked. */
export const SessionOnly: Story = {
  args: { ways: ['session'] },
  play: async ({ canvasElement }) => {
    await expect(shown(canvasElement)).toMatch(
      /through them\.Answer in your coding agent sessionSlack message ↗$/
    )
    await expect(within(canvasElement).queryByText(/Answer in Slack/)).toBeNull()
  },
}

/** The ways are unknown: no way is named, and the recorded message keeps its link. */
export const WaysUnknown: Story = {
  args: { ways: null },
  play: async ({ canvasElement }) => {
    await expect(shown(canvasElement)).toMatch(/through them\.Slack message ↗$/)
  },
}

const merge = request('merge-on-github', 'Invoices keep the default rate', {
  issue: 'GH-208',
  sprint: '20261212-0800',
  link: PULL_57,
  delivered: true,
  readyMessage: READY_MESSAGE,
})

/** The owner merges: the pull request on GitHub, and the ready message where a preview starts. */
export const MergeWithAPreview: Story = {
  args: { request: merge, previewEnabled: true },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByRole('link', { name: /Merge #57 on GitHub/ })).toHaveAttribute(
      'href',
      PULL_57
    )
    await expect(canvas.getByRole('link', { name: /Preview from Slack/ })).toHaveAttribute(
      'href',
      READY_MESSAGE
    )
  },
}

/** Without a start command, the ready message is only the message. */
export const MergeWithoutAPreview: Story = {
  args: { request: merge },
  play: async ({ canvasElement }) => {
    await expect(
      within(canvasElement).getByRole('link', { name: /Ready message in Slack/ })
    ).toBeVisible()
  },
}

/** A sprint proposal names the proposed issues, with a title where one is known. */
export const SprintProposal: Story = {
  args: {
    named: true,
    request: request('approve-sprint-proposal', 'Next sprint: payment links', {
      proposed: [
        { key: 'GH-210', title: 'Pay an invoice from its email' },
        { key: 'GH-211', title: null },
      ],
    }),
  },
  play: async ({ canvasElement }) => {
    await expect(
      within(canvasElement).getByText(/^Approval starts this sprint:/)
    ).toHaveTextContent(
      'Approval starts this sprint: GH-210 Pay an invoice from its email, GH-211.'
    )
  },
}

/** The review: closing the sprint and the next proposal wait, with the evidence a link away. */
export const SprintReview: Story = {
  args: {
    named: true,
    request: request('close-sprint', 'Sprint review', { sprint: '20261212-0800' }),
  },
  globals: { theme: 'dark' },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByText(/^Closing this sprint and proposing the next one/)).toBeVisible()
    await expect(canvas.getByRole('link', { name: 'Key results and evidence' })).toHaveAttribute(
      'href',
      '/sprints#sprint-20261212-0800'
    )
  },
}
