import type { Meta, StoryObj } from '@storybook/react-vite'
import { expect, fn, spyOn, userEvent, waitFor, within } from 'storybook/test'
import type { Settings, SlackConfig, Way } from '../../api/types.gen.ts'
import { settings, skills } from '../../fixtures/settings.ts'
import { SettingsView } from './SettingsView.tsx'
import type { Save } from './TaskForm.tsx'

const meta = {
  component: SettingsView,
  args: {
    section: 'agents',
    settings,
    skills,
    save: fn<Save>(async () => ({})),
    version: '0.7.1',
    slackApp: {
      manifests: {
        channel: '{\n  "display_information": { "name": "Oven Spring" },\n  "for": "a channel"\n}',
        directMessage:
          '{\n  "display_information": { "name": "Oven Spring" },\n  "for": "a direct message"\n}',
      },
      check: fn(async () => 'Connected to #acme-factory as Oven Spring.'),
    },
  },
} satisfies Meta<typeof SettingsView>

export default meta
type Story = StoryObj<typeof meta>

/**
 * Agent roles: Lead is selected by default; edits to two roles are kept across role tabs, each
 * changed tab reads Edited, and one save sends both roles.
 */
export const Agents: Story = {
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    const roles = canvas.getByRole('navigation', { name: 'Roles' })
    await expect(within(roles).getByRole('link', { current: 'page' })).toHaveAccessibleName(
      'Lead claude-opus-5-5 Claude Code · high'
    )
    await expect(
      canvas.getByText(
        (_, element) =>
          element?.tagName === 'P' &&
          (element.textContent ?? '').startsWith('Access for all roles ·')
      )
    ).toHaveTextContent('Access for all roles · Auto · MCP servers · context7')
    await expect(canvas.getByRole('button', { name: 'Save roles' })).toBeDisabled()
    await userEvent.selectOptions(canvas.getByRole('combobox', { name: 'Effort' }), 'max')
    await userEvent.click(within(roles).getByRole('link', { name: /^Reviewer/ }))
    await expect(within(roles).getByRole('link', { current: 'page' })).toHaveFocus()
    await expect(canvas.getByRole('radio', { name: 'Codex' })).toBeChecked()
    await userEvent.type(
      canvas.getByRole('textbox', { name: 'Append to each reviewer prompt' }),
      'Quote the line.'
    )
    await expect(within(roles).getByRole('link', { name: /^Lead · Edited/ })).toBeVisible()
    await expect(within(roles).getByRole('link', { name: /^Reviewer · Edited/ })).toBeVisible()
    await userEvent.click(canvas.getByRole('button', { name: 'Save 2 roles' }))
    await expect(args.save).toHaveBeenCalledWith('role-edits', {
      roles: [
        expect.objectContaining({ role: 'lead', effort: 'max' }),
        expect.objectContaining({ role: 'reviewer', append: 'Quote the line.' }),
      ],
    })
    await waitFor(() => expect(canvas.getByText('Role changes saved.')).toHaveFocus())
  },
}

/**
 * Agent roles refused on a role not shown: nothing is kept from the save, the refused role is
 * selected, and its skills take the focus with the reason.
 */
export const AgentsRefusedOnAnotherRole: Story = {
  args: {
    settings: {
      ...settings,
      config: {
        ...settings.config,
        roles: {
          ...settings.config.roles,
          executor: { cli: 'claude', skills: ['invoice-tests'] },
        },
      },
    },
    save: fn<Save>(async () => ({
      'roles.executor.skills':
        "invoice-tests is not in .claude/skills, where this role's agent loads skills. Put it there, or uncheck it.",
    })),
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    const roles = canvas.getByRole('navigation', { name: 'Roles' })
    await userEvent.click(within(roles).getByRole('link', { name: /^Executor/ }))
    await userEvent.type(canvas.getByRole('textbox', { name: 'Model' }), 'claude-sonnet-5-5')
    await userEvent.click(within(roles).getByRole('link', { name: /^Lead/ }))
    await userEvent.clear(canvas.getByRole('textbox', { name: 'Model' }))
    await userEvent.click(canvas.getByRole('button', { name: 'Save 2 roles' }))
    await expect(await canvas.findByRole('alert')).toHaveTextContent(
      'Nothing was saved. Correct Executor and save the roles again.'
    )
    await expect(within(roles).getByRole('link', { current: 'page' })).toHaveAccessibleName(
      /^Executor · Edited/
    )
    await expect(
      canvas.getByRole('group', { name: 'Repository skills' })
    ).toHaveAccessibleDescription(/invoice-tests is not in .claude\/skills/)
    await expect(canvas.getByRole('checkbox', { name: 'invoice-tests' })).toHaveFocus()
    await expect(within(roles).getByRole('link', { name: /^Lead · Edited/ })).toBeVisible()
  },
}

/** Cancel all restores every role and says so. */
export const AgentsCanceled: Story = {
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await userEvent.type(
      canvas.getByRole('textbox', { name: 'Append to each lead prompt' }),
      'Plan small.'
    )
    await userEvent.click(canvas.getByRole('button', { name: 'Cancel all' }))
    await expect(canvas.getByRole('textbox', { name: 'Append to each lead prompt' })).toHaveValue(
      ''
    )
    await waitFor(() => expect(canvas.getByText('All role changes discarded.')).toHaveFocus())
    await expect(canvas.getByRole('button', { name: 'Save roles' })).toBeDisabled()
    await expect(args.save).not.toHaveBeenCalled()
  },
}

/** Access for all roles: its own save, with the commands always denied said before the owner's. */
export const Access: Story = {
  args: { section: 'access' },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByRole('heading', { level: 1 })).toHaveTextContent(
      'Access for all roles'
    )
    await userEvent.click(canvas.getByRole('radio', { name: 'Bypass' }))
    await userEvent.click(canvas.getByRole('checkbox', { name: /github/ }))
    await userEvent.type(
      canvas.getByRole('textbox', { name: 'Additional patterns, one per line' }),
      '{enter}npm publish'
    )
    await userEvent.click(canvas.getByRole('button', { name: 'Save changes' }))
    await expect(args.save).toHaveBeenCalledWith('access', {
      agents: { permissions: 'bypass', mcp: ['context7', 'github'] },
      guard: { deny: ['terraform apply *', 'npm publish'] },
    })
    await waitFor(() => expect(canvas.getByText('Saved.')).toHaveFocus())
  },
}

/** Pace and limits: blank rounds read No limit; escalation 0 is refused at its field, then saved. */
export const PaceAndLimits: Story = {
  args: { section: 'safety' },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByRole('textbox', { name: 'Review rounds' })).toHaveAttribute(
      'placeholder',
      'No limit'
    )
    const escalation = canvas.getByRole('textbox', { name: 'Send-backs before the lead asks you' })
    await expect(escalation).toHaveAttribute('placeholder', 'Off')
    await userEvent.type(escalation, '0')
    await userEvent.click(canvas.getByRole('button', { name: 'Save changes' }))
    await expect(args.save).not.toHaveBeenCalled()
    await expect(escalation).toHaveFocus()
    await expect(escalation).toHaveAccessibleDescription(expect.stringContaining('whole number'))
    await userEvent.clear(escalation)
    await userEvent.type(escalation, '3')
    await userEvent.type(canvas.getByRole('textbox', { name: 'CI fixes' }), '2')
    await userEvent.click(canvas.getByRole('button', { name: 'Save changes' }))
    await expect(args.save).toHaveBeenCalledWith(
      'limits',
      expect.objectContaining({ fix_ci_rounds: 2, escalation: 3 })
    )
    await waitFor(() => expect(canvas.getByText('Saved.')).toHaveFocus())
  },
}

/** Merge and review: one save of who merges, the kinds, held paths and bots; no storage or token. */
export const MergeAndReview: Story = {
  args: { section: 'merging' },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await userEvent.click(canvas.getByRole('radio', { name: /You/ }))
    await expect(canvas.getByText(/These rules apply only when the factory merges\./)).toBeVisible()
    await userEvent.click(canvas.getByText(/Also hold by file path · 1 of 5 categories/))
    await userEvent.type(canvas.getByRole('textbox', { name: 'CI' }), '.github/**')
    await expect(canvas.getByText(/Also hold by file path · 2 of 5 categories/)).toBeVisible()
    await userEvent.type(
      canvas.getByRole('textbox', { name: 'GitHub accounts, one per line' }),
      '{enter}copilot-reviewer'
    )
    await userEvent.click(canvas.getByRole('button', { name: 'Save changes' }))
    await expect(args.save).toHaveBeenCalledWith('merging', {
      baseBranch: 'main',
      mergeBy: 'owner',
      held: { schema: ['db/migrations/**'], ci: ['.github/**'] },
      personReviews: { payments: 'How customers are charged or refunded' },
      bots: ['ai-reviewer[bot]', 'copilot-reviewer'],
    })
  },
}

/** A new base branch is checked on GitHub before it is saved; its refusal shows at the field. */
export const MergeBaseBranchRefused: Story = {
  args: {
    section: 'merging',
    save: fn<Save>(async () => ({ 'repo.base_branch': 'GitHub has no branch develop.' })),
  },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    const branch = canvas.getByRole('textbox', { name: 'Base branch' })
    await userEvent.clear(branch)
    await userEvent.type(branch, 'develop')
    await userEvent.click(canvas.getByRole('button', { name: 'Check and save' }))
    await expect(args.save).toHaveBeenCalledWith(
      'merging',
      expect.objectContaining({ baseBranch: 'develop' })
    )
    await waitFor(() => expect(branch).toHaveFocus())
    await expect(branch).toHaveAccessibleDescription(
      expect.stringContaining('GitHub has no branch develop.')
    )
    await expect(canvas.getByRole('alert')).toHaveTextContent(
      'Nothing was saved. Correct the marked field and try again.'
    )
  },
}

/**
 * Changes a person reviews: focus follows Add and Remove; each missing part or repeated name is
 * refused at its own kind; entirely blank kinds are left out.
 */
export const ReviewKinds: Story = {
  args: { section: 'merging' },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    const add = canvas.getByRole('button', { name: 'Add review kind' })
    await userEvent.click(add)
    const second = within(canvas.getByRole('group', { name: 'Review kind 2' }))
    await expect(second.getByRole('textbox', { name: 'Name' })).toHaveFocus()
    await userEvent.type(second.getByRole('textbox', { name: 'Name' }), 'payments')
    await userEvent.click(add)
    await userEvent.type(
      within(canvas.getByRole('group', { name: 'Review kind 3' })).getByRole('textbox', {
        name: 'Name',
      }),
      'auth'
    )
    await userEvent.click(add)
    await userEvent.click(canvas.getByRole('button', { name: 'Save changes' }))
    await expect(args.save).not.toHaveBeenCalled()
    const repeated = second.getByRole('textbox', { name: 'Name' })
    await expect(repeated).toHaveFocus()
    await expect(repeated).toHaveAccessibleDescription('Use a different name for each kind.')
    const third = within(canvas.getByRole('group', { name: 'Review kind 3' }))
    await expect(
      third.getByRole('textbox', { name: 'Changes covered' })
    ).toHaveAccessibleDescription('Describe the changes this kind covers.')
    await userEvent.click(canvas.getByRole('button', { name: 'Remove kind 2' }))
    // The kind after the one removed takes its place and the focus.
    await expect(
      within(canvas.getByRole('group', { name: 'Review kind 2' })).getByRole('textbox', {
        name: 'Name',
      })
    ).toHaveFocus()
    await userEvent.click(canvas.getByRole('button', { name: 'Remove kind 3' }))
    await expect(
      within(canvas.getByRole('group', { name: 'Review kind 2' })).getByRole('textbox', {
        name: 'Name',
      })
    ).toHaveFocus()
    await userEvent.type(
      within(canvas.getByRole('group', { name: 'Review kind 2' })).getByRole('textbox', {
        name: 'Changes covered',
      }),
      'Sign-in and sessions'
    )
    await userEvent.click(canvas.getByRole('button', { name: 'Save changes' }))
    await expect(args.save).toHaveBeenCalledWith(
      'merging',
      expect.objectContaining({
        personReviews: {
          payments: 'How customers are charged or refunded',
          auth: 'Sign-in and sessions',
        },
      })
    )
  },
}

/** Removing every kind leaves the Add button with the focus and saves none. */
export const ReviewKindsAllRemoved: Story = {
  args: { section: 'merging' },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await userEvent.click(canvas.getByRole('button', { name: 'Remove kind 1' }))
    await expect(canvas.getByRole('button', { name: 'Add review kind' })).toHaveFocus()
    await userEvent.click(canvas.getByRole('button', { name: 'Save changes' }))
    await expect(args.save).toHaveBeenCalledWith(
      'merging',
      expect.objectContaining({ personReviews: {} })
    )
  },
}

function keptOnThisMachine(): Settings {
  return {
    ...settings,
    config: {
      ...settings.config,
      agreements: { ...settings.config.agreements, in_repository: false },
    },
  }
}

/** Agreements and knowledge: the folders show only in the repository and are kept while hidden. */
export const AgreementsAndKnowledge: Story = {
  args: { section: 'storage', settings: keptOnThisMachine() },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByRole('radio', { name: /Only on this machine/ })).toBeChecked()
    await expect(canvas.queryByRole('textbox', { name: 'Working agreements folder' })).toBeNull()
    await userEvent.click(canvas.getByRole('radio', { name: /In the repository/ }))
    const knowledge = canvas.getByRole('textbox', { name: 'Knowledge folder' })
    await expect(knowledge).toHaveValue('.ovenspring/knowledge')
    await userEvent.clear(knowledge)
    await userEvent.type(knowledge, 'docs/knowledge')
    await userEvent.click(canvas.getByRole('radio', { name: /Only on this machine/ }))
    await userEvent.click(canvas.getByRole('radio', { name: /In the repository/ }))
    await expect(canvas.getByRole('textbox', { name: 'Knowledge folder' })).toHaveValue(
      'docs/knowledge'
    )
    await userEvent.click(canvas.getByRole('button', { name: 'Save changes' }))
    await expect(args.save).toHaveBeenCalledWith('storage', {
      agreementsInRepository: true,
      agreementsPath: '.ovenspring/agreements',
      knowledgePath: 'docs/knowledge',
    })
  },
}

/** Product and previews: changed commands are checked by one start; a failed start shows its output. */
export const ProductAndPreviews: Story = {
  args: {
    section: 'product',
    save: fn<Save>(async () => ({
      check: 'the app exited before it was ready; its log ends with:\nmissing script: dev',
    })),
  },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    const start = canvas.getByRole('textbox', { name: 'Start' })
    await userEvent.clear(start)
    await userEvent.type(start, 'pnpm start')
    await userEvent.click(canvas.getByRole('button', { name: 'Check and save' }))
    await expect(args.save).toHaveBeenCalledWith('app', {
      runs: 'commands',
      setup: 'pnpm install',
      start: 'pnpm start',
      ready: null,
      port_count: 1,
    })
    await waitFor(() =>
      expect(canvas.getByText(/Did not start\. The saved commands are unchanged\./)).toHaveFocus()
    )
    await expect(canvas.getByText(/missing script: dev/)).toBeVisible()
    await expect(canvas.queryByText(/Saving stops running copies/)).toBeNull()
    await userEvent.click(canvas.getByRole('radio', { name: /There is nothing to run/ }))
    await expect(
      canvas.getByText(
        'Saving stops running copies of the product across all active issues. This can interrupt checks and previews even if the save later fails.'
      )
    ).toBeVisible()
    await userEvent.click(canvas.getByRole('button', { name: 'Save changes' }))
    await expect(args.save).toHaveBeenLastCalledWith('app', { runs: 'nothing', port_count: 1 })
  },
}

/**
 * GitHub and issue tracker: the account, the saved key by how it ends, and a recheck of each with
 * no edits; an edited tracker alone sends only its group.
 */
export const GitHubAndIssueTracker: Story = {
  args: { section: 'connections' },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByText('acme/storefront')).toBeVisible()
    await expect(canvas.getByText(/acme-factory-bot via the signed-in gh/)).toBeVisible()
    await expect(canvas.getByText(/Saved, ending in fj39\./)).toBeVisible()
    await userEvent.click(canvas.getByRole('button', { name: 'Check GitHub again' }))
    await expect(args.save).toHaveBeenLastCalledWith('connections', {
      github: { githubToken: null },
      tracker: null,
    })
    await waitFor(() => expect(canvas.getByText('GitHub checked.')).toHaveFocus())
    await userEvent.click(canvas.getByRole('button', { name: 'Check the issue tracker again' }))
    await expect(args.save).toHaveBeenLastCalledWith('connections', {
      github: null,
      tracker: { kind: 'linear', team: 'ACME', filter: null, depth: 1, apiKey: null },
    })
    const depth = canvas.getByRole('textbox', { name: 'Sub-issue depth' })
    await userEvent.clear(depth)
    await userEvent.type(depth, '1.5')
    await userEvent.click(canvas.getByRole('button', { name: 'Check and save' }))
    await expect(args.save).toHaveBeenCalledTimes(2)
    await expect(depth).toHaveFocus()
    await userEvent.clear(depth)
    await userEvent.type(depth, '2')
    await expect(canvas.queryByRole('button', { name: 'Check GitHub again' })).toBeNull()
    await userEvent.click(canvas.getByRole('button', { name: 'Check and save' }))
    await expect(args.save).toHaveBeenLastCalledWith('connections', {
      github: null,
      tracker: { kind: 'linear', team: 'ACME', filter: null, depth: 2, apiKey: null },
    })
  },
}

/**
 * Both groups in one save: the token is entered under Use a GitHub token, GitHub Issues hides
 * Linear's fields, and the tracker's refusal of what was entered is said beside the actions.
 */
export const ConnectionsBothRefused: Story = {
  args: {
    section: 'connections',
    save: fn<Save>(async () => ({ tracker: 'GitHub Issues could not be listed (403).' })),
  },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await userEvent.click(canvas.getByText('Use a GitHub token'))
    await userEvent.type(canvas.getByLabelText('GitHub token'), 'ghp_later')
    await userEvent.click(canvas.getByRole('radio', { name: /GitHub Issues/ }))
    await expect(canvas.queryByRole('textbox', { name: 'Team key' })).toBeNull()
    await userEvent.click(canvas.getByRole('button', { name: 'Check and save' }))
    await expect(args.save).toHaveBeenCalledWith('connections', {
      github: { githubToken: 'ghp_later' },
      tracker: { kind: 'github', team: null, filter: null, depth: 1, apiKey: null },
    })
    const alert = await canvas.findByRole('alert')
    await expect(alert).toHaveTextContent(
      'Nothing was saved. GitHub Issues could not be listed (403).'
    )
    await waitFor(() => expect(alert).toHaveFocus())
    await expect(canvas.getByLabelText('GitHub token')).toHaveValue('ghp_later')
  },
}

/** A save that did not finish says so, and keeps what was entered. */
export const SaveUncertain: Story = {
  args: {
    section: 'safety',
    save: fn<Save>(async () => ({
      uncertain:
        'The save did not finish, so some of it may be written. The settings were read again; check them before saving again.',
    })),
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    const parallel = canvas.getByRole('textbox', { name: 'Issues at once' })
    await userEvent.clear(parallel)
    await userEvent.type(parallel, '4')
    await userEvent.click(canvas.getByRole('button', { name: 'Save changes' }))
    const alert = await canvas.findByRole('alert')
    await expect(alert).toHaveTextContent(/The save did not finish/)
    await waitFor(() => expect(alert).toHaveFocus())
    await expect(parallel).toHaveValue('4')
  },
}

function withWays(
  ways: Way[],
  slack: SlackConfig | null = settings.config.slack ?? null
): Settings {
  return { ...settings, config: { ...settings.config, owner: { ways }, slack } }
}

const DIRECT: SlackConfig = { place: 'direct-message', channel: null, owners: ['U0123456789'] }
const TWO_MEMBERS: SlackConfig = {
  place: 'channel',
  channel: 'C0123456789',
  owners: ['U0123456789', 'U0222222222'],
}

/**
 * Communication: a notices-only or session-only change sends no Slack details, so Slack is not
 * checked; with neither way chosen nothing is sent.
 */
export const CommunicationWithoutSlackCheck: Story = {
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByText('Connected when last saved.')).toBeVisible()
    const notices = canvas.getByRole('checkbox', { name: /Send error notices/ })
    await expect(notices).toHaveAccessibleDescription(
      expect.stringContaining('Errors always appear in Records.')
    )
    await userEvent.click(notices)
    await userEvent.click(canvas.getByRole('checkbox', { name: /Your coding agent session/ }))
    await expect(canvas.getByText('Decisions reach both. Answer in either.')).toBeVisible()
    await userEvent.click(canvas.getByRole('button', { name: 'Save changes' }))
    await expect(args.save).toHaveBeenCalledWith('communication', {
      ways: ['slack', 'session'],
      slack: null,
      notices: { errors: false },
    })
    // The saved settings here stay as they were, so the form is back on Slack alone.
    await userEvent.click(canvas.getByRole('checkbox', { name: /^Slack/ }))
    await userEvent.click(canvas.getByRole('button', { name: 'Save changes' }))
    await expect(args.save).toHaveBeenCalledOnce()
    await expect(canvas.getByRole('alert')).toHaveTextContent(
      'Nothing was saved. Correct the marked field and try again.'
    )
  },
  args: { section: 'communication' },
}

/** Slack off keeps the connection; choosing it again shows the kept details, checked on save. */
export const CommunicationSlackBack: Story = {
  args: {
    section: 'communication',
    settings: withWays(['session']),
    save: fn<Save>(async () => ({ bot_token: 'Slack refused the bot token (invalid_auth).' })),
  },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await expect(
      canvas.getByText('Slack is off. The connection and members stay saved.')
    ).toBeVisible()
    await userEvent.click(canvas.getByRole('checkbox', { name: /^Slack/ }))
    await expect(
      canvas.getByText('Your saved connection and members will be checked again when you save.')
    ).toBeVisible()
    await expect(canvas.getByLabelText('Channel ID')).toHaveValue('C0123456789')
    await expect(canvas.getByLabelText('Owner member IDs, one per line')).toHaveValue('U0123456789')
    await userEvent.click(canvas.getByRole('button', { name: 'Check and save' }))
    await expect(args.save).toHaveBeenCalledWith('communication', {
      ways: ['slack', 'session'],
      slack: {
        place: 'channel',
        channel: 'C0123456789',
        owners: ['U0123456789'],
        botToken: null,
        appToken: null,
      },
      notices: { errors: true },
    })
    const bot = await canvas.findByLabelText('Bot token')
    await waitFor(() => expect(bot).toHaveFocus())
    await expect(bot).toHaveAccessibleDescription(
      expect.stringContaining('Slack refused the bot token (invalid_auth).')
    )
  },
}

/** Adding Slack with no saved connection: Setup's steps and fields, each empty one named. */
export const CommunicationAddSlack: Story = {
  args: {
    section: 'communication',
    settings: {
      ...withWays(['session'], null),
      held: settings.held.filter((h) => !h.credential.startsWith('slack-')),
    },
  },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await userEvent.click(canvas.getByRole('checkbox', { name: /^Slack/ }))
    await expect(canvas.getByText('Create the app once:')).toBeVisible()
    await userEvent.click(canvas.getByRole('button', { name: 'Check and save' }))
    await expect(args.save).not.toHaveBeenCalled()
    await expect(canvas.getByLabelText('Bot token')).toHaveFocus()
    await userEvent.type(canvas.getByLabelText('Bot token'), 'xoxb-0002')
    await userEvent.type(canvas.getByLabelText('App-level token'), 'xapp-0002')
    await userEvent.type(canvas.getByLabelText('Channel ID'), 'C0123456789')
    await userEvent.type(canvas.getByLabelText('Your Slack member ID'), 'U0123456789')
    await userEvent.tab()
    await expect(await canvas.findByText(/Connected to #acme-factory/)).toBeVisible()
    await userEvent.click(canvas.getByRole('button', { name: 'Check and save' }))
    await expect(args.save).toHaveBeenCalledWith('communication', {
      ways: ['slack', 'session'],
      slack: {
        place: 'channel',
        channel: 'C0123456789',
        owners: ['U0123456789'],
        botToken: 'xoxb-0002',
        appToken: 'xapp-0002',
      },
      notices: { errors: true },
    })
  },
}

/**
 * Moving from a channel with two members to a direct message: the app's update steps, a new bot
 * token asked for, and one member chosen; the saved channel goes back for a later return.
 */
export const CommunicationToADirectMessage: Story = {
  args: {
    section: 'communication',
    settings: withWays(['slack'], TWO_MEMBERS),
    save: fn<Save>(async () => ({
      'slack.owners': 'Slack has no member U0333333333 (user_not_found).',
    })),
  },
  globals: { theme: 'dark' },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    const copied = spyOn(navigator.clipboard, 'writeText').mockResolvedValue(undefined)
    await userEvent.click(canvas.getByRole('radio', { name: 'In a direct message with the app' }))
    await expect(canvas.getByText('Update the Slack app first.')).toBeVisible()
    await userEvent.click(canvas.getByRole('button', { name: 'copy the manifest' }))
    await expect(copied).toHaveBeenCalledWith(args.slackApp.manifests.directMessage)
    await expect(
      canvas.getByText(
        'What waits for you moves to the direct message, and nothing more is posted in the channel.'
      )
    ).toBeVisible()
    await expect(canvas.queryByLabelText('Channel ID')).toBeNull()
    const member = canvas.getByRole('textbox', { name: 'Owner member ID' })
    await expect(member).toHaveValue('')
    await expect(member).toHaveAccessibleDescription(
      'Choose one member. Saving removes the other Slack owners (U0123456789, U0222222222).'
    )
    const bot = canvas.getByLabelText('New bot token')
    await expect(bot).toHaveAttribute('type', 'password')
    await userEvent.type(bot, 'xoxb-0003')
    await userEvent.click(canvas.getByRole('button', { name: 'Check and save' }))
    await expect(args.save).not.toHaveBeenCalled()
    await expect(member).toHaveFocus()
    await userEvent.type(member, 'U0333333333')
    await userEvent.click(canvas.getByRole('button', { name: 'Check and save' }))
    await expect(args.save).toHaveBeenCalledWith('communication', {
      ways: ['slack'],
      slack: {
        place: 'direct-message',
        channel: 'C0123456789',
        owners: ['U0333333333'],
        botToken: 'xoxb-0003',
        appToken: null,
      },
      notices: { errors: true },
    })
    await waitFor(() => expect(member).toHaveFocus())
    await expect(member).toHaveAccessibleDescription(expect.stringContaining('user_not_found'))
    await expect(canvas.getByLabelText('New bot token')).toHaveValue('xoxb-0003')
  },
}

/** A direct message saved: its one member, and a recheck of the saved connection. */
export const CommunicationDirectMessageSaved: Story = {
  args: { section: 'communication', settings: withWays(['slack'], DIRECT) },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await expect(
      canvas.getByRole('radio', { name: 'In a direct message with the app' })
    ).toBeChecked()
    await expect(canvas.getByRole('textbox', { name: 'Owner member ID' })).toHaveValue(
      'U0123456789'
    )
    await userEvent.click(canvas.getByRole('button', { name: 'Check Slack again' }))
    await expect(args.save).toHaveBeenCalledWith('communication', {
      ways: ['slack'],
      slack: {
        place: 'direct-message',
        channel: null,
        owners: ['U0123456789'],
        botToken: null,
        appToken: null,
      },
      notices: { errors: true },
    })
    await waitFor(() => expect(canvas.getByText('Slack checked.')).toHaveFocus())
  },
}
