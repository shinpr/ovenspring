import type { Meta, StoryObj } from '@storybook/react-vite'
import { expect, within } from 'storybook/test'
import { inReview, running } from '../../fixtures/issue.ts'
import { NOW } from '../../fixtures/overview.ts'
import { settings } from '../../fixtures/settings.ts'
import { RunPanel } from './RunPanel.tsx'

const meta = {
  component: RunPanel,
  args: { run: running, now: NOW, logUrl: '/api/v1/launches/x/log', settings },
} satisfies Meta<typeof RunPanel>

export default meta
type Story = StoryObj<typeof meta>

/** Golden state 4: a running run, everything its agent has said so far, and its role now. */
export const Running: Story = {
  play: async ({ canvasElement }) => {
    const page = within(canvasElement)
    await expect(page.getByRole('link', { name: `ACME-141 ${inReview.title}` })).toHaveAttribute(
      'href',
      '/issues/ACME-141?sprint=20261121-0905'
    )
    await expect(page.getByRole('heading', { level: 1 })).toHaveTextContent(
      'Executor is judging the 4 findings'
    )
    await expect(page.getByText('Running', { exact: true })).toBeVisible()
    const session = within(page.getByRole('region', { name: 'Session' }))
    await expect(session.getAllByRole('listitem').map((m) => m.textContent)).toEqual(
      running.messages
    )
    await expect(session.getByRole('link', { name: /Full log/ })).toHaveAttribute(
      'target',
      '_blank'
    )
    const thisRun = within(page.getByRole('region', { name: 'Executor · This run' }))
    await expect(thisRun.getByText('claude-opus-5-5')).toBeVisible()
    await expect(thisRun.getByText(/3 min, running · Cost pending$/)).toBeVisible()
    const futureRuns = page.getByRole('region', { name: 'Executor · Future runs' })
    await expect(futureRuns).toHaveTextContent(
      "Same CLI. Effort is now Claude Code's default. Model is left to Claude Code's default, which may not be claude-opus-5-5."
    )
    const future = within(futureRuns)
    await expect(future.getByRole('link', { name: 'Edit executor settings' })).toHaveAttribute(
      'href',
      `/settings/agents?role=executor&run=${encodeURIComponent(running.id)}`
    )
  },
}

/** An ended run keeps every message it said; a role now on another CLI names each saved value. */
export const EndedOnCodex: Story = {
  args: {
    run: {
      ...running,
      cli: 'codex',
      model: 'gpt-5.5',
      endedAt: '2026-11-21T14:19:00Z',
      result: 'failed',
      failure: 'fatal: the model is overloaded',
    },
  },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement)
    await expect(page.getByText('Failed', { exact: true })).toBeVisible()
    await expect(page.getByText('Why: fatal: the model is overloaded')).toBeVisible()
    await expect(page.getAllByText(/checking whether the SQL|Reading the 4 findings/)).toHaveLength(
      2
    )
    await expect(page.getByText(/2 min · Cost not reported$/)).toBeVisible()
    await expect(page.getByRole('region', { name: 'Executor · Future runs' })).toHaveTextContent(
      "CLI is now Claude Code. Model is now Claude Code's default. Effort is now Claude Code's default."
    )
    await expect(page.queryByText(/^Same /)).toBeNull()
  },
}

/** The settings could not be read: the run's own facts stay, and so does the way to its role. */
export const ComparisonUnavailable: Story = {
  args: { settings: null },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement)
    await expect(
      page.getByText(
        'The comparison with the current settings is unavailable: they could not be read.'
      )
    ).toBeVisible()
    await expect(page.getAllByRole('listitem')).toHaveLength(2)
    await expect(page.getByText('claude-opus-5-5')).toBeVisible()
    await expect(page.getByRole('link', { name: 'Edit executor settings' })).toBeVisible()
  },
}

export const Reading: Story = {
  args: { run: undefined },
  play: async ({ canvasElement }) => {
    await expect(within(canvasElement).getByText('Reading the run…')).toBeVisible()
  },
}

export const NotRecorded: Story = {
  args: { run: null },
  play: async ({ canvasElement }) => {
    await expect(within(canvasElement).getByRole('alert')).toHaveTextContent(
      'No run is recorded at this address.'
    )
  },
}

/** An agent writes Markdown: it reads as formatted text, and any HTML in it stays text. */
export const SaidInMarkdown: Story = {
  args: {
    run: {
      ...running,
      endedAt: '2026-11-21T14:19:00Z',
      result: 'done',
      messages: [
        'I accepted your PR comment.\n\n**Why it goes ahead:** it is your own request.\n\n- The decimal places are fixed.\n- A share above zero never reads `0`.\n\n<img src=x onerror=alert(1)>',
      ],
    },
  },
  play: async ({ canvasElement }) => {
    const session = within(within(canvasElement).getByRole('region', { name: 'Session' }))
    await expect(session.getByText('Why it goes ahead:', { selector: 'strong' })).toBeVisible()
    await expect(session.getAllByRole('listitem').length).toBeGreaterThanOrEqual(2)
    await expect(session.getByText('0', { selector: 'code' })).toBeVisible()
    await expect(session.queryByRole('img')).toBeNull()
    await expect(session.queryByText(/\*\*Why/)).toBeNull()
  },
}
