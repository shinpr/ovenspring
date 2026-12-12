import type { Meta, StoryObj } from '@storybook/react-vite'
import { expect, fn, userEvent, within } from 'storybook/test'
import { CancelPanel } from './CancelPanel.tsx'

const meta = {
  component: CancelPanel,
  args: { issueKey: 'GH-208', tracker: 'Linear', onCancel: fn(async () => undefined) },
} satisfies Meta<typeof CancelPanel>

export default meta
type Story = StoryObj<typeof meta>

/** The owner opens it, says why and cancels; the reason goes with the request, the button takes
 * no second press, and closing and opening it again keeps it sent. */
export const Canceled: Story = {
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    const opener = canvas.getByText('Cancel this issue…')
    await userEvent.click(opener)
    await expect(canvas.getByText(/Linear records the cancellation/)).toBeVisible()
    await userEvent.type(canvas.getByLabelText(/Reason for Linear/), 'Billing takes this over.')
    const cancel = canvas.getByRole('button', { name: 'Cancel GH-208' })
    await userEvent.click(cancel)
    await expect(args.onCancel).toHaveBeenCalledWith('Billing takes this over.')
    await expect(canvas.getByRole('status')).toHaveTextContent(
      'Canceled. The work stops within seconds.'
    )
    await userEvent.click(opener)
    await userEvent.click(opener)
    await expect(canvas.getByRole('button', { name: 'Cancel GH-208' })).toBeDisabled()
  },
}

/** A refused or lost request says so and can be tried again. */
export const Failed: Story = {
  args: { onCancel: fn(async () => Promise.reject(new Error('409'))) },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await userEvent.click(canvas.getByText('Cancel this issue…'))
    await userEvent.click(canvas.getByRole('button', { name: 'Cancel GH-208' }))
    await expect(canvas.getByRole('alert')).toHaveTextContent('Canceling failed. Try again.')
    await expect(canvas.getByRole('button', { name: 'Cancel GH-208' })).toBeEnabled()
  },
}
