import type { Meta, StoryObj } from '@storybook/react-vite'
import { expect, within } from 'storybook/test'
import {
  EARLIER_RECORD,
  EARLIER_SPRINT,
  JOURNEY_RECORD,
  JOURNEY_SPRINT,
} from '../../fixtures/journey.ts'
import { SprintsView } from './SprintsView.tsx'

const meta = {
  component: SprintsView,
  args: {
    sprints: [JOURNEY_RECORD, EARLIER_RECORD],
    current: { id: JOURNEY_SPRINT, state: 'working' },
  },
} satisfies Meta<typeof SprintsView>

export default meta
type Story = StoryObj<typeof meta>

/**
 * Records' sprints: the current one first, then those that ended, each leading to its record; only
 * a reviewed sprint counts the key results it met.
 */
export const CurrentAndEnded: Story = {
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByRole('link', { name: 'Sprints' })).toHaveAttribute(
      'aria-current',
      'page'
    )
    const [current, earlier] = canvas.getAllByRole('listitem')
    await expect(current).toHaveTextContent(/Running.*Cost \$5\.48 \+ pending \+ unreported/)
    await expect(current).not.toHaveTextContent('key results met')
    await expect(earlier).toHaveTextContent(/Reviewed.*1 of 2 key results met/)
    await expect(canvas.getByRole('link', { name: EARLIER_RECORD.purpose })).toHaveAttribute(
      'href',
      `/sprints#sprint-${EARLIER_SPRINT}`
    )
  },
}

export const NoSprint: Story = {
  args: { sprints: [], current: null },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByText(/^No sprint is recorded yet\./)).toBeVisible()
    await expect(canvas.getByRole('link', { name: 'Events and runs' })).toHaveAttribute(
      'href',
      '/events'
    )
  },
}
