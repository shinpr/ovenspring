import type { Meta, StoryObj } from '@storybook/react-vite'
import { expect, fn, userEvent, waitFor, within } from 'storybook/test'
import { ApiError } from '../../api/client.ts'
import {
  checking,
  failed,
  nothing,
  reading,
  started,
  stopped,
  unknown,
} from '../../fixtures/setup.ts'
import { RunView } from './RunView.tsx'
import { SetupFrame } from './SetupFrame.tsx'

const meta = {
  component: RunView,
  decorators: [
    (Story) => (
      <SetupFrame repository="storefront" step={2}>
        <Story />
      </SetupFrame>
    ),
  ],
  args: {
    run: started,
    ways: ['slack'],
    slackPlace: 'channel',
    onSave: fn(async () => undefined),
  },
} satisfies Meta<typeof RunView>

export default meta
type Story = StoryObj<typeof meta>

/** While the lead reads: where it is and what it has said, with nothing to press. */
export const Reading: Story = {
  args: { run: reading },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByText('The lead is reading the repository')).toBeVisible()
    await expect(canvas.getByText(/The dev script starts Next.js/)).toBeVisible()
    await expect(canvas.queryByRole('button')).toBeNull()
  },
}

/** The factory starts the lead's commands once. */
export const Checking: Story = {
  args: { run: checking },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByText('Starting it once to check')).toBeVisible()
    await expect(canvas.getByText('pnpm dev --port $PORT')).toBeVisible()
  },
}

/** Golden state 8 (Run part): the product started; Continue keeps the commands as they are. */
export const Started: Story = {
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await expect(
      canvas.getByText('Started on port 4101 and answered after 1 min 12 s.')
    ).toBeVisible()
    await userEvent.click(canvas.getByRole('button', { name: 'Continue' }))
    await expect(args.onSave).toHaveBeenCalledWith({
      runs: 'commands',
      setup: 'pnpm install --frozen-lockfile',
      start: 'pnpm dev --port $PORT',
      ready: 'http://localhost:$PORT/health',
      port_count: 2,
    })
  },
}

/** Only the port count changed: the started commands are saved without announcing a start. */
export const PortCountAlone: Story = {
  args: { onSave: fn(() => new Promise<undefined>(() => undefined)) },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    const ports = canvas.getByRole('textbox', { name: 'Ports per issue' })
    await userEvent.clear(ports)
    await userEvent.type(ports, '3')
    await userEvent.click(canvas.getByRole('button', { name: 'Continue' }))
    await expect(args.onSave).toHaveBeenCalledWith(expect.objectContaining({ port_count: 3 }))
    await expect(await canvas.findByRole('button', { name: 'Saving…' })).toBeDisabled()
    await expect(canvas.queryByText('Starting it once to check')).toBeNull()
    await expect(canvas.getByText(/^Started on port 4101/)).toBeVisible()
  },
}

/** Commands edited back to the ones that started need no start, so none is announced. */
export const EditUndone: Story = {
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    const start = canvas.getByRole('textbox', { name: 'Start' })
    await userEvent.type(start, 'x')
    await expect(canvas.getByText(/^Changed\. The factory starts it once/)).toBeVisible()
    await userEvent.type(start, '{Backspace} ')
    await expect(canvas.queryByText(/^Changed\./)).toBeNull()
    await expect(canvas.getByText(/^Started on port 4101/)).toBeVisible()
  },
}

/** A port count the server refuses is said at its field, which keeps what was entered. */
export const PortCountRefused: Story = {
  args: {
    onSave: fn(async () => {
      throw new ApiError(400, { 'app.port_count': 'Enter a whole number from 1 to 12768.' })
    }),
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    const ports = canvas.getByRole('textbox', { name: 'Ports per issue' })
    await userEvent.clear(ports)
    await userEvent.type(ports, '12769')
    await userEvent.click(canvas.getByRole('button', { name: 'Continue' }))
    await waitFor(() =>
      expect(ports).toHaveAccessibleDescription(/Enter a whole number from 1 to 12768\./)
    )
    await expect(ports).toHaveValue('12769')
    await expect(canvas.queryByRole('alert')).toBeNull()
  },
}

/** A failed start shows what it printed; changed commands that fail again show the new output. */
export const DidNotStart: Story = {
  args: {
    run: failed,
    onSave: fn(async () => {
      throw new ApiError(400, {
        check: '`app.setup` failed (exit status: 1); its output ends with:\nnot found',
      })
    }),
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByText(/ECONNREFUSED 127.0.0.1:5432/)).toBeVisible()
    const start = canvas.getByRole('textbox', { name: 'Start' })
    await userEvent.clear(start)
    await userEvent.type(start, 'pnpm start --port $PORT')
    await expect(canvas.getByText(/Changed. The factory starts it once/)).toBeVisible()
    await userEvent.click(canvas.getByRole('button', { name: 'Continue' }))
    await expect(await canvas.findByText(/`app.setup` failed/)).toBeVisible()
  },
}

/**
 * Nothing to run: the lead's reading, and what it means. The port count found for the tests is
 * suggested, refused at its field when it is no count, and kept while the choice changes.
 */
export const NothingToRun: Story = {
  args: { run: nothing },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByRole('radio', { name: /There is nothing to run/ })).toBeChecked()
    await expect(canvas.getByText(/describes the package as a library/)).toBeVisible()
    const ports = canvas.getByRole('textbox', { name: 'Ports per issue' })
    await expect(ports).toHaveValue('2')
    for (const entered of [' ', '0', '1.5']) {
      await userEvent.clear(ports)
      await userEvent.type(ports, entered)
      await expect(ports).not.toHaveAttribute('aria-invalid')
      await userEvent.click(canvas.getByRole('button', { name: 'Continue' }))
      await expect(ports).toHaveAccessibleDescription(/Enter a whole number, 1 or more\./)
    }
    await expect(args.onSave).not.toHaveBeenCalled()
    await userEvent.clear(ports)
    await userEvent.type(ports, '3')
    await userEvent.click(canvas.getByRole('radio', { name: /It runs with these commands/ }))
    await userEvent.click(canvas.getByRole('radio', { name: /There is nothing to run/ }))
    await expect(ports).toHaveValue('3')
    await userEvent.click(canvas.getByRole('button', { name: 'Continue' }))
    await expect(args.onSave).toHaveBeenCalledWith({ runs: 'nothing', port_count: 3 })
  },
}

/** A save the factory did not answer says so whichever choice was made, not "did not start". */
export const SaveFailed: Story = {
  args: {
    run: nothing,
    onSave: fn(async () => {
      throw new Error('network')
    }),
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await userEvent.click(canvas.getByRole('button', { name: 'Continue' }))
    await expect(await canvas.findByRole('alert')).toHaveTextContent(
      'It could not be saved: the factory did not answer. Try again.'
    )
    await expect(canvas.queryByText('Did not start.')).toBeNull()
  },
}

/** The lead could not tell: the owner enters the commands, and Start is needed. */
export const Unknown: Story = {
  args: { run: unknown },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByText('The lead could not tell how it starts.')).toBeVisible()
    await expect(canvas.getByRole('textbox', { name: 'Ports per issue' })).toHaveValue('1')
    await userEvent.click(canvas.getByRole('button', { name: 'Continue' }))
    await expect(canvas.getByRole('textbox', { name: 'Start' })).toHaveAccessibleDescription(
      /Enter the command that starts the product/
    )
    await expect(args.onSave).not.toHaveBeenCalled()
  },
}

/** The lead's agent could not run: its own error, and how the factory goes on. */
export const AgentStopped: Story = {
  args: { run: stopped },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByText("The lead's agent stopped with an error.")).toBeVisible()
    await expect(canvas.getByText(/401 Unauthorized/)).toBeVisible()
  },
}

/** The lead's agent could not run, with Slack chosen: resuming is in Slack. */
export const AgentStoppedWithSlack: Story = {
  args: { run: stopped },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByText(/resume with/)).toHaveTextContent(
      `The factory is paused. When it can run, resume with @${stopped.mention} !resume in Slack, and the lead reads the repository again.`
    )
  },
}

/** The lead's agent could not run, with only the session chosen: resuming is in the session. */
export const AgentStoppedWithTheSessionOnly: Story = {
  args: { run: stopped, ways: ['session'] },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByText(/When it can run/)).toHaveTextContent(
      'The factory is paused. When it can run, resume from your coding agent session, and the lead reads the repository again.'
    )
    await expect(canvas.queryByText(/!resume|Slack/)).toBeNull()
  },
}

/** The lead's agent could not run, with both ways chosen: either way resumes it. */
export const AgentStoppedWithBoth: Story = {
  args: { run: stopped, ways: ['slack', 'session'] },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByText(/When it can run/)).toHaveTextContent(
      `The factory is paused. When it can run, resume with @${stopped.mention} !resume in Slack or from your coding agent session, and the lead reads the repository again.`
    )
  },
}

/**
 * The lead's agent could not run, with Slack chosen in a direct message: the command needs no
 * mention there, and names the direct message with the bot.
 */
export const AgentStoppedInADirectMessage: Story = {
  args: { run: stopped, slackPlace: 'direct-message' },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByText(/When it can run/)).toHaveTextContent(
      `The factory is paused. When it can run, resume with !resume in your direct message with ${stopped.mention}, and the lead reads the repository again.`
    )
  },
}
