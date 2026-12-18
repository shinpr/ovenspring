import type { Meta, StoryObj } from '@storybook/react-vite'
import { expect, fn, mocked, spyOn, userEvent, waitFor, within } from 'storybook/test'
import { ApiError } from '../../api/client.ts'
import type { SetupCheck } from '../../api/types.gen.ts'
import { ConnectView } from './ConnectView.tsx'
import { SetupFrame } from './SetupFrame.tsx'

/** Checks that pass, as the server answers for each block. */
const passing = (block: SetupCheck): string =>
  ({
    github: 'Using the token of your signed-in gh, as kai.',
    tracker: 'This repository, 9 open issues.',
    slack: 'Connected to #acme-factory as Oven Spring.',
  })[block.section]

/** Each place's manifest, told apart by what they ask for. */
const MANIFESTS = {
  channel: '{\n  "display_information": { "name": "Oven Spring" },\n  "for": "a channel"\n}',
  directMessage:
    '{\n  "display_information": { "name": "Oven Spring" },\n  "for": "a direct message"\n}',
}

const DM_CONNECTED = 'Connected as Oven Spring. It talks with Mia Lindqvist in a direct message.'
const DM_UNREACHABLE =
  'The app cannot message you directly. Paste the manifest for a direct message into the app and reinstall it.'
const CHANNEL_SCOPES =
  "This token still has the app's channel permissions. Slack keeps them until the app is removed: remove the app from your workspace, install it again and enter the new bot token."

/** Whether a story's first Slack check has started, for a story whose first check differs. */
const slackCheckStarted = { current: false }

const meta = {
  component: ConnectView,
  decorators: [
    (Story) => (
      <SetupFrame repository="storefront" step={1}>
        <Story />
      </SetupFrame>
    ),
  ],
  args: {
    manifests: MANIFESTS,
    origin: 'acme/storefront',
    onCheck: fn(async (block: SetupCheck) => passing(block)),
    onSave: fn(async () => undefined),
    version: '0.7.1',
  },
} satisfies Meta<typeof ConnectView>

export default meta
type Story = StoryObj<typeof meta>

type Canvas = ReturnType<typeof within>

async function fillSlack(canvas: Canvas): Promise<void> {
  await userEvent.click(canvas.getByRole('checkbox', { name: 'Slack' }))
  await userEvent.type(canvas.getByLabelText('Bot token'), 'xoxb-0001')
  await userEvent.type(canvas.getByLabelText('App-level token'), 'xapp-0001')
  await userEvent.type(canvas.getByRole('textbox', { name: 'Channel ID' }), 'C0123456789')
  await userEvent.type(canvas.getByRole('textbox', { name: 'Your Slack member ID' }), 'U0123456789')
}

/** Chooses Slack in a direct message and fills its three fields. */
async function fillDirectMessage(canvas: Canvas): Promise<void> {
  await userEvent.click(canvas.getByRole('checkbox', { name: 'Slack' }))
  await userEvent.click(canvas.getByRole('radio', { name: 'In a direct message with the app' }))
  await userEvent.type(canvas.getByLabelText('Bot token'), 'xoxb-0001')
  await userEvent.type(canvas.getByLabelText('App-level token'), 'xapp-0001')
  await userEvent.type(canvas.getByRole('textbox', { name: 'Your Slack member ID' }), 'U0123456789')
}

const WAYS_ERROR = 'Choose Slack, your coding agent session, or both.'

/**
 * Golden states 8 (Connect part) and 18: GitHub and GitHub Issues pass on their own; Continue with
 * no way chosen shows WaysChoice's error and lists the rest, with focus on the list. Checking Slack
 * replaces the ways entry by Slack's empty fields.
 */
export const FirstStart: Story = {
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByText(/^This folder's/)).toHaveTextContent(
      "This folder's origin: github.com/acme/storefront"
    )
    await expect(await canvas.findByText(/as kai/, {}, { timeout: 3000 })).toBeVisible()
    await expect(canvas.getByText('This repository, 9 open issues.')).toBeVisible()
    await expect(canvas.queryByLabelText('Bot token')).toBeNull()
    await userEvent.click(canvas.getByRole('button', { name: 'Continue' }))
    await expect(canvas.getByRole('alert')).toHaveFocus()
    const missing = within(canvas.getByRole('alert'))
    await expect(missing.getAllByRole('link').map((l) => l.textContent)).toEqual([
      'How you talk with the factory: choose Slack, your coding agent session, or both.',
      'Agents: choose the agent.',
    ])
    const ways = canvas.getByRole('group', { name: 'How you talk with the factory' })
    await expect(ways).toHaveAccessibleDescription(
      `Choose one or both. Your decisions reach you in each, and you can answer in either. ${WAYS_ERROR}`
    )
    await userEvent.click(missing.getByRole('link', { name: /^How you talk with the factory/ }))
    await expect(canvas.getByRole('checkbox', { name: 'Slack' })).toHaveFocus()
    await userEvent.keyboard(' ')
    await expect(canvas.getByRole('checkbox', { name: 'Slack' })).toHaveFocus()
    await expect(missing.queryByText(/^How you talk with the factory/)).toBeNull()
    await expect(missing.getByText('Slack: Enter the bot token.')).toBeVisible()
    await expect(canvas.getByLabelText('Bot token')).toHaveAccessibleDescription(
      expect.stringContaining('Enter the bot token.')
    )
    await userEvent.type(canvas.getByLabelText('Bot token'), 'xoxb-0001')
    await expect(missing.queryByText('Slack: Enter the bot token.')).toBeNull()
    await userEvent.click(canvas.getByRole('checkbox', { name: 'Slack' }))
    await expect(missing.queryByText(/^Slack:/)).toBeNull()
    await expect(args.onSave).not.toHaveBeenCalled()
  },
}

/**
 * Golden state 19: Slack and the session both chosen, Slack's fields filled and connected, and the
 * registration line linking the guide of the version that runs; both ways are saved.
 */
export const BothChosen: Story = {
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await fillSlack(canvas)
    await userEvent.tab()
    await userEvent.click(canvas.getByRole('checkbox', { name: 'Your coding agent session' }))
    await expect(await canvas.findByText(/Connected to #acme-factory/)).toBeVisible()
    await expect(
      canvas.getByText(/^Register Oven Spring’s MCP server and status line in your CLI\./)
    ).toHaveTextContent(
      'Register Oven Spring’s MCP server and status line in your CLI. See Answering from your coding agent session ↗ (opens in a new tab).'
    )
    await expect(
      canvas.getByRole('link', { name: /Answering from your coding agent session/ })
    ).toHaveAttribute(
      'href',
      'https://github.com/shinpr/ovenspring/blob/v0.7.1/docs/GUIDE.md#answering-from-your-coding-agent-session'
    )
    await userEvent.click(canvas.getByRole('radio', { name: 'Claude Code' }))
    await waitFor(() => expect(canvas.getByText(/as kai/)).toBeVisible())
    await userEvent.click(canvas.getByRole('button', { name: 'Continue' }))
    await waitFor(() =>
      expect(args.onSave).toHaveBeenCalledWith(
        expect.objectContaining({
          ways: ['slack', 'session'],
          slack: {
            botToken: 'xoxb-0001',
            appToken: 'xapp-0001',
            place: 'channel',
            channel: 'C0123456789',
            owner: 'U0123456789',
          },
        })
      )
    )
  },
}

/**
 * The session alone: nothing of Slack is asked for, checked or saved; while the running version is
 * unknown, the guide is named without a link.
 */
export const SessionOnly: Story = {
  args: { version: undefined },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await userEvent.click(canvas.getByRole('checkbox', { name: 'Your coding agent session' }))
    await expect(canvas.getByText(/^Register Oven Spring’s MCP server/)).toHaveTextContent(
      'Register Oven Spring’s MCP server and status line in your CLI. See Answering from your coding agent session.'
    )
    await expect(canvas.queryByRole('link', { name: /Answering from/ })).toBeNull()
    await expect(canvas.queryByLabelText('Bot token')).toBeNull()
    await userEvent.click(canvas.getByRole('radio', { name: 'Codex' }))
    await waitFor(() => expect(canvas.getByText(/as kai/)).toBeVisible())
    await userEvent.click(canvas.getByRole('button', { name: 'Continue' }))
    await waitFor(() =>
      expect(args.onSave).toHaveBeenCalledWith(
        expect.objectContaining({ ways: ['session'], slack: null })
      )
    )
    await expect(args.onCheck).not.toHaveBeenCalledWith(
      expect.objectContaining({ section: 'slack' })
    )
  },
}

/** A filled form is checked block by block and saved with the agent chosen; no agent is chosen beforehand. */
export const Filled: Story = {
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    for (const radio of canvas.getAllByRole('radio', {
      name: /Claude Code|Codex|OpenCode|Antigravity/,
    })) {
      await expect(radio).not.toBeChecked()
    }
    await fillSlack(canvas)
    await userEvent.tab()
    await expect(await canvas.findByText(/Connected to #acme-factory/)).toBeVisible()
    await userEvent.click(canvas.getByRole('radio', { name: 'Codex' }))
    await userEvent.click(canvas.getByRole('radio', { name: /^You/ }))
    await waitFor(() => expect(canvas.getByText(/as kai/)).toBeVisible())
    await userEvent.click(canvas.getByRole('button', { name: 'Continue' }))
    await expect(args.onSave).toHaveBeenCalledWith({
      cli: 'codex',
      tracker: { kind: 'github' },
      depth: 1,
      ways: ['slack'],
      slack: {
        botToken: 'xoxb-0001',
        appToken: 'xapp-0001',
        place: 'channel',
        channel: 'C0123456789',
        owner: 'U0123456789',
      },
      repo: { baseBranch: 'main', mergeBy: 'owner' },
      github: { token: null },
    })
  },
}

/** A refused check shows what the service answered under its block, with Check again. */
export const SlackRefused: Story = {
  args: {
    onCheck: fn(async (block: SetupCheck) => {
      if (block.section === 'slack') {
        throw new ApiError(400, { slack: 'Slack answered not_in_channel for C0123456789.' })
      }
      return passing(block)
    }),
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await fillSlack(canvas)
    await userEvent.tab()
    await expect(
      await canvas.findByText('Slack answered not_in_channel for C0123456789.')
    ).toBeVisible()
    await expect(canvas.getByRole('button', { name: 'Check again' })).toBeVisible()
  },
}

/** Tokens are hidden while typed, and shown on request to check what was pasted. */
export const ShowToken: Story = {
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await userEvent.click(canvas.getByRole('checkbox', { name: 'Slack' }))
    const token = canvas.getByLabelText('Bot token')
    await userEvent.type(token, 'xoxb-0001')
    await expect(token).toHaveAttribute('type', 'password')
    await userEvent.click(canvas.getByRole('button', { name: 'Show Bot token' }))
    await expect(token).toHaveAttribute('type', 'text')
    await expect(canvas.getByRole('button', { name: 'Hide Bot token' })).toHaveAttribute(
      'aria-pressed',
      'true'
    )
  },
}

/** Choosing Antigravity says what its runs load, and the save
 * carries agy. */
export const AgyChosen: Story = {
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await expect(canvas.queryByText(/your own Antigravity hooks/)).toBeNull()
    await userEvent.click(canvas.getByRole('radio', { name: 'Antigravity' }))
    const notice = within(canvas.getByRole('group', { name: 'Agent' })).getByText(
      /your own Antigravity hooks/
    )
    await expect(notice).toBeVisible()
    await expect(notice).toHaveTextContent(
      'Note: Runs also use your own Antigravity hooks, skills, MCP servers and plugins, and its built-in skills.'
    )
    await fillSlack(canvas)
    await userEvent.tab()
    await expect(await canvas.findByText(/Connected to #acme-factory/)).toBeVisible()
    await waitFor(() => expect(canvas.getByText(/as kai/)).toBeVisible())
    await userEvent.click(canvas.getByRole('button', { name: 'Continue' }))
    await waitFor(() =>
      expect(args.onSave).toHaveBeenCalledWith(expect.objectContaining({ cli: 'agy' }))
    )
  },
}

/** Continue pressed while a check still answers waits for it, then saves once every block passed. */
export const ContinueWaitsForChecks: Story = {
  args: { onCheck: fn(async (block: SetupCheck) => passing(block)) },
  play: async ({ canvasElement, args }) => {
    let release = () => {}
    const gate = new Promise<void>((resolve) => {
      release = resolve
    })
    mocked(args.onCheck).mockImplementation(async (block) => {
      if (block.section === 'slack') {
        await gate
      }
      return passing(block)
    })
    const canvas = within(canvasElement)
    await expect(await canvas.findByText(/as kai/, {}, { timeout: 3000 })).toBeVisible()
    await userEvent.click(canvas.getByRole('radio', { name: 'OpenCode' }))
    await fillSlack(canvas)
    await userEvent.click(canvas.getByRole('button', { name: 'Continue' }))
    await expect(canvas.getByRole('button', { name: 'Checking…' })).toBeDisabled()
    await expect(canvas.queryByRole('alert')).toBeNull()
    await expect(args.onSave).not.toHaveBeenCalled()
    release()
    await waitFor(() =>
      expect(args.onSave).toHaveBeenCalledWith(expect.objectContaining({ cli: 'opencode' }))
    )
  },
}

/**
 * Continue pressed while a check still answers waits for it; when the check fails, the list
 * appears and takes keyboard focus.
 */
export const ContinueWaitsForFailedCheck: Story = {
  args: { onCheck: fn(async (block: SetupCheck) => passing(block)) },
  play: async ({ canvasElement, args }) => {
    let release = () => {}
    const gate = new Promise<void>((resolve) => {
      release = resolve
    })
    mocked(args.onCheck).mockImplementation(async (block) => {
      if (block.section === 'slack') {
        await gate
        throw new ApiError(400, { slack: 'Slack answered not_in_channel for C0123456789.' })
      }
      return passing(block)
    })
    const canvas = within(canvasElement)
    await expect(await canvas.findByText(/as kai/, {}, { timeout: 3000 })).toBeVisible()
    await expect(await canvas.findByText(/9 open issues/, {}, { timeout: 3000 })).toBeVisible()
    await userEvent.click(canvas.getByRole('radio', { name: 'OpenCode' }))
    await fillSlack(canvas)
    await userEvent.click(canvas.getByRole('button', { name: 'Continue' }))
    await expect(canvas.getByRole('button', { name: 'Checking…' })).toBeDisabled()
    await expect(canvas.queryByRole('alert')).toBeNull()
    await expect(args.onSave).not.toHaveBeenCalled()
    release()
    const alert = await canvas.findByRole('alert')
    await waitFor(() => expect(alert).toHaveFocus())
    const slackLink = within(alert).getByRole('link', { name: 'Slack: the check failed.' })
    await expect(slackLink).toBeVisible()
    await expect(args.onSave).not.toHaveBeenCalled()
    await userEvent.tab()
    await expect(slackLink).toHaveFocus()
    await userEvent.click(slackLink)
    await expect(canvas.getByRole('checkbox', { name: 'Slack' })).toHaveFocus()
  },
}

/** How long the first Slack check below takes to answer: past the second one's answer. */
const SLOW_CHECK_MS = 2500
/** Longer than Connect waits for typing to pause, so unchoosing Slack settles. */
const SETTLED_MS = 1000

const pause = (ms: number): Promise<void> => new Promise((resolve) => setTimeout(resolve, ms))

/**
 * Slack unchosen while its check runs and chosen again with the same values: the check made after
 * choosing it again decides, and the earlier one's later refusal is not shown.
 */
export const SlackChosenAgainDuringItsCheck: Story = {
  args: {
    onCheck: fn((block: SetupCheck) => {
      const first = block.section === 'slack' && !slackCheckStarted.current
      if (block.section === 'slack') {
        slackCheckStarted.current = true
      }
      return first
        ? pause(SLOW_CHECK_MS).then(() => {
            throw new ApiError(400, { slack: 'Slack refused the bot token (invalid_auth).' })
          })
        : Promise.resolve(passing(block))
    }),
  },
  play: async ({ canvasElement }) => {
    slackCheckStarted.current = false
    const canvas = within(canvasElement)
    await fillSlack(canvas)
    await userEvent.tab()
    await userEvent.click(canvas.getByRole('checkbox', { name: 'Slack' }))
    await pause(SETTLED_MS)
    await userEvent.click(canvas.getByRole('checkbox', { name: 'Slack' }))
    await expect(
      await canvas.findByText(/Connected to #acme-factory/, {}, { timeout: 3000 })
    ).toBeVisible()
    await pause(SLOW_CHECK_MS)
    await expect(canvas.queryByText(/invalid_auth/)).toBeNull()
    await expect(canvas.getByText(/Connected to #acme-factory/)).toBeVisible()
  },
}

const NOT_A_WHOLE_NUMBER = 'Enter a whole number from 1 to 4294967295.'

/**
 * The sub-issue depth starts at 1; a value that is not a whole number keeps Continue from saving and
 * says so under the field and in the list; the depth entered is what is saved.
 */
export const SubIssueDepth: Story = {
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    const depth = canvas.getByRole('textbox', { name: 'Sub-issue depth' })
    await expect(depth).toHaveValue('1')
    await userEvent.click(canvas.getByRole('checkbox', { name: 'Your coding agent session' }))
    await userEvent.click(canvas.getByRole('radio', { name: 'Codex' }))
    await userEvent.clear(depth)
    await userEvent.type(depth, '2.5')
    await waitFor(() => expect(canvas.getByText(/as kai/)).toBeVisible())
    await userEvent.click(canvas.getByRole('button', { name: 'Continue' }))
    await expect(depth).toHaveAccessibleDescription(expect.stringContaining(NOT_A_WHOLE_NUMBER))
    const missing = within(canvas.getByRole('alert'))
    await userEvent.click(
      missing.getByRole('link', { name: `Issues: Sub-issue depth: ${NOT_A_WHOLE_NUMBER}` })
    )
    await expect(depth).toHaveFocus()
    await expect(args.onSave).not.toHaveBeenCalled()
    await userEvent.clear(depth)
    await userEvent.type(depth, '3')
    await userEvent.click(canvas.getByRole('button', { name: 'Continue' }))
    await waitFor(() =>
      expect(args.onSave).toHaveBeenCalledWith(expect.objectContaining({ depth: 3 }))
    )
  },
}

/** A depth the server refuses (0) shows its reason under the field and in the list. */
export const SubIssueDepthRefused: Story = {
  args: {
    onSave: fn(async () => {
      throw new ApiError(400, { 'tracker.depth': 'Enter 1 or more.' })
    }),
  },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    const depth = canvas.getByRole('textbox', { name: 'Sub-issue depth' })
    await userEvent.click(canvas.getByRole('checkbox', { name: 'Your coding agent session' }))
    await userEvent.click(canvas.getByRole('radio', { name: 'Codex' }))
    await userEvent.clear(depth)
    await userEvent.type(depth, '0')
    await waitFor(() => expect(canvas.getByText(/as kai/)).toBeVisible())
    await userEvent.click(canvas.getByRole('button', { name: 'Continue' }))
    await waitFor(() =>
      expect(args.onSave).toHaveBeenCalledWith(expect.objectContaining({ depth: 0 }))
    )
    await expect(depth).toHaveAccessibleDescription(expect.stringContaining('Enter 1 or more.'))
    const missing = within(await canvas.findByRole('alert'))
    await expect(missing.getAllByRole('listitem').map((l) => l.textContent)).toEqual([
      'Issues: Sub-issue depth: Enter 1 or more.',
    ])
  },
}

/**
 * Golden state 24, light: Slack in a direct message: SlackPlaceChoice with the owner's notes, the
 * how-to with no invite step whose copy control copies the direct message's manifest, three fields,
 * and the check sent with no channel answering the direct message's ✓ line; Continue saves it.
 */
export const DirectMessageConnected: Story = {
  args: {
    onCheck: fn(async (block: SetupCheck) =>
      block.section === 'slack' ? DM_CONNECTED : passing(block)
    ),
  },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    const copied = spyOn(navigator.clipboard, 'writeText').mockResolvedValue(undefined)
    await userEvent.click(canvas.getByRole('checkbox', { name: 'Slack' }))
    const place = canvas.getByRole('group', { name: 'Where in Slack the factory talks with you' })
    await expect(place).toHaveAccessibleDescription(
      'The Slack app asks only for the permissions this choice needs.'
    )
    await expect(within(place).getByRole('radio', { name: 'In a channel' })).toBeChecked()
    await expect(
      within(place).getByRole('radio', { name: 'In a channel' })
    ).toHaveAccessibleDescription('Others in the channel can read along.')
    const direct = within(place).getByRole('radio', { name: 'In a direct message with the app' })
    await expect(direct).toHaveAccessibleDescription(
      'Only you and the app see it. The factory talks with one Slack member there.'
    )
    await userEvent.click(direct)
    await expect(direct).toHaveFocus()
    await expect(canvas.queryByRole('textbox', { name: 'Channel ID' })).toBeNull()
    await expect(canvas.queryByText(/Invite the app/)).toBeNull()
    await expect(canvas.getByText(/paste this app's manifest for a direct message/)).toBeVisible()
    await userEvent.click(canvas.getByRole('button', { name: 'copy the manifest' }))
    await expect(copied).toHaveBeenCalledWith(MANIFESTS.directMessage)
    await expect(await canvas.findByText(/Copied\./)).toBeVisible()
    await expect(
      canvas.getByRole('textbox', { name: 'Your Slack member ID' })
    ).toHaveAccessibleDescription(
      'Your profile → ⋯ → Copy member ID (starts with U). The factory talks with you in a direct message with the app.'
    )
    await userEvent.type(canvas.getByLabelText('Bot token'), 'xoxb-0001')
    await userEvent.type(canvas.getByLabelText('App-level token'), 'xapp-0001')
    await userEvent.type(
      canvas.getByRole('textbox', { name: 'Your Slack member ID' }),
      'U0123456789'
    )
    await userEvent.tab()
    await expect(await canvas.findByText(DM_CONNECTED)).toBeVisible()
    await expect(args.onCheck).toHaveBeenCalledWith({
      section: 'slack',
      botToken: 'xoxb-0001',
      appToken: 'xapp-0001',
      place: 'direct-message',
      channel: null,
      owner: 'U0123456789',
    })
    await userEvent.click(canvas.getByRole('radio', { name: 'Claude Code' }))
    await waitFor(() => expect(canvas.getByText(/as kai/)).toBeVisible())
    await userEvent.click(canvas.getByRole('button', { name: 'Continue' }))
    await waitFor(() =>
      expect(args.onSave).toHaveBeenCalledWith(
        expect.objectContaining({
          slack: {
            botToken: 'xoxb-0001',
            appToken: 'xapp-0001',
            place: 'direct-message',
            channel: null,
            owner: 'U0123456789',
          },
        })
      )
    )
  },
}

/** Golden state 24, light: the direct message's ✗ line when the app cannot reach the member. */
export const DirectMessageUnreachable: Story = {
  args: {
    onCheck: fn(async (block: SetupCheck) => {
      if (block.section === 'slack') {
        throw new ApiError(400, { slack: DM_UNREACHABLE })
      }
      return passing(block)
    }),
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await fillDirectMessage(canvas)
    await userEvent.tab()
    await expect(await canvas.findByText(DM_UNREACHABLE)).toBeVisible()
    await expect(canvas.getByRole('button', { name: 'Check again' })).toBeVisible()
  },
}

/**
 * The Refusal keys in Setup (owned here through useChecks and SlackPart): a check refusing the
 * token's channel permissions under `bot_token` shows under the bot token field, not on the ✗ line.
 */
export const ChannelScopesUnderTheBotToken: Story = {
  args: {
    onCheck: fn(async (block: SetupCheck) => {
      if (block.section === 'slack') {
        throw new ApiError(400, { bot_token: CHANNEL_SCOPES })
      }
      return passing(block)
    }),
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await fillDirectMessage(canvas)
    await userEvent.tab()
    const bot = canvas.getByLabelText('Bot token')
    await waitFor(() =>
      expect(bot).toHaveAccessibleDescription(expect.stringContaining(CHANNEL_SCOPES))
    )
    await expect(canvas.queryByRole('button', { name: 'Check again' })).toBeNull()
    await expect(canvas.getAllByText(CHANNEL_SCOPES)).toHaveLength(1)
  },
}

/**
 * Golden state 25, dark: Continue with a direct message chosen and its fields empty lists the three
 * Slack entries, none for a channel.
 */
export const DirectMessageMissing: Story = {
  globals: { theme: 'dark' },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await userEvent.click(canvas.getByRole('checkbox', { name: 'Slack' }))
    await userEvent.click(canvas.getByRole('radio', { name: 'In a direct message with the app' }))
    await userEvent.click(canvas.getByRole('radio', { name: 'Claude Code' }))
    await waitFor(() => expect(canvas.getByText(/as kai/)).toBeVisible())
    await userEvent.click(canvas.getByRole('button', { name: 'Continue' }))
    const missing = within(canvas.getByRole('alert'))
    await expect(missing.getAllByRole('link').map((l) => l.textContent)).toEqual([
      'Slack: Enter the bot token.',
      'Slack: Enter the app-level token.',
      'Slack: Enter your Slack member ID.',
    ])
    await expect(args.onSave).not.toHaveBeenCalled()
  },
}

/** A save refusing the bot token (`bot_token`) shows the reason under that field. */
export const SaveRefusesTheBotToken: Story = {
  args: {
    onCheck: fn(async (block: SetupCheck) =>
      block.section === 'slack' ? DM_CONNECTED : passing(block)
    ),
    onSave: fn(async () => {
      throw new ApiError(400, { bot_token: CHANNEL_SCOPES })
    }),
  },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await fillDirectMessage(canvas)
    await userEvent.tab()
    await expect(await canvas.findByText(DM_CONNECTED)).toBeVisible()
    await userEvent.click(canvas.getByRole('radio', { name: 'Claude Code' }))
    await waitFor(() => expect(canvas.getByText(/as kai/)).toBeVisible())
    await userEvent.click(canvas.getByRole('button', { name: 'Continue' }))
    await waitFor(() => expect(args.onSave).toHaveBeenCalled())
    await expect(canvas.getByLabelText('Bot token')).toHaveAccessibleDescription(
      expect.stringContaining(CHANNEL_SCOPES)
    )
  },
}
