import type { Meta, StoryObj } from '@storybook/react-vite'
import { expect, fn, userEvent, within } from 'storybook/test'
import { runs } from '../../fixtures/issue.ts'
import {
  catchUp,
  EARLIER_RECORD,
  EARLIER_SPRINT,
  JOURNEY_AT_REVIEW,
  JOURNEY_KEY_RESULTS,
  JOURNEY_NOW,
  JOURNEY_RECORD,
  journeyAtReview,
} from '../../fixtures/journey.ts'
import { SprintRecord } from './SprintRecord.tsx'

const meta = {
  component: SprintRecord,
  args: {
    sprint: JOURNEY_RECORD,
    live: catchUp,
    runs,
    now: JOURNEY_NOW,
    onDownload: fn(async () => undefined),
  },
} satisfies Meta<typeof SprintRecord>

export default meta
type Story = StoryObj<typeof meta>

/** While the sprint runs: its key results as written, numbered, and its work as on Now. */
export const Running: Story = {
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    const results = within(canvas.getByRole('region', { name: 'Key results' })).getAllByRole(
      'listitem'
    )
    await expect(results.map((r) => r.textContent)).toEqual(
      JOURNEY_KEY_RESULTS.map((text, i) => `${i + 1}.${text}`)
    )
    await expect(canvas.queryByText(/^(Met|Not met|Not judged)$/)).toBeNull()
    await expect(canvas.getByRole('region', { name: 'Sprint work' })).toBeVisible()
    await userEvent.click(canvas.getByText('Cost by role'))
    await expect(canvas.getByText(/^Costs are at API prices/)).toBeVisible()
  },
}

/** With the owner for review: judgments with their evidence one step away, an unjudged target apart. */
export const AtReview: Story = {
  args: { sprint: JOURNEY_AT_REVIEW, live: journeyAtReview },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByText(/^Review waiting for you · Begun Dec 12 · /)).toBeVisible()
    await expect(canvas.getByText('Met')).toBeVisible()
    await expect(canvas.getByText('Not met')).toBeVisible()
    await expect(canvas.getByText('Not judged')).toBeVisible()
    await userEvent.click(canvas.getAllByText('Evidence')[0] ?? canvasElement)
    await expect(
      canvas.getByText(
        'In the GH-208 tests a customer without a rate was billed at the default rate.'
      )
    ).toBeVisible()
    await userEvent.click(canvas.getByText('Working agreements'))
    await expect(canvas.getByText('Proposed, not yet applied: common.md.')).toBeVisible()
  },
}

/** An ended sprint: its days, cost with what was unreported, its issues' endings and its changes. */
export const Ended: Story = {
  args: { sprint: EARLIER_RECORD, live: null },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(
      canvas.getByText('Reviewed · Dec 1 – Dec 8 · Cost $22.10 + unreported')
    ).toBeVisible()
    await userEvent.click(canvas.getByText('Issues and endings'))
    await expect(canvas.getByRole('link', { name: /^GH-208/ })).toHaveAttribute(
      'href',
      `/issues/GH-208?sprint=${EARLIER_SPRINT}`
    )
    await expect(canvas.getByText('1 merged')).toBeVisible()
    await userEvent.click(canvas.getByText('Working agreements'))
    await expect(canvas.getByText('Changed: executor.md.')).toBeVisible()
  },
}
