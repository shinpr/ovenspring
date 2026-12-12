import type { Meta, StoryObj } from '@storybook/react-vite'
import { expect, fn, userEvent, within } from 'storybook/test'
import { RecordDownload } from './RecordDownload.tsx'

const meta = {
  component: RecordDownload,
  args: { name: 'GH-208', onDownload: fn(async (): Promise<void> => undefined) },
} satisfies Meta<typeof RecordDownload>

export default meta
type Story = StoryObj<typeof meta>

/** The download names the records it holds and asks for them in one action. */
export const Ready: Story = {
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await userEvent.click(canvas.getByRole('button', { name: 'Download GH-208 (.jsonl)' }))
    await expect(args.onDownload).toHaveBeenCalledOnce()
  },
}

/** While the file is prepared, the line beside it says so and it takes no second press. */
export const Preparing: Story = {
  args: { onDownload: fn(() => new Promise<void>(() => undefined)) },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    const download = canvas.getByRole('button', { name: 'Download GH-208 (.jsonl)' })
    await userEvent.click(download)
    await expect(canvas.getByRole('status')).toHaveTextContent('Preparing…')
    await expect(download).toBeDisabled()
  },
}

export const Failed: Story = {
  args: {
    onDownload: fn(async () => {
      throw new Error('500')
    }),
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await userEvent.click(canvas.getByRole('button', { name: 'Download GH-208 (.jsonl)' }))
    await expect(canvas.getByRole('status')).toHaveTextContent('The download failed. Try again.')
  },
}
